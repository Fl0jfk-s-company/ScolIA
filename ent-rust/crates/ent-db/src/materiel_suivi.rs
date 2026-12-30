//! Socle 44 : qui traite une demande d'intervention, ce qu'elle attend, ce qu'elle a coûté, à qui elle a été
//! transmise (RSM-167 à 179) ; salle, garantie et valeur d'un bien (RSM-103, 106, 114, 116).
//! Rien n'est envoyé à l'extérieur : la transmission est consignée.

use chrono::{Duration, Utc};
use ent_types::materiel_suivi::*;
use sqlx::Row;
use uuid::Uuid;

use crate::cdi_pret::invalide;
use crate::ref_commun::{db, introuvable, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::voyages_repo::{texte_opt, tx};

fn delai_jours(urgence: &str) -> i64 {
    match urgence {
        "haute" => 2,
        "basse" => 30,
        _ => 10,
    }
}

impl PgEnt {
    /// Les demandes ouvertes : toutes pour qui gère, sinon celles qui me sont confiées (la « journée » de l'agent).
    pub async fn materiel_traitements(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Vec<TraitementDto>, EntDbError> {
        let gerer = self.materiel_signaler(a).await?;
        let mut t = tx(self, a).await?;
        let l = sqlx::query(
            "SELECT i.id, COALESCE(b.libelle, i.lieu_libelle, ''), i.description, i.urgence, i.etat, i.cree_le,
                    i.affecte_user_id, u.display_name, i.attente_motif, i.temps_minutes, i.cout_centimes, i.transmise_a, i.transmise_le
               FROM ent_materiel_intervention i
               LEFT JOIN ent_materiel_bien b ON b.etablissement_id = i.etablissement_id AND b.id = i.bien_id
               LEFT JOIN ent_user u ON u.id = i.affecte_user_id
              WHERE i.etablissement_id = $1 AND i.etat IN ('ouverte', 'en_cours') AND ($2 OR i.affecte_user_id = $3)
              ORDER BY CASE i.urgence WHEN 'haute' THEN 0 WHEN 'normale' THEN 1 ELSE 2 END, i.cree_le LIMIT 500",
        )
        .bind(a.etablissement_id)
        .bind(gerer)
        .bind(a.user_id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        let maintenant = Utc::now();
        Ok(l.iter()
            .map(|r| {
                let urgence: String = r.get(3);
                let cree_le: chrono::DateTime<Utc> = r.get(5);
                TraitementDto {
                    id: r.get(0),
                    ou: r.get(1),
                    description: r.get(2),
                    en_retard: maintenant - cree_le > Duration::days(delai_jours(&urgence)),
                    urgence,
                    etat: r.get(4),
                    cree_le,
                    affecte_user_id: r.get(6),
                    affecte_nom: r.get(7),
                    attente_motif: r.get(8),
                    temps_minutes: r.get(9),
                    cout_centimes: r.get(10),
                    transmise_a: r.get(11),
                    transmise_le: r.get(12),
                }
            })
            .collect())
    }

    /// Qui gère affecte et transmet ; l'agent à qui la demande est confiée note l'attente, le temps et le coût.
    pub async fn materiel_traiter(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        s: TraitementSaisieDto,
    ) -> Result<(), EntDbError> {
        let gerer = self.materiel_signaler(a).await?;
        let attente = texte_opt(Some(s.attente_motif.as_str()), 200)?;
        let transmise = texte_opt(Some(s.transmise_a.as_str()), 120)?;
        if s.temps_minutes.is_some_and(|m| !(0..=100_000).contains(&m))
            || s.cout_centimes
                .is_some_and(|c| !(0..=100_000_000).contains(&c))
        {
            return Err(invalide("temps ou coût hors limites"));
        }
        let mut t = tx(self, a).await?;
        let r = sqlx::query("SELECT affecte_user_id FROM ent_materiel_intervention WHERE etablissement_id = $1 AND id = $2 AND etat IN ('ouverte','en_cours') FOR UPDATE")
            .bind(a.etablissement_id)
            .bind(id)
            .fetch_optional(&mut *t)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        let actuel: Option<Uuid> = r.get(0);
        if !gerer && actuel != Some(a.user_id) {
            return Err(introuvable());
        }
        if gerer {
            if let Some(u) = s.affecte_user_id {
                let membre: bool = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2 AND role NOT IN ('parent','eleve'))",
                )
                .bind(a.etablissement_id)
                .bind(u)
                .fetch_one(&mut *t)
                .await
                .map_err(db)?;
                if !membre {
                    return Err(invalide(
                        "on ne confie une demande qu'à un membre du personnel",
                    ));
                }
            }
        }
        sqlx::query(
            "UPDATE ent_materiel_intervention SET
                affecte_user_id = CASE WHEN $3 THEN $4 ELSE affecte_user_id END,
                transmise_le = CASE WHEN NOT $3 THEN transmise_le WHEN $8::text IS NULL THEN NULL
                                    WHEN transmise_a IS DISTINCT FROM $8 THEN $9 ELSE transmise_le END,
                transmise_a = CASE WHEN $3 THEN $8 ELSE transmise_a END,
                attente_motif = $5, temps_minutes = $6, cout_centimes = $7, modifie_le = now(), version = version + 1
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(gerer)
        .bind(s.affecte_user_id)
        .bind(attente)
        .bind(s.temps_minutes)
        .bind(s.cout_centimes)
        .bind(transmise)
        .bind(domain_eleve::horloge::jour_paris())
        .execute(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)
    }

    pub async fn materiel_salles(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Vec<SalleMaterielDto>, EntDbError> {
        self.materiel_signaler(a).await?;
        let mut t = tx(self, a).await?;
        let l = sqlx::query("SELECT id, libelle FROM ent_salle WHERE etablissement_id = $1 AND actif ORDER BY libelle LIMIT 1000")
            .bind(a.etablissement_id)
            .fetch_all(&mut *t)
            .await
            .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(l.iter()
            .map(|r| SalleMaterielDto {
                id: r.get(0),
                libelle: r.get(1),
            })
            .collect())
    }

    /// Les biens avec salle, garantie et valeur (hors réformés) : par salle, pour l'export et les fins de garantie.
    pub async fn materiel_fiches(&self, a: &Acteur<'_>) -> Result<Vec<BienFicheDto>, EntDbError> {
        self.materiel_gerer(a).await?;
        let mut t = tx(self, a).await?;
        let l = sqlx::query(
            "SELECT b.id, b.etiquette, b.libelle, b.etat, b.salle_id, s.libelle, b.acquis_le, b.garantie_fin, b.valeur_centimes
               FROM ent_materiel_bien b
               LEFT JOIN ent_salle s ON s.etablissement_id = b.etablissement_id AND s.id = b.salle_id
              WHERE b.etablissement_id = $1 AND b.etat <> 'reforme' ORDER BY s.libelle NULLS LAST, b.libelle, b.etiquette LIMIT 3000",
        )
        .bind(a.etablissement_id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(l.iter()
            .map(|r| BienFicheDto {
                id: r.get(0),
                etiquette: r.get(1),
                libelle: r.get(2),
                etat: r.get(3),
                salle_id: r.get(4),
                salle: r.get(5),
                acquis_le: r.get(6),
                garantie_fin: r.get(7),
                valeur_centimes: r.get(8),
            })
            .collect())
    }

    pub async fn materiel_bien_fiche(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        f: FicheBienDto,
    ) -> Result<(), EntDbError> {
        self.materiel_gerer(a).await?;
        if f.valeur_centimes
            .is_some_and(|v| !(0..=1_000_000_000).contains(&v))
        {
            return Err(invalide("valeur hors limites"));
        }
        let mut t = tx(self, a).await?;
        if let Some(s) = f.salle_id {
            let connue: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_salle WHERE etablissement_id = $1 AND id = $2)",
            )
            .bind(a.etablissement_id)
            .bind(s)
            .fetch_one(&mut *t)
            .await
            .map_err(db)?;
            if !connue {
                return Err(introuvable());
            }
        }
        let n = sqlx::query(
            "UPDATE ent_materiel_bien SET salle_id = $3, garantie_fin = $4, valeur_centimes = $5, modifie_le = now(), version = version + 1
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(f.salle_id)
        .bind(f.garantie_fin)
        .bind(f.valeur_centimes)
        .execute(&mut *t)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        t.commit().await.map_err(db)
    }
}
