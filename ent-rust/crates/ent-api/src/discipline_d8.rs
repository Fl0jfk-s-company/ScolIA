//! Routes du lot D8 du socle 13 : suivi éducatif (équipe, entrées par visibilité, engagements, bilan, pastille, vue
//! famille), mesures éducatives (catalogue, prévision, réalisation), commission éducative (membres, cas proposés et
//! saisis, séances, horaires des familles, examen, clôture).
//!
//! L'autorité est `ent-db` (`discipline_d8.rs`, actions `discipline.suivi.gerer`, `discipline.commission.gerer` et
//! `discipline.parametrer` du catalogue D-017, appartenance à l'équipe d'un suivi, profil de direction pour saisir la
//! commission). **Aucun contrôle de rôle codé en dur ici.** Les codes sont lus par les listes fermées de
//! `ent-discipline` : un code inconnu est un 422.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, NaiveDate, Utc};
use ent_db::discipline_d8::{
    AjouterEntree, CasExamine, CasVue, EcheancesEducatives, EntreeVue, ExaminerCas, GesteMesureCmd,
    Inscription, MembreCommissionVue, MembreSuiviVue, MesureProposee, MesureTypeVue, MesureVue,
    OuvrirSuivi, PastilleSuivi, PrevoirMesure, SeanceCommissionDetail, SeanceCommissionVue,
    SuiviDetail, SuiviFamille, SuiviVue,
};
use ent_db::EntDbError;
use ent_discipline::{
    MotifCommission, MotifLectureConfidentielle, MotifSuivi, NatureEntreeSuivi, NatureMesure,
    OrigineMesure, QualiteCommission, SignataireEngagement, VisibiliteSuivi,
};
use serde::Deserialize;
use serde::Serialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        // Catalogue des mesures (DIS-103)
        .route("/discipline/mesures/types", get(types).post(creer_type))
        .route("/discipline/mesures/types/{id}/actif", post(activer_type))
        // Suivi éducatif (DIS-230 à DIS-234)
        .route("/discipline/suivis", get(suivis).post(ouvrir))
        .route("/discipline/suivis/{id}", get(suivi))
        .route("/discipline/suivis/{id}/membres", post(ajouter_membre))
        .route(
            "/discipline/suivis/{id}/membres/{uid}/retrait",
            post(retirer_membre),
        )
        .route("/discipline/suivis/{id}/entrees", post(ajouter_entree))
        .route(
            "/discipline/suivis/entrees/{id}/retrait",
            post(retirer_entree),
        )
        .route("/discipline/suivis/entrees/{id}/signature", post(signer))
        .route("/discipline/suivis/{id}/cloture", post(clore))
        .route("/discipline/eleves/{id}/suivi-pastille", get(pastille))
        .route("/discipline/famille/eleves/{id}/suivis", get(famille))
        // Mesures éducatives (DIS-237)
        .route("/discipline/mesures", post(prevoir))
        .route("/discipline/mesures/{id}/geste", post(geste))
        .route("/discipline/eleves/{id}/mesures", get(mesures_eleve))
        .route("/discipline/educatif/echeances", get(echeances))
        // Commission éducative (DIS-235 à DIS-237)
        .route(
            "/discipline/commission/membres",
            get(membres).post(ajouter_membre_commission),
        )
        .route(
            "/discipline/commission/membres/{id}/fin",
            post(terminer_membre_commission),
        )
        .route("/discipline/commission/cas", post(proposer))
        .route("/discipline/commission/cas/{id}/saisine", post(saisir))
        .route("/discipline/commission/cas/{id}/retrait", post(retirer_cas))
        .route(
            "/discipline/commission/cas/{id}/desinscription",
            post(desinscrire),
        )
        .route("/discipline/commission/cas/{id}/examen", post(examiner))
        .route("/discipline/commission/seances", post(planifier))
        .route("/discipline/commission/seances/{id}", get(seance))
        .route("/discipline/commission/seances/{id}/cas", post(inscrire))
        .route(
            "/discipline/commission/seances/{id}/cloture",
            post(clore_seance),
        )
        .route(
            "/discipline/commission/seances/{id}/annulation",
            post(annuler_seance),
        )
        .route("/discipline/eleves/{id}/commission", get(cas_eleve))
    // Ancienne commission « vie scolaire » (DV-10)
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

