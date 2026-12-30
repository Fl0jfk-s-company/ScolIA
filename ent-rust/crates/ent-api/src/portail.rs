//! Socle 29 : l'accueil (`GET /portail/aujourdhui`, lot P1) et ce qui le règle (lots P7 à P13, P16).
//!
//! L'autorité est `ent-db` (`portail.rs`, `portail_alerte.rs`, `portail_perso.rs`) : chaque tuile est rendue par le
//! service propriétaire sous les droits de la session ; les routes ne font que traduire HTTP ↔ service.
//! Le jour est celui de l'établissement (`maintenant_local`), jamais la date UTC.

use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, HeaderName, HeaderValue, StatusCode};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use ent_db::PgEnt;
use ent_types::portail::{PortailAujourdhui, ProfilPortail};
use ent_types::portail_langue::{dictionnaire, droite_a_gauche};
use ent_types::portail_perso::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

/// Témoin d'un poste partagé : n'ouvre aucune session, dit seulement « ici, écran discret et fermeture rapide ».
const COOKIE_POSTE: &str = "scolia_poste_partage";
const ENTETE_POSTE: &str = "x-ent-poste-partage";

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/portail/aujourdhui", get(aujourdhui))
        .route("/portail/session", get(session_portail))
        .route("/portail/resume", get(resume))
        .route("/portail/alerte/en-securite", post(en_securite))
        .route(
            "/portail/preferences",
            get(preferences).put(preferences_ecrire),
        )
        .route("/portail/langue", get(langue))
        .route("/portail/etablissements", get(etablissements))
        .route("/portail/rappels", get(rappels).post(rappel_creer))
        .route(
            "/portail/rappels/{id}",
            put(rappel_modifier).delete(rappel_supprimer),
        )
        .route("/portail/modeles/{profil}", get(modele).put(modele_ecrire))
        .route("/portail/voir-comme/{profil}", get(voir_comme))
        .route("/portail/liens", get(liens).put(liens_ecrire))
        .route("/portail/reglages", get(reglages).put(reglages_ecrire))
        .route("/portail/journal", get(journal))
        .route("/portail/postes", get(postes).post(poste_declarer))
        .route("/portail/postes/{id}", delete(poste_retirer))
        .route("/portail/audience", get(audience).post(mesurer))
        .route("/retours", get(retours_miens).post(retour_envoyer))
        .route("/retours/a-traiter", get(retours_a_traiter))
        .route("/retours/{id}", put(retour_traiter))
}

/// Le relais web transmet le témoin en en-tête (il ne laisse passer aucun cookie).
fn jeton_poste(h: &HeaderMap) -> Option<&str> {
    h.get(ENTETE_POSTE)?.to_str().ok()
}

fn profil(code: &str) -> Res<ProfilPortail> {
    profil_de_code(code).ok_or((StatusCode::NOT_FOUND, "profil inconnu".into()))
}

#[derive(Deserialize)]
struct Affichage {
    /// `false` : la personne a demandé le détail ; `true` : elle a demandé le mode discret pour cette fois.
    discret: Option<bool>,
}

/// Heure de l'établissement, outre-mer compris.
async fn maintenant(s: &AppState, se: &EntSession) -> Res<chrono::NaiveDateTime> {
    s.ent
        .maintenant_etablissement(se.etablissement_id)
        .await
        .map_err(map_db)
}

async fn aujourdhui(
    State(state): State<AppState>,
    session: EntSession,
    Query(q): Query<Affichage>,
    entetes: HeaderMap,
) -> Res<Json<PortailAujourdhui>> {
    let mut page = state
        .ent
        .portail_aujourdhui(
            session.etablissement_id,
            session.user_id,
            &session.role,
            maintenant(&state, &session).await?,
        )
        .await
        .map_err(map_db)?;
    if let Some(j) = jeton_poste(&entetes) {
        page.poste = state
            .ent
            .portail_poste_reconnu(session.etablissement_id, j)
            .await
            .map_err(map_db)?;
    }
    let discret = q
        .discret
        .unwrap_or(page.mode_discret || page.poste.is_some());
    PgEnt::portail_discretion(&mut page, discret);
    Ok(Json(page))
}

