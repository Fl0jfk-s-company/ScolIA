#!/usr/bin/env python3
"""Seconde implémentation, INDÉPENDANTE, du calcul de la paie (lot RH12) : sert à produire les cas de référence de `cas_generes.rs`.

Écrite à partir des règles décrites dans `crates/ent-paie/src/calcul.rs` (en-tête) et dans `docs/socles/49_PAIE.md` §34.3, avec des
fractions exactes (`fractions.Fraction`) et une puissance en précision décimale de 60 chiffres : ni le même code ni la même arithmétique
que le moteur Rust. Elle détecte les erreurs de programmation ; elle ne valide PAS le droit : les valeurs ci-dessous sont des valeurs
D'ESSAI (jamais celles du référentiel), et les règles marquées [NV] attendent l'expert paie (K-RH10).

Usage : python3 generer.py > cas_generes.rs
"""
from fractions import Fraction as F
from decimal import Decimal, getcontext
import sys

getcontext().prec = 60
UN = 1_000_000


def rnd(x):
    x = F(x)
    q, r = divmod(abs(x.numerator), x.denominator)
    if 2 * r >= x.denominator:
        q += 1
    return q if x >= 0 else -q


def pm(base, taux):
    return rnd(F(base) * taux / UN)


# ---------------------------------------------------------------- valeurs d'essai du référentiel
NAT = {
    "plafond_ss_mensuel": 400500, "plafond_ss_horaire": 2600, "smic_horaire": 1202, "heures_temps_plein_mensuelles": 15167,
    "pss_multiple_t2": 8_000_000, "pss_multiple_chomage": 4_000_000, "pss_multiple_csg": 4_000_000,
    "rgdu_tmin": 20_000, "rgdu_tdelta_moins_50": 378_100, "rgdu_tdelta_50_et_plus": 382_100, "rgdu_puissance": 1_750_000,
    "rgdu_seuil_smic": 3_000_000, "rgdu_smic_horaire": 1202, "rgdu_at_mp_max": 4_900, "rgdu_retraite_compl_max": 60_100, "apprenti_seuil_smic_anterieur": 790_000,
    "exoneration_ir_apprenti_plafond": 2_187_600, "taux_csg_deductible": 68_000, "taux_csg_non_deductible": 24_000, "taux_crds": 5_000,
    "abattement_csg_crds": 17_500, "taux_vieillesse_plafonnee_sal": 69_000, "taux_vieillesse_plafonnee_pat": 85_500,
    "taux_vieillesse_deplafonnee_sal": 4_000, "taux_vieillesse_deplafonnee_pat": 20_200, "taux_maladie_pat": 70_000,
    "taux_maladie_pat_haut": 130_000, "seuil_maladie_pat_smic": 2_500_000, "taux_allocations_familiales_pat": 34_500,
    "taux_allocations_familiales_pat_haut": 52_500, "seuil_allocations_familiales_smic": 3_500_000, "taux_chomage_pat": 40_500,
    "taux_ags_pat": 2_500, "taux_apec_sal": 240, "taux_apec_pat": 360, "taux_fnal_moins_50": 1_000, "taux_fnal_50_et_plus": 5_000,
    "taux_csa": 3_000, "taux_formation_moins_11": 5_500, "taux_formation_11_et_plus": 10_000, "taux_dialogue_social": 160,
    "taux_cpf_cdd": 10_000, "seuil_effectif_11": 11, "seuil_effectif_50": 50, "apprenti_seuil_smic": 790_000,
    "stagiaire_taux_franchise": 150_000, "hs_reduction_sal_taux": 111_310, "hs_exoneration_ir_plafond": 750_000,
    "contingent_heures_sup": 22_000,
}
RC_SAL = {"t1": 31_500, "t2": 86_400, "ceg_t1": 8_600, "ceg_t2": 10_800, "cet": 1_400}
RC_PAT = {"t1": 47_200, "t2": 129_500, "ceg_t1": 12_900, "ceg_t2": 16_200, "cet": 2_100}
GRILLE = {0: 0, 1620: 5_000, 1683: 13_000, 1791: 21_000, 1911: 29_000, 2042: 35_000, 2151: 41_000, 2294: 53_000,
          2714: 75_000, 2912: 99_000, 3340: 119_000, 4500: 150_000}
