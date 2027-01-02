//! Socle 50 (premier degré), lot E50-4 — export ONDE : effectifs, admissions, radiations d'une école.
//! Droit : `exports.officiels`. Le fichier est rendu à la demande et **jamais conservé** ; le journal garde qui, quand,
//! quelle nature, quelle période, combien de lignes et d'anomalies (aucune identité).
//! Format : tableur versionné (`scolia-onde-1`), en attendant la spécification d'import ONDE réservée aux éditeurs [H].

use chrono::NaiveDate;
use domain_eleve::{
    controler_export_onde, cycle_niveau, rendre_csv_onde_ecole, LigneOndeEcole, VERSION_FORMAT_ONDE,
};
use ent_auth::Action;
use serde::Serialize;
use sqlx::Row;
use uuid::Uuid;

use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::TenantTx;

fn invalide(msg: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Invalide, msg)
}
fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Domain(crate::pg_err::map_sqlx("ecole_e4", e))
}

#[derive(Debug, Clone, Serialize)]
pub struct AnomalieExportOnde {
    pub ligne: usize,
    pub code: &'static str,
}

/// Ligne du journal des exports ONDE d'une école (le fichier lui-même n'est jamais conservé).
#[derive(Debug, Clone, Serialize)]
pub struct ExportOndeTrace {
    pub nature: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub nb_lignes: i32,
    pub nb_anomalies: i32,
    pub par_nom: Option<String>,
    pub cree_le: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExportOnde {
    pub version: &'static str,
    pub nature: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub nb_lignes: usize,
    pub anomalies: Vec<AnomalieExportOnde>,
    pub csv: String,
    /// Effectifs par niveau des lignes exportées (`?` : niveau non saisi).
    pub effectifs_niveaux: Vec<(String, usize)>,
}

#[derive(Debug, Clone, Serialize)]
pub struct NiveauEleve {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub niveau_id: Option<Uuid>,
}

/// Sélection des affectations en école selon la nature : `$1` établissement, `$2` site, `$3` du, `$4` au.
pub(crate) const SELECT_EFFECTIFS: &str = "
    SELECT DISTINCT ON (a.eleve_id) a.eleve_id, a.classe_id FROM public.ent_affectation a
      JOIN public.ent_classe c ON c.etablissement_id = a.etablissement_id AND c.id = a.classe_id
     WHERE a.etablissement_id = $1 AND c.site_id = $2 AND a.date_debut <= $4
       AND (a.date_fin IS NULL OR a.date_fin >= $4)
     ORDER BY a.eleve_id, a.date_debut DESC";
/// Première affectation au site dans la période, sans affectation antérieure au même site.
const SELECT_ADMISSIONS: &str = "
    SELECT DISTINCT ON (a.eleve_id) a.eleve_id, a.classe_id FROM public.ent_affectation a
      JOIN public.ent_classe c ON c.etablissement_id = a.etablissement_id AND c.id = a.classe_id
     WHERE a.etablissement_id = $1 AND c.site_id = $2 AND a.date_debut BETWEEN $3 AND $4
       AND NOT EXISTS (SELECT 1 FROM public.ent_affectation p
                         JOIN public.ent_classe pc ON pc.etablissement_id = p.etablissement_id AND pc.id = p.classe_id
                        WHERE p.etablissement_id = a.etablissement_id AND p.eleve_id = a.eleve_id
                          AND pc.site_id = c.site_id AND p.date_debut < a.date_debut)
     ORDER BY a.eleve_id, a.date_debut";
/// Dernière affectation au site, terminée dans la période, sans affectation au site qui se poursuive après.
const SELECT_RADIATIONS: &str = "
    SELECT DISTINCT ON (a.eleve_id) a.eleve_id, a.classe_id FROM public.ent_affectation a
      JOIN public.ent_classe c ON c.etablissement_id = a.etablissement_id AND c.id = a.classe_id
     WHERE a.etablissement_id = $1 AND c.site_id = $2 AND a.date_fin BETWEEN $3 AND $4
       AND NOT EXISTS (SELECT 1 FROM public.ent_affectation p
                         JOIN public.ent_classe pc ON pc.etablissement_id = p.etablissement_id AND pc.id = p.classe_id
                        WHERE p.etablissement_id = a.etablissement_id AND p.eleve_id = a.eleve_id
                          AND pc.site_id = c.site_id AND (p.date_fin IS NULL OR p.date_fin > $4))
     ORDER BY a.eleve_id, a.date_fin DESC";

impl PgEnt {
    /// Cent derniers exports ONDE de l'école : qui, quand, quoi, combien de lignes.
    pub async fn ecole_onde_journal_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        site_id: Uuid,
    ) -> Result<Vec<ExportOndeTrace>, EntDbError> {
        if !Self::peut_etablissement(role, Action::ExportsOfficiels) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id).await.map_err(db)?;
        let rows = sqlx::query(
            "SELECT x.nature, x.du, x.au, x.nb_lignes, x.nb_anomalies, x.cree_le, u.display_name AS par_nom
               FROM public.ent_ecole_onde_export x
               LEFT JOIN public.ent_user u ON u.id = x.par_user_id
              WHERE x.etablissement_id = $1 AND x.site_id = $2
              ORDER BY x.cree_le DESC, x.id LIMIT 100",
        )
        .bind(etablissement_id)
        .bind(site_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(rows
            .iter()
            .map(|r| ExportOndeTrace {
                nature: r.get("nature"),
                du: r.get("du"),
                au: r.get("au"),
                nb_lignes: r.get("nb_lignes"),
                nb_anomalies: r.get("nb_anomalies"),
                par_nom: r.get("par_nom"),
                cree_le: r.get("cree_le"),
            })
            .collect())
    }

