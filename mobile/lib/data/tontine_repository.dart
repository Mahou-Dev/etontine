import '../domain/models.dart';
import 'api_client.dart';

class TontineRepository {
  TontineRepository(this._api);
  final ApiClient _api;

  List<T> _map<T>(List<dynamic> l, T Function(Json) f) => [
    for (final j in l) f(j as Json),
  ];

  Future<Cached<List<Tontine>>> mine() async =>
      (await _api.getCached<List<dynamic>>('/tontines'))
          .map((l) => _map(l, Tontine.fromJson));

  Future<Paged<Tontine>> explore({
    String? search,
    String? category,
    String? frequency,
    int? maxAmount,
    required int page,
  }) async => Paged.fromJson(
    await _api.get<Json>(
      '/explore',
      query: {
        if (search != null && search.isNotEmpty) 'search': search,
        'category': ?category,
        'frequency': ?frequency,
        'max_amount': ?maxAmount,
        'page': page,
      },
    ),
    Tontine.fromJson,
  );

  Future<Cached<TontineDetail>> detail(String id) async =>
      (await _api.getCached<Json>('/tontines/$id')).map(TontineDetail.fromJson);

  Future<Tontine> create(TontineDraft d) async =>
      Tontine.fromJson(await _api.post('/tontines', data: d.toJson()));

  Future<Tontine> update(String id, TontineDraft d) async =>
      Tontine.fromJson(await _api.patch('/tontines/$id', data: d.toJson()));

  /// `publish`, `start`, `suspend`, `resume` ou `cancel`.
  Future<void> transition(String id, String action) =>
      _api.post<dynamic>('/tontines/$id/$action');

  Future<void> acceptRules(String id, int version) => _api.post<dynamic>(
    '/tontines/$id/accept-rules',
    data: {'rules_version': version},
  );

  Future<AllocationOrder> order(String id) async =>
      AllocationOrder.fromJson(await _api.get('/tontines/$id/order'));

  Future<void> publishOrder(String id, List<String> membershipIds) =>
      _api.put<dynamic>(
        '/tontines/$id/order',
        data: {'membership_ids': membershipIds},
      );

  Future<List<Member>> members(String id) async =>
      _map(await _api.get('/tontines/$id/members'), Member.fromJson);

  Future<Reputation> memberReputation(String id, String memberId) async =>
      Reputation.fromJson(
        await _api.get('/tontines/$id/members/$memberId/reputation'),
      );

  /// `approve`, `reject` ou `remove`.
  Future<void> memberAction(String id, String memberId, String action) =>
      _api.post<dynamic>('/tontines/$id/members/$memberId/$action');

  Future<void> leave(String id) => _api.post<dynamic>('/tontines/$id/leave');

  Future<void> join(String id) => _api.post<dynamic>('/tontines/$id/join');

  Future<Invitation> createInvitation(String id) async => Invitation.fromJson(
    await _api.post('/tontines/$id/invitations', data: <String, dynamic>{}),
  );

  Future<void> revokeInvitation(String id, String invitationId) =>
      _api.delete<dynamic>('/tontines/$id/invitations/$invitationId');

  Future<Tontine> invitation(String token) async =>
      Tontine.fromJson(await _api.get('/invitations/$token'));

  Future<Tontine> joinInvitation(String token) async =>
      Tontine.fromJson(await _api.post('/invitations/$token/join'));

  Future<List<MembershipEvent>> history(String id) async =>
      _map(await _api.get('/tontines/$id/history'), MembershipEvent.fromJson);

  Future<List<Cycle>> cycles(String id) async =>
      _map(await _api.get('/tontines/$id/cycles'), Cycle.fromJson);

  Future<CycleDetail> cycle(String cycleId) async =>
      CycleDetail.fromJson(await _api.get('/cycles/$cycleId'));

  Future<void> report(String id, String reason) =>
      _api.post<dynamic>('/tontines/$id/report', data: {'reason': reason});
}
