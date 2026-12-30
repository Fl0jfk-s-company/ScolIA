//! Socle 38 examens, lot EX3 : salles d'épreuve, placement, voisins séparés, contrôle du plan (`38_EXAMENS.md` §8, §20.3 ;
//! EXA-140 à 148, R-EX8, R-EX32). Migration 2762. Moteur : `examens_placement.rs`.
//!
//! - **Salles** : une salle du socle 5 mobilisée pour une épreuve, capacité d'examen (par défaut la moitié de la capacité
//!   ordinaire, S38-01), responsable, heure de fin de salle. Une salle « à part » n'est jamais remplie automatiquement.
//! - **Placement** : proposition déterministe (lecture seule), puis application qui remplace les places **non verrouillées** ;
//!   un déplacement à la main verrouille la place. Un candidat n'a qu'une place (R-EX8).
//! - **Voisins séparés** : paires d'élèves à ne pas placer côte à côte, par session.
//! - **Contrôle** (EXA-133, R-EX8, en partie : les mesures viennent avec EX5) : candidat sans place, salle sans responsable,
//!   capacité dépassée, voisins adjacents. « Tout est prêt » = aucun problème.
//! - **Affichage** (R-EX12, R-EX32) : nom, salle, table ; jamais une mesure ; le libellé affiché est celui de la salle du socle 5.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::examens_ex1::exa_evenement;
use crate::examens_placement::{proposer, CandidatPlacement, SallePlacement};
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const PLACEMENT_MAJ: &str = "examens.placement_maj";
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelleSalle {
    pub salle_id: Uuid,
    /// Absente : la moitié de la capacité ordinaire de la salle (S38-01).
    pub capacite_utile: Option<i16>,
    #[serde(default)]
    pub a_part: bool,
    pub responsable_user_id: Option<Uuid>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModifSalle {
    pub capacite_utile: i16,
    pub responsable_user_id: Option<Uuid>,
    /// Heure de fin de salle ; absente : fin de l'épreuve (durée de base).
    pub fin_prevue: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SalleVue {
    pub id: Uuid,
    pub salle_id: Uuid,
    pub libelle: String,
    pub capacite_utile: i16,
    pub a_part: bool,
    pub responsable_user_id: Option<Uuid>,
    pub fin_prevue: DateTime<Utc>,
    pub places: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlaceVue {
    pub candidat_id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub salle_epreuve_id: Uuid,
    pub salle: String,
    pub numero_table: i16,
    pub verrouillee: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlanVue {
    pub places: Vec<PlaceProposee>,
    pub sans_place: Vec<Uuid>,
    pub voisins_restants: Vec<(Uuid, Uuid)>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlaceProposee {
    pub candidat_id: Uuid,
    pub salle_epreuve_id: Uuid,
    pub numero_table: u16,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DeplacerPlace {
    pub salle_epreuve_id: Uuid,
    pub numero_table: i16,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PaireVoisins {
    pub eleve_a_id: Uuid,
    pub eleve_b_id: Uuid,
}

/// Une paire à séparer, telle que la gestion la relit.
#[derive(Debug, Clone, Serialize)]
pub struct VoisinsVue {
    pub eleve_a_id: Uuid,
    pub nom_a: String,
    pub eleve_b_id: Uuid,
    pub nom_b: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Probleme {
    /// `candidat_sans_place`, `salle_sans_responsable`, `capacite_depassee`, `voisins_adjacents`, `aucune_salle`, `salle_sans_surveillant`.
    pub code: String,
    pub candidat_id: Option<Uuid>,
    pub salle_epreuve_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Controle {
    pub pret: bool,
    pub problemes: Vec<Probleme>,
}

async fn epreuve_prevue(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<(Uuid, DateTime<Utc>, i16), EntDbError> {
    let (sid, debut, duree, etat): (Uuid, DateTime<Utc>, i16, String) = sqlx::query_as(
        "SELECT session_id, debut, duree_minutes, etat FROM ent_exa_epreuve WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE")
        .bind(etab).bind(id).fetch_optional(conn).await.map_err(db)?.ok_or_else(introuvable)?;
    if etat != "prevue" {
        return Err(refus(RefusMetier::Conflit, "Cette épreuve est annulée."));
    }
    Ok((sid, debut, duree))
}

fn erreur_garde(e: sqlx::Error) -> EntDbError {
    if let sqlx::Error::Database(d) = &e {
        if d.code().as_deref() == Some("23514") {
            return refus(
                RefusMetier::Conflit,
                "Place ou salle refusée : salle pleine, candidat non inscrit, ou épreuve annulée.",
            );
        }
        if d.is_unique_violation() {
            return refus(
                RefusMetier::Conflit,
                "Cette salle, cette table ou ce candidat est déjà pris.",
            );
        }
        if d.is_foreign_key_violation() {
            return introuvable();
        }
    }
    db(e)
}

impl PgEnt {
    pub async fn examens_salle_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
        n: NouvelleSalle,
    ) -> Result<Uuid, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (_, debut, duree) = epreuve_prevue(&mut tx, etab, epreuve).await?;
        if let Some(u) = n.responsable_user_id {
            crate::examens_ex4::personnel(&mut tx, etab, u).await?;
        }
        let cap: Option<Option<i32>> = sqlx::query_scalar(
            "SELECT capacite FROM ent_salle WHERE etablissement_id = $1 AND id = $2 AND actif",
        )
        .bind(etab)
        .bind(n.salle_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let cap = cap.ok_or_else(introuvable)?;
        let utile = match (n.capacite_utile, cap) {
            (Some(c), _) => c,
            (None, Some(c)) => (c / 2).clamp(1, 500) as i16,
            (None, None) => {
                return Err(refus(
                    RefusMetier::Invalide,
                    "La salle n'a pas de capacité connue : indiquez la capacité d'examen.",
                ))
            }
        };
        if !(1..=500).contains(&utile) {
            return Err(refus(
                RefusMetier::Invalide,
                "La capacité d'examen va de 1 à 500 places.",
            ));
        }
        let id = Uuid::new_v4();
        let fin = debut + chrono::Duration::minutes(duree as i64);
        sqlx::query("INSERT INTO ent_exa_salle (id, etablissement_id, epreuve_id, salle_id, capacite_utile, a_part, responsable_user_id, fin_prevue, cree_par)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)")
            .bind(id).bind(etab).bind(epreuve).bind(n.salle_id).bind(utile).bind(n.a_part).bind(n.responsable_user_id).bind(fin).bind(acteur)
            .execute(&mut *tx).await.map_err(erreur_garde)?;
        exa_evenement(&mut tx, etab, types::PLACEMENT_MAJ, epreuve, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn examens_salle_modifier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        m: ModifSalle,
    ) -> Result<(), EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        if !(1..=500).contains(&m.capacite_utile) {
            return Err(refus(
                RefusMetier::Invalide,
                "La capacité d'examen va de 1 à 500 places.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (epreuve, debut, duree): (Uuid, DateTime<Utc>, i16) = sqlx::query_as(
            "SELECT s.epreuve_id, e.debut, e.duree_minutes FROM ent_exa_salle s JOIN ent_exa_epreuve e ON e.etablissement_id = s.etablissement_id AND e.id = s.epreuve_id
              WHERE s.etablissement_id = $1 AND s.id = $2 FOR NO KEY UPDATE OF s")
            .bind(etab).bind(id).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        let fin = m
            .fin_prevue
            .unwrap_or(debut + chrono::Duration::minutes(duree as i64));
        if fin < debut + chrono::Duration::minutes(duree as i64) {
            return Err(refus(
                RefusMetier::Invalide,
                "La salle ne peut pas fermer avant la fin de l'épreuve.",
            ));
        }
        if let Some(u) = m.responsable_user_id {
            crate::examens_ex4::personnel(&mut tx, etab, u).await?;
        }
        sqlx::query("UPDATE ent_exa_salle SET capacite_utile = $3, responsable_user_id = $4, fin_prevue = $5 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).bind(m.capacite_utile).bind(m.responsable_user_id).bind(fin).execute(&mut *tx).await.map_err(erreur_garde)?;
        exa_evenement(&mut tx, etab, types::PLACEMENT_MAJ, epreuve, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn examens_salle_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let epreuve: Uuid = sqlx::query_scalar("SELECT epreuve_id FROM ent_exa_salle WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE")
            .bind(etab).bind(id).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        sqlx::query("DELETE FROM ent_exa_salle WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(erreur_garde)?;
        exa_evenement(&mut tx, etab, types::PLACEMENT_MAJ, epreuve, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn examens_salles_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
    ) -> Result<Vec<SalleVue>, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, String, i16, bool, Option<Uuid>, DateTime<Utc>, i64)> = sqlx::query_as(
            "SELECT s.id, s.salle_id, r.libelle, s.capacite_utile, s.a_part, s.responsable_user_id, s.fin_prevue,
                    (SELECT count(*) FROM ent_exa_place p WHERE p.etablissement_id = s.etablissement_id AND p.salle_epreuve_id = s.id)
               FROM ent_exa_salle s JOIN ent_salle r ON r.etablissement_id = s.etablissement_id AND r.id = s.salle_id
              WHERE s.etablissement_id = $1 AND s.epreuve_id = $2 ORDER BY r.libelle, s.id")
            .bind(etab).bind(epreuve).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(
                    id,
                    salle_id,
                    libelle,
                    capacite_utile,
                    a_part,
                    responsable_user_id,
                    fin_prevue,
                    places,
                )| SalleVue {
                    id,
                    salle_id,
                    libelle,
                    capacite_utile,
                    a_part,
                    responsable_user_id,
                    fin_prevue,
                    places,
                },
            )
            .collect())
    }

    // ── Voisins séparés ──

    pub async fn examens_voisin_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        session: Uuid,
        p: PaireVoisins,
    ) -> Result<(), EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        if p.eleve_a_id == p.eleve_b_id {
            return Err(refus(
                RefusMetier::Invalide,
                "Une paire compte deux élèves différents.",
            ));
        }
        let (a, b) = if p.eleve_a_id < p.eleve_b_id {
            (p.eleve_a_id, p.eleve_b_id)
        } else {
            (p.eleve_b_id, p.eleve_a_id)
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.exiger_eleve_visible_conn(&mut tx, etab, acteur, role, a)
            .await?;
        self.exiger_eleve_visible_conn(&mut tx, etab, acteur, role, b)
            .await?;
        let etat: String = sqlx::query_scalar(
            "SELECT etat FROM ent_exa_session WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(session)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if etat == "annulee" {
            return Err(refus(RefusMetier::Conflit, "Cette session est annulée."));
        }
        sqlx::query("INSERT INTO ent_exa_voisin_separe (id, etablissement_id, session_id, eleve_a_id, eleve_b_id, cree_par) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(Uuid::new_v4()).bind(etab).bind(session).bind(a).bind(b).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Paires à séparer d'une session (gestion).
    pub async fn examens_voisins_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        session: Uuid,
    ) -> Result<Vec<VoisinsVue>, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, Uuid, String)> = sqlx::query_as(
            "SELECT v.eleve_a_id, a.prenom || ' ' || a.nom, v.eleve_b_id, b.prenom || ' ' || b.nom
               FROM ent_exa_voisin_separe v
               JOIN ent_eleve a ON a.etablissement_id = v.etablissement_id AND a.id = v.eleve_a_id
               JOIN ent_eleve b ON b.etablissement_id = v.etablissement_id AND b.id = v.eleve_b_id
              WHERE v.etablissement_id = $1 AND v.session_id = $2 ORDER BY 2, 4 LIMIT 500",
        )
        .bind(etab)
        .bind(session)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(eleve_a_id, nom_a, eleve_b_id, nom_b)| VoisinsVue {
                eleve_a_id,
                nom_a,
                eleve_b_id,
                nom_b,
            })
            .collect())
    }

    pub async fn examens_voisin_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        session: Uuid,
        p: PaireVoisins,
    ) -> Result<(), EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let (a, b) = if p.eleve_a_id < p.eleve_b_id {
            (p.eleve_a_id, p.eleve_b_id)
        } else {
            (p.eleve_b_id, p.eleve_a_id)
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("DELETE FROM ent_exa_voisin_separe WHERE etablissement_id = $1 AND session_id = $2 AND eleve_a_id = $3 AND eleve_b_id = $4")
            .bind(etab).bind(session).bind(a).bind(b).execute(&mut *tx).await.map_err(db)?.rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ── Placement ──

    async fn donnees_placement(
        &self,
        tx: &mut sqlx::PgConnection,
        etab: Uuid,
        epreuve: Uuid,
        session: Uuid,
        debut: DateTime<Utc>,
    ) -> Result<
        (
            Vec<CandidatPlacement>,
            Vec<SallePlacement>,
            Vec<(Uuid, Uuid)>,
        ),
        EntDbError,
    > {
        let jour: chrono::NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1, $2)")
            .bind(etab)
            .bind(debut)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        // Candidats inscrits sans place verrouillée.
        let c: Vec<(Uuid, Uuid, Option<Uuid>, String, String, bool)> = sqlx::query_as(
            "SELECT c.id, c.eleve_id,
                    (SELECT a.classe_id FROM ent_affectation a WHERE a.etablissement_id = c.etablissement_id AND a.eleve_id = c.eleve_id AND a.classe_id IS NOT NULL
                        AND a.date_debut <= $3 AND (a.date_fin IS NULL OR a.date_fin >= $3) ORDER BY a.date_debut DESC, a.id LIMIT 1),
                    e.nom, e.prenom,
                    EXISTS (SELECT 1 FROM ent_exa_mesure_application m JOIN ent_exa_mesure_ref r ON r.etablissement_id = m.etablissement_id AND r.id = m.mesure_ref_id
                             WHERE m.etablissement_id = c.etablissement_id AND m.candidat_id = c.id AND r.code = 'salle_separee')
               FROM ent_exa_candidat c JOIN ent_eleve e ON e.etablissement_id = c.etablissement_id AND e.id = c.eleve_id
              WHERE c.etablissement_id = $1 AND c.epreuve_id = $2 AND c.retire_le IS NULL AND c.statut = 'inscrit'
                AND NOT EXISTS (SELECT 1 FROM ent_exa_place p WHERE p.etablissement_id = c.etablissement_id AND p.candidat_id = c.id AND p.verrouillee)
              ORDER BY c.id LIMIT 3000")
            .bind(etab).bind(epreuve).bind(jour).fetch_all(&mut *tx).await.map_err(db)?;
        let candidats = c
            .into_iter()
            .map(
                |(candidat_id, eleve_id, classe, nom, prenom, besoin_salle_a_part)| {
                    CandidatPlacement {
                        candidat_id,
                        eleve_id,
                        classe,
                        nom,
                        prenom,
                        besoin_salle_a_part,
                    }
                },
            )
            .collect();
        // Salles dans l'ordre du libellé ; les salles à part ne reçoivent que les candidats qui en ont besoin (moteur).
        let s: Vec<(Uuid, i16, bool)> = sqlx::query_as(
            "SELECT s.id, s.capacite_utile, s.a_part FROM ent_exa_salle s JOIN ent_salle r ON r.etablissement_id = s.etablissement_id AND r.id = s.salle_id
              WHERE s.etablissement_id = $1 AND s.epreuve_id = $2 ORDER BY r.libelle, s.id")
            .bind(etab).bind(epreuve).fetch_all(&mut *tx).await.map_err(db)?;
        let mut salles = Vec::new();
        for (id, cap, a_part) in s {
            let prises: Vec<i16> = sqlx::query_scalar("SELECT numero_table FROM ent_exa_place WHERE etablissement_id = $1 AND salle_epreuve_id = $2 AND verrouillee ORDER BY 1")
                .bind(etab).bind(id).fetch_all(&mut *tx).await.map_err(db)?;
            salles.push(SallePlacement {
                salle_epreuve_id: id,
                capacite_utile: cap as usize,
                a_part,
                tables_prises: prises.into_iter().map(|t| t as u16).collect(),
            });
        }
        let v: Vec<(Uuid, Uuid)> = sqlx::query_as("SELECT eleve_a_id, eleve_b_id FROM ent_exa_voisin_separe WHERE etablissement_id = $1 AND session_id = $2")
            .bind(etab).bind(session).fetch_all(&mut *tx).await.map_err(db)?;
        Ok((candidats, salles, v))
    }

    /// Plan proposé, sans rien écrire.
    pub async fn examens_placement_proposer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
    ) -> Result<PlanVue, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (session, debut, _) = epreuve_prevue(&mut tx, etab, epreuve).await?;
        let (c, s, v) = self
            .donnees_placement(&mut tx, etab, epreuve, session, debut)
            .await?;
        tx.commit().await.map_err(db)?;
        let p = proposer(&c, &s, &v);
        Ok(PlanVue {
            places: p
                .places
                .into_iter()
                .map(|x| PlaceProposee {
                    candidat_id: x.candidat_id,
                    salle_epreuve_id: x.salle_epreuve_id,
                    numero_table: x.numero_table,
                })
                .collect(),
            sans_place: p.sans_place,
            voisins_restants: p.voisins_restants,
        })
    }

    /// Applique le plan : remplace les places non verrouillées. Rend le plan appliqué (les candidats sans place y figurent).
    pub async fn examens_placement_appliquer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
    ) -> Result<PlanVue, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (session, debut, _) = epreuve_prevue(&mut tx, etab, epreuve).await?;
        sqlx::query("DELETE FROM ent_exa_place WHERE etablissement_id = $1 AND NOT verrouillee AND salle_epreuve_id IN (SELECT id FROM ent_exa_salle WHERE etablissement_id = $1 AND epreuve_id = $2)")
            .bind(etab).bind(epreuve).execute(&mut *tx).await.map_err(db)?;
        let (c, s, v) = self
            .donnees_placement(&mut tx, etab, epreuve, session, debut)
            .await?;
        let p = proposer(&c, &s, &v);
        for x in &p.places {
            sqlx::query("INSERT INTO ent_exa_place (id, etablissement_id, candidat_id, salle_epreuve_id, numero_table, place_par) VALUES ($1, $2, $3, $4, $5, $6)")
                .bind(Uuid::new_v4()).bind(etab).bind(x.candidat_id).bind(x.salle_epreuve_id).bind(x.numero_table as i16).bind(acteur)
                .execute(&mut *tx).await.map_err(erreur_garde)?;
        }
        recaler_fin_des_salles(&mut tx, etab, epreuve).await?;
        // Convocations : préparées, elles ne partent qu'à la demande (puis les changements sont signalés).
        crate::notif_modules::convocations_epreuve(&mut tx, etab, epreuve, None).await?;
        exa_evenement(&mut tx, etab, types::PLACEMENT_MAJ, epreuve, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(PlanVue {
            places: p
                .places
                .into_iter()
                .map(|x| PlaceProposee {
                    candidat_id: x.candidat_id,
                    salle_epreuve_id: x.salle_epreuve_id,
                    numero_table: x.numero_table,
                })
                .collect(),
            sans_place: p.sans_place,
            voisins_restants: p.voisins_restants,
        })
    }

    /// Envoie les convocations de l'épreuve (ENT, e-mail, push). Ensuite, un changement de salle, de table ou
    /// d'horaire prévient les seuls candidats concernés. Rend le nombre de candidats placés visés.
    pub async fn examens_convocations_envoyer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
    ) -> Result<usize, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        epreuve_prevue(&mut tx, etab, epreuve).await?;
        sqlx::query("UPDATE ent_exa_epreuve SET convocations_envoyees_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(epreuve).execute(&mut *tx).await.map_err(db)?;
        let n = crate::notif_modules::convocations_epreuve(&mut tx, etab, epreuve, None).await?;
        if n == 0 {
            let places: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_exa_place p JOIN ent_exa_salle s ON s.etablissement_id = p.etablissement_id AND s.id = p.salle_epreuve_id WHERE p.etablissement_id = $1 AND s.epreuve_id = $2)")
                .bind(etab).bind(epreuve).fetch_one(&mut *tx).await.map_err(db)?;
            if !places {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Aucun candidat n'est placé : appliquez d'abord un plan de salle.",
                ));
            }
        }
        exa_evenement(&mut tx, etab, types::PLACEMENT_MAJ, epreuve, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    /// Place un candidat à la main (dans une salle, à une table) : la place est **verrouillée**.
    pub async fn examens_place_deplacer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        candidat: Uuid,
        d: DeplacerPlace,
    ) -> Result<(), EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        if !(1..=500).contains(&d.numero_table) {
            return Err(refus(
                RefusMetier::Invalide,
                "Le numéro de table va de 1 à 500.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (epreuve, eleve): (Uuid, Uuid) = sqlx::query_as("SELECT epreuve_id, eleve_id FROM ent_exa_candidat WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL FOR NO KEY UPDATE")
            .bind(etab).bind(candidat).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        self.exiger_eleve_visible_conn(&mut tx, etab, acteur, role, eleve)
            .await?;
        epreuve_prevue(&mut tx, etab, epreuve).await?;
        // La salle doit être une salle de cette épreuve (une autre épreuve ou un autre établissement : introuvable).
        let salle_ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_exa_salle WHERE etablissement_id = $1 AND id = $2 AND epreuve_id = $3)")
            .bind(etab).bind(d.salle_epreuve_id).bind(epreuve).fetch_one(&mut *tx).await.map_err(db)?;
        if !salle_ok {
            return Err(introuvable());
        }
        // L'ancienne place (verrouillée ou non) se libère avant la nouvelle : la capacité se compte sans elle.
        sqlx::query("DELETE FROM ent_exa_place WHERE etablissement_id = $1 AND candidat_id = $2")
            .bind(etab)
            .bind(candidat)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let r = sqlx::query(
            "INSERT INTO ent_exa_place (id, etablissement_id, candidat_id, salle_epreuve_id, numero_table, verrouillee, place_par)
             VALUES ($1, $2, $3, $4, $5, true, $6)")
            .bind(Uuid::new_v4()).bind(etab).bind(candidat).bind(d.salle_epreuve_id).bind(d.numero_table).bind(acteur).execute(&mut *tx).await;
        r.map_err(erreur_garde)?;
        crate::notif_modules::convocations_epreuve(&mut tx, etab, epreuve, Some(candidat)).await?;
        exa_evenement(&mut tx, etab, types::PLACEMENT_MAJ, epreuve, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Libère la place d'un candidat (verrouillée ou non).
    pub async fn examens_place_liberer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        candidat: Uuid,
    ) -> Result<(), EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let epreuve: Uuid = sqlx::query_scalar(
            "SELECT epreuve_id FROM ent_exa_candidat WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(candidat)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let n = sqlx::query(
            "DELETE FROM ent_exa_place WHERE etablissement_id = $1 AND candidat_id = $2",
        )
        .bind(etab)
        .bind(candidat)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        exa_evenement(&mut tx, etab, types::PLACEMENT_MAJ, epreuve, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Liste d'affichage : nom, salle, table (R-EX12 : jamais une mesure ; R-EX32 : le libellé de la salle du socle 5).
    pub async fn examens_places_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
    ) -> Result<Vec<PlaceVue>, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        epreuve_prevue_lecture(&mut tx, etab, epreuve).await?;
        let l: Vec<(Uuid, Uuid, String, String, Uuid, String, i16, bool)> = sqlx::query_as(
            "SELECT c.id, c.eleve_id, e.nom, e.prenom, s.id, r.libelle, p.numero_table, p.verrouillee
               FROM ent_exa_place p
               JOIN ent_exa_candidat c ON c.etablissement_id = p.etablissement_id AND c.id = p.candidat_id
               JOIN ent_eleve e ON e.etablissement_id = c.etablissement_id AND e.id = c.eleve_id
               JOIN ent_exa_salle s ON s.etablissement_id = p.etablissement_id AND s.id = p.salle_epreuve_id
               JOIN ent_salle r ON r.etablissement_id = s.etablissement_id AND r.id = s.salle_id
              WHERE p.etablissement_id = $1 AND s.epreuve_id = $2 ORDER BY r.libelle, p.numero_table LIMIT 3000")
            .bind(etab).bind(epreuve).fetch_all(&mut *tx).await.map_err(db)?;
        let mut v = Vec::with_capacity(l.len());
        for (
            candidat_id,
            eleve_id,
            nom,
            prenom,
            salle_epreuve_id,
            salle,
            numero_table,
            verrouillee,
        ) in l
        {
            if !self
                .eleve_cache_au_tiers_conn(&mut tx, etab, acteur, role, eleve_id)
                .await?
            {
                v.push(PlaceVue {
                    candidat_id,
                    eleve_id,
                    nom,
                    prenom,
                    salle_epreuve_id,
                    salle,
                    numero_table,
                    verrouillee,
                });
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Contrôle du plan (EXA-133, R-EX8) : « tout est prêt » ou la liste des problèmes.
    pub async fn examens_controle_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
    ) -> Result<Controle, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (session, _, _) = epreuve_prevue(&mut tx, etab, epreuve).await?;
        let mut pb: Vec<Probleme> = Vec::new();
        let salles: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_exa_salle WHERE etablissement_id = $1 AND epreuve_id = $2",
        )
        .bind(etab)
        .bind(epreuve)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if salles == 0 {
            pb.push(Probleme {
                code: "aucune_salle".into(),
                candidat_id: None,
                salle_epreuve_id: None,
            });
        }
        let sans: Vec<Uuid> = sqlx::query_scalar(
            "SELECT c.id FROM ent_exa_candidat c WHERE c.etablissement_id = $1 AND c.epreuve_id = $2 AND c.retire_le IS NULL AND c.statut = 'inscrit'
                AND NOT EXISTS (SELECT 1 FROM ent_exa_place p WHERE p.etablissement_id = c.etablissement_id AND p.candidat_id = c.id) ORDER BY c.id LIMIT 500")
            .bind(etab).bind(epreuve).fetch_all(&mut *tx).await.map_err(db)?;
        pb.extend(sans.into_iter().map(|c| Probleme {
            code: "candidat_sans_place".into(),
            candidat_id: Some(c),
            salle_epreuve_id: None,
        }));
        let sans_resp: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM ent_exa_salle WHERE etablissement_id = $1 AND epreuve_id = $2 AND responsable_user_id IS NULL ORDER BY id")
            .bind(etab).bind(epreuve).fetch_all(&mut *tx).await.map_err(db)?;
        pb.extend(sans_resp.into_iter().map(|s| Probleme {
            code: "salle_sans_responsable".into(),
            candidat_id: None,
            salle_epreuve_id: Some(s),
        }));
        let sans_surv: Vec<Uuid> = sqlx::query_scalar(
            "SELECT s.id FROM ent_exa_salle s WHERE s.etablissement_id = $1 AND s.epreuve_id = $2
                AND NOT EXISTS (SELECT 1 FROM ent_exa_surveillance x WHERE x.etablissement_id = s.etablissement_id AND x.salle_epreuve_id = s.id AND x.role = 'surveillant') ORDER BY s.id")
            .bind(etab).bind(epreuve).fetch_all(&mut *tx).await.map_err(db)?;
        pb.extend(sans_surv.into_iter().map(|s| Probleme {
            code: "salle_sans_surveillant".into(),
            candidat_id: None,
            salle_epreuve_id: Some(s),
        }));
        let pleines: Vec<Uuid> = sqlx::query_scalar(
            "SELECT s.id FROM ent_exa_salle s WHERE s.etablissement_id = $1 AND s.epreuve_id = $2
                AND (SELECT count(*) FROM ent_exa_place p WHERE p.etablissement_id = s.etablissement_id AND p.salle_epreuve_id = s.id) > s.capacite_utile ORDER BY s.id")
            .bind(etab).bind(epreuve).fetch_all(&mut *tx).await.map_err(db)?;
        pb.extend(pleines.into_iter().map(|s| Probleme {
            code: "capacite_depassee".into(),
            candidat_id: None,
            salle_epreuve_id: Some(s),
        }));
        let adj: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT p1.candidat_id, p2.candidat_id
               FROM ent_exa_voisin_separe v
               JOIN ent_exa_candidat c1 ON c1.etablissement_id = v.etablissement_id AND c1.epreuve_id = $2 AND c1.eleve_id = v.eleve_a_id AND c1.retire_le IS NULL
               JOIN ent_exa_candidat c2 ON c2.etablissement_id = v.etablissement_id AND c2.epreuve_id = $2 AND c2.eleve_id = v.eleve_b_id AND c2.retire_le IS NULL
               JOIN ent_exa_place p1 ON p1.etablissement_id = v.etablissement_id AND p1.candidat_id = c1.id
               JOIN ent_exa_place p2 ON p2.etablissement_id = v.etablissement_id AND p2.candidat_id = c2.id AND p2.salle_epreuve_id = p1.salle_epreuve_id
                                     AND abs(p2.numero_table - p1.numero_table) <= 1
              WHERE v.etablissement_id = $1 AND v.session_id = $3 ORDER BY 1, 2")
            .bind(etab).bind(epreuve).bind(session).fetch_all(&mut *tx).await.map_err(db)?;
        pb.extend(adj.into_iter().map(|(a, _)| Probleme {
            code: "voisins_adjacents".into(),
            candidat_id: Some(a),
            salle_epreuve_id: None,
        }));
        // Toute mesure est servie (R-EX8) : salle à part, majoration de temps. Les autres (personne, matériel, sujet) viennent avec EX4 et EX7.
        let non_servies: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT p.candidat_id, 'mesure_salle_non_servie' FROM ent_exa_place p
               JOIN ent_exa_salle s ON s.etablissement_id = p.etablissement_id AND s.id = p.salle_epreuve_id AND s.epreuve_id = $2
               JOIN ent_exa_mesure_application m ON m.etablissement_id = p.etablissement_id AND m.candidat_id = p.candidat_id
               JOIN ent_exa_mesure_ref r ON r.etablissement_id = m.etablissement_id AND r.id = m.mesure_ref_id AND r.code = 'salle_separee'
              WHERE p.etablissement_id = $1 AND NOT s.a_part
             UNION ALL
             SELECT p.candidat_id, 'mesure_temps_non_servie' FROM ent_exa_place p
               JOIN ent_exa_salle s ON s.etablissement_id = p.etablissement_id AND s.id = p.salle_epreuve_id AND s.epreuve_id = $2
               JOIN ent_exa_epreuve e ON e.etablissement_id = s.etablissement_id AND e.id = s.epreuve_id
               JOIN ent_exa_mesure_application m ON m.etablissement_id = p.etablissement_id AND m.candidat_id = p.candidat_id
               JOIN ent_exa_mesure_ref r ON r.etablissement_id = m.etablissement_id AND r.id = m.mesure_ref_id AND r.code = 'tiers_temps'
              WHERE p.etablissement_id = $1
                AND s.fin_prevue < e.debut + make_interval(mins => ceil(e.duree_minutes * (1 + COALESCE(m.valeur, 0)))::int)
             ORDER BY 1, 2")
            .bind(etab).bind(epreuve).fetch_all(&mut *tx).await.map_err(db)?;
        pb.extend(non_servies.into_iter().map(|(c, code)| Probleme {
            code,
            candidat_id: Some(c),
            salle_epreuve_id: None,
        }));
        tx.commit().await.map_err(db)?;
        Ok(Controle {
            pret: pb.is_empty(),
            problemes: pb,
        })
    }
}

async fn epreuve_prevue_lecture(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<(), EntDbError> {
    let ok: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_exa_epreuve WHERE etablissement_id = $1 AND id = $2)",
    )
    .bind(etab)
    .bind(id)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    if ok {
        Ok(())
    } else {
        Err(introuvable())
    }
}

/// Heure de fin de la salle ≥ fin du dernier candidat (R-EX8) : la fin de l'épreuve, majorée de la plus forte majoration de
/// temps des candidats placés. Ne raccourcit jamais une heure de fin posée à la main.
pub(crate) async fn recaler_fin_des_salles(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    epreuve: Uuid,
) -> Result<(), EntDbError> {
    sqlx::query(
        "UPDATE ent_exa_salle s SET fin_prevue = GREATEST(s.fin_prevue, e.debut + make_interval(mins => ceil(e.duree_minutes * (1 + COALESCE(
                (SELECT max(m.valeur) FROM ent_exa_place p
                   JOIN ent_exa_mesure_application m ON m.etablissement_id = p.etablissement_id AND m.candidat_id = p.candidat_id
                   JOIN ent_exa_mesure_ref r ON r.etablissement_id = m.etablissement_id AND r.id = m.mesure_ref_id AND r.code = 'tiers_temps'
                  WHERE p.etablissement_id = s.etablissement_id AND p.salle_epreuve_id = s.id), 0)))::int))
           FROM ent_exa_epreuve e
          WHERE s.etablissement_id = $1 AND s.epreuve_id = $2 AND e.etablissement_id = s.etablissement_id AND e.id = s.epreuve_id")
        .bind(etab).bind(epreuve).execute(conn).await.map_err(db)?;
    Ok(())
}
