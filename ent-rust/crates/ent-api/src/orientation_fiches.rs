//! Fiches de dialogue d'orientation (socle 23, lots B8a à B9). L'autorité est `ent-db` (`orientation_b8a.rs`,
//! `orientation_fiches.rs`) : **aucun contrôle de rôle ici**. Aucune réponse n'est mise en cache.

use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use chrono::{NaiveDate, Utc};
use ent_db::EntDbError;
use ent_types::orientation::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::tenant::{mode_tenant, ModeTenant, TenantHote};
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/orientation/dialogue/destinations",
            get(destinations).post(destination_creer),
        )
        .route(
            "/orientation/dialogue/destinations/{id}",
            post(destination_modifier),
        )
        .route(
            "/orientation/dialogue/campagnes",
            get(campagnes).post(campagne_creer),
        )
        .route("/orientation/dialogue/campagnes/{id}", get(campagne))
        .route("/orientation/dialogue/campagnes/{id}/copie", post(copier))
        .route("/orientation/dialogue/campagnes/{id}/etapes", post(etape))
        .route(
            "/orientation/dialogue/campagnes/{id}/activation",
            post(activer),
        )
        .route(
            "/orientation/dialogue/campagnes/{id}/abandon",
            post(abandonner),
        )
        .route(
            "/orientation/dialogue/campagnes/{id}/reglages",
            get(reglages).post(regler),
        )
        .route(
            "/orientation/dialogue/campagnes/{id}/questions",
            get(questions).post(question_creer),
        )
        .route(
            "/orientation/dialogue/questions/{id}",
            delete(question_supprimer),
        )
        .route(
            "/orientation/dialogue/campagnes/{id}/generation",
            post(generer),
        )
        .route("/orientation/dialogue/campagnes/{id}/envoi", post(envoyer))
        .route("/orientation/dialogue/campagnes/{id}/etat", post(passer))
        .route("/orientation/dialogue/campagnes/{id}/tableur", get(tableur))
        .route(
            "/orientation/dialogue/fiches/{id}/appel/membres",
            post(membre_ajouter),
        )
        .route(
            "/orientation/dialogue/fiches/{id}/appel/membres/{membre}",
            delete(membre_retirer),
        )
        .route(
            "/orientation/dialogue/fiches/{id}/maintien",
            post(maintien_demander),
        )
        .route(
            "/orientation/dialogue/fiches/{id}/maintien/accord",
            post(maintien_accorder),
        )
        .route(
            "/orientation/dialogue/campagnes/{id}/fiches",
            get(tableau).post(fiche_ajouter),
        )
        .route(
            "/orientation/dialogue/campagnes/{id}/avis-publication",
            post(publier),
        )
        .route(
            "/orientation/dialogue/campagnes/{id}/decisions-conformes",
            post(conformes),
        )
        .route("/orientation/dialogue/mes-fiches", get(mes_fiches))
        .route("/orientation/dialogue/fiches/{id}", get(fiche))
        .route("/orientation/dialogue/fiches/{id}/retrait", post(retirer))
        .route(
            "/orientation/dialogue/fiches/{id}/voeux",
            post(deposer).layer(DefaultBodyLimit::max(CORPS_PIECE_MAX)),
        )
        .route(
            "/orientation/dialogue/fiches/{id}/confirmation",
            post(confirmer),
        )
        .route(
            "/orientation/dialogue/fiches/{id}/resolution",
            post(resoudre),
        )
        .route(
            "/orientation/dialogue/fiches/{id}/avis-eleve",
            post(avis_eleve),
        )
        .route("/orientation/dialogue/fiches/{id}/avis", post(avis))
        .route(
            "/orientation/dialogue/fiches/{id}/entretiens",
            post(entretien),
        )
        .route("/orientation/dialogue/fiches/{id}/decision", post(decider))
        .route("/orientation/dialogue/fiches/{id}/reponse", post(repondre))
        .route("/orientation/dialogue/fiches/{id}/defi", post(defi))
        .route(
            "/orientation/dialogue/modeles",
            get(modeles).post(depuis_modele),
        )
        .route(
            "/orientation/dialogue/fiches/{id}/redoublement",
            post(redoublement).layer(DefaultBodyLimit::max(CORPS_PIECE_MAX)),
        )
        .route(
            "/orientation/dialogue/fiches/{id}/remise",
            post(remise).layer(DefaultBodyLimit::max(CORPS_PIECE_MAX)),
        )
        .route(
            "/orientation/dialogue/fiches/{id}/reponse-papier",
            post(reponse_papier).layer(DefaultBodyLimit::max(CORPS_PIECE_MAX)),
        )
        .route("/orientation/dialogue/fiches/{id}/constat", post(constat))
        .route(
            "/orientation/dialogue/fiches/{id}/appel/retrait",
            post(appel_retirer),
        )
        .route(
            "/orientation/dialogue/fiches/{id}/appel/dossier",
            post(appel_completer),
        )
        .route(
            "/orientation/dialogue/fiches/{id}/appel/etat",
            post(appel_passer),
        )
        .route(
            "/orientation/dialogue/fiches/{id}/appel/decision",
            post(appel_decider),
        )
        .route(
            "/orientation/dialogue/fiches/{id}/documents/{sorte}",
            get(document),
        )
        .route(
            "/orientation/dialogue/fiches/{id}/commission/{membre}/envoyer",
            post(membre_envoyer),
        )
        .route(
            "/orientation/dialogue/fiches/{id}/appel/pieces/{piece}/sous-pli",
            post(piece_sous_pli),
        )
        .layer(axum::middleware::map_response(sans_cache))
        // Responsable sans compte : le lien personnel tient lieu d'identité pour lire, rien d'autre.
        .route("/orientation/lien/{id}/consulter", post(lien_consulter))
        .route("/orientation/lien/{id}/code", post(lien_code))
        .route("/orientation/lien/{id}/fiche", post(lien_fiche))
        // Membre de la commission d'appel sans compte : lien nominatif et code, jusqu'à la séance + 7 jours.
        .route("/orientation/commission/{id}/consulter", post(commission_consulter))
        .route("/orientation/commission/{id}/code", post(commission_code))
        .route("/orientation/commission/{id}/dossier", post(commission_dossier))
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

