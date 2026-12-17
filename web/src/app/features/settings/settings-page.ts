import {
  ChangeDetectionStrategy,
  Component,
  OnDestroy,
  computed,
  effect,
  inject,
  signal,
} from '@angular/core';

import { APP_VERSION } from '../../core/app-version';
import { AuthService } from '../../core/auth.service';
import { BrowserNotificationService } from '../../core/browser-notification.service';
import { I18nService, type MessageKey } from '../../core/i18n.service';
import { KernoteStore } from '../../core/kernote-store';
import { SyncService } from '../../core/sync.service';
import { ThemeService, type AccentColor, type ThemePreference } from '../../core/theme.service';
import { IconComponent, type IconName } from '../../ui/icon';

type SyncTone = 'ok' | 'pending' | 'syncing' | 'error' | 'offline';

/** Wait before showing transient sync states (Syncing…, errors, pending). */
const SYNC_STATUS_DELAY_MS = 1500;

interface ThemeOption {
  value: ThemePreference;
  labelKey: MessageKey;
  icon: IconName;
}

interface AccentOption {
  value: AccentColor;
  labelKey: MessageKey;
}

interface StatCard {
  labelKey: MessageKey;
  value: number;
}

/**
 * User-facing settings: synchronization, appearance (theme + accent color),
 * browser notifications, and language. Technical details (storage stats,
 * export, OpenAPI contract) live in a collapsed Developer tools disclosure.
 */
@Component({
  selector: 'app-settings-page',
  imports: [IconComponent],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: './settings-page.html',
})
export class SettingsPageComponent implements OnDestroy {
  protected readonly i18n = inject(I18nService);
  protected readonly store = inject(KernoteStore);
  protected readonly sync = inject(SyncService);
  protected readonly auth = inject(AuthService);
  protected readonly theme = inject(ThemeService);
  protected readonly notifications = inject(BrowserNotificationService);

  protected readonly appVersion = APP_VERSION;
  protected readonly exported = signal(false);
  protected readonly developerOpen = signal(false);

  protected readonly themeOptions: ThemeOption[] = [
    { value: 'system', labelKey: 'settings.appearance.system', icon: 'contrast' },
    { value: 'light', labelKey: 'settings.appearance.light', icon: 'sun' },
    { value: 'dark', labelKey: 'settings.appearance.dark', icon: 'moon' },
  ];

  protected readonly accentOptions: AccentOption[] = [
    { value: 'emerald', labelKey: 'accent.emerald' },
    { value: 'blue', labelKey: 'accent.blue' },
    { value: 'violet', labelKey: 'accent.violet' },
    { value: 'rose', labelKey: 'accent.rose' },
    { value: 'amber', labelKey: 'accent.amber' },
  ];

  private readonly rawTone = computed<SyncTone>(() => {
    if (!this.auth.isAuthenticated()) return 'ok';
    const status = this.sync.status();
    if (!this.sync.online() || status === 'offline') return 'offline';
    if (status === 'syncing') return 'syncing';
    if (status === 'error') return 'error';
    return this.sync.pendingCount() > 0 ? 'pending' : 'ok';
  });

  /**
   * Debounced tone shown in Settings. A normal fast sync never flashes
   * "Syncing…" or a transient error; sustained states appear after the delay.
   */
  protected readonly displayedTone = signal<SyncTone>('ok');
  private toneTimer: ReturnType<typeof setTimeout> | null = null;

  constructor() {
    effect(() => {
      const target = this.rawTone();
      if (target === this.displayedTone()) {
        if (this.toneTimer !== null) {
          clearTimeout(this.toneTimer);
          this.toneTimer = null;
        }
        return;
      }
      if (this.toneTimer !== null) clearTimeout(this.toneTimer);
      this.toneTimer = setTimeout(() => {
        this.toneTimer = null;
        this.displayedTone.set(target);
      }, SYNC_STATUS_DELAY_MS);
    });
  }

  ngOnDestroy(): void {
    if (this.toneTimer !== null) clearTimeout(this.toneTimer);
  }

  protected readonly accentLabel = computed(() => {
    const active = this.theme.accent();
    const option = this.accentOptions.find((candidate) => candidate.value === active);
    return this.i18n.t(option?.labelKey ?? 'accent.emerald');
  });

  protected readonly syncLabel = computed(() => {
    const pending = this.sync.pendingCount();
    switch (this.displayedTone()) {
      case 'offline':
        return pending > 0
          ? this.i18n.t('settings.sync.offlinePending', { count: pending })
          : this.i18n.t('settings.sync.offline');
      case 'syncing':
        return this.i18n.t('settings.sync.syncing');
      case 'error':
        return pending > 0
          ? this.i18n.t('settings.sync.syncFailedPending', { count: pending })
          : this.i18n.t('settings.sync.syncFailed');
      case 'pending':
        return this.i18n.t('settings.sync.pending', { count: pending });
      case 'ok':
        return this.sync.lastSyncedAt()
          ? this.i18n.t('settings.sync.synced')
          : this.i18n.t('settings.sync.neverSynced');
    }
  });

  protected readonly syncDetail = computed(() => {
    if (this.displayedTone() === 'error') {
      const pending = this.sync.pendingCount();
      const summary =
        pending > 0
          ? this.i18n.t('settings.sync.syncFailedPending', { count: pending })
          : this.i18n.t('settings.sync.syncFailed');
      const detail = this.sync.errorMessage();
      return detail
        ? this.i18n.t('settings.sync.syncFailedWithDetail', { summary, detail })
        : summary;
    }
    const last = this.sync.lastSyncedAt();
    return last
      ? this.i18n.t('settings.sync.lastSynced', {
          time: this.i18n.formatCompactDateTime(last),
        })
      : this.i18n.t('settings.sync.neverSynced');
  });

  protected readonly permissionLabel = computed(() => {
    switch (this.notifications.permission()) {
      case 'granted':
        return this.i18n.t('settings.notifications.enabled');
      case 'denied':
        return this.i18n.t('settings.notifications.blocked');
      case 'unsupported':
        return this.i18n.t('settings.notifications.unsupported');
      default:
        return this.i18n.t('settings.notifications.off');
    }
  });

  protected readonly statCards = computed<StatCard[]>(() => {
    const items = this.store.items();
    const labels = new Set<string>();
    for (const item of items) {
      if (item.archived) continue;
      for (const label of item.labels ?? []) labels.add(label.toLowerCase());
    }
    return [
      { labelKey: 'settings.storage.items', value: items.length },
      { labelKey: 'settings.storage.labels', value: labels.size },
      { labelKey: 'settings.storage.rules', value: this.store.rules().length },
      { labelKey: 'settings.storage.notifications', value: this.store.notifications().length },
    ];
  });

  protected exportData(): void {
    const payload = {
      exported_at: new Date().toISOString(),
      items: this.store.items(),
      rules: this.store.rules(),
      notifications: this.store.notifications(),
    };
    const blob = new Blob([JSON.stringify(payload, null, 2)], { type: 'application/json' });
    const url = URL.createObjectURL(blob);
    const anchor = document.createElement('a');
    anchor.href = url;
    anchor.download = `kernote-backup-${new Date().toISOString().slice(0, 10)}.json`;
    document.body.appendChild(anchor);
    anchor.click();
    anchor.remove();
    URL.revokeObjectURL(url);
    this.exported.set(true);
  }
}
