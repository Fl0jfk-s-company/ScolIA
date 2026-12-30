//! Discipline (socle 13, lot D10) : vigilance et pilotage. Routes `/discipline/vigilance/*`, `/discipline/alertes*`,
//! `/discipline/eleves-suivis`, `/discipline/tableau-de-bord`, `/discipline/pilotage/*` et
//! `/discipline/signalements-externes*` d'`ent-api/src/discipline_d10.rs` ; types d'`ent-types::discipline_d10`.
//! Les droits, les seuils, les raisons des alertes et le secret statistique sont décidés par le serveur.

use chrono::NaiveDate;
use ent_types::discipline_d10::*;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

/// Les routes qui répondent `204` : le corps éventuel est ignoré.
async fn sans_corps(
    c: &ApiClient,
    methode: Methode,
    chemin: &str,
    corps: Option<serde_json::Value>,
) -> Result<(), ApiError> {
    let _: serde_json::Value = c.appel(methode, chemin, corps).await?;
    Ok(())
}

impl ApiClient {
    /// Liste nominative des punitions (DIS-263), en CSV ; chaque ligne est tracée par le serveur.
    pub async fn punitions_export(
        &self,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<u8>, ApiError> {
        let chemin = format!("/discipline/punitions.csv?du={du}&au={au}");
        let (statut, octets) =
            crate::transport::envoyer_octets(&self.url(&chemin), self.auth()).await?;
        if (200..300).contains(&statut) {
            Ok(octets)
        } else {
            Err(ApiError::depuis_statut(
                statut,
                String::from_utf8_lossy(&octets).into_owned(),
            ))
        }
    }

    /// `GET /discipline/vigilance/regles`.
    pub async fn vigilance_regles(&self) -> Result<Vec<RegleVigilanceDto>, ApiError> {
        self.appel(Methode::Get, "/discipline/vigilance/regles", None)
            .await
    }

    /// `POST /discipline/vigilance/regles` : régler une règle (seuil, fenêtre, activation).
    pub async fn vigilance_regler(
        &self,
        b: &ReglerVigilanceBody,
    ) -> Result<RegleVigilanceDto, ApiError> {
        self.appel(Methode::Post, "/discipline/vigilance/regles", corps(b)?)
            .await
    }

    /// `POST /discipline/vigilance/sensibilite` : réglage d'ensemble (basse, normale, haute).
    pub async fn vigilance_sensibilite(
        &self,
        sensibilite: &str,
    ) -> Result<Vec<RegleVigilanceDto>, ApiError> {
        self.appel(
            Methode::Post,
            "/discipline/vigilance/sensibilite",
            Some(json!({ "sensibilite": sensibilite })),
        )
        .await
    }

    /// `POST /discipline/vigilance/evaluation` : lancer l'évaluation à la main.
    pub async fn vigilance_evaluer(&self) -> Result<EvaluationDto, ApiError> {
        self.appel(
            Methode::Post,
            "/discipline/vigilance/evaluation",
            Some(json!({})),
        )
        .await
    }

    /// `GET /discipline/alertes` (`closes=true` : les alertes closes).
    pub async fn vigilance_alertes(
        &self,
        closes: bool,
    ) -> Result<Vec<AlerteVigilanceDto>, ApiError> {
        let chemin = if closes {
            "/discipline/alertes?closes=true"
        } else {
            "/discipline/alertes"
        };
        self.appel(Methode::Get, chemin, None).await
    }

    /// `GET /discipline/alertes/{id}` : l'alerte et les faits comptés (lecture journalisée).
    pub async fn vigilance_alerte(&self, id: Uuid) -> Result<AlerteDetailDto, ApiError> {
        self.appel(Methode::Get, &format!("/discipline/alertes/{id}"), None)
            .await
    }

    /// `POST /discipline/alertes/{id}/prise-en-charge`.
    pub async fn vigilance_prendre_en_charge(&self, id: Uuid) -> Result<(), ApiError> {
        sans_corps(
            self,
            Methode::Post,
            &format!("/discipline/alertes/{id}/prise-en-charge"),
            Some(json!({})),
        )
        .await
    }

    /// `POST /discipline/alertes/{id}/cloture` : suite choisie dans une liste fermée.
    pub async fn vigilance_clore(&self, id: Uuid, cloture: &str) -> Result<(), ApiError> {
        sans_corps(
            self,
            Methode::Post,
            &format!("/discipline/alertes/{id}/cloture"),
            Some(json!({ "cloture": cloture })),
        )
        .await
    }

    /// `GET /discipline/eleves-suivis`.
    pub async fn vigilance_eleves_suivis(&self) -> Result<Vec<EleveSuiviDto>, ApiError> {
        self.appel(Methode::Get, "/discipline/eleves-suivis", None)
            .await
    }

    /// `POST /discipline/eleves/{id}/suivre`.
    pub async fn vigilance_suivre(
        &self,
        eleve: Uuid,
        jours: Option<i64>,
    ) -> Result<EleveSuiviDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/eleves/{eleve}/suivre"),
            Some(json!({ "jours": jours })),
        )
        .await
    }

    /// `POST /discipline/eleves-suivis/{id}/arret`.
    pub async fn vigilance_arreter_suivi(&self, id: Uuid) -> Result<(), ApiError> {
        sans_corps(
            self,
            Methode::Post,
            &format!("/discipline/eleves-suivis/{id}/arret"),
            Some(json!({})),
        )
        .await
    }

    /// `GET /discipline/eleves/{id}/synthese-conseil?du=&au=` (dates `AAAA-MM-JJ`).
    pub async fn vigilance_synthese_conseil(
        &self,
        eleve: Uuid,
        du: &str,
        au: &str,
    ) -> Result<SyntheseConseilDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/discipline/eleves/{eleve}/synthese-conseil?du={du}&au={au}"),
            None,
        )
        .await
    }

    /// `GET /discipline/tableau-de-bord`.
    pub async fn vigilance_tableau_de_bord(&self) -> Result<TableauDeBordDto, ApiError> {
        self.appel(Methode::Get, "/discipline/tableau-de-bord", None)
            .await
    }

    /// `GET /discipline/pilotage/registre` (année de rentrée, sinon l'année en cours).
    pub async fn pilotage_registre(
        &self,
        annee: Option<i32>,
    ) -> Result<Vec<LigneRegistreDto>, ApiError> {
        self.appel(
            Methode::Get,
            &avec_annee("/discipline/pilotage/registre", annee),
            None,
        )
        .await
    }

    /// `GET /discipline/pilotage/bilan-ca`.
    pub async fn pilotage_bilan_ca(&self, annee: Option<i32>) -> Result<BilanCaDto, ApiError> {
        self.appel(
            Methode::Get,
            &avec_annee("/discipline/pilotage/bilan-ca", annee),
            None,
        )
        .await
    }

    /// `GET /discipline/pilotage/indicateurs?du=&au=`.
    pub async fn pilotage_indicateurs(
        &self,
        du: &str,
        au: &str,
    ) -> Result<IndicateursDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/discipline/pilotage/indicateurs?du={du}&au={au}"),
            None,
        )
        .await
    }

    /// `GET /discipline/pilotage/harcelement`.
    pub async fn pilotage_harcelement(
        &self,
        annee: Option<i32>,
    ) -> Result<BilanHarcelementDto, ApiError> {
        self.appel(
            Methode::Get,
            &avec_annee("/discipline/pilotage/harcelement", annee),
            None,
        )
        .await
    }

    /// `GET /discipline/signalements-externes`.
    pub async fn signalements_externes(&self) -> Result<Vec<SignalementExterneDto>, ApiError> {
        self.appel(Methode::Get, "/discipline/signalements-externes", None)
            .await
    }

    /// `POST /discipline/signalements-externes` : tracer (profil direction ; rien n'est envoyé).
    pub async fn signalement_externe_tracer(
        &self,
        b: &TracerSignalementBody,
    ) -> Result<SignalementExterneDto, ApiError> {
        self.appel(
            Methode::Post,
            "/discipline/signalements-externes",
            corps(b)?,
        )
        .await
    }

    /// `GET /discipline/signalements-externes/rappels`.
    pub async fn signalements_rappels(&self) -> Result<Vec<RappelFaitsEtablissementDto>, ApiError> {
        self.appel(
            Methode::Get,
            "/discipline/signalements-externes/rappels",
            None,
        )
        .await
    }
}

fn avec_annee(chemin: &str, annee: Option<i32>) -> String {
    match annee {
        Some(a) => format!("{chemin}?annee={a}"),
        None => chemin.to_string(),
    }
}
