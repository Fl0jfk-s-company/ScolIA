//! Routes du lot D10 du socle 13 : vigilance et pilotage. Règles de vigilance (sensibilité, réglage, évaluation),
//! alertes et leurs raisons, suivi d'un élève par un adulte, synthèse pour le conseil de classe, tableau de bord,
//! pilotage sans nom (registre anonymisé, bilan au conseil d'administration, indicateurs, bilan des situations de
//! harcèlement) et signalements externes tracés avec le rappel « Faits établissement ».
//!
//! L'autorité est `ent-db` (`discipline_d10.rs` : actions `discipline.parametrer`, `discipline.alertes.lire`,
//! `discipline.observer`, `discipline.incidents.traiter`, `discipline.pilotage.lire` du catalogue D-017 ; profil de
//! direction pour tracer un signalement externe). **Aucun contrôle de rôle codé en dur ici.** Les codes sont lus par
//! les listes fermées de `ent-discipline` : un code inconnu est un 422.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::NaiveDate;
use ent_db::discipline_d10::{
    AlerteDetail, AlerteVue, BilanCa, BilanHarcelement, EleveSuiviVue, Indicateurs, LigneRegistre,
    RappelFaitsEtablissement, RegleVigilanceVue, ReglerVigilance, SignalementExterneVue,
    SyntheseConseil, TableauDeBord, TracerSignalementExterne,
};
use ent_db::EntDbError;
use ent_discipline::{
    ClotureAlerte, DestinataireExterne, IndicateurVigilance, ObjetSignalementExterne,
    SensibiliteVigilance,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        // Règles de vigilance (DIS-107)
        .route("/discipline/vigilance/regles", get(regles).post(regler))
        .route("/discipline/vigilance/sensibilite", post(sensibilite))
        .route("/discipline/vigilance/evaluation", post(evaluer))
        // Alertes (DIS-238)
        .route("/discipline/alertes", get(alertes))
        .route("/discipline/alertes/{id}", get(alerte))
        .route(
            "/discipline/alertes/{id}/prise-en-charge",
            post(prendre_en_charge),
        )
        .route("/discipline/alertes/{id}/cloture", post(clore))
        // Suivre un élève (DIS-239)
        .route("/discipline/eleves-suivis", get(eleves_suivis))
        .route("/discipline/eleves/{id}/suivre", post(suivre))
        .route("/discipline/eleves-suivis/{id}/arret", post(arreter))
        // Conseil de classe et tableau de bord (DIS-240, DIS-241)
        .route("/discipline/eleves/{id}/synthese-conseil", get(synthese))
        .route("/discipline/tableau-de-bord", get(tableau_de_bord))
        // Pilotage sans nom (DIS-259, DIS-264, RG-27)
        .route("/discipline/pilotage/registre", get(registre))
        .route("/discipline/pilotage/bilan-ca", get(bilan_ca))
        .route("/discipline/pilotage/indicateurs", get(indicateurs))
        .route("/discipline/pilotage/harcelement", get(bilan_harcelement))
        // Signalements externes (DIS-286, RG-17)
        .route(
            "/discipline/signalements-externes",
            get(signalements_externes).post(tracer),
        )
        .route("/discipline/signalements-externes/rappels", get(rappels))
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

fn json<T: Serialize>(r: Result<T, EntDbError>) -> Res<Json<T>> {
    r.map(Json).map_err(map_db)
}

fn cree<T: Serialize>(r: Result<T, EntDbError>) -> Res<(StatusCode, Json<T>)> {
    r.map(|v| (StatusCode::CREATED, Json(v))).map_err(map_db)
}

fn vide(r: Result<(), EntDbError>) -> Res<StatusCode> {
    r.map(|_| StatusCode::NO_CONTENT).map_err(map_db)
}

// ── Règles de vigilance ────────────────────────────────────────────────────────────────────────────────────

async fn regles(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<RegleVigilanceVue>>> {
    json(
        st.ent
            .discipline_vigilance_regles_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

#[derive(Deserialize)]
struct ReglerEntree {
    indicateur: String,
    seuil: i16,
    fenetre_jours: i16,
    #[serde(default = "vrai")]
    actif: bool,
}

fn vrai() -> bool {
    true
}

async fn regler(
    State(st): State<AppState>,
    s: EntSession,
    Json(e): Json<ReglerEntree>,
) -> Res<Json<RegleVigilanceVue>> {
    let cmd = ReglerVigilance {
        indicateur: lire("indicateur", &e.indicateur, IndicateurVigilance::parse)?,
        seuil: e.seuil,
        fenetre_jours: e.fenetre_jours,
        actif: e.actif,
    };
    json(
        st.ent
            .discipline_vigilance_regler_for_actor(s.etablissement_id, s.user_id, &s.role, cmd)
            .await,
    )
}

#[derive(Deserialize)]
struct SensibiliteEntree {
    sensibilite: String,
}

async fn sensibilite(
    State(st): State<AppState>,
    s: EntSession,
    Json(e): Json<SensibiliteEntree>,
) -> Res<Json<Vec<RegleVigilanceVue>>> {
    let v = lire("sensibilite", &e.sensibilite, SensibiliteVigilance::parse)?;
    json(
        st.ent
            .discipline_vigilance_sensibilite_for_actor(s.etablissement_id, s.user_id, &s.role, v)
            .await,
    )
}

#[derive(Serialize)]
struct Evaluation {
    alertes_creees: usize,
}

async fn evaluer(State(st): State<AppState>, s: EntSession) -> Res<Json<Evaluation>> {
    json(
        st.ent
            .discipline_vigilance_evaluer_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await
            .map(|alertes_creees| Evaluation { alertes_creees }),
    )
}

// ── Alertes ────────────────────────────────────────────────────────────────────────────────────────────────

#[derive(Deserialize, Default)]
struct AlertesQuery {
    #[serde(default)]
    closes: bool,
    eleve_id: Option<Uuid>,
}

async fn alertes(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<AlertesQuery>,
) -> Res<Json<Vec<AlerteVue>>> {
    json(
        st.ent
            .discipline_alertes_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                q.closes,
                q.eleve_id,
            )
            .await,
    )
}

async fn alerte(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<AlerteDetail>> {
    json(
        st.ent
            .discipline_alerte_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn prendre_en_charge(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .discipline_alerte_prendre_en_charge_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
            )
            .await,
    )
}

#[derive(Deserialize)]
struct ClotureEntree {
    cloture: String,
}

async fn clore(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<ClotureEntree>,
) -> Res<StatusCode> {
    let c = lire("cloture", &e.cloture, ClotureAlerte::parse)?;
    vide(
        st.ent
            .discipline_alerte_clore_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
            .await,
    )
}

// ── Suivre un élève ────────────────────────────────────────────────────────────────────────────────────────

async fn eleves_suivis(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<EleveSuiviVue>>> {
    json(
        st.ent
            .discipline_eleves_suivis_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

#[derive(Deserialize, Default)]
struct SuivreEntree {
    jours: Option<i64>,
}

async fn suivre(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<SuivreEntree>,
) -> Res<(StatusCode, Json<EleveSuiviVue>)> {
    cree(
        st.ent
            .discipline_suivre_eleve_for_actor(s.etablissement_id, s.user_id, &s.role, id, e.jours)
            .await,
    )
}

async fn arreter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .discipline_arreter_suivi_eleve_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

// ── Conseil de classe, tableau de bord ─────────────────────────────────────────────────────────────────────

#[derive(Deserialize)]
struct PeriodeQuery {
    du: NaiveDate,
    au: NaiveDate,
}

async fn synthese(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<PeriodeQuery>,
) -> Res<Json<SyntheseConseil>> {
    json(
        st.ent
            .discipline_synthese_conseil_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                q.du,
                q.au,
            )
            .await,
    )
}

async fn tableau_de_bord(State(st): State<AppState>, s: EntSession) -> Res<Json<TableauDeBord>> {
    json(
        st.ent
            .discipline_tableau_de_bord_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

// ── Pilotage sans nom ──────────────────────────────────────────────────────────────────────────────────────

#[derive(Deserialize, Default)]
struct AnneeQuery {
    annee: Option<i32>,
}

async fn registre(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<AnneeQuery>,
) -> Res<Json<Vec<LigneRegistre>>> {
    json(
        st.ent
            .discipline_registre_sanctions_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                q.annee,
            )
            .await,
    )
}

async fn bilan_ca(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<AnneeQuery>,
) -> Res<Json<BilanCa>> {
    json(
        st.ent
            .discipline_bilan_ca_for_actor(s.etablissement_id, s.user_id, &s.role, q.annee)
            .await,
    )
}

async fn indicateurs(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<PeriodeQuery>,
) -> Res<Json<Indicateurs>> {
    json(
        st.ent
            .discipline_indicateurs_for_actor(s.etablissement_id, s.user_id, &s.role, q.du, q.au)
            .await,
    )
}

async fn bilan_harcelement(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<AnneeQuery>,
) -> Res<Json<BilanHarcelement>> {
    json(
        st.ent
            .discipline_bilan_harcelement_for_actor(s.etablissement_id, s.user_id, &s.role, q.annee)
            .await,
    )
}

// ── Signalements externes ──────────────────────────────────────────────────────────────────────────────────

#[derive(Deserialize)]
struct TracerEntree {
    destinataire: String,
    objet: String,
    objet_id: Option<Uuid>,
    signale_le: NaiveDate,
    reference: Option<String>,
}

async fn tracer(
    State(st): State<AppState>,
    s: EntSession,
    Json(e): Json<TracerEntree>,
) -> Res<(StatusCode, Json<SignalementExterneVue>)> {
    let cmd = TracerSignalementExterne {
        destinataire: lire("destinataire", &e.destinataire, DestinataireExterne::parse)?,
        objet: lire("objet", &e.objet, ObjetSignalementExterne::parse)?,
        objet_id: e.objet_id,
        signale_le: e.signale_le,
        reference: e.reference,
    };
    cree(
        st.ent
            .discipline_tracer_signalement_externe_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                cmd,
            )
            .await,
    )
}

#[derive(Deserialize, Default)]
struct ObjetQuery {
    objet_id: Option<Uuid>,
}

async fn signalements_externes(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<ObjetQuery>,
) -> Res<Json<Vec<SignalementExterneVue>>> {
    json(
        st.ent
            .discipline_signalements_externes_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                q.objet_id,
            )
            .await,
    )
}

async fn rappels(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<RappelFaitsEtablissement>>> {
    json(
        st.ent
            .discipline_rappels_faits_etablissement_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
            )
            .await,
    )
}
