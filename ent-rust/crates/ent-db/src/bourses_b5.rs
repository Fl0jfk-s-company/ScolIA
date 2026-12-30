//! Socle 26 (bourses), lot B5 : fonds social et fonds des cantines (`docs/socles/26_BOURSES.md` §6). Migration 2520.
//!
//! - **Fonds** : un par établissement, année scolaire et nature (`social` ou `cantine`), avec un **plafond annuel** en centimes.
//!   Le total des aides accordées ne dépasse jamais le plafond (garde de la base, verrou sur le fonds). Le fonds des cantines ne
//!   finance que la restauration.
//! - **Demande** : déposée → en commission → accordée ou refusée ; annulation motivée possible. Montants en centimes entiers.
//! - **Commission pseudonymisée** : la vue de la commission ne porte que la référence opaque (`FS-…`), la cible et les montants,
//!   jamais l'élève, son nom ni sa classe. L'identité n'est lue que par la gestion (`bourses.gerer`) pour déposer et notifier.
//! - **Historique** : un état par version, en ajout seul. Modification concurrente refusée (version lue).
//!
//! - **Délibération du conseil d'administration (B5b, migration 2524)** : le fonds des cantines n'accorde rien sans une délibération
//!   (numéro, date de séance, plafond voté) couvrant son plafond annuel. Seule compte la **dernière** (séance la plus récente, passée ou
//!   du jour ; à séance égale, la dernière saisie) ; ajout seul, garde de la base et du service.
//!
//! - **Membres de la commission (B5c, migration 2525)** : un compte existant désigné par la gestion lit la vue pseudonymisée de ses
//!   fonds (`bourses.commission_lire`, donné par l'appartenance, jamais par un rôle), sans export, lecture journalisée.
//!
//! Droit : `bourses.gerer`. Hors de ce lot : versement effectif (socle 25).

use chrono::{DateTime, NaiveDate, Utc};
use ent_events::{AggregateKind, MetierEventDraft};
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::bourses_b0::annee_scolaire_valide;
use crate::outbox::Publier;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus, texte_ligne};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const FONDS_DEMANDE_DECIDEE: &str = "bourses.fonds_demande_decidee";
}

const LIBELLE_MAX: usize = 120;
const PLAFOND_MAX: i64 = 100_000_000;
const MONTANT_MAX: i64 = 5_000_000;
const LISTE_MAX: i64 = 1000;
const NUMERO_MAX: usize = 40;

pub const NATURES: [&str; 2] = ["social", "cantine"];
pub const CIBLES: [(&str, &str); 5] = [
    ("restauration", "Restauration"),
    ("internat", "Internat"),
    ("scolarite", "Scolarité"),
    ("voyage", "Voyage scolaire"),
    ("autre", "Autre dépense"),
];
/// Motifs codés d'un refus ou d'une annulation (jamais de texte libre : la commission ne lit ni revenus ni santé).
pub const MOTIFS: [(&str, &str); 8] = [
    ("situation_familiale", "Situation familiale"),
    (
        "ressources_insuffisantes",
        "Ressources insuffisantes du foyer",
    ),
    ("plafond_du_fonds", "Plafond du fonds atteint"),
    ("hors_conditions", "Hors des conditions du fonds"),
    ("pieces_manquantes", "Pièces manquantes"),
    ("doublon", "Demande en double"),
    ("erreur_de_saisie", "Erreur de saisie"),
    ("autre", "Autre motif"),
];

pub fn nature_libelle(nature: &str) -> &'static str {
    match nature {
        "social" => "Fonds social",
        "cantine" => "Fonds des cantines",
        _ => "Fonds",
    }
}

pub fn cible_libelle(cible: &str) -> &'static str {
    CIBLES
        .iter()
        .find(|(k, _)| *k == cible)
        .map(|(_, l)| *l)
        .unwrap_or("Autre dépense")
}

pub fn motif_libelle(code: Option<&str>) -> Option<&'static str> {
    code.and_then(|c| MOTIFS.iter().find(|(k, _)| *k == c).map(|(_, l)| *l))
}

fn motif_obligatoire(code: &str) -> Result<String, EntDbError> {
    if MOTIFS.iter().any(|(k, _)| *k == code.trim()) {
        Ok(code.trim().to_string())
    } else {
        Err(refus(
            RefusMetier::Invalide,
            "motif codé obligatoire et connu",
        ))
    }
}

/// Transition permise : `(statut actuel, geste) → statut suivant`.
pub fn transition(statut: &str, geste: &str) -> Option<&'static str> {
    match (statut, geste) {
        ("deposee", "commission") => Some("commission"),
        ("commission", "accord") => Some("accordee"),
        ("deposee" | "commission", "refus") => Some("refusee"),
        ("deposee" | "commission", "annulation") => Some("annulee"),
        _ => None,
    }
}

/// Référence opaque de 10 caractères hexadécimaux majuscules, tirée d'un identifiant aléatoire.
pub fn reference_depuis(id: Uuid) -> String {
    let hex = id.simple().to_string().to_uppercase();
    format!("FS-{}", &hex[..10])
}

// ───────────────────────────── Vues ─────────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct FondsVue {
    pub id: Uuid,
    pub annee_scolaire: String,
    pub nature: String,
    pub nature_libelle: String,
    pub libelle: String,
    pub plafond_annuel_centimes: i64,
    pub accorde_centimes: i64,
    pub reste_centimes: i64,
    /// Total des demandes encore ouvertes (déposées ou en commission), pour piloter avant décision.
    pub en_attente_centimes: i64,
}

