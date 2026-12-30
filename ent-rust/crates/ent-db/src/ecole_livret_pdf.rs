//! Socle 50 : le livret scolaire du premier degré en PDF. La famille ne reçoit que les périodes visées ; le personnel
//! tient la classe (mêmes droits que la lecture à l'écran).

use ent_pdf::{Align, Colonne, Document, Ligne, Meta, Tableau};
use uuid::Uuid;

use crate::ecole_e3::{
    libelle_domaine, libelle_maitrise, libelle_periode, LigneLivretFamille, LivretFamille,
};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::TenantTx;

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Domain(crate::pg_err::map_sqlx("ecole_livret_pdf", e))
}

/// Le document : un titre, l'élève, puis un tableau par période.
pub(crate) fn rendre(eleve: &str, ecole: &str, periodes: &[LivretFamille]) -> Vec<u8> {
    let mut doc = Document::new(Meta {
        titre: "Livret scolaire".into(),
        auteur: ecole.into(),
        creation: None,
    })
    .avec_en_tete(ecole);
    doc.titre("Livret scolaire du premier degré");
    doc.paragraphe(&format!("Élève : {eleve}"));
    doc.espace(6.0);
    for p in periodes {
        doc.paragraphe(&format!(
            "{} - {} (visé le {})",
            p.annee,
            p.periode,
            p.vise_le.format("%d/%m/%Y")
        ));
        let mut t = Tableau::new(vec![
            Colonne::new("Domaine", 3.0, Align::Gauche),
            Colonne::new("Positionnement", 2.0, Align::Gauche),
        ]);
        for l in &p.domaines {
            t.lignes
                .push(Ligne::new(vec![l.domaine.clone(), l.maitrise.clone()]));
        }
        doc.tableau(&t);
        if let Some(a) = &p.appreciation {
            doc.paragraphe(&format!("Appréciation : {a}"));
        }
        doc.espace(10.0);
    }
    doc.octets()
}

impl PgEnt {
    async fn livret_entete(&self, etab: Uuid, eleve: Uuid) -> Result<(String, String), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<(String, String)> = sqlx::query_as(
            "SELECT btrim(coalesce(e.prenom || ' ', '') || e.nom),
                    COALESCE((SELECT s.libelle FROM public.ent_affectation a
                                JOIN public.ent_classe c ON c.etablissement_id = a.etablissement_id AND c.id = a.classe_id
                                JOIN public.ent_site s ON s.etablissement_id = c.etablissement_id AND s.id = c.site_id
                               WHERE a.etablissement_id = e.etablissement_id AND a.eleve_id = e.id
                               ORDER BY a.date_debut DESC LIMIT 1), 'École')
               FROM public.ent_eleve e WHERE e.etablissement_id = $1 AND e.id = $2",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        r.ok_or(EntDbError::Refus(RefusMetier::Invalide, "élève inconnu"))
    }

    /// Toutes les périodes visées, pour la famille (mêmes droits que la lecture à l'écran).
    pub async fn ecole_livret_famille_pdf_for_actor(
        &self,
        etablissement_id: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Vec<u8>, EntDbError> {
        let periodes = self
            .ecole_livret_famille_for_actor(etablissement_id, acteur, role, eleve_id)
            .await?;
        if periodes.is_empty() {
            return Err(EntDbError::Refus(
                RefusMetier::Conflit,
                "aucune période visée pour le moment",
            ));
        }
        let (nom, ecole) = self.livret_entete(etablissement_id, eleve_id).await?;
        Ok(rendre(&nom, &ecole, &periodes))
    }

    /// Une période visée, pour l'équipe de l'école (à imprimer ou remettre en main propre).
    pub async fn ecole_livret_periode_pdf_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        user_id: Uuid,
        annee_id: Uuid,
        eleve_id: Uuid,
        periode: &str,
    ) -> Result<Vec<u8>, EntDbError> {
        let l = self
            .ecole_livret_lire(etablissement_id, role, user_id, annee_id, eleve_id, periode)
            .await?;
        if !l.vise {
            return Err(EntDbError::Refus(
                RefusMetier::Conflit,
                "la période n'est pas encore visée",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let (annee, vise_le): (String, chrono::DateTime<chrono::Utc>) = sqlx::query_as(
            "SELECT a.libelle, p.visa_le FROM public.ent_ecole_livret_periode p
               JOIN public.ent_annee_scolaire a ON a.etablissement_id = p.etablissement_id AND a.id = p.annee_id
              WHERE p.etablissement_id = $1 AND p.annee_id = $2 AND p.eleve_id = $3 AND p.periode = $4",
        )
        .bind(etablissement_id)
        .bind(annee_id)
        .bind(eleve_id)
        .bind(periode)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        drop(tx);
        let periodes = vec![LivretFamille {
            annee,
            periode: libelle_periode(periode).to_string(),
            vise_le: domain_eleve::heure_paris(vise_le).date(),
            domaines: l
                .positions
                .into_iter()
                .map(|p| LigneLivretFamille {
                    domaine: libelle_domaine(&p.domaine).to_string(),
                    maitrise: libelle_maitrise(&p.maitrise).to_string(),
                })
                .collect(),
            appreciation: l.appreciation,
        }];
        let (nom, ecole) = self.livret_entete(etablissement_id, eleve_id).await?;
        Ok(rendre(&nom, &ecole, &periodes))
    }
}

#[cfg(test)]
mod essais {
    use super::*;

    #[test]
    fn le_pdf_contient_la_periode() {
        let p = vec![LivretFamille {
            annee: "2026-2027".into(),
            periode: "Trimestre 1".into(),
            vise_le: chrono::NaiveDate::from_ymd_opt(2026, 12, 18).unwrap(),
            domaines: vec![LigneLivretFamille {
                domaine: "Français".into(),
                maitrise: "Objectifs atteints".into(),
            }],
            appreciation: Some("Bon trimestre.".into()),
        }];
        assert!(rendre("Léa Martin", "École Sainte-Aurore", &p).starts_with(b"%PDF"));
    }
}
