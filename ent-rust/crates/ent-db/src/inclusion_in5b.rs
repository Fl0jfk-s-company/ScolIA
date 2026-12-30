//! Socle 35 inclusion, lot IN5b : bilans des professeurs avant la réunion (`35_INCLUSION.md` §13.8 ; INC-202, 203).
//! Migration 6424.
//!
//! - **Demander les bilans** (INC-202) : le référent ou la direction ouvre, une fois, la collecte pour une réunion planifiée
//!   (date limite facultative, jamais après la réunion). La notification des professeurs viendra avec le socle 8
//!   (événement publié) ; en attendant, chacun retrouve ses demandes dans « mes bilans à rédiger ».
//! - **Saisir son bilan** (INC-203) : un membre du personnel qui a le droit de lire les aménagements de l'élève (ses classes)
//!   écrit un bilan de matière, scellé, **sans diagnostic** (refusé s'il nomme un trouble), un par auteur et matière, tant
//!   que la réunion est planifiée et la date limite non dépassée.
//! - **Lire les bilans** : le référent ou la direction, tracé dans le journal (objet `reunion`, sans contenu).
//!
//! Événements à enveloppe neutre (identifiants seulement).

use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Role;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::inclusion_in1::{evenement, inc_tracer};
use crate::inclusion_in2::nomme_un_diagnostic;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::sante_s2c::jour_etab;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const BILAN_DEMANDE: &str = "inclusion.bilan_demande";
}

const T_BILAN: &str = "ent_inc_reunion_bilan";
pub const BILAN_MAX: usize = 4000;
const MATIERE_MAX: usize = 80;
const BILANS_PAR_REUNION_MAX: i64 = 100;
const DEMANDES_MAX: i64 = 300;
const BILANS_PAR_AUTEUR_MAX: i64 = 10;

