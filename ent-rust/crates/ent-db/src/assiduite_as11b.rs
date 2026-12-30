//! Socle 12, lot AS11b : **registre d'appel**, **absences d'une période pour le bulletin**, **export pour l'employeur d'un
//! apprenti** et **statistiques d'assiduité / rapport au conseil d'administration** (`docs/socles/12_ASSIDUITE.md` §13.7,
//! §17.9, §17.10 ; RA-01, RA-20, RA-31, R-AS27 ; AS-189 à AS-193). Aucune migration : tout se lit dans les tables des lots
//! précédents.
//!
//! - **Registre d'appel** (RA-01) : par classe et période (31 jours au plus), chaque appel et chaque ligne, **sans motif ni
//!   texte libre**. Consultation : `assiduite.suivre` (vie scolaire, direction, secrétariat). Export CSV : `exports.officiels`
//!   (direction, secrétariat), jamais le professeur (D-022).
//! - **`absences_periode`** (AS-192) : le port lu par le bulletin (socle 23) : demi-journées d'absence comptées, dont non
//!   justifiées, retards et minutes, pour un élève ou pour toute une classe. Sans texte libre ni motif.
//! - **Employeur d'un apprenti** (RA-31, AS-189) : demi-journées d'absence (justifiée ou non, jamais le motif) et retards d'un
//!   apprenti **sous contrat**, pour la période demandée, par la direction ou le secrétariat qui le transmet.
//! - **Statistiques** (AS-190, AS-191) : par classe et par niveau, effectif, demi-journées d'absence, part non justifiée, taux
//!   d'absentéisme (demi-journées d'absence / (effectif × demi-journées de classe observées)), puis répartition par jour et par
//!   moment. **Jamais un nom d'élève ni de professeur** (R-AS27). Les demi-journées de classe sont celles où un appel a été validé.
//! - **Limites** : la trace des exports est propre à l'assiduité (`ent_asd_export_trace`, migration 7833) ; la liste CROUS des
//!   étudiants boursiers est celle du socle 51 (lot PBA5) ; pas d'export PDF du registre ni du rapport (impression du navigateur).

use chrono::NaiveDate;
use serde::Serialize;
use sqlx::Row;
use uuid::Uuid;

use crate::assiduite_as9b::cellule_csv;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use crate::vie_scolaire::db;
use ent_auth::Action;

/// Plafonds : une période de registre (jours), de statistiques et d'export employeur.
pub const REGISTRE_JOURS_MAX: i64 = 31;
pub const STATISTIQUES_JOURS_MAX: i64 = 366;
const LIGNES_MAX: i64 = 6000;

fn invalide(m: &'static str) -> EntDbError {
    EntDbError::SaisieInvalide(m)
}

fn introuvable() -> EntDbError {
    EntDbError::Domain(domain_eleve::DomainError::NotFound)
}

fn periode_ok(du: NaiveDate, au: NaiveDate, max: i64) -> Result<(), EntDbError> {
    if au < du {
        return Err(invalide("la fin précède le début"));
    }
    if (au - du).num_days() >= max {
        return Err(invalide("période trop longue"));
    }
    Ok(())
}

/// Niveau d'une classe, lu dans son libellé : « 4B » → « 4 », « 2nde 3 » → « 2nde », « Tle S » → « Tle ».
pub fn niveau_de(classe: &str) -> String {
    let c = classe.trim();
    let chiffres: String = c.chars().take_while(|ch| ch.is_ascii_digit()).collect();
    if chiffres.is_empty() {
        return c.split_whitespace().next().unwrap_or("").to_string();
    }
    let suite: String = c[chiffres.len()..]
        .chars()
        .take_while(|ch| ch.is_lowercase())
        .collect();
    format!("{chiffres}{suite}")
}

/// Libellé affiché d'un niveau du référentiel des classes : « ce1 » → « CE1 », « 6e » et « 2nde » inchangés.
pub fn libelle_niveau(niveau: &str) -> String {
    let n = niveau.trim();
    match n.to_ascii_lowercase().as_str() {
        "tps" | "ps" | "ms" | "gs" | "cp" | "ce1" | "ce2" | "cm1" | "cm2" => n.to_ascii_uppercase(),
        _ => n.to_string(),
    }
}

