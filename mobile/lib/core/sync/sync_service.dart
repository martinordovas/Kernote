/// Incremental sync coordinator — a Dart port of the web client's
/// `SyncService`.
///
/// - Local mutations trigger a short debounced push (`POST /api/sync`), so a
///   burst of typing or checklist toggles becomes a single coalesced request.
/// - With an empty outbox it performs a lightweight cursor pull.
/// - One sync is in flight at a time; edits made during a push are rebased and
///   pushed on a follow-up pass. Transient failures retry with capped
///   exponential backoff; permanent 4xx failures stop automatic retries until
///   the user retries manually or comes back online.
library;

import 'dart:async';
import 'dart:convert';
import 'dart:ui' show AppLifecycleState;

import 'package:connectivity_plus/connectivity_plus.dart';
import 'package:flutter/foundation.dart';

import '../api/api_client.dart';
import '../auth/auth_service.dart';
import '../db/outbox_entry.dart';
import '../i18n/strings.dart';
import '../models/sync.dart';
import '../store/kernote_store.dart';

enum SyncStatus { idle, syncing, offline, error }

const Duration syncDebounce = Duration(milliseconds: 350);
const Duration syncPollInterval = Duration(seconds: 15);
const int maxMutationsPerPush = 500;

/// Keep client payloads well below the server's 16 MiB sync body limit.
const int maxPushBytes = 1024 * 1024;

int utf8ByteLength(String value) => utf8.encode(value).length;

/// Select the oldest outbox entries that fit in one push request, bounded by
/// both mutation count and serialized UTF-8 payload size.
List<OutboxEntry> selectPushBatch(List<OutboxEntry> entries, int since) {
  final selected = <OutboxEntry>[];
  var bytes =
      utf8ByteLength(jsonEncode({'since': since, 'mutations': <Object?>[]}));
  for (final entry in entries) {
    if (selected.length >= maxMutationsPerPush) break;
    final entryBytes = utf8ByteLength(jsonEncode(entry.mutation.toJson())) + 1;
    if (selected.isNotEmpty && bytes + entryBytes > maxPushBytes) break;
    selected.add(entry);
    bytes += entryBytes;
  }
  return selected;
}

/// Whether a sync failure is transient and worth automatic exponential retry.
bool isRetryableSyncError(Object error) =>
    error is ApiRequestError &&
    (error.status == 0 ||
        error.status == 408 ||
        error.status == 429 ||
        error.status >= 500);

class SyncService extends ChangeNotifier {
  SyncService(
      {required ApiClient api,
      required KernoteStore store,
      required AuthService auth})
      : _api = api,
        _store = store,
        _auth = auth;

  final ApiClient _api;
  final KernoteStore _store;
  final AuthService _auth;

  SyncStatus _status = SyncStatus.idle;
  bool _online = true;
  String? _errorMessage;

  bool started = false;
  bool _inFlight = false;
  bool _rerun = false;
  int _retryAttempt = 0;
  Timer? _debounceTimer;
  Timer? _retryTimer;
  Timer? _pollTimer;
  StreamSubscription<List<ConnectivityResult>>? _connectivitySubscription;
  AppLifecycleState _lifecycleState = AppLifecycleState.resumed;

  SyncStatus get status => _status;
  bool get online => _online;
  String? get errorMessage => _errorMessage;
  int get pendingCount => _store.outboxCount;
  String? get lastSyncedAt => _store.lastSyncedAt;

  void start() {
    if (started) return;
    started = true;
    _store.addListener(_onStoreChanged);
    _auth.addListener(_onAuthChanged);
    _connectivitySubscription =
        Connectivity().onConnectivityChanged.listen((results) {
      final online = results.any((result) => result != ConnectivityResult.none);
      if (online && !_online) {
        _handleOnline();
      } else if (!online && _online) {
        _handleOffline();
      }
    });
    _pollTimer = Timer.periodic(syncPollInterval, (_) {
      if (_online &&
          _status != SyncStatus.error &&
          _auth.isAuthenticated &&
          _lifecycleState == AppLifecycleState.resumed) {
        unawaited(syncNow());
      }
    });
    unawaited(_boot());
  }

  /// First-run connectivity probe: `onConnectivityChanged` only emits on
  /// transitions, so a boot-offline device would otherwise attempt the
  /// network and surface a spurious error instead of the offline status.
  Future<void> _boot() async {
    try {
      final results = await Connectivity().checkConnectivity();
      _online = results.any((result) => result != ConnectivityResult.none);
    } catch (_) {
      // Keep the optimistic default when the probe fails.
    }
    if (!_online) {
      _setStatus(SyncStatus.offline);
      return;
    }
    unawaited(syncNow());
  }

  /// Notify the sync loop that the app came to the foreground.
  void onAppResumed() {
    _lifecycleState = AppLifecycleState.resumed;
    if (_online && _status != SyncStatus.error) unawaited(syncNow());
  }

  void onAppPaused() {
    _lifecycleState = AppLifecycleState.paused;
  }

