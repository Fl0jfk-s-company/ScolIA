//! Routes du socle 32, lots ET0–ET1 : espaces de travail des personnels (espace personnel et espaces libres) — dossiers, fichiers à
//! envoi direct à taille signée, versions, corbeille, partages nominatifs, invitations, quota, journal.
//!
//! L'autorité est `ent-db` : chaque commande vérifie le droit D-017 (`espaces.utiliser`, `espaces.creer`, `espaces.partager`)
//! puis le **rôle d'espace** relu en base ; un espace, un dossier ou un fichier hors de portée répond **404** (jamais 403), y
//! compris pour un identifiant d'un autre établissement. Ces routes ne font que traduire HTTP ↔ service ; aucun octet de fichier
//! ne passe par l'API en production (envoi direct vers le magasin à taille signée, téléchargement par lien court de 60 s).
//! L'instant (`Utc::now()`) est lu ici et passé au service, qui n'a pas d'horloge propre.

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use chrono::{NaiveDate, Utc};
use ent_db::espaces::{
    ApercuCorbeilleDossier, Collegue, Contenu, DemandeDepot, DemandePartage, DepotAutorise,
    DossierVue, EspaceDetail, EspaceResume, InvitationsNonVues, LienTelechargement, LigneCorbeille,
    LigneJournal, ModifEspace, NouveauMembre, NouvelEspace, PartageRecu, PartageVue, QuotaEspace,
    ReponseDepot, ResultatDepot, VersionVue,
};
use ent_db::espaces_cours::{
    AncrePossible, CibleAncree, LigneHistoriqueMembre, MembreEffectifVue, ModeRepartition,
    NouveauGroupe, VisibiliteArrivant, FAMILLES_SERVICE,
};
use ent_db::{Acteur, NoteVue};
use ent_db::{
    EleveCasier, EnvoiCasier, ModeConversion, NouvelleRemise, ReglageBureautique, RemiseRecue,
    ResultatConversion,
};
use ent_db::{FichePortfolio, Portfolio, TableauEspaces};
use ent_db::{
    FilCommentaires, NouveauCommentaire, NouveauSignalement, ReglageModeration, ResultatRecherche,
    Signalement,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

/// Plafond du corps de l'envoi local : 64 Mio de fichier, plus une marge de protocole. Le jeton signe la taille exacte.
const CORPS_ENVOI_MAX: usize = 64 * 1024 * 1024 + 1024;

pub fn routes() -> Router<AppState> {
    Router::new()
        // Espaces, annuaire, badge, quota, partagés avec moi (ETR-106, 110, 111, 150 à 152, 260).
        .route("/espaces", get(lister).post(creer))
        .route("/espaces/mon-espace", post(ouvrir_mon_espace))
        .route("/espaces/collegues", get(collegues))
        // Recherche (ETR-117), commentaires, modération et signalements (ET6, ETR-165 à 171).
        .route("/espaces/recherche", get(rechercher))
        .route(
            "/espaces/elements/{element_id}/commentaires",
            get(commentaires).post(commenter),
        )
        .route(
            "/espaces/elements/{element_id}/moderation",
            post(masquer_element),
        )
        .route(
            "/espaces/commentaires/{commentaire_id}/retirer",
            post(retirer_commentaire),
        )
        .route(
            "/espaces/commentaires/{commentaire_id}/moderation",
            post(masquer_commentaire),
        )
        .route(
            "/espaces/{espace_id}/commentaires",
            post(regler_commentaires),
        )
        .route("/espaces/{espace_id}/geles", get(geles))
        .route("/espaces/{espace_id}/geles/{personne_id}", put(geler))
        .route("/espaces/signalements", get(signalements).post(signaler))
        .route(
            "/espaces/signalements/{signalement_id}/traiter",
            post(traiter_signalement),
        )
        .route(
            "/espaces/moderation/reglage",
            get(moderation_reglage).put(moderation_regler),
        )
        // Administration, conservation et portfolio (ET9 à ET11).
        .route("/espaces/administration", get(tableau))
        .route("/espaces/administration/quota-profil", put(quota_profil))
        .route("/espaces/administration/conservation", put(conservation))
        .route("/espaces/administration/lots", post(proposer_lot))
        .route("/espaces/administration/lots/{lot_id}", post(traiter_lot))
        .route(
            "/espaces/administration/contentieux/{contentieux_id}/lever",
            post(lever_contentieux),
        )
        .route("/espaces/{espace_id}/quota-ajuste", put(ajuster_quota))
        .route("/espaces/{espace_id}/contentieux", post(poser_contentieux))
        .route("/espaces/{espace_id}/sans-ouverture", get(sans_ouverture))
        .route("/portfolio", get(portfolio).post(portfolio_verser))
        .route(
            "/portfolio/{portfolio_id}",
            put(portfolio_modifier).delete(portfolio_retirer),
        )
        .route("/portfolio/{portfolio_id}/lien", post(portfolio_lien))
        .route("/portfolio/propositions", post(portfolio_proposer))
        .route(
            "/portfolio/propositions/{proposition_id}",
            post(portfolio_repondre),
        )
        // Casier et distributions (ET7, ETR-200 à 209).
        .route("/espaces/{espace_id}/casier/eleves", get(casier_eleves))
        .route("/espaces/elements/{id}/joindre", post(joindre_element))
        .route("/casier/remises", get(casier_envois).post(casier_remettre))
        .route(
            "/casier/remises/{distribution_id}/retirer",
            post(casier_retirer),
        )
        .route(
            "/casier/remises/{distribution_id}/relancer",
            post(casier_relancer),
        )
        .route("/casier/recu", get(casier_recu))
        // Bureautique (ET5) : conversion éteinte par défaut, mode simulé.
        .route(
            "/bureautique/reglage",
            get(bureautique_reglage).put(bureautique_regler),
        )
        .route("/espaces/elements/{element_id}/conversion", post(convertir))
        .route("/casier/recu/{remise_id}/lien", post(casier_lien))
        .route("/espaces/quota", get(quota))
        .route("/espaces/invitations/non-vues", get(invitations_non_vues))
        .route("/espaces/invitations/vu", post(marquer_vu))
        .route("/espaces/partages/avec-moi", get(partages_avec_moi))
        // Partages nominatifs (ETR-130 à ETR-134).
        .route("/espaces/partages", get(partages_de).post(partager))
        .route("/espaces/partages/{partage_id}", delete(retirer_partage))
        .route("/espaces/partages/{partage_id}/fin", post(modifier_fin))
        .route(
            "/espaces/partages/{partage_id}/quitter",
            post(quitter_partage),
        )
        // Dépôt direct à taille signée (ETR-114, ETR-161) : l'envoi local n'existe qu'en labo.
        .route(
            "/espaces/depots/{reservation_id}/finaliser",
            post(finaliser_depot),
        )
        .route("/espaces/depots/{reservation_id}", delete(annuler_depot))
        .route(
            "/espaces/envoi/{jeton}",
            put(recevoir_envoi_local).layer(DefaultBodyLimit::max(CORPS_ENVOI_MAX)),
        )
        // Dossiers et éléments par identifiant (ETR-112, 118, 120, 122 à 125, 160 à 164).
        .route(
            "/espaces/dossiers/{dossier_id}/renommer",
            post(renommer_dossier),
        )
        .route(
            "/espaces/dossiers/{dossier_id}/deplacer",
            post(deplacer_dossier),
        )
        .route(
            "/espaces/dossiers/{dossier_id}/corbeille",
            post(corbeille_dossier),
        )
        .route("/espaces/dossiers/{dossier_id}/regle", post(regle_dossier))
        .route(
            "/espaces/elements/{element_id}/renommer",
            post(renommer_element),
        )
        .route(
            "/espaces/elements/{element_id}/deplacer",
            post(deplacer_element),
        )
        .route(
            "/espaces/elements/{element_id}/corbeille",
            post(corbeille_element),
        )
        .route(
            "/espaces/elements/{element_id}/versions",
            get(versions).post(demander_version),
        )
        .route(
            "/espaces/elements/{element_id}/versions/{numero}/restaurer",
            post(restaurer_version),
        )
        .route(
            "/espaces/elements/{element_id}/telechargement",
            get(telechargement),
        )
        .route("/espaces/elements/{element_id}/apercu", get(apercu))
        .route("/espaces/corbeille/restaurer", post(restaurer))
        // Un espace par identifiant.
        .route("/espaces/{espace_id}", get(detail).patch(modifier))
        .route("/espaces/{espace_id}/contenu", get(contenu))
        .route("/espaces/{espace_id}/notes", post(creer_note))
        .route(
            "/espaces/elements/{element_id}/note",
            get(lire_note).put(modifier_note),
        )
        .route("/espaces/{espace_id}/journal", get(journal))
        .route("/espaces/{espace_id}/membres", post(ajouter_membre))
        .route(
            "/espaces/{espace_id}/membres/{personne_id}",
            delete(retirer_membre),
        )
        .route("/espaces/{espace_id}/quitter", post(quitter))
        .route("/espaces/{espace_id}/transfert", post(transferer))
        .route("/espaces/{espace_id}/dossiers", post(creer_dossier))
        .route("/espaces/{espace_id}/depots", post(demander_depot))
        .route(
            "/espaces/{espace_id}/corbeille",
            get(corbeille_lister).delete(vider_corbeille),
        )
        // Espaces de cours (lot ET2 : ETR-101, 102, 108, 109, 140 à 147).
        .route("/espaces/{espace_id}/cours/ouvrir", post(cours_ouvrir))
        .route("/espaces/{espace_id}/cours/archiver", post(cours_archiver))
        .route("/espaces/{espace_id}/cours/rouvrir", post(cours_rouvrir))
        .route(
            "/espaces/{espace_id}/cours/membres",
            get(cours_membres).post(cours_membre_ajouter),
        )
        .route(
            "/espaces/{espace_id}/cours/membres/historique",
            get(cours_historique),
        )
        .route(
            "/espaces/{espace_id}/cours/membres/{personne_id}",
            delete(cours_membre_retirer),
        )
        .route(
            "/espaces/{espace_id}/cours/membres/{personne_id}/role",
            post(cours_membre_role),
        )
        .route(
            "/espaces/{espace_id}/cours/transfert",
            post(cours_transferer),
        )
        .route(
            "/espaces/{espace_id}/cours/arrivants",
            post(cours_arrivants),
        )
        .route(
            "/espaces/{espace_id}/cours/reconduire",
            post(cours_reconduire),
        )
        // Groupes d'élèves dans un espace de cours (lot ET3 : ETR-103, ETR-104).
        .route("/espaces/{espace_id}/groupes/apercu", post(groupes_apercu))
        .route("/espaces/{espace_id}/groupes", post(groupes_creer))
        .route("/espaces/ancres", get(ancres).post(ancre_creer))
        .route("/espaces/projets", post(projet_creer))
}

// ───────────────────────── Espaces de cours (ET2) ─────────────────────────

#[derive(Debug, Deserialize, Default)]
struct Ouverture {
    #[serde(default)]
    date: Option<NaiveDate>,
}

async fn cours_ouvrir(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    body: Option<Json<Ouverture>>,
) -> Res<Json<NaiveDate>> {
    let o = body.map(|Json(o)| o).unwrap_or_default();
    s.ent
        .espaces_cours_ouvrir(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            o.date,
            Utc::now(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn cours_archiver(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .espaces_cours_archiver(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn cours_rouvrir(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .espaces_cours_rouvrir(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn cours_membres(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<MembreEffectifVue>>> {
    s.ent
        .espaces_cours_membres(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

async fn cours_historique(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<LigneHistoriqueMembre>>> {
    s.ent
        .espaces_cours_historique_membres(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

async fn cours_membre_ajouter(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(m): Json<NouveauMembre>,
) -> Res<StatusCode> {
    s.ent
        .espaces_cours_membre_ajouter(se.etablissement_id, se.user_id, &se.role, id, m, Utc::now())
        .await
        .map(|_| StatusCode::CREATED)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct MotifRetrait {
    motif: String,
}

async fn cours_membre_retirer(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, personne)): Path<(Uuid, Uuid)>,
    Query(m): Query<MotifRetrait>,
) -> Res<StatusCode> {
    s.ent
        .espaces_cours_membre_retirer(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            personne,
            &m.motif,
            Utc::now(),
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct NouveauRole {
    role: ent_db::espaces::RoleEspace,
}

async fn cours_membre_role(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, personne)): Path<(Uuid, Uuid)>,
    Json(r): Json<NouveauRole>,
) -> Res<StatusCode> {
    s.ent
        .espaces_cours_membre_role(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            personne,
            r.role,
            Utc::now(),
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct VersPersonne {
    personne_id: Uuid,
}

async fn cours_transferer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(v): Json<VersPersonne>,
) -> Res<StatusCode> {
    s.ent
        .espaces_cours_transferer(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            v.personne_id,
            Utc::now(),
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct ArrivantsBody {
    depuis_arrivee: bool,
}

async fn cours_arrivants(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ArrivantsBody>,
) -> Res<StatusCode> {
    let v = if b.depuis_arrivee {
        VisibiliteArrivant::DepuisArrivee
    } else {
        VisibiliteArrivant::DepuisRentree
    };
    s.ent
        .espaces_cours_visibilite_arrivant(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            v,
            Utc::now(),
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct Reconduction {
    source_id: Uuid,
}

async fn cours_reconduire(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(r): Json<Reconduction>,
) -> Res<Json<usize>> {
    s.ent
        .espaces_cours_reconduire(
            se.etablissement_id,
            se.user_id,
            &se.role,
            r.source_id,
            id,
            Utc::now(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

// ───────────────────────── Espaces ─────────────────────────

async fn lister(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<EspaceResume>>> {
    s.ent
        .espaces_lister(se.etablissement_id, se.user_id, &se.role, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

async fn ouvrir_mon_espace(State(s): State<AppState>, se: EntSession) -> Res<Json<EspaceResume>> {
    s.ent
        .espaces_ouvrir_mon_espace(se.etablissement_id, se.user_id, &se.role, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

async fn creer(
    State(s): State<AppState>,
    se: EntSession,
    Json(n): Json<NouvelEspace>,
) -> Res<(StatusCode, Json<EspaceResume>)> {
    s.ent
        .espaces_creer_libre(se.etablissement_id, se.user_id, &se.role, n, Utc::now())
        .await
        .map(|e| (StatusCode::CREATED, Json(e)))
        .map_err(map_db)
}

async fn detail(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<EspaceDetail>> {
    s.ent
        .espaces_detail(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

async fn modifier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(m): Json<ModifEspace>,
) -> Res<Json<EspaceResume>> {
    s.ent
        .espaces_modifier(se.etablissement_id, se.user_id, &se.role, id, m, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct Recherche {
    q: String,
}

async fn collegues(
    State(s): State<AppState>,
    se: EntSession,
    Query(r): Query<Recherche>,
) -> Res<Json<Vec<Collegue>>> {
    s.ent
        .espaces_chercher_collegues(se.etablissement_id, se.user_id, &se.role, &r.q, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

async fn quota(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<QuotaEspace>>> {
    s.ent
        .espaces_quota(se.etablissement_id, se.user_id, &se.role, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

async fn invitations_non_vues(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<InvitationsNonVues>> {
    s.ent
        .espaces_invitations_non_vues(se.etablissement_id, se.user_id, &se.role, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Debug, Deserialize, Default)]
struct Vu {
    #[serde(default)]
    espace_id: Option<Uuid>,
    #[serde(default)]
    partage_id: Option<Uuid>,
}

async fn marquer_vu(
    State(s): State<AppState>,
    se: EntSession,
    body: Option<Json<Vu>>,
) -> Res<Json<i64>> {
    let v = body.map(|Json(v)| v).unwrap_or_default();
    s.ent
        .espaces_marquer_vu(
            se.etablissement_id,
            se.user_id,
            &se.role,
            v.espace_id,
            v.partage_id,
            Utc::now(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn journal(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<Limite>,
) -> Res<Json<Vec<LigneJournal>>> {
    s.ent
        .espaces_journal(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            q.limite.unwrap_or(100),
            Utc::now(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct Limite {
    #[serde(default)]
    limite: Option<i64>,
}

// ───────────────────────── Membres ─────────────────────────

async fn ajouter_membre(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(m): Json<NouveauMembre>,
) -> Res<StatusCode> {
    s.ent
        .espaces_membre_ajouter(se.etablissement_id, se.user_id, &se.role, id, m, Utc::now())
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn retirer_membre(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, personne)): Path<(Uuid, Uuid)>,
) -> Res<StatusCode> {
    s.ent
        .espaces_membre_retirer(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            personne,
            Utc::now(),
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn quitter(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .espaces_quitter(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct Transfert {
    vers_personne_id: Uuid,
}

async fn transferer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(t): Json<Transfert>,
) -> Res<StatusCode> {
    s.ent
        .espaces_transferer_animation(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            t.vers_personne_id,
            Utc::now(),
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

// ───────────────────────── Dossiers et contenu ─────────────────────────

#[derive(Debug, Deserialize)]
struct DossierQuery {
    #[serde(default)]
    dossier_id: Option<Uuid>,
}

async fn contenu(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<DossierQuery>,
) -> Res<Json<Contenu>> {
    s.ent
        .espaces_parcourir(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            q.dossier_id,
            Utc::now(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct NouveauDossier {
    #[serde(default)]
    parent_id: Option<Uuid>,
    nom: String,
}

async fn creer_dossier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(n): Json<NouveauDossier>,
) -> Res<(StatusCode, Json<DossierVue>)> {
    s.ent
        .espaces_dossier_creer(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            n.parent_id,
            &n.nom,
            Utc::now(),
        )
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct NouvelleNote {
    nature: String,
    nom: String,
    dossier_id: Option<Uuid>,
    url: Option<String>,
    texte: Option<String>,
}

async fn creer_note(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(n): Json<NouvelleNote>,
) -> Res<(StatusCode, Json<NoteVue>)> {
    s.ent
        .espaces_note_creer(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            n.dossier_id,
            &n.nature,
            &n.nom,
            n.url.as_deref(),
            n.texte.as_deref(),
            Utc::now(),
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn lire_note(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<NoteVue>> {
    s.ent
        .espaces_note_lire(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct ContenuNote {
    url: Option<String>,
    texte: Option<String>,
}

async fn modifier_note(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<ContenuNote>,
) -> Res<StatusCode> {
    s.ent
        .espaces_note_modifier(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            c.url.as_deref(),
            c.texte.as_deref(),
            Utc::now(),
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct Renommage {
    nom: String,
}

#[derive(Debug, Deserialize)]
struct Deplacement {
    #[serde(default)]
    vers: Option<Uuid>,
}

async fn renommer_dossier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(r): Json<Renommage>,
) -> Res<StatusCode> {
    s.ent
        .espaces_dossier_renommer(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            &r.nom,
            Utc::now(),
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn deplacer_dossier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<Deplacement>,
) -> Res<StatusCode> {
    s.ent
        .espaces_dossier_deplacer(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            d.vers,
            Utc::now(),
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

#[derive(Debug, Deserialize, Default)]
struct Confirmation {
    #[serde(default)]
    confirmer: bool,
}

async fn corbeille_dossier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    body: Option<Json<Confirmation>>,
) -> Res<Json<ApercuCorbeilleDossier>> {
    let confirmer = body.map(|Json(c)| c.confirmer).unwrap_or(false);
    s.ent
        .espaces_dossier_corbeille(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            confirmer,
            Utc::now(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn renommer_element(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(r): Json<Renommage>,
) -> Res<StatusCode> {
    s.ent
        .espaces_element_renommer(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            &r.nom,
            Utc::now(),
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn deplacer_element(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<Deplacement>,
) -> Res<StatusCode> {
    s.ent
        .espaces_element_deplacer(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            d.vers,
            Utc::now(),
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn corbeille_element(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .espaces_element_corbeille(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

// ───────────────────────── Dépôts, versions, téléchargement ─────────────────────────

/// Demande de dépôt : 200 avec l'URL d'envoi à taille signée, ou **409** « nom déjà pris » avec la proposition (jamais d'écrasement).
async fn demander_depot(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<DemandeDepot>,
) -> Res<Response> {
    let r = s
        .ent
        .espaces_demander_depot(se.etablissement_id, se.user_id, &se.role, id, d, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(match r {
        ReponseDepot::Autorise(_) => (StatusCode::OK, Json(r)).into_response(),
        ReponseDepot::NomDejaPris { .. } => (StatusCode::CONFLICT, Json(r)).into_response(),
    })
}

#[derive(Debug, Deserialize)]
struct DemandeVersion {
    taille: i64,
    #[serde(default)]
    mime: Option<String>,
    #[serde(default)]
    commentaire: Option<String>,
}

async fn demander_version(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<DemandeVersion>,
) -> Res<Json<DepotAutorise>> {
    s.ent
        .espaces_demander_version(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            d.taille,
            d.mime,
            d.commentaire,
            Utc::now(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn finaliser_depot(
    State(s): State<AppState>,
    se: EntSession,
    Path(reservation): Path<Uuid>,
) -> Res<Json<ResultatDepot>> {
    s.ent
        .espaces_finaliser_depot(
            se.etablissement_id,
            se.user_id,
            &se.role,
            reservation,
            Utc::now(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn annuler_depot(
    State(s): State<AppState>,
    se: EntSession,
    Path(reservation): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .espaces_annuler_depot(
            se.etablissement_id,
            se.user_id,
            &se.role,
            reservation,
            Utc::now(),
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

/// Envoi en **mode local** (labo) : jeton signé (taille comprise) lié à la session ; le corps doit avoir exactement la taille
/// signée (en-tête `Content-Length` compris). En production, le navigateur envoie directement au magasin S3 (taille signée).
async fn recevoir_envoi_local(
    State(s): State<AppState>,
    se: EntSession,
    Path(jeton): Path<String>,
    headers: axum::http::HeaderMap,
    corps: Bytes,
) -> Res<StatusCode> {
    use ent_db::presign::{now_unix, PresignError};
    let claims = s
        .ent
        .presigner()
        .verify_upload_local(&jeton, now_unix())
        .map_err(|e| match e {
            PresignError::Expired => (StatusCode::GONE, "Lien d'envoi expiré.".to_string()),
            PresignError::Disabled => (StatusCode::NOT_FOUND, "Introuvable.".to_string()),
            _ => (StatusCode::FORBIDDEN, "Lien d'envoi invalide.".to_string()),
        })?;
    if claims.user_id != se.user_id || claims.etablissement_id != se.etablissement_id {
        return Err((StatusCode::FORBIDDEN, "Lien d'envoi invalide.".into()));
    }
    // L'en-tête annoncé doit égaler la taille signée (comme le fait le fournisseur S3).
    let annonce = headers
        .get(axum::http::header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok());
    if annonce != Some(claims.taille) {
        return Err((
            StatusCode::PAYLOAD_TOO_LARGE,
            "La taille annoncée ne correspond pas à la taille signée.".into(),
        ));
    }
    s.ent
        .espaces_recevoir_envoi_local(
            se.etablissement_id,
            se.user_id,
            &claims.key,
            claims.taille,
            corps.to_vec(),
            Utc::now(),
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn versions(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<VersionVue>>> {
    s.ent
        .espaces_versions(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

async fn restaurer_version(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, numero)): Path<(Uuid, i32)>,
) -> Res<Json<ResultatDepot>> {
    s.ent
        .espaces_version_restaurer(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            numero,
            Utc::now(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct VersionQuery {
    #[serde(default)]
    version: Option<i32>,
}

async fn telechargement(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<VersionQuery>,
) -> Res<Json<LienTelechargement>> {
    s.ent
        .espaces_lien_telechargement(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            q.version,
            Utc::now(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

/// Aperçu minimal (ET1) : lien court servi en ligne pour les types sûrs ; les autres restent en téléchargement.
async fn apercu(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<VersionQuery>,
) -> Res<Json<LienTelechargement>> {
    s.ent
        .espaces_lien_apercu(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            q.version,
            Utc::now(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

// ───────────────────────── Corbeille ─────────────────────────

async fn corbeille_lister(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<LigneCorbeille>>> {
    s.ent
        .espaces_corbeille_lister(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct Restauration {
    genre: String,
    id: Uuid,
}

async fn restaurer(
    State(s): State<AppState>,
    se: EntSession,
    Json(r): Json<Restauration>,
) -> Res<StatusCode> {
    s.ent
        .espaces_restaurer(
            se.etablissement_id,
            se.user_id,
            &se.role,
            &r.genre,
            r.id,
            Utc::now(),
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn vider_corbeille(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<(usize, usize)>> {
    s.ent
        .espaces_vider_corbeille(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

// ───────────────────────── Partages ─────────────────────────

async fn partager(
    State(s): State<AppState>,
    se: EntSession,
    Json(d): Json<DemandePartage>,
) -> Res<(StatusCode, Json<Vec<PartageVue>>)> {
    s.ent
        .espaces_partager(se.etablissement_id, se.user_id, &se.role, d, Utc::now())
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct CibleQuery {
    #[serde(default)]
    element_id: Option<Uuid>,
    #[serde(default)]
    dossier_id: Option<Uuid>,
}

async fn partages_de(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<CibleQuery>,
) -> Res<Json<Vec<PartageVue>>> {
    s.ent
        .espaces_partages_de(
            se.etablissement_id,
            se.user_id,
            &se.role,
            q.element_id,
            q.dossier_id,
            Utc::now(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn partages_avec_moi(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<Vec<PartageRecu>>> {
    s.ent
        .espaces_partages_avec_moi(se.etablissement_id, se.user_id, &se.role, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

async fn retirer_partage(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .espaces_partage_retirer(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct FinPartage {
    #[serde(default)]
    fin: Option<NaiveDate>,
}

async fn modifier_fin(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(f): Json<FinPartage>,
) -> Res<StatusCode> {
    s.ent
        .espaces_partage_modifier_fin(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            f.fin,
            Utc::now(),
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn quitter_partage(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .espaces_partage_quitter(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

// ───────────────────────── Règles de dossier (lot ET3) ─────────────────────────

#[derive(Debug, Deserialize)]
struct ReglePosee {
    regle: String,
}

async fn regle_dossier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(r): Json<ReglePosee>,
) -> Res<StatusCode> {
    s.ent
        .espaces_dossier_regle(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            &r.regle,
            Utc::now(),
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct ApercuGroupes {
    nombre: usize,
    mode: ModeRepartition,
}

async fn groupes_apercu(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ApercuGroupes>,
) -> Res<Json<Vec<Vec<MembreEffectifVue>>>> {
    s.ent
        .espaces_groupes_apercu(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            b.nombre,
            b.mode,
            Utc::now(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn groupes_creer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(g): Json<Vec<NouveauGroupe>>,
) -> Res<(StatusCode, Json<Vec<Uuid>>)> {
    s.ent
        .espaces_groupes_creer(se.etablissement_id, se.user_id, &se.role, id, g, Utc::now())
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", content = "id", rename_all = "snake_case")]
enum CibleAncreeCorps {
    Classe(Uuid),
    Equipe(Uuid),
    Service(String),
    Instance(Uuid),
}

#[derive(Debug, Deserialize)]
struct AncreCorps {
    #[serde(flatten)]
    cible: CibleAncreeCorps,
    libelle: Option<String>,
}

async fn ancres(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<AncrePossible>>> {
    s.ent
        .espaces_ancres_possibles(se.etablissement_id, se.user_id, &se.role, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

async fn ancre_creer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<AncreCorps>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let cible = match b.cible {
        CibleAncreeCorps::Classe(i) => CibleAncree::Classe(i),
        CibleAncreeCorps::Equipe(i) => CibleAncree::Equipe(i),
        CibleAncreeCorps::Instance(i) => CibleAncree::Instance(i),
        CibleAncreeCorps::Service(f) => CibleAncree::Service(
            FAMILLES_SERVICE
                .iter()
                .find(|x| x.0 == f)
                .map(|x| x.0)
                .ok_or((StatusCode::BAD_REQUEST, "Service inconnu.".to_string()))?,
        ),
    };
    s.ent
        .espaces_ancre_creer(
            se.etablissement_id,
            se.user_id,
            &se.role,
            cible,
            b.libelle,
            Utc::now(),
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct ProjetCorps {
    libelle: String,
}

async fn projet_creer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ProjetCorps>,
) -> Res<(StatusCode, Json<Uuid>)> {
    s.ent
        .espaces_projet_creer(
            se.etablissement_id,
            se.user_id,
            &se.role,
            &b.libelle,
            Utc::now(),
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

// ───────────────────────── Casier et distributions (ET7) ─────────────────────────

async fn casier_eleves(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<EleveCasier>>> {
    s.ent
        .casier_eleves(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

/// ET8 : joindre un document d'un espace à sa remise (`remise`, l'élève) ou à un message (`message`). La pièce est une copie figée ; les droits du module qui reçoit s'appliquent aussi.
#[derive(Deserialize)]
struct JoindreElement {
    vers: String,
    cible_id: Uuid,
}

async fn joindre_element(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(j): Json<JoindreElement>,
) -> Res<StatusCode> {
    let a = Acteur {
        etablissement_id: se.etablissement_id,
        user_id: se.user_id,
        role: &se.role,
    };
    let maintenant = Utc::now();
    let r = match j.vers.as_str() {
        "remise" => s
            .ent
            .espaces_joindre_a_la_remise(&a, id, j.cible_id, maintenant)
            .await
            .map(|_| ()),
        "message" => s
            .ent
            .espaces_joindre_au_message(
                se.etablissement_id,
                se.user_id,
                &se.role,
                id,
                j.cible_id,
                maintenant,
            )
            .await
            .map(|_| ()),
        _ => return Err((StatusCode::BAD_REQUEST, "Destination inconnue.".into())),
    };
    r.map(|_| StatusCode::CREATED).map_err(map_db)
}

async fn casier_remettre(
    State(s): State<AppState>,
    se: EntSession,
    Json(n): Json<NouvelleRemise>,
) -> Res<(StatusCode, Json<Uuid>)> {
    s.ent
        .casier_remettre(se.etablissement_id, se.user_id, &se.role, n, Utc::now())
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn casier_envois(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<EnvoiCasier>>> {
    s.ent
        .casier_envois(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Debug, Deserialize, Default)]
struct RetraitCasier {
    #[serde(default)]
    remise_id: Option<Uuid>,
}

async fn casier_retirer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    body: Option<Json<RetraitCasier>>,
) -> Res<StatusCode> {
    let remise = body.map(|b| b.0.remise_id).unwrap_or_default();
    s.ent
        .casier_retirer(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            remise,
            Utc::now(),
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn casier_relancer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<usize>> {
    s.ent
        .casier_relancer(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct QuelEnfant {
    #[serde(default)]
    enfant: Option<Uuid>,
}

async fn casier_recu(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<QuelEnfant>,
) -> Res<Json<Vec<RemiseRecue>>> {
    s.ent
        .casier_recu(
            se.etablissement_id,
            se.user_id,
            &se.role,
            q.enfant,
            Utc::now(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn casier_lien(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<QuelEnfant>,
) -> Res<Json<LienTelechargement>> {
    s.ent
        .casier_lien(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            q.enfant,
            Utc::now(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

// ───────────────────────── Bureautique (ET5) ─────────────────────────

async fn bureautique_reglage(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<ReglageBureautique>> {
    s.ent
        .bureautique_reglage(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct Conversion {
    conversion: ModeConversion,
}

async fn bureautique_regler(
    State(s): State<AppState>,
    se: EntSession,
    Json(c): Json<Conversion>,
) -> Res<StatusCode> {
    s.ent
        .bureautique_regler(
            se.etablissement_id,
            se.user_id,
            &se.role,
            c.conversion,
            Utc::now(),
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn convertir(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ResultatConversion>> {
    s.ent
        .bureautique_convertir(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

// ───────────────────────── Recherche, commentaires, modération (ET6) ─────────────────────────

#[derive(Debug, Deserialize)]
struct RechercheTexte {
    q: String,
}

#[derive(Debug, Deserialize)]
struct Moderation {
    /// Absent : rétablir.
    #[serde(default)]
    motif: Option<String>,
}

#[derive(Debug, Deserialize)]
struct OuvertureCommentaires {
    ouverts: bool,
}

#[derive(Debug, Deserialize)]
struct Gel {
    gele: bool,
}

#[derive(Debug, Deserialize)]
struct Decision {
    decision: String,
}

#[derive(Debug, Deserialize)]
struct MotsAlerte {
    mots_alerte: String,
}

async fn rechercher(
    State(s): State<AppState>,
    se: EntSession,
    Query(r): Query<RechercheTexte>,
) -> Res<Json<Vec<ResultatRecherche>>> {
    s.ent
        .espaces_rechercher(se.etablissement_id, se.user_id, &se.role, &r.q, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

async fn commentaires(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<FilCommentaires>> {
    s.ent
        .espaces_commentaires(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

async fn commenter(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(n): Json<NouveauCommentaire>,
) -> Res<(StatusCode, Json<Uuid>)> {
    s.ent
        .espaces_commenter(se.etablissement_id, se.user_id, &se.role, id, n, Utc::now())
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn retirer_commentaire(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .espaces_commentaire_retirer(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn masquer_commentaire(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(m): Json<Moderation>,
) -> Res<StatusCode> {
    s.ent
        .espaces_commentaire_masquer(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            m.motif,
            Utc::now(),
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn masquer_element(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(m): Json<Moderation>,
) -> Res<StatusCode> {
    s.ent
        .espaces_element_masquer(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            m.motif,
            Utc::now(),
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn regler_commentaires(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(o): Json<OuvertureCommentaires>,
) -> Res<StatusCode> {
    s.ent
        .espaces_commentaires_regler(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            o.ouverts,
            Utc::now(),
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn geles(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<Uuid>>> {
    s.ent
        .espaces_geles(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

async fn geler(
    State(s): State<AppState>,
    se: EntSession,
    Path((espace, personne)): Path<(Uuid, Uuid)>,
    Json(g): Json<Gel>,
) -> Res<StatusCode> {
    s.ent
        .espaces_membre_geler(
            se.etablissement_id,
            se.user_id,
            &se.role,
            espace,
            personne,
            g.gele,
            Utc::now(),
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn signaler(
    State(s): State<AppState>,
    se: EntSession,
    Json(n): Json<NouveauSignalement>,
) -> Res<StatusCode> {
    s.ent
        .espaces_signaler(se.etablissement_id, se.user_id, &se.role, n, Utc::now())
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn signalements(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<Signalement>>> {
    s.ent
        .espaces_signalements(se.etablissement_id, se.user_id, &se.role, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

async fn traiter_signalement(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<Decision>,
) -> Res<StatusCode> {
    s.ent
        .espaces_signalement_traiter(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            &d.decision,
            Utc::now(),
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn moderation_reglage(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<ReglageModeration>> {
    s.ent
        .espaces_moderation_reglage(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn moderation_regler(
    State(s): State<AppState>,
    se: EntSession,
    Json(m): Json<MotsAlerte>,
) -> Res<StatusCode> {
    s.ent
        .espaces_moderation_regler(
            se.etablissement_id,
            se.user_id,
            &se.role,
            &m.mots_alerte,
            Utc::now(),
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

// ───────────────────────── Administration, conservation (ET9, ET11) ─────────────────────────

#[derive(Debug, Deserialize)]
struct QuotaProfilReq {
    profil: String,
    gio: i64,
}

#[derive(Debug, Deserialize)]
struct Gio {
    gio: i64,
}

#[derive(Debug, Deserialize)]
struct Mois {
    mois: i32,
}

#[derive(Debug, Deserialize)]
struct Lot {
    espaces: Vec<Uuid>,
}

#[derive(Debug, Deserialize)]
struct Validation {
    valider: bool,
}

#[derive(Debug, Deserialize)]
struct Motif {
    motif: String,
}

#[derive(Debug, Deserialize)]
struct Periode {
    jours: i64,
}

async fn tableau(State(s): State<AppState>, se: EntSession) -> Res<Json<TableauEspaces>> {
    s.ent
        .espaces_tableau(se.etablissement_id, se.user_id, &se.role, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

async fn quota_profil(
    State(s): State<AppState>,
    se: EntSession,
    Json(q): Json<QuotaProfilReq>,
) -> Res<StatusCode> {
    s.ent
        .espaces_quota_profil_regler(
            se.etablissement_id,
            se.user_id,
            &se.role,
            &q.profil,
            q.gio,
            Utc::now(),
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn ajuster_quota(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(q): Json<Gio>,
) -> Res<StatusCode> {
    s.ent
        .espaces_quota_ajuster(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            q.gio,
            Utc::now(),
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn conservation(
    State(s): State<AppState>,
    se: EntSession,
    Json(m): Json<Mois>,
) -> Res<StatusCode> {
    s.ent
        .espaces_conservation_regler(
            se.etablissement_id,
            se.user_id,
            &se.role,
            m.mois,
            Utc::now(),
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn poser_contentieux(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(m): Json<Motif>,
) -> Res<StatusCode> {
    s.ent
        .espaces_contentieux_poser(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            &m.motif,
            Utc::now(),
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn lever_contentieux(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .espaces_contentieux_lever(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn proposer_lot(
    State(s): State<AppState>,
    se: EntSession,
    Json(l): Json<Lot>,
) -> Res<(StatusCode, Json<Uuid>)> {
    s.ent
        .espaces_lot_proposer(
            se.etablissement_id,
            se.user_id,
            &se.role,
            l.espaces,
            Utc::now(),
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn traiter_lot(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(v): Json<Validation>,
) -> Res<Json<u64>> {
    s.ent
        .espaces_lot_traiter(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            v.valider,
            Utc::now(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn sans_ouverture(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Query(p): Query<Periode>,
) -> Res<Json<Vec<String>>> {
    s.ent
        .espaces_eleves_sans_ouverture(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            p.jours,
            Utc::now(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

// ───────────────────────── Portfolio (ET10) ─────────────────────────

#[derive(Debug, Deserialize)]
struct QuelEleve {
    eleve: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
struct Versement {
    element_id: Uuid,
    #[serde(flatten)]
    fiche: FichePortfolio,
}

#[derive(Debug, Deserialize)]
struct Proposition {
    element_id: Uuid,
    eleve_id: Uuid,
    #[serde(default)]
    message: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Reponse {
    accepter: bool,
}

async fn portfolio(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<QuelEleve>,
) -> Res<Json<Portfolio>> {
    s.ent
        .portfolio_voir(
            se.etablissement_id,
            se.user_id,
            &se.role,
            q.eleve,
            Utc::now(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn portfolio_verser(
    State(s): State<AppState>,
    se: EntSession,
    Json(v): Json<Versement>,
) -> Res<(StatusCode, Json<Uuid>)> {
    s.ent
        .portfolio_verser(
            se.etablissement_id,
            se.user_id,
            &se.role,
            v.element_id,
            v.fiche,
            Utc::now(),
        )
        .await
        .map(|id| (StatusCode::CREATED, Json(id)))
        .map_err(map_db)
}

async fn portfolio_modifier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(f): Json<FichePortfolio>,
) -> Res<StatusCode> {
    s.ent
        .portfolio_modifier(se.etablissement_id, se.user_id, &se.role, id, f)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn portfolio_retirer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .portfolio_retirer(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn portfolio_lien(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<QuelEleve>,
) -> Res<Json<LienTelechargement>> {
    s.ent
        .portfolio_lien(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            q.eleve,
            Utc::now(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn portfolio_proposer(
    State(s): State<AppState>,
    se: EntSession,
    Json(p): Json<Proposition>,
) -> Res<StatusCode> {
    s.ent
        .portfolio_proposer(
            se.etablissement_id,
            se.user_id,
            &se.role,
            p.element_id,
            p.eleve_id,
            p.message,
            Utc::now(),
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn portfolio_repondre(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(r): Json<Reponse>,
) -> Res<StatusCode> {
    s.ent
        .portfolio_repondre(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            r.accepter,
            Utc::now(),
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}
