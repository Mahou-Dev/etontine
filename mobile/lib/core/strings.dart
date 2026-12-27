/// Tous les textes de l'interface, au même endroit pour la traduction future.
library;

String _s(int n) => n > 1 ? 's' : '';

abstract final class S {
  // Marque
  static const appName = 'E-Tontine Sénégal';
  static const signature = "L'épargne collective, en toute confiance.";
  static const welcomeBody =
      'Cotisez en cercle, suivez chaque franc et sachez à qui revient le tour.';
  static const rondeIllustration =
      'Illustration : un cercle de membres qui cotisent à tour de rôle';
  static const insecureConfig =
      "Configuration invalide : l'adresse du serveur doit être en HTTPS.";

  // Actions communes
  static const accept = "J'accepte";
  static const back = 'Retour';
  static const cancel = 'Annuler';
  static const close = 'Fermer';
  static const continueLabel = 'Continuer';
  static const copy = 'Copier le lien';
  static const copied = 'Lien copié.';
  static const create = 'Créer';
  static const edit = 'Modifier';
  static const loadMore = 'Voir plus';
  static const loading = 'Chargement';
  static const remove = 'Retirer';
  static const retry = 'Réessayer';
  static const save = 'Enregistrer';
  static const send = 'Envoyer';
  static const share = 'Partager';
  static const all = 'Tous';
  static const seeAll = 'Tout voir';
  static String minChars(int n) => 'Au moins $n caractères.';
  static String by(String name) => 'par $name';
  static String days(int n) => '$n jour${_s(n)}';
  static String decrease(String what) => 'Diminuer : $what';
  static String increase(String what) => 'Augmenter : $what';

  // États
  static const errorTitle = "Quelque chose s'est mal passé";
  static const unexpectedError = 'Une erreur inattendue est survenue.';
  static const offlineTitle = 'Pas de connexion';
  static String offlineSince(String when) =>
      'Hors ligne : données du $when, à titre indicatif. Les paiements et les décisions nécessitent une connexion.';

  // Connexion
  static const createAccount = 'Créer un compte';
  static const signIn = 'Se connecter';
  static const signOut = 'Se déconnecter';
  static const phone = 'Numéro de téléphone';
  static const pin = 'Code secret (6 chiffres)';
  static const choosePin = 'Choisissez un code secret';
  static const confirmPin = 'Confirmez le code secret';
  static const newPin = 'Nouveau code secret';
  static const currentPin = 'Code secret actuel';
  static const pinMismatch = 'Les deux codes sont différents.';
  static const pinAdvice =
      'Ne communiquez jamais ce code, ni le code reçu par SMS, à qui que ce soit.';
  static const pinChanged = 'Code secret modifié.';
  static const forgotPin = "J'ai oublié mon code";
  static const recoverTitle = "Retrouver l'accès";
  static const recoverAdvice =
      'Tous les appareils connectés à ce compte seront déconnectés.';
  static const savePin = 'Enregistrer le code';
  static const newDevice = 'Nouvel appareil';
  static const newDeviceBody =
      'Pour protéger votre compte, confirmez cet appareil avec un code reçu par SMS.';
  static const otpCode = 'Code à 6 chiffres';
  static const verify = 'Vérifier';
  static const verification = 'Vérification';
  static const resendCode = 'Renvoyer un code';
  static const yourNumber = 'Votre numéro';
  static const yourProfile = 'Votre profil';
  static const changeNumber = 'Changer de numéro';
  static const fullName = 'Prénom et nom';
  static const cityOptional = 'Ville (facultatif)';
  static const nameRequired = 'Indiquez votre nom.';
  static String otpSentTo(String phone) =>
      'Saisissez le code envoyé au $phone.';
  static String devCode(String code) =>
      "Environnement de développement : aucun SMS n'est envoyé. Code : $code";
  static String stepOf(int i, int n) => 'Étape $i sur $n';

  // Navigation
  static const tabHome = 'Accueil';
  static const tabTontines = 'Tontines';
  static const tabWallet = 'Portefeuille';
  static const tabProfile = 'Profil';

