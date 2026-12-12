//! Routes `/apprentissage/*` du socle 51, lots PBA9 (visites, livret, entretiens tripartites, alertes) et PBA10 (dérogations de
//! travaux réglementés, avis d'aptitude sans contenu médical, référents).
//!
//! Aucune règle ici : droits (`apprentissage.livret`, `apprentissage.derogations`, D-017), contrôles et gardes sont dans `ent-db`.
//! Les routes de l'apprenti (`/apprentissage/mon-livret/*`, signature de l'entretien) n'exigent pas de droit de catalogue : le
//! service vérifie que le compte est celui de l'élève du contrat. L'accès du maître d'apprentissage par son lien (route publique,
//! sans session) n'est pas exposé ici : il demande une conception propre de la surface publique (limitation de débit, résolution
//! de l'établissement) ; les fonctions `lien_*` d'`ent-db` sont prêtes.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        // PBA9
        .route("/apprentissage/contrats/{id}/visites", get(visites).post(visite_planifier))
        .route("/apprentissage/visites/{id}/realiser", post(visite_realiser))
        .route("/apprentissage/visites/{id}/annuler", post(visite_annuler))
        .route("/apprentissage/contrats/{id}/livret", get(livret).post(livret_formateur))
        .route("/apprentissage/mon-livret/{id}", get(mon_livret).post(mon_livret_saisir))
        .route("/apprentissage/contrats/{id}/entretiens", get(entretiens).post(entretien_creer))
        .route("/apprentissage/entretiens/{id}/corriger", post(entretien_corriger))
        .route("/apprentissage/entretiens/{id}/signer", post(entretien_signer_formateur))
        .route("/apprentissage/entretiens/{id}/signer-apprenti", post(entretien_signer_apprenti))
        .route("/apprentissage/alertes", get(alertes).post(alerte_signaler))
        .route("/apprentissage/alertes/{id}/traiter", post(alerte_traiter))
        // PBA10
        .route("/apprentissage/derogations", get(derogations).post(derogation_declarer))
        .route("/apprentissage/derogations/echeances", get(derogations_echeances))
        .route("/apprentissage/derogations/{id}/retirer", post(derogation_retirer))
        .route("/apprentissage/aptitudes", post(aptitude_enregistrer))
        .route("/apprentissage/aptitudes/{id}/formation", post(formation))
        .route("/apprentissage/aptitudes/{id}/encadrant", post(encadrant))
        .route("/apprentissage/eleves/{id}/aptitudes", get(aptitudes))
        .route("/apprentissage/atelier/conformite", get(conformite))
        .route("/apprentissage/referents", get(referents).post(referent_designer))
}

fn ok(s: StatusCode) -> Res<StatusCode> {
    Ok(s)
}

// ───────────── PBA9 ─────────────

#[derive(Deserialize)]
struct VisiteBody {
    prevue_le: DateTime<Utc>,
    lieu: Option<String>,
    formateur_user_id: Uuid,
}

async fn visites(State(st): State<AppState>, s: EntSession, Path(c): Path<Uuid>) -> Res<Json<Value>> {
    let v = st.ent.visites_du_contrat(s.etablissement_id, s.user_id, &s.role, c).await.map_err(map_db)?;
    Ok(Json(json!(v
        .into_iter()
        .map(|v| json!({"id": v.id, "prevue_le": v.prevue_le, "lieu": v.lieu, "formateur_user_id": v.formateur_user_id, "etat": v.etat,
            "confirmee_le": v.confirmee_le, "realisee_le": v.realisee_le, "compte_rendu": v.compte_rendu, "assiste_ia": v.assiste_ia}))
        .collect::<Vec<_>>())))
}

