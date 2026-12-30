//! Routes `/apprentissage/taxe/*` et `/apprentissage/conseil/*` du socle 51, lot PBA12-M1 : taxe d'apprentissage (habilitation de la
//! campagne, versements annoncés puis reçus, bilan) et participation de l'UFA au conseil de perfectionnement du CFA partenaire.
//!
//! Aucune règle ici : droit `postbac.unites`, contrôles et gardes sont dans `ent-db` (`postbac_pba12`). R-PBA38 : aucune donnée
//! d'apprenant n'entre ni ne sort par ces routes. Les montants sont en centimes.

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
        .route(
            "/apprentissage/taxe/campagnes",
            get(habilitations).post(habilitation_ouvrir),
        )
        .route(
            "/apprentissage/taxe/campagnes/{campagne}/deposer",
            post(habilitation_deposer),
        )
        .route(
            "/apprentissage/taxe/campagnes/{campagne}/decider",
            post(habilitation_decider),
        )
        .route(
            "/apprentissage/taxe/campagnes/{campagne}/versements",
            get(versements),
        )
        .route("/apprentissage/taxe/campagnes/{campagne}/bilan", get(bilan))
        .route("/apprentissage/taxe/versements", post(versement_annoncer))
        .route(
            "/apprentissage/taxe/versements/{id}/recevoir",
            post(versement_recevoir),
        )
        .route(
            "/apprentissage/taxe/versements/{id}/remerciement",
            get(remerciement),
        )
        .route(
            "/apprentissage/taxe/campagnes/{campagne}/rappel",
            post(rappel_regler),
        )
        .route(
            "/apprentissage/taxe/campagnes/{campagne}/entreprises",
            get(entreprises_csv),
        )
        .route(
            "/apprentissage/conseil/reunions",
            get(reunions).post(reunion_creer),
        )
        .route(
            "/apprentissage/conseil/reunions/{id}/completer",
            post(reunion_completer),
        )
        .route(
            "/apprentissage/conseil/reunions/{id}/annuler",
            post(reunion_annuler),
        )
        .route(
            "/apprentissage/conseil/reunions/{id}/participants",
            get(participants).post(convoquer),
        )
        .route(
            "/apprentissage/conseil/reunions/{id}/convoquer-instance",
            post(convoquer_instance),
        )
        .route(
            "/apprentissage/conseil/reunions/{id}/presence",
            post(presence),
        )
}

fn jour() -> NaiveDate {
    domain_eleve::horloge::jour_paris()
}

// ───────────── Taxe d'apprentissage ─────────────

async fn habilitations(State(st): State<AppState>, s: EntSession) -> Res<Json<Value>> {
    let v = st
        .ent
        .taxe_habilitations(s.etablissement_id, s.user_id, &s.role)
        .await
        .map_err(map_db)?;
    Ok(Json(json!(v
        .into_iter()
        .map(|h| json!({"id": h.id, "campagne": h.campagne, "statut": h.statut, "deposee_le": h.deposee_le, "decision_le": h.decision_le,
            "reference": h.reference, "preuve_objet_id": h.preuve_objet_id}))
        .collect::<Vec<_>>())))
}

#[derive(Deserialize)]
struct CampagneBody {
    campagne: i16,
}

