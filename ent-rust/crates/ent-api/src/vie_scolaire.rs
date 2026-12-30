//! Routes de la vie scolaire complète (socle 2, lot S2-4).
//!
//! L'autorité est `ent-db` (moteur de droits D-017 : `absences.declarer`,
//! `appel.verifier`, `discipline.gerer`, `assiduite.signaler`,
//! `absences.lire`) : ces routes ne font que traduire HTTP ↔ service. Une
//! référence d'un autre établissement répond 404.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{NaiveDate, NaiveTime};
use ent_db::{
    DeclarationAbsence, DeclarerAbsence, DecompteMois, DemiJourneeEleve, EffacementInscrit, PgEnt,
    RegleAssiduite, RelanceAppel, SignalementAssiduite, TableauJour, VerificationAppels,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        // Journée vie scolaire / accueil
        .route("/vs/tableau-jour", get(tableau_jour))
        .route("/vs/verification-appels", get(verification_appels))
        .route("/vs/appels/relancer", post(relancer_appel))
        .route("/appels/{id}/attendus-absents", get(attendus_absents))
        // Déclarations
        .route("/vs/declarations/accueil", post(declarer_accueil))
        .route("/vs/declarations/famille", post(declarer_famille))
        .route("/vs/declarations/{id}/annuler", post(annuler_declaration))
        .route("/eleves/{id}/declarations-absence", get(declarations_eleve))
        // Assiduité
        .route("/eleves/{id}/demi-journees", get(demi_journees_eleve))
        .route("/vs/decompte", get(decompte))
        .route("/vs/regle-assiduite", get(lire_regle).put(definir_regle))
        .route("/vs/signalements", get(signalements))
        .route("/vs/signalements/proposer", post(proposer_signalements))
        .route("/vs/signalements/{id}/decider", post(decider_signalement))
        // Socle 13, lot D0 : registre des effacements (l'ancienne génération est retirée par le lot D14).
        .route("/vs/effacements", get(registre_effacements))
}

fn ent(state: &AppState) -> &PgEnt {
    &state.ent
}

#[derive(Deserialize)]
struct JourQuery {
    jour: Option<NaiveDate>,
}

#[derive(Deserialize)]
struct MoisQuery {
    mois: Option<NaiveDate>,
}

fn aujourdhui_local() -> NaiveDate {
    PgEnt::maintenant_local().date()
}

