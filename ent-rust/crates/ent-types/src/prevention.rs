//! Prévention des atteintes aux élèves (migration 7010) : campagnes annuelles (questionnaire sur les violences sexistes
//! et sexuelles, grille harcèlement), oppositions des responsables, séances, enveloppes papier, entretiens, et registre
//! des faits graves transmis à l'autorité académique. **Aucune réponse d'élève** ne passe par ces structures.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglagesPreventionDto {
    /// Les responsables peuvent écrire leur opposition depuis l'application (sinon papier seulement).
    pub opposition_en_ligne: bool,
    pub conservation_vss_ans: i16,
    pub conservation_harcelement_ans: i16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CampagneDto {
    pub id: Uuid,
    /// `vss` ou `harcelement`.
    pub nature: String,
    /// Année de la rentrée (2026 pour 2026-2027).
    pub annee: i16,
    pub passation_debut: NaiveDate,
    pub passation_fin: NaiveDate,
    pub familles_informees_le: Option<NaiveDate>,
    pub close: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesigneDto {
    pub id: Uuid,
    pub user_id: Uuid,
    pub nom: String,
    /// `enseignant`, `formee` (personne formée au recueil de la parole) ou `examinateur`.
    pub qualite: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeanceDto {
    pub id: Uuid,
    pub campagne_id: Uuid,
    pub classe_id: Uuid,
    pub classe: String,
    pub prevue_le: NaiveDate,
    pub enseignant: Option<String>,
    pub formee: Option<String>,
    /// `prevue`, `faite`, `reportee` ou `annulee`.
    pub etat: String,
    pub recueillis: Option<i32>,
    pub nominatifs: Option<i32>,
    pub preoccupants: Option<i32>,
    /// Les familles de cette classe sont informées (une classe ajoutée ensuite reste à informer).
    pub familles_informees: bool,
    /// Élèves de la classe à qui ne pas proposer le questionnaire (opposition écrite).
    pub opposes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnveloppeDto {
    pub id: Uuid,
    pub seance_id: Uuid,
    pub classe: String,
    /// `courante` ou `violence` (nominatif révélant une situation).
    pub nature: String,
    pub nombre: i32,
    pub lieu: String,
    pub scellee_le: NaiveDate,
    pub detruire_apres: NaiveDate,
    pub detruite_le: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OppositionDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub eleve: String,
    /// `papier` ou `en_ligne`.
    pub origine: String,
    pub recue_le: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntretienDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub eleve: String,
    /// `questionnaire` ou `demande_eleve`.
    pub origine: String,
    pub ouvert_le: NaiveDate,
    pub fait_le: Option<NaiveDate>,
    pub suite: Option<String>,
    pub parents_informes: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CampagneDetailDto {
    pub campagne: CampagneDto,
    /// L'appelant dirige la campagne (réglages, désignations, information des familles).
    pub peut_gerer: bool,
    /// L'appelant voit et saisit les entretiens (direction, personne formée ou examinateur désigné).
    pub voit_entretiens: bool,
    pub designes: Vec<DesigneDto>,
    pub seances: Vec<SeanceDto>,
    pub oppositions: Vec<OppositionDto>,
    pub entretiens: Vec<EntretienDto>,
    pub enveloppes: Vec<EnveloppeDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FaitGraveDto {
    pub id: Uuid,
    pub categorie: String,
    pub date_faits: NaiveDate,
    pub resume: String,
    /// Absente tant que le fait reste à transmettre.
    pub transmis_le: Option<NaiveDate>,
    pub reference: Option<String>,
}

/// Ce qu'un responsable voit pour un de ses enfants : la campagne annoncée et son opposition éventuelle.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CampagneFamilleDto {
    pub campagne_id: Uuid,
    pub nature: String,
    pub eleve_id: Uuid,
    pub prenom: String,
    pub passation_debut: NaiveDate,
    pub passation_fin: NaiveDate,
    /// Une opposition est enregistrée pour cet enfant.
    pub opposee: bool,
    /// L'appelant peut écrire son opposition ou retirer la sienne ici.
    pub peut_ecrire: bool,
    pub texte: String,
}

// ── Corps des requêtes ────────────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NouvelleCampagneBody {
    pub nature: String,
    pub annee: i16,
    pub passation_debut: NaiveDate,
    pub passation_fin: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesignerBody {
    pub user_id: Uuid,
    pub qualite: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NouvelleSeanceBody {
    pub classe_id: Uuid,
    pub prevue_le: NaiveDate,
    pub enseignant_user_id: Option<Uuid>,
    pub formee_user_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EtatSeanceBody {
    pub etat: String,
    pub recueillis: Option<i32>,
    pub nominatifs: Option<i32>,
    pub preoccupants: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NouvelleEnveloppeBody {
    pub seance_id: Uuid,
    pub nature: String,
    pub nombre: i32,
    pub lieu: String,
    pub scellee_le: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OppositionBody {
    pub eleve_id: Uuid,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NouvelEntretienBody {
    pub eleve_id: Uuid,
    pub origine: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntretienFaitBody {
    pub fait_le: NaiveDate,
    pub suite: String,
    pub parents_informes: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NouveauFaitGraveBody {
    pub categorie: String,
    pub date_faits: NaiveDate,
    pub resume: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransmissionFaitBody {
    pub transmis_le: NaiveDate,
    pub reference: Option<String>,
}

#[cfg(test)]
mod tests_contrat_mobile {
    use super::*;
    use std::path::PathBuf;

    /// Les fixtures lues par les applis (Kotlin et Swift) sont exactement ce que ces types sérialisent.
    /// `ENT_ECRIRE_FIXTURES=1` les réécrit.
    fn verifier(nom: &str, route: &str, statut: u16, corps: serde_json::Value) {
        let attendu = serde_json::json!({ "route": route, "statut": statut, "corps": corps });
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../contrat/mobile/prevention/{nom}.json"));
        if std::env::var("ENT_ECRIRE_FIXTURES").is_ok() {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, serde_json::to_string_pretty(&attendu).unwrap() + "\n").unwrap();
        }
        let lu: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{p:?} : {e}")),
        )
        .unwrap();
        assert_eq!(lu, attendu, "fixture prevention/{nom}");
    }

    fn jour(j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2027, 3, j).unwrap()
    }

    fn campagne() -> CampagneDto {
        CampagneDto {
            id: Uuid::from_u128(1),
            nature: "vss".into(),
            annee: 2026,
            passation_debut: jour(1),
            passation_fin: jour(12),
            familles_informees_le: Some(jour(1)),
            close: false,
        }
    }

    #[test]
    fn fixtures_des_applis() {
        let famille = vec![CampagneFamilleDto {
            campagne_id: Uuid::from_u128(1),
            nature: "vss".into(),
            eleve_id: Uuid::from_u128(2),
            prenom: "Léa".into(),
            passation_debut: jour(1),
            passation_fin: jour(12),
            opposee: false,
            peut_ecrire: true,
            texte: "Questionnaire annuel proposé en classe sur papier.".into(),
        }];
        verifier(
            "famille",
            "GET /prevention/famille",
            200,
            serde_json::to_value(famille).unwrap(),
        );
        verifier(
            "opposition",
            "POST /prevention/famille/campagnes/{id}/opposition",
            204,
            serde_json::Value::Null,
        );
        verifier(
            "retrait",
            "POST /prevention/famille/campagnes/{id}/retrait",
            204,
            serde_json::Value::Null,
        );
        verifier(
            "campagnes",
            "GET /prevention/campagnes",
            200,
            serde_json::to_value(vec![campagne()]).unwrap(),
        );
        let detail = CampagneDetailDto {
            campagne: campagne(),
            peut_gerer: false,
            voit_entretiens: false,
            designes: vec![],
            seances: vec![SeanceDto {
                id: Uuid::from_u128(3),
                campagne_id: Uuid::from_u128(1),
                classe_id: Uuid::from_u128(4),
                classe: "6e A".into(),
                prevue_le: jour(5),
                enseignant: Some("Camille Martin".into()),
                formee: Some("Sacha Petit".into()),
                etat: "faite".into(),
                recueillis: Some(24),
                nominatifs: Some(3),
                preoccupants: Some(1),
                familles_informees: true,
                opposes: vec!["Léa Durand".into()],
            }],
            oppositions: vec![],
            entretiens: vec![],
            enveloppes: vec![],
        };
        verifier(
            "campagne",
            "GET /prevention/campagnes/{id}",
            200,
            serde_json::to_value(detail).unwrap(),
        );
        verifier(
            "seance_etat",
            "POST /prevention/seances/{id}/etat",
            204,
            serde_json::Value::Null,
        );
    }
}
