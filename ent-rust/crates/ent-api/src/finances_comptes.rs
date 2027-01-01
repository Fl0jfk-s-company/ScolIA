//! Routes du socle 24, lots F1 et F2 : journal financier, vue guichet, comptes débiteurs, payeurs
//! désignés, conséquences d'un changement de payeur, élève majeur payeur, prises en charge d'organismes,
//! tâches. Types JSON : `ent_types::finances_comptes`. L'autorité est `ent-db` (`facturation_*.rs`) :
//! droits fins (`facturation.*`, §19.1), établissement de la session, journal et événements.
//!
//! Toute cible absente ou d'un autre établissement répond **404** (jamais un succès) ; une personne qui
//! n'est pas le payeur désigné reçoit le même 404 que pour une proposition inexistante.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::NaiveDate;
use ent_types::finances::{AlternanceConsoBody, AlternanceConsoDto, ProtectionCompteBody, ProtectionsDto};
use ent_types::finances_comptes::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::{map_db, tracer_acces};
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        // F1 : journal et guichet.
        .route("/finances/journal", get(journal))
        .route("/finances/comptes-proteges", get(protections).post(regler_protection))
        .route("/finances/guichet/recherche", get(guichet_recherche))
        .route("/finances/guichet/comptes/{id}", get(guichet_compte).post(guichet_compte_motive))
        .route("/finances/guichet/quota", post(quota_guichet))
        // F2 : comptes.
        .route("/finances/comptes", get(comptes).post(creer_compte_organisme))
        .route("/finances/comptes/reprise", post(reprendre_comptes))
        .route("/finances/comptes/{id}", get(compte).post(compte_motive))
        .route("/finances/mes-comptes", get(mes_comptes))
        // F2 : payeurs.
        .route("/finances/eleves/{id}/payeurs", get(payeurs))
        .route("/finances/eleves/{id}/alternance", get(alternance).post(regler_alternance))
        .route("/finances/eleves/{id}/comptes-payeurs", get(comptes_de_l_eleve))
        .route("/finances/comptes-incomplets", get(comptes_incomplets))
        .route(
            "/finances/comptes-debiteurs/{id}/tranche",
            put(imposer_tranche).delete(retirer_tranche),
        )
        .route("/finances/comptes-debiteurs/{id}/mandat", put(designer_mandat))
        .route("/finances/regle-fratrie", get(regle_fratrie).put(regler_fratrie))
        .route("/finances/eleves/{id}/designations", get(designations_en_attente).post(designer_payeurs))
        .route("/finances/eleves/{id}/payeur-majeur", post(payeur_majeur))
        .route("/finances/famille/designations-a-accepter", get(designations_a_accepter))
        .route("/finances/designations/{groupe}/accepter", post(accepter_designation))
        .route("/finances/designations/{groupe}/refuser", post(refuser_designation))
        .route("/finances/designations/{groupe}/piece", post(piece_designation))
        .route("/finances/famille/demande-repartition", post(demande_repartition))
        // F2 : conséquences.
        .route("/finances/consequences", get(consequences))
        .route("/finances/consequences/{groupe}/decision", post(decider_consequences))
        // F2 : prises en charge et tâches.
        .route(
            "/finances/prises-en-charge",
            get(prises_en_charge).post(creer_prise_en_charge),
        )
        .route("/finances/prises-en-charge/alertes", post(alertes_prises_en_charge))
        .route("/finances/prises-en-charge/{id}/reactiver", post(reactiver_prise_en_charge))
        .route("/finances/taches", get(taches))
        .route("/finances/taches/{id}/abandonner", post(abandonner_tache))
}

#[derive(Debug, Deserialize)]
struct LimiteQuery {
    limite: Option<i64>,
    iban: Option<bool>,
}

async fn journal(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<LimiteQuery>,
) -> Res<Json<Vec<JournalLigneDto>>> {
    let r = st
        .ent
        .journal_financier_filtre_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            q.limite.unwrap_or(100),
            q.iban.unwrap_or(false),
        )
        .await
        .map_err(map_db)?;
    tracer_acces(&st, &s, "facturation", "lecture", "Journal financier").await?;
    Ok(Json(r))
}

#[derive(Debug, Deserialize)]
struct RechercheQuery {
    nom: String,
    prenom: String,
    auth: AuthentificationGuichet,
}

async fn guichet_recherche(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<RechercheQuery>,
) -> Res<Json<Vec<GuichetPayeurDto>>> {
    Ok(Json(
        st.ent
            .guichet_rechercher_for_actor(s.etablissement_id, s.user_id, &s.role, &q.nom, &q.prenom, q.auth)
            .await
            .map_err(map_db)?,
    ))
}

