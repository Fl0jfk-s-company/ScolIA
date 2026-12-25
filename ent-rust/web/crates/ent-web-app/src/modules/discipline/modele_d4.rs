//! Logique d'écran pure de l'exécution des sanctions et de l'accueil (sans Leptos ni réseau), testée en natif.
//!
//! Aucune règle métier ici : les droits (`discipline.execution.suivre`, `discipline.eleves.remettre`), le calcul des
//! jours d'exclusion, les états attendus, le sursis, l'accord requis hors temps scolaire et les refus sont décidés par
//! le serveur (`ent-discipline`, `ent-db`). L'écran prépare les corps, dit les états en mots simples et refuse
//! seulement ce que le serveur refuserait de toute façon. **Aucun motif** n'est affiché dans les états attendus ni
//! dans la liste du jour (R-DS41).

use chrono::{NaiveDate, NaiveTime};
use ent_types::discipline_d4::{
    AffectationAccueilBody, GesteResponsabilisationBody, GesteSuspensionBody, IssueAlternativeBody,
    PointageAccueilBody, PrevoirResponsabilisationBody, RemiseEleveBody, RevocationBody,
    SeanceAccueilBody, StructureBody, SuspensionBody,
};
use ent_types::dossier::ResponsableDto;
use uuid::Uuid;

use super::modele_d3::{date_optionnelle, nombre_optionnel};

pub const NATURES_STRUCTURE: &[(&str, &str)] = &[
    (
        "etablissement_scolaire",
        "Établissement d'enseignement scolaire",
    ),
    ("association", "Association"),
    ("collectivite", "Collectivité territoriale"),
    ("groupement_public", "Groupement public"),
    ("administration_etat", "Administration de l'État"),
];

/// Issues qu'on enregistre pour une mesure alternative (« proposée » est l'état de départ).
pub const ISSUES_ALTERNATIVE: &[(&str, &str)] = &[
    ("acceptee", "Acceptée, engagement signé"),
    ("refusee", "Refusée"),
    ("respectee", "Respectée"),
    ("non_respectee", "Non respectée"),
];

pub const QUALITES_SUSPENDU: &[(&str, &str)] = &[("eleve", "Élève"), ("parent", "Parent")];

pub const MOTIFS_SUSPENSION: &[(&str, &str)] = &[
    (
        "menaces",
        "Menaces envers un membre de la communauté éducative",
    ),
    ("violences", "Violences"),
    ("trouble_grave", "Trouble grave au fonctionnement"),
];

pub const MOTIFS_REMISE: &[(&str, &str)] = &[
    ("mesure_conservatoire", "Mesure conservatoire"),
    ("exclusion", "Exclusion"),
    ("suspension_acces", "Suspension de l'accès"),
];

/// Choix « il part seul » (le serveur ne l'admet que pour un élève majeur).
pub const PART_SEUL: &str = "seul";

pub const GESTES_RESPONSABILISATION: &[(&str, &str)] = &[
    ("accord", "Accord recueilli"),
    ("convention", "Convention signée"),
    ("commencer", "Commencer la mesure"),
    ("heures", "Saisir des heures réalisées"),
    ("attestation", "Attestation reçue"),
    ("realisee", "Mesure réalisée"),
    ("non_realisee", "Mesure non réalisée"),
];

fn trouver(liste: &[(&str, &str)], code: &str) -> String {
    liste
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| (*l).to_string())
        .unwrap_or_else(|| code.to_string())
}

pub fn libelle_nature_structure(code: &str) -> String {
    trouver(NATURES_STRUCTURE, code)
}

pub fn libelle_issue(code: &str) -> String {
    match code {
        "proposee" => "Proposée".to_string(),
        autre => trouver(ISSUES_ALTERNATIVE, autre),
    }
}

pub fn libelle_motif_suspension(code: &str) -> String {
    trouver(MOTIFS_SUSPENSION, code)
}

pub fn libelle_etat_attendu(code: &str) -> String {
    match code {
        "exclu_etablissement" => "Exclu de l'établissement",
        "exclu_classe" => "Accueilli hors de la classe",
        "exclu_service" => "Exclu d'un service annexe",
        "mesure_conservatoire" => "Accès interdit (mesure conservatoire)",
        "acces_suspendu" => "Accès suspendu",
        autre => return autre.to_string(),
    }
    .to_string()
}

