//! Routes du lot EX10 du socle 38 (examens) : oraux, jurys, planning des passages, notes versionnées (EXA-280 à 289).
//!
//! L'autorité est `ent-db` (`examens_ex10.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache.
//! Aucune route d'IA : l'IA ne note jamais (R-EX27).

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use ent_db::examens_ex10::{
    DemandePlanning, JuryVue, MonPassage, NoteOralVue, NouveauJury, NouveauPassage,
    NouveauSujetOral, NouvelleNoteOral, PassageVue, PropositionPlanning, SujetOralVue,
};
use ent_db::EntDbError;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/examens/epreuves/{id}/oral/juries",
            get(juries).post(jury_creer),
        )
        .route("/examens/epreuves/{id}/oral/sujets", get(sujets))
        .route(
            "/examens/epreuves/{id}/oral/passages",
            get(passages).post(planifier),
        )
        .route("/examens/epreuves/{id}/oral/planning", post(planning))
        .route("/examens/epreuves/{id}/oral/verrou", post(verrouiller))
        .route("/examens/candidats/{id}/oral/sujet", post(sujet_declarer))
        .route(
            "/examens/candidats/{id}/oral/questions",
            post(question_deposer),
        )
        .route("/examens/oral/sujets/{id}/decision", post(sujet_decider))
        .route("/examens/oral/passages/{id}/marque", post(marquer))
        .route("/examens/oral/passages/{id}/rattrapage", post(rattrapage))
        .route("/examens/oral/passages/{id}/question", post(tirer))
        .route("/examens/oral/passages/{id}/notes", get(notes).post(noter))
        .route("/examens/oral/mes-passages", get(mes_passages))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    r
}

fn json<T: Serialize>(r: Result<T, EntDbError>) -> Res<Json<T>> {
    r.map(Json).map_err(map_db)
}

#[derive(Debug, Serialize)]
struct Cree {
    id: Uuid,
}

#[derive(Debug, Serialize)]
struct Version {
    version: i32,
}

#[derive(Debug, Serialize)]
struct Verrouilles {
    verrouilles: i64,
}

#[derive(Debug, Serialize)]
struct Question {
    question: String,
}

#[derive(Debug, Deserialize)]
struct Appliquer {
    #[serde(default)]
    appliquer: bool,
}

#[derive(Debug, Deserialize)]
struct Decision {
    valide: bool,
    motif: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Marque {
    absent: bool,
}

#[derive(Debug, Deserialize)]
struct Rattrapage {
    jury_id: Uuid,
    salle_epreuve_id: Option<Uuid>,
    debut: DateTime<Utc>,
    fin: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
struct Texte {
    texte: String,
}

async fn juries(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<JuryVue>>> {
    json(
        st.ent
            .examens_oral_juries_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn jury_creer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(n): Json<NouveauJury>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .examens_oral_jury_creer_for_actor(s.etablissement_id, s.user_id, &s.role, id, n)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn sujets(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<SujetOralVue>>> {
    json(
        st.ent
            .examens_oral_sujets_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn passages(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<PassageVue>>> {
    json(
        st.ent
            .examens_oral_passages_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn planifier(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(n): Json<NouveauPassage>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .examens_oral_passage_planifier_for_actor(s.etablissement_id, s.user_id, &s.role, id, n)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn planning(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<Appliquer>,
    Json(d): Json<DemandePlanning>,
) -> Res<Json<PropositionPlanning>> {
    json(
        st.ent
            .examens_oral_planning_proposer_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                d,
                q.appliquer,
            )
            .await,
    )
}

async fn verrouiller(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Verrouilles>> {
    st.ent
        .examens_oral_verrouiller_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(|verrouilles| Json(Verrouilles { verrouilles }))
        .map_err(map_db)
}

async fn sujet_declarer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(n): Json<NouveauSujetOral>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .examens_oral_sujet_declarer_for_actor(s.etablissement_id, s.user_id, &s.role, id, n)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn question_deposer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(t): Json<Texte>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .examens_oral_question_deposer_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            t.texte,
        )
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn sujet_decider(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<Decision>,
) -> Res<StatusCode> {
    st.ent
        .examens_oral_sujet_decider_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            d.valide,
            d.motif,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn marquer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(m): Json<Marque>,
) -> Res<StatusCode> {
    st.ent
        .examens_oral_passage_marquer_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            m.absent,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn rattrapage(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(r): Json<Rattrapage>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .examens_oral_rattrapage_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            r.jury_id,
            r.salle_epreuve_id,
            r.debut,
            r.fin,
        )
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn tirer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Question>> {
    st.ent
        .examens_oral_question_tirer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(|question| Json(Question { question }))
        .map_err(map_db)
}

async fn notes(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<NoteOralVue>>> {
    json(
        st.ent
            .examens_oral_notes_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn noter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(n): Json<NouvelleNoteOral>,
) -> Res<(StatusCode, Json<Version>)> {
    st.ent
        .examens_oral_note_saisir_for_actor(s.etablissement_id, s.user_id, &s.role, id, n)
        .await
        .map(|version| (StatusCode::CREATED, Json(Version { version })))
        .map_err(map_db)
}

async fn mes_passages(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<MonPassage>>> {
    json(
        st.ent
            .examens_oral_mes_passages_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}
