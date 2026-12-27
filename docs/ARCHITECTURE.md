# Architecture

```
Application Flutter ──HTTPS/JSON──┐
Console admin (navigateur) ───────┤──> API Axum (monolithe modulaire) ──> PostgreSQL 16
Simulateur Wave ──webhook signé───┘
```

## Principes

1. **Le serveur décide.** Rôles, droits, montants et statuts de paiement sont établis côté API.
   L'application n'affiche un paiement réussi que si l'API répond `succeeded`.
2. **Partie double, en ajout seul.** Toute somme est une écriture équilibrée en francs entiers ;
   des déclencheurs PostgreSQL refusent les déséquilibres, modifications et suppressions.
3. **Une transition financière à la fois par tontine** (`SELECT … FOR UPDATE`).
4. **Monolithe modulaire** : un seul service à exploiter, des modules séparés par domaine.

## Modules (`backend/src/modules`)

`identity`, `users`, `tontines`, `membership`, `cycles`, `contributions`, `payments`, `escrow`,
`accounting`, `beneficiaries`, `reputation`, `disputes`, `notifications`, `audit`, `admin`.

## Plan de comptes

| Compte | Nature |
|---|---|
| `psp:clearing` | actif : sommes chez le prestataire |
| `escrow:{tontine}` | passif : cotisations détenues pour le groupe |
| `payable:{tontine}` | passif : sommes libérées, à verser |

| Opération | Débit | Crédit |
|---|---|---|
| Cotisation confirmée | psp | escrow |
| Libération | escrow | payable |
| Versement confirmé | payable | psp |
| Versement annulé | payable | escrow |
| Remboursement | escrow | psp |

## Cycle de vie

`draft` → `pending` (adhésions) → `active` ⇄ `suspended` → `closed` ; `cancelled` avant tout versement.
Cycle : `collecting` → `funded` → `released` → `paid`.

## Règles métier notables

- Cotisation payée en entier, la plus ancienne d'abord.
- Pénalité après la tolérance, versée dans la cagnotte du tour.
- Toute modification des règles ou de l'ordre manuel demande une nouvelle acceptation.
- Libération par l'organisateur, le bénéficiaire ou un administrateur ; partielle si des impayés
  dépassent 15 jours de retard, le solde suivant à la régularisation.
- Tirage : l'empreinte SHA-256 d'une graine est publiée à l'ouverture des adhésions, la graine est
  révélée au démarrage ; l'ordre suit HMAC-SHA256(graine, identifiant d'adhésion). L'application
  revérifie ce calcul.
- Montant reçu différent du montant attendu : écriture passée, paiement placé en `review`.

## Application mobile

| Couche | Contenu |
|---|---|
| `core` | configuration, textes, design system |
| `domain` | modèles, formats, contrôles de saisie, vérification du tirage (sans Flutter) |
| `data` | client HTTP, session chiffrée, cache consultatif, dépôts |
| `presentation` | écrans, navigation (`go_router`), état et injection (`Riverpod`) |

Hors ligne, les dernières lectures (accueil, tontines, portefeuille, cotisations, fonds, profil)
sont affichées avec un bandeau daté ; les actions financières sont désactivées.

### Dépendances

`flutter_riverpod` (état, injection), `go_router` (navigation, liens profonds), `dio` (intercepteurs,
envoi de fichiers), `flutter_secure_storage` (session et cache chiffrés), `crypto` (tirage),
`url_launcher` (page de paiement), `share_plus` (invitation, export), `image_picker` (preuves).
Côté Rust : `axum`, `sqlx`, `utoipa`, `jsonwebtoken`, `argon2`, `hmac`/`sha2`, `rand`, `chrono`.

## Identité

Numéro sénégalais + code à 6 chiffres (Argon2), confirmation de tout nouvel appareil par code,
jeton d'accès de 15 minutes, jeton de rafraîchissement tournant (réutilisation = session révoquée).
