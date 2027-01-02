//! Routes des admissions, préinscriptions, inscriptions, réinscriptions et
//! imports (socle 2, lot S2-3 ; D-014).
//!
//! L'autorité est `ent-db` (`inscriptions.rs`, `imports.rs`) : droits
//! (`inscriptions.gerer`, `inscriptions.decider`, `imports.appliquer`), liens
//! actifs, e-mail vérifié. Types JSON : `ent_types::inscriptions`.
//!
//! **Routes publiques** (sans session) : `POST /preinscription/demarrer`,
//! `POST /preinscription/verifier`, `POST /inscriptions/invitations/accepter`.
//! Établissement imposé par l'adresse (D-012) ; limitation de débit dans
//! `anti_abus.rs`. **Espace famille** : en-tête `X-Preinscription` (jeton remis
//! après vérification de l'e-mail) ; sans jeton valide → 401, rien n'est affiché.

use axum::extract::rejection::JsonRejection;
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use ent_types::inscriptions_contrat::{ContratDto, PropositionContratBody, SignatureContratBody};
use ent_types::inscriptions_avis_externe::{
    AvisExterneDto, AvisExternePublicDto, DemandeAvisExterneBody, JetonAvisExterneBody, ReponseAvisExterneBody,
};
use ent_types::inscriptions_contacts::{CampagnePubliqueDto, DemandeInformationBody, VisibiliteCampagneBody};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use ent_types::inscriptions::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::tenant::{mode_tenant, ModeTenant, TenantHote};
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub const ENTETE_JETON: &str = "x-preinscription";

