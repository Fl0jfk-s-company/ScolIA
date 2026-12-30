//! Routes des compléments du socle 36 (`ent-db/src/suivi_compl.rs` et `suivi_social_compl.rs`).
//!
//! L'autorité est `ent-db`. **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache ; les fichiers
//! sortent en pièce à télécharger.

use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use chrono::NaiveDate;
use ent_db::suivi_compl::{
    ContactAse, FichierSuivi, MesureConnue, MesureSaisie, ModeleIp, NoteHeritee, PerimetreFuite,
    Requisition, ResponsableAcces,
};
use ent_db::suivi_social_compl::{AideNature, SuiviSocial};
use ent_db::{AssuranceSession, EntDbError};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    let up = ent_db::upload::PolitiqueFichiers::depuis_env();
    let corps =
        DefaultBodyLimit::max(up.limite_corps_base64(ent_db::upload::UsageFichier::Document));
    Router::new()
        .route(
            "/suivi/protection/dossiers/{id}/pieces-fichier",
            post(piece_deposer).layer(corps),
        )
        .route(
            "/suivi/protection/dossiers/{id}/pieces/{objet}",
            get(piece_lire),
        )
        .route(
            "/suivi/protection/dossiers/{id}/exemplaire.pdf",
            get(exemplaire),
        )
        .route(
            "/suivi/protection/transmissions/{id}/accuse-fichier",
            post(accuse_fichier).layer(corps),
        )
        .route(
            "/suivi/protection/modeles/{nature}",
            get(modele).post(modele_charger),
        )
        .route(
            "/suivi/protection/mesures",
            get(mesures).post(mesure_saisir),
        )
        .route("/suivi/protection/mesures/{id}/fin", post(mesure_clore))
        .route("/suivi/contacts-ase/{id}", get(contacts))
        .route(
            "/suivi/preoccupations/{id}/captures",
            get(captures).post(capture_joindre).layer(corps),
        )
        .route(
            "/suivi/preoccupations/{id}/captures/{objet}",
            get(capture_lire),
        )
        .route("/suivi/rdv/{id}/billet-sortie", post(billet))
        .route("/suivi/psy/heritage", get(heritage).post(heritage_decider))
        .route(
            "/suivi/requisitions",
            get(requisitions).post(requisition_inscrire),
        )
        .route(
            "/suivi/requisitions/{id}/reponse",
            post(requisition_repondre),
        )
        .route("/suivi/fuite/{id}", get(fuite))
        .route("/suivi/acces-majeur/responsables", get(responsables))
        .route("/suivi/social", get(social))
        .route("/suivi/social/entretiens", post(entretien))
        .route("/suivi/social/accompagnements", post(accompagnement))
        .route(
            "/suivi/social/accompagnements/{id}/demarches",
            post(demarche),
        )
        .route("/suivi/social/accompagnements/{id}/cloture", post(clore))
        .route("/suivi/aides-nature", post(aide_accorder))
        .route("/suivi/aides-nature/a-servir", get(aides_a_servir))
        .route("/suivi/aides-nature/{id}/remise", post(aide_remettre))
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

fn vide(r: Result<(), EntDbError>) -> Res<StatusCode> {
    r.map(|()| StatusCode::NO_CONTENT).map_err(map_db)
}

#[derive(Debug, Serialize)]
struct Cree {
    id: Uuid,
}

fn cree(r: Result<Uuid, EntDbError>) -> Res<(StatusCode, Json<Cree>)> {
    r.map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

fn telechargement(r: Result<FichierSuivi, EntDbError>) -> Res<axum::response::Response> {
    let f = r.map_err(map_db)?;
    Ok((
        [
            (header::CONTENT_TYPE, f.mime),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{}\"", f.nom),
            ),
        ],
        f.contenu,
    )
        .into_response())
}

#[derive(Debug, Deserialize)]
struct Fichier {
    nom: String,
    contenu_base64: String,
}

