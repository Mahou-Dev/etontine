#!/usr/bin/env bash
# Restaure dans une base VIDE. Usage : scripts/restore.sh fichier.dump postgres://…/base_cible
set -euo pipefail
file="${1:?fichier de sauvegarde}"; target="${2:?URL de la base cible}"
sha256sum --check --status "$file.sha256" || { echo "Empreinte invalide : sauvegarde altérée"; exit 1; }
tables=$(psql "$target" -Atc "select count(*) from pg_tables where schemaname='public'")
[ "$tables" = "0" ] || { echo "La base cible n'est pas vide : restauration refusée"; exit 1; }
pg_restore --no-owner --exit-on-error --single-transaction --dbname="$target" "$file"
echo "Restauration terminée."
