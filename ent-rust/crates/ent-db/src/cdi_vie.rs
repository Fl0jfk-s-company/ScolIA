//! Socle 45 (CDI) : règlement et liens utiles (CDI-109, 206), bilan de l'année (CDI-204, 245), contrôle de
//! conservation (CDI-268) et appel d'un adulte de la vie scolaire (CDI-277).

use chrono::{Datelike, NaiveDate};
use ent_auth::Action;
use ent_types::cdi_vie::*;
use sqlx::Row;
use uuid::Uuid;

use crate::acces_controle::comptes_avec_action;
use crate::cdi_pret::{conflit, invalide};
use crate::notif_modules::{notifier_comptes, Avis};
use crate::ref_commun::db;
use crate::sante_s1::introuvable;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Début de l'année scolaire en cours : le 1er septembre passé.
fn rentree(jour: NaiveDate) -> NaiveDate {
    let annee = if jour.month() >= 9 {
        jour.year()
    } else {
        jour.year() - 1
    };
    NaiveDate::from_ymd_opt(annee, 9, 1).unwrap_or(jour)
}

impl PgEnt {
    pub async fn cdi_infos_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<InfosCdiDto, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let reglement: Option<String> =
            sqlx::query_scalar("SELECT texte FROM ent_cdi_reglement WHERE etablissement_id = $1")
                .bind(etab)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        let ressources = sqlx::query("SELECT id, titre, adresse, rubrique FROM ent_cdi_ressource WHERE etablissement_id = $1 ORDER BY rubrique, titre LIMIT 300")
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?
            .iter()
            .map(|r| RessourceCdiDto { id: r.get(0), titre: r.get(1), adresse: r.get(2), rubrique: r.get(3) })
            .collect();
        tx.commit().await.map_err(db)?;
        Ok(InfosCdiDto {
            reglement: reglement.unwrap_or_default(),
            ressources,
        })
    }

    pub async fn cdi_reglement_poser_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        texte: &str,
    ) -> Result<(), EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiCataloguer)
            .await?;
        let texte = texte.trim();
        if texte.chars().count() > 8000 {
            return Err(invalide("le règlement tient en 8 000 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_cdi_reglement (etablissement_id, texte, modifie_par) VALUES ($1,$2,$3)
             ON CONFLICT (etablissement_id) DO UPDATE SET texte = $2, modifie_par = $3, modifie_le = now()",
        )
        .bind(etab)
        .bind(texte)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    pub async fn cdi_ressource_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: NouvelleRessourceCdiDto,
    ) -> Result<(), EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiCataloguer)
            .await?;
        let (titre, adresse, rubrique) = (n.titre.trim(), n.adresse.trim(), n.rubrique.trim());
        if titre.is_empty() || titre.chars().count() > 150 || rubrique.chars().count() > 80 {
            return Err(invalide(
                "un titre (150 caractères au plus) et une rubrique courte",
            ));
        }
        if !adresse.starts_with("https://")
            || adresse.len() <= 8
            || adresse.len() > 500
            || adresse.chars().any(char::is_whitespace)
        {
            return Err(invalide("l'adresse doit commencer par https://"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let nombre: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_cdi_ressource WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if nombre >= 300 {
            return Err(conflit("300 liens au plus : retirez-en"));
        }
        sqlx::query("INSERT INTO ent_cdi_ressource (id, etablissement_id, titre, adresse, rubrique, cree_par) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(titre)
            .bind(adresse)
            .bind(rubrique)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    pub async fn cdi_ressource_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiCataloguer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n =
            sqlx::query("DELETE FROM ent_cdi_ressource WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(db)?
                .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)
    }

    pub async fn cdi_bilan_annuel_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<BilanAnnuelCdiDto, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiCataloguer)
            .await?;
        let depuis = rentree(domain_eleve::horloge::jour_paris());
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let compter = |sql: &'static str| sqlx::query_scalar::<_, i64>(sql).bind(etab).bind(depuis);
        let prets = compter(
            "SELECT count(*) FROM ent_pret WHERE etablissement_id = $1 AND ouvert_le >= $2",
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let reservations = compter(
            "SELECT count(*) FROM ent_reservation WHERE etablissement_id = $1 AND cree_le >= $2",
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let notices_ajoutees = compter(
            "SELECT count(*) FROM ent_cdi_notice WHERE etablissement_id = $1 AND cree_le >= $2",
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let exemplaires_entres = compter(
            "SELECT count(*) FROM ent_exemplaire WHERE etablissement_id = $1 AND cree_le >= $2",
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let exemplaires_retires = compter(
            "SELECT count(*) FROM ent_exemplaire WHERE etablissement_id = $1 AND retire_le >= $2",
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let pertes = compter("SELECT count(*) FROM ent_cdi_perte WHERE etablissement_id = $1 AND nature = 'perte' AND constate_le >= $2").fetch_one(&mut *tx).await.map_err(db)?;
        let passages = compter("SELECT count(*) FROM ent_cdi_venue WHERE etablissement_id = $1 AND jour >= $2 AND statut IN ('present', 'parti')").fetch_one(&mut *tx).await.map_err(db)?;
        let eleves = compter("SELECT count(DISTINCT eleve_id) FROM ent_cdi_venue WHERE etablissement_id = $1 AND jour >= $2 AND statut IN ('present', 'parti')")
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let prets_par_nature = sqlx::query_as::<_, (String, i64)>(
            "SELECT COALESCE(n.nature_code, 'sans_notice'), count(*) FROM ent_pret p
               JOIN ent_exemplaire e ON e.etablissement_id = p.etablissement_id AND e.id = p.exemplaire_id
               LEFT JOIN ent_cdi_notice n ON n.etablissement_id = e.etablissement_id AND n.id = e.notice_id
              WHERE p.etablissement_id = $1 AND p.ouvert_le >= $2 GROUP BY 1 ORDER BY 2 DESC, 1",
        )
        .bind(etab)
        .bind(depuis)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        // Même période un an plus tôt, pour comparer.
        let (debut_n1, fin_n1) = (
            depuis.checked_sub_months(chrono::Months::new(12)).unwrap_or(depuis),
            domain_eleve::horloge::jour_paris()
                .checked_sub_months(chrono::Months::new(12))
                .unwrap_or(depuis),
        );
        let (prets_n1, passages_n1): (i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM ent_pret WHERE etablissement_id = $1 AND ouvert_le >= $2 AND ouvert_le < $3::date + 1),
                    (SELECT count(*) FROM ent_cdi_venue WHERE etablissement_id = $1 AND jour BETWEEN $2 AND $3
                       AND statut IN ('present', 'parti'))",
        )
        .bind(etab)
        .bind(debut_n1)
        .bind(fin_n1)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(BilanAnnuelCdiDto {
            depuis,
            prets,
            prets_n1,
            passages_n1,
            prets_par_nature,
            reservations,
            notices_ajoutees,
            exemplaires_entres,
            exemplaires_retires,
            pertes,
            passages,
            eleves_accueillis: (eleves >= 5).then_some(eleves),
        })
    }

    pub async fn cdi_controle_conservation_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<ControleConservationCdiDto, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let delai: Option<i32> = sqlx::query_scalar(
            "SELECT delai_deliement_jours FROM ent_cdi_parametres WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let delai_jours = delai.unwrap_or(30);
        let r = sqlx::query(
            "SELECT count(*) FILTER (WHERE delie_le IS NOT NULL),
                    count(*) FILTER (WHERE etat = 'rendu' AND delie_le IS NULL AND rendu_le < now() - make_interval(days => $2 + 1))
               FROM ent_pret WHERE etablissement_id = $1",
        )
        .bind(etab)
        .bind(delai_jours)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(ControleConservationCdiDto {
            delai_jours,
            prets_delies: r.get(0),
            en_retard_de_deliement: r.get(1),
        })
    }

    /// CDI-277 : « besoin d'un adulte ». Une fois par minute au plus pour la même personne qui le reçoit.
    pub async fn cdi_appeler_adulte_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        let jour = domain_eleve::horloge::jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let comptes: Vec<Uuid> =
            comptes_avec_action(self, &mut tx, etab, jour, Action::AssiduiteSuivre)
                .await?
                .into_iter()
                .filter(|u| *u != acteur)
                .collect();
        if comptes.is_empty() {
            return Err(conflit(
                "personne de la vie scolaire n'est joignable ici : téléphonez",
            ));
        }
        let minute = chrono::Utc::now().format("%Y%m%d%H%M");
        let avis = Avis {
            etablissement_id: etab,
            kind: "cdi.aide_demandee",
            titre: "Le CDI demande un adulte",
            corps: "Quelqu'un au CDI a besoin d'aide maintenant.",
            eleve_id: None,
            objet_id: etab,
            cle: format!("cdi:aide:{etab}:{minute}"),
        };
        notifier_comptes(&mut tx, &avis, &comptes).await?;
        tx.commit().await.map_err(db)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_rentree_est_le_premier_septembre_passe() {
        let j = |a, m, d| NaiveDate::from_ymd_opt(a, m, d).unwrap();
        assert_eq!(rentree(j(2026, 12, 30)), j(2026, 9, 1));
        assert_eq!(rentree(j(2027, 8, 31)), j(2026, 9, 1));
        assert_eq!(rentree(j(2027, 9, 1)), j(2027, 9, 1));
    }
}