/// Demande lue par la gestion : identité comprise.
#[derive(Debug, Clone, Serialize)]
pub struct DemandeVue {
    pub id: Uuid,
    pub fonds_id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub eleve_prenom: String,
    pub reference: String,
    pub statut: String,
    pub cible: String,
    pub cible_libelle: String,
    pub montant_demande_centimes: i64,
    pub montant_accorde_centimes: Option<i64>,
    pub motif_code: Option<String>,
    pub motif_libelle: Option<String>,
    pub version: i32,
}

/// Délibération du conseil d'administration rattachée à un fonds (aucune identité d'élève).
#[derive(Debug, Clone, Serialize)]
pub struct DeliberationVue {
    pub id: Uuid,
    pub fonds_id: Uuid,
    pub numero: String,
    pub seance_le: NaiveDate,
    pub plafond_vote_centimes: i64,
    pub cree_le: DateTime<Utc>,
}

/// Membre de la commission d'un fonds (compte existant de l'établissement).
#[derive(Debug, Clone, Serialize)]
pub struct MembreCommissionVue {
    pub id: Uuid,
    pub fonds_id: Uuid,
    pub user_id: Uuid,
    /// Nom affiché du compte, à défaut son courriel.
    pub libelle: String,
    pub debut: NaiveDate,
    pub fin: Option<NaiveDate>,
}

/// Compte de l'établissement proposé à la désignation (nom ou courriel, rôle).
#[derive(Debug, Clone, Serialize)]
pub struct CompteCandidatVue {
    pub user_id: Uuid,
    pub libelle: String,
    pub role: String,
}

/// Une lecture de la commission par un membre, telle que la gestion la relit.
#[derive(Debug, Clone, Serialize)]
pub struct ConsultationCommissionVue {
    pub user_id: Uuid,
    pub libelle: String,
    pub nb_lignes: i32,
    pub cree_le: DateTime<Utc>,
}

/// Fonds dont la personne est membre actif de la commission.
#[derive(Debug, Clone, Serialize)]
pub struct FondsCommissionVue {
    pub id: Uuid,
    pub annee_scolaire: String,
    pub nature: String,
    pub nature_libelle: String,
    pub libelle: String,
}

