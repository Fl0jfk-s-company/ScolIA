//! Recherche dans les espaces, commentaires sous un document, signalements et modération (socle 32 ET6).

use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct ResultatRecherche {
    pub id: Uuid,
    pub dossier: bool,
    pub espace_id: Uuid,
    pub espace_libelle: String,
    pub dossier_parent_id: Option<Uuid>,
    pub nom: String,
    pub modifie_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Commentaire {
    pub id: Uuid,
    pub parent_id: Option<Uuid>,
    pub auteur_nom: String,
    pub texte: Option<String>,
    /// `visible`, `masque` ou `retire_auteur`.
    pub etat: String,
    pub cree_le: DateTime<Utc>,
    pub a_moi: bool,
    pub alerte: bool,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct FilCommentaires {
    pub ouverts: bool,
    pub peut_commenter: bool,
    pub peut_moderer: bool,
    pub commentaires: Vec<Commentaire>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Signalement {
    pub id: Uuid,
    pub espace_libelle: String,
    pub element_nom: String,
    pub cible_type: String,
    pub extrait: Option<String>,
    pub contenu_auteur_nom: String,
    pub signale_par_nom: String,
    pub motif: String,
    pub detail: Option<String>,
    pub etat: String,
    pub cree_le: DateTime<Utc>,
    /// Une décision m'est demandée.
    pub a_traiter: bool,
    /// Je suis l'auteur du contenu signalé : je ne peux pas classer.
    pub me_concerne: bool,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct ReglageModeration {
    pub mots_alerte: String,
    pub par_defaut: bool,
    pub peut_regler: bool,
}

fn encoder(q: &str) -> String {
    q.bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            b => format!("%{b:02X}"),
        })
        .collect()
}

impl ApiClient {
    pub async fn espaces_rechercher(&self, q: &str) -> Result<Vec<ResultatRecherche>, ApiError> {
        let chemin = format!("/espaces/recherche?q={}", encoder(q));
        self.appel(Methode::Get, &chemin, None).await
    }

    pub async fn espaces_commentaires(&self, element: Uuid) -> Result<FilCommentaires, ApiError> {
        let chemin = format!("/espaces/elements/{element}/commentaires");
        self.appel(Methode::Get, &chemin, None).await
    }

    pub async fn espaces_commenter(
        &self,
        element: Uuid,
        texte: &str,
        parent: Option<Uuid>,
    ) -> Result<Uuid, ApiError> {
        let chemin = format!("/espaces/elements/{element}/commentaires");
        let corps = json!({ "texte": texte, "parent_id": parent });
        self.appel(Methode::Post, &chemin, Some(corps)).await
    }

    /// Joindre un document à un travail, à sa remise ou à un message (copie figée).
    pub async fn espaces_joindre(
        &self,
        element: Uuid,
        vers: &str,
        cible: Uuid,
    ) -> Result<(), ApiError> {
        let chemin = format!("/espaces/elements/{element}/joindre");
        self.appel(
            Methode::Post,
            &chemin,
            Some(json!({ "vers": vers, "cible_id": cible })),
        )
        .await
    }

    pub async fn espaces_commentaire_retirer(&self, id: Uuid) -> Result<(), ApiError> {
        let chemin = format!("/espaces/commentaires/{id}/retirer");
        self.appel(Methode::Post, &chemin, None).await
    }

    /// `motif` absent : rétablir.
    pub async fn espaces_commentaire_masquer(
        &self,
        id: Uuid,
        motif: Option<&str>,
    ) -> Result<(), ApiError> {
        let chemin = format!("/espaces/commentaires/{id}/moderation");
        self.appel(Methode::Post, &chemin, Some(json!({ "motif": motif })))
            .await
    }

    /// `motif` absent : rétablir.
    pub async fn espaces_element_masquer(
        &self,
        element: Uuid,
        motif: Option<&str>,
    ) -> Result<(), ApiError> {
        let chemin = format!("/espaces/elements/{element}/moderation");
        self.appel(Methode::Post, &chemin, Some(json!({ "motif": motif })))
            .await
    }

    pub async fn espaces_commentaires_regler(
        &self,
        espace: Uuid,
        ouverts: bool,
    ) -> Result<(), ApiError> {
        let chemin = format!("/espaces/{espace}/commentaires");
        self.appel(Methode::Post, &chemin, Some(json!({ "ouverts": ouverts })))
            .await
    }

    pub async fn espaces_geles(&self, espace: Uuid) -> Result<Vec<Uuid>, ApiError> {
        let chemin = format!("/espaces/{espace}/geles");
        self.appel(Methode::Get, &chemin, None).await
    }

    pub async fn espaces_geler(
        &self,
        espace: Uuid,
        personne: Uuid,
        gele: bool,
    ) -> Result<(), ApiError> {
        let chemin = format!("/espaces/{espace}/geles/{personne}");
        self.appel(Methode::Put, &chemin, Some(json!({ "gele": gele })))
            .await
    }

    /// `cible` : `element` ou `commentaire`.
    pub async fn espaces_signaler(
        &self,
        cible: &str,
        id: Uuid,
        motif: &str,
        detail: &str,
    ) -> Result<(), ApiError> {
        let corps =
            json!({ "cible_type": cible, "cible_id": id, "motif": motif, "detail": detail });
        self.appel(Methode::Post, "/espaces/signalements", Some(corps))
            .await
    }

    pub async fn espaces_signalements(&self) -> Result<Vec<Signalement>, ApiError> {
        self.appel(Methode::Get, "/espaces/signalements", None)
            .await
    }

    /// `decision` : `classer`, `masquer` ou `transmettre`.
    pub async fn espaces_signalement_traiter(
        &self,
        id: Uuid,
        decision: &str,
    ) -> Result<(), ApiError> {
        let chemin = format!("/espaces/signalements/{id}/traiter");
        self.appel(
            Methode::Post,
            &chemin,
            Some(json!({ "decision": decision })),
        )
        .await
    }

    pub async fn espaces_moderation_reglage(&self) -> Result<ReglageModeration, ApiError> {
        self.appel(Methode::Get, "/espaces/moderation/reglage", None)
            .await
    }

    pub async fn espaces_moderation_regler(&self, mots: &str) -> Result<(), ApiError> {
        let corps = json!({ "mots_alerte": mots });
        self.appel(Methode::Put, "/espaces/moderation/reglage", Some(corps))
            .await
    }
}