pub fn routes() -> Router<AppState> {
    Router::new()
        // Personnel : campagnes et instruction.
        .route(
            "/inscriptions/campagnes",
            get(campagnes).post(creer_campagne),
        )
        .route("/inscriptions/campagnes/{id}", put(modifier_campagne))
        .route("/inscriptions/campagnes/{id}/formulaire", put(regler_formulaire))
        .route("/inscriptions/campagnes/{id}/ouvrir", post(ouvrir_campagne))
        .route("/inscriptions/campagnes/{id}/fermer", post(fermer_campagne))
        .route("/inscriptions/campagnes/{id}/reprendre", post(reprendre_campagne))
        .route("/inscriptions/invitations/a-renvoyer", get(invitations_a_renvoyer))
        .route("/inscriptions/invitations/{id}/renvoyer", post(renvoyer_invitation))
        .route(
            "/inscriptions/campagnes/{id}/offres",
            get(offres).post(creer_offre),
        )
        .route("/inscriptions/campagnes/{id}/statut", post(statut_campagne))
        .route("/inscriptions/campagnes/{id}/prolonger", post(prolonger))
        .route(
            "/inscriptions/offres/{id}",
            put(modifier_offre).delete(archiver_offre),
        )
        .route(
            "/inscriptions/fermetures",
            get(fermetures).post(declarer_fermeture),
        )
        .route("/inscriptions/fermetures/{id}", delete(annuler_fermeture))
        .route(
            "/inscriptions/dossiers/{id}/recours",
            get(recours).post(enregistrer_recours),
        )
        .route("/inscriptions/recours/{id}/reponse", post(repondre_recours))
        .route("/inscriptions/dossiers/{id}/justification", get(justification))
        .route("/inscriptions/dossiers/{id}/consultations", get(consultations_dossier))
        .route("/inscriptions/effacement", get(apercu_effacement).post(effacer_candidats))
        .route("/inscriptions/dossiers/{id}/frais", get(frais).post(facturer_frais))
        .route("/inscriptions/contacts", get(contacts).post(creer_contact))
        .route(
            "/inscriptions/contacts/{id}",
            post(modifier_contact).delete(supprimer_contact),
        )
        .route(
            "/inscriptions/campagnes/{id}/affectes",
            post(importer_affectes).layer(axum::extract::DefaultBodyLimit::max(1024 * 1024)),
        )
        .route("/inscriptions/effectifs", get(effectifs))
        .route("/inscriptions/effectifs/instantanes", post(prendre_instantane))
        .route("/inscriptions/dossiers", get(dossiers))
        .route("/inscriptions/dossiers/{id}", get(dossier))
        .route("/inscriptions/dossiers/{id}/statut", post(statut))
        .route("/inscriptions/dossiers/{id}/pieces/{code}", post(piece))
        .route("/inscriptions/dossiers/{id}/commentaires", post(commenter))
        .route("/inscriptions/dossiers/{id}/relancer", post(relancer))
        .route("/inscriptions/dossiers/{id}/decision", post(decider))
        .route("/inscriptions/dossiers/{id}/valider", post(valider))
        .route("/inscriptions/dossiers/{id}/transition", post(transition))
        .route("/inscriptions/dossiers/{id}/blocage", post(blocage))
        .route(
            "/inscriptions/dossiers/{id}/annuler-validation",
            post(annuler_validation),
        )
        .route(
            "/inscriptions/dossiers/{id}/ne-pas-solliciter",
            post(ne_pas_solliciter),
        )
        .route(
            "/inscriptions/dossiers/{id}/correspondances",
            get(correspondances),
        )
        .route(
            "/inscriptions/parametres/liens",
            get(parametres_liens).put(definir_parametre_lien),
        )
        // Responsables connectés : réinscription.
        .route("/inscriptions/famille/reinscriptions", get(reinscriptions))
        .route(
            "/inscriptions/famille/reinscriptions/{id}/confirmer",
            post(confirmer_reinscription),
        )
        .route(
            "/inscriptions/famille/reinscriptions/{id}/depart",
            post(annoncer_depart),
        )
        .route("/inscriptions/famille/reinscriptions/{id}/depart/annuler", post(annuler_depart))
        .route("/inscriptions/campagnes/{id}/prets", get(dossiers_prets))
        .route("/inscriptions/campagnes/{id}/valider-lot", post(valider_lot))
        .route("/inscriptions/relances-familles", get(relances_familles).post(relancer_familles))
        .route("/departs", get(departs).post(saisir_depart))
        .route("/departs/{id}/confirmer", post(confirmer_depart))
        .route("/departs/{id}/ecarter", post(ecarter_depart))
        .route("/departs/{id}/lignes/{code}", post(cocher_depart))
        .route("/departs/{id}/documents", get(documents_transmissibles))
        .route("/departs/{id}/transmissions", get(transmissions).post(transmettre_dossier))
        .route(
            "/departs/{id}/transmissions/{transmission}/fermer",
            post(fermer_transmission),
        )
        .route("/public/transmission/consulter", post(consulter_transmission))
        .route("/public/transmission/archive", get(archive_transmission))
        // Public : invitation reçue par e-mail.
        .route(
            "/inscriptions/invitations/accepter",
            post(accepter_invitation),
        )
        .route(
            "/inscriptions/invitations/refuser",
            post(refuser_invitation),
        )
        .route("/inscriptions/campagnes/{id}/page-publique", post(publier_sur_le_site))
        .route(
            "/inscriptions/dossiers/{id}/avis-externes",
            get(avis_externes).post(demander_avis_externe),
        )
        .route(
            "/inscriptions/campagnes/{id}/sessions-tests",
            get(sessions_tests).post(creer_session_test),
        )
        .route("/inscriptions/sessions-tests/{id}/candidats", post(ajouter_candidats_test))
        .route("/inscriptions/sessions-tests/{id}/convocations", post(convoquer_session_test))
        .route("/inscriptions/sessions-tests/{id}/presence", post(noter_presence_test))
        // Page publique, sans compte.
        .route("/public/avis-externe/consulter", post(consulter_avis_externe))
        .route("/public/avis-externe/repondre", post(repondre_avis_externe))
        .route("/public/inscriptions", get(inscriptions_publiques))
        .route("/public/inscriptions/information", post(demander_information))
        // Préinscription (public puis jeton).
        .route("/preinscription/demarrer", post(demarrer))
        .route("/preinscription/verifier", post(verifier))
        .route("/preinscription/session", post(jeton_session))
        .route("/preinscription/moi", get(espace))
        .route("/preinscription/adresses", get(adresses))
        .route("/preinscription/dossiers", post(deposer))
        .route("/preinscription/dossiers/{id}", get(dossier_famille))
        .route("/preinscription/demarches", post(deposer_demarche))
        .route("/preinscription/demarches/{id}", get(demarche_famille))
        .route("/preinscription/dossiers/{id}/retirer", post(retirer))
        .route("/preinscription/dossiers/{id}/desister", post(desister))
        .route(
            "/preinscription/dossiers/{id}/pieces/{code}",
            post(piece_famille),
        )
        .route("/preinscription/dossiers/{id}/banque", get(banque))
        .route("/preinscription/dossiers/{id}/mandat", post(mandat))
        .route(
            "/preinscription/dossiers/{id}/mandat/signer",
            post(signer_mandat),
        )
        // Contrat de scolarisation (I7) : proposé par le secrétariat, signé par la famille.
        .route(
            "/inscriptions/dossiers/{id}/contrat",
            get(contrat).post(proposer_contrat),
        )
        .route("/preinscription/dossiers/{id}/contrat", get(contrat_famille))
        .route("/preinscription/dossiers/{id}/contrat/signer", post(signer_contrat))
        // Imports.
        .route(
            "/imports/eleves",
            post(previsualiser_import).layer(DefaultBodyLimit::max(3 * 1024 * 1024)),
        )
        .route(
            "/imports/siecle",
            post(crate::imports_siecle::previsualiser).layer(DefaultBodyLimit::max(17 * 1024 * 1024)),
        )
        .route(
            "/imports/sts-structure/apercu",
            post(crate::imports_sts::apercu).layer(DefaultBodyLimit::max(12 * 1024 * 1024)),
        )
        .route(
            "/imports/sts-structure/valider",
            post(crate::imports_sts::valider).layer(DefaultBodyLimit::max(12 * 1024 * 1024)),
        )
        .route("/imports/{id}", get(lot_import))
        .route("/imports/{id}/appliquer", post(appliquer_import))
        .route("/imports/{id}/annuler", post(annuler_import))
        .route("/imports/lignes/{id}/traiter", post(traiter_ligne))
}

/// Jeton absent ou invalide → 401 ; le reste suit `map_db`.
pub(crate) fn map(err: ent_db::EntDbError) -> (StatusCode, String) {
    match &err {
        ent_db::EntDbError::Auth(ent_auth::AuthError::InvalidSession) => (
            StatusCode::UNAUTHORIZED,
            "session de préinscription absente ou expirée".into(),
        ),
        _ => map_db(err),
    }
}

fn jeton(headers: &HeaderMap) -> Res<String> {
    headers
        .get(ENTETE_JETON)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 256)
        .map(str::to_string)
        .ok_or((
            StatusCode::UNAUTHORIZED,
            "session de préinscription absente ou expirée".into(),
        ))
}

/// Corps JSON d'une requête famille, lu **après** le contrôle du jeton : sans jeton
/// valide, la réponse est 401 et le corps n'est pas examiné.
fn corps<T>(b: Result<Json<T>, JsonRejection>) -> Res<T> {
    b.map(|Json(v)| v).map_err(|e| (e.status(), e.body_text()))
}

