//! Routes du lot S2c du socle 34 (santé) : consignes fonctionnelles v2 (publication, retrait, lecture par élève,
//! listes du jour, export de la restauration), fiche d'urgence v2, trousses, protocoles génériques (`34_SANTE.md`
//! §10.5, §14.7 ; SAN-200 à 217).
//!
//! L'autorité est `ent-db` (`sante_s2c.rs` : cercle de soins, audiences, AESH du jour, `sante.urgence_lire`).
//! **Aucun contrôle de rôle codé en dur ici.** Chemins de santé : fermés en N-0 (R-S35).

use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderName, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::sante_s2c::{
    ConsigneVue, ConsignesEleve, EcrireProtocole, EnregistrerTrousse, FicheUrgenceV2,
    FusionAReprendre, Inventaire, ListeDuJour, ModifierTrousse, ProtocoleVue, PublierConsigne,
    TrousseVue, CATALOGUE,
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
        .route("/sante/consignes/catalogue", get(catalogue))
        .route("/sante/consignes", post(publier))
        .route("/sante/consignes/{id}/retrait", post(retirer))
        .route("/sante/consignes/du-jour", get(du_jour))
        .route("/sante/consignes/export-restauration", get(export))
        .route("/sante/eleves/{id}/consignes", get(consignes_eleve))
        .route("/sante/eleves/{id}/fiche-urgence", get(fiche_urgence))
        .route("/sante/fusions-a-reprendre", get(fusions_a_reprendre))
        .route("/sante/trousses", get(trousses).post(enregistrer_trousse))
        .route("/sante/trousses/{id}", post(modifier_trousse))
        .route("/sante/trousses/{id}/inventaire", post(inventaire))
        .route(
            "/sante/protocoles-v2",
            get(protocoles).post(ecrire_protocole),
        )
        .route(
            "/sante/protocoles-v2/{id}/versions/{version}/validation",
            post(valider_protocole),
        )
        .route(
            "/sante/protocoles-v2/{id}/archive",
            post(archiver_protocole),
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

#[derive(Serialize)]
struct EntreeVue {
    code: &'static str,
    libelle: &'static str,
    audiences: Vec<&'static str>,
}

/// Catalogue fermé (codes, libellés, audiences permises) : aucune donnée d'élève.
async fn catalogue(_s: EntSession) -> Json<Vec<EntreeVue>> {
    Json(
        CATALOGUE
            .iter()
            .map(|e| EntreeVue {
                code: e.code,
                libelle: e.libelle,
                audiences: e.audiences.iter().map(|a| a.as_str()).collect(),
            })
            .collect(),
    )
}

async fn publier(
    State(st): State<AppState>,
    s: EntSession,
    Json(p): Json<PublierConsigne>,
) -> Res<(StatusCode, Json<ConsigneVue>)> {
    st.ent
        .sante_consigne_publier_for_actor(s.etablissement_id, s.user_id, &s.role, p)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ConsigneVue>> {
    json(
        st.ent
            .sante_consigne_retirer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

#[derive(Deserialize)]
struct FiltreAudience {
    audience: String,
}

async fn du_jour(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreAudience>,
) -> Res<Json<ListeDuJour>> {
    json(
        st.ent
            .sante_consignes_du_jour_for_actor(s.etablissement_id, s.user_id, &s.role, &f.audience)
            .await,
    )
}

/// Export CSV de la restauration : fichier joint, jamais mis en cache, avec son empreinte.
async fn export(State(st): State<AppState>, s: EntSession) -> Res<impl IntoResponse> {
    let x = st
        .ent
        .sante_consignes_export_for_actor(s.etablissement_id, s.user_id, &s.role)
        .await
        .map_err(map_db)?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{}\"", x.nom_fichier),
            ),
            (header::CACHE_CONTROL, "no-store".to_string()),
            (
                HeaderName::from_static("x-empreinte-sha256"),
                x.empreinte_sha256,
            ),
        ],
        x.contenu,
    ))
}

async fn consignes_eleve(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ConsignesEleve>> {
    json(
        st.ent
            .sante_consignes_eleve_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

#[derive(Deserialize)]
struct Contexte {
    contexte: String,
}

async fn fiche_urgence(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(c): Query<Contexte>,
) -> Res<impl IntoResponse> {
    let f: FicheUrgenceV2 = st
        .ent
        .sante_fiche_urgence_v2_for_actor(s.etablissement_id, s.user_id, &s.role, id, &c.contexte)
        .await
        .map_err(map_db)?;
    Ok(Json(f))
}

/// Alerte de l'infirmerie : fiches fusionnées qui portent encore des consignes ou des trousses.
async fn fusions_a_reprendre(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<FusionAReprendre>>> {
    json(
        st.ent
            .sante_fusions_a_reprendre_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

#[derive(Deserialize)]
struct FiltreTrousses {
    #[serde(default)]
    a_renouveler: bool,
}

async fn trousses(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreTrousses>,
) -> Res<Json<Vec<TrousseVue>>> {
    json(
        st.ent
            .sante_trousses_for_actor(s.etablissement_id, s.user_id, &s.role, f.a_renouveler)
            .await,
    )
}

async fn enregistrer_trousse(
    State(st): State<AppState>,
    s: EntSession,
    Json(t): Json<EnregistrerTrousse>,
) -> Res<(StatusCode, Json<TrousseVue>)> {
    st.ent
        .sante_trousse_enregistrer_for_actor(s.etablissement_id, s.user_id, &s.role, t)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn modifier_trousse(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(m): Json<ModifierTrousse>,
) -> Res<Json<TrousseVue>> {
    json(
        st.ent
            .sante_trousse_modifier_for_actor(s.etablissement_id, s.user_id, &s.role, id, m)
            .await,
    )
}

async fn inventaire(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(i): Json<Inventaire>,
) -> Res<Json<TrousseVue>> {
    json(
        st.ent
            .sante_trousse_inventaire_for_actor(s.etablissement_id, s.user_id, &s.role, id, i)
            .await,
    )
}

async fn protocoles(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<ProtocoleVue>>> {
    json(
        st.ent
            .sante_protocoles_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn ecrire_protocole(
    State(st): State<AppState>,
    s: EntSession,
    Json(p): Json<EcrireProtocole>,
) -> Res<(StatusCode, Json<ProtocoleVue>)> {
    st.ent
        .sante_protocole_ecrire_for_actor(s.etablissement_id, s.user_id, &s.role, p)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn valider_protocole(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, version)): Path<(Uuid, i32)>,
) -> Res<Json<ProtocoleVue>> {
    json(
        st.ent
            .sante_protocole_valider_for_actor(s.etablissement_id, s.user_id, &s.role, id, version)
            .await,
    )
}

async fn archiver_protocole(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .sante_protocole_archiver_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}
