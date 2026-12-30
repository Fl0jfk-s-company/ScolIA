//! Routes du socle 51 : financement OPCO du CFA (PBA11), récapitulatif d'assiduité à l'employeur, apprentis sans employeur,
//! réclamations et exports de travail SIFA / bilan pédagogique et financier. Aucune règle ici : droits et contrôles sont dans
//! `ent-db` (`cfa_financement`, `cfa_suivi`). `/apprentissage/mes-recaps*` n'exige aucun droit : le service lit le compte de l'apprenti.
//! La lecture par le maître d'apprentissage est publique, dans `apprentissage_maitre`.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::NaiveDate;
use ent_db::cfa_calcul::Reglage;
use ent_db::cfa_employeur::{InfoEmployeur, ReglageEmployeur};
use ent_db::cfa_financement::{Echeance, NouveauBareme};
use ent_db::cfa_suivi::Recap;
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
            "/apprentissage/financement/reglage",
            get(reglage).post(reglage_enregistrer),
        )
        .route(
            "/apprentissage/financement/baremes",
            get(baremes).post(bareme_enregistrer),
        )
        .route(
            "/apprentissage/financement/contrats/{id}",
            get(dossier).post(prendre_en_charge),
        )
        .route(
            "/apprentissage/financement/contrats/{id}/recalculer",
            post(recalculer),
        )
        .route(
            "/apprentissage/financement/contrats/{id}/participation",
            post(participation),
        )
        .route(
            "/apprentissage/financement/contrats/{id}/maintien",
            post(maintien),
        )
        .route(
            "/apprentissage/contrats/{id}/attestation-presence",
            get(attestation_presence),
        )
        .route(
            "/apprentissage/financement/contrats/{id}/heures",
            get(heures),
        )
        .route(
            "/apprentissage/financement/contrats/{id}/certificats",
            get(certificats).post(certifier),
        )
        .route(
            "/apprentissage/financement/certificats/{id}/pdf",
            get(certificat_pdf),
        )
        .route("/apprentissage/financement/a-facturer", get(a_facturer))
        .route(
            "/apprentissage/financement/facturer-tout",
            post(facturer_tout),
        )
        .route(
            "/apprentissage/financement/echeances/{id}/facturer",
            post(facturer),
        )
        .route("/apprentissage/financement/factures", get(factures))
        .route(
            "/apprentissage/financement/factures/{id}/pdf",
            get(facture_pdf),
        )
        .route(
            "/apprentissage/financement/factures/{id}/suivi",
            post(suivi),
        )
        .route(
            "/apprentissage/contrats/{id}/recaps",
            get(recaps).post(recap_preparer),
        )
        .route("/apprentissage/recaps/{id}/valider", post(recap_valider))
        .route(
            "/apprentissage/employeur/reglage",
            get(reglage_employeur).post(reglage_employeur_ecrire),
        )
        .route("/apprentissage/employeur/fermetures", post(fermeture))
        .route(
            "/apprentissage/employeur/attestations/{id}/vue",
            post(attestation_vue),
        )
        .route(
            "/apprentissage/contrats/{id}/employeur",
            get(suivi_employeur),
        )
        .route("/apprentissage/contrats/{id}/exclusions", post(exclusion))
        .route(
            "/apprentissage/contrats/{id}/heures-distance",
            post(heures_distance),
        )
        .route("/apprentissage/mes-recaps", get(mes_recaps))
        .route("/apprentissage/mes-recaps/{id}/signaler", post(signaler))
        .route("/apprentissage/sans-employeur", get(sans_employeur))
        .route(
            "/apprentissage/reclamations",
            get(reclamations).post(reclamation_creer),
        )
        .route(
            "/apprentissage/reclamations/{id}/traiter",
            post(reclamation_traiter),
        )
        .route("/apprentissage/exports/sifa/{annee}", get(sifa))
        .route("/apprentissage/exports/bpf/{annee}", get(bpf))
}

