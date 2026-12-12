//! Retards et billets d'entrée (socle 12, lot AS7a) : routes `/assiduite/retards*` d'`ent-api`. Le serveur décide des droits
//! (`localisation.poser` pour enregistrer, `appel.verifier` pour lire et annuler) ; l'écran affiche et transmet.

use chrono::{NaiveDate, NaiveTime};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

/// Motifs de retard proposés (codes connus du serveur).
pub const MOTIFS_RETARD: [(&str, &str); 6] = [
    ("transport", "Transport"),
    ("medical", "Rendez-vous médical"),
    ("famille", "Raison familiale"),
    ("reveil", "Réveil"),
    ("sans_motif", "Sans motif donné"),
    ("autre", "Autre"),
];

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct RetardVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    #[serde(default)]
    pub eleve_nom: String,
    pub jour: NaiveDate,
    pub arrivee: NaiveTime,
    pub minutes: i32,
    pub motif_code: String,
    pub motif_libelle: String,
    pub billet: Option<String>,
    pub lot_id: Option<Uuid>,
    pub compte: bool,
    pub lignes_corrigees: i32,
    pub annule: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LotRetards {
    pub lot_id: Uuid,
    pub libelle: String,
    pub retards: Vec<RetardVue>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EleveRetardsRepetes {
    pub eleve_id: Uuid,
    #[serde(default)]
    pub eleve_nom: String,
    pub retards: i64,
    pub minutes: i64,
}

#[derive(Serialize)]
struct BilletCorps<'a> {
    eleve_id: Uuid,
    arrivee: NaiveTime,
    motif_code: &'a str,
    minutes: Option<i32>,
}

#[derive(Serialize)]
struct LotCorps<'a> {
    eleve_ids: &'a [Uuid],
    arrivee: NaiveTime,
    libelle: &'a str,
    minutes: Option<i32>,
}

#[derive(Serialize)]
struct AnnulationCorps<'a> {
    motif: &'a str,
}

fn corps<T: Serialize>(v: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(v).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /assiduite/retards?jour=` : retards du jour (aujourd'hui par défaut).
    pub async fn retards_du_jour(
        &self,
        jour: Option<NaiveDate>,
    ) -> Result<Vec<RetardVue>, ApiError> {
        let chemin = match jour {
            Some(j) => format!("/assiduite/retards?jour={j}"),
            None => "/assiduite/retards".to_string(),
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `POST /assiduite/retards` : billet d'entrée numéroté. `minutes` n'est utile que sans séance en cours.
    pub async fn retard_enregistrer_billet(
        &self,
        eleve_id: Uuid,
        arrivee: NaiveTime,
        motif_code: &str,
        minutes: Option<i32>,
    ) -> Result<RetardVue, ApiError> {
        let c = corps(&BilletCorps {
            eleve_id,
            arrivee,
            motif_code,
            minutes,
        })?;
        self.appel(Methode::Post, "/assiduite/retards", Some(c))
            .await
    }

    /// `POST /assiduite/retards/lot` : retard collectif (transport), hors compteur, sans billet.
    pub async fn retards_enregistrer_lot(
        &self,
        eleve_ids: &[Uuid],
        arrivee: NaiveTime,
        libelle: &str,
        minutes: Option<i32>,
    ) -> Result<LotRetards, ApiError> {
        let c = corps(&LotCorps {
            eleve_ids,
            arrivee,
            libelle,
            minutes,
        })?;
        self.appel(Methode::Post, "/assiduite/retards/lot", Some(c))
            .await
    }

    /// `POST /assiduite/retards/{id}/annulation` : annulation motivée (la trace reste).
    pub async fn retard_annuler(&self, id: Uuid, motif: &str) -> Result<RetardVue, ApiError> {
        let c = corps(&AnnulationCorps { motif })?;
        self.appel(
            Methode::Post,
            &format!("/assiduite/retards/{id}/annulation"),
            Some(c),
        )
        .await
    }

    /// `GET /assiduite/retards/repetes?seuil=&jours=` : élèves à retards répétés.
    pub async fn retards_repetes(
        &self,
        seuil: i64,
        jours: i64,
    ) -> Result<Vec<EleveRetardsRepetes>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/assiduite/retards/repetes?seuil={seuil}&jours={jours}"),
            None,
        )
        .await
    }
}
