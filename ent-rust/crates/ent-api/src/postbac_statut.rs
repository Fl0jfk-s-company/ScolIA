//! Routes `/postbac/*` du socle 51, lot PBA1 (statut d'apprenant daté, PBA-102 à PBA-105). Aucune règle ici : droits
//! (`eleves.scolarite.gerer`, `eleves.lire`), chevauchement, source, scolarisation et projection sont contrôlés dans `ent-db`.
//! Le statut est une période `[du, au)` jamais réécrite : changer de statut ferme la période ouverte.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::NaiveDate;
use domain_eleve::StatutApprenant;
use ent_db::postbac_pba1::{ChangementStatut, DemandeMasse, PeriodeStatut};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/postbac/eleves/{id}/statut", get(historique).post(ouvrir))
        .route("/postbac/eleves/{id}/statut/changer", post(changer))
        .route(
            "/postbac/eleves/{id}/statut/{statut_id}/annuler",
            post(annuler),
        )
        .route("/postbac/mon-statut", get(mon_statut))
        .route("/postbac/statut/groupes", get(groupes))
        .route("/postbac/statut/masse/apercu", post(masse_apercu))
        .route("/postbac/statut/masse", post(masse_appliquer))
        .route(
            "/postbac/statut/reprise",
            get(reprise_proposer).post(reprise_appliquer),
        )
}

fn periode_json(p: &PeriodeStatut) -> Value {
    json!({"id": p.id, "eleve_id": p.eleve_id, "statut": p.statut, "du": p.du, "au": p.au, "source": p.source, "source_ref": p.source_ref})
}

fn statut_connu(code: &str) -> Res<StatutApprenant> {
    StatutApprenant::parse(code).ok_or((
        StatusCode::BAD_REQUEST,
        "statut d'apprenant inconnu".to_string(),
    ))
}

#[derive(Deserialize)]
struct ChangementBody {
    statut: String,
    date_effet: NaiveDate,
    source: String,
    source_ref: Option<Uuid>,
    motif: Option<String>,
}

fn commande(s: &EntSession, eleve: Uuid, b: ChangementBody) -> Res<ChangementStatut> {
    Ok(ChangementStatut {
        etablissement_id: s.etablissement_id,
        eleve_id: eleve,
        statut: statut_connu(&b.statut)?,
        date_effet: b.date_effet,
        source: b.source,
        source_ref: b.source_ref,
        motif: b.motif,
    })
}

async fn historique(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Value>> {
    let l = st
        .ent
        .statut_historique(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok(Json(Value::Array(l.iter().map(periode_json).collect())))
}

async fn ouvrir(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ChangementBody>,
) -> Res<(StatusCode, Json<Value>)> {
    let cmd = commande(&s, id, b)?;
    let p = st
        .ent
        .statut_ouvrir(s.user_id, &s.role, cmd)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(periode_json(&p))))
}

async fn changer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ChangementBody>,
) -> Res<Json<Value>> {
    let cmd = commande(&s, id, b)?;
    let p = st
        .ent
        .statut_changer(s.user_id, &s.role, cmd)
        .await
        .map_err(map_db)?;
    Ok(Json(periode_json(&p)))
}

#[derive(Deserialize)]
struct AnnulerBody {
    motif: Option<String>,
}

