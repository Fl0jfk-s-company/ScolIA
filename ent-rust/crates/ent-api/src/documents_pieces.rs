//! Socle 7, lot D5 : routes des pièces demandées hors inscriptions. Les droits sont ceux de `ent-db`
//! (`documents_pieces.rs`, `documents_pieces_familles.rs`), relus à chaque appel.

use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use ent_db::documents_pieces::{
    ControleDecision, DemandePiece, DepotPiece, EtatManque, LigneManque, PortePiece, SujetPiece,
    CATALOGUE,
};
use ent_db::Acteur;
use ent_types::documents_pieces::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

/// 45 Mio de fichiers (limite du socle 7) en base64.
const DEPOT_CORPS_MAX: usize = 64 * 1024 * 1024;
/// Élèves par demande (une classe ou un niveau).
const ELEVES_MAX: usize = 400;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/documents/bord", get(bord))
        .route("/documents/pieces/types", get(types))
        .route("/documents/pieces/demandes", post(demander))
        .route("/documents/pieces/demandes/{id}/annuler", post(annuler))
        .route("/documents/pieces/demandes/{id}/relancer", post(relancer))
        .route(
            "/documents/pieces/demandes/{id}/depot",
            post(deposer).layer(DefaultBodyLimit::max(DEPOT_CORPS_MAX)),
        )
        .route("/documents/pieces/eleves/{id}", get(manquantes))
        .route("/documents/pieces/mes-demandes", get(mes_demandes))
        .route("/documents/pieces/a-controler", get(a_controler))
        .route("/documents/pieces/{id}/controle", post(controler))
        .route("/documents/pieces/{id}/fichier", get(fichier))
}

fn acteur<'a>(s: &'a EntSession) -> Acteur<'a> {
    Acteur {
        etablissement_id: s.etablissement_id,
        user_id: s.user_id,
        role: &s.role,
    }
}

fn ligne(l: LigneManque) -> PieceManquanteDto {
    PieceManquanteDto {
        demande_id: l.demande_id,
        type_code: l.type_code,
        libelle: l.libelle,
        obligatoire: l.obligatoire,
        echeance: l.echeance,
        motif: l.motif_affiche,
        etat: match l.etat {
            EtatManque::AFournir => "a_fournir",
            EtatManque::EnAnalyse => "en_analyse",
            EtatManque::RecueEnAttente => "a_controler",
            EtatManque::Refusee => "refusee",
            EtatManque::Perimee => "perimee",
        }
        .into(),
        refus_motif: l.refus_motif,
        conseil: l.conseil.into(),
    }
}

async fn types(_s: EntSession) -> Json<Vec<TypePieceDto>> {
    Json(
        CATALOGUE
            .iter()
            .filter(|t| {
                t.demandable
                    && (t.code == "autre"
                        || matches!(t.portee, PortePiece::Eleve | PortePiece::Foyer))
            })
            .map(|t| TypePieceDto {
                code: t.code.into(),
                libelle: t.libelle.into(),
                conseil: t.conseil.into(),
            })
            .collect(),
    )
}

async fn demander(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<DemanderPieceBody>,
) -> Res<Json<DemandesCreeesDto>> {
    if b.eleve_ids.is_empty() || b.eleve_ids.len() > ELEVES_MAX {
        return Err((StatusCode::BAD_REQUEST, "de 1 à 400 élèves".into()));
    }
    let mut out = DemandesCreeesDto::default();
    for eleve in b.eleve_ids {
        let r = st
            .ent
            .demander_piece_for_actor(
                &acteur(&s),
                DemandePiece {
                    type_code: b.type_code.clone(),
                    sujet: SujetPiece::Eleve(eleve),
                    motif_affiche: b.motif.clone(),
                    echeance: b.echeance,
                    obligatoire: b.obligatoire,
                    brique: "documents".into(),
                    reference_externe: None,
                },
            )
            .await
            .map_err(map_db)?;
        if r.deja_ouverte {
            out.deja_ouvertes += 1;
        } else {
            out.creees += 1;
            if r.proposition_piece_id.is_some() {
                out.deja_au_dossier += 1;
            }
        }
    }
    Ok(Json(out))
}

