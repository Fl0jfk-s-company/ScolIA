//! Socle 46, lot DEM8 : vie lycéenne et collégienne. Projets des élèves, formation des délégués, absences pour mandat.
//! Migration 7532. Conception : `46_INSTANCES.md` §13, §20.8.
//!
//! - Un projet est **déposé par un élève** en mandat au CVL ou au CVC ; la direction ou la vie scolaire note l'avis de
//!   l'instance et **répond par une date** ; la réponse ne change plus (R-IVD30 : 30 jours, retard signalé).
//! - La direction (`instances.gerer`) seule inscrit un projet à l'ordre du jour d'une séance du conseil d'administration.
//! - **R-IVD25** : une absence pour mandat est **proposée** justifiée, jamais imposée : ici, rien n'écrit dans
//!   `ent_absence`.
//! - Droits : lecture des projets `instances.lire` ; suivi (avis, réponse, formations, absences) `mandats.saisir` ou
//!   `instances.gerer` ; dépôt : le mandat lui-même, aucun droit de rôle.

use chrono::{Duration, NaiveDate, NaiveTime};
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::instances_dem0::evenement;
use crate::notif_modules::{notifier_comptes, Avis};
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus, texte_ligne};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const PROJET_DEPOSE: &str = "vie_lyceenne.projet_depose";
    pub const PROJET_REPONDU: &str = "vie_lyceenne.projet_repondu";
}

/// R-IVD30 : délai de réponse à un projet, en jours.
pub const DELAI_REPONSE_JOURS: i64 = 30;

/// Échéance de réponse d'un projet.
pub fn echeance_reponse(depose_le: NaiveDate) -> NaiveDate {
    depose_le + Duration::days(DELAI_REPONSE_JOURS)
}

/// En retard : pas de réponse après l'échéance, ou réponse donnée après elle.
pub fn en_retard(depose_le: NaiveDate, repondu_le: Option<NaiveDate>, jour: NaiveDate) -> bool {
    repondu_le.unwrap_or(jour) > echeance_reponse(depose_le)
}

// ───────────────────────────── Commandes ─────────────────────────────

