import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';

import '../../core/design/components.dart';
import '../../core/design/tokens.dart';
import '../../core/strings.dart';
import '../../domain/failure.dart';
import '../../domain/format.dart';
import '../../domain/labels.dart';
import '../../domain/models.dart';
import '../../domain/validators.dart';
import '../providers.dart';
import '../widgets.dart';

class TontineRow extends StatelessWidget {
  const TontineRow(this.tontine, {super.key, this.showStatus = true});
  final Tontine tontine;
  final bool showStatus;

  @override
  Widget build(BuildContext context) {
    final t = tontine;
    return ItemRow(
      leading: Monogram(t.name, size: 48),
      title: t.name,
      subtitle:
          '${formatXof(t.contributionAmount)} · ${frequencies[t.frequency] ?? t.frequency}\n'
          '${S.seats(t.memberCount, t.maxMembers)}',
      trailing: showStatus ? StatusBadge(tontineStatus(t.status)) : null,
      onTap: () => context.push('/t/${t.id}'),
    );
  }
}

class MyTontinesScreen extends ConsumerWidget {
  const MyTontinesScreen({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) =>
      CachedScreen<List<Tontine>>(
        title: S.myCircles,
        value: ref.watch(myTontinesProvider),
        onRetry: () async {
          ref.invalidate(myTontinesProvider);
          await ref.read(myTontinesProvider.future);
        },
        builder: (items, offline) => [
          AppButton(
            S.createTontine,
            icon: Icons.add_rounded,
            onPressed: () async => context.push('/new'),
          ),
          const SizedBox(height: Space.xs),
          Row(
            children: [
              Expanded(
                child: AppButton(
                  S.explore,
                  kind: ButtonKind.secondary,
                  onPressed: () async => context.push('/explore'),
                ),
              ),
              const SizedBox(width: Space.xs),
              Expanded(
                child: AppButton(
                  S.join,
                  kind: ButtonKind.secondary,
                  onPressed: () async => context.push('/join'),
                ),
              ),
            ],
          ),
          const SizedBox(height: Space.s),
          if (items.isEmpty)
            const EmptyState(
              icon: Icons.donut_large_rounded,
              title: S.noTontineTitle,
              message: S.noTontineBody,
            ),
          for (final t in items) ...[TontineRow(t), const Divider()],
        ],
      );
}

/// Tontines publiques ouvertes, avec filtres et chargement progressif.
class ExploreScreen extends ConsumerStatefulWidget {
  const ExploreScreen({super.key});

  @override
  ConsumerState<ExploreScreen> createState() => _ExploreScreenState();
}

class _ExploreScreenState extends ConsumerState<ExploreScreen> {
  final _scroll = ScrollController();
  final _items = <Tontine>[];
  Timer? _debounce;
  String _search = '';
  String _category = '';
  String _frequency = '';
  int _maxAmount = 0;
  int _page = 0;
  int _request = 0;
  bool _more = true;
  bool _loading = false;
  Failure? _error;

  @override
  void initState() {
    super.initState();
    _scroll.addListener(() {
      if (_error == null && _scroll.position.extentAfter < 300) _load();
    });
    Future.microtask(_load);
  }

  @override
  void dispose() {
    _debounce?.cancel();
    _scroll.dispose();
    super.dispose();
  }

  void _restart() {
    _request++; // Les réponses de l'ancien filtre seront ignorées.
    setState(() {
      _items.clear();
      _page = 0;
      _more = true;
      _loading = false;
      _error = null;
    });
    _load();
  }

  Future<void> _load() async {
    if (_loading || !_more || !mounted) return;
    final request = _request;
    setState(() {
      _loading = true;
      _error = null;
    });
    try {
      final page = await ref
          .read(tontineRepoProvider)
          .explore(
            search: _search,
            category: _category.isEmpty ? null : _category,
            frequency: _frequency.isEmpty ? null : _frequency,
            maxAmount: _maxAmount == 0 ? null : _maxAmount,
            page: _page + 1,
          );
      if (!mounted || request != _request) return;
      setState(() {
        _page++;
        _items.addAll(page.items);
        _more = page.hasMore;
        _loading = false;
      });
    } on Failure catch (f) {
      if (!mounted || request != _request) return;
      setState(() {
        _error = f;
        _loading = false;
      });
    }
  }

