#!/usr/bin/env python3
"""Graphe des dépendances entre domaines d'ent-db (modules de production), pour regrouper en crates.
Usage : python3 -I graphe_dependances.py <dossier src d'ent-db>
Un domaine = préfixe du nom de fichier jusqu'au premier « _ ». Sortie : lignes par domaine, dépendances sortantes,
et domaines les plus dépendus (candidats au noyau)."""
import collections, glob, os, re, sys

src = sys.argv[1]
fichiers = [os.path.basename(f)[:-3] for f in glob.glob(os.path.join(src, "*.rs")) if not f.endswith("lib.rs")]
test = lambda m: m.startswith(("tests_", "garde_"))
dom = lambda m: re.sub(r"^(tests_|garde_)", "", m).split("_")[0]
prod = [m for m in fichiers if not test(m)]
lignes, modules = collections.Counter(), collections.defaultdict(list)
for m in prod:
    lignes[dom(m)] += sum(1 for _ in open(os.path.join(src, m + ".rs"), encoding="utf8"))
    modules[dom(m)].append(m)
dep, entrant = collections.defaultdict(collections.Counter), collections.Counter()
ensemble = set(fichiers)
for m in prod:
    texte = open(os.path.join(src, m + ".rs"), encoding="utf8").read()
    for r in set(re.findall(r"crate::([a-z0-9_]+)", texte)):
        if r in ensemble and not test(r) and dom(r) != dom(m):
            dep[dom(m)][dom(r)] += 1
            entrant[dom(r)] += 1
print("domaine\tlignes\tmodules\tdépend de")
for d, n in lignes.most_common():
    print(f"{d}\t{n}\t{len(modules[d])}\t{','.join(sorted(dep[d]))}")
print("\nles plus dépendus :", entrant.most_common(15))
