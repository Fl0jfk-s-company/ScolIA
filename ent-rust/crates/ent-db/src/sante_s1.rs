//! Socle 34 santé, lot S1 : niveaux d'activation, avis du DPO, cercle de soins, journal des accès, accès d'urgence de
//! la vie scolaire et accès rouverts par l'élève majeur (`34_SANTE.md` §6, §15, §16.1, §17, §22, §23 MIG-6, §30.10).
//!
//! Principes :
//! - **N-0 par défaut** ; N-1 exige une **attestation favorable du DPO** en vigueur et un cercle non vide ; **N-2 est
//!   refusé** tant que le cabinet hébergé HDS n'existe pas (R-S2, lot S5). Chaque geste est journalisé dans la
//!   transaction du changement (`ent_san_niveau_journal`). La direction gère le module **sans aucun droit sur le
//!   contenu** (R-S1) ; personne n'atteste l'avis du DPO par défaut (rôle paramétrable).
//! - **Journal des accès** (`ent_san_acces`, R-S8) : chaque lecture de santé y est tracée **avant** d'être servie
//!   (fail-closed), sans contenu ; il n'est lu que par l'infirmerie du cercle et par le DPO, jamais par le journal
//!   d'audit générique.
//! - **Accès d'urgence** (SAN-307) : fiche minimale, motif d'une liste fermée, signalé au cercle ; au-delà du seuil il
//!   est **signalé, jamais refusé** (une urgence n'attend pas).
//! - **Majorité** (R-S13) : à la majorité, l'accès des titulaires se ferme (S0) ; l'élève le rouvre compte par compte,
//!   et le révoque.

use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use ent_auth::{modele_par_defaut, Action, Role};
use serde::Serialize;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::ref_commun::db;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod bornes {
    /// Accès d'urgence d'un même lecteur sur 24 heures au-delà desquels l'accès est signalé (S-461).
    pub const SEUIL_URGENCE_24H: i64 = 5;
    /// Un avis du DPO se date au plus un an en arrière.
    pub const AVIS_RETRO_JOURS: i64 = 365;
    /// Une remplaçante est désignée pour un an au plus.
    pub const REMPLACEMENT_MAX_JOURS: i64 = 366;
    /// Lignes du journal des accès servies par lecture.
    pub const JOURNAL_MAX: i64 = 500;
}

/// Motifs d'une ouverture en urgence (liste fermée, aussi en base).
pub const MOTIFS_URGENCE: [&str; 6] = [
    "malaise",
    "blessure",
    "crise",
    "evacuation",
    "recherche_famille",
    "autre_urgence",
];
/// Fonctions du cercle de soins.
pub const FONCTIONS_CERCLE: [&str; 4] = ["infirmier", "medecin", "remplacant", "referent_pai"];
/// Catégories du journal des accès (aussi en base).
pub const CATEGORIES_ACCES: [&str; 24] = [
    "fiche",
    "fiche_pdf",
    "pai",
    "pai_piece",
    "pai_organisation",
    "pai_a_reviser",
    "passages",
    "fiche_urgence",
    "fiche_urgence_complete",
    "journal",
    "configuration",
    "dossier_dpo",
    // Lot S2a (6410) : registre des mouvements, son export, « qui est à l'infirmerie ».
    "registre",
    "registre_export",
    "mouvements",
    // Lot S2c (6412) : consignes d'un élève ou du jour, export de la restauration, trousses.
    "consignes",
    "consignes_export",
    "trousses",
    // Lot S8 (6440) : situations sanitaires, évictions, exports de contacts pour l'ARS.
    "crise",
    "evictions",
    "crise_contacts",
    // Lot S6 (6441) : statut vaccinal d'admission.
    "vaccination",
    // Lot S9 (7500) : revue des données échues, dossier de liaison.
    "conservation",
    "liaison",
];

pub(crate) fn refus(nature: RefusMetier, m: &'static str) -> EntDbError {
    EntDbError::Refus(nature, m)
}

pub(crate) fn introuvable() -> EntDbError {
    EntDbError::Domain(domain_eleve::DomainError::NotFound)
}

pub(crate) fn texte_ligne(t: &str, min: usize, max: usize) -> bool {
    let n = t.trim().chars().count();
    (min..=max).contains(&n) && !t.contains(['\r', '\n'])
}

/// Règles pures (testées sans base).
pub mod regles {
    use super::*;

    /// Un avis du DPO : jamais futur, un an au plus en arrière.
    pub fn avis_date_valide(avis_le: NaiveDate, jour: NaiveDate) -> bool {
        avis_le <= jour && avis_le >= jour - Duration::days(bornes::AVIS_RETRO_JOURS)
    }

    /// Un membre est actif au jour donné : non retiré et dans ses dates.
    pub fn membre_actif(
        du: NaiveDate,
        au: Option<NaiveDate>,
        retire: bool,
        jour: NaiveDate,
    ) -> bool {
        !retire && du <= jour && au.is_none_or(|a| a >= jour)
    }

