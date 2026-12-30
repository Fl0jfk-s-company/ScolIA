//! Routes `/apprentissage/*` du socle 51, lots PBA7 (contrat d'apprentissage, avenants, rupture, maître, liens employeur) et PBA6
//! (calendrier d'alternance, exceptions, taux en centre, calendrier de l'apprenti). Aucune règle ici : droits
//! (`apprentissage.contrats`, `apprentissage.calendrier`, D-017), contrôles et gardes sont dans `ent-db`. Le jeton d'un lien employeur
//! n'est rendu qu'une fois, à l'ouverture ; la route publique de l'employeur est dans `apprentissage_maitre`.
//! `/apprentissage/mon-calendrier` n'exige pas de droit de catalogue : le service lit le compte de l'apprenti.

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
        // PBA7
        .route("/apprentissage/contrats/{id}", get(lire))
        .route("/apprentissage/contrats/{id}/etapes", post(etape))
        .route("/apprentissage/contrats/{id}/avenants", post(avenant))
        .route("/apprentissage/contrats/{id}/rupture", post(rupture))
        .route("/apprentissage/contrats/{id}/fin", post(fin))
        .route("/apprentissage/contrats/{id}/essai", get(essai))
        .route(
            "/apprentissage/contrats/{id}/maitres",
            get(maitres).post(maitre_declarer),
        )
        .route(
            "/apprentissage/contrats/{id}/contacts-employeur",
            get(contacts_employeur),
        )
        .route("/apprentissage/employeurs", get(employeurs))
        .route("/apprentissage/alternance-options", get(alternance_options))
        .route(
            "/apprentissage/maitres/{id}/terminer",
            post(maitre_terminer),
        )
        .route("/apprentissage/contrats/{id}/liens", post(lien_ouvrir))
        .route("/apprentissage/liens/{id}/revoquer", post(lien_revoquer))
        .route("/apprentissage/liens/{id}/acces", get(lien_acces))
        .route("/apprentissage/mes-contrats-a-signer", get(a_signer))
        .route("/apprentissage/mes-contrats-a-signer/{id}", post(signer))
        .route(
            "/apprentissage/contrats/{id}/signatures",
            get(signatures).post(signature_papier),
        )
        .route("/apprentissage/accompagnements", get(accompagnements))
        .route(
            "/apprentissage/accompagnements/{id}",
            post(accompagnement_suivre),
        )
        // PBA6
        .route("/apprentissage/alternances", post(alternance_creer))
        .route("/apprentissage/alternances/{id}", get(alternance_lire))
        .route(
            "/apprentissage/alternances/{id}/jours",
            post(alternance_ecrire),
        )
        .route(
            "/apprentissage/alternances/{id}/publier",
            post(alternance_publier),
        )
        .route(
            "/apprentissage/alternances/{id}/versions",
            post(alternance_version),
        )
        .route("/apprentissage/alternances/{id}/taux", get(alternance_taux))
        .route("/apprentissage/alternance/exceptions", post(exception))
        .route("/apprentissage/mon-calendrier", get(mon_calendrier))
}

fn contrat_json(c: ent_db::postbac_pba7::Contrat) -> Value {
    json!({"id": c.id, "eleve_id": c.eleve_id, "source": c.source, "reference_source": c.reference_source,
        "employeur_entreprise_id": c.employeur_entreprise_id, "siret_execution": c.siret_execution, "diplome_code": c.diplome_code,
        "rncp_code": c.rncp_code, "opco_code": c.opco_code, "debut": c.debut, "fin": c.fin, "debut_formation": c.debut_formation,
        "numero_depot": c.numero_depot, "etat": c.etat, "duree_derogatoire": c.duree_derogatoire})
}

#[derive(Deserialize)]
pub(crate) struct ContratBody {
    eleve_id: Uuid,
    source: String,
    reference_source: Option<String>,
    employeur_entreprise_id: Uuid,
    siret_execution: String,
    diplome_code: String,
    rncp_code: Option<String>,
    opco_code: Option<String>,
    debut: NaiveDate,
    fin: NaiveDate,
    debut_formation: Option<NaiveDate>,
    numero_depot: Option<String>,
    etat_initial: String,
    #[serde(default)]
    duree_derogatoire: bool,
}

