/// Settings: synchronization status and manual sync, account management,
/// appearance, server URL, notifications, and about.
library;

import 'package:material_ui/material_ui.dart';

import '../../core/app_services.dart';
import '../../core/i18n/format.dart';
import '../../core/i18n/strings.dart';
import '../../core/models/enums.dart';
import '../../core/sync/sync_service.dart';
import '../auth/auth_sheet.dart';
import '../shell.dart';
import '../widgets/select_field.dart';

class SettingsPage extends StatelessWidget {
  const SettingsPage({super.key});

  @override
  Widget build(BuildContext context) {
    final i18n = AppServices.i18n;
    final theme = Theme.of(context);
    return Scaffold(
      appBar: AppBar(
        title: Text(i18n.t('settings.title')),
        actions: const [TopBarActions()],
      ),
      body: ListView(
        padding: const EdgeInsets.fromLTRB(16, 8, 16, 96),
        children: [
          _Section(
            title: i18n.t('settings.sync.title'),
            child: _SyncSection(),
          ),
          const SizedBox(height: 12),
          _Section(
            title: i18n.t('auth.accountTitle'),
            child: _AccountSection(),
          ),
          const SizedBox(height: 12),
          _Section(
            title: i18n.t('settings.appearance.title'),
            child: _AppearanceSection(),
          ),
          const SizedBox(height: 12),
          _Section(
            title: i18n.t('settings.notifications.title'),
            child: _NotificationSettingsSection(),
          ),
          const SizedBox(height: 12),
          _Section(
            title: i18n.t('settings.server.title'),
            child: _ServerSection(),
          ),
          const SizedBox(height: 12),
          _Section(
            title: i18n.t('settings.about.title'),
            child: Padding(
              padding: const EdgeInsets.symmetric(vertical: 8),
              child: Text(
                i18n.t('settings.about.version', {'version': '0.1.0'}),
                style: theme.textTheme.bodyMedium
                    ?.copyWith(color: theme.colorScheme.onSurfaceVariant),
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _Section extends StatelessWidget {
  const _Section({required this.title, required this.child});

  final String title;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(title, style: theme.textTheme.titleSmall),
            const SizedBox(height: 8),
            child,
          ],
        ),
      ),
    );
  }
}

class _SyncSection extends StatelessWidget {
  @override
  Widget build(BuildContext context) {
    final services = ServicesScope.of(context);
    final i18n = AppServices.i18n;
    final theme = Theme.of(context);
    return ListenableBuilder(
      listenable:
          Listenable.merge([services.sync, services.store, services.auth]),
      builder: (context, _) {
        final sync = services.sync;
        final pending = sync.pendingCount;
        final statusText = _syncStatusText(i18n, sync.status, pending);
        final detail = sync.errorMessage;
        final lastSynced = services.store.lastSyncedAt;

        if (!services.auth.isAuthenticated) {
          return Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(i18n.t('settings.sync.signInToSync')),
              const SizedBox(height: 8),
              FilledButton(
                onPressed: () => showAuthSheet(context),
                child: Text(i18n.t('auth.signIn')),
              ),
            ],
          );
        }
        return Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(i18n.t('settings.sync.status'),
                style: theme.textTheme.labelMedium),
            const SizedBox(height: 2),
            Text(statusText, style: theme.textTheme.bodyLarge),
            if (detail != null && sync.status == SyncStatus.error)
              Padding(
                padding: const EdgeInsets.only(top: 4),
                child: Text(
                  detail,
                  style: theme.textTheme.bodySmall
                      ?.copyWith(color: theme.colorScheme.error),
                ),
              ),
            const SizedBox(height: 2),
            Text(
              lastSynced == null
                  ? i18n.t('settings.sync.neverSynced')
                  : i18n.t('settings.sync.lastSynced',
                      {'time': formatDateTime(i18n, lastSynced)}),
              style: theme.textTheme.bodySmall
                  ?.copyWith(color: theme.colorScheme.onSurfaceVariant),
            ),
            const SizedBox(height: 8),
            FilledButton(
              onPressed: sync.status == SyncStatus.syncing
                  ? null
                  : () => services.sync.syncNow(),
              child: Text(i18n.t('settings.sync.syncNow')),
            ),
          ],
        );
      },
    );
  }

  String _syncStatusText(I18n i18n, SyncStatus status, int pending) {
    switch (status) {
      case SyncStatus.syncing:
        return i18n.t('settings.sync.syncing');
      case SyncStatus.offline:
        return pending > 0
            ? i18n.t('settings.sync.offlinePending', {'count': '$pending'})
            : i18n.t('settings.sync.offline');
      case SyncStatus.error:
        return pending > 0
            ? i18n.t('settings.sync.syncFailedPending', {'count': '$pending'})
            : i18n.t('settings.sync.syncFailed');
      case SyncStatus.idle:
        return pending > 0
            ? i18n.t('settings.sync.pending', {'count': '$pending'})
            : i18n.t('settings.sync.synced');
    }
  }
}

