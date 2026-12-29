/// Due view: open dated notes grouped Overdue / Today / Upcoming, earliest
/// first. Grouping uses `due_at ?? remind_at` like the web client.
library;

import 'package:material_ui/material_ui.dart';

import '../../core/app_services.dart';
import '../../core/models/enums.dart';
import '../../core/models/item.dart';
import '../../core/store/item_utils.dart';
import '../../core/util/time.dart';
import '../notes/item_card.dart';
import '../shell.dart';

class DuePage extends StatelessWidget {
  const DuePage({super.key});

  @override
  Widget build(BuildContext context) {
    final services = ServicesScope.of(context);
    final i18n = AppServices.i18n;
    return Scaffold(
      appBar: AppBar(
        title: Text(i18n.t('due.title')),
        actions: const [TopBarActions()],
      ),
      body: ListenableBuilder(
        listenable: services.store,
        builder: (context, _) {
          final now = DateTime.now();
          final todayStart = DateTime(now.year, now.month, now.day);
          final tomorrowStart = todayStart.add(const Duration(days: 1));

          final dated = <Item>[
            for (final item in services.store.items)
              if (item.status != ItemStatus.done && !item.archived)
                if (itemScheduleAnchor(item) != null) item
          ]..sort((a, b) =>
              itemScheduleAnchor(a)!.compareTo(itemScheduleAnchor(b)!));

          final overdue = <Item>[];
          final today = <Item>[];
          final upcoming = <Item>[];
          for (final item in dated) {
            final anchor = tryParseIso(itemScheduleAnchor(item)!);
            if (anchor == null) continue; // Malformed timestamp: skip.
            final anchorLocal = anchor.toLocal();
            if (anchorLocal.isBefore(todayStart)) {
              overdue.add(item);
            } else if (anchorLocal.isBefore(tomorrowStart)) {
              today.add(item);
            } else {
              upcoming.add(item);
            }
          }

          if (dated.isEmpty) {
            return _EmptyDue(services: services);
          }
          return ListView(
            padding: const EdgeInsets.fromLTRB(16, 8, 16, 96),
            children: [
              if (overdue.isNotEmpty) ...[
                _GroupHeader(title: i18n.t('due.group.overdue'), error: true),
                for (final item in overdue) ...[
                  ItemCard(item: item),
                  const SizedBox(height: 10),
                ],
              ],
              if (today.isNotEmpty) ...[
                _GroupHeader(title: i18n.t('due.group.today')),
                for (final item in today) ...[
                  ItemCard(item: item),
                  const SizedBox(height: 10),
                ],
              ],
              if (upcoming.isNotEmpty) ...[
                _GroupHeader(title: i18n.t('due.group.upcoming')),
                for (final item in upcoming) ...[
                  ItemCard(item: item),
                  const SizedBox(height: 10),
                ],
              ],
            ],
          );
        },
      ),
    );
  }
}

class _GroupHeader extends StatelessWidget {
  const _GroupHeader({required this.title, this.error = false});

  final String title;
  final bool error;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final color = error ? theme.colorScheme.error : theme.colorScheme.primary;
    return Padding(
      padding: const EdgeInsets.only(top: 8, bottom: 8),
      child: Text(
        title,
        style: theme.textTheme.titleSmall
            ?.copyWith(color: color, fontWeight: FontWeight.w700),
      ),
    );
  }
}

class _EmptyDue extends StatelessWidget {
  const _EmptyDue({required this.services});

  final AppServices services;

  @override
  Widget build(BuildContext context) {
    final i18n = AppServices.i18n;
    final theme = Theme.of(context);
    return Center(
      child: Padding(
        padding: const EdgeInsets.all(32),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            Icon(Icons.event_available,
                size: 48, color: theme.colorScheme.onSurfaceVariant),
            const SizedBox(height: 12),
            Text(i18n.t('due.emptyTitle'), style: theme.textTheme.titleMedium),
            const SizedBox(height: 4),
            Text(
              i18n.t('due.emptyBody'),
              style: theme.textTheme.bodyMedium
                  ?.copyWith(color: theme.colorScheme.onSurfaceVariant),
              textAlign: TextAlign.center,
            ),
          ],
        ),
      ),
    );
  }
}
