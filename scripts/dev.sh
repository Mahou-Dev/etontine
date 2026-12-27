#!/usr/bin/env bash
# Prépare la base locale (si absente) et lance l'API de développement.
set -euo pipefail
cd "$(dirname "$0")/.."
[ -f .env ] || { echo "Créez .env à partir de .env.example"; exit 1; }
set -a; . ./.env; set +a
cd backend && exec cargo run --release -- "${@:-serve}"
