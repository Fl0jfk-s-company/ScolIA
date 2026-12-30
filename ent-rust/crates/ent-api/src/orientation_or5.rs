//! Routes du lot OR5 du socle 37 (orientation) : Affelnet, campagne, vœux, liste de saisie, résultats par tour, inscription effective
//! (ORI-200 à 219).
//!
//! L'autorité est `ent-db` (`orientation_or5.rs`) : ScolIA prépare et trace, il ne transmet rien. **Aucun contrôle de rôle codé en dur
//! ici.** Aucune réponse n'est mise en cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::NaiveDate;
use ent_db::orientation_or5::{
    AffecteNonInscrit, CampagneAff, LigneSaisie, NouveauResultat, NouveauVoeu, OuvertureCampagne,
    ResultatVue, VoeuVue,
};
use ent_db::orientation_or5_suite::{
    BilanImport, Correspondances, ImportResultats, MajDestination, Preparation, Relance,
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
            "/orientation/affectation/campagne",
            get(campagne).post(ouvrir),
        )
        .route("/orientation/affectation/voeux", post(voeu_ajouter))
        .route(
            "/orientation/affectation/voeux/{id}/retrait",
            post(voeu_retirer),
        )
        .route(
            "/orientation/affectation/voeux/{id}/demarche",
            post(demarche),
        )
        .route(
            "/orientation/affectation/eleves/{id}/voeux",
            get(voeux_eleve),
        )
        .route(
            "/orientation/affectation/eleves/{id}/resultats",
            get(resultats_eleve),
        )
        .route(
            "/orientation/affectation/eleves/{id}/saisie/demande",
            post(saisie_demander),
        )
        .route(
            "/orientation/affectation/eleves/{id}/saisie/coche",
            post(saisie_cocher),
        )
        .route(
            "/orientation/affectation/eleves/{id}/saisie/correction",
            post(saisie_corriger),
        )
        .route("/orientation/affectation/liste-saisie", get(liste_saisie))
        .route("/orientation/affectation/resultats", post(resultat_saisir))
        .route(
            "/orientation/affectation/resultats/declaration",
            post(resultat_declarer),
        )
        .route(
            "/orientation/affectation/resultats/{id}/confirmation",
            post(resultat_confirmer),
        )
        .route(
            "/orientation/affectation/resultats/{id}/inscription",
            post(inscription),
        )
        .route("/orientation/affectation/non-inscrits", get(non_inscrits))
        .route(
            "/orientation/affectation/correspondances",
            get(correspondances),
        )
        .route(
            "/orientation/affectation/formations/{id}/destination",
            post(destination_maj),
        )
        .route("/orientation/affectation/preparation", post(preparer))
        .route("/orientation/affectation/relance", post(relancer))
        .route("/orientation/affectation/resultats/import", post(importer))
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

fn cree(r: Result<Uuid, EntDbError>) -> Res<(StatusCode, Json<Cree>)> {
    r.map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct Annee {
    annee_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
struct Demarche {
    le: NaiveDate,
}

#[derive(Debug, Deserialize)]
struct Motif {
    motif: String,
}

#[derive(Debug, Deserialize)]
struct Inscrit {
    le: Option<NaiveDate>,
}

#[derive(Debug, Serialize)]
struct Cree {
    id: Uuid,
}

async fn campagne(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<Annee>,
) -> Res<Json<CampagneAff>> {
    json(
        st.ent
            .orientation_aff_campagne_for_actor(s.etablissement_id, s.user_id, &s.role, q.annee_id)
            .await,
    )
}

async fn ouvrir(
    State(st): State<AppState>,
    s: EntSession,
    Json(o): Json<OuvertureCampagne>,
) -> Res<(StatusCode, Json<Cree>)> {
    cree(
        st.ent
            .orientation_aff_campagne_ouvrir_for_actor(s.etablissement_id, s.user_id, &s.role, o)
            .await,
    )
}

async fn voeu_ajouter(
    State(st): State<AppState>,
    s: EntSession,
    Json(n): Json<NouveauVoeu>,
) -> Res<(StatusCode, Json<Cree>)> {
    cree(
        st.ent
            .orientation_aff_voeu_ajouter_for_actor(s.etablissement_id, s.user_id, &s.role, n)
            .await,
    )
}

async fn voeu_retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_aff_voeu_retirer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn demarche(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<Demarche>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_aff_demarche_faite_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                d.le,
            )
            .await,
    )
}

async fn voeux_eleve(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<VoeuVue>>> {
    json(
        st.ent
            .orientation_aff_voeux_eleve_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn resultats_eleve(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ResultatVue>>> {
    json(
        st.ent
            .orientation_aff_resultats_eleve_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn saisie_demander(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_aff_saisie_demander_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn saisie_cocher(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_aff_saisie_cocher_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn saisie_corriger(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(m): Json<Motif>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_aff_saisie_corriger_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                m.motif,
            )
            .await,
    )
}

async fn liste_saisie(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<LigneSaisie>>> {
    json(
        st.ent
            .orientation_aff_liste_saisie_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn resultat_saisir(
    State(st): State<AppState>,
    s: EntSession,
    Json(n): Json<NouveauResultat>,
) -> Res<(StatusCode, Json<Cree>)> {
    cree(
        st.ent
            .orientation_aff_resultat_saisir_for_actor(s.etablissement_id, s.user_id, &s.role, n)
            .await,
    )
}

async fn resultat_declarer(
    State(st): State<AppState>,
    s: EntSession,
    Json(n): Json<NouveauResultat>,
) -> Res<(StatusCode, Json<Cree>)> {
    cree(
        st.ent
            .orientation_aff_resultat_declarer_for_actor(s.etablissement_id, s.user_id, &s.role, n)
            .await,
    )
}

async fn resultat_confirmer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_aff_resultat_confirmer_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
            )
            .await,
    )
}

async fn inscription(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(i): Json<Inscrit>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_aff_inscription_declarer_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                i.le,
            )
            .await,
    )
}

async fn non_inscrits(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<AffecteNonInscrit>>> {
    json(
        st.ent
            .orientation_aff_non_inscrits_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn correspondances(State(st): State<AppState>, s: EntSession) -> Res<Json<Correspondances>> {
    json(
        st.ent
            .orientation_aff_correspondances_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn destination_maj(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(m): Json<MajDestination>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_aff_destination_maj_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                m,
            )
            .await,
    )
}

async fn preparer(State(st): State<AppState>, s: EntSession) -> Res<Json<Preparation>> {
    json(
        st.ent
            .orientation_aff_preparer_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn relancer(State(st): State<AppState>, s: EntSession) -> Res<Json<Relance>> {
    json(
        st.ent
            .orientation_aff_relancer_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn importer(
    State(st): State<AppState>,
    s: EntSession,
    Json(i): Json<ImportResultats>,
) -> Res<Json<BilanImport>> {
    json(
        st.ent
            .orientation_aff_resultats_importer_for_actor(s.etablissement_id, s.user_id, &s.role, i)
            .await,
    )
}
