//! Routes `/agenda/*` (socle 19, lot AG1) : événements, séries, publication à une audience, réponses,
//! coupon, historique, vue agenda calculée et iCal ponctuel.
//!
//! L'autorité est `ent-db` (`agenda.*` du moteur de droits D-017, propriété de l'événement, place du
//! lecteur R-AG5). Ces routes ne font que traduire HTTP ↔ service ; un événement qu'on n'a pas le droit
//! de voir répond 404, comme un inconnu ou celui d'un autre établissement.

use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::NaiveDate;
use ent_types::agenda::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/agenda", get(vue))
        // Lot AG9 : liste du jour à l'accueil.
        .route("/agenda/accueil", get(accueil_jour))
        .route("/agenda/accueil/{id}/arrivee", post(accueil_arrivee))
        .route("/agenda/recherche", get(rechercher))
        // Lot AG10 : abonnement iCal de l'agenda personnel (le flux est la seule route publique).
        .route(
            "/agenda/abonnements",
            get(abonnements).post(abonnement_creer),
        )
        .route(
            "/agenda/abonnements/{id}",
            axum::routing::delete(abonnement_revoquer),
        )
        .route("/agenda/abonnements/flux/{jeton}", get(abonnement_flux))
        .route("/agenda/classes/{classe_id}", get(vue_classe))
        .route("/agenda/types", get(types).post(creer_type))
        .route("/agenda/evenements", post(creer_evenement))
        .route("/agenda/series", post(creer_serie))
        .route("/agenda/semaine", post(ajouter_semaine))
        .route(
            "/agenda/evenements/{id}",
            get(lire_evenement).put(modifier_evenement),
        )
        .route(
            "/agenda/evenements/{id}/apercu-publication",
            post(apercu_publication),
        )
        .route("/agenda/evenements/{id}/publier", post(publier))
        .route("/agenda/evenements/{id}/annuler", post(annuler))
        .route("/agenda/evenements/{id}/dupliquer", post(dupliquer))
        .route("/agenda/evenements/{id}/reponse", post(repondre))
        .route("/agenda/evenements/{id}/coupon", post(repondre_coupon))
        .route("/agenda/evenements/{id}/historique", get(historique))
        .route("/agenda/evenements/{id}/ics", get(ics))
        // Lots AG2/AG3 : lieux, réservations, disponibilités.
        .route("/agenda/lieux", get(lieux_liste))
        .route("/agenda/lieux/contexte", get(lieux_contexte))
        .route("/agenda/lieux/recherche", post(lieux_recherche))
        .route("/agenda/lieux/{salle_id}/planning", get(lieux_planning))
        .route(
            "/agenda/lieux/{salle_id}/regle",
            get(lieux_regle).put(lieux_parametrer),
        )
        .route(
            "/agenda/reservations",
            get(reservations_miennes).post(reserver),
        )
        .route(
            "/agenda/reservations/{id}/annuler",
            post(reservation_annuler),
        )
        .route(
            "/agenda/reservations/{id}/modifier",
            post(reservation_modifier),
        )
        .route(
            "/agenda/reservations/{id}/decision",
            post(reservation_decider),
        )
        // Lot AG4 : rendez-vous individuels.
        .route("/agenda/rdv", get(rdv_miens).post(rdv_proposer))
        .route("/agenda/rdv/demandes", post(rdv_demander))
        .route("/agenda/rdv/hotes", get(rdv_hotes))
        .route("/agenda/rdv/{id}", get(rdv_lire))
        .route("/agenda/rdv/{id}/fiche", get(rdv_fiche))
        .route("/agenda/rdv/{id}/creneaux", post(rdv_creneaux))
        .route("/agenda/rdv/{id}/refuser", post(rdv_refuser))
        .route("/agenda/rdv/{id}/choisir", post(rdv_choisir))
        .route("/agenda/rdv/{id}/annuler", post(rdv_annuler))
        .route("/agenda/rdv/{id}/empechement", post(rdv_empechement))
        .route("/agenda/rdv/{id}/marquer", post(rdv_marquer))
        .route("/agenda/rdv/{id}/suite", post(rdv_suite))
        .route("/agenda/rdv/{id}/participants", post(rdv_participant))
        // Lot AG5 (tranche 1) : campagnes de rendez-vous.
        .route(
            "/agenda/campagnes",
            get(campagnes_liste).post(campagne_creer),
        )
        .route("/agenda/campagnes-ouvertes", get(campagnes_ouvertes))
        .route("/agenda/campagnes-ma-soiree", get(campagne_ma_soiree))
        .route("/agenda/campagnes/{id}/planning", get(campagne_planning))
        .route("/agenda/campagnes/{id}/dupliquer", post(campagne_dupliquer))
        .route("/agenda/campagnes/{id}", get(campagne_lire))
        .route("/agenda/campagnes/{id}/hotes", post(campagne_hote))
        .route(
            "/agenda/campagnes/{id}/hotes-classe",
            post(campagne_hotes_classe),
        )
        .route("/agenda/campagnes/{id}/sans-rdv", get(campagne_sans_rdv))
        .route("/agenda/campagnes/{id}/relancer", post(campagne_relancer))
        .route("/agenda/campagnes/{id}/generer", post(campagne_generer))
        .route(
            "/agenda/campagnes/{id}/statut/{action}",
            post(campagne_statut),
        )
        .route("/agenda/campagnes/{id}/creneaux", get(campagne_creneaux))
        .route("/agenda/campagnes/{id}/attente", post(attente_inscrire))
        .route("/agenda/attentes", get(attentes_liste))
        .route("/agenda/attentes/{id}/retirer", post(attente_retirer))
        .route(
            "/agenda/campagne-creneaux/{id}/reserver",
            post(campagne_reserver),
        )
        .route(
            "/agenda/campagne-creneaux/{id}/bloquer",
            post(campagne_bloquer),
        )
        .route("/agenda/occupe", get(occupe_miennes).post(occupe_ajouter))
        .route("/agenda/occupe/{id}", axum::routing::delete(occupe_retirer))
        .route("/agenda/disponibilites", post(disponibilites))
        .route("/agenda/creneau-commun", post(creneau_commun))
}