  /// Request an immediate sync (manual button, retry, or background trigger).
  Future<void> syncNow() async {
    if (!started) return;
    if (!_auth.isAuthenticated) {
      _setStatus(SyncStatus.idle);
      return;
    }
    final userId = _auth.user?.id;
    if (!_online) {
      _setStatus(SyncStatus.offline);
      return;
    }
    if (_inFlight) {
      _rerun = true;
      return;
    }
    _clearDebounce();
    _clearRetry();
    _inFlight = true;
    _setStatus(SyncStatus.syncing);

    try {
      var resyncAttempts = 0;
      while (true) {
        if (!_auth.isAuthenticated || _auth.user?.id != userId) {
          _setStatus(SyncStatus.idle);
          return;
        }
        final since = _store.cursor;
        final snapshot = selectPushBatch(_store.outboxSnapshot(), since);
        SyncResponse response;
        try {
          response = snapshot.isNotEmpty
              ? await _api.push(SyncRequest(
                  since: since,
                  mutations: [for (final entry in snapshot) entry.mutation],
                ))
              : await _api.pull(since);
        } on ApiRequestError catch (error) {
          final cursorAhead = error.status == 400 &&
              error.message.toLowerCase().contains('cursor') &&
              resyncAttempts == 0;
          if (cursorAhead) {
            // The server database was reset or restored behind our cursor.
            // Restart from a full snapshot while keeping the pending outbox.
            await _store.resetCursorForResync();
            resyncAttempts += 1;
            continue;
          }
          rethrow;
        }
        if (!_auth.isAuthenticated || _auth.user?.id != userId) {
          _setStatus(SyncStatus.idle);
          return;
        }
        await _store.applySync(response, snapshot);
        break;
      }

      _retryAttempt = 0;
      _errorMessage = null;
      _setStatus(SyncStatus.idle);
    } on ApiRequestError catch (error) {
      if (error.isUnauthorized) {
        await _auth.handleUnauthorized();
        _errorMessage = null;
        _setStatus(SyncStatus.idle);
        return;
      }
      debugPrint('Kernote: sync failed. $error');
      _fail(error.message);
      if (isRetryableSyncError(error)) {
        _retryAttempt += 1;
        _scheduleRetry();
      } else {
        // Permanent API errors (413/422/...) cannot succeed by resending the
        // same outbox; wait for an explicit retry, a local edit, reconnection,
        // or re-authentication.
        _retryAttempt = 0;
        _clearRetry();
      }
    } catch (error) {
      debugPrint('Kernote: sync failed. $error');
      _fail(I18n.en.t('settings.sync.syncFailed'));
      _retryAttempt = 0;
      _clearRetry();
    } finally {
      _inFlight = false;
      if (!_auth.isAuthenticated) {
        _rerun = false;
        _setStatus(SyncStatus.idle);
      } else if (_rerun) {
        _rerun = false;
        _scheduleSoon(const Duration(milliseconds: 40));
      } else if (_online && _errorMessage == null && _store.outboxCount > 0) {
        // More than 500 queued mutations, edits during the push, a rebased
        // pending entry, or compensation deletes need one more pass.
        _scheduleSoon(const Duration(milliseconds: 40));
      }
    }
  }

  void _fail(String message) {
    _errorMessage = message;
    _setStatus(SyncStatus.error);
  }

  void _onStoreChanged() {
    if (_store.outboxRevision > 0 && _store.ready && _auth.isAuthenticated) {
      _scheduleSoon(syncDebounce);
    }
  }

  void _onAuthChanged() {
    if (!started) return;
    if (_auth.user != null) {
      _retryAttempt = 0;
      _errorMessage = null;
      _scheduleSoon(Duration.zero);
    } else {
      _clearDebounce();
      _clearRetry();
      _rerun = false;
      _errorMessage = null;
      _setStatus(SyncStatus.idle);
    }
  }

  void _scheduleSoon(Duration delay) {
    if (!started || !_auth.isAuthenticated) return;
    if (!_online) {
      _setStatus(SyncStatus.offline);
      return;
    }
    _clearDebounce();
    _debounceTimer = Timer(delay, () {
      _debounceTimer = null;
      unawaited(syncNow());
    });
  }

  void _scheduleRetry() {
    _clearRetry();
    final exponent = (_retryAttempt - 1).clamp(0, 4).toInt();
    final delayMs = (2000 * (1 << exponent)).clamp(0, 30000).toInt();
    _retryTimer = Timer(Duration(milliseconds: delayMs), () {
      _retryTimer = null;
      unawaited(syncNow());
    });
  }

  void _clearDebounce() {
    _debounceTimer?.cancel();
    _debounceTimer = null;
  }

  void _clearRetry() {
    _retryTimer?.cancel();
    _retryTimer = null;
  }

  void _handleOnline() {
    _online = true;
    _errorMessage = null;
    notifyListeners();
    // A stored token without a cached user self-heals once back online.
    unawaited(_auth.validateSessionIfTokenWithoutUser());
    unawaited(syncNow());
  }

  void _handleOffline() {
    _online = false;
    _errorMessage = null;
    _setStatus(SyncStatus.offline);
  }

  void _setStatus(SyncStatus value) {
    _status = value;
    notifyListeners();
  }

  @override
  void dispose() {
    _store.removeListener(_onStoreChanged);
    _auth.removeListener(_onAuthChanged);
    _clearDebounce();
    _clearRetry();
    _pollTimer?.cancel();
    _connectivitySubscription?.cancel();
    super.dispose();
  }
}
