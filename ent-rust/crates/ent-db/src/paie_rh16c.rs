//! Socle 49 (paie), lot RH16c : la direction consulte **un** bulletin individuel, sur motif journalisé (RHP-193, R-RH35).
//!
//! * Droit `paie.bulletins.lire` (aucun par défaut). **Jamais pour sa propre paie** (R-RH41) : « introuvable », sans indice.
//! * **Motif obligatoire** (10 à 500 caractères), conservé en ajout seul avec le consultant et l'heure.
//! * **Jamais en masse** : la liste d'un salarié ne porte aucun montant ; au plus [`MAX_CONSULTATIONS_PAR_HEURE`] consultations par
//!   compte et par heure glissante.
//! * Seuls les bulletins d'un calcul **validé** sortent. Le salarié voit qui a consulté son bulletin, quand et pourquoi.

use crate::internat_nuit::{db, refus};
use crate::paie_rh13b::est_moi;
use crate::paie_rh16::{lire_bulletin, mes_fiches};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Duration, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_types::paie_rh16::*;
use uuid::Uuid;

/// Plafond de consultations individuelles par compte et par heure : au-delà, c'est une lecture en masse.
pub const MAX_CONSULTATIONS_PAR_HEURE: i64 = 15;

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

impl PgEnt {
    /// Les bulletins validés d'un salarié, **sans montant**, le plus récent d'abord (`paie.bulletins.lire`, jamais pour soi).
    pub async fn paie_bulletins_du_salarie_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        salarie: Uuid,
    ) -> Result<Vec<BulletinReferenceDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieBulletinsLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if est_moi(&mut tx, etab, actor, salarie).await? {
            return Err(introuvable());
        }
        let l: Vec<(Uuid, String, i32, i32)> = sqlx::query_as(
            "SELECT b.id, b.numero, c.annee, c.mois FROM ent_paie_bulletin b \
               JOIN ent_paie_calcul c ON c.etablissement_id = b.etablissement_id AND c.id = b.calcul_id \
              WHERE b.etablissement_id = $1 AND b.salarie_id = $2 AND c.etat = 'valide' \
              ORDER BY c.annee DESC, c.mois DESC, b.id",
        )
        .bind(etab)
        .bind(salarie)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, numero, annee, mois)| BulletinReferenceDto {
                id,
                numero,
                annee,
                mois,
            })
            .collect())
    }

    /// Consulte un bulletin individuel sur motif (`paie.bulletins.lire`). Le motif est journalisé avant toute lecture ; au-delà de
    /// [`MAX_CONSULTATIONS_PAR_HEURE`] consultations dans l'heure, la demande est refusée.
    pub async fn paie_consulter_bulletin_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        motif: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<BulletinConsulteDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieBulletinsLire)
            .await?;
        let motif = motif.trim();
        let n = motif.chars().count();
        if !(10..=500).contains(&n) {
            return Err(refus("motif obligatoire (10 à 500 caractères)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let proprietaire: Option<Uuid> = sqlx::query_scalar(
            "SELECT b.salarie_id FROM ent_paie_bulletin b \
               JOIN ent_paie_calcul c ON c.etablissement_id = b.etablissement_id AND c.id = b.calcul_id \
              WHERE b.etablissement_id = $1 AND b.id = $2 AND c.etat = 'valide'",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some(proprietaire) = proprietaire else {
            return Err(introuvable());
        };
        if est_moi(&mut tx, etab, actor, proprietaire).await? {
            return Err(introuvable());
        }
        // Sérialise les consultations d'un même compte : sans ce verrou, des requêtes parallèles dépassent le plafond.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(format!("paie-consultation:{etab}:{actor}"))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let recentes: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_paie_bulletin_consultation \
              WHERE etablissement_id = $1 AND consulte_par_user_id = $2 AND consulte_le > $3",
        )
        .bind(etab)
        .bind(actor)
        .bind(maintenant - Duration::hours(1))
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if recentes >= MAX_CONSULTATIONS_PAR_HEURE {
            return Err(refus(
                "trop de consultations de bulletins dans l'heure : lecture en masse refusée",
            ));
        }
        let b = lire_bulletin(&mut tx, etab, Some(proprietaire), id).await?;
        sqlx::query(
            "INSERT INTO ent_paie_bulletin_consultation (id, etablissement_id, bulletin_id, consulte_par_user_id, motif, consulte_le) \
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(actor)
        .bind(motif)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(pour_la_direction(b))
    }

    /// Les consultations de **mes** bulletins par la direction, la plus récente d'abord (aucun droit : c'est ma transparence).
    pub async fn rh_consultations_de_mes_bulletins_a(
        &self,
        etab: Uuid,
        actor: Uuid,
    ) -> Result<Vec<ConsultationDirectionDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let fiches = mes_fiches(&mut tx, etab, actor).await?;
        let l: Vec<(Uuid, String, DateTime<Utc>, String, String)> = sqlx::query_as(
            "SELECT k.bulletin_id, b.numero, k.consulte_le, k.motif, \
                    coalesce((SELECT nullif(btrim(coalesce(p.prenom, '') || ' ' || p.nom), '') FROM ent_personne p \
                               WHERE p.etablissement_id = k.etablissement_id AND p.user_id = k.consulte_par_user_id LIMIT 1), \
                             'Compte de direction') FROM ent_paie_bulletin_consultation k \
               JOIN ent_paie_bulletin b ON b.etablissement_id = k.etablissement_id AND b.id = k.bulletin_id \
              WHERE k.etablissement_id = $1 AND b.salarie_id = ANY($2) ORDER BY k.consulte_le DESC, k.id LIMIT 200",
        )
        .bind(etab)
        .bind(&fiches)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(bulletin_id, numero, consulte_le, motif, consulte_par)| {
                ConsultationDirectionDto {
                    bulletin_id,
                    numero,
                    consulte_le,
                    consulte_par,
                    motif,
                }
            })
            .collect())
    }
}

