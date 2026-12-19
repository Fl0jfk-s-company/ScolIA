//! Routes de l'assistant IA (socle 30) : réglages de l'établissement et coupe-circuit (CH1b), journal sans contenu (CH2), brouillons
//! d'action et confirmation (CH3b).
//!
//! L'autorité est `ent-db` (`ia_repo.rs`, `ia_journal.rs`, `ia_commandes.rs`). **Aucun contrôle de rôle codé en dur ici.**
//! Aucune réponse n'est mise en cache. La route de confirmation **n'est pas une capacité** de l'assistant : aucune tâche ne l'appelle.

use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::{DateTime, NaiveDate, Utc};
use domain_eleve::brouillon::{Parametre, Valeur};
use ent_db::ia_commandes::IssueConfirmation;
use ent_db::ia_journal::{FiltreJournal, LigneJournalIa};
use ent_db::ia_repo::IaReglageModif;
use ent_ia::{NiveauConfirmation, Profil};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/ia/reglages", get(lire_reglages).put(modifier_reglages))
        .route("/ia/coupe-circuit", post(coupe_circuit))
        .route("/ia/taches-ouvertes", get(taches_ouvertes))
        .route("/ia/taches-ouvertes/{tache}", put(ouvrir_tache))
        .route("/ia/fournisseurs-autorises", get(fournisseurs_autorises))
        .route("/ia/journal", get(journal))
        .route("/ia/taches/{tache}", post(lancer_tache))
        .route(
            "/ia/conversations",
            get(conversations).post(ouvrir_conversation),
        )
        .route(
            "/ia/conversations/{id}",
            get(lire_conversation).delete(effacer_conversation),
        )
        .route("/ia/conversations/{id}/messages", post(poser_question))
        .route(
            "/ia/preferences",
            get(lire_preferences).put(ecrire_preferences),
        )
        .route("/ia/formation", get(lire_formation))
        .route("/ia/formation/suivie", post(formation_suivie))
        .route("/ia/brouillons", post(preparer_brouillon))
        .route("/ia/brouillons/{id}", get(lire_brouillon))
        .route("/ia/brouillons/{id}/confirmer", post(confirmer_brouillon))
        .route("/ia/brouillons/{id}/abandonner", post(abandonner_brouillon))
        .route(
            "/ia/brouillons/{id}/elements/{rang}/retenir",
            put(retenir_element),
        )
}

// ───────────────────────────── réglages ─────────────────────────────

#[derive(Debug, Serialize)]
struct ReglageDto {
    actif: bool,
    conservation_jours: u8,
    mention_retirable: bool,
    formation_obligatoire: bool,
    plafond_mensuel_centimes: u32,
    quota_personnel_jour: u16,
    quota_famille_jour: u16,
    quota_eleve_jour: u16,
}

impl From<ent_ia::Reglage> for ReglageDto {
    fn from(r: ent_ia::Reglage) -> Self {
        Self {
            actif: r.actif,
            conservation_jours: r.conservation_jours,
            mention_retirable: r.mention_retirable,
            formation_obligatoire: r.formation_obligatoire,
            plafond_mensuel_centimes: r.plafond_mensuel_centimes,
            quota_personnel_jour: r.quota_personnel_jour,
            quota_famille_jour: r.quota_famille_jour,
            quota_eleve_jour: r.quota_eleve_jour,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReglageBody {
    actif: Option<bool>,
    conservation_jours: Option<u8>,
    mention_retirable: Option<bool>,
    formation_obligatoire: Option<bool>,
    plafond_mensuel_centimes: Option<u32>,
    quota_personnel_jour: Option<u16>,
    quota_famille_jour: Option<u16>,
    quota_eleve_jour: Option<u16>,
}

async fn lire_reglages(
    State(state): State<AppState>,
    session: EntSession,
) -> Res<impl IntoResponse> {
    let r = state
        .ent
        .ia_reglage(session.etablissement_id, session.user_id, &session.role)
        .await
        .map_err(map_db)?;
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(ReglageDto::from(r)),
    ))
}

async fn modifier_reglages(
    State(state): State<AppState>,
    session: EntSession,
    Json(b): Json<ReglageBody>,
) -> Res<impl IntoResponse> {
    let m = IaReglageModif {
        actif: b.actif,
        conservation_jours: b.conservation_jours,
        mention_retirable: b.mention_retirable,
        formation_obligatoire: b.formation_obligatoire,
        plafond_mensuel_centimes: b.plafond_mensuel_centimes,
        quota_personnel_jour: b.quota_personnel_jour,
        quota_famille_jour: b.quota_famille_jour,
        quota_eleve_jour: b.quota_eleve_jour,
    };
    let r = state
        .ent
        .ia_parametrer(session.etablissement_id, session.user_id, &session.role, &m)
        .await
        .map_err(map_db)?;
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(ReglageDto::from(r)),
    ))
}