ANC = {3: 10_000, 6: 20_000, 9: 30_000}
MINI = {"a1": 182_500, "b2": 210_000}
EMP = {"taux_at_mp": 11_000, "versement_mobilite_taux": 17_500, "prevoyance_taux_sal": {"cadre": 8_000, "non_cadre": 5_000},
       "prevoyance_taux_pat": {"cadre": 15_000, "non_cadre": 10_000}, "mutuelle_part_pat": 2_500, "mutuelle_montant_sal": 2_500}


def puissance(x, p_pm):
    """x : Fraction dans [0 ; 1] ; rend x^(p/1e6) en Decimal (60 chiffres)."""
    if x <= 0:
        return Decimal(0)
    xd = Decimal(x.numerator) / Decimal(x.denominator)
    return xd ** (Decimal(p_pm) / UN)


def calcul(s, effectif):
    N = NAT
    base, ch = s["base"], s["ch"]
    pop = s["pop"]
    stag, appr, cadre = pop == "stagiaire", pop == "apprenti", pop == "cadre"
    pss = N["plafond_ss_mensuel"]
    gains = [rnd(F(base) * s["presence"] / UN)]
    base_p = gains[0]
    h_abs = 0
    reste_retenue = base_p
    for nat in ("non_remuneree", "arret", "conge"):
        h = sum(a[1] for a in s["abs"] if a[0] == nat)
        if h:
            h_abs += h
            r = min(rnd(F(base) * h / ch), reste_retenue)
            reste_retenue -= r
            gains.append(-r)
    if s["maintien"]:
        gains.append(s["maintien"])
    if not stag:
        taux = 0
        for seuil in sorted(ANC):
            if seuil <= s["anc"]:
                taux = ANC[seuil]
        if taux:
            gains.append(pm(base_p, taux))
    non_soumis_primes = 0
    for code, montant, soumise in sorted(s["primes"]):
        if montant == 0:
            continue
        if soumise:
            gains.append(montant)
        else:
            non_soumis_primes += montant
    hs_tot = hmaj = 0
    for liste in (s["hs"], s["hc"]):
        for h, m in liste:
            if h == 0:
                continue
            amt = rnd(F(base) * h * (UN + m) / (ch * UN))
            gains.append(amt)
            hs_tot += amt
            hmaj += h
    if s["avantages"]:
        gains.append(s["avantages"])
    brut = sum(gains)
    h_pres = rnd(F(ch) * s["presence"] / UN)
    heures = max(0, h_pres - h_abs) + hmaj
    smic_m = rnd(F(N["smic_horaire"]) * heures / 100)
    plafond = pm(pss, s["plafond_prorata"])
    t2max = pm(plafond, N["pss_multiple_t2"] - UN)
    if stag:
        fr = pm(rnd(F(N["plafond_ss_horaire"]) * heures / 100), N["stagiaire_taux_franchise"])
        bs = bp = max(0, brut - fr)
    elif appr:
        bs, bp = max(0, brut - pm(smic_m, N["apprenti_seuil_smic"])), max(0, brut)
    else:
        bs = bp = max(0, brut)

    def tr(x):
        return min(x, plafond), min(max(x - plafond, 0), t2max)

    s1, s2 = tr(bs)
    p1, p2 = tr(bp)
    sal, pat = {}, {}

    def put(nom, base_s, base_p, ts=None, tp=None):
        a = pm(base_s, ts) if ts is not None else 0
        b = pm(base_p, tp) if tp is not None else 0
        if a or b:
            sal[nom], pat[nom] = a, b

    plaf_ch = pm(plafond, N["pss_multiple_chomage"])
    if bp > 0 or bs > 0:
        put("maladie", 0, bp, None, N["taux_maladie_pat_haut"])
        put("vp", s1, p1, N["taux_vieillesse_plafonnee_sal"], N["taux_vieillesse_plafonnee_pat"])
        put("vd", bs, bp, N["taux_vieillesse_deplafonnee_sal"], N["taux_vieillesse_deplafonnee_pat"])
        put("af", 0, bp, None, N["taux_allocations_familiales_pat_haut"])
        put("atmp", 0, bp, None, EMP["taux_at_mp"])
        if effectif < N["seuil_effectif_50"]:
            put("fnal", 0, p1, None, N["taux_fnal_moins_50"])
        else:
            put("fnal", 0, bp, None, N["taux_fnal_50_et_plus"])
        put("csa", 0, bp, None, N["taux_csa"])
        if effectif >= N["seuil_effectif_11"]:
            put("vm", 0, bp, None, EMP["versement_mobilite_taux"])
        if not stag:
            put("chomage", 0, min(bp, plaf_ch), None, N["taux_chomage_pat"])
            put("ags", 0, min(bp, plaf_ch), None, N["taux_ags_pat"])
            put("rc1", s1, p1, RC_SAL["t1"], RC_PAT["t1"])
            put("rc2", s2, p2, RC_SAL["t2"], RC_PAT["t2"])
            put("ceg1", s1, p1, RC_SAL["ceg_t1"], RC_PAT["ceg_t1"])
            put("ceg2", s2, p2, RC_SAL["ceg_t2"], RC_PAT["ceg_t2"])
            put("cet", (s1 + s2) if bs > plafond else 0, (p1 + p2) if bp > plafond else 0, RC_SAL["cet"], RC_PAT["cet"])
            if cadre:
                put("apec", min(bs, plaf_ch), min(bp, plaf_ch), N["taux_apec_sal"], N["taux_apec_pat"])
            if s["prev"]:
                k = "cadre" if cadre else "non_cadre"
                put("prev", s1, p1, EMP["prevoyance_taux_sal"][k], EMP["prevoyance_taux_pat"][k])
        if s["mutu"] and not stag:
            a, b = EMP["mutuelle_montant_sal"], EMP["mutuelle_part_pat"]
            sal["mutu"], pat["mutu"] = a, b
        put("formation", 0, bp, None, N["taux_formation_moins_11"] if effectif < N["seuil_effectif_11"] else N["taux_formation_11_et_plus"])
        put("dialogue", 0, bp, None, N["taux_dialogue_social"])
        if s["cdd"]:
            put("cpf", 0, bp, None, N["taux_cpf_cdd"])
    if hs_tot > 0 and not stag:
        cap = sum(sal.get(k, 0) for k in ("vp", "vd", "rc1", "rc2", "ceg1", "ceg2", "cet"))
        red = min(pm(hs_tot, N["hs_reduction_sal_taux"]), cap)
        if red:
            sal["red_hs"], pat["red_hs"] = -red, 0
    rem = max(0, bp)
    smic_r = rnd(F(N["rgdu_smic_horaire"]) * heures / 100)
    rgdu = 0
    if not stag and smic_r > 0 and 0 < rem < pm(smic_r, N["rgdu_seuil_smic"]):
        td = N["rgdu_tdelta_moins_50"] if effectif < N["seuil_effectif_50"] else N["rgdu_tdelta_50_et_plus"]
        ratio = F(N["rgdu_seuil_smic"]) * smic_r / rem
        x = min(max((ratio / UN - 1) / 2, F(0)), F(1))
        # coefficient exact (précision décimale de 60 chiffres) puis arrondi au dix-millième
        pw = puissance(x, N["rgdu_puissance"])
        exact = (Decimal(N["rgdu_tmin"]) + Decimal(td) * pw) / 100
        coef = int(exact.to_integral_value(rounding="ROUND_HALF_UP")) * 100
        cap = sum(pat.get(k, 0) for k in ("maladie", "vp", "vd", "af", "fnal", "csa", "chomage"))
        cap += min(sum(pat.get(k, 0) for k in ("rc1", "rc2", "ceg1", "ceg2")), pm(rem, N["rgdu_retraite_compl_max"]))
        cap += min(pat.get("atmp", 0), pm(rem, N["rgdu_at_mp_max"]))
        rgdu = min(pm(rem, coef), cap)
        if rgdu:
            sal["rgdu"], pat["rgdu"] = 0, -rgdu
    reint = pat.get("prev", 0) + pat.get("mutu", 0)
    pl_csg = pm(plafond, N["pss_multiple_csg"])
    ab = min(bs, pl_csg)
    ass = pm(ab, UN - N["abattement_csg_crds"]) + (bs - ab) + reint
    csgd, csgnd, crds = pm(ass, N["taux_csg_deductible"]), pm(ass, N["taux_csg_non_deductible"]), pm(ass, N["taux_crds"])
    t_sal = sum(sal.values()) + csgd + csgnd + crds
    t_pat = sum(pat.values())
    net_social = brut - t_sal
    exo = 0
    if hs_tot > 0 and not stag:
        net_hs = hs_tot - rnd(F(t_sal - csgnd - crds) * hs_tot / brut)
        exo = min(max(0, net_hs), max(0, N["hs_exoneration_ir_plafond"] - s["cumul_exo"]))
    net_imp = net_social + csgnd + crds + pat.get("mutu", 0) - exo
    if (appr or stag) and net_imp > 0:
        net_imp -= min(net_imp, N["exoneration_ir_apprenti_plafond"])
    non_soumis = non_soumis_primes + s["frais"]
    avant = net_social - s["avantages"] + non_soumis
    base_pas = max(0, net_imp)
    if s["pas"] is None:
        taux_pas = 0
        for seuil in sorted(GRILLE):
            if seuil <= base_pas // 100:
                taux_pas = GRILLE[seuil]
    else:
        taux_pas = s["pas"]
    pas = pm(base_pas, taux_pas)
    net = avant - pas - s["acomptes"] - s["saisies"]
    return dict(brut=brut, total_sal=t_sal, total_pat=t_pat, net_social=net_social, net_imposable=net_imp, pas=pas,
                net_a_payer=net, cout=brut + non_soumis + t_pat, rgdu=rgdu)


