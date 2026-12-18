/// Notes stream: quick capture on top, filter chips (all/archived/labels),
/// search, active items (pinned first), and a collapsed completed section.
library;

import 'package:material_ui/material_ui.dart';

import '../../core/app_services.dart';
import '../../core/models/enums.dart';
import '../../core/models/item.dart';
import '../shell.dart';
import 'item_card.dart';
import 'item_editor.dart';
import 'quick_capture.dart';

final GlobalKey notesPageKey = GlobalKey();
final GlobalKey<QuickCaptureState> quickCaptureFocusKey =
    GlobalKey<QuickCaptureState>();

class NotesPage extends StatefulWidget {
  const NotesPage({super.key, required this.labelFilterNotifier});

  /// Shared label filter so the Labels page can open a filtered Notes tab.
  final ValueNotifier<String?> labelFilterNotifier;

  @override
  State<NotesPage> createState() => _NotesPageState();
}

class _NotesPageState extends State<NotesPage> {
  bool _showArchived = false;
  bool _searching = false;
  final TextEditingController _searchController = TextEditingController();
  String _query = '';

  @override
  void initState() {
    super.initState();
    widget.labelFilterNotifier.addListener(_onExternalFilter);
  }

  @override
  void dispose() {
    widget.labelFilterNotifier.removeListener(_onExternalFilter);
    _searchController.dispose();
    super.dispose();
  }

  void _onExternalFilter() {
    setState(() {
      _showArchived = false;
    });
  }

  String? get _labelFilter => widget.labelFilterNotifier.value;

