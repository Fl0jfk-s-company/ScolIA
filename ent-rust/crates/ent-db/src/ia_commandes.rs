//! Socle 30 (assistant IA), lot CH3b : commandes préparables par l'assistant, préparation, confirmation et re-vérification.
//!
//! **Principes (R-CH17 à R-CH20).**
//! - Une commande **se simule d'abord** : la simulation lit l'état réel, écrit **rien** (transaction annulée), et rend un aperçu **écrit par le
//!   socle** (jamais par le modèle) avec l'état simulé dont l'empreinte est figée dans le brouillon.
//! - La **confirmation** n'accepte aucun paramètre : tout vient du brouillon. Elle relit les droits **maintenant**, resimule, et si l'état
//!   simulé a changé depuis l'aperçu, le brouillon passe `refuse_reverification` : jamais d'exécution silencieuse d'autre chose que ce qui
//!   a été montré.
//! - L'**exécution** a lieu dans **une seule transaction** : le fait, le journal métier (`origine = assistant:<brouillon>`, acteur = la
//!   personne réelle), le journal de l'IA et l'événement du brouillon. Le rejeu d'un brouillon déjà exécuté n'a aucun second effet.
//! - La route de confirmation **n'est pas une capacité** : aucune tâche de l'assistant ne l'appelle.
//!
//! Ce lot fournit le mécanisme et une première commande réelle de niveau N1 (`annonce.marquer_lue`) ; chaque socle ajoute les siennes
//! (lot CH6a) en ajoutant une variante à [`CommandeIa`].
//!
//! **`message.envoyer_brouillon`** (socle 16, N3, irréversible) : le texte est enregistré comme **brouillon de messagerie** (strictement
//! personnel), la carte montre l'aperçu écrit par le serveur (élève, destinataires, objet, texte). À la confirmation, l'envoi passe par
//! **le service de l'écran** (`envoyer_brouillon_for_actor` : plages calmes, matrice de messagerie, droits de lecture du fil). La carte ne
//! porte que l'identifiant du brouillon ; l'empreinte contient sa date de modification et ses destinataires. L'envoi ouvre ses propres
//! transactions : s'il réussit puis que la validation finale échoue, le brouillon de messagerie est déjà supprimé, un rejeu échoue en
//! « introuvable » et ne renvoie jamais le message.

use crate::brouillons::{NouveauBrouillon, NouvelElement, OrigineBrouillon};
use crate::ia_journal::{ia_journal_ecrire, DecisionJournal, EntreeJournal};
use crate::ia_repo::DOMAINE_JOURNAL_IA;
use crate::internat_nuit::{conflit, db, refus};
use crate::msg_m4::{BrouillonSaisie, BrouillonVu};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use domain_eleve::brouillon::{self, Etat, Evenement, Parametre, Valeur};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_ia::{NiveauConfirmation, Profil};
use sqlx::PgConnection;
use uuid::Uuid;

/// Code de tâche écrit au journal de l'IA pour une confirmation de brouillon (la confirmation n'est pas une capacité).
pub const TACHE_CONFIRMATION: &str = "brouillon.confirmer";

/// Contexte d'une commande : la personne réelle, jamais l'assistant.
#[derive(Debug, Clone, Copy)]
pub struct ContexteCommande<'a> {
    pub etab: Uuid,
    pub acteur: Uuid,
    pub role: &'a str,
    pub brouillon_id: Option<Uuid>,
}

/// Résultat d'une simulation : rien n'a été écrit.
#[derive(Debug, Clone)]
pub struct Simulation {
    /// Aperçu rédigé par le socle, montré tel quel.
    pub apercu_texte: String,
    /// Éléments décochables (lot), dans l'ordre d'affichage.
    pub elements: Vec<NouvelElement>,
    /// Condensé de l'état lu, figé dans l'empreinte du brouillon.
    pub etat_simule: String,
    /// Raisons prévisibles d'échec : si non vide, le brouillon n'est pas créé.
    pub echecs_previsibles: Vec<&'static str>,
}

/// Commandes que l'assistant sait **préparer**. Liste fermée dans le code : ni le modèle ni un réglage n'y ajoute rien.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandeIa {
    /// Marque une annonce adressée à la personne comme lue (écriture interne réversible : N1).
    AnnonceMarquerLue,
    /// Envoie le message préparé (irréversible : N3).
    MessageEnvoyerBrouillon,
    /// Enregistre l'absence qu'un responsable vient d'annoncer à l'accueil (annulable à l'écran : N2).
    AbsenceDeclarer,
}

impl CommandeIa {
    pub const TOUTES: [CommandeIa; 3] = [
        Self::AnnonceMarquerLue,
        Self::MessageEnvoyerBrouillon,
        Self::AbsenceDeclarer,
    ];

