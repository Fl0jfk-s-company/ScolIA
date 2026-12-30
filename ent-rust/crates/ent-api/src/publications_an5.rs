//! Socle 17, lot AN5 : images des publications. Droits, accords d'image et masquage sont jugés par `ent-db` à
//! chaque appel ; ces routes ne font que traduire HTTP ↔ service. Aucune image n'a d'adresse publique.

use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use ent_db::publications_an5::{AjoutImage, ImagePublication, SignalementImage, SignalementOuvert};
use ent_db::upload::{PolitiqueFichiers, UsageFichier};
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    let limite = DefaultBodyLimit::max(
        PolitiqueFichiers::depuis_env().limite_corps_base64(UsageFichier::Photo),
    );
    Router::new()
        .route(
            "/publications/{id}/images",
            get(lister).post(ajouter).layer(limite),
        )
        .route(
            "/publications/{id}/images/{image}",
            get(octets).delete(supprimer),
        )
        .route("/publications/{id}/images/{image}/signaler", post(signaler))
        .route(
            "/publications/{id}/images/{image}/auteurs",
            post(declarer_auteurs),
        )
        .route("/publications/signalements", get(signalements))
        .route("/publications/signalements/{id}/traiter", post(traiter))
}

#[derive(Deserialize)]
struct AjoutBody {
    content_type: String,
    contenu_base64: String,
    texte_alternatif: String,
    #[serde(default)]
    aucune_personne: bool,
    #[serde(default)]
    eleves: Vec<Uuid>,
}

#[derive(Deserialize)]
struct AuteursBody {
    eleves: Vec<Uuid>,
}

async fn declarer_auteurs(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, image)): Path<(Uuid, Uuid)>,
    Json(b): Json<AuteursBody>,
) -> Res<StatusCode> {
    s.ent
        .pub_image_declarer_auteurs_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            image,
            b.eleves,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct TraiterBody {
    maintenir: bool,
}

async fn lister(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ImagePublication>>> {
    s.ent
        .pub_images_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn ajouter(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AjoutBody>,
) -> Res<Json<ImagePublication>> {
    let octets = base64::engine::general_purpose::STANDARD
        .decode(b.contenu_base64.trim())
        .map_err(|_| {
            (
                StatusCode::BAD_REQUEST,
                "contenu_base64 invalide".to_string(),
            )
        })?;
    let a = AjoutImage {
        content_type: b.content_type,
        octets,
        texte_alternatif: b.texte_alternatif,
        aucune_personne: b.aucune_personne,
        eleves: b.eleves,
    };
    s.ent
        .pub_image_ajouter_for_actor(se.etablissement_id, se.user_id, &se.role, id, a)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn octets(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, image)): Path<(Uuid, Uuid)>,
) -> Res<axum::response::Response> {
    let (mime, contenu) = s
        .ent
        .pub_image_octets_for_actor(se.etablissement_id, se.user_id, &se.role, id, image)
        .await
        .map_err(map_db)?;
    let mut r = axum::response::Response::new(axum::body::Body::from(contenu));
    let h = r.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&mime)
            .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "type".to_string()))?,
    );
    // Jamais mise en cache : un retrait d'accord doit valoir au prochain affichage.
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        "content-security-policy",
        HeaderValue::from_static("default-src 'none'; sandbox"),
    );
    Ok(r)
}

async fn supprimer(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, image)): Path<(Uuid, Uuid)>,
) -> Res<StatusCode> {
    s.ent
        .pub_image_supprimer_for_actor(se.etablissement_id, se.user_id, &se.role, id, image)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn signaler(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, image)): Path<(Uuid, Uuid)>,
    Json(b): Json<SignalementImage>,
) -> Res<StatusCode> {
    s.ent
        .pub_image_signaler_for_actor(se.etablissement_id, se.user_id, &se.role, id, image, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn signalements(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<Vec<SignalementOuvert>>> {
    s.ent
        .pub_signalements_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn traiter(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<TraiterBody>,
) -> Res<StatusCode> {
    s.ent
        .pub_signalement_traiter_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            b.maintenir,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}
