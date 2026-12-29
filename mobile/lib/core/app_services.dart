/// Application service container: builds, wires, and disposes every core
/// service. UI accesses it through `ServicesScope`.
library;

import 'dart:async';

import 'package:dio/dio.dart';

import 'api/api_client.dart';
import 'api/api_config.dart';
import 'auth/auth_service.dart';
import 'auth/session_storage.dart';
import 'db/kernote_db.dart';
import 'i18n/strings.dart';
import 'notifications/notification_service.dart';
import 'store/kernote_store.dart';
import 'sync/sync_service.dart';
import 'theme/theme_controller.dart';

class AppServices {
  AppServices._({
    required this.apiConfig,
    required this.db,
    required this.store,
    required this.sessionStorage,
    required this.api,
    required this.theme,
    required this.auth,
    required this.sync,
    required this.notifications,
  });

  final ApiConfig apiConfig;
  final KernoteDb db;
  final KernoteStore store;
  final SessionStorage sessionStorage;
  final ApiClient api;
  final ThemeController theme;
  final AuthService auth;
  final SyncService sync;
  final NotificationService notifications;

  /// Build a fully in-memory service container for widget tests. The sync
  /// loop is constructed but not started (no timers or platform channels).
  factory AppServices.forTest({
    ApiConfig? apiConfig,
    KernoteDb? db,
    SessionStorage? storage,
  }) {
    final config = apiConfig ?? ApiConfig.forTest('http://test.local');
    final database = db ?? KernoteDb.inMemory();
    final store = KernoteStore(db: database);
    final sessionStorage = storage ?? MemorySessionStorage();
    final dio = Dio(BaseOptions(baseUrl: config.apiBaseUrl));
    final api = ApiClient(config: config, dio: dio);
    final theme = ThemeController.forTest();
    final auth = AuthService(
      api: api,
      store: store,
      theme: theme,
      storage: sessionStorage,
    );
    final sync = SyncService(api: api, store: store, auth: auth);
    final notifications = NotificationService();
    return AppServices._(
      apiConfig: config,
      db: database,
      store: store,
      sessionStorage: sessionStorage,
      api: api,
      theme: theme,
      auth: auth,
      sync: sync,
      notifications: notifications,
    );
  }

  static const I18n i18n = I18n.en;

  static const _tokenKey = 'kernote.auth.token';

  static Future<AppServices> create() async {
    final apiConfig = await ApiConfig.load();
    final db = await KernoteDb.open();
    final store = KernoteStore(db: db);
    final sessionStorage = SecureSessionStorage();
    final dio = Dio(BaseOptions(
      baseUrl: apiConfig.apiBaseUrl,
      connectTimeout: const Duration(seconds: 10),
      receiveTimeout: const Duration(seconds: 120),
      sendTimeout: const Duration(seconds: 60),
    ));
    final api = ApiClient(config: apiConfig, dio: dio);
    final theme = await ThemeController.load();
    final auth = AuthService(
        api: api, store: store, theme: theme, storage: sessionStorage);
    final sync = SyncService(api: api, store: store, auth: auth);
    final notifications = NotificationService();

    final services = AppServices._(
      apiConfig: apiConfig,
      db: db,
      store: store,
      sessionStorage: sessionStorage,
      api: api,
      theme: theme,
      auth: auth,
      sync: sync,
      notifications: notifications,
    );

    // Restore the bearer token, then the cached user.
    api.restoreToken(await sessionStorage.read(_tokenKey));
    api.onTokenChanged = (token) async {
      if (token == null) {
        await sessionStorage.delete(_tokenKey);
      } else {
        await sessionStorage.write(_tokenKey, token);
      }
    };
    await auth.restoreSession();

    // Local theme edits flow into the account-settings outbox; synced account
    // settings flow back without echo.
    theme.onLocalChange =
        (themeValue, accentValue) => store.setSettings(themeValue, accentValue);

    // Keep local reminder notifications and fresh alerts in sync with the
    // store (works for guests and signed-in users alike).
    store.addListener(() {
      final settings = store.settings;
      if (settings != null) {
        unawaited(theme.applySynced(settings.theme, settings.accent));
      }
      if (store.ready) {
        unawaited(notifications.reconcileReminders(store.items));
        unawaited(notifications.alertFresh(store.notifications));
      }
    });

    await store.init();

    // Start the sync loop once the store is hydrated and the session restored.
    sync.start();
    return services;
  }

  Future<void> dispose() async {
    sync.dispose();
    store.dispose();
    theme.dispose();
    auth.dispose();
    await db.close();
  }
}
