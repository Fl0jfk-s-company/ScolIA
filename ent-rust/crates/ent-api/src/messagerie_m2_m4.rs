//! Routes HTTP de la messagerie, lots M2 (matrice et destinataires) et M4 (écrire mieux) : `docs/socles/16_MESSAGERIE.md`
//! §8, §19.2. Préfixe `/messagerie`.
//!
//! Aucune règle ici : droits, matrice, exclusions agrégées, aperçu à empreinte, délais de correction et de retrait,
//! brouillons personnels et cloisonnement sont dans `ent-db` (`msg_m2.rs`, `msg_m4.rs`). Les routes lisent la session,
//! relaient le corps et traduisent l'erreur par `map_db`.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use domain_eleve::RepondreFil;
use ent_db::msg_matrice::{AeshVersFamille, EleveVersEleve, ReglagesMatrice};
use ent_db::{
    ApercuDestinataires, ApercuLot, BrouillonSaisie, BrouillonVu, ModeleVu, PorteeModele,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::dto::MessageDto;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        // M2 : les sept réglages, l'aperçu des destinataires, la séparation d'un fil.
        .route("/messagerie/matrice", get(matrice).put(matrice_definir))
        .route(
            "/messagerie/eleves/{eleve_id}/destinataires",
            get(apercu_destinataires),
        )
        .route("/messagerie/fils/{fil_id}/separer", post(separer))
        // M4 : lots individuels, modèles, programmation, correction et retrait, brouillons, fusion et scission.
        .route("/messagerie/lots/apercu", post(lot_apercu))
        .route("/messagerie/lots/{lot_id}/confirmer", post(lot_confirmer))
        .route("/messagerie/modeles", get(modeles).post(modele_creer))
        .route(
            "/messagerie/fils/{fil_id}/repondre-programme",
            post(repondre_programme),
        )
        .route("/messagerie/fils/{fil_id}/fusionner", post(fusionner))
        .route("/messagerie/fils/{fil_id}/scinder", post(scinder))
        // Cartes d'action (MSG-116) et réponse d'absence (CM-39).
        .route("/messagerie/fils/{fil_id}/contexte", get(contexte_fil))
        .route(
            "/messagerie/messages/{message_id}/actions",
            post(joindre_action),
        )
        .route("/messagerie/messages/{message_id}/corriger", post(corriger))
        .route("/messagerie/messages/{message_id}/retirer", post(retirer))
        .route(
            "/messagerie/brouillons",
            get(brouillons).post(brouillon_enregistrer),
        )
        .route(
            "/messagerie/brouillons/{brouillon_id}",
            delete(brouillon_supprimer),
        )
        .route(
            "/messagerie/brouillons/{brouillon_id}/envoyer",
            post(brouillon_envoyer),
        )
}

// ───────────────────────────── Corps et réponses ─────────────────────────────

#[derive(Debug, Deserialize)]
struct MatriceBody {
    familles_vers_professeurs: bool,
    familles_vers_direction: bool,
    eleves_vers_professeurs: bool,
    /// `non`, `delegues` ou `classe`.
    eleves_vers_eleves: String,
    /// `non`, `repondre` ou `ouvrir`.
    aesh_vers_familles: String,
    secretariat_vers_majeurs: bool,
    pieces_familles: bool,
}

#[derive(Debug, Deserialize)]
struct SeparerBody {
    comptes: Vec<Uuid>,
}

#[derive(Debug, Deserialize)]
struct LotApercuBody {
    eleves: Vec<Uuid>,
    sujet: String,
    corps: String,
}

#[derive(Debug, Deserialize)]
struct LotConfirmerBody {
    sujet: String,
    corps: String,
}

