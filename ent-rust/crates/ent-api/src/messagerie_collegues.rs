//! Routes de la messagerie entre membres du personnel (préfixe `/messagerie/collegues`) et clé publique des
//! notifications navigateur. Aucune règle ici : droits et cloisonnement sont dans `ent-db` (`msg_col.rs`).

use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use base64::Engine as _;
use ent_db::{
    Collaborateur, Collegue, Conversation, DetailConversation, FichierCollegue, MessageCollegue,
    NouveauMessageCollegue, NouveauSalon, PieceCollegue, ReglageColleguesSaisie,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::{attachment_response_dyn, map_db};
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

const BASE: &str = "/messagerie/collegues";

pub fn routes(limite_piece: usize) -> Router<AppState> {
    let p = |s: &str| format!("{BASE}{s}");
    Router::new()
        .route(&p("/annuaire"), get(annuaire))
        .route(&p("/reglage"), get(reglage).put(definir_reglage))
        .route(&p("/non-lus"), get(non_lus))
        .route(&p("/conversations"), get(conversations))
        .route(&p("/directes"), post(ouvrir_directe))
        .route(&p("/salons"), post(creer_salon))
        .route(
            &p("/conversations/{id}"),
            get(detail).put(modifier_salon).delete(fermer_salon),
        )
        .route(&p("/conversations/{id}/membres"), post(ajouter_membres))
        .route(
            &p("/conversations/{id}/membres/{user_id}"),
            delete(retirer_membre),
        )
        .route(
            &p("/conversations/{id}/messages"),
            get(messages).post(ecrire),
        )
        .route(&p("/conversations/{id}/lu"), post(marquer_lu))
        .route(&p("/conversations/{id}/avis"), put(regler_avis))
        .route(&p("/messages/{id}"), put(corriger).delete(retirer))
        .route(
            &p("/messages/{id}/pieces"),
            post(joindre).layer(DefaultBodyLimit::max(limite_piece)),
        )
        .route(&p("/pieces/{id}"), get(telecharger))
        .route("/devices/push/web-cle", get(cle_web))
}

fn moi(s: &EntSession) -> Collaborateur<'_> {
    Collaborateur {
        etablissement_id: s.etablissement_id,
        user_id: s.user_id,
        role: &s.role,
    }
}

#[derive(Deserialize)]
struct Recherche {
    q: Option<String>,
}
#[derive(Deserialize)]
struct Historique {
    avant: Option<Uuid>,
    limite: Option<i64>,
}
#[derive(Deserialize)]
struct Directe {
    user_id: Uuid,
}
#[derive(Deserialize)]
struct SalonBody {
    nom: String,
    #[serde(default)]
    description: String,
}
#[derive(Deserialize)]
struct Membres {
    user_ids: Vec<Uuid>,
}
#[derive(Deserialize)]
struct Lu {
    #[serde(default)]
    message_id: Option<Uuid>,
}
#[derive(Deserialize)]
struct Avis {
    avis: String,
}
#[derive(Deserialize)]
struct Correction {
    corps: String,
}
#[derive(Deserialize)]
struct PieceBody {
    nom: String,
    mime: String,
    contenu_base64: String,
}
#[derive(Serialize)]
struct Cree {
    id: Uuid,
}
#[derive(Serialize)]
struct NonLus {
    non_lus: i64,
}
#[derive(Serialize)]
struct CleWeb {
    /// `null` : notifications navigateur non configurées sur ce serveur.
    cle_publique: Option<String>,
}

