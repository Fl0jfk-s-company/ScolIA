//! Socle 27, L26 : routes **Fin de conservation** (RGP-230 à RGP-234, RGP-261 à RGP-288), **versement aux archives** (RGP-276 à
//! RGP-282) et **réquisitions** (RGP-293). Les droits et les règles sont dans le service ; la suppression demande deux personnes,
//! un visa lorsqu'il est exigé, puis le mot de passe ou la passkey de celle qui la lance.

use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{header, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use ent_db::conservation_ecrans::FichierRecu;
use ent_types::conservation::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub(crate) fn routes(up: &ent_db::upload::PolitiqueFichiers) -> Router<AppState> {
    let piece =
        || DefaultBodyLimit::max(up.limite_corps_base64(ent_db::upload::UsageFichier::Document));
    Router::new()
        .route("/rgpd/conservation", get(page))
        .route("/rgpd/conservation/mise-a-jour", post(mettre_a_jour))
        .route("/rgpd/conservation/gels", get(gels).post(geler))
        .route("/rgpd/conservation/intermediaire", get(intermediaire))
        .route("/rgpd/conservation/intermediaire/retour", post(rendre))
        .route("/rgpd/conservation/gels/{id}/levee", post(lever))
        .route("/rgpd/conservation/gels/{id}/revue", post(revoir))
        .route("/rgpd/conservation/lots", get(lots).post(proposer))
        .route("/rgpd/conservation/lots/{id}", get(lot))
        .route(
            "/rgpd/conservation/lots/{id}/echantillon",
            post(echantillon),
        )
        .route("/rgpd/conservation/lots/{id}/retrait", post(retirer))
        .route("/rgpd/conservation/lots/{id}/tri", post(trier))
        .route("/rgpd/conservation/lots/{id}/validation", post(valider))
        .route(
            "/rgpd/conservation/lots/{id}/visa",
            post(viser).layer(piece()),
        )
        .route("/rgpd/conservation/lots/{id}/annulation", post(annuler))
        .route("/rgpd/conservation/lots/{id}/execution", post(executer))
        .route(
            "/rgpd/conservation/lots/{id}/bordereau.pdf",
            get(bordereau_pdf),
        )
        .route(
            "/rgpd/conservation/lots/{id}/bordereau.csv",
            get(bordereau_csv),
        )
        .route(
            "/rgpd/conservation/lots/{id}/certificat.pdf",
            get(certificat),
        )
        .route("/rgpd/archives", get(archives).post(preparer))
        .route("/rgpd/archives/{id}/paquet.zip", get(paquet))
        .route("/rgpd/archives/{id}/bordereau.pdf", get(versement_pdf))
        .route("/rgpd/archives/{id}/transmission", post(transmettre))
        .route("/rgpd/archives/{id}/accuse", post(accuser).layer(piece()))
        .route("/rgpd/archives/{id}/annulation", post(annuler_versement))
        .route(
            "/rgpd/requisitions",
            get(requisitions).post(requerir).layer(piece()),
        )
        .route("/rgpd/requisitions/{id}/remises", post(remettre))
        .route("/rgpd/requisitions/{id}/cloture", post(clore))
}

fn recu(p: PieceJointeReq) -> Res<FichierRecu> {
    Ok(FichierRecu {
        nom: p.nom,
        contenu: base64::engine::general_purpose::STANDARD
            .decode(p.contenu_base64.trim())
            .map_err(|_| {
                (
                    StatusCode::BAD_REQUEST,
                    "pièce jointe illisible".to_string(),
                )
            })?,
    })
}

fn fichier(octets: Vec<u8>, mime: &'static str, nom: String) -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, mime.to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{nom}\""),
            ),
            (header::CACHE_CONTROL, "private, no-store".to_string()),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_string()),
        ],
        octets,
    )
}

async fn confirmer(s: &AppState, se: &EntSession, b: &ConfirmationReq) -> Res<()> {
    s.ent
        .verifier_mot_de_passe_actuel(se.etablissement_id, se.user_id, &b.confirmation)
        .await
        .map_err(map_db)
}

