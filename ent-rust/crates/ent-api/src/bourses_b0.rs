//! Routes du lot B0 du socle 26 (bourses) : campagnes, dossiers, instruction, décision, historique.
//!
//! L'autorité est `ent-db` (`bourses_b0.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache.

use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::bourses_b0::{
    CampagneVue, CreerCampagne, DossierVue, HistoriqueDossierVue, InstruireDossier, MotiverDossier,
    OuvrirDossier,
};
use ent_db::upload::{PolitiqueFichiers, UsageFichier};
use ent_db::EntDbError;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::{attachment_response_dyn, map_db, tracer_acces};
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/bourses/campagnes", get(campagnes).post(creer_campagne))
        .route("/bourses/campagnes/{id}/cloture", post(clore_campagne))
        .route("/bourses/dossiers", get(dossiers).post(ouvrir))
        .route("/bourses/dossiers/{id}/instruction", post(instruire))
        .route("/bourses/dossiers/{id}/accord", post(accorder))
        .route("/bourses/dossiers/{id}/refus", post(refuser))
        .route("/bourses/dossiers/{id}/annulation", post(annuler))
        .route("/bourses/dossiers/{id}/historique", get(historique))
        .route("/eleves/{id}/bourses/dossiers", get(de_l_eleve))
        .route("/moi/bourses", get(mes_dossiers))
        .route(
            "/bourses/dossiers/{id}/pieces",
            get(pieces).post(joindre_piece),
        )
        .route(
            "/bourses/dossiers/{id}/pieces/depot",
            post(deposer_piece).layer(DefaultBodyLimit::max(
                PolitiqueFichiers::depuis_env().limite_corps_base64(UsageFichier::Document),
            )),
        )
        .route("/bourses/pieces/{id}/fichier", get(fichier_piece))
        .route("/bourses/pieces/{id}/retrait", post(retirer_piece))
        .route("/bourses/fonds", get(fonds).post(creer_fonds))
        .route("/bourses/fonds/{id}/plafond", post(plafond_fonds))
        .route(
            "/bourses/fonds/{id}/deliberations",
            get(deliberations_fonds).post(enregistrer_deliberation_fonds),
        )
        .route(
            "/bourses/fonds/{id}/membres",
            get(membres_fonds).post(ajouter_membre_fonds),
        )
        .route(
            "/bourses/fonds/membres/{id}/retrait",
            post(retirer_membre_fonds),
        )
        .route("/bourses/fonds/comptes", get(comptes_candidats))
        .route(
            "/bourses/fonds/{id}/consultations",
            get(consultations_fonds),
        )
        .route("/moi/commission/fonds", get(mes_fonds_commission))
        .route(
            "/moi/commission/fonds/{id}/demandes",
            get(commission_membre),
        )
        .route("/bourses/fonds/{id}/demandes", get(demandes_fonds))
        .route("/bourses/fonds/{id}/commission", get(commission_fonds))
        .route("/bourses/fonds/demandes", post(deposer_demande_fonds))
        .route(
            "/bourses/fonds/demandes/{id}/commission",
            post(passer_en_commission),
        )
        .route(
            "/bourses/fonds/demandes/{id}/accord",
            post(accorder_demande_fonds),
        )
        .route(
            "/bourses/fonds/demandes/{id}/refus",
            post(refuser_demande_fonds),
        )
        .route(
            "/bourses/fonds/demandes/{id}/annulation",
            post(annuler_demande_fonds),
        )
        .route(
            "/bourses/fonds/demandes/{id}/historique",
            get(historique_demande_fonds),
        )
        .route(
            "/bourses/dossiers/{id}/echeances",
            get(echeances).post(generer_echeances),
        )
        .route("/bourses/echeances", get(liste_echeances))
        .route("/bourses/reliquats", get(reliquats))
        .route("/bourses/reliquats/{id}/credit", post(crediter_reliquat))
        .route("/bourses/echeances/{id}/versement", post(verser_echeance))
        .route("/moi/bourses/echeances", get(mes_echeances))
        .route(
            "/bourses/aides/dispositifs",
            get(dispositifs).post(creer_dispositif),
        )
        .route(
            "/bourses/aides/dispositifs/{id}/publication",
            post(publier_dispositif),
        )
        .route(
            "/bourses/aides/dispositifs/{id}/attributions",
            get(attributions),
        )
        .route("/bourses/aides/attributions", post(attribuer_aide))
        .route(
            "/bourses/aides/attributions/{id}/annulation",
            post(annuler_aide),
        )
        .route("/bourses/quotient", post(poser_quotient))
        .route(
            "/bourses/reglage-famille",
            get(reglage_famille).put(regler_famille),
        )
        .route("/eleves/{id}/bourses/quotient", get(quotients))
        .route("/bourses/dossiers/{id}/primes", get(primes))
        .route("/bourses/primes", post(attribuer_prime))
        .route("/bourses/primes/{id}/annulation", post(annuler_prime))
        .route("/bourses/dossiers/{id}/recours", get(recours))
        .route("/bourses/recours", post(deposer_recours))
        .route("/bourses/recours/{id}/decision", post(decider_recours))
        .route("/bourses/campagnes/{id}/pilotage", get(pilotage))
        .route("/bourses/campagnes/{id}/pilotage.csv", get(pilotage_csv))
        .route("/moi/aides", get(mes_aides))
        .route("/moi/aides/fonds", get(mes_demandes_fonds))
        .route(
            "/bourses/campagnes/{id}/bareme",
            get(bareme).post(poser_bareme),
        )
        .route("/bourses/campagnes/{id}/incomplets", get(incomplets))
        .route("/bourses/campagnes/{id}/relances", post(relancer))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    r
}

