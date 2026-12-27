import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:share_plus/share_plus.dart';

import '../../core/design/components.dart';
import '../../core/design/ronde.dart';
import '../../core/design/tokens.dart';
import '../../core/strings.dart';
import '../../domain/draw.dart';
import '../../domain/failure.dart';
import '../../domain/format.dart';
import '../../domain/labels.dart';
import '../../domain/models.dart';
import '../providers.dart';
import '../widgets.dart';
import 'detail_screen.dart';

class MembersScreen extends ConsumerWidget {
  const MembersScreen(this.tontineId, {super.key});
  final String tontineId;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final detail = ref.watch(tontineProvider(tontineId)).value?.value;
    final organizer = detail?.isOrganizer ?? false;
    final editable = detail?.tontine.editable ?? false;

    Future<void> act(Member m, String action) async {
      await ref.read(tontineRepoProvider).memberAction(tontineId, m.id, action);
      refreshAll(ref, tontineId);
    }

    return Scaffold(
      appBar: AppBar(title: const Text(S.members)),
      body: AsyncView<List<Member>>(
        ref.watch(membersProvider(tontineId)),
        onRetry: () => ref.invalidate(membersProvider(tontineId)),
        builder: (members) {
          final pending = members.where((m) => m.status == 'pending').toList();
          final others = members.where((m) => m.status != 'pending').toList();
          return PageBody(
            onRefresh: () async {
              ref.invalidate(membersProvider(tontineId));
              await ref.read(membersProvider(tontineId).future);
            },
            children: [
              if (organizer && pending.isNotEmpty) ...[
                const SectionTitle(S.requests),
                for (final m in pending)
                  Padding(
                    padding: const EdgeInsets.only(bottom: Space.s),
                    child: Panel(
                      child: Column(
                        children: [
                          ItemRow(
                            leading: Monogram(m.fullName),
                            title: m.fullName,
                            subtitle: m.phone,
                            onTap: () => _reputation(context, ref, m),
                          ),
                          Row(
                            children: [
                              Expanded(
                                child: AppButton(
                                  S.decline,
                                  kind: ButtonKind.danger,
                                  onPressed: () => act(m, 'reject'),
                                ),
                              ),
                              const SizedBox(width: Space.xs),
                              Expanded(
                                child: AppButton(
                                  S.approve,
                                  onPressed: () => act(m, 'approve'),
                                ),
                              ),
                            ],
                          ),
                        ],
                      ),
                    ),
                  ),
              ],
              const SectionTitle(S.circle),
              for (final m in others)
                ItemRow(
                  leading: Monogram(
                    m.fullName,
                    highlight: m.role == 'organizer',
                  ),
                  title: m.fullName,
                  subtitle: [
                    m.phone,
                    if (m.role == 'organizer') S.organizer,
                    if (m.payoutPosition != null)
                      S.turnNumber(m.payoutPosition!),
                    if (editable && m.status == 'active' && !m.rulesAccepted)
                      S.rulesNotAccepted,
                  ].join(' · '),
                  trailing: m.status == 'active'
                      ? (organizer && editable && m.role != 'organizer'
                            ? IconButton(
                                tooltip: S.removeMember(m.fullName),
                                icon: const Icon(Icons.person_remove_outlined),
                                onPressed: () async {
                                  final ok = await confirm(
                                    context,
                                    title: S.removeMember(m.fullName),
                                    message: S.removeBody,
                                    action: S.remove,
                                    destructive: true,
                                  );
                                  if (ok && context.mounted)
                                    await guarded(
                                      context,
                                      () => act(m, 'remove'),
                                    );
                                },
                              )
                            : null)
                      : StatusBadge(memberStatus(m.status)),
                  onTap: () => _reputation(context, ref, m),
                ),
            ],
          );
        },
      ),
    );
  }

  Future<void> _reputation(BuildContext context, WidgetRef ref, Member m) =>
      guarded(context, () async {
        final r = await ref
            .read(tontineRepoProvider)
            .memberReputation(tontineId, m.id);
        if (!context.mounted) return;
        await showSheet<void>(
          context,
          (_) => Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(m.fullName, style: Typo.section),
              const SizedBox(height: Space.s),
              ReputationView(r),
            ],
          ),
        );
      });
}

