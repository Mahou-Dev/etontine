import 'package:flutter_secure_storage/flutter_secure_storage.dart';

/// Stockage chiffré clé/valeur (Keystore Android, Keychain iOS).
abstract interface class SecretStore {
  Future<String?> read(String key);
  Future<void> write(String key, String value);
  Future<void> delete(String key);
  Future<void> deleteWhere(bool Function(String key) test);
}

class SecureSecretStore implements SecretStore {
  const SecureSecretStore([this._storage = const FlutterSecureStorage()]);
  final FlutterSecureStorage _storage;

  @override
  Future<String?> read(String key) async {
    try {
      return await _storage.read(key: key);
    } catch (_) {
      // Clé de chiffrement perdue (restauration d'appareil) : on repart à zéro.
      await _storage.deleteAll();
      return null;
    }
  }

  @override
  Future<void> write(String key, String value) =>
      _storage.write(key: key, value: value);

  @override
  Future<void> delete(String key) => _storage.delete(key: key);

  @override
  Future<void> deleteWhere(bool Function(String key) test) async {
    final all = await _storage.readAll();
    for (final key in all.keys.where(test)) {
      await _storage.delete(key: key);
    }
  }
}

/// Utilisé par les tests.
class MemorySecretStore implements SecretStore {
  final values = <String, String>{};

  @override
  Future<String?> read(String key) async => values[key];
  @override
  Future<void> write(String key, String value) async => values[key] = value;
  @override
  Future<void> delete(String key) async => values.remove(key);
  @override
  Future<void> deleteWhere(bool Function(String key) test) async =>
      values.removeWhere((k, _) => test(k));
}
