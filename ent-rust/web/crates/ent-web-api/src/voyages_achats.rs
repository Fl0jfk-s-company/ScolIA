//! Circuit d'achat d'une sortie (socle 42, lot V0c) : annuaire des prestataires, demandes de devis,
//! devis, commandes, avenants, contacts du transporteur et file de tri des courriers. Aucune règle
//! ici : le serveur vérifie droits, états et cloisonnement. Aucune méthode n'envoie une adresse de
//! destinataire : les envois visent l'annuaire.

use ent_types::voyages_achats::{
    AchatsDto, AvenantSaisieDto, CommandeAchatDto, ContactsTransportDto, CourrierDto, DevisDto,
    DevisSaisieDto, EnvoiDto, PieceCourrierDto, PrestataireChoixDto, PrestataireDto,
    PrestataireSaisieDto,
};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

/// Réglages des sorties de l'établissement.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct ReglageSortiesDto {
    pub boite_comptabilite: Option<String>,
    pub pied_de_page: Option<String>,
    pub reponse_email: Option<String>,
    pub reponse_defaut: Option<String>,
    pub boite_restauration: Option<String>,
    pub peut_modifier_restauration: bool,
    pub relances_familles_auto: bool,
}

/// Une image déposée pour les bons pour accord.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct ImageSignatureDto {
    pub taille: i32,
    pub mime: String,
    pub depose_le: chrono::DateTime<chrono::Utc>,
}

