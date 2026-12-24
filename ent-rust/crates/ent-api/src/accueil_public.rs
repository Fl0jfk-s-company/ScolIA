//! Rendez-vous d'inscription et portes ouvertes.
//!
//! **Routes publiques** (sans session) : lecture des créneaux libres (aucune donnée personnelle), inscription aux
//! portes ouvertes, gestion par lien secret (le jeton voyage dans le corps, jamais dans l'adresse). La réservation
//! d'un rendez-vous exige une adresse vérifiée (en-tête `X-Preinscription`). Établissement imposé par l'adresse
//! (D-012) ; débit borné dans `anti_abus.rs`. L'autorité est `ent-db`.

use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use ent_types::accueil_public::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::inscriptions::{map, ENTETE_JETON};
use crate::tenant::{mode_tenant, ModeTenant, TenantHote};
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        // Public.
        .route("/rdv-inscription/directions", get(directions_publiques))
        .route(
            "/rdv-inscription/directions/{code}/creneaux",
            get(creneaux_libres),
        )
        .route("/rdv-inscription/lien/consulter", post(rdv_lien))
        .route("/rdv-inscription/lien/annuler", post(rdv_annuler))
        .route("/rdv-inscription/lien/deplacer", post(rdv_deplacer))
        .route("/rdv-inscription/lien/reconfirmer", post(rdv_reconfirmer))
        .route("/preinscription/rendez-vous", get(espace).post(reserver))
        .route("/portes-ouvertes", get(po_publique))
        .route("/portes-ouvertes/inscriptions", post(po_inscrire))
        .route("/portes-ouvertes/lien/consulter", post(po_lien))
        .route("/portes-ouvertes/lien/annuler", post(po_annuler))
        .route("/portes-ouvertes/lien/changer", post(po_changer))
        .route("/portes-ouvertes/lien/avis", post(po_avis))
        // Équipe : rendez-vous.
        .route(
            "/rdv-inscription/gestion/directions",
            get(directions).put(regler_direction),
        )
        .route(
            "/rdv-inscription/gestion/directions/{id}/creneaux",
            get(creneaux).post(generer),
        )
        .route(
            "/rdv-inscription/gestion/creneaux/{id}/fermer",
            post(fermer),
        )
        .route(
            "/rdv-inscription/gestion/creneaux/{id}/rouvrir",
            post(rouvrir),
        )
        .route("/rdv-inscription/gestion/rendez-vous", get(liste))
        .route("/rdv-inscription/gestion/rendez-vous/{id}", post(agir))
        // Équipe : portes ouvertes.
        .route(
            "/portes-ouvertes/gestion/editions",
            get(editions).post(creer_edition),
        )
        .route(
            "/portes-ouvertes/gestion/editions/{id}",
            put(modifier_edition),
        )
        .route(
            "/portes-ouvertes/gestion/editions/{id}/statut",
            post(statut_edition),
        )
        .route(
            "/portes-ouvertes/gestion/editions/{id}/creneaux",
            post(grille),
        )
        .route(
            "/portes-ouvertes/gestion/editions/{id}/planning",
            get(planning),
        )
        .route(
            "/portes-ouvertes/gestion/editions/{id}/planning.pdf",
            get(planning_pdf),
        )
        .route(
            "/portes-ouvertes/gestion/editions/{id}/export.csv",
            get(export),
        )
        .route(
            "/portes-ouvertes/gestion/editions/{id}/avis",
            post(demander_avis),
        )
        .route(
            "/portes-ouvertes/gestion/editions/{id}/reconduire",
            post(reconduire),
        )
        .route(
            "/portes-ouvertes/gestion/creneaux/{id}",
            delete(supprimer_creneau),
        )
        .route(
            "/portes-ouvertes/gestion/creneaux/{id}/equipe",
            post(affecter),
        )
        .route(
            "/portes-ouvertes/gestion/equipe/{id}",
            delete(retirer_equipe),
        )
        .route("/portes-ouvertes/gestion/visites", post(ajouter_accueil))
        .route(
            "/portes-ouvertes/gestion/visites/{id}",
            put(modifier_visite),
        )
        .route(
            "/portes-ouvertes/gestion/visites/{id}/{action}",
            post(agir_visite),
        )
}

