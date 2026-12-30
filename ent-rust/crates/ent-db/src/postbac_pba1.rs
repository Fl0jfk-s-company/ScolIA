//! Socle 51 (post-bac et apprentissage), lots PBA0 et PBA1 (`docs/socles/51_POST_BAC_APPRENTISSAGE.md` §7, §20.1 ; R-PBA2,
//! R-PBA3 ; PBA-102 à PBA-105 ; défauts PBD-01 et PBD-02) : le statut d'apprenant est une **période datée**.
//!
//! * une période `[du, au)` par élève, sans chevauchement (contrainte de la base) ; **jamais réécrite** : changer de statut ferme
//!   la période ouverte à la date du fait et en ouvre une nouvelle ; seule la fermeture est possible ;
//! * un changement **à venir** (contrat qui commence plus tard) peut être annulé tant qu'il n'a pas pris effet ;
//! * la colonne annuelle `ent_eleve_inscription.statut_apprenant` n'est plus qu'une **projection** (statut au jour de rentrée,
//!   puis statut courant) ; écrite à la main sur une année commencée avec des faits, elle est refusée (PBD-01, PBA0) ;
//! * la **reprise** (PBA-105) propose une période par inscription sans période ; « autre » n'est **jamais** converti seul ;
//! * chaque geste est écrit au journal en ajout seul ; droits : `eleves.scolarite.gerer` (écriture, propositions),
//!   `eleves.lire` sur l'élève (historique).
//!
//! Dates : le jour de l'établissement vient de la base (`ent_jour_etablissement`), jamais de l'horloge du serveur.

use crate::internat_nuit::{conflit, db, refus};
use crate::outbox::Publier;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::NaiveDate;
use domain_eleve::{DomainError, StatutApprenant};
use ent_auth::Action;
use ent_events::{types, AggregateKind, MetierEventDraft};
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use uuid::Uuid;

pub const SOURCES_STATUT: [&str; 5] = ["inscription", "contrat", "rupture", "decision", "reprise"];

/// Une période de statut, telle que stockée.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct PeriodeStatut {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub statut: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub source: String,
    pub source_ref: Option<Uuid>,
}

const COL_PERIODE: &str = "id, eleve_id, statut, du, au, source, source_ref";

/// Un changement demandé (PBA-102 ouvre, PBA-103 change).
#[derive(Debug, Clone)]
pub struct ChangementStatut {
    pub etablissement_id: Uuid,
    pub eleve_id: Uuid,
    pub statut: StatutApprenant,
    pub date_effet: NaiveDate,
    pub source: String,
    pub source_ref: Option<Uuid>,
    pub motif: Option<String>,
}

/// Une proposition de reprise (PBA-105).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropositionReprise {
    pub eleve_id: Uuid,
    pub inscription_id: Uuid,
    pub statut_colonne: String,
    /// `None` pour « autre » : jamais converti seul, la direction choisit.
    pub statut_propose: Option<String>,
    pub du: NaiveDate,
}

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

fn controler_motif(m: &Option<String>) -> Result<(), EntDbError> {
    match m {
        Some(t) if t.trim().is_empty() || t.chars().count() > 500 => {
            Err(refus("motif vide ou trop long (500 caractères)"))
        }
        _ => Ok(()),
    }
}

fn controler_source(source: &str, source_ref: Option<Uuid>) -> Result<(), EntDbError> {
    if !SOURCES_STATUT.contains(&source) {
        return Err(refus("source de statut inconnue"));
    }
    if source_ref.is_some() && !matches!(source, "contrat" | "rupture" | "decision") {
        return Err(refus(
            "seule une source contrat, rupture ou décision cite une pièce",
        ));
    }
    Ok(())
}

