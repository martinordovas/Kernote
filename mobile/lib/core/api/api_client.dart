/// Thin HTTP client for the Kernote API. Owns the optional bearer token so
/// every sync/data request is authenticated when an account is signed in;
/// without a token the rest of the app never calls data endpoints.
library;

import 'dart:convert';

import 'package:dio/dio.dart';

import '../i18n/strings.dart';
import '../models/auth.dart';
import '../models/sync.dart';
import 'api_config.dart';

/// Error raised for any failed API call, including network failures (status 0).
class ApiRequestError implements Exception {
  const ApiRequestError(
      {required this.status, required this.code, required this.message});

  final int status;
  final String code;
  final String message;

  bool get isNetworkError => status == 0;
  bool get isUnauthorized => status == 401;

  @override
  String toString() => 'ApiRequestError($status, $code, $message)';
}

class ApiClient {
  ApiClient({required ApiConfig config, required Dio dio})
      : _config = config,
        _dio = dio;

  final ApiConfig _config;
  final Dio _dio;

  String? _token;

  bool get hasToken => _token != null;

  /// Restore a previously persisted token (called once at boot).
  void restoreToken(String? token) => _token = token;

  /// Persist the token through [onTokenChanged]; the in-memory value updates
  /// synchronously so in-flight requests can use it immediately, and the
  /// caller awaits the storage write so the session is durable when it
  /// returns.
  Future<void> Function(String? token)? onTokenChanged;

  Future<void> setToken(String? token) async {
    _token = token;
    await onTokenChanged?.call(token);
  }

  Options _options({bool auth = true}) {
    final headers = <String, String>{};
    if (auth && _token != null) headers['Authorization'] = 'Bearer $_token';
    return Options(headers: headers);
  }

  Future<SyncResponse> pull(int since) async {
    final response = await _run(
      _dio.get<Object?>('${_config.apiBaseUrl}/sync',
          queryParameters: {'since': since}, options: _options()),
    );
    return SyncResponse.fromJson(_asMap(response, 'sync response'));
  }

  Future<SyncResponse> push(SyncRequest request) async {
    final response = await _run(
      _dio.post<Object?>('${_config.apiBaseUrl}/sync',
          data: request.toJson(), options: _options()),
    );
    return SyncResponse.fromJson(_asMap(response, 'sync response'));
  }

  Future<AuthResponse> register(RegisterRequest request) async {
    final response = await _run(
      _dio.post<Object?>('${_config.apiBaseUrl}/auth/register',
          data: request.toJson(), options: _options(auth: false)),
    );
    return AuthResponse.fromJson(_asMap(response, 'auth response'));
  }

  Future<AuthResponse> login(LoginRequest request) async {
    final response = await _run(
      _dio.post<Object?>('${_config.apiBaseUrl}/auth/login',
          data: request.toJson(), options: _options(auth: false)),
    );
    return AuthResponse.fromJson(_asMap(response, 'auth response'));
  }

  Future<void> verifyEmail(VerifyEmailRequest request) async {
    await _run(
      _dio.post<Object?>('${_config.apiBaseUrl}/auth/verify-email',
          data: request.toJson(), options: _options(auth: false)),
    );
  }

  Future<void> resendVerification() async {
    await _run(
      _dio.post<Object?>('${_config.apiBaseUrl}/auth/resend-verification',
          data: <String, Object?>{}, options: _options()),
    );
  }

  Future<UserPublic> me() async {
    final response = await _run(
      _dio.get<Object?>('${_config.apiBaseUrl}/auth/me', options: _options()),
    );
    return UserPublic.fromJson(_asMap(response, 'user'));
  }

  Future<void> logout() async {
    await _run(
      _dio.post<Object?>('${_config.apiBaseUrl}/auth/logout',
          data: <String, Object?>{}, options: _options()),
    );
  }

  Future<HealthResponse> health() async {
    final response = await _run(
      _dio.get<Object?>('${_config.apiBaseUrl}/health',
          options: _options(auth: false)),
    );
    return HealthResponse.fromJson(_asMap(response, 'health response'));
  }

  Future<Object?> _run(Future<Response<Object?>> request) async {
    try {
      final response = await request;
      return response.data;
    } on DioException catch (error) {
      final response = error.response;
      if (response != null) {
        final status = response.statusCode ?? 0;
        var code = 'request_failed';
        var message = I18n.en.t('errors.requestFailed', {'status': '$status'});
        final data = response.data;
        if (data is Map<String, Object?>) {
          final apiError = ApiError.fromJson(data);
          code = apiError.code;
          message = apiError.message;
        } else if (data is Map) {
          final apiError = ApiError.fromJson(Map<String, Object?>.from(data));
          code = apiError.code;
          message = apiError.message;
        }
        // Non-JSON bodies (proxies, captive portals) are never surfaced
        // verbatim; the localized fallback above stays in place.
        throw ApiRequestError(status: status, code: code, message: message);
      }
      // No response: network-level failure (mirrors status 0 in the web app).
      throw ApiRequestError(
        status: 0,
        code: 'request_failed',
        message: I18n.en.t('errors.serverUnreachable'),
      );
    }
  }

  Map<String, Object?> _asMap(Object? value, String what) {
    if (value is Map<String, Object?>) return value;
    if (value is Map) return Map<String, Object?>.from(value);
    if (value is String) {
      final decoded = jsonDecode(value);
      if (decoded is Map) return Map<String, Object?>.from(decoded);
    }
    throw FormatException('Unexpected $what payload');
  }
}