async fn annuaire(
    State(st): State<AppState>,
    s: EntSession,
    Query(r): Query<Recherche>,
) -> Res<Json<Vec<Collegue>>> {
    st.ent
        .col_annuaire_for_actor(moi(&s), r.q.as_deref())
        .await
        .map(Json)
        .map_err(map_db)
}
async fn reglage(State(st): State<AppState>, s: EntSession) -> Res<Json<ReglageColleguesSaisie>> {
    st.ent
        .col_reglage_for_actor(moi(&s))
        .await
        .map(Json)
        .map_err(map_db)
}
async fn definir_reglage(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ReglageColleguesSaisie>,
) -> Res<Json<ReglageColleguesSaisie>> {
    st.ent
        .col_definir_reglage_for_actor(moi(&s), b)
        .await
        .map(Json)
        .map_err(map_db)
}
async fn non_lus(State(st): State<AppState>, s: EntSession) -> Res<Json<NonLus>> {
    let non_lus = st
        .ent
        .col_non_lus_for_actor(moi(&s))
        .await
        .map_err(map_db)?;
    Ok(Json(NonLus { non_lus }))
}
async fn conversations(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<Conversation>>> {
    st.ent
        .col_conversations_for_actor(moi(&s))
        .await
        .map(Json)
        .map_err(map_db)
}
async fn ouvrir_directe(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<Directe>,
) -> Res<Json<Conversation>> {
    st.ent
        .col_ouvrir_directe_for_actor(moi(&s), b.user_id)
        .await
        .map(Json)
        .map_err(map_db)
}
async fn creer_salon(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<NouveauSalon>,
) -> Res<(StatusCode, Json<Conversation>)> {
    let c = st
        .ent
        .col_creer_salon_for_actor(moi(&s), b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(c)))
}
async fn detail(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<DetailConversation>> {
    st.ent
        .col_detail_for_actor(moi(&s), id)
        .await
        .map(Json)
        .map_err(map_db)
}
async fn modifier_salon(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SalonBody>,
) -> Res<StatusCode> {
    st.ent
        .col_modifier_salon_for_actor(moi(&s), id, &b.nom, &b.description)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn fermer_salon(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .col_fermer_salon_for_actor(moi(&s), id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn ajouter_membres(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Membres>,
) -> Res<StatusCode> {
    st.ent
        .col_ajouter_membres_for_actor(moi(&s), id, &b.user_ids)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn retirer_membre(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, user)): Path<(Uuid, Uuid)>,
) -> Res<StatusCode> {
    st.ent
        .col_retirer_membre_for_actor(moi(&s), id, user)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn messages(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(h): Query<Historique>,
) -> Res<Json<Vec<MessageCollegue>>> {
    st.ent
        .col_messages_for_actor(moi(&s), id, h.avant, h.limite)
        .await
        .map(Json)
        .map_err(map_db)
}
async fn ecrire(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<NouveauMessageCollegue>,
) -> Res<(StatusCode, Json<Cree>)> {
    let id = st
        .ent
        .col_ecrire_for_actor(moi(&s), id, b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(Cree { id })))
}
async fn marquer_lu(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Lu>,
) -> Res<StatusCode> {
    st.ent
        .col_marquer_lu_for_actor(moi(&s), id, b.message_id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn regler_avis(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Avis>,
) -> Res<StatusCode> {
    st.ent
        .col_regler_avis_for_actor(moi(&s), id, &b.avis)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn corriger(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Correction>,
) -> Res<StatusCode> {
    st.ent
        .col_corriger_for_actor(moi(&s), id, &b.corps)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .col_retirer_for_actor(moi(&s), id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn joindre(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PieceBody>,
) -> Res<(StatusCode, Json<PieceCollegue>)> {
    let contenu = base64::engine::general_purpose::STANDARD
        .decode(b.contenu_base64.as_bytes())
        .map_err(|_| {
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                "fichier illisible".to_string(),
            )
        })?;
    let p = st
        .ent
        .col_joindre_for_actor(
            moi(&s),
            id,
            FichierCollegue {
                nom: b.nom,
                mime: b.mime,
                contenu,
            },
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(p)))
}
async fn telecharger(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Response> {
    let f = st
        .ent
        .col_telecharger_for_actor(moi(&s), id)
        .await
        .map_err(map_db)?;
    attachment_response_dyn(f.contenu, &f.nom, &f.mime)
}
async fn cle_web(State(st): State<AppState>, _s: EntSession) -> Json<CleWeb> {
    Json(CleWeb {
        cle_publique: st.ent.push().cle_publique_web(),
    })
}
