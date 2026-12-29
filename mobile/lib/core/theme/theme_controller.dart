/// Appearance controller: theme preference, accent color, and their device
/// persistence. Account-synced settings flow through [applySynced] so local
/// edits are never echoed back into the outbox.
library;

import 'package:flutter/foundation.dart';
import 'package:shared_preferences/shared_preferences.dart';

import '../models/enums.dart';

class ThemeController extends ChangeNotifier {
  ThemeController._(this._prefs, this._preference, this._accent);

  /// Test constructor without persistent preferences.
  ThemeController.forTest({
    ThemePreference preference = ThemePreference.system,
    AccentColor accent = AccentColor.emerald,
  })  : _prefs = null,
        _preference = preference,
        _accent = accent;

  static const _themeKey = 'kernote.theme';
  static const _accentKey = 'kernote.accent';

  final SharedPreferences? _prefs;
  ThemePreference _preference;
  AccentColor _accent;

  ThemePreference get preference => _preference;
  AccentColor get accent => _accent;

  /// Invoked after local user edits so the store can queue the settings sync.
  void Function(ThemePreference theme, AccentColor accent)? onLocalChange;

  static Future<ThemeController> load() async {
    final prefs = await SharedPreferences.getInstance();
    final theme = ThemePreference.parse(prefs.getString(_themeKey));
    final accent = AccentColor.parse(prefs.getString(_accentKey));
    return ThemeController._(prefs, theme, accent);
  }

  Future<void> setPreference(ThemePreference value) async {
    if (_preference == value) return;
    _preference = value;
    await _prefs?.setString(_themeKey, value.name);
    onLocalChange?.call(_preference, _accent);
    notifyListeners();
  }

  Future<void> setAccent(AccentColor value) async {
    if (_accent == value) return;
    _accent = value;
    await _prefs?.setString(_accentKey, value.name);
    onLocalChange?.call(_preference, _accent);
    notifyListeners();
  }

  /// Apply account-synced settings without queueing a sync mutation.
  Future<void> applySynced(ThemePreference theme, AccentColor accent) async {
    if (_preference == theme && _accent == accent) return;
    _preference = theme;
    _accent = accent;
    await _prefs?.setString(_themeKey, theme.name);
    await _prefs?.setString(_accentKey, accent.name);
    notifyListeners();
  }
}
