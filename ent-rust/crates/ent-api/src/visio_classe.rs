//! Routes du socle 33, lots VI1 à VI5 et VI10 : salles de tous les contextes, salle d'attente, modération, chat,
//! appels, invités, présence, sous-groupes, sondage, préférences. L'établissement et l'acteur viennent de la session
//! (sauf l'entrée d'un invité, vérifiée par lien et code) ; aucune règle ici : `ent-db` et `ent-visio` décident.

use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post};
use axum::{Json, Router};
use chrono::{Datelike, NaiveDate, Utc};
use ent_db::{
    EntreeClasse, EntreeInvite, ModerationVisio, NouvelleDistance, NouvelleInvitation,
    PreferencesVisio, ReglagesVisio,
};
use ent_visio::Contexte;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::{base_url_publique, map_db};
use crate::visio_classe_media::serveur_media;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/visio/salles/{contexte}/{id}/rejoindre", post(rejoindre))
        .route("/visio/salles/{contexte}/{id}/invitations", post(inviter))
        .route("/visio/invitations/{id}", delete(revoquer))
        .route("/visio/invitation/entrer", post(invite_entrer))
        .route("/visio/du-jour", get(du_jour))
        .route("/visio/sessions/{id}", get(etat))
        .route("/visio/sessions/{id}/admission", post(admission))
        .route("/visio/sessions/{id}/moderation", post(moderation))
        .route("/visio/sessions/{id}/quitter", post(quitter))
        .route("/visio/sessions/{id}/terminer", post(terminer))
        .route("/visio/sessions/{id}/main", post(main_levee))
        .route("/visio/sessions/{id}/messages", post(ecrire))
        .route("/visio/sessions/{id}/signaler", post(signaler))
        .route("/visio/sessions/{id}/conserver-chat", post(conserver_chat))
        .route("/visio/sessions/{id}/sous-groupes", post(sous_groupes))
        .route("/visio/sessions/{id}/sous-groupes/rappeler", post(rappeler))
        .route(
            "/visio/sessions/{id}/sous-groupes/{groupe}/entrer",
            post(entrer_sous_groupe),
        )
        .route(
            "/visio/sessions/{id}/sondage",
            get(sondage).post(lancer_sondage),
        )
        .route(
            "/visio/sessions/{id}/sondage/{sondage}",
            post(repondre_sondage),
        )
        .route("/visio/sessions/{id}/support", post(support))
        .route("/visio/sessions/{id}/mettre-a-part", post(mettre_a_part))
        .route("/visio/sessions/{id}/transferer", post(transferer))
        .route("/visio/appels/entrants", get(entrants))
        .route("/visio/appels/conversation/{id}", post(appeler))
        .route("/visio/appels/{id}/reponse", post(repondre_appel))
        .route("/visio/rdv/{creneau_id}/attente", get(attente))
        .route("/visio/seances/{id}/presence", get(presence))
        .route("/visio/historique", get(historique))
        .route("/visio/distances", get(distances).post(poser_distance))
        .route("/visio/distances/{id}", patch(modifier_distance))
        .route("/visio/reglages", get(reglages).put(regler))
        .route(
            "/visio/preferences",
            get(preferences).put(enregistrer_preferences),
        )
        .route("/visio/charte", get(charte).post(accuser_charte))
}

fn contexte(c: &str) -> Res<Contexte> {
    Contexte::depuis_code(c).ok_or((StatusCode::NOT_FOUND, "introuvable".to_string()))
}

