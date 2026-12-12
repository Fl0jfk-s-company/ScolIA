//! Socle 30 (assistant IA), lot CH2 : journal de l'IA (migration 2601), **ajout seul et sans contenu**.
//!
//! [`ecrire_journal`] s'appelle dans la **même transaction** que le fait qu'il décrit (jamais après). [`EntreeJournalIa`] n'a aucun champ de
//! texte libre : le type interdit d'y mettre une question ou une réponse (R-CH14). La lecture demande `ia.journal.lire`.

use crate::internat_nuit::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use ent_auth::Action;
use ent_ia::Profil;
use sqlx::PgConnection;
use uuid::Uuid;

/// Décision enregistrée (liste fermée, `CHECK` en base).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecisionJournal {
    Repondu,
    Indisponible,
    Refuse,
    Partiel,
}

impl DecisionJournal {
    pub fn code(self) -> &'static str {
        match self {
            Self::Repondu => "repondu",
            Self::Indisponible => "indisponible",
            Self::Refuse => "refuse",
            Self::Partiel => "partiel",
        }
    }
}

/// Une capacité appelée par la demande (identifiant du registre, nombre de lignes lues, refusée ou non).
#[derive(Debug, Clone)]
pub struct CapaciteJournal {
    pub capacite_id: &'static str,
    pub nb_lignes: i32,
    pub refusee: bool,
}

/// Une entrée de journal : **aucun champ de contenu**.
#[derive(Debug, Clone)]
pub struct EntreeJournalIa {
    pub acteur: Uuid,
    pub profil: Profil,
    pub tache_code: &'static str,
    pub avec_modele: bool,
    pub decision: DecisionJournal,
    pub fournisseur_code: Option<&'static str>,
    pub jetons_entree: Option<i32>,
    pub jetons_sortie: Option<i32>,
    pub duree_ms: Option<i32>,
    pub capacites: Vec<CapaciteJournal>,
    /// Classes de données vues (`C0`, `C1`, `C2`) avec le nombre d'éléments ; C3 et C4 sont refusées par la base.
    pub donnees: Vec<(&'static str, i32)>,
}

/// Ligne lue par l'administration et la direction.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct LigneJournalIa {
    pub id: Uuid,
    pub acteur_user_id: Uuid,
    pub profil: String,
    pub tache_code: String,
    pub mode: String,
    pub decision: String,
    pub fournisseur_code: Option<String>,
    pub jetons_entree: Option<i32>,
    pub jetons_sortie: Option<i32>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

/// Écrit l'entrée et ses lignes filles dans la transaction de l'appelant.
pub async fn ecrire_journal(
    conn: &mut PgConnection,
    etab: Uuid,
    e: &EntreeJournalIa,
) -> Result<Uuid, EntDbError> {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_ia_journal (id, etablissement_id, acteur_user_id, profil, tache_code, mode, decision, fournisseur_code, \
         jetons_entree, jetons_sortie, duree_ms) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)",
    )
    .bind(id)
    .bind(etab)
    .bind(e.acteur)
    .bind(e.profil.code())
    .bind(e.tache_code)
    .bind(if e.avec_modele { "avec_modele" } else { "sans_modele" })
    .bind(e.decision.code())
    .bind(e.fournisseur_code)
    .bind(e.jetons_entree)
    .bind(e.jetons_sortie)
    .bind(e.duree_ms)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    for c in &e.capacites {
        sqlx::query(
            "INSERT INTO ent_ia_journal_capacite (id, etablissement_id, journal_id, capacite_id, nb_lignes, refusee) VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(c.capacite_id)
        .bind(c.nb_lignes)
        .bind(c.refusee)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    for (classe, n) in &e.donnees {
        sqlx::query(
            "INSERT INTO ent_ia_journal_donnee (id, etablissement_id, journal_id, classe_sensibilite, nb_elements) VALUES ($1,$2,$3,$4,$5)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(*classe)
        .bind(*n)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    Ok(id)
}

impl PgEnt {
    /// Journal de l'IA de l'établissement, du plus récent au plus ancien (`ia.journal.lire`). `limite` borné à 200.
    pub async fn ia_journal_lister(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        limite: i64,
        avant: Option<chrono::DateTime<chrono::Utc>>,
    ) -> Result<Vec<LigneJournalIa>, EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::IaJournalLire)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<LigneJournalIa> = sqlx::query_as(
            "SELECT id, acteur_user_id, profil, tache_code, mode, decision, fournisseur_code, jetons_entree, jetons_sortie, created_at \
             FROM ent_ia_journal WHERE etablissement_id = $1 AND ($2::timestamptz IS NULL OR created_at < $2) \
             ORDER BY created_at DESC, id DESC LIMIT $3",
        )
        .bind(etab)
        .bind(avant)
        .bind(limite.clamp(1, 200))
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }
}
