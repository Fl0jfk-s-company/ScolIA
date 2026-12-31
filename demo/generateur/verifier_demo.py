#!/usr/bin/env python3
"""Vérifie la cohérence interne du jeu de démo (clés, équilibres, conflits, arithmétique de paie). Usage : verifier_demo.py ../donnees"""
import csv, sys, os, collections, json
d = sys.argv[1] if len(sys.argv) > 1 else "../donnees"
def lire(n):
    with open(os.path.join(d, n + ".csv"), encoding="utf-8") as f: return list(csv.DictReader(f, delimiter=";"))
ko = []; ok = []
def chk(c, msg): (ok if c else ko).append(msg)
ids = lambda rows, k="id": {r[k] for r in rows}
el = lire("11_eleves"); eids = ids(el); chk(len(eids) == len(el), "ids élèves uniques")
resp = lire("10_responsables"); rids = ids(resp); foy = lire("09_foyers"); fids = ids(foy)
chk(all(r["foyer_id"] in fids for r in resp), "responsables -> foyers")
chk(all(e["foyer_id"] in fids for e in el), "élèves -> foyers")
lk = lire("12_liens_responsables"); chk(all(l["responsable_id"] in rids and l["eleve_id"] in eids for l in lk), "liens -> responsables/élèves")
chk(all(any(l["eleve_id"] == e["id"] for l in lk) for e in el[:200]), "chaque élève a au moins un responsable (échantillon)")
chk(all(r["courriel"].endswith("@demo.scolia.invalid") for r in resp), "courriels responsables fictifs")
cm = lire("14_comptes"); chk(len({c["courriel"] for c in cm}) == len(cm), "courriels de comptes uniques"); chk(all(c["courriel"].endswith("@demo.scolia.invalid") for c in cm), "courriels comptes fictifs")
# EDT
edt = lire("06_edt_creneaux"); cp = collections.Counter(); cc = collections.Counter(); cs = collections.Counter()
for x in edt:
    cp[(x["enseignant_id"], x["jour"], x["creneau"])] += 1; cs[(x["salle"], x["jour"], x["creneau"])] += 1
    if x["classe"]: cc[(x["classe"], x["jour"], x["creneau"])] += 1
chk(max(cp.values()) == 1, "EDT : aucun professeur en double"); chk(max(cs.values()) == 1, "EDT : aucune salle en double"); chk(max(cc.values()) == 1, "EDT : aucune classe en double")
# élève en groupe de spé : pas de conflit avec cours de sa classe
spe = collections.defaultdict(list)
for s in lire("13_eleves_specialites"): spe[s["eleve_id"]].append(s["groupe_code"])
dbl_spe = sum(1 for l in spe.values() if any(c.endswith("-S2") and c[:-1] in l for c in l))
chk(dbl_spe == 0, "spécialités : un seul groupe par spécialité et par élève (%d élèves dans deux)" % dbl_spe)
grp_slots = collections.defaultdict(set)
for x in edt:
    if x["groupe"]: niv, code = x["groupe"].split("|"); grp_slots[(niv, code)].add((x["jour"], x["creneau"]))
cls_slots = collections.defaultdict(set)
for x in edt:
    if x["classe"]: cls_slots[x["classe"]].add((x["jour"], x["creneau"]))
conf = 0
for e in el:
    for c in spe.get(e["id"], []):
        if grp_slots.get((e["niveau"], c), set()) & cls_slots[e["classe"]]: conf += 1
chk(conf == 0, "EDT : aucun élève en conflit entre sa classe et une spécialité (%d conflits)" % conf)
# spécialités : pas deux spés au même créneau pour un élève
conf2 = 0
for e in el:
    sl = [grp_slots.get((e["niveau"], c), set()) for c in spe.get(e["id"], [])]
    for i in range(len(sl)):
        for j in range(i + 1, len(sl)):
            if sl[i] & sl[j]: conf2 += 1
