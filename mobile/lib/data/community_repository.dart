import 'dart:typed_data';

import 'package:dio/dio.dart';

import '../domain/models.dart';
import 'api_client.dart';

/// Litiges, notifications, profil et réputation.
class CommunityRepository {
  CommunityRepository(this._api);
  final ApiClient _api;

  Future<Cached<Profile>> profile() async =>
      (await _api.getCached<Json>('/me')).map(Profile.fromJson);

  Future<void> updateProfile(String fullName, String? city) =>
      _api.patch<dynamic>('/me', data: {'full_name': fullName, 'city': city});

  Future<Reputation> reputation() async =>
      Reputation.fromJson(await _api.get('/me/reputation'));

  Future<({List<AppNotification> items, int unread})> notifications(
    int page,
  ) async {
    final j = await _api.get<Json>('/notifications', query: {'page': page});
    return (
      items: [
        for (final n in j['items'] as List) AppNotification.fromJson(n as Json),
      ],
      unread: (j['unread'] as num).toInt(),
    );
  }

  Future<void> markRead(String id) =>
      _api.post<dynamic>('/notifications/$id/read');

  Future<void> markAllRead() => _api.post<dynamic>('/notifications/read-all');

  Future<List<Dispute>> disputes() async => [
    for (final j in await _api.get<List<dynamic>>('/disputes'))
      Dispute.fromJson(j as Json),
  ];

  Future<DisputeDetail> dispute(String id) async =>
      DisputeDetail.fromJson(await _api.get('/disputes/$id'));

  Future<void> openDispute(
    String tontineId, {
    required String kind,
    required String title,
    required String description,
  }) => _api.post<dynamic>(
    '/tontines/$tontineId/disputes',
    data: {'kind': kind, 'title': title, 'description': description},
  );

  Future<void> sendMessage(String id, String body) =>
      _api.post<dynamic>('/disputes/$id/messages', data: {'body': body});

  /// `mediate`, `escalate` ou `take`.
  Future<void> disputeAction(String id, String action) =>
      _api.post<dynamic>('/disputes/$id/$action');

  Future<void> decide(
    String id, {
    required String outcome,
    required String reason,
    required bool faultConfirmed,
  }) => _api.post<dynamic>(
    '/disputes/$id/decision',
    data: {
      'outcome': outcome,
      'reason': reason,
      'fault_confirmed': faultConfirmed,
    },
  );

  Future<void> addEvidence(String id, Uint8List bytes) => _api.post<dynamic>(
    '/disputes/$id/evidence',
    // Le serveur identifie le type à partir du contenu.
    data: FormData.fromMap({
      'file': MultipartFile.fromBytes(bytes, filename: 'piece'),
    }),
  );

  Future<Uint8List> evidence(String disputeId, String evidenceId) =>
      _api.getBytes('/disputes/$disputeId/evidence/$evidenceId');
}
