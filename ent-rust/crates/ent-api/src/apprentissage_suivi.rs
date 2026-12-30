//! Routes `/apprentissage/*` du socle 51, lots PBA8 (échanges CFA), PBA9 (visites, livret, entretiens tripartites, alertes), PBA10 (dérogations de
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
        .route(
            "/apprentissage/contrats",
            get(contrats).post(crate::apprentissage_contrats::creer),
        )
        .route(
            "/apprentissage/contrats/{id}/visites",
            get(visites).post(visite_planifier),
        )
        .route(
            "/apprentissage/visites/{id}/realiser",
            post(visite_realiser),
        )
        .route("/apprentissage/visites/{id}/annuler", post(visite_annuler))
        .route(
            "/apprentissage/contrats/{id}/livret",
            get(livret).post(livret_formateur),
        )
        .route("/apprentissage/mes-contrats", get(mes_contrats))
        .route(
            "/apprentissage/mon-livret/{id}",
            get(mon_livret).post(mon_livret_saisir),
        )
        .route(
            "/apprentissage/contrats/{id}/entretiens",
            get(entretiens).post(entretien_creer),
        )
        .route(
            "/apprentissage/entretiens/{id}/corriger",
            post(entretien_corriger),
        )
        .route(
            "/apprentissage/entretiens/{id}/signer",
            post(entretien_signer_formateur),
        )
        .route(
            "/apprentissage/entretiens/{id}/signer-apprenti",
            post(entretien_signer_apprenti),
        )
        .route("/apprentissage/alertes", get(alertes).post(alerte_signaler))
        .route("/apprentissage/alertes/{id}/traiter", post(alerte_traiter))
        // PBA10
        .route(
            "/apprentissage/derogations",
            get(derogations).post(derogation_declarer),
        )
        .route(
            "/apprentissage/derogations/echeances",
            get(derogations_echeances),
        )
        .route(
            "/apprentissage/derogations/{id}/retirer",
            post(derogation_retirer),
        )
        .route("/apprentissage/aptitudes", post(aptitude_enregistrer))
        .route("/apprentissage/aptitudes/{id}/formation", post(formation))
        .route("/apprentissage/aptitudes/{id}/encadrant", post(encadrant))
        .route("/apprentissage/eleves/{id}/aptitudes", get(aptitudes))
        .route("/apprentissage/atelier/conformite", get(conformite))
        .route(
            "/apprentissage/ateliers",
            get(ateliers).post(atelier_declarer),
        )
        .route("/apprentissage/ateliers/cibles", get(ateliers_cibles))
        .route(
            "/apprentissage/ateliers/{id}/retirer",
            post(atelier_retirer),
        )
        .route(
            "/apprentissage/ateliers/{id}/inscrits",
            get(atelier_inscrits),
        )
        .route("/apprentissage/personnes-internes", get(personnes_internes))
        .route(
            "/apprentissage/referents",
            get(referents).post(referent_designer),
        )
        // PBA8
        .route(
            "/apprentissage/echanges-cfa",
            get(echanges_cfa).post(echange_declarer),
        )
        .route(
            "/apprentissage/echanges-cfa/{id}/exports",
            post(export_arreter),
        )
        .route(
            "/apprentissage/echanges-cfa/{id}/imports",
            post(import_recevoir),
        )
        .route(
            "/apprentissage/echanges-cfa/{id}/exports-evaluations",
            post(export_evaluations_arreter),
        )
        .route(
            "/apprentissage/exports-evaluations/{id}",
            get(export_evaluations_lire),
        )
        .route("/apprentissage/exports/{id}", get(export_lire))
        .route("/apprentissage/imports/{id}/lignes", get(import_lignes))
        .route("/apprentissage/imports/{id}/ecarts", get(import_ecarts))
        .route(
            "/apprentissage/imports/lignes/{id}/valider",
            post(import_valider),
        )
        .route(
            "/apprentissage/imports/lignes/{id}/rejeter",
            post(import_rejeter),
        )
        .route(
            "/apprentissage/contrats/{id}/resynchroniser",
            post(resynchroniser),
        )
        // PBA13 et PBA14
        .route("/apprentissage/indicateurs", get(indicateurs))
        .route(
            "/apprentissage/indicateurs/publies",
            get(indicateurs_publies).post(indicateur_publier),
        )
        .route("/apprentissage/reprise/lots", post(reprise_deposer))
        .route(
            "/apprentissage/reprise/lots/{id}/proposer",
            post(reprise_proposer),
        )
        .route("/apprentissage/reprise/purger", post(reprise_purger))
}

