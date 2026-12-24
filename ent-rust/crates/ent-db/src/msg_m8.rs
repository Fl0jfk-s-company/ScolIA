//! Messagerie, lot M8a (`docs/socles/16_MESSAGERIE.md` §10, MSG-126 ; CM-25, CM-33 ; R-M12) : gestes de l'élève sur
//! ses fils, fils encadrés, rédaction à la majorité.
//!
//! * **Rendre muet** (tout participant) : plus d'avis pour ce fil ; le fil reste lisible, rien n'est supprimé.
//! * **Sortir d'un fil** (élève) : seulement d'un fil d'équipe, de classe ou de délégués ; jamais d'un fil de vie
//!   scolaire (carnet), de famille, de boîte ou de l'établissement.
//! * **Fil encadré** (§10.2) : tout fil entre un adulte de l'établissement et un élève **mineur** porte la mention
//!   permanente ; les participants la voient, personne d'autre.
//! * **Rédaction à la majorité** (R-M12) : avant d'écrire à un parent dans un fil « à propos de » un élève majeur, le
//!   personnel est averti si le brouillon cite une donnée d'assiduité, de notes ou de santé (détection déterministe,
//!   jamais d'IA ; l'avertissement ne bloque pas, il ne lit rien d'autre que le brouillon de l'auteur).
//!
//! Hors de ce lot : fils de classe et de délégués animés (il n'existe pas encore de table des délégués), indicateur de
//! vigilance (M10), discrétion MSG-128.

use domain_eleve::DomainError;
use ent_auth::Role;
use serde::Serialize;
use uuid::Uuid;

use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Mention permanente d'un fil encadré (§10.2 point 1).
pub const MENTION_FIL_ENCADRE: &str =
    "Échange dans le cadre de l'établissement ; en cas de besoin, la direction peut le consulter.";

/// Natures de fil dont l'élève peut sortir (§10.1, MSG-126).
pub const NATURES_SORTIE_ELEVE: &[&str] = &["equipe", "classe", "delegues"];

#[derive(Debug, Clone, Serialize)]
pub struct Encadrement {
    pub encadre: bool,
    /// `Some` si et seulement si le fil est encadré.
    pub mention: Option<&'static str>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AlerteRedaction {
    /// Familles de données détectées : `assiduite`, `notes`, `sante`, `discipline`.
    pub familles: Vec<&'static str>,
    pub message: &'static str,
}

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::MsgFilIntrouvable)
}

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Sqlx(e)
}

const MOTS_ASSIDUITE: &[&str] = &[
    "absent", "absence", "retard", "assiduit", "décroch", "decroch",
];
const MOTS_NOTES: &[&str] = &[
    "note ",
    "notes",
    "moyenne",
    "bulletin",
    "contrôle",
    "controle",
    "résultats",
    "resultats",
];
const MOTS_SANTE: &[&str] = &[
    "infirmerie",
    "santé",
    "sante",
    "médical",
    "medical",
    "maladie",
    "traitement",
    "psychologue",
];
const MOTS_DISCIPLINE: &[&str] = &[
    "sanction",
    "punition",
    "exclusion",
    "retenue",
    "conseil de discipline",
];

/// Détection **déterministe** des données de l'élève majeur citées dans un brouillon (R-M12).
pub fn detecter_donnees_eleve(brouillon: &str) -> Vec<&'static str> {
    let t = brouillon.to_lowercase();
    let mut v = Vec::new();
    for (nom, mots) in [
        ("assiduite", MOTS_ASSIDUITE),
        ("notes", MOTS_NOTES),
        ("sante", MOTS_SANTE),
        ("discipline", MOTS_DISCIPLINE),
    ] {
        if mots.iter().any(|m| t.contains(m)) {
            v.push(nom);
        }
    }
    v
}