/// Réponse qui porte un jeton : jamais mise en cache.
fn sans_cache<T: Serialize>(t: T) -> Response {
    let mut r = Json(t).into_response();
    r.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

#[derive(Debug, Serialize)]
struct EntreeSalleDto {
    etat: &'static str,
    session_id: Option<Uuid>,
    url: Option<String>,
    salle: Option<String>,
    jeton: Option<String>,
    role: Option<&'static str>,
}

fn dto(url: String, e: EntreeClasse) -> Response {
    sans_cache(match e {
        EntreeClasse::EnAttente { session_id } => EntreeSalleDto {
            etat: "attente",
            session_id: Some(session_id),
            url: None,
            salle: None,
            jeton: None,
            role: None,
        },
        EntreeClasse::Admis {
            session_id,
            role,
            nom_media,
            jeton,
        } => EntreeSalleDto {
            etat: "admis",
            session_id: Some(session_id),
            url: Some(url),
            salle: Some(nom_media),
            jeton: Some(jeton.jeton),
            role: Some(role.code()),
        },
    })
}

async fn rejoindre(
    State(s): State<AppState>,
    se: EntSession,
    Path((c, id)): Path<(String, Uuid)>,
) -> Res<Response> {
    let (url, media) = serveur_media()?;
    let e = s
        .ent
        .visio_classe_rejoindre_a(
            se.etablissement_id,
            se.user_id,
            &se.role,
            contexte(&c)?,
            id,
            &*media,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(dto(url, e))
}

#[derive(Deserialize)]
struct Jour {
    jour: Option<NaiveDate>,
}

async fn du_jour(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<Jour>,
) -> Res<Response> {
    let maintenant = Utc::now();
    let l = s
        .ent
        .visio_classe_du_jour_a(
            se.etablissement_id,
            se.user_id,
            &se.role,
            q.jour.unwrap_or_else(domain_eleve::horloge::jour_paris),
            maintenant,
        )
        .await
        .map_err(map_db)?;
    Ok(Json(l).into_response())
}

async fn etat(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<Response> {
    let e = s
        .ent
        .visio_classe_etat(se.etablissement_id, se.user_id, id)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(e))
}

#[derive(Deserialize)]
struct Admission {
    personne_id: Uuid,
    admettre: bool,
}

async fn admission(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Admission>,
) -> Res<StatusCode> {
    s.ent
        .visio_classe_decider_a(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            b.personne_id,
            b.admettre,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn moderation(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(g): Json<ModerationVisio>,
) -> Res<StatusCode> {
    let (_, media) = serveur_media()?;
    s.ent
        .visio_classe_moderer_a(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            g,
            &*media,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn quitter(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    let (_, media) = serveur_media()?;
    s.ent
        .visio_classe_quitter_a(se.etablissement_id, se.user_id, id, &*media, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn terminer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    let (_, media) = serveur_media()?;
    s.ent
        .visio_classe_terminer_a(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            &*media,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct Main {
    levee: bool,
}

async fn main_levee(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Main>,
) -> Res<StatusCode> {
    s.ent
        .visio_classe_main_a(se.etablissement_id, se.user_id, id, b.levee, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct Ecrit {
    #[serde(default = "nature_message")]
    nature: String,
    texte: String,
    destinataire_id: Option<Uuid>,
}

fn nature_message() -> String {
    "message".to_string()
}

async fn ecrire(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Ecrit>,
) -> Res<StatusCode> {
    s.ent
        .visio_classe_ecrire_a(
            se.etablissement_id,
            se.user_id,
            id,
            &b.nature,
            &b.texte,
            b.destinataire_id,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct Signalement {
    motif_code: String,
}

async fn signaler(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Signalement>,
) -> Res<StatusCode> {
    s.ent
        .visio_classe_signaler_a(
            se.etablissement_id,
            se.user_id,
            id,
            &b.motif_code,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn conserver_chat(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .visio_classe_conserver_chat_a(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct SousGroupes {
    groupes: Vec<Vec<Uuid>>,
    duree_min: i64,
}

async fn sous_groupes(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SousGroupes>,
) -> Res<Response> {
    let l = s
        .ent
        .visio_sous_groupes_creer_a(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            b.groupes,
            b.duree_min,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(Json(l).into_response())
}

async fn rappeler(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    let (_, media) = serveur_media()?;
    s.ent
        .visio_sous_groupes_rappeler_a(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            &*media,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn entrer_sous_groupe(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, groupe)): Path<(Uuid, Uuid)>,
) -> Res<Response> {
    let (url, media) = serveur_media()?;
    let e = s
        .ent
        .visio_sous_groupe_entrer_a(
            se.etablissement_id,
            se.user_id,
            id,
            groupe,
            &*media,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(dto(url, e))
}

#[derive(Deserialize)]
struct NouveauSondage {
    question: String,
    options: Vec<String>,
    #[serde(default)]
    nominatif: bool,
}

async fn lancer_sondage(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<NouveauSondage>,
) -> Res<Response> {
    let sondage = s
        .ent
        .visio_sondage_lancer_a(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            &b.question,
            b.options,
            b.nominatif,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok((
        StatusCode::CREATED,
        Json(serde_json::json!({ "id": sondage })),
    )
        .into_response())
}

async fn sondage(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<Response> {
    let r = s
        .ent
        .visio_sondage_a(se.etablissement_id, se.user_id, id)
        .await
        .map_err(map_db)?;
    Ok(Json(r).into_response())
}

#[derive(Deserialize)]
struct ReponseSondage {
    /// Absent : l'hôte clôt le sondage.
    rang: Option<i16>,
}

async fn repondre_sondage(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, sondage)): Path<(Uuid, Uuid)>,
    Json(b): Json<ReponseSondage>,
) -> Res<StatusCode> {
    s.ent
        .visio_sondage_repondre_a(
            se.etablissement_id,
            se.user_id,
            id,
            sondage,
            b.rang,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct Support {
    element_id: Option<Uuid>,
}

async fn support(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Support>,
) -> Res<StatusCode> {
    s.ent
        .visio_support_montrer_a(se.etablissement_id, se.user_id, &se.role, id, b.element_id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct APart {
    personnes: Vec<Uuid>,
}

async fn mettre_a_part(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<APart>,
) -> Res<StatusCode> {
    let (_, media) = serveur_media()?;
    s.ent
        .visio_mettre_a_part_a(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            b.personnes,
            &*media,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct Transfert {
    personne_id: Uuid,
    cible_session_id: Uuid,
}

async fn transferer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Transfert>,
) -> Res<StatusCode> {
    let (_, media) = serveur_media()?;
    s.ent
        .visio_transferer_a(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            b.personne_id,
            b.cible_session_id,
            &*media,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn entrants(State(s): State<AppState>, se: EntSession) -> Res<Response> {
    let l = s
        .ent
        .visio_appels_entrants_a(se.etablissement_id, se.user_id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(Json(l).into_response())
}

async fn appeler(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<Response> {
    let (url, media) = serveur_media()?;
    let e = s
        .ent
        .visio_appeler_a(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            &*media,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(dto(url, e))
}

#[derive(Deserialize)]
struct ReponseAppel {
    accepte: bool,
}

async fn repondre_appel(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ReponseAppel>,
) -> Res<Response> {
    let (url, media) = serveur_media()?;
    let e = s
        .ent
        .visio_appel_repondre_a(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            b.accepte,
            &*media,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(match e {
        Some(e) => dto(url, e),
        None => StatusCode::NO_CONTENT.into_response(),
    })
}

async fn attente(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<Response> {
    let a = s
        .ent
        .visio_attente_rdv_a(se.etablissement_id, se.user_id, id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(Json(a).into_response())
}

async fn presence(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Response> {
    let l = s
        .ent
        .visio_presence_seance_a(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map_err(map_db)?;
    Ok(Json(l).into_response())
}

async fn historique(State(s): State<AppState>, se: EntSession) -> Res<Response> {
    let l = s
        .ent
        .visio_historique(se.etablissement_id, se.user_id)
        .await
        .map_err(map_db)?;
    Ok(Json(l).into_response())
}

#[derive(Deserialize)]
struct Periode {
    du: NaiveDate,
    au: NaiveDate,
}

async fn distances(
    State(s): State<AppState>,
    se: EntSession,
    Query(p): Query<Periode>,
) -> Res<Response> {
    let l = s
        .ent
        .visio_distances_a(se.etablissement_id, se.user_id, &se.role, p.du, p.au)
        .await
        .map_err(map_db)?;
    Ok(Json(l).into_response())
}

async fn poser_distance(
    State(s): State<AppState>,
    se: EntSession,
    Json(n): Json<NouvelleDistance>,
) -> Res<Response> {
    let id = s
        .ent
        .visio_distance_poser_a(se.etablissement_id, se.user_id, &se.role, n, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(serde_json::json!({ "id": id }))).into_response())
}

#[derive(Deserialize)]
struct Prolongation {
    /// Absent : le dispositif est levé.
    au: Option<NaiveDate>,
}

async fn modifier_distance(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Prolongation>,
) -> Res<StatusCode> {
    s.ent
        .visio_distance_modifier_a(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            b.au,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn reglages(State(s): State<AppState>, se: EntSession) -> Res<Response> {
    let r = s
        .ent
        .visio_reglages(se.etablissement_id)
        .await
        .map_err(map_db)?;
    Ok(Json(r).into_response())
}

async fn regler(
    State(s): State<AppState>,
    se: EntSession,
    Json(r): Json<ReglagesVisio>,
) -> Res<StatusCode> {
    s.ent
        .visio_regler(se.etablissement_id, se.user_id, &se.role, r)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn preferences(State(s): State<AppState>, se: EntSession) -> Res<Response> {
    let r = s
        .ent
        .visio_preferences(se.etablissement_id, se.user_id)
        .await
        .map_err(map_db)?;
    Ok(Json(r).into_response())
}

async fn enregistrer_preferences(
    State(s): State<AppState>,
    se: EntSession,
    Json(p): Json<PreferencesVisio>,
) -> Res<StatusCode> {
    s.ent
        .visio_preferences_enregistrer(se.etablissement_id, se.user_id, &se.role, p)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn charte(State(s): State<AppState>, se: EntSession) -> Res<Response> {
    let lue = s
        .ent
        .visio_charte_lue(
            se.etablissement_id,
            se.user_id,
            domain_eleve::horloge::jour_paris().year(),
        )
        .await
        .map_err(map_db)?;
    Ok(Json(serde_json::json!({ "lue": lue })).into_response())
}

async fn accuser_charte(State(s): State<AppState>, se: EntSession) -> Res<StatusCode> {
    let maintenant = Utc::now();
    s.ent
        .visio_charte_accuser_a(
            se.etablissement_id,
            se.user_id,
            domain_eleve::horloge::jour_paris().year(),
            maintenant,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn inviter(
    State(s): State<AppState>,
    se: EntSession,
    Path((c, id)): Path<(String, Uuid)>,
    Json(n): Json<NouvelleInvitation>,
) -> Res<Response> {
    let base = base_url_publique();
    if base.is_empty() {
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            "adresse publique de l'ENT non configurée".to_string(),
        ));
    }
    let i = s
        .ent
        .visio_inviter_a(
            se.etablissement_id,
            se.user_id,
            &se.role,
            contexte(&c)?,
            id,
            n,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    // Le lien et le code ne sont rendus à personne : ils partent à l'invité.
    let envoye = s.ent.visio_envoyer_invitation(&i, &base).await;
    Ok((
        StatusCode::CREATED,
        Json(serde_json::json!({ "id": i.invite_id, "destinataire": i.destinataire_masque, "envoye": envoye })),
    )
        .into_response())
}

async fn revoquer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    let (_, media) = serveur_media()?;
    s.ent
        .visio_revoquer_invitation_a(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            &*media,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct Invite {
    lien: String,
    code: String,
}

/// **Sans session ENT** : le lien et le code font foi ; cinq codes faux bloquent l'invitation.
async fn invite_entrer(State(s): State<AppState>, Json(b): Json<Invite>) -> Res<Response> {
    let (url, media) = serveur_media()?;
    let e = s
        .ent
        .visio_invite_entrer_a(&b.lien, &b.code, &*media, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(sans_cache(match e {
        EntreeInvite::EnAttente => EntreeSalleDto {
            etat: "attente",
            session_id: None,
            url: None,
            salle: None,
            jeton: None,
            role: None,
        },
        EntreeInvite::Admis {
            role,
            nom_media,
            jeton,
        } => EntreeSalleDto {
            etat: "admis",
            session_id: None,
            url: Some(url),
            salle: Some(nom_media),
            jeton: Some(jeton.jeton),
            role: Some(role.code()),
        },
    }))
}

#[cfg(test)]
mod tests_contrat_mobile {
    use super::*;
    use ent_db::{AppelEntrant, EtatClasse, ParticipantVisio, SalleDuJour};
    use std::path::PathBuf;

    /// Les fixtures lues par les applis (Kotlin et Swift) sont exactement ce que ces types sérialisent.
    /// `ENT_ECRIRE_FIXTURES=1` les réécrit.
    fn verifier(nom: &str, route: &str, corps: serde_json::Value) {
        let attendu = serde_json::json!({ "route": route, "statut": 200, "corps": corps });
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../contrat/mobile/visio/{nom}.json"));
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

    fn v<T: Serialize>(t: T) -> serde_json::Value {
        serde_json::to_value(t).unwrap()
    }

    #[test]
    fn fixtures_mobiles_identiques_aux_types() {
        let id = |n: u128| Uuid::from_u128(n);
        let le = |s: &str| s.parse::<chrono::DateTime<Utc>>().unwrap();
        verifier(
            "du_jour",
            "GET /visio/du-jour",
            v(vec![SalleDuJour {
                contexte: "seance",
                contexte_id: id(1),
                debut: le("2026-12-28T08:00:00Z"),
                fin: le("2026-12-28T09:00:00Z"),
                hote: true,
            }]),
        );
        verifier(
            "entrants",
            "GET /visio/appels/entrants",
            v(vec![AppelEntrant {
                appel_id: id(2),
                conversation_id: id(3),
                appelant: "Claire Martin".into(),
                le: le("2026-12-28T08:00:00Z"),
            }]),
        );
        for (nom, etat, url, jeton) in [
            ("entree_attente", "attente", None, None),
            (
                "entree_admis",
                "admis",
                Some("wss://visio.scolia.fr"),
                Some("jeton-de-test"),
            ),
        ] {
            verifier(
                nom,
                "POST /visio/salles/{contexte}/{id}/rejoindre",
                v(EntreeSalleDto {
                    etat,
                    session_id: Some(id(4)),
                    url: url.map(Into::into),
                    salle: url.map(|_| "seance-0001".into()),
                    jeton: jeton.map(Into::into),
                    role: url.map(|_| "hote"),
                }),
            );
        }
        let personne = |n, nom: &str, role: &str, admis| ParticipantVisio {
            personne_id: id(n),
            nom: nom.into(),
            role: role.into(),
            invite: false,
            admis,
            main_levee: false,
            parole_retiree: false,
            partage_autorise: false,
            interprete: false,
        };
        verifier(
            "etat",
            "GET /visio/sessions/{id}",
            v(EtatClasse {
                session_id: id(4),
                fin_prevue: le("2026-12-28T09:00:00Z"),
                role: "hote",
                verrouillee: false,
                chat_ouvert: true,
                micros_verrouilles: false,
                cameras_verrouillees: false,
                support_element_id: None,
                participants: vec![
                    personne(5, "Claire Martin", "hote", true),
                    personne(6, "Paul Durand", "participant", false),
                ],
                messages: vec![],
                signalements: vec![],
                sous_groupe_id: None,
            }),
        );
        verifier(
            "creneaux_enseignant",
            "GET /rencontres/mes-creneaux",
            v(vec![ent_types::communication::LignePlanningDto {
                creneau_id: id(7),
                rencontre_id: id(8),
                enseignant_user_id: id(9),
                enseignant_nom: Some("Claire Martin".into()),
                debut: le("2026-12-28T17:00:00Z"),
                fin: le("2026-12-28T17:15:00Z"),
                statut: "reserve".into(),
                eleve_prenom: Some("Lina".into()),
                eleve_nom: Some("Durand".into()),
                responsable_nom: Some("Paul Durand".into()),
            }]),
        );
    }
}
