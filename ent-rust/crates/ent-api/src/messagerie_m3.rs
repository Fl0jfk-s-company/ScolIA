//! Routes HTTP des **boîtes de service** de la messagerie (socle 16, lot M3 : `docs/socles/16_MESSAGERIE.md`
//! §11.1, §19.3, MSG-160 à MSG-175). Préfixe `/messagerie/boites` et `/messagerie/messages-telephoniques`.
//!
//! Aucune règle ici : droits (`messagerie.boites.gerer`, `messagerie.boite.traiter`, `messagerie.message_tel.saisir`),
//! appartenance **relue à chaque appel** (missions et désignations datées), boîtes C3, refus indistincts et
//! cloisonnement par établissement sont dans `ent-db` (`msg_m3.rs`). Les routes lisent la session, relaient le
//! corps et traduisent l'erreur par `map_db` (même enveloppe que le reste de la messagerie).

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use domain_eleve::RepondreFil;
use ent_db::{
    BoiteAccueil, BoiteVue, HoraireSaisie, LigneFile, MembreVue, NoteInterne, OuvertureBoite,
    ParamBoite, SaisieBoite, SaisieTelephone, TelephoneSaisi, Traitement,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::dto::MessageDto;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

/// Taille maximale d'une page de la file d'une boîte (la base borne aussi).
const LIMITE_FILE_DEFAUT: i64 = 100;
const LIMITE_FILE_MAX: i64 = 200;

pub fn routes() -> Router<AppState> {
    Router::new()
        // Direction : création et paramétrage (MSG-160, MSG-161, MSG-169, MSG-170).
        .route("/messagerie/boites", get(mes_boites).post(creer))
        .route("/messagerie/boites/{id}/parametres", post(parametrer))
        .route("/messagerie/boites/{id}/horaires", put(horaires))
        .route(
            "/messagerie/boites/{id}/membres",
            get(membres).post(designer_membre),
        )
        .route("/messagerie/boites/{id}/missions", post(mission))
        .route("/messagerie/eleves/{eleve_id}/professeurs", get(professeurs_joignables))
        .route("/messagerie/eleves/{eleve_id}/professeurs/{user_id}/fils", post(ecrire_au_professeur))
        .route("/messagerie/boites/{id}/astreinte", post(astreinte))
        .route("/messagerie/boites/{id}/etiquettes", post(etiquette_creer))
        // Familles et élèves : à qui écrire, puis ouvrir un fil vers une boîte (R-M26).
        .route(
            "/messagerie/eleves/{eleve_id}/boites",
            get(boites_ecrivables),
        )
        .route("/messagerie/boites/{id}/fils", post(ouvrir_fil))
        // Membres : la file et le traitement (MSG-162 à MSG-168).
        .route("/messagerie/boites/{id}/file", get(file))
        .route(
            "/messagerie/boites/{id}/fils/{fil_id}/prendre",
            post(prendre),
        )
        .route(
            "/messagerie/boites/{id}/fils/{fil_id}/attente-famille",
            post(attente_famille),
        )
        .route(
            "/messagerie/boites/{id}/fils/{fil_id}/traiter",
            post(traiter),
        )
        .route(
            "/messagerie/boites/{id}/fils/{fil_id}/echeance",
            post(echeance),
        )
        .route(
            "/messagerie/boites/{id}/fils/{fil_id}/etiquette",
            post(etiqueter),
        )
        .route(
            "/messagerie/boites/{id}/fils/{fil_id}/notes",
            get(notes).post(note_ecrire),
        )
        .route(
            "/messagerie/boites/{id}/fils/{fil_id}/transferer",
            post(transferer),
        )
        .route(
            "/messagerie/boites/{id}/fils/{fil_id}/repondre",
            post(repondre),
        )
        .route("/messagerie/fils/{fil_id}/expediteurs", get(expediteurs))
        // Accueil : message téléphonique (MSG-171).
        .route(
            "/messagerie/messages-telephoniques",
            get(mes_telephones).post(telephone_saisir),
        )
}

// ───────────────────────────── Corps de requête ─────────────────────────────

#[derive(Debug, Deserialize)]
struct CreerBody {
    code: String,
    /// Boîte du catalogue fourni (`true`) ou boîte personnalisée (`false`).
    #[serde(default)]
    catalogue: bool,
    libelle: Option<String>,
    #[serde(default)]
    c3: bool,
    message_accueil: Option<String>,
    reponse_auto: Option<String>,
    delai_vise_jours: Option<i16>,
}

/// Un champ texte absent est laissé tel quel ; une chaîne vide l'efface.
#[derive(Debug, Deserialize)]
struct ParametresBody {
    libelle: Option<String>,
    message_accueil: Option<String>,
    reponse_auto: Option<String>,
    delai_vise_jours: Option<i16>,
    actif: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct HoraireBody {
    jour_iso: i16,
    debut: NaiveTime,
    fin: NaiveTime,
}

#[derive(Debug, Deserialize)]
struct HorairesBody {
    horaires: Vec<HoraireBody>,
}

#[derive(Debug, Deserialize)]
struct MembreBody {
    personne_id: Uuid,
    #[serde(default)]
    remplacante: bool,
    du: NaiveDate,
    au: Option<NaiveDate>,
}

#[derive(Debug, Deserialize)]
struct MissionBody {
    mission_type: Uuid,
    rattacher: bool,
}

#[derive(Debug, Deserialize)]
struct AstreinteBody {
    personne_id: Uuid,
    du: DateTime<Utc>,
    au: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
struct EtiquetteCreerBody {
    code: String,
    libelle: String,
}

#[derive(Debug, Deserialize)]
struct OuvrirFilBody {
    eleve_id: Uuid,
    sujet: String,
    corps: String,
}

#[derive(Debug, Deserialize)]
struct FileQuery {
    statut: Option<String>,
    limite: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct EcheanceBody {
    /// Absente ou nulle : l'échéance est retirée.
    echeance: Option<NaiveDate>,
}

#[derive(Debug, Deserialize)]
struct EtiqueterBody {
    code: String,
    poser: bool,
}

#[derive(Debug, Deserialize)]
struct NoteBody {
    corps: String,
}

#[derive(Debug, Deserialize)]
struct TransfererBody {
    vers: Uuid,
    note: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RepondreBody {
    corps: String,
}

#[derive(Debug, Deserialize)]
struct TelephoneBody {
    boite_id: Uuid,
    eleve_id: Uuid,
    appelant_personne_id: Option<Uuid>,
    appelant_libelle: Option<String>,
    motif_code: String,
    #[serde(default)]
    rappel_demande: bool,
    texte: String,
}

#[derive(Debug, Serialize)]
struct IdDto {
    id: Uuid,
}

#[derive(Debug, Serialize)]
struct ExpediteurDto {
    boite_id: Uuid,
    libelle: String,
}

// ───────────────────────────── Aides ─────────────────────────────

/// `""` efface, `None` ne touche pas.
fn texte_param(v: Option<String>) -> Option<Option<String>> {
    v.map(|t| {
        let t = t.trim().to_string();
        if t.is_empty() {
            None
        } else {
            Some(t)
        }
    })
}

fn statut_depuis(code: &str) -> Option<Traitement> {
    Some(match code {
        "nouveau" => Traitement::Nouveau,
        "pris" => Traitement::Pris,
        "attente_famille" => Traitement::AttenteFamille,
        "traite" => Traitement::Traite,
        "transfere" => Traitement::Transfere,
        _ => return None,
    })
}

fn requete_invalide(m: &str) -> (StatusCode, String) {
    (StatusCode::BAD_REQUEST, m.to_string())
}

// ───────────────────────────── Direction ─────────────────────────────

async fn mes_boites(State(s): State<AppState>, session: EntSession) -> Res<Json<Vec<BoiteVue>>> {
    s.ent
        .boites_du_personnel_for_actor(session.etablissement_id, session.user_id, &session.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn creer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<CreerBody>,
) -> Res<(StatusCode, Json<BoiteVue>)> {
    s.ent
        .creer_boite_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            SaisieBoite {
                code: b.code,
                catalogue: b.catalogue,
                libelle: b.libelle,
                c3: b.c3,
                message_accueil: b.message_accueil,
                reponse_auto: b.reponse_auto,
                delai_vise_jours: b.delai_vise_jours,
            },
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn parametrer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ParametresBody>,
) -> Res<Json<BoiteVue>> {
    s.ent
        .parametrer_boite_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            ParamBoite {
                libelle: b.libelle,
                message_accueil: texte_param(b.message_accueil),
                reponse_auto: texte_param(b.reponse_auto),
                delai_vise_jours: b.delai_vise_jours,
                actif: b.actif,
            },
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn horaires(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<HorairesBody>,
) -> Res<StatusCode> {
    let horaires = b
        .horaires
        .into_iter()
        .map(|h| HoraireSaisie {
            jour_iso: h.jour_iso,
            debut: h.debut,
            fin: h.fin,
        })
        .collect();
    s.ent
        .definir_horaires_boite_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            horaires,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn membres(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<MembreVue>>> {
    s.ent
        .membres_boite_for_actor(session.etablissement_id, session.user_id, &session.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn designer_membre(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MembreBody>,
) -> Res<StatusCode> {
    s.ent
        .designer_membre_boite_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            b.personne_id,
            b.remplacante,
            b.du,
            b.au,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn mission(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MissionBody>,
) -> Res<StatusCode> {
    s.ent
        .rattacher_mission_boite_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            b.mission_type,
            b.rattacher,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn astreinte(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AstreinteBody>,
) -> Res<StatusCode> {
    s.ent
        .definir_astreinte_boite_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            b.personne_id,
            b.du,
            b.au,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn etiquette_creer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<EtiquetteCreerBody>,
) -> Res<(StatusCode, Json<IdDto>)> {
    s.ent
        .creer_etiquette_boite_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            &b.code,
            &b.libelle,
        )
        .await
        .map(|id| (StatusCode::CREATED, Json(IdDto { id })))
        .map_err(map_db)
}

// ───────────────────────────── Familles et élèves ─────────────────────────────

async fn boites_ecrivables(
    State(s): State<AppState>,
    session: EntSession,
    Path(eleve_id): Path<Uuid>,
) -> Res<Json<Vec<BoiteAccueil>>> {
    s.ent
        .boites_ecrivables_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            eleve_id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn professeurs_joignables(
    State(s): State<AppState>,
    session: EntSession,
    Path(eleve_id): Path<Uuid>,
) -> Res<Json<Vec<ent_types::messagerie_boites::ProfesseurJoignableDto>>> {
    s.ent
        .professeurs_joignables_for_actor(session.etablissement_id, session.user_id, &session.role, eleve_id)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(serde::Deserialize)]
struct MessageAuProfesseur {
    sujet: String,
    corps: String,
}

async fn ecrire_au_professeur(
    State(s): State<AppState>,
    session: EntSession,
    Path((eleve_id, professeur)): Path<(Uuid, Uuid)>,
    Json(b): Json<MessageAuProfesseur>,
) -> Res<(StatusCode, Json<IdDto>)> {
    s.ent
        .ouvrir_fil_professeur_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            eleve_id,
            professeur,
            &b.sujet,
            &b.corps,
        )
        .await
        .map(|id| (StatusCode::CREATED, Json(IdDto { id })))
        .map_err(map_db)
}

async fn ouvrir_fil(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<OuvrirFilBody>,
) -> Res<(StatusCode, Json<OuvertureBoite>)> {
    s.ent
        .ouvrir_fil_boite_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            b.eleve_id,
            &b.sujet,
            &b.corps,
        )
        .await
        .map(|o| (StatusCode::CREATED, Json(o)))
        .map_err(map_db)
}

// ───────────────────────────── Traitement ─────────────────────────────

async fn file(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<FileQuery>,
) -> Res<Json<Vec<LigneFile>>> {
    let statut = match q.statut.as_deref() {
        None | Some("") => None,
        Some(code) => Some(statut_depuis(code).ok_or_else(|| requete_invalide("statut inconnu"))?),
    };
    let limite = q
        .limite
        .unwrap_or(LIMITE_FILE_DEFAUT)
        .clamp(1, LIMITE_FILE_MAX);
    s.ent
        .file_boite_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            statut,
            limite,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn prendre(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, fil_id)): Path<(Uuid, Uuid)>,
) -> Res<StatusCode> {
    s.ent
        .prendre_en_charge_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            fil_id,
            id,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn attente_famille(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, fil_id)): Path<(Uuid, Uuid)>,
) -> Res<StatusCode> {
    s.ent
        .attendre_famille_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            fil_id,
            id,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn traiter(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, fil_id)): Path<(Uuid, Uuid)>,
) -> Res<StatusCode> {
    s.ent
        .traiter_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            fil_id,
            id,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn echeance(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, fil_id)): Path<(Uuid, Uuid)>,
    Json(b): Json<EcheanceBody>,
) -> Res<StatusCode> {
    s.ent
        .poser_echeance_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            fil_id,
            id,
            b.echeance,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn etiqueter(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, fil_id)): Path<(Uuid, Uuid)>,
    Json(b): Json<EtiqueterBody>,
) -> Res<StatusCode> {
    s.ent
        .etiqueter_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            fil_id,
            id,
            &b.code,
            b.poser,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn notes(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, fil_id)): Path<(Uuid, Uuid)>,
) -> Res<Json<Vec<NoteInterne>>> {
    s.ent
        .notes_internes_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            fil_id,
            id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn note_ecrire(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, fil_id)): Path<(Uuid, Uuid)>,
    Json(b): Json<NoteBody>,
) -> Res<(StatusCode, Json<IdDto>)> {
    s.ent
        .ecrire_note_interne_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            fil_id,
            id,
            &b.corps,
        )
        .await
        .map(|id| (StatusCode::CREATED, Json(IdDto { id })))
        .map_err(map_db)
}

async fn transferer(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, fil_id)): Path<(Uuid, Uuid)>,
    Json(b): Json<TransfererBody>,
) -> Res<StatusCode> {
    s.ent
        .transferer_fil_boite_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            fil_id,
            id,
            b.vers,
            b.note.as_deref(),
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn repondre(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, fil_id)): Path<(Uuid, Uuid)>,
    Json(b): Json<RepondreBody>,
) -> Res<(StatusCode, Json<MessageDto>)> {
    s.ent
        .repondre_au_nom_de_boite_for_actor(
            &session.role,
            RepondreFil {
                etablissement_id: session.etablissement_id,
                fil_id,
                corps: b.corps,
                actor_user_id: session.user_id,
            },
            id,
        )
        .await
        .map(|m| (StatusCode::CREATED, Json(MessageDto::from(&m))))
        .map_err(map_db)
}

