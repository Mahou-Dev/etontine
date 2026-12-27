import 'package:etontine/core/design/components.dart';
import 'package:etontine/core/design/ronde.dart';
import 'package:etontine/core/design/theme.dart';
import 'package:etontine/core/strings.dart';
import 'package:etontine/data/money_repository.dart';
import 'package:etontine/domain/failure.dart';
import 'package:etontine/domain/models.dart';
import 'package:etontine/presentation/auth/auth_screens.dart';
import 'package:etontine/presentation/payments/payment_screens.dart';
import 'package:etontine/presentation/providers.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

/// Petit écran Android : 360 × 640 points.
void small(WidgetTester tester) {
  tester.view.physicalSize = const Size(720, 1280);
  tester.view.devicePixelRatio = 2;
  addTearDown(tester.view.reset);
}

Widget host(Widget child) => MaterialApp(theme: buildTheme(), home: child);

class FakeMoney implements MoneyRepository {
  String status = 'pending';

  Payment get _payment => Payment.fromJson({
    'id': 'p1',
    'contribution_id': 'c1',
    'tontine_id': 't1',
    'amount': 25000,
    'status': status,
  });

  @override
  Future<Payment> pay(String contributionId, String idempotencyKey) async =>
      _payment;

  @override
  Future<Payment> payment(String id) async => _payment;

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

void main() {
  testWidgets("l'écran d'accueil tient sur 360 px, texte agrandi compris", (
    tester,
  ) async {
    small(tester);
    await tester.pumpWidget(
      host(
        Builder(
          builder: (context) => MediaQuery(
            data: MediaQuery.of(context)
                .copyWith(textScaler: const TextScaler.linear(1.4)),
            child: const WelcomeScreen(),
          ),
        ),
      ),
    );
    expect(tester.takeException(), isNull);
    expect(find.text(S.signature), findsOneWidget);
  });

  testWidgets('une ronde de 50 membres se dessine', (tester) async {
    small(tester);
    await tester.pumpWidget(
      host(
        Scaffold(
          body: Ronde(
            semanticsLabel: 'cercle',
            seats: List.generate(
              50,
              (i) => Seat(
                i.isEven ? SeatState.paid : SeatState.late,
                beneficiary: i == 0,
              ),
            ),
          ),
        ),
      ),
    );
    expect(tester.takeException(), isNull);
  });

  testWidgets("un bouton présente l'erreur et ne part qu'une fois", (
    tester,
  ) async {
    var calls = 0;
    await tester.pumpWidget(
      host(
        Scaffold(
          body: AppButton(
            'Envoyer',
            onPressed: () async {
              calls++;
              await Future<void>.delayed(const Duration(milliseconds: 100));
              throw const Failure('x', 'Refusé par le serveur.');
            },
          ),
        ),
      ),
    );
    await tester.tap(find.text('Envoyer'));
    await tester.pump();
    await tester.tap(find.text('Envoyer'));
    await tester.pumpAndSettle(const Duration(milliseconds: 50));
    expect(calls, 1);
    expect(find.text('Refusé par le serveur.'), findsOneWidget);
  });

  testWidgets('le succès du paiement attend la confirmation du serveur', (
    tester,
  ) async {
    small(tester);
    final money = FakeMoney();
    final contribution = MyContribution.fromJson({
      'id': 'c1',
      'tontine_id': 't1',
      'tontine_name': 'Famille',
      'cycle_number': 1,
      'amount_due': 25000,
      'status': 'due',
      'payable': true,
    });
    await tester.pumpWidget(
      ProviderScope(
        overrides: [moneyRepoProvider.overrideWithValue(money)],
        child: host(
          Scaffold(body: SingleChildScrollView(child: PaySheet(contribution))),
        ),
      ),
    );

    await tester.tap(find.text(S.continueToPayment));
    await tester.pumpAndSettle();
    expect(find.text(S.paymentPending), findsOneWidget);
    expect(find.text(S.paymentConfirmed), findsNothing);

    money.status = 'succeeded';
    await tester.tap(find.text(S.checkStatus));
    await tester.pumpAndSettle();
    expect(find.text(S.paymentConfirmed), findsOneWidget);
  });
}
