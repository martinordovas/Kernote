/// Wire model for server-generated notifications (reminders and `notify`
/// automation actions).
library;

import 'json.dart';

class Notification {
  const Notification({
    required this.id,
    this.ruleId,
    this.itemId,
    required this.title,
    this.body,
    required this.createdAt,
    this.readAt,
    this.deletedAt,
  });

  final String id;
  final String? ruleId;
  final String? itemId;
  final String title;
  final String? body;
  final String createdAt;
  final String? readAt;
  final String? deletedAt;

  bool get isDeleted => deletedAt != null;
  bool get isRead => readAt != null;

  factory Notification.fromJson(Map<String, Object?> json) => Notification(
        id: jsonAs<String>(json['id'], 'notification id'),
        ruleId: jsonString(json, 'rule_id'),
        itemId: jsonString(json, 'item_id'),
        title: jsonString(json, 'title') ?? '',
        body: jsonString(json, 'body'),
        createdAt: jsonString(json, 'created_at') ?? '',
        readAt: jsonString(json, 'read_at'),
        deletedAt: jsonString(json, 'deleted_at'),
      );

  Map<String, Object?> toJson() => {
        'id': id,
        'rule_id': ruleId,
        'item_id': itemId,
        'title': title,
        'body': body,
        'created_at': createdAt,
        'read_at': readAt,
        'deleted_at': deletedAt,
      };

  Notification copyWith({String? readAt, bool clearReadAt = false}) =>
      Notification(
        id: id,
        ruleId: ruleId,
        itemId: itemId,
        title: title,
        body: body,
        createdAt: createdAt,
        readAt: clearReadAt ? null : (readAt ?? this.readAt),
        deletedAt: deletedAt,
      );
}
