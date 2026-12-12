//! Routes du lot OR1 du socle 37 (orientation) : paramètres de l'année, calendrier daté et sourcé, types d'activités,
//! référentiel de la fiche Avenir, catalogue des formations cibles.
//!
//! L'autorité est `ent-db` (`orientation_or1.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use ent_db::orientation_or1::{
    AvisChefValeurVue, ChampAvenirVue, CreerTypeActivite, DateCalendrierVue, DecisionModeCampagne,
    EcrireAvisChefValeur, EcrireChampAvenir, EcrireFormationCible, FiltreFormations,
    FormationCibleVue, ModifierParametreAnnee, ModifierTypeActivite, ParametreAnneeVue,
    PoserDateCalendrier, ReprendreAnnee, TypeActiviteVue,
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
            "/orientation/annees/{annee}/parametres",
            get(parametre).put(parametre_modifier),
        )
        .route("/orientation/annees/{annee}/mode", post(mode_decider))
        .route("/orientation/annees/{annee}/calendrier", get(calendrier))
        .route(
            "/orientation/annees/{annee}/calendrier/reprise",
            post(calendrier_reprendre),
        )
        .route(
            "/orientation/annees/{annee}/calendrier/{nature}",
            put(calendrier_poser).delete(calendrier_retirer),
        )
        .route("/orientation/types-activite", get(types).post(type_creer))
        .route(
            "/orientation/types-activite/prereglages",
            post(types_preregler),
        )
        .route("/orientation/types-activite/{id}", put(type_modifier))
        .route(
            "/orientation/types-activite/{id}/archivage",
            post(type_archiver),
        )
        .route(
            "/orientation/annees/{annee}/fiche-avenir/champs",
            get(champs).post(champ_creer),
        )
        .route(
            "/orientation/annees/{annee}/fiche-avenir/champs/prereglages",
            post(champs_preregler),
        )
        .route(
            "/orientation/annees/{annee}/fiche-avenir/champs/{id}",
            put(champ_modifier).delete(champ_retirer),
        )
        .route(
            "/orientation/annees/{annee}/fiche-avenir/avis",
            get(avis).post(avis_creer),
        )
        .route(
            "/orientation/annees/{annee}/fiche-avenir/avis/{id}",
            put(avis_modifier).delete(avis_retirer),
        )
        .route(
            "/orientation/annees/{annee}/fiche-avenir/reprise",
            post(referentiel_reprendre),
        )
        .route(
            "/orientation/formations",
            get(formations).post(formation_creer),
        )
        .route("/orientation/formations/{id}", put(formation_modifier))
        .route(
            "/orientation/formations/{id}/archivage",
            post(formation_archiver),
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

fn cree<T: Serialize>(r: Result<T, EntDbError>) -> Res<(StatusCode, Json<T>)> {
    r.map(|v| (StatusCode::CREATED, Json(v))).map_err(map_db)
}

async fn parametre(
    State(st): State<AppState>,
    s: EntSession,
    Path(annee): Path<Uuid>,
) -> Res<Json<ParametreAnneeVue>> {
    json(
        st.ent
            .orientation_parametre_for_actor(s.etablissement_id, s.user_id, &s.role, annee)
            .await,
    )
}

async fn parametre_modifier(
    State(st): State<AppState>,
    s: EntSession,
    Path(annee): Path<Uuid>,
    Json(c): Json<ModifierParametreAnnee>,
) -> Res<Json<ParametreAnneeVue>> {
    json(
        st.ent
            .orientation_parametre_modifier_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                annee,
                c,
            )
            .await,
    )
}

async fn mode_decider(
    State(st): State<AppState>,
    s: EntSession,
    Path(annee): Path<Uuid>,
    Json(c): Json<DecisionModeCampagne>,
) -> Res<Json<ParametreAnneeVue>> {
    json(
        st.ent
            .orientation_mode_decider_for_actor(s.etablissement_id, s.user_id, &s.role, annee, c)
            .await,
    )
}

async fn calendrier(
    State(st): State<AppState>,
    s: EntSession,
    Path(annee): Path<Uuid>,
) -> Res<Json<Vec<DateCalendrierVue>>> {
    json(
        st.ent
            .orientation_calendrier_for_actor(s.etablissement_id, s.user_id, &s.role, annee)
            .await,
    )
}

async fn calendrier_poser(
    State(st): State<AppState>,
    s: EntSession,
    Path((annee, nature)): Path<(Uuid, String)>,
    Json(c): Json<PoserDateCalendrier>,
) -> Res<Json<Vec<DateCalendrierVue>>> {
    json(
        st.ent
            .orientation_calendrier_poser_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                annee,
                &nature,
                c,
            )
            .await,
    )
}

async fn calendrier_retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path((annee, nature)): Path<(Uuid, String)>,
) -> Res<Json<Vec<DateCalendrierVue>>> {
    json(
        st.ent
            .orientation_calendrier_retirer_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                annee,
                &nature,
            )
            .await,
    )
}

async fn calendrier_reprendre(
    State(st): State<AppState>,
    s: EntSession,
    Path(annee): Path<Uuid>,
    Json(c): Json<ReprendreAnnee>,
) -> Res<Json<Vec<DateCalendrierVue>>> {
    json(
        st.ent
            .orientation_calendrier_reprendre_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                annee,
                c,
            )
            .await,
    )
}

#[derive(Debug, Deserialize)]
struct FiltreTypes {
    #[serde(default)]
    archives: bool,
}

async fn types(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreTypes>,
) -> Res<Json<Vec<TypeActiviteVue>>> {
    json(
        st.ent
            .orientation_types_for_actor(s.etablissement_id, s.user_id, &s.role, f.archives)
            .await,
    )
}

