//! Discipline (socle 13, lot D1) : incidents à plusieurs personnes, file de traitement, retour au déclarant. JSON des
//! structures d'`ent-db::discipline_d1` et d'`ent-discipline` (champs inconnus ignorés, codes en chaînes). Aucune
//! logique métier : les listes fermées et les droits restent au serveur.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Catégorie de faits de l'établissement ; les drapeaux légaux sont déduits du code par le serveur (R-DS11).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CategorieFaitDto {
    pub id: Uuid,
    pub code_scolia: String,
    pub libelle: String,
    pub actif: bool,
    #[serde(default)]
    pub ordre: i16,
    #[serde(default)]
    pub engagement_obligatoire: bool,
    #[serde(default)]
    pub saisine_conseil_obligatoire: bool,
}

/// Une personne citée dans une déclaration : exactement un de `eleve_id`, `personne_id`, `externe`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonneDeclareeBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eleve_id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub personne_id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub externe: Option<String>,
    pub role: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anonymat_motif: Option<String>,
}

/// `POST /discipline/incidents`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeclarationIncidentBody {
    pub survenu_le: DateTime<Utc>,
    pub precision: String,
    pub lieu_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lieu_texte: Option<String>,
    pub faits_internes: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mesures_immediates: Option<String>,
    pub gravite: String,
    pub categories: Vec<Uuid>,
    pub personnes: Vec<PersonneDeclareeBody>,
}

/// Réponse de la déclaration.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IncidentDeclareDto {
    pub id: Uuid,
    pub numero: String,
    pub etat: String,
    pub gravite: String,
    pub fait_constate: bool,
    pub engagement_obligatoire: bool,
    #[serde(default)]
    pub alertes_texte_interne: Vec<String>,
}

/// Ligne de la file de traitement.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneFileDto {
    pub id: Uuid,
    pub numero: String,
    pub survenu_le: DateTime<Utc>,
    pub lieu_type: String,
    pub gravite: String,
    pub etat: String,
    pub fait_constate: bool,
    pub pris_en_charge_par: Option<Uuid>,
    pub eleves: i64,
    pub eleves_sans_suite: i64,
    pub rapports_attendus: i64,
    pub engagement_obligatoire: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuiteCouranteDto {
    pub nature: String,
    pub motif: Option<String>,
    pub decidee_par: Uuid,
    pub decidee_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImpliqueDto {
    pub id: Uuid,
    pub eleve_id: Option<Uuid>,
    pub personne_id: Option<Uuid>,
    pub designation: String,
    pub role: String,
    pub temoin_anonyme_familles: bool,
    pub actif: bool,
    pub debut_le: DateTime<Utc>,
    pub fin_le: Option<DateTime<Utc>>,
    pub pris_en_charge_le: Option<DateTime<Utc>>,
    pub suite: Option<SuiteCouranteDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PieceIncidentDto {
    pub id: Uuid,
    pub document_id: Uuid,
    pub nature: String,
    pub gele: bool,
    pub cree_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RapportIncidentDto {
    pub id: Uuid,
    pub agent_user_id: Uuid,
    pub echeance: NaiveDate,
    pub rendu_le: Option<DateTime<Utc>>,
    pub texte: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TexteFamilleDto {
    pub id: Uuid,
    pub implique_id: Option<Uuid>,
    pub version: i16,
    pub texte: String,
    pub valide_le: DateTime<Utc>,
}

/// Fiche d'un incident ; `vue_declarant` : version réduite (déclarant sans droit de traitement).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IncidentDto {
    pub id: Uuid,
    pub numero: String,
    pub survenu_le: DateTime<Utc>,
    pub precision: String,
    pub lieu_type: String,
    pub lieu_texte: Option<String>,
    pub faits_internes: String,
    #[serde(default)]
    pub controle_interne: String,
    pub mesures_immediates: Option<String>,
    pub gravite: String,
    pub declare_par_user_id: Uuid,
    pub fait_constate: bool,
    pub etat: String,
    pub pris_en_charge_par: Option<Uuid>,
    pub pris_en_charge_le: Option<DateTime<Utc>>,
    pub termine_le: Option<DateTime<Utc>>,
    pub classement_motif: Option<String>,
    pub fusionne_dans: Option<Uuid>,
    pub cree_le: DateTime<Utc>,
    #[serde(default)]
    pub categories: Vec<CategorieFaitDto>,
    #[serde(default)]
    pub impliques: Vec<ImpliqueDto>,
    #[serde(default)]
    pub pieces: Vec<PieceIncidentDto>,
    #[serde(default)]
    pub rapports: Vec<RapportIncidentDto>,
    #[serde(default)]
    pub textes_famille: Vec<TexteFamilleDto>,
    #[serde(default)]
    pub vue_declarant: bool,
}

/// Retour au déclarant : l'état et la suite en un mot, jamais le détail (R-DS21).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetourDeclarantDto {
    pub incident_id: Uuid,
    pub numero: String,
    pub survenu_le: DateTime<Utc>,
    pub etat: String,
    pub etat_libelle: String,
    pub pris_en_charge: bool,
    pub pris_en_charge_le: Option<DateTime<Utc>>,
    #[serde(default)]
    pub suites: Vec<String>,
    pub termine_le: Option<DateTime<Utc>>,
}

/// Rapport qu'un agent doit rendre.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RapportAttenduDto {
    pub id: Uuid,
    pub incident_id: Uuid,
    pub numero: String,
    pub echeance: NaiveDate,
}

/// `POST /discipline/impliques/{id}/suites`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuiteBody {
    pub nature: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub motif: Option<String>,
}

