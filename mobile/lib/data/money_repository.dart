import 'dart:typed_data';

import '../domain/models.dart';
import 'api_client.dart';

class MoneyRepository {
  MoneyRepository(this._api);
  final ApiClient _api;

  Future<Cached<Dashboard>> dashboard() async =>
      (await _api.getCached<Json>('/me/dashboard')).map(Dashboard.fromJson);

  Future<Cached<List<MyContribution>>> contributions(
    String status, {
    int page = 1,
  }) async => (await _api.getCached<List<dynamic>>(
    '/me/contributions',
    query: {'status': status, 'page': page},
  )).map((l) => [for (final j in l) MyContribution.fromJson(j as Json)]);

  Future<Cached<Wallet>> wallet() async =>
      (await _api.getCached<Json>('/me/wallet')).map(Wallet.fromJson);

  /// La même clé rejouée renvoie le même paiement : jamais deux débits.
  Future<Payment> pay(String contributionId, String idempotencyKey) async =>
      Payment.fromJson(
        await _api.post(
          '/contributions/$contributionId/pay',
          headers: {'Idempotency-Key': idempotencyKey},
        ),
      );

  Future<Payment> payment(String id) async =>
      Payment.fromJson(await _api.get('/payments/$id'));

  Future<Receipt> receipt(String paymentId) async =>
      Receipt.fromJson(await _api.get('/payments/$paymentId/receipt'));

  Future<Cached<Funds>> funds(String tontineId) async =>
      (await _api.getCached<Json>('/tontines/$tontineId/funds'))
          .map(Funds.fromJson);

  Future<void> release(String cycleId) =>
      _api.post<dynamic>('/cycles/$cycleId/release');

  Future<Paged<Movement>> movements(String tontineId, int page) async =>
      Paged.fromJson(
        await _api.get('/tontines/$tontineId/movements', query: {'page': page}),
        Movement.fromJson,
      );

  Future<Uint8List> exportCsv(String tontineId) =>
      _api.getBytes('/tontines/$tontineId/export.csv');
}
