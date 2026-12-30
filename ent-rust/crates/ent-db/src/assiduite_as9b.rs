//! Socle 12, lot AS9b : **alertes de suivi** (§13.4) et **export d'un signalement** en CSV et PDF (§13.5). Migration 2292.
//!
//! - **Alertes de suivi** : trois natures, calculées sur un mois civil à partir du décompte (AS4) et des retards (AS7a) et
//!   des seuils de la règle d'assiduité en vigueur : `proche_seuil` (une demi-journée avant le seuil de signalement),
//!   `absences_repetees` (demi-journées non justifiées au seuil des absences répétées), `retards_repetes` (retards comptés au
//!   seuil des retards). Le recalcul est **idempotent** (une alerte par élève, nature et mois), rouvre une alerte caduque,
//!   rend caduque une alerte ouverte que les faits ne justifient plus et ne touche pas une alerte traitée. Aucune alerte
//!   n'écrit à la famille (DA-07) ni ne crée de signalement : la vie scolaire décide.
//! - **Export** : un signalement validé ou émis se télécharge en CSV (une ligne par demi-journée) et en PDF (une page),
//!   avec l'identité réduite à nom et prénom, le mois, le seuil, les demi-journées et la trace de transmission. ScolIA
//!   n'appelle aucun outil académique (R-AS26) : l'export est un document que la direction transmet elle-même.
//! - **Profil académique** : le référentiel et la règle datée existent depuis AS1 ; ce lot n'y ajoute que la lecture
//!   à l'écran (le niveau pénal est signalé seulement si l'élève a l'âge du profil).

use chrono::{Datelike, NaiveDate};
use ent_pdf::{rendre_lignes, DateHeure, Meta};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use uuid::Uuid;

use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use crate::vie_scolaire::db;
use ent_auth::Action;

pub const NATURES_ALERTE: [&str; 3] = ["proche_seuil", "absences_repetees", "retards_repetes"];
pub const ISSUES_ALERTE: [&str; 4] = [
    "entretien_prevu",
    "famille_contactee",
    "dossier_ouvert",
    "sans_suite",
];

pub fn libelle_nature(n: &str) -> &'static str {
    match n {
        "proche_seuil" => "Proche du seuil de signalement",
        "absences_repetees" => "Absences non justifiées répétées",
        _ => "Retards répétés",
    }
}

pub fn libelle_issue(i: &str) -> &'static str {
    match i {
        "entretien_prevu" => "Entretien prévu",
        "famille_contactee" => "Famille contactée",
        "dossier_ouvert" => "Dossier annuel ouvert",
        _ => "Sans suite",
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct AlerteSuiviVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub nature: String,
    pub libelle: String,
    pub mois: NaiveDate,
    pub valeur: i32,
    pub seuil: i32,
    pub etat: String,
    pub issue_code: Option<String>,
    pub issue_libelle: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TraiterAlerte {
    pub issue: String,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct BilanRecalcul {
    pub creees_ou_mises_a_jour: u64,
    pub rendues_caduques: u64,
}

/// Premier du mois civil de `jour` et premier du mois suivant.
fn bornes(jour: NaiveDate) -> (NaiveDate, NaiveDate) {
    crate::assiduite::bornes_mois(jour)
}

/// Texte de cellule CSV : guillemets doublés, et neutralisation d'une formule de tableur (`= + - @`).
pub fn cellule_csv(s: &str) -> String {
    let net: String = s
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let net = if matches!(net.chars().next(), Some('=' | '+' | '-' | '@')) {
        format!("'{net}")
    } else {
        net
    };
    format!("\"{}\"", net.replace('"', "\"\""))
}

/// Contenu d'un export de signalement (rendu par `exporter`).
#[derive(Debug, Clone)]
pub struct ExportSignalement {
    pub eleve_nom: String,
    pub mois: NaiveDate,
    pub demi_journees: i32,
    pub seuil: i32,
    pub statut: String,
    pub lignes: Vec<(NaiveDate, String, i32)>,
    pub transmission: Option<String>,
}

fn libelle_statut(s: &str) -> &'static str {
    match s {
        "valide" => "Validé par la direction",
        "emis" => "Transmis",
        _ => "Non validé",
    }
}

fn libelle_periode(p: &str) -> &'static str {
    if p == "matin" {
        "matin"
    } else {
        "après-midi"
    }
}