class ReputationView extends StatelessWidget {
  const ReputationView(this.reputation, {super.key});
  final Reputation reputation;

  @override
  Widget build(BuildContext context) {
    final r = reputation;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(r.score == null ? r.level : '${r.score} / 100', style: Typo.hero),
        if (r.score != null) Text(r.level, style: Typo.strong),
        const SizedBox(height: Space.s),
        for (final f in r.factors)
          KeyValue(
            '${f.label} (${f.count})',
            '${f.points > 0 ? '+' : ''}${f.points}',
          ),
        const SizedBox(height: Space.s),
        Text(r.explanation, style: Typo.muted),
      ],
    );
  }
}

/// Ordre des bénéficiaires : publication manuelle et vérification du tirage.
class OrderScreen extends ConsumerStatefulWidget {
  const OrderScreen(this.tontineId, {super.key});
  final String tontineId;

  @override
  ConsumerState<OrderScreen> createState() => _OrderScreenState();
}

class _OrderScreenState extends ConsumerState<OrderScreen> {
  List<Member>? _draft;

  @override
  Widget build(BuildContext context) {
    final id = widget.tontineId;
    final detail = ref.watch(tontineProvider(id)).value?.value;
    final manual =
        detail != null &&
        detail.isOrganizer &&
        detail.tontine.status == 'pending' &&
        detail.tontine.allocationMethod == 'manual';
    return Scaffold(
      appBar: AppBar(title: const Text(S.beneficiaryOrder)),
      body: manual ? _editor(id) : _published(id, detail?.tontine),
    );
  }

  Widget _editor(String id) => AsyncView<List<Member>>(
    ref.watch(membersProvider(id)),
    onRetry: () => ref.invalidate(membersProvider(id)),
    builder: (members) {
      final active = members.where((m) => m.status == 'active').toList()
        ..sort(
          (a, b) =>
              (a.payoutPosition ?? 999).compareTo(b.payoutPosition ?? 999),
        );
      final known = _draft?.map((m) => m.id).toSet();
      // La liste a changé depuis le début de l'édition : on repart d'elle.
      if (_draft == null ||
          known!.length != active.length ||
          !active.every((m) => known.contains(m.id))) {
        _draft = active;
      }
      final draft = _draft!;
      void move(int from, int to) =>
          setState(() => draft.insert(to, draft.removeAt(from)));
      return PageBody(
        children: [
          const Notice(S.manualOrderBody),
          const SizedBox(height: Space.s),
          for (final (i, m) in draft.indexed)
            ItemRow(
              leading: Monogram('${i + 1}'),
              title: m.fullName,
              trailing: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  IconButton(
                    tooltip: S.moveUp(m.fullName),
                    onPressed: i == 0 ? null : () => move(i, i - 1),
                    icon: const Icon(Icons.arrow_upward_rounded),
                  ),
                  IconButton(
                    tooltip: S.moveDown(m.fullName),
                    onPressed: i == draft.length - 1
                        ? null
                        : () => move(i, i + 1),
                    icon: const Icon(Icons.arrow_downward_rounded),
                  ),
                ],
              ),
            ),
          const SizedBox(height: Space.m),
          AppButton(
            S.publishOrder,
            onPressed: () async {
              await ref.read(tontineRepoProvider).publishOrder(id, [
                for (final m in draft) m.id,
              ]);
              _draft = null;
              refreshAll(ref, id);
              if (mounted) showDone(context, S.orderPublished);
            },
          ),
        ],
      );
    },
  );

  Widget _published(String id, Tontine? tontine) => AsyncView<AllocationOrder>(
    ref.watch(orderProvider(id)),
    onRetry: () => ref.invalidate(orderProvider(id)),
    builder: (order) {
      final commitment = tontine?.drawCommitment ?? order.commitment;
      final check = checkDraw(order, publishedCommitment: commitment);
      final positioned = order.entries.where((e) => e.position > 0).toList()
        ..sort((a, b) => a.position.compareTo(b.position));
      return PageBody(
        children: [
          Text(
            allocationMethods[order.method] ?? order.method,
            style: Typo.title,
          ),
          const SizedBox(height: Space.s),
          if (order.method == 'draw') ...[
            switch (check) {
              DrawCheck.notRevealed => const Notice(S.drawNotRevealed),
              DrawCheck.valid => const Notice(
                S.drawValid,
                tone: Tone.success,
                icon: Icons.verified_rounded,
              ),
              _ => const Notice(
                S.drawInvalid,
                tone: Tone.danger,
                icon: Icons.gpp_bad_outlined,
              ),
            },
            if (commitment != null) ...[
              const SizedBox(height: Space.s),
              const Text(S.commitment, style: Typo.label),
              SelectableText(commitment, style: Typo.muted),
            ],
            if (order.seed != null) ...[
              const SizedBox(height: Space.xs),
              const Text(S.seed, style: Typo.label),
              SelectableText(order.seed!, style: Typo.muted),
            ],
          ],
          const SizedBox(height: Space.s),
          if (positioned.isEmpty)
            const EmptyState(
              icon: Icons.format_list_numbered_rounded,
              title: S.noOrderTitle,
              message: S.noOrderBody,
            ),
          for (final e in positioned)
            ItemRow(leading: Monogram('${e.position}'), title: e.fullName),
        ],
      );
    },
  );
}

