//! Routes du socle 33 : continuité pédagogique (VI6, VI7) et exploitation de la visio (VI12).
//! Établissement et acteur viennent de la session ; droits et règles dans `ent-db`.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::{NaiveDate, Utc};
use ent_db::{
    Activation, ApercuActivation, BilanPurge, ControlesPreparation, DemandeActivation, EleveNomme,
    JourContinuite, LigneJournalVisio, LigneTableau, MaConnexion, MembreCellule, Perimetre,
    PlanDetail, PretOuvert, ScenarioContinuite, SeanceProposee, UsageVisio,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    let base = "/visio/continuite";
    let a = |s: &str| format!("{base}{s}");
    Router::new()
        .route(&a("/plan"), get(plan).post(preparer))
        .route(&a("/plan/{id}/cellule"), put(cellule))
        .route(&a("/plan/{id}/scenario"), put(scenario))
        .route(&a("/plan/{id}/section"), put(section))
        .route(&a("/plan/{id}/valider"), post(valider))
        .route(&a("/plan/{id}/publier"), post(publier))
        .route(&a("/controles"), get(controles))
        .route(&a("/apercu"), post(apercu))
        .route(&a("/fermeture"), post(fermeture))
        .route(&a("/activations"), get(activations).post(activer))
        .route(&a("/activations/{id}"), put(modifier))
        .route(&a("/activations/{id}/desactiver"), post(desactiver))
        .route(&a("/activations/{id}/seances"), get(seances))
        .route(
            &a("/activations/{id}/demi-groupes"),
            post(demi_groupes).put(deplacer),
        )
        .route(&a("/activations/{id}/annonce"), get(annonce))
        .route(&a("/activations/{id}/tableau"), get(tableau))
        .route(&a("/activations/{id}/non-joints"), get(non_joints))
        .route(&a("/activations/{id}/contacts"), post(contact))
        .route(&a("/activations/{id}/accueil"), get(accueil))
        .route(&a("/activations/{id}/prets"), get(prets))
        .route(&a("/activations/{id}/bilan"), put(bilan))
        .route(&a("/activations/{id}/capacite"), put(reserver_capacite))
        .route(&a("/capacite"), get(capacite))
        .route(&a("/prioritaires"), get(prioritaires).put(prioritaire))
        .route(&a("/equipement"), put(equipement))
        .route(&a("/mes-seances"), get(mes_seances))
        .route(&a("/aujourdhui"), get(aujourdhui))
        .route("/visio/exploitation/usage", get(usage))
        .route("/visio/exploitation/journal", get(journal))
        .route("/visio/exploitation/mes-connexions", get(mes_connexions))
        .route("/visio/exploitation/purge", post(purge))
}

macro_rules! appel {
    ($e:expr) => {
        $e.await.map_err(map_db)
    };
}

async fn plan(State(s): State<AppState>, se: EntSession) -> Res<Json<Option<PlanDetail>>> {
    Ok(Json(appel!(s.ent.continuite_plan_a(
        se.etablissement_id,
        se.user_id,
        &se.role,
        Utc::now()
    ))?))
}

async fn preparer(State(s): State<AppState>, se: EntSession) -> Res<Json<PlanDetail>> {
    Ok(Json(appel!(s.ent.continuite_preparer_a(
        se.etablissement_id,
        se.user_id,
        &se.role,
        Utc::now()
    ))?))
}

#[derive(Deserialize)]
struct Cellule {
    membres: Vec<MembreCellule>,
}

async fn cellule(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Cellule>,
) -> Res<StatusCode> {
    appel!(s
        .ent
        .continuite_cellule_a(se.etablissement_id, se.user_id, &se.role, id, &b.membres))?;
    Ok(StatusCode::NO_CONTENT)
}

