//! Routes du lot RH7 du socle 49 (paie) : santé et sécurité au travail, sans donnée médicale (R-RH6).
//!
//! L'autorité est `ent-db` (`paie_rh7.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache.

use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::Utc;
use ent_types::paie_rh7::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/rh/sst/visites", get(visites).post(demander_visite))
        .route("/rh/sst/visites/{id}/demandee", post(visite_demandee))
        .route("/rh/sst/visites/{id}/avis", post(enregistrer_avis))
        .route("/rh/sst/visites/{id}/annulation", post(annuler_visite))
        .route("/rh/sst/salaries", get(salaries_sst))
        .route(
            "/rh/sst/duerp/fichier",
            post(televerser_duerp).layer(DefaultBodyLimit::max(
                ent_db::upload::PolitiqueFichiers::depuis_env()
                    .limite_corps_base64(ent_db::upload::UsageFichier::Document),
            )),
        )
        .route("/rh/sst/duerp/{id}/fichier", get(fichier_duerp))
        .route(
            "/rh/sst/amenagements",
            get(amenagements).post(decrire_amenagement),
        )
        .route("/rh/moi/amenagements", get(mes_amenagements))
        .route("/rh/sst/accidents", get(accidents).post(declarer_accident))
        .route("/rh/sst/accidents/{id}/declaree", post(accident_declare))
        .route(
            "/rh/sst/accidents/{id}/signalement-dsn",
            post(accident_signale_dsn),
        )
        .route(
            "/rh/sst/duerp",
            get(versions_duerp).post(nouvelle_version_duerp),
        )
        .route("/rh/sst/duerp/{id}/cse", post(duerp_cse))
        .route(
            "/rh/sst/duerp/{id}/actions",
            get(actions).post(ajouter_action),
        )
        .route("/rh/sst/actions/{id}/etat", post(etat_action))
        .route("/rh/sst/epi", get(epi).post(remettre_epi))
        .route("/rh/sst/epi/{id}/restitution", post(restituer_epi))
        .route(
            "/rh/sst/affichages",
            get(affichages).post(controler_affichage),
        )
        .layer(axum::middleware::map_response(sans_cache))
}

