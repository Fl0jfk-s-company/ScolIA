//! Routes **publiques sans session** du maître d'apprentissage (socle 51, lot PBA9 ; R-PBA16, R-PBA17, R-PBA18).
//!
//! Le maître d'apprentissage n'a pas de compte : le **jeton de son lien nominatif** fait foi (empreinte SHA-256 seule en base,
//! durée limitée, révocable, journalisé). L'établissement vient du jeton ; tout lien refusé (inconnu, révoqué, expiré, maître sorti
//! du contrat, contrat clos) donne **la même réponse** 404. Il ne voit que le livret de son apprenti, ses visites (sans compte
//! rendu) et ses entretiens : jamais les notes, les absences détaillées, les alertes ni la santé. Réponses `noindex` et `no-store` ;
//! débit limité par adresse IP (`anti_abus::regle`). Toute nouvelle route de ce fichier doit rester dans la liste `PUBLIQUES`.

use axum::extract::{Path, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::routes::map_db;
use crate::AppState;

type Res = Result<Response, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/apprentissage/maitre/{jeton}", get(accueil))
        .route("/apprentissage/maitre/{jeton}/assiduite", get(assiduite))
        .route(
            "/apprentissage/maitre/{jeton}/informations",
            get(informations),
        )
        .route(
            "/apprentissage/maitre/{jeton}/attestations",
            post(attestation_deposer),
        )
        .route(
            "/apprentissage/maitre/{jeton}/livret",
            get(livret).post(livret_saisir),
        )
        .route("/apprentissage/maitre/{jeton}/visites", get(visites))
        .route(
            "/apprentissage/maitre/{jeton}/visites/{id}/confirmer",
            post(visite_confirmer),
        )
        .route("/apprentissage/maitre/{jeton}/entretiens", get(entretiens))
        .route(
            "/apprentissage/maitre/{jeton}/entretiens/{id}/signer",
            post(entretien_signer),
        )
}

fn publique(corps: Value, statut: StatusCode) -> Response {
    let mut r = (statut, Json(corps)).into_response();
    let h = r.headers_mut();
    h.insert(
        "x-robots-tag",
        HeaderValue::from_static("noindex, nofollow"),
    );
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

async fn accueil(State(st): State<AppState>, Path(jeton): Path<String>) -> Res {
    let a = st.ent.lien_accueil(&jeton).await.map_err(map_db)?;
    Ok(publique(
        json!({"etablissement": a.etablissement, "apprenti": a.apprenti, "debut": a.debut, "fin": a.fin}),
        StatusCode::OK,
    ))
}

async fn livret(State(st): State<AppState>, Path(jeton): Path<String>) -> Res {
    let v = st.ent.lien_livret(&jeton).await.map_err(map_db)?;
    Ok(publique(
        json!(v
            .into_iter()
            .map(|l| json!({"element_code": l.element_code, "element_libelle": l.element_libelle, "observe_le": l.observe_le,
                "role": l.role, "appreciation": l.appreciation, "niveau": l.niveau}))
            .collect::<Vec<_>>()),
        StatusCode::OK,
    ))
}

#[derive(Deserialize)]
struct LivretBody {
    element_code: String,
    element_libelle: String,
    observe_le: NaiveDate,
    appreciation: String,
    niveau: Option<i16>,
}

async fn livret_saisir(
    State(st): State<AppState>,
    Path(jeton): Path<String>,
    Json(b): Json<LivretBody>,
) -> Res {
    let id = st
        .ent
        .lien_livret_saisir(
            &jeton,
            &b.element_code,
            &b.element_libelle,
            b.observe_le,
            &b.appreciation,
            b.niveau,
        )
        .await
        .map_err(map_db)?;
    Ok(publique(json!({ "id": id }), StatusCode::CREATED))
}

async fn assiduite(State(st): State<AppState>, Path(jeton): Path<String>) -> Res {
    let v = st.ent.lien_recaps(&jeton).await.map_err(map_db)?;
    Ok(publique(
        json!(v
            .into_iter()
            .map(crate::apprentissage_financement::recap_json)
            .map(|mut r| {
                // Le signalement de l'apprenti reste interne à l'établissement.
                if let Some(o) = r.as_object_mut() {
                    o.remove("signalement");
                }
                r
            })
            .collect::<Vec<_>>()),
        StatusCode::OK,
    ))
}

async fn informations(State(st): State<AppState>, Path(jeton): Path<String>) -> Res {
    let v = st.ent.lien_infos_employeur(&jeton).await.map_err(map_db)?;
    Ok(publique(
        json!(v
            .iter()
            .map(crate::apprentissage_financement::info_json)
            .collect::<Vec<_>>()),
        StatusCode::OK,
    ))
}

#[derive(Deserialize)]
struct AttestationBody {
    du: NaiveDate,
    au: NaiveDate,
    texte: String,
}

async fn attestation_deposer(
    State(st): State<AppState>,
    Path(jeton): Path<String>,
    Json(b): Json<AttestationBody>,
) -> Res {
    st.ent
        .lien_attestation_deposer(&jeton, b.du, b.au, &b.texte)
        .await
        .map_err(map_db)?;
    Ok(publique(json!({ "ok": true }), StatusCode::CREATED))
}

async fn visites(State(st): State<AppState>, Path(jeton): Path<String>) -> Res {
    let v = st.ent.lien_visites(&jeton).await.map_err(map_db)?;
    Ok(publique(
        json!(v
            .into_iter()
            .map(|x| json!({"id": x.id, "prevue_le": x.prevue_le, "lieu": x.lieu, "etat": x.etat, "confirmee_le": x.confirmee_le}))
            .collect::<Vec<_>>()),
        StatusCode::OK,
    ))
}

async fn visite_confirmer(
    State(st): State<AppState>,
    Path((jeton, id)): Path<(String, Uuid)>,
) -> Res {
    st.ent
        .lien_visite_confirmer(&jeton, id)
        .await
        .map_err(map_db)?;
    Ok(publique(json!({ "ok": true }), StatusCode::OK))
}

async fn entretiens(State(st): State<AppState>, Path(jeton): Path<String>) -> Res {
    let v = st.ent.lien_entretiens(&jeton).await.map_err(map_db)?;
    Ok(publique(
        json!(v
            .into_iter()
            .map(|e| {
                let etat = e.etat();
                json!({"id": e.id, "tenu_le": e.tenu_le, "compte_rendu": e.compte_rendu, "etat": etat,
                    "signe_apprenti_le": e.signe_apprenti_le, "signe_maitre_le": e.signe_maitre_le, "signe_formateur_le": e.signe_formateur_le})
            })
            .collect::<Vec<_>>()),
        StatusCode::OK,
    ))
}

async fn entretien_signer(
    State(st): State<AppState>,
    Path((jeton, id)): Path<(String, Uuid)>,
) -> Res {
    st.ent
        .lien_entretien_signer(&jeton, id)
        .await
        .map_err(map_db)?;
    Ok(publique(json!({ "ok": true }), StatusCode::OK))
}
