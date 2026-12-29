//! Logique d'écran pure des stages (socle 39, lot ST1 (a)), sans Leptos ni réseau, testée en natif.
//!
//! Aucune règle métier ici : les droits, le verrou de version, les transitions d'état d'une période, le contrôle du
//! SIRET (clé), l'appartenance d'une période à l'année et l'activation du dispositif sont décidés par le serveur
//! (`domain-eleve`, `ent-db`). L'écran dit les états en mots simples, prépare les corps et borne ce que le serveur
//! refuserait de toute façon, pour prévenir avant l'envoi. Un contact (personne extérieure) n'est jamais copié ailleurs.

use chrono::NaiveDate;
use ent_types::stages::{
    AssuranceBody, ChangerEtatOrganismeBody, ContactStageBody, CreerOrganismeBody,
    CreerPeriodeStageBody, DeliberationBody, ModifierOrganismeBody, ModifierParametresStageBody,
    ModifierPeriodeStageBody, ParametresStageDto, PublicPeriodeDto, SiteStageBody,
    ACCORDS_TITULAIRES, ETATS_ORGANISME, MOTIFS_ETAT_ORGANISME, STAGES_FAMILLE, TYPES_ORGANISME,
};
use uuid::Uuid;

fn libelle_de(liste: &[(&str, &str)], code: &str) -> String {
    liste
        .iter()
        .find(|(c, _)| *c == code)
        .map_or_else(|| code.to_string(), |(_, l)| (*l).to_string())
}

/// Options `(valeur, libellé)` d'une liste fermée pour une `Selection`.
pub fn options(liste: &[(&str, &str)]) -> Vec<(String, String)> {
    liste
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect()
}

pub fn libelle_type_organisme(code: &str) -> String {
    libelle_de(&TYPES_ORGANISME, code)
}

pub fn libelle_etat_organisme(code: &str) -> String {
    libelle_de(&ETATS_ORGANISME, code)
}

pub fn libelle_motif_etat(code: &str) -> String {
    libelle_de(&MOTIFS_ETAT_ORGANISME, code)
}

/// Ton d'un état d'organisme : `ok`, `info`, `avertissement`, `mal` ou `neutre`.
pub fn ton_etat_organisme(code: &str) -> &'static str {
    match code {
        "actif" => "ok",
        "a_verifier" => "info",
        "deconseille" => "avertissement",
        "interdit" => "mal",
        _ => "neutre",
    }
}

/// Un organisme déconseillé ou interdit est signalé en tête de sa fiche (STG-117).
pub fn est_a_eviter(etat: &str) -> bool {
    matches!(etat, "deconseille" | "interdit")
}

pub fn libelle_etat_periode(code: &str) -> String {
    match code {
        "prevue" => "Prévue",
        "publiee" => "Publiée",
        "close" => "Close",
        autre => return autre.to_string(),
    }
    .to_string()
}

pub fn ton_etat_periode(code: &str) -> &'static str {
    match code {
        "prevue" => "info",
        "publiee" => "ok",
        _ => "neutre",
    }
}

pub const ETATS_PERIODE: [(&str, &str); 3] = [
    ("prevue", "Prévues"),
    ("publiee", "Publiées"),
    ("close", "Closes"),
];

/// Les gestes proposés suivent l'état (le serveur refuse de toute façon une transition interdite) :
/// prévue → publiée → close, jamais de retour.
pub fn peut_publier(etat: &str) -> bool {
    etat == "prevue"
}

pub fn peut_fermer(etat: &str) -> bool {
    etat != "close"
}

pub fn peut_modifier_periode(etat: &str) -> bool {
    etat != "close"
}

pub fn libelle_type_periode(code: &str) -> &'static str {
    if code == "individuelle" {
        "Individuelle"
    } else {
        "Collective"
    }
}

