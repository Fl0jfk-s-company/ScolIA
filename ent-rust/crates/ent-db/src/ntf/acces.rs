//! Socle 8, lot N8 → N14 : accès HTTP de la personne connectée à ses avis (« ce que j'ai reçu », ouvrir, accuser,
//! pourquoi, tout marquer lu). Enveloppes de transaction autour de `preuves` ; aucune règle nouvelle ici.
//! Le titulaire du compte ne voit que ses propres avis (`compte_id`), jamais ceux d'un autre ; une référence inconnue,
//! annulée ou d'un autre compte rend la même réponse (absence).

use chrono::{DateTime, Utc};
use serde::Serialize;
use uuid::Uuid;

use super::catalogue;
use super::preuves::{self, Accuse, OuvertureAvis};
use crate::notifications::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Une ligne de « ce que j'ai reçu » : jamais le contenu du message, seulement l'avis et son état pour moi.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct AvisRecuVu {
    pub avis_id: Uuid,
    /// Libellé neutre de la nature (le titre du gabarit, jamais une variable).
    pub libelle: String,
    pub urgence: String,
    /// `remis`, `ouvert`, `lu`… (statut du destinataire).
    pub statut: String,
    pub annule: bool,
    pub remis_le: Option<DateTime<Utc>>,
    pub ouvert_le: Option<DateTime<Utc>>,
    pub canaux: Vec<String>,
    /// Un geste « j'ai pris connaissance » est attendu (U2 et U3) et pas encore fait.
    pub accuse_attendu: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PourquoiVu {
    pub libelle: String,
    /// Code de la raison (lien avec l'élève, rôle…), traduit par l'écran.
    pub raison: String,
    pub canaux: Vec<CanalVu>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct CanalVu {
    pub canal: String,
    pub statut: String,
}

/// Libellé d'une nature : le titre du gabarit sans sa variable (« Absence de {prenom} » → « Absence »). Aucun gabarit brut ne sort.
fn libelle(nature: &str) -> String {
    let titre = catalogue::nature(nature).map_or("", |n| n.gabarit.titre);
    let mut t = titre.to_string();
    for lien in [
        " au sujet de {prenom}",
        " concernant {prenom}",
        " pour {prenom}",
        " de {prenom}",
    ] {
        t = t.replace(lien, "");
    }
    if t.trim().is_empty() || t.contains(['{', '}']) {
        return "Avis de l'établissement".to_string();
    }
    t
}

impl PgEnt {
    /// NTF « Ce que j'ai reçu » : mes avis remis, du plus récent au plus ancien.
    pub async fn ntf_mes_avis(
        &self,
        etablissement_id: Uuid,
        compte_id: Uuid,
        limite: i64,
    ) -> Result<Vec<AvisRecuVu>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etablissement_id).await?;
        let lignes = preuves::ce_que_j_ai_recu(&mut tx, etablissement_id, compte_id, limite)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(lignes
            .into_iter()
            .map(|r| {
                let accuse_attendu = matches!(r.urgence.as_str(), "u2" | "u3")
                    && !matches!(r.statut.as_str(), "accuse" | "repondu")
                    && !r.avis_annule;
                AvisRecuVu {
                    libelle: libelle(&r.nature),
                    avis_id: r.avis_id,
                    urgence: r.urgence,
                    statut: r.statut,
                    annule: r.avis_annule,
                    remis_le: r.premier_remis_le,
                    ouvert_le: r.ouvert_le,
                    canaux: r.canaux,
                    accuse_attendu,
                }
            })
            .collect())
    }

    /// NTF-02 : ouvrir un avis. `false` : introuvable pour ce compte (même réponse pour tous les cas).
    pub async fn ntf_ouvrir_avis(
        &self,
        etablissement_id: Uuid,
        compte_id: Uuid,
        avis_id: Uuid,
    ) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etablissement_id).await?;
        let r = preuves::ouvrir_avis(&mut tx, etablissement_id, compte_id, avis_id, Utc::now())
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(!matches!(r, OuvertureAvis::Introuvable))
    }

    /// NTF-03 : « j'ai pris connaissance ».
    pub async fn ntf_accuser(
        &self,
        etablissement_id: Uuid,
        compte_id: Uuid,
        avis_id: Uuid,
    ) -> Result<Accuse, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etablissement_id).await?;
        let r = preuves::accuser(&mut tx, etablissement_id, compte_id, avis_id, Utc::now())
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// NTF-06 : tout marquer lu (affichage seulement ; n'arrête jamais une escalade).
    pub async fn ntf_tout_lu(
        &self,
        etablissement_id: Uuid,
        compte_id: Uuid,
        eleve_id: Option<Uuid>,
    ) -> Result<u64, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etablissement_id).await?;
        let n =
            preuves::marquer_tout_lu(&mut tx, etablissement_id, compte_id, eleve_id, Utc::now())
                .await
                .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    /// « Pourquoi ai-je reçu cela ? ».
    pub async fn ntf_pourquoi(
        &self,
        etablissement_id: Uuid,
        compte_id: Uuid,
        avis_id: Uuid,
    ) -> Result<Option<PourquoiVu>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etablissement_id).await?;
        let p = preuves::pourquoi_recu(&mut tx, etablissement_id, compte_id, avis_id)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(p.map(|p| PourquoiVu {
            libelle: libelle(&p.nature),
            raison: p.raison_code,
            canaux: p
                .canaux
                .into_iter()
                .map(|(canal, statut)| CanalVu { canal, statut })
                .collect(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aucun_libelle_ne_montre_un_gabarit_brut() {
        for n in catalogue::NATURES {
            let l = libelle(n.code);
            assert!(!l.contains(['{', '}']) && l.len() > 4, "{} : {l}", n.code);
        }
        assert_eq!(libelle("vie_scolaire.absence_constatee"), "Absence");
        assert_eq!(libelle("sante.pai_a_signer"), "PAI à signer");
        assert_eq!(libelle("inconnue"), "Avis de l'établissement");
    }
}
