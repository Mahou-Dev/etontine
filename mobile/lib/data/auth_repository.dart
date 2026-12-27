import 'dart:io' show Platform;

import '../domain/models.dart';
import 'api_client.dart';
import 'session_store.dart';

class AuthRepository {
  AuthRepository(this._api, this._session);
  final ApiClient _api;
  final SessionStore _session;

  Future<Map<String, dynamic>> _device() async {
    final os = '${Platform.operatingSystem} ${Platform.operatingSystemVersion}';
    return {
      'uid': await _session.deviceUid(),
      'name': os.length > 80 ? os.substring(0, 80) : os,
      'platform': Platform.operatingSystem,
    };
  }

  Future<OtpChallenge> requestOtp(String phone, String purpose) async =>
      OtpChallenge.fromJson(
        await _api.post(
          '/auth/otp/request',
          data: {'phone': phone, 'purpose': purpose},
        ),
      );

  Future<String> verifyOtp(
    String challengeId,
    String phone,
    String purpose,
    String code,
  ) async {
    final j = await _api.post<Json>(
      '/auth/otp/verify',
      data: {
        'challenge_id': challengeId,
        'phone': phone,
        'purpose': purpose,
        'code': code,
      },
    );
    return j['verification_token'] as String;
  }

  Future<void> _open(String path, Json body) async {
    final j = await _api.post<Json>(
      path,
      data: {...body, 'device': await _device()},
    );
    await _session.save(Session.fromJson(j));
  }

  Future<void> register({
    required String verificationToken,
    required String fullName,
    required String pin,
    String? city,
  }) => _open('/auth/register', {
    'verification_token': verificationToken,
    'full_name': fullName,
    'city': city,
    'pin': pin,
  });

  Future<void> login(String phone, String pin, {String? verificationToken}) =>
      _open('/auth/login', {
        'phone': phone,
        'pin': pin,
        'verification_token': verificationToken,
      });

  Future<void> recover(String verificationToken, String newPin) => _open(
    '/auth/recover',
    {'verification_token': verificationToken, 'new_pin': newPin},
  );

  /// La session locale est effacée même si le serveur est injoignable.
  Future<void> logout() async {
    try {
      await _api.post<dynamic>('/auth/logout');
    } catch (_) {
      // Sans réseau, le jeton d'accès expirera de lui-même.
    }
    await _session.clear();
  }

  Future<void> changePin(String current, String next) => _api.post<dynamic>(
    '/auth/change-pin',
    data: {'current_pin': current, 'new_pin': next},
  );

  Future<List<DeviceSession>> sessions() async => [
    for (final j in await _api.get<List<dynamic>>('/auth/sessions'))
      DeviceSession.fromJson(j as Json),
  ];

  Future<void> revokeSession(String id) =>
      _api.delete<dynamic>('/auth/sessions/$id');

  Future<void> deactivate(String pin) async {
    await _api.post<dynamic>('/me/deactivate', data: {'pin': pin});
    await _session.clear();
  }
}
