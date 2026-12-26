//! Routes du lot RH16 du socle 49 (paie) : les bulletins du salarié, en lecture (« mes bulletins »).
//!
//! L'autorité est `ent-db` (`paie_rh16.rs`) : le salarié est retrouvé par sa session, jamais par le corps ; seuls les bulletins d'un
//! calcul validé sortent ; chaque ouverture du détail est journalisée. **Aucun contrôle de rôle codé en dur ici.**
//! Données de paie : **jamais mises en cache**.

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::Utc;
use ent_db::Acteur;
use ent_types::paie_rh16::{
    BulletinConsulteDto, BulletinReferenceDto, ConsultationDirectionDto, ConsulterBulletinBody,
    DefinirOppositionBody, DepotBulletinsDto, MentionsEmployeurBody, MonBulletinDto,
    MonBulletinResumeDto, OppositionBulletinDto,
};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/rh/moi/bulletins", get(mes_bulletins))
        .route("/rh/moi/bulletins/consultations", get(mes_consultations))
        .route(
            "/rh/moi/bulletins/opposition",
            get(mon_opposition).put(definir_opposition),
        )
        .route("/rh/moi/bulletins/archive", get(mon_archive))
        .route(
            "/paie/salaries/{id}/bulletins/archive",
            get(archive_du_salarie),
        )
        .route("/paie/employeurs/{id}/mentions", put(mentions_employeur))
        .route("/rh/moi/bulletins/{id}", get(mon_bulletin))
        .route("/rh/moi/bulletins/{id}/pdf", get(mon_bulletin_pdf))
        .route("/paie/salaries/{id}/bulletins", get(bulletins_du_salarie))
        .route(
            "/paie/bulletins/{id}/consultation",
            post(consulter_bulletin),
        )
        .route(
            "/paie/calculs/{id}/deposer-bulletins",
            post(deposer_bulletins),
        )
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    r
}

/// `GET /rh/moi/bulletins` : mes bulletins validés, le plus récent d'abord.
async fn mes_bulletins(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<MonBulletinResumeDto>>> {
    st.ent
        .rh_mes_bulletins_a(s.etablissement_id, s.user_id)
        .await
        .map(Json)
        .map_err(map_db)
}

/// `GET /rh/moi/bulletins/{id}` : le détail de mon bulletin (journalisé).
async fn mon_bulletin(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<MonBulletinDto>> {
    st.ent
        .rh_mon_bulletin_a(s.etablissement_id, s.user_id, id, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

/// `GET /rh/moi/bulletins/opposition` : mon choix sur le bulletin électronique.
async fn mon_opposition(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<OppositionBulletinDto>> {
    st.ent
        .rh_mon_opposition_a(s.etablissement_id, s.user_id)
        .await
        .map(Json)
        .map_err(map_db)
}

/// `PUT /rh/moi/bulletins/opposition` : poser ou lever mon opposition.
async fn definir_opposition(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<DefinirOppositionBody>,
) -> Res<Json<OppositionBulletinDto>> {
    st.ent
        .rh_definir_mon_opposition_a(s.etablissement_id, s.user_id, b.opposition, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

fn piece_jointe(
    octets: Vec<u8>,
    type_mime: &'static str,
    nom: &'static str,
) -> axum::response::Response {
    let mut r = axum::response::Response::new(axum::body::Body::from(octets));
    let h = r.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        header::HeaderValue::from_static(type_mime),
    );
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        header::HeaderValue::from_static("nosniff"),
    );
    h.insert(
        header::CONTENT_DISPOSITION,
        header::HeaderValue::from_static(nom),
    );
    r
}

const NOM_ARCHIVE: &str = "attachment; filename=\"bulletins.zip\"";

/// `GET /rh/moi/bulletins/archive` : tous mes bulletins figés, à emporter.
async fn mon_archive(State(st): State<AppState>, s: EntSession) -> Res<axum::response::Response> {
    let z = st
        .ent
        .rh_mon_archive_bulletins_a(s.etablissement_id, s.user_id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(piece_jointe(z, "application/zip", NOM_ARCHIVE))
}

/// `GET /paie/salaries/{id}/bulletins/archive` : l'archive à remettre au départ (`paie.calculer`, jamais la sienne).
async fn archive_du_salarie(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<axum::response::Response> {
    let z = st
        .ent
        .paie_archive_bulletins_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(piece_jointe(z, "application/zip", NOM_ARCHIVE))
}

/// `PUT /paie/employeurs/{id}/mentions` (`paie.calculer`) : adresse et code APE portés au bulletin.
async fn mentions_employeur(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MentionsEmployeurBody>,
) -> Res<StatusCode> {
    st.ent
        .paie_employeur_mentions_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

/// `GET /rh/moi/bulletins/{id}/pdf` : mon bulletin en PDF (RH16b), pièce jointe, jamais mise en cache, lecture journalisée.
async fn mon_bulletin_pdf(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<axum::response::Response> {
    let (nom, octets) = st
        .ent
        .rh_mon_bulletin_pdf_a(s.etablissement_id, s.user_id, id, Utc::now())
        .await
        .map_err(map_db)?;
    let mut r = axum::response::Response::new(axum::body::Body::from(octets));
    let h = r.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        header::HeaderValue::from_static("application/pdf"),
    );
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        header::HeaderValue::from_static("nosniff"),
    );
    let sur: String = nom
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect();
    h.insert(
        header::CONTENT_DISPOSITION,
        header::HeaderValue::from_str(&format!("attachment; filename=\"{sur}\"")).map_err(
            |_| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "nom de fichier".to_string(),
                )
            },
        )?,
    );
    Ok(r)
}

/// `POST /paie/calculs/{id}/deposer-bulletins` : dépose au coffre de chaque salarié son bulletin d'un calcul validé (RH16b).
/// Droit `paie.valider` contrôlé par `ent-db`. Rejouable : un bulletin déjà déposé n'est pas redéposé.
async fn deposer_bulletins(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<DepotBulletinsDto>> {
    let moteur = crate::moteur_documents::MoteurDocuments::depuis_env();
    let acteur = Acteur {
        etablissement_id: s.etablissement_id,
        user_id: s.user_id,
        role: &s.role,
    };
    st.ent
        .rh_deposer_bulletins_a(&acteur, id, &moteur.moteur())
        .await
        .map(Json)
        .map_err(map_db)
}

/// `GET /rh/moi/bulletins/consultations` : qui, parmi la direction, a consulté mes bulletins, quand et pourquoi (RH16c).
async fn mes_consultations(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<ConsultationDirectionDto>>> {
    st.ent
        .rh_consultations_de_mes_bulletins_a(s.etablissement_id, s.user_id)
        .await
        .map(Json)
        .map_err(map_db)
}

/// `GET /paie/salaries/{id}/bulletins` : les bulletins validés d'un salarié, **sans montant** (RH16c). Droit `paie.bulletins.lire`.
async fn bulletins_du_salarie(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<BulletinReferenceDto>>> {
    st.ent
        .paie_bulletins_du_salarie_a(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /paie/bulletins/{id}/consultation` : consulte un bulletin individuel sur motif obligatoire, journalisé (RH16c).
async fn consulter_bulletin(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ConsulterBulletinBody>,
) -> Res<Json<BulletinConsulteDto>> {
    st.ent
        .paie_consulter_bulletin_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &b.motif,
            Utc::now(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}
