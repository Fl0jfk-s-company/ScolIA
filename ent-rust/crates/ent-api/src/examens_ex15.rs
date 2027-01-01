//! Routes du lot EX15 du socle 38 (examens) : cérémonie de remise, accord, opposition, liste imprimable (EXA-440 à 447).
//!
//! L'autorité est `ent-db` (`examens_ex15.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache.
//! Aucun lien public de liste (R-EX30) : les seules routes sans session sont celles du **lien nominatif** d'un invité sans compte,
//! muet avant le code.

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::examens_ex15::{CeremonieVue, ListeImprimable, MonInvitation, NouvelleCeremonie, ReponsesCeremonie};
use ent_db::examens_ex15_liens::{CodeCeremonie, InvitationParLien, JetonCeremonie, LienCeremoniePublic, ReponseCeremonieLien};
use ent_db::EntDbError;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::tenant::{mode_tenant, ModeTenant, TenantHote};
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/examens/ceremonies", get(liste).post(creer))
        .route("/examens/ceremonies/{id}/invites", post(inviter))
        .route("/examens/ceremonies/{id}/invites/laureats", post(inviter_laureats))
        .route("/examens/ceremonies/{id}/etat", post(etat))
        .route("/examens/ceremonies/{id}/liste", get(liste_imprimable))
        .route("/examens/ceremonies/{id}/reponses", get(reponses))
        .route("/examens/ceremonies/{id}/eleves/{eleve}/accord", post(accord))
        .route("/examens/ceremonies/{id}/eleves/{eleve}/presence", post(presence))
        .route("/examens/ceremonies/{id}/eleves/{eleve}/opposition", post(opposition))
        .route("/examens/eleves/{id}/invitations", get(mes_invitations))
        .route("/examens/ceremonies/{id}/liens", post(liens_envoyer))
        .route("/examens/lien-ceremonie/{id}/consulter", post(lien_consulter))
        .route("/examens/lien-ceremonie/{id}/code", post(lien_code))
        .route("/examens/lien-ceremonie/{id}/invitation", post(lien_invitation))
        .route("/examens/lien-ceremonie/{id}/reponse", post(lien_repondre))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));
    r
}

fn json<T: Serialize>(r: Result<T, EntDbError>) -> Res<Json<T>> {
    r.map(Json).map_err(map_db)
}

fn vide(r: Result<(), EntDbError>) -> Res<StatusCode> {
    r.map(|()| StatusCode::NO_CONTENT).map_err(map_db)
}

#[derive(Debug, Serialize)]
struct Cree {
    id: Uuid,
}

#[derive(Debug, Serialize)]
struct Ajoutes {
    ajoutes: usize,
}

#[derive(Debug, Deserialize)]
struct Invites {
    eleves: Vec<Uuid>,
}

#[derive(Debug, Deserialize)]
struct Etat {
    vers: String,
}

#[derive(Debug, Deserialize)]
struct Accord {
    donne: bool,
}

#[derive(Debug, Deserialize)]
struct Presence {
    presence: String,
}

#[derive(Debug, Deserialize)]
struct Opposition {
    depose: bool,
}

