//! Socle 49 (paie), lot RH16 : opposition au bulletin électronique, archive des bulletins (au départ) et mentions de
//! l'employeur. Le salarié est retrouvé par sa session ; la gestionnaire de paie (`paie.calculer`) jamais pour elle-même.
//! L'archive contient le prélèvement à la source : ni la direction ni `paie.bulletins.lire` ne l'obtiennent (R-RH58).

use crate::documents_zip::EcrivainZip;
use crate::internat_nuit::{conflit, db, refus};
use crate::paie_rh1::journaliser_detail;
use crate::paie_rh13a::{est_moi, introuvable};
use crate::paie_rh16::mes_fiches;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Utc};
use ent_auth::Action;
use ent_types::paie_rh16::{MentionsEmployeurBody, OppositionBulletinDto};
use uuid::Uuid;

async fn lire_opposition(
    tx: &mut TenantTx<'static>,
    etab: Uuid,
    salarie: Uuid,
) -> Result<OppositionBulletinDto, EntDbError> {
    let (opposition, depuis): (bool, Option<DateTime<Utc>>) = sqlx::query_as(
        "SELECT opposition_bulletin_electronique, opposition_le FROM ent_rh_salarie WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(salarie)
    .fetch_one(&mut **tx)
    .await
    .map_err(db)?;
    Ok(OppositionBulletinDto {
        opposition,
        depuis: depuis.filter(|_| opposition),
    })
}

/// Toutes les fiches de salarié choisies, bulletins validés figés, en une archive ZIP.
async fn archive(
    tx: &mut TenantTx<'static>,
    etab: Uuid,
    fiches: &[Uuid],
    maintenant: DateTime<Utc>,
) -> Result<Vec<u8>, EntDbError> {
    let l: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT b.id, b.numero FROM ent_paie_bulletin b \
           JOIN ent_paie_calcul k ON k.etablissement_id = b.etablissement_id AND k.id = b.calcul_id \
          WHERE b.etablissement_id = $1 AND b.salarie_id = ANY($2) AND k.etat = 'valide' ORDER BY k.annee, k.mois, b.numero",
    )
    .bind(etab)
    .bind(fiches)
    .fetch_all(&mut **tx)
    .await
    .map_err(db)?;
    if l.is_empty() {
        return Err(conflit("aucun bulletin validé à archiver"));
    }
    let mut zip = EcrivainZip::nouveau();
    for (id, numero) in l {
        let (pdf, _) = crate::paie_bulletin_fige::figer(tx, etab, id, maintenant).await?;
        let nom: String = numero
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        zip.ajouter(&format!("bulletin-{nom}.pdf"), &pdf)
            .map_err(|_| conflit("archive impossible à composer"))?;
    }
    Ok(zip.terminer())
}

impl PgEnt {
    /// « Mon choix » sur le bulletin électronique.
    pub async fn rh_mon_opposition_a(
        &self,
        etab: Uuid,
        actor: Uuid,
    ) -> Result<OppositionBulletinDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let fiches = mes_fiches(&mut tx, etab, actor).await?;
        let salarie = fiches[0];
        let o = lire_opposition(&mut tx, etab, salarie).await?;
        tx.commit().await.map_err(db)?;
        Ok(o)
    }

    /// Pose ou lève mon opposition (réversible, journalisée ; sans effet si rien ne change).
    pub async fn rh_definir_mon_opposition_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        opposition: bool,
        maintenant: DateTime<Utc>,
    ) -> Result<OppositionBulletinDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let fiches = mes_fiches(&mut tx, etab, actor).await?;
        let salarie = fiches[0];
        let n = sqlx::query(
            "UPDATE ent_rh_salarie SET opposition_bulletin_electronique = $3, opposition_le = CASE WHEN $3 THEN $4::timestamptz END, modifie_le = $4 \
             WHERE etablissement_id = $1 AND id = ANY($2) AND opposition_bulletin_electronique <> $3",
        )
        .bind(etab)
        .bind(&fiches)
        .bind(opposition)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n > 0 {
            let geste = if opposition {
                "bulletin_opposition_posee"
            } else {
                "bulletin_opposition_levee"
            };
            journaliser_detail(
                &mut tx,
                etab,
                actor,
                geste,
                Some(salarie),
                None,
                None,
                maintenant,
            )
            .await?;
        }
        let o = lire_opposition(&mut tx, etab, salarie).await?;
        tx.commit().await.map_err(db)?;
        Ok(o)
    }

    /// L'archive de mes bulletins (à emporter au départ).
    pub async fn rh_mon_archive_bulletins_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<u8>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let fiches = mes_fiches(&mut tx, etab, actor).await?;
        let salarie = fiches[0];
        let z = archive(&mut tx, etab, &fiches, maintenant).await?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "bulletins_archive_lue",
            Some(salarie),
            None,
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(z)
    }

    /// L'archive à remettre à un salarié qui part (`paie.calculer`, jamais la sienne).
    pub async fn paie_archive_bulletins_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        salarie: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<u8>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieCalculer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if est_moi(&mut tx, etab, actor, salarie).await? {
            return Err(introuvable());
        }
        let z = archive(&mut tx, etab, &[salarie], maintenant).await?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "bulletins_archive_lue",
            Some(salarie),
            None,
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(z)
    }

    /// Adresse et code APE de l'employeur, portés au bulletin (`paie.calculer`).
    pub async fn paie_employeur_mentions_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        employeur: Uuid,
        s: &MentionsEmployeurBody,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieCalculer)
            .await?;
        let adresse = s.adresse.trim();
        if !(5..=300).contains(&adresse.chars().count()) || adresse.chars().any(char::is_control) {
            return Err(refus("adresse : 5 à 300 caractères sur une ligne"));
        }
        let ape = s.code_ape.trim();
        let o = ape.as_bytes();
        if !(o.len() == 6
            && o[..2].iter().all(u8::is_ascii_digit)
            && o[2] == b'.'
            && o[3..5].iter().all(u8::is_ascii_digit)
            && o[5].is_ascii_uppercase())
        {
            return Err(refus("code APE : forme 85.31Z"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_rh_employeur SET adresse = $3, code_ape = $4, modifie_le = $5 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(employeur)
        .bind(adresse)
        .bind(ape)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "employeur_mentions_definies",
            None,
            Some(employeur),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}
