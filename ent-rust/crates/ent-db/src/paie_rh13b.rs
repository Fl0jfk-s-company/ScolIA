//! Socle 49 (paie), lot RH13b : indemnité de congés payés et provision (`docs/socles/49_PAIE.md` ; R-RH59, K-RH8, R-RH41).
//!
//! * **Indemnité de congés** : comparaison du maintien de salaire et du dixième de la rémunération brute de la période de référence
//!   (juin à mai), le plus favorable est retenu (art. L3141-24). Le calcul est conservé en ajout seul.
//! * **Provision** de congés payés et de charges d'un employeur à une date, **agrégée** (aucune ligne par personne), en ajout seul.
//! * Valeurs lues au référentiel validé : une valeur non validée refuse le calcul. Jamais pour sa propre paie.
//! * Non couvert ici : annualisation (lissage de la rémunération), solde de tout compte des congés (lot RH19b).

use crate::internat_nuit::{conflit, db, refus};
use crate::paie_rh1::journaliser_detail;
use crate::paie_rh12::referentiel_a;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use domain_eleve::paie_rh::{convertir_conges, CONGES_OUVRABLES};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_paie as paie;
use ent_types::paie_rh13b::*;
use sqlx::PgConnection;
use uuid::Uuid;

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

pub(crate) async fn est_moi(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    salarie: Uuid,
) -> Result<bool, EntDbError> {
    crate::paie_rh3b::est_soi_meme(conn, etab, salarie, actor).await
}

/// Dernier salaire mensuel de base d'un salarié, lu sur son bulletin validé le plus récent jusqu'à `au`.
async fn salaire_mensuel(
    conn: &mut PgConnection,
    etab: Uuid,
    salarie: Uuid,
    annee: i32,
    mois: u32,
) -> Result<Option<i64>, EntDbError> {
    sqlx::query_scalar(
        "SELECT b.salaire_base_centimes FROM ent_paie_bulletin b JOIN ent_paie_calcul k \
           ON k.etablissement_id = b.etablissement_id AND k.id = b.calcul_id \
          WHERE b.etablissement_id = $1 AND b.salarie_id = $2 AND k.etat = 'valide' \
            AND (k.annee, k.mois) <= ($3, $4) ORDER BY k.annee DESC, k.mois DESC LIMIT 1",
    )
    .bind(etab)
    .bind(salarie)
    .bind(annee)
    .bind(mois as i32)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)
}

type LigneIndemnite = (
    Uuid,
    Uuid,
    NaiveDate,
    NaiveDate,
    i64,
    i64,
    i64,
    i64,
    i64,
    String,
);

fn indemnite_dto(l: LigneIndemnite) -> IndemniteCongesDto {
    IndemniteCongesDto {
        id: l.0,
        salarie_id: l.1,
        ref_debut: l.2,
        ref_fin: l.3,
        brut_reference_centimes: l.4,
        jours_pris_milli: l.5,
        maintien_centimes: l.6,
        dixieme_centimes: l.7,
        retenu_centimes: l.8,
        base_retenue: l.9,
    }
}

const COLONNES: &str = "id, salarie_id, ref_debut, ref_fin, brut_reference_centimes, jours_pris_milli, maintien_centimes, \
    dixieme_centimes, retenu_centimes, base_retenue";