#[derive(Deserialize)]
struct MotifEntree {
    motif: String,
}

// ── Catalogue ──────────────────────────────────────────────────────────────────────────────────────────────

#[derive(Deserialize)]
struct TypeEntree {
    nature: String,
    libelle: String,
    #[serde(default)]
    ordre: i16,
}

async fn types(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<MesureTypeVue>>> {
    json(
        st.ent
            .discipline_mesure_types_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn creer_type(
    State(st): State<AppState>,
    s: EntSession,
    Json(e): Json<TypeEntree>,
) -> Res<(StatusCode, Json<MesureTypeVue>)> {
    let nature = lire("nature", &e.nature, NatureMesure::parse)?;
    cree(
        st.ent
            .discipline_creer_mesure_type_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                nature,
                &e.libelle,
                e.ordre,
            )
            .await,
    )
}

#[derive(Deserialize)]
struct ActifEntree {
    actif: bool,
}

async fn activer_type(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<ActifEntree>,
) -> Res<Json<MesureTypeVue>> {
    json(
        st.ent
            .discipline_activer_mesure_type_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                e.actif,
            )
            .await,
    )
}

// ── Suivi éducatif ─────────────────────────────────────────────────────────────────────────────────────────

#[derive(Deserialize)]
struct SuivisQuery {
    eleve_id: Option<Uuid>,
}

async fn suivis(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<SuivisQuery>,
) -> Res<Json<Vec<SuiviVue>>> {
    json(
        st.ent
            .discipline_suivis_for_actor(s.etablissement_id, s.user_id, &s.role, q.eleve_id)
            .await,
    )
}

#[derive(Deserialize)]
struct OuvrirEntree {
    eleve_id: Uuid,
    motif: String,
    objectifs: String,
    referent_user_id: Uuid,
    bilan_prevu_le: NaiveDate,
    #[serde(default)]
    equipe: Vec<Uuid>,
}

async fn ouvrir(
    State(st): State<AppState>,
    s: EntSession,
    Json(e): Json<OuvrirEntree>,
) -> Res<(StatusCode, Json<SuiviDetail>)> {
    let cmd = OuvrirSuivi {
        eleve_id: e.eleve_id,
        motif: lire("motif", &e.motif, MotifSuivi::parse)?,
        objectifs: e.objectifs,
        referent_user_id: e.referent_user_id,
        bilan_prevu_le: e.bilan_prevu_le,
        equipe: e.equipe,
    };
    cree(
        st.ent
            .discipline_ouvrir_suivi_for_actor(s.etablissement_id, s.user_id, &s.role, cmd)
            .await,
    )
}

#[derive(Deserialize)]
struct LectureQuery {
    motif_lecture: Option<String>,
}

async fn suivi(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<LectureQuery>,
) -> Res<Json<SuiviDetail>> {
    let motif = q
        .motif_lecture
        .as_deref()
        .map(|m| lire("motif_lecture", m, MotifLectureConfidentielle::parse))
        .transpose()?;
    json(
        st.ent
            .discipline_suivi_for_actor(s.etablissement_id, s.user_id, &s.role, id, motif)
            .await,
    )
}

#[derive(Deserialize)]
struct MembreEntree {
    user_id: Uuid,
}

async fn ajouter_membre(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<MembreEntree>,
) -> Res<Json<Vec<MembreSuiviVue>>> {
    json(
        st.ent
            .discipline_suivi_ajouter_membre_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                e.user_id,
            )
            .await,
    )
}

