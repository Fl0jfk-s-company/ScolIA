//! Socle 40, lot R8 — paniers et repas hors self.
//!
//! * commandes de sortie du socle 42 : la restauration les **reçoit** (jours, catégories, variantes, quantités,
//!   livraison, sans aucun nom) et accuse réception de l'avis en cours (RES-195, RES-196) ;
//! * paniers famille du jour : consigne `repas_panier` publiée par la santé, **sans motif** ; lecture journalisée par
//!   le chemin des consignes (RES-197) ; remise enregistrée (RES-199) ;
//! * commandes de groupe : examen, journée banalisée, réunion, jury (RES-149, RES-198).

use chrono::{Duration, NaiveDate, NaiveTime};
use domain_eleve::DomainError;
use ent_auth::Role;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use uuid::Uuid;

use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::TenantTx;

pub const NATURES: [&str; 2] = ["sur_place", "panier"];
pub const MOTIFS_COMMANDE: [&str; 5] = ["examen", "journee_banalisee", "reunion", "jury", "autre"];
/// Code de consigne du panier fourni par la famille (catalogue santé).
const CODE_PANIER: &str = "repas_panier";

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Domain(crate::pg_err::map_sqlx("restauration_r8", e))
}

fn invalide(m: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Invalide, m)
}

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PanierAttendu {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub remis: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PaniersDuJour {
    /// Santé désactivée : la liste de l'infirmerie fait foi, rien n'est saisi à la place.
    pub sante_desactivee: bool,
    pub attendus: Vec<PanierAttendu>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CommandeGroupeSaisie {
    pub jour: NaiveDate,
    pub nature: String,
    pub motif: String,
    pub libelle: String,
    pub nombre: i32,
    #[serde(default)]
    pub nb_vegetarien: i32,
    #[serde(default)]
    pub nb_sans_porc: i32,
    #[serde(default)]
    pub centre_cout: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CommandeGroupe {
    pub id: Uuid,
    pub jour: NaiveDate,
    pub nature: String,
    pub motif: String,
    pub libelle: String,
    pub nombre: i32,
    pub nb_vegetarien: i32,
    pub nb_sans_porc: i32,
    pub centre_cout: Option<String>,
    pub statut: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LigneSortie {
    pub jour: NaiveDate,
    pub categorie: String,
    pub variante: String,
    pub quantite: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CommandeSortieRecue {
    pub commande_id: Uuid,
    pub sortie: String,
    pub livraison_heure: Option<NaiveTime>,
    pub livraison_lieu: Option<String>,
    pub numero_avis: i32,
    /// La commande a changé depuis le dernier avis : attendre l'avenant.
    pub modification_en_cours: bool,
    pub annulee: bool,
    pub confirmee: bool,
    pub lignes: Vec<LigneSortie>,
}

pub fn controle_commande(
    c: &CommandeGroupeSaisie,
    aujourd_hui: NaiveDate,
) -> Result<(), &'static str> {
    if !NATURES.contains(&c.nature.as_str()) || !MOTIFS_COMMANDE.contains(&c.motif.as_str()) {
        return Err("nature ou motif inconnu");
    }
    let n = c.libelle.trim().chars().count();
    if n == 0
        || n > 120
        || c.centre_cout
            .as_deref()
            .is_some_and(|t| t.chars().count() > 60)
    {
        return Err("libellé : 1 à 120 caractères (imputation : 60)");
    }
    if !(1..=2000).contains(&c.nombre)
        || c.nb_vegetarien < 0
        || c.nb_sans_porc < 0
        || c.nb_vegetarien.saturating_add(c.nb_sans_porc) > c.nombre
    {
        return Err("nombre de 1 à 2000 ; les variantes ne dépassent pas le total");
    }
    if c.jour <= aujourd_hui || c.jour > aujourd_hui + Duration::days(366) {
        return Err("commandez pour un jour à venir (un an au plus)");
    }
    Ok(())
}

impl PgEnt {
    /// Les paniers famille attendus aujourd'hui (RES-197).
    pub async fn repas_paniers_du_jour_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<PaniersDuJour, EntDbError> {
        // Droit et journal des lectures vérifiés par le chemin des consignes (R-RS15).
        let consignes = match self
            .consignes_du_jour_repas_for_actor(etab, role, acteur)
            .await?
        {
            Ok(l) => l,
            Err(()) => {
                return Ok(PaniersDuJour {
                    sante_desactivee: true,
                    attendus: Vec::new(),
                })
            }
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let remis: Vec<Uuid> = sqlx::query_scalar(
            "SELECT eleve_id FROM ent_repas_panier_remis WHERE etablissement_id = $1 AND jour = $2",
        )
        .bind(etab)
        .bind(domain_eleve::horloge::jour_paris())
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        drop(tx);
        let attendus = consignes
            .into_iter()
            .filter(|e| e.contraintes.iter().any(|c| c.code == CODE_PANIER))
            .map(|e| PanierAttendu {
                remis: remis.contains(&e.eleve_id),
                eleve_id: e.eleve_id,
                nom: e.nom,
                prenom: e.prenom,
                classe: e.classe,
            })
            .collect();
        Ok(PaniersDuJour {
            sante_desactivee: false,
            attendus,
        })
    }

    /// Enregistre la remise d'un panier famille (RES-199). Idempotent.
    pub async fn repas_panier_remettre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        activite: Uuid,
    ) -> Result<(), EntDbError> {
        if !Self::role_can_scan_repas(role) && !Self::role_can_manage_repas(role) {
            return Err(EntDbError::Forbidden);
        }
        self.exiger_eleve_visible(etab, acteur, role, eleve).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query(
            "INSERT INTO ent_repas_panier_remis (id, etablissement_id, eleve_id, jour, activite_id, remis_par)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (etablissement_id, eleve_id, jour, activite_id) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(eleve)
        .bind(domain_eleve::horloge::jour_paris())
        .bind(activite)
        .bind(acteur)
        .execute(&mut *tx)
        .await;
        match r {
            Ok(_) => {}
            Err(sqlx::Error::Database(d)) if d.is_foreign_key_violation() => {
                return Err(introuvable())
            }
            Err(e) => return Err(db(e)),
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Qui commande un repas de groupe : la direction, le secrétariat, la restauration.
    fn peut_commander(role: &str) -> bool {
        Self::role_can_manage_repas(role)
            || matches!(
                Role::parse(role),
                Some(Role::Direction | Role::Administratif)
            )
    }

    pub async fn repas_commandes_groupe_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<CommandeGroupe>, EntDbError> {
        if !Self::peut_commander(role) {
            return Err(EntDbError::Forbidden);
        }
        if au < du || (au - du).num_days() > 366 {
            return Err(invalide("période invalide (un an au plus)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(
            "SELECT id, jour, nature, motif, libelle, nombre, nb_vegetarien, nb_sans_porc, centre_cout, statut
               FROM ent_repas_commande_groupe
              WHERE etablissement_id = $1 AND jour BETWEEN $2 AND $3 ORDER BY jour, libelle LIMIT 1000",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        drop(tx);
        Ok(rows
            .iter()
            .map(|r| CommandeGroupe {
                id: r.get("id"),
                jour: r.get("jour"),
                nature: r.get("nature"),
                motif: r.get("motif"),
                libelle: r.get("libelle"),
                nombre: r.get("nombre"),
                nb_vegetarien: r.get("nb_vegetarien"),
                nb_sans_porc: r.get("nb_sans_porc"),
                centre_cout: r.get("centre_cout"),
                statut: r.get("statut"),
            })
            .collect())
    }

    pub async fn repas_commande_groupe_creer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        c: CommandeGroupeSaisie,
    ) -> Result<Uuid, EntDbError> {
        if !Self::peut_commander(role) {
            return Err(EntDbError::Forbidden);
        }
        controle_commande(&c, domain_eleve::horloge::jour_paris()).map_err(invalide)?;
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_repas_commande_groupe
                    (id, etablissement_id, jour, nature, motif, libelle, nombre, nb_vegetarien, nb_sans_porc,
                     centre_cout, demandee_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
        )
        .bind(id)
        .bind(etab)
        .bind(c.jour)
        .bind(&c.nature)
        .bind(&c.motif)
        .bind(c.libelle.trim())
        .bind(c.nombre)
        .bind(c.nb_vegetarien)
        .bind(c.nb_sans_porc)
        .bind(c.centre_cout.as_deref().map(str::trim).filter(|t| !t.is_empty()))
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Confirme (restauration) ou annule (restauration ou demandeur) une commande de groupe.
    pub async fn repas_commande_groupe_statut_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        confirmer: bool,
    ) -> Result<(), EntDbError> {
        if !Self::peut_commander(role) || (confirmer && !Self::role_can_manage_repas(role)) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = if confirmer {
            sqlx::query(
                "UPDATE ent_repas_commande_groupe SET statut = 'confirmee', confirmee_par = $3, modifie_le = now()
                  WHERE etablissement_id = $1 AND id = $2 AND statut = 'demandee'",
            )
            .bind(etab)
            .bind(id)
            .bind(acteur)
        } else {
            sqlx::query(
                "UPDATE ent_repas_commande_groupe SET statut = 'annulee', modifie_le = now()
                  WHERE etablissement_id = $1 AND id = $2 AND statut <> 'annulee' AND ($3 OR demandee_par = $4)",
            )
            .bind(etab)
            .bind(id)
            .bind(Self::role_can_manage_repas(role))
            .bind(acteur)
        }
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        tx.commit().await.map_err(db)?;
        if n == 0 {
            return Err(EntDbError::Refus(
                RefusMetier::Conflit,
                "cette commande ne peut pas changer ainsi",
            ));
        }
        Ok(())
    }

    /// Les commandes de sortie transmises à la restauration (boîte de réception), sans aucun nom.
    pub async fn repas_commandes_sorties_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<CommandeSortieRecue>, EntDbError> {
        if !Self::role_can_manage_repas(role) {
            return Err(EntDbError::Forbidden);
        }
        if au < du || (au - du).num_days() > 186 {
            return Err(invalide("période invalide (six mois au plus)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes: Vec<(Uuid, NaiveDate, String, String, i64)> = sqlx::query_as(
            "SELECT l.commande_id, l.jour, l.categorie, l.variante, l.quantite::bigint
               FROM ent_sortie_repas_ligne l
               JOIN ent_sortie_repas_commande c ON c.etablissement_id = l.etablissement_id AND c.id = l.commande_id
              WHERE l.etablissement_id = $1 AND l.jour BETWEEN $2 AND $3 AND l.quantite > 0
                AND c.statut <> 'brouillon' AND NOT (c.statut = 'annulee' AND c.numero_avis = 0)
              ORDER BY l.jour, l.categorie, l.variante",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let ids: Vec<Uuid> = lignes.iter().map(|l| l.0).collect();
        let commandes = sqlx::query(
            "SELECT c.id, s.titre, c.livraison_heure, c.livraison_lieu, c.numero_avis, c.statut,
                    (c.rev > c.rev_transmise) AS modifiee,
                    EXISTS (SELECT 1 FROM ent_repas_reception_sortie r
                             WHERE r.etablissement_id = c.etablissement_id AND r.commande_id = c.id
                               AND r.numero_avis = c.numero_avis) AS confirmee
               FROM ent_sortie_repas_commande c
               JOIN ent_sortie s ON s.etablissement_id = c.etablissement_id AND s.id = c.sortie_id
              WHERE c.etablissement_id = $1 AND c.id = ANY($2)",
        )
        .bind(etab)
        .bind(&ids)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        drop(tx);
        let mut v: Vec<CommandeSortieRecue> = commandes
            .iter()
            .map(|r| {
                let id: Uuid = r.get("id");
                let statut: String = r.get("statut");
                CommandeSortieRecue {
                    commande_id: id,
                    sortie: r.get("titre"),
                    livraison_heure: r.get("livraison_heure"),
                    livraison_lieu: r.get("livraison_lieu"),
                    numero_avis: r.get("numero_avis"),
                    modification_en_cours: r.get("modifiee"),
                    annulee: statut == "annulee",
                    confirmee: r.get("confirmee"),
                    lignes: lignes
                        .iter()
                        .filter(|l| l.0 == id)
                        .map(|l| LigneSortie {
                            jour: l.1,
                            categorie: l.2.clone(),
                            variante: l.3.clone(),
                            quantite: l.4,
                        })
                        .collect(),
                }
            })
            .collect();
        v.sort_by_key(|c| c.lignes.first().map(|l| l.jour));
        Ok(v)
    }

    /// Accuse réception de l'avis en cours d'une commande de sortie.
    pub async fn repas_commande_sortie_confirmer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        commande: Uuid,
        numero_avis: i32,
    ) -> Result<(), EntDbError> {
        if !Self::role_can_manage_repas(role) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let courant: i32 = sqlx::query_scalar(
            "SELECT numero_avis FROM ent_sortie_repas_commande
              WHERE etablissement_id = $1 AND id = $2 AND statut <> 'brouillon'",
        )
        .bind(etab)
        .bind(commande)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if courant != numero_avis {
            return Err(EntDbError::Refus(
                RefusMetier::Conflit,
                "la commande a changé : relisez-la",
            ));
        }
        sqlx::query(
            "INSERT INTO ent_repas_reception_sortie (id, etablissement_id, commande_id, numero_avis, confirmee_par)
             VALUES ($1, $2, $3, $4, $5) ON CONFLICT (commande_id, numero_avis) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(commande)
        .bind(numero_avis)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn le(j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 9, j).expect("date")
    }

    #[test]
    fn une_commande_vise_un_jour_a_venir_et_ses_variantes_tiennent() {
        let c = CommandeGroupeSaisie {
            jour: le(10),
            nature: "panier".into(),
            motif: "examen".into(),
            libelle: "Bac blanc".into(),
            nombre: 30,
            nb_vegetarien: 4,
            nb_sans_porc: 2,
            centre_cout: None,
        };
        assert!(controle_commande(&c, le(1)).is_ok());
        assert!(controle_commande(&c, le(10)).is_err());
        assert!(controle_commande(
            &CommandeGroupeSaisie {
                nb_vegetarien: 29,
                ..c.clone()
            },
            le(1)
        )
        .is_err());
        assert!(controle_commande(
            &CommandeGroupeSaisie {
                motif: "fete".into(),
                ..c
            },
            le(1)
        )
        .is_err());
    }
}