  // Accueil
  static const notifications = 'Notifications';
  static const nextContribution = 'Prochaine cotisation';
  static const lateContribution = 'Cotisation en retard';
  static const payNow = 'Cotiser maintenant';
  static const upToDate = 'Vous êtes à jour';
  static const upToDateBody = 'Aucune cotisation à régler pour le moment.';
  static const seeContributions = 'Voir les cotisations';
  static const contributions = 'Cotisations';
  static const explore = 'Explorer';
  static const join = 'Rejoindre';
  static const totalContributed = 'Total cotisé';
  static const activeTontines = 'Tontines en cours';
  static const myCircles = 'Mes tontines';
  static const expectedNotGuaranteed =
      'Montant attendu, selon les cotisations réellement versées.';
  static String hello(String? name) =>
      name == null ? 'Bonjour' : 'Bonjour, $name';
  static String overdue(int n) => '$n cotisation${_s(n)} en retard.';
  static String yourTurn(String date) => 'Votre tour : le $date';
  static String round(int n) => 'Tour $n';

  // Tontines
  static const tontine = 'Tontine';
  static const createTontine = 'Créer une tontine';
  static const createDraft = 'Créer le brouillon';
  static const noTontineTitle = 'Votre premier cercle';
  static const noTontineBody =
      'Créez une tontine avec vos proches, ou rejoignez-en une avec un lien.';
  static const identity = 'Identité';
  static const money = 'Cotisation';
  static const ruleStep = 'Règles';
  static const name = 'Nom de la tontine';
  static const description = 'Description';
  static const category = 'Catégorie';
  static const visibility = 'Visibilité';
  static const private = 'Privée';
  static const public = 'Publique';
  static const privateHint = 'Accessible uniquement avec votre lien.';
  static const publicHint =
      'Visible dans « Explorer » ; vous validez chaque demande.';
  static const contributionPerRound = 'Cotisation par tour';
  static const minAmount = 'Montant minimum : 500 F CFA.';
  static const frequency = 'Fréquence';
  static const weekly = 'Semaine';
  static const biweekly = 'Quinzaine';
  static const monthly = 'Mois';
  static const places = 'Nombre de places';
  static const potPerRound = 'Cagnotte par tour (si complet)';
  static const startDate = 'Date de la première échéance';
  static const allocation = 'Attribution des tours';
  static const penalty = 'Pénalité de retard';
  static const penaltyValue = 'Valeur de la pénalité';
  static const invalidPenalty =
      'Pénalité invalide (au plus la cotisation, ou 50 %).';
  static const graceDays = 'Jours de tolérance';
  static const rules = 'Règles du groupe';
  static const rulesOptional = 'Règles du groupe (facultatif)';
  static const onlyDescription =
      'La tontine a démarré : seule la description peut encore changer.';
  static const editDescription = 'Modifier la description';
  static const terms = 'Conditions';
  static const contribution = 'Cotisation';
  static const members = 'Membres';
  static const duration = 'Durée';
  static String seats(int n, int max) => '$n membre${_s(n)} sur $max';
  static String durationOf(int rounds, String frequency) {
    final unit = switch (frequency) {
      'weekly' => 'semaine${_s(rounds)}',
      'biweekly' => 'quinzaine${_s(rounds)}',
      _ => 'mois',
    };
    return '$rounds tours, soit $rounds $unit';
  }

  static String organizedBy(String name) => 'Organisée par $name';

  // Explorer et invitations
  static const searchHint = 'Rechercher une tontine';
  static const maxContribution = 'Cotisation maximale';
  static const noResultTitle = 'Aucun résultat';
  static const noResultBody =
      'Aucune tontine publique ouverte ne correspond à ces critères.';
  static const joinBody = 'Collez le lien ou le code que vous avez reçu.';
  static const invitationLink = 'Lien ou code';
  static const invalidLink = "Ce lien n'est pas valide.";
  static const invitation = 'Invitation';
  static const requestToJoin = 'Demander à rejoindre';
  static const requestSent = 'Demande envoyée.';
  static const requestNeedsApproval =
      "L'organisateur doit valider votre demande.";
  static const requestPending =
      "Votre demande attend la validation de l'organisateur.";
  static const invite = 'Inviter des membres';
  static const invitationReady = "Lien d'invitation prêt";
  static const revokeLink = 'Désactiver ce lien';
  static const linkRevoked = 'Lien désactivé.';
  static String expiresOn(String date) => 'Valable jusqu\'au $date';
  static String invitationText(String name, String url) =>
      'Rejoignez la tontine « $name » sur E-Tontine Sénégal : $url';

