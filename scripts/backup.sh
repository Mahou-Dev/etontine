#!/usr/bin/env bash
# Sauvegarde logique complète. Usage : DATABASE_URL=… scripts/backup.sh [dossier]
set -euo pipefail
: "${DATABASE_URL:?DATABASE_URL requis}"
dir="${1:-backups}"; mkdir -p "$dir"; chmod 700 "$dir"
umask 077
file="$dir/etontine-$(date -u +%Y%m%dT%H%M%SZ).dump"
pg_dump --format=custom --no-owner --file="$file" "$DATABASE_URL"
sha256sum "$file" > "$file.sha256"
echo "$file"