pub fn libelle_etat_responsabilisation(code: &str) -> String {
    match code {
        "prevue" => "Prévue",
        "en_cours" => "En cours",
        "realisee" => "Réalisée",
        "non_realisee" => "Non réalisée",
        "annulee" => "Annulée",
        autre => return autre.to_string(),
    }
    .to_string()
}

/// Ton d'un état de mesure : `ok`, `info`, `avertissement` ou `neutre`.
pub fn ton_etat_responsabilisation(code: &str) -> &'static str {
    match code {
        "realisee" => "ok",
        "en_cours" => "info",
        "prevue" | "non_realisee" => "avertissement",
        _ => "neutre",
    }
}

pub fn libelle_etat_sanction(code: &str) -> String {
    match code {
        "prononcee" => "Prononcée",
        "notifiee" => "Notifiée",
        "annulee" => "Annulée",
        "effacee" => "Effacée",
        autre => return autre.to_string(),
    }
    .to_string()
}

pub fn libelle_origine_jour(code: &str) -> String {
    match code {
        "decision" => "Décision",
        "reprogrammation" => "Reprogrammé",
        "revocation" => "Sursis révoqué",
        autre => return autre.to_string(),
    }
    .to_string()
}

/// Les gestes qui n'ont de sens qu'à un état donné (le serveur refuse les autres) ; sans état connu, tous.
pub fn gestes_proposes(etat: &str) -> Vec<(&'static str, &'static str)> {
    let admis: &[&str] = match etat {
        "prevue" => &["accord", "convention", "commencer", "non_realisee"],
        "en_cours" => &["heures", "attestation", "realisee", "non_realisee"],
        "realisee" | "non_realisee" | "annulee" => &[],
        _ => &[],
    };
    GESTES_RESPONSABILISATION
        .iter()
        .filter(|(c, _)| admis.contains(c))
        .copied()
        .collect()
}

fn texte(brut: &str) -> Option<String> {
    let t = brut.trim();
    (!t.is_empty()).then(|| t.to_string())
}

fn uuid_optionnel(brut: &str) -> Result<Option<Uuid>, &'static str> {
    let t = brut.trim();
    if t.is_empty() {
        return Ok(None);
    }
    Uuid::parse_str(t)
        .map(Some)
        .map_err(|_| "Identifiant invalide.")
}

fn date_requise(brut: &str, nom: &'static str) -> Result<NaiveDate, String> {
    date_optionnelle(brut)
        .map_err(|_| format!("{nom} : date invalide."))?
        .ok_or_else(|| format!("{nom} : date obligatoire."))
}

pub fn corps_structure(nom: &str, nature: &str, contact: &str) -> Result<StructureBody, String> {
    if nom.trim().is_empty() {
        return Err("Le nom de la structure est obligatoire.".to_string());
    }
    if !NATURES_STRUCTURE.iter().any(|(c, _)| *c == nature) {
        return Err("Choisissez la nature de la structure.".to_string());
    }
    Ok(StructureBody {
        nom: nom.trim().to_string(),
        nature: nature.to_string(),
        contact_professionnel: texte(contact),
    })
}

/// Champs saisis d'une mesure de responsabilisation.
#[derive(Debug, Clone, Default)]
pub struct SaisieResponsabilisation {
    pub structure: String,
    pub activite: String,
    pub lieu: String,
    pub hors_temps_scolaire: bool,
    pub heures: String,
    pub debut: String,
    pub fin: String,
}

pub fn corps_responsabilisation(
    s: &SaisieResponsabilisation,
) -> Result<PrevoirResponsabilisationBody, String> {
    if s.activite.trim().is_empty() {
        return Err("L'activité est obligatoire.".to_string());
    }
    let (debut, fin) = (
        date_requise(&s.debut, "Début")?,
        date_requise(&s.fin, "Fin")?,
    );
    if fin < debut {
        return Err("La fin ne peut pas précéder le début.".to_string());
    }
    Ok(PrevoirResponsabilisationBody {
        structure_id: uuid_optionnel(&s.structure).map_err(str::to_string)?,
        activite: s.activite.trim().to_string(),
        lieu: texte(&s.lieu),
        referent_user_id: None,
        hors_temps_scolaire: s.hors_temps_scolaire,
        heures_prevues: nombre_optionnel(&s.heures).map_err(str::to_string)?,
        debut,
        fin,
    })
}