    pub const fn code(self) -> &'static str {
        match self {
            Self::AnnonceMarquerLue => "annonce.marquer_lue",
            Self::MessageEnvoyerBrouillon => COMMANDE_MESSAGE_ENVOYER,
            Self::AbsenceDeclarer => COMMANDE_ABSENCE_DECLARER,
        }
    }

    pub fn depuis_code(code: &str) -> Option<Self> {
        Self::TOUTES.into_iter().find(|c| c.code() == code)
    }

    /// Niveau de confirmation fixé par le socle propriétaire (l'établissement ne peut que le monter).
    pub const fn niveau(self) -> NiveauConfirmation {
        match self {
            Self::AnnonceMarquerLue => NiveauConfirmation::N1,
            Self::MessageEnvoyerBrouillon => NiveauConfirmation::N3,
            Self::AbsenceDeclarer => NiveauConfirmation::N2,
        }
    }

    /// Droit nécessaire en plus de `ia.utiliser`, s'il y en a un (la commande vérifie en plus la portée sur l'objet).
    pub const fn droit(self) -> Option<Action> {
        match self {
            Self::AnnonceMarquerLue | Self::MessageEnvoyerBrouillon => None,
            Self::AbsenceDeclarer => Some(Action::AbsencesDeclarer),
        }
    }

    async fn simuler(
        self,
        conn: &mut PgConnection,
        ctx: &ContexteCommande<'_>,
        params: &[Parametre],
    ) -> Result<Simulation, EntDbError> {
        match self {
            Self::AnnonceMarquerLue => annonce_marquer_lue_simuler(conn, ctx, params).await,
            Self::MessageEnvoyerBrouillon => message_simuler(conn, ctx, params).await,
            Self::AbsenceDeclarer => crate::ia_declaration::simuler(conn, ctx, params).await,
        }
    }

    async fn executer(
        self,
        ent: &PgEnt,
        conn: &mut PgConnection,
        ctx: &ContexteCommande<'_>,
        params: &[Parametre],
        retenus: &[i16],
    ) -> Result<String, EntDbError> {
        match self {
            Self::AnnonceMarquerLue => {
                annonce_marquer_lue_executer(conn, ctx, params, retenus).await
            }
            Self::MessageEnvoyerBrouillon => {
                let id = param_uuid(params, PARAM_BROUILLON)?;
                ent.envoyer_brouillon_for_actor(ctx.etab, ctx.acteur, ctx.role, id)
                    .await?;
                Ok("Message envoyé.".to_owned())
            }
            Self::AbsenceDeclarer => crate::ia_declaration::executer(ent, conn, ctx, params).await,
        }
    }
}

pub(crate) fn param_uuid(params: &[Parametre], nom: &str) -> Result<Uuid, EntDbError> {
    match params.iter().find(|p| p.nom == nom).map(|p| &p.valeur) {
        Some(Valeur::Uuid(u)) => Ok(*u),
        _ => Err(refus("paramètre de commande manquant ou mal typé")),
    }
}

// ───────────────────────────── annonce.marquer_lue ─────────────────────────────

const ANNONCE_ADRESSEE: &str = "SELECT p.version_courante, v.titre,
        EXISTS (SELECT 1 FROM ent_pub_lecture l WHERE l.etablissement_id = p.etablissement_id AND l.publication_id = p.id
                   AND l.user_id = d.user_id AND COALESCE(l.version_numero, 1) >= p.version_courante) AS deja_lue
   FROM ent_pub_destinataire d
   JOIN ent_pub_publication p ON p.etablissement_id = d.etablissement_id AND p.id = d.publication_id AND p.statut = 'publiee' AND NOT ent_pub_est_suspendue(p.etablissement_id, p.id)
   JOIN ent_pub_version v ON v.etablissement_id = p.etablissement_id AND v.publication_id = p.id AND v.numero = p.version_courante
  WHERE d.etablissement_id = $1 AND d.user_id = $2 AND d.publication_id = $4 AND d.retire_le IS NULL
    AND (d.eleve_id IS NULL OR $3 <> 'parent' OR EXISTS (
        SELECT 1 FROM ent_eleve_lien_communicant c
         WHERE c.etablissement_id = d.etablissement_id AND c.eleve_id = d.eleve_id AND c.user_id = d.user_id))
  LIMIT 1";

