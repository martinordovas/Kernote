import { ChangeDetectionStrategy, Component, OnInit, inject, signal } from '@angular/core';
import { ActivatedRoute, RouterLink } from '@angular/router';

import { ApiRequestError } from '../../core/api.client';
import { AuthService } from '../../core/auth.service';
import { I18nService } from '../../core/i18n.service';
import { IconComponent } from '../../ui/icon';

type VerifyState = 'loading' | 'success' | 'invalid' | 'error';

/** Read the token from the fragment, with a legacy query-string fallback. */
export function extractVerificationToken(
  fragment: string | null,
  queryToken: string | null,
): string {
  const fromFragment = new URLSearchParams(fragment ?? '').get('token')?.trim();
  if (fromFragment) return fromFragment;
  return queryToken?.trim() ?? '';
}

/**
 * Landing page for confirmation email links (`/verify-email#token=...`).
 * Confirms the token with the API and refreshes the local session if signed in.
 */
@Component({
  selector: 'app-verify-email-page',
  imports: [IconComponent, RouterLink],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: './verify-email-page.html',
})
export class VerifyEmailPageComponent implements OnInit {
  private readonly route = inject(ActivatedRoute);
  private readonly auth = inject(AuthService);
  protected readonly i18n = inject(I18nService);
  protected readonly state = signal<VerifyState>('loading');
  protected readonly errorText = signal('');

  async ngOnInit(): Promise<void> {
    const snapshot = this.route.snapshot;
    const token = extractVerificationToken(snapshot.fragment, snapshot.queryParamMap.get('token'));
    if (typeof window !== 'undefined') {
      const url = new URL(window.location.href);
      url.hash = '';
      url.searchParams.delete('token');
      window.history.replaceState(window.history.state, '', `${url.pathname}${url.search}`);
    }
    if (!token) {
      this.state.set('invalid');
      return;
    }
    try {
      await this.auth.verifyEmail(token);
      this.state.set('success');
    } catch (error) {
      if (error instanceof ApiRequestError && [400, 404, 422].includes(error.status)) {
        this.state.set('invalid');
      } else {
        this.errorText.set(this.auth.verificationErrorMessage(error));
        this.state.set('error');
      }
    }
  }
}
