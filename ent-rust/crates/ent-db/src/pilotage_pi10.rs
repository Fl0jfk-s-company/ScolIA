//! Socle 47 (pilotage), lot PI10 : concordance de l'année de doublon. L'ancien logiciel fournit des AGRÉGATS (« code ; cellule ; valeur ») ;
//! ScolIA les confronte à ses valeurs, lues par la porte unique (une cellule masquée reste sans nombre : l'écart n'est alors pas chiffré).

use crate::internat_nuit::{db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use domain_eleve::pilotage::Diffusion;
use domain_eleve::DomainError;
use ent_auth::Action;
use std::collections::HashMap;
use uuid::Uuid;

/// Lignes au plus dans un collage.
const LIGNES_MAX: usize = 500;

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct LotConcordance {
    pub id: Uuid,
    pub source: String,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    pub importe_le: DateTime<Utc>,
    /// Cellules comparées, cellules identiques, écarts sans cause.
    pub total: i64,
    pub identiques: i64,
    pub a_expliquer: i64,
}

#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct EcartConcordance {
    pub id: Uuid,
    pub indicateur_code: String,
    pub cellule: String,
    pub valeur_source: f64,
    pub valeur_scolia: Option<f64>,
    pub cause: Option<String>,
    pub commentaire: Option<String>,
}

/// Une ligne collée : code d'indicateur, cellule (« Établissement » ou le libellé d'un niveau, d'une division…), valeur.
pub fn lire_lignes(texte: &str) -> Result<Vec<(String, String, f64)>, &'static str> {
    let mut sortie = Vec::new();
    for (n, ligne) in texte.lines().enumerate() {
        let ligne = ligne.trim().trim_start_matches('\u{feff}');
        if ligne.is_empty() || (n == 0 && ligne.to_lowercase().starts_with("indicateur")) {
            continue;
        }
        let champs: Vec<&str> = ligne.split(';').map(|c| c.trim().trim_matches('"')).collect();
        let [code, cellule, valeur] = champs[..] else {
            return Err("une ligne n'a pas ses trois colonnes : indicateur ; cellule ; valeur");
        };
        let nombre = valeur.replace([' ', '\u{a0}', '%'], "").replace(',', ".").parse::<f64>().ok().filter(|x| x.is_finite());
        let Some(v) = nombre else {
            return Err("une valeur n'est pas un nombre");
        };
        if code.is_empty() || code.len() > 80 || cellule.is_empty() || cellule.chars().count() > 120 {
            return Err("un indicateur ou une cellule est vide ou trop long");
        }
        sortie.push((code.to_string(), cellule.to_string(), v));
    }
    if sortie.is_empty() {
        return Err("aucune ligne à comparer");
    }
    if sortie.len() > LIGNES_MAX {
        return Err("500 lignes au plus par import");
    }
    Ok(sortie)
}

