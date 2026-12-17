import {
  AfterViewInit,
  ChangeDetectionStrategy,
  Component,
  ElementRef,
  HostListener,
  OnDestroy,
  OnInit,
  computed,
  inject,
  signal,
  viewChild,
} from '@angular/core';

import { AuthService, type AuthMode } from '../../core/auth.service';
import { I18nService } from '../../core/i18n.service';
import { SyncService } from '../../core/sync.service';
import { IconComponent } from '../../ui/icon';
import { OVERLAY_EXIT_MS, exitDelay } from '../../ui/motion';

/**
 * Optional account dialog: sign in / create account form for guests, or the
 * account summary with sign out when authenticated.
 */
@Component({
  selector: 'app-auth-dialog',
  imports: [IconComponent],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: './auth-dialog.html',
})
export class AuthDialogComponent implements OnInit, AfterViewInit, OnDestroy {
  protected readonly auth = inject(AuthService);
  protected readonly i18n = inject(I18nService);
  private readonly sync = inject(SyncService);
  private readonly dialogPanel = viewChild<ElementRef<HTMLElement>>('dialogPanel');

  protected readonly mode = computed<AuthMode>(() => this.auth.dialogMode());
  protected readonly name = signal('');
  protected readonly email = signal(this.auth.reauthEmail() ?? '');
  protected readonly password = signal('');
  protected readonly confirmPassword = signal('');
  protected readonly showPassword = signal(false);
  protected readonly showConfirmPassword = signal(false);
  protected readonly error = signal<string | null>(null);
  protected readonly submitting = signal(false);
  protected readonly signingOut = signal(false);
  protected readonly resending = signal(false);
  protected readonly resendNotice = signal<string | null>(null);
  protected readonly resendFailed = signal(false);
  protected readonly closing = signal(false);

  private readonly closingContent = signal<'guest' | 'account' | null>(null);
  protected readonly showAccount = computed(() => {
    const locked = this.closingContent();
    if (locked === 'account') return true;
    if (locked === 'guest') return false;
    return this.auth.isAuthenticated();
  });

  protected readonly initials = computed(() => {
    const user = this.auth.user();
    if (!user) return '';
    const source = (user.name?.trim() || user.email.trim()).trim();
    const parts = source.split(/\s+/).filter(Boolean);
    const letters =
      parts.length > 1 ? `${parts[0][0]}${parts[1][0]}` : source.slice(0, 2).toUpperCase();
    return letters.toUpperCase();
  });

  private previousBodyOverflow: string | null = null;
  private focusTimer: ReturnType<typeof setTimeout> | null = null;
  private closeTimer: ReturnType<typeof setTimeout> | null = null;

  ngOnInit(): void {
    if (typeof document !== 'undefined') {
      this.previousBodyOverflow = document.body.style.overflow;
      document.body.style.overflow = 'hidden';
    }
  }

  ngAfterViewInit(): void {
    this.focusTimer = setTimeout(() => {
      const root = this.dialogPanel()?.nativeElement;
      root?.querySelector<HTMLElement>('[data-autofocus]')?.focus();
    }, 0);
  }

  ngOnDestroy(): void {
    if (this.focusTimer !== null) clearTimeout(this.focusTimer);
    if (this.closeTimer !== null) clearTimeout(this.closeTimer);
    if (typeof document !== 'undefined' && this.previousBodyOverflow !== null) {
      document.body.style.overflow = this.previousBodyOverflow;
    }
  }

  @HostListener('document:keydown.escape')
  protected onEscape(): void {
    if (!this.submitting() && !this.signingOut()) this.close();
  }

  protected onBackdrop(event: MouseEvent): void {
    if (event.target === event.currentTarget && !this.submitting() && !this.signingOut()) {
      this.close();
    }
  }

  protected close(): void {
    if (this.closing()) return;
    this.closing.set(true);
    const action = () => this.auth.closeDialog();
    const delay = exitDelay(OVERLAY_EXIT_MS);
    if (delay === 0) {
      action();
      return;
    }
    if (this.closeTimer !== null) clearTimeout(this.closeTimer);
    this.closeTimer = setTimeout(() => {
      this.closeTimer = null;
      action();
    }, delay);
  }