impl PgEnt {
    /// Rend un fil muet (ou ne le rend plus muet) pour **ce compte seulement** : ses participations actives.
    pub async fn rendre_fil_muet_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        fil_id: Uuid,
        muet: bool,
    ) -> Result<(), EntDbError> {
        let fil = self
            .messages
            .get_fil(etab, fil_id)
            .await?
            .ok_or_else(introuvable)?;
        if !self.actor_can_access_fil(etab, user, role, &fil).await? {
            return Err(introuvable());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_msg_participant SET muet = $4
              WHERE etablissement_id = $1 AND fil_id = $2
                AND id IN (SELECT participant_id FROM ent_msg_mes_participations($1, $3, $2))",
        )
        .bind(etab)
        .bind(fil_id)
        .bind(user)
        .bind(muet)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        tx.commit().await.map_err(db)?;
        // Sans participation (supervision, pont des rôles réservés) : rien à rendre muet, même réponse que l'absence.
        if n == 0 {
            return Err(introuvable());
        }
        Ok(())
    }

    /// MSG-126 : l'élève sort d'un fil d'équipe, de classe ou de délégués.
    pub async fn sortir_du_fil_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        fil_id: Uuid,
    ) -> Result<(), EntDbError> {
        if Role::parse(role) != Some(Role::Eleve) {
            return Err(EntDbError::Forbidden);
        }
        let fil = self
            .messages
            .get_fil(etab, fil_id)
            .await?
            .ok_or_else(introuvable)?;
        if !self.actor_can_access_fil(etab, user, role, &fil).await? {
            return Err(introuvable());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let nature: Option<(String, bool)> = sqlx::query_as(
            "SELECT nature, vie_scolaire FROM ent_msg_fil WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(fil_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (nature, vie_scolaire) = nature.ok_or_else(introuvable)?;
        if vie_scolaire || !NATURES_SORTIE_ELEVE.contains(&nature.as_str()) {
            return Err(EntDbError::Forbidden);
        }
        let n = sqlx::query(
            "UPDATE ent_msg_participant SET au = now(), motif_sortie = 'sortie_volontaire'
              WHERE etablissement_id = $1 AND fil_id = $2 AND au IS NULL
                AND id IN (SELECT participant_id FROM ent_msg_mes_participations($1, $3, $2))",
        )
        .bind(etab)
        .bind(fil_id)
        .bind(user)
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

    /// §10.2 : le fil est-il encadré (adulte de l'établissement et élève **mineur**) ? Réponse aux seuls lecteurs du fil.
    pub async fn encadrement_du_fil_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        fil_id: Uuid,
    ) -> Result<Encadrement, EntDbError> {
        let fil = self
            .messages
            .get_fil(etab, fil_id)
            .await?
            .ok_or_else(introuvable)?;
        if !self.actor_can_access_fil(etab, user, role, &fil).await? {
            return Err(introuvable());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (encadre,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (
                SELECT 1 FROM ent_msg_participant pe
                  JOIN ent_eleve e ON e.etablissement_id = pe.etablissement_id AND e.id = pe.eleve_id
                 WHERE pe.etablissement_id = $1 AND pe.fil_id = $2 AND pe.au IS NULL AND pe.cote = 'eleve'
                   AND NOT ent_eleve_est_majeur(e.date_naissance, e.date_naissance_precision, e.date_naissance_statut, ent_aujourdhui_etab($1)))
               AND EXISTS (
                SELECT 1 FROM ent_msg_participant pa
                 WHERE pa.etablissement_id = $1 AND pa.fil_id = $2 AND pa.au IS NULL AND pa.cote = 'etablissement')",
        )
        .bind(etab)
        .bind(fil_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(Encadrement {
            encadre,
            mention: encadre.then_some(MENTION_FIL_ENCADRE),
        })
    }

    /// R-M12 : avertissement de rédaction du personnel qui écrit à un parent dans un fil « à propos de » un élève majeur.
    pub async fn alerte_redaction_majeur_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        fil_id: Uuid,
        brouillon: &str,
    ) -> Result<Option<AlerteRedaction>, EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(EntDbError::Forbidden);
        }
        let fil = self
            .messages
            .get_fil(etab, fil_id)
            .await?
            .ok_or_else(introuvable)?;
        if !self.actor_can_access_fil(etab, user, role, &fil).await? {
            return Err(introuvable());
        }
        let jour = self.aujourdhui_etablissement(etab).await?;
        if !self.eleve_est_majeur(etab, fil.eleve_id, jour).await? {
            return Ok(None);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (parent,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_msg_participant WHERE etablissement_id = $1 AND fil_id = $2
                              AND au IS NULL AND cote = 'famille')",
        )
        .bind(etab)
        .bind(fil_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let familles = detecter_donnees_eleve(brouillon);
        if !parent || familles.is_empty() {
            return Ok(None);
        }
        Ok(Some(AlerteRedaction {
            familles,
            message: "L'élève est majeur : ne communiquez à ses parents aucune donnée qu'il ne leur a pas ouverte.",
        }))
    }
}
