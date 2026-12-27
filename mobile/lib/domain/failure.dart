/// Erreur présentable à l'utilisateur.
class Failure implements Exception {
  const Failure(this.code, this.message);
  const Failure.network()
    : code = 'network',
      message = 'Connexion impossible. Vérifiez votre réseau puis réessayez.';

  final String code;
  final String message;

  bool get isNetwork => code == 'network';

  @override
  String toString() => message;
}
