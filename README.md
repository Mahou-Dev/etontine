# E-Tontine Sénégal

> L'épargne collective, en toute confiance.

Application mobile de tontine pour le Sénégal (français, F CFA) : API Rust/Axum, PostgreSQL,
application Flutter (Android d'abord, compatible iOS) et console d'administration web.

## État réel du projet

| Élément | État |
|---|---|
| API, base de données, comptabilité, console d'administration | Écrites, exécutées et testées |
| Application Flutter | Compilée et testée par GitHub Actions ; **jamais essayée sur un téléphone ou un émulateur** |
| APK | APK de débogage produit par le workflow (configuré pour un PC du réseau local, adresse modifiable) |
| Paiements | **Simulés** (simulateur local au format Wave). Aucun argent réel |
| SMS et notifications push | **Non branchés** (code renvoyé en développement ; notifications dans l'application) |
| Production | Volontairement impossible : `APP_ENV=production` refuse de démarrer |

Détail des vérifications : [docs/VALIDATION.md](docs/VALIDATION.md).

## Démarrage rapide (API)

```bash
cp .env.example .env            # puis remplir DATABASE_URL et les deux secrets
scripts/dev.sh seed-demo        # comptes fictifs 77 000 00 01 à 03, code 274913
scripts/dev.sh                  # http://localhost:8080  (console : /admin)
python3 scripts/e2e.py          # parcours complet, dans un autre terminal
```

Guide pas à pas, application Android comprise : [docs/INSTALLATION.md](docs/INSTALLATION.md).

## Organisation

```
backend/   API (src/modules : un fichier par domaine), migrations SQL, tests, console admin (static/)
mobile/    Flutter : lib/core (design system), lib/domain, lib/data, lib/presentation
docs/      architecture, installation, configuration, API, design system, sécurité, validation
scripts/   développement, sauvegarde, restauration, parcours de bout en bout, charge
.github/   intégration continue (backend + Android)
```

## Documentation

- [Architecture](docs/ARCHITECTURE.md)
- [Installation et lancement Android](docs/INSTALLATION.md)
- [Configuration](docs/CONFIGURATION.md)
- [API](docs/API.md) et [contrat OpenAPI](docs/openapi.json)
- [Design system](docs/DESIGN_SYSTEM.md)
- [Rapport de sécurité](docs/SECURITE.md)
- [Rapport de validation](docs/VALIDATION.md)
