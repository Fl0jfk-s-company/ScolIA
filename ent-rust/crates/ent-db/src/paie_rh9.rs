//! Socle 49 (paie), lot RH9 (`docs/socles/49_PAIE.md` RHP-231 à 238, 243, 244) : collectif et rapports RH.
//!
//! Aucune migration : tout est calculé en **agrégats** à partir des contrats et des rémunérations de référence.
//!
//! * **R-RH25** : aucune catégorie sous le seuil de diffusion (`domain_eleve::pilotage::K_STANDARD`) ; un total qui laisserait retrouver
//!   une catégorie masquée par soustraction est masqué à son tour (masquage secondaire du pilotage, règle 4) ;
//! * les seuils d'obligation (CSE à 11, règlement intérieur et index d'égalité à 50 [NV]) ne publient que « atteint ou non » ;
//! * l'effectif est apprécié **à la date demandée** : les seuils légaux s'apprécient sur douze mois consécutifs, ce que ce rapport ne
//!   remplace pas (limite documentée, validation juridique à faire [NV]) ;
//! * masse salariale : salaire de base contractuel (avant variables, charges et éléments du bulletin) ; `paie.lire_agrege` ;
//! * comparaison de rémunérations : `paie.lire_remunerations`, **journalisée** (`remunerations_comparees`), par catégorie, jamais nominative.

use crate::internat_nuit::db;
use crate::paie_rh1::journaliser_detail;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Utc};
use domain_eleve::pilotage::{diffusion_primaire, Cellule, Regles, K_STANDARD};
use ent_auth::Action;
use ent_types::paie_rh::*;
use uuid::Uuid;

/// Seuils d'obligation [NV] : code, libellé, effectif.
pub const SEUILS: [(&str, &str, i64); 3] = [
    ("cse", "Comité social et économique", 11),
    ("reglement_interieur", "Règlement intérieur", 50),
    ("index_egalite", "Index de l'égalité professionnelle", 50),
];

/// Diffuse une ligne de catégories : renvoie, pour chaque catégorie, si elle est masquée, et si le total peut être affiché.
///
/// Seuil primaire du pilotage (`diffusion_primaire`) puis règle 4 sur une ligne : si une seule catégorie est masquée, la plus petite
/// autre catégorie non vide l'est aussi (sinon le total la ferait retrouver par soustraction) ; s'il n'y en a aucune, le total est caché.
pub fn diffuser(effectifs: &[i64]) -> (Vec<bool>, bool) {
    let r = Regles {
        k: K_STANDARD,
        complement: false,
    };
    let mut masquees: Vec<bool> = effectifs
        .iter()
        .map(|&n| {
            diffusion_primaire(
                Cellule {
                    effectif_base: n,
                    effectif_complement: None,
                    incomplet: false,
                },
                r,
            )
            .masquee()
        })
        .collect();
    let mut protegee = true;
    if masquees.iter().filter(|&&m| m).count() == 1 {
        let cible = effectifs
            .iter()
            .enumerate()
            .filter(|&(i, &n)| !masquees[i] && n > 0)
            .min_by_key(|&(i, &n)| (n, i))
            .map(|(i, _)| i);
        match cible {
            Some(i) => masquees[i] = true,
            None => protegee = false,
        }
    }
    let total: i64 = effectifs.iter().sum();
    // Le total moins les catégories publiées donne la somme des masquées : elle ne doit pas non plus être petite.
    let cachees: i64 = effectifs
        .iter()
        .zip(&masquees)
        .filter(|&(_, &m)| m)
        .map(|(&n, _)| n)
        .sum();
    let somme_cachee_sure = cachees == 0 || cachees >= K_STANDARD;
    (
        masquees,
        protegee && somme_cachee_sure && total >= K_STANDARD,
    )
}

/// Médiane entière d'une liste non vide triée.
fn mediane(v: &[i64]) -> i64 {
    let n = v.len();
    if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2
    }
}

pub const CATEGORIES: [&str; 5] = ["cdi", "cdd", "alternance", "vacation", "autre"];

/// Personnes distinctes par catégorie : deux contrats d'un même salarié ne font pas passer le seuil.
fn effectifs_par_categorie(lignes: &[(String, Uuid, i64)]) -> Vec<i64> {
    CATEGORIES
        .iter()
        .map(|c| {
            lignes
                .iter()
                .filter(|(t, _, _)| t == c)
                .map(|(_, s, _)| s)
                .collect::<std::collections::HashSet<_>>()
                .len() as i64
        })
        .collect()
}