  // Cycle de vie
  static const publish = 'Ouvrir les adhésions';
  static const published = 'Adhésions ouvertes.';
  static const start = 'Démarrer la tontine';
  static const started = 'Tontine démarrée.';
  static const suspend = 'Suspendre';
  static const suspended = 'Tontine suspendue.';
  static const suspendBody =
      "Les cotisations et les versements sont gelés jusqu'à la reprise.";
  static const resume = 'Reprendre';
  static const resumed = 'Tontine reprise.';
  static const leave = 'Quitter la tontine';
  static const leaveBody =
      'Vous ne pourrez revenir que sur nouvelle validation.';
  static const cancelTontine = 'Annuler la tontine';
  static const cancelled = 'Tontine annulée.';
  static const cancelTontineBody =
      "Cette action est définitive. Elle est refusée si un versement a déjà eu lieu.";
  static const report = 'Signaler cette tontine';
  static const reportSent = 'Signalement envoyé.';
  static const acceptRules = 'Lire et accepter les règles';
  static const acceptRulesBody =
      'Je confirme avoir lu les conditions affichées sur cette page et je les accepte.';
  static const rulesToAccept =
      'Les conditions ont changé ou attendent votre accord.';
  static String startBody(int n) =>
      'Le calendrier sera fixé pour $n membres. Plus personne ne pourra entrer ou sortir.';

  // Détail
  static const circleLife = 'Vie du groupe';
  static const schedule = 'Calendrier des tours';
  static const beneficiaryOrder = 'Ordre des bénéficiaires';
  static const membershipHistory = 'Historique des adhésions';
  static const movements = 'Mouvements';
  static const openDispute = 'Ouvrir un litige';
  static const collected = 'Collecté';
  static const groupFunds = 'Fonds du groupe';
  static const blocked = 'Bloqué';
  static const available = 'Disponible';
  static const released = 'Libéré';
  static const releaseFunds = 'Libérer les fonds';
  static const releaseStarted =
      'Libération enregistrée ; versement en attente de confirmation.';
  static const openPayoutSimulation = 'Simuler la réponse du prestataire';
  static String pendingRequests(int n) => '$n demande${_s(n)} à traiter';
  static String payoutPending(String amount) =>
      'Versement de $amount en attente de confirmation.';
  static String releaseTo(String name) => 'Libérer pour $name';
  static String releaseBody(String amount, String name, bool partial) =>
      '$amount seront versés à $name.${partial ? ' Versement partiel : le reste suivra après régularisation des retards.' : ''}';
  static String ofTotal(int n) => 'sur $n';
  static String outOf(String amount) => 'sur $amount';
  static String beneficiaryIs(String name) => 'Au tour de $name';
  static String dueOn(String date) => 'Échéance le $date';
  static String paidCount(int n, int total) => '$n/$total cotisations';
  static String rondeLabel(int paid, int total, String beneficiary) =>
      '$paid cotisations reçues sur $total. Bénéficiaire : $beneficiary.';

  // Membres
  static const requests = 'Demandes à traiter';
  static const approve = 'Accepter';
  static const decline = 'Refuser';
  static const circle = 'Le cercle';
  static const organizer = 'Organisateur';
  static const rulesNotAccepted = 'règles à accepter';
  static const removeBody = 'Cette personne ne fera plus partie de la tontine.';
  static String removeMember(String name) => 'Retirer $name';
  static String turnNumber(int n) => 'tour $n';

  // Ordre et tirage
  static const manualOrderBody =
      "Classez les membres. Chaque publication demande à nouveau l'accord du groupe.";
  static const publishOrder = "Publier l'ordre";
  static const orderPublished = 'Ordre publié.';
  static const drawNotRevealed =
      "L'empreinte du tirage est publiée. La graine sera révélée au démarrage, pour vérification.";
  static const drawValid =
      "Tirage vérifié sur cet appareil : l'ordre correspond à l'empreinte publiée.";
  static const drawInvalid =
      "La vérification du tirage a échoué. Ouvrez un litige.";
  static const commitment = 'Empreinte publiée (SHA-256)';
  static const seed = 'Graine révélée';
  static const noOrderTitle = 'Ordre pas encore fixé';
  static const noOrderBody =
      'Il sera connu au démarrage ou dès sa publication.';
  static const noEventTitle = 'Aucun événement';
  static const noEventBody = 'Les arrivées et les départs apparaîtront ici.';
  static String moveUp(String name) => 'Monter $name';
  static String moveDown(String name) => 'Descendre $name';

  // Mouvements
  static const exportCsv = 'Exporter en CSV';
  static const noMovementTitle = 'Aucun mouvement';
  static const noMovementBody =
      'Les écritures apparaîtront après les premières cotisations.';

