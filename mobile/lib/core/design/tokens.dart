/// Jetons du design system « Ronde » : couleurs, espacements, formes.
library;

import 'package:flutter/material.dart';

abstract final class Palette {
  static const forest = Color(0xFF123D32);
  static const forestSoft = Color(0xFF1F5A49);
  static const mint = Color(0xFFE3EEE8);
  static const gold = Color(0xFFD6A84B); // accent : jamais en texte sur clair
  static const goldSoft = Color(0xFFF8EDD4);
  static const ivory = Color(0xFFF7F5EF);
  static const white = Color(0xFFFFFFFF);
  static const ink = Color(0xFF252D2A);
  static const inkMuted = Color(0xFF5E6864);
  static const line = Color(0xFFE4E0D5);

  static const success = Color(0xFF1E6B45);
  static const successSoft = Color(0xFFE2F1E8);
  static const warning = Color(0xFF8A5A00);
  static const warningSoft = Color(0xFFFCF0D6);
  static const danger = Color(0xFFA8362C);
  static const dangerSoft = Color(0xFFFBE9E6);
  static const info = Color(0xFF235A73);
  static const infoSoft = Color(0xFFE2EFF5);
}

abstract final class Space {
  static const xxs = 4.0;
  static const xs = 8.0;
  static const s = 12.0;
  static const m = 16.0;
  static const l = 24.0;
  static const xl = 32.0;
  static const xxl = 48.0;

  /// Marge latérale de page (grille 4 pt, pensée pour 360 px de large).
  static const page = 20.0;
}

abstract final class Radii {
  static const s = BorderRadius.all(Radius.circular(8));
  static const m = BorderRadius.all(Radius.circular(14));
  static const l = BorderRadius.all(Radius.circular(24));
  static const pill = BorderRadius.all(Radius.circular(999));
}

abstract final class Shadows {
  static const lifted = [
    BoxShadow(color: Color(0x14123D32), blurRadius: 24, offset: Offset(0, 8)),
  ];
}

abstract final class Typo {
  static const _display = 'Bricolage';
  static const _body = 'Figtree';
  static const tabular = [FontFeature.tabularFigures()];

  static const hero = TextStyle(
    fontFamily: _display,
    fontWeight: FontWeight.w700,
    fontSize: 34,
    height: 1.1,
    color: Palette.ink,
    fontFeatures: tabular,
  );
  static const title = TextStyle(
    fontFamily: _display,
    fontWeight: FontWeight.w700,
    fontSize: 24,
    height: 1.2,
    color: Palette.ink,
  );
  static const section = TextStyle(
    fontFamily: _display,
    fontWeight: FontWeight.w600,
    fontSize: 18,
    height: 1.3,
    color: Palette.ink,
  );
  static const body = TextStyle(
    fontFamily: _body,
    fontWeight: FontWeight.w400,
    fontSize: 15,
    height: 1.45,
    color: Palette.ink,
  );
  static const strong = TextStyle(
    fontFamily: _body,
    fontWeight: FontWeight.w600,
    fontSize: 15,
    height: 1.4,
    color: Palette.ink,
    fontFeatures: tabular,
  );
  static const muted = TextStyle(
    fontFamily: _body,
    fontWeight: FontWeight.w400,
    fontSize: 13,
    height: 1.4,
    color: Palette.inkMuted,
  );
  static const label = TextStyle(
    fontFamily: _body,
    fontWeight: FontWeight.w600,
    fontSize: 12,
    height: 1.3,
    color: Palette.inkMuted,
  );
}
