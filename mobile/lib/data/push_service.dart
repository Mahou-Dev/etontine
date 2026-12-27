import 'api_client.dart';

/// Point de branchement des notifications push.
///
/// Aucun projet Firebase n'est fourni avec ce dépôt : l'implémentation active
/// ne fait rien, et les rappels sont consultables dans l'application.
/// Voir docs/CONFIGURATION.md pour brancher Firebase Cloud Messaging.
abstract interface class PushService {
  Future<void> register(ApiClient api);
}

class NoopPushService implements PushService {
  const NoopPushService();

  @override
  Future<void> register(ApiClient api) async {}
}