fn accuse(message: &str) -> Json<AccuseDto> {
    Json(AccuseDto {
        message: message.into(),
    })
}

#[derive(Deserialize)]
struct EtabQuery {
    #[serde(default)]
    etablissement_id: Option<Uuid>,
}

/// Établissement d'un lien secret : celui de l'adresse ; à défaut (mode souple), celui du lien.
async fn etab_lien(s: &AppState, t: &TenantHote, jeton: &str) -> Res<Uuid> {
    if let Some(e) = t.etablissement_id {
        return Ok(e);
    }
    let inconnu = || (StatusCode::NOT_FOUND, "lien inconnu ou expiré".to_string());
    if mode_tenant() == ModeTenant::Strict {
        return Err(inconnu());
    }
    s.ent
        .etablissement_du_lien_public(jeton)
        .await
        .map_err(map)?
        .ok_or_else(inconnu)
}

fn jeton_famille(h: &HeaderMap) -> Res<String> {
    h.get(ENTETE_JETON)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 256)
        .map(str::to_string)
        .ok_or((
            StatusCode::UNAUTHORIZED,
            "vérifiez d'abord votre adresse e-mail".into(),
        ))
}

async fn etab_famille(s: &AppState, t: &TenantHote, j: &str) -> Res<Uuid> {
    if let Some(e) = t.etablissement_id {
        return Ok(e);
    }
    let refus = || {
        (
            StatusCode::UNAUTHORIZED,
            "vérifiez d'abord votre adresse e-mail".to_string(),
        )
    };
    if mode_tenant() == ModeTenant::Strict {
        return Err(refus());
    }
    s.ent
        .etablissement_du_jeton_preinscription(j)
        .await
        .map_err(map)?
        .ok_or_else(refus)
}

// -- Public --------------------------------------------------------------------

async fn directions_publiques(
    State(s): State<AppState>,
    t: TenantHote,
    Query(q): Query<EtabQuery>,
) -> Res<Json<Vec<RdvDirectionPubliqueDto>>> {
    let e = t.etablissement_effectif(q.etablissement_id)?;
    Ok(Json(
        s.ent.rdv_insc_directions_publiques(e).await.map_err(map)?,
    ))
}

async fn creneaux_libres(
    State(s): State<AppState>,
    t: TenantHote,
    Path(code): Path<String>,
    Query(q): Query<EtabQuery>,
) -> Res<Json<Vec<RdvCreneauDto>>> {
    let e = t.etablissement_effectif(q.etablissement_id)?;
    Ok(Json(
        s.ent
            .rdv_insc_creneaux_libres(e, &code)
            .await
            .map_err(map)?,
    ))
}

async fn espace(State(s): State<AppState>, t: TenantHote, h: HeaderMap) -> Res<Json<RdvEspaceDto>> {
    let j = jeton_famille(&h)?;
    let e = etab_famille(&s, &t, &j).await?;
    Ok(Json(s.ent.rdv_insc_espace(e, &j).await.map_err(map)?))
}

async fn reserver(
    State(s): State<AppState>,
    t: TenantHote,
    h: HeaderMap,
    corps: Result<Json<RdvReserverBody>, JsonRejection>,
) -> Res<Json<AccuseDto>> {
    let j = jeton_famille(&h)?;
    let e = etab_famille(&s, &t, &j).await?;
    let Ok(Json(b)) = corps else {
        // Le jeton d'abord : sans session valable, rien sur la forme attendue.
        s.ent.rdv_insc_espace(e, &j).await.map_err(map)?;
        return Err((
            StatusCode::BAD_REQUEST,
            "demande de rendez-vous illisible".into(),
        ));
    };
    s.ent.reserver_rdv_insc(e, &j, &b).await.map_err(map)?;
    Ok(accuse(
        "Rendez-vous confirmé. Un courriel vient de vous être envoyé.",
    ))
}

