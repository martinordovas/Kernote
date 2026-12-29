/// Server URL configuration. Kernote is self-hosted, so mobile clients need an
/// editable base URL (the web app assumes a same-origin `/api`).
library;

import 'dart:io';

import 'package:shared_preferences/shared_preferences.dart';

class ApiConfig {
  ApiConfig._(this._prefs, this._serverUrl);

  /// Test constructor without persistent preferences.
  ApiConfig.forTest(String serverUrl)
      : _prefs = null,
        _serverUrl = serverUrl;

  static const _serverUrlKey = 'kernote.serverUrl';

  final SharedPreferences? _prefs;
  String _serverUrl;

  /// Base server URL without a trailing slash, e.g. `http://192.168.1.20:8787`.
  String get serverUrl => _serverUrl;

  /// API root used by the HTTP client.
  String get apiBaseUrl => '$_serverUrl/api';

  static Future<ApiConfig> load() async {
    final prefs = await SharedPreferences.getInstance();
    final stored = prefs.getString(_serverUrlKey);
    return ApiConfig._(prefs,
        stored?.trim().isNotEmpty == true ? stored! : defaultServerUrl());
  }

  /// Sensible default for local development: the Android emulator reaches the
  /// host loopback via 10.0.2.2; iOS simulator and desktop use localhost.
  static String defaultServerUrl() {
    if (Platform.isAndroid) return 'http://10.0.2.2:8787';
    return 'http://localhost:8787';
  }

  Future<void> setServerUrl(String value) async {
    final trimmed = value.trim().replaceAll(RegExp(r'/+$'), '');
    if (trimmed.isEmpty || trimmed == _serverUrl) return;
    _serverUrl = trimmed;
    await _prefs?.setString(_serverUrlKey, trimmed);
  }
}
