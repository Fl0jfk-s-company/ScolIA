//! Groupes (socle 5, lot S6) : JSON des routes `/structure/groupes*` d'`ent-api` (types serveur :
//! `ent-db::structure_groupes`). Droits et validations côté serveur.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Un groupe : enseignement, dispositif, activité ou liste.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct GroupeDto {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub code: String,
    pub libelle: String,
    /// `enseignement`, `dispositif`, `activite`, `liste`.
    pub nature: String,
    /// Reprise : nature déduite, à revoir.
    #[serde(default)]
    pub nature_a_verifier: bool,
    #[serde(default)]
    pub offre_id: Option<Uuid>,
    #[serde(default)]
    pub capacite: Option<i32>,
    #[serde(default)]
    pub capacite_bloquante: bool,
    /// Faux pour une `liste` : aucun droit n'en découle.
    #[serde(default)]
    pub ouvre_droits: bool,
    pub ouvert_le: NaiveDate,
    /// Dernier jour du groupe (inclus) ; vide tant qu'il est ouvert.
    #[serde(default)]
    pub ferme_le: Option<NaiveDate>,
    #[serde(default)]
    pub classes: Vec<Uuid>,
    /// Effectif à la date demandée.
    #[serde(default)]
    pub effectif: i64,
}

/// Un membre d'un groupe (élève scolarisé).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MembreGroupeDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub depuis: NaiveDate,
    #[serde(default)]
    pub jusqu_a: Option<NaiveDate>,
}

/// Détail d'un groupe : le groupe, ses membres, les cours ouverts qui l'ont pour public.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct GroupeDetailDto {
    #[serde(flatten)]
    pub groupe: GroupeDto,
    #[serde(default)]
    pub membres: Vec<MembreGroupeDto>,
    #[serde(default)]
    pub cours_ouverts: Vec<Uuid>,
}

/// Corps de `POST /structure/groupes/{id}/fermer` : sans `apercu: false`, rien n'est écrit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FermerGroupeDto {
    pub a_la_date: Option<NaiveDate>,
    pub apercu: bool,
}

/// Réponse de la fermeture (aperçu ou effet) : ce qui est touché, en nombres.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct GroupeFermeDto {
    pub groupe: GroupeDto,
    #[serde(default)]
    pub membres_clos: i64,
    #[serde(default)]
    pub affectations_futures_annulees: i64,
    #[serde(default)]
    pub responsables_clos: i64,
    #[serde(default)]
    pub cours_fermes: Vec<Uuid>,
    #[serde(default)]
    pub creneaux_touches: i64,
}
