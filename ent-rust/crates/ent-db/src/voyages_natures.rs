//! Socle 42, lot V0 : nature de demande d'une sortie, en liste réglable par établissement (bons choix par défaut).
//! La nature est une étiquette de classement : elle ne change ni le circuit ni les droits.

use ent_auth::Action;
use serde::Serialize;
use uuid::Uuid;

use crate::ref_commun::{db, invalide, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::voyages_repo::{charger_avec_acces, interdit, journaliser, tx, Fait};

/// Proposés tant que l'établissement n'a pas réglé sa liste.
pub const NATURES_PAR_DEFAUT: [&str; 6] = [
    "Sortie pédagogique",
    "Sortie culturelle",
    "Sortie sportive",
    "Voyage scolaire",
    "Séjour linguistique",
    "Échange scolaire",
];
const MAX_NATURES: usize = 30;

#[derive(Debug, Clone, Serialize)]
pub struct NatureDemandeVue {
    pub nature: Option<String>,
    pub choix: Vec<String>,
    pub peut_choisir: bool,
    /// La direction règle la liste de l'établissement.
    pub peut_regler: bool,
}

async fn liste(conn: &mut sqlx::PgConnection, etab: Uuid) -> Result<Vec<String>, EntDbError> {
    let l: Option<Vec<String>> =
        sqlx::query_scalar("SELECT libelles FROM ent_sortie_natures WHERE etablissement_id = $1")
            .bind(etab)
            .fetch_optional(conn)
            .await
            .map_err(db)?;
    Ok(l.unwrap_or_else(|| NATURES_PAR_DEFAUT.iter().map(|s| s.to_string()).collect()))
}

impl PgEnt {
    pub async fn voyage_nature_demande(&self, a: &Acteur<'_>, id: Uuid) -> Result<NatureDemandeVue, EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        if !acces.porteur
            && !acces.encadrant
            && !acces.a(Action::VoyagesValider)
            && !acces.gere(Action::VoyagesModifier)
            && !crate::voyages_argent_repo::peut_argent(&acces)
        {
            return Err(interdit());
        }
        let nature: Option<String> =
            sqlx::query_scalar("SELECT nature_demande FROM ent_sortie WHERE etablissement_id = $1 AND id = $2")
                .bind(a.etablissement_id)
                .bind(id)
                .fetch_one(&mut *t)
                .await
                .map_err(db)?;
        let choix = liste(&mut t, a.etablissement_id).await?;
        t.commit().await.map_err(db)?;
        Ok(NatureDemandeVue {
            nature,
            choix,
            peut_choisir: s.etat != "close" && (acces.porteur || acces.gere(Action::VoyagesModifier)),
            peut_regler: acces.a(Action::VoyagesValider),
        })
    }

    pub async fn voyage_nature_demande_choisir(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        nature: Option<String>,
    ) -> Result<(), EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !(acces.porteur || acces.gere(Action::VoyagesModifier)) || s.etat == "close" {
            return Err(interdit());
        }
        let nature = nature.map(|n| n.trim().to_string()).filter(|n| !n.is_empty());
        if let Some(n) = &nature {
            if !liste(&mut t, a.etablissement_id).await?.contains(n) {
                return Err(invalide());
            }
        }
        sqlx::query("UPDATE ent_sortie SET nature_demande = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(a.etablissement_id)
            .bind(id)
            .bind(&nature)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        journaliser(&mut t, a, id, Fait { apres: nature, ..Fait::simple("nature_demande_choisie") }).await?;
        t.commit().await.map_err(db)
    }

    /// La liste de l'établissement (direction). Les sorties gardent la nature déjà choisie.
    pub async fn voyages_natures_regler(&self, a: &Acteur<'_>, libelles: Vec<String>) -> Result<(), EntDbError> {
        self.voyages_exiger(a, Action::VoyagesValider).await?;
        let mut propres: Vec<String> = Vec::new();
        for l in libelles {
            let l = l.trim().to_string();
            if l.chars().count() > 80 {
                return Err(invalide());
            }
            if !l.is_empty() && !propres.contains(&l) {
                propres.push(l);
            }
        }
        if propres.is_empty() || propres.len() > MAX_NATURES {
            return Err(invalide());
        }
        let mut t = tx(self, a).await?;
        sqlx::query(
            "INSERT INTO ent_sortie_natures (etablissement_id, libelles, modifie_par) VALUES ($1,$2,$3)
             ON CONFLICT (etablissement_id) DO UPDATE SET libelles = excluded.libelles, modifie_par = excluded.modifie_par,
                    modifie_le = now()",
        )
        .bind(a.etablissement_id)
        .bind(&propres)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)
    }
}
