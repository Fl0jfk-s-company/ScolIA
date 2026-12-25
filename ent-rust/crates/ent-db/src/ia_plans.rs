//! Socle 30 (assistant IA), lot CH6b : plans à étapes et file des tâches longues (migration 2603).
//!
//! - **Plan** : 2 à 5 commandes du registre (domaine pur `ent_ia::plan`). Les transitions d'étape passent par `ent_ia::plan::appliquer` :
//!   l'étape suivante ne se prépare qu'après l'exécution de la précédente. Le plan appartient à une personne ; autrui : « introuvable ».
//!   Ce lot ne **confirme ni n'exécute** aucune commande (CH3b) : il tient l'état du plan que la confirmation fera avancer.
//! - **File des tâches longues** : droits **relus à l'exécution** (`ia.utiliser` + assistant activé) ; sans eux la tâche est « interrompue »
//!   (session révoquée, droit retiré). Volatile : neutralisée à la restauration.

use crate::internat_nuit::{db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use ent_auth::Action;
use ent_ia::plan::{self, ErreurPlan, EtatEtape};
use uuid::Uuid;

fn introuvable() -> EntDbError {
    EntDbError::Domain(domain_eleve::DomainError::NotFound)
}

fn erreur_plan(e: ErreurPlan) -> EntDbError {
    match e {
        ErreurPlan::NombreDEtapes => refus("un plan compte de 2 à 5 étapes"),
        ErreurPlan::CommandeInconnue(_) => refus("commande inconnue du registre"),
        ErreurPlan::PasUneCommande(_) => refus("une étape doit être une commande, pas une lecture"),
        ErreurPlan::EtapeInexistante => introuvable(),
        ErreurPlan::TransitionRefusee => refus("transition d'étape refusée"),
        ErreurPlan::EtapePrecedenteNonExecutee => refus("l'étape précédente n'est pas exécutée"),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EtapeDuPlan {
    pub rang: i32,
    pub commande_code: String,
    pub etat: String,
}

#[derive(Debug, Clone)]
pub struct PlanComplet {
    pub id: Uuid,
    pub etapes: Vec<EtapeDuPlan>,
    pub termine: bool,
    /// Rang de la prochaine étape à préparer, s'il y en a une.
    pub prochaine: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct TacheEnFile {
    pub id: Uuid,
    pub tache_code: String,
    pub etat: String,
    pub a_notifier: bool,
}

impl PgEnt {
    async fn ia_plan_exiger(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<(), EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::IaUtiliser)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let r = self.ia_reglage(etab, acteur, role).await?;
        if !r.actif {
            return Err(EntDbError::Forbidden);
        }
        Ok(())
    }

    /// Crée un plan (2 à 5 commandes du registre), toutes « prévues ».
    pub async fn ia_plan_creer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        commandes: &[&str],
    ) -> Result<Uuid, EntDbError> {
        self.ia_plan_exiger(etab, acteur, role).await?;
        plan::valider_commandes(commandes).map_err(erreur_plan)?;
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("INSERT INTO ent_ia_plan (id, etablissement_id, proprietaire_user_id) VALUES ($1,$2,$3)")
            .bind(id)
            .bind(etab)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        for (i, c) in commandes.iter().enumerate() {
            sqlx::query("INSERT INTO ent_ia_plan_etape (id, etablissement_id, plan_id, rang, commande_code) VALUES ($1,$2,$3,$4,$5)")
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(id)
                .bind(i as i32 + 1)
                .bind(*c)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    async fn plan_etats(
        tx: &mut sqlx::PgConnection,
        etab: Uuid,
        acteur: Uuid,
        plan_id: Uuid,
        verrou: bool,
    ) -> Result<Vec<EtapeDuPlan>, EntDbError> {
        let proprio: Option<Uuid> = sqlx::query_scalar(&format!(
            "SELECT proprietaire_user_id FROM ent_ia_plan WHERE etablissement_id = $1 AND id = $2{}",
            if verrou { " FOR UPDATE" } else { "" }
        ))
        .bind(etab)
        .bind(plan_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if proprio != Some(acteur) {
            return Err(introuvable());
        }
        let l: Vec<(i32, String, String)> = sqlx::query_as(
            "SELECT rang, commande_code, etat FROM ent_ia_plan_etape WHERE etablissement_id = $1 AND plan_id = $2 ORDER BY rang",
        )
        .bind(etab)
        .bind(plan_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.into_iter()
            .map(|(rang, commande_code, etat)| EtapeDuPlan {
                rang,
                commande_code,
                etat,
            })
            .collect())
    }

    fn plan_depuis(id: Uuid, etapes: Vec<EtapeDuPlan>) -> PlanComplet {
        let etats: Vec<EtatEtape> = etapes
            .iter()
            .filter_map(|e| EtatEtape::depuis_code(&e.etat))
            .collect();
        PlanComplet {
            id,
            termine: plan::termine(&etats),
            prochaine: plan::prochaine(&etats).map(|r| r as i32),
            etapes,
        }
    }

    /// Relit **mon** plan en base.
    pub async fn ia_plan_lire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        plan_id: Uuid,
    ) -> Result<PlanComplet, EntDbError> {
        self.ia_plan_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = Self::plan_etats(&mut tx, etab, acteur, plan_id, false).await?;
        tx.commit().await.map_err(db)?;
        Ok(Self::plan_depuis(plan_id, e))
    }

    /// Fait avancer une étape de **mon** plan (`vers` : `preparee`, `executee`, `abandonnee`, `echec`). Le plan est verrouillé le temps du calcul.
    pub async fn ia_plan_etape(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        plan_id: Uuid,
        rang: i32,
        vers: &str,
    ) -> Result<PlanComplet, EntDbError> {
        self.ia_plan_exiger(etab, acteur, role).await?;
        let vers = EtatEtape::depuis_code(vers).ok_or_else(|| refus("état d'étape inconnu"))?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let avant = Self::plan_etats(&mut tx, etab, acteur, plan_id, true).await?;
        let etats: Vec<EtatEtape> = avant
            .iter()
            .filter_map(|e| EtatEtape::depuis_code(&e.etat))
            .collect();
        let apres = plan::appliquer(&etats, usize::try_from(rang).unwrap_or(0), vers)
            .map_err(erreur_plan)?;
        for (e, n) in avant.iter().zip(&apres) {
            if e.etat != n.code() {
                sqlx::query("UPDATE ent_ia_plan_etape SET etat = $4, maj_le = now() WHERE etablissement_id = $1 AND plan_id = $2 AND rang = $3")
                    .bind(etab)
                    .bind(plan_id)
                    .bind(e.rang)
                    .bind(n.code())
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
            }
        }
        sqlx::query(
            "UPDATE ent_ia_plan SET maj_le = now() WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(plan_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let e = Self::plan_etats(&mut tx, etab, acteur, plan_id, false).await?;
        tx.commit().await.map_err(db)?;
        Ok(Self::plan_depuis(plan_id, e))
    }

    /// Met une tâche longue en file (tâche connue du registre ; droits relus à l'exécution).
    pub async fn ia_file_enfiler(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        tache_code: &str,
    ) -> Result<Uuid, EntDbError> {
        self.ia_plan_exiger(etab, acteur, role).await?;
        let t = ent_ia::tache(tache_code).ok_or_else(|| refus("tâche inconnue"))?;
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("INSERT INTO ent_ia_tache_file (id, etablissement_id, user_id, tache_code) VALUES ($1,$2,$3,$4)")
            .bind(id)
            .bind(etab)
            .bind(acteur)
            .bind(t.code)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Prend une tâche en file pour l'exécuter : **relit les droits** de la personne maintenant. Sans eux (droit retiré, assistant coupé), la
    /// tâche devient « interrompue » et rien ne s'exécute. Renvoie `true` si l'exécution peut commencer.
    pub async fn ia_file_demarrer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<bool, EntDbError> {
        let droits = self.ia_plan_exiger(etab, acteur, role).await.is_ok();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_ia_tache_file SET etat = $4, maj_le = now() WHERE etablissement_id = $1 AND id = $2 AND user_id = $3 AND etat = 'en_file'",
        )
        .bind(etab)
        .bind(id)
        .bind(acteur)
        .bind(if droits { "en_cours" } else { "interrompue" })
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        tx.commit().await.map_err(db)?;
        if n == 0 {
            return Err(introuvable());
        }
        Ok(droits)
    }

    /// Termine une tâche (succès ou échec). Une tâche qui a duré plus de 60 s est à notifier à la personne (reprise).
    pub async fn ia_file_terminer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        id: Uuid,
        succes: bool,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_ia_tache_file SET etat = $4, a_notifier = (now() - cree_le > interval '60 seconds'), maj_le = now() \
             WHERE etablissement_id = $1 AND id = $2 AND user_id = $3 AND etat = 'en_cours'",
        )
        .bind(etab)
        .bind(id)
        .bind(acteur)
        .bind(if succes { "terminee" } else { "echec" })
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        tx.commit().await.map_err(db)?;
        if n == 0 {
            return Err(introuvable());
        }
        Ok(())
    }

    /// Mes tâches en file ou récentes.
    pub async fn ia_file_lister(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<TacheEnFile>, EntDbError> {
        self.ia_plan_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<TacheEnFile> = sqlx::query_as(
            "SELECT id, tache_code, etat, a_notifier FROM ent_ia_tache_file WHERE etablissement_id = $1 AND user_id = $2 ORDER BY cree_le DESC LIMIT 50",
        )
        .bind(etab)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }
}