/// Geste sur une mesure : seuls les champs utiles au geste sont envoyés.
pub fn corps_geste(
    geste: &str,
    le: &str,
    jour: &str,
    heures: &str,
    motif: &str,
) -> Result<GesteResponsabilisationBody, String> {
    let vide = || GesteResponsabilisationBody {
        geste: geste.to_string(),
        le: None,
        jour: None,
        heures: None,
        motif: None,
    };
    match geste {
        "accord" | "convention" | "attestation" => Ok(GesteResponsabilisationBody {
            le: Some(date_requise(le, "Date")?),
            ..vide()
        }),
        "heures" => Ok(GesteResponsabilisationBody {
            jour: Some(date_requise(jour, "Jour")?),
            heures: Some(
                nombre_optionnel(heures)
                    .map_err(str::to_string)?
                    .ok_or_else(|| "Le nombre d'heures est obligatoire.".to_string())?,
            ),
            ..vide()
        }),
        "non_realisee" => Ok(GesteResponsabilisationBody {
            motif: Some(texte(motif).ok_or_else(|| "Le motif est obligatoire.".to_string())?),
            ..vide()
        }),
        "commencer" | "realisee" => Ok(vide()),
        _ => Err("Choisissez le geste.".to_string()),
    }
}

pub fn corps_issue(
    issue: &str,
    engagement: &str,
    motif: &str,
    debut: &str,
) -> Result<IssueAlternativeBody, String> {
    if !ISSUES_ALTERNATIVE.iter().any(|(c, _)| *c == issue) {
        return Err("Choisissez l'issue.".to_string());
    }
    Ok(IssueAlternativeBody {
        issue: issue.to_string(),
        engagement_signe_le: date_optionnelle(engagement)
            .map_err(|_| "Date d'engagement invalide.")?,
        motif: texte(motif),
        debut: date_optionnelle(debut).map_err(|_| "Date de début invalide.")?,
    })
}

pub fn corps_revocation(
    procedure: Uuid,
    nouvelle_sanction: &str,
    niveau: &str,
    motivation: &str,
    debut: &str,
) -> Result<RevocationBody, String> {
    if niveau.is_empty() {
        return Err("Choisissez le niveau des nouveaux faits.".to_string());
    }
    if motivation.trim().is_empty() {
        return Err("La motivation est obligatoire.".to_string());
    }
    Ok(RevocationBody {
        procedure_id: procedure,
        nouvelle_sanction_id: uuid_optionnel(nouvelle_sanction).map_err(str::to_string)?,
        niveau_nouveaux_faits: niveau.to_string(),
        motivation: motivation.trim().to_string(),
        debut: date_optionnelle(debut).map_err(|_| "Date de début invalide.")?,
    })
}

pub fn corps_suspension(
    qualite: &str,
    eleve: Uuid,
    parent: &str,
    debut: &str,
    fin: &str,
    motif: &str,
    saisine: &str,
) -> Result<SuspensionBody, String> {
    if !QUALITES_SUSPENDU.iter().any(|(c, _)| *c == qualite) {
        return Err("Choisissez qui est suspendu.".to_string());
    }
    if !MOTIFS_SUSPENSION.iter().any(|(c, _)| *c == motif) {
        return Err("Choisissez le motif.".to_string());
    }
    let (debut, fin) = (date_requise(debut, "Début")?, date_requise(fin, "Fin")?);
    if fin < debut {
        return Err("La fin ne peut pas précéder le début.".to_string());
    }
    let personne_id = if qualite == "parent" {
        Some(Uuid::parse_str(parent.trim()).map_err(|_| "Choisissez le parent.".to_string())?)
    } else {
        None
    };
    Ok(SuspensionBody {
        qualite: qualite.to_string(),
        eleve_id: eleve,
        personne_id,
        debut,
        fin,
        motif: motif.to_string(),
        saisine_dasen_le: date_optionnelle(saisine).map_err(|_| "Date de saisine invalide.")?,
    })
}

