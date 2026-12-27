/// La « ronde » : signature visuelle de l'application. Chaque membre est une
/// place du cercle ; on voit d'un coup d'œil qui a cotisé et à qui c'est le tour.
library;

import 'dart:math' as math;

import 'package:flutter/material.dart';

import 'tokens.dart';

enum SeatState { waiting, paid, late }

class Seat {
  const Seat(this.state, {this.beneficiary = false});
  final SeatState state;
  final bool beneficiary;
}

class Ronde extends StatelessWidget {
  const Ronde({
    super.key,
    required this.seats,
    required this.semanticsLabel,
    this.center,
    this.size = 220,
    this.onDark = false,
  });
  final List<Seat> seats;
  final String semanticsLabel;
  final Widget? center;
  final double size;
  final bool onDark;

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, constraints) {
      final side = math.min(size, constraints.maxWidth);
      return Semantics(
        label: semanticsLabel,
        image: true,
        child: SizedBox.square(
          dimension: side,
          child: CustomPaint(
            painter: _RondePainter(seats, onDark),
            child: center == null
                ? null
                : Padding(
                    padding: EdgeInsets.all(side * .18),
                    child: Center(
                      child: FittedBox(fit: BoxFit.scaleDown, child: center),
                    ),
                  ),
          ),
        ),
      );
    },
  );
}

class _RondePainter extends CustomPainter {
  _RondePainter(this.seats, this.onDark);
  final List<Seat> seats;
  final bool onDark;

  @override
  void paint(Canvas canvas, Size size) {
    if (seats.isEmpty) return;
    final n = seats.length;
    final c = size.center(Offset.zero);
    // Rayon d'une place : réduit quand le cercle est chargé (50 membres au plus).
    final base = math.min(size.width * .065, math.pi * size.width * .40 / n);
    final r = size.width / 2 - base * 1.5;
    final track = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.5
      ..color = onDark ? Colors.white24 : Palette.line;
    canvas.drawCircle(c, r, track);

    for (var i = 0; i < n; i++) {
      final a = -math.pi / 2 + 2 * math.pi * i / n;
      final p = c + Offset(math.cos(a), math.sin(a)) * r;
      final seat = seats[i];
      final radius = seat.beneficiary ? base * 1.45 : base;
      final fill = switch (seat.state) {
        SeatState.paid => onDark ? Palette.white : Palette.forest,
        SeatState.late => Palette.danger,
        SeatState.waiting => onDark ? Palette.forestSoft : Palette.ivory,
      };
      canvas.drawCircle(p, radius, Paint()..color = fill);
      canvas.drawCircle(
        p,
        radius,
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = seat.beneficiary ? 3 : 1.5
          ..color = seat.beneficiary
              ? Palette.gold
              : (onDark ? Colors.white70 : Palette.forest),
      );
      // Le retard se distingue aussi par une forme, pas seulement la couleur.
      if (seat.state == SeatState.late) {
        final bar = Paint()
          ..color = Colors.white
          ..strokeWidth = math.max(1.5, radius * .28)
          ..strokeCap = StrokeCap.round;
        canvas.drawLine(
          p + Offset(-radius * .45, 0),
          p + Offset(radius * .45, 0),
          bar,
        );
      }
    }
  }

  @override
  bool shouldRepaint(_RondePainter old) => true;
}
