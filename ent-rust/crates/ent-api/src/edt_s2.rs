//! Routes du lot S2-5 : emploi du temps (administration, semaine, remplacements,
//! annulations, déplacements, annulation en masse), absences de personnel et délégations.
//!
//! L'autorité est `ent-db` (moteur de droits D-017 : `edt.gerer`, `edt.annuler_masse`,
//! `delegations.gerer`, délégations datées comprises) : ces routes ne font que traduire
//! HTTP ↔ service. L'établissement vient de la session ; une référence d'un autre
//! établissement répond 404. Un créneau en conflit répond 409 avec la liste des conflits.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use chrono::NaiveDate;
use ent_db::{
    AbsenceSeances, Candidat, ChangementEdt, CibleEdt, CmdAnnulationMasse, CmdDeplacement,
    CmdRemplacement, ConflitEdt, CreneauAdmin, CreneauSaisie, Delegation, DelegationSaisie,
    RapportMasse, ResultatCreneau, ResultatException, SemaineEdt,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::referentiel::acteur;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        // Vue de la semaine (personnel, classe, salle, élève) et changements visibles.
        .route("/edt/semaine", get(semaine))
        .route("/eleves/{id}/edt/changements", get(changements))
        // Administration des créneaux (EDT-01/02) et conflits.
        .route(
            "/edt/admin/creneaux",
            get(creneaux_admin).post(creer_creneau),
        )
        .route(
            "/edt/admin/creneaux/{id}",
            put(modifier_creneau).delete(supprimer_creneau),
        )
        .route("/edt/admin/conflits", get(conflits))
        .route("/edt/admin/salles/{id}", put(modifier_salle))
        // Absences de personnel → séances touchées → remplacements (RH-04, EDT-05).
        .route("/edt/absences", get(absences))
        .route("/edt/absences/{id}/seances", get(absence_seances))
        .route("/edt/remplacants", get(remplacants))
        .route("/edt/remplacements", post(organiser_remplacement))
        // Exceptions (EDT-04) et annulation en masse (EDT-08).
        .route("/edt/annulations", post(annuler_seance))
        .route("/edt/changements-salle", post(changer_salle))
        .route("/edt/deplacements", post(deplacer_seance))
        .route("/edt/exceptions-levee", delete(lever_exception))
        .route("/edt/annulation-masse", post(annulation_masse))
        // Socle 10, lot T3 : modifier le réel (journal, lots, grève, salle fermée, correction du passé).
        .route(
            "/edt/modifications",
            get(t3_modifications).post(t3_modifier),
        )
        .route("/edt/modifications/{id}", delete(t3_lever))
        .route("/edt/corrections-passe", post(t3_corriger_passe))
        .route("/edt/lots/apercu", post(t3_lot_apercu))
        .route("/edt/lots", post(t3_lot_appliquer))
        .route("/edt/lots/{id}", delete(t3_lot_lever))
        .route("/edt/greve/candidats", get(t3_greve_candidats))
        .route("/edt/greve", post(t3_greve))
        .route(
            "/edt/salles/{id}/fermeture/propositions",
            get(t3_salle_fermee_propositions),
        )
        .route(
            "/edt/salles/{id}/fermeture",
            post(t3_salle_fermee_appliquer),
        )
        .route("/edt/seances/{id}/rattrapage", get(t3_rattrapage))
        .route("/edt/seances-non-assurees", get(t3_non_assurees))
        .route("/edt/seances-du-jour", get(t3_seances_du_jour))
        // Socle 10, lot T4 : « demain », élèves sans cours, « maintenant » (lecture journalisée pour un élève).
        .route("/edt/demain", get(t4_demain))
        .route("/edt/sans-cours", get(t4_sans_cours))
        .route("/edt/maintenant/eleves/{id}", get(t4_maintenant_eleve))
        .route("/edt/maintenant/salles/{id}", get(t4_maintenant_salle))
        .route(
            "/edt/maintenant/professeurs/{id}",
            get(t4_maintenant_professeur),
        )
        // Socle 10, lot T4 : accusé d'un changement de dernière minute, relevé des localisations, écran du hall.
        .route("/edt/changements-a-confirmer", get(t4_a_confirmer))
        .route("/edt/changements-a-confirmer/{id}/vu", post(t4_vu))
        .route("/edt/localisation/releve", get(t4_releve))
        .route(
            "/edt/affichages",
            get(t4_affichages).post(t4_affichage_creer),
        )
        .route("/edt/affichages/{id}", delete(t4_affichage_revoquer))
        .route("/edt/hall/{jeton}", get(t4_hall))
        // Délégations datées (ADM-04).
        .route("/delegations", get(delegations).post(accorder_delegation))
        .route("/delegations/mes", get(mes_delegations))
        .route("/delegations/{id}/revoquer", post(revoquer_delegation))
}

