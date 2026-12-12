//! Routes du lot D7 du socle 13 : effacement, gel, archives et droits (gel d'un dossier, demandes d'effacement au
//! changement d'établissement, terme de la scolarité, effacements à venir et faits, attestation, archive chiffrée,
//! extraction pour un droit d'accès, journal des accès, contestation des faits).
//!
//! L'autorité est `ent-db` (`discipline_d7.rs`, actions `discipline.effacement.gerer`, `discipline.archives.consulter`
//! et `discipline.dossier.extraire` du catalogue D-017). **Aucun contrôle de rôle codé en dur ici** : une référence
//! inexistante, d'un autre établissement ou sans droit donne la même réponse. Les codes (motif, qualité…) sont lus
//! par les listes fermées de `ent-discipline` : un code inconnu est un 422.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::NaiveDate;
use ent_db::discipline_d7::{
    AccesDossier, AttestationEffacement, ContestationVue, DemandeVue, DemanderEffacement,
    ExtraitDossier, FinScolariteVue, GelVue, GelerDossier, GesteGel, TableauEffacements,
    TexteArchive,
};
use ent_discipline::{MotifConsultation, MotifGel, QualiteDemandeur};
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        // Gel d'un dossier (DIS-225)
        .route("/discipline/gels", post(geler))
        .route("/discipline/gels/{id}", post(geste_gel))
        // Effacement (DIS-222 à DIS-224, DIS-228)
        .route("/discipline/effacement", get(tableau))
        .route(
            "/discipline/effacement/demandes",
            get(mes_demandes).post(demander),
        )
        .route(
            "/discipline/effacement/demandes/{id}/decision",
            post(decider_demande),
        )
        .route("/discipline/eleves/{id}/fin-scolarite", post(fin_scolarite))
        .route(
            "/discipline/sanctions/{id}/attestation-effacement",
            get(attestation),
        )
        // Archive chiffrée, droit d'accès, journal des accès (DIS-265, DIS-275)
        .route("/discipline/eleves/{id}/archive", post(consulter_archive))
        .route("/discipline/eleves/{id}/extraction", get(extraire))
        .route("/discipline/eleves/{id}/journal-acces", get(journal_acces))
        // Contestation des faits (DIS-316)
        .route(
            "/discipline/procedures/{id}/contestations",
            get(contestations).post(contester),
        )
}

fn code_inconnu(champ: &str) -> (StatusCode, String) {
    (
        StatusCode::UNPROCESSABLE_ENTITY,
        format!("{champ} : valeur inconnue"),
    )
}

fn lire<T>(champ: &str, code: &str, parse: fn(&str) -> Option<T>) -> Res<T> {
    parse(code).ok_or_else(|| code_inconnu(champ))
}

// ---------------------------------------------------------------------------------------------------------------
// Gel
// ---------------------------------------------------------------------------------------------------------------

#[derive(Deserialize)]
struct GelEntree {
    eleve_id: Uuid,
    motif: String,
    reference: Option<String>,
    motivation: String,
    debut: Option<NaiveDate>,
    revue_le: Option<NaiveDate>,
}