/// Établissement d'une requête famille : celui de l'adresse ; à défaut (mode
/// souple, adresse inconnue), celui auquel le jeton est lié.
async fn etab_jeton(state: &AppState, tenant: &TenantHote, j: &str) -> Res<Uuid> {
    if let Some(e) = tenant.etablissement_id {
        return Ok(e);
    }
    if mode_tenant() == ModeTenant::Strict {
        return Err((StatusCode::NOT_FOUND, "établissement inconnu".into()));
    }
    state
        .ent
        .etablissement_du_jeton_preinscription(j)
        .await
        .map_err(map)?
        .ok_or((
            StatusCode::UNAUTHORIZED,
            "session de préinscription absente ou expirée".into(),
        ))
}

// -- Personnel ---------------------------------------------------------------

async fn campagnes(State(state): State<AppState>, s: EntSession) -> Res<Json<Vec<CampagneDto>>> {
    Ok(Json(
        state
            .ent
            .list_campagnes_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map)?,
    ))
}

async fn creer_campagne(
    State(state): State<AppState>,
    s: EntSession,
    Json(b): Json<CampagneBody>,
) -> Res<(StatusCode, Json<CampagneDto>)> {
    let c = state
        .ent
        .creer_campagne_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
        .await
        .map_err(map)?;
    Ok((StatusCode::CREATED, Json(c)))
}

async fn modifier_campagne(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<CampagneBody>,
) -> Res<Json<CampagneDto>> {
    Ok(Json(
        state
            .ent
            .modifier_campagne_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b)
            .await
            .map_err(map)?,
    ))
}

async fn regler_formulaire(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ReglageFormulaireBody>,
) -> Res<Json<CampagneDto>> {
    Ok(Json(
        state
            .ent
            .regler_formulaire_campagne_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b)
            .await
            .map_err(map)?,
    ))
}

async fn invitations_a_renvoyer(
    State(state): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<InvitationARenvoyerDto>>> {
    Ok(Json(
        state
            .ent
            .invitations_a_renvoyer_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map)?,
    ))
}

async fn renvoyer_invitation(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RenvoiInvitationBody>,
) -> Res<Json<()>> {
    state
        .ent
        .renvoyer_invitation_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b)
        .await
        .map_err(map)?;
    Ok(Json(()))
}

async fn reprendre_campagne(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<CampagneDto>> {
    Ok(Json(
        state
            .ent
            .reprendre_campagne_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map)?,
    ))
}

async fn ouvrir_campagne(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<OuvertureCampagneDto>> {
    Ok(Json(
        state
            .ent
            .ouvrir_campagne_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map)?,
    ))
}

async fn fermer_campagne(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<CampagneDto>> {
    Ok(Json(
        state
            .ent
            .fermer_campagne_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map)?,
    ))
}

#[derive(Deserialize)]
struct FiltreDossiers {
    campagne_id: Option<Uuid>,
    statut: Option<String>,
}

async fn dossiers(
    State(state): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreDossiers>,
) -> Res<Json<Vec<DossierResumeDto>>> {
    Ok(Json(
        state
            .ent
            .list_dossiers_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                f.campagne_id,
                f.statut,
            )
            .await
            .map_err(map)?,
    ))
}

async fn dossier(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<DossierDto>> {
    Ok(Json(
        state
            .ent
            .dossier_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map)?,
    ))
}

async fn statut(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<StatutBody>,
) -> Res<Json<DossierDto>> {
    Ok(Json(
        state
            .ent
            .changer_statut_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b)
            .await
            .map_err(map)?,
    ))
}

async fn piece(
    State(state): State<AppState>,
    s: EntSession,
    Path((id, code)): Path<(Uuid, String)>,
    Json(b): Json<PieceDecisionBody>,
) -> Res<Json<DossierDto>> {
    Ok(Json(
        state
            .ent
            .decider_piece_for_actor(s.etablissement_id, s.user_id, &s.role, id, &code, &b)
            .await
            .map_err(map)?,
    ))
}

async fn commenter(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<CommentaireBody>,
) -> Res<Json<DossierDto>> {
    Ok(Json(
        state
            .ent
            .commenter_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b)
            .await
            .map_err(map)?,
    ))
}

async fn relancer(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<serde_json::Value>> {
    let n = state
        .ent
        .relancer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map)?;
    Ok(Json(serde_json::json!({ "pieces_relancees": n })))
}

async fn decider(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DecisionAvanceeBody>,
) -> Res<Json<DossierDto>> {
    Ok(Json(
        state
            .ent
            .decider_avance_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b)
            .await
            .map_err(map)?,
    ))
}

async fn valider(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ValidationBody>,
) -> Res<Json<ValidationDto>> {
    Ok(Json(
        state
            .ent
            .valider_inscription_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b)
            .await
            .map_err(map)?,
    ))
}

async fn correspondances(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<CorrespondancesDto>> {
    Ok(Json(
        state
            .ent
            .correspondances_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map)?,
    ))
}

async fn parametres_liens(
    State(state): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<ParametreLienDto>>> {
    Ok(Json(
        state
            .ent
            .parametres_liens_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map)?,
    ))
}

async fn definir_parametre_lien(
    State(state): State<AppState>,
    s: EntSession,
    Json(b): Json<ParametreLienDto>,
) -> Res<StatusCode> {
    state
        .ent
        .definir_parametre_lien_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
        .await
        .map_err(map)?;
    Ok(StatusCode::NO_CONTENT)
}

// -- Responsables connectés : réinscription -------------------------------------