async fn journaliser(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    statut_id: Uuid,
    acteur: Option<Uuid>,
    action: &str,
    avant: Option<&str>,
    apres: Option<&str>,
    date_effet: Option<NaiveDate>,
    motif: Option<&str>,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_eleve_statut_journal (id, etablissement_id, eleve_id, statut_id, acteur_user_id, action, \
                valeur_avant, valeur_apres, date_effet, motif) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(eleve)
    .bind(statut_id)
    .bind(acteur)
    .bind(action)
    .bind(avant)
    .bind(apres)
    .bind(date_effet)
    .bind(motif)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// Statut au jour `jour` (R-PBA3 : les règles se déduisent du statut À LA DATE DU FAIT).
async fn statut_au(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    jour: NaiveDate,
) -> Result<Option<String>, EntDbError> {
    let r: Option<(String,)> = sqlx::query_as(
        "SELECT statut FROM ent_eleve_statut WHERE etablissement_id = $1 AND eleve_id = $2 \
           AND du <= $3 AND (au IS NULL OR au > $3)",
    )
    .bind(etab)
    .bind(eleve)
    .bind(jour)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    Ok(r.map(|(s,)| s))
}

/// La scolarisation qui couvre `jour` ; sans elle, pas de statut (l'élève n'est pas dans l'établissement).
async fn scolarisation_couvrant(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    jour: NaiveDate,
) -> Result<Uuid, EntDbError> {
    let r: Option<(Uuid,)> = sqlx::query_as(
        "SELECT id FROM ent_eleve_scolarisation WHERE etablissement_id = $1 AND eleve_id = $2 \
           AND date_entree <= $3 AND (date_sortie IS NULL OR date_sortie > $3) ORDER BY date_entree DESC LIMIT 1",
    )
    .bind(etab)
    .bind(eleve)
    .bind(jour)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    r.map(|(i,)| i)
        .ok_or_else(|| conflit("l'élève n'est pas scolarisé à cette date"))
}

/// Projection : la colonne annuelle suit les périodes (statut au jour de rentrée avant la rentrée, courant ensuite).
async fn projeter(conn: &mut PgConnection, etab: Uuid, eleve: Uuid) -> Result<(), EntDbError> {
    let lignes: Vec<(Uuid, String, NaiveDate)> = sqlx::query_as(
        "SELECT i.id, i.statut_apprenant, \
                LEAST(GREATEST(ent_jour_etablissement($1), i.date_debut), COALESCE(i.date_fin, ent_jour_etablissement($1))) \
           FROM ent_eleve_inscription i \
          WHERE i.etablissement_id = $1 AND i.eleve_id = $2 AND i.etat <> 'annulee' AND i.date_debut IS NOT NULL",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    for (id, actuel, ref_jour) in lignes {
        let Some(s) = statut_au(conn, etab, eleve, ref_jour).await? else {
            continue;
        };
        if s != actuel {
            sqlx::query("SELECT set_config('ent.statut_projection', 'on', true)")
                .execute(&mut *conn)
                .await
                .map_err(db)?;
            sqlx::query("UPDATE ent_eleve_inscription SET statut_apprenant = $3, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .bind(&s)
                .execute(&mut *conn)
                .await
                .map_err(db)?;
            sqlx::query("SELECT set_config('ent.statut_projection', 'off', true)")
                .execute(&mut *conn)
                .await
                .map_err(db)?;
        }
    }
    Ok(())
}

/// Événement `eleve.statut_*` écrit dans la transaction du fait (identifiants et codes seulement).
async fn annoncer(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    acteur: Uuid,
    type_name: &str,
    p: (Uuid, &str, NaiveDate, &str),
) -> Result<(), EntDbError> {
    conn.publier(MetierEventDraft {
        etablissement_id: etab,
        type_name: type_name.to_string(),
        aggregate: AggregateKind::Eleve,
        aggregate_id: eleve,
        eleve_id: Some(eleve),
        payload: serde_json::json!({"eleve_id": eleve, "statut_id": p.0, "statut": p.1, "du": p.2, "source": p.3}),
        actor_user_id: Some(acteur.to_string()),
    })
    .await?;
    Ok(())
}

/// Règle pure d'un changement ou d'une ouverture, partagée entre le geste unitaire et l'aperçu en masse.
/// `Ok(true)` : une période existe (changement) ; `Ok(false)` : première période (ouverture).
pub fn regle_de_pose(
    der: Option<&PeriodeStatut>,
    statut: &str,
    date_effet: NaiveDate,
) -> Result<bool, &'static str> {
    let Some(d) = der else { return Ok(false) };
    match d.au {
        None if date_effet <= d.du => {
            Err("la date d'effet doit suivre le début du statut en cours")
        }
        None if d.statut == statut => Err("le statut est déjà celui en cours"),
        Some(au) if date_effet < au => Err("la date d'effet précède la fin du dernier statut"),
        _ => Ok(true),
    }
}

/// Ouvre ou change (selon `der`) dans la transaction de l'appelant : fermeture, insertion, journal, projection, événement.
async fn poser(
    conn: &mut PgConnection,
    acteur: Uuid,
    cmd: &ChangementStatut,
    der: Option<PeriodeStatut>,
) -> Result<PeriodeStatut, EntDbError> {
    let (etab, eleve) = (cmd.etablissement_id, cmd.eleve_id);
    let change = regle_de_pose(der.as_ref(), cmd.statut.code(), cmd.date_effet).map_err(conflit)?;
    let scol = scolarisation_couvrant(conn, etab, eleve, cmd.date_effet).await?;
    if let Some(d) = der.as_ref().filter(|d| d.au.is_none()) {
        sqlx::query("UPDATE ent_eleve_statut SET au = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(d.id)
            .bind(cmd.date_effet)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
        journaliser(
            conn,
            etab,
            eleve,
            d.id,
            Some(acteur),
            "ferme",
            Some(&d.statut),
            None,
            Some(cmd.date_effet),
            None,
        )
        .await?;
    }
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_eleve_statut (id, etablissement_id, eleve_id, scolarisation_id, statut, du, source, source_ref, cree_par_user_id) \
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
    )
    .bind(id)
    .bind(etab)
    .bind(eleve)
    .bind(scol)
    .bind(cmd.statut.code())
    .bind(cmd.date_effet)
    .bind(&cmd.source)
    .bind(cmd.source_ref)
    .bind(acteur)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    let (action, avant, evenement) = if change {
        (
            "change",
            der.as_ref().map(|d| d.statut.as_str()),
            types::ELEVE_STATUT_CHANGE,
        )
    } else {
        ("ouvert", None, types::ELEVE_STATUT_OUVERT)
    };
    journaliser(
        conn,
        etab,
        eleve,
        id,
        Some(acteur),
        action,
        avant,
        Some(cmd.statut.code()),
        Some(cmd.date_effet),
        cmd.motif.as_deref(),
    )
    .await?;
    projeter(conn, etab, eleve).await?;
    annoncer(
        conn,
        etab,
        eleve,
        acteur,
        evenement,
        (id, cmd.statut.code(), cmd.date_effet, &cmd.source),
    )
    .await?;
    let sql = format!(
        "SELECT {COL_PERIODE} FROM ent_eleve_statut WHERE etablissement_id = $1 AND id = $2"
    );
    sqlx::query_as(&sql)
        .bind(etab)
        .bind(id)
        .fetch_one(conn)
        .await
        .map_err(db)
}

/// Un changement demandé pour plusieurs élèves à la fois (PBA-271) : élèves désignés et/ou membres d'un groupe à la date d'effet.
#[derive(Debug, Clone)]
pub struct DemandeMasse {
    pub etablissement_id: Uuid,
    pub eleve_ids: Vec<Uuid>,
    pub groupe_id: Option<Uuid>,
    pub statut: StatutApprenant,
    pub date_effet: NaiveDate,
    pub source: String,
    pub motif: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LigneMasse {
    pub eleve_id: Uuid,
    pub libelle: String,
    pub statut_avant: Option<String>,
    /// `ouvrir`, `changer` ou `refus`.
    pub action: &'static str,
    pub refus: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApercuMasse {
    pub lignes: Vec<LigneMasse>,
    /// Élèves introuvables ou à confidentialité renforcée : jamais nommés, jamais modifiés.
    pub ignores: usize,
    pub empreinte: String,
}

/// Au plus 500 élèves par geste.
pub const MASSE_MAX: usize = 500;

pub fn empreinte_masse(d: &DemandeMasse, lignes: &[LigneMasse]) -> String {
    let mut h = Sha256::new();
    h.update(format!(
        "{}|{}|{}|{}\n",
        d.statut.code(),
        d.date_effet,
        d.source,
        d.motif.as_deref().unwrap_or("")
    ));
    for l in lignes {
        h.update(format!(
            "{}|{}|{}\n",
            l.eleve_id,
            l.action,
            l.statut_avant.as_deref().unwrap_or("")
        ));
    }
    h.finalize().iter().map(|o| format!("{o:02x}")).collect()
}

async fn derniere(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
) -> Result<Option<PeriodeStatut>, EntDbError> {
    let sql = format!(
        "SELECT {COL_PERIODE} FROM ent_eleve_statut WHERE etablissement_id = $1 AND eleve_id = $2 ORDER BY du DESC LIMIT 1 FOR UPDATE"
    );
    sqlx::query_as(&sql)
        .bind(etab)
        .bind(eleve)
        .fetch_optional(conn)
        .await
        .map_err(db)
}

impl PgEnt {
    async fn statut_exiger_gestion(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, Action::ElevesScolariteGerer)
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// PBA-102 : ouvre la première période de statut d'un élève (inscription, reprise).
    pub async fn statut_ouvrir(
        &self,
        acteur: Uuid,
        role: &str,
        cmd: ChangementStatut,
    ) -> Result<PeriodeStatut, EntDbError> {
        self.statut_exiger_gestion(cmd.etablissement_id, acteur, role)
            .await?;
        controler_source(&cmd.source, cmd.source_ref)?;
        controler_motif(&cmd.motif)?;
        let (etab, eleve) = (cmd.etablissement_id, cmd.eleve_id);
        let mut tx = self.ouvrir_tx_eleve(etab, eleve).await?;
        if derniere(&mut tx, etab, eleve).await?.is_some() {
            return Err(conflit(
                "l'élève a déjà un statut daté : utiliser un changement de statut",
            ));
        }
        let p = poser(&mut tx, acteur, &cmd, None).await?;
        tx.commit().await.map_err(db)?;
        Ok(p)
    }

    /// PBA-103 : change de statut à une date. Ferme la période en cours à `date_effet` (jamais avant son début) et en ouvre une
    /// autre ; l'historique antérieur n'est pas touché (un contrat signé le 15 novembre ne rend pas apprenti depuis septembre).
    pub async fn statut_changer(
        &self,
        acteur: Uuid,
        role: &str,
        cmd: ChangementStatut,
    ) -> Result<PeriodeStatut, EntDbError> {
        self.statut_exiger_gestion(cmd.etablissement_id, acteur, role)
            .await?;
        controler_source(&cmd.source, cmd.source_ref)?;
        controler_motif(&cmd.motif)?;
        let (etab, eleve) = (cmd.etablissement_id, cmd.eleve_id);
        let mut tx = self.ouvrir_tx_eleve(etab, eleve).await?;
        let der = derniere(&mut tx, etab, eleve)
            .await?
            .ok_or_else(|| conflit("aucun statut daté : ouvrir d'abord la période"))?;
        let p = poser(&mut tx, acteur, &cmd, Some(der)).await?;
        tx.commit().await.map_err(db)?;
        Ok(p)
    }

    /// Annule un changement À VENIR (début postérieur au jour de l'établissement) : la période précédente est rouverte.
    /// Un statut entré en vigueur ne s'annule jamais (R-PBA2) : il se change.
    pub async fn statut_annuler_a_venir(
        &self,
        acteur: Uuid,
        role: &str,
        etab: Uuid,
        eleve: Uuid,
        statut_id: Uuid,
        motif: Option<String>,
    ) -> Result<(), EntDbError> {
        self.statut_exiger_gestion(etab, acteur, role).await?;
        controler_motif(&motif)?;
        let mut tx = self.ouvrir_tx_eleve(etab, eleve).await?;
        let der = derniere(&mut tx, etab, eleve)
            .await?
            .ok_or_else(introuvable)?;
        if der.id != statut_id {
            return Err(conflit("seul le dernier statut peut être annulé"));
        }
        let (jour,): (NaiveDate,) = sqlx::query_as("SELECT ent_jour_etablissement($1)")
            .bind(etab)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if der.du <= jour {
            return Err(conflit(
                "ce statut est déjà en vigueur : il ne s'annule pas, il se change (R-PBA2)",
            ));
        }
        sqlx::query("DELETE FROM ent_eleve_statut WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(der.id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query("SELECT set_config('ent.statut_annulation', 'on', true)")
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query("UPDATE ent_eleve_statut SET au = NULL WHERE etablissement_id = $1 AND eleve_id = $2 AND au = $3")
            .bind(etab)
            .bind(eleve)
            .bind(der.du)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query("SELECT set_config('ent.statut_annulation', 'off', true)")
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            eleve,
            der.id,
            Some(acteur),
            "annule",
            Some(&der.statut),
            None,
            Some(der.du),
            motif.as_deref(),
        )
        .await?;
        projeter(&mut tx, etab, eleve).await?;
        annoncer(
            &mut tx,
            etab,
            eleve,
            acteur,
            types::ELEVE_STATUT_ANNULE,
            (der.id, &der.statut, der.du, &der.source),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// PBA-104 : l'historique des statuts d'un élève (`eleves.lire` sur l'élève ; un élève protégé reste invisible).
    pub async fn statut_historique(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Vec<PeriodeStatut>, EntDbError> {
        if !self
            .autoriser_eleve(etab, acteur, role, Action::ElevesLire, eleve)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        self.exiger_eleve_visible(etab, acteur, role, eleve).await?;
        let mut conn = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let sql = format!("SELECT {COL_PERIODE} FROM ent_eleve_statut WHERE etablissement_id = $1 AND eleve_id = $2 ORDER BY du");
        sqlx::query_as(&sql)
            .bind(etab)
            .bind(eleve)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)
    }

    /// Libre-service : les périodes de statut de l'apprenant connecté (son propre compte élève, sans droit de catalogue).
    pub async fn mon_statut_apprenant(
        &self,
        etab: Uuid,
        user: Uuid,
    ) -> Result<Vec<PeriodeStatut>, EntDbError> {
        let mut conn = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let sql = format!(
            "SELECT {COL_PERIODE} FROM ent_eleve_statut WHERE etablissement_id = $1 \
               AND eleve_id IN (SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2) ORDER BY du"
        );
        sqlx::query_as(&sql)
            .bind(etab)
            .bind(user)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)
    }

    /// Statut d'un élève à un jour (usage interne : assiduité, avis, facturation déduisent leurs règles de lui, R-PBA3).
    pub async fn statut_apprenant_a(
        &self,
        etab: Uuid,
        eleve: Uuid,
        jour: NaiveDate,
    ) -> Result<Option<String>, EntDbError> {
        let mut conn = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        statut_au(&mut conn, etab, eleve, jour).await
    }

    /// PBA-105 : propose une période par inscription dont l'élève n'a aucune période. « autre » n'est jamais converti seul.
    pub async fn statut_proposer_reprise(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<PropositionReprise>, EntDbError> {
        self.statut_exiger_gestion(etab, acteur, role).await?;
        let mut conn = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, String, NaiveDate)> = sqlx::query_as(
            "SELECT DISTINCT ON (i.eleve_id) i.eleve_id, i.id, i.statut_apprenant, GREATEST(i.date_debut, sc.date_entree) \
               FROM ent_eleve_inscription i \
               JOIN ent_eleve_scolarisation sc ON sc.etablissement_id = i.etablissement_id AND sc.eleve_id = i.eleve_id \
                AND (sc.date_sortie IS NULL OR sc.date_sortie > i.date_debut) \
                AND (i.date_fin IS NULL OR sc.date_entree <= i.date_fin) \
              WHERE i.etablissement_id = $1 AND i.etat <> 'annulee' AND i.date_debut IS NOT NULL \
                AND NOT EXISTS (SELECT 1 FROM ent_eleve_statut s WHERE s.etablissement_id = i.etablissement_id AND s.eleve_id = i.eleve_id) \
              ORDER BY i.eleve_id, i.date_debut, sc.date_entree",
        )
        .bind(etab)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(eleve_id, inscription_id, statut_colonne, du)| PropositionReprise {
                    eleve_id,
                    inscription_id,
                    statut_propose: (statut_colonne != "autre").then(|| statut_colonne.clone()),
                    statut_colonne,
                    du,
                },
            )
            .collect())
    }

    /// PBA-105 : applique une proposition. Un statut autre que « autre » doit reprendre la colonne telle quelle ; « autre » est
    /// tranché par la personne qui applique (statut choisi, motif obligatoire).
    pub async fn statut_appliquer_reprise(
        &self,
        acteur: Uuid,
        role: &str,
        etab: Uuid,
        inscription_id: Uuid,
        choix: Option<StatutApprenant>,
        motif: Option<String>,
    ) -> Result<PeriodeStatut, EntDbError> {
        self.statut_exiger_gestion(etab, acteur, role).await?;
        controler_motif(&motif)?;
        let mut conn = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let insc: Option<(Uuid, String, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT i.eleve_id, i.statut_apprenant, GREATEST(i.date_debut, sc.date_entree) FROM ent_eleve_inscription i \
               JOIN ent_eleve_scolarisation sc ON sc.etablissement_id = i.etablissement_id AND sc.eleve_id = i.eleve_id \
                AND (sc.date_sortie IS NULL OR sc.date_sortie > i.date_debut) \
                AND (i.date_fin IS NULL OR sc.date_entree <= i.date_fin) \
              WHERE i.etablissement_id = $1 AND i.id = $2 AND i.etat <> 'annulee' \
              ORDER BY sc.date_entree LIMIT 1",
        )
        .bind(etab)
        .bind(inscription_id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        let (eleve, colonne, debut) = insc.ok_or_else(introuvable)?;
        let debut =
            debut.ok_or_else(|| conflit("inscription sans date de début ni scolarisation"))?;
        drop(conn);
        let statut = if colonne == "autre" {
            if motif.is_none() {
                return Err(refus(
                    "« autre » n'est jamais converti seul : un motif est requis",
                ));
            }
            choix
                .ok_or_else(|| refus("« autre » n'est jamais converti seul : choisir un statut"))?
        } else {
            let attendu = StatutApprenant::parse(&colonne)
                .ok_or_else(|| refus("statut de l'inscription inconnu"))?;
            if choix.is_some_and(|c| c != attendu) {
                return Err(refus("la reprise reprend le statut de l'inscription ; un autre statut se saisit par un changement daté"));
            }
            attendu
        };
        let mut tx = self.ouvrir_tx_eleve(etab, eleve).await?;
        if derniere(&mut tx, etab, eleve).await?.is_some() {
            return Err(conflit("l'élève a déjà un statut daté"));
        }
        let scol = scolarisation_couvrant(&mut tx, etab, eleve, debut).await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_eleve_statut (id, etablissement_id, eleve_id, scolarisation_id, statut, du, source, cree_par_user_id) \
             VALUES ($1,$2,$3,$4,$5,$6,'reprise',$7)",
        )
        .bind(id)
        .bind(etab)
        .bind(eleve)
        .bind(scol)
        .bind(statut.code())
        .bind(debut)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            eleve,
            id,
            Some(acteur),
            "reprise",
            Some(&colonne),
            Some(statut.code()),
            Some(debut),
            motif.as_deref(),
        )
        .await?;
        projeter(&mut tx, etab, eleve).await?;
        annoncer(
            &mut tx,
            etab,
            eleve,
            acteur,
            types::ELEVE_STATUT_OUVERT,
            (id, statut.code(), debut, "reprise"),
        )
        .await?;
        let sql = format!(
            "SELECT {COL_PERIODE} FROM ent_eleve_statut WHERE etablissement_id = $1 AND id = $2"
        );
        let p: PeriodeStatut = sqlx::query_as(&sql)
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(p)
    }

    /// Groupes de l'année courante, pour désigner une cohorte (droit `eleves.scolarite.gerer`).
    pub async fn statut_groupes(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<(Uuid, String)>, EntDbError> {
        self.statut_exiger_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as::<_, (Uuid, String)>(
            "SELECT g.id, g.libelle FROM ent_groupe g JOIN ent_annee_scolaire a ON a.id = g.annee_id AND a.etablissement_id = g.etablissement_id \
             WHERE g.etablissement_id = $1 AND a.courante ORDER BY g.libelle LIMIT 500",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Élèves visés, triés (ordre de verrouillage stable), avec leur nom ; les élèves cachés ou inconnus sont comptés à part.
    async fn masse_cibles(
        &self,
        acteur: Uuid,
        role: &str,
        d: &DemandeMasse,
    ) -> Result<(Vec<(Uuid, String)>, usize), EntDbError> {
        let etab = d.etablissement_id;
        let mut ids = d.eleve_ids.clone();
        if let Some(g) = d.groupe_id {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let l: Vec<(Uuid,)> = sqlx::query_as(
                "SELECT DISTINCT eleve_id FROM ent_affectation WHERE etablissement_id = $1 AND groupe_id = $2 \
                 AND date_debut <= $3 AND (date_fin IS NULL OR date_fin >= $3)",
            )
            .bind(etab)
            .bind(g)
            .bind(d.date_effet)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            tx.commit().await.map_err(db)?;
            ids.extend(l.into_iter().map(|(i,)| i));
        }
        ids.sort();
        ids.dedup();
        if ids.is_empty() {
            return Err(refus("aucun élève désigné"));
        }
        if ids.len() > MASSE_MAX {
            return Err(refus("500 élèves au plus par changement en masse"));
        }
        let (mut visibles, mut ignores) = (Vec::new(), 0);
        for id in ids {
            if self.eleve_cache_au_tiers(etab, acteur, role, id).await? {
                ignores += 1;
                continue;
            }
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let n: Option<(String,)> = sqlx::query_as(
                "SELECT btrim(nom || ' ' || COALESCE(prenom, '')) FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            tx.commit().await.map_err(db)?;
            match n {
                Some((n,)) => visibles.push((id, n)),
                None => ignores += 1,
            }
        }
        Ok((visibles, ignores))
    }

    /// Plan du changement, élève par élève, verrous posés dans la transaction.
    async fn masse_plan(
        conn: &mut PgConnection,
        d: &DemandeMasse,
        cibles: &[(Uuid, String)],
    ) -> Result<Vec<(LigneMasse, Option<PeriodeStatut>)>, EntDbError> {
        let etab = d.etablissement_id;
        let mut plan = Vec::with_capacity(cibles.len());
        for (eleve, libelle) in cibles {
            sqlx::query(
                "SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
            )
            .bind(etab)
            .bind(eleve)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
            let der = derniere(conn, etab, *eleve).await?;
            let mut refus_ligne = None;
            let action = match regle_de_pose(der.as_ref(), d.statut.code(), d.date_effet) {
                Ok(true) => "changer",
                Ok(false) => "ouvrir",
                Err(m) => {
                    refus_ligne = Some(m);
                    "refus"
                }
            };
            let scolarise: Option<(Uuid,)> = sqlx::query_as(
                "SELECT id FROM ent_eleve_scolarisation WHERE etablissement_id = $1 AND eleve_id = $2 \
                   AND date_entree <= $3 AND (date_sortie IS NULL OR date_sortie > $3) LIMIT 1",
            )
            .bind(etab)
            .bind(eleve)
            .bind(d.date_effet)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?;
            let (action, refus_ligne) = if action != "refus" && scolarise.is_none() {
                ("refus", Some("l'élève n'est pas scolarisé à cette date"))
            } else {
                (action, refus_ligne)
            };
            let ligne = LigneMasse {
                eleve_id: *eleve,
                libelle: libelle.clone(),
                statut_avant: der.as_ref().map(|p| p.statut.clone()),
                action,
                refus: refus_ligne,
            };
            plan.push((ligne, der));
        }
        Ok(plan)
    }

    /// PBA-271, étape 1 : ce que ferait le changement. Rien n'est écrit.
    pub async fn statut_masse_apercu(
        &self,
        acteur: Uuid,
        role: &str,
        d: &DemandeMasse,
    ) -> Result<ApercuMasse, EntDbError> {
        self.statut_exiger_gestion(d.etablissement_id, acteur, role)
            .await?;
        controler_source(&d.source, None)?;
        controler_motif(&d.motif)?;
        let (cibles, ignores) = self.masse_cibles(acteur, role, d).await?;
        let mut tx = TenantTx::begin(self.pool(), d.etablissement_id)
            .await
            .map_err(db)?;
        let lignes: Vec<LigneMasse> = Self::masse_plan(&mut tx, d, &cibles)
            .await?
            .into_iter()
            .map(|(l, _)| l)
            .collect();
        drop(tx);
        let empreinte = empreinte_masse(d, &lignes);
        Ok(ApercuMasse {
            lignes,
            ignores,
            empreinte,
        })
    }

    /// PBA-271, étape 2 : applique exactement ce qui a été prévisualisé (même empreinte), en une seule transaction. Les lignes
    /// refusées de l'aperçu ne sont pas modifiées. Retourne le nombre d'élèves modifiés.
    pub async fn statut_masse_appliquer(
        &self,
        acteur: Uuid,
        role: &str,
        d: &DemandeMasse,
        empreinte: &str,
    ) -> Result<usize, EntDbError> {
        self.statut_exiger_gestion(d.etablissement_id, acteur, role)
            .await?;
        controler_source(&d.source, None)?;
        controler_motif(&d.motif)?;
        let (cibles, _) = self.masse_cibles(acteur, role, d).await?;
        let mut tx = TenantTx::begin(self.pool(), d.etablissement_id)
            .await
            .map_err(db)?;
        let plan = Self::masse_plan(&mut tx, d, &cibles).await?;
        let lignes: Vec<LigneMasse> = plan.iter().map(|(l, _)| l.clone()).collect();
        if empreinte_masse(d, &lignes) != empreinte {
            return Err(conflit(
                "la situation a changé depuis l'aperçu : le refaire avant de confirmer",
            ));
        }
        let mut n = 0;
        for (ligne, der) in plan {
            if ligne.action == "refus" {
                continue;
            }
            let cmd = ChangementStatut {
                etablissement_id: d.etablissement_id,
                eleve_id: ligne.eleve_id,
                statut: d.statut,
                date_effet: d.date_effet,
                source: d.source.clone(),
                source_ref: None,
                motif: d.motif.clone(),
            };
            poser(&mut tx, acteur, &cmd, der).await?;
            n += 1;
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn j(m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, d).unwrap()
    }

    fn periode(statut: &str, du: NaiveDate, au: Option<NaiveDate>) -> PeriodeStatut {
        PeriodeStatut {
            id: Uuid::from_u128(1),
            eleve_id: Uuid::from_u128(2),
            statut: statut.into(),
            du,
            au,
            source: "decision".into(),
            source_ref: None,
        }
    }

    #[test]
    fn regle_de_pose_ouvre_change_ou_refuse() {
        assert_eq!(regle_de_pose(None, "apprenti", j(10, 1)), Ok(false));
        let ouverte = periode("etudiant", j(9, 1), None);
        assert_eq!(
            regle_de_pose(Some(&ouverte), "apprenti", j(10, 1)),
            Ok(true)
        );
        assert!(regle_de_pose(Some(&ouverte), "etudiant", j(10, 1)).is_err());
        assert!(regle_de_pose(Some(&ouverte), "apprenti", j(9, 1)).is_err());
        let close = periode("etudiant", j(9, 1), Some(j(12, 1)));
        assert!(regle_de_pose(Some(&close), "apprenti", j(11, 1)).is_err());
    }

    #[test]
    fn l_empreinte_change_avec_les_choix_et_avec_les_lignes() {
        let mut d = DemandeMasse {
            etablissement_id: Uuid::from_u128(9),
            eleve_ids: vec![],
            groupe_id: None,
            statut: StatutApprenant::parse("apprenti").unwrap(),
            date_effet: j(10, 1),
            source: "decision".into(),
            motif: None,
        };
        let l = LigneMasse {
            eleve_id: Uuid::from_u128(2),
            libelle: "A".into(),
            statut_avant: None,
            action: "ouvrir",
            refus: None,
        };
        let e = empreinte_masse(&d, std::slice::from_ref(&l));
        assert_ne!(e, empreinte_masse(&d, &[]));
        d.date_effet = j(10, 2);
        assert_ne!(e, empreinte_masse(&d, &[l]));
    }
}
