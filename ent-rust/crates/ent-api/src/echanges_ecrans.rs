//! Socle 9, lots X2c, X7 et X17 : historique des imports, contrôle avant export, registre et annuaire OneRoster.
//! L'autorité est `ent-db` (`echanges_ecrans.rs`).

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use ent_types::echanges_ecrans::{
    AnnulationImportDto, CorrespondanceDto, DeciderEcartBody, EcartImportDto, ExportTraceDto,
    ImportAgendaBody, LeverGardeFouBody, LotImportResumeDto, PaquetChiffreDto,
    PreControleExportDto, RapportImportAgendaDto, RapprochementLigneDto, RapprocherBody,
    RetourBanqueBody, RetourBanqueDto, TransmissionDto,
};
use ent_types::echanges_suivi::*;
use ent_types::sso::{SsoLienDto, SsoMotifBody, SsoRefusDto};
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::{map_db, tracer_acces};
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/imports", get(historique))
        .route("/banque/retours", post(retour_banque))
        .route("/imports/agenda", post(importer_agenda))
        .route("/imports/{id}/ecarts", get(ecarts).post(noter_ecarts))
        .route("/imports/{id}/defaire", post(defaire))
        .route("/imports/{id}/ecarts/decider", post(decider_ecart))
        .route("/imports/{id}/rapprochements", get(rapprochements))
        .route("/imports/{id}/garde-fou", post(lever_garde_fou))
        .route("/imports/lignes/{id}/rapprochement", post(rapprocher))
        .route("/imports/correspondances", get(correspondances))
        .route("/imports/correspondances/{id}/oublier", post(oublier))
        .route("/exports/pre-controle", get(pre_controle))
        .route("/exports/registre", get(registre))
        .route("/exports/oneroster.zip", get(oneroster))
        .route("/exports/sds.zip", get(sds))
        .route("/exports/apple.zip", get(apple))
        .route("/exports/reversibilite/{partie}", post(reversibilite))
        .route("/exports/traces/eleves/{id}", get(traces_eleve))
        .route("/exports/mes-transmissions", get(mes_transmissions))
        .route("/sso/liens", get(sso_liens))
        .route("/sso/liens/{id}/suspendre", post(sso_suspendre))
        .route("/sso/liens/{id}/reactiver", post(sso_reactiver))
        .route("/sso/liens/{id}/revoquer", post(sso_revoquer))
        .route("/sso/comptes/{id}/couper", post(sso_couper))
        .route("/sso/refus", get(sso_refus))
        .route("/imports/tableau", get(tableau))
        .route("/imports/{id}/ecarts/bloc", post(decider_bloc))
        .route("/imports/{id}/comparer/{autre}", get(comparer))
        .route(
            "/imports/{id}/disparus",
            get(disparus).post(decider_disparu),
        )
        .route("/exports/effectifs.csv", get(effectifs))
        .route("/exports/registre-eleves.csv", get(registre_eleves))
        .route("/exports/transfert/{eleve}", post(transfert))
        .route("/calendriers/abonnes", get(abonnes))
        .route(
            "/calendriers/abonnes/{user}/revoquer",
            post(revoquer_abonnements),
        )
}

async fn historique(
    State(s): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<LotImportResumeDto>>> {
    s.ent
        .imports_historique_a(session.etablissement_id, session.user_id, &session.role)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct FiltreClasse {
    classe: Option<String>,
}

async fn pre_controle(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<FiltreClasse>,
) -> Res<Json<PreControleExportDto>> {
    s.ent
        .exports_precontrole_a(
            session.etablissement_id,
            session.user_id,
            &session.role,
            q.classe.as_deref(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn registre(
    State(s): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<ExportTraceDto>>> {
    s.ent
        .exports_registre_a(session.etablissement_id, session.user_id, &session.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn oneroster(State(s): State<AppState>, session: EntSession) -> Res<impl IntoResponse> {
    let octets = s
        .ent
        .exports_oneroster_a(session.etablissement_id, session.user_id, &session.role)
        .await
        .map_err(map_db)?;
    // Fichier nominatif : tracé au journal des accès sensibles, comme les autres exports.
    tracer_acces(&s, &session, "export", "oneroster", "Annuaire OneRoster").await?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/zip"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"oneroster.zip\"",
            ),
            (header::CACHE_CONTROL, "no-store"),
        ],
        octets,
    ))
}

async fn sds(State(s): State<AppState>, session: EntSession) -> Res<impl IntoResponse> {
    let octets = s
        .ent
        .exports_sds_a(session.etablissement_id, session.user_id, &session.role)
        .await
        .map_err(map_db)?;
    tracer_acces(
        &s,
        &session,
        "export",
        "sds",
        "Annuaire Microsoft School Data Sync",
    )
    .await?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/zip"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"sds.zip\"",
            ),
            (header::CACHE_CONTROL, "no-store"),
        ],
        octets,
    ))
}

