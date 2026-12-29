/// Optional accounts — a Dart port of the web client's `AuthService`.
///
/// Guests use Kernote locally (SQLite only, no server writes). Signing in
/// uploads the local notes/rules into the account and enables sync; signing
/// out clears the local cache so the next person starts clean. The session
/// token is a bearer token stored in secure storage.
library;

import 'dart:async';

import 'package:flutter/foundation.dart';

import '../api/api_client.dart';
import '../models/auth.dart';
import '../store/kernote_store.dart';
import '../theme/theme_controller.dart';
import 'session_storage.dart';

enum AuthMode { login, register }

/// Raised when preserved local data belongs to a different account.
class AccountMismatchError implements Exception {
  const AccountMismatchError(this.expectedEmail);

  final String expectedEmail;

  @override
  String toString() => 'Local data belongs to $expectedEmail';
}

class PendingReauth {
  const PendingReauth({required this.id, required this.email});

  final String id;
  final String email;

  Map<String, Object?> toJson() => {'id': id, 'email': email};

  static PendingReauth? fromJson(Map<String, Object?> json) {
    final id = json['id'];
    final email = json['email'];
    if (id is String && email is String) {
      return PendingReauth(id: id, email: email);
    }
    return null;
  }
}

class AuthService extends ChangeNotifier {
  AuthService({
    required ApiClient api,
    required KernoteStore store,
    required ThemeController theme,
    required SessionStorage storage,
  })  : _api = api,
        _store = store,
        _theme = theme,
        _storage = storage;

  static const _userKey = 'kernote.auth.user';
  static const _pendingReauthKey = 'kernote.auth.pending-reauth';

  final ApiClient _api;
  final KernoteStore _store;
  final ThemeController _theme;
  final SessionStorage _storage;

  UserPublic? _user;
  bool _dialogOpen = false;
  AuthMode _dialogMode = AuthMode.login;
  String? _reauthEmail;

  UserPublic? get user => _user;
  bool get isAuthenticated => _user != null;
  bool get dialogOpen => _dialogOpen;
  AuthMode get dialogMode => _dialogMode;
  String? get reauthEmail => _reauthEmail;

  /// Restore the session at boot: token lives in [ApiClient]'s storage hook,
  /// so only the cached user (and pending re-authentication) are read here.
  Future<void> restoreSession() async {
    final hasToken = _api.hasToken;
    if (!hasToken) {
      _user = null;
      return;
    }
    final cached = await _storage.readJson(_userKey);
    if (cached != null) {
      final id = cached['id'];
      final email = cached['email'];
      if (id is String && email is String) {
        _user = UserPublic(
          id: id,
          email: email,
          name: cached['name'] is String ? cached['name'] as String : null,
          emailVerified: cached['email_verified'] == true,
        );
      }
    }
    final pending = await _storage.readJson(_pendingReauthKey);
    final reauth = pending != null ? PendingReauth.fromJson(pending) : null;
    _reauthEmail = reauth?.email;
    notifyListeners();
  }

  void openDialog([AuthMode mode = AuthMode.login]) {
    _dialogMode = mode;
    _dialogOpen = true;
    notifyListeners();
    if (_api.hasToken && _user != null) {
      unawaited(validateSession());
    }
  }

  void closeDialog() {
    _dialogOpen = false;
    notifyListeners();
  }

  void setDialogMode(AuthMode mode) {
    _dialogMode = mode;
    notifyListeners();
  }

  /// Validate a stored token in the background; offline sessions keep cache.
  Future<void> validateSession() async {
    if (!_api.hasToken) {
      _user = null;
      notifyListeners();
      return;
    }
    try {
      final user = await _api.me();
      _saveUser(user);
    } on ApiRequestError catch (error) {
      if (error.isUnauthorized) await handleUnauthorized();
      // Network errors: keep the cached user so offline use still works.
    }
  }

  /// Recover a stored token that lost its cached user (e.g. corrupt storage)
  /// once connectivity returns, mirroring the web client's `online` listener.
  Future<void> validateSessionIfTokenWithoutUser() async {
    if (_api.hasToken && _user == null) await validateSession();
  }