  // Paiements
  static const toPay = 'À régler';
  static const paid = 'Réglées';
  static const total = 'Total';
  static const continueToPayment = 'Continuer vers le paiement';
  static const sandboxNotice =
      'Paiement simulé (environnement de test) : aucun argent réel ne circule.';
  static const paymentConfirmed = 'Paiement confirmé par le serveur.';
  static const paymentPending =
      "En attente de confirmation. Ne payez pas une seconde fois : le statut se mettra à jour ici.";
  static const paymentReview =
      "Le montant reçu ne correspond pas. Le paiement est en cours de vérification par l'administration.";
  static const paymentFailed =
      "Le paiement n'a pas abouti. Aucune cotisation n'a été enregistrée.";
  static const reopenPayment = 'Rouvrir la page de paiement';
  static const checkStatus = 'Actualiser le statut';
  static const cannotOpenPayment = "Impossible d'ouvrir la page de paiement.";
  static const seeReceipt = 'Voir le reçu';
  static const receipt = 'Reçu';
  static const payer = 'Payé par';
  static const roundLabel = 'Tour';
  static const confirmedOn = 'Confirmé le';
  static const reference = 'Référence';
  static const noPaymentYet = 'Aucun paiement';
  static const noPaymentYetBody =
      'Vos cotisations confirmées apparaîtront ici.';
  static const payOldestFirst =
      "Réglez d'abord la cotisation la plus ancienne de cette tontine.";
  static const followUp = 'Suivi des cotisations';
  static const paidStatus = 'Réglé';
  static const lateStatus = 'En retard';
  static const dueStatus = 'Attendu';
  static const paidLate = 'avec retard';
  static String contributionOf(String name) => 'Cotisation · $name';
  static String includesPenalty(String amount) => 'dont pénalité : $amount';
  static String paidOn(String date) => 'le $date';

  // Portefeuille
  static const wallet = 'Portefeuille';
  static const youContributed = 'Vous avez cotisé';
  static const youReceived = 'Vous avez reçu';
  static const paymentHistory = 'Historique des cotisations';
  static const byGroup = 'Par tontine';
  static const heldByGroup = 'Détenu';
  static const paidByYou = 'Cotisé';
  static const receivedByYou = 'Reçu';
  static const noGroupTitle = 'Rien à afficher';
  static const noGroupBody =
      'Vos tontines et leurs mouvements apparaîtront ici.';

  // Litiges
  static const disputes = 'Litiges';
  static const dispute = 'Litige';
  static const noDisputeTitle = 'Aucun litige';
  static const noDisputeBody =
      "Pour en ouvrir un, allez sur la page de la tontine concernée.";
  static const disputeBody =
      "Décrivez les faits avec précision. L'organisateur peut proposer une médiation, puis un arbitre neutre décide.";
  static const reason = 'Motif';
  static const subject = 'Objet';
  static const decision = 'Décision motivée';
  static const evidence = 'Pièces jointes';
  static const noEvidence = 'Aucune pièce jointe.';
  static const addPhoto = 'Ajouter une photo';
  static const cannotReadPhoto = "Impossible d'accéder à la photo.";
  static const exchanges = 'Échanges';
  static const noMessage = 'Aucun message pour le moment.';
  static const reply = 'Répondre';
  static const message = 'Message';
  static const askMediation = 'Lancer la médiation';
  static const escalate = "Demander l'arbitrage";
  static const takeCase = 'Prendre le dossier';
  static const decide = 'Rendre la décision';
  static const upheld = 'Fondé';
  static const dismissed = 'Rejeté';
  static const faultConfirmed = 'Faute avérée du membre visé';
  static const motivation = 'Motivation (20 caractères au moins)';
  static const recordDecision = 'Enregistrer la décision';
  static String openedBy(String name, String date) =>
      'Ouvert par $name le $date';

  // Notifications
  static const markAllRead = 'Tout lire';
  static const unread = 'Non lue';
  static const noNotificationTitle = 'Aucune notification';
  static const noNotificationBody =
      'Les rappels et les nouvelles de vos tontines arriveront ici.';

  // Profil
  static const editProfile = 'Modifier mon profil';
  static const reputation = 'Réputation';
  static const devices = 'Appareils connectés';
  static const devicesBody =
      "Déconnectez tout appareil que vous ne reconnaissez pas.";
  static const thisDevice = 'Cet appareil';
  static const revoke = 'Déconnecter';
  static const revokeBody = 'Cet appareil devra se reconnecter.';
  static const changePin = 'Changer mon code secret';
  static const licenses = 'Licences';
  static const arbiter = 'Arbitre';
  static const adminRole = 'Administration';
  static const deactivate = 'Désactiver mon compte';
  static const deactivateBody =
      "Impossible tant qu'une tontine est en cours. Vos écritures comptables restent conservées.";
  static String lastUsed(String date) => 'utilisé le $date';
}
