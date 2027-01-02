//! Socle 30 (assistant IA), lot CH2 : journal de l'IA (migration 2601), en ajout seul et **sans contenu**.
//!
//! - **Aucun champ de texte libre** : `EntreeJournal` ne porte que des codes, des compteurs et des identifiants. Le texte d'une question ou
//!   d'une réponse n'y entre jamais (R-CH14, E14) ; le type l'interdit.
//! - **Même transaction que le fait** : `ia_journal_ecrire` prend la connexion de la transaction du fait métier (jamais après). Si le fait
//!   échoue, la ligne de journal s'annule avec lui.
//! - **Lecture** : `ia.journal.lire` (administration, direction) ; pagination, filtres par personne, tâche et période. Le contenu n'existe pas.
//! - **Purge** du détail nominatif (cible des capacités) : la procédure SQL `ent_ia_journal_purger_cibles`, jamais un `UPDATE` applicatif.

use crate::internat_nuit::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Utc};
use ent_auth::Action;
use ent_ia::{Profil, Sensibilite};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

/// Décision enregistrée pour une demande (liste fermée, identique au `CHECK` de la base).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecisionJournal {
    Autorise,
    RefuseDroit,
    RefusePortee,
    RefuseSensibilite,
    HorsIa,
    Coupe,
    Partielle,
    Indisponible,
    Erreur,
}

impl DecisionJournal {
    pub const fn code(self) -> &'static str {
        match self {
            Self::Autorise => "autorise",
            Self::RefuseDroit => "refuse_droit",
            Self::RefusePortee => "refuse_portee",
            Self::RefuseSensibilite => "refuse_sensibilite",
            Self::HorsIa => "hors_ia",
            Self::Coupe => "coupe",
            Self::Partielle => "partielle",
            Self::Indisponible => "indisponible",
            Self::Erreur => "erreur",
        }
    }
}

/// Alerte levée pendant la demande (liste fermée).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlerteIa {
    InjectionSuspectee,
    SortieRejetee,
    BudgetDepasse,
    FournisseurIndisponible,
    JetonInconnu,
    PorteeRefusee,
}

impl AlerteIa {
    pub const fn code(self) -> &'static str {
        match self {
            Self::InjectionSuspectee => "injection_suspectee",
            Self::SortieRejetee => "sortie_rejetee",
            Self::BudgetDepasse => "budget_depasse",
            Self::FournisseurIndisponible => "fournisseur_indisponible",
            Self::JetonInconnu => "jeton_inconnu",
            Self::PorteeRefusee => "portee_refusee",
        }
    }
}

/// Une capacité appelée pendant la demande. La cible nominative est purgée après la durée de l'établissement.
#[derive(Debug, Clone)]
pub struct CapaciteJournal {
    pub capacite_id: &'static str,
    pub decision: DecisionJournal,
    pub nb_resultats: u32,
    pub cible: Option<(&'static str, Uuid)>,
}

/// Ce qu'on écrit au journal. **Aucun texte libre** : des codes, des compteurs, des identifiants.
#[derive(Debug, Clone)]
pub struct EntreeJournal {
    pub user_id: Uuid,
    pub profil: Profil,
    pub tache_code: &'static str,
    pub decision: DecisionJournal,
    pub avec_modele: bool,
    pub fournisseur_code: Option<&'static str>,
    pub jetons_entree: u32,
    pub jetons_sortie: u32,
    pub duree_ms: u32,
    pub incident_code: Option<&'static str>,
    pub brouillon_id: Option<Uuid>,
    pub capacites: Vec<CapaciteJournal>,
    /// Classes de données lues et nombre d'éléments. C3 et C4 ne s'écrivent pas (la base les refuse aussi).
    pub donnees: Vec<(Sensibilite, u32)>,
    pub alertes: Vec<AlerteIa>,
}

impl EntreeJournal {
    /// Entrée minimale : une décision sans capacité ni donnée.
    pub fn simple(
        user_id: Uuid,
        profil: Profil,
        tache_code: &'static str,
        decision: DecisionJournal,
    ) -> Self {
        Self {
            user_id,
            profil,
            tache_code,
            decision,
            avec_modele: false,
            fournisseur_code: None,
            jetons_entree: 0,
            jetons_sortie: 0,
            duree_ms: 0,
            incident_code: None,
            brouillon_id: None,
            capacites: Vec::new(),
            donnees: Vec::new(),
            alertes: Vec::new(),
        }
    }

