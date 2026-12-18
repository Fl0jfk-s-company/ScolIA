#!/usr/bin/env bash
# Inventaire statique des tests d'un crate : nombre d'attributs #[test] / #[tokio::test] / #[sqlx::test] par
# fichier, et total. À comparer avant et après chaque déplacement (le décompte total des tests doit être identique ;
# la CI le recoupe avec `cargo nextest list`). Usage : inventaire_tests.sh <dossier src> [sortie.tsv]
set -euo pipefail
src="${1:?dossier src}"
sortie="${2:-/dev/stdout}"
find "$src" -name '*.rs' -print0 | sort -z | while IFS= read -r -d '' f; do
  n=$(grep -cE '^\s*#\[(tokio::|sqlx::|actix_rt::|rstest)?test(\(|\])|^\s*#\[(tokio|sqlx)::test' "$f" || true)
  [ "$n" -gt 0 ] && printf '%s\t%s\n' "${f#"$src"/}" "$n"
done | tee "$sortie" | awk -F'\t' '{t+=$2} END{printf "TOTAL\t%d\n", t}' >&2
