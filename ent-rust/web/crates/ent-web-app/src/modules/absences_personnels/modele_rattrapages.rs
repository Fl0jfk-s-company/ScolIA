//! Logique d'écran des rattrapages dus (socle 15, A8) et des absences collectives (A9, grève) : **pure**, sans
//! Leptos ni réseau, testée en natif.
//!
//! Le serveur reste l'autorité : droits, chevauchement avec un cours, plafonds, « personne ne décide de son propre
//! rattrapage ». Ici on présente, on contrôle la forme de la saisie et on ne propose pas ce qui serait refusé à coup
//! sûr (rattrapage clos, grève à venir). Aucune nature d'absence n'est jamais affichée : les DTO n'en portent pas ;
//! la liste des grévistes (opinion, art. 9) n'est montrée qu'à qui le serveur l'a donnée.

use chrono::{Datelike, Duration, NaiveDate, NaiveTime};
use ent_types::absences_personnels::{
    AnnulationGreveDto, CocheGrevistesDto, CreneauRattrapageDto, CriseCreneauDto,
    PlageRattrapageBody, RattrapageDto,
};
use ent_web_ui::TonEtat;
use uuid::Uuid;

use crate::noyau::temps::paris_vers_utc;

/// Un créneau dure de 1 minute à 12 heures, 10 créneaux par envoi (comme le serveur).
pub const CRENEAU_MAX_MINUTES: i64 = 12 * 60;
pub const PROPOSITIONS_MAX: usize = 10;

/// Motifs codés d'une prolongation, d'une requalification ou d'un abandon (liste fermée du serveur).
pub const MOTIFS_RATTRAPAGE: &[(&str, &str)] = &[
    ("accord_agent", "Accord de l'agent"),
    ("absence_prolongee", "Absence prolongée"),
    ("calendrier", "Contraintes du calendrier"),
    ("impossible", "Rattrapage impossible"),
    ("decision_direction", "Décision de la direction"),
    ("autre", "Autre motif"),
];

// ───────────────────────────── Libellés ─────────────────────────────

pub fn libelle_etat_rattrapage(etat: &str) -> &'static str {
    match etat {
        "du" => "À planifier",
        "planifie" => "Planifié",
        "solde" => "Soldé",
        "prolonge" => "Échéance prolongée",
        "retenue" => "Requalifié en retenue",
        "abandonne" => "Abandonné",
        _ => "État inconnu",
    }
}

pub fn ton_etat_rattrapage(etat: &str, en_retard: bool) -> TonEtat {
    if en_retard {
        return TonEtat::Mal;
    }
    match etat {
        "solde" => TonEtat::Ok,
        "du" | "prolonge" => TonEtat::Avertissement,
        "planifie" => TonEtat::Info,
        _ => TonEtat::Neutre,
    }
}

pub fn libelle_forme(forme: &str) -> &'static str {
    match forme {
        "cours" => "Cours rendus aux mêmes élèves",
        "service" => "Heures de service",
        _ => "Forme inconnue",
    }
}

pub fn libelle_etat_creneau(etat: &str) -> &'static str {
    match etat {
        "propose" => "Proposé, à confirmer",
        "confirme" => "Confirmé",
        "assure" => "Assuré",
        "refuse" => "Refusé",
        "annule" => "Annulé",
        _ => "État inconnu",
    }
}

pub fn ton_etat_creneau(etat: &str) -> TonEtat {
    match etat {
        "assure" => TonEtat::Ok,
        "propose" => TonEtat::Avertissement,
        "confirme" => TonEtat::Info,
        "refuse" => TonEtat::Mal,
        _ => TonEtat::Neutre,
    }
}

pub fn libelle_preuve(preuve: &str) -> &'static str {
    match preuve {
        "appel" => "appel fait",
        "attestation" => "attesté",
        _ => "preuve inconnue",
    }
}

/// « 1,5 h », « 2 h », « 0 h » : le dixième d'heure, virgule française.
pub fn heures_texte(h: f64) -> String {
    let dixiemes = (h * 10.0).round() as i64;
    if dixiemes % 10 == 0 {
        format!("{} h", dixiemes / 10)
    } else {
        format!("{},{} h", dixiemes / 10, dixiemes % 10)
    }
}

