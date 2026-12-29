/// Wire models for account-scoped appearance settings.
library;

import 'enums.dart';
import 'json.dart';

class UserSettings {
  const UserSettings({
    required this.theme,
    required this.accent,
    required this.version,
    required this.updatedAt,
  });

  final ThemePreference theme;
  final AccentColor accent;
  final int version;
  final String updatedAt;

  factory UserSettings.fromJson(Map<String, Object?> json) => UserSettings(
        theme: ThemePreference.parse(json['theme']),
        accent: AccentColor.parse(json['accent']),
        version: jsonInt(json, 'version') ?? 0,
        updatedAt: jsonString(json, 'updated_at') ?? '',
      );

  /// Strictly parse a stored settings row; returns null unless the row is a
  /// valid, complete payload (mirrors the web client's `isStoredSettings`
  /// guard so a corrupt row is discarded instead of resurrected with defaults
  /// and re-pushed).
  static UserSettings? tryStrictFromJson(Map<String, Object?> json) {
    final theme = ThemePreference.values
        .where((value) => value.name == json['theme'])
        .firstOrNull;
    final accent = AccentColor.values
        .where((value) => value.name == json['accent'])
        .firstOrNull;
    if (theme == null || accent == null) return null;
    final version = json['version'];
    final updatedAt = json['updated_at'];
    if (version is! num || !version.isFinite) return null;
    if (updatedAt is! String || updatedAt.isEmpty) return null;
    return UserSettings(
      theme: theme,
      accent: accent,
      version: version.toInt(),
      updatedAt: updatedAt,
    );
  }

  Map<String, Object?> toJson() => {
        'theme': theme.name,
        'accent': accent.name,
        'version': version,
        'updated_at': updatedAt
      };
}

class UserSettingsWrite {
  const UserSettingsWrite({this.theme, this.accent});

  final ThemePreference? theme;
  final AccentColor? accent;

  Map<String, Object?> toJson() =>
      {'theme': theme?.name, 'accent': accent?.name};
}
