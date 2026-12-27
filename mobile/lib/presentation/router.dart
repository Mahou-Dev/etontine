import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';

import '../core/design/tokens.dart';
import 'auth/auth_screens.dart';
import 'disputes/dispute_screens.dart';
import 'home/home_screen.dart';
import 'notifications/notification_screen.dart';
import 'payments/payment_screens.dart';
import 'profile/profile_screens.dart';
import 'providers.dart';
import 'shell.dart';
import 'tontines/detail_screen.dart';
import 'tontines/form_screen.dart';
import 'tontines/list_screens.dart';
import 'tontines/member_screens.dart';
import 'wallet/wallet_screen.dart';

const _public = {'/welcome', '/login', '/register', '/recover'};

final routerProvider = Provider((ref) {
  final refresh = ValueNotifier(0);
  ref.listen(sessionProvider, (_, _) => refresh.value++);
  ref.onDispose(refresh.dispose);
  // Lien d'invitation reçu avant connexion : rejoué une fois connecté.
  String? pending;

  GoRoute page(String path, Widget Function(Map<String, String> p) build) =>
      GoRoute(path: path, builder: (_, state) => build(state.pathParameters));

  StatefulShellBranch tab(String path, Widget screen) =>
      StatefulShellBranch(routes: [page(path, (_) => screen)]);

  final router = GoRouter(
    initialLocation: '/splash',
    refreshListenable: refresh,
    redirect: (context, state) {
      final location = state.matchedLocation;
      if (location.startsWith('/i/')) pending = location;
      switch (ref.read(sessionProvider)) {
        case AuthStatus.loading:
          return location == '/splash' ? null : '/splash';
        case AuthStatus.signedOut:
          return _public.contains(location) ? null : '/welcome';
        case AuthStatus.signedIn:
          if (_public.contains(location) || location == '/splash') {
            final next = pending;
            pending = null;
            return next ?? '/home';
          }
          if (location == pending) pending = null;
          return null;
      }
    },
    routes: [
      page(
        '/splash',
        (_) =>
            const Scaffold(backgroundColor: Palette.forest, body: SizedBox()),
      ),
      page('/welcome', (_) => const WelcomeScreen()),
      page('/login', (_) => const LoginScreen()),
      page('/register', (_) => const RegisterScreen()),
      page('/recover', (_) => const RecoverScreen()),
      StatefulShellRoute.indexedStack(
        builder: (_, _, shell) => AppShell(shell),
        branches: [
          tab('/home', const HomeScreen()),
          tab('/tontines', const MyTontinesScreen()),
          tab('/wallet', const WalletScreen()),
          tab('/profile', const ProfileScreen()),
        ],
      ),
      page('/explore', (_) => const ExploreScreen()),
      page('/join', (_) => const JoinScreen()),
      page('/i/:token', (p) => InvitationScreen(p['token']!)),
      page('/new', (_) => const TontineFormScreen()),
      page('/t/:id', (p) => TontineDetailScreen(p['id']!)),
      page('/t/:id/edit', (p) => TontineFormScreen(tontineId: p['id'])),
      page('/t/:id/members', (p) => MembersScreen(p['id']!)),
      page('/t/:id/order', (p) => OrderScreen(p['id']!)),
      page('/t/:id/history', (p) => HistoryScreen(p['id']!)),
      page('/t/:id/movements', (p) => MovementsScreen(p['id']!)),
      page('/t/:id/dispute', (p) => NewDisputeScreen(p['id']!)),
      page('/cycles/:id', (p) => CycleScreen(p['id']!)),
      page('/contributions', (_) => const ContributionsScreen()),
      page('/receipts/:id', (p) => ReceiptScreen(p['id']!)),
      page('/disputes', (_) => const DisputesScreen()),
      page('/disputes/:id', (p) => DisputeScreen(p['id']!)),
      page('/notifications', (_) => const NotificationsScreen()),
      page('/me/edit', (_) => const EditProfileScreen()),
      page('/me/reputation', (_) => const ReputationScreen()),
      page('/me/devices', (_) => const DevicesScreen()),
      page('/me/pin', (_) => const ChangePinScreen()),
    ],
  );
  ref.onDispose(router.dispose);
  return router;
});
