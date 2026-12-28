//! **Réquisitions d'autorité et fin de contrat** (socle 27, lot G10, partie établissement ; §8.10, §13.4 ;
//! RGP-290 à RGP-293, CL27-25, CL27-61, R-RG24).
//!
//! * **Réquisition** (RGP-293) : la procédure se déroule hors plateforme ; ScolIA en tient le **registre**, gèle
//!   l'objet visé pendant la réquisition (motif `requisition`), trace chaque **remise** en ajout seul, et
//!   n'enregistre rien sans la **pièce de la réquisition** jointe.
//! * **Fin de contrat** : export final vérifié → archives remises (R-RG24) → approbation par **deux personnes
//!   distinctes** → suppression par le port [`SuppresseurEtablissement`] (la plateforme), à la date convenue.
//!   Les gardes sont aussi en base (trigger). L'**attestation** mentionne les sauvegardes.
//!
//! Hors de ce module (couche plateforme, à faire) : tableau du DPO de plusieurs établissements, demandes éclatées
//! par établissement, anonymisation des comptes inactifs (RGP-175), approbation côté éditeur (EDI).

use crate::conservation_moteur::{lever_gel_ligne, poser_gel, GelVue, MotifGel};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Days, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use serde::Serialize;
use sqlx::Row;
use std::future::Future;
use std::pin::Pin;
use uuid::Uuid;

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Sqlx(e)
}

fn invalide(m: &'static str) -> EntDbError {
    EntDbError::SaisieInvalide(m)
}

fn longueur(t: &str, min: usize, max: usize) -> bool {
    (min..=max).contains(&t.trim().chars().count())
}

/// Revue d'un gel de réquisition : trois mois, prolongeables.
const REVUE_REQUISITION_JOURS: u64 = 90;

/// Mention obligatoire de l'attestation (D-043 : 35 jours et 12 sauvegardes mensuelles).
pub const MENTION_SAUVEGARDES: &str = "Les données supprimées de la production subsistent dans les sauvegardes jusqu'à \
l'expiration de leur rétention (35 jours pour les sauvegardes quotidiennes, 12 mois pour les sauvegardes mensuelles), \
puis sont détruites.";

// ─── Réquisitions ──────────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Debug)]
pub struct RequisitionSaisie {
    pub reference: String,
    pub autorite: String,
    pub recue_le: NaiveDate,
    pub objet_type: String,
    pub objet_id: Uuid,
    pub piece_document_id: Uuid,
}

#[derive(Clone, Debug, Serialize)]
pub struct RequisitionVue {
    pub id: Uuid,
    pub reference: String,
    pub autorite: String,
    pub recue_le: NaiveDate,
    pub objet_type: String,
    pub objet_id: Uuid,
    pub etat: String,
    pub remises: i64,
}

const COL_REQ: &str =
    "r.id, r.reference, r.autorite, r.recue_le, r.objet_type, r.objet_id, r.etat, \
    (SELECT count(*) FROM cons_requisition_remise m WHERE m.etablissement_id = r.etablissement_id \
        AND m.requisition_id = r.id) AS remises";

fn req_de(r: &sqlx::postgres::PgRow) -> Result<RequisitionVue, EntDbError> {
    Ok(RequisitionVue {
        id: r.try_get("id").map_err(db)?,
        reference: r.try_get("reference").map_err(db)?,
        autorite: r.try_get("autorite").map_err(db)?,
        recue_le: r.try_get("recue_le").map_err(db)?,
        objet_type: r.try_get("objet_type").map_err(db)?,
        objet_id: r.try_get("objet_id").map_err(db)?,
        etat: r.try_get("etat").map_err(db)?,
        remises: r.try_get("remises").map_err(db)?,
    })
}