async fn reinscriptions(
    State(state): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<DossierDto>>> {
    Ok(Json(
        state
            .ent
            .reinscriptions_famille(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map)?,
    ))
}

async fn confirmer_reinscription(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ConfirmationReinscriptionBody>,
) -> Res<Json<DossierDto>> {
    Ok(Json(
        state
            .ent
            .confirmer_reinscription_famille(s.etablissement_id, s.user_id, &s.role, id, &b)
            .await
            .map_err(map)?,
    ))
}

async fn annoncer_depart(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DepartBody>,
) -> Res<Json<DossierDto>> {
    Ok(Json(
        state
            .ent
            .annoncer_depart_famille(s.etablissement_id, s.user_id, &s.role, id, &b)
            .await
            .map_err(map)?,
    ))
}

async fn annuler_depart(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    state
        .ent
        .annuler_depart_famille(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map)?;
    Ok(StatusCode::NO_CONTENT)
}

// -- Validation et relances groupées (EQ038, EQ040) ---------------------------

async fn dossiers_prets(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<DossierPretDto>>> {
    Ok(Json(
        state
            .ent
            .dossiers_prets_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map)?,
    ))
}

async fn valider_lot(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<LotValidationBody>,
) -> Res<Json<LotValidationDto>> {
    Ok(Json(
        state
            .ent
            .valider_lot_dossiers_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b)
            .await
            .map_err(map)?,
    ))
}

async fn relances_familles(
    State(state): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<RelanceFamilleDto>>> {
    Ok(Json(
        state
            .ent
            .relances_familles_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map)?,
    ))
}

async fn relancer_familles(
    State(state): State<AppState>,
    s: EntSession,
    Json(b): Json<RelanceFamillesBody>,
) -> Res<Json<RelanceFamillesDto>> {
    Ok(Json(
        state
            .ent
            .relancer_familles_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
            .await
            .map_err(map)?,
    ))
}

// -- Départs (EQ029, EQ034) ---------------------------------------------------

async fn departs(State(state): State<AppState>, s: EntSession) -> Res<Json<Vec<DepartDto>>> {
    Ok(Json(
        state
            .ent
            .departs_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map)?,
    ))
}

async fn saisir_depart(
    State(state): State<AppState>,
    s: EntSession,
    Json(b): Json<DepartSaisieBody>,
) -> Res<Json<serde_json::Value>> {
    let id = state
        .ent
        .saisir_depart_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
        .await
        .map_err(map)?;
    Ok(Json(serde_json::json!({ "id": id })))
}

async fn confirmer_depart(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DepartConfirmationBody>,
) -> Res<StatusCode> {
    state
        .ent
        .confirmer_depart_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b)
        .await
        .map_err(map)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn ecarter_depart(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DepartEcartBody>,
) -> Res<StatusCode> {
    state
        .ent
        .ecarter_depart_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b)
        .await
        .map_err(map)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn cocher_depart(
    State(state): State<AppState>,
    s: EntSession,
    Path((id, code)): Path<(Uuid, String)>,
    Json(b): Json<DepartLigneBody>,
) -> Res<StatusCode> {
    state
        .ent
        .cocher_depart_for_actor(s.etablissement_id, s.user_id, &s.role, id, &code, &b)
        .await
        .map_err(map)?;
    Ok(StatusCode::NO_CONTENT)
}

// -- Public ------------------------------------------------------------------

async fn accepter_invitation(
    State(state): State<AppState>,
    tenant: TenantHote,
    Json(b): Json<InvitationBody>,
) -> Res<Json<InvitationAccepteeDto>> {
    let refus = || {
        (
            StatusCode::BAD_REQUEST,
            "invitation invalide ou expirée".to_string(),
        )
    };
    let etab = match tenant.etablissement_id {
        Some(e) => e,
        None if mode_tenant() == ModeTenant::Strict => return Err(refus()),
        None => state
            .ent
            .etablissement_de_invitation(&b.jeton)
            .await
            .map_err(map)?
            .ok_or_else(refus)?,
    };
    Ok(Json(
        state
            .ent
            .accepter_invitation(etab, &b.jeton)
            .await
            .map_err(map)?,
    ))
}

async fn refuser_invitation(
    State(state): State<AppState>,
    tenant: TenantHote,
    Json(b): Json<InvitationBody>,
) -> Res<StatusCode> {
    let refus = || {
        (
            StatusCode::BAD_REQUEST,
            "invitation invalide ou expirée".to_string(),
        )
    };
    let etab = match tenant.etablissement_id {
        Some(e) => e,
        None if mode_tenant() == ModeTenant::Strict => return Err(refus()),
        None => state
            .ent
            .etablissement_de_invitation(&b.jeton)
            .await
            .map_err(map)?
            .ok_or_else(refus)?,
    };
    state
        .ent
        .refuser_invitation(etab, &b.jeton)
        .await
        .map_err(map)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn avis_externes(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<AvisExterneDto>>> {
    let l = state
        .ent
        .avis_externes_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map)?;
    Ok(Json(l))
}

async fn demander_avis_externe(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DemandeAvisExterneBody>,
) -> Res<Json<Vec<AvisExterneDto>>> {
    let l = state
        .ent
        .demander_avis_externe_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b)
        .await
        .map_err(map)?;
    Ok(Json(l))
}

async fn consulter_avis_externe(
    State(state): State<AppState>,
    tenant: TenantHote,
    Query(q): Query<SiteQuery>,
    Json(b): Json<JetonAvisExterneBody>,
) -> Res<Json<AvisExternePublicDto>> {
    let etab = tenant.etablissement_effectif(q.etablissement_id)?;
    let d = state.ent.consulter_avis_externe(etab, b.id, &b.jeton).await.map_err(map)?;
    Ok(Json(d))
}

async fn repondre_avis_externe(
    State(state): State<AppState>,
    tenant: TenantHote,
    Query(q): Query<SiteQuery>,
    Json(b): Json<ReponseAvisExterneBody>,
) -> Res<StatusCode> {
    let etab = tenant.etablissement_effectif(q.etablissement_id)?;
    state.ent.repondre_avis_externe(etab, &b).await.map_err(map)?;
    Ok(StatusCode::NO_CONTENT)
}

