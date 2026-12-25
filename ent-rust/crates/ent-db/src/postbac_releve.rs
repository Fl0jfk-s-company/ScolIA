//! Socle 51 : **relevé de notes post-bac** (BTS et CPGE), PDF d'une période de notes (`docs/socles/51_POST_BAC_RELEVE_LIVRAISON.md`).
//!
//! Source unique : le relevé des évaluations publiées (`releve_eleve_for_actor`, mêmes droits et mêmes moyennes que partout ailleurs,
//! CCF des BTS compris) et, pour les CPGE, les notes de colle de la période (dernière version de chaque note, colles `faite`, absences
//! comptées à part et jamais dans la moyenne). Rien n'est stocké : le rendu est déterministe et relu à chaque demande. Ce n'est ni un
//! diplôme, ni une attestation descriptive (PBA3-b), ni un relevé officiel de jury.
//! Droit : celui de lire les attestations de l'étudiant (`postbac.credits`, l'étudiant, le responsable d'un mineur).

use crate::internat_nuit::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use crate::voyages_pdf::{rendre, Bloc};
use domain_eleve::DomainError;
use ent_types::evaluations::ReleveEleveDto;
use sqlx::Row;
use uuid::Uuid;

/// Colles notées d'une matière sur la période.
#[derive(Debug, Clone, PartialEq)]
pub struct ColleMatiere {
    pub matiere: String,
    /// Notes en centièmes de point (sur 20), dans l'ordre chronologique.
    pub notes_centiemes: Vec<i64>,
    pub absences: u32,
}

/// Moyenne en centièmes, arrondie au plus proche (demi vers le haut), sans flottant.
pub fn moyenne_centiemes(notes: &[i64]) -> Option<i64> {
    if notes.is_empty() {
        return None;
    }
    let n = notes.len() as i64;
    Some((notes.iter().sum::<i64>() * 2 + n) / (2 * n))
}

fn fr(centiemes: i64) -> String {
    format!("{},{:02}", centiemes / 100, centiemes % 100)
}

fn fr_f(v: Option<f64>) -> String {
    v.map_or("—".to_string(), |x| format!("{x:.2}").replace('.', ","))
}

/// Rendu pur du relevé (testable sans base).
pub fn rendre_releve(
    etudiant: &str,
    formation: &str,
    releve: &ReleveEleveDto,
    colles: &[ColleMatiere],
) -> Vec<u8> {
    let p = &releve.periode;
    let mut blocs = vec![
        Bloc::Titre(format!("Relevé de notes — {}", p.libelle)),
        Bloc::Paragraphe(format!("Étudiant : {etudiant}")),
        Bloc::Paragraphe(format!("Formation : {formation}")),
        Bloc::Paragraphe(format!(
            "Période du {} au {}",
            p.date_debut.format("%d/%m/%Y"),
            p.date_fin.format("%d/%m/%Y")
        )),
        Bloc::Espace,
        Bloc::SousTitre("Moyennes par matière".into()),
    ];
    for m in &releve.matieres {
        blocs.push(Bloc::Ligne {
            gauche: m.matiere_libelle.clone(),
            droite: format!("{} / 20", fr_f(m.moyenne)),
            gras: true,
        });
        for e in &m.evaluations {
            let v = e.valeur.map_or(e.statut.clone(), |v| {
                format!("{} / {}", fr_f(Some(v)), fr_f(Some(e.sur)))
            });
            blocs.push(Bloc::Ligne {
                gauche: format!("   {} ({})", e.titre, e.date_devoir.format("%d/%m/%Y")),
                droite: v,
                gras: false,
            });
        }
    }
    if releve.matieres.is_empty() {
        blocs.push(Bloc::Paragraphe(
            "Aucune évaluation publiée sur cette période.".into(),
        ));
    }
    blocs.push(Bloc::Espace);
    blocs.push(Bloc::Ligne {
        gauche: "Moyenne générale".into(),
        droite: format!("{} / 20", fr_f(releve.moyenne_generale)),
        gras: true,
    });
    if !colles.is_empty() {
        blocs.push(Bloc::Espace);
        blocs.push(Bloc::SousTitre("Colles".into()));
        for c in colles {
            let moy = moyenne_centiemes(&c.notes_centiemes).map_or("—".to_string(), fr);
            let detail = c
                .notes_centiemes
                .iter()
                .map(|n| fr(*n))
                .collect::<Vec<_>>()
                .join(" ; ");
            blocs.push(Bloc::Ligne {
                gauche: c.matiere.clone(),
                droite: format!("{moy} / 20"),
                gras: true,
            });
            if !detail.is_empty() {
                blocs.push(Bloc::Paragraphe(format!("   Notes : {detail}")));
            }
            if c.absences > 0 {
                blocs.push(Bloc::Paragraphe(format!(
                    "   Absences en colle : {} (hors moyenne)",
                    c.absences
                )));
            }
        }
    }
    blocs.push(Bloc::Espace);
    blocs.push(Bloc::Paragraphe("Relevé informatif de l'établissement. Il ne vaut ni diplôme, ni attestation, ni relevé officiel de jury.".into()));
    rendre("ScolIA — relevé de notes post-bac", &blocs)
}

