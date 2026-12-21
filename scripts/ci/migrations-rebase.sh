#!/usr/bin/env bash
# Passage unique d'une branche de PR portant des migrations au registre généré (build.rs, 18-12).
# À lancer SUR LA BRANCHE DE LA PR, arbre propre, après que la PR « registre des migrations » est versée sur ENT.
#   - fusionne origin/ENT ;
#   - migrate.rs : retient la version d'ENT pour les zones en conflit (tes lignes m!(…) et ton MIGRATION_TAG
#     disparaissent, tes autres modifications du fichier sont conservées) ;
#   - MIGRATIONS.md : version d'ENT, et ta section est déplacée vers docs/socles/migrations/<ta première migration>.md.
# Ensuite : résoudre à la main les éventuels autres conflits, `git add -A`, `git commit`, pousser.
set -euo pipefail

git fetch -q origin ENT
[ -z "$(git status --porcelain --untracked-files=no)" ] || { echo "arbre non propre : valide ou range tes modifications d'abord" >&2; exit 1; }

RS=ent-rust/crates/ent-db/src/migrate.rs
MD=docs/socles/MIGRATIONS.md
base=$(git merge-base HEAD origin/ENT)
tmp=$(mktemp -d)

# Ta section de documentation (lignes ajoutées par ta branche dans MIGRATIONS.md).
git diff "$base" HEAD -- "$MD" | grep -E '^\+' | grep -vE '^\+\+\+' | sed 's/^+//' > "$tmp/section.md" || true
# Ta première migration (plus petit numéro, à égalité ordre alphabétique) parmi les fichiers ajoutés.
premiere=$(git diff --name-only --diff-filter=A "$base" HEAD -- ent-rust/migrations | sed 's|.*/||; s|\.sql$||' | sort -t_ -k1,1n -k2 | head -1 || true)

git merge --no-commit --no-ff origin/ENT >/dev/null 2>&1 || true

if git ls-files -u -- "$RS" | grep -q .; then
  git show ":1:$RS" > "$tmp/base.rs"; git show ":2:$RS" > "$tmp/ours.rs"; git show ":3:$RS" > "$tmp/theirs.rs"
  git merge-file --theirs "$tmp/ours.rs" "$tmp/base.rs" "$tmp/theirs.rs" || true
  cp "$tmp/ours.rs" "$RS"
  git add "$RS"
fi
if grep -nE '^[[:space:]]*m!\(' "$RS"; then
  echo "ERREUR : il reste des lignes m!(…) dans $RS : à supprimer (le registre est généré par build.rs)." >&2
fi

git checkout origin/ENT -- "$MD"
if [ -s "$tmp/section.md" ] && [ -n "$premiere" ]; then
  mkdir -p docs/socles/migrations
  cp "$tmp/section.md" "docs/socles/migrations/${premiere}.md"
  git add "docs/socles/migrations/${premiere}.md"
  echo "section de doc déplacée vers docs/socles/migrations/${premiere}.md"
fi

echo "--- conflits restants (à résoudre à la main) :"
git diff --name-only --diff-filter=U || true
echo "Puis : git add -A && git commit && git push"
