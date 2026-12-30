//! Socle 20 : **port « aménagements utiles »** du socle 35 (`20_CAHIER_DE_TEXTES.md` §13.1). Un seul point de lecture :
//! `cdt_amenagements_utiles`.
//!
//! Le cahier ne connaît que des **faits utiles** d'un catalogue fermé (délai majoré en %, version allégée, police agrandie,
//! document audio, lecture de consigne, usage de l'ordinateur, « ne pas copier au tableau ») : jamais un diagnostic, jamais un
//! intitulé de plan (PAP, PPS), jamais un motif. Ce qui sort d'ici est un code et, pour le délai majoré, un pourcentage.

use std::collections::HashMap;

use chrono::NaiveDate;
use sqlx::FromRow;
use uuid::Uuid;

use crate::ref_commun::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Un fait d'aménagement utile, applicable à une date.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AmenagementUtile {
    pub code: String,
    /// Pourcentage de temps en plus (`temps_majore` seulement).
    pub valeur_pct: Option<i16>,
}

impl AmenagementUtile {
    /// Libellé neutre d'une pastille : un fait, jamais un diagnostic.
    pub fn pastille(&self) -> String {
        match self.code.as_str() {
            "temps_majore" => match self.valeur_pct {
                Some(p) => format!("Temps majoré (+{p} %)"),
                None => "Temps majoré".to_string(),
            },
            "version_allegee" => "Version allégée".to_string(),
            "police_agrandie" => "Police agrandie".to_string(),
            "document_audio" => "Document audio".to_string(),
            "lecture_consigne" => "Lecture de la consigne".to_string(),
            "ordinateur" => "Ordinateur autorisé".to_string(),
            "pas_de_copie_tableau" => "Ne pas copier au tableau".to_string(),
            _ => "Aménagement".to_string(),
        }
    }
}

#[derive(Debug, FromRow)]
struct Ligne {
    eleve_id: Uuid,
    code: String,
    valeur_pct: Option<i16>,
}

impl PgEnt {
    /// Faits d'aménagement utiles de ces élèves **à la date donnée** (une requête, jamais une par élève). Port du socle 35
    /// (`ent_amenagement`).
    pub(crate) async fn cdt_amenagements_utiles(
        &self,
        etab: Uuid,
        eleves: &[Uuid],
        jour: NaiveDate,
    ) -> Result<HashMap<Uuid, Vec<AmenagementUtile>>, EntDbError> {
        if eleves.is_empty() {
            return Ok(HashMap::new());
        }
        // Les aménagements réels (socles 2 et 35, `ent_amenagement`, portée cours) sont traduits vers les faits utiles
        // du cahier ; le tiers-temps vaut un tiers. La table de simulation reste lue (jeux d'essai). Un seul fait par
        // code, le plus favorable.
        let lignes: Vec<Ligne> = sqlx::query_as(
            "SELECT eleve_id, code, max(valeur_pct) AS valeur_pct FROM (
                SELECT a.eleve_id,
                       CASE a.code WHEN 'tiers_temps' THEN 'temps_majore'
                                   WHEN 'police_adaptee' THEN 'police_agrandie'
                                   WHEN 'agrandissement_sujets' THEN 'police_agrandie'
                                   WHEN 'ordinateur' THEN 'ordinateur'
                                   WHEN 'lecteur' THEN 'lecture_consigne'
                                   WHEN 'consignes_reformulees' THEN 'lecture_consigne'
                                   WHEN 'polycopies_fournis' THEN 'pas_de_copie_tableau' END AS code,
                       CASE a.code WHEN 'tiers_temps' THEN 33::smallint END AS valeur_pct
                  FROM ent_amenagement a
                 WHERE a.etablissement_id = $1 AND a.eleve_id = ANY($2) AND a.actif AND a.retire_at IS NULL
                   AND a.portee IN ('cours', 'les_deux')
                   AND a.date_debut <= $3 AND (a.date_fin IS NULL OR a.date_fin >= $3)
                UNION ALL
                SELECT eleve_id, code, valeur_pct FROM ent_cdt_amenagement_simule
                 WHERE etablissement_id = $1 AND eleve_id = ANY($2) AND du <= $3 AND (au IS NULL OR au >= $3)
             ) x
             WHERE code IS NOT NULL
             GROUP BY eleve_id, code
             ORDER BY eleve_id, code",
        )
        .bind(etab)
        .bind(eleves)
        .bind(jour)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await?)
        .await
        .map_err(db)?;
        let mut sortie: HashMap<Uuid, Vec<AmenagementUtile>> = HashMap::new();
        for l in lignes {
            sortie
                .entry(l.eleve_id)
                .or_default()
                .push(AmenagementUtile {
                    code: l.code,
                    valeur_pct: l.valeur_pct,
                });
        }
        Ok(sortie)
    }
}
