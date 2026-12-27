/// Formatage français, sans dépendance : montants XOF et dates.
library;

const _nbsp = '\u00a0';

/// Les montants sont des entiers en francs CFA : aucun flottant.
String formatAmount(int amount) {
  final digits = amount.abs().toString();
  final out = StringBuffer(amount < 0 ? '−' : '');
  for (var i = 0; i < digits.length; i++) {
    if (i > 0 && (digits.length - i) % 3 == 0) out.write(_nbsp);
    out.write(digits[i]);
  }
  return out.toString();
}

String formatXof(int amount) => '${formatAmount(amount)}${_nbsp}F${_nbsp}CFA';

const _months = [
  'janvier', 'février', 'mars', 'avril', 'mai', 'juin', //
  'juillet', 'août', 'septembre', 'octobre', 'novembre', 'décembre',
];

String _day(int d) => d == 1 ? '1er' : '$d';

/// Date calendaire (« 2026-12-05 »), sans conversion de fuseau.
String formatDate(String iso) {
  final d = DateTime.tryParse(iso);
  if (d == null) return iso;
  return '${_day(d.day)} ${_months[d.month - 1]} ${d.year}';
}

/// Horodatage serveur (UTC) affiché à l'heure de l'appareil.
String formatDateTime(String iso) {
  final d = DateTime.tryParse(iso)?.toLocal();
  if (d == null) return iso;
  String two(int n) => n.toString().padLeft(2, '0');
  return '${_day(d.day)} ${_months[d.month - 1]} ${d.year} à ${two(d.hour)}:${two(d.minute)}';
}

/// « aujourd'hui », « demain », « dans 3 jours », « 2 jours de retard ».
String relativeDue(String iso, {DateTime? now}) {
  final d = DateTime.tryParse(iso);
  if (d == null) return iso;
  final n = now ?? DateTime.now();
  final days = DateTime.utc(
    d.year,
    d.month,
    d.day,
  ).difference(DateTime.utc(n.year, n.month, n.day)).inDays;
  if (days == 0) return "aujourd'hui";
  if (days == 1) return 'demain';
  if (days > 1) return 'dans $days jours';
  return days == -1 ? "en retard d'un jour" : 'en retard de ${-days} jours';
}
