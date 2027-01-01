//! Logique d'écran pure des examens (socle 38, EX-W1) : libellés, tons, contrôles de saisie et tri. Aucun appel réseau,
//! aucune règle métier : le serveur reste l'autorité (droits, états, version, dates). Les contrôles d'ici ne
//! servent qu'à éviter un aller-retour inutile.

use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use ent_types::examens::{
    CertificationDto, DateExamenDto, EpreuveExamenDto, MajReglesDto, ModifEpreuveDto,
    NouvelleCertificationDto, NouvelleDateDto, NouvelleEpreuveDto, NouvelleMesureRefDto,
    NouvelleSessionDto, ReglesDto, SessionExamenDto, FAMILLES_MESURE, NATURES_CERTIFICATION,
    NATURES_DATE, NATURES_EPREUVE, NATURES_SESSION, REGLES_NOTES, UNITES_MESURE,
};
use ent_web_ui::TonEtat;

use crate::noyau::temps::{a_paris, paris_vers_utc};

fn libelle_de(liste: &[(&str, &'static str)], code: &str) -> Option<&'static str> {
    liste.iter().find(|(c, _)| *c == code).map(|(_, l)| *l)
}

/// Options `(code, libellé)` d'une liste fermée, pour une `Selection`.
pub fn options(liste: &[(&str, &str)]) -> Vec<(String, String)> {
    liste
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect()
}

pub fn options_nature_session() -> Vec<(String, String)> {
    options(&NATURES_SESSION)
}
pub fn options_regle_notes() -> Vec<(String, String)> {
    options(&REGLES_NOTES)
}
pub fn options_nature_epreuve() -> Vec<(String, String)> {
    options(&NATURES_EPREUVE)
}
pub fn options_nature_date() -> Vec<(String, String)> {
    options(&NATURES_DATE)
}
pub fn options_famille() -> Vec<(String, String)> {
    options(&FAMILLES_MESURE)
}
pub fn options_unite() -> Vec<(String, String)> {
    options(&UNITES_MESURE)
}
pub fn options_nature_certification() -> Vec<(String, String)> {
    options(&NATURES_CERTIFICATION)
}

pub fn libelle_nature_session(code: &str) -> String {
    libelle_de(&NATURES_SESSION, code).map_or_else(|| "Session".to_string(), str::to_string)
}
pub fn libelle_regle_notes(code: &str) -> String {
    libelle_de(&REGLES_NOTES, code).map_or_else(|| "Règle non reconnue".to_string(), str::to_string)
}
pub fn libelle_nature_epreuve(code: &str) -> String {
    libelle_de(&NATURES_EPREUVE, code).map_or_else(|| "Épreuve".to_string(), str::to_string)
}
pub fn libelle_nature_date(code: &str) -> String {
    libelle_de(&NATURES_DATE, code).map_or_else(|| "Date".to_string(), str::to_string)
}
pub fn libelle_famille(code: &str) -> String {
    libelle_de(&FAMILLES_MESURE, code).map_or_else(|| "Autre".to_string(), str::to_string)
}
pub fn libelle_unite(code: &str) -> String {
    libelle_de(&UNITES_MESURE, code).map_or_else(|| "Sans paramètre".to_string(), str::to_string)
}
pub fn libelle_nature_certification(code: &str) -> String {
    libelle_de(&NATURES_CERTIFICATION, code).map_or_else(|| "Libre".to_string(), str::to_string)
}

pub fn libelle_etat_session(etat: &str) -> &'static str {
    match etat {
        "brouillon" => "Brouillon",
        "planifiee" => "Planifiée",
        "annulee" => "Annulée",
        _ => "État inconnu",
    }
}

pub fn ton_etat_session(etat: &str) -> TonEtat {
    match etat {
        "planifiee" => TonEtat::Ok,
        "annulee" => TonEtat::Mal,
        "brouillon" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

pub fn libelle_etat_epreuve(etat: &str) -> &'static str {
    match etat {
        "prevue" => "Prévue",
        "annulee" => "Annulée",
        _ => "État inconnu",
    }
}

pub fn ton_etat_epreuve(etat: &str) -> TonEtat {
    match etat {
        "prevue" => TonEtat::Ok,
        "annulee" => TonEtat::Mal,
        _ => TonEtat::Neutre,
    }
}

pub fn libelle_statut_candidat(statut: &str) -> &'static str {
    match statut {
        "inscrit" => "Inscrit",
        "exempte" => "Exempté",
        _ => "Statut inconnu",
    }
}

/// « 3 juin 2027 » en deux nombres : jour/mois/année, sans dépendre d'un fuseau.
pub fn date_courte(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

/// « du 03/06/2027 au 10/06/2027 », ou « le 03/06/2027 » pour un seul jour.
pub fn periode(du: NaiveDate, au: NaiveDate) -> String {
    if du == au {
        format!("le {}", date_courte(du))
    } else {
        format!("du {} au {}", date_courte(du), date_courte(au))
    }
}

/// Durée en « 1 h 30 », « 45 min », « 2 h ».
pub fn duree_texte(minutes: i16) -> String {
    let m = i32::from(minutes);
    match (m / 60, m % 60) {
        (0, r) => format!("{r} min"),
        (h, 0) => format!("{h} h"),
        (h, r) => format!("{h} h {r:02}"),
    }
}

/// Début d'une épreuve en heure de Paris : « 03/06/2027 à 08h30 ».
pub fn debut_texte(e: &EpreuveExamenDto) -> String {
    let l = a_paris(e.debut);
    format!("{} à {}", date_courte(l.date()), l.format("%Hh%M"))
}

/// « 17/06/2027 à 10h00 » (heure de Paris) pour un instant UTC.
pub fn debut_texte_utc(utc: chrono::DateTime<chrono::Utc>) -> String {
    let l = a_paris(utc);
    format!("{} à {}", date_courte(l.date()), l.format("%Hh%M"))
}

/// « 10h00 » (heure de Paris) pour un instant UTC.
pub fn heure_texte_utc(utc: chrono::DateTime<chrono::Utc>) -> String {
    a_paris(utc).format("%Hh%M").to_string()
}

/// Ce qui empêche de planifier une session, dit à la direction (le serveur revérifie). Vide : prête.
pub fn points_a_regler(s: &SessionExamenDto, epreuves: &[EpreuveExamenDto]) -> Vec<String> {
    let mut v = Vec::new();
    if s.etat != "brouillon" {
        return v;
    }
    let prevues: Vec<&EpreuveExamenDto> = epreuves.iter().filter(|e| e.etat == "prevue").collect();
    if prevues.is_empty() {
        v.push("Aucune épreuve prévue : ajoutez-en au moins une.".to_string());
    }
    let hors = prevues
        .iter()
        .filter(|e| {
            let j = a_paris(e.debut).date();
            j < s.du || j > s.au
        })
        .count();
    if hors > 0 {
        v.push(format!(
            "{hors} épreuve(s) hors de la période de la session ({}).",
            periode(s.du, s.au)
        ));
    }
    let sans_public = prevues.iter().filter(|e| e.candidats == 0).count();
    if sans_public > 0 {
        v.push(format!(
            "{sans_public} épreuve(s) sans candidat : choisissez le public concerné."
        ));
    }
    v
}

/// Compte des sessions par état, pour les tuiles du tableau : `(brouillons, planifiées, annulées, candidats)`.
/// Les sessions annulées ne comptent pas leurs candidats.
pub fn totaux(sessions: &[SessionExamenDto]) -> (usize, usize, usize, i64) {
    let n = |e: &str| sessions.iter().filter(|s| s.etat == e).count();
    let candidats = sessions
        .iter()
        .filter(|s| s.etat != "annulee")
        .map(|s| s.candidats)
        .sum();
    (n("brouillon"), n("planifiee"), n("annulee"), candidats)
}

/// Sessions triées : en cours et à venir d'abord (par date de début), puis passées, puis annulées en dernier.
pub fn trier_sessions(sessions: &[SessionExamenDto], jour: NaiveDate) -> Vec<&SessionExamenDto> {
    let mut v: Vec<&SessionExamenDto> = sessions.iter().collect();
    v.sort_by_key(|s| {
        let rang = if s.etat == "annulee" {
            2
        } else if s.au < jour {
            1
        } else {
            0
        };
        (rang, s.du, s.titre.clone())
    });
    v
}

/// Dates du calendrier à venir (aujourd'hui compris), les plus proches d'abord, au plus `n`.
pub fn prochaines_echeances(
    dates: &[DateExamenDto],
    jour: NaiveDate,
    n: usize,
) -> Vec<&DateExamenDto> {
    let mut v: Vec<&DateExamenDto> = dates.iter().filter(|d| d.le >= jour).collect();
    v.sort_by_key(|d| (d.le, d.heure, d.libelle.clone()));
    v.truncate(n);
    v
}

/// Jours restants avant une date, dits en toutes lettres (« aujourd'hui », « demain », « dans 12 jours »).
pub fn delai_texte(le: NaiveDate, jour: NaiveDate) -> String {
    match (le - jour).num_days() {
        0 => "aujourd'hui".to_string(),
        1 => "demain".to_string(),
        n if n > 1 => format!("dans {n} jours"),
        n => format!("il y a {} jours", -n),
    }
}

// ── Saisies ────────────────────────────────────────────────────────────────────────────────────

fn date_saisie(s: &str, nom: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").map_err(|_| format!("{nom} : date non valide."))
}

fn heure_saisie(s: &str) -> Result<Option<NaiveTime>, String> {
    let s = s.trim();
    if s.is_empty() {
        return Ok(None);
    }
    NaiveTime::parse_from_str(s, "%H:%M")
        .map(Some)
        .map_err(|_| "Heure non valide (format HH:MM).".to_string())
}

fn texte_borne(s: &str, nom: &str, max: usize) -> Result<String, String> {
    let t = s.trim();
    if t.is_empty() {
        return Err(format!("{nom} : champ obligatoire."));
    }
    if t.chars().count() > max {
        return Err(format!("{nom} : {max} caractères au plus."));
    }
    Ok(t.to_string())
}

#[derive(Clone, Debug, Default)]
pub struct BrouillonSession {
    pub titre: String,
    pub nature: String,
    pub du: String,
    pub au: String,
    pub regle_notes: String,
}

pub fn valider_session(b: &BrouillonSession) -> Result<NouvelleSessionDto, String> {
    let titre = texte_borne(&b.titre, "Titre", 200)?;
    if !NATURES_SESSION.iter().any(|(c, _)| *c == b.nature) {
        return Err("Choisissez la nature de la session.".to_string());
    }
    let du = date_saisie(&b.du, "Premier jour")?;
    let au = date_saisie(&b.au, "Dernier jour")?;
    if au < du {
        return Err("Le dernier jour ne peut pas précéder le premier.".to_string());
    }
    let regle = (!b.regle_notes.is_empty()).then(|| b.regle_notes.clone());
    if let Some(r) = &regle {
        if !REGLES_NOTES.iter().any(|(c, _)| c == r) {
            return Err("Règle de prise en compte des notes non reconnue.".to_string());
        }
    }
    Ok(NouvelleSessionDto {
        annee_id: None,
        nature: b.nature.clone(),
        gabarit_code: None,
        titre,
        du,
        au,
        responsable_user_id: None,
        regle_notes: regle,
    })
}

#[derive(Clone, Debug, Default)]
pub struct BrouillonEpreuve {
    pub libelle: String,
    pub nature: String,
    pub jour: String,
    pub heure: String,
    pub duree: String,
    pub materiel: String,
    /// `""` : la règle de l'établissement ; `"oui"` / `"non"` sinon.
    pub anonymat: String,
}

/// Début saisi en **heure de Paris** (comme le reste de l'ENT), envoyé en instant UTC.
fn debut_utc(jour: &str, heure: &str) -> Result<chrono::DateTime<chrono::Utc>, String> {
    let j = date_saisie(jour, "Jour de l'épreuve")?;
    let h =
        heure_saisie(heure)?.ok_or_else(|| "Heure de début : champ obligatoire.".to_string())?;
    Ok(paris_vers_utc(NaiveDateTime::new(j, h)))
}

fn duree_saisie(s: &str) -> Result<i16, String> {
    let m: i16 = s
        .trim()
        .parse()
        .map_err(|_| "Durée : nombre de minutes attendu.".to_string())?;
    if !(5..=720).contains(&m) {
        return Err("La durée va de 5 minutes à 12 heures.".to_string());
    }
    Ok(m)
}

pub fn valider_epreuve(b: &BrouillonEpreuve) -> Result<NouvelleEpreuveDto, String> {
    let libelle = texte_borne(&b.libelle, "Intitulé", 200)?;
    if !NATURES_EPREUVE.iter().any(|(c, _)| *c == b.nature) {
        return Err("Choisissez la nature de l'épreuve.".to_string());
    }
    let materiel = b.materiel.trim();
    if materiel.chars().count() > 600 {
        return Err("Matériel : 600 caractères au plus.".to_string());
    }
    Ok(NouvelleEpreuveDto {
        matiere_id: None,
        libelle,
        nature: b.nature.clone(),
        debut: debut_utc(&b.jour, &b.heure)?,
        duree_minutes: duree_saisie(&b.duree)?,
        materiel: (!materiel.is_empty()).then(|| materiel.to_string()),
        anonymat: match b.anonymat.as_str() {
            "oui" => Some(true),
            "non" => Some(false),
            _ => None,
        },
    })
}

/// Pré-remplit le formulaire de modification (jour et heure de Paris).
pub fn brouillon_depuis_epreuve(e: &EpreuveExamenDto) -> BrouillonEpreuve {
    let l = a_paris(e.debut);
    BrouillonEpreuve {
        libelle: e.libelle.clone(),
        nature: e.nature.clone(),
        jour: l.date().format("%Y-%m-%d").to_string(),
        heure: l.format("%H:%M").to_string(),
        duree: e.duree_minutes.to_string(),
        materiel: e.materiel.clone().unwrap_or_default(),
        anonymat: if e.anonymat { "oui" } else { "non" }.to_string(),
    }
}

/// Modification : la version envoyée est celle **lue** (conflit si l'épreuve a changé entre-temps). Un anonymat
/// laissé à « règle de l'établissement » garde la valeur actuelle de l'épreuve.
pub fn valider_modif_epreuve(
    b: &BrouillonEpreuve,
    lue: &EpreuveExamenDto,
) -> Result<ModifEpreuveDto, String> {
    let n = valider_epreuve(b)?;
    Ok(ModifEpreuveDto {
        version: lue.version,
        matiere_id: lue.matiere_id,
        libelle: n.libelle,
        nature: n.nature,
        debut: n.debut,
        duree_minutes: n.duree_minutes,
        materiel: n.materiel,
        anonymat: n.anonymat.unwrap_or(lue.anonymat),
    })
}

#[derive(Clone, Debug, Default)]
pub struct BrouillonDate {
    pub nature: String,
    pub le: String,
    pub heure: String,
    pub libelle: String,
    pub source: String,
}

/// `remplace` : la date corrigée (retirée dans la même opération par le serveur).
pub fn valider_date(
    b: &BrouillonDate,
    remplace: Option<uuid::Uuid>,
) -> Result<NouvelleDateDto, String> {
    if !NATURES_DATE.iter().any(|(c, _)| *c == b.nature) {
        return Err("Choisissez la nature de la date.".to_string());
    }
    Ok(NouvelleDateDto {
        annee_id: None,
        nature: b.nature.clone(),
        le: date_saisie(&b.le, "Date")?,
        heure: heure_saisie(&b.heure)?,
        libelle: texte_borne(&b.libelle, "Libellé", 200)?,
        // Une date nationale est toujours sourcée (R-EX2) : la source est obligatoire.
        source: texte_borne(&b.source, "Source (texte officiel, note de service…)", 300)?,
        remplace,
    })
}

/// Pré-remplit le formulaire de correction d'une date.
pub fn brouillon_depuis_date(d: &DateExamenDto) -> BrouillonDate {
    BrouillonDate {
        nature: d.nature.clone(),
        le: d.le.format("%Y-%m-%d").to_string(),
        heure: d
            .heure
            .map(|h| h.format("%H:%M").to_string())
            .unwrap_or_default(),
        libelle: d.libelle.clone(),
        source: d.source.clone(),
    }
}

#[derive(Clone, Debug, Default)]
pub struct BrouillonRegles {
    pub retard: String,
    pub correction_propres_eleves: bool,
    pub anonymat_defaut: bool,
    pub gel: String,
    pub simulation_dnb_familles: bool,
    pub copie_convocation_majeur: bool,
    pub rappel_j1: String,
    pub rappel_j2: String,
}

pub fn brouillon_depuis_regles(r: &ReglesDto) -> BrouillonRegles {
    BrouillonRegles {
        retard: r.retard_admission_minutes.to_string(),
        correction_propres_eleves: r.correction_propres_eleves,
        anonymat_defaut: r.anonymat_defaut,
        gel: r.gel_sujet_jours.to_string(),
        simulation_dnb_familles: r.simulation_dnb_familles,
        copie_convocation_majeur: r.copie_convocation_majeur,
        rappel_j1: r.rappel_signature_j1.to_string(),
        rappel_j2: r.rappel_signature_j2.to_string(),
    }
}

fn petit_entier(s: &str, nom: &str, min: i16, max: i16) -> Result<i16, String> {
    let n: i16 = s
        .trim()
        .parse()
        .map_err(|_| format!("{nom} : nombre entier attendu."))?;
    if !(min..=max).contains(&n) {
        return Err(format!("{nom} : de {min} à {max}."));
    }
    Ok(n)
}

/// La version envoyée est celle **lue** : si quelqu'un d'autre a modifié les règles, le serveur refuse (conflit).
pub fn valider_regles(b: &BrouillonRegles, version_lue: i32) -> Result<MajReglesDto, String> {
    Ok(MajReglesDto {
        version: version_lue,
        retard_admission_minutes: petit_entier(&b.retard, "Retard admis", 0, 240)?,
        correction_propres_eleves: b.correction_propres_eleves,
        anonymat_defaut: b.anonymat_defaut,
        gel_sujet_jours: petit_entier(&b.gel, "Gel du sujet (jours avant l'épreuve)", 0, 30)?,
        simulation_dnb_familles: b.simulation_dnb_familles,
        copie_convocation_majeur: b.copie_convocation_majeur,
        rappel_signature_j1: petit_entier(
            &b.rappel_j1,
            "Premier rappel de signature (jours)",
            0,
            60,
        )?,
        rappel_signature_j2: petit_entier(
            &b.rappel_j2,
            "Second rappel de signature (jours)",
            0,
            60,
        )?,
    })
}

/// Code de référentiel : minuscules, chiffres et `_`, 2 à 40 caractères, commence par une lettre (comme le serveur).
pub fn code_valide(c: &str) -> bool {
    let b = c.as_bytes();
    (2..=40).contains(&b.len())
        && b[0].is_ascii_lowercase()
        && b.iter()
            .all(|x| x.is_ascii_lowercase() || x.is_ascii_digit() || *x == b'_')
}

#[derive(Clone, Debug, Default)]
pub struct BrouillonMesure {
    pub code: String,
    pub libelle: String,
    pub famille: String,
    pub unite: String,
}

const MSG_CODE: &str = "Code : lettres minuscules, chiffres et « _ », de 2 à 40 caractères, en commençant par une lettre.";

pub fn valider_mesure(b: &BrouillonMesure) -> Result<NouvelleMesureRefDto, String> {
    if !code_valide(b.code.trim()) {
        return Err(MSG_CODE.to_string());
    }
    if !FAMILLES_MESURE.iter().any(|(c, _)| *c == b.famille) {
        return Err("Choisissez la famille de la mesure.".to_string());
    }
    if !UNITES_MESURE.iter().any(|(c, _)| *c == b.unite) {
        return Err("Choisissez l'unité de la mesure.".to_string());
    }
    Ok(NouvelleMesureRefDto {
        code: b.code.trim().to_string(),
        libelle: texte_borne(&b.libelle, "Libellé", 120)?,
        famille: b.famille.clone(),
        parametre_unite: b.unite.clone(),
    })
}

#[derive(Clone, Debug, Default)]
pub struct BrouillonCertification {
    pub code: String,
    pub libelle: String,
    pub nature: String,
}

pub fn valider_certification(
    b: &BrouillonCertification,
) -> Result<NouvelleCertificationDto, String> {
    if !code_valide(b.code.trim()) {
        return Err(MSG_CODE.to_string());
    }
    if !NATURES_CERTIFICATION.iter().any(|(c, _)| *c == b.nature) {
        return Err("Choisissez la nature de la certification.".to_string());
    }
    Ok(NouvelleCertificationDto {
        code: b.code.trim().to_string(),
        libelle: texte_borne(&b.libelle, "Libellé", 120)?,
        nature: b.nature.clone(),
    })
}

/// Certifications actives d'abord, archivées ensuite ; ordre alphabétique dans chaque groupe.
pub fn trier_certifications(l: &[CertificationDto]) -> Vec<&CertificationDto> {
    let mut v: Vec<&CertificationDto> = l.iter().collect();
    v.sort_by_key(|c| (c.archive, c.libelle.to_lowercase()));
    v
}

/// Motif d'annulation ou d'exemption : obligatoire, 300 caractères au plus (comme le serveur).
pub fn valider_motif(m: &str) -> Result<String, String> {
    texte_borne(m, "Motif", 300)
}

/// Décalage de duplication saisi en jours (vide : 364, la même semaine un an plus tard).
pub fn valider_duplication(titre: &str, decalage: &str) -> Result<(String, Option<i64>), String> {
    let t = texte_borne(titre, "Titre de la nouvelle session", 200)?;
    let d = decalage.trim();
    if d.is_empty() {
        return Ok((t, None));
    }
    let n: i64 = d
        .parse()
        .map_err(|_| "Décalage : nombre de jours attendu.".to_string())?;
    if !(-800..=800).contains(&n) {
        return Err("Le décalage va de -800 à 800 jours.".to_string());
    }
    Ok((t, Some(n)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};
    use uuid::Uuid;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    fn session(etat: &str, du: NaiveDate, au: NaiveDate, candidats: i64) -> SessionExamenDto {
        SessionExamenDto {
            calendrier_publie: false,
            id: Uuid::nil(),
            annee_id: Uuid::nil(),
            nature: "interne".into(),
            gabarit_code: None,
            titre: format!("S {du}"),
            du,
            au,
            responsable_user_id: None,
            regle_notes: "hors_carnet".into(),
            etat: etat.into(),
            version: 1,
            epreuves: 1,
            candidats,
        }
    }

    fn epreuve(jour: NaiveDate, candidats: i64, etat: &str) -> EpreuveExamenDto {
        EpreuveExamenDto {
            id: Uuid::nil(),
            session_id: Uuid::nil(),
            matiere_id: None,
            libelle: "Maths".into(),
            nature: "ecrit".into(),
            debut: Utc.from_utc_datetime(&jour.and_hms_opt(8, 0, 0).unwrap()),
            duree_minutes: 90,
            materiel: None,
            anonymat: false,
            etat: etat.into(),
            version: 1,
            candidats,
        }
    }

    #[test]
    fn les_libelles_inconnus_ne_plantent_pas_et_ne_fuient_pas_le_code() {
        assert_eq!(libelle_etat_session("zzz"), "État inconnu");
        assert!(!libelle_nature_session("zzz").contains("zzz"));
        assert_eq!(libelle_statut_candidat("exempte"), "Exempté");
    }

    #[test]
    fn duree_en_toutes_lettres() {
        assert_eq!(duree_texte(45), "45 min");
        assert_eq!(duree_texte(120), "2 h");
        assert_eq!(duree_texte(90), "1 h 30");
        assert_eq!(duree_texte(65), "1 h 05");
    }

    #[test]
    fn periode_un_jour_ou_plusieurs() {
        assert_eq!(periode(d(2027, 6, 3), d(2027, 6, 3)), "le 03/06/2027");
        assert_eq!(
            periode(d(2027, 6, 3), d(2027, 6, 10)),
            "du 03/06/2027 au 10/06/2027"
        );
    }

    #[test]
    fn delai_en_jours() {
        let j = d(2027, 1, 10);
        assert_eq!(delai_texte(j, j), "aujourd'hui");
        assert_eq!(delai_texte(d(2027, 1, 11), j), "demain");
        assert_eq!(delai_texte(d(2027, 1, 22), j), "dans 12 jours");
        assert_eq!(delai_texte(d(2027, 1, 8), j), "il y a 2 jours");
    }

    #[test]
    fn echeances_a_venir_triees_et_bornees() {
        let mk = |j: NaiveDate, l: &str| DateExamenDto {
            id: Uuid::nil(),
            annee_id: Uuid::nil(),
            nature: "autre".into(),
            le: j,
            heure: None,
            libelle: l.into(),
            source: "s".into(),
        };
        let dates = vec![
            mk(d(2027, 3, 1), "c"),
            mk(d(2026, 12, 1), "passée"),
            mk(d(2027, 1, 5), "a"),
            mk(d(2027, 2, 1), "b"),
        ];
        let v = prochaines_echeances(&dates, d(2027, 1, 1), 2);
        assert_eq!(
            v.iter().map(|x| x.libelle.as_str()).collect::<Vec<_>>(),
            ["a", "b"]
        );
        assert!(prochaines_echeances(&dates, d(2027, 1, 1), 10)
            .iter()
            .all(|x| x.libelle != "passée"));
    }

    #[test]
    fn tri_des_sessions_a_venir_puis_passees_puis_annulees() {
        let jour = d(2027, 1, 15);
        let l = vec![
            session("annulee", d(2027, 1, 1), d(2027, 1, 2), 5),
            session("planifiee", d(2026, 11, 1), d(2026, 11, 2), 5),
            session("brouillon", d(2027, 6, 1), d(2027, 6, 3), 0),
            session("planifiee", d(2027, 2, 1), d(2027, 2, 2), 5),
        ];
        let t: Vec<NaiveDate> = trier_sessions(&l, jour).iter().map(|s| s.du).collect();
        assert_eq!(
            t,
            [d(2027, 2, 1), d(2027, 6, 1), d(2026, 11, 1), d(2027, 1, 1)]
        );
    }

    #[test]
    fn totaux_sans_les_candidats_des_sessions_annulees() {
        let l = vec![
            session("planifiee", d(2027, 2, 1), d(2027, 2, 2), 30),
            session("brouillon", d(2027, 3, 1), d(2027, 3, 2), 0),
            session("annulee", d(2027, 4, 1), d(2027, 4, 2), 99),
        ];
        assert_eq!(totaux(&l), (1, 1, 1, 30));
    }

    #[test]
    fn points_a_regler_dit_ce_qui_bloque() {
        let s = session("brouillon", d(2027, 6, 1), d(2027, 6, 3), 0);
        assert_eq!(points_a_regler(&s, &[]).len(), 1);
        let hors = epreuve(d(2027, 7, 1), 0, "prevue");
        let v = points_a_regler(&s, &[hors]);
        assert_eq!(v.len(), 2, "{v:?}");
        let bonne = epreuve(d(2027, 6, 2), 12, "prevue");
        assert!(points_a_regler(&s, &[bonne]).is_empty());
        // Une épreuve annulée ne compte pas.
        let annulee = epreuve(d(2027, 6, 2), 12, "annulee");
        assert_eq!(points_a_regler(&s, &[annulee]).len(), 1);
        // Une session déjà planifiée n'a rien à régler.
        let p = session("planifiee", d(2027, 6, 1), d(2027, 6, 3), 0);
        assert!(points_a_regler(&p, &[]).is_empty());
    }

    #[test]
    fn session_refuse_dates_inversees_et_titre_vide() {
        let mut b = BrouillonSession {
            titre: "Brevet blanc".into(),
            nature: "interne".into(),
            du: "2027-03-02".into(),
            au: "2027-03-01".into(),
            regle_notes: String::new(),
        };
        assert!(valider_session(&b).is_err());
        b.au = "2027-03-03".into();
        let ok = valider_session(&b).unwrap();
        assert_eq!(ok.regle_notes, None);
        b.titre = "   ".into();
        assert!(valider_session(&b).is_err());
        b.titre = "x".into();
        b.nature = "inconnue".into();
        assert!(valider_session(&b).is_err());
    }

    #[test]
    fn epreuve_saisie_en_heure_de_paris_envoyee_en_utc() {
        let b = BrouillonEpreuve {
            libelle: "Mathématiques".into(),
            nature: "ecrit".into(),
            jour: "2027-01-12".into(),
            heure: "09:00".into(),
            duree: "120".into(),
            materiel: String::new(),
            anonymat: "oui".into(),
        };
        let e = valider_epreuve(&b).unwrap();
        // Hiver : Paris = UTC + 1.
        assert_eq!(e.debut, Utc.with_ymd_and_hms(2027, 1, 12, 8, 0, 0).unwrap());
        assert_eq!(e.anonymat, Some(true));
        assert_eq!(e.materiel, None);
        // Été : Paris = UTC + 2.
        let mut ete = b.clone();
        ete.jour = "2027-06-17".into();
        assert_eq!(
            valider_epreuve(&ete).unwrap().debut,
            Utc.with_ymd_and_hms(2027, 6, 17, 7, 0, 0).unwrap()
        );
        let mut regle = b.clone();
        regle.anonymat = String::new();
        assert_eq!(valider_epreuve(&regle).unwrap().anonymat, None);
    }

    #[test]
    fn epreuve_refuse_duree_hors_bornes_et_heure_absente() {
        let mut b = BrouillonEpreuve {
            libelle: "Oral".into(),
            nature: "oral".into(),
            jour: "2027-01-12".into(),
            heure: "09:00".into(),
            duree: "4".into(),
            ..Default::default()
        };
        assert!(valider_epreuve(&b).is_err());
        b.duree = "721".into();
        assert!(valider_epreuve(&b).is_err());
        b.duree = "20".into();
        assert!(valider_epreuve(&b).is_ok());
        b.heure = String::new();
        assert!(valider_epreuve(&b).is_err());
        b.heure = "25:00".into();
        assert!(valider_epreuve(&b).is_err());
    }

    #[test]
    fn modification_d_epreuve_garde_version_lue_et_heure_de_paris() {
        let e = epreuve(d(2027, 6, 17), 3, "prevue");
        let b = brouillon_depuis_epreuve(&e);
        // 08:00 UTC en été = 10:00 à Paris.
        assert_eq!((b.jour.as_str(), b.heure.as_str()), ("2027-06-17", "10:00"));
        let m = valider_modif_epreuve(&b, &e).unwrap();
        assert_eq!(m.version, e.version);
        assert_eq!(m.debut, e.debut, "aller-retour sans dérive");
        let mut regle = b.clone();
        regle.anonymat = String::new();
        assert_eq!(
            valider_modif_epreuve(&regle, &e).unwrap().anonymat,
            e.anonymat
        );
    }

    #[test]
    fn date_nationale_exige_une_source() {
        let mut b = BrouillonDate {
            nature: "resultats_dnb".into(),
            le: "2027-07-02".into(),
            heure: "10:00".into(),
            libelle: "Résultats du brevet".into(),
            source: String::new(),
        };
        assert!(valider_date(&b, None).is_err());
        b.source = "Note de service".into();
        let id = Uuid::from_u128(7);
        let ok = valider_date(&b, Some(id)).unwrap();
        assert_eq!(ok.remplace, Some(id));
        assert!(ok.heure.is_some());
        b.heure = String::new();
        assert_eq!(valider_date(&b, None).unwrap().heure, None);
    }

    #[test]
    fn la_correction_d_une_date_reprend_ses_valeurs() {
        let dd = DateExamenDto {
            id: Uuid::nil(),
            annee_id: Uuid::nil(),
            nature: "eam".into(),
            le: d(2027, 3, 4),
            heure: NaiveTime::from_hms_opt(14, 30, 0),
            libelle: "L".into(),
            source: "S".into(),
        };
        let b = brouillon_depuis_date(&dd);
        assert_eq!((b.le.as_str(), b.heure.as_str()), ("2027-03-04", "14:30"));
        assert!(valider_date(&b, None).is_ok());
    }

    #[test]
    fn regles_renvoient_la_version_lue_et_bornent_les_nombres() {
        let r = ReglesDto {
            retard_admission_minutes: 60,
            correction_propres_eleves: true,
            anonymat_defaut: false,
            gel_sujet_jours: 2,
            simulation_dnb_familles: false,
            copie_convocation_majeur: false,
            rappel_signature_j1: 3,
            rappel_signature_j2: 1,
            version: 7,
        };
        let b = brouillon_depuis_regles(&r);
        let m = valider_regles(&b, r.version).unwrap();
        assert_eq!(m.version, 7);
        assert_eq!(m.retard_admission_minutes, 60);
        let mut mauvais = b.clone();
        mauvais.retard = "-1".into();
        assert!(valider_regles(&mauvais, 7).is_err());
        mauvais.retard = "abc".into();
        assert!(valider_regles(&mauvais, 7).is_err());
    }

    #[test]
    fn codes_de_referentiel_comme_le_serveur() {
        assert!(code_valide("tiers_temps"));
        assert!(!code_valide("Tiers"));
        assert!(!code_valide("a"));
        assert!(!code_valide("1ab"));
        assert!(!code_valide("a-b"));
        assert!(!code_valide(&"a".repeat(41)));
    }

    #[test]
    fn mesure_et_certification_valident_les_listes_fermees() {
        let b = BrouillonMesure {
            code: "pause_longue".into(),
            libelle: "Pause longue".into(),
            famille: "temps".into(),
            unite: "minutes".into(),
        };
        assert!(valider_mesure(&b).is_ok());
        let mut m = b.clone();
        m.famille = "x".into();
        assert!(valider_mesure(&m).is_err());
        let c = BrouillonCertification {
            code: "pix_plus".into(),
            libelle: "Pix+".into(),
            nature: "pix".into(),
        };
        assert!(valider_certification(&c).is_ok());
        let mut c2 = c.clone();
        c2.nature = "autre".into();
        assert!(valider_certification(&c2).is_err());
    }

    #[test]
    fn motif_et_duplication() {
        assert!(valider_motif("  ").is_err());
        assert!(valider_motif(&"x".repeat(301)).is_err());
        assert_eq!(valider_motif(" ok ").unwrap(), "ok");
        assert_eq!(valider_duplication("Brevet 2028", "").unwrap().1, None);
        assert_eq!(
            valider_duplication("Brevet 2028", "364").unwrap().1,
            Some(364)
        );
        assert!(valider_duplication("Brevet 2028", "900").is_err());
        assert!(valider_duplication("Brevet 2028", "x").is_err());
        assert!(valider_duplication("", "").is_err());
    }

    #[test]
    fn certifications_actives_d_abord() {
        let mk = |l: &str, archive: bool| CertificationDto {
            id: Uuid::nil(),
            code: "c".into(),
            libelle: l.into(),
            nature: "pix".into(),
            archive,
        };
        let l = vec![mk("Zèbre", false), mk("Alpha", true), mk("Beta", false)];
        let v: Vec<&str> = trier_certifications(&l)
            .iter()
            .map(|c| c.libelle.as_str())
            .collect();
        assert_eq!(v, ["Beta", "Zèbre", "Alpha"]);
    }
}
