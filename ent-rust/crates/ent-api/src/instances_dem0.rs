//! Routes du lot DEM0 du socle 46 (instances et vie démocratique) : types, instances, sièges, mandats, composition.
//!
//! L'autorité est `ent-db` (`instances_dem0.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en
//! cache : une composition change à chaque mandat.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::NaiveDate;
use ent_db::instances_dem0::{
    AjouterSiege, CloreMandat, Composition, CreerInstance, InstanceVue, MandatVue, PersonneChoix,
    RemplacerMandat, SaisirMandat, SiegeVue, TypeInstanceVue,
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
        .route("/instances/types", get(types))
        .route("/instances/annee-courante", get(annee_courante))
        .route("/instances", get(liste).post(creer))
        .route("/instances/{id}/composition", get(composition))
        .route("/instances/{id}/composition/export", get(composition_csv))
        .route("/instances/{id}/sieges", post(ajouter_siege))
        .route("/instances/personnes", get(chercher_personnes))
        .route("/instances/personnes/eleve/{id}", post(personne_de_l_eleve))
        .route("/mandats", post(saisir))
        .route("/mandats/mes", get(mes_mandats))
        .route("/mandats/{id}/cloture", post(clore))
        .route("/mandats/{id}/remplacement", post(remplacer))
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

fn cree<T: Serialize>(r: Result<T, EntDbError>) -> Res<(StatusCode, Json<T>)> {
    r.map(|v| (StatusCode::CREATED, Json(v))).map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct FiltreAnnee {
    annee: Uuid,
}

#[derive(Debug, Deserialize)]
struct FiltreDate {
    /// Jour demandé (AAAA-MM-JJ) ; absent = aujourd'hui (jour de Paris).
    date: Option<NaiveDate>,
}

fn jour(d: Option<NaiveDate>) -> NaiveDate {
    d.unwrap_or_else(domain_eleve::horloge::jour_paris)
}

async fn types(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<TypeInstanceVue>>> {
    json(
        st.ent
            .instances_types_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn annee_courante(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Option<ent_db::instances_dem0::AnneeCourante>>> {
    json(
        st.ent
            .instances_annee_courante_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn liste(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreAnnee>,
) -> Res<Json<Vec<InstanceVue>>> {
    json(
        st.ent
            .instances_liste_for_actor(s.etablissement_id, s.user_id, &s.role, f.annee)
            .await,
    )
}

async fn creer(
    State(st): State<AppState>,
    s: EntSession,
    Json(c): Json<CreerInstance>,
) -> Res<(StatusCode, Json<InstanceVue>)> {
    cree(
        st.ent
            .instance_creer_for_actor(s.etablissement_id, s.user_id, &s.role, c)
            .await,
    )
}

async fn composition(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(f): Query<FiltreDate>,
) -> Res<Json<Composition>> {
    json(
        st.ent
            .instance_composition_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                jour(f.date),
            )
            .await,
    )
}

/// IVD-113 : la composition à une date, en tableau (nom, collège, qualité, fondement, début), sans coordonnées.
async fn composition_csv(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(f): Query<FiltreDate>,
) -> Res<axum::response::Response> {
    use axum::response::IntoResponse;
    let c = st
        .ent
        .instance_composition_for_actor(s.etablissement_id, s.user_id, &s.role, id, jour(f.date))
        .await
        .map_err(map_db)?;
    let mut csv = String::from("\u{feff}Collège;Rang;Qualité;Voix;Occupant;Fondement;Depuis\r\n");
    for l in &c.lignes {
        let cellules = [
            l.siege.college_code.clone().unwrap_or_default(),
            l.siege.rang.to_string(),
            l.siege.qualite.clone(),
            l.siege.voix.clone(),
            l.personne_nom.clone().unwrap_or_else(|| "Vacant".into()),
            l.fondement.clone().unwrap_or_default(),
            l.du.map(|d| d.to_string()).unwrap_or_default(),
        ];
        let ligne: Vec<String> = cellules
            .iter()
            .map(|v| domain_eleve::csv_travail::cellule_csv(v))
            .collect();
        csv.push_str(&ligne.join(";"));
        csv.push_str("\r\n");
    }
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"composition.csv\"",
            ),
        ],
        csv,
    )
        .into_response())
}

async fn ajouter_siege(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<AjouterSiege>,
) -> Res<(StatusCode, Json<SiegeVue>)> {
    cree(
        st.ent
            .instance_siege_ajouter_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
            .await,
    )
}

async fn saisir(
    State(st): State<AppState>,
    s: EntSession,
    Json(c): Json<SaisirMandat>,
) -> Res<(StatusCode, Json<MandatVue>)> {
    cree(
        st.ent
            .mandat_saisir_for_actor(s.etablissement_id, s.user_id, &s.role, c)
            .await,
    )
}

async fn mes_mandats(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreDate>,
) -> Res<Json<Vec<MandatVue>>> {
    json(
        st.ent
            .mes_mandats_for_actor(s.etablissement_id, s.user_id, jour(f.date))
            .await,
    )
}

async fn clore(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<CloreMandat>,
) -> Res<Json<MandatVue>> {
    json(
        st.ent
            .mandat_clore_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
            .await,
    )
}

async fn remplacer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<RemplacerMandat>,
) -> Res<(StatusCode, Json<MandatVue>)> {
    cree(
        st.ent
            .mandat_remplacer_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
            .await,
    )
}

#[derive(Debug, Deserialize)]
struct Recherche {
    q: String,
}

async fn chercher_personnes(
    State(st): State<AppState>,
    s: EntSession,
    Query(r): Query<Recherche>,
) -> Res<Json<Vec<PersonneChoix>>> {
    json(
        st.ent
            .instances_personnes_chercher_for_actor(s.etablissement_id, s.user_id, &s.role, &r.q)
            .await,
    )
}

#[derive(Debug, Serialize)]
struct PersonneCreee {
    personne_id: Uuid,
}

async fn personne_de_l_eleve(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<PersonneCreee>> {
    json(
        st.ent
            .instances_personne_de_l_eleve_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map(|personne_id| PersonneCreee { personne_id }),
    )
}
