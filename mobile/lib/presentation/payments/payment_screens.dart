import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:share_plus/share_plus.dart';
import 'package:url_launcher/url_launcher.dart';

import '../../core/design/components.dart';
import '../../core/design/tokens.dart';
import '../../core/strings.dart';
import '../../data/session_store.dart';
import '../../domain/failure.dart';
import '../../domain/format.dart';
import '../../domain/labels.dart';
import '../../domain/models.dart';
import '../providers.dart';
import '../widgets.dart';

Future<void> openPaySheet(
  BuildContext context,
  WidgetRef ref,
  MyContribution c,
) async {
  await showSheet<void>(context, (_) => PaySheet(c));
  if (context.mounted) refreshAll(ref, c.tontineId);
}

/// Paiement d'une cotisation. L'écran n'annonce un succès que lorsque le
/// serveur renvoie `succeeded`, jamais au retour de la page de paiement.
class PaySheet extends ConsumerStatefulWidget {
  const PaySheet(this.contribution, {super.key});
  final MyContribution contribution;

  @override
  ConsumerState<PaySheet> createState() => _PaySheetState();
}

class _PaySheetState extends ConsumerState<PaySheet>
    with WidgetsBindingObserver {
  /// Conservée tant que l'issue est inconnue : rejouer ne débite pas deux fois.
  String _key = randomHex(16);
  Payment? _payment;
  Timer? _timer;
  int _polls = 0;
  bool _checking = false;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
  }

  @override
  void dispose() {
    _timer?.cancel();
    WidgetsBinding.instance.removeObserver(this);
    super.dispose();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state == AppLifecycleState.resumed) _check();
  }

  void _watch(Payment p) {
    setState(() => _payment = p);
    _timer?.cancel();
    _polls = 0;
    if (p.pending) {
      // Deux minutes au plus, pour ménager le réseau et la batterie.
      _timer = Timer.periodic(const Duration(seconds: 4), (t) {
        if (++_polls >= 30) t.cancel();
        _check();
      });
    }
  }

  Future<void> _check() async {
    final id = _payment?.id;
    if (id == null || _checking || !(_payment?.pending ?? false)) return;
    _checking = true;
    try {
      final p = await ref.read(moneyRepoProvider).payment(id);
      if (!mounted) return;
      setState(() => _payment = p);
      if (!p.pending) {
        _timer?.cancel();
        refreshAll(ref, p.tontineId);
      }
    } on Failure {
      // L'état reste « en attente » ; la prochaine vérification réessaiera.
    } finally {
      _checking = false;
    }
  }

  Future<void> _start() async {
    final p = await ref
        .read(moneyRepoProvider)
        .pay(widget.contribution.id, _key);
    if (!mounted) return;
    _watch(p);
    if (p.pending) await _open(p);
  }

  Future<void> _open(Payment p) async {
    final url = p.checkoutUrl;
    if (url == null) return;
    var opened = false;
    try {
      opened = await launchUrl(
        Uri.parse(url),
        mode: LaunchMode.externalApplication,
      );
    } on PlatformException {
      opened = false;
    }
    if (!opened && mounted) showError(context, S.cannotOpenPayment);
  }

  @override
  Widget build(BuildContext context) {
    final c = widget.contribution;
    final p = _payment;
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Text(S.contributionOf(c.tontineName), style: Typo.section),
        Text(S.round(c.cycleNumber), style: Typo.muted),
        const SizedBox(height: Space.m),
        if (p == null) ...[
          KeyValue(S.contribution, formatXof(c.amountDue)),
          if (c.penaltyDue > 0) KeyValue(S.penalty, formatXof(c.penaltyDue)),
          const Divider(),
          KeyValue(S.total, formatXof(c.total)),
          const SizedBox(height: Space.s),
          const Notice(
            S.sandboxNotice,
            tone: Tone.warning,
            icon: Icons.science_outlined,
          ),
          const SizedBox(height: Space.m),
          AppButton(
            S.continueToPayment,
            icon: Icons.lock_rounded,
            onPressed: _start,
          ),
        ] else ...[
          Center(child: StatusBadge(paymentStatus(p.status))),
          const SizedBox(height: Space.s),
          Center(child: Money(p.amount, style: Typo.hero)),
          const SizedBox(height: Space.m),
          ...switch (p.status) {
            'succeeded' => [
              const Notice(
                S.paymentConfirmed,
                tone: Tone.success,
                icon: Icons.verified_rounded,
              ),
              const SizedBox(height: Space.m),
              AppButton(
                S.seeReceipt,
                onPressed: () async {
                  final router = GoRouter.of(context);
                  Navigator.pop(context);
                  router.push('/receipts/${p.id}');
                },
              ),
            ],
            'pending' => [
              const Notice(
                S.paymentPending,
                tone: Tone.warning,
                icon: Icons.hourglass_top_rounded,
              ),
              const SizedBox(height: Space.m),
              if (p.checkoutUrl != null)
                AppButton(S.reopenPayment, onPressed: () => _open(p)),
              const SizedBox(height: Space.xs),
              AppButton(
                S.checkStatus,
                kind: ButtonKind.secondary,
                onPressed: _check,
              ),
            ],
            'review' => [const Notice(S.paymentReview, tone: Tone.warning)],
            _ => [
              Notice(p.failureReason ?? S.paymentFailed, tone: Tone.danger),
              const SizedBox(height: Space.m),
              AppButton(
                S.retry,
                onPressed: () async => setState(() {
                  _key = randomHex(16);
                  _payment = null;
                }),
              ),
            ],
          },
        ],
      ],
    );
  }
}