    /// Dates d'un membre du cercle : début au plus tôt aujourd'hui (aucune désignation rétroactive), fin après le
    /// début ; une remplaçante a une fin, un an au plus après le début.
    pub fn dates_membre(
        fonction: &str,
        du: NaiveDate,
        au: Option<NaiveDate>,
        jour: NaiveDate,
    ) -> Result<(), &'static str> {
        if du < jour {
            return Err("une désignation ne se date pas dans le passé");
        }
        if au.is_some_and(|a| a < du) {
            return Err("la fin précède le début");
        }
        if fonction == "remplacant" {
            match au {
                None => return Err("une remplaçante a une date de fin"),
                Some(a) if a > du + Duration::days(bornes::REMPLACEMENT_MAX_JOURS) => {
                    return Err("un remplacement dure un an au plus")
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Rôle de base admis pour une fonction du cercle. Infirmier et remplaçante : profil infirmerie. Médecin :
    /// infirmerie ou personnel (le médecin de secteur n'a pas de profil propre). Référent PAI : un personnel non
    /// soignant de l'établissement (mode sans infirmière, R-S43), jamais une famille ni un élève.
    pub fn role_admis(fonction: &str, role: Option<Role>) -> bool {
        match (fonction, role) {
            ("infirmier" | "remplacant", Some(Role::Infirmerie)) => true,
            ("medecin", Some(Role::Infirmerie | Role::Personnel)) => true,
            ("referent_pai", Some(r)) => {
                !matches!(r, Role::Parent | Role::Eleve | Role::Infirmerie | Role::Psy)
            }
            _ => false,
        }
    }

    /// Fonctions soignantes (le cercle « au sens strict »).
    pub fn soignant(fonction: &str) -> bool {
        matches!(fonction, "infirmier" | "remplacant" | "medecin")
    }
}

// ── Vues ────────────────────────────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct AttestationVue {
    pub id: Uuid,
    pub niveau: String,
    pub avis: String,
    pub reference: String,
    pub avis_le: NaiveDate,
    pub document_id: Option<Uuid>,
    pub atteste_le: DateTime<Utc>,
    pub revoquee_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct MembreCercleVue {
    pub id: Uuid,
    pub user_id: Uuid,
    pub nom: Option<String>,
    pub fonction: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub retire_le: Option<DateTime<Utc>>,
    /// Actif aujourd'hui : non retiré, dans ses dates, toujours membre de l'établissement.
    pub actif: bool,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct LigneJournalNiveau {
    pub action: String,
    pub niveau_avant: Option<String>,
    pub niveau_apres: Option<String>,
    pub attestation_id: Option<Uuid>,
    pub motif: Option<String>,
    pub acteur: Option<Uuid>,
    pub le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EtatModuleSante {
    pub niveau: String,
    pub depuis: Option<DateTime<Utc>>,
    pub demande: Option<String>,
    pub demande_le: Option<DateTime<Utc>>,
    pub attestation_en_vigueur: Option<Uuid>,
    pub attestations: Vec<AttestationVue>,
    pub cercle: Vec<MembreCercleVue>,
    /// Aucun soignant actif (SAN-305) : proposer le mode sans infirmière (référent PAI) ou désigner une remplaçante.
    pub cercle_vide: bool,
    pub mode_sans_infirmiere: bool,
    /// N-2 n'est pas disponible : le cabinet hébergé HDS (lot S5) n'existe pas (R-S2).
    pub n2_disponible: bool,
    pub acces_urgence_non_vus: i64,
    pub journal: Vec<LigneJournalNiveau>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct LigneAccesSante {
    pub id: Uuid,
    pub lecteur_id: Uuid,
    pub casquette: String,
    pub categorie: String,
    pub eleve_id: Option<Uuid>,
    pub contexte: String,
    pub motif_urgence: Option<String>,
    pub seuil_depasse: bool,
    pub vu_le: Option<DateTime<Utc>>,
    pub le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct AccesMajeurVue {
    pub id: Uuid,
    pub user_id: Uuid,
    pub ouvert_le: DateTime<Utc>,
    pub revoque_le: Option<DateTime<Utc>>,
}

/// Compte lié à l'élève majeur, qu'il peut choisir de rouvrir (identité du compte seulement).
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct CompteLieVue {
    pub user_id: Uuid,
    pub nom: Option<String>,
}

/// Une ligne de la matrice des droits santé (dossier d'avis du DPO).
#[derive(Debug, Clone, Serialize)]
pub struct DroitParRole {
    pub role: &'static str,
    pub droits: Vec<&'static str>,
}

/// Dossier d'avis du DPO (SAN-324) : ce que le DPO doit voir pour rendre son avis sur un niveau.
#[derive(Debug, Clone, Serialize)]
pub struct DossierAvisDpo {
    pub etat: EtatModuleSante,
    pub donnees_n1: Vec<&'static str>,
    pub jamais_en_n1: Vec<&'static str>,
    pub matrice: Vec<DroitParRole>,
    pub donnees_indirectes: Vec<&'static str>,
    pub hebergement: &'static str,
    pub garanties: Vec<&'static str>,
}

#[derive(Debug, Clone)]
pub struct Attester {
    pub niveau: String,
    pub avis: String,
    pub reference: String,
    pub avis_le: NaiveDate,
    pub document_id: Option<Uuid>,
}

#[derive(Debug, Clone)]
pub struct AjoutMembre {
    pub user_id: Uuid,
    pub fonction: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
}

#[derive(Debug, Clone, Default)]
pub struct FiltreJournal {
    pub eleve_id: Option<Uuid>,
    pub urgences_seulement: bool,
}

// ── Lectures internes ───────────────────────────────────────────────────────────────────────────────────────

async fn aujourdhui(conn: &mut PgConnection, etab: Uuid) -> Result<NaiveDate, EntDbError> {
    sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(conn)
        .await
        .map_err(db)
}

/// Niveau courant (`n0` sans ligne) et attestation en vigueur.
async fn niveau_courant(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<(String, Option<Uuid>), EntDbError> {
    let r: Option<(String, Option<Uuid>)> = sqlx::query_as(
        "SELECT niveau, attestation_id FROM ent_san_niveau WHERE etablissement_id = $1 FOR UPDATE",
    )
    .bind(etab)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    Ok(r.unwrap_or_else(|| ("n0".into(), None)))
}

async fn journaliser_niveau(
    conn: &mut PgConnection,
    etab: Uuid,
    action: &str,
    avant: Option<&str>,
    apres: Option<&str>,
    attestation: Option<Uuid>,
    motif: Option<&str>,
    acteur: Option<Uuid>,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_san_niveau_journal (id, etablissement_id, action, niveau_avant, niveau_apres, attestation_id,
                                             motif, acteur)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(action)
    .bind(avant)
    .bind(apres)
    .bind(attestation)
    .bind(motif)
    .bind(acteur)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

async fn cercle(
    conn: &mut PgConnection,
    etab: Uuid,
    jour: NaiveDate,
) -> Result<Vec<MembreCercleVue>, EntDbError> {
    sqlx::query_as(
        "SELECT c.id, c.user_id, u.display_name AS nom, c.fonction, c.du, c.au, c.retire_le,
                (c.retire_le IS NULL AND c.du <= $2 AND (c.au IS NULL OR c.au >= $2)
                 AND EXISTS (SELECT 1 FROM ent_membership m
                              WHERE m.etablissement_id = c.etablissement_id AND m.user_id = c.user_id)) AS actif
           FROM ent_san_cercle_membre c
           LEFT JOIN ent_user u ON u.id = c.user_id
          WHERE c.etablissement_id = $1
          ORDER BY c.retire_le IS NOT NULL, c.fonction, c.du, c.id",
    )
    .bind(etab)
    .bind(jour)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// Le compte est-il un soignant actif du cercle (infirmier ou remplaçante) ?
pub(crate) async fn infirmier_du_cercle(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_san_cercle_membre c
                         WHERE c.etablissement_id = $1 AND c.user_id = $2 AND c.retire_le IS NULL
                           AND c.fonction IN ('infirmier', 'remplacant')
                           AND c.du <= ent_aujourdhui_etab($1) AND (c.au IS NULL OR c.au >= ent_aujourdhui_etab($1)))",
    )
    .bind(etab)
    .bind(user)
    .fetch_one(conn)
    .await
    .map_err(db)
}

impl PgEnt {
    pub(crate) async fn s1_exiger(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        action: Action,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement_conn(conn, etab, acteur, role, action)
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    // ── Journal des accès (R-S8) ────────────────────────────────────────────────────────────────────────────

    /// Trace une lecture de santé dans `ent_san_acces`, **avant** de la servir : une erreur refuse la lecture
    /// (fail-closed). Aucun contenu : catégorie, élève, casquette. Validée dans sa propre transaction.
    pub async fn tracer_acces_sante(
        &self,
        etab: Uuid,
        lecteur: Uuid,
        role: &str,
        eleve_id: Option<Uuid>,
        categorie: &'static str,
    ) -> Result<(), EntDbError> {
        debug_assert!(CATEGORIES_ACCES.contains(&categorie));
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_san_acces (id, etablissement_id, lecteur_id, casquette, categorie, eleve_id, contexte)
             VALUES ($1, $2, $3, $4, $5, $6, 'ecran')",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(lecteur)
        .bind(role)
        .bind(categorie)
        .bind(eleve_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db).inspect_err(|e| {
            tracing::error!(categorie, error = %e, "échec de la trace d'accès santé : lecture refusée");
        })
    }

    /// Trace une ouverture en urgence (SAN-307) : motif, seuil sur 24 heures (signalé, jamais refusé).
    pub(crate) async fn tracer_acces_sante_urgence(
        &self,
        etab: Uuid,
        lecteur: Uuid,
        role: &str,
        eleve_id: Uuid,
        categorie: &'static str,
        motif: &'static str,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_san_acces (id, etablissement_id, lecteur_id, casquette, categorie, eleve_id, contexte,
                                        motif_urgence, seuil_depasse)
             SELECT $1, $2, $3, $4, $5, $6, 'urgence', $7,
                    (SELECT count(*) FROM ent_san_acces a
                      WHERE a.etablissement_id = $2 AND a.lecteur_id = $3 AND a.contexte = 'urgence'
                        AND a.le > now() - interval '24 hours') >= $8",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(lecteur)
        .bind(role)
        .bind(categorie)
        .bind(eleve_id)
        .bind(motif)
        .bind(bornes::SEUIL_URGENCE_24H)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// Ouvrir en urgence la fiche minimale d'un élève (vie scolaire, SAN-307).
    pub async fn sante_urgence_ouvrir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
        motif: &str,
    ) -> Result<crate::sante_acc::FicheUrgence, EntDbError> {
        let Some(motif) = MOTIFS_URGENCE.iter().copied().find(|m| *m == motif) else {
            return Err(refus(RefusMetier::Invalide, "motif d'urgence inconnu"));
        };
        self.fiche_urgence_interne(etab, acteur, role, eleve_id, Utc::now(), Some(motif))
            .await
    }

    /// Journal des accès santé : l'infirmerie **du cercle** (titulaire ou remplaçante en fonction) et le DPO (rôle
    /// paramétrable portant `sante.journal.lire`). La lecture du journal est elle-même tracée.
    pub async fn sante_journal_acces_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        filtre: FiltreJournal,
    ) -> Result<Vec<LigneAccesSante>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s1_exiger(&mut tx, etab, acteur, role, Action::SanteJournalLire)
            .await?;
        if Role::parse(role) == Some(Role::Infirmerie)
            && !infirmier_du_cercle(&mut tx, etab, acteur).await?
        {
            return Err(EntDbError::Forbidden);
        }
        let lignes: Vec<LigneAccesSante> = sqlx::query_as(
            "SELECT id, lecteur_id, casquette, categorie, eleve_id, contexte, motif_urgence, seuil_depasse, vu_le, le
               FROM ent_san_acces
              WHERE etablissement_id = $1 AND ($2::uuid IS NULL OR eleve_id = $2)
                AND (NOT $3 OR contexte = 'urgence')
              ORDER BY le DESC, id LIMIT $4",
        )
        .bind(etab)
        .bind(filtre.eleve_id)
        .bind(filtre.urgences_seulement)
        .bind(bornes::JOURNAL_MAX)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.tracer_acces_sante(etab, acteur, role, filtre.eleve_id, "journal")
            .await?;
        Ok(lignes)
    }

    /// Le cercle accuse réception d'un accès d'urgence (une fois).
    pub async fn sante_urgence_accuser_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        acces_id: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s1_exiger(&mut tx, etab, acteur, role, Action::SanteJournalLire)
            .await?;
        if !infirmier_du_cercle(&mut tx, etab, acteur).await? {
            return Err(EntDbError::Forbidden);
        }
        let n = sqlx::query(
            "UPDATE ent_san_acces SET vu_le = now(), vu_par = $3
              WHERE etablissement_id = $1 AND id = $2 AND contexte = 'urgence' AND vu_le IS NULL",
        )
        .bind(etab)
        .bind(acces_id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)
    }

    // ── Niveaux (SAN-100 à 104, 113) ────────────────────────────────────────────────────────────────────────

    async fn etat_module_tx(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
    ) -> Result<EtatModuleSante, EntDbError> {
        let jour = aujourdhui(conn, etab).await?;
        let n: Option<(String, DateTime<Utc>, Option<Uuid>, Option<String>, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT niveau, depuis, attestation_id, demande, demande_le FROM ent_san_niveau WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        let attestations: Vec<AttestationVue> = sqlx::query_as(
            "SELECT id, niveau, avis, reference, avis_le, document_id, atteste_le, revoquee_le
               FROM ent_san_attestation WHERE etablissement_id = $1 ORDER BY atteste_le DESC, id",
        )
        .bind(etab)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let membres = cercle(conn, etab, jour).await?;
        let soignant = membres
            .iter()
            .any(|m| m.actif && regles::soignant(&m.fonction) && m.fonction != "medecin");
        let referent = membres
            .iter()
            .any(|m| m.actif && m.fonction == "referent_pai");
        let urgences: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_san_acces WHERE etablissement_id = $1 AND contexte = 'urgence' AND vu_le IS NULL",
        )
        .bind(etab)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        let journal: Vec<LigneJournalNiveau> = sqlx::query_as(
            "SELECT action, niveau_avant, niveau_apres, attestation_id, motif, acteur, le
               FROM ent_san_niveau_journal WHERE etablissement_id = $1 ORDER BY le DESC, id LIMIT 200",
        )
        .bind(etab)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let (niveau, depuis, attestation, demande, demande_le) = match n {
            Some((a, b, c, d, e)) => (a, Some(b), c, d, e),
            None => ("n0".into(), None, None, None, None),
        };
        Ok(EtatModuleSante {
            niveau,
            depuis,
            demande,
            demande_le,
            attestation_en_vigueur: attestation,
            attestations,
            cercle: membres,
            cercle_vide: !soignant,
            mode_sans_infirmiere: !soignant && referent,
            n2_disponible: false,
            acces_urgence_non_vus: urgences,
            journal,
        })
    }

    /// État du module : niveau, demande, attestations, cercle, journal de configuration (SAN-100, 113).
    pub async fn sante_module_etat_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<EtatModuleSante, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s1_exiger(&mut tx, etab, acteur, role, Action::SanteModuleLire)
            .await?;
        let e = self.etat_module_tx(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(e)
    }

    /// Demander un niveau (SAN-101). N-2 : refusé, le cabinet hébergé HDS n'existe pas (R-S2).
    pub async fn sante_module_demander_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        niveau: &str,
    ) -> Result<EtatModuleSante, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s1_exiger(&mut tx, etab, acteur, role, Action::SanteModuleGerer)
            .await?;
        match niveau {
            "n1" => {}
            "n2" => {
                return Err(refus(
                    RefusMetier::Conflit,
                    "N-2 exige le cabinet hébergé HDS, qui n'existe pas encore",
                ))
            }
            _ => return Err(refus(RefusMetier::Invalide, "niveau inconnu")),
        }
        let (courant, _) = niveau_courant(&mut tx, etab).await?;
        if courant != "n0" {
            return Err(refus(RefusMetier::Conflit, "ce niveau est déjà actif"));
        }
        sqlx::query(
            "INSERT INTO ent_san_niveau (etablissement_id, niveau, demande, demande_le, demande_par, modifie_par)
             VALUES ($1, 'n0', $2, now(), $3, $3)
             ON CONFLICT (etablissement_id) DO UPDATE
               SET demande = EXCLUDED.demande, demande_le = now(), demande_par = EXCLUDED.demande_par,
                   modifie_par = EXCLUDED.modifie_par",
        )
        .bind(etab)
        .bind(niveau)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_niveau(
            &mut tx,
            etab,
            "demande",
            Some("n0"),
            Some("n0"),
            None,
            None,
            Some(acteur),
        )
        .await?;
        let e = self.etat_module_tx(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(e)
    }

    /// Attester l'avis écrit du DPO pour un niveau (SAN-102). Personne par défaut : rôle paramétrable du DPO.
    pub async fn sante_module_attester_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        a: Attester,
    ) -> Result<AttestationVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s1_exiger(&mut tx, etab, acteur, role, Action::SanteModuleAttester)
            .await?;
        if !matches!(a.niveau.as_str(), "n1" | "n2") {
            return Err(refus(RefusMetier::Invalide, "niveau inconnu"));
        }
        if !matches!(a.avis.as_str(), "favorable" | "defavorable") {
            return Err(refus(
                RefusMetier::Invalide,
                "avis inconnu (favorable ou défavorable)",
            ));
        }
        if !texte_ligne(&a.reference, 3, 120) {
            return Err(refus(
                RefusMetier::Invalide,
                "référence de l'avis : 3 à 120 caractères, sur une ligne",
            ));
        }
        let jour = aujourdhui(&mut tx, etab).await?;
        if !regles::avis_date_valide(a.avis_le, jour) {
            return Err(refus(
                RefusMetier::Invalide,
                "un avis du DPO n'est jamais futur et date d'un an au plus",
            ));
        }
        let id = Uuid::new_v4();
        let v: AttestationVue = sqlx::query_as(
            "INSERT INTO ent_san_attestation (id, etablissement_id, niveau, avis, reference, avis_le, document_id,
                                              atteste_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
             RETURNING id, niveau, avis, reference, avis_le, document_id, atteste_le, revoquee_le",
        )
        .bind(id)
        .bind(etab)
        .bind(&a.niveau)
        .bind(&a.avis)
        .bind(a.reference.trim())
        .bind(a.avis_le)
        .bind(a.document_id)
        .bind(acteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let (courant, _) = niveau_courant(&mut tx, etab).await?;
        journaliser_niveau(
            &mut tx,
            etab,
            "attestation",
            Some(&courant),
            Some(&courant),
            Some(id),
            None,
            Some(acteur),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Révoquer une attestation (DPO). Si elle est en vigueur, l'établissement revient en N-0 dans la même transaction.
    pub async fn sante_module_revoquer_attestation_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        attestation_id: Uuid,
        motif: &str,
    ) -> Result<EtatModuleSante, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s1_exiger(&mut tx, etab, acteur, role, Action::SanteModuleAttester)
            .await?;
        if !texte_ligne(motif, 5, 300) {
            return Err(refus(
                RefusMetier::Invalide,
                "motif : 5 à 300 caractères, sur une ligne",
            ));
        }
        let (courant, en_vigueur) = niveau_courant(&mut tx, etab).await?;
        if en_vigueur == Some(attestation_id) {
            self.revenir_n0(
                &mut tx,
                etab,
                &courant,
                acteur,
                "Attestation du DPO révoquée",
            )
            .await?;
        }
        let n = sqlx::query(
            "UPDATE ent_san_attestation SET revoquee_le = now(), revoquee_par = $3, motif_revocation = $4
              WHERE etablissement_id = $1 AND id = $2 AND revoquee_le IS NULL",
        )
        .bind(etab)
        .bind(attestation_id)
        .bind(acteur)
        .bind(motif.trim())
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        journaliser_niveau(
            &mut tx,
            etab,
            "revocation",
            None,
            None,
            Some(attestation_id),
            Some(motif.trim()),
            Some(acteur),
        )
        .await?;
        let e = self.etat_module_tx(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(e)
    }

    async fn revenir_n0(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        courant: &str,
        acteur: Uuid,
        motif: &str,
    ) -> Result<(), EntDbError> {
        sqlx::query(
            "UPDATE ent_san_niveau SET niveau = 'n0', attestation_id = NULL, depuis = now(), modifie_par = $2
              WHERE etablissement_id = $1",
        )
        .bind(etab)
        .bind(acteur)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        journaliser_niveau(
            conn,
            etab,
            "desactivation",
            Some(courant),
            Some("n0"),
            None,
            Some(motif),
            Some(acteur),
        )
        .await
    }

    /// Activer N-1 (SAN-101) : attestation favorable du DPO en vigueur pour N-1 et cercle non vide (un soignant actif
    /// ou un référent PAI en mode sans infirmière). N-2 : refusé (R-S2).
    pub async fn sante_module_activer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        niveau: &str,
    ) -> Result<EtatModuleSante, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s1_exiger(&mut tx, etab, acteur, role, Action::SanteModuleGerer)
            .await?;
        match niveau {
            "n1" => {}
            "n2" => {
                return Err(refus(
                    RefusMetier::Conflit,
                    "N-2 exige le cabinet hébergé HDS, qui n'existe pas encore",
                ))
            }
            _ => return Err(refus(RefusMetier::Invalide, "niveau inconnu")),
        }
        let (courant, _) = niveau_courant(&mut tx, etab).await?;
        if courant == "n1" {
            return Err(refus(RefusMetier::Conflit, "N-1 est déjà actif"));
        }
        let attestation: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_san_attestation
              WHERE etablissement_id = $1 AND niveau = 'n1' AND avis = 'favorable' AND revoquee_le IS NULL
              ORDER BY atteste_le DESC, id LIMIT 1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some(attestation) = attestation else {
            return Err(refus(
                RefusMetier::Conflit,
                "N-1 exige l'avis favorable du DPO, attesté et non révoqué",
            ));
        };
        let jour = aujourdhui(&mut tx, etab).await?;
        if !cercle(&mut tx, etab, jour)
            .await?
            .iter()
            .any(|m| m.actif && m.fonction != "medecin")
        {
            return Err(refus(RefusMetier::Conflit,
                             "le cercle de soins est vide : désigner une infirmière, une remplaçante ou un référent PAI"));
        }
        sqlx::query(
            "INSERT INTO ent_san_niveau (etablissement_id, niveau, attestation_id, modifie_par)
             VALUES ($1, 'n1', $2, $3)
             ON CONFLICT (etablissement_id) DO UPDATE
               SET niveau = 'n1', attestation_id = EXCLUDED.attestation_id, depuis = now(), demande = NULL,
                   demande_le = NULL, demande_par = NULL, modifie_par = EXCLUDED.modifie_par",
        )
        .bind(etab)
        .bind(attestation)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_niveau(
            &mut tx,
            etab,
            "activation",
            Some(&courant),
            Some("n1"),
            Some(attestation),
            None,
            Some(acteur),
        )
        .await?;
        let e = self.etat_module_tx(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(e)
    }

    /// Désactiver (retour en N-0, SAN-104) ; retire aussi une demande en attente. Les données restent, illisibles.
    pub async fn sante_module_desactiver_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        motif: &str,
    ) -> Result<EtatModuleSante, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s1_exiger(&mut tx, etab, acteur, role, Action::SanteModuleGerer)
            .await?;
        if !texte_ligne(motif, 3, 300) {
            return Err(refus(
                RefusMetier::Invalide,
                "motif : 3 à 300 caractères, sur une ligne",
            ));
        }
        let (courant, _) = niveau_courant(&mut tx, etab).await?;
        if courant == "n0" {
            let n = sqlx::query(
                "UPDATE ent_san_niveau SET demande = NULL, demande_le = NULL, demande_par = NULL, modifie_par = $2
                  WHERE etablissement_id = $1 AND demande IS NOT NULL",
            )
            .bind(etab)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
            if n == 0 {
                return Err(refus(
                    RefusMetier::Conflit,
                    "le module est déjà en N-0, sans demande",
                ));
            }
            journaliser_niveau(
                &mut tx,
                etab,
                "demande_retiree",
                Some("n0"),
                Some("n0"),
                None,
                Some(motif.trim()),
                Some(acteur),
            )
            .await?;
        } else {
            self.revenir_n0(&mut tx, etab, &courant, acteur, motif.trim())
                .await?;
        }
        let e = self.etat_module_tx(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(e)
    }

    /// Module actif (N-1 ou plus, attestation en vigueur). Lu par la garde du module (service et couche HTTP).
    pub(crate) async fn sante_niveau_actif(&self, etab: Uuid) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let actif: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_san_niveau n
                              JOIN ent_san_attestation a ON a.etablissement_id = n.etablissement_id
                                                        AND a.id = n.attestation_id
                             WHERE n.etablissement_id = $1 AND n.niveau IN ('n1', 'n2')
                               AND a.avis = 'favorable' AND a.revoquee_le IS NULL)",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(actif)
    }