// ───── Semaine ─────

#[derive(Debug, Deserialize)]
struct SemaineQuery {
    /// `personnel` (défaut : soi), `classe`, `salle`, `eleve`.
    #[serde(default)]
    cible: Option<String>,
    #[serde(default)]
    id: Option<Uuid>,
    #[serde(default)]
    salle: Option<String>,
    #[serde(default)]
    jour: Option<NaiveDate>,
}

async fn semaine(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<SemaineQuery>,
) -> Res<Json<SemaineEdt>> {
    let mauvaise = || (StatusCode::BAD_REQUEST, "cible invalide".to_string());
    let cible = match q.cible.as_deref().unwrap_or("personnel") {
        "personnel" => CibleEdt::Personnel(q.id.unwrap_or(session.user_id)),
        "classe" => CibleEdt::Classe(q.id.ok_or_else(mauvaise)?),
        "salle" => CibleEdt::Salle(
            q.salle
                .clone()
                .filter(|x| !x.trim().is_empty())
                .ok_or_else(mauvaise)?,
        ),
        "eleve" => CibleEdt::Eleve(q.id.ok_or_else(mauvaise)?),
        _ => return Err(mauvaise()),
    };
    // D8 (socle 10 T0) : jour de l'établissement (fuseau du paramètre), pas le jour UTC.
    let jour = match q.jour {
        Some(j) => j,
        None => s
            .ent
            .aujourdhui_etablissement(session.etablissement_id)
            .await
            .map_err(map_db)?,
    };
    Ok(Json(
        s.ent
            .edt_semaine(&acteur(&session), cible, jour)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct Periode {
    du: NaiveDate,
    au: NaiveDate,
}

async fn changements(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Query(p): Query<Periode>,
) -> Res<Json<Vec<ChangementEdt>>> {
    Ok(Json(
        s.ent
            .edt_changements(&acteur(&session), id, p.du, p.au)
            .await
            .map_err(map_db)?,
    ))
}

// ───── Créneaux ─────

#[derive(Debug, Deserialize)]
struct FiltreCreneaux {
    #[serde(default)]
    classe: Option<String>,
    #[serde(default)]
    prof: Option<Uuid>,
    #[serde(default)]
    salle: Option<String>,
}

async fn creneaux_admin(
    State(s): State<AppState>,
    session: EntSession,
    Query(f): Query<FiltreCreneaux>,
) -> Res<Json<Vec<CreneauAdmin>>> {
    Ok(Json(
        s.ent
            .edt_creneaux_admin(
                &acteur(&session),
                f.classe.as_deref(),
                f.prof,
                f.salle.as_deref(),
            )
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize, Default)]
struct ApercuQuery {
    #[serde(default)]
    apercu: bool,
}

#[derive(Debug, Serialize)]
struct ConflitsReponse {
    message: &'static str,
    conflits: Vec<ConflitEdt>,
}

fn reponse_creneau(
    r: ResultatCreneau,
    cree: bool,
) -> Result<(StatusCode, Json<serde_json::Value>), (StatusCode, Json<ConflitsReponse>)> {
    match r {
        ResultatCreneau::Enregistre { creneau } => Ok((
            if cree && creneau.is_some() {
                StatusCode::CREATED
            } else {
                StatusCode::OK
            },
            Json(serde_json::json!({ "resultat": "enregistre", "creneau": creneau })),
        )),
        ResultatCreneau::Conflits { conflits } => Err((
            StatusCode::CONFLICT,
            Json(ConflitsReponse {
                message: "conflit d'emploi du temps",
                conflits,
            }),
        )),
    }
}

async fn creer_creneau(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<ApercuQuery>,
    Json(body): Json<CreneauSaisie>,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    match s
        .ent
        .edt_creneau_creer(&acteur(&session), &body, q.apercu)
        .await
    {
        Ok(r) => match reponse_creneau(r, true) {
            Ok(ok) => ok.into_response(),
            Err(conflit) => conflit.into_response(),
        },
        Err(e) => map_db(e).into_response(),
    }
}

async fn modifier_creneau(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<ApercuQuery>,
    Json(body): Json<CreneauSaisie>,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    match s
        .ent
        .edt_creneau_modifier(&acteur(&session), id, &body, q.apercu)
        .await
    {
        Ok(r) => match reponse_creneau(r, false) {
            Ok(ok) => ok.into_response(),
            Err(conflit) => conflit.into_response(),
        },
        Err(e) => map_db(e).into_response(),
    }
}

async fn supprimer_creneau(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .edt_creneau_supprimer(&acteur(&session), id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn conflits(State(s): State<AppState>, session: EntSession) -> Res<Json<Vec<ConflitEdt>>> {
    Ok(Json(
        s.ent
            .edt_conflits(&acteur(&session))
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct SalleBody {
    libelle: String,
    #[serde(default)]
    capacite: Option<i32>,
    #[serde(default = "vrai")]
    actif: bool,
}

fn vrai() -> bool {
    true
}

async fn modifier_salle(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SalleBody>,
) -> Res<StatusCode> {
    s.ent
        .edt_salle_modifier(&acteur(&session), id, &b.libelle, b.capacite, b.actif)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

// ───── Absences, remplaçants, remplacements ─────

async fn absences(
    State(s): State<AppState>,
    session: EntSession,
    Query(p): Query<Periode>,
) -> Res<Json<Vec<AbsenceSeances>>> {
    Ok(Json(
        s.ent
            .edt_absences(&acteur(&session), p.du, p.au)
            .await
            .map_err(map_db)?,
    ))
}

async fn absence_seances(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<AbsenceSeances>> {
    Ok(Json(
        s.ent
            .edt_absence_seances(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct RemplacantsQuery {
    creneau_id: Uuid,
    jour: NaiveDate,
    #[serde(default)]
    tous: bool,
}

async fn remplacants(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<RemplacantsQuery>,
) -> Res<Json<Vec<Candidat>>> {
    Ok(Json(
        s.ent
            .edt_candidats_remplacants(&acteur(&session), q.creneau_id, q.jour, q.tous)
            .await
            .map_err(map_db)?,
    ))
}

async fn organiser_remplacement(
    State(s): State<AppState>,
    session: EntSession,
    Json(cmd): Json<CmdRemplacement>,
) -> Res<(StatusCode, Json<ResultatException>)> {
    let r = s
        .ent
        .edt_organiser_remplacement(&acteur(&session), &cmd)
        .await
        .map_err(map_db)?;
    Ok((
        if r.deja_fait {
            StatusCode::OK
        } else {
            StatusCode::CREATED
        },
        Json(r),
    ))
}

// ───── Exceptions ─────

#[derive(Debug, Deserialize)]
struct AnnulationBody {
    creneau_id: Uuid,
    jour: NaiveDate,
    #[serde(default)]
    absence_rh_id: Option<Uuid>,
}

async fn annuler_seance(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<AnnulationBody>,
) -> Res<(StatusCode, Json<ResultatException>)> {
    let r = s
        .ent
        .edt_annuler_seance(&acteur(&session), b.creneau_id, b.jour, b.absence_rh_id)
        .await
        .map_err(map_db)?;
    Ok((
        if r.deja_fait {
            StatusCode::OK
        } else {
            StatusCode::CREATED
        },
        Json(r),
    ))
}

#[derive(Debug, Deserialize)]
struct SalleChangeBody {
    creneau_id: Uuid,
    jour: NaiveDate,
    salle: String,
}

async fn changer_salle(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<SalleChangeBody>,
) -> Res<(StatusCode, Json<ResultatException>)> {
    let r = s
        .ent
        .edt_changer_salle(&acteur(&session), b.creneau_id, b.jour, &b.salle)
        .await
        .map_err(map_db)?;
    Ok((
        if r.deja_fait {
            StatusCode::OK
        } else {
            StatusCode::CREATED
        },
        Json(r),
    ))
}

async fn deplacer_seance(
    State(s): State<AppState>,
    session: EntSession,
    Json(cmd): Json<CmdDeplacement>,
) -> Res<(StatusCode, Json<ResultatException>)> {
    let r = s
        .ent
        .edt_deplacer_seance(&acteur(&session), &cmd)
        .await
        .map_err(map_db)?;
    Ok((
        if r.deja_fait {
            StatusCode::OK
        } else {
            StatusCode::CREATED
        },
        Json(r),
    ))
}

#[derive(Debug, Deserialize)]
struct LeverQuery {
    creneau_id: Uuid,
    jour: NaiveDate,
}

async fn lever_exception(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<LeverQuery>,
) -> Res<StatusCode> {
    let leve = s
        .ent
        .edt_lever_exception(&acteur(&session), q.creneau_id, q.jour)
        .await
        .map_err(map_db)?;
    Ok(if leve {
        StatusCode::NO_CONTENT
    } else {
        StatusCode::NOT_FOUND
    })
}

async fn annulation_masse(
    State(s): State<AppState>,
    session: EntSession,
    Json(cmd): Json<CmdAnnulationMasse>,
) -> Res<(StatusCode, Json<RapportMasse>)> {
    let r = s
        .ent
        .edt_annulation_masse(&acteur(&session), &cmd)
        .await
        .map_err(map_db)?;
    let code = if r.apercu || r.deja_applique {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };
    Ok((code, Json(r)))
}

// ───── Délégations ─────

#[derive(Debug, Deserialize)]
struct DelegationsQuery {
    #[serde(default)]
    en_cours: bool,
}

async fn delegations(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<DelegationsQuery>,
) -> Res<Json<Vec<Delegation>>> {
    Ok(Json(
        s.ent
            .delegations_lister(&acteur(&session), q.en_cours)
            .await
            .map_err(map_db)?,
    ))
}

async fn mes_delegations(
    State(s): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<Delegation>>> {
    Ok(Json(
        s.ent
            .delegations_mes(&acteur(&session))
            .await
            .map_err(map_db)?,
    ))
}

async fn accorder_delegation(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<DelegationSaisie>,
) -> Res<(StatusCode, Json<Delegation>)> {
    Ok((
        StatusCode::CREATED,
        Json(
            s.ent
                .delegation_accorder(&acteur(&session), &b)
                .await
                .map_err(map_db)?,
        ),
    ))
}

async fn revoquer_delegation(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Delegation>> {
    Ok(Json(
        s.ent
            .delegation_revoquer(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

// ───── Socle 10, lot T3 : modifier le réel ─────
//
// L'autorité est `ent-db` (`edt.modifier`, `edt.modifier_lieu`, `edt.lot_appliquer`, `edt.corriger_passe`,
// `edt.forcer_conflit`, `edt.modifications_lire`, `edt.motif_interne_lire`) : ces routes traduisent HTTP ↔ service.
// Un conflit dur répond **409** avec la liste des conflits (codes, décomptes, séance en face : aucun nom).

use ent_db::edt_lots::{
    ApercuLot, CandidatGreve, CmdGreve, CmdLot, CmdSalleFermee, DemiJournee, PropositionLieu,
    ResultatLeveeLot, ResultatLot, ResultatSalleFermee,
};
use ent_db::edt_modif::{CmdModifierSeance, ResultatModif};
use ent_db::edt_modif_ops::{
    CmdCorrectionPasse, FiltreModifications, ModificationVue, PlageRattrapage, ResultatCorrection,
    ResultatLevee, SeanceNonAssuree,
};

async fn t3_modifier(
    State(s): State<AppState>,
    session: EntSession,
    Json(cmd): Json<CmdModifierSeance>,
) -> Res<(StatusCode, Json<ResultatModif>)> {
    let r = s
        .ent
        .edt_modifier_seance(&acteur(&session), &cmd)
        .await
        .map_err(map_db)?;
    let code = if r.apercu || r.deja_fait {
        StatusCode::OK
    } else if r.applique {
        StatusCode::CREATED
    } else {
        StatusCode::CONFLICT
    };
    Ok((code, Json(r)))
}

async fn t3_lever(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ResultatLevee>> {
    Ok(Json(
        s.ent
            .edt_lever_modification(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct SeancesDuJourQuery {
    jour: NaiveDate,
    #[serde(default)]
    classe_id: Option<Uuid>,
    #[serde(default)]
    prof_user_id: Option<Uuid>,
}

async fn t3_seances_du_jour(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<SeancesDuJourQuery>,
) -> Res<Json<Vec<ent_db::edt_seances_liste::SeanceDuJour>>> {
    Ok(Json(
        s.ent
            .edt_seances_du_jour(&acteur(&session), q.jour, q.classe_id, q.prof_user_id)
            .await
            .map_err(map_db)?,
    ))
}

async fn t3_modifications(
    State(s): State<AppState>,
    session: EntSession,
    Query(f): Query<FiltreModifications>,
) -> Res<Json<Vec<ModificationVue>>> {
    Ok(Json(
        s.ent
            .edt_modifications(&acteur(&session), &f)
            .await
            .map_err(map_db)?,
    ))
}

async fn t3_corriger_passe(
    State(s): State<AppState>,
    session: EntSession,
    Json(cmd): Json<CmdCorrectionPasse>,
) -> Res<(StatusCode, Json<ResultatCorrection>)> {
    let r = s
        .ent
        .edt_corriger_seance_passee(&acteur(&session), &cmd)
        .await
        .map_err(map_db)?;
    Ok((
        if r.deja_fait {
            StatusCode::OK
        } else {
            StatusCode::CREATED
        },
        Json(r),
    ))
}

async fn t3_lot_apercu(
    State(s): State<AppState>,
    session: EntSession,
    Json(cmd): Json<CmdLot>,
) -> Res<Json<ApercuLot>> {
    Ok(Json(
        s.ent
            .edt_lot_apercu(&acteur(&session), &cmd)
            .await
            .map_err(map_db)?,
    ))
}

async fn t3_lot_appliquer(
    State(s): State<AppState>,
    session: EntSession,
    Json(cmd): Json<CmdLot>,
) -> Res<(StatusCode, Json<ResultatLot>)> {
    let r = s
        .ent
        .edt_lot_appliquer(&acteur(&session), &cmd)
        .await
        .map_err(map_db)?;
    Ok((
        if r.apercu || r.deja_applique {
            StatusCode::OK
        } else {
            StatusCode::CREATED
        },
        Json(r),
    ))
}

async fn t3_lot_lever(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ResultatLeveeLot>> {
    Ok(Json(
        s.ent
            .edt_lot_lever(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct GreveQuery {
    jour: NaiveDate,
    #[serde(default = "demi_journee_defaut")]
    demi_journee: DemiJournee,
}

fn demi_journee_defaut() -> DemiJournee {
    DemiJournee::Matin
}

async fn t3_greve_candidats(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<GreveQuery>,
) -> Res<Json<Vec<CandidatGreve>>> {
    Ok(Json(
        s.ent
            .edt_greve_candidats(&acteur(&session), q.jour, q.demi_journee)
            .await
            .map_err(map_db)?,
    ))
}

async fn t3_greve(
    State(s): State<AppState>,
    session: EntSession,
    Json(cmd): Json<CmdGreve>,
) -> Res<(StatusCode, Json<ResultatLot>)> {
    let r = s
        .ent
        .edt_greve_du_jour(&acteur(&session), &cmd)
        .await
        .map_err(map_db)?;
    Ok((
        if r.apercu || r.deja_applique {
            StatusCode::OK
        } else {
            StatusCode::CREATED
        },
        Json(r),
    ))
}

#[derive(Debug, Deserialize)]
struct PlageQuery {
    du: NaiveDate,
    au: NaiveDate,
}

async fn t3_salle_fermee_propositions(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<PlageQuery>,
) -> Res<Json<Vec<PropositionLieu>>> {
    Ok(Json(
        s.ent
            .edt_salle_fermee_propositions(&acteur(&session), id, q.du, q.au)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct SalleFermeeBody {
    du: NaiveDate,
    au: NaiveDate,
    propositions: Vec<(Uuid, Uuid)>,
    #[serde(default)]
    motif_public_code: Option<String>,
    #[serde(default)]
    motif_public: Option<String>,
    #[serde(default)]
    motif_interne: Option<String>,
    #[serde(default)]
    cle: Option<String>,
}

async fn t3_salle_fermee_appliquer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SalleFermeeBody>,
) -> Res<(StatusCode, Json<ResultatSalleFermee>)> {
    let cmd = CmdSalleFermee {
        salle_id: id,
        du: b.du,
        au: b.au,
        propositions: b.propositions,
        motif_public_code: b.motif_public_code.unwrap_or_else(|| "travaux".to_string()),
        motif_public: b.motif_public,
        motif_interne: b.motif_interne,
        cle: b.cle,
    };
    let r = s
        .ent
        .edt_salle_fermee_appliquer(&acteur(&session), &cmd)
        .await
        .map_err(map_db)?;
    Ok((
        if r.deja_applique {
            StatusCode::OK
        } else {
            StatusCode::CREATED
        },
        Json(r),
    ))
}

async fn t3_rattrapage(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<PlageQuery>,
) -> Res<Json<Vec<PlageRattrapage>>> {
    Ok(Json(
        s.ent
            .edt_rattrapage_propositions(&acteur(&session), id, q.du, q.au)
            .await
            .map_err(map_db)?,
    ))
}

async fn t3_non_assurees(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<PlageQuery>,
) -> Res<Json<Vec<SeanceNonAssuree>>> {
    Ok(Json(
        s.ent
            .edt_seances_non_assurees(&acteur(&session), q.du, q.au)
            .await
            .map_err(map_db)?,
    ))
}

// ───── Socle 10, lot T4 : « demain » et « maintenant » ─────

use ent_db::edt_demain::{
    DemainQuery, EleveSansCours, Maintenant, OccupationSalle, PresenceProfesseur, TableauDemain,
};

async fn t4_demain(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<DemainQuery>,
) -> Res<Json<TableauDemain>> {
    Ok(Json(
        s.ent
            .edt_tableau_demain(&acteur(&session), q.jour)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct SansCoursQuery {
    jour: NaiveDate,
    #[serde(default)]
    debut: Option<chrono::NaiveTime>,
    #[serde(default)]
    fin: Option<chrono::NaiveTime>,
}

async fn t4_sans_cours(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<SansCoursQuery>,
) -> Res<Json<Vec<EleveSansCours>>> {
    Ok(Json(
        s.ent
            .edt_eleves_sans_cours(&acteur(&session), q.jour, q.debut, q.fin)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct MaintenantEleveQuery {
    /// `remise`, `urgence`, `recherche` ou `infirmerie` : l'usage est journalisé.
    usage: String,
    /// La personne pour qui l'on regarde (un adulte qui vient chercher l'enfant) : sous interdiction, « indisponible ».
    #[serde(default)]
    personne: Option<Uuid>,
}

async fn t4_maintenant_eleve(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<MaintenantEleveQuery>,
) -> Res<Json<Maintenant>> {
    Ok(Json(
        s.ent
            .edt_maintenant_eleve(&acteur(&session), id, &q.usage, q.personne, None)
            .await
            .map_err(map_db)?,
    ))
}

async fn t4_maintenant_salle(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<OccupationSalle>> {
    Ok(Json(
        s.ent
            .edt_maintenant_salle(&acteur(&session), id, None)
            .await
            .map_err(map_db)?,
    ))
}

async fn t4_maintenant_professeur(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<PresenceProfesseur>> {
    Ok(Json(
        s.ent
            .edt_maintenant_professeur(&acteur(&session), id, None)
            .await
            .map_err(map_db)?,
    ))
}

use ent_db::edt_t4_complements::{
    AffichageCree, AffichageHall, ChangementAConfirmer, ReleveLocalisation,
};

async fn t4_a_confirmer(
    State(s): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<ChangementAConfirmer>>> {
    Ok(Json(
        s.ent
            .edt_changements_a_confirmer(&acteur(&session))
            .await
            .map_err(map_db)?,
    ))
}

async fn t4_vu(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .edt_confirmer_changement(&acteur(&session), id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn t4_releve(
    State(s): State<AppState>,
    session: EntSession,
    Query(p): Query<Periode>,
) -> Res<Json<Vec<ReleveLocalisation>>> {
    Ok(Json(
        s.ent
            .edt_releve_localisation(&acteur(&session), p.du, p.au)
            .await
            .map_err(map_db)?,
    ))
}

async fn t4_affichages(
    State(s): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<AffichageHall>>> {
    Ok(Json(
        s.ent
            .edt_affichages(&acteur(&session))
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct AffichageBody {
    libelle: String,
}

async fn t4_affichage_creer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<AffichageBody>,
) -> Res<(StatusCode, Json<AffichageCree>)> {
    Ok((
        StatusCode::CREATED,
        Json(
            s.ent
                .edt_affichage_creer(&acteur(&session), &b.libelle)
                .await
                .map_err(map_db)?,
        ),
    ))
}

async fn t4_affichage_revoquer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .edt_affichage_revoquer(&acteur(&session), id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Route publique de l'écran du hall : le jeton seul, réponse jamais mise en cache ni indexée.
async fn t4_hall(State(s): State<AppState>, Path(jeton): Path<String>) -> axum::response::Response {
    use axum::http::{header, HeaderValue};
    use axum::response::IntoResponse;
    match s.ent.edt_hall_par_jeton(&jeton).await {
        Ok(ecran) => {
            let mut r = Json(ecran).into_response();
            let h = r.headers_mut();
            h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            h.insert("x-robots-tag", HeaderValue::from_static("noindex"));
            r
        }
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}
