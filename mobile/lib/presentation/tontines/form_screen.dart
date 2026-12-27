import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';

import '../../core/design/components.dart';
import '../../core/design/tokens.dart';
import '../../core/strings.dart';
import '../../domain/format.dart';
import '../../domain/labels.dart';
import '../../domain/models.dart';
import '../../domain/validators.dart';
import '../providers.dart';
import '../widgets.dart';

/// Création (en trois étapes) et modification d'une tontine.
class TontineFormScreen extends ConsumerWidget {
  const TontineFormScreen({super.key, this.tontineId});
  final String? tontineId;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final id = tontineId;
    if (id == null) return const _Form(null);
    return ref
        .watch(tontineProvider(id))
        .when(
          data: (c) => _Form(c.value.tontine),
          error: (e, _) => Scaffold(
            appBar: AppBar(),
            body: ErrorState(
              e,
              onRetry: () => ref.invalidate(tontineProvider(id)),
            ),
          ),
          loading: () => Scaffold(appBar: AppBar(), body: const Skeleton()),
        );
  }
}

class _Form extends ConsumerStatefulWidget {
  const _Form(this.existing);
  final Tontine? existing;

  @override
  ConsumerState<_Form> createState() => _FormState();
}

class _FormState extends ConsumerState<_Form> {
  late final Tontine? t = widget.existing;
  late final _name = TextEditingController(text: t?.name);
  late final _description = TextEditingController(text: t?.description);
  late final _amount = TextEditingController(
    text: t == null ? '' : '${t!.contributionAmount}',
  );
  late final _rules = TextEditingController(text: t?.rules);
  late final _penalty = TextEditingController(
    text: switch (t?.penaltyType) {
      'fixed' => '${t!.penaltyValue}',
      'percent' => '${t!.penaltyValue / 100}'.replaceAll('.0', ''),
      _ => '',
    },
  );
  late String _category = t?.category ?? 'famille';
  late String _visibility = t?.visibility ?? 'private';
  late String _frequency = t?.frequency ?? 'monthly';
  late String _penaltyType = t?.penaltyType ?? 'none';
  late String _method = t?.allocationMethod ?? 'draw';
  late int _members = t?.maxMembers ?? 10;
  late int _grace = t?.graceDays ?? 2;
  late DateTime _start =
      DateTime.tryParse(t?.startDate ?? '') ??
      DateTime.now().add(const Duration(days: 14));
  int _step = 0;
  String? _nameError, _amountError, _penaltyError;

  bool get _descriptionOnly => t != null && !t!.editable;

  @override
  void dispose() {
    for (final c in [_name, _description, _amount, _rules, _penalty]) {
      c.dispose();
    }
    super.dispose();
  }

  String get _startIso => _start.toIso8601String().substring(0, 10);

  int? get _penaltyValue {
    switch (_penaltyType) {
      case 'fixed':
        return parseAmount(_penalty.text);
      case 'percent':
        final v = double.tryParse(_penalty.text.replaceAll(',', '.'));
        // Points de base : un entier, pour ne jamais stocker de flottant.
        return v == null || v <= 0 || v > 50 ? null : (v * 100).round();
      default:
        return 0;
    }
  }

  bool _validate(int step) {
    final amount = parseAmount(_amount.text);
    final penalty = _penaltyValue;
    setState(() {
      if (step == 0)
        _nameError = _name.text.trim().length < 3 ? S.minChars(3) : null;
      if (step == 1)
        _amountError = amount == null || amount < 500 ? S.minAmount : null;
      if (step == 2) {
        _penaltyError =
            penalty == null ||
                (_penaltyType == 'fixed' && penalty > (amount ?? 0))
            ? S.invalidPenalty
            : null;
      }
    });
    return switch (step) {
      0 => _nameError == null,
      1 => _amountError == null,
      _ => _penaltyError == null,
    };
  }

  Future<void> _save() async {
    if (!_descriptionOnly) {
      for (var s = 0; s < 3; s++) {
        if (!_validate(s)) {
          setState(() => _step = s);
          return;
        }
      }
    }
    final draft = TontineDraft(
      name: _name.text.trim(),
      description: _description.text.trim(),
      category: _category,
      visibility: _visibility,
      amount: parseAmount(_amount.text) ?? 0,
      frequency: _frequency,
      maxMembers: _members,
      startDate: _startIso,
      rules: _rules.text.trim(),
      penaltyType: _penaltyType,
      penaltyValue: _penaltyValue ?? 0,
      graceDays: _grace,
      allocationMethod: _method,
    );
    final repo = ref.read(tontineRepoProvider);
    final router = GoRouter.of(context);
    if (t == null) {
      final created = await repo.create(draft);
      refreshAll(ref);
      router.pushReplacement('/t/${created.id}');
    } else {
      await repo.update(t!.id, draft);
      refreshAll(ref, t!.id);
      router.pop();
    }
  }

  @override
  Widget build(BuildContext context) => Scaffold(
    appBar: AppBar(title: Text(t == null ? S.createTontine : S.edit)),
    body: SafeArea(
      child: PageBody(
        children: _descriptionOnly
            ? [
                const Notice(S.onlyDescription),
                const SizedBox(height: Space.m),
                _descriptionField(),
                const SizedBox(height: Space.l),
                AppButton(S.save, onPressed: _save),
              ]
            : [
                Text(S.stepOf(_step + 1, 3), style: Typo.label),
                Text(
                  [S.identity, S.money, S.ruleStep][_step],
                  style: Typo.title,
                ),
                const SizedBox(height: Space.xs),
                LinearProgressIndicator(
                  value: (_step + 1) / 3,
                  backgroundColor: Palette.line,
                  color: Palette.gold,
                ),
                ...switch (_step) {
                  0 => _identity(),
                  1 => _money(),
                  _ => _rulesStep(),
                },
                const SizedBox(height: Space.l),
                if (_step < 2)
                  AppButton(
                    S.continueLabel,
                    onPressed: () async {
                      if (_validate(_step)) setState(() => _step++);
                    },
                  )
                else
                  AppButton(
                    t == null ? S.createDraft : S.save,
                    onPressed: _save,
                  ),
                if (_step > 0) ...[
                  const SizedBox(height: Space.xs),
                  AppButton(
                    S.back,
                    kind: ButtonKind.quiet,
                    onPressed: () async => setState(() => _step--),
                  ),
                ],
              ],
      ),
    ),
  );