#[derive(Deserialize)]
struct VueQuery {
    du: NaiveDate,
    au: NaiveDate,
    /// Sources séparées par des virgules (`evenements,edt`) ; absent = toutes.
    #[serde(default)]
    sources: Option<String>,
    #[serde(default)]
    eleve_id: Option<Uuid>,
}

async fn vue(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<VueQuery>,
) -> Res<Json<VueAgenda>> {
    let sources: Vec<String> = q
        .sources
        .as_deref()
        .unwrap_or("")
        .split(',')
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .map(String::from)
        .collect();
    s.ent
        .agenda_vue(
            se.etablissement_id,
            se.user_id,
            &se.role,
            q.du,
            q.au,
            &sources,
            q.eleve_id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct PlageQuery {
    du: NaiveDate,
    au: NaiveDate,
}

async fn vue_classe(
    State(s): State<AppState>,
    se: EntSession,
    Path(classe_id): Path<Uuid>,
    Query(q): Query<PlageQuery>,
) -> Res<Json<VueAgenda>> {
    s.ent
        .agenda_classe(
            se.etablissement_id,
            se.user_id,
            &se.role,
            classe_id,
            q.du,
            q.au,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

use ent_types::agenda::TypeAgenda;

async fn types(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<TypeAgenda>>> {
    s.ent
        .agenda_types(se.etablissement_id)
        .await
        .map(|v| {
            Json(
                v.into_iter()
                    .map(|(code, libelle, famille)| TypeAgenda {
                        code,
                        libelle,
                        famille,
                    })
                    .collect(),
            )
        })
        .map_err(map_db)
}

#[derive(Deserialize)]
struct NouveauType {
    code: String,
    libelle: String,
    famille: String,
}

async fn creer_type(
    State(s): State<AppState>,
    se: EntSession,
    Json(n): Json<NouveauType>,
) -> Res<StatusCode> {
    s.ent
        .agenda_creer_type_local(
            se.etablissement_id,
            se.user_id,
            &se.role,
            &n.code,
            &n.libelle,
            &n.famille,
        )
        .await
        .map(|()| StatusCode::CREATED)
        .map_err(map_db)
}

async fn creer_evenement(
    State(s): State<AppState>,
    se: EntSession,
    Json(n): Json<NouvelEvenement>,
) -> Res<(StatusCode, Json<EvenementCree>)> {
    s.ent
        .agenda_creer_evenement(se.etablissement_id, se.user_id, &se.role, n)
        .await
        .map(|c| (StatusCode::CREATED, Json(c)))
        .map_err(map_db)
}

/// Feuille de semaine de l'établissement (`agenda.semaine.gerer`).
async fn ajouter_semaine(
    State(s): State<AppState>,
    se: EntSession,
    Json(c): Json<CreneauSemaine>,
) -> Res<(StatusCode, Json<EvenementCree>)> {
    s.ent
        .agenda_semaine_ajouter(se.etablissement_id, se.user_id, &se.role, c)
        .await
        .map(|c| (StatusCode::CREATED, Json(c)))
        .map_err(map_db)
}

async fn creer_serie(
    State(s): State<AppState>,
    se: EntSession,
    Json(n): Json<NouvelleSerie>,
) -> Res<(StatusCode, Json<EvenementCree>)> {
    s.ent
        .agenda_creer_serie(se.etablissement_id, se.user_id, &se.role, n)
        .await
        .map(|c| (StatusCode::CREATED, Json(c)))
        .map_err(map_db)
}

async fn lire_evenement(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<EvenementDetail>> {
    s.ent
        .agenda_evenement(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn modifier_evenement(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(m): Json<ModifEvenement>,
) -> Res<Json<EvenementDetail>> {
    s.ent
        .agenda_modifier_evenement(se.etablissement_id, se.user_id, &se.role, id, m)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn apercu_publication(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(mut d): Json<DemandePublication>,
) -> Res<Json<ApercuPublication>> {
    d.apercu_seulement = true;
    match s
        .ent
        .agenda_publier_evenement(se.etablissement_id, se.user_id, &se.role, id, d)
        .await
        .map_err(map_db)?
    {
        Ok(a) => Ok(Json(a)),
        Err(_) => Err((StatusCode::INTERNAL_SERVER_ERROR, "Erreur interne.".into())),
    }
}

async fn publier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(mut d): Json<DemandePublication>,
) -> Res<Json<EvenementDetail>> {
    d.apercu_seulement = false;
    match s
        .ent
        .agenda_publier_evenement(se.etablissement_id, se.user_id, &se.role, id, d)
        .await
        .map_err(map_db)?
    {
        Err(detail) => Ok(Json(detail)),
        Ok(_) => Err((StatusCode::INTERNAL_SERVER_ERROR, "Erreur interne.".into())),
    }
}

async fn annuler(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(a): Json<AnnulationEvenement>,
) -> Res<Json<EvenementDetail>> {
    s.ent
        .agenda_annuler_evenement(se.etablissement_id, se.user_id, &se.role, id, a)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct DupliquerBody {
    jour: NaiveDate,
}

async fn dupliquer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DupliquerBody>,
) -> Res<(StatusCode, Json<EvenementCree>)> {
    s.ent
        .agenda_dupliquer_evenement(se.etablissement_id, se.user_id, &se.role, id, b.jour)
        .await
        .map(|c| (StatusCode::CREATED, Json(c)))
        .map_err(map_db)
}

async fn repondre(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(r): Json<ReponseInvitation>,
) -> Res<Json<EvenementDetail>> {
    s.ent
        .agenda_repondre(se.etablissement_id, se.user_id, id, r)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn repondre_coupon(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(r): Json<ReponseCoupon>,
) -> Res<Json<EvenementDetail>> {
    s.ent
        .agenda_repondre_coupon(se.etablissement_id, se.user_id, id, r)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn historique(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<FaitJournal>>> {
    s.ent
        .agenda_historique(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(serde::Deserialize)]
struct Recherche {
    q: String,
}

async fn rechercher(
    State(s): State<AppState>,
    se: EntSession,
    axum::extract::Query(r): axum::extract::Query<Recherche>,
) -> Res<Json<Vec<ent_types::agenda::ElementAgenda>>> {
    s.ent
        .agenda_rechercher(
            se.etablissement_id,
            se.user_id,
            &r.q,
            domain_eleve::horloge::jour_paris(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn ics(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<Response> {
    let texte = s
        .ent
        .agenda_ics(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map_err(map_db)?;
    let mut res = texte.into_response();
    let h = res.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/calendar; charset=utf-8"),
    );
    h.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"evenement.ics\""),
    );
    h.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store"),
    );
    Ok(res)
}

// ───────────────────────── Lots AG2 / AG3 ─────────────────────────

fn acteur(se: &EntSession) -> ent_db::Acteur<'_> {
    ent_db::Acteur {
        etablissement_id: se.etablissement_id,
        user_id: se.user_id,
        role: &se.role,
    }
}

async fn lieux_liste(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<LieuResume>>> {
    s.ent
        .agenda_lieux(&acteur(&se))
        .await
        .map(Json)
        .map_err(map_db)
}

async fn lieux_contexte(State(s): State<AppState>, se: EntSession) -> Res<Json<ContexteLieux>> {
    s.ent
        .agenda_contexte_lieux(&acteur(&se))
        .await
        .map(Json)
        .map_err(map_db)
}

async fn reservation_modifier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(m): Json<ModificationReservation>,
) -> Res<Json<RapportReservation>> {
    s.ent
        .agenda_modifier_reservation(&acteur(&se), id, m)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn lieux_recherche(
    State(s): State<AppState>,
    se: EntSession,
    Json(q): Json<RechercheSalle>,
) -> Res<Json<Vec<SalleDispo>>> {
    s.ent
        .agenda_rechercher_salles(&acteur(&se), q)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn lieux_planning(
    State(s): State<AppState>,
    se: EntSession,
    Path(salle): Path<Uuid>,
    Query(q): Query<PlageQuery>,
) -> Res<Json<PlanningSalle>> {
    s.ent
        .agenda_planning_salle(&acteur(&se), salle, q.du, q.au)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn lieux_regle(
    State(s): State<AppState>,
    se: EntSession,
    Path(salle): Path<Uuid>,
) -> Res<Json<RegleLieu>> {
    s.ent
        .agenda_regle_lieu(&acteur(&se), salle)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn lieux_parametrer(
    State(s): State<AppState>,
    se: EntSession,
    Path(salle): Path<Uuid>,
    Json(r): Json<RegleLieu>,
) -> Res<Json<RegleLieu>> {
    s.ent
        .agenda_parametrer_lieu(&acteur(&se), salle, r)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn reservations_miennes(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<PlageQuery>,
) -> Res<Json<Vec<ReservationVue>>> {
    s.ent
        .agenda_mes_reservations(&acteur(&se), q.du, q.au)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn reserver(
    State(s): State<AppState>,
    se: EntSession,
    Json(n): Json<NouvelleReservation>,
) -> Res<Json<RapportReservation>> {
    s.ent
        .agenda_reserver_lieu(&acteur(&se), n)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn reservation_annuler(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(a): Json<AnnulationReservation>,
) -> Res<Json<usize>> {
    s.ent
        .agenda_annuler_reservation(&acteur(&se), id, a)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn reservation_decider(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<DecisionReservation>,
) -> Res<StatusCode> {
    s.ent
        .agenda_decider_reservation(&acteur(&se), id, d)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct DispoBody {
    personnes: Vec<Uuid>,
    jour: NaiveDate,
    heure_debut: chrono::NaiveTime,
    heure_fin: chrono::NaiveTime,
}

async fn disponibilites(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<DispoBody>,
) -> Res<Json<Vec<DisponibilitePersonne>>> {
    s.ent
        .agenda_libre_occupe(
            &acteur(&se),
            &b.personnes,
            b.jour,
            b.heure_debut,
            b.heure_fin,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct CommunBody {
    personnes: Vec<Uuid>,
    du: NaiveDate,
    au: NaiveDate,
    duree_min: i64,
}

async fn creneau_commun(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<CommunBody>,
) -> Res<Json<Vec<PlageCommune>>> {
    s.ent
        .agenda_creneau_commun(&acteur(&se), &b.personnes, b.du, b.au, b.duree_min)
        .await
        .map(Json)
        .map_err(map_db)
}

// ───────────────────────── Lot AG4 : rendez-vous individuels ─────────────────────────

async fn rdv_miens(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<RdvVue>>> {
    s.ent
        .agenda_rdv_miens(&acteur(&se))
        .await
        .map(Json)
        .map_err(map_db)
}

async fn rdv_proposer(
    State(s): State<AppState>,
    se: EntSession,
    Json(p): Json<ProposerRdv>,
) -> Res<Json<RdvVue>> {
    s.ent
        .agenda_rdv_proposer(&acteur(&se), p)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn rdv_demander(
    State(s): State<AppState>,
    se: EntSession,
    Json(d): Json<DemanderRdv>,
) -> Res<Json<RdvVue>> {
    s.ent
        .agenda_rdv_demander(&acteur(&se), d)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn rdv_lire(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<RdvVue>> {
    s.ent
        .agenda_rdv_lire(&acteur(&se), id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn rdv_fiche(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<FicheRdv>> {
    s.ent
        .agenda_rdv_fiche(&acteur(&se), id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn rdv_creneaux(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(p): Json<ProposerCreneaux>,
) -> Res<Json<RdvVue>> {
    s.ent
        .agenda_rdv_proposer_creneaux(&acteur(&se), id, p)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn rdv_refuser(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(m): Json<MotifRdv>,
) -> Res<Json<RdvVue>> {
    s.ent
        .agenda_rdv_refuser(&acteur(&se), id, m)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn rdv_choisir(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<ChoixCreneau>,
) -> Res<Json<RdvVue>> {
    s.ent
        .agenda_rdv_choisir(&acteur(&se), id, c)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn rdv_annuler(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    m: Option<Json<MotifRdv>>,
) -> Res<Json<RdvVue>> {
    s.ent
        .agenda_rdv_annuler(&acteur(&se), id, m.map(|Json(m)| m))
        .await
        .map(Json)
        .map_err(map_db)
}

async fn rdv_empechement(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(m): Json<MotifRdv>,
) -> Res<Json<RdvVue>> {
    s.ent
        .agenda_rdv_empechement(&acteur(&se), id, m)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn rdv_marquer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(m): Json<MarquerRdv>,
) -> Res<Json<RdvVue>> {
    s.ent
        .agenda_rdv_marquer(&acteur(&se), id, m)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn rdv_suite(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(t): Json<SuiteRdv>,
) -> Res<StatusCode> {
    s.ent
        .agenda_rdv_noter_suite(&acteur(&se), id, t)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn rdv_participant(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(p): Json<AjouterParticipantRdv>,
) -> Res<Json<RdvVue>> {
    s.ent
        .agenda_rdv_ajouter_participant(&acteur(&se), id, p)
        .await
        .map(Json)
        .map_err(map_db)
}

// ───────────────────────── Lot AG5 (tranche 1) : campagnes de rendez-vous ─────────────────────────

#[derive(Deserialize)]
struct EleveParam {
    eleve_id: Uuid,
}

async fn campagnes_liste(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<CampagneVue>>> {
    s.ent
        .agenda_campagnes(&acteur(&se))
        .await
        .map(Json)
        .map_err(map_db)
}

async fn campagnes_ouvertes(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<EleveParam>,
) -> Res<Json<Vec<CampagneOuverteVue>>> {
    s.ent
        .agenda_campagnes_ouvertes(&acteur(&se), q.eleve_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn campagne_ma_soiree(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<Vec<LigneSoiree>>> {
    s.ent
        .agenda_campagne_planning(&acteur(&se), None)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn campagne_planning(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<LigneSoiree>>> {
    s.ent
        .agenda_campagne_planning(&acteur(&se), Some(id))
        .await
        .map(Json)
        .map_err(map_db)
}

async fn campagne_dupliquer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<DupliquerCampagne>,
) -> Res<Json<CampagneVue>> {
    s.ent
        .agenda_campagne_dupliquer(&acteur(&se), id, &d.nom)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn campagne_hotes_classe(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(h): Json<ent_types::agenda::AjouterHotesClasse>,
) -> Res<Json<CampagneVue>> {
    Ok(Json(
        s.ent
            .agenda_campagne_ajouter_hotes_classe(&acteur(&se), id, h)
            .await
            .map_err(map_db)?,
    ))
}

async fn campagne_sans_rdv(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ent_types::agenda::EleveSansRdv>>> {
    Ok(Json(
        s.ent
            .agenda_campagne_sans_rdv(&acteur(&se), id)
            .await
            .map_err(map_db)?,
    ))
}

async fn campagne_relancer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<usize>> {
    Ok(Json(
        s.ent
            .agenda_campagne_relancer(&acteur(&se), id)
            .await
            .map_err(map_db)?,
    ))
}

async fn campagne_creer(
    State(s): State<AppState>,
    se: EntSession,
    Json(n): Json<NouvelleCampagne>,
) -> Res<Json<CampagneVue>> {
    s.ent
        .agenda_campagne_creer(&acteur(&se), n)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn campagne_lire(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<CampagneVue>> {
    s.ent
        .agenda_campagne_lire(&acteur(&se), id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn campagne_hote(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(h): Json<AjouterHoteCampagne>,
) -> Res<Json<CampagneVue>> {
    s.ent
        .agenda_campagne_ajouter_hote(&acteur(&se), id, h)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn campagne_generer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(g): Json<GenererCreneaux>,
) -> Res<Json<i64>> {
    s.ent
        .agenda_campagne_generer(&acteur(&se), id, g)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn campagne_statut(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, action)): Path<(Uuid, String)>,
) -> Res<Json<CampagneVue>> {
    s.ent
        .agenda_campagne_statut(&acteur(&se), id, &action)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn campagne_creneaux(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<EleveParam>,
) -> Res<Json<Vec<CreneauCampagneVue>>> {
    s.ent
        .agenda_campagne_creneaux(&acteur(&se), id, q.eleve_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn campagne_reserver(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(r): Json<ReserverCreneau>,
) -> Res<Json<RdvVue>> {
    s.ent
        .agenda_campagne_reserver(&acteur(&se), id, r)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn campagne_bloquer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<BloquerCreneau>,
) -> Res<StatusCode> {
    s.ent
        .agenda_campagne_bloquer(&acteur(&se), id, b.bloque)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn rdv_hotes(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<EleveParam>,
) -> Res<Json<Vec<HoteRdvVue>>> {
    s.ent
        .agenda_rdv_hotes_possibles(&acteur(&se), q.eleve_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn attente_inscrire(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(i): Json<InscrireAttente>,
) -> Res<Json<AttenteVue>> {
    s.ent
        .agenda_campagne_attente_inscrire(&acteur(&se), id, i)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn attentes_liste(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<AttenteVue>>> {
    s.ent
        .agenda_campagne_attentes(&acteur(&se))
        .await
        .map(Json)
        .map_err(map_db)
}

async fn attente_retirer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .agenda_campagne_attente_retirer(&acteur(&se), id)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

// ───────────────────────── Lots AG9 / AG10 ─────────────────────────

#[derive(Deserialize)]
struct JourQuery {
    #[serde(default)]
    jour: Option<NaiveDate>,
}

async fn occupe_miennes(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<Vec<ent_types::agenda::PlageOccupee>>> {
    Ok(Json(
        s.ent
            .agenda_occupe_miennes(&acteur(&se))
            .await
            .map_err(map_db)?,
    ))
}

async fn occupe_ajouter(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ent_types::agenda::PlageOccupee>,
) -> Res<StatusCode> {
    s.ent
        .agenda_occupe_ajouter(&acteur(&se), &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn occupe_retirer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .agenda_occupe_retirer(&acteur(&se), id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn accueil_arrivee(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .agenda_accueil_arrivee(&acteur(&se), id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Noms de familles : jamais gardés dans un cache.
async fn accueil_jour(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<JourQuery>,
) -> Res<Response> {
    let v = s
        .ent
        .agenda_accueil_jour(&acteur(&se), q.jour)
        .await
        .map_err(map_db)?;
    let mut r = Json(v).into_response();
    r.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(r)
}

async fn abonnements(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<Vec<AbonnementAgenda>>> {
    s.ent
        .agenda_abonnements(&acteur(&se))
        .await
        .map(Json)
        .map_err(map_db)
}

async fn abonnement_creer(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<(StatusCode, Json<AbonnementAgendaCree>)> {
    s.ent
        .agenda_abonnement_creer(&acteur(&se))
        .await
        .map(|c| (StatusCode::CREATED, Json(c)))
        .map_err(map_db)
}

async fn abonnement_revoquer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .agenda_abonnement_revoquer(&acteur(&se), id)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

/// Route publique : le jeton tient lieu de session. Non mise en cache, jamais indexable ; tout refus : 404.
async fn abonnement_flux(State(s): State<AppState>, Path(jeton): Path<String>) -> Response {
    match s.ent.agenda_flux_par_jeton(&jeton).await {
        Ok(f) => {
            let mut r = crate::edt_t9::rendre(&f, chrono::Utc::now()).into_response();
            let h = r.headers_mut();
            h.insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/calendar; charset=utf-8"),
            );
            h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            h.insert("x-robots-tag", HeaderValue::from_static("noindex"));
            r
        }
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}