impl PgEnt {
    /// PDF du relevé d'un étudiant de BTS ou de CPGE pour une période de notes. Nom de fichier et octets.
    pub async fn postbac_releve_pdf(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        periode_id: Uuid,
    ) -> Result<(String, Vec<u8>), EntDbError> {
        // Même règle que l'attestation : coordination ou direction, l'étudiant lui-même, ou le titulaire d'un étudiant
        // **mineur** à qui les notes sont ouvertes. Un tiers reçoit « introuvable ».
        if self.bts_lecture_exiger(etab, acteur, role).await.is_err() {
            self.bts_eleve_lisible(etab, acteur, role, Some(eleve))
                .await
                .map_err(|_| EntDbError::Domain(DomainError::NotFound))?;
        }
        let releve = self
            .releve_eleve_for_actor(etab, acteur, role, eleve, periode_id)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ident = sqlx::query(
            "SELECT nom, prenom FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(EntDbError::Domain(DomainError::NotFound))?;
        let lignes = sqlx::query(
            "SELECT m.libelle, c.creneau_debut, n.absent, (n.note * 100)::bigint AS centiemes
               FROM (SELECT DISTINCT ON (colle_id) colle_id, absent, note FROM ent_cpge_colle_note
                      WHERE etablissement_id = $1 AND eleve_id = $2 ORDER BY colle_id, version DESC) n
               JOIN ent_cpge_colle c ON c.etablissement_id = $1 AND c.id = n.colle_id
               JOIN ent_matiere m ON m.etablissement_id = c.etablissement_id AND m.id = c.matiere_id
              WHERE c.etat = 'faite' AND c.creneau_debut::date BETWEEN $3 AND $4
              ORDER BY m.libelle, c.creneau_debut",
        )
        .bind(etab)
        .bind(eleve)
        .bind(releve.periode.date_debut)
        .bind(releve.periode.date_fin)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut colles: Vec<ColleMatiere> = Vec::new();
        for l in &lignes {
            let matiere: String = l.get("libelle");
            if colles.last().map(|c| c.matiere != matiere).unwrap_or(true) {
                colles.push(ColleMatiere {
                    matiere,
                    notes_centiemes: Vec::new(),
                    absences: 0,
                });
            }
            let cur = colles.last_mut().expect("poussé juste avant");
            if l.get::<bool, _>("absent") {
                cur.absences += 1;
            } else if let Some(n) = l.get::<Option<i64>, _>("centiemes") {
                cur.notes_centiemes.push(n);
            }
        }
        let etudiant = format!(
            "{} {}",
            ident.get::<String, _>("prenom"),
            ident.get::<String, _>("nom")
        );
        let pdf = rendre_releve(
            &etudiant,
            "Enseignement supérieur en lycée (BTS, CPGE)",
            &releve,
            &colles,
        );
        Ok((
            format!("releve-notes-{eleve}-{}.pdf", releve.periode.code),
            pdf,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use ent_types::evaluations::{PeriodeNotesDto, ReleveEvaluationDto, ReleveMatiereDto};

    fn releve() -> ReleveEleveDto {
        ReleveEleveDto {
            eleve_id: Uuid::nil(),
            periode: PeriodeNotesDto {
                id: Uuid::nil(),
                periode_annee_id: None,
                code: "S1".into(),
                libelle: "Semestre 1".into(),
                date_debut: NaiveDate::from_ymd_opt(2026, 9, 1).unwrap(),
                date_fin: NaiveDate::from_ymd_opt(2027, 1, 31).unwrap(),
                statut: "fermee".into(),
            },
            arrondi: "centieme".into(),
            matieres: vec![ReleveMatiereDto {
                matiere_id: Uuid::nil(),
                matiere_libelle: "Mathématiques".into(),
                moyenne: Some(13.5),
                moyenne_classe: None,
                evaluations: vec![ReleveEvaluationDto {
                    titre: "DS n° 1".into(),
                    date_devoir: NaiveDate::from_ymd_opt(2026, 10, 12).unwrap(),
                    coef: 1.0,
                    sur: 20.0,
                    statut: "note".into(),
                    valeur: Some(13.5),
                }],
            }],
            moyenne_generale: Some(13.5),
        }
    }

    #[test]
    fn moyenne_au_centieme_sans_flottant() {
        assert_eq!(moyenne_centiemes(&[]), None);
        assert_eq!(moyenne_centiemes(&[1000, 1500]), Some(1250));
        assert_eq!(moyenne_centiemes(&[1000, 1001]), Some(1001)); // 1000,5 → demi vers le haut
        assert_eq!(moyenne_centiemes(&[1050, 1100, 1100]), Some(1083));
    }

    #[test]
    fn le_pdf_est_deterministe_accentue_et_porte_les_colles() {
        let colles = vec![ColleMatiere {
            matiere: "Physique".into(),
            notes_centiemes: vec![1200, 1450],
            absences: 1,
        }];
        let a = rendre_releve("Léa Dupont", "CPGE MP", &releve(), &colles);
        let b = rendre_releve("Léa Dupont", "CPGE MP", &releve(), &colles);
        assert_eq!(a, b);
        assert!(a.starts_with(b"%PDF"));
        let texte = ent_pdf::releve::texte(&a);
        for attendu in [
            "Relevé de notes",
            "Semestre 1",
            "Mathématiques",
            "13,50 / 20",
            "Physique",
            "13,25 / 20",
            "Absences en colle : 1",
        ] {
            assert!(texte.contains(attendu), "manque : {attendu}");
        }
    }

    #[test]
    fn sans_colle_pas_de_section_colles() {
        let a = rendre_releve("Léa Dupont", "BTS SIO", &releve(), &[]);
        assert!(!ent_pdf::releve::texte(&a).contains("Colles"));
    }
}