    /// Labo et semis seulement : pose N-1 avec une attestation fictive, ou revient en N-0 (données fictives, R-S33).
    #[cfg_attr(not(any(test, feature = "labo")), allow(dead_code))]
    pub(crate) async fn sante_niveau_labo(
        &self,
        etab: Uuid,
        actif: bool,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (courant, _) = niveau_courant(&mut tx, etab).await?;
        if actif && courant == "n0" {
            let a = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_san_attestation (id, etablissement_id, niveau, avis, reference, avis_le, atteste_par)
                 VALUES ($1, $2, 'n1', 'favorable', 'Labo : attestation fictive', ent_aujourdhui_etab($2), $2)",
            )
            .bind(a)
            .bind(etab)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            sqlx::query(
                "INSERT INTO ent_san_niveau (etablissement_id, niveau, attestation_id) VALUES ($1, 'n1', $2)
                 ON CONFLICT (etablissement_id) DO UPDATE SET niveau = 'n1', attestation_id = EXCLUDED.attestation_id,
                                                               depuis = now()",
            )
            .bind(etab)
            .bind(a)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            journaliser_niveau(
                &mut tx,
                etab,
                "semis",
                Some("n0"),
                Some("n1"),
                Some(a),
                None,
                None,
            )
            .await?;
        } else if !actif && courant != "n0" {
            // L'attestation fictive du labo ne survit pas au retour en N-0 : révoquée aussitôt.
            let a: Option<Uuid> = sqlx::query_scalar(
                "UPDATE ent_san_niveau n SET niveau = 'n0', attestation_id = NULL, depuis = now()
                   FROM ent_san_niveau avant
                  WHERE n.etablissement_id = $1 AND avant.etablissement_id = n.etablissement_id
                 RETURNING avant.attestation_id",
            )
            .bind(etab)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .flatten();
            sqlx::query(
                "UPDATE ent_san_attestation SET revoquee_le = now(), revoquee_par = $1, motif_revocation = 'Fin du labo'
                  WHERE etablissement_id = $1 AND id = $2 AND revoquee_le IS NULL AND reference = 'Labo : attestation fictive'",
            )
            .bind(etab)
            .bind(a)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            journaliser_niveau(
                &mut tx,
                etab,
                "semis",
                Some(&courant),
                Some("n0"),
                None,
                None,
                None,
            )
            .await?;
        }
        tx.commit().await.map_err(db)
    }

    /// Labo seulement (feature `labo`, données fictives, R-S33) : la direction (`sante.module.gerer`) ouvre N-1 avec une
    /// attestation fictive, ou revient en N-0, pour les recettes HTTP qui éprouvent les routes de santé.
    #[cfg(feature = "labo")]
    pub async fn sante_niveau_labo_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        actif: bool,
    ) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s1_exiger(&mut tx, etab, acteur, role, Action::SanteModuleGerer)
            .await?;
        tx.commit().await.map_err(db)?;
        self.sante_niveau_labo(etab, actif).await?;
        self.module_sante_actif(etab).await
    }

    // ── Cercle de soins (SAN-107, 108, 305, 322) ────────────────────────────────────────────────────────────

    /// Ajouter un membre au cercle : un compte de l'établissement, jamais soi-même, au rôle admis pour la fonction ;
    /// un référent PAI seulement quand aucune infirmière ni remplaçante n'est en fonction (mode sans infirmière).
    pub async fn sante_cercle_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        m: AjoutMembre,
    ) -> Result<MembreCercleVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s1_exiger(&mut tx, etab, acteur, role, Action::SanteCercleGerer)
            .await?;
        if !FONCTIONS_CERCLE.contains(&m.fonction.as_str()) {
            return Err(refus(RefusMetier::Invalide, "fonction inconnue"));
        }
        if m.user_id == acteur {
            return Err(refus(
                RefusMetier::Interdit,
                "on ne s'inscrit pas soi-même dans le cercle de soins",
            ));
        }
        let jour = aujourdhui(&mut tx, etab).await?;
        regles::dates_membre(&m.fonction, m.du, m.au, jour)
            .map_err(|e| refus(RefusMetier::Invalide, e))?;
        let role_membre: Option<String> = sqlx::query_scalar(
            "SELECT role FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2",
        )
        .bind(etab)
        .bind(m.user_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some(role_membre) = role_membre else {
            return Err(introuvable());
        };
        if !regles::role_admis(&m.fonction, Role::parse(&role_membre)) {
            return Err(refus(
                RefusMetier::Invalide,
                "ce compte ne peut pas tenir cette fonction du cercle",
            ));
        }
        let membres = cercle(&mut tx, etab, jour).await?;
        if m.fonction == "referent_pai"
            && membres
                .iter()
                .any(|x| x.actif && matches!(x.fonction.as_str(), "infirmier" | "remplacant"))
        {
            return Err(refus(RefusMetier::Conflit,
                             "un référent PAI se désigne seulement sans infirmière en fonction (mode sans infirmière)"));
        }
        if membres
            .iter()
            .any(|x| x.retire_le.is_none() && x.user_id == m.user_id && x.fonction == m.fonction)
        {
            return Err(refus(
                RefusMetier::Conflit,
                "ce compte tient déjà cette fonction",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_san_cercle_membre (id, etablissement_id, user_id, fonction, du, au, ajoute_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(id)
        .bind(etab)
        .bind(m.user_id)
        .bind(&m.fonction)
        .bind(m.du)
        .bind(m.au)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_niveau(
            &mut tx,
            etab,
            "cercle_ajout",
            None,
            None,
            None,
            Some(&m.fonction),
            Some(acteur),
        )
        .await?;
        let v = cercle(&mut tx, etab, jour)
            .await?
            .into_iter()
            .find(|x| x.id == id)
            .ok_or_else(introuvable)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Retirer un membre du cercle (motif, une fois).
    pub async fn sante_cercle_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        membre_id: Uuid,
        motif: &str,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s1_exiger(&mut tx, etab, acteur, role, Action::SanteCercleGerer)
            .await?;
        if !texte_ligne(motif, 5, 300) {
            return Err(refus(
                RefusMetier::Invalide,
                "motif : 5 à 300 caractères, sur une ligne",
            ));
        }
        let n = sqlx::query(
            "UPDATE ent_san_cercle_membre SET retire_le = now(), retire_par = $3, motif_retrait = $4
              WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL",
        )
        .bind(etab)
        .bind(membre_id)
        .bind(acteur)
        .bind(motif.trim())
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        journaliser_niveau(
            &mut tx,
            etab,
            "cercle_retrait",
            None,
            None,
            None,
            Some(motif.trim()),
            Some(acteur),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        // Le retrait est fait : une alerte en échec ne le défait pas (le passage quotidien la reprend).
        if let Err(e) = self.sante_cercle_alerter(etab).await {
            tracing::warn!(%etab, erreur = crate::passages_quotidiens::classe_erreur(&e), "santé : alerte de cercle vide en échec");
        }
        Ok(())
    }

    /// SAN-305 : module santé ouvert mais plus aucun soignant en fonction (retrait ou fin de fonction) : la direction est
    /// prévenue, au plus une fois par semaine. Aucune donnée de santé dans le message.
    pub async fn sante_cercle_alerter(&self, etab: Uuid) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ouvert: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_san_niveau WHERE etablissement_id = $1 AND niveau <> 'n0')",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !ouvert {
            return Ok(false);
        }
        let jour = aujourdhui(&mut tx, etab).await?;
        let membres = cercle(&mut tx, etab, jour).await?;
        if membres
            .iter()
            .any(|m| m.actif && regles::soignant(&m.fonction) && m.fonction != "medecin")
        {
            return Ok(false);
        }
        let directions: Vec<Uuid> = sqlx::query_scalar(
            "SELECT DISTINCT user_id FROM ent_membership WHERE etablissement_id = $1 AND role = 'direction'
                AND etat = 'ouvert' AND (date_fin IS NULL OR date_fin >= ent_aujourdhui_etab($1))",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let semaine = jour.iso_week();
        crate::notif_modules::notifier_comptes(
            &mut tx,
            &crate::notif_modules::Avis {
                etablissement_id: etab,
                kind: "sante.cercle_vide",
                titre: "Plus aucun soignant en fonction",
                corps: "L'infirmerie n'a plus de soignant en fonction : les alertes santé ne trouvent personne. Mettez à jour le cercle de soins.",
                eleve_id: None,
                objet_id: etab,
                cle: format!("cercle-vide:{etab}:{}-{}", semaine.year(), semaine.week()),
            },
            &directions,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(true)
    }

    // ── Majorité (R-S13) ────────────────────────────────────────────────────────────────────────────────────

    async fn eleve_majeur_du_compte(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Uuid, EntDbError> {
        if Role::parse(role) != Some(Role::Eleve) {
            return Err(EntDbError::Forbidden);
        }
        let eleve: Option<Uuid> = sqlx::query_scalar(
            "SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2",
        )
        .bind(etab)
        .bind(acteur)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        let Some(eleve) = eleve else {
            return Err(EntDbError::Forbidden);
        };
        let majeur: bool =
            sqlx::query_scalar("SELECT ent_internat_eleve_majeur($1, $2, ent_aujourdhui_etab($1))")
                .bind(etab)
                .bind(eleve)
                .fetch_one(&mut *conn)
                .await
                .map_err(db)?;
        if !majeur {
            return Err(refus(
                RefusMetier::Conflit,
                "avant la majorité, l'accès suit l'autorité parentale",
            ));
        }
        Ok(eleve)
    }

    /// Les accès que l'élève majeur a rouverts.
    pub async fn sante_acces_majeur_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<AccesMajeurVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleve = self
            .eleve_majeur_du_compte(&mut tx, etab, acteur, role)
            .await?;
        let v = sqlx::query_as(
            "SELECT id, user_id, ouvert_le, revoque_le FROM ent_san_acces_majeur
              WHERE etablissement_id = $1 AND eleve_id = $2 ORDER BY ouvert_le DESC, id",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Les comptes liés à l'élève majeur (mêmes liens que ceux que l'ouverture accepte).
    pub async fn sante_acces_majeur_comptes_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<CompteLieVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleve = self
            .eleve_majeur_du_compte(&mut tx, etab, acteur, role)
            .await?;
        let v = sqlx::query_as(
            "SELECT DISTINCT l.user_id, u.display_name AS nom
               FROM ent_eleve_lien_famille l
               JOIN ent_user u ON u.id = l.user_id
              WHERE l.etablissement_id = $1 AND l.eleve_id = $2
              ORDER BY nom, l.user_id",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// L'élève majeur rouvre l'accès d'un compte lié (lien actif) à sa santé.
    pub async fn sante_acces_majeur_ouvrir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        user_id: Uuid,
    ) -> Result<AccesMajeurVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleve = self
            .eleve_majeur_du_compte(&mut tx, etab, acteur, role)
            .await?;
        let lie: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve_lien_famille
                             WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3)",
        )
        .bind(etab)
        .bind(eleve)
        .bind(user_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !lie {
            return Err(introuvable());
        }
        let v: Option<AccesMajeurVue> = sqlx::query_as(
            "INSERT INTO ent_san_acces_majeur (id, etablissement_id, eleve_id, user_id, ouvert_par)
             VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (etablissement_id, eleve_id, user_id) WHERE revoque_le IS NULL DO NOTHING
             RETURNING id, user_id, ouvert_le, revoque_le",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(eleve)
        .bind(user_id)
        .bind(acteur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some(v) = v else {
            return Err(refus(RefusMetier::Conflit, "cet accès est déjà ouvert"));
        };
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// L'élève majeur révoque un accès qu'il avait rouvert.
    pub async fn sante_acces_majeur_revoquer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        acces_id: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleve = self
            .eleve_majeur_du_compte(&mut tx, etab, acteur, role)
            .await?;
        let n = sqlx::query(
            "UPDATE ent_san_acces_majeur SET revoque_le = now(), revoque_par = $4
              WHERE etablissement_id = $1 AND eleve_id = $2 AND id = $3 AND revoque_le IS NULL",
        )
        .bind(etab)
        .bind(eleve)
        .bind(acces_id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)
    }

    // ── Dossier d'avis du DPO (SAN-324) ─────────────────────────────────────────────────────────────────────

    /// Ce que le DPO lit pour rendre son avis : niveau et attestations, cercle, ce que N-1 contient et ne contient
    /// jamais, matrice des droits santé par profil, données de santé indirectes des autres socles, hébergement.
    pub async fn sante_dossier_dpo_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<DossierAvisDpo, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s1_exiger(&mut tx, etab, acteur, role, Action::SanteModuleLire)
            .await?;
        let etat = self.etat_module_tx(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        self.tracer_acces_sante(etab, acteur, role, None, "dossier_dpo")
            .await?;
        Ok(DossierAvisDpo {
            etat,
            donnees_n1: vec![
                "consignes fonctionnelles codées et datées", "fiche d'urgence (contacts, consignes, trousse, 15 et 112)",
                "protocoles génériques de l'établissement", "trousses (lieu, péremption)",
                "mouvements à l'infirmerie (arrivée, sortie, issue ; sans motif ni soin)",
                "renvoi au domicile et remise sécurisée", "registre des PAI sans contenu médical",
                "inaptitudes à l'EPS en incapacités fonctionnelles", "statut vaccinal d'admission",
                "pièces déposées sous pli, non ouvrables en N-1",
            ],
            jamais_en_n1: vec![
                "soins, motifs, diagnostics", "traitements et ordonnances lisibles", "texte libre médical",
                "contenu du PAI", "comptes rendus",
            ],
            matrice: matrice_sante(),
            donnees_indirectes: vec![
                "motif d'absence « maladie » et certificats d'absence (socle 12)",
                "dispositifs, aménagements, AESH (socle 35)", "statut « dispensé » en évaluation (socle 21)",
                "régimes de la restauration (socle 40)",
            ],
            hebergement: "N-2 indisponible : le cabinet hébergé HDS (base séparée, clés propres) n'existe pas encore.",
            garanties: vec![
                "aucun profil hors du cercle de soins ne lit la santé (ni direction, ni administrateur)",
                "chaque lecture de santé est tracée avant d'être servie (journal des accès, sans contenu)",
                "journal des accès lu par l'infirmerie du cercle et le DPO, jamais par le journal d'audit général",
                "famille : autorité parentale, aucune interdiction en cours ; à la majorité, accès rouvert par l'élève",
                "niveau actif seulement avec l'avis favorable du DPO attesté ; révocation : retour en N-0",
            ],
        })
    }
}

/// Matrice des droits santé du modèle par défaut (dossier d'avis du DPO).
pub fn matrice_sante() -> Vec<DroitParRole> {
    let roles = [
        Role::Admin,
        Role::Direction,
        Role::Administratif,
        Role::Cpe,
        Role::Prof,
        Role::Infirmerie,
        Role::Psy,
        Role::Accueil,
        Role::Personnel,
        Role::Compta,
    ];
    roles
        .iter()
        .map(|r| {
            let mut droits: Vec<&'static str> = modele_par_defaut(*r)
                .into_iter()
                // Toutes portées (lot S2a : le professeur envoie les élèves de ses classes).
                .filter(|(a, _)| {
                    let c = a.code();
                    c.starts_with("sante.")
                        || c.starts_with("psy.")
                        || c == "contraintes.lire"
                        || c == "documents.lire_sante"
                })
                .map(|(a, _)| a.code())
                .collect();
            droits.sort_unstable();
            droits.dedup();
            DroitParRole {
                role: r.as_str(),
                droits,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::regles::*;
    use super::*;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    #[test]
    fn regles_du_cercle_et_des_avis() {
        let jour = d(2026, 11, 30);
        assert!(avis_date_valide(jour, jour));
        assert!(!avis_date_valide(d(2026, 12, 1), jour), "jamais futur");
        assert!(!avis_date_valide(d(2025, 11, 29), jour), "un an au plus");
        assert!(dates_membre("infirmier", jour, None, jour).is_ok());
        assert!(
            dates_membre("infirmier", d(2026, 11, 29), None, jour).is_err(),
            "pas de désignation rétroactive"
        );
        assert!(
            dates_membre("remplacant", jour, None, jour).is_err(),
            "une remplaçante a une fin"
        );
        assert!(
            dates_membre("remplacant", jour, Some(d(2028, 1, 1)), jour).is_err(),
            "un an au plus"
        );
        assert!(dates_membre("remplacant", jour, Some(d(2027, 2, 1)), jour).is_ok());
        assert!(
            dates_membre("medecin", jour, Some(d(2026, 11, 1)), jour).is_err(),
            "fin avant le début"
        );
        assert!(membre_actif(jour, None, false, jour));
        assert!(!membre_actif(jour, None, true, jour));
        assert!(!membre_actif(d(2026, 12, 1), None, false, jour));
        assert!(!membre_actif(
            d(2026, 11, 1),
            Some(d(2026, 11, 29)),
            false,
            jour
        ));
        assert!(role_admis("infirmier", Some(Role::Infirmerie)));
        assert!(!role_admis("infirmier", Some(Role::Direction)));
        assert!(role_admis("medecin", Some(Role::Personnel)));
        assert!(role_admis("referent_pai", Some(Role::Cpe)));
        assert!(!role_admis("referent_pai", Some(Role::Parent)));
        assert!(
            !role_admis("referent_pai", Some(Role::Infirmerie)),
            "le référent PAI est non soignant"
        );
        assert!(!role_admis("inconnue", Some(Role::Infirmerie)));
    }

    #[test]
    fn matrice_sans_contenu_hors_du_cercle() {
        let m = matrice_sante();
        let de = |r: &str| m.iter().find(|x| x.role == r).unwrap().droits.clone();
        for r in ["admin", "direction", "administratif", "compta", "prof"] {
            assert!(
                !de(r)
                    .iter()
                    .any(|c| matches!(*c, "sante.lire" | "sante.saisir" | "documents.lire_sante")),
                "{r} : {:?}",
                de(r)
            );
        }
        assert!(de("direction").contains(&"sante.module.gerer"));
        assert!(
            !de("direction").contains(&"sante.module.attester"),
            "personne n'atteste par défaut"
        );
        assert!(!de("direction").contains(&"sante.journal.lire"));
        assert!(de("infirmerie").contains(&"sante.journal.lire"));
        assert!(m
            .iter()
            .all(|x| !x.droits.contains(&"sante.module.attester")));
        assert_eq!(CATEGORIES_ACCES.len(), 24);
    }

    /// R-S32 : un seul service santé. Aucun module hors de ceux du service n'écrit dans une table de santé ; un
    /// nouveau chemin (route Leptos, mobile, IA, labo) passe par les mêmes commandes. Les tests sont exclus.
    #[test]
    fn un_seul_service_ecrit_la_sante() {
        const PERMIS: [&str; 15] = [
            "ent-db/src/sante_accidents.rs",
            "ent-db/src/infirmerie_repo.rs",
            "ent-db/src/sante_acc.rs",
            "ent-db/src/sante_s1.rs",
            "ent-db/src/sante_s2.rs",
            "ent-db/src/sante_s2b.rs",
            "ent-db/src/sante_s2c.rs",
            "ent-db/src/sante_s3.rs",
            "ent-db/src/sante_s3/renouvellement.rs",
            "ent-db/src/sante_s3/inaptitudes.rs",
            "ent-db/src/sante_s7.rs",
            "ent-db/src/sante_s8.rs",
            "ent-db/src/sante_s6.rs",
            "ent-db/src/sante_s10.rs",
            "ent-db/src/sante_s9.rs",
        ];
        const TABLES: [&str; 6] = [
            "ent_san_",
            "ent_pai_",
            "ent_fiche_sante",
            "ent_infirmerie_passage",
            "ent_sante_",
            "ent_contrainte_publiee",
        ];
        let racine = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut fichiers = Vec::new();
        let mut pile = vec![racine.clone()];
        while let Some(dir) = pile.pop() {
            for e in std::fs::read_dir(&dir).unwrap().flatten() {
                let p = e.path();
                let nom = p.file_name().unwrap().to_string_lossy().to_string();
                if p.is_dir() {
                    if !matches!(nom.as_str(), "target" | "tests" | "node_modules" | "apps") {
                        pile.push(p);
                    }
                } else if nom.ends_with(".rs") && !nom.starts_with("tests_") {
                    fichiers.push(p);
                }
            }
        }
        assert!(fichiers.len() > 100, "parcours des sources");
        let mut fautes = Vec::new();
        for f in fichiers {
            let rel = f
                .strip_prefix(&racine)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            let rel = rel.trim_start_matches("crates/").to_string();
            if PERMIS.contains(&rel.as_str()) {
                continue;
            }
            let texte = std::fs::read_to_string(&f).unwrap_or_default();
            let mots: Vec<&str> = texte
                .split(|c: char| c.is_whitespace() || c == '"' || c == '(')
                .filter(|m| !m.is_empty())
                .collect();
            for w in mots.windows(3) {
                let (verbe, cible) = match (w[0], w[1]) {
                    ("INSERT", "INTO") | ("DELETE", "FROM") => ("écrit", w[2]),
                    ("UPDATE", t) => ("écrit", t),
                    _ => continue,
                };
                let cible = cible.trim_start_matches("public.");
                // `ent_pai` seul (le PAI) ; `ent_paie_*` est la paie, pas la santé.
                if cible == "ent_pai" || TABLES.iter().any(|t| cible.starts_with(t)) {
                    fautes.push(format!("{rel} {verbe} {cible}"));
                }
            }
        }
        assert!(
            fautes.is_empty(),
            "écritures santé hors du service (R-S32) : {fautes:?}"
        );
    }
}
