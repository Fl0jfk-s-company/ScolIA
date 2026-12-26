//! Routes `/rh/*` du socle 49 (paie et administration du personnel) : employeurs, salariés, dossier, contrats,
//! rémunération, compteurs, régimes de temps et référentiels (lots RH1a, RH1b, RH2a, RH2b, RH3a, RH11).
//!
//! Aucune règle ici : droits (`rh.*`, `paie.*`, aucun par défaut pour Administratif, Vie scolaire ni Enseignant, R-RH22),
//! validité du NIR et de l'IBAN, double validation de l'IBAN, immuabilité des contrats signés et cloisonnement par
//! établissement sont dans `ent-db` (`paie_rh*.rs`). Types JSON : `ent_types::paie_rh`. Montants en centimes, quantités en
//! millièmes, jamais de flottant. **Le NIR et l'IBAN en clair ne sortent que par `POST …/lecture`** (journalisée côté
//! base, réponse jamais mise en cache), jamais par une lecture ordinaire.

use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{header, HeaderName, StatusCode};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use chrono::{NaiveDate, Utc};
use ent_types::paie_rh::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    let up = ent_db::upload::PolitiqueFichiers::depuis_env();
    let corps_fichier =
        DefaultBodyLimit::max(up.limite_corps_base64(ent_db::upload::UsageFichier::Document));
    Router::new()
        // RH1a : employeurs, salariés, identifiants scellés, IBAN à deux personnes.
        .route("/rh/employeurs", get(employeurs).post(declarer_employeur))
        .route("/rh/employeurs/{id}/conges", put(regler_conges))
        .route("/rh/salaries", get(salaries).post(enroler_salarie))
        .route("/rh/salaries/{id}", get(salarie))
        .route("/rh/salaries/{id}/nir/lecture", post(lire_nir))
        .route("/rh/salaries/{id}/iban", post(demander_iban))
        .route("/rh/salaries/{id}/iban/lecture", post(lire_iban))
        .route("/rh/iban-demandes", get(demandes_iban))
        .route("/rh/iban-demandes/{id}/decision", post(decider_iban))
        // RH1b : pièces attendues et dossier d'embauche.
        .route(
            "/rh/pieces-attendues",
            get(pieces_attendues).put(parametrer_pieces),
        )
        .route("/rh/salaries/{id}/pieces", post(deposer_piece))
        // RH1c : documents RH de l'agent (liste, téléversement).
        .route(
            "/rh/salaries/{id}/documents",
            get(documents_agent)
                .post(televerser_document)
                .layer(corps_fichier),
        )
        .route("/rh/salaries/{id}/pieces/{piece}", delete(retirer_piece))
        .route("/rh/salaries/{id}/dossier", get(dossier))
        .route("/rh/mon-dossier", get(mon_dossier))
        // RH2a / RH2b : contrats, avenants, rémunération, essai, fins, échéances.
        .route(
            "/rh/salaries/{id}/contrats",
            get(contrats).post(preparer_contrat),
        )
        .route("/rh/mes-contrats", get(mes_contrats))
        .route("/rh/contrats/actualiser", post(actualiser_contrats))
        .route("/rh/contrats/{id}/signature", post(signer_contrat))
        .route("/rh/contrats/{id}/annulation", post(annuler_contrat))
        .route("/rh/contrats/{id}/avenants", post(preparer_avenant))
        .route("/rh/avenants/{id}/signature", post(signer_avenant))
        .route(
            "/rh/contrats/{id}/remunerations",
            get(remunerations).post(fixer_remuneration),
        )
        .route("/rh/contrats/{id}/essai-renouvele", post(renouveler_essai))
        .route("/rh/contrats/{id}/fin", post(terminer_contrat))
        .route("/rh/echeances", get(echeances))
        // RH3a : compteurs et régimes de temps.
        .route(
            "/rh/compteurs/types",
            get(types_compteur).post(declarer_compteur),
        )
        .route("/rh/compteurs/moi", get(mes_soldes))
        .route("/rh/salaries/{id}/compteurs", get(soldes))
        .route(
            "/rh/salaries/{id}/compteurs/{code}/mouvements",
            post(mouvement_compteur),
        )
        .route(
            "/rh/contrats/{id}/regime-temps",
            get(regimes_temps).put(definir_regime_temps),
        )
        // RH11 : référentiels datés et sourcés.
        .route("/rh/parametres", get(parametres_plateforme))
        .route("/rh/parametres/{code}", get(parametre_plateforme))
        .route("/rh/parametres-employeur", post(saisir_param_employeur))
        .route(
            "/rh/parametres-employeur/{id}/validation",
            post(valider_param_employeur),
        )
        .route(
            "/rh/parametres-employeur/{id}",
            delete(retirer_param_employeur),
        )
        .route("/rh/employeurs/{id}/parametres", get(params_employeur))
        .route(
            "/rh/employeurs/{id}/versions-referentiels",
            get(versions_referentiels),
        )
}

