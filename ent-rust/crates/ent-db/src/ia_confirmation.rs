//! Socle 30 (assistant IA), lot CH3b : confirmation, re-vérification et exécution d'un brouillon d'action.
//!
//! **La confirmation n'est pas une capacité de l'assistant** : elle n'est pas au registre et le modèle ne peut pas l'appeler. Seule la
//! personne qui a vu l'aperçu confirme, par une route sans paramètre (R-CH18). Ordre, dans **une seule transaction** :
//! 1. droits relus maintenant (`ia.utiliser`, assistant activé, droit de la commande) ;
//! 2. le brouillon est celui de la personne (auteur), `propose`, non échu (échu : il passe `expire`, rien ne s'exécute) ;
//! 3. niveau N3 : session ouverte par passkey ;
//! 4. **re-simulation** de la commande sur l'état réel : si l'empreinte a changé, `refuse_reverification` et un nouvel aperçu, rien n'est exécuté ;
//! 5. exécution par la commande du socle **dans la même transaction** que le brouillon, le journal métier (`origine = assistant:<id>`)
//!    et le journal de l'IA ; clé d'idempotence = identifiant du brouillon (un brouillon `execute` ne s'exécute jamais deux fois).
//!
//! Un échec d'exécution annule la transaction (aucun fait partiel) puis le brouillon passe `echec`, avec sa trace.

use std::future::Future;
use std::pin::Pin;

use crate::brouillons::{charger, ecrire_evenement, BrouillonVue, COLONNES_ACTION};
use crate::champs_chiffres::ChampsSensibles;
use crate::ia_journal::{ecrire_journal, DecisionJournal, EntreeJournalIa};
use crate::internat_nuit::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use domain_eleve::brouillon::{Etat, Parametre};
use ent_auth::Action;
use ent_ia::Profil;
use sqlx::PgConnection;
use uuid::Uuid;

pub type Futur<'a, T> = Pin<Box<dyn Future<Output = Result<T, EntDbError>> + Send + 'a>>;

/// Résultat d'une simulation : le condensé de l'état lu (entre dans l'empreinte) et l'aperçu **écrit par le socle**, jamais par le modèle.
#[derive(Debug, Clone)]
pub struct Simulation {
    pub etat_simule: String,
    pub apercu_texte: String,
}

/// Une commande métier que l'assistant peut préparer. Chaque socle implémente la sienne ; l'implémentation réutilise **le service de la
/// route** (mêmes règles que l'écran) et ne fait rien que l'écran ne ferait.
pub trait CommandeIa: Send + Sync {
    /// Identifiant du registre (`commande_code` du brouillon).
    fn code(&self) -> &'static str;
    /// Droit que la personne doit avoir **maintenant** pour que la commande s'exécute.
    fn droit(&self) -> Action;
    /// Relit l'état réel et rend l'aperçu. **N'écrit rien** (la transaction de simulation est annulée si l'appelant le décide).
    fn simuler<'a>(
        &'a self,
        conn: &'a mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        parametres: &'a [Parametre],
    ) -> Futur<'a, Simulation>;
    /// Exécute : le fait, son journal métier et son outbox, dans la transaction reçue. `retenus` = éléments non décochés ; `origine` à
    /// porter au journal métier ; `cle_idempotence` = identifiant du brouillon.
    #[allow(clippy::too_many_arguments)]
    fn executer<'a>(
        &'a self,
        conn: &'a mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &'a str,
        parametres: &'a [Parametre],
        retenus: &'a [(String, Uuid)],
        origine: &'a str,
        cle_idempotence: Uuid,
    ) -> Futur<'a, ()>;
}

/// Issue d'une demande de confirmation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IssueConfirmation {
    /// Exécuté.
    Execute,
    /// L'état a changé depuis l'aperçu : rien n'est exécuté, voici le nouvel aperçu.
    RefuseReverification { nouvel_apercu: String },
}