impl ExportSignalement {
    pub fn csv(&self) -> String {
        let mut s = String::from("\u{feff}eleve;mois;jour;periode;minutes_manquees;seuil;demi_journees_du_mois;statut\r\n");
        let nom = cellule_csv(&self.eleve_nom);
        for (jour, periode, minutes) in &self.lignes {
            s.push_str(&format!(
                "{nom};{};{};{};{};{};{};{}\r\n",
                self.mois.format("%Y-%m"),
                jour.format("%Y-%m-%d"),
                libelle_periode(periode),
                minutes,
                self.seuil,
                self.demi_journees,
                libelle_statut(&self.statut)
            ));
        }
        s
    }

    pub fn pdf(&self) -> Vec<u8> {
        let mut l = vec![
            format!("Signalement d'assiduité — {}", self.mois.format("%m/%Y")),
            "---".to_string(),
            format!("Élève : {}", self.eleve_nom),
            format!(
                "Demi-journées non justifiées dans le mois : {} (seuil : {})",
                self.demi_journees, self.seuil
            ),
            format!("État : {}", libelle_statut(&self.statut)),
        ];
        l.push(match &self.transmission {
            Some(t) => format!("Transmission : {t}"),
            None => "Transmission : pas encore notée".to_string(),
        });
        l.push(String::new());
        l.push("Demi-journées concernées".to_string());
        l.push("---".to_string());
        for (jour, periode, minutes) in &self.lignes {
            l.push(format!(
                "{} — {} — {} min manquées",
                jour.format("%d/%m/%Y"),
                libelle_periode(periode),
                minutes
            ));
        }
        l.push(String::new());
        l.push("Document établi par l'établissement ; la décision et la transmission restent celles de la direction.".to_string());
        let meta = Meta {
            titre: "Signalement d'assiduité".to_string(),
            auteur: "ScolIA".to_string(),
            creation: Some(DateHeure {
                an: self.mois.year().clamp(1, 9999) as u16,
                mois: self.mois.month() as u8,
                jour: 1,
                heure: 0,
                minute: 0,
                seconde: 0,
            }),
        };
        rendre_lignes(meta, "ScolIA — document confidentiel, ne pas diffuser", &l)
    }
}