# ---------------------------------------------------------------- scénarios
def sc(**kw):
    d = dict(pop="non_cadre", cdd=False, base=182_304, ch=15167, presence=UN, plafond_prorata=UN, anc=0, classif=None, abs=[],
             hs=[], hc=[], primes=[], maintien=0, avantages=0, frais=0, acomptes=0, saisies=0, prev=False, mutu=False, pas=None,
             effectif=30, cumul_exo=0)
    d.update(kw)
    return d


CAS = []


def add(nom, **kw):
    CAS.append((nom, sc(**kw)))


for nom, b in [("smic", 182_304), ("1_2_smic", 218_765), ("1_5_smic", 273_456), ("2_smic", 364_608), ("2_5_smic", 455_760),
               ("2_6_smic", 474_000), ("3_smic", 546_912), ("3_5_smic", 638_064), ("4_smic", 729_216), ("6_smic", 1_093_824),
               ("20000", 2_000_000), ("35000", 3_500_000)]:
    add("non_cadre_" + nom, base=b)
for nom, b in [("smic", 182_304), ("2_smic", 364_608), ("3_5_smic", 638_064), ("6_smic", 1_093_824), ("20000", 2_000_000),
               ("45000", 4_500_000)]:
    add("cadre_" + nom, pop="cadre", base=b)
