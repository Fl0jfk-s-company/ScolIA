//! Sorties, côté équipe : porteur, lignes de repas, suivi des signatures et relance, fichiers joints et
//! message libre au transporteur. Seuls les champs affichés sont lus.

use ent_types::cahier::FichierDepotBody;
use ent_types::voyages::SortieDto;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct CelluleSuiviDto {
    pub code: String,
    pub etat: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct LigneSuiviSignaturesDto {
    pub participant_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub etat: String,
    pub cellules: Vec<CelluleSuiviDto>,
    pub manque: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CampagneSuiviDto {
    pub statut: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SuiviSignaturesDto {
    pub campagne: Option<CampagneSuiviDto>,
    pub lignes: Vec<LigneSuiviSignaturesDto>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SuiviRelanceDto {
    pub destinataires_comptes: i64,
    pub destinataires_sans_compte: i64,
    pub participants_concernes: i64,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PieceJointeDto {
    pub id: Uuid,
    pub categorie: String,
    pub nom: String,
    pub taille: i32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PiecesJointesDto {
    pub pieces: Vec<PieceJointeDto>,
    pub peut_gerer: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MessageTransporteurDto {
    pub destinataire: String,
    pub objet: String,
    pub corps: String,
    pub statut: Option<String>,
}

#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
pub struct ElevePartiDto {
    pub nom: String,
    pub prenom: String,
    pub classe: String,
    pub sorties: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
pub struct CommuneDto {
    pub commune: String,
    pub participations: usize,
    pub eleves: Vec<ElevePartiDto>,
}

/// Élèves partis dans l'année, par commune du foyer.
#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
pub struct RecapCommunesDto {
    pub annee_libelle: String,
    pub communes: Vec<CommuneDto>,
}

/// Transmission d'une liste nominative à un prestataire : demandée par l'organisateur, décidée par la direction.
#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
pub struct TransmissionDto {
    pub id: Uuid,
    pub raison_sociale: String,
    pub motif: String,
    pub pays_destinataire: String,
    pub nb_lignes: i32,
    pub statut: String,
    #[serde(default)]
    pub champs: Vec<String>,
}

#[derive(Clone, Debug, serde::Deserialize)]
pub struct CarteAssistanceDto {
    pub nom: Option<String>,
    pub peut_deposer: bool,
}

impl ApiClient {
    pub(crate) async fn octets_de(&self, chemin: &str) -> Result<Vec<u8>, ApiError> {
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

    /// `PUT /voyages/{id}/porteur` : attribue la sortie à un agent du personnel.
    pub async fn voyage_changer_porteur(
        &self,
        id: Uuid,
        agent: Uuid,
    ) -> Result<SortieDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/voyages/{id}/porteur"),
            Some(json!({ "agent_id": agent })),
        )
        .await
    }

    /// `PUT /voyages/{id}/restauration` : remplace les lignes et les convives extérieurs.
    pub async fn voyage_repas_ecrire(
        &self,
        id: Uuid,
        saisie: Value,
    ) -> Result<crate::RepasDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/voyages/{id}/restauration"),
            Some(saisie),
        )
        .await
    }

    /// `GET /voyages/{id}/exigences` : qui manque quoi.
    pub async fn voyage_suivi_signatures(&self, id: Uuid) -> Result<SuiviSignaturesDto, ApiError> {
        self.appel(Methode::Get, &format!("/voyages/{id}/exigences"), None)
            .await
    }

    /// `GET /voyages/{id}/suivi-signatures.csv`.
    pub async fn voyage_suivi_signatures_csv(&self, id: Uuid) -> Result<Vec<u8>, ApiError> {
        self.octets_de(&format!("/voyages/{id}/suivi-signatures.csv"))
            .await
    }

    pub async fn voyage_relance_apercu(&self, id: Uuid) -> Result<SuiviRelanceDto, ApiError> {
        self.appel(Methode::Get, &format!("/voyages/{id}/relance/apercu"), None)
            .await
    }

    /// Envoie la relance, après l'aperçu lu et confirmé.
    pub async fn voyage_relance_envoyer(&self, id: Uuid) -> Result<SuiviRelanceDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/relance"),
            Some(json!({ "confirme": true })),
        )
        .await
    }

    /// Dispense (non légale : soins, image) accordée par la direction, motivée.
    pub async fn voyage_dispenser(
        &self,
        id: Uuid,
        participant: Uuid,
        code: &str,
        motif: &str,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/exigences/{participant}/{code}/derogation"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    /// Archive ZIP des documents émis et des fichiers joints.
    pub async fn voyage_dossier_zip(&self, id: Uuid) -> Result<Vec<u8>, ApiError> {
        self.octets_de(&format!("/voyages/{id}/dossier.zip")).await
    }

    pub async fn voyage_carte_assistance(&self, id: Uuid) -> Result<CarteAssistanceDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/voyages/{id}/carte-assistance"),
            None,
        )
        .await
    }

    pub async fn voyage_carte_assistance_contenu(&self, id: Uuid) -> Result<Vec<u8>, ApiError> {
        self.octets_de(&format!("/voyages/{id}/carte-assistance/fichier"))
            .await
    }

    pub async fn voyage_carte_assistance_deposer(
        &self,
        id: Uuid,
        depot: &FichierDepotBody,
    ) -> Result<CarteAssistanceDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/voyages/{id}/carte-assistance"),
            Some(json!({
                "nom": depot.nom,
                "mime_type": depot.mime_type,
                "contenu_base64": depot.contenu_base64,
            })),
        )
        .await
    }

    pub async fn voyages_recap_communes(&self) -> Result<RecapCommunesDto, ApiError> {
        self.appel(Methode::Get, "/voyages/recap-communes", None)
            .await
    }

    pub async fn voyages_recap_communes_csv(&self) -> Result<Vec<u8>, ApiError> {
        self.octets_de("/voyages/recap-communes.csv").await
    }

    pub async fn voyages_apel_csv(&self) -> Result<Vec<u8>, ApiError> {
        self.octets_de("/voyages/apel.csv").await
    }

    pub async fn voyage_transmissions(&self, id: Uuid) -> Result<Vec<TransmissionDto>, ApiError> {
        self.appel(Methode::Get, &format!("/voyages/{id}/transmissions"), None)
            .await
    }

    pub async fn voyage_transmission_demander(
        &self,
        id: Uuid,
        prestataire: Uuid,
        champs: Vec<String>,
        motif: &str,
        pays: &str,
        confirme_hors_ue: bool,
    ) -> Result<TransmissionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/transmissions"),
            Some(
                json!({ "prestataire_id": prestataire, "champs": champs, "motif": motif,
                "pays_destinataire": pays, "confirme_hors_ue": confirme_hors_ue }),
            ),
        )
        .await
    }

    pub async fn voyage_transmission_decider(
        &self,
        id: Uuid,
        transmission: Uuid,
        accepter: bool,
        motif_refus: Option<String>,
        confirme_proteges: bool,
    ) -> Result<TransmissionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/transmissions/{transmission}/decision"),
            Some(json!({ "accepter": accepter, "motif_refus": motif_refus, "confirme_proteges": confirme_proteges })),
        )
        .await
    }

    pub async fn voyage_pieces_jointes(&self, id: Uuid) -> Result<PiecesJointesDto, ApiError> {
        self.appel(Methode::Get, &format!("/voyages/{id}/pieces-jointes"), None)
            .await
    }

    pub async fn voyage_piece_jointe_ajouter(
        &self,
        id: Uuid,
        categorie: &str,
        depot: &FichierDepotBody,
    ) -> Result<PiecesJointesDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/pieces-jointes"),
            Some(json!({
                "categorie": categorie,
                "nom": depot.nom,
                "mime_type": depot.mime_type,
                "contenu_base64": depot.contenu_base64,
            })),
        )
        .await
    }

    pub async fn voyage_piece_jointe_retirer(
        &self,
        id: Uuid,
        piece: Uuid,
    ) -> Result<PiecesJointesDto, ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/voyages/{id}/pieces-jointes/{piece}"),
            None,
        )
        .await
    }

    pub async fn voyage_piece_jointe_contenu(
        &self,
        id: Uuid,
        piece: Uuid,
    ) -> Result<Vec<u8>, ApiError> {
        self.octets_de(&format!("/voyages/{id}/pieces-jointes/{piece}"))
            .await
    }

    /// Message libre au transporteur : aperçu (`envoyer = false`) ou envoi confirmé.
    pub async fn voyage_message_transporteur(
        &self,
        id: Uuid,
        prestataire: Uuid,
        objet: &str,
        message: &str,
        envoyer: bool,
    ) -> Result<MessageTransporteurDto, ApiError> {
        let fin = if envoyer { "" } else { "/apercu" };
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/message-transporteur{fin}"),
            Some(json!({ "prestataire_id": prestataire, "objet": objet, "message": message, "confirme": envoyer })),
        )
        .await
    }
}
