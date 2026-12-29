/// Automation rules list: tonal cards with summaries, enable switches, edit
/// and delete actions.
library;

import 'package:material_ui/material_ui.dart';

import '../../core/app_services.dart';
import '../../core/i18n/rule_summary.dart';
import '../../core/models/rule.dart';
import '../shell.dart';
import 'rule_editor.dart';

class RulesPage extends StatelessWidget {
  const RulesPage({super.key});

  @override
  Widget build(BuildContext context) {
    final services = ServicesScope.of(context);
    final i18n = AppServices.i18n;
    final theme = Theme.of(context);
    return Scaffold(
      appBar: AppBar(
        title: Text(i18n.t('rules.title')),
        actions: const [TopBarActions()],
      ),
      floatingActionButton: FloatingActionButton.extended(
        onPressed: () => showRuleEditor(context),
        icon: const Icon(Icons.add),
        label: Text(i18n.t('rules.new')),
      ),
      body: ListenableBuilder(
        listenable: services.store,
        builder: (context, _) {
          final rules = services.store.rules;
          if (rules.isEmpty) {
            return Center(
              child: Padding(
                padding: const EdgeInsets.all(32),
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Icon(Icons.auto_awesome_outlined,
                        size: 48, color: theme.colorScheme.onSurfaceVariant),
                    const SizedBox(height: 12),
                    Text(i18n.t('rules.emptyTitle'),
                        style: theme.textTheme.titleMedium),
                    const SizedBox(height: 4),
                    Text(
                      i18n.t('rules.emptyBody'),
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
            padding: const EdgeInsets.fromLTRB(16, 8, 16, 96),
            itemCount: rules.length,
            separatorBuilder: (_, __) => const SizedBox(height: 10),
            itemBuilder: (context, index) {
              final rule = rules[index];
              return _RuleCard(rule: rule);
            },
          );
        },
      ),
    );
  }
}

class _RuleCard extends StatelessWidget {
  const _RuleCard({required this.rule});

  final Rule rule;

  @override
  Widget build(BuildContext context) {
    final services = ServicesScope.of(context);
    final i18n = AppServices.i18n;
    final theme = Theme.of(context);
    return Card(
      child: InkWell(
        borderRadius: BorderRadius.circular(16),
        onTap: () => showRuleEditor(context, rule: rule),
        child: Padding(
          padding: const EdgeInsets.fromLTRB(16, 12, 8, 12),
          child: Row(
            children: [
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      rule.name,
                      style: theme.textTheme.titleMedium,
                      maxLines: 2,
                      overflow: TextOverflow.ellipsis,
                    ),
                    const SizedBox(height: 4),
                    Text(
                      ruleSummary(i18n, rule.config),
                      style: theme.textTheme.bodySmall
                          ?.copyWith(color: theme.colorScheme.onSurfaceVariant),
                      maxLines: 3,
                      overflow: TextOverflow.ellipsis,
                    ),
                    const SizedBox(height: 4),
                    Text(
                      rule.enabled
                          ? i18n.t('rules.active')
                          : i18n.t('rules.paused'),
                      style: theme.textTheme.labelSmall?.copyWith(
                        color: rule.enabled
                            ? theme.colorScheme.primary
                            : theme.colorScheme.outline,
                        fontWeight: FontWeight.w600,
                      ),
                    ),
                  ],
                ),
              ),
              Switch(
                value: rule.enabled,
                onChanged: (_) => services.store.toggleRuleEnabled(rule.id),
              ),
              PopupMenuButton<String>(
                tooltip: i18n.t('common.edit'),
                onSelected: (action) {
                  switch (action) {
                    case 'edit':
                      showRuleEditor(context, rule: rule);
                      break;
                    case 'delete':
                      _confirmDelete(context, services);
                      break;
                  }
                },
                itemBuilder: (_) => [
                  PopupMenuItem(
                      value: 'edit', child: Text(i18n.t('common.edit'))),
                  PopupMenuItem(
                      value: 'delete', child: Text(i18n.t('common.delete'))),
                ],
              ),
            ],
          ),
        ),
      ),
    );
  }

  Future<void> _confirmDelete(
      BuildContext context, AppServices services) async {
    final i18n = AppServices.i18n;
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (dialogContext) => AlertDialog(
        title: Text(i18n.t('rules.deleteConfirm', {'name': rule.name})),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(dialogContext).pop(false),
            child: Text(i18n.t('common.cancel')),
          ),
          FilledButton(
            onPressed: () => Navigator.of(dialogContext).pop(true),
            child: Text(i18n.t('common.delete')),
          ),
        ],
      ),
    );
    if (confirmed == true) services.store.deleteRule(rule.id);
  }
}
