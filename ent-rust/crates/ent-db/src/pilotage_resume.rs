//! Socle 47, lot PI2 (suite) : évolution d'un indicateur d'une période à l'autre (IND-116), « ma classe » du professeur
//! principal comparée au niveau, sans nom (IND-136, IND-137), et résumé hebdomadaire sur abonnement (IND-154, IND-155).
//!
//! Les valeurs d'établissement passent par la porte unique `pilotage_valeur` (secret statistique). « Ma classe » ne rend
//! que des moyennes par élève, et rien en dessous de cinq élèves.

use chrono::{Datelike, NaiveDate, Timelike};
use ent_auth::Action;
use uuid::Uuid;

use crate::internat_nuit::db;
use crate::notif_modules::{notifier_comptes, Avis};
use crate::pilotage_pi3::ValeurDiffusee;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Effectif sous lequel une classe ou un niveau n'est pas chiffré (R-PI, secret statistique).
const EFFECTIF_MIN: usize = 5;
/// Nombre de périodes dans une évolution.
const PERIODES_EVOLUTION: usize = 12;

#[derive(Debug, Clone)]
pub struct PointSerie {
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    pub valeur: ValeurDiffusee,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct LigneComparee {
    pub libelle: String,
    pub classe: Option<f64>,
    pub niveau: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct MaClassePilotage {
    pub classe_id: Uuid,
    pub classe: String,
    pub niveau: String,
    pub effectif: usize,
    pub effectif_niveau: usize,
    /// Période des résultats, si une période est ouverte.
    pub periode: Option<String>,
    /// Depuis la rentrée, par élève.
    pub assiduite: Vec<LigneComparee>,
    /// Moyennes publiées de la période, par discipline.
    pub resultats: Vec<LigneComparee>,
}

/// Moyenne par élève ; rien sous l'effectif minimal.
fn moyenne(valeurs: &[f64]) -> Option<f64> {
    (valeurs.len() >= EFFECTIF_MIN).then(|| (valeurs.iter().sum::<f64>() / valeurs.len() as f64 * 100.0).round() / 100.0)
}

/// La moyenne du niveau, seulement si le reste du niveau (hors classe) est vide ou compte au moins cinq élèves :
/// sinon la soustraction « niveau moins classe » dévoilerait ceux qui restent.
fn moyenne_niveau(niveau: &[f64], dans_la_classe: usize) -> Option<f64> {
    let reste = niveau.len().saturating_sub(dans_la_classe);
    if reste > 0 && reste < EFFECTIF_MIN {
        return None;
    }
    moyenne(niveau)
}

/// Heure de l'établissement à partir de laquelle le résumé hebdomadaire part.
const HEURE_ENVOI: u32 = 7;

impl PgEnt {
    /// La valeur d'ensemble d'un indicateur sur la période choisie et les précédentes de même nature, de la plus ancienne
    /// à la plus récente. Une période sans valeur n'a pas de point : jamais un zéro inventé.
    pub async fn pilotage_serie(&self, etab: Uuid, acteur: Uuid, role: &str, code: &str, periode: Uuid) -> Result<Vec<PointSerie>, EntDbError> {
        let periodes = self.pilotage_periodes_lire(etab, acteur, role, None).await?;
        let Some((nature, borne)) = periodes.iter().find(|p| p.id == periode).map(|p| (p.nature.clone(), p.debut)) else {
            return Err(EntDbError::Domain(domain_eleve::DomainError::NotFound));
        };
        let mut points = Vec::new();
        for p in periodes.into_iter().filter(|p| p.nature == nature && p.debut <= borne).take(PERIODES_EVOLUTION) {
            let valeurs = self.pilotage_valeur(etab, acteur, role, code, p.id).await?;
            if let Some(valeur) = valeurs.into_iter().find(|v| v.modalite_1.is_none() && v.modalite_2.is_none()) {
                points.push(PointSerie { debut: p.debut, fin: p.fin, valeur });
            }
        }
        points.reverse();
        Ok(points)
    }

    /// Les classes dont l'acteur est professeur principal aujourd'hui, comparées à leur niveau. Vide pour les autres.
    pub async fn pilotage_ma_classe_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<Vec<MaClassePilotage>, EntDbError> {
        if matches!(role, "parent" | "eleve") {
            return Err(EntDbError::Forbidden);
        }
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let classes: Vec<(Uuid, String, String, Uuid, NaiveDate)> = sqlx::query_as(
            "SELECT DISTINCT c.id, c.libelle, COALESCE(c.niveau, ''), c.annee_id, y.date_debut
               FROM ent_mission m
               JOIN ent_mission_type t ON t.id = m.type_id AND t.code = 'professeur_principal'
               JOIN ent_agent ag ON ag.etablissement_id = m.etablissement_id AND ag.id = m.agent_id
               JOIN ent_personne pe ON pe.etablissement_id = ag.etablissement_id AND pe.id = ag.personne_id
               JOIN ent_mission_perimetre p ON p.etablissement_id = m.etablissement_id AND p.mission_id = m.id AND p.nature = 'classe'
               JOIN ent_classe c ON c.etablissement_id = m.etablissement_id AND c.id = p.cible_id
               JOIN ent_annee_scolaire y ON y.etablissement_id = c.etablissement_id AND y.id = c.annee_id
                    AND y.date_debut <= $3 AND y.date_fin >= $3
              WHERE m.etablissement_id = $1 AND pe.user_id = $2 AND m.annule_le IS NULL AND m.du <= $3 AND (m.au IS NULL OR m.au >= $3)
              ORDER BY 2",
        )
        .bind(etab)
        .bind(acteur)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut sortie = Vec::with_capacity(classes.len());
        for (classe_id, libelle, niveau, annee, debut) in classes {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            // Les élèves du niveau, avec la classe de chacun.
            let eleves: Vec<(Uuid, Uuid)> = sqlx::query_as(
                "SELECT DISTINCT ON (e.id) e.id, c.id
                   FROM ent_classe c
                   JOIN ent_eleve e ON e.etablissement_id = c.etablissement_id
                        AND (e.classe IN (c.code, c.libelle) OR EXISTS (
                             SELECT 1 FROM ent_affectation a WHERE a.etablissement_id = c.etablissement_id AND a.classe_id = c.id
                                AND a.eleve_id = e.id AND a.date_debut <= $4 AND (a.date_fin IS NULL OR a.date_fin >= $4)))
                  WHERE c.etablissement_id = $1 AND c.annee_id = $2 AND (c.id = $5 OR ($3 <> '' AND c.niveau = $3))
                    AND (e.date_sortie IS NULL OR e.date_sortie > $4)
                  ORDER BY e.id, (c.id = $5) DESC",
            )
            .bind(etab)
            .bind(annee)
            .bind(&niveau)
            .bind(jour)
            .bind(classe_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let retards: Vec<(Uuid, i64)> = sqlx::query_as(
                "SELECT eleve_id, count(*) FROM ent_retard WHERE etablissement_id = $1 AND jour BETWEEN $2 AND $3 GROUP BY eleve_id",
            )
            .bind(etab)
            .bind(debut)
            .bind(jour)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let periode: Option<(Uuid, String)> = sqlx::query_as(
                "SELECT p.id, p.libelle FROM ent_periode p LEFT JOIN ent_niveau n ON n.id = p.niveau_id
                  WHERE p.etablissement_id = $1 AND p.annee_id = $2 AND p.date_debut <= $3 AND (p.niveau_id IS NULL OR n.code = $4)
                  ORDER BY (p.date_fin >= $3) DESC, (p.niveau_id IS NOT NULL) DESC, p.date_debut DESC LIMIT 1",
            )
            .bind(etab)
            .bind(annee)
            .bind(jour)
            .bind(&niveau)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            // (matière, de la classe, moyenne de l'élève)
            let mut notes: Vec<(Uuid, bool, f64)> = Vec::new();
            if let Some((periode_id, _)) = &periode {
                for (eleve, c) in &eleves {
                    let m = crate::evaluations_v1::moyennes_tx(&mut tx, etab, *eleve, *periode_id, true).await?;
                    for x in m.matieres {
                        if let Some(v) = x.moyenne.affichee_m {
                            notes.push((x.matiere_id, *c == classe_id, v as f64 / 1000.0));
                        }
                    }
                }
            }
            let mut matieres: Vec<Uuid> = notes.iter().filter(|n| n.1).map(|n| n.0).collect();
            matieres.sort_unstable();
            matieres.dedup();
            let noms: Vec<(Uuid, String)> = sqlx::query_as("SELECT id, libelle FROM ent_matiere WHERE etablissement_id = $1 AND id = ANY($2)")
                .bind(etab)
                .bind(&matieres)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
            tx.commit().await.map_err(db)?;
            let demi = self.calculer_demi_journees(etab, None, debut, jour).await?;
            let par_eleve = |de_la_classe: bool, f: &dyn Fn(Uuid) -> i64| -> Vec<f64> {
                eleves.iter().filter(|e| !de_la_classe || e.1 == classe_id).map(|e| f(e.0) as f64).collect()
            };
            let absences = |e: Uuid| demi.iter().filter(|d| d.eleve_id == e && d.compte).count() as i64;
            let non_justifiees = |e: Uuid| demi.iter().filter(|d| d.eleve_id == e && d.compte && d.non_justifiee).count() as i64;
            let retard = |e: Uuid| retards.iter().find(|r| r.0 == e).map_or(0, |r| r.1);
            let ligne = |libelle: &str, f: &dyn Fn(Uuid) -> i64| LigneComparee {
                libelle: libelle.into(),
                classe: moyenne(&par_eleve(true, f)),
                niveau: moyenne_niveau(&par_eleve(false, f), par_eleve(true, f).len()),
            };
            let assiduite = vec![
                ligne("Demi-journées d'absence par élève", &absences),
                ligne("Dont non justifiées", &non_justifiees),
                ligne("Retards par élève", &retard),
            ];
            let mut resultats: Vec<LigneComparee> = matieres
                .iter()
                .filter_map(|m| {
                    let de = |seulement_classe: bool| -> Vec<f64> {
                        notes.iter().filter(|n| n.0 == *m && (!seulement_classe || n.1)).map(|n| n.2).collect()
                    };
                    // Une discipline suivie par moins de cinq élèves de la classe n'apparaît pas.
                    moyenne(&de(true)).map(|c| LigneComparee {
                        libelle: noms.iter().find(|n| n.0 == *m).map_or_else(|| "Autre enseignement".into(), |n| n.1.clone()),
                        classe: Some(c),
                        niveau: moyenne_niveau(&de(false), de(true).len()),
                    })
                })
                .collect();
            resultats.sort_by(|a, b| a.libelle.cmp(&b.libelle));
            sortie.push(MaClassePilotage {
                classe_id,
                classe: libelle,
                niveau,
                effectif: eleves.iter().filter(|e| e.1 == classe_id).count(),
                effectif_niveau: eleves.len(),
                periode: periode.map(|p| p.1),
                assiduite,
                resultats,
            });
        }
        Ok(sortie)
    }

    /// Suis-je abonné au résumé hebdomadaire ?
    pub async fn pilotage_resume_abonne(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<bool, EntDbError> {
        if !self.a_action_etablissement(etab, acteur, role, Action::PilotageLire).await? {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let actif: Option<bool> = sqlx::query_scalar("SELECT actif FROM pil_abonnement_resume WHERE etablissement_id = $1 AND user_id = $2")
            .bind(etab)
            .bind(acteur)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        Ok(actif.unwrap_or(false))
    }

    /// S'abonne ou se désabonne ; personne n'est abonné d'office.
    pub async fn pilotage_resume_abonner(&self, etab: Uuid, acteur: Uuid, role: &str, actif: bool) -> Result<(), EntDbError> {
        if !self.a_action_etablissement(etab, acteur, role, Action::PilotageLire).await? {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO pil_abonnement_resume (etablissement_id, user_id, actif) VALUES ($1, $2, $3) \
             ON CONFLICT (etablissement_id, user_id) DO UPDATE SET actif = EXCLUDED.actif, modifie_le = now()",
        )
        .bind(etab)
        .bind(acteur)
        .bind(actif)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// Envoie le résumé de la semaine aux abonnés d'un établissement, au jour réglé (lundi par défaut) à partir de
    /// sept heures (heure de l'établissement). Une fois par personne et par semaine, aux droits du moment. Un échec sur un abonné n'arrête pas
    /// les autres.
    pub async fn pilotage_resume_envoyer_a(&self, etab: Uuid, jour: NaiveDate, heure: u32) -> Result<usize, EntDbError> {
        if heure < HEURE_ENVOI {
            return Ok(0);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let choisi = crate::structure_etab::structure::entier(&mut tx, etab, "pilotage.resume_jour").await?;
        tx.commit().await.map_err(db)?;
        if i64::from(jour.weekday().number_from_monday()) != choisi {
            return Ok(0);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let abonnes: Vec<(Uuid, Vec<String>)> = sqlx::query_as(
            "SELECT a.user_id, array_agg(DISTINCT m.role ORDER BY m.role) FROM pil_abonnement_resume a \
               JOIN ent_membership m ON m.etablissement_id = a.etablissement_id AND m.user_id = a.user_id AND m.etat = 'ouvert' \
              WHERE a.etablissement_id = $1 AND a.actif GROUP BY a.user_id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut envoyes = 0;
        for (user, roles) in abonnes {
            match self.pilotage_resume_envoyer_un(etab, jour, user, &roles).await {
                Ok(true) => envoyes += 1,
                Ok(false) => {}
                Err(e) => tracing::warn!(nature = %crate::internat_sorties::nature_erreur(&e), "résumé de pilotage non envoyé à un abonné"),
            }
        }
        Ok(envoyes)
    }

    /// Envoie à une personne, avec le premier de ses rôles qui ouvre le pilotage.
    async fn pilotage_resume_envoyer_un(&self, etab: Uuid, jour: NaiveDate, user: Uuid, roles: &[String]) -> Result<bool, EntDbError> {
        for role in roles {
            let corps = match self.pilotage_resume_texte(etab, user, role).await {
                Ok(Some(t)) => t,
                // Ce rôle n'ouvre pas le pilotage, ou n'a rien à dire : essayer le suivant.
                Ok(None) | Err(EntDbError::Forbidden) => continue,
                Err(e) => return Err(e),
            };
            let semaine = jour.iso_week();
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let avis = Avis {
                etablissement_id: etab,
                kind: "pilotage.resume_hebdo",
                titre: "Votre résumé de pilotage de la semaine",
                corps: &corps,
                eleve_id: None,
                objet_id: user,
                cle: format!("pilotage.resume:{}-{}", semaine.year(), semaine.week()),
            };
            notifier_comptes(&mut tx, &avis, &[user]).await?;
            tx.commit().await.map_err(db)?;
            return Ok(true);
        }
        Ok(false)
    }

    /// Les chiffres d'ensemble du tableau de la personne pour le dernier mois calculé, ou rien.
    async fn pilotage_resume_texte(&self, etab: Uuid, user: Uuid, role: &str) -> Result<Option<String>, EntDbError> {
        let Some(profil) = self.pilotage_profils(etab, user, role).await?.first().copied() else { return Ok(None) };
        let periodes = self.pilotage_periodes_lire(etab, user, role, Some("mois")).await?;
        let Some(periode) = periodes.first() else { return Ok(None) };
        let tableau = self.pilotage_tableau(etab, user, role, profil, periode.id).await?;
        let lignes: Vec<String> = tableau
            .tuiles
            .iter()
            .filter_map(|t| {
                let v = t.valeurs.as_ref()?.iter().find(|v| v.modalite_1.is_none() && v.modalite_2.is_none())?;
                if v.diffusion != domain_eleve::pilotage::Diffusion::Publiable {
                    return None;
                }
                let n = v.numerateur?;
                let chiffre = match v.denominateur {
                    Some(d) if d > 0.0 => format!("{n} sur {d}"),
                    _ => format!("{n}"),
                };
                Some(format!("{} : {chiffre}", t.libelle))
            })
            .collect();
        Ok((!lignes.is_empty()).then(|| format!("Mois commencé le {}. {}. Détail dans Pilotage.", periode.debut.format("%d/%m/%Y"), lignes.join(" ; "))))
    }

    /// La tâche, tous établissements (toutes les heures ; n'envoie que le lundi).
    pub async fn pilotage_resume_tache(&self) -> Result<usize, EntDbError> {
        let mut total = 0;
        for etab in crate::tenant_tx::etablissements_systeme(self.pool(), crate::tenant_tx::ContexteSysteme::JobPlanifie("pilotage_resume_hebdo"))
            .await
            .map_err(db)?
        {
            let maintenant = self.maintenant_etablissement(etab).await?;
            match self.pilotage_resume_envoyer_a(etab, maintenant.date(), maintenant.hour()).await {
                Ok(n) => total += n,
                Err(e) => tracing::warn!(nature = %crate::internat_sorties::nature_erreur(&e), "résumé de pilotage non envoyé pour un établissement"),
            }
        }
        Ok(total)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_niveau_se_tait_quand_la_soustraction_devoilerait_le_reste() {
        let cinq = [1.0; 5];
        assert!(moyenne_niveau(&cinq, 5).is_some(), "le niveau est la classe");
        assert!(moyenne_niveau(&[1.0; 6], 5).is_none(), "un seul autre élève");
        assert!(moyenne_niveau(&[1.0; 9], 5).is_none(), "quatre autres");
        assert!(moyenne_niveau(&[1.0; 10], 5).is_some(), "cinq autres");
        assert!(moyenne_niveau(&[1.0; 4], 0).is_none(), "niveau trop petit");
    }
}
