//! Routes `/postbac/crous/*` du socle 51, lot PBA5 (étudiants boursiers, dispenses d'assiduité, procédure contradictoire, liste
//! CROUS signée puis figée ; PBA-151, 153 à 158). Aucune règle ici : droits (`postbac.crous`, `postbac.crous.signer`), délai d'un
//! mois, dispenses, procédure contradictoire et figement de la liste sont contrôlés dans `ent-db`.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/postbac/crous/boursiers", post(boursier_declarer))
        .route("/postbac/crous/boursiers/retirer", post(boursier_retirer))
        .route("/postbac/crous/dispenses", post(dispense))
        .route("/postbac/crous/annee", get(annee_courante))
        .route("/postbac/crous/justificatifs", get(justificatif_lister).post(justificatif_demander))
        .route("/postbac/crous/justificatifs/{id}/reponse", post(justificatif_reponse))
        .route("/postbac/crous/justificatifs/{id}/conclure", post(justificatif_conclure))
        .route("/postbac/crous/listes", post(liste_preparer))
        .route("/postbac/crous/listes/{id}", get(liste_lire))
        .route("/postbac/crous/listes/{id}/lignes", post(ligne_ajouter))
        .route("/postbac/crous/lignes/{id}/retirer", post(ligne_retirer))
        .route("/postbac/crous/listes/{id}/signer", post(liste_signer))
        .route("/postbac/crous/listes/{id}/transmettre", post(liste_transmettre))
}

#[derive(Deserialize)]
struct BoursierBody {
    eleve_id: Uuid,
    annee_id: Uuid,
    source: Option<String>,
}

async fn boursier_declarer(State(st): State<AppState>, s: EntSession, Json(b): Json<BoursierBody>) -> Res<(StatusCode, Json<Uuid>)> {
    let source = b.source.unwrap_or_else(|| "secretariat".to_string());
    let id = st.ent.postbac_boursier_declarer(s.etablissement_id, s.user_id, &s.role, b.eleve_id, b.annee_id, &source).await.map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

async fn boursier_retirer(State(st): State<AppState>, s: EntSession, Json(b): Json<BoursierBody>) -> Res<StatusCode> {
    st.ent.postbac_boursier_retirer(s.etablissement_id, s.user_id, &s.role, b.eleve_id, b.annee_id).await.map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct DispenseBody {
    eleve_id: Uuid,
    du: NaiveDate,
    au: NaiveDate,
    motif_code: String,
    objet_id: Option<Uuid>,
}

async fn dispense(State(st): State<AppState>, s: EntSession, Json(b): Json<DispenseBody>) -> Res<(StatusCode, Json<Uuid>)> {
    let id = st
        .ent
        .postbac_dispense_enregistrer(s.etablissement_id, s.user_id, &s.role, b.eleve_id, b.du, b.au, &b.motif_code, b.objet_id)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

async fn annee_courante(State(st): State<AppState>, s: EntSession) -> Res<Json<Value>> {
    let a = st.ent.postbac_crous_annee(s.etablissement_id, s.user_id, &s.role).await.map_err(map_db)?;
    let (id, libelle) = a.unzip();
    Ok(Json(json!({"id": id, "libelle": libelle})))
}

#[derive(Deserialize)]
struct AnneeQuery {
    annee_id: Uuid,
}

async fn justificatif_lister(State(st): State<AppState>, s: EntSession, Query(q): Query<AnneeQuery>) -> Res<Json<Vec<Value>>> {
    let d = st.ent.postbac_justificatif_lister(s.etablissement_id, s.user_id, &s.role, q.annee_id).await.map_err(map_db)?;
    Ok(Json(
        d.iter()
            .map(|x| {
                json!({"id": x.id, "eleve_id": x.eleve_id, "nom": x.nom, "prenom": x.prenom, "echeance": x.echeance,
                       "repondue": x.repondue, "echue": x.echue, "issue": x.issue})
            })
            .collect(),
    ))
}

#[derive(Deserialize)]
struct DemandeBody {
    eleve_id: Uuid,
    annee_id: Uuid,
    delai_jours: Option<i64>,
}

async fn justificatif_demander(State(st): State<AppState>, s: EntSession, Json(b): Json<DemandeBody>) -> Res<(StatusCode, Json<Value>)> {
    let d = st
        .ent
        .postbac_justificatif_demander(s.etablissement_id, s.user_id, &s.role, b.eleve_id, b.annee_id, b.delai_jours)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(json!({"id": d.id, "eleve_id": d.eleve_id, "echeance": d.echeance, "issue": d.issue}))))
}

#[derive(Deserialize)]
struct ReponseBody {
    objet_id: Option<Uuid>,
}

async fn justificatif_reponse(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(b): Json<ReponseBody>) -> Res<StatusCode> {
    st.ent.postbac_justificatif_reponse(s.etablissement_id, s.user_id, &s.role, id, b.objet_id).await.map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct ConclureBody {
    issue: String,
}

async fn justificatif_conclure(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(b): Json<ConclureBody>) -> Res<StatusCode> {
    st.ent.postbac_justificatif_conclure(s.etablissement_id, s.user_id, &s.role, id, &b.issue).await.map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct ListeBody {
    annee_id: Uuid,
}

async fn liste_preparer(State(st): State<AppState>, s: EntSession, Json(b): Json<ListeBody>) -> Res<(StatusCode, Json<Uuid>)> {
    let id = st.ent.postbac_liste_preparer(s.etablissement_id, s.user_id, &s.role, b.annee_id).await.map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

async fn liste_lire(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<Value>> {
    let (l, lignes) = st.ent.postbac_liste_lire(s.etablissement_id, s.user_id, &s.role, id).await.map_err(map_db)?;
    let lignes: Vec<Value> = lignes
        .iter()
        .map(|x| json!({"id": x.id, "eleve_id": x.eleve_id, "nom": x.nom, "prenom": x.prenom, "nature": x.nature, "date_fait": x.date_fait, "demande_id": x.demande_id}))
        .collect();
    Ok(Json(json!({"id": l.id, "annee_id": l.annee_id, "signee": l.signee, "transmise": l.transmise, "lignes": lignes})))
}

#[derive(Deserialize)]
struct LigneBody {
    eleve_id: Uuid,
    nature: String,
    date_fait: NaiveDate,
    demande_id: Option<Uuid>,
}

async fn ligne_ajouter(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(b): Json<LigneBody>) -> Res<(StatusCode, Json<Uuid>)> {
    let l = st
        .ent
        .postbac_liste_ajouter(s.etablissement_id, s.user_id, &s.role, id, b.eleve_id, &b.nature, b.date_fait, b.demande_id)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(l)))
}

async fn ligne_retirer(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    st.ent.postbac_liste_retirer(s.etablissement_id, s.user_id, &s.role, id).await.map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn liste_signer(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    st.ent.postbac_liste_signer(s.etablissement_id, s.user_id, &s.role, id).await.map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn liste_transmettre(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(b): Json<ReponseBody>) -> Res<StatusCode> {
    st.ent.postbac_liste_transmettre(s.etablissement_id, s.user_id, &s.role, id, b.objet_id).await.map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}
