//! Socle 8, lot N11 (bascule des émetteurs) : l'établissement choisit, nature par nature, si la brique de notifications prévient
//! (`via_brique`) ou si l'ancien chemin prévient seul, et peut taire une nature **facultative**. La vie scolaire passe par la brique **par défaut** (`service::reglage_par_defaut`) ; la direction peut couper ici et revenir à
//! l'ancien chemin, ou basculer une autre brique quand elle est prête. Droit : `notifications.parametrer` (direction), dans l'établissement.
//!
//! Garde-fous : une nature à plancher (urgence 2 ou 3, ou plancher supérieur à l'ENT) ne peut jamais être désactivée (« jamais une
//! nature à plancher », NTF-113) ; la bascule d'une nature se fait sans perdre d'avis (l'ancien chemin se tait seulement quand la
//! brique prévient, `reactions.rs`, `ntf::consommateur`) ; chaque changement est daté et signé (`maj_par`, `maj_le`).

use ent_auth::Action;
use serde::Serialize;
use uuid::Uuid;

use super::catalogue;
use super::contrat::{NatureAvisDecl, Plancher, Urgence};
use crate::notifications::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct NatureVue {
    pub code: String,
    pub libelle: String,
    pub brique: String,
    pub categorie: String,
    pub urgence: String,
    /// La brique prévient (l'ancien chemin se tait pour cette nature).
    pub via_brique: bool,
    pub desactivee: bool,
    /// Peut être désactivée : information seulement, sans plancher de remise.
    pub facultative: bool,
    /// Il existe un ancien circuit vers lequel revenir ; sinon la brique est seule.
    pub bascule_possible: bool,
}

/// Une nature est facultative quand rien n'oblige à la remettre hors de l'ENT : urgence 0 ou 1 et plancher « dans l'ENT ».
pub fn facultative(n: &NatureAvisDecl) -> bool {
    matches!(n.urgence, Urgence::U0 | Urgence::U1) && n.plancher == Plancher::InApp
}

fn vue(n: &NatureAvisDecl, via_brique: bool, desactivee: bool) -> NatureVue {
    NatureVue {
        code: n.code.to_string(),
        libelle: n.gabarit.titre.to_string(),
        brique: n.brique.to_string(),
        categorie: n.categorie.code().to_string(),
        urgence: n.urgence.code().to_string(),
        via_brique,
        desactivee,
        facultative: facultative(n),
        bascule_possible: !catalogue::SANS_ANCIEN_CHEMIN.contains(&n.code),
    }
}