async fn annuler(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, statut_id)): Path<(Uuid, Uuid)>,
    Json(b): Json<AnnulerBody>,
) -> Res<StatusCode> {
    st.ent
        .statut_annuler_a_venir(
            s.user_id,
            &s.role,
            s.etablissement_id,
            id,
            statut_id,
            b.motif,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn reprise_proposer(State(st): State<AppState>, s: EntSession) -> Res<Json<Value>> {
    let l = st
        .ent
        .statut_proposer_reprise(s.etablissement_id, s.user_id, &s.role)
        .await
        .map_err(map_db)?;
    Ok(Json(Value::Array(
        l.iter()
            .map(|p| {
                json!({"eleve_id": p.eleve_id, "inscription_id": p.inscription_id, "statut_colonne": p.statut_colonne,
                    "statut_propose": p.statut_propose, "du": p.du})
            })
            .collect(),
    )))
}

#[derive(Deserialize)]
struct RepriseBody {
    inscription_id: Uuid,
    /// Absent : le serveur applique la proposition ; obligatoire pour « autre » (jamais converti seul).
    statut: Option<String>,
    motif: Option<String>,
}

async fn reprise_appliquer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<RepriseBody>,
) -> Res<(StatusCode, Json<Value>)> {
    let choix = b.statut.as_deref().map(statut_connu).transpose()?;
    let p = st
        .ent
        .statut_appliquer_reprise(
            s.user_id,
            &s.role,
            s.etablissement_id,
            b.inscription_id,
            choix,
            b.motif,
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(periode_json(&p))))
}

/// Libre-service de l'apprenant : ses propres périodes, sans droit de catalogue (le service lit son compte élève).
async fn mon_statut(State(st): State<AppState>, s: EntSession) -> Res<Json<Value>> {
    let l = st
        .ent
        .mon_statut_apprenant(s.etablissement_id, s.user_id)
        .await
        .map_err(map_db)?;
    Ok(Json(Value::Array(l.iter().map(periode_json).collect())))
}

async fn groupes(State(st): State<AppState>, s: EntSession) -> Res<Json<Value>> {
    let l = st
        .ent
        .statut_groupes(s.etablissement_id, s.user_id, &s.role)
        .await
        .map_err(map_db)?;
    Ok(Json(Value::Array(
        l.into_iter()
            .map(|(id, libelle)| json!({"id": id, "libelle": libelle}))
            .collect(),
    )))
}

/// PBA-271 : mêmes champs pour l'aperçu et la confirmation ; `empreinte` obligatoire à la confirmation seulement.
#[derive(Deserialize)]
struct MasseBody {
    #[serde(default)]
    eleve_ids: Vec<Uuid>,
    groupe_id: Option<Uuid>,
    statut: String,
    date_effet: NaiveDate,
    source: String,
    motif: Option<String>,
    empreinte: Option<String>,
}

fn demande(s: &EntSession, b: &MasseBody) -> Res<DemandeMasse> {
    Ok(DemandeMasse {
        etablissement_id: s.etablissement_id,
        eleve_ids: b.eleve_ids.clone(),
        groupe_id: b.groupe_id,
        statut: statut_connu(&b.statut)?,
        date_effet: b.date_effet,
        source: b.source.clone(),
        motif: b.motif.clone(),
    })
}

async fn masse_apercu(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<MasseBody>,
) -> Res<Json<Value>> {
    let d = demande(&s, &b)?;
    let a = st
        .ent
        .statut_masse_apercu(s.user_id, &s.role, &d)
        .await
        .map_err(map_db)?;
    let lignes: Vec<Value> = a
        .lignes
        .iter()
        .map(|l| {
            json!({"eleve_id": l.eleve_id, "libelle": l.libelle, "statut_avant": l.statut_avant, "action": l.action, "refus": l.refus})
        })
        .collect();
    Ok(Json(
        json!({"lignes": lignes, "ignores": a.ignores, "empreinte": a.empreinte}),
    ))
}

async fn masse_appliquer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<MasseBody>,
) -> Res<Json<Value>> {
    let d = demande(&s, &b)?;
    let empreinte = b.empreinte.as_deref().ok_or((
        StatusCode::BAD_REQUEST,
        "empreinte de l'aperçu obligatoire".to_string(),
    ))?;
    let n = st
        .ent
        .statut_masse_appliquer(s.user_id, &s.role, &d, empreinte)
        .await
        .map_err(map_db)?;
    Ok(Json(json!({"modifies": n})))
}
