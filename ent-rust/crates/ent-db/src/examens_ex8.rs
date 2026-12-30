//! Socle 38 examens, lot EX8 (allégé) : copies, répartition aux correcteurs, anonymat (`38_EXAMENS.md` §11.3 ; EXA-234, 251, 253,
//! 255, 257). Migration 2767.
//!
//! - **Ouverture des copies** : une copie par candidat qui a rendu la sienne à l'émargement (EX6) ; numéro d'anonymat à six chiffres
//!   tiré au hasard si l'épreuve est anonyme. **Comptage par salle** : copies rendues contre présents.
//! - **Répartition** équilibrée aux correcteurs désignés (personnel seulement), en tenant compte de leur charge déjà acceptée ;
//!   réaffectation tant que la copie n'est pas corrigée.
//! - **Correcteur** : il ne voit que ses copies, par numéro d'anonymat ; **jamais l'identité** tant que l'anonymat n'est pas levé.
//!   Il déclare « corrigée ».
//! - **Levée de l'anonymat** (gestion, une fois) : seulement quand toutes les copies non perdues sont corrigées (garde SQL) ; avant,
//!   même la gestion ne voit pas la correspondance. **Copie perdue** : définitif, tracé.
//! - **Aucune note** : les notes se saisissent au socle 21 (« aucune note hors 21 »), rien n'est stocké ici.
//!
//! Choix par défaut (D-069) : la création de l'évaluation commune au 21, l'exclusion « ne pas corriger ses propres élèves », la
//! double correction, les statistiques, l'harmonisation et la simulation du DNB sont des lots suivants.

use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::examens_ex1::exa_evenement;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const COPIES_REPARTIES: &str = "examens.copies_reparties";
    pub const ANONYMAT_LEVE: &str = "examens.anonymat_leve";
    pub const COPIE_PERDUE: &str = "examens.copie_perdue";
}

#[derive(Debug, Clone, Serialize)]
pub struct ComptageSalle {
    pub salle_epreuve_id: Uuid,
    pub presents: i64,
    pub copies: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct CopieVue {
    pub id: Uuid,
    pub numero_anonyme: Option<String>,
    /// Absent tant que l'anonymat n'est pas levé.
    pub eleve_id: Option<Uuid>,
    pub etat: String,
    pub correcteur_id: Option<Uuid>,
    pub corrigee_le: Option<DateTime<Utc>>,
}

/// Une épreuve où le correcteur a des copies.
#[derive(Debug, Clone, Serialize)]
pub struct MesCopiesEpreuve {
    pub epreuve_id: Uuid,
    pub libelle: String,
    pub a_corriger: i64,
    pub corrigees: i64,
}

fn erreur_garde(e: sqlx::Error) -> EntDbError {
    if let sqlx::Error::Database(d) = &e {
        if d.code().as_deref() == Some("23514") {
            return refus(
                RefusMetier::Conflit,
                "Opération impossible dans l'état actuel de la copie ou de l'épreuve.",
            );
        }
        if d.is_unique_violation() {
            return refus(
                RefusMetier::Conflit,
                "Cette copie ou cette levée existe déjà.",
            );
        }
        if d.is_foreign_key_violation() {
            return introuvable();
        }
    }
    db(e)
}

/// (anonymat de l'épreuve, anonymat levé) ; épreuve inconnue : introuvable.
async fn epreuve_anonymat(
    conn: &mut PgConnection,
    etab: Uuid,
    epreuve: Uuid,
) -> Result<(bool, bool), EntDbError> {
    let r: Option<(bool, bool)> = sqlx::query_as(
        "SELECT e.anonymat, EXISTS (SELECT 1 FROM ent_exa_anonymat_levee l WHERE l.etablissement_id = e.etablissement_id AND l.epreuve_id = e.id)
           FROM ent_exa_epreuve e WHERE e.etablissement_id = $1 AND e.id = $2")
        .bind(etab).bind(epreuve).fetch_optional(conn).await.map_err(db)?;
    r.ok_or_else(introuvable)
}

async fn est_personnel(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
) -> Result<bool, EntDbError> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2 AND role NOT IN ('parent', 'eleve'))")
        .bind(etab).bind(user).fetch_one(conn).await.map_err(db)
}

