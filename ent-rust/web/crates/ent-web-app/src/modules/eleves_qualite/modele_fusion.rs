//! Logique d'écran pure de la fusion de fiches (ELV-23, ELV-24) : libellés, total des éléments,
//! phrase de confirmation, délai d'annulation. Le serveur décide de ce qui passe et de ce qui reste.

use chrono::{DateTime, Utc};
use ent_types::fusion::{ApercuFusionDto, FusionDto};

pub const MOTIFS_FUSION: [(&str, &str); 4] = [
    ("doublon_saisie", "Saisie en double"),
    ("doublon_import", "Doublon créé par un import"),
    ("erreur_creation", "Fiche créée par erreur"),
    ("autre", "Autre (à préciser)"),
];

pub fn libelle_motif_fusion(code: &str) -> &str {
    MOTIFS_FUSION
        .iter()
        .find(|(c, _)| *c == code)
        .map_or(code, |(_, l)| l)
}

pub fn libelle_avertissement(code: &str) -> String {
    match code {
        "eleve_protege" => "L'une des deux fiches est celle d'un élève protégé.".into(),
        "declaree_distincte" => "Cette paire a déjà été déclarée « deux élèves distincts ».".into(),
        "ine_differents" => "Les deux fiches portent des INE différents.".into(),
        "deux_comptes" => "Les deux fiches ont chacune un compte de connexion.".into(),
        "absorbe_encore_scolarise" => "La fiche qui disparaît est encore scolarisée.".into(),
        autre => format!("Point d'attention : {autre}."),
    }
}

pub fn libelle_difference(champ: &str) -> String {
    match champ {
        "nom" => "Nom".into(),
        "prenom" => "Prénom".into(),
        "date_naissance" => "Date de naissance".into(),
        "sexe" => "Sexe".into(),
        "ine" => "INE".into(),
        "classe" => "Classe".into(),
        autre => autre.replace('_', " "),
    }
}

/// Nombre d'éléments qui passent à la fiche conservée.
pub fn total_deplaces(a: &ApercuFusionDto) -> usize {
    a.lignes.iter().map(|l| l.a_deplacer).sum()
}

/// Ce que la fusion change, dit avant de la faire.
pub fn phrase_confirmation(
    absorbe: &str,
    conserve: &str,
    deplaces: usize,
    conflits: usize,
) -> String {
    let mut p = format!(
        "La fiche de {absorbe} disparaît de l'annuaire ; {deplaces} élément(s) passent à la fiche de {conserve}."
    );
    if conflits > 0 {
        p.push_str(&format!(
            " Pour {conflits} conflit(s), la ligne de la fiche conservée l'emporte."
        ));
    }
    p.push_str(" La fusion peut être annulée pendant 30 jours, tant que les éléments déplacés n'ont pas été modifiés.");
    p
}

/// Le bouton « Fusionner » n'est actif que si l'aperçu l'autorise, le motif est choisi et les
/// conflits ont été regardés.
pub fn peut_fusionner(a: &ApercuFusionDto, motif: &str, texte: &str, conflits_vus: bool) -> bool {
    a.possible
        && !motif.is_empty()
        && (motif != "autre" || !texte.trim().is_empty())
        && (a.conflits.is_empty() || conflits_vus)
}

pub fn peut_annuler(f: &FusionDto, maintenant: DateTime<Utc>) -> bool {
    f.annule_le.is_none() && maintenant <= f.annulable_jusqu_au
}

#[cfg(test)]
mod tests {
    use super::*;
    use ent_types::fusion::{ConflitFusionDto, EleveComparaisonDto};
    use uuid::Uuid;

    fn apercu(conflit: bool) -> ApercuFusionDto {
        let e = EleveComparaisonDto {
            id: Uuid::nil(),
            nom: "Martin".into(),
            prenom: "Léa".into(),
            classe: None,
            statut: "actif".into(),
            date_naissance: None,
            ine: None,
        };
        ApercuFusionDto {
            absorbe: e.clone(),
            conserve: e,
            lignes: Vec::new(),
            conflits: if conflit {
                vec![ConflitFusionDto {
                    table: "t".into(),
                    cle: Default::default(),
                    domaine: "d".into(),
                }]
            } else {
                Vec::new()
            },
            differences: Vec::new(),
            avertissements: Vec::new(),
            possible: true,
        }
    }

    #[test]
    fn la_fusion_attend_motif_et_conflits_vus() {
        assert!(!peut_fusionner(&apercu(false), "", "", false));
        assert!(peut_fusionner(&apercu(false), "doublon_saisie", "", false));
        assert!(!peut_fusionner(&apercu(false), "autre", " ", false));
        assert!(!peut_fusionner(&apercu(true), "doublon_saisie", "", false));
        assert!(peut_fusionner(&apercu(true), "doublon_saisie", "", true));
    }
}
