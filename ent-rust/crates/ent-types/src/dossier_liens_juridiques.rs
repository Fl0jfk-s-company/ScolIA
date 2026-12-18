//! Types JSON du socle 4, lot A4a : qualité juridique d'un lien et décisions sur l'autorité (ADM-32, ADM-35).
//!
//! Aucune règle ici : le serveur décide (droits, pièce exigée, effets). Le motif d'une décision est scellé : il n'est lu qu'avec F4
//! et n'apparaît jamais dans un événement.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// `POST /dossier/liens/{id}/decision-autorite` (`liens.juridique.gerer`).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecisionAutoriteBody {
    /// `titulaire_conjoint`, `titulaire_exclusif`, `sans_autorite`, `autorite_retiree`, `tuteur`, `delegataire`, `service_gardien`,
    /// `tiers_digne_confiance`, `representant_majeur` ou `aucune`.
    pub qualite: String,
    /// Date d'effet (défaut : aujourd'hui) ; une date future est refusée.
    #[serde(default)]
    pub effet_du: Option<NaiveDate>,
    /// Référence de la pièce (n° de jugement, d'ordonnance…) : obligatoire pour les qualités exclusive, retirée, tuteur, délégataire,
    /// service gardien et tiers digne de confiance.
    #[serde(default)]
    pub reference_piece: Option<String>,
    /// Motif (3 à 500 caractères) : scellé, lisible avec F4 seulement.
    pub motif: String,
    /// `true` : calcule les effets sans rien écrire (aperçu avant confirmation).
    #[serde(default)]
    pub apercu: bool,
    /// `correction` d'une saisie erronée ; défaut `decision`.
    #[serde(default)]
    pub correction: bool,
}

/// Effet d'une décision, en codes (jamais de motif) : `autorite_retiree`, `autorite_accordee`, `sorties_retirees`,
/// `aucun_titulaire_restant`, `autre_titulaire_a_examiner`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionAutoriteDto {
    pub lien_id: Uuid,
    /// `false` pour un aperçu.
    pub enregistree: bool,
    pub qualite_avant: String,
    pub qualite_apres: String,
    pub autorite_avant: bool,
    pub autorite_apres: bool,
    pub effets: Vec<String>,
}

/// `POST /dossier/liens/{id}/clore` (`personnes.gerer`).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CloreLienBody {
    /// Dernier jour du lien (défaut : aujourd'hui).
    #[serde(default)]
    pub date_fin: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionLienDto {
    pub id: Uuid,
    /// `decision`, `correction` ou `fin`.
    pub nature: String,
    pub qualite_avant: String,
    pub qualite_apres: String,
    pub effet_du: NaiveDate,
    pub reference_piece: Option<String>,
    /// F4 seulement.
    pub motif: Option<String>,
    pub enregistre_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoriqueLienDto {
    pub lien_id: Uuid,
    pub qualite_courante: String,
    pub decisions: Vec<DecisionLienDto>,
    /// Le lecteur n'a pas F4 : les motifs sont fermés.
    pub motifs_masques: bool,
}
