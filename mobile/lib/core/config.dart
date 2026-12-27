/// Configuration fournie à la compilation (`--dart-define`). Aucun secret ici :
/// tout ce qui est embarqué dans l'application est public.
abstract final class Config {
  static const apiBaseUrl = String.fromEnvironment(
    'API_BASE_URL',
    // Adresse de la machine hôte vue depuis l'émulateur Android.
    defaultValue: 'http://10.0.2.2:8080',
  );
}