fn aujourdhui() -> NaiveDate {
    Utc::now().date_naive()
}

/// Date de référence optionnelle (`?date=AAAA-MM-JJ`), le jour même à défaut.
#[derive(Debug, Deserialize)]
struct FiltreDate {
    #[serde(default)]
    date: Option<NaiveDate>,
}

#[derive(Debug, Deserialize)]
struct FiltreEmployeur {
    #[serde(default)]
    employeur: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
struct FiltreTypeContrat {
    type_contrat: String,
}

#[derive(Debug, Deserialize)]
struct FiltreCle {
    #[serde(default)]
    cle: String,
    #[serde(default)]
    date: Option<NaiveDate>,
}

/// Corps de `POST /rh/avenants/{id}/signature`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SignerAvenantBody {
    signe_le: NaiveDate,
}

/// Un identifiant en clair ne doit jamais être mis en cache par un intermédiaire ni par le navigateur.
const SANS_CACHE: [(HeaderName, &str); 1] = [(header::CACHE_CONTROL, "no-store")];

// ───────────────────────── RH1a ─────────────────────────

/// `PUT /rh/employeurs/{id}/conges` (`rh.parametrer`) : décompte des congés payés et fériés travaillés.
async fn regler_conges(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DecompteCongesBody>,
) -> Res<Json<EmployeurDto>> {
    Ok(Json(
        st.ent
            .rh_regler_decompte_conges_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn employeurs(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<EmployeurDto>>> {
    Ok(Json(
        st.ent
            .rh_employeurs_a(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn declarer_employeur(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<DeclarerEmployeurBody>,
) -> Res<(StatusCode, Json<EmployeurDto>)> {
    let e = st
        .ent
        .rh_declarer_employeur_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(e)))
}

async fn salaries(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreEmployeur>,
) -> Res<Json<Vec<SalarieDto>>> {
    Ok(Json(
        st.ent
            .rh_salaries_a(s.etablissement_id, s.user_id, &s.role, f.employeur)
            .await
            .map_err(map_db)?,
    ))
}

async fn enroler_salarie(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<EnrolerSalarieBody>,
) -> Res<(StatusCode, Json<SalarieDto>)> {
    let r = st
        .ent
        .rh_enroler_salarie_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(r)))
}

async fn salarie(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<SalarieDto>> {
    Ok(Json(
        st.ent
            .rh_salarie_a(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map_db)?,
    ))
}

async fn lire_nir(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<([(HeaderName, &'static str); 1], Json<IdentifiantClairDto>)> {
    let r = st
        .ent
        .rh_lire_nir_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((SANS_CACHE, Json(r)))
}

async fn lire_iban(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<([(HeaderName, &'static str); 1], Json<IdentifiantClairDto>)> {
    let r = st
        .ent
        .rh_lire_iban_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((SANS_CACHE, Json(r)))
}

async fn demander_iban(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DemanderIbanBody>,
) -> Res<(StatusCode, Json<DemandeIbanDto>)> {
    let r = st
        .ent
        .rh_demander_iban_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(r)))
}

async fn demandes_iban(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<DemandeIbanDto>>> {
    Ok(Json(
        st.ent
            .rh_demandes_iban_a(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn decider_iban(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DecisionIbanBody>,
) -> Res<Json<DemandeIbanDto>> {
    Ok(Json(
        st.ent
            .rh_decider_iban_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

// ───────────────────────── RH1b ─────────────────────────

async fn pieces_attendues(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreTypeContrat>,
) -> Res<Json<Vec<PieceAttendueDto>>> {
    Ok(Json(
        st.ent
            .rh_pieces_attendues_a(s.etablissement_id, s.user_id, &s.role, &f.type_contrat)
            .await
            .map_err(map_db)?,
    ))
}

async fn parametrer_pieces(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ParametrerPiecesBody>,
) -> Res<Json<Vec<PieceAttendueDto>>> {
    Ok(Json(
        st.ent
            .rh_parametrer_pieces_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn deposer_piece(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DeposerPieceBody>,
) -> Res<(StatusCode, Json<PieceDeposeeDto>)> {
    let r = st
        .ent
        .rh_deposer_piece_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(r)))
}

async fn documents_agent(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<DocumentRhDto>>> {
    Ok(Json(
        st.ent
            .rh_documents_agent_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn televerser_document(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<TeleverserDocumentBody>,
) -> Res<(StatusCode, Json<DocumentRhDto>)> {
    use base64::Engine;
    let contenu = base64::engine::general_purpose::STANDARD
        .decode(b.fichier.contenu_base64.trim())
        .map_err(|_| {
            (
                StatusCode::BAD_REQUEST,
                "contenu_base64 invalide".to_string(),
            )
        })?;
    let fichier = ent_db::cahier::FichierDepot {
        nom: b.fichier.nom,
        mime_type: b.fichier.mime_type,
        contenu,
    };
    let r = st
        .ent
        .rh_televerser_document_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &b.titre,
            fichier,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(r)))
}

async fn retirer_piece(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, piece)): Path<(Uuid, Uuid)>,
) -> Res<StatusCode> {
    st.ent
        .rh_retirer_piece_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            piece,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn dossier(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(f): Query<FiltreDate>,
) -> Res<Json<DossierDto>> {
    Ok(Json(
        st.ent
            .rh_dossier_a(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                Utc::now(),
                f.date.unwrap_or_else(aujourdhui),
            )
            .await
            .map_err(map_db)?,
    ))
}

async fn mon_dossier(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<DossierDto>>> {
    Ok(Json(
        st.ent
            .rh_mon_dossier_a(s.etablissement_id, s.user_id, aujourdhui())
            .await
            .map_err(map_db)?,
    ))
}

// ───────────────────────── RH2a / RH2b ─────────────────────────

async fn contrats(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ContratDto>>> {
    Ok(Json(
        st.ent
            .rh_contrats_a(s.etablissement_id, s.user_id, &s.role, id, aujourdhui())
            .await
            .map_err(map_db)?,
    ))
}

async fn mes_contrats(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<ContratDto>>> {
    Ok(Json(
        st.ent
            .rh_mes_contrats_a(s.etablissement_id, s.user_id, aujourdhui())
            .await
            .map_err(map_db)?,
    ))
}

async fn preparer_contrat(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PreparerContratBody>,
) -> Res<(StatusCode, Json<ContratDto>)> {
    let r = st
        .ent
        .rh_preparer_contrat_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(r)))
}

async fn signer_contrat(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SignerBody>,
) -> Res<Json<ContratDto>> {
    Ok(Json(
        st.ent
            .rh_signer_contrat_a(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                &b,
                Utc::now(),
                aujourdhui(),
            )
            .await
            .map_err(map_db)?,
    ))
}

async fn annuler_contrat(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .rh_annuler_contrat_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn preparer_avenant(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PreparerAvenantBody>,
) -> Res<(StatusCode, Json<AvenantDto>)> {
    let r = st
        .ent
        .rh_preparer_avenant_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(r)))
}

async fn signer_avenant(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SignerAvenantBody>,
) -> Res<StatusCode> {
    st.ent
        .rh_signer_avenant_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            b.signe_le,
            Utc::now(),
            aujourdhui(),
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn remunerations(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<RemunerationDto>>> {
    Ok(Json(
        st.ent
            .rh_remunerations_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn fixer_remuneration(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<FixerRemunerationBody>,
) -> Res<(StatusCode, Json<RemunerationDto>)> {
    let r = st
        .ent
        .rh_fixer_remuneration_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(r)))
}

async fn renouveler_essai(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RenouvelerEssaiBody>,
) -> Res<StatusCode> {
    st.ent
        .rh_renouveler_essai_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn terminer_contrat(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<TerminerContratBody>,
) -> Res<StatusCode> {
    st.ent
        .rh_terminer_contrat_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &b,
            Utc::now(),
            aujourdhui(),
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn echeances(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<EcheanceDto>>> {
    Ok(Json(
        st.ent
            .rh_echeances_a(s.etablissement_id, s.user_id, &s.role, aujourdhui())
            .await
            .map_err(map_db)?,
    ))
}

/// Réponse de `POST /rh/contrats/actualiser` : contrats passés à l'état suivant à la date du jour.
#[derive(Debug, serde::Serialize)]
struct ActualisationDto {
    contrats_actualises: i32,
    contrats_termines: i32,
}

async fn actualiser_contrats(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<ActualisationDto>> {
    let (a, t) = st
        .ent
        .rh_actualiser_contrats_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            aujourdhui(),
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(Json(ActualisationDto {
        contrats_actualises: a,
        contrats_termines: t,
    }))
}

// ───────────────────────── RH3a ─────────────────────────

async fn types_compteur(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<CompteurTypeDto>>> {
    Ok(Json(
        st.ent
            .rh_types_compteur_a(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn declarer_compteur(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<DeclarerCompteurBody>,
) -> Res<(StatusCode, Json<CompteurTypeDto>)> {
    let r = st
        .ent
        .rh_declarer_compteur_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(r)))
}

async fn soldes(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<SoldeDto>>> {
    Ok(Json(
        st.ent
            .rh_soldes_a(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map_db)?,
    ))
}

async fn mes_soldes(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<SoldeDto>>> {
    Ok(Json(
        st.ent
            .rh_mes_soldes_a(s.etablissement_id, s.user_id)
            .await
            .map_err(map_db)?,
    ))
}

async fn mouvement_compteur(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, code)): Path<(Uuid, String)>,
    Json(b): Json<MouvementCompteurBody>,
) -> Res<(StatusCode, Json<SoldeDto>)> {
    let r = st
        .ent
        .rh_mouvement_compteur_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &code,
            &b,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(r)))
}

async fn regimes_temps(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<RegimeTempsDto>>> {
    Ok(Json(
        st.ent
            .rh_regimes_temps_a(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map_db)?,
    ))
}

async fn definir_regime_temps(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DefinirRegimeBody>,
) -> Res<Json<RegimeTempsDto>> {
    Ok(Json(
        st.ent
            .rh_definir_regime_temps_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

// ───────────────────────── RH11 ─────────────────────────

async fn parametres_plateforme(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreDate>,
) -> Res<Json<Vec<ParametreDto>>> {
    Ok(Json(
        st.ent
            .rh_parametres_plateforme_en_vigueur_a(
                s.etablissement_id,
                s.user_id,
                &s.role,
                f.date.unwrap_or_else(aujourdhui),
            )
            .await
            .map_err(map_db)?,
    ))
}

async fn parametre_plateforme(
    State(st): State<AppState>,
    s: EntSession,
    Path(code): Path<String>,
    Query(f): Query<FiltreCle>,
) -> Res<Json<ParametreDto>> {
    st.ent
        .rh_parametre_plateforme_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            &code,
            &f.cle,
            f.date.unwrap_or_else(aujourdhui),
        )
        .await
        .map_err(map_db)?
        .map(Json)
        .ok_or((
            StatusCode::NOT_FOUND,
            "Aucun paramètre en vigueur à cette date.".to_string(),
        ))
}

async fn saisir_param_employeur(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<SaisirParamEmployeurBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let id = st
        .ent
        .rh_param_employeur_saisir_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

async fn valider_param_employeur(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ParametreDto>> {
    Ok(Json(
        st.ent
            .rh_param_employeur_valider_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn retirer_param_employeur(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .rh_param_employeur_retirer_a(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn params_employeur(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(f): Query<FiltreDate>,
) -> Res<Json<Vec<ParametreDto>>> {
    Ok(Json(
        st.ent
            .rh_params_employeur_a(s.etablissement_id, s.user_id, &s.role, id, f.date)
            .await
            .map_err(map_db)?,
    ))
}

async fn versions_referentiels(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(f): Query<FiltreDate>,
) -> Res<Json<Vec<VersionReferentielDto>>> {
    Ok(Json(
        st.ent
            .rh_versions_referentiels_a(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                f.date.unwrap_or_else(aujourdhui),
            )
            .await
            .map_err(map_db)?,
    ))
}