    /// Produit l'export ONDE d'une école et le consigne au journal.
    pub async fn ecole_onde_exporter_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        user_id: Uuid,
        site_id: Uuid,
        nature: &str,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<ExportOnde, EntDbError> {
        if !Self::peut_etablissement(role, Action::ExportsOfficiels) {
            return Err(EntDbError::Forbidden);
        }
        let selection = match nature {
            "effectifs" => SELECT_EFFECTIFS,
            "admissions" => SELECT_ADMISSIONS,
            "radiations" => SELECT_RADIATIONS,
            _ => return Err(invalide("nature : effectifs, admissions ou radiations")),
        };
        if au < du {
            return Err(invalide("la fin précède le début"));
        }
        if (au - du).num_days() > 366 {
            return Err(invalide("période d'un an au plus"));
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id).await.map_err(db)?;
        let ecole: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM public.ent_ecole_profil WHERE etablissement_id = $1 AND site_id = $2",
        )
        .bind(etablissement_id)
        .bind(site_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if ecole.is_none() {
            return Err(invalide("ce site n'est pas une école"));
        }
        let sql = format!(
            "WITH sel AS ({selection})
             SELECT e.nom, e.prenom, e.ine, c.libelle AS classe,
                    (SELECT array_agg(n.code ORDER BY n.ordre, n.code)
                       FROM public.ent_ecole_classe_niveau cn
                       JOIN public.ent_niveau n ON n.etablissement_id = cn.etablissement_id AND n.id = cn.niveau_id
                      WHERE cn.etablissement_id = c.etablissement_id AND cn.classe_id = c.id) AS niveaux,
                    i.date_naissance, i.sexe,
                    (SELECT n.code FROM public.ent_ecole_eleve_niveau en
                       JOIN public.ent_niveau n ON n.etablissement_id = en.etablissement_id AND n.id = en.niveau_id
                      WHERE en.etablissement_id = $1 AND en.annee_id = c.annee_id AND en.eleve_id = sel.eleve_id) AS saisi,
                    (SELECT COALESCE(
                              (SELECT n.code FROM public.ent_ecole_eleve_niveau en
                                 JOIN public.ent_niveau n ON n.etablissement_id = en.etablissement_id AND n.id = en.niveau_id
                                WHERE en.etablissement_id = $1 AND en.annee_id = pc.annee_id AND en.eleve_id = sel.eleve_id),
                              (SELECT min(n.code) FROM public.ent_ecole_classe_niveau cn
                                 JOIN public.ent_niveau n ON n.etablissement_id = cn.etablissement_id AND n.id = cn.niveau_id
                                WHERE cn.etablissement_id = $1 AND cn.classe_id = pc.id HAVING count(*) = 1))
                       FROM public.ent_affectation p
                       JOIN public.ent_classe pc ON pc.etablissement_id = p.etablissement_id AND pc.id = p.classe_id
                       JOIN public.ent_annee_scolaire pa ON pa.etablissement_id = pc.etablissement_id AND pa.id = pc.annee_id
                       JOIN public.ent_annee_scolaire ca ON ca.etablissement_id = c.etablissement_id AND ca.id = c.annee_id
                      WHERE p.etablissement_id = $1 AND p.eleve_id = sel.eleve_id AND pa.date_debut < ca.date_debut
                      ORDER BY pa.date_debut DESC, p.date_debut DESC LIMIT 1) AS precedent
               FROM sel
               JOIN public.ent_eleve e ON e.etablissement_id = $1 AND e.id = sel.eleve_id
               JOIN public.ent_classe c ON c.etablissement_id = $1 AND c.id = sel.classe_id
               LEFT JOIN LATERAL (SELECT date_naissance, sexe FROM public.ent_eleve_identite x
                                   WHERE x.etablissement_id = e.etablissement_id AND x.eleve_id = e.id
                                     AND x.remplacee_par IS NULL AND x.effet_du <= $4
                                   ORDER BY x.effet_du DESC, x.enregistre_le DESC LIMIT 1) i ON true
              ORDER BY c.libelle, e.nom, e.prenom, e.id"
        );
        let rows = sqlx::query(&sql)
            .bind(etablissement_id)
            .bind(site_id)
            .bind(du)
            .bind(au)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let lignes: Vec<LigneOndeEcole> = rows
            .iter()
            .map(|r| {
                let niveaux: Vec<String> = r.get::<Option<Vec<String>>, _>("niveaux").unwrap_or_default();
                let niveau_eleve = r
                    .get::<Option<String>, _>("saisi")
                    .or_else(|| (niveaux.len() == 1).then(|| niveaux[0].clone()));
                let cycle = match &niveau_eleve {
                    Some(n) => cycle_niveau(n),
                    None => niveaux.iter().filter_map(|n| cycle_niveau(n)).max(),
                };
                LigneOndeEcole {
                    ine: r.get("ine"),
                    nom: r.get("nom"),
                    prenom: r.get("prenom"),
                    date_naissance: r.get::<Option<NaiveDate>, _>("date_naissance").map(|d| d.to_string()),
                    sexe: r.get::<Option<String>, _>("sexe").filter(|s| !s.trim().is_empty()),
                    classe: r.get("classe"),
                    niveaux,
                    cycle,
                    niveau_eleve,
                    niveau_precedent: r.get("precedent"),
                }
            })
            .collect();
        let anomalies = controler_export_onde(&lignes);
        let mut par_niveau = std::collections::BTreeMap::<String, usize>::new();
        for l in &lignes {
            *par_niveau.entry(l.niveau_eleve.clone().unwrap_or_else(|| "?".into())).or_default() += 1;
        }
        sqlx::query(
            "INSERT INTO public.ent_ecole_onde_export
                 (id, etablissement_id, site_id, nature, du, au, nb_lignes, nb_anomalies, par_user_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(Uuid::new_v4())
        .bind(etablissement_id)
        .bind(site_id)
        .bind(nature)
        .bind(du)
        .bind(au)
        .bind(lignes.len() as i32)
        .bind(anomalies.len() as i32)
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(ExportOnde {
            version: VERSION_FORMAT_ONDE,
            nature: nature.to_string(),
            du,
            au,
            nb_lignes: lignes.len(),
            csv: rendre_csv_onde_ecole(&lignes),
            anomalies: anomalies.iter().map(|a| AnomalieExportOnde { ligne: a.ligne, code: a.code }).collect(),
            effectifs_niveaux: par_niveau.into_iter().collect(),
        })
    }

    /// Les élèves présents dans la classe ce jour avec le niveau saisi pour l'année de la classe.
    pub async fn ecole_niveaux_eleves_lire_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        user_id: Uuid,
        classe_id: Uuid,
    ) -> Result<Vec<NiveauEleve>, EntDbError> {
        if !Self::porte_classe_ouverte(role, Action::ReferentielGerer) {
            return Err(EntDbError::Forbidden);
        }
        let jour = domain_eleve::horloge::jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etablissement_id).await.map_err(db)?;
        Self::acces_classe(&mut tx, etablissement_id, role, user_id, classe_id, jour, Action::ReferentielGerer).await?;
        let rows: Vec<(Uuid, String, String, Option<Uuid>)> = sqlx::query_as(
            "SELECT DISTINCT e.id, e.nom, e.prenom, en.niveau_id
               FROM public.ent_affectation a
               JOIN public.ent_classe c ON c.etablissement_id = a.etablissement_id AND c.id = a.classe_id
               JOIN public.ent_eleve e ON e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id
               LEFT JOIN public.ent_ecole_eleve_niveau en
                      ON en.etablissement_id = a.etablissement_id AND en.annee_id = c.annee_id AND en.eleve_id = e.id
              WHERE a.etablissement_id = $1 AND a.classe_id = $2
                AND (a.date_fin IS NULL OR a.date_fin >= $3)
              ORDER BY e.nom, e.prenom, e.id",
        )
        .bind(etablissement_id)
        .bind(classe_id)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|(eleve_id, nom, prenom, niveau_id)| NiveauEleve { eleve_id, nom, prenom, niveau_id })
            .collect())
    }

    /// Saisit le niveau d'élèves de la classe ; le niveau doit être l'un de ceux de la classe.
    pub async fn ecole_niveaux_eleves_poser_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        user_id: Uuid,
        classe_id: Uuid,
        niveaux: &[(Uuid, Uuid)],
    ) -> Result<(), EntDbError> {
        if !Self::porte_classe_ouverte(role, Action::ReferentielGerer) {
            return Err(EntDbError::Forbidden);
        }
        let jour = domain_eleve::horloge::jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etablissement_id).await.map_err(db)?;
        Self::acces_classe(&mut tx, etablissement_id, role, user_id, classe_id, jour, Action::ReferentielGerer).await?;
        for (eleve_id, niveau_id) in niveaux {
            let annee: Option<Uuid> = sqlx::query_scalar(
                "SELECT c.annee_id FROM public.ent_classe c
                   JOIN public.ent_ecole_classe_niveau cn
                     ON cn.etablissement_id = c.etablissement_id AND cn.classe_id = c.id AND cn.niveau_id = $4
                  WHERE c.etablissement_id = $1 AND c.id = $2
                    AND EXISTS (SELECT 1 FROM public.ent_affectation a WHERE a.etablissement_id = c.etablissement_id
                                   AND a.classe_id = c.id AND a.eleve_id = $3)",
            )
            .bind(etablissement_id)
            .bind(classe_id)
            .bind(eleve_id)
            .bind(niveau_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            let annee = annee.ok_or(invalide("élève hors de la classe ou niveau non suivi par la classe"))?;
            sqlx::query(
                "INSERT INTO public.ent_ecole_eleve_niveau (etablissement_id, annee_id, eleve_id, niveau_id, pose_par)
                 VALUES ($1, $2, $3, $4, $5)
                 ON CONFLICT (etablissement_id, annee_id, eleve_id) DO UPDATE SET
                     niveau_id = EXCLUDED.niveau_id, pose_par = EXCLUDED.pose_par, modifie_le = now()",
            )
            .bind(etablissement_id)
            .bind(annee)
            .bind(eleve_id)
            .bind(niveau_id)
            .bind(user_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}
