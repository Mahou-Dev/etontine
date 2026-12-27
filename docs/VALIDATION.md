# Rapport de validation

## Exécuté, avec résultats

| Vérification | Résultat |
|---|---|
| `cargo test` | 38 réussis, 0 échec (10 unitaires, 7 abus, 8 finance, 7 identité, 6 permissions) |
| `cargo clippy --all-targets` | aucun avertissement |
| `cargo audit` (26/12/2026, 257 dépendances) | aucune vulnérabilité ; `chrono` signalé non maintenu |
| `scripts/e2e.py` sur serveur lancé | réussi : tontine, tirage, 3 paiements simulés, versement de 75 000 F CFA, litige |
| Démarrage en `production` | refusé, comme voulu |
| Console admin dans Chrome (Playwright) | connexion, huit sections, traitement d'un litige, rapprochement conforme |
| Sauvegarde puis restauration | comptages identiques, déclencheurs restaurés, base non vide refusée |
| Charge locale, 2 000 requêtes, 20 en parallèle | 0 erreur ; 2 000 à 3 500 req/s ; p95 < 20 ms (très petit jeu de données) |

### GitHub Actions, 27/12/2026 (commit `2534457`)

| Vérification | Résultat |
|---|---|
| Backend : `clippy -D warnings` et `cargo test` sur PostgreSQL 16 | réussis (38 tests) |
| `prepare_platforms.sh` avec Flutter 3.44 | réussi |
| `flutter analyze` | aucune erreur ; 12 remarques de style (niveau information) |
| `flutter test` | 18 tests réussis |
| `flutter build apk --debug` | réussi |

### Mobile, contrôles préalables sans SDK Flutter

| Vérification | Résultat | Limite |
|---|---|---|
| `dart format` (Dart 3.14) | tous les fichiers s'analysent | syntaxe seulement |
| `dart analyze` avec des doublures minimales de Flutter et Riverpod | pas d'incohérence relevée dans le code propre au projet | **les API de Flutter et des paquets ne sont pas vérifiées** |
| Logique pure (montants, dates, numéros, codes, liens, pénalités) | 6 groupes de tests exécutés, réussis | |
| Modèles Dart sur 21 réponses réelles de l'API | 0 erreur | |
| Chemins et champs utilisés face au contrat OpenAPI | 57 appels, aucun écart | |

## Non vérifié

- L'application **en fonctionnement** : aucun essai sur téléphone ou émulateur.
- Rendu, ergonomie (hors écran de bienvenue testé à 360 px), accessibilité, performances sur
  téléphone d'entrée de gamme.
- Liens profonds, partage, sélection de photo, ouverture du paiement, stockage sécurisé.
- APK *release* signé, compilation iOS.
- Tout prestataire réel.

## Écarts avec le cahier des charges

- APK de débogage seulement, pas de version signée.
- Push : point de branchement seulement. SMS : architecture seulement.
- Paiement : simulateur local, pas de bac à sable officiel ; SendFlash non intégré.
- Preuves PDF : acceptées par l'API, non consultables depuis le mobile (envoi de photos uniquement).
- Traduction : textes regroupés, mais pas de mécanisme multilingue.

## Recette à faire sur le premier essai

1. Inscription, connexion depuis un second appareil, récupération du code.
2. Créer, publier, inviter (lien), approuver, démarrer ; vérifier le tirage.
3. Payer (simulateur), revenir dans l'application, ouvrir le reçu ; essayer un échec.
4. Libérer les fonds, simuler la confirmation.
5. Couper le réseau : bandeau hors ligne, actions désactivées.
6. Police système agrandie sur un écran de 360 px.
