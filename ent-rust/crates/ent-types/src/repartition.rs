//! Répartition des élèves dans les classes de l'an prochain.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CamaradeDto {
    pub eleve_id: Uuid,
    pub nom: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EleveRepDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub classe_origine: String,
    /// `M`, `F` ou vide.
    pub sexe: String,
    /// Niveau scolaire estimé par le professeur principal, de 1 à 5.
    pub niveau: Option<i16>,
    pub separer: Vec<Uuid>,
    pub avec: Vec<Uuid>,
    pub eviter: Vec<Uuid>,
    /// Classe d'arrivée proposée.
    pub classe_id: Option<Uuid>,
    pub fige: bool,
    /// Camarades que l'on peut désigner.
    pub camarades: Vec<CamaradeDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ClasseRepDto {
    pub classe_id: Uuid,
    pub code: String,
    pub capacite: i16,
    pub prete: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BilanClasseDto {
    pub classe_id: Uuid,
    pub code: String,
    pub effectif: usize,
    pub capacite: i16,
    pub filles: usize,
    pub garcons: usize,
    pub niveau_moyen: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CampagneRepDto {
    pub id: Uuid,
    pub libelle: String,
    /// `preparation`, `saisie`, `close` ou `publiee`.
    pub etat: String,
    pub ouverte_familles: bool,
    pub origines: Vec<ClasseRepDto>,
    pub arrivees: Vec<ClasseRepDto>,
    pub eleves: Vec<EleveRepDto>,
    /// Classes de départ que l'acteur renseigne.
    pub mes_classes: Vec<Uuid>,
    pub bilan: Vec<BilanClasseDto>,
    /// Séparations et souhaits non respectés, en clair (direction).
    pub alertes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ChoixClasseDto {
    pub classe_id: Uuid,
    pub code: String,
    pub annee: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EcranRepDto {
    pub administre: bool,
    /// Vue d'une famille : seuls les souhaits sont proposés.
    pub famille: bool,
    pub campagnes: Vec<CampagneRepDto>,
    pub classes: Vec<ChoixClasseDto>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CampagneRepBody {
    pub libelle: String,
    pub etat: String,
    pub ouverte_familles: bool,
    pub origines: Vec<Uuid>,
    pub arrivees: Vec<Uuid>,
    pub capacite: i16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AvisRepBody {
    pub niveau: Option<i16>,
    /// Trois élèves au plus.
    pub separer: Vec<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SouhaitsRepBody {
    pub avec: Vec<Uuid>,
    pub eviter: Vec<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlacerRepBody {
    /// `None` : rendre l'élève au calcul.
    pub classe_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PublierRepBody {
    pub confirmer: bool,
}
