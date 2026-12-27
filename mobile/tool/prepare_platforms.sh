#!/usr/bin/env bash
# Génère les dossiers android/ et ios/ avec le SDK Flutter installé, puis
# applique les réglages de l'application. À relancer sans risque.
set -euo pipefail
cd "$(dirname "$0")/.."
flutter create --platforms=android,ios --org sn.etontine --project-name etontine .
# Le test d'exemple de `flutter create` ne correspond pas à cette application.
rm -f test/widget_test.dart
python3 tool/patch_platforms.py
flutter pub get
