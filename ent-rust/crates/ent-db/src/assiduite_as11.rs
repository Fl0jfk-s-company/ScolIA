//! Socle 12, lot AS11a : **décompte en jours des absences injustifiées pour la retenue de bourse** (RA-28, R-AS31) et
//! **export des boursiers** par trimestre. Aucune migration : le lot ne fait que lire le décompte en demi-journées (AS4) et les
//! dossiers de bourse accordés (socle 26).
//!
//! - **Règle** (R531-31, D531-12) : au-delà de **quinze jours** d'absences injustifiées cumulées depuis la rentrée, une retenue
//!   s'applique, imputée au **trimestre du franchissement**. Un jour = deux demi-journées ; le seuil est donc dépassé à la
//!   31ᵉ demi-journée injustifiée. ScolIA ne calcule **aucune somme** : il dit combien de jours, quand le seuil est franchi et
//!   quel trimestre est concerné ; la décision revient au chef d'établissement (ou au DASEN pour le privé).
//! - **Trimestres** : repère fixe de l'année scolaire (rentrée au 1er août) : T1 août à novembre, T2 décembre à février,
//!   T3 mars à juillet. Le calendrier de trimestres de l'établissement (socle 5) n'est pas lu dans ce lot.
//! - **Droit** : `bourses.gerer` (direction, intendance) ; jamais un professeur. Seuls les élèves dont la bourse est accordée
//!   pour l'année figurent dans l'export ; la lecture d'un élève seul n'exige pas qu'il soit boursier.
//! - **Hors lot** : liste des étudiants boursiers CROUS (RA-29, AS-188), registre d'appel, statistiques.

use std::collections::BTreeMap;

use chrono::{Datelike, NaiveDate};
use serde::Serialize;
use sqlx::Row;
use uuid::Uuid;

use crate::assiduite_as7::annee_scolaire_du;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use crate::vie_scolaire::db;
use ent_auth::Action;

/// Seuil de la retenue : plus de quinze jours, soit plus de trente demi-journées injustifiées.
pub const SEUIL_DEMI_JOURNEES: usize = 30;

/// Trimestre (1 à 3) d'un jour, selon le repère fixe de l'année scolaire.
pub fn trimestre_de(jour: NaiveDate) -> u8 {
    match jour.month() {
        8..=11 => 1,
        12 | 1 | 2 => 2,
        _ => 3,
    }
}

