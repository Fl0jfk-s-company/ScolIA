//! Routes du lot D9 du socle 13 : harcèlement. Recueil des signalements (tout compte), situations (référents,
//! personnes, étapes, faits établis, suites liées, transmissions, clôture), éloignements et consignes, mesures de
//! protection, information et vue de la famille de l'élève cible.
//!
//! L'autorité est `ent-db` (`discipline_d9.rs` : action `discipline.harcelement.gerer` du catalogue D-017,
//! désignation comme référent d'une situation, profil de direction pour une situation sensible, une transmission ou
//! la non-information de la famille). **Aucun contrôle de rôle codé en dur ici.** Les codes sont lus par les listes
//! fermées de `ent-discipline` : un code inconnu est un 422.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::NaiveDate;
use ent_db::discipline_d9::{
    AccuseSignalement, AutreSituation, Consigne, EloignementVue, InformationFamille,
    MonSignalement, OuvrirSituation, PoserEloignement, PoserProtection, ProtectionVue,
    SignalementVue, Signaler, SituationDetail, SituationFamille, SituationVue,
};
use ent_db::EntDbError;
use ent_discipline::{
    CadreSignalement, DestinataireTransmission, EtapeSituation, IssueSituation, LienSituation,
    NatureSituation, PorteeEloignement, RoleSituation, SourceSignalement, TypeProtection,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        // Recueil (DIS-250, DIS-294, DIS-314)
        .route("/discipline/signalements", get(signalements).post(signaler))
        .route("/discipline/signalements/miens", get(mes_signalements))
        .route("/discipline/signalements/{id}/non-fonde", post(non_fonde))
        // Situations (DIS-251 à DIS-258, DIS-306, DIS-315)
        .route("/discipline/situations", get(situations).post(ouvrir))
        .route("/discipline/situations/{id}", get(situation))
        .route("/discipline/situations/{id}/personnes", post(designer))
        .route(
            "/discipline/situations/personnes/{id}/retrait",
            post(retirer_personne),
        )
        .route(
            "/discipline/situations/{id}/referents",
            post(ajouter_referent),
        )
        .route(
            "/discipline/situations/{id}/referents/{uid}/retrait",
            post(retirer_referent),
        )
        .route("/discipline/situations/{id}/etapes", post(prevoir_etape))
        .route(
            "/discipline/situations/{id}/etapes/faite",
            post(faire_etape),
        )
        .route(
            "/discipline/situations/{id}/faits-etablis",
            post(faits_etablis),
        )
        .route("/discipline/situations/{id}/suites", post(lier_suite))
        .route(
            "/discipline/situations/{id}/transmissions",
            post(transmettre),
        )
        .route(
            "/discipline/situations/{id}/famille-non-informee",
            post(famille_non_informee),
        )
        .route(
            "/discipline/situations/{id}/information-famille",
            post(informer_famille),
        )
        .route("/discipline/situations/{id}/cloture", post(clore))
        .route("/discipline/situations/{id}/point-suivi", post(point_suivi))
        .route(
            "/discipline/situations/{id}/auteurs/{eleve}/autres",
            get(autres),
        )
        // Éloignements et protection (DIS-254, DIS-305, DIS-308)
        .route("/discipline/eloignements", post(eloigner))
        .route("/discipline/eloignements/{id}/levee", post(lever))
        .route("/discipline/eleves/{id}/consignes", get(consignes))
        .route("/discipline/protections", post(proteger))
        .route(
            "/discipline/protections/{id}/fin",
            post(terminer_protection),
        )
        // Famille de l'élève cible (DIS-255)
        .route("/discipline/famille/eleves/{id}/situations", get(famille))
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

#[derive(Deserialize)]
struct MotifEntree {
    motif: String,
}

#[derive(Deserialize, Default)]
struct TousQuery {
    #[serde(default)]
    tous: bool,
}

// ── Recueil ────────────────────────────────────────────────────────────────────────────────────────────────

#[derive(Deserialize)]
struct SignalerEntree {
    nature: String,
    cadre: String,
    recit: String,
    eleve_id: Option<Uuid>,
    #[serde(default)]
    anonyme: bool,
    #[serde(default)]
    temoin: bool,
}

async fn signaler(
    State(st): State<AppState>,
    s: EntSession,
    Json(e): Json<SignalerEntree>,
) -> Res<(StatusCode, Json<AccuseSignalement>)> {
    let cmd = Signaler {
        nature: lire("nature", &e.nature, NatureSituation::parse)?,
        cadre: lire("cadre", &e.cadre, CadreSignalement::parse)?,
        recit: e.recit,
        eleve_id: e.eleve_id,
        anonyme: e.anonyme,
        temoin: e.temoin,
    };
    cree(
        st.ent
            .discipline_signaler_for_actor(s.etablissement_id, s.user_id, &s.role, cmd)
            .await,
    )
}

async fn mes_signalements(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<MonSignalement>>> {
    json(
        st.ent
            .discipline_mes_signalements_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn signalements(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<TousQuery>,
) -> Res<Json<Vec<SignalementVue>>> {
    json(
        st.ent
            .discipline_signalements_for_actor(s.etablissement_id, s.user_id, &s.role, q.tous)
            .await,
    )
}

async fn non_fonde(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<MotifEntree>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .discipline_signalement_non_fonde_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                &e.motif,
            )
            .await,
    )
}

// ── Situations ─────────────────────────────────────────────────────────────────────────────────────────────

#[derive(Deserialize)]
struct OuvrirEntree {
    signalement_id: Option<Uuid>,
    source: String,
    nature: String,
    #[serde(default = "vrai")]
    protocole_phare: bool,
    referents: Vec<Uuid>,
    #[serde(default)]
    cibles: Vec<Uuid>,
    #[serde(default)]
    auteurs: Vec<Uuid>,
    #[serde(default)]
    temoins: Vec<Uuid>,
}

fn vrai() -> bool {
    true
}

async fn ouvrir(
    State(st): State<AppState>,
    s: EntSession,
    Json(e): Json<OuvrirEntree>,
) -> Res<(StatusCode, Json<SituationDetail>)> {
    let cmd = OuvrirSituation {
        signalement_id: e.signalement_id,
        source: lire("source", &e.source, SourceSignalement::parse)?,
        nature: lire("nature", &e.nature, NatureSituation::parse)?,
        protocole_phare: e.protocole_phare,
        referents: e.referents,
        cibles: e.cibles,
        auteurs: e.auteurs,
        temoins: e.temoins,
    };
    cree(
        st.ent
            .discipline_ouvrir_situation_for_actor(s.etablissement_id, s.user_id, &s.role, cmd)
            .await,
    )
}

#[derive(Deserialize, Default)]
struct ClosesQuery {
    #[serde(default)]
    closes: bool,
}

async fn situations(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<ClosesQuery>,
) -> Res<Json<Vec<SituationVue>>> {
    json(
        st.ent
            .discipline_situations_for_actor(s.etablissement_id, s.user_id, &s.role, q.closes)
            .await,
    )
}

async fn situation(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<SituationDetail>> {
    json(
        st.ent
            .discipline_situation_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

#[derive(Deserialize)]
struct PersonneEntree {
    eleve_id: Uuid,
    role: String,
}

#[derive(Serialize)]
struct IdSortie {
    id: Uuid,
}

async fn designer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<PersonneEntree>,
) -> Res<(StatusCode, Json<IdSortie>)> {
    let role = lire("role", &e.role, RoleSituation::parse)?;
    cree(
        st.ent
            .discipline_situation_designer_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                e.eleve_id,
                role,
            )
            .await
            .map(|id| IdSortie { id }),
    )
}

async fn retirer_personne(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .discipline_situation_retirer_personne_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
            )
            .await,
    )
}

#[derive(Deserialize)]
struct ReferentEntree {
    user_id: Uuid,
}

async fn ajouter_referent(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<ReferentEntree>,
) -> Res<(StatusCode, Json<IdSortie>)> {
    cree(
        st.ent
            .discipline_situation_ajouter_referent_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                e.user_id,
            )
            .await
            .map(|id| IdSortie { id }),
    )
}

