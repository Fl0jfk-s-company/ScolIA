//! Routes du socle 45 (CDI), lots BIB0–BIB1 : paramètres, localisations, catalogue, exemplaires.
//!
//! L'autorité est `ent-db` (`cdi.rs`) : **aucun contrôle de rôle codé en dur ici**. Aucune réponse n'est mise en cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use ent_db::cdi::{
    AutoriteVue, ChangerStatut, CreerAutorite, CreerExemplaires, ExemplaireVue, FaitExemplaire,
    LocalisationVue, ModifierExemplaire, NoticeSaisie, NoticeVue, ParametresCdi,
    PoserLocalisationCdi, RechercheNotices, ReglerParametresCdi, RetirerExemplaire, SerieVue,
    SujetVue,
};
use ent_db::cdi_pret::{
    CarteEmise, CategorieVue, EmprunteurVue, EnregistrerRetour, OuvrirPret, PretVue,
    ReglerCategorie, ResultatRetour,
};
use ent_db::EntDbError;
use ent_types::cdi_avis::*;
use ent_types::cdi_campagne::*;
use ent_types::cdi_demande::*;
use ent_types::cdi_lieu::*;
use ent_types::cdi_manuels::*;
use ent_types::cdi_periodiques::*;
use ent_types::cdi_stock::*;
use ent_types::cdi_vie::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/cdi/parametres", get(parametres).put(regler_parametres))
        .route(
            "/cdi/localisations",
            get(localisations).post(poser_localisation),
        )
        .route("/cdi/autorites", get(autorites).post(creer_autorite))
        .route("/cdi/sujets", get(sujets).post(creer_sujet))
        .route("/cdi/series", get(series).post(creer_serie))
        .route("/cdi/notices", get(chercher_notices).post(creer_notice))
        .route("/cdi/notices/{id}", get(lire_notice).put(modifier_notice))
        .route("/cdi/notices/{id}/retrait", post(retirer_notice))
        .route("/cdi/notices/{id}/fusion", post(fusionner_notices))
        .route("/cdi/autorites/{id}/fusion", post(fusionner_autorites))
        .route("/cdi/notices/{id}/exemplaires", get(exemplaires_de_notice))
        .route("/cdi/exemplaires", post(creer_exemplaires))
        .route("/cdi/exemplaires/par-code/{code}", get(exemplaire_par_code))
        .route(
            "/cdi/exemplaires/{id}",
            axum::routing::put(modifier_exemplaire),
        )
        .route("/cdi/exemplaires/{id}/statut", post(statut_exemplaire))
        .route("/cdi/exemplaires/{id}/retrait", post(retirer_exemplaire))
        .route("/cdi/exemplaires/{id}/faits", get(faits_exemplaire))
        .route("/cdi/categories", get(categories).post(amorcer_categories))
        .route("/cdi/categories/{id}", axum::routing::put(regler_categorie))
        .route("/cdi/cartes", post(emettre_carte))
        .route("/cdi/cartes/classe", post(cartes_classe))
        .route("/cdi/exemplaires/etiquettes", post(etiquettes))
        .route("/cdi/campagne-retour", post(campagne_retour))
        .route("/cdi/prets/import", post(importer_prets))
        .route("/cdi/cartes/personnes", get(chercher_personnes))
        .route("/cdi/cartes/{personne_id}/revocation", post(revoquer_carte))
        // Le jeton d'une carte voyage dans le corps (POST), jamais dans une URL : elle finirait dans les journaux.
        .route("/cdi/comptoir/emprunteur", post(emprunteur_par_carte))
        .route("/cdi/comptoir/prets-en-cours", post(prets_en_cours))
        .route("/cdi/prets", post(ouvrir_pret))
        .route("/cdi/retours", post(enregistrer_retour))
        .route("/cdi/prets/{id}/prolongation", post(prolonger_pret))
        .route("/cdi/prets/deliement", post(delier_prets))
        // Libre-service : l'emprunteur est TOUJOURS celui de la session, jamais un identifiant reçu (R-CDI1).
        .route("/cdi/prets/internat", post(ouvrir_pret_internat))
        .route("/cdi/series-classe", get(series_pretees).post(preter_serie))
        .route(
            "/cdi/series-classe/{id}/attributions",
            post(attribuer_serie),
        )
        .route("/cdi/series-classe/{id}/transfert", post(transferer_serie))
        .route("/cdi/series-classe/{id}/bilan", get(bilan_serie))
        .route("/cdi/moi/prets", get(mes_prets))
        .route(
            "/cdi/moi/demandes-pret",
            get(mes_demandes).post(demander_pret),
        )
        .route("/cdi/demandes-pret", get(demandes_pret))
        .route("/cdi/demandes-pret/{id}/validation", post(valider_demande))
        .route("/cdi/demandes-pret/{id}/refus", post(refuser_demande))
        .route("/cdi/infos", get(infos_cdi))
        .route("/cdi/reglement", put(poser_reglement))
        .route("/cdi/ressources", post(ajouter_ressource))
        .route("/cdi/ressources/{id}/retrait", post(retirer_ressource))
        .route("/cdi/bilan-annuel", get(bilan_annuel))
        .route("/cdi/controle-conservation", get(controle_conservation))
        .route("/cdi/aide", post(appeler_adulte))
        .route(
            "/cdi/pret-mobile",
            get(reglage_pret_mobile).put(regler_pret_mobile),
        )
        .route("/cdi/moi/reservations", post(reserver))
        .route(
            "/cdi/moi/reservations/{id}/annulation",
            post(annuler_reservation),
        )
        .route("/cdi/moi/prets/{id}/prolongation", post(prolonger_mon_pret))
        .route("/cdi/enfants/{eleve_id}/prets", get(prets_enfant))
        .route("/cdi/reservations/expiration", post(expirer_reservations))
        .route("/cdi/lieu/journee", get(journee))
        .route("/cdi/lieu/creneaux", get(creneaux).post(ajouter_creneau))
        .route("/cdi/lieu/creneaux/{id}/retrait", post(retirer_creneau))
        .route("/cdi/lieu/fermetures", post(ajouter_fermeture))
        .route("/cdi/lieu/responsables", post(declarer_responsable))
        .route(
            "/cdi/lieu/responsables/{id}/retrait",
            post(retirer_responsable),
        )
        .route(
            "/cdi/lieu/fermetures/{id}/annulation",
            post(annuler_fermeture),
        )
        .route("/cdi/lieu/venues", post(ajouter_venues))
        .route("/cdi/lieu/venues/{id}/pointage", post(pointer_venue))
        .route("/cdi/pertes", get(pertes).post(constater_perte))
        .route("/cdi/pertes/{id}/issue", post(clore_perte))
        .route("/cdi/pertes/{id}/somme", post(somme_perte))
        .route("/cdi/export-unimarc", get(exporter_unimarc))
        .route("/cdi/bareme", get(bareme).put(regler_bareme))
        .route("/cdi/manuels", get(manuels_reference))
        .route("/cdi/manuels/titres", post(ajouter_titre_manuel))
        .route(
            "/cdi/manuels/titres/{id}/retrait",
            post(retirer_titre_manuel),
        )
        .route("/cdi/manuels/classes/{id}", get(manuels_classe))
        .route("/cdi/manuels/remises", post(remettre_manuel))
        .route("/cdi/manuels/retours", post(rendre_manuel))
        .route(
            "/cdi/manuels/remises/{id}/non-rendu",
            post(manuel_non_rendu),
        )
        .route("/cdi/manuels/remises/{id}/classement", post(classer_manuel))
        .route("/cdi/manuels/suites", get(suites_manuels))
        .route(
            "/cdi/manuels/reglage",
            get(reglage_manuels).put(regler_manuels),
        )
        .route(
            "/cdi/manuels/campagnes",
            get(campagnes_manuels).post(ouvrir_campagne_manuels),
        )
        .route(
            "/cdi/manuels/campagnes/{id}/cloture",
            post(clore_campagne_manuels),
        )
        .route("/cdi/manuels/classes/{id}/kits", post(preparer_kits))
        .route(
            "/cdi/manuels/classes/{id}/kits/annulation",
            post(annuler_kits),
        )
        .route("/cdi/manuels/classes/{id}/accuses", post(demander_accuses))
        .route("/cdi/manuels/eleves/{id}/kit", post(remettre_kit))
        .route("/cdi/manuels/echanges", get(echanges_manuels))
        .route("/cdi/manuels/accuses", get(accuses_manuels))
        .route(
            "/cdi/manuels/accuses/{id}/confirmation",
            post(accuser_manuels),
        )
        .route("/cdi/moi/manuels", get(mes_manuels))
        .route("/cdi/enfants/{eleve_id}/manuels", get(manuels_enfant))
        .route("/cdi/enfants/{eleve_id}/retards", get(titres_en_retard))
        .route("/cdi/avis", get(avis_a_envoyer))
        .route("/cdi/avis/envoi", post(envoyer_avis))
        .route("/cdi/avis/reglage", get(reglage_avis).put(regler_avis))
        .route("/cdi/recolements", get(recolements).post(ouvrir_recolement))
        .route("/cdi/recolements/{id}/scans", post(scanner))
        .route("/cdi/recolements/{id}/bilan", get(bilan_recolement))
        .route("/cdi/recolements/{id}/cloture", post(clore_recolement))
        .route("/cdi/desherbage", get(desherbage))
        .route("/cdi/abonnements", get(abonnements).post(creer_abonnement))
        .route("/cdi/abonnements/{id}/decision", post(decider_abonnement))
        .route(
            "/cdi/abonnements/{id}/numeros",
            get(numeros).post(ajouter_numero),
        )
        .route("/cdi/numeros/a-traiter", get(numeros_a_traiter))
        .route("/cdi/numeros/{id}", post(bulletiner))
        .route(
            "/cdi/import-unimarc",
            post(importer_unimarc).layer(axum::extract::DefaultBodyLimit::max(8 * 1024 * 1024)),
        )
        .route("/cdi/inventaire/csv", get(inventaire_csv))
        .route("/cdi/catalogue/csv", get(catalogue_csv))
        .route(
            "/cdi/import",
            post(importer).layer(axum::extract::DefaultBodyLimit::max(1024 * 1024)),
        )
        .merge(crate::cdi_portail::routes())
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    r
}

