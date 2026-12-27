//! Socle 51, lot PBA4, suite : liste à l'université (PBA-133), attestation descriptive (PBA-142), concours déclarés (PBA-143),
//! plannings imprimables (PBA-268). Aucune règle ici : droits et contrôles dans `ent-db::postbac_pba4_suite`.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Json, Router};
use chrono::NaiveDate;
use ent_db::postbac_pba4_suite::{AttestationCpge, DeclarationConcours, ResultatConcours};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::{attachment_response, map_db};
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/postbac/cpge/transmissions",
            get(transmissions).post(constater),
        )
        .route("/postbac/cpge/transmissions/apercu", get(apercu))
        .route("/postbac/cpge/transmissions/liste.csv", get(liste_csv))
        .route(
            "/postbac/cpge/attestations",
            get(attestations).post(delivrer),
        )
        .route("/postbac/cpge/attestations/{id}/pdf", get(attestation_pdf))
        .route("/postbac/cpge/mon-attestations", get(mes_attestations))
        .route(
            "/postbac/cpge/concours",
            get(concours).post(concours_saisir),
        )
        .route(
            "/postbac/cpge/mon-concours",
            get(mes_concours).post(mon_concours_declarer),
        )
        .route(
            "/postbac/cpge/colloscopes/{id}/planning.pdf",
            get(planning_colloscope),
        )
        .route(
            "/postbac/cpge/mon-planning-colleur.pdf",
            get(planning_colleur),
        )
        .route("/postbac/cpge/mon-planning.pdf", get(mon_planning))
}

#[derive(Deserialize)]
struct ListeQuery {
    unite_id: Uuid,
    annee_id: Uuid,
}

async fn apercu(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<ListeQuery>,
) -> Res<Json<Value>> {
    let jour = domain_eleve::horloge::jour_paris();
    let l = st
        .ent
        .cpge_liste_universite(
            s.etablissement_id,
            s.user_id,
            &s.role,
            q.unite_id,
            q.annee_id,
            jour,
        )
        .await
        .map_err(map_db)?;
    let lignes: Vec<Value> = l
        .lignes
        .iter()
        .map(|e| {
            json!({"eleve_id": e.eleve_id, "nom": e.nom, "prenom": e.prenom, "ine": e.ine,
                "numero_etudiant": e.numero_etudiant, "inscrit_le": e.inscrit_le})
        })
        .collect();
    Ok(Json(
        json!({"universite_libelle": l.universite_libelle, "lignes": lignes, "exclus": l.exclus, "empreinte": l.empreinte}),
    ))
}

async fn liste_csv(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<ListeQuery>,
) -> Res<Response> {
    let jour = domain_eleve::horloge::jour_paris();
    let l = st
        .ent
        .cpge_liste_universite(
            s.etablissement_id,
            s.user_id,
            &s.role,
            q.unite_id,
            q.annee_id,
            jour,
        )
        .await
        .map_err(map_db)?;
    attachment_response(
        l.csv.into_bytes(),
        "cpge-universite.csv",
        "text/csv; charset=utf-8",
    )
}

#[derive(Deserialize)]
struct ConstaterBody {
    unite_id: Uuid,
    annee_id: Uuid,
    empreinte: String,
}

async fn constater(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ConstaterBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let jour = domain_eleve::horloge::jour_paris();
    let id = st
        .ent
        .cpge_transmission_constater(
            s.etablissement_id,
            s.user_id,
            &s.role,
            b.unite_id,
            b.annee_id,
            jour,
            &b.empreinte,
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

#[derive(Deserialize)]
struct UniteQuery {
    unite_id: Uuid,
}

async fn transmissions(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<UniteQuery>,
) -> Res<Json<Value>> {
    let v = st
        .ent
        .cpge_transmissions(s.etablissement_id, s.user_id, &s.role, q.unite_id)
        .await
        .map_err(map_db)?;
    Ok(Json(Value::Array(
        v.iter()
            .map(|t| {
                json!({"id": t.id, "transmise_le": t.transmise_le, "nb_etudiants": t.nb_etudiants,
                    "universite_libelle": t.universite_libelle})
            })
            .collect(),
    )))
}

fn attestation_json(a: &AttestationCpge) -> Value {
    json!({"id": a.id, "eleve_id": a.eleve_id, "annee_id": a.annee_id, "version": a.version, "annee_libelle": a.annee_libelle,
        "unite_libelle": a.unite_libelle, "credits": a.credits, "delivree_le": a.delivree_le})
}

#[derive(Deserialize)]
struct EleveQuery {
    eleve_id: Uuid,
}

async fn attestations(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<EleveQuery>,
) -> Res<Json<Value>> {
    let v = st
        .ent
        .cpge_attestations(s.etablissement_id, s.user_id, &s.role, q.eleve_id)
        .await
        .map_err(map_db)?;
    Ok(Json(Value::Array(v.iter().map(attestation_json).collect())))
}

async fn mes_attestations(State(st): State<AppState>, s: EntSession) -> Res<Json<Value>> {
    let v = st
        .ent
        .cpge_mes_attestations(s.etablissement_id, s.user_id)
        .await
        .map_err(map_db)?;
    Ok(Json(Value::Array(v.iter().map(attestation_json).collect())))
}

#[derive(Deserialize)]
struct DelivrerBody {
    eleve_id: Uuid,
    annee_id: Uuid,
}

async fn delivrer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<DelivrerBody>,
) -> Res<(StatusCode, Json<Value>)> {
    let jour: NaiveDate = domain_eleve::horloge::jour_paris();
    let a = st
        .ent
        .cpge_attestation_delivrer(
            s.etablissement_id,
            s.user_id,
            &s.role,
            b.eleve_id,
            b.annee_id,
            jour,
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(attestation_json(&a))))
}