#[derive(Debug, Deserialize)]
struct ModeleBody {
    titre: String,
    sujet: String,
    corps: String,
    /// `personnel`, `boite` (avec `boite_id`) ou `etablissement`.
    portee: String,
    boite_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
struct ProgrammeBody {
    corps: String,
    programme_le: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
struct FusionBody {
    absorbe: Uuid,
}

#[derive(Debug, Deserialize)]
struct ScinderBody {
    a_partir_du_message: Uuid,
    nouveau_sujet: String,
}

#[derive(Debug, Deserialize)]
struct CorrigerBody {
    corps: String,
}

#[derive(Debug, Deserialize)]
struct RetirerBody {
    motif_code: Option<String>,
}

#[derive(Debug, Deserialize)]
struct BrouillonBody {
    /// Présent : mise à jour de ce brouillon.
    id: Option<Uuid>,
    fil_id: Option<Uuid>,
    eleve_id: Option<Uuid>,
    #[serde(default)]
    sujet: String,
    #[serde(default)]
    corps: String,
}

#[derive(Debug, Serialize)]
struct MatriceDto {
    familles_vers_professeurs: bool,
    familles_vers_direction: bool,
    eleves_vers_professeurs: bool,
    eleves_vers_eleves: &'static str,
    aesh_vers_familles: &'static str,
    secretariat_vers_majeurs: bool,
    pieces_familles: bool,
}

impl From<ReglagesMatrice> for MatriceDto {
    fn from(r: ReglagesMatrice) -> Self {
        Self {
            familles_vers_professeurs: r.familles_vers_professeurs,
            familles_vers_direction: r.familles_vers_direction,
            eleves_vers_professeurs: r.eleves_vers_professeurs,
            eleves_vers_eleves: r.eleves_vers_eleves.as_str(),
            aesh_vers_familles: r.aesh_vers_familles.as_str(),
            secretariat_vers_majeurs: r.secretariat_vers_majeurs,
            pieces_familles: r.pieces_familles,
        }
    }
}

#[derive(Debug, Serialize)]
struct IdDto {
    id: Uuid,
}

#[derive(Debug, Serialize)]
struct FilsDto {
    fils: Vec<Uuid>,
}

#[derive(Debug, Serialize)]
struct FusionDto {
    messages_deplaces: usize,
}

#[derive(Debug, Serialize)]
struct ProgrammeDto {
    message: MessageDto,
    remise_prevue_le: Option<DateTime<Utc>>,
}

fn invalide(m: &str) -> (StatusCode, String) {
    (StatusCode::UNPROCESSABLE_ENTITY, m.to_string())
}

// ───────────────────────────── M2 ─────────────────────────────

async fn matrice(State(s): State<AppState>, session: EntSession) -> Res<Json<MatriceDto>> {
    s.ent
        .reglages_matrice(session.etablissement_id)
        .await
        .map(|r| Json(r.into()))
        .map_err(map_db)
}

async fn matrice_definir(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<MatriceBody>,
) -> Res<Json<MatriceDto>> {
    let saisie = ReglagesMatrice {
        familles_vers_professeurs: b.familles_vers_professeurs,
        familles_vers_direction: b.familles_vers_direction,
        eleves_vers_professeurs: b.eleves_vers_professeurs,
        eleves_vers_eleves: EleveVersEleve::parse(&b.eleves_vers_eleves)
            .ok_or_else(|| invalide("eleves_vers_eleves inconnu"))?,
        aesh_vers_familles: AeshVersFamille::parse(&b.aesh_vers_familles)
            .ok_or_else(|| invalide("aesh_vers_familles inconnu"))?,
        secretariat_vers_majeurs: b.secretariat_vers_majeurs,
        pieces_familles: b.pieces_familles,
    };
    s.ent
        .definir_reglages_matrice_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            saisie,
        )
        .await
        .map(|r| Json(r.into()))
        .map_err(map_db)
}

async fn apercu_destinataires(
    State(s): State<AppState>,
    session: EntSession,
    Path(eleve_id): Path<Uuid>,
) -> Res<Json<ApercuDestinataires>> {
    s.ent
        .apercu_destinataires_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            eleve_id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn separer(
    State(s): State<AppState>,
    session: EntSession,
    Path(fil_id): Path<Uuid>,
    Json(b): Json<SeparerBody>,
) -> Res<(StatusCode, Json<IdDto>)> {
    s.ent
        .separer_fil_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            fil_id,
            b.comptes,
        )
        .await
        .map(|id| (StatusCode::CREATED, Json(IdDto { id })))
        .map_err(map_db)
}

// ───────────────────────────── M4 ─────────────────────────────

async fn lot_apercu(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<LotApercuBody>,
) -> Res<Json<ApercuLot>> {
    s.ent
        .apercu_lot_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            b.eleves,
            &b.sujet,
            &b.corps,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn lot_confirmer(
    State(s): State<AppState>,
    session: EntSession,
    Path(lot_id): Path<Uuid>,
    Json(b): Json<LotConfirmerBody>,
) -> Res<(StatusCode, Json<FilsDto>)> {
    s.ent
        .confirmer_lot_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            lot_id,
            &b.sujet,
            &b.corps,
        )
        .await
        .map(|fils| (StatusCode::CREATED, Json(FilsDto { fils })))
        .map_err(map_db)
}

async fn modeles(State(s): State<AppState>, session: EntSession) -> Res<Json<Vec<ModeleVu>>> {
    s.ent
        .modeles_visibles_for_actor(session.etablissement_id, session.user_id, &session.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn modele_creer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<ModeleBody>,
) -> Res<(StatusCode, Json<IdDto>)> {
    let portee = match (b.portee.as_str(), b.boite_id) {
        ("personnel", _) => PorteeModele::Personnel,
        ("etablissement", _) => PorteeModele::Etablissement,
        ("boite", Some(boite)) => PorteeModele::Boite(boite),
        ("boite", None) => return Err(invalide("boite_id requis pour un modèle de boîte")),
        _ => return Err(invalide("portée inconnue")),
    };
    s.ent
        .creer_modele_portee_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            &b.titre,
            &b.sujet,
            &b.corps,
            portee,
        )
        .await
        .map(|id| (StatusCode::CREATED, Json(IdDto { id })))
        .map_err(map_db)
}

async fn repondre_programme(
    State(s): State<AppState>,
    session: EntSession,
    Path(fil_id): Path<Uuid>,
    Json(b): Json<ProgrammeBody>,
) -> Res<(StatusCode, Json<ProgrammeDto>)> {
    s.ent
        .repondre_programme_for_actor(
            &session.role,
            RepondreFil {
                etablissement_id: session.etablissement_id,
                fil_id,
                corps: b.corps,
                actor_user_id: session.user_id,
            },
            b.programme_le,
        )
        .await
        .map(|(m, remise)| {
            (
                StatusCode::CREATED,
                Json(ProgrammeDto {
                    message: MessageDto::from(&m),
                    remise_prevue_le: remise,
                }),
            )
        })
        .map_err(map_db)
}

async fn fusionner(
    State(s): State<AppState>,
    session: EntSession,
    Path(fil_id): Path<Uuid>,
    Json(b): Json<FusionBody>,
) -> Res<Json<FusionDto>> {
    s.ent
        .fusionner_fils_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            fil_id,
            b.absorbe,
        )
        .await
        .map(|n| {
            Json(FusionDto {
                messages_deplaces: n,
            })
        })
        .map_err(map_db)
}

