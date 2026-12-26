//! Socle 49, RH19d : virement des nets (`/paie/virements-nets*`), IBAN demandé par le salarié (`/rh/moi/iban*`,
//! `/rh/iban-a-valider*`) et taux nationaux (`/paie/taux-nationaux*`).
//!
//! L'autorité est `ent-db` (`paie_virements.rs`, `paie_taux.rs`). **Aucun contrôle de rôle codé ici.** Jamais en cache.

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use chrono::Utc;
use ent_types::paie_rh::{IdentifiantClairDto, SaisirParametreBody};
use ent_types::paie_virements::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/paie/virements-nets", get(liste).post(preparer))
        .route("/paie/virements-nets/{id}", get(detail))
        .route("/paie/virements-nets/{id}/validation", post(valider))
        .route("/paie/virements-nets/{id}/fichier", post(fichier))
        .route("/paie/virements-nets/{id}/remise", post(remettre))
        .route("/paie/virements-nets/{id}/annulation", post(annuler))
        .route("/paie/virements-nets/{id}/ecriture", post(comptabiliser))
        .route("/rh/moi/iban", get(mes_ibans))
        .route("/rh/moi/iban/{salarie}", post(demander_mon_iban))
        .route("/rh/iban-a-valider", get(a_valider))
        .route("/rh/iban-a-valider/{id}/lecture", post(lire_demande))
        .route("/paie/taux-nationaux", get(taux).post(saisir_taux))
        .route("/paie/taux-nationaux/{id}/validation", post(valider_taux))
        .route("/paie/taux-nationaux/{id}", delete(retirer_taux))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    r
}

async fn liste(State(st): State<AppState>, s: EntSession) -> Res<Json<VirementsNetsDto>> {
    st.ent
        .paie_virements_nets_a(s.etablissement_id, s.user_id, &s.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn detail(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<LotNetsDetailDto>> {
    st.ent
        .paie_lot_nets_a(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn preparer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<PreparerLotNetsBody>,
) -> Res<(StatusCode, Json<LotNetsDetailDto>)> {
    let d = st
        .ent
        .paie_lot_nets_preparer_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(d)))
}

async fn valider(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ValiderLotNetsBody>,
) -> Res<Json<LotNetsDetailDto>> {
    st.ent
        .paie_lot_nets_valider_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

async fn fichier(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<FichierNetsDto>> {
    st.ent
        .paie_lot_nets_fichier_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

async fn remettre(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<LotNetsDetailDto>> {
    st.ent
        .paie_lot_nets_remettre_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

async fn annuler(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AnnulerLotNetsBody>,
) -> Res<Json<LotNetsDetailDto>> {
    st.ent
        .paie_lot_nets_annuler_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

async fn comptabiliser(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<LotNetsDetailDto>> {
    st.ent
        .paie_lot_nets_comptabiliser_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

async fn mes_ibans(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<MonIbanDto>>> {
    st.ent
        .rh_mes_ibans_a(s.etablissement_id, s.user_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn demander_mon_iban(
    State(st): State<AppState>,
    s: EntSession,
    Path(salarie): Path<Uuid>,
    Json(b): Json<DemanderMonIbanBody>,
) -> Res<StatusCode> {
    st.ent
        .rh_demander_mon_iban_a(s.etablissement_id, s.user_id, salarie, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn a_valider(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<IbanAValiderDto>>> {
    st.ent
        .rh_ibans_a_valider_a(s.etablissement_id, s.user_id, &s.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn lire_demande(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<IdentifiantClairDto>> {
    let valeur = st
        .ent
        .rh_lire_iban_demande_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(Json(IdentifiantClairDto { valeur }))
}

async fn taux(State(st): State<AppState>, s: EntSession) -> Res<Json<TauxNationauxDto>> {
    st.ent
        .rh_taux_nationaux_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            Utc::now().date_naive(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn saisir_taux(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<SaisirParametreBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let id = st
        .ent
        .rh_taux_saisir_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

async fn valider_taux(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .rh_taux_valider_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn retirer_taux(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .rh_taux_retirer_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}
