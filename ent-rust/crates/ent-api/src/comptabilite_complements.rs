//! Routes des compléments du socle 48 : demandes partagées et import (CG3a), contrôles des fournisseurs (CG5), paiements et devises
//! (CG7), analytique (CG11) et dossier des procédures (CG16b). Aucune règle ici : le serveur métier décide.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{NaiveDate, Utc};
use ent_types::comptabilite_complements::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/comptabilite/achats/demandes/contributeurs-possibles",
            get(contributeurs_possibles),
        )
        .route("/comptabilite/achats/demandes/{id}/partage", get(partage))
        .route(
            "/comptabilite/achats/demandes/{id}/contributeurs",
            post(ajouter_contributeur),
        )
        .route(
            "/comptabilite/achats/demandes/{id}/contributeurs/{user}/retirer",
            post(retirer_contributeur),
        )
        .route(
            "/comptabilite/achats/demandes/{id}/lignes",
            post(ajouter_ligne),
        )
        .route(
            "/comptabilite/achats/demandes/{id}/lignes/{ligne}/retirer",
            post(retirer_ligne),
        )
        .route(
            "/comptabilite/achats/demandes/{id}/importer",
            post(importer),
        )
        .route("/comptabilite/controles/collisions", get(collisions))
        .route(
            "/comptabilite/controles/collisions/{fournisseur}/lever",
            post(lever_collision),
        )
        .route(
            "/comptabilite/controles/interets",
            get(interets).post(declarer_interet),
        )
        .route(
            "/comptabilite/controles/interets/{id}/clore",
            post(clore_interet),
        )
        .route(
            "/comptabilite/controles/interets/commandes",
            get(commandes_signalees),
        )
        .route(
            "/comptabilite/controles/suppleance",
            get(suppleance).put(definir_suppleance),
        )
        .route(
            "/comptabilite/controles/ibans-a-attester",
            get(ibans_a_attester),
        )
        .route(
            "/comptabilite/controles/ibans-a-attester/{banque}",
            post(attester_iban),
        )
        .route(
            "/comptabilite/paiements/reglage",
            get(reglage).put(modifier_reglage),
        )
        .route(
            "/comptabilite/paiements/revue",
            get(revue).post(signer_revue),
        )
        .route(
            "/comptabilite/devises",
            get(objets_devise).post(saisir_devise),
        )
        .route(
            "/comptabilite/analytique/regles",
            get(regles).post(creer_regle),
        )
        .route(
            "/comptabilite/analytique/regles/{id}/desactiver",
            post(desactiver_regle),
        )
        .route(
            "/comptabilite/analytique/emploi-contributions/{exercice}",
            get(emploi),
        )
        .route("/comptabilite/dossier-procedures", get(dossiers))
        .route("/comptabilite/dossier-procedures/{id}", get(dossier))
        .route(
            "/comptabilite/exercices/{id}/dossier-procedures",
            post(generer_dossier),
        )
}

macro_rules! svc {
    ($st:ident, $s:ident, $f:ident $(, $a:expr)*) => {
        Ok(Json($st.ent.$f($s.etablissement_id, $s.user_id, &$s.role $(, $a)*).await.map_err(map_db)?))
    };
}

