/// Petits assemblages partagés entre les écrans.
library;

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../core/design/components.dart';
import '../core/design/tokens.dart';
import '../data/api_client.dart';
import '../domain/failure.dart';

/// Affiche chargement, erreur avec reprise, ou contenu.
class AsyncView<T> extends StatelessWidget {
  const AsyncView(
    this.value, {
    super.key,
    required this.onRetry,
    required this.builder,
  });
  final AsyncValue<T> value;
  final VoidCallback onRetry;
  final Widget Function(T data) builder;

  @override
  Widget build(BuildContext context) => value.when(
    data: builder,
    error: (e, _) => Center(
      child: SingleChildScrollView(child: ErrorState(e, onRetry: onRetry)),
    ),
    loading: () => const SingleChildScrollView(child: Skeleton()),
  );
}

/// Page standard : liste défilante, marges et rafraîchissement par tirage.
class PageBody extends StatelessWidget {
  const PageBody({
    super.key,
    required this.children,
    this.onRefresh,
    this.offlineSince,
  });
  final List<Widget> children;
  final Future<void> Function()? onRefresh;
  final DateTime? offlineSince;

  @override
  Widget build(BuildContext context) {
    final since = offlineSince;
    final list = ListView(
      physics: const AlwaysScrollableScrollPhysics(),
      padding: const EdgeInsets.fromLTRB(
        Space.page,
        Space.xs,
        Space.page,
        Space.xxl,
      ),
      children: [if (since != null) OfflineBanner(since), ...children],
    );
    return onRefresh == null
        ? list
        : RefreshIndicator(onRefresh: onRefresh!, child: list);
  }
}

/// Écran complet à partir d'un fournisseur de données consultables hors ligne.
class CachedScreen<T> extends StatelessWidget {
  const CachedScreen({
    super.key,
    required this.value,
    required this.onRetry,
    required this.builder,
    this.title,
  });
  final AsyncValue<Cached<T>> value;
  final Future<void> Function() onRetry;
  final List<Widget> Function(T data, bool offline) builder;
  final String? title;

  @override
  Widget build(BuildContext context) => Scaffold(
    appBar: title == null ? null : AppBar(title: Text(title!)),
    body: SafeArea(
      child: AsyncView<Cached<T>>(
        value,
        onRetry: () => onRetry(),
        builder: (c) => PageBody(
          offlineSince: c.staleSince,
          onRefresh: onRetry,
          children: builder(c.value, c.offline),
        ),
      ),
    ),
  );
}

/// Exécute une action en présentant l'erreur, pour les éléments sans bouton dédié.
Future<void> guarded(
  BuildContext context,
  Future<void> Function() action,
) async {
  try {
    await action();
  } on Failure catch (f) {
    if (context.mounted) showError(context, f.message);
  }
}