#[derive(Serialize)]
struct Cree {
    id: Uuid,
}

fn cree(r: Result<Uuid, EntDbError>) -> Res<(StatusCode, Json<Cree>)> {
    r.map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

#[derive(Serialize)]
struct Nombre {
    nombre: i64,
}

fn nombre(r: Result<i64, EntDbError>) -> Res<Json<Nombre>> {
    r.map(|nombre| Json(Nombre { nombre })).map_err(map_db)
}

macro_rules! qui {
    ($s:ident) => {
        ($s.etablissement_id, $s.user_id, &$s.role)
    };
}

#[derive(Deserialize)]
struct Archivees {
    #[serde(default)]
    archivees: bool,
}

async fn destinations(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<Archivees>,
) -> Res<Json<Vec<DestinationDto>>> {
    let (e, a, r) = qui!(s);
    json(st.ent.lister_destinations_a(e, a, r, q.archivees).await)
}

async fn destination_creer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<DestinationSaisieDto>,
) -> Res<Json<DestinationDto>> {
    let (e, a, r) = qui!(s);
    json(st.ent.creer_destination_a(e, a, r, &b, Utc::now()).await)
}

async fn destination_modifier(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DestinationMajDto>,
) -> Res<StatusCode> {
    let (e, a, r) = qui!(s);
    vide(
        st.ent
            .modifier_destination_a(e, a, r, id, &b, Utc::now())
            .await,
    )
}

#[derive(Deserialize)]
struct Annee {
    annee_id: Option<Uuid>,
}

async fn campagnes(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<Annee>,
) -> Res<Json<Vec<CampagneDto>>> {
    let (e, a, r) = qui!(s);
    json(st.ent.lister_campagnes_a(e, a, r, q.annee_id).await)
}

async fn campagne_creer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<CampagneSaisieDto>,
) -> Res<Json<CampagneDto>> {
    let (e, a, r) = qui!(s);
    json(st.ent.creer_campagne_a(e, a, r, &b, Utc::now()).await)
}

async fn campagne(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<CampagneDto>> {
    let (e, a, r) = qui!(s);
    json(st.ent.voir_campagne_a(e, a, r, id).await)
}

async fn copier(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<CampagneCopieDto>,
) -> Res<Json<CampagneDto>> {
    let (e, a, r) = qui!(s);
    json(st.ent.copier_campagne_a(e, a, r, id, &b, Utc::now()).await)
}

async fn etape(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<EtapeSaisieDto>,
) -> Res<Json<CampagneDto>> {
    let (e, a, r) = qui!(s);
    json(st.ent.ajuster_etape_a(e, a, r, id, &b, Utc::now()).await)
}

async fn activer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    let (e, a, r) = qui!(s);
    vide(
        st.ent
            .activer_campagne_a(e, a, r, id, Utc::now())
            .await
            .map(|_| ()),
    )
}