/// Coupe-circuit : ferme l'assistant tout de suite, sans rien effacer. Redemander est sans effet.
async fn coupe_circuit(
    State(state): State<AppState>,
    session: EntSession,
) -> Res<impl IntoResponse> {
    let r = state
        .ent
        .ia_desactiver(session.etablissement_id, session.user_id, &session.role)
        .await
        .map_err(map_db)?;
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(ReglageDto::from(r)),
    ))
}

#[derive(Debug, Serialize)]
struct TacheOuverteDto {
    tache_code: String,
    profil: String,
    ouverte: bool,
    niveau_minimal: Option<String>,
}

async fn taches_ouvertes(
    State(state): State<AppState>,
    session: EntSession,
) -> Res<impl IntoResponse> {
    let l = state
        .ent
        .ia_taches_ouvertes(session.etablissement_id, session.user_id, &session.role)
        .await
        .map_err(map_db)?;
    let l: Vec<TacheOuverteDto> = l
        .into_iter()
        .map(|t| TacheOuverteDto {
            tache_code: t.tache_code,
            profil: t.profil,
            ouverte: t.ouverte,
            niveau_minimal: t.niveau_minimal,
        })
        .collect();
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(l)))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct OuvrirTacheBody {
    profil: String,
    ouverte: bool,
    /// Le niveau ne peut que monter (N1 → N3) ; jamais descendre.
    niveau_minimal: Option<String>,
}

async fn ouvrir_tache(
    State(state): State<AppState>,
    session: EntSession,
    Path(tache): Path<String>,
    Json(b): Json<OuvrirTacheBody>,
) -> Res<StatusCode> {
    let profil = Profil::depuis(&b.profil).ok_or((
        StatusCode::UNPROCESSABLE_ENTITY,
        "profil inconnu".to_owned(),
    ))?;
    let niveau = match b.niveau_minimal.as_deref() {
        None => None,
        Some(n) => Some(NiveauConfirmation::depuis(n).ok_or((
            StatusCode::UNPROCESSABLE_ENTITY,
            "niveau inconnu".to_owned(),
        ))?),
    };
    state
        .ent
        .ia_tache_ouvrir(
            session.etablissement_id,
            session.user_id,
            &session.role,
            &tache,
            profil,
            b.ouverte,
            niveau,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Serialize)]
struct FournisseurDto {
    classe: String,
    fournisseur_code: String,
    modele_code: String,
    actif_du: DateTime<Utc>,
    actif_au: Option<DateTime<Utc>>,
    reference_contrat: Option<String>,
    dans_liste_blanche: bool,
}

async fn fournisseurs_autorises(
    State(state): State<AppState>,
    session: EntSession,
) -> Res<impl IntoResponse> {
    let l = state
        .ent
        .ia_fournisseurs_autorises(session.etablissement_id, session.user_id, &session.role)
        .await
        .map_err(map_db)?;
    let l: Vec<FournisseurDto> = l
        .into_iter()
        .map(|f| FournisseurDto {
            classe: f.classe,
            fournisseur_code: f.fournisseur_code,
            modele_code: f.modele_code,
            actif_du: f.actif_du,
            actif_au: f.actif_au,
            reference_contrat: f.reference_contrat,
            dans_liste_blanche: f.dans_liste_blanche,
        })
        .collect();
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(l)))
}

// ───────────────────────────── journal ─────────────────────────────

#[derive(Debug, Deserialize)]
struct JournalQuery {
    user_id: Option<Uuid>,
    tache: Option<String>,
    du: Option<DateTime<Utc>>,
    au: Option<DateTime<Utc>>,
    limite: Option<i64>,
    decalage: Option<i64>,
    /// `csv` : export sans contenu (il n'y en a pas).
    format: Option<String>,
}

