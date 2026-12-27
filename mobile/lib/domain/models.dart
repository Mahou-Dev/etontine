/// Modèles métier, construits à partir des réponses de l'API.
library;

typedef Json = Map<String, dynamic>;

int _i(Object? v) => (v as num?)?.toInt() ?? 0;
int? _oi(Object? v) => (v as num?)?.toInt();
String _s(Object? v) => (v as String?) ?? '';
bool _b(Object? v) => v == true;
List<T> _list<T>(Object? v, T Function(Json) f) =>
    ((v as List?) ?? const []).map((e) => f(e as Json)).toList();
T? _opt<T>(Object? v, T Function(Json) f) => v == null ? null : f(v as Json);

class Profile {
  Profile.fromJson(Json j)
    : id = _s(j['id']),
      phone = _s(j['phone']),
      fullName = _s(j['full_name']),
      city = j['city'] as String?,
      role = _s(j['role']);
  final String id, phone, fullName, role;
  final String? city;
}

class Tontine {
  Tontine.fromJson(Json j)
    : id = _s(j['id']),
      organizerId = _s(j['organizer_id']),
      organizerName = _s(j['organizer_name']),
      name = _s(j['name']),
      description = _s(j['description']),
      category = _s(j['category']),
      visibility = _s(j['visibility']),
      contributionAmount = _i(j['contribution_amount']),
      frequency = _s(j['frequency']),
      maxMembers = _i(j['max_members']),
      memberCount = _i(j['member_count']),
      startDate = _s(j['start_date']),
      rules = _s(j['rules']),
      rulesVersion = _i(j['rules_version']),
      penaltyType = _s(j['penalty_type']),
      penaltyValue = _i(j['penalty_value']),
      graceDays = _i(j['grace_days']),
      allocationMethod = _s(j['allocation_method']),
      status = _s(j['status']),
      drawCommitment = j['draw_commitment'] as String?,
      drawSeed = j['draw_seed'] as String?;

  final String id, organizerId, organizerName, name, description, category;
  final String visibility, frequency, startDate, rules, penaltyType;
  final String allocationMethod, status;
  final int contributionAmount, maxMembers, memberCount, rulesVersion;
  final int penaltyValue, graceDays;
  final String? drawCommitment, drawSeed;

  bool get editable => status == 'draft' || status == 'pending';
  bool get started =>
      status == 'active' || status == 'suspended' || status == 'closed';
}

class MyMembership {
  MyMembership.fromJson(Json j)
    : id = _s(j['id']),
      role = _s(j['role']),
      status = _s(j['status']),
      acceptedRulesVersion = _i(j['accepted_rules_version']),
      payoutPosition = _oi(j['payout_position']);
  final String id, role, status;
  final int acceptedRulesVersion;
  final int? payoutPosition;
}

class TontineDetail {
  TontineDetail.fromJson(Json j)
    : tontine = Tontine.fromJson(j['tontine'] as Json),
      mine = _opt(j['my_membership'], MyMembership.fromJson),
      pendingRequests = _i(j['pending_requests']);
  final Tontine tontine;
  final MyMembership? mine;
  final int pendingRequests;

  bool get isMember => mine?.status == 'active';
  bool get isOrganizer => isMember && mine?.role == 'organizer';
  bool get mustAcceptRules =>
      isMember &&
      tontine.editable &&
      mine!.acceptedRulesVersion < tontine.rulesVersion;
}

class Member {
  Member.fromJson(Json j)
    : id = _s(j['id']),
      fullName = _s(j['full_name']),
      phone = _s(j['phone']),
      role = _s(j['role']),
      status = _s(j['status']),
      payoutPosition = _oi(j['payout_position']),
      rulesAccepted = _b(j['rules_accepted']);
  final String id, fullName, phone, role, status;
  final int? payoutPosition;
  final bool rulesAccepted;
}

