/// Contrôles de saisie. Le serveur reste seul juge : ceci évite
/// seulement des allers-retours réseau inutiles.
library;

const _prefixes = ['70', '71', '75', '76', '77', '78'];

/// Numéro au format +221XXXXXXXXX, ou `null` s'il n'est pas sénégalais.
String? normalizePhone(String raw) {
  var s = raw.replaceAll(RegExp(r'[\s\-.()]'), '');
  if (s.startsWith('+221')) {
    s = s.substring(4);
  } else if (s.startsWith('00221')) {
    s = s.substring(5);
  }
  final ok = RegExp(r'^\d{9}$').hasMatch(s) && _prefixes.any(s.startsWith);
  return ok ? '+221$s' : null;
}

String? phoneError(String raw) => normalizePhone(raw) == null
    ? 'Numéro sénégalais invalide (exemple : 77 123 45 67).'
    : null;

String? pinError(String pin) {
  if (!RegExp(r'^\d{6}$').hasMatch(pin))
    return 'Le code secret comporte 6 chiffres.';
  final d = pin.codeUnits;
  final same = d.every((c) => c == d.first);
  var up = true, down = true;
  for (var i = 1; i < d.length; i++) {
    up = up && d[i] == d[i - 1] + 1;
    down = down && d[i] == d[i - 1] - 1;
  }
  return same || up || down ? 'Ce code est trop facile à deviner.' : null;
}

/// Montant saisi (« 25 000 ») en entier de francs CFA.
int? parseAmount(String raw) {
  final s = raw.replaceAll(RegExp(r'\s'), '');
  return RegExp(r'^\d{1,9}$').hasMatch(s) ? int.parse(s) : null;
}

/// Jeton d'une invitation, qu'on colle le lien complet ou le code seul.
String? invitationToken(String raw) {
  var s = raw.trim();
  final i = s.lastIndexOf('/i/');
  if (i >= 0) s = s.substring(i + 3);
  s = s.split(RegExp(r'[?#\s]')).first;
  return RegExp(r'^[A-Za-z0-9_\-]{8,128}$').hasMatch(s) ? s : null;
}