async fn quota_guichet(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<QuotaGuichetBody>,
) -> Res<Json<i32>> {
    Ok(Json(
        st.ent
            .definir_quota_guichet_for_actor(s.etablissement_id, s.user_id, &s.role, b.par_jour)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct AuthQuery {
    auth: AuthentificationGuichet,
}

async fn guichet_compte(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<AuthQuery>,
) -> Res<Json<GuichetCompteDto>> {
    let r = st
        .ent
        .guichet_compte_for_actor(s.etablissement_id, s.user_id, &s.role, id, q.auth)
        .await
        .map_err(map_db)?;
    tracer_acces(&st, &s, "facturation", "lecture", "Vue guichet d'un compte").await?;
    Ok(Json(r))
}

async fn comptes(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<ComptesFiltre>,
) -> Res<Json<Vec<CompteDto>>> {
    Ok(Json(
        st.ent
            .comptes_for_actor(s.etablissement_id, s.user_id, &s.role, &f)
            .await
            .map_err(map_db)?,
    ))
}

/// Le motif d'un compte protégé est un texte libre sur une famille : il voyage dans le corps, jamais dans l'adresse.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct GuichetMotive {
    auth: AuthentificationGuichet,
    motif: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Motive {
    motif: String,
}

async fn guichet_compte_motive(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<GuichetMotive>,
) -> Res<Json<GuichetCompteDto>> {
    let r = st
        .ent
        .guichet_compte_motive_for_actor(s.etablissement_id, s.user_id, &s.role, id, b.auth, Some(&b.motif))
        .await
        .map_err(map_db)?;
    tracer_acces(&st, &s, "facturation", "lecture", "Vue guichet d'un compte").await?;
    Ok(Json(r))
}

async fn compte_motive(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Motive>,
) -> Res<Json<CompteDto>> {
    let r = st
        .ent
        .compte_motive_for_actor(s.etablissement_id, s.user_id, &s.role, id, Some(&b.motif))
        .await
        .map_err(map_db)?;
    tracer_acces(&st, &s, "facturation", "lecture", "Compte débiteur").await?;
    Ok(Json(r))
}

async fn protections(State(st): State<AppState>, s: EntSession) -> Res<Json<ProtectionsDto>> {
    Ok(Json(
        st.ent
            .protections_comptes_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn regler_protection(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ProtectionCompteBody>,
) -> Res<Json<ProtectionsDto>> {
    Ok(Json(
        st.ent
            .regler_protection_compte_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
            .await
            .map_err(map_db)?,
    ))
}

async fn compte(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<CompteDto>> {
    let r = st
        .ent
        .compte_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    tracer_acces(&st, &s, "facturation", "lecture", "Compte débiteur").await?;
    Ok(Json(r))
}

async fn creer_compte_organisme(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<CreerCompteOrganismeBody>,
) -> Res<(StatusCode, Json<CompteDto>)> {
    Ok((
        StatusCode::CREATED,
        Json(
            st.ent
                .creer_compte_organisme_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
                .await
                .map_err(map_db)?,
        ),
    ))
}

async fn reprendre_comptes(State(st): State<AppState>, s: EntSession) -> Res<Json<RapportRepriseDto>> {
    Ok(Json(
        st.ent
            .reprendre_comptes_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn mes_comptes(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<MonCompteDto>>> {
    Ok(Json(
        st.ent
            .mes_comptes_for_actor(s.etablissement_id, s.user_id)
            .await
            .map_err(map_db)?,
    ))
}

/// Les répartitions proposées qui attendent la réponse de la personne connectée (ses parts seulement).
async fn designations_a_accepter(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<DesignationAAccepterDto>>> {
    Ok(Json(
        st.ent
            .designations_a_accepter_for_actor(s.etablissement_id, s.user_id)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct PayeursQuery {
    categorie: Option<String>,
    date: Option<NaiveDate>,
}

async fn alternance(State(st): State<AppState>, s: EntSession, Path(eleve): Path<Uuid>) -> Res<Json<AlternanceConsoDto>> {
    Ok(Json(
        st.ent
            .alternance_conso_for_actor(s.etablissement_id, s.user_id, &s.role, eleve)
            .await
            .map_err(map_db)?,
    ))
}

async fn regler_alternance(
    State(st): State<AppState>,
    s: EntSession,
    Path(eleve): Path<Uuid>,
    Json(b): Json<AlternanceConsoBody>,
) -> Res<Json<AlternanceConsoDto>> {
    Ok(Json(
        st.ent
            .regler_alternance_conso_for_actor(s.etablissement_id, s.user_id, &s.role, eleve, &b)
            .await
            .map_err(map_db)?,
    ))
}

async fn payeurs(
    State(st): State<AppState>,
    s: EntSession,
    Path(eleve): Path<Uuid>,
    Query(q): Query<PayeursQuery>,
) -> Res<Json<PayeursDto>> {
    Ok(Json(
        st.ent
            .payeurs_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                eleve,
                q.categorie.as_deref().unwrap_or("toutes"),
                q.date.unwrap_or_else(domain_eleve::horloge::jour_paris),
            )
            .await
            .map_err(map_db)?,
    ))
}

async fn designer_payeurs(
    State(st): State<AppState>,
    s: EntSession,
    Path(eleve): Path<Uuid>,
    Json(b): Json<DesignerPayeursBody>,
) -> Res<(StatusCode, Json<ResultatDesignationDto>)> {
    Ok((
        StatusCode::CREATED,
        Json(
            st.ent
                .designer_payeurs_for_actor(s.etablissement_id, s.user_id, &s.role, eleve, &b)
                .await
                .map_err(map_db)?,
        ),
    ))
}

async fn designations_en_attente(
    State(st): State<AppState>,
    s: EntSession,
    Path(eleve): Path<Uuid>,
) -> Res<Json<Vec<ent_types::finances_comptes::DesignationEnAttenteDto>>> {
    Ok(Json(
        st.ent
            .designations_en_attente_for_actor(s.etablissement_id, s.user_id, &s.role, eleve)
            .await
            .map_err(map_db)?,
    ))
}

async fn payeur_majeur(
    State(st): State<AppState>,
    s: EntSession,
    Path(eleve): Path<Uuid>,
    Json(b): Json<PayeurMajeurBody>,
) -> Res<(StatusCode, Json<ResultatDesignationDto>)> {
    Ok((
        StatusCode::CREATED,
        Json(
            st.ent
                .transferer_payeur_majeur_for_actor(s.etablissement_id, s.user_id, &s.role, eleve, &b)
                .await
                .map_err(map_db)?,
        ),
    ))
}

async fn accepter_designation(
    State(st): State<AppState>,
    s: EntSession,
    Path(groupe): Path<Uuid>,
) -> Res<Json<ResultatDesignationDto>> {
    Ok(Json(
        st.ent
            .repondre_designation_for_actor(s.etablissement_id, s.user_id, &s.role, groupe, true)
            .await
            .map_err(map_db)?,
    ))
}

async fn refuser_designation(
    State(st): State<AppState>,
    s: EntSession,
    Path(groupe): Path<Uuid>,
) -> Res<Json<ResultatDesignationDto>> {
    Ok(Json(
        st.ent
            .repondre_designation_for_actor(s.etablissement_id, s.user_id, &s.role, groupe, false)
            .await
            .map_err(map_db)?,
    ))
}

async fn piece_designation(
    State(st): State<AppState>,
    s: EntSession,
    Path(groupe): Path<Uuid>,
    Json(b): Json<JoindrePieceBody>,
) -> Res<Json<ResultatDesignationDto>> {
    Ok(Json(
        st.ent
            .joindre_piece_repartition_for_actor(s.etablissement_id, s.user_id, &s.role, groupe, &b)
            .await
            .map_err(map_db)?,
    ))
}

async fn demande_repartition(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<DemandeRepartitionBody>,
) -> Res<(StatusCode, Json<AccuseDemandeDto>)> {
    Ok((
        StatusCode::CREATED,
        Json(
            st.ent
                .demander_repartition_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
                .await
                .map_err(map_db)?,
        ),
    ))
}

#[derive(Debug, Deserialize)]
struct ConsequencesQuery {
    eleve_id: Option<Uuid>,
}

async fn consequences(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<ConsequencesQuery>,
) -> Res<Json<Vec<ConsequenceDto>>> {
    Ok(Json(
        st.ent
            .consequences_for_actor(s.etablissement_id, s.user_id, &s.role, q.eleve_id)
            .await
            .map_err(map_db)?,
    ))
}

async fn decider_consequences(
    State(st): State<AppState>,
    s: EntSession,
    Path(groupe): Path<Uuid>,
    Json(b): Json<DecisionConsequencesBody>,
) -> Res<Json<ResultatConsequencesDto>> {
    Ok(Json(
        st.ent
            .decider_consequences_for_actor(s.etablissement_id, s.user_id, &s.role, groupe, &b)
            .await
            .map_err(map_db)?,
    ))
}

async fn prises_en_charge(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<PriseEnChargeDto>>> {
    Ok(Json(
        st.ent
            .prises_en_charge_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn creer_prise_en_charge(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<PriseEnChargeBody>,
) -> Res<(StatusCode, Json<PriseEnChargeDto>)> {
    Ok((
        StatusCode::CREATED,
        Json(
            st.ent
                .creer_prise_en_charge_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
                .await
                .map_err(map_db)?,
        ),
    ))
}

/// M1 : le jour de référence est **toujours** celui de l'établissement (Paris) ; un jour fourni par le client
/// est ignoré (il permettrait de faire passer une prise en charge en « échue » à volonté).
async fn alertes_prises_en_charge(State(st): State<AppState>, s: EntSession) -> Res<Json<RapportAlertesDto>> {
    Ok(Json(
        st.ent
            .alerter_prises_en_charge_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                domain_eleve::horloge::jour_paris(),
            )
            .await
            .map_err(map_db)?,
    ))
}

async fn reactiver_prise_en_charge(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ReactiverPriseBody>,
) -> Res<Json<PriseEnChargeDto>> {
    Ok(Json(
        st.ent
            .reactiver_prise_en_charge_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b)
            .await
            .map_err(map_db)?,
    ))
}

async fn taches(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<TachesFiltre>,
) -> Res<Json<Vec<TacheDto>>> {
    Ok(Json(
        st.ent
            .taches_for_actor(s.etablissement_id, s.user_id, &s.role, &f)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AbandonBody {
    motif: String,
}

async fn abandonner_tache(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AbandonBody>,
) -> Res<StatusCode> {
    st.ent
        .abandonner_tache_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b.motif)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
struct AnneeQuery {
    annee_scolaire: String,
}

async fn comptes_de_l_eleve(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<AnneeQuery>,
) -> Res<Json<Vec<CompteEnfantDto>>> {
    let r = st
            .ent
            .comptes_de_l_eleve_for_actor(s.etablissement_id, s.user_id, &s.role, id, &q.annee_scolaire)
            .await
            .map_err(map_db)?;
    tracer_acces(&st, &s, "facturation", "lecture", "Comptes payeurs d'un élève").await?;
    Ok(Json(r))
}

async fn comptes_incomplets(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<AnneeQuery>,
) -> Res<Json<Vec<CompteIncompletDto>>> {
    let r = st
            .ent
            .comptes_incomplets_for_actor(s.etablissement_id, s.user_id, &s.role, &q.annee_scolaire)
            .await
            .map_err(map_db)?;
    tracer_acces(&st, &s, "facturation", "lecture", "Comptes payeurs incomplets").await?;
    Ok(Json(r))
}

async fn imposer_tranche(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<TrancheImposeeBody>,
) -> Res<StatusCode> {
    st.ent
        .imposer_tranche_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn retirer_tranche(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<AnneeQuery>,
) -> Res<StatusCode> {
    st.ent
        .retirer_tranche_for_actor(s.etablissement_id, s.user_id, &s.role, id, &q.annee_scolaire)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn designer_mandat(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DesignationMandatBody>,
) -> Res<StatusCode> {
    st.ent
        .designer_mandat_for_actor(s.etablissement_id, s.user_id, &s.role, id, b.mandat_id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn regle_fratrie(State(st): State<AppState>, s: EntSession) -> Res<Json<RegleFratrieDto>> {
    let par_foyer_de_vie = st
        .ent
        .regle_fratrie_for_actor(s.etablissement_id, s.user_id, &s.role)
        .await
        .map_err(map_db)?;
    let ordre = st
        .ent
        .ordre_fratrie_for_actor(s.etablissement_id, s.user_id, &s.role)
        .await
        .map_err(map_db)?;
    Ok(Json(RegleFratrieDto { par_foyer_de_vie, ordre: Some(ordre) }))
}

async fn regler_fratrie(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<RegleFratrieDto>,
) -> Res<StatusCode> {
    st.ent
        .regler_fratrie_for_actor(s.etablissement_id, s.user_id, &s.role, b.par_foyer_de_vie)
        .await
        .map_err(map_db)?;
    if let Some(ordre) = b.ordre {
        st.ent
            .regler_ordre_fratrie_for_actor(s.etablissement_id, s.user_id, &s.role, ordre)
            .await
            .map_err(map_db)?;
    }
    Ok(StatusCode::NO_CONTENT)
}
