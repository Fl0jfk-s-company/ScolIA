//! Routes du lot D13 du socle 13 : sanctions prononcées hors ScolIA (DIS-274 ; §32 n° 2). La reprise de l'ancienne
//! génération est retirée avec ses tables (lot D14).
//!
//! L'autorité est `ent-db` (`discipline_d13.rs` : action `sanctions.prononcer` du catalogue D-017 ; profil de
//! direction). **Aucun contrôle de rôle codé en dur ici.** Les codes sont lus par les listes fermées de `ent-discipline` : un code inconnu est un 422. Une sanction
//! enregistrée n'émet aucune pièce et n'envoie aucun courrier.

use axum::extract::{Query, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::NaiveDate;
use ent_db::discipline_d13::{EnregistrerSanction, SanctionEnregistree};
use ent_db::EntDbError;
use ent_discipline::{AutoriteExterne, CategorieSanction, ServiceAnnexe, Sursis};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        // Sanction prononcée hors ScolIA (DIS-274)
        .route("/discipline/sanctions-enregistrees", post(enregistrer))
        // À reporter dans Charlemagne pendant l'année de doublon (DIS-281)
        .route("/discipline/report-saisie/csv", get(report_csv))
}

fn lire<T>(champ: &str, code: &str, parse: fn(&str) -> Option<T>) -> Res<T> {
    parse(code).ok_or_else(|| (StatusCode::UNPROCESSABLE_ENTITY, format!("{champ} : valeur inconnue")))
}

fn lire_opt<T>(champ: &str, code: Option<&str>, parse: fn(&str) -> Option<T>) -> Res<Option<T>> {
    code.map(|c| lire(champ, c, parse)).transpose()
}

fn cree<T: Serialize>(r: Result<T, EntDbError>) -> Res<(StatusCode, Json<T>)> {
    r.map(|v| (StatusCode::CREATED, Json(v))).map_err(map_db)
}

#[derive(Deserialize)]
struct PeriodeReport {
    du: NaiveDate,
    au: NaiveDate,
}

async fn report_csv(State(s): State<AppState>, se: EntSession, Query(p): Query<PeriodeReport>) -> Res<Response> {
    let csv = s
        .ent
        .discipline_report_csv_for_actor(se.etablissement_id, se.user_id, &se.role, p.du, p.au)
        .await
        .map_err(map_db)?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (header::CONTENT_DISPOSITION, "attachment; filename=\"a-reporter.csv\""),
            (header::CACHE_CONTROL, "no-store"),
        ],
        csv,
    )
        .into_response())
}

/// Contenu d'une sanction prononcée hors ScolIA.
#[derive(Deserialize)]
struct ContenuSanction {
    categorie: String,
    autorite: String,
    service: Option<String>,
    duree_jours: Option<i16>,
    debut: Option<NaiveDate>,
    heures: Option<i16>,
    #[serde(default = "aucun")]
    sursis: String,
    sursis_jours: Option<i16>,
}

fn aucun() -> String {
    "aucun".into()
}

impl ContenuSanction {
    fn commande(&self, eleve_id: Uuid, decision_le: NaiveDate) -> Res<EnregistrerSanction> {
        Ok(EnregistrerSanction {
            eleve_id,
            categorie: lire("categorie", &self.categorie, CategorieSanction::parse)?,
            autorite: lire("autorite", &self.autorite, AutoriteExterne::parse)?,
            decision_le,
            service: lire_opt("service", self.service.as_deref(), ServiceAnnexe::parse)?,
            duree_jours: self.duree_jours,
            debut: self.debut,
            heures: self.heures,
            sursis: lire("sursis", &self.sursis, Sursis::parse)?,
            sursis_jours: self.sursis_jours,
        })
    }
}

#[derive(Deserialize)]
struct EnregistrerEntree {
    eleve_id: Uuid,
    decision_le: NaiveDate,
    #[serde(flatten)]
    contenu: ContenuSanction,
}

async fn enregistrer(State(st): State<AppState>, s: EntSession, Json(e): Json<EnregistrerEntree>)
    -> Res<(StatusCode, Json<SanctionEnregistree>)> {
    let cmd = e.contenu.commande(e.eleve_id, e.decision_le)?;
    cree(st.ent.discipline_enregistrer_sanction_for_actor(s.etablissement_id, s.user_id, &s.role, cmd).await)
}
