//! Logique pure de l'internat côté famille (socle 41, lot I3) : annonce d'absence, demande de sortie, libellés des
//! correspondants et des tiers. Le serveur décide (lien actif, délais, accords) ; l'écran ne calcule aucune règle.

use chrono::{NaiveDate, NaiveTime};
use ent_types::internat_sorties::{
    AbsenceAnnonceDto, CorrespondantDto, CorrespondantSaisieDto, SortieDemandeDto, TiersDto,
    TiersPoseDto,
};
use uuid::Uuid;

use crate::noyau::temps::{lire_heure, paris_vers_utc};

/// Types de sortie qu'une famille demande (codes du serveur ; `retour_tardif` et `exceptionnelle` se parlent avec le CPE).
pub const TYPES_SORTIE_FAMILLE: [(&str, &str); 4] = [
    ("mercredi", "Sortie du mercredi"),
    ("soiree", "Soirée"),
    ("week_end", "Week-end"),
    ("retour_tardif", "Retour tardif"),
];

const LIMITE_MOTIF: usize = 300;

/// Annonce d'absence : `du` et `au` sont des dates de soir ; une nuit déjà passée est une régularisation, qui exige un motif.
pub fn composer_absence(
    eleve: Uuid,
    du: &str,
    au: &str,
    motif: &str,
    recupere_par: &str,
    aujourdhui: NaiveDate,
) -> Result<AbsenceAnnonceDto, &'static str> {
    let d = NaiveDate::parse_from_str(du.trim(), "%Y-%m-%d")
        .map_err(|_| "Indiquez la première nuit.")?;
    let a = NaiveDate::parse_from_str(au.trim(), "%Y-%m-%d")
        .map_err(|_| "Indiquez la dernière nuit.")?;
    if a < d {
        return Err("La dernière nuit ne peut pas précéder la première.");
    }
    let m = motif.trim();
    if m.chars().count() > LIMITE_MOTIF {
        return Err("Le motif est limité à 300 caractères.");
    }
    let regularisation = d < aujourdhui;
    if regularisation && m.is_empty() {
        return Err("Une nuit déjà passée demande un motif court (sans information de santé).");
    }
    Ok(AbsenceAnnonceDto {
        eleve_id: eleve,
        du_nuit: d,
        au_nuit: a,
        recupere_par_personne_id: Uuid::parse_str(recupere_par).ok(),
        retour_prevu: None,
        regularisation,
        motif_texte: (!m.is_empty()).then(|| m.to_string()),
    })
}

/// Personnes qu'un responsable peut désigner pour venir chercher l'enfant : titulaires, tiers actifs et correspondants
/// valides, sans doublon. Le serveur revérifie que la remise est permise ce jour-là.
pub fn personnes_qui_recuperent(
    titulaires: &[(Uuid, String)],
    tiers: &[TiersDto],
    correspondants: &[CorrespondantDto],
) -> Vec<(String, String)> {
    let mut v = vec![(String::new(), "Choisissez la personne".to_string())];
    let autres = tiers
        .iter()
        .filter(|t| t.statut == "actif")
        .map(|t| (t.personne_id, format!("{} {}", t.prenom, t.nom)))
        .chain(
            correspondants
                .iter()
                .filter(|c| c.statut == "valide")
                .map(|c| (c.personne_id, format!("{} {}", c.prenom, c.nom))),
        );
    for (id, nom) in titulaires.iter().cloned().chain(autres) {
        let id = id.to_string();
        if !v.iter().any(|(i, _)| *i == id) {
            v.push((id, nom));
        }
    }
    v
}

/// Vrai seulement si la fiche dit clairement que l'élève n'est pas hébergé ; inconnu : le serveur jugera.
pub fn est_non_interne(regime: Option<&str>) -> bool {
    matches!(
        regime.map(|r| r.trim().to_lowercase()).as_deref(),
        Some(
            "ext"
                | "externe"
                | "e"
                | "dp"
                | "demi_pension"
                | "demi-pension"
                | "demi_pensionnaire"
                | "demi-pensionnaire"
                | "1/2p"
                | "1/2 p"
                | "interne_externe"
                | "interne externé"
                | "ie"
        )
    )
}

/// Refus du serveur rendu lisible pour une famille : sans référence interne, avec la marche à suivre.
pub fn message_refus_famille(m: &str) -> String {
    if m.contains("indiquer la personne") {
        return "pour un élève mineur, choisissez la personne qui vient le chercher".to_string();
    }
    if m.contains("autorisation annuelle") {
        return "il faut l'autorisation annuelle de sortie signée par la famille, qui ne peut pas encore se signer en ligne : demandez-la à la vie scolaire".to_string();
    }
    let mut t = m.to_string();
    for debut in [" (socle ", " (R-", " (CIT-", " (C-"] {
        while let Some(i) = t.find(debut) {
            let Some(n) = t[i..].find(')') else { break };
            t.replace_range(i..=i + n, "");
        }
    }
    t
}

