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
