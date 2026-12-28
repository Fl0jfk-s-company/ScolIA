//! Obligations légales : contrôle d'honorabilité des adultes au contact des élèves et listes aux mairies.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReglageHonorabiliteDto {
    /// Durée de validité d'un contrôle, en mois (1 à 12 : la loi impose au moins un contrôle par an).
    pub validite_mois: i16,
    /// Alerte avant l'échéance, en jours.
    pub preavis_jours: i16,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AdulteHonorabiliteDto {
    /// Compte de l'établissement, ou `None` pour un adulte saisi à la main.
    pub user_id: Option<Uuid>,
    pub personne_id: Option<Uuid>,
    pub nom: String,
    /// Rôle du compte ou catégorie de l'adulte saisi.
    pub categorie: String,
    /// `a_verifier`, `valide`, `bientot_echue`, `echue` ou `non_valide`.
    pub etat: String,
    pub verifie_le: Option<NaiveDate>,
    pub echeance: Option<NaiveDate>,
    /// `attestation` ou `rectorat`.
    pub origine: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct VerificationHonorabiliteBody {
    pub user_id: Option<Uuid>,
    pub personne_id: Option<Uuid>,
    pub statut: String,
    pub origine: String,
    pub verifie_le: NaiveDate,
    /// Absente : date de vérification + la durée réglée. Ne peut qu'être plus courte.
    pub echeance: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NouvelAdulteBody {
    pub nom: String,
    pub prenom: String,
    pub categorie: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ResponsableMairieDto {
    pub nom: String,
    pub prenom: String,
    pub adresse: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EnfantMairieDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub date_naissance: NaiveDate,
    pub lieu_naissance: String,
    pub adresse: String,
    pub responsables: Vec<ResponsableMairieDto>,
    /// Mutations seulement : `arrivee` ou `depart`, et sa date.
    pub mouvement: Option<String>,
    pub date_mouvement: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CommuneMairieDto {
    pub commune_cog: String,
    pub commune: String,
    pub enfants: Vec<EnfantMairieDto>,
    pub envoye_le: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ListeMairieDto {
    pub nature: String,
    pub periode: NaiveDate,
    /// Date limite légale (rentrée + 8 jours, ou fin du mois).
    pub echeance: Option<NaiveDate>,
    pub communes: Vec<CommuneMairieDto>,
    /// Enfants qu'aucune liste ne porte encore : à compléter avant l'envoi.
    pub sans_commune: Vec<String>,
    pub sans_naissance: Vec<String>,
    /// Adresses protégées ou dossiers confidentiels, jamais écrits dans une liste : à traiter par la direction.
    pub a_traiter_a_part: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EnvoiMairieBody {
    pub nature: String,
    pub periode: NaiveDate,
    pub commune_cog: String,
    pub envoye_le: NaiveDate,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EnvoiDdfipDto {
    /// Établissement privé sous contrat : l'obligation le concerne (régime de l'entité comptable).
    pub concerne: bool,
    /// Clôture de l'exercice.
    pub cloture: NaiveDate,
    /// Trois mois après la clôture.
    pub echeance: NaiveDate,
    pub envoye_le: Option<NaiveDate>,
    pub reference: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NoterEnvoiDdfipBody {
    pub envoye_le: NaiveDate,
    pub reference: Option<String>,
}
