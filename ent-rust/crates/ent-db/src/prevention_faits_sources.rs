//! Fiche 52, N2 : rappel des incidents et des situations qui peuvent être des faits graves, et création d'un fait depuis
//! l'un d'eux. Aucun nom d'élève ne sort : date, nature et numéro seulement ; le résumé reste écrit par une personne.

use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::NaiveDate;
use domain_eleve::DomainError;
use uuid::Uuid;

use crate::internat_nuit::{conflit, db, refus};

/// Familles de fait proposées par défaut.
const CODES_PAR_DEFAUT: [&str; 7] = [
    "violence_physique_personnel",
    "violence_physique_eleve",
    "violence_verbale_personnel",
    "acte_grave",
    "harcelement",
    "arme",
    "intrusion",
];

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct SourceFaitGrave {
    /// `incident` | `situation`.
    pub source_type: String,
    pub source_id: Uuid,
    pub date_faits: NaiveDate,
    pub libelle: String,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct TypeIncidentAVerifier {
    pub id: Uuid,
    pub libelle: String,
    pub a_verifier: bool,
}

impl PgEnt {
    /// Incidents (types à vérifier) et situations de harcèlement des 90 derniers jours sans fait grave noté.
    pub async fn prev_faits_sources(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<SourceFaitGrave>, EntDbError> {
        self.prev_exiger_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as(
            "SELECT * FROM (
                SELECT 'incident'::text AS source_type, i.id AS source_id, ent_aujourdhui_etab($1, i.survenu_le) AS date_faits,
                       string_agg(c.libelle, ', ' ORDER BY c.libelle) AS libelle
                  FROM ent_dis_incident i
                  JOIN ent_dis_incident_categorie ic ON ic.etablissement_id = i.etablissement_id AND ic.incident_id = i.id
                  JOIN ent_dis_categorie_fait c ON c.etablissement_id = ic.etablissement_id AND c.id = ic.categorie_id
                 WHERE i.etablissement_id = $1 AND i.etat NOT IN ('classe_sans_suite', 'fusionne')
                   AND COALESCE(c.fait_grave_a_verifier, c.code_scolia = ANY($2))
                 GROUP BY i.id, i.survenu_le
                UNION ALL
                SELECT 'situation', s.id, s.cree_le::date,
                       'Situation ' || s.numero || CASE WHEN s.sensible THEN '' ELSE ' (' || s.nature || ')' END
                  FROM ent_dis_situation s
                 WHERE s.etablissement_id = $1 AND COALESCE(s.issue, '') <> 'non_confirmee'
             ) x
             WHERE x.date_faits >= ent_aujourdhui_etab($1, now()) - 90
               AND NOT EXISTS (SELECT 1 FROM ent_prev_fait_grave f
                                WHERE f.etablissement_id = $1 AND f.source_type = x.source_type AND f.source_id = x.source_id)
             ORDER BY x.date_faits DESC, x.source_id LIMIT 100",
        )
        .bind(etab)
        .bind(&CODES_PAR_DEFAUT[..])
        .fetch_all(&mut *tx)
        .await
        .map_err(db)
    }

    /// Note un fait grave à partir d'un incident ou d'une situation (la date vient de la source).
    pub async fn prev_noter_fait_depuis_source(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        source_type: &str,
        source_id: Uuid,
        categorie: &str,
        resume: &str,
    ) -> Result<(), EntDbError> {
        self.prev_exiger_gestion(etab, acteur, role).await?;
        const CATEGORIES: [&str; 7] = [
            "violence_physique",
            "violence_sexuelle",
            "harcelement",
            "mise_en_danger",
            "deces_suicide",
            "securite_intrusion",
            "autre",
        ];
        let resume = resume.trim();
        if !CATEGORIES.contains(&categorie) || resume.is_empty() || resume.chars().count() > 1000 {
            return Err(refus(
                "choisissez la nature et résumez les faits (1000 caractères au plus)",
            ));
        }
        let sql = match source_type {
            "incident" => "SELECT ent_aujourdhui_etab($1, survenu_le) FROM ent_dis_incident WHERE etablissement_id = $1 AND id = $2",
            "situation" => "SELECT cree_le::date FROM ent_dis_situation WHERE etablissement_id = $1 AND id = $2",
            _ => return Err(refus("source inconnue")),
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let date: NaiveDate = sqlx::query_scalar(sql)
            .bind(etab)
            .bind(source_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or(EntDbError::Domain(DomainError::NotFound))?;
        let id = Uuid::new_v4();
        let n = sqlx::query(
            "INSERT INTO ent_prev_fait_grave (id, etablissement_id, categorie, date_faits, resume, cree_par, source_type, source_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)
             ON CONFLICT (etablissement_id, source_type, source_id) WHERE source_id IS NOT NULL DO NOTHING",
        )
        .bind(id)
        .bind(etab)
        .bind(categorie)
        .bind(date)
        .bind(resume)
        .bind(acteur)
        .bind(source_type)
        .bind(source_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit("un fait grave est déjà noté pour cette source"));
        }
        sqlx::query(
            "INSERT INTO ent_prev_journal (id, etablissement_id, objet_type, objet_id, action, acteur_user_id)
             VALUES ($1,$2,'fait_grave',$3,'note',$4)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn prev_types_incident(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<TypeIncidentAVerifier>, EntDbError> {
        self.prev_exiger_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as(
            "SELECT id, libelle, COALESCE(fait_grave_a_verifier, code_scolia = ANY($2)) AS a_verifier
               FROM ent_dis_categorie_fait WHERE etablissement_id = $1 AND actif ORDER BY ordre, libelle, id",
        )
        .bind(etab)
        .bind(&CODES_PAR_DEFAUT[..])
        .fetch_all(&mut *tx)
        .await
        .map_err(db)
    }

    pub async fn prev_type_incident_regler(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        type_id: Uuid,
        a_verifier: bool,
    ) -> Result<(), EntDbError> {
        self.prev_exiger_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_dis_categorie_fait SET fait_grave_a_verifier = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(type_id)
            .bind(a_verifier)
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
}
