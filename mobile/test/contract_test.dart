/// Contract freshness tests: the hand-written Dart models must match the
/// generated `openapi.json` (the single source of truth for the wire format).
library;

import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:kernote_mobile/core/models/enums.dart';
import 'package:kernote_mobile/core/models/item.dart';
import 'package:kernote_mobile/core/models/rule.dart';
import 'package:kernote_mobile/core/models/settings.dart';
import 'package:kernote_mobile/core/models/sync.dart';

Map<String, Object?> _loadSchemas() {
  final file = File('../openapi.json');
  expect(file.existsSync(), isTrue,
      reason:
          'openapi.json must exist at the repo root (run tests from mobile/)');
  final document = jsonDecode(file.readAsStringSync()) as Map<String, Object?>;
  expect(document['openapi'], '3.1.0');
  final components = document['components'] as Map<String, Object?>;
  return components['schemas'] as Map<String, Object?>;
}

Map<String, Object?> _schema(Map<String, Object?> schemas, String name) {
  final value = schemas[name];
  expect(value, isNotNull, reason: 'schema $name must exist');
  return value as Map<String, Object?>;
}

Set<String> _properties(Map<String, Object?> schema) =>
    (schema['properties'] as Map<String, Object?>).keys.toSet();

List<Object?> _enum(Map<String, Object?> schema, String name) {
  final raw = schema['enum'] as List<Object?>?;
  expect(raw, isNotNull, reason: '$name must be an enum');
  return raw!;
}

/// The `op` enum values of every `oneOf` variant of the SyncMutation schema.
Set<String> _mutationOps(Map<String, Object?> schemas) {
  final variants = _schema(schemas, 'SyncMutation')['oneOf'] as List<Object?>;
  final ops = <String>{};
  for (final rawVariant in variants) {
    final variant = rawVariant as Map<String, Object?>;
    final properties = variant['properties'] as Map<String, Object?>;
    final op = properties['op'] as Map<String, Object?>;
    ops.addAll((op['enum'] as List<Object?>).cast<String>());
  }
  return ops;
}

/// The `type` enum values of every `oneOf` variant of a tagged schema.
Set<String> _oneOfTypeNames(Map<String, Object?> schemas, String schemaName) {
  final variants = _schema(schemas, schemaName)['oneOf'] as List<Object?>;
  final types = <String>{};
  for (final rawVariant in variants) {
    final variant = rawVariant as Map<String, Object?>;
    final properties = variant['properties'] as Map<String, Object?>;
    final type = properties['type'] as Map<String, Object?>;
    types.add((type['enum'] as List<Object?>).single as String);
  }
  return types;
}

Map<String, Object?> _itemJson() => Item(
      id: '11111111-1111-4111-8111-111111111111',
      version: 1,
      createdAt: '2026-12-16T10:00:00.000Z',
      updatedAt: '2026-12-16T10:00:00.000Z',
    ).toJson();

void main() {
  late Map<String, Object?> schemas;

  setUpAll(() {
    schemas = _loadSchemas();
  });

  test('enum wire values match the Dart enums', () {
    expect(_enum(_schema(schemas, 'ItemStatus'), 'ItemStatus').toSet(),
        {for (final v in ItemStatus.values) v.name});
    expect(_enum(_schema(schemas, 'ItemKind'), 'ItemKind').toSet(),
        {for (final v in ItemKind.values) v.name});
    expect(_enum(_schema(schemas, 'Recurrence'), 'Recurrence').toSet(),
        {for (final v in Recurrence.values) v.name});
    expect(_enum(_schema(schemas, 'LabelColor'), 'LabelColor').toSet(),
        {for (final v in LabelColor.values) v.name});
    expect(
        _enum(_schema(schemas, 'ReminderWeekday'), 'ReminderWeekday').toSet(),
        {for (final v in ReminderWeekday.values) v.name});
    expect(
        _enum(_schema(schemas, 'ThemePreference'), 'ThemePreference').toSet(),
        {for (final v in ThemePreference.values) v.name});
    expect(_enum(_schema(schemas, 'AccentColor'), 'AccentColor').toSet(),
        {for (final v in AccentColor.values) v.name});
    expect(_enum(_schema(schemas, 'SyncEntity'), 'SyncEntity').toSet(),
        {for (final v in SyncEntity.values) v.name});
    expect(_enum(_schema(schemas, 'SyncOutcome'), 'SyncOutcome').toSet(),
        {for (final v in SyncOutcome.values) v.name});
  });

  test('Item serialization keys cover every schema property', () {
    final schema = _schema(schemas, 'Item');
    final properties = _properties(schema);
    final serialized = _itemJson();
    expect(serialized.keys.toSet(), properties);
    final required = (schema['required'] as List<Object?>).cast<String>();
    for (final key in required) {
      expect(serialized[key], isNotNull,
          reason: 'required $key must be present');
    }
  });

  test('ItemWrite serialization keys cover every schema property', () {
    final properties = _properties(_schema(schemas, 'ItemWrite'));
    final serialized = const ItemWrite().toJson();
    expect(serialized.keys.toSet(), properties);
  });

  test('SyncMutation ops cover the oneOf variants', () {
    final mutations = [
      const UpsertItemMutation(id: '1', item: ItemWrite()),
      const DeleteItemMutation(id: '1'),
      const UpsertRuleMutation(
        id: '1',
        rule: RuleWrite(
          name: 'n',
          config:
              RuleConfig(trigger: ItemCompletedTrigger(), action: PinAction()),
        ),
      ),
      const DeleteRuleMutation(id: '1'),
      const MarkNotificationReadMutation(id: '1', read: true),
      const UpsertSettingsMutation(settings: UserSettingsWrite()),
    ];
    expect(
        {for (final mutation in mutations) mutation.op}, _mutationOps(schemas));
  });

  test('rule trigger and action types cover the oneOf variants', () {
    expect(
      _oneOfTypeNames(schemas, 'RuleTrigger'),
      {'item_completed', 'item_due', 'label_added', 'schedule'},
    );
    expect(
      _oneOfTypeNames(schemas, 'RuleAction'),
      {
        'reschedule',
        'clone_item',
        'create_item',
        'add_label',
        'remove_label',
        'pin',
        'notify'
      },
    );
  });

  test('SyncResponse required fields parse from the schema shape', () {
    final required =
        (_schema(schemas, 'SyncResponse')['required'] as List<Object?>)
            .cast<String>();
    expect(
      required.toSet(),
      {'cursor', 'server_time', 'items', 'rules', 'notifications', 'results'},
    );
  });
}