  @override
  Widget build(BuildContext context) {
    final services = ServicesScope.of(context);
    final i18n = AppServices.i18n;
    final theme = Theme.of(context);
    return Scaffold(
      appBar: AppBar(
        title: _searching
            ? TextField(
                controller: _searchController,
                autofocus: true,
                decoration: InputDecoration(
                  hintText: i18n.t('app.searchPlaceholder'),
                  suffixIcon: IconButton(
                    tooltip: i18n.t('app.clearSearch'),
                    icon: const Icon(Icons.close),
                    onPressed: () {
                      _searchController.clear();
                      setState(() => _query = '');
                    },
                  ),
                ),
                onChanged: (value) =>
                    setState(() => _query = value.trim().toLowerCase()),
              )
            : Text(i18n.t('nav.notes')),
        actions: [
          IconButton(
            tooltip: i18n.t('app.searchPlaceholder'),
            icon: Icon(_searching ? Icons.check : Icons.search),
            onPressed: () {
              setState(() {
                _searching = !_searching;
                if (!_searching) {
                  _searchController.clear();
                  _query = '';
                }
              });
            },
          ),
          const TopBarActions(),
        ],
      ),
      floatingActionButton: FloatingActionButton.extended(
        onPressed: () => showItemEditor(context),
        icon: const Icon(Icons.add),
        label: Text(i18n.t('fab.newNote')),
      ),
      body: ListenableBuilder(
        listenable: services.store,
        builder: (context, _) {
          final all = services.store.items;
          final labelColors = services.store.labelColors;
          final labels = labelColors.keys.toList()..sort();
          final filtered = <Item>[
            for (final item in all)
              if (item.archived == _showArchived)
                if (_labelFilter == null ||
                    item.labels
                        .any((label) => label.toLowerCase() == _labelFilter))
                  if (_query.isEmpty ||
                      (item.title?.toLowerCase().contains(_query) ?? false) ||
                      (item.body?.toLowerCase().contains(_query) ?? false) ||
                      item.labels
                          .any((label) => label.toLowerCase().contains(_query)))
                    item
          ];
          filtered.sort((a, b) {
            if (a.pinned != b.pinned) return a.pinned ? -1 : 1;
            return b.updatedAt.compareTo(a.updatedAt);
          });
          final active = [
            for (final item in filtered)
              if (item.status != ItemStatus.done) item
          ];
          final completed = [
            for (final item in filtered)
              if (item.status == ItemStatus.done) item
          ];

          final showCapture =
              !_showArchived && _labelFilter == null && _query.isEmpty;
          final isEmpty = filtered.isEmpty;

          return CustomScrollView(
            key: const PageStorageKey('notes-list'),
            slivers: [
              SliverToBoxAdapter(
                child: Padding(
                  padding: const EdgeInsets.fromLTRB(16, 8, 16, 0),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      if (showCapture) QuickCapture(key: quickCaptureFocusKey),
                      const SizedBox(height: 8),
                      SingleChildScrollView(
                        scrollDirection: Axis.horizontal,
                        child: Row(
                          children: [
                            FilterChip(
                              label: Text(i18n.t('notes.filterAll')),
                              selected: !_showArchived && _labelFilter == null,
                              onSelected: (_) => setState(() {
                                _showArchived = false;
                                widget.labelFilterNotifier.value = null;
                              }),
                            ),
                            const SizedBox(width: 8),
                            FilterChip(
                              label: Text(i18n.t('notes.filterArchived')),
                              selected: _showArchived,
                              onSelected: (value) => setState(() {
                                _showArchived = value;
                                widget.labelFilterNotifier.value = null;
                              }),
                            ),
                            for (final label in labels) ...[
                              const SizedBox(width: 8),
                              FilterChip(
                                label: Text('#$label'),
                                selected: _labelFilter == label,
                                onSelected: (value) => setState(() {
                                  widget.labelFilterNotifier.value =
                                      value ? label : null;
                                  _showArchived = false;
                                }),
                              ),
                            ],
                          ],
                        ),
                      ),
                    ],
                  ),
                ),
              ),
              if (isEmpty)
                SliverFillRemaining(
                  hasScrollBody: false,
                  child: _EmptyState(
                    title: _showArchived
                        ? i18n.t('notes.emptyArchiveTitle')
                        : (_labelFilter != null || _query.isNotEmpty
                            ? i18n.t('notes.emptyFilterTitle')
                            : i18n.t('notes.emptyTitle')),
                    body: _showArchived
                        ? i18n.t('notes.emptyArchiveBody')
                        : (_labelFilter != null || _query.isNotEmpty
                            ? i18n.t('notes.emptyFilterBody')
                            : i18n.t('notes.emptyBody')),
                  ),
                )
              else ...[
                if (active.isNotEmpty)
                  SliverPadding(
                    padding: const EdgeInsets.fromLTRB(16, 12, 16, 4),
                    sliver: SliverList.separated(
                      itemCount: active.length,
                      separatorBuilder: (_, __) => const SizedBox(height: 10),
                      itemBuilder: (_, index) => ItemCard(item: active[index]),
                    ),
                  ),
                if (completed.isNotEmpty)
                  SliverToBoxAdapter(
                    child: Theme(
                      data: theme.copyWith(dividerColor: Colors.transparent),
                      child: ExpansionTile(
                        initiallyExpanded: false,
                        title: Text(
                          '${i18n.t('notes.completed')} (${completed.length})',
                          style: theme.textTheme.titleSmall,
                        ),
                        childrenPadding:
                            const EdgeInsets.fromLTRB(16, 0, 16, 12),
                        expandedCrossAxisAlignment: CrossAxisAlignment.stretch,
                        children: [
                          for (final item in completed) ...[
                            ItemCard(item: item),
                            const SizedBox(height: 10),
                          ],
                        ],
                      ),
                    ),
                  ),
                SliverToBoxAdapter(child: SizedBox(height: 96)),
              ],
            ],
          );
        },
      ),
    );
  }
}

class _EmptyState extends StatelessWidget {
  const _EmptyState({required this.title, required this.body});

  final String title;
  final String body;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Center(
      child: Padding(
        padding: const EdgeInsets.all(32),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            Icon(Icons.sticky_note_2_outlined,
                size: 48, color: theme.colorScheme.onSurfaceVariant),
            const SizedBox(height: 12),
            Text(title,
                style: theme.textTheme.titleMedium,
                textAlign: TextAlign.center),
            const SizedBox(height: 4),
            Text(
              body,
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