/// Bornes d'une année `AAAA-AAAA` : du 1er août au 31 juillet.
pub fn bornes_annee(annee: &str) -> Option<(NaiveDate, NaiveDate)> {
    let (a, b) = annee.split_once('-')?;
    let (a, b): (i32, i32) = (a.parse().ok()?, b.parse().ok()?);
    if b != a + 1 || annee.len() != 9 {
        return None;
    }
    Some((
        NaiveDate::from_ymd_opt(a, 8, 1)?,
        NaiveDate::from_ymd_opt(b, 7, 31)?,
    ))
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct JoursInjustifies {
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub annee_scolaire: String,
    pub jusqu_au: NaiveDate,
    pub demi_journees: usize,
    /// Jours entiers (deux demi-journées) ; la demi-journée restante est donnée à part.
    pub jours: usize,
    pub demi_journee_en_plus: bool,
    pub depasse: bool,
    /// Jours au-delà de quinze (demi-journées comptées pour moitié, arrondi vers le bas).
    pub jours_au_dela: usize,
    pub trimestre_franchissement: Option<u8>,
    pub franchi_le: Option<NaiveDate>,
    /// Demi-journées injustifiées de chaque trimestre (T1, T2, T3).
    pub par_trimestre: [usize; 3],
}

/// Analyse pure d'une liste de jours de demi-journées injustifiées (un jour par demi-journée, dans n'importe quel ordre).
pub fn analyser(
    eleve_id: Uuid,
    eleve_nom: String,
    annee: &str,
    jusqu_au: NaiveDate,
    mut jours: Vec<NaiveDate>,
) -> JoursInjustifies {
    jours.sort();
    let mut par = [0usize; 3];
    for j in &jours {
        par[usize::from(trimestre_de(*j)) - 1] += 1;
    }
    let franchi_le = jours.get(SEUIL_DEMI_JOURNEES).copied();
    let n = jours.len();
    JoursInjustifies {
        eleve_id,
        eleve_nom,
        annee_scolaire: annee.to_string(),
        jusqu_au,
        demi_journees: n,
        jours: n / 2,
        demi_journee_en_plus: n % 2 == 1,
        depasse: franchi_le.is_some(),
        jours_au_dela: n.saturating_sub(SEUIL_DEMI_JOURNEES) / 2,
        trimestre_franchissement: franchi_le.map(trimestre_de),
        franchi_le,
        par_trimestre: par,
    }
}

fn cellule(s: &str) -> String {
    crate::assiduite_as9b::cellule_csv(s)
}

/// CSV d'export (UTF-8 avec BOM, séparateur `;`).
pub fn csv(lignes: &[JoursInjustifies]) -> String {
    let mut s = String::from("\u{feff}eleve;annee;jusqu_au;jours;demi_journee_en_plus;seuil_depasse;jours_au_dela;trimestre_franchissement;franchi_le;t1_demi_journees;t2_demi_journees;t3_demi_journees\r\n");
    for l in lignes {
        s.push_str(&format!(
            "{};{};{};{};{};{};{};{};{};{};{};{}\r\n",
            cellule(&l.eleve_nom),
            l.annee_scolaire,
            l.jusqu_au.format("%Y-%m-%d"),
            l.jours,
            if l.demi_journee_en_plus { "oui" } else { "non" },
            if l.depasse { "oui" } else { "non" },
            l.jours_au_dela,
            l.trimestre_franchissement
                .map(|t| format!("T{t}"))
                .unwrap_or_default(),
            l.franchi_le
                .map(|d| d.format("%Y-%m-%d").to_string())
                .unwrap_or_default(),
            l.par_trimestre[0],
            l.par_trimestre[1],
            l.par_trimestre[2],
        ));
    }
    s
}

impl PgEnt {
    async fn periode_as11(
        &self,
        etab: Uuid,
        annee: Option<String>,
        jusqu_au: Option<NaiveDate>,
    ) -> Result<(String, NaiveDate, NaiveDate), EntDbError> {
        let aujourdhui = self.aujourdhui_etablissement(etab).await?;
        let annee = annee.unwrap_or_else(|| annee_scolaire_du(aujourdhui));
        let (debut, fin) =
            bornes_annee(&annee).ok_or(EntDbError::SaisieInvalide("année scolaire invalide"))?;
        let jusqu_au = jusqu_au.unwrap_or(aujourdhui).min(fin);
        if jusqu_au < debut {
            return Err(EntDbError::SaisieInvalide("date antérieure à la rentrée"));
        }
        Ok((annee, debut, jusqu_au))
    }

    /// Décompte en jours d'un élève depuis la rentrée. Droit `bourses.gerer`.
    pub async fn jours_injustifies_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        annee: Option<String>,
        jusqu_au: Option<NaiveDate>,
    ) -> Result<JoursInjustifies, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::BoursesGerer)
            .await?;
        let (annee, debut, jusqu_au) = self.periode_as11(etab, annee, jusqu_au).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let nom: Option<(Option<String>,)> = sqlx::query_as("SELECT trim(prenom || ' ' || nom) FROM ent_eleve WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(eleve)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        let Some((nom,)) = nom else {
            tx.commit().await?;
            return Err(EntDbError::Domain(domain_eleve::DomainError::NotFound));
        };
        let jours: Vec<(NaiveDate,)> = sqlx::query_as(
            "SELECT jour FROM ent_asd_demi_journee WHERE etablissement_id = $1 AND eleve_id = $2 AND compte AND non_justifiee AND jour >= $3 AND jour <= $4",
        )
        .bind(etab)
        .bind(eleve)
        .bind(debut)
        .bind(jusqu_au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        Ok(analyser(
            eleve,
            nom.unwrap_or_default(),
            &annee,
            jusqu_au,
            jours.into_iter().map(|(j,)| j).collect(),
        ))
    }

    /// Export des élèves boursiers (bourse accordée pour l'année) : un décompte par élève, plus gros d'abord.
    /// `seulement_depassement` : ne garde que ceux qui ont franchi le seuil. Droit `bourses.gerer`.
    pub async fn export_bourses_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Option<String>,
        jusqu_au: Option<NaiveDate>,
        seulement_depassement: bool,
    ) -> Result<Vec<JoursInjustifies>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::BoursesGerer)
            .await?;
        let (annee, debut, jusqu_au) = self.periode_as11(etab, annee, jusqu_au).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let rows = sqlx::query(
            "SELECT d.eleve_id, trim(e.prenom || ' ' || e.nom) AS nom, j.jour
               FROM brs_dossier d
               JOIN brs_campagne c ON c.etablissement_id = d.etablissement_id AND c.id = d.campagne_id
               JOIN ent_eleve e ON e.etablissement_id = d.etablissement_id AND e.id = d.eleve_id
          LEFT JOIN ent_asd_demi_journee j ON j.etablissement_id = d.etablissement_id AND j.eleve_id = d.eleve_id
                AND j.compte AND j.non_justifiee AND j.jour >= $3 AND j.jour <= $4
              WHERE d.etablissement_id = $1 AND c.annee_scolaire = $2 AND d.statut = 'accordee'",
        )
        .bind(etab)
        .bind(&annee)
        .bind(debut)
        .bind(jusqu_au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        let mut par_eleve: BTreeMap<Uuid, (String, Vec<NaiveDate>)> = BTreeMap::new();
        for r in &rows {
            let e = par_eleve.entry(r.get("eleve_id")).or_insert_with(|| {
                (
                    r.get::<Option<String>, _>("nom").unwrap_or_default(),
                    Vec::new(),
                )
            });
            if let Some(j) = r.get::<Option<NaiveDate>, _>("jour") {
                e.1.push(j);
            }
        }
        let mut v: Vec<JoursInjustifies> = par_eleve
            .into_iter()
            .map(|(id, (nom, jours))| analyser(id, nom, &annee, jusqu_au, jours))
            .collect();
        if seulement_depassement {
            v.retain(|l| l.depasse);
        }
        v.sort_by(|a, b| {
            b.demi_journees
                .cmp(&a.demi_journees)
                .then(a.eleve_nom.cmp(&b.eleve_nom))
        });
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, j).unwrap()
    }

    #[test]
    fn trimestres_et_bornes() {
        assert_eq!(
            [
                trimestre_de(d(2026, 8, 31)),
                trimestre_de(d(2026, 11, 30)),
                trimestre_de(d(2026, 12, 1)),
                trimestre_de(d(2027, 2, 28)),
                trimestre_de(d(2027, 3, 1)),
                trimestre_de(d(2027, 7, 31))
            ],
            [1, 1, 2, 2, 3, 3]
        );
        assert_eq!(
            bornes_annee("2026-2027"),
            Some((d(2026, 8, 1), d(2027, 7, 31)))
        );
        assert_eq!(bornes_annee("2026-2028"), None);
        assert_eq!(bornes_annee("26-27"), None);
    }

    /// Jeu d'or CA-68 : seize jours injustifiés au deuxième trimestre. 30 demi-journées en T1 et T2 jusqu'à quinze jours,
    /// la 31ᵉ franchit le seuil : imputée au trimestre où elle tombe.
    #[test]
    fn le_franchissement_est_impute_au_trimestre_de_la_31e_demi_journee() {
        let mut jours = Vec::new();
        // 20 demi-journées en T1 (octobre), 10 en T2 (décembre) : 30 au total, seuil non dépassé.
        for k in 0..20 {
            jours.push(d(2026, 10, 1 + k / 2));
        }
        for k in 0..10 {
            jours.push(d(2026, 12, 1 + k / 2));
        }
        let a = analyser(
            Uuid::nil(),
            "Léa".into(),
            "2026-2027",
            d(2027, 1, 31),
            jours.clone(),
        );
        assert_eq!(
            (
                a.jours,
                a.demi_journee_en_plus,
                a.depasse,
                a.trimestre_franchissement,
                a.jours_au_dela
            ),
            (15, false, false, None, 0)
        );
        // Deux demi-journées de plus en décembre : 32 demi-journées = 16 jours, franchi le 2026-12-06 (T2).
        jours.push(d(2026, 12, 6));
        jours.push(d(2026, 12, 7));
        let a = analyser(
            Uuid::nil(),
            "Léa".into(),
            "2026-2027",
            d(2027, 1, 31),
            jours,
        );
        assert_eq!(
            (
                a.jours,
                a.depasse,
                a.trimestre_franchissement,
                a.jours_au_dela
            ),
            (16, true, Some(2), 1)
        );
        assert_eq!(a.franchi_le, Some(d(2026, 12, 6)));
        assert_eq!(a.par_trimestre, [20, 12, 0]);
    }

    #[test]
    fn une_demi_journee_de_plus_et_le_csv() {
        let a = analyser(
            Uuid::nil(),
            "=Pirate".into(),
            "2026-2027",
            d(2026, 10, 31),
            vec![d(2026, 9, 7), d(2026, 9, 8), d(2026, 9, 8)],
        );
        assert_eq!((a.jours, a.demi_journee_en_plus), (1, true));
        let c = csv(&[a]);
        assert!(
            c.starts_with('\u{feff}')
                && c.contains("\"'=Pirate\";2026-2027;2026-10-31;1;oui;non;0;;;3;0;0")
        );
    }
}