fn json<T: Serialize>(r: Result<T, EntDbError>) -> Res<Json<T>> {
    r.map(Json).map_err(map_db)
}

fn cree<T: Serialize>(r: Result<T, EntDbError>) -> Res<(StatusCode, Json<T>)> {
    r.map(|v| (StatusCode::CREATED, Json(v))).map_err(map_db)
}

async fn parametres(State(st): State<AppState>, s: EntSession) -> Res<Json<ParametresCdi>> {
    json(
        st.ent
            .cdi_parametres_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn regler_parametres(
    State(st): State<AppState>,
    s: EntSession,
    Json(p): Json<ReglerParametresCdi>,
) -> Res<Json<ParametresCdi>> {
    json(
        st.ent
            .cdi_parametres_regler_for_actor(s.etablissement_id, s.user_id, &s.role, p)
            .await,
    )
}

async fn localisations(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<LocalisationVue>>> {
    json(
        st.ent
            .cdi_localisations_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn poser_localisation(
    State(st): State<AppState>,
    s: EntSession,
    Json(l): Json<PoserLocalisationCdi>,
) -> Res<Json<LocalisationVue>> {
    json(
        st.ent
            .cdi_localisation_poser_for_actor(s.etablissement_id, s.user_id, &s.role, l)
            .await,
    )
}

#[derive(Debug, Deserialize)]
struct Recherche {
    q: Option<String>,
}

async fn autorites(
    State(st): State<AppState>,
    s: EntSession,
    Query(r): Query<Recherche>,
) -> Res<Json<Vec<AutoriteVue>>> {
    json(
        st.ent
            .cdi_autorites_for_actor(s.etablissement_id, s.user_id, &s.role, r.q.as_deref())
            .await,
    )
}

async fn creer_autorite(
    State(st): State<AppState>,
    s: EntSession,
    Json(a): Json<CreerAutorite>,
) -> Res<(StatusCode, Json<AutoriteVue>)> {
    cree(
        st.ent
            .cdi_autorite_creer_for_actor(s.etablissement_id, s.user_id, &s.role, a)
            .await,
    )
}

#[derive(Debug, Deserialize)]
struct SujetBody {
    libelle: String,
    parent_id: Option<Uuid>,
}

async fn sujets(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<SujetVue>>> {
    json(
        st.ent
            .cdi_sujets_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn creer_sujet(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<SujetBody>,
) -> Res<(StatusCode, Json<SujetVue>)> {
    cree(
        st.ent
            .cdi_sujet_creer_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                &b.libelle,
                b.parent_id,
            )
            .await,
    )
}

#[derive(Debug, Deserialize)]
struct SerieBody {
    titre: String,
}

async fn series(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<SerieVue>>> {
    json(
        st.ent
            .cdi_series_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn creer_serie(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<SerieBody>,
) -> Res<(StatusCode, Json<SerieVue>)> {
    cree(
        st.ent
            .cdi_serie_creer_for_actor(s.etablissement_id, s.user_id, &s.role, &b.titre)
            .await,
    )
}

async fn chercher_notices(
    State(st): State<AppState>,
    s: EntSession,
    Query(r): Query<RechercheNotices>,
) -> Res<Json<Vec<NoticeVue>>> {
    json(
        st.ent
            .cdi_notices_chercher_for_actor(s.etablissement_id, s.user_id, &s.role, r)
            .await,
    )
}

async fn creer_notice(
    State(st): State<AppState>,
    s: EntSession,
    Json(n): Json<NoticeSaisie>,
) -> Res<(StatusCode, Json<NoticeVue>)> {
    cree(
        st.ent
            .cdi_notice_creer_for_actor(s.etablissement_id, s.user_id, &s.role, n)
            .await,
    )
}

async fn lire_notice(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<NoticeVue>> {
    json(
        st.ent
            .cdi_notice_lire_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn modifier_notice(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(n): Json<NoticeSaisie>,
) -> Res<Json<NoticeVue>> {
    json(
        st.ent
            .cdi_notice_modifier_for_actor(s.etablissement_id, s.user_id, &s.role, id, n)
            .await,
    )
}

async fn retirer_notice(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .cdi_notice_retirer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn fusionner_notices(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<FusionCdiDto>,
) -> Res<StatusCode> {
    st.ent
        .cdi_notices_fusionner_for_actor(s.etablissement_id, s.user_id, &s.role, id, d.absorbee_id)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn fusionner_autorites(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<FusionCdiDto>,
) -> Res<StatusCode> {
    st.ent
        .cdi_autorites_fusionner_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            d.absorbee_id,
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn transferer_serie(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<TransfertSerieDto>,
) -> Res<StatusCode> {
    st.ent
        .cdi_serie_transferer_for_actor(s.etablissement_id, s.user_id, &s.role, id, &d.jeton)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn somme_perte(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<SommePerteCdiDto>,
) -> Res<StatusCode> {
    st.ent
        .cdi_perte_somme_for_actor(s.etablissement_id, s.user_id, &s.role, id, d)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn bareme(State(st): State<AppState>, s: EntSession) -> Res<Json<BaremeCdiDto>> {
    json(
        st.ent
            .cdi_bareme_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn regler_bareme(
    State(st): State<AppState>,
    s: EntSession,
    Json(d): Json<BaremeCdiDto>,
) -> Res<StatusCode> {
    st.ent
        .cdi_bareme_regler_for_actor(s.etablissement_id, s.user_id, &s.role, d)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn exporter_unimarc(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<ExportUnimarcDto>> {
    json(
        st.ent
            .cdi_exporter_unimarc_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await
            .map(|fichier_base64| ExportUnimarcDto { fichier_base64 }),
    )
}

async fn mes_demandes(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<DemandePretDto>>> {
    json(
        st.ent
            .cdi_mes_demandes_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn demander_pret(
    State(st): State<AppState>,
    s: EntSession,
    Json(d): Json<DemanderPretDto>,
) -> Res<Json<DemandePretDto>> {
    json(
        st.ent
            .cdi_demander_pret_for_actor(s.etablissement_id, s.user_id, &s.role, d)
            .await,
    )
}

async fn demandes_pret(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<DemandePretDto>>> {
    json(
        st.ent
            .cdi_demandes_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn valider_demande(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .cdi_demande_valider_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn refuser_demande(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<RefuserDemandeDto>,
) -> Res<StatusCode> {
    st.ent
        .cdi_demande_refuser_for_actor(s.etablissement_id, s.user_id, &s.role, id, &d.motif)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn reglage_pret_mobile(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<ReglagePretMobileDto>> {
    json(
        st.ent
            .cdi_pret_mobile_reglage_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn regler_pret_mobile(
    State(st): State<AppState>,
    s: EntSession,
    Json(r): Json<ReglagePretMobileDto>,
) -> Res<StatusCode> {
    st.ent
        .cdi_pret_mobile_regler_for_actor(s.etablissement_id, s.user_id, &s.role, r)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn infos_cdi(State(st): State<AppState>, s: EntSession) -> Res<Json<InfosCdiDto>> {
    json(
        st.ent
            .cdi_infos_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn poser_reglement(
    State(st): State<AppState>,
    s: EntSession,
    Json(d): Json<ReglementCdiDto>,
) -> Res<StatusCode> {
    st.ent
        .cdi_reglement_poser_for_actor(s.etablissement_id, s.user_id, &s.role, &d.texte)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn ajouter_ressource(
    State(st): State<AppState>,
    s: EntSession,
    Json(d): Json<NouvelleRessourceCdiDto>,
) -> Res<StatusCode> {
    st.ent
        .cdi_ressource_ajouter_for_actor(s.etablissement_id, s.user_id, &s.role, d)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn retirer_ressource(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .cdi_ressource_retirer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn bilan_annuel(State(st): State<AppState>, s: EntSession) -> Res<Json<BilanAnnuelCdiDto>> {
    json(
        st.ent
            .cdi_bilan_annuel_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn controle_conservation(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<ControleConservationCdiDto>> {
    json(
        st.ent
            .cdi_controle_conservation_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn appeler_adulte(State(st): State<AppState>, s: EntSession) -> Res<StatusCode> {
    st.ent
        .cdi_appeler_adulte_for_actor(s.etablissement_id, s.user_id, &s.role)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn etiquettes(
    State(st): State<AppState>,
    s: EntSession,
    Json(f): Json<EtiquettesCdiDto>,
) -> Res<Json<PlancheCdiDto>> {
    json(
        st.ent
            .cdi_etiquettes_for_actor(s.etablissement_id, s.user_id, &s.role, f)
            .await,
    )
}

async fn cartes_classe(
    State(st): State<AppState>,
    s: EntSession,
    Json(d): Json<CartesClasseDto>,
) -> Res<Json<PlancheCdiDto>> {
    json(
        st.ent
            .cdi_cartes_classe_for_actor(s.etablissement_id, s.user_id, &s.role, d)
            .await,
    )
}

async fn campagne_retour(
    State(st): State<AppState>,
    s: EntSession,
    Json(d): Json<CampagneRetourDto>,
) -> Res<Json<BilanCampagneDto>> {
    json(
        st.ent
            .cdi_campagne_retour_for_actor(s.etablissement_id, s.user_id, &s.role, d)
            .await,
    )
}

async fn importer_prets(
    State(st): State<AppState>,
    s: EntSession,
    Json(d): Json<ImportPretsDto>,
) -> Res<Json<ResultatImportPretsDto>> {
    json(
        st.ent
            .cdi_prets_importer_for_actor(s.etablissement_id, s.user_id, &s.role, d)
            .await,
    )
}

async fn exemplaires_de_notice(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ExemplaireVue>>> {
    json(
        st.ent
            .cdi_exemplaires_lister_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn creer_exemplaires(
    State(st): State<AppState>,
    s: EntSession,
    Json(c): Json<CreerExemplaires>,
) -> Res<(StatusCode, Json<Vec<ExemplaireVue>>)> {
    cree(
        st.ent
            .cdi_exemplaires_creer_for_actor(s.etablissement_id, s.user_id, &s.role, c)
            .await,
    )
}

async fn exemplaire_par_code(
    State(st): State<AppState>,
    s: EntSession,
    Path(code): Path<String>,
) -> Res<Json<ExemplaireVue>> {
    json(
        st.ent
            .cdi_exemplaire_par_code_for_actor(s.etablissement_id, s.user_id, &s.role, &code)
            .await,
    )
}

async fn modifier_exemplaire(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(m): Json<ModifierExemplaire>,
) -> Res<Json<ExemplaireVue>> {
    json(
        st.ent
            .cdi_exemplaire_modifier_for_actor(s.etablissement_id, s.user_id, &s.role, id, m)
            .await,
    )
}

async fn statut_exemplaire(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ChangerStatut>,
) -> Res<Json<ExemplaireVue>> {
    json(
        st.ent
            .cdi_exemplaire_statut_for_actor(s.etablissement_id, s.user_id, &s.role, id, b)
            .await,
    )
}

async fn retirer_exemplaire(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RetirerExemplaire>,
) -> Res<Json<ExemplaireVue>> {
    json(
        st.ent
            .cdi_exemplaire_retirer_for_actor(s.etablissement_id, s.user_id, &s.role, id, b)
            .await,
    )
}

async fn faits_exemplaire(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<FaitExemplaire>>> {
    json(
        st.ent
            .cdi_exemplaire_faits_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn categories(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<CategorieVue>>> {
    json(
        st.ent
            .cdi_categories_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn amorcer_categories(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<(StatusCode, Json<Vec<CategorieVue>>)> {
    cree(
        st.ent
            .cdi_categories_amorcer_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn regler_categorie(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(r): Json<ReglerCategorie>,
) -> Res<Json<CategorieVue>> {
    json(
        st.ent
            .cdi_categorie_regler_for_actor(s.etablissement_id, s.user_id, &s.role, id, r)
            .await,
    )
}

#[derive(Debug, Deserialize)]
struct CarteBody {
    personne_id: Uuid,
    categorie: String,
}

async fn chercher_personnes(
    State(st): State<AppState>,
    s: EntSession,
    Query(r): Query<Recherche>,
) -> Res<Json<Vec<ent_db::cdi_pret::PersonneCarteVue>>> {
    json(
        st.ent
            .cdi_personnes_chercher_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                r.q.as_deref().unwrap_or(""),
            )
            .await,
    )
}

async fn emettre_carte(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<CarteBody>,
) -> Res<(StatusCode, Json<CarteEmise>)> {
    cree(
        st.ent
            .cdi_carte_emettre_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                b.personne_id,
                &b.categorie,
            )
            .await,
    )
}

async fn revoquer_carte(
    State(st): State<AppState>,
    s: EntSession,
    Path(personne_id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .cdi_carte_revoquer_for_actor(s.etablissement_id, s.user_id, &s.role, personne_id)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct JetonBody {
    #[serde(default)]
    jeton: String,
    #[serde(default)]
    personne_id: Option<Uuid>,
}

async fn emprunteur_par_carte(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<JetonBody>,
) -> Res<Json<EmprunteurVue>> {
    json(
        st.ent
            .cdi_emprunteur_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                &b.jeton,
                b.personne_id,
            )
            .await,
    )
}

async fn prets_en_cours(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<JetonBody>,
) -> Res<Json<Vec<PretVue>>> {
    json(
        st.ent
            .cdi_prets_de_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                &b.jeton,
                b.personne_id,
            )
            .await,
    )
}

async fn ouvrir_pret(
    State(st): State<AppState>,
    s: EntSession,
    Json(o): Json<OuvrirPret>,
) -> Res<(StatusCode, Json<PretVue>)> {
    cree(
        st.ent
            .cdi_pret_ouvrir_for_actor(s.etablissement_id, s.user_id, &s.role, o)
            .await,
    )
}

async fn ouvrir_pret_internat(
    State(st): State<AppState>,
    s: EntSession,
    Json(o): Json<OuvrirPret>,
) -> Res<(StatusCode, Json<PretVue>)> {
    cree(
        st.ent
            .cdi_pret_internat_for_actor(s.etablissement_id, s.user_id, &s.role, o)
            .await,
    )
}

async fn preter_serie(
    State(st): State<AppState>,
    s: EntSession,
    Json(p): Json<ent_db::cdi_serie::PreterSerie>,
) -> Res<(StatusCode, Json<ent_db::cdi_serie::SerieVue>)> {
    cree(
        st.ent
            .cdi_serie_preter_for_actor(s.etablissement_id, s.user_id, &s.role, p)
            .await,
    )
}

async fn series_pretees(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<ent_db::cdi_serie::SerieVue>>> {
    json(
        st.ent
            .cdi_series_pretees_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn attribuer_serie(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(a): Json<ent_db::cdi_serie::AttribuerExemplaire>,
) -> Res<Json<ent_db::cdi_serie::SerieVue>> {
    json(
        st.ent
            .cdi_serie_attribuer_for_actor(s.etablissement_id, s.user_id, &s.role, id, a)
            .await,
    )
}

async fn bilan_serie(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ent_db::cdi_serie::SerieBilan>> {
    json(
        st.ent
            .cdi_serie_bilan_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn enregistrer_retour(
    State(st): State<AppState>,
    s: EntSession,
    Json(r): Json<EnregistrerRetour>,
) -> Res<Json<ResultatRetour>> {
    json(
        st.ent
            .cdi_pret_retour_for_actor(s.etablissement_id, s.user_id, &s.role, r)
            .await,
    )
}

async fn prolonger_pret(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<PretVue>> {
    json(
        st.ent
            .cdi_pret_prolonger_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn delier_prets(State(st): State<AppState>, s: EntSession) -> Res<Json<serde_json::Value>> {
    json(
        st.ent
            .cdi_prets_delier_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await
            .map(|n| serde_json::json!({ "deliés": n })),
    )
}

async fn mes_prets(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<ent_db::cdi_reservation::MesPrets>> {
    json(
        st.ent
            .cdi_mes_prets_for_user(s.etablissement_id, s.user_id)
            .await,
    )
}

#[derive(Deserialize)]
struct Reserver {
    notice_id: Uuid,
}

async fn reserver(
    State(st): State<AppState>,
    s: EntSession,
    Json(r): Json<Reserver>,
) -> Res<Json<ent_db::cdi_reservation::ReservationVue>> {
    json(
        st.ent
            .cdi_reserver_for_user(s.etablissement_id, s.user_id, r.notice_id)
            .await,
    )
}

async fn annuler_reservation(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .cdi_reservation_annuler_for_user(s.etablissement_id, s.user_id, id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn prolonger_mon_pret(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<PretVue>> {
    json(
        st.ent
            .cdi_pret_prolonger_for_user(s.etablissement_id, s.user_id, id)
            .await,
    )
}

async fn prets_enfant(
    State(st): State<AppState>,
    s: EntSession,
    Path(eleve_id): Path<Uuid>,
) -> Res<Json<ent_db::cdi_reservation::PretsEnfant>> {
    json(
        st.ent
            .cdi_prets_enfant_for_user(s.etablissement_id, s.user_id, eleve_id)
            .await,
    )
}

async fn expirer_reservations(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<serde_json::Value>> {
    json(
        st.ent
            .cdi_reservations_expirer_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await
            .map(|n| serde_json::json!({ "expirees": n })),
    )
}

#[derive(Deserialize)]
struct JourneeQuery {
    jour: chrono::NaiveDate,
}

async fn journee(
    State(state): State<AppState>,
    s: EntSession,
    Query(q): Query<JourneeQuery>,
) -> Res<Json<JourneeCdiDto>> {
    json(
        state
            .ent
            .cdi_journee_for_actor(s.etablissement_id, s.user_id, &s.role, q.jour)
            .await,
    )
}

async fn creneaux(State(state): State<AppState>, s: EntSession) -> Res<Json<Vec<CreneauCdiDto>>> {
    json(
        state
            .ent
            .cdi_creneaux_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn ajouter_creneau(
    State(state): State<AppState>,
    s: EntSession,
    Json(b): Json<NouveauCreneauCdi>,
) -> Res<(StatusCode, Json<CreneauCdiDto>)> {
    cree(
        state
            .ent
            .cdi_creneau_ajouter_for_actor(s.etablissement_id, s.user_id, &s.role, b)
            .await,
    )
}

async fn retirer_creneau(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    state
        .ent
        .cdi_creneau_retirer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn ajouter_fermeture(
    State(state): State<AppState>,
    s: EntSession,
    Json(b): Json<NouvelleFermetureCdi>,
) -> Res<(StatusCode, Json<FermetureCdiDto>)> {
    cree(
        state
            .ent
            .cdi_fermeture_ajouter_for_actor(s.etablissement_id, s.user_id, &s.role, b)
            .await,
    )
}

async fn declarer_responsable(
    State(state): State<AppState>,
    s: EntSession,
    Json(b): Json<DeclarerResponsableCdi>,
) -> Res<StatusCode> {
    state
        .ent
        .cdi_responsable_declarer_for_actor(s.etablissement_id, s.user_id, &s.role, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn retirer_responsable(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    state
        .ent
        .cdi_responsable_retirer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn annuler_fermeture(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    state
        .ent
        .cdi_fermeture_annuler_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn manuels_reference(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<ReferenceManuelsDto>> {
    json(
        st.ent
            .cdi_manuels_reference_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn ajouter_titre_manuel(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<NouveauTitreManuel>,
) -> Res<StatusCode> {
    st.ent
        .cdi_manuel_titre_ajouter_for_actor(s.etablissement_id, s.user_id, &s.role, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn retirer_titre_manuel(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .cdi_manuel_titre_retirer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn manuels_classe(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ClasseDistributionDto>> {
    json(
        st.ent
            .cdi_manuels_classe_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn remettre_manuel(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<RemettreManuel>,
) -> Res<Json<String>> {
    json(
        st.ent
            .cdi_manuel_remettre_for_actor(s.etablissement_id, s.user_id, &s.role, b)
            .await,
    )
}

async fn rendre_manuel(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<RendreManuel>,
) -> Res<Json<bool>> {
    json(
        st.ent
            .cdi_manuel_rendre_for_actor(s.etablissement_id, s.user_id, &s.role, b)
            .await,
    )
}

async fn manuel_non_rendu(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .cdi_manuel_non_rendu_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn classer_manuel(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .cdi_manuel_classer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn suites_manuels(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<SuiteManuelDto>>> {
    json(
        st.ent
            .cdi_manuels_suites_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn reglage_manuels(State(st): State<AppState>, s: EntSession) -> Res<Json<ReglageManuels>> {
    json(
        st.ent
            .cdi_manuel_reglage_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn regler_manuels(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ReglageManuels>,
) -> Res<StatusCode> {
    st.ent
        .cdi_manuel_regler_for_actor(s.etablissement_id, s.user_id, &s.role, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn campagnes_manuels(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<CampagneManuelsDto>>> {
    json(
        st.ent
            .cdi_manuel_campagnes_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn ouvrir_campagne_manuels(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<NouvelleCampagneManuels>,
) -> Res<Json<Uuid>> {
    json(
        st.ent
            .cdi_manuel_campagne_ouvrir_for_actor(s.etablissement_id, s.user_id, &s.role, b)
            .await,
    )
}

async fn clore_campagne_manuels(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .cdi_manuel_campagne_clore_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn preparer_kits(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<KitsPreparesDto>> {
    json(
        st.ent
            .cdi_manuel_kits_preparer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn annuler_kits(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .cdi_manuel_kits_annuler_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn remettre_kit(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<i64>> {
    json(
        st.ent
            .cdi_manuel_kit_remettre_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn echanges_manuels(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<EchangeManuelDto>>> {
    json(
        st.ent
            .cdi_manuel_echanges_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn demander_accuses(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<i64>> {
    json(
        st.ent
            .cdi_manuel_accuses_demander_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn accuses_manuels(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<AccuseManuelsDto>>> {
    json(
        st.ent
            .cdi_manuel_accuses_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn accuser_manuels(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .cdi_manuel_accuser_for_user(s.etablissement_id, s.user_id, id)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn mes_manuels(State(st): State<AppState>, s: EntSession) -> Res<Json<ManuelsEleveDto>> {
    json(
        st.ent
            .cdi_mes_manuels_for_user(s.etablissement_id, s.user_id)
            .await,
    )
}

async fn manuels_enfant(
    State(st): State<AppState>,
    s: EntSession,
    Path(eleve_id): Path<Uuid>,
) -> Res<Json<ManuelsEleveDto>> {
    json(
        st.ent
            .cdi_manuels_enfant_for_user(s.etablissement_id, s.user_id, eleve_id)
            .await,
    )
}

async fn titres_en_retard(
    State(st): State<AppState>,
    s: EntSession,
    Path(eleve_id): Path<Uuid>,
) -> Res<Json<Vec<String>>> {
    json(
        st.ent
            .cdi_titres_en_retard_for_user(s.etablissement_id, s.user_id, eleve_id)
            .await,
    )
}

async fn avis_a_envoyer(State(st): State<AppState>, s: EntSession) -> Res<Json<AvisAEnvoyerDto>> {
    json(
        st.ent
            .cdi_avis_a_envoyer_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn envoyer_avis(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<EnvoyerAvisCdi>,
) -> Res<Json<i64>> {
    json(
        st.ent
            .cdi_avis_envoyer_for_actor(s.etablissement_id, s.user_id, &s.role, b)
            .await,
    )
}

async fn reglage_avis(State(st): State<AppState>, s: EntSession) -> Res<Json<ReglageAvisCdi>> {
    json(
        st.ent
            .cdi_avis_reglage_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn regler_avis(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ReglageAvisCdi>,
) -> Res<StatusCode> {
    st.ent
        .cdi_avis_regler_for_actor(s.etablissement_id, s.user_id, &s.role, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn ajouter_venues(
    State(state): State<AppState>,
    s: EntSession,
    Json(b): Json<NouvelleVenueCdi>,
) -> Res<(StatusCode, Json<Vec<VenueCdiDto>>)> {
    cree(
        state
            .ent
            .cdi_venues_ajouter_for_actor(s.etablissement_id, s.user_id, &s.role, b)
            .await,
    )
}

async fn pointer_venue(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PointageVenueCdi>,
) -> Res<StatusCode> {
    state
        .ent
        .cdi_venue_pointer_for_actor(s.etablissement_id, s.user_id, &s.role, id, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn pertes(State(state): State<AppState>, s: EntSession) -> Res<Json<Vec<PerteCdiDto>>> {
    json(
        state
            .ent
            .cdi_pertes_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn constater_perte(
    State(state): State<AppState>,
    s: EntSession,
    Json(b): Json<NouvellePerteCdi>,
) -> Res<(StatusCode, Json<PerteCdiDto>)> {
    cree(
        state
            .ent
            .cdi_perte_constater_for_actor(s.etablissement_id, s.user_id, &s.role, b)
            .await,
    )
}

async fn clore_perte(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<IssuePerteCdi>,
) -> Res<StatusCode> {
    state
        .ent
        .cdi_perte_clore_for_actor(s.etablissement_id, s.user_id, &s.role, id, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn recolements(
    State(state): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<RecolementCdiDto>>> {
    json(
        state
            .ent
            .cdi_recolements_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn ouvrir_recolement(
    State(state): State<AppState>,
    s: EntSession,
    Json(b): Json<NouveauRecolementCdi>,
) -> Res<(StatusCode, Json<RecolementCdiDto>)> {
    cree(
        state
            .ent
            .cdi_recolement_ouvrir_for_actor(s.etablissement_id, s.user_id, &s.role, b)
            .await,
    )
}

async fn scanner(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ScanRecolementCdi>,
) -> Res<Json<RecolementCdiDto>> {
    json(
        state
            .ent
            .cdi_recolement_scanner_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                &b.code_barres,
            )
            .await,
    )
}

async fn bilan_recolement(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<BilanRecolementCdi>> {
    json(
        state
            .ent
            .cdi_recolement_bilan_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn clore_recolement(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<CloreRecolementCdi>,
) -> Res<StatusCode> {
    state
        .ent
        .cdi_recolement_clore_for_actor(s.etablissement_id, s.user_id, &s.role, id, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct DesherbageQuery {
    annees: Option<i32>,
}

async fn desherbage(
    State(state): State<AppState>,
    s: EntSession,
    Query(q): Query<DesherbageQuery>,
) -> Res<Json<Vec<PropositionDesherbageCdi>>> {
    json(
        state
            .ent
            .cdi_desherbage_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                q.annees.unwrap_or(5),
            )
            .await,
    )
}

#[derive(Deserialize)]
struct InventaireQuery {
    annee: i32,
}

async fn catalogue_csv(
    State(state): State<AppState>,
    s: EntSession,
) -> Result<impl axum::response::IntoResponse, (StatusCode, String)> {
    let corps = state
        .ent
        .cdi_catalogue_csv_for_actor(s.etablissement_id, s.user_id, &s.role)
        .await
        .map_err(map_db)?;
    Ok((
        [
            (axum::http::header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (
                axum::http::header::CONTENT_DISPOSITION,
                "attachment; filename=\"catalogue-cdi.csv\"",
            ),
            (axum::http::header::CACHE_CONTROL, "private, no-store"),
        ],
        corps,
    ))
}

async fn inventaire_csv(
    State(state): State<AppState>,
    s: EntSession,
    Query(q): Query<InventaireQuery>,
) -> Result<impl axum::response::IntoResponse, (StatusCode, String)> {
    let corps = state
        .ent
        .cdi_inventaire_csv_for_actor(s.etablissement_id, s.user_id, &s.role, q.annee)
        .await
        .map_err(map_db)?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"inventaire-{}.csv\"", q.annee),
            ),
        ],
        corps,
    ))
}

async fn importer(
    State(state): State<AppState>,
    s: EntSession,
    Json(b): Json<ImportCatalogueCdi>,
) -> Res<Json<ResultatImportCdi>> {
    json(
        state
            .ent
            .cdi_importer_for_actor(s.etablissement_id, s.user_id, &s.role, b)
            .await,
    )
}

async fn abonnements(
    State(state): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<AbonnementCdiDto>>> {
    json(
        state
            .ent
            .cdi_abonnements_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn creer_abonnement(
    State(state): State<AppState>,
    s: EntSession,
    Json(b): Json<NouvelAbonnementCdi>,
) -> Res<(StatusCode, Json<AbonnementCdiDto>)> {
    cree(
        state
            .ent
            .cdi_abonnement_creer_for_actor(s.etablissement_id, s.user_id, &s.role, b)
            .await,
    )
}

async fn decider_abonnement(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DecisionAbonnementCdi>,
) -> Res<StatusCode> {
    state
        .ent
        .cdi_abonnement_decider_for_actor(s.etablissement_id, s.user_id, &s.role, id, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn numeros(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<NumeroCdiDto>>> {
    json(
        state
            .ent
            .cdi_numeros_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn ajouter_numero(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AjoutNumeroCdi>,
) -> Res<(StatusCode, Json<NumeroCdiDto>)> {
    cree(
        state
            .ent
            .cdi_numero_ajouter_for_actor(s.etablissement_id, s.user_id, &s.role, id, b)
            .await,
    )
}

async fn numeros_a_traiter(
    State(state): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<NumeroCdiDto>>> {
    json(
        state
            .ent
            .cdi_numeros_a_traiter_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn bulletiner(
    State(state): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<BulletinageCdi>,
) -> Res<Json<ResultatBulletinageCdi>> {
    json(
        state
            .ent
            .cdi_numero_bulletiner_for_actor(s.etablissement_id, s.user_id, &s.role, id, b)
            .await,
    )
}

async fn importer_unimarc(
    State(state): State<AppState>,
    s: EntSession,
    Json(b): Json<ImportUnimarcCdi>,
) -> Res<Json<ResultatImportCdi>> {
    json(
        state
            .ent
            .cdi_importer_unimarc_for_actor(s.etablissement_id, s.user_id, &s.role, b)
            .await,
    )
}
