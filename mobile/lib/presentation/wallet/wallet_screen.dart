import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';

import '../../core/design/components.dart';
import '../../core/design/tokens.dart';
import '../../core/strings.dart';
import '../../domain/labels.dart';
import '../../domain/models.dart';
import '../providers.dart';
import '../widgets.dart';

/// Relevé personnel. Ce n'est pas un compte : aucun argent n'y est déposé.
class WalletScreen extends ConsumerWidget {
  const WalletScreen({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) => CachedScreen<Wallet>(
    title: S.wallet,
    value: ref.watch(walletProvider),
    onRetry: () async {
      ref.invalidate(walletProvider);
      await ref.read(walletProvider.future);
    },
    builder: (w, offline) => [
      Container(
        width: double.infinity,
        padding: const EdgeInsets.all(Space.l),
        decoration: const BoxDecoration(
          color: Palette.forest,
          borderRadius: Radii.l,
        ),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Figure(
              S.youContributed,
              amount: w.contributed,
              color: Palette.ivory,
            ),
            const SizedBox(height: Space.m),
            Figure(S.youReceived, amount: w.received, color: Palette.gold),
          ],
        ),
      ),
      const SizedBox(height: Space.s),
      Notice(w.notice),
      const SizedBox(height: Space.s),
      AppButton(
        S.paymentHistory,
        kind: ButtonKind.secondary,
        icon: Icons.receipt_long_rounded,
        onPressed: () async => context.push('/contributions'),
      ),
      const SectionTitle(S.byGroup),
      if (w.groups.isEmpty)
        const EmptyState(
          icon: Icons.account_balance_wallet_rounded,
          title: S.noGroupTitle,
          message: S.noGroupBody,
        ),
      for (final g in w.groups) ...[
        InkWell(
          onTap: () => context.push('/t/${g.tontineId}'),
          child: Padding(
            padding: const EdgeInsets.symmetric(vertical: Space.s),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Row(
                  children: [
                    Expanded(child: Text(g.name, style: Typo.strong)),
                    StatusBadge(tontineStatus(g.status)),
                  ],
                ),
                const SizedBox(height: Space.xs),
                Row(
                  children: [
                    Expanded(child: Figure(S.heldByGroup, amount: g.held)),
                    Expanded(child: Figure(S.paidByYou, amount: g.contributed)),
                    Expanded(
                      child: Figure(S.receivedByYou, amount: g.received),
                    ),
                  ],
                ),
              ],
            ),
          ),
        ),
        const Divider(),
      ],
    ],
  );
}
