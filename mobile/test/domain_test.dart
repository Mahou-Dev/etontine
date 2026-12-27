import 'package:etontine/domain/draw.dart';
import 'package:etontine/domain/format.dart';
import 'package:etontine/domain/labels.dart';
import 'package:etontine/domain/models.dart';
import 'package:etontine/domain/validators.dart';
import 'package:flutter_test/flutter_test.dart';

const _member = '00000000-0000-4000-8000-000000000001';

void main() {
  test('les montants XOF sont groupés par milliers, sans flottant', () {
    expect(formatXof(0), '0\u00a0F\u00a0CFA');
    expect(formatXof(500), '500\u00a0F\u00a0CFA');
    expect(formatXof(1250000), '1\u00a0250\u00a0000\u00a0F\u00a0CFA');
    expect(formatAmount(-25000), '−25\u00a0000');
  });

  test('dates et échéances en français', () {
    expect(formatDate('2026-12-01'), '1er décembre 2026');
    final now = DateTime(2026, 12, 26, 23, 30);
    expect(relativeDue('2026-12-26', now: now), "aujourd'hui");
    expect(relativeDue('2026-12-27', now: now), 'demain');
    expect(relativeDue('2027-01-02', now: now), 'dans 7 jours');
    expect(relativeDue('2026-12-25', now: now), "en retard d'un jour");
  });

  test('numéros sénégalais', () {
    expect(normalizePhone('77 123 45 67'), '+221771234567');
    expect(normalizePhone('+221 70-123-45-67'), '+221701234567');
    expect(normalizePhone('00221781234567'), '+221781234567');
    expect(normalizePhone('33 123 45 67'), isNull);
    expect(normalizePhone('77 123 45'), isNull);
  });

  test('les codes secrets évidents sont refusés', () {
    expect(pinError('111111'), isNotNull);
    expect(pinError('123456'), isNotNull);
    expect(pinError('654321'), isNotNull);
    expect(pinError('12345'), isNotNull);
    expect(pinError('274913'), isNull);
  });

  test("le jeton d'invitation est extrait d'un lien ou saisi seul", () {
    expect(invitationToken('https://x.sn/i/abcDEF12_-'), 'abcDEF12_-');
    expect(invitationToken('etontine://app/i/abcDEF12?x=1'), 'abcDEF12');
    expect(invitationToken('  abcDEF12  '), 'abcDEF12');
    expect(invitationToken('https://x.sn/autre'), isNull);
  });

  test('pénalité exprimée en points de base', () {
    expect(
      penaltyLabel('percent', 500, formatXof),
      '5\u00a0% de la cotisation',
    );
    expect(
      penaltyLabel('percent', 250, formatXof),
      '2,50\u00a0% de la cotisation',
    );
    expect(penaltyLabel('none', 0, formatXof), 'Aucune pénalité');
  });

  group('tirage au sort', () {
    // Valeurs produites par le test Rust `cross_platform_vector`.
    const commitment =
        'bab809d572f328fe0325bd1177d18da297862dcd81fe16d6eb856f1f663732f3';
    const ticket =
        '635e8df1d9022f9628eddd998262816b5fc208c0c56aee39cd66a440317201d7';

    test('même algorithme que le serveur', () {
      expect(drawCommitment('etontine'), commitment);
      expect(drawTicket('etontine', _member), ticket);
    });

    AllocationOrder order(List<String> ids, {String? seed = 'etontine'}) =>
        AllocationOrder.fromJson({
          'method': 'draw',
          'commitment': commitment,
          'seed': seed,
          'entries': [
            for (final (i, id) in ids.indexed)
              {'membership_id': id, 'full_name': 'M$i', 'position': i + 1},
          ],
        });

    test('détecte un ordre ou une graine falsifiés', () {
      final ids =
          [
            _member,
            '00000000-0000-4000-8000-000000000002',
            '00000000-0000-4000-8000-000000000003',
          ]..sort(
            (a, b) =>
                drawTicket('etontine', a).compareTo(drawTicket('etontine', b)),
          );
      expect(checkDraw(order(ids)), DrawCheck.valid);
      expect(checkDraw(order(ids.reversed.toList())), DrawCheck.orderMismatch);
      expect(
        checkDraw(order(ids, seed: 'autre')),
        DrawCheck.commitmentMismatch,
      );
      expect(checkDraw(order(ids, seed: null)), DrawCheck.notRevealed);
    });
  });

  test("un paiement n'est réussi que si le serveur le dit", () {
    Payment payment(String status) =>
        Payment.fromJson({'id': 'p', 'status': status, 'amount': 1});
    expect(payment('succeeded').succeeded, isTrue);
    for (final s in ['pending', 'failed', 'expired', 'review', 'refunded']) {
      expect(payment(s).succeeded, isFalse, reason: s);
    }
  });
}