class _AccountSection extends StatelessWidget {
  @override
  Widget build(BuildContext context) {
    final services = ServicesScope.of(context);
    final i18n = AppServices.i18n;
    final theme = Theme.of(context);
    return ListenableBuilder(
      listenable: services.auth,
      builder: (context, _) {
        final user = services.auth.user;
        if (user == null) {
          return FilledButton(
            onPressed: () => showAuthSheet(context),
            child: Text(i18n.t('auth.signIn')),
          );
        }
        return Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(user.email, style: theme.textTheme.bodyLarge),
            if (!user.emailVerified) ...[
              const SizedBox(height: 4),
              Text(
                i18n.t('auth.emailNotVerifiedBody'),
                style: theme.textTheme.bodySmall
                    ?.copyWith(color: theme.colorScheme.onSurfaceVariant),
              ),
              const SizedBox(height: 8),
              FilledButton.tonal(
                onPressed: () => services.auth.resendVerification(),
                child: Text(i18n.t('auth.resendVerification')),
              ),
            ] else
              Padding(
                padding: const EdgeInsets.only(top: 4),
                child: Text(
                  i18n.t('auth.emailVerified'),
                  style: theme.textTheme.bodySmall
                      ?.copyWith(color: theme.colorScheme.primary),
                ),
              ),
            const SizedBox(height: 8),
            Align(
              alignment: Alignment.centerLeft,
              child: OutlinedButton(
                onPressed: () => _signOut(context),
                child: Text(i18n.t('auth.signOut')),
              ),
            ),
          ],
        );
      },
    );
  }

  Future<void> _signOut(BuildContext context) async {
    final services = ServicesScope.of(context);
    final i18n = AppServices.i18n;
    if (services.store.outboxCount > 0) {
      ScaffoldMessenger.of(context).showSnackBar(SnackBar(
        content: Text(
          i18n.t('auth.errorSignOutPending',
              {'count': '${services.store.outboxCount}'}),
        ),
      ));
      return;
    }
    await services.auth.logout();
  }
}

class _AppearanceSection extends StatelessWidget {
  @override
  Widget build(BuildContext context) {
    final services = ServicesScope.of(context);
    final i18n = AppServices.i18n;
    return ListenableBuilder(
      listenable: services.theme,
      builder: (context, _) {
        final theme = services.theme;
        return Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            SelectField<ThemePreference>(
              label: i18n.t('settings.appearance.themeLabel'),
              value: theme.preference,
              options: [
                SelectOption(ThemePreference.system,
                    i18n.t('settings.appearance.system')),
                SelectOption(
                    ThemePreference.light, i18n.t('settings.appearance.light')),
                SelectOption(
                    ThemePreference.dark, i18n.t('settings.appearance.dark')),
              ],
              onChanged: (value) => theme.setPreference(value),
            ),
            const SizedBox(height: 12),
            Text(i18n.t('settings.appearance.accentLabel'),
                style: Theme.of(context).textTheme.labelMedium),
            const SizedBox(height: 8),
            Wrap(
              spacing: 12,
              children: [
                for (final accent in AccentColor.values)
                  InkWell(
                    customBorder: const CircleBorder(),
                    onTap: () => theme.setAccent(accent),
                    child: Tooltip(
                      message: i18n.t('accent.${accent.name}'),
                      child: Container(
                        width: 36,
                        height: 36,
                        decoration: BoxDecoration(
                          shape: BoxShape.circle,
                          color: _accentSwatch(accent),
                          border: theme.accent == accent
                              ? Border.all(
                                  color:
                                      Theme.of(context).colorScheme.onSurface,
                                  width: 2.5)
                              : null,
                        ),
                      ),
                    ),
                  ),
              ],
            ),
          ],
        );
      },
    );
  }

  Color _accentSwatch(AccentColor accent) {
    switch (accent) {
      case AccentColor.emerald:
        return const Color(0xFF2EA043);
      case AccentColor.blue:
        return const Color(0xFF2563EB);
      case AccentColor.violet:
        return const Color(0xFF7C3AED);
      case AccentColor.rose:
        return const Color(0xFFE11D48);
      case AccentColor.amber:
        return const Color(0xFFD97706);
    }
  }
}

