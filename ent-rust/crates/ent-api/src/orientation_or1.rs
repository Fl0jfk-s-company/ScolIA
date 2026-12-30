//! Routes du lot OR1 du socle 37 (orientation) : paramètres de l'année, calendrier, types d'activité, catalogue des
//! formations, référentiels de la fiche Avenir et des avis du chef (ORI-100 à 109).
//!
//! L'autorité est `ent-db` (`orientation_or1.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::orientation_or1::{
    AvisValeurVue, ChampVue, DateVue, FormationVue, MajModeCampagne, MajParametres,
    ModeCampagneVue, NouveauChamp, NouveauType, NouvelleAvisValeur, NouvelleDate,
    NouvelleFormation, ParametresVue, RefArchivable, TypeActiviteVue,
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
        .route("/orientation/mode", get(mode).post(mode_maj))
        .route(
            "/orientation/parametres",
            get(parametres).post(parametres_maj),
        )
        .route("/orientation/calendrier", get(calendrier).post(date_poser))
        .route("/orientation/calendrier/{id}/retrait", post(date_retirer))
        .route("/orientation/types", get(types).post(type_ajouter))
        .route("/orientation/types/chargement", post(types_charger))
        .route(
            "/orientation/formations",
            get(formations).post(formation_ajouter),
        )
        .route(
            "/orientation/fiche-avenir/champs",
            get(champs).post(champ_ajouter),
        )
        .route(
            "/orientation/avis-chef/valeurs",
            get(avis).post(avis_ajouter),
        )
        .route("/orientation/referentiels/copie", post(copier))
        .route(
            "/orientation/referentiels/{quoi}/{id}/archivage",
            post(archiver),
        )
        .layer(axum::middleware::map_response(sans_cache))
}

async fn mode(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<Annee>,
) -> Res<Json<ModeCampagneVue>> {
    json(
        st.ent
            .orientation_mode_for_actor(s.etablissement_id, s.user_id, &s.role, q.annee_id)
            .await,
    )
}

