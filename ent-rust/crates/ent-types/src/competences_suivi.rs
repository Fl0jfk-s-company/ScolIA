//! Compétences (socle 22, lots C2 et C3a) : types partagés avec le web pour les positionnements d'observation
//! historisés et les synthèses de période. Routes `ent-api/src/competences_c2.rs` et `competences_c3.rs`. Aucune logique
//! métier : le serveur décide (droits, période ouverte, échelle de l'élève, historique), l'écran affiche et contrôle la
//! saisie avant l'envoi.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Statuts qu'un professeur peut saisir (même liste que `ent-db::competences_c2` : « absent » et « dispensé » viennent
/// de l'évaluation du socle 21, jamais d'ici — R-C5).
pub const STATUTS_POSITIONNEMENT: [&str; 3] = ["positionne", "non_evalue", "non_evaluable"];
/// Motifs codés d'une annulation (R-C1).
pub const MOTIFS_ANNULATION: [&str; 4] =
    ["erreur_saisie", "mauvais_eleve", "mauvais_element", "autre"];
/// Motifs internes d'un « non évaluable » (CC-17, UPE2A) : personnel seulement, jamais montrés à la famille ni à l'élève.
pub const MOTIFS_NON_EVALUABLE: [&str; 3] =
    ["allophone_premiere_annee", "adaptation_dispositif", "autre"];
/// Statuts d'une synthèse de période que le professeur peut poser. `non_evalue_prof_absent` est un geste de la direction.
pub const STATUTS_SYNTHESE: [&str; 3] = ["valide", "non_evalue", "non_evalue_prof_absent"];
/// Échelle sur laquelle les synthèses sont exprimées (quatre niveaux).
pub const ECHELLE_SYNTHESE: &str = "maitrise";

/// Corps de `POST /competences/positionnements`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PositionnerDto {
    pub eleve_id: Uuid,
    pub element_id: Uuid,
    /// Vide : le jour de l'établissement. Jamais dans le futur.
    pub date: Option<NaiveDate>,
    pub statut: String,
    pub niveau: Option<String>,
    /// Motif interne d'un « non évaluable » (CC-17) ; absent pour les autres statuts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motif: Option<String>,
}

/// Un positionnement tel que le serveur le rend (personnel : tout, annulés marqués).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PositionnementDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub element_id: Uuid,
    pub element_code: String,
    pub element_libelle: String,
    #[serde(default)]
    pub composante: Option<String>,
    pub date: NaiveDate,
    pub statut: String,
    #[serde(default)]
    pub niveau_code: Option<String>,
    #[serde(default)]
    pub niveau_libelle: Option<String>,
    #[serde(default)]
    pub echelle_code: Option<String>,
    /// Motif interne d'un « non évaluable » : personnel seulement (CC-17).
    #[serde(default)]
    pub motif_non_evaluable: Option<String>,
    pub source: String,
    pub version: i32,
    #[serde(default)]
    pub auteur_user_id: Option<Uuid>,
    pub publie: bool,
    #[serde(default)]
    pub annule_le: Option<DateTime<Utc>>,
    pub element_retire: bool,
}

/// Une ancienne version d'un positionnement (`GET …/{id}/historique`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionPositionnementDto {
    pub version: i32,
    pub statut: String,
    #[serde(default)]
    pub niveau_code: Option<String>,
    pub auteur_user_id: Uuid,
    pub saisi_le: DateTime<Utc>,
    pub remplace_le: DateTime<Utc>,
}

/// Corps de `POST /competences/positionnements/{id}/annulation`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnnulerPositionnementDto {
    pub motif: String,
}

/// `GET /competences/eleves/{id}/syntheses/proposition` : proposition calculée, rien n'est enregistré.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PropositionSyntheseDto {
    #[serde(default)]
    pub rang: Option<i16>,
    #[serde(default)]
    pub niveau_code: Option<String>,
    pub nb_elements: usize,
    pub nb_positionnements: usize,
    pub methode: String,
    pub explication: String,
}

/// Corps de `PUT /competences/syntheses`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValiderSyntheseDto {
    pub eleve_id: Uuid,
    pub matiere_id: Uuid,
    pub periode_id: Uuid,
    pub statut: String,
    pub niveau: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyntheseDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub matiere_id: Uuid,
    pub periode_id: Uuid,
    pub statut: String,
    #[serde(default)]
    pub niveau_code: Option<String>,
    #[serde(default)]
    pub proposition_rang: Option<i16>,
    pub different_de_la_proposition: bool,
    pub version: i32,
    pub auteur_user_id: Uuid,
    pub modifie_le: DateTime<Utc>,
}

