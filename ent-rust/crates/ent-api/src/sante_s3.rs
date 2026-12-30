//! Routes du lot S3a du socle 34 (santé) : PAI v2 en N-1 — registre, versions figées, signatures par partie et par
//! titulaire, opposition, ordonnances, retrait (`34_SANTE.md` §10.6, §14.6 ; SAN-171 à 193 pour leur partie N-1).
//!
//! L'autorité est `ent-db` (`sante_s3.rs` : cercle de soins, vue d'organisation de la direction, titulaires de
//! l'autorité parentale, élève). **Aucun contrôle de rôle codé en dur ici.** Chemins de santé : fermés en N-0 (R-S35).

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::sante_s3::{
    AjouterFormation, CreerPai, EnregistrerOrdonnance, LigneAChef, LigneRegistre, LigneReleve,
    LigneRentree, NouvelleVersion, Opposer, PaiVue, Reconduire, ResultatSerie, SerieItem,
    SignerPai,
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
        .route("/sante/pai-v2", post(creer))
        .route("/sante/pai-v2/registre", get(registre))
        .route("/sante/eleves/{id}/pai-v2", get(lire))
        .route("/sante/pai-v2/{id}/versions", post(version))
        .route("/sante/pai-v2/{id}/signatures", post(signer))
        .route("/sante/pai-v2/{id}/oppositions", post(opposer))
        .route(
            "/sante/pai-v2/{id}/oppositions/{opposition}/decision",
            post(decider),
        )
        .route("/sante/pai-v2/{id}/ordonnances", post(ordonnance))
        .route("/sante/pai-v2/{id}/retrait", post(retirer))
        // S3b : renouvellement, reconduction, adultes formés, tableau de rentrée, vue du chef.
        .route("/sante/pai-v2/rentree", get(rentree))
        .route("/sante/pai-v2/releve", get(releve))
        .route("/sante/pai-v2/a-signer-chef", get(a_signer_chef))
        .route("/sante/pai-v2/signatures-chef", post(signer_serie))
        .route("/sante/pai-v2/{id}/versions/recopie", post(recopier))
        .route("/sante/pai-v2/{id}/reconduction", post(reconduire))
        .route("/sante/pai-v2/{id}/reconduction/revue", post(revoir))
        .route("/sante/pai-v2/{id}/formations", post(former))
        .route(
            "/sante/pai-v2/{id}/formations/{formation}/retrait",
            post(retirer_formation),
        )
        // Réponses nominatives de santé : jamais mises en cache (navigateur, proxy).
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

async fn creer(
    State(st): State<AppState>,
    s: EntSession,
    Json(c): Json<CreerPai>,
) -> Res<(StatusCode, Json<PaiVue>)> {
    st.ent
        .sante_pai_creer_for_actor(s.etablissement_id, s.user_id, &s.role, c)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

#[derive(Deserialize)]
struct FiltreRegistre {
    #[serde(default)]
    retires: bool,
}

async fn registre(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreRegistre>,
) -> Res<Json<Vec<LigneRegistre>>> {
    json(
        st.ent
            .sante_pai_registre_for_actor(s.etablissement_id, s.user_id, &s.role, f.retires)
            .await,
    )
}

async fn lire(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Option<PaiVue>>> {
    json(
        st.ent
            .sante_pai_v2_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn version(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(n): Json<NouvelleVersion>,
) -> Res<(StatusCode, Json<PaiVue>)> {
    st.ent
        .sante_pai_version_for_actor(s.etablissement_id, s.user_id, &s.role, id, n)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn signer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(x): Json<SignerPai>,
) -> Res<Json<PaiVue>> {
    json(
        st.ent
            .sante_pai_signer_for_actor(s.etablissement_id, s.user_id, &s.role, id, x)
            .await,
    )
}

async fn opposer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(o): Json<Opposer>,
) -> Res<Json<PaiVue>> {
    json(
        st.ent
            .sante_pai_opposition_for_actor(s.etablissement_id, s.user_id, &s.role, id, o)
            .await,
    )
}

#[derive(Deserialize)]
struct Decision {
    decision: String,
}

async fn decider(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, opposition)): Path<(Uuid, Uuid)>,
    Json(d): Json<Decision>,
) -> Res<Json<PaiVue>> {
    json(
        st.ent
            .sante_pai_opposition_decider_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                opposition,
                &d.decision,
            )
            .await,
    )
}

async fn ordonnance(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(o): Json<EnregistrerOrdonnance>,
) -> Res<Json<PaiVue>> {
    json(
        st.ent
            .sante_pai_ordonnance_for_actor(s.etablissement_id, s.user_id, &s.role, id, o)
            .await,
    )
}

#[derive(Deserialize)]
struct Retrait {
    motif: String,
}

async fn retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(r): Json<Retrait>,
) -> Res<Json<PaiVue>> {
    json(
        st.ent
            .sante_pai_retirer_for_actor(s.etablissement_id, s.user_id, &s.role, id, &r.motif)
            .await,
    )
}

async fn rentree(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<LigneRentree>>> {
    json(
        st.ent
            .sante_pai_rentree_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn releve(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<LigneReleve>>> {
    json(
        st.ent
            .sante_pai_releve_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn a_signer_chef(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<LigneAChef>>> {
    json(
        st.ent
            .sante_pai_a_signer_chef_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn signer_serie(
    State(st): State<AppState>,
    s: EntSession,
    Json(items): Json<Vec<SerieItem>>,
) -> Res<Json<Vec<ResultatSerie>>> {
    json(
        st.ent
            .sante_pai_signer_chef_serie_for_actor(s.etablissement_id, s.user_id, &s.role, items)
            .await,
    )
}

async fn recopier(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<(StatusCode, Json<PaiVue>)> {
    st.ent
        .sante_pai_recopier_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn reconduire(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(r): Json<Reconduire>,
) -> Res<Json<PaiVue>> {
    json(
        st.ent
            .sante_pai_reconduire_for_actor(s.etablissement_id, s.user_id, &s.role, id, r)
            .await,
    )
}

async fn revoir(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<PaiVue>> {
    json(
        st.ent
            .sante_pai_reconduction_revoir_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn former(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(f): Json<AjouterFormation>,
) -> Res<Json<PaiVue>> {
    json(
        st.ent
            .sante_pai_formation_ajouter_for_actor(s.etablissement_id, s.user_id, &s.role, id, f)
            .await,
    )
}

async fn retirer_formation(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, formation)): Path<(Uuid, Uuid)>,
) -> Res<Json<PaiVue>> {
    json(
        st.ent
            .sante_pai_formation_retirer_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                formation,
            )
            .await,
    )
}
