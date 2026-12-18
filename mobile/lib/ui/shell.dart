/// Application shell: bottom navigation plus per-page content. Each page owns
/// its top bar (search on Notes, bell + account actions everywhere).
library;

import 'package:material_ui/material_ui.dart';

import '../core/app_services.dart';
import 'auth/auth_sheet.dart';
import 'due/due_page.dart';
import 'labels/labels_page.dart';
import 'notes/notes_page.dart';
import 'notifications/notifications_page.dart';
import 'rules/rules_page.dart';
import 'services_scope.dart';
import 'settings/settings_page.dart';

export 'services_scope.dart';

class AppShell extends StatefulWidget {
  const AppShell({super.key, required this.services});

  final AppServices services;

  @override
  State<AppShell> createState() => _AppShellState();
}

class _AppShellState extends State<AppShell> {
  int _index = 0;
  final ValueNotifier<String?> _notesLabelFilter = ValueNotifier<String?>(null);

  @override
  void dispose() {
    _notesLabelFilter.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final services = widget.services;
    final i18n = AppServices.i18n;
    return ServicesScope(
      services: services,
      child: NotesFilterRequest(
        onOpenNotesWithLabel: (label) {
          setState(() => _index = 0);
          _notesLabelFilter.value = label;
        },
        child: Scaffold(
          body: IndexedStack(
            index: _index,
            children: [
              NotesPage(
                  key: notesPageKey, labelFilterNotifier: _notesLabelFilter),
              const DuePage(),
              const LabelsPage(),
              const RulesPage(),
              const SettingsPage(),
            ],
          ),
          bottomNavigationBar: NavigationBar(
            selectedIndex: _index,
            onDestinationSelected: (index) {
              setState(() => _index = index);
              if (index == 0) {
                WidgetsBinding.instance.addPostFrameCallback((_) {
                  if (mounted) {
                    quickCaptureFocusKey.currentState?.requestFocus();
                  }
                });
              }
            },
            destinations: [
              NavigationDestination(
                icon: const Icon(Icons.lightbulb_outline),
                selectedIcon: const Icon(Icons.lightbulb),
                label: i18n.t('nav.notes'),
              ),
              NavigationDestination(
                icon: const Icon(Icons.event_outlined),
                selectedIcon: const Icon(Icons.event),
                label: i18n.t('nav.due'),
              ),
              NavigationDestination(
                icon: const Icon(Icons.label_outline),
                selectedIcon: const Icon(Icons.label),
                label: i18n.t('nav.labels'),
              ),
              NavigationDestination(
                icon: const Icon(Icons.auto_awesome_outlined),
                selectedIcon: const Icon(Icons.auto_awesome),
                label: i18n.t('nav.rules'),
              ),
              NavigationDestination(
                icon: const Icon(Icons.settings_outlined),
                selectedIcon: const Icon(Icons.settings),
                label: i18n.t('nav.settings'),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

/// Shared top bar row (bell with unread badge + account avatar).
class TopBarActions extends StatelessWidget {
  const TopBarActions({super.key});

  @override
  Widget build(BuildContext context) {
    final services = ServicesScope.of(context);
    final i18n = AppServices.i18n;
    return ListenableBuilder(
      listenable: Listenable.merge([services.store, services.auth]),
      builder: (context, _) {
        final unread = services.store.unreadNotifications;
        return Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            IconButton(
              tooltip: unread > 0
                  ? i18n.t('notifications.bellUnread', {'count': '$unread'})
                  : i18n.t('notifications.bellLabel'),
              icon: Badge(
                isLabelVisible: unread > 0,
                label: Text('$unread'),
                child: const Icon(Icons.notifications_outlined),
              ),
              onPressed: () {
                Navigator.of(context).push(
                  MaterialPageRoute<void>(
                    builder: (_) => const NotificationsPage(),
                  ),
                );
              },
            ),
            IconButton(
              tooltip: i18n.t('account.avatarLabel'),
              icon: CircleAvatar(
                radius: 14,
                child: services.auth.isAuthenticated
                    ? Text(
                        _initial(services.auth.user),
                        style: const TextStyle(fontSize: 13),
                      )
                    : const Icon(Icons.person_outline, size: 16),
              ),
              onPressed: () => showAuthSheet(context),
            ),
            const SizedBox(width: 4),
          ],
        );
      },
    );
  }

  String _initial(dynamic user) {
    final email = user?.email as String? ?? '';
    if (email.isEmpty) return '?';
    return email.substring(0, 1).toUpperCase();
  }
}