  Widget _descriptionField() => TextField(
    controller: _description,
    minLines: 2,
    maxLines: 5,
    maxLength: 1000,
    textCapitalization: TextCapitalization.sentences,
    decoration: const InputDecoration(
      labelText: S.description,
      alignLabelWithHint: true,
    ),
  );

  List<Widget> _identity() => [
    const SizedBox(height: Space.m),
    TextField(
      controller: _name,
      maxLength: 80,
      textCapitalization: TextCapitalization.sentences,
      decoration: InputDecoration(labelText: S.name, errorText: _nameError),
    ),
    _descriptionField(),
    const FieldLabel(S.category),
    ChoicePills<String>(
      options: categories,
      value: _category,
      onChanged: (v) => setState(() => _category = v),
    ),
    const FieldLabel(S.visibility),
    ChoicePills<String>(
      options: const {'private': S.private, 'public': S.public},
      value: _visibility,
      onChanged: (v) => setState(() => _visibility = v),
    ),
    const SizedBox(height: Space.xxs),
    Text(
      _visibility == 'private' ? S.privateHint : S.publicHint,
      style: Typo.muted,
    ),
  ];

  List<Widget> _money() => [
    const SizedBox(height: Space.m),
    TextField(
      controller: _amount,
      keyboardType: TextInputType.number,
      inputFormatters: [
        FilteringTextInputFormatter.allow(RegExp(r'[0-9 ]')),
        LengthLimitingTextInputFormatter(10),
      ],
      decoration: InputDecoration(
        labelText: S.contributionPerRound,
        suffixText: 'F CFA',
        errorText: _amountError,
      ),
      onChanged: (_) => setState(() {}),
    ),
    const FieldLabel(S.frequency),
    ChoicePills<String>(
      options: frequencies,
      value: _frequency,
      onChanged: (v) => setState(() => _frequency = v),
    ),
    _Stepper(S.places, _members, 2, 50, (v) => setState(() => _members = v)),
    const SizedBox(height: Space.s),
    Panel(
      color: Palette.mint,
      outlined: false,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Figure(
            S.potPerRound,
            amount: (parseAmount(_amount.text) ?? 0) * _members,
          ),
          Text(S.durationOf(_members, _frequency), style: Typo.muted),
        ],
      ),
    ),
    const FieldLabel(S.startDate),
    AppButton(
      formatDate(_startIso),
      kind: ButtonKind.secondary,
      icon: Icons.event_rounded,
      onPressed: () async {
        final today = DateUtils.dateOnly(DateTime.now());
        final picked = await showDatePicker(
          context: context,
          initialDate: _start.isBefore(today) ? today : _start,
          firstDate: today,
          lastDate: today.add(const Duration(days: 365)),
        );
        if (picked != null && mounted) setState(() => _start = picked);
      },
    ),
  ];

  List<Widget> _rulesStep() => [
    const FieldLabel(S.allocation),
    ChoicePills<String>(
      options: allocationMethods,
      value: _method,
      onChanged: (v) => setState(() => _method = v),
    ),
    const FieldLabel(S.penalty),
    ChoicePills<String>(
      options: penaltyTypes,
      value: _penaltyType,
      onChanged: (v) => setState(() => _penaltyType = v),
    ),
    if (_penaltyType != 'none') ...[
      const SizedBox(height: Space.s),
      TextField(
        controller: _penalty,
        keyboardType: const TextInputType.numberWithOptions(decimal: true),
        decoration: InputDecoration(
          labelText: S.penaltyValue,
          suffixText: _penaltyType == 'percent' ? '%' : 'F CFA',
          errorText: _penaltyError,
        ),
      ),
    ],
    _Stepper(S.graceDays, _grace, 0, 30, (v) => setState(() => _grace = v)),
    const SizedBox(height: Space.s),
    TextField(
      controller: _rules,
      minLines: 3,
      maxLines: 8,
      maxLength: 4000,
      textCapitalization: TextCapitalization.sentences,
      decoration: const InputDecoration(
        labelText: S.rulesOptional,
        alignLabelWithHint: true,
      ),
    ),
  ];
}

class _Stepper extends StatelessWidget {
  const _Stepper(this.label, this.value, this.min, this.max, this.onChanged);
  final String label;
  final int value, min, max;
  final ValueChanged<int> onChanged;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.only(top: Space.m),
    child: Row(
      children: [
        Expanded(child: Text(label, style: Typo.strong)),
        IconButton.outlined(
          tooltip: S.decrease(label),
          onPressed: value > min ? () => onChanged(value - 1) : null,
          icon: const Icon(Icons.remove_rounded),
        ),
        SizedBox(
          width: 48,
          child: Text(
            '$value',
            style: Typo.section,
            textAlign: TextAlign.center,
          ),
        ),
        IconButton.outlined(
          tooltip: S.increase(label),
          onPressed: value < max ? () => onChanged(value + 1) : null,
          icon: const Icon(Icons.add_rounded),
        ),
      ],
    ),
  );
}