fn fichier(type_mime: &'static str, nom: String, corps: Vec<u8>) -> Response {
    (
        [
            (header::CONTENT_TYPE, type_mime.to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{nom}\""),
            ),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
        corps,
    )
        .into_response()
}

async fn reglage(State(st): State<AppState>, s: EntSession) -> Res<Json<Value>> {
    let r = st
        .ent
        .opco_reglage(s.etablissement_id, s.user_id, &s.role)
        .await
        .map_err(map_db)?;
    Ok(Json(
        json!({"minutes_par_jour": r.minutes_par_jour, "pourcentages": r.pct, "mois": r.mois, "delai_recap_heures": r.delai_recap_heures}),
    ))
}

#[derive(Deserialize)]
struct ReglageBody {
    minutes_par_jour: i32,
    pourcentages: [i16; 4],
    mois: [i16; 2],
    delai_recap_heures: i32,
}

async fn reglage_enregistrer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ReglageBody>,
) -> Res<StatusCode> {
    let r = Reglage {
        minutes_par_jour: b.minutes_par_jour,
        pct: b.pourcentages,
        mois: b.mois,
        delai_recap_heures: b.delai_recap_heures,
    };
    st.ent
        .opco_reglage_enregistrer(s.etablissement_id, s.user_id, &s.role, &r)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn baremes(State(st): State<AppState>, s: EntSession) -> Res<Json<Value>> {
    let v = st
        .ent
        .npec_lister(s.etablissement_id, s.user_id, &s.role)
        .await
        .map_err(map_db)?;
    Ok(Json(json!(v
        .into_iter()
        .map(|b| json!({"id": b.id, "diplome_code": b.diplome_code, "branche_code": b.branche_code,
            "montant_annuel_centimes": b.montant_annuel_centimes, "du": b.du, "au": b.au, "reference": b.reference}))
        .collect::<Vec<_>>())))
}

#[derive(Deserialize)]
struct BaremeBody {
    diplome_code: String,
    #[serde(default)]
    branche_code: String,
    montant_annuel_centimes: i64,
    du: NaiveDate,
    au: Option<NaiveDate>,
    reference: Option<String>,
}

async fn bareme_enregistrer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<BaremeBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let n = NouveauBareme {
        diplome_code: b.diplome_code,
        branche_code: b.branche_code,
        montant_annuel_centimes: b.montant_annuel_centimes,
        du: b.du,
        au: b.au,
        reference: b.reference,
    };
    let id = st
        .ent
        .npec_enregistrer(s.etablissement_id, s.user_id, &s.role, &n)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

fn echeance_json(e: Echeance) -> Value {
    json!({"id": e.id, "annee": e.annee, "rang": e.rang, "montant_centimes": e.montant_centimes, "exigible_le": e.exigible_le,
        "annulee": e.annulee, "facture_id": e.facture_id})
}

async fn dossier(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Value>> {
    let d = st
        .ent
        .opco_dossier(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok(Json(
        json!({"prise_en_charge_id": d.prise_en_charge_id, "montant_annuel_centimes": d.montant_annuel_centimes,
        "total_du_centimes": d.total_du_centimes, "a_recalculer": d.a_recalculer,
        "maintien": d.maintien.map(|m| json!({"jusqu_au": m.jusqu_au, "date_examen": m.date_examen, "fin_constatee": m.fin_constatee})),
        "echeances": d.echeances.into_iter().map(echeance_json).collect::<Vec<_>>()}),
    ))
}

#[derive(Deserialize)]
struct PecBody {
    #[serde(default)]
    branche_code: String,
}

async fn prendre_en_charge(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PecBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let p = st
        .ent
        .opco_prendre_en_charge(s.etablissement_id, s.user_id, &s.role, id, &b.branche_code)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(p)))
}

async fn recalculer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .opco_recalculer(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct MontantBody {
    montant_centimes: i64,
}

async fn participation(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MontantBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let e = st
        .ent
        .opco_participation(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            b.montant_centimes,
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(e)))
}

#[derive(Deserialize)]
struct MaintienBody {
    date_examen: Option<NaiveDate>,
    fin_constatee: Option<NaiveDate>,
}

async fn maintien(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MaintienBody>,
) -> Res<StatusCode> {
    st.ent
        .maintien_enregistrer(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            b.date_examen,
            b.fin_constatee,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn attestation_presence(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Response> {
    let pdf = st
        .ent
        .attestation_presence_pdf(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok(fichier(
        "application/pdf",
        "attestation-presence.pdf".into(),
        pdf,
    ))
}

#[derive(Deserialize)]
struct PeriodeQuery {
    du: NaiveDate,
    au: NaiveDate,
}

async fn heures(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<PeriodeQuery>,
) -> Res<Json<Value>> {
    let h = st
        .ent
        .apprentissage_heures(s.etablissement_id, s.user_id, &s.role, id, q.du, q.au)
        .await
        .map_err(map_db)?;
    Ok(Json(
        json!({"jours_centre": h.jours_centre, "minutes_prevues": h.minutes_prevues, "minutes_realisees": h.minutes_realisees}),
    ))
}

async fn certificats(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Value>> {
    let v = st
        .ent
        .certificats(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok(Json(json!(v
        .into_iter()
        .map(|c| json!({"id": c.id, "du": c.du, "au": c.au, "jours_centre": c.jours_centre, "minutes_prevues": c.minutes_prevues,
            "minutes_realisees": c.minutes_realisees}))
        .collect::<Vec<_>>())))
}

async fn certifier(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PeriodeQuery>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let c = st
        .ent
        .certificat_signer(s.etablissement_id, s.user_id, &s.role, id, b.du, b.au)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(c)))
}

async fn certificat_pdf(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Response> {
    let pdf = st
        .ent
        .certificat_pdf(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok(fichier(
        "application/pdf",
        "certificat-de-realisation.pdf".into(),
        pdf,
    ))
}

async fn a_facturer(State(st): State<AppState>, s: EntSession) -> Res<Json<Value>> {
    let v = st
        .ent
        .opco_a_facturer(s.etablissement_id, s.user_id, &s.role)
        .await
        .map_err(map_db)?;
    Ok(Json(json!(v
        .into_iter()
        .map(|e| json!({"id": e.id, "contrat_id": e.contrat_id, "apprenti": e.apprenti, "annee": e.annee, "rang": e.rang,
            "montant_centimes": e.montant_centimes, "exigible_le": e.exigible_le, "limite_le": e.limite_le}))
        .collect::<Vec<_>>())))
}

async fn facturer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let f = st
        .ent
        .opco_facturer(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(f)))
}

async fn facturer_tout(State(st): State<AppState>, s: EntSession) -> Res<Json<Value>> {
    let (emises, retenues) = st
        .ent
        .opco_facturer_tout(s.etablissement_id, s.user_id, &s.role)
        .await
        .map_err(map_db)?;
    Ok(Json(
        json!({"emises": emises, "retenues": retenues.into_iter().map(|(id, raison)| json!({"echeance_id": id, "raison": raison})).collect::<Vec<_>>()}),
    ))
}

async fn factures(State(st): State<AppState>, s: EntSession) -> Res<Json<Value>> {
    let v = st
        .ent
        .opco_factures(s.etablissement_id, s.user_id, &s.role)
        .await
        .map_err(map_db)?;
    Ok(Json(json!(v
        .into_iter()
        .map(|f| json!({"id": f.id, "numero": f.numero, "contrat_id": f.contrat_id, "apprenti": f.apprenti, "destinataire": f.destinataire,
            "montant_centimes": f.montant_centimes, "emise_le": f.emise_le, "encaisse_centimes": f.encaisse_centimes, "statut": f.statut}))
        .collect::<Vec<_>>())))
}

async fn facture_pdf(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Response> {
    let pdf = st
        .ent
        .opco_facture_pdf(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok(fichier("application/pdf", "facture-cfa.pdf".into(), pdf))
}

#[derive(Deserialize)]
struct SuiviBody {
    nature: String,
    le: NaiveDate,
    montant_centimes: Option<i64>,
    motif: Option<String>,
}

async fn suivi(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SuiviBody>,
) -> Res<StatusCode> {
    st.ent
        .opco_suivi(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &b.nature,
            b.le,
            b.montant_centimes,
            b.motif.as_deref(),
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

pub(crate) fn recap_json(r: Recap) -> Value {
    json!({"id": r.id, "du": r.du, "au": r.au, "valide_le": r.valide_le, "validable_le": r.validable_le, "signalement": r.signalement,
        "lignes": r.lignes.into_iter().map(|l| json!({"jour": l.jour, "periode": l.periode, "minutes_manquees": l.minutes_manquees,
            "justifiee": l.justifiee})).collect::<Vec<_>>()})
}

async fn recaps(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Value>> {
    let v = st
        .ent
        .recaps_contrat(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok(Json(json!(v
        .into_iter()
        .map(recap_json)
        .collect::<Vec<_>>())))
}

#[derive(Deserialize)]
struct SemaineBody {
    lundi: NaiveDate,
}

async fn recap_preparer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SemaineBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let r = st
        .ent
        .recap_preparer(s.etablissement_id, s.user_id, &s.role, id, b.lundi)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(r)))
}

async fn recap_valider(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .recap_valider(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn mes_recaps(State(st): State<AppState>, s: EntSession) -> Res<Json<Value>> {
    let v = st
        .ent
        .mes_recaps(s.etablissement_id, s.user_id)
        .await
        .map_err(map_db)?;
    Ok(Json(json!(v
        .into_iter()
        .map(recap_json)
        .collect::<Vec<_>>())))
}

#[derive(Deserialize)]
struct SignalementBody {
    texte: String,
}

async fn signaler(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SignalementBody>,
) -> Res<StatusCode> {
    st.ent
        .mon_recap_signaler(s.etablissement_id, s.user_id, id, &b.texte)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn sans_employeur(State(st): State<AppState>, s: EntSession) -> Res<Json<Value>> {
    let v = st
        .ent
        .apprentis_sans_employeur(s.etablissement_id, s.user_id, &s.role)
        .await
        .map_err(map_db)?;
    Ok(Json(json!(v.into_iter().map(|a| json!({"eleve_id": a.eleve_id, "nom": a.nom, "prenom": a.prenom, "depuis": a.depuis, "maintien_jusqu_au": a.maintien_jusqu_au})).collect::<Vec<_>>())))
}

async fn reclamations(State(st): State<AppState>, s: EntSession) -> Res<Json<Value>> {
    let v = st
        .ent
        .reclamations(s.etablissement_id, s.user_id, &s.role)
        .await
        .map_err(map_db)?;
    Ok(Json(json!(v
        .into_iter()
        .map(|r| json!({"id": r.id, "recue_le": r.recue_le, "origine": r.origine, "objet": r.objet, "traitement": r.traitement, "close_le": r.close_le}))
        .collect::<Vec<_>>())))
}

#[derive(Deserialize)]
struct ReclamationBody {
    recue_le: NaiveDate,
    origine: String,
    objet: String,
}

async fn reclamation_creer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ReclamationBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let id = st
        .ent
        .reclamation_creer(
            s.etablissement_id,
            s.user_id,
            &s.role,
            b.recue_le,
            &b.origine,
            &b.objet,
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

#[derive(Deserialize)]
struct TraitementBody {
    traitement: String,
    close_le: Option<NaiveDate>,
}

async fn reclamation_traiter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<TraitementBody>,
) -> Res<StatusCode> {
    st.ent
        .reclamation_traiter(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &b.traitement,
            b.close_le,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn sifa(State(st): State<AppState>, s: EntSession, Path(annee): Path<i32>) -> Res<Response> {
    let csv = st
        .ent
        .export_sifa(s.etablissement_id, s.user_id, &s.role, annee)
        .await
        .map_err(map_db)?;
    Ok(fichier(
        "text/csv; charset=utf-8",
        format!("sifa-{annee}.csv"),
        csv.into_bytes(),
    ))
}

async fn bpf(State(st): State<AppState>, s: EntSession, Path(annee): Path<i32>) -> Res<Response> {
    let csv = st
        .ent
        .export_bpf(s.etablissement_id, s.user_id, &s.role, annee)
        .await
        .map_err(map_db)?;
    Ok(fichier(
        "text/csv; charset=utf-8",
        format!("bpf-{annee}.csv"),
        csv.into_bytes(),
    ))
}

fn reglage_employeur_json(r: ReglageEmployeur) -> Value {
    json!({"informer_titulaires": r.informer_titulaires, "motif_exclusion": r.motif_exclusion, "heures_distance": r.heures_distance})
}

async fn reglage_employeur(State(st): State<AppState>, s: EntSession) -> Res<Json<Value>> {
    let r = st
        .ent
        .cfa_reglage_employeur(s.etablissement_id, s.user_id, &s.role)
        .await
        .map_err(map_db)?;
    Ok(Json(reglage_employeur_json(r)))
}

#[derive(Deserialize)]
struct ReglageEmployeurBody {
    informer_titulaires: bool,
    motif_exclusion: bool,
    heures_distance: bool,
}

async fn reglage_employeur_ecrire(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ReglageEmployeurBody>,
) -> Res<StatusCode> {
    let r = ReglageEmployeur {
        informer_titulaires: b.informer_titulaires,
        motif_exclusion: b.motif_exclusion,
        heures_distance: b.heures_distance,
    };
    st.ent
        .cfa_reglage_employeur_ecrire(s.etablissement_id, s.user_id, &s.role, r)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct PeriodeBody {
    du: chrono::NaiveDate,
    au: chrono::NaiveDate,
    #[serde(default)]
    motif: Option<String>,
}

async fn fermeture(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<PeriodeBody>,
) -> Res<Json<Value>> {
    let n = st
        .ent
        .cfa_fermeture_signaler(s.etablissement_id, s.user_id, &s.role, b.du, b.au)
        .await
        .map_err(map_db)?;
    Ok(Json(json!({ "contrats": n })))
}

async fn exclusion(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PeriodeBody>,
) -> Res<StatusCode> {
    st.ent
        .cfa_exclusion_signaler(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            b.du,
            b.au,
            b.motif.as_deref(),
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct HeuresBody {
    jour: chrono::NaiveDate,
    minutes: i32,
    preuve: String,
}

async fn heures_distance(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<HeuresBody>,
) -> Res<StatusCode> {
    st.ent
        .cfa_heures_distance_declarer(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            b.jour,
            b.minutes,
            &b.preuve,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn suivi_employeur(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Value>> {
    let v = st
        .ent
        .cfa_suivi_employeur(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok(Json(json!({
        "infos": v.infos.iter().map(info_json).collect::<Vec<_>>(),
        "attestations": v.attestations.iter()
            .map(|a| json!({"id": a.id, "du": a.du, "au": a.au, "texte": a.texte, "recue_le": a.recue_le, "vue": a.vue}))
            .collect::<Vec<_>>(),
        "heures": v.heures.iter()
            .map(|h| json!({"jour": h.jour, "minutes": h.minutes, "preuve": h.preuve}))
            .collect::<Vec<_>>(),
    })))
}

pub(crate) fn info_json(i: &InfoEmployeur) -> Value {
    json!({"nature": i.nature, "du": i.du, "au": i.au, "motif": i.motif})
}

async fn attestation_vue(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .cfa_attestation_vue(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}