async fn attestation_pdf(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Response> {
    let o = st
        .ent
        .cpge_attestation_pdf(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    attachment_response(o, "attestation-cpge.pdf", "application/pdf")
}

fn concours_json(r: &ResultatConcours) -> Value {
    json!({"eleve_id": r.eleve_id, "eleve_libelle": r.eleve_libelle, "annee_id": r.annee_id, "concours": r.concours, "ecole": r.ecole,
        "resultat": r.resultat, "origine": r.origine, "version": r.version})
}

#[derive(Deserialize)]
struct AnneeQuery {
    annee_id: Uuid,
}

async fn concours(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<AnneeQuery>,
) -> Res<Json<Value>> {
    let v = st
        .ent
        .cpge_concours_annee(s.etablissement_id, s.user_id, &s.role, q.annee_id)
        .await
        .map_err(map_db)?;
    Ok(Json(Value::Array(v.iter().map(concours_json).collect())))
}

async fn mes_concours(State(st): State<AppState>, s: EntSession) -> Res<Json<Value>> {
    let v = st
        .ent
        .cpge_mes_concours(s.etablissement_id, s.user_id)
        .await
        .map_err(map_db)?;
    Ok(Json(Value::Array(v.iter().map(concours_json).collect())))
}

#[derive(Deserialize)]
struct ConcoursBody {
    eleve_id: Option<Uuid>,
    /// Absent : l'année scolaire courante (déclaration de l'étudiant).
    annee_id: Option<Uuid>,
    concours: String,
    #[serde(default)]
    ecole: String,
    resultat: String,
}

async fn declaration(st: &AppState, s: &EntSession, b: ConcoursBody) -> Res<DeclarationConcours> {
    let annee_id = match b.annee_id {
        Some(a) => a,
        None => st
            .ent
            .cpge_annee_courante(s.etablissement_id)
            .await
            .map_err(map_db)?,
    };
    Ok(DeclarationConcours {
        annee_id,
        concours: b.concours,
        ecole: b.ecole,
        resultat: b.resultat,
    })
}

async fn concours_saisir(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ConcoursBody>,
) -> Res<(StatusCode, Json<i32>)> {
    let eleve = b
        .eleve_id
        .ok_or((StatusCode::BAD_REQUEST, "étudiant obligatoire".to_string()))?;
    let d = declaration(&st, &s, b).await?;
    let v = st
        .ent
        .cpge_concours_declarer(s.etablissement_id, s.user_id, &s.role, eleve, &d)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(v)))
}

async fn mon_concours_declarer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ConcoursBody>,
) -> Res<(StatusCode, Json<i32>)> {
    let d = declaration(&st, &s, b).await?;
    let v = st
        .ent
        .cpge_mon_concours_declarer(s.etablissement_id, s.user_id, &d)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(v)))
}

#[derive(Deserialize)]
struct PlanningQuery {
    colleur: Option<Uuid>,
}

async fn planning_colloscope(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<PlanningQuery>,
) -> Res<Response> {
    let jour = domain_eleve::horloge::jour_paris();
    let o = st
        .ent
        .cpge_planning_colloscope_pdf(s.etablissement_id, s.user_id, &s.role, id, q.colleur, jour)
        .await
        .map_err(map_db)?;
    attachment_response(o, "planning-colles.pdf", "application/pdf")
}

async fn planning_colleur(State(st): State<AppState>, s: EntSession) -> Res<Response> {
    let jour = domain_eleve::horloge::jour_paris();
    let o = st
        .ent
        .cpge_mon_planning_colleur_pdf(s.etablissement_id, s.user_id, &s.role, jour)
        .await
        .map_err(map_db)?;
    attachment_response(o, "mes-colles.pdf", "application/pdf")
}

async fn mon_planning(State(st): State<AppState>, s: EntSession) -> Res<Response> {
    let jour = domain_eleve::horloge::jour_paris();
    let o = st
        .ent
        .cpge_mon_planning_pdf(s.etablissement_id, s.user_id, jour)
        .await
        .map_err(map_db)?;
    attachment_response(o, "mon-colloscope.pdf", "application/pdf")
}
