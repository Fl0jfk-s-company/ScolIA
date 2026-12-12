//! Personnels, lot P9 — exports CSV (`06_PERSONNELS.md` PRS-113). Pas de migration.
//!
//! Trois fichiers : la **liste des personnels** (droit `personnels.gerer`), les **services** (un par ligne, avec leur
//! titulaire) et la **répartition** (une intervention par ligne, par agent) (droit `services.gerer`). Exports
//! réservés aux administratifs (D-022) et **tracés** : journal et événement `personnel.export_realise` (nature et
//! nombre de lignes, jamais le contenu).
//!
//! Minimisation : ni courriel, ni téléphone, ni date de naissance, ni motif. Une identité restreinte ou un personnel
//! mineur sort sous la mention « Identité restreinte » (l'identifiant d'agent reste, pour rapprocher). UTF-8 avec
//! BOM, CRLF ; une cellule qui commence par `=`, `+`, `-`, `@` est neutralisée (injection de formule).
//! Plafond : 20 000 lignes (au-delà, refus : filtrer).
//!
//! Hors lot (documenté) : import CSV de reprise (PRS-112) et imports nationaux (STS-web, AAF, GAR), qui demandent le
//! cadre d'import du socle 9 ; export du « jeu complet » pour un tiers.

use chrono::NaiveDate;
use ent_auth::Action;
use ent_events::types;
use serde_json::json;
use uuid::Uuid;

use crate::dossier_personnes::aujourdhui_tx;
use crate::droits_remise::csv_cellule;
use crate::personnels::{db, invalide, journal_tx};
use crate::personnels_services::publier_service_tx;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

const PLAFOND: usize = 20_000;
const IDENTITE_RESTREINTE: &str = "Identité restreinte";

/// Un fichier prêt à être servi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportCsv {
    /// Nom de fichier proposé (sans chemin).
    pub nom: String,
    pub contenu: Vec<u8>,
    pub lignes: i64,
}

fn texte<T: ToString>(v: &Option<T>) -> String {
    v.as_ref().map(ToString::to_string).unwrap_or_default()
}

fn date(v: Option<NaiveDate>) -> String {
    v.map(|d| d.to_string()).unwrap_or_default()
}

fn heures(v: Option<f64>) -> String {
    v.map(|h| format!("{h:.2}")).unwrap_or_default()
}

fn assembler(entetes: &[&str], lignes: &[Vec<String>]) -> Vec<u8> {
    let mut out = String::from("\u{feff}");
    out.push_str(&entetes.join(","));
    out.push_str("\r\n");
    for l in lignes {
        let cellules: Vec<String> = l.iter().map(|c| csv_cellule(c)).collect();
        out.push_str(&cellules.join(","));
        out.push_str("\r\n");
    }
    out.into_bytes()
}

#[derive(sqlx::FromRow)]
struct LigneAgent {
    agent_id: Uuid,
    civilite: Option<String>,
    nom: String,
    prenom: Option<String>,
    masquer: bool,
    fonction_code: Option<String>,
    fonction_libelle: Option<String>,
    etat: String,
    nature: Option<String>,
    du: Option<NaiveDate>,
    au: Option<NaiveDate>,
}

#[derive(sqlx::FromRow)]
struct LigneService {
    annee: String,
    classe: Option<String>,
    groupe: Option<String>,
    matiere: String,
    modalite: String,
    code: Option<String>,
    etat: String,
    heures_hebdo: Option<f64>,
    du: Option<NaiveDate>,
    au: Option<NaiveDate>,
    agent_id: Option<Uuid>,
    nom: Option<String>,
    prenom: Option<String>,
    masquer: Option<bool>,
    heures_titulaire: Option<f64>,
}

#[derive(sqlx::FromRow)]
struct LigneRepartition {
    agent_id: Uuid,
    nom: String,
    prenom: Option<String>,
    masquer: bool,
    nature: String,
    du: NaiveDate,
    au: Option<NaiveDate>,
    heures_hebdo: Option<f64>,
    annee: String,
    classe: Option<String>,
    groupe: Option<String>,
    matiere: String,
    modalite: String,
    code: Option<String>,
    etat: String,
}