type Sessions = Vec<ent_types::inscriptions_tests::SessionTestDto>;

async fn sessions_tests(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Sessions>> {
    let l = state
        .ent
        .sessions_tests_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map)?;
    Ok(Json(l))
}

async fn creer_session_test(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ent_types::inscriptions_tests::SessionTestBody>,
) -> Res<Json<Sessions>> {
    let l = state
        .ent
        .creer_session_test_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b)
        .await
        .map_err(map)?;
    Ok(Json(l))
}

async fn ajouter_candidats_test(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ent_types::inscriptions_tests::CandidatsTestBody>,
) -> Res<StatusCode> {
    state
        .ent
        .ajouter_candidats_test_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b.dossiers)
        .await
        .map_err(map)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn convoquer_session_test(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<u32>> {
    let n = state
        .ent
        .convoquer_session_test_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map)?;
    Ok(Json(n))
}

async fn noter_presence_test(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ent_types::inscriptions_tests::PresenceTestBody>,
) -> Res<StatusCode> {
    state
        .ent
        .noter_presence_test_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            b.dossier_id,
            b.presence.as_deref(),
        )
        .await
        .map_err(map)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn documents_transmissibles(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ent_types::departs_transmission::DocumentTransmissibleDto>>> {
    let l = state
        .ent
        .documents_transmissibles_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map)?;
    Ok(Json(l))
}

async fn transmissions(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ent_types::departs_transmission::TransmissionDto>>> {
    let l = state
        .ent
        .transmissions_depart_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map)?;
    Ok(Json(l))
}

async fn fermer_transmission(
    State(state): State<AppState>,
    s: EntSession,
    Path((id, transmission)): Path<(Uuid, Uuid)>,
) -> Res<Json<Vec<ent_types::departs_transmission::TransmissionDto>>> {
    Ok(Json(
        state
            .ent
            .fermer_transmission_for_actor(s.etablissement_id, s.user_id, &s.role, id, transmission)
            .await
            .map_err(map)?,
    ))
}

async fn transmettre_dossier(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ent_types::departs_transmission::TransmissionBody>,
) -> Res<Json<Vec<ent_types::departs_transmission::TransmissionDto>>> {
    let l = state
        .ent
        .transmettre_dossier_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b)
        .await
        .map_err(map)?;
    Ok(Json(l))
}

#[derive(serde::Deserialize)]
struct LienQuery {
    d: Uuid,
    t: String,
    #[serde(default)]
    etab: Option<Uuid>,
}

async fn consulter_transmission(
    State(state): State<AppState>,
    tenant: TenantHote,
    Query(q): Query<SiteQuery>,
    Json(b): Json<JetonAvisExterneBody>,
) -> Res<Json<ent_types::departs_transmission::TransmissionPubliqueDto>> {
    let etab = tenant.etablissement_effectif(q.etablissement_id)?;
    let d = state.ent.consulter_transmission(etab, b.id, &b.jeton).await.map_err(map)?;
    Ok(Json(d))
}

