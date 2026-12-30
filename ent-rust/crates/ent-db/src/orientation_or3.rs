//! Socle 37 orientation, lot OR3 : entretiens d'orientation et rencontres obligatoires (`37_ORIENTATION.md` §8 ;
//! ORI-150 à 158, R-OR20). Migration 2744.
//!
//! - **Entretien** : demandé par la famille ou un personnel, planifié avec un responsable, tenu avec un compte rendu **minimal**
//!   (points abordés, suites convenues). La famille ne lit que les **suites publiées** (R-OR20) ; jamais les points abordés.
//! - **Rencontres obligatoires** : une campagne par niveau (3ᵉ, 2ᵈᵉ…) ouvre une rencontre attendue par élève actif ; le professeur
//!   principal (ou la direction) la propose, la famille confirme ou décline avec un motif, puis elle est marquée faite, refusée ou
//!   impossible (motif obligatoire). Tableau par classe pour relancer.
//! - **Accès** : la direction et le secrétariat (`orientation.gerer`) voient tout ; le professeur principal de l'élève agit sur ses
//!   élèves ; un responsable légal agit sur ses enfants. Rien d'autre.
//!   Hors lot (D-069) : créneau du socle 19, entretien avec la psychologue du socle 36 (ORI-160, 161), réunion collective (ORI-159),
//!   délégation d'un PP absent (ORI-162), élève majeur ou mineur demandant lui-même.

use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Role;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::orientation_or1::ori_evenement;
use crate::orientation_or2::{annee_ou_courante, texte_libre};
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus, texte_ligne};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const ENTRETIEN_DEMANDE: &str = "orientation.entretien_demande";
    pub const ENTRETIEN_PLANIFIE: &str = "orientation.entretien_planifie";
    pub const ENTRETIEN_TENU: &str = "orientation.entretien_tenu";
    pub const ENTRETIEN_ANNULE: &str = "orientation.entretien_annule";
    pub const RENCONTRES_OUVERTES: &str = "orientation.rencontres_ouvertes";
    pub const RENCONTRE_PROPOSEE: &str = "orientation.rencontre_proposee";
    pub const RENCONTRE_REPONDUE: &str = "orientation.rencontre_repondue";
    pub const RENCONTRE_CLOSE: &str = "orientation.rencontre_close";
}

