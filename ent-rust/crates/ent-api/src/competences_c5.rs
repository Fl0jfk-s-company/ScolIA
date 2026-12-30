//! Routes du lot C5 du socle 22 (compétences) : attestations (types, saisie en liste, correction, lectures, alertes).
//!
//! L'autorité est `ent-db` (`competences_c5.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use ent_db::competences_c5::{
    ARenouvelerVue, AnnulerAttestation, AttestationVue, CorrigerAttestation, CreerTypeAttestation,
    HistoriqueVue, ManquanteVue, SaisirAttestations, TypeAttestationVue,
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
            "/competences/attestations/types",
            get(types).post(creer_type),
        )
        .route("/competences/attestations/types/{id}", put(regler_type))
        .route(
            "/competences/attestations/types/{id}/archive",
            post(archiver_type),
        )
        .route("/competences/attestations", post(saisir))
        .route("/competences/attestations/a-renouveler", get(a_renouveler))
        .route("/competences/attestations/manquantes", get(manquantes))
        .route("/competences/attestations/{id}", put(corriger))
        .route("/competences/attestations/{id}/annulation", post(annuler))
        .route("/competences/attestations/{id}/historique", get(historique))
        .route("/competences/attestations/{id}/document", get(document))
        .route("/eleves/{id}/attestations", get(de_l_eleve))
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

async fn types(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<TypeAttestationVue>>> {
    json(
        st.ent
            .competences_attestation_types_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn creer_type(
    State(st): State<AppState>,
    s: EntSession,
    Json(c): Json<CreerTypeAttestation>,
) -> Res<(StatusCode, Json<TypeAttestationVue>)> {
    st.ent
        .competences_attestation_type_creer_for_actor(s.etablissement_id, s.user_id, &s.role, c)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct ReglerType {
    duree_validite_mois: Option<i16>,
}

async fn regler_type(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<ReglerType>,
) -> Res<Json<TypeAttestationVue>> {
    json(
        st.ent
            .competences_attestation_type_regler_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                c.duree_validite_mois,
            )
            .await,
    )
}

async fn archiver_type(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<TypeAttestationVue>> {
    json(
        st.ent
            .competences_attestation_type_archiver_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
            )
            .await,
    )
}

async fn saisir(
    State(st): State<AppState>,
    s: EntSession,
    Json(c): Json<SaisirAttestations>,
) -> Res<(StatusCode, Json<Vec<AttestationVue>>)> {
    st.ent
        .competences_attestations_saisir_for_actor(s.etablissement_id, s.user_id, &s.role, c)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn corriger(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<CorrigerAttestation>,
) -> Res<Json<AttestationVue>> {
    json(
        st.ent
            .competences_attestation_corriger_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                c,
            )
            .await,
    )
}

async fn annuler(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<AnnulerAttestation>,
) -> Res<Json<AttestationVue>> {
    json(
        st.ent
            .competences_attestation_annuler_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                c,
            )
            .await,
    )
}

async fn historique(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<HistoriqueVue>>> {
    json(
        st.ent
            .competences_attestation_historique_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
            )
            .await,
    )
}

async fn de_l_eleve(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<AttestationVue>>> {
    json(
        st.ent
            .competences_attestations_eleve_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

#[derive(Debug, Deserialize)]
struct FiltreRenouvellement {
    dans_jours: Option<i64>,
}

async fn a_renouveler(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreRenouvellement>,
) -> Res<Json<Vec<ARenouvelerVue>>> {
    json(
        st.ent
            .competences_attestations_a_renouveler_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                f.dans_jours,
            )
            .await,
    )
}

#[derive(Debug, Deserialize)]
struct FiltreManquantes {
    type_id: Uuid,
    classe_id: Uuid,
}

async fn manquantes(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreManquantes>,
) -> Res<Json<Vec<ManquanteVue>>> {
    json(
        st.ent
            .competences_attestations_manquantes_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                f.type_id,
                f.classe_id,
            )
            .await,
    )
}

async fn document(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<axum::response::Response> {
    let (nom, octets) = st
        .ent
        .competences_attestation_document_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    crate::routes::attachment_response(octets, &nom, "application/pdf")
}