class _NotificationSettingsSection extends StatelessWidget {
  @override
  Widget build(BuildContext context) {
    final services = ServicesScope.of(context);
    final i18n = AppServices.i18n;
    return ListenableBuilder(
      listenable: services.notifications,
      builder: (context, _) {
        final supported = services.notifications.supported;
        return Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(supported
                ? i18n.t('settings.notifications.enabled')
                : i18n.t('settings.notifications.off')),
            const SizedBox(height: 8),
            Wrap(
              spacing: 8,
              children: [
                FilledButton.tonal(
                  onPressed: supported
                      ? () => services.notifications.requestPermission()
                      : null,
                  child: Text(i18n.t('settings.notifications.enable')),
                ),
                OutlinedButton(
                  onPressed: supported
                      ? () => services.notifications.showTest()
                      : null,
                  child: Text(i18n.t('settings.notifications.test')),
                ),
              ],
            ),
          ],
        );
      },
    );
  }
}

class _ServerSection extends StatefulWidget {
  @override
  State<_ServerSection> createState() => _ServerSectionState();
}

class _ServerSectionState extends State<_ServerSection> {
  final TextEditingController _controller = TextEditingController();
  bool _testing = false;
  bool _loadedInitialUrl = false;

  // InheritedWidget lookups (ServicesScope) are only legal from
  // didChangeDependencies onward, never from initState.
  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (!_loadedInitialUrl) {
      _loadedInitialUrl = true;
      _controller.text = ServicesScope.of(context).apiConfig.serverUrl;
    }
  }

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final services = ServicesScope.of(context);
    final i18n = AppServices.i18n;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        TextField(
          controller: _controller,
          keyboardType: TextInputType.url,
          decoration: InputDecoration(
            labelText: i18n.t('settings.server.urlLabel'),
            helperText: i18n.t('settings.server.urlHint'),
          ),
        ),
        const SizedBox(height: 8),
        Wrap(
          spacing: 8,
          children: [
            FilledButton(
              onPressed: _testing ? null : () => _save(services),
              child: Text(i18n.t('settings.server.save')),
            ),
            OutlinedButton(
              onPressed: _testing ? null : () => _test(services),
              child: Text(i18n.t('settings.sync.syncNow')),
            ),
          ],
        ),
      ],
    );
  }

  Future<void> _save(AppServices services) async {
    final messenger = ScaffoldMessenger.of(context);
    final i18n = AppServices.i18n;
    await services.apiConfig.setServerUrl(_controller.text);
    messenger
        .showSnackBar(SnackBar(content: Text(i18n.t('settings.server.saved'))));
  }

  Future<void> _test(AppServices services) async {
    final messenger = ScaffoldMessenger.of(context);
    final i18n = AppServices.i18n;
    setState(() => _testing = true);
    final oldUrl = services.apiConfig.serverUrl;
    try {
      await services.apiConfig.setServerUrl(_controller.text);
      final health = await services.api.health();
      messenger.showSnackBar(SnackBar(
        content: Text(
            i18n.t('settings.server.version', {'version': health.version})),
      ));
    } catch (_) {
      await services.apiConfig.setServerUrl(oldUrl);
      _controller.text = oldUrl;
      messenger.showSnackBar(
          SnackBar(content: Text(i18n.t('settings.server.unreachable'))));
    } finally {
      if (mounted) setState(() => _testing = false);
    }
  }
}