type LigneCopie = (
    Uuid,
    Option<String>,
    Uuid,
    String,
    Option<Uuid>,
    Option<DateTime<Utc>>,
);

fn vue(l: Vec<LigneCopie>, identite: bool) -> Vec<CopieVue> {
    l.into_iter()
        .map(
            |(id, numero_anonyme, eleve, etat, correcteur_id, corrigee_le)| CopieVue {
                id,
                numero_anonyme,
                eleve_id: identite.then_some(eleve),
                etat,
                correcteur_id,
                corrigee_le,
            },
        )
        .collect()
}

const COPIES_SQL: &str = "SELECT k.id, k.numero_anonyme, c.eleve_id, k.etat, k.correcteur_id, k.corrigee_le
       FROM ent_exa_copie k JOIN ent_exa_candidat c ON c.etablissement_id = k.etablissement_id AND c.id = k.candidat_id
      WHERE k.etablissement_id = $1 AND k.epreuve_id = $2";

/// Vrai quand le règlement d'examen interdit cette copie à ce correcteur : il enseigne aujourd'hui à l'élève,
/// dans la matière de l'épreuve si elle en a une.
async fn correcteur_interdit(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    copie: Uuid,
    correcteur: Uuid,
) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "SELECT NOT COALESCE((SELECT correction_propres_eleves FROM ent_exa_regle WHERE etablissement_id = $1), true)
            AND EXISTS (SELECT 1 FROM ent_exa_copie k
                  JOIN ent_exa_candidat c ON c.etablissement_id = k.etablissement_id AND c.id = k.candidat_id
                  JOIN ent_exa_epreuve ep ON ep.etablissement_id = k.etablissement_id AND ep.id = k.epreuve_id
                  JOIN ent_service_enseignement s ON s.etablissement_id = k.etablissement_id AND s.prof_user_id = $3
                       AND s.etat IN ('prevu', 'ouvert') AND (ep.matiere_id IS NULL OR s.matiere_id = ep.matiere_id)
                  CROSS JOIN LATERAL ent_public_cours_jour(s.etablissement_id, ent_aujourdhui_etab($1), s.cours_id) p
                 WHERE k.etablissement_id = $1 AND k.id = $2 AND p.eleve_id = c.eleve_id)")
        .bind(etab).bind(copie).bind(correcteur)
        .fetch_one(conn).await.map_err(db)
}