    /// Reporte la mesure annoncée par le fournisseur (jetons, durée).
    pub fn appliquer_mesure(&mut self, m: &crate::ia_repo::MesureIa) {
        let n = |v: Option<i32>| v.and_then(|v| u32::try_from(v).ok()).unwrap_or(0);
        self.jetons_entree = n(m.jetons_entree);
        self.jetons_sortie = n(m.jetons_sortie);
        self.duree_ms = n(m.duree_ms);
    }
}

fn borne(n: u32) -> i32 {
    i32::try_from(n).unwrap_or(i32::MAX)
}

/// Écrit une demande et ses lignes filles **dans la transaction de l'appelant** (celle du fait métier). Rend l'identifiant de la ligne.
pub async fn ia_journal_ecrire(
    conn: &mut PgConnection,
    etab: Uuid,
    e: &EntreeJournal,
) -> Result<Uuid, EntDbError> {
    if e.capacites.len() > 20 {
        return Err(EntDbError::SaisieInvalide(
            "trop de capacités au journal de l'IA",
        ));
    }
    if e.donnees.iter().any(|(s, _)| *s > Sensibilite::C2) {
        return Err(EntDbError::SaisieInvalide(
            "classe de données interdite au journal de l'IA",
        ));
    }
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_ia_journal (id, etablissement_id, user_id, profil, tache_code, decision, avec_modele, fournisseur_code,
                                     jetons_entree, jetons_sortie, duree_ms, incident_code, brouillon_id)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13)",
    )
    .bind(id)
    .bind(etab)
    .bind(e.user_id)
    .bind(e.profil.code())
    .bind(e.tache_code)
    .bind(e.decision.code())
    .bind(e.avec_modele)
    .bind(e.fournisseur_code)
    .bind(borne(e.jetons_entree))
    .bind(borne(e.jetons_sortie))
    .bind(borne(e.duree_ms))
    .bind(e.incident_code)
    .bind(e.brouillon_id)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    for (i, c) in e.capacites.iter().enumerate() {
        sqlx::query(
            "INSERT INTO ent_ia_journal_capacite (etablissement_id, journal_id, rang, capacite_id, decision, nb_resultats, cible_type, cible_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(etab)
        .bind(id)
        .bind((i + 1) as i16)
        .bind(c.capacite_id)
        .bind(c.decision.code())
        .bind(borne(c.nb_resultats))
        .bind(c.cible.map(|(t, _)| t))
        .bind(c.cible.map(|(_, u)| u))
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    for (s, n) in &e.donnees {
        sqlx::query(
            "INSERT INTO ent_ia_journal_donnee (etablissement_id, journal_id, classe_sensibilite, nb_elements) VALUES ($1,$2,$3,$4)
             ON CONFLICT (etablissement_id, journal_id, classe_sensibilite) DO NOTHING",
        )
        .bind(etab)
        .bind(id)
        .bind(s.code())
        .bind(borne(*n))
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    for a in &e.alertes {
        sqlx::query(
            "INSERT INTO ent_ia_journal_alerte (etablissement_id, journal_id, code) VALUES ($1,$2,$3)
             ON CONFLICT (etablissement_id, journal_id, code) DO NOTHING",
        )
        .bind(etab)
        .bind(id)
        .bind(a.code())
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    Ok(id)
}

/// Filtres de lecture du journal.
#[derive(Debug, Clone, Default)]
pub struct FiltreJournal {
    pub user_id: Option<Uuid>,
    pub tache_code: Option<String>,
    pub du: Option<DateTime<Utc>>,
    pub au: Option<DateTime<Utc>>,
    /// Seulement les demandes refusées.
    pub refus_seuls: bool,
    /// Seulement les demandes qui ont levé une alerte.
    pub alertes_seules: bool,
}

/// Ligne de journal rendue à la direction : jamais de contenu, il n'y en a pas.
#[derive(Debug, Clone)]
pub struct LigneJournalIa {
    pub id: Uuid,
    pub user_id: Uuid,
    pub profil: String,
    pub tache_code: String,
    pub decision: String,
    pub avec_modele: bool,
    pub fournisseur_code: Option<String>,
    pub jetons_entree: i32,
    pub jetons_sortie: i32,
    pub duree_ms: i32,
    pub incident_code: Option<String>,
    pub brouillon_id: Option<Uuid>,
    pub nb_capacites: i64,
    pub alertes: Vec<String>,
    pub created_at: DateTime<Utc>,
}

/// Plafond d'une page (pagination obligatoire).
pub const JOURNAL_PAGE_MAX: i64 = 200;

impl PgEnt {
    /// Lit le journal de l'IA (`ia.journal.lire`) ; plus récent d'abord ; `limite` borné à [`JOURNAL_PAGE_MAX`].
    pub async fn ia_journal_lister(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        filtre: &FiltreJournal,
        limite: i64,
        decalage: i64,
    ) -> Result<Vec<LigneJournalIa>, EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::IaJournalLire)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let limite = limite.clamp(1, JOURNAL_PAGE_MAX);
        let decalage = decalage.max(0);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes = sqlx::query(
            "SELECT j.id, j.user_id, j.profil, j.tache_code, j.decision, j.avec_modele, j.fournisseur_code, j.jetons_entree,
                    j.jetons_sortie, j.duree_ms, j.incident_code, j.brouillon_id, j.created_at,
                    (SELECT count(*) FROM ent_ia_journal_capacite c WHERE c.etablissement_id = j.etablissement_id AND c.journal_id = j.id) AS nb_capacites,
                    COALESCE((SELECT string_agg(a.code, ',' ORDER BY a.code) FROM ent_ia_journal_alerte a
                               WHERE a.etablissement_id = j.etablissement_id AND a.journal_id = j.id), '') AS alertes
               FROM ent_ia_journal j
              WHERE j.etablissement_id = $1
                AND ($2::uuid IS NULL OR j.user_id = $2)
                AND ($3::text IS NULL OR j.tache_code = $3)
                AND ($4::timestamptz IS NULL OR j.created_at >= $4)
                AND ($5::timestamptz IS NULL OR j.created_at < $5)
                AND (NOT $8 OR j.decision LIKE 'refuse%')
                AND (NOT $9 OR EXISTS (SELECT 1 FROM ent_ia_journal_alerte a
                                        WHERE a.etablissement_id = j.etablissement_id AND a.journal_id = j.id))
              ORDER BY j.created_at DESC, j.id DESC
              LIMIT $6 OFFSET $7",
        )
        .bind(etab)
        .bind(filtre.user_id)
        .bind(filtre.tache_code.as_deref())
        .bind(filtre.du)
        .bind(filtre.au)
        .bind(limite)
        .bind(decalage)
        .bind(filtre.refus_seuls)
        .bind(filtre.alertes_seules)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(lignes
            .iter()
            .map(|r| {
                let alertes: String = r.get("alertes");
                LigneJournalIa {
                    id: r.get("id"),
                    user_id: r.get("user_id"),
                    profil: r.get("profil"),
                    tache_code: r.get("tache_code"),
                    decision: r.get("decision"),
                    avec_modele: r.get("avec_modele"),
                    fournisseur_code: r.get("fournisseur_code"),
                    jetons_entree: r.get("jetons_entree"),
                    jetons_sortie: r.get("jetons_sortie"),
                    duree_ms: r.get("duree_ms"),
                    incident_code: r.get("incident_code"),
                    brouillon_id: r.get("brouillon_id"),
                    nb_capacites: r.get("nb_capacites"),
                    alertes: alertes
                        .split(',')
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                        .collect(),
                    created_at: r.get("created_at"),
                }
            })
            .collect())
    }

    /// AST-281 : dépersonnalise le détail nominatif de plus d'un an, dans tous les établissements.
    pub async fn ia_journal_purger_tous(&self) -> Result<u64, EntDbError> {
        let etabs = crate::tenant_tx::etablissements_systeme(
            self.pool(),
            crate::tenant_tx::ContexteSysteme::JobPlanifie("ia_journal_purge"),
        )
        .await
        .map_err(db)?;
        let avant = Utc::now() - chrono::Duration::days(365);
        let mut n = 0;
        for etab in etabs {
            n += self.ia_journal_purger_cibles(etab, avant).await?;
        }
        Ok(n)
    }

    /// Purge le détail nominatif des capacités plus anciennes que `avant` (procédure dédiée). Rend le nombre de lignes dépersonnalisées.
    /// Réservé au système (planificateur) : aucune route ne l'appelle pour une personne.
    pub async fn ia_journal_purger_cibles(
        &self,
        etab: Uuid,
        avant: DateTime<Utc>,
    ) -> Result<u64, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n: i64 = sqlx::query_scalar("SELECT ent_ia_journal_purger_cibles($1, $2)")
            .bind(etab)
            .bind(avant)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(n as u64)
    }
}