/// Demande lue par la commission : **aucune identité**.
#[derive(Debug, Clone, Serialize)]
pub struct DemandeCommissionVue {
    pub id: Uuid,
    pub reference: String,
    pub statut: String,
    pub cible: String,
    pub cible_libelle: String,
    pub montant_demande_centimes: i64,
    pub montant_accorde_centimes: Option<i64>,
    pub motif_code: Option<String>,
    pub motif_libelle: Option<String>,
    pub version: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct HistoriqueDemandeVue {
    pub version: i32,
    pub geste: String,
    pub statut: String,
    pub montant_accorde_centimes: Option<i64>,
    pub motif_code: Option<String>,
    pub auteur_user_id: Uuid,
    pub cree_le: DateTime<Utc>,
}

// ───────────────────────────── Commandes ─────────────────────────────

#[derive(Debug, Clone, Deserialize)]
pub struct CreerFonds {
    pub annee_scolaire: String,
    pub nature: String,
    pub libelle: String,
    pub plafond_annuel_centimes: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AjusterPlafond {
    pub plafond_annuel_centimes: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct EnregistrerDeliberation {
    pub numero: String,
    pub seance_le: NaiveDate,
    pub plafond_vote_centimes: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AjouterMembre {
    pub user_id: Uuid,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DeposerDemande {
    pub fonds_id: Uuid,
    pub eleve_id: Uuid,
    pub cible: String,
    pub montant_demande_centimes: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GesteVersion {
    pub version: i32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AccorderDemande {
    pub version: i32,
    pub montant_accorde_centimes: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MotiverDemande {
    pub version: i32,
    pub motif_code: String,
}

/// Ce que la famille lit de la demande au fonds de son enfant : référence, état, somme et motif codé (jamais la commission).
#[derive(Debug, Clone, Serialize)]
pub struct DemandeFondsFamilleVue {
    pub eleve_prenom: String,
    pub reference: String,
    pub nature_libelle: String,
    pub cible_libelle: String,
    /// `en_cours`, `accordee`, `refusee` ou `annulee` : « déposée » et « en commission » se lisent « en cours ».
    pub etat: String,
    /// Absents pour un titulaire de l'autorité parentale qui ne paie pas (réglage de l'établissement).
    pub montant_demande_centimes: Option<i64>,
    pub montant_accorde_centimes: Option<i64>,
    pub motif_libelle: Option<String>,
    pub annee_scolaire: String,
}

impl PgEnt {
    pub async fn bourses_fonds_creer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: CreerFonds,
    ) -> Result<FondsVue, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        let libelle = cmd.libelle.trim().to_string();
        if !annee_scolaire_valide(&cmd.annee_scolaire)
            || !NATURES.contains(&cmd.nature.as_str())
            || !texte_ligne(&libelle, 1, LIBELLE_MAX)
            || !(1..=PLAFOND_MAX).contains(&cmd.plafond_annuel_centimes)
        {
            return Err(refus(
                RefusMetier::Invalide,
                "année, nature, libellé ou plafond du fonds invalides",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        let r = sqlx::query(
            "INSERT INTO brs_fonds (id, etablissement_id, annee_scolaire, nature, libelle, plafond_annuel_centimes, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT (etablissement_id, annee_scolaire, nature) DO NOTHING",
        )
        .bind(id)
        .bind(etab)
        .bind(&cmd.annee_scolaire)
        .bind(&cmd.nature)
        .bind(&libelle)
        .bind(cmd.plafond_annuel_centimes)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(refus(
                RefusMetier::Conflit,
                "ce fonds existe déjà pour cette année",
            ));
        }
        let vue = b5_fonds(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(vue)
    }

    pub async fn bourses_fonds_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<FondsVue>, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query("SELECT id FROM brs_fonds WHERE etablissement_id = $1 ORDER BY annee_scolaire DESC, nature")
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            out.push(b5_fonds(&mut tx, etab, r.get("id")).await?);
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// Change le plafond annuel ; la base refuse de descendre sous le total déjà accordé.
    pub async fn bourses_fonds_plafond_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        cmd: AjusterPlafond,
    ) -> Result<FondsVue, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        if !(1..=PLAFOND_MAX).contains(&cmd.plafond_annuel_centimes) {
            return Err(refus(RefusMetier::Invalide, "plafond hors bornes"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let cur = sqlx::query(
            "SELECT id FROM brs_fonds WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if cur.is_none() {
            return Err(introuvable());
        }
        let engage: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(montant_accorde_centimes), 0)::bigint FROM brs_fonds_demande WHERE etablissement_id = $1 AND fonds_id = $2 AND statut = 'accordee'",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if cmd.plafond_annuel_centimes < engage {
            return Err(refus(
                RefusMetier::Conflit,
                "le plafond ne peut pas descendre sous les aides déjà accordées",
            ));
        }
        sqlx::query("UPDATE brs_fonds SET plafond_annuel_centimes = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(cmd.plafond_annuel_centimes)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let vue = b5_fonds(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(vue)
    }

    /// Enregistre une délibération du conseil d'administration pour un fonds (ajout seul). Le plafond voté doit être positif ; il
    /// n'a pas à égaler le plafond du fonds, mais le fonds des cantines n'accorde que si la dernière délibération le couvre.
    /// Une séance future est refusée.
    pub async fn bourses_fonds_deliberation_enregistrer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        fonds: Uuid,
        cmd: EnregistrerDeliberation,
    ) -> Result<DeliberationVue, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        let numero = cmd.numero.trim().to_string();
        if !texte_ligne(&numero, 1, NUMERO_MAX)
            || !(1..=PLAFOND_MAX).contains(&cmd.plafond_vote_centimes)
        {
            return Err(refus(
                RefusMetier::Invalide,
                "numéro de délibération ou plafond voté invalides",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let existe: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM brs_fonds WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(fonds)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if existe.is_none() {
            return Err(introuvable());
        }
        let aujourdhui: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
            .bind(etab)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if cmd.seance_le > aujourdhui {
            return Err(refus(
                RefusMetier::Invalide,
                "date de séance dans le futur : la délibération a eu lieu au plus tard aujourd'hui",
            ));
        }
        let id = Uuid::new_v4();
        let r = sqlx::query(
            "INSERT INTO brs_fonds_deliberation (id, etablissement_id, fonds_id, numero, seance_le, plafond_vote_centimes, saisi_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT (etablissement_id, fonds_id, numero) DO NOTHING",
        )
        .bind(id)
        .bind(etab)
        .bind(fonds)
        .bind(&numero)
        .bind(cmd.seance_le)
        .bind(cmd.plafond_vote_centimes)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(refus(
                RefusMetier::Conflit,
                "ce numéro de délibération est déjà enregistré pour ce fonds",
            ));
        }
        let vue = b5_deliberation(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(vue)
    }

    /// Délibérations d'un fonds, de la plus récente à la plus ancienne.
    pub async fn bourses_fonds_deliberations_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        fonds: Uuid,
    ) -> Result<Vec<DeliberationVue>, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let existe: Option<(Uuid,)> =
            sqlx::query_as("SELECT id FROM brs_fonds WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(fonds)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        if existe.is_none() {
            return Err(introuvable());
        }
        let rows = sqlx::query(
            "SELECT id, fonds_id, numero, seance_le, plafond_vote_centimes, cree_le FROM brs_fonds_deliberation
              WHERE etablissement_id = $1 AND fonds_id = $2 ORDER BY seance_le DESC, cree_le DESC LIMIT $3",
        )
        .bind(etab)
        .bind(fonds)
        .bind(LISTE_MAX)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows.into_iter().map(deliberation_ligne).collect())
    }

    /// Désigne un compte existant de l'établissement comme membre de la commission d'un fonds (gestion seulement). Pas de compte,
    /// pas de membre : aucun compte n'est créé ici et aucun rôle n'est donné.
    pub async fn bourses_fonds_membre_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        fonds: Uuid,
        cmd: AjouterMembre,
    ) -> Result<MembreCommissionVue, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let existe: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM brs_fonds WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(fonds)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if existe.is_none() {
            return Err(introuvable());
        }
        let compte: Option<(Uuid,)> = sqlx::query_as("SELECT m.user_id FROM ent_membership m WHERE m.etablissement_id = $1 AND m.user_id = $2 AND m.role <> 'eleve' AND m.etat = 'ouvert' AND (m.date_fin IS NULL OR m.date_fin >= ent_aujourdhui_etab(m.etablissement_id)) AND NOT ent_agent_acces_suspendu(m.user_id, m.etablissement_id)")
            .bind(etab)
            .bind(cmd.user_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        if compte.is_none() {
            return Err(refus(RefusMetier::Invalide, "compte introuvable, inactif ou d'élève : un membre doit déjà avoir un compte d'adulte actif dans l'établissement"));
        }
        let id = Uuid::new_v4();
        let r = sqlx::query(
            "INSERT INTO brs_fonds_membre (id, etablissement_id, fonds_id, user_id, debut, ajoute_par)
             VALUES ($1, $2, $3, $4, ent_aujourdhui_etab($2), $5) ON CONFLICT (etablissement_id, fonds_id, user_id) WHERE fin IS NULL DO NOTHING",
        )
        .bind(id)
        .bind(etab)
        .bind(fonds)
        .bind(cmd.user_id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(refus(
                RefusMetier::Conflit,
                "cette personne est déjà membre de la commission de ce fonds",
            ));
        }
        let vue = membre_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(vue)
    }

    /// Recherche par nom ou courriel (deux lettres au moins, vingt résultats au plus) parmi les comptes actifs de l'établissement,
    /// pour désigner un membre. Gestion seulement ; ne renvoie ni élève ni donnée de dossier.
    pub async fn bourses_fonds_comptes_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        q: &str,
    ) -> Result<Vec<CompteCandidatVue>, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        let needle = q.trim();
        if needle.chars().count() < 2 {
            return Ok(Vec::new());
        }
        let motif = format!(
            "%{}%",
            needle
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_")
        );
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(
            "SELECT u.id, u.email, u.display_name, m.role FROM ent_user u
               JOIN ent_membership m ON m.user_id = u.id AND m.etablissement_id = $1
              WHERE m.role <> 'eleve' AND m.etat = 'ouvert' AND (m.date_fin IS NULL OR m.date_fin >= ent_aujourdhui_etab(m.etablissement_id))
                AND NOT ent_agent_acces_suspendu(m.user_id, m.etablissement_id)
                AND (u.email ILIKE $2 OR COALESCE(u.display_name, '') ILIKE $2)
              ORDER BY COALESCE(u.display_name, u.email) LIMIT 20",
        )
        .bind(etab)
        .bind(&motif)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|r| {
                let nom: Option<String> = r.get("display_name");
                let email: String = r.get("email");
                CompteCandidatVue {
                    user_id: r.get("id"),
                    libelle: nom.filter(|n| !n.trim().is_empty()).unwrap_or(email),
                    role: r.get("role"),
                }
            })
            .collect())
    }

    /// Retire un membre (définitif : une nouvelle désignation crée une nouvelle ligne).
    pub async fn bourses_fonds_membre_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        membre: Uuid,
    ) -> Result<MembreCommissionVue, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query("UPDATE brs_fonds_membre SET fin = ent_aujourdhui_etab($1), retire_par = $3 WHERE etablissement_id = $1 AND id = $2 AND fin IS NULL")
            .bind(etab)
            .bind(membre)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        let vue = membre_vue(&mut tx, etab, membre).await?;
        tx.commit().await.map_err(db)?;
        Ok(vue)
    }

