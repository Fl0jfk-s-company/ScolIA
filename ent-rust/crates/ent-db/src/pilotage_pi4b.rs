//! Socle 47, lot PI4 (tranche 2) : port **assiduité** (socle 12), lu sur les mois arrêtés (`ent_asd_mois_arrete`).
//!
//! Lecture seule. Aucun identifiant de personne ne sort du port : seules des cellules agrégées par niveau (ou l'établissement entier).
//! Un mois non arrêté ne produit rien (R-AS : un décompte non figé n'est pas un fait).

use crate::internat_nuit::{db, refus};
use crate::pilotage_pi4::{
    dernier_jour_du_mois, inscription_a, Brute, NiveauSource, PeriodeCalcul,
};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use uuid::Uuid;

/// Seuil de la définition DEPP : demi-journées non justifiées dans le mois.
pub const SEUIL_DEPP: i32 = 4;

impl PgEnt {
    /// Cellules brutes d'un indicateur d'assiduité pour un mois civil entier **arrêté**.
    pub(crate) async fn pilotage_port_assiduite(
        &self,
        etab: Uuid,
        code: &str,
        p: &PeriodeCalcul,
    ) -> Result<Vec<Brute>, EntDbError> {
        if p.nature != "mois" || dernier_jour_du_mois(p.debut) != p.fin_periode {
            return Err(refus("cet indicateur se calcule sur un mois civil entier"));
        }
        let depp = match code {
            "assiduite.taux_absenteisme_depp" => true,
            "assiduite.eleves_seuil_r131_7" => false,
            _ => return Err(refus("aucun port de ce lot ne calcule cet indicateur")),
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let arrete: Option<(i32,)> = sqlx::query_as(
            "SELECT eleves FROM ent_asd_mois_cloture WHERE etablissement_id = $1 AND mois = $2",
        )
        .bind(etab)
        .bind(p.debut)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if arrete.is_none() {
            return Ok(Vec::new());
        }
        // Compté : l'élève scolarisé le dernier jour du mois ; son décompte figé du mois (s'il en a un) rejoint le numérateur.
        let compte = if depp {
            format!("a.non_justifiees >= {SEUIL_DEPP}")
        } else {
            "a.non_justifiees >= a.seuil_signalement".to_string()
        };
        let scolarise = "s.date_entree <= $3 AND (s.date_sortie IS NULL OR s.date_sortie > $3)";
        let (pop, hit): (i64, i64) = sqlx::query_as(&format!(
            "SELECT count(DISTINCT s.eleve_id), count(DISTINCT s.eleve_id) FILTER (WHERE {compte}) \
               FROM ent_eleve_scolarisation s \
               JOIN ent_eleve e ON e.etablissement_id = s.etablissement_id AND e.id = s.eleve_id AND e.fusionne_dans IS NULL \
               LEFT JOIN ent_asd_mois_arrete a ON a.etablissement_id = s.etablissement_id AND a.eleve_id = s.eleve_id AND a.mois = $2 \
              WHERE s.etablissement_id = $1 AND {scolarise}"
        ))
        .bind(etab)
        .bind(p.debut)
        .bind(p.fin_periode)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let l: Vec<(Uuid, String, i16, i64, i64)> = sqlx::query_as(&format!(
            "SELECT n.id, n.libelle, n.ordre, count(DISTINCT s.eleve_id), count(DISTINCT s.eleve_id) FILTER (WHERE {compte}) \
               FROM ent_eleve_scolarisation s \
               JOIN ent_eleve e ON e.etablissement_id = s.etablissement_id AND e.id = s.eleve_id AND e.fusionne_dans IS NULL \
               JOIN ent_eleve_inscription i ON i.etablissement_id = s.etablissement_id AND i.eleve_id = s.eleve_id AND i.annee_id = $4 AND {} \
               JOIN ent_niveau n ON n.etablissement_id = i.etablissement_id AND n.id = i.niveau_id \
               LEFT JOIN ent_asd_mois_arrete a ON a.etablissement_id = s.etablissement_id AND a.eleve_id = s.eleve_id AND a.mois = $2 \
              WHERE s.etablissement_id = $1 AND {scolarise} GROUP BY n.id, n.libelle, n.ordre",
            inscription_a("$3")
        ))
        .bind(etab)
        .bind(p.debut)
        .bind(p.fin_periode)
        .bind(p.annee)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if depp && pop == 0 {
            return Ok(Vec::new());
        }
        let cellule = |niveau: Option<NiveauSource>, pop: i64, hit: i64| {
            if depp {
                Brute {
                    niveau,
                    numerateur: hit as f64,
                    effectif_base: pop,
                    denominateur: Some(pop as f64),
                    complement: Some(pop - hit),
                }
            } else {
                Brute {
                    niveau,
                    numerateur: hit as f64,
                    effectif_base: hit,
                    denominateur: None,
                    complement: None,
                }
            }
        };
        if !depp {
            // R131-7 : le seuil vaut dès qu'il est atteint, même si l'élève est parti en cours de mois : on part des décomptes arrêtés.
            let (tot,): (i64,) = sqlx::query_as(
                "SELECT count(DISTINCT a.eleve_id) FROM ent_asd_mois_arrete a \
                   JOIN ent_eleve e ON e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id AND e.fusionne_dans IS NULL \
                  WHERE a.etablissement_id = $1 AND a.mois = $2 AND a.non_justifiees >= a.seuil_signalement",
            )
            .bind(etab)
            .bind(p.debut)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            let par_niveau: Vec<(Uuid, String, i16, i64)> = sqlx::query_as(
                "SELECT n.id, n.libelle, n.ordre, count(DISTINCT a.eleve_id) FROM ent_asd_mois_arrete a \
                   JOIN ent_eleve e ON e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id AND e.fusionne_dans IS NULL \
                   JOIN ent_eleve_inscription i ON i.etablissement_id = a.etablissement_id AND i.eleve_id = a.eleve_id AND i.annee_id = $3 \
                        AND i.etat IN ('confirmee','en_cours','terminee') \
                   JOIN ent_niveau n ON n.etablissement_id = i.etablissement_id AND n.id = i.niveau_id \
                  WHERE a.etablissement_id = $1 AND a.mois = $2 AND a.non_justifiees >= a.seuil_signalement \
                  GROUP BY n.id, n.libelle, n.ordre",
            )
            .bind(etab)
            .bind(p.debut)
            .bind(p.annee)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let mut sortie = vec![cellule(None, tot, tot)];
            for (id, libelle, ordre, n) in par_niveau {
                sortie.push(cellule(Some(NiveauSource { id, libelle, ordre }), n, n));
            }
            return Ok(sortie);
        }
        // Taux DEPP : même secret que le compte R131-7 (S1, k = 10) pour le numérateur ET son complément ; une cellule qui ne le respecte pas
        // n'est pas rendue (jamais un zéro), et le total est retenu aussi dès qu'un niveau l'est (il redonnerait le compte par soustraction).
        const K: i64 = 10;
        let sure = |pop: i64, hit: i64| hit >= K && pop - hit >= K;
        let mut sortie = Vec::new();
        let mut retenu = !sure(pop, hit);
        for (id, libelle, ordre, pop, hit) in l {
            if sure(pop, hit) {
                sortie.push(cellule(Some(NiveauSource { id, libelle, ordre }), pop, hit));
            } else {
                retenu = true;
            }
        }
        if !retenu {
            sortie.insert(0, cellule(None, pop, hit));
        }
        Ok(sortie)
    }
}