class MembershipEvent {
  MembershipEvent.fromJson(Json j)
    : fullName = _s(j['full_name']),
      actorName = _s(j['actor_name']),
      event = _s(j['event']),
      createdAt = _s(j['created_at']);
  final String fullName, actorName, event, createdAt;
}

class Invitation {
  Invitation.fromJson(Json j)
    : id = _s(j['id']),
      url = _s(j['url']),
      expiresAt = _s(j['expires_at']);
  final String id, url, expiresAt;
}

class Cycle {
  Cycle.fromJson(Json j)
    : id = _s(j['id']),
      tontineId = _s(j['tontine_id']),
      number = _i(j['number']),
      dueDate = _s(j['due_date']),
      status = _s(j['status']),
      beneficiaryMembershipId = _s(j['beneficiary_membership_id']),
      beneficiaryName = _s(j['beneficiary_name']),
      expected = _i(j['expected']),
      collected = _i(j['collected']),
      paidCount = _i(j['paid_count']),
      memberCount = _i(j['member_count']);
  final String id, tontineId, dueDate, status;
  final String beneficiaryMembershipId, beneficiaryName;
  final int number, expected, collected, paidCount, memberCount;
}

class MemberContribution {
  MemberContribution.fromJson(Json j)
    : membershipId = _s(j['membership_id']),
      fullName = _s(j['full_name']),
      status = _s(j['status']),
      amountDue = _i(j['amount_due']),
      penaltyDue = _i(j['penalty_due']),
      paidAt = j['paid_at'] as String?,
      paidLate = _b(j['paid_late']),
      overdue = _b(j['overdue']);
  final String membershipId, fullName, status;
  final int amountDue, penaltyDue;
  final String? paidAt;
  final bool paidLate, overdue;
}

class CycleDetail {
  CycleDetail.fromJson(Json j)
    : cycle = Cycle.fromJson(j['cycle'] as Json),
      contributions = _list(j['contributions'], MemberContribution.fromJson);
  final Cycle cycle;
  final List<MemberContribution> contributions;
}

class MyContribution {
  MyContribution.fromJson(Json j)
    : id = _s(j['id']),
      tontineId = _s(j['tontine_id']),
      tontineName = _s(j['tontine_name']),
      cycleNumber = _i(j['cycle_number']),
      dueDate = _s(j['due_date']),
      amountDue = _i(j['amount_due']),
      penaltyDue = _i(j['penalty_due']),
      status = _s(j['status']),
      paymentId = j['payment_id'] as String?,
      payable = _b(j['payable']),
      overdue = _b(j['overdue']);
  final String id, tontineId, tontineName, dueDate, status;
  final int cycleNumber, amountDue, penaltyDue;
  final String? paymentId;
  final bool payable, overdue;

  int get total => amountDue + penaltyDue;
}

class UpcomingPayout {
  UpcomingPayout.fromJson(Json j)
    : tontineId = _s(j['tontine_id']),
      tontineName = _s(j['tontine_name']),
      dueDate = _s(j['due_date']),
      expectedAmount = _i(j['expected_amount']);
  final String tontineId, tontineName, dueDate;
  final int expectedAmount;
}

class Dashboard {
  Dashboard.fromJson(Json j)
    : nextDue = _opt(j['next_due'], MyContribution.fromJson),
      overdueCount = _i(j['overdue_count']),
      totalContributed = _i(j['total_contributed']),
      activeTontines = _i(j['active_tontines']),
      myTurn = _opt(j['my_turn'], UpcomingPayout.fromJson),
      unread = _i(j['unread_notifications']);
  final MyContribution? nextDue;
  final UpcomingPayout? myTurn;
  final int overdueCount, totalContributed, activeTontines, unread;
}

class Payment {
  Payment.fromJson(Json j)
    : id = _s(j['id']),
      contributionId = _s(j['contribution_id']),
      tontineId = _s(j['tontine_id']),
      amount = _i(j['amount']),
      status = _s(j['status']),
      failureReason = j['failure_reason'] as String?,
      checkoutUrl = j['checkout_url'] as String?;
  final String id, contributionId, tontineId, status;
  final int amount;
  final String? failureReason, checkoutUrl;