async fn scenario(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ScenarioContinuite>,
) -> Res<StatusCode> {
    appel!(s
        .ent
        .continuite_scenario_a(se.etablissement_id, se.user_id, &se.role, id, &b))?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct Section {
    code: String,
    texte: String,
}

async fn section(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Section>,
) -> Res<StatusCode> {
    appel!(s.ent.continuite_section_a(
        se.etablissement_id,
        se.user_id,
        &se.role,
        id,
        &b.code,
        &b.texte
    ))?;
    Ok(StatusCode::NO_CONTENT)
}

async fn valider(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    appel!(s
        .ent
        .continuite_valider_a(se.etablissement_id, se.user_id, &se.role, id, Utc::now()))?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct Publication {
    resume_familles: Option<String>,
}

async fn publier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Publication>,
) -> Res<StatusCode> {
    appel!(s.ent.continuite_publier_a(
        se.etablissement_id,
        se.user_id,
        &se.role,
        id,
        b.resume_familles.as_deref(),
        Utc::now()
    ))?;
    Ok(StatusCode::NO_CONTENT)
}

async fn controles(State(s): State<AppState>, se: EntSession) -> Res<Json<ControlesPreparation>> {
    Ok(Json(appel!(s.ent.continuite_controles_a(
        se.etablissement_id,
        se.user_id,
        &se.role,
        Utc::now()
    ))?))
}

async fn apercu(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<DemandeActivation>,
) -> Res<Json<ApercuActivation>> {
    Ok(Json(appel!(s.ent.continuite_apercu_a(
        se.etablissement_id,
        se.user_id,
        &se.role,
        &b,
        Utc::now()
    ))?))
}

#[derive(Deserialize)]
struct Activer {
    #[serde(flatten)]
    demande: DemandeActivation,
    #[serde(default)]
    confirme: bool,
}

#[derive(Serialize)]
struct Cree {
    id: Uuid,
}

async fn activer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<Activer>,
) -> Res<(StatusCode, Json<Cree>)> {
    let id = appel!(s.ent.continuite_activer_a(
        se.etablissement_id,
        se.user_id,
        &se.role,
        &b.demande,
        b.confirme,
        Utc::now()
    ))?;
    Ok((StatusCode::CREATED, Json(Cree { id })))
}

#[derive(Deserialize)]
struct Fermeture {
    jour: NaiveDate,
    motif: String,
    #[serde(default)]
    confirme: bool,
}

async fn fermeture(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<Fermeture>,
) -> Res<(StatusCode, Json<Cree>)> {
    let id = appel!(s.ent.continuite_fermeture_a(
        se.etablissement_id,
        se.user_id,
        &se.role,
        b.jour,
        &b.motif,
        b.confirme,
        Utc::now()
    ))?;
    Ok((StatusCode::CREATED, Json(Cree { id })))
}

async fn activations(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<Activation>>> {
    Ok(Json(appel!(s.ent.continuite_activations_a(
        se.etablissement_id,
        &se.role,
        Utc::now()
    ))?))
}

#[derive(Deserialize)]
struct Modification {
    fin: Option<NaiveDate>,
    perimetres: Option<Vec<Perimetre>>,
}

async fn modifier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Modification>,
) -> Res<StatusCode> {
    appel!(s.ent.continuite_modifier_a(
        se.etablissement_id,
        se.user_id,
        &se.role,
        id,
        b.fin,
        b.perimetres.as_deref(),
        Utc::now()
    ))?;
    Ok(StatusCode::NO_CONTENT)
}

async fn desactiver(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    appel!(s.ent.continuite_desactiver_a(
        se.etablissement_id,
        se.user_id,
        &se.role,
        id,
        Utc::now()
    ))?;
    Ok(StatusCode::NO_CONTENT)
}

