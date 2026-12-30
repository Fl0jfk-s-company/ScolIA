//! Routes du module « temps et variables de paie » du socle 49 (lots RH3b, RH4a, RH4b, RH4c) : règles d'acquisition des
//! congés, heures complémentaires et supplémentaires, régularisation d'annualisation, période de paie, variables du mois,
//! décisions de la direction, contestations, contrôles et arrêté.
//!
//! L'autorité est `ent-db` (`paie_rh3b.rs`, `paie_rh4.rs`, `paie_rh4b.rs`) : droits `rh.temps.*` et `paie.variables.*` /
//! `paie.arreter`, refus de toucher à sa propre paie, gel des variables d'une période arrêtée, idempotence des collectes.
//! **Aucun contrôle de rôle codé en dur ici.** Montants en centimes, quantités en millièmes. Données de paie : jamais mises
//! en cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::{NaiveDate, Utc};
use ent_types::paie_rh::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        // RH3b : acquisition, congés décomptés, heures, régularisation d'annualisation.
        .route("/rh/compteurs/regles-acquisition", get(regles_acquisition))
        .route(
            "/rh/compteurs/{code}/regle-acquisition",
            put(definir_regle_acquisition),
        )
        .route("/rh/acquisitions", post(acquerir_mois))
        .route("/rh/compteurs/reglages-defaut", post(reglages_defaut))
        .route("/rh/compteurs/passage", post(passer_compteurs))
        .route(
            "/rh/salaries/{id}/compteurs/{code}/conges/{absence}/decompte",
            post(decompter_conge),
        )
        .route(
            "/rh/salaries/{id}/compteurs/{code}/conges/{absence}/recredit",
            post(recrediter_conge),
        )
        .route("/rh/salaries/{id}/heures", get(heures).post(demander_heure))
        .route("/rh/heures/{id}/decision", post(decider_heure))
        .route("/rh/heures/{id}/annulation", post(annuler_heure))
        .route(
            "/rh/regimes-temps/{id}/regularisation",
            post(proposer_regularisation),
        )
        .route("/rh/salaries/{id}/regularisations", get(regularisations))
        .route(
            "/rh/regularisations/{id}/decision",
            post(decider_regularisation),
        )
        // RH4a : période de paie et variables du mois.
        .route("/paie/periodes", get(periodes).post(ouvrir_periode))
        .route("/paie/periodes/{id}/collecte", post(collecter))
        .route(
            "/paie/periodes/{id}/variables",
            get(variables).post(poser_variable),
        )
        .route("/paie/periodes/{id}/validation-variables", post(valider))
        .route("/paie/variables/{id}/annulation", post(annuler_variable))
        // RH4b : décisions de la direction, contestations.
        .route("/paie/decisions", post(prendre_decision))
        .route("/paie/variables/{id}/contestation", post(contester))
        .route("/paie/periodes/{id}/contestations", get(contestations))
        .route("/paie/contestations/{id}/reponse", post(repondre))
        .route("/paie/mes-periodes", get(mes_periodes))
        .route("/paie/periodes/{id}/mes-variables", get(mes_variables))
        // RH4c : contrôles et arrêté.
        .route("/paie/periodes/{id}/controles", get(controles))
        .route("/paie/periodes/{id}/anomalies-motivees", post(motiver))
        .route("/paie/periodes/{id}/arret", post(arreter))
        .route("/paie/periodes/{id}/reouverture", post(rouvrir))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    r
}

/// Corps de `POST /rh/acquisitions` : un jour quelconque du mois à créditer.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AcquerirBody {
    mois: NaiveDate,
}

/// Filtre de `GET /rh/salaries/{id}/heures` : un jour quelconque du mois (le mois courant à défaut).
#[derive(Debug, Deserialize)]
struct FiltreMois {
    #[serde(default)]
    mois: Option<NaiveDate>,
}

// ───────────────────────── RH3b ─────────────────────────