async fn abandonner(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    let (e, a, r) = qui!(s);
    vide(
        st.ent
            .abandonner_campagne_a(e, a, r, id, Utc::now())
            .await
            .map(|_| ()),
    )
}

async fn reglages(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ReglagesCampagneDto>> {
    let (e, a, r) = qui!(s);
    json(
        st.ent
            .orientation_campagne_reglages_for_actor(e, a, r, id)
            .await,
    )
}

async fn regler(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ReglagesCampagneDto>,
) -> Res<StatusCode> {
    let (e, a, r) = qui!(s);
    vide(
        st.ent
            .orientation_campagne_regler_for_actor(e, a, r, id, b)
            .await,
    )
}

async fn questions(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<QuestionDto>>> {
    let (e, a, r) = qui!(s);
    json(st.ent.orientation_questions_for_actor(e, a, r, id).await)
}

async fn question_creer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<QuestionSaisieDto>,
) -> Res<(StatusCode, Json<Cree>)> {
    let (e, a, r) = qui!(s);
    cree(
        st.ent
            .orientation_question_creer_for_actor(e, a, r, id, b)
            .await,
    )
}

async fn question_supprimer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    let (e, a, r) = qui!(s);
    vide(
        st.ent
            .orientation_question_supprimer_for_actor(e, a, r, id)
            .await,
    )
}

async fn generer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<GenerationDto>> {
    let (e, a, r) = qui!(s);
    json(
        st.ent
            .orientation_fiches_generer_for_actor(e, a, r, id)
            .await,
    )
}

#[derive(Deserialize, Default)]
struct Envoi {
    #[serde(default)]
    fiches: Option<Vec<Uuid>>,
    #[serde(default)]
    tous: bool,
}

async fn envoyer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Envoi>,
) -> Res<Json<EnvoiDto>> {
    let (e, a, r) = qui!(s);
    json(
        st.ent
            .orientation_envoyer_for_actor(e, a, r, id, b.fiches, b.tous, Utc::now())
            .await,
    )
}

#[derive(Deserialize)]
struct Geste {
    geste: String,
}

async fn passer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Geste>,
) -> Res<StatusCode> {
    let (e, a, r) = qui!(s);
    vide(
        st.ent
            .orientation_campagne_passer_for_actor(e, a, r, id, &b.geste, Utc::now())
            .await,
    )
}

async fn tableau(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<FicheLigneDto>>> {
    let (e, a, r) = qui!(s);
    json(
        st.ent
            .orientation_tableau_for_actor(e, a, r, id, Utc::now())
            .await,
    )
}

#[derive(Deserialize)]
struct Eleve {
    eleve_id: Uuid,
}

async fn fiche_ajouter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Eleve>,
) -> Res<(StatusCode, Json<Cree>)> {
    let (e, a, r) = qui!(s);
    cree(
        st.ent
            .orientation_fiche_ajouter_for_actor(e, a, r, id, b.eleve_id)
            .await,
    )
}

#[derive(Deserialize)]
struct Publication {
    moment: String,
    #[serde(default)]
    fiche_id: Option<Uuid>,
}

async fn publier(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Publication>,
) -> Res<Json<Nombre>> {
    let (e, a, r) = qui!(s);
    let maintenant = Utc::now();
    let publiees = st
        .ent
        .orientation_avis_publier_sans_courriers(e, a, r, id, b.fiche_id, &b.moment, maintenant)
        .await;
    nombre(publiees.map(|fiches| {
        let n = fiches.len() as i64;
        let ent = st.ent.clone();
        st.lancer_tache(async move {
            ent.orientation_courriers_avis(e, &fiches, a, maintenant)
                .await;
        });
        n
    }))
}

