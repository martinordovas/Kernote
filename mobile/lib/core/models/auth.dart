/// Wire models for the optional-account auth endpoints.
library;

import 'json.dart';

class ApiError {
  const ApiError({required this.code, required this.message});

  final String code;
  final String message;

  factory ApiError.fromJson(Map<String, Object?> json) => ApiError(
        code: jsonString(json, 'code') ?? 'request_failed',
        message: jsonString(json, 'message') ?? '',
      );
}

class UserPublic {
  const UserPublic({
    required this.id,
    required this.email,
    this.name,
    required this.emailVerified,
  });

  final String id;
  final String email;
  final String? name;
  final bool emailVerified;

  factory UserPublic.fromJson(Map<String, Object?> json) => UserPublic(
        id: jsonAs<String>(json['id'], 'user id'),
        email: jsonString(json, 'email') ?? '',
        name: jsonString(json, 'name'),
        emailVerified: jsonBool(json, 'email_verified') ?? false,
      );

  Map<String, Object?> toJson() => {
        'id': id,
        'email': email,
        'name': name,
        'email_verified': emailVerified,
      };
}

class AuthResponse {
  const AuthResponse({required this.token, required this.user});

  final String token;
  final UserPublic user;

  factory AuthResponse.fromJson(Map<String, Object?> json) => AuthResponse(
        token: jsonAs<String>(json['token'], 'auth token'),
        user: UserPublic.fromJson(jsonAsMap(json['user'], 'auth user')),
      );
}

class LoginRequest {
  const LoginRequest({required this.email, required this.password});

  final String email;
  final String password;

  Map<String, Object?> toJson() => {'email': email, 'password': password};
}

class RegisterRequest {
  const RegisterRequest(
      {required this.email, required this.password, this.name});

  final String email;
  final String password;
  final String? name;

  Map<String, Object?> toJson() =>
      {'email': email, 'password': password, 'name': name};
}

class VerifyEmailRequest {
  const VerifyEmailRequest({required this.token});

  final String token;

  Map<String, Object?> toJson() => {'token': token};
}

class HealthResponse {
  const HealthResponse(
      {required this.status, required this.version, required this.serverTime});

  final String status;
  final String version;
  final String serverTime;

  factory HealthResponse.fromJson(Map<String, Object?> json) => HealthResponse(
        status: jsonString(json, 'status') ?? '',
        version: jsonString(json, 'version') ?? '',
        serverTime: jsonString(json, 'server_time') ?? '',
      );
}
