//! Routes `/comptabilite/pieces/*` du socle 48, lots CG20 (pièces entrantes) et CG21 réduit (lecture par règles, validation humaine).
//!
//! Aucune règle ici : droits (`factures_fournisseurs.*`, D-017), antivirus, désarmement, doublon par empreinte, quarantaine, lecture,
//! contrôles et validation sont dans `ent-db`. Le fichier n'est **jamais** servi directement : `GET …/{id}/lien` émet un lien pré-signé
//! court vers la copie d'affichage désarmée. Le dépôt porte le fichier en base64 ; la taille est bornée par la politique de fichiers.

use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use chrono::Utc;
use ent_types::comptabilite_achats::FactureDetailDto;
use ent_types::comptabilite_pieces::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    let up = ent_db::upload::PolitiqueFichiers::depuis_env();
    let corps =
        DefaultBodyLimit::max(up.limite_corps_base64(ent_db::upload::UsageFichier::Document));
    // Un message complet (pièces comprises) en base64, puis en JSON.
    let courriel = DefaultBodyLimit::max(
        ent_db::voyages_courrier_repo::MESSAGE_OCTETS_MAX / 3 * 4 + 64 * 1024,
    );
    Router::new()
        .route(
            "/comptabilite/pieces",
            get(liste).post(deposer).layer(corps),
        )
        .route("/comptabilite/pieces/exactitude", get(exactitude))
        .route("/comptabilite/pieces/{id}", get(detail))
        .route("/comptabilite/pieces/{id}/lien", get(lien))
        .route("/comptabilite/pieces/{id}/relire", post(relire))
        .route("/comptabilite/pieces/{id}/valider", post(valider))
        .route("/comptabilite/pieces/{id}/classer", post(classer))
        .route("/comptabilite/pieces/{id}/rejeter", post(rejeter))
        .route("/comptabilite/reception", get(reglage).put(regler))
        .route(
            "/comptabilite/reception/expediteurs",
            get(expediteurs).post(ajouter_expediteur),
        )
        .route(
            "/comptabilite/reception/expediteurs/{id}/retirer",
            post(retirer_expediteur),
        )
        .route("/comptabilite/reception/courriels", get(courriels))
        .route(
            "/comptabilite/reception/courriels/simuler",
            post(simuler).layer(courriel),
        )
        .route(
            "/comptabilite/reception/courriels/{id}/accepter",
            post(accepter),
        )
        .route(
            "/comptabilite/reception/courriels/{id}/rejeter",
            post(rejeter_courriel),
        )
}

async fn liste(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltrePieces>,
) -> Res<Json<Vec<PieceEntranteDto>>> {
    Ok(Json(
        st.ent
            .cg_pieces_a(s.etablissement_id, s.user_id, &s.role, &f)
            .await
            .map_err(map_db)?,
    ))
}

async fn deposer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<DeposerPieceBody>,
) -> Res<(StatusCode, Json<PieceEntranteDto>)> {
    let octets = base64::engine::general_purpose::STANDARD
        .decode(b.contenu_base64.trim())
        .map_err(|_| {
            (
                StatusCode::BAD_REQUEST,
                "contenu_base64 invalide".to_string(),
            )
        })?;
    let p = st
        .ent
        .cg_deposer_piece_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            &b.nom,
            octets,
            b.canal.as_deref(),
            b.type_piece.as_deref(),
            b.fournisseur_id,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(p)))
}

async fn exactitude(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<ExactitudeFournisseurDto>>> {
    Ok(Json(
        st.ent
            .cg_exactitude_a(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn detail(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<PieceDetailDto>> {
    Ok(Json(
        st.ent
            .cg_piece_a(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map_db)?,
    ))
}

async fn lien(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<LienAffichageDto>> {
    Ok(Json(
        st.ent
            .cg_lien_piece_a(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map_db)?,
    ))
}

async fn relire(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RelirePieceBody>,
) -> Res<Json<PieceDetailDto>> {
    Ok(Json(
        st.ent
            .cg_relire_piece_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn valider(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ValiderPieceBody>,
) -> Res<Json<FactureDetailDto>> {
    Ok(Json(
        st.ent
            .cg_valider_piece_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn classer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ClasserPieceBody>,
) -> Res<Json<PieceEntranteDto>> {
    Ok(Json(
        st.ent
            .cg_classer_piece_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn rejeter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RejeterPieceBody>,
) -> Res<Json<PieceEntranteDto>> {
    Ok(Json(
        st.ent
            .cg_rejeter_piece_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn reglage(State(st): State<AppState>, s: EntSession) -> Res<Json<ReglageReception>> {
    Ok(Json(
        st.ent
            .cg_reglage_reception_a(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn regler(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ReglageReception>,
) -> Res<Json<ReglageReception>> {
    Ok(Json(
        st.ent
            .cg_regler_reception_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn expediteurs(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<ExpediteurDto>>> {
    Ok(Json(
        st.ent
            .cg_expediteurs_a(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn ajouter_expediteur(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<AjouterExpediteurBody>,
) -> Res<Json<Vec<ExpediteurDto>>> {
    Ok(Json(
        st.ent
            .cg_ajouter_expediteur_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn retirer_expediteur(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ExpediteurDto>>> {
    Ok(Json(
        st.ent
            .cg_retirer_expediteur_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn courriels(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<CourrielRecuDto>>> {
    Ok(Json(
        st.ent
            .cg_courriels_a(s.etablissement_id, s.user_id, &s.role, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn simuler(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<SimulerCourrielBody>,
) -> Res<(StatusCode, Json<CourrielRecuDto>)> {
    let decoder = |v: &str| {
        base64::engine::general_purpose::STANDARD
            .decode(v.trim())
            .map_err(|_| {
                (
                    StatusCode::BAD_REQUEST,
                    "contenu base64 invalide".to_string(),
                )
            })
    };
    let octets = match (&b.eml_base64, &b.expediteur) {
        (Some(eml), None) => decoder(eml)?,
        (None, Some(expediteur)) => {
            let contenu = b.contenu_base64.as_deref().map(decoder).transpose()?;
            let piece = contenu
                .as_deref()
                .map(|c| (b.nom_piece.as_deref().unwrap_or("facture"), c));
            ent_db::message_courriel_simule(
                expediteur,
                b.objet.as_deref().unwrap_or(""),
                piece,
                Uuid::new_v4(),
            )
            .map_err(map_db)?
        }
        _ => {
            return Err((
                StatusCode::BAD_REQUEST,
                "fournir un message (.eml) ou un expéditeur".to_string(),
            ))
        }
    };
    let r = st
        .ent
        .cg_recevoir_courriel_a(s.etablissement_id, s.user_id, &s.role, &octets, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(r)))
}

async fn accepter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AccepterCourrielBody>,
) -> Res<Json<CourrielRecuDto>> {
    Ok(Json(
        st.ent
            .cg_accepter_courriel_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn rejeter_courriel(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RejeterCourrielBody>,
) -> Res<Json<CourrielRecuDto>> {
    Ok(Json(
        st.ent
            .cg_rejeter_courriel_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}