  bool get pending => status == 'pending';

  /// Seul le serveur déclare un paiement réussi.
  bool get succeeded => status == 'succeeded';
}

class Receipt {
  Receipt.fromJson(Json j)
    : paymentId = _s(j['payment_id']),
      reference = _s(j['journal_reference']),
      payerName = _s(j['payer_name']),
      tontineName = _s(j['tontine_name']),
      cycleNumber = _i(j['cycle_number']),
      amount = _i(j['amount']),
      penaltyAmount = _i(j['penalty_amount']),
      confirmedAt = _s(j['confirmed_at']),
      status = _s(j['status']),
      notice = _s(j['notice']);
  final String paymentId, reference, payerName, tontineName;
  final String confirmedAt, status, notice;
  final int cycleNumber, amount, penaltyAmount;
}

class Releasable {
  Releasable.fromJson(Json j)
    : cycleId = _s(j['cycle_id']),
      number = _i(j['number']),
      beneficiaryName = _s(j['beneficiary_name']),
      amount = _i(j['amount']),
      partial = _b(j['partial']);
  final String cycleId, beneficiaryName;
  final int number, amount;
  final bool partial;
}

class Funds {
  Funds.fromJson(Json j)
    : collected = _i(j['collected']),
      blocked = _i(j['blocked']),
      available = _i(j['available']),
      released = _i(j['released']),
      pendingPayout = _i(j['pending_payout']),
      releasable = _opt(j['releasable_cycle'], Releasable.fromJson),
      canRelease = _b(j['can_release']),
      payoutSimulationUrl = j['payout_simulation_url'] as String?,
      blockedReason = j['release_blocked_reason'] as String?,
      notice = _s(j['notice']);
  final int collected, blocked, available, released, pendingPayout;
  final Releasable? releasable;
  final bool canRelease;
  final String? payoutSimulationUrl, blockedReason;
  final String notice;
}

class GroupWallet {
  GroupWallet.fromJson(Json j)
    : tontineId = _s(j['tontine_id']),
      name = _s(j['name']),
      status = _s(j['status']),
      held = _i(j['held']),
      contributed = _i(j['my_contributed']),
      received = _i(j['my_received']);
  final String tontineId, name, status;
  final int held, contributed, received;
}

class Wallet {
  Wallet.fromJson(Json j)
    : contributed = _i(j['contributed']),
      received = _i(j['received']),
      groups = _list(j['groups'], GroupWallet.fromJson),
      notice = _s(j['notice']);
  final int contributed, received;
  final List<GroupWallet> groups;
  final String notice;
}

class Movement {
  Movement.fromJson(Json j)
    : reference = _s(j['reference']),
      type = _s(j['tx_type']),
      description = _s(j['description']),
      amount = _i(j['amount']),
      createdAt = _s(j['created_at']);
  final String reference, type, description, createdAt;
  final int amount;
}

class Paged<T> {
  Paged(this.items, {required this.hasMore});
  Paged.fromJson(Json j, T Function(Json) f)
    : items = _list(j['items'], f),
      hasMore = _b(j['has_more']);
  final List<T> items;
  final bool hasMore;
}

class OrderEntry {
  OrderEntry.fromJson(Json j)
    : membershipId = _s(j['membership_id']),
      fullName = _s(j['full_name']),
      position = _i(j['position']),
      ticket = j['draw_ticket'] as String?;
  final String membershipId, fullName;
  final int position;
  final String? ticket;
}

class AllocationOrder {
  AllocationOrder.fromJson(Json j)
    : method = _s(j['method']),
      commitment = j['commitment'] as String?,
      seed = j['seed'] as String?,
      entries = _list(j['entries'], OrderEntry.fromJson);
  final String method;
  final String? commitment, seed;
  final List<OrderEntry> entries;
}

