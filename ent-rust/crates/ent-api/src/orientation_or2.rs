//! Routes du lot OR2 du socle 37 (orientation) : plan de l'année, couverture, activités, public, encadrants, intervenants
//! extérieurs, participations et pointage.
//!
//! L'autorité est `ent-db` (`orientation_or2.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use ent_db::orientation_or2::{
    ActiviteResume, ActiviteVue, AjouterPublic, AnnulerActivite, CouvertureNiveauVue,
    EcrireActivite, EcrireBilan, EcrireIntervenant, EcrirePlanNiveau, FiltreActivites,
    IntervenantVue, ParticipationVue, PlanVue, Pointage, VersionLue,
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
        .route("/orientation/annees/{annee}/plan", get(plan))
        .route(
            "/orientation/annees/{annee}/plan/publication",
            post(plan_publier),
        )
        .route(
            "/orientation/annees/{annee}/plan/reprise",
            post(plan_reprendre),
        )
        .route(
            "/orientation/annees/{annee}/plan/niveaux/{niveau}",
            put(plan_niveau_ecrire).delete(plan_niveau_retirer),
        )
        .route("/orientation/annees/{annee}/couverture", get(couverture))
        .route("/orientation/mes-activites", get(mes_activites))
        .route(
            "/orientation/annees/{annee}/activites",
            get(activites).post(activite_creer),
        )
        .route(
            "/orientation/activites/{id}",
            get(activite)
                .put(activite_modifier)
                .delete(activite_supprimer),
        )
        .route(
            "/orientation/activites/{id}/publication",
            post(activite_publier),
        )
        .route(
            "/orientation/activites/{id}/annulation",
            post(activite_annuler),
        )
        .route("/orientation/activites/{id}/tenue", post(activite_tenir))
        .route("/orientation/activites/{id}/bilan", put(activite_bilan))
        .route("/orientation/activites/{id}/public", post(public_ajouter))
        .route(
            "/orientation/activites/{id}/public/{public_id}",
            axum::routing::delete(public_retirer),
        )
        .route(
            "/orientation/activites/{id}/encadrants/{personne}",
            put(encadrant_ajouter).delete(encadrant_retirer),
        )
        .route(
            "/orientation/activites/{id}/intervenants/{intervenant}",
            put(intervenant_lier).delete(intervenant_delier),
        )
        .route(
            "/orientation/activites/{id}/participations",
            get(participations),
        )
        .route(
            "/orientation/activites/{id}/participations/{eleve}",
            put(inscrire).delete(desinscrire),
        )
        .route(
            "/orientation/activites/{id}/participations/{eleve}/pointage",
            put(pointer).post(pointer),
        )
        .route(
            "/orientation/intervenants",
            get(intervenants).post(intervenant_creer),
        )
        .route("/orientation/intervenants/{id}", put(intervenant_modifier))
        .route(
            "/orientation/intervenants/{id}/archivage",
            post(intervenant_archiver),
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

#[derive(Debug, Deserialize)]
struct SourceAnnee {
    source: Uuid,
}

#[derive(Debug, Deserialize)]
struct Archivage {
    archiver: bool,
}

#[derive(Debug, Deserialize)]
struct LienIntervenant {
    #[serde(default)]
    confirme: bool,
}

#[derive(Debug, Deserialize, Default)]
struct ParamArchives {
    #[serde(default)]
    archives: bool,
}

async fn plan(
    State(st): State<AppState>,
    s: EntSession,
    Path(annee): Path<Uuid>,
) -> Res<Json<PlanVue>> {
    json(
        st.ent
            .orientation_plan_for_actor(s.etablissement_id, s.user_id, &s.role, annee)
            .await,
    )
}

async fn plan_publier(
    State(st): State<AppState>,
    s: EntSession,
    Path(annee): Path<Uuid>,
    Json(c): Json<VersionLue>,
) -> Res<Json<PlanVue>> {
    json(
        st.ent
            .orientation_plan_publier_for_actor(s.etablissement_id, s.user_id, &s.role, annee, c)
            .await,
    )
}

async fn plan_reprendre(
    State(st): State<AppState>,
    s: EntSession,
    Path(annee): Path<Uuid>,
    Json(c): Json<SourceAnnee>,
) -> Res<Json<PlanVue>> {
    json(
        st.ent
            .orientation_plan_reprendre_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                annee,
                c.source,
            )
            .await,
    )
}

async fn plan_niveau_ecrire(
    State(st): State<AppState>,
    s: EntSession,
    Path((annee, niveau)): Path<(Uuid, Uuid)>,
    Json(c): Json<EcrirePlanNiveau>,
) -> Res<Json<PlanVue>> {
    json(
        st.ent
            .orientation_plan_niveau_ecrire_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                annee,
                niveau,
                c,
            )
            .await,
    )
}

async fn plan_niveau_retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path((annee, niveau)): Path<(Uuid, Uuid)>,
) -> Res<Json<PlanVue>> {
    json(
        st.ent
            .orientation_plan_niveau_retirer_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                annee,
                niveau,
            )
            .await,
    )
}

async fn couverture(
    State(st): State<AppState>,
    s: EntSession,
    Path(annee): Path<Uuid>,
) -> Res<Json<Vec<CouvertureNiveauVue>>> {
    json(
        st.ent
            .orientation_couverture_for_actor(s.etablissement_id, s.user_id, &s.role, annee)
            .await,
    )
}