async fn visite_planifier(State(st): State<AppState>, s: EntSession, Path(c): Path<Uuid>, Json(b): Json<VisiteBody>) -> Res<(StatusCode, Json<Uuid>)> {
    let id = st
        .ent
        .visite_planifier(s.etablissement_id, s.user_id, &s.role, c, b.prevue_le, b.lieu.as_deref(), b.formateur_user_id)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

#[derive(Deserialize)]
struct RealiserBody {
    realisee_le: NaiveDate,
    compte_rendu: String,
    #[serde(default)]
    assiste_ia: bool,
}

async fn visite_realiser(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(b): Json<RealiserBody>) -> Res<StatusCode> {
    st.ent.visite_realiser(s.etablissement_id, s.user_id, &s.role, id, b.realisee_le, &b.compte_rendu, b.assiste_ia).await.map_err(map_db)?;
    ok(StatusCode::NO_CONTENT)
}

async fn visite_annuler(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    st.ent.visite_annuler(s.etablissement_id, s.user_id, &s.role, id).await.map_err(map_db)?;
    ok(StatusCode::NO_CONTENT)
}

fn ligne_json(l: ent_db::postbac_pba9::LigneLivret) -> Value {
    json!({"id": l.id, "element_code": l.element_code, "element_libelle": l.element_libelle, "observe_le": l.observe_le,
           "role": l.role, "appreciation": l.appreciation, "niveau": l.niveau, "cree_le": l.cree_le})
}

#[derive(Deserialize)]
struct LivretQuery {
    #[serde(default)]
    historique: bool,
}

async fn livret(State(st): State<AppState>, s: EntSession, Path(c): Path<Uuid>, Query(q): Query<LivretQuery>) -> Res<Json<Value>> {
    let v = st.ent.livret_du_contrat(s.etablissement_id, s.user_id, &s.role, c, q.historique).await.map_err(map_db)?;
    Ok(Json(json!(v.into_iter().map(ligne_json).collect::<Vec<_>>())))
}

#[derive(Deserialize)]
struct LivretBody {
    element_code: String,
    element_libelle: String,
    observe_le: NaiveDate,
    appreciation: String,
    niveau: Option<i16>,
}

async fn livret_formateur(State(st): State<AppState>, s: EntSession, Path(c): Path<Uuid>, Json(b): Json<LivretBody>) -> Res<(StatusCode, Json<Uuid>)> {
    let id = st
        .ent
        .livret_saisir_formateur(s.etablissement_id, s.user_id, &s.role, c, &b.element_code, &b.element_libelle, b.observe_le, &b.appreciation, b.niveau)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

async fn mon_livret(State(st): State<AppState>, s: EntSession, Path(c): Path<Uuid>) -> Res<Json<Value>> {
    let v = st.ent.livret_de_l_apprenti(s.etablissement_id, s.user_id, c).await.map_err(map_db)?;
    Ok(Json(json!(v.into_iter().map(ligne_json).collect::<Vec<_>>())))
}

async fn mon_livret_saisir(State(st): State<AppState>, s: EntSession, Path(c): Path<Uuid>, Json(b): Json<LivretBody>) -> Res<(StatusCode, Json<Uuid>)> {
    let id = st
        .ent
        .livret_saisir_apprenti(s.etablissement_id, s.user_id, c, &b.element_code, &b.element_libelle, b.observe_le, &b.appreciation, b.niveau)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

async fn entretiens(State(st): State<AppState>, s: EntSession, Path(c): Path<Uuid>) -> Res<Json<Value>> {
    let v = st.ent.entretiens_du_contrat(s.etablissement_id, s.user_id, &s.role, c).await.map_err(map_db)?;
    Ok(Json(json!(v
        .into_iter()
        .map(|e| {
            let etat = e.etat();
            json!({"id": e.id, "tenu_le": e.tenu_le, "compte_rendu": e.compte_rendu, "etat": etat,
                   "signe_apprenti_le": e.signe_apprenti_le, "signe_maitre_le": e.signe_maitre_le, "signe_formateur_le": e.signe_formateur_le})
        })
        .collect::<Vec<_>>())))
}

#[derive(Deserialize)]
struct EntretienBody {
    tenu_le: NaiveDate,
    compte_rendu: String,
}

async fn entretien_creer(State(st): State<AppState>, s: EntSession, Path(c): Path<Uuid>, Json(b): Json<EntretienBody>) -> Res<(StatusCode, Json<Uuid>)> {
    let id = st.ent.entretien_creer(s.etablissement_id, s.user_id, &s.role, c, b.tenu_le, &b.compte_rendu).await.map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

#[derive(Deserialize)]
struct CorrigerBody {
    compte_rendu: String,
}

async fn entretien_corriger(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(b): Json<CorrigerBody>) -> Res<StatusCode> {
    st.ent.entretien_corriger(s.etablissement_id, s.user_id, &s.role, id, &b.compte_rendu).await.map_err(map_db)?;
    ok(StatusCode::NO_CONTENT)
}

async fn entretien_signer_formateur(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    st.ent.entretien_signer_formateur(s.etablissement_id, s.user_id, &s.role, id).await.map_err(map_db)?;
    ok(StatusCode::NO_CONTENT)
}

async fn entretien_signer_apprenti(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    st.ent.entretien_signer_apprenti(s.etablissement_id, s.user_id, id).await.map_err(map_db)?;
    ok(StatusCode::NO_CONTENT)
}

async fn alertes(State(st): State<AppState>, s: EntSession) -> Res<Json<Value>> {
    let v = st.ent.alertes_ouvertes(s.etablissement_id, s.user_id, &s.role).await.map_err(map_db)?;
    Ok(Json(json!(v
        .into_iter()
        .map(|a| json!({"id": a.id, "contrat_id": a.contrat_id, "a": a.a, "nature": a.nature, "description": a.description}))
        .collect::<Vec<_>>())))
}

#[derive(Deserialize)]
struct AlerteBody {
    contrat_id: Uuid,
    nature: String,
    description: String,
}

async fn alerte_signaler(State(st): State<AppState>, s: EntSession, Json(b): Json<AlerteBody>) -> Res<(StatusCode, Json<Uuid>)> {
    let id = st.ent.alerte_signaler(s.etablissement_id, s.user_id, &s.role, b.contrat_id, &b.nature, &b.description).await.map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

#[derive(Deserialize)]
struct TraiterBody {
    traitement: String,
}

async fn alerte_traiter(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(b): Json<TraiterBody>) -> Res<StatusCode> {
    st.ent.alerte_traiter(s.etablissement_id, s.user_id, &s.role, id, &b.traitement).await.map_err(map_db)?;
    ok(StatusCode::NO_CONTENT)
}

// ───────────── PBA10 ─────────────

async fn derogations(State(st): State<AppState>, s: EntSession) -> Res<Json<Value>> {
    let v = st.ent.derogations(s.etablissement_id, s.user_id, &s.role).await.map_err(map_db)?;
    Ok(Json(json!(v
        .into_iter()
        .map(|d| json!({"id": d.id, "lieu_libelle": d.lieu_libelle, "declaree_le": d.declaree_le, "echeance": d.echeance, "retiree_le": d.retiree_le}))
        .collect::<Vec<_>>())))
}

#[derive(Deserialize)]
struct DerogationBody {
    lieu: String,
    travaux_codes: Vec<String>,
    declaree_le: NaiveDate,
    preuve_objet_id: Uuid,
    echeance: Option<NaiveDate>,
}

async fn derogation_declarer(State(st): State<AppState>, s: EntSession, Json(b): Json<DerogationBody>) -> Res<(StatusCode, Json<Uuid>)> {
    let id = st
        .ent
        .derogation_declarer(s.etablissement_id, s.user_id, &s.role, &b.lieu, &b.travaux_codes, b.declaree_le, b.preuve_objet_id, b.echeance)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

#[derive(Deserialize)]
struct EcheanceQuery {
    horizon: Option<i64>,
}

async fn derogations_echeances(State(st): State<AppState>, s: EntSession, Query(q): Query<EcheanceQuery>) -> Res<Json<Value>> {
    let h = q.horizon.unwrap_or(ent_db::postbac_pba10::DEROGATION_ALERTE_JOURS);
    let v = st.ent.derogations_a_echeance(s.etablissement_id, s.user_id, &s.role, h).await.map_err(map_db)?;
    Ok(Json(json!(v
        .into_iter()
        .map(|d| json!({"id": d.id, "lieu_libelle": d.lieu_libelle, "echeance": d.echeance, "jours_restants": d.jours_restants}))
        .collect::<Vec<_>>())))
}

#[derive(Deserialize)]
struct RetraitBody {
    le: Option<NaiveDate>,
}

async fn derogation_retirer(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(b): Json<RetraitBody>) -> Res<StatusCode> {
    let le = b.le.unwrap_or_else(domain_eleve::horloge::jour_paris);
    st.ent.derogation_retirer(s.etablissement_id, s.user_id, &s.role, id, le).await.map_err(map_db)?;
    ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct AptitudeBody {
    eleve_id: Uuid,
    derogation_id: Uuid,
    avis_le: NaiveDate,
    valide_jusqu_au: NaiveDate,
}

async fn aptitude_enregistrer(State(st): State<AppState>, s: EntSession, Json(b): Json<AptitudeBody>) -> Res<(StatusCode, Json<Uuid>)> {
    let id = st
        .ent
        .aptitude_enregistrer(s.etablissement_id, s.user_id, &s.role, b.eleve_id, b.derogation_id, b.avis_le, b.valide_jusqu_au)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

#[derive(Deserialize)]
struct FormationBody {
    le: NaiveDate,
}

async fn formation(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(b): Json<FormationBody>) -> Res<StatusCode> {
    st.ent.formation_securite_enregistrer(s.etablissement_id, s.user_id, &s.role, id, b.le).await.map_err(map_db)?;
    ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct EncadrantBody {
    personne_id: Uuid,
}

async fn encadrant(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(b): Json<EncadrantBody>) -> Res<StatusCode> {
    st.ent.encadrant_designer(s.etablissement_id, s.user_id, &s.role, id, b.personne_id).await.map_err(map_db)?;
    ok(StatusCode::NO_CONTENT)
}

async fn aptitudes(State(st): State<AppState>, s: EntSession, Path(eleve): Path<Uuid>) -> Res<Json<Value>> {
    let v = st.ent.aptitudes_du_jeune(s.etablissement_id, s.user_id, &s.role, eleve).await.map_err(map_db)?;
    Ok(Json(json!(v
        .into_iter()
        .map(|a| json!({"id": a.id, "derogation_id": a.derogation_id, "avis_le": a.avis_le, "valide_jusqu_au": a.valide_jusqu_au,
            "formation_securite_le": a.formation_securite_le, "encadrant_personne_id": a.encadrant_personne_id}))
        .collect::<Vec<_>>())))
}

#[derive(Deserialize)]
struct ConformiteQuery {
    eleve: Uuid,
    derogation: Uuid,
    jour: Option<NaiveDate>,
}

/// Lecture réservée à ceux qui tiennent le registre ; l'inscription à une séance appelle directement le service.
async fn conformite(State(st): State<AppState>, s: EntSession, Query(q): Query<ConformiteQuery>) -> Res<Json<Value>> {
    // Même droit que le registre : on l'exerce par une lecture sans effet avant de révéler l'état d'un jeune.
    st.ent.derogations(s.etablissement_id, s.user_id, &s.role).await.map_err(map_db)?;
    let jour = q.jour.unwrap_or_else(domain_eleve::horloge::jour_paris);
    let c = st.ent.atelier_conformite(s.etablissement_id, q.eleve, q.derogation, jour).await.map_err(map_db)?;
    Ok(Json(json!({"mineur": c.mineur, "conforme": c.conforme(), "manques": c.manques})))
}

async fn referents(State(st): State<AppState>, s: EntSession) -> Res<Json<Value>> {
    let v = st.ent.referents(s.etablissement_id, s.user_id, &s.role).await.map_err(map_db)?;
    Ok(Json(json!(v
        .into_iter()
        .map(|r| json!({"id": r.id, "nature": r.nature, "personne_id": r.personne_id, "du": r.du, "au": r.au}))
        .collect::<Vec<_>>())))
}

#[derive(Deserialize)]
struct ReferentBody {
    nature: String,
    personne_id: Uuid,
    du: NaiveDate,
}

async fn referent_designer(State(st): State<AppState>, s: EntSession, Json(b): Json<ReferentBody>) -> Res<(StatusCode, Json<Uuid>)> {
    let id = st.ent.referent_designer(s.etablissement_id, s.user_id, &s.role, &b.nature, b.personne_id, b.du).await.map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}
