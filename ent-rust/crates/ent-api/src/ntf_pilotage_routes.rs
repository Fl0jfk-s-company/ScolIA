//! Socle 8, lots N13 et N8 : pilotage des envois (journal, preuve, durées, budget, canaux), suivi par la vie scolaire
//! (« à prévenir autrement », bilan, SMS reçus) et retour du fournisseur. Traduction HTTP ↔ `ent-db` ; aucune règle ici.
//!
//! Le retour du fournisseur est la seule route sans session : elle est **fermée** tant que `ENT_NTF_RETOURS_SECRET` n'est pas
//! posé (16 caractères au moins), signée par HMAC-SHA256 du corps (`x-ent-signature`), bornée en taille et idempotente.

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Html;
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
        // RFC 8058 : sans session, le jeton du message fait foi. Le GET n'écrit rien.
        .route(
            "/notifications/desabonnement/{etablissement_id}/{jeton}",
            get(page_desabonnement).post(desabonner),
        )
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

async fn page_desabonnement() -> Html<&'static str> {
    Html(
        "<!DOCTYPE html><html lang=\"fr\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\">\
         <title>Ne plus recevoir ces avis</title></head><body><main><h1>Ne plus recevoir ces avis par e-mail</h1>\
         <p>Les avis importants (absence, sécurité) continueront de vous parvenir.</p>\
         <form method=\"post\"><button type=\"submit\">Confirmer</button></form></main></body></html>",
    )
}

async fn desabonner(
    State(s): State<AppState>,
    Path((etab, jeton)): Path<(Uuid, String)>,
) -> Res<Html<&'static str>> {
    let fait = s.ent.ntf_desabonner(etab, &jeton).await.map_err(map_db)?;
    if !fait {
        return Err((StatusCode::NOT_FOUND, "Ce lien n'est plus valable.".into()));
    }
    Ok(Html(
        "<!DOCTYPE html><html lang=\"fr\"><head><meta charset=\"utf-8\"><title>C'est noté</title></head>\
         <body><main><h1>C'est noté</h1><p>Vous ne recevrez plus ce type d'avis par e-mail.</p></main></body></html>",
    ))
}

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

#[cfg(test)]
mod tests_contrat_mobile {
    use chrono::TimeZone;
    use ent_db::ntf::pilotage::{APrevenir, Bilan, SmsEntrantVu};
    use std::path::PathBuf;
    use uuid::Uuid;

    /// Les fixtures lues par les applis (Kotlin et Swift) sont exactement ce que le serveur sérialise.
    /// `ENT_ECRIRE_FIXTURES=1` les réécrit.
    fn verifier(nom: &str, route: &str, statut: u16, corps: serde_json::Value) {
        let attendu = serde_json::json!({ "route": route, "statut": statut, "corps": corps });
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../../contrat/mobile/familles_a_prevenir/{nom}.json"
        ));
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
    fn fixtures_familles_identiques_aux_types() {
        let le = chrono::Utc
            .with_ymd_and_hms(2026, 12, 14, 8, 30, 0)
            .unwrap();
        let bilan = Bilan {
            prevenues: 12,
            lues: 9,
            a_verifier: 2,
            non_jointes: 1,
        };
        verifier(
            "bilan",
            "GET /notifications/bilan",
            200,
            serde_json::to_value(bilan).unwrap(),
        );
        let a = APrevenir {
            id: Uuid::from_u128(1),
            avis_id: Uuid::from_u128(2),
            libelle: "Absence".into(),
            eleve: Some("Lina Durand".into()),
            destinataire: "Camille Durand".into(),
            personne_id: Some(Uuid::from_u128(3)),
            echeance: le,
            en_retard: true,
        };
        verifier(
            "a_prevenir",
            "GET /notifications/a-prevenir",
            200,
            serde_json::to_value(vec![a]).unwrap(),
        );
        verifier(
            "resultat",
            "POST /notifications/a-prevenir/{id}/resultat",
            204,
            serde_json::Value::Null,
        );
        let s = SmsEntrantVu {
            id: Uuid::from_u128(4),
            recu_le: le,
            expediteur: "06 ** ** ** 00".into(),
            personne: None,
            personne_id: None,
            texte: "Lina sera en retard.".into(),
            classement: "autre".into(),
            traite: false,
        };
        verifier(
            "sms",
            "GET /notifications/sms-recus",
            200,
            serde_json::to_value(vec![s]).unwrap(),
        );
        verifier(
            "traiter",
            "POST /notifications/sms-recus/{id}/traiter",
            204,
            serde_json::Value::Null,
        );
    }
}
