//! Routes de protection et de modération de la messagerie (socle 16, lot M10, préfixe `/messagerie/protection`). Aucune
//! règle ici : droits, cloisonnement et journal sont dans `ent-db` (`msg_m10d.rs`, `msg_m10e.rs`, `msg_m10f.rs`).

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use ent_db::{
    CharteSupervision, ComportementOuvert, EntreeJournalSensible, FilSupervise, GelActif,
    MaRestriction, PersonneDuFil, RestrictionActive, SupervisionOuverte,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/messagerie/protection/messages/{id}/retrait",
            post(retirer_message),
        )
        .route(
            "/messagerie/protection/restrictions",
            get(restrictions).post(restreindre),
        )
        .route(
            "/messagerie/protection/restrictions/{id}",
            delete(lever_restriction),
        )
        .route(
            "/messagerie/protection/reexamens/{id}",
            post(decider_reexamen),
        )
        .route("/messagerie/protection/ma-restriction", get(ma_restriction))
        .route(
            "/messagerie/protection/ma-restriction/reexamen",
            post(demander_reexamen),
        )
        .route(
            "/messagerie/protection/charte",
            get(charte).put(attester_charte),
        )
        .route(
            "/messagerie/protection/supervision/referents/{user_id}",
            post(designer_referent).delete(retirer_referent),
        )
        .route(
            "/messagerie/protection/fils/{id}/supervision",
            post(ouvrir_supervision),
        )
        .route(
            "/messagerie/protection/supervisions/{id}",
            get(lire_supervision),
        )
        .route("/messagerie/protection/journal", get(journal))
        .route("/messagerie/protection/fils/{id}/export", post(exporter))
        .route("/messagerie/protection/fils/{id}/personnes", get(personnes))
        .route(
            "/messagerie/protection/comportements",
            get(comportements).post(signaler_comportement),
        )
        .route(
            "/messagerie/protection/comportements/{id}",
            post(traiter_comportement),
        )
        .route(
            "/messagerie/protection/fils/{id}/information-preoccupante",
            post(information_preoccupante),
        )
        .route(
            "/messagerie/protection/fils/{id}/personnel",
            put(marquer_personnel),
        )
        .route("/messagerie/protection/gels", get(gels))
        .route(
            "/messagerie/protection/gels/{fil_id}/maintien",
            post(maintenir_gel),
        )
}

#[derive(Deserialize)]
struct Motif {
    motif: String,
}
#[derive(Deserialize)]
struct Restreindre {
    user_id: Uuid,
    mode: String,
    motif: String,
    #[serde(default)]
    information: Option<String>,
}
#[derive(Deserialize)]
struct Demande {
    message: String,
}
#[derive(Deserialize)]
struct Decision {
    decision: String,
    #[serde(default)]
    motif: String,
}
#[derive(Deserialize)]
struct Charte {
    /// Référence de la version de la charte qui contient la clause ; absente : l'attestation est retirée.
    #[serde(default)]
    reference: Option<String>,
}
#[derive(Deserialize)]
struct Export {
    motif: String,
    reference: String,
}
#[derive(Deserialize)]
struct Comportement {
    vise_user_id: Uuid,
    #[serde(default)]
    fil_id: Option<Uuid>,
    motif: String,
    description: String,
}
#[derive(Deserialize)]
struct Personnel {
    personnel: bool,
}
#[derive(Serialize)]
struct Cree {
    id: Uuid,
}
#[derive(Serialize)]
struct EleveDuFil {
    eleve_id: Uuid,
}

