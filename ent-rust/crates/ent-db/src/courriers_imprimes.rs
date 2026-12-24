//! Trombinoscope et fiches d'urgence imprimées. Aucun droit nouveau : la liste, la photo (droit à l'image, refus,
//! mesures de protection) et la fiche d'urgence (cercle de soins, audience, journal) passent par les lectures
//! existantes. L'impression est plus stricte que l'écran : un élève protégé n'apparaît sur aucun trombinoscope
//! exporté, même pour la direction.

use uuid::Uuid;

use crate::service::{EntDbError, PgEnt};

/// Une classe au plus par impression.
pub const FICHES_MAX: usize = 45;

pub struct PortraitClasse {
    pub nom: String,
    pub prenom: String,
    pub photo: Option<Vec<u8>>,
}

impl PgEnt {
    /// Élèves d'une classe et leurs photos affichables, pour l'impression.
    pub async fn trombinoscope_imprime_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        classe: &str,
    ) -> Result<Vec<PortraitClasse>, EntDbError> {
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut liste = self
            .list_trombi_classe_for_actor(etab, acteur, role, classe, jour)
            .await?;
        let ids: Vec<Uuid> = liste.iter().map(|e| e.eleve_id).collect();
        let proteges = self.eleves_proteges_parmi(etab, &ids).await?;
        liste.retain(|e| !proteges.contains(&e.eleve_id));
        let mut out = Vec::with_capacity(liste.len());
        for e in liste {
            // Sans clé, la photo est masquée ou absente ; un objet illisible donne la même case vide.
            let photo = match e.photo_key {
                Some(_) => self
                    .get_photo_eleve_bytes_for_actor(etab, acteur, role, e.eleve_id)
                    .await
                    .ok()
                    .flatten(),
                None => None,
            };
            out.push(PortraitClasse {
                nom: e.nom,
                prenom: e.prenom,
                photo,
            });
        }
        Ok(out)
    }

    /// Fiches d'urgence d'une classe : chacune est autorisée et journalisée séparément. Les élèves dont l'acteur ne
    /// peut pas lire la fiche sont comptés, jamais nommés.
    pub async fn fiches_urgence_classe_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        classe: &str,
        contexte: &str,
    ) -> Result<(Vec<crate::sante_s2c::FicheUrgenceV2>, usize), EntDbError> {
        let jour = self.aujourdhui_etablissement(etab).await?;
        let liste = self
            .list_trombi_classe_for_actor(etab, acteur, role, classe, jour)
            .await?;
        if liste.len() > FICHES_MAX {
            return Err(EntDbError::Forbidden);
        }
        let (mut fiches, mut refusees) = (Vec::new(), 0);
        for e in liste {
            match self
                .sante_fiche_urgence_v2_for_actor(etab, acteur, role, e.eleve_id, contexte)
                .await
            {
                Ok(f) => fiches.push(f),
                Err(EntDbError::Forbidden) => refusees += 1,
                Err(e) => return Err(e),
            }
        }
        if fiches.is_empty() && refusees > 0 {
            return Err(EntDbError::Forbidden);
        }
        Ok((fiches, refusees))
    }
}