impl PgEnt {
    /// Calcule l'indemnité de congés d'un salarié (`paie.calculer`) ; jamais pour sa propre paie ; conservée en ajout seul.
    pub async fn paie_indemnite_conges_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        salarie: Uuid,
        s: &CalculerIndemniteCongesBody,
        maintenant: DateTime<Utc>,
    ) -> Result<IndemniteCongesDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieCalculer)
            .await?;
        if !(2000..=2200).contains(&s.annee_reference)
            || !(1..=100_000).contains(&s.jours_pris_milli)
        {
            return Err(refus("année de référence ou jours pris hors bornes"));
        }
        let debut = NaiveDate::from_ymd_opt(s.annee_reference, 6, 1)
            .ok_or_else(|| refus("année invalide"))?;
        let fin = NaiveDate::from_ymd_opt(s.annee_reference + 1, 5, 31)
            .ok_or_else(|| refus("année invalide"))?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let sal: Option<Uuid> = sqlx::query_scalar(
            "SELECT employeur_id FROM ent_rh_salarie WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(salarie)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let employeur = sal.ok_or_else(introuvable)?;
        if est_moi(&mut tx, etab, actor, salarie).await? {
            return Err(EntDbError::Forbidden);
        }
        let brut: Option<i64> = sqlx::query_scalar(
            "SELECT sum(b.brut_centimes)::BIGINT FROM ent_paie_bulletin b JOIN ent_paie_calcul k \
               ON k.etablissement_id = b.etablissement_id AND k.id = b.calcul_id \
              WHERE b.etablissement_id = $1 AND b.salarie_id = $2 AND k.etat = 'valide' \
                AND make_date(k.annee, k.mois, 1) BETWEEN $3 AND $4",
        )
        .bind(etab)
        .bind(salarie)
        .bind(debut)
        .bind(fin)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let Some(brut) = brut else {
            return Err(conflit(
                "aucun bulletin validé sur la période de référence (juin à mai) : indemnité non calculable",
            ));
        };
        let Some(mensuel) = salaire_mensuel(
            &mut tx,
            etab,
            salarie,
            chrono::Datelike::year(&fin),
            chrono::Datelike::month(&fin),
        )
        .await?
        else {
            return Err(conflit(
                "aucun bulletin validé : salaire de référence inconnu",
            ));
        };
        let r = referentiel_a(&mut tx, etab, employeur, fin).await?;
        let v = |code: &str| r.get(code, "").map(|x| x.valeur);
        let (Some(taux), Some(droit), Some(div)) = (
            v("cp_taux_dixieme"),
            v("cp_jours_droit_annuel"),
            v("cp_diviseur_jour_ouvrable"),
        ) else {
            return Err(conflit(
                "valeurs des congés payés non validées au référentiel (cp_taux_dixieme, cp_jours_droit_annuel, cp_diviseur_jour_ouvrable)",
            ));
        };
        // Le référentiel est en jours ouvrables : en décompte ouvré, les jours pris sont ramenés à leur équivalent (6/5).
        let (_, mode) = crate::paie_rh3b::mode_conges(&mut tx, etab, salarie).await?;
        let jours_ouvrables = convertir_conges(s.jours_pris_milli, &mode, CONGES_OUVRABLES);
        let i = paie::conges::indemnite_conges(brut, taux, droit, jours_ouvrables, mensuel, div);
        let base = match i.base {
            paie::conges::BaseIndemnite::Maintien => "maintien",
            paie::conges::BaseIndemnite::Dixieme => "dixieme",
        };
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_paie_cp_indemnite (id, etablissement_id, salarie_id, ref_debut, ref_fin, brut_reference_centimes, \
             jours_pris_milli, maintien_centimes, dixieme_centimes, retenu_centimes, base_retenue, calcule_par, calcule_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
        )
        .bind(id)
        .bind(etab)
        .bind(salarie)
        .bind(debut)
        .bind(fin)
        .bind(brut)
        .bind(s.jours_pris_milli)
        .bind(i.maintien_centimes)
        .bind(i.dixieme_centimes)
        .bind(i.retenu_centimes)
        .bind(base)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "indemnite_conges_calculee",
            Some(salarie),
            Some(id),
            Some(base),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(IndemniteCongesDto {
            id,
            salarie_id: salarie,
            ref_debut: debut,
            ref_fin: fin,
            brut_reference_centimes: brut,
            jours_pris_milli: s.jours_pris_milli,
            maintien_centimes: i.maintien_centimes,
            dixieme_centimes: i.dixieme_centimes,
            retenu_centimes: i.retenu_centimes,
            base_retenue: base.to_string(),
        })
    }

    /// Les calculs d'indemnité de congés d'un salarié (`paie.bulletins.lire`), le plus récent d'abord ; jamais pour soi.
    pub async fn paie_indemnites_conges_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        salarie: Uuid,
    ) -> Result<Vec<IndemniteCongesDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieBulletinsLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if est_moi(&mut tx, etab, actor, salarie).await? {
            return Err(introuvable());
        }
        let l: Vec<LigneIndemnite> = sqlx::query_as(&format!(
            "SELECT {COLONNES} FROM ent_paie_cp_indemnite WHERE etablissement_id = $1 AND salarie_id = $2 ORDER BY calcule_le DESC, id"
        ))
        .bind(etab)
        .bind(salarie)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(indemnite_dto).collect())
    }

    /// Calcule et conserve la provision de congés payés d'un employeur à une date (`paie.calculer`) : soldes du compteur `cp`
    /// valorisés au dernier salaire validé, plus les charges au taux donné. Agrégée : le résultat ne dit rien d'une personne.
    pub async fn paie_provision_conges_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        employeur: Uuid,
        s: &CalculerProvisionBody,
        maintenant: DateTime<Utc>,
    ) -> Result<ProvisionCongesDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieCalculer)
            .await?;
        if !(0..=1_000_000).contains(&s.taux_charges_pm) {
            return Err(refus("taux de charges hors bornes"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if s.au > crate::paie_rh3b::jour_etab(&mut tx, etab, maintenant).await? {
            return Err(refus("date de provision dans le futur"));
        }
        let existe: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_rh_employeur WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(employeur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if existe.is_none() {
            return Err(introuvable());
        }
        let r = referentiel_a(&mut tx, etab, employeur, s.au).await?;
        let Some(div) = r.get("cp_diviseur_jour_ouvrable", "").map(|x| x.valeur) else {
            return Err(conflit(
                "valeur cp_diviseur_jour_ouvrable non validée au référentiel",
            ));
        };
        let soldes: Vec<(Uuid, i64)> = sqlx::query_as(
            "SELECT s.id, COALESCE(sum(m.quantite_milli), 0)::BIGINT \
               FROM ent_rh_salarie s \
               JOIN ent_rh_compteur_type t ON t.etablissement_id = s.etablissement_id AND t.code = 'cp' \
               LEFT JOIN ent_rh_compteur_mvt m ON m.etablissement_id = s.etablissement_id AND m.salarie_id = s.id \
                    AND m.type_id = t.id AND m.date_mvt <= $3 \
              WHERE s.etablissement_id = $1 AND s.employeur_id = $2 \
                AND NOT EXISTS (SELECT 1 FROM ent_paie_solde_sortie o WHERE o.etablissement_id = s.etablissement_id \
                      AND o.salarie_id = s.id AND o.annule_le IS NULL AND o.fin_le <= $3 \
                      AND NOT EXISTS (SELECT 1 FROM ent_rh_contrat n WHERE n.etablissement_id = s.etablissement_id \
                            AND n.salarie_id = s.id AND n.du > o.fin_le AND n.etat IN ('signe', 'en_cours'))) \
              GROUP BY s.id",
        )
        .bind(etab)
        .bind(employeur)
        .bind(s.au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        use chrono::Datelike;
        let (mut nb, mut jours, mut indemnites, mut charges) = (0i32, 0i64, 0i64, 0i64);
        for (salarie, solde) in soldes {
            if solde <= 0 {
                continue;
            }
            let Some(mensuel) =
                salaire_mensuel(&mut tx, etab, salarie, s.au.year(), s.au.month()).await?
            else {
                return Err(conflit(
                    "un salarié avec des congés à solde positif n'a aucun bulletin validé : provision non valorisable",
                ));
            };
            let (_, mode) = crate::paie_rh3b::mode_conges(&mut tx, etab, salarie).await?;
            let ouvrables = convertir_conges(solde, &mode, CONGES_OUVRABLES);
            let (i, c) = paie::conges::provision(ouvrables, mensuel, div, s.taux_charges_pm);
            nb += 1;
            jours += solde;
            indemnites += i;
            charges += c;
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_paie_provision_cp (id, etablissement_id, employeur_id, au, nb_salaries, jours_milli, indemnites_centimes, \
             taux_charges_pm, charges_centimes, calcule_par, calcule_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
        )
        .bind(id)
        .bind(etab)
        .bind(employeur)
        .bind(s.au)
        .bind(nb)
        .bind(jours)
        .bind(indemnites)
        .bind(s.taux_charges_pm)
        .bind(charges)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "provision_cp_calculee",
            None,
            Some(id),
            Some(&format!("{nb}_salaries")),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(ProvisionCongesDto {
            id,
            employeur_id: employeur,
            au: s.au,
            nb_salaries: nb,
            jours_milli: jours,
            indemnites_centimes: indemnites,
            taux_charges_pm: s.taux_charges_pm,
            charges_centimes: charges,
            calcule_le: maintenant,
        })
    }

    /// Les provisions conservées d'un employeur (`paie.bulletins.lire`), la plus récente d'abord. Agrégées.
    pub async fn paie_provisions_conges_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        employeur: Uuid,
    ) -> Result<Vec<ProvisionCongesDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieBulletinsLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, NaiveDate, i32, i64, i64, i64, i64, DateTime<Utc>)> = sqlx::query_as(
            "SELECT id, au, nb_salaries, jours_milli, indemnites_centimes, taux_charges_pm, charges_centimes, calcule_le \
               FROM ent_paie_provision_cp WHERE etablissement_id = $1 AND employeur_id = $2 ORDER BY au DESC, calcule_le DESC",
        )
        .bind(etab)
        .bind(employeur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|x| ProvisionCongesDto {
                id: x.0,
                employeur_id: employeur,
                au: x.1,
                nb_salaries: x.2,
                jours_milli: x.3,
                indemnites_centimes: x.4,
                taux_charges_pm: x.5,
                charges_centimes: x.6,
                calcule_le: x.7,
            })
            .collect())
    }
}