class HistoryScreen extends ConsumerWidget {
  const HistoryScreen(this.tontineId, {super.key});
  final String tontineId;

  @override
  Widget build(BuildContext context, WidgetRef ref) => Scaffold(
    appBar: AppBar(title: const Text(S.membershipHistory)),
    body: AsyncView<List<MembershipEvent>>(
      ref.watch(historyProvider(tontineId)),
      onRetry: () => ref.invalidate(historyProvider(tontineId)),
      builder: (events) => PageBody(
        children: [
          if (events.isEmpty)
            const EmptyState(
              icon: Icons.history_rounded,
              title: S.noEventTitle,
              message: S.noEventBody,
            ),
          for (final e in events)
            ItemRow(
              leading: Monogram(e.fullName),
              title: '${e.fullName} ${membershipEvents[e.event] ?? e.event}',
              subtitle: [
                formatDateTime(e.createdAt),
                if (e.actorName != e.fullName) S.by(e.actorName),
              ].join(' · '),
            ),
        ],
      ),
    ),
  );
}

/// Écritures comptables du groupe, avec export.
class MovementsScreen extends ConsumerStatefulWidget {
  const MovementsScreen(this.tontineId, {super.key});
  final String tontineId;

  @override
  ConsumerState<MovementsScreen> createState() => _MovementsScreenState();
}

class _MovementsScreenState extends ConsumerState<MovementsScreen> {
  final _items = <Movement>[];
  int _page = 0;
  bool _more = true;
  bool _loading = false;
  Failure? _error;

  @override
  void initState() {
    super.initState();
    Future.microtask(_load);
  }

  Future<void> _load() async {
    if (_loading || !mounted) return;
    setState(() {
      _loading = true;
      _error = null;
    });
    try {
      final page = await ref
          .read(moneyRepoProvider)
          .movements(widget.tontineId, _page + 1);
      if (!mounted) return;
      setState(() {
        _page++;
        _items.addAll(page.items);
        _more = page.hasMore;
      });
    } on Failure catch (f) {
      if (mounted) setState(() => _error = f);
    } finally {
      if (mounted) setState(() => _loading = false);
    }
  }