async fn archive_transmission(
    State(state): State<AppState>,
    tenant: TenantHote,
    Query(q): Query<LienQuery>,
) -> Res<([(axum::http::HeaderName, &'static str); 3], Vec<u8>)> {
    let etab = tenant.etablissement_effectif(q.etab)?;
    let octets = state.ent.archive_transmission(etab, q.d, &q.t).await.map_err(map)?;
    Ok((
        [
            (axum::http::header::CONTENT_TYPE, "application/zip"),
            (axum::http::header::CONTENT_DISPOSITION, "attachment; filename=\"dossier-scolaire.zip\""),
            (axum::http::header::CACHE_CONTROL, "no-store"),
        ],
        octets,
    ))
}

async fn publier_sur_le_site(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<VisibiliteCampagneBody>,
) -> Res<StatusCode> {
    state
        .ent
        .publier_campagne_sur_le_site_for_actor(s.etablissement_id, s.user_id, &s.role, id, b.visible)
        .await
        .map_err(map)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(serde::Deserialize)]
struct SiteQuery {
    #[serde(default)]
    etablissement_id: Option<Uuid>,
}

async fn inscriptions_publiques(
    State(state): State<AppState>,
    tenant: TenantHote,
    Query(q): Query<SiteQuery>,
) -> Res<Json<Vec<CampagnePubliqueDto>>> {
    let etab = tenant.etablissement_effectif(q.etablissement_id)?;
    Ok(Json(state.ent.inscriptions_publiques(etab).await.map_err(map)?))
}

async fn demander_information(
    State(state): State<AppState>,
    tenant: TenantHote,
    Query(q): Query<SiteQuery>,
    Json(b): Json<DemandeInformationBody>,
) -> Res<StatusCode> {
    let etab = tenant.etablissement_effectif(q.etablissement_id)?;
    state.ent.demander_information_publique(etab, &b).await.map_err(map)?;
    Ok(StatusCode::ACCEPTED)
}

/// Étape 1 : réponse identique que le compte existe ou non (aucune lecture de
/// compte ici ; l'envoi part dans tous les cas).
async fn demarrer(
    State(state): State<AppState>,
    tenant: TenantHote,
    Json(b): Json<DemarrerBody>,
) -> Res<(StatusCode, Json<DemarrerDto>)> {
    let etab = tenant.etablissement_effectif(b.etablissement_id)?;
    let r = state
        .ent
        .demarrer_preinscription(etab, &b.email)
        .await
        .map_err(map)?;
    Ok((StatusCode::ACCEPTED, Json(r)))
}

async fn verifier(
    State(state): State<AppState>,
    tenant: TenantHote,
    Json(b): Json<VerifierBody>,
) -> Res<Json<JetonPreinscriptionDto>> {
    let etab = match tenant.etablissement_id {
        Some(e) => e,
        None if mode_tenant() == ModeTenant::Strict => {
            return Err((StatusCode::NOT_FOUND, "établissement inconnu".into()))
        }
        // Mode souple : l'établissement de la demande (le code reste exigé).
        None => state
            .ent
            .etablissement_de_demande_preinscription(b.demande_id)
            .await
            .map_err(map)?
            .ok_or((
                StatusCode::BAD_REQUEST,
                "valeur invalide : code invalide ou expiré".into(),
            ))?,
    };
    Ok(Json(
        state
            .ent
            .verifier_preinscription(etab, b.demande_id, &b.code)
            .await
            .map_err(map)?,
    ))
}

/// Variante passkey : une session ouverte dans l'établissement vaut vérification.
async fn jeton_session(
    State(state): State<AppState>,
    s: EntSession,
) -> Res<Json<JetonPreinscriptionDto>> {
    Ok(Json(
        state
            .ent
            .jeton_preinscription_depuis_session(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map)?,
    ))
}

async fn espace(
    State(state): State<AppState>,
    tenant: TenantHote,
    headers: HeaderMap,
) -> Res<Json<EspacePreinscriptionDto>> {
    let j = jeton(&headers)?;
    let etab = etab_jeton(&state, &tenant, &j).await?;
    Ok(Json(
        state
            .ent
            .espace_preinscription(etab, &j)
            .await
            .map_err(map)?,
    ))
}

#[derive(serde::Deserialize)]
struct RechercheAdresse {
    #[serde(default)]
    q: String,
    code_postal: Option<String>,
}

/// Aide à la saisie de l'adresse (socle 9, X4 bis), réservée à une famille qui a vérifié son adresse e-mail.
async fn adresses(
    State(state): State<AppState>,
    tenant: TenantHote,
    headers: HeaderMap,
    axum::extract::Query(r): axum::extract::Query<RechercheAdresse>,
) -> Res<Json<Vec<ent_db::referentiels_globaux::Adresse>>> {
    let j = jeton(&headers)?;
    let etab = etab_jeton(&state, &tenant, &j).await?;
    // Le jeton doit ouvrir un espace : une chaîne quelconque ne suffit pas.
    state.ent.espace_preinscription(etab, &j).await.map_err(map)?;
    state.ent.referentiel_adresses(&r.q, r.code_postal.as_deref()).await.map(Json).map_err(map)
}

async fn deposer(
    State(state): State<AppState>,
    tenant: TenantHote,
    headers: HeaderMap,
    b: Result<Json<PreinscriptionBody>, JsonRejection>,
) -> Res<(StatusCode, Json<DossierDto>)> {
    let j = jeton(&headers)?;
    let etab = etab_jeton(&state, &tenant, &j).await?;
    let b = corps(b)?;
    let d = state
        .ent
        .deposer_preinscription(etab, &j, &b)
        .await
        .map_err(map)?;
    Ok((StatusCode::CREATED, Json(d)))
}

async fn dossier_famille(
    State(state): State<AppState>,
    tenant: TenantHote,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Res<Json<DossierDto>> {
    let j = jeton(&headers)?;
    let etab = etab_jeton(&state, &tenant, &j).await?;
    Ok(Json(
        state.ent.dossier_famille(etab, &j, id).await.map_err(map)?,
    ))
}

async fn piece_famille(
    State(state): State<AppState>,
    tenant: TenantHote,
    headers: HeaderMap,
    Path((id, code)): Path<(Uuid, String)>,
    b: Result<Json<PieceDeposeeBody>, JsonRejection>,
) -> Res<Json<DossierDto>> {
    let j = jeton(&headers)?;
    let etab = etab_jeton(&state, &tenant, &j).await?;
    let b = corps(b)?;
    Ok(Json(
        state
            .ent
            .deposer_piece_famille(etab, &j, id, &code, &b.nom_fichier)
            .await
            .map_err(map)?,
    ))
}

async fn banque(
    State(state): State<AppState>,
    tenant: TenantHote,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Res<Json<CoordonneesBancairesDto>> {
    let j = jeton(&headers)?;
    let etab = etab_jeton(&state, &tenant, &j).await?;
    Ok(Json(
        state
            .ent
            .coordonnees_bancaires_famille(etab, &j, id)
            .await
            .map_err(map)?,
    ))
}

async fn mandat(
    State(state): State<AppState>,
    tenant: TenantHote,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    b: Result<Json<MandatBody>, JsonRejection>,
) -> Res<(StatusCode, Json<MandatDemandeDto>)> {
    let j = jeton(&headers)?;
    let etab = etab_jeton(&state, &tenant, &j).await?;
    let b = corps(b)?;
    let m = state
        .ent
        .demander_mandat_famille(etab, &j, id, &b)
        .await
        .map_err(map)?;
    Ok((StatusCode::CREATED, Json(m)))
}

async fn signer_mandat(
    State(state): State<AppState>,
    tenant: TenantHote,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Res<Json<MandatDemandeDto>> {
    let j = jeton(&headers)?;
    let etab = etab_jeton(&state, &tenant, &j).await?;
    Ok(Json(
        state
            .ent
            .signer_mandat_famille(etab, &j, id)
            .await
            .map_err(map)?,
    ))
}

async fn contrat(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Option<ContratDto>>> {
    Ok(Json(
        state
            .ent
            .contrat_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map)?,
    ))
}

async fn proposer_contrat(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PropositionContratBody>,
) -> Res<Json<ContratDto>> {
    Ok(Json(
        state
            .ent
            .proposer_contrat_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b)
            .await
            .map_err(map)?,
    ))
}

async fn contrat_famille(
    State(state): State<AppState>,
    tenant: TenantHote,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Res<Json<Option<ContratDto>>> {
    let j = jeton(&headers)?;
    let etab = etab_jeton(&state, &tenant, &j).await?;
    Ok(Json(
        state
            .ent
            .contrat_famille(etab, &j, id)
            .await
            .map_err(map)?,
    ))
}

async fn signer_contrat(
    State(state): State<AppState>,
    tenant: TenantHote,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    b: Result<Json<SignatureContratBody>, JsonRejection>,
) -> Res<Json<ContratDto>> {
    let j = jeton(&headers)?;
    let etab = etab_jeton(&state, &tenant, &j).await?;
    let Json(b) = b.map_err(|_| (StatusCode::BAD_REQUEST, "demande illisible".into()))?;
    Ok(Json(
        state
            .ent
            .signer_contrat_famille(etab, &j, id, &b)
            .await
            .map_err(map)?,
    ))
}

// -- Imports -------------------------------------------------------------------

async fn previsualiser_import(
    State(state): State<AppState>,
    s: EntSession,
    Json(b): Json<ImportBody>,
) -> Res<(StatusCode, Json<LotImportDto>)> {
    let l = state
        .ent
        .previsualiser_import_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
        .await
        .map_err(map)?;
    Ok((StatusCode::CREATED, Json(l)))
}

async fn lot_import(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<LotImportDto>> {
    Ok(Json(
        state
            .ent
            .lot_import_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map)?,
    ))
}

async fn appliquer_import(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<LotImportDto>> {
    Ok(Json(
        state
            .ent
            .appliquer_import_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map)?,
    ))
}

async fn annuler_import(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<LotImportDto>> {
    Ok(Json(
        state
            .ent
            .annuler_import_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map)?,
    ))
}

async fn traiter_ligne(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<TraiterLigneBody>,
) -> Res<Json<LigneImportDto>> {
    Ok(Json(
        state
            .ent
            .traiter_ligne_import_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b)
            .await
            .map_err(map)?,
    ))
}

// ---------------------------------------------------------------------------
// Lot I2 : offre et places, transitions, règles des personas, démarches (fratrie)
// ---------------------------------------------------------------------------

async fn offres(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<OffreOccupationDto>>> {
    Ok(Json(
        state
            .ent
            .offres_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map)?,
    ))
}

async fn creer_offre(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<OffreBody>,
) -> Res<(StatusCode, Json<OffreOccupationDto>)> {
    let o = state
        .ent
        .creer_offre_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b)
        .await
        .map_err(map)?;
    Ok((StatusCode::CREATED, Json(o)))
}

async fn modifier_offre(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<OffreBody>,
) -> Res<Json<OffreOccupationDto>> {
    Ok(Json(
        state
            .ent
            .modifier_offre_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b)
            .await
            .map_err(map)?,
    ))
}

async fn archiver_offre(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    state
        .ent
        .archiver_offre_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct StatutCampagneBody {
    statut: String,
}

async fn statut_campagne(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<StatutCampagneBody>,
) -> Res<Json<CampagneDto>> {
    Ok(Json(
        state
            .ent
            .changer_statut_campagne_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b.statut)
            .await
            .map_err(map)?,
    ))
}

async fn prolonger(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ProlongationBody>,
) -> Res<Json<ProlongationDto>> {
    Ok(Json(
        state
            .ent
            .prolonger_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b)
            .await
            .map_err(map)?,
    ))
}

async fn effectifs(
    State(state): State<AppState>,
    s: EntSession,
    axum::extract::Query(q): axum::extract::Query<
        ent_types::inscriptions_effectifs::EffectifsDemande,
    >,
) -> Res<Json<ent_types::inscriptions_effectifs::EffectifsDto>> {
    Ok(Json(
        state
            .ent
            .effectifs_previsionnels_for_actor(s.etablissement_id, s.user_id, &s.role, &q)
            .await
            .map_err(map)?,
    ))
}

async fn prendre_instantane(
    State(state): State<AppState>,
    s: EntSession,
    Json(b): Json<ent_types::inscriptions_effectifs::EffectifsDemande>,
) -> Res<Json<ent_types::inscriptions_effectifs::EffectifsDto>> {
    Ok(Json(
        state
            .ent
            .prendre_instantane_effectifs_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
            .await
            .map_err(map)?,
    ))
}

type Recours = Vec<ent_types::inscriptions_recours::RecoursDto>;

async fn recours(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Recours>> {
    Ok(Json(
        state
            .ent
            .recours_dossier_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map)?,
    ))
}

async fn enregistrer_recours(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ent_types::inscriptions_recours::RecoursBody>,
) -> Res<Json<Recours>> {
    Ok(Json(
        state
            .ent
            .enregistrer_recours_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b)
            .await
            .map_err(map)?,
    ))
}

