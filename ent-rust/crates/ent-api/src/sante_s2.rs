//! Routes du lot S2a du socle 34 (santé) : infirmerie ouverte ou fermée, envoi d'un élève, arrivée, repos, issue,
//! secours, premiers secours, corrections, file de l'infirmerie, vue de la vie scolaire, billet de retour, registre des
//! mouvements et urgences et son export (`34_SANTE.md` §10.1, §14.2, §30.6 ; SAN-120 à 129, 134 à 136, 301, 302, 318).
//!
//! L'autorité est `ent-db` (`sante_s2.rs` : actions `sante.envoyer`, `sante.registre.saisir`, `sante.registre.lire`,
//! `sante.premiers_secours`, `sante.mouvements.lire` du catalogue D-017, cercle de soins contrôlé par le service).
//! **Aucun contrôle de rôle codé en dur ici.** Toutes ces routes sont des chemins de santé : la garde du module les
//! ferme en N-0 (R-S35).

use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderName, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use ent_db::sante_s2::{
    Arrivee, Correction, DeclarationInfirmerie, EnvoiSuivi, Envoyer, EtatInfirmerie, Fermer,
    FermetureVue, FileInfirmerie, FiltreRegistre, Issue, MouvementVue, PremiersSecours,
    VueVieScolaire,
};
use ent_db::sante_urgence::{UrgenceClasse, UrgenceEnvoyee};
use ent_db::EntDbError;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        // Infirmerie ouverte ou fermée (CS-14, CS-63)
        .route("/sante/infirmerie/etat", get(etat))
        .route(
            "/sante/infirmerie/declaration",
            get(declaration).put(declarer),
        )
        .route("/sante/infirmerie/fermetures", post(fermer))
        .route(
            "/sante/infirmerie/fermetures/{id}/reouverture",
            post(rouvrir),
        )
        // Urgence en classe (SAN-308)
        .route("/sante/urgence-classe", post(urgence_classe))
        // Mouvements (SAN-120 à 127, 136, 301, 302, 318)
        .route("/sante/mouvements/envois", get(mes_envois).post(envoyer))
        .route("/sante/mouvements/arrivees", post(arrivee))
        .route("/sante/mouvements/premiers-secours", post(premiers_secours))
        .route("/sante/mouvements/file", get(file))
        .route("/sante/mouvements/vie-scolaire", get(vie_scolaire))
        .route("/sante/mouvements/{id}/repos", post(repos))
        .route("/sante/mouvements/{id}/issue", post(issue))
        .route(
            "/sante/mouvements/{id}/secours-arrives",
            post(secours_arrives),
        )
        .route("/sante/mouvements/{id}/validation", post(valider))
        .route("/sante/mouvements/{id}/corrections", post(corriger))
        // Registre des mouvements et urgences (SAN-134, 135)
        .route("/sante/registre", get(registre))
        .route("/sante/registre/export", get(registre_export))
}

