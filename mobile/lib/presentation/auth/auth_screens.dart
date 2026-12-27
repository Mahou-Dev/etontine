import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';

import '../../core/design/components.dart';
import '../../core/design/ronde.dart';
import '../../core/design/tokens.dart';
import '../../core/strings.dart';
import '../../domain/failure.dart';
import '../../domain/models.dart';
import '../../domain/validators.dart';
import '../providers.dart';
import '../widgets.dart';

class WelcomeScreen extends StatelessWidget {
  const WelcomeScreen({super.key});

  @override
  Widget build(BuildContext context) => Scaffold(
    backgroundColor: Palette.forest,
    body: SafeArea(
      child: LayoutBuilder(
        builder: (context, constraints) => SingleChildScrollView(
          padding: const EdgeInsets.all(Space.l),
          child: ConstrainedBox(
            constraints: BoxConstraints(
              minHeight: constraints.maxHeight - Space.xxl,
            ),
            child: Column(
              mainAxisAlignment: MainAxisAlignment.spaceBetween,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Text(
                  S.appName,
                  style: Typo.section.copyWith(color: Palette.gold),
                ),
                const Padding(
                  padding: EdgeInsets.symmetric(vertical: Space.l),
                  child: Center(
                    child: Ronde(
                      onDark: true,
                      size: 220,
                      semanticsLabel: S.rondeIllustration,
                      seats: [
                        Seat(SeatState.paid),
                        Seat(SeatState.paid),
                        Seat(SeatState.paid, beneficiary: true),
                        Seat(SeatState.paid),
                        Seat(SeatState.paid),
                        Seat(SeatState.waiting),
                        Seat(SeatState.waiting),
                        Seat(SeatState.waiting),
                      ],
                    ),
                  ),
                ),
                Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    Text(
                      S.signature,
                      style: Typo.hero.copyWith(color: Palette.ivory),
                    ),
                    const SizedBox(height: Space.s),
                    Text(
                      S.welcomeBody,
                      style: Typo.body.copyWith(color: Palette.mint),
                    ),
                    const SizedBox(height: Space.l),
                    AppButton(
                      S.createAccount,
                      kind: ButtonKind.secondary,
                      onPressed: () async => context.go('/register'),
                    ),
                    const SizedBox(height: Space.xs),
                    TextButton(
                      onPressed: () => context.go('/login'),
                      style: TextButton.styleFrom(
                        foregroundColor: Palette.ivory,
                        minimumSize: const Size(48, 52),
                      ),
                      child: const Text(
                        S.signIn,
                        style: TextStyle(fontWeight: FontWeight.w600),
                      ),
                    ),
                  ],
                ),
              ],
            ),
          ),
        ),
      ),
    ),
  );
}

class _AuthScaffold extends StatelessWidget {
  const _AuthScaffold({required this.title, required this.children, this.step});
  final String title;
  final String? step;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) => Scaffold(
    appBar: AppBar(
      leading: BackButton(onPressed: () => context.go('/welcome')),
    ),
    body: SafeArea(
      child: AutofillGroup(
        child: PageBody(
          children: [
            if (step != null) Text(step!, style: Typo.label),
            Text(title, style: Typo.title),
            const SizedBox(height: Space.m),
            ...children,
          ],
        ),
      ),
    ),
  );
}

class PhoneField extends StatelessWidget {
  const PhoneField(this.controller, {super.key, this.error});
  final TextEditingController controller;
  final String? error;

  @override
  Widget build(BuildContext context) => TextField(
    controller: controller,
    keyboardType: TextInputType.phone,
    autofillHints: const [AutofillHints.telephoneNumberNational],
    inputFormatters: [
      FilteringTextInputFormatter.allow(RegExp(r'[0-9+ ]')),
      LengthLimitingTextInputFormatter(20),
    ],
    decoration: InputDecoration(
      labelText: S.phone,
      hintText: '77 123 45 67',
      prefixIcon: const Icon(Icons.phone_iphone_rounded),
      errorText: error,
    ),
  );
}

class PinField extends StatelessWidget {
  const PinField(this.controller, {super.key, required this.label, this.error});
  final TextEditingController controller;
  final String label;
  final String? error;

  @override
  Widget build(BuildContext context) => TextField(
    controller: controller,
    obscureText: true,
    enableSuggestions: false,
    autocorrect: false,
    keyboardType: TextInputType.number,
    inputFormatters: [
      FilteringTextInputFormatter.digitsOnly,
      LengthLimitingTextInputFormatter(6),
    ],
    decoration: InputDecoration(
      labelText: label,
      prefixIcon: const Icon(Icons.lock_outline_rounded),
      errorText: error,
    ),
  );
}

