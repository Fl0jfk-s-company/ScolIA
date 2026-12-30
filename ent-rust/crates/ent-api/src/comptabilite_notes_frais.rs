//! Routes `/comptabilite/notes-frais/*` du socle 48, lot CG6b : notes de frais des agents.
//!
//! Aucune règle ici : droits (`achats.demander` pour déposer, `achats.valider` et `budget.voter` pour valider, `comptabilite.saisir`
//! pour comptabiliser, `paiements_fournisseurs.valider` pour régler ; D-017), séparation des tâches, plafonds, barème kilométrique et
//! visibilité (R-CG54 : l'agent, le valideur, le comptable) sont dans `ent-db`. Types JSON : `ent_types::comptabilite_notes_frais`.
//! Montants en centimes.

use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use base64::Engine;
use chrono::{Datelike, Utc};
use ent_types::comptabilite_notes_frais::*;
use serde::Deserialize;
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
            "/comptabilite/notes-frais/justificatifs",
            post(deposer_justificatif).layer(corps),
        )
        .route(
            "/comptabilite/notes-frais/{id}/lignes/{ligne}/justificatif/lien",
            get(lien_justificatif),
        )
        .route("/comptabilite/notes-frais", get(notes).post(creer))
        .route(
            "/comptabilite/notes-frais/parametres",
            get(parametres).put(modifier_parametres),
        )
        .route("/comptabilite/notes-frais/bareme", get(bareme))
        .route("/comptabilite/notes-frais/bareme/estimer", get(estimer))
        .route(
            "/comptabilite/notes-frais/bareme/{id}",
            put(modifier_bareme),
        )
        .route("/comptabilite/notes-frais/totaux", get(totaux))
        .route("/comptabilite/notes-frais/{id}", get(note).put(modifier))
        .route("/comptabilite/notes-frais/{id}/soumettre", post(soumettre))
        .route("/comptabilite/notes-frais/{id}/valider", post(valider))
        .route("/comptabilite/notes-frais/{id}/refuser", post(refuser))
        .route("/comptabilite/notes-frais/{id}/renvoyer", post(renvoyer))
        .route("/comptabilite/notes-frais/{id}/annuler", post(annuler))
        .route(
            "/comptabilite/notes-frais/{id}/comptabiliser",
            post(comptabiliser),
        )
        .route("/comptabilite/notes-frais/{id}/regler", post(regler))
}

#[derive(Deserialize)]
struct AnneeQuery {
    #[serde(default)]
    annee: Option<i32>,
}

/// `POST /comptabilite/notes-frais/justificatifs` (`achats.demander`) : photo ou PDF du ticket ; rend l'identifiant à placer dans la ligne.
async fn deposer_justificatif(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<DeposerJustificatifBody>,
) -> Res<(StatusCode, Json<JustificatifDeposeDto>)> {
    let octets = base64::engine::general_purpose::STANDARD
        .decode(b.contenu_base64.trim())
        .map_err(|_| {
            (
                StatusCode::BAD_REQUEST,
                "contenu_base64 invalide".to_string(),
            )
        })?;
    let j = st
        .ent
        .cg_deposer_justificatif_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            &b.nom,
            octets,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(j)))
}

/// `GET /comptabilite/notes-frais/{id}/lignes/{ligne}/justificatif/lien` : lien court ; mêmes règles de visibilité que la note.
async fn lien_justificatif(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, ligne)): Path<(Uuid, Uuid)>,
) -> Res<Json<ent_types::comptabilite_notes_frais::LienJustificatifDto>> {
    Ok(Json(
        st.ent
            .cg_lien_justificatif_a(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                ligne,
                Utc::now(),
            )
            .await
            .map_err(map_db)?,
    ))
}

async fn parametres(State(st): State<AppState>, s: EntSession) -> Res<Json<NoteFraisParametreDto>> {
    Ok(Json(
        st.ent
            .cg_note_frais_parametres_a(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn modifier_parametres(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ModifierNoteFraisParametreBody>,
) -> Res<Json<NoteFraisParametreDto>> {
    Ok(Json(
        st.ent
            .cg_note_frais_parametres_modifier_a(
                s.etablissement_id,
                s.user_id,
                &s.role,
                &b,
                Utc::now(),
            )
            .await
            .map_err(map_db)?,
    ))
}

async fn bareme(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<AnneeQuery>,
) -> Res<Json<Vec<BaremeKmDto>>> {
    let annee = q.annee.unwrap_or_else(|| Utc::now().year());
    Ok(Json(
        st.ent
            .cg_note_frais_bareme_a(s.etablissement_id, s.user_id, &s.role, annee, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn estimer(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<EstimerKmQuery>,
) -> Res<Json<EstimationKmDto>> {
    Ok(Json(
        st.ent
            .cg_note_frais_estimer_km_a(s.etablissement_id, s.user_id, &s.role, &q, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn modifier_bareme(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ModifierBaremeKmBody>,
) -> Res<Json<BaremeKmDto>> {
    Ok(Json(
        st.ent
            .cg_note_frais_bareme_modifier_a(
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

async fn totaux(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<TotalNotesFraisAgentDto>>> {
    Ok(Json(
        st.ent
            .cg_notes_frais_totaux_a(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn notes(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreNotesFrais>,
) -> Res<Json<Vec<NoteFraisDto>>> {
    Ok(Json(
        st.ent
            .cg_notes_frais_a(s.etablissement_id, s.user_id, &s.role, &f)
            .await
            .map_err(map_db)?,
    ))
}

async fn note(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<NoteFraisDetailDto>> {
    Ok(Json(
        st.ent
            .cg_note_frais_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn creer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<CreerNoteFraisBody>,
) -> Res<(StatusCode, Json<NoteFraisDetailDto>)> {
    let d = st
        .ent
        .cg_creer_note_frais_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(d)))
}

async fn modifier(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ModifierNoteFraisBody>,
) -> Res<Json<NoteFraisDetailDto>> {
    Ok(Json(
        st.ent
            .cg_modifier_note_frais_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn soumettre(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SoumettreNoteFraisBody>,
) -> Res<Json<NoteFraisDetailDto>> {
    Ok(Json(
        st.ent
            .cg_soumettre_note_frais_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn valider(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<NoteFraisDetailDto>> {
    Ok(Json(
        st.ent
            .cg_valider_note_frais_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn refuser(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DecisionNoteFraisBody>,
) -> Res<Json<NoteFraisDetailDto>> {
    Ok(Json(
        st.ent
            .cg_decider_note_frais_a(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                false,
                &b,
                Utc::now(),
            )
            .await
            .map_err(map_db)?,
    ))
}

async fn renvoyer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DecisionNoteFraisBody>,
) -> Res<Json<NoteFraisDetailDto>> {
    Ok(Json(
        st.ent
            .cg_decider_note_frais_a(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                true,
                &b,
                Utc::now(),
            )
            .await
            .map_err(map_db)?,
    ))
}

async fn annuler(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DecisionNoteFraisBody>,
) -> Res<Json<NoteFraisDetailDto>> {
    Ok(Json(
        st.ent
            .cg_annuler_note_frais_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn comptabiliser(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<NoteFraisDetailDto>> {
    Ok(Json(
        st.ent
            .cg_comptabiliser_note_frais_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn regler(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ReglerNoteFraisBody>,
) -> Res<Json<NoteFraisDetailDto>> {
    Ok(Json(
        st.ent
            .cg_regler_note_frais_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}