fn ok(s: StatusCode) -> Res<StatusCode> {
    Ok(s)
}

// ───────────── PBA9 ─────────────

async fn contrats(State(st): State<AppState>, s: EntSession) -> Res<Json<Value>> {
    let v = st
        .ent
        .contrats_suivis(s.etablissement_id, s.user_id, &s.role)
        .await
        .map_err(map_db)?;
    Ok(Json(json!(v
        .into_iter()
        .map(|c| json!({"id": c.id, "eleve_id": c.eleve_id, "nom": c.nom, "prenom": c.prenom, "diplome_code": c.diplome_code,
            "debut": c.debut, "fin": c.fin, "etat": c.etat}))
        .collect::<Vec<_>>())))
}

#[derive(Deserialize)]
struct VisiteBody {
    prevue_le: DateTime<Utc>,
    lieu: Option<String>,
    /// Par défaut, celui qui planifie tient la visite.
    formateur_user_id: Option<Uuid>,
}

async fn visites(
    State(st): State<AppState>,
    s: EntSession,
    Path(c): Path<Uuid>,
) -> Res<Json<Value>> {
    let v = st
        .ent
        .visites_du_contrat(s.etablissement_id, s.user_id, &s.role, c)
        .await
        .map_err(map_db)?;
    Ok(Json(json!(v
        .into_iter()
        .map(|v| json!({"id": v.id, "prevue_le": v.prevue_le, "lieu": v.lieu, "formateur_user_id": v.formateur_user_id, "etat": v.etat,
            "confirmee_le": v.confirmee_le, "realisee_le": v.realisee_le, "compte_rendu": v.compte_rendu, "assiste_ia": v.assiste_ia}))
        .collect::<Vec<_>>())))
}

