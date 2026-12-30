//! Routes `/postbac/bts/*` du socle 51, lot PBA3-a (BTS : référentiel, classes, habilitations, candidats, modes, bénéfices).
//!
//! Aucune règle ici : droits (`postbac.bts`, `postbac.unites`), garde des 120 crédits, non-chevauchement des habilitations,
//! verrou du mode, refus de note de CCF avant jury sont dans `ent-db` et dans la base. Les dates de contrôle sont des
//! paramètres (le jour de Paris par défaut).

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use chrono::NaiveDate;
use ent_db::postbac_bts::{
    AttestationVue, BeneficeVue, CandidatBtsVue, ClasseBtsVue, CreditPropose, DecisionCredits,
    DecisionMode, DepotPiece, DiplomeObtenu, HabilitationVue, ModeApercu, ModeVue, MonBts,
    NouveauBenefice, NouveauCandidatBts, NouveauReferentiel, NouvelleAttestationBts,
    NouvelleClasseBts, NouvelleEpreuveBts, NouvelleExigenceStage, NouvelleHabilitationBts,
    PonderationVue, PublicationVue, ReferentielDetail, ReferentielVue, SessionPrepareeVue,
    StageControleLigne, SynchroCcfVue, TableauBts,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/postbac/bts/referentiels",
            get(referentiels).post(referentiel_creer),
        )
        .route("/postbac/bts/referentiels/{id}", get(referentiel_lire))
        .route(
            "/postbac/bts/referentiels/{id}/epreuves",
            post(epreuve_ajouter),
        )
        .route("/postbac/bts/referentiels/{id}/stages", post(stage_ajouter))
        .route(
            "/postbac/bts/referentiels/{id}/publier",
            post(referentiel_publier),
        )
        .route(
            "/postbac/bts/referentiels/{id}/nouvelle-version",
            post(referentiel_version),
        )
        .route(
            "/postbac/bts/epreuves/{id}",
            put(epreuve_modifier).delete(epreuve_supprimer),
        )
        .route("/postbac/bts/classes", get(classes).post(classe_rattacher))
        .route("/postbac/bts/classes/{id}", delete(classe_retirer))
        .route(
            "/postbac/bts/habilitations",
            get(habilitations).post(habilitation_declarer),
        )
        .route(
            "/postbac/bts/habilitations/{id}/retirer",
            post(habilitation_retirer),
        )
        .route(
            "/postbac/bts/candidats",
            get(candidats).post(candidat_creer),
        )
        .route("/postbac/bts/candidats/classe", post(candidats_classe))
        .route("/postbac/bts/candidats/{id}", delete(candidat_retirer))
        .route("/postbac/bts/candidats/{id}/modes", get(modes))
        .route(
            "/postbac/bts/candidats/{id}/modes/apercu",
            get(modes_apercu),
        )
        .route(
            "/postbac/bts/candidats/{id}/modes/appliquer",
            post(modes_appliquer),
        )
        .route(
            "/postbac/bts/candidats/{id}/modes/decision",
            post(mode_decider),
        )
        .route(
            "/postbac/bts/benefices",
            get(benefices).post(benefice_saisir),
        )
        .route(
            "/postbac/bts/benefices/{id}/renoncer",
            post(benefice_renoncer),
        )
        .route("/postbac/bts/sessions/preparer", post(session_preparer))
        .route(
            "/postbac/bts/sessions/synchroniser",
            post(session_synchroniser),
        )
        .route(
            "/postbac/bts/eleves/{id}/credits",
            get(credits_proposition).post(credits_decider),
        )
        .route(
            "/postbac/bts/eleves/{id}/credits/diplome",
            post(credits_diplome),
        )
        .route(
            "/postbac/bts/eleves/{id}/attestations",
            get(attestations).post(attestation_delivrer),
        )
        .route("/postbac/bts/attestations/{id}/pdf", get(attestation_pdf))
        .route(
            "/postbac/eleves/{id}/releve-notes/{periode}/pdf",
            get(releve_notes_pdf),
        )
        .route("/postbac/bts/stages/controle", get(stages_controle))
        .route("/postbac/bts/ponderation", get(ponderation))
        .route("/postbac/bts/tableau", get(tableau))
        .route(
            "/postbac/bts/reglages/alerte-habilitation",
            put(alerte_regler),
        )
        .route("/postbac/bts/moi", get(moi))
        .route(
            "/postbac/bts/pieces",
            post(piece_deposer).layer(axum::extract::DefaultBodyLimit::max(8 * 1024 * 1024)),
        )
}