/// Envoi et saisie du code SMS. Rend le jeton de vérification à [onVerified].
class OtpStep extends ConsumerStatefulWidget {
  const OtpStep({
    super.key,
    required this.phone,
    required this.purpose,
    required this.onVerified,
  });
  final String phone, purpose;
  final Future<void> Function(String token) onVerified;

  @override
  ConsumerState<OtpStep> createState() => _OtpStepState();
}

class _OtpStepState extends ConsumerState<OtpStep> {
  final _code = TextEditingController();
  OtpChallenge? _challenge;
  String? _error;
  bool _sending = false;

  @override
  void initState() {
    super.initState();
    Future.microtask(_send);
  }

  @override
  void dispose() {
    _code.dispose();
    super.dispose();
  }

  Future<void> _send() async {
    if (_sending) return;
    setState(() {
      _sending = true;
      _error = null;
    });
    try {
      final c = await ref
          .read(authRepoProvider)
          .requestOtp(widget.phone, widget.purpose);
      if (mounted) setState(() => _challenge = c);
    } on Failure catch (f) {
      if (mounted) setState(() => _error = f.message);
    } finally {
      if (mounted) setState(() => _sending = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final challenge = _challenge;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Text(S.otpSentTo(widget.phone), style: Typo.body),
        const SizedBox(height: Space.m),
        if (challenge?.devCode != null) ...[
          Notice(
            S.devCode(challenge!.devCode!),
            tone: Tone.warning,
            icon: Icons.science_outlined,
          ),
          const SizedBox(height: Space.m),
        ],
        TextField(
          controller: _code,
          keyboardType: TextInputType.number,
          autofillHints: const [AutofillHints.oneTimeCode],
          inputFormatters: [
            FilteringTextInputFormatter.digitsOnly,
            LengthLimitingTextInputFormatter(6),
          ],
          decoration: InputDecoration(labelText: S.otpCode, errorText: _error),
        ),
        const SizedBox(height: Space.m),
        AppButton(
          S.verify,
          onPressed: challenge == null
              ? null
              : () async {
                  final token = await ref
                      .read(authRepoProvider)
                      .verifyOtp(
                        challenge.id,
                        widget.phone,
                        widget.purpose,
                        _code.text,
                      );
                  await widget.onVerified(token);
                },
        ),
        TextButton(
          onPressed: _sending ? null : _send,
          child: const Text(S.resendCode),
        ),
      ],
    );
  }
}

class LoginScreen extends ConsumerStatefulWidget {
  const LoginScreen({super.key});

  @override
  ConsumerState<LoginScreen> createState() => _LoginScreenState();
}

class _LoginScreenState extends ConsumerState<LoginScreen> {
  final _phone = TextEditingController();
  final _pin = TextEditingController();
  String? _phoneError;
  String? _verifyPhone;

  @override
  void dispose() {
    _phone.dispose();
    _pin.dispose();
    super.dispose();
  }

  Future<void> _login([String? token]) async {
    final phone = normalizePhone(_phone.text);
    setState(() => _phoneError = phoneError(_phone.text));
    if (phone == null) return;
    try {
      await ref
          .read(authRepoProvider)
          .login(phone, _pin.text, verificationToken: token);
    } on Failure catch (f) {
      if (f.code != 'device_verification_required') rethrow;
      if (mounted) setState(() => _verifyPhone = phone);
      return;
    }
    ref.read(sessionProvider.notifier).signedIn();
  }

  @override
  Widget build(BuildContext context) => _AuthScaffold(
    title: _verifyPhone == null ? S.signIn : S.newDevice,
    children: _verifyPhone != null
        ? [
            const Notice(S.newDeviceBody),
            const SizedBox(height: Space.m),
            OtpStep(
              phone: _verifyPhone!,
              purpose: 'device',
              onVerified: _login,
            ),
          ]
        : [
            PhoneField(_phone, error: _phoneError),
            const SizedBox(height: Space.s),
            PinField(_pin, label: S.pin),
            const SizedBox(height: Space.l),
            AppButton(S.signIn, onPressed: _login),
            TextButton(
              onPressed: () => context.go('/recover'),
              child: const Text(S.forgotPin),
            ),
          ],
  );
}

class RegisterScreen extends ConsumerStatefulWidget {
  const RegisterScreen({super.key});

  @override
  ConsumerState<RegisterScreen> createState() => _RegisterScreenState();
}

class _RegisterScreenState extends ConsumerState<RegisterScreen> {
  final _phone = TextEditingController();
  final _name = TextEditingController();
  final _city = TextEditingController();
  final _pin = TextEditingController();
  final _confirm = TextEditingController();
  int _step = 0;
  String _normalized = '';
  String? _token, _phoneError, _nameError, _pinError, _confirmError;

