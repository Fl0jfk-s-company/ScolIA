//! Messagerie, protection et modération (socle 16, lot M10) : retrait, restriction et réexamen, supervision motivée,
//! journal, export pour plainte, comportement, gels. Les droits sont décidés par le serveur.

use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

const BASE: &str = "/messagerie/protection";

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DemandeReexamen {
    pub id: Uuid,
    pub message: String,
    pub demande_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct RestrictionActive {
    pub id: Uuid,
    pub user_id: Uuid,
    pub nom: String,
    pub mode: String,
    pub motif: String,
    pub information: String,
    pub pose_le: DateTime<Utc>,
    pub reexamen_le: DateTime<Utc>,
    pub a_reexaminer: bool,
    #[serde(default)]
    pub demande: Option<DemandeReexamen>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MaRestriction {
    pub mode: String,
    pub information: String,
    pub pose_le: DateTime<Utc>,
    pub demande_en_attente: bool,
    pub peut_demander: bool,
    #[serde(default)]
    pub derniere_reponse: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CharteSupervision {
    pub reference: String,
    pub attestee_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SupervisionOuverte {
    pub id: Uuid,
    pub expire_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MessageSupervise {
    pub id: Uuid,
    pub auteur: String,
    pub corps: String,
    pub envoye_le: DateTime<Utc>,
    #[serde(default)]
    pub retire_par: Option<String>,
    pub pieces: i64,
    pub empreinte: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct FilSupervise {
    pub fil_id: Uuid,
    pub sujet: String,
    pub expire_le: DateTime<Utc>,
    pub messages: Vec<MessageSupervise>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EntreeJournalSensible {
    pub id: Uuid,
    pub cree_le: DateTime<Utc>,
    pub acteur: String,
    pub fil_id: Uuid,
    pub nature: String,
    #[serde(default)]
    pub motif: Option<String>,
    #[serde(default)]
    pub reference: Option<String>,
    #[serde(default)]
    pub empreinte: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PersonneDuFil {
    pub user_id: Uuid,
    pub nom: String,
    pub cote: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ComportementOuvert {
    pub id: Uuid,
    pub signale_par: String,
    pub vise_user_id: Uuid,
    pub vise: String,
    #[serde(default)]
    pub fil_id: Option<Uuid>,
    pub motif: String,
    pub description: String,
    pub cree_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct GelActif {
    pub fil_id: Uuid,
    pub motif: String,
    pub pose_le: DateTime<Utc>,
    pub pose_par: String,
    #[serde(default)]
    pub derniere_revue: Option<DateTime<Utc>>,
    pub a_revoir: bool,
}

#[derive(Deserialize)]
struct EleveDuFil {
    eleve_id: Uuid,
}

impl ApiClient {
    pub async fn msgp_retirer_message(
        &self,
        message_id: Uuid,
        motif: &str,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("{BASE}/messages/{message_id}/retrait"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    pub async fn msgp_restrictions(&self) -> Result<Vec<RestrictionActive>, ApiError> {
        self.appel(Methode::Get, &format!("{BASE}/restrictions"), None)
            .await
    }

    pub async fn msgp_restreindre(
        &self,
        user_id: Uuid,
        mode: &str,
        motif: &str,
        information: &str,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("{BASE}/restrictions"),
                Some(json!({ "user_id": user_id, "mode": mode, "motif": motif, "information": information })),
            )
            .await?;
        Ok(())
    }

    pub async fn msgp_lever_restriction(&self, id: Uuid, motif: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("{BASE}/restrictions/{id}"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    pub async fn msgp_decider_reexamen(
        &self,
        id: Uuid,
        decision: &str,
        motif: &str,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("{BASE}/reexamens/{id}"),
            Some(json!({ "decision": decision, "motif": motif })),
        )
        .await
    }

    pub async fn msgp_ma_restriction(&self) -> Result<Option<MaRestriction>, ApiError> {
        self.appel(Methode::Get, &format!("{BASE}/ma-restriction"), None)
            .await
    }

    pub async fn msgp_demander_reexamen(&self, message: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("{BASE}/ma-restriction/reexamen"),
            Some(json!({ "message": message })),
        )
        .await
    }

    pub async fn msgp_charte(&self) -> Result<Option<CharteSupervision>, ApiError> {
        self.appel(Methode::Get, &format!("{BASE}/charte"), None)
            .await
    }

    /// `None` retire l'attestation.
    pub async fn msgp_attester_charte(&self, reference: Option<&str>) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            &format!("{BASE}/charte"),
            Some(json!({ "reference": reference })),
        )
        .await
    }

    pub async fn msgp_referent_supervision(
        &self,
        user_id: Uuid,
        retirer: bool,
    ) -> Result<(), ApiError> {
        let methode = if retirer {
            Methode::Delete
        } else {
            Methode::Post
        };
        self.appel(
            methode,
            &format!("{BASE}/supervision/referents/{user_id}"),
            None,
        )
        .await
    }

    pub async fn msgp_ouvrir_supervision(
        &self,
        fil_id: Uuid,
        motif: &str,
    ) -> Result<SupervisionOuverte, ApiError> {
        self.appel(
            Methode::Post,
            &format!("{BASE}/fils/{fil_id}/supervision"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    pub async fn msgp_lire_supervision(&self, id: Uuid) -> Result<FilSupervise, ApiError> {
        self.appel(Methode::Get, &format!("{BASE}/supervisions/{id}"), None)
            .await
    }

    pub async fn msgp_journal(&self) -> Result<Vec<EntreeJournalSensible>, ApiError> {
        self.appel(Methode::Get, &format!("{BASE}/journal"), None)
            .await
    }

    /// Le PDF d'un fil gelé, pour une plainte ou une réquisition.
    pub async fn msgp_exporter(
        &self,
        fil_id: Uuid,
        motif: &str,
        reference: &str,
    ) -> Result<Vec<u8>, ApiError> {
        let (statut, octets) = crate::transport::envoyer_octets_post(
            &self.url(&format!("{BASE}/fils/{fil_id}/export")),
            self.auth(),
            Some(json!({ "motif": motif, "reference": reference })),
        )
        .await?;
        if (200..300).contains(&statut) {
            Ok(octets)
        } else {
            Err(ApiError::depuis_statut(
                statut,
                String::from_utf8_lossy(&octets).into_owned(),
            ))
        }
    }

    pub async fn msgp_personnes(&self, fil_id: Uuid) -> Result<Vec<PersonneDuFil>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("{BASE}/fils/{fil_id}/personnes"),
            None,
        )
        .await
    }

    pub async fn msgp_comportements(&self) -> Result<Vec<ComportementOuvert>, ApiError> {
        self.appel(Methode::Get, &format!("{BASE}/comportements"), None)
            .await
    }

    pub async fn msgp_signaler_comportement(
        &self,
        vise: Uuid,
        fil_id: Option<Uuid>,
        motif: &str,
        description: &str,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("{BASE}/comportements"),
                Some(json!({ "vise_user_id": vise, "fil_id": fil_id, "motif": motif, "description": description })),
            )
            .await?;
        Ok(())
    }

    pub async fn msgp_traiter_comportement(
        &self,
        id: Uuid,
        decision: &str,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("{BASE}/comportements/{id}"),
            Some(json!({ "decision": decision })),
        )
        .await
    }

    /// Gèle le fil et rend l'élève à propos duquel rédiger la fiche.
    pub async fn msgp_information_preoccupante(&self, fil_id: Uuid) -> Result<Uuid, ApiError> {
        let r: EleveDuFil = self
            .appel(
                Methode::Post,
                &format!("{BASE}/fils/{fil_id}/information-preoccupante"),
                None,
            )
            .await?;
        Ok(r.eleve_id)
    }

    pub async fn msgp_marquer_personnel(
        &self,
        fil_id: Uuid,
        personnel: bool,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            &format!("{BASE}/fils/{fil_id}/personnel"),
            Some(json!({ "personnel": personnel })),
        )
        .await
    }

    pub async fn msgp_gels(&self) -> Result<Vec<GelActif>, ApiError> {
        self.appel(Methode::Get, &format!("{BASE}/gels"), None)
            .await
    }

    pub async fn msgp_maintenir_gel(&self, fil_id: Uuid, motif: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("{BASE}/gels/{fil_id}/maintien"),
            Some(json!({ "motif": motif })),
        )
        .await
    }
}
