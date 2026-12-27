import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';

import '../../core/design/components.dart';
import '../../core/design/tokens.dart';
import '../../core/strings.dart';
import '../../data/api_client.dart';
import '../../domain/format.dart';
import '../../domain/models.dart';
import '../../domain/validators.dart';
import '../auth/auth_screens.dart';
import '../providers.dart';
import '../tontines/member_screens.dart';
import '../widgets.dart';

class ProfileScreen extends ConsumerWidget {
  const ProfileScreen({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final role = ref.watch(roleProvider);
    return CachedScreen<Profile>(
      title: S.tabProfile,
      value: ref.watch(profileProvider),
      onRetry: () async {
        ref.invalidate(profileProvider);
        await ref.read(profileProvider.future);
      },
      builder: (p, offline) => [
        Row(
          children: [
            Monogram(p.fullName, size: 64, highlight: true),
            const SizedBox(width: Space.m),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(p.fullName, style: Typo.section),
                  Text(p.phone, style: Typo.muted),
                  if (p.city != null) Text(p.city!, style: Typo.muted),
                  if (role == 'arbiter')
                    const Text(S.arbiter, style: Typo.label),
                  if (role == 'admin')
                    const Text(S.adminRole, style: Typo.label),
                ],
              ),
            ),
          ],
        ),
        const SizedBox(height: Space.l),
        ItemRow(
          leading: const Icon(Icons.edit_outlined),
          title: S.editProfile,
          onTap: () => context.push('/me/edit'),
        ),
        ItemRow(
          leading: const Icon(Icons.shield_outlined),
          title: S.reputation,
          onTap: () => context.push('/me/reputation'),
        ),
        ItemRow(
          leading: const Icon(Icons.gavel_rounded),
          title: S.disputes,
          onTap: () => context.push('/disputes'),
        ),
        ItemRow(
          leading: const Icon(Icons.devices_rounded),
          title: S.devices,
          onTap: () => context.push('/me/devices'),
        ),
        ItemRow(
          leading: const Icon(Icons.password_rounded),
          title: S.changePin,
          onTap: () => context.push('/me/pin'),
        ),
        ItemRow(
          leading: const Icon(Icons.description_outlined),
          title: S.licenses,
          onTap: () =>
              showLicensePage(context: context, applicationName: S.appName),
        ),
        const SizedBox(height: Space.l),
        AppButton(
          S.signOut,
          kind: ButtonKind.secondary,
          icon: Icons.logout_rounded,
          onPressed: () => ref.read(sessionProvider.notifier).signOut(),
        ),
        const SizedBox(height: Space.xs),
        AppButton(
          S.deactivate,
          kind: ButtonKind.danger,
          onPressed: offline
              ? null
              : () async {
                  final ok = await confirm(
                    context,
                    title: S.deactivate,
                    message: S.deactivateBody,
                    action: S.continueLabel,
                    destructive: true,
                  );
                  if (!ok || !context.mounted) return;
                  await showSheet<void>(
                    context,
                    (_) => const _DeactivateForm(),
                  );
                },
        ),
      ],
    );
  }
}

class _DeactivateForm extends ConsumerStatefulWidget {
  const _DeactivateForm();

  @override
  ConsumerState<_DeactivateForm> createState() => _DeactivateFormState();
}

class _DeactivateFormState extends ConsumerState<_DeactivateForm> {
  final _pin = TextEditingController();

  @override
  void dispose() {
    _pin.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => Column(
    crossAxisAlignment: CrossAxisAlignment.stretch,
    children: [
      const Text(S.deactivate, style: Typo.section),
      const SizedBox(height: Space.m),
      PinField(_pin, label: S.pin),
      const SizedBox(height: Space.m),
      AppButton(
        S.deactivate,
        kind: ButtonKind.danger,
        onPressed: () async {
          final session = ref.read(sessionProvider.notifier);
          await ref.read(authRepoProvider).deactivate(_pin.text);
          if (context.mounted) Navigator.pop(context);
          session.expired();
        },
      ),
    ],
  );
}

class EditProfileScreen extends ConsumerStatefulWidget {
  const EditProfileScreen({super.key});

  @override
  ConsumerState<EditProfileScreen> createState() => _EditProfileScreenState();
}

class _EditProfileScreenState extends ConsumerState<EditProfileScreen> {
  final _name = TextEditingController();
  final _city = TextEditingController();
  bool _filled = false;
  String? _error;

