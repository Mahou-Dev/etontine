import 'package:flutter/material.dart';
import 'package:go_router/go_router.dart';

import '../core/design/tokens.dart';
import '../core/strings.dart';

/// Barre de navigation propre à l'application : l'onglet actif est une pastille.
class AppShell extends StatelessWidget {
  const AppShell(this.shell, {super.key});
  final StatefulNavigationShell shell;

  static const _items = [
    (Icons.home_outlined, Icons.home_rounded, S.tabHome),
    (Icons.donut_large_outlined, Icons.donut_large_rounded, S.tabTontines),
    (
      Icons.account_balance_wallet_outlined,
      Icons.account_balance_wallet_rounded,
      S.tabWallet,
    ),
    (Icons.person_outline_rounded, Icons.person_rounded, S.tabProfile),
  ];

  @override
  Widget build(BuildContext context) => Scaffold(
    body: shell,
    bottomNavigationBar: DecoratedBox(
      decoration: const BoxDecoration(
        color: Palette.white,
        border: Border(top: BorderSide(color: Palette.line)),
      ),
      child: SafeArea(
        top: false,
        child: Row(
          children: [
            for (final (i, item) in _items.indexed)
              Expanded(
                child: Semantics(
                  selected: shell.currentIndex == i,
                  button: true,
                  child: InkWell(
                    onTap: () => shell.goBranch(
                      i,
                      initialLocation: i == shell.currentIndex,
                    ),
                    child: Padding(
                      padding: const EdgeInsets.symmetric(vertical: Space.xs),
                      child: Column(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          Container(
                            padding: const EdgeInsets.symmetric(
                              horizontal: 18,
                              vertical: 4,
                            ),
                            decoration: BoxDecoration(
                              color: shell.currentIndex == i
                                  ? Palette.forest
                                  : Colors.transparent,
                              borderRadius: Radii.pill,
                            ),
                            child: Icon(
                              shell.currentIndex == i ? item.$2 : item.$1,
                              color: shell.currentIndex == i
                                  ? Palette.gold
                                  : Palette.inkMuted,
                            ),
                          ),
                          const SizedBox(height: 2),
                          Text(
                            item.$3,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: Typo.label.copyWith(
                              color: shell.currentIndex == i
                                  ? Palette.forest
                                  : Palette.inkMuted,
                            ),
                          ),
                        ],
                      ),
                    ),
                  ),
                ),
              ),
          ],
        ),
      ),
    ),
  );
}