async fn contributeurs_possibles(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<PersonneDto>>> {
    svc!(st, s, cg_contributeurs_possibles_a)
}
async fn partage(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<PartageDemandeDto>> {
    svc!(st, s, cg_partage_demande_a, id)
}
async fn ajouter_contributeur(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AjouterContributeurBody>,
) -> Res<Json<PartageDemandeDto>> {
    svc!(st, s, cg_ajouter_contributeur_a, id, &b, Utc::now())
}
async fn retirer_contributeur(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, user)): Path<(Uuid, Uuid)>,
) -> Res<Json<PartageDemandeDto>> {
    svc!(st, s, cg_retirer_contributeur_a, id, user, Utc::now())
}
async fn ajouter_ligne(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AjouterLigneDemandeBody>,
) -> Res<Json<PartageDemandeDto>> {
    svc!(st, s, cg_ajouter_ligne_partagee_a, id, &b, Utc::now())
}
async fn retirer_ligne(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, ligne)): Path<(Uuid, Uuid)>,
) -> Res<Json<PartageDemandeDto>> {
    svc!(st, s, cg_retirer_ligne_partagee_a, id, ligne, Utc::now())
}
async fn importer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ImporterLignesBody>,
) -> Res<Json<ImportLignesDto>> {
    svc!(st, s, cg_importer_lignes_a, id, &b, Utc::now())
}
async fn collisions(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<CollisionIbanDto>>> {
    svc!(st, s, cg_collisions_iban_a)
}
async fn lever_collision(
    State(st): State<AppState>,
    s: EntSession,
    Path(f): Path<Uuid>,
    Json(b): Json<LeverCollisionBody>,
) -> Res<Json<Vec<CollisionIbanDto>>> {
    svc!(st, s, cg_lever_collision_a, f, &b, Utc::now())
}
async fn interets(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<InteretDto>>> {
    svc!(st, s, cg_interets_a)
}
async fn declarer_interet(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<DeclarerInteretBody>,
) -> Res<Json<Vec<InteretDto>>> {
    svc!(st, s, cg_declarer_interet_a, &b, Utc::now())
}
async fn clore_interet(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ClorerInteretBody>,
) -> Res<Json<Vec<InteretDto>>> {
    svc!(st, s, cg_clore_interet_a, id, b.fin, Utc::now())
}
async fn commandes_signalees(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<CommandeSignaleeDto>>> {
    svc!(st, s, cg_commandes_signalees_a)
}
async fn suppleance(State(st): State<AppState>, s: EntSession) -> Res<Json<SuppleanceDto>> {
    svc!(st, s, cg_suppleance_a)
}
async fn definir_suppleance(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<DefinirSuppleanceBody>,
) -> Res<Json<SuppleanceDto>> {
    svc!(st, s, cg_definir_suppleance_a, &b, Utc::now())
}
async fn ibans_a_attester(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<IbanAAttesterDto>>> {
    svc!(st, s, cg_ibans_a_attester_a)
}
async fn attester_iban(
    State(st): State<AppState>,
    s: EntSession,
    Path(banque): Path<Uuid>,
    Json(b): Json<AttesterIbanBody>,
) -> Res<StatusCode> {
    st.ent
        .cg_attester_iban_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            banque,
            &b,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn reglage(State(st): State<AppState>, s: EntSession) -> Res<Json<PaiementReglageDto>> {
    svc!(st, s, cg_paiement_reglage_a)
}
async fn modifier_reglage(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ModifierPaiementReglageBody>,
) -> Res<Json<PaiementReglageDto>> {
    svc!(st, s, cg_modifier_paiement_reglage_a, &b, Utc::now())
}
#[derive(serde::Deserialize)]
struct Mois {
    mois: NaiveDate,
}
async fn revue(
    State(st): State<AppState>,
    s: EntSession,
    Query(m): Query<Mois>,
) -> Res<Json<RevueMensuelleDto>> {
    svc!(st, s, cg_revue_mensuelle_a, m.mois)
}
async fn signer_revue(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<SignerRevueBody>,
) -> Res<Json<RevueMensuelleDto>> {
    svc!(st, s, cg_signer_revue_a, &b, Utc::now())
}
async fn objets_devise(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<ObjetDeviseDto>>> {
    svc!(st, s, cg_objets_devise_a)
}
async fn saisir_devise(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<SaisirDeviseBody>,
) -> Res<Json<ObjetDeviseDto>> {
    svc!(st, s, cg_saisir_devise_a, &b, Utc::now())
}
async fn regles(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<RegleAnalytiqueDto>>> {
    svc!(st, s, cg_regles_analytiques_a)
}
async fn creer_regle(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<CreerRegleAnalytiqueBody>,
) -> Res<Json<Vec<RegleAnalytiqueDto>>> {
    svc!(st, s, cg_creer_regle_analytique_a, &b, Utc::now())
}
async fn desactiver_regle(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<RegleAnalytiqueDto>>> {
    svc!(st, s, cg_desactiver_regle_analytique_a, id, Utc::now())
}
async fn emploi(
    State(st): State<AppState>,
    s: EntSession,
    Path(exercice): Path<Uuid>,
) -> Res<Json<EmploiContributionsDto>> {
    svc!(st, s, cg_emploi_contributions_a, exercice)
}
async fn dossiers(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<DossierProceduresDto>>> {
    svc!(st, s, cg_dossiers_procedures_a)
}
async fn dossier(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<DossierProceduresContenuDto>> {
    svc!(st, s, cg_dossier_procedures_a, id)
}
async fn generer_dossier(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<DossierProceduresDto>> {
    svc!(st, s, cg_generer_dossier_a, id, Utc::now())
}