impl PgEnt {
    /// Les natures du catalogue et leur réglage dans l'établissement.
    pub async fn ntf_natures_for_actor(
        &self,
        etablissement_id: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<NatureVue>, EntDbError> {
        self.exiger_action_etab(
            etablissement_id,
            acteur,
            role,
            Action::NotificationsParametrer,
        )
        .await?;
        let mut tx = TenantTx::begin(self.pool(), etablissement_id).await?;
        let lignes: Vec<(String, bool, bool)> = sqlx::query_as(
            "SELECT nature, via_brique, desactivee FROM ent_ntf_nature_etab WHERE etablissement_id = $1",
        )
        .bind(etablissement_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(catalogue::NATURES
            .iter()
            .map(|n| {
                let (via, des) = lignes
                    .iter()
                    .find(|(c, _, _)| c == n.code)
                    .map(|(_, v, d)| (*v, *d))
                    .unwrap_or_else(|| {
                        let d = super::service::reglage_par_defaut(n.code);
                        (d.via_brique, d.desactivee)
                    });
                vue(n, via, des)
            })
            .collect())
    }

    /// Règle une nature : `via_brique` et/ou `desactivee` (un champ absent ne change pas). Refus : nature inconnue, ou
    /// désactivation d'une nature qui n'est pas facultative.
    pub async fn ntf_regler_nature_for_actor(
        &self,
        etablissement_id: Uuid,
        acteur: Uuid,
        role: &str,
        code: &str,
        via_brique: Option<bool>,
        desactivee: Option<bool>,
    ) -> Result<NatureVue, EntDbError> {
        self.exiger_action_etab(
            etablissement_id,
            acteur,
            role,
            Action::NotificationsParametrer,
        )
        .await?;
        let Some(n) = catalogue::nature(code) else {
            return Err(EntDbError::SaisieInvalide("nature inconnue"));
        };
        if via_brique == Some(false) && catalogue::SANS_ANCIEN_CHEMIN.contains(&n.code) {
            return Err(EntDbError::SaisieInvalide(
                "cet avis n'a pas d'ancien circuit",
            ));
        }
        if desactivee == Some(true) && !facultative(n) {
            return Err(EntDbError::SaisieInvalide(
                "cette nature ne peut pas être désactivée",
            ));
        }
        // Premier réglage de cette nature : le champ que la direction n'a pas touché garde le réglage par défaut (taire
        // une nature de la vie scolaire ne la fait pas repasser par l'ancien chemin).
        let defaut = super::service::reglage_par_defaut(n.code);
        let mut tx = TenantTx::begin(self.pool(), etablissement_id).await?;
        sqlx::query(
            "INSERT INTO ent_ntf_nature_etab (etablissement_id, nature, via_brique, desactivee, maj_par, maj_le)
             VALUES ($1, $2, COALESCE($3, $6), COALESCE($4, $7), $5, now())
             ON CONFLICT (etablissement_id, nature) DO UPDATE SET
                via_brique = COALESCE($3, ent_ntf_nature_etab.via_brique),
                desactivee = COALESCE($4, ent_ntf_nature_etab.desactivee),
                maj_par = $5, maj_le = now()",
        )
        .bind(etablissement_id)
        .bind(code)
        .bind(via_brique)
        .bind(desactivee)
        .bind(acteur)
        .bind(defaut.via_brique)
        .bind(defaut.desactivee)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let (via, des): (bool, bool) = sqlx::query_as(
            "SELECT via_brique, desactivee FROM ent_ntf_nature_etab WHERE etablissement_id = $1 AND nature = $2",
        )
        .bind(etablissement_id)
        .bind(code)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(vue(n, via, des))
    }

    /// Bascule toutes les natures d'une brique (« la vie scolaire passe par la brique »). Renvoie les natures touchées.
    pub async fn ntf_basculer_brique_for_actor(
        &self,
        etablissement_id: Uuid,
        acteur: Uuid,
        role: &str,
        brique: &str,
        via_brique: bool,
    ) -> Result<Vec<NatureVue>, EntDbError> {
        self.exiger_action_etab(
            etablissement_id,
            acteur,
            role,
            Action::NotificationsParametrer,
        )
        .await?;
        let codes: Vec<&'static str> = catalogue::NATURES
            .iter()
            .filter(|n| n.brique == brique)
            .map(|n| n.code)
            .collect();
        if codes.is_empty() {
            return Err(EntDbError::SaisieInvalide("brique inconnue"));
        }
        let mut sortie = Vec::with_capacity(codes.len());
        for code in codes {
            // Pas d'ancien circuit : rien à quoi revenir.
            if !via_brique && catalogue::SANS_ANCIEN_CHEMIN.contains(&code) {
                continue;
            }
            sortie.push(
                self.ntf_regler_nature_for_actor(
                    etablissement_id,
                    acteur,
                    role,
                    code,
                    Some(via_brique),
                    None,
                )
                .await?,
            );
        }
        Ok(sortie)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_absence_ne_se_desactive_jamais_une_information_si() {
        assert!(!facultative(&catalogue::ABSENCE_CONSTATEE));
        // Au moins une nature du catalogue est facultative (information à lire) et au moins une ne l'est pas.
        assert!(catalogue::NATURES.iter().any(|n| facultative(n)));
        assert!(catalogue::NATURES.iter().any(|n| !facultative(n)));
    }

    #[test]
    fn les_natures_ont_un_libelle_et_une_brique() {
        for n in catalogue::NATURES {
            let v = vue(n, false, false);
            assert!(!v.libelle.is_empty(), "{}", n.code);
            assert!(n.code.starts_with(&format!("{}.", n.brique)), "{}", n.code);
        }
    }
}