async fn annonce_marquer_lue_simuler(
    conn: &mut PgConnection,
    ctx: &ContexteCommande<'_>,
    params: &[Parametre],
) -> Result<Simulation, EntDbError> {
    let publication = param_uuid(params, "publication_id")?;
    let ligne: Option<(i32, String, bool)> = sqlx::query_as(ANNONCE_ADRESSEE)
        .bind(ctx.etab)
        .bind(ctx.acteur)
        .bind(ctx.role)
        .bind(publication)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
    // Une annonce non adressée à la personne n'existe pas pour elle : même réponse qu'une annonce inconnue (aucune énumération).
    let Some((version, titre, deja_lue)) = ligne else {
        return Ok(Simulation {
            apercu_texte: String::new(),
            elements: Vec::new(),
            etat_simule: String::new(),
            echecs_previsibles: vec!["annonce_introuvable"],
        });
    };
    let echecs = if deja_lue {
        vec!["deja_lue"]
    } else {
        Vec::new()
    };
    Ok(Simulation {
        apercu_texte: format!("Marquer l'annonce « {titre} » comme lue."),
        elements: Vec::new(),
        etat_simule: format!("annonce:{publication};version:{version};lue:{deja_lue}"),
        echecs_previsibles: echecs,
    })
}

async fn annonce_marquer_lue_executer(
    conn: &mut PgConnection,
    ctx: &ContexteCommande<'_>,
    params: &[Parametre],
    _retenus: &[i16],
) -> Result<String, EntDbError> {
    let publication = param_uuid(params, "publication_id")?;
    let ligne: Option<(i32, String, bool)> = sqlx::query_as(ANNONCE_ADRESSEE)
        .bind(ctx.etab)
        .bind(ctx.acteur)
        .bind(ctx.role)
        .bind(publication)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
    let (version, _, _) = ligne.ok_or_else(|| refus("annonce introuvable"))?;
    sqlx::query(
        "INSERT INTO ent_pub_lecture (etablissement_id, publication_id, user_id, lu_le, version_numero)
         VALUES ($1,$2,$3, ent_aujourdhui_etab($1), $4)
         ON CONFLICT (etablissement_id, publication_id, user_id)
         DO UPDATE SET lu_le = EXCLUDED.lu_le, version_numero = EXCLUDED.version_numero
          WHERE COALESCE(ent_pub_lecture.version_numero, 1) < EXCLUDED.version_numero",
    )
    .bind(ctx.etab)
    .bind(publication)
    .bind(ctx.acteur)
    .bind(version)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok("Annonce marquée comme lue.".to_owned())
}

// ───────────────────────────── message.envoyer_brouillon ─────────────────────────────

pub const COMMANDE_MESSAGE_ENVOYER: &str = "message.envoyer_brouillon";
pub const COMMANDE_ABSENCE_DECLARER: &str = "assiduite.absence.declarer";
const PARAM_BROUILLON: &str = "brouillon_id";
/// Longueur du début du message montré dans l'aperçu (le texte entier reste lisible dans les brouillons de la messagerie).
const APERCU_CORPS_MAX: usize = 1500;

/// Cible d'un message préparé : une réponse dans un fil, ou un premier message à propos d'un élève.
#[derive(Debug, Clone, Copy)]
pub enum CibleMessage {
    Fil(Uuid),
    Eleve(Uuid),
}

/// À qui le message partira : élève concerné, objet et destinataires, tels que lus maintenant.
struct Cible {
    eleve: String,
    sujet: String,
    destinataires: Vec<String>,
}

async fn lire_cible(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
    b: &BrouillonVu,
) -> Result<Cible, EntDbError> {
    let (eleve_id, sujet, destinataires): (Option<Uuid>, String, Vec<(String,)>) = match b.fil_id {
        Some(fil) => {
            let (eleve, sujet): (Option<Uuid>, String) = sqlx::query_as(
                "SELECT eleve_id, sujet FROM ent_msg_fil WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(fil)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?
            .ok_or(EntDbError::Domain(DomainError::NotFound))?;
            let d: Vec<(String,)> = sqlx::query_as(
                "SELECT btrim(COALESCE(x.prenom, '') || ' ' || COALESCE(x.nom, '')) FROM ent_msg_participant p
                   LEFT JOIN LATERAL (
                        SELECT prenom, nom FROM ent_personne WHERE etablissement_id = p.etablissement_id AND id = p.personne_id
                           AND user_id IS DISTINCT FROM $3
                        UNION ALL
                        SELECT prenom, nom FROM ent_eleve WHERE etablissement_id = p.etablissement_id AND id = p.eleve_id
                   ) x ON true
                  WHERE p.etablissement_id = $1 AND p.fil_id = $2 AND p.au IS NULL AND p.suspendu_le IS NULL AND x.nom IS NOT NULL
                  ORDER BY 1",
            )
            .bind(etab)
            .bind(fil)
            .bind(acteur)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
            (eleve, sujet, d)
        }
        None => {
            let d: Vec<(String,)> = sqlx::query_as(
                "SELECT DISTINCT COALESCE(u.display_name, 'responsable sans nom') FROM ent_eleve_lien_communicant c
                   JOIN ent_user u ON u.id = c.user_id
                  WHERE c.etablissement_id = $1 AND c.eleve_id = $2 AND c.user_id <> $3 ORDER BY 1",
            )
            .bind(etab)
            .bind(b.eleve_id)
            .bind(acteur)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
            (b.eleve_id, b.sujet.clone(), d)
        }
    };
    let eleve: Option<(String,)> = sqlx::query_as(
        "SELECT btrim(prenom || ' ' || nom) FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(eleve_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    Ok(Cible {
        eleve: eleve.map(|e| e.0).unwrap_or_default(),
        sujet,
        destinataires: destinataires.into_iter().map(|d| d.0).collect(),
    })
}