#[derive(Debug, Serialize)]
struct LigneJournalDto {
    id: Uuid,
    user_id: Uuid,
    profil: String,
    tache_code: String,
    decision: String,
    avec_modele: bool,
    fournisseur_code: Option<String>,
    jetons_entree: i32,
    jetons_sortie: i32,
    duree_ms: i32,
    incident_code: Option<String>,
    brouillon_id: Option<Uuid>,
    nb_capacites: i64,
    alertes: Vec<String>,
    created_at: DateTime<Utc>,
}

impl From<LigneJournalIa> for LigneJournalDto {
    fn from(l: LigneJournalIa) -> Self {
        Self {
            id: l.id,
            user_id: l.user_id,
            profil: l.profil,
            tache_code: l.tache_code,
            decision: l.decision,
            avec_modele: l.avec_modele,
            fournisseur_code: l.fournisseur_code,
            jetons_entree: l.jetons_entree,
            jetons_sortie: l.jetons_sortie,
            duree_ms: l.duree_ms,
            incident_code: l.incident_code,
            brouillon_id: l.brouillon_id,
            nb_capacites: l.nb_capacites,
            alertes: l.alertes,
            created_at: l.created_at,
        }
    }
}

/// Premier caractère d'une cellule CSV : on neutralise les formules (`=`, `+`, `-`, `@`) pour les tableurs.
fn cellule_csv(s: &str) -> String {
    let s = if s.starts_with(['=', '+', '-', '@']) {
        format!("'{s}")
    } else {
        s.to_owned()
    };
    if s.contains([';', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s
    }
}

async fn journal(
    State(state): State<AppState>,
    session: EntSession,
    Query(q): Query<JournalQuery>,
) -> Res<axum::response::Response> {
    let csv = match q.format.as_deref() {
        None | Some("json") => false,
        Some("csv") => true,
        Some(_) => {
            return Err((
                StatusCode::UNPROCESSABLE_ENTITY,
                "format inconnu".to_owned(),
            ))
        }
    };
    let filtre = FiltreJournal {
        user_id: q.user_id,
        tache_code: q.tache,
        du: q.du,
        au: q.au,
    };
    let l = state
        .ent
        .ia_journal_lister(
            session.etablissement_id,
            session.user_id,
            &session.role,
            &filtre,
            q.limite.unwrap_or(50),
            q.decalage.unwrap_or(0),
        )
        .await
        .map_err(map_db)?;
    if csv {
        let mut s = String::from("date;personne;profil;tache;decision;avec_modele;fournisseur;jetons_entree;jetons_sortie;duree_ms;incident;alertes\n");
        for j in &l {
            s.push_str(&format!(
                "{};{};{};{};{};{};{};{};{};{};{};{}\n",
                j.created_at.to_rfc3339(),
                j.user_id,
                cellule_csv(&j.profil),
                cellule_csv(&j.tache_code),
                cellule_csv(&j.decision),
                j.avec_modele,
                cellule_csv(j.fournisseur_code.as_deref().unwrap_or("")),
                j.jetons_entree,
                j.jetons_sortie,
                j.duree_ms,
                cellule_csv(j.incident_code.as_deref().unwrap_or("")),
                cellule_csv(&j.alertes.join(",")),
            ));
        }
        return Ok((
            [
                (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
                (
                    header::CONTENT_DISPOSITION,
                    "attachment; filename=\"journal-ia.csv\"",
                ),
                (header::CACHE_CONTROL, "no-store"),
            ],
            s,
        )
            .into_response());
    }
    let l: Vec<LigneJournalDto> = l.into_iter().map(LigneJournalDto::from).collect();
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(l)).into_response())
}

// ───────────────────────────── tâches ─────────────────────────────

/// Corps d'une tâche : **aucun champ**. L'historique d'une conversation n'est jamais reçu du client (R-CH11) et une tâche typée n'a pas de
/// question libre : tout champ inconnu est refusé.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct LancerTacheBody {}

#[derive(Debug, Serialize)]
struct ReponseTacheDto {
    texte: String,
    avec_modele: bool,
    partielle: bool,
}