/// « 1,5 h assurées sur 3 h (1,5 h restantes) ».
pub fn progression(r: &RattrapageDto) -> String {
    format!(
        "{} assurées sur {} ({} restantes)",
        heures_texte(r.heures_assurees),
        heures_texte(r.heures_dues),
        heures_texte(r.heures_restantes)
    )
}

pub fn motif_libelle(code: &str) -> &'static str {
    MOTIFS_RATTRAPAGE
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| *l)
        .unwrap_or("Motif inconnu")
}

// ───────────────────────────── États et actions ─────────────────────────────

/// Un rattrapage clos ne se modifie plus (le serveur répond 409).
pub fn est_clos(etat: &str) -> bool {
    matches!(etat, "solde" | "retenue" | "abandonne")
}

/// L'agent peut proposer des créneaux tant que le rattrapage est ouvert et qu'il reste des heures.
pub fn peut_proposer(r: &RattrapageDto) -> bool {
    !est_clos(&r.etat) && r.heures_restantes > 0.0
}

/// Créneaux que la direction doit confirmer.
pub fn creneaux_a_confirmer(r: &RattrapageDto) -> Vec<&CreneauRattrapageDto> {
    r.creneaux.iter().filter(|c| c.etat == "propose").collect()
}

/// Créneaux confirmés dont l'exécution reste à attester (sans appel qui le prouve).
pub fn creneaux_a_attester(r: &RattrapageDto) -> Vec<&CreneauRattrapageDto> {
    r.creneaux.iter().filter(|c| c.etat == "confirme").collect()
}

/// Les créneaux encore vivants (ni refusés ni annulés) passent avant ceux qui sont clos.
pub fn creneaux_tries(r: &RattrapageDto) -> Vec<&CreneauRattrapageDto> {
    let mut v: Vec<&CreneauRattrapageDto> = r.creneaux.iter().collect();
    v.sort_by_key(|c| (matches!(c.etat.as_str(), "refuse" | "annule"), c.debut));
    v
}

/// En retard d'abord, puis les ouverts par échéance, puis les clos.
pub fn trier(mut v: Vec<RattrapageDto>) -> Vec<RattrapageDto> {
    v.sort_by_key(|r| (!r.en_retard, est_clos(&r.etat), r.echeance, r.id));
    v
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Compte {
    pub ouverts: usize,
    pub en_retard: usize,
    pub a_confirmer: usize,
}

pub fn compter(v: &[RattrapageDto]) -> Compte {
    Compte {
        ouverts: v.iter().filter(|r| !est_clos(&r.etat)).count(),
        en_retard: v.iter().filter(|r| r.en_retard).count(),
        a_confirmer: v.iter().map(|r| creneaux_a_confirmer(r).len()).sum(),
    }
}

/// Phrase de synthèse lue par le lecteur d'écran.
pub fn synthese(c: Compte) -> String {
    if c.ouverts == 0 {
        return "Aucun rattrapage en cours.".to_string();
    }
    let mut s = format!(
        "{} rattrapage{} en cours",
        c.ouverts,
        if c.ouverts > 1 { "s" } else { "" }
    );
    if c.en_retard > 0 {
        s.push_str(&format!(", dont {} en retard", c.en_retard));
    }
    if c.a_confirmer > 0 {
        s.push_str(&format!(
            ", {} créneau{} à confirmer",
            c.a_confirmer,
            if c.a_confirmer > 1 { "x" } else { "" }
        ));
    }
    s.push('.');
    s
}

/// Prolonger : la nouvelle échéance doit être postérieure à l'actuelle (le serveur refuse sinon, 409).
pub fn controle_prolongation(
    saisie: &str,
    echeance_actuelle: NaiveDate,
    motif: &str,
) -> Result<(NaiveDate, String), String> {
    let Ok(d) = NaiveDate::parse_from_str(saisie.trim(), "%Y-%m-%d") else {
        return Err("Indiquez la nouvelle échéance.".into());
    };
    if d <= echeance_actuelle {
        return Err("La nouvelle échéance doit être postérieure à l'échéance actuelle.".into());
    }
    if !MOTIFS_RATTRAPAGE.iter().any(|(c, _)| *c == motif) {
        return Err("Choisissez le motif de la prolongation.".into());
    }
    Ok((d, motif.to_string()))
}

/// Abandonner : motif codé obligatoire ; requalifier en retenue : motif facultatif.
pub fn controle_abandon(motif: &str) -> Result<String, String> {
    if MOTIFS_RATTRAPAGE.iter().any(|(c, _)| *c == motif) {
        Ok(motif.to_string())
    } else {
        Err("Indiquez le motif de l'abandon.".into())
    }
}

pub fn motif_facultatif(motif: &str) -> Option<String> {
    MOTIFS_RATTRAPAGE
        .iter()
        .any(|(c, _)| *c == motif)
        .then(|| motif.to_string())
}

// ───────────────────────────── Saisie d'un créneau ─────────────────────────────

/// Une ligne de saisie : jour, heure de début, heure de fin (heure de Paris, champs natifs).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaisiePlage {
    pub jour: String,
    pub debut: String,
    pub fin: String,
}

