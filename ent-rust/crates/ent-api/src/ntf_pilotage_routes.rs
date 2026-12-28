//! Socle 8, lots N13 et N8 : pilotage des envois (journal, preuve, durées, budget, canaux), suivi par la vie scolaire
//! (« à prévenir autrement », bilan, SMS reçus) et retour du fournisseur. Traduction HTTP ↔ `ent-db` ; aucune règle ici.
//!
//! Le retour du fournisseur est la seule route sans session : elle est **fermée** tant que `ENT_NTF_RETOURS_SECRET` n'est pas
//! posé (16 caractères au moins), signée par HMAC-SHA256 du corps (`x-ent-signature`), bornée en taille et idempotente.

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::NaiveDate;
use ent_db::ntf::pilotage::{
    APrevenir, Bilan, BilanPurge, Bruit, BudgetVue, Conservation, DossierPreuve, FiltreJournal,
    GelPurge, LigneJournal, Registre, ReglageBudget, SmsEntrantVu,
};
use ent_db::ntf::retours::{signature_valide, Rappel, TypeRetour};
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/notifications/journal", get(journal))
        .route("/notifications/preuve", get(preuve))
        .route("/notifications/remises/{id}/demasquer", post(demasquer))
        .route("/notifications/registre", get(registre))
        .route(
            "/notifications/conservation",
            get(conservation).put(regler_conservation),
        )
        .route("/notifications/purge", post(purger))
        .route("/notifications/gels", get(gels).post(geler))
        .route("/notifications/gels/{id}/lever", post(lever_gel))
        .route("/notifications/budget", get(budget).put(regler_budget))
        .route("/notifications/canaux/{canal}", put(suspendre_canal))
        .route("/notifications/bruit", get(bruit))
        .route("/notifications/a-prevenir", get(a_prevenir))
        .route(
            "/notifications/a-prevenir/{id}/resultat",
            post(resultat_appel),
        )
        .route("/notifications/bilan", get(bilan))
        .route("/notifications/sms-recus", get(sms_recus))
        .route("/notifications/sms-recus/{id}/traiter", post(traiter_sms))
        .route(
            "/notifications/retours/{etablissement_id}",
            post(retour).layer(DefaultBodyLimit::max(8 * 1024)),
        )
}

macro_rules! lecture {
    ($nom:ident, $methode:ident, $type:ty) => {
        async fn $nom(State(s): State<AppState>, se: EntSession) -> Res<Json<$type>> {
            s.ent
                .$methode(se.etablissement_id, se.user_id, &se.role)
                .await
                .map(Json)
                .map_err(map_db)
        }
    };
}

lecture!(registre, ntf_registre_for_actor, Registre);
lecture!(conservation, ntf_conservation_for_actor, Conservation);
lecture!(purger, ntf_purger_for_actor, BilanPurge);
lecture!(gels, ntf_gels_purge_for_actor, Vec<GelPurge>);
lecture!(budget, ntf_budget_for_actor, BudgetVue);
lecture!(bruit, ntf_bruit_for_actor, Bruit);
lecture!(a_prevenir, ntf_a_prevenir_for_actor, Vec<APrevenir>);
lecture!(bilan, ntf_bilan_matin_for_actor, Bilan);
lecture!(sms_recus, ntf_sms_entrants_for_actor, Vec<SmsEntrantVu>);

async fn journal(
    State(s): State<AppState>,
    se: EntSession,
    Query(f): Query<FiltreJournal>,
) -> Res<Json<Vec<LigneJournal>>> {
    s.ent
        .ntf_journal_for_actor(se.etablissement_id, se.user_id, &se.role, f)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn preuve(
    State(s): State<AppState>,
    se: EntSession,
    Query(f): Query<FiltreJournal>,
) -> Res<Json<DossierPreuve>> {
    s.ent
        .ntf_preuve_for_actor(se.etablissement_id, se.user_id, &se.role, f)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct MotifBody {
    motif: String,
}

async fn demasquer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MotifBody>,
) -> Res<Json<String>> {
    s.ent
        .ntf_demasquer_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b.motif)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn regler_conservation(
    State(s): State<AppState>,
    se: EntSession,
    Json(c): Json<Conservation>,
) -> Res<Json<Conservation>> {
    s.ent
        .ntf_regler_conservation_for_actor(se.etablissement_id, se.user_id, &se.role, c)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct GelBody {
    avis_id: Uuid,
    motif: String,
    jusqu_au: NaiveDate,
}

async fn geler(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<GelBody>,
) -> Res<StatusCode> {
    s.ent
        .ntf_geler_purge_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            b.avis_id,
            &b.motif,
            b.jusqu_au,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn lever_gel(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .ntf_lever_gel_purge_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn regler_budget(
    State(s): State<AppState>,
    se: EntSession,
    Json(r): Json<ReglageBudget>,
) -> Res<Json<BudgetVue>> {
    s.ent
        .ntf_regler_budget_for_actor(se.etablissement_id, se.user_id, &se.role, r)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct CanalBody {
    suspendu: bool,
}

async fn suspendre_canal(
    State(s): State<AppState>,
    se: EntSession,
    Path(canal): Path<String>,
    Json(b): Json<CanalBody>,
) -> Res<StatusCode> {
    s.ent
        .ntf_suspendre_canal_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            &canal,
            b.suspendu,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct ResultatBody {
    resultat: String,
}

async fn resultat_appel(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ResultatBody>,
) -> Res<StatusCode> {
    s.ent
        .ntf_resultat_appel_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b.resultat)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn traiter_sms(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .ntf_traiter_sms_entrant_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct RappelBody {
    canal: String,
    /// `sms_recu`, ou l'un des retours d'envoi (`remis`, `echec`, `rebond_definitif`, `rebond_temporaire`, `plainte`).
    #[serde(rename = "type")]
    type_rappel: String,
    reference: String,
    #[serde(default)]
    expediteur: String,
    #[serde(default)]
    texte: String,
}

async fn retour(
    State(s): State<AppState>,
    Path(etab): Path<Uuid>,
    headers: HeaderMap,
    corps: Bytes,
) -> Res<StatusCode> {
    let refus = || (StatusCode::UNAUTHORIZED, "rappel refusé".to_string());
    let secret = std::env::var("ENT_NTF_RETOURS_SECRET").map_err(|_| refus())?;
    let signature = headers
        .get("x-ent-signature")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    if !signature_valide(&secret, &corps, signature) {
        return Err(refus());
    }
    let invalide = || (StatusCode::BAD_REQUEST, "rappel invalide".to_string());
    let b: RappelBody = serde_json::from_slice(&corps).map_err(|_| invalide())?;
    if !matches!(b.canal.as_str(), "sms" | "email")
        || b.reference.is_empty()
        || b.reference.len() > 200
    {
        return Err(invalide());
    }
    let rappel = if b.type_rappel == "sms_recu" {
        Rappel::SmsRecu {
            reference: &b.reference,
            expediteur: &b.expediteur,
            texte: &b.texte,
        }
    } else {
        let type_retour = TypeRetour::depuis_code(&b.type_rappel).ok_or_else(invalide)?;
        Rappel::Accuse {
            canal: &b.canal,
            reference: &b.reference,
            type_retour,
        }
    };
    s.ent
        .ntf_appliquer_rappel(etab, rappel)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}