async fn habilitation_ouvrir(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<CampagneBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let id = st
        .ent
        .taxe_habilitation_ouvrir(s.etablissement_id, s.user_id, &s.role, b.campagne)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

#[derive(Deserialize)]
struct DepotBody {
    deposee_le: Option<NaiveDate>,
    reference: Option<String>,
    preuve_objet_id: Option<Uuid>,
}

async fn habilitation_deposer(
    State(st): State<AppState>,
    s: EntSession,
    Path(campagne): Path<i16>,
    Json(b): Json<DepotBody>,
) -> Res<StatusCode> {
    st.ent
        .taxe_habilitation_deposer(
            s.etablissement_id,
            s.user_id,
            &s.role,
            campagne,
            b.deposee_le.unwrap_or_else(jour),
            b.reference,
            b.preuve_objet_id,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct DecisionBody {
    habilitee: bool,
    decision_le: Option<NaiveDate>,
}

async fn habilitation_decider(
    State(st): State<AppState>,
    s: EntSession,
    Path(campagne): Path<i16>,
    Json(b): Json<DecisionBody>,
) -> Res<StatusCode> {
    st.ent
        .taxe_habilitation_decider(
            s.etablissement_id,
            s.user_id,
            &s.role,
            campagne,
            b.habilitee,
            b.decision_le.unwrap_or_else(jour),
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

fn versement_json(v: ent_db::postbac_pba12::VersementTaxe) -> Value {
    let ecart = v.ecart_centimes();
    json!({"id": v.id, "campagne": v.campagne, "verseur_libelle": v.verseur_libelle, "verseur_siret": v.verseur_siret, "unite_id": v.unite_id,
        "montant_annonce_centimes": v.montant_annonce_centimes, "annonce_le": v.annonce_le, "reference": v.reference,
        "recu_le": v.recu_le, "montant_recu_centimes": v.montant_recu_centimes, "ecart_centimes": ecart})
}

async fn versements(
    State(st): State<AppState>,
    s: EntSession,
    Path(campagne): Path<i16>,
) -> Res<Json<Value>> {
    let v = st
        .ent
        .taxe_versements(s.etablissement_id, s.user_id, &s.role, campagne)
        .await
        .map_err(map_db)?;
    Ok(Json(json!(v
        .into_iter()
        .map(versement_json)
        .collect::<Vec<_>>())))
}

async fn bilan(
    State(st): State<AppState>,
    s: EntSession,
    Path(campagne): Path<i16>,
) -> Res<Json<Value>> {
    let b = st
        .ent
        .taxe_bilan(s.etablissement_id, s.user_id, &s.role, campagne)
        .await
        .map_err(map_db)?;
    Ok(Json(
        json!({"campagne": b.campagne, "annonce_centimes": b.annonce_centimes, "annonce_recus_centimes": b.annonce_recus_centimes,
        "recu_centimes": b.recu_centimes, "ecart_centimes": b.recu_centimes - b.annonce_recus_centimes,
        "en_attente": b.en_attente, "en_attente_centimes": b.en_attente_centimes}),
    ))
}

#[derive(Deserialize)]
struct VersementBody {
    campagne: i16,
    verseur_libelle: String,
    verseur_siret: Option<String>,
    unite_id: Option<Uuid>,
    montant_centimes: i64,
    annonce_le: Option<NaiveDate>,
    reference: Option<String>,
}

async fn versement_annoncer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<VersementBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let n = ent_db::postbac_pba12::NouveauVersement {
        campagne: b.campagne,
        verseur_libelle: b.verseur_libelle,
        verseur_siret: b.verseur_siret,
        unite_id: b.unite_id,
        montant_centimes: b.montant_centimes,
        annonce_le: b.annonce_le.unwrap_or_else(jour),
        reference: b.reference,
    };
    let id = st
        .ent
        .taxe_versement_annoncer(s.etablissement_id, s.user_id, &s.role, &n)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

#[derive(Deserialize)]
struct RecuBody {
    recu_le: Option<NaiveDate>,
    montant_centimes: i64,
}

async fn versement_recevoir(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RecuBody>,
) -> Res<StatusCode> {
    st.ent
        .taxe_versement_recevoir(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            b.recu_le.unwrap_or_else(jour),
            b.montant_centimes,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

// ───────────── Conseil de perfectionnement ─────────────

#[derive(Deserialize)]
struct ReunionsQuery {
    cfa: Option<Uuid>,
}

async fn reunions(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<ReunionsQuery>,
) -> Res<Json<Value>> {
    let v = st
        .ent
        .perfectionnement_reunions(s.etablissement_id, s.user_id, &s.role, q.cfa)
        .await
        .map_err(map_db)?;
    Ok(Json(json!(v
        .into_iter()
        .map(|r| json!({"id": r.id, "cfa_partenaire_id": r.cfa_partenaire_id, "reunion_le": r.reunion_le, "objet": r.objet,
            "compte_rendu_objet_id": r.compte_rendu_objet_id, "instance_id": r.instance_id, "annulee_le": r.annulee_le, "participants": r.participants, "presents": r.presents}))
        .collect::<Vec<_>>())))
}

#[derive(Deserialize)]
struct ReunionBody {
    cfa_partenaire_id: Uuid,
    reunion_le: NaiveDate,
    objet: String,
    instance_id: Option<Uuid>,
}

async fn reunion_creer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ReunionBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let id = st
        .ent
        .perfectionnement_reunion_creer(
            s.etablissement_id,
            s.user_id,
            &s.role,
            b.cfa_partenaire_id,
            b.reunion_le,
            &b.objet,
            b.instance_id,
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

#[derive(Deserialize)]
struct CompleterBody {
    objet: String,
    compte_rendu_objet_id: Option<Uuid>,
}

async fn reunion_completer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<CompleterBody>,
) -> Res<StatusCode> {
    st.ent
        .perfectionnement_reunion_completer(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &b.objet,
            b.compte_rendu_objet_id,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct AnnulerBody {
    le: Option<NaiveDate>,
}

async fn reunion_annuler(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AnnulerBody>,
) -> Res<StatusCode> {
    st.ent
        .perfectionnement_reunion_annuler(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            b.le.unwrap_or_else(jour),
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn participants(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Value>> {
    let v = st
        .ent
        .perfectionnement_participants(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok(Json(json!(v
        .into_iter()
        .map(|p| json!({"personne_id": p.personne_id, "nom": p.nom, "prenom": p.prenom, "qualite": p.qualite, "presence": p.presence}))
        .collect::<Vec<_>>())))
}

#[derive(Deserialize)]
struct ConvoquerBody {
    personne_id: Uuid,
    qualite: String,
}

async fn convoquer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ConvoquerBody>,
) -> Res<StatusCode> {
    st.ent
        .perfectionnement_convoquer(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            b.personne_id,
            &b.qualite,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

#[derive(Deserialize)]
struct PresenceBody {
    personne_id: Uuid,
    presence: String,
}

async fn presence(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PresenceBody>,
) -> Res<StatusCode> {
    st.ent
        .perfectionnement_presence(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            b.personne_id,
            &b.presence,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct QualiteBody {
    qualite: String,
}

async fn convoquer_instance(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<QualiteBody>,
) -> Res<Json<Value>> {
    let (convoquees, ignorees) = st
        .ent
        .perfectionnement_convoquer_instance(s.etablissement_id, s.user_id, &s.role, id, &b.qualite)
        .await
        .map_err(map_db)?;
    Ok(Json(
        json!({"convoquees": convoquees, "ignorees": ignorees}),
    ))
}

#[derive(Deserialize)]
struct RappelBody {
    rappel_le: NaiveDate,
}

async fn rappel_regler(
    State(st): State<AppState>,
    s: EntSession,
    Path(campagne): Path<i16>,
    Json(b): Json<RappelBody>,
) -> Res<StatusCode> {
    st.ent
        .taxe_rappel_regler(
            s.etablissement_id,
            s.user_id,
            &s.role,
            campagne,
            b.rappel_le,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct MessageQuery {
    message: Option<String>,
}

async fn entreprises_csv(
    State(st): State<AppState>,
    s: EntSession,
    Path(campagne): Path<i16>,
    axum::extract::Query(q): axum::extract::Query<MessageQuery>,
) -> Res<axum::response::Response> {
    let csv = st
        .ent
        .taxe_campagne_entreprises_csv(
            s.etablissement_id,
            s.user_id,
            &s.role,
            campagne,
            q.message.as_deref(),
        )
        .await
        .map_err(map_db)?;
    crate::routes::attachment_response(
        csv,
        &format!("campagne-{campagne}-entreprises.csv"),
        "text/csv; charset=utf-8",
    )
}

async fn remerciement(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<axum::response::Response> {
    let pdf = st
        .ent
        .taxe_remerciement_pdf(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    crate::routes::attachment_response(pdf, "remerciement.pdf", "application/pdf")
}