async fn repondre_recours(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ent_types::inscriptions_recours::ReponseRecoursBody>,
) -> Res<Json<Recours>> {
    Ok(Json(
        state
            .ent
            .repondre_recours_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b)
            .await
            .map_err(map)?,
    ))
}

async fn justification(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ent_types::inscriptions_justification::JustificationDto>> {
    Ok(Json(
        state
            .ent
            .justification_dossier_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map)?,
    ))
}

async fn frais(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ent_types::inscriptions_frais::FraisInscriptionDto>>> {
    Ok(Json(
        state
            .ent
            .frais_dossier_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map)?,
    ))
}

async fn facturer_frais(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ent_types::inscriptions_frais::FraisInscriptionBody>,
) -> Res<Json<Vec<ent_types::inscriptions_frais::FraisInscriptionDto>>> {
    Ok(Json(
        state
            .ent
            .facturer_frais_inscription_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b)
            .await
            .map_err(map)?,
    ))
}

async fn importer_affectes(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ent_types::inscriptions_import::ImportAffectesBody>,
) -> Res<Json<ent_types::inscriptions_import::ImportAffectesDto>> {
    Ok(Json(
        state
            .ent
            .importer_affectes_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b)
            .await
            .map_err(map)?,
    ))
}

type Contacts = Vec<ent_types::inscriptions_contacts::ContactInscriptionDto>;