/// Phrase des publics d'une période : classes nommées, le reste compté (jamais un nom d'élève).
pub fn phrase_publics(publics: &[PublicPeriodeDto], classes: &[(Uuid, String)]) -> String {
    let mut noms: Vec<String> = Vec::new();
    let (mut groupes, mut eleves) = (0usize, 0usize);
    for p in publics {
        if let Some(c) = p.classe_id {
            noms.push(
                classes
                    .iter()
                    .find(|(id, _)| *id == c)
                    .map_or_else(|| "classe".to_string(), |(_, n)| n.clone()),
            );
        } else if p.groupe_id.is_some() {
            groupes += 1;
        } else if p.eleve_id.is_some() {
            eleves += 1;
        }
    }
    let mut morceaux = Vec::new();
    if !noms.is_empty() {
        morceaux.push(noms.join(", "));
    }
    if groupes > 0 {
        morceaux.push(if groupes == 1 {
            "1 groupe".to_string()
        } else {
            format!("{groupes} groupes")
        });
    }
    if eleves > 0 {
        morceaux.push(if eleves == 1 {
            "1 élève".to_string()
        } else {
            format!("{eleves} élèves")
        });
    }
    if morceaux.is_empty() {
        "Aucun public".to_string()
    } else {
        morceaux.join(" · ")
    }
}

fn date(texte: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(texte.trim(), "%Y-%m-%d").ok()
}

fn court(texte: &str, max: usize) -> bool {
    texte.trim().chars().count() <= max
}

fn vide_en_none(texte: &str) -> Option<String> {
    let t = texte.trim();
    (!t.is_empty()).then(|| t.to_string())
}

// ─────────────────────────────── Périodes ───────────────────────────────

pub const LIBELLE_PERIODE_MAX: usize = 120;
pub const MOTIF_PERIODE_MAX: usize = 300;

/// Saisie d'une période, avant contrôle.
#[derive(Clone, Debug)]
pub struct SaisiePeriode {
    pub annee_id: Option<Uuid>,
    pub dispositif: String,
    pub libelle: String,
    pub du: String,
    pub au: String,
    pub individuelle: bool,
    pub motif: String,
    pub classes: Vec<Uuid>,
    pub eleves: Vec<Uuid>,
}

fn publics(s: &SaisiePeriode) -> Result<Vec<PublicPeriodeDto>, &'static str> {
    if s.individuelle {
        if s.eleves.is_empty() {
            return Err("Choisissez au moins un élève pour une période individuelle.");
        }
        let mut vus: Vec<Uuid> = Vec::new();
        for e in &s.eleves {
            if !vus.contains(e) {
                vus.push(*e);
            }
        }
        Ok(vus
            .into_iter()
            .map(|e| PublicPeriodeDto {
                classe_id: None,
                groupe_id: None,
                eleve_id: Some(e),
            })
            .collect())
    } else {
        if s.classes.is_empty() {
            return Err("Choisissez au moins une classe.");
        }
        let mut vus: Vec<Uuid> = Vec::new();
        for c in &s.classes {
            if !vus.contains(c) {
                vus.push(*c);
            }
        }
        Ok(vus
            .into_iter()
            .map(|c| PublicPeriodeDto {
                classe_id: Some(c),
                groupe_id: None,
                eleve_id: None,
            })
            .collect())
    }
}

fn controle_commun(
    s: &SaisiePeriode,
) -> Result<(String, NaiveDate, NaiveDate, Option<String>), &'static str> {
    let libelle = s.libelle.trim();
    if libelle.is_empty() {
        return Err("Donnez un nom à la période.");
    }
    if !court(libelle, LIBELLE_PERIODE_MAX) {
        return Err("Le nom de la période est trop long (120 caractères).");
    }
    let du = date(&s.du).ok_or("Indiquez la date de début.")?;
    let au = date(&s.au).ok_or("Indiquez la date de fin.")?;
    if au < du {
        return Err("La fin précède le début.");
    }
    if !court(&s.motif, MOTIF_PERIODE_MAX) {
        return Err("Le motif est trop long (300 caractères).");
    }
    let motif = vide_en_none(&s.motif);
    if s.individuelle && motif.is_none() {
        return Err("Une période individuelle exige un motif.");
    }
    Ok((libelle.to_string(), du, au, motif))
}

pub fn corps_periode(s: &SaisiePeriode) -> Result<CreerPeriodeStageBody, &'static str> {
    let annee_id = s.annee_id.ok_or("Choisissez l'année scolaire.")?;
    if s.dispositif.trim().is_empty() {
        return Err("Choisissez le dispositif.");
    }
    let (libelle, du, au, motif) = controle_commun(s)?;
    Ok(CreerPeriodeStageBody {
        annee_id,
        dispositif_code: s.dispositif.trim().to_string(),
        libelle,
        du,
        au,
        individuelle: s.individuelle,
        motif,
        publics: publics(s)?,
    })
}

