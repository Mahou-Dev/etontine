/// Composants réutilisables. Aucun écran ne redéfinit ses propres styles.
library;

import 'package:flutter/material.dart';

import '../../domain/failure.dart';
import '../../domain/format.dart';
import '../../domain/labels.dart';
import '../strings.dart';
import 'tokens.dart';

export '../../domain/labels.dart' show Status, Tone;

enum ButtonKind { primary, secondary, quiet, danger }

/// Bouton unique de l'application. Une action asynchrone affiche son
/// avancement, bloque le double appui et présente l'erreur éventuelle.
class AppButton extends StatefulWidget {
  const AppButton(
    this.label, {
    super.key,
    required this.onPressed,
    this.kind = ButtonKind.primary,
    this.icon,
    this.expand = true,
  });

  final String label;
  final Future<void> Function()? onPressed;
  final ButtonKind kind;
  final IconData? icon;
  final bool expand;

  @override
  State<AppButton> createState() => _AppButtonState();
}

class _AppButtonState extends State<AppButton> {
  bool _busy = false;
  // Affichée sous le bouton : un message éphémère serait masqué par les
  // feuilles modales.
  String? _error;

  @override
  void didUpdateWidget(AppButton oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.label != widget.label) _error = null;
  }

  Future<void> _press() async {
    if (_busy) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      await widget.onPressed!();
    } on Failure catch (f) {
      if (mounted) setState(() => _error = f.message);
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final (bg, fg, side) = switch (widget.kind) {
      ButtonKind.primary => (Palette.forest, Palette.white, BorderSide.none),
      ButtonKind.secondary => (
        Palette.white,
        Palette.forest,
        const BorderSide(color: Palette.line),
      ),
      ButtonKind.quiet => (Colors.transparent, Palette.forest, BorderSide.none),
      ButtonKind.danger => (
        Palette.dangerSoft,
        Palette.danger,
        BorderSide.none,
      ),
    };
    final enabled = widget.onPressed != null;
    final child = Row(
      mainAxisSize: widget.expand ? MainAxisSize.max : MainAxisSize.min,
      mainAxisAlignment: MainAxisAlignment.center,
      children: [
        if (_busy)
          Padding(
            padding: const EdgeInsets.only(right: Space.xs),
            child: SizedBox.square(
              dimension: 18,
              child: CircularProgressIndicator(strokeWidth: 2, color: fg),
            ),
          )
        else if (widget.icon != null)
          Padding(
            padding: const EdgeInsets.only(right: Space.xs),
            child: Icon(
              widget.icon,
              size: 20,
              color: enabled ? fg : Palette.inkMuted,
            ),
          ),
        Flexible(
          child: Text(widget.label, textAlign: TextAlign.center, maxLines: 2),
        ),
      ],
    );
    final button = Semantics(
      button: true,
      enabled: enabled && !_busy,
      child: TextButton(
        onPressed: enabled && !_busy ? _press : null,
        style: TextButton.styleFrom(
          backgroundColor: bg,
          foregroundColor: fg,
          disabledBackgroundColor: _busy ? bg : Palette.line,
          disabledForegroundColor: _busy ? fg : Palette.inkMuted,
          side: enabled ? side : BorderSide.none,
          minimumSize: const Size(48, 52),
          padding: const EdgeInsets.symmetric(
            horizontal: Space.m,
            vertical: Space.s,
          ),
          shape: const RoundedRectangleBorder(borderRadius: Radii.m),
          textStyle: Typo.strong,
        ),
        child: child,
      ),
    );
    final error = _error;
    if (error == null) return button;
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        button,
        const SizedBox(height: Space.xxs),
        Notice(error, tone: Tone.danger, icon: Icons.error_outline_rounded),
      ],
    );
  }
}

/// Surface de regroupement. `tone` distingue le bloc principal d'un écran.
class Panel extends StatelessWidget {
  const Panel({
    super.key,
    required this.child,
    this.color = Palette.white,
    this.padding = const EdgeInsets.all(Space.m),
    this.onTap,
    this.outlined = true,
  });
  final Widget child;
  final Color color;
  final EdgeInsets padding;
  final VoidCallback? onTap;
  final bool outlined;

  @override
  Widget build(BuildContext context) => Material(
    color: color,
    shape: RoundedRectangleBorder(
      borderRadius: Radii.l,
      side: outlined ? const BorderSide(color: Palette.line) : BorderSide.none,
    ),
    clipBehavior: Clip.antiAlias,
    child: InkWell(
      onTap: onTap,
      child: Padding(padding: padding, child: child),
    ),
  );
}

