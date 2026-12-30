//! Socle 49 (paie), lot RH13e : annualisation du temps de travail (`docs/socles/49_PAIE.md` ; R-RH41, R-RH53).
//!
//! * **Période d'annualisation** d'un salarié : pendant la période, la rémunération est lissée (le bulletin paie le salaire de base
//!   du contrat chaque mois, sans variable d'heures). Annulable en cas d'erreur de saisie ; pas de chevauchement.
//! * **Régularisation de fin de période** : heures effectuées (saisies) comparées aux heures dues (durée annuelle du référentiel
//!   validé, proratisée par l'horaire du contrat et la durée de la période). Résultat en PROPOSITION, conservé en ajout seul ;
//!   rien n'est appliqué au bulletin.
//! * Jamais pour sa propre paie.

use crate::internat_nuit::{conflit, db, refus};
use crate::paie_rh1::journaliser_detail;
use crate::paie_rh12::{bornes_mois, charger, referentiel_a};
use crate::paie_rh13a::{est_moi, introuvable};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use ent_auth::Action;
use ent_paie as paie;
use ent_types::paie_rh13e::*;
use uuid::Uuid;

type LigneAnnualisation = (Uuid, Uuid, NaiveDate, NaiveDate, bool);

fn annualisation_dto(l: LigneAnnualisation) -> AnnualisationDto {
    AnnualisationDto {
        id: l.0,
        salarie_id: l.1,
        du: l.2,
        au: l.3,
        annule: l.4,
    }
}

/// Heures dues sur la période `du`..`au` (bornes comprises) à partir d'un dû annuel : inchangées pour douze mois pleins,
/// sinon proratisées en jours calendaires sur 365 (À CONFIRMER par l'expert paie).
pub(crate) fn proratiser_periode(dues_annuelles: i64, du: NaiveDate, au: NaiveDate) -> i64 {
    let un_an = du
        .checked_add_months(chrono::Months::new(12))
        .and_then(|d| d.pred_opt());
    if un_an == Some(au) {
        dues_annuelles
    } else {
        paie::montant::rapport(dues_annuelles, (au - du).num_days() + 1, 365)
    }
}

const COLONNES: &str = "id, salarie_id, du, au, (annule_le IS NOT NULL) AS annule";

type LigneRegularisation = (
    Uuid,
    Uuid,
    i64,
    i64,
    i64,
    i64,
    String,
    i64,
    i64,
    DateTime<Utc>,
);

fn regularisation_dto(l: LigneRegularisation) -> RegularisationDto {
    RegularisationDto {
        id: l.0,
        annualisation_id: l.1,
        heures_effectuees_centiemes: l.2,
        heures_dues_centiemes: l.3,
        taux_horaire_centimes: l.4,
        majoration_pm: l.5,
        sens: l.6,
        ecart_centiemes: l.7,
        montant_centimes: l.8,
        calcule_le: l.9,
    }
}

