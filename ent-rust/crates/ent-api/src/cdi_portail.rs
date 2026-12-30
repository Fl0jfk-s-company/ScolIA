//! Routes du socle 45, lots BIB10 (portail), BIB11 (projets, commandes) et BIB13 (mes données). L'autorité est `ent-db`
//! (`cdi_portail.rs`, `cdi_projets.rs`) : aucun contrôle de rôle ici. Le cache est interdit par `cdi::routes`.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::EntDbError;
use ent_types::cdi_portail::*;
use ent_types::cdi_projets::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/cdi/portail/profil", get(profil))
        .route("/cdi/portail/reglages", axum::routing::put(regler))
        .route("/cdi/portail/notices", get(notices))
        .route(
            "/cdi/portail/selections",
            get(selections).post(creer_selection),
        )
        .route("/cdi/portail/selections/{id}", get(lire_selection))
        .route(
            "/cdi/portail/selections/{id}/notices",
            post(ajouter_document),
        )
        .route(
            "/cdi/portail/selections/{id}/notices/{notice}/retrait",
            post(retirer_document),
        )
        .route(
            "/cdi/portail/selections/{id}/publication",
            post(publier_selection),
        )
        .route(
            "/cdi/portail/selections/{id}/retrait",
            post(retirer_selection),
        )
        .route(
            "/cdi/portail/notices/{id}/avis",
            get(avis_publies).post(deposer_avis),
        )
        .route("/cdi/portail/avis/moderation", get(avis_a_moderer))
        .route("/cdi/portail/avis/{id}/moderation", post(moderer_avis))
        .route("/cdi/portail/suggestions", get(suggestions).post(suggerer))
        .route(
            "/cdi/portail/suggestions/{id}/reponse",
            post(repondre_suggestion),
        )
        .route("/cdi/moi/avis", get(mes_avis))
        .route("/cdi/moi/avis/{id}/retrait", post(supprimer_avis))
        .route("/cdi/moi/listes", get(listes).post(creer_liste))
        .route("/cdi/moi/listes/{id}/retrait", post(supprimer_liste))
        .route(
            "/cdi/moi/listes/{id}/notices/{notice}",
            post(ajouter_a_liste),
        )
        .route(
            "/cdi/moi/listes/{id}/notices/{notice}/retrait",
            post(retirer_de_liste),
        )
        .route("/cdi/moi/projets", get(mes_projets))
        .route("/cdi/moi/donnees", get(mes_donnees))
        .route("/cdi/projets", get(projets).post(creer_projet))
        .route("/cdi/projets/{id}", get(detail_projet))
        .route("/cdi/projets/{id}/cloture", post(clore_projet))
        .route("/cdi/projets/{id}/inscriptions", post(inscrire))
        .route(
            "/cdi/projets/{id}/inscriptions/{eleve}/retrait",
            post(desinscrire),
        )
        .route("/cdi/commandes", get(commandes).post(creer_commande))
        .route("/cdi/commandes/{id}", get(detail_commande))
        .route("/cdi/commandes/{id}/lignes", post(ajouter_ligne))
        .route(
            "/cdi/commandes/{id}/lignes/{ligne}/retrait",
            post(retirer_ligne),
        )
        .route("/cdi/commandes/{id}/envoi", post(envoyer_commande))
        .route("/cdi/commandes/{id}/annulation", post(annuler_commande))
        .route(
            "/cdi/commandes/lignes/{ligne}/reception",
            post(receptionner),
        )
}

fn json<T: Serialize>(r: Result<T, EntDbError>) -> Res<Json<T>> {
    r.map(Json).map_err(map_db)
}

fn vide(r: Result<(), EntDbError>) -> Res<StatusCode> {
    r.map(|()| StatusCode::NO_CONTENT).map_err(map_db)
}

