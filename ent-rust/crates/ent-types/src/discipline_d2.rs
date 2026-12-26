//! Discipline (socle 13, lot D2) : punitions, retenues. JSON des structures d'`ent-db::discipline_d2` (champs inconnus
//! ignorés, codes en chaînes). Aucune logique métier : les natures admises, la règle du préavis, le motif écrit pour la
//! famille et les transitions d'état restent au serveur.

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Type de punition du règlement intérieur (la nature est fixée par ScolIA, le libellé est celui de l'établissement).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypePunitionDto {
    pub id: Uuid,
    pub nature: String,
    pub libelle: String,
    pub duree_defaut_minutes: Option<i16>,
    pub actif: bool,
    #[serde(default)]
    pub ordre: i16,
}

/// Un élève puni et le motif écrit pour sa famille (propre à chaque élève).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EleveMotifBody {
    pub eleve_id: Uuid,
    pub motif_famille: String,
}

/// `POST /discipline/punitions` : une punition **par élève**.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DonnerPunitionsBody {
    pub type_id: Uuid,
    pub eleves: Vec<EleveMotifBody>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub motif_interne: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub travail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub echeance: Option<NaiveDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duree_minutes: Option<i16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub incident_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PunitionDonneeDto {
    pub id: Uuid,
    pub numero: String,
    pub eleve_id: Uuid,
    pub fait_constate: bool,
    pub etat: String,
    #[serde(default)]
    pub alertes_motif_interne: Vec<String>,
}

/// Une punition vue par le personnel qui a à en connaître (champs facultatifs retirés selon le lecteur).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PunitionDto {
    pub id: Uuid,
    pub numero: String,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub type_id: Uuid,
    pub type_libelle: String,
    pub nature: String,
    pub incident_id: Option<Uuid>,
    pub motif_famille: Option<String>,
    pub motif_interne: Option<String>,
    pub travail: Option<String>,
    pub echeance: Option<NaiveDate>,
    pub duree_minutes: Option<i16>,
    pub donnee_par: Option<Uuid>,
    pub donnee_le: DateTime<Utc>,
    #[serde(default)]
    pub fait_constate: bool,
    pub etat: String,
    pub etat_motif: Option<String>,
    pub seance_id: Option<Uuid>,
    pub seance_debut: Option<DateTime<Utc>>,
    pub seance_fin: Option<DateTime<Utc>>,
    pub seance_lieu: Option<String>,
}

/// Une punition à suivre par la vie scolaire : retenue manquée ou jamais planifiée.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PunitionASuivreDto {
    pub punition_id: Uuid,
    pub numero: String,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub nature: String,
    pub etat: String,
    pub donnee_le: DateTime<Utc>,
    pub derniere_presence: Option<String>,
}

/// Une séance de retenue.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeanceRetenueDto {
    pub id: Uuid,
    pub gabarit_id: Option<Uuid>,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub jour: NaiveDate,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub salle_id: Option<Uuid>,
    pub lieu: Option<String>,
    pub surveillant_user_id: Option<Uuid>,
    pub capacite: i16,
    pub affectes: i64,
    pub etat: String,
}

/// Une ligne de la liste du surveillant : **sans motif ni donneur** (R-DS5).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneListeRetenueDto {
    pub affectation_id: Uuid,
    pub punition_id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub classe: Option<String>,
    pub travail: Option<String>,
    pub duree_minutes: Option<i16>,
    pub presence: Option<String>,
    pub travail_rendu: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListeRetenueDto {
    pub seance: SeanceRetenueDto,
    pub lignes: Vec<LigneListeRetenueDto>,
}

/// Pointage d'un élève à l'appel de retenue.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PointageBody {
    pub punition_id: Uuid,
    pub presence: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub travail_rendu: Option<bool>,
}

/// Résultat de l'annulation d'une séance : familles prévenues en une fois.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BilanReportDto {
    #[serde(default)]
    pub reportees: Vec<Uuid>,
    #[serde(default)]
    pub a_replanifier: Vec<Uuid>,
}