class ContributionsScreen extends ConsumerStatefulWidget {
  const ContributionsScreen({super.key});

  @override
  ConsumerState<ContributionsScreen> createState() =>
      _ContributionsScreenState();
}

class _ContributionsScreenState extends ConsumerState<ContributionsScreen> {
  /// Taille de page imposée par le serveur.
  static const _pageSize = 50;

  String _status = 'due';

  /// Pages suivantes, ajoutées à la demande.
  final _older = <MyContribution>[];
  int _page = 1;
  int _lastPageLength = _pageSize;

  void _resetPages() {
    _older.clear();
    _page = 1;
    _lastPageLength = _pageSize;
  }

  Future<void> _loadMore() async {
    final status = _status;
    final next = await ref
        .read(moneyRepoProvider)
        .contributions(status, page: _page + 1);
    if (!mounted || status != _status) return;
    setState(() {
      _page++;
      _older.addAll(next.value);
      _lastPageLength = next.value.length;
    });
  }

  @override
  Widget build(BuildContext context) {
    final provider = contributionsProvider(_status);
    return CachedScreen<List<MyContribution>>(
      title: S.contributions,
      value: ref.watch(provider),
      onRetry: () async {
        setState(_resetPages);
        ref.invalidate(provider);
        await ref.read(provider.future);
      },
      builder: (first, offline) => [
        ChoicePills<String>(
          options: const {'due': S.toPay, 'paid': S.paid},
          value: _status,
          onChanged: (v) => setState(() {
            _status = v;
            _resetPages();
          }),
        ),
        const SizedBox(height: Space.s),
        if (first.isEmpty)
          EmptyState(
            icon: Icons.receipt_long_rounded,
            title: _status == 'due' ? S.upToDate : S.noPaymentYet,
            message: _status == 'due' ? S.upToDateBody : S.noPaymentYetBody,
          ),
        for (final c in [...first, ..._older]) ...[
          Padding(
            padding: const EdgeInsets.symmetric(vertical: Space.s),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Row(
                  children: [
                    Expanded(child: Text(c.tontineName, style: Typo.strong)),
                    Money(c.total),
                  ],
                ),
                Text(
                  '${S.round(c.cycleNumber)} · ${formatDate(c.dueDate)}'
                  '${c.status == 'due' ? ' · ${relativeDue(c.dueDate)}' : ''}',
                  style: Typo.muted.copyWith(
                    color: c.overdue ? Palette.danger : Palette.inkMuted,
                  ),
                ),
                if (c.penaltyDue > 0)
                  Text(
                    S.includesPenalty(formatXof(c.penaltyDue)),
                    style: Typo.muted,
                  ),
                const SizedBox(height: Space.xs),
                if (c.status == 'due')
                  c.payable
                      ? AppButton(
                          S.payNow,
                          onPressed: offline
                              ? null
                              : () => openPaySheet(context, ref, c),
                        )
                      : const Text(S.payOldestFirst, style: Typo.muted)
                else if (c.paymentId != null)
                  AppButton(
                    S.seeReceipt,
                    kind: ButtonKind.secondary,
                    onPressed: () async =>
                        context.push('/receipts/${c.paymentId}'),
                  ),
              ],
            ),
          ),
          const Divider(),
        ],
        if (!offline &&
            first.length >= _pageSize &&
            _lastPageLength >= _pageSize)
          AppButton(S.loadMore, kind: ButtonKind.quiet, onPressed: _loadMore),
      ],
    );
  }
}

class ReceiptScreen extends ConsumerWidget {
  const ReceiptScreen(this.paymentId, {super.key});
  final String paymentId;

  @override
  Widget build(BuildContext context, WidgetRef ref) => Scaffold(
    appBar: AppBar(title: const Text(S.receipt)),
    body: AsyncView<Receipt>(
      ref.watch(receiptProvider(paymentId)),
      onRetry: () => ref.invalidate(receiptProvider(paymentId)),
      builder: (r) {
        final rows = [
          (S.tontine, r.tontineName),
          (S.payer, r.payerName),
          (S.roundLabel, '${r.cycleNumber}'),
          (S.contribution, formatXof(r.amount - r.penaltyAmount)),
          if (r.penaltyAmount > 0) (S.penalty, formatXof(r.penaltyAmount)),
          (S.confirmedOn, formatDateTime(r.confirmedAt)),
          (S.reference, r.reference),
        ];
        return PageBody(
          children: [
            Panel(
              child: Column(
                children: [
                  StatusBadge(paymentStatus(r.status)),
                  const SizedBox(height: Space.s),
                  Money(r.amount, style: Typo.hero),
                  const SizedBox(height: Space.m),
                  const Divider(),
                  for (final (k, v) in rows) KeyValue(k, v),
                ],
              ),
            ),
            const SizedBox(height: Space.m),
            Notice(r.notice),
            const SizedBox(height: Space.m),
            AppButton(
              S.share,
              kind: ButtonKind.secondary,
              icon: Icons.share_rounded,
              onPressed: () async {
                await SharePlus.instance.share(
                  ShareParams(
                    text: [
                      '${S.appName} — ${S.receipt}',
                      '${S.total} : ${formatXof(r.amount)}',
                      for (final (k, v) in rows) '$k : $v',
                      r.notice,
                    ].join('\n'),
                  ),
                );
              },
            ),
          ],
        );
      },
    ),
  );
}