impl PgEnt {
    /// Rapport d'effectifs et de seuils à une date (`rh.rapports`).
    pub async fn rh_rapport_effectifs_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        au: chrono::NaiveDate,
        depuis: chrono::NaiveDate,
    ) -> Result<RapportEffectifsDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhRapports)
            .await?;
        if depuis > au || (au - depuis).num_days() > 400 {
            return Err(crate::internat_nuit::refus(
                "période de mouvements de 400 jours au plus",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(String, i64)> = sqlx::query_as(
            "SELECT type_contrat, count(DISTINCT salarie_id)::BIGINT FROM ent_rh_contrat \
              WHERE etablissement_id = $1 AND etat IN ('signe', 'en_cours') AND daterange(du, au, '[]') @> $2::date \
              GROUP BY 1",
        )
        .bind(etab)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let total_reel: i64 = sqlx::query_scalar(
            "SELECT count(DISTINCT salarie_id)::BIGINT FROM ent_rh_contrat \
              WHERE etablissement_id = $1 AND etat IN ('signe', 'en_cours') AND daterange(du, au, '[]') @> $2::date",
        )
        .bind(etab)
        .bind(au)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let (entrees, sorties): (i64, i64) = sqlx::query_as(
            "WITH c AS (SELECT salarie_id, min(du) AS premier FROM ent_rh_contrat \
                         WHERE etablissement_id = $1 AND etat IN ('signe', 'en_cours', 'termine', 'rompu') GROUP BY 1) \
             SELECT (SELECT count(*) FROM c WHERE premier BETWEEN $2 AND $3)::BIGINT, \
                    (SELECT count(DISTINCT k.salarie_id) FROM ent_rh_contrat k \
                      WHERE k.etablissement_id = $1 AND k.etat IN ('signe', 'en_cours', 'termine', 'rompu') \
                        AND daterange(k.du, k.au, '[]') && daterange($2, $3, '[]') \
                        AND NOT EXISTS (SELECT 1 FROM ent_rh_contrat z WHERE z.etablissement_id = $1 AND z.salarie_id = k.salarie_id \
                                           AND z.etat IN ('signe', 'en_cours', 'termine', 'rompu') \
                                           AND daterange(z.du, z.au, '[]') @> $3::date))::BIGINT",
        )
        .bind(etab)
        .bind(depuis)
        .bind(au)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let n_de = |c: &str| l.iter().find(|(t, _)| t == c).map_or(0, |(_, n)| *n);
        let eff: Vec<i64> = CATEGORIES.iter().map(|c| n_de(c)).collect();
        let (masquees, total_ok) = diffuser(&eff);
        let par_type_contrat = CATEGORIES
            .iter()
            .zip(eff.iter().zip(masquees.iter()))
            .map(|(c, (&n, &m))| CategorieEffectifDto {
                categorie: (*c).into(),
                effectif: (!m).then_some(n),
                masque: m,
            })
            .collect();
        let seuils = SEUILS
            .iter()
            .map(|(code, libelle, s)| SeuilObligationDto {
                code: (*code).into(),
                libelle: (*libelle).into(),
                seuil: *s,
                atteint: total_reel >= *s,
            })
            .collect();
        // Les mouvements : masqués individuellement sous le seuil ; leur différence n'est jamais publiée.
        let mouv = |n: i64| (n >= K_STANDARD).then_some(n);
        Ok(RapportEffectifsDto {
            au,
            par_type_contrat,
            total: total_ok.then_some(total_reel),
            total_masque: !total_ok,
            seuils,
            entrees: mouv(entrees),
            sorties: mouv(sorties),
        })
    }

    async fn rh_remunerations_du_mois(
        &self,
        etab: Uuid,
        mois: chrono::NaiveDate,
    ) -> Result<Vec<(String, Uuid, i64)>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(String, Uuid, i64)> = sqlx::query_as(
            "SELECT c.type_contrat, c.salarie_id, r.salaire_base_mensuel_centimes \
               FROM ent_rh_contrat c \
               JOIN ent_rh_remuneration r ON r.etablissement_id = c.etablissement_id AND r.contrat_id = c.id \
              WHERE c.etablissement_id = $1 AND c.etat IN ('signe', 'en_cours') \
                AND daterange(c.du, c.au, '[]') @> $2::date AND daterange(r.du, r.au, '[]') @> $2::date \
              ORDER BY 3",
        )
        .bind(etab)
        .bind(mois)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    /// Masse salariale de base prévue d'un mois, par type de contrat (`paie.lire_agrege`).
    pub async fn rh_masse_salariale_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        mois: chrono::NaiveDate,
    ) -> Result<MasseSalarialeDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieLireAgrege)
            .await?;
        let l = self.rh_remunerations_du_mois(etab, mois).await?;
        let eff = effectifs_par_categorie(&l);
        let (masquees, total_ok) = diffuser(&eff);
        let categories = CATEGORIES
            .iter()
            .zip(eff.iter().zip(masquees.iter()))
            .map(|(c, (&n, &m))| CategorieMasseDto {
                categorie: (*c).into(),
                effectif: (!m).then_some(n),
                masse_base_centimes: (!m)
                    .then(|| l.iter().filter(|(t, _, _)| t == c).map(|(_, _, v)| v).sum()),
                masque: m,
            })
            .collect();
        let total: i64 = l.iter().map(|(_, _, v)| v).sum();
        Ok(MasseSalarialeDto {
            mois,
            categories,
            total_base_centimes: total_ok.then_some(total),
            total_masque: !total_ok,
        })
    }

    /// Compare les rémunérations de base par type de contrat (`paie.lire_remunerations`, journalisé).
    pub async fn rh_comparer_remunerations_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        au: chrono::NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<ComparaisonRemunerationDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieLireRemunerations)
            .await?;
        let l = self.rh_remunerations_du_mois(etab, au).await?;
        let eff = effectifs_par_categorie(&l);
        let (masquees, _) = diffuser(&eff);
        let sortie = CATEGORIES
            .iter()
            .zip(eff.iter().zip(masquees.iter()))
            .map(|(c, (&n, &m))| {
                let v: Vec<i64> = l
                    .iter()
                    .filter(|(t, _, _)| t == c)
                    .map(|(_, _, v)| *v)
                    .collect();
                if m || v.is_empty() {
                    ComparaisonRemunerationDto {
                        categorie: (*c).into(),
                        effectif: None,
                        minimum_centimes: None,
                        mediane_centimes: None,
                        maximum_centimes: None,
                        masque: m,
                    }
                } else {
                    ComparaisonRemunerationDto {
                        categorie: (*c).into(),
                        effectif: Some(n),
                        minimum_centimes: v.first().copied(),
                        mediane_centimes: Some(mediane(&v)),
                        maximum_centimes: v.last().copied(),
                        masque: false,
                    }
                }
            })
            .collect();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "remunerations_comparees",
            None,
            None,
            Some("par_type_contrat"),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(sortie)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_categorie_sous_le_seuil_est_masquee_et_le_total_protege() {
        // Un seul masqué : la plus petite autre catégorie publiable l'est aussi (sinon le total la ferait retrouver par soustraction).
        let (m, total_ok) = diffuser(&[20, 2, 0, 0, 0]);
        assert_eq!(m, vec![true, true, false, false, false]);
        assert!(total_ok);
        // Rien d'autre à masquer : la ligne n'est pas protégeable, le total est caché.
        let (m, total_ok) = diffuser(&[0, 2, 0, 0, 0]);
        assert_eq!(m, vec![false, true, false, false, false]);
        assert!(!total_ok);
        let (m, total_ok) = diffuser(&[20, 6, 8, 0, 0]);
        assert_eq!(m, vec![false, false, false, false, false]);
        assert!(total_ok);
        // Deux catégories masquées : aucune soustraction ne retrouve l'une d'elles seule.
        let (m, _) = diffuser(&[20, 2, 3, 9, 0]);
        assert_eq!(m, vec![false, true, true, false, false]);
        // Deux catégories masquées dont la somme reste petite : le total la révélerait.
        let (m, total_ok) = diffuser(&[20, 1, 1, 0, 0]);
        assert_eq!(m, vec![false, true, true, false, false]);
        assert!(!total_ok);
        // Total sous le seuil : jamais affiché.
        let (_, total_ok) = diffuser(&[2, 1, 0, 0, 0]);
        assert!(!total_ok);
    }

    #[test]
    fn mediane_entiere() {
        assert_eq!(mediane(&[1, 5, 9]), 5);
        assert_eq!(mediane(&[1, 5, 9, 11]), 7);
    }
}