async fn type_creer(
    State(st): State<AppState>,
    s: EntSession,
    Json(c): Json<CreerTypeActivite>,
) -> Res<(StatusCode, Json<TypeActiviteVue>)> {
    cree(
        st.ent
            .orientation_type_creer_for_actor(s.etablissement_id, s.user_id, &s.role, c)
            .await,
    )
}

async fn types_preregler(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<TypeActiviteVue>>> {
    json(
        st.ent
            .orientation_types_preregler_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn type_modifier(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<ModifierTypeActivite>,
) -> Res<Json<TypeActiviteVue>> {
    json(
        st.ent
            .orientation_type_modifier_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
            .await,
    )
}

#[derive(Debug, Deserialize)]
struct Archivage {
    archiver: bool,
}

async fn type_archiver(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(a): Json<Archivage>,
) -> Res<Json<TypeActiviteVue>> {
    json(
        st.ent
            .orientation_type_archiver_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                a.archiver,
            )
            .await,
    )
}

async fn champs(
    State(st): State<AppState>,
    s: EntSession,
    Path(annee): Path<Uuid>,
) -> Res<Json<Vec<ChampAvenirVue>>> {
    json(
        st.ent
            .orientation_champs_avenir_for_actor(s.etablissement_id, s.user_id, &s.role, annee)
            .await,
    )
}

async fn champ_creer(
    State(st): State<AppState>,
    s: EntSession,
    Path(annee): Path<Uuid>,
    Json(c): Json<EcrireChampAvenir>,
) -> Res<(StatusCode, Json<ChampAvenirVue>)> {
    cree(
        st.ent
            .orientation_champ_avenir_ecrire_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                annee,
                None,
                c,
            )
            .await,
    )
}

async fn champ_modifier(
    State(st): State<AppState>,
    s: EntSession,
    Path((annee, id)): Path<(Uuid, Uuid)>,
    Json(c): Json<EcrireChampAvenir>,
) -> Res<Json<ChampAvenirVue>> {
    json(
        st.ent
            .orientation_champ_avenir_ecrire_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                annee,
                Some(id),
                c,
            )
            .await,
    )
}

async fn champ_retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path((annee, id)): Path<(Uuid, Uuid)>,
) -> Res<StatusCode> {
    st.ent
        .orientation_champ_avenir_retirer_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            annee,
            id,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn champs_preregler(
    State(st): State<AppState>,
    s: EntSession,
    Path(annee): Path<Uuid>,
) -> Res<Json<Vec<ChampAvenirVue>>> {
    json(
        st.ent
            .orientation_champs_avenir_preregler_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                annee,
            )
            .await,
    )
}

async fn avis(
    State(st): State<AppState>,
    s: EntSession,
    Path(annee): Path<Uuid>,
) -> Res<Json<Vec<AvisChefValeurVue>>> {
    json(
        st.ent
            .orientation_avis_chef_for_actor(s.etablissement_id, s.user_id, &s.role, annee)
            .await,
    )
}

async fn avis_creer(
    State(st): State<AppState>,
    s: EntSession,
    Path(annee): Path<Uuid>,
    Json(c): Json<EcrireAvisChefValeur>,
) -> Res<(StatusCode, Json<AvisChefValeurVue>)> {
    cree(
        st.ent
            .orientation_avis_chef_ecrire_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                annee,
                None,
                c,
            )
            .await,
    )
}

async fn avis_modifier(
    State(st): State<AppState>,
    s: EntSession,
    Path((annee, id)): Path<(Uuid, Uuid)>,
    Json(c): Json<EcrireAvisChefValeur>,
) -> Res<Json<AvisChefValeurVue>> {
    json(
        st.ent
            .orientation_avis_chef_ecrire_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                annee,
                Some(id),
                c,
            )
            .await,
    )
}

async fn avis_retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path((annee, id)): Path<(Uuid, Uuid)>,
) -> Res<StatusCode> {
    st.ent
        .orientation_avis_chef_retirer_for_actor(s.etablissement_id, s.user_id, &s.role, annee, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

#[derive(Debug, Serialize)]
struct ReferentielAvenir {
    champs: Vec<ChampAvenirVue>,
    avis: Vec<AvisChefValeurVue>,
}

async fn referentiel_reprendre(
    State(st): State<AppState>,
    s: EntSession,
    Path(annee): Path<Uuid>,
    Json(c): Json<ReprendreAnnee>,
) -> Res<Json<ReferentielAvenir>> {
    json(
        st.ent
            .orientation_referentiel_avenir_reprendre_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                annee,
                c,
            )
            .await
            .map(|(champs, avis)| ReferentielAvenir { champs, avis }),
    )
}

async fn formations(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreFormations>,
) -> Res<Json<Vec<FormationCibleVue>>> {
    json(
        st.ent
            .orientation_formations_for_actor(s.etablissement_id, s.user_id, &s.role, f)
            .await,
    )
}

async fn formation_creer(
    State(st): State<AppState>,
    s: EntSession,
    Json(c): Json<EcrireFormationCible>,
) -> Res<(StatusCode, Json<FormationCibleVue>)> {
    cree(
        st.ent
            .orientation_formation_creer_for_actor(s.etablissement_id, s.user_id, &s.role, c)
            .await,
    )
}

async fn formation_modifier(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<EcrireFormationCible>,
) -> Res<Json<FormationCibleVue>> {
    json(
        st.ent
            .orientation_formation_modifier_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
            .await,
    )
}

async fn formation_archiver(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(a): Json<Archivage>,
) -> Res<Json<FormationCibleVue>> {
    json(
        st.ent
            .orientation_formation_archiver_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                a.archiver,
            )
            .await,
    )
}