/// Un élève exclu de cours (`GET /discipline/exclusions`) : le motif n'est jamais servi, seulement le travail à faire.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExclusionVueDto {
    pub punition_id: Uuid,
    pub numero: String,
    pub appel_id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub classe: Option<String>,
    pub exclu_par: Uuid,
    pub exclu_le: DateTime<Utc>,
    pub accompagne_par: String,
    pub arrivee_le: Option<DateTime<Utc>>,
    pub rapport_rendu: bool,
    pub travail: Option<String>,
}

/// Créer une séance de retenue (`POST /discipline/retenues/seances`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NouvelleSeanceRetenueBody {
    pub jour: NaiveDate,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub salle_id: Option<Uuid>,
    pub lieu_texte: Option<String>,
    pub surveillant_user_id: Option<Uuid>,
    pub capacite: i16,
}

/// Retenue de chaque semaine : le modèle dont on génère les séances.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GabaritRetenueDto {
    pub id: Uuid,
    pub libelle: String,
    /// 1 = lundi … 7 = dimanche.
    pub jour_semaine: i16,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub salle_id: Option<Uuid>,
    pub lieu_texte: Option<String>,
    pub surveillant_user_id: Option<Uuid>,
    pub capacite: i16,
    pub actif: bool,
}

/// `POST /discipline/retenues/gabarits`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NouveauGabaritRetenueBody {
    pub libelle: String,
    pub jour_semaine: i16,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub salle_id: Option<Uuid>,
    pub lieu_texte: Option<String>,
    pub surveillant_user_id: Option<Uuid>,
    pub capacite: i16,
}

/// Résultat de la génération : `ignorees` = jours fériés ou salle occupée.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BilanGenerationRetenueDto {
    pub creees: usize,
    pub deja_presentes: usize,
    pub ignorees: Vec<(NaiveDate, Uuid)>,
}

#[cfg(test)]
mod tests_contrat_mobile {
    use super::*;
    use chrono::TimeZone;
    use std::path::PathBuf;

    /// Les fixtures lues par les applis (Kotlin et Swift) sont exactement ce que ces types sérialisent.
    /// `ENT_ECRIRE_FIXTURES=1` les réécrit.
    fn verifier(module: &str, nom: &str, route: &str, corps: serde_json::Value) {
        verifier_statut(module, nom, route, 200, corps);
    }