pub(crate) async fn creer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ContratBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let n = ent_db::postbac_pba7::NouveauContrat {
        eleve_id: b.eleve_id,
        source: b.source,
        reference_source: b.reference_source,
        employeur_entreprise_id: b.employeur_entreprise_id,
        siret_execution: b.siret_execution,
        diplome_code: b.diplome_code,
        rncp_code: b.rncp_code,
        opco_code: b.opco_code,
        debut: b.debut,
        fin: b.fin,
        debut_formation: b.debut_formation,
        numero_depot: b.numero_depot,
        etat_initial: b.etat_initial,
        duree_derogatoire: b.duree_derogatoire,
    };
    let id = st
        .ent
        .contrat_enregistrer(s.etablissement_id, s.user_id, &s.role, &n)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

async fn lire(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<Value>> {
    let (c, faits) = st
        .ent
        .contrat_lire(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok(Json(json!({
        "contrat": contrat_json(c),
        "faits": faits.into_iter().map(|f| json!({"nature": f.nature, "date_effet": f.date_effet, "motif_code": f.motif_code,
            "objet_id": f.objet_id, "detail": f.detail, "etat_apres": f.etat_apres})).collect::<Vec<_>>(),
    })))
}

#[derive(Deserialize)]
struct EtapeBody {
    /// `signature`, `transmission`, `depot`, `refus` ou `debut`.
    etape: String,
    numero: Option<String>,
    date_effet: NaiveDate,
    piece_objet_id: Option<Uuid>,
}

async fn etape(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<EtapeBody>,
) -> Res<StatusCode> {
    use ent_db::postbac_pba7::Etape;
    let e = match b.etape.as_str() {
        "signature" => Etape::Signature,
        "transmission" => Etape::Transmission,
        "depot" => Etape::Depot {
            numero: b.numero.unwrap_or_default(),
        },
        "refus" => Etape::Refus,
        "debut" => Etape::Debut,
        _ => {
            return Err((
                StatusCode::UNPROCESSABLE_ENTITY,
                "étape inconnue".to_string(),
            ))
        }
    };
    st.ent
        .contrat_avancer(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &e,
            b.date_effet,
            b.piece_objet_id,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct AvenantBody {
    date_effet: NaiveDate,
    nouvelle_fin: Option<NaiveDate>,
    detail: String,
    piece_objet_id: Option<Uuid>,
    #[serde(default)]
    duree_derogatoire: bool,
}

async fn avenant(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AvenantBody>,
) -> Res<StatusCode> {
    st.ent
        .contrat_avenant(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            b.date_effet,
            b.nouvelle_fin,
            &b.detail,
            b.piece_objet_id,
            b.duree_derogatoire,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct RuptureBody {
    date_effet: NaiveDate,
    motif: Option<String>,
    piece_objet_id: Uuid,
}

async fn rupture(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RuptureBody>,
) -> Res<Json<Value>> {
    let etat = st
        .ent
        .contrat_rompre(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            b.date_effet,
            b.motif.as_deref(),
            b.piece_objet_id,
        )
        .await
        .map_err(map_db)?;
    Ok(Json(json!({ "etat": etat })))
}

#[derive(Deserialize)]
struct FinBody {
    date_effet: NaiveDate,
}

async fn fin(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<FinBody>,
) -> Res<StatusCode> {
    st.ent
        .contrat_terminer(s.etablissement_id, s.user_id, &s.role, id, b.date_effet)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct JourQuery {
    a: Option<NaiveDate>,
}

async fn essai(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<JourQuery>,
) -> Res<Json<Value>> {
    let a = q.a.unwrap_or_else(domain_eleve::horloge::jour_paris);
    let e = st
        .ent
        .contrat_essai(s.etablissement_id, s.user_id, &s.role, id, a)
        .await
        .map_err(map_db)?;
    Ok(Json(
        json!({"jours_comptes": e.jours_comptes, "jours_restants": e.jours_restants, "fin_estimee": e.fin_estimee,
        "terminee": e.terminee, "alerte": e.alerte}),
    ))
}

async fn maitres(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Value>> {
    let v = st
        .ent
        .maitres_du_contrat(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok(Json(json!(v.into_iter().map(|m| json!({"id": m.id, "personne_id": m.personne_id, "du": m.du, "au": m.au, "nom": m.nom, "prenom": m.prenom, "email": m.email})).collect::<Vec<_>>())))
}

/// Au choix : `personne_id`, `contact_id` (contact de l'employeur) ou `nom` / `prenom` / `email`.
#[derive(Deserialize)]
struct MaitreBody {
    personne_id: Option<Uuid>,
    contact_id: Option<Uuid>,
    nom: Option<String>,
    prenom: Option<String>,
    email: Option<String>,
    du: NaiveDate,
}

async fn maitre_declarer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MaitreBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    use ent_db::postbac_pba7::ChoixMaitre;
    let m = match (b.personne_id, b.contact_id) {
        (Some(p), _) => {
            st.ent
                .maitre_declarer(s.etablissement_id, s.user_id, &s.role, id, p, b.du)
                .await
        }
        (None, contact) => {
            let choix = match contact {
                Some(c) => ChoixMaitre::Contact(c),
                None => ChoixMaitre::Saisi {
                    nom: b.nom.unwrap_or_default(),
                    prenom: b.prenom.unwrap_or_default(),
                    email: b.email,
                },
            };
            st.ent
                .maitre_declarer_choix(s.etablissement_id, s.user_id, &s.role, id, &choix, b.du)
                .await
        }
    }
    .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(m)))
}

async fn contacts_employeur(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Value>> {
    let v = st
        .ent
        .contacts_employeur(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok(Json(json!(v.into_iter().map(|c| json!({"id": c.id, "nom": c.nom, "prenom": c.prenom, "fonction": c.fonction, "email": c.email})).collect::<Vec<_>>())))
}

async fn employeurs(State(st): State<AppState>, s: EntSession) -> Res<Json<Value>> {
    let v = st
        .ent
        .employeurs_apprentissage(s.etablissement_id, s.user_id, &s.role)
        .await
        .map_err(map_db)?;
    Ok(Json(json!(v
        .into_iter()
        .map(|e| json!({"id": e.id, "raison_sociale": e.raison_sociale, "siret": e.siret}))
        .collect::<Vec<_>>())))
}

async fn alternance_options(State(st): State<AppState>, s: EntSession) -> Res<Json<Value>> {
    let o = st
        .ent
        .alternance_options(s.etablissement_id, s.user_id, &s.role)
        .await
        .map_err(map_db)?;
    Ok(Json(json!({
        "annees": o.annees.into_iter().map(|(id, libelle)| json!({"id": id, "libelle": libelle})).collect::<Vec<_>>(),
        "groupes": o.groupes.into_iter().map(|(id, annee_id, libelle)| json!({"id": id, "annee_id": annee_id, "libelle": libelle})).collect::<Vec<_>>(),
        "calendriers": o.calendriers.into_iter().map(|(id, libelle, annee_id, version, publie)| json!({"id": id, "libelle": libelle, "annee_id": annee_id, "version": version, "publie": publie})).collect::<Vec<_>>(),
    })))
}

#[derive(Deserialize)]
struct AuBody {
    au: NaiveDate,
}

async fn maitre_terminer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AuBody>,
) -> Res<StatusCode> {
    st.ent
        .maitre_terminer(s.etablissement_id, s.user_id, &s.role, id, b.au)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct LienBody {
    personne_id: Uuid,
    valide_jours: i64,
}

/// Le jeton n'est rendu qu'ici, une seule fois : seule son empreinte est gardée.
async fn lien_ouvrir(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<LienBody>,
) -> Res<(StatusCode, Json<Value>)> {
    let (lien, jeton) = st
        .ent
        .lien_ouvrir(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            b.personne_id,
            b.valide_jours,
        )
        .await
        .map_err(map_db)?;
    Ok((
        StatusCode::CREATED,
        Json(json!({"id": lien, "jeton": jeton})),
    ))
}

async fn lien_revoquer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .lien_revoquer(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn lien_acces(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Value>> {
    let (n, dernier) = st
        .ent
        .lien_acces_resume(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok(Json(json!({"consultations": n, "derniere": dernier})))
}

// ───────────── PBA6 ─────────────

#[derive(Deserialize)]
struct JourBody {
    jour: NaiveDate,
    lieu: String,
}

#[derive(Deserialize)]
struct AlternanceBody {
    groupe_id: Uuid,
    annee_id: Uuid,
    libelle: String,
    jours: Vec<JourBody>,
}

fn jours(v: Vec<JourBody>) -> Vec<(NaiveDate, String)> {
    v.into_iter().map(|j| (j.jour, j.lieu)).collect()
}

async fn alternance_creer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<AlternanceBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let id = st
        .ent
        .alternance_creer(
            s.etablissement_id,
            s.user_id,
            &s.role,
            b.groupe_id,
            b.annee_id,
            &b.libelle,
            &jours(b.jours),
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

async fn alternance_lire(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Value>> {
    let (c, j) = st
        .ent
        .alternance_lire(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok(Json(
        json!({"id": c.id, "groupe_id": c.groupe_id, "annee_id": c.annee_id, "libelle": c.libelle, "version": c.version,
        "publie": c.publie, "jours": j.into_iter().map(|(jour, lieu)| json!({"jour": jour, "lieu": lieu})).collect::<Vec<_>>()}),
    ))
}

#[derive(Deserialize)]
struct JoursBody {
    jours: Vec<JourBody>,
}

async fn alternance_ecrire(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<JoursBody>,
) -> Res<StatusCode> {
    st.ent
        .alternance_ecrire(s.etablissement_id, s.user_id, &s.role, id, &jours(b.jours))
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn alternance_publier(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .alternance_publier(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn alternance_version(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let n = st
        .ent
        .alternance_nouvelle_version(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(n)))
}

#[derive(Deserialize)]
struct TauxQuery {
    seuil: Option<f64>,
}

async fn alternance_taux(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<TauxQuery>,
) -> Res<Json<Value>> {
    let t = st
        .ent
        .alternance_taux_centre(s.etablissement_id, s.user_id, &s.role, id, q.seuil)
        .await
        .map_err(map_db)?;
    Ok(Json(
        json!({"jours_centre": t.jours_centre, "jours_total": t.jours_total, "pourcent": t.pourcent, "sous_le_seuil": t.sous_le_seuil}),
    ))
}

#[derive(Deserialize)]
struct ExceptionBody {
    eleve_id: Uuid,
    jour: NaiveDate,
    lieu: String,
    motif: String,
}

async fn exception(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ExceptionBody>,
) -> Res<StatusCode> {
    st.ent
        .alternance_exception(
            s.etablissement_id,
            s.user_id,
            &s.role,
            b.eleve_id,
            b.jour,
            &b.lieu,
            &b.motif,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct PeriodeQuery {
    du: Option<NaiveDate>,
    au: Option<NaiveDate>,
}

/// Les jours de l'apprenti connecté, du jour au jour + 30 par défaut.
async fn mon_calendrier(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<PeriodeQuery>,
) -> Res<Json<Value>> {
    let du = q.du.unwrap_or_else(domain_eleve::horloge::jour_paris);
    let au = q.au.unwrap_or(du + chrono::Duration::days(30));
    let v = st
        .ent
        .mon_calendrier_alternance(s.etablissement_id, s.user_id, du, au)
        .await
        .map_err(map_db)?;
    Ok(Json(json!(v
        .into_iter()
        .map(|(jour, lieu)| json!({"jour": jour, "lieu": lieu}))
        .collect::<Vec<_>>())))
}

async fn a_signer(
    State(st): State<AppState>,
    s: EntSession,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let v = st
        .ent
        .apprentissage_a_signer(s.etablissement_id, s.user_id)
        .await
        .map_err(map_db)?;
    Ok(Json(serde_json::json!(v
        .iter()
        .map(
            |c| serde_json::json!({"contrat_id": c.contrat_id, "prenom": c.prenom, "nom": c.nom,
            "diplome_code": c.diplome_code, "debut": c.debut, "fin": c.fin})
        )
        .collect::<Vec<_>>())))
}

async fn signer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, (StatusCode, String)> {
    st.ent
        .apprentissage_signer(s.etablissement_id, s.user_id, id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn signatures(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let v = st
        .ent
        .apprentissage_signatures(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok(Json(serde_json::json!(v
        .iter()
        .map(|x| serde_json::json!({"personne_id": x.personne_id, "nom": x.nom, "mode": x.mode}))
        .collect::<Vec<_>>())))
}

#[derive(serde::Deserialize)]
struct SignaturePapierBody {
    personne_id: Uuid,
}

async fn signature_papier(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SignaturePapierBody>,
) -> Result<StatusCode, (StatusCode, String)> {
    st.ent
        .apprentissage_signature_papier(s.etablissement_id, s.user_id, &s.role, id, b.personne_id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn accompagnements(
    State(st): State<AppState>,
    s: EntSession,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let v = st
        .ent
        .apprentissage_accompagnements(s.etablissement_id, s.user_id, &s.role)
        .await
        .map_err(map_db)?;
    Ok(Json(serde_json::json!(v
        .iter()
        .map(|a| serde_json::json!({"id": a.id, "prenom": a.prenom, "nom": a.nom, "ouvert_le": a.ouvert_le,
            "echeance": a.echeance, "suivi": a.suivi, "clos_le": a.clos_le}))
        .collect::<Vec<_>>())))
}

#[derive(serde::Deserialize)]
struct SuiviBody {
    suivi: String,
    #[serde(default)]
    clore: bool,
}

async fn accompagnement_suivre(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SuiviBody>,
) -> Result<StatusCode, (StatusCode, String)> {
    st.ent
        .apprentissage_accompagnement_suivre(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &b.suivi,
            b.clore,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}
