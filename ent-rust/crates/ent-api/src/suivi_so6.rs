//! Routes du lot SO6 du socle 36 : fonds social (niveau 1, derrière l'attestation du DPO).
//!
//! L'autorité est `ent-db` (`suivi_so6.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache. La
//! commission ne reçoit que des dossiers anonymes ; l'identité n'apparaît qu'à l'assistante sociale et, à l'application, au gestionnaire.

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::NaiveDate;
use ent_db::suivi_so6::{
    AAppliquer, BudgetLigne, CommissionLigne, DemandeNominative, DossierAnonyme, DossierEnAttente,
    MonAide, UrgenceARatifier,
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
        .route("/suivi/fonds-social/exercices", post(exercice).get(budget))
        .route(
            "/suivi/fonds-social/demandes",
            post(deposer).get(nominatives),
        )
        .route("/suivi/fonds-social/mes-aides", get(mes_aides))
        .route(
            "/suivi/fonds-social/demandes/{id}/instruction",
            post(instruire),
        )
        .route(
            "/suivi/fonds-social/commissions",
            post(commission).get(commissions),
        )
        .route("/suivi/fonds-social/dossiers-en-attente", get(en_attente))
        .route(
            "/suivi/fonds-social/urgences-a-ratifier",
            get(urgences_a_ratifier),
        )
        .route(
            "/suivi/fonds-social/commissions/{id}/inscription",
            post(inscrire),
        )
        .route(
            "/suivi/fonds-social/commissions/{id}/dossiers",
            get(dossiers),
        )
        .route(
            "/suivi/fonds-social/commissions/{id}/decision",
            post(decider),
        )
        .route("/suivi/fonds-social/urgence", post(urgence))
        .route(
            "/suivi/fonds-social/decisions/{id}/ratification",
            post(ratifier),
        )
        .route("/suivi/fonds-social/dossiers/{id}/retrait", post(retirer))
        .route(
            "/suivi/fonds-social/commissions/{id}/proces-verbal",
            get(proces_verbal),
        )
        .route("/suivi/fonds-social/a-appliquer", get(a_appliquer))
        .route(
            "/suivi/fonds-social/decisions/{id}/application",
            post(appliquer),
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

fn sans_contenu(r: Result<(), EntDbError>) -> Res<StatusCode> {
    r.map(|()| StatusCode::NO_CONTENT).map_err(map_db)
}

#[derive(Debug, Serialize)]
struct Cree {
    id: Uuid,
}

#[derive(Debug, Serialize)]
struct Depose {
    id: Uuid,
    numero_anonyme: String,
}

#[derive(Debug, Deserialize)]
struct NouvelExercice {
    annee: i32,
    credit_cantine_centimes: i64,
    credit_general_centimes: i64,
}

#[derive(Debug, Deserialize)]
struct NouvelleDemande {
    eleve_id: Uuid,
    nature_code: String,
    montant_centimes: i64,
}

#[derive(Debug, Deserialize)]
struct Instruction {
    tranche_ressources_code: String,
    composition_code: String,
    avis_ass: String,
}

#[derive(Debug, Deserialize)]
struct NouvelleCommission {
    exercice_id: Uuid,
    tenue_le: NaiveDate,
}

#[derive(Debug, Deserialize)]
struct Inscription {
    demande_id: Uuid,
}

#[derive(Debug, Deserialize)]
struct Decision {
    demande_id: Uuid,
    montant_accorde_centimes: i64,
    nature_code: String,
}

#[derive(Debug, Deserialize)]
struct Urgence {
    demande_id: Uuid,
    montant_accorde_centimes: i64,
    nature_code: String,
}

#[derive(Debug, Deserialize, Default)]
struct Application {
    facture_ref: Option<Uuid>,
}

async fn exercice(
    State(st): State<AppState>,
    s: EntSession,
    Json(d): Json<NouvelExercice>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .so6_exercice_creer(
            s.etablissement_id,
            s.user_id,
            &s.role,
            d.annee,
            d.credit_cantine_centimes,
            d.credit_general_centimes,
        )
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn budget(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<BudgetLigne>>> {
    json(
        st.ent
            .so6_budget(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn deposer(
    State(st): State<AppState>,
    s: EntSession,
    Json(d): Json<NouvelleDemande>,
) -> Res<(StatusCode, Json<Depose>)> {
    st.ent
        .so6_demande_deposer(
            s.etablissement_id,
            s.user_id,
            &s.role,
            d.eleve_id,
            &d.nature_code,
            d.montant_centimes,
        )
        .await
        .map(|(id, numero_anonyme)| (StatusCode::CREATED, Json(Depose { id, numero_anonyme })))
        .map_err(map_db)
}

async fn nominatives(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<DemandeNominative>>> {
    json(
        st.ent
            .so6_demandes_nominatives(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn mes_aides(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<MonAide>>> {
    json(
        st.ent
            .so6_mes_aides(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn instruire(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<Instruction>,
) -> Res<StatusCode> {
    sans_contenu(
        st.ent
            .so6_instruire(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                &d.tranche_ressources_code,
                &d.composition_code,
                &d.avis_ass,
            )
            .await,
    )
}

async fn commission(
    State(st): State<AppState>,
    s: EntSession,
    Json(d): Json<NouvelleCommission>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .so6_commission_creer(
            s.etablissement_id,
            s.user_id,
            &s.role,
            d.exercice_id,
            d.tenue_le,
        )
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn commissions(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<CommissionLigne>>> {
    json(
        st.ent
            .so6_commissions(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn en_attente(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<DossierEnAttente>>> {
    json(
        st.ent
            .so6_en_attente(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn urgences_a_ratifier(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<UrgenceARatifier>>> {
    json(
        st.ent
            .so6_urgences_a_ratifier(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn inscrire(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<Inscription>,
) -> Res<StatusCode> {
    sans_contenu(
        st.ent
            .so6_commission_inscrire(s.etablissement_id, s.user_id, &s.role, id, d.demande_id)
            .await,
    )
}

async fn dossiers(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<DossierAnonyme>>> {
    json(
        st.ent
            .so6_commission_dossiers(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn decider(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<Decision>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .so6_decider(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            d.demande_id,
            d.montant_accorde_centimes,
            &d.nature_code,
        )
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn urgence(
    State(st): State<AppState>,
    s: EntSession,
    Json(d): Json<Urgence>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .so6_decision_urgence(
            s.etablissement_id,
            s.user_id,
            &s.role,
            d.demande_id,
            d.montant_accorde_centimes,
            &d.nature_code,
        )
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn ratifier(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    sans_contenu(
        st.ent
            .so6_ratifier(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    sans_contenu(
        st.ent
            .so6_retirer(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn proces_verbal(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ent_db::suivi_so6::LignePv>>> {
    json(
        st.ent
            .so6_proces_verbal(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn a_appliquer(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<AAppliquer>>> {
    json(
        st.ent
            .so6_a_appliquer(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn appliquer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    d: Option<Json<Application>>,
) -> Res<StatusCode> {
    let facture_ref = d.and_then(|Json(a)| a.facture_ref);
    sans_contenu(
        st.ent
            .so6_appliquer(s.etablissement_id, s.user_id, &s.role, id, facture_ref)
            .await,
    )
}
