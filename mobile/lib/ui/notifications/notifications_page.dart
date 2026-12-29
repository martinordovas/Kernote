/// Notifications list: newest first, unread styling, per-item read toggle,
/// and mark-all-read.
library;

import 'package:material_ui/material_ui.dart' hide Notification;

import '../../core/app_services.dart';
import '../../core/i18n/format.dart';
import '../../core/models/notification.dart';
import '../services_scope.dart';

class NotificationsPage extends StatelessWidget {
  const NotificationsPage({super.key});

  @override
  Widget build(BuildContext context) {
    final services = ServicesScope.of(context);
    final i18n = AppServices.i18n;
    final theme = Theme.of(context);
    return Scaffold(
      appBar: AppBar(
        title: Text(i18n.t('notifications.title')),
        actions: [
          ListenableBuilder(
            listenable: services.store,
            builder: (context, _) => TextButton(
              onPressed: services.store.unreadNotifications > 0
                  ? () => services.store.markAllNotificationsRead()
                  : null,
              child: Text(i18n.t('notifications.markAllRead')),
            ),
          ),
        ],
      ),
      body: ListenableBuilder(
        listenable: services.store,
        builder: (context, _) {
          final notifications = services.store.notifications;
          if (notifications.isEmpty) {
            return Center(
              child: Padding(
                padding: const EdgeInsets.all(32),
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Icon(Icons.notifications_none,
                        size: 48, color: theme.colorScheme.onSurfaceVariant),
                    const SizedBox(height: 12),
                    Text(i18n.t('notifications.emptyTitle'),
                        style: theme.textTheme.titleMedium),
                    const SizedBox(height: 4),
                    Text(
                      i18n.t('notifications.emptyBody'),
                      style: theme.textTheme.bodyMedium
                          ?.copyWith(color: theme.colorScheme.onSurfaceVariant),
                      textAlign: TextAlign.center,
                    ),
                  ],
                ),
              ),
            );
          }
          return ListView.separated(
            padding: const EdgeInsets.fromLTRB(16, 8, 16, 24),
            itemCount: notifications.length,
            separatorBuilder: (_, __) => const SizedBox(height: 8),
            itemBuilder: (context, index) {
              final notification = notifications[index];
              return _NotificationTile(notification: notification);
            },
          );
        },
      ),
    );
  }
}

class _NotificationTile extends StatelessWidget {
  const _NotificationTile({required this.notification});

  final Notification notification;

  @override
  Widget build(BuildContext context) {
    final services = ServicesScope.of(context);
    final i18n = AppServices.i18n;
    final theme = Theme.of(context);
    final unread = !notification.isRead;
    return Card(
      color: unread
          ? theme.colorScheme.surfaceContainerHigh
          : theme.colorScheme.surfaceContainerLow,
      child: ListTile(
        contentPadding: const EdgeInsets.symmetric(horizontal: 16, vertical: 4),
        leading: Icon(
          unread ? Icons.circle : Icons.circle_outlined,
          size: 12,
          color: unread ? theme.colorScheme.primary : theme.colorScheme.outline,
        ),
        title: Text(
          notification.title,
          style: theme.textTheme.titleSmall?.copyWith(
            fontWeight: unread ? FontWeight.w700 : FontWeight.w500,
          ),
        ),
        subtitle: notification.body?.isNotEmpty == true
            ? Padding(
                padding: const EdgeInsets.only(top: 2),
                child: Text(notification.body!),
              )
            : null,
        trailing: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            Text(
              formatDateTime(i18n, notification.createdAt),
              style: theme.textTheme.labelSmall
                  ?.copyWith(color: theme.colorScheme.onSurfaceVariant),
            ),
            IconButton(
              tooltip: unread
                  ? i18n.t('notifications.markRead')
                  : i18n.t('notifications.markUnread'),
              icon: Icon(
                  unread ? Icons.check_circle_outline : Icons.check_circle),
              onPressed: () => services.store
                  .setNotificationRead(notification.id, !notification.isRead),
            ),
          ],
        ),
      ),
    );
  }
}
