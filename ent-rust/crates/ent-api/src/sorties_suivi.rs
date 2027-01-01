//! Socle 14, AS2, AS3 et AS5 : choix des familles, suivi des sorties, restrictions, départs et carte.
//! Les droits sont décidés par `ent-db`.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::Utc;
use ent_types::sorties_portail::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;
use ent_types::sorties_portail::SortieAnticipeeDto;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/eleves/{id}/sorties/choix", get(choix))
        .route("/eleves/{id}/sorties/aujourdhui", get(aujourdhui))
        .route("/vs/sorties/anticipees", get(anticipees))
        .route(
            "/eleves/{id}/sorties/demandes/{demande}/annuler",
            post(annuler),
        )
        .route("/vs/sorties/demandes/{id}/annuler", post(annuler_vs))
        .route("/vs/sorties/demandes/{id}/depart", post(depart))
        .route("/vs/sorties/demandes/{id}/retour", post(retour))
        .route("/vs/sorties/jour", get(du_jour))
        .route("/vs/sorties/imperieuse", post(imperieuse))
        .route(
            "/vs/sorties/restrictions",
            get(restrictions).post(poser_restriction),
        )
        .route(
            "/vs/sorties/restrictions/{id}/levee",
            post(lever_restriction),
        )
        .route("/vs/sorties/parti", post(parti))
        .route("/vs/sorties/controle-carte", post(controle_carte))
        .route("/vs/sorties/controle-apres-coup", post(controle_apres_coup))
        .route("/vs/sorties/accords", get(accords))
        .route("/vs/sorties/accords/relance", post(relance))
}

async fn choix(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ChoixSortieDto>> {
    s.ent
        .choix_sortie_a(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn aujourdhui(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Option<SortieAnticipeeDto>>> {
    s.ent
        .sortie_anticipee_eleve_a(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn anticipees(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<SortieAnticipeeDto>>> {
    s.ent
        .sorties_anticipees_du_jour_a(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn annuler(
    State(s): State<AppState>,
    se: EntSession,
    Path((eleve, demande)): Path<(Uuid, Uuid)>,
) -> Res<StatusCode> {
    s.ent
        .annuler_demande_sortie_eleve_a(
            se.etablissement_id,
            se.user_id,
            &se.role,
            eleve,
            demande,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn annuler_vs(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .annuler_demande_sortie_a(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn depart(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .pointer_demande_sortie_a(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            false,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn retour(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .pointer_demande_sortie_a(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            true,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn du_jour(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<SortieDuJourDto>>> {
    s.ent
        .sorties_du_jour_a(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn imperieuse(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<SortieImperieuseSaisieDto>,
) -> Res<StatusCode> {
    s.ent
        .sortie_imperieuse_a(se.etablissement_id, se.user_id, &se.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn restrictions(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<RestrictionDto>>> {
    s.ent
        .restrictions_sortie_a(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn poser_restriction(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<RestrictionSaisieDto>,
) -> Res<StatusCode> {
    s.ent
        .poser_restriction_sortie_a(se.etablissement_id, se.user_id, &se.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn lever_restriction(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .lever_restriction_sortie_a(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn parti(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<DepartSaisieDto>,
) -> Res<StatusCode> {
    s.ent
        .signaler_depart_a(se.etablissement_id, se.user_id, &se.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn controle_apres_coup(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ControleApresCoupDto>,
) -> Res<Json<ControlePortailDto>> {
    let c = s
        .ent
        .controle_apres_coup_a(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map_err(map_db)?;
    Ok(Json(ControlePortailDto {
        id: c.id,
        eleve_id: c.eleve_id,
        eleve_label: None,
        jour: c.jour,
        creneau: c.creneau.as_str().to_string(),
        verdict: c.verdict.as_str().to_string(),
        source: c.source.as_str().to_string(),
        motif: c.motif,
    }))
}

/// Le numéro de carte désigne l'élève ; le jour, l'heure et le verdict sont ceux du serveur.
async fn controle_carte(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<CarteSaisieDto>,
) -> Res<Json<ControlePortailDto>> {
    let creneau = domain_eleve::SortieCreneau::parse(&b.creneau).ok_or((
        StatusCode::UNPROCESSABLE_ENTITY,
        "créneau inconnu".to_string(),
    ))?;
    let (eleve, nom) = s
        .ent
        .eleve_par_carte_a(se.etablissement_id, &se.role, &b.numero)
        .await
        .map_err(map_db)?;
    let (jour, heure) = s
        .ent
        .horloge_sortie(se.etablissement_id)
        .await
        .map_err(map_db)?;
    let c = s
        .ent
        .controle_sortie_for_actor(
            se.etablissement_id,
            &se.role,
            se.user_id,
            eleve,
            jour,
            creneau,
            None,
            Some(heure),
        )
        .await
        .map_err(map_db)?;
    Ok(Json(ControlePortailDto {
        id: c.id,
        eleve_id: eleve,
        eleve_label: Some(nom),
        jour: c.jour,
        creneau: c.creneau.as_str().to_string(),
        verdict: c.verdict.as_str().to_string(),
        source: c.source.as_str().to_string(),
        motif: c.motif,
    }))
}

#[derive(Deserialize)]
struct ClasseQuery {
    classe: String,
}

async fn accords(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<ClasseQuery>,
) -> Res<Json<Vec<AccordClasseDto>>> {
    s.ent
        .accords_classe_a(se.etablissement_id, se.user_id, &se.role, &q.classe)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn relance(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<ClasseQuery>,
) -> Res<Json<usize>> {
    s.ent
        .relancer_accords_a(se.etablissement_id, se.user_id, &se.role, &q.classe)
        .await
        .map(Json)
        .map_err(map_db)
}
