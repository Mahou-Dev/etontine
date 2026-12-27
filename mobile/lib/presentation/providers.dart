/// Injection de dépendances et état partagé (Riverpod).
library;

import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../core/config.dart';
import '../data/api_client.dart';
import '../data/auth_repository.dart';
import '../data/community_repository.dart';
import '../data/money_repository.dart';
import '../data/push_service.dart';
import '../data/secret_store.dart';
import '../data/session_store.dart';
import '../data/tontine_repository.dart';
import '../domain/models.dart';

final secretStoreProvider = Provider<SecretStore>(
  (ref) => const SecureSecretStore(),
);
final sessionStoreProvider = Provider(
  (ref) => SessionStore(ref.watch(secretStoreProvider)),
);
final pushProvider = Provider<PushService>((ref) => const NoopPushService());

final apiProvider = Provider(
  (ref) => ApiClient(
    baseUrl: Config.apiBaseUrl,
    session: ref.watch(sessionStoreProvider),
    secrets: ref.watch(secretStoreProvider),
    onSessionExpired: () => ref.read(sessionProvider.notifier).expired(),
  ),
);

final authRepoProvider = Provider(
  (ref) =>
      AuthRepository(ref.watch(apiProvider), ref.watch(sessionStoreProvider)),
);
final tontineRepoProvider = Provider(
  (ref) => TontineRepository(ref.watch(apiProvider)),
);
final moneyRepoProvider = Provider(
  (ref) => MoneyRepository(ref.watch(apiProvider)),
);
final communityRepoProvider = Provider(
  (ref) => CommunityRepository(ref.watch(apiProvider)),
);

enum AuthStatus { loading, signedOut, signedIn }

class SessionController extends Notifier<AuthStatus> {
  @override
  AuthStatus build() {
    Future.microtask(_restore);
    return AuthStatus.loading;
  }

  Future<void> _restore() async {
    final session = await ref.read(sessionStoreProvider).load();
    session == null ? state = AuthStatus.signedOut : signedIn();
  }

  void signedIn() {
    state = AuthStatus.signedIn;
    ref.read(pushProvider).register(ref.read(apiProvider)).ignore();
  }

  Future<void> signOut() async {
    await ref.read(authRepoProvider).logout();
    state = AuthStatus.signedOut;
  }

  /// Session révoquée ou compte désactivé.
  void expired() => state = AuthStatus.signedOut;
}

final sessionProvider = NotifierProvider<SessionController, AuthStatus>(
  SessionController.new,
);

/// Rôle global (`user`, `arbiter`, `admin`) de la session en cours.
final roleProvider = Provider((ref) {
  ref.watch(sessionProvider);
  return ref.watch(sessionStoreProvider).current?.role ?? 'user';
});

final dashboardProvider = FutureProvider.autoDispose(
  (ref) => ref.watch(moneyRepoProvider).dashboard(),
);
final myTontinesProvider = FutureProvider.autoDispose(
  (ref) => ref.watch(tontineRepoProvider).mine(),
);
final walletProvider = FutureProvider.autoDispose(
  (ref) => ref.watch(moneyRepoProvider).wallet(),
);
final profileProvider = FutureProvider.autoDispose(
  (ref) => ref.watch(communityRepoProvider).profile(),
);
final reputationProvider = FutureProvider.autoDispose(
  (ref) => ref.watch(communityRepoProvider).reputation(),
);
final sessionsProvider = FutureProvider.autoDispose(
  (ref) => ref.watch(authRepoProvider).sessions(),
);
final disputesProvider = FutureProvider.autoDispose(
  (ref) => ref.watch(communityRepoProvider).disputes(),
);

final contributionsProvider = FutureProvider.autoDispose.family(
  (ref, String status) => ref.watch(moneyRepoProvider).contributions(status),
);
final tontineProvider = FutureProvider.autoDispose.family(
  (ref, String id) => ref.watch(tontineRepoProvider).detail(id),
);
final fundsProvider = FutureProvider.autoDispose.family(
  (ref, String id) => ref.watch(moneyRepoProvider).funds(id),
);
final cyclesProvider = FutureProvider.autoDispose.family(
  (ref, String id) => ref.watch(tontineRepoProvider).cycles(id),
);
final cycleProvider = FutureProvider.autoDispose.family(
  (ref, String id) => ref.watch(tontineRepoProvider).cycle(id),
);
final membersProvider = FutureProvider.autoDispose.family(
  (ref, String id) => ref.watch(tontineRepoProvider).members(id),
);
final orderProvider = FutureProvider.autoDispose.family(
  (ref, String id) => ref.watch(tontineRepoProvider).order(id),
);
final historyProvider = FutureProvider.autoDispose.family(
  (ref, String id) => ref.watch(tontineRepoProvider).history(id),
);
final invitationProvider = FutureProvider.autoDispose.family(
  (ref, String token) => ref.watch(tontineRepoProvider).invitation(token),
);
final receiptProvider = FutureProvider.autoDispose.family<Receipt, String>(
  (ref, id) => ref.watch(moneyRepoProvider).receipt(id),
);
final disputeProvider = FutureProvider.autoDispose.family(
  (ref, String id) => ref.watch(communityRepoProvider).dispute(id),
);

/// À appeler après toute opération qui déplace de l'argent ou des membres.
void refreshAll(WidgetRef ref, [String? tontineId]) {
  ref.invalidate(dashboardProvider);
  ref.invalidate(myTontinesProvider);
  ref.invalidate(walletProvider);
  ref.invalidate(contributionsProvider);
  if (tontineId != null) {
    ref.invalidate(tontineProvider(tontineId));
    ref.invalidate(fundsProvider(tontineId));
    ref.invalidate(cyclesProvider(tontineId));
    ref.invalidate(membersProvider(tontineId));
    ref.invalidate(orderProvider(tontineId));
    ref.invalidate(historyProvider(tontineId));
  }
}
