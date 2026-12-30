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

#[cfg(test)]
mod tests {
    use super::*;

    fn aller_retour<S: Serialize, T: serde::de::DeserializeOwned>(v: &S) -> T {
        serde_json::from_value(serde_json::to_value(v).unwrap()).unwrap()
    }

    /// Les vues serveur se relisent dans les types d'`ent-types` que l'écran web utilise : une dérive de champ casse ici.
    #[test]
    fn les_vues_serveur_se_relisent_dans_les_types_partages() {
        use ent_types::discipline_d8 as t;
        let id = Uuid::nil();
        let jour = NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
        let instant = DateTime::<Utc>::from_timestamp(1_790_000_000, 0).unwrap();
        let suivi = SuiviVue {
            id,
            numero: "SE-2026-001".into(),
            eleve_id: id,
            motif: "decrochage".into(),
            objectifs: "Retrouver de la régularité".into(),
            referent_user_id: id,
            referent_nom: Some("Claire Durand".into()),
            bilan_prevu_le: jour,
            etat: "ouvert".into(),
            clos_le: None,
            bilan: None,
            cree_le: instant,
        };
        let lu: t::SuiviDto = aller_retour(&suivi);
        assert_eq!(
            (lu.numero.as_str(), lu.motif.as_str()),
            ("SE-2026-001", "decrochage")
        );
        let mesure = MesureVue {
            id,
            eleve_id: id,
            type_id: id,
            type_libelle: "Tutorat".into(),
            nature: "accompagnement".into(),
            origine_type: "suivi".into(),
            origine_id: id,
            precision_texte: None,
            responsable_user_id: id,
            debut: jour,
            echeance_bilan: jour,
            etat: "prevue".into(),
            fin: None,
            bilan: None,
        };
        let lu: t::MesureDto = aller_retour(&mesure);
        assert_eq!(lu.type_libelle, "Tutorat");
        let entree = EntreeVue {
            id,
            nature: "engagement".into(),
            tenue_le: jour,
            auteur_user_id: id,
            visibilite: "famille".into(),
            texte: "Ponctualité".into(),
            presents: None,
            signe_eleve_le: Some(jour),
            signe_representant_le: None,
            retire_le: None,
            cree_le: instant,
        };
        let lu: t::EntreeDto = aller_retour(&entree);
        assert_eq!(
            (lu.visibilite.as_str(), lu.signe_eleve_le),
            ("famille", Some(jour))
        );
        let detail = SuiviDetail {
            suivi: suivi.clone(),
            equipe: vec![MembreSuiviVue {
                id,
                user_id: id,
                nom: Some("Paul Roux".into()),
                debut: instant,
                fin: None,
            }],
            entrees: vec![entree],
            entrees_non_lues: 2,
            mesures: vec![mesure.clone()],
        };
        let lu: t::SuiviDetailDto = aller_retour(&detail);
        assert_eq!(
            (
                lu.equipe.len(),
                lu.entrees.len(),
                lu.entrees_non_lues,
                lu.mesures.len()
            ),
            (1, 1, 2, 1)
        );
        let lu: t::PastilleSuiviDto = aller_retour(&PastilleSuivi {
            en_cours: true,
            referent_nom: None,
        });
        assert!(lu.en_cours);
        let famille = SuiviFamille {
            numero: "SE-2026-001".into(),
            motif: "travail".into(),
            ouvert_le: instant,
            en_cours: true,
            referent_nom: None,
            entrees: vec![ent_db::discipline_d8::EntreeFamille {
                nature: "entretien".into(),
                tenue_le: jour,
                texte: "Échange".into(),
                signe_eleve_le: None,
                signe_representant_le: None,
            }],
        };
        let lu: t::SuiviFamilleDto = aller_retour(&famille);
        assert_eq!(lu.entrees.len(), 1);
        let lu: t::MesureTypeDto = aller_retour(&MesureTypeVue {
            id,
            nature: "prevention".into(),
            libelle: "Médiation".into(),
            actif: true,
            ordre: 1,
        });
        assert_eq!(lu.libelle, "Médiation");
        let cas = CasVue {
            id,
            eleve_id: id,
            motif: "absenteisme".into(),
            expose: "Absences répétées".into(),
            propose_par: id,
            etat: "inscrit".into(),
            saisi_le: Some(instant),
            seance_id: Some(id),
            horaire: Some(instant),
            invitation_le: None,
            presents: None,
            propositions: None,
            compte_rendu: None,
            examine_le: None,
            etat_motif: None,
        };
        let lu: t::CasDto = aller_retour(&cas);
        assert_eq!((lu.etat.as_str(), lu.seance_id), ("inscrit", Some(id)));
        let seance = SeanceCommissionVue {
            id,
            numero: "CE-2026-001".into(),
            debut: instant,
            lieu: "Salle des professeurs".into(),
            president_user_id: id,
            etat: "planifiee".into(),
            etat_motif: None,
            reprise: false,
        };
        let lu: t::SeanceCommissionDetailDto = aller_retour(&SeanceCommissionDetail {
            seance: seance.clone(),
            cas: vec![cas.clone()],
        });
        assert_eq!(
            (lu.seance.numero.as_str(), lu.cas.len()),
            ("CE-2026-001", 1)
        );
        let lu: t::InscriptionDto = aller_retour(&Inscription {
            cas: cas.clone(),
            invitation: "Vous êtes invités…".into(),
        });
        assert_eq!(lu.invitation, "Vous êtes invités…");
        let lu: t::CasExamineDto = aller_retour(&CasExamine {
            cas: cas.clone(),
            mesures: vec![mesure.clone()],
        });
        assert_eq!(lu.mesures.len(), 1);
        let lu: t::MembreCommissionDto = aller_retour(&MembreCommissionVue {
            id,
            user_id: id,
            nom: None,
            qualite: "cpe".into(),
            debut: jour,
            fin: None,
        });
        assert_eq!(lu.qualite, "cpe");
        let ech = EcheancesEducatives {
            bilans_suivis: vec![suivi],
            bilans_mesures: vec![mesure],
            cas_a_saisir: vec![cas.clone()],
            cas_a_inscrire: vec![cas],
        };
        let lu: t::EcheancesEducativesDto = aller_retour(&ech);
        assert_eq!(
            (
                lu.bilans_suivis.len(),
                lu.bilans_mesures.len(),
                lu.cas_a_saisir.len(),
                lu.cas_a_inscrire.len()
            ),
            (1, 1, 1, 1)
        );
    }