add("effectif_60_smic", base=182_304, effectif=60)
add("effectif_60_2_smic", base=364_608, effectif=60)
add("effectif_8_2_smic", base=364_608, effectif=8)
add("temps_partiel_80", base=145_843, ch=12134)
add("temps_partiel_50", base=91_152, ch=7584)
add("temps_partiel_cadre_60", pop="cadre", base=300_000, ch=9100)
add("entree_mi_mois", base=250_000, presence=480_000, plafond_prorata=480_000)
add("sortie_fin_de_mois", base=250_000, presence=700_000, plafond_prorata=700_000)
add("absence_non_remuneree", base=250_000, abs=[("non_remuneree", 3_500)])
add("absence_arret_conge", base=250_000, abs=[("arret", 2_000), ("conge", 1_517), ("non_remuneree", 700)])
add("absence_mois_complet", base=250_000, abs=[("arret", 15167)])
add("absence_et_maintien", base=250_000, abs=[("arret", 5_000)], maintien=50_000)
add("anciennete_4_ans", base=250_000, anc=4)
add("anciennete_12_ans", base=250_000, anc=12)
add("prime_soumise", base=250_000, primes=[("prime_rentree", 30_000, True)])
add("prime_non_soumise", base=250_000, primes=[("prime_panier", 12_000, False)])
add("primes_mixtes", base=250_000, primes=[("prime_a", 20_000, True), ("prime_b", 5_000, False), ("prime_c", 0, True)])
add("heures_sup_25", base=250_000, hs=[(800, 250_000)])
add("heures_sup_25_50", base=250_000, hs=[(800, 250_000), (400, 500_000)])
add("heures_sup_au_dela_plafond_ir", base=250_000, hs=[(4_000, 250_000)], cumul_exo=700_000)
add("heures_compl_10", base=145_843, ch=12134, hc=[(600, 100_000)])
add("heures_sup_et_compl", base=250_000, hs=[(500, 250_000)], hc=[(300, 250_000)])
add("avantage_nature", base=250_000, avantages=9_000)
add("frais_non_soumis", base=250_000, frais=14_000)
add("acompte_saisie", base=250_000, acomptes=50_000, saisies=20_000)
add("saisie_superieure_net", base=182_304, saisies=150_000)
add("prevoyance_non_cadre", base=250_000, prev=True)
add("prevoyance_cadre", pop="cadre", base=500_000, prev=True)
add("mutuelle", base=250_000, mutu=True)
add("prevoyance_mutuelle_cadre", pop="cadre", base=600_000, prev=True, mutu=True)
add("cdd", base=210_000, cdd=True)
add("cdd_temps_partiel", base=100_000, cdd=True, ch=8000)
add("pas_taux_recu_8", base=300_000, pas=80_000)
add("pas_taux_zero", base=300_000, pas=0)
add("pas_grille_haute", base=900_000)
add("pas_grille_basse", base=182_304)
add("apprenti_50_smic", pop="apprenti", base=110_000)
add("apprenti_90_smic", pop="apprenti", base=165_000)
add("apprenti_120_smic", pop="apprenti", base=220_000)
add("stagiaire_sous_franchise", pop="stagiaire", base=55_000)
add("stagiaire_juste_au_dessus_franchise", pop="stagiaire", base=60_000)
add("stagiaire_au_dessus_franchise", pop="stagiaire", base=120_000)
add("stagiaire_temps_partiel", pop="stagiaire", base=70_000, ch=7_000)
add("non_cadre_complet", base=290_000, anc=7, prev=True, mutu=True, primes=[("prime_a", 15_000, True)], hs=[(600, 250_000)],
    avantages=5_000, frais=8_000, acomptes=20_000, pas=45_000)