/// Rang d'affichage : de la maternelle à la terminale, puis les autres (post-bac) par ordre alphabétique.
fn rang_niveau_scolaire(niveau: &str) -> usize {
    const ORDRE: [&str; 16] = [
        "tps", "ps", "ms", "gs", "cp", "ce1", "ce2", "cm1", "cm2", "6e", "5e", "4e", "3e", "2nde",
        "1re", "tle",
    ];
    let n = niveau.trim().to_ascii_lowercase();
    ORDRE.iter().position(|x| *x == n).unwrap_or(ORDRE.len())
}

/// Taux d'absentéisme en pour cent, une décimale ; `None` sans effectif ni demi-journée de classe.
pub fn taux(demi_journees: i64, effectif: i64, demi_journees_classe: i64) -> Option<f64> {
    let attendues = effectif.checked_mul(demi_journees_classe)?;
    if attendues <= 0 {
        return None;
    }
    Some(((demi_journees as f64) * 1000.0 / (attendues as f64)).round() / 10.0)
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct LigneRegistre {
    pub jour: NaiveDate,
    pub heure_debut: Option<String>,
    pub heure_fin: Option<String>,
    pub classe: String,
    pub matiere: Option<String>,
    pub type_activite: String,
    pub etat_appel: String,
    pub eleve_nom: String,
    pub etat: String,
    pub minutes_retard: Option<i32>,
    pub lieu_code: Option<String>,
}

/// CSV du registre (UTF-8 avec BOM, séparateur `;`).
pub fn registre_csv(l: &[LigneRegistre]) -> String {
    let mut s = String::from(
        "\u{feff}jour;debut;fin;classe;matiere;activite;appel;eleve;etat;minutes_retard;lieu\r\n",
    );
    for r in l {
        s.push_str(&format!(
            "{};{};{};{};{};{};{};{};{};{};{}\r\n",
            r.jour.format("%Y-%m-%d"),
            r.heure_debut.as_deref().unwrap_or(""),
            r.heure_fin.as_deref().unwrap_or(""),
            cellule_csv(&r.classe),
            cellule_csv(r.matiere.as_deref().unwrap_or("")),
            r.type_activite,
            r.etat_appel,
            cellule_csv(&r.eleve_nom),
            r.etat,
            r.minutes_retard.map(|m| m.to_string()).unwrap_or_default(),
            r.lieu_code.as_deref().unwrap_or(""),
        ));
    }
    s
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct AbsencesPeriode {
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    /// Demi-journées d'absence comptées (le décompte de l'établissement).
    pub demi_journees: i64,
    pub dont_non_justifiees: i64,
    pub retards: i64,
    pub minutes_de_retard: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct StatClasse {
    pub classe: String,
    pub niveau: String,
    pub effectif: i64,
    pub demi_journees_classe: i64,
    pub demi_journees_absence: i64,
    pub dont_non_justifiees: i64,
    pub eleves_concernes: i64,
    pub taux: Option<f64>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct StatNiveau {
    pub niveau: String,
    pub effectif: i64,
    pub demi_journees_absence: i64,
    pub dont_non_justifiees: i64,
    pub taux: Option<f64>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct StatJour {
    /// 1 = lundi … 7 = dimanche.
    pub jour_semaine: i32,
    pub matin: i64,
    pub apres_midi: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Statistiques {
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub classes: Vec<StatClasse>,
    pub niveaux: Vec<StatNiveau>,
    pub jours: Vec<StatJour>,
    pub effectif: i64,
    pub demi_journees_absence: i64,
    pub dont_non_justifiees: i64,
    pub taux: Option<f64>,
}

/// Regroupe les statistiques par niveau (somme des classes ; taux = absences / somme des attendus de chaque classe).
pub fn par_niveau(classes: &[StatClasse]) -> Vec<StatNiveau> {
    let mut v: Vec<(String, i64, i64, i64, i64)> = Vec::new(); // niveau, effectif, abs, nj, attendus
    for c in classes {
        let attendus = c.effectif.saturating_mul(c.demi_journees_classe);
        match v.iter_mut().find(|x| x.0 == c.niveau) {
            Some(x) => {
                x.1 += c.effectif;
                x.2 += c.demi_journees_absence;
                x.3 += c.dont_non_justifiees;
                x.4 += attendus;
            }
            None => v.push((
                c.niveau.clone(),
                c.effectif,
                c.demi_journees_absence,
                c.dont_non_justifiees,
                attendus,
            )),
        }
    }
    v.sort_by(|a, b| {
        rang_niveau_scolaire(&a.0)
            .cmp(&rang_niveau_scolaire(&b.0))
            .then_with(|| a.0.cmp(&b.0))
    });
    v.into_iter()
        .map(|(niveau, effectif, abs, nj, attendus)| StatNiveau {
            niveau,
            effectif,
            demi_journees_absence: abs,
            dont_non_justifiees: nj,
            taux: if attendus > 0 {
                Some(((abs as f64) * 1000.0 / (attendus as f64)).round() / 10.0)
            } else {
                None
            },
        })
        .collect()
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct LigneEmployeur {
    /// `absence` ou `retard`.
    pub nature: String,
    pub jour: NaiveDate,
    /// `matin` ou `apres_midi` (absence seulement).
    pub periode: Option<String>,
    pub minutes: i32,
    /// Absence seulement : justifiée ou non, jamais le motif.
    pub justifiee: Option<bool>,
}

/// CSV pour l'employeur (UTF-8 avec BOM, séparateur `;`).
pub fn employeur_csv(eleve_nom: &str, l: &[LigneEmployeur]) -> String {
    let mut s = String::from("\u{feff}apprenti;nature;jour;periode;minutes;justifiee\r\n");
    for r in l {
        s.push_str(&format!(
            "{};{};{};{};{};{}\r\n",
            cellule_csv(eleve_nom),
            r.nature,
            r.jour.format("%Y-%m-%d"),
            r.periode.as_deref().unwrap_or(""),
            r.minutes,
            match r.justifiee {
                Some(true) => "oui",
                Some(false) => "non",
                None => "",
            },
        ));
    }
    s
}

impl PgEnt {
    /// Registre d'appel d'une classe sur une période (31 jours au plus) : consultation. `assiduite.suivre`.
    pub async fn registre_appel_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        classe: &str,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<LigneRegistre>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AssiduiteSuivre)
            .await?;
        self.registre_lignes(etab, classe, du, au).await
    }

    /// Même contenu, pour l'export : `exports.officiels` (direction, secrétariat), jamais le professeur.
    pub async fn registre_appel_export_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        classe: &str,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<LigneRegistre>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ExportsOfficiels)
            .await?;
        self.registre_lignes(etab, classe, du, au).await
    }

    async fn registre_lignes(
        &self,
        etab: Uuid,
        classe: &str,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<LigneRegistre>, EntDbError> {
        periode_ok(du, au, REGISTRE_JOURS_MAX)?;
        let classe = classe.trim();
        if classe.is_empty() || classe.chars().count() > 60 {
            return Err(invalide("classe obligatoire"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let rows = sqlx::query(
            "SELECT a.jour, COALESCE(a.heure_debut, c.heure_debut) AS hd, COALESCE(a.heure_fin, c.heure_fin) AS hf,
                    a.classe, a.matiere_libelle, a.type_activite, a.etat AS etat_appel,
                    trim(e.prenom || ' ' || e.nom) AS eleve_nom, l.etat, l.minutes_retard, l.lieu_code
               FROM ent_appel a
               JOIN ent_appel_ligne l ON l.etablissement_id = a.etablissement_id AND l.appel_id = a.id
               JOIN ent_eleve e ON e.etablissement_id = l.etablissement_id AND e.id = l.eleve_id
          LEFT JOIN ent_edt_creneau c ON c.etablissement_id = a.etablissement_id AND c.id = a.creneau_id
              WHERE a.etablissement_id = $1 AND a.classe = $2 AND a.jour >= $3 AND a.jour <= $4
              ORDER BY a.jour, hd, a.id, e.nom, e.prenom
              LIMIT $5",
        )
        .bind(etab)
        .bind(classe)
        .bind(du)
        .bind(au)
        .bind(LIGNES_MAX)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|r| LigneRegistre {
                jour: r.get("jour"),
                heure_debut: r
                    .get::<Option<chrono::NaiveTime>, _>("hd")
                    .map(|h| h.format("%H:%M").to_string()),
                heure_fin: r
                    .get::<Option<chrono::NaiveTime>, _>("hf")
                    .map(|h| h.format("%H:%M").to_string()),
                classe: r.get("classe"),
                matiere: r.get("matiere_libelle"),
                type_activite: r.get("type_activite"),
                etat_appel: r.get("etat_appel"),
                eleve_nom: r.get::<Option<String>, _>("eleve_nom").unwrap_or_default(),
                etat: r.get("etat"),
                minutes_retard: r.get("minutes_retard"),
                lieu_code: r.get("lieu_code"),
            })
            .collect())
    }

    /// `absences_periode` d'un élève (port du bulletin, AS-192) : `assiduite.suivre` ou `exports.officiels`.
    pub async fn absences_periode_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<AbsencesPeriode, EntDbError> {
        self.exiger_lecture_assiduite_as11b(etab, acteur, role)
            .await?;
        periode_ok(du, au, STATISTIQUES_JOURS_MAX)?;
        let l = self
            .absences_periode_lignes(etab, Some(eleve), None, du, au)
            .await?;
        l.into_iter().next().ok_or_else(introuvable)
    }

    /// `absences_periode` de toute une classe (un bulletin par élève).
    pub async fn absences_periode_classe_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        classe: &str,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<AbsencesPeriode>, EntDbError> {
        self.exiger_lecture_assiduite_as11b(etab, acteur, role)
            .await?;
        periode_ok(du, au, STATISTIQUES_JOURS_MAX)?;
        let classe = classe.trim();
        if classe.is_empty() {
            return Err(invalide("classe obligatoire"));
        }
        self.absences_periode_lignes(etab, None, Some(classe), du, au)
            .await
    }

    async fn exiger_lecture_assiduite_as11b(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, Action::AssiduiteSuivre)
            .await?
            || self
                .a_action_etablissement(etab, acteur, role, Action::ExportsOfficiels)
                .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    async fn absences_periode_lignes(
        &self,
        etab: Uuid,
        eleve: Option<Uuid>,
        classe: Option<&str>,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<AbsencesPeriode>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let rows = sqlx::query(
            "SELECT e.id, trim(e.prenom || ' ' || e.nom) AS nom,
                    (SELECT count(*) FROM ent_asd_demi_journee d
                      WHERE d.etablissement_id = e.etablissement_id AND d.eleve_id = e.id AND d.compte AND d.jour >= $2 AND d.jour <= $3) AS dj,
                    (SELECT count(*) FROM ent_asd_demi_journee d
                      WHERE d.etablissement_id = e.etablissement_id AND d.eleve_id = e.id AND d.compte AND d.non_justifiee
                        AND d.jour >= $2 AND d.jour <= $3) AS nj,
                    (SELECT count(*) FROM ent_asd_retard r
                      WHERE r.etablissement_id = e.etablissement_id AND r.eleve_id = e.id AND r.compte AND r.annule_le IS NULL
                        AND r.jour >= $2 AND r.jour <= $3) AS nr,
                    (SELECT COALESCE(sum(r.minutes), 0) FROM ent_asd_retard r
                      WHERE r.etablissement_id = e.etablissement_id AND r.eleve_id = e.id AND r.compte AND r.annule_le IS NULL
                        AND r.jour >= $2 AND r.jour <= $3) AS mr
               FROM ent_eleve e
              WHERE e.etablissement_id = $1 AND ($4::uuid IS NULL OR e.id = $4) AND ($5::text IS NULL OR e.classe = $5)
                AND ($4::uuid IS NOT NULL OR $5::text IS NOT NULL)
              ORDER BY e.nom, e.prenom, e.id LIMIT 500",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .bind(eleve)
        .bind(classe)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|r| AbsencesPeriode {
                eleve_id: r.get("id"),
                eleve_nom: r.get::<Option<String>, _>("nom").unwrap_or_default(),
                du,
                au,
                demi_journees: r.get("dj"),
                dont_non_justifiees: r.get("nj"),
                retards: r.get("nr"),
                minutes_de_retard: r.get::<i64, _>("mr"),
            })
            .collect())
    }

    /// Absences et retards d'un apprenti sous contrat pour son employeur (RA-31, AS-189). `exports.officiels`.
    pub async fn employeur_export_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<(String, Vec<LigneEmployeur>), EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ExportsOfficiels)
            .await?;
        periode_ok(du, au, STATISTIQUES_JOURS_MAX)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let nom: Option<(Option<String>, bool)> = sqlx::query_as(
            "SELECT trim(e.prenom || ' ' || e.nom),
                    EXISTS (SELECT 1 FROM ent_apprentissage_contrat c WHERE c.etablissement_id = e.etablissement_id AND c.eleve_id = e.id)
               FROM ent_eleve e WHERE e.etablissement_id = $1 AND e.id = $2",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((nom, sous_contrat)) = nom else {
            return Err(introuvable());
        };
        if !sous_contrat {
            return Err(invalide("cet élève n'est pas sous contrat d'apprentissage"));
        }
        let mut l: Vec<LigneEmployeur> = sqlx::query(
            "SELECT jour, periode, minutes_manquees, non_justifiee FROM ent_asd_demi_journee
              WHERE etablissement_id = $1 AND eleve_id = $2 AND compte AND jour >= $3 AND jour <= $4 ORDER BY jour, periode",
        )
        .bind(etab)
        .bind(eleve)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .map(|r| LigneEmployeur {
            nature: "absence".into(),
            jour: r.get("jour"),
            periode: Some(r.get("periode")),
            minutes: r.get("minutes_manquees"),
            justifiee: Some(!r.get::<bool, _>("non_justifiee")),
        })
        .collect();
        let retards = sqlx::query(
            "SELECT jour, minutes FROM ent_asd_retard
              WHERE etablissement_id = $1 AND eleve_id = $2 AND compte AND annule_le IS NULL AND jour >= $3 AND jour <= $4
              ORDER BY jour, arrivee_heure",
        )
        .bind(etab)
        .bind(eleve)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        l.extend(retards.into_iter().map(|r| LigneEmployeur {
            nature: "retard".into(),
            jour: r.get("jour"),
            periode: None,
            minutes: r.get("minutes"),
            justifiee: None,
        }));
        Ok((nom.unwrap_or_default(), l))
    }

    /// Statistiques d'assiduité et rapport au CA (AS-190, AS-191) : par classe, niveau, jour. Jamais un nom. `assiduite.suivre`.
    pub async fn statistiques_assiduite_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Statistiques, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AssiduiteSuivre)
            .await?;
        periode_ok(du, au, STATISTIQUES_JOURS_MAX)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let effectifs: Vec<(String, i64)> = sqlx::query_as(
            "SELECT classe, count(*) FROM ent_eleve WHERE etablissement_id = $1 AND classe IS NOT NULL AND btrim(classe) <> '' GROUP BY classe",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let absences: Vec<(String, i64, i64, i64)> = sqlx::query_as(
            "SELECT e.classe, count(*), count(*) FILTER (WHERE d.non_justifiee), count(DISTINCT d.eleve_id)
               FROM ent_asd_demi_journee d
               JOIN ent_eleve e ON e.etablissement_id = d.etablissement_id AND e.id = d.eleve_id
              WHERE d.etablissement_id = $1 AND d.compte AND d.jour >= $2 AND d.jour <= $3 AND e.classe IS NOT NULL
              GROUP BY e.classe",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let attendues: Vec<(String, i64)> = sqlx::query_as(
            "SELECT classe, count(*) FROM (
                SELECT DISTINCT a.classe, a.jour, (COALESCE(a.heure_debut, c.heure_debut) < time '12:00') AS matin
                  FROM ent_appel a
             LEFT JOIN ent_edt_creneau c ON c.etablissement_id = a.etablissement_id AND c.id = a.creneau_id
                 WHERE a.etablissement_id = $1 AND a.etat = 'valide' AND a.jour >= $2 AND a.jour <= $3
                   AND COALESCE(a.heure_debut, c.heure_debut) IS NOT NULL) x
              GROUP BY classe",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let jours: Vec<(i32, String, i64)> = sqlx::query_as(
            "SELECT extract(isodow FROM jour)::int, periode, count(*) FROM ent_asd_demi_journee
              WHERE etablissement_id = $1 AND compte AND jour >= $2 AND jour <= $3 GROUP BY 1, 2",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        // Le niveau du référentiel des classes prime ; le libellé ne sert qu'aux classes qui n'y sont pas.
        let niveaux_classes: Vec<(String, String)> = sqlx::query_as(
            "SELECT DISTINCT ON (code) code, niveau FROM ent_classe
              WHERE etablissement_id = $1 AND niveau IS NOT NULL AND btrim(niveau) <> ''
              ORDER BY code, created_at DESC",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut classes: Vec<StatClasse> = effectifs
            .into_iter()
            .map(|(classe, effectif)| {
                let a = absences.iter().find(|x| x.0 == classe);
                let dj_classe = attendues
                    .iter()
                    .find(|x| x.0 == classe)
                    .map(|x| x.1)
                    .unwrap_or(0);
                let (abs, nj, el) = a.map(|x| (x.1, x.2, x.3)).unwrap_or((0, 0, 0));
                StatClasse {
                    niveau: niveaux_classes
                        .iter()
                        .find(|x| x.0 == classe)
                        .map(|x| libelle_niveau(&x.1))
                        .unwrap_or_else(|| niveau_de(&classe)),
                    taux: taux(abs, effectif, dj_classe),
                    classe,
                    effectif,
                    demi_journees_classe: dj_classe,
                    demi_journees_absence: abs,
                    dont_non_justifiees: nj,
                    eleves_concernes: el,
                }
            })
            .collect();
        classes.sort_by(|a, b| a.classe.cmp(&b.classe));
        let niveaux = par_niveau(&classes);
        let mut stat_jours: Vec<StatJour> = (1..=7)
            .map(|j| StatJour {
                jour_semaine: j,
                matin: 0,
                apres_midi: 0,
            })
            .collect();
        for (j, p, n) in jours {
            if let Some(s) = stat_jours.iter_mut().find(|s| s.jour_semaine == j) {
                if p == "matin" {
                    s.matin += n;
                } else {
                    s.apres_midi += n;
                }
            }
        }
        stat_jours.retain(|s| s.jour_semaine <= 5 || s.matin + s.apres_midi > 0);
        let effectif: i64 = classes.iter().map(|c| c.effectif).sum();
        let abs: i64 = classes.iter().map(|c| c.demi_journees_absence).sum();
        let nj: i64 = classes.iter().map(|c| c.dont_non_justifiees).sum();
        let attendus: i64 = classes
            .iter()
            .map(|c| c.effectif.saturating_mul(c.demi_journees_classe))
            .sum();
        Ok(Statistiques {
            du,
            au,
            taux: if attendus > 0 {
                Some(((abs as f64) * 1000.0 / (attendus as f64)).round() / 10.0)
            } else {
                None
            },
            classes,
            niveaux,
            jours: stat_jours,
            effectif,
            demi_journees_absence: abs,
            dont_non_justifiees: nj,
        })
    }
}

/// Trace d'un export (AS11) : qui, quoi, quelle période, combien de lignes. Jamais le contenu.
#[derive(Debug, Clone, serde::Serialize, sqlx::FromRow)]
pub struct TraceExport {
    pub id: Uuid,
    pub nature: String,
    pub du: Option<NaiveDate>,
    pub au: Option<NaiveDate>,
    pub eleve_id: Option<Uuid>,
    pub classe: Option<String>,
    pub lignes: i32,
    pub exporte_par: Uuid,
    pub exporte_le: chrono::DateTime<chrono::Utc>,
}

impl PgEnt {
    /// Écrit la trace avant de remettre le fichier : sans trace, pas d'export. L'appelant a déjà vérifié le droit.
    #[allow(clippy::too_many_arguments)]
    pub async fn tracer_export_assiduite(
        &self,
        etab: Uuid,
        acteur: Uuid,
        nature: &str,
        periode: (Option<NaiveDate>, Option<NaiveDate>),
        eleve: Option<Uuid>,
        classe: Option<&str>,
        lignes: usize,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        sqlx::query(
            "INSERT INTO ent_asd_export_trace (id, etablissement_id, nature, du, au, eleve_id, classe, lignes, exporte_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(nature)
        .bind(periode.0)
        .bind(periode.1)
        .bind(eleve)
        .bind(classe)
        .bind(i32::try_from(lignes).unwrap_or(i32::MAX))
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Les 200 derniers exports : `exports.officiels`.
    pub async fn traces_export_assiduite_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<TraceExport>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ExportsOfficiels)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        sqlx::query_as::<_, TraceExport>(
            "SELECT id, nature, du, au, eleve_id, classe, lignes, exporte_par, exporte_le FROM ent_asd_export_trace
              WHERE etablissement_id = $1 ORDER BY exporte_le DESC, id LIMIT 200",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn niveau_lu_dans_le_libelle_de_la_classe() {
        assert_eq!(niveau_de("4B"), "4");
        assert_eq!(niveau_de("2nde 3"), "2nde");
        assert_eq!(niveau_de("1ère S"), "1ère");
        assert_eq!(niveau_de("Tle S"), "Tle");
        assert_eq!(niveau_de("  3C "), "3");
        assert_eq!(niveau_de(""), "");
    }

    #[test]
    fn taux_sans_base_n_est_pas_un_zero() {
        assert_eq!(taux(10, 25, 40), Some(1.0));
        assert_eq!(taux(0, 25, 40), Some(0.0));
        assert_eq!(taux(5, 0, 40), None);
        assert_eq!(taux(5, 25, 0), None);
        assert_eq!(taux(1, 3, 1), Some(33.3));
    }

    #[test]
    fn niveaux_dans_l_ordre_de_la_scolarite() {
        let c = |niveau: &str| StatClasse {
            classe: niveau.into(),
            niveau: libelle_niveau(niveau),
            effectif: 1,
            demi_journees_classe: 0,
            demi_journees_absence: 0,
            dont_non_justifiees: 0,
            eleves_concernes: 0,
            taux: None,
        };
        let n = par_niveau(&[c("Tle"), c("BTS"), c("6e"), c("ce1"), c("3e"), c("2nde")]);
        let ordre: Vec<&str> = n.iter().map(|x| x.niveau.as_str()).collect();
        assert_eq!(ordre, ["CE1", "6e", "3e", "2nde", "Tle", "BTS"]);
    }

    #[test]
    fn niveaux_cumulent_les_classes() {
        let c = |classe: &str, effectif, dj, abs, nj| StatClasse {
            classe: classe.into(),
            niveau: niveau_de(classe),
            effectif,
            demi_journees_classe: dj,
            demi_journees_absence: abs,
            dont_non_justifiees: nj,
            eleves_concernes: 0,
            taux: taux(abs, effectif, dj),
        };
        let n = par_niveau(&[
            c("4A", 20, 10, 10, 4),
            c("4B", 20, 10, 30, 6),
            c("3A", 10, 0, 0, 0),
        ]);
        assert_eq!(n.len(), 2);
        let q = n.iter().find(|x| x.niveau == "4").unwrap();
        assert_eq!(
            (
                q.effectif,
                q.demi_journees_absence,
                q.dont_non_justifiees,
                q.taux
            ),
            (40, 40, 10, Some(10.0))
        );
        assert_eq!(n.iter().find(|x| x.niveau == "3").unwrap().taux, None);
    }

    #[test]
    fn periodes_bornees() {
        let d = |m, j| NaiveDate::from_ymd_opt(2026, m, j).unwrap();
        assert!(periode_ok(d(12, 1), d(12, 31), REGISTRE_JOURS_MAX).is_ok());
        assert!(periode_ok(d(12, 1), d(1, 1), REGISTRE_JOURS_MAX).is_err());
        assert!(
            periode_ok(d(11, 1), d(12, 31), REGISTRE_JOURS_MAX).is_err(),
            "plus de 31 jours"
        );
        assert!(periode_ok(d(12, 5), d(12, 4), 10).is_err());
    }

    #[test]
    fn csv_protege_les_formules_et_ne_porte_aucun_motif() {
        let l = vec![LigneRegistre {
            jour: NaiveDate::from_ymd_opt(2026, 12, 14).unwrap(),
            heure_debut: Some("08:00".into()),
            heure_fin: Some("09:00".into()),
            classe: "4B".into(),
            matiere: Some("EPS".into()),
            type_activite: "cours".into(),
            etat_appel: "valide".into(),
            eleve_nom: "=cmd Léa".into(),
            etat: "absent".into(),
            minutes_retard: None,
            lieu_code: None,
        }];
        let s = registre_csv(&l);
        assert!(s.starts_with('\u{feff}'));
        assert!(s.contains("\"'=cmd Léa\""));
        assert!(!s.to_lowercase().contains("motif"));
        let e = employeur_csv(
            "Léa",
            &[LigneEmployeur {
                nature: "absence".into(),
                jour: l[0].jour,
                periode: Some("matin".into()),
                minutes: 120,
                justifiee: Some(false),
            }],
        );
        assert!(e.contains(";absence;2026-12-14;matin;120;non"));
    }
}