async fn rdv_lien(
    State(s): State<AppState>,
    t: TenantHote,
    Json(b): Json<JetonLienBody>,
) -> Res<Json<RdvFamilleDto>> {
    let e = etab_lien(&s, &t, &b.jeton).await?;
    Ok(Json(
        s.ent.rdv_insc_par_lien(e, &b.jeton).await.map_err(map)?,
    ))
}

async fn rdv_annuler(
    State(s): State<AppState>,
    t: TenantHote,
    Json(b): Json<JetonLienBody>,
) -> Res<Json<AccuseDto>> {
    let e = etab_lien(&s, &t, &b.jeton).await?;
    s.ent
        .annuler_rdv_insc_par_lien(e, &b.jeton)
        .await
        .map_err(map)?;
    Ok(accuse("Votre rendez-vous est annulé."))
}

async fn rdv_deplacer(
    State(s): State<AppState>,
    t: TenantHote,
    Json(b): Json<RdvDeplacerLienBody>,
) -> Res<Json<AccuseDto>> {
    let e = etab_lien(&s, &t, &b.jeton).await?;
    s.ent
        .deplacer_rdv_insc_par_lien(e, &b.jeton, b.creneau_id)
        .await
        .map_err(map)?;
    Ok(accuse("Votre rendez-vous est déplacé."))
}

async fn rdv_reconfirmer(
    State(s): State<AppState>,
    t: TenantHote,
    Json(b): Json<JetonLienBody>,
) -> Res<Json<AccuseDto>> {
    let e = etab_lien(&s, &t, &b.jeton).await?;
    s.ent
        .reconfirmer_rdv_insc_par_lien(e, &b.jeton)
        .await
        .map_err(map)?;
    Ok(accuse("Merci, votre venue est confirmée."))
}

async fn po_publique(
    State(s): State<AppState>,
    t: TenantHote,
    Query(q): Query<EtabQuery>,
) -> Res<Json<Option<PoPubliqueDto>>> {
    let e = t.etablissement_effectif(q.etablissement_id)?;
    Ok(Json(s.ent.po_publique(e).await.map_err(map)?))
}

async fn po_inscrire(
    State(s): State<AppState>,
    t: TenantHote,
    Query(q): Query<EtabQuery>,
    Json(b): Json<PoInscriptionBody>,
) -> Res<(StatusCode, Json<AccuseDto>)> {
    let e = t.etablissement_effectif(q.etablissement_id)?;
    s.ent.inscrire_po(e, &b).await.map_err(map)?;
    Ok((
        StatusCode::ACCEPTED,
        accuse("Merci. La confirmation vous est envoyée par courriel."),
    ))
}

async fn po_lien(
    State(s): State<AppState>,
    t: TenantHote,
    Json(b): Json<JetonLienBody>,
) -> Res<Json<PoMaVisiteDto>> {
    let e = etab_lien(&s, &t, &b.jeton).await?;
    Ok(Json(s.ent.po_par_lien(e, &b.jeton).await.map_err(map)?))
}

async fn po_annuler(
    State(s): State<AppState>,
    t: TenantHote,
    Json(b): Json<JetonLienBody>,
) -> Res<Json<AccuseDto>> {
    let e = etab_lien(&s, &t, &b.jeton).await?;
    s.ent.annuler_po_par_lien(e, &b.jeton).await.map_err(map)?;
    Ok(accuse("Votre inscription est annulée."))
}

async fn po_changer(
    State(s): State<AppState>,
    t: TenantHote,
    Json(b): Json<PoChangerBody>,
) -> Res<Json<AccuseDto>> {
    let e = etab_lien(&s, &t, &b.jeton).await?;
    s.ent
        .changer_po_par_lien(e, &b.jeton, b.creneau_id)
        .await
        .map_err(map)?;
    Ok(accuse("Votre créneau est changé."))
}