/// Demande de sortie : seul(e) (une personne qui récupère se précise avec l'établissement), début et fin à l'heure de Paris.
pub fn composer_sortie(
    eleve: Uuid,
    type_code: &str,
    date_debut: &str,
    heure_debut: &str,
    date_fin: &str,
    heure_fin: &str,
) -> Result<SortieDemandeDto, &'static str> {
    if !TYPES_SORTIE_FAMILLE.iter().any(|(c, _)| *c == type_code) {
        return Err("Choisissez le type de sortie.");
    }
    let instant = |d: &str, h: &str| -> Option<chrono::DateTime<chrono::Utc>> {
        let d = NaiveDate::parse_from_str(d.trim(), "%Y-%m-%d").ok()?;
        let h: NaiveTime = lire_heure(h.trim())?;
        Some(paris_vers_utc(d.and_time(h)))
    };
    let debut =
        instant(date_debut, heure_debut).ok_or("Indiquez le départ (date et heure HH:MM).")?;
    let fin = instant(date_fin, heure_fin).ok_or("Indiquez le retour (date et heure HH:MM).")?;
    if fin <= debut {
        return Err("Le retour doit suivre le départ.");
    }
    Ok(SortieDemandeDto {
        eleve_id: eleve,
        type_code: type_code.to_string(),
        debut,
        fin_prevue: fin,
        seul: true,
        avec_personne_id: None,
        correspondant_id: None,
    })
}

/// Jours d'un correspondant : « lundi, mercredi » ; tous les jours si aucun n'est précisé.
pub fn jours_correspondant(c: &CorrespondantDto) -> String {
    let j: Vec<&str> = [
        (c.lundi, "lundi"),
        (c.mardi, "mardi"),
        (c.mercredi, "mercredi"),
        (c.jeudi, "jeudi"),
        (c.vendredi, "vendredi"),
        (c.samedi, "samedi"),
        (c.dimanche, "dimanche"),
    ]
    .into_iter()
    .filter(|(a, _)| *a)
    .map(|(_, n)| n)
    .collect();
    if j.is_empty() {
        "Jours non précisés".to_string()
    } else {
        j.join(", ")
    }
}

pub fn libelle_statut_correspondant(code: &str) -> String {
    match code {
        "valide" => "Valide".into(),
        "suspendu" => "Suspendu".into(),
        "termine" => "Terminé".into(),
        autre => autre.to_string(),
    }
}

/// Statut d'un tiers vu par la famille : seulement `actif` ou « en cours d'examen », sans en déduire la cause.
pub fn libelle_statut_tiers(code: &str) -> String {
    match code {
        "actif" => "Actif".into(),
        "en_cours_d_examen" => "En cours d'examen".into(),
        autre => autre.to_string(),
    }
}

pub fn resume_tiers(t: &TiersDto) -> String {
    format!(
        "Du {} au {}{}",
        t.du.format("%d/%m/%Y"),
        t.au.format("%d/%m/%Y"),
        if t.echeance_proche {
            " (échéance proche)"
        } else {
            ""
        }
    )
}

pub const JOURS: [&str; 7] = [
    "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche",
];

fn date_facultative(t: &str) -> Result<Option<NaiveDate>, &'static str> {
    let t = t.trim();
    if t.is_empty() {
        return Ok(None);
    }
    NaiveDate::parse_from_str(t, "%Y-%m-%d")
        .map(Some)
        .map_err(|_| "Date invalide.")
}

/// Désignation d'un correspondant : une personne choisie, au moins un jour, période facultative (la fin ne précède pas le début).
pub fn composer_correspondant(
    eleve: Uuid,
    personne: &str,
    jours: [bool; 7],
    du: &str,
    au: &str,
) -> Result<CorrespondantSaisieDto, &'static str> {
    let personne_id = Uuid::parse_str(personne).map_err(|_| "Choisissez la personne.")?;
    if !jours.iter().any(|j| *j) {
        return Err("Choisissez au moins un jour.");
    }
    let (du, au) = (date_facultative(du)?, date_facultative(au)?);
    if let (Some(d), Some(a)) = (du, au) {
        if a < d {
            return Err("La fin ne peut pas précéder le début.");
        }
    }
    Ok(CorrespondantSaisieDto {
        eleve_id: eleve,
        personne_id,
        lundi: jours[0],
        mardi: jours[1],
        mercredi: jours[2],
        jeudi: jours[3],
        vendredi: jours[4],
        samedi: jours[5],
        dimanche: jours[6],
        du,
        au,
    })
}