impl SaisiePlage {
    pub fn vide(&self) -> bool {
        self.jour.trim().is_empty() && self.debut.trim().is_empty() && self.fin.trim().is_empty()
    }
}

/// Contrôle de forme d'une plage (le serveur contrôle le reste : chevauchement avec un cours, passé).
pub fn plage_depuis_saisie(s: &SaisiePlage) -> Result<PlageRattrapageBody, String> {
    let Ok(jour) = NaiveDate::parse_from_str(s.jour.trim(), "%Y-%m-%d") else {
        return Err("Indiquez le jour du créneau.".into());
    };
    let (Ok(d), Ok(f)) = (
        NaiveTime::parse_from_str(s.debut.trim(), "%H:%M"),
        NaiveTime::parse_from_str(s.fin.trim(), "%H:%M"),
    ) else {
        return Err("Indiquez l'heure de début et l'heure de fin.".into());
    };
    if f <= d {
        return Err("La fin doit être après le début.".into());
    }
    if (f - d) > Duration::minutes(CRENEAU_MAX_MINUTES) {
        return Err("Un créneau dure 12 heures au plus.".into());
    }
    Ok(PlageRattrapageBody {
        debut: paris_vers_utc(jour.and_time(d)),
        fin: paris_vers_utc(jour.and_time(f)),
    })
}

/// Toutes les lignes non vides, ou la première erreur avec son rang (« Créneau 2 : … »).
pub fn plages_depuis_saisies(saisies: &[SaisiePlage]) -> Result<Vec<PlageRattrapageBody>, String> {
    let mut v = Vec::new();
    for (i, s) in saisies.iter().enumerate().filter(|(_, s)| !s.vide()) {
        v.push(plage_depuis_saisie(s).map_err(|m| format!("Créneau {} : {m}", i + 1))?);
    }
    if v.is_empty() {
        return Err("Proposez au moins un créneau.".into());
    }
    if v.len() > PROPOSITIONS_MAX {
        return Err(format!(
            "Proposez {PROPOSITIONS_MAX} créneaux au plus à la fois."
        ));
    }
    Ok(v)
}

// ───────────────────────────── Grève et tableau de crise (A9) ─────────────────────────────

/// Heures d'une demi-journée de grève : « journée » (sans heures) ou une plage donnée par les deux heures.
pub fn heures_greve(
    plage: bool,
    debut: &str,
    fin: &str,
) -> Result<(Option<NaiveTime>, Option<NaiveTime>), String> {
    if !plage {
        return Ok((None, None));
    }
    let (Ok(d), Ok(f)) = (
        NaiveTime::parse_from_str(debut.trim(), "%H:%M"),
        NaiveTime::parse_from_str(fin.trim(), "%H:%M"),
    ) else {
        return Err("Donnez les deux heures (début et fin).".into());
    };
    if f <= d {
        return Err("La fin doit être après le début.".into());
    }
    Ok((Some(d), Some(f)))
}

/// Jamais une pré-déclaration (R-11) : le jour est celui de l'établissement ou antérieur.
pub fn jour_de_greve(saisie: &str, aujourdhui: NaiveDate) -> Result<NaiveDate, String> {
    let Ok(d) = NaiveDate::parse_from_str(saisie.trim(), "%Y-%m-%d") else {
        return Err("Indiquez le jour.".into());
    };
    if d > aujourdhui {
        return Err(
            "Une grève ne se déclare pas d'avance : choisissez aujourd'hui ou un jour passé."
                .into(),
        );
    }
    Ok(d)
}

/// Un jour lisible sans contrainte (liste, tableau de crise).
pub fn jour_lu(saisie: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(saisie.trim(), "%Y-%m-%d")
        .map_err(|_| "Indiquez le jour.".to_string())
}