/// Ma signature et le cachet de l'établissement.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct ImagesSignatureDto {
    pub signature: Option<ImageSignatureDto>,
    pub cachet: Option<ImageSignatureDto>,
}

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    async fn octets_achats(&self, chemin: &str) -> Result<Vec<u8>, ApiError> {
        let (statut, octets) =
            crate::transport::envoyer_octets(&self.url(chemin), self.auth()).await?;
        if (200..300).contains(&statut) {
            Ok(octets)
        } else {
            Err(ApiError::depuis_statut(
                statut,
                String::from_utf8_lossy(&octets).into_owned(),
            ))
        }
    }

    /// `GET /voyages/reglage` (direction et comptabilité).
    pub async fn voyages_reglage(&self) -> Result<ReglageSortiesDto, ApiError> {
        self.appel(Methode::Get, "/voyages/reglage", None).await
    }

    /// `GET /voyages/images-signature` (qui peut signer les devis).
    pub async fn voyages_images_signature(&self) -> Result<ImagesSignatureDto, ApiError> {
        self.appel(Methode::Get, "/voyages/images-signature", None)
            .await
    }

    /// `PUT /voyages/images-signature/{signature|cachet}`.
    pub async fn voyages_image_signature_deposer(
        &self,
        nature: &str,
        nom: &str,
        contenu_base64: &str,
    ) -> Result<ImagesSignatureDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/voyages/images-signature/{nature}"),
            Some(json!({ "nom": nom, "contenu_base64": contenu_base64 })),
        )
        .await
    }

    pub async fn voyages_image_signature_retirer(
        &self,
        nature: &str,
    ) -> Result<ImagesSignatureDto, ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/voyages/images-signature/{nature}"),
            None,
        )
        .await
    }

    /// `GET /voyages/images-signature/{nature}` : octets de l'image en cours.
    pub async fn voyages_image_signature(&self, nature: &str) -> Result<Vec<u8>, ApiError> {
        self.octets_achats(&format!("/voyages/images-signature/{nature}"))
            .await
    }

    /// `PUT /voyages/reglage/relances` : relances automatiques aux familles.
    pub async fn voyages_relances_familles(&self, actives: bool) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Put,
            "/voyages/reglage/relances",
            Some(json!({ "actives": actives })),
        )
        .await
    }

    /// `PUT /voyages/reglage` : un champ vide efface le réglage.
    pub async fn voyages_reglage_enregistrer(
        &self,
        boite_comptabilite: &str,
        pied_de_page: &str,
        reponse_email: &str,
    ) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Put,
            "/voyages/reglage",
            Some(json!({ "boite_comptabilite": boite_comptabilite, "pied_de_page": pied_de_page, "reponse_email": reponse_email })),
        )
        .await
    }

    pub async fn prestataires(&self) -> Result<Vec<PrestataireDto>, ApiError> {
        self.appel(Methode::Get, "/voyages/prestataires", None)
            .await
    }

    pub async fn prestataire_creer(
        &self,
        s: &PrestataireSaisieDto,
    ) -> Result<PrestataireDto, ApiError> {
        self.appel(Methode::Post, "/voyages/prestataires", Some(corps(s)?))
            .await
    }

    pub async fn prestataire_modifier(
        &self,
        id: Uuid,
        s: &PrestataireSaisieDto,
    ) -> Result<PrestataireDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/voyages/prestataires/{id}"),
            Some(corps(s)?),
        )
        .await
    }

    pub async fn prestataire_adresse_ajouter(
        &self,
        id: Uuid,
        email: &str,
    ) -> Result<PrestataireDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/prestataires/{id}/adresses"),
            Some(json!({ "email": email })),
        )
        .await
    }

    pub async fn prestataire_adresse_desactiver(
        &self,
        id: Uuid,
        adresse: Uuid,
    ) -> Result<PrestataireDto, ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/voyages/prestataires/{id}/adresses/{adresse}"),
            None,
        )
        .await
    }

    /// Retente les messages restés en file ; rend le nombre de messages partis.
    pub async fn voyage_envois_retenter(&self) -> Result<u64, ApiError> {
        let v: Value = self
            .appel(Methode::Post, "/voyages/envois/traiter", Some(json!({})))
            .await?;
        Ok(v["partis"].as_u64().unwrap_or(0))
    }

    pub async fn courrier_a_trier(&self) -> Result<Vec<CourrierDto>, ApiError> {
        self.appel(Methode::Get, "/voyages/courrier/tri", None)
            .await
    }

    /// `POST /voyages/courrier/eml` : dépose un message reçu. Rend vrai s'il a été rattaché d'office
    /// (`Some(true)`), placé à trier (`Some(false)`) ou déjà connu (`None`).
    pub async fn courrier_deposer_eml(
        &self,
        contenu_base64: &str,
    ) -> Result<Option<bool>, ApiError> {
        let v: Value = self
            .appel(
                Methode::Post,
                "/voyages/courrier/eml",
                Some(json!({ "contenu_base64": contenu_base64 })),
            )
            .await?;
        Ok((!v["doublon"].as_bool().unwrap_or(false)).then(|| v["statut"] == "rattache"))
    }

    pub async fn courrier_a_trier_compte(&self) -> Result<i64, ApiError> {
        let v: Value = self
            .appel(Methode::Get, "/voyages/courrier/tri/compte", None)
            .await?;
        Ok(v["a_trier"].as_i64().unwrap_or(0))
    }

    pub async fn courrier_rattacher(
        &self,
        courrier: Uuid,
        sortie: Uuid,
        prestataire: Uuid,
    ) -> Result<(), ApiError> {
        let _: Value = self
            .appel(
                Methode::Post,
                &format!("/voyages/courrier/{courrier}/rattacher"),
                Some(json!({ "sortie_id": sortie, "prestataire_id": prestataire })),
            )
            .await?;
        Ok(())
    }

    pub async fn courrier_ignorer(&self, courrier: Uuid, motif: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/courrier/{courrier}/ignorer"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    pub async fn courrier_nouveau_prestataire(
        &self,
        courrier: Uuid,
        s: &PrestataireSaisieDto,
    ) -> Result<PrestataireDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/courrier/{courrier}/nouveau-prestataire"),
            Some(corps(s)?),
        )
        .await
    }

    pub async fn courrier_pieces(&self, courrier: Uuid) -> Result<Vec<PieceCourrierDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/voyages/courrier/{courrier}/pieces"),
            None,
        )
        .await
    }

    pub async fn courrier_piece(&self, courrier: Uuid, piece: Uuid) -> Result<Vec<u8>, ApiError> {
        self.octets_achats(&format!("/voyages/courrier/{courrier}/pieces/{piece}"))
            .await
    }

    pub async fn voyage_prestataires_choix(
        &self,
        id: Uuid,
    ) -> Result<Vec<PrestataireChoixDto>, ApiError> {
        self.appel(Methode::Get, &format!("/voyages/{id}/prestataires"), None)
            .await
    }

    pub async fn voyage_achats(&self, id: Uuid) -> Result<AchatsDto, ApiError> {
        self.appel(Methode::Get, &format!("/voyages/{id}/achats"), None)
            .await
    }

    /// `confirme` : la personne a relu la liste des destinataires.
    pub async fn voyage_devis_demander(
        &self,
        id: Uuid,
        prestataires: &[Uuid],
        confirme: bool,
    ) -> Result<Vec<EnvoiDto>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/devis/demandes"),
            Some(json!({ "prestataires": prestataires, "confirme": confirme })),
        )
        .await
    }

    pub async fn voyage_devis_relancer(
        &self,
        id: Uuid,
        confirme: bool,
    ) -> Result<Vec<EnvoiDto>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/devis/relances"),
            Some(json!({ "confirme": confirme })),
        )
        .await
    }

    pub async fn voyage_devis_ajouter(
        &self,
        id: Uuid,
        s: &DevisSaisieDto,
    ) -> Result<DevisDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/devis"),
            Some(corps(s)?),
        )
        .await
    }

    pub async fn voyage_devis_montant(
        &self,
        id: Uuid,
        devis: Uuid,
        rev: i32,
        montant: &str,
    ) -> Result<DevisDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/devis/{devis}/montant"),
            Some(json!({ "rev": rev, "montant": montant })),
        )
        .await
    }

    pub async fn voyage_devis_choisir(
        &self,
        id: Uuid,
        devis: Uuid,
        rev: i32,
    ) -> Result<Vec<DevisDto>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/devis/{devis}/choisir"),
            Some(json!({ "rev": rev })),
        )
        .await
    }

    pub async fn voyage_devis_ecarter(
        &self,
        id: Uuid,
        devis: Uuid,
    ) -> Result<Vec<DevisDto>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/devis/{devis}/ecarter"),
            Some(json!({})),
        )
        .await
    }

    pub async fn voyage_devis_piece(&self, id: Uuid, devis: Uuid) -> Result<Vec<u8>, ApiError> {
        self.octets_achats(&format!("/voyages/{id}/devis/{devis}/piece"))
            .await
    }

    pub async fn voyage_commande_achat_confirmer(
        &self,
        id: Uuid,
        commande: Uuid,
        chauffeur_nom: Option<&str>,
        chauffeur_tel: Option<&str>,
    ) -> Result<CommandeAchatDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/commandes-achat/{commande}/confirmer"),
            Some(json!({ "chauffeur_nom": chauffeur_nom, "chauffeur_tel": chauffeur_tel })),
        )
        .await
    }

    pub async fn voyage_avenant(
        &self,
        id: Uuid,
        commande: Uuid,
        s: &AvenantSaisieDto,
    ) -> Result<CommandeAchatDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/commandes-achat/{commande}/avenants"),
            Some(corps(s)?),
        )
        .await
    }

    pub async fn voyage_contacts_transport(
        &self,
        id: Uuid,
    ) -> Result<Vec<ContactsTransportDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/voyages/{id}/contacts-transport"),
            None,
        )
        .await
    }
}
