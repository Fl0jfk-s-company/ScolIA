//! Socle 49 (paie), compléments RH6 (RHP-275 : délégation d'une échéance) et RH7 (RHP-266 : attestation trimestrielle santé et
//! sécurité du directeur au président, en comptes agrégés).

use crate::internat_nuit::{conflit, db, refus};
use crate::notifications::{notifier_personne, EnvoiAPlanifier};
use crate::paie_rh1::journaliser;
use crate::paie_rh13a::introuvable;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Months, NaiveDate, Utc};
use ent_auth::Action;
use ent_types::paie_complements::*;
use uuid::Uuid;

impl PgEnt {
    /// L'empreinte d'une DSN, pour y rattacher un retour saisi à l'écran (`paie.dsn.deposer`).
    pub async fn dsn_empreinte_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<String, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieDsnDeposer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e: Option<String> = sqlx::query_scalar(
            "SELECT empreinte FROM ent_dsn_declaration WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        e.ok_or_else(introuvable)
    }

    /// Délègue (ou retire la délégation d') une échéance ouverte (`rh.dossier.gerer`). La personne est prévenue.
    pub async fn rh_deleguer_echeance_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        s: &DeleguerEcheanceBody,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhDossierGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(String, Option<Uuid>)> = sqlx::query_as(
            "SELECT etat, salarie_id FROM ent_rh_echeance WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (etat, salarie) = l.ok_or_else(introuvable)?;
        if etat != "ouverte" {
            return Err(conflit("cette échéance n'est plus ouverte"));
        }
        if let Some(user) = s.user_id {
            let ok: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_agent a JOIN ent_personne p \
                    ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id \
                  WHERE a.etablissement_id = $1 AND p.user_id = $2)",
            )
            .bind(etab)
            .bind(user)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !ok {
                return Err(introuvable());
            }
            // Jamais à l'intéressé : on ne traite pas sa propre échéance.
            if let Some(sal) = salarie {
                if crate::paie_rh3b::est_soi_meme(&mut tx, etab, sal, user).await? {
                    return Err(refus(
                        "l'échéance ne se délègue pas à la personne concernée",
                    ));
                }
            }
        }
        sqlx::query(
            "UPDATE ent_rh_echeance SET delegue_a_user_id = $3, delegue_par_user_id = $4, delegue_le = $5 \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(s.user_id)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if let Some(user) = s.user_id {
            let avis = Uuid::new_v4();
            notifier_personne(
                &mut tx,
                EnvoiAPlanifier {
                    etablissement_id: etab,
                    user_id: user,
                    kind: "rh_echeance_deleguee",
                    titre: "Une échéance vous est confiée",
                    corps: "Une échéance du personnel vous est déléguée : ouvrez les échéances pour la traiter.",
                    eleve_id: None,
                    notification_id: None,
                    source_type: "systeme",
                    source_id: id,
                    cle_dedup: format!("rh_echeance_deleguee:{avis}"),
                    droit_requis: None,
                    regroupable: false,
                    canaux_voulus: &["email", "push"],
                },
                avis,
                maintenant,
            )
            .await?;
        }
        journaliser(
            &mut tx,
            etab,
            actor,
            "echeance_deleguee",
            salarie,
            Some(id),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Les échéances ouvertes qui me sont confiées (aucun droit requis : les miennes seulement).
    pub async fn rh_mes_echeances_deleguees_a(
        &self,
        etab: Uuid,
        actor: Uuid,
    ) -> Result<Vec<EcheanceDelegueeDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, NaiveDate, Option<String>)> = sqlx::query_as(
            "SELECT e.id, e.nature, e.date_echeance, s.matricule FROM ent_rh_echeance e \
               LEFT JOIN ent_rh_salarie s ON s.etablissement_id = e.etablissement_id AND s.id = e.salarie_id \
              WHERE e.etablissement_id = $1 AND e.etat = 'ouverte' AND e.delegue_a_user_id = $2 ORDER BY e.date_echeance, e.id",
        )
        .bind(etab)
        .bind(actor)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, nature, le, matricule)| EcheanceDelegueeDto {
                id,
                nature,
                le,
                matricule,
            })
            .collect())
    }

    pub async fn rh_attestations_sst_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<AttestationSstDto>, EntDbError> {
        if self
            .fin_exiger(etab, actor, role, Action::RhSstGerer)
            .await
            .is_err()
        {
            self.fin_exiger(etab, actor, role, Action::RhRapports)
                .await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        type L = (
            Uuid,
            i32,
            i32,
            Option<NaiveDate>,
            i64,
            i64,
            i64,
            Option<String>,
            DateTime<Utc>,
            Option<DateTime<Utc>>,
        );
        let l: Vec<L> = sqlx::query_as(
            "SELECT id, annee, trimestre, duerp_date, accidents, accidents_non_declares, visites_en_retard, commentaire, \
                    signee_le, recue_le FROM ent_rh_sst_attestation WHERE etablissement_id = $1 \
              ORDER BY annee DESC, trimestre DESC LIMIT 40",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|r| AttestationSstDto {
                id: r.0,
                annee: r.1,
                trimestre: r.2,
                duerp_date: r.3,
                accidents: r.4,
                accidents_non_declares: r.5,
                visites_en_retard: r.6,
                commentaire: r.7,
                signee_le: r.8,
                recue_le: r.9,
            })
            .collect())
    }

    /// Le directeur atteste un trimestre terminé (`rh.sst.gerer`) : les comptes sont lus et figés.
    pub async fn rh_signer_attestation_sst_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &SignerAttestationBody,
        maintenant: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhSstGerer)
            .await?;
        if !(2020..=2200).contains(&s.annee) || !(1..=4).contains(&s.trimestre) {
            return Err(refus("trimestre inconnu"));
        }
        let mois =
            u32::try_from((s.trimestre - 1) * 3 + 1).map_err(|_| refus("trimestre inconnu"))?;
        let debut =
            NaiveDate::from_ymd_opt(s.annee, mois, 1).ok_or_else(|| refus("trimestre inconnu"))?;
        let fin = debut
            .checked_add_months(Months::new(3))
            .ok_or_else(|| refus("trimestre inconnu"))?;
        if maintenant.date_naive() < fin {
            return Err(conflit("le trimestre n'est pas terminé"));
        }
        let commentaire = s
            .commentaire
            .as_deref()
            .map(str::trim)
            .filter(|c| !c.is_empty());
        if commentaire.is_some_and(|c| !(3..=800).contains(&c.chars().count())) {
            return Err(refus("commentaire : 3 à 800 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (duerp, accidents, non_declares, visites): (Option<NaiveDate>, i64, i64, i64) = sqlx::query_as(
            "SELECT (SELECT max(date_effet) FROM ent_rh_duerp_version WHERE etablissement_id = $1 AND date_effet < $3), \
                    (SELECT count(*) FROM ent_rh_accident WHERE etablissement_id = $1 AND survenu_le >= $2 AND survenu_le < $3), \
                    (SELECT count(*) FROM ent_rh_accident WHERE etablissement_id = $1 AND survenu_le < $3 AND NOT benin \
                        AND declaree_le IS NULL), \
                    (SELECT count(*) FROM ent_rh_visite WHERE etablissement_id = $1 AND etat IN ('a_demander', 'demandee') \
                        AND prevue_le < $3)",
        )
        .bind(etab)
        .bind(debut)
        .bind(fin)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_sst_attestation (id, etablissement_id, annee, trimestre, duerp_date, accidents, \
                    accidents_non_declares, visites_en_retard, commentaire, signee_par_user_id, signee_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
        )
        .bind(id)
        .bind(etab)
        .bind(s.annee)
        .bind(s.trimestre)
        .bind(duerp)
        .bind(accidents)
        .bind(non_declares)
        .bind(visites)
        .bind(commentaire)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(ref d) if d.code().as_deref() == Some("23505") => {
                conflit("ce trimestre est déjà attesté")
            }
            e => db(e),
        })?;
        journaliser(
            &mut tx,
            etab,
            actor,
            "attestation_sst_signee",
            None,
            Some(id),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Le président (`rh.rapports`) accuse réception ; jamais celui qui a signé.
    pub async fn rh_recevoir_attestation_sst_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhRapports)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(Uuid, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT signee_par_user_id, recue_le FROM ent_rh_sst_attestation WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (signataire, recue) = l.ok_or_else(introuvable)?;
        if recue.is_some() {
            return Err(conflit("la réception est déjà enregistrée"));
        }
        if crate::individu::meme_individu(&mut tx, etab, signataire, actor).await? {
            return Err(conflit(
                "la personne qui a signé ne peut pas en accuser réception",
            ));
        }
        sqlx::query("UPDATE ent_rh_sst_attestation SET recue_par_user_id = $3, recue_le = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(actor)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            actor,
            "attestation_sst_recue",
            None,
            Some(id),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}
