import 'dart:convert';
import 'dart:math';

import 'secret_store.dart';

class Session {
  const Session({
    required this.accessToken,
    required this.refreshToken,
    required this.userId,
    required this.role,
  });

  Session.fromJson(Map<String, dynamic> j)
    : accessToken = j['access_token'] as String,
      refreshToken = j['refresh_token'] as String,
      userId = j['user_id'] as String,
      role = j['role'] as String;

  final String accessToken, refreshToken, userId, role;

  Map<String, dynamic> toJson() => {
    'access_token': accessToken,
    'refresh_token': refreshToken,
    'user_id': userId,
    'role': role,
  };
}

String randomHex(int bytes) {
  final r = Random.secure();
  return List.generate(
    bytes,
    (_) => r.nextInt(256).toRadixString(16).padLeft(2, '0'),
  ).join();
}

class SessionStore {
  SessionStore(this._secrets);
  final SecretStore _secrets;
  Session? _current;

  Session? get current => _current;

  Future<Session?> load() async {
    final raw = await _secrets.read('session');
    if (raw == null) return null;
    try {
      return _current = Session.fromJson(
        jsonDecode(raw) as Map<String, dynamic>,
      );
    } catch (_) {
      await clear();
      return null;
    }
  }

  Future<void> save(Session session) async {
    final previous = _current?.userId;
    _current = session;
    // Un autre compte sur le même appareil ne doit rien voir du précédent.
    if (previous != null && previous != session.userId) await clearCache();
    await _secrets.write('session', jsonEncode(session.toJson()));
  }

  Future<void> clear() async {
    _current = null;
    await _secrets.delete('session');
    await clearCache();
  }

  Future<void> clearCache() =>
      _secrets.deleteWhere((k) => k.startsWith('cache:'));

  /// Identifiant stable de cette installation, pour la confiance d'appareil.
  Future<String> deviceUid() async {
    final existing = await _secrets.read('device_uid');
    if (existing != null) return existing;
    final uid = randomHex(16);
    await _secrets.write('device_uid', uid);
    return uid;
  }
}