/// `GET /rh/compteurs/regles-acquisition` (`rh.temps.gerer`).
async fn regles_acquisition(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<RegleAcquisitionDto>>> {
    st.ent
        .rh_regles_acquisition_a(s.etablissement_id, s.user_id, &s.role)
        .await
        .map(Json)
        .map_err(map_db)
}

/// `PUT /rh/compteurs/{code}/regle-acquisition` (`rh.temps.gerer`) : règle paramétrée, sourcée, datée.
async fn definir_regle_acquisition(
    State(st): State<AppState>,
    s: EntSession,
    Path(code): Path<String>,
    Json(b): Json<DefinirRegleAcquisitionBody>,
) -> Res<Json<RegleAcquisitionDto>> {
    st.ent
        .rh_definir_regle_acquisition_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            &code,
            &b,
            Utc::now(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/acquisitions` (`rh.temps.gerer`) : crédite le mois ; rejouable sans effet.
async fn acquerir_mois(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<AcquerirBody>,
) -> Res<Json<AcquisitionMoisDto>> {
    st.ent
        .rh_acquerir_mois_a(s.etablissement_id, s.user_id, &s.role, b.mois, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/compteurs/reglages-defaut` (`rh.temps.gerer`) : types usuels et règle des congés payés (réglables ensuite).
async fn reglages_defaut(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ReglagesDefautBody>,
) -> Res<Json<Vec<RegleAcquisitionDto>>> {
    st.ent
        .rh_installer_reglages_conges_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            b.depuis,
            Utc::now(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/compteurs/passage` (`rh.temps.gerer`) : le passage de la tâche planifiée, tout de suite.
async fn passer_compteurs(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<PassageCompteursDto>> {
    st.ent
        .rh_passer_compteurs_a(s.etablissement_id, s.user_id, &s.role, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/salaries/{id}/compteurs/{code}/conges/{absence}/decompte` : décompte un congé validé du socle 15.
async fn decompter_conge(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, code, absence)): Path<(Uuid, String, Uuid)>,
) -> Res<Json<ent_types::paie_rh::SoldeDto>> {
    st.ent
        .rh_decompter_conge_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &code,
            absence,
            Utc::now(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/salaries/{id}/compteurs/{code}/conges/{absence}/recredit` : recrédite un congé annulé.
async fn recrediter_conge(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, code, absence)): Path<(Uuid, String, Uuid)>,
) -> Res<Json<ent_types::paie_rh::SoldeDto>> {
    st.ent
        .rh_recrediter_conge_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &code,
            absence,
            Utc::now(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

/// `GET /rh/salaries/{id}/heures?mois=` : heures du mois d'un salarié.
async fn heures(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(f): Query<FiltreMois>,
) -> Res<Json<Vec<HeureDto>>> {
    let mois = f.mois.unwrap_or_else(|| Utc::now().date_naive());
    st.ent
        .rh_heures_a(s.etablissement_id, s.user_id, &s.role, id, mois)
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/salaries/{id}/heures` (`rh.temps.gerer`) : heure complémentaire ou supplémentaire à valider.
async fn demander_heure(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DemanderHeureBody>,
) -> Res<(StatusCode, Json<HeureDto>)> {
    let r = st
        .ent
        .rh_demander_heure_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(r)))
}

/// `POST /rh/heures/{id}/decision` (`rh.temps.valider`) : valide ou refuse (motif obligatoire pour un refus).
async fn decider_heure(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DecisionBody>,
) -> Res<Json<HeureDto>> {
    st.ent
        .rh_decider_heure_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/heures/{id}/annulation` (`rh.temps.gerer`).
async fn annuler_heure(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<HeureDto>> {
    st.ent
        .rh_annuler_heure_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/regimes-temps/{id}/regularisation` (`rh.temps.gerer`) : propose la régularisation de fin de période.
async fn proposer_regularisation(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<(StatusCode, Json<RegularisationDto>)> {
    let r = st
        .ent
        .rh_proposer_regularisation_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(r)))
}

/// `GET /rh/salaries/{id}/regularisations` (`rh.temps.gerer`).
async fn regularisations(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<RegularisationDto>>> {
    st.ent
        .rh_regularisations_a(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/regularisations/{id}/decision` (`rh.temps.valider`).
async fn decider_regularisation(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DecisionBody>,
) -> Res<Json<RegularisationDto>> {
    st.ent
        .rh_decider_regularisation_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

// ───────────────────────── RH4a ─────────────────────────

/// `GET /paie/periodes` : les périodes de paie de l'établissement.
async fn periodes(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<PeriodeDto>>> {
    st.ent
        .rh_periodes_a(s.etablissement_id, s.user_id, &s.role)
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /paie/periodes` (`paie.variables.gerer`) : ouvre (ou retrouve) la période d'un mois.
async fn ouvrir_periode(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<OuvrirPeriodeBody>,
) -> Res<Json<PeriodeDto>> {
    st.ent
        .rh_ouvrir_periode_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /paie/periodes/{id}/collecte` (`paie.variables.gerer`) : collecte absences, éléments de paie et heures validées.
async fn collecter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ImportVariablesDto>> {
    st.ent
        .rh_importer_variables_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

/// `GET /paie/periodes/{id}/variables` : les variables de la période (gestionnaire).
async fn variables(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<VariableDto>>> {
    st.ent
        .rh_variables_a(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

/// Résultat de `POST /paie/periodes/{id}/validation-variables`.
#[derive(Debug, serde::Serialize)]
struct ValidationVariablesDto {
    validees: u32,
}

/// `POST /paie/periodes/{id}/validation-variables` (`paie.variables.gerer`) : valide les brouillons.
async fn valider(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ValidationVariablesDto>> {
    let validees = st
        .ent
        .rh_valider_variables_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(Json(ValidationVariablesDto { validees }))
}

/// `POST /paie/variables/{id}/annulation` (`paie.variables.gerer`) : annule, jamais ne supprime (motif obligatoire).
async fn annuler_variable(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MotifBody>,
) -> Res<StatusCode> {
    st.ent
        .rh_annuler_variable_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &b.motif,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

// ───────────────────────── RH4b ─────────────────────────

/// `POST /paie/decisions` (`paie.variables.decider`) : prime ou indemnité décidée par la direction (jamais pour soi).
async fn prendre_decision(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<PrendreDecisionBody>,
) -> Res<(StatusCode, Json<DecisionPaieDto>)> {
    let r = st
        .ent
        .rh_prendre_decision_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(r)))
}

/// `POST /paie/periodes/{id}/variables` (`paie.variables.gerer`) : variable posée à la main.
async fn poser_variable(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PoserVariableBody>,
) -> Res<(StatusCode, Json<VariableDto>)> {
    let r = st
        .ent
        .rh_poser_variable_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(r)))
}

/// `POST /paie/variables/{id}/contestation` : le salarié concerné conteste une variable (les autres reçoivent 404).
async fn contester(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MotifBody>,
) -> Res<(StatusCode, Json<ContestationDto>)> {
    let r = st
        .ent
        .rh_contester_variable_a(s.etablissement_id, s.user_id, id, &b.motif, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(r)))
}

/// `GET /paie/periodes/{id}/contestations` : les contestations de la période (gestionnaire).
async fn contestations(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ContestationDto>>> {
    st.ent
        .rh_contestations_a(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /paie/contestations/{id}/reponse` (`paie.variables.gerer`).
async fn repondre(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ReponseBody>,
) -> Res<Json<ContestationDto>> {
    st.ent
        .rh_repondre_contestation_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

/// `GET /paie/mes-periodes` : les périodes où j'ai des variables (le salarié n'a pas la liste de l'établissement).
async fn mes_periodes(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<PeriodeDto>>> {
    st.ent
        .rh_mes_periodes_a(s.etablissement_id, s.user_id)
        .await
        .map(Json)
        .map_err(map_db)
}

/// `GET /paie/periodes/{id}/mes-variables` : mes propres variables du mois (le salarié voit les siennes seulement).
async fn mes_variables(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<VariableDto>>> {
    st.ent
        .rh_mes_variables_a(s.etablissement_id, s.user_id, id)
        .await
        .map(Json)
        .map_err(map_db)
}

// ───────────────────────── RH4c ─────────────────────────

/// `GET /paie/periodes/{id}/controles` : anomalies de la période, bloquantes ou avertissements.
async fn controles(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<AnomaliePeriodeDto>>> {
    st.ent
        .rh_controles_a(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /paie/periodes/{id}/anomalies-motivees` (`paie.arreter`) : motive une anomalie pour pouvoir arrêter.
async fn motiver(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MotiverAnomalieBody>,
) -> Res<StatusCode> {
    st.ent
        .rh_motiver_anomalie_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /paie/periodes/{id}/arret` (`paie.arreter`) : arrête la période ; rejouable sans effet.
async fn arreter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<PeriodeDto>> {
    st.ent
        .rh_arreter_periode_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /paie/periodes/{id}/reouverture` (`paie.arreter`, motif obligatoire).
async fn rouvrir(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MotifBody>,
) -> Res<Json<PeriodeDto>> {
    st.ent
        .rh_rouvrir_periode_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}