  @override
  Widget build(BuildContext context) => Scaffold(
    appBar: AppBar(title: const Text(S.movements)),
    body: PageBody(
      children: [
        AppButton(
          S.exportCsv,
          kind: ButtonKind.secondary,
          icon: Icons.download_rounded,
          onPressed: () async {
            final bytes = await ref
                .read(moneyRepoProvider)
                .exportCsv(widget.tontineId);
            await SharePlus.instance.share(
              ShareParams(
                files: [XFile.fromData(bytes, mimeType: 'text/csv')],
                fileNameOverrides: const ['mouvements.csv'],
              ),
            );
          },
        ),
        const SizedBox(height: Space.s),
        for (final m in _items) ...[
          Padding(
            padding: const EdgeInsets.symmetric(vertical: Space.s),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Row(
                  children: [
                    Expanded(
                      child: Text(
                        movementTypes[m.type] ?? m.type,
                        style: Typo.strong,
                      ),
                    ),
                    Money(m.amount),
                  ],
                ),
                Text(m.description, style: Typo.muted),
                Text(
                  '${formatDateTime(m.createdAt)} · ${m.reference}',
                  style: Typo.label,
                ),
              ],
            ),
          ),
          const Divider(),
        ],
        if (_loading) const Skeleton(lines: 3),
        if (_error != null) ErrorState(_error!, onRetry: _load),
        if (!_loading && _error == null && _items.isEmpty)
          const EmptyState(
            icon: Icons.swap_vert_rounded,
            title: S.noMovementTitle,
            message: S.noMovementBody,
          ),
        if (!_loading && _error == null && _more && _items.isNotEmpty)
          AppButton(S.loadMore, kind: ButtonKind.quiet, onPressed: _load),
      ],
    ),
  );
}

/// Un tour : qui a cotisé, qui reçoit.
class CycleScreen extends ConsumerWidget {
  const CycleScreen(this.cycleId, {super.key});
  final String cycleId;

  @override
  Widget build(BuildContext context, WidgetRef ref) => Scaffold(
    appBar: AppBar(title: const Text(S.roundLabel)),
    body: AsyncView<CycleDetail>(
      ref.watch(cycleProvider(cycleId)),
      onRetry: () => ref.invalidate(cycleProvider(cycleId)),
      builder: (d) {
        final c = d.cycle;
        return PageBody(
          onRefresh: () async {
            ref.invalidate(cycleProvider(cycleId));
            await ref.read(cycleProvider(cycleId).future);
          },
          children: [
            Center(
              child: Ronde(
                semanticsLabel: S.rondeLabel(
                  c.paidCount,
                  c.memberCount,
                  c.beneficiaryName,
                ),
                seats: cycleSeats(d),
                center: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Text(
                      S.paidCount(c.paidCount, c.memberCount),
                      style: Typo.label,
                    ),
                    Text(formatXof(c.collected), style: Typo.section),
                    Text(S.outOf(formatXof(c.expected)), style: Typo.muted),
                  ],
                ),
              ),
            ),
            const SizedBox(height: Space.m),
            Text(
              S.beneficiaryIs(c.beneficiaryName),
              style: Typo.section,
              textAlign: TextAlign.center,
            ),
            Text(
              S.dueOn(formatDate(c.dueDate)),
              style: Typo.muted,
              textAlign: TextAlign.center,
            ),
            const SizedBox(height: Space.m),
            AppButton(
              S.contributions,
              kind: ButtonKind.secondary,
              onPressed: () async => context.push('/contributions'),
            ),
            const SectionTitle(S.followUp),
            for (final m in d.contributions)
              ItemRow(
                leading: Monogram(
                  m.fullName,
                  highlight: m.membershipId == c.beneficiaryMembershipId,
                ),
                title: m.fullName,
                subtitle: [
                  formatXof(m.amountDue + m.penaltyDue),
                  if (m.paidAt != null) S.paidOn(formatDateTime(m.paidAt!)),
                  if (m.paidLate) S.paidLate,
                ].join(' · '),
                trailing: StatusBadge(
                  m.status == 'paid'
                      ? (label: S.paidStatus, tone: Tone.success)
                      : (m.overdue
                            ? (label: S.lateStatus, tone: Tone.danger)
                            : (label: S.dueStatus, tone: Tone.warning)),
                ),
              ),
          ],
        );
      },
    ),
  );
}