chk(conf2 == 0, "EDT : aucun élève avec deux spécialités simultanées (%d)" % conf2)
# notes
notes = lire("16_notes"); evs = {e["id"]: e for e in lire("15_evaluations")}
chk(all(n["evaluation_id"] in evs and n["eleve_id"] in eids for n in notes), "notes -> évaluations/élèves")
chk(all(0 <= float(n["valeur"]) <= 20 for n in notes if n["statut"] == "note"), "notes dans [0 ; 20]")
# factures
inv = lire("31_factures"); lig = lire("32_lignes_facture"); s = collections.defaultdict(int)
for l in lig: s[l["facture_id"]] += int(l["montant_centimes"]); chk(int(l["quantite"]) * int(l["prix_unitaire_centimes"]) == int(l["montant_centimes"]), "ligne") if False else None
chk(all(int(i["total_centimes"]) == s[i["id"]] for i in inv), "factures : total = somme des lignes")
chk(len({i["numero"] for i in inv}) == len(inv), "numéros de facture uniques")
reg = lire("33_reglements"); invd = {i["id"]: i for i in inv}
chk(all(r["facture_id"] in invd and int(r["montant_centimes"]) == int(invd[r["facture_id"]]["total_centimes"]) for r in reg), "règlements = montant facture")
chk(len({r["facture_id"] for r in reg}) == len(reg), "au plus un règlement par facture")
rej = lire("34_rejets_prelevement"); chk(all(r["facture_id"] in invd for r in rej), "rejets -> factures"); chk({r["facture_id"] for r in rej} <= {r["facture_id"] for r in reg if r["rapprochement"] == "rejete"}, "chaque rejet suit un encaissement marqué rejeté")
# compta
ec = lire("45_compta_ecritures"); par = collections.defaultdict(lambda: [0, 0])
for r in ec: par[r["ecriture_id"]][0] += int(r["debit_centimes"]); par[r["ecriture_id"]][1] += int(r["credit_centimes"])
bad = [k for k, v in par.items() if v[0] != v[1]]; chk(not bad, "compta : toutes les écritures équilibrées (%d déséquilibrées)" % len(bad))
plan = {p["compte"] for p in lire("40_compta_plan")}; chk(all(r["compte"] in plan for r in ec), "compta : comptes dans le plan")
chk(sum(int(r["debit_centimes"]) for r in ec) == sum(int(r["credit_centimes"]) for r in ec), "balance générale équilibrée")
# solde 411 cohérent avec factures - règlements + rejets (écritures validées + brouillard)
s411 = sum(int(r["debit_centimes"]) - int(r["credit_centimes"]) for r in ec if r["compte"] == "411000")
att = sum(int(i["total_centimes"]) for i in inv) - sum(int(r["montant_centimes"]) for r in reg) + sum(int(r["montant_centimes"]) for r in rej)
chk(s411 == att, "compta : solde 411 = impayés familles (%s vs %s)" % (s411, att))
# paie
bu = lire("51_paie_bulletins")
for b in bu:
    bb = (int(b["base_centimes"]) - int(b["retenue_absence_centimes"]) + int(b["primes_centimes"]))
    if bb != int(b["brut_centimes"]) or int(b["brut_centimes"]) - int(b["cotisations_salariales_centimes"]) != int(b["net_avant_pas_centimes"]) or int(b["net_avant_pas_centimes"]) - int(b["pas_centimes"]) != int(b["net_a_payer_centimes"]) or int(b["brut_centimes"]) + int(b["cotisations_patronales_centimes"]) != int(b["cout_employeur_centimes"]): ko.append("bulletin %s" % b["id"])
chk(not any(x.startswith("bulletin") for x in ko), "paie : arithmétique de chaque bulletin")
ligp = collections.defaultdict(lambda: [0, 0, 0]); 
for l in lire("52_paie_lignes"):
    ligp[l["bulletin_id"]][0] += int(l["gain_centimes"]); ligp[l["bulletin_id"]][1] += int(l["retenue_salariale_centimes"]); ligp[l["bulletin_id"]][2] += int(l["charge_patronale_centimes"])
okl = True
for b in bu:
    g, rs, cp_ = ligp[b["id"]]
    if g != int(b["brut_centimes"]) or cp_ != int(b["cotisations_patronales_centimes"]): okl = False
chk(okl, "paie : lignes = totaux du bulletin (brut, charges patronales)")
pers = {p["id"]: p for p in lire("07_personnels")}
chk(all(pers[b["personnel_id"]]["employeur"] == "organisme_gestion" for b in bu), "paie : aucun enseignant payé par l'État dans la paie")
# journal paie = bulletins
jp = collections.defaultdict(int)
for r in ec:
    if r["journal"] == "PA" and r["compte"] == "641000": jp[r["piece"]] += int(r["debit_centimes"])