async fn conformes(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Nombre>> {
    let (e, a, r) = qui!(s);
    nombre(
        st.ent
            .orientation_decider_conformes_for_actor(e, a, r, id, Utc::now())
            .await,
    )
}

async fn mes_fiches(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<MaFicheDto>>> {
    let (e, a, r) = qui!(s);
    json(
        st.ent
            .orientation_mes_fiches_for_actor(e, a, r, Utc::now())
            .await,
    )
}

async fn fiche(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<FicheDto>> {
    let (e, a, r) = qui!(s);
    json(
        st.ent
            .orientation_dialogue_fiche_for_actor(e, a, r, id, Utc::now())
            .await,
    )
}

#[derive(Deserialize)]
struct Motif {
    motif: String,
}

async fn retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Motif>,
) -> Res<StatusCode> {
    let (e, a, r) = qui!(s);
    vide(
        st.ent
            .orientation_fiche_retirer_for_actor(e, a, r, id, b.motif)
            .await,
    )
}

async fn deposer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DepotSaisieDto>,
) -> Res<(StatusCode, Json<Cree>)> {
    let (e, a, r) = qui!(s);
    cree(
        st.ent
            .orientation_deposer_for_actor(e, a, r, id, b, Utc::now())
            .await,
    )
}

#[derive(Deserialize)]
struct Accord {
    accord: bool,
    #[serde(default)]
    motif: Option<String>,
}

async fn confirmer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Accord>,
) -> Res<StatusCode> {
    let (e, a, r) = qui!(s);
    vide(
        st.ent
            .orientation_confirmer_for_actor(e, a, r, id, b.accord, b.motif, Utc::now())
            .await,
    )
}

#[derive(Deserialize)]
struct Resolution {
    resolution: String,
    motif: String,
}

async fn resoudre(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Resolution>,
) -> Res<StatusCode> {
    let (e, a, r) = qui!(s);
    vide(
        st.ent
            .orientation_resoudre_for_actor(e, a, r, id, &b.resolution, b.motif, Utc::now())
            .await,
    )
}

#[derive(Deserialize)]
struct Texte {
    texte: String,
}

async fn avis_eleve(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Texte>,
) -> Res<StatusCode> {
    let (e, a, r) = qui!(s);
    vide(
        st.ent
            .orientation_dialogue_avis_eleve_for_actor(e, a, r, id, b.texte)
            .await,
    )
}

#[derive(Deserialize)]
struct Avis {
    moment: String,
    avis: Vec<AvisSaisieDto>,
}

async fn avis(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Avis>,
) -> Res<StatusCode> {
    let (e, a, r) = qui!(s);
    vide(
        st.ent
            .orientation_avis_preparer_for_actor(e, a, r, id, &b.moment, b.avis)
            .await,
    )
}

async fn entretien(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<EntretienSaisieDto>,
) -> Res<StatusCode> {
    let (e, a, r) = qui!(s);
    vide(
        st.ent
            .orientation_entretien_tracer_for_actor(e, a, r, id, b)
            .await,
    )
}

#[derive(Deserialize)]
struct Decision {
    destination_id: Uuid,
    #[serde(default)]
    motivation: Option<String>,
    #[serde(default)]
    motif_avenant: Option<String>,
}

async fn decider(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Decision>,
) -> Res<(StatusCode, Json<Cree>)> {
    let (e, a, r) = qui!(s);
    cree(
        st.ent
            .orientation_decider_for_actor(
                e,
                a,
                r,
                id,
                b.destination_id,
                b.motivation,
                b.motif_avenant,
                Utc::now(),
            )
            .await,
    )
}

#[derive(Deserialize)]
struct Reponse {
    accepte: bool,
    #[serde(default)]
    motif: Option<String>,
    #[serde(default)]
    preuve: Option<PreuvePasskeyDto>,
}

async fn repondre(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Reponse>,
) -> Res<StatusCode> {
    let (e, a, r) = qui!(s);
    vide(
        st.ent
            .orientation_repondre_decision_for_actor(
                e,
                a,
                r,
                id,
                b.accepte,
                b.motif,
                b.preuve,
                Utc::now(),
            )
            .await,
    )
}

/// Un PDF de 10 Mo, encodé en base64, et le reste du formulaire.
const CORPS_PIECE_MAX: usize = 15 * 1024 * 1024;

async fn remise(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RemiseSaisieDto>,
) -> Res<StatusCode> {
    let (e, a, r) = qui!(s);
    vide(
        st.ent
            .orientation_remise_main_propre_for_actor(e, a, r, id, b, Utc::now())
            .await,
    )
}

async fn reponse_papier(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ReponsePapierDto>,
) -> Res<StatusCode> {
    let (e, a, r) = qui!(s);
    vide(
        st.ent
            .orientation_reponse_papier_for_actor(e, a, r, id, b, Utc::now())
            .await,
    )
}

#[derive(Deserialize)]
struct Constat {
    motif: String,
}

async fn constat(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Constat>,
) -> Res<StatusCode> {
    let (e, a, r) = qui!(s);
    vide(
        st.ent
            .orientation_constater_for_actor(e, a, r, id, b.motif, Utc::now())
            .await,
    )
}

