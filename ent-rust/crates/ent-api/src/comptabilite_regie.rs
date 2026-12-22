//! Routes `/comptabilite/regies/*` du socle 48, lot CG4b (suite) : régie d'avances.
//!
//! Aucune règle ici : droits (`regie.gerer`, `regie.depenser`, `comptabilite.lire`), régisseur désigné, plafonds, délai de justificatif,
//! séparation des tâches et cloisonnement par établissement sont dans `ent-db`. Types JSON : `ent_types::comptabilite_regie`. La photo du
//! justificatif arrive en base64 ; son type réel est décidé par le serveur (signature binaire), jamais par le client.

use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use chrono::Utc;
use ent_db::cahier::FichierDepot;
use ent_db::upload::{PolitiqueFichiers, UsageFichier};
use ent_types::comptabilite_regie::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    // La photo du justificatif arrive en base64 dans le corps : la limite par défaut (2 Mo) la refuserait.
    let limite = DefaultBodyLimit::max(
        PolitiqueFichiers::depuis_env().limite_corps_base64(UsageFichier::Document),
    );
    Router::new()
        .route("/comptabilite/regies", get(regies).post(creer))
        .route("/comptabilite/regies/relances", post(relancer))
        .route("/comptabilite/regies/depenses", get(depenses))
        .route(
            "/comptabilite/regies/depenses/{id}/justificatif",
            post(deposer_justificatif).layer(limite),
        )
        .route(
            "/comptabilite/regies/depenses/{id}/justificatif/lien",
            get(lien_justificatif),
        )
        .route(
            "/comptabilite/regies/depenses/{id}/valider",
            post(valider_depense),
        )
        .route(
            "/comptabilite/regies/depenses/{id}/refuser",
            post(refuser_depense),
        )
        .route(
            "/comptabilite/regies/depenses/{id}/regulariser",
            post(regulariser_depense),
        )
        .route(
            "/comptabilite/regies/depenses/{id}/annuler",
            post(annuler_depense),
        )
        .route("/comptabilite/regies/{id}", get(regie).put(modifier))
        .route("/comptabilite/regies/{id}/mouvements", get(mouvements))
        .route("/comptabilite/regies/{id}/avance", post(consentir_avance))
        .route(
            "/comptabilite/regies/{id}/reconstitution",
            post(reconstituer),
        )
        .route("/comptabilite/regies/{id}/restitution", post(restituer))
        .route("/comptabilite/regies/{id}/clore", post(clore))
        .route(
            "/comptabilite/regies/{id}/depenses",
            post(saisir_depense).layer(limite),
        )
}

fn decoder(f: FichierRegieBody) -> Result<FichierDepot, (StatusCode, String)> {
    let contenu = base64::engine::general_purpose::STANDARD
        .decode(f.contenu_base64.trim())
        .map_err(|_| {
            (
                StatusCode::BAD_REQUEST,
                "contenu_base64 invalide".to_string(),
            )
        })?;
    Ok(FichierDepot {
        nom: f.nom,
        mime_type: f.mime_type,
        contenu,
    })
}

async fn regies(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<RegieDto>>> {
    Ok(Json(
        st.ent
            .cg_regies_a(s.etablissement_id, s.user_id, &s.role, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn regie(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<RegieDto>> {
    Ok(Json(
        st.ent
            .cg_regie_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn creer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<CreerRegieBody>,
) -> Res<(StatusCode, Json<RegieDto>)> {
    let d = st
        .ent
        .cg_creer_regie_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(d)))
}

async fn modifier(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ModifierRegieBody>,
) -> Res<Json<RegieDto>> {
    Ok(Json(
        st.ent
            .cg_modifier_regie_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn mouvements(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<MouvementRegieDto>>> {
    Ok(Json(
        st.ent
            .cg_regie_mouvements_a(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map_db)?,
    ))
}

async fn consentir_avance(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MouvementBody>,
) -> Res<(StatusCode, Json<MouvementRegieDto>)> {
    let d = st
        .ent
        .cg_regie_consentir_avance_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(d)))
}

async fn reconstituer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MouvementBody>,
) -> Res<(StatusCode, Json<MouvementRegieDto>)> {
    let d = st
        .ent
        .cg_regie_reconstituer_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(d)))
}

async fn restituer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MouvementBody>,
) -> Res<(StatusCode, Json<MouvementRegieDto>)> {
    let d = st
        .ent
        .cg_regie_restituer_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(d)))
}

async fn clore(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MotifBody>,
) -> Res<Json<RegieDto>> {
    Ok(Json(
        st.ent
            .cg_clore_regie_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn depenses(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreDepensesRegie>,
) -> Res<Json<Vec<DepenseRegieDto>>> {
    Ok(Json(
        st.ent
            .cg_depenses_regie_a(s.etablissement_id, s.user_id, &s.role, &f, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn saisir_depense(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(mut b): Json<SaisirDepenseBody>,
) -> Res<(StatusCode, Json<DepenseRegieDto>)> {
    let fichier = b.fichier.take().map(decoder).transpose()?;
    let d = st
        .ent
        .cg_saisir_depense_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &b,
            fichier,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(d)))
}

async fn deposer_justificatif(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DeposerJustificatifBody>,
) -> Res<Json<DepenseRegieDto>> {
    let f = decoder(b.fichier)?;
    Ok(Json(
        st.ent
            .cg_deposer_justificatif_regie_a(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                f,
                Utc::now(),
            )
            .await
            .map_err(map_db)?,
    ))
}

async fn lien_justificatif(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<LienJustificatifRegieDto>> {
    Ok(Json(
        st.ent
            .cg_lien_justificatif_regie_a(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map_db)?,
    ))
}

async fn valider_depense(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ValiderDepenseBody>,
) -> Res<Json<DepenseRegieDto>> {
    Ok(Json(
        st.ent
            .cg_valider_depense_regie_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn refuser_depense(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MotifBody>,
) -> Res<Json<DepenseRegieDto>> {
    Ok(Json(
        st.ent
            .cg_refuser_depense_regie_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn regulariser_depense(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MotifBody>,
) -> Res<Json<DepenseRegieDto>> {
    Ok(Json(
        st.ent
            .cg_regulariser_depense_regie_a(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                &b,
                Utc::now(),
            )
            .await
            .map_err(map_db)?,
    ))
}

async fn annuler_depense(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MotifBody>,
) -> Res<Json<DepenseRegieDto>> {
    Ok(Json(
        st.ent
            .cg_annuler_depense_regie_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn relancer(State(st): State<AppState>, s: EntSession) -> Res<Json<RelancesRegieDto>> {
    Ok(Json(
        st.ent
            .cg_relancer_retards_regie_a(s.etablissement_id, s.user_id, &s.role, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}