/// Un fait vu par la famille : sa part seulement, texte rédigé pour elle (`GET /eleves/{id}/discipline/faits`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FaitFamilleDto {
    pub incident_id: Uuid,
    pub survenu_le: DateTime<Utc>,
    pub lieu: String,
    pub categories: Vec<String>,
    pub place: String,
    pub texte: Option<String>,
    pub suite: Option<String>,
    pub etat: String,
}

#[cfg(test)]
mod tests_contrat_mobile {
    use super::*;
    use chrono::TimeZone;
    use std::path::PathBuf;

    /// Les fixtures lues par les applis (Kotlin et Swift) sont exactement ce que ces types sérialisent.
    /// `ENT_ECRIRE_FIXTURES=1` les réécrit.
    fn verifier(module: &str, nom: &str, route: &str, statut: u16, corps: serde_json::Value) {
        let attendu = serde_json::json!({ "route": route, "statut": statut, "corps": corps });
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../contrat/mobile/{module}/{nom}.json"));
        if std::env::var("ENT_ECRIRE_FIXTURES").is_ok() {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, serde_json::to_string_pretty(&attendu).unwrap() + "\n").unwrap();
        }
        let lu: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{p:?} : {e}")),
        )
        .unwrap();
        assert_eq!(lu, attendu, "fixture {module}/{nom}");
    }

    #[test]
    fn fixtures_mobiles_identiques_aux_types() {
        let file = vec![
            LigneFileDto {
                id: Uuid::from_u128(10),
                numero: "INC-2027-0007".into(),
                survenu_le: Utc.with_ymd_and_hms(2027, 3, 8, 10, 15, 0).unwrap(),
                lieu_type: "cour".into(),
                gravite: "immediate".into(),
                etat: "declare".into(),
                fait_constate: true,
                pris_en_charge_par: None,
                eleves: 3,
                eleves_sans_suite: 3,
                rapports_attendus: 2,
                engagement_obligatoire: true,
            },
            LigneFileDto {
                id: Uuid::from_u128(11),
                numero: "INC-2027-0006".into(),
                survenu_le: Utc.with_ymd_and_hms(2027, 3, 7, 14, 0, 0).unwrap(),
                lieu_type: "salle".into(),
                gravite: "ordinaire".into(),
                etat: "pris_en_charge".into(),
                fait_constate: false,
                pris_en_charge_par: Some(Uuid::from_u128(4)),
                eleves: 1,
                eleves_sans_suite: 0,
                rapports_attendus: 0,
                engagement_obligatoire: false,
            },
        ];
        verifier(
            "faits_famille",
            "faits",
            "GET /eleves/{id}/discipline/faits",
            200,
            serde_json::to_value(vec![
                FaitFamilleDto {
                    incident_id: Uuid::from_u128(20),
                    survenu_le: Utc.with_ymd_and_hms(2027, 3, 8, 10, 15, 0).unwrap(),
                    lieu: "Cour".into(),
                    categories: vec!["Violence verbale".into()],
                    place: "mis en cause".into(),
                    texte: Some("Une altercation a eu lieu pendant la récréation.".into()),
                    suite: Some("Entretien avec la vie scolaire".into()),
                    etat: "En cours de traitement".into(),
                },
                FaitFamilleDto {
                    incident_id: Uuid::from_u128(21),
                    survenu_le: Utc.with_ymd_and_hms(2027, 2, 2, 14, 0, 0).unwrap(),
                    lieu: "Salle de cours".into(),
                    categories: vec![],
                    place: "victime".into(),
                    texte: None,
                    suite: None,
                    etat: "Traité".into(),
                },
            ])
            .unwrap(),
        );
        verifier(
            "file_discipline",
            "file",
            "GET /discipline/file",
            200,
            serde_json::to_value(file).unwrap(),
        );
    }
}
