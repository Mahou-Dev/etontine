# Configuration

## Variables de l'API

| Variable | Rôle | Défaut |
|---|---|---|
| `APP_ENV` | `development`, `test` ou `production` (refusé) | `production` |
| `DATABASE_URL` | PostgreSQL | obligatoire |
| `JWT_SECRET` | signature des jetons, 32 caractères au moins | obligatoire |
| `WAVE_WEBHOOK_SECRET` | signature des webhooks, 32 au moins | obligatoire |
| `BIND_ADDR` | adresse d'écoute | `127.0.0.1:8080` |
| `PUBLIC_BASE_URL` | base des liens d'invitation et de paiement | `http://localhost:8080` |
| `OTP_DEV_ECHO` | renvoie le code SMS dans la réponse | `false` |
| `RATE_LIMIT_PER_MINUTE` | par adresse IP | 300 |
| `AUTH_RATE_LIMIT_PER_MINUTE` | routes de connexion | 30 |
| `ACCESS_TTL_SECS`, `REFRESH_TTL_DAYS` | durées de session | 900, 30 |

Côté mobile, seule `API_BASE_URL` est fournie (`--dart-define`). Aucun secret dans l'application.

## Brancher de vrais services (non fait)

Chacun demande une inscription, parfois payante, et des identifiants à conserver hors du dépôt.

**SMS** : envoyer le code dans `modules/identity.rs` (demande d'OTP) par la passerelle choisie ;
supprimer `OTP_DEV_ECHO` en production.

**Wave** : la signature suit la [documentation des webhooks](https://docs.wave.com/webhook)
(`Wave-Signature: t=…,v1=…`, HMAC-SHA256 de l'horodatage suivi du corps brut). Aucun
environnement de test Wave n'est documenté ; `modules/payments.rs` contient un **simulateur
local**. Les noms d'événements de versement (`payout.*`) sont propres au simulateur et devront être
remplacés d'après le contrat marchand. Il faudra aussi interroger le prestataire pour les paiements
et versements restés sans réponse.

**SendFlash** : aucune documentation publique d'un environnement de test n'a été trouvée ; non
intégré.

**Firebase Cloud Messaging** :
1. créer un projet Firebase et ajouter `google-services.json` (ignoré par Git) ;
2. ajouter `firebase_core` et `firebase_messaging`, implémenter `PushService`
   (`mobile/lib/data/push_service.dart`) en envoyant le jeton à `PUT /api/v1/me/push-token` ;
3. déclarer la permission `POST_NOTIFICATIONS` (Android 13+) ;
4. côté serveur, envoyer via l'API HTTP v1 à la création d'une notification.

**Avant toute production** : retirer le simulateur, lever le refus de `config.rs` seulement ensuite,
et traiter les points ouverts du [rapport de sécurité](SECURITE.md). Le statut réglementaire d'une
collecte de fonds pour des tiers (BCEAO) doit être vérifié avec un juriste.