impl PgEnt {
    /// Recalcule les alertes du mois de `jour` (idempotent). Droit `assiduite.suivre`.
    pub async fn alertes_suivi_recalculer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jour: NaiveDate,
    ) -> Result<BilanRecalcul, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AssiduiteSuivre)
            .await?;
        self.alertes_suivi_recalculer(etab, jour).await
    }

    /// Recalcul sans contrôle de droit : appelé par un service autorisé ou une tâche planifiée.
    pub async fn alertes_suivi_recalculer(
        &self,
        etab: Uuid,
        jour: NaiveDate,
    ) -> Result<BilanRecalcul, EntDbError> {
        let (debut, fin) = bornes(jour);
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let seuils: Option<(i32, i32, i32)> = sqlx::query_as(
            "SELECT seuil_signalement_demi_journees, seuil_absences_repetees, seuil_retards FROM ent_asd_regle
              WHERE etablissement_id = $1 AND valide_du <= $2 ORDER BY valide_du DESC LIMIT 1",
        )
        .bind(etab)
        .bind(fin - chrono::Duration::days(1))
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (s_sig, s_abs, s_ret) = seuils.unwrap_or((4, 3, 5));

        // (nature, seuil, requête des élèves dont les faits justifient l'alerte : eleve_id, valeur)
        let faits: [(&str, i32, &str); 3] = [
            (
                "proche_seuil",
                s_sig,
                "SELECT eleve_id, count(*)::int AS n FROM ent_asd_demi_journee
                  WHERE etablissement_id = $1 AND jour >= $2 AND jour < $3 AND compte AND non_justifiee
                  GROUP BY eleve_id HAVING count(*) >= $4 - 1 AND count(*) < $4",
            ),
            (
                "absences_repetees",
                s_abs,
                "SELECT eleve_id, count(*)::int AS n FROM ent_asd_demi_journee
                  WHERE etablissement_id = $1 AND jour >= $2 AND jour < $3 AND compte AND non_justifiee
                  GROUP BY eleve_id HAVING count(*) >= $4",
            ),
            (
                "retards_repetes",
                s_ret,
                "SELECT eleve_id, count(*)::int AS n FROM ent_asd_retard
                  WHERE etablissement_id = $1 AND jour >= $2 AND jour < $3 AND compte AND annule_le IS NULL
                  GROUP BY eleve_id HAVING count(*) >= $4",
            ),
        ];
        let mut bilan = BilanRecalcul::default();
        for (nature, seuil, requete) in faits {
            let lignes = sqlx::query(requete)
                .bind(etab)
                .bind(debut)
                .bind(fin)
                .bind(seuil)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
            let mut eleves: Vec<Uuid> = Vec::with_capacity(lignes.len());
            for r in &lignes {
                let eleve: Uuid = r.get("eleve_id");
                let n: i32 = r.get("n");
                eleves.push(eleve);
                let res = sqlx::query(
                    "INSERT INTO ent_asd_alerte_suivi (etablissement_id, eleve_id, nature, mois, valeur, seuil)
                     VALUES ($1, $2, $3, $4, $5, $6)
                     ON CONFLICT (etablissement_id, eleve_id, nature, mois) DO UPDATE
                        SET valeur = EXCLUDED.valeur, seuil = EXCLUDED.seuil, modifie_le = now(),
                            etat = CASE WHEN ent_asd_alerte_suivi.etat = 'caduque' THEN 'ouverte' ELSE ent_asd_alerte_suivi.etat END
                      WHERE ent_asd_alerte_suivi.etat <> 'traitee'
                        AND (ent_asd_alerte_suivi.valeur <> EXCLUDED.valeur OR ent_asd_alerte_suivi.seuil <> EXCLUDED.seuil
                             OR ent_asd_alerte_suivi.etat = 'caduque')",
                )
                .bind(etab)
                .bind(eleve)
                .bind(nature)
                .bind(debut)
                .bind(n)
                .bind(seuil)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                bilan.creees_ou_mises_a_jour += res.rows_affected();
            }
            let res = sqlx::query(
                "UPDATE ent_asd_alerte_suivi SET etat = 'caduque', modifie_le = now()
                  WHERE etablissement_id = $1 AND nature = $2 AND mois = $3 AND etat = 'ouverte' AND NOT (eleve_id = ANY($4))",
            )
            .bind(etab)
            .bind(nature)
            .bind(debut)
            .bind(&eleves)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            bilan.rendues_caduques += res.rows_affected();
        }
        tx.commit().await?;
        Ok(bilan)
    }

    /// Alertes du mois de `jour` (ouvertes d'abord). `seulement_ouvertes` : la file à traiter. Droit `assiduite.suivre`.
    pub async fn alertes_suivi_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jour: NaiveDate,
        seulement_ouvertes: bool,
    ) -> Result<Vec<AlerteSuiviVue>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AssiduiteSuivre)
            .await?;
        let (debut, _) = bornes(jour);
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let rows = sqlx::query(
            "SELECT a.id, a.eleve_id, a.nature, a.mois, a.valeur, a.seuil, a.etat, a.issue_code,
                    (SELECT trim(e.prenom || ' ' || e.nom) FROM ent_eleve e WHERE e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id) AS eleve_nom
               FROM ent_asd_alerte_suivi a
              WHERE a.etablissement_id = $1 AND a.mois = $2 AND a.etat <> 'caduque' AND ($3 = false OR a.etat = 'ouverte')
              ORDER BY (a.etat = 'ouverte') DESC, a.valeur DESC, a.nature, a.eleve_id",
        )
        .bind(etab)
        .bind(debut)
        .bind(seulement_ouvertes)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        let mut alertes: Vec<AlerteSuiviVue> = rows
            .iter()
            .map(|r| {
                let nature: String = r.get("nature");
                let issue: Option<String> = r.get("issue_code");
                AlerteSuiviVue {
                    id: r.get("id"),
                    eleve_id: r.get("eleve_id"),
                    eleve_nom: r.get::<Option<String>, _>("eleve_nom").unwrap_or_default(),
                    libelle: libelle_nature(&nature).to_string(),
                    nature,
                    mois: r.get("mois"),
                    valeur: r.get("valeur"),
                    seuil: r.get("seuil"),
                    etat: r.get("etat"),
                    issue_libelle: issue.as_deref().map(|i| libelle_issue(i).to_string()),
                    issue_code: issue,
                }
            })
            .collect();
        self.retirer_eleves_caches(etab, acteur, role, &mut alertes, |x| x.eleve_id)
            .await?;
        Ok(alertes)
    }

    /// Traite une alerte ouverte avec une issue de la liste fermée (une seule fois). Droit `assiduite.suivre`.
    pub async fn alerte_suivi_traiter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        t: TraiterAlerte,
    ) -> Result<(), EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AssiduiteSuivre)
            .await?;
        if !ISSUES_ALERTE.contains(&t.issue.as_str()) {
            return Err(EntDbError::SaisieInvalide("issue inconnue"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let res = sqlx::query(
            "UPDATE ent_asd_alerte_suivi SET etat = 'traitee', issue_code = $3, traite_par = $4, traite_le = now(), modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND etat = 'ouverte'",
        )
        .bind(etab)
        .bind(id)
        .bind(&t.issue)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if res.rows_affected() == 0 {
            let existe: Option<(String,)> = sqlx::query_as(
                "SELECT etat FROM ent_asd_alerte_suivi WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            tx.commit().await?;
            return Err(match existe {
                None => EntDbError::Domain(domain_eleve::DomainError::NotFound),
                Some(_) => EntDbError::ConflitDossier("alerte déjà traitée ou caduque"),
            });
        }
        tx.commit().await?;
        Ok(())
    }

    /// Données d'export d'un signalement validé ou émis. Droit `discipline.gerer` (la direction décide, la direction exporte).
    pub async fn signalement_export_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        signalement: Uuid,
    ) -> Result<ExportSignalement, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::DisciplineGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let s = sqlx::query(
            "SELECT s.mois, s.demi_journees, s.seuil, s.statut,
                    (SELECT trim(e.prenom || ' ' || e.nom) FROM ent_eleve e WHERE e.etablissement_id = s.etablissement_id AND e.id = s.eleve_id) AS eleve_nom
               FROM ent_signalement_assiduite s WHERE s.etablissement_id = $1 AND s.id = $2",
        )
        .bind(etab)
        .bind(signalement)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(EntDbError::Domain(domain_eleve::DomainError::NotFound))?;
        let statut: String = s.get("statut");
        if statut != "valide" && statut != "emis" {
            tx.commit().await?;
            return Err(EntDbError::ConflitDossier(
                "seul un signalement validé ou transmis s'exporte",
            ));
        }
        let lignes = sqlx::query(
            "SELECT jour, periode, minutes FROM ent_signalement_assiduite_detail WHERE etablissement_id = $1 AND signalement_id = $2 ORDER BY jour, periode",
        )
        .bind(etab)
        .bind(signalement)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let tr = sqlx::query("SELECT transmis_le, outil_code, reference FROM ent_asd_signalement_transmission WHERE etablissement_id = $1 AND signalement_id = $2")
            .bind(etab)
            .bind(signalement)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await?;
        let transmission = tr.map(|r| {
            let outil: String = r.get("outil_code");
            let le: NaiveDate = r.get("transmis_le");
            let reference: Option<String> = r.get("reference");
            let mut t = format!(
                "transmis le {} par {}",
                le.format("%d/%m/%Y"),
                crate::assiduite_as9::libelle_outil(&outil)
            );
            if let Some(r) = reference.filter(|r| !r.trim().is_empty()) {
                t.push_str(&format!(" (référence {r})"));
            }
            t
        });
        Ok(ExportSignalement {
            eleve_nom: s.get::<Option<String>, _>("eleve_nom").unwrap_or_default(),
            mois: s.get("mois"),
            demi_journees: s.get("demi_journees"),
            seuil: s.get("seuil"),
            statut,
            lignes: lignes
                .iter()
                .map(|r| (r.get("jour"), r.get("periode"), r.get("minutes")))
                .collect(),
            transmission,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_neutralise_les_formules_et_les_guillemets() {
        assert_eq!(cellule_csv("=SOMME(A1)"), "\"'=SOMME(A1)\"");
        assert_eq!(
            cellule_csv("Jean \"JJ\" Dupont"),
            "\"Jean \"\"JJ\"\" Dupont\""
        );
        assert_eq!(cellule_csv("a\nb"), "\"a b\"");
    }

    #[test]
    fn export_csv_et_pdf() {
        let e = ExportSignalement {
            eleve_nom: "Léa Martin".into(),
            mois: NaiveDate::from_ymd_opt(2026, 10, 1).unwrap(),
            demi_journees: 4,
            seuil: 4,
            statut: "emis".into(),
            lignes: vec![(
                NaiveDate::from_ymd_opt(2026, 10, 5).unwrap(),
                "matin".into(),
                120,
            )],
            transmission: Some("transmis le 20/10/2026 par ADESCO".into()),
        };
        let csv = e.csv();
        assert!(csv.starts_with('\u{feff}'));
        assert!(csv.contains("2026-10-05;matin;120;4;4;Transmis"));
        assert!(e.pdf().starts_with(b"%PDF"));
        for n in NATURES_ALERTE {
            assert_ne!(libelle_nature(n), "");
        }
        for i in ISSUES_ALERTE {
            assert_ne!(libelle_issue(i), "");
        }
    }
}
