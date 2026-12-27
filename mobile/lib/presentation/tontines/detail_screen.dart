import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:share_plus/share_plus.dart';
import 'package:url_launcher/url_launcher.dart';

import '../../core/design/components.dart';
import '../../core/design/ronde.dart';
import '../../core/design/tokens.dart';
import '../../core/strings.dart';
import '../../domain/format.dart';
import '../../domain/labels.dart';
import '../../domain/models.dart';
import '../providers.dart';
import '../widgets.dart';
import 'list_screens.dart';

class TontineDetailScreen extends ConsumerWidget {
  const TontineDetailScreen(this.id, {super.key});
  final String id;

  @override
  Widget build(BuildContext context, WidgetRef ref) =>
      CachedScreen<TontineDetail>(
        title: S.tontine,
        value: ref.watch(tontineProvider(id)),
        onRetry: () async {
          refreshAll(ref, id);
          await ref.read(tontineProvider(id).future);
        },
        builder: (d, offline) {
          final t = d.tontine;
          return [
            Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Expanded(child: Text(t.name, style: Typo.title)),
                const SizedBox(width: Space.xs),
                StatusBadge(tontineStatus(t.status)),
              ],
            ),
            Text(S.organizedBy(t.organizerName), style: Typo.muted),
            const SizedBox(height: Space.m),
            if (d.mine?.status == 'pending') ...[
              const Notice(
                S.requestPending,
                tone: Tone.warning,
                icon: Icons.hourglass_top_rounded,
              ),
              const SizedBox(height: Space.m),
            ],
            if (d.isMember && t.started) _Round(t) else TermsPanel(t),
            const SizedBox(height: Space.m),
            if (!offline) ..._actions(context, ref, d),
            if (d.isMember && t.started) _FundsSection(t, offline: offline),
            if (d.isMember) ...[
              if (t.started) _CyclesSection(t.id),
              const SectionTitle(S.circleLife),
              ItemRow(
                leading: const Icon(Icons.group_outlined),
                title: S.members,
                subtitle: d.pendingRequests > 0
                    ? S.pendingRequests(d.pendingRequests)
                    : S.seats(t.memberCount, t.maxMembers),
                onTap: () => context.push('/t/$id/members'),
              ),
              ItemRow(
                leading: const Icon(Icons.format_list_numbered_rounded),
                title: S.beneficiaryOrder,
                subtitle: allocationMethods[t.allocationMethod],
                onTap: () => context.push('/t/$id/order'),
              ),
              ItemRow(
                leading: const Icon(Icons.history_rounded),
                title: S.membershipHistory,
                onTap: () => context.push('/t/$id/history'),
              ),
              if (t.started)
                ItemRow(
                  leading: const Icon(Icons.swap_vert_rounded),
                  title: S.movements,
                  onTap: () => context.push('/t/$id/movements'),
                ),
              ItemRow(
                leading: const Icon(Icons.gavel_rounded),
                title: S.openDispute,
                onTap: () => context.push('/t/$id/dispute'),
              ),
              if (t.started) ...[const SectionTitle(S.terms), TermsPanel(t)],
            ],
            if (!offline) ..._exits(context, ref, d),
          ];
        },
      );

  Future<void> _transition(
    WidgetRef ref,
    BuildContext context,
    String action,
    String done,
  ) async {
    await ref.read(tontineRepoProvider).transition(id, action);
    refreshAll(ref, id);
    if (context.mounted) showDone(context, done);
  }

  List<Widget> _actions(BuildContext context, WidgetRef ref, TontineDetail d) {
    final t = d.tontine;
    final buttons = <Widget>[
      if (d.mine == null ||
          d.mine!.status == 'left' ||
          d.mine!.status == 'removed' ||
          d.mine!.status == 'rejected')
        if (t.visibility == 'public' && t.status == 'pending')
          AppButton(
            S.requestToJoin,
            onPressed: () async {
              await ref.read(tontineRepoProvider).join(id);
              refreshAll(ref, id);
              if (context.mounted) showDone(context, S.requestSent);
            },
          ),
      if (d.mustAcceptRules) ...[
        const Notice(S.rulesToAccept, tone: Tone.warning),
        AppButton(
          S.acceptRules,
          onPressed: () async {
            final ok = await confirm(
              context,
              title: S.acceptRules,
              message: S.acceptRulesBody,
              action: S.accept,
            );
            if (!ok) return;
            await ref.read(tontineRepoProvider).acceptRules(id, t.rulesVersion);
            refreshAll(ref, id);
          },
        ),
      ],
      if (d.isOrganizer) ...[
        if (t.status == 'draft')
          AppButton(
            S.publish,
            onPressed: () => _transition(ref, context, 'publish', S.published),
          ),
        if (t.status == 'pending') ...[
          AppButton(
            S.invite,
            icon: Icons.share_rounded,
            onPressed: () => _invite(context, ref, t),
          ),
          AppButton(
            S.start,
            icon: Icons.play_arrow_rounded,
            kind: ButtonKind.secondary,
            onPressed: () async {
              final ok = await confirm(
                context,
                title: S.start,
                message: S.startBody(t.memberCount),
                action: S.start,
              );
              if (ok && context.mounted)
                await _transition(ref, context, 'start', S.started);
            },
          ),
        ],
        if (t.editable)
          AppButton(
            S.edit,
            kind: ButtonKind.secondary,
            onPressed: () async => context.push('/t/$id/edit'),
          ),
        if (t.status == 'active' || t.status == 'suspended')
          AppButton(
            S.editDescription,
            kind: ButtonKind.quiet,
            onPressed: () async => context.push('/t/$id/edit'),
          ),
        if (t.status == 'active')
          AppButton(
            S.suspend,
            kind: ButtonKind.quiet,
            onPressed: () async {
              final ok = await confirm(
                context,
                title: S.suspend,
                message: S.suspendBody,
                action: S.suspend,
              );
              if (ok && context.mounted)
                await _transition(ref, context, 'suspend', S.suspended);
            },
          ),
        if (t.status == 'suspended')
          AppButton(
            S.resume,
            onPressed: () => _transition(ref, context, 'resume', S.resumed),
          ),
      ],
    ];
    return [
      for (final b in buttons)
        Padding(
          padding: const EdgeInsets.only(bottom: Space.xs),
          child: b,
        ),
    ];
  }

  List<Widget> _exits(BuildContext context, WidgetRef ref, TontineDetail d) {
    final t = d.tontine;
    final canLeave =
        !d.isOrganizer &&
        t.editable &&
        (d.isMember || d.mine?.status == 'pending');
    final canCancel =
        d.isOrganizer && t.status != 'closed' && t.status != 'cancelled';
    return [
      const SizedBox(height: Space.l),
      if (canLeave)
        AppButton(
          S.leave,
          kind: ButtonKind.danger,
          onPressed: () async {
            final ok = await confirm(
              context,
              title: S.leave,
              message: S.leaveBody,
              action: S.leave,
              destructive: true,
            );
            if (!ok) return;
            final router = GoRouter.of(context);
            await ref.read(tontineRepoProvider).leave(id);
            refreshAll(ref);
            router.go('/tontines');
          },
        ),
      if (canCancel)
        AppButton(
          S.cancelTontine,
          kind: ButtonKind.danger,
          onPressed: () async {
            final ok = await confirm(
              context,
              title: S.cancelTontine,
              message: S.cancelTontineBody,
              action: S.cancelTontine,
              destructive: true,
            );
            if (ok && context.mounted)
              await _transition(ref, context, 'cancel', S.cancelled);
          },
        ),
      if (!d.isOrganizer)
        AppButton(
          S.report,
          kind: ButtonKind.quiet,
          icon: Icons.flag_outlined,
          onPressed: () async {
            final reason = await askText(
              context,
              title: S.report,
              label: S.reason,
              action: S.send,
              minLength: 10,
            );
            if (reason == null) return;
            await ref.read(tontineRepoProvider).report(id, reason);
            if (context.mounted) showDone(context, S.reportSent);
          },
        ),
    ];
  }

  Future<void> _invite(BuildContext context, WidgetRef ref, Tontine t) async {
    final repo = ref.read(tontineRepoProvider);
    final invitation = await repo.createInvitation(id);
    if (!context.mounted) return;
    await showSheet<void>(
      context,
      (ctx) => Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          const Text(S.invitationReady, style: Typo.section),
          Text(
            S.expiresOn(formatDateTime(invitation.expiresAt)),
            style: Typo.muted,
          ),
          const SizedBox(height: Space.s),
          SelectableText(invitation.url, style: Typo.body),
          const SizedBox(height: Space.m),
          AppButton(
            S.share,
            icon: Icons.share_rounded,
            onPressed: () async {
              await SharePlus.instance.share(
                ShareParams(text: S.invitationText(t.name, invitation.url)),
              );
            },
          ),
          const SizedBox(height: Space.xs),
          AppButton(
            S.copy,
            kind: ButtonKind.secondary,
            onPressed: () async {
              await Clipboard.setData(ClipboardData(text: invitation.url));
              // La feuille est fermée pour que la confirmation soit visible.
              if (ctx.mounted) Navigator.pop(ctx);
              if (context.mounted) showDone(context, S.copied);
            },
          ),
          const SizedBox(height: Space.xs),
          AppButton(
            S.revokeLink,
            kind: ButtonKind.danger,
            onPressed: () async {
              await repo.revokeInvitation(id, invitation.id);
              if (ctx.mounted) Navigator.pop(ctx);
              if (context.mounted) showDone(context, S.linkRevoked);
            },
          ),
        ],
      ),
    );
  }
}