/// Qui agit sur l'élève.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Acces {
    Gestion,
    ProfPrincipal,
    Famille,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DemandeEntretien {
    pub eleve_id: Uuid,
    pub motif: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PlanEntretien {
    pub responsable_user_id: Uuid,
    pub prevu_le: DateTime<Utc>,
    pub lieu: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CompteRendu {
    pub points_abordes: String,
    pub suites_convenues: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EntretienVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub demande_origine: String,
    pub motif: String,
    pub etat: String,
    pub responsable_user_id: Option<Uuid>,
    pub prevu_le: Option<DateTime<Utc>>,
    pub lieu: Option<String>,
    /// `None` pour la famille (R-OR20).
    pub points_abordes: Option<String>,
    /// Famille : seulement si publiées.
    pub suites_convenues: Option<String>,
    pub suites_publiees: bool,
    pub tenu_le: Option<DateTime<Utc>>,
    pub version: i32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OuvertureRencontres {
    pub annee_id: Option<Uuid>,
    pub niveau_id: Uuid,
    pub periode_debut: NaiveDate,
    pub periode_fin: NaiveDate,
}

#[derive(Debug, Clone, Serialize)]
pub struct CampagneRencontres {
    pub id: Uuid,
    pub niveau_id: Uuid,
    pub niveau: String,
    pub periode_debut: NaiveDate,
    pub periode_fin: NaiveDate,
    pub attendues: i64,
    pub proposees: i64,
    pub confirmees: i64,
    pub faites: i64,
    pub refusees: i64,
    pub impossibles: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct RencontreVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub etat: String,
    pub prevue_le: Option<DateTime<Utc>>,
    pub faite_le: Option<NaiveDate>,
    pub motif: Option<String>,
    pub version: i32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Proposition {
    pub prevue_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReponseFamille {
    pub accepte: bool,
    pub motif: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Cloture {
    /// `faite`, `refusee` ou `impossible`.
    pub issue: String,
    pub faite_le: Option<NaiveDate>,
    pub motif: Option<String>,
}

fn erreur_garde(e: sqlx::Error) -> EntDbError {
    if let sqlx::Error::Database(d) = &e {
        if d.code().as_deref() == Some("23514") {
            return refus(
                RefusMetier::Conflit,
                "L'état actuel ne permet plus cette action.",
            );
        }
        if d.is_unique_violation() {
            return refus(RefusMetier::Conflit, "Déjà présent.");
        }
        if d.is_foreign_key_violation() {
            return introuvable();
        }
    }
    db(e)
}

type LigneEntretien = (
    Uuid,
    Uuid,
    String,
    String,
    String,
    Option<Uuid>,
    Option<DateTime<Utc>>,
    Option<String>,
    Option<String>,
    Option<String>,
    bool,
    Option<DateTime<Utc>>,
    i32,
);

const SELECT_ENTRETIEN: &str = "SELECT id, eleve_id, demande_origine, motif, etat, responsable_user_id, prevu_le, lieu, points_abordes, suites_convenues, suites_publiees, tenu_le, version FROM ent_ori_entretien";

fn vue_entretien(l: LigneEntretien, famille: bool) -> EntretienVue {
    let (
        id,
        eleve_id,
        demande_origine,
        motif,
        etat,
        responsable_user_id,
        prevu_le,
        lieu,
        points,
        suites,
        suites_publiees,
        tenu_le,
        version,
    ) = l;
    EntretienVue {
        id,
        eleve_id,
        demande_origine,
        motif,
        etat,
        responsable_user_id,
        prevu_le,
        lieu,
        points_abordes: if famille { None } else { points },
        suites_convenues: if famille && !suites_publiees {
            None
        } else {
            suites
        },
        suites_publiees,
        tenu_le,
        version,
    }
}

impl PgEnt {
    /// Droit d'agir sur un élève : gestionnaire, professeur principal de l'élève, ou responsable légal ; sinon refus.
    pub(crate) async fn ori_acces_eleve(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Acces, EntDbError> {
        if Role::parse(role) == Some(Role::Parent) {
            let ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_eleve_lien_famille WHERE etablissement_id = $1 AND user_id = $2 AND eleve_id = $3 AND autorite_parentale)")
                .bind(etab).bind(acteur).bind(eleve).fetch_one(&mut *conn).await.map_err(db)?;
            return if ok {
                Ok(Acces::Famille)
            } else {
                Err(introuvable())
            };
        }
        let gestion = self.ori_gestion(etab, acteur, role).await.is_ok();
        let pp: bool = !gestion && sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM ent_mission m
                 JOIN ent_mission_type t ON t.id = m.type_id AND t.code = 'professeur_principal'
                 JOIN ent_mission_perimetre p ON p.etablissement_id = m.etablissement_id AND p.mission_id = m.id
                 JOIN ent_affectation a ON a.etablissement_id = m.etablissement_id AND a.classe_id = p.cible_id
                WHERE m.etablissement_id = $1 AND m.agent_id = $2 AND m.annule_le IS NULL
                  AND m.du <= ent_aujourdhui_etab($1) AND (m.au IS NULL OR m.au >= ent_aujourdhui_etab($1))
                  AND p.nature = 'classe' AND a.eleve_id = $3
                  AND a.date_debut <= ent_aujourdhui_etab($1) AND (a.date_fin IS NULL OR a.date_fin >= ent_aujourdhui_etab($1)))")
            .bind(etab).bind(acteur).bind(eleve).fetch_one(&mut *conn).await.map_err(db)?;
        if !gestion && !pp {
            return Err(EntDbError::Forbidden);
        }
        self.exiger_eleve_visible_conn(conn, etab, acteur, role, eleve)
            .await?;
        Ok(if gestion {
            Acces::Gestion
        } else {
            Acces::ProfPrincipal
        })
    }

    /// Lecture des rencontres et entretiens : l'élève lit les siens (vue famille : seules les suites publiées,
    /// ORI-153) ; les autres passent par [`Self::ori_acces_eleve`].
    async fn ori_acces_lecture(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Acces, EntDbError> {
        if Role::parse(role) == Some(Role::Eleve) {
            let soi: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2 AND eleve_id = $3)")
                .bind(etab).bind(acteur).bind(eleve).fetch_one(&mut *conn).await.map_err(db)?;
            return if soi {
                Ok(Acces::Famille)
            } else {
                Err(introuvable())
            };
        }
        self.ori_acces_eleve(conn, etab, acteur, role, eleve).await
    }

    // ── Entretiens (ORI-150 à 153) ──

    /// Demande un entretien d'orientation : la famille (pour son enfant) ou un personnel habilité. Rend l'identifiant.
    pub async fn orientation_entretien_demander_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        d: DemandeEntretien,
    ) -> Result<Uuid, EntDbError> {
        if !texte_libre(&d.motif, 500) {
            return Err(refus(
                RefusMetier::Invalide,
                "Le motif est obligatoire (500 caractères au plus).",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let acces = self
            .ori_acces_eleve(&mut tx, etab, acteur, role, d.eleve_id)
            .await?;
        let annee = annee_ou_courante(&mut tx, etab, None).await?;
        let en_cours: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_ori_entretien WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_id = $3 AND etat IN ('demande', 'planifie') AND demande_par = $4)")
            .bind(etab).bind(d.eleve_id).bind(annee).bind(acteur).fetch_one(&mut *tx).await.map_err(db)?;
        if en_cours {
            return Err(refus(
                RefusMetier::Conflit,
                "Une demande d'entretien est déjà en cours pour cet élève.",
            ));
        }
        let id = Uuid::new_v4();
        let origine = if acces == Acces::Famille {
            "famille"
        } else {
            "personnel"
        };
        sqlx::query("INSERT INTO ent_ori_entretien (id, etablissement_id, annee_id, eleve_id, demande_par, demande_origine, motif) VALUES ($1, $2, $3, $4, $5, $6, $7)")
            .bind(id).bind(etab).bind(annee).bind(d.eleve_id).bind(acteur).bind(origine).bind(d.motif.trim()).execute(&mut *tx).await.map_err(erreur_garde)?;
        ori_evenement(&mut tx, etab, types::ENTRETIEN_DEMANDE, id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Charge l'entretien (verrouillé) : (élève, état, responsable).
    async fn entretien_charge(
        conn: &mut PgConnection,
        etab: Uuid,
        id: Uuid,
    ) -> Result<(Uuid, String, Option<Uuid>), EntDbError> {
        sqlx::query_as("SELECT eleve_id, etat, responsable_user_id FROM ent_ori_entretien WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE")
            .bind(etab).bind(id).fetch_optional(conn).await.map_err(db)?.ok_or_else(introuvable)
    }

    /// Fixe le responsable, la date et le lieu : la demande devient un rendez-vous (ORI-151). Le responsable est un personnel de l'établissement.
    pub async fn orientation_entretien_planifier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        p: PlanEntretien,
    ) -> Result<(), EntDbError> {
        if p.lieu.as_deref().is_some_and(|l| !texte_ligne(l, 1, 300)) {
            return Err(refus(
                RefusMetier::Invalide,
                "Lieu de 300 caractères au plus.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, etat, _) = Self::entretien_charge(&mut tx, etab, id).await?;
        if self
            .ori_acces_eleve(&mut tx, etab, acteur, role, eleve)
            .await?
            == Acces::Famille
        {
            return Err(EntDbError::Forbidden);
        }
        if etat != "demande" && etat != "planifie" {
            return Err(refus(
                RefusMetier::Conflit,
                "Cet entretien n'est plus planifiable.",
            ));
        }
        let membre: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2 AND role NOT IN ('parent', 'eleve'))")
            .bind(etab).bind(p.responsable_user_id).fetch_one(&mut *tx).await.map_err(db)?;
        if !membre {
            return Err(introuvable());
        }
        // Une replanification d'un entretien déjà planifié reste planifiée (la garde SQL accepte l'état inchangé).
        sqlx::query("UPDATE ent_ori_entretien SET etat = 'planifie', responsable_user_id = $3, prevu_le = $4, lieu = $5, version = version + 1, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).bind(p.responsable_user_id).bind(p.prevu_le).bind(p.lieu.as_deref().map(str::trim)).execute(&mut *tx).await.map_err(erreur_garde)?;
        ori_evenement(&mut tx, etab, types::ENTRETIEN_PLANIFIE, id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Tient l'entretien et consigne le compte rendu minimal (ORI-152) : le responsable désigné ou un gestionnaire.
    pub async fn orientation_entretien_tenir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        c: CompteRendu,
    ) -> Result<(), EntDbError> {
        if !texte_libre(&c.points_abordes, 1500)
            || c.suites_convenues
                .as_deref()
                .is_some_and(|s| !texte_libre(s, 1500))
        {
            return Err(refus(
                RefusMetier::Invalide,
                "Points abordés obligatoires ; 1 500 caractères au plus par champ.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, etat, responsable) = Self::entretien_charge(&mut tx, etab, id).await?;
        let acces = self
            .ori_acces_eleve(&mut tx, etab, acteur, role, eleve)
            .await?;
        if acces == Acces::Famille || (acces != Acces::Gestion && responsable != Some(acteur)) {
            return Err(EntDbError::Forbidden);
        }
        if etat != "planifie" {
            return Err(refus(
                RefusMetier::Conflit,
                "Seul un entretien planifié se tient.",
            ));
        }
        sqlx::query("UPDATE ent_ori_entretien SET etat = 'tenu', tenu_le = now(), points_abordes = $3, suites_convenues = $4, version = version + 1, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).bind(c.points_abordes.trim()).bind(c.suites_convenues.as_deref().map(str::trim)).execute(&mut *tx).await.map_err(erreur_garde)?;
        ori_evenement(&mut tx, etab, types::ENTRETIEN_TENU, id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Publie les suites convenues à la famille (ORI-153) : une fois, jamais retirées ; le responsable ou un gestionnaire.
    pub async fn orientation_entretien_publier_suites_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, etat, responsable) = Self::entretien_charge(&mut tx, etab, id).await?;
        let acces = self
            .ori_acces_eleve(&mut tx, etab, acteur, role, eleve)
            .await?;
        if acces == Acces::Famille || (acces != Acces::Gestion && responsable != Some(acteur)) {
            return Err(EntDbError::Forbidden);
        }
        let suites: Option<String> = sqlx::query_scalar("SELECT suites_convenues FROM ent_ori_entretien WHERE etablissement_id = $1 AND id = $2").bind(etab).bind(id).fetch_one(&mut *tx).await.map_err(db)?;
        if etat != "tenu" || suites.is_none() {
            return Err(refus(
                RefusMetier::Conflit,
                "Il faut un entretien tenu avec des suites convenues.",
            ));
        }
        sqlx::query("UPDATE ent_ori_entretien SET suites_publiees = true, version = version + 1, modifie_le = now() WHERE etablissement_id = $1 AND id = $2 AND NOT suites_publiees")
            .bind(etab).bind(id).execute(&mut *tx).await.map_err(erreur_garde)?;
        crate::orientation_avis::prevenir_famille(
            &mut tx,
            etab,
            eleve,
            "orientation.suites",
            "Un compte rendu d'orientation est disponible",
            "Ouvrez ScolIA pour le lire.",
            id,
            format!("orientation.suites:{id}"),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Annule une demande ou un rendez-vous : le demandeur lui-même (famille comprise) ou un gestionnaire ou le PP.
    pub async fn orientation_entretien_annuler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, etat, _) = Self::entretien_charge(&mut tx, etab, id).await?;
        let acces = self
            .ori_acces_eleve(&mut tx, etab, acteur, role, eleve)
            .await?;
        let demandeur: Uuid = sqlx::query_scalar(
            "SELECT demande_par FROM ent_ori_entretien WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if acces == Acces::Famille && demandeur != acteur {
            return Err(EntDbError::Forbidden);
        }
        if etat != "demande" && etat != "planifie" {
            return Err(refus(
                RefusMetier::Conflit,
                "Cet entretien ne s'annule plus.",
            ));
        }
        sqlx::query("UPDATE ent_ori_entretien SET etat = 'annule', version = version + 1, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).execute(&mut *tx).await.map_err(erreur_garde)?;
        ori_evenement(&mut tx, etab, types::ENTRETIEN_ANNULE, id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Entretiens d'un élève : tout pour le personnel habilité ; pour la famille, sans les points abordés et seulement les suites publiées.
    pub async fn orientation_entretiens_eleve_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Vec<EntretienVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let acces = self
            .ori_acces_lecture(&mut tx, etab, acteur, role, eleve)
            .await?;
        let l: Vec<LigneEntretien> = sqlx::query_as(&format!("{SELECT_ENTRETIEN} WHERE etablissement_id = $1 AND eleve_id = $2 ORDER BY cree_le DESC, id LIMIT 200"))
            .bind(etab).bind(eleve).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|x| vue_entretien(x, acces == Acces::Famille))
            .collect())
    }

    /// File des entretiens à traiter (demandés ou planifiés) de l'année : gestionnaires.
    pub async fn orientation_entretiens_a_traiter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<EntretienVue>, EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_ou_courante(&mut tx, etab, None).await?;
        let l: Vec<LigneEntretien> = sqlx::query_as(&format!("{SELECT_ENTRETIEN} WHERE etablissement_id = $1 AND annee_id = $2 AND etat IN ('demande', 'planifie') ORDER BY (etat = 'demande') DESC, prevu_le NULLS FIRST, cree_le, id LIMIT 500"))
            .bind(etab).bind(annee).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(|x| vue_entretien(x, false)).collect())
    }

    // ── Rencontres obligatoires (ORI-154 à 158) ──

    /// Ouvre la campagne d'un niveau : une rencontre attendue par élève actif du niveau (affectation du jour). Une campagne par niveau et par année.
    pub async fn orientation_rencontres_ouvrir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        o: OuvertureRencontres,
    ) -> Result<Uuid, EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        if o.periode_fin < o.periode_debut {
            return Err(refus(
                RefusMetier::Invalide,
                "La période doit finir après son début.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_ou_courante(&mut tx, etab, o.annee_id).await?;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_ori_rencontre_campagne (id, etablissement_id, annee_id, niveau_id, periode_debut, periode_fin, ouverte_par) VALUES ($1, $2, $3, $4, $5, $6, $7)")
            .bind(id).bind(etab).bind(annee).bind(o.niveau_id).bind(o.periode_debut).bind(o.periode_fin).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        completer_rencontres(&mut tx, etab, id, o.niveau_id).await?;
        ori_evenement(&mut tx, etab, types::RENCONTRES_OUVERTES, id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Ajoute les élèves arrivés dans le niveau depuis l'ouverture (rejouable) ; rend le nombre de rencontres ajoutées.
    pub async fn orientation_rencontres_completer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
    ) -> Result<i64, EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let niveau: Uuid = sqlx::query_scalar("SELECT niveau_id FROM ent_ori_rencontre_campagne WHERE etablissement_id = $1 AND id = $2").bind(etab).bind(campagne)
            .fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        let n = completer_rencontres(&mut tx, etab, campagne, niveau).await?;
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    /// Campagnes de l'année avec leurs effectifs par état (gestionnaires).
    pub async fn orientation_rencontres_campagnes_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Option<Uuid>,
    ) -> Result<Vec<CampagneRencontres>, EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_ou_courante(&mut tx, etab, annee).await?;
        type L = (
            Uuid,
            Uuid,
            String,
            NaiveDate,
            NaiveDate,
            i64,
            i64,
            i64,
            i64,
            i64,
            i64,
        );
        let l: Vec<L> = sqlx::query_as(
            "SELECT c.id, c.niveau_id, n.libelle, c.periode_debut, c.periode_fin,
                    count(*) FILTER (WHERE r.etat = 'attendue'), count(*) FILTER (WHERE r.etat = 'proposee'), count(*) FILTER (WHERE r.etat = 'confirmee'),
                    count(*) FILTER (WHERE r.etat = 'faite'), count(*) FILTER (WHERE r.etat = 'refusee'), count(*) FILTER (WHERE r.etat = 'impossible')
               FROM ent_ori_rencontre_campagne c
               JOIN ent_niveau n ON n.etablissement_id = c.etablissement_id AND n.id = c.niveau_id
               LEFT JOIN ent_ori_rencontre r ON r.etablissement_id = c.etablissement_id AND r.campagne_id = c.id
              WHERE c.etablissement_id = $1 AND c.annee_id = $2
              GROUP BY c.id, c.niveau_id, n.libelle, c.periode_debut, c.periode_fin ORDER BY n.libelle, c.id LIMIT 100")
            .bind(etab).bind(annee).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(
                    id,
                    niveau_id,
                    niveau,
                    periode_debut,
                    periode_fin,
                    attendues,
                    proposees,
                    confirmees,
                    faites,
                    refusees,
                    impossibles,
                )| CampagneRencontres {
                    id,
                    niveau_id,
                    niveau,
                    periode_debut,
                    periode_fin,
                    attendues,
                    proposees,
                    confirmees,
                    faites,
                    refusees,
                    impossibles,
                },
            )
            .collect())
    }

    /// Tableau des rencontres d'une campagne : tous les élèves pour un gestionnaire, seulement les élèves de ses classes pour un professeur principal.
    pub async fn orientation_rencontres_tableau_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
    ) -> Result<Vec<RencontreVue>, EntDbError> {
        let gestion = self.ori_gestion(etab, acteur, role).await.is_ok();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_scalar::<_, Uuid>(
            "SELECT id FROM ent_ori_rencontre_campagne WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(campagne)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        type L = (
            Uuid,
            Uuid,
            String,
            String,
            Option<String>,
            String,
            Option<DateTime<Utc>>,
            Option<NaiveDate>,
            Option<String>,
            i32,
        );
        let l: Vec<L> = sqlx::query_as(
            "SELECT r.id, e.id, e.nom, e.prenom, cl.libelle, r.etat, r.prevue_le, r.faite_le, r.motif, r.version
               FROM ent_ori_rencontre r
               JOIN ent_eleve e ON e.etablissement_id = r.etablissement_id AND e.id = r.eleve_id
               LEFT JOIN ent_affectation a ON a.etablissement_id = r.etablissement_id AND a.eleve_id = r.eleve_id
                    AND a.date_debut <= ent_aujourdhui_etab($1) AND (a.date_fin IS NULL OR a.date_fin >= ent_aujourdhui_etab($1))
               LEFT JOIN ent_classe cl ON cl.etablissement_id = a.etablissement_id AND cl.id = a.classe_id
              WHERE r.etablissement_id = $1 AND r.campagne_id = $2
                AND ($4 OR EXISTS (
                      SELECT 1 FROM ent_mission m
                        JOIN ent_mission_type t ON t.id = m.type_id AND t.code = 'professeur_principal'
                        JOIN ent_mission_perimetre p ON p.etablissement_id = m.etablissement_id AND p.mission_id = m.id
                       WHERE m.etablissement_id = $1 AND m.agent_id = $3 AND m.annule_le IS NULL
                         AND m.du <= ent_aujourdhui_etab($1) AND (m.au IS NULL OR m.au >= ent_aujourdhui_etab($1))
                         AND p.nature = 'classe' AND p.cible_id = a.classe_id))
              ORDER BY cl.libelle NULLS LAST, e.nom, e.prenom, r.id LIMIT 1000")
            .bind(etab).bind(campagne).bind(acteur).bind(gestion).fetch_all(&mut *tx).await.map_err(db)?;
        let ids: Vec<Uuid> = l.iter().map(|x| x.1).collect();
        let caches = self
            .eleves_caches_au_tiers_conn(&mut tx, etab, acteur, role, &ids)
            .await?;
        tx.commit().await.map_err(db)?;
        if !gestion && l.is_empty() {
            // Ni gestionnaire ni professeur principal d'un élève de la campagne.
            return Err(EntDbError::Forbidden);
        }
        Ok(l.into_iter()
            .filter(|x| !caches.contains(&x.1))
            .map(
                |(id, eleve_id, nom, prenom, classe, etat, prevue_le, faite_le, motif, version)| {
                    RencontreVue {
                        id,
                        eleve_id,
                        nom,
                        prenom,
                        classe,
                        etat,
                        prevue_le,
                        faite_le,
                        motif,
                        version,
                    }
                },
            )
            .collect())
    }

    async fn rencontre_chargee(
        conn: &mut PgConnection,
        etab: Uuid,
        id: Uuid,
    ) -> Result<(Uuid, String), EntDbError> {
        sqlx::query_as("SELECT eleve_id, etat FROM ent_ori_rencontre WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE")
            .bind(etab).bind(id).fetch_optional(conn).await.map_err(db)?.ok_or_else(introuvable)
    }

    /// Propose une date à la famille (ORI-155) : professeur principal ou gestionnaire.
    pub async fn orientation_rencontre_proposer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        p: Proposition,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, etat) = Self::rencontre_chargee(&mut tx, etab, id).await?;
        if self
            .ori_acces_eleve(&mut tx, etab, acteur, role, eleve)
            .await?
            == Acces::Famille
        {
            return Err(EntDbError::Forbidden);
        }
        if !["attendue", "proposee", "confirmee"].contains(&etat.as_str()) {
            return Err(refus(RefusMetier::Conflit, "Cette rencontre est close."));
        }
        sqlx::query("UPDATE ent_ori_rencontre SET etat = 'proposee', prevue_le = $3, responsable_user_id = $4, motif = NULL, version = version + 1, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).bind(p.prevue_le).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        ori_evenement(&mut tx, etab, types::RENCONTRE_PROPOSEE, id, acteur).await?;
        crate::orientation_avis::prevenir_famille(
            &mut tx,
            etab,
            eleve,
            "orientation.rencontre",
            "Une rencontre d'orientation vous est proposée",
            "Ouvrez ScolIA pour répondre.",
            id,
            format!("orientation.rencontre:{id}:{}", p.prevue_le),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Réponse de la famille (ORI-156) : accepter la date proposée, ou décliner avec un motif (la rencontre est alors « refusée par la famille »).
    pub async fn orientation_rencontre_repondre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        r: ReponseFamille,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, etat) = Self::rencontre_chargee(&mut tx, etab, id).await?;
        if self
            .ori_acces_eleve(&mut tx, etab, acteur, role, eleve)
            .await?
            != Acces::Famille
        {
            return Err(EntDbError::Forbidden);
        }
        if etat != "proposee" {
            return Err(refus(RefusMetier::Conflit, "Aucune date n'est proposée."));
        }
        if r.accepte {
            sqlx::query("UPDATE ent_ori_rencontre SET etat = 'confirmee', version = version + 1, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
                .bind(etab).bind(id).execute(&mut *tx).await.map_err(erreur_garde)?;
        } else {
            let motif = r
                .motif
                .as_deref()
                .map(str::trim)
                .filter(|m| texte_libre(m, 500));
            let Some(motif) = motif else {
                return Err(refus(
                    RefusMetier::Invalide,
                    "Un refus porte un motif (500 caractères au plus).",
                ));
            };
            sqlx::query("UPDATE ent_ori_rencontre SET etat = 'refusee', motif = $3, version = version + 1, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
                .bind(etab).bind(id).bind(motif).execute(&mut *tx).await.map_err(erreur_garde)?;
        }
        ori_evenement(&mut tx, etab, types::RENCONTRE_REPONDUE, id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Clôt la rencontre (ORI-157) : faite (date), refusée par la famille ou impossible (motif obligatoire). Professeur principal ou gestionnaire.
    pub async fn orientation_rencontre_clore_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        c: Cloture,
    ) -> Result<(), EntDbError> {
        let motif = c.motif.as_deref().map(str::trim).filter(|m| !m.is_empty());
        if motif.is_some_and(|m| !texte_libre(m, 500)) {
            return Err(refus(
                RefusMetier::Invalide,
                "Motif de 500 caractères au plus.",
            ));
        }
        match c.issue.as_str() {
            "faite" if c.faite_le.is_some() => {}
            "refusee" | "impossible" if motif.is_some() => {}
            _ => {
                return Err(refus(
                    RefusMetier::Invalide,
                    "Faite : une date ; refusée ou impossible : un motif.",
                ))
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, _) = Self::rencontre_chargee(&mut tx, etab, id).await?;
        if self
            .ori_acces_eleve(&mut tx, etab, acteur, role, eleve)
            .await?
            == Acces::Famille
        {
            return Err(EntDbError::Forbidden);
        }
        let faite = (c.issue == "faite").then_some(c.faite_le).flatten();
        sqlx::query("UPDATE ent_ori_rencontre SET etat = $3, faite_le = $4, motif = $5, responsable_user_id = $6, version = version + 1, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).bind(&c.issue).bind(faite).bind(if c.issue == "faite" { None } else { motif }).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        ori_evenement(&mut tx, etab, types::RENCONTRE_CLOSE, id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Rencontres d'un élève (famille : les siennes seulement, avec la date proposée et l'état).
    pub async fn orientation_rencontres_eleve_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Vec<RencontreVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.ori_acces_lecture(&mut tx, etab, acteur, role, eleve)
            .await?;
        type L = (
            Uuid,
            Uuid,
            String,
            String,
            String,
            Option<DateTime<Utc>>,
            Option<NaiveDate>,
            Option<String>,
            i32,
        );
        let l: Vec<L> = sqlx::query_as(
            "SELECT r.id, e.id, e.nom, e.prenom, r.etat, r.prevue_le, r.faite_le, r.motif, r.version
               FROM ent_ori_rencontre r JOIN ent_eleve e ON e.etablissement_id = r.etablissement_id AND e.id = r.eleve_id
              WHERE r.etablissement_id = $1 AND r.eleve_id = $2 ORDER BY r.cree_le DESC, r.id LIMIT 20")
            .bind(etab).bind(eleve).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, eleve_id, nom, prenom, etat, prevue_le, faite_le, motif, version)| {
                    RencontreVue {
                        id,
                        eleve_id,
                        nom,
                        prenom,
                        classe: None,
                        etat,
                        prevue_le,
                        faite_le,
                        motif,
                        version,
                    }
                },
            )
            .collect())
    }
}

/// Crée la rencontre attendue de chaque élève actif du niveau (affectation du jour) qui n'en a pas encore dans la campagne.
async fn completer_rencontres(
    conn: &mut PgConnection,
    etab: Uuid,
    campagne: Uuid,
    niveau: Uuid,
) -> Result<i64, EntDbError> {
    let n = sqlx::query(
        "INSERT INTO ent_ori_rencontre (id, etablissement_id, campagne_id, eleve_id)
         SELECT gen_random_uuid(), $1, $2, x.id FROM (
            SELECT DISTINCT e.id FROM ent_eleve e
              JOIN ent_affectation a ON a.etablissement_id = e.etablissement_id AND a.eleve_id = e.id
               AND a.date_debut <= ent_aujourdhui_etab($1) AND (a.date_fin IS NULL OR a.date_fin >= ent_aujourdhui_etab($1))
              JOIN ent_classe c ON c.etablissement_id = a.etablissement_id AND c.id = a.classe_id AND c.niveau_id = $3
             WHERE e.etablissement_id = $1 AND e.status = 'actif' AND e.fusionne_dans IS NULL AND (e.date_sortie IS NULL OR e.date_sortie > ent_aujourdhui_etab($1))) x
         ON CONFLICT (etablissement_id, campagne_id, eleve_id) DO NOTHING")
        .bind(etab).bind(campagne).bind(niveau).execute(conn).await.map_err(erreur_garde)?.rows_affected();
    Ok(n as i64)
}