async fn retirer_message(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Motif>,
) -> Res<StatusCode> {
    st.ent
        .retirer_par_moderation_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b.motif)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn restrictions(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<RestrictionActive>>> {
    st.ent
        .restrictions_for_actor(s.etablissement_id, &s.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn restreindre(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<Restreindre>,
) -> Res<Json<Cree>> {
    let id = st
        .ent
        .restreindre_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            b.user_id,
            &b.mode,
            &b.motif,
            b.information.as_deref(),
        )
        .await
        .map_err(map_db)?;
    Ok(Json(Cree { id }))
}

async fn lever_restriction(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Motif>,
) -> Res<StatusCode> {
    st.ent
        .lever_restriction_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b.motif)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn decider_reexamen(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Decision>,
) -> Res<StatusCode> {
    st.ent
        .decider_reexamen_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &b.decision,
            &b.motif,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn ma_restriction(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Option<MaRestriction>>> {
    st.ent
        .ma_restriction_for_actor(s.etablissement_id, s.user_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn demander_reexamen(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<Demande>,
) -> Res<StatusCode> {
    st.ent
        .demander_reexamen_for_actor(s.etablissement_id, s.user_id, &b.message)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn charte(State(st): State<AppState>, s: EntSession) -> Res<Json<Option<CharteSupervision>>> {
    st.ent
        .charte_supervision_for_actor(s.etablissement_id, &s.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn attester_charte(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<Charte>,
) -> Res<StatusCode> {
    st.ent
        .attester_charte_supervision_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            b.reference.as_deref(),
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn designer_referent(
    State(st): State<AppState>,
    s: EntSession,
    Path(user_id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .designer_referent_supervision_for_actor(s.etablissement_id, s.user_id, &s.role, user_id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn retirer_referent(
    State(st): State<AppState>,
    s: EntSession,
    Path(user_id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .retirer_referent_supervision_for_actor(s.etablissement_id, s.user_id, &s.role, user_id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn ouvrir_supervision(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Motif>,
) -> Res<Json<SupervisionOuverte>> {
    st.ent
        .ouvrir_supervision_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b.motif)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn lire_supervision(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<FilSupervise>> {
    st.ent
        .lire_supervision_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn journal(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<EntreeJournalSensible>>> {
    st.ent
        .journal_sensible_for_actor(s.etablissement_id, &s.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn exporter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Export>,
) -> Res<impl IntoResponse> {
    let pdf = st
        .ent
        .exporter_fil_plainte_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &b.motif,
            &b.reference,
        )
        .await
        .map_err(map_db)?;
    // Archive quand la conversation a des pièces jointes (signature « PK »), PDF sinon.
    let (type_mime, disposition) = if pdf.starts_with(b"PK") {
        ("application/zip", "attachment; filename=\"conversation.zip\"")
    } else {
        ("application/pdf", "attachment; filename=\"conversation.pdf\"")
    };
    Ok((
        [
            (header::CONTENT_TYPE, type_mime),
            (header::CONTENT_DISPOSITION, disposition),
            (header::CACHE_CONTROL, "no-store"),
        ],
        pdf,
    ))
}

async fn personnes(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<PersonneDuFil>>> {
    st.ent
        .personnes_du_fil_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn comportements(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<ComportementOuvert>>> {
    st.ent
        .comportements_for_actor(s.etablissement_id, &s.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn signaler_comportement(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<Comportement>,
) -> Res<Json<Cree>> {
    let id = st
        .ent
        .signaler_comportement_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            b.vise_user_id,
            b.fil_id,
            &b.motif,
            &b.description,
        )
        .await
        .map_err(map_db)?;
    Ok(Json(Cree { id }))
}

async fn traiter_comportement(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Decision>,
) -> Res<StatusCode> {
    st.ent
        .traiter_comportement_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b.decision)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn information_preoccupante(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<EleveDuFil>> {
    let eleve_id = st
        .ent
        .information_preoccupante_depuis_fil_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok(Json(EleveDuFil { eleve_id }))
}

async fn marquer_personnel(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Personnel>,
) -> Res<StatusCode> {
    st.ent
        .marquer_fil_personnel_for_actor(s.etablissement_id, s.user_id, &s.role, id, b.personnel)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn gels(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<GelActif>>> {
    st.ent
        .gels_for_actor(s.etablissement_id, &s.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn maintenir_gel(
    State(st): State<AppState>,
    s: EntSession,
    Path(fil_id): Path<Uuid>,
    Json(b): Json<Motif>,
) -> Res<StatusCode> {
    st.ent
        .maintenir_gel_for_actor(s.etablissement_id, s.user_id, &s.role, fil_id, &b.motif)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}