/// Modification : le serveur remplace dates, libellé, motif **et publics** ; ceux de la période lue sont renvoyés tels
/// quels (cet écran ne les modifie pas).
pub fn corps_modifier_periode(
    version: i32,
    s: &SaisiePeriode,
    publics_actuels: &[PublicPeriodeDto],
) -> Result<ModifierPeriodeStageBody, &'static str> {
    let (libelle, du, au, motif) = controle_commun(s)?;
    Ok(ModifierPeriodeStageBody {
        version,
        libelle,
        du,
        au,
        motif,
        publics: publics_actuels.to_vec(),
    })
}

// ─────────────────────────────── Organismes ───────────────────────────────

/// Le carnet, filtré sur le nom ou le SIRET (insensible à la casse, sans les espaces du SIRET).
pub fn filtre_carnet<'a, T>(
    lignes: &'a [T],
    recherche: &str,
    nom: impl Fn(&T) -> &str,
    siret: impl Fn(&T) -> Option<&str>,
) -> Vec<&'a T> {
    let r = recherche.trim().to_lowercase();
    if r.is_empty() {
        return lignes.iter().collect();
    }
    let chiffres: String = r.chars().filter(char::is_ascii_digit).collect();
    lignes
        .iter()
        .filter(|l| {
            nom(l).to_lowercase().contains(&r)
                || (!chiffres.is_empty() && siret(l).is_some_and(|s| s.contains(&chiffres)))
        })
        .collect()
}

pub fn corps_creer_organisme(
    raison_sociale: &str,
    siret: &str,
    adresse: &str,
) -> Result<CreerOrganismeBody, &'static str> {
    let raison = raison_sociale.trim();
    if raison.is_empty() {
        return Err("Indiquez la raison sociale.");
    }
    if !court(raison, 200) {
        return Err("La raison sociale est trop longue (200 caractères).");
    }
    if !court(adresse, 400) {
        return Err("L'adresse est trop longue (400 caractères).");
    }
    let chiffres: String = siret.chars().filter(char::is_ascii_digit).collect();
    if !chiffres.is_empty() && chiffres.len() != 14 {
        return Err("Un SIRET compte 14 chiffres.");
    }
    Ok(CreerOrganismeBody {
        raison_sociale: raison.to_string(),
        siret: (!chiffres.is_empty()).then_some(chiffres),
        adresse: vide_en_none(adresse),
    })
}

/// Saisie de l'adresse d'un organisme.
#[derive(Clone, Debug)]
pub struct SaisieOrganisme {
    pub type_organisme: String,
    pub enseigne: String,
    pub adresse: String,
    pub code_postal: String,
    pub commune: String,
    pub pays: String,
}

pub fn corps_modifier_organisme(
    version: i32,
    s: &SaisieOrganisme,
) -> Result<ModifierOrganismeBody, &'static str> {
    if !TYPES_ORGANISME.iter().any(|(c, _)| *c == s.type_organisme) {
        return Err("Choisissez le type d'organisme.");
    }
    if !court(&s.enseigne, 200) || !court(&s.adresse, 400) || !court(&s.commune, 120) {
        return Err("Un champ est trop long.");
    }
    if !court(&s.code_postal, 10) {
        return Err("Le code postal est trop long.");
    }
    let pays = s.pays.trim().to_ascii_uppercase();
    if pays.len() != 2 || !pays.bytes().all(|b| b.is_ascii_uppercase()) {
        return Err("Le pays s'écrit avec son code à deux lettres (FR).");
    }
    Ok(ModifierOrganismeBody {
        version,
        type_organisme: Some(s.type_organisme.clone()),
        enseigne: Some(vide_en_none(&s.enseigne)),
        adresse: Some(s.adresse.trim().to_string()),
        code_postal: Some(vide_en_none(&s.code_postal)),
        commune: Some(vide_en_none(&s.commune)),
        pays: Some(pays),
    })
}

