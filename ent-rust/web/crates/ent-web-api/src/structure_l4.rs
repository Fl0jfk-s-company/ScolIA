//! Socle 5 (lots S2, S3, S6, S10, S11) et socle 9 (X4) : salles indisponibles, calendrier officiel par fichier,
//! création de groupes, maquette et dotation, exports de structure.

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Indisponibilite {
    pub id: Uuid,
    pub du: DateTime<Utc>,
    pub au: DateTime<Utc>,
    pub motif_code: String,
    pub motif: Option<String>,
    pub lot_id: Option<Uuid>,
    pub annulee_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RapportIndisponibilite {
    pub indisponibilites: Vec<Indisponibilite>,
    pub creneaux_touches: i64,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Disponibilite {
    pub id: Uuid,
    pub jour_semaine: i16,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub libelle: Option<String>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct LigneImportIcs {
    pub libelle: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub etat: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RapportImportIcs {
    pub lignes: Vec<LigneImportIcs>,
    pub ajoutees: usize,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct LigneMaquette {
    pub id: Uuid,
    pub offre: String,
    pub niveau: Option<String>,
    pub heures_eleve: f64,
    pub heures_dedoublement: f64,
    pub structures: i64,
    pub besoin: f64,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct LigneDotation {
    pub id: Uuid,
    pub nature: String,
    pub heures: f64,
    pub source: Option<String>,
    pub notifiee_le: Option<NaiveDate>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct TableauHeures {
    pub maquette: Vec<LigneMaquette>,
    pub dotation: Vec<LigneDotation>,
    pub besoin_total: f64,
    pub dotation_totale: f64,
    pub ecart: f64,
    pub heures_cours: f64,
    pub cours_sans_heures: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct MaquetteSaisie {
    pub annee_id: Uuid,
    pub offre_id: Uuid,
    pub niveau_id: Option<Uuid>,
    pub heures_eleve: f64,
    pub heures_dedoublement: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ExportStructure {
    pub nom: String,
    pub contenu: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GroupePropose {
    pub code: String,
    pub libelle: String,
    pub existant: Option<Uuid>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Generation {
    pub applique: bool,
    pub groupes: Vec<GroupePropose>,
    pub crees: Vec<Uuid>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DemiGroupes {
    pub eleves_a: Vec<Uuid>,
    pub eleves_b: Vec<Uuid>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Dedoublement {
    pub applique: bool,
    pub reste_dans_a: Vec<Uuid>,
    pub passent_dans_b: Vec<Uuid>,
    pub cours_dupliques: Vec<Uuid>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PropositionsGroupe {
    pub regle_complete: bool,
    pub entrants: Vec<Uuid>,
    pub sortants: Vec<Uuid>,
    pub hors_classes_origine: Vec<Uuid>,
}

impl ApiClient {
    pub async fn indisponibilites_salle(
        &self,
        salle: Uuid,
    ) -> Result<Vec<Indisponibilite>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/structure/salles/{salle}/indisponibilites"),
            None,
        )
        .await
    }

    pub async fn declarer_indisponibilite(
        &self,
        salles: &[Uuid],
        du: DateTime<Utc>,
        au: DateTime<Utc>,
        motif_code: &str,
        motif: Option<&str>,
    ) -> Result<RapportIndisponibilite, ApiError> {
        self.appel(
            Methode::Post,
            "/structure/indisponibilites/lot",
            Some(json!({ "salles": salles, "du": du, "au": au, "motif_code": motif_code, "motif": motif })),
        )
        .await
    }

    pub async fn annuler_indisponibilite(
        &self,
        id: Uuid,
        tout_le_lot: bool,
    ) -> Result<Value, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/structure/indisponibilites/{id}/annuler"),
            Some(json!({ "tout_le_lot": tout_le_lot })),
        )
        .await
    }

    pub async fn disponibilites_salle(&self, salle: Uuid) -> Result<Vec<Disponibilite>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/structure/salles/{salle}/disponibilites"),
            None,
        )
        .await
    }

    pub async fn ajouter_disponibilite(
        &self,
        salle: Uuid,
        jour_semaine: i16,
        heure_debut: NaiveTime,
        heure_fin: NaiveTime,
    ) -> Result<Disponibilite, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/structure/salles/{salle}/disponibilites"),
            Some(json!({ "jour_semaine": jour_semaine, "heure_debut": heure_debut, "heure_fin": heure_fin })),
        )
        .await
    }

    pub async fn annuler_disponibilite(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/structure/disponibilites/{id}/annuler"),
            None,
        )
        .await
    }

    pub async fn importer_calendrier_ics(
        &self,
        annee_id: Uuid,
        texte: &str,
        apercu: bool,
    ) -> Result<RapportImportIcs, ApiError> {
        self.appel(
            Methode::Post,
            "/structure/calendrier/import-ics",
            Some(json!({ "annee_id": annee_id, "texte": texte, "apercu": apercu })),
        )
        .await
    }

    pub async fn tableau_heures(&self, annee_id: Uuid) -> Result<TableauHeures, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/structure/heures?annee_id={annee_id}"),
            None,
        )
        .await
    }

    pub async fn definir_maquette(&self, s: &MaquetteSaisie) -> Result<(), ApiError> {
        let corps = serde_json::to_value(s).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel::<()>(Methode::Post, "/structure/maquette", Some(corps))
            .await
    }

    pub async fn retirer_maquette(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(Methode::Delete, &format!("/structure/maquette/{id}"), None)
            .await
    }

    pub async fn ajouter_dotation(
        &self,
        annee_id: Uuid,
        nature: &str,
        heures: f64,
        source: Option<&str>,
    ) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            "/structure/dotation",
            Some(json!({ "annee_id": annee_id, "nature": nature, "heures": heures, "source": source })),
        )
        .await
    }

    pub async fn annuler_dotation(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/structure/dotation/{id}/annuler"),
            None,
        )
        .await
    }

    /// `quoi` : `classes`, `groupes`, `cours` ou `salles`.
    pub async fn exporter_structure(
        &self,
        annee_id: Uuid,
        quoi: &str,
    ) -> Result<ExportStructure, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/structure/exports/{quoi}?annee_id={annee_id}"),
            None,
        )
        .await
    }

    pub async fn creer_groupe_structure(&self, corps: Value) -> Result<Value, ApiError> {
        self.appel(Methode::Post, "/structure/groupes", Some(corps))
            .await
    }

    pub async fn generer_groupes(&self, corps: Value) -> Result<Generation, ApiError> {
        self.appel(Methode::Post, "/structure/groupes/generer", Some(corps))
            .await
    }

    pub async fn creer_demi_groupes(
        &self,
        classe: Uuid,
        mode: &str,
    ) -> Result<DemiGroupes, ApiError> {
        self.appel(
            Methode::Post,
            "/structure/groupes/demi-groupes",
            Some(json!({ "classe_id": classe, "mode": mode })),
        )
        .await
    }

    pub async fn dedoubler_groupe(
        &self,
        id: Uuid,
        repartition: &str,
        apercu: bool,
    ) -> Result<Dedoublement, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/structure/groupes/{id}/dedoubler"),
            Some(json!({ "repartition": repartition, "apercu": apercu })),
        )
        .await
    }

    pub async fn propositions_groupe(&self, id: Uuid) -> Result<PropositionsGroupe, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/structure/groupes/{id}/propositions"),
            None,
        )
        .await
    }

    pub async fn appliquer_regle_groupe(
        &self,
        id: Uuid,
        entrants: &[Uuid],
        sortants: &[Uuid],
    ) -> Result<Value, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/structure/groupes/{id}/regle"),
            Some(json!({ "entrants": entrants, "sortants": sortants })),
        )
        .await
    }
}