/// La ronde du cycle en cours.
class _Round extends ConsumerWidget {
  const _Round(this.tontine);
  final Tontine tontine;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final cycles = ref.watch(cyclesProvider(tontine.id)).value;
    if (cycles == null || cycles.isEmpty) return TermsPanel(tontine);
    final current = cycles.firstWhere(
      (c) => c.status != 'paid',
      orElse: () => cycles.last,
    );
    final detail = ref.watch(cycleProvider(current.id)).value;
    return Panel(
      padding: const EdgeInsets.all(Space.l),
      onTap: () => context.push('/cycles/${current.id}'),
      child: Column(
        children: [
          Text(
            '${S.round(current.number)} ${S.ofTotal(cycles.length)}',
            style: Typo.label,
          ),
          const SizedBox(height: Space.s),
          Ronde(
            size: 240,
            semanticsLabel: S.rondeLabel(
              current.paidCount,
              current.memberCount,
              current.beneficiaryName,
            ),
            seats: detail == null
                ? List.generate(
                    current.memberCount,
                    (_) => const Seat(SeatState.waiting),
                  )
                : cycleSeats(detail),
            center: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                const Text(S.collected, style: Typo.label),
                Text(formatXof(current.collected), style: Typo.section),
                Text(S.outOf(formatXof(current.expected)), style: Typo.muted),
              ],
            ),
          ),
          const SizedBox(height: Space.s),
          Text(
            S.beneficiaryIs(current.beneficiaryName),
            style: Typo.strong,
            textAlign: TextAlign.center,
          ),
          Text(S.dueOn(formatDate(current.dueDate)), style: Typo.muted),
          const SizedBox(height: Space.xs),
          StatusBadge(cycleStatus(current.status)),
        ],
      ),
    );
  }
}

