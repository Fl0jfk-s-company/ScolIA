//! Socle 47, lot PI5 : destinataires externes des exports (IND-276), signalement d'un chiffre qui permettrait de reconnaître
//! quelqu'un (IND-296, 297) et journal des consultations. Droit de traitement : `pilotage.parametrer`.

use chrono::{DateTime, Utc};
use ent_auth::Action;
use uuid::Uuid;

use crate::internat_nuit::{db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct Destinataire {
    pub id: Uuid,
    pub libelle: String,
    pub base_legale: String,
}

#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct Signalement {
    pub id: Uuid,
    pub indicateur_code: String,
    pub motif: String,
    pub signale_le: DateTime<Utc>,
    pub reponse: Option<String>,
}

#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct Consultation {
    pub auteur: String,
    pub intention: String,
    pub refusee: bool,
    pub cree_le: DateTime<Utc>,
}

impl PgEnt {
    async fn pia_exiger(&self, etab: Uuid, acteur: Uuid, role: &str, action: Action) -> Result<(), EntDbError> {
        if self.a_action_etablissement(etab, acteur, role, action).await? {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// La liste fermée, lue par qui exporte ou règle.
    pub async fn pilotage_destinataires(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<Vec<Destinataire>, EntDbError> {
        if !self.a_action_etablissement(etab, acteur, role, Action::PilotageParametrer).await? {
            self.pia_exiger(etab, acteur, role, Action::PilotageExporter).await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as("SELECT id, libelle, base_legale FROM pil_destinataire WHERE etablissement_id = $1 AND retire_le IS NULL ORDER BY libelle")
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)
    }

    pub async fn pilotage_destinataire_ajouter(&self, etab: Uuid, acteur: Uuid, role: &str, libelle: &str, base_legale: &str) -> Result<(), EntDbError> {
        self.pia_exiger(etab, acteur, role, Action::PilotageParametrer).await?;
        let (libelle, base) = (libelle.trim(), base_legale.trim());
        if !(1..=160).contains(&libelle.chars().count()) || !(1..=300).contains(&base.chars().count()) {
            return Err(refus("le destinataire et sa base légale sont requis"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("INSERT INTO pil_destinataire (id, etablissement_id, libelle, base_legale) VALUES ($1,$2,$3,$4)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(libelle)
            .bind(base)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    pub async fn pilotage_destinataire_retirer(&self, etab: Uuid, acteur: Uuid, role: &str, id: Uuid) -> Result<(), EntDbError> {
        self.pia_exiger(etab, acteur, role, Action::PilotageParametrer).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE pil_destinataire SET retire_le = now() WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        if n == 0 {
            return Err(EntDbError::Domain(domain_eleve::DomainError::NotFound));
        }
        tx.commit().await.map_err(db)
    }

    /// Tout lecteur du pilotage signale un chiffre qui permettrait de reconnaître quelqu'un.
    pub async fn pilotage_signaler(&self, etab: Uuid, acteur: Uuid, role: &str, code: &str, motif: &str) -> Result<(), EntDbError> {
        self.pia_exiger(etab, acteur, role, Action::PilotageLire).await?;
        let motif = motif.trim();
        if !(1..=500).contains(&motif.chars().count()) || !self.pilotage_catalogue(etab, acteur, role).await?.iter().any(|i| i.code == code) {
            return Err(refus("indiquez l'indicateur et ce qui vous inquiète (500 caractères au plus)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("INSERT INTO pil_signalement (id, etablissement_id, indicateur_code, motif, signale_par) VALUES ($1,$2,$3,$4,$5)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(code)
            .bind(motif)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let jour = domain_eleve::horloge::jour_paris();
        let comptes = crate::acces_controle::comptes_avec_action(self, &mut tx, etab, jour, Action::PilotageParametrer).await?;
        let id = Uuid::new_v4();
        crate::notif_modules::notifier_comptes(
            &mut tx,
            &crate::notif_modules::Avis {
                etablissement_id: etab,
                kind: "pilotage.signalement",
                titre: "Un chiffre du pilotage est signalé",
                corps: "Quelqu'un pense qu'un chiffre permet de reconnaître une personne : voyez les signalements.",
                eleve_id: None,
                objet_id: id,
                cle: format!("pilotage.signalement:{id}"),
            },
            &comptes,
        )
        .await?;
        tx.commit().await.map_err(db)
    }

    pub async fn pilotage_signalements(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<Vec<Signalement>, EntDbError> {
        self.pia_exiger(etab, acteur, role, Action::PilotageParametrer).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as(
            "SELECT id, indicateur_code, motif, signale_le, reponse FROM pil_signalement WHERE etablissement_id = $1 \
              ORDER BY (traite_le IS NULL) DESC, signale_le DESC LIMIT 200",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)
    }

    pub async fn pilotage_signalement_traiter(&self, etab: Uuid, acteur: Uuid, role: &str, id: Uuid, reponse: &str) -> Result<(), EntDbError> {
        self.pia_exiger(etab, acteur, role, Action::PilotageParametrer).await?;
        let reponse = reponse.trim();
        if !(1..=500).contains(&reponse.chars().count()) {
            return Err(refus("dites ce qui a été décidé (500 caractères au plus)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("UPDATE pil_signalement SET reponse = $3, traite_par = $4, traite_le = now() WHERE etablissement_id = $1 AND id = $2 AND traite_le IS NULL")
            .bind(etab)
            .bind(id)
            .bind(reponse)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// Qui a consulté le pilotage : jamais les valeurs ni les noms d'élèves.
    pub async fn pilotage_consultations(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<Vec<Consultation>, EntDbError> {
        self.pia_exiger(etab, acteur, role, Action::PilotageParametrer).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as(&format!(
            "SELECT {auteur} AS auteur, x.intention, x.refusee, x.cree_le FROM ent_pil_consultation x \
              WHERE x.etablissement_id = $1 ORDER BY x.cree_le DESC LIMIT 200",
            auteur = crate::pilotage_pi5::NOM_AUTEUR
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)
    }
}