/// Changement d'état d'un organisme : « déconseillé » exige un motif codé ; « actif » efface le motif ; le texte libre
/// est court et ne vise jamais une personne nommément.
pub fn corps_etat_organisme(
    version: i32,
    etat: &str,
    motif_code: &str,
    motif_texte: &str,
) -> Result<ChangerEtatOrganismeBody, &'static str> {
    if !ETATS_ORGANISME.iter().any(|(c, _)| *c == etat) {
        return Err("Choisissez l'état.");
    }
    let code = motif_code.trim();
    if !code.is_empty() && !MOTIFS_ETAT_ORGANISME.iter().any(|(c, _)| *c == code) {
        return Err("Motif inconnu.");
    }
    if etat == "deconseille" && code.is_empty() {
        return Err("Un organisme déconseillé exige un motif.");
    }
    if !court(motif_texte, 300) {
        return Err("Le texte du motif est trop long (300 caractères).");
    }
    let efface = etat == "actif";
    Ok(ChangerEtatOrganismeBody {
        version,
        etat: etat.to_string(),
        motif_code: if efface { None } else { vide_en_none(code) },
        motif_texte: if efface {
            None
        } else {
            vide_en_none(motif_texte)
        },
    })
}

pub fn corps_site(
    version: Option<i32>,
    libelle: &str,
    ligne1: &str,
    ligne2: &str,
    code_postal: &str,
    commune: &str,
    pays: &str,
) -> Result<SiteStageBody, &'static str> {
    let obligatoire = |t: &str, max: usize| {
        let t = t.trim();
        (!t.is_empty() && t.chars().count() <= max).then(|| t.to_string())
    };
    let pays = pays.trim().to_ascii_uppercase();
    let pays = if pays.is_empty() {
        "FR".to_string()
    } else {
        pays
    };
    if pays.len() != 2 || !pays.bytes().all(|b| b.is_ascii_uppercase()) {
        return Err("Le pays s'écrit avec son code à deux lettres (FR).");
    }
    if !court(ligne2, 200) {
        return Err("L'adresse (ligne 2) est trop longue.");
    }
    Ok(SiteStageBody {
        version,
        libelle: obligatoire(libelle, 120)
            .ok_or("Donnez un nom au site (120 caractères au plus).")?,
        adresse_ligne1: obligatoire(ligne1, 200)
            .ok_or("Indiquez l'adresse (200 caractères au plus).")?,
        adresse_ligne2: vide_en_none(ligne2),
        code_postal: obligatoire(code_postal, 10).ok_or("Indiquez le code postal.")?,
        commune: obligatoire(commune, 120).ok_or("Indiquez la commune.")?,
        pays: Some(pays),
    })
}

fn courriel_plausible(e: &str) -> bool {
    let mut p = e.split('@');
    match (p.next(), p.next(), p.next()) {
        (Some(l), Some(d), None) => {
            !l.is_empty()
                && d.contains('.')
                && !e.chars().any(char::is_whitespace)
                && e.len() <= 254
        }
        _ => false,
    }
}

/// Saisie d'un contact (personne extérieure : aucune donnée n'est gardée côté écran au-delà du formulaire).
#[derive(Clone, Debug)]
pub struct SaisieContact {
    pub nom: String,
    pub prenom: String,
    pub fonction: String,
    pub email: String,
    pub telephone: String,
    pub est_tuteur: bool,
    pub est_signataire: bool,
    pub est_rh: bool,
}

pub fn corps_contact(
    version: Option<i32>,
    s: &SaisieContact,
) -> Result<ContactStageBody, &'static str> {
    let obligatoire = |t: &str, max: usize| {
        let t = t.trim();
        (!t.is_empty() && t.chars().count() <= max).then(|| t.to_string())
    };
    if !court(&s.fonction, 120) {
        return Err("La fonction est trop longue (120 caractères).");
    }
    let email = vide_en_none(&s.email);
    if email.as_deref().is_some_and(|e| !courriel_plausible(e)) {
        return Err("Cette adresse électronique n'est pas valide.");
    }
    let telephone = vide_en_none(&s.telephone);
    if telephone
        .as_deref()
        .is_some_and(|t| t.chars().count() < 3 || t.chars().count() > 30)
    {
        return Err("Ce numéro de téléphone n'est pas valide.");
    }
    if s.est_signataire && email.is_none() {
        return Err("Un signataire a besoin d'une adresse électronique.");
    }
    Ok(ContactStageBody {
        version,
        nom: obligatoire(&s.nom, 80).ok_or("Indiquez le nom (80 caractères au plus).")?,
        prenom: obligatoire(&s.prenom, 80).ok_or("Indiquez le prénom (80 caractères au plus).")?,
        fonction: vide_en_none(&s.fonction),
        email,
        telephone,
        est_tuteur: s.est_tuteur,
        est_signataire: s.est_signataire,
        est_rh: s.est_rh,
    })
}

