#!/usr/bin/env python3
"""Extrait du jeu de démonstration complet (demo/donnees) un jeu réduit pour la CI.

Usage : extraire_jeu_ci.py <dossier_jeu_complet> <dossier_sortie>

Le jeu réduit garde TOUT le personnel, les classes, salles, matières, enseignements, groupes et l'emploi du
temps (petits fichiers), mais seulement les élèves utiles aux parcours : les personas du fichier
`00_hooks_demo.json` plus `PAR_CLASSE` élèves par classe, avec leurs foyers, responsables, liens, spécialités
et comptes. Il se charge en quelques dizaines de secondes (au lieu de ~4 min) et passe `seed_demo --verifier`.
Pour rejouer la suite sur le jeu complet : ENT_DEMO_DONNEES=<dossier complet>.
"""
import csv, json, shutil, sys
from pathlib import Path

PAR_CLASSE = 2
src, dst = Path(sys.argv[1]), Path(sys.argv[2])
dst.mkdir(parents=True, exist_ok=True)


def lire(nom):
    with open(src / f"{nom}.csv", encoding="utf-8", newline="") as f:
        r = list(csv.reader(f, delimiter=";"))
    return r[0], r[1:]


def ecrire(nom, cols, lignes):
    with open(dst / f"{nom}.csv", "w", encoding="utf-8", newline="") as f:
        w = csv.writer(f, delimiter=";", lineterminator="\n")
        w.writerow(cols)
        w.writerows(lignes)


hooks = json.load(open(src / "00_hooks_demo.json", encoding="utf-8"))
manifeste = json.load(open(src / "MANIFEST.json", encoding="utf-8"))
gardes = {p["eleve_id"] for p in hooks["personas_eleves"].values()}

cols_e, eleves = lire("11_eleves")
ic, ii = cols_e.index("classe"), cols_e.index("id")
vus = {}
for l in eleves:
    if l[ii] in gardes:
        continue
    if vus.setdefault(l[ic], 0) < PAR_CLASSE:
        vus[l[ic]] += 1
        gardes.add(l[ii])
eleves = [l for l in eleves if l[ii] in gardes]
foyers_gardes = {l[cols_e.index("foyer_id")] for l in eleves}

cols_l, liens = lire("12_liens_responsables")
liens = [l for l in liens if l[cols_l.index("eleve_id")] in gardes]
resp_gardes = {l[cols_l.index("responsable_id")] for l in liens}
cols_r, resp = lire("10_responsables")
resp = [l for l in resp if l[0] in resp_gardes or l[cols_r.index("foyer_id")] in foyers_gardes]
resp_gardes = {l[0] for l in resp}
cols_f, foyers = lire("09_foyers")
foyers = [l for l in foyers if l[0] in foyers_gardes]
cols_s, spec = lire("13_eleves_specialites")
spec = [l for l in spec if l[cols_s.index("eleve_id")] in gardes]
cols_c, comptes = lire("14_comptes")
it, isj = cols_c.index("type_sujet"), cols_c.index("sujet_id")
comptes = [
    l for l in comptes
    if l[it] == "personnel" or (l[it] == "eleve" and l[isj] in gardes) or (l[it] == "responsable" and l[isj] in resp_gardes)
]

filtres = {
    "09_foyers": (cols_f, foyers), "10_responsables": (cols_r, resp), "11_eleves": (cols_e, eleves),
    "12_liens_responsables": (cols_l, liens), "13_eleves_specialites": (cols_s, spec), "14_comptes": (cols_c, comptes),
}
gardes_entiers = [
    "01_etablissement", "02_annees_periodes", "02b_calendrier", "03_classes", "04_salles", "05_matieres",
    "06_edt_creneaux", "07_personnels", "08_enseignements", "08b_groupes_specialites",
]
nouveau = {}
for nom in gardes_entiers:
    cols, lignes = lire(nom)
    ecrire(nom, cols, lignes)
    nouveau[nom] = dict(manifeste[nom], lignes=len(lignes))
for nom, (cols, lignes) in filtres.items():
    ecrire(nom, cols, lignes)
    nouveau[nom] = dict(manifeste[nom], lignes=len(lignes))
nouveau["_doc"] = "Jeu réduit pour la CI : voir scripts/extraire_jeu_ci.py (ne pas modifier à la main)."
(dst / "MANIFEST.json").write_text(json.dumps(nouveau, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
shutil.copy(src / "00_hooks_demo.json", dst / "00_hooks_demo.json")
print({n: len(x[1]) for n, x in filtres.items()})
