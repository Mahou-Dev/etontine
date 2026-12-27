import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:image_picker/image_picker.dart';

import '../../core/design/components.dart';
import '../../core/design/tokens.dart';
import '../../core/strings.dart';
import '../../domain/format.dart';
import '../../domain/labels.dart';
import '../../domain/models.dart';
import '../providers.dart';
import '../widgets.dart';

class DisputesScreen extends ConsumerWidget {
  const DisputesScreen({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) => Scaffold(
    appBar: AppBar(title: const Text(S.disputes)),
    body: AsyncView<List<Dispute>>(
      ref.watch(disputesProvider),
      onRetry: () => ref.invalidate(disputesProvider),
      builder: (items) => PageBody(
        onRefresh: () async {
          ref.invalidate(disputesProvider);
          await ref.read(disputesProvider.future);
        },
        children: [
          if (items.isEmpty)
            const EmptyState(
              icon: Icons.gavel_rounded,
              title: S.noDisputeTitle,
              message: S.noDisputeBody,
            ),
          for (final d in items) ...[
            ItemRow(
              title: d.title,
              subtitle:
                  '${d.tontineName} · ${disputeKinds[d.kind] ?? d.kind} · ${formatDateTime(d.createdAt)}',
              trailing: StatusBadge(disputeStatus(d.status)),
              onTap: () => context.push('/disputes/${d.id}'),
            ),
            const Divider(),
          ],
        ],
      ),
    ),
  );
}

class NewDisputeScreen extends ConsumerStatefulWidget {
  const NewDisputeScreen(this.tontineId, {super.key});
  final String tontineId;

  @override
  ConsumerState<NewDisputeScreen> createState() => _NewDisputeScreenState();
}

class _NewDisputeScreenState extends ConsumerState<NewDisputeScreen> {
  final _title = TextEditingController();
  final _description = TextEditingController();
  String _kind = 'payment';
  String? _titleError, _descriptionError;

  @override
  void dispose() {
    _title.dispose();
    _description.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => Scaffold(
    appBar: AppBar(title: const Text(S.openDispute)),
    body: PageBody(
      children: [
        const Notice(S.disputeBody),
        const FieldLabel(S.reason),
        ChoicePills<String>(
          options: disputeKinds,
          value: _kind,
          onChanged: (v) => setState(() => _kind = v),
        ),
        const SizedBox(height: Space.m),
        TextField(
          controller: _title,
          maxLength: 120,
          textCapitalization: TextCapitalization.sentences,
          decoration: InputDecoration(
            labelText: S.subject,
            errorText: _titleError,
          ),
        ),
        TextField(
          controller: _description,
          minLines: 4,
          maxLines: 10,
          maxLength: 4000,
          textCapitalization: TextCapitalization.sentences,
          decoration: InputDecoration(
            labelText: S.description,
            errorText: _descriptionError,
            alignLabelWithHint: true,
          ),
        ),
        const SizedBox(height: Space.m),
        AppButton(
          S.send,
          onPressed: () async {
            final title = _title.text.trim(),
                description = _description.text.trim();
            setState(() {
              _titleError = title.length < 3 ? S.minChars(3) : null;
              _descriptionError = description.length < 10
                  ? S.minChars(10)
                  : null;
            });
            if (_titleError != null || _descriptionError != null) return;
            final router = GoRouter.of(context);
            await ref
                .read(communityRepoProvider)
                .openDispute(
                  widget.tontineId,
                  kind: _kind,
                  title: title,
                  description: description,
                );
            ref.invalidate(disputesProvider);
            refreshAll(ref, widget.tontineId);
            router.pushReplacement('/disputes');
          },
        ),
      ],
    ),
  );
}

class DisputeScreen extends ConsumerWidget {
  const DisputeScreen(this.id, {super.key});
  final String id;

  void _reload(WidgetRef ref) {
    ref.invalidate(disputeProvider(id));
    ref.invalidate(disputesProvider);
  }

