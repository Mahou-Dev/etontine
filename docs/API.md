# API

Contrat complet : [openapi.json](openapi.json) (OpenAPI 3.1, 72 chemins), généré depuis le code et
servi sur `/api/openapi.json`. Régénérer : `cargo run -- openapi > ../docs/openapi.json`.

- Préfixe `/api/v1`, JSON, `Authorization: Bearer <jeton>`.
- Erreurs : `{"error":{"code":"…","message":"message en français"}}`.
- Paiement : `POST /contributions/{id}/pay` avec l'en-tête `Idempotency-Key`.
- Montants : entiers en francs CFA. Pénalité en pourcentage : points de base (500 = 5 %).
- Listes paginées : paramètre `page`.

| Domaine | Chemins |
|---|---|
| Connexion | `/auth/*` |
| Profil, réputation | `/me/*` |
| Tontines et adhésions | `/tontines/*`, `/explore`, `/invitations/*` |
| Tours et cotisations | `/cycles/*`, `/me/contributions` |
| Argent | `/payments/*`, `/me/wallet`, `/tontines/{id}/funds`, `/movements`, `/webhooks/wave` |
| Litiges, notifications | `/disputes/*`, `/notifications/*` |
| Administration | `/admin/*` |
