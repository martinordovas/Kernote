/// Drift schema for the local Kernote database.
///
/// Mirrors the web client's IndexedDB layout (one document store per entity
/// kind plus outbox and meta). Entities are stored as raw JSON text because
/// every access pattern is a full scan over a small personal dataset; wire
/// parsing/validation lives in the model layer.
library;

import 'package:drift/drift.dart';

part 'kernote_database.g.dart';

class ItemRows extends Table {
  TextColumn get id => text()();
  TextColumn get json => text()();

  @override
  Set<Column> get primaryKey => {id};
}

class RuleRows extends Table {
  TextColumn get id => text()();
  TextColumn get json => text()();

  @override
  Set<Column> get primaryKey => {id};
}

class NotificationRows extends Table {
  TextColumn get id => text()();
  TextColumn get json => text()();

  @override
  Set<Column> get primaryKey => {id};
}

class OutboxRows extends Table {
  /// `${entity}:${entityId}` — one pending mutation per entity.
  TextColumn get key => text()();

  /// Random token identifying this exact queued payload (detects in-flight edits).
  TextColumn get token => text()();
  TextColumn get entity => text()();
  TextColumn get entityId => text()();
  IntColumn get baseVersion => integer().nullable()();

  /// Full serialized [OutboxEntry] JSON.
  TextColumn get json => text()();

  /// Monotonic local enqueue timestamp used for stable push order.
  IntColumn get queuedAt => integer()();

  @override
  Set<Column> get primaryKey => {key};
}

class MetaRows extends Table {
  TextColumn get key => text()();

  /// JSON-encoded value (null allowed).
  TextColumn get value => text().nullable()();

  @override
  Set<Column> get primaryKey => {key};
}

@DriftDatabase(
    tables: [ItemRows, RuleRows, NotificationRows, OutboxRows, MetaRows])
class KernoteDatabase extends _$KernoteDatabase {
  KernoteDatabase(super.executor);

  @override
  int get schemaVersion => 1;
}