impl PgEnt {
    /// Ouvre les copies des candidats qui ont rendu la leur (idempotent) ; rend le nombre de copies créées.
    pub async fn examens_copies_ouvrir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
    ) -> Result<i64, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("SELECT 1 FROM ent_exa_epreuve WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE").bind(etab).bind(epreuve).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        let (anonyme, _) = epreuve_anonymat(&mut tx, etab, epreuve).await?;
        let candidats: Vec<Uuid> = sqlx::query_scalar(
            "SELECT c.id FROM ent_exa_candidat c JOIN ent_exa_emargement m ON m.etablissement_id = c.etablissement_id AND m.candidat_id = c.id
              WHERE c.etablissement_id = $1 AND c.epreuve_id = $2 AND c.retire_le IS NULL AND c.statut = 'inscrit' AND m.copie_rendue
                AND NOT EXISTS (SELECT 1 FROM ent_exa_copie k WHERE k.etablissement_id = c.etablissement_id AND k.candidat_id = c.id)
              ORDER BY c.id")
            .bind(etab).bind(epreuve).fetch_all(&mut *tx).await.map_err(db)?;
        let mut pris: Vec<String> = sqlx::query_scalar("SELECT numero_anonyme FROM ent_exa_copie WHERE etablissement_id = $1 AND epreuve_id = $2 AND numero_anonyme IS NOT NULL")
            .bind(etab).bind(epreuve).fetch_all(&mut *tx).await.map_err(db)?;
        for c in &candidats {
            let numero = if anonyme {
                let mut n;
                loop {
                    n = format!(
                        "{:06}",
                        100_000 + (Uuid::new_v4().as_u128() % 900_000) as u32
                    );
                    if !pris.contains(&n) {
                        break;
                    }
                }
                pris.push(n.clone());
                Some(n)
            } else {
                None
            };
            sqlx::query("INSERT INTO ent_exa_copie (id, etablissement_id, epreuve_id, candidat_id, numero_anonyme, cree_par) VALUES ($1, $2, $3, $4, $5, $6)")
                .bind(Uuid::new_v4()).bind(etab).bind(epreuve).bind(c).bind(numero).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(candidats.len() as i64)
    }

    /// EXA-234 : par salle, copies ouvertes contre candidats présents (présent, retard ou abandon).
    pub async fn examens_copies_comptage_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
    ) -> Result<Vec<ComptageSalle>, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        epreuve_anonymat(&mut tx, etab, epreuve).await?;
        let l: Vec<(Uuid, i64, i64)> = sqlx::query_as(
            "SELECT s.id, count(*) FILTER (WHERE m.statut IN ('present', 'retard', 'abandon')), count(k.id)
               FROM ent_exa_salle s
               JOIN ent_exa_place p ON p.etablissement_id = s.etablissement_id AND p.salle_epreuve_id = s.id
               JOIN ent_exa_candidat c ON c.etablissement_id = p.etablissement_id AND c.id = p.candidat_id AND c.retire_le IS NULL AND c.statut = 'inscrit'
               LEFT JOIN ent_exa_emargement m ON m.etablissement_id = c.etablissement_id AND m.candidat_id = c.id
               LEFT JOIN ent_exa_copie k ON k.etablissement_id = c.etablissement_id AND k.candidat_id = c.id AND k.etat <> 'perdue'
              WHERE s.etablissement_id = $1 AND s.epreuve_id = $2 GROUP BY s.id ORDER BY s.id")
            .bind(etab).bind(epreuve).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(salle_epreuve_id, presents, copies)| ComptageSalle {
                salle_epreuve_id,
                presents,
                copies,
            })
            .collect())
    }

    /// EXA-251 : répartit les copies non encore réparties entre les correcteurs désignés, au plus léger d'abord ; rend le nombre réparti.
    pub async fn examens_copies_repartir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
        correcteurs: Vec<Uuid>,
    ) -> Result<i64, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut correcteurs = correcteurs;
        correcteurs.sort();
        correcteurs.dedup();
        if correcteurs.is_empty() || correcteurs.len() > 100 {
            return Err(refus(
                RefusMetier::Invalide,
                "Désignez de 1 à 100 correcteurs.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("SELECT 1 FROM ent_exa_epreuve WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE").bind(etab).bind(epreuve).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        for c in &correcteurs {
            if !est_personnel(&mut tx, etab, *c).await? {
                return Err(refus(
                    RefusMetier::Invalide,
                    "Un correcteur doit être un membre du personnel de l'établissement.",
                ));
            }
        }
        let mut charge: Vec<(Uuid, i64)> = Vec::new();
        for c in &correcteurs {
            let n: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_exa_copie WHERE etablissement_id = $1 AND epreuve_id = $2 AND correcteur_id = $3 AND etat IN ('repartie', 'corrigee')")
                .bind(etab).bind(epreuve).bind(c).fetch_one(&mut *tx).await.map_err(db)?;
            charge.push((*c, n));
        }
        let libres: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM ent_exa_copie WHERE etablissement_id = $1 AND epreuve_id = $2 AND etat = 'rendue' ORDER BY id").bind(etab).bind(epreuve).fetch_all(&mut *tx).await.map_err(db)?;
        let mut reparties = 0i64;
        for copie in &libres {
            // Si l'établissement l'interdit, un professeur ne reçoit pas la copie d'un de ses élèves ; faute de
            // correcteur possible, la copie reste à répartir.
            let mut choix: Option<usize> = None;
            for i in 0..charge.len() {
                if choix.is_some_and(|j| charge[j].1 <= charge[i].1) {
                    continue;
                }
                if !correcteur_interdit(&mut tx, etab, *copie, charge[i].0).await? {
                    choix = Some(i);
                }
            }
            let Some(i) = choix else { continue };
            charge[i].1 += 1;
            reparties += 1;
            sqlx::query("UPDATE ent_exa_copie SET etat = 'repartie', correcteur_id = $3, reparti_par = $4, reparti_le = now() WHERE etablissement_id = $1 AND id = $2")
                .bind(etab).bind(copie).bind(charge[i].0).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        }
        if reparties > 0 {
            exa_evenement(&mut tx, etab, types::COPIES_REPARTIES, epreuve, acteur).await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(reparties)
    }

    /// Réaffecte une copie répartie, non corrigée, à un autre correcteur.
    pub async fn examens_copie_reaffecter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        copie: Uuid,
        correcteur: Uuid,
    ) -> Result<(), EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if !est_personnel(&mut tx, etab, correcteur).await? {
            return Err(refus(
                RefusMetier::Invalide,
                "Un correcteur doit être un membre du personnel de l'établissement.",
            ));
        }
        if correcteur_interdit(&mut tx, etab, copie, correcteur).await? {
            return Err(refus(
                RefusMetier::Invalide,
                "Les règles d'examen interdisent à un professeur de corriger ses propres élèves.",
            ));
        }
        let n = sqlx::query("UPDATE ent_exa_copie SET correcteur_id = $3, reparti_par = $4, reparti_le = now() WHERE etablissement_id = $1 AND id = $2 AND etat = 'repartie'")
            .bind(etab).bind(copie).bind(correcteur).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?.rows_affected();
        if n == 0 {
            let existe: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_exa_copie WHERE etablissement_id = $1 AND id = $2)").bind(etab).bind(copie).fetch_one(&mut *tx).await.map_err(db)?;
            return Err(if existe {
                refus(
                    RefusMetier::Conflit,
                    "Seule une copie répartie et non corrigée se réaffecte.",
                )
            } else {
                introuvable()
            });
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Suivi des copies d'une épreuve (gestion) : l'identité n'apparaît qu'après la levée de l'anonymat.
    pub async fn examens_copies_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
    ) -> Result<Vec<CopieVue>, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (anonyme, levee) = epreuve_anonymat(&mut tx, etab, epreuve).await?;
        let l: Vec<LigneCopie> = sqlx::query_as(&format!(
            "{COPIES_SQL} ORDER BY k.numero_anonyme, k.id LIMIT 3000"
        ))
        .bind(etab)
        .bind(epreuve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(vue(l, !anonyme || levee))
    }

    /// Les copies que le correcteur connecté doit corriger (EXA-253) ; jamais l'identité tant que l'anonymat n'est pas levé.
    pub async fn examens_mes_copies_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
    ) -> Result<Vec<CopieVue>, EntDbError> {
        if matches!(
            ent_auth::Role::parse(role),
            Some(ent_auth::Role::Parent | ent_auth::Role::Eleve) | None
        ) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let Some((anonyme, levee)) = epreuve_anonymat(&mut tx, etab, epreuve).await.ok() else {
            return Err(EntDbError::Forbidden);
        };
        let l: Vec<LigneCopie> = sqlx::query_as(&format!("{COPIES_SQL} AND k.correcteur_id = $3 AND k.etat IN ('repartie', 'corrigee') ORDER BY k.numero_anonyme, k.id LIMIT 3000"))
            .bind(etab).bind(epreuve).bind(acteur).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(vue(l, !anonyme || levee))
    }

    /// Les épreuves où l'acteur est correcteur, avec ce qui reste à faire. Aucune identité d'élève.
    pub async fn examens_mes_copies_epreuves_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<MesCopiesEpreuve>, EntDbError> {
        if matches!(
            ent_auth::Role::parse(role),
            Some(ent_auth::Role::Parent | ent_auth::Role::Eleve) | None
        ) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, i64, i64)> = sqlx::query_as(
            "SELECT e.id, e.libelle, count(*) FILTER (WHERE k.etat = 'repartie'), count(*) FILTER (WHERE k.etat = 'corrigee')
               FROM ent_exa_copie k JOIN ent_exa_epreuve e ON e.etablissement_id = k.etablissement_id AND e.id = k.epreuve_id
              WHERE k.etablissement_id = $1 AND k.correcteur_id = $2 AND k.etat IN ('repartie', 'corrigee')
              GROUP BY e.id, e.libelle, e.debut ORDER BY e.debut DESC LIMIT 200")
            .bind(etab).bind(acteur).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(epreuve_id, libelle, a_corriger, corrigees)| MesCopiesEpreuve {
                    epreuve_id,
                    libelle,
                    a_corriger,
                    corrigees,
                },
            )
            .collect())
    }

    /// Le correcteur désigné déclare sa copie corrigée.
    pub async fn examens_copie_corrigee_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        copie: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_exa_copie SET etat = 'corrigee', corrigee_le = now() WHERE etablissement_id = $1 AND id = $2 AND correcteur_id = $3 AND etat = 'repartie'")
            .bind(etab).bind(copie).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?.rows_affected();
        if n == 0 {
            let propre: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_exa_copie WHERE etablissement_id = $1 AND id = $2 AND correcteur_id = $3)").bind(etab).bind(copie).bind(acteur).fetch_one(&mut *tx).await.map_err(db)?;
            return Err(if propre {
                refus(RefusMetier::Conflit, "Cette copie n'est plus à corriger.")
            } else {
                EntDbError::Forbidden
            });
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// EXA-257 : déclare une copie perdue (définitif, tracé).
    pub async fn examens_copie_perdue_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        copie: Uuid,
    ) -> Result<(), EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<Uuid> = sqlx::query_scalar("UPDATE ent_exa_copie SET etat = 'perdue', perdue_par = $3, perdue_le = now() WHERE etablissement_id = $1 AND id = $2 AND etat <> 'perdue' RETURNING epreuve_id")
            .bind(etab).bind(copie).bind(acteur).fetch_optional(&mut *tx).await.map_err(erreur_garde)?;
        let Some(epreuve) = r else {
            let existe: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_exa_copie WHERE etablissement_id = $1 AND id = $2)").bind(etab).bind(copie).fetch_one(&mut *tx).await.map_err(db)?;
            return Err(if existe {
                refus(
                    RefusMetier::Conflit,
                    "Cette copie est déjà déclarée perdue.",
                )
            } else {
                introuvable()
            });
        };
        exa_evenement(&mut tx, etab, types::COPIE_PERDUE, epreuve, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// EXA-255 : lève l'anonymat, une fois, quand toutes les copies non perdues sont corrigées.
    pub async fn examens_anonymat_lever_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
    ) -> Result<(), EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (anonyme, _) = epreuve_anonymat(&mut tx, etab, epreuve).await?;
        if !anonyme {
            return Err(refus(
                RefusMetier::Conflit,
                "Cette épreuve n'est pas anonyme.",
            ));
        }
        sqlx::query("INSERT INTO ent_exa_anonymat_levee (id, etablissement_id, epreuve_id, levee_par) VALUES ($1, $2, $3, $4)")
            .bind(Uuid::new_v4()).bind(etab).bind(epreuve).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        exa_evenement(&mut tx, etab, types::ANONYMAT_LEVE, epreuve, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}
