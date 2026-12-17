import { TestBed } from '@angular/core/testing';

import { ApiClient, ApiRequestError } from './api.client';
import type { AuthResponse, UserPublic } from './api.models';
import { AccountMismatchError, AuthService } from './auth.service';
import { KernoteStore } from './kernote-store';
import { ThemeService } from './theme.service';

const USER_ONE: UserPublic = {
  id: 'user-1',
  email: 'one@example.com',
  name: 'One',
  email_verified: true,
};

const USER_TWO: UserPublic = {
  id: 'user-2',
  email: 'two@example.com',
  name: 'Two',
  email_verified: true,
};

const PENDING_REAUTH_KEY = 'kernote.auth.pending-reauth';
const USER_CACHE_KEY = 'kernote.auth.user';

function authResponse(user: UserPublic, token = 'new-token'): AuthResponse {
  return { token, user };
}

describe('AuthService session expiry', () => {
  let api: {
    getToken: ReturnType<typeof vi.fn>;
    setToken: ReturnType<typeof vi.fn>;
    login: ReturnType<typeof vi.fn>;
    register: ReturnType<typeof vi.fn>;
    logout: ReturnType<typeof vi.fn>;
    me: ReturnType<typeof vi.fn>;
    verifyEmail: ReturnType<typeof vi.fn>;
    resendVerification: ReturnType<typeof vi.fn>;
  };
  let store: {
    resetForAnonymous: ReturnType<typeof vi.fn>;
    adoptLocalDataForAccount: ReturnType<typeof vi.fn>;
  };
  let token: string | null;

  beforeEach(() => {
    localStorage.clear();
    token = null;
    api = {
      getToken: vi.fn(() => token),
      setToken: vi.fn((next: string | null) => {
        token = next;
      }),
      login: vi.fn(),
      register: vi.fn(),
      logout: vi.fn().mockResolvedValue(undefined),
      me: vi.fn(),
      verifyEmail: vi.fn(),
      resendVerification: vi.fn(),
    };
    store = {
      resetForAnonymous: vi.fn().mockResolvedValue(undefined),
      adoptLocalDataForAccount: vi.fn().mockResolvedValue(undefined),
    };
    TestBed.configureTestingModule({
      providers: [
        { provide: ApiClient, useValue: api },
        { provide: KernoteStore, useValue: store },
        {
          provide: ThemeService,
          useValue: { preference: () => 'system', accent: () => 'emerald' },
        },
      ],
    });
  });

  function seedCachedSession(user: UserPublic): void {
    token = 'expired-token';
    localStorage.setItem(USER_CACHE_KEY, JSON.stringify(user));
  }

  it('preserves local data on 401 and resumes the same account without re-adopting', async () => {
    seedCachedSession(USER_ONE);
    const auth = TestBed.inject(AuthService);
    expect(auth.user()?.id).toBe(USER_ONE.id);

    await auth.handleUnauthorized();

    expect(store.resetForAnonymous).not.toHaveBeenCalled();
    expect(api.setToken).toHaveBeenCalledWith(null);
    expect(auth.user()).toBeNull();
    expect(auth.dialogOpen()).toBe(true);
    expect(auth.dialogMode()).toBe('login');
    expect(auth.reauthEmail()).toBe(USER_ONE.email);
    expect(localStorage.getItem(PENDING_REAUTH_KEY)).toContain(USER_ONE.id);

    api.login.mockResolvedValue(authResponse(USER_ONE));
    await auth.login({ email: USER_ONE.email, password: 'password123' });

    expect(store.adoptLocalDataForAccount).not.toHaveBeenCalled();
    expect(store.resetForAnonymous).not.toHaveBeenCalled();
    expect(token).toBe('new-token');
    expect(auth.user()).toEqual(USER_ONE);
    expect(auth.reauthEmail()).toBeNull();
    expect(localStorage.getItem(PENDING_REAUTH_KEY)).toBeNull();
  });

  it('preserves data when startup session validation returns 401', async () => {
    seedCachedSession(USER_ONE);
    const auth = TestBed.inject(AuthService);
    api.me.mockRejectedValue(new ApiRequestError(401, 'unauthorized', 'authentication required'));

    await auth.validateSession();

    expect(store.resetForAnonymous).not.toHaveBeenCalled();
    expect(store.adoptLocalDataForAccount).not.toHaveBeenCalled();
    expect(auth.reauthEmail()).toBe(USER_ONE.email);
    expect(auth.dialogOpen()).toBe(true);
  });

  it('rejects signing into a different account while preserved local data exists', async () => {
    seedCachedSession(USER_ONE);
    const auth = TestBed.inject(AuthService);
    await auth.handleUnauthorized();
    api.login.mockResolvedValue(authResponse(USER_TWO));

    await expect(
      auth.login({ email: USER_TWO.email, password: 'password123' }),
    ).rejects.toBeInstanceOf(AccountMismatchError);

    expect(store.adoptLocalDataForAccount).not.toHaveBeenCalled();
    expect(store.resetForAnonymous).not.toHaveBeenCalled();
    expect(token).toBeNull();
    expect(auth.user()).toBeNull();
    expect(auth.reauthEmail()).toBe(USER_ONE.email);
    expect(localStorage.getItem(PENDING_REAUTH_KEY)).toContain(USER_ONE.id);
  });

  it('maps rate-limit errors to a localized auth message', () => {
    const auth = TestBed.inject(AuthService);
    const message = auth.errorMessage(new ApiRequestError(429, 'rate_limited', 'too many'));
    expect(message).toContain('Too many attempts');
  });

  it('adopts guest data on a normal first sign-in and clears it on explicit logout', async () => {
    const auth = TestBed.inject(AuthService);
    api.login.mockResolvedValue(authResponse(USER_TWO));
    await auth.login({ email: USER_TWO.email, password: 'password123' });
    expect(store.adoptLocalDataForAccount).toHaveBeenCalledTimes(1);

    await auth.logout();

    expect(store.resetForAnonymous).toHaveBeenCalledTimes(1);
    expect(auth.user()).toBeNull();
    expect(token).toBeNull();
    expect(auth.reauthEmail()).toBeNull();
    expect(localStorage.getItem(PENDING_REAUTH_KEY)).toBeNull();
  });
});