async fn tableau_jour(
    State(state): State<AppState>,
    session: EntSession,
    Query(q): Query<JourQuery>,
) -> Res<Json<TableauJour>> {
    let jour = q.jour.unwrap_or_else(aujourdhui_local);
    ent(&state)
        .tableau_du_jour_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            jour,
            PgEnt::maintenant_local(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn verification_appels(
    State(state): State<AppState>,
    session: EntSession,
    Query(q): Query<JourQuery>,
) -> Res<Json<VerificationAppels>> {
    let jour = q.jour.unwrap_or_else(aujourdhui_local);
    ent(&state)
        .verifier_appels_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            jour,
            PgEnt::maintenant_local(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct RelanceBody {
    creneau_id: Uuid,
    jour: NaiveDate,
}

async fn relancer_appel(
    State(state): State<AppState>,
    session: EntSession,
    Json(b): Json<RelanceBody>,
) -> Res<(StatusCode, Json<RelanceAppel>)> {
    ent(&state)
        .relancer_appel(
            session.etablissement_id,
            session.user_id,
            &session.role,
            b.creneau_id,
            b.jour,
        )
        .await
        .map(|r| (StatusCode::CREATED, Json(r)))
        .map_err(map_db)
}

async fn attendus_absents(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<Uuid>>> {
    ent(&state)
        .attendus_absents_appel(session.etablissement_id, id, session.user_id, &session.role)
        .await
        .map(Json)
        .map_err(map_db)
}

// ─── Déclarations ────────────────────────────────────────────────────────────

#[derive(Deserialize)]
struct DeclarationBody {
    eleve_id: Uuid,
    debut_jour: NaiveDate,
    debut_heure: Option<NaiveTime>,
    fin_jour: NaiveDate,
    fin_heure: Option<NaiveTime>,
    motif: String,
    commentaire: Option<String>,
    declarant_nom: Option<String>,
    declarant_qualite: Option<String>,
    piece_document_id: Option<Uuid>,
}

impl DeclarationBody {
    fn vers_cmd(self, etablissement_id: Uuid) -> DeclarerAbsence {
        DeclarerAbsence {
            etablissement_id,
            eleve_id: self.eleve_id,
            debut_jour: self.debut_jour,
            debut_heure: self.debut_heure,
            fin_jour: self.fin_jour,
            fin_heure: self.fin_heure,
            motif: self.motif,
            commentaire: self.commentaire,
            declarant_nom: self.declarant_nom,
            declarant_qualite: self.declarant_qualite,
            piece_document_id: self.piece_document_id,
        }
    }
}

async fn declarer_accueil(
    State(state): State<AppState>,
    session: EntSession,
    Json(b): Json<DeclarationBody>,
) -> Res<(StatusCode, Json<DeclarationAbsence>)> {
    ent(&state)
        .declarer_absence_accueil(
            session.user_id,
            &session.role,
            b.vers_cmd(session.etablissement_id),
        )
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn declarer_famille(
    State(state): State<AppState>,
    session: EntSession,
    Json(b): Json<DeclarationBody>,
) -> Res<(StatusCode, Json<DeclarationAbsence>)> {
    ent(&state)
        .declarer_absence_famille(
            session.user_id,
            &session.role,
            b.vers_cmd(session.etablissement_id),
        )
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn annuler_declaration(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    ent(&state)
        .annuler_declaration(session.etablissement_id, id, session.user_id, &session.role)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn declarations_eleve(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<DeclarationAbsence>>> {
    ent(&state)
        .declarations_eleve_for_actor(session.etablissement_id, session.user_id, &session.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

// ─── Assiduité ───────────────────────────────────────────────────────────────

#[derive(Deserialize)]
struct PeriodeQuery {
    du: NaiveDate,
    au: NaiveDate,
}

async fn demi_journees_eleve(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<PeriodeQuery>,
) -> Res<Json<Vec<DemiJourneeEleve>>> {
    ent(&state)
        .demi_journees_eleve_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            q.du,
            q.au,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn decompte(
    State(state): State<AppState>,
    session: EntSession,
    Query(q): Query<MoisQuery>,
) -> Res<Json<DecompteMois>> {
    ent(&state)
        .decompte_mensuel_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            q.mois.unwrap_or_else(aujourdhui_local),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn lire_regle(
    State(state): State<AppState>,
    session: EntSession,
) -> Res<Json<RegleAssiduite>> {
    session.require_staff()?;
    ent(&state)
        .regle_assiduite(session.etablissement_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn definir_regle(
    State(state): State<AppState>,
    session: EntSession,
    Json(r): Json<RegleAssiduite>,
) -> Res<Json<RegleAssiduite>> {
    ent(&state)
        .definir_regle_assiduite(session.etablissement_id, session.user_id, &session.role, r)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn signalements(
    State(state): State<AppState>,
    session: EntSession,
    Query(q): Query<MoisQuery>,
) -> Res<Json<Vec<SignalementAssiduite>>> {
    ent(&state)
        .signalements_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            q.mois.unwrap_or_else(aujourdhui_local),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct MoisBody {
    mois: NaiveDate,
}

async fn proposer_signalements(
    State(state): State<AppState>,
    session: EntSession,
    Json(b): Json<MoisBody>,
) -> Res<Json<Vec<SignalementAssiduite>>> {
    ent(&state)
        .proposer_signalements(
            session.etablissement_id,
            session.user_id,
            &session.role,
            b.mois,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct DecisionBody {
    /// `valider` | `refuser` | `emettre`.
    action: String,
}

async fn decider_signalement(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DecisionBody>,
) -> Res<Json<SignalementAssiduite>> {
    // AS-181 : valider un signalement au rectorat est un acte de la direction, sous passkey.
    if b.action == "valider" && session.assurance != ent_db::AssuranceSession::Passkey {
        return Err((
            StatusCode::FORBIDDEN,
            "La validation d'un signalement demande une connexion par passkey.".into(),
        ));
    }
    ent(&state)
        .decider_signalement(
            session.etablissement_id,
            id,
            session.user_id,
            &session.role,
            &b.action,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn registre_effacements(
    State(state): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<EffacementInscrit>>> {
    ent(&state)
        .registre_effacements_for_actor(session.etablissement_id, session.user_id, &session.role)
        .await
        .map(Json)
        .map_err(map_db)
}
