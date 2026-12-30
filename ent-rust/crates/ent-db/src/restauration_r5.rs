//! Socle 40 (restauration), lot R5 — plats et allergènes (première tranche : le catalogue des plats).
//!
//! * RES-200 : créer un plat (catégorie, 14 allergènes, végétarien, labels, origine, saison) ;
//! * R-RS20 : un plat dont un allergène est « non renseigné » n'est pas publiable ; ce module expose le contrôle
//!   (`plats_non_publiables_lister`) que la publication des menus (tranche suivante) appliquera ;
//! * un plat ne contient aucune donnée sur une personne.

use std::collections::HashMap;

use domain_eleve::{
    valider_libelle_plat, valider_origine_viande, Allergene, AllergenesPlat, CategoriePlat,
    DomainError, LabelPlat, PresenceAllergene, RefusPlat,
};
use serde::Serialize;
use sqlx::Row;
use uuid::Uuid;

use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::TenantTx;

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Domain(crate::pg_err::map_sqlx("restauration_r5", e))
}

fn refus(r: RefusPlat) -> EntDbError {
    EntDbError::Refus(RefusMetier::Invalide, r.message())
}

/// Un plat et ses déclarations, tel que la cuisine et (après publication) les familles le voient.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlatVue {
    pub id: Uuid,
    pub libelle: String,
    pub categorie: &'static str,
    pub vegetarien: bool,
    pub origine_viande: Option<String>,
    pub de_saison: bool,
    pub actif: bool,
    /// Les 14 allergènes dans l'ordre réglementaire : `(code, présence)`.
    pub allergenes: Vec<(&'static str, &'static str)>,
    pub labels: Vec<&'static str>,
    /// Allergènes encore « non renseigné » : non vide, le plat n'est pas publiable (R-RS20).
    pub manquants: Vec<&'static str>,
}

#[derive(Debug, Clone)]
pub struct PlatSaisi {
    pub libelle: String,
    pub categorie: CategoriePlat,
    pub vegetarien: bool,
    pub origine_viande: Option<String>,
    pub de_saison: bool,
}