    pub async fn bourses_fonds_membres_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        fonds: Uuid,
    ) -> Result<Vec<MembreCommissionVue>, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(
            "SELECT b.id, b.fonds_id, b.user_id, b.debut, b.fin, COALESCE(NULLIF(btrim(u.display_name), ''), u.email, '') AS libelle
               FROM brs_fonds_membre b LEFT JOIN ent_user u ON u.id = b.user_id
              WHERE b.etablissement_id = $1 AND b.fonds_id = $2 ORDER BY b.debut DESC, b.cree_le DESC LIMIT $3",
        )
            .bind(etab)
            .bind(fonds)
            .bind(LISTE_MAX)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows.into_iter().map(membre_ligne).collect())
    }

    /// Fonds dont l'acteur est membre actif de la commission. Aucun droit de rôle : l'appartenance suffit, et ne donne que cela.
    pub async fn bourses_mes_fonds_commission_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
    ) -> Result<Vec<FondsCommissionVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(
            "SELECT f.id, f.annee_scolaire, f.nature, f.libelle FROM brs_fonds f
              WHERE f.etablissement_id = $1 AND EXISTS (SELECT 1 FROM brs_fonds_membre m WHERE m.etablissement_id = f.etablissement_id
                    AND m.fonds_id = f.id AND m.user_id = $2 AND m.fin IS NULL
                    AND EXISTS (SELECT 1 FROM ent_membership c WHERE c.etablissement_id = m.etablissement_id AND c.user_id = m.user_id
                                AND c.etat = 'ouvert' AND (c.date_fin IS NULL OR c.date_fin >= ent_aujourdhui_etab(c.etablissement_id))
                                AND NOT ent_agent_acces_suspendu(c.user_id, c.etablissement_id)))
              ORDER BY f.annee_scolaire DESC, f.nature",
        )
        .bind(etab)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|r| {
                let nature: String = r.get("nature");
                FondsCommissionVue {
                    id: r.get("id"),
                    annee_scolaire: r.get("annee_scolaire"),
                    nature_libelle: nature_libelle(&nature).to_string(),
                    nature,
                    libelle: r.get("libelle"),
                }
            })
            .collect())
    }

    /// Lecture de la commission par un **membre** (`bourses.commission_lire`) : vue pseudonymisée seule (jamais l'élève), sans export,
    /// chaque lecture inscrite au journal en ajout seul. Un non-membre, un membre retiré ou un fonds inconnu : « introuvable ».
    pub async fn bourses_fonds_commission_membre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        fonds: Uuid,
        statut: Option<String>,
    ) -> Result<Vec<DemandeCommissionVue>, EntDbError> {
        statut_filtre(&statut)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let membre: Option<(Uuid,)> = sqlx::query_as(
            "SELECT b.id FROM brs_fonds_membre b JOIN ent_membership m ON m.etablissement_id = b.etablissement_id AND m.user_id = b.user_id
              WHERE b.etablissement_id = $1 AND b.fonds_id = $2 AND b.user_id = $3 AND b.fin IS NULL AND m.etat = 'ouvert' AND (m.date_fin IS NULL OR m.date_fin >= ent_aujourdhui_etab(m.etablissement_id)) AND NOT ent_agent_acces_suspendu(m.user_id, m.etablissement_id)",
        )
        .bind(etab)
        .bind(fonds)
        .bind(acteur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if membre.is_none() {
            return Err(introuvable());
        }
        let rows = sqlx::query(
            "SELECT id, reference, statut, cible, montant_demande_centimes, montant_accorde_centimes, motif_code, version
               FROM brs_fonds_demande WHERE etablissement_id = $1 AND fonds_id = $2 AND ($3::text IS NULL OR statut = $3)
              ORDER BY reference LIMIT $4",
        )
        .bind(etab)
        .bind(fonds)
        .bind(&statut)
        .bind(LISTE_MAX)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query("INSERT INTO brs_fonds_consultation (id, etablissement_id, fonds_id, user_id, nb_lignes) VALUES ($1, $2, $3, $4, $5)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(fonds)
            .bind(acteur)
            .bind(rows.len() as i32)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows.into_iter().map(commission_ligne).collect())
    }

    /// Journal des lectures de la commission (gestion) : qui, quand, combien de lignes.
    pub async fn bourses_fonds_consultations_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        fonds: Uuid,
    ) -> Result<Vec<ConsultationCommissionVue>, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(
            "SELECT c.user_id, c.nb_lignes, c.cree_le, COALESCE(NULLIF(btrim(u.display_name), ''), u.email, '') AS libelle
               FROM brs_fonds_consultation c LEFT JOIN ent_user u ON u.id = c.user_id
              WHERE c.etablissement_id = $1 AND c.fonds_id = $2 ORDER BY c.cree_le DESC LIMIT $3",
        )
            .bind(etab)
            .bind(fonds)
            .bind(LISTE_MAX)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|r| ConsultationCommissionVue {
                user_id: r.get("user_id"),
                libelle: r.get("libelle"),
                nb_lignes: r.get("nb_lignes"),
                cree_le: r.get("cree_le"),
            })
            .collect())
    }

    pub async fn bourses_fonds_demande_deposer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: DeposerDemande,
    ) -> Result<DemandeVue, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        if !CIBLES.iter().any(|(k, _)| *k == cmd.cible)
            || !(1..=MONTANT_MAX).contains(&cmd.montant_demande_centimes)
        {
            return Err(refus(
                RefusMetier::Invalide,
                "cible ou montant de la demande invalides",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let fonds =
            sqlx::query("SELECT nature FROM brs_fonds WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(cmd.fonds_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?
                .ok_or_else(introuvable)?;
        if fonds.get::<String, _>("nature") == "cantine" && cmd.cible != "restauration" {
            return Err(refus(
                RefusMetier::Invalide,
                "le fonds des cantines ne finance que la restauration",
            ));
        }
        let eleve: Option<(Uuid,)> =
            sqlx::query_as("SELECT id FROM ent_eleve WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(cmd.eleve_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        if eleve.is_none() {
            return Err(introuvable());
        }
        let deja: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM brs_fonds_demande WHERE etablissement_id = $1 AND fonds_id = $2 AND eleve_id = $3 AND statut IN ('deposee', 'commission') FOR UPDATE",
        )
        .bind(etab)
        .bind(cmd.fonds_id)
        .bind(cmd.eleve_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if deja.is_some() {
            return Err(refus(
                RefusMetier::Conflit,
                "une demande est déjà en attente pour cet élève dans ce fonds",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO brs_fonds_demande (id, etablissement_id, fonds_id, eleve_id, reference, cible, montant_demande_centimes, saisi_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(id)
        .bind(etab)
        .bind(cmd.fonds_id)
        .bind(cmd.eleve_id)
        .bind(reference_depuis(id))
        .bind(&cmd.cible)
        .bind(cmd.montant_demande_centimes)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        b5_historique(&mut tx, etab, id, 1, "depot", acteur).await?;
        let vue = b5_demande(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(vue)
    }

    /// Demandes d'un fonds, lues par la gestion (identité comprise).
    pub async fn bourses_fonds_demandes_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        fonds: Uuid,
        statut: Option<String>,
    ) -> Result<Vec<DemandeVue>, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        statut_filtre(&statut)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(
            "SELECT id FROM brs_fonds_demande WHERE etablissement_id = $1 AND fonds_id = $2 AND ($3::text IS NULL OR statut = $3)
              ORDER BY cree_le, id LIMIT $4",
        )
        .bind(etab)
        .bind(fonds)
        .bind(&statut)
        .bind(LISTE_MAX)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            out.push(b5_demande(&mut tx, etab, r.get("id")).await?);
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// Demandes d'un fonds telles que la **commission** les lit : référence, cible et montants, jamais l'élève.
    pub async fn bourses_fonds_commission_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        fonds: Uuid,
        statut: Option<String>,
    ) -> Result<Vec<DemandeCommissionVue>, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        statut_filtre(&statut)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(
            "SELECT id, reference, statut, cible, montant_demande_centimes, montant_accorde_centimes, motif_code, version
               FROM brs_fonds_demande WHERE etablissement_id = $1 AND fonds_id = $2 AND ($3::text IS NULL OR statut = $3)
              ORDER BY reference LIMIT $4",
        )
        .bind(etab)
        .bind(fonds)
        .bind(&statut)
        .bind(LISTE_MAX)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows.into_iter().map(commission_ligne).collect())
    }

    pub async fn bourses_fonds_demande_commission_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        cmd: GesteVersion,
    ) -> Result<DemandeVue, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        self.b0_sans_conflit(
            etab,
            acteur,
            role,
            "SELECT eleve_id FROM brs_fonds_demande WHERE etablissement_id = $1 AND id = $2",
            id,
        )
        .await?;
        self.b5_geste(etab, acteur, id, cmd.version, "commission", None, None)
            .await
    }

    pub async fn bourses_fonds_demande_accorder_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        cmd: AccorderDemande,
    ) -> Result<DemandeVue, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        if !(1..=MONTANT_MAX).contains(&cmd.montant_accorde_centimes) {
            return Err(refus(RefusMetier::Invalide, "montant accordé hors bornes"));
        }
        self.b0_sans_conflit(
            etab,
            acteur,
            role,
            "SELECT eleve_id FROM brs_fonds_demande WHERE etablissement_id = $1 AND id = $2",
            id,
        )
        .await?;
        self.b5_geste(
            etab,
            acteur,
            id,
            cmd.version,
            "accord",
            Some(cmd.montant_accorde_centimes),
            None,
        )
        .await
    }

    pub async fn bourses_fonds_demande_refuser_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        cmd: MotiverDemande,
    ) -> Result<DemandeVue, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        let code = motif_obligatoire(&cmd.motif_code)?;
        self.b0_sans_conflit(
            etab,
            acteur,
            role,
            "SELECT eleve_id FROM brs_fonds_demande WHERE etablissement_id = $1 AND id = $2",
            id,
        )
        .await?;
        self.b5_geste(etab, acteur, id, cmd.version, "refus", None, Some(code))
            .await
    }

    pub async fn bourses_fonds_demande_annuler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        cmd: MotiverDemande,
    ) -> Result<DemandeVue, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        let code = motif_obligatoire(&cmd.motif_code)?;
        self.b0_sans_conflit(
            etab,
            acteur,
            role,
            "SELECT eleve_id FROM brs_fonds_demande WHERE etablissement_id = $1 AND id = $2",
            id,
        )
        .await?;
        self.b5_geste(
            etab,
            acteur,
            id,
            cmd.version,
            "annulation",
            None,
            Some(code),
        )
        .await
    }

    pub async fn bourses_fonds_demande_historique_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<Vec<HistoriqueDemandeVue>, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        b5_demande(&mut tx, etab, id).await?;
        let rows = sqlx::query(
            "SELECT version, geste, statut, montant_accorde_centimes, motif_code, auteur_user_id, cree_le
               FROM brs_fonds_historique WHERE etablissement_id = $1 AND demande_id = $2 ORDER BY version",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|r| HistoriqueDemandeVue {
                version: r.get("version"),
                geste: r.get("geste"),
                statut: r.get("statut"),
                montant_accorde_centimes: r.get("montant_accorde_centimes"),
                motif_code: r.get("motif_code"),
                auteur_user_id: r.get("auteur_user_id"),
                cree_le: r.get("cree_le"),
            })
            .collect())
    }

    async fn b5_geste(
        &self,
        etab: Uuid,
        acteur: Uuid,
        id: Uuid,
        version: i32,
        geste: &str,
        accorde: Option<i64>,
        motif_code: Option<String>,
    ) -> Result<DemandeVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let cur = sqlx::query("SELECT statut, version, montant_demande_centimes FROM brs_fonds_demande WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        let statut: String = cur.get("statut");
        if cur.get::<i32, _>("version") != version {
            return Err(refus(
                RefusMetier::Conflit,
                "la demande a changé depuis votre lecture",
            ));
        }
        let Some(suivant) = transition(&statut, geste) else {
            return Err(refus(
                RefusMetier::Conflit,
                "ce geste n'est pas permis dans l'état actuel de la demande",
            ));
        };
        if let Some(m) = accorde {
            if m > cur.get::<i64, _>("montant_demande_centimes") {
                return Err(refus(
                    RefusMetier::Invalide,
                    "le montant accordé dépasse le montant demandé",
                ));
            }
            // Plafond du fonds : refus net avant la garde de la base (même règle, message clair).
            let (plafond, engage): (i64, i64) = sqlx::query_as(
                "SELECT f.plafond_annuel_centimes,
                        COALESCE((SELECT SUM(a.montant_accorde_centimes) FROM brs_fonds_demande a
                                   WHERE a.etablissement_id = f.etablissement_id AND a.fonds_id = f.id AND a.statut = 'accordee'), 0)::bigint
                   FROM brs_fonds f JOIN brs_fonds_demande d ON d.etablissement_id = f.etablissement_id AND d.fonds_id = f.id
                  WHERE d.etablissement_id = $1 AND d.id = $2 FOR UPDATE OF f",
            )
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if engage + m > plafond {
                return Err(refus(
                    RefusMetier::Conflit,
                    "le plafond annuel du fonds serait dépassé",
                ));
            }
            // Fonds des cantines : la dernière délibération du conseil d'administration doit couvrir le plafond (même règle que la base).
            let (nature, vote): (String, i64) = sqlx::query_as(
                "SELECT f.nature, COALESCE((SELECT v.plafond_vote_centimes FROM brs_fonds_deliberation v
                                              WHERE v.etablissement_id = f.etablissement_id AND v.fonds_id = f.id AND v.seance_le <= ent_aujourdhui_etab($1)
                                              ORDER BY v.seance_le DESC, v.cree_le DESC LIMIT 1), 0)::bigint
                   FROM brs_fonds f JOIN brs_fonds_demande d ON d.etablissement_id = f.etablissement_id AND d.fonds_id = f.id
                  WHERE d.etablissement_id = $1 AND d.id = $2",
            )
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if nature == "cantine" && vote < plafond {
                return Err(refus(RefusMetier::Conflit, "le fonds des cantines exige que la dernière délibération du conseil d'administration couvre son plafond"));
            }
        }
        let decide = matches!(geste, "accord" | "refus" | "annulation");
        sqlx::query(
            "UPDATE brs_fonds_demande SET statut = $3, version = version + 1, modifie_le = now(),
                    montant_accorde_centimes = $4, motif_code = $5,
                    decide_par = CASE WHEN $6 THEN $7 ELSE decide_par END, decide_le = CASE WHEN $6 THEN now() ELSE decide_le END
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(suivant)
        .bind(accorde)
        .bind(&motif_code)
        .bind(decide)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        b5_historique(&mut tx, etab, id, version + 1, geste, acteur).await?;
        if decide {
            b5_evenement(&mut tx, etab, id, acteur).await?;
        }
        let vue = b5_demande(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(vue)
    }
}