// ── Compétences d'une évaluation (grille) ──

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ElementGrilleDto {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaseCompetenceDto {
    pub element_id: Uuid,
    pub echelle_code: String,
    pub statut: Option<String>,
    pub niveau_code: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneCompetencesDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    /// `absent`, `a_rattraper`, `dispense` ou `non_rendu` à l'évaluation : on ne positionne pas.
    pub empeche: Option<String>,
    pub saisie_ouverte: bool,
    pub cases: Vec<CaseCompetenceDto>,
}

/// `GET /competences/evaluations/{id}`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrilleCompetencesDto {
    pub evaluation_id: Uuid,
    pub cours_id: Uuid,
    pub titre: String,
    pub date: NaiveDate,
    pub peut_saisir: bool,
    pub elements: Vec<ElementGrilleDto>,
    pub disponibles: Vec<ElementGrilleDto>,
    pub eleves: Vec<LigneCompetencesDto>,
}

/// Corps de `PUT /competences/evaluations/{id}/elements`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChoisirElementsDto {
    pub element_ids: Vec<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaisieCaseDto {
    pub eleve_id: Uuid,
    pub element_id: Uuid,
    /// Absent : la case se vide.
    pub statut: Option<String>,
    pub niveau: Option<String>,
    pub motif: Option<String>,
}

/// Corps de `POST /competences/evaluations/{id}/positionnements`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaisirColonnesDto {
    pub saisies: Vec<SaisieCaseDto>,
}

// ── Saisie par cours : observation rapide (CMP-120) et synthèses en lot (CMP-141) ────────────────────────────

/// Un cours sur lequel l'acteur peut saisir des compétences.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CoursCompetencesDto {
    pub id: Uuid,
    pub libelle: String,
    /// Code de la classe ou du groupe.
    pub cible_code: String,
    pub matiere_id: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EleveCoursDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LigneSyntheseCoursDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    /// Niveau proposé par la règle déterministe ; jamais enregistré sans un geste du professeur.
    pub propose: Option<String>,
    pub explication: String,
    /// `valide`, `non_evalue`, `non_evalue_prof_absent` ; vide tant que rien n'est saisi.
    pub statut: Option<String>,
    pub niveau_code: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SyntheseLigneSaisieDto {
    pub eleve_id: Uuid,
    pub statut: String,
    pub niveau: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SynthesesLotDto {
    pub periode_id: Uuid,
    pub lignes: Vec<SyntheseLigneSaisieDto>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RefusSyntheseDto {
    pub eleve_id: Uuid,
    pub motif: String,
}

/// Résultat d'un enregistrement en lot : chaque élève est traité à part, un refus n'annule pas les autres.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BilanSynthesesLotDto {
    pub enregistrees: u32,
    pub refus: Vec<RefusSyntheseDto>,
}

#[cfg(test)]
mod contrat_mobile_tests {
    use super::*;
    use std::path::PathBuf;

    /// Fixtures lues par les applis (Kotlin et Swift) ; `ENT_ECRIRE_FIXTURES=1` les réécrit.
    fn verifier(nom: &str, route: &str, corps: serde_json::Value) {
        let attendu = serde_json::json!({ "route": route, "statut": 200, "corps": corps });
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../../contrat/mobile/competences_evaluation/{nom}.json"
        ));
        if std::env::var("ENT_ECRIRE_FIXTURES").is_ok() {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, serde_json::to_string_pretty(&attendu).unwrap() + "\n").unwrap();
        }
        let lu: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{p:?} : {e}")),
        )
        .unwrap();
        assert_eq!(lu, attendu, "fixture {nom}");
    }

    #[test]
    fn fixtures_mobiles_identiques_aux_types() {
        let element = Uuid::from_u128(2);
        let g = GrilleCompetencesDto {
            evaluation_id: Uuid::from_u128(1),
            cours_id: Uuid::from_u128(5),
            titre: "Contrôle de lecture".into(),
            date: NaiveDate::from_ymd_opt(2027, 3, 8).unwrap(),
            peut_saisir: true,
            elements: vec![ElementGrilleDto {
                id: element,
                code: "A1".into(),
                libelle: "Lire un court texte".into(),
            }],
            disponibles: vec![],
            eleves: vec![LigneCompetencesDto {
                eleve_id: Uuid::from_u128(3),
                nom: "Potter".into(),
                prenom: "Harry".into(),
                empeche: None,
                saisie_ouverte: true,
                cases: vec![CaseCompetenceDto {
                    element_id: element,
                    echelle_code: "maitrise".into(),
                    statut: Some("positionne".into()),
                    niveau_code: Some("fragile".into()),
                }],
            }],
        };
        let corps = serde_json::to_value(&g).unwrap();
        verifier("grille", "GET /competences/evaluations/{id}", corps.clone());
        verifier(
            "saisie",
            "POST /competences/evaluations/{id}/positionnements",
            corps,
        );
    }
}
