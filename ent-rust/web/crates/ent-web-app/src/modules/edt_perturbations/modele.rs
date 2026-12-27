//! Logique des perturbations de l'emploi du temps : lecture des saisies et phrases de bilan.

use chrono::{NaiveDate, NaiveTime};
use ent_types::edt_t3::{ChiffresLotDto, ConflitEdtDto, LotEdtBody, SeanceNonAssureeDto};
use uuid::Uuid;

pub const NATURES: [(&str, &str); 2] = [
    ("annulation", "Annuler les cours (sortie, intempéries…)"),
    (
        "neutralisation",
        "Remplacer les cours par un événement (examen, journée banalisée)",
    ),
];

pub const MOTIFS: [(&str, &str); 6] = [
    ("sortie", "Sortie"),
    ("examen", "Examen"),
    ("reunion", "Réunion"),
    ("travaux", "Travaux"),
    ("intemperies", "Intempéries"),
    ("autre", "Autre"),
];

pub const DEMI_JOURNEES: [(&str, &str); 3] = [
    ("journee", "Toute la journée"),
    ("matin", "Le matin"),
    ("apres_midi", "L'après-midi"),
];

pub fn date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok()
}

/// Du et au ; « au » vide veut dire le même jour.
pub fn periode(du: &str, au: &str) -> Result<(NaiveDate, NaiveDate), String> {
    let d = date(du).ok_or("Choisissez la date de début.")?;
    let a = if au.trim().is_empty() {
        d
    } else {
        date(au).ok_or("La date de fin n'est pas valable.")?
    };
    if a < d {
        return Err("La date de fin précède la date de début.".to_string());
    }
    Ok((d, a))
}

/// `classes` vide : tout l'établissement.
pub fn corps_lot(
    nature: &str,
    motif: &str,
    du: &str,
    au: &str,
    classes: &[Uuid],
) -> Result<LotEdtBody, String> {
    let (du, au) = periode(du, au)?;
    Ok(LotEdtBody {
        nature: nature.to_string(),
        du,
        au,
        portee: if classes.is_empty() {
            "etablissement"
        } else {
            "classes"
        }
        .to_string(),
        cibles: classes.to_vec(),
        motif_public_code: motif.to_string(),
        motif_public: None,
        // Le double envoi est déjà bloqué par le bouton « en cours ».
        cle: None,
    })
}

pub fn bilan(c: &ChiffresLotDto) -> String {
    let mut t = format!(
        "{} séance(s), {} classe(s), {} élève(s), {} professeur(s) ; {} personne(s) prévenue(s).",
        c.nb_seances, c.nb_classes, c.nb_eleves, c.nb_intervenants, c.nb_notifications
    );
    if c.deja_inactives > 0 {
        t.push_str(&format!(
            " {} séance(s) déjà annulée(s) ou déplacée(s) restent telles quelles.",
            c.deja_inactives
        ));
    }
    t
}

pub fn motif_conflit(code: &str) -> &'static str {
    match code {
        "lieu_occupe" => "la salle est occupée",
        "intervenant_occupe" => "le professeur a déjà un cours",
        "public_occupe" => "la classe a déjà un cours",
        "lieu_ferme" | "lieu_indisponible" => "la salle est fermée ou indisponible",
        "capacite" => "la salle est trop petite",
        "jour_ferme" => "le jour est fermé",
        "seance_passee" => "la séance est déjà passée",
        "creneau_deja_ce_jour" => "ce cours a déjà une séance ce jour-là",
        _ => "un contrôle n'est pas satisfait",
    }
}

pub fn refus(c: &[ConflitEdtDto]) -> String {
    let mut v: Vec<&str> = c
        .iter()
        .filter(|x| x.dur)
        .map(|x| motif_conflit(&x.code))
        .collect();
    v.dedup();
    if v.is_empty() {
        "l'emploi du temps s'y oppose".to_string()
    } else {
        v.join(", ")
    }
}

pub fn ligne_non_assuree(s: &SeanceNonAssureeDto) -> String {
    let raison = if s.raison == "cours_vacant" {
        "poste vacant"
    } else {
        "non remplacé"
    };
    format!(
        "{} {}-{}, {} ({raison})",
        s.jour.format("%d/%m/%Y"),
        s.heure_debut.format("%H:%M"),
        s.heure_fin.format("%H:%M"),
        s.classe
    )
}

pub fn plage(jour: NaiveDate, debut: NaiveTime, fin: NaiveTime) -> String {
    format!(
        "{} de {} à {}",
        jour.format("%d/%m/%Y"),
        debut.format("%H:%M"),
        fin.format("%H:%M")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn periode_et_portee() {
        assert!(periode("", "").is_err());
        assert!(periode("2027-03-02", "2027-03-01").is_err());
        let un = corps_lot("annulation", "sortie", "2027-03-02", "", &[]).unwrap();
        assert_eq!(
            (un.du, un.portee.as_str(), un.cibles.len()),
            (un.au, "etablissement", 0)
        );
        let deux = corps_lot("annulation", "sortie", "2027-03-02", "", &[Uuid::nil()]).unwrap();
        assert_eq!(deux.portee, "classes");
    }

    #[test]
    fn phrases() {
        let c = ChiffresLotDto {
            nb_seances: 3,
            deja_inactives: 1,
            ..Default::default()
        };
        assert!(bilan(&c).contains("3 séance(s)") && bilan(&c).contains("1 séance(s) déjà"));
        let k = |code: &str, dur| ConflitEdtDto {
            code: code.into(),
            dur,
            nombre: 1,
        };
        assert_eq!(
            refus(&[k("lieu_occupe", true), k("capacite", false)]),
            "la salle est occupée"
        );
    }
}