async fn profil(State(st): State<AppState>, s: EntSession) -> Res<Json<ProfilPortailDto>> {
    json(
        st.ent
            .cdi_portail_profil_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn regler(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ReglagesPortailDto>,
) -> Res<Json<ReglagesPortailDto>> {
    json(
        st.ent
            .cdi_portail_regler_for_actor(s.etablissement_id, s.user_id, &s.role, b)
            .await,
    )
}

#[derive(Deserialize)]
struct Recherche {
    q: Option<String>,
}

async fn notices(
    State(st): State<AppState>,
    s: EntSession,
    Query(r): Query<Recherche>,
) -> Res<Json<Vec<NoticePortailDto>>> {
    json(
        st.ent
            .cdi_portail_notices_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                r.q.as_deref().unwrap_or(""),
            )
            .await,
    )
}

async fn selections(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<SelectionDto>>> {
    json(
        st.ent
            .cdi_selections_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn creer_selection(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<NouvelleSelectionDto>,
) -> Res<Json<SelectionDto>> {
    json(
        st.ent
            .cdi_selection_creer_for_actor(s.etablissement_id, s.user_id, &s.role, b)
            .await,
    )
}

async fn lire_selection(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<DetailSelectionDto>> {
    json(
        st.ent
            .cdi_selection_lire_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn ajouter_document(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AjouterDocumentDto>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .cdi_selection_document_ajouter_for_actor(s.etablissement_id, s.user_id, &s.role, id, b)
            .await,
    )
}

async fn retirer_document(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, notice)): Path<(Uuid, Uuid)>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .cdi_selection_document_retirer_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                notice,
            )
            .await,
    )
}

async fn publier_selection(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PublierSelectionDto>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .cdi_selection_publier_for_actor(s.etablissement_id, s.user_id, &s.role, id, b.publier)
            .await,
    )
}

async fn retirer_selection(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .cdi_selection_retirer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn avis_publies(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<AvisPublieDto>>> {
    json(
        st.ent
            .cdi_avis_publies_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn deposer_avis(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DeposerAvisDto>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .cdi_avis_deposer_for_actor(s.etablissement_id, s.user_id, &s.role, id, b)
            .await,
    )
}

async fn avis_a_moderer(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<AvisDto>>> {
    json(
        st.ent
            .cdi_avis_a_moderer_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn moderer_avis(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ModererAvisDto>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .cdi_avis_moderer_for_actor(s.etablissement_id, s.user_id, &s.role, id, b)
            .await,
    )
}

async fn suggestions(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<SuggestionDto>>> {
    json(
        st.ent
            .cdi_suggestions_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn suggerer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<NouvelleSuggestionDto>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .cdi_suggerer_for_actor(s.etablissement_id, s.user_id, &s.role, b)
            .await,
    )
}

async fn repondre_suggestion(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RepondreSuggestionDto>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .cdi_suggestion_repondre_for_actor(s.etablissement_id, s.user_id, &s.role, id, b)
            .await,
    )
}

async fn mes_avis(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<AvisDto>>> {
    json(
        st.ent
            .cdi_mes_avis_for_user(s.etablissement_id, s.user_id)
            .await,
    )
}

async fn supprimer_avis(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .cdi_avis_supprimer_for_user(s.etablissement_id, s.user_id, id)
            .await,
    )
}

async fn listes(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<ListeDto>>> {
    json(
        st.ent
            .cdi_listes_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn creer_liste(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<NouvelleListeDto>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .cdi_liste_creer_for_actor(s.etablissement_id, s.user_id, &s.role, b)
            .await,
    )
}

async fn supprimer_liste(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .cdi_liste_supprimer_for_user(s.etablissement_id, s.user_id, id)
            .await,
    )
}

async fn ajouter_a_liste(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, notice)): Path<(Uuid, Uuid)>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .cdi_liste_document_ajouter_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                notice,
            )
            .await,
    )
}

async fn retirer_de_liste(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, notice)): Path<(Uuid, Uuid)>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .cdi_liste_document_retirer_for_user(s.etablissement_id, s.user_id, id, notice)
            .await,
    )
}

async fn mes_projets(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<ProjetDto>>> {
    json(
        st.ent
            .cdi_mes_projets_for_user(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

/// Droit d'accès : le fichier JSON des données du compte de la session.
async fn mes_donnees(
    State(st): State<AppState>,
    s: EntSession,
) -> Result<impl axum::response::IntoResponse, (StatusCode, String)> {
    let d = st
        .ent
        .cdi_mes_donnees_for_user(s.etablissement_id, s.user_id)
        .await
        .map_err(map_db)?;
    Ok((
        [(
            header::CONTENT_DISPOSITION,
            "attachment; filename=\"mes-donnees-cdi.json\"",
        )],
        Json(d),
    ))
}

async fn projets(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<ProjetDto>>> {
    json(
        st.ent
            .cdi_projets_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn creer_projet(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<NouveauProjetDto>,
) -> Res<Json<ProjetDto>> {
    json(
        st.ent
            .cdi_projet_creer_for_actor(s.etablissement_id, s.user_id, &s.role, b)
            .await,
    )
}

async fn detail_projet(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<DetailProjetDto>> {
    json(
        st.ent
            .cdi_projet_detail_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn clore_projet(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .cdi_projet_clore_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn inscrire(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<InscrireElevesDto>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .cdi_projet_inscrire_for_actor(s.etablissement_id, s.user_id, &s.role, id, b)
            .await,
    )
}

async fn desinscrire(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, eleve)): Path<(Uuid, Uuid)>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .cdi_projet_desinscrire_for_actor(s.etablissement_id, s.user_id, &s.role, id, eleve)
            .await,
    )
}

async fn commandes(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<CommandeDto>>> {
    json(
        st.ent
            .cdi_commandes_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn creer_commande(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<NouvelleCommandeDto>,
) -> Res<Json<CommandeDto>> {
    json(
        st.ent
            .cdi_commande_creer_for_actor(s.etablissement_id, s.user_id, &s.role, b)
            .await,
    )
}

async fn detail_commande(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<DetailCommandeDto>> {
    json(
        st.ent
            .cdi_commande_detail_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn ajouter_ligne(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<NouvelleLigneDto>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .cdi_commande_ligne_ajouter_for_actor(s.etablissement_id, s.user_id, &s.role, id, b)
            .await,
    )
}

async fn retirer_ligne(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, ligne)): Path<(Uuid, Uuid)>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .cdi_commande_ligne_retirer_for_actor(s.etablissement_id, s.user_id, &s.role, id, ligne)
            .await,
    )
}

async fn envoyer_commande(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .cdi_commande_envoyer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn annuler_commande(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .cdi_commande_annuler_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn receptionner(
    State(st): State<AppState>,
    s: EntSession,
    Path(ligne): Path<Uuid>,
    Json(b): Json<ReceptionnerDto>,
) -> Res<Json<ReceptionDto>> {
    json(
        st.ent
            .cdi_commande_receptionner_for_actor(s.etablissement_id, s.user_id, &s.role, ligne, b)
            .await,
    )
}