#[derive(Debug, Clone, Deserialize)]
pub struct DeposerProjet {
    pub instance_id: Uuid,
    pub titre: String,
    pub description: String,
    pub porteurs_texte: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AvisProjet {
    pub favorable: bool,
    pub avis: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReponseProjet {
    pub accepte: bool,
    pub motif: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreerFormation {
    pub intitule: String,
    pub date_formation: NaiveDate,
    pub heure: NaiveTime,
    pub lieu: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PresenceFormation {
    pub mandat_id: Uuid,
    pub present: bool,
}

// ───────────────────────────── Vues ─────────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct ProjetVue {
    pub id: Uuid,
    pub instance_id: Uuid,
    pub instance_libelle: String,
    pub titre: String,
    pub description: String,
    pub porteurs_texte: Option<String>,
    pub porteur_nom: String,
    pub depose_le: NaiveDate,
    pub echeance: NaiveDate,
    pub en_retard: bool,
    pub etat: String,
    pub avis_favorable: Option<bool>,
    pub avis: Option<String>,
    pub transmis_le: Option<NaiveDate>,
    pub reponse: Option<String>,
    pub repondu_le: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Choix {
    pub id: Uuid,
    pub libelle: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SuiviProjets {
    pub projets: Vec<ProjetVue>,
    /// Séances du conseil d'administration dont l'ordre du jour est encore ouvert.
    pub seances_ca: Vec<Choix>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MesProjets {
    /// Instances (CVL, CVC) où ce compte peut déposer un projet.
    pub depot_possible: Vec<Choix>,
    pub projets: Vec<ProjetVue>,
    /// Formations de délégués auxquelles ce compte a été noté présent.
    pub formations: Vec<FormationVue>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FormationVue {
    pub id: Uuid,
    pub intitule: String,
    pub date_formation: NaiveDate,
    pub heure: String,
    pub lieu: Option<String>,
    pub presents: i64,
}

/// Un élève en mandat : formé ou à former. `mandat_id` sert à noter sa présence.
#[derive(Debug, Clone, Serialize)]
pub struct DelegueFormation {
    pub mandat_id: Uuid,
    pub nom: String,
    pub instances: String,
    pub forme: bool,
}

/// Une réunion d'un élève au titre d'un mandat, avec l'absence du même jour s'il y en a une.
#[derive(Debug, Clone, Serialize)]
pub struct AbsenceMandat {
    pub eleve_nom: String,
    pub motif_mandat: String,
    pub jour: NaiveDate,
    pub heure: String,
    pub presence: Option<String>,
    pub absence_id: Option<Uuid>,
    pub absence_statut: Option<String>,
    /// R-IVD25 : la vie scolaire peut justifier au titre du mandat ; rien n'est fait à sa place.
    pub justification_proposee: bool,
}

impl PgEnt {
    async fn vel_exiger_suivi(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, Action::MandatsSaisir)
            .await?
            || self
                .a_action_etablissement(etab, acteur, role, Action::InstancesGerer)
                .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    async fn vel_exiger(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        action: Action,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, action)
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Dépôt par un élève en mandat dans ce CVL ou ce CVC.
    pub async fn projet_eleves_deposer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        cmd: DeposerProjet,
    ) -> Result<ProjetVue, EntDbError> {
        if !texte_ligne(&cmd.titre, 1, 160) {
            return Err(refus(
                RefusMetier::Invalide,
                "titre : 1 à 160 caractères, sur une ligne",
            ));
        }
        let description = cmd.description.trim();
        if description.is_empty() || description.chars().count() > 4000 {
            return Err(refus(
                RefusMetier::Invalide,
                "description : 1 à 4000 caractères",
            ));
        }
        let porteurs = cmd
            .porteurs_texte
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty());
        if porteurs.is_some_and(|t| t.chars().count() > 300) {
            return Err(refus(
                RefusMetier::Invalide,
                "autres porteurs : 300 caractères au plus",
            ));
        }
        let jour = domain_eleve::horloge::jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let porteur: Option<(Uuid,)> = sqlx::query_as(
            "SELECT m.personne_id FROM ent_mandat m
               JOIN ent_personne p ON p.etablissement_id = m.etablissement_id AND p.id = m.personne_id
               JOIN ent_instance i ON i.etablissement_id = m.etablissement_id AND i.id = m.instance_id
               JOIN ref_instance_type t ON t.id = i.type_id
              WHERE m.etablissement_id = $1 AND m.instance_id = $3 AND t.code IN ('cvl', 'cvc') AND i.etat <> 'close'
                AND p.eleve_id IS NOT NULL
                AND (p.user_id = $2 OR p.eleve_id IN (SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2))
                AND m.du <= $4 AND (COALESCE(m.clos_le, m.au_prevu) IS NULL OR COALESCE(m.clos_le, m.au_prevu) > $4)
              LIMIT 1",
        )
        .bind(etab)
        .bind(acteur)
        .bind(cmd.instance_id)
        .bind(jour)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (porteur,) = porteur.ok_or(EntDbError::Forbidden)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_projet_eleves (id, etablissement_id, instance_id, porteur_personne_id, titre, description, porteurs_texte, depose_par, depose_le)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(id)
        .bind(etab)
        .bind(cmd.instance_id)
        .bind(porteur)
        .bind(cmd.titre.trim())
        .bind(description)
        .bind(porteurs)
        .bind(acteur)
        .bind(jour)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        evenement(&mut tx, etab, types::PROJET_DEPOSE, cmd.instance_id, acteur).await?;
        let v = projet_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Vue élève (et membre d'un CVL ou CVC) : les projets de ses instances et les formations suivies.
    pub async fn mes_projets_eleves_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
    ) -> Result<MesProjets, EntDbError> {
        let jour = domain_eleve::horloge::jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let instances: Vec<(Uuid, String, bool)> = sqlx::query_as(
            "SELECT i.id, i.libelle, bool_or(p.eleve_id IS NOT NULL) FROM ent_mandat m
               JOIN ent_personne p ON p.etablissement_id = m.etablissement_id AND p.id = m.personne_id
               JOIN ent_instance i ON i.etablissement_id = m.etablissement_id AND i.id = m.instance_id
               JOIN ref_instance_type t ON t.id = i.type_id
              WHERE m.etablissement_id = $1 AND t.code IN ('cvl', 'cvc') AND i.etat <> 'close'
                AND (p.user_id = $2 OR p.eleve_id IN (SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2))
                AND m.du <= $3 AND (COALESCE(m.clos_le, m.au_prevu) IS NULL OR COALESCE(m.clos_le, m.au_prevu) > $3)
              GROUP BY i.id, i.libelle ORDER BY i.libelle",
        )
        .bind(etab)
        .bind(acteur)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let ids: Vec<Uuid> = instances.iter().map(|(i, _, _)| *i).collect();
        let projets = projets_tx(&mut tx, etab, Some(&ids)).await?;
        let formations = sqlx::query(
            "SELECT f.id, f.intitule, f.date_formation, f.heure, f.lieu, count(*) AS presents
               FROM ent_formation_delegues f
               JOIN ent_formation_delegues_presence pr ON pr.etablissement_id = f.etablissement_id AND pr.formation_id = f.id AND pr.present
               JOIN ent_mandat m ON m.etablissement_id = pr.etablissement_id AND m.id = pr.mandat_id
               JOIN ent_personne p ON p.etablissement_id = m.etablissement_id AND p.id = m.personne_id
              WHERE f.etablissement_id = $1
                AND (p.user_id = $2 OR p.eleve_id IN (SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2))
              GROUP BY f.id ORDER BY f.date_formation DESC LIMIT 20",
        )
        .bind(etab)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(MesProjets {
            depot_possible: instances
                .into_iter()
                .filter(|(_, _, eleve)| *eleve)
                .map(|(id, libelle, _)| Choix { id, libelle })
                .collect(),
            projets,
            formations: formations.iter().map(formation_de).collect(),
        })
    }

    /// Vue direction et vie scolaire : tous les projets, et les séances du CA où en inscrire un.
    pub async fn projets_eleves_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<SuiviProjets, EntDbError> {
        self.vel_exiger(etab, acteur, role, Action::InstancesLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let projets = projets_tx(&mut tx, etab, None).await?;
        let seances = sqlx::query(
            "SELECT s.id, i.libelle, s.numero, s.date_seance FROM ent_seance s
               JOIN ent_instance i ON i.etablissement_id = s.etablissement_id AND i.id = s.instance_id
               JOIN ref_instance_type t ON t.id = i.type_id
              WHERE s.etablissement_id = $1 AND t.code = 'ca' AND s.etat IN ('preparation', 'convoquee')
              ORDER BY s.date_seance",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let seances_ca = seances
            .iter()
            .map(|r| Choix {
                id: r.get("id"),
                libelle: format!(
                    "{} · séance n° {} du {}",
                    r.get::<String, _>("libelle"),
                    r.get::<i32, _>("numero"),
                    r.get::<NaiveDate, _>("date_seance").format("%d/%m/%Y")
                ),
            })
            .collect();
        Ok(SuiviProjets {
            projets,
            seances_ca,
        })
    }

    /// Avis de l'instance (vote en séance du CVL ou du CVC).
    pub async fn projet_eleves_avis_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        cmd: AvisProjet,
    ) -> Result<ProjetVue, EntDbError> {
        self.vel_exiger_suivi(etab, acteur, role).await?;
        let avis = cmd.avis.as_deref().map(str::trim).filter(|a| !a.is_empty());
        if avis.is_some_and(|a| a.chars().count() > 1000) {
            return Err(refus(
                RefusMetier::Invalide,
                "avis : 1000 caractères au plus",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_projet(
            &mut tx,
            etab,
            id,
            &["depose", "vote_instance"],
            "l'avis se note avant la transmission et la réponse",
        )
        .await?;
        sqlx::query("UPDATE ent_projet_eleves SET etat = 'vote_instance', avis_favorable = $3, avis = $4, avis_le = $5 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(cmd.favorable)
            .bind(avis)
            .bind(domain_eleve::horloge::jour_paris())
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let v = projet_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Inscrit un projet (avis favorable) à l'ordre du jour d'une séance du CA, comme point soumis au vote.
    pub async fn projet_eleves_transmettre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        seance_id: Uuid,
    ) -> Result<ProjetVue, EntDbError> {
        self.vel_exiger(etab, acteur, role, Action::InstancesGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_projet(
            &mut tx,
            etab,
            id,
            &["vote_instance"],
            "le projet se transmet après l'avis de l'instance",
        )
        .await?;
        let p = projet_vue(&mut tx, etab, id).await?;
        if p.avis_favorable != Some(true) {
            return Err(refus(
                RefusMetier::Conflit,
                "l'instance n'a pas donné un avis favorable",
            ));
        }
        let seance: Option<(String,)> = sqlx::query_as(
            "SELECT s.etat FROM ent_seance s
               JOIN ent_instance i ON i.etablissement_id = s.etablissement_id AND i.id = s.instance_id
               JOIN ref_instance_type t ON t.id = i.type_id
              WHERE s.etablissement_id = $1 AND s.id = $2 AND t.code = 'ca' FOR UPDATE OF s",
        )
        .bind(etab)
        .bind(seance_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (etat,) = seance.ok_or_else(|| {
            refus(
                RefusMetier::Invalide,
                "choisissez une séance du conseil d'administration",
            )
        })?;
        if !["preparation", "convoquee"].contains(&etat.as_str()) {
            return Err(refus(
                RefusMetier::Conflit,
                "l'ordre du jour de cette séance ne change plus",
            ));
        }
        let intitule: String = format!("Projet des élèves : {}", p.titre)
            .chars()
            .take(300)
            .collect();
        sqlx::query(
            "INSERT INTO ent_seance_point (id, etablissement_id, seance_id, ordre, intitule, nature, objet_type, objet_id, projet_texte)
             SELECT $1, $2, $3, COALESCE(max(ordre), 0) + 1, $4, 'vote', 'projet_cvl', $5, $6 FROM ent_seance_point WHERE etablissement_id = $2 AND seance_id = $3",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(seance_id)
        .bind(intitule)
        .bind(id)
        .bind(&p.description)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query("UPDATE ent_projet_eleves SET etat = 'transmis_ca', ca_seance_id = $3, transmis_le = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(seance_id)
            .bind(domain_eleve::horloge::jour_paris())
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let v = projet_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Réponse datée et motivée de la direction ou de la vie scolaire (une seule). Le porteur est prévenu.
    pub async fn projet_eleves_repondre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        cmd: ReponseProjet,
    ) -> Result<ProjetVue, EntDbError> {
        self.vel_exiger_suivi(etab, acteur, role).await?;
        let motif = cmd.motif.trim();
        if motif.is_empty() || motif.chars().count() > 2000 {
            return Err(refus(
                RefusMetier::Invalide,
                "la réponse est motivée (2000 caractères au plus)",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_projet(
            &mut tx,
            etab,
            id,
            &["depose", "vote_instance", "transmis_ca"],
            "ce projet a déjà reçu sa réponse",
        )
        .await?;
        sqlx::query("UPDATE ent_projet_eleves SET etat = $3, reponse = $4, repondu_le = $5, repondu_par = $6 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(if cmd.accepte { "accepte" } else { "refuse" })
            .bind(motif)
            .bind(domain_eleve::horloge::jour_paris())
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let compte: Option<(Uuid,)> = sqlx::query_as(
            "SELECT COALESCE(p.user_id, ec.user_id) FROM ent_projet_eleves pj
               JOIN ent_personne p ON p.etablissement_id = pj.etablissement_id AND p.id = pj.porteur_personne_id
               LEFT JOIN ent_eleve_compte ec ON ec.etablissement_id = p.etablissement_id AND ec.eleve_id = p.eleve_id
              WHERE pj.etablissement_id = $1 AND pj.id = $2 AND COALESCE(p.user_id, ec.user_id) IS NOT NULL",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if let Some((compte,)) = compte {
            notifier_comptes(
                &mut tx,
                &Avis {
                    etablissement_id: etab,
                    kind: "vie_lyceenne.reponse",
                    titre: "Réponse à votre projet",
                    corps: "La réponse à votre projet est dans « Mes projets ».",
                    eleve_id: None,
                    objet_id: id,
                    cle: format!("vie_lyceenne.reponse:{id}"),
                },
                &[compte],
            )
            .await?;
        }
        let v = projet_vue(&mut tx, etab, id).await?;
        evenement(&mut tx, etab, types::PROJET_REPONDU, v.instance_id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Suite d'un projet accepté : `realise` ou `abandonne`.
    pub async fn projet_eleves_suivre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        etat: &str,
    ) -> Result<ProjetVue, EntDbError> {
        self.vel_exiger_suivi(etab, acteur, role).await?;
        if !["realise", "abandonne"].contains(&etat) {
            return Err(refus(RefusMetier::Invalide, "suite inconnue"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_projet(
            &mut tx,
            etab,
            id,
            &["accepte"],
            "seul un projet accepté se suit",
        )
        .await?;
        sqlx::query(
            "UPDATE ent_projet_eleves SET etat = $3 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(etat)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let v = projet_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn formation_delegues_creer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: CreerFormation,
    ) -> Result<Uuid, EntDbError> {
        self.vel_exiger_suivi(etab, acteur, role).await?;
        if !texte_ligne(&cmd.intitule, 1, 160) {
            return Err(refus(
                RefusMetier::Invalide,
                "intitulé : 1 à 160 caractères, sur une ligne",
            ));
        }
        let lieu = cmd.lieu.as_deref().map(str::trim).filter(|l| !l.is_empty());
        if lieu.is_some_and(|l| l.chars().count() > 160) {
            return Err(refus(
                RefusMetier::Invalide,
                "lieu : 160 caractères au plus",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_formation_delegues (id, etablissement_id, intitule, date_formation, heure, lieu, cree_par) VALUES ($1,$2,$3,$4,$5,$6,$7)")
            .bind(id)
            .bind(etab)
            .bind(cmd.intitule.trim())
            .bind(cmd.date_formation)
            .bind(cmd.heure)
            .bind(lieu)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn formations_delegues_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<FormationVue>, EntDbError> {
        self.vel_exiger_suivi(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(
            "SELECT f.id, f.intitule, f.date_formation, f.heure, f.lieu, count(pr.mandat_id) FILTER (WHERE pr.present) AS presents
               FROM ent_formation_delegues f
               LEFT JOIN ent_formation_delegues_presence pr ON pr.etablissement_id = f.etablissement_id AND pr.formation_id = f.id
              WHERE f.etablissement_id = $1 GROUP BY f.id ORDER BY f.date_formation DESC LIMIT 50",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(rows.iter().map(formation_de).collect())
    }

    /// Présences notées le jour de la formation ou après, pour des élèves en mandat à cette date.
    pub async fn formation_delegues_presences_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        formation_id: Uuid,
        presences: Vec<PresenceFormation>,
    ) -> Result<(), EntDbError> {
        self.vel_exiger_suivi(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (date,): (NaiveDate,) = sqlx::query_as("SELECT date_formation FROM ent_formation_delegues WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(formation_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if date > domain_eleve::horloge::jour_paris() {
            return Err(refus(
                RefusMetier::Conflit,
                "les présences se notent à partir du jour de la formation",
            ));
        }
        for p in &presences {
            let n = sqlx::query(
                "INSERT INTO ent_formation_delegues_presence (etablissement_id, formation_id, mandat_id, present, saisi_par)
                 SELECT $1, $2, m.id, $4, $5 FROM ent_mandat m
                   JOIN ent_personne pe ON pe.etablissement_id = m.etablissement_id AND pe.id = m.personne_id AND pe.eleve_id IS NOT NULL
                  WHERE m.etablissement_id = $1 AND m.id = $3 AND m.du <= $6
                    AND (COALESCE(m.clos_le, m.au_prevu) IS NULL OR COALESCE(m.clos_le, m.au_prevu) > $6)
                 ON CONFLICT (formation_id, mandat_id) DO UPDATE SET present = EXCLUDED.present, saisi_par = EXCLUDED.saisi_par, saisi_le = now()",
            )
            .bind(etab)
            .bind(formation_id)
            .bind(p.mandat_id)
            .bind(p.present)
            .bind(acteur)
            .bind(date)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            if n.rows_affected() == 0 {
                return Err(introuvable());
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Les élèves en mandat aujourd'hui, avec « formé » s'ils ont été présents à une formation au titre d'un mandat en cours.
    pub async fn delegues_formation_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<DelegueFormation>, EntDbError> {
        self.vel_exiger_suivi(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(
            "SELECT (array_agg(m.id ORDER BY m.du, m.id))[1] AS mandat_id,
                    btrim(pe.nom || ' ' || COALESCE(pe.prenom, '')) AS nom,
                    string_agg(DISTINCT i.libelle, ', ') AS instances,
                    bool_or(EXISTS (SELECT 1 FROM ent_formation_delegues_presence pr
                                     WHERE pr.etablissement_id = m.etablissement_id AND pr.mandat_id = m.id AND pr.present)) AS forme
               FROM ent_mandat m
               JOIN ent_personne pe ON pe.etablissement_id = m.etablissement_id AND pe.id = m.personne_id AND pe.eleve_id IS NOT NULL
               JOIN ent_instance i ON i.etablissement_id = m.etablissement_id AND i.id = m.instance_id
              WHERE m.etablissement_id = $1 AND m.du <= $2
                AND (COALESCE(m.clos_le, m.au_prevu) IS NULL OR COALESCE(m.clos_le, m.au_prevu) > $2)
              GROUP BY pe.id, pe.nom, pe.prenom
              ORDER BY forme, lower(pe.nom), lower(pe.prenom)",
        )
        .bind(etab)
        .bind(domain_eleve::horloge::jour_paris())
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(rows
            .iter()
            .map(|r| DelegueFormation {
                mandat_id: r.get("mandat_id"),
                nom: r.get("nom"),
                instances: r.get("instances"),
                forme: r.get("forme"),
            })
            .collect())
    }

    /// R-IVD25 : réunions d'élèves au titre d'un mandat entre deux dates (séances et formations), avec l'absence du jour.
    /// Lecture seule.
    pub async fn absences_mandat_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<AbsenceMandat>, EntDbError> {
        self.vel_exiger_suivi(etab, acteur, role).await?;
        if au < du || au - du > Duration::days(100) {
            return Err(refus(RefusMetier::Invalide, "période de 100 jours au plus"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(
            "WITH reunions AS (
                 SELECT pe.eleve_id, i.libelle AS motif_mandat, s.date_seance AS jour, s.heure, pr.statut AS presence
                   FROM ent_seance s
                   JOIN ent_instance i ON i.etablissement_id = s.etablissement_id AND i.id = s.instance_id
                   JOIN ent_mandat m ON m.etablissement_id = s.etablissement_id AND m.instance_id = s.instance_id
                        AND m.du <= s.date_seance AND (COALESCE(m.clos_le, m.au_prevu) IS NULL OR COALESCE(m.clos_le, m.au_prevu) > s.date_seance)
                   JOIN ent_instance_siege g ON g.etablissement_id = m.etablissement_id AND g.id = m.siege_id
                   JOIN ent_personne pe ON pe.etablissement_id = m.etablissement_id AND pe.id = m.personne_id AND pe.eleve_id IS NOT NULL
                   LEFT JOIN ent_seance_presence pr ON pr.etablissement_id = s.etablissement_id AND pr.seance_id = s.id AND pr.mandat_id = m.id
                  WHERE s.etablissement_id = $1 AND s.etat IN ('convoquee', 'ouverte', 'close') AND s.date_seance BETWEEN $2 AND $3
                    AND (g.qualite = 'titulaire' OR pr.statut = 'present')
                 UNION ALL
                 SELECT pe.eleve_id, 'Formation des délégués : ' || f.intitule, f.date_formation, f.heure, 'present'
                   FROM ent_formation_delegues f
                   JOIN ent_formation_delegues_presence pr ON pr.etablissement_id = f.etablissement_id AND pr.formation_id = f.id AND pr.present
                   JOIN ent_mandat m ON m.etablissement_id = pr.etablissement_id AND m.id = pr.mandat_id
                   JOIN ent_personne pe ON pe.etablissement_id = m.etablissement_id AND pe.id = m.personne_id AND pe.eleve_id IS NOT NULL
                  WHERE f.etablissement_id = $1 AND f.date_formation BETWEEN $2 AND $3
             )
             SELECT btrim(e.nom || ' ' || COALESCE(e.prenom, '')) AS eleve_nom, r.motif_mandat, r.jour, r.heure, r.presence,
                    a.id AS absence_id, a.statut AS absence_statut
               FROM reunions r
               JOIN ent_eleve e ON e.etablissement_id = $1 AND e.id = r.eleve_id
               LEFT JOIN LATERAL (SELECT ab.id, ab.statut FROM ent_absence ab
                                   WHERE ab.etablissement_id = $1 AND ab.eleve_id = r.eleve_id AND r.jour BETWEEN ab.debut AND ab.fin
                                     AND ab.statut <> 'annulee_present'
                                   ORDER BY (ab.statut = 'a_traiter') DESC, ab.debut LIMIT 1) a ON true
              ORDER BY r.jour DESC, r.heure, lower(e.nom), lower(e.prenom)
              LIMIT 500",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(rows
            .iter()
            .map(|r| {
                let presence: Option<String> = r.get("presence");
                let statut: Option<String> = r.get("absence_statut");
                let justification_proposee = statut.as_deref() == Some("a_traiter")
                    && !matches!(
                        presence.as_deref(),
                        Some("absent" | "excuse" | "represente")
                    );
                AbsenceMandat {
                    eleve_nom: r.get("eleve_nom"),
                    motif_mandat: r.get("motif_mandat"),
                    jour: r.get("jour"),
                    heure: r.get::<NaiveTime, _>("heure").format("%H:%M").to_string(),
                    presence,
                    absence_id: r.get("absence_id"),
                    absence_statut: statut,
                    justification_proposee,
                }
            })
            .collect())
    }
}

async fn exiger_projet(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    etats: &[&str],
    message: &'static str,
) -> Result<(), EntDbError> {
    let (etat,): (String,) = sqlx::query_as(
        "SELECT etat FROM ent_projet_eleves WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    if etats.contains(&etat.as_str()) {
        Ok(())
    } else {
        Err(refus(RefusMetier::Conflit, message))
    }
}

const SELECT_PROJET: &str = "SELECT pj.*, i.libelle AS instance_libelle, btrim(pe.nom || ' ' || COALESCE(pe.prenom, '')) AS porteur_nom
   FROM ent_projet_eleves pj
   JOIN ent_instance i ON i.etablissement_id = pj.etablissement_id AND i.id = pj.instance_id
   JOIN ent_personne pe ON pe.etablissement_id = pj.etablissement_id AND pe.id = pj.porteur_personne_id";

fn projet_de(r: &sqlx::postgres::PgRow) -> ProjetVue {
    let depose_le: NaiveDate = r.get("depose_le");
    let repondu_le: Option<NaiveDate> = r.get("repondu_le");
    ProjetVue {
        id: r.get("id"),
        instance_id: r.get("instance_id"),
        instance_libelle: r.get("instance_libelle"),
        titre: r.get("titre"),
        description: r.get("description"),
        porteurs_texte: r.get("porteurs_texte"),
        porteur_nom: r.get("porteur_nom"),
        depose_le,
        echeance: echeance_reponse(depose_le),
        en_retard: en_retard(depose_le, repondu_le, domain_eleve::horloge::jour_paris()),
        etat: r.get("etat"),
        avis_favorable: r.get("avis_favorable"),
        avis: r.get("avis"),
        transmis_le: r.get("transmis_le"),
        reponse: r.get("reponse"),
        repondu_le,
    }
}

async fn projet_vue(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<ProjetVue, EntDbError> {
    let sql = format!("{SELECT_PROJET} WHERE pj.etablissement_id = $1 AND pj.id = $2");
    let r = sqlx::query(&sql)
        .bind(etab)
        .bind(id)
        .fetch_optional(conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
    Ok(projet_de(&r))
}

/// Projets de l'établissement (ou des seules instances données), sans réponse d'abord, les plus anciens en tête.
async fn projets_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    instances: Option<&[Uuid]>,
) -> Result<Vec<ProjetVue>, EntDbError> {
    let sql = format!(
        "{SELECT_PROJET} WHERE pj.etablissement_id = $1 AND ($2::uuid[] IS NULL OR pj.instance_id = ANY($2))
          ORDER BY (pj.repondu_le IS NOT NULL), pj.depose_le, pj.cree_le LIMIT 200"
    );
    let rows = sqlx::query(&sql)
        .bind(etab)
        .bind(instances.map(<[Uuid]>::to_vec))
        .fetch_all(conn)
        .await
        .map_err(db)?;
    Ok(rows.iter().map(projet_de).collect())
}

fn formation_de(r: &sqlx::postgres::PgRow) -> FormationVue {
    FormationVue {
        id: r.get("id"),
        intitule: r.get("intitule"),
        date_formation: r.get("date_formation"),
        heure: r.get::<NaiveTime, _>("heure").format("%H:%M").to_string(),
        lieu: r.get("lieu"),
        presents: r.get("presents"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retard_apres_trente_jours() {
        let d = NaiveDate::from_ymd_opt(2026, 9, 1).unwrap();
        let limite = d + Duration::days(30);
        assert!(!en_retard(d, None, limite));
        assert!(en_retard(d, None, limite + Duration::days(1)));
        assert!(!en_retard(d, Some(limite), limite + Duration::days(60)));
        assert!(en_retard(
            d,
            Some(limite + Duration::days(1)),
            limite + Duration::days(60)
        ));
    }
}
