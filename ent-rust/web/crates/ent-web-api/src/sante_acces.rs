//! Accès à la santé (socle 34, lot S1) : journal des accès et accusé d'une urgence, ouverture en urgence de la
//! fiche minimale, accès rouverts par l'élève majeur. Routes d'`ent-api/src/sante_s1.rs`. Qui peut lire ou écrire
//! est décidé par le serveur ; ses types vivent dans `ent-db`, on en lit ici la forme JSON.

use chrono::{DateTime, Utc};
use ent_types::sante::FicheUrgenceDto;
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

/// Une lecture de santé tracée : aucun contenu.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct AccesSante {
    pub id: Uuid,
    pub lecteur_id: Uuid,
    pub casquette: String,
    pub categorie: String,
    pub eleve_id: Option<Uuid>,
    /// `ecran` ou `urgence`.
    pub contexte: String,
    pub motif_urgence: Option<String>,
    pub seuil_depasse: bool,
    pub vu_le: Option<DateTime<Utc>>,
    pub le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct AccesMajeur {
    pub id: Uuid,
    pub user_id: Uuid,
    pub ouvert_le: DateTime<Utc>,
    pub revoque_le: Option<DateTime<Utc>>,
}

/// Compte lié que l'élève majeur peut choisir.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct CompteLie {
    pub user_id: Uuid,
    pub nom: Option<String>,
}

impl ApiClient {
    /// `GET /sante/module/journal-acces` : la lecture est elle-même tracée.
    pub async fn sante_journal_acces(
        &self,
        eleve: Option<Uuid>,
        urgences_seulement: bool,
    ) -> Result<Vec<AccesSante>, ApiError> {
        let mut chemin = format!("/sante/module/journal-acces?urgences={urgences_seulement}");
        if let Some(e) = eleve {
            chemin.push_str(&format!("&eleve_id={e}"));
        }
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `POST /sante/module/journal-acces/{id}/accuse` (204).
    pub async fn sante_urgence_accuser(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/sante/module/journal-acces/{id}/accuse"),
            Some(json!({})),
        )
        .await
    }

    /// `POST /sante/eleves/{id}/urgence` : fiche minimale, tracée et signalée au cercle de soins.
    pub async fn sante_urgence_ouvrir(
        &self,
        eleve: Uuid,
        motif: &str,
    ) -> Result<FicheUrgenceDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/sante/eleves/{eleve}/urgence"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    pub async fn sante_majorite_comptes(&self) -> Result<Vec<CompteLie>, ApiError> {
        self.appel(Methode::Get, "/sante/majorite/comptes", None)
            .await
    }

    pub async fn sante_majorite_acces(&self) -> Result<Vec<AccesMajeur>, ApiError> {
        self.appel(Methode::Get, "/sante/majorite/acces", None)
            .await
    }

    pub async fn sante_majorite_ouvrir(&self, user_id: Uuid) -> Result<AccesMajeur, ApiError> {
        self.appel(
            Methode::Post,
            "/sante/majorite/acces",
            Some(json!({ "user_id": user_id })),
        )
        .await
    }

    /// `POST /sante/majorite/acces/{id}/revocation` (204).
    pub async fn sante_majorite_revoquer(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/sante/majorite/acces/{id}/revocation"),
            Some(json!({})),
        )
        .await
    }
}