pub const TACHE_CONFIRMATION: &str = "action.confirmer";

impl PgEnt {
    async fn ia_conf_droits(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        action: Action,
    ) -> Result<(), EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::IaUtiliser)
            .await?
            || !self
                .a_action_etablissement(etab, acteur, role, action)
                .await?
        {
            return Err(EntDbError::Forbidden);
        }
        if !self.ia_reglage(etab, acteur, role).await?.actif {
            return Err(EntDbError::Forbidden);
        }
        Ok(())
    }

    /// Confirme **mon** brouillon et l'exécute (voir le module). `session_passkey` : la session a été ouverte par passkey (niveau N3).
    pub async fn ia_brouillon_confirmer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        session_passkey: bool,
        commande: &dyn CommandeIa,
    ) -> Result<IssueConfirmation, EntDbError> {
        self.ia_conf_droits(etab, acteur, role, commande.droit())
            .await?;
        let champs = ChampsSensibles::depuis_env();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let sql = format!(
            "SELECT {COLONNES_ACTION} FROM ent_brouillon_action b WHERE b.etablissement_id = $1 AND b.id = $2 AND b.auteur_user_id = $3 FOR UPDATE OF b"
        );
        let Some(ligne) = sqlx::query(&sql)
            .bind(etab)
            .bind(id)
            .bind(acteur)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
        else {
            return Err(EntDbError::Domain(domain_eleve::DomainError::NotFound));
        };
        let echu: bool = sqlx::query_scalar("SELECT expire_le <= now() FROM ent_brouillon_action WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let vue: BrouillonVue = charger(&mut tx, etab, &ligne, &champs).await?;
        if vue.commande_code != commande.code() {
            return Err(EntDbError::SaisieInvalide(
                "commande inattendue pour ce brouillon",
            ));
        }
        if vue.etat != Etat::Propose {
            return Err(EntDbError::ConflitDossier("brouillon déjà traité"));
        }
        if echu {
            sqlx::query("UPDATE ent_brouillon_action SET etat = 'expire', updated_at = now() WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            ecrire_evenement(
                &mut tx,
                etab,
                id,
                Some(Etat::Propose),
                Etat::Expire,
                None,
                Some("delai_depasse"),
            )
            .await?;
            tx.commit().await.map_err(db)?;
            return Err(EntDbError::ConflitDossier("brouillon expiré"));
        }
        if vue.niveau == "N3" && !session_passkey {
            return Err(EntDbError::Forbidden);
        }

        // Re-simulation sur l'état réel.
        let sim = commande
            .simuler(&mut tx, etab, acteur, &vue.parametres)
            .await?;
        if !vue.empreinte_inchangee(&sim.etat_simule) {
            sqlx::query("UPDATE ent_brouillon_action SET etat = 'refuse_reverification', updated_at = now() WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            ecrire_evenement(
                &mut tx,
                etab,
                id,
                Some(Etat::Propose),
                Etat::RefuseReverification,
                Some(acteur),
                Some("etat_change"),
            )
            .await?;
            tx.commit().await.map_err(db)?;
            return Ok(IssueConfirmation::RefuseReverification {
                nouvel_apercu: sim.apercu_texte,
            });
        }

        // Confirmation puis exécution, dans la même transaction.
        sqlx::query("UPDATE ent_brouillon_action SET etat = 'confirme', updated_at = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        ecrire_evenement(
            &mut tx,
            etab,
            id,
            Some(Etat::Propose),
            Etat::Confirme,
            Some(acteur),
            None,
        )
        .await?;
        let retenus: Vec<(String, Uuid)> = vue
            .elements
            .iter()
            .filter(|e| e.retenu)
            .map(|e| (e.objet_type.clone(), e.objet_id))
            .collect();
        let origine = format!("assistant:{id}");
        if let Err(e) = commande
            .executer(
                &mut tx,
                etab,
                acteur,
                role,
                &vue.parametres,
                &retenus,
                &origine,
                id,
            )
            .await
        {
            // Aucun fait partiel : on annule tout, puis on garde la trace de l'échec.
            let _ = tx.rollback().await;
            self.ia_brouillon_noter_echec(etab, acteur, id).await?;
            return Err(e);
        }
        sqlx::query("UPDATE ent_brouillon_action SET etat = 'execute', updated_at = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        ecrire_evenement(
            &mut tx,
            etab,
            id,
            Some(Etat::Confirme),
            Etat::Execute,
            Some(acteur),
            None,
        )
        .await?;
        sqlx::query(
            "INSERT INTO ent_journal_modif (id, etablissement_id, eleve_id, domaine, action, libelle, payload, visible_famille, actor_user_id, created_at, origine)
             VALUES ($1,$2,NULL,$3,$4,$5,'{}'::jsonb,false,$6, now(), $7)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(crate::ia_repo::DOMAINE_JOURNAL_IA)
        .bind("ia.brouillon.execute")
        .bind(format!("Brouillon de l'assistant exécuté : {}", vue.commande_code))
        .bind(acteur)
        .bind(&origine)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        ecrire_journal(
            &mut tx,
            etab,
            &EntreeJournalIa {
                acteur,
                profil: Profil::Personnel,
                tache_code: TACHE_CONFIRMATION,
                avec_modele: false,
                decision: DecisionJournal::Repondu,
                fournisseur_code: None,
                jetons_entree: None,
                jetons_sortie: None,
                duree_ms: None,
                capacites: vec![],
                donnees: vec![("C0", 0)],
            },
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(IssueConfirmation::Execute)
    }

    async fn ia_brouillon_noter_echec(
        &self,
        etab: Uuid,
        acteur: Uuid,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_brouillon_action SET etat = 'echec', updated_at = now() WHERE etablissement_id = $1 AND id = $2 AND etat = 'propose'")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        if n == 1 {
            ecrire_evenement(
                &mut tx,
                etab,
                id,
                Some(Etat::Propose),
                Etat::Echec,
                Some(acteur),
                Some("execution_echouee"),
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Abandonne **mon** brouillon.
    pub async fn ia_brouillon_abandonner(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::IaUtiliser)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let vue = self.brouillon_lire_pour_acteur(etab, acteur, id).await?;
        if vue.is_none_or(|v| v.auteur_user_id != Some(acteur)) {
            return Err(EntDbError::Domain(domain_eleve::DomainError::NotFound));
        }
        self.brouillon_appliquer(
            etab,
            Some(acteur),
            id,
            domain_eleve::brouillon::Evenement::Abandonner,
            None,
        )
        .await?;
        Ok(())
    }

    /// Décoche ou recoche un élément de **mon** brouillon encore `propose` (le brouillon change : l'empreinte reste celle des paramètres).
    pub async fn ia_brouillon_retenir(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        rang: i16,
        retenu: bool,
    ) -> Result<(), EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::IaUtiliser)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ok: Option<(String,)> = sqlx::query_as(
            "SELECT etat FROM ent_brouillon_action WHERE etablissement_id = $1 AND id = $2 AND auteur_user_id = $3 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .bind(acteur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        match ok {
            None => return Err(EntDbError::Domain(domain_eleve::DomainError::NotFound)),
            Some((e,)) if e != "propose" => {
                return Err(EntDbError::ConflitDossier("brouillon déjà traité"))
            }
            Some(_) => {}
        }
        let n = sqlx::query("UPDATE ent_brouillon_element SET retenu = $4 WHERE etablissement_id = $1 AND brouillon_id = $2 AND rang = $3")
            .bind(etab)
            .bind(id)
            .bind(rang)
            .bind(retenu)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        if n == 0 {
            return Err(EntDbError::Domain(domain_eleve::DomainError::NotFound));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}