/// Ligne de liste : préféré aux cartes répétées.
class ItemRow extends StatelessWidget {
  const ItemRow({
    super.key,
    required this.title,
    this.subtitle,
    this.leading,
    this.trailing,
    this.onTap,
  });
  final String title;
  final String? subtitle;
  final Widget? leading, trailing;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) => InkWell(
    onTap: onTap,
    child: ConstrainedBox(
      constraints: const BoxConstraints(minHeight: 56),
      child: Padding(
        padding: const EdgeInsets.symmetric(vertical: Space.s),
        child: Row(
          children: [
            if (leading != null) ...[leading!, const SizedBox(width: Space.s)],
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(title, style: Typo.strong),
                  if (subtitle != null) Text(subtitle!, style: Typo.muted),
                ],
              ),
            ),
            if (trailing != null) ...[
              const SizedBox(width: Space.xs),
              trailing!,
            ],
            if (onTap != null && trailing == null)
              const Icon(Icons.chevron_right_rounded, color: Palette.inkMuted),
          ],
        ),
      ),
    ),
  );
}

/// Initiales dans un disque : remplace les photos de profil.
class Monogram extends StatelessWidget {
  const Monogram(
    this.name, {
    super.key,
    this.size = 40,
    this.highlight = false,
  });
  final String name;
  final double size;
  final bool highlight;

  @override
  Widget build(BuildContext context) => ExcludeSemantics(
    child: Container(
      width: size,
      height: size,
      alignment: Alignment.center,
      decoration: BoxDecoration(
        shape: BoxShape.circle,
        color: highlight ? Palette.gold : Palette.mint,
      ),
      child: Text(
        initials(name),
        textScaler: TextScaler.noScaling,
        style: Typo.strong.copyWith(
          fontSize: size * .36,
          color: highlight ? Palette.ink : Palette.forest,
        ),
      ),
    ),
  );
}

String initials(String name) {
  final parts = name.trim().split(RegExp(r'\s+')).where((p) => p.isNotEmpty);
  if (parts.isEmpty) return '?';
  final first = parts.first.characters.first;
  final last = parts.length > 1 ? parts.last.characters.first : '';
  return '$first$last'.toUpperCase();
}

/// Libellé de statut : couleur et texte, jamais la couleur seule.
class StatusBadge extends StatelessWidget {
  const StatusBadge(this.status, {super.key});
  final Status status;

  @override
  Widget build(BuildContext context) {
    final (bg, fg) = toneColors(status.tone);
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
      decoration: BoxDecoration(color: bg, borderRadius: Radii.pill),
      child: Text(status.label, style: Typo.label.copyWith(color: fg)),
    );
  }
}

(Color, Color) toneColors(Tone tone) => switch (tone) {
  Tone.neutral => (Palette.line, Palette.ink),
  Tone.info => (Palette.infoSoft, Palette.info),
  Tone.success => (Palette.successSoft, Palette.success),
  Tone.warning => (Palette.warningSoft, Palette.warning),
  Tone.danger => (Palette.dangerSoft, Palette.danger),
};

/// Bandeau d'information ou d'alerte.
class Notice extends StatelessWidget {
  const Notice(
    this.text, {
    super.key,
    this.tone = Tone.info,
    this.icon,
    this.action,
  });
  final String text;
  final Tone tone;
  final IconData? icon;
  final Widget? action;

  @override
  Widget build(BuildContext context) {
    final (bg, fg) = toneColors(tone);
    return Semantics(
      liveRegion: tone == Tone.danger || tone == Tone.warning,
      child: Container(
        width: double.infinity,
        padding: const EdgeInsets.all(Space.s),
        decoration: BoxDecoration(color: bg, borderRadius: Radii.m),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Icon(icon ?? Icons.info_outline_rounded, size: 20, color: fg),
                const SizedBox(width: Space.xs),
                Expanded(
                  child: Text(text, style: Typo.muted.copyWith(color: fg)),
                ),
              ],
            ),
            ?action,
          ],
        ),
      ),
    );
  }
}

class OfflineBanner extends StatelessWidget {
  const OfflineBanner(this.since, {super.key});
  final DateTime since;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.only(bottom: Space.m),
    child: Notice(
      S.offlineSince(formatDateTime(since.toIso8601String())),
      tone: Tone.warning,
      icon: Icons.cloud_off_rounded,
    ),
  );
}

/// Montant : entier en francs CFA, chiffres alignés, réduit plutôt que coupé.
class Money extends StatelessWidget {
  const Money(this.amount, {super.key, this.style = Typo.strong});
  final int amount;
  final TextStyle style;