async fn retirer_membre(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, uid)): Path<(Uuid, Uuid)>,
) -> Res<Json<Vec<MembreSuiviVue>>> {
    json(
        st.ent
            .discipline_suivi_retirer_membre_for_actor(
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
struct EntreeEntree {
    nature: String,
    tenue_le: NaiveDate,
    visibilite: String,
    texte: String,
    presents: Option<String>,
}

async fn ajouter_entree(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<EntreeEntree>,
) -> Res<(StatusCode, Json<EntreeVue>)> {
    let cmd = AjouterEntree {
        nature: lire("nature", &e.nature, NatureEntreeSuivi::parse)?,
        tenue_le: e.tenue_le,
        visibilite: lire("visibilite", &e.visibilite, VisibiliteSuivi::parse)?,
        texte: e.texte,
        presents: e.presents,
    };
    cree(
        st.ent
            .discipline_suivi_ajouter_entree_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                cmd,
            )
            .await,
    )
}

async fn retirer_entree(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<MotifEntree>,
) -> Res<StatusCode> {
    st.ent
        .discipline_suivi_retirer_entree_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &e.motif,
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct SignatureEntree {
    signataire: String,
    le: NaiveDate,
}

async fn signer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<SignatureEntree>,
) -> Res<Json<EntreeVue>> {
    let qui = lire("signataire", &e.signataire, SignataireEngagement::parse)?;
    json(
        st.ent
            .discipline_signer_engagement_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                qui,
                e.le,
            )
            .await,
    )
}

#[derive(Deserialize)]
struct BilanEntree {
    bilan: String,
}

async fn clore(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<BilanEntree>,
) -> Res<Json<SuiviVue>> {
    json(
        st.ent
            .discipline_clore_suivi_for_actor(s.etablissement_id, s.user_id, &s.role, id, &e.bilan)
            .await,
    )
}

async fn pastille(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<PastilleSuivi>> {
    json(
        st.ent
            .discipline_suivi_pastille_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn famille(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<SuiviFamille>>> {
    json(
        st.ent
            .discipline_suivis_famille_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

// ── Mesures ────────────────────────────────────────────────────────────────────────────────────────────────

#[derive(Deserialize)]
struct MesureEntree {
    eleve_id: Uuid,
    type_id: Uuid,
    origine: String,
    origine_id: Uuid,
    precision: Option<String>,
    responsable_user_id: Uuid,
    debut: NaiveDate,
    echeance_bilan: NaiveDate,
}

async fn prevoir(
    State(st): State<AppState>,
    s: EntSession,
    Json(e): Json<MesureEntree>,
) -> Res<(StatusCode, Json<MesureVue>)> {
    let cmd = PrevoirMesure {
        eleve_id: e.eleve_id,
        type_id: e.type_id,
        origine: lire("origine", &e.origine, OrigineMesure::parse)?,
        origine_id: e.origine_id,
        precision: e.precision,
        responsable_user_id: e.responsable_user_id,
        debut: e.debut,
        echeance_bilan: e.echeance_bilan,
    };
    cree(
        st.ent
            .discipline_prevoir_mesure_for_actor(s.etablissement_id, s.user_id, &s.role, cmd)
            .await,
    )
}

#[derive(Deserialize)]
struct GesteEntree {
    /// `demarrer`, `realiser` (bilan) ou `abandonner` (motif).
    geste: String,
    texte: Option<String>,
}

async fn geste(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<GesteEntree>,
) -> Res<Json<MesureVue>> {
    let t = e.texte.unwrap_or_default();
    let g = match e.geste.as_str() {
        "demarrer" => GesteMesureCmd::Demarrer,
        "realiser" => GesteMesureCmd::Realiser { bilan: t },
        "abandonner" => GesteMesureCmd::Abandonner { motif: t },
        _ => return Err(code_inconnu("geste")),
    };
    json(
        st.ent
            .discipline_mesure_geste_for_actor(s.etablissement_id, s.user_id, &s.role, id, g)
            .await,
    )
}

async fn mesures_eleve(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<MesureVue>>> {
    json(
        st.ent
            .discipline_mesures_eleve_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn echeances(State(st): State<AppState>, s: EntSession) -> Res<Json<EcheancesEducatives>> {
    json(
        st.ent
            .discipline_echeances_educatives_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

// ── Commission éducative ───────────────────────────────────────────────────────────────────────────────────

#[derive(Deserialize)]
struct MembresQuery {
    le: Option<NaiveDate>,
}

async fn membres(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<MembresQuery>,
) -> Res<Json<Vec<MembreCommissionVue>>> {
    json(
        st.ent
            .discipline_membres_commission_for_actor(s.etablissement_id, s.user_id, &s.role, q.le)
            .await,
    )
}

#[derive(Deserialize)]
struct MembreCommissionEntree {
    user_id: Uuid,
    qualite: String,
    debut: Option<NaiveDate>,
}

async fn ajouter_membre_commission(
    State(st): State<AppState>,
    s: EntSession,
    Json(e): Json<MembreCommissionEntree>,
) -> Res<(StatusCode, Json<MembreCommissionVue>)> {
    let q = lire("qualite", &e.qualite, QualiteCommission::parse)?;
    cree(
        st.ent
            .discipline_ajouter_membre_commission_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                e.user_id,
                q,
                e.debut,
            )
            .await,
    )
}

#[derive(Deserialize)]
struct FinEntree {
    fin: NaiveDate,
    motif: String,
}

async fn terminer_membre_commission(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<FinEntree>,
) -> Res<StatusCode> {
    st.ent
        .discipline_terminer_membre_commission_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            e.fin,
            &e.motif,
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct CasEntree {
    eleve_id: Uuid,
    motif: String,
    expose: String,
}

async fn proposer(
    State(st): State<AppState>,
    s: EntSession,
    Json(e): Json<CasEntree>,
) -> Res<(StatusCode, Json<CasVue>)> {
    let m = lire("motif", &e.motif, MotifCommission::parse)?;
    cree(
        st.ent
            .discipline_proposer_cas_commission_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                e.eleve_id,
                m,
                &e.expose,
            )
            .await,
    )
}

#[derive(Deserialize)]
struct SaisineEntree {
    accepter: bool,
    motif: Option<String>,
}

async fn saisir(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<SaisineEntree>,
) -> Res<Json<CasVue>> {
    json(
        st.ent
            .discipline_saisir_commission_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                e.accepter,
                e.motif.as_deref(),
            )
            .await,
    )
}

async fn retirer_cas(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<MotifEntree>,
) -> Res<Json<CasVue>> {
    json(
        st.ent
            .discipline_retirer_cas_commission_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                &e.motif,
            )
            .await,
    )
}

async fn desinscrire(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<CasVue>> {
    json(
        st.ent
            .discipline_desinscrire_cas_commission_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
            )
            .await,
    )
}

#[derive(Deserialize)]
struct MesureProposeeJson {
    type_id: Uuid,
    responsable_user_id: Uuid,
    debut: NaiveDate,
    echeance_bilan: NaiveDate,
    precision: Option<String>,
}

#[derive(Deserialize)]
struct ExamenEntree {
    presents: Option<String>,
    propositions: Option<String>,
    compte_rendu: String,
    #[serde(default)]
    mesures: Vec<MesureProposeeJson>,
}

async fn examiner(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<ExamenEntree>,
) -> Res<Json<CasExamine>> {
    let cmd = ExaminerCas {
        presents: e.presents,
        propositions: e.propositions,
        compte_rendu: e.compte_rendu,
        mesures: e
            .mesures
            .into_iter()
            .map(|m| MesureProposee {
                type_id: m.type_id,
                responsable_user_id: m.responsable_user_id,
                debut: m.debut,
                echeance_bilan: m.echeance_bilan,
                precision: m.precision,
            })
            .collect(),
    };
    json(
        st.ent
            .discipline_examiner_cas_commission_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                cmd,
            )
            .await,
    )
}

#[derive(Deserialize)]
struct SeanceEntree {
    debut: DateTime<Utc>,
    lieu: String,
    president_user_id: Uuid,
}

async fn planifier(
    State(st): State<AppState>,
    s: EntSession,
    Json(e): Json<SeanceEntree>,
) -> Res<(StatusCode, Json<SeanceCommissionVue>)> {
    cree(
        st.ent
            .discipline_planifier_commission_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                e.debut,
                &e.lieu,
                e.president_user_id,
            )
            .await,
    )
}

async fn seance(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<SeanceCommissionDetail>> {
    json(
        st.ent
            .discipline_seance_commission_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

#[derive(Deserialize)]
struct InscriptionEntree {
    cas_id: Uuid,
    horaire: DateTime<Utc>,
}

async fn inscrire(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<InscriptionEntree>,
) -> Res<(StatusCode, Json<Inscription>)> {
    cree(
        st.ent
            .discipline_inscrire_cas_commission_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                e.cas_id,
                e.horaire,
            )
            .await,
    )
}

async fn clore_seance(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<SeanceCommissionDetail>> {
    json(
        st.ent
            .discipline_clore_commission_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn annuler_seance(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<MotifEntree>,
) -> Res<Json<SeanceCommissionVue>> {
    json(
        st.ent
            .discipline_annuler_commission_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                &e.motif,
            )
            .await,
    )
}

async fn cas_eleve(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<CasVue>>> {
    json(
        st.ent
            .discipline_cas_commission_eleve_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}
