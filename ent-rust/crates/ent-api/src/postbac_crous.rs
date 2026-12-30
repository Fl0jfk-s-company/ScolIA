//! Routes `/postbac/crous/*` du socle 51, lot PBA5 (étudiants boursiers, dispenses d'assiduité, procédure contradictoire, liste
//! CROUS signée puis figée ; PBA-151, 153 à 158). Aucune règle ici : droits (`postbac.crous`, `postbac.crous.signer`), délai d'un
//! mois, dispenses, procédure contradictoire et figement de la liste sont contrôlés dans `ent-db`.
//! Aussi : réglage, suivi d'assiduité des boursiers, listes de l'année, information préalable (PBA-152, 159, 266) et
//! `/postbac/mon-dossier-bourse/*`, le libre-service de l'étudiant (PBA-154, 160), sans droit de catalogue.

use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use chrono::NaiveDate;
use ent_db::postbac_pba5_suite::ReglageBourse;
use ent_db::upload::{PolitiqueFichiers, UsageFichier};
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
        .route(
            "/postbac/crous/justificatifs",
            get(justificatif_lister).post(justificatif_demander),
        )
        .route(
            "/postbac/crous/justificatifs/{id}/reponse",
            post(justificatif_reponse),
        )
        .route(
            "/postbac/crous/justificatifs/{id}/conclure",
            post(justificatif_conclure),
        )
        .route(
            "/postbac/crous/justificatifs/{id}/piece",
            get(justificatif_piece_lire)
                .post(justificatif_piece)
                .layer(corps_fichier()),
        )
        .route(
            "/postbac/crous/pieces",
            post(piece_deposer).layer(corps_fichier()),
        )
        .route(
            "/postbac/mon-dossier-bourse/justificatifs/{id}/piece",
            post(mon_piece).layer(corps_fichier()),
        )
        .route("/postbac/crous/listes", get(listes).post(liste_preparer))
        .route(
            "/postbac/crous/reglage",
            get(reglage_lire).post(reglage_ecrire),
        )
        .route("/postbac/crous/suivi", get(suivi))
        .route("/postbac/crous/lignes/{id}/informer", post(ligne_informer))
        .route("/postbac/mon-dossier-bourse", get(mon_dossier))
        .route(
            "/postbac/mon-dossier-bourse/justificatifs/{id}",
            post(mon_justificatif),
        )
        .route(
            "/postbac/mon-dossier-bourse/informations/{id}",
            post(mon_observation),
        )
        .route("/postbac/mon-dossier-bourse/designations", post(designer))
        .route(
            "/postbac/mon-dossier-bourse/designations/{id}/revoquer",
            post(revoquer),
        )
        .route("/postbac/crous/listes/{id}", get(liste_lire))
        .route("/postbac/crous/listes/{id}/lignes", post(ligne_ajouter))
        .route("/postbac/crous/lignes/{id}/retirer", post(ligne_retirer))
        .route("/postbac/crous/listes/{id}/signer", post(liste_signer))
        .route(
            "/postbac/crous/listes/{id}/transmettre",
            post(liste_transmettre),
        )
}

fn corps_fichier() -> DefaultBodyLimit {
    DefaultBodyLimit::max(
        PolitiqueFichiers::depuis_env().limite_corps_base64(UsageFichier::Document),
    )
}

#[derive(Deserialize)]
struct FichierBody {
    nom: String,
    mime_type: String,
    contenu_base64: String,
}

fn octets(f: &FichierBody) -> Res<Vec<u8>> {
    base64::engine::general_purpose::STANDARD
        .decode(f.contenu_base64.trim())
        .map_err(|_| {
            (
                StatusCode::BAD_REQUEST,
                "contenu_base64 invalide".to_string(),
            )
        })
}

