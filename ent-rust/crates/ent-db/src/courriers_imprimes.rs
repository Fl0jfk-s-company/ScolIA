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

/// Au plus ce nombre de classes par impression de masques.
pub const MASQUES_CLASSES_MAX: usize = 80;

const MASQUES_PERIMETRE: &str =
    "Vous ne suivez qu'une partie des élèves : un masque serait incomplet. \
    Demandez-le à la vie scolaire ou au secrétariat.";

/// Les élèves d'une classe dans l'ordre des encoches ; `None` = élève non nommé (« Réservé »), placé à la fin pour que
/// son rang dans l'alphabet ne le désigne pas.
pub struct ClasseAMasquer {
    pub classe: String,
    pub eleves: Vec<Option<(String, String)>>,
    pub non_nommes: usize,
}

pub struct MasquesPrepares {
    pub modele: ent_pdf::ModeleBac,
    pub jour: chrono::NaiveDate,
    pub classes: Vec<ClasseAMasquer>,
}

impl PgEnt {
    /// Mêmes droits que le trombinoscope, et aucun périmètre restreint. `classes` vide = toutes.
    pub async fn masques_telephones_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        classes: &[String],
    ) -> Result<MasquesPrepares, EntDbError> {
        let parsed = ent_auth::Role::parse(role).ok_or(EntDbError::Forbidden)?;
        if !(PgEnt::role_can_manage_eleves(role)
            || parsed.can_read_all_eleves()
            || parsed.can_faire_appel())
        {
            return Err(EntDbError::Forbidden);
        }
        if self
            .eleves_suivis_restreints(etab, acteur, role)
            .await?
            .is_some()
        {
            return Err(EntDbError::Refus(RefusMetier::Interdit, MASQUES_PERIMETRE));
        }
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut modele = ent_pdf::ModeleBac::default();
        for (cle, champ) in [
            ("masques.colonnes", &mut modele.colonnes),
            ("masques.rangees", &mut modele.rangees),
            ("masques.encoche_largeur", &mut modele.encoche_largeur),
            ("masques.encoche_hauteur", &mut modele.encoche_hauteur),
            ("masques.ecart_horizontal", &mut modele.ecart_horizontal),
            ("masques.ecart_vertical", &mut modele.ecart_vertical),
            ("masques.bloc_largeur", &mut modele.bloc_largeur),
            ("masques.bloc_hauteur", &mut modele.bloc_hauteur),
        ] {
            *champ = crate::structure_etab::structure::entier(&mut tx, etab, cle).await? as u32;
        }
        let mut noms: Vec<String> = classes
            .iter()
            .map(|c| c.trim().to_string())
            .filter(|c| !c.is_empty())
            .collect();
        if noms.is_empty() {
            noms = sqlx::query_scalar(
                "SELECT DISTINCT p.valeur FROM ent_eleve_periode p
                   JOIN ent_eleve e ON e.etablissement_id = p.etablissement_id AND e.id = p.eleve_id
                  WHERE p.etablissement_id = $1 AND p.kind = 'classe' AND p.date_debut <= $2
                    AND (p.date_fin IS NULL OR p.date_fin >= $2) AND e.fusionne_dans IS NULL
                    AND (e.date_entree IS NULL OR e.date_entree <= $2) AND (e.date_sortie IS NULL OR e.date_sortie > $2)
                  ORDER BY p.valeur",
            )
            .bind(etab)
            .bind(jour)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        let mut vues = std::collections::HashSet::new();
        noms.retain(|n| vues.insert(n.clone()));
        if noms.len() > MASQUES_CLASSES_MAX {
            return Err(EntDbError::SaisieInvalide(
                "plus de 80 classes : choisissez-en moins",
            ));
        }
        let mut out = Vec::with_capacity(noms.len());
        for classe in noms {
            let liste = self.list_trombi_classe_brute(etab, &classe, jour).await?;
            let ids: Vec<Uuid> = liste.iter().map(|e| e.0).collect();
            let proteges = self.eleves_proteges_parmi(etab, &ids).await?;
            let non_nommes = proteges.len();
            let mut eleves: Vec<Option<(String, String)>> = liste
                .into_iter()
                .filter(|e| !proteges.contains(&e.0))
                .map(|(_, nom, prenom)| Some((nom, prenom)))
                .collect();
            eleves.extend(std::iter::repeat_with(|| None).take(non_nommes));
            out.push(ClasseAMasquer {
                classe,
                eleves,
                non_nommes,
            });
        }
        Ok(MasquesPrepares {
            modele,
            jour,
            classes: out,
        })
    }

    /// Identifiants et noms des élèves présents dans la classe ce jour-là, protégés compris : à n'utiliser que pour
    /// compter les encoches, jamais pour écrire le nom d'un protégé.
    async fn list_trombi_classe_brute(
        &self,
        etab: Uuid,
        classe: &str,
        jour: chrono::NaiveDate,
    ) -> Result<Vec<(Uuid, String, String)>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as(
            "SELECT DISTINCT e.id, e.nom, e.prenom FROM ent_eleve e
               JOIN ent_eleve_periode p ON p.etablissement_id = e.etablissement_id AND p.eleve_id = e.id
                    AND p.kind = 'classe' AND p.valeur = $2 AND p.date_debut <= $3
                    AND (p.date_fin IS NULL OR p.date_fin >= $3)
              WHERE e.etablissement_id = $1 AND e.fusionne_dans IS NULL
                AND (e.date_entree IS NULL OR e.date_entree <= $3) AND (e.date_sortie IS NULL OR e.date_sortie > $3)
              ORDER BY e.nom, e.prenom, e.id",
        )
        .bind(etab)
        .bind(classe)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)
    }

    /// Une trace par classe imprimée, écrite avant que le document soit servi.
    pub async fn tracer_masques_imprimes(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        classes: &[String],
    ) -> Result<(), EntDbError> {
        for classe in classes {
            self.tracer_consultation(
                etab,
                acteur,
                role,
                None,
                "masques_telephones",
                &format!("Masques des boîtes à téléphones imprimés, classe {classe}"),
                false,
            )
            .await?;
        }
        Ok(())
    }
}