async fn expediteurs(
    State(s): State<AppState>,
    session: EntSession,
    Path(fil_id): Path<Uuid>,
) -> Res<Json<Vec<ExpediteurDto>>> {
    s.ent
        .expediteurs_boite_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            fil_id,
        )
        .await
        .map(|v| {
            Json(
                v.into_iter()
                    .map(|(boite_id, libelle)| ExpediteurDto { boite_id, libelle })
                    .collect(),
            )
        })
        .map_err(map_db)
}

// ───────────────────────────── Accueil ─────────────────────────────

async fn mes_telephones(
    State(s): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<TelephoneSaisi>>> {
    s.ent
        .mes_messages_telephoniques_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn telephone_saisir(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<TelephoneBody>,
) -> Res<(StatusCode, Json<IdDto>)> {
    s.ent
        .saisir_message_telephonique_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            SaisieTelephone {
                boite_id: b.boite_id,
                eleve_id: b.eleve_id,
                appelant_personne_id: b.appelant_personne_id,
                appelant_libelle: b.appelant_libelle,
                motif_code: b.motif_code,
                rappel_demande: b.rappel_demande,
                texte: b.texte,
            },
        )
        .await
        .map(|id| (StatusCode::CREATED, Json(IdDto { id })))
        .map_err(map_db)
}