/// Rôles d'un contact en mots simples.
pub fn roles_contact(tuteur: bool, signataire: bool, rh: bool) -> Vec<&'static str> {
    let mut v = Vec::new();
    if tuteur {
        v.push("Tuteur");
    }
    if signataire {
        v.push("Signataire");
    }
    if rh {
        v.push("Ressources humaines");
    }
    v
}

// ─────────────────────────────── Réglages ───────────────────────────────

/// Saisie des paramètres de l'établissement (S-3901 à S-3914).
#[derive(Clone, Debug)]
pub struct SaisieParametres {
    pub assureur: String,
    pub contrat: String,
    pub deliberation_ref: String,
    pub deliberation_le: String,
    pub max_referent: String,
    pub max_organisme: String,
    pub relance_auto: bool,
    pub relance_ouverture: String,
    pub relance_sans_lieu: String,
    pub conservation: String,
    pub etablissement_signe_en_dernier: bool,
    pub accord_titulaires: String,
    pub stage_famille: String,
}

impl SaisieParametres {
    /// Valeurs lues du serveur, prêtes à éditer.
    pub fn depuis(p: &ParametresStageDto) -> Self {
        Self {
            assureur: p.assureur_nom.clone().unwrap_or_default(),
            contrat: p.assurance_contrat.clone().unwrap_or_default(),
            deliberation_ref: p.deliberation_ref.clone().unwrap_or_default(),
            deliberation_le: p
                .deliberation_le
                .map(|d| d.format("%Y-%m-%d").to_string())
                .unwrap_or_default(),
            max_referent: p
                .max_stagiaires_referent
                .map(|n| n.to_string())
                .unwrap_or_default(),
            max_organisme: p
                .max_stagiaires_organisme
                .map(|n| n.to_string())
                .unwrap_or_default(),
            relance_auto: p.relance_auto,
            relance_ouverture: p.relance_ouverture_j.to_string(),
            relance_sans_lieu: p.relance_sans_lieu_j.to_string(),
            conservation: p.conservation_contacts_annees.to_string(),
            etablissement_signe_en_dernier: p.etablissement_signe_en_dernier,
            accord_titulaires: p.accord_titulaires.clone(),
            stage_famille: p.stage_famille.clone(),
        }
    }
}

fn entier(texte: &str, min: i16, max: i16, message: &'static str) -> Result<i16, &'static str> {
    let t = texte.trim();
    if t.is_empty() || !t.chars().all(|c| c.is_ascii_digit()) || t.len() > 5 {
        return Err(message);
    }
    let v: i16 = t.parse().map_err(|_| message)?;
    if (min..=max).contains(&v) {
        Ok(v)
    } else {
        Err(message)
    }
}

fn quota(texte: &str) -> Result<Option<i16>, &'static str> {
    if texte.trim().is_empty() {
        return Ok(None);
    }
    entier(
        texte,
        1,
        200,
        "Un quota va de 1 à 200 stagiaires (vide : pas de limite).",
    )
    .map(Some)
}