async fn mode_maj(
    State(st): State<AppState>,
    s: EntSession,
    Json(m): Json<MajModeCampagne>,
) -> Res<StatusCode> {
    st.ent
        .orientation_mode_maj_for_actor(s.etablissement_id, s.user_id, &s.role, m)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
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

#[derive(Debug, Deserialize)]
struct Annee {
    annee_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
struct AvecArchives {
    #[serde(default)]
    archives: bool,
}

#[derive(Debug, Deserialize)]
struct Copie {
    de: Uuid,
    vers: Uuid,
}

#[derive(Debug, Deserialize)]
struct Archivage {
    archiver: bool,
}

#[derive(Debug, Serialize)]
struct Nombre {
    ajoutes: usize,
}

#[derive(Debug, Serialize)]
struct Copies {
    champs: i64,
    valeurs: i64,
}

fn cree(r: Result<Uuid, EntDbError>) -> Res<(StatusCode, Json<Cree>)> {
    r.map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn parametres(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<Annee>,
) -> Res<Json<ParametresVue>> {
    json(
        st.ent
            .orientation_parametres_for_actor(s.etablissement_id, s.user_id, &s.role, q.annee_id)
            .await,
    )
}

async fn parametres_maj(
    State(st): State<AppState>,
    s: EntSession,
    Json(m): Json<MajParametres>,
) -> Res<Json<ParametresVue>> {
    json(
        st.ent
            .orientation_parametres_maj_for_actor(s.etablissement_id, s.user_id, &s.role, m)
            .await,
    )
}

async fn calendrier(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<Annee>,
) -> Res<Json<Vec<DateVue>>> {
    json(
        st.ent
            .orientation_calendrier_for_actor(s.etablissement_id, s.user_id, &s.role, q.annee_id)
            .await,
    )
}

async fn date_poser(
    State(st): State<AppState>,
    s: EntSession,
    Json(n): Json<NouvelleDate>,
) -> Res<(StatusCode, Json<Cree>)> {
    cree(
        st.ent
            .orientation_date_poser_for_actor(s.etablissement_id, s.user_id, &s.role, n)
            .await,
    )
}

async fn date_retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .orientation_date_retirer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn types(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<AvecArchives>,
) -> Res<Json<Vec<TypeActiviteVue>>> {
    json(
        st.ent
            .orientation_types_for_actor(s.etablissement_id, s.user_id, &s.role, q.archives)
            .await,
    )
}

async fn type_ajouter(
    State(st): State<AppState>,
    s: EntSession,
    Json(n): Json<NouveauType>,
) -> Res<(StatusCode, Json<Cree>)> {
    cree(
        st.ent
            .orientation_type_ajouter_for_actor(s.etablissement_id, s.user_id, &s.role, n)
            .await,
    )
}

async fn types_charger(State(st): State<AppState>, s: EntSession) -> Res<Json<Nombre>> {
    json(
        st.ent
            .orientation_types_charger_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await
            .map(|n| Nombre { ajoutes: n }),
    )
}

async fn formations(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<AvecArchives>,
) -> Res<Json<Vec<FormationVue>>> {
    json(
        st.ent
            .orientation_formations_for_actor(s.etablissement_id, s.user_id, &s.role, q.archives)
            .await,
    )
}

async fn formation_ajouter(
    State(st): State<AppState>,
    s: EntSession,
    Json(n): Json<NouvelleFormation>,
) -> Res<(StatusCode, Json<Cree>)> {
    cree(
        st.ent
            .orientation_formation_ajouter_for_actor(s.etablissement_id, s.user_id, &s.role, n)
            .await,
    )
}

async fn champs(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<Annee>,
) -> Res<Json<Vec<ChampVue>>> {
    json(
        st.ent
            .orientation_champs_for_actor(s.etablissement_id, s.user_id, &s.role, q.annee_id)
            .await,
    )
}

async fn champ_ajouter(
    State(st): State<AppState>,
    s: EntSession,
    Json(n): Json<NouveauChamp>,
) -> Res<(StatusCode, Json<Cree>)> {
    cree(
        st.ent
            .orientation_champ_ajouter_for_actor(s.etablissement_id, s.user_id, &s.role, n)
            .await,
    )
}

async fn avis(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<Annee>,
) -> Res<Json<Vec<AvisValeurVue>>> {
    json(
        st.ent
            .orientation_avis_valeurs_for_actor(s.etablissement_id, s.user_id, &s.role, q.annee_id)
            .await,
    )
}

async fn avis_ajouter(
    State(st): State<AppState>,
    s: EntSession,
    Json(n): Json<NouvelleAvisValeur>,
) -> Res<(StatusCode, Json<Cree>)> {
    cree(
        st.ent
            .orientation_avis_valeur_ajouter_for_actor(s.etablissement_id, s.user_id, &s.role, n)
            .await,
    )
}

async fn copier(
    State(st): State<AppState>,
    s: EntSession,
    Json(c): Json<Copie>,
) -> Res<Json<Copies>> {
    json(
        st.ent
            .orientation_referentiels_copier_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                c.de,
                c.vers,
            )
            .await
            .map(|(champs, valeurs)| Copies { champs, valeurs }),
    )
}

async fn archiver(
    State(st): State<AppState>,
    s: EntSession,
    Path((quoi, id)): Path<(String, Uuid)>,
    Json(a): Json<Archivage>,
) -> Res<StatusCode> {
    let quoi = match quoi.as_str() {
        "types" => RefArchivable::Type,
        "formations" => RefArchivable::Formation,
        "champs" => RefArchivable::Champ,
        "avis" => RefArchivable::AvisValeur,
        _ => return Err((StatusCode::NOT_FOUND, "Référentiel inconnu.".into())),
    };
    st.ent
        .orientation_referentiel_archiver_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            quoi,
            id,
            a.archiver,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}