impl PgEnt {
    /// Les périodes d'annualisation d'un salarié (`paie.bulletins.lire`), la plus récente d'abord ; jamais pour soi.
    pub async fn paie_annualisations_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        salarie: Uuid,
    ) -> Result<Vec<AnnualisationDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieBulletinsLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if est_moi(&mut tx, etab, actor, salarie).await? {
            return Err(introuvable());
        }
        let l: Vec<LigneAnnualisation> = sqlx::query_as(&format!(
            "SELECT {COLONNES} FROM ent_paie_annualisation WHERE etablissement_id = $1 AND salarie_id = $2 ORDER BY du DESC, id"
        ))
        .bind(etab)
        .bind(salarie)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(annualisation_dto).collect())
    }

    /// Déclare une période d'annualisation (`paie.calculer`) : de 2 à 400 jours, sans chevauchement avec une période non annulée.
    pub async fn paie_annualisation_declarer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        salarie: Uuid,
        s: &DeclarerAnnualisationBody,
        maintenant: DateTime<Utc>,
    ) -> Result<AnnualisationDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieCalculer)
            .await?;
        if s.au <= s.du || (s.au - s.du).num_days() > 400 {
            return Err(refus(
                "période d'annualisation invalide (400 jours au plus)",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let existe: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_rh_salarie WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(salarie)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if existe.is_none() {
            return Err(introuvable());
        }
        if est_moi(&mut tx, etab, actor, salarie).await? {
            return Err(EntDbError::Forbidden);
        }
        let chevauche: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_paie_annualisation WHERE etablissement_id = $1 AND salarie_id = $2 \
               AND annule_le IS NULL AND du <= $4 AND au >= $3)",
        )
        .bind(etab)
        .bind(salarie)
        .bind(s.du)
        .bind(s.au)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if chevauche {
            return Err(conflit(
                "une période d'annualisation couvre déjà une partie de ces dates",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_paie_annualisation (id, etablissement_id, salarie_id, du, au, declare_par, declare_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(id)
        .bind(etab)
        .bind(salarie)
        .bind(s.du)
        .bind(s.au)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "annualisation_declaree",
            Some(salarie),
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(AnnualisationDto {
            id,
            salarie_id: salarie,
            du: s.du,
            au: s.au,
            annule: false,
        })
    }

    /// Annule une période déclarée par erreur (`paie.calculer`) ; refusé si une régularisation en dépend déjà.
    pub async fn paie_annualisation_annuler_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<AnnualisationDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieCalculer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a: Option<LigneAnnualisation> = sqlx::query_as(&format!(
            "SELECT {COLONNES} FROM ent_paie_annualisation WHERE etablissement_id = $1 AND id = $2 FOR UPDATE"
        ))
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let a = a.ok_or_else(introuvable)?;
        if est_moi(&mut tx, etab, actor, a.1).await? {
            return Err(introuvable());
        }
        if a.4 {
            return Err(conflit("cette période est déjà annulée"));
        }
        let a_regul: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_paie_regularisation WHERE etablissement_id = $1 AND annualisation_id = $2)",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if a_regul {
            return Err(conflit(
                "une régularisation a déjà été calculée sur cette période : elle ne s'annule plus",
            ));
        }
        sqlx::query(
            "UPDATE ent_paie_annualisation SET annule_par = $3, annule_le = $4 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "annualisation_annulee",
            Some(a.1),
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(AnnualisationDto {
            annule: true,
            ..annualisation_dto(a)
        })
    }

    /// Calcule la régularisation d'une période (`paie.calculer`) : proposition conservée en ajout seul, rien d'appliqué au bulletin.
    /// Exige la fin de période atteinte, un contrat à cette date et les valeurs du référentiel validées.
    pub async fn paie_regularisation_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        annualisation: Uuid,
        s: &CalculerRegularisationBody,
        maintenant: DateTime<Utc>,
    ) -> Result<RegularisationDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieCalculer)
            .await?;
        if !(0..=400_000).contains(&s.heures_effectuees_centiemes) {
            return Err(refus("heures effectuées hors bornes"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a: Option<LigneAnnualisation> = sqlx::query_as(&format!(
            "SELECT {COLONNES} FROM ent_paie_annualisation WHERE etablissement_id = $1 AND id = $2 FOR UPDATE"
        ))
        .bind(etab)
        .bind(annualisation)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let a = a.ok_or_else(introuvable)?;
        if est_moi(&mut tx, etab, actor, a.1).await? {
            return Err(EntDbError::Forbidden);
        }
        if a.4 {
            return Err(conflit("cette période est annulée"));
        }
        // Un départ en cours de période la termine à la date de fin du contrat (régularisation à la sortie).
        let sortie: Option<NaiveDate> = sqlx::query_scalar::<_, Option<NaiveDate>>(
            "SELECT max(COALESCE(LEAST(au, fin_le), au, fin_le)) FROM ent_rh_contrat WHERE etablissement_id = $1 AND salarie_id = $2 \
               AND etat IN ('signe', 'en_cours', 'rompu', 'termine') AND du <= $4 \
               AND COALESCE(LEAST(au, fin_le), au, fin_le, $4) >= $3 \
             HAVING bool_and(COALESCE(LEAST(au, fin_le), au, fin_le) IS NOT NULL)",
        )
        .bind(etab)
        .bind(a.1)
        .bind(a.2)
        .bind(a.3)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .flatten();
        let terme = sortie.map_or(a.3, |f| f.min(a.3));
        if terme > crate::paie_rh3b::jour_etab(&mut tx, etab, maintenant).await? {
            return Err(conflit(
                "la période d'annualisation n'est pas terminée : régularisation impossible",
            ));
        }
        let (matricule, employeur): (String, Uuid) = sqlx::query_as(
            "SELECT matricule, employeur_id FROM ent_rh_salarie WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(a.1)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let (debut, fin) = bornes_mois(terme.year(), terme.month())?;
        let charge = match charger(&mut tx, etab, a.1, &matricule, debut, fin).await? {
            Ok(Some(c)) => c,
            Ok(None) => return Err(conflit("aucun contrat à la fin de la période")),
            Err(m) => {
                return Err(EntDbError::ConflitDossierDetail(format!(
                    "dossier incomplet : {m}"
                )))
            }
        };
        let r = referentiel_a(&mut tx, etab, employeur, terme).await?;
        let v = |code: &str, cle: &str| r.get(code, cle).map(|x| x.valeur);
        let (Some(annuelles), Some(plein), Some(maj)) = (
            v("annualisation_heures_annuelles", ""),
            v("heures_temps_plein_mensuelles", ""),
            v("majoration_hs", "tranche_1"),
        ) else {
            return Err(conflit(
                "valeurs non validées au référentiel (annualisation_heures_annuelles, heures_temps_plein_mensuelles, majoration_hs)",
            ));
        };
        let contrat = charge.entrees.contrat_heures_centiemes;
        let dues = proratiser_periode(
            paie::annualisation::heures_dues(annuelles, contrat, plein),
            a.2,
            terme,
        );
        // Les heures déjà payées au fil des mois ne se paient pas une seconde fois à la régularisation.
        let payees: i64 = sqlx::query_scalar(
            "SELECT COALESCE(sum(v.quantite), 0)::BIGINT / 10 FROM ent_rh_variable v \
               JOIN ent_rh_periode p ON p.etablissement_id = v.etablissement_id AND p.id = v.periode_id AND p.etat = 'arretee' \
               JOIN ent_rh_heure h ON h.etablissement_id = v.etablissement_id AND h.id = v.source_id \
              WHERE v.etablissement_id = $1 AND v.salarie_id = $2 AND v.source_type = 'rh_heure' AND v.etat = 'validee' \
                AND h.le BETWEEN $3 AND $4",
        )
        .bind(etab)
        .bind(a.1)
        .bind(a.2)
        .bind(terme)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let taux = paie::annualisation::taux_horaire(charge.entrees.salaire_base_centimes, contrat);
        let (sens, ecart, montant) = paie::annualisation::regularisation(
            (s.heures_effectuees_centiemes - payees).max(0),
            dues,
            taux,
            maj,
        );
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_paie_regularisation (id, etablissement_id, annualisation_id, heures_effectuees_centiemes, \
             heures_dues_centiemes, taux_horaire_centimes, majoration_pm, sens, ecart_centiemes, montant_centimes, calcule_par, calcule_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
        )
        .bind(id)
        .bind(etab)
        .bind(annualisation)
        .bind(s.heures_effectuees_centiemes)
        .bind(dues)
        .bind(taux)
        .bind(maj)
        .bind(sens.code())
        .bind(ecart)
        .bind(montant)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "regularisation_calculee",
            Some(a.1),
            Some(id),
            Some(sens.code()),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(RegularisationDto {
            id,
            annualisation_id: annualisation,
            heures_effectuees_centiemes: s.heures_effectuees_centiemes,
            heures_dues_centiemes: dues,
            taux_horaire_centimes: taux,
            majoration_pm: maj,
            sens: sens.code().to_string(),
            ecart_centiemes: ecart,
            montant_centimes: montant,
            calcule_le: maintenant,
        })
    }

    /// Les régularisations d'une période (`paie.bulletins.lire`), la plus récente d'abord ; jamais pour soi.
    pub async fn paie_regularisations_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        annualisation: Uuid,
    ) -> Result<Vec<RegularisationDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieBulletinsLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let sal: Option<Uuid> = sqlx::query_scalar(
            "SELECT salarie_id FROM ent_paie_annualisation WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(annualisation)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let sal = sal.ok_or_else(introuvable)?;
        if est_moi(&mut tx, etab, actor, sal).await? {
            return Err(introuvable());
        }
        let l: Vec<LigneRegularisation> = sqlx::query_as(
            "SELECT id, annualisation_id, heures_effectuees_centiemes, heures_dues_centiemes, taux_horaire_centimes, majoration_pm, \
                    sens, ecart_centiemes, montant_centimes, calcule_le \
               FROM ent_paie_regularisation WHERE etablissement_id = $1 AND annualisation_id = $2 ORDER BY calcule_le DESC, id",
        )
        .bind(etab)
        .bind(annualisation)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(regularisation_dto).collect())
    }
}