async fn retirer_referent(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, uid)): Path<(Uuid, Uuid)>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .discipline_situation_retirer_referent_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                uid,
            )
            .await,
    )
}

#[derive(Deserialize)]
struct PrevoirEtapeEntree {
    etape: String,
    prevue_le: NaiveDate,
}

async fn prevoir_etape(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<PrevoirEtapeEntree>,
) -> Res<(StatusCode, Json<IdSortie>)> {
    let etape = lire("etape", &e.etape, EtapeSituation::parse)?;
    cree(
        st.ent
            .discipline_situation_prevoir_etape_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                etape,
                e.prevue_le,
            )
            .await
            .map(|id| IdSortie { id }),
    )
}

#[derive(Deserialize)]
struct FaireEtapeEntree {
    etape: String,
    note: Option<String>,
}

async fn faire_etape(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<FaireEtapeEntree>,
) -> Res<Json<SituationDetail>> {
    let etape = lire("etape", &e.etape, EtapeSituation::parse)?;
    json(
        st.ent
            .discipline_situation_faire_etape_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                etape,
                e.note.as_deref(),
            )
            .await,
    )
}

#[derive(Deserialize)]
struct FaitsEntree {
    le: NaiveDate,
}

async fn faits_etablis(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<FaitsEntree>,
) -> Res<Json<SituationDetail>> {
    json(
        st.ent
            .discipline_situation_faits_etablis_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                e.le,
            )
            .await,
    )
}

#[derive(Deserialize)]
struct SuiteEntree {
    nature: String,
    objet_id: Uuid,
    eleve_id: Uuid,
}