class Dispute {
  Dispute.fromJson(Json j)
    : id = _s(j['id']),
      tontineName = _s(j['tontine_name']),
      openedByName = _s(j['opened_by_name']),
      kind = _s(j['kind']),
      title = _s(j['title']),
      description = _s(j['description']),
      status = _s(j['status']),
      decision = j['decision'] as String?,
      createdAt = _s(j['created_at']);
  final String id, tontineName, openedByName, kind, title;
  final String description, status, createdAt;
  final String? decision;
}

class DisputeMessage {
  DisputeMessage.fromJson(Json j)
    : author = _s(j['author_name']),
      body = _s(j['body']),
      createdAt = _s(j['created_at']);
  final String author, body, createdAt;
}

class Evidence {
  Evidence.fromJson(Json j)
    : id = _s(j['id']),
      filename = _s(j['filename']),
      contentType = _s(j['content_type']),
      sizeBytes = _i(j['size_bytes']),
      sha256 = _s(j['sha256']);
  final String id, filename, contentType, sha256;
  final int sizeBytes;
}

class DisputeDetail {
  DisputeDetail.fromJson(Json j)
    : dispute = Dispute.fromJson(j['dispute'] as Json),
      messages = _list(j['messages'], DisputeMessage.fromJson),
      evidence = _list(j['evidence'], Evidence.fromJson),
      actions = ((j['actions'] as List?) ?? const []).cast<String>();
  final Dispute dispute;
  final List<DisputeMessage> messages;
  final List<Evidence> evidence;
  final List<String> actions;
}

class AppNotification {
  AppNotification.fromJson(Json j)
    : id = _s(j['id']),
      kind = _s(j['kind']),
      title = _s(j['title']),
      body = _s(j['body']),
      tontineId = j['tontine_id'] as String?,
      read = j['read_at'] != null,
      createdAt = _s(j['created_at']);
  final String id, kind, title, body, createdAt;
  final String? tontineId;
  final bool read;
}

class ReputationFactor {
  ReputationFactor.fromJson(Json j)
    : label = _s(j['label']),
      count = _i(j['count']),
      points = _i(j['points']);
  final String label;
  final int count, points;
}

class Reputation {
  Reputation.fromJson(Json j)
    : score = _oi(j['score']),
      level = _s(j['level']),
      factors = _list(j['factors'], ReputationFactor.fromJson),
      explanation = _s(j['explanation']);
  final int? score;
  final String level, explanation;
  final List<ReputationFactor> factors;
}

class DeviceSession {
  DeviceSession.fromJson(Json j)
    : id = _s(j['id']),
      deviceName = _s(j['device_name']),
      platform = _s(j['platform']),
      lastUsedAt = _s(j['last_used_at']),
      current = _b(j['current']);
  final String id, deviceName, platform, lastUsedAt;
  final bool current;
}

class OtpChallenge {
  OtpChallenge.fromJson(Json j)
    : id = _s(j['challenge_id']),
      expiresIn = _i(j['expires_in']),
      devCode = j['dev_code'] as String?;
  final String id;
  final int expiresIn;
  final String? devCode;
}

/// Saisie d'une tontine (création et modification).
class TontineDraft {
  TontineDraft({
    required this.name,
    required this.description,
    required this.category,
    required this.visibility,
    required this.amount,
    required this.frequency,
    required this.maxMembers,
    required this.startDate,
    required this.rules,
    required this.penaltyType,
    required this.penaltyValue,
    required this.graceDays,
    required this.allocationMethod,
  });
  final String name, description, category, visibility, frequency;
  final String startDate, rules, penaltyType, allocationMethod;
  final int amount, maxMembers, penaltyValue, graceDays;

  Json toJson() => {
    'name': name,
    'description': description,
    'category': category,
    'visibility': visibility,
    'contribution_amount': amount,
    'frequency': frequency,
    'max_members': maxMembers,
    'start_date': startDate,
    'rules': rules,
    'penalty_type': penaltyType,
    'penalty_value': penaltyValue,
    'grace_days': graceDays,
    'allocation_method': allocationMethod,
  };
}