fn json<T: Serialize>(r: Result<T, EntDbError>) -> Res<Json<T>> {
    r.map(Json).map_err(map_db)
}

async fn campagnes(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<CampagneVue>>> {
    json(
        st.ent
            .bourses_campagnes_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn creer_campagne(
    State(st): State<AppState>,
    s: EntSession,
    Json(c): Json<CreerCampagne>,
) -> Res<(StatusCode, Json<CampagneVue>)> {
    st.ent
        .bourses_campagne_creer_for_actor(s.etablissement_id, s.user_id, &s.role, c)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn clore_campagne(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<CampagneVue>> {
    json(
        st.ent
            .bourses_campagne_clore_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

#[derive(Debug, Deserialize)]
struct FiltreDossiers {
    campagne_id: Uuid,
    statut: Option<String>,
}

async fn dossiers(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreDossiers>,
) -> Res<Json<Vec<DossierVue>>> {
    json(
        st.ent
            .bourses_dossiers_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                f.campagne_id,
                f.statut,
            )
            .await,
    )
}

async fn ouvrir(
    State(st): State<AppState>,
    s: EntSession,
    Json(c): Json<OuvrirDossier>,
) -> Res<(StatusCode, Json<DossierVue>)> {
    st.ent
        .bourses_dossier_ouvrir_for_actor(s.etablissement_id, s.user_id, &s.role, c)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn instruire(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<InstruireDossier>,
) -> Res<Json<DossierVue>> {
    json(
        st.ent
            .bourses_dossier_instruire_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
            .await,
    )
}

async fn accorder(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<ent_db::bourses_b2b::AccorderAvecCycle>,
) -> Res<Json<DossierVue>> {
    json(
        st.ent
            .bourses_dossier_accorder_cycle_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
            .await,
    )
}

async fn refuser(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<MotiverDossier>,
) -> Res<Json<DossierVue>> {
    json(
        st.ent
            .bourses_dossier_refuser_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
            .await,
    )
}

async fn annuler(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<MotiverDossier>,
) -> Res<Json<DossierVue>> {
    json(
        st.ent
            .bourses_dossier_annuler_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
            .await,
    )
}

async fn historique(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<HistoriqueDossierVue>>> {
    json(
        st.ent
            .bourses_dossier_historique_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn de_l_eleve(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<DossierVue>>> {
    json(
        st.ent
            .bourses_dossiers_eleve_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

/// Lot B1 : la famille et l'élève majeur lisent leurs dossiers (motif codé seulement, jamais le texte libre).
async fn mes_dossiers(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<ent_db::bourses_b1::DossierFamilleVue>>> {
    json(
        st.ent
            .bourses_mes_dossiers_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

/// Lot B2 : pièces justificatives d'un dossier (liens vers les documents de l'élève).
async fn pieces(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ent_db::bourses_b2::PieceVue>>> {
    json(
        st.ent
            .bourses_pieces_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn joindre_piece(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<ent_db::bourses_b2::JoindrePiece>,
) -> Res<(StatusCode, Json<ent_db::bourses_b2::PieceVue>)> {
    st.ent
        .bourses_piece_joindre_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn deposer_piece(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<ent_db::bourses_b2::DeposerPiece>,
) -> Res<(StatusCode, Json<ent_db::bourses_b2::PieceVue>)> {
    st.ent
        .bourses_piece_deposer_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn fichier_piece(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Response> {
    let (doc, octets) = st
        .ent
        .bourses_piece_fichier_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    tracer_acces(
        &st,
        &s,
        "telechargement",
        "document",
        &format!("Téléchargement de la pièce de bourse {id}"),
    )
    .await?;
    let (nom, mime) = ent_db::nom_fichier_document(&doc);
    attachment_response_dyn(octets, &nom, &mime)
}

async fn retirer_piece(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ent_db::bourses_b2::PieceVue>> {
    json(
        st.ent
            .bourses_piece_retirer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

/// Lot B5 : fonds social et fonds des cantines (plafond annuel, commission pseudonymisée).
async fn fonds(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<ent_db::bourses_b5::FondsVue>>> {
    json(
        st.ent
            .bourses_fonds_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn creer_fonds(
    State(st): State<AppState>,
    s: EntSession,
    Json(c): Json<ent_db::bourses_b5::CreerFonds>,
) -> Res<(StatusCode, Json<ent_db::bourses_b5::FondsVue>)> {
    st.ent
        .bourses_fonds_creer_for_actor(s.etablissement_id, s.user_id, &s.role, c)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

/// Lot B4 : échéances de versement à la famille (trois trimestres, accord en mode `famille`).
async fn echeances(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ent_db::bourses_b4::EcheanceVue>>> {
    json(
        st.ent
            .bourses_echeances_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn generer_echeances(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<(StatusCode, Json<Vec<ent_db::bourses_b4::EcheanceVue>>)> {
    st.ent
        .bourses_echeances_generer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn plafond_fonds(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<ent_db::bourses_b5::AjusterPlafond>,
) -> Res<Json<ent_db::bourses_b5::FondsVue>> {
    json(
        st.ent
            .bourses_fonds_plafond_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
            .await,
    )
}

async fn deliberations_fonds(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ent_db::bourses_b5::DeliberationVue>>> {
    json(
        st.ent
            .bourses_fonds_deliberations_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

/// Délibération du conseil d'administration (fonds des cantines : exigée avant tout accord).
async fn enregistrer_deliberation_fonds(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<ent_db::bourses_b5::EnregistrerDeliberation>,
) -> Res<(StatusCode, Json<ent_db::bourses_b5::DeliberationVue>)> {
    st.ent
        .bourses_fonds_deliberation_enregistrer_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            c,
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

#[derive(Deserialize)]
struct RechercheCompte {
    q: Option<String>,
}

/// Recherche de comptes à désigner (gestion) : deux lettres au moins.
async fn comptes_candidats(
    State(st): State<AppState>,
    s: EntSession,
    Query(r): Query<RechercheCompte>,
) -> Res<Json<Vec<ent_db::bourses_b5::CompteCandidatVue>>> {
    json(
        st.ent
            .bourses_fonds_comptes_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                &r.q.unwrap_or_default(),
            )
            .await,
    )
}

async fn membres_fonds(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ent_db::bourses_b5::MembreCommissionVue>>> {
    json(
        st.ent
            .bourses_fonds_membres_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

/// Désigne un compte existant comme membre de la commission (aucun compte ni rôle créé).
async fn ajouter_membre_fonds(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<ent_db::bourses_b5::AjouterMembre>,
) -> Res<(StatusCode, Json<ent_db::bourses_b5::MembreCommissionVue>)> {
    st.ent
        .bourses_fonds_membre_ajouter_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn retirer_membre_fonds(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ent_db::bourses_b5::MembreCommissionVue>> {
    json(
        st.ent
            .bourses_fonds_membre_retirer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn consultations_fonds(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ent_db::bourses_b5::ConsultationCommissionVue>>> {
    json(
        st.ent
            .bourses_fonds_consultations_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

/// Fonds dont je suis membre de la commission (`bourses.commission_lire`, donné par l'appartenance).
async fn mes_fonds_commission(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<ent_db::bourses_b5::FondsCommissionVue>>> {
    json(
        st.ent
            .bourses_mes_fonds_commission_for_actor(s.etablissement_id, s.user_id)
            .await,
    )
}

/// Lecture pseudonymisée par un membre : journalisée, sans export, jamais mise en cache.
async fn commission_membre(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(f): Query<FiltreFonds>,
) -> Res<Json<Vec<ent_db::bourses_b5::DemandeCommissionVue>>> {
    json(
        st.ent
            .bourses_fonds_commission_membre_for_actor(s.etablissement_id, s.user_id, id, f.statut)
            .await,
    )
}

#[derive(Deserialize)]
struct FiltreFonds {
    statut: Option<String>,
}

async fn demandes_fonds(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(f): Query<FiltreFonds>,
) -> Res<Json<Vec<ent_db::bourses_b5::DemandeVue>>> {
    json(
        st.ent
            .bourses_fonds_demandes_for_actor(s.etablissement_id, s.user_id, &s.role, id, f.statut)
            .await,
    )
}

/// Vue de la commission : référence, cible et montants, **jamais l'élève**.
async fn commission_fonds(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(f): Query<FiltreFonds>,
) -> Res<Json<Vec<ent_db::bourses_b5::DemandeCommissionVue>>> {
    json(
        st.ent
            .bourses_fonds_commission_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                f.statut,
            )
            .await,
    )
}

async fn deposer_demande_fonds(
    State(st): State<AppState>,
    s: EntSession,
    Json(c): Json<ent_db::bourses_b5::DeposerDemande>,
) -> Res<(StatusCode, Json<ent_db::bourses_b5::DemandeVue>)> {
    st.ent
        .bourses_fonds_demande_deposer_for_actor(s.etablissement_id, s.user_id, &s.role, c)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn passer_en_commission(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<ent_db::bourses_b5::GesteVersion>,
) -> Res<Json<ent_db::bourses_b5::DemandeVue>> {
    json(
        st.ent
            .bourses_fonds_demande_commission_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                c,
            )
            .await,
    )
}

async fn accorder_demande_fonds(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<ent_db::bourses_b5::AccorderDemande>,
) -> Res<Json<ent_db::bourses_b5::DemandeVue>> {
    json(
        st.ent
            .bourses_fonds_demande_accorder_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
            .await,
    )
}

async fn refuser_demande_fonds(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<ent_db::bourses_b5::MotiverDemande>,
) -> Res<Json<ent_db::bourses_b5::DemandeVue>> {
    json(
        st.ent
            .bourses_fonds_demande_refuser_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
            .await,
    )
}

async fn annuler_demande_fonds(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<ent_db::bourses_b5::MotiverDemande>,
) -> Res<Json<ent_db::bourses_b5::DemandeVue>> {
    json(
        st.ent
            .bourses_fonds_demande_annuler_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
            .await,
    )
}

async fn historique_demande_fonds(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ent_db::bourses_b5::HistoriqueDemandeVue>>> {
    json(
        st.ent
            .bourses_fonds_demande_historique_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn verser_echeance(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<ent_db::bourses_b4::VerserEcheance>,
) -> Res<Json<ent_db::bourses_b4::EcheanceVue>> {
    json(
        st.ent
            .bourses_echeance_verser_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
            .await,
    )
}

#[derive(serde::Deserialize)]
struct FiltreEcheances {
    statut: Option<String>,
    trimestre: Option<i16>,
}

async fn liste_echeances(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreEcheances>,
) -> Res<Json<Vec<ent_db::bourses_b4::EcheanceVue>>> {
    json(
        st.ent
            .bourses_echeances_liste_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                f.statut,
                f.trimestre,
            )
            .await,
    )
}

#[derive(Deserialize)]
struct FiltreReliquats {
    annee: String,
}

async fn reliquats(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreReliquats>,
) -> Res<Json<Vec<ent_db::bourses_reliquat::ReliquatVue>>> {
    json(
        st.ent
            .bourses_reliquats_for_actor(s.etablissement_id, s.user_id, &s.role, &f.annee)
            .await,
    )
}

async fn crediter_reliquat(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(f): Query<FiltreReliquats>,
) -> Res<Json<Vec<ent_db::bourses_reliquat::ReliquatVue>>> {
    json(
        st.ent
            .bourses_reliquat_crediter_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                &f.annee,
                id,
            )
            .await,
    )
}

/// La famille (ou l'élève majeur) lit les versements de ses dossiers : jamais la référence du versement.
async fn mes_echeances(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<ent_db::bourses_b4::EcheanceFamilleVue>>> {
    json(
        st.ent
            .bourses_mes_echeances_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

// Lots B6, B7, B7b, B9 : aides locales, quotient familial, primes, recours, pilotage, lecture famille.
use ent_db::bourses_b6 as b6;

fn cree<T: Serialize>(r: Result<T, EntDbError>) -> Res<(StatusCode, Json<T>)> {
    r.map(|v| (StatusCode::CREATED, Json(v))).map_err(map_db)
}

async fn dispositifs(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<b6::DispositifVue>>> {
    json(
        st.ent
            .bourses_dispositifs_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn creer_dispositif(
    State(st): State<AppState>,
    s: EntSession,
    Json(c): Json<b6::CreerDispositif>,
) -> Res<(StatusCode, Json<b6::DispositifVue>)> {
    cree(
        st.ent
            .bourses_dispositif_creer_for_actor(s.etablissement_id, s.user_id, &s.role, c)
            .await,
    )
}

async fn publier_dispositif(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<b6::DispositifVue>> {
    json(
        st.ent
            .bourses_dispositif_publier_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn attributions(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<b6::AttributionVue>>> {
    json(
        st.ent
            .bourses_aide_attributions_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn attribuer_aide(
    State(st): State<AppState>,
    s: EntSession,
    Json(c): Json<b6::AttribuerAide>,
) -> Res<(StatusCode, Json<b6::AttributionVue>)> {
    cree(
        st.ent
            .bourses_aide_attribuer_for_actor(s.etablissement_id, s.user_id, &s.role, c)
            .await,
    )
}

async fn annuler_aide(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<b6::MotiverAnnulation>,
) -> Res<Json<b6::AttributionVue>> {
    json(
        st.ent
            .bourses_aide_annuler_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
            .await,
    )
}

async fn reglage_famille(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<b6::ReglageMontantsBourse>> {
    Ok(Json(
        st.ent
            .bourses_reglage_famille_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn regler_famille(
    State(st): State<AppState>,
    s: EntSession,
    Json(r): Json<b6::ReglageMontantsBourse>,
) -> Res<Json<b6::ReglageMontantsBourse>> {
    Ok(Json(
        st.ent
            .bourses_regler_famille_for_actor(s.etablissement_id, s.user_id, &s.role, r)
            .await
            .map_err(map_db)?,
    ))
}

async fn poser_quotient(
    State(st): State<AppState>,
    s: EntSession,
    Json(c): Json<b6::PoserQuotient>,
) -> Res<(StatusCode, Json<b6::QuotientVue>)> {
    cree(
        st.ent
            .bourses_quotient_poser_for_actor(s.etablissement_id, s.user_id, &s.role, c)
            .await,
    )
}

#[derive(Deserialize)]
struct FiltreAnnee {
    annee: String,
}

async fn quotients(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(f): Query<FiltreAnnee>,
) -> Res<Json<Vec<b6::QuotientVue>>> {
    json(
        st.ent
            .bourses_quotients_for_actor(s.etablissement_id, s.user_id, &s.role, id, &f.annee)
            .await,
    )
}

async fn primes(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<b6::PrimeVue>>> {
    json(
        st.ent
            .bourses_primes_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn attribuer_prime(
    State(st): State<AppState>,
    s: EntSession,
    Json(c): Json<b6::AttribuerPrime>,
) -> Res<(StatusCode, Json<b6::PrimeVue>)> {
    cree(
        st.ent
            .bourses_prime_attribuer_for_actor(s.etablissement_id, s.user_id, &s.role, c)
            .await,
    )
}

async fn annuler_prime(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<b6::MotiverAnnulation>,
) -> Res<Json<b6::PrimeVue>> {
    json(
        st.ent
            .bourses_prime_annuler_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
            .await,
    )
}

async fn recours(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<b6::RecoursVue>>> {
    json(
        st.ent
            .bourses_recours_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn deposer_recours(
    State(st): State<AppState>,
    s: EntSession,
    Json(c): Json<b6::DeposerRecours>,
) -> Res<(StatusCode, Json<b6::RecoursVue>)> {
    cree(
        st.ent
            .bourses_recours_deposer_for_actor(s.etablissement_id, s.user_id, &s.role, c)
            .await,
    )
}

async fn decider_recours(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<b6::DecisionRecours>,
) -> Res<Json<b6::RecoursVue>> {
    json(
        st.ent
            .bourses_recours_decider_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
            .await,
    )
}

async fn pilotage(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<b6::PilotageVue>> {
    json(
        st.ent
            .bourses_pilotage_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn pilotage_csv(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<impl axum::response::IntoResponse> {
    let c = st
        .ent
        .bourses_pilotage_csv_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"pilotage-bourses.csv\"".to_string(),
            ),
        ],
        c,
    ))
}

/// Demandes au fonds social et au fonds des cantines des enfants de la personne connectée.
async fn mes_demandes_fonds(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<ent_db::bourses_b5::DemandeFondsFamilleVue>>> {
    json(
        st.ent
            .bourses_mes_demandes_fonds_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

/// Primes et aides locales publiées des enfants de la personne connectée.
async fn mes_aides(State(st): State<AppState>, s: EntSession) -> Res<Json<b6::AidesFamilleVue>> {
    json(
        st.ent
            .bourses_mes_aides_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

/// Lot B2b : barème de la campagne (montant annuel et plafond indicatif par cycle et échelon).
async fn bareme(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ent_db::bourses_b2b::BaremeVue>> {
    json(
        st.ent
            .bourses_bareme_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn poser_bareme(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<ent_db::bourses_b2b::PoserBareme>,
) -> Res<Json<ent_db::bourses_b2b::BaremeVue>> {
    json(
        st.ent
            .bourses_bareme_poser_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
            .await,
    )
}

/// Dossiers en cours auxquels manque une pièce requise (jamais le contenu d'une pièce).
async fn incomplets(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ent_db::bourses_b2b::DossierIncompletVue>>> {
    json(
        st.ent
            .bourses_incomplets_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

/// Relance des responsables de dossiers incomplets ; sans corps ni en-tête JSON : tous les dossiers incomplets.
async fn relancer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    corps: Option<Json<ent_db::bourses_b2b::DemanderRelances>>,
) -> Res<Json<ent_db::bourses_b2b::BilanRelances>> {
    let c = corps.map(|Json(c)| c).unwrap_or_default();
    json(
        st.ent
            .bourses_relancer_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
            .await,
    )
}