fn apercu_message(b: &BrouillonVu, c: &Cible) -> String {
    let debut: String = b.corps.chars().take(APERCU_CORPS_MAX).collect();
    // Une coupe se dit : la personne ne doit pas confirmer un texte qu'elle croit avoir lu en entier.
    let total = b.corps.chars().count();
    let suite = if total > APERCU_CORPS_MAX {
        format!(
            "…\n\n[Aperçu coupé : seuls les {APERCU_CORPS_MAX} premiers caractères sur {total} sont affichés. Relisez le \
             message entier dans les brouillons de la messagerie avant de confirmer.]"
        )
    } else {
        String::new()
    };
    let nature = if b.fil_id.is_some() {
        "Réponse dans un fil existant"
    } else {
        "Nouveau message"
    };
    let destinataires = if c.destinataires.is_empty() {
        "responsables de l'élève (liste établie à l'envoi)".to_owned()
    } else {
        c.destinataires.join(", ")
    };
    format!(
        "{nature}\nÉlève : {}\nDestinataires : {destinataires}\nObjet : {}\nRemise : à la confirmation, sous réserve des plages calmes de l'établissement.\n\n{debut}{suite}\n\nUn message envoyé ne se reprend pas.",
        c.eleve, c.sujet
    )
}

fn etat_message(b: &BrouillonVu, c: &Cible) -> String {
    format!(
        "brouillon:{}:{}:{};a:{};objet:{}",
        b.id,
        b.maj_le.timestamp_micros(),
        b.corps.chars().count(),
        c.destinataires.join("|"),
        c.sujet
    )
}

async fn lire_brouillon_message(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
    id: Uuid,
) -> Result<BrouillonVu, EntDbError> {
    sqlx::query_as::<_, BrouillonVu>(
        "SELECT id, fil_id, eleve_id, sujet, corps, maj_le FROM ent_msg_brouillon
          WHERE etablissement_id = $1 AND id = $2 AND auteur_user_id = $3 AND expire_le > now()",
    )
    .bind(etab)
    .bind(id)
    .bind(acteur)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or(EntDbError::Domain(DomainError::NotFound))
}

async fn message_simuler(
    conn: &mut PgConnection,
    ctx: &ContexteCommande<'_>,
    params: &[Parametre],
) -> Result<Simulation, EntDbError> {
    let id = param_uuid(params, PARAM_BROUILLON)?;
    let b = lire_brouillon_message(&mut *conn, ctx.etab, ctx.acteur, id).await?;
    let c = lire_cible(conn, ctx.etab, ctx.acteur, &b).await?;
    Ok(Simulation {
        apercu_texte: apercu_message(&b, &c),
        elements: Vec::new(),
        etat_simule: etat_message(&b, &c),
        echecs_previsibles: Vec::new(),
    })
}

