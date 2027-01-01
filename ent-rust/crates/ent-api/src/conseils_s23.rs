//! Routes `/conseils/*` du socle 23 (lots B1 à B4) : planification, préparation, séance, procès-verbal et synthèse des
//! délégués des conseils de classe. L'ancien écran (`/evaluations/conseils`) garde les avis sur les vœux.
//!
//! L'autorité est `ent-db` : droit, puis appartenance au conseil, puis existence. Ces routes ne font que traduire
//! HTTP ↔ service ; les familles et les élèves n'ont aucun droit `conseils.*`, donc 403 partout.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, Duration, Utc};
use ent_types::conseils::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/conseils", get(accueil).post(planifier))
        .route("/conseils/series", post(serie))
        .route("/conseils/series/suite", post(serie_a_la_suite))
        .route("/conseils/series/copie", post(copier_serie))
        .route("/conseils/{id}/convocation", post(convoquer))
        .route("/conseils/mentions", post(creer_mention))
        .route("/conseils/mentions/{id}/archiver", post(archiver_mention))
        .route("/conseils/{id}", get(fiche))
        .route("/conseils/{id}/reporter", post(reporter))
        .route("/conseils/{id}/annuler", post(annuler))
        .route("/conseils/{id}/secretaire", post(secretaire))
        .route("/conseils/{id}/delegation", post(deleguer))
        .route("/conseils/{id}/participants", post(ajouter_participant))
        .route("/conseils/{id}/participants/recalculer", post(recalculer))
        .route("/conseils/{id}/transitions", get(transitions))
        .route("/conseils/{id}/preparation", get(etat_preparation))
        .route("/conseils/{id}/preparation/ouvrir", post(ouvrir_preparation))
        .route("/conseils/{id}/eleves/{eleve}/dossier", get(dossier_eleve))
        .route("/conseils/alertes", get(alertes).put(regler_alertes))
        .route("/conseils/{id}/avis", get(avis).post(deposer_avis))
        .route("/conseils/{id}/avis/retirer", post(retirer_avis))
        .route("/conseils/{id}/marquages", get(a_discuter).post(marquer))
        .route("/conseils/{id}/marquages/retirer", post(demarquer))
        .route("/conseils/{id}/seance/ouvrir", post(ouvrir_seance))
        .route("/conseils/{id}/seance/emargement", post(emarger))
        .route("/conseils/{id}/seance/cloturer", post(cloturer))
        .route("/conseils/{id}/seance/rouvrir", post(rouvrir))
        .route("/conseils/{id}/seance/refermer", post(refermer))
        .route("/conseils/{id}/examens", get(examens).post(arreter))
        .route("/conseils/{id}/examens/en-lot", post(arreter_en_lot))
        .route("/conseils/{id}/delegues-sortis", post(delegues_sortis))
        .route("/conseils/{id}/pv", get(apercu_pv).post(noter_pv))
        .route("/conseils/{id}/pv/valider", post(valider_pv))
        .route("/conseils/{id}/pv/document", get(pv_document))
        .route("/conseils/{id}/synthese-delegues", get(synthese).post(noter_synthese))
        .route("/conseils/{id}/synthese-delegues/valider", post(valider_synthese))
        .route("/conseils/{id}/clore", post(clore))
}

/// Les trois arguments d'identité de tous les services.
macro_rules! svc {
    ($s:ident, $sess:ident, $f:ident $(, $a:expr)*) => {
        $s.ent
            .$f($sess.etablissement_id, $sess.user_id, &$sess.role $(, $a)*)
            .await
            .map_err(map_db)
    };
}

async fn accueil(State(s): State<AppState>, session: EntSession) -> Res<Json<AccueilConseilsDto>> {
    svc!(s, session, conseils_accueil_a, Utc::now()).map(Json)
}

