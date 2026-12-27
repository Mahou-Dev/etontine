import 'dart:convert';
import 'dart:typed_data';

import 'package:dio/dio.dart';
import 'package:etontine/data/api_client.dart';
import 'package:etontine/data/secret_store.dart';
import 'package:etontine/data/session_store.dart';
import 'package:etontine/domain/failure.dart';
import 'package:flutter_test/flutter_test.dart';

typedef Reply = (int, Object);

class FakeAdapter implements HttpClientAdapter {
  FakeAdapter(this.handle);
  final Reply Function(RequestOptions) handle;
  bool offline = false;
  final paths = <String>[];

  @override
  Future<ResponseBody> fetch(
    RequestOptions options,
    Stream<Uint8List>? requestStream,
    Future<void>? cancelFuture,
  ) async {
    paths.add(options.path);
    if (offline) {
      throw DioException.connectionError(
        requestOptions: options,
        reason: 'hors ligne',
      );
    }
    final (status, body) = handle(options);
    return ResponseBody.fromString(
      jsonEncode(body),
      status,
      headers: {
        Headers.contentTypeHeader: [Headers.jsonContentType],
      },
    );
  }

  @override
  void close({bool force = false}) {}
}

const _expired = {
  'error': {'code': 'session_expired', 'message': 'Session expirée.'},
};

void main() {
  late MemorySecretStore secrets;
  late SessionStore session;
  var expirations = 0;

  setUp(() async {
    expirations = 0;
    secrets = MemorySecretStore();
    session = SessionStore(secrets);
    await session.save(
      const Session(
        accessToken: 'vieux',
        refreshToken: 'r1',
        userId: 'u1',
        role: 'user',
      ),
    );
  });

  ApiClient client(FakeAdapter adapter) => ApiClient(
    baseUrl: 'https://api.test',
    session: session,
    secrets: secrets,
    onSessionExpired: () => expirations++,
    adapter: adapter,
  );

  test(
    'des appels simultanés ne renouvellent la session qu’une fois',
    () async {
      final adapter = FakeAdapter((o) {
        if (o.path == '/auth/refresh') {
          return (
            200,
            {
              'access_token': 'neuf',
              'refresh_token': 'r2',
              'user_id': 'u1',
              'role': 'user',
            },
          );
        }
        return o.headers['Authorization'] == 'Bearer neuf'
            ? (200, {'ok': true})
            : (401, _expired);
      });
      final api = client(adapter);

      final results = await Future.wait([
        api.get<dynamic>('/a'),
        api.get<dynamic>('/b'),
        api.get<dynamic>('/c'),
      ]);

      expect(results, everyElement(containsPair('ok', true)));
      expect(adapter.paths.where((p) => p == '/auth/refresh'), hasLength(1));
      expect(session.current!.refreshToken, 'r2');
    },
  );

  test('un renouvellement refusé ferme la session et vide le cache', () async {
    await secrets.write('cache:u1:/me?', '{}');
    final api = client(FakeAdapter((_) => (401, _expired)));

    await expectLater(api.get<dynamic>('/a'), throwsA(isA<Failure>()));

    expect(session.current, isNull);
    expect(expirations, 1);
    expect(secrets.values.keys.where((k) => k.startsWith('cache:')), isEmpty);
  });

  test('hors ligne, la dernière réponse est servie et signalée', () async {
    final adapter = FakeAdapter((_) => (200, {'n': 1}));
    final api = client(adapter);
    expect((await api.getCached<Map<String, dynamic>>('/me')).offline, isFalse);

    adapter.offline = true;
    final cached = await api.getCached<Map<String, dynamic>>('/me');
    expect(cached.offline, isTrue);
    expect(cached.value['n'], 1);
  });

  test(
    'hors ligne, une opération échoue et la session est conservée',
    () async {
      final api = client(FakeAdapter((_) => (200, {}))..offline = true);

      await expectLater(
        api.post<dynamic>('/contributions/x/pay'),
        throwsA(isA<Failure>().having((f) => f.isNetwork, 'réseau', isTrue)),
      );
      expect(session.current, isNotNull);
    },
  );

  test("le message d'erreur du serveur est restitué", () async {
    final api = client(
      FakeAdapter(
        (_) => (
          409,
          {
            'error': {'code': 'already_paid', 'message': 'Déjà réglée.'},
          },
        ),
      ),
    );

    await expectLater(
      api.post<dynamic>('/x'),
      throwsA(
        isA<Failure>().having((f) => f.message, 'message', 'Déjà réglée.'),
      ),
    );
  });
}