async fn po_avis(
    State(s): State<AppState>,
    t: TenantHote,
    Json(b): Json<PoAvisBody>,
) -> Res<Json<AccuseDto>> {
    let e = etab_lien(&s, &t, &b.jeton).await?;
    s.ent.donner_avis_po(e, &b).await.map_err(map)?;
    Ok(accuse("Merci pour votre avis."))
}

// -- Équipe --------------------------------------------------------------------

macro_rules! acteur {
    ($s:ident) => {
        ($s.etablissement_id, $s.user_id, $s.role.as_str())
    };
}

async fn directions(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<RdvDirectionDto>>> {
    let (e, u, r) = acteur!(se);
    Ok(Json(
        s.ent
            .rdv_insc_directions_for_actor(e, u, r)
            .await
            .map_err(map)?,
    ))
}

async fn regler_direction(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<RdvDirectionBody>,
) -> Res<Json<RdvDirectionDto>> {
    let (e, u, r) = acteur!(se);
    Ok(Json(
        s.ent
            .regler_rdv_insc_direction_for_actor(e, u, r, &b)
            .await
            .map_err(map)?,
    ))
}

async fn generer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RdvGenererBody>,
) -> Res<Json<AccuseDto>> {
    let (e, u, r) = acteur!(se);
    let n = s
        .ent
        .generer_rdv_insc_creneaux_for_actor(e, u, r, id, &b)
        .await
        .map_err(map)?;
    Ok(accuse(&format!("{n} créneau(x) ajouté(s).")))
}

async fn creneaux(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<RdvCreneauGestionDto>>> {
    let (e, u, r) = acteur!(se);
    Ok(Json(
        s.ent
            .rdv_insc_creneaux_for_actor(e, u, r, id)
            .await
            .map_err(map)?,
    ))
}

async fn fermer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<AccuseDto>> {
    let (e, u, r) = acteur!(se);
    s.ent
        .fermer_rdv_insc_creneau_for_actor(e, u, r, id, true)
        .await
        .map_err(map)?;
    Ok(accuse("Créneau fermé."))
}

async fn rouvrir(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<AccuseDto>> {
    let (e, u, r) = acteur!(se);
    s.ent
        .fermer_rdv_insc_creneau_for_actor(e, u, r, id, false)
        .await
        .map_err(map)?;
    Ok(accuse("Créneau rouvert."))
}

#[derive(Deserialize)]
struct ListeQuery {
    #[serde(default)]
    q: String,
    #[serde(default)]
    passes: bool,
}

async fn liste(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<ListeQuery>,
) -> Res<Json<Vec<RdvGestionDto>>> {
    let (e, u, r) = acteur!(se);
    Ok(Json(
        s.ent
            .rdv_insc_liste_for_actor(e, u, r, &q.q, q.passes)
            .await
            .map_err(map)?,
    ))
}

async fn agir(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RdvActionBody>,
) -> Res<Json<AccuseDto>> {
    let (e, u, r) = acteur!(se);
    s.ent
        .agir_rdv_insc_for_actor(e, u, r, id, &b)
        .await
        .map_err(map)?;
    Ok(accuse("Fait."))
}

async fn editions(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<PoEditionDto>>> {
    let (e, u, r) = acteur!(se);
    Ok(Json(
        s.ent.po_editions_for_actor(e, u, r).await.map_err(map)?,
    ))
}

async fn creer_edition(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<PoEditionBody>,
) -> Res<Json<PoEditionDto>> {
    let (e, u, r) = acteur!(se);
    Ok(Json(
        s.ent
            .regler_po_edition_for_actor(e, u, r, None, &b)
            .await
            .map_err(map)?,
    ))
}

async fn modifier_edition(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PoEditionBody>,
) -> Res<Json<PoEditionDto>> {
    let (e, u, r) = acteur!(se);
    Ok(Json(
        s.ent
            .regler_po_edition_for_actor(e, u, r, Some(id), &b)
            .await
            .map_err(map)?,
    ))
}

async fn statut_edition(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PoStatutBody>,
) -> Res<Json<AccuseDto>> {
    let (e, u, r) = acteur!(se);
    s.ent
        .statut_po_edition_for_actor(e, u, r, id, &b.statut)
        .await
        .map_err(map)?;
    Ok(accuse("Fait."))
}

async fn grille(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PoGrilleBody>,
) -> Res<Json<AccuseDto>> {
    let (e, u, r) = acteur!(se);
    let n = s
        .ent
        .generer_po_creneaux_for_actor(e, u, r, id, &b)
        .await
        .map_err(map)?;
    Ok(accuse(&format!("{n} créneau(x) en place.")))
}

async fn planning(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<PoPlanningDto>> {
    let (e, u, r) = acteur!(se);
    Ok(Json(
        s.ent
            .po_planning_for_actor(e, u, r, id)
            .await
            .map_err(map)?,
    ))
}

async fn planning_pdf(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<impl IntoResponse> {
    let (e, u, r) = acteur!(se);
    let pdf = s
        .ent
        .po_planning_pdf_for_actor(e, u, r, id)
        .await
        .map_err(map)?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/pdf"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"planning.pdf\"",
            ),
            (header::CACHE_CONTROL, "private, no-store"),
        ],
        pdf,
    ))
}

async fn export(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<impl IntoResponse> {
    let (e, u, r) = acteur!(se);
    let csv = s.ent.po_export_for_actor(e, u, r, id).await.map_err(map)?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"portes-ouvertes.csv\"",
            ),
            (header::CACHE_CONTROL, "private, no-store"),
        ],
        csv,
    ))
}

