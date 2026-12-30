//! Socle 49 (paie), lot RH2d : **consommation du lien d'embauche** par le futur salarié (sans compte).
//!
//! * le jeton `etablissement.secret` (256 bits) fait foi ; seule son empreinte est en base ; expirant, à usage unique ;
//! * sans jeton valide, rien n'est lisible : même refus pour mal formé, inconnu, expiré ou déjà utilisé ;
//! * le porteur ne voit que le nom de l'établissement, son prénom et l'échéance ; il dépose ses coordonnées et la personne à
//!   prévenir (ni NIR, ni IBAN, ni pièce), ce qui **consomme** le lien dans la même transaction ;
//! * la gestion relit la réponse (`rh.dossier.gerer` ou `rh.dossier.lire`), lecture journalisée.

use crate::internat_nuit::{db, refus};
use crate::paie_rh1::journaliser_detail;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Utc};
use ent_auth::Action;
use ent_types::paie_rh::*;
use sha2::{Digest, Sha256};
use uuid::Uuid;

fn invalide() -> EntDbError {
    refus("lien invalide, expiré ou déjà utilisé")
}

/// (établissement, empreinte du secret) d'un jeton bien formé.
fn lire_jeton(jeton: &str) -> Result<(Uuid, String), EntDbError> {
    let (e, secret) = jeton.split_once('.').ok_or_else(invalide)?;
    let etab = Uuid::parse_str(e).map_err(|_| invalide())?;
    if secret.len() != 64 || !secret.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(invalide());
    }
    let empreinte = Sha256::digest(secret.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Ok((etab, empreinte))
}

fn champ(v: &Option<String>, max: usize) -> Result<Option<String>, EntDbError> {
    let Some(t) = v.as_deref().map(str::trim).filter(|t| !t.is_empty()) else {
        return Ok(None);
    };
    if t.chars().count() > max || t.chars().any(|c| c.is_control() && c != '\n') {
        return Err(refus(
            "un champ est trop long ou contient des caractères interdits",
        ));
    }
    Ok(Some(t.to_string()))
}

impl PgEnt {
    /// Ce que voit le porteur d'un lien valide. Ne consomme rien.
    pub async fn rh_embauche_consulter(
        &self,
        jeton: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<EmbaucheAccueilDto, EntDbError> {
        let (etab, empreinte) = lire_jeton(jeton)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<(String, String, DateTime<Utc>)> = sqlx::query_as(
            "SELECT e.raison_sociale, coalesce(p.prenom, ''), l.expire_le FROM ent_rh_embauche_lien l \
               JOIN ent_rh_salarie s ON s.etablissement_id = l.etablissement_id AND s.id = l.salarie_id \
               JOIN ent_rh_employeur e ON e.etablissement_id = s.etablissement_id AND e.id = s.employeur_id \
               JOIN ent_agent a ON a.etablissement_id = s.etablissement_id AND a.id = s.agent_id \
               JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id \
              WHERE l.etablissement_id = $1 AND l.jeton_hash = $2 AND l.utilise_le IS NULL AND l.expire_le > $3",
        )
        .bind(etab)
        .bind(empreinte)
        .bind(maintenant)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        r.map(|(etablissement, prenom, expire_le)| EmbaucheAccueilDto {
            etablissement,
            prenom,
            expire_le,
        })
        .ok_or_else(invalide)
    }

    /// Enregistre la réponse et **consomme** le lien, dans une seule transaction.
    pub async fn rh_embauche_repondre(
        &self,
        b: &EmbaucheReponseBody,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let (etab, empreinte) = lire_jeton(&b.jeton)?;
        let telephone = champ(&b.telephone, 30)?;
        let courriel = champ(&b.courriel, 160)?;
        let adresse = champ(&b.adresse, 300)?;
        let urgence_nom = champ(&b.urgence_nom, 120)?;
        let urgence_telephone = champ(&b.urgence_telephone, 30)?;
        if telephone.is_none() && courriel.is_none() && adresse.is_none() {
            return Err(refus("indiquez au moins un moyen de vous joindre"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<(Uuid, Uuid, Uuid)> = sqlx::query_as(
            "UPDATE ent_rh_embauche_lien SET utilise_le = $3 \
              WHERE etablissement_id = $1 AND jeton_hash = $2 AND utilise_le IS NULL AND expire_le > $3 \
          RETURNING id, salarie_id, cree_par_user_id",
        )
        .bind(etab)
        .bind(empreinte)
        .bind(maintenant)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (lien, salarie, emetteur) = r.ok_or_else(invalide)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_embauche_reponse (id, etablissement_id, lien_id, salarie_id, telephone, courriel, adresse, \
                    urgence_nom, urgence_telephone, recu_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(id)
        .bind(etab)
        .bind(lien)
        .bind(salarie)
        .bind(telephone)
        .bind(courriel)
        .bind(adresse)
        .bind(urgence_nom)
        .bind(urgence_telephone)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // Le candidat n'a pas de compte : journalisé au nom de l'émetteur du lien.
        journaliser_detail(
            &mut tx,
            etab,
            emetteur,
            "lien_embauche_utilise",
            Some(salarie),
            Some(lien),
            None,
            maintenant,
        )
        .await?;
        journaliser_detail(
            &mut tx,
            etab,
            emetteur,
            "embauche_reponse_recue",
            Some(salarie),
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Réponses reçues par lien pour un salarié (`rh.dossier.gerer` ou `rh.dossier.lire`), lecture journalisée.
    pub async fn rh_embauche_reponses_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        salarie: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<EmbaucheReponseDto>, EntDbError> {
        if self
            .fin_exiger(etab, actor, role, Action::RhDossierGerer)
            .await
            .is_err()
        {
            self.fin_exiger(etab, actor, role, Action::RhDossierLire)
                .await?;
        }
        type Ligne = (
            DateTime<Utc>,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
        );
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<Ligne> = sqlx::query_as(
            "SELECT recu_le, telephone, courriel, adresse, urgence_nom, urgence_telephone FROM ent_rh_embauche_reponse \
              WHERE etablissement_id = $1 AND salarie_id = $2 ORDER BY recu_le DESC",
        )
        .bind(etab)
        .bind(salarie)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if !l.is_empty() {
            journaliser_detail(
                &mut tx,
                etab,
                actor,
                "embauche_reponses_lues",
                Some(salarie),
                None,
                None,
                maintenant,
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(recu_le, telephone, courriel, adresse, urgence_nom, urgence_telephone)| {
                    EmbaucheReponseDto {
                        recu_le,
                        telephone,
                        courriel,
                        adresse,
                        urgence_nom,
                        urgence_telephone,
                    }
                },
            )
            .collect())
    }
}