pub fn corps_geste_suspension(saisine: &str, lever: bool) -> Result<GesteSuspensionBody, String> {
    let s = date_optionnelle(saisine).map_err(|_| "Date de saisine invalide.".to_string())?;
    if s.is_none() && !lever {
        return Err("Indiquez la date de saisine du DASEN ou levez la suspension.".to_string());
    }
    Ok(GesteSuspensionBody {
        saisine_dasen_le: s,
        lever,
    })
}

fn heure(brut: &str, nom: &str) -> Result<NaiveTime, String> {
    let t = brut.trim();
    NaiveTime::parse_from_str(t, "%H:%M")
        .or_else(|_| NaiveTime::parse_from_str(t, "%H:%M:%S"))
        .map_err(|_| format!("{nom} : heure invalide."))
}

pub fn corps_seance_accueil(
    jour: &str,
    debut: &str,
    fin: &str,
    lieu: &str,
    capacite: &str,
) -> Result<SeanceAccueilBody, String> {
    let (h1, h2) = (heure(debut, "Début")?, heure(fin, "Fin")?);
    if h2 <= h1 {
        return Err("La fin doit suivre le début.".to_string());
    }
    let capacite = nombre_optionnel(capacite)
        .map_err(str::to_string)?
        .filter(|c| *c > 0)
        .ok_or_else(|| "La capacité doit être un nombre positif.".to_string())?;
    Ok(SeanceAccueilBody {
        jour: date_requise(jour, "Jour")?,
        heure_debut: h1,
        heure_fin: h2,
        salle_id: None,
        lieu_texte: texte(lieu),
        surveillant_user_id: None,
        capacite,
    })
}

pub fn corps_affectation(
    sanction: &str,
    travail_prevu: bool,
) -> Result<AffectationAccueilBody, String> {
    Ok(AffectationAccueilBody {
        sanction_id: Uuid::parse_str(sanction.trim())
            .map_err(|_| "Indiquez l'identifiant de la sanction.".to_string())?,
        travail_prevu,
    })
}

pub fn corps_pointage(presence: &str) -> Result<PointageAccueilBody, String> {
    match presence {
        "present" | "absent" => Ok(PointageAccueilBody {
            presence: presence.to_string(),
        }),
        _ => Err("Pointage inconnu.".to_string()),
    }
}

pub fn corps_remise_eleve(
    eleve: Uuid,
    motif: &str,
    personne: &str,
) -> Result<RemiseEleveBody, String> {
    if !MOTIFS_REMISE.iter().any(|(c, _)| *c == motif) {
        return Err("Choisissez le motif de la remise.".to_string());
    }
    let personne_id =
        match personne.trim() {
            "" => return Err(
                "Choisissez à qui l'élève est remis, ou indiquez qu'il est majeur et part seul."
                    .to_string(),
            ),
            PART_SEUL => None,
            autre => uuid_optionnel(autre).map_err(str::to_string)?,
        };
    Ok(RemiseEleveBody {
        eleve_id: eleve,
        motif: motif.to_string(),
        personne_id,
        sortie_id: None,
    })
}

/// Liste de « à qui » : départ seul d'un majeur, puis titulaires et personnes autorisées, sans doublon.
pub fn options_remise(
    titulaires: Vec<(String, String)>,
    autorisees: Vec<(String, String)>,
) -> Vec<(String, String)> {
    let mut v = vec![
        (String::new(), "Choisir…".to_string()),
        (
            PART_SEUL.to_string(),
            "Personne : l'élève est majeur et part seul".to_string(),
        ),
    ];
    for (id, libelle) in titulaires.into_iter().chain(autorisees) {
        if !v.iter().any(|(i, _)| *i == id) {
            v.push((id, libelle));
        }
    }
    v
}

/// Parents suspendables : les responsables au lien actif, sans doublon.
pub fn options_parents(responsables: &[ResponsableDto]) -> Vec<(String, String)> {
    let mut v = vec![(String::new(), "Choisir…".to_string())];
    for r in responsables.iter().filter(|r| r.actif) {
        let id = r.personne.id.to_string();
        if v.iter().any(|(i, _)| *i == id) {
            continue;
        }
        let nom = format!(
            "{} {}",
            r.personne.prenom.clone().unwrap_or_default(),
            r.personne.nom
        );
        v.push((id, format!("{} ({})", nom.trim(), r.lien)));
    }
    v
}

