//! Routes du lot RH12b du socle 49 (paie) : lancer, consulter, valider et annuler le calcul du mois (RHP-284, RHP-288).
//!
//! L'autorité est `ent-db` (`paie_rh12.rs`) : droits `paie.calculer`, `paie.valider`, `paie.bulletins.lire`, séparation du
//! lanceur et du validateur, un seul calcul vivant par mois. **Aucun contrôle de rôle codé en dur ici.** La validation dépose
//! aussitôt les bulletins au coffre des salariés (RH16b) ; si le dépôt échoue la validation reste acquise et la réponse le dit.
//! Données de paie : **jamais mises en cache**.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::Utc;
use ent_db::Acteur;
use ent_types::paie_rh::{
    AffecterProfilBody, AnnulerCalculBody, CalculPaieDto, CalculerPaieBody, PrecontroleDto,
    ProfilDto, ProfilsContratDto,
};
use ent_types::paie_rh16::{CalculsPaieDto, ValidationCalculDto};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/paie/calculs", get(lister).post(lancer))
        .route("/paie/calculs/{id}", get(consulter))
        .route("/paie/calculs/{id}/validation", post(valider))
        .route("/paie/calculs/{id}/annulation", post(annuler))
        .route("/paie/precontrole", get(precontrole))
        .route(
            "/rh/contrats/{id}/profil",
            get(profils).put(affecter_profil),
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

/// `GET /paie/calculs` (`paie.bulletins.lire` ou `paie.calculer`) : les employeurs et les calculs (totaux seulement).
async fn lister(State(st): State<AppState>, s: EntSession) -> Res<Json<CalculsPaieDto>> {
    st.ent
        .paie_calculs_a(s.etablissement_id, s.user_id, &s.role)
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /paie/calculs` (`paie.calculer`) : calcule la paie du mois **arrêté** de l'employeur. Tout ou rien.
async fn lancer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<CalculerPaieBody>,
) -> Res<Json<CalculPaieDto>> {
    st.ent
        .paie_lancer_calcul_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

/// `GET /paie/calculs/{id}` (`paie.bulletins.lire`) : le calcul et ses bulletins.
async fn consulter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<CalculPaieDto>> {
    st.ent
        .paie_calcul_a(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /paie/calculs/{id}/validation` (`paie.valider`, par un autre compte que celui qui a lancé) : valide, puis dépose les
/// bulletins au coffre des salariés (RH16b).
async fn valider(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ValidationCalculDto>> {
    let moteur = crate::moteur_documents::MoteurDocuments::depuis_env();
    let acteur = Acteur {
        etablissement_id: s.etablissement_id,
        user_id: s.user_id,
        role: &s.role,
    };
    let (calcul, depot) = st
        .ent
        .paie_valider_et_deposer_a(&acteur, id, Utc::now(), &moteur.moteur())
        .await
        .map_err(map_db)?;
    let (depot, depot_erreur) = match depot {
        Ok(d) => (Some(d), None),
        // Le détail technique reste dans les journaux du serveur ; le message dit seulement qu'il faut rejouer.
        Err(e) => {
            tracing::warn!(error = %e, "dépôt des bulletins échoué après validation (à rejouer)");
            (
                None,
                Some("Le dépôt des bulletins au coffre a échoué : relancez-le.".to_string()),
            )
        }
    };
    Ok(Json(ValidationCalculDto {
        calcul,
        depot,
        depot_erreur,
    }))
}

/// `POST /paie/calculs/{id}/annulation` (`paie.calculer`) : annule un calcul non validé, avec un motif.
async fn annuler(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AnnulerCalculBody>,
) -> Res<StatusCode> {
    st.ent
        .paie_annuler_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &b.motif,
            Utc::now(),
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

#[derive(Debug, serde::Deserialize)]
struct FiltreMois {
    employeur: Uuid,
    annee: i32,
    mois: u32,
}

/// `GET /paie/precontrole` (`paie.calculer`) : les dossiers incomplets, nommés, et les valeurs absentes du référentiel.
async fn precontrole(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreMois>,
) -> Res<Json<PrecontroleDto>> {
    st.ent
        .paie_precontrole_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            f.employeur,
            f.annee,
            f.mois,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

/// `GET /rh/contrats/{id}/profil` (`paie.calculer`) : profils de cotisation et proposition à confirmer.
async fn profils(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ProfilsContratDto>> {
    st.ent
        .paie_profils_contrat_a(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

/// `PUT /rh/contrats/{id}/profil` (`paie.calculer`) : affecte un profil à partir d'une date (journalisé).
async fn affecter_profil(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AffecterProfilBody>,
) -> Res<Json<ProfilDto>> {
    st.ent
        .paie_profil_affecter_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}