fn statut_filtre(statut: &Option<String>) -> Result<(), EntDbError> {
    if statut.as_deref().is_some_and(|s| {
        !matches!(
            s,
            "deposee" | "commission" | "accordee" | "refusee" | "annulee"
        )
    }) {
        return Err(refus(RefusMetier::Invalide, "statut inconnu"));
    }
    Ok(())
}

async fn b5_fonds(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<FondsVue, EntDbError> {
    let r = sqlx::query(
        "SELECT f.id, f.annee_scolaire, f.nature, f.libelle, f.plafond_annuel_centimes,
                COALESCE(SUM(d.montant_accorde_centimes) FILTER (WHERE d.statut = 'accordee'), 0)::bigint AS accorde,
                COALESCE(SUM(d.montant_demande_centimes) FILTER (WHERE d.statut IN ('deposee', 'commission')), 0)::bigint AS attente
           FROM brs_fonds f LEFT JOIN brs_fonds_demande d ON d.etablissement_id = f.etablissement_id AND d.fonds_id = f.id
          WHERE f.etablissement_id = $1 AND f.id = $2 GROUP BY f.id",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    let (plafond, accorde): (i64, i64) = (r.get("plafond_annuel_centimes"), r.get("accorde"));
    let nature: String = r.get("nature");
    Ok(FondsVue {
        id: r.get("id"),
        annee_scolaire: r.get("annee_scolaire"),
        nature_libelle: nature_libelle(&nature).to_string(),
        nature,
        libelle: r.get("libelle"),
        plafond_annuel_centimes: plafond,
        accorde_centimes: accorde,
        reste_centimes: plafond - accorde,
        en_attente_centimes: r.get("attente"),
    })
}

fn commission_ligne(r: sqlx::postgres::PgRow) -> DemandeCommissionVue {
    let cible: String = r.get("cible");
    let motif: Option<String> = r.get("motif_code");
    DemandeCommissionVue {
        id: r.get("id"),
        reference: r.get("reference"),
        statut: r.get("statut"),
        cible_libelle: cible_libelle(&cible).to_string(),
        cible,
        montant_demande_centimes: r.get("montant_demande_centimes"),
        montant_accorde_centimes: r.get("montant_accorde_centimes"),
        motif_libelle: motif_libelle(motif.as_deref()).map(str::to_string),
        motif_code: motif,
        version: r.get("version"),
    }
}

fn membre_ligne(r: sqlx::postgres::PgRow) -> MembreCommissionVue {
    MembreCommissionVue {
        id: r.get("id"),
        fonds_id: r.get("fonds_id"),
        user_id: r.get("user_id"),
        libelle: r.get("libelle"),
        debut: r.get("debut"),
        fin: r.get("fin"),
    }
}

async fn membre_vue(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<MembreCommissionVue, EntDbError> {
    let r = sqlx::query(
        "SELECT b.id, b.fonds_id, b.user_id, b.debut, b.fin, COALESCE(NULLIF(btrim(u.display_name), ''), u.email, '') AS libelle
           FROM brs_fonds_membre b LEFT JOIN ent_user u ON u.id = b.user_id WHERE b.etablissement_id = $1 AND b.id = $2",
    )
        .bind(etab)
        .bind(id)
        .fetch_optional(conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
    Ok(membre_ligne(r))
}

fn deliberation_ligne(r: sqlx::postgres::PgRow) -> DeliberationVue {
    DeliberationVue {
        id: r.get("id"),
        fonds_id: r.get("fonds_id"),
        numero: r.get("numero"),
        seance_le: r.get("seance_le"),
        plafond_vote_centimes: r.get("plafond_vote_centimes"),
        cree_le: r.get("cree_le"),
    }
}

async fn b5_deliberation(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<DeliberationVue, EntDbError> {
    let r = sqlx::query("SELECT id, fonds_id, numero, seance_le, plafond_vote_centimes, cree_le FROM brs_fonds_deliberation WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(id)
        .fetch_optional(conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
    Ok(deliberation_ligne(r))
}

async fn b5_demande(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<DemandeVue, EntDbError> {
    let r = sqlx::query(
        "SELECT d.id, d.fonds_id, d.eleve_id, e.nom, e.prenom, d.reference, d.statut, d.cible, d.montant_demande_centimes,
                d.montant_accorde_centimes, d.motif_code, d.version
           FROM brs_fonds_demande d JOIN ent_eleve e ON e.etablissement_id = d.etablissement_id AND e.id = d.eleve_id
          WHERE d.etablissement_id = $1 AND d.id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    let cible: String = r.get("cible");
    let motif: Option<String> = r.get("motif_code");
    Ok(DemandeVue {
        id: r.get("id"),
        fonds_id: r.get("fonds_id"),
        eleve_id: r.get("eleve_id"),
        eleve_nom: r.get("nom"),
        eleve_prenom: r.get("prenom"),
        reference: r.get("reference"),
        statut: r.get("statut"),
        cible_libelle: cible_libelle(&cible).to_string(),
        cible,
        montant_demande_centimes: r.get("montant_demande_centimes"),
        montant_accorde_centimes: r.get("montant_accorde_centimes"),
        motif_libelle: motif_libelle(motif.as_deref()).map(str::to_string),
        motif_code: motif,
        version: r.get("version"),
    })
}

async fn b5_historique(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    version: i32,
    geste: &str,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO brs_fonds_historique (id, etablissement_id, demande_id, version, geste, statut, montant_accorde_centimes, motif_code, auteur_user_id)
         SELECT $1, etablissement_id, id, $3, $4, statut, montant_accorde_centimes, motif_code, $5
           FROM brs_fonds_demande WHERE etablissement_id = $2 AND id = $6",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(version)
    .bind(geste)
    .bind(acteur)
    .bind(id)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// Enveloppe neutre : l'identifiant de la demande seulement. Ni élève, ni montant, ni échelon : la commission est pseudonymisée.
async fn b5_evenement(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    conn.publier(MetierEventDraft {
        etablissement_id: etab,
        type_name: types::FONDS_DEMANDE_DECIDEE.to_string(),
        aggregate: AggregateKind::Bourse,
        aggregate_id: id,
        eleve_id: None,
        payload: serde_json::json!({ "id": id }),
        actor_user_id: Some(acteur.to_string()),
    })
    .await?;
    Ok(())
}

impl PgEnt {
    /// Demandes au fonds des enfants de la personne connectée (parent avec autorité ou payeur, élève majeur).
    pub async fn bourses_mes_demandes_fonds_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<DemandeFondsFamilleVue>, EntDbError> {
        if !matches!(
            ent_auth::Role::parse(role),
            Some(ent_auth::Role::Parent | ent_auth::Role::Eleve)
        ) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(&format!(
            "SELECT e.prenom, x.reference, f.nature, f.annee_scolaire, x.cible, x.statut,
                    CASE WHEN v.oui THEN x.montant_demande_centimes END AS montant_demande_centimes,
                    CASE WHEN v.oui THEN x.montant_accorde_centimes END AS montant_accorde_centimes, x.motif_code,
                    v.oui AS visibles
               FROM brs_fonds_demande x
               JOIN brs_fonds f ON f.etablissement_id = x.etablissement_id AND f.id = x.fonds_id
               JOIN ent_eleve e ON e.etablissement_id = x.etablissement_id AND e.id = x.eleve_id
              CROSS JOIN LATERAL (SELECT ent_brs_montants_visibles(x.etablissement_id, x.eleve_id, $2) AS oui) v
              WHERE x.etablissement_id = $1 AND {}
              ORDER BY f.annee_scolaire DESC, x.cree_le DESC LIMIT 200",
            crate::bourses_b6::LIEN_FAMILLE
        ))
        .bind(etab)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|r| {
                let statut: String = r.get("statut");
                let cible: String = r.get("cible");
                let nature: String = r.get("nature");
                let motif: Option<String> = r.get("motif_code");
                DemandeFondsFamilleVue {
                    eleve_prenom: r.get("prenom"),
                    reference: r.get("reference"),
                    nature_libelle: nature_libelle(&nature).to_string(),
                    cible_libelle: cible_libelle(&cible).to_string(),
                    etat: if matches!(statut.as_str(), "deposee" | "commission") {
                        "en_cours".to_string()
                    } else {
                        statut
                    },
                    montant_demande_centimes: r.get("montant_demande_centimes"),
                    montant_accorde_centimes: r.get("montant_accorde_centimes"),
                    // Sans les montants, pas le motif réel non plus (il dit les ressources).
                    motif_libelle: match motif_libelle(motif.as_deref()) {
                        Some(_) if !r.get::<bool, _>("visibles") => {
                            Some("Motif communiqué par l'établissement".to_string())
                        }
                        l => l.map(str::to_string),
                    },
                    annee_scolaire: r.get("annee_scolaire"),
                }
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_transitions_de_la_demande_sont_fermees() {
        assert_eq!(transition("deposee", "commission"), Some("commission"));
        assert_eq!(transition("commission", "accord"), Some("accordee"));
        assert_eq!(
            transition("deposee", "accord"),
            None,
            "pas d'accord sans passage en commission"
        );
        assert_eq!(transition("deposee", "refus"), Some("refusee"));
        assert_eq!(transition("commission", "annulation"), Some("annulee"));
        assert_eq!(transition("accordee", "annulation"), None);
        assert_eq!(transition("refusee", "commission"), None);
    }

    #[test]
    fn la_reference_est_opaque_et_stable() {
        let id = Uuid::parse_str("0123abcd-4567-89ef-0123-456789abcdef").unwrap();
        assert_eq!(reference_depuis(id), "FS-0123ABCD45");
        assert_ne!(reference_depuis(id), reference_depuis(Uuid::new_v4()));
    }

    #[test]
    fn les_motifs_et_cibles_sont_fermes() {
        assert!(motif_obligatoire("plafond_du_fonds").is_ok());
        assert!(motif_obligatoire("ils ont un revenu élevé").is_err());
        assert_eq!(cible_libelle("restauration"), "Restauration");
        assert_eq!(nature_libelle("cantine"), "Fonds des cantines");
    }
}
