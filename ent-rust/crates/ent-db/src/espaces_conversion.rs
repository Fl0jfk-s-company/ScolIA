//! Conversion et aperçus bureautiques (socle 32 ET5, `32_BUREAUTIQUE.md` §12) : l'interface, derrière un réglage **éteint
//! par défaut**. Le moteur n'existe pas encore : en mode simulé, la demande est vérifiée (droits, type de fichier) et
//! journalisée, **aucun octet n'est lu ni envoyé** où que ce soit.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::espaces_contenu::acces_element;
use crate::espaces_service::{conflit, interdit, invalide, jour_a, journaliser};
use crate::notifications::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Formats bureautiques qu'un moteur aura à convertir en aperçu.
const CONVERTIBLES: [&str; 9] = [
    "docx", "xlsx", "pptx", "odt", "ods", "odp", "rtf", "doc", "xls",
];

pub fn convertible(nom: &str) -> bool {
    nom.rsplit_once('.')
        .is_some_and(|(_, e)| CONVERTIBLES.contains(&e.to_ascii_lowercase().as_str()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModeConversion {
    Eteinte,
    Simulee,
}

impl ModeConversion {
    fn code(self) -> &'static str {
        match self {
            Self::Eteinte => "eteinte",
            Self::Simulee => "simulee",
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ReglageBureautique {
    pub conversion: ModeConversion,
    /// Vrai pour la direction et l'administration.
    pub peut_regler: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ResultatConversion {
    pub message: &'static str,
}

fn peut_regler(role: &str) -> bool {
    matches!(role, "direction" | "admin")
}

async fn mode(conn: &mut sqlx::PgConnection, etab: Uuid) -> Result<ModeConversion, EntDbError> {
    let c: Option<String> = sqlx::query_scalar(
        "SELECT conversion FROM ent_bureautique_reglage WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    Ok(if c.as_deref() == Some("simulee") {
        ModeConversion::Simulee
    } else {
        ModeConversion::Eteinte
    })
}

impl PgEnt {
    pub async fn bureautique_reglage(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<ReglageBureautique, EntDbError> {
        let (mut tx, _) = self.espaces_debut(etab, user, role).await?;
        Ok(ReglageBureautique {
            conversion: mode(&mut tx, etab).await?,
            peut_regler: peut_regler(role),
        })
    }

    /// Activer ou éteindre : direction et administration seulement.
    pub async fn bureautique_regler(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        conversion: ModeConversion,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        if !peut_regler(role) {
            return Err(interdit("Seule la direction règle la bureautique."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_bureautique_reglage (etablissement_id, conversion, regle_par, regle_le) VALUES ($1, $2, $3, $4)
             ON CONFLICT (etablissement_id) DO UPDATE SET conversion = $2, regle_par = $3, regle_le = $4",
        )
        .bind(etab)
        .bind(conversion.code())
        .bind(user)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// Demander l'aperçu converti d'un fichier. En mode simulé, rien n'est converti.
    pub async fn bureautique_convertir(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        element_id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<ResultatConversion, EntDbError> {
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        if mode(&mut tx, etab).await? == ModeConversion::Eteinte {
            return Err(conflit(
                "La conversion de documents n'est pas activée dans votre établissement.",
            ));
        }
        let jour = jour_a(&mut tx, etab, maintenant).await?;
        let (el, esp, _) =
            acces_element(&mut tx, etab, element_id, moi, jour, false, false).await?;
        if !convertible(&el.nom) {
            return Err(invalide(
                "Ce type de fichier n'a pas besoin d'être converti.",
            ));
        }
        journaliser(
            &mut tx,
            etab,
            Some(esp.id),
            Some(el.id),
            Some(moi.personne),
            "element.conversion_simulee",
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(ResultatConversion {
            message: "Mode simulé : le moteur de conversion n'est pas encore installé. Aucun document n'a été converti ni envoyé.",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seuls_les_formats_bureautiques_se_convertissent() {
        assert!(convertible("Cours.DOCX") && convertible("notes.ods"));
        assert!(!convertible("photo.png") && !convertible("sans-extension"));
    }
}