async fn demander_avis(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PoDemandeAvisBody>,
) -> Res<Json<AccuseDto>> {
    let (e, u, r) = acteur!(se);
    let n = s
        .ent
        .demander_avis_po_for_actor(e, u, r, id, &b.cible)
        .await
        .map_err(map)?;
    Ok(accuse(&format!("{n} demande(s) d'avis envoyée(s).")))
}

async fn reconduire(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PoReconduireBody>,
) -> Res<Json<PoEditionDto>> {
    let (e, u, r) = acteur!(se);
    Ok(Json(
        s.ent
            .reconduire_po_for_actor(e, u, r, id, &b)
            .await
            .map_err(map)?,
    ))
}

async fn supprimer_creneau(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<AccuseDto>> {
    let (e, u, r) = acteur!(se);
    s.ent
        .supprimer_po_creneau_for_actor(e, u, r, id)
        .await
        .map_err(map)?;
    Ok(accuse("Créneau retiré."))
}

async fn affecter(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PoAffectationBody>,
) -> Res<Json<AccuseDto>> {
    let (e, u, r) = acteur!(se);
    s.ent
        .affecter_po_for_actor(e, u, r, id, &b)
        .await
        .map_err(map)?;
    Ok(accuse("Ajouté à l'équipe."))
}

async fn retirer_equipe(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<AccuseDto>> {
    let (e, u, r) = acteur!(se);
    s.ent
        .retirer_po_affectation_for_actor(e, u, r, id)
        .await
        .map_err(map)?;
    Ok(accuse("Retiré."))
}

async fn ajouter_accueil(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<PoInscriptionBody>,
) -> Res<Json<AccuseDto>> {
    let (e, u, r) = acteur!(se);
    s.ent
        .ajouter_po_accueil_for_actor(e, u, r, &b)
        .await
        .map_err(map)?;
    Ok(accuse("Visiteur ajouté."))
}

async fn modifier_visite(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PoInscriptionBody>,
) -> Res<Json<AccuseDto>> {
    let (e, u, r) = acteur!(se);
    s.ent
        .modifier_po_visite_for_actor(e, u, r, id, &b)
        .await
        .map_err(map)?;
    Ok(accuse("Modifié."))
}

async fn agir_visite(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, action)): Path<(Uuid, String)>,
) -> Res<Json<AccuseDto>> {
    let (e, u, r) = acteur!(se);
    s.ent
        .agir_po_visite_for_actor(e, u, r, id, &action)
        .await
        .map_err(map)?;
    Ok(accuse("Fait."))
}