impl PgEnt {
    fn exiger_menus(role: &str) -> Result<(), EntDbError> {
        // Droit `repas.gerer` : celui qui gère la restauration compose aussi le catalogue des plats.
        if Self::role_can_manage_repas(role) {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Crée un plat : ses 14 allergènes naissent « non renseigné » (jamais d'allergène oublié).
    pub async fn plat_creer_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        saisi: PlatSaisi,
    ) -> Result<Uuid, EntDbError> {
        Self::exiger_menus(role)?;
        let libelle = valider_libelle_plat(&saisi.libelle).map_err(refus)?;
        let origine = valider_origine_viande(saisi.origine_viande.as_deref()).map_err(refus)?;
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_repas_plat (id, etablissement_id, libelle, categorie, vegetarien, origine_viande, de_saison)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(id)
        .bind(etablissement_id)
        .bind(&libelle)
        .bind(saisi.categorie.as_str())
        .bind(saisi.vegetarien)
        .bind(origine)
        .bind(saisi.de_saison)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_repas_plat_allergene (etablissement_id, plat_id, allergene_code)
             SELECT $1, $2, code FROM ent_repas_allergene",
        )
        .bind(etablissement_id)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Modifie les caractéristiques d'un plat (pas ses allergènes : voir `plat_allergenes_poser_for_actor`).
    pub async fn plat_modifier_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        plat_id: Uuid,
        saisi: PlatSaisi,
        actif: bool,
    ) -> Result<(), EntDbError> {
        Self::exiger_menus(role)?;
        let libelle = valider_libelle_plat(&saisi.libelle).map_err(refus)?;
        let origine = valider_origine_viande(saisi.origine_viande.as_deref()).map_err(refus)?;
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_repas_plat SET libelle = $3, categorie = $4, vegetarien = $5, origine_viande = $6,
                    de_saison = $7, actif = $8, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etablissement_id)
        .bind(plat_id)
        .bind(&libelle)
        .bind(saisi.categorie.as_str())
        .bind(saisi.vegetarien)
        .bind(origine)
        .bind(saisi.de_saison)
        .bind(actif)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(EntDbError::Domain(DomainError::NotFound));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Déclare la présence d'allergènes d'un plat (tout ou partie des 14). Un code inconnu refuse l'ensemble.
    pub async fn plat_allergenes_poser_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        plat_id: Uuid,
        presences: &[(Allergene, PresenceAllergene)],
    ) -> Result<(), EntDbError> {
        Self::exiger_menus(role)?;
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let existe: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_repas_plat WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etablissement_id)
        .bind(plat_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if existe.is_none() {
            return Err(EntDbError::Domain(DomainError::NotFound));
        }
        for (a, p) in presences {
            sqlx::query(
                "UPDATE ent_repas_plat_allergene SET presence = $4, modifie_le = now()
                  WHERE etablissement_id = $1 AND plat_id = $2 AND allergene_code = $3",
            )
            .bind(etablissement_id)
            .bind(plat_id)
            .bind(a.as_str())
            .bind(p.as_str())
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        sqlx::query(
            "UPDATE ent_repas_plat SET modifie_le = now() WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etablissement_id)
        .bind(plat_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Remplace les labels d'un plat.
    pub async fn plat_labels_poser_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        plat_id: Uuid,
        labels: &[LabelPlat],
    ) -> Result<(), EntDbError> {
        Self::exiger_menus(role)?;
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let existe: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_repas_plat WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etablissement_id)
        .bind(plat_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if existe.is_none() {
            return Err(EntDbError::Domain(DomainError::NotFound));
        }
        sqlx::query(
            "DELETE FROM ent_repas_plat_label WHERE etablissement_id = $1 AND plat_id = $2",
        )
        .bind(etablissement_id)
        .bind(plat_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for l in labels {
            sqlx::query(
                "INSERT INTO ent_repas_plat_label (etablissement_id, plat_id, label_code) VALUES ($1, $2, $3)
                 ON CONFLICT DO NOTHING",
            )
            .bind(etablissement_id)
            .bind(plat_id)
            .bind(l.as_str())
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Le catalogue des plats (RES-200), avec leurs 14 allergènes et leurs labels.
    pub async fn plats_lister_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        actifs_seulement: bool,
    ) -> Result<Vec<PlatVue>, EntDbError> {
        if !Self::role_can_manage_repas(role) && !Self::role_can_scan_repas(role) {
            return Err(EntDbError::Forbidden);
        }
        self.plats_lire(etablissement_id, None, actifs_seulement)
            .await
    }

    /// Les plats qui bloquent une publication (R-RS20) parmi `plat_ids` : `(plat, allergènes non renseignés)`.
    pub async fn plats_non_publiables_lister(
        &self,
        etablissement_id: Uuid,
        plat_ids: &[Uuid],
    ) -> Result<Vec<(Uuid, String, Vec<&'static str>)>, EntDbError> {
        let plats = self
            .plats_lire(etablissement_id, Some(plat_ids), false)
            .await?;
        let mut trouves: Vec<Uuid> = plats.iter().map(|p| p.id).collect();
        trouves.sort();
        let mut manquants: Vec<(Uuid, String, Vec<&'static str>)> = plats
            .into_iter()
            .filter(|p| !p.manquants.is_empty())
            .map(|p| (p.id, p.libelle, p.manquants))
            .collect();
        // Un plat inconnu de l'établissement ne se publie pas non plus.
        for id in plat_ids {
            if trouves.binary_search(id).is_err() {
                manquants.push((
                    *id,
                    String::new(),
                    Allergene::TOUS.iter().map(|a| a.as_str()).collect(),
                ));
            }
        }
        Ok(manquants)
    }

    pub(crate) async fn plats_lire(
        &self,
        etablissement_id: Uuid,
        ids: Option<&[Uuid]>,
        actifs_seulement: bool,
    ) -> Result<Vec<PlatVue>, EntDbError> {
        let mut tx = TenantTx::begin_lecture_coherente(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let plats = sqlx::query(
            "SELECT id, libelle, categorie, vegetarien, origine_viande, de_saison, actif FROM ent_repas_plat
              WHERE etablissement_id = $1 AND (NOT $2 OR actif) AND ($3::uuid[] IS NULL OR id = ANY($3))
              ORDER BY categorie, libelle, id",
        )
        .bind(etablissement_id)
        .bind(actifs_seulement)
        .bind(ids)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut declarations: HashMap<Uuid, AllergenesPlat> = HashMap::new();
        for r in sqlx::query(
            "SELECT plat_id, allergene_code, presence FROM ent_repas_plat_allergene WHERE etablissement_id = $1",
        )
        .bind(etablissement_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        {
            let (code, presence): (String, String) = (r.get("allergene_code"), r.get("presence"));
            if let (Some(a), Some(p)) = (Allergene::parse(&code), PresenceAllergene::parse(&presence)) {
                declarations.entry(r.get("plat_id")).or_default().poser(a, p);
            }
        }
        let mut labels: HashMap<Uuid, Vec<LabelPlat>> = HashMap::new();
        for r in sqlx::query(
            "SELECT plat_id, label_code FROM ent_repas_plat_label WHERE etablissement_id = $1",
        )
        .bind(etablissement_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        {
            let code: String = r.get("label_code");
            if let Some(l) = LabelPlat::parse(&code) {
                labels.entry(r.get("plat_id")).or_default().push(l);
            }
        }
        Ok(plats
            .iter()
            .filter_map(|r| {
                let id: Uuid = r.get("id");
                let cat: String = r.get("categorie");
                let a = declarations.get(&id).cloned().unwrap_or_default();
                let mut ls = labels.get(&id).cloned().unwrap_or_default();
                ls.sort_by_key(|l| LabelPlat::TOUS.iter().position(|x| x == l));
                Some(PlatVue {
                    id,
                    libelle: r.get("libelle"),
                    categorie: CategoriePlat::parse(&cat)?.as_str(),
                    vegetarien: r.get("vegetarien"),
                    origine_viande: r.get("origine_viande"),
                    de_saison: r.get("de_saison"),
                    actif: r.get("actif"),
                    allergenes: Allergene::TOUS
                        .iter()
                        .map(|x| (x.as_str(), a.presence(*x).as_str()))
                        .collect(),
                    labels: ls.iter().map(|l| l.as_str()).collect(),
                    manquants: a.manquants().iter().map(|x| x.as_str()).collect(),
                })
            })
            .collect())
    }
}
