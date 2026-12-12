#!/usr/bin/env bash
# Assemble une grappe : une branche grappe/* = ENT + au plus 5 PR, sur laquelle tourne la CI complète.
# Usage : scripts/ci/grappe.sh 476 477 478 [479 480]
# - refuse plus de 5 PR ;
# - fusionne chaque PR en commit de fusion (--no-ff) pour que GitHub les marque « fusionnées » avec la grappe ;
# - s'arrête au premier conflit en nommant la PR (la sortir de la grappe) ;
# - pousse la branche et ouvre la PR de grappe vers ENT (REST, sans GraphQL).
# Fusionner ensuite la PR de grappe avec un COMMIT DE FUSION (jamais squash, jamais rebase), une fois verte.
set -euo pipefail
[ "$#" -ge 1 ] && [ "$#" -le 5 ] || { echo "1 à 5 numéros de PR attendus" >&2; exit 2; }
repo="${GRAPPE_REPO:-Fl0jfk/ScolIA}"
git fetch -q origin ENT
branche="grappe/$(date -u +%Y%m%d-%H%M)"
git checkout -q -B "$branche" origin/ENT
for n in "$@"; do
  git fetch -q origin "refs/pull/$n/head:refs/prs/$n"
  if ! git merge --no-ff -q -m "Grappe : fusion de la PR #$n" "refs/prs/$n"; then
    git merge --abort || true
    echo "conflit avec ENT ou avec une PR précédente de la grappe : sortir la PR #$n" >&2
    exit 1
  fi
done
git push -q -u origin "$branche"
corps="Grappe de $# PR : $(printf '#%s ' "$@")
CI complète sur cette branche (grappe/*). À fusionner par commit de fusion si tout est vert ; si rouge, couper la grappe en deux pour isoler la PR fautive."
gh api -X POST "repos/$repo/pulls" -f title="Grappe $(printf '#%s ' "$@")" -f head="$branche" -f base=ENT -f body="$corps" --jq .html_url