fn jour_defaut(j: Option<NaiveDate>) -> NaiveDate {
    j.unwrap_or_else(domain_eleve::horloge::jour_paris)
}

#[derive(Deserialize)]
struct UniteQuery {
    unite_id: Option<Uuid>,
}

async fn referentiels(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<UniteQuery>,
) -> Res<Json<Vec<ReferentielVue>>> {
    Ok(Json(
        st.ent
            .bts_referentiels(s.etablissement_id, s.user_id, &s.role, q.unite_id)
            .await
            .map_err(map_db)?,
    ))
}

async fn referentiel_creer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<NouveauReferentiel>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let id = st
        .ent
        .bts_referentiel_creer(s.etablissement_id, s.user_id, &s.role, &b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

async fn referentiel_lire(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ReferentielDetail>> {
    Ok(Json(
        st.ent
            .bts_referentiel_lire(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map_db)?,
    ))
}

async fn epreuve_ajouter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<NouvelleEpreuveBts>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let e = st
        .ent
        .bts_epreuve_ajouter(s.etablissement_id, s.user_id, &s.role, id, &b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(e)))
}

async fn epreuve_modifier(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<NouvelleEpreuveBts>,
) -> Res<StatusCode> {
    st.ent
        .bts_epreuve_modifier(s.etablissement_id, s.user_id, &s.role, id, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn epreuve_supprimer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .bts_epreuve_supprimer(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn stage_ajouter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<NouvelleExigenceStage>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let e = st
        .ent
        .bts_stage_exigence_ajouter(s.etablissement_id, s.user_id, &s.role, id, &b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(e)))
}

async fn referentiel_publier(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<PublicationVue>> {
    Ok(Json(
        st.ent
            .bts_referentiel_publier(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Deserialize)]
struct VersionBody {
    #[serde(default)]
    premiere_session: Option<i16>,
}

async fn referentiel_version(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<VersionBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let n = st
        .ent
        .bts_referentiel_nouvelle_version(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            b.premiere_session,
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(n)))
}

async fn classes(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<UniteQuery>,
) -> Res<Json<Vec<ClasseBtsVue>>> {
    Ok(Json(
        st.ent
            .bts_classes(s.etablissement_id, s.user_id, &s.role, q.unite_id)
            .await
            .map_err(map_db)?,
    ))
}

async fn classe_rattacher(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<NouvelleClasseBts>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let id = st
        .ent
        .bts_classe_rattacher(s.etablissement_id, s.user_id, &s.role, &b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

async fn classe_retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .bts_classe_retirer(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn habilitations(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<UniteQuery>,
) -> Res<Json<Vec<HabilitationVue>>> {
    Ok(Json(
        st.ent
            .bts_habilitations(s.etablissement_id, s.user_id, &s.role, q.unite_id)
            .await
            .map_err(map_db)?,
    ))
}

async fn habilitation_declarer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<NouvelleHabilitationBts>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let id = st
        .ent
        .bts_habilitation_declarer(s.etablissement_id, s.user_id, &s.role, &b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

#[derive(Deserialize)]
struct RetraitBody {
    le: Option<NaiveDate>,
    motif: String,
}

async fn habilitation_retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RetraitBody>,
) -> Res<StatusCode> {
    st.ent
        .bts_habilitation_retirer(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            jour_defaut(b.le),
            &b.motif,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct CandidatsQuery {
    referentiel_id: Option<Uuid>,
    session: Option<i16>,
}

async fn candidats(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<CandidatsQuery>,
) -> Res<Json<Vec<CandidatBtsVue>>> {
    Ok(Json(
        st.ent
            .bts_candidats(
                s.etablissement_id,
                s.user_id,
                &s.role,
                q.referentiel_id,
                q.session,
            )
            .await
            .map_err(map_db)?,
    ))
}

async fn candidat_creer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<NouveauCandidatBts>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let id = st
        .ent
        .bts_candidat_creer(s.etablissement_id, s.user_id, &s.role, &b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

#[derive(Deserialize)]
struct ClasseCandidatsBody {
    classe_bts_id: Uuid,
    session: i16,
    jour: Option<NaiveDate>,
    /// `false` : aperçu seulement.
    #[serde(default)]
    appliquer: bool,
}

#[derive(Serialize)]
struct CandidatPropose {
    eleve_id: Uuid,
    voie: String,
    deja_candidat: bool,
}

async fn candidats_classe(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ClasseCandidatsBody>,
) -> Res<Json<Vec<CandidatPropose>>> {
    let v = st
        .ent
        .bts_candidats_classe(
            s.etablissement_id,
            s.user_id,
            &s.role,
            b.classe_bts_id,
            b.session,
            jour_defaut(b.jour),
            b.appliquer,
        )
        .await
        .map_err(map_db)?;
    Ok(Json(
        v.into_iter()
            .map(|(eleve_id, voie, deja_candidat)| CandidatPropose {
                eleve_id,
                voie,
                deja_candidat,
            })
            .collect(),
    ))
}

#[derive(Deserialize)]
struct MotifBody {
    motif: String,
}

async fn candidat_retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MotifBody>,
) -> Res<StatusCode> {
    st.ent
        .bts_candidat_retirer(s.etablissement_id, s.user_id, &s.role, id, &b.motif)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct JourQuery {
    jour: Option<NaiveDate>,
}

async fn modes(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ModeVue>>> {
    Ok(Json(
        st.ent
            .bts_modes(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map_db)?,
    ))
}

async fn modes_apercu(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<JourQuery>,
) -> Res<Json<Vec<ModeApercu>>> {
    Ok(Json(
        st.ent
            .bts_modes_deduire(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                jour_defaut(q.jour),
            )
            .await
            .map_err(map_db)?,
    ))
}

async fn modes_appliquer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<JourQuery>,
) -> Res<Json<usize>> {
    Ok(Json(
        st.ent
            .bts_modes_appliquer(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                jour_defaut(b.jour),
            )
            .await
            .map_err(map_db)?,
    ))
}

async fn mode_decider(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DecisionMode>,
) -> Res<StatusCode> {
    st.ent
        .bts_mode_decider(s.etablissement_id, s.user_id, &s.role, id, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct EleveQuery {
    eleve_id: Option<Uuid>,
}

async fn benefices(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<EleveQuery>,
) -> Res<Json<Vec<BeneficeVue>>> {
    Ok(Json(
        st.ent
            .bts_benefices(s.etablissement_id, s.user_id, &s.role, q.eleve_id)
            .await
            .map_err(map_db)?,
    ))
}

async fn benefice_saisir(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<NouveauBenefice>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let id = st
        .ent
        .bts_benefice_saisir(s.etablissement_id, s.user_id, &s.role, &b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

#[derive(Deserialize)]
struct RenonceBody {
    #[serde(default)]
    definitif: bool,
}

async fn benefice_renoncer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RenonceBody>,
) -> Res<StatusCode> {
    st.ent
        .bts_benefice_renoncer(s.etablissement_id, s.user_id, &s.role, id, b.definitif)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct SessionBody {
    referentiel_id: Uuid,
    session: i16,
    annee_id: Uuid,
}

async fn session_preparer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<SessionBody>,
) -> Res<Json<SessionPrepareeVue>> {
    Ok(Json(
        st.ent
            .bts_session_preparer(
                s.etablissement_id,
                s.user_id,
                &s.role,
                b.referentiel_id,
                b.session,
                b.annee_id,
            )
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Deserialize)]
struct SynchroBody {
    referentiel_id: Uuid,
    session: i16,
}

async fn session_synchroniser(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<SynchroBody>,
) -> Res<Json<SynchroCcfVue>> {
    Ok(Json(
        st.ent
            .bts_candidats_ccf_synchroniser(
                s.etablissement_id,
                s.user_id,
                &s.role,
                b.referentiel_id,
                b.session,
            )
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Deserialize)]
struct ReferentielQuery {
    referentiel_id: Uuid,
}

async fn credits_proposition(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<ReferentielQuery>,
) -> Res<Json<Vec<CreditPropose>>> {
    Ok(Json(
        st.ent
            .bts_credits_proposition(s.etablissement_id, s.user_id, &s.role, id, q.referentiel_id)
            .await
            .map_err(map_db)?,
    ))
}

async fn credits_decider(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DecisionCredits>,
) -> Res<Json<usize>> {
    Ok(Json(
        st.ent
            .bts_credits_decider(s.etablissement_id, s.user_id, &s.role, id, &b)
            .await
            .map_err(map_db)?,
    ))
}

async fn credits_diplome(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DiplomeObtenu>,
) -> Res<Json<usize>> {
    Ok(Json(
        st.ent
            .bts_credits_diplome(s.etablissement_id, s.user_id, &s.role, id, &b)
            .await
            .map_err(map_db)?,
    ))
}

async fn attestations(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<AttestationVue>>> {
    Ok(Json(
        st.ent
            .bts_attestations(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map_db)?,
    ))
}

async fn attestation_delivrer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<NouvelleAttestationBts>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let a = st
        .ent
        .bts_attestation_delivrer(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &b,
            domain_eleve::horloge::jour_paris(),
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(a)))
}

async fn attestation_pdf(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Response> {
    let octets = st
        .ent
        .bts_attestation_pdf(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    crate::routes::attachment_response(octets, "attestation-bts.pdf", "application/pdf")
}

async fn releve_notes_pdf(
    State(st): State<AppState>,
    s: EntSession,
    Path((eleve, periode)): Path<(Uuid, Uuid)>,
) -> Res<axum::response::Response> {
    let (nom, octets) = st
        .ent
        .postbac_releve_pdf(s.etablissement_id, s.user_id, &s.role, eleve, periode)
        .await
        .map_err(map_db)?;
    crate::routes::attachment_response(octets, &nom, "application/pdf")
}

#[derive(Deserialize)]
struct StagesQuery {
    classe_id: Uuid,
    jour: Option<NaiveDate>,
}

async fn stages_controle(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<StagesQuery>,
) -> Res<Json<Vec<StageControleLigne>>> {
    Ok(Json(
        st.ent
            .bts_stages_controle(
                s.etablissement_id,
                s.user_id,
                &s.role,
                q.classe_id,
                jour_defaut(q.jour),
            )
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Deserialize)]
struct PonderationQuery {
    annee_id: Uuid,
    jour: Option<NaiveDate>,
}

async fn ponderation(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<PonderationQuery>,
) -> Res<Json<PonderationVue>> {
    Ok(Json(
        st.ent
            .bts_ponderation(
                s.etablissement_id,
                s.user_id,
                &s.role,
                q.annee_id,
                jour_defaut(q.jour),
            )
            .await
            .map_err(map_db)?,
    ))
}

async fn tableau(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<JourQuery>,
) -> Res<Json<TableauBts>> {
    Ok(Json(
        st.ent
            .bts_tableau(s.etablissement_id, s.user_id, &s.role, jour_defaut(q.jour))
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Deserialize)]
struct AlerteBody {
    jours: i64,
}

async fn alerte_regler(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<AlerteBody>,
) -> Res<StatusCode> {
    st.ent
        .bts_alerte_habilitation_regler(s.etablissement_id, s.user_id, &s.role, b.jours)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn moi(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<EleveQuery>,
) -> Res<Json<Vec<MonBts>>> {
    Ok(Json(
        st.ent
            .bts_moi(
                s.etablissement_id,
                s.user_id,
                &s.role,
                q.eleve_id,
                domain_eleve::horloge::jour_paris(),
            )
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Serialize)]
struct PieceDeposee {
    objet_id: Uuid,
}

async fn piece_deposer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<DepotPiece>,
) -> Res<(StatusCode, Json<PieceDeposee>)> {
    let objet_id = st
        .ent
        .bts_piece_deposer(s.etablissement_id, s.user_id, &s.role, &b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(PieceDeposee { objet_id })))
}