async fn page(State(s): State<AppState>, se: EntSession) -> Res<Json<ConservationDto>> {
    Ok(Json(
        s.ent
            .conservation_page(se.etablissement_id, se.user_id, &se.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn mettre_a_jour(State(s): State<AppState>, se: EntSession) -> Res<Json<ConservationDto>> {
    Ok(Json(
        s.ent
            .conservation_mettre_a_jour(se.etablissement_id, se.user_id, &se.role)
            .await
            .map_err(map_db)?,
    ))
}

// ───────────────────────────── Gels ─────────────────────────────

async fn lire_gels(s: &AppState, se: &EntSession) -> Res<Json<Vec<GelDto>>> {
    Ok(Json(
        s.ent
            .conservation_gels_page(se.etablissement_id, se.user_id, &se.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn intermediaire(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<IntermediaireDto>>> {
    Ok(Json(
        s.ent
            .conservation_intermediaire_page(se.etablissement_id, se.user_id, &se.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn rendre(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<RendreReq>,
) -> Res<StatusCode> {
    s.ent
        .conservation_rendre_a_utilite_courante(
            se.etablissement_id,
            se.user_id,
            &se.role,
            &b.categorie,
            &b.objet_type,
            b.objet_id,
            &b.motif,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn gels(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<GelDto>>> {
    lire_gels(&s, &se).await
}

async fn geler(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<PoserGelReq>,
) -> Res<Json<Vec<GelDto>>> {
    s.ent
        .conservation_geler_eleve(se.etablissement_id, se.user_id, &se.role, b)
        .await
        .map_err(map_db)?;
    lire_gels(&s, &se).await
}

async fn lever(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ConservationMotifReq>,
) -> Res<Json<Vec<GelDto>>> {
    s.ent
        .conservation_lever_gel(se.etablissement_id, se.user_id, &se.role, id, &b.motif)
        .await
        .map_err(map_db)?;
    lire_gels(&s, &se).await
}

async fn revoir(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RevueGelReq>,
) -> Res<Json<Vec<GelDto>>> {
    s.ent
        .conservation_prolonger_revue(se.etablissement_id, se.user_id, &se.role, id, b.revue_le)
        .await
        .map_err(map_db)?;
    lire_gels(&s, &se).await
}

// ───────────────────────────── Lots ─────────────────────────────

async fn lire_lot(s: &AppState, se: &EntSession, id: Uuid) -> Res<Json<LotDto>> {
    Ok(Json(
        s.ent
            .conservation_lot_page(se.etablissement_id, se.user_id, &se.role, id)
            .await
            .map_err(map_db)?,
    ))
}

async fn lots(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<LotDto>>> {
    Ok(Json(
        s.ent
            .conservation_lots_page(se.etablissement_id, se.user_id, &se.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn proposer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ProposerLotReq>,
) -> Res<(StatusCode, Json<LotDto>)> {
    let l = s
        .ent
        .conservation_preparer_lot(
            se.etablissement_id,
            se.user_id,
            &se.role,
            b.categorie.trim(),
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(l)))
}

async fn lot(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<Json<LotDto>> {
    lire_lot(&s, &se, id).await
}

async fn echantillon(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<LotEchantillonDto>> {
    Ok(Json(
        s.ent
            .conservation_echantillon_page(se.etablissement_id, se.user_id, &se.role, id)
            .await
            .map_err(map_db)?,
    ))
}

async fn retirer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RetirerDuLotReq>,
) -> Res<Json<LotDto>> {
    s.ent
        .conservation_retirer_du_lot(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            &b.objet_type,
            b.objet_id,
            &b.motif,
        )
        .await
        .map_err(map_db)?;
    lire_lot(&s, &se, id).await
}

async fn trier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<TriArchivesReq>,
) -> Res<Json<LotDto>> {
    s.ent
        .conservation_trier_lot(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map_err(map_db)?;
    lire_lot(&s, &se, id).await
}

async fn valider(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ConfirmationReq>,
) -> Res<Json<LotDto>> {
    confirmer(&s, &se, &b).await?;
    s.ent
        .conservation_valider_lot(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map_err(map_db)?;
    lire_lot(&s, &se, id).await
}

async fn viser(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(mut b): Json<VisaReq>,
) -> Res<Json<LotDto>> {
    let piece = recu(std::mem::take(&mut b.piece))?;
    s.ent
        .conservation_viser_lot(se.etablissement_id, se.user_id, &se.role, id, &b, piece)
        .await
        .map_err(map_db)?;
    lire_lot(&s, &se, id).await
}

async fn annuler(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ConservationMotifReq>,
) -> Res<Json<LotDto>> {
    s.ent
        .conservation_annuler_lot(se.etablissement_id, se.user_id, &se.role, id, &b.motif)
        .await
        .map_err(map_db)?;
    lire_lot(&s, &se, id).await
}

/// Irréversible : preuve d'identité, puis exécution.
async fn executer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ConfirmationReq>,
) -> Res<Json<LotDto>> {
    confirmer(&s, &se, &b).await?;
    s.ent
        .conservation_lancer_execution(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map_err(map_db)?;
    lire_lot(&s, &se, id).await
}

/// Repère court d'une relecture dans un nom de fichier.
fn repere(id: Uuid) -> String {
    id.simple().to_string()[..8].to_uppercase()
}

async fn bordereau_pdf(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<impl IntoResponse> {
    let o = s
        .ent
        .conservation_bordereau_pdf(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map_err(map_db)?;
    Ok(fichier(
        o,
        "application/pdf",
        format!("bordereau-elimination-{}.pdf", repere(id)),
    ))
}

async fn bordereau_csv(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<impl IntoResponse> {
    let l = s
        .ent
        .conservation_bordereau_lignes(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map_err(map_db)?;
    Ok(fichier(
        ent_db::conservation_archives::csv_deux_colonnes(&l).into_bytes(),
        "text/csv; charset=utf-8",
        format!("bordereau-elimination-{}.csv", repere(id)),
    ))
}

async fn certificat(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<impl IntoResponse> {
    let o = s
        .ent
        .conservation_certificat_pdf(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map_err(map_db)?;
    Ok(fichier(
        o,
        "application/pdf",
        format!("certificat-destruction-{}.pdf", repere(id)),
    ))
}

// ───────────────────────────── Archives ─────────────────────────────

async fn archives(State(s): State<AppState>, se: EntSession) -> Res<Json<ArchivesDto>> {
    Ok(Json(
        s.ent
            .archives_page(se.etablissement_id, se.user_id, &se.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn preparer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<PreparerVersementReq>,
) -> Res<(StatusCode, Json<VersementDto>)> {
    let v = s
        .ent
        .archives_preparer(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(v)))
}

async fn paquet(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<impl IntoResponse> {
    let o = s
        .ent
        .archives_paquet(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map_err(map_db)?;
    Ok(fichier(o, "application/zip", format!("versement-{id}.zip")))
}

async fn versement_pdf(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<impl IntoResponse> {
    let o = s
        .ent
        .archives_bordereau_pdf(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map_err(map_db)?;
    Ok(fichier(
        o,
        "application/pdf",
        format!("bordereau-versement-{id}.pdf"),
    ))
}

async fn transmettre(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<TransmettreVersementReq>,
) -> Res<Json<VersementDto>> {
    Ok(Json(
        s.ent
            .archives_transmettre(se.etablissement_id, se.user_id, &se.role, id, b.le)
            .await
            .map_err(map_db)?,
    ))
}

async fn accuser(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AccuserVersementReq>,
) -> Res<Json<VersementDto>> {
    let piece = b.piece.map(recu).transpose()?;
    Ok(Json(
        s.ent
            .archives_accuser(
                se.etablissement_id,
                se.user_id,
                &se.role,
                id,
                &b.reference,
                b.le,
                piece,
            )
            .await
            .map_err(map_db)?,
    ))
}

async fn annuler_versement(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ConservationMotifReq>,
) -> Res<Json<VersementDto>> {
    Ok(Json(
        s.ent
            .archives_annuler(se.etablissement_id, se.user_id, &se.role, id, &b.motif)
            .await
            .map_err(map_db)?,
    ))
}

// ───────────────────────────── Réquisitions ─────────────────────────────

async fn lire_requisitions(s: &AppState, se: &EntSession) -> Res<Json<Vec<RequisitionDto>>> {
    Ok(Json(
        s.ent
            .requisitions_page(se.etablissement_id, se.user_id, &se.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn requisitions(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<RequisitionDto>>> {
    lire_requisitions(&s, &se).await
}

async fn requerir(
    State(s): State<AppState>,
    se: EntSession,
    Json(mut b): Json<RequisitionReq>,
) -> Res<Json<Vec<RequisitionDto>>> {
    let piece = recu(std::mem::take(&mut b.piece))?;
    s.ent
        .requisition_enregistrer(se.etablissement_id, se.user_id, &se.role, b, piece)
        .await
        .map_err(map_db)?;
    lire_requisitions(&s, &se).await
}

async fn remettre(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RemiseRequisitionReq>,
) -> Res<Json<Vec<RequisitionDto>>> {
    s.ent
        .conservation_tracer_remise_requisition(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            &b.nature,
            &b.description,
            None,
        )
        .await
        .map_err(map_db)?;
    lire_requisitions(&s, &se).await
}

async fn clore(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ConservationMotifReq>,
) -> Res<Json<Vec<RequisitionDto>>> {
    s.ent
        .conservation_clore_requisition(se.etablissement_id, se.user_id, &se.role, id, &b.motif)
        .await
        .map_err(map_db)?;
    lire_requisitions(&s, &se).await
}
