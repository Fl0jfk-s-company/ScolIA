//! Arrivée enrichie (socle 6, lot P16, PRS-116 à PRS-118) : prise de fonctions et procès-verbal d'installation, dossier d'arrivée
//! et pièces à fournir. Les pièces sont celles du module Documents : ce contrat ne fait que les présenter à l'agent.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Nature d'un engagement, en clair.
pub fn libelle_nature_engagement(code: &str) -> &'static str {
    match code {
        "titulaire" => "Titulaire",
        "stagiaire" => "Stagiaire",
        "contractuel" => "Contractuel",
        "vacataire" => "Vacataire",
        "maitre_contractuel" => "Maître contractuel",
        "maitre_agree" => "Maître agréé",
        "delegue_auxiliaire" => "Délégué auxiliaire",
        "aed" => "Assistant d'éducation",
        "aesh" => "AESH",
        "assistant_langue" => "Assistant de langue",
        "salarie_organisme" => "Salarié d'un organisme",
        "agent_collectivite" => "Agent de collectivité",
        "mis_a_disposition" => "Mis à disposition",
        "intervenant" => "Intervenant",
        "benevole" => "Bénévole",
        "service_civique" => "Service civique",
        "apprenti" => "Apprenti",
        "stagiaire_ecole" => "Stagiaire d'école",
        "a_preciser" => "Nature à préciser",
        _ => "Nature inconnue",
    }
}

/// `POST /personnels/engagements/{id}/installation` (PRS-116).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallerBody {
    /// Jour réel de prise de fonctions : ni avant le début de l'engagement, ni dans le futur.
    pub installe_le: NaiveDate,
    /// Établir aussi le procès-verbal, signé par l'agent puis par la direction.
    pub proces_verbal: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcesVerbalDto {
    pub id: Uuid,
    pub installe_le: NaiveDate,
    /// `a_signer` (l'agent), `a_contresigner` (la direction), `signe`, `refuse`, `caduc`.
    pub statut: String,
    pub etabli_le: DateTime<Utc>,
    /// Le document attend la signature de la personne qui lit.
    pub a_mon_tour: bool,
}

/// Une pièce demandée. Une pièce acceptée et encore valable n'est plus à fournir.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PieceArriveeDto {
    pub demande_id: Uuid,
    pub type_code: String,
    pub libelle: String,
    pub conseil: String,
    pub obligatoire: bool,
    pub echeance: Option<NaiveDate>,
    /// `a_fournir`, `en_analyse`, `a_controler`, `refusee`, `perimee`, `acceptee`.
    pub etat: String,
    pub piece_id: Option<Uuid>,
    /// `illisible`, `incomplet`, `perime`, `ne_correspond_pas`, `mauvais_document`, `autre`, ou `analyse` (fichier refusé).
    pub refus_motif: Option<String>,
    pub valable_jusqu_au: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypePieceArriveeDto {
    pub code: String,
    pub libelle: String,
    /// Habituelle pour cette nature d'engagement : cochée d'avance.
    pub conseillee: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DossierArriveeDto {
    pub agent_id: Uuid,
    pub agent: String,
    /// Engagement en cours, à défaut le prochain.
    pub engagement_id: Option<Uuid>,
    pub nature: Option<String>,
    pub du: Option<NaiveDate>,
    pub installe_le: Option<NaiveDate>,
    pub proces_verbal: Option<ProcesVerbalDto>,
    pub a_une_adresse: bool,
    pub a_un_contact_urgence: bool,
    pub pieces: Vec<PieceArriveeDto>,
    /// Pièces qu'on peut demander (vide pour l'agent lui-même).
    pub types: Vec<TypePieceArriveeDto>,
    /// Rien ne manque : adresse, contact d'urgence, pièces obligatoires acceptées.
    pub complet: bool,
}

/// `POST /personnels/agents/{agent}/dossier-arrivee/demandes`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DemanderPiecesBody {
    pub types: Vec<String>,
    #[serde(default)]
    pub echeance: Option<NaiveDate>,
}

/// `POST /personnels/moi/dossier-arrivee/demandes/{id}/depot` : un PDF, ou les photos des pages dans l'ordre.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeposerPieceArriveeBody {
    pub fichiers_base64: Vec<String>,
}

/// `POST /personnels/dossier-arrivee/pieces/{id}/controle`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlerPieceArriveeBody {
    pub accepter: bool,
    /// Date lue sur la pièce, quand elle en porte une.
    #[serde(default)]
    pub valable_jusqu_au: Option<NaiveDate>,
    #[serde(default)]
    pub motif: Option<String>,
    #[serde(default)]
    pub commentaire: Option<String>,
}
