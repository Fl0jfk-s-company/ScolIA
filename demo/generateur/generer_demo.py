#!/usr/bin/env python3
"""Générateur du jeu de données de démonstration ScolIA (établissement fictif).

Stdlib uniquement, déterministe (même graine, même jour de référence => mêmes fichiers).
Tout est FICTIF : noms tirés au hasard, adresses de la commune inventée « Aurenceville »,
téléphones de la plage de fiction 01 99 00 xx xx, courriels @demo.scolia.invalid, IBAN factices.
Les taux de paie sont ILLUSTRATIFS (pas des valeurs réglementaires) : ne jamais s'en servir pour une vraie paie.

Usage : python3 generer_demo.py --sortie ../donnees [--jour 2026-12-11] [--graine 20261211]
"""
import argparse, csv, json, math, os, random, uuid
from datetime import date, datetime, timedelta

NS = uuid.UUID("5c01a000-0000-4000-8000-000000demo01"[:24] + "000000000001") if False else uuid.UUID("5c01a000-d3a0-4000-8000-000000000001")
def uid(*k): return str(uuid.uuid5(NS, "|".join(str(x) for x in k)))

MDP_DEMO = "DemoScolia!2026"          # mot de passe unique des comptes de démo (fictif)
DOMAINE = "demo.scolia.invalid"

PRENOMS_F = "Léa Emma Chloé Manon Jade Louise Alice Lina Inès Camille Zoé Sarah Juliette Clara Eva Anaïs Maëlle Nora Lucie Margaux Romane Yasmine Lola Ambre Candice Salomé Océane Elise Mathilde Pauline Noémie Agathe Capucine Rose Maya Anna Flora Célia Thaïs Iris Apolline Lilou Éloïse Charlotte Sofia Aya Fatou Amel Naïma".split()
PRENOMS_M = "Lucas Hugo Louis Jules Adam Arthur Nathan Gabriel Théo Raphaël Léo Ethan Noah Liam Paul Tom Maxime Antoine Baptiste Clément Mathis Enzo Victor Axel Romain Samuel Ilyes Yanis Kévin Nolan Sacha Timéo Valentin Alexis Quentin Elias Mehdi Ibrahim Diego Matteo Rayan Oscar Martin Simon Étienne Lény Bastien Corentin Anthony".split()
NOMS = "Martin Bernard Dubois Thomas Robert Richard Petit Durand Leroy Moreau Simon Laurent Lefebvre Michel Garcia David Bertrand Roux Vincent Fournier Morel Girard André Lefèvre Mercier Dupont Lambert Bonnet François Martinez Legrand Garnier Faure Rousseau Blanc Guérin Muller Henry Roussel Nicolas Perrin Morin Mathieu Clément Gauthier Dumont Lopez Fontaine Chevalier Robin Masson Sanchez Gérard Nguyen Boyer Denis Lemaire Duval Joly Gautier Roger Roche Roy Noël Meyer Lucas Meunier Jean Pérez Marchand Dufour Blanchard Marie Barbier Brun Dumas Brunet Schmitt Leroux Colin Fernandez Pierre Renard Arnaud Rolland Caron Aubert Giraud Leclerc Vidal Bourgeois Renaud Lemoine Picard Gaillard Philippe Leclercq Lacroix Fabre Dupuis Olivier Rodriguez Da-Silva Hubert Louis Charles Guillot Rivière Le-Gall Guillaume Adam Rey Moulin Gonzalez Berger Lecomte Menard Fleury Deschamps Carpentier Julien Benoit Paris Maillard Marchetti Haddad Benali Ouedraogo Kone Diallo Traoré Nowak Kowalski Costa Ferreira Pereira Tran Le Huang Rossi Esposito Delacroix Vasseur Hamon Baudry Lebon Chauvin Brossard Tessier".split()
RUES = ["rue des Tilleuls", "avenue de la Gare", "rue du Moulin", "impasse des Lilas", "rue Victor Hugo", "boulevard des Écoles", "chemin des Vignes", "place de l'Église", "rue du Stade", "allée des Marronniers", "rue Pasteur", "rue de la Paix"]

def tel(r): return "01 99 00 %02d %02d" % (r.randint(0, 99), r.randint(0, 99))
def iban(r): return "FR76 0000 0000 00%02d %04d %04d %04d 0%02d" % (r.randint(0, 99), r.randint(0, 9999), r.randint(0, 9999), r.randint(0, 9999), r.randint(0, 99))
def slug(s):
    t = s.lower()
    for a, b in "àa âa äa éé èe êe ëe îi ïi ôo öo ùu ûu üu çc".replace("é", "e").split(): pass
    for a, b in zip("àâäéèêëîïôöùûüç -'", "aaaeeeeiioouuuc.."): t = t.replace(a, b)
    return t

class Sortie:
    def __init__(self, dossier): self.d = dossier; os.makedirs(dossier, exist_ok=True); self.manifest = {}
    def ecrire(self, nom, cols, lignes, doc=""):
        chemin = os.path.join(self.d, nom + ".csv")
        with open(chemin, "w", newline="", encoding="utf-8") as f:
            w = csv.writer(f, delimiter=";", quoting=csv.QUOTE_MINIMAL); w.writerow(cols)
            n = 0
            for l in lignes:
                w.writerow([l.get(c, "") if isinstance(l, dict) else l[i] for i, c in enumerate(cols)] if isinstance(l, dict) else l); n += 1
        self.manifest[nom] = {"colonnes": cols, "lignes": n, "doc": doc}
        return n

