//! Socle 30 (assistant IA), lot CH6b : plans à étapes et file des tâches longues (migration 2603).
//!
//! - **Plan** : 2 à 5 commandes du registre (domaine pur `ent_ia::plan`). Les transitions d'étape passent par `ent_ia::plan::appliquer` :
//!   l'étape suivante ne se prépare qu'après l'exécution de la précédente. Le plan appartient à une personne ; autrui : « introuvable ».
//!   Une étape préparée porte sa carte (brouillon) : le plan **se lit sur l'état réel de la carte** (confirmée → exécutée ;
//!   abandonnée ou en échec → la suite est abandonnée ; expirée ou refusée à la re-vérification → à préparer de nouveau).
//!   Le plan ne confirme ni n'exécute jamais rien lui-même.
//! - **File des tâches longues** : droits **relus à l'exécution** (`ia.utiliser` + assistant activé) ; sans eux la tâche est « interrompue »
//!   (session révoquée, droit retiré). Volatile : neutralisée à la restauration.

use crate::ia_commandes::CommandeIa;
use crate::internat_nuit::{db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use domain_eleve::brouillon::Parametre;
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
    /// La carte préparée pour cette étape, tant qu'elle compte.
    pub brouillon_id: Option<Uuid>,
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
        // Une étape que la personne ne pourra jamais préparer bloquerait la suite : refusée dès le départ (droits relus ensuite).
        for droit in commandes
            .iter()
            .filter_map(|c| CommandeIa::depuis_code(c)?.droit())
        {
            if !self
                .a_action_etablissement(etab, acteur, role, droit)
                .await?
            {
                return Err(EntDbError::Forbidden);
            }
        }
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
        #[allow(clippy::type_complexity)]
        let l: Vec<(i32, String, String, Option<Uuid>, Option<String>, Option<bool>)> = sqlx::query_as(
            "SELECT e.rang, e.commande_code, e.etat, e.brouillon_id, b.etat, (b.expire_le <= now())
               FROM ent_ia_plan_etape e
               LEFT JOIN ent_brouillon_action b ON b.etablissement_id = e.etablissement_id AND b.id = e.brouillon_id
              WHERE e.etablissement_id = $1 AND e.plan_id = $2 ORDER BY e.rang",
        )
        .bind(etab)
        .bind(plan_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut arrete = false;
        let mut etapes = Vec::with_capacity(l.len());
        for (rang, commande_code, stocke, brouillon, carte, echue) in l {
            let (mut etat, mut lien) = (stocke.clone(), brouillon);
            if stocke == "preparee" && brouillon.is_some() {
                match carte.as_deref() {
                    Some("execute") => etat = "executee".into(),
                    Some("echec") => etat = "echec".into(),
                    // Carte disparue (purge) : on n'en prépare pas une seconde à l'aveugle.
                    Some("abandonne") | None => etat = "abandonnee".into(),
                    Some("propose") if echue != Some(true) => {}
                    Some("confirme") => {}
                    _ => {
                        etat = "prevue".into();
                        lien = None;
                    }
                }
            }
            if arrete && etat == "prevue" {
                etat = "abandonnee".into();
            }
            arrete |= etat == "abandonnee" || etat == "echec";
            if etat != stocke {
                sqlx::query("UPDATE ent_ia_plan_etape SET etat = $4, brouillon_id = $5, maj_le = now() WHERE etablissement_id = $1 AND plan_id = $2 AND rang = $3")
                    .bind(etab)
                    .bind(plan_id)
                    .bind(rang)
                    .bind(&etat)
                    .bind(lien)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
            }
            etapes.push(EtapeDuPlan {
                rang,
                commande_code,
                etat,
                brouillon_id: lien,
            });
        }
        Ok(etapes)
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

    /// **Mes** plans encore en cours (vingt au plus, les plus récemment touchés d'abord), lus sur l'état réel des cartes.
    pub async fn ia_plans_en_cours(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<PlanComplet>, EntDbError> {
        self.ia_plan_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT p.id FROM ent_ia_plan p
              WHERE p.etablissement_id = $1 AND p.proprietaire_user_id = $2
                AND EXISTS (SELECT 1 FROM ent_ia_plan_etape e WHERE e.etablissement_id = p.etablissement_id
                             AND e.plan_id = p.id AND e.etat IN ('prevue', 'preparee'))
              ORDER BY p.maj_le DESC LIMIT 20",
        )
        .bind(etab)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut plans = Vec::new();
        for id in ids {
            let etapes = Self::plan_etats(&mut tx, etab, acteur, id, false).await?;
            let p = Self::plan_depuis(id, etapes);
            if !p.termine {
                plans.push(p);
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(plans)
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
        // Une étape qui porte une carte n'avance que par la confirmation de la carte.
        if vers == EtatEtape::Executee
            && avant
                .iter()
                .any(|e| e.rang == rang && e.brouillon_id.is_some())
        {
            return Err(refus("confirmez la carte : l'étape avancera d'elle-même"));
        }
        let etats: Vec<EtatEtape> = avant
            .iter()
            .filter_map(|e| EtatEtape::depuis_code(&e.etat))
            .collect();
        let apres = plan::appliquer(&etats, usize::try_from(rang).unwrap_or(0), vers)
            .map_err(erreur_plan)?;
        // Arrêter une étape arrête d'abord sa carte ; le plan suit ensuite l'état réel de la carte. Une carte déjà
        // confirmée refuse l'arrêt : le plan ne dit jamais « arrêté » pour un message qui part.
        let carte = (vers == EtatEtape::Abandonnee)
            .then(|| {
                avant
                    .iter()
                    .find(|e| e.rang == rang)
                    .and_then(|e| e.brouillon_id)
            })
            .flatten();
        if let Some(c) = carte {
            tx.commit().await.map_err(db)?;
            self.ia_brouillon_abandonner(etab, acteur, c).await?;
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let e = Self::plan_etats(&mut tx, etab, acteur, plan_id, true).await?;
            tx.commit().await.map_err(db)?;
            return Ok(Self::plan_depuis(plan_id, e));
        }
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

    /// Prépare la carte de l'étape `rang` de **mon** plan, sur l'état réel du moment (mêmes contrôles que toute carte).
    /// Refusé tant que l'étape précédente n'est pas exécutée.
    pub async fn ia_plan_preparer_etape(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        plan_id: Uuid,
        rang: i32,
        parametres: Vec<Parametre>,
    ) -> Result<Uuid, EntDbError> {
        self.ia_plan_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let avant = Self::plan_etats(&mut tx, etab, acteur, plan_id, true).await?;
        tx.commit().await.map_err(db)?;
        let etats: Vec<EtatEtape> = avant
            .iter()
            .filter_map(|e| EtatEtape::depuis_code(&e.etat))
            .collect();
        plan::appliquer(
            &etats,
            usize::try_from(rang).unwrap_or(0),
            EtatEtape::Preparee,
        )
        .map_err(erreur_plan)?;
        let etape = avant
            .iter()
            .find(|e| e.rang == rang)
            .ok_or_else(introuvable)?;
        let brouillon = self
            .ia_brouillon_preparer(etab, acteur, role, &etape.commande_code, parametres, None)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_ia_plan_etape SET etat = 'preparee', brouillon_id = $4, maj_le = now() WHERE etablissement_id = $1 AND plan_id = $2 AND rang = $3 AND etat = 'prevue'")
            .bind(etab)
            .bind(plan_id)
            .bind(rang)
            .bind(brouillon)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        tx.commit().await.map_err(db)?;
        if n == 0 {
            // Deux préparations en même temps : la seconde carte est jetée.
            self.ia_brouillon_abandonner(etab, acteur, brouillon)
                .await?;
            return Err(refus("cette étape est déjà préparée"));
        }
        Ok(brouillon)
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