impl PgEnt {
    /// Personnel à qui l'assistant est ouvert ; le droit sur l'objet lu reste vérifié par son service.
    pub(crate) async fn ia_exiger_personnel(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if matches!(role, "parent" | "eleve") {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.ia_ouverte_pour(&mut tx, etab, acteur, role).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Personnel à qui l'assistant est ouvert et qui détient le droit de la commande.
    pub(crate) async fn ia_exiger_commande(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        droit: Action,
    ) -> Result<(), EntDbError> {
        if matches!(role, "parent" | "eleve") {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.ia_ouverte_pour(&mut tx, etab, acteur, role).await?;
        if !self
            .a_action_etablissement_conn(&mut tx, etab, acteur, role, droit)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// À appeler **avant** tout envoi au modèle pour un message : droit sur la cible (mêmes contrôles que l'écran), puis marque « hors IA »
    /// (R-CH31). Rend `false` si l'élève visé, ou un élève du fil, porte la marque.
    pub async fn ia_cible_message_ouverte(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        fil_id: Option<Uuid>,
        eleve_id: Option<Uuid>,
    ) -> Result<bool, EntDbError> {
        let eleves = self
            .verifier_cible_message_for_actor(etab, acteur, role, fil_id, eleve_id)
            .await?;
        Ok(self.ia_exclus_parmi(etab, &eleves).await?.is_empty())
    }

    /// Enregistre le texte rédigé comme brouillon de messagerie de la personne (mêmes contrôles d'accès que l'écran), puis crée la carte
    /// de confirmation `message.envoyer_brouillon` (N3). Rend l'identifiant de la **carte**.
    #[allow(clippy::too_many_arguments)]
    pub async fn ia_message_preparer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cible: CibleMessage,
        sujet: &str,
        corps: &str,
        conversation_id: Option<Uuid>,
    ) -> Result<Uuid, EntDbError> {
        let (fil_id, eleve_id) = match cible {
            CibleMessage::Fil(f) => (Some(f), None),
            CibleMessage::Eleve(e) => (None, Some(e)),
        };
        let brouillon = self
            .enregistrer_brouillon_for_actor(
                etab,
                acteur,
                role,
                BrouillonSaisie {
                    id: None,
                    fil_id,
                    eleve_id,
                    sujet: sujet.to_string(),
                    corps: corps.to_string(),
                },
            )
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ctx = ContexteCommande {
            etab,
            acteur,
            role,
            brouillon_id: None,
        };
        let parametres = vec![Parametre {
            nom: PARAM_BROUILLON.to_string(),
            valeur: Valeur::Uuid(brouillon),
        }];
        let sim = message_simuler(&mut tx, &ctx, &parametres).await?;
        tx.rollback().await.map_err(db)?;
        self.brouillon_creer(
            etab,
            NouveauBrouillon {
                origine: OrigineBrouillon::Assistant,
                commande_code: COMMANDE_MESSAGE_ENVOYER.to_string(),
                auteur_user_id: Some(acteur),
                destinataire: None,
                regle_execution_id: None,
                conversation_id,
                niveau: NiveauConfirmation::N3.code().to_string(),
                apercu_texte: sim.apercu_texte,
                commentaire_ia: None,
                parametres,
                elements: vec![],
                etat_simule: sim.etat_simule,
                validite_minutes: Some(60),
                session_creation_id: None,
            },
        )
        .await
    }
}

// ───────────────────────────── préparation et confirmation ─────────────────────────────

/// Ce que rend la confirmation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IssueConfirmation {
    /// La commande s'est exécutée (`rejeu` : le brouillon l'était déjà, aucun second effet).
    Execute { rejeu: bool, resume: String },
    /// L'état a changé depuis l'aperçu : rien n'a été exécuté ; le nouvel aperçu est à relire.
    ReverificationRefusee { nouvel_apercu: String },
}

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

/// Seules les valeurs d'identifiant, de date, d'entier, de code et de booléen décrivent une commande ; jamais de jeton.
fn controler_parametres(params: &[Parametre]) -> Result<(), EntDbError> {
    brouillon::verifier_parametres(params).map_err(|_| refus("paramètre de commande invalide"))
}

impl PgEnt {
    /// L'assistant est-il ouvert à cette personne ? `ia.utiliser` **et** réglage actif (coupe-circuit) ; sinon refus neutre.
    async fn ia_ouverte_pour(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if !self
            .a_action_etablissement_conn(conn, etab, acteur, role, Action::IaUtiliser)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let actif: Option<bool> =
            sqlx::query_scalar("SELECT actif FROM ent_ia_reglage WHERE etablissement_id = $1")
                .bind(etab)
                .fetch_optional(&mut *conn)
                .await
                .map_err(db)?;
        if actif != Some(true) {
            return Err(EntDbError::Forbidden);
        }
        Ok(())
    }

    /// Niveau exigé : celui du socle, monté au plancher de l'établissement pour les commandes préparées (jamais descendu).
    async fn ia_niveau_exige(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        commande: CommandeIa,
    ) -> Result<NiveauConfirmation, EntDbError> {
        let plancher: Option<String> = sqlx::query_scalar(
            "SELECT max(niveau_minimal) FROM ent_ia_tache_ouverte WHERE etablissement_id = $1 AND profil = $2 AND ouverte AND niveau_minimal IS NOT NULL",
        )
        .bind(etab)
        .bind(Profil::Personnel.code())
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        Ok(commande
            .niveau()
            .avec_plancher(plancher.as_deref().and_then(NiveauConfirmation::depuis)))
    }

    /// La simulation d'un message montre le sujet et les destinataires du fil : la personne doit pouvoir le lire **maintenant**
    /// (`peut_lire_fil`), pas seulement au jour où elle a écrit son brouillon. Un brouillon déjà parti n'a plus rien à montrer.
    async fn ia_cible_message_relue(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        commande: CommandeIa,
        parametres: &[Parametre],
    ) -> Result<(), EntDbError> {
        if commande == CommandeIa::AbsenceDeclarer {
            return self
                .ia_declaration_exiger_eleve(etab, acteur, role, parametres)
                .await;
        }
        if commande != CommandeIa::MessageEnvoyerBrouillon {
            return Ok(());
        }
        let id = param_uuid(parametres, PARAM_BROUILLON)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let b = lire_brouillon_message(&mut tx, etab, acteur, id).await;
        tx.commit().await.map_err(db)?;
        match b {
            Ok(b) => self
                .verifier_cible_message_for_actor(etab, acteur, role, b.fil_id, b.eleve_id)
                .await
                .map(|_| ()),
            Err(EntDbError::Domain(DomainError::NotFound)) => Ok(()),
            Err(e) => Err(e),
        }
    }

    /// Prépare un brouillon pour une commande connue. **Rien n'est exécuté** : la simulation s'exécute dans une transaction annulée.
    /// Rend l'identifiant du brouillon, ou un refus si la simulation prévoit un échec.
    pub async fn ia_brouillon_preparer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        commande_code: &str,
        parametres: Vec<Parametre>,
        conversation_id: Option<Uuid>,
    ) -> Result<Uuid, EntDbError> {
        // Profil « personnel » seulement : l'ouverture aux familles et aux élèves relève des lots CH12 et CH13.
        if matches!(role, "parent" | "eleve") {
            return Err(EntDbError::Forbidden);
        }
        let commande = CommandeIa::depuis_code(commande_code)
            .ok_or_else(|| refus("commande inconnue de l'assistant"))?;
        controler_parametres(&parametres)?;
        self.ia_cible_message_relue(etab, acteur, role, commande, &parametres)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.ia_ouverte_pour(&mut tx, etab, acteur, role).await?;
        if let Some(d) = commande.droit() {
            if !self
                .a_action_etablissement_conn(&mut tx, etab, acteur, role, d)
                .await?
            {
                return Err(EntDbError::Forbidden);
            }
        }
        let niveau = self.ia_niveau_exige(&mut tx, etab, commande).await?;
        let ctx = ContexteCommande {
            etab,
            acteur,
            role,
            brouillon_id: None,
        };
        let sim = commande.simuler(&mut tx, &ctx, &parametres).await?;
        // La simulation n'écrit rien : on annule dans tous les cas.
        tx.rollback().await.map_err(db)?;
        if let Some(raison) = sim.echecs_previsibles.first() {
            return Err(match *raison {
                "annonce_introuvable" => introuvable(),
                "deja_lue" => conflit("déjà fait : rien à préparer"),
                _ => conflit("la commande échouerait en l'état"),
            });
        }
        self.brouillon_creer(
            etab,
            NouveauBrouillon {
                origine: OrigineBrouillon::Assistant,
                commande_code: commande.code().to_owned(),
                auteur_user_id: Some(acteur),
                destinataire: None,
                regle_execution_id: None,
                conversation_id,
                niveau: niveau.code().to_owned(),
                apercu_texte: sim.apercu_texte,
                commentaire_ia: None,
                parametres,
                elements: sim.elements,
                etat_simule: sim.etat_simule,
                validite_minutes: None,
                session_creation_id: None,
            },
        )
        .await
    }

    /// Confirme un brouillon : **corps vide**, tout vient du brouillon (R-CH18). `authentification_forte` : la session a été ouverte par
    /// passkey (exigé pour N3).
    ///
    /// Ordre : brouillon de la personne (sinon introuvable) → état et délai → niveau → droits relus maintenant → re-vérification de l'état
    /// simulé → exécution et journaux dans une seule transaction. Un échec métier à l'exécution annule tout et marque le brouillon `echec`.
    pub async fn ia_brouillon_confirmer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        authentification_forte: bool,
    ) -> Result<IssueConfirmation, EntDbError> {
        let vue = self
            .brouillon_lire_pour_acteur(etab, acteur, id)
            .await?
            .ok_or_else(introuvable)?;
        // Seul l'auteur confirme (un destinataire de file lit, ne confirme pas ici).
        if vue.auteur_user_id != Some(acteur) || vue.origine != OrigineBrouillon::Assistant {
            return Err(introuvable());
        }
        // Rejeu : déjà exécuté, même résultat, aucun second effet.
        if vue.etat == Etat::Execute {
            return Ok(IssueConfirmation::Execute {
                rejeu: true,
                resume: "Déjà exécuté.".to_owned(),
            });
        }
        if vue.etat != Etat::Propose {
            return Err(conflit("ce brouillon n'est plus confirmable"));
        }
        if matches!(role, "parent" | "eleve") {
            return Err(EntDbError::Forbidden);
        }
        let niveau_fige = NiveauConfirmation::depuis(&vue.niveau)
            .ok_or(EntDbError::SaisieInvalide("niveau de brouillon inconnu"))?;
        let commande = CommandeIa::depuis_code(&vue.commande_code)
            .ok_or_else(|| conflit("commande retirée : brouillon non exécutable"))?;
        self.ia_cible_message_relue(etab, acteur, role, commande, &vue.parametres)
            .await?;

        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Verrou du brouillon : deux confirmations simultanées se suivent, la seconde voit `execute` et rejoue.
        let etat_verrouille: Option<(String, bool)> = sqlx::query_as(
            "SELECT etat, (expire_le <= now()) FROM ent_brouillon_action WHERE etablissement_id = $1 AND id = $2 AND auteur_user_id = $3 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .bind(acteur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (etat, echu) = etat_verrouille.ok_or_else(introuvable)?;
        if etat == Etat::Execute.code() {
            tx.rollback().await.map_err(db)?;
            return Ok(IssueConfirmation::Execute {
                rejeu: true,
                resume: "Déjà exécuté.".to_owned(),
            });
        }
        if etat != Etat::Propose.code() {
            tx.rollback().await.map_err(db)?;
            return Err(conflit("ce brouillon n'est plus confirmable"));
        }
        if echu {
            tx.rollback().await.map_err(db)?;
            self.brouillon_appliquer(etab, None, id, Evenement::Expirer, Some("delai_depasse"))
                .await?;
            return Err(conflit("brouillon expiré"));
        }

        // Droits relus maintenant : l'assistant n'a jamais plus que la personne, et le coupe-circuit coupe aussi la confirmation.
        self.ia_ouverte_pour(&mut tx, etab, acteur, role).await?;
        if let Some(d) = commande.droit() {
            if !self
                .a_action_etablissement_conn(&mut tx, etab, acteur, role, d)
                .await?
            {
                return Err(EntDbError::Forbidden);
            }
        }

        // Le plancher de l'établissement peut avoir monté depuis la préparation : on prend le plus haut des deux.
        let niveau = niveau_fige.max(self.ia_niveau_exige(&mut tx, etab, commande).await?);
        if niveau == NiveauConfirmation::N3 && !authentification_forte {
            return Err(EntDbError::Forbidden);
        }

        // Re-vérification : l'état simulé d'aujourd'hui doit donner la même empreinte que celle montrée.
        let ctx = ContexteCommande {
            etab,
            acteur,
            role,
            brouillon_id: Some(id),
        };
        let sim = commande.simuler(&mut tx, &ctx, &vue.parametres).await?;
        if !sim.echecs_previsibles.is_empty() || !vue.empreinte_inchangee(&sim.etat_simule) {
            let nouvel_apercu = if sim.echecs_previsibles.is_empty() {
                sim.apercu_texte
            } else {
                "L'action n'est plus possible en l'état.".to_owned()
            };
            tx.rollback().await.map_err(db)?;
            self.brouillon_appliquer(
                etab,
                Some(acteur),
                id,
                Evenement::RefuserReverification,
                Some("etat_modifie"),
            )
            .await?;
            return Ok(IssueConfirmation::ReverificationRefusee { nouvel_apercu });
        }

        // Exécution : propose → confirme → execute, fait, journal métier et journal de l'IA dans la même transaction.
        let retenus: Vec<i16> = sqlx::query_scalar(
            "SELECT rang FROM ent_brouillon_element WHERE etablissement_id = $1 AND brouillon_id = $2 AND retenu ORDER BY rang",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let resultat = executer_en_transaction(
            self,
            &mut tx,
            commande,
            &ctx,
            &vue.parametres,
            &retenus,
            id,
            niveau,
        )
        .await;
        match resultat {
            Ok(resume) => {
                tx.commit().await.map_err(db)?;
                Ok(IssueConfirmation::Execute {
                    rejeu: false,
                    resume,
                })
            }
            Err(e) => {
                tx.rollback().await.map_err(db)?;
                // L'échec laisse sa trace : le brouillon passe `echec` (hors de la transaction annulée).
                let _ = self
                    .brouillon_appliquer(
                        etab,
                        Some(acteur),
                        id,
                        Evenement::Echouer,
                        Some("execution_echouee"),
                    )
                    .await;
                Err(e)
            }
        }
    }

    /// Abandonne un brouillon de la personne. Sans effet métier.
    pub async fn ia_brouillon_abandonner(
        &self,
        etab: Uuid,
        acteur: Uuid,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        let vue = self
            .brouillon_lire_pour_acteur(etab, acteur, id)
            .await?
            .ok_or_else(introuvable)?;
        if vue.auteur_user_id != Some(acteur) {
            return Err(introuvable());
        }
        self.brouillon_appliquer(
            etab,
            Some(acteur),
            id,
            Evenement::Abandonner,
            Some("abandonne_par_la_personne"),
        )
        .await?;
        Ok(())
    }

    /// Coche ou décoche un élément d'un lot (N2) : n'agit que sur un brouillon encore `propose` de la personne.
    pub async fn ia_brouillon_retenir(
        &self,
        etab: Uuid,
        acteur: Uuid,
        id: Uuid,
        rang: i16,
        retenu: bool,
    ) -> Result<(), EntDbError> {
        let vue = self
            .brouillon_lire_pour_acteur(etab, acteur, id)
            .await?
            .ok_or_else(introuvable)?;
        if vue.auteur_user_id != Some(acteur) {
            return Err(introuvable());
        }
        if vue.etat != Etat::Propose {
            return Err(conflit("ce brouillon n'est plus modifiable"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_brouillon_element SET retenu = $4, motif_ecart = CASE WHEN $4 THEN NULL ELSE 'decoche_par_la_personne' END
              WHERE etablissement_id = $1 AND brouillon_id = $2 AND rang = $3
                AND EXISTS (SELECT 1 FROM ent_brouillon_action b WHERE b.etablissement_id = $1 AND b.id = $2
                              AND b.auteur_user_id = $5 AND b.etat = 'propose' AND b.expire_le > now())",
        )
        .bind(etab)
        .bind(id)
        .bind(rang)
        .bind(retenu)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            tx.rollback().await.map_err(db)?;
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}

#[allow(clippy::too_many_arguments)]
async fn executer_en_transaction(
    ent: &PgEnt,
    conn: &mut PgConnection,
    commande: CommandeIa,
    ctx: &ContexteCommande<'_>,
    params: &[Parametre],
    retenus: &[i16],
    brouillon: Uuid,
    niveau: NiveauConfirmation,
) -> Result<String, EntDbError> {
    let etab = ctx.etab;
    transition(
        conn,
        etab,
        brouillon,
        ctx.acteur,
        Etat::Propose,
        Etat::Confirme,
    )
    .await?;
    let resume = commande.executer(ent, conn, ctx, params, retenus).await?;
    // Journal métier : l'acteur est la personne réelle ; l'origine dit que l'assistant a préparé. Aucun contenu.
    sqlx::query(
        "INSERT INTO ent_journal_modif (id, etablissement_id, eleve_id, domaine, action, libelle, payload, visible_famille, actor_user_id, created_at, origine)
         VALUES ($1,$2,NULL,$3,$4,$5,$6,false,$7, now(), $8)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(DOMAINE_JOURNAL_IA)
    .bind("ia.commande_executee")
    .bind("Commande préparée par l'assistant, confirmée et exécutée")
    .bind(serde_json::json!({ "commande": commande.code(), "niveau": niveau.code() }))
    .bind(ctx.acteur)
    .bind(format!("assistant:{brouillon}"))
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    let mut entree = EntreeJournal::simple(
        ctx.acteur,
        Profil::Personnel,
        TACHE_CONFIRMATION,
        DecisionJournal::Autorise,
    );
    entree.brouillon_id = Some(brouillon);
    ia_journal_ecrire(conn, etab, &entree).await?;
    transition(
        conn,
        etab,
        brouillon,
        ctx.acteur,
        Etat::Confirme,
        Etat::Execute,
    )
    .await?;
    Ok(resume)
}

/// Écrit une transition de brouillon dans la transaction courante (la table du domaine reste l'autorité).
async fn transition(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    acteur: Uuid,
    de: Etat,
    vers: Etat,
) -> Result<(), EntDbError> {
    let evenement = match vers {
        Etat::Confirme => Evenement::Confirmer,
        Etat::Execute => Evenement::Executer,
        _ => {
            return Err(EntDbError::SaisieInvalide(
                "transition de brouillon non prévue ici",
            ))
        }
    };
    let suivant = brouillon::transition(de, evenement)
        .map_err(|_| conflit("transition de brouillon interdite"))?;
    sqlx::query("UPDATE ent_brouillon_action SET etat = $3, updated_at = now() WHERE etablissement_id = $1 AND id = $2 AND etat = $4")
        .bind(etab)
        .bind(id)
        .bind(suivant.code())
        .bind(de.code())
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    sqlx::query(
        "INSERT INTO ent_brouillon_evenement (etablissement_id, brouillon_id, etat_avant, etat_apres, par_user_id) VALUES ($1,$2,$3,$4,$5)",
    )
    .bind(etab)
    .bind(id)
    .bind(de.code())
    .bind(suivant.code())
    .bind(acteur)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(())
}

#[cfg(test)]
mod tests_apercu {
    use super::*;

    #[test]
    fn un_apercu_coupe_le_dit() {
        let mut b = BrouillonVu {
            id: Uuid::nil(),
            fil_id: None,
            eleve_id: None,
            sujet: "Sortie".into(),
            corps: "a".repeat(APERCU_CORPS_MAX + 1),
            maj_le: chrono::Utc::now(),
        };
        let c = Cible {
            eleve: "Lou".into(),
            sujet: "Sortie".into(),
            destinataires: vec![],
        };
        assert!(apercu_message(&b, &c).contains("Aperçu coupé"));
        b.corps.pop();
        assert!(!apercu_message(&b, &c).contains("Aperçu coupé"));
    }
}