async fn lier_suite(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<SuiteEntree>,
) -> Res<Json<SituationDetail>> {
    let nature = lire("nature", &e.nature, LienSituation::parse)?;
    json(
        st.ent
            .discipline_situation_lier_suite_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                nature,
                e.objet_id,
                e.eleve_id,
            )
            .await,
    )
}

#[derive(Deserialize)]
struct TransmissionEntree {
    destinataire: String,
    transmise_le: NaiveDate,
    reference: Option<String>,
    note: Option<String>,
}

async fn transmettre(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<TransmissionEntree>,
) -> Res<Json<SituationDetail>> {
    let dest = lire(
        "destinataire",
        &e.destinataire,
        DestinataireTransmission::parse,
    )?;
    json(
        st.ent
            .discipline_transmettre_situation_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                dest,
                e.transmise_le,
                e.reference.as_deref(),
                e.note.as_deref(),
            )
            .await,
    )
}

async fn famille_non_informee(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<MotifEntree>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .discipline_famille_non_informee_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                &e.motif,
            )
            .await,
    )
}

#[derive(Deserialize)]
struct EleveEntree {
    eleve_id: Uuid,
}

async fn informer_famille(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<EleveEntree>,
) -> Res<Json<InformationFamille>> {
    json(
        st.ent
            .discipline_informer_famille_cible_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                e.eleve_id,
            )
            .await,
    )
}

#[derive(Deserialize)]
struct ClotureEntree {
    issue: String,
    bilan: String,
    point_suivi_le: NaiveDate,
}

async fn clore(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<ClotureEntree>,
) -> Res<Json<SituationDetail>> {
    let issue = lire("issue", &e.issue, IssueSituation::parse)?;
    json(
        st.ent
            .discipline_clore_situation_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                issue,
                &e.bilan,
                e.point_suivi_le,
            )
            .await,
    )
}

async fn point_suivi(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .discipline_point_suivi_fait_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn autres(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, eleve)): Path<(Uuid, Uuid)>,
) -> Res<Json<Vec<AutreSituation>>> {
    json(
        st.ent
            .discipline_autres_situations_auteur_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                eleve,
            )
            .await,
    )
}

// ── Éloignements et protection ─────────────────────────────────────────────────────────────────────────────

#[derive(Deserialize)]
struct EloignerEntree {
    situation_id: Uuid,
    eleve_x: Uuid,
    eleve_y: Uuid,
    portee: String,
    debut: NaiveDate,
    fin: Option<NaiveDate>,
}

async fn eloigner(
    State(st): State<AppState>,
    s: EntSession,
    Json(e): Json<EloignerEntree>,
) -> Res<(StatusCode, Json<EloignementVue>)> {
    let cmd = PoserEloignement {
        situation_id: e.situation_id,
        eleve_x: e.eleve_x,
        eleve_y: e.eleve_y,
        portee: lire("portee", &e.portee, PorteeEloignement::parse)?,
        debut: e.debut,
        fin: e.fin,
    };
    cree(
        st.ent
            .discipline_poser_eloignement_for_actor(s.etablissement_id, s.user_id, &s.role, cmd)
            .await,
    )
}

async fn lever(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<MotifEntree>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .discipline_lever_eloignement_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                &e.motif,
            )
            .await,
    )
}

async fn consignes(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<Consigne>>> {
    json(
        st.ent
            .discipline_consignes_eleve_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

#[derive(Deserialize)]
struct ProtegerEntree {
    situation_id: Uuid,
    eleve_id: Uuid,
    #[serde(rename = "type")]
    type_mesure: String,
    precision: Option<String>,
    responsable_user_id: Uuid,
    accord_recueilli_le: Option<NaiveDate>,
    debut: NaiveDate,
    fin: Option<NaiveDate>,
}

async fn proteger(
    State(st): State<AppState>,
    s: EntSession,
    Json(e): Json<ProtegerEntree>,
) -> Res<(StatusCode, Json<ProtectionVue>)> {
    let cmd = PoserProtection {
        situation_id: e.situation_id,
        eleve_id: e.eleve_id,
        type_mesure: lire("type", &e.type_mesure, TypeProtection::parse)?,
        precision: e.precision,
        responsable_user_id: e.responsable_user_id,
        accord_recueilli_le: e.accord_recueilli_le,
        debut: e.debut,
        fin: e.fin,
    };
    cree(
        st.ent
            .discipline_poser_protection_for_actor(s.etablissement_id, s.user_id, &s.role, cmd)
            .await,
    )
}

#[derive(Deserialize)]
struct FinEntree {
    fin: NaiveDate,
}

async fn terminer_protection(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<FinEntree>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .discipline_terminer_protection_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                e.fin,
            )
            .await,
    )
}

async fn famille(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<SituationFamille>>> {
    json(
        st.ent
            .discipline_situations_famille_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}