async fn defaire(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<AnnulationImportDto>> {
    s.ent
        .annuler_import_applique_a(session.etablissement_id, session.user_id, &session.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn retour_banque(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<RetourBanqueBody>,
) -> Res<Json<RetourBanqueDto>> {
    s.ent
        .banque_traiter_retour_a(
            session.etablissement_id,
            session.user_id,
            &session.role,
            &b.contenu,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn importer_agenda(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<ImportAgendaBody>,
) -> Res<Json<RapportImportAgendaDto>> {
    s.ent
        .agenda_importer_ics_a(session.etablissement_id, session.user_id, &session.role, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn ecarts(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<EcartImportDto>>> {
    s.ent
        .imports_ecarts_a(session.etablissement_id, session.user_id, &session.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn noter_ecarts(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<i64>> {
    s.ent
        .imports_ecarts_noter_a(session.etablissement_id, session.user_id, &session.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn apple(State(s): State<AppState>, session: EntSession) -> Res<impl IntoResponse> {
    let octets = s
        .ent
        .exports_apple_a(session.etablissement_id, session.user_id, &session.role)
        .await
        .map_err(map_db)?;
    tracer_acces(
        &s,
        &session,
        "export",
        "apple",
        "Annuaire Apple School Manager",
    )
    .await?;
    Ok(archive(octets, "apple-school-manager.zip"))
}

fn archive(octets: Vec<u8>, nom: &str) -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "application/zip".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{nom}\""),
            ),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
        octets,
    )
}

/// Une partie du paquet de réversibilité (`eleves`, `finances`…), ZIP chiffré ; jamais conservé. ★ passkey récente.
async fn reversibilite(
    State(s): State<AppState>,
    session: EntSession,
    Path(partie): Path<String>,
) -> Res<impl IntoResponse> {
    let p = s
        .ent
        .reversibilite_zip_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            &partie,
            session.session_id,
            chrono::Utc::now(),
        )
        .await
        .map_err(map_db)?;
    tracer_acces(
        &s,
        &session,
        "export",
        "reversibilite",
        "Paquet de réversibilité",
    )
    .await?;
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(PaquetChiffreDto {
            mot_de_passe: p.mot_de_passe,
            contenu_base64: base64::engine::general_purpose::STANDARD.encode(p.octets),
        }),
    ))
}

async fn traces_eleve(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<TransmissionDto>>> {
    s.ent
        .exports_traces_eleve_a(session.etablissement_id, session.user_id, &session.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn mes_transmissions(
    State(s): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<TransmissionDto>>> {
    s.ent
        .exports_mes_transmissions_a(session.etablissement_id, session.user_id, &session.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn sso_liens(State(s): State<AppState>, session: EntSession) -> Res<Json<Vec<SsoLienDto>>> {
    s.ent
        .sso_liens_etablissement_a(session.etablissement_id, &session.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn sso_refus(State(s): State<AppState>, session: EntSession) -> Res<Json<Vec<SsoRefusDto>>> {
    s.ent
        .sso_refus_a(session.etablissement_id, &session.role)
        .await
        .map(Json)
        .map_err(map_db)
}

/// Gestes ★ : passkey récente.
async fn passkey(s: &AppState, session: &EntSession) -> Res<()> {
    s.ent
        .exiger_passkey_recente(
            session.etablissement_id,
            session.user_id,
            session.session_id,
        )
        .await
        .map_err(map_db)
}

async fn sso_suspendre(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SsoMotifBody>,
) -> Res<StatusCode> {
    passkey(&s, &session).await?;
    s.ent
        .sso_suspendre_a(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            &b.motif,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn sso_reactiver(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    passkey(&s, &session).await?;
    s.ent
        .sso_reactiver_a(session.etablissement_id, session.user_id, &session.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn sso_revoquer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SsoMotifBody>,
) -> Res<StatusCode> {
    passkey(&s, &session).await?;
    s.ent
        .sso_revoquer_a(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            &b.motif,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn sso_couper(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SsoMotifBody>,
) -> Res<StatusCode> {
    passkey(&s, &session).await?;
    s.ent
        .sso_revocation_generale_a(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            &b.motif,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn decider_ecart(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DeciderEcartBody>,
) -> Res<StatusCode> {
    s.ent
        .imports_ecart_decider_a(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            b.eleve_id,
            &b.champ,
            b.reprendre,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn rapprochements(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<RapprochementLigneDto>>> {
    s.ent
        .imports_rapprochements_a(session.etablissement_id, session.user_id, &session.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn rapprocher(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RapprocherBody>,
) -> Res<StatusCode> {
    s.ent
        .imports_rapprocher_a(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            b.meme,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn correspondances(
    State(s): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<CorrespondanceDto>>> {
    s.ent
        .imports_correspondances_a(session.etablissement_id, session.user_id, &session.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn oublier(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .imports_oublier_correspondance_a(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

/// ★ : passkey récente.
async fn lever_garde_fou(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<LeverGardeFouBody>,
) -> Res<StatusCode> {
    passkey(&s, &session).await?;
    s.ent
        .imports_lever_garde_fou_a(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            &b.motif,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn tableau(State(s): State<AppState>, se: EntSession) -> Res<Json<TableauEchangesDto>> {
    s.ent
        .echanges_tableau_a(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn decider_bloc(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DeciderBlocBody>,
) -> Res<Json<BlocDto>> {
    s.ent
        .imports_ecarts_decider_bloc_a(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn comparer(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, autre)): Path<(Uuid, Uuid)>,
) -> Res<Json<ComparaisonLotsDto>> {
    s.ent
        .imports_comparer_a(se.etablissement_id, se.user_id, &se.role, id, autre)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn disparus(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<DisparuDto>>> {
    s.ent
        .imports_disparus_a(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn decider_disparu(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DeciderDisparuBody>,
) -> Res<StatusCode> {
    s.ent
        .imports_disparu_decider_a(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct FiltreDate {
    date: chrono::NaiveDate,
}

fn csv_joint(octets: Vec<u8>, nom: &str) -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{nom}\""),
            ),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
        octets,
    )
}

async fn effectifs(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<FiltreDate>,
) -> Res<impl IntoResponse> {
    let o = s
        .ent
        .exports_effectifs_a(se.etablissement_id, se.user_id, &se.role, q.date)
        .await
        .map_err(map_db)?;
    tracer_acces(&s, &se, "export", "effectifs", "Effectifs datés").await?;
    Ok(csv_joint(o, "effectifs.csv"))
}

async fn registre_eleves(State(s): State<AppState>, se: EntSession) -> Res<impl IntoResponse> {
    let o = s
        .ent
        .exports_registre_eleves_a(se.etablissement_id, se.user_id, &se.role)
        .await
        .map_err(map_db)?;
    tracer_acces(&s, &se, "export", "registre_eleves", "Registre des élèves").await?;
    Ok(csv_joint(o, "registre-eleves.csv"))
}

#[derive(Deserialize)]
struct Destination {
    destination: String,
}

async fn transfert(
    State(s): State<AppState>,
    se: EntSession,
    Path(eleve): Path<Uuid>,
    Json(b): Json<Destination>,
) -> Res<impl IntoResponse> {
    let o = s
        .ent
        .exports_dossier_transfert_a(
            &se.role,
            se.etablissement_id,
            se.user_id,
            eleve,
            &b.destination,
        )
        .await
        .map_err(map_db)?;
    tracer_acces(
        &s,
        &se,
        "export",
        "transfert",
        "Dossier de transfert d'un élève",
    )
    .await?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/json"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"transfert.json\"",
            ),
            (header::CACHE_CONTROL, "no-store"),
        ],
        o,
    ))
}

async fn abonnes(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<AbonnesDto>>> {
    s.ent
        .abonnements_personnes_a(se.etablissement_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn revoquer_abonnements(
    State(s): State<AppState>,
    se: EntSession,
    Path(user): Path<Uuid>,
) -> Res<Json<i64>> {
    s.ent
        .abonnements_revoquer_personne_a(se.etablissement_id, se.user_id, &se.role, user)
        .await
        .map(Json)
        .map_err(map_db)
}