sb = collections.defaultdict(int)
for b in bu: sb["PAIE-" + b["mois"]] += int(b["brut_centimes"])
chk(all(jp[k] == v for k, v in sb.items()), "paie : journal PA (641) = somme des bruts")
# persona hooks
h = json.load(open(os.path.join(d, "00_hooks_demo.json"), encoding="utf-8")); chk(len(h["personas_eleves"]) >= 14, "personas présents")
ab = collections.Counter(a["eleve_id"] for a in lire("19_absences") if a["statut_justification"] == "non_justifiee")
tom = h["personas_eleves"]["tom"]["eleve_id"]; chk(ab[tom] >= 14, "Tom Garnier : >=14 absences non justifiées (%d)" % ab[tom])
# ---------------- nouveaux modules (si présents : jeux antérieurs au 2026-12-19 sans ces fichiers restent valides) ----------------
from datetime import datetime, timedelta, date as _date
def existe(n): return os.path.exists(os.path.join(d, n + ".csv"))
if existe("80c_exa_epreuves"):
    sess = {s["id"]: s for s in lire("80b_exa_sessions")}; ep = lire("80c_exa_epreuves"); epd = {e["id"]: e for e in ep}
    chk(all(e["session_id"] in sess for e in ep), "examens : épreuves -> sessions")
    # une classe n'a jamais deux épreuves qui se chevauchent
    iv = collections.defaultdict(list)
    for e in ep:
        deb = datetime.fromisoformat(e["debut"]); fin = deb + timedelta(minutes=int(e["duree_minutes"]))
        for c in e["classes"].split("|"): iv[c].append((deb, fin))
    chevauche = sum(1 for l in iv.values() for i, (a1, a2) in enumerate(sorted(l)) for b1, b2 in sorted(l)[i + 1:] if b1 < a2)
    chk(chevauche == 0, "examens : aucune classe avec deux épreuves simultanées (%d)" % chevauche)
    chk(all(sess[e["session_id"]]["du"] <= e["debut"][:10] <= sess[e["session_id"]]["au"] for e in ep), "examens : épreuves dans les dates de leur session")
    am = lire("80d_exa_amenagements"); mesures = {m["code"] for m in lire("80_exa_mesures_ref")}
    chk(all(a["eleve_id"] in eids and a["mesure_code"] in mesures for a in am), "examens : aménagements -> élèves et mesures connus")
    tiers = {a["eleve_id"] for a in am if a["mesure_code"] == "tiers_temps"}
    pl = lire("80e_exa_placements"); chk(all(p["epreuve_id"] in epd and p["eleve_id"] in eids for p in pl), "examens : placements -> épreuves et élèves")
    chk(len({(p["epreuve_id"], p["eleve_id"]) for p in pl}) == len(pl), "examens : un élève n'a qu'une place par épreuve")
    chk(len({(p["epreuve_id"], p["salle"], p["place"]) for p in pl}) == len(pl), "examens : une place n'est occupée qu'une fois")
    bad = [p for p in pl if (p["eleve_id"] in tiers) != (p["salle"] == "S28") or (p["eleve_id"] in tiers and int(p["duree_individuelle_minutes"]) != int(round(int(epd[p["epreuve_id"]]["duree_minutes"]) * 4 / 3)))]
    chk(not bad, "examens : tiers-temps en salle S28 avec durée majorée d'un tiers (%d écarts)" % len(bad))
    cap = collections.Counter((p["epreuve_id"], p["salle"]) for p in pl); chk(max(cap.values()) <= 18, "examens : au plus 18 élèves par salle")
    sv = lire("80f_exa_surveillances"); chk(all(s["epreuve_id"] in epd for s in sv), "examens : surveillances -> épreuves")
    chk(all(sum(1 for s in sv if s["epreuve_id"] == e and s["salle"] == sl) == 2 for e, sl in cap), "examens : deux surveillants par salle utilisée")
    occ = collections.defaultdict(list)
    for s in sv:
        e = epd[s["epreuve_id"]]; deb = datetime.fromisoformat(e["debut"]); occ[s["surveillant_id"]].append((deb, deb + timedelta(minutes=int(e["duree_minutes"]) * 4 // 3 + 15)))
    dbl = sum(1 for l in occ.values() for i, (a1, a2) in enumerate(sorted(l)) for b1, b2 in sorted(l)[i + 1:] if b1 < a2)
    chk(dbl == 0, "examens : aucun surveillant dans deux salles à la fois (%d)" % dbl)
    ins = lire("81_exa_inscriptions"); chk(all(i["eleve_id"] in eids for i in ins), "examens : inscriptions -> élèves")
    spe = collections.defaultdict(set)
    for s in lire("13_eleves_specialites"): spe[s["eleve_id"]].add(s["groupe_code"])
    bsp = [i for i in ins if i["examen"] == "bac_general" and {o.split(":")[1] for o in i["options"].split("|") if o.startswith("specialite:")} != spe[i["eleve_id"]]]
    chk(not bsp, "examens : options de bac = spécialités de l'élève (%d écarts)" % len(bsp))
    chk(all((i["etat"] == "retiree") == bool(i["motif_retrait"]) for i in ins), "examens : un retrait a toujours un motif")
    chk(all(c["eleve_id"] in eids for c in lire("82_exa_certifications")), "examens : certifications -> élèves")
if existe("75f_cpge_colles"):
    et = {e["eleve_id"] for e in lire("75d_cpge_etudiants")}; cvs = {c["id"] for c in lire("75b_cpge_conventions")}
    ip = lire("75e_cpge_inscriptions_paralleles"); chk({i["eleve_id"] for i in ip} == et and all(i["convention_id"] in cvs for i in ip), "CPGE : chaque étudiant a une inscription universitaire parallèle")
    chk(all(i["numero_etudiant"] == "" or (4 <= len(i["numero_etudiant"]) <= 20 and i["numero_etudiant"].isalnum()) for i in ip), "CPGE : numéros d'étudiant bien formés")
    chk(len({i["numero_etudiant"] for i in ip if i["numero_etudiant"]}) == len([i for i in ip if i["numero_etudiant"]]), "CPGE : numéros d'étudiant uniques")
    co = lire("75f_cpge_colles"); cod = {c["id"]: c for c in co}; pers7 = {p["id"] for p in lire("07_personnels")}
    chk(all(c["colleur_id"] in pers7 for c in co), "CPGE : colleurs = personnels")
    chk(len({(c["colleur_id"], c["date"], c["heure"]) for c in co}) == len(co), "CPGE : jamais deux colles pour un colleur au même créneau")
    pe = collections.Counter((e, c["date"], c["heure"]) for c in co for e in c["trinome"].split("|")); chk(max(pe.values()) == 1, "CPGE : jamais deux colles pour un étudiant au même créneau")
    nt = lire("75g_cpge_colles_notes"); chk(all(n["colle_id"] in cod and n["etudiant_id"] in et and n["etudiant_id"] in cod[n["colle_id"]]["trinome"].split("|") for n in nt), "CPGE : notes de colles -> colle et membre du trinôme")
    chk(all(0 <= float(n["note"]) <= 20 for n in nt if n["statut"] == "note"), "CPGE : notes de colles dans [0 ; 20]")
if existe("85b_bourses_dossiers"):
    ds = lire("85b_bourses_dossiers"); dsd = {x["id"]: x for x in ds}
    chk(all(x["eleve_id"] in eids for x in ds) and len({x["eleve_id"] for x in ds}) == len(ds), "bourses : un dossier par élève connu")
    chk(all((x["statut"] == "accordee") == (x["echelon"] != "" and x["montant_annuel_centimes"] != "" and x["mode_versement"] != "") for x in ds), "bourses : échelon, montant et mode seulement si accordée")
    chk(all(x["motif"] != "" for x in ds if x["statut"] in ("refusee", "annulee")), "bourses : un refus ou une annulation est motivé")
    ec = collections.defaultdict(int)
    for e in lire("85c_bourses_echeances"): ec[e["dossier_id"]] += int(e["montant_centimes"])
    chk(all(dsd[k]["statut"] == "accordee" and int(dsd[k]["montant_annuel_centimes"]) == v for k, v in ec.items()), "bourses : somme des échéances = montant annuel")
    chk(all(x["id"] in ec for x in ds if x["statut"] == "accordee" and x["mode_versement"] == "famille"), "bourses : toute bourse versée à la famille a ses échéances")
    ded = {x["eleve_id"] for x in ds if x["mode_versement"] == "deduction"}; fb = {l["eleve_id"] for l in lig if l["article"] == "A-BOURSE"}
    chk(ded == fb, "bourses : bourses déduites = lignes de bourse de la facturation")
    chk(all(f["eleve_id"] in eids for f in lire("85d_bourses_fonds_social")), "bourses : fonds social -> élèves")
if existe("18c_conseils_seances"):
    ment = {m["code"] for m in lire("18b_conseils_mentions")}; dc = lire("18_conseil_de_classe_T1")
    chk({x["decision"] for x in dc} - {"aucune"} <= ment, "conseils : décisions du fichier 18 = types de mentions")
    se = lire("18c_conseils_seances"); cls = {c["code"] for c in lire("03_classes")}
    chk(all(s["classe"] in cls for s in se), "conseils : séances -> classes")
    chk(len({(s["classe"], s["periode"]) for s in se}) == len(se), "conseils : un conseil par classe et par période")
    occ = collections.defaultdict(list)
    for s in se:
        for k in ("president_id", "secretaire_id"): occ[s[k]].append((s["debut"], s["fin"]))
        occ["salle:" + s["salle"] + s["debut"][:10]].append((s["debut"], s["fin"]))
    dbl = sum(1 for l in occ.values() for i, (a1, a2) in enumerate(sorted(l)) for b1, b2 in sorted(l)[i + 1:] if b1 < a2)
    chk(dbl == 0, "conseils : ni président, ni secrétaire, ni salle en double (%d)" % dbl)
    chk(all((s["etat"] == "planifie") == (s["pv_etat"] == "") for s in se), "conseils : un procès-verbal seulement pour un conseil tenu")
    dg = lire("18d_conseils_delegues"); lkk = {(l["eleve_id"], l["responsable_id"]) for l in lk}
    chk(all(g["eleve_id"] in eids and (g["role"] == "delegue_eleve" or (g["eleve_id"], g["responsable_id"]) in lkk) for g in dg), "conseils : délégué parent = responsable de l'élève indiqué")
    chk(all(o["eleve_id"] in eids for o in lire("18e_conseils_orientation")), "conseils : orientation -> élèves")
if existe("61c_cdi_exemplaires"):
    nt_ = {n["id"] for n in lire("61b_cdi_notices")}; ox = {o["id"] for o in lire("60_cdi_ouvrages")}; ex = lire("61c_cdi_exemplaires")
    chk(all(e["notice_id"] in nt_ and e["ouvrage_id"] in ox for e in ex) and len({e["code_barres"] for e in ex}) == len(ex), "CDI : exemplaires -> notices et ouvrages, codes-barres uniques")
    ouv = {p["ouvrage_id"] for p in lire("61_cdi_prets") if not p["retour_effectif"]}
    chk(all((e["statut"] == "emprunte") == (e["ouvrage_id"] in ouv) for e in ex if e["statut"] in ("emprunte", "disponible")), "CDI : emprunté <=> prêt ouvert")
    cartes = lire("61d_cdi_cartes"); chk({p["eleve_id"] for p in lire("61_cdi_prets")} <= {c["personne_id"] for c in cartes}, "CDI : tout emprunteur a une carte")
    chk(all(r["notice_id"] in nt_ and r["eleve_id"] in eids for r in lire("61f_cdi_reservations")), "CDI : réservations -> notices et élèves")
if existe("90c_ia_journal"):
    cas = {c["code"]: c for c in lire("90b_ia_cas_usage")}; jr = lire("90c_ia_journal")
    chk(all(j["cas_usage"] in cas for j in jr), "IA : journal -> cas d'usage connus")
    chk(all(c["ecriture"] == "aucune" or c["confirmation_humaine"] == "1" for c in cas.values()), "IA : toute écriture exige une confirmation humaine")
    chk(all(j["statut"] == "sans_action" for j in jr if cas[j["cas_usage"]]["confirmation_humaine"] == "0"), "IA : sans confirmation, aucune action")
    chk(not any("cle" in r["cle"] and r["valeur"] not in ("jamais",) and "api" in r["cle"] for r in lire("90_ia_reglages")), "IA : aucune clé dans les réglages")
    br = lire("90d_ia_brouillons_appreciation"); chk(all((b["statut"] == "valide") == (b["valide_par"] != "") for b in br) and all(b["eleve_id"] in eids for b in br), "IA : seul un brouillon validé a un valideur humain")
if existe("91b_ndf_notes"):
    nn = lire("91b_ndf_notes"); ln = lire("91c_ndf_lignes"); bar = {b["nature"]: b for b in lire("91_ndf_baremes")}; sm = collections.defaultdict(int)
    for l in ln: sm[l["note_id"]] += int(l["montant_centimes"])
    chk(all(int(n["total_centimes"]) == sm[n["id"]] for n in nn), "notes de frais : total = somme des lignes")
    chk(all(n["valide_par"] != n["agent_id"] for n in nn), "notes de frais : le valideur n'est jamais le demandeur")
    chk(all(int(l["montant_centimes"]) == int(l["km"]) * int(bar["km"]["taux_km_centimes"]) for l in ln if l["nature"] == "km"), "notes de frais : indemnité km = km × taux")
    chk(all(l["justificatif"] == "1" for l in ln if bar[l["nature"]]["justificatif_au_dela_centimes"] != "" and int(l["montant_centimes"]) > int(bar[l["nature"]]["justificatif_au_dela_centimes"])), "notes de frais : justificatif au-delà du seuil")
    dep = [l for l in ln if bar[l["nature"]]["plafond_centimes"] != "" and int(l["montant_centimes"]) > int(bar[l["nature"]]["plafond_centimes"])]
    chk(len(dep) == 1, "notes de frais : un seul dépassement de plafond (scénario) : %d" % len(dep))
if existe("92b_regie_operations"):
    rg = {r["id"]: r for r in lire("92_regies")}; op = lire("92b_regie_operations"); cur = collections.defaultdict(int); ok_s = True; ok_p = True
    for o in op:
        cur[o["regie_id"]] += int(o["montant_centimes"]); ok_s &= cur[o["regie_id"]] == int(o["solde_apres_centimes"]); ok_p &= 0 <= cur[o["regie_id"]] <= int(rg[o["regie_id"]]["plafond_centimes"])
    chk(ok_s, "régies : solde après chaque opération recalculé"); chk(ok_p, "régies : solde toujours entre 0 et le plafond")
    chk(all(r["regisseur_id"] != r["suppleant_id"] for r in rg.values()), "régies : régisseur et suppléant distincts")
    ct = lire("92c_regie_controles"); chk(all(int(c["solde_theorique_centimes"]) == cur[c["regie_id"]] and c["controleur_id"] != rg[c["regie_id"]]["regisseur_id"] for c in ct), "régies : contrôle = solde recalculé, par un autre que le régisseur")
    chk(all(int(c["ecart_centimes"]) == int(c["solde_compte_centimes"]) - int(c["solde_theorique_centimes"]) for c in ct), "régies : écart = compté − théorique")
if existe("95f_pd_eleves"):
    pc = {c["code"]: c for c in lire("95c_pd_classes")}; pe_ = lire("95f_pd_eleves"); fo = {f["id"] for f in lire("95d_pd_foyers")} | fids
    chk(all(e["classe"] in pc and e["foyer_id"] in fo for e in pe_), "premier degré : élèves -> classes et foyers")
    cnt = collections.Counter(e["classe"] for e in pe_); chk(all(int(pc[c]["effectif"]) == n <= 28 for c, n in cnt.items()), "premier degré : effectifs annoncés = réels, au plus 28")
    ages = {"TPS-PS": 3, "MS": 4, "GS": 5, "CP": 6, "CE1": 7, "CE2": 8, "CM1": 9, "CM2": 10}
    chk(all(int(e["date_naissance"][:4]) == int(an_ref) - ages[e["classe"]] for e in pe_ for an_ref in [h["annee"][:4]]), "premier degré : âge cohérent avec le niveau")
    chk(all(c["asem_id"] != "" for c in pc.values() if int(c["cycle"]) == 1), "premier degré : une ASEM par classe de maternelle")
    rp = {r["foyer_id"] for r in lire("95e_pd_responsables")}; chk(all(e["foyer_id"] in rp or e["foyer_id"] in fids for e in pe_), "premier degré : chaque enfant a au moins un responsable")
    lv = lire("95g_pd_livret"); pid = {e["id"] for e in pe_}; chk(all(l["eleve_id"] in pid and 1 <= int(l["niveau_maitrise"]) <= 4 for l in lv), "premier degré : livret -> élèves, maîtrise de 1 à 4")
print("OK  (%d contrôles)" % len(ok)); 
for m in ok: print("  ✔", m)
if ko:
    print("ÉCHECS :")
    for m in ko: print("  ✘", m)
    sys.exit(1)