List<Seat> cycleSeats(CycleDetail d) => [
  for (final c in d.contributions)
    Seat(
      c.status == 'paid'
          ? SeatState.paid
          : (c.overdue ? SeatState.late : SeatState.waiting),
      beneficiary: c.membershipId == d.cycle.beneficiaryMembershipId,
    ),
];

/// Vue comptable des fonds du groupe et libération au bénéficiaire.
class _FundsSection extends ConsumerWidget {
  const _FundsSection(this.tontine, {required this.offline});
  final Tontine tontine;
  final bool offline;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final value = ref.watch(fundsProvider(tontine.id));
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        const SectionTitle(S.groupFunds),
        value.when(
          loading: () => const Skeleton(lines: 1),
          error: (e, _) => ErrorState(
            e,
            onRetry: () => ref.invalidate(fundsProvider(tontine.id)),
          ),
          data: (cached) {
            final f = cached.value;
            final r = f.releasable;
            return Panel(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  Row(
                    children: [
                      Expanded(child: Figure(S.collected, amount: f.collected)),
                      Expanded(child: Figure(S.blocked, amount: f.blocked)),
                    ],
                  ),
                  const SizedBox(height: Space.m),
                  Row(
                    children: [
                      Expanded(child: Figure(S.available, amount: f.available)),
                      Expanded(child: Figure(S.released, amount: f.released)),
                    ],
                  ),
                  if (f.pendingPayout > 0) ...[
                    const SizedBox(height: Space.s),
                    Notice(
                      S.payoutPending(formatXof(f.pendingPayout)),
                      tone: Tone.warning,
                    ),
                  ],
                  if (f.blockedReason != null) ...[
                    const SizedBox(height: Space.s),
                    Notice(
                      f.blockedReason!,
                      tone: Tone.warning,
                      icon: Icons.lock_clock_rounded,
                    ),
                  ],
                  if (f.canRelease &&
                      r != null &&
                      !offline &&
                      !cached.offline) ...[
                    const SizedBox(height: Space.m),
                    AppButton(
                      S.releaseTo(r.beneficiaryName),
                      onPressed: () async {
                        final ok = await confirm(
                          context,
                          title: S.releaseFunds,
                          message: S.releaseBody(
                            formatXof(r.amount),
                            r.beneficiaryName,
                            r.partial,
                          ),
                          action: S.releaseFunds,
                        );
                        if (!ok) return;
                        await ref.read(moneyRepoProvider).release(r.cycleId);
                        refreshAll(ref, tontine.id);
                        if (context.mounted)
                          showDone(context, S.releaseStarted);
                      },
                    ),
                  ],
                  if (f.payoutSimulationUrl != null) ...[
                    const SizedBox(height: Space.xs),
                    AppButton(
                      S.openPayoutSimulation,
                      kind: ButtonKind.secondary,
                      icon: Icons.science_outlined,
                      onPressed: () async {
                        await launchUrl(
                          Uri.parse(f.payoutSimulationUrl!),
                          mode: LaunchMode.externalApplication,
                        );
                        ref.invalidate(fundsProvider(tontine.id));
                      },
                    ),
                  ],
                  const SizedBox(height: Space.s),
                  Text(f.notice, style: Typo.muted),
                ],
              ),
            );
          },
        ),
      ],
    );
  }
}

class _CyclesSection extends ConsumerWidget {
  const _CyclesSection(this.tontineId);
  final String tontineId;

  @override
  Widget build(BuildContext context, WidgetRef ref) => Column(
    crossAxisAlignment: CrossAxisAlignment.stretch,
    children: [
      const SectionTitle(S.schedule),
      ref
          .watch(cyclesProvider(tontineId))
          .when(
            loading: () => const Skeleton(lines: 2),
            error: (e, _) => ErrorState(
              e,
              onRetry: () => ref.invalidate(cyclesProvider(tontineId)),
            ),
            data: (cycles) => Column(
              children: [
                for (final c in cycles)
                  ItemRow(
                    leading: Monogram(
                      '${c.number}',
                      highlight: c.status != 'paid' && c.status != 'collecting',
                    ),
                    title: c.beneficiaryName,
                    subtitle:
                        '${formatDate(c.dueDate)} · ${S.paidCount(c.paidCount, c.memberCount)}',
                    trailing: StatusBadge(cycleStatus(c.status)),
                    onTap: () => context.push('/cycles/${c.id}'),
                  ),
              ],
            ),
          ),
    ],
  );
}