async fn seances(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<SeanceProposee>>> {
    Ok(Json(appel!(s.ent.continuite_seances_a(
        se.etablissement_id,
        se.user_id,
        &se.role,
        id
    ))?))
}

async fn mes_seances(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<SeanceProposee>>> {
    Ok(Json(appel!(s.ent.continuite_mes_seances_a(
        se.etablissement_id,
        se.user_id,
        &se.role,
        Utc::now()
    ))?))
}

async fn demi_groupes(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<u64>> {
    Ok(Json(appel!(s.ent.continuite_demi_groupes_a(
        se.etablissement_id,
        se.user_id,
        &se.role,
        id
    ))?))
}

#[derive(Deserialize)]
struct Deplacement {
    eleve_id: Uuid,
    code: String,
}

async fn deplacer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Deplacement>,
) -> Res<StatusCode> {
    appel!(s.ent.continuite_demi_groupe_deplacer_a(
        se.etablissement_id,
        se.user_id,
        &se.role,
        id,
        b.eleve_id,
        &b.code
    ))?;
    Ok(StatusCode::NO_CONTENT)
}

async fn annonce(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<String>> {
    Ok(Json(appel!(s.ent.continuite_annonce_a(
        se.etablissement_id,
        se.user_id,
        &se.role,
        id
    ))?))
}

async fn tableau(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<LigneTableau>>> {
    Ok(Json(appel!(s.ent.continuite_tableau_a(
        se.etablissement_id,
        se.user_id,
        &se.role,
        id,
        Utc::now()
    ))?))
}

async fn non_joints(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<EleveNomme>>> {
    Ok(Json(appel!(s.ent.continuite_non_joints_a(
        se.etablissement_id,
        se.user_id,
        &se.role,
        id,
        Utc::now()
    ))?))
}

#[derive(Deserialize)]
struct Contact {
    eleve_id: Uuid,
    moyen: String,
}

async fn contact(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Contact>,
) -> Res<StatusCode> {
    appel!(s.ent.continuite_contact_a(
        se.etablissement_id,
        se.user_id,
        &se.role,
        id,
        b.eleve_id,
        &b.moyen,
        Utc::now()
    ))?;
    Ok(StatusCode::NO_CONTENT)
}

async fn accueil(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<EleveNomme>>> {
    Ok(Json(appel!(s.ent.continuite_accueil_a(
        se.etablissement_id,
        se.user_id,
        &se.role,
        id
    ))?))
}

async fn prets(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<PretOuvert>>> {
    Ok(Json(appel!(s.ent.continuite_prets_a(
        se.etablissement_id,
        se.user_id,
        &se.role,
        id
    ))?))
}

#[derive(Deserialize)]
struct Bilan {
    texte: String,
}

#[derive(Serialize)]
struct ChiffresBilan {
    eleves_non_joints: i32,
    materiel_non_rendu: i32,
}

async fn bilan(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Bilan>,
) -> Res<Json<ChiffresBilan>> {
    let (n, m) = appel!(s.ent.continuite_bilan_a(
        se.etablissement_id,
        se.user_id,
        &se.role,
        id,
        &b.texte,
        Utc::now()
    ))?;
    Ok(Json(ChiffresBilan {
        eleves_non_joints: n,
        materiel_non_rendu: m,
    }))
}

#[derive(Deserialize)]
struct Capacite {
    participants_max: i32,
}

async fn reserver_capacite(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Capacite>,
) -> Res<StatusCode> {
    appel!(s.ent.visio_capacite_reserver_a(
        se.etablissement_id,
        se.user_id,
        &se.role,
        id,
        b.participants_max
    ))?;
    Ok(StatusCode::NO_CONTENT)
}

async fn capacite(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<(Uuid, i32)>>> {
    Ok(Json(appel!(s.ent.visio_capacite_a(
        se.etablissement_id,
        se.user_id,
        &se.role
    ))?))
}

async fn prioritaires(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<EleveNomme>>> {
    Ok(Json(appel!(s.ent.continuite_prioritaires_a(
        se.etablissement_id,
        se.user_id,
        &se.role
    ))?))
}

#[derive(Deserialize)]
struct Prioritaire {
    eleve_id: Uuid,
    inscrit: bool,
}

async fn prioritaire(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<Prioritaire>,
) -> Res<StatusCode> {
    appel!(s.ent.continuite_prioritaire_a(
        se.etablissement_id,
        se.user_id,
        &se.role,
        b.eleve_id,
        b.inscrit,
        Utc::now()
    ))?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct Equipement {
    eleve_id: Uuid,
    sans_equipement: bool,
}

async fn equipement(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<Equipement>,
) -> Res<StatusCode> {
    appel!(s.ent.continuite_sans_equipement_a(
        se.etablissement_id,
        se.user_id,
        &se.role,
        b.eleve_id,
        b.sans_equipement
    ))?;
    Ok(StatusCode::NO_CONTENT)
}

async fn aujourdhui(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<JourContinuite>>> {
    Ok(Json(appel!(s.ent.continuite_aujourdhui_a(
        se.etablissement_id,
        se.user_id,
        &se.role,
        Utc::now()
    ))?))
}

#[derive(Deserialize)]
struct Depuis {
    depuis: NaiveDate,
}

async fn usage(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<Depuis>,
) -> Res<Json<UsageVisio>> {
    Ok(Json(appel!(s.ent.visio_usage_a(
        se.etablissement_id,
        se.user_id,
        &se.role,
        q.depuis
    ))?))
}

async fn journal(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<LigneJournalVisio>>> {
    Ok(Json(appel!(s.ent.visio_journal_a(
        se.etablissement_id,
        se.user_id,
        &se.role
    ))?))
}

async fn mes_connexions(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<MaConnexion>>> {
    Ok(Json(appel!(s
        .ent
        .visio_mes_connexions_a(se.etablissement_id, se.user_id))?))
}

async fn purge(State(s): State<AppState>, se: EntSession) -> Res<Json<BilanPurge>> {
    let service = crate::visio_enregistrement::service();
    Ok(Json(appel!(s.ent.visio_purger_pour_acteur_a(
        se.etablissement_id,
        se.user_id,
        &se.role,
        service,
        Utc::now()
    ))?))
}