fn identite(masquer: bool, nom: &str, prenom: &Option<String>) -> (String, String) {
    if masquer {
        (IDENTITE_RESTREINTE.to_string(), String::new())
    } else {
        (nom.to_string(), prenom.clone().unwrap_or_default())
    }
}

impl PgEnt {
    /// Trace l'export (journal + événement, sans contenu) dans la transaction donnée.
    async fn tracer_export(
        tx: &mut sqlx::PgConnection,
        etab: Uuid,
        actor: Uuid,
        nature: &str,
        lignes: usize,
    ) -> Result<(), EntDbError> {
        let id = Uuid::new_v4();
        let payload =
            json!({ "export_id": id, "domaine": "personnels", "nature": nature, "lignes": lignes });
        journal_tx(
            tx,
            etab,
            "export_realise",
            "Export des personnels",
            payload.clone(),
            actor,
        )
        .await?;
        publier_service_tx(
            tx,
            etab,
            types::PERSONNEL_EXPORT_REALISE,
            id,
            payload,
            actor,
        )
        .await
    }

    /// PRS-113 — liste des personnels. `etats` : `prevu`, `actif`, `suspendu`, `parti` (défaut : `actif`).
    pub async fn exporter_agents_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        etats: &[String],
    ) -> Result<ExportCsv, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PersonnelsGerer)
            .await?;
        let etats: Vec<String> = if etats.is_empty() {
            vec!["actif".into()]
        } else {
            etats.to_vec()
        };
        if etats
            .iter()
            .any(|e| !matches!(e.as_str(), "prevu" | "actif" | "suspendu" | "parti"))
        {
            return Err(invalide("État d'agent inconnu."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let lignes: Vec<LigneAgent> = sqlx::query_as(
            "SELECT * FROM (
               SELECT a.id AS agent_id, p.civilite, p.nom, p.prenom,
                      (a.identite_restreinte OR a.personnel_mineur) AS masquer,
                      f.code AS fonction_code, f.libelle AS fonction_libelle,
                      ent_agent_etat(a.etablissement_id, a.id, $2) AS etat,
                      e.nature, e.du, e.au
                 FROM ent_agent a
                 JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
                 LEFT JOIN LATERAL (
                      SELECT fo.code, fo.libelle FROM ent_agent_fonction af JOIN ent_fonction fo ON fo.id = af.fonction_id
                       WHERE af.etablissement_id = a.etablissement_id AND af.agent_id = a.id
                         AND af.principale AND af.annule_le IS NULL
                         AND af.du <= $2 AND (af.au IS NULL OR af.au >= $2)
                       LIMIT 1) f ON true
                 LEFT JOIN LATERAL (
                      SELECT en.nature, en.du, en.au FROM ent_agent_engagement en
                       WHERE en.etablissement_id = a.etablissement_id AND en.agent_id = a.id AND en.annule_le IS NULL
                       ORDER BY en.du DESC, en.id LIMIT 1) e ON true
                WHERE a.etablissement_id = $1 AND a.fusionne_dans_agent_id IS NULL AND p.fusionnee_dans IS NULL
             ) x
             WHERE x.etat = ANY($3)
             ORDER BY lower(x.nom), lower(COALESCE(x.prenom, '')), x.agent_id
             LIMIT $4",
        )
        .bind(etab)
        .bind(jour)
        .bind(&etats)
        .bind(PLAFOND as i64 + 1)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if lignes.len() > PLAFOND {
            return Err(invalide("Trop de lignes : filtrer par état."));
        }
        let rows: Vec<Vec<String>> = lignes
            .iter()
            .map(|l| {
                let (nom, prenom) = identite(l.masquer, &l.nom, &l.prenom);
                vec![
                    l.agent_id.to_string(),
                    if l.masquer {
                        String::new()
                    } else {
                        texte(&l.civilite)
                    },
                    nom,
                    prenom,
                    texte(&l.fonction_code),
                    texte(&l.fonction_libelle),
                    l.etat.clone(),
                    texte(&l.nature),
                    date(l.du),
                    date(l.au),
                ]
            })
            .collect();
        Self::tracer_export(&mut tx, etab, actor, "agents", rows.len()).await?;
        tx.commit().await.map_err(db)?;
        Ok(ExportCsv {
            nom: format!("personnels-{jour}.csv"),
            contenu: assembler(
                &[
                    "agent_id",
                    "civilite",
                    "nom",
                    "prenom",
                    "fonction_code",
                    "fonction",
                    "etat",
                    "engagement_nature",
                    "engagement_du",
                    "engagement_au",
                ],
                &rows,
            ),
            lignes: rows.len() as i64,
        })
    }

    /// PRS-113 — services d'une année, un par ligne, avec leur titulaire du jour.
    pub async fn exporter_services_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        annee_id: Uuid,
    ) -> Result<ExportCsv, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::ServicesGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let lignes: Vec<LigneService> = sqlx::query_as(
            "SELECT y.libelle AS annee, c.code AS classe, g.code AS groupe,
                    coalesce(nullif(s.matiere_libelle, ''), m.libelle, '') AS matiere,
                    s.modalite, s.code, s.etat, s.heures_hebdo::float8 AS heures_hebdo, s.du, s.au,
                    t.agent_id, p.nom, p.prenom, (a.identite_restreinte OR a.personnel_mineur) AS masquer,
                    t.heures_hebdo::float8 AS heures_titulaire
               FROM ent_service_enseignement s
               JOIN ent_annee_scolaire y ON y.etablissement_id = s.etablissement_id AND y.id = s.annee_id
               LEFT JOIN ent_classe c ON c.etablissement_id = s.etablissement_id AND c.id = s.classe_id
               LEFT JOIN ent_groupe g ON g.etablissement_id = s.etablissement_id AND g.id = s.groupe_id
               LEFT JOIN ent_matiere m ON m.etablissement_id = s.etablissement_id AND m.id = s.matiere_id
               LEFT JOIN LATERAL (
                    SELECT i.agent_id, i.heures_hebdo FROM ent_service_intervenant i
                     WHERE i.etablissement_id = s.etablissement_id AND i.service_id = s.id
                       AND i.nature = 'titulaire' AND i.annule_le IS NULL
                       AND i.du <= greatest($3, coalesce(s.du, y.date_debut)) AND (i.au IS NULL OR i.au >= $3)
                     ORDER BY i.du DESC LIMIT 1) t ON true
               LEFT JOIN ent_agent a ON a.etablissement_id = s.etablissement_id AND a.id = t.agent_id
               LEFT JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
              WHERE s.etablissement_id = $1 AND s.annee_id = $2 AND s.etat <> 'annule'
              ORDER BY c.code NULLS LAST, g.code NULLS LAST, 4, s.id
              LIMIT $4",
        )
        .bind(etab)
        .bind(annee_id)
        .bind(jour)
        .bind(PLAFOND as i64 + 1)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if lignes.len() > PLAFOND {
            return Err(invalide("Trop de lignes."));
        }
        let existe: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2)")
            .bind(etab)
            .bind(annee_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if !existe {
            return Err(crate::personnels::introuvable());
        }
        let rows: Vec<Vec<String>> = lignes
            .iter()
            .map(|l| {
                let (nom, prenom) = match (&l.nom, l.masquer) {
                    (Some(n), m) => identite(m.unwrap_or(false), n, &l.prenom),
                    _ => (String::new(), String::new()),
                };
                vec![
                    l.annee.clone(),
                    texte(&l.classe),
                    texte(&l.groupe),
                    l.matiere.clone(),
                    l.modalite.clone(),
                    texte(&l.code),
                    l.etat.clone(),
                    heures(l.heures_hebdo),
                    date(l.du),
                    date(l.au),
                    texte(&l.agent_id),
                    nom,
                    prenom,
                    heures(l.heures_titulaire),
                ]
            })
            .collect();
        Self::tracer_export(&mut tx, etab, actor, "services", rows.len()).await?;
        tx.commit().await.map_err(db)?;
        Ok(ExportCsv {
            nom: format!("services-{jour}.csv"),
            contenu: assembler(
                &[
                    "annee",
                    "classe",
                    "groupe",
                    "matiere",
                    "modalite",
                    "code",
                    "etat",
                    "heures_hebdo",
                    "du",
                    "au",
                    "titulaire_agent_id",
                    "titulaire_nom",
                    "titulaire_prenom",
                    "titulaire_heures_hebdo",
                ],
                &rows,
            ),
            lignes: rows.len() as i64,
        })
    }

    /// PRS-113 — répartition d'une année : une intervention en cours ou passée par ligne, par agent.
    pub async fn exporter_repartition_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        annee_id: Uuid,
    ) -> Result<ExportCsv, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::ServicesGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let existe: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2)")
            .bind(etab)
            .bind(annee_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if !existe {
            return Err(crate::personnels::introuvable());
        }
        let lignes: Vec<LigneRepartition> = sqlx::query_as(
            "SELECT i.agent_id, p.nom, p.prenom, (a.identite_restreinte OR a.personnel_mineur) AS masquer,
                    i.nature, i.du, i.au, i.heures_hebdo::float8 AS heures_hebdo,
                    y.libelle AS annee, c.code AS classe, g.code AS groupe,
                    coalesce(nullif(s.matiere_libelle, ''), m.libelle, '') AS matiere,
                    s.modalite, s.code, s.etat
               FROM ent_service_intervenant i
               JOIN ent_service_enseignement s ON s.etablissement_id = i.etablissement_id AND s.id = i.service_id
               JOIN ent_annee_scolaire y ON y.etablissement_id = s.etablissement_id AND y.id = s.annee_id
               JOIN ent_agent a ON a.etablissement_id = i.etablissement_id AND a.id = i.agent_id
               JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
               LEFT JOIN ent_classe c ON c.etablissement_id = s.etablissement_id AND c.id = s.classe_id
               LEFT JOIN ent_groupe g ON g.etablissement_id = s.etablissement_id AND g.id = s.groupe_id
               LEFT JOIN ent_matiere m ON m.etablissement_id = s.etablissement_id AND m.id = s.matiere_id
              WHERE i.etablissement_id = $1 AND s.annee_id = $2 AND s.etat <> 'annule' AND i.annule_le IS NULL
              ORDER BY lower(p.nom), lower(coalesce(p.prenom, '')), i.agent_id, i.du, c.code NULLS LAST, 12, i.id
              LIMIT $3",
        )
        .bind(etab)
        .bind(annee_id)
        .bind(PLAFOND as i64 + 1)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if lignes.len() > PLAFOND {
            return Err(invalide("Trop de lignes."));
        }
        let rows: Vec<Vec<String>> = lignes
            .iter()
            .map(|l| {
                let (nom, prenom) = identite(l.masquer, &l.nom, &l.prenom);
                vec![
                    l.agent_id.to_string(),
                    nom,
                    prenom,
                    l.nature.clone(),
                    l.du.to_string(),
                    date(l.au),
                    heures(l.heures_hebdo),
                    l.annee.clone(),
                    texte(&l.classe),
                    texte(&l.groupe),
                    l.matiere.clone(),
                    l.modalite.clone(),
                    texte(&l.code),
                    l.etat.clone(),
                ]
            })
            .collect();
        Self::tracer_export(&mut tx, etab, actor, "repartition", rows.len()).await?;
        tx.commit().await.map_err(db)?;
        Ok(ExportCsv {
            nom: format!("repartition-{jour}.csv"),
            contenu: assembler(
                &[
                    "agent_id",
                    "nom",
                    "prenom",
                    "nature",
                    "du",
                    "au",
                    "heures_hebdo",
                    "annee",
                    "classe",
                    "groupe",
                    "matiere",
                    "modalite",
                    "code",
                    "etat_service",
                ],
                &rows,
            ),
            lignes: rows.len() as i64,
        })
    }
}