    fn verifier_statut(
        module: &str,
        nom: &str,
        route: &str,
        statut: u16,
        corps: serde_json::Value,
    ) {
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

    fn seance() -> SeanceRetenueDto {
        SeanceRetenueDto {
            id: Uuid::from_u128(1),
            gabarit_id: Some(Uuid::from_u128(2)),
            debut: Utc.with_ymd_and_hms(2027, 3, 8, 16, 30, 0).unwrap(),
            fin: Utc.with_ymd_and_hms(2027, 3, 8, 17, 30, 0).unwrap(),
            jour: NaiveDate::from_ymd_opt(2027, 3, 8).unwrap(),
            heure_debut: NaiveTime::from_hms_opt(17, 30, 0).unwrap(),
            heure_fin: NaiveTime::from_hms_opt(18, 30, 0).unwrap(),
            salle_id: None,
            lieu: Some("Salle 12".into()),
            surveillant_user_id: Some(Uuid::from_u128(3)),
            capacite: 12,
            affectes: 2,
            etat: "planifiee".into(),
        }
    }

    #[test]
    fn fixtures_mobiles_identiques_aux_types() {
        verifier(
            "retenues_aed",
            "seances",
            "GET /discipline/retenues/seances",
            serde_json::to_value(vec![seance()]).unwrap(),
        );
        let liste = ListeRetenueDto {
            seance: seance(),
            lignes: vec![
                LigneListeRetenueDto {
                    affectation_id: Uuid::from_u128(10),
                    punition_id: Uuid::from_u128(11),
                    eleve_id: Uuid::from_u128(12),
                    eleve_nom: "Martin Léa".into(),
                    classe: Some("4A".into()),
                    travail: Some("Recopier la leçon 3".into()),
                    duree_minutes: Some(60),
                    presence: None,
                    travail_rendu: None,
                },
                LigneListeRetenueDto {
                    affectation_id: Uuid::from_u128(20),
                    punition_id: Uuid::from_u128(21),
                    eleve_id: Uuid::from_u128(22),
                    eleve_nom: "Durand Tom".into(),
                    classe: None,
                    travail: None,
                    duree_minutes: None,
                    presence: Some("present".into()),
                    travail_rendu: Some(true),
                },
            ],
        };
        verifier(
            "retenues_aed",
            "liste",
            "GET /discipline/retenues/seances/{id}",
            serde_json::to_value(liste).unwrap(),
        );
        let exclusions = vec![
            ExclusionVueDto {
                punition_id: Uuid::from_u128(31),
                numero: "PUN-2027-0042".into(),
                appel_id: Uuid::from_u128(32),
                eleve_id: Uuid::from_u128(33),
                eleve_nom: "Martin Léa".into(),
                classe: Some("4A".into()),
                exclu_par: Uuid::from_u128(34),
                exclu_le: Utc.with_ymd_and_hms(2027, 3, 8, 9, 12, 0).unwrap(),
                accompagne_par: "delegue".into(),
                arrivee_le: None,
                rapport_rendu: false,
                travail: Some("Exercices 4 à 6".into()),
            },
            ExclusionVueDto {
                punition_id: Uuid::from_u128(41),
                numero: "PUN-2027-0043".into(),
                appel_id: Uuid::from_u128(42),
                eleve_id: Uuid::from_u128(43),
                eleve_nom: "Durand Tom".into(),
                classe: None,
                exclu_par: Uuid::from_u128(34),
                exclu_le: Utc.with_ymd_and_hms(2027, 3, 8, 8, 5, 0).unwrap(),
                accompagne_par: "seul".into(),
                arrivee_le: Some(Utc.with_ymd_and_hms(2027, 3, 8, 8, 9, 0).unwrap()),
                rapport_rendu: true,
                travail: None,
            },
        ];
        verifier(
            "exclusions_cours",
            "exclusions",
            "GET /discipline/exclusions",
            serde_json::to_value(exclusions).unwrap(),
        );
    }

    #[test]
    fn fixtures_sanctions_depuis_l_appel() {
        let types = vec![TypePunitionDto {
            id: Uuid::from_u128(1),
            nature: "retenue".into(),
            libelle: "Retenue".into(),
            duree_defaut_minutes: Some(60),
            actif: true,
            ordre: 1,
        }];
        verifier(
            "sanctions_appel",
            "types",
            "GET /discipline/punitions/types",
            serde_json::to_value(types).unwrap(),
        );
        let donnee = PunitionDonneeDto {
            id: Uuid::from_u128(2),
            numero: "PUN-2027-0044".into(),
            eleve_id: Uuid::from_u128(3),
            fait_constate: false,
            etat: "donnee".into(),
            alertes_motif_interne: vec![],
        };
        verifier_statut(
            "sanctions_appel",
            "exclure",
            "POST /appels/{id}/discipline/exclusion",
            201,
            serde_json::to_value(&donnee).unwrap(),
        );
        verifier_statut(
            "sanctions_appel",
            "punir",
            "POST /discipline/punitions",
            201,
            serde_json::to_value(vec![donnee]).unwrap(),
        );
        let incident = crate::discipline_d1::IncidentDeclareDto {
            id: Uuid::from_u128(4),
            numero: "INC-2027-0008".into(),
            etat: "declare".into(),
            gravite: "ordinaire".into(),
            fait_constate: true,
            engagement_obligatoire: false,
            alertes_texte_interne: vec![],
        };
        verifier_statut(
            "sanctions_appel",
            "incident",
            "POST /discipline/incidents",
            201,
            serde_json::to_value(incident).unwrap(),
        );
    }
}
