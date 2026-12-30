//! Routes du socle 42, lots V11 (pièces du bilan pédagogique) et V13 (prestataires partagés avec la comptabilité, socle 48).
//!
//! Aucune règle ici : droits, états, droit à l'image, cloisonnement et journal sont dans `ent-db` (`voyages_bilan_pieces.rs`,
//! `voyages_tiers.rs`). Aucune route n'accepte une adresse de destinataire ; rien n'est envoyé. Les factures fournisseurs ne passent
//! pas ici (argent, socle 48).

use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use ent_db::voyages_bilan_pieces::{BilanPieceSaisie, BilanPieces, TAILLE_MAX};
use ent_db::voyages_tiers::{CommandePrestataireVue, TiersVue};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::referentiel::acteur;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    // Une pièce de 8 Mio en base64, plus l'enveloppe JSON.
    let limite = DefaultBodyLimit::max(TAILLE_MAX.div_ceil(3) * 4 + 64 * 1024);
    Router::new()
        // V11 : pièces du bilan pédagogique
        .route(
            "/voyages/{id}/bilan/pieces",
            get(pieces).post(piece_deposer).layer(limite),
        )
        .route("/voyages/{id}/bilan/pieces/{pid}", get(piece_lire))
        .route(
            "/voyages/{id}/bilan/pieces/{pid}/retirer",
            post(piece_retirer),
        )
        // V13 : lien prestataire de voyage / fournisseur de la comptabilité
        .route("/voyages/prestataires/{pid}/tiers", get(tiers))
        .route(
            "/voyages/prestataires/{pid}/tiers/rattacher",
            post(rattacher),
        )
        .route(
            "/voyages/prestataires/{pid}/tiers/creer-fournisseur",
            post(creer_fournisseur),
        )
        .route("/voyages/prestataires/{pid}/tiers/detacher", post(detacher))
        .route(
            "/voyages/prestataires/{pid}/commandes",
            get(commandes_prestataire),
        )
        .route(
            "/comptabilite/fournisseurs/{id}/commandes-voyages",
            get(commandes_fournisseur),
        )
        .route(
            "/comptabilite/fournisseurs/{id}/prestataire-voyages",
            get(prestataire_du_fournisseur),
        )
}

// ───────────────────────── V11 ─────────────────────────

async fn pieces(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<BilanPieces>> {
    Ok(Json(
        s.ent
            .voyage_bilan_pieces(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Deserialize)]
struct PieceBody {
    nom: String,
    contenu_base64: String,
    /// `eleve_id` des élèves visibles sur une image ; vide avec `aucun_eleve_identifiable` pour un PDF ou une image sans élève.
    #[serde(default)]
    eleves: Vec<Uuid>,
    #[serde(default)]
    aucun_eleve_identifiable: bool,
}

async fn piece_deposer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PieceBody>,
) -> Res<(StatusCode, Json<BilanPieces>)> {
    let contenu = base64::engine::general_purpose::STANDARD
        .decode(b.contenu_base64.trim())
        .map_err(|_| {
            (
                StatusCode::BAD_REQUEST,
                "contenu_base64 invalide".to_string(),
            )
        })?;
    let v = s
        .ent
        .voyage_bilan_piece_deposer(
            &acteur(&session),
            id,
            BilanPieceSaisie {
                nom: b.nom,
                mime: None,
                contenu,
                eleves: b.eleves,
                aucun_eleve_identifiable: b.aucun_eleve_identifiable,
            },
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(v)))
}

async fn piece_retirer(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, pid)): Path<(Uuid, Uuid)>,
) -> Res<Json<BilanPieces>> {
    Ok(Json(
        s.ent
            .voyage_bilan_piece_retirer(&acteur(&session), id, pid)
            .await
            .map_err(map_db)?,
    ))
}

async fn piece_lire(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, pid)): Path<(Uuid, Uuid)>,
) -> Res<axum::response::Response> {
    let (nom, mime, octets) = s
        .ent
        .voyage_bilan_piece_lire(&acteur(&session), id, pid)
        .await
        .map_err(map_db)?;
    crate::routes::attachment_response_dyn(octets, &nom, &mime)
}

// ───────────────────────── V13 ─────────────────────────

async fn tiers(
    State(s): State<AppState>,
    session: EntSession,
    Path(pid): Path<Uuid>,
) -> Res<Json<TiersVue>> {
    Ok(Json(
        s.ent
            .voyage_prestataire_tiers(&acteur(&session), pid)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Deserialize)]
struct RattacherBody {
    fournisseur_id: Uuid,
}

async fn rattacher(
    State(s): State<AppState>,
    session: EntSession,
    Path(pid): Path<Uuid>,
    Json(b): Json<RattacherBody>,
) -> Res<Json<TiersVue>> {
    Ok(Json(
        s.ent
            .voyage_prestataire_rattacher(&acteur(&session), pid, b.fournisseur_id)
            .await
            .map_err(map_db)?,
    ))
}

async fn creer_fournisseur(
    State(s): State<AppState>,
    session: EntSession,
    Path(pid): Path<Uuid>,
) -> Res<(StatusCode, Json<TiersVue>)> {
    let v = s
        .ent
        .voyage_prestataire_fournisseur_creer(&acteur(&session), pid)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(v)))
}

async fn detacher(
    State(s): State<AppState>,
    session: EntSession,
    Path(pid): Path<Uuid>,
) -> Res<Json<TiersVue>> {
    Ok(Json(
        s.ent
            .voyage_prestataire_detacher(&acteur(&session), pid)
            .await
            .map_err(map_db)?,
    ))
}

async fn commandes_prestataire(
    State(s): State<AppState>,
    session: EntSession,
    Path(pid): Path<Uuid>,
) -> Res<Json<Vec<CommandePrestataireVue>>> {
    Ok(Json(
        s.ent
            .voyage_prestataire_commandes(&acteur(&session), pid)
            .await
            .map_err(map_db)?,
    ))
}

async fn commandes_fournisseur(
    State(s): State<AppState>,
    session: EntSession,
    Path(fid): Path<Uuid>,
) -> Res<Json<Vec<CommandePrestataireVue>>> {
    Ok(Json(
        s.ent
            .cg_fournisseur_commandes_voyages_a(
                session.etablissement_id,
                session.user_id,
                &session.role,
                fid,
            )
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Serialize)]
struct PrestataireLie {
    prestataire_id: Uuid,
    raison_sociale: String,
}

async fn prestataire_du_fournisseur(
    State(s): State<AppState>,
    session: EntSession,
    Path(fid): Path<Uuid>,
) -> Res<Json<Option<PrestataireLie>>> {
    let r = s
        .ent
        .cg_fournisseur_prestataire_voyages_a(
            session.etablissement_id,
            session.user_id,
            &session.role,
            fid,
        )
        .await
        .map_err(map_db)?;
    Ok(Json(r.map(|(prestataire_id, raison_sociale)| {
        PrestataireLie {
            prestataire_id,
            raison_sociale,
        }
    })))
}
