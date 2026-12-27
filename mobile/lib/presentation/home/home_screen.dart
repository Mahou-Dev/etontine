import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';

import '../../core/design/components.dart';
import '../../core/design/tokens.dart';
import '../../core/strings.dart';
import '../../domain/format.dart';
import '../../domain/labels.dart';
import '../../domain/models.dart';
import '../payments/payment_screens.dart';
import '../providers.dart';
import '../widgets.dart';

class HomeScreen extends ConsumerWidget {
  const HomeScreen({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final name = ref
        .watch(profileProvider)
        .value
        ?.value
        .fullName
        .split(' ')
        .first;
    final tontines =
        ref.watch(myTontinesProvider).value?.value ?? const <Tontine>[];
    final current = tontines
        .where((t) => t.status != 'closed' && t.status != 'cancelled')
        .toList();

    return CachedScreen<Dashboard>(
      value: ref.watch(dashboardProvider),
      onRetry: () async {
        ref.invalidate(profileProvider);
        ref.invalidate(myTontinesProvider);
        ref.invalidate(dashboardProvider);
        await ref.read(dashboardProvider.future);
      },
      builder: (d, offline) => [
        Padding(
          padding: const EdgeInsets.only(top: Space.s, bottom: Space.m),
          child: Row(
            children: [
              Expanded(child: Text(S.hello(name), style: Typo.title)),
              IconButton(
                tooltip: S.notifications,
                onPressed: () => context.push('/notifications'),
                icon: Badge.count(
                  count: d.unread,
                  isLabelVisible: d.unread > 0,
                  backgroundColor: Palette.gold,
                  textColor: Palette.ink,
                  child: const Icon(Icons.notifications_none_rounded),
                ),
              ),
            ],
          ),
        ),
        _NextDue(d.nextDue, offline: offline),
        if (d.overdueCount > 0) ...[
          const SizedBox(height: Space.s),
          Notice(
            S.overdue(d.overdueCount),
            tone: Tone.danger,
            icon: Icons.schedule_rounded,
            action: TextButton(
              onPressed: () => context.push('/contributions'),
              child: const Text(S.seeContributions),
            ),
          ),
        ],
        if (d.myTurn case final turn?) ...[
          const SizedBox(height: Space.s),
          Panel(
            color: Palette.goldSoft,
            outlined: false,
            onTap: () => context.push('/t/${turn.tontineId}'),
            child: Row(
              children: [
                const Icon(Icons.star_rounded, color: Palette.forest, size: 32),
                const SizedBox(width: Space.s),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(
                        S.yourTurn(formatDate(turn.dueDate)),
                        style: Typo.strong,
                      ),
                      Text(turn.tontineName, style: Typo.muted),
                      Money(turn.expectedAmount, style: Typo.section),
                      const Text(S.expectedNotGuaranteed, style: Typo.label),
                    ],
                  ),
                ),
              ],
            ),
          ),
        ],
        const SizedBox(height: Space.m),
        Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            _Quick(Icons.add_rounded, S.create, () => context.push('/new')),
            _Quick(Icons.link_rounded, S.join, () => context.push('/join')),
            _Quick(
              Icons.travel_explore_rounded,
              S.explore,
              () => context.push('/explore'),
            ),
            _Quick(
              Icons.receipt_long_rounded,
              S.contributions,
              () => context.push('/contributions'),
            ),
          ],
        ),
        const SizedBox(height: Space.m),
        Row(
          children: [
            Expanded(
              child: Figure(S.totalContributed, amount: d.totalContributed),
            ),
            const SizedBox(width: Space.m),
            Expanded(
              child: Figure(S.activeTontines, value: '${d.activeTontines}'),
            ),
          ],
        ),
        SectionTitle(
          S.myCircles,
          action: S.seeAll,
          onAction: () => context.go('/tontines'),
        ),
        if (current.isEmpty)
          EmptyState(
            icon: Icons.donut_large_rounded,
            title: S.noTontineTitle,
            message: S.noTontineBody,
            action: AppButton(
              S.createTontine,
              expand: false,
              onPressed: () async => context.push('/new'),
            ),
          ),
        for (final t in current.take(4))
          ItemRow(
            leading: Monogram(t.name),
            title: t.name,
            subtitle:
                '${formatXof(t.contributionAmount)} · ${frequencies[t.frequency] ?? t.frequency}',
            trailing: StatusBadge(tontineStatus(t.status)),
            onTap: () => context.push('/t/${t.id}'),
          ),
      ],
    );
  }
}

/// Bloc principal : la prochaine cotisation, et une seule action.
class _NextDue extends ConsumerWidget {
  const _NextDue(this.due, {required this.offline});
  final MyContribution? due;
  final bool offline;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final c = due;
    return Container(
      width: double.infinity,
      padding: const EdgeInsets.all(Space.l),
      decoration: const BoxDecoration(
        color: Palette.forest,
        borderRadius: Radii.l,
        boxShadow: Shadows.lifted,
      ),
      child: c == null
          ? Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                const Icon(
                  Icons.check_circle_rounded,
                  color: Palette.gold,
                  size: 32,
                ),
                const SizedBox(height: Space.s),
                Text(
                  S.upToDate,
                  style: Typo.title.copyWith(color: Palette.ivory),
                ),
                Text(
                  S.upToDateBody,
                  style: Typo.body.copyWith(color: Palette.mint),
                ),
              ],
            )
          : Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  '${c.overdue ? S.lateContribution : S.nextContribution} · ${relativeDue(c.dueDate)}',
                  style: Typo.label.copyWith(color: Palette.gold),
                ),
                const SizedBox(height: Space.xs),
                Money(c.total, style: Typo.hero.copyWith(color: Palette.ivory)),
                Text(
                  '${c.tontineName} · ${S.round(c.cycleNumber)}',
                  style: Typo.body.copyWith(color: Palette.mint),
                ),
                const SizedBox(height: Space.m),
                AppButton(
                  S.payNow,
                  kind: ButtonKind.secondary,
                  onPressed: offline || !c.payable
                      ? null
                      : () => openPaySheet(context, ref, c),
                ),
              ],
            ),
    );
  }
}

class _Quick extends StatelessWidget {
  const _Quick(this.icon, this.label, this.onTap);
  final IconData icon;
  final String label;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) => Expanded(
    child: Semantics(
      button: true,
      child: InkWell(
        borderRadius: Radii.m,
        onTap: onTap,
        child: Padding(
          padding: const EdgeInsets.symmetric(vertical: Space.xs),
          child: Column(
            children: [
              Container(
                width: 52,
                height: 52,
                decoration: const BoxDecoration(
                  color: Palette.mint,
                  shape: BoxShape.circle,
                ),
                child: Icon(icon, color: Palette.forest),
              ),
              const SizedBox(height: Space.xxs),
              Text(
                label,
                style: Typo.label,
                textAlign: TextAlign.center,
                maxLines: 2,
              ),
            ],
          ),
        ),
      ),
    ),
  );
}
