//! Trombinoscope, cartes d'élève et fiches d'urgence imprimés. Aucun droit nouveau : la liste, la photo (droit à l'image, refus,
//! mesures de protection) et la fiche d'urgence (cercle de soins, audience, journal) passent par les lectures
//! existantes. L'impression est plus stricte que l'écran : un élève protégé n'apparaît sur aucun trombinoscope
//! exporté, même pour la direction.

use std::collections::HashMap;

use ent_auth::Action;
use uuid::Uuid;

use crate::sante_s2::exiger_n1;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;
use crate::vie_scolaire::db;

/// Une classe au plus par impression.
pub const FICHES_MAX: usize = 45;

const MODULE_INACTIF: &str = "Les fiches d'urgence ne sont pas disponibles : le module santé n'est pas activé. \
    La direction l'active, après l'avis favorable du délégué à la protection des données (attesté par la personne \
    désignée) et la désignation d'une infirmière ou d'un référent PAI.";

pub struct CarteClasse {
    pub nom: String,
    pub prenom: String,
    pub naissance: Option<chrono::NaiveDate>,
    pub classe: String,
    pub photo: Option<Vec<u8>>,
    pub badge: Option<String>,
}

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

    /// Cartes d'élève d'une classe (ou des seuls noms commençant par `debut_nom`, pour une carte perdue). Réservé à
    /// qui gère la scolarité. La photo suit les mêmes refus qu'à l'écran ; un élève protégé a sa carte, que seul
    /// voit et imprime un acteur autorisé à le voir. Rend aussi l'année scolaire imprimée.
    pub async fn cartes_eleves_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        classe: &str,
        debut_nom: Option<&str>,
    ) -> Result<(String, Vec<CarteClasse>), EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::ElevesScolariteGerer)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut liste = self
            .list_trombi_classe_for_actor(etab, acteur, role, classe, jour)
            .await?;
        if let Some(debut) = debut_nom.map(str::trim).filter(|d| !d.is_empty()) {
            let debut = debut.to_lowercase();
            liste.retain(|e| e.nom.to_lowercase().starts_with(&debut));
        }
        if liste.len() > FICHES_MAX {
            return Err(EntDbError::SaisieInvalide(
                "plus de 45 cartes : indiquez le début d'un nom",
            ));
        }
        // Une carte porte l'identité et la photo : chaque impression est tracée, élève par élève, avant d'être servie.
        for e in &liste {
            self.tracer_consultation(
                etab,
                acteur,
                role,
                Some(e.eleve_id),
                "carte_eleve",
                "Carte d'élève imprimée",
                false,
            )
            .await?;
        }
        let ids: Vec<Uuid> = liste.iter().map(|e| e.eleve_id).collect();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let details: Vec<(Uuid, Option<chrono::NaiveDate>, Option<String>)> = sqlx::query_as(
            "SELECT id, date_naissance, numero_badge FROM ent_eleve
              WHERE etablissement_id = $1 AND id = ANY($2)",
        )
        .bind(etab)
        .bind(&ids)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut details: HashMap<_, _> = details.into_iter().map(|(i, n, b)| (i, (n, b))).collect();
        let mut cartes = Vec::with_capacity(liste.len());
        for e in liste {
            let photo = match e.photo_key {
                Some(_) => self
                    .get_photo_eleve_bytes_for_actor(etab, acteur, role, e.eleve_id)
                    .await
                    .ok()
                    .flatten(),
                None => None,
            };
            let (naissance, badge) = details.remove(&e.eleve_id).unwrap_or_default();
            cartes.push(CarteClasse {
                nom: e.nom,
                prenom: e.prenom,
                naissance,
                classe: classe.to_string(),
                photo,
                badge,
            });
        }
        let annee = crate::discipline_d1::annee_scolaire(jour);
        Ok((format!("{annee}-{}", annee + 1), cartes))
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
        // Module non activé : le dire tel quel ici, avec qui peut l'ouvrir, plutôt que la consigne de l'infirmerie.
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        match exiger_n1(&mut tx, etab).await {
            Ok(()) => {}
            Err(EntDbError::Refus(RefusMetier::Conflit, _)) => {
                return Err(EntDbError::Refus(RefusMetier::Conflit, MODULE_INACTIF));
            }
            Err(e) => return Err(e),
        }
        tx.commit().await.map_err(db)?;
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
