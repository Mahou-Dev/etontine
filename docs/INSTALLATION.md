# Installation

## API

Prérequis : Rust stable (développé avec 1.100), PostgreSQL 16, Python 3 pour les scripts.

```bash
sudo -u postgres psql -c "CREATE ROLE etontine LOGIN PASSWORD 'à-choisir' CREATEDB"
sudo -u postgres createdb -O etontine etontine
cp .env.example .env
openssl rand -hex 32   # à exécuter deux fois : JWT_SECRET et WAVE_WEBHOOK_SECRET
scripts/dev.sh seed-demo
scripts/dev.sh
```

Les migrations s'appliquent au démarrage. `CREATEDB` ne sert qu'aux tests (`cargo test`), qui
créent des bases `etontine_test_*` à supprimer de temps en temps.

### Comptes administrateur et arbitre

```bash
STAFF_PIN=<6 chiffres> scripts/dev.sh create-admin 771000000 "Nom"
STAFF_PIN=<6 chiffres> scripts/dev.sh create-arbiter 771000001 "Nom"
```

Console : <http://localhost:8080/admin>. Un nouvel appareil demande un code (affiché en développement).

## Application Android

### Option A : laisser GitHub construire l'APK

Poussez ce dépôt sur GitHub. Le workflow `CI` teste l'API puis analyse, teste et compile
l'application ; l'APK de débogage est dans les artefacts (`etontine-debug-apk`, conservé 90 jours).
Cet APK vise `http://10.215.73.68:8080`, l'adresse du PC de développement sur le réseau local :
le téléphone doit être sur le même réseau et l'API lancée comme décrit plus bas (« Téléphone réel »).
Cette adresse est attribuée par le routeur et peut changer. Pour en utiliser une autre, lancez le
workflow à la main (onglet *Actions*, `CI`, *Run workflow*) et saisissez `api_base_url`.

### Option B : en local

Prérequis : Flutter 3.44.x, JDK 17, Android Studio (SDK et émulateur).

```bash
cd mobile
bash tool/prepare_platforms.sh     # crée android/ et ios/, ajoute les réglages
flutter analyze && flutter test
flutter run --dart-define=API_BASE_URL=http://10.0.2.2:8080     # émulateur
```

`10.0.2.2` désigne votre ordinateur vu de l'émulateur. Pour les liens ouverts par l'émulateur
(page de paiement, invitation), réglez aussi `PUBLIC_BASE_URL=http://10.0.2.2:8080` dans `.env`.

**Téléphone réel sur le même Wi-Fi** : `BIND_ADDR=0.0.0.0:8080`,
`PUBLIC_BASE_URL=http://IP_DU_PC:8080`, et la même adresse dans `API_BASE_URL`. Utilisez
`flutter run` ou un APK de débogage : une version *release* refuse le HTTP en clair.

Lien d'invitation : `adb shell am start -a android.intent.action.VIEW -d "etontine://app/i/JETON"`.

Après la première résolution des dépendances, versionnez `mobile/pubspec.lock`.

### iOS

`prepare_platforms.sh` génère aussi `ios/`. La compilation exige macOS et Xcode ; elle n'a pas été
essayée. Le HTTP local demandera en plus une exception ATS de développement.

## Sauvegarde et restauration

```bash
DATABASE_URL=… scripts/backup.sh backups/
scripts/restore.sh backups/fichier.dump postgres://…/base_vide
```

Les fichiers contiennent des données personnelles : chiffrez-les et conservez-les hors du serveur.