async fn geler(
    State(state): State<AppState>,
    session: EntSession,
    Json(e): Json<GelEntree>,
) -> Res<(StatusCode, Json<GelVue>)> {
    let cmd = GelerDossier {
        eleve_id: e.eleve_id,
        motif: lire("motif", &e.motif, MotifGel::parse)?,
        reference: e.reference,
        motivation: e.motivation,
        debut: e.debut,
        revue_le: e.revue_le,
    };
    state
        .ent
        .discipline_geler_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            cmd,
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

#[derive(Deserialize)]
struct GesteGelEntree {
    /// `revoir` (avec `revue_le`) ou `lever` (avec `motif`).
    geste: String,
    revue_le: Option<NaiveDate>,
    motif: Option<String>,
}

async fn geste_gel(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<GesteGelEntree>,
) -> Res<Json<GelVue>> {
    let geste = match (e.geste.as_str(), e.revue_le, e.motif) {
        ("revoir", Some(revue_le), _) => GesteGel::Revoir { revue_le },
        ("lever", _, Some(motif)) => GesteGel::Lever { motif },
        _ => return Err(code_inconnu("geste")),
    };
    state
        .ent
        .discipline_gel_geste_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            geste,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

// ---------------------------------------------------------------------------------------------------------------
// Effacement
// ---------------------------------------------------------------------------------------------------------------

#[derive(Deserialize)]
struct TableauQuery {
    jusqu_au: Option<NaiveDate>,
}

async fn tableau(
    State(state): State<AppState>,
    session: EntSession,
    Query(q): Query<TableauQuery>,
) -> Res<Json<TableauEffacements>> {
    state
        .ent
        .discipline_effacements_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            q.jusqu_au,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct DemandeEntree {
    eleve_id: Option<Uuid>,
    qualite: Option<String>,
    demandee_le: Option<NaiveDate>,
    nouvel_etablissement: Option<String>,
}

async fn demander(
    State(state): State<AppState>,
    session: EntSession,
    Json(e): Json<DemandeEntree>,
) -> Res<(StatusCode, Json<DemandeVue>)> {
    let qualite = match e.qualite.as_deref() {
        Some(q) => Some(lire("qualite", q, QualiteDemandeur::parse)?),
        None => None,
    };
    let cmd = DemanderEffacement {
        eleve_id: e.eleve_id,
        qualite,
        demandee_le: e.demandee_le,
        nouvel_etablissement: e.nouvel_etablissement,
    };
    state
        .ent
        .discipline_demander_effacement_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            cmd,
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn mes_demandes(
    State(state): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<DemandeVue>>> {
    state
        .ent
        .discipline_mes_demandes_effacement_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct DecisionEntree {
    accepter: bool,
    motif: Option<String>,
}

async fn decider_demande(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<DecisionEntree>,
) -> Res<Json<DemandeVue>> {
    state
        .ent
        .discipline_decider_demande_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            e.accepter,
            e.motif,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct FinScolariteEntree {
    terme_le: NaiveDate,
}

async fn fin_scolarite(
    State(state): State<AppState>,
    session: EntSession,
    Path(eleve_id): Path<Uuid>,
    Json(e): Json<FinScolariteEntree>,
) -> Res<(StatusCode, Json<FinScolariteVue>)> {
    state
        .ent
        .discipline_constater_fin_scolarite_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            eleve_id,
            e.terme_le,
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn attestation(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<AttestationEffacement>> {
    state
        .ent
        .discipline_attestation_effacement_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

// ---------------------------------------------------------------------------------------------------------------
// Archive, droit d'accès, journal des accès
// ---------------------------------------------------------------------------------------------------------------

#[derive(Deserialize)]
struct ArchiveEntree {
    motif: String,
}

async fn consulter_archive(
    State(state): State<AppState>,
    session: EntSession,
    Path(eleve_id): Path<Uuid>,
    Json(e): Json<ArchiveEntree>,
) -> Res<Json<Vec<TexteArchive>>> {
    let motif = lire("motif", &e.motif, MotifConsultation::parse)?;
    state
        .ent
        .discipline_consulter_archive_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            eleve_id,
            motif,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn extraire(
    State(state): State<AppState>,
    session: EntSession,
    Path(eleve_id): Path<Uuid>,
) -> Res<Json<ExtraitDossier>> {
    state
        .ent
        .discipline_extraire_dossier_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            eleve_id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn journal_acces(
    State(state): State<AppState>,
    session: EntSession,
    Path(eleve_id): Path<Uuid>,
) -> Res<Json<Vec<AccesDossier>>> {
    state
        .ent
        .discipline_journal_acces_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            eleve_id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

// ---------------------------------------------------------------------------------------------------------------
// Contestation des faits
// ---------------------------------------------------------------------------------------------------------------

#[derive(Deserialize)]
struct ContestationEntree {
    texte: String,
}

async fn contester(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<ContestationEntree>,
) -> Res<(StatusCode, Json<ContestationVue>)> {
    state
        .ent
        .discipline_contester_faits_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            &e.texte,
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn contestations(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ContestationVue>>> {
    state
        .ent
        .discipline_contestations_faits_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}