  protected setMode(mode: AuthMode): void {
    this.auth.setDialogMode(mode);
    this.error.set(null);
    this.resendNotice.set(null);
    this.password.set('');
    this.confirmPassword.set('');
    this.showPassword.set(false);
    this.showConfirmPassword.set(false);
  }

  protected togglePasswordVisibility(): void {
    this.showPassword.update((visible) => !visible);
  }

  protected toggleConfirmPasswordVisibility(): void {
    this.showConfirmPassword.update((visible) => !visible);
  }

  protected setName(event: Event): void {
    this.name.set((event.target as HTMLInputElement).value);
    if (this.error()) this.error.set(null);
  }

  protected setEmail(event: Event): void {
    this.email.set((event.target as HTMLInputElement).value);
    if (this.error()) this.error.set(null);
  }

  protected setPassword(event: Event): void {
    this.password.set((event.target as HTMLInputElement).value);
    if (this.error()) this.error.set(null);
  }

  protected setConfirmPassword(event: Event): void {
    this.confirmPassword.set((event.target as HTMLInputElement).value);
    if (this.error()) this.error.set(null);
  }

  protected async submit(event: Event): Promise<void> {
    event.preventDefault();
    if (this.submitting()) return;
    this.error.set(null);
    const email = this.email().trim();
    const password = this.password();
    const mode = this.mode();

    if (!email) {
      this.error.set(this.i18n.t('auth.errorEmailRequired'));
      return;
    }
    if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(email)) {
      this.error.set(this.i18n.t('auth.errorEmailInvalid'));
      return;
    }
    if (mode === 'register') {
      if (password.length < 8) {
        this.error.set(this.i18n.t('auth.errorPasswordShort'));
        return;
      }
      const confirmPassword = this.confirmPassword();
      if (!confirmPassword) {
        this.error.set(this.i18n.t('auth.errorConfirmPasswordRequired'));
        return;
      }
      if (confirmPassword !== password) {
        this.error.set(this.i18n.t('auth.errorPasswordMismatch'));
        return;
      }
    } else if (!password) {
      this.error.set(this.i18n.t('auth.errorPasswordRequired'));
      return;
    }

    this.submitting.set(true);
    try {
      if (mode === 'register') {
        await this.auth.register({
          email,
          password,
          name: this.name().trim() || null,
        });
        // Keep the dialog open on the account view so the pending email
        // confirmation notice (and resend action) is immediately visible.
        this.resendNotice.set(null);
        this.resendFailed.set(false);
        this.password.set('');
        this.confirmPassword.set('');
        this.showPassword.set(false);
        this.showConfirmPassword.set(false);
      } else {
        await this.auth.login({ email, password });
        this.closingContent.set('guest');
        this.close();
      }
    } catch (error) {
      this.error.set(this.auth.errorMessage(error));
    } finally {
      if (!this.closing()) this.submitting.set(false);
    }
  }

  protected async resendVerification(): Promise<void> {
    if (this.resending()) return;
    this.resendNotice.set(null);
    this.resending.set(true);
    try {
      await this.auth.resendVerification();
      this.resendFailed.set(false);
      this.resendNotice.set(this.i18n.t('auth.verificationResent'));
    } catch (error) {
      this.resendFailed.set(true);
      this.resendNotice.set(this.auth.errorMessage(error));
    } finally {
      this.resending.set(false);
    }
  }

  protected async signOut(): Promise<void> {
    if (this.signingOut()) return;
    this.error.set(null);
    this.signingOut.set(true);
    try {
      if (this.sync.pendingCount() > 0) {
        await this.sync.syncNow();
        const remaining = this.sync.pendingCount();
        if (remaining > 0) {
          this.error.set(this.i18n.t('auth.errorSignOutPending', { count: remaining }));
          return;
        }
      }
      await this.auth.logout();
      this.closingContent.set('account');
      this.close();
    } catch (error) {
      this.error.set(this.auth.errorMessage(error));
    } finally {
      if (!this.closing()) this.signingOut.set(false);
    }
  }
}