async fn session_portail(
    State(s): State<AppState>,
    se: EntSession,
    entetes: HeaderMap,
) -> Res<Json<SessionPortail>> {
    let langue = s
        .ent
        .portail_langue(se.etablissement_id, se.user_id, &se.role)
        .await
        .map_err(map_db)?;
    let poste = match jeton_poste(&entetes) {
        Some(j) => s
            .ent
            .portail_poste_reconnu(se.etablissement_id, j)
            .await
            .map_err(map_db)?,
        None => None,
    };
    if let Some(p) = &poste {
        s.ent
            .portail_poste_borner(se.session_id, p.inactivite_minutes)
            .await
            .map_err(map_db)?;
    }
    let alerte = s
        .ent
        .portail_alerte_consigne(se.etablissement_id, &se.role, maintenant(&s, &se).await?)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "alerte en cours non lue");
            None
        });
    let mesure = s
        .ent
        .portail_mesure_permise(se.etablissement_id, se.user_id)
        .await
        .map_err(map_db)?;
    let (modules, prevue_le) = s
        .ent
        .ouverture_vue(se.etablissement_id, &se.role)
        .await
        .map_err(map_db)?;
    let porte_fermee = prevue_le.map(|(porte, prevue_le)| PorteFermee {
        message: crate::ouverture::info_porte(porte).into(),
        prevue_le,
    });
    // Un bandeau illisible ne doit jamais empêcher d'entrer.
    let service = s
        .ent
        .bandeau_service(se.etablissement_id)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "état du service non lu");
            None
        });
    Ok(Json(SessionPortail {
        droite_a_gauche: droite_a_gauche(&langue),
        langue,
        poste,
        mesure,
        modules,
        porte_fermee,
        service,
        alerte,
    }))
}