    /// Les corps que l'écran envoie se relisent dans les entrées du serveur : une dérive de champ casse ici.
    #[test]
    fn les_corps_de_l_ecran_se_relisent_dans_les_entrees_du_serveur() {
        use ent_types::discipline_d8 as t;
        let id = Uuid::nil();
        let jour = NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
        let instant = DateTime::<Utc>::from_timestamp(1_790_000_000, 0).unwrap();
        let e: OuvrirEntree = aller_retour(&t::OuvrirSuiviBody {
            eleve_id: id,
            motif: "travail".into(),
            objectifs: "x".into(),
            referent_user_id: id,
            bilan_prevu_le: jour,
            equipe: vec![id],
        });
        assert_eq!((e.motif.as_str(), e.equipe.len()), ("travail", 1));
        let e: EntreeEntree = aller_retour(&t::EntreeBody {
            nature: "entretien".into(),
            tenue_le: jour,
            visibilite: "equipe".into(),
            texte: "x".into(),
            presents: Some("y".into()),
        });
        assert_eq!(e.presents.as_deref(), Some("y"));
        let e: SignatureEntree = aller_retour(&t::SignatureBody {
            signataire: "eleve".into(),
            le: jour,
        });
        assert_eq!(e.signataire, "eleve");
        let e: MesureEntree = aller_retour(&t::MesureBody {
            eleve_id: id,
            type_id: id,
            origine: "suivi".into(),
            origine_id: id,
            precision: None,
            responsable_user_id: id,
            debut: jour,
            echeance_bilan: jour,
        });
        assert_eq!(e.origine, "suivi");
        let e: GesteEntree = aller_retour(&t::GesteMesureBody {
            geste: "realiser".into(),
            texte: Some("Bilan".into()),
        });
        assert_eq!(e.texte.as_deref(), Some("Bilan"));
        let e: TypeEntree = aller_retour(&t::MesureTypeBody {
            nature: "prevention".into(),
            libelle: "x".into(),
            ordre: 2,
        });
        assert_eq!(e.ordre, 2);
        let e: ActifEntree = aller_retour(&t::ActifBody { actif: false });
        assert!(!e.actif);
        let e: MembreCommissionEntree = aller_retour(&t::MembreCommissionBody {
            user_id: id,
            qualite: "cpe".into(),
            debut: None,
        });
        assert_eq!(e.qualite, "cpe");
        let e: FinEntree = aller_retour(&t::FinMembreBody {
            fin: jour,
            motif: "Départ".into(),
        });
        assert_eq!(e.motif, "Départ");
        let e: CasEntree = aller_retour(&t::CasBody {
            eleve_id: id,
            motif: "absenteisme".into(),
            expose: "x".into(),
        });
        assert_eq!(e.motif, "absenteisme");
        let e: SaisineEntree = aller_retour(&t::SaisineBody {
            accepter: false,
            motif: Some("Hors champ".into()),
        });
        assert!(!e.accepter);
        let e: ExamenEntree = aller_retour(&t::ExamenBody {
            presents: None,
            propositions: None,
            compte_rendu: "CR".into(),
            mesures: vec![t::MesureProposeeBody {
                type_id: id,
                responsable_user_id: id,
                debut: jour,
                echeance_bilan: jour,
                precision: None,
            }],
        });
        assert_eq!(e.mesures.len(), 1);
        let e: SeanceEntree = aller_retour(&t::SeanceCommissionBody {
            debut: instant,
            lieu: "Salle".into(),
            president_user_id: id,
        });
        assert_eq!(e.lieu, "Salle");
        let e: InscriptionEntree = aller_retour(&t::InscriptionBody {
            cas_id: id,
            horaire: instant,
        });
        assert_eq!(e.horaire, instant);
        let e: MotifEntree = aller_retour(&t::MotifBody { motif: "m".into() });
        assert_eq!(e.motif, "m");
        let e: BilanEntree = aller_retour(&t::BilanBody { bilan: "b".into() });
        assert_eq!(e.bilan, "b");
        let e: MembreEntree = aller_retour(&t::MembreBody { user_id: id });
        assert_eq!(e.user_id, id);
    }

    #[test]
    fn un_code_inconnu_est_un_422() {
        assert_eq!(
            lire("motif", "libre", MotifSuivi::parse).unwrap_err().0,
            StatusCode::UNPROCESSABLE_ENTITY
        );
        assert!(lire("motif", "travail", MotifSuivi::parse).is_ok());
    }
}
