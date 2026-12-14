//! Logique pure de l'internat côté famille (socle 41, lot I3) : annonce d'absence, demande de sortie, libellés des
//! correspondants et des tiers. Le serveur décide (lien actif, délais, accords) ; l'écran ne calcule aucune règle.

use chrono::{NaiveDate, NaiveTime};
use ent_types::internat_sorties::{
    AbsenceAnnonceDto, CorrespondantDto, SortieDemandeDto, TiersDto,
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
        recupere_par_personne_id: None,
        retour_prevu: None,
        regularisation,
        motif_texte: (!m.is_empty()).then(|| m.to_string()),
    })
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
        assert!(composer_absence(e, "", "2026-12-16", "", auj).is_err());
        assert!(composer_absence(e, "2026-12-16", "2026-12-15", "", auj).is_err());
        assert!(composer_absence(e, "2026-12-16", "2026-12-16", &"x".repeat(301), auj).is_err());
        let a = composer_absence(e, "2026-12-16", "2026-12-17", "", auj).unwrap();
        assert!(!a.regularisation && a.motif_texte.is_none());
        // Nuit passée : régularisation, motif exigé.
        assert!(composer_absence(e, "2026-12-10", "2026-12-10", " ", auj).is_err());
        let r =
            composer_absence(e, "2026-12-10", "2026-12-10", " grippe d'un proche ", auj).unwrap();
        assert!(r.regularisation);
        assert_eq!(r.motif_texte.as_deref(), Some("grippe d'un proche"));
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
}