async fn lancer_tache(
    State(state): State<AppState>,
    session: EntSession,
    headers: HeaderMap,
    Path(tache): Path<String>,
    corps: Option<Json<LancerTacheBody>>,
) -> Res<impl IntoResponse> {
    let _ = corps;
    if !meme_origine(&headers) {
        return Err((StatusCode::FORBIDDEN, "origine refusée".to_owned()));
    }
    let r = state
        .ent
        .ia_tache_executer(
            session.etablissement_id,
            session.user_id,
            &session.role,
            &tache,
        )
        .await
        .map_err(map_db)?;
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(ReponseTacheDto {
            texte: r.texte,
            avec_modele: r.avec_modele,
            partielle: r.partielle,
        }),
    ))
}

// ───────────────────────────── conversations (CH5a) ─────────────────────────────

#[derive(Debug, Serialize)]
struct ConversationDto {
    id: Uuid,
    eleve_id: Option<Uuid>,
    titre: String,
    nb_messages: i32,
    mise_a_jour: DateTime<Utc>,
    effacer_apres: DateTime<Utc>,
}

impl From<ent_db::ia_conversations::ConversationResume> for ConversationDto {
    fn from(r: ent_db::ia_conversations::ConversationResume) -> Self {
        Self {
            id: r.id,
            eleve_id: r.eleve_id,
            titre: r.titre,
            nb_messages: r.nb_messages,
            mise_a_jour: r.mise_a_jour,
            effacer_apres: r.effacer_apres,
        }
    }
}

#[derive(Debug, Serialize)]
struct MessageDto {
    rang: i32,
    auteur: String,
    texte: String,
    intention: Option<String>,
    avec_modele: bool,
    cree_le: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
struct ConversationCompleteDto {
    conversation: ConversationDto,
    messages: Vec<MessageDto>,
    /// Mention permanente (R-CH19, art. 50 du règlement européen sur l'IA) : portée par la réponse, jamais laissée au client.
    mention: &'static str,
}

const MENTION_ASSISTANT: &str = "Vous échangez avec un assistant automatique.";

impl From<ent_db::ia_conversations::ConversationComplete> for ConversationCompleteDto {
    fn from(c: ent_db::ia_conversations::ConversationComplete) -> Self {
        Self {
            conversation: c.resume.into(),
            messages: c
                .messages
                .into_iter()
                .map(|m| MessageDto {
                    rang: m.rang,
                    auteur: m.auteur,
                    texte: m.texte,
                    intention: m.intention,
                    avec_modele: m.avec_modele,
                    cree_le: m.cree_le,
                })
                .collect(),
            mention: MENTION_ASSISTANT,
        }
    }
}

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct OuvrirConversationBody {
    eleve_id: Option<Uuid>,
}

#[derive(Debug, Serialize)]
struct ConversationOuverteDto {
    id: Uuid,
}

/// Refus d'origine commun aux écritures (même contrôle que les brouillons).
fn controler_origine(headers: &HeaderMap) -> Res<()> {
    if meme_origine(headers) {
        Ok(())
    } else {
        Err((StatusCode::FORBIDDEN, "origine refusée".to_owned()))
    }
}

async fn ouvrir_conversation(
    State(state): State<AppState>,
    session: EntSession,
    headers: HeaderMap,
    corps: Option<Json<OuvrirConversationBody>>,
) -> Res<impl IntoResponse> {
    controler_origine(&headers)?;
    let eleve_id = corps.and_then(|Json(b)| b.eleve_id);
    let id = state
        .ent
        .ia_conversation_creer(
            session.etablissement_id,
            session.user_id,
            &session.role,
            eleve_id,
        )
        .await
        .map_err(map_db)?;
    Ok((
        StatusCode::CREATED,
        [(header::CACHE_CONTROL, "no-store")],
        Json(ConversationOuverteDto { id }),
    ))
}

async fn conversations(
    State(state): State<AppState>,
    session: EntSession,
) -> Res<impl IntoResponse> {
    let l = state
        .ent
        .ia_conversation_lister(session.etablissement_id, session.user_id, &session.role)
        .await
        .map_err(map_db)?;
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(l.into_iter().map(ConversationDto::from).collect::<Vec<_>>()),
    ))
}