impl PgEnt {
    /// RGP-293 — enregistre une réquisition (droit `conservation.requisition.gerer`) : pièce jointe exigée, objet
    /// visé gelé aussitôt. Une référence ne s'enregistre qu'une fois.
    pub async fn conservation_enregistrer_requisition(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: RequisitionSaisie,
    ) -> Result<RequisitionVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConservationRequisitionGerer)
            .await?;
        if !longueur(&cmd.reference, 2, 120) || !longueur(&cmd.autorite, 2, 200) {
            return Err(invalide(
                "référence (2 à 120) et autorité (2 à 200 caractères) exigées",
            ));
        }
        let jour = self.aujourdhui_etablissement(etab).await?;
        if cmd.recue_le > jour {
            return Err(invalide(
                "une réquisition ne peut pas être reçue dans le futur",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO cons_requisition (id, etablissement_id, reference, autorite, recue_le, objet_type, objet_id,
                                           piece_document_id, enregistree_par_compte_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(id)
        .bind(etab)
        .bind(cmd.reference.trim())
        .bind(cmd.autorite.trim())
        .bind(cmd.recue_le)
        .bind(&cmd.objet_type)
        .bind(cmd.objet_id)
        .bind(cmd.piece_document_id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(ref d) if d.is_unique_violation() => {
                EntDbError::ConflitDossier("cette référence de réquisition est déjà enregistrée")
            }
            other => db(other),
        })?;
        let (gel, _): (GelVue, bool) = poser_gel(
            &mut tx,
            etab,
            &cmd.objet_type,
            cmd.objet_id,
            MotifGel::Requisition,
            Some(id),
            None,
            jour + Days::new(REVUE_REQUISITION_JOURS),
            Some((acteur, role)),
        )
        .await?;
        sqlx::query(
            "UPDATE cons_requisition SET gel_id = $3 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(gel.id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let r = sqlx::query(&format!(
            "SELECT {COL_REQ} FROM cons_requisition r WHERE r.etablissement_id = $1 AND r.id = $2"
        ))
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        req_de(&r)
    }

    /// Trace une remise d'éléments à l'autorité (ajout seul). Seulement pour une réquisition ouverte.
    pub async fn conservation_tracer_remise_requisition(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        requisition: Uuid,
        nature: &str,
        description: &str,
        accuse_document_id: Option<Uuid>,
    ) -> Result<RequisitionVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConservationRequisitionGerer)
            .await?;
        if !matches!(nature, "extrait" | "papier" | "autre") || !longueur(description, 3, 500) {
            return Err(invalide(
                "nature (extrait, papier, autre) et description (3 à 500 caractères) exigées",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let ouverte: Option<String> = sqlx::query_scalar(
            "SELECT etat FROM cons_requisition WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(requisition)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        match ouverte.as_deref() {
            None => return Err(EntDbError::Domain(DomainError::NotFound)),
            Some("recue") => {}
            Some(_) => return Err(EntDbError::ConflitDossier("cette réquisition est close")),
        }
        sqlx::query(
            "INSERT INTO cons_requisition_remise (id, etablissement_id, requisition_id, nature, description,
                                                  accuse_document_id, remis_par_compte_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(requisition)
        .bind(nature)
        .bind(description.trim())
        .bind(accuse_document_id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let r = sqlx::query(&format!(
            "SELECT {COL_REQ} FROM cons_requisition r WHERE r.etablissement_id = $1 AND r.id = $2"
        ))
        .bind(etab)
        .bind(requisition)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        req_de(&r)
    }

    /// Clôt une réquisition (motif exigé) et lève **son** gel ; un autre gel du même objet reste en place.
    pub async fn conservation_clore_requisition(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        requisition: Uuid,
        motif: &str,
    ) -> Result<RequisitionVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConservationRequisitionGerer)
            .await?;
        if !longueur(motif, 3, 500) {
            return Err(invalide("motif : entre 3 et 500 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let gel: Option<Uuid> = sqlx::query_scalar(
            "UPDATE cons_requisition SET etat = 'close', close_le = now(), close_par_compte_id = $3, close_motif = $4
              WHERE etablissement_id = $1 AND id = $2 AND etat = 'recue' RETURNING COALESCE(gel_id, id)",
        )
        .bind(etab)
        .bind(requisition)
        .bind(acteur)
        .bind(motif.trim())
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some(_) = gel else {
            return Err(EntDbError::ConflitDossier(
                "réquisition inconnue ou déjà close",
            ));
        };
        let gels: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM cons_gel WHERE etablissement_id = $1 AND motif = 'requisition' AND reference_id = $2
                AND leve_le IS NULL FOR UPDATE",
        )
        .bind(etab)
        .bind(requisition)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for g in gels {
            lever_gel_ligne(&mut tx, etab, g, "réquisition close", Some((acteur, role))).await?;
        }
        let r = sqlx::query(&format!(
            "SELECT {COL_REQ} FROM cons_requisition r WHERE r.etablissement_id = $1 AND r.id = $2"
        ))
        .bind(etab)
        .bind(requisition)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        req_de(&r)
    }

    /// Réquisitions de l'établissement (droit `conservation.requisition.gerer`).
    pub async fn conservation_requisitions(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<RequisitionVue>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConservationRequisitionGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let rows = sqlx::query(&format!(
            "SELECT {COL_REQ} FROM cons_requisition r WHERE r.etablissement_id = $1 ORDER BY r.recue_le DESC, r.id LIMIT 200"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        rows.iter().map(req_de).collect()
    }
}

// ─── Fin de contrat ────────────────────────────────────────────────────────────────────────────────

pub type PortFuture<'a> = Pin<Box<dyn Future<Output = Result<(), String>> + Send + 'a>>;

/// La plateforme supprime les données de l'établissement de la production. Idempotent.
pub trait SuppresseurEtablissement: Sync {
    fn supprimer(&self, etab: Uuid) -> PortFuture<'_>;
}

#[derive(Clone, Debug, Serialize)]
pub struct FinContratVue {
    pub id: Uuid,
    pub contrat_termine_le: NaiveDate,
    pub suppression_prevue_le: NaiveDate,
    pub etat: String,
    pub export_verifie: bool,
    pub archives_remises: bool,
    pub approbations: i64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Attestation {
    pub etablissement_id: Uuid,
    pub contrat_termine_le: NaiveDate,
    pub supprimee_le: DateTime<Utc>,
    pub export_reference: String,
    pub archives_remises_a: Option<String>,
    pub approbations: i64,
    pub mention_sauvegardes: &'static str,
}

const COL_FIN: &str = "f.id, f.contrat_termine_le, f.suppression_prevue_le, f.etat, \
    f.export_verifie_le IS NOT NULL AS ev, f.archives_remises_le IS NOT NULL AS ar, \
    (SELECT count(*) FROM cons_fin_contrat_approbation a WHERE a.etablissement_id = f.etablissement_id \
        AND a.fin_contrat_id = f.id) AS appr";

fn fin_de(r: &sqlx::postgres::PgRow) -> Result<FinContratVue, EntDbError> {
    Ok(FinContratVue {
        id: r.try_get("id").map_err(db)?,
        contrat_termine_le: r.try_get("contrat_termine_le").map_err(db)?,
        suppression_prevue_le: r.try_get("suppression_prevue_le").map_err(db)?,
        etat: r.try_get("etat").map_err(db)?,
        export_verifie: r.try_get("ev").map_err(db)?,
        archives_remises: r.try_get("ar").map_err(db)?,
        approbations: r.try_get("appr").map_err(db)?,
    })
}

impl PgEnt {
    async fn fin_ouverte(
        &self,
        c: &mut sqlx::PgConnection,
        etab: Uuid,
    ) -> Result<sqlx::postgres::PgRow, EntDbError> {
        sqlx::query(&format!(
            "SELECT {COL_FIN} FROM cons_fin_contrat f
              WHERE f.etablissement_id = $1 AND f.etat NOT IN ('supprimee', 'annulee') FOR UPDATE OF f"
        ))
        .bind(etab)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or(EntDbError::Domain(DomainError::NotFound))
    }

    /// RGP-290 — annonce la fin de contrat (droit `conservation.fin_contrat.preparer`), à la suite de
    /// l'événement `etablissement.contrat_termine` du socle 28.
    pub async fn conservation_annoncer_fin_contrat(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        contrat_termine_le: NaiveDate,
        suppression_prevue_le: NaiveDate,
    ) -> Result<FinContratVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConservationFinContratPreparer)
            .await?;
        if suppression_prevue_le < contrat_termine_le {
            return Err(invalide("la suppression ne précède pas la fin du contrat"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO cons_fin_contrat (id, etablissement_id, contrat_termine_le, suppression_prevue_le, cree_par_compte_id)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(id)
        .bind(etab)
        .bind(contrat_termine_le)
        .bind(suppression_prevue_le)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(ref d) if d.is_unique_violation() => {
                EntDbError::ConflitDossier("une fin de contrat est déjà en cours")
            }
            other => db(other),
        })?;
        let r = sqlx::query(&format!(
            "SELECT {COL_FIN} FROM cons_fin_contrat f WHERE f.etablissement_id = $1 AND f.id = $2"
        ))
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        fin_de(&r)
    }

    /// L'établissement a vérifié l'export final (manifeste) : référence exigée. Rouvre rien, ne supprime rien.
    pub async fn conservation_verifier_export_final(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        reference: &str,
    ) -> Result<FinContratVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConservationFinContratPreparer)
            .await?;
        if !longueur(reference, 2, 200) {
            return Err(invalide(
                "référence du manifeste : entre 2 et 200 caractères",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let f = self.fin_ouverte(&mut tx, etab).await?;
        let id: Uuid = f.try_get("id").map_err(db)?;
        if f.try_get::<String, _>("etat").map_err(db)? != "annoncee" {
            return Err(EntDbError::ConflitDossier("l'export a déjà été vérifié"));
        }
        sqlx::query(
            "UPDATE cons_fin_contrat SET etat = 'export_verifie', export_reference = $3, export_verifie_le = now(),
                    export_verifie_par_compte_id = $4 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(reference.trim())
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let r = sqlx::query(&format!(
            "SELECT {COL_FIN} FROM cons_fin_contrat f WHERE f.etablissement_id = $1 AND f.id = $2"
        ))
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        fin_de(&r)
    }

    /// R-RG24 — constate la remise des archives définitives et des catégories soumises à visa (à
    /// l'établissement repreneur ou au service d'archives, CL27-61).
    pub async fn conservation_constater_remise_archives(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        remises_a: &str,
        le: NaiveDate,
    ) -> Result<FinContratVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConservationFinContratPreparer)
            .await?;
        if !longueur(remises_a, 2, 200) {
            return Err(invalide(
                "destinataire des archives : entre 2 et 200 caractères",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let f = self.fin_ouverte(&mut tx, etab).await?;
        let id: Uuid = f.try_get("id").map_err(db)?;
        sqlx::query(
            "UPDATE cons_fin_contrat SET archives_remises_le = $3, archives_remises_a = $4
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(le)
        .bind(remises_a.trim())
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let r = sqlx::query(&format!(
            "SELECT {COL_FIN} FROM cons_fin_contrat f WHERE f.etablissement_id = $1 AND f.id = $2"
        ))
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        fin_de(&r)
    }

    /// RGP-291 — approuve la suppression (droit `conservation.fin_contrat.approuver`, rôle D-017), après la
    /// vérification de l'export. **Deux personnes distinctes** (fiches) : à la seconde, la suppression est
    /// approuvée.
    pub async fn conservation_approuver_suppression(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<FinContratVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConservationFinContratApprouver)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let f = self.fin_ouverte(&mut tx, etab).await?;
        let id: Uuid = f.try_get("id").map_err(db)?;
        if f.try_get::<String, _>("etat").map_err(db)? != "export_verifie" {
            return Err(EntDbError::ConflitDossier(
                "l'export final doit être vérifié avant d'approuver la suppression",
            ));
        }
        let personne: Uuid = sqlx::query_scalar(
            "SELECT p.id FROM ent_personne p WHERE p.etablissement_id = $1 AND p.user_id = $2 AND p.fusionnee_dans IS NULL",
        )
        .bind(etab)
        .bind(acteur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(EntDbError::Forbidden)?;
        let n = sqlx::query(
            "INSERT INTO cons_fin_contrat_approbation (id, etablissement_id, fin_contrat_id, par_compte_id, par_personne_id)
             VALUES ($1, $2, $3, $4, $5) ON CONFLICT DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(acteur)
        .bind(personne)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(EntDbError::ConflitDossier(
                "cette personne a déjà approuvé : une seconde personne est exigée",
            ));
        }
        let appr: i64 = f.try_get::<i64, _>("appr").map_err(db)? + 1;
        if appr >= 2 {
            sqlx::query("UPDATE cons_fin_contrat SET etat = 'suppression_approuvee' WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        let r = sqlx::query(&format!(
            "SELECT {COL_FIN} FROM cons_fin_contrat f WHERE f.etablissement_id = $1 AND f.id = $2"
        ))
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        fin_de(&r)
    }

    /// Annule une fin de contrat non exécutée (droit `conservation.fin_contrat.preparer`, motif exigé).
    pub async fn conservation_annuler_fin_contrat(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        motif: &str,
    ) -> Result<(), EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConservationFinContratPreparer)
            .await?;
        if !longueur(motif, 3, 500) {
            return Err(invalide("motif : entre 3 et 500 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        // Le même verrou que la suppression : on n'annonce jamais « annulée » pendant qu'elle efface.
        crate::conservation_effacement::verrouiller_destruction(&mut tx, etab).await?;
        let f = self.fin_ouverte(&mut tx, etab).await?;
        let id: Uuid = f.try_get("id").map_err(db)?;
        sqlx::query("UPDATE cons_fin_contrat SET etat = 'annulee', annulee_motif = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(motif.trim())
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await?;
        Ok(())
    }

    /// RGP-291, RGP-292 — supprime les données de l'établissement à la date convenue. Appel système (la
    /// plateforme). Refusé sans deux approbations, sans export vérifié, avant la date, tant que la remise des
    /// archives n'est pas constatée (**R-RG24**), ou tant qu'un gel ou une réquisition reste ouvert. Rend
    /// l'**attestation** (calculée avant la suppression : la table disparaît avec l'établissement).
    pub async fn conservation_supprimer_etablissement(
        &self,
        etab: Uuid,
        jour: NaiveDate,
        suppresseur: &dyn SuppresseurEtablissement,
    ) -> Result<Attestation, EntDbError> {
        // Cette transaction ne tient que le verrou de destruction, jusqu'à la fin de la suppression : un gel ou une demande
        // posé entre le contrôle et la suppression attend, au lieu d'être détruit avec le reste.
        let mut garde = TenantTx::begin(self.pool(), etab).await?;
        crate::conservation_effacement::verrouiller_destruction(&mut garde, etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let f = self.fin_ouverte(&mut tx, etab).await?;
        let (id, etat, prevue, termine): (Uuid, String, NaiveDate, NaiveDate) = (
            f.try_get("id").map_err(db)?,
            f.try_get("etat").map_err(db)?,
            f.try_get("suppression_prevue_le").map_err(db)?,
            f.try_get("contrat_termine_le").map_err(db)?,
        );
        if etat != "suppression_approuvee" {
            return Err(EntDbError::ConflitDossier(
                "la suppression n'est pas approuvée par deux personnes",
            ));
        }
        if jour < prevue {
            return Err(EntDbError::ConflitDossier(
                "la date convenue de suppression n'est pas atteinte",
            ));
        }
        let remises: Option<String> = sqlx::query_scalar(
            "SELECT archives_remises_a FROM cons_fin_contrat WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if remises.is_none() {
            return Err(EntDbError::ConflitDossier(
                "la remise des archives n'est pas constatée (R-RG24)",
            ));
        }
        let gel_ouvert: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM cons_gel WHERE etablissement_id = $1 AND leve_le IS NULL)
                 OR EXISTS (SELECT 1 FROM ent_dis_gel WHERE etablissement_id = $1 AND leve_le IS NULL)
                 OR EXISTS (SELECT 1 FROM cons_requisition WHERE etablissement_id = $1 AND etat = 'recue')
                 OR EXISTS (SELECT 1 FROM rgp_demande WHERE etablissement_id = $1 AND etat NOT IN ('close', 'refusee'))",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if gel_ouvert {
            return Err(EntDbError::ConflitDossier(
                "un gel ou une demande de droit reste ouvert (réquisition, contentieux, disciplinaire…) : rien n'est supprimé",
            ));
        }
        let export: String = sqlx::query_scalar(
            "SELECT export_reference FROM cons_fin_contrat WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let approbations: i64 = f.try_get("appr").map_err(db)?;
        tx.commit().await?;

        let supprimee_le = Utc::now();
        suppresseur.supprimer(etab).await.map_err(|_| {
            EntDbError::ConflitDossier(
                "la plateforme n'a pas pu supprimer les données : rien n'est attesté",
            )
        })?;
        garde.commit().await?;
        // Les lignes ont normalement disparu avec l'établissement ; si elles existent encore, on date la suppression.
        if let Ok(mut tx) = TenantTx::begin(self.pool(), etab).await {
            let _ = sqlx::query(
                "UPDATE cons_fin_contrat SET etat = 'supprimee', supprimee_le = $3 WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(id)
            .bind(supprimee_le)
            .execute(&mut *tx)
            .await;
            let _ = tx.commit().await;
        }
        Ok(Attestation {
            etablissement_id: etab,
            contrat_termine_le: termine,
            supprimee_le,
            export_reference: export,
            archives_remises_a: remises,
            approbations,
            mention_sauvegardes: MENTION_SAUVEGARDES,
        })
    }
}