  @override
  Widget build(BuildContext context) => Scaffold(
    appBar: AppBar(title: const Text(S.explore)),
    body: ListView(
      controller: _scroll,
      padding: const EdgeInsets.fromLTRB(Space.page, 0, Space.page, Space.xxl),
      children: [
        TextField(
          textInputAction: TextInputAction.search,
          decoration: const InputDecoration(
            hintText: S.searchHint,
            prefixIcon: Icon(Icons.search_rounded),
          ),
          onChanged: (v) {
            _debounce?.cancel();
            _debounce = Timer(const Duration(milliseconds: 500), () {
              _search = v.trim();
              _restart();
            });
          },
        ),
        const FieldLabel(S.category),
        ChoicePills<String>(
          options: const {'': S.all, ...categories},
          value: _category,
          onChanged: (v) {
            _category = v;
            _restart();
          },
        ),
        const FieldLabel(S.frequency),
        ChoicePills<String>(
          options: const {
            '': S.all,
            'weekly': S.weekly,
            'biweekly': S.biweekly,
            'monthly': S.monthly,
          },
          value: _frequency,
          onChanged: (v) {
            _frequency = v;
            _restart();
          },
        ),
        const FieldLabel(S.maxContribution),
        ChoicePills<int>(
          options: {
            0: S.all,
            10000: formatXof(10000),
            25000: formatXof(25000),
            100000: formatXof(100000),
          },
          value: _maxAmount,
          onChanged: (v) {
            _maxAmount = v;
            _restart();
          },
        ),
        const SizedBox(height: Space.m),
        for (final t in _items) ...[
          TontineRow(t, showStatus: false),
          const Divider(),
        ],
        if (_loading) const Skeleton(lines: 3),
        if (_error != null) ErrorState(_error!, onRetry: _load),
        if (!_loading && _error == null && _items.isEmpty)
          const EmptyState(
            icon: Icons.travel_explore_rounded,
            title: S.noResultTitle,
            message: S.noResultBody,
          ),
        if (!_loading && _error == null && _more && _items.isNotEmpty)
          AppButton(S.loadMore, kind: ButtonKind.quiet, onPressed: _load),
      ],
    ),
  );
}

class JoinScreen extends StatefulWidget {
  const JoinScreen({super.key});

  @override
  State<JoinScreen> createState() => _JoinScreenState();
}

class _JoinScreenState extends State<JoinScreen> {
  final _link = TextEditingController();
  String? _error;

  @override
  void dispose() {
    _link.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => Scaffold(
    appBar: AppBar(title: const Text(S.join)),
    body: PageBody(
      children: [
        const Text(S.joinBody, style: Typo.body),
        const SizedBox(height: Space.m),
        TextField(
          controller: _link,
          autocorrect: false,
          decoration: InputDecoration(
            labelText: S.invitationLink,
            errorText: _error,
          ),
        ),
        const SizedBox(height: Space.m),
        AppButton(
          S.continueLabel,
          onPressed: () async {
            final token = invitationToken(_link.text);
            setState(() => _error = token == null ? S.invalidLink : null);
            if (token != null) context.push('/i/$token');
          },
        ),
      ],
    ),
  );
}

/// Aperçu d'une invitation : on lit les conditions avant de demander à entrer.
class InvitationScreen extends ConsumerWidget {
  const InvitationScreen(this.token, {super.key});
  final String token;

  @override
  Widget build(BuildContext context, WidgetRef ref) => Scaffold(
    appBar: AppBar(
      title: const Text(S.invitation),
      leading: BackButton(
        onPressed: () => context.canPop() ? context.pop() : context.go('/home'),
      ),
    ),
    body: AsyncView<Tontine>(
      ref.watch(invitationProvider(token)),
      onRetry: () => ref.invalidate(invitationProvider(token)),
      builder: (t) => PageBody(
        children: [
          Text(t.name, style: Typo.title),
          Text(S.organizedBy(t.organizerName), style: Typo.muted),
          const SizedBox(height: Space.m),
          TermsPanel(t),
          const SizedBox(height: Space.m),
          AppButton(
            S.requestToJoin,
            onPressed: () async {
              final router = GoRouter.of(context);
              await ref.read(tontineRepoProvider).joinInvitation(token);
              refreshAll(ref, t.id);
              if (context.mounted) showDone(context, S.requestSent);
              router.go('/tontines');
            },
          ),
          const SizedBox(height: Space.xs),
          const Text(
            S.requestNeedsApproval,
            style: Typo.muted,
            textAlign: TextAlign.center,
          ),
        ],
      ),
    ),
  );
}

/// Conditions d'une tontine, affichées à l'identique avant et après adhésion.
class TermsPanel extends StatelessWidget {
  const TermsPanel(this.tontine, {super.key});
  final Tontine tontine;

  @override
  Widget build(BuildContext context) {
    final t = tontine;
    return Panel(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          if (t.description.isNotEmpty) ...[
            Text(t.description, style: Typo.body),
            const SizedBox(height: Space.s),
          ],
          KeyValue(S.contribution, formatXof(t.contributionAmount)),
          KeyValue(S.frequency, frequencies[t.frequency] ?? t.frequency),
          KeyValue(S.members, S.seats(t.memberCount, t.maxMembers)),
          KeyValue(
            S.duration,
            S.durationOf(t.started ? t.memberCount : t.maxMembers, t.frequency),
          ),
          KeyValue(S.startDate, formatDate(t.startDate)),
          KeyValue(
            S.allocation,
            allocationMethods[t.allocationMethod] ?? t.allocationMethod,
          ),
          KeyValue(
            S.penalty,
            penaltyLabel(t.penaltyType, t.penaltyValue, formatXof),
          ),
          KeyValue(S.graceDays, S.days(t.graceDays)),
          if (t.rules.isNotEmpty) ...[
            const Divider(),
            const SizedBox(height: Space.xs),
            const Text(S.rules, style: Typo.strong),
            Text(t.rules, style: Typo.body),
          ],
        ],
      ),
    );
  }
}
