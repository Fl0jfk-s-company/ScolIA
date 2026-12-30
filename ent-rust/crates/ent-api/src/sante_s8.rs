//! Routes du lot S8 du socle 34 (santé) : crises sanitaires et évictions (`34_SANTE.md` §10.13, §14.13 ; SAN-280 à 286).
//!
//! L'autorité est `ent-db` (`sante_s8.rs` : cercle de soins, direction du module). **Aucun contrôle de rôle codé en
//! dur ici.** Chemins de santé : fermés en N-0, jamais mis en cache.

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::sante_s8::{
    AjouterCas, CasVue, ContactsArs, CriseVue, DecompteCrise, DemandeContacts, EleveARisque,
    EnregistrerEviction, EvictionVue, OuvrirCrise, RetourEviction,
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
        .route("/sante/crises", get(crises).post(ouvrir))
        .route("/sante/crises/{id}/decompte", get(decompte))
        .route("/sante/crises/{id}/cas", post(ajouter_cas))
        .route("/sante/crises/{id}/cas/{cas}/guerison", post(guerir))
        .route("/sante/crises/{id}/cas/{cas}/contacts", post(contacts))
        .route("/sante/crises/{id}/a-risque", get(a_risque))
        .route("/sante/crises/{id}/cloture", post(cloturer))
        .route("/sante/evictions", get(evictions).post(enregistrer))
        .route("/sante/evictions/{id}/retour", post(retour))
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

async fn crises(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<CriseVue>>> {
    json(
        st.ent
            .sante_crises_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn ouvrir(
    State(st): State<AppState>,
    s: EntSession,
    Json(o): Json<OuvrirCrise>,
) -> Res<Json<CriseVue>> {
    json(
        st.ent
            .sante_crise_ouvrir_for_actor(s.etablissement_id, s.user_id, &s.role, o)
            .await,
    )
}

async fn decompte(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<DecompteCrise>> {
    json(
        st.ent
            .sante_crise_decompte_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn ajouter_cas(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(a): Json<AjouterCas>,
) -> Res<Json<CasVue>> {
    json(
        st.ent
            .sante_crise_cas_ajouter_for_actor(s.etablissement_id, s.user_id, &s.role, id, a)
            .await,
    )
}

#[derive(Deserialize, Default)]
struct Guerison {
    date: Option<chrono::NaiveDate>,
}

async fn guerir(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, cas)): Path<(Uuid, Uuid)>,
    Json(g): Json<Guerison>,
) -> Res<Json<CasVue>> {
    json(
        st.ent
            .sante_crise_cas_guerir_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                cas,
                g.date,
            )
            .await,
    )
}

async fn contacts(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, cas)): Path<(Uuid, Uuid)>,
    Json(d): Json<DemandeContacts>,
) -> Res<Json<ContactsArs>> {
    json(
        st.ent
            .sante_crise_contacts_for_actor(s.etablissement_id, s.user_id, &s.role, id, cas, d)
            .await,
    )
}

async fn a_risque(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<EleveARisque>>> {
    json(
        st.ent
            .sante_crise_a_risque_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn cloturer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<CriseVue>> {
    json(
        st.ent
            .sante_crise_cloturer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn evictions(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<EvictionVue>>> {
    json(
        st.ent
            .sante_evictions_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn enregistrer(
    State(st): State<AppState>,
    s: EntSession,
    Json(e): Json<EnregistrerEviction>,
) -> Res<Json<EvictionVue>> {
    json(
        st.ent
            .sante_eviction_enregistrer_for_actor(s.etablissement_id, s.user_id, &s.role, e)
            .await,
    )
}

async fn retour(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(r): Json<RetourEviction>,
) -> Res<Json<EvictionVue>> {
    json(
        st.ent
            .sante_eviction_retour_for_actor(s.etablissement_id, s.user_id, &s.role, id, r)
            .await,
    )
}
