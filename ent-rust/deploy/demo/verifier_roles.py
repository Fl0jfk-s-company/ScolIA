#!/usr/bin/env python3
"""Vérifie qu'une installation de démo répond et que chaque rôle du jeu se connecte.

Pour chaque profil présent dans donnees/14_comptes.csv (famille, élève, professeur, direction, comptabilité…),
prend le premier compte, appelle POST /auth/login puis GET /auth/me avec le jeton reçu, et contrôle que le
compte revient bien. Contrôle aussi la santé du serveur, le paquet WebAssembly et le refus d'un mauvais mot de
passe. Aucune écriture, aucune dépendance (bibliothèque standard). Code de sortie 0 seulement si tout passe.

  python3 -I verifier_roles.py --demo-dir /demo --base http://127.0.0.1:8080
"""
import argparse
import csv
import json
import sys
import time
import urllib.error
import urllib.request


def appel(base, methode, chemin, jeton=None, corps=None, delai=30):
    donnees = json.dumps(corps).encode() if corps is not None else None
    entetes = {"Content-Type": "application/json"} if corps is not None else {}
    if jeton:
        entetes["Authorization"] = "Bearer " + jeton
    req = urllib.request.Request(base + chemin, method=methode, data=donnees, headers=entetes)
    try:
        with urllib.request.urlopen(req, timeout=delai) as r:
            return r.status, r.read()
    except urllib.error.HTTPError as e:
        return e.code, e.read()
    except (urllib.error.URLError, OSError) as e:
        return 0, str(e).encode()


def attendre(base, secondes):
    fin = time.time() + secondes
    dernier = b""
    while time.time() < fin:
        statut, dernier = appel(base, "GET", "/health", delai=5)
        if statut == 200:
            return True, ""
        time.sleep(2)
    return False, dernier.decode(errors="replace")[:200]


def comptes_par_profil(dossier):
    """Premier compte de chaque profil, dans l'ordre du fichier (déterministe)."""
    choisis = {}
    with open(f"{dossier}/donnees/14_comptes.csv", newline="", encoding="utf-8") as f:
        for ligne in csv.DictReader(f, delimiter=";"):
            choisis.setdefault(ligne["profil"], ligne)
    return choisis


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--demo-dir", required=True, help="dossier contenant donnees/")
    ap.add_argument("--base", default="http://127.0.0.1:8080", help="URL publiée par le proxy")
    ap.add_argument("--attente", type=int, default=120, help="secondes d'attente du serveur")
    a = ap.parse_args()
    base = a.base.rstrip("/")

    with open(f"{a.demo_dir}/donnees/00_hooks_demo.json", encoding="utf-8") as f:
        hooks = json.load(f)
    etab = hooks["etablissement_id"]
    mdp_jeu = hooks["mot_de_passe_unique"]

    echecs = []
    lignes = []

    def noter(ok, nom, detail=""):
        lignes.append(("OK " if ok else "KO ") + nom + (f" : {detail}" if detail else ""))
        if not ok:
            echecs.append(nom)

    pret, detail = attendre(base, a.attente)
    noter(pret, "serveur joignable (/health)", detail)
    if not pret:
        print("\n".join(lignes))
        return 1

    statut, _ = appel(base, "GET", "/pkg/ent-web.js")
    noter(statut == 200, "paquet WebAssembly servi (/pkg/ent-web.js)", f"HTTP {statut}" if statut != 200 else "")
    statut, _ = appel(base, "GET", "/pkg/ent-web.css")
    noter(statut == 200, "feuille de style servie (/pkg/ent-web.css)", f"HTTP {statut}" if statut != 200 else "")

    statut, _ = appel(
        base, "POST", "/auth/login",
        corps={"email": "inexistant@demo.scolia.invalid", "password": "mauvais", "etablissement_id": etab},
    )
    noter(statut in (400, 401, 403), "mauvais identifiants refusés", f"HTTP {statut}" if statut not in (400, 401, 403) else "")

    profils = comptes_par_profil(a.demo_dir)
    for profil, c in profils.items():
        email = c["courriel"]
        mdp = c.get("mot_de_passe_demo") or mdp_jeu
        nom = f"connexion {profil:<13} {email}"
        statut, corps = appel(
            base, "POST", "/auth/login",
            corps={"email": email, "password": mdp, "etablissement_id": etab, "client": "web"},
        )
        if statut != 200:
            noter(False, nom, f"HTTP {statut} {corps.decode(errors='replace')[:120]}")
            continue
        try:
            rep = json.loads(corps)
        except ValueError:
            noter(False, nom, "réponse illisible")
            continue
        if rep.get("mfa_required"):
            # Identifiants valides, second facteur (passkey/TOTP) demandé : normal pour la direction, la compta, l'admin.
            noter(True, nom, "mot de passe accepté, second facteur demandé")
            continue
        jeton = rep.get("token")
        if not jeton:
            noter(False, nom, "pas de jeton")
            continue
        statut, corps = appel(base, "GET", "/auth/me", jeton=jeton)
        try:
            moi = json.loads(corps) if statut == 200 else {}
        except ValueError:
            moi = {}
        if statut == 200 and moi.get("email", "").lower() == email.lower():
            noter(True, nom, f"rôle {moi.get('role')}")
        else:
            noter(False, nom, f"/auth/me HTTP {statut}")
        appel(base, "POST", "/auth/logout", jeton=jeton)

    print("\n".join(lignes))
    total = len(lignes)
    if echecs:
        print(f"\nÉCHEC : {len(echecs)} contrôle(s) sur {total} : " + ", ".join(echecs), file=sys.stderr)
        return 1
    print(f"\nOK : {total} contrôles, {len(profils)} profils connectés")
    return 0


if __name__ == "__main__":
    sys.exit(main())