async fn resume(State(s): State<AppState>, se: EntSession) -> Res<Json<ResumePortail>> {
    s.ent
        .portail_resume(
            se.etablissement_id,
            se.user_id,
            &se.role,
            maintenant(&s, &se).await?,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn en_securite(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<EnSecurite>,
) -> Res<Json<EnSecuriteFait>> {
    let (en_securite, manquants) = s
        .ent
        .portail_en_securite(
            se.etablissement_id,
            se.user_id,
            &se.role,
            &b.manquants,
            &b.retrouves,
            chrono::Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(Json(EnSecuriteFait {
        en_securite,
        manquants,
    }))
}

async fn preferences(State(s): State<AppState>, se: EntSession) -> Res<Json<PreferencesPortail>> {
    s.ent
        .portail_preferences(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn preferences_ecrire(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<EnregistrerPreferences>,
) -> Res<Json<PreferencesPortail>> {
    s.ent
        .portail_preferences_enregistrer(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

/// Langue choisie et dictionnaire de l'interface, pour l'appli (le site porte déjà le dictionnaire).
async fn langue(State(s): State<AppState>, se: EntSession) -> Res<Json<DictionnaireLangue>> {
    let langue = s
        .ent
        .portail_langue(se.etablissement_id, se.user_id, &se.role)
        .await
        .map_err(map_db)?;
    Ok(Json(DictionnaireLangue {
        droite_a_gauche: droite_a_gauche(&langue),
        phrases: dictionnaire(&langue)
            .into_iter()
            .map(|(fr, traduction)| PhraseTraduite { fr, traduction })
            .collect(),
        langue,
    }))
}

async fn etablissements(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<Vec<EtablissementDeLaPersonne>>> {
    s.ent
        .portail_mes_etablissements(se.etablissement_id, se.user_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn rappels(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<RappelPersonnel>>> {
    let jour = maintenant(&s, &se).await?.date();
    s.ent
        .rappels_miens(se.etablissement_id, se.user_id, &se.role, jour)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn rappel_creer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<EcrireRappel>,
) -> Res<(StatusCode, Json<Vec<RappelPersonnel>>)> {
    let jour = maintenant(&s, &se).await?.date();
    s.ent
        .rappel_creer(se.etablissement_id, se.user_id, &se.role, &b, jour)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, rappels(State(s), se).await?))
}

async fn rappel_modifier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<EcrireRappel>,
) -> Res<StatusCode> {
    s.ent
        .rappel_modifier(se.etablissement_id, se.user_id, id, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn rappel_supprimer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .rappel_supprimer(se.etablissement_id, se.user_id, id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn modele(
    State(s): State<AppState>,
    se: EntSession,
    Path(p): Path<String>,
) -> Res<Json<ModelePortail>> {
    s.ent
        .portail_modele(se.etablissement_id, se.user_id, &se.role, profil(&p)?)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn modele_ecrire(
    State(s): State<AppState>,
    se: EntSession,
    Path(p): Path<String>,
    Json(b): Json<EnregistrerModele>,
) -> Res<Json<ModelePortail>> {
    s.ent
        .portail_modele_enregistrer(se.etablissement_id, se.user_id, &se.role, profil(&p)?, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn voir_comme(
    State(s): State<AppState>,
    se: EntSession,
    Path(p): Path<String>,
) -> Res<Json<PortailAujourdhui>> {
    let jour = maintenant(&s, &se).await?.date();
    s.ent
        .portail_voir_comme(se.etablissement_id, se.user_id, &se.role, profil(&p)?, jour)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn liens(State(s): State<AppState>, se: EntSession) -> Res<Json<LiensEtablissement>> {
    s.ent
        .portail_liens(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn liens_ecrire(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<LiensEtablissement>,
) -> Res<Json<LiensEtablissement>> {
    s.ent
        .portail_liens_enregistrer(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn reglages(State(s): State<AppState>, se: EntSession) -> Res<Json<ReglagePortailEtab>> {
    s.ent
        .portail_reglage_etab(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn reglages_ecrire(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ReglagePortailEtab>,
) -> Res<Json<ReglagePortailEtab>> {
    s.ent
        .portail_reglage_etab_enregistrer(se.etablissement_id, se.user_id, &se.role, b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn journal(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<JournalPortail>>> {
    s.ent
        .portail_journal(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn postes(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<PostePartage>>> {
    s.ent
        .portail_postes(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

/// Le navigateur qui fait la demande devient le poste partagé : le témoin part en cookie `HttpOnly`, jamais à l'écran.
async fn poste_declarer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<CreerPostePartage>,
) -> Res<(
    StatusCode,
    [(HeaderName, HeaderValue); 1],
    Json<PostePartage>,
)> {
    let (poste, jeton) = s
        .ent
        .portail_poste_declarer(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map_err(map_db)?;
    let cookie = format!(
        "{COOKIE_POSTE}={jeton}; Path=/; Max-Age=34560000; HttpOnly; Secure; SameSite=Strict"
    );
    let cookie = HeaderValue::from_str(&cookie).map_err(|_| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            "poste non enregistré".to_string(),
        )
    })?;
    Ok((
        StatusCode::CREATED,
        [(header::SET_COOKIE, cookie)],
        Json(poste),
    ))
}

async fn poste_retirer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .portail_poste_retirer(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct Periode {
    jours: Option<i64>,
}

async fn audience(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<Periode>,
) -> Res<Json<Audience>> {
    s.ent
        .portail_audience(
            se.etablissement_id,
            se.user_id,
            &se.role,
            q.jours.unwrap_or(30),
            maintenant(&s, &se).await?.date(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn mesurer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<CompterEcran>,
) -> Res<StatusCode> {
    s.ent
        .portail_mesurer(
            se.etablissement_id,
            se.user_id,
            &se.role,
            &b,
            maintenant(&s, &se).await?.date(),
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn retours_miens(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<RetourDto>>> {
    s.ent
        .retours_miens(se.etablissement_id, se.user_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn retour_envoyer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<EnvoyerRetour>,
) -> Res<StatusCode> {
    s.ent
        .retour_envoyer(se.etablissement_id, se.user_id, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn retours_a_traiter(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<RetourDto>>> {
    s.ent
        .retours_a_traiter(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn retour_traiter(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<TraiterRetour>,
) -> Res<StatusCode> {
    s.ent
        .retour_traiter(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}
