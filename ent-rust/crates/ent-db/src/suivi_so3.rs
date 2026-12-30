//! Socle 36, lot SO3 : **préoccupations entrantes** (N-0). Conception : `docs/socles/36_SUIVI_SOCIAL.md` §10.1, §14 (SOC-120 à
//! SOC-128), §30 (SOC-300 à SOC-305) ; R-SOC10, R-SOC11, R-SOC18, R-SOC33, R-SOC35.
//!
//! * Tout le personnel signale (`suivi.preoccupation.signaler`) : faits datés, propos entre guillemets, destinataire (la cellule
//!   protection par défaut, ou une psychologue ou une assistante sociale désignée). Le texte est scellé, en ajout seul ; le socle
//!   d'origine ne garde que la référence opaque (R-SOC10). Aucun champ « avez-vous vérifié » (R-SOC33). Un seul envoi
//!   (R-SOC6 amendée) : l'avis sans détail en cas de danger immédiat, à ceux qui peuvent ouvrir la préoccupation.
//! * L'émetteur ne voit que « transmis le … » puis « prise en compte le … » : jamais les suites (R-SOC11).
//! * Le destinataire (cellule, ou professionnel désigné) prend en charge, puis **oriente** par décision humaine : information
//!   préoccupante ou signalement (le dossier s'ouvre avec le texte repris en version 1), psychologue, social, veille, ou sans suite
//!   à motif codé. Regrouper deux préoccupations ou corriger l'élève se fait par ajout (SOC-125, SOC-126).
//! * Une préoccupation non prise est **escaladée** (délégué après le délai de l'établissement, chef après le double) et devient
//!   visible de toute la cellule (R-SOC35 : jamais de silence). Le calcul est appelé par le worker.
//! * Chaque lecture et chaque geste sont tracés dans `ent_sui_acces`, dans la même transaction (R-SOC17).
//! * Droits : `suivi.preoccupation.signaler` (tout le personnel), `suivi.preoccupation.traiter` (psychologue, infirmière, cellule).

use crate::internat_nuit::{conflit, db, refus};
use crate::notif_modules::{notifier_comptes, Avis};
use crate::service::{EntDbError, PgEnt};
use crate::suivi_so2::PositionCellule;
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use sha2::{Digest, Sha256};
use uuid::Uuid;

const T_PRE: &str = "ent_sui_preoccupation";
const T_AJOUT: &str = "ent_sui_preoccupation_ajout";
const T_VERSION: &str = "ent_ip_version";
pub const ORIGINES: [&str; 8] = [
    "direct",
    "appel",
    "message",
    "main_courante",
    "discipline",
    "infirmerie",
    "inclusion",
    "internat",
];
pub const DESTINATAIRES: [&str; 3] = ["protection", "psy", "social"];
pub const ORIENTATIONS: [&str; 6] = ["ip", "signalement", "psy", "social", "veille", "sans_suite"];
pub const MOTIFS_SANS_SUITE: [&str; 5] = [
    "sans_objet",
    "deja_connu",
    "complement_demande",
    "traite_ailleurs",
    "autre",
];
const TEXTE_MAX: usize = 20_000;

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

fn erreur_ecriture(e: sqlx::Error) -> EntDbError {
    match &e {
        sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => conflit("déjà fait"),
        sqlx::Error::Database(d) if d.code().as_deref() == Some("23503") => introuvable(),
        sqlx::Error::Database(d) if d.code().as_deref() == Some("23514") => refus("valeur refusée"),
        _ => db(e),
    }
}

/// Ce que voit l'émetteur : le fait d'avoir transmis, puis la prise en compte (R-SOC11).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct StatutPreoccupation {
    pub id: Uuid,
    pub transmis_le: DateTime<Utc>,
    pub prise_en_compte_le: Option<DateTime<Utc>>,
}

/// Une ligne de la file du destinataire (sans le texte).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct LignePreoccupation {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub origine: String,
    pub destinataire_cercle: String,
    pub danger_immediat: bool,
    pub le: DateTime<Utc>,
    pub prise_le: Option<DateTime<Utc>>,
    pub orientation_code: Option<String>,
    /// `delegue` puis `chef` quand elle n'est pas prise dans les délais.
    pub escalade: Option<String>,
}

/// Une préoccupation ouverte par un destinataire : texte déchiffré, compléments et regroupements.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct DetailPreoccupation {
    pub ligne: LignePreoccupation,
    pub texte: String,
    pub complements: Vec<String>,
    pub regroupee_avec: Vec<Uuid>,
    pub dossier_id: Option<Uuid>,
}

/// Accès de l'acteur à une préoccupation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Voie {
    Emetteur,
    Destinataire { cellule: bool },
}