async fn piece_deposer(
    State(st): State<AppState>,
    s: EntSession,
    Json(f): Json<FichierBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let o = octets(&f)?;
    let id = st
        .ent
        .postbac_crous_piece_deposer(
            s.etablissement_id,
            s.user_id,
            &s.role,
            &f.nom,
            Some(&f.mime_type),
            &o,
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

async fn justificatif_piece(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(f): Json<FichierBody>,
) -> Res<StatusCode> {
    let o = octets(&f)?;
    st.ent
        .postbac_justificatif_piece_joindre(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &f.nom,
            Some(&f.mime_type),
            &o,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn mon_piece(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(f): Json<FichierBody>,
) -> Res<StatusCode> {
    let o = octets(&f)?;
    st.ent
        .postbac_mon_justificatif_piece(
            s.etablissement_id,
            s.user_id,
            id,
            &f.nom,
            Some(&f.mime_type),
            &o,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn justificatif_piece_lire(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Response> {
    let (o, mime) = st
        .ent
        .postbac_justificatif_piece_lire(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    let ext = match mime.as_str() {
        "application/pdf" => "pdf",
        "image/png" => "png",
        "image/jpeg" => "jpg",
        _ => "bin",
    };
    crate::routes::attachment_response_dyn(o, &format!("justificatif.{ext}"), &mime)
}

#[derive(Deserialize)]
struct BoursierBody {
    eleve_id: Uuid,
    annee_id: Uuid,
    source: Option<String>,
}

async fn boursier_declarer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<BoursierBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let source = b.source.unwrap_or_else(|| "secretariat".to_string());
    let id = st
        .ent
        .postbac_boursier_declarer(
            s.etablissement_id,
            s.user_id,
            &s.role,
            b.eleve_id,
            b.annee_id,
            &source,
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

async fn boursier_retirer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<BoursierBody>,
) -> Res<StatusCode> {
    st.ent
        .postbac_boursier_retirer(
            s.etablissement_id,
            s.user_id,
            &s.role,
            b.eleve_id,
            b.annee_id,
        )
        .await
        .map_err(map_db)?;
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

async fn dispense(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<DispenseBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let id = st
        .ent
        .postbac_dispense_enregistrer(
            s.etablissement_id,
            s.user_id,
            &s.role,
            b.eleve_id,
            b.du,
            b.au,
            &b.motif_code,
            b.objet_id,
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

async fn annee_courante(State(st): State<AppState>, s: EntSession) -> Res<Json<Value>> {
    let a = st
        .ent
        .postbac_crous_annee(s.etablissement_id, s.user_id, &s.role)
        .await
        .map_err(map_db)?;
    let (id, libelle) = a.unzip();
    Ok(Json(json!({"id": id, "libelle": libelle})))
}

#[derive(Deserialize)]
struct AnneeQuery {
    annee_id: Uuid,
}

async fn justificatif_lister(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<AnneeQuery>,
) -> Res<Json<Vec<Value>>> {
    let d = st
        .ent
        .postbac_justificatif_lister(s.etablissement_id, s.user_id, &s.role, q.annee_id)
        .await
        .map_err(map_db)?;
    Ok(Json(
        d.iter()
            .map(|x| {
                json!({"id": x.id, "eleve_id": x.eleve_id, "nom": x.nom, "prenom": x.prenom, "echeance": x.echeance,
                       "repondue": x.repondue, "reponse_texte": x.reponse_texte, "echue": x.echue, "issue": x.issue, "piece": x.piece})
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

async fn justificatif_demander(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<DemandeBody>,
) -> Res<(StatusCode, Json<Value>)> {
    let d = st
        .ent
        .postbac_justificatif_demander(
            s.etablissement_id,
            s.user_id,
            &s.role,
            b.eleve_id,
            b.annee_id,
            b.delai_jours,
        )
        .await
        .map_err(map_db)?;
    Ok((
        StatusCode::CREATED,
        Json(json!({"id": d.id, "eleve_id": d.eleve_id, "echeance": d.echeance, "issue": d.issue})),
    ))
}

#[derive(Deserialize)]
struct ReponseBody {
    objet_id: Option<Uuid>,
}

async fn justificatif_reponse(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ReponseBody>,
) -> Res<StatusCode> {
    st.ent
        .postbac_justificatif_reponse(s.etablissement_id, s.user_id, &s.role, id, b.objet_id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct ConclureBody {
    issue: String,
}

async fn justificatif_conclure(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ConclureBody>,
) -> Res<StatusCode> {
    st.ent
        .postbac_justificatif_conclure(s.etablissement_id, s.user_id, &s.role, id, &b.issue)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct ListeBody {
    annee_id: Uuid,
}

async fn liste_preparer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ListeBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let id = st
        .ent
        .postbac_liste_preparer(s.etablissement_id, s.user_id, &s.role, b.annee_id)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

async fn liste_lire(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Value>> {
    let (l, lignes) = st
        .ent
        .postbac_liste_lire(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    let lignes: Vec<Value> = lignes
        .iter()
        .map(|x| json!({"id": x.id, "eleve_id": x.eleve_id, "nom": x.nom, "prenom": x.prenom, "nature": x.nature, "date_fait": x.date_fait, "demande_id": x.demande_id,
                        "informe_le": x.informe_le, "repondre_avant": x.repondre_avant, "delai_ecoule": x.delai_ecoule, "observation": x.observation}))
        .collect();
    Ok(Json(
        json!({"id": l.id, "annee_id": l.annee_id, "signee": l.signee, "transmise": l.transmise, "lignes": lignes}),
    ))
}

#[derive(Deserialize)]
struct LigneBody {
    eleve_id: Uuid,
    nature: String,
    date_fait: NaiveDate,
    demande_id: Option<Uuid>,
}

async fn ligne_ajouter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<LigneBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let l = st
        .ent
        .postbac_liste_ajouter(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            b.eleve_id,
            &b.nature,
            b.date_fait,
            b.demande_id,
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(l)))
}

async fn ligne_retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .postbac_liste_retirer(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn liste_signer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .postbac_liste_signer(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn liste_transmettre(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ReponseBody>,
) -> Res<StatusCode> {
    st.ent
        .postbac_liste_transmettre(s.etablissement_id, s.user_id, &s.role, id, b.objet_id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn listes(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<AnneeQuery>,
) -> Res<Json<Vec<Value>>> {
    let l = st
        .ent
        .postbac_listes(s.etablissement_id, s.user_id, &s.role, q.annee_id)
        .await
        .map_err(map_db)?;
    Ok(Json(
        l.iter()
            .map(|x| json!({"id": x.id, "preparee_le": x.preparee_le, "signee": x.signee, "transmise": x.transmise, "lignes": x.lignes}))
            .collect(),
    ))
}

fn reglage_json(r: ReglageBourse) -> Value {
    json!({"seuil_presence_pct": r.seuil_presence_pct, "periode_jours": r.periode_jours,
           "delai_justificatif_jours": r.delai_justificatif_jours, "delai_information_jours": r.delai_information_jours,
           "conservation_listes_ans": r.conservation_listes_ans})
}

async fn reglage_lire(State(st): State<AppState>, s: EntSession) -> Res<Json<Value>> {
    let r = st
        .ent
        .postbac_bourse_reglage(s.etablissement_id, s.user_id, &s.role)
        .await
        .map_err(map_db)?;
    Ok(Json(reglage_json(r)))
}

#[derive(Deserialize)]
struct ReglageBody {
    seuil_presence_pct: i32,
    periode_jours: i32,
    delai_justificatif_jours: i32,
    delai_information_jours: i32,
    #[serde(default = "conservation_par_defaut")]
    conservation_listes_ans: i32,
}

fn conservation_par_defaut() -> i32 {
    ent_db::postbac_pba5_suite::REGLAGE_DEFAUT.conservation_listes_ans
}

async fn reglage_ecrire(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ReglageBody>,
) -> Res<StatusCode> {
    let r = ReglageBourse {
        seuil_presence_pct: b.seuil_presence_pct,
        periode_jours: b.periode_jours,
        delai_justificatif_jours: b.delai_justificatif_jours,
        delai_information_jours: b.delai_information_jours,
        conservation_listes_ans: b.conservation_listes_ans,
    };
    st.ent
        .postbac_bourse_reglage_ecrire(s.etablissement_id, s.user_id, &s.role, r)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn suivi(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<AnneeQuery>,
) -> Res<Json<Vec<Value>>> {
    let l = st
        .ent
        .postbac_boursiers_suivi(s.etablissement_id, s.user_id, &s.role, q.annee_id)
        .await
        .map_err(map_db)?;
    Ok(Json(
        l.iter()
            .map(|x| {
                json!({"eleve_id": x.eleve_id, "nom": x.nom, "prenom": x.prenom, "source": x.source, "attendues": x.attendues,
                       "manquees": x.manquees, "presence_pct": x.presence_pct, "sous_seuil": x.sous_seuil,
                       "premiere_absence": x.premiere_absence, "signalable": x.signalable,
                       "apprenti_depuis": x.apprenti_depuis, "parti_le": x.parti_le, "deja_signale": x.deja_signale})
            })
            .collect(),
    ))
}

#[derive(Deserialize)]
struct InformerBody {
    canal: String,
}

async fn ligne_informer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<InformerBody>,
) -> Res<Json<Value>> {
    let avant = st
        .ent
        .postbac_liste_informer(s.etablissement_id, s.user_id, &s.role, id, &b.canal)
        .await
        .map_err(map_db)?;
    Ok(Json(json!({"repondre_avant": avant})))
}

async fn mon_dossier(State(st): State<AppState>, s: EntSession) -> Res<Json<Value>> {
    let d = st
        .ent
        .postbac_mon_dossier_bourse(s.etablissement_id, s.user_id)
        .await
        .map_err(map_db)?;
    let demandes: Vec<Value> = d
        .demandes
        .iter()
        .map(|x| json!({"id": x.id, "echeance": x.echeance, "repondue": x.repondue, "reponse_texte": x.reponse_texte, "issue": x.issue, "piece": x.piece}))
        .collect();
    let informations: Vec<Value> = d
        .informations
        .iter()
        .map(|x| {
            json!({"id": x.id, "nature": x.nature, "date_fait": x.date_fait, "informe_le": x.informe_le,
                   "repondre_avant": x.repondre_avant, "observation": x.observation, "liste_signee": x.liste_signee})
        })
        .collect();
    let personnes: Vec<Value> = d
        .personnes
        .iter()
        .map(|x| json!({"user_id": x.user_id, "nom": x.nom, "designation_id": x.designation_id}))
        .collect();
    Ok(Json(
        json!({"boursier": d.boursier, "majeur": d.majeur, "demandes": demandes, "informations": informations, "personnes": personnes}),
    ))
}

#[derive(Deserialize)]
struct TexteBody {
    texte: String,
}

async fn mon_justificatif(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<TexteBody>,
) -> Res<Json<Value>> {
    st.ent
        .postbac_mon_justificatif_repondre(s.etablissement_id, s.user_id, id, &b.texte)
        .await
        .map_err(map_db)?;
    Ok(Json(json!({"ok": true})))
}

async fn mon_observation(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<TexteBody>,
) -> Res<Json<Value>> {
    st.ent
        .postbac_mon_observation(s.etablissement_id, s.user_id, id, &b.texte)
        .await
        .map_err(map_db)?;
    Ok(Json(json!({"ok": true})))
}

#[derive(Deserialize)]
struct DesignationBody {
    user_id: Uuid,
}

async fn designer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<DesignationBody>,
) -> Res<Json<Value>> {
    st.ent
        .postbac_designer(s.etablissement_id, s.user_id, b.user_id)
        .await
        .map_err(map_db)?;
    Ok(Json(json!({"ok": true})))
}

async fn revoquer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Value>> {
    st.ent
        .postbac_designation_revoquer(s.etablissement_id, s.user_id, id)
        .await
        .map_err(map_db)?;
    Ok(Json(json!({"ok": true})))
}