  @override
  Widget build(BuildContext context) => FittedBox(
    fit: BoxFit.scaleDown,
    alignment: Alignment.centerLeft,
    child: Text(formatXof(amount), style: style, maxLines: 1),
  );
}

/// Étiquette au-dessus d'une valeur.
class Figure extends StatelessWidget {
  const Figure(
    this.label, {
    super.key,
    this.amount,
    this.value,
    this.color = Palette.ink,
  });
  final String label;
  final int? amount;
  final String? value;
  final Color color;

  @override
  Widget build(BuildContext context) => MergeSemantics(
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(
          label,
          style: Typo.label.copyWith(color: color.withValues(alpha: .75)),
        ),
        const SizedBox(height: Space.xxs),
        if (amount != null)
          Money(amount!, style: Typo.section.copyWith(color: color))
        else
          Text(value ?? '—', style: Typo.section.copyWith(color: color)),
      ],
    ),
  );
}

class KeyValue extends StatelessWidget {
  const KeyValue(this.label, this.value, {super.key});
  final String label, value;

  @override
  Widget build(BuildContext context) => MergeSemantics(
    child: Padding(
      padding: const EdgeInsets.symmetric(vertical: Space.xs),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Expanded(flex: 4, child: Text(label, style: Typo.muted)),
          const SizedBox(width: Space.s),
          Expanded(
            flex: 5,
            child: Text(value, style: Typo.strong, textAlign: TextAlign.end),
          ),
        ],
      ),
    ),
  );
}

class SectionTitle extends StatelessWidget {
  const SectionTitle(this.text, {super.key, this.action, this.onAction});
  final String text;
  final String? action;
  final VoidCallback? onAction;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.only(top: Space.l, bottom: Space.xs),
    child: Row(
      children: [
        Expanded(
          child: Semantics(
            header: true,
            child: Text(text, style: Typo.section),
          ),
        ),
        if (action != null)
          TextButton(onPressed: onAction, child: Text(action!)),
      ],
    ),
  );
}

class EmptyState extends StatelessWidget {
  const EmptyState({
    super.key,
    required this.icon,
    required this.title,
    required this.message,
    this.action,
  });
  final IconData icon;
  final String title, message;
  final Widget? action;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.symmetric(
      vertical: Space.xl,
      horizontal: Space.m,
    ),
    child: Column(
      children: [
        Container(
          width: 72,
          height: 72,
          decoration: const BoxDecoration(
            color: Palette.mint,
            shape: BoxShape.circle,
          ),
          child: Icon(icon, size: 32, color: Palette.forest),
        ),
        const SizedBox(height: Space.m),
        Text(title, style: Typo.section, textAlign: TextAlign.center),
        const SizedBox(height: Space.xs),
        Text(message, style: Typo.muted, textAlign: TextAlign.center),
        if (action != null) ...[const SizedBox(height: Space.m), action!],
      ],
    ),
  );
}

class ErrorState extends StatelessWidget {
  const ErrorState(this.error, {super.key, required this.onRetry});
  final Object error;
  final VoidCallback onRetry;

  @override
  Widget build(BuildContext context) {
    final f = error is Failure ? error as Failure : null;
    return EmptyState(
      icon: f?.isNetwork ?? false
          ? Icons.cloud_off_rounded
          : Icons.error_outline_rounded,
      title: f?.isNetwork ?? false ? S.offlineTitle : S.errorTitle,
      message: f?.message ?? S.unexpectedError,
      action: AppButton(
        S.retry,
        expand: false,
        onPressed: () async => onRetry(),
      ),
    );
  }
}

/// Silhouettes de chargement, sans animation.
class Skeleton extends StatelessWidget {
  const Skeleton({super.key, this.lines = 4});
  final int lines;

  @override
  Widget build(BuildContext context) => Semantics(
    label: S.loading,
    child: Padding(
      padding: const EdgeInsets.all(Space.page),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          for (var i = 0; i < lines; i++)
            Container(
              height: i == 0 ? 120 : 56,
              width: double.infinity,
              margin: const EdgeInsets.only(bottom: Space.s),
              decoration: const BoxDecoration(
                color: Color(0xFFEDEAE1),
                borderRadius: Radii.m,
              ),
            ),
        ],
      ),
    ),
  );
}

/// Choix exclusif sous forme de pastilles (cible tactile de 48 px).
class ChoicePills<T> extends StatelessWidget {
  const ChoicePills({
    super.key,
    required this.options,
    required this.value,
    required this.onChanged,
  });
  final Map<T, String> options;
  final T value;
  final ValueChanged<T> onChanged;

