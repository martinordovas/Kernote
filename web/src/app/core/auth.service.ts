import { Injectable, computed, inject, signal } from '@angular/core';

import { ApiClient, ApiRequestError } from './api.client';
import type { AuthResponse, LoginRequest, RegisterRequest, UserPublic } from './api.models';
import { I18nService } from './i18n.service';
import { KernoteStore } from './kernote-store';
import { readMigratedStorage } from './legacy-storage';
import { ThemeService } from './theme.service';

export type AuthMode = 'login' | 'register';

const USER_CACHE_KEY = 'kernote.auth.user';
const LEGACY_USER_CACHE_KEY = 'kerno.auth.user';
const PENDING_REAUTH_KEY = 'kernote.auth.pending-reauth';

interface PendingReauth {
  id: string;
  email: string;
}

/** Raised when preserved local data belongs to a different account. */
export class AccountMismatchError extends Error {
  constructor(readonly expectedEmail: string) {
    super(`Local data belongs to ${expectedEmail}`);
    this.name = 'AccountMismatchError';
  }
}

function readPendingReauth(): PendingReauth | null {
  try {
    const raw = localStorage.getItem(PENDING_REAUTH_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as Partial<PendingReauth> | null;
    if (parsed && typeof parsed.id === 'string' && typeof parsed.email === 'string') {
      return { id: parsed.id, email: parsed.email };
    }
  } catch {
    // Ignore corrupt/unavailable storage.
  }
  return null;
}

function writePendingReauth(user: UserPublic): void {
  try {
    localStorage.setItem(PENDING_REAUTH_KEY, JSON.stringify({ id: user.id, email: user.email }));
  } catch {
    // Ignore storage failures.
  }
}

function clearPendingReauth(): void {
  try {
    localStorage.removeItem(PENDING_REAUTH_KEY);
  } catch {
    // Ignore storage failures.
  }
}

function readCachedUser(hasToken: boolean): UserPublic | null {
  if (!hasToken) return null;
  try {
    const raw = readMigratedStorage(USER_CACHE_KEY, LEGACY_USER_CACHE_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as Partial<UserPublic> | null;
    if (parsed && typeof parsed.id === 'string' && typeof parsed.email === 'string') {
      return {
        id: parsed.id,
        email: parsed.email,
        name: typeof parsed.name === 'string' ? parsed.name : null,
        email_verified: parsed.email_verified === true,
      };
    }
  } catch {
    // Ignore corrupt/unavailable storage.
  }
  return null;
}

/**
 * Optional accounts. Guests use Kernote locally (IndexedDB only, no server
 * writes). Signing in uploads the local notes/rules into the account and
 * enables sync; signing out clears the local cache so the next person starts
 * clean. The session token is a bearer token stored in localStorage.
 */
@Injectable({ providedIn: 'root' })
export class AuthService {
  private readonly api = inject(ApiClient);
  private readonly store = inject(KernoteStore);
  private readonly i18n = inject(I18nService);
  private readonly theme = inject(ThemeService);

  private readonly _user = signal<UserPublic | null>(readCachedUser(this.api.getToken() !== null));
  readonly user = this._user.asReadonly();
  readonly isAuthenticated = computed(() => this._user() !== null);

  private readonly _dialogOpen = signal(false);
  readonly dialogOpen = this._dialogOpen.asReadonly();
  private readonly _dialogMode = signal<AuthMode>('login');
  readonly dialogMode = this._dialogMode.asReadonly();
  private readonly _reauthEmail = signal<string | null>(readPendingReauth()?.email ?? null);
  /** Email whose preserved local data is waiting for re-authentication. */
  readonly reauthEmail = this._reauthEmail.asReadonly();

  constructor() {
    if (typeof window !== 'undefined') {
      window.addEventListener('online', () => {
        if (this.api.getToken() && !this._user()) void this.validateSession();
      });
    }
  }

  openDialog(mode: AuthMode = 'login'): void {
    this._dialogMode.set(mode);
    this._dialogOpen.set(true);
    if (this.api.getToken() && this._user()) void this.validateSession();
  }

  closeDialog(): void {
    this._dialogOpen.set(false);
  }

  setDialogMode(mode: AuthMode): void {
    this._dialogMode.set(mode);
  }

  /** Validate a stored token in the background; offline sessions keep their cache. */
  async validateSession(): Promise<void> {
    if (!this.api.getToken()) {
      this._user.set(null);
      return;
    }
    try {
      const user = await this.api.me();
      this.saveUser(user);
    } catch (error) {
      if (error instanceof ApiRequestError && error.status === 401) {
        await this.handleUnauthorized();
      }
      // Network errors: keep the cached user so offline use still works.
    }
  }

  async login(request: LoginRequest): Promise<void> {
    const response = await this.api.login({
      email: request.email.trim(),
      password: request.password,
    });
    await this.completeSignIn(response);
  }

  async register(request: RegisterRequest): Promise<void> {
    const response = await this.api.register({
      email: request.email.trim(),
      password: request.password,
      name: request.name?.trim() || null,
    });
    await this.completeSignIn(response);
  }

  async verifyEmail(token: string): Promise<void> {
    await this.api.verifyEmail({ token: token.trim() });
    if (this.api.getToken() && this._user()) await this.validateSession();
  }

  async resendVerification(): Promise<void> {
    await this.api.resendVerification();
  }

  async logout(): Promise<void> {
    try {
      if (this.api.getToken()) await this.api.logout();
    } catch {
      // Local sign-out must still succeed if the server is unreachable.
    }
    this.clearSession();
    clearPendingReauth();
    this._reauthEmail.set(null);
    await this.store.resetForAnonymous();
  }

  /**
   * Called when the server rejects the token mid-session. Keep the local cache
   * and outbox so unsynced work survives; the user re-authenticates on top of
   * the same store and sync resumes where it left off.
   */
  async handleUnauthorized(): Promise<void> {
    const previousUser = this._user();
    this.clearSession();
    if (previousUser) {
      writePendingReauth(previousUser);
      this._reauthEmail.set(previousUser.email);
    }
    this.openDialog('login');
  }

  errorMessage(error: unknown): string {
    if (error instanceof AccountMismatchError) {
      return this.i18n.t('auth.errorPendingAccountMismatch', {
        email: error.expectedEmail,
      });
    }
    if (error instanceof ApiRequestError) {
      if (error.status === 409 || error.code === 'conflict') {
        return this.i18n.t('auth.errorEmailExists');
      }
      if (error.status === 401) return this.i18n.t('auth.errorInvalidCredentials');
      if (error.status === 429 || error.code === 'rate_limited') {
        return this.i18n.t('auth.errorRateLimited');
      }
      if (error.status === 503 || error.code === 'email_delivery_failed') {
        return this.i18n.t('auth.errorEmailSendFailed');
      }
    }
    return this.i18n.t('auth.errorGeneric');
  }

  verificationErrorMessage(error: unknown): string {
    if (
      error instanceof ApiRequestError &&
      (error.status === 400 || error.status === 404 || error.status === 422)
    ) {
      return this.i18n.t('auth.verifyEmailInvalidBody');
    }
    return this.errorMessage(error);
  }

  private async completeSignIn(response: AuthResponse): Promise<void> {
    const pendingReauth = readPendingReauth();
    if (pendingReauth && pendingReauth.id !== response.user.id) {
      // Never upload the preserved data of one account into a different one.
      throw new AccountMismatchError(pendingReauth.email);
    }
    if (!pendingReauth) {
      // Local guest notes/rules/settings become part of the account on first sign-in.
      await this.store.adoptLocalDataForAccount({
        theme: this.theme.preference(),
        accent: this.theme.accent(),
      });
    }
    clearPendingReauth();
    this._reauthEmail.set(null);
    this.api.setToken(response.token);
    this.saveUser(response.user);
  }

  private saveUser(user: UserPublic): void {
    this._user.set(user);
    try {
      localStorage.setItem(USER_CACHE_KEY, JSON.stringify(user));
    } catch {
      // Ignore storage failures.
    }
  }

  private clearSession(): void {
    this.api.setToken(null);
    this._user.set(null);
    try {
      localStorage.removeItem(USER_CACHE_KEY);
    } catch {
      // Ignore storage failures.
    }
  }
}