/// Pose d'un tiers : personne, titulaire demandeur, date de la demande écrite, période d'un an au plus, motif obligatoire.
pub fn composer_tiers(
    eleve: Uuid,
    personne: &str,
    demandeur: &str,
    demande: &str,
    du: &str,
    au: &str,
    motif: &str,
) -> Result<TiersPoseDto, &'static str> {
    let personne_id = Uuid::parse_str(personne).map_err(|_| "Choisissez la personne autorisée.")?;
    let demande_par_personne_id =
        Uuid::parse_str(demandeur).map_err(|_| "Choisissez le titulaire qui a fait la demande.")?;
    let parse =
        |t: &str, m: &'static str| NaiveDate::parse_from_str(t.trim(), "%Y-%m-%d").map_err(|_| m);
    let demande_ecrite_le = parse(demande, "Indiquez la date de la demande écrite.")?;
    let du = parse(du, "Indiquez le début.")?;
    let au = parse(au, "Indiquez la fin.")?;
    if au < du {
        return Err("La fin ne peut pas précéder le début.");
    }
    if (au - du).num_days() > 366 {
        return Err("Un tiers est autorisé un an au plus.");
    }
    let m = motif.trim();
    if m.is_empty() {
        return Err("Le motif est obligatoire.");
    }
    if m.chars().count() > LIMITE_MOTIF {
        return Err("Le motif est limité à 300 caractères.");
    }
    Ok(TiersPoseDto {
        eleve_id: eleve,
        personne_id,
        demande_par_personne_id,
        demande_ecrite_le,
        du,
        au,
        motif_texte: m.to_string(),
    })
}

pub fn libelle_statut_tiers_personnel(code: &str) -> String {
    match code {
        "actif" => "Actif".into(),
        "conteste" => "Contesté : la direction doit trancher".into(),
        "revoque" => "Révoqué".into(),
        autre => autre.to_string(),
    }
}