  @override
  void dispose() {
    for (final c in [_phone, _name, _city, _pin, _confirm]) {
      c.dispose();
    }
    super.dispose();
  }

  Future<void> _toOtp() async {
    final phone = normalizePhone(_phone.text);
    setState(() {
      _phoneError = phoneError(_phone.text);
      if (phone != null) {
        _normalized = phone;
        _step = 1;
      }
    });
  }

  Future<void> _create() async {
    final name = _name.text.trim();
    setState(() {
      _nameError = name.length < 2 ? S.nameRequired : null;
      _pinError = pinError(_pin.text);
      _confirmError = _confirm.text == _pin.text ? null : S.pinMismatch;
    });
    if (_nameError != null || _pinError != null || _confirmError != null)
      return;
    final city = _city.text.trim();
    await ref
        .read(authRepoProvider)
        .register(
          verificationToken: _token!,
          fullName: name,
          pin: _pin.text,
          city: city.isEmpty ? null : city,
        );
    ref.read(sessionProvider.notifier).signedIn();
  }

  @override
  Widget build(BuildContext context) => _AuthScaffold(
    step: S.stepOf(_step + 1, 3),
    title: [S.yourNumber, S.verification, S.yourProfile][_step],
    children: switch (_step) {
      0 => [
        PhoneField(_phone, error: _phoneError),
        const SizedBox(height: Space.l),
        AppButton(S.continueLabel, onPressed: _toOtp),
      ],
      1 => [
        OtpStep(
          phone: _normalized,
          purpose: 'register',
          onVerified: (token) async {
            if (mounted) {
              setState(() {
                _token = token;
                _step = 2;
              });
            }
          },
        ),
        TextButton(
          onPressed: () => setState(() => _step = 0),
          child: const Text(S.changeNumber),
        ),
      ],
      _ => [
        TextField(
          controller: _name,
          textCapitalization: TextCapitalization.words,
          autofillHints: const [AutofillHints.name],
          decoration: InputDecoration(
            labelText: S.fullName,
            errorText: _nameError,
          ),
        ),
        const SizedBox(height: Space.s),
        TextField(
          controller: _city,
          textCapitalization: TextCapitalization.words,
          decoration: const InputDecoration(labelText: S.cityOptional),
        ),
        const SizedBox(height: Space.s),
        PinField(_pin, label: S.choosePin, error: _pinError),
        const SizedBox(height: Space.s),
        PinField(_confirm, label: S.confirmPin, error: _confirmError),
        const SizedBox(height: Space.m),
        const Notice(S.pinAdvice),
        const SizedBox(height: Space.l),
        AppButton(S.createAccount, onPressed: _create),
      ],
    },
  );
}

class RecoverScreen extends ConsumerStatefulWidget {
  const RecoverScreen({super.key});

  @override
  ConsumerState<RecoverScreen> createState() => _RecoverScreenState();
}

class _RecoverScreenState extends ConsumerState<RecoverScreen> {
  final _phone = TextEditingController();
  final _pin = TextEditingController();
  int _step = 0;
  String _normalized = '';
  String? _token, _phoneError, _pinError;

  @override
  void dispose() {
    _phone.dispose();
    _pin.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => _AuthScaffold(
    step: S.stepOf(_step + 1, 3),
    title: S.recoverTitle,
    children: switch (_step) {
      0 => [
        PhoneField(_phone, error: _phoneError),
        const SizedBox(height: Space.l),
        AppButton(
          S.continueLabel,
          onPressed: () async {
            final phone = normalizePhone(_phone.text);
            setState(() {
              _phoneError = phoneError(_phone.text);
              if (phone != null) {
                _normalized = phone;
                _step = 1;
              }
            });
          },
        ),
      ],
      1 => [
        OtpStep(
          phone: _normalized,
          purpose: 'recovery',
          onVerified: (token) async {
            if (mounted) {
              setState(() {
                _token = token;
                _step = 2;
              });
            }
          },
        ),
      ],
      _ => [
        PinField(_pin, label: S.newPin, error: _pinError),
        const SizedBox(height: Space.m),
        const Notice(S.recoverAdvice),
        const SizedBox(height: Space.l),
        AppButton(
          S.savePin,
          onPressed: () async {
            setState(() => _pinError = pinError(_pin.text));
            if (_pinError != null) return;
            await ref.read(authRepoProvider).recover(_token!, _pin.text);
            ref.read(sessionProvider.notifier).signedIn();
          },
        ),
      ],
    },
  );
}