  @override
  Widget build(BuildContext context) => Wrap(
    spacing: Space.xs,
    children: [
      for (final e in options.entries)
        Semantics(
          selected: e.key == value,
          button: true,
          child: TextButton(
            onPressed: () => onChanged(e.key),
            style: TextButton.styleFrom(
              minimumSize: const Size(48, 48),
              backgroundColor: e.key == value ? Palette.forest : Palette.white,
              foregroundColor: e.key == value ? Palette.white : Palette.ink,
              side: BorderSide(
                color: e.key == value ? Palette.forest : Palette.line,
              ),
              shape: const StadiumBorder(),
              textStyle: Typo.strong.copyWith(fontSize: 14),
            ),
            child: Text(e.value),
          ),
        ),
    ],
  );
}

/// Étiquette d'un groupe de saisie.
class FieldLabel extends StatelessWidget {
  const FieldLabel(this.text, {super.key});
  final String text;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.only(top: Space.m, bottom: Space.xs),
    child: Text(text, style: Typo.strong),
  );
}

void showError(BuildContext context, String message) =>
    _snack(context, message, Icons.error_outline_rounded);

void showDone(BuildContext context, String message) =>
    _snack(context, message, Icons.check_circle_outline_rounded);

void _snack(BuildContext context, String message, IconData icon) {
  ScaffoldMessenger.of(context)
    ..hideCurrentSnackBar()
    ..showSnackBar(
      SnackBar(
        content: Row(
          children: [
            Icon(icon, color: Palette.gold, size: 20),
            const SizedBox(width: Space.s),
            Expanded(child: Text(message)),
          ],
        ),
      ),
    );
}

/// Confirmation avant une action qui engage.
Future<bool> confirm(
  BuildContext context, {
  required String title,
  required String message,
  required String action,
  bool destructive = false,
}) async {
  final ok = await showDialog<bool>(
    context: context,
    builder: (ctx) => AlertDialog(
      title: Text(title),
      content: SingleChildScrollView(child: Text(message)),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(ctx, false),
          child: const Text(S.cancel),
        ),
        TextButton(
          onPressed: () => Navigator.pop(ctx, true),
          style: TextButton.styleFrom(
            foregroundColor: destructive ? Palette.danger : Palette.forest,
          ),
          child: Text(
            action,
            style: Typo.strong.copyWith(
              color: destructive ? Palette.danger : Palette.forest,
            ),
          ),
        ),
      ],
    ),
  );
  return ok ?? false;
}

/// Feuille modale qui reste visible au-dessus du clavier.
Future<T?> showSheet<T>(BuildContext context, WidgetBuilder builder) =>
    showModalBottomSheet<T>(
      context: context,
      isScrollControlled: true,
      useSafeArea: true,
      builder: (ctx) => Padding(
        padding: EdgeInsets.only(bottom: MediaQuery.viewInsetsOf(ctx).bottom),
        child: SingleChildScrollView(
          padding: const EdgeInsets.fromLTRB(
            Space.page,
            0,
            Space.page,
            Space.l,
          ),
          child: builder(ctx),
        ),
      ),
    );

/// Saisie d'un texte libre (signalement, message, motif).
Future<String?> askText(
  BuildContext context, {
  required String title,
  required String label,
  required String action,
  int minLength = 1,
  int maxLength = 1000,
}) => showSheet<String>(
  context,
  (ctx) => _AskText(title, label, action, minLength, maxLength),
);

class _AskText extends StatefulWidget {
  const _AskText(
    this.title,
    this.label,
    this.action,
    this.minLength,
    this.maxLength,
  );
  final String title, label, action;
  final int minLength, maxLength;

  @override
  State<_AskText> createState() => _AskTextState();
}

class _AskTextState extends State<_AskText> {
  final _text = TextEditingController();
  String? _error;

  @override
  void dispose() {
    _text.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => Column(
    mainAxisSize: MainAxisSize.min,
    crossAxisAlignment: CrossAxisAlignment.start,
    children: [
      Text(widget.title, style: Typo.section),
      const SizedBox(height: Space.m),
      TextField(
        controller: _text,
        autofocus: true,
        minLines: 3,
        maxLines: 6,
        maxLength: widget.maxLength,
        textCapitalization: TextCapitalization.sentences,
        decoration: InputDecoration(
          labelText: widget.label,
          errorText: _error,
          alignLabelWithHint: true,
        ),
      ),
      const SizedBox(height: Space.s),
      AppButton(
        widget.action,
        onPressed: () async {
          final value = _text.text.trim();
          if (value.length < widget.minLength) {
            setState(() => _error = S.minChars(widget.minLength));
          } else {
            Navigator.pop(context, value);
          }
        },
      ),
    ],
  );
}