/// Premier jour du mois d'un jour (l'export des retenues travaille par mois).
pub fn debut_de_mois(d: NaiveDate) -> NaiveDate {
    d.with_day(1).unwrap_or(d)
}

/// Mois saisi par un champ `month` (« 2026-11 ») → premier jour du mois.
pub fn mois_saisi(saisie: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(&format!("{}-01", saisie.trim()), "%Y-%m-%d")
        .map_err(|_| "Indiquez le mois.".to_string())
}

/// Résultat d'une coche : ce qui a été signalé, ce qui existait déjà, ce qui n'a pas pu l'être.
pub fn resume_coche(d: &CocheGrevistesDto) -> String {
    let n = d.grevistes.len();
    let mut s = format!("{n} absence{} signalée{}", pluriel(n), pluriel(n));
    if !d.deja_absents.is_empty() {
        s.push_str(&format!(
            ", {} agent{} déjà absent{} sur la plage (rien n'est doublé)",
            d.deja_absents.len(),
            pluriel(d.deja_absents.len()),
            pluriel(d.deja_absents.len())
        ));
    }
    if !d.refuses.is_empty() {
        s.push_str(&format!(
            ", {} agent{} non retenu{} (inconnu{} de l'établissement ou absence non créée)",
            d.refuses.len(),
            pluriel(d.refuses.len()),
            pluriel(d.refuses.len()),
            pluriel(d.refuses.len())
        ));
    }
    s.push('.');
    s
}

pub fn resume_annulation(d: &AnnulationGreveDto) -> String {
    let mut s = format!(
        "{} séance{} annulée{} ; {} absence{} confirmée{}, {} validée{}.",
        d.seances_annulees,
        pluriel(d.seances_annulees as usize),
        pluriel(d.seances_annulees as usize),
        d.absences_confirmees,
        pluriel(d.absences_confirmees as usize),
        pluriel(d.absences_confirmees as usize),
        d.absences_validees,
        pluriel(d.absences_validees as usize)
    );
    if d.a_revoir > 0 {
        s.push_str(&format!(
            " {} élément{} à reprendre à la main.",
            d.a_revoir,
            pluriel(d.a_revoir as usize)
        ));
    }
    s
}

fn pluriel(n: usize) -> &'static str {
    if n > 1 {
        "s"
    } else {
        ""
    }
}

pub fn libelle_etat_greviste(etat: &str) -> &'static str {
    match etat {
        "signalee" => "Cochée, à confirmer par l'agent",
        "declaree" => "Déclarée",
        "en_instruction" => "En instruction",
        "validee" => "Validée",
        "traitee" => "Traitée",
        "refusee" => "Refusée",
        _ => "En cours",
    }
}

pub fn libelle_demi_journee(d: &str) -> &'static str {
    match d {
        "matin" => "Matin",
        "apres_midi" => "Après-midi",
        "journee" => "Journée",
        _ => "Demi-journée inconnue",
    }
}

/// Tableau de crise : plus de la moitié des séances touchées = rouge, un quart = vigilance.
pub fn ton_taux_impact(taux_pct: u32) -> TonEtat {
    match taux_pct {
        50.. => TonEtat::Mal,
        25..=49 => TonEtat::Avertissement,
        1..=24 => TonEtat::Info,
        0 => TonEtat::Ok,
    }
}

/// Phrase d'une heure du tableau : lue d'une traite (« 08:00 à 09:00 : 12 séances, 5 touchées… »).
pub fn phrase_creneau(c: &CriseCreneauDto) -> String {
    format!(
        "{} à {} : {} séance{}, {} touchée{} ({} %), {} remplacée{}, {} non assurée{}, {} en attente",
        c.heure_debut.format("%H:%M"),
        c.heure_fin.format("%H:%M"),
        c.seances,
        pluriel(c.seances as usize),
        c.touchees,
        pluriel(c.touchees as usize),
        c.taux_impact_pct,
        c.remplacees,
        pluriel(c.remplacees as usize),
        c.non_assurees,
        pluriel(c.non_assurees as usize),
        c.en_attente
    )
}