async fn activites(
    State(st): State<AppState>,
    s: EntSession,
    Path(annee): Path<Uuid>,
    Query(f): Query<FiltreActivites>,
) -> Res<Json<Vec<ActiviteResume>>> {
    json(
        st.ent
            .orientation_activites_for_actor(s.etablissement_id, s.user_id, &s.role, annee, f)
            .await,
    )
}

async fn activite_creer(
    State(st): State<AppState>,
    s: EntSession,
    Path(annee): Path<Uuid>,
    Json(c): Json<EcrireActivite>,
) -> Res<(StatusCode, Json<ActiviteVue>)> {
    cree(
        st.ent
            .orientation_activite_creer_for_actor(s.etablissement_id, s.user_id, &s.role, annee, c)
            .await,
    )
}

async fn mes_activites(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<ActiviteResume>>> {
    json(st.ent.orientation_mes_activites_for_actor(s.etablissement_id, s.user_id, &s.role).await)
}

async fn activite(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ActiviteVue>> {
    json(
        st.ent
            .orientation_activite_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn activite_modifier(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<EcrireActivite>,
) -> Res<Json<ActiviteVue>> {
    json(
        st.ent
            .orientation_activite_modifier_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
            .await,
    )
}

async fn activite_supprimer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .orientation_activite_supprimer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn activite_publier(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<VersionLue>,
) -> Res<Json<ActiviteVue>> {
    json(
        st.ent
            .orientation_activite_publier_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
            .await,
    )
}

async fn activite_annuler(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<AnnulerActivite>,
) -> Res<Json<ActiviteVue>> {
    json(
        st.ent
            .orientation_activite_annuler_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
            .await,
    )
}

async fn activite_tenir(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<VersionLue>,
) -> Res<Json<ActiviteVue>> {
    json(
        st.ent
            .orientation_activite_tenir_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
            .await,
    )
}

async fn activite_bilan(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<EcrireBilan>,
) -> Res<Json<ActiviteVue>> {
    json(
        st.ent
            .orientation_activite_bilan_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
            .await,
    )
}

async fn public_ajouter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<AjouterPublic>,
) -> Res<(StatusCode, Json<ActiviteVue>)> {
    cree(
        st.ent
            .orientation_public_ajouter_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
            .await,
    )
}

async fn public_retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, public_id)): Path<(Uuid, Uuid)>,
) -> Res<Json<ActiviteVue>> {
    json(
        st.ent
            .orientation_public_retirer_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                public_id,
            )
            .await,
    )
}

async fn encadrant_ajouter(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, personne)): Path<(Uuid, Uuid)>,
) -> Res<Json<ActiviteVue>> {
    json(
        st.ent
            .orientation_encadrant_ajouter_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                personne,
            )
            .await,
    )
}

async fn encadrant_retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, personne)): Path<(Uuid, Uuid)>,
) -> Res<Json<ActiviteVue>> {
    json(
        st.ent
            .orientation_encadrant_retirer_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                personne,
            )
            .await,
    )
}

async fn intervenant_lier(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, iv)): Path<(Uuid, Uuid)>,
    Json(c): Json<LienIntervenant>,
) -> Res<Json<ActiviteVue>> {
    json(
        st.ent
            .orientation_intervenant_lier_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                iv,
                c.confirme,
            )
            .await,
    )
}

async fn intervenant_delier(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, iv)): Path<(Uuid, Uuid)>,
) -> Res<Json<ActiviteVue>> {
    json(
        st.ent
            .orientation_intervenant_delier_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                iv,
            )
            .await,
    )
}

async fn participations(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ParticipationVue>>> {
    json(
        st.ent
            .orientation_participations_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn inscrire(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, eleve)): Path<(Uuid, Uuid)>,
) -> Res<Json<Vec<ParticipationVue>>> {
    json(
        st.ent
            .orientation_inscrire_for_actor(s.etablissement_id, s.user_id, &s.role, id, eleve)
            .await,
    )
}

async fn desinscrire(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, eleve)): Path<(Uuid, Uuid)>,
) -> Res<Json<Vec<ParticipationVue>>> {
    json(
        st.ent
            .orientation_desinscrire_for_actor(s.etablissement_id, s.user_id, &s.role, id, eleve)
            .await,
    )
}

async fn pointer(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, eleve)): Path<(Uuid, Uuid)>,
    Json(c): Json<Pointage>,
) -> Res<Json<ParticipationVue>> {
    json(
        st.ent
            .orientation_pointer_for_actor(s.etablissement_id, s.user_id, &s.role, id, eleve, c)
            .await,
    )
}

async fn intervenants(
    State(st): State<AppState>,
    s: EntSession,
    Query(p): Query<ParamArchives>,
) -> Res<Json<Vec<IntervenantVue>>> {
    json(
        st.ent
            .orientation_intervenants_for_actor(s.etablissement_id, s.user_id, &s.role, p.archives)
            .await,
    )
}

async fn intervenant_creer(
    State(st): State<AppState>,
    s: EntSession,
    Json(c): Json<EcrireIntervenant>,
) -> Res<(StatusCode, Json<IntervenantVue>)> {
    cree(
        st.ent
            .orientation_intervenant_creer_for_actor(s.etablissement_id, s.user_id, &s.role, c)
            .await,
    )
}

async fn intervenant_modifier(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<EcrireIntervenant>,
) -> Res<Json<IntervenantVue>> {
    json(
        st.ent
            .orientation_intervenant_modifier_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                c,
            )
            .await,
    )
}

async fn intervenant_archiver(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<Archivage>,
) -> Res<Json<IntervenantVue>> {
    json(
        st.ent
            .orientation_intervenant_archiver_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                c.archiver,
            )
            .await,
    )
}