async fn visite_planifier(
    State(st): State<AppState>,
    s: EntSession,
    Path(c): Path<Uuid>,
    Json(b): Json<VisiteBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let id = st
        .ent
        .visite_planifier(
            s.etablissement_id,
            s.user_id,
            &s.role,
            c,
            b.prevue_le,
            b.lieu.as_deref(),
            b.formateur_user_id.unwrap_or(s.user_id),
        )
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

async fn visite_realiser(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RealiserBody>,
) -> Res<StatusCode> {
    st.ent
        .visite_realiser(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            b.realisee_le,
            &b.compte_rendu,
            b.assiste_ia,
        )
        .await
        .map_err(map_db)?;
    ok(StatusCode::NO_CONTENT)
}

async fn visite_annuler(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .visite_annuler(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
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

async fn livret(
    State(st): State<AppState>,
    s: EntSession,
    Path(c): Path<Uuid>,
    Query(q): Query<LivretQuery>,
) -> Res<Json<Value>> {
    let v = st
        .ent
        .livret_du_contrat(s.etablissement_id, s.user_id, &s.role, c, q.historique)
        .await
        .map_err(map_db)?;
    Ok(Json(json!(v
        .into_iter()
        .map(ligne_json)
        .collect::<Vec<_>>())))
}

#[derive(Deserialize)]
struct LivretBody {
    element_code: String,
    element_libelle: String,
    observe_le: NaiveDate,
    appreciation: String,
    niveau: Option<i16>,
}

async fn livret_formateur(
    State(st): State<AppState>,
    s: EntSession,
    Path(c): Path<Uuid>,
    Json(b): Json<LivretBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let id = st
        .ent
        .livret_saisir_formateur(
            s.etablissement_id,
            s.user_id,
            &s.role,
            c,
            &b.element_code,
            &b.element_libelle,
            b.observe_le,
            &b.appreciation,
            b.niveau,
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

async fn mes_contrats(State(st): State<AppState>, s: EntSession) -> Res<Json<Value>> {
    let v = st
        .ent
        .mes_contrats_apprenti(s.etablissement_id, s.user_id)
        .await
        .map_err(map_db)?;
    Ok(Json(json!(v
        .into_iter()
        .map(|c| json!({
            "id": c.id, "diplome_code": c.diplome_code, "debut": c.debut, "fin": c.fin, "etat": c.etat,
            "visites": c.visites.into_iter().map(|x| json!({"id": x.id, "prevue_le": x.prevue_le, "lieu": x.lieu, "etat": x.etat})).collect::<Vec<_>>(),
            "entretiens": c.entretiens.into_iter().map(|(e, moi)| json!({"id": e.id, "tenu_le": e.tenu_le, "compte_rendu": e.compte_rendu, "etat": e.etat(), "signe_par_moi": moi})).collect::<Vec<_>>(),
        }))
        .collect::<Vec<_>>())))
}

async fn mon_livret(
    State(st): State<AppState>,
    s: EntSession,
    Path(c): Path<Uuid>,
) -> Res<Json<Value>> {
    let v = st
        .ent
        .livret_de_l_apprenti(s.etablissement_id, s.user_id, c)
        .await
        .map_err(map_db)?;
    Ok(Json(json!(v
        .into_iter()
        .map(ligne_json)
        .collect::<Vec<_>>())))
}

async fn mon_livret_saisir(
    State(st): State<AppState>,
    s: EntSession,
    Path(c): Path<Uuid>,
    Json(b): Json<LivretBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let id = st
        .ent
        .livret_saisir_apprenti(
            s.etablissement_id,
            s.user_id,
            c,
            &b.element_code,
            &b.element_libelle,
            b.observe_le,
            &b.appreciation,
            b.niveau,
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

async fn entretiens(
    State(st): State<AppState>,
    s: EntSession,
    Path(c): Path<Uuid>,
) -> Res<Json<Value>> {
    let v = st
        .ent
        .entretiens_du_contrat(s.etablissement_id, s.user_id, &s.role, c)
        .await
        .map_err(map_db)?;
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

async fn entretien_creer(
    State(st): State<AppState>,
    s: EntSession,
    Path(c): Path<Uuid>,
    Json(b): Json<EntretienBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let id = st
        .ent
        .entretien_creer(
            s.etablissement_id,
            s.user_id,
            &s.role,
            c,
            b.tenu_le,
            &b.compte_rendu,
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

#[derive(Deserialize)]
struct CorrigerBody {
    compte_rendu: String,
}

async fn entretien_corriger(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<CorrigerBody>,
) -> Res<StatusCode> {
    st.ent
        .entretien_corriger(s.etablissement_id, s.user_id, &s.role, id, &b.compte_rendu)
        .await
        .map_err(map_db)?;
    ok(StatusCode::NO_CONTENT)
}

async fn entretien_signer_formateur(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .entretien_signer_formateur(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    ok(StatusCode::NO_CONTENT)
}

async fn entretien_signer_apprenti(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .entretien_signer_apprenti(s.etablissement_id, s.user_id, id)
        .await
        .map_err(map_db)?;
    ok(StatusCode::NO_CONTENT)
}

async fn alertes(State(st): State<AppState>, s: EntSession) -> Res<Json<Value>> {
    let v = st
        .ent
        .alertes_ouvertes(s.etablissement_id, s.user_id, &s.role)
        .await
        .map_err(map_db)?;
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

async fn alerte_signaler(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<AlerteBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let id = st
        .ent
        .alerte_signaler(
            s.etablissement_id,
            s.user_id,
            &s.role,
            b.contrat_id,
            &b.nature,
            &b.description,
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

#[derive(Deserialize)]
struct TraiterBody {
    traitement: String,
}

async fn alerte_traiter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<TraiterBody>,
) -> Res<StatusCode> {
    st.ent
        .alerte_traiter(s.etablissement_id, s.user_id, &s.role, id, &b.traitement)
        .await
        .map_err(map_db)?;
    ok(StatusCode::NO_CONTENT)
}

// ───────────── PBA10 ─────────────

async fn derogations(State(st): State<AppState>, s: EntSession) -> Res<Json<Value>> {
    let v = st
        .ent
        .derogations(s.etablissement_id, s.user_id, &s.role)
        .await
        .map_err(map_db)?;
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

async fn derogation_declarer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<DerogationBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let id = st
        .ent
        .derogation_declarer(
            s.etablissement_id,
            s.user_id,
            &s.role,
            &b.lieu,
            &b.travaux_codes,
            b.declaree_le,
            b.preuve_objet_id,
            b.echeance,
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

#[derive(Deserialize)]
struct EcheanceQuery {
    horizon: Option<i64>,
}

async fn derogations_echeances(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<EcheanceQuery>,
) -> Res<Json<Value>> {
    let h = q
        .horizon
        .unwrap_or(ent_db::postbac_pba10::DEROGATION_ALERTE_JOURS);
    let v = st
        .ent
        .derogations_a_echeance(s.etablissement_id, s.user_id, &s.role, h)
        .await
        .map_err(map_db)?;
    Ok(Json(json!(v
        .into_iter()
        .map(|d| json!({"id": d.id, "lieu_libelle": d.lieu_libelle, "echeance": d.echeance, "jours_restants": d.jours_restants}))
        .collect::<Vec<_>>())))
}

#[derive(Deserialize)]
struct RetraitBody {
    le: Option<NaiveDate>,
}

async fn derogation_retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RetraitBody>,
) -> Res<StatusCode> {
    let le = b.le.unwrap_or_else(domain_eleve::horloge::jour_paris);
    st.ent
        .derogation_retirer(s.etablissement_id, s.user_id, &s.role, id, le)
        .await
        .map_err(map_db)?;
    ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct AptitudeBody {
    eleve_id: Uuid,
    derogation_id: Uuid,
    avis_le: NaiveDate,
    valide_jusqu_au: NaiveDate,
}

async fn aptitude_enregistrer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<AptitudeBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let id = st
        .ent
        .aptitude_enregistrer(
            s.etablissement_id,
            s.user_id,
            &s.role,
            b.eleve_id,
            b.derogation_id,
            b.avis_le,
            b.valide_jusqu_au,
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

#[derive(Deserialize)]
struct FormationBody {
    le: NaiveDate,
}

async fn formation(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<FormationBody>,
) -> Res<StatusCode> {
    st.ent
        .formation_securite_enregistrer(s.etablissement_id, s.user_id, &s.role, id, b.le)
        .await
        .map_err(map_db)?;
    ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct EncadrantBody {
    personne_id: Uuid,
}

async fn encadrant(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<EncadrantBody>,
) -> Res<StatusCode> {
    st.ent
        .encadrant_designer(s.etablissement_id, s.user_id, &s.role, id, b.personne_id)
        .await
        .map_err(map_db)?;
    ok(StatusCode::NO_CONTENT)
}

async fn aptitudes(
    State(st): State<AppState>,
    s: EntSession,
    Path(eleve): Path<Uuid>,
) -> Res<Json<Value>> {
    let v = st
        .ent
        .aptitudes_du_jeune(s.etablissement_id, s.user_id, &s.role, eleve)
        .await
        .map_err(map_db)?;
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
async fn conformite(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<ConformiteQuery>,
) -> Res<Json<Value>> {
    // Même droit que le registre : on l'exerce par une lecture sans effet avant de révéler l'état d'un jeune.
    st.ent
        .derogations(s.etablissement_id, s.user_id, &s.role)
        .await
        .map_err(map_db)?;
    let jour = q.jour.unwrap_or_else(domain_eleve::horloge::jour_paris);
    let c = st
        .ent
        .atelier_conformite(s.etablissement_id, q.eleve, q.derogation, jour)
        .await
        .map_err(map_db)?;
    Ok(Json(
        json!({"mineur": c.mineur, "conforme": c.conforme(), "manques": c.manques}),
    ))
}

async fn referents(State(st): State<AppState>, s: EntSession) -> Res<Json<Value>> {
    let v = st
        .ent
        .referents(s.etablissement_id, s.user_id, &s.role)
        .await
        .map_err(map_db)?;
    Ok(Json(json!(v
        .into_iter()
        .map(|r| json!({"id": r.id, "nature": r.nature, "personne_id": r.personne_id, "nom": r.nom, "du": r.du, "au": r.au}))
        .collect::<Vec<_>>())))
}

#[derive(Deserialize)]
struct ReferentBody {
    nature: String,
    personne_id: Uuid,
    du: NaiveDate,
}

async fn referent_designer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ReferentBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let id = st
        .ent
        .referent_designer(
            s.etablissement_id,
            s.user_id,
            &s.role,
            &b.nature,
            b.personne_id,
            b.du,
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

#[derive(Deserialize)]
struct AtelierBody {
    derogation_id: Uuid,
    groupe_id: Option<Uuid>,
    activite_id: Option<Uuid>,
}

async fn ateliers(State(st): State<AppState>, s: EntSession) -> Res<Json<Value>> {
    let v = st
        .ent
        .ateliers_reglementes(s.etablissement_id, s.user_id, &s.role)
        .await
        .map_err(map_db)?;
    Ok(Json(json!(v
        .into_iter()
        .map(|a| json!({"id": a.id, "derogation_id": a.derogation_id, "lieu_libelle": a.lieu_libelle, "groupe_id": a.groupe_id,
            "activite_id": a.activite_id, "libelle": a.libelle}))
        .collect::<Vec<_>>())))
}

async fn atelier_declarer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<AtelierBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let id = st
        .ent
        .atelier_reglemente_declarer(
            s.etablissement_id,
            s.user_id,
            &s.role,
            b.derogation_id,
            b.groupe_id,
            b.activite_id,
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

async fn atelier_retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .atelier_reglemente_retirer(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    ok(StatusCode::NO_CONTENT)
}

async fn ateliers_cibles(State(st): State<AppState>, s: EntSession) -> Res<Json<Value>> {
    let v = st
        .ent
        .ateliers_cibles(s.etablissement_id, s.user_id, &s.role)
        .await
        .map_err(map_db)?;
    Ok(Json(json!(v
        .into_iter()
        .map(|c| json!({"nature": c.nature, "id": c.id, "libelle": c.libelle}))
        .collect::<Vec<_>>())))
}

async fn atelier_inscrits(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Value>> {
    let v = st
        .ent
        .atelier_inscrits_conformite(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok(Json(json!(v
        .into_iter()
        .map(|e| json!({"eleve_id": e.eleve_id, "nom": e.nom, "prenom": e.prenom, "mineur": e.mineur, "manques": e.manques}))
        .collect::<Vec<_>>())))
}

#[derive(Deserialize)]
struct RechercheQuery {
    #[serde(default)]
    q: String,
}

async fn personnes_internes(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<RechercheQuery>,
) -> Res<Json<Value>> {
    let v = st
        .ent
        .apprentissage_personnes_internes(s.etablissement_id, s.user_id, &s.role, &q.q)
        .await
        .map_err(map_db)?;
    Ok(Json(json!(v
        .into_iter()
        .map(|p| json!({"personne_id": p.personne_id, "nom": p.nom}))
        .collect::<Vec<_>>())))
}

// ───────────── PBA8 ─────────────

async fn echanges_cfa(State(st): State<AppState>, s: EntSession) -> Res<Json<Value>> {
    let v = st
        .ent
        .echanges_cfa(s.etablissement_id, s.user_id, &s.role)
        .await
        .map_err(map_db)?;
    Ok(Json(json!(v
        .into_iter()
        .map(|e| json!({"id": e.id, "cfa_libelle": e.cfa_libelle, "adaptateur_code": e.adaptateur_code, "frequence": e.frequence, "actif": e.actif}))
        .collect::<Vec<_>>())))
}

#[derive(Deserialize)]
struct EchangeBody {
    cfa_libelle: String,
    adaptateur_code: String,
    frequence: String,
    champs: Vec<String>,
}

async fn echange_declarer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<EchangeBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let id = st
        .ent
        .echange_cfa_declarer(
            s.etablissement_id,
            s.user_id,
            &s.role,
            &b.cfa_libelle,
            &b.adaptateur_code,
            &b.frequence,
            &b.champs,
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

#[derive(Deserialize)]
struct ExportBody {
    mois: NaiveDate,
}

fn export_json(e: ent_db::postbac_pba8::ExportArrete) -> Value {
    json!({"id": e.id, "empreinte": e.empreinte, "lignes": e.lignes.into_iter().map(|l| json!({
        "contrat_id": l.contrat_id, "eleve_id": l.eleve_id, "reference_source": l.reference_source,
        "jours_centre_attendus": l.jours_centre_attendus, "jours_absents": l.jours_absents})).collect::<Vec<_>>()})
}

async fn export_arreter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ExportBody>,
) -> Res<(StatusCode, Json<Value>)> {
    let e = st
        .ent
        .export_assiduite_arreter(s.etablissement_id, s.user_id, &s.role, id, b.mois)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(export_json(e))))
}

async fn export_lire(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Value>> {
    let e = st
        .ent
        .export_assiduite_lire(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok(Json(export_json(e)))
}

#[derive(Deserialize)]
struct ExportEvaluationsBody {
    du: NaiveDate,
    au: NaiveDate,
}

fn export_evaluations_json(e: ent_db::postbac_pba8::ExportEvaluations) -> Value {
    json!({"id": e.id, "empreinte": e.empreinte, "lignes": e.lignes.into_iter().map(|l| json!({
        "contrat_id": l.contrat_id, "eleve_id": l.eleve_id, "reference_source": l.reference_source,
        "matiere_code": l.matiere_code, "matiere_libelle": l.matiere_libelle,
        "moyenne_sur_20": l.moyenne_sur_20, "nb_notes": l.nb_notes})).collect::<Vec<_>>()})
}

async fn export_evaluations_arreter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ExportEvaluationsBody>,
) -> Res<(StatusCode, Json<Value>)> {
    let e = st
        .ent
        .export_evaluations_arreter(s.etablissement_id, s.user_id, &s.role, id, b.du, b.au)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(export_evaluations_json(e))))
}

async fn export_evaluations_lire(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Value>> {
    let e = st
        .ent
        .export_evaluations_lire(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok(Json(export_evaluations_json(e)))
}

#[derive(Deserialize)]
struct LigneImportBody {
    reference: String,
    siret: Option<String>,
    diplome_code: Option<String>,
    debut: Option<NaiveDate>,
    fin: Option<NaiveDate>,
    mois: Option<NaiveDate>,
    jours_absents_cfa: Option<i32>,
}

#[derive(Deserialize)]
struct ImportBody {
    nature: String,
    lignes: Vec<LigneImportBody>,
}

async fn import_recevoir(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ImportBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let lignes: Vec<ent_db::postbac_pba8::LigneImport> = b
        .lignes
        .into_iter()
        .map(|l| ent_db::postbac_pba8::LigneImport {
            reference: l.reference,
            siret: l.siret,
            diplome_code: l.diplome_code,
            debut: l.debut,
            fin: l.fin,
            mois: l.mois,
            jours_absents_cfa: l.jours_absents_cfa,
        })
        .collect();
    let imp = st
        .ent
        .import_cfa_recevoir(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &b.nature,
            &lignes,
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(imp)))
}

async fn import_lignes(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Value>> {
    let v = st
        .ent
        .import_cfa_lignes(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok(Json(json!(v
        .into_iter()
        .map(|l| json!({"id": l.id, "reference": l.reference, "siret": l.siret, "diplome_code": l.diplome_code, "debut": l.debut, "fin": l.fin,
            "mois": l.mois, "jours_absents_cfa": l.jours_absents_cfa, "statut": l.statut, "contrat_id": l.contrat_id}))
        .collect::<Vec<_>>())))
}

async fn import_ecarts(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Value>> {
    let v = st
        .ent
        .import_cfa_ecarts(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok(Json(json!(v
        .into_iter()
        .map(|e| json!({"ligne_id": e.ligne_id, "reference": e.reference, "contrat_id": e.contrat_id, "nature": e.nature,
            "valeur_cfa": e.valeur_cfa, "valeur_scolia": e.valeur_scolia}))
        .collect::<Vec<_>>())))
}

#[derive(Deserialize)]
struct ValiderBody {
    eleve_id: Uuid,
    employeur_entreprise_id: Uuid,
}

async fn import_valider(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ValiderBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let c = st
        .ent
        .import_cfa_valider_contrat(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            b.eleve_id,
            b.employeur_entreprise_id,
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(c)))
}

async fn import_rejeter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .import_cfa_rejeter(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct ResyncBody {
    import_id: Uuid,
    date_effet: Option<NaiveDate>,
}

async fn resynchroniser(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ResyncBody>,
) -> Res<Json<usize>> {
    let le = b
        .date_effet
        .unwrap_or_else(domain_eleve::horloge::jour_paris);
    let n = st
        .ent
        .contrat_resynchroniser(s.etablissement_id, s.user_id, &s.role, id, b.import_id, le)
        .await
        .map_err(map_db)?;
    Ok(Json(n))
}

// ───────────── PBA13 et PBA14 ─────────────

#[derive(Deserialize)]
struct JourQuery {
    jour: Option<NaiveDate>,
}

async fn indicateurs(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<JourQuery>,
) -> Res<Json<Value>> {
    let jour = q.jour.unwrap_or_else(domain_eleve::horloge::jour_paris);
    let i = st
        .ent
        .indicateurs_calcules(s.etablissement_id, s.user_id, &s.role, jour)
        .await
        .map_err(map_db)?;
    let taux = i.taux_presence_centre();
    Ok(Json(json!({
        "jour": i.jour,
        "effectifs_par_statut": i.effectifs_par_statut.into_iter().map(|(statut, effectif)| json!({"statut": statut, "effectif": effectif})).collect::<Vec<_>>(),
        "contrats_en_cours": i.contrats_en_cours,
        "ruptures_sur_la_periode": i.ruptures_sur_la_periode,
        "jours_centre_attendus": i.jours_centre_attendus,
        "jours_absents": i.jours_absents,
        "taux_presence_centre": taux,
    })))
}

async fn indicateurs_publies(State(st): State<AppState>, s: EntSession) -> Res<Json<Value>> {
    let v = st
        .ent
        .indicateurs_publies(s.etablissement_id, s.user_id, &s.role)
        .await
        .map_err(map_db)?;
    Ok(Json(json!(v
        .into_iter()
        .map(|i| json!({"id": i.id, "code": i.code, "libelle": i.libelle, "valeur": i.valeur, "unite": i.unite, "millesime": i.millesime,
            "source_url": i.source_url, "releve_le": i.releve_le}))
        .collect::<Vec<_>>())))
}

#[derive(Deserialize)]
struct PublieBody {
    code: String,
    libelle: String,
    valeur: String,
    unite: String,
    millesime: String,
    source_url: String,
    releve_le: NaiveDate,
}

async fn indicateur_publier(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<PublieBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let id = st
        .ent
        .indicateur_publie_enregistrer(
            s.etablissement_id,
            s.user_id,
            &s.role,
            &b.code,
            &b.libelle,
            &b.valeur,
            &b.unite,
            &b.millesime,
            &b.source_url,
            b.releve_le,
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

#[derive(Deserialize)]
struct LotBody {
    libelle: String,
    lignes: Vec<(i32, String, String)>,
}

async fn reprise_deposer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<LotBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let id = st
        .ent
        .reprise_deposer(
            s.etablissement_id,
            s.user_id,
            &s.role,
            &b.libelle,
            &b.lignes,
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

#[derive(Deserialize)]
struct ProposerBody {
    echange_id: Uuid,
}

async fn reprise_proposer(
    State(st): State<AppState>,
    s: EntSession,
    Path(lot): Path<Uuid>,
    Json(b): Json<ProposerBody>,
) -> Res<Json<Value>> {
    let r = st
        .ent
        .reprise_vers_import(s.etablissement_id, s.user_id, &s.role, lot, b.echange_id)
        .await
        .map_err(map_db)?;
    Ok(Json(json!({
        "import_id": r.import_id,
        "reprises": r.reprises,
        "rejetees": r.rejetees.into_iter().map(|(n, m)| json!({"numero": n, "motif": m})).collect::<Vec<_>>(),
    })))
}

async fn reprise_purger(State(st): State<AppState>, s: EntSession) -> Res<Json<u64>> {
    let jour = domain_eleve::horloge::jour_paris();
    Ok(Json(
        st.ent
            .reprise_purger(s.etablissement_id, s.user_id, &s.role, jour)
            .await
            .map_err(map_db)?,
    ))
}