  @override
  Widget build(BuildContext context, WidgetRef ref) => Scaffold(
    appBar: AppBar(title: const Text(S.dispute)),
    body: AsyncView<DisputeDetail>(
      ref.watch(disputeProvider(id)),
      onRetry: () => _reload(ref),
      builder: (d) {
        final x = d.dispute;
        return PageBody(
          onRefresh: () async {
            _reload(ref);
            await ref.read(disputeProvider(id).future);
          },
          children: [
            StatusBadge(disputeStatus(x.status)),
            const SizedBox(height: Space.xs),
            Text(x.title, style: Typo.title),
            Text(
              '${x.tontineName} · ${disputeKinds[x.kind] ?? x.kind}',
              style: Typo.muted,
            ),
            Text(
              S.openedBy(x.openedByName, formatDateTime(x.createdAt)),
              style: Typo.muted,
            ),
            const SizedBox(height: Space.s),
            Text(x.description, style: Typo.body),
            if (x.decision != null) ...[
              const SizedBox(height: Space.m),
              Panel(
                color: Palette.mint,
                outlined: false,
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    const Text(S.decision, style: Typo.label),
                    Text(x.decision!, style: Typo.body),
                  ],
                ),
              ),
            ],
            const SectionTitle(S.evidence),
            if (d.evidence.isEmpty) const Text(S.noEvidence, style: Typo.muted),
            for (final e in d.evidence)
              ItemRow(
                leading: Icon(
                  e.contentType == 'application/pdf'
                      ? Icons.picture_as_pdf_outlined
                      : Icons.image_outlined,
                ),
                title: e.filename,
                subtitle:
                    '${(e.sizeBytes / 1024).ceil()} Ko · SHA-256 ${e.sha256.substring(0, 12)}…',
                onTap: e.contentType == 'application/pdf'
                    ? null
                    : () => _show(context, ref, e),
              ),
            if (d.actions.contains('evidence')) ...[
              const SizedBox(height: Space.xs),
              AppButton(
                S.addPhoto,
                kind: ButtonKind.secondary,
                icon: Icons.add_photo_alternate_outlined,
                onPressed: () => _attach(context, ref),
              ),
            ],
            const SectionTitle(S.exchanges),
            if (d.messages.isEmpty) const Text(S.noMessage, style: Typo.muted),
            for (final m in d.messages)
              Padding(
                padding: const EdgeInsets.only(bottom: Space.s),
                child: Panel(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(
                        '${m.author} · ${formatDateTime(m.createdAt)}',
                        style: Typo.label,
                      ),
                      Text(m.body, style: Typo.body),
                    ],
                  ),
                ),
              ),
            for (final (action, label, kind) in [
              ('message', S.reply, ButtonKind.primary),
              ('mediate', S.askMediation, ButtonKind.secondary),
              ('escalate', S.escalate, ButtonKind.secondary),
              ('take', S.takeCase, ButtonKind.primary),
              ('decide', S.decide, ButtonKind.primary),
            ])
              if (d.actions.contains(action))
                Padding(
                  padding: const EdgeInsets.only(top: Space.xs),
                  child: AppButton(
                    label,
                    kind: kind,
                    onPressed: () => _act(context, ref, action),
                  ),
                ),
          ],
        );
      },
    ),
  );

  Future<void> _act(BuildContext context, WidgetRef ref, String action) async {
    final repo = ref.read(communityRepoProvider);
    switch (action) {
      case 'message':
        final body = await askText(
          context,
          title: S.reply,
          label: S.message,
          action: S.send,
          maxLength: 2000,
        );
        if (body == null) return;
        await repo.sendMessage(id, body);
      case 'decide':
        final decision = await showSheet<(String, String, bool)>(
          context,
          (_) => const _DecisionForm(),
        );
        if (decision == null) return;
        await repo.decide(
          id,
          outcome: decision.$1,
          reason: decision.$2,
          faultConfirmed: decision.$3,
        );
      default:
        await repo.disputeAction(id, action);
    }
    _reload(ref);
  }

  Future<void> _attach(BuildContext context, WidgetRef ref) async {
    XFile? picked;
    try {
      // Redimensionnée avant envoi : économise les données mobiles.
      picked = await ImagePicker().pickImage(
        source: ImageSource.gallery,
        maxWidth: 1600,
        imageQuality: 75,
      );
    } on PlatformException {
      if (context.mounted) showError(context, S.cannotReadPhoto);
      return;
    }
    if (picked == null) return;
    final bytes = await picked.readAsBytes();
    await ref.read(communityRepoProvider).addEvidence(id, bytes);
    _reload(ref);
  }

  Future<void> _show(BuildContext context, WidgetRef ref, Evidence e) =>
      guarded(context, () async {
        final Uint8List bytes = await ref
            .read(communityRepoProvider)
            .evidence(id, e.id);
        if (!context.mounted) return;
        await showDialog<void>(
          context: context,
          builder: (ctx) => Dialog(
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                Flexible(
                  child: InteractiveViewer(
                    child: Image.memory(bytes, semanticLabel: e.filename),
                  ),
                ),
                TextButton(
                  onPressed: () => Navigator.pop(ctx),
                  child: const Text(S.close),
                ),
              ],
            ),
          ),
        );
      });
}

class _DecisionForm extends StatefulWidget {
  const _DecisionForm();

  @override
  State<_DecisionForm> createState() => _DecisionFormState();
}

class _DecisionFormState extends State<_DecisionForm> {
  final _reason = TextEditingController();
  String _outcome = 'resolved';
  bool _fault = false;
  String? _error;

  @override
  void dispose() {
    _reason.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => Column(
    mainAxisSize: MainAxisSize.min,
    crossAxisAlignment: CrossAxisAlignment.stretch,
    children: [
      const Text(S.decide, style: Typo.section),
      const SizedBox(height: Space.s),
      ChoicePills<String>(
        options: const {'resolved': S.upheld, 'rejected': S.dismissed},
        value: _outcome,
        onChanged: (v) => setState(() => _outcome = v),
      ),
      SwitchListTile(
        contentPadding: EdgeInsets.zero,
        title: const Text(S.faultConfirmed, style: Typo.body),
        value: _fault,
        onChanged: (v) => setState(() => _fault = v),
      ),
      TextField(
        controller: _reason,
        minLines: 3,
        maxLines: 8,
        maxLength: 2000,
        decoration: InputDecoration(
          labelText: S.motivation,
          errorText: _error,
          alignLabelWithHint: true,
        ),
      ),
      AppButton(
        S.recordDecision,
        onPressed: () async {
          final reason = _reason.text.trim();
          if (reason.length < 20) {
            setState(() => _error = S.minChars(20));
          } else {
            Navigator.pop(context, (_outcome, reason, _fault));
          }
        },
      ),
    ],
  );
}
