//! Routes du lot S7-min du socle 34 (santé) : volet santé d'une sortie (`34_SANTE.md` §10.7, §14.8 ; SAN-220 à 225).
//!
//! L'autorité est `ent-db` (`sante_s7.rs` : encadrants de la sortie, cercle de soins). **Aucun contrôle de rôle codé
//! en dur ici.** Chemins de santé : fermés en N-0.

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::sante_s7::{
    ContactsSortie, DecisionPai, DecisionPaiVue, FichesHorsLigne, RecapSortie, RendreTrousse,
    SaisirSecours, SecoursDeSortie, TrousseAEmporter, TrousseSortieVue,
};
use ent_db::EntDbError;
use serde::Serialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/sante/sorties/{id}/recapitulatif", get(recapitulatif))
        .route(
            "/sante/sorties/{id}/trousses/{trousse}/emportee",
            post(emporter),
        )
        .route(
            "/sante/sorties/{id}/trousses/{trousse}/retour",
            post(rendre),
        )
        .route("/sante/sorties/{id}/fiches-hors-ligne", post(fiches))
        .route("/sante/sorties/{id}/contacts-urgence", post(contacts))
        .route("/sante/sorties/{id}/cloture", post(cloturer))
        // Lot V4b : décision de participation quand un PAI conditionne la sortie, premiers secours, trousses à emporter.
        .route("/sante/sorties/{id}/pai-decisions", post(decider))
        .route("/sante/sorties/{id}/premiers-secours", post(secours))
        .route("/sante/sorties/{id}/trousses-a-emporter", get(a_emporter))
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

async fn recapitulatif(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<RecapSortie>> {
    json(
        st.ent
            .sante_sortie_recapitulatif_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn emporter(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, trousse)): Path<(Uuid, Uuid)>,
) -> Res<Json<TrousseSortieVue>> {
    json(
        st.ent
            .sante_sortie_trousse_emporter_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                trousse,
            )
            .await,
    )
}

async fn rendre(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, trousse)): Path<(Uuid, Uuid)>,
    Json(r): Json<RendreTrousse>,
) -> Res<Json<TrousseSortieVue>> {
    json(
        st.ent
            .sante_sortie_trousse_rendre_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                trousse,
                r,
            )
            .await,
    )
}

async fn fiches(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<FichesHorsLigne>> {
    json(
        st.ent
            .sante_sortie_fiches_hors_ligne_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn contacts(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ContactsSortie>> {
    json(
        st.ent
            .sante_sortie_contacts_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn cloturer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<RecapSortie>> {
    json(
        st.ent
            .sante_sortie_cloturer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn decider(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<DecisionPai>,
) -> Res<Json<DecisionPaiVue>> {
    json(
        st.ent
            .sante_sortie_pai_decider_for_actor(s.etablissement_id, s.user_id, &s.role, id, d)
            .await,
    )
}

async fn secours(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(n): Json<SaisirSecours>,
) -> Res<Json<SecoursDeSortie>> {
    json(
        st.ent
            .sante_sortie_secours_saisir_for_actor(s.etablissement_id, s.user_id, &s.role, id, n)
            .await,
    )
}

async fn a_emporter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<TrousseAEmporter>> {
    json(
        st.ent
            .sante_sortie_trousses_a_emporter_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}
