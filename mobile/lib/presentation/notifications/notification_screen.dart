import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';

import '../../core/design/components.dart';
import '../../core/design/tokens.dart';
import '../../core/strings.dart';
import '../../domain/failure.dart';
import '../../domain/format.dart';
import '../../domain/models.dart';
import '../providers.dart';
import '../widgets.dart';

const _icons = {
  'due_j3': Icons.event_rounded,
  'due_j1': Icons.event_rounded,
  'due_today': Icons.today_rounded,
  'late': Icons.schedule_rounded,
  'payment_confirmed': Icons.verified_rounded,
  'beneficiary': Icons.star_rounded,
  'dispute': Icons.gavel_rounded,
  'rules_changed': Icons.rule_rounded,
  'invitation': Icons.mail_outline_rounded,
  'funds_released': Icons.payments_outlined,
};

class NotificationsScreen extends ConsumerStatefulWidget {
  const NotificationsScreen({super.key});

  @override
  ConsumerState<NotificationsScreen> createState() =>
      _NotificationsScreenState();
}

class _NotificationsScreenState extends ConsumerState<NotificationsScreen> {
  final _items = <AppNotification>[];
  final _read = <String>{};
  int _page = 0;
  int _unread = 0;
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
      final result = await ref
          .read(communityRepoProvider)
          .notifications(_page + 1);
      if (!mounted) return;
      setState(() {
        _page++;
        _items.addAll(result.items);
        _unread = result.unread;
        // Le serveur pagine par 30 : une page incomplète est la dernière.
        _more = result.items.length >= 30;
      });
    } on Failure catch (f) {
      if (mounted) setState(() => _error = f);
    } finally {
      if (mounted) setState(() => _loading = false);
    }
  }

  Future<void> _open(AppNotification n) async {
    final router = GoRouter.of(context);
    if (!n.read && !_read.contains(n.id)) {
      await guarded(
        context,
        () => ref.read(communityRepoProvider).markRead(n.id),
      );
      if (mounted) {
        setState(() {
          _read.add(n.id);
          if (_unread > 0) _unread--;
        });
      }
      ref.invalidate(dashboardProvider);
    }
    if (n.kind == 'dispute') {
      router.push('/disputes');
    } else if (n.tontineId != null) {
      router.push('/t/${n.tontineId}');
    }
  }

  @override
  Widget build(BuildContext context) => Scaffold(
    appBar: AppBar(
      title: const Text(S.notifications),
      actions: [
        if (_unread > 0)
          TextButton(
            onPressed: () => guarded(context, () async {
              await ref.read(communityRepoProvider).markAllRead();
              if (mounted) {
                setState(() {
                  _read.addAll(_items.map((n) => n.id));
                  _unread = 0;
                });
              }
              ref.invalidate(dashboardProvider);
            }),
            child: const Text(S.markAllRead),
          ),
      ],
    ),
    body: PageBody(
      children: [
        for (final n in _items)
          Builder(
            builder: (context) {
              final unread = !n.read && !_read.contains(n.id);
              return ItemRow(
                leading: Icon(
                  _icons[n.kind] ?? Icons.notifications_none_rounded,
                  color: Palette.forest,
                ),
                title: n.title,
                subtitle: '${n.body}\n${formatDateTime(n.createdAt)}',
                trailing: unread
                    ? Semantics(
                        label: S.unread,
                        child: const Icon(
                          Icons.circle,
                          size: 10,
                          color: Palette.gold,
                        ),
                      )
                    : null,
                onTap: () => _open(n),
              );
            },
          ),
        if (_loading) const Skeleton(lines: 3),
        if (_error != null) ErrorState(_error!, onRetry: _load),
        if (!_loading && _error == null && _items.isEmpty)
          const EmptyState(
            icon: Icons.notifications_none_rounded,
            title: S.noNotificationTitle,
            message: S.noNotificationBody,
          ),
        if (!_loading && _error == null && _more && _items.isNotEmpty)
          AppButton(S.loadMore, kind: ButtonKind.quiet, onPressed: _load),
      ],
    ),
  );
}
