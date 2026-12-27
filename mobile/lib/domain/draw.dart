/// Vérification locale du tirage au sort (engagement puis révélation).
library;

import 'dart:convert';

import 'package:crypto/crypto.dart';

import 'models.dart';

String drawCommitment(String seed) =>
    sha256.convert(utf8.encode(seed)).toString();

String drawTicket(String seed, String membershipId) => Hmac(
  sha256,
  utf8.encode(seed),
).convert(utf8.encode(membershipId)).toString();

enum DrawCheck { notRevealed, valid, commitmentMismatch, orderMismatch }

/// [publishedCommitment] est l'empreinte affichée avant le démarrage.
DrawCheck checkDraw(AllocationOrder order, {String? publishedCommitment}) {
  final seed = order.seed;
  final commitment = publishedCommitment ?? order.commitment;
  if (seed == null || commitment == null) return DrawCheck.notRevealed;
  if (drawCommitment(seed) != commitment) return DrawCheck.commitmentMismatch;
  final entries = [...order.entries]
    ..sort((a, b) => a.position.compareTo(b.position));
  final tickets = [for (final e in entries) drawTicket(seed, e.membershipId)];
  for (var i = 1; i < tickets.length; i++) {
    if (tickets[i - 1].compareTo(tickets[i]) > 0)
      return DrawCheck.orderMismatch;
  }
  return DrawCheck.valid;
}