async fn lire_conversation(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<impl IntoResponse> {
    let c = state
        .ent
        .ia_conversation_lire(session.etablissement_id, session.user_id, &session.role, id)
        .await
        .map_err(map_db)?;
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(ConversationCompleteDto::from(c)),
    ))
}

/// **Aucun historique n'est reçu** : seul le nouveau message l'est (R-CH11). Tout autre champ est refusé.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct QuestionBody {
    question: String,
}

async fn poser_question(
    State(state): State<AppState>,
    session: EntSession,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(b): Json<QuestionBody>,
) -> Res<impl IntoResponse> {
    controler_origine(&headers)?;
    let c = state
        .ent
        .ia_conversation_poser(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            &b.question,
        )
        .await
        .map_err(map_db)?;
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(ConversationCompleteDto::from(c)),
    ))
}

async fn effacer_conversation(
    State(state): State<AppState>,
    session: EntSession,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    controler_origine(&headers)?;
    state
        .ent
        .ia_conversation_effacer(session.etablissement_id, session.user_id, &session.role, id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PreferencesDto {
    ton: String,
    longueur: String,
}

async fn lire_preferences(
    State(state): State<AppState>,
    session: EntSession,
) -> Res<impl IntoResponse> {
    let p = state
        .ent
        .ia_preferences_lire(session.etablissement_id, session.user_id, &session.role)
        .await
        .map_err(map_db)?;
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(PreferencesDto {
            ton: p.ton.code().to_owned(),
            longueur: p.longueur.code().to_owned(),
        }),
    ))
}

async fn ecrire_preferences(
    State(state): State<AppState>,
    session: EntSession,
    headers: HeaderMap,
    Json(b): Json<PreferencesDto>,
) -> Res<impl IntoResponse> {
    controler_origine(&headers)?;
    let (Some(ton), Some(longueur)) = (
        ent_db::ia_conversations::TonIa::depuis_code(&b.ton),
        ent_db::ia_conversations::LongueurIa::depuis_code(&b.longueur),
    ) else {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "préférence inconnue".to_owned(),
        ));
    };
    let p = state
        .ent
        .ia_preferences_ecrire(
            session.etablissement_id,
            session.user_id,
            &session.role,
            ent_db::ia_conversations::PreferencesIa { ton, longueur },
        )
        .await
        .map_err(map_db)?;
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(PreferencesDto {
            ton: p.ton.code().to_owned(),
            longueur: p.longueur.code().to_owned(),
        }),
    ))
}

#[derive(Debug, Serialize)]
struct FormationDto {
    exigee: bool,
    suivie_le: Option<DateTime<Utc>>,
    usage_permis: bool,
}

impl From<ent_db::ia_conversations::FormationIa> for FormationDto {
    fn from(f: ent_db::ia_conversations::FormationIa) -> Self {
        Self {
            exigee: f.exigee,
            suivie_le: f.suivie_le,
            usage_permis: f.usage_permis(),
        }
    }
}

async fn lire_formation(
    State(state): State<AppState>,
    session: EntSession,
) -> Res<impl IntoResponse> {
    let f = state
        .ent
        .ia_formation_lire(session.etablissement_id, session.user_id, &session.role)
        .await
        .map_err(map_db)?;
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(FormationDto::from(f)),
    ))
}

async fn formation_suivie(
    State(state): State<AppState>,
    session: EntSession,
    headers: HeaderMap,
) -> Res<impl IntoResponse> {
    controler_origine(&headers)?;
    let f = state
        .ent
        .ia_formation_suivie(session.etablissement_id, session.user_id, &session.role)
        .await
        .map_err(map_db)?;
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(FormationDto::from(f)),
    ))
}

// ───────────────────────────── brouillons ─────────────────────────────

/// Paramètre résolu d'une commande : exactement une valeur renseignée.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ParametreBody {
    nom: String,
    uuid: Option<Uuid>,
    date: Option<NaiveDate>,
    entier: Option<i64>,
    code: Option<String>,
    booleen: Option<bool>,
}