#[derive(Deserialize)]
struct Retrait {
    #[serde(default)]
    preuve: Option<PreuvePasskeyDto>,
}

async fn defi(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DefiSaisieDto>,
) -> Res<Json<DefiOrientationDto>> {
    let (e, a, r) = qui!(s);
    st.ent
        .orientation_defi_decision_for_actor(e, a, r, id, &b.geste)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn modeles(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<ModeleCampagneDto>>> {
    let _ = s;
    Ok(Json(st.ent.orientation_modeles()))
}

async fn depuis_modele(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ModeleSaisieDto>,
) -> Res<Json<CampagneDto>> {
    let (e, a, r) = qui!(s);
    st.ent
        .orientation_campagne_depuis_modele_for_actor(e, a, r, &b, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

async fn redoublement(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RedoublementSaisieDto>,
) -> Res<StatusCode> {
    let (e, a, r) = qui!(s);
    vide(
        st.ent
            .orientation_redoublement_for_actor(e, a, r, id, b)
            .await,
    )
}

async fn appel_retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Retrait>,
) -> Res<StatusCode> {
    let (e, a, r) = qui!(s);
    vide(
        st.ent
            .orientation_appel_retirer_for_actor(e, a, r, id, b.preuve, Utc::now())
            .await,
    )
}

#[derive(Deserialize)]
struct Dossier {
    #[serde(default)]
    commission: Option<String>,
    #[serde(default)]
    commission_le: Option<NaiveDate>,
    #[serde(default)]
    piece_attendue: Option<String>,
    #[serde(default)]
    piece_recue: Option<Uuid>,
}

async fn appel_completer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Dossier>,
) -> Res<StatusCode> {
    let (e, a, r) = qui!(s);
    vide(
        st.ent
            .orientation_appel_completer_for_actor(
                e,
                a,
                r,
                id,
                b.commission,
                b.commission_le,
                b.piece_attendue,
                b.piece_recue,
                Utc::now(),
            )
            .await,
    )
}

async fn appel_passer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Geste>,
) -> Res<StatusCode> {
    let (e, a, r) = qui!(s);
    vide(
        st.ent
            .orientation_appel_passer_for_actor(e, a, r, id, &b.geste, Utc::now())
            .await,
    )
}

#[derive(Deserialize)]
struct Jugement {
    /// Présent : la commission réforme vers cette destination ; absent : elle maintient.
    #[serde(default)]
    destination_id: Option<Uuid>,
    #[serde(default)]
    observations: Option<String>,
}

async fn appel_decider(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Jugement>,
) -> Res<StatusCode> {
    let (e, a, r) = qui!(s);
    vide(
        st.ent
            .orientation_appel_decider_for_actor(
                e,
                a,
                r,
                id,
                b.destination_id,
                b.observations,
                Utc::now(),
            )
            .await,
    )
}

async fn membre_ajouter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MembreSaisieDto>,
) -> Res<StatusCode> {
    let (e, a, r) = qui!(s);
    vide(
        st.ent
            .orientation_commission_ajouter_for_actor(e, a, r, id, b, Utc::now())
            .await,
    )
}

async fn membre_retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, membre)): Path<(Uuid, Uuid)>,
) -> Res<StatusCode> {
    let (e, a, r) = qui!(s);
    vide(
        st.ent
            .orientation_commission_retirer_for_actor(e, a, r, id, membre)
            .await,
    )
}

async fn maintien_demander(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    let (e, a, r) = qui!(s);
    vide(
        st.ent
            .orientation_maintien_demander_for_actor(e, a, r, id, Utc::now())
            .await,
    )
}

async fn maintien_accorder(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    let (e, a, r) = qui!(s);
    vide(
        st.ent
            .orientation_maintien_accorder_for_actor(e, a, r, id, Utc::now())
            .await,
    )
}

async fn tableur(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<impl IntoResponse> {
    let (e, a, r) = qui!(s);
    let csv = st
        .ent
        .orientation_export_csv_for_actor(e, a, r, id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"fiches-orientation.csv\"".to_string(),
            ),
        ],
        csv,
    ))
}

async fn document(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, sorte)): Path<(Uuid, String)>,
) -> Res<impl IntoResponse> {
    let (e, a, r) = qui!(s);
    let (nom, octets) = st
        .ent
        .orientation_pdf_for_actor(e, a, r, id, &sorte, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/pdf".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{nom}\""),
            ),
        ],
        octets,
    ))
}

// ───────────────────────────── Lien personnel, sans compte : lecture seule ─────────────────────────────