async fn annuler_visite(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .rh_annuler_visite_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn salaries_sst(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<SalarieChoixDto>>> {
    st.ent
        .rh_sst_salaries_a(s.etablissement_id, s.user_id, &s.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn televerser_duerp(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<TeleverserDuerpBody>,
) -> Res<(StatusCode, Json<DuerpVersionDto>)> {
    use base64::Engine;
    let contenu = base64::engine::general_purpose::STANDARD
        .decode(b.fichier.contenu_base64.trim())
        .map_err(|_| {
            (
                StatusCode::BAD_REQUEST,
                "contenu_base64 invalide".to_string(),
            )
        })?;
    let fichier = ent_db::cahier::FichierDepot {
        nom: b.fichier.nom,
        mime_type: b.fichier.mime_type,
        contenu,
    };
    st.ent
        .rh_televerser_duerp_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            b.date_effet,
            fichier,
            Utc::now(),
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn fichier_duerp(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<axum::response::Response> {
    let (extension, octets) = st
        .ent
        .rh_fichier_duerp_a(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    let type_contenu = match extension.as_str() {
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        _ => "application/octet-stream",
    };
    let mut r = axum::response::Response::new(axum::body::Body::from(octets));
    let h = r.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        header::HeaderValue::from_static(type_contenu),
    );
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        header::HeaderValue::from_static("nosniff"),
    );
    let nom: String = extension
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect();
    h.insert(
        header::CONTENT_DISPOSITION,
        header::HeaderValue::from_str(&format!("attachment; filename=\"duerp.{nom}\"")).map_err(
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

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    r
}

fn aujourdhui() -> chrono::NaiveDate {
    Utc::now().date_naive()
}

#[derive(Debug, Deserialize)]
struct FiltreVisites {
    etat: Option<String>,
}

async fn visites(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreVisites>,
) -> Res<Json<Vec<VisiteDto>>> {
    st.ent
        .rh_visites_a(s.etablissement_id, s.user_id, &s.role, f.etat.as_deref())
        .await
        .map(Json)
        .map_err(map_db)
}

async fn demander_visite(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<DemanderVisiteBody>,
) -> Res<(StatusCode, Json<VisiteDto>)> {
    st.ent
        .rh_demander_visite_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn visite_demandee(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<VisiteDemandeeBody>,
) -> Res<StatusCode> {
    st.ent
        .rh_visite_demandee_a(s.etablissement_id, s.user_id, &s.role, id, &b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn enregistrer_avis(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<EnregistrerAvisBody>,
) -> Res<StatusCode> {
    st.ent
        .rh_enregistrer_avis_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &b,
            aujourdhui(),
            Utc::now(),
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct FiltreSalarie {
    salarie_id: Uuid,
}

async fn amenagements(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreSalarie>,
) -> Res<Json<Vec<AmenagementDto>>> {
    st.ent
        .rh_amenagements_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            f.salarie_id,
            aujourdhui(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn decrire_amenagement(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<DecrireAmenagementBody>,
) -> Res<(StatusCode, Json<AmenagementDto>)> {
    st.ent
        .rh_decrire_amenagement_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn mes_amenagements(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<AmenagementDto>>> {
    st.ent
        .rh_mes_amenagements_a(s.etablissement_id, s.user_id, aujourdhui())
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct FiltreAccidents {
    #[serde(default)]
    a_traiter: bool,
}

async fn accidents(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreAccidents>,
) -> Res<Json<Vec<AccidentDto>>> {
    st.ent
        .rh_accidents_a(s.etablissement_id, s.user_id, &s.role, f.a_traiter)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn declarer_accident(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<DeclarerAccidentBody>,
) -> Res<(StatusCode, Json<AccidentDto>)> {
    st.ent
        .rh_declarer_accident_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            &b,
            aujourdhui(),
            Utc::now(),
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn accident_declare(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DateActeBody>,
) -> Res<StatusCode> {
    st.ent
        .rh_accident_declare_a(s.etablissement_id, s.user_id, &s.role, id, &b, aujourdhui())
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn accident_signale_dsn(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DateActeBody>,
) -> Res<StatusCode> {
    st.ent
        .rh_accident_signale_dsn_a(s.etablissement_id, s.user_id, &s.role, id, &b, aujourdhui())
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn versions_duerp(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<DuerpVersionDto>>> {
    st.ent
        .rh_versions_duerp_a(s.etablissement_id, s.user_id, &s.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn nouvelle_version_duerp(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<NouvelleVersionDuerpBody>,
) -> Res<(StatusCode, Json<DuerpVersionDto>)> {
    st.ent
        .rh_nouvelle_version_duerp_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn duerp_cse(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DateActeBody>,
) -> Res<StatusCode> {
    st.ent
        .rh_duerp_consulte_cse_a(s.etablissement_id, s.user_id, &s.role, id, &b, aujourdhui())
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn actions(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ActionPreventionDto>>> {
    st.ent
        .rh_actions_prevention_a(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn ajouter_action(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AjouterActionBody>,
) -> Res<(StatusCode, Json<ActionPreventionDto>)> {
    st.ent
        .rh_ajouter_action_prevention_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn etat_action(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<EtatActionBody>,
) -> Res<StatusCode> {
    st.ent
        .rh_etat_action_prevention_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &b,
            aujourdhui(),
            Utc::now(),
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn epi(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreSalarie>,
) -> Res<Json<Vec<EpiDto>>> {
    st.ent
        .rh_epi_a(s.etablissement_id, s.user_id, &s.role, f.salarie_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn remettre_epi(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<RemettreEpiBody>,
) -> Res<(StatusCode, Json<EpiDto>)> {
    st.ent
        .rh_remettre_epi_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            &b,
            aujourdhui(),
            Utc::now(),
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn restituer_epi(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DateActeBody>,
) -> Res<StatusCode> {
    st.ent
        .rh_restituer_epi_a(s.etablissement_id, s.user_id, &s.role, id, &b, aujourdhui())
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn affichages(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<AffichageEtatDto>>> {
    st.ent
        .rh_affichages_a(s.etablissement_id, s.user_id, &s.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn controler_affichage(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ControlerAffichageBody>,
) -> Res<StatusCode> {
    st.ent
        .rh_controler_affichage_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            &b,
            aujourdhui(),
            Utc::now(),
        )
        .await
        .map(|()| StatusCode::CREATED)
        .map_err(map_db)
}