impl ParametreBody {
    fn en_parametre(self) -> Result<Parametre, (StatusCode, String)> {
        let valeurs = [
            self.uuid.map(Valeur::Uuid),
            self.date.map(Valeur::Date),
            self.entier.map(Valeur::Entier),
            self.code.map(Valeur::Code),
            self.booleen.map(Valeur::Booleen),
        ];
        let mut it = valeurs.into_iter().flatten();
        match (it.next(), it.next()) {
            (Some(v), None) => Ok(Parametre {
                nom: self.nom,
                valeur: v,
            }),
            _ => Err((
                StatusCode::UNPROCESSABLE_ENTITY,
                "un paramètre porte exactement une valeur".to_owned(),
            )),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PreparerBody {
    commande: String,
    #[serde(default)]
    parametres: Vec<ParametreBody>,
}

#[derive(Debug, Serialize)]
struct ElementDto {
    rang: i16,
    apercu: String,
    retenu: bool,
}

#[derive(Debug, Serialize)]
struct BrouillonDto {
    id: Uuid,
    commande: String,
    niveau: String,
    etat: &'static str,
    /// Aperçu rédigé par le socle propriétaire, rendu tel quel par le serveur (jamais par le modèle).
    apercu: String,
    expire_le: DateTime<Utc>,
    elements: Vec<ElementDto>,
    /// Vrai pour N3 : la confirmation demande une session ouverte par passkey.
    authentification_forte_requise: bool,
}

fn vue_dto(v: ent_db::brouillons::BrouillonVue) -> BrouillonDto {
    BrouillonDto {
        id: v.id,
        authentification_forte_requise: v.niveau == "N3",
        commande: v.commande_code,
        niveau: v.niveau,
        etat: v.etat.code(),
        apercu: v.apercu_texte,
        expire_le: v.expire_le,
        elements: v
            .elements
            .into_iter()
            .map(|e| ElementDto {
                rang: e.rang,
                apercu: e.apercu_ligne,
                retenu: e.retenu,
            })
            .collect(),
    }
}

async fn preparer_brouillon(
    State(state): State<AppState>,
    session: EntSession,
    headers: HeaderMap,
    Json(b): Json<PreparerBody>,
) -> Res<impl IntoResponse> {
    if !meme_origine(&headers) {
        return Err((StatusCode::FORBIDDEN, "origine refusée".to_owned()));
    }
    let parametres = b
        .parametres
        .into_iter()
        .map(ParametreBody::en_parametre)
        .collect::<Result<Vec<_>, _>>()?;
    let id = state
        .ent
        .ia_brouillon_preparer(
            session.etablissement_id,
            session.user_id,
            &session.role,
            &b.commande,
            parametres,
            None,
        )
        .await
        .map_err(map_db)?;
    let v = state
        .ent
        .brouillon_lire_pour_acteur(session.etablissement_id, session.user_id, id)
        .await
        .map_err(map_db)?
        .ok_or((StatusCode::NOT_FOUND, "introuvable".to_owned()))?;
    Ok((
        StatusCode::CREATED,
        [(header::CACHE_CONTROL, "no-store")],
        Json(vue_dto(v)),
    ))
}

async fn lire_brouillon(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<impl IntoResponse> {
    let v = state
        .ent
        .brouillon_lire_pour_acteur(session.etablissement_id, session.user_id, id)
        .await
        .map_err(map_db)?
        .ok_or((StatusCode::NOT_FOUND, "introuvable".to_owned()))?;
    // L'aperçu ne se met jamais en cache et ne s'affiche pas dans un cadre tiers (clickjacking sur la confirmation).
    Ok((
        [
            (header::CACHE_CONTROL, "no-store"),
            (header::X_FRAME_OPTIONS, "DENY"),
            (header::CONTENT_SECURITY_POLICY, "frame-ancestors 'none'"),
        ],
        Json(vue_dto(v)),
    ))
}

/// Une demande venue d'une autre origine ne confirme rien : si `Origin` est présent, il désigne le même hôte que la requête.
fn meme_origine(h: &HeaderMap) -> bool {
    let Some(origine) = h.get(header::ORIGIN) else {
        return true;
    };
    let Ok(origine) = origine.to_str() else {
        return false;
    };
    let hote = h
        .get("x-forwarded-host")
        .or_else(|| h.get(header::HOST))
        .and_then(|v| v.to_str().ok())
        .map(|v| {
            v.split(',')
                .next()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase()
        });
    let Some(hote) = hote else { return false };
    let sans_schema = origine
        .split_once("://")
        .map(|(_, r)| r)
        .unwrap_or(origine)
        .to_ascii_lowercase();
    sans_schema == hote
}

#[derive(Debug, Serialize)]
#[serde(tag = "issue", rename_all = "snake_case")]
enum ConfirmationDto {
    Execute { rejeu: bool, resume: String },
    ReverificationRefusee { nouvel_apercu: String },
}

/// Confirme un brouillon. **Corps vide** : aucun paramètre n'est accepté (tout vient du brouillon).
async fn confirmer_brouillon(
    State(state): State<AppState>,
    session: EntSession,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    corps: Bytes,
) -> Res<impl IntoResponse> {
    if !meme_origine(&headers) {
        return Err((StatusCode::FORBIDDEN, "origine refusée".to_owned()));
    }
    if !corps.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "la confirmation n'accepte aucun paramètre".to_owned(),
        ));
    }
    let fort = session.assurance == ent_db::AssuranceSession::Passkey;
    let issue = state
        .ent
        .ia_brouillon_confirmer(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            fort,
        )
        .await
        .map_err(map_db)?;
    let (statut, dto) = match issue {
        IssueConfirmation::Execute { rejeu, resume } => {
            (StatusCode::OK, ConfirmationDto::Execute { rejeu, resume })
        }
        // Rien n'a été exécuté : 409, le nouvel aperçu est à relire.
        IssueConfirmation::ReverificationRefusee { nouvel_apercu } => (
            StatusCode::CONFLICT,
            ConfirmationDto::ReverificationRefusee { nouvel_apercu },
        ),
    };
    Ok((statut, [(header::CACHE_CONTROL, "no-store")], Json(dto)))
}

async fn abandonner_brouillon(
    State(state): State<AppState>,
    session: EntSession,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    if !meme_origine(&headers) {
        return Err((StatusCode::FORBIDDEN, "origine refusée".to_owned()));
    }
    state
        .ent
        .ia_brouillon_abandonner(session.etablissement_id, session.user_id, id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RetenirBody {
    retenu: bool,
}

async fn retenir_element(
    State(state): State<AppState>,
    session: EntSession,
    headers: HeaderMap,
    Path((id, rang)): Path<(Uuid, i16)>,
    Json(b): Json<RetenirBody>,
) -> Res<StatusCode> {
    if !meme_origine(&headers) {
        return Err((StatusCode::FORBIDDEN, "origine refusée".to_owned()));
    }
    state
        .ent
        .ia_brouillon_retenir(
            session.etablissement_id,
            session.user_id,
            id,
            rang,
            b.retenu,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origine_meme_hote_seulement() {
        let mut h = HeaderMap::new();
        h.insert(header::HOST, "ent.exemple.fr".parse().unwrap());
        assert!(meme_origine(&h), "sans Origin (client natif) : admis");
        h.insert(header::ORIGIN, "https://ent.exemple.fr".parse().unwrap());
        assert!(meme_origine(&h));
        h.insert(header::ORIGIN, "https://autre.exemple.fr".parse().unwrap());
        assert!(!meme_origine(&h));
        h.insert(
            header::ORIGIN,
            "https://ent.exemple.fr.evil.test".parse().unwrap(),
        );
        assert!(!meme_origine(&h));
    }

    #[test]
    fn csv_neutralise_les_formules() {
        assert_eq!(cellule_csv("=1+1"), "'=1+1");
        assert_eq!(cellule_csv("a;b"), "\"a;b\"");
        assert_eq!(cellule_csv("simple"), "simple");
    }

    #[test]
    fn un_parametre_porte_une_seule_valeur() {
        let ok = ParametreBody {
            nom: "publication_id".into(),
            uuid: Some(Uuid::nil()),
            date: None,
            entier: None,
            code: None,
            booleen: None,
        };
        assert!(ok.en_parametre().is_ok());
        let deux = ParametreBody {
            nom: "x".into(),
            uuid: Some(Uuid::nil()),
            date: None,
            entier: Some(1),
            code: None,
            booleen: None,
        };
        assert!(deux.en_parametre().is_err());
        let zero = ParametreBody {
            nom: "x".into(),
            uuid: None,
            date: None,
            entier: None,
            code: None,
            booleen: None,
        };
        assert!(zero.en_parametre().is_err());
    }
}
