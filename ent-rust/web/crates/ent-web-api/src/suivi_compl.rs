//! Compléments du socle 36 (routes d'`ent-api/src/suivi_compl.rs`) : pièces et modèles d'IP, mesures de protection
//! connues, captures, billet de sortie, notes héritées, réquisitions, service social, aide en nature, liaisons et accès
//! d'un parent ouvert par l'élève majeur. Le serveur décide de tout.

use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ModeleIpDto {
    pub numero: i32,
    pub libelle: String,
    pub texte: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MesureConnueDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub type_code: String,
    pub contact_nom: String,
    pub contact_telephone: Option<String>,
    pub contact_courriel: Option<String>,
    pub depuis: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ContactAseDto {
    pub contact_nom: String,
    pub contact_telephone: Option<String>,
    pub contact_courriel: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct NoteHeriteeDto {
    pub source: String,
    pub source_id: Uuid,
    pub eleve_id: Uuid,
    pub jour: Option<NaiveDate>,
    pub note: String,
    pub conservee_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct RequisitionDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub reference: String,
    pub autorite: String,
    pub recue_le: NaiveDate,
    pub repondue_le: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LignePerimetreDto {
    pub cercle: String,
    pub categorie: String,
    pub acces: i64,
    pub objets: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PerimetreFuiteDto {
    pub lignes: Vec<LignePerimetreDto>,
    pub eleves: Vec<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EntretienSocialDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub le: NaiveDate,
    pub duree_minutes: i32,
    pub nature_code: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AccompagnementDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub ouvert_le: NaiveDate,
    pub clos_le: Option<NaiveDate>,
    pub demarches: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SuiviSocialDto {
    pub entretiens: Vec<EntretienSocialDto>,
    pub accompagnements: Vec<AccompagnementDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AideNatureDto {
    pub id: Uuid,
    pub eleve: String,
    pub nature_code: String,
    pub quantite: i32,
    pub restant: i64,
    pub au: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ResponsableAccesDto {
    pub user_id: Uuid,
    pub nom: String,
    pub acces_id: Option<Uuid>,
}

impl ApiClient {
    pub async fn suivi_responsables_majeur(&self) -> Result<Vec<ResponsableAccesDto>, ApiError> {
        self.appel(Methode::Get, "/suivi/acces-majeur/responsables", None)
            .await
    }

    pub async fn suivi_acces_majeur_accorder(&self, titulaire: Uuid) -> Result<(), ApiError> {
        self.suivi_poster(
            "/suivi/acces-majeur",
            json!({ "titulaire_user_id": titulaire }),
        )
        .await
    }

    async fn suivi_poster(&self, chemin: &str, corps: serde_json::Value) -> Result<(), ApiError> {
        let _: serde_json::Value = self.appel(Methode::Post, chemin, Some(corps)).await?;
        Ok(())
    }

    pub async fn protection_co_redacteur(
        &self,
        dossier: Uuid,
        user_id: Uuid,
    ) -> Result<(), ApiError> {
        self.suivi_poster(
            &format!("/suivi/protection/dossiers/{dossier}/redacteurs"),
            json!({ "user_id": user_id }),
        )
        .await
    }

    pub async fn protection_relances(&self) -> Result<Vec<Uuid>, ApiError> {
        self.appel(Methode::Get, "/suivi/protection/relances", None)
            .await
    }

    pub async fn protection_piece_deposer(
        &self,
        dossier: Uuid,
        nom: &str,
        base64: &str,
    ) -> Result<(), ApiError> {
        self.suivi_poster(
            &format!("/suivi/protection/dossiers/{dossier}/pieces-fichier"),
            json!({ "nom": nom, "contenu_base64": base64 }),
        )
        .await
    }

    pub async fn protection_accuse_deposer(
        &self,
        transmission: Uuid,
        nom: &str,
        base64: &str,
    ) -> Result<(), ApiError> {
        self.suivi_poster(
            &format!("/suivi/protection/transmissions/{transmission}/accuse-fichier"),
            json!({ "nom": nom, "contenu_base64": base64 }),
        )
        .await
    }

    pub async fn protection_modele(&self, nature: &str) -> Result<Option<ModeleIpDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/suivi/protection/modeles/{nature}"),
            None,
        )
        .await
    }

    pub async fn protection_modele_charger(
        &self,
        nature: &str,
        libelle: &str,
        texte: &str,
    ) -> Result<(), ApiError> {
        self.suivi_poster(
            &format!("/suivi/protection/modeles/{nature}"),
            json!({ "libelle": libelle, "texte": texte }),
        )
        .await
    }

    pub async fn protection_mesures(&self) -> Result<Vec<MesureConnueDto>, ApiError> {
        self.appel(Methode::Get, "/suivi/protection/mesures", None)
            .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn protection_mesure_saisir(
        &self,
        eleve_id: Uuid,
        type_code: &str,
        nom: &str,
        telephone: &str,
        courriel: &str,
        depuis: NaiveDate,
    ) -> Result<(), ApiError> {
        self.suivi_poster(
            "/suivi/protection/mesures",
            json!({ "eleve_id": eleve_id, "type_code": type_code, "contact_nom": nom, "contact_telephone": telephone, "contact_courriel": courriel, "depuis": depuis }),
        )
        .await
    }

    pub async fn protection_mesure_clore(&self, id: Uuid) -> Result<(), ApiError> {
        self.suivi_poster(&format!("/suivi/protection/mesures/{id}/fin"), json!({}))
            .await
    }

    pub async fn suivi_contacts_ase(&self, eleve: Uuid) -> Result<Vec<ContactAseDto>, ApiError> {
        self.appel(Methode::Get, &format!("/suivi/contacts-ase/{eleve}"), None)
            .await
    }

    pub async fn preoccupation_captures(&self, id: Uuid) -> Result<Vec<Uuid>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/suivi/preoccupations/{id}/captures"),
            None,
        )
        .await
    }

    pub async fn preoccupation_capture_joindre(
        &self,
        id: Uuid,
        nom: &str,
        base64: &str,
    ) -> Result<(), ApiError> {
        self.suivi_poster(
            &format!("/suivi/preoccupations/{id}/captures"),
            json!({ "nom": nom, "contenu_base64": base64 }),
        )
        .await
    }

    pub async fn suivi_rdv_billet(&self, rdv: Uuid) -> Result<(), ApiError> {
        self.suivi_poster(&format!("/suivi/rdv/{rdv}/billet-sortie"), json!({}))
            .await
    }

    pub async fn suivi_heritage(&self) -> Result<Vec<NoteHeriteeDto>, ApiError> {
        self.appel(Methode::Get, "/suivi/psy/heritage", None).await
    }

    pub async fn suivi_heritage_decider(
        &self,
        source: &str,
        source_id: Uuid,
        detruire: bool,
    ) -> Result<(), ApiError> {
        self.suivi_poster(
            "/suivi/psy/heritage",
            json!({ "source": source, "source_id": source_id, "detruire": detruire }),
        )
        .await
    }

    pub async fn suivi_requisitions(&self) -> Result<Vec<RequisitionDto>, ApiError> {
        self.appel(Methode::Get, "/suivi/requisitions", None).await
    }

    pub async fn suivi_requisition_inscrire(
        &self,
        eleve_id: Uuid,
        reference: &str,
        autorite: &str,
        recue_le: NaiveDate,
    ) -> Result<(), ApiError> {
        self.suivi_poster("/suivi/requisitions", json!({ "eleve_id": eleve_id, "reference": reference, "autorite": autorite, "recue_le": recue_le })).await
    }

    pub async fn suivi_requisition_repondre(&self, id: Uuid, moyen: &str) -> Result<(), ApiError> {
        self.suivi_poster(
            &format!("/suivi/requisitions/{id}/reponse"),
            json!({ "moyen": moyen }),
        )
        .await
    }

    pub async fn suivi_fuite(
        &self,
        compte: Uuid,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<PerimetreFuiteDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/suivi/fuite/{compte}?du={du}&au={au}"),
            None,
        )
        .await
    }

    pub async fn suivi_social(&self) -> Result<SuiviSocialDto, ApiError> {
        self.appel(Methode::Get, "/suivi/social", None).await
    }

    pub async fn suivi_social_entretien(
        &self,
        eleve_id: Uuid,
        le: NaiveDate,
        duree_minutes: i32,
        nature_code: &str,
    ) -> Result<(), ApiError> {
        self.suivi_poster("/suivi/social/entretiens", json!({ "eleve_id": eleve_id, "le": le, "duree_minutes": duree_minutes, "nature_code": nature_code })).await
    }

    pub async fn suivi_social_ouvrir(&self, eleve_id: Uuid) -> Result<(), ApiError> {
        self.suivi_poster(
            "/suivi/social/accompagnements",
            json!({ "eleve_id": eleve_id }),
        )
        .await
    }

    pub async fn suivi_social_demarche(&self, id: Uuid, code: &str) -> Result<(), ApiError> {
        self.suivi_poster(
            &format!("/suivi/social/accompagnements/{id}/demarches"),
            json!({ "code": code }),
        )
        .await
    }

    pub async fn suivi_social_clore(&self, id: Uuid, motif: &str) -> Result<(), ApiError> {
        self.suivi_poster(
            &format!("/suivi/social/accompagnements/{id}/cloture"),
            json!({ "code": motif }),
        )
        .await
    }

    pub async fn suivi_aide_nature_accorder(
        &self,
        eleve_id: Uuid,
        nature_code: &str,
        quantite: i32,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<(), ApiError> {
        self.suivi_poster("/suivi/aides-nature", json!({ "eleve_id": eleve_id, "nature_code": nature_code, "quantite": quantite, "du": du, "au": au })).await
    }

    pub async fn suivi_aides_nature(&self) -> Result<Vec<AideNatureDto>, ApiError> {
        self.appel(Methode::Get, "/suivi/aides-nature/a-servir", None)
            .await
    }

    pub async fn suivi_aide_nature_remettre(
        &self,
        id: Uuid,
        quantite: i32,
    ) -> Result<(), ApiError> {
        self.suivi_poster(
            &format!("/suivi/aides-nature/{id}/remise"),
            json!({ "quantite": quantite }),
        )
        .await
    }
}