async fn contacts(State(state): State<AppState>, s: EntSession) -> Res<Json<Contacts>> {
    Ok(Json(
        state
            .ent
            .contacts_inscription_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map)?,
    ))
}

async fn creer_contact(
    State(state): State<AppState>,
    s: EntSession,
    Json(b): Json<ent_types::inscriptions_contacts::ContactInscriptionBody>,
) -> Res<Json<Contacts>> {
    Ok(Json(
        state
            .ent
            .enregistrer_contact_inscription_for_actor(s.etablissement_id, s.user_id, &s.role, None, &b)
            .await
            .map_err(map)?,
    ))
}

async fn modifier_contact(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ent_types::inscriptions_contacts::ContactInscriptionBody>,
) -> Res<Json<Contacts>> {
    Ok(Json(
        state
            .ent
            .enregistrer_contact_inscription_for_actor(s.etablissement_id, s.user_id, &s.role, Some(id), &b)
            .await
            .map_err(map)?,
    ))
}

async fn supprimer_contact(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Contacts>> {
    Ok(Json(
        state
            .ent
            .supprimer_contact_inscription_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map)?,
    ))
}

async fn fermetures(State(state): State<AppState>, s: EntSession) -> Res<Json<Vec<FermetureDto>>> {
    Ok(Json(
        state
            .ent
            .fermetures_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map)?,
    ))
}

async fn declarer_fermeture(
    State(state): State<AppState>,
    s: EntSession,
    Json(b): Json<FermetureBody>,
) -> Res<(StatusCode, Json<FermetureDto>)> {
    let f = state
        .ent
        .declarer_fermeture_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
        .await
        .map_err(map)?;
    Ok((StatusCode::CREATED, Json(f)))
}

async fn annuler_fermeture(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    state
        .ent
        .annuler_fermeture_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn transition(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<TransitionBody>,
) -> Res<Json<DossierDto>> {
    Ok(Json(
        state
            .ent
            .transition_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b)
            .await
            .map_err(map)?,
    ))
}

async fn blocage(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<BlocageBody>,
) -> Res<Json<DossierDto>> {
    Ok(Json(
        state
            .ent
            .blocage_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b)
            .await
            .map_err(map)?,
    ))
}

async fn annuler_validation(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AnnulationValidationBody>,
) -> Res<Json<AnnulationValidationDto>> {
    Ok(Json(
        state
            .ent
            .annuler_validation_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b)
            .await
            .map_err(map)?,
    ))
}

async fn consultations_dossier(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ConsultationDossierDto>>> {
    Ok(Json(
        state
            .ent
            .consultations_dossier_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map)?,
    ))
}

async fn apercu_effacement(
    State(state): State<AppState>,
    s: EntSession,
) -> Res<Json<EffacementCandidatsDto>> {
    Ok(Json(
        state
            .ent
            .effacement_candidats_for_actor(s.etablissement_id, s.user_id, &s.role, false, &[])
            .await
            .map_err(map)?,
    ))
}

async fn effacer_candidats(
    State(state): State<AppState>,
    s: EntSession,
    Json(b): Json<EffacementCandidatsBody>,
) -> Res<Json<EffacementCandidatsDto>> {
    Ok(Json(
        state
            .ent
            .effacement_candidats_for_actor(s.etablissement_id, s.user_id, &s.role, true, &b.dossiers)
            .await
            .map_err(map)?,
    ))
}

async fn ne_pas_solliciter(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<NePasSolliciterBody>,
) -> Res<Json<NePasSolliciterDto>> {
    Ok(Json(
        state
            .ent
            .ne_pas_solliciter_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b)
            .await
            .map_err(map)?,
    ))
}

async fn deposer_demarche(
    State(state): State<AppState>,
    tenant: TenantHote,
    headers: HeaderMap,
    b: Result<Json<DemarcheBody>, JsonRejection>,
) -> Res<(StatusCode, Json<DemarcheDto>)> {
    let j = jeton(&headers)?;
    let etab = etab_jeton(&state, &tenant, &j).await?;
    let b = corps(b)?;
    let d = state.ent.deposer_demarche(etab, &j, &b).await.map_err(map)?;
    Ok((StatusCode::CREATED, Json(d)))
}

async fn demarche_famille(
    State(state): State<AppState>,
    tenant: TenantHote,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Res<Json<DemarcheDto>> {
    let j = jeton(&headers)?;
    let etab = etab_jeton(&state, &tenant, &j).await?;
    Ok(Json(
        state.ent.demarche_famille(etab, &j, id).await.map_err(map)?,
    ))
}

async fn retirer(
    State(state): State<AppState>,
    tenant: TenantHote,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Res<Json<DossierDto>> {
    let j = jeton(&headers)?;
    let etab = etab_jeton(&state, &tenant, &j).await?;
    Ok(Json(
        state
            .ent
            .retirer_candidature_famille(etab, &j, id)
            .await
            .map_err(map)?,
    ))
}

async fn desister(
    State(state): State<AppState>,
    tenant: TenantHote,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Res<Json<DossierDto>> {
    let j = jeton(&headers)?;
    let etab = etab_jeton(&state, &tenant, &j).await?;
    Ok(Json(
        state.ent.desister_famille(etab, &j, id).await.map_err(map)?,
    ))
}