async fn annuler(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AnnulerDemandePieceBody>,
) -> Res<StatusCode> {
    st.ent
        .annuler_demande_piece_for_actor(&acteur(&s), id, &b.motif)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn relancer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<usize>> {
    Ok(Json(
        st.ent
            .relancer_demande_piece_for_actor(&acteur(&s), id)
            .await
            .map_err(map_db)?,
    ))
}

async fn manquantes(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<PieceManquanteDto>>> {
    let l = st
        .ent
        .ce_qui_manque_for_actor(&acteur(&s), SujetPiece::Eleve(id))
        .await
        .map_err(map_db)?;
    Ok(Json(l.into_iter().map(ligne).collect()))
}

async fn mes_demandes(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<PiecesSujetDto>>> {
    let l = st
        .ent
        .mes_pieces_demandees_for_actor(&acteur(&s))
        .await
        .map_err(map_db)?;
    Ok(Json(
        l.into_iter()
            .map(|p| PiecesSujetDto {
                prenom: p.prenom,
                lignes: p.lignes.into_iter().map(ligne).collect(),
            })
            .collect(),
    ))
}

async fn deposer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DeposerPieceBody>,
) -> Res<StatusCode> {
    if b.fichiers.is_empty() || b.fichiers.len() > 50 {
        return Err((
            StatusCode::BAD_REQUEST,
            "un PDF, ou de une à cinquante photos".into(),
        ));
    }
    let fichiers = b
        .fichiers
        .iter()
        .map(|f| {
            base64::engine::general_purpose::STANDARD
                .decode(f.trim())
                .map_err(|_| {
                    (
                        StatusCode::BAD_REQUEST,
                        "fichier illisible (base64 attendu)".to_string(),
                    )
                })
        })
        .collect::<Res<Vec<_>>>()?;
    let a = acteur(&s);
    let (type_code, sujet, motif) = st
        .ent
        .demande_piece_a_deposer(a.etablissement_id, id)
        .await
        .map_err(map_db)?;
    let motif_autre = (type_code == "autre").then_some(motif);
    // L'analyse antivirus est faite par la tâche de fond : la pièce reste en quarantaine jusque-là.
    st.ent
        .deposer_piece_for_actor(
            &a,
            DepotPiece {
                type_code,
                sujet,
                demande_id: Some(id),
                motif_autre,
                fichiers,
            },
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

/// Tableau de bord des documents (DCT-126) : des nombres, selon les droits de chacun.
async fn bord(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<ent_types::documents_bord::LigneBordDocumentsDto>>> {
    let l = st
        .ent
        .documents_bord_for_actor(&acteur(&s))
        .await
        .map_err(map_db)?;
    Ok(Json(
        l.into_iter()
            .map(|x| ent_types::documents_bord::LigneBordDocumentsDto {
                code: x.code.to_string(),
                nombre: x.nombre,
            })
            .collect(),
    ))
}

async fn a_controler(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<PieceAControlerDto>>> {
    let l = st
        .ent
        .pieces_a_controler_for_actor(&acteur(&s), 200)
        .await
        .map_err(map_db)?;
    Ok(Json(
        l.into_iter()
            .map(|p| PieceAControlerDto {
                piece_id: p.piece_id,
                libelle: p.libelle,
                sujet_nom: p.sujet_nom,
                deposee_le: p.deposee_le,
                nb_pages: p.nb_pages,
                attendu: p.attendu,
                desarmement: p.desarmement,
            })
            .collect(),
    ))
}

async fn controler(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ControlerPieceBody>,
) -> Res<StatusCode> {
    let decision = match b.decision.as_str() {
        "accepter" => ControleDecision::Accepter {
            valable_jusqu_au: b.valable_jusqu_au,
        },
        "refuser" => ControleDecision::Refuser {
            motif: b.motif.unwrap_or_default(),
            commentaire: b.commentaire,
        },
        "sans_objet" => ControleDecision::SansObjet {
            commentaire: b.commentaire.unwrap_or_default(),
        },
        _ => return Err((StatusCode::BAD_REQUEST, "décision inconnue".into())),
    };
    st.ent
        .controler_piece_for_actor(&acteur(&s), id, decision)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn fichier(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Response> {
    let p = st
        .ent
        .lire_piece_justificative_for_actor(&acteur(&s), id)
        .await
        .map_err(map_db)?;
    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "application/pdf"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"piece.pdf\"",
            ),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        p.octets,
    )
        .into_response())
}