#[derive(Debug, Clone, Deserialize)]
pub struct DemanderBilans {
    /// Date limite facultative : au plus le jour de la réunion.
    pub limite: Option<NaiveDate>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouveauBilan {
    pub matiere: String,
    pub texte: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct BilanDemande {
    pub reunion_id: Uuid,
    pub limite: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BilanVue {
    pub id: Uuid,
    pub auteur: Uuid,
    pub matiere: String,
    pub texte: String,
    pub le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BilansReunion {
    pub demande: Option<BilanDemande>,
    pub bilans: Vec<BilanVue>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BilanARediger {
    pub reunion_id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub jour: NaiveDate,
    pub limite: Option<NaiveDate>,
    /// Matières déjà rédigées par moi pour cette réunion.
    pub deja_rediges: Vec<String>,
}

impl PgEnt {
    /// Ouvre la collecte des bilans d'une réunion planifiée (INC-202).
    pub async fn inclusion_reunion_bilans_demander_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        d: DemanderBilans,
    ) -> Result<BilanDemande, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        let (eleve, statut, jour_reunion): (Uuid, String, NaiveDate) = sqlx::query_as(
            "SELECT eleve_id, statut, jour FROM ent_inc_reunion WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab).bind(id).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        self.exiger_eleve_visible_conn(&mut tx, etab, acteur, role, eleve)
            .await?;
        if statut != "planifiee" {
            return Err(refus(
                RefusMetier::Conflit,
                "Les bilans se demandent avant la réunion.",
            ));
        }
        if jour_reunion < jour {
            return Err(refus(
                RefusMetier::Conflit,
                "La réunion est passée : reportez-la ou déclarez-la tenue.",
            ));
        }
        if let Some(l) = d.limite {
            if l < jour || l > jour_reunion {
                return Err(refus(
                    RefusMetier::Invalide,
                    "La date limite se place entre aujourd'hui et le jour de la réunion.",
                ));
            }
        }
        let ins = sqlx::query("INSERT INTO ent_inc_bilan_demande (id, etablissement_id, reunion_id, limite, cree_par) VALUES ($1, $2, $3, $4, $5)")
            .bind(Uuid::new_v4()).bind(etab).bind(id).bind(d.limite).bind(acteur).execute(&mut *tx).await;
        if let Err(sqlx::Error::Database(e)) = &ins {
            if e.is_unique_violation() {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Les bilans ont déjà été demandés pour cette réunion.",
                ));
            }
        }
        ins.map_err(db)?;
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "reunion",
            "modifier",
        )
        .await?;
        evenement(&mut tx, etab, types::BILAN_DEMANDE, id, Some(eleve), acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(BilanDemande {
            reunion_id: id,
            limite: d.limite,
        })
    }

    /// Saisit son bilan de matière (INC-203) ; renvoie l'identifiant du bilan.
    pub async fn inclusion_reunion_bilan_saisir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        n: NouveauBilan,
    ) -> Result<Uuid, EntDbError> {
        let matiere = n.matiere.trim().to_string();
        let texte = n.texte.trim().to_string();
        if matiere.is_empty() || matiere.chars().count() > MATIERE_MAX {
            return Err(refus(
                RefusMetier::Invalide,
                "Indiquez la matière (80 caractères au plus).",
            ));
        }
        let nb = texte.chars().count();
        if nb == 0 || nb > BILAN_MAX {
            return Err(refus(
                RefusMetier::Invalide,
                "Le bilan tient en 4000 caractères au plus.",
            ));
        }
        if nomme_un_diagnostic(&texte) || nomme_un_diagnostic(&matiere) {
            return Err(refus(
                RefusMetier::Invalide,
                "Décrivez ce que vous observez en classe, sans nommer de trouble ni de diagnostic.",
            ));
        }
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleve: Uuid = sqlx::query_scalar(
            "SELECT eleve_id FROM ent_inc_reunion WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        tx.rollback().await.map_err(db)?;
        // Le droit se contrôle sur l'élève de la réunion, hors transaction ; un refus ne révèle pas l'existence de la réunion.
        if self.in3_personnel(etab, acteur, role, eleve).await.is_err() {
            return Err(introuvable());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = jour_etab(&mut tx, etab).await?;
        let (statut,): (String,) = sqlx::query_as(
            "SELECT statut FROM ent_inc_reunion WHERE etablissement_id = $1 AND id = $2 FOR SHARE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let demande: Option<(Option<NaiveDate>,)> = sqlx::query_as("SELECT limite FROM ent_inc_bilan_demande WHERE etablissement_id = $1 AND reunion_id = $2")
            .bind(etab).bind(id).fetch_optional(&mut *tx).await.map_err(db)?;
        let Some((limite,)) = demande else {
            return Err(refus(
                RefusMetier::Conflit,
                "Aucun bilan n'a été demandé pour cette réunion.",
            ));
        };
        if statut != "planifiee" || limite.is_some_and(|l| l < jour) {
            return Err(refus(
                RefusMetier::Conflit,
                "La collecte des bilans est close.",
            ));
        }
        let miens: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_inc_reunion_bilan WHERE etablissement_id = $1 AND reunion_id = $2 AND auteur = $3")
            .bind(etab).bind(id).bind(acteur).fetch_one(&mut *tx).await.map_err(db)?;
        if miens >= BILANS_PAR_AUTEUR_MAX {
            return Err(refus(
                RefusMetier::Conflit,
                "Dix matières au plus par réunion.",
            ));
        }
        let bid = Uuid::new_v4();
        let scelle = self
            .infirmerie_repo()
            .champs()
            .sceller(T_BILAN, "texte", bid, &texte)?;
        let ins = sqlx::query("INSERT INTO ent_inc_reunion_bilan (id, etablissement_id, reunion_id, auteur, matiere, texte) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(bid).bind(etab).bind(id).bind(acteur).bind(&matiere).bind(scelle).execute(&mut *tx).await;
        if let Err(sqlx::Error::Database(e)) = &ins {
            if e.is_unique_violation() {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Vous avez déjà rédigé un bilan pour cette matière.",
                ));
            }
        }
        ins.map_err(db)?;
        inc_tracer(&mut tx, etab, acteur, role, Some(eleve), "reunion", "creer").await?;
        tx.commit().await.map_err(db)?;
        Ok(bid)
    }

    /// Les bilans d'une réunion, pour le référent ou la direction.
    pub async fn inclusion_reunion_bilans_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<BilansReunion, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        let eleve: Uuid = sqlx::query_scalar(
            "SELECT eleve_id FROM ent_inc_reunion WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        self.exiger_eleve_visible_conn(&mut tx, etab, acteur, role, eleve)
            .await?;
        let demande: Option<(Option<NaiveDate>,)> = sqlx::query_as("SELECT limite FROM ent_inc_bilan_demande WHERE etablissement_id = $1 AND reunion_id = $2")
            .bind(etab).bind(id).fetch_optional(&mut *tx).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, String, DateTime<Utc>, String)> = sqlx::query_as(
            "SELECT id, auteur, matiere, cree_le, texte FROM ent_inc_reunion_bilan WHERE etablissement_id = $1 AND reunion_id = $2
              ORDER BY cree_le LIMIT $3")
            .bind(etab).bind(id).bind(BILANS_PAR_REUNION_MAX).fetch_all(&mut *tx).await.map_err(db)?;
        inc_tracer(&mut tx, etab, acteur, role, Some(eleve), "reunion", "lire").await?;
        tx.commit().await.map_err(db)?;
        let champs = self.infirmerie_repo().champs();
        let mut bilans = Vec::with_capacity(l.len());
        for (bid, auteur, matiere, le, stocke) in l {
            bilans.push(BilanVue {
                id: bid,
                auteur,
                matiere,
                le,
                texte: champs.ouvrir(T_BILAN, "texte", bid, &stocke)?,
            });
        }
        Ok(BilansReunion {
            demande: demande.map(|(limite,)| BilanDemande {
                reunion_id: id,
                limite,
            }),
            bilans,
        })
    }

    /// Mes bilans à rédiger : demandes ouvertes pour les élèves dont j'ai le droit de lire les aménagements.
    pub async fn inclusion_mes_bilans_a_rediger_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<BilanARediger>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = jour_etab(&mut tx, etab).await?;
        let l: Vec<(Uuid, Uuid, String, String, NaiveDate, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT r.id, r.eleve_id, e.nom, e.prenom, r.jour, b.limite
               FROM ent_inc_bilan_demande b
               JOIN ent_inc_reunion r ON r.etablissement_id = b.etablissement_id AND r.id = b.reunion_id
               JOIN ent_eleve e ON e.etablissement_id = r.etablissement_id AND e.id = r.eleve_id
              WHERE b.etablissement_id = $1 AND r.statut = 'planifiee' AND (b.limite IS NULL OR b.limite >= $2::date)
              ORDER BY r.jour, e.nom LIMIT $3")
            .bind(etab).bind(jour).bind(DEMANDES_MAX).fetch_all(&mut *tx).await.map_err(db)?;
        // La transaction est close avant les contrôles de droit (qui prennent chacun une connexion) : pas d'attente croisée.
        tx.commit().await.map_err(db)?;
        let mut visibles = Vec::new();
        for c in l {
            if self.in3_personnel(etab, acteur, role, c.1).await.is_ok() {
                visibles.push(c);
            }
            if visibles.len() >= 100 {
                break;
            }
        }
        let ids: Vec<Uuid> = visibles.iter().map(|c| c.0).collect();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let faits: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT reunion_id, matiere FROM ent_inc_reunion_bilan WHERE etablissement_id = $1 AND reunion_id = ANY($2) AND auteur = $3 ORDER BY matiere")
            .bind(etab).bind(&ids).bind(acteur).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        let v: Vec<BilanARediger> = visibles
            .into_iter()
            .map(
                |(reunion_id, eleve_id, nom, prenom, jour_r, limite)| BilanARediger {
                    reunion_id,
                    eleve_id,
                    nom,
                    prenom,
                    jour: jour_r,
                    limite,
                    deja_rediges: faits
                        .iter()
                        .filter(|f| f.0 == reunion_id)
                        .map(|f| f.1.clone())
                        .collect(),
                },
            )
            .collect();
        Ok(v)
    }
}