impl PgEnt {
    async fn pi10_exiger(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<(), EntDbError> {
        if self.a_action_etablissement(etab, acteur, role, Action::PilotageConcordance).await? {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Reprend les chiffres de l'an dernier de l'ancien logiciel pour une période : mêmes colonnes que la concordance, une
    /// nouvelle reprise remplace la précédente cellule par cellule. Un effectif non nul sous le seuil de l'indicateur
    /// (celui du catalogue, ou relevé par l'établissement) est refusé.
    pub async fn pilotage_externe_importer(&self, etab: Uuid, acteur: Uuid, role: &str, source: &str, periode: Uuid, texte: &str) -> Result<usize, EntDbError> {
        self.pi10_exiger(etab, acteur, role).await?;
        if !matches!(source, "charlemagne" | "siecle_bee" | "autre") {
            return Err(refus("source inconnue"));
        }
        let lignes = lire_lignes(texte).map_err(refus)?;
        let catalogue = self.pilotage_catalogue(etab, acteur, role).await?;
        for (code, _, valeur) in &lignes {
            let Some(i) = catalogue.iter().find(|i| i.code == *code) else {
                return Err(refus("un indicateur n'est pas au catalogue"));
            };
            if *valeur < 0.0 || (i.unite == "effectif" && *valeur > 0.0 && *valeur < i.k as f64) {
                return Err(refus("une valeur est négative, ou un effectif est sous le seuil de diffusion de l'indicateur : il ne se reprend pas"));
            }
        }
        // Une cellule mal écrite (« 6e » pour « Sixième ») ne serait jamais rapprochée : on la refuse au lieu de l'avaler.
        let mut connues: HashMap<&str, Vec<String>> = HashMap::new();
        for (code, cellule, _) in &lignes {
            if !connues.contains_key(code.as_str()) {
                let valeurs = self.pilotage_valeur(etab, acteur, role, code, periode).await?;
                let ids: Vec<Uuid> = valeurs.iter().filter_map(|v| v.modalite_1).collect();
                let mut noms: Vec<String> = self.pilotage_modalites_libelles(etab, acteur, role, &ids).await?.into_iter().map(|(_, n)| n.to_lowercase()).collect();
                if !valeurs.is_empty() {
                    noms.push("établissement".into());
                }
                connues.insert(code, noms);
            }
            // Rien n'est encore calculé pour la période : on ne peut pas juger, la reprise est acceptée.
            let noms = &connues[code.as_str()];
            if !noms.is_empty() && !noms.contains(&cellule.to_lowercase()) {
                return Err(refus("une cellule n'est pas reconnue : écrivez « Établissement » ou un libellé tel qu'il est affiché (par exemple « Sixième »)"));
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let existe: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pil_periode WHERE etablissement_id = $1 AND id = $2)")
            .bind(etab).bind(periode).fetch_one(&mut *tx).await.map_err(db)?;
        if !existe {
            return Err(introuvable());
        }
        for (code, cellule, valeur) in &lignes {
            sqlx::query(
                "INSERT INTO pil_valeur_externe (id, etablissement_id, indicateur_code, periode_id, cellule, valeur, source, importe_par_user_id) \
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8) \
                 ON CONFLICT (etablissement_id, indicateur_code, periode_id, lower(cellule)) \
                 DO UPDATE SET valeur = EXCLUDED.valeur, source = EXCLUDED.source, importe_le = now(), importe_par_user_id = EXCLUDED.importe_par_user_id",
            )
            .bind(Uuid::new_v4()).bind(etab).bind(code).bind(periode).bind(cellule).bind(valeur).bind(source).bind(acteur)
            .execute(&mut *tx).await.map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(lignes.len())
    }

    /// Retire les chiffres repris d'un indicateur pour une période (saisie fautive) ; rend le nombre retiré.
    pub async fn pilotage_externe_retirer(&self, etab: Uuid, acteur: Uuid, role: &str, code: &str, periode: Uuid) -> Result<u64, EntDbError> {
        self.pi10_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("DELETE FROM pil_valeur_externe WHERE etablissement_id = $1 AND indicateur_code = $2 AND periode_id = $3")
            .bind(etab).bind(code).bind(periode).execute(&mut *tx).await.map_err(db)?.rows_affected();
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    pub async fn pilotage_concordance_importer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        source: &str,
        periode: Uuid,
        texte: &str,
    ) -> Result<Uuid, EntDbError> {
        self.pi10_exiger(etab, acteur, role).await?;
        if !matches!(source, "charlemagne" | "siecle_bee" | "autre") {
            return Err(refus("source inconnue"));
        }
        let lignes = lire_lignes(texte).map_err(refus)?;
        // Les valeurs ScolIA d'un indicateur, par nom de cellule en minuscules.
        let mut scolia: HashMap<String, HashMap<String, Option<f64>>> = HashMap::new();
        for (code, _, _) in &lignes {
            if scolia.contains_key(code) {
                continue;
            }
            let valeurs = self.pilotage_valeur(etab, acteur, role, code, periode).await?;
            let ids: Vec<Uuid> = valeurs.iter().filter_map(|v| v.modalite_1).collect();
            let noms: HashMap<Uuid, String> = self.pilotage_modalites_libelles(etab, acteur, role, &ids).await?.into_iter().collect();
            let cellules = valeurs
                .iter()
                .filter(|v| v.modalite_2.is_none())
                .map(|v| {
                    let nom = v.modalite_1.and_then(|m| noms.get(&m).cloned()).unwrap_or_else(|| "Établissement".into());
                    let n = v
                        .taux
                        .as_ref()
                        .map(|t| t.dixiemes as f64 / 10.0)
                        .or(v.numerateur)
                        .filter(|_| v.diffusion == Diffusion::Publiable);
                    (nom.to_lowercase(), n)
                })
                .collect();
            scolia.insert(code.clone(), cellules);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lot = Uuid::new_v4();
        let n = sqlx::query(
            "INSERT INTO pil_concordance_lot (id, etablissement_id, source, periode_id, importe_par_user_id) \
             SELECT $1, $2, $3, p.id, $5 FROM pil_periode p WHERE p.etablissement_id = $2 AND p.id = $4",
        )
        .bind(lot)
        .bind(etab)
        .bind(source)
        .bind(periode)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        for (ordre, (code, cellule, valeur)) in lignes.iter().enumerate() {
            let notre = scolia.get(code).and_then(|c| c.get(&cellule.to_lowercase()).copied()).flatten();
            sqlx::query(
                "INSERT INTO pil_concordance_ecart (id, etablissement_id, lot_id, ordre, indicateur_code, cellule, valeur_source, valeur_scolia) \
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(lot)
            .bind(ordre as i32)
            .bind(code)
            .bind(cellule)
            .bind(valeur)
            .bind(notre)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(lot)
    }

    pub async fn pilotage_concordance_lots(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<Vec<LotConcordance>, EntDbError> {
        self.pi10_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as(
            "SELECT l.id, l.source, p.debut, p.fin, l.importe_le, count(e.id) AS total, \
                    count(e.id) FILTER (WHERE abs(e.valeur_scolia - e.valeur_source) < 0.05) AS identiques, \
                    count(e.id) FILTER (WHERE e.cause IS NULL AND (e.valeur_scolia IS NULL OR abs(e.valeur_scolia - e.valeur_source) >= 0.05)) AS a_expliquer \
               FROM pil_concordance_lot l \
               JOIN pil_periode p ON p.etablissement_id = l.etablissement_id AND p.id = l.periode_id \
               LEFT JOIN pil_concordance_ecart e ON e.etablissement_id = l.etablissement_id AND e.lot_id = l.id \
              WHERE l.etablissement_id = $1 GROUP BY l.id, p.debut, p.fin ORDER BY l.importe_le DESC LIMIT 100",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)
    }

    pub async fn pilotage_concordance_ecarts(&self, etab: Uuid, acteur: Uuid, role: &str, lot: Uuid) -> Result<Vec<EcartConcordance>, EntDbError> {
        self.pi10_exiger(etab, acteur, role).await?;
        let visibles = self.pilotage_catalogue(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<EcartConcordance> = sqlx::query_as(
            "SELECT id, indicateur_code, cellule, valeur_source, valeur_scolia, cause, commentaire FROM pil_concordance_ecart \
              WHERE etablissement_id = $1 AND lot_id = $2 ORDER BY ordre",
        )
        .bind(etab)
        .bind(lot)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.into_iter().filter(|e| visibles.iter().any(|i| i.code == e.indicateur_code)).collect())
    }

    pub async fn pilotage_concordance_expliquer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        cause: &str,
        commentaire: Option<&str>,
    ) -> Result<(), EntDbError> {
        self.pi10_exiger(etab, acteur, role).await?;
        if !matches!(cause, "definition" | "saisie_manquante" | "erreur_scolia" | "erreur_source" | "autre") {
            return Err(refus("cause inconnue"));
        }
        let commentaire = commentaire.map(str::trim).filter(|c| !c.is_empty());
        if commentaire.is_some_and(|c| c.chars().count() > 500) {
            return Err(refus("commentaire de 500 caractères au plus"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE pil_concordance_ecart SET cause = $3, commentaire = $4, modifie_le = now() WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(cause)
        .bind(commentaire)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn lit_un_collage_et_refuse_le_reste() {
        let l = super::lire_lignes("indicateur;cellule;valeur\neffectifs.au_jour;Établissement;1 204\n\nassiduite.taux_absence;6e;7,5 %\n").unwrap();
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].2, 1204.0);
        assert_eq!(l[1].2, 7.5);
        assert!(super::lire_lignes("a;b").is_err());
        assert!(super::lire_lignes("a;b;douze").is_err());
        assert!(super::lire_lignes("  \n").is_err());
    }
}