/// Un membre parti (accès fermé, suspendu ou échu) ne compte plus comme lecteur, même resté inscrit au cercle.
async fn acces_ouvert(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    user: Uuid,
) -> Result<bool, EntDbError> {
    sqlx::query_scalar("SELECT ent_acces_ouvert($1, $2)")
        .bind(user)
        .bind(etab)
        .fetch_one(conn)
        .await
        .map_err(db)
}

impl PgEnt {
    async fn pre_exiger(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        action: Action,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, action)
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Détermine la voie d'accès : émetteur, ou destinataire (cellule membre, ou professionnel désigné). Sinon « introuvable ».
    pub(crate) async fn pre_voie(
        &self,
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        pre: Uuid,
    ) -> Result<(Voie, String, Option<Uuid>, bool), EntDbError> {
        let r: Option<(Uuid, String, Option<Uuid>, bool)> = sqlx::query_as(
            "SELECT emetteur_user_id, destinataire_cercle, destinataire_agent_id, \
                    EXISTS (SELECT 1 FROM ent_sui_preoccupation_escalade e WHERE e.etablissement_id = p.etablissement_id AND e.preoccupation_id = p.id) \
             FROM ent_sui_preoccupation p WHERE p.etablissement_id = $1 AND p.id = $2",
        )
        .bind(etab)
        .bind(pre)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        let (emetteur, cercle, agent_dest, escaladee) = r.ok_or_else(introuvable)?;
        // Un proche de l'élève (élève signalé ou corrigé) n'est jamais destinataire : il ne garde que la
        // voie d'émetteur s'il a signalé lui-même.
        let proches = Self::eleves_proches(&mut *conn, etab, acteur).await?;
        let proche: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_sui_preoccupation p WHERE p.etablissement_id = $1 AND p.id = $2 AND (p.eleve_id = ANY ($3) \
                OR EXISTS (SELECT 1 FROM ent_sui_preoccupation_ajout a WHERE a.etablissement_id = p.etablissement_id \
                              AND a.preoccupation_id = p.id AND a.eleve_id = ANY ($3))))",
        )
        .bind(etab)
        .bind(pre)
        .bind(&proches)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        let jour = self.aujourdhui_etablissement_conn(&mut *conn, etab).await?;
        let pos: PositionCellule = Self::ip_position(&mut *conn, etab, acteur, jour).await?;
        let traiter = self
            .a_action_etablissement(etab, acteur, role, Action::SuiviPreoccupationTraiter)
            .await?;
        if !pos.bloque && !proche && traiter {
            // Cellule protection : ce qui lui est adressé, et tout ce qui est escaladé.
            if pos.membre && (cercle == "protection" || escaladee) {
                return Ok((
                    Voie::Destinataire { cellule: true },
                    cercle,
                    agent_dest,
                    escaladee,
                ));
            }
            // Professionnel désigné, ou membre du cercle visé quand aucun agent n'est nommé.
            if let Some(agent) = Self::suivi_agent_de(&mut *conn, etab, acteur).await? {
                let membre: bool = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM ent_sui_cercle_membre WHERE etablissement_id = $1 AND cercle = $2 AND agent_id = $3 AND au IS NULL)",
                )
                .bind(etab)
                .bind(&cercle)
                .bind(agent)
                .fetch_one(&mut *conn)
                .await
                .map_err(db)?;
                if cercle != "protection"
                    && membre
                    && (agent_dest.is_none() || agent_dest == Some(agent))
                {
                    return Ok((
                        Voie::Destinataire { cellule: false },
                        cercle,
                        agent_dest,
                        escaladee,
                    ));
                }
            }
        }
        if emetteur == acteur {
            return Ok((Voie::Emetteur, cercle, agent_dest, escaladee));
        }
        Err(introuvable())
    }

    // ─────────────────────────── Émetteur ───────────────────────────

    /// Signale une préoccupation (SOC-120, SOC-121). Renvoie l'identifiant, l'accusé de l'émetteur.
    /// Seul envoi (R-SOC6 amendée) : en cas de danger immédiat, un avis sans aucun détail au destinataire.
    #[allow(clippy::too_many_arguments)]
    pub async fn preoccupation_signaler(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
        origine: &str,
        origine_ref: Option<Uuid>,
        destinataire_cercle: &str,
        destinataire_agent_id: Option<Uuid>,
        danger_immediat: bool,
        texte: &str,
    ) -> Result<Uuid, EntDbError> {
        self.preoccupation_signaler_avec_accuse(
            etab,
            acteur,
            role,
            eleve_id,
            origine,
            origine_ref,
            destinataire_cercle,
            destinataire_agent_id,
            danger_immediat,
            texte,
        )
        .await
        .map(|(id, _)| id)
    }

    /// Comme [`Self::preoccupation_signaler`], et dit si quelqu'un a pu être prévenu (danger immédiat) ou
    /// pourra ouvrir la préoccupation. Si non, l'émetteur est renvoyé vers le 119, sans la cause.
    #[allow(clippy::too_many_arguments)]
    pub async fn preoccupation_signaler_avec_accuse(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
        origine: &str,
        origine_ref: Option<Uuid>,
        destinataire_cercle: &str,
        destinataire_agent_id: Option<Uuid>,
        danger_immediat: bool,
        texte: &str,
    ) -> Result<(Uuid, bool), EntDbError> {
        self.pre_exiger(etab, acteur, role, Action::SuiviPreoccupationSignaler)
            .await?;
        if !ORIGINES.contains(&origine) || !DESTINATAIRES.contains(&destinataire_cercle) {
            return Err(refus("origine ou destinataire inconnu"));
        }
        if destinataire_cercle == "protection" && destinataire_agent_id.is_some() {
            return Err(refus(
                "la cellule protection se désigne par son nom, pas par une personne",
            ));
        }
        let texte = texte.trim();
        if texte.is_empty() {
            return Err(refus("le texte est vide"));
        }
        if texte.chars().count() > TEXTE_MAX {
            return Err(refus("texte trop long (20 000 caractères)"));
        }
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let personne_prevenue = self
            .pre_signaler_dans_tx(
                &mut tx,
                id,
                etab,
                acteur,
                role,
                eleve_id,
                origine,
                origine_ref,
                destinataire_cercle,
                destinataire_agent_id,
                danger_immediat,
                texte,
            )
            .await?;
        tx.commit().await.map_err(db)?;
        Ok((id, personne_prevenue))
    }

    /// Enregistre la préoccupation `id` dans la transaction de l'appelant, sans rien valider du droit ni des entrées (à faire
    /// avant). Partagé avec la reprise de l'ancien système (SO12), qui doit écrire sa décision dans la même transaction.
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn pre_signaler_dans_tx(
        &self,
        tx: &mut TenantTx<'_>,
        id: Uuid,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
        origine: &str,
        origine_ref: Option<Uuid>,
        destinataire_cercle: &str,
        destinataire_agent_id: Option<Uuid>,
        danger_immediat: bool,
        texte: &str,
    ) -> Result<bool, EntDbError> {
        if let Some(agent) = destinataire_agent_id {
            let ok: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_sui_cercle_membre WHERE etablissement_id = $1 AND cercle = $2 AND agent_id = $3 AND au IS NULL)",
            )
            .bind(etab)
            .bind(destinataire_cercle)
            .bind(agent)
            .fetch_one(&mut **tx)
            .await
            .map_err(db)?;
            if !ok {
                return Err(refus("ce professionnel n'est pas membre du cercle visé"));
            }
        }
        let (destinataire_cercle, destinataire_agent_id) = self
            .pre_destinataire_effectif(
                tx,
                etab,
                eleve_id,
                destinataire_cercle,
                destinataire_agent_id,
            )
            .await?;
        let scelle = self
            .infirmerie_repo()
            .champs()
            .sceller(T_PRE, "texte", id, texte)?;
        sqlx::query(
            "INSERT INTO ent_sui_preoccupation (id, etablissement_id, eleve_id, emetteur_user_id, origine, origine_ref, destinataire_cercle, \
               destinataire_agent_id, danger_immediat, texte) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
        )
        .bind(id)
        .bind(etab)
        .bind(eleve_id)
        .bind(acteur)
        .bind(origine)
        .bind(origine_ref)
        .bind(destinataire_cercle)
        .bind(destinataire_agent_id)
        .bind(danger_immediat)
        .bind(scelle)
        .execute(&mut **tx)
        .await
        .map_err(erreur_ecriture)?;
        Self::suivi_tracer(
            tx,
            etab,
            acteur,
            role,
            "protection",
            "preoccupation_signalee",
            Some(id),
            Some(origine),
        )
        .await?;
        let lecteurs = self
            .pre_lecteurs(
                tx,
                etab,
                eleve_id,
                acteur,
                destinataire_cercle,
                destinataire_agent_id,
            )
            .await?;
        let personne_prevenue = if danger_immediat {
            let avis =
                crate::structure_etab::structure::booleen(tx, etab, "suivi.avis_danger_immediat")
                    .await?
                    && !lecteurs.is_empty();
            if avis {
                Self::pre_avertir(tx, etab, id, &lecteurs).await?;
            }
            avis
        } else {
            !lecteurs.is_empty()
                || !self
                    .pre_lecteurs(tx, etab, eleve_id, acteur, "protection", None)
                    .await?
                    .is_empty()
        };
        Ok(personne_prevenue)
    }

    /// Qui recevra réellement la préoccupation. Un professionnel nommé qui est proche de l'élève, ou déclaré
    /// auteur présumé, ne pourrait pas la lire : elle va alors à son cercle, sans agent nommé. Si tout le cercle
    /// visé est dans ce cas, elle va à la cellule de protection. L'émetteur n'en apprend pas la raison.
    async fn pre_destinataire_effectif<'a>(
        &self,
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        eleve_id: Uuid,
        cercle: &'a str,
        agent: Option<Uuid>,
    ) -> Result<(&'a str, Option<Uuid>), EntDbError> {
        if cercle == "protection" {
            return Ok((cercle, agent));
        }
        let membres: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT c.agent_id, p.user_id
               FROM ent_sui_cercle_membre c
               JOIN ent_agent a ON a.etablissement_id = c.etablissement_id AND a.id = c.agent_id
               JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
              WHERE c.etablissement_id = $1 AND c.cercle = $2 AND c.au IS NULL AND p.user_id IS NOT NULL",
        )
        .bind(etab)
        .bind(cercle)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let jour = self.aujourdhui_etablissement_conn(&mut *conn, etab).await?;
        let mut libres = Vec::new();
        for (a, user) in &membres {
            if acces_ouvert(&mut *conn, etab, *user).await?
                && !Self::eleves_proches(&mut *conn, etab, *user)
                    .await?
                    .contains(&eleve_id)
                && !Self::ip_position(&mut *conn, etab, *user, jour)
                    .await?
                    .bloque
            {
                libres.push(*a);
            }
        }
        if libres.is_empty() && !membres.is_empty() {
            return Ok(("protection", None));
        }
        let nomme_empeche =
            agent.is_some_and(|n| membres.iter().any(|(a, _)| *a == n) && !libres.contains(&n));
        Ok((cercle, if nomme_empeche { None } else { agent }))
    }

    /// Ceux qui peuvent ouvrir la préoccupation (la cellule de protection, ou le professionnel désigné, ou les
    /// membres actuels du cercle visé) et ont le droit de traiter ; jamais l'émetteur, ni un membre déclaré
    /// auteur présumé, ni un proche de l'élève concerné.
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn pre_lecteurs(
        &self,
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        eleve_id: Uuid,
        acteur: Uuid,
        cercle: &str,
        agent: Option<Uuid>,
    ) -> Result<Vec<Uuid>, EntDbError> {
        let membres: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT DISTINCT p.user_id, m.role
               FROM ent_sui_cercle_membre c
               JOIN ent_agent a ON a.etablissement_id = c.etablissement_id AND a.id = c.agent_id
               JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
               JOIN ent_membership m ON m.etablissement_id = c.etablissement_id AND m.user_id = p.user_id
              WHERE c.etablissement_id = $1 AND c.cercle = $2 AND c.au IS NULL
                AND ($3::uuid IS NULL OR c.agent_id = $3)
                AND ent_acces_ouvert(p.user_id, c.etablissement_id)",
        )
        .bind(etab)
        .bind(cercle)
        .bind(agent)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let jour = self.aujourdhui_etablissement_conn(&mut *conn, etab).await?;
        let mut comptes = Vec::new();
        for (user, role) in membres {
            if user == acteur
                || Self::eleves_proches(&mut *conn, etab, user)
                    .await?
                    .contains(&eleve_id)
                || Self::ip_position(&mut *conn, etab, user, jour)
                    .await?
                    .bloque
                || !self
                    .a_action_etablissement_conn(
                        conn,
                        etab,
                        user,
                        &role,
                        Action::SuiviPreoccupationTraiter,
                    )
                    .await?
            {
                continue;
            }
            comptes.push(user);
        }
        Ok(comptes)
    }

    /// Avis de danger immédiat : ni élève, ni auteur, ni nature des faits.
    async fn pre_avertir(
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        preoccupation: Uuid,
        comptes: &[Uuid],
    ) -> Result<(), EntDbError> {
        let avis = Avis {
            etablissement_id: etab,
            kind: "suivi.urgent",
            titre: "Une demande urgente vous attend",
            corps: "Ouvrez ScolIA et consultez votre file à traiter.",
            eleve_id: None,
            objet_id: preoccupation,
            cle: format!("suivi:urgent:{preoccupation}"),
        };
        notifier_comptes(conn, &avis, comptes).await?;
        Ok(())
    }

    /// Les préoccupations que j'ai transmises et leur seul statut (SOC-127, R-SOC11).
    pub async fn preoccupations_mes_statuts(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<StatutPreoccupation>, EntDbError> {
        self.pre_exiger(etab, acteur, role, Action::SuiviPreoccupationSignaler)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, DateTime<Utc>, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT p.id, p.le, pr.prise_le FROM ent_sui_preoccupation p \
               LEFT JOIN ent_sui_preoccupation_prise pr ON pr.preoccupation_id = p.id \
              WHERE p.etablissement_id = $1 AND p.emetteur_user_id = $2 ORDER BY p.le DESC, p.id",
        )
        .bind(etab)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, transmis_le, prise)| StatutPreoccupation {
                id,
                transmis_le,
                prise_en_compte_le: prise,
            })
            .collect())
    }

    // ─────────────────────────── Destinataire ───────────────────────────

    /// La file du destinataire (SOC-128) : ce qui est adressé à la cellule ou à moi, plus tout ce qui est escaladé. Sans texte.
    pub async fn preoccupations_file(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        ouvertes_seulement: bool,
    ) -> Result<Vec<LignePreoccupation>, EntDbError> {
        self.pre_exiger(etab, acteur, role, Action::SuiviPreoccupationTraiter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = self.aujourdhui_etablissement_conn(&mut tx, etab).await?;
        let pos = Self::ip_position(&mut tx, etab, acteur, jour).await?;
        if pos.bloque {
            return Err(EntDbError::Forbidden);
        }
        let agent = Self::suivi_agent_de(&mut tx, etab, acteur).await?;
        let proches = Self::eleves_proches(&mut tx, etab, acteur).await?;
        #[allow(clippy::type_complexity)]
        let l: Vec<(Uuid, Uuid, String, String, bool, DateTime<Utc>, Option<DateTime<Utc>>, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT p.id, p.eleve_id, p.origine, p.destinataire_cercle, p.danger_immediat, p.le, pr.prise_le, o.orientation_code, \
                    (SELECT e.palier FROM ent_sui_preoccupation_escalade e WHERE e.etablissement_id = p.etablissement_id \
                        AND e.preoccupation_id = p.id ORDER BY e.le DESC LIMIT 1) \
               FROM ent_sui_preoccupation p \
               LEFT JOIN ent_sui_preoccupation_prise pr ON pr.preoccupation_id = p.id \
               LEFT JOIN ent_sui_preoccupation_orientation o ON o.preoccupation_id = p.id \
              WHERE p.etablissement_id = $1 \
                AND ( ($2 AND (p.destinataire_cercle = 'protection' OR EXISTS (SELECT 1 FROM ent_sui_preoccupation_escalade e \
                                    WHERE e.etablissement_id = p.etablissement_id AND e.preoccupation_id = p.id))) \
                   OR (p.destinataire_cercle <> 'protection' AND $3::uuid IS NOT NULL AND (p.destinataire_agent_id = $3 OR \
                        (p.destinataire_agent_id IS NULL AND EXISTS (SELECT 1 FROM ent_sui_cercle_membre m WHERE m.etablissement_id = p.etablissement_id \
                            AND m.cercle = p.destinataire_cercle AND m.agent_id = $3 AND m.au IS NULL)))) ) \
                AND (NOT $4 OR o.preoccupation_id IS NULL) \
                AND NOT (p.eleve_id = ANY ($5)) AND NOT EXISTS (SELECT 1 FROM ent_sui_preoccupation_ajout a \
                        WHERE a.etablissement_id = p.etablissement_id AND a.preoccupation_id = p.id AND a.eleve_id = ANY ($5)) \
              ORDER BY p.danger_immediat DESC, p.le, p.id",
        )
        .bind(etab)
        .bind(pos.membre)
        .bind(agent)
        .bind(ouvertes_seulement)
        .bind(&proches)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "protection",
            "preoccupation_file",
            None,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(
                    id,
                    eleve_id,
                    origine,
                    destinataire_cercle,
                    danger_immediat,
                    le,
                    prise_le,
                    orientation_code,
                    escalade,
                )| LignePreoccupation {
                    id,
                    eleve_id,
                    origine,
                    destinataire_cercle,
                    danger_immediat,
                    le,
                    prise_le,
                    orientation_code,
                    escalade,
                },
            )
            .collect())
    }

    async fn pre_ligne(
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        pre: Uuid,
    ) -> Result<LignePreoccupation, EntDbError> {
        #[allow(clippy::type_complexity)]
        let r: Option<(Uuid, Uuid, String, String, bool, DateTime<Utc>, Option<DateTime<Utc>>, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT p.id, p.eleve_id, p.origine, p.destinataire_cercle, p.danger_immediat, p.le, pr.prise_le, o.orientation_code, \
                    (SELECT e.palier FROM ent_sui_preoccupation_escalade e WHERE e.etablissement_id = p.etablissement_id \
                        AND e.preoccupation_id = p.id ORDER BY e.le DESC LIMIT 1) \
               FROM ent_sui_preoccupation p \
               LEFT JOIN ent_sui_preoccupation_prise pr ON pr.preoccupation_id = p.id \
               LEFT JOIN ent_sui_preoccupation_orientation o ON o.preoccupation_id = p.id \
              WHERE p.etablissement_id = $1 AND p.id = $2",
        )
        .bind(etab)
        .bind(pre)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        let (
            id,
            eleve_id,
            origine,
            destinataire_cercle,
            danger_immediat,
            le,
            prise_le,
            orientation_code,
            escalade,
        ) = r.ok_or_else(introuvable)?;
        Ok(LignePreoccupation {
            id,
            eleve_id,
            origine,
            destinataire_cercle,
            danger_immediat,
            le,
            prise_le,
            orientation_code,
            escalade,
        })
    }

    /// Ouvre une préoccupation (texte déchiffré, compléments, regroupements). Réservé au destinataire ; tracé.
    pub async fn preoccupation_lire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        pre: Uuid,
    ) -> Result<DetailPreoccupation, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (voie, ..) = self.pre_voie(&mut tx, etab, acteur, role, pre).await?;
        if !matches!(voie, Voie::Destinataire { .. }) {
            return Err(EntDbError::Forbidden);
        }
        let champs = self.infirmerie_repo().champs();
        let stocke: String = sqlx::query_scalar(
            "SELECT texte FROM ent_sui_preoccupation WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(pre)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let texte = champs.ouvrir(T_PRE, "texte", pre, &stocke)?;
        let ajouts: Vec<(Uuid, String, Option<String>, Option<Uuid>)> = sqlx::query_as(
            "SELECT id, nature, texte, liee_a_preoccupation_id FROM ent_sui_preoccupation_ajout WHERE etablissement_id = $1 AND preoccupation_id = $2 ORDER BY le, id",
        )
        .bind(etab)
        .bind(pre)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut complements = Vec::new();
        let mut regroupee_avec = Vec::new();
        for (id, nature, t, liee) in ajouts {
            match nature.as_str() {
                "complement" => {
                    if let Some(t) = t {
                        complements.push(champs.ouvrir(T_AJOUT, "texte", id, &t)?);
                    }
                }
                "regroupement" => regroupee_avec.extend(liee),
                _ => {}
            }
        }
        let dossier_id: Option<Uuid> =
            sqlx::query_scalar("SELECT dossier_id FROM ent_sui_preoccupation_orientation WHERE etablissement_id = $1 AND preoccupation_id = $2")
                .bind(etab)
                .bind(pre)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?
                .flatten();
        let ligne = Self::pre_ligne(&mut tx, etab, pre).await?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "protection",
            "preoccupation_lecture",
            Some(pre),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(DetailPreoccupation {
            ligne,
            texte,
            complements,
            regroupee_avec,
            dossier_id,
        })
    }

    /// Accuse réception et prend en charge (SOC-123). Une seule prise ; l'émetteur n'en voit que la date.
    pub async fn preoccupation_prendre(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        pre: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (voie, ..) = self.pre_voie(&mut tx, etab, acteur, role, pre).await?;
        if !matches!(voie, Voie::Destinataire { .. }) {
            return Err(EntDbError::Forbidden);
        }
        sqlx::query("INSERT INTO ent_sui_preoccupation_prise (etablissement_id, preoccupation_id, prise_par_user_id) VALUES ($1,$2,$3)")
            .bind(etab)
            .bind(pre)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(erreur_ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "protection",
            "preoccupation_prise",
            Some(pre),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Oriente (SOC-124) : décision humaine. IP ou signalement : le dossier s'ouvre, le texte est repris en version 1, la
    /// préoccupation y est liée. Sans suite : motif codé. Prend en charge au passage si ce n'est pas fait.
    pub async fn preoccupation_orienter(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        pre: Uuid,
        orientation: &str,
        motif: Option<&str>,
    ) -> Result<Option<Uuid>, EntDbError> {
        if !ORIENTATIONS.contains(&orientation) {
            return Err(refus("orientation inconnue"));
        }
        if (orientation == "sans_suite") != motif.is_some()
            || motif.is_some_and(|m| !MOTIFS_SANS_SUITE.contains(&m))
        {
            return Err(refus(
                "un motif codé est exigé pour « sans suite », et lui seul",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (voie, cercle, ..) = self.pre_voie(&mut tx, etab, acteur, role, pre).await?;
        let Voie::Destinataire { cellule } = voie else {
            return Err(EntDbError::Forbidden);
        };
        // Les voies lourdes (IP, signalement, veille) sont celles de la cellule ; un professionnel oriente vers son propre cercle ou
        // vers la cellule (il transmet à la protection en ouvrant lui-même un dossier s'il a le droit de rédiger).
        if !cellule && matches!(orientation, "ip" | "signalement" | "veille") {
            return Err(EntDbError::Forbidden);
        }
        let _ = cercle;
        let (deja,): (bool,) =
            sqlx::query_as("SELECT EXISTS (SELECT 1 FROM ent_sui_preoccupation_orientation WHERE etablissement_id = $1 AND preoccupation_id = $2)")
                .bind(etab)
                .bind(pre)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
        if deja {
            return Err(conflit("déjà orientée"));
        }
        let mut dossier: Option<Uuid> = None;
        if orientation == "ip" || orientation == "signalement" {
            let droit = if orientation == "ip" {
                Action::SuiviIpRediger
            } else {
                Action::SuiviSignalementRediger
            };
            if !self
                .a_action_etablissement(etab, acteur, role, droit)
                .await?
            {
                return Err(EntDbError::Forbidden);
            }
            let (eleve, stocke): (Uuid, String) =
                sqlx::query_as("SELECT eleve_id, texte FROM ent_sui_preoccupation WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(pre)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(db)?;
            // Élève corrigé par ajout (SOC-126) : le dernier ajout prévaut.
            let corrige: Option<Uuid> = sqlx::query_scalar(
                "SELECT eleve_id FROM ent_sui_preoccupation_ajout WHERE etablissement_id = $1 AND preoccupation_id = $2 AND nature = 'eleve_corrige' ORDER BY le DESC LIMIT 1",
            )
            .bind(etab)
            .bind(pre)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .flatten();
            let champs = self.infirmerie_repo().champs();
            let clair = champs.ouvrir(T_PRE, "texte", pre, &stocke)?;
            let d = Uuid::new_v4();
            let nature = if orientation == "ip" {
                "ip"
            } else {
                "signalement"
            };
            sqlx::query("INSERT INTO ent_ip_dossier (id, etablissement_id, eleve_id, nature, ouvert_par_user_id) VALUES ($1,$2,$3,$4,$5)")
                .bind(d)
                .bind(etab)
                .bind(corrige.unwrap_or(eleve))
                .bind(nature)
                .bind(acteur)
                .execute(&mut *tx)
                .await
                .map_err(erreur_ecriture)?;
            sqlx::query("INSERT INTO ent_ip_redacteur (etablissement_id, dossier_id, user_id, role_redaction, designe_par_user_id) VALUES ($1,$2,$3,'auteur',$3)")
                .bind(etab)
                .bind(d)
                .bind(acteur)
                .execute(&mut *tx)
                .await
                .map_err(erreur_ecriture)?;
            let v = Uuid::new_v4();
            let mut h = Sha256::new();
            h.update(clair.as_bytes());
            let empreinte: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
            sqlx::query(
                "INSERT INTO ent_ip_version (id, etablissement_id, dossier_id, numero, texte, empreinte, cree_par_user_id) VALUES ($1,$2,$3,1,$4,$5,$6)",
            )
            .bind(v)
            .bind(etab)
            .bind(d)
            .bind(champs.sceller(T_VERSION, "texte", v, &clair)?)
            .bind(empreinte)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(erreur_ecriture)?;
            sqlx::query("INSERT INTO ent_ip_dossier_preoccupation (etablissement_id, dossier_id, preoccupation_id) VALUES ($1,$2,$3)")
                .bind(etab)
                .bind(d)
                .bind(pre)
                .execute(&mut *tx)
                .await
                .map_err(erreur_ecriture)?;
            dossier = Some(d);
        }
        sqlx::query(
            "INSERT INTO ent_sui_preoccupation_prise (etablissement_id, preoccupation_id, prise_par_user_id) VALUES ($1,$2,$3) ON CONFLICT DO NOTHING",
        )
        .bind(etab)
        .bind(pre)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        sqlx::query(
            "INSERT INTO ent_sui_preoccupation_orientation (etablissement_id, preoccupation_id, orientation_code, motif_code, dossier_id, oriente_par_user_id) \
             VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(etab)
        .bind(pre)
        .bind(orientation)
        .bind(motif)
        .bind(dossier)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "protection",
            "preoccupation_orientee",
            Some(pre),
            Some(orientation),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(dossier)
    }

    /// Ajoute un complément de texte, corrige l'élève ou regroupe avec une autre préoccupation (SOC-125, SOC-126) : par ajout.
    pub async fn preoccupation_ajouter(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        pre: Uuid,
        complement: Option<&str>,
        eleve_corrige: Option<Uuid>,
        regroupee_avec: Option<Uuid>,
    ) -> Result<Uuid, EntDbError> {
        let choix = [
            complement.is_some(),
            eleve_corrige.is_some(),
            regroupee_avec.is_some(),
        ];
        if choix.iter().filter(|b| **b).count() != 1 {
            return Err(refus(
                "un seul ajout à la fois : complément, élève corrigé ou regroupement",
            ));
        }
        let texte = complement.map(str::trim);
        if texte.is_some_and(|t| t.is_empty() || t.chars().count() > TEXTE_MAX) {
            return Err(refus("complément vide ou trop long"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (voie, ..) = self.pre_voie(&mut tx, etab, acteur, role, pre).await?;
        match voie {
            // L'émetteur peut compléter sa propre préoccupation ; corriger l'élève ou regrouper revient au destinataire.
            Voie::Emetteur if complement.is_none() => return Err(EntDbError::Forbidden),
            _ => {}
        }
        let id = Uuid::new_v4();
        let scelle = match texte {
            Some(t) => Some(
                self.infirmerie_repo()
                    .champs()
                    .sceller(T_AJOUT, "texte", id, t)?,
            ),
            None => None,
        };
        let nature = if complement.is_some() {
            "complement"
        } else if eleve_corrige.is_some() {
            "eleve_corrige"
        } else {
            "regroupement"
        };
        sqlx::query(
            "INSERT INTO ent_sui_preoccupation_ajout (id, etablissement_id, preoccupation_id, nature, texte, eleve_id, liee_a_preoccupation_id, par_user_id) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(id)
        .bind(etab)
        .bind(pre)
        .bind(nature)
        .bind(scelle)
        .bind(eleve_corrige)
        .bind(regroupee_avec)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "protection",
            "preoccupation_ajout",
            Some(id),
            Some(nature),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    // ─────────────────────────── Escalade (worker) ───────────────────────────

    /// Escalade les préoccupations non prises (R-SOC35) : « délégué » après le délai de prise de l'établissement, « chef » après le
    /// double. Idempotente. Appelée par le worker, jamais par un utilisateur. Renvoie le nombre de paliers posés.
    pub async fn preoccupations_escalader(&self, etab: Uuid) -> Result<u64, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query(
            "INSERT INTO ent_sui_preoccupation_escalade (etablissement_id, preoccupation_id, palier) \
             SELECT p.etablissement_id, p.id, pal.palier FROM ent_sui_preoccupation p \
               LEFT JOIN ent_sui_parametre prm ON prm.etablissement_id = p.etablissement_id \
               CROSS JOIN (VALUES ('delegue', 1), ('chef', 2)) AS pal(palier, facteur) \
              WHERE p.etablissement_id = $1 \
                AND NOT EXISTS (SELECT 1 FROM ent_sui_preoccupation_prise pr WHERE pr.preoccupation_id = p.id) \
                AND NOT EXISTS (SELECT 1 FROM ent_sui_preoccupation_orientation o WHERE o.preoccupation_id = p.id) \
                AND p.le < now() - make_interval(hours => COALESCE(prm.delai_prise_heures, 24)::int * pal.facteur) \
             ON CONFLICT DO NOTHING",
        )
        .bind(etab)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        tx.commit().await.map_err(db)?;
        Ok(r.rows_affected())
    }

    /// Passage du worker : escalade les préoccupations non prises dans chaque établissement qui en a.
    /// Rien n'est notifié (R-SOC6) : la préoccupation devient visible de la cellule de protection.
    pub async fn preoccupations_escalader_tache(&self) -> Result<u64, EntDbError> {
        let etabs: Vec<(Uuid,)> = crate::tenant_tx::lire_par_etablissement(
            self.pool(),
            crate::tenant_tx::ContexteSysteme::JobPlanifie("suivi_preoccupations_escalade"),
            "SELECT DISTINCT p.etablissement_id FROM ent_sui_preoccupation p
              WHERE NOT EXISTS (SELECT 1 FROM ent_sui_preoccupation_prise pr WHERE pr.preoccupation_id = p.id)",
        )
        .await
        .map_err(db)?;
        let borne = crate::service::etablissements_du_test();
        let mut total = 0;
        for (etab,) in etabs {
            if borne.as_ref().is_some_and(|b| !b.contains(&etab)) {
                continue;
            }
            total += self.preoccupations_escalader(etab).await?;
        }
        Ok(total)
    }
}
