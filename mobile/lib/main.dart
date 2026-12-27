import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import 'core/config.dart';
import 'core/design/theme.dart';
import 'core/strings.dart';
import 'presentation/router.dart';

void main() {
  WidgetsFlutterBinding.ensureInitialized();
  LicenseRegistry.addLicense(() async* {
    for (final name in ['Bricolage', 'Figtree']) {
      yield LicenseEntryWithLineBreaks([
        name,
      ], await rootBundle.loadString('assets/fonts/OFL-$name.txt'));
    }
  });
  // Une version distribuée ne doit jamais parler à l'API en clair.
  if (kReleaseMode && !Config.apiBaseUrl.startsWith('https://')) {
    runApp(
      const MaterialApp(
        home: Scaffold(body: Center(child: Text(S.insecureConfig))),
      ),
    );
    return;
  }
  // Les reprises sont décidées par l'utilisateur, pas en tâche de fond.
  runApp(ProviderScope(retry: (_, _) => null, child: const EtontineApp()));
}

class EtontineApp extends ConsumerWidget {
  const EtontineApp({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) => MaterialApp.router(
    title: S.appName,
    debugShowCheckedModeBanner: false,
    theme: buildTheme(),
    locale: const Locale('fr', 'SN'),
    supportedLocales: const [Locale('fr', 'SN'), Locale('fr')],
    localizationsDelegates: GlobalMaterialLocalizations.delegates,
    routerConfig: ref.watch(routerProvider),
  );
}