/// Issues que le serveur accepte depuis l'issue actuelle ; « non respectée » est une décision de la direction.
pub fn issues_possibles(actuelle: &str, direction: bool) -> Vec<(&'static str, &'static str)> {
    ISSUES_ALTERNATIVE
        .iter()
        .filter(|(c, _)| match actuelle {
            "proposee" => matches!(*c, "acceptee" | "refusee"),
            "acceptee" => *c == "respectee" || (*c == "non_respectee" && direction),
            _ => false,
        })
        .copied()
        .collect()
}

/// Places restantes d'une séance d'accueil (information : le serveur refuse un dépassement).
pub fn places_restantes(capacite: i16, accueillis: i64) -> i64 {
    (i64::from(capacite) - accueillis).max(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn libelles_en_mots_et_codes_inconnus_conserves() {
        assert_eq!(
            libelle_etat_attendu("exclu_classe"),
            "Accueilli hors de la classe"
        );
        assert_eq!(libelle_etat_attendu("autre"), "autre");
        assert_eq!(libelle_issue("proposee"), "Proposée");
        assert_eq!(libelle_issue("non_respectee"), "Non respectée");
        assert_eq!(ton_etat_responsabilisation("realisee"), "ok");
        assert_eq!(ton_etat_responsabilisation("prevue"), "avertissement");
    }

    #[test]
    fn gestes_selon_l_etat_de_la_mesure() {
        let codes = |e| {
            gestes_proposes(e)
                .into_iter()
                .map(|(c, _)| c)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            codes("prevue"),
            ["accord", "convention", "commencer", "non_realisee"]
        );
        assert_eq!(
            codes("en_cours"),
            ["heures", "attestation", "realisee", "non_realisee"]
        );
        assert!(codes("realisee").is_empty());
    }

    #[test]
    fn geste_envoie_seulement_les_champs_utiles() {
        let g = corps_geste("accord", "2026-12-07", "2026-01-01", "9", "x").unwrap();
        assert_eq!(g.le, NaiveDate::from_ymd_opt(2026, 12, 7));
        assert!(g.jour.is_none() && g.heures.is_none() && g.motif.is_none());
        assert!(corps_geste("accord", "", "", "", "").is_err());
        let h = corps_geste("heures", "", "2026-12-08", "2", "").unwrap();
        assert_eq!((h.heures, h.le), (Some(2), None));
        assert!(corps_geste("heures", "", "2026-12-08", "", "").is_err());
        assert!(corps_geste("non_realisee", "", "", "", "  ").is_err());
        assert_eq!(
            corps_geste("non_realisee", "", "", "", "Absent")
                .unwrap()
                .motif
                .as_deref(),
            Some("Absent")
        );
        assert!(corps_geste("commencer", "", "", "", "").is_ok());
        assert!(corps_geste("effacer", "", "", "", "").is_err());
    }

    #[test]
    fn responsabilisation_valide() {
        let mut s = SaisieResponsabilisation {
            activite: " Aide au CDI ".into(),
            debut: "2026-12-08".into(),
            fin: "2026-12-10".into(),
            heures: "4".into(),
            ..Default::default()
        };
        let b = corps_responsabilisation(&s).unwrap();
        assert_eq!(
            (b.activite.as_str(), b.heures_prevues),
            ("Aide au CDI", Some(4))
        );
        assert!(b.structure_id.is_none());
        s.fin = "2026-12-01".into();
        assert!(corps_responsabilisation(&s).is_err());
        s.fin = "2026-12-10".into();
        s.activite = " ".into();
        assert!(corps_responsabilisation(&s).is_err());
    }

    #[test]
    fn suspension_et_gestes() {
        let e = Uuid::nil();
        assert!(
            corps_suspension("eleve", e, "", "2026-12-08", "2026-12-12", "menaces", "").is_ok()
        );
        assert!(
            corps_suspension("autre", e, "", "2026-12-08", "2026-12-12", "menaces", "").is_err()
        );
        assert!(
            corps_suspension("eleve", e, "", "2026-12-12", "2026-12-08", "menaces", "").is_err()
        );
        assert!(corps_suspension("eleve", e, "", "2026-12-08", "2026-12-12", "libre", "").is_err());
        // Un parent est désigné, jamais suspendu à vide.
        assert!(
            corps_suspension("parent", e, "", "2026-12-08", "2026-12-12", "menaces", "").is_err()
        );
        let p = Uuid::from_u128(9);
        let b = corps_suspension(
            "parent",
            e,
            &p.to_string(),
            "2026-12-08",
            "2026-12-12",
            "menaces",
            "",
        )
        .unwrap();
        assert_eq!(b.personne_id, Some(p));
        assert!(corps_geste_suspension("", false).is_err());
        assert!(corps_geste_suspension("", true).is_ok());
        assert!(corps_geste_suspension("2026-12-09", false).is_ok());
    }

    #[test]
    fn revocation_motivee() {
        let p = Uuid::nil();
        assert!(corps_revocation(p, "", "", "Nouveaux faits", "").is_err());
        assert!(corps_revocation(p, "", "blame", " ", "").is_err());
        assert!(corps_revocation(p, "pas-un-uuid", "blame", "Faits", "").is_err());
        assert!(corps_revocation(p, "", "blame", "Faits", "")
            .unwrap()
            .nouvelle_sanction_id
            .is_none());
    }

    #[test]
    fn issues_selon_l_etat_et_le_profil() {
        let codes = |e, d| {
            issues_possibles(e, d)
                .into_iter()
                .map(|(c, _)| c)
                .collect::<Vec<_>>()
        };
        assert_eq!(codes("proposee", false), ["acceptee", "refusee"]);
        assert_eq!(codes("acceptee", false), ["respectee"]);
        assert_eq!(codes("acceptee", true), ["respectee", "non_respectee"]);
        assert!(codes("respectee", true).is_empty());
    }

    #[test]
    fn seance_accueil_et_places() {
        let b = corps_seance_accueil("2026-12-08", "08:00", "12:00", "Salle 4", "6").unwrap();
        assert_eq!(b.capacite, 6);
        assert!(corps_seance_accueil("2026-12-08", "12:00", "08:00", "", "6").is_err());
        assert!(corps_seance_accueil("2026-12-08", "08:00", "12:00", "", "0").is_err());
        assert!(corps_seance_accueil("2026-12-08", "08:00", "12:00", "", "").is_err());
        assert_eq!(places_restantes(6, 2), 4);
        assert_eq!(places_restantes(6, 9), 0);
    }

    #[test]
    fn pointage_et_remise_fermes() {
        assert!(corps_pointage("present").is_ok());
        assert!(corps_pointage("retard").is_err());
        // Personne choisie ou départ seul explicite : jamais un envoi vide.
        assert!(corps_remise_eleve(Uuid::nil(), "exclusion", "").is_err());
        let seul = corps_remise_eleve(Uuid::nil(), "exclusion", PART_SEUL).unwrap();
        assert_eq!(seul.personne_id, None);
        let id = Uuid::from_u128(7);
        let remis = corps_remise_eleve(Uuid::nil(), "exclusion", &id.to_string()).unwrap();
        assert_eq!(remis.personne_id, Some(id));
        assert!(corps_remise_eleve(Uuid::nil(), "retour_anticipe", PART_SEUL).is_err());
        let o = options_remise(
            vec![("a".into(), "Titulaire".into())],
            vec![("a".into(), "Doublon".into()), ("b".into(), "Oncle".into())],
        );
        assert_eq!(
            o.iter().map(|(i, _)| i.as_str()).collect::<Vec<_>>(),
            ["", PART_SEUL, "a", "b"]
        );
        assert!(corps_remise_eleve(Uuid::nil(), "libre", "").is_err());
        assert!(corps_remise_eleve(Uuid::nil(), "exclusion", "xx").is_err());
        assert!(corps_affectation("xx", false).is_err());
        assert!(
            corps_affectation(&Uuid::nil().to_string(), true)
                .unwrap()
                .travail_prevu
        );
        assert!(corps_structure("", "association", "").is_err());
        assert!(corps_structure("Asso", "inconnue", "").is_err());
        assert_eq!(
            corps_structure(" Asso ", "association", " ")
                .unwrap()
                .contact_professionnel,
            None
        );
    }
}