async fn scinder(
    State(s): State<AppState>,
    session: EntSession,
    Path(fil_id): Path<Uuid>,
    Json(b): Json<ScinderBody>,
) -> Res<(StatusCode, Json<IdDto>)> {
    s.ent
        .scinder_fil_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            fil_id,
            b.a_partir_du_message,
            &b.nouveau_sujet,
        )
        .await
        .map(|id| (StatusCode::CREATED, Json(IdDto { id })))
        .map_err(map_db)
}

async fn contexte_fil(
    State(s): State<AppState>,
    session: EntSession,
    Path(fil_id): Path<Uuid>,
) -> Res<Json<ent_db::ContexteFil>> {
    s.ent
        .contexte_du_fil_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            fil_id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct ActionBody {
    nature: String,
}

async fn joindre_action(
    State(s): State<AppState>,
    session: EntSession,
    Path(message_id): Path<Uuid>,
    Json(b): Json<ActionBody>,
) -> Res<StatusCode> {
    s.ent
        .ajouter_carte_action_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            message_id,
            &b.nature,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn corriger(
    State(s): State<AppState>,
    session: EntSession,
    Path(message_id): Path<Uuid>,
    Json(b): Json<CorrigerBody>,
) -> Res<StatusCode> {
    s.ent
        .corriger_message_fil_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            message_id,
            &b.corps,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn retirer(
    State(s): State<AppState>,
    session: EntSession,
    Path(message_id): Path<Uuid>,
    Json(b): Json<RetirerBody>,
) -> Res<StatusCode> {
    s.ent
        .retirer_message_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            message_id,
            b.motif_code.as_deref(),
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn brouillons(State(s): State<AppState>, session: EntSession) -> Res<Json<Vec<BrouillonVu>>> {
    s.ent
        .lister_brouillons_for_actor(session.etablissement_id, session.user_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn brouillon_enregistrer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<BrouillonBody>,
) -> Res<(StatusCode, Json<IdDto>)> {
    s.ent
        .enregistrer_brouillon_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            BrouillonSaisie {
                id: b.id,
                fil_id: b.fil_id,
                eleve_id: b.eleve_id,
                sujet: b.sujet,
                corps: b.corps,
            },
        )
        .await
        .map(|id| (StatusCode::CREATED, Json(IdDto { id })))
        .map_err(map_db)
}

async fn brouillon_supprimer(
    State(s): State<AppState>,
    session: EntSession,
    Path(brouillon_id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .supprimer_brouillon_for_actor(session.etablissement_id, session.user_id, brouillon_id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn brouillon_envoyer(
    State(s): State<AppState>,
    session: EntSession,
    Path(brouillon_id): Path<Uuid>,
) -> Res<(StatusCode, Json<IdDto>)> {
    s.ent
        .envoyer_brouillon_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            brouillon_id,
        )
        .await
        .map(|id| (StatusCode::CREATED, Json(IdDto { id })))
        .map_err(map_db)
}
