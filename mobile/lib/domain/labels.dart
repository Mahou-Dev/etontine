/// Libellés français des codes renvoyés par l'API.
library;

enum Tone { neutral, info, success, warning, danger }

typedef Status = ({String label, Tone tone});

Status tontineStatus(String s) => switch (s) {
  'draft' => (label: 'Brouillon', tone: Tone.neutral),
  'pending' => (label: 'Adhésions ouvertes', tone: Tone.info),
  'active' => (label: 'En cours', tone: Tone.success),
  'suspended' => (label: 'Suspendue', tone: Tone.warning),
  'closed' => (label: 'Terminée', tone: Tone.neutral),
  'cancelled' => (label: 'Annulée', tone: Tone.danger),
  _ => (label: s, tone: Tone.neutral),
};

Status memberStatus(String s) => switch (s) {
  'pending' => (label: 'En attente', tone: Tone.warning),
  'active' => (label: 'Membre', tone: Tone.success),
  'rejected' => (label: 'Refusé', tone: Tone.danger),
  'left' => (label: 'Parti', tone: Tone.neutral),
  'removed' => (label: 'Retiré', tone: Tone.neutral),
  _ => (label: s, tone: Tone.neutral),
};

Status cycleStatus(String s) => switch (s) {
  'collecting' => (label: 'Collecte', tone: Tone.info),
  'funded' => (label: 'Complet', tone: Tone.success),
  'released' => (label: 'Versement en cours', tone: Tone.warning),
  'paid' => (label: 'Versé', tone: Tone.success),
  _ => (label: s, tone: Tone.neutral),
};

Status paymentStatus(String s) => switch (s) {
  'pending' => (label: 'En attente de confirmation', tone: Tone.warning),
  'succeeded' => (label: 'Confirmé', tone: Tone.success),
  'failed' => (label: 'Échoué', tone: Tone.danger),
  'expired' => (label: 'Expiré', tone: Tone.neutral),
  'refunded' => (label: 'Remboursé', tone: Tone.info),
  'review' => (label: 'En vérification', tone: Tone.warning),
  _ => (label: s, tone: Tone.neutral),
};

Status disputeStatus(String s) => switch (s) {
  'open' => (label: 'Ouvert', tone: Tone.warning),
  'mediation' => (label: 'Médiation', tone: Tone.info),
  'arbitration' => (label: 'Arbitrage', tone: Tone.info),
  'resolved' => (label: 'Résolu', tone: Tone.success),
  'rejected' => (label: 'Rejeté', tone: Tone.neutral),
  _ => (label: s, tone: Tone.neutral),
};

const categories = {
  'famille': 'Famille',
  'association': 'Association',
  'professionnel': 'Professionnel',
  'communaute': 'Communauté',
};
const frequencies = {
  'weekly': 'Chaque semaine',
  'biweekly': 'Toutes les deux semaines',
  'monthly': 'Chaque mois',
};
const allocationMethods = {
  'draw': 'Tirage au sort',
  'manual': "Ordre fixé par l'organisateur",
  'seniority': "Ancienneté d'adhésion",
};
const penaltyTypes = {
  'none': 'Aucune pénalité',
  'fixed': 'Montant fixe',
  'percent': 'Pourcentage',
};
const disputeKinds = {
  'payment': 'Paiement',
  'beneficiary_order': 'Ordre des bénéficiaires',
  'rules': 'Règles',
  'behaviour': 'Comportement',
  'other': 'Autre',
};
const membershipEvents = {
  'requested': 'a demandé à rejoindre',
  'approved': 'a été accepté',
  'rejected': 'a été refusé',
  'removed': 'a été retiré',
  'left': 'a quitté la tontine',
};
const movementTypes = {
  'contribution': 'Cotisation',
  'release': 'Libération',
  'payout': 'Versement',
  'payout_reversal': 'Versement annulé',
  'refund': 'Remboursement',
};

String penaltyLabel(
  String type,
  int value,
  String Function(int) money,
) => switch (type) {
  'fixed' => money(value),
  // La valeur en pourcentage est exprimée en points de base.
  'percent' =>
    '${value % 100 == 0 ? value ~/ 100 : (value / 100).toStringAsFixed(2).replaceAll('.', ',')}\u00a0% de la cotisation',
  _ => 'Aucune pénalité',
};