async fn liste(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<CeremonieVue>>> {
    json(st.ent.examens_ceremonies_for_actor(s.etablissement_id, s.user_id, &s.role).await)
}

async fn creer(State(st): State<AppState>, s: EntSession, Json(n): Json<NouvelleCeremonie>) -> Res<(StatusCode, Json<Cree>)> {
    st.ent.examens_ceremonie_creer_for_actor(s.etablissement_id, s.user_id, &s.role, n).await.map(|id| (StatusCode::CREATED, Json(Cree { id }))).map_err(map_db)
}

async fn inviter(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(i): Json<Invites>) -> Res<Json<Ajoutes>> {
    st.ent.examens_ceremonie_inviter_for_actor(s.etablissement_id, s.user_id, &s.role, id, i.eleves).await.map(|ajoutes| Json(Ajoutes { ajoutes })).map_err(map_db)
}

async fn etat(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(e): Json<Etat>) -> Res<StatusCode> {
    vide(st.ent.examens_ceremonie_etat_for_actor(s.etablissement_id, s.user_id, &s.role, id, e.vers).await)
}

async fn liste_imprimable(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<ListeImprimable>> {
    json(st.ent.examens_ceremonie_liste_imprimable_for_actor(s.etablissement_id, s.user_id, &s.role, id).await)
}

async fn reponses(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<ReponsesCeremonie>> {
    json(st.ent.examens_ceremonie_reponses_for_actor(s.etablissement_id, s.user_id, &s.role, id).await)
}

async fn accord(State(st): State<AppState>, s: EntSession, Path((id, eleve)): Path<(Uuid, Uuid)>, Json(a): Json<Accord>) -> Res<StatusCode> {
    vide(st.ent.examens_ceremonie_accord_for_actor(s.etablissement_id, s.user_id, &s.role, id, eleve, a.donne).await)
}

async fn presence(State(st): State<AppState>, s: EntSession, Path((id, eleve)): Path<(Uuid, Uuid)>, Json(p): Json<Presence>) -> Res<StatusCode> {
    vide(st.ent.examens_ceremonie_presence_for_actor(s.etablissement_id, s.user_id, &s.role, id, eleve, p.presence).await)
}

async fn opposition(State(st): State<AppState>, s: EntSession, Path((id, eleve)): Path<(Uuid, Uuid)>, Json(o): Json<Opposition>) -> Res<StatusCode> {
    vide(st.ent.examens_ceremonie_opposition_for_actor(s.etablissement_id, s.user_id, &s.role, id, eleve, o.depose).await)
}

async fn mes_invitations(State(st): State<AppState>, s: EntSession, Path(eleve): Path<Uuid>) -> Res<Json<Vec<MonInvitation>>> {
    json(st.ent.examens_mes_invitations_for_actor(s.etablissement_id, s.user_id, &s.role, eleve).await)
}

#[derive(Debug, Deserialize)]
struct Laureats {
    examen_code: String,
    session_libelle: String,
}

async fn inviter_laureats(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(l): Json<Laureats>) -> Res<Json<Ajoutes>> {
    st.ent.examens_ceremonie_inviter_laureats_for_actor(s.etablissement_id, s.user_id, &s.role, id, &l.examen_code, &l.session_libelle).await
        .map(|ajoutes| Json(Ajoutes { ajoutes })).map_err(map_db)
}

#[derive(Debug, Serialize)]
struct Partis {
    n: usize,
}

async fn liens_envoyer(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<Partis>> {
    json(st.ent.examens_ceremonie_liens_envoyer_for_actor(s.etablissement_id, s.user_id, &s.role, id).await.map(|n| Partis { n }))
}

/// Établissement du lien : celui de l'adresse ; à défaut (mode souple), celui du lien.
async fn etab_lien(st: &AppState, tenant: &TenantHote, id: Uuid) -> Res<Uuid> {
    let invalide = || (StatusCode::BAD_REQUEST, "lien invalide ou expiré".to_string());
    if let Some(e) = tenant.etablissement_id {
        return Ok(e);
    }
    if mode_tenant() == ModeTenant::Strict {
        return Err(invalide());
    }
    st.ent.etablissement_du_lien_ceremonie(id).await.map_err(map_db)?.ok_or_else(invalide)
}

async fn lien_consulter(State(st): State<AppState>, tenant: TenantHote, Path(id): Path<Uuid>, Json(j): Json<JetonCeremonie>) -> Res<Json<LienCeremoniePublic>> {
    let e = etab_lien(&st, &tenant, id).await?;
    json(st.ent.examens_lien_ceremonie_consulter(e, id, &j.jeton).await)
}

async fn lien_code(State(st): State<AppState>, tenant: TenantHote, Path(id): Path<Uuid>, Json(j): Json<JetonCeremonie>) -> Res<StatusCode> {
    let e = etab_lien(&st, &tenant, id).await?;
    vide(st.ent.examens_lien_ceremonie_code(e, id, &j.jeton).await)
}

async fn lien_invitation(State(st): State<AppState>, tenant: TenantHote, Path(id): Path<Uuid>, Json(c): Json<CodeCeremonie>) -> Res<Json<InvitationParLien>> {
    let e = etab_lien(&st, &tenant, id).await?;
    json(st.ent.examens_lien_ceremonie_invitation(e, id, &c.jeton, &c.code).await)
}

async fn lien_repondre(State(st): State<AppState>, tenant: TenantHote, Path(id): Path<Uuid>, Json(r): Json<ReponseCeremonieLien>) -> Res<StatusCode> {
    let e = etab_lien(&st, &tenant, id).await?;
    vide(st.ent.examens_lien_ceremonie_repondre(e, id, r).await)
}