fn lien_invalide() -> (StatusCode, String) {
    (StatusCode::BAD_REQUEST, "lien invalide ou expiré".into())
}

/// Établissement du lien : celui de l'adresse ; à défaut (mode souple), celui du lien.
async fn etab_lien(st: &AppState, tenant: &TenantHote, id: Uuid) -> Res<Uuid> {
    if let Some(e) = tenant.etablissement_id {
        return Ok(e);
    }
    if mode_tenant() == ModeTenant::Strict {
        return Err(lien_invalide());
    }
    st.ent
        .etablissement_du_lien_orientation(id)
        .await
        .map_err(map_db)?
        .ok_or_else(lien_invalide)
}

async fn lien_consulter(
    State(st): State<AppState>,
    tenant: TenantHote,
    Path(id): Path<Uuid>,
    Json(b): Json<JetonLienBody>,
) -> Res<impl IntoResponse> {
    let e = etab_lien(&st, &tenant, id).await?;
    let v = st
        .ent
        .orientation_lien_consulter(e, id, &b.jeton, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(v)))
}

async fn lien_code(
    State(st): State<AppState>,
    tenant: TenantHote,
    Path(id): Path<Uuid>,
    Json(b): Json<JetonLienBody>,
) -> Res<StatusCode> {
    let e = etab_lien(&st, &tenant, id).await?;
    st.ent
        .orientation_lien_code(e, id, &b.jeton, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn lien_fiche(
    State(st): State<AppState>,
    tenant: TenantHote,
    Path(id): Path<Uuid>,
    Json(b): Json<CodeLienBody>,
) -> Res<impl IntoResponse> {
    let e = etab_lien(&st, &tenant, id).await?;
    let v = st
        .ent
        .orientation_lien_fiche(e, id, &b.jeton, &b.code, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(v)))
}

async fn membre_envoyer(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, membre)): Path<(Uuid, Uuid)>,
) -> Res<StatusCode> {
    let (e, a, r) = qui!(s);
    vide(
        st.ent
            .orientation_commission_envoyer_for_actor(e, a, r, id, membre, Utc::now())
            .await,
    )
}

#[derive(Deserialize)]
struct SousPli {
    sous_pli: bool,
}

async fn piece_sous_pli(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, piece)): Path<(Uuid, Uuid)>,
    Json(b): Json<SousPli>,
) -> Res<StatusCode> {
    let (e, a, r) = qui!(s);
    vide(
        st.ent
            .orientation_appel_piece_sous_pli_for_actor(e, a, r, id, piece, b.sous_pli)
            .await,
    )
}

/// Établissement du membre : celui de l'adresse ; à défaut (mode souple), celui de sa fiche de commission.
async fn etab_commission(st: &AppState, tenant: &TenantHote, id: Uuid) -> Res<Uuid> {
    if let Some(e) = tenant.etablissement_id {
        return Ok(e);
    }
    if mode_tenant() == ModeTenant::Strict {
        return Err(lien_invalide());
    }
    st.ent
        .etablissement_du_membre_commission(id)
        .await
        .map_err(map_db)?
        .ok_or_else(lien_invalide)
}

async fn commission_consulter(
    State(st): State<AppState>,
    tenant: TenantHote,
    Path(id): Path<Uuid>,
    Json(b): Json<JetonLienBody>,
) -> Res<impl IntoResponse> {
    let e = etab_commission(&st, &tenant, id).await?;
    let v = st
        .ent
        .orientation_commission_consulter(e, id, &b.jeton, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(v)))
}

async fn commission_code(
    State(st): State<AppState>,
    tenant: TenantHote,
    Path(id): Path<Uuid>,
    Json(b): Json<JetonLienBody>,
) -> Res<StatusCode> {
    let e = etab_commission(&st, &tenant, id).await?;
    st.ent
        .orientation_commission_code(e, id, &b.jeton, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn commission_dossier(
    State(st): State<AppState>,
    tenant: TenantHote,
    Path(id): Path<Uuid>,
    Json(b): Json<CodeLienBody>,
) -> Res<impl IntoResponse> {
    let e = etab_commission(&st, &tenant, id).await?;
    let (nom, octets) = st
        .ent
        .orientation_commission_dossier(e, id, &b.jeton, &b.code, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((
        [
            (header::CACHE_CONTROL, "no-store".to_string()),
            (header::CONTENT_TYPE, "application/pdf".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{nom}\""),
            ),
        ],
        octets,
    ))
}