  Future<void> login(String email, String password) async {
    final response =
        await _api.login(LoginRequest(email: email.trim(), password: password));
    await _completeSignIn(response);
  }

  Future<void> register(String email, String password, String? name) async {
    final trimmedName = name?.trim();
    final response = await _api.register(RegisterRequest(
      email: email.trim(),
      password: password,
      name: trimmedName == null || trimmedName.isEmpty ? null : trimmedName,
    ));
    await _completeSignIn(response);
  }

  Future<void> verifyEmail(String token) async {
    await _api.verifyEmail(VerifyEmailRequest(token: token.trim()));
    if (_api.hasToken && _user != null) await validateSession();
  }

  Future<void> resendVerification() => _api.resendVerification();

  Future<void> logout() async {
    try {
      if (_api.hasToken) await _api.logout();
    } catch (_) {
      // Local sign-out must still succeed if the server is unreachable.
    }
    await _clearSession();
    await _clearPendingReauth();
    await _store.resetForAnonymous();
  }

  /// Called when the server rejects the token mid-session. Keep the local
  /// cache and outbox so unsynced work survives; the user re-authenticates on
  /// top of the same store and sync resumes where it left off.
  Future<void> handleUnauthorized() async {
    final previousUser = _user;
    await _clearSession();
    if (previousUser != null) {
      await _writePendingReauth(previousUser);
      _reauthEmail = previousUser.email;
    }
    openDialog(AuthMode.login);
  }

  /// Localized (via `t`) error text for auth failures.
  String errorMessage(Object error,
      String Function(String key, [Map<String, String>? params]) t) {
    if (error is AccountMismatchError) {
      return t(
          'auth.errorPendingAccountMismatch', {'email': error.expectedEmail});
    }
    if (error is ApiRequestError) {
      if (error.status == 409 || error.code == 'conflict') {
        return t('auth.errorEmailExists');
      }
      if (error.status == 401) return t('auth.errorInvalidCredentials');
      if (error.status == 429 || error.code == 'rate_limited') {
        return t('auth.errorRateLimited');
      }
      if (error.status == 503 || error.code == 'email_delivery_failed') {
        return t('auth.errorEmailSendFailed');
      }
    }
    return t('auth.errorGeneric');
  }

  String verificationErrorMessage(
    Object error,
    String Function(String key, [Map<String, String>? params]) t,
  ) {
    if (error is ApiRequestError &&
        (error.status == 400 || error.status == 404 || error.status == 422)) {
      return t('auth.verifyEmailInvalidBody');
    }
    return errorMessage(error, t);
  }

  Future<void> _completeSignIn(AuthResponse response) async {
    final pendingReauth = await _readPendingReauth();
    if (pendingReauth != null && pendingReauth.id != response.user.id) {
      // Never upload the preserved data of one account into a different one.
      throw AccountMismatchError(pendingReauth.email);
    }
    if (pendingReauth == null) {
      // Local guest notes/rules/settings become part of the account on first
      // sign-in.
      await _store.adoptLocalDataForAccount(
        theme: _theme.preference,
        accent: _theme.accent,
      );
    }
    await _clearPendingReauth();
    _reauthEmail = null;
    await _api.setToken(response.token);
    _saveUser(response.user);
  }

  void _saveUser(UserPublic user) {
    _user = user;
    _storage.writeJson(_userKey, user.toJson());
    notifyListeners();
  }

  Future<void> _clearSession() async {
    await _api.setToken(null);
    _user = null;
    await _storage.delete(_userKey);
    notifyListeners();
  }

  Future<PendingReauth?> _readPendingReauth() async {
    final raw = await _storage.readJson(_pendingReauthKey);
    return raw != null ? PendingReauth.fromJson(raw) : null;
  }

  Future<void> _writePendingReauth(UserPublic user) => _storage.writeJson(
      _pendingReauthKey,
      PendingReauth(id: user.id, email: user.email).toJson());

  Future<void> _clearPendingReauth() => _storage.delete(_pendingReauthKey);
}