fn octets(f: &Fichier) -> Res<Vec<u8>> {
    base64::engine::general_purpose::STANDARD
        .decode(f.contenu_base64.trim())
        .map_err(|_| {
            (
                StatusCode::BAD_REQUEST,
                "contenu_base64 invalide".to_string(),
            )
        })
}

async fn piece_deposer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(f): Json<Fichier>,
) -> Res<StatusCode> {
    let o = octets(&f)?;
    vide(
        st.ent
            .ip_piece_deposer(s.etablissement_id, s.user_id, &s.role, id, &f.nom, o)
            .await,
    )
}

async fn piece_lire(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, objet)): Path<(Uuid, Uuid)>,
) -> Res<axum::response::Response> {
    telechargement(
        st.ent
            .ip_piece_lire(s.etablissement_id, s.user_id, &s.role, id, objet)
            .await,
    )
}

async fn exemplaire(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<axum::response::Response> {
    telechargement(
        st.ent
            .ip_exemplaire_pdf(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn accuse_fichier(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(f): Json<Fichier>,
) -> Res<StatusCode> {
    let o = octets(&f)?;
    vide(
        st.ent
            .ip_accuse_fichier(s.etablissement_id, s.user_id, &s.role, id, &f.nom, o)
            .await,
    )
}

#[derive(Debug, Deserialize)]
struct NouveauModele {
    libelle: String,
    texte: String,
}

async fn modele(
    State(st): State<AppState>,
    s: EntSession,
    Path(nature): Path<String>,
) -> Res<Json<Option<ModeleIp>>> {
    json(
        st.ent
            .ip_modele_courant(s.etablissement_id, s.user_id, &s.role, &nature)
            .await,
    )
}

async fn modele_charger(
    State(st): State<AppState>,
    s: EntSession,
    Path(nature): Path<String>,
    Json(m): Json<NouveauModele>,
) -> Res<StatusCode> {
    st.ent
        .ip_modele_charger(
            s.etablissement_id,
            s.user_id,
            &s.role,
            &nature,
            &m.libelle,
            &m.texte,
        )
        .await
        .map(|_| StatusCode::CREATED)
        .map_err(map_db)
}

async fn mesures(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<MesureConnue>>> {
    json(
        st.ent
            .mesures_connues(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn mesure_saisir(
    State(st): State<AppState>,
    s: EntSession,
    Json(m): Json<MesureSaisie>,
) -> Res<(StatusCode, Json<Cree>)> {
    cree(
        st.ent
            .mesure_connue_saisir(s.etablissement_id, s.user_id, &s.role, &m)
            .await,
    )
}

async fn mesure_clore(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .mesure_connue_clore(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn contacts(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ContactAse>>> {
    json(
        st.ent
            .contacts_ase(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn captures(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<Uuid>>> {
    json(
        st.ent
            .preoccupation_captures(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn capture_joindre(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(f): Json<Fichier>,
) -> Res<StatusCode> {
    let o = octets(&f)?;
    vide(
        st.ent
            .preoccupation_capture_joindre(s.etablissement_id, s.user_id, &s.role, id, &f.nom, o)
            .await,
    )
}

async fn capture_lire(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, objet)): Path<(Uuid, Uuid)>,
) -> Res<axum::response::Response> {
    telechargement(
        st.ent
            .preoccupation_capture_lire(s.etablissement_id, s.user_id, &s.role, id, objet)
            .await,
    )
}

async fn billet(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .rdv_billet_sortie(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn heritage(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<NoteHeritee>>> {
    json(
        st.ent
            .heritage_notes(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

#[derive(Debug, Deserialize)]
struct Sort {
    source: String,
    source_id: Uuid,
    detruire: bool,
}

async fn heritage_decider(
    State(st): State<AppState>,
    s: EntSession,
    Json(d): Json<Sort>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .heritage_decider(
                s.etablissement_id,
                s.user_id,
                &s.role,
                &d.source,
                d.source_id,
                d.detruire,
            )
            .await,
    )
}

#[derive(Debug, Deserialize)]
struct NouvelleRequisition {
    eleve_id: Uuid,
    reference: String,
    autorite: String,
    recue_le: NaiveDate,
}

#[derive(Debug, Deserialize)]
struct Moyen {
    moyen: String,
}

async fn requisitions(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<Requisition>>> {
    json(
        st.ent
            .requisitions(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn requisition_inscrire(
    State(st): State<AppState>,
    s: EntSession,
    Json(r): Json<NouvelleRequisition>,
) -> Res<(StatusCode, Json<Cree>)> {
    cree(
        st.ent
            .requisition_inscrire(
                s.etablissement_id,
                s.user_id,
                &s.role,
                r.eleve_id,
                &r.reference,
                &r.autorite,
                r.recue_le,
            )
            .await,
    )
}

async fn requisition_repondre(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(m): Json<Moyen>,
) -> Res<StatusCode> {
    let passkey = s.assurance == AssuranceSession::Passkey;
    vide(
        st.ent
            .requisition_repondre(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                &m.moyen,
                s.session_id,
                passkey,
            )
            .await,
    )
}

#[derive(Debug, Deserialize)]
struct Periode {
    du: NaiveDate,
    au: NaiveDate,
}

async fn fuite(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(p): Query<Periode>,
) -> Res<Json<PerimetreFuite>> {
    json(
        st.ent
            .fuite_perimetre(s.etablissement_id, s.user_id, &s.role, id, p.du, p.au)
            .await,
    )
}

async fn responsables(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<ResponsableAcces>>> {
    json(
        st.ent
            .acces_majeur_responsables(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn social(State(st): State<AppState>, s: EntSession) -> Res<Json<SuiviSocial>> {
    json(
        st.ent
            .social_suivi(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

#[derive(Debug, Deserialize)]
struct Entretien {
    eleve_id: Uuid,
    le: NaiveDate,
    duree_minutes: i32,
    nature_code: String,
}

#[derive(Debug, Deserialize)]
struct PourEleve {
    eleve_id: Uuid,
}

#[derive(Debug, Deserialize)]
struct Code {
    code: String,
}

async fn entretien(
    State(st): State<AppState>,
    s: EntSession,
    Json(e): Json<Entretien>,
) -> Res<(StatusCode, Json<Cree>)> {
    cree(
        st.ent
            .social_entretien_saisir(
                s.etablissement_id,
                s.user_id,
                &s.role,
                e.eleve_id,
                e.le,
                e.duree_minutes,
                &e.nature_code,
            )
            .await,
    )
}

async fn accompagnement(
    State(st): State<AppState>,
    s: EntSession,
    Json(e): Json<PourEleve>,
) -> Res<(StatusCode, Json<Cree>)> {
    cree(
        st.ent
            .social_accompagnement_ouvrir(s.etablissement_id, s.user_id, &s.role, e.eleve_id)
            .await,
    )
}

async fn demarche(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<Code>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .social_demarche_noter(s.etablissement_id, s.user_id, &s.role, id, &c.code)
            .await,
    )
}

async fn clore(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<Code>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .social_accompagnement_clore(s.etablissement_id, s.user_id, &s.role, id, &c.code)
            .await,
    )
}

#[derive(Debug, Deserialize)]
struct NouvelleAide {
    eleve_id: Uuid,
    nature_code: String,
    quantite: i32,
    du: NaiveDate,
    au: NaiveDate,
}

#[derive(Debug, Deserialize)]
struct Quantite {
    quantite: i32,
}

async fn aide_accorder(
    State(st): State<AppState>,
    s: EntSession,
    Json(a): Json<NouvelleAide>,
) -> Res<(StatusCode, Json<Cree>)> {
    cree(
        st.ent
            .aide_nature_accorder(
                s.etablissement_id,
                s.user_id,
                &s.role,
                a.eleve_id,
                &a.nature_code,
                a.quantite,
                a.du,
                a.au,
            )
            .await,
    )
}

async fn aides_a_servir(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<AideNature>>> {
    json(
        st.ent
            .aides_nature_a_servir(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn aide_remettre(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(q): Json<Quantite>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .aide_nature_remettre(s.etablissement_id, s.user_id, &s.role, id, q.quantite)
            .await,
    )
}
