//! Routes du lot OR7 du socle 37 (orientation) : Parcoursup, vœux déclarés, fiche Avenir, avis du chef (ORI-240 à 255).
//!
//! L'autorité est `ent-db` (`orientation_or7.rs`) : ScolIA prépare et trace le report, il ne transmet rien ; l'élève et la famille ne lisent
//! qu'à la date nationale. **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::orientation_fiche_suite::{
    DelegationVue, DemandeCorrectionVue, LectureVue, NouvelleDelegation, NouvelleDemandeCorrection,
    ReponseCorrection, SourceFiche,
};
use ent_db::orientation_or7::{
    AvancementFiches, AvisVue, FicheVue, LotAvis, NouveauPsupVoeu, PsupVoeuVue, ResultatFigeage,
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
            "/orientation/parcoursup/voeux",
            get(voeux).post(voeu_declarer),
        )
        .route(
            "/orientation/parcoursup/eleves/{id}/fiche/sources",
            get(sources),
        )
        .route(
            "/orientation/parcoursup/eleves/{id}/fiche/delegations",
            get(delegations).post(deleguer),
        )
        .route(
            "/orientation/parcoursup/delegations/{id}/retrait",
            post(delegation_retirer),
        )
        .route(
            "/orientation/parcoursup/eleves/{id}/fiche/lectures",
            get(lectures),
        )
        .route(
            "/orientation/parcoursup/fiche/demandes",
            get(corrections).post(correction_demander),
        )
        .route(
            "/orientation/parcoursup/fiche/demandes/{id}/reponse",
            post(correction_repondre),
        )
        .route(
            "/orientation/parcoursup/voeux/{id}/retrait",
            post(voeu_retirer),
        )
        .route("/orientation/parcoursup/fiche", get(fiche))
        .route("/orientation/parcoursup/fiches/avancement", get(avancement))
        .route("/orientation/parcoursup/fiches/figeage", post(figer))
        .route(
            "/orientation/parcoursup/eleves/{id}/fiche/valeurs",
            post(fiche_saisir),
        )
        .route(
            "/orientation/parcoursup/eleves/{id}/fiche/validation",
            post(fiche_valider),
        )
        .route(
            "/orientation/parcoursup/eleves/{id}/fiche/report",
            post(fiche_reporter),
        )
        .route(
            "/orientation/parcoursup/eleves/{id}/fiche/correction",
            post(fiche_corriger),
        )
        .route(
            "/orientation/parcoursup/avis",
            get(avis).post(avis_proposer),
        )
        .route(
            "/orientation/parcoursup/avis/lot-validation",
            post(avis_lot),
        )
        .route(
            "/orientation/parcoursup/avis/{id}/validation",
            post(avis_valider),
        )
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

fn vide(r: Result<(), EntDbError>) -> Res<StatusCode> {
    r.map(|()| StatusCode::NO_CONTENT).map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct Cible {
    eleve_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
struct Valeur {
    champ_id: Uuid,
    texte: String,
}

#[derive(Debug, Deserialize)]
struct Motif {
    motif: String,
}

#[derive(Debug, Deserialize)]
struct Proposition {
    voeu_id: Uuid,
    valeur_id: Uuid,
}

#[derive(Debug, Deserialize)]
struct Validation {
    #[serde(default)]
    relu: bool,
}

#[derive(Debug, Serialize)]
struct Cree {
    id: Uuid,
}

async fn voeux(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<Cible>,
) -> Res<Json<Vec<PsupVoeuVue>>> {
    json(
        st.ent
            .orientation_psup_voeux_for_actor(s.etablissement_id, s.user_id, &s.role, q.eleve_id)
            .await,
    )
}

async fn voeu_declarer(
    State(st): State<AppState>,
    s: EntSession,
    Json(n): Json<NouveauPsupVoeu>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .orientation_psup_voeu_declarer_for_actor(s.etablissement_id, s.user_id, &s.role, n)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn voeu_retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_psup_voeu_retirer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn fiche(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<Cible>,
) -> Res<Json<Option<FicheVue>>> {
    json(
        st.ent
            .orientation_fiche_for_actor(s.etablissement_id, s.user_id, &s.role, q.eleve_id)
            .await,
    )
}

async fn avancement(State(st): State<AppState>, s: EntSession) -> Res<Json<AvancementFiches>> {
    json(
        st.ent
            .orientation_fiches_avancement_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn figer(State(st): State<AppState>, s: EntSession) -> Res<Json<ResultatFigeage>> {
    json(
        st.ent
            .orientation_fiches_figer_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn fiche_saisir(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(v): Json<Valeur>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_fiche_saisir_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                v.champ_id,
                v.texte,
            )
            .await,
    )
}

async fn fiche_valider(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_fiche_valider_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn fiche_reporter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_fiche_reporter_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn fiche_corriger(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(m): Json<Motif>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_fiche_corriger_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                m.motif,
            )
            .await,
    )
}

async fn avis(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<Cible>,
) -> Res<Json<Vec<AvisVue>>> {
    json(
        st.ent
            .orientation_avis_eleve_for_actor(s.etablissement_id, s.user_id, &s.role, q.eleve_id)
            .await,
    )
}

async fn avis_proposer(
    State(st): State<AppState>,
    s: EntSession,
    Json(p): Json<Proposition>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .orientation_avis_proposer_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            p.voeu_id,
            p.valeur_id,
        )
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn avis_valider(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(v): Json<Validation>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_avis_valider_for_actor(s.etablissement_id, s.user_id, &s.role, id, v.relu)
            .await,
    )
}

async fn avis_lot(State(st): State<AppState>, s: EntSession) -> Res<Json<LotAvis>> {
    json(
        st.ent
            .orientation_avis_valider_lot_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn sources(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<SourceFiche>>> {
    json(
        st.ent
            .orientation_fiche_sources_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn delegations(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<DelegationVue>>> {
    json(
        st.ent
            .orientation_fiche_delegations_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn deleguer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(n): Json<NouvelleDelegation>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_fiche_deleguer_for_actor(s.etablissement_id, s.user_id, &s.role, id, n)
            .await,
    )
}

async fn delegation_retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_fiche_delegation_retirer_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
            )
            .await,
    )
}

async fn lectures(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<LectureVue>>> {
    json(
        st.ent
            .orientation_fiche_lectures_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn corrections(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<Cible>,
) -> Res<Json<Vec<DemandeCorrectionVue>>> {
    json(
        st.ent
            .orientation_fiche_corrections_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                q.eleve_id,
            )
            .await,
    )
}

async fn correction_demander(
    State(st): State<AppState>,
    s: EntSession,
    Json(n): Json<NouvelleDemandeCorrection>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_fiche_correction_demander_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                n,
            )
            .await,
    )
}

async fn correction_repondre(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(r): Json<ReponseCorrection>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_fiche_correction_repondre_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                r,
            )
            .await,
    )
}