add("cadre_complet", pop="cadre", base=720_000, anc=10, prev=True, mutu=True, primes=[("prime_b", 40_000, True)], frais=12_000,
    pas=110_000)
add("absence_et_prime_et_hs", base=260_000, abs=[("arret", 2_400)], hs=[(300, 250_000)], primes=[("prime_p", 10_000, True)])
add("absence_au_dela_horaire", base=250_000, abs=[("arret", 16_100)])
add("centime_arrondi_1", base=199_999)
add("centime_arrondi_2", base=200_001)
add("centime_arrondi_3", base=123_457, abs=[("non_remuneree", 333)])
add("sans_aucun_salaire", base=0)
add("gros_salaire_hs", pop="cadre", base=1_200_000, hs=[(1_000, 250_000)])

assert len(CAS) >= 60, len(CAS)


def rs(v):
    return "None" if v is None else f"Some({v})"


def emet():
    out = []
    out.append("// GÉNÉRÉ par `tests/reference/generer.py` (seconde implémentation indépendante) : ne pas modifier à la main.")
    out.append("// Valeurs d'ESSAI du référentiel (jamais celles de la production) ; règles [NV] à valider par l'expert paie (K-RH10).")
    out.append("")
    out.append("pub fn referentiel(effectif: i64) -> Referentiel {")
    out.append("    let mut r = Referentiel::new();")
    n = 0

    def ins(code, cle, val):
        nonlocal n
        n += 1
        out.append(f'    r.inserer("{code}", "{cle}", {val}, "v-{n:03}");')

    for k, v in NAT.items():
        ins(k, "", v)
    for k, v in RC_SAL.items():
        ins("taux_retraite_compl_sal", k, v)
    for k, v in RC_PAT.items():
        ins("taux_retraite_compl_pat", k, v)
    for k, v in GRILLE.items():
        ins("grille_neutre_pas", str(k), v)
    for k, v in ANC.items():
        ins("ccn_prime_anciennete", str(k), v)
    for k, v in MINI.items():
        ins("ccn_minimum_hierarchique", k, v)
    ins("taux_at_mp", "", EMP["taux_at_mp"])
    ins("versement_mobilite_taux", "", EMP["versement_mobilite_taux"])
    ins("mutuelle_part_pat", "", EMP["mutuelle_part_pat"])
    ins("mutuelle_montant_sal", "", EMP["mutuelle_montant_sal"])
    for k, v in EMP["prevoyance_taux_sal"].items():
        ins("prevoyance_taux_sal", k, v)
    for k, v in EMP["prevoyance_taux_pat"].items():
        ins("prevoyance_taux_pat", k, v)
    out.append('    r.inserer("effectif_moyen", "", effectif, "v-eff");')
    out.append("    r")
    out.append("}")
    out.append("")
    out.append("pub struct Cas {")
    out.append("    pub nom: &'static str,")
    out.append("    pub effectif: i64,")
    out.append("    pub entrees: Entrees,")
    out.append("    pub cumul_exo_hs: i64,")
    out.append("    pub attendu: [i64; 9], // brut, total_sal, total_pat, net_social, net_imposable, pas, net_a_payer, cout, rgdu")
    out.append("}")
    out.append("")
    out.append("pub fn cas() -> Vec<Cas> {")
    out.append("    vec![")
    popmap = {"non_cadre": "NonCadre", "cadre": "Cadre", "apprenti": "Apprenti", "stagiaire": "StagiaireGratifie"}
    natmap = {"non_remuneree": "NonRemuneree", "arret": "Arret", "conge": "Conge"}
    for nom, s in CAS:
        r = calcul(s, s["effectif"])
        att = [r["brut"], r["total_sal"], r["total_pat"], r["net_social"], r["net_imposable"], r["pas"], r["net_a_payer"], r["cout"], r["rgdu"]]
        out.append("        Cas {")
        out.append(f'            nom: "{nom}",')
        out.append(f"            effectif: {s['effectif']},")
        out.append("            entrees: Entrees {")
        out.append('                salarie: "s-essai".to_string(),')
        out.append("                periode: Periode { annee: 2026, mois: 3 },")
        out.append(f"                population: Population::{popmap[s['pop']]},")
        out.append(f"                cdd: {str(s['cdd']).lower()},")
        out.append(f"                contrat_heures_centiemes: {s['ch']},")
        out.append(f"                salaire_base_centimes: {s['base']},")
        out.append(f"                prorata_presence_pm: {s['presence']},")
        out.append(f"                prorata_plafond_pm: {s['plafond_prorata']},")
        out.append(f"                anciennete_annees: {s['anc']},")
        out.append("                classification: None,")
        out.append("                absences: vec![" + ", ".join(f"Absence {{ nature: NatureAbsence::{natmap[a]}, heures_centiemes: {h} }}" for a, h in s["abs"]) + "],")
        out.append("                heures_supplementaires: vec![" + ", ".join(f"HeuresMajorees {{ heures_centiemes: {h}, majoration_pm: {m} }}" for h, m in s["hs"]) + "],")
        out.append("                heures_complementaires: vec![" + ", ".join(f"HeuresMajorees {{ heures_centiemes: {h}, majoration_pm: {m} }}" for h, m in s["hc"]) + "],")
        out.append("                primes: vec![" + ", ".join(f'Prime {{ code: "{c}".to_string(), montant_centimes: {m}, soumise: {str(so).lower()} }}' for c, m, so in s["primes"]) + "],")
        out.append(f"                maintien_centimes: {s['maintien']},")
        out.append(f"                avantages_nature_centimes: {s['avantages']},")
        out.append(f"                indemnites_non_soumises_centimes: {s['frais']},")
        out.append(f"                acomptes_centimes: {s['acomptes']},")
        out.append(f"                saisies_centimes: {s['saisies']},")
        out.append(f"                couvert_prevoyance: {str(s['prev']).lower()},")
        out.append(f"                couvert_mutuelle: {str(s['mutu']).lower()},")
        out.append(f"                taux_pas_pm: {rs(s['pas'])},")
        out.append("                apprentissage_avant_mars_2025: false,")
        out.append("            },")
        out.append(f"            cumul_exo_hs: {s['cumul_exo']},")
        out.append("            attendu: [" + ", ".join(str(x) for x in att) + "],")
        out.append("        },")
    out.append("    ]")
    out.append("}")
    return "\n".join(out) + "\n"


if __name__ == "__main__":
    sys.stdout.write(emet())