/// Corps des paramètres : les deux champs de l'assurance ou aucun ; la délibération (référence et date) ou aucune ;
/// un quota vide efface la limite. Le serveur borne de la même façon.
pub fn corps_parametres(
    version: i32,
    s: &SaisieParametres,
) -> Result<ModifierParametresStageBody, &'static str> {
    let (assureur, contrat) = (s.assureur.trim(), s.contrat.trim());
    let assurance = match (assureur.is_empty(), contrat.is_empty()) {
        (true, true) => None,
        (false, false) if court(assureur, 200) && court(contrat, 100) => Some(AssuranceBody {
            assureur_nom: assureur.to_string(),
            contrat: contrat.to_string(),
        }),
        _ => {
            return Err("L'assurance se renseigne en entier : l'assureur et le numéro de contrat.")
        }
    };
    let deliberation = match (
        s.deliberation_ref.trim().is_empty(),
        s.deliberation_le.trim().is_empty(),
    ) {
        (true, true) => None,
        (false, false) => {
            if !court(&s.deliberation_ref, 200) {
                return Err("La référence de la délibération est trop longue.");
            }
            let le = date(&s.deliberation_le).ok_or("Indiquez la date de la délibération.")?;
            Some(DeliberationBody {
                reference: s.deliberation_ref.trim().to_string(),
                date: le,
            })
        }
        _ => return Err("La délibération se renseigne en entier : la référence et la date."),
    };
    if !ACCORDS_TITULAIRES
        .iter()
        .any(|(c, _)| *c == s.accord_titulaires)
    {
        return Err("Choisissez l'accord des titulaires.");
    }
    if !STAGES_FAMILLE.iter().any(|(c, _)| *c == s.stage_famille) {
        return Err("Choisissez la règle des stages chez un proche.");
    }
    Ok(ModifierParametresStageBody {
        version: (version > 0).then_some(version),
        assurance: Some(assurance),
        deliberation: Some(deliberation),
        max_stagiaires_referent: Some(quota(&s.max_referent)?),
        max_stagiaires_organisme: Some(quota(&s.max_organisme)?),
        relance_auto: Some(s.relance_auto),
        relance_ouverture_j: Some(entier(
            &s.relance_ouverture,
            15,
            90,
            "La relance d'ouverture va de 15 à 90 jours.",
        )?),
        relance_sans_lieu_j: Some(entier(
            &s.relance_sans_lieu,
            7,
            90,
            "La relance « sans lieu » va de 7 à 90 jours.",
        )?),
        conservation_contacts_annees: Some(entier(
            &s.conservation,
            1,
            5,
            "La conservation des contacts va de 1 à 5 ans.",
        )?),
        etablissement_signe_en_dernier: Some(s.etablissement_signe_en_dernier),
        accord_titulaires: Some(s.accord_titulaires.clone()),
        stage_famille: Some(s.stage_famille.clone()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn periode() -> SaisiePeriode {
        SaisiePeriode {
            annee_id: Some(id(1)),
            dispositif: "sequence_observation".into(),
            libelle: " Stage de 3e ".into(),
            du: "2026-12-07".into(),
            au: "2026-12-11".into(),
            individuelle: false,
            motif: String::new(),
            classes: vec![id(10), id(10), id(11)],
            eleves: vec![],
        }
    }

    #[test]
    fn etats_et_gestes_de_la_periode() {
        assert!(peut_publier("prevue") && !peut_publier("publiee") && !peut_publier("close"));
        assert!(peut_fermer("prevue") && peut_fermer("publiee") && !peut_fermer("close"));
        assert!(!peut_modifier_periode("close"));
        assert_eq!(libelle_etat_periode("publiee"), "Publiée");
        assert_eq!(libelle_etat_periode("autre"), "autre");
        assert_eq!(libelle_type_periode("individuelle"), "Individuelle");
    }

    #[test]
    fn periode_collective_dedoublonne_les_classes() {
        let c = corps_periode(&periode()).unwrap();
        assert_eq!(c.libelle, "Stage de 3e");
        assert_eq!(c.publics.len(), 2);
        assert!(c
            .publics
            .iter()
            .all(|p| p.classe_id.is_some() && p.eleve_id.is_none()));
        assert!(!c.individuelle && c.motif.is_none());
    }

    #[test]
    fn periode_refusee_avant_l_envoi() {
        let mut p = periode();
        p.classes.clear();
        assert!(corps_periode(&p).is_err());
        let mut p = periode();
        p.au = "2026-12-01".into();
        assert!(corps_periode(&p).is_err());
        let mut p = periode();
        p.libelle = "  ".into();
        assert!(corps_periode(&p).is_err());
        let mut p = periode();
        p.annee_id = None;
        assert!(corps_periode(&p).is_err());
        let mut p = periode();
        p.du = "bientôt".into();
        assert!(corps_periode(&p).is_err());
    }

    #[test]
    fn periode_individuelle_exige_motif_et_eleves() {
        let mut p = periode();
        p.individuelle = true;
        p.eleves = vec![id(20), id(20)];
        assert_eq!(
            corps_periode(&p),
            Err("Une période individuelle exige un motif.")
        );
        p.motif = " Parcours adapté ".into();
        let c = corps_periode(&p).unwrap();
        assert_eq!(c.publics.len(), 1);
        assert!(c.publics[0].eleve_id.is_some() && c.publics[0].classe_id.is_none());
        assert_eq!(c.motif.as_deref(), Some("Parcours adapté"));
        p.eleves.clear();
        assert!(corps_periode(&p).is_err());
    }

    #[test]
    fn modifier_renvoie_les_publics_lus() {
        let lus = vec![PublicPeriodeDto {
            classe_id: Some(id(5)),
            groupe_id: None,
            eleve_id: None,
        }];
        let c = corps_modifier_periode(4, &periode(), &lus).unwrap();
        assert_eq!((c.version, c.publics.clone()), (4, lus));
    }

    #[test]
    fn publics_en_mots() {
        let classes = vec![(id(1), "3e A".to_string())];
        let p = vec![
            PublicPeriodeDto {
                classe_id: Some(id(1)),
                groupe_id: None,
                eleve_id: None,
            },
            PublicPeriodeDto {
                classe_id: None,
                groupe_id: Some(id(2)),
                eleve_id: None,
            },
            PublicPeriodeDto {
                classe_id: None,
                groupe_id: None,
                eleve_id: Some(id(3)),
            },
            PublicPeriodeDto {
                classe_id: None,
                groupe_id: None,
                eleve_id: Some(id(4)),
            },
        ];
        assert_eq!(phrase_publics(&p, &classes), "3e A · 1 groupe · 2 élèves");
        assert_eq!(phrase_publics(&[], &classes), "Aucun public");
    }

    #[test]
    fn carnet_filtre_sur_le_nom_ou_le_siret() {
        struct L {
            nom: &'static str,
            siret: Option<&'static str>,
        }
        fn nom(l: &L) -> &str {
            l.nom
        }
        fn siret(l: &L) -> Option<&str> {
            l.siret
        }
        let l = vec![
            L {
                nom: "Boulangerie Martin",
                siret: Some("12345678901234"),
            },
            L {
                nom: "Garage Dupont",
                siret: None,
            },
        ];
        assert_eq!(filtre_carnet(&l, "", nom, siret).len(), 2);
        assert_eq!(filtre_carnet(&l, "MARTIN", nom, siret).len(), 1);
        assert_eq!(filtre_carnet(&l, "1234 5678", nom, siret).len(), 1);
        assert_eq!(filtre_carnet(&l, "zzz", nom, siret).len(), 0);
    }

    #[test]
    fn creation_d_organisme() {
        let c = corps_creer_organisme(" Boulangerie Martin ", "123 456 789 01234", "1 rue du Four")
            .unwrap();
        assert_eq!(c.siret.as_deref(), Some("12345678901234"));
        assert!(corps_creer_organisme("", "", "").is_err());
        assert!(corps_creer_organisme("X", "1234", "").is_err());
        assert_eq!(corps_creer_organisme("X", "", "").unwrap().siret, None);
        assert!(corps_creer_organisme(&"x".repeat(201), "", "").is_err());
    }

    #[test]
    fn etat_d_organisme() {
        assert!(corps_etat_organisme(1, "deconseille", "", "").is_err());
        let ok = corps_etat_organisme(1, "deconseille", "securite", " trop court ").unwrap();
        assert_eq!(
            (ok.motif_code.as_deref(), ok.motif_texte.as_deref()),
            (Some("securite"), Some("trop court"))
        );
        // « actif » efface le motif, comme le serveur.
        let actif = corps_etat_organisme(2, "actif", "securite", "ancien").unwrap();
        assert_eq!((actif.motif_code, actif.motif_texte), (None, None));
        assert!(corps_etat_organisme(1, "banni", "", "").is_err());
        assert!(corps_etat_organisme(1, "ferme", "inconnu", "").is_err());
        assert!(corps_etat_organisme(1, "ferme", "", &"x".repeat(301)).is_err());
        assert!(est_a_eviter("interdit") && est_a_eviter("deconseille") && !est_a_eviter("actif"));
    }

    #[test]
    fn modification_d_organisme_efface_les_champs_vides() {
        let s = SaisieOrganisme {
            type_organisme: "entreprise".into(),
            enseigne: String::new(),
            adresse: " 1 rue du Four ".into(),
            code_postal: "76000".into(),
            commune: String::new(),
            pays: "fr".into(),
        };
        let c = corps_modifier_organisme(3, &s).unwrap();
        assert_eq!(c.enseigne, Some(None));
        assert_eq!(c.commune, Some(None));
        assert_eq!(c.pays.as_deref(), Some("FR"));
        assert_eq!(c.adresse.as_deref(), Some("1 rue du Four"));
        let mut mauvais = s.clone();
        mauvais.pays = "FRA".into();
        assert!(corps_modifier_organisme(3, &mauvais).is_err());
        mauvais = s.clone();
        mauvais.type_organisme = "secte".into();
        assert!(corps_modifier_organisme(3, &mauvais).is_err());
    }

    #[test]
    fn site_et_contact() {
        let s = corps_site(None, " Atelier ", "2 rue", "", "76000", "Rouen", "").unwrap();
        assert_eq!(s.pays.as_deref(), Some("FR"));
        assert!(corps_site(None, "", "2 rue", "", "76000", "Rouen", "FR").is_err());
        assert!(corps_site(None, "A", "2 rue", "", "76000", "Rouen", "FRA").is_err());

        let mut c = SaisieContact {
            nom: "Durand".into(),
            prenom: "Alex".into(),
            fonction: String::new(),
            email: String::new(),
            telephone: String::new(),
            est_tuteur: true,
            est_signataire: true,
            est_rh: false,
        };
        assert_eq!(
            corps_contact(None, &c),
            Err("Un signataire a besoin d'une adresse électronique.")
        );
        c.email = "alex@exemple.fr".into();
        assert!(corps_contact(None, &c).is_ok());
        c.email = "alex@exemple".into();
        assert!(corps_contact(None, &c).is_err());
        c.email = "alex@exemple.fr".into();
        c.telephone = "12".into();
        assert!(corps_contact(None, &c).is_err());
        assert_eq!(
            roles_contact(true, false, true),
            ["Tuteur", "Ressources humaines"]
        );
    }

    fn param() -> SaisieParametres {
        SaisieParametres {
            assureur: String::new(),
            contrat: String::new(),
            deliberation_ref: String::new(),
            deliberation_le: String::new(),
            max_referent: String::new(),
            max_organisme: "4".into(),
            relance_auto: true,
            relance_ouverture: "30".into(),
            relance_sans_lieu: "14".into(),
            conservation: "3".into(),
            etablissement_signe_en_dernier: true,
            accord_titulaires: "un".into(),
            stage_famille: "autorise_avec_alerte".into(),
        }
    }

    #[test]
    fn parametres_bornes_comme_le_serveur() {
        let c = corps_parametres(0, &param()).unwrap();
        assert_eq!(c.version, None, "première écriture : pas de version");
        assert_eq!(c.assurance, Some(None));
        assert_eq!(c.max_stagiaires_referent, Some(None));
        assert_eq!(c.max_stagiaires_organisme, Some(Some(4)));
        assert_eq!(corps_parametres(5, &param()).unwrap().version, Some(5));
        for (mutation, nom) in [
            (
                Box::new(|p: &mut SaisieParametres| p.relance_ouverture = "14".into())
                    as Box<dyn Fn(&mut SaisieParametres)>,
                "relance 14",
            ),
            (
                Box::new(|p| p.relance_ouverture = "91".into()),
                "relance 91",
            ),
            (
                Box::new(|p| p.relance_sans_lieu = "6".into()),
                "sans lieu 6",
            ),
            (Box::new(|p| p.conservation = "6".into()), "conservation 6"),
            (Box::new(|p| p.conservation = "0".into()), "conservation 0"),
            (Box::new(|p| p.max_referent = "201".into()), "quota 201"),
            (Box::new(|p| p.max_referent = "0".into()), "quota 0"),
            (Box::new(|p| p.accord_titulaires = "deux".into()), "accord"),
            (Box::new(|p| p.stage_famille = "oui".into()), "famille"),
            (
                Box::new(|p| p.assureur = "MAIF".into()),
                "assurance à moitié",
            ),
            (
                Box::new(|p| p.deliberation_ref = "CA 12".into()),
                "délibération à moitié",
            ),
        ] {
            let mut p = param();
            mutation(&mut p);
            assert!(corps_parametres(1, &p).is_err(), "{nom}");
        }
        let mut p = param();
        p.assureur = "MAIF".into();
        p.contrat = "C-42".into();
        p.deliberation_ref = "CA 12".into();
        p.deliberation_le = "2026-06-01".into();
        let c = corps_parametres(1, &p).unwrap();
        assert_eq!(c.assurance.unwrap().unwrap().contrat, "C-42");
        assert_eq!(c.deliberation.unwrap().unwrap().reference, "CA 12");
    }
}
