//! Certificats de parcours : routes `/parcours/…`. L'établissement et l'acteur viennent de la session ; les droits
//! sont décidés par `ent-db`. Les réponses portent des noms d'élèves : jamais gardées en cache.

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use ent_db::parcours::{Bilan, NouvelleLigne};
use ent_db::Acteur;
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res = Result<Response, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/parcours", get(lister).post(creer))
        .route("/parcours/a-traiter", get(a_traiter))
        .route("/parcours/{id}", delete(supprimer))
        .route("/parcours/{id}/certificats", get(certificats))
        .route("/parcours/{id}/eleves", post(inscrire))
        .route("/parcours/{id}/collaborateurs", post(collaborateur))
        .route("/parcours/certificats/{id}", delete(desinscrire))
        .route("/parcours/certificats/{id}/retour", post(retourner))
        .route("/parcours/lignes", post(ajouter_ligne))
        .route("/parcours/lignes/{id}", delete(retirer_ligne))
        .route("/parcours/soumission", post(soumettre))
        .route("/parcours/signature", post(signer))
        .route("/parcours/validation", post(valider))
}

fn acteur(se: &EntSession) -> Acteur<'_> {
    Acteur {
        etablissement_id: se.etablissement_id,
        user_id: se.user_id,
        role: &se.role,
    }
}

fn sans_cache(v: impl Serialize) -> Response {
    ([(header::CACHE_CONTROL, "no-store")], Json(v)).into_response()
}

async fn lister(State(s): State<AppState>, se: EntSession) -> Res {
    let a = acteur(&se);
    let gestionnaire = s.ent.parcours_est_gestionnaire(&a).await.map_err(map_db)?;
    let parcours = s.ent.parcours_lister(&a).await.map_err(map_db)?;
    Ok(sans_cache(
        json!({ "gestionnaire": gestionnaire, "parcours": parcours }),
    ))
}

#[derive(Deserialize)]
struct Nouveau {
    nom: String,
    #[serde(default)]
    description: String,
}

async fn creer(State(s): State<AppState>, se: EntSession, Json(n): Json<Nouveau>) -> Res {
    let id = s
        .ent
        .parcours_creer(&acteur(&se), &n.nom, &n.description)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(json!({ "id": id }))).into_response())
}

async fn supprimer(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res {
    let supprime = s
        .ent
        .parcours_supprimer(&acteur(&se), id)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(json!({ "supprime": supprime })))
}

async fn a_traiter(State(s): State<AppState>, se: EntSession) -> Res {
    let l = s
        .ent
        .parcours_attributions(&acteur(&se), None)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(l))
}

async fn certificats(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res {
    let l = s
        .ent
        .parcours_attributions(&acteur(&se), Some(id))
        .await
        .map_err(map_db)?;
    Ok(sans_cache(l))
}

#[derive(Deserialize)]
struct Inscription {
    classe: Option<String>,
    #[serde(default)]
    eleves: Vec<Uuid>,
}

async fn inscrire(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(i): Json<Inscription>,
) -> Res {
    let b = s
        .ent
        .parcours_inscrire(&acteur(&se), id, i.classe.as_deref(), &i.eleves)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(b))
}

#[derive(Deserialize)]
struct Collegue {
    user_id: Uuid,
}

async fn collaborateur(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<Collegue>,
) -> Res {
    s.ent
        .parcours_ajouter_collaborateur(&acteur(&se), id, c.user_id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

async fn desinscrire(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res {
    s.ent
        .parcours_desinscrire(&acteur(&se), id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

#[derive(Deserialize)]
struct Retour {
    motif: String,
}

async fn retourner(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(r): Json<Retour>,
) -> Res {
    s.ent
        .parcours_retourner(&acteur(&se), id, &r.motif)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

#[derive(Deserialize)]
struct Lignes {
    certificats: Vec<Uuid>,
    #[serde(flatten)]
    ligne: NouvelleLigne,
}

async fn ajouter_ligne(State(s): State<AppState>, se: EntSession, Json(l): Json<Lignes>) -> Res {
    let b = s
        .ent
        .parcours_ajouter_ligne(&acteur(&se), &l.certificats, &l.ligne)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(b))
}

async fn retirer_ligne(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res {
    s.ent
        .parcours_retirer_ligne(&acteur(&se), id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

#[derive(Deserialize)]
struct Lot {
    certificats: Vec<Uuid>,
    #[serde(default)]
    signataires: Vec<Uuid>,
}

async fn soumettre(State(s): State<AppState>, se: EntSession, Json(l): Json<Lot>) -> Res {
    let b: Bilan = s
        .ent
        .parcours_soumettre(&acteur(&se), &l.certificats, &l.signataires)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(b))
}

async fn signer(State(s): State<AppState>, se: EntSession, Json(l): Json<Lot>) -> Res {
    let b = s
        .ent
        .parcours_signer(&acteur(&se), &l.certificats)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(b))
}

async fn valider(State(s): State<AppState>, se: EntSession, Json(l): Json<Lot>) -> Res {
    let moteur = crate::moteur_documents::MoteurDocuments::depuis_env();
    let b = s
        .ent
        .parcours_valider(&acteur(&se), &l.certificats, &moteur.moteur())
        .await
        .map_err(map_db)?;
    Ok(sans_cache(b))
}
