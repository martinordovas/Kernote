import { extractVerificationToken } from './verify-email-page';

describe('extractVerificationToken', () => {
  it('reads the token from the URL fragment', () => {
    expect(extractVerificationToken('token=abc123', null)).toBe('abc123');
    expect(extractVerificationToken('foo=1&token=abc123', '')).toBe('abc123');
  });

  it('falls back to the legacy query-string token when the fragment has none', () => {
    expect(extractVerificationToken(null, 'legacy-token')).toBe('legacy-token');
    expect(extractVerificationToken('', 'legacy-token')).toBe('legacy-token');
  });

  it('returns an empty string when neither source contains a token', () => {
    expect(extractVerificationToken(null, null)).toBe('');
    expect(extractVerificationToken('token=', null)).toBe('');
  });
});