/// Retire tout ce qui dit l'impôt du foyer (R-RH58) avant que le bulletin ne quitte le serveur.
pub(crate) fn pour_la_direction(b: MonBulletinDto) -> BulletinConsulteDto {
    BulletinConsulteDto {
        resume: BulletinReferenceDto {
            id: b.resume.id,
            numero: b.resume.numero,
            annee: b.resume.annee,
            mois: b.resume.mois,
        },
        brut_centimes: b.resume.brut_centimes,
        total_cotisations_sal_centimes: b.total_cotisations_sal_centimes,
        net_social_centimes: b.net_social_centimes,
        lignes: b
            .lignes
            .into_iter()
            .filter(|l| l.rubrique != ent_paie::catalogue::PAS)
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// R-RH58 : rien dans le JSON rendu à la direction ne dit l'impôt, ni ne permet de le retrouver par différence.
    #[test]
    fn la_direction_ne_recoit_rien_sur_l_impot() {
        let ligne = |rubrique: &str, montant: i64| MaLigneBulletinDto {
            rubrique: rubrique.into(),
            nature: "retenue".into(),
            base_centimes: 160_000,
            taux_sal_pm: Some(50_000),
            montant_sal_centimes: montant,
        };
        let b = MonBulletinDto {
            resume: MonBulletinResumeDto {
                id: Uuid::nil(),
                numero: "202612-M1".into(),
                annee: 2026,
                mois: 12,
                brut_centimes: 200_000,
                net_a_payer_centimes: 152_000,
            },
            total_cotisations_sal_centimes: 40_000,
            net_social_centimes: 160_000,
            net_imposable_centimes: 165_000,
            pas_centimes: 8_000,
            pas_taux_pm: 50_000,
            net_avant_pas_centimes: 160_000,
            lignes: vec![
                ligne("vieillesse_plafonnee", -13_800),
                ligne("prelevement_source", -8_000),
            ],
        };
        let json = serde_json::to_string(&pour_la_direction(b)).unwrap();
        for interdit in [
            "pas_",
            "prelevement_source",
            "net_avant",
            "net_a_payer",
            "net_imposable",
            "152000",
            "8000",
        ] {
            assert!(!json.contains(interdit), "{interdit} dans {json}");
        }
        assert!(json.contains("vieillesse_plafonnee"));
    }
}
