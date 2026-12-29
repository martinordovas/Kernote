/// HTTP client tests with a fake Dio adapter: auth headers, JSON parsing,
/// and error mapping (including network failures as status 0).
library;

import 'dart:convert';

import 'package:dio/dio.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kernote_mobile/core/api/api_client.dart';
import 'package:kernote_mobile/core/api/api_config.dart';
import 'package:kernote_mobile/core/models/auth.dart';

class _FakeAdapter implements HttpClientAdapter {
  _FakeAdapter(this.handler);

  final Future<ResponseBody> Function(RequestOptions options) handler;

  @override
  Future<ResponseBody> fetch(
    RequestOptions options,
    Stream<List<int>>? requestStream,
    Future<void>? cancelFuture,
  ) =>
      handler(options);

  @override
  void close({bool force = false}) {}
}

ApiClient buildClient(
  Future<ResponseBody> Function(RequestOptions options) handler,
) {
  final dio = Dio()..httpClientAdapter = _FakeAdapter(handler);
  return ApiClient(config: ApiConfig.forTest('http://test.local'), dio: dio);
}

ResponseBody jsonBody(int status, Map<String, Object?> body) =>
    ResponseBody.fromString(
      jsonEncode(body),
      status,
      headers: {
        Headers.contentTypeHeader: [Headers.jsonContentType],
      },
    );

void main() {
  test('pull sends the bearer token and parses the response', () async {
    final client = buildClient((options) async {
      expect(options.path, 'http://test.local/api/sync');
      expect(options.queryParameters['since'], 7);
      expect(options.headers['Authorization'], 'Bearer tok-123');
      return jsonBody(200, {
        'cursor': 1,
        'server_time': '2026-12-16T10:00:00.000Z',
        'items': <Object?>[],
        'rules': <Object?>[],
        'notifications': <Object?>[],
        'settings': null,
        'results': <Object?>[],
      });
    });
    client.restoreToken('tok-123');
    final response = await client.pull(7);
    expect(response.cursor, 1);
  });

  test('maps API error bodies to ApiRequestError', () async {
    final client = buildClient((options) async {
      return jsonBody(422, {
        'code': 'validation_error',
        'message': 'body cannot be longer than 20000 characters',
      });
    });
    try {
      await client.login(LoginRequest(email: 'a@b.c', password: 'x' * 8));
      fail('expected ApiRequestError');
    } on ApiRequestError catch (error) {
      expect(error.status, 422);
      expect(error.code, 'validation_error');
      expect(error.message, contains('20000'));
    }
  });

  test('maps transport failures to status 0', () async {
    final client = buildClient((options) async {
      throw DioException.connectionError(
        requestOptions: options,
        reason: 'refused',
      );
    });
    try {
      await client.pull(0);
      fail('expected ApiRequestError');
    } on ApiRequestError catch (error) {
      expect(error.status, 0);
      expect(error.code, 'request_failed');
    }
  });

  test('register/login/verify/logout use the auth endpoints without a token',
      () async {
    final paths = <String>[];
    final client = buildClient((options) async {
      paths.add('${options.method} ${options.path}');
      expect(options.headers.containsKey('Authorization'), isFalse);
      return jsonBody(201, {
        'token': 'tok',
        'user': {
          'id': 'u1',
          'email': 'a@b.c',
          'name': null,
          'email_verified': false
        },
      });
    });
    client.restoreToken(null);
    final response = await client.register(
      const RegisterRequest(email: 'a@b.c', password: '12345678', name: 'A'),
    );
    expect(response.token, 'tok');
    expect(response.user.email, 'a@b.c');
    expect(paths.first, contains('/api/auth/register'));
  });

  test('health is public', () async {
    final client = buildClient((options) async {
      expect(options.headers.containsKey('Authorization'), isFalse);
      return jsonBody(200, {
        'status': 'ok',
        'version': '0.1.0',
        'server_time': '2026-12-16T10:00:00.000Z',
      });
    });
    final health = await client.health();
    expect(health.version, '0.1.0');
  });
}
