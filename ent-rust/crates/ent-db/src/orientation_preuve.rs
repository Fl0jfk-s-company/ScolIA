//! Nouvelle identification forte avant d'accepter, de contester ou de retirer un appel (§28 C) : un défi WebAuthn par geste,
//! sur le modèle de la signature des documents. Une session ouverte, même par passkey, ne suffit pas.

use ent_auth::PublicKeyCredential;
use ent_types::orientation::{DefiOrientationDto, PreuvePasskeyDto};
use sqlx::Row;
use uuid::Uuid;

use crate::internat_nuit::{db, refus};
use crate::passkey_repo::{CounterOutcome, PgPasskeyRepo};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

const DUREE_MIN: i32 = 5;

fn infra() -> EntDbError {
    EntDbError::Domain(domain_eleve::DomainError::Infrastructure)
}

impl PgEnt {
    pub(crate) async fn orn_defi_creer(
        &self,
        etab: Uuid,
        fiche: Uuid,
        decision: Uuid,
        geste: &str,
        acteur: Uuid,
    ) -> Result<DefiOrientationDto, EntDbError> {
        let passkeys = PgPasskeyRepo::new(self.pool().clone())
            .list_passkeys(acteur)
            .await
            .map_err(|_| infra())?;
        if passkeys.is_empty() {
            return Err(refus(
                "aucune passkey enregistrée : ajoutez-en une dans « Sécurité du compte », ou remettez votre réponse signée au secrétariat",
            ));
        }
        let (rcr, etat) = self.passkey_engine()?.start_authentication(&passkeys)?;
        let options = serde_json::to_value(&rcr).map_err(|_| infra())?;
        let etat = serde_json::to_string(&etat).map_err(|_| infra())?;
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("INSERT INTO orn_defi (id, etablissement_id, fiche_id, decision_id, geste, demande_par, etat_webauthn, expire_le) \
             VALUES ($1,$2,$3,$4,$5,$6,$7, now() + make_interval(mins => $8))")
            .bind(id).bind(etab).bind(fiche).bind(decision).bind(geste).bind(acteur).bind(etat).bind(DUREE_MIN)
            .execute(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(DefiOrientationDto {
            defi_id: id,
            options,
        })
    }

    /// Vérifie l'assertion. Le défi est **brûlé avant** toute vérification : un rejeu échoue toujours.
    pub(crate) async fn orn_defi_consommer(
        &self,
        etab: Uuid,
        fiche: Uuid,
        decision: Uuid,
        geste: &str,
        acteur: Uuid,
        preuve: Option<PreuvePasskeyDto>,
    ) -> Result<(), EntDbError> {
        let preuve = preuve.ok_or_else(|| refus("confirmez ce geste avec votre passkey"))?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d = sqlx::query("UPDATE orn_defi SET consomme_le = now() WHERE etablissement_id = $1 AND id = $2 AND demande_par = $3 \
              AND fiche_id = $4 AND decision_id = $5 AND geste = $6 AND consomme_le IS NULL AND expire_le > now() RETURNING etat_webauthn")
            .bind(etab).bind(preuve.defi_id).bind(acteur).bind(fiche).bind(decision).bind(geste)
            .fetch_optional(&mut *tx).await.map_err(db)?
            .ok_or_else(|| refus("la confirmation a expiré ou a déjà servi : recommencez"))?;
        tx.commit().await.map_err(db)?;
        let etat: ent_auth::PasskeyAuthentication =
            serde_json::from_str(&d.get::<String, _>("etat_webauthn"))
                .map_err(|_| EntDbError::Passkey(ent_auth::PasskeyError::BadState))?;
        let credential: PublicKeyCredential = serde_json::from_value(preuve.credential.clone())
            .map_err(|_| EntDbError::Passkey(ent_auth::PasskeyError::AuthFinish))?;
        let resultat = self
            .passkey_engine()?
            .finish_authentication(&credential, &etat)?;
        match PgPasskeyRepo::new(self.pool().clone())
            .apply_authentication(&resultat)
            .await
            .map_err(|_| infra())?
        {
            CounterOutcome::Regressed { .. } => {
                return Err(EntDbError::Passkey(
                    ent_auth::PasskeyError::PossibleCompromise,
                ))
            }
            CounterOutcome::Unknown => {
                return Err(EntDbError::Passkey(ent_auth::PasskeyError::AuthFinish))
            }
            CounterOutcome::Updated | CounterOutcome::Unchanged => {}
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("UPDATE orn_defi SET assertion = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(preuve.defi_id)
            .bind(&preuve.credential)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)
    }
}