async fn declaration(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<DeclarationInfirmerie>> {
    json(
        st.ent
            .sante_infirmerie_declaration_for_actor(s.etablissement_id, &s.role)
            .await,
    )
}

async fn declarer(
    State(st): State<AppState>,
    s: EntSession,
    Json(d): Json<DeclarationInfirmerie>,
) -> Res<Json<DeclarationInfirmerie>> {
    json(
        st.ent
            .sante_infirmerie_declarer_for_actor(s.etablissement_id, s.user_id, &s.role, d)
            .await,
    )
}

fn json<T: Serialize>(r: Result<T, EntDbError>) -> Res<Json<T>> {
    r.map(Json).map_err(map_db)
}

fn cree<T: Serialize>(r: Result<T, EntDbError>) -> Res<(StatusCode, Json<T>)> {
    r.map(|v| (StatusCode::CREATED, Json(v))).map_err(map_db)
}

async fn etat(State(st): State<AppState>, s: EntSession) -> Res<Json<EtatInfirmerie>> {
    json(
        st.ent
            .sante_infirmerie_etat_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn fermer(
    State(st): State<AppState>,
    s: EntSession,
    Json(f): Json<Fermer>,
) -> Res<(StatusCode, Json<FermetureVue>)> {
    cree(
        st.ent
            .sante_infirmerie_fermer_for_actor(s.etablissement_id, s.user_id, &s.role, f)
            .await,
    )
}

async fn rouvrir(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<FermetureVue>> {
    json(
        st.ent
            .sante_infirmerie_rouvrir_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn envoyer(
    State(st): State<AppState>,
    s: EntSession,
    Json(e): Json<Envoyer>,
) -> Res<(StatusCode, Json<EnvoiSuivi>)> {
    cree(
        st.ent
            .sante_envoyer_for_actor(s.etablissement_id, s.user_id, &s.role, e)
            .await,
    )
}

async fn mes_envois(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<EnvoiSuivi>>> {
    json(
        st.ent
            .sante_mes_envois_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn arrivee(
    State(st): State<AppState>,
    s: EntSession,
    Json(a): Json<Arrivee>,
) -> Res<(StatusCode, Json<MouvementVue>)> {
    cree(
        st.ent
            .sante_arrivee_for_actor(s.etablissement_id, s.user_id, &s.role, a)
            .await,
    )
}

async fn premiers_secours(
    State(st): State<AppState>,
    s: EntSession,
    Json(p): Json<PremiersSecours>,
) -> Res<(StatusCode, Json<MouvementVue>)> {
    cree(
        st.ent
            .sante_premiers_secours_for_actor(s.etablissement_id, s.user_id, &s.role, p)
            .await,
    )
}

async fn file(State(st): State<AppState>, s: EntSession) -> Res<Json<FileInfirmerie>> {
    json(
        st.ent
            .sante_file_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn vie_scolaire(State(st): State<AppState>, s: EntSession) -> Res<Json<VueVieScolaire>> {
    json(
        st.ent
            .sante_vie_scolaire_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

#[derive(Deserialize)]
struct ReposEntree {
    minutes: i64,
}

async fn repos(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<ReposEntree>,
) -> Res<Json<MouvementVue>> {
    json(
        st.ent
            .sante_repos_for_actor(s.etablissement_id, s.user_id, &s.role, id, e.minutes)
            .await,
    )
}

async fn issue(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(i): Json<Issue>,
) -> Res<Json<MouvementVue>> {
    json(
        st.ent
            .sante_issue_for_actor(s.etablissement_id, s.user_id, &s.role, id, i)
            .await,
    )
}

#[derive(Deserialize, Default)]
struct SecoursEntree {
    arrives_le: Option<DateTime<Utc>>,
}

async fn secours_arrives(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<SecoursEntree>,
) -> Res<Json<MouvementVue>> {
    json(
        st.ent
            .sante_secours_arrives_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                e.arrives_le,
            )
            .await,
    )
}

async fn valider(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<MouvementVue>> {
    json(
        st.ent
            .sante_valider_premiers_secours_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn corriger(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<Correction>,
) -> Res<Json<MouvementVue>> {
    json(
        st.ent
            .sante_corriger_mouvement_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
            .await,
    )
}

async fn registre(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreRegistre>,
) -> Res<Json<Vec<MouvementVue>>> {
    json(
        st.ent
            .sante_registre_for_actor(s.etablissement_id, s.user_id, &s.role, f)
            .await,
    )
}

/// Export CSV du registre : fichier joint, jamais mis en cache, avec son empreinte.
async fn registre_export(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreRegistre>,
) -> Res<impl IntoResponse> {
    let x = st
        .ent
        .sante_registre_export_for_actor(s.etablissement_id, s.user_id, &s.role, f)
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
            (
                HeaderName::from_static("x-empreinte-sha256"),
                x.empreinte_sha256,
            ),
        ],
        x.contenu,
    ))
}

async fn urgence_classe(
    State(st): State<AppState>,
    s: EntSession,
    Json(u): Json<UrgenceClasse>,
) -> Res<(StatusCode, Json<UrgenceEnvoyee>)> {
    cree(
        st.ent
            .sante_urgence_classe_for_actor(s.etablissement_id, s.user_id, &s.role, u)
            .await,
    )
}