async fn fiche(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<FicheConseilDto>> {
    svc!(s, session, conseil_fiche_a, id, Utc::now()).map(Json)
}

/// Planifie puis convoque d'emblée le président, le secrétaire et les professeurs de la classe.
async fn planifier(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<PlanifierBody>,
) -> Res<Json<ConseilDto>> {
    let debut = s
        .ent
        .cns_instant(session.etablissement_id, b.jour, b.heure)
        .await
        .map_err(map_db)?;
    let saisie = ConseilSaisieDto {
        classe_id: b.classe_id,
        periode_id: b.periode_id,
        serie_id: None,
        debut,
        fin: Some(debut + Duration::minutes(75)),
        salle_id: b.salle_id,
        president_user_id: b.president_user_id,
        secretaire_user_id: b.secretaire_user_id,
    };
    let c = svc!(s, session, planifier_conseil_a, &saisie, Utc::now())?;
    svc!(s, session, calculer_participants_a, c.id, Utc::now())?;
    Ok(Json(c))
}

async fn serie(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<SerieSaisieDto>,
) -> Res<Json<SerieDto>> {
    let serie = svc!(s, session, creer_serie_a, &b, Utc::now())?;
    for c in &serie.conseils {
        svc!(s, session, calculer_participants_a, c.id, Utc::now())?;
    }
    Ok(Json(serie))
}

async fn copier_serie(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<CopieSerieDto>,
) -> Res<Json<CopieSerieResultatDto>> {
    let (serie, classes_absentes) = svc!(s, session, copier_serie_a, &b, Utc::now())?;
    for c in &serie.conseils {
        svc!(s, session, calculer_participants_a, c.id, Utc::now())?;
    }
    Ok(Json(CopieSerieResultatDto {
        planifies: serie.conseils.len() as u32,
        classes_absentes,
    }))
}

/// Une série dont les conseils se suivent : heures locales de l'établissement, professeurs convoqués d'office.
async fn serie_a_la_suite(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<SerieLocaleBody>,
) -> Res<Json<SerieDto>> {
    if !(15..=240).contains(&b.intervalle_minutes) || b.classes.is_empty() || b.classes.len() > 40 {
        return Err((StatusCode::BAD_REQUEST, "de 1 à 40 classes, de 15 à 240 minutes entre deux conseils".into()));
    }
    let premier = s
        .ent
        .cns_instant(session.etablissement_id, b.jour, b.heure)
        .await
        .map_err(map_db)?;
    let pas = Duration::minutes(i64::from(b.intervalle_minutes));
    let classes = b
        .classes
        .iter()
        .enumerate()
        .map(|(i, classe_id)| {
            let debut = premier + pas * i as i32;
            ClasseDeSerieDto { classe_id: *classe_id, debut, fin: Some(debut + pas), salle_id: b.salle_id }
        })
        .collect();
    let saisie = SerieSaisieDto {
        periode_id: b.periode_id,
        niveau_id: None,
        libelle: b.libelle,
        president_user_id: b.president_user_id,
        classes,
    };
    let serie = svc!(s, session, creer_serie_a, &saisie, Utc::now())?;
    for c in &serie.conseils {
        svc!(s, session, calculer_participants_a, c.id, Utc::now())?;
    }
    Ok(Json(serie))
}

async fn convoquer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ConvocationDto>> {
    let personnes = svc!(s, session, convoquer_conseil_a, id)?;
    Ok(Json(ConvocationDto { personnes }))
}

async fn alertes(State(s): State<AppState>, session: EntSession) -> Res<Json<ReglageAlertesDto>> {
    Ok(Json(svc!(s, session, cns_reglage_alertes_a)?))
}

async fn regler_alertes(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<ReglageAlertesDto>,
) -> Res<Json<ReglageAlertesDto>> {
    Ok(Json(svc!(s, session, cns_regler_alertes_a, &b)?))
}

async fn dossier_eleve(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, eleve)): Path<(Uuid, Uuid)>,
) -> Res<([(axum::http::HeaderName, &'static str); 1], Json<DossierEleveDto>)> {
    let d = svc!(s, session, conseil_dossier_eleve_a, id, eleve, Utc::now())?;
    Ok(([(axum::http::header::CACHE_CONTROL, "no-store")], Json(d)))
}

async fn creer_mention(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<MentionTypeSaisieDto>,
) -> Res<Json<MentionTypeDto>> {
    svc!(s, session, creer_mention_type_a, &b, Utc::now()).map(Json)
}

async fn archiver_mention(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    svc!(s, session, archiver_mention_type_a, id, Utc::now())?;
    Ok(StatusCode::NO_CONTENT)
}

async fn reporter(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ReporterBody>,
) -> Res<Json<ConseilDto>> {
    let debut = s
        .ent
        .cns_instant(session.etablissement_id, b.jour, b.heure)
        .await
        .map_err(map_db)?;
    let report = ConseilReportDto {
        debut,
        fin: Some(debut + Duration::minutes(75)),
        salle_id: b.salle_id,
        motif: b.motif,
    };
    svc!(s, session, reporter_conseil_a, id, &report, Utc::now()).map(Json)
}

async fn annuler(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MotifDto>,
) -> Res<Json<ConseilDto>> {
    svc!(s, session, annuler_conseil_a, id, &b, Utc::now()).map(Json)
}

#[derive(Deserialize)]
struct SecretaireBody {
    #[serde(default)]
    secretaire_user_id: Option<Uuid>,
}

async fn secretaire(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SecretaireBody>,
) -> Res<Json<ConseilDto>> {
    svc!(s, session, definir_secretaire_a, id, b.secretaire_user_id, Utc::now()).map(Json)
}

/// Délégation de la présidence : à partir de maintenant, jusqu'au lendemain du conseil.
async fn deleguer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DelegationBody>,
) -> Res<StatusCode> {
    let now = Utc::now();
    let debut: DateTime<Utc> = svc!(s, session, conseil_fiche_a, id, now)?.conseil.debut;
    let saisie = DelegationSaisieDto {
        conseil_id: Some(id),
        serie_id: None,
        delegue_user_id: b.delegue_user_id,
        du: now,
        au: debut.max(now) + Duration::days(1),
        motif: b.motif,
    };
    svc!(s, session, deleguer_presidence_a, &saisie, now)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn ajouter_participant(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ParticipantSaisieDto>,
) -> Res<Json<Vec<ParticipantDto>>> {
    svc!(s, session, ajouter_participant_a, id, &b, Utc::now()).map(Json)
}

async fn recalculer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ParticipantDto>>> {
    svc!(s, session, calculer_participants_a, id, Utc::now()).map(Json)
}

async fn transitions(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<TransitionDto>>> {
    svc!(s, session, transitions_conseil_a, id).map(Json)
}

async fn etat_preparation(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<EtatPreparationDto>> {
    svc!(s, session, etat_preparation_a, id, Utc::now()).map(Json)
}

async fn ouvrir_preparation(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    // La liste des professeurs est mise à jour à l'ouverture (rejouable, sans rien retirer), pour que personne ne
    // soit oublié. Celui qui ouvre sans avoir le droit de convoquer garde la liste existante.
    match s.ent.calculer_participants_a(session.etablissement_id, session.user_id, &session.role, id, Utc::now()).await {
        Ok(_) | Err(ent_db::EntDbError::Forbidden) => {}
        // Conseil qui n'est plus modifiable : l'ouverture dira elle-même pourquoi elle est refusée.
        Err(e) => tracing::debug!(erreur = %e, "participants non recalculés"),
    }
    svc!(s, session, ouvrir_preparation_a, id, Utc::now())?;
    Ok(StatusCode::NO_CONTENT)
}

async fn avis(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<AvisDto>>> {
    svc!(s, session, lister_avis_a, id, None, Utc::now()).map(Json)
}

async fn deposer_avis(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AvisSaisieDto>,
) -> Res<Json<AvisDto>> {
    svc!(s, session, deposer_avis_a, id, &b, Utc::now()).map(Json)
}

#[derive(Deserialize)]
struct RetraitAvis {
    eleve_id: Uuid,
    nature: String,
}

async fn retirer_avis(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(q): Json<RetraitAvis>,
) -> Res<StatusCode> {
    svc!(s, session, retirer_avis_a, id, q.eleve_id, &q.nature, Utc::now())?;
    Ok(StatusCode::NO_CONTENT)
}

async fn a_discuter(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<EleveADiscuterDto>>> {
    svc!(s, session, lister_a_discuter_a, id, Utc::now()).map(Json)
}

async fn marquer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MarquageSaisieDto>,
) -> Res<StatusCode> {
    svc!(s, session, marquer_eleve_a, id, &b, Utc::now())?;
    Ok(StatusCode::NO_CONTENT)
}

async fn demarquer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MarquageSaisieDto>,
) -> Res<StatusCode> {
    svc!(s, session, demarquer_eleve_a, id, &b, Utc::now())?;
    Ok(StatusCode::NO_CONTENT)
}

async fn ouvrir_seance(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    svc!(s, session, ouvrir_seance_a, id, Utc::now())?;
    Ok(StatusCode::NO_CONTENT)
}

async fn emarger(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<EmargementDto>,
) -> Res<StatusCode> {
    svc!(s, session, emarger_a, id, &b, Utc::now())?;
    Ok(StatusCode::NO_CONTENT)
}

async fn cloturer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    svc!(s, session, cloturer_seance_a, id, Utc::now())?;
    Ok(StatusCode::NO_CONTENT)
}

async fn examens(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ExamenDto>>> {
    svc!(s, session, lister_examens_a, id, Utc::now()).map(Json)
}

async fn arreter(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ArretExamenDto>,
) -> Res<Json<ExamenDto>> {
    svc!(s, session, arreter_examen_a, id, &b, Utc::now()).map(Json)
}

async fn arreter_en_lot(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ArretEnLotDto>,
) -> Res<Json<usize>> {
    svc!(s, session, arreter_en_lot_a, id, &b, Utc::now()).map(Json)
}

async fn rouvrir(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ReouvertureDto>,
) -> Res<StatusCode> {
    svc!(s, session, rouvrir_conseil_a, id, &b, Utc::now())?;
    Ok(StatusCode::NO_CONTENT)
}

async fn refermer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    svc!(s, session, refermer_conseil_a, id, Utc::now())?;
    Ok(StatusCode::NO_CONTENT)
}

async fn delegues_sortis(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DeleguesSortisDto>,
) -> Res<StatusCode> {
    svc!(s, session, delegues_sortis_a, id, &b, Utc::now())?;
    Ok(StatusCode::NO_CONTENT)
}

async fn apercu_pv(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<PvApercuDto>> {
    svc!(s, session, apercu_pv_a, id, Utc::now()).map(Json)
}

async fn noter_pv(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PvSaisieDto>,
) -> Res<Json<PvDto>> {
    svc!(s, session, noter_pv_a, id, &b, Utc::now()).map(Json)
}

#[derive(Deserialize)]
struct VersionVue {
    version: i32,
}

async fn valider_pv(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<VersionVue>,
) -> Res<Json<PvDto>> {
    svc!(s, session, valider_pv_a, id, b.version, Utc::now()).map(Json)
}

async fn pv_document(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<impl axum::response::IntoResponse> {
    let m = crate::moteur_documents::MoteurDocuments::depuis_env();
    let a = ent_db::Acteur {
        etablissement_id: session.etablissement_id,
        user_id: session.user_id,
        role: &session.role,
    };
    let pdf = s
        .ent
        .pv_document_pdf_a(&a, id, &m.moteur())
        .await
        .map_err(map_db)?;
    Ok((
        [
            (axum::http::header::CONTENT_TYPE, "application/pdf"),
            (
                axum::http::header::CONTENT_DISPOSITION,
                "attachment; filename=\"proces-verbal.pdf\"",
            ),
            (axum::http::header::CACHE_CONTROL, "no-store"),
        ],
        pdf,
    ))
}

async fn clore(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<serde_json::Value>> {
    svc!(s, session, clore_conseil_a, id, Utc::now()).map(|()| Json(serde_json::json!({ "ok": true })))
}

async fn synthese(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<SyntheseDelegueDto>> {
    svc!(s, session, lire_synthese_delegues_a, id, Utc::now()).map(Json)
}

async fn noter_synthese(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SyntheseDelegueSaisieDto>,
) -> Res<Json<SyntheseDelegueDto>> {
    svc!(s, session, noter_synthese_delegues_a, id, &b, Utc::now()).map(Json)
}

#[derive(Deserialize)]
struct ModifieVu {
    modifie_le: DateTime<Utc>,
}

async fn valider_synthese(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ModifieVu>,
) -> Res<Json<SyntheseDelegueDto>> {
    svc!(s, session, valider_synthese_delegues_a, id, b.modifie_le, Utc::now()).map(Json)
}