  @override
  void dispose() {
    _name.dispose();
    _city.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => Scaffold(
    appBar: AppBar(title: const Text(S.editProfile)),
    body: AsyncView<Cached<Profile>>(
      ref.watch(profileProvider),
      onRetry: () => ref.invalidate(profileProvider),
      builder: (cached) {
        if (!_filled) {
          _filled = true;
          _name.text = cached.value.fullName;
          _city.text = cached.value.city ?? '';
        }
        return PageBody(
          offlineSince: cached.staleSince,
          children: [
            TextField(
              controller: _name,
              textCapitalization: TextCapitalization.words,
              decoration: InputDecoration(
                labelText: S.fullName,
                errorText: _error,
              ),
            ),
            const SizedBox(height: Space.s),
            TextField(
              controller: _city,
              textCapitalization: TextCapitalization.words,
              decoration: const InputDecoration(labelText: S.cityOptional),
            ),
            const SizedBox(height: Space.l),
            AppButton(
              S.save,
              onPressed: () async {
                final name = _name.text.trim(), city = _city.text.trim();
                setState(
                  () => _error = name.length < 2 ? S.nameRequired : null,
                );
                if (_error != null) return;
                final router = GoRouter.of(context);
                await ref
                    .read(communityRepoProvider)
                    .updateProfile(name, city.isEmpty ? null : city);
                ref.invalidate(profileProvider);
                router.pop();
              },
            ),
          ],
        );
      },
    ),
  );
}

class ReputationScreen extends ConsumerWidget {
  const ReputationScreen({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) => Scaffold(
    appBar: AppBar(title: const Text(S.reputation)),
    body: AsyncView<Reputation>(
      ref.watch(reputationProvider),
      onRetry: () => ref.invalidate(reputationProvider),
      builder: (r) => PageBody(children: [Panel(child: ReputationView(r))]),
    ),
  );
}

class DevicesScreen extends ConsumerWidget {
  const DevicesScreen({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) => Scaffold(
    appBar: AppBar(title: const Text(S.devices)),
    body: AsyncView<List<DeviceSession>>(
      ref.watch(sessionsProvider),
      onRetry: () => ref.invalidate(sessionsProvider),
      builder: (sessions) => PageBody(
        children: [
          const Notice(S.devicesBody),
          for (final s in sessions)
            ItemRow(
              leading: const Icon(Icons.smartphone_rounded),
              title: s.deviceName,
              subtitle:
                  '${s.current ? '${S.thisDevice} · ' : ''}${S.lastUsed(formatDateTime(s.lastUsedAt))}',
              trailing: s.current
                  ? null
                  : IconButton(
                      tooltip: S.revoke,
                      icon: const Icon(
                        Icons.logout_rounded,
                        color: Palette.danger,
                      ),
                      onPressed: () async {
                        final ok = await confirm(
                          context,
                          title: S.revoke,
                          message: S.revokeBody,
                          action: S.revoke,
                          destructive: true,
                        );
                        if (!ok || !context.mounted) return;
                        await guarded(
                          context,
                          () => ref.read(authRepoProvider).revokeSession(s.id),
                        );
                        ref.invalidate(sessionsProvider);
                      },
                    ),
            ),
        ],
      ),
    ),
  );
}

class ChangePinScreen extends ConsumerStatefulWidget {
  const ChangePinScreen({super.key});

  @override
  ConsumerState<ChangePinScreen> createState() => _ChangePinScreenState();
}

class _ChangePinScreenState extends ConsumerState<ChangePinScreen> {
  final _current = TextEditingController();
  final _next = TextEditingController();
  String? _error;

  @override
  void dispose() {
    _current.dispose();
    _next.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => Scaffold(
    appBar: AppBar(title: const Text(S.changePin)),
    body: PageBody(
      children: [
        PinField(_current, label: S.currentPin),
        const SizedBox(height: Space.s),
        PinField(_next, label: S.newPin, error: _error),
        const SizedBox(height: Space.l),
        AppButton(
          S.savePin,
          onPressed: () async {
            setState(() => _error = pinError(_next.text));
            if (_error != null) return;
            final router = GoRouter.of(context);
            await ref
                .read(authRepoProvider)
                .changePin(_current.text, _next.text);
            if (context.mounted) showDone(context, S.pinChanged);
            router.pop();
          },
        ),
      ],
    ),
  );
}
