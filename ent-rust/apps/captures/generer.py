#!/usr/bin/env python3
"""Données d'essai des captures d'écran (Android et iPhone), toutes fictives.

`base/` : un jour ordinaire. `long/` : les mêmes écrans avec des textes longs, pour voir ce qui se coupe.
Relancer après un changement : `python3 generer.py` (depuis ce dossier). Les fichiers produits sont versionnés et les
cœurs Kotlin et Swift vérifient qu'ils se décodent.
"""
import json
import pathlib

ICI = pathlib.Path(__file__).resolve().parent
CONTRAT = ICI.parent.parent / "contrat" / "mobile"


def uid(n):
    return f"00000000-0000-4000-8000-{n:012d}"


def ecrire(dossier, nom, route, corps):
    d = ICI / dossier
    d.mkdir(exist_ok=True)
    (d / f"{nom}.json").write_text(
        json.dumps({"route": route, "statut": 200, "corps": corps}, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


LONG = ("Réunion d'information des responsables des élèves de la classe de quatrième B au sujet du séjour linguistique "
        "à Rome, du règlement en trois fois et des autorisations à rendre avant vendredi")
NOM_LONG = "Marie-Charlotte de La Rochefoucauld-Montmorency"


def jeu(dossier, long):
    titre = (lambda court: f"{court} : {LONG}") if long else (lambda court: court)
    # La fixture dorée de la langue est en arabe : sans ceci, les titres des captures sortaient en arabe sur un contenu français.
    ecrire(dossier, "langue", "GET /portail/langue", {"droite_a_gauche": False, "langue": "fr", "phrases": []})
    ecrire(dossier, "afaire", "GET /afaire", {
        "compteur": 3, "mention": None, "taches": [
            {"id": uid(1), "nature": "doc.signer", "titre": titre("Signer l'autorisation de sortie"), "eleve_prenom": "Léa",
             "priorite": "bloquante", "etat": "ouverte", "echeance_le": "2027-01-08", "nouveau": True, "action": None, "annee": "2026-2027"},
            {"id": uid(2), "nature": "doc.deposer", "titre": titre("Déposer l'attestation d'assurance"), "eleve_prenom": "Léa",
             "priorite": "due", "etat": "ouverte", "echeance_le": "2027-01-15", "nouveau": False, "action": None, "annee": "2026-2027"},
            {"id": uid(3), "nature": "info", "titre": titre("Le bulletin du premier trimestre est disponible"), "eleve_prenom": None,
             "priorite": "information", "etat": "en_attente", "echeance_le": None, "nouveau": False, "action": None, "annee": None},
        ]})
    ecrire(dossier, "afaire_files", "GET /afaire/files", {"tuiles": [
        {"code": "justificatifs", "libelle": titre("Justificatifs d'absence"), "ouvertes": 7, "en_retard": 2, "prises_par_moi": 1, "prises_par_autres": 0},
    ]})
    ecrire(dossier, "menus", "GET /menus-cantine", [
        {"id": uid(10 + i), "jour": f"2027-01-0{4 + i}", "entree": titre("Salade de lentilles") if i == 0 else "Carottes râpées",
         "plat": titre("Gratin de courgettes au chèvre"), "dessert": "Compote de pommes", "notes": "Contient du lait et du gluten.",
         "publie": True} for i in range(4)])
    jours = [{"jour": f"2027-01-0{4 + i}", "activite_id": uid(20), "service": "dejeuner", "statut": ["du", "du", "non_du", "du"][i],
              "explication": titre("Repas compté, formule quatre jours"), "peut_reserver": False, "reservation_id": None,
              "peut_annuler_reservation": False, "peut_prevenir": i < 2, "dispense_id": None, "peut_reprendre": False,
              "limite": "2027-01-04T09:00:00Z"} for i in range(4)]
    ecrire(dossier, "repas_calendrier", "GET /eleves/{id}/repas/calendrier", jours)
    ecrire(dossier, "repas_jours", "GET /eleves/{id}/repas/jours", [
        {"activite_id": uid(20), "service": "dejeuner", "ouverts": [True, True, False, True, True, False, False],
         "jours": [True, True, False, True, True, False, False], "demande": None}])
    ecrire(dossier, "mon_repas", "GET /repas/mon-repas", [
        {"jour": "2027-01-04", "activite_id": uid(20), "service": "dejeuner", "reservation_id": None, "servi": False,
         "peut_reserver": True, "peut_annuler": False}])
    ecrire(dossier, "porte_monnaie", "GET /paiements/mon-porte-monnaie", [
        {"eleve_id": uid(1), "eleve_libelle": NOM_LONG if long else "Léa Martin", "solde_centimes": 450, "etat": "bas", "mouvements": [
            {"id": uid(30), "numero": "PM-2027-0004", "nature": "debit", "montant_centimes": -420, "jour": "2027-01-04",
             "moyen": None, "annule": False, "solde_apres_centimes": 450},
            {"id": uid(31), "numero": "PM-2027-0003", "nature": "recharge", "montant_centimes": 2000, "jour": "2027-01-02",
             "moyen": "carte", "annule": False, "solde_apres_centimes": 870}]}])
    ecrire(dossier, "factures", "GET /finances/famille", {"comptes": [{
        "foyer": NOM_LONG if long else "Foyer Martin", "mode_paiement": "prelevement", "solde_centimes": -12345678 if long else -45000,
        "credit_centimes": 2500, "foyer_id": uid(40), "factures": [
            {"id": uid(41), "numero": "F2026-000123", "type_piece": "facture", "statut": "emise",
             "libelle": titre("Scolarité, deuxième trimestre"), "annee_scolaire": "2026-2027",
             "total_centimes": 45000, "regle_centimes": 0, "reste_centimes": 45000}],
        "echeances": [{"facture_numero": "F2026-000123", "echeance": {
            "libelle": titre("Échéance 1 sur 3"), "date_echeance": "2027-01-15", "montant_centimes": 15000,
            "couvert_centimes": 0, "etat": "a_venir", "prelevement": None}}],
        "mandats": [{"rum": "SCOLIA-2026-0042", "iban_masque": "FR76 **** **** 1234", "titulaire": "Mme Martin", "statut": "actif"}],
        "soldes_comptabilite": []}],
        "releves": [{"foyer_id": uid(40), "du_centimes": 45000,
                     "comment_payer": titre("Le prélèvement du 15 janvier est déjà programmé"), "contact": "Comptabilité, 01 02 03 04 05"}]})
    ecrire(dossier, "accord_credit", "GET /finances/famille/accord-credit",
           [{"foyer_id": uid(40), "foyer": "Foyer Martin", "donne": False, "demande": True}])
    ecrire(dossier, "cdi_places", "GET /cdi/moi/places", [
        {"jour": "2027-01-05", "debut": "12:00:00", "fin": "13:00:00", "restantes": 8, "empechement": None, "ma_venue": None},
        {"jour": "2027-01-05", "debut": "13:00:00", "fin": "14:00:00", "restantes": 0,
         "empechement": titre("Complet"), "ma_venue": None}])
    ecrire(dossier, "cdi_infos", "GET /cdi/infos", {
        "reglement": titre("Le CDI est un lieu calme"),
        "ressources": [{"id": uid(50), "titre": titre("Encyclopédie en ligne"), "adresse": "https://exemple.test/encyclopedie", "rubrique": "Recherche"}]})
    ecrire(dossier, "cdi_pret_mobile", "GET /cdi/pret-mobile", {"pret_mobile": False})
    ecrire(dossier, "cdi_retards", "GET /cdi/enfants/{id}/retards", [titre("Vendredi ou la vie sauvage")])
    ecrire(dossier, "internat_absences", "GET /internat/eleves/{id}/absences", [])
    ecrire(dossier, "sollicitations", "GET /personnels/absences/mes-sollicitations", [])


def rallonger(valeur, champs):
    if isinstance(valeur, list):
        return [rallonger(v, champs) for v in valeur]
    if isinstance(valeur, dict):
        return {k: (champs[k](v) if k in champs and isinstance(v, str) and v else rallonger(v, champs)) for k, v in valeur.items()}
    return valeur


def versions_longues():
    """Reprend les fixtures dorées des autres écrans du quotidien et rallonge leurs textes : même forme, textes longs."""
    allonge = lambda v: f"{v} : {LONG}"
    nom = lambda _: NOM_LONG
    for source, champs in {
        "messages_fils": {"sujet": allonge, "eleve_label": nom},
        "eleves_notes": {"libelle": allonge, "matiere_libelle": lambda v: "Histoire-géographie, enseignement moral et civique"},
        "appel": {"eleve_label": nom},
        "famille_resume": {"titre": allonge, "corps": allonge, "motif": allonge, "eleve_label": nom},
        "cdi/mes_prets": {"titre": allonge},
        "cdi/notices": {"titre": allonge},
    }.items():
        f = json.loads((CONTRAT / f"{source}.json").read_text(encoding="utf-8"))
        ecrire("long", source.replace("/", "_"), f["route"], rallonger(f["corps"], champs))


jeu("base", long=False)
jeu("long", long=True)
versions_longues()
