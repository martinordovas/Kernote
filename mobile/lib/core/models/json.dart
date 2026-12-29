/// Small helpers for defensive JSON decoding of wire payloads.
library;

String? jsonString(Map<String, Object?> json, String key) {
  final value = json[key];
  return value is String ? value : null;
}

int? jsonInt(Map<String, Object?> json, String key) {
  final value = json[key];
  return value is int ? value : (value is num ? value.toInt() : null);
}

bool? jsonBool(Map<String, Object?> json, String key) {
  final value = json[key];
  return value is bool ? value : null;
}

Map<String, Object?>? jsonMap(Map<String, Object?> json, String key) {
  final value = json[key];
  if (value is! Map<String, Object?>) return null;
  return value;
}

List<Object?>? jsonList(Map<String, Object?> json, String key) {
  final value = json[key];
  return value is List<Object?> ? value : null;
}

/// Convert a decoded JSON value back into a plain Dart value of the expected
/// shape, throwing [FormatException] on mismatch.
T jsonAs<T>(Object? value, String what) {
  if (value is T) return value;
  throw FormatException('Expected $what, got ${value.runtimeType}');
}

Map<String, Object?> jsonAsMap(Object? value, String what) {
  if (value is Map<String, Object?>) return value;
  throw FormatException('Expected $what, got ${value.runtimeType}');
}

List<Object?> jsonAsList(Object? value, String what) {
  if (value is List<Object?>) return value;
  throw FormatException('Expected $what, got ${value.runtimeType}');
}
