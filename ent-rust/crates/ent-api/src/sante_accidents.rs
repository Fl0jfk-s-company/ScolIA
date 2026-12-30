//! Routes du registre des accidents d'élèves (socle 34). L'autorité est `ent-db` (`sante_accidents.rs`). Chemins sous
//! `/sante/` : la couche du module santé les ferme tant que le module n'est pas actif.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::NaiveDate;
use ent_db::sante_accidents::{AccidentVue, SaisieAccident};
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/sante/accidents", get(lister).post(declarer))
        .route("/sante/accidents/export", get(exporter))
        .route("/sante/accidents/{id}/versions", post(corriger))
}

#[derive(Deserialize)]
struct Periode {
    du: Option<NaiveDate>,
    au: Option<NaiveDate>,
}

#[derive(Deserialize)]
struct Correction {
    version: i32,
    #[serde(default)]
    annule: bool,
    fiche: SaisieAccident,
}

async fn lister(
    State(st): State<AppState>,
    s: EntSession,
    Query(p): Query<Periode>,
) -> Res<impl IntoResponse> {
    let l: Vec<AccidentVue> = st
        .ent
        .sante_accidents_for_actor(s.etablissement_id, s.user_id, &s.role, p.du, p.au)
        .await
        .map_err(map_db)?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(l)))
}

async fn declarer(
    State(st): State<AppState>,
    s: EntSession,
    Json(f): Json<SaisieAccident>,
) -> Res<StatusCode> {
    st.ent
        .sante_accident_declarer_for_actor(s.etablissement_id, s.user_id, &s.role, f)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn corriger(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<Correction>,
) -> Res<StatusCode> {
    st.ent
        .sante_accident_corriger_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            c.version,
            c.fiche,
            c.annule,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn exporter(
    State(st): State<AppState>,
    s: EntSession,
    Query(p): Query<Periode>,
) -> Res<impl IntoResponse> {
    let x = st
        .ent
        .sante_accidents_export_for_actor(s.etablissement_id, s.user_id, &s.role, p.du, p.au)
        .await
        .map_err(map_db)?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{}\"", x.nom_fichier),
            ),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
        x.contenu,
    ))
}

#[cfg(test)]
mod tests_contrat_mobile {
    use crate::dto::EleveDto;
    use std::path::PathBuf;
    use uuid::Uuid;

    /// Les fixtures lues par les applis (Kotlin et Swift) sont exactement ce que le serveur sérialise.
    /// `ENT_ECRIRE_FIXTURES=1` les réécrit.
    fn verifier(nom: &str, route: &str, statut: u16, corps: serde_json::Value) {
        let attendu = serde_json::json!({ "route": route, "statut": statut, "corps": corps });
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../contrat/mobile/accident_eleve/{nom}.json"));
        if std::env::var("ENT_ECRIRE_FIXTURES").is_ok() {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, serde_json::to_string_pretty(&attendu).unwrap() + "\n").unwrap();
        }
        let lu: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{p:?} : {e}")),
        )
        .unwrap();
        assert_eq!(lu, attendu, "fixture {nom}");
    }

    #[test]
    fn fixtures_mobiles_identiques_aux_types() {
        let eleve = EleveDto {
            id: Uuid::from_u128(1),
            etablissement_id: Uuid::from_u128(2),
            nom: "Durand".into(),
            prenom: "Lina".into(),
            ine: None,
            sexe: None,
            date_naissance: None,
            numero_badge: None,
            redoublant: None,
            status: "actif".into(),
            classe: Some("5e B".into()),
            regime: None,
            mef: None,
            site: None,
            date_entree: None,
            date_sortie: None,
            motif_sortie: None,
            masques: Vec::new(),
        };
        verifier(
            "eleves",
            "GET /eleves/search",
            200,
            serde_json::to_value(vec![eleve]).unwrap(),
        );
        verifier(
            "declarer",
            "POST /sante/accidents",
            204,
            serde_json::Value::Null,
        );
    }
}