/// Vœux de cohabitation saisis : trois choix au plus, du préféré au moins souhaité ; les cases vides sont ignorées,
/// un même élève ne se choisit pas deux fois. Le serveur contrôle que ce sont des camarades de classe internes.
pub fn composer_voeux(
    annee_id: Uuid,
    eleve_id: Uuid,
    choix: &[String],
) -> Result<ent_types::internat_rentree::VoeuxSaisieDto, String> {
    let mut avec: Vec<Uuid> = Vec::new();
    for c in choix.iter().filter(|c| !c.trim().is_empty()) {
        let id = Uuid::parse_str(c.trim()).map_err(|_| "Choix invalide.".to_string())?;
        if avec.contains(&id) {
            return Err("Un même camarade est choisi deux fois.".to_string());
        }
        avec.push(id);
    }
    if avec.len() > 3 {
        return Err("Trois choix au plus.".to_string());
    }
    Ok(ent_types::internat_rentree::VoeuxSaisieDto {
        annee_id,
        eleve_id,
        avec,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jour(m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, d).unwrap()
    }

    #[test]
    fn annonce_d_absence() {
        let e = Uuid::from_u128(1);
        let auj = jour(12, 14);
        assert!(composer_absence(e, "", "2026-12-16", "", "", auj).is_err());
        assert!(composer_absence(e, "2026-12-16", "2026-12-15", "", "", auj).is_err());
        assert!(
            composer_absence(e, "2026-12-16", "2026-12-16", &"x".repeat(301), "", auj).is_err()
        );
        let a = composer_absence(e, "2026-12-16", "2026-12-17", "", "", auj).unwrap();
        assert!(!a.regularisation && a.motif_texte.is_none());
        assert!(a.recupere_par_personne_id.is_none());
        let qui = Uuid::from_u128(7);
        let q = composer_absence(e, "2026-12-16", "2026-12-16", "", &qui.to_string(), auj).unwrap();
        assert_eq!(q.recupere_par_personne_id, Some(qui));
        // Nuit passée : régularisation, motif exigé.
        assert!(composer_absence(e, "2026-12-10", "2026-12-10", " ", "", auj).is_err());
        let r = composer_absence(
            e,
            "2026-12-10",
            "2026-12-10",
            " grippe d'un proche ",
            "",
            auj,
        )
        .unwrap();
        assert!(r.regularisation);
        assert_eq!(r.motif_texte.as_deref(), Some("grippe d'un proche"));
    }

    #[test]
    fn qui_recupere_regime_et_refus_lisibles() {
        let p = Uuid::from_u128(1);
        let l = personnes_qui_recuperent(
            &[(p, "Lily Potter".into()), (p, "Lily Potter".into())],
            &[],
            &[],
        );
        assert_eq!(l.len(), 2, "le choix vide puis la personne, une fois");
        assert!(est_non_interne(Some("DP")) && est_non_interne(Some("externe")));
        assert!(!est_non_interne(Some("interne")) && !est_non_interne(None));
        let m = message_refus_famille(
            "aucune autorisation annuelle valide (socle 18) : la famille la signe",
        );
        assert!(!m.contains("socle") && m.contains("vie scolaire"));
        assert_eq!(
            message_refus_famille("une nuit ne s'annonce pas (CIT-37)"),
            "une nuit ne s'annonce pas"
        );
    }

    #[test]
    fn demande_de_sortie() {
        let e = Uuid::from_u128(1);
        assert!(composer_sortie(
            e,
            "exceptionnelle",
            "2026-12-16",
            "14:00",
            "2026-12-16",
            "18:00"
        )
        .is_err());
        assert!(
            composer_sortie(e, "mercredi", "2026-12-16", "18:00", "2026-12-16", "14:00").is_err()
        );
        assert!(composer_sortie(e, "mercredi", "16/12", "14:00", "2026-12-16", "18:00").is_err());
        let s =
            composer_sortie(e, "mercredi", "2026-12-16", "14:00", "2026-12-16", "18:00").unwrap();
        assert!(s.seul && s.avec_personne_id.is_none());
        assert_eq!(s.debut.format("%H:%M").to_string(), "13:00");
    }

    #[test]
    fn correspondants_et_tiers() {
        let c = CorrespondantDto {
            id: Uuid::from_u128(1),
            eleve_id: Uuid::from_u128(2),
            personne_id: Uuid::from_u128(3),
            nom: "Martin".into(),
            prenom: "Jo".into(),
            lundi: true,
            mardi: false,
            mercredi: true,
            jeudi: false,
            vendredi: false,
            samedi: false,
            dimanche: false,
            du: jour(9, 1),
            au: None,
            statut: "valide".into(),
        };
        assert_eq!(jours_correspondant(&c), "lundi, mercredi");
        assert_eq!(libelle_statut_correspondant("suspendu"), "Suspendu");
        assert_eq!(
            libelle_statut_tiers("en_cours_d_examen"),
            "En cours d'examen"
        );
    }

    #[test]
    fn correspondants_et_tiers_a_poser() {
        let e = Uuid::from_u128(1);
        let p = Uuid::from_u128(2).to_string();
        let t = Uuid::from_u128(3).to_string();
        assert!(composer_correspondant(e, "", [true; 7], "", "").is_err());
        assert!(composer_correspondant(e, &p, [false; 7], "", "").is_err());
        assert!(composer_correspondant(e, &p, [true; 7], "2026-12-20", "2026-12-10").is_err());
        let mut j = [false; 7];
        j[2] = true;
        let c = composer_correspondant(e, &p, j, "", "").unwrap();
        assert!(c.mercredi && !c.lundi && c.du.is_none());

        assert!(composer_tiers(e, &p, &t, "2026-12-01", "2026-12-14", "2027-12-14", "").is_err());
        assert!(
            composer_tiers(e, &p, &t, "2026-12-01", "2026-12-14", "2028-01-01", "Mamie").is_err()
        );
        assert!(
            composer_tiers(e, &p, "", "2026-12-01", "2026-12-14", "2027-06-01", "Mamie").is_err()
        );
        let x = composer_tiers(
            e,
            &p,
            &t,
            "2026-12-01",
            "2026-12-14",
            "2027-06-01",
            " Mamie récupère le vendredi ",
        )
        .unwrap();
        assert_eq!(x.motif_texte, "Mamie récupère le vendredi");
        assert_eq!(
            libelle_statut_tiers_personnel("conteste"),
            "Contesté : la direction doit trancher"
        );
    }

    #[test]
    fn voeux_de_cohabitation() {
        let (a, e, x, y) = (
            Uuid::from_u128(1),
            Uuid::from_u128(2),
            Uuid::from_u128(3),
            Uuid::from_u128(4),
        );
        let v = composer_voeux(a, e, &[x.to_string(), String::new(), y.to_string()]).unwrap();
        assert_eq!(v.avec, vec![x, y]);
        assert!(composer_voeux(a, e, &[x.to_string(), x.to_string()]).is_err());
        assert!(composer_voeux(a, e, &["pas un id".to_string()]).is_err());
        assert!(composer_voeux(a, e, &[]).unwrap().avec.is_empty());
    }
}