def eur(c): return "%d.%02d" % (c // 100, c % 100) if c >= 0 else "-%d.%02d" % ((-c) // 100, (-c) % 100)

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--sortie", default="../donnees"); ap.add_argument("--jour", default=date.today().isoformat())
    ap.add_argument("--graine", type=int, default=20261211)
    a = ap.parse_args()
    JOUR = date.fromisoformat(a.jour); R = random.Random(a.graine); S = Sortie(a.sortie)
    an0 = JOUR.year if JOUR.month >= 8 else JOUR.year - 1
    RENTREE = date(an0, 9, 1)
    while RENTREE.weekday() >= 5: RENTREE += timedelta(1)
    ANNEE = "%d-%d" % (an0, an0 + 1)
    ETAB = uid("etab"); 

    # ---------------- calendrier ----------------
    vacances = [(date(an0, 10, 17), date(an0, 11, 1)), (date(an0, 12, 19), date(an0 + 1, 1, 3)), (date(an0 + 1, 2, 13), date(an0 + 1, 2, 28)), (date(an0 + 1, 4, 10), date(an0 + 1, 4, 25))]
    feries = {date(an0, 11, 1), date(an0, 11, 11), date(an0, 12, 25), date(an0 + 1, 1, 1)}
    FIN_ANNEE = date(an0 + 1, 7, 3)
    def ouvre(d): return d.weekday() < 5 and d not in feries and not any(x <= d <= y for x, y in vacances)
    PERIODES = [("T1", "1er trimestre", RENTREE, date(an0, 11, 27), date(an0, 12, 8)), ("T2", "2e trimestre", date(an0, 11, 30), date(an0 + 1, 3, 5), date(an0 + 1, 3, 16)), ("T3", "3e trimestre", date(an0 + 1, 3, 8), FIN_ANNEE, FIN_ANNEE)]
    def periode_de(d):
        for c, *_ in PERIODES:
            pass
        for c, _, deb, fin, _c in PERIODES:
            if deb <= d <= fin: return c
        return "T3" if d > FIN_ANNEE else "T1"
    jours_ouvres = [RENTREE + timedelta(i) for i in range((FIN_ANNEE - RENTREE).days + 1) if ouvre(RENTREE + timedelta(i))]
    jours_passes = [d for d in jours_ouvres if d <= JOUR]

    S.ecrire("01_etablissement", ["id", "nom", "type", "statut", "contrat", "uai_fictif", "adresse", "code_postal", "commune", "telephone", "courriel", "organisme_gestion", "convention_collective", "site_web"],
             [[ETAB, "Collège-Lycée Sainte-Aurore (établissement fictif de démonstration)", "college_lycee", "prive", "association", "0990999Z", "12 rue des Tilleuls", "99000", "Aurenceville", "01 99 00 10 00", "contact@" + DOMAINE, "OGEC Sainte-Aurore (fictif)", "CCN EPNL IDCC 3218", "https://" + DOMAINE]],
             "Un seul établissement fictif ; l'UAI et le code postal sont volontairement invalides.")
    S.ecrire("02_annees_periodes", ["id", "annee", "code", "libelle", "debut", "fin", "conseil_de_classe_le", "etat"],
             [[uid("periode", c), ANNEE, c, l, d.isoformat(), f.isoformat(), cc.isoformat(), "close" if f < JOUR else ("en_cours" if d <= JOUR else "a_venir")] for c, l, d, f, cc in PERIODES],
             "Trimestres ; T1 est clos et son conseil de classe tenu à la date de référence par défaut.")
    S.ecrire("02b_calendrier", ["jour", "ouvre", "periode"], [[(RENTREE + timedelta(i)).isoformat(), int(ouvre(RENTREE + timedelta(i))), periode_de(RENTREE + timedelta(i))] for i in range((FIN_ANNEE - RENTREE).days + 1)], "Jours ouvrés, vacances, fériés.")

    # ---------------- classes ----------------
    NIV = [("6e", 4), ("5e", 4), ("4e", 4), ("3e", 4), ("2nde", 4), ("1re", 3), ("Tle", 3)]
    classes = []
    for niv, n in NIV:
        for i in range(n):
            code = {"6e": "6", "5e": "5", "4e": "4", "3e": "3", "2nde": "2", "1re": "1", "Tle": "T"}[niv] + "ABCD"[i]
            classes.append({"id": uid("classe", code), "code": code, "niveau": niv, "cycle": "college" if niv in ("6e", "5e", "4e", "3e") else "lycee"})
    S.ecrire("03_classes", ["id", "code", "niveau", "cycle", "annee", "effectif_cible"], [[c["id"], c["code"], c["niveau"], c["cycle"], ANNEE, 24] for c in classes], "26 classes, 6e à terminale générale.")

    # ---------------- matières et emploi du temps ----------------
    MAT = {"FR": "Français", "MA": "Mathématiques", "HG": "Histoire-géographie", "AN": "Anglais LV1", "ES": "Espagnol LV2", "SV": "SVT", "PC": "Physique-chimie", "TE": "Technologie", "MU": "Éducation musicale", "AP": "Arts plastiques", "EP": "EPS", "SE": "SES", "PH": "Philosophie", "SN": "SNT / NSI", "EM": "EMC", "LA": "Latin", "HU": "HLP / HGGSP"}
    PROG = {"6e": {"FR": 5, "MA": 4, "HG": 3, "AN": 4, "SV": 1, "PC": 1, "TE": 1, "MU": 1, "AP": 1, "EP": 4},
            "5e": {"FR": 4, "MA": 4, "HG": 3, "AN": 3, "ES": 3, "SV": 1, "PC": 2, "TE": 1, "MU": 1, "AP": 1, "EP": 3},
            "4e": {"FR": 4, "MA": 4, "HG": 3, "AN": 3, "ES": 3, "SV": 2, "PC": 2, "TE": 2, "MU": 1, "AP": 1, "EP": 3},
            "3e": {"FR": 4, "MA": 4, "HG": 3, "AN": 3, "ES": 3, "SV": 1, "PC": 2, "TE": 2, "AP": 1, "EP": 3},
            "2nde": {"FR": 4, "MA": 4, "HG": 3, "AN": 3, "ES": 3, "SE": 2, "SV": 1, "PC": 3, "SN": 1, "EP": 2, "EM": 1},
            "1re": {"FR": 4, "HG": 3, "AN": 3, "ES": 2, "EP": 2, "EM": 1},
            "Tle": {"PH": 4, "HG": 3, "AN": 3, "ES": 2, "EP": 2, "EM": 1}}
    # spécialités : blocs transversaux de niveau
    SPE = {"1re": [("MA-S", "Mathématiques spé", 0), ("HU-S", "HGGSP", 0), ("SV-S", "SVT spé", 0), ("PC-S", "Physique-chimie spé", 1), ("SE-S", "SES spé", 1), ("SN-S", "NSI", 1), ("AN-S", "LLCE Anglais", 2), ("MA-S2", "Mathématiques spé (2e groupe)", 2), ("HU-S2", "HGGSP (2e groupe)", 2)],
           "Tle": [("MA-S", "Mathématiques spé", 0), ("HU-S", "HGGSP", 0), ("SV-S", "SVT spé", 0), ("PC-S", "Physique-chimie spé", 1), ("SE-S", "SES spé", 1), ("SN-S", "NSI", 1), ("AN-S", "LLCE Anglais", 2), ("MA-S2", "Mathématiques spé (2e groupe)", 2), ("HU-S2", "HGGSP (2e groupe)", 2)]}
    SPE_H = {"1re": 4, "Tle": 6}
    CRENEAUX = [("M1", "08:00", "08:55"), ("M2", "09:00", "09:55"), ("M3", "10:10", "11:05"), ("M4", "11:10", "12:05"), ("S1", "13:25", "14:20"), ("S2", "14:25", "15:20"), ("S3", "15:35", "16:30"), ("S4", "16:35", "17:30")]
    JOURS = ["lundi", "mardi", "mercredi", "jeudi", "vendredi"]

    # enseignants : charge max 18 h
    charge_mat = {}
    for c in classes:
        for m, h in PROG[c["niveau"]].items(): charge_mat[m] = charge_mat.get(m, 0) + h
    for niv in ("1re", "Tle"):
        for code, lib, bloc in SPE[niv]:
            k = code.split("-")[0] + "_SPE"; charge_mat[k] = charge_mat.get(k, 0) + SPE_H[niv]
    profs = []; prof_par_mat = {}
    prenoms_usage = set()
    def nouveau_nom(sexe):
        while True:
            p = R.choice(PRENOMS_F if sexe == "F" else PRENOMS_M); n = R.choice(NOMS)
            if (p, n) not in prenoms_usage: prenoms_usage.add((p, n)); return p, n
    for m, tot in sorted(charge_mat.items()):
        nb = max(1, math.ceil(tot / 17.0))
        for i in range(nb):
            sexe = R.choice("FM"); p, n = nouveau_nom(sexe)
            profs.append({"id": uid("prof", m, i), "prenom": p, "nom": n, "sexe": sexe, "matiere": m, "charge": 0}); prof_par_mat.setdefault(m, []).append(profs[-1])
    # affectation prof <- (classe, matière) équilibrée
    aff = {}
    for c in classes:
        for m, h in PROG[c["niveau"]].items():
            cand = min(prof_par_mat[m], key=lambda p: p["charge"]); cand["charge"] += h; aff[(c["code"], m)] = cand
    spe_prof = {}

    # salles
    salles = [("S%02d" % i, "Salle %d" % (100 + i), "banalisee") for i in range(1, 29)] + [("L1", "Labo sciences 1", "labo"), ("L2", "Labo sciences 2", "labo"), ("L3", "Labo sciences 3", "labo"), ("I1", "Salle informatique 1", "info"), ("I2", "Salle informatique 2", "info"), ("MU", "Salle de musique", "musique"), ("AP", "Salle d'arts", "arts"), ("TE", "Salle de technologie", "techno"), ("G1", "Gymnase", "sport"), ("G2", "Plateau extérieur", "sport"), ("G3", "Salle de danse", "sport")]
    TYPE_SALLE = {"SV": "labo", "PC": "labo", "SV_SPE": "labo", "PC_SPE": "labo", "SN": "info", "SN_SPE": "info", "MU": "musique", "AP": "arts", "TE": "techno", "EP": "sport"}
    # Places assises en cours ; sans capacité, aucune salle de remplacement n'est proposée (réservations d'examen).
    CAPACITE = {"banalisee": 36, "labo": 24, "info": 24, "musique": 30, "arts": 30, "techno": 30, "sport": 100}
    S.ecrire("04_salles", ["id", "code", "libelle", "type", "capacite"], [[uid("salle", c), c, l, t, CAPACITE[t]] for c, l, t in salles])
    S.ecrire("05_matieres", ["code", "libelle"], [[k, v] for k, v in MAT.items()])

    occ_prof, occ_classe, occ_salle, occ_groupe = set(), set(), set(), set()
    seances = []  # (classe_code|None, groupe_code|None, matiere, prof, salle, jour_idx, creneau_idx)
    def salle_libre(typ, j, s):
        for sc, lib, t in salles:
            if t == typ and (sc, j, s) not in occ_salle: return sc
        return None
    def ok_creneau(niv, j, s):
        if niv in ("6e", "5e", "4e", "3e") and j == 2 and s >= 4: return False
        return True
    # blocs de spécialités
    BLOC_SLOTS = {}
    for niv in ("1re", "Tle"):
        H = SPE_H[niv]; essais = 0
        for b in range(3):
            while True:
                essais += 1
                # un bloc = H créneaux répartis sur 2 à 3 jours, mêmes créneaux pour tous les parcours du bloc
                slots = set()
                while len(slots) < H:
                    j = R.randrange(5); s = R.choice([0, 1, 2, 3, 4, 5, 6])
                    if not ok_creneau(niv, j, s): continue
                    slots.add((j, s))
                if all((niv, j, s) not in occ_groupe for j, s in slots): break
            for j, s in slots: occ_groupe.add((niv, j, s))
            BLOC_SLOTS[(niv, b)] = sorted(slots)
    for niv in ("1re", "Tle"):
        for code, lib, bloc in SPE[niv]:
            km = code.split("-")[0] + "_SPE"; slots = BLOC_SLOTS[(niv, bloc)]
            libres_p = [p for p in prof_par_mat[km] if all((p["id"], jj, ss) not in occ_prof for jj, ss in slots)]
            if libres_p: pr = min(libres_p, key=lambda p: p["charge"])
            else:
                sexe = R.choice("FM"); pn, nn = nouveau_nom(sexe); pr = {"id": uid("prof", km, len(prof_par_mat[km])), "prenom": pn, "nom": nn, "sexe": sexe, "matiere": km, "charge": 0}
                profs.append(pr); prof_par_mat[km].append(pr)
            pr["charge"] += SPE_H[niv]; spe_prof[(niv, code)] = pr
            for (jj, ss) in slots:
                occ_prof.add((pr["id"], jj, ss))
                typ = TYPE_SALLE.get(km, "banalisee"); sc = salle_libre(typ, jj, ss) or salle_libre("banalisee", jj, ss)
                occ_salle.add((sc, jj, ss)); seances.append((None, niv + "|" + code, code.split("-")[0], pr, sc, jj, ss))
    for c in classes:
        niv = c["niveau"]
        for (j, s) in [(j, s) for (n, j, s) in occ_groupe if n == niv]: occ_classe.add((c["code"], j, s))
    for c in classes:
        niv = c["niveau"]
        for m, h in PROG[niv].items():
            pr = aff[(c["code"], m)]; typ = TYPE_SALLE.get(m, "banalisee"); pose = 0; essais = 0
            while pose < h and essais < 4000:
                essais += 1
                j = R.randrange(5); s = R.randrange(8)
                if not ok_creneau(niv, j, s): continue
                if (c["code"], j, s) in occ_classe or (pr["id"], j, s) in occ_prof: continue
                # pas plus de 2 h de la même matière le même jour
                if sum(1 for x in seances if x[0] == c["code"] and x[2] == m and x[5] == j) >= (2 if m == "EP" else 1): continue
                if m == "EP":
                    if pose < h - 1 and s % 4 != 3 and (c["code"], j, s + 1) not in occ_classe and (pr["id"], j, s + 1) not in occ_prof and ok_creneau(niv, j, s + 1) and s + 1 < 8 and h - pose >= 2:
                        sl = [s, s + 1]
                    else: sl = [s]
                else: sl = [s]
                sc = None
                for ss in sl:
                    sc = salle_libre(typ, j, ss) or salle_libre("banalisee", j, ss)
                    if sc is None: break
                if sc is None: continue
                for ss in sl:
                    scc = salle_libre(typ, j, ss) or salle_libre("banalisee", j, ss)
                    occ_classe.add((c["code"], j, ss)); occ_prof.add((pr["id"], j, ss)); occ_salle.add((scc, j, ss)); seances.append((c["code"], None, m, pr, scc, j, ss)); pose += 1
    # sorties enseignants et groupes
    PREFIXE = {"FR": "Lettres", "MA": "Maths", "HG": "HG", "AN": "Anglais", "ES": "Espagnol", "SV": "SVT", "PC": "PC", "TE": "Techno", "MU": "Musique", "AP": "Arts", "EP": "EPS", "SE": "SES", "PH": "Philo", "SN": "NSI", "EM": "HG", "LA": "Latin", "HU": "HG"}
    S.ecrire("06_edt_creneaux", ["id", "classe", "groupe", "matiere", "enseignant_id", "salle", "jour", "creneau", "debut", "fin"],
             [[uid("edt", i), x[0] or "", x[1] or "", x[2], x[3]["id"], x[4], JOURS[x[5]], CRENEAUX[x[6]][0], CRENEAUX[x[6]][1], CRENEAUX[x[6]][2]] for i, x in enumerate(seances)],
             "Emploi du temps hebdomadaire type, sans conflit de professeur, de classe ni de salle (vérifié par verifier_demo.py).")
    # ---------------- personnels ----------------
    personnels = []  # id, prenom, nom, sexe, fonction, profil, employeur, nature, quotite, matiere
    perso_hooks = {}
    def add_pers(key, prenom, nom, sexe, fonction, profil, employeur, nature, quotite=100, matiere=""):
        pid = uid("pers", key); personnels.append(dict(id=pid, prenom=prenom, nom=nom, sexe=sexe, fonction=fonction, profil=profil, employeur=employeur, nature=nature, quotite=quotite, matiere=matiere)); return pid
    fixes = [("direction", "Hélène", "Vasseur", "F", "Cheffe d'établissement", "direction", "organisme_gestion", "salarie_organisme"),
             ("adjoint", "Bertrand", "Lacombe", "M", "Directeur adjoint (collège)", "direction", "organisme_gestion", "salarie_organisme"),
             ("adjointe_lycee", "Sandrine", "Tessier", "F", "Directrice adjointe (lycée)", "direction", "organisme_gestion", "salarie_organisme"),
             ("cpe1", "Karim", "Ouedraogo", "M", "CPE collège", "cpe", "organisme_gestion", "salarie_organisme"),
             ("cpe2", "Nadia", "Berthier", "F", "CPE lycée", "cpe", "organisme_gestion", "salarie_organisme"),
             ("secretaire", "Mireille", "Garnier", "F", "Secrétaire de direction", "administratif", "organisme_gestion", "salarie_organisme"),
             ("accueil", "Josiane", "Pellerin", "F", "Accueil", "administratif", "organisme_gestion", "salarie_organisme"),
             ("scolarite", "Patrick", "Mounier", "M", "Secrétaire scolarité", "administratif", "organisme_gestion", "salarie_organisme"),
             ("comptable", "Florence", "Daubigny", "F", "Comptable", "compta", "organisme_gestion", "salarie_organisme"),
             ("gestionnaire", "Olivier", "Brémond", "M", "Gestionnaire (RH et paie)", "compta", "organisme_gestion", "salarie_organisme"),
             ("infirmiere", "Valérie", "Casanova", "F", "Infirmière scolaire", "infirmerie", "organisme_gestion", "salarie_organisme"),
             ("psy", "Élodie", "Marchal", "F", "Psychologue scolaire", "psy", "organisme_gestion", "salarie_organisme"),
             ("cdi", "Thierry", "Aubry", "M", "Documentaliste", "administratif", "organisme_gestion", "salarie_organisme"),
             ("aed1", "Yanis", "Belkacem", "M", "Assistant d'éducation", "vie_scolaire", "organisme_gestion", "aed"),
             ("aed2", "Mélanie", "Couturier", "F", "Assistante d'éducation", "vie_scolaire", "organisme_gestion", "aed"),
             ("aed3", "Anthony", "Pichon", "M", "Assistant d'éducation (internat)", "vie_scolaire", "organisme_gestion", "aed"),
             ("aesh1", "Sylvie", "Rémy", "F", "AESH", "vie_scolaire", "organisme_gestion", "aesh"),
             ("aesh2", "Carole", "Vidal", "F", "AESH", "vie_scolaire", "organisme_gestion", "aesh"),
             ("agent1", "Joël", "Fabien", "M", "Agent d'entretien", "agent", "organisme_gestion", "salarie_organisme"),
             ("agent2", "Rosa", "Pinto", "F", "Agente d'entretien", "agent", "organisme_gestion", "salarie_organisme"),
             ("cuisine1", "Gilles", "Lebrun", "M", "Chef de cuisine", "agent", "organisme_gestion", "salarie_organisme"),
             ("cuisine2", "Nathalie", "Perrot", "F", "Aide de cuisine", "agent", "organisme_gestion", "salarie_organisme"),
             ("pastorale", "Guillaume", "Aumont", "M", "Animateur en pastorale", "vie_scolaire", "organisme_gestion", "salarie_organisme"),
             ("apprenti", "Jade", "Colas", "F", "Apprentie administration", "administratif", "organisme_gestion", "apprenti"),
             ("remplacant", "Hervé", "Loiseau", "M", "Surveillant remplaçant (CDD)", "vie_scolaire", "organisme_gestion", "salarie_organisme"),
             ("admin", "Technique", "Administrateur ScolIA", "M", "Administrateur de la plateforme", "admin", "organisme_gestion", "salarie_organisme"),
             ("dpo", "Isabelle", "Rochefort", "F", "Déléguée à la protection des données (externe)", "direction", "organisme_gestion", "vacataire"),
             # Jamais salarié (absent du fichier 50) : c'est lui qui valide la paie, où figurent les autres directeurs.
             ("president", "Antoine", "Delmas", "M", "Président de l'OGEC (bénévole)", "direction", "organisme_gestion", "benevole")]
    for k, p, n, sx, f, pr, em, nat in fixes: add_pers(k, p, n, sx, f, pr, em, nat, 100, "")
    for p in profs:
        pid = add_pers("prof/" + p["id"], p["prenom"], p["nom"], p["sexe"], "Professeur · " + MAT.get(p["matiere"].replace("_SPE", ""), p["matiere"]), "prof", "etat", "enseignant_contractuel", 100, p["matiere"]); p["pers_id"] = pid
    # quotités partielles
    for pers in personnels:
        if pers["fonction"].startswith("Aide de cuisine") or pers["fonction"].startswith("Agente d'entretien"): pers["quotite"] = 60
        if pers["fonction"].startswith("Assistant") and pers["nature"] == "aed": pers["quotite"] = 80
        if pers["fonction"] == "AESH": pers["quotite"] = 70
    pers_idx = {x["id"]: x for x in personnels}
    S.ecrire("07_personnels", ["id", "prenom", "nom", "sexe", "fonction", "profil", "employeur", "nature_engagement", "quotite_pct", "matiere"], [[x["id"], x["prenom"], x["nom"], x["sexe"], x["fonction"], x["profil"], x["employeur"], x["nature"], x["quotite"], x["matiere"]] for x in personnels],
             "Tous les personnels. Enseignants : employeur 'etat' (payés par l'État, jamais dans la paie ScolIA). Les autres sont salariés de l'OGEC.")
    pk = {k: uid("pers", k) for k, *_ in fixes}
    # prof principal par classe
    pp = {}
    for c in classes:
        cand = [aff[(c["code"], m)] for m in PROG[c["niveau"]] if (c["code"], m) in aff and m in ("FR", "MA", "HG", "AN", "PH")]
        pp[c["code"]] = cand[0]
    S.ecrire("08_enseignements", ["classe", "matiere", "enseignant_id", "heures_hebdo", "professeur_principal"],
             [[c["code"], m, aff[(c["code"], m)]["pers_id"], h, int(pp[c["code"]]["id"] == aff[(c["code"], m)]["id"])] for c in classes for m, h in PROG[c["niveau"]].items()], "Qui enseigne quoi à quelle classe.")
    S.ecrire("08b_groupes_specialites", ["id", "niveau", "code", "libelle", "enseignant_id", "heures_hebdo", "bloc"],
             [[uid("grp", n, c), n, c, l, spe_prof[(n, c)]["pers_id"], SPE_H[n], b] for n in ("1re", "Tle") for c, l, b in SPE[n]], "Spécialités de première et terminale (3 blocs horaires transversaux).")

    # ---------------- élèves ----------------
    eleves = []; foyers = {}
    def quotas(niv): return 25 if niv == "6e" else 24
    for c in classes:
        n = R.randint(22, 26)
        for i in range(n):
            sexe = R.choice("FM"); p = R.choice(PRENOMS_F if sexe == "F" else PRENOMS_M); nom = R.choice(NOMS)
            age = {"6e": 11, "5e": 12, "4e": 13, "3e": 14, "2nde": 15, "1re": 16, "Tle": 17}[c["niveau"]]
            an_n = an0 - age + (0 if R.random() < 0.7 else -1)
            nais = date(an_n, R.randint(1, 12), R.randint(1, 28))
            eleves.append(dict(id=uid("eleve", c["code"], i), prenom=p, nom=nom, sexe=sexe, classe=c["code"], niveau=c["niveau"], naissance=nais, foyer=None, regime=R.choices(["externe", "demi_pensionnaire", "interne"], [0.2, 0.74, 0.06])[0], hab=R.random() * 0 + R.gauss(11.7, 2.4), tags=set(), entree=RENTREE, sortie=None, i=len(eleves)))
    # personas : on surcharge les premiers élèves de classes choisies
    def persona(code, rang, prenom, nom, sexe, naissance, tags, regime=None, hab=None):
        cl = [e for e in eleves if e["classe"] == code]; e = cl[rang]
        e.update(prenom=prenom, nom=nom, sexe=sexe, naissance=naissance); e["tags"] = set(tags)
        if regime: e["regime"] = regime
        if hab is not None: e["hab"] = hab
        return e
    P = {}
    P["alix"] = persona("6A", 0, "Alix", "Delacroix-Benali", "F", date(an0 - 11, 3, 14), ["parents_separes", "refus_image", "fratrie"], "demi_pensionnaire", 12.5)
    P["noe"] = persona("4C", 0, "Noé", "Delacroix-Benali", "M", date(an0 - 13, 9, 2), ["parents_separes", "fratrie"], "demi_pensionnaire", 10.5)
    P["tom"] = persona("3B", 0, "Tom", "Garnier", "M", date(an0 - 14, 5, 21), ["absenteisme", "impayes"], "demi_pensionnaire", 8.0)
    P["ines"] = persona("2A", 0, "Inès", "Haddad", "F", date(an0 - 15, 1, 30), ["pai_asthme", "allergie_arachide", "aesh"], "demi_pensionnaire", 13.5)
    P["max"] = persona("1B", 0, "Maxime", "Roussel", "M", date(an0 - 16, 11, 8), ["discipline", "conseil_discipline"], "externe", 9.8)
    P["camille"] = persona("TA", 0, "Camille", "Perrin", "F", date(an0 - 17, 7, 17), ["interne", "boursier", "major"], "interne", 16.2)
    P["hugo"] = persona("TB", 0, "Hugo", "Lemaire", "M", date(an0 - 18, 2, 3), ["majeur"], "externe", 11.0)
    P["fa1"] = persona("5C", 0, "Clara", "Marchetti", "F", date(an0 - 12, 6, 6), ["fratrie3"], "demi_pensionnaire", 12.0)
    P["fa2"] = persona("3D", 0, "Louis", "Marchetti", "M", date(an0 - 14, 4, 12), ["fratrie3"], "demi_pensionnaire", 11.0)
    P["fa3"] = persona("2D", 0, "Éva", "Marchetti", "F", date(an0 - 15, 12, 25), ["fratrie3"], "demi_pensionnaire", 14.0)
    P["arrive"] = persona("4B", 0, "Sacha", "Bellamy", "M", date(an0 - 13, 2, 11), ["arrivee_en_cours"], "demi_pensionnaire", 11.5)
    P["pps"] = persona("3A", 0, "Lola", "Tran", "F", date(an0 - 14, 8, 8), ["pps", "tiers_temps"], "demi_pensionnaire", 12.8)
    P["sorti"] = persona("5B", 0, "Mathis", "Colin", "M", date(an0 - 12, 10, 19), ["sortie_en_cours"], "externe", 10.0)
    P["alerte"] = persona("4D", 0, "Yanis", "Kowalski", "M", date(an0 - 13, 12, 5), ["alerte_precoce"], "demi_pensionnaire", 7.5)
    P["brillant"] = persona("3C", 0, "Anaïs", "Fournier", "F", date(an0 - 14, 3, 3), ["excellence"], "demi_pensionnaire", 17.0)
    P["arrive"]["entree"] = date(an0, 11, 3)
    P["sorti"]["sortie"] = date(an0, 11, 20)
    # foyers
    fam_id = lambda k: uid("foyer", k)
    for gp in (("alix", "noe"), ("fa1", "fa2", "fa3")):
        fid = fam_id("persona-" + gp[0])
        for k in gp: P[k]["foyer"] = fid
    libres = [e for e in eleves if e["foyer"] is None]
    R.shuffle(libres); utilises = set()
    for e in libres:
        if e["id"] in utilises or e["foyer"]: continue
        if R.random() < 0.13:
            autres = [x for x in libres if x["id"] not in utilises and x["id"] != e["id"] and x["niveau"] != e["niveau"] and not x["foyer"] and not x["tags"]]
            if autres and not e["tags"]:
                x = R.choice(autres); x["nom"] = e["nom"]; fid = fam_id("frat-" + e["id"]); e["foyer"] = x["foyer"] = fid; utilises.update({e["id"], x["id"]})
    for e in eleves:
        if e["foyer"] is None: e["foyer"] = fam_id("solo-" + e["id"])
    # responsables
    foyer_membres = {}
    for e in eleves: foyer_membres.setdefault(e["foyer"], []).append(e)
    responsables = []; liens = []; foyers_rows = []
    for fid, ms in foyer_membres.items():
        nom = ms[0]["nom"]; tags = set().union(*[m["tags"] for m in ms])
        sep = "parents_separes" in tags or R.random() < 0.12
        nb = 2
        adr = "%d %s" % (R.randint(1, 98), R.choice(RUES)); cp = "99000"
        foyers_rows.append([fid, nom, adr, cp, "Aurenceville", "separes" if sep else "ensemble", tel(R)])
        for j in range(nb):
            sexe = "F" if j == 0 else "M"
            if R.random() < 0.06 and j == 1: continue
            p = R.choice(PRENOMS_F if sexe == "F" else PRENOMS_M)
            nm = nom.split("-")[0] if j == 0 or not ("Delacroix-Benali" == nom) else "Benali"
            if nom == "Delacroix-Benali": nm = "Delacroix" if j == 0 else "Benali"
            rid = uid("resp", fid, j)
            courriel = "%s.%s.%s@%s" % (slug(p), slug(nm), rid[:4], DOMAINE)
            responsables.append(dict(id=rid, foyer=fid, prenom=p, nom=nm, sexe=sexe, rang=j + 1, courriel=courriel, tel=tel(R), adr=adr if not (sep and j == 1) else "%d %s" % (R.randint(1, 98), R.choice(RUES)), profession=R.choice(["Infirmier", "Enseignant", "Artisan", "Commerçant", "Cadre", "Employé", "Agriculteur", "Ouvrier", "Technicien", "Sans emploi", "Retraité", "Chauffeur"])))
            for m in ms:
                liens.append([uid("lien", rid, m["id"]), rid, m["id"], "mere" if sexe == "F" else "pere", int(not (sep and j == 1 and False)), 1, int(j == 0), "alternee" if sep else "", int(True), int(True)])
    for e in eleves:
        if e["niveau"] in ("6e", "5e", "4e", "3e"): e["compte"] = (e["naissance"].year > an0 - 15)
    S.ecrire("09_foyers", ["id", "nom", "adresse", "code_postal", "commune", "situation", "telephone"], foyers_rows, "Foyers (unité de facturation). 'separes' = parents séparés, adresses distinctes.")
    S.ecrire("10_responsables", ["id", "foyer_id", "prenom", "nom", "sexe", "rang", "courriel", "telephone", "adresse", "profession"], [[r["id"], r["foyer"], r["prenom"], r["nom"], r["sexe"], r["rang"], r["courriel"], r["tel"], r["adr"], r["profession"]] for r in responsables], "Responsables légaux (courriels @demo.scolia.invalid).")
    S.ecrire("11_eleves", ["id", "prenom", "nom", "sexe", "date_naissance", "classe", "niveau", "regime", "foyer_id", "date_entree", "date_sortie", "etiquettes_demo", "numero_interne"],
             [[e["id"], e["prenom"], e["nom"], e["sexe"], e["naissance"].isoformat(), e["classe"], e["niveau"], e["regime"], e["foyer"], e["entree"].isoformat(), e["sortie"].isoformat() if e["sortie"] else "", ",".join(sorted(e["tags"])), "DEMO%05d" % (e["i"] + 1)] for e in eleves], "Élèves ; 'etiquettes_demo' repère les personas des scénarios.")
    S.ecrire("12_liens_responsables", ["id", "responsable_id", "eleve_id", "lien", "autorite_parentale", "responsable_legal", "payeur", "residence", "contact_urgence", "peut_recevoir_bulletin"], liens, "Lien légal (socle élève). Pour les parents séparés, résidence alternée ; la facture se partage selon la décision du foyer.")

    # inscriptions aux spécialités
    spe_insc = []
    for niv in ("1re", "Tle"):
        k = 3 if niv == "1re" else 2
        for e in [x for x in eleves if x["niveau"] == niv]:
            blocs = R.sample(range(3), k)
            choix = [R.choice([c for c, l, bb in SPE[niv] if bb == b]) for b in blocs]
            # « X-S2 » est le 2e groupe de « X-S » : jamais les deux pour un même élève. Remplacement sans
            # tirage (LLCE, même bloc) pour ne pas décaler le reste du jeu.
            choix = ["AN-S" if c.endswith("-S2") and c[:-1] in choix else c for c in choix]
            for c in choix:
                spe_insc.append([uid("spe", e["id"], c), e["id"], niv, c])
    S.ecrire("13_eleves_specialites", ["id", "eleve_id", "niveau", "groupe_code"], spe_insc, "Choix de spécialités (1 par bloc ; 3 en première, 2 en terminale).")
    spe_par_eleve = {}
    for _, eid, niv, c in spe_insc: spe_par_eleve.setdefault(eid, []).append(c)
    S.ecrire("13b_inscriptions", ["id", "eleve_id", "annee", "classe", "regime", "date_entree", "date_sortie", "motif_sortie"], [[uid("insc", e["id"], ANNEE), e["id"], ANNEE, e["classe"], e["regime"], e["entree"].isoformat(), e["sortie"].isoformat() if e["sortie"] else "", "depart_etablissement" if e["sortie"] else ""] for e in eleves])

    # ---------------- comptes ----------------
    comptes = []
    for pers in personnels:
        em = "%s.%s@%s" % (slug(pers["prenom"]), slug(pers["nom"]), DOMAINE)
        if pers["fonction"].startswith("Administrateur"): em = "admin@" + DOMAINE
        pers["courriel"] = em
        comptes.append([uid("compte", pers["id"]), em, pers["profil"], "personnel", pers["id"], MDP_DEMO, 1 if pers["profil"] in ("admin", "direction", "compta") else 0])
    for r in responsables: comptes.append([uid("compte", r["id"]), r["courriel"], "famille", "responsable", r["id"], MDP_DEMO, 0])
    for e in eleves:
        if e["niveau"] in ("2nde", "1re", "Tle") or e.get("compte"): comptes.append([uid("compte", e["id"]), "%s.%s.%s@%s" % (slug(e["prenom"]), slug(e["nom"]), e["id"][:4], DOMAINE), "eleve", "eleve", e["id"], MDP_DEMO, 0])
    S.ecrire("14_comptes", ["id", "courriel", "profil", "type_sujet", "sujet_id", "mot_de_passe_demo", "totp_requis"], comptes, "Comptes de démo ; mot de passe unique fictif ; le chargeur doit le hacher (Argon2id).")

    # ---------------- évaluations et notes ----------------
    nb_h = {}
    for c in classes:
        for m, h in PROG[c["niveau"]].items(): nb_h[(c["code"], m)] = h
    eleves_classe = {}
    for e in eleves: eleves_classe.setdefault(e["classe"], []).append(e)
    off = {}
    def offset(eid, m): 
        k = (eid, m)
        if k not in off: off[k] = R.gauss(0, 1.6)
        return off[k]
    evals = []; notes = []; apps = []
    def jour_ouvre_entre(d1, d2, idx, tot):
        l = [d for d in jours_ouvres if d1 <= d <= d2]
        return l[min(len(l) - 1, int((idx + 0.5) * len(l) / tot))]
    def faire_eval(code_cible, mat, prof, d, per, titre, coef, membres, is_groupe=False):
        eid = uid("eval", code_cible, mat, d.isoformat(), titre)
        evals.append([eid, code_cible, mat, prof, d.isoformat(), per, titre, coef, 20, "groupe" if is_groupe else "classe"])
        for e in membres:
            if e["entree"] > d or (e["sortie"] and e["sortie"] < d): continue
            if R.random() < 0.025: notes.append([uid("note", eid, e["id"]), eid, e["id"], "", "absent"]); continue
            v = e["hab"] + offset(e["id"], mat) + R.gauss(0, 1.9)
            if "excellence" in e["tags"]: v += 1.5
            v = max(0.0, min(20.0, round(v * 2) / 2)); notes.append([uid("note", eid, e["id"]), eid, e["id"], "%.1f" % v, "note"])
    TITRES = ["Contrôle de connaissances", "Évaluation de séquence", "Devoir surveillé", "Interrogation écrite", "Exposé / oral", "Travail à la maison", "Évaluation de compétences"]
    for c in classes:
        for m, h in PROG[c["niveau"]].items():
            pr = aff[(c["code"], m)]
            for (pc, lib, deb, fin, _c) in PERIODES:
                if deb > JOUR: continue
                lim = min(fin, JOUR - timedelta(1))
                if lim < deb: continue
                n = 3 if h >= 3 else 2
                if pc != "T1": n = 1 if (lim - deb).days < 25 else 2
                for k in range(n):
                    d = jour_ouvre_entre(deb, lim, k, n)
                    faire_eval(c["code"], m, pr["pers_id"], d, pc, R.choice(TITRES), R.choice([1, 1, 2]) if k == n - 1 else 1, eleves_classe[c["code"]])
    for niv in ("1re", "Tle"):
        for code, lib, bloc in SPE[niv]:
            pr = spe_prof[(niv, code)]; membres = [e for e in eleves if e["niveau"] == niv and code in spe_par_eleve.get(e["id"], [])]
            for (pc, lb, deb, fin, _c) in PERIODES:
                if deb > JOUR: continue
                lim = min(fin, JOUR - timedelta(1))
                if lim < deb: continue
                n = 3 if pc == "T1" else 1
                for k in range(n): faire_eval(niv + "|" + code, code.split("-")[0] + "_SPE", pr["pers_id"], jour_ouvre_entre(deb, lim, k, n), pc, R.choice(TITRES), 1 if k < n - 1 else 2, membres, True)
    # écart personas : Tom, Yanis en baisse ; Camille haut
    S.ecrire("15_evaluations", ["id", "cible", "matiere", "enseignant_id", "date", "periode", "titre", "coefficient", "bareme", "type_cible"], evals, "Évaluations ; cible = code de classe ou 'niveau|groupe'.")
    S.ecrire("16_notes", ["id", "evaluation_id", "eleve_id", "valeur", "statut"], notes, "Notes sur 20 ; statut 'absent' = non noté.")
    # moyennes T1 et appréciations
    ev_idx = {e[0]: e for e in evals}
    from collections import defaultdict
    acc = defaultdict(lambda: [0.0, 0.0])
    for nid, eid, el, val, st in notes:
        ev = ev_idx[eid]
        if st != "note" or ev[5] != "T1": continue
        acc[(el, ev[2])][0] += float(val) * ev[7]; acc[(el, ev[2])][1] += ev[7]
    moy_mat = {k: v[0] / v[1] for k, v in acc.items() if v[1]}
    def appr(m, mx):
        if m >= 16: return R.choice(["Excellent trimestre, félicitations.", "Résultats remarquables, continuez ainsi.", "Élève moteur, travail très sérieux."])
        if m >= 14: return R.choice(["Très bon trimestre.", "Travail sérieux et régulier.", "De bons résultats, à consolider à l'oral."])
        if m >= 12: return R.choice(["Résultats satisfaisants.", "Bon ensemble, peut viser plus haut.", "Participation à développer."])
        if m >= 10: return R.choice(["Résultats moyens, plus de régularité attendue.", "Des acquis fragiles à retravailler.", "Doit s'investir davantage."])
        return R.choice(["Résultats insuffisants, un suivi est nécessaire.", "Trop de lacunes : rendez-vous proposé avec la famille.", "Travail trop irrégulier, une aide est proposée."])
    for (el, m), v in sorted(moy_mat.items()):
        apps.append([uid("appr", el, m, "T1"), el, m, "T1", "%.2f" % v, appr(v, 20)])
    S.ecrire("17_appreciations_T1", ["id", "eleve_id", "matiere", "periode", "moyenne", "appreciation"], apps, "Moyennes et appréciations du 1er trimestre (conseil de classe tenu).")
    # moyenne générale + décision du conseil
    mg = defaultdict(list)
    for (el, m), v in moy_mat.items(): mg[el].append(v)
    decs = []
    for el, vs in mg.items():
        g = sum(vs) / len(vs)
        d = "felicitations" if g >= 16 else ("compliments" if g >= 14 else ("encouragements" if g >= 12 else ("aucune" if g >= 10 else "mise_en_garde_travail")))
        decs.append([uid("conseil", el, "T1"), el, "T1", "%.2f" % g, d])
    S.ecrire("18_conseil_de_classe_T1", ["id", "eleve_id", "periode", "moyenne_generale", "decision"], decs, "Décision du conseil de classe T1 (dérivée des moyennes).")

    # ---------------- assiduité ----------------
    seances_classe = {}
    for x in seances:
        if x[0]: seances_classe.setdefault(x[0], []).append(x)
    absences = []; retards = []
    def creer_abs(e, d, s_deb, s_fin, motif, just, src="appel"):
        absences.append([uid("abs", e["id"], d.isoformat(), s_deb), e["id"], d.isoformat(), CRENEAUX[s_deb][1], CRENEAUX[s_fin][2], motif, just, src])
    for e in eleves:
        deb = max(RENTREE, e["entree"]); fin = min(JOUR, e["sortie"] or JOUR)
        taux = 0.012
        if "absenteisme" in e["tags"]: taux = 0.20
        if "alerte_precoce" in e["tags"]: taux = 0.09
        if "pai_asthme" in e["tags"]: taux = 0.03
        for d in [x for x in jours_passes if deb <= x <= fin]:
            if R.random() < taux:
                demi = R.choice(["matin", "apres_midi", "journee"])
                s0, s1 = {"matin": (0, 3), "apres_midi": (4, 7), "journee": (0, 7)}[demi]
                if "absenteisme" in e["tags"]: just_p = [0.15, 0.20, 0.65]
                else: just_p = [0.55, 0.25, 0.20]
                just = R.choices(["justifiee", "en_attente", "non_justifiee"], just_p)[0]
                if d >= JOUR - timedelta(5) and just == "non_justifiee" and "absenteisme" not in e["tags"]: just = "en_attente"
                motif = {"justifiee": R.choice(["maladie", "rendez_vous_medical", "evenement_familial", "transport"]), "en_attente": "", "non_justifiee": ""}[just]
                creer_abs(e, d, s0, s1, motif, just)
            elif R.random() < 0.012:
                retards.append([uid("ret", e["id"], d.isoformat()), e["id"], d.isoformat(), CRENEAUX[R.choice([0, 0, 0, 4])][1], R.choice([3, 5, 8, 10, 15]), R.choice(["transport", "", "reveil", ""]), R.choice(["justifie", "non_justifie"])])
    # L'histoire de la démo demande 14 absences non justifiées pour Tom quel que soit le jour joué : on complète sans
    # tirage (le reste du jeu ne bouge pas), en remontant depuis la semaine précédente.
    tom = next(e for e in eleves if "absenteisme" in e["tags"])
    prises = {a[2] for a in absences if a[1] == tom["id"]}
    manque = 14 - sum(1 for a in absences if a[1] == tom["id"] and a[6] == "non_justifiee")
    for d in sorted((x for x in jours_passes if x < JOUR - timedelta(5) and x.isoformat() not in prises), reverse=True)[:max(0, manque)]:
        creer_abs(tom, d, 0, 3, "", "non_justifiee")
    S.ecrire("19_absences", ["id", "eleve_id", "date", "debut", "fin", "motif", "statut_justification", "source"], absences, "Absences (demi-journées ou créneaux). Tom Garnier dépasse le seuil de signalement.")
    S.ecrire("20_retards", ["id", "eleve_id", "date", "heure", "minutes", "motif", "statut"], retards)

    # ---------------- discipline ----------------
    SANCT = ["observation_carnet", "retenue", "travail_supplementaire", "exclusion_de_cours", "avertissement_conduite", "exclusion_temporaire", "conseil_de_discipline"]
    INC = ["Bavardages répétés", "Oubli de matériel répété", "Insolence envers un adulte", "Téléphone utilisé en classe", "Bagarre dans la cour", "Dégradation de matériel", "Refus de travailler", "Retard répété", "Propos déplacés en ligne", "Plagiat lors d'un devoir"]
    inc_rows = []; sanc_rows = []
    cand = [e for e in eleves if not e["tags"]]
    for k in range(34):
        e = R.choice(cand); d = R.choice(jours_passes[5:]); t = R.choice(INC)
        iid = uid("inc", k); gravite = R.choices([1, 2, 3], [0.6, 0.3, 0.1])[0]
        inc_rows.append([iid, e["id"], d.isoformat(), R.choice(list(pk.values())[0:1] + [p["pers_id"] for p in profs[:20]]), t, gravite, "clos" if (JOUR - d).days > 7 else "en_cours"])
        sanc_rows.append([uid("sanc", iid), iid, SANCT[min(gravite * 2 - 1 + R.randint(-1, 0), 4)], d.isoformat(), "executee" if (JOUR - d).days > 7 else "planifiee"])
    mx = P["max"]
    for k, (jd, t, g) in enumerate([(25, "Insolence envers un adulte", 2), (14, "Dégradation de matériel", 3), (5, "Bagarre dans la cour", 3)]):
        d = JOUR - timedelta(jd)
        while not ouvre(d): d -= timedelta(1)
        iid = uid("inc-max", k); inc_rows.append([iid, mx["id"], d.isoformat(), pk["cpe2"], t, g, "clos" if k < 2 else "en_cours"])
        sanc_rows.append([uid("sanc", iid), iid, ["exclusion_de_cours", "exclusion_temporaire", "conseil_de_discipline"][k], d.isoformat(), "executee" if k < 2 else "planifiee"])
    S.ecrire("21_incidents_discipline", ["id", "eleve_id", "date", "signale_par", "faits", "gravite", "statut"], inc_rows, "Incidents. Maxime Roussel : 3 incidents, conseil de discipline planifié (scénario direction).")
    S.ecrire("22_sanctions", ["id", "incident_id", "type", "date", "statut"], sanc_rows)

    # ---------------- santé ----------------
    sante = []; pai = []
    for e in eleves:
        if e["classe"][0] and R.random() < 0.05 and not e["tags"]:
            sante.append([uid("passage", e["id"]), e["id"], R.choice(jours_passes).isoformat(), R.choice(["mal de tête", "mal au ventre", "petite blessure à la récréation", "malaise léger", "fièvre"]), R.choice(["repos 30 min puis retour en classe", "parents prévenus, sortie anticipée", "soin local, retour en classe", "paracétamol sur autorisation parentale"])])
    for k, e in ((1, P["ines"]),):
        pai.append([uid("pai", e["id"]), e["id"], "asthme", "ventoline en cas de crise ; EPS adaptée", "arachide (allergie alimentaire : menu sans arachide)", an0 + 1, "actif"])
    sante.append([uid("passage", P["ines"]["id"], 1), P["ines"]["id"], (JOUR - timedelta(9)).isoformat(), "gêne respiratoire à l'effort", "ventoline administrée, repos, retour en classe"])
    S.ecrire("23_sante_passages", ["id", "eleve_id", "date", "motif_declare", "conduite_tenue"], sante, "Passages à l'infirmerie (fictifs, bénins).")
    S.ecrire("24_sante_pai", ["id", "eleve_id", "pathologie", "protocole", "alimentaire", "valide_jusqu_annee", "statut"], pai)

    # ---------------- cahier de textes, annonces, messages, agenda ----------------
    ct = []
    for c in classes[:6]:
        for x in [y for y in seances_classe.get(c["code"], []) if y[2] in ("FR", "MA", "HG")][:6]:
            d = R.choice(jours_passes[-12:]); ct.append([uid("ct", c["code"], x[2], d.isoformat()), c["code"], x[2], x[3]["pers_id"], d.isoformat(), R.choice(["Chapitre en cours : correction des exercices", "Introduction du nouveau chapitre", "Séance de révision avant évaluation", "Travail en autonomie sur document"]), R.choice(["Apprendre la leçon", "Exercices p. 45 n°3 à 7", "Préparer l'exposé", "Relire le chapitre", ""]), (d + timedelta(R.choice([2, 3, 7]))).isoformat()])
    S.ecrire("25_cahier_de_textes", ["id", "classe", "matiere", "enseignant_id", "date", "contenu", "travail_a_faire", "pour_le"], ct)
    ann = [[uid("ann", i), t, c, (JOUR - timedelta(j)).isoformat(), aud, auteur] for i, (t, c, j, aud, auteur) in enumerate([
        ("Réunion parents-professeurs du 3e trimestre", "Les rendez-vous s'ouvrent à partir de lundi sur l'ENT.", 2, "familles", pk["secretaire"]),
        ("Marché de Noël de l'établissement", "Venez nombreux le samedi 12 décembre ; bénévoles bienvenus.", 4, "tous", pk["pastorale"]),
        ("Grève de transport scolaire : consignes", "Les élèves peuvent rester en permanence ; les absences seront justifiées sur l'ENT.", 6, "familles", pk["adjoint"]),
        ("Calendrier des conseils de classe T2", "Mis à jour ; voir l'agenda.", 8, "personnels", pk["direction"]),
        ("Inscriptions Parcoursup : rappel", "Date limite de validation des vœux : voir le calendrier national.", 10, "eleves", pk["adjointe_lycee"]),
        ("Menu de la semaine", "Menu végétarien le jeudi ; allergènes affichés.", 1, "tous", pk["cuisine1"])])]
    S.ecrire("26_annonces", ["id", "titre", "contenu", "publie_le", "audience", "auteur_id"], ann)
    msgs = []
    for i, (e, de, a_, obj, txt, j) in enumerate([
        (P["tom"], "resp", pk["cpe1"], "Absences de Tom", "Bonjour, Tom était malade lundi et mardi, certificat à suivre. Cordialement.", 6),
        (P["alix"], "resp", [p["pers_id"] for p in profs if p["matiere"] == "FR"][0], "Question sur le devoir de lettres", "Bonjour, Alix a un doute sur la consigne du devoir pour jeudi.", 3),
        (P["max"], "pers", None, "Convocation au conseil de discipline", "Madame, Monsieur, vous êtes convoqué(e) au conseil de discipline concernant Maxime.", 2),
        (P["ines"], "resp", pk["infirmiere"], "Renouvellement du PAI", "Le médecin a renouvelé l'ordonnance, document joint.", 11)]):
        resp = [r for r in responsables if r["foyer"] == e["foyer"]][0]
        msgs.append([uid("msg", i), resp["id"] if de == "resp" else a_ or pk["direction"], (a_ if de == "resp" else resp["id"]), obj, txt, (JOUR - timedelta(j)).isoformat(), "lu" if j > 5 else "non_lu"])
    S.ecrire("27_messages", ["id", "expediteur_id", "destinataire_id", "objet", "corps", "date", "statut"], msgs, "Messages d'amorce (le reste se crée pendant la démo).")
    rdv = []
    for i in range(14):
        e = R.choice(eleves); resp = [r for r in responsables if r["foyer"] == e["foyer"]][0]
        d = JOUR + timedelta(R.randint(2, 15))
        while d.weekday() >= 5: d += timedelta(1)
        rdv.append([uid("rdv", i), resp["id"], e["id"], R.choice([p["pers_id"] for p in profs]), d.isoformat(), "%02d:%02d" % (R.choice([17, 18]), R.choice([0, 15, 30, 45])), "reunion_parents_profs"])
    S.ecrire("28_rendez_vous", ["id", "responsable_id", "eleve_id", "personnel_id", "date", "heure", "type"], rdv)
    S.ecrire("29_agenda_evenements", ["id", "titre", "date", "debut", "fin", "audience"], [[uid("evt", i), t, (JOUR + timedelta(j)).isoformat(), d1, d2, au] for i, (t, j, d1, d2, au) in enumerate([("Marché de Noël", 1, "10:00", "17:00", "tous"), ("Conseil d'administration OGEC", 9, "18:30", "20:30", "direction"), ("Conseils de classe T2 (3e)", 60, "17:00", "19:00", "personnels"), ("Sortie au musée (4C)", 5, "08:30", "16:30", "classe 4C"), ("Réunion parents-profs", 24, "17:00", "20:00", "familles"), ("Journée portes ouvertes", 50, "09:00", "16:00", "tous")])])

    # ---------------- tarifs, factures, règlements ----------------
    TARIFS = {"contribution": {"college": 5400, "lycee": 6900}, "repas_unit": 450, "internat_mensuel": 38000, "frais_dossier": 3000}
    ARTICLES = [["A-CONTRIB-C", "Contribution des familles — collège", "706100", 5400, "mois"], ["A-CONTRIB-L", "Contribution des familles — lycée", "706100", 6900, "mois"], ["A-REPAS", "Repas (demi-pension, au forfait)", "706200", 450, "repas"], ["A-INTERNAT", "Internat (forfait mensuel)", "706300", 38000, "mois"], ["A-DOSSIER", "Frais de dossier", "706400", 3000, "unique"], ["A-FRATRIE", "Réduction fratrie", "709000", 0, "pourcentage"], ["A-BOURSE", "Bourse nationale (déduction)", "441000", 0, "montant"]]
    S.ecrire("30_facturation_articles", ["code", "libelle", "compte_produit", "prix_centimes", "unite"], ARTICLES)
    mois_fact = []
    m = date(an0, 9, 1)
    while m <= JOUR.replace(day=1): mois_fact.append(m); m = (m.replace(day=28) + timedelta(5)).replace(day=1)
    inv_rows = []; lig_rows = []; reg_rows = []; rej_rows = []; produits_mois = defaultdict(lambda: defaultdict(int)); enc_mois = defaultdict(int); rej_mois = defaultdict(int)
    num = 0; nb_repas_mois = lambda mo: sum(1 for d in jours_ouvres if d.year == mo.year and d.month == mo.month) 
    modes_famille = {}
    famille_tom = P["tom"]["foyer"]
    for fid, ms in foyer_membres.items():
        mode = R.choices(["prelevement", "virement", "cheque"], [0.78, 0.14, 0.08])[0]
        if fid == famille_tom: mode = "prelevement"
        modes_famille[fid] = mode
    MODES = {"prelevement": "Prélèvement SEPA", "virement": "Virement", "cheque": "Chèque"}
    resp_payeur = {}
    for r in responsables:
        if r["rang"] == 1: resp_payeur[r["foyer"]] = r["id"]
    for mo in mois_fact:
        em = mo.replace(day=1)
        if em.weekday() >= 5: em += timedelta(2 if em.weekday() == 5 else 1)
        if em > JOUR: continue
        for fid, ms in foyer_membres.items():
            actifs = [e for e in ms if e["entree"] <= (mo + timedelta(27)) and not (e["sortie"] and e["sortie"] < mo)]
            if not actifs: continue
            num += 1; inv = "F-%d-%06d" % (an0, num); invid = uid("facture", fid, mo.isoformat()); total = 0; lg = []
            for rang, e in enumerate(sorted(actifs, key=lambda x: x["naissance"])):
                art = "A-CONTRIB-C" if e["niveau"] in ("6e", "5e", "4e", "3e") else "A-CONTRIB-L"
                px = 5400 if art == "A-CONTRIB-C" else 6900
                if e["entree"] > mo and e["entree"].month == mo.month: px = px * (30 - e["entree"].day) // 30
                lg.append([art, "%s — %s %s" % (ARTICLES[0 if art == "A-CONTRIB-C" else 1][1], e["prenom"], mo.strftime("%m/%Y")), 1, px, e["id"], "706100"])
                if rang >= 1:
                    taux = 10 if rang == 1 else 20; lg.append(["A-FRATRIE", "Réduction fratrie %d %% — %s" % (taux, e["prenom"]), 1, -(px * taux // 100), e["id"], "709000"])
                if e["regime"] == "demi_pensionnaire" and mo > date(an0, 9, 1):
                    prev = (mo - timedelta(1)).replace(day=1); nbr = int(nb_repas_mois(prev) * 0.82) if not ("alerte_precoce" in e["tags"]) else int(nb_repas_mois(prev) * 0.7)
                    if nbr: lg.append(["A-REPAS", "Repas %s — %s" % (prev.strftime("%m/%Y"), e["prenom"]), nbr, 450, e["id"], "706200"])
                if e["regime"] == "interne": lg.append(["A-INTERNAT", "Internat — %s %s" % (e["prenom"], mo.strftime("%m/%Y")), 1, 38000, e["id"], "706300"])
                if mo == date(an0, 9, 1): lg.append(["A-DOSSIER", "Frais de dossier — %s" % e["prenom"], 1, 3000, e["id"], "706400"])
                if "boursier" in e["tags"]: lg.append(["A-BOURSE", "Bourse nationale — %s" % e["prenom"], 1, -8000, e["id"], "441000"])
            for art, lib, q, pu, eid, cpt in lg: total += q * pu
            if total <= 0: num -= 1; continue
            ech = em + timedelta(5)
            inv_rows.append([invid, inv, fid, resp_payeur[fid], em.isoformat(), ech.isoformat(), total, "emise"])
            for k, (art, lib, q, pu, eid, cpt) in enumerate(lg):
                lig_rows.append([uid("lf", invid, k), invid, art, lib, q, pu, q * pu, eid])
                produits_mois[em.strftime("%Y-%m")][cpt] += q * pu
            # règlement
            p_pay = {"prelevement": 0.95, "virement": 0.88, "cheque": 0.85}[modes_famille[fid]]
            paye = R.random() < p_pay
            if fid == famille_tom: paye = em < date(an0, 11, 1)
            if ech > JOUR: paye = False
            if paye:
                dpay = ech + timedelta(R.choice([0, 0, 1, 2, 3]) if modes_famille[fid] != "prelevement" else 0)
                if dpay <= JOUR:
                    reg_rows.append([uid("reg", invid), invid, fid, dpay.isoformat(), total, MODES[modes_famille[fid]], "rapproche" if dpay < JOUR - timedelta(3) else "a_rapprocher"]); enc_mois[dpay.strftime("%Y-%m")] += total
            elif fid == famille_tom and ech <= JOUR and em >= date(an0, 11, 1):
                dr = ech + timedelta(3)
                if dr <= JOUR:
                    reg_rows.append([uid("reg", invid), invid, fid, ech.isoformat(), total, MODES["prelevement"], "rejete"]); enc_mois[ech.strftime("%Y-%m")] += total
                    rej_rows.append([uid("rej", invid), invid, fid, dr.isoformat(), total, "AC04 compte clôturé (fictif)" if em.month == 11 else "AM04 provision insuffisante (fictif)", 800]); rej_mois[dr.strftime("%Y-%m")] += total
    S.ecrire("31_factures", ["id", "numero", "foyer_id", "responsable_payeur_id", "date_emission", "echeance", "total_centimes", "statut"], inv_rows, "Une facture par foyer et par mois ; total = somme des lignes (vérifié).")
    S.ecrire("32_lignes_facture", ["id", "facture_id", "article", "libelle", "quantite", "prix_unitaire_centimes", "montant_centimes", "eleve_id"], lig_rows)
    S.ecrire("33_reglements", ["id", "facture_id", "foyer_id", "date", "montant_centimes", "moyen", "rapprochement"], reg_rows, "Encaissements.")
    S.ecrire("34_rejets_prelevement", ["id", "facture_id", "foyer_id", "date", "montant_centimes", "motif", "frais_centimes"], rej_rows, "Rejets SEPA (famille de Tom Garnier : 2 mois d'impayés).")
    S.ecrire("35_mandats_sepa", ["id", "foyer_id", "responsable_id", "iban_fictif", "date_signature", "statut"], [[uid("mandat", fid), fid, resp_payeur[fid], iban(R), RENTREE.isoformat(), "actif" if fid != famille_tom else "en_echec"] for fid, mo in modes_famille.items() if mo == "prelevement"], "IBAN FICTIFS (non valides).")

    # ---------------- comptabilité ----------------
    PLAN = [("101000", "Fonds associatifs sans droit de reprise"), ("110000", "Report à nouveau"), ("215000", "Matériel de bureau et informatique"), ("218400", "Mobilier"), ("401000", "Fournisseurs"), ("411000", "Familles (clients)"), ("421000", "Personnel — rémunérations dues"), ("431000", "Organismes sociaux"), ("437000", "Prélèvement à la source"), ("441000", "Subventions et bourses à recevoir"), ("512000", "Banque"), ("530000", "Caisse"),
            ("601000", "Achats de denrées"), ("606100", "Énergie et fluides"), ("606300", "Petit équipement"), ("606400", "Fournitures administratives"), ("611000", "Sous-traitance (nettoyage, maintenance)"), ("613500", "Locations"), ("616000", "Assurances"), ("622600", "Honoraires"), ("626000", "Téléphone, internet et affranchissement"), ("627000", "Frais bancaires"), ("641000", "Rémunérations du personnel"), ("645000", "Charges sociales"),
            ("706100", "Contributions des familles"), ("706200", "Restauration"), ("706300", "Internat"), ("706400", "Frais de dossier"), ("709000", "Réductions accordées"), ("741000", "Forfait d'externat (collectivité)"), ("758000", "Produits divers")]
    S.ecrire("40_compta_plan", ["compte", "libelle"], PLAN, "Plan de comptes de démonstration (inspiré du plan des associations, simplifié).")
    JOURNAUX = [("VT", "Ventes (familles)"), ("BQ", "Banque"), ("HA", "Achats"), ("PA", "Paie"), ("OD", "Opérations diverses")]
    S.ecrire("40b_compta_journaux", ["code", "libelle"], JOURNAUX)
    ecr = []; ecr_n = {"VT": 0, "BQ": 0, "HA": 0, "PA": 0, "OD": 0}
    def ecriture(jr, d, lib, piece, lignes, validee=True):
        ecr_n[jr] += 1; eid = uid("ecr", jr, ecr_n[jr]); 
        for k, (cpt, deb, cre, aux) in enumerate(lignes): ecr.append([uid("el", eid, k), eid, jr, "%s-%05d" % (jr, ecr_n[jr]), d.isoformat(), piece, lib, cpt, deb, cre, aux, "validee" if validee else "brouillard"])
    fam_nom = {fid: ms[0]["nom"] for fid, ms in foyer_membres.items()}
    # ventes : une écriture centralisée par mois et par compte de produit
    for mois, d in sorted(produits_mois.items()):
        dd = date(int(mois[:4]), int(mois[5:]), 1)
        l = []; tot = 0
        for cpt, v in sorted(d.items()):
            if v > 0: l.append((cpt, 0, v, ""))
            elif v < 0: l.append((cpt, -v, 0, ""))
            tot += v
        l.insert(0, ("411000", tot, 0, "")); ecriture("VT", dd, "Facturation familles %s" % mois, "FACT-" + mois, l, validee=(dd.strftime("%Y-%m") < JOUR.strftime("%Y-%m")))
    for mois, v in sorted(enc_mois.items()):
        dd = date(int(mois[:4]), int(mois[5:]), 28 if mois != JOUR.strftime("%Y-%m") else JOUR.day); ecriture("BQ", dd, "Encaissements familles %s" % mois, "ENC-" + mois, [("512000", v, 0, ""), ("411000", 0, v, "")], validee=(mois < JOUR.strftime("%Y-%m")))
    for mois, v in sorted(rej_mois.items()):
        dd = date(int(mois[:4]), int(mois[5:]), 28 if mois != JOUR.strftime("%Y-%m") else JOUR.day); ecriture("BQ", dd, "Rejets de prélèvement %s" % mois, "REJ-" + mois, [("411000", v, 0, ""), ("512000", 0, v, "")], validee=(mois < JOUR.strftime("%Y-%m")))
    # forfait d'externat mensuel
    for mo in mois_fact:
        if mo > JOUR: continue
        dd = min(JOUR, mo.replace(day=15)); ecriture("BQ", dd, "Forfait d'externat %s" % mo.strftime("%Y-%m"), "FE-" + mo.strftime("%Y-%m"), [("512000", 4200000, 0, ""), ("741000", 0, 4200000, "")], validee=(mo.strftime("%Y-%m") < JOUR.strftime("%Y-%m")))
    # fournisseurs
    FOURN = [("Énergies d'Aurence (fictif)", "606100", 1850000), ("NetPropre Services (fictif)", "611000", 920000), ("InfoMaint Systèmes (fictif)", "611000", 410000), ("Papeteries du Centre (fictif)", "606400", 180000), ("Assurances Mutuelle Éducation (fictif)", "616000", 260000), ("Télécom Aurence (fictif)", "626000", 95000), ("Cuisine & Denrées SARL (fictif)", "601000", 2400000), ("Éditions Pédagogiques (fictif)", "606300", 330000), ("Cabinet Expertise Comptable (fictif)", "622600", 450000), ("Location Photocopieurs (fictif)", "613500", 160000), ("Sécurité Incendie Plus (fictif)", "611000", 120000), ("Atelier Mobilier Scolaire (fictif)", "606300", 600000)]
    fournisseurs = []; fact_f = []; pay_f = []
    for i, (nom, cpt, mensuel) in enumerate(FOURN):
        fid = uid("fourn", i); fournisseurs.append([fid, nom, cpt, iban(R), "actif", "30 jours"])
        for mo in mois_fact:
            if mo > JOUR: continue
            if R.random() < 0.15 and mensuel > 500000 and False: continue
            mt = int(mensuel * R.uniform(0.85, 1.15)); mt = mt // 100 * 100; d = mo.replace(day=R.randint(3, 20)); d = min(d, JOUR)
            if d > JOUR: continue
            fa = uid("ff", fid, mo.isoformat()); echeance = d + timedelta(30)
            ref = "FF-%s-%02d%02d" % (nom[:3].upper(), i, mo.month)
            statut = "payee" if echeance <= JOUR - timedelta(2) or (d + timedelta(10) <= JOUR and R.random() < 0.5) else "a_payer"
            if i == 0 and mo.month == JOUR.month: statut = "bon_a_payer_en_attente"
            fact_f.append([fa, fid, ref, d.isoformat(), echeance.isoformat(), mt, 0, mt, cpt, statut])
            ecriture("HA", d, "%s %s" % (nom, ref), ref, [(cpt, mt, 0, ""), ("401000", 0, mt, nom)], validee=(d.strftime("%Y-%m") < JOUR.strftime("%Y-%m")))
            if statut == "payee":
                dp = min(JOUR, echeance - timedelta(R.randint(0, 5))); pay_f.append([uid("pf", fa), fa, dp.isoformat(), mt, "virement"]); ecriture("BQ", dp, "Paiement %s" % ref, ref, [("401000", mt, 0, nom), ("512000", 0, mt, "")], validee=(dp.strftime("%Y-%m") < JOUR.strftime("%Y-%m")))
    # hook : fournisseur dont l'IBAN a changé (alerte fraude)
    fournisseurs[1][4] = "iban_modifie_a_valider"; fournisseurs[1][3] = iban(R)
    S.ecrire("41_fournisseurs", ["id", "nom", "compte_charge", "iban_fictif", "statut", "delai_paiement"], fournisseurs, "NetPropre Services : changement d'IBAN en attente de validation (scénario anti-fraude).")
    S.ecrire("42_factures_fournisseurs", ["id", "fournisseur_id", "reference", "date", "echeance", "montant_ht_centimes", "tva_centimes", "montant_ttc_centimes", "compte_charge", "statut"], fact_f, "Pas de TVA récupérable (OGEC) : TTC = HT en charge. La dernière facture d'énergie attend le bon à payer.")
    S.ecrire("43_paiements_fournisseurs", ["id", "facture_fournisseur_id", "date", "montant_centimes", "moyen"], pay_f)
    # budget
    BUD = [("606100", "Énergie", 2200000 * 10), ("611000", "Sous-traitance", 14500000), ("606400", "Fournitures", 2000000), ("601000", "Denrées", 24000000), ("616000", "Assurances", 2600000), ("626000", "Télécom", 1000000), ("622600", "Honoraires", 4500000), ("606300", "Petit équipement", 9000000), ("613500", "Locations", 1600000), ("641000", "Rémunérations", 0), ("645000", "Charges sociales", 0), ("706100", "Contributions familles", 0), ("706200", "Restauration", 0), ("706300", "Internat", 0), ("741000", "Forfait d'externat", 50400000)]
    S.ecrire("44_budget", ["annee", "compte", "libelle", "pole", "montant_vote_centimes"], [[ANNEE, c, l, "Fonctionnement", v] for c, l, v in BUD], "Budget voté (montants de démonstration, les produits familles/paie sont recalculés).")

    # ---------------- paie (illustrative) ----------------
    SAL = [("direction", 600000, "Cadre", 50, "C", 4), ("adjoint", 480000, "Cadre", 3, "C", 3), ("adjointe_lycee", 480000, "Cadre", 8, "C", 3), ("cpe1", 285000, "Non-cadre", 1, "NC", 2), ("cpe2", 285000, "Non-cadre", 4, "NC", 2), ("secretaire", 272000, "Non-cadre", 5, "NC", 2), ("accueil", 240000, "Non-cadre", 2, "NC", 1), ("scolarite", 265000, "Non-cadre", 6, "NC", 2), ("comptable", 330000, "Non-cadre", 9, "NC", 3), ("gestionnaire", 390000, "Cadre", 12, "C", 3), ("infirmiere", 310000, "Non-cadre", 7, "NC", 3), ("cdi", 295000, "Non-cadre", 10, "NC", 3), ("aed1", 180000, "Non-cadre", 0, "NC", 1), ("aed2", 180000, "Non-cadre", 0, "NC", 1), ("aed3", 190000, "Non-cadre", 0, "NC", 1), ("aesh1", 145000, "Non-cadre", 0, "NC", 1), ("aesh2", 145000, "Non-cadre", 0, "NC", 1), ("agent1", 215000, "Non-cadre", 5, "NC", 1), ("agent2", 130000, "Non-cadre", 3, "NC", 1), ("cuisine1", 255000, "Non-cadre", 6, "NC", 2), ("cuisine2", 120000, "Non-cadre", 2, "NC", 1), ("pastorale", 250000, "Non-cadre", 2, "NC", 2), ("apprenti", 105000, "Apprenti", 0, "AP", 1), ("remplacant", 175000, "Non-cadre", 0, "NC", 1)]
    TAUX_SAL = [("Vieillesse plafonnée (démo)", 6900), ("Vieillesse déplafonnée (démo)", 400), ("Retraite complémentaire (démo)", 3150), ("CSG déductible (démo)", 6680), ("CSG/CRDS non déductible (démo)", 2850), ("Mutuelle part salariale (démo)", 1500)]
    TAUX_PAT = [("Maladie (démo)", 7000), ("Vieillesse (démo)", 10570), ("Allocations familiales (démo)", 3450), ("Chômage (démo)", 4050), ("Retraite complémentaire (démo)", 4720), ("Accident du travail (démo)", 1200), ("Prévoyance et mutuelle (démo)", 2100), ("Formation et divers (démo)", 1550)]
    TAUX_PAS = {"direction": 1100, "adjoint": 950, "adjointe_lycee": 900, "gestionnaire": 750, "comptable": 400, "infirmiere": 500, "cdi": 380, "secretaire": 250, "scolarite": 300, "cpe1": 250, "cpe2": 200, "agent1": 0, "agent2": 0}  # centièmes de % : 1100 = 11 %
    contrats = []; bulletins = []; blignes = []; mois_paie = [m for m in mois_fact if m <= JOUR.replace(day=1)]
    salaries = []
    for k, base, cat, anc, g, niv in SAL:
        pid = pk[k]; pers = pers_idx[pid]; q = pers["quotite"] / 100.0
        nature = {"aed": "CDD", "apprenti": "Apprentissage", "aesh": "CDD"}.get(pers["nature"], "CDI")
        if k == "remplacant": nature = "CDD de remplacement"
        contrats.append([uid("contrat", pid), pid, nature, "Groupe %s niveau %d (CCN EPNL, démo)" % (g, niv), cat, base, pers["quotite"], (RENTREE - timedelta(365 * max(anc, 1) // 1)).isoformat() if anc else RENTREE.isoformat(), "CDI" if nature == "CDI" else "fin prévue 2027-06-30", TAUX_PAS.get(k, 0)])
        salaries.append((k, pid, base, q, cat))
    S.ecrire("50_paie_contrats", ["id", "personnel_id", "nature", "classification", "categorie", "salaire_base_temps_plein_centimes", "quotite_pct", "date_entree", "fin", "taux_pas_centimes_de_pct"], contrats,
             "Contrats des salariés de l'OGEC (24). Les enseignants (payés par l'État) n'y figurent pas. Valeurs de démonstration, non réglementaires.")
    journal_paie = defaultdict(lambda: defaultdict(int))
    absence_paie = {"aed2": {(an0, 11): 3}, "agent1": {(an0, 10): 2}, "cpe1": {(an0, 11): 8}}
    prime = {"direction": 40000, "gestionnaire": 15000, "cpe1": 8000, "cpe2": 8000}
    for mo in mois_paie:
        for k, pid, base, q, cat in salaries:
            if k == "remplacant" and (mo.month < 10): continue
            brut_b = int(base * q); ab = absence_paie.get(k, {}).get((mo.year, mo.month), 0)
            retenue = int(brut_b * ab / 21.67)
            pr = prime.get(k, 0); brut = brut_b - retenue + pr
            if cat == "AP": brut = int(brut)
            sal_l = [(l, brut, t, brut * t // 100000) for l, t in TAUX_SAL]
            pat_l = [(l, brut, t, brut * t // 100000) for l, t in TAUX_PAT]
            if cat == "AP": sal_l = sal_l[:2]; pat_l = pat_l[:3]
            cs = sum(x[3] for x in sal_l); cp = sum(x[3] for x in pat_l)
            csg_nd = [x for x in sal_l if "non déductible" in x[0]][0][3]
            net_av = brut - cs; imposable = net_av + csg_nd
            pas = imposable * TAUX_PAS.get(k, 0) // 10000
            net = net_av - pas; bid = uid("bulletin", pid, mo.isoformat()); statut = "valide_paye" if mo < JOUR.replace(day=1) else "brouillon_variables"
            if mo == JOUR.replace(day=1) and JOUR.day < 25: statut = "variables_en_preparation"
            bulletins.append([bid, pid, mo.strftime("%Y-%m"), brut_b, retenue, pr, brut, cs, cp, pas, net_av, net, brut + cp, statut, ab])
            blignes += [[uid("bl", bid, "base"), bid, "Salaire de base", "", "", brut_b, 0, ""]]
            if retenue: blignes.append([uid("bl", bid, "abs"), bid, "Retenue absence (%d j)" % ab, ab, "", -retenue, 0, ""])
            if pr: blignes.append([uid("bl", bid, "prime"), bid, "Prime de fonction (démo)", "", "", pr, 0, ""])
            for j, (l, b, t, mt) in enumerate(sal_l): blignes.append([uid("bl", bid, "s", j), bid, l, b, t, 0, mt, ""])
            for j, (l, b, t, mt) in enumerate(pat_l): blignes.append([uid("bl", bid, "p", j), bid, l, b, t, 0, 0, mt])
            if pas: blignes.append([uid("bl", bid, "pas"), bid, "Prélèvement à la source", imposable, TAUX_PAS.get(k, 0) // 10, 0, pas, ""])
            j = journal_paie[mo]; j["brut"] += brut; j["pat"] += cp; j["net"] += net; j["soc"] += cs + cp; j["pas"] += pas
    S.ecrire("51_paie_bulletins", ["id", "personnel_id", "mois", "base_centimes", "retenue_absence_centimes", "primes_centimes", "brut_centimes", "cotisations_salariales_centimes", "cotisations_patronales_centimes", "pas_centimes", "net_avant_pas_centimes", "net_a_payer_centimes", "cout_employeur_centimes", "statut", "jours_absence"], bulletins, "Bulletins illustratifs (taux de démonstration). Décembre : variables en préparation (absences, primes à valider).")
    for l in blignes:
        if l[7] == "": l[7] = 0
        if l[6] == "": l[6] = 0
        if l[5] == "": l[5] = 0
    S.ecrire("52_paie_lignes", ["id", "bulletin_id", "rubrique", "base_ou_quantite", "taux_centiemes_de_pct_ou_valeur", "gain_centimes", "retenue_salariale_centimes", "charge_patronale_centimes"], blignes)
    for mo, j in sorted(journal_paie.items()):
        dd = (mo.replace(day=28)); dd = min(dd, JOUR)
        ecriture("PA", dd, "Paie %s" % mo.strftime("%Y-%m"), "PAIE-" + mo.strftime("%Y-%m"), [("641000", j["brut"], 0, ""), ("645000", j["pat"], 0, ""), ("421000", 0, j["net"], ""), ("431000", 0, j["soc"], ""), ("437000", 0, j["pas"], "")], validee=(mo < JOUR.replace(day=1)))
    S.ecrire("45_compta_ecritures", ["id", "ecriture_id", "journal", "numero", "date", "piece", "libelle", "compte", "debit_centimes", "credit_centimes", "auxiliaire", "statut"], ecr, "Écritures en partie double ; chaque écriture est équilibrée (vérifié). Les écritures du mois en cours sont au brouillard.")
    # relevé bancaire (rapprochement) : écritures BQ du mois précédent + écarts volontaires
    prev = (JOUR.replace(day=1) - timedelta(1)).strftime("%Y-%m"); rel = []; k = 0
    bq = [r for r in ecr if r[2] == "BQ" and r[4].startswith(prev) and r[7] == "512000"]
    for r in bq:
        mt = r[8] - r[9]; k += 1; rel.append([uid("rel", k), r[4], r[6], mt, "" if k != 3 else "", "rapproche" if k != 3 else "non_rapproche"])
    rel.append([uid("rel", 9001), prev + "-30", "Frais de tenue de compte", -1850, "", "non_rapproche"]); rel.append([uid("rel", 9002), prev + "-27", "Virement reçu sans libellé (inconnu)", 45000, "", "non_rapproche"]); rel.append([uid("rel", 9003), prev + "-29", "Commission remise de chèques", -620, "", "non_rapproche"])
    S.ecrire("46_releve_bancaire", ["id", "date", "libelle", "montant_centimes", "ecriture_associee", "etat"], rel, "Relevé du mois précédent avec 3 lignes sans écriture (frais, virement inconnu, commission) : scénario de rapprochement.")

    # ---------------- CDI, voyage, restauration ----------------
    TITRES_L = ["Le Petit Prince", "Les Misérables (extraits)", "Vingt mille lieues sous les mers", "L'Étranger", "Germinal", "Antigone", "Le Horla", "Candide", "Notre-Dame de Paris", "Bel-Ami", "Sapiens", "Fahrenheit 451", "Le Journal d'Anne Frank", "Maus", "Persepolis", "L'Attrape-cœurs", "Les Fourberies de Scapin", "Le Rouge et le Noir", "Thérèse Raquin", "Cyrano de Bergerac"]
    livres = [[uid("livre", i), "CDI-%04d" % (i + 1), t, "Fonds fictif", R.choice(["roman", "bd", "documentaire", "théâtre"]), "disponible"] for i, t in enumerate(TITRES_L * 6)]
    prets = []
    for i in range(60):
        e = R.choice(eleves); l = R.choice(livres); d = JOUR - timedelta(R.randint(1, 40)); ret = d + timedelta(21)
        rendu = "" if (ret > JOUR or R.random() < 0.3) else (ret - timedelta(R.randint(0, 5))).isoformat()
        if not rendu and l[5] == "disponible": l[5] = "emprunte"
        prets.append([uid("pret", i), l[0], e["id"], d.isoformat(), ret.isoformat(), rendu])
    S.ecrire("60_cdi_ouvrages", ["id", "cote", "titre", "origine", "genre", "etat"], livres); S.ecrire("61_cdi_prets", ["id", "ouvrage_id", "eleve_id", "pret", "retour_prevu", "retour_effectif"], prets, "Quelques prêts en retard (scénario relance).")
    voy = uid("voyage", 1); part = [e for e in eleves_classe["3A"] + eleves_classe["3B"]][:36]
    S.ecrire("62_voyage", ["id", "titre", "destination", "debut", "fin", "prix_centimes", "accompagnateurs", "statut"], [[voy, "Séjour linguistique en Écosse (fictif)", "Édimbourg", (JOUR + timedelta(120)).isoformat(), (JOUR + timedelta(126)).isoformat(), 45000, "6", "inscriptions_ouvertes"]])
    S.ecrire("62b_voyage_participants", ["id", "voyage_id", "eleve_id", "etat_paiement", "autorisation_signee"], [[uid("vp", voy, e["id"]), voy, e["id"], R.choice(["acompte_verse", "solde_du", "paye"]), R.choice([1, 1, 0])] for e in part])
    MENUS = [("Carottes râpées", "Poulet rôti, riz", "Yaourt", ""), ("Salade verte", "Pâtes bolognaise", "Fruit", "gluten, lait"), ("Betteraves", "Poisson pané, épinards", "Compote", "poisson, gluten"), ("Concombres", "Lasagnes végétariennes", "Fromage blanc", "gluten, lait"), ("Soupe de légumes", "Curry de poulet, riz", "Mousse chocolat et éclats d'arachide", "arachide, lait")]
    S.ecrire("63_restauration_menus", ["date", "entree", "plat", "dessert", "allergenes"], [[d.isoformat()] + list(MENUS[i % 5]) for i, d in enumerate([x for x in jours_ouvres if JOUR - timedelta(7) <= x <= JOUR + timedelta(14)])], "Menus ; Inès Haddad (allergie arachide) doit être alertée en cas de menu à risque.")

    # ---------------- BTS (post-bac, socle 51 lot PBA3) ----------------
    # Placé après tout le reste : il tire sur R en dernier, les autres fichiers restent identiques à graine égale.
    UNITE_BTS = uid("unite-bts", "SIO")
    SPE_BTS = "SIO"
    REF_BTS = uid("referentiel-bts", SPE_BTS, 1)
    session_bts = an0 + 2 if JOUR.month >= 8 else an0 + 1
    EPREUVES_BTS = [("E1", "U1", "Culture générale et expression", 150, 20, "ccf", "ecrit", "francais"), ("E2", "U2", "Expression et communication en langue anglaise", 100, 10, "ccf", "oral", "anglais"),
                    ("E3", "U3", "Mathématiques pour l'informatique", 100, 10, "ponctuel", "ecrit", "mathematiques"), ("E4", "U4", "Support et mise à disposition de services informatiques", 200, 25, "ponctuel", "pratique", "informatique"),
                    ("E5", "U5", "Administration des systèmes et des réseaux", 400, 35, "ccf", "pratique", "informatique"), ("E6", "U6", "Cybersécurité des services informatiques", 200, 20, "ccf", "pratique", "informatique"),
                    ("EF1", "UF1", "Langue vivante facultative", 100, 0, "ponctuel", "oral", "anglais")]
    assert sum(e[4] for e in EPREUVES_BTS) == 120
    S.ecrire("70_bts_unite", ["id", "nature", "code", "libelle", "debut"], [[UNITE_BTS, "section_bts", "BTS-SIO", "BTS Services informatiques aux organisations (fictif)", RENTREE.isoformat()]], "Une section de BTS fictive.")
    S.ecrire("70b_bts_referentiel", ["id", "unite_id", "specialite_code", "libelle", "premiere_session", "version", "etat", "total_credits_obligatoires"],
             [[REF_BTS, UNITE_BTS, SPE_BTS, "BTS SIO (référentiel fictif de démonstration)", session_bts, 1, "publie", 120]], "Référentiel publié : 120 crédits obligatoires (D643-33).")
    S.ecrire("70c_bts_epreuves", ["id", "referentiel_id", "code", "unite_code", "libelle", "coefficient_centiemes", "credits", "facultative", "forme_voies_ccf", "nature", "discipline"],
             [[uid("epreuve-bts", c), REF_BTS, c, u, l, coef, cr, int(c.startswith("EF")), f, n, d] for c, u, l, coef, cr, f, n, d in EPREUVES_BTS], "Épreuves fictives ; 4 sur 6 obligatoires prévues en CCF.")
    S.ecrire("70d_bts_habilitations", ["id", "unite_id", "specialite_code", "voie", "fondement", "du", "au"],
             [[uid("hab-bts", "scolaire"), UNITE_BTS, SPE_BTS, "scolaire", "plein_droit_contrat", RENTREE.isoformat(), ""]],
             "Habilitation de plein droit (voie scolaire sous contrat). Aucune pour l'apprentissage : les apprentis passent en ponctuel (scénario).")
    classes_bts = []; etud_bts = []; cand_bts = []; modes_bts = []
    for annee_f, eff in ((1, 14), (2, 13)):
        cid = uid("classe-bts", annee_f); classes_bts.append([cid, "BTS SIO %d" % annee_f, annee_f, REF_BTS, ANNEE])
        for i in range(eff):
            sexe = R.choice("FM"); pren, nom = nouveau_nom(sexe); eid = uid("etudiant-bts", annee_f, i)
            voie = "apprentissage" if i % 5 == 4 else "scolaire"
            naiss = date(an0 - 19 - R.randint(0, 2), R.randint(1, 12), R.randint(1, 28))
            etud_bts.append([eid, nom, pren, sexe, naiss.isoformat(), cid, voie, "%s.%s.bts@%s" % (slug(pren), slug(nom), DOMAINE)])
            if annee_f == 2:
                cd = uid("cand-bts", eid)
                cand_bts.append([cd, eid, REF_BTS, session_bts, voie, "globale"])
                for c, u, l, coef, cr, f, n, d in EPREUVES_BTS:
                    mode = "ccf" if (f == "ccf" and voie == "scolaire") else "ponctuel"
                    modes_bts.append([uid("mode-bts", cd, c), cd, c, 1, mode, "deduit"])
    S.ecrire("71_bts_classes", ["id", "libelle", "annee_formation", "referentiel_id", "annee"], classes_bts, "BTS SIO 1 et 2.")
    S.ecrire("72_bts_etudiants", ["eleve_id", "nom", "prenom", "sexe", "naissance", "classe_bts_id", "voie", "courriel"], etud_bts, "Étudiants fictifs majeurs ; un sur cinq est apprenti.")
    S.ecrire("73_bts_candidats", ["id", "eleve_id", "referentiel_id", "session", "voie", "forme"], cand_bts, "Candidats de 2e année à la session.")
    S.ecrire("74_bts_modes", ["id", "candidat_id", "epreuve_code", "version", "mode", "origine"], modes_bts, "Modes déduits : CCF seulement pour la voie scolaire habilitée et une épreuve prévue en CCF ; apprentis en ponctuel.")

    # ======================================================================================================
    # NOUVEAUX MODULES (examens, CPGE, bourses, conseils de classe, CDI comptoir, IA, notes de frais, régies,
    # premier degré). Placés APRÈS tout le reste, avec une graine propre : les fichiers 01 à 74 restent
    # identiques à graine égale. Tout est fictif (noms tirés au hasard, courriels @demo.scolia.invalid).
    # ======================================================================================================
    R = random.Random(a.graine + 2026)
    def jo(d, sens=1):
        """Jour ouvré le plus proche de d (vers l'avant si sens > 0, sinon vers l'arrière)."""
        while not ouvre(d): d += timedelta(sens if sens else 1)
        return d
    def hhmm(h, m=0): return "%02d:%02d" % (h, m)
    def horo(d, h, m=0): return "%sT%s:00" % (d.isoformat(), hhmm(h, m))
    prof_de = {}
    for p in profs: prof_de.setdefault(p["matiere"], []).append(p["pers_id"])
    el_par_niveau = {}
    for e in eleves: el_par_niveau.setdefault(e["niveau"], []).append(e)
    codes_classes = {n: [c["code"] for c in classes if c["niveau"] == n] for n in ("6e", "5e", "4e", "3e", "2nde", "1re", "Tle")}
    actifs = [e for e in eleves if not e["sortie"]]

    # ---------------- EXAMENS (socle 38) ----------------
    S.ecrire("80_exa_mesures_ref", ["code", "libelle", "famille", "parametre_unite"],
             [["tiers_temps", "Temps majoré d'un tiers", "temps", "fraction"], ["salle_separee", "Salle séparée", "salle", "aucun"], ["ordinateur", "Ordinateur de l'établissement", "materiel", "aucun"],
              ["secretaire", "Secrétaire d'examen", "personne", "aucun"], ["agrandissement", "Sujet agrandi", "sujet", "aucun"], ["pause", "Pauses supplémentaires", "temps", "minutes"]],
             "Référentiel des mesures d'aménagement (catégories seulement : jamais de diagnostic).")
    j_bb1 = jo(JOUR - timedelta(24), -1); j_bb1b = jo(j_bb1 + timedelta(1))
    j_bb2 = jo(JOUR + timedelta(70)); j_bb2b = jo(j_bb2 + timedelta(1))
    j_bac = jo(JOUR + timedelta(38)); j_bac2 = jo(j_bac + timedelta(1)); j_bac3 = jo(j_bac2 + timedelta(1))
    j_eaf = jo(JOUR + timedelta(95)); j_pix = jo(JOUR + timedelta(50))
    j_dnb = date(an0 + 1, 6, 25); j_bacn = date(an0 + 1, 3, 16)
    SESS = [("bb1", "interne", "brevet_blanc", "Brevet blanc n° 1 (3e)", j_bb1, j_bb1b, "evaluation_commune_comptee", "planifiee"),
            ("bb2", "interne", "brevet_blanc", "Brevet blanc n° 2 (3e)", j_bb2, j_bb2b, "evaluation_commune_comptee", "brouillon"),
            ("bacb", "interne", "bac_blanc", "Bac blanc de spécialités et philosophie (terminale)", j_bac, j_bac3, "evaluation_commune_non_comptee", "planifiee"),
            ("eaf", "interne", "eaf_blanc", "Épreuves anticipées de français blanches (1re)", j_eaf, jo(j_eaf + timedelta(1)), "evaluation_commune_non_comptee", "brouillon"),
            ("pix", "certification", "pix", "Certification Pix (3e et terminale)", j_pix, j_pix, "hors_carnet", "planifiee"),
            ("dnb", "centre_national", "dnb", "Diplôme national du brevet — session %d (centre d'examen)" % (an0 + 1), j_dnb, j_dnb + timedelta(2), "hors_carnet", "brouillon"),
            ("bacn", "centre_national", "bac", "Baccalauréat — épreuves de spécialité %d (centre d'examen)" % (an0 + 1), j_bacn, j_bacn + timedelta(2), "hors_carnet", "brouillon")]
    sess_id = {k: uid("exa-session", k) for k, *_ in SESS}
    S.ecrire("80b_exa_sessions", ["id", "nature", "gabarit_code", "titre", "du", "au", "responsable_id", "regle_notes", "etat"],
             [[sess_id[k], nat, gab, tit, du.isoformat(), au.isoformat(), pk["adjoint"] if k in ("bb1", "bb2", "dnb", "pix") else pk["adjointe_lycee"], rn, et] for k, nat, gab, tit, du, au, rn, et in SESS],
             "7 sessions : brevet blanc n° 1 passé, le reste à venir. Les sessions nationales sont des centres d'examen (sujets et dates fixés par le ministère).")
    # épreuves : (clé, session, matière, libellé, nature, jour, h, m, durée, anonymat, classes)
    c3, cT, c1 = codes_classes["3e"], codes_classes["Tle"], codes_classes["1re"]
    EPR = [("bb1-fr", "bb1", "FR", "Français", "ecrit", j_bb1, 8, 30, 180, 1, c3), ("bb1-ma", "bb1", "MA", "Mathématiques", "ecrit", j_bb1, 14, 0, 120, 1, c3),
           ("bb1-hg", "bb1", "HG", "Histoire-géographie et EMC", "ecrit", j_bb1b, 8, 30, 120, 1, c3), ("bb1-sc", "bb1", "SV", "Sciences (physique-chimie et SVT)", "ecrit", j_bb1b, 14, 0, 60, 1, c3),
           ("bb2-fr", "bb2", "FR", "Français", "ecrit", j_bb2, 8, 30, 180, 1, c3), ("bb2-ma", "bb2", "MA", "Mathématiques", "ecrit", j_bb2, 14, 0, 120, 1, c3),
           ("bb2-hg", "bb2", "HG", "Histoire-géographie et EMC", "ecrit", j_bb2b, 8, 30, 120, 1, c3), ("bb2-sc", "bb2", "SV", "Sciences (physique-chimie et SVT)", "ecrit", j_bb2b, 14, 0, 60, 1, c3),
           ("bacb-ph", "bacb", "PH", "Philosophie", "ecrit", j_bac, 8, 0, 240, 0, cT), ("bacb-s1", "bacb", "MA", "Spécialité 1 (mathématiques, HGGSP, SVT)", "ecrit", j_bac2, 8, 0, 240, 0, cT),
           ("bacb-s2", "bacb", "PC", "Spécialité 2 (physique-chimie, SES, NSI)", "ecrit", j_bac3, 8, 0, 210, 0, cT),
           ("eaf-ecrit", "eaf", "FR", "Français — épreuve écrite", "ecrit", j_eaf, 8, 0, 240, 0, c1), ("eaf-oral", "eaf", "FR", "Français — épreuve orale (20 min par élève)", "oral", jo(j_eaf + timedelta(1)), 8, 0, 480, 0, c1),
           ("pix-3", "pix", "SN", "Pix — parcours de certification", "numerique", j_pix, 9, 0, 105, 0, c3), ("dnb-fr", "dnb", "FR", "Français (DNB national)", "ecrit", j_dnb, 9, 0, 180, 1, c3),
           ("dnb-ma", "dnb", "MA", "Mathématiques (DNB national)", "ecrit", j_dnb + timedelta(1), 9, 0, 120, 1, c3), ("bacn-s1", "bacn", "MA", "Spécialité 1 (épreuve nationale)", "ecrit", j_bacn, 8, 0, 240, 1, cT)]
    S.ecrire("80c_exa_epreuves", ["id", "session_id", "matiere", "libelle", "nature", "debut", "duree_minutes", "anonymat", "classes", "etat"],
             [[uid("exa-epreuve", k), sess_id[s], m, l, n, horo(d, h, mi), du, a_, "|".join(cl), "prevue"] for k, s, m, l, n, d, h, mi, du, a_, cl in EPR],
             "Épreuves : une même classe n'a jamais deux épreuves qui se chevauchent (vérifié).")
    # aménagements : l'élève du PPS + une vingtaine d'élèves concernés par un examen (3e, 1re, terminale)
    candidats_am = [e for e in actifs if e["niveau"] in ("3e", "1re", "Tle")]
    R.shuffle(candidats_am)
    pps_id = P["pps"]["id"] if "pps" in P else None
    am_rows = []; am_eleves = []
    ordre_am = ([P["pps"]] if pps_id else []) + [e for e in candidats_am if e["id"] != pps_id][:19]
    for i, e in enumerate(ordre_am):
        mesures = [("tiers_temps", "0.33")] + ([("salle_separee", "")] if i % 3 == 0 else []) + ([("ordinateur", "")] if i % 5 == 0 else []) + ([("agrandissement", "")] if i % 7 == 0 else []) + ([("pause", "10")] if i % 4 == 1 else [])
        for code, par in mesures:
            am_rows.append([uid("exa-am", e["id"], code), e["id"], code, par, R.choice(["PAP", "PPS", "PAI", "PPRE"]) if i else "PPS", "%d" % (an0 + 1), "valide" if i % 9 else "a_renouveler"])
        am_eleves.append(e["id"])
    S.ecrire("80d_exa_amenagements", ["id", "eleve_id", "mesure_code", "parametre", "origine", "valide_jusqu_annee", "statut"], am_rows, "Aménagements d'examen : catégories et origine seulement, jamais de diagnostic. Un dossier est à renouveler (scénario).")
    tiers = {r[1] for r in am_rows if r[2] == "tiers_temps"}; separee = {r[1] for r in am_rows if r[2] == "salle_separee"}
    # placements : épreuves de brevet blanc 1, de bac blanc et de Pix ; salles banalisées S01..S25, salle S28 pour les temps majorés
    def placements(cles):
        out = []
        for k, s, m, lib, n, d, h, mi, du, an_, cl in EPR:
            if k not in cles: continue
            ep = uid("exa-epreuve", k); ents = sorted([e for e in actifs if e["classe"] in cl], key=lambda e: (e["nom"], e["prenom"]))
            normaux = [e for e in ents if e["id"] not in tiers]; amen = [e for e in ents if e["id"] in tiers]
            for i, e in enumerate(normaux): out.append([uid("exa-place", k, e["id"]), ep, e["id"], "S%02d" % (1 + i // 18), (i % 18) + 1, du])
            for i, e in enumerate(amen): out.append([uid("exa-place", k, e["id"]), ep, e["id"], "S28", i + 1, int(round(du * 4 / 3))])
        return out
    pl = placements({"bb1-fr", "bb1-ma", "bb1-hg", "bb1-sc", "bacb-ph", "bacb-s1", "bacb-s2", "pix-3"})
    S.ecrire("80e_exa_placements", ["id", "epreuve_id", "eleve_id", "salle", "place", "duree_individuelle_minutes"], pl, "Plan de salle : 18 élèves par salle, un tiers-temps en salle S28 avec sa durée majorée (vérifié).")
    # surveillances : 2 surveillants par salle utilisée, jamais deux salles en même temps
    survs = []; occupe = {}; rot = 0
    pool = [p["pers_id"] for p in profs]
    for k, s_, m, lib, n, d, h, mi, du, an_, cl in EPR:
        ep = uid("exa-epreuve", k); deb = datetime(d.year, d.month, d.day, h, mi); fin = deb + timedelta(minutes=du * 4 // 3 + 15)
        for sl in sorted({r[3] for r in pl if r[1] == ep}):
            choisis = 0
            while choisis < 2:
                pid_ = pool[rot % len(pool)]; rot += 1
                if any(not (fin <= b0 or deb >= b1) for b0, b1 in occupe.get(pid_, [])): continue
                occupe.setdefault(pid_, []).append((deb, fin)); survs.append([uid("exa-surv", k, sl, choisis), ep, sl, pid_, "titulaire" if choisis == 0 else "suppleant"]); choisis += 1
    S.ecrire("80f_exa_surveillances", ["id", "epreuve_id", "salle", "surveillant_id", "role"], survs, "Deux surveillants par salle ; un surveillant n'est jamais dans deux salles d'une même épreuve (vérifié).")
    # inscriptions aux examens officiels : DNB (3e), bac général (terminale)
    spe_par_el = {}
    for r in spe_insc: spe_par_el.setdefault(r[1], []).append(r[3])
    insc_ex = []
    for e in [x for x in eleves if x["niveau"] in ("3e", "Tle")]:
        ex = "dnb" if e["niveau"] == "3e" else "bac_general"
        if e["sortie"]: etat, motif = "retiree", "Départ de l'établissement en cours d'année"
        else: etat, motif = R.choices(["preparee", "saisie", "confirmee", "deposee"], [0.15, 0.2, 0.35, 0.3])[0], ""
        opts = ["lv1:anglais", "lv2:espagnol"] + ["specialite:" + c for c in spe_par_el.get(e["id"], [])] if ex == "bac_general" else ["lv1:anglais", "lv2:espagnol"]
        insc_ex.append([uid("exa-insc", e["id"], ex), e["id"], ex, "generale" if ex == "bac_general" else "", etat, motif, "|".join(opts)])
    S.ecrire("81_exa_inscriptions", ["id", "eleve_id", "examen", "serie", "etat", "motif_retrait", "options"], insc_ex, "Inscriptions DNB et bac ; les options de terminale reprennent les spécialités du fichier 13 (vérifié).")
    cert = []
    for e in actifs:
        if e["niveau"] == "3e": cert += [[uid("exa-cert", e["id"], "pix"), e["id"], "pix", sess_id["pix"], "inscrit", "", ""], [uid("exa-cert", e["id"], "assr2"), e["id"], "assr2", "", R.choice(["obtenu", "obtenu", "obtenu", "non_obtenu"]), (RENTREE - timedelta(120)).isoformat(), ""]]
        elif e["niveau"] == "2nde": cert.append([uid("exa-cert", e["id"], "psc1"), e["id"], "psc1", "", R.choice(["obtenu", "inscrit", "inscrit"]), (JOUR - timedelta(R.randint(5, 60))).isoformat(), ""])
        elif e["niveau"] == "Tle": cert.append([uid("exa-cert", e["id"], "pix"), e["id"], "pix", sess_id["pix"], "inscrit", "", ""])
    S.ecrire("82_exa_certifications", ["id", "eleve_id", "certification", "session_id", "etat", "date", "score"], cert, "Pix (3e et terminale), ASSR2 (3e), PSC1 (2nde) : inscrits, obtenus ou non.")

    # ---------------- POST-BAC : CPGE (socle 51, PBA4) ----------------
    UNITE_CPGE = uid("unite-cpge", "MPSI")
    S.ecrire("75_cpge_unite", ["id", "nature", "code", "libelle", "debut"], [[UNITE_CPGE, "cpge", "CPGE-MPSI", "Classes préparatoires scientifiques MPSI / MP (fictives)", RENTREE.isoformat()]], "Une CPGE fictive, deux années.")
    CONV = uid("convention-cpge", 1)
    S.ecrire("75b_cpge_conventions", ["id", "unite_id", "universite_libelle", "universite_uai", "du", "au"], [[CONV, UNITE_CPGE, "Université d'Aurenceville (fictive)", "0990998Y", RENTREE.isoformat(), ""]], "Convention universitaire obligatoire : l'étudiant de CPGE est inscrit en parallèle à l'université.")
    cl_cpge = [(uid("classe-cpge", 1), "MPSI", 1, 34), (uid("classe-cpge", 2), "MP", 2, 30)]
    S.ecrire("75c_cpge_classes", ["id", "libelle", "annee_formation", "unite_id", "annee", "effectif"], [[i, l, af, UNITE_CPGE, ANNEE, ef] for i, l, af, ef in cl_cpge])
    etud_cpge = []; insc_cpge = []; cpge_par_classe = {}
    for cid, lib, af, eff in cl_cpge:
        for i in range(eff):
            sexe = R.choice("FFMM"); pren, nom = nouveau_nom(sexe); eid = uid("etudiant-cpge", af, i)
            naiss = date(an0 - 17 - af - R.randint(0, 1), R.randint(1, 12), R.randint(1, 28))
            etud_cpge.append([eid, nom, pren, sexe, naiss.isoformat(), cid, "%s.%s.cpge@%s" % (slug(pren), slug(nom), DOMAINE)]); cpge_par_classe.setdefault(cid, []).append(eid)
            ok_num = i % 11 != 10
            insc_cpge.append([uid("insc-cpge", eid), eid, CONV, (RENTREE + timedelta(R.randint(2, 20))).isoformat() if ok_num else "", ("AU%d%05d" % (an0 % 100, 10000 + len(insc_cpge) * 7)) if ok_num else "", 1 if (ok_num and i % 13) else 0])
    S.ecrire("75d_cpge_etudiants", ["eleve_id", "nom", "prenom", "sexe", "naissance", "classe_cpge_id", "courriel"], etud_cpge, "Étudiants fictifs majeurs (MPSI 34, MP 30).")
    S.ecrire("75e_cpge_inscriptions_paralleles", ["id", "eleve_id", "convention_id", "inscrit_le", "numero_etudiant", "attestation_cvec"], insc_cpge, "Inscriptions universitaires parallèles ; 6 dossiers sans numéro étudiant ni attestation CVEC (scénario : relance).")
    # colles : 8 semaines, trinômes, un colleur par créneau
    colleurs_m = prof_de.get("MA_SPE", []) + prof_de.get("MA", [])[:2]; colleurs_p = prof_de.get("PC_SPE", []) + prof_de.get("PC", [])[:1]
    colles = []; notes_colles = []; pris_col = set(); pris_et = set()
    lundi0 = jo(JOUR - timedelta(JOUR.weekday()) - timedelta(7 * 8), 1)
    lundi0 -= timedelta(lundi0.weekday())
    for sem in range(8):
        lun = lundi0 + timedelta(7 * sem)
        if lun > JOUR: break
        for cid, lib, af, eff in cl_cpge:
            ets = cpge_par_classe[cid]; trinomes = [ets[i:i + 3] for i in range(0, len(ets), 3)]
            if len(trinomes[-1]) == 1: trinomes[-2:] = [trinomes[-2][:2], trinomes[-2][2:] + trinomes[-1]]  # un trinôme réunit 2 ou 3 étudiants
            for ti, tr in enumerate(trinomes):
                for mat, col in (("MA", colleurs_m), ("PC", colleurs_p)):
                    if mat == "PC" and (sem + ti) % 2: continue
                    colleur = col[(ti + sem) % len(col)]
                    place = None
                    for dj in range(5):
                        d = lun + timedelta((ti + dj + sem) % 5)
                        if not ouvre(d) or d > JOUR: continue
                        place = None
                        for hh in (17, 18, 19):
                            if (colleur, d, hh) not in pris_col and not any((e_, d, hh) in pris_et for e_ in tr): place = hh; break
                        if place: break
                    if not place: continue
                    pris_col.add((colleur, d, place)); [pris_et.add((e_, d, place)) for e_ in tr]
                    cid_ = uid("colle", cid, sem, ti, mat); colles.append([cid_, cid, d.isoformat(), hhmm(place), mat, colleur, "|".join(tr), "L%d" % (1 + ti % 3)])
                    for e_ in tr:
                        absent = R.random() < 0.03
                        notes_colles.append([uid("colle-note", cid_, e_), cid_, e_, "" if absent else "%.1f" % max(0, min(20, R.gauss(11.2, 3.6))), "absent" if absent else "note"])
    S.ecrire("75f_cpge_colles", ["id", "classe_id", "date", "heure", "matiere", "colleur_id", "trinome", "salle"], colles, "Colloscope des 8 dernières semaines : trinômes, colleurs (professeurs de mathématiques et de physique-chimie), jamais deux colles en même temps pour un colleur ou un étudiant (vérifié).")
    S.ecrire("75g_cpge_colles_notes", ["id", "colle_id", "etudiant_id", "note", "statut"], notes_colles, "Notes de colles sur 20 ; absent = non noté.")

    # ---------------- BOURSES (socle 26) ----------------
    camp = uid("brs-campagne", ANNEE)
    S.ecrire("85_bourses_campagne", ["id", "annee_scolaire", "libelle", "ouverture", "cloture_prevue"], [[camp, ANNEE, "Bourses nationales de collège et de lycée %s" % ANNEE, RENTREE.isoformat(), (RENTREE + timedelta(45)).isoformat()]], "Campagne de l'année en cours.")
    boursiers = [e for e in actifs if "boursier" in e["tags"]]
    reste = [e for e in actifs if "boursier" not in e["tags"] and e["foyer"] and e["niveau"] not in ("Tle",)]
    R.shuffle(reste)
    doss = []
    def montant(e, ech): return {1: 11400, 2: 29100, 3: 45600, 4: 49200, 5: 55800, 6: 59000}[ech] if e["niveau"] in ("2nde", "1re", "Tle") else {1: 11400, 2: 29100, 3: 45600}[ech]
    for e in boursiers:
        ech = 2; doss.append([uid("brs-dossier", e["id"]), camp, e["id"], "accordee", ech, montant(e, ech), "deduction", "", "REF-FICT-0001", (RENTREE + timedelta(30)).isoformat()])
    statuts = ["accordee"] * 26 + ["instruction"] * 6 + ["demande"] * 5 + ["refusee"] * 4 + ["annulee"] * 1
    for i, (e, st) in enumerate(zip(reste, statuts)):
        maxe = 6 if e["niveau"] in ("2nde", "1re", "Tle") else 3; ech = 1 + (i * 5 + 1) % maxe
        if st == "accordee": doss.append([uid("brs-dossier", e["id"]), camp, e["id"], st, ech, montant(e, ech), "famille", "", "REF-FICT-%04d" % (i + 2), (RENTREE + timedelta(30 + i)).isoformat()])
        elif st in ("instruction", "demande"): doss.append([uid("brs-dossier", e["id"]), camp, e["id"], st, "", "", "", "", "", ""])
        elif st == "refusee": doss.append([uid("brs-dossier", e["id"]), camp, e["id"], st, "", "", "", "Revenus supérieurs au plafond (fictif)", "", (RENTREE + timedelta(35 + i)).isoformat()])
        else: doss.append([uid("brs-dossier", e["id"]), camp, e["id"], st, "", "", "", "Demande retirée par la famille", "", ""])
    S.ecrire("85b_bourses_dossiers", ["id", "campagne_id", "eleve_id", "statut", "echelon", "montant_annuel_centimes", "mode_versement", "motif", "reference_externe", "decide_le"], doss,
             "Dossiers de bourse. Camille (boursière, déduite de la facture) ; 26 autres accordées et versées à la famille ; 11 en cours ; 4 refus motivés. Montants ILLUSTRATIFS.")
    ech_rows = []
    for d_ in doss:
        if d_[3] != "accordee" or d_[6] != "famille": continue
        tot = int(d_[5]); t1 = tot // 3; t2 = tot // 3; t3 = tot - t1 - t2
        for tri, mnt, dp in (("T1", t1, date(an0, 12, 15)), ("T2", t2, date(an0 + 1, 3, 20)), ("T3", t3, date(an0 + 1, 6, 20))):
            ech_rows.append([uid("brs-ech", d_[0], tri), d_[0], tri, mnt, dp.isoformat(), "verse" if dp <= JOUR else "a_venir"])
    S.ecrire("85c_bourses_echeances", ["id", "dossier_id", "trimestre", "montant_centimes", "date_prevue", "etat"], ech_rows, "Versements trimestriels aux familles ; la somme des 3 échéances égale le montant annuel (vérifié).")
    fonds = []
    for i, e in enumerate(R.sample([x for x in actifs if x["niveau"] in ("6e", "5e", "4e", "3e", "2nde")], 8)):
        nat = ["cantine", "voyage", "fournitures", "internat", "cantine", "sortie", "fournitures", "cantine"][i]
        fonds.append([uid("fonds-social", i), e["id"], e["foyer"], (JOUR - timedelta(R.randint(3, 70))).isoformat(), 5000 + 2500 * (i % 4), nat, "accordee" if i != 6 else "refusee", "Situation familiale difficile (fictive)" if i != 6 else "Dossier incomplet"])
    S.ecrire("85d_bourses_fonds_social", ["id", "eleve_id", "foyer_id", "date", "montant_centimes", "nature", "decision", "motif"], fonds, "Fonds social : aides ponctuelles, motifs génériques (jamais de détail de situation).")

    # ---------------- CONSEILS DE CLASSE (socle 18) ----------------
    S.ecrire("18b_conseils_mentions", ["code", "libelle", "nature", "regle_moyenne_min", "regle_aucune_sous", "regle_absences_nj_max"],
             [["felicitations", "Félicitations", "distinction", "16", "10", "3"], ["compliments", "Compliments", "distinction", "14", "9", "5"], ["encouragements", "Encouragements", "distinction", "12", "8", ""],
              ["mise_en_garde_travail", "Mise en garde travail", "mise_en_garde", "", "", ""], ["mise_en_garde_conduite", "Mise en garde conduite", "mise_en_garde", "", "", ""]],
             "Types de mentions de l'établissement ; les codes sont ceux du fichier 18 (vérifié). Aucune mention ne porte le nom d'une sanction.")
    seances = []; creneau = 0
    for cc_i, (pc_, pl_, pdeb, pfin, pcc) in enumerate(PERIODES[:2]):
        creneau = 0
        for c in classes:
            jour_c = jo(pcc)
            for _ in range(creneau // 4): jour_c = jo(jour_c + timedelta(1))
            h_c = 16 + (creneau % 4)
            haut = c["cycle"] == "college"
            etat = "tenu" if jour_c <= JOUR else "planifie"
            pv = "" if etat == "planifie" else ("signe" if creneau % 9 else "a_rediger")
            seances.append([uid("conseil", c["code"], pc_), c["code"], pc_, horo(jour_c, h_c, 30), horo(jour_c, h_c + 1, 20), "S%02d" % (1 + creneau % 26), pk["adjoint"] if haut else pk["adjointe_lycee"], pp[c["code"]]["pers_id"], etat, pv])
            creneau += 1
    S.ecrire("18c_conseils_seances", ["id", "classe", "periode", "debut", "fin", "salle", "president_id", "secretaire_id", "etat", "pv_etat"], seances,
             "Un conseil par classe et par trimestre (T1 tenu, T2 planifié) ; président = adjoint(e) du cycle, secrétaire = professeur principal ; 4 créneaux par soir (vérifié sans chevauchement). Quelques procès-verbaux restent à rédiger (scénario).")
    delegues = []
    resp_par_foyer = {}
    for r_ in responsables: resp_par_foyer.setdefault(r_["foyer"], []).append(r_)
    for c in classes:
        el = [e for e in eleves_classe[c["code"]] if not e["sortie"]]; R.shuffle(el)
        for i, e in enumerate(el[:2]): delegues.append([uid("deleg", c["code"], "e", i), c["code"], "delegue_eleve", e["id"], "", int(i == 1)])
        for i, e in enumerate(el[2:4]):
            rr = resp_par_foyer.get(e["foyer"], [])
            if rr: delegues.append([uid("deleg", c["code"], "p", i), c["code"], "delegue_parent", e["id"], rr[0]["id"], int(i == 1)])
    S.ecrire("18d_conseils_delegues", ["id", "classe", "role", "eleve_id", "responsable_id", "suppleant"], delegues, "Délégués élèves (2) et délégués parents (2) par classe ; le délégué parent est un responsable de l'élève indiqué (vérifié).")
    orient = []; moy_g = {d_[1]: float(d_[3]) for d_ in decs}
    for e in actifs:
        g = moy_g.get(e["id"])
        if g is None or e["niveau"] not in ("3e", "2nde", "Tle"): continue
        if e["niveau"] == "3e": voeux = R.choices(["seconde_generale", "seconde_pro", "cap"], [0.7, 0.22, 0.08])[0]
        elif e["niveau"] == "2nde": voeux = R.choices(["premiere_generale", "premiere_techno", "premiere_pro"], [0.8, 0.12, 0.08])[0]
        else: voeux = R.choices(["licence", "bts", "cpge", "ecole_post_bac", "autre"], [0.38, 0.22, 0.14, 0.18, 0.08])[0]
        avis = "favorable" if g >= 11 else ("reserve" if g >= 9 else "defavorable")
        orient.append([uid("orient", e["id"], "T1"), e["id"], "T1", voeux, avis])
    S.ecrire("18e_conseils_orientation", ["id", "eleve_id", "periode", "voeu_provisoire", "avis_conseil"], orient, "Vœux provisoires d'orientation et avis du conseil (3e, 2nde, terminale), dérivés des moyennes T1.")

    # ---------------- CDI COMPTOIR (socle 45) ----------------
    notices = {}
    for l in livres: notices.setdefault(l[2], uid("notice", l[2]))
    S.ecrire("61b_cdi_notices", ["id", "titre", "genre", "public_vise"], [[nid, t, next(l[4] for l in livres if l[2] == t), "college" if i % 3 else "tous"] for i, (t, nid) in enumerate(notices.items())], "Notices du catalogue : 20 titres, plusieurs exemplaires chacun.")
    ouverts = {p[1] for p in prets if not p[5]}
    exem = []
    for i, l in enumerate(livres):
        statut = "emprunte" if l[0] in ouverts else "disponible"
        if i in (7, 83): statut = "perdu"
        if i in (19, 41, 99): statut = "en_reparation"
        exem.append([uid("exemplaire", l[0]), notices[l[2]], l[0], "CB-%06d" % (i + 1), statut, "Rayon %s" % l[4]])
    S.ecrire("61c_cdi_exemplaires", ["id", "notice_id", "ouvrage_id", "code_barres", "statut", "localisation"], exem, "Exemplaires étiquetés pour le comptoir (code-barres fictif) ; un exemplaire est emprunté s'il a un prêt ouvert (vérifié).")
    preteurs = {p[2] for p in prets}
    cartes = [[uid("carte", eid), "eleve", eid, "eleve", RENTREE.isoformat(), "active"] for eid in sorted(preteurs)]
    cartes += [[uid("carte", pid_), "personnel", pid_, "professeur", RENTREE.isoformat(), "active"] for pid_ in [p["pers_id"] for p in profs if p["matiere"] in ("FR", "HG")][:8]]
    S.ecrire("61d_cdi_cartes", ["id", "type_personne", "personne_id", "categorie", "emise_le", "statut"], cartes, "Cartes d'emprunteur émises (le jeton de carte est généré au chargement, jamais stocké ici).")
    S.ecrire("61e_cdi_categories", ["code", "libelle", "duree_jours", "plafond_prets", "prolongations_max"], [["eleve", "Élève", 21, 3, 1], ["professeur", "Professeur", 60, 10, 2], ["personnel", "Personnel", 30, 5, 1]], "Règles de prêt par catégorie d'emprunteur (le plafond est refusé au comptoir).")
    reserv = []
    for i, e in enumerate(R.sample(actifs, 12)):
        t = list(notices)[i % 20]
        reserv.append([uid("reservation", i), notices[t], e["id"], (JOUR - timedelta(R.randint(0, 12))).isoformat(), 1 + i % 3, ["en_attente", "en_attente", "prete", "annulee", "expiree", "en_attente"][i % 6]])
    S.ecrire("61f_cdi_reservations", ["id", "notice_id", "eleve_id", "date", "rang", "statut"], reserv, "Réservations de titres déjà empruntés (file d'attente par rang).")

    # ---------------- IA (socle 30) ----------------
    S.ecrire("90_ia_reglages", ["cle", "valeur", "commentaire"],
             [["fournisseur", "a_choisir_apres_garanties_contractuelles", "Mistral à étudier en priorité ; aucun fournisseur actif tant que les garanties contractuelles ne sont pas réelles"], ["mode_defaut", "propose_puis_confirme", "L'IA propose, l'humain valide ; aucun envoi automatique"],
              ["droits", "ceux_de_l_utilisateur", "L'IA n'a jamais plus de droits que la personne qui l'utilise et passe par les services métier"], ["donnees_nominatives_hors_ue", "interdit", "Aucune donnée d'élève ne sort de l'Union européenne"],
              ["journal_retention_jours", "365", "Journal des demandes (sans contenu), purgé ensuite"], ["cle_api_frontend", "jamais", "Aucune clé dans le navigateur ni dans les applications mobiles"], ["repli_externe", "interdit", "Pas de repli automatique vers un autre fournisseur"]],
             "Réglages d'amorce : aucune clé, aucun secret.")
    CAS = [("resume_fil", "Résumer un fil de messagerie", "prof|direction|cpe|administratif", "messagerie", "aucune", 0), ("brouillon_appreciation", "Proposer un brouillon d'appréciation", "prof", "notes|appreciations", "propose", 1),
           ("reformuler_message", "Reformuler un message aux familles", "prof|direction|cpe|administratif", "messagerie", "propose", 1), ("traduire_famille", "Traduire un message pour une famille allophone", "administratif|direction", "messagerie", "propose", 1),
           ("recherche_cdi", "Chercher un titre au CDI", "prof|eleve|administratif", "cdi", "aucune", 0), ("synthese_conseil", "Préparer la synthèse d'un conseil de classe", "prof|direction", "notes|assiduite", "propose", 1),
           ("expliquer_facture", "Expliquer une facture à une famille", "famille|compta", "facturation", "aucune", 0), ("tri_courrier", "Trier le courrier entrant du secrétariat", "administratif", "documents", "propose", 1),
           ("rapport_assiduite", "Commenter l'assiduité d'une classe", "cpe|direction", "assiduite", "aucune", 0), ("aide_edt", "Proposer une solution à un conflit d'emploi du temps", "direction", "edt", "propose", 1)]
    S.ecrire("90b_ia_cas_usage", ["code", "libelle", "profils", "domaines_lus", "ecriture", "confirmation_humaine"], [list(c) for c in CAS], "Cas d'usage ouverts ; toute action qui écrit ou envoie exige une confirmation humaine (vérifié).")
    prof_users = [p["pers_id"] for p in profs] + [pk["direction"], pk["adjoint"], pk["cpe1"], pk["secretaire"], pk["comptable"]]
    journal = []
    for i in range(80):
        cas = CAS[i % len(CAS)]; u = prof_users[(i * 7) % len(prof_users)]; d = JOUR - timedelta(R.randint(0, 40))
        st = R.choices(["propose", "accepte", "modifie", "refuse"], [0.2, 0.4, 0.3, 0.1])[0] if cas[5] else "sans_action"
        journal.append([uid("ia-journal", i), u, cas[0], horo(jo(d, -1), R.randint(8, 17), R.randint(0, 59)), st, R.randint(150, 1800), R.randint(80, 900), R.randint(700, 5200), "eleve" if cas[0] in ("brouillon_appreciation", "synthese_conseil") else "aucun"])
    S.ecrire("90c_ia_journal", ["id", "utilisateur_id", "cas_usage", "horodatage", "statut", "jetons_entree", "jetons_sortie", "duree_ms", "perimetre"], journal, "Journal des demandes à l'IA : jamais le contenu, seulement qui, quoi, quand et ce que l'humain en a fait.")
    brouillons = []
    cles_m = sorted(moy_mat.keys())
    for i, (el, m) in enumerate(cles_m[::max(1, len(cles_m) // 40)][:40]):
        brouillons.append([uid("ia-appr", el, m), el, m, "T1", appr(moy_mat[(el, m)], 20), ["brouillon", "relu", "valide", "rejete"][i % 4], pk["direction"] if i % 4 == 2 else ""])
    S.ecrire("90d_ia_brouillons_appreciation", ["id", "eleve_id", "matiere", "periode", "texte", "statut", "valide_par"], brouillons, "Brouillons proposés par l'IA ; seul un brouillon validé par un humain peut devenir une appréciation (vérifié).")

    # ---------------- NOTES DE FRAIS (socle 48 : achats et dépenses) ----------------
    S.ecrire("91_ndf_baremes", ["nature", "libelle", "plafond_centimes", "taux_km_centimes", "justificatif_au_dela_centimes"],
             [["km", "Indemnité kilométrique (barème de démonstration)", "", 60, ""], ["repas", "Repas", 2000, "", 2500], ["train", "Train", "", "", 0], ["peage", "Péage", "", "", 0], ["parking", "Stationnement", 3000, "", 0], ["hebergement", "Hébergement", 9000, "", 0], ["fournitures", "Petites fournitures", 6000, "", 0]],
             "Barème ILLUSTRATIF (non réglementaire).")
    agents_frais = [pk[k] for k in ("direction", "adjoint", "adjointe_lycee", "cpe1", "cdi", "pastorale", "gestionnaire", "secretaire")]
    ndf = []; lndf = []
    NAT = [("km", "Déplacement : réunion de réseau", None), ("repas", "Repas de midi (déplacement)", (1400, 1980)), ("train", "Billet de train", (2800, 11500)), ("peage", "Péage", (350, 1800)), ("parking", "Stationnement", (400, 1800)), ("hebergement", "Nuitée", (6500, 8900)), ("fournitures", "Fournitures", (1200, 5400))]
    mois_liste = []
    d_ = RENTREE.replace(day=1)
    while d_ <= JOUR.replace(day=1): mois_liste.append(d_); d_ = (d_.replace(day=28) + timedelta(5)).replace(day=1)
    n_id = 0
    for i, ag in enumerate(agents_frais):
        for mj in mois_liste[-3:]:
            if (i + mj.month) % 3 == 0: continue
            n_id += 1; nid = uid("ndf", ag, mj.isoformat()); courant = mj == mois_liste[-1]
            total = 0; nl = R.randint(2, 4)
            for k in range(nl):
                nat, lib, mm = NAT[R.randrange(len(NAT))]
                if nat == "km": km = R.randint(18, 160); mnt = km * 60
                else: km = ""; mnt = R.randint(*mm)
                jl = jo(mj + timedelta(R.randint(0, 24)), -1)
                if jl > JOUR: jl = jo(JOUR, -1)
                just = 0 if (nat == "repas" and mnt <= 2500) else 1
                lndf.append([uid("ndf-ligne", nid, k), nid, jl.isoformat(), nat, lib, km, mnt, just]); total += mnt
            statut = "brouillon" if courant and i % 2 else ("soumise" if courant else "payee")
            if not courant and i == 3 and mj == mois_liste[-2]: statut = "refusee"
            valid = "" if statut in ("brouillon", "soumise") else (pk["direction"] if ag == pk["gestionnaire"] else pk["gestionnaire"])
            ndf.append([nid, ag, mj.strftime("%Y-%m"), "Frais de mission %s" % mj.strftime("%m/%Y"), statut, total, valid, (mj.replace(day=28) + timedelta(8)).isoformat() if statut == "payee" else "", "Justificatif illisible" if statut == "refusee" else ""])
    # un dépassement de plafond de repas, signalé (scénario)
    for l in lndf:
        if l[3] == "repas": l[6] = 2680; l[7] = 1; break
    tot_n = {}
    for l in lndf: tot_n[l[1]] = tot_n.get(l[1], 0) + l[6]
    for n_ in ndf: n_[5] = tot_n[n_[0]]
    S.ecrire("91b_ndf_notes", ["id", "agent_id", "mois", "objet", "statut", "total_centimes", "valide_par", "paye_le", "motif_refus"], ndf, "Notes de frais ; le valideur n'est jamais le demandeur ; total = somme des lignes (vérifié).")
    S.ecrire("91c_ndf_lignes", ["id", "note_id", "date", "nature", "libelle", "km", "montant_centimes", "justificatif"], lndf, "Lignes de frais ; un repas dépasse le plafond (scénario de contrôle) ; indemnité km = km × taux du barème.")

    # ---------------- RÉGIES (socle 48 : caisse) ----------------
    REG_REC = uid("regie", "recettes"); REG_AV = uid("regie", "avances")
    S.ecrire("92_regies", ["id", "code", "libelle", "type", "regisseur_id", "suppleant_id", "plafond_centimes", "fond_de_caisse_centimes", "ouverture"],
             [[REG_REC, "REG-VS", "Régie de recettes — accueil (photocopies, carnets, badges, sorties)", "recettes", pk["accueil"], pk["secretaire"], 120000, 15000, RENTREE.isoformat()],
              [REG_AV, "REG-AV", "Régie d'avances — menues dépenses urgentes", "avances", pk["secretaire"], pk["accueil"], 30000, 30000, RENTREE.isoformat()]], "Deux régies : le régisseur n'est jamais son propre contrôleur.")
    ops = []; solde = {REG_REC: 15000, REG_AV: 30000}
    ops.append([uid("regop", "init", 1), REG_REC, RENTREE.isoformat(), "fond", "Fond de caisse initial", 15000, "especes", "PV-001", 15000])
    ops.append([uid("regop", "init", 2), REG_AV, RENTREE.isoformat(), "fond", "Avance initiale", 30000, "virement", "PV-002", 30000])
    RECETTES = [("Photocopies", 300, 1500), ("Carnet de liaison de remplacement", 500, 500), ("Badge de cantine", 600, 600), ("Participation sortie (acompte)", 1200, 4500), ("Duplicata de bulletin", 200, 200), ("Cotisation association sportive", 2500, 2500)]
    DEPENSES = [("Pharmacie (urgence)", 400, 1900), ("Taxi (élève malade)", 1800, 3500), ("Timbres et envois urgents", 600, 1600), ("Petite fourniture urgente", 500, 2200)]
    jours_reg = [d for d in jours_ouvres if RENTREE <= d <= JOUR]
    k_op = 0
    for d in jours_reg:
        for _ in range(R.randint(1, 4)):
            lib, lo, hi = R.choice(RECETTES); m = R.randint(lo, hi) if lo != hi else lo; k_op += 1
            solde[REG_REC] += m; ops.append([uid("regop", k_op), REG_REC, d.isoformat(), "recette", lib, m, R.choice(["especes", "especes", "cheque"]), "TK-%05d" % k_op, solde[REG_REC]])
        if d.weekday() == 4 or solde[REG_REC] > 90000:
            v = solde[REG_REC] - 15000
            if v > 0: k_op += 1; solde[REG_REC] -= v; ops.append([uid("regop", k_op), REG_REC, d.isoformat(), "versement_banque", "Versement à la banque (bordereau)", -v, "especes", "BV-%05d" % k_op, solde[REG_REC]])
        if R.random() < 0.12:
            lib, lo, hi = R.choice(DEPENSES); m = R.randint(lo, hi); k_op += 1; solde[REG_AV] -= m
            ops.append([uid("regop", k_op), REG_AV, d.isoformat(), "depense", lib, -m, "especes", "JU-%05d" % k_op, solde[REG_AV]])
            if solde[REG_AV] < 18000: rec = 30000 - solde[REG_AV]; k_op += 1; solde[REG_AV] += rec; ops.append([uid("regop", k_op), REG_AV, d.isoformat(), "reconstitution", "Reconstitution de l'avance par la comptable", rec, "virement", "RC-%05d" % k_op, solde[REG_AV]])
    S.ecrire("92b_regie_operations", ["id", "regie_id", "date", "nature", "libelle", "montant_centimes", "moyen", "piece", "solde_apres_centimes"], ops, "Opérations de caisse (+ entrées, − sorties) ; le solde courant reste entre 0 et le plafond (vérifié).")
    ctrl = []
    for rid_, code_ in ((REG_REC, "REG-VS"), (REG_AV, "REG-AV")):
        th = solde[rid_]; ecart = -200 if rid_ == REG_REC else 0
        ctrl.append([uid("regctl", rid_), rid_, jo(JOUR - timedelta(1), -1).isoformat(), th, th + ecart, ecart, pk["comptable"], "ecart_a_justifier" if ecart else "conforme"])
    S.ecrire("92c_regie_controles", ["id", "regie_id", "date", "solde_theorique_centimes", "solde_compte_centimes", "ecart_centimes", "controleur_id", "statut"], ctrl, "Contrôle de caisse par la comptable ; la régie de recettes présente un écart de 2,00 € à justifier (scénario).")

    # ---------------- PREMIER DEGRÉ (socle 52, école primaire rattachée) ----------------
    ECOLE = uid("ecole", 1)
    S.ecrire("95_pd_ecole", ["id", "nom", "type", "uai_fictif", "adresse", "code_postal", "commune", "rattache_a"],
             [[ECOLE, "École Sainte-Aurore (établissement fictif de démonstration)", "ecole_maternelle_elementaire", "0990998Y", "14 rue des Tilleuls", "99000", "Aurenceville", ETAB]], "Une école primaire fictive sous contrat, rattachée au même organisme de gestion.")
    CLP = [("TPS-PS", "ps", 1, 3), ("MS", "ms", 1, 4), ("GS", "gs", 1, 5), ("CP", "cp", 2, 6), ("CE1", "ce1", 2, 7), ("CE2", "ce2", 2, 8), ("CM1", "cm1", 3, 9), ("CM2", "cm2", 3, 10)]
    pd_pers = []; pd_cls = []
    for i, (code, niv, cyc, age) in enumerate(CLP):
        sx = R.choice("FFFM"); pren, nom = nouveau_nom(sx)
        pd_pers.append([uid("pd-pers", "pe", i), pren, nom, sx, "Professeur des écoles" + (" (directrice, déchargée)" if i == 6 else ""), "etat", "%s.%s.pe@%s" % (slug(pren), slug(nom), DOMAINE)])
        atsem = ""
        if cyc == 1:
            sx2 = "F"; p2, n2 = nouveau_nom(sx2); atsem = uid("pd-pers", "atsem", i)
            pd_pers.append([atsem, p2, n2, sx2, "ASEM (agente spécialisée des écoles maternelles)", "organisme_gestion", "%s.%s.asem@%s" % (slug(p2), slug(n2), DOMAINE)])
        pd_cls.append([uid("pd-classe", code), code, niv, cyc, ANNEE, pd_pers[-1 if not atsem else -2][0], atsem, 0])
    S.ecrire("95b_pd_personnels", ["id", "prenom", "nom", "sexe", "fonction", "employeur", "courriel"], pd_pers, "Enseignants (payés par l'État) et ASEM (salariées de l'OGEC).")
    pd_el = []; pd_foy = []; pd_resp = []; pd_liens_exist = []
    foy_existants = [f for f in foyers_rows if f[5] == "ensemble"]; R.shuffle(foy_existants)
    fratries = iter(foy_existants[:14])
    for cl_i, (code, niv, cyc, age) in enumerate(CLP):
        eff = R.randint(20, 25) if cyc > 1 else R.randint(18, 22)
        for i in range(eff):
            sx = R.choice("FM"); pren, nom = nouveau_nom(sx); foyer = None
            if len(pd_el) % 12 == 3:
                fx = next(fratries, None)
                if fx: foyer = fx[0]; nom = fx[1]
            naiss = date(an0 - age, R.randint(1, 12), R.randint(1, 28))
            if foyer is None:
                foyer = uid("pd-foyer", code, i); pd_foy.append([foyer, nom, "%d %s" % (R.randint(1, 80), R.choice(RUES)), "99000", "Aurenceville", "ensemble", tel(R)])
                for k, rl in enumerate(("mere", "pere") if R.random() < 0.8 else ("mere",)):
                    sxr = "F" if rl == "mere" else "M"; pr_ = R.choice(PRENOMS_F if sxr == "F" else PRENOMS_M)
                    pd_resp.append([uid("pd-resp", code, i, k), foyer, pr_, nom, sxr, "%s.%s.%s@%s" % (slug(pr_), slug(nom), code.lower().replace("-", ""), DOMAINE), tel(R), rl])
            pd_el.append([uid("pd-eleve", code, i), pren, nom, sx, naiss.isoformat(), code, foyer, R.choices(["cantine", "garderie", "externe"], [0.55, 0.15, 0.3])[0]])
    eff_cl = {}
    for e_ in pd_el: eff_cl[e_[5]] = eff_cl.get(e_[5], 0) + 1
    for c_ in pd_cls: c_[7] = eff_cl[c_[1]]
    S.ecrire("95c_pd_classes", ["id", "code", "niveau", "cycle", "annee", "enseignant_id", "asem_id", "effectif"], pd_cls, "8 classes : 3 de maternelle (cycle 1, avec une ASEM chacune), CP à CM2.")
    S.ecrire("95d_pd_foyers", ["id", "nom", "adresse", "code_postal", "commune", "situation", "telephone"], pd_foy, "Foyers propres à l'école ; 14 enfants partagent le foyer d'un élève du collège-lycée (fratrie inter-cycles : facture unique, scénario).")
    S.ecrire("95e_pd_responsables", ["id", "foyer_id", "prenom", "nom", "sexe", "courriel", "telephone", "lien"], pd_resp, "Responsables des foyers propres à l'école.")
    S.ecrire("95f_pd_eleves", ["id", "prenom", "nom", "sexe", "date_naissance", "classe", "foyer_id", "service"], pd_el, "Élèves du premier degré ; foyer_id vise 95d ou, pour une fratrie, le fichier 09.")
    DOM1 = ["Mobiliser le langage dans toutes ses dimensions", "Agir, s'exprimer, comprendre à travers l'activité physique", "Agir, s'exprimer, comprendre à travers les activités artistiques", "Acquérir les premiers outils mathématiques", "Explorer le monde"]
    DOM2 = ["Français", "Mathématiques", "Questionner le monde", "Éducation physique et sportive", "Arts plastiques et éducation musicale", "Langue vivante"]
    cyc_de = {c[0]: c[2] for c in CLP}; livret = []
    for e_ in pd_el:
        base = R.gauss(2.7, 0.7)
        for j, dom in enumerate(DOM1 if cyc_de[e_[5]] == 1 else DOM2):
            n_ = max(1, min(4, int(round(base + R.gauss(0, 0.6))))); livret.append([uid("pd-livret", e_[0], j, "T1"), e_[0], "T1", dom, n_])
    S.ecrire("95g_pd_livret", ["id", "eleve_id", "periode", "domaine", "niveau_maitrise"], livret, "Livret scolaire du 1er trimestre : maîtrise de 1 (non atteint) à 4 (dépassé), par domaine du cycle.")
    pd_abs = []
    for i in range(110):
        e_ = R.choice(pd_el); d = jo(JOUR - timedelta(R.randint(0, 60)), -1)
        pd_abs.append([uid("pd-abs", i), e_[0], d.isoformat(), R.choice(["absence", "absence", "retard"]), R.choice(["maladie", "rendez-vous médical", "raison familiale", "non justifié"])])
    S.ecrire("95h_pd_presence", ["id", "eleve_id", "date", "type", "motif"], pd_abs, "Absences et retards du premier degré (registre d'appel du matin).")

    # ---------------- hooks de démonstration ----------------
    hooks = {"jour_reference": JOUR.isoformat(), "annee": ANNEE, "mot_de_passe_unique": MDP_DEMO, "etablissement_id": ETAB,
             "personas_eleves": {k: {"eleve_id": v["id"], "nom": "%s %s" % (v["prenom"], v["nom"]), "classe": v["classe"], "etiquettes": sorted(v["tags"]), "foyer_id": v["foyer"], "responsables": [{"courriel": r["courriel"], "nom": "%s %s" % (r["prenom"], r["nom"])} for r in responsables if r["foyer"] == v["foyer"]]} for k, v in P.items()},
             "comptes_personnel": {k: {"courriel": pers_idx[pk[k]]["courriel"], "nom": "%s %s" % (pers_idx[pk[k]]["prenom"], pers_idx[pk[k]]["nom"]), "profil": pers_idx[pk[k]]["profil"]} for k in pk},
             "professeur_exemples": [{"nom": "%s %s" % (p["prenom"], p["nom"]), "courriel": pers_idx[p["pers_id"]]["courriel"], "matiere": p["matiere"]} for p in profs[:6]],
             "professeurs_principaux": {k: {"nom": "%s %s" % (v["prenom"], v["nom"]), "courriel": pers_idx[v["pers_id"]]["courriel"]} for k, v in pp.items()}}
    with open(os.path.join(a.sortie, "00_hooks_demo.json"), "w", encoding="utf-8") as f: json.dump(hooks, f, ensure_ascii=False, indent=2)
    S.manifest["_meta"] = {"jour_reference": JOUR.isoformat(), "graine": a.graine, "annee": ANNEE, "eleves": len(eleves), "classes": len(classes), "personnels": len(personnels), "enseignants": len(profs), "factures": len(inv_rows), "ecritures_lignes": len(ecr), "bulletins": len(bulletins), "etudiants_bts": len(etud_bts), "etudiants_cpge": len(etud_cpge), "eleves_primaire": len(pd_el), "dossiers_bourse": len(doss), "notes_de_frais": len(ndf), "operations_regie": len(ops)}
    with open(os.path.join(a.sortie, "MANIFEST.json"), "w", encoding="utf-8") as f: json.dump(S.manifest, f, ensure_ascii=False, indent=2)
    print(json.dumps(S.manifest["_meta"], ensure_ascii=False))

if __name__ == "__main__": main()