/// Agents cochés, dans l'ordre de l'annuaire, sans doublon ni identifiant inconnu.
pub fn agents_coches(ordre: &[Uuid], coches: &std::collections::HashSet<Uuid>) -> Vec<Uuid> {
    ordre
        .iter()
        .copied()
        .filter(|a| coches.contains(a))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{DateTime, Utc};

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    fn creneau(n: u128, etat: &str) -> CreneauRattrapageDto {
        CreneauRattrapageDto {
            id: id(n),
            debut: DateTime::<Utc>::UNIX_EPOCH + Duration::hours(n as i64),
            fin: DateTime::<Utc>::UNIX_EPOCH + Duration::hours(n as i64 + 1),
            minutes: 60,
            etat: etat.into(),
            seance_id: None,
            preuve: None,
        }
    }

    fn rattrapage(n: u128, etat: &str, echeance: NaiveDate, retard: bool) -> RattrapageDto {
        RattrapageDto {
            id: id(n),
            absence_id: id(900 + n),
            agent_id: id(800 + n),
            heures_dues: 3.0,
            heures_assurees: 1.5,
            heures_restantes: 1.5,
            echeance,
            etat: etat.into(),
            forme: "cours".into(),
            en_retard: retard,
            motif_code: None,
            creneaux: vec![],
        }
    }

    #[test]
    fn les_heures_se_disent_au_dixieme_avec_la_virgule() {
        assert_eq!(heures_texte(1.5), "1,5 h");
        assert_eq!(heures_texte(2.0), "2 h");
        assert_eq!(heures_texte(0.0), "0 h");
        assert_eq!(heures_texte(0.1 + 0.2), "0,3 h");
    }

    #[test]
    fn la_progression_est_une_phrase() {
        let r = rattrapage(1, "planifie", d(2026, 12, 20), false);
        assert_eq!(progression(&r), "1,5 h assurées sur 3 h (1,5 h restantes)");
    }

    #[test]
    fn un_rattrapage_clos_ne_propose_plus_de_creneau() {
        for etat in ["solde", "retenue", "abandonne"] {
            assert!(est_clos(etat));
            assert!(!peut_proposer(&rattrapage(1, etat, d(2026, 12, 20), false)));
        }
        assert!(peut_proposer(&rattrapage(1, "du", d(2026, 12, 20), false)));
        let mut r = rattrapage(1, "planifie", d(2026, 12, 20), false);
        r.heures_restantes = 0.0;
        assert!(!peut_proposer(&r), "plus rien à rattraper");
    }

    #[test]
    fn le_tri_met_les_retards_puis_les_echeances_puis_les_clos() {
        let v = trier(vec![
            rattrapage(1, "solde", d(2026, 11, 1), false),
            rattrapage(2, "du", d(2026, 12, 30), false),
            rattrapage(3, "du", d(2026, 12, 10), false),
            rattrapage(4, "du", d(2026, 12, 15), true),
        ]);
        let ordre: Vec<u128> = v.iter().map(|r| r.id.as_u128()).collect();
        assert_eq!(ordre, vec![4, 3, 2, 1]);
    }

    #[test]
    fn les_creneaux_se_repartissent_par_etat() {
        let mut r = rattrapage(1, "planifie", d(2026, 12, 20), false);
        r.creneaux = vec![
            creneau(1, "refuse"),
            creneau(2, "propose"),
            creneau(3, "confirme"),
            creneau(4, "assure"),
        ];
        assert_eq!(creneaux_a_confirmer(&r).len(), 1);
        assert_eq!(creneaux_a_attester(&r).len(), 1);
        let tries: Vec<u128> = creneaux_tries(&r).iter().map(|c| c.id.as_u128()).collect();
        assert_eq!(tries.last(), Some(&1), "un créneau refusé passe en dernier");
    }

    #[test]
    fn la_synthese_dit_les_retards_et_les_creneaux_a_confirmer() {
        let mut a = rattrapage(1, "du", d(2026, 12, 20), true);
        a.creneaux = vec![creneau(1, "propose"), creneau(2, "propose")];
        let b = rattrapage(2, "solde", d(2026, 11, 20), false);
        let c = compter(&[a, b]);
        assert_eq!(
            c,
            Compte {
                ouverts: 1,
                en_retard: 1,
                a_confirmer: 2
            }
        );
        assert_eq!(
            synthese(c),
            "1 rattrapage en cours, dont 1 en retard, 2 créneaux à confirmer."
        );
        assert_eq!(synthese(compter(&[])), "Aucun rattrapage en cours.");
    }

    #[test]
    fn la_prolongation_doit_etre_posterieure_et_motivee() {
        let e = d(2026, 12, 20);
        assert!(controle_prolongation("", e, "calendrier").is_err());
        assert!(controle_prolongation("2026-12-20", e, "calendrier").is_err());
        assert!(controle_prolongation("2026-12-19", e, "calendrier").is_err());
        assert!(controle_prolongation("2027-01-10", e, "").is_err());
        assert!(controle_prolongation("2027-01-10", e, "inventé").is_err());
        assert_eq!(
            controle_prolongation("2027-01-10", e, "calendrier"),
            Ok((d(2027, 1, 10), "calendrier".to_string()))
        );
    }

    #[test]
    fn l_abandon_exige_un_motif_la_retenue_non() {
        assert!(controle_abandon("").is_err());
        assert!(controle_abandon("inventé").is_err());
        assert_eq!(controle_abandon("impossible"), Ok("impossible".to_string()));
        assert_eq!(motif_facultatif(""), None);
        assert_eq!(motif_facultatif("autre"), Some("autre".to_string()));
    }

    #[test]
    fn un_creneau_est_controle_dans_sa_forme() {
        let ok = SaisiePlage {
            jour: "2026-12-10".into(),
            debut: "17:00".into(),
            fin: "18:30".into(),
        };
        let p = plage_depuis_saisie(&ok).unwrap();
        assert_eq!((p.fin - p.debut).num_minutes(), 90);
        // Décembre : heure d'hiver, 17 h à Paris = 16 h UTC.
        assert_eq!(p.debut.format("%H:%M").to_string(), "16:00");
        let sans_jour = SaisiePlage {
            jour: String::new(),
            ..ok.clone()
        };
        assert!(plage_depuis_saisie(&sans_jour).is_err());
        let inverse = SaisiePlage {
            debut: "18:00".into(),
            fin: "17:00".into(),
            ..ok.clone()
        };
        assert!(plage_depuis_saisie(&inverse).is_err());
        let egal = SaisiePlage {
            debut: "17:00".into(),
            fin: "17:00".into(),
            ..ok.clone()
        };
        assert!(plage_depuis_saisie(&egal).is_err());
        let trop_long = SaisiePlage {
            debut: "06:00".into(),
            fin: "18:01".into(),
            ..ok.clone()
        };
        assert!(plage_depuis_saisie(&trop_long).is_err());
        let douze = SaisiePlage {
            debut: "06:00".into(),
            fin: "18:00".into(),
            ..ok
        };
        assert!(
            plage_depuis_saisie(&douze).is_ok(),
            "12 heures pile sont permises"
        );
    }

    #[test]
    fn les_lignes_vides_sont_ignorees_et_l_erreur_porte_son_rang() {
        let bonne = SaisiePlage {
            jour: "2026-12-10".into(),
            debut: "17:00".into(),
            fin: "18:00".into(),
        };
        let mauvaise = SaisiePlage {
            jour: "2026-12-11".into(),
            debut: "17:00".into(),
            fin: String::new(),
        };
        assert_eq!(
            plages_depuis_saisies(&[bonne.clone(), SaisiePlage::default()])
                .unwrap()
                .len(),
            1
        );
        let e = plages_depuis_saisies(&[bonne.clone(), mauvaise]).unwrap_err();
        assert!(e.starts_with("Créneau 2 :"), "{e}");
        assert!(plages_depuis_saisies(&[SaisiePlage::default()]).is_err());
        let onze = vec![bonne; PROPOSITIONS_MAX + 1];
        assert!(plages_depuis_saisies(&onze).is_err());
    }

    #[test]
    fn une_greve_ne_se_declare_jamais_d_avance() {
        let auj = d(2026, 12, 7);
        assert!(jour_de_greve("2026-12-08", auj).is_err());
        assert_eq!(jour_de_greve("2026-12-07", auj), Ok(auj));
        assert_eq!(jour_de_greve("2026-12-01", auj), Ok(d(2026, 12, 1)));
        assert!(jour_de_greve("", auj).is_err());
    }

    #[test]
    fn les_heures_de_greve_vont_ensemble() {
        assert_eq!(heures_greve(false, "", ""), Ok((None, None)));
        assert!(heures_greve(true, "08:00", "").is_err());
        assert!(heures_greve(true, "12:00", "08:00").is_err());
        assert_eq!(
            heures_greve(true, "08:00", "12:00"),
            Ok((
                NaiveTime::from_hms_opt(8, 0, 0),
                NaiveTime::from_hms_opt(12, 0, 0)
            ))
        );
    }

    #[test]
    fn le_mois_saisi_devient_le_premier_jour() {
        assert_eq!(mois_saisi("2026-11"), Ok(d(2026, 11, 1)));
        assert!(mois_saisi("").is_err());
        assert_eq!(debut_de_mois(d(2026, 11, 18)), d(2026, 11, 1));
    }

    #[test]
    fn le_resume_de_la_coche_dit_ce_qui_n_a_pas_ete_fait() {
        let d1 = CocheGrevistesDto {
            jour: d(2026, 12, 7),
            grevistes: vec![],
            deja_absents: vec![],
            refuses: vec![],
        };
        assert_eq!(resume_coche(&d1), "0 absence signalée.");
        let mut d2 = d1.clone();
        d2.deja_absents = vec![id(1), id(2)];
        d2.refuses = vec![id(3)];
        let s = resume_coche(&d2);
        assert!(s.contains("2 agents déjà absents"), "{s}");
        assert!(s.contains("1 agent non retenu"), "{s}");
    }

    #[test]
    fn le_bilan_d_annulation_signale_ce_qui_reste_a_la_main() {
        let b = AnnulationGreveDto {
            absences_confirmees: 1,
            absences_validees: 2,
            seances_annulees: 7,
            a_revoir: 3,
        };
        let s = resume_annulation(&b);
        assert!(
            s.starts_with("7 séances annulées ; 1 absence confirmée, 2 validées."),
            "{s}"
        );
        assert!(s.contains("3 éléments à reprendre à la main"), "{s}");
        assert!(!resume_annulation(&AnnulationGreveDto::default()).contains("reprendre"));
    }

    #[test]
    fn le_ton_du_tableau_de_crise_suit_le_taux() {
        assert_eq!(ton_taux_impact(0), TonEtat::Ok);
        assert_eq!(ton_taux_impact(10), TonEtat::Info);
        assert_eq!(ton_taux_impact(25), TonEtat::Avertissement);
        assert_eq!(ton_taux_impact(50), TonEtat::Mal);
        assert_eq!(ton_taux_impact(100), TonEtat::Mal);
    }

    #[test]
    fn une_heure_de_crise_se_lit_d_une_traite() {
        let c = CriseCreneauDto {
            heure_debut: NaiveTime::from_hms_opt(8, 0, 0).unwrap(),
            heure_fin: NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
            seances: 12,
            touchees: 5,
            remplacees: 1,
            non_assurees: 3,
            en_attente: 1,
            taux_impact_pct: 41,
        };
        assert_eq!(
            phrase_creneau(&c),
            "08:00 à 09:00 : 12 séances, 5 touchées (41 %), 1 remplacée, 3 non assurées, 1 en attente"
        );
    }

    #[test]
    fn les_agents_coches_gardent_l_ordre_de_l_annuaire() {
        let ordre = vec![id(3), id(1), id(2)];
        let coches: std::collections::HashSet<Uuid> = [id(2), id(3), id(99)].into_iter().collect();
        assert_eq!(agents_coches(&ordre, &coches), vec![id(3), id(2)]);
    }

    #[test]
    fn tous_les_etats_ont_un_libelle() {
        for e in [
            "du",
            "planifie",
            "solde",
            "prolonge",
            "retenue",
            "abandonne",
        ] {
            assert_ne!(libelle_etat_rattrapage(e), "État inconnu", "{e}");
        }
        for e in ["propose", "confirme", "assure", "refuse", "annule"] {
            assert_ne!(libelle_etat_creneau(e), "État inconnu", "{e}");
        }
        assert!(ton_etat_rattrapage("du", true) == TonEtat::Mal);
        assert_eq!(libelle_demi_journee("matin"), "Matin");
    }

    #[test]
    fn les_motifs_sont_ceux_du_serveur() {
        let codes: Vec<&str> = MOTIFS_RATTRAPAGE.iter().map(|(c, _)| *c).collect();
        assert_eq!(
            codes,
            [
                "accord_agent",
                "absence_prolongee",
                "calendrier",
                "impossible",
                "decision_direction",
                "autre"
            ]
        );
    }
}
