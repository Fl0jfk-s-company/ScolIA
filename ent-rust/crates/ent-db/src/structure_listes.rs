//! Socle 5, lot S12h (STR-111, STR-112) : listes d'élèves par classe, groupe, cours, enseignement ou
//! régime. Le droit est `structure.gerer` (D-022 : jamais un professeur). Aucune donnée de santé, de
//! dispositif ni de motif ; la liste d'affichage (R-S9) ne sort que le prénom et l'initiale.

use chrono::NaiveDate;
use ent_auth::Action;
use uuid::Uuid;

pub use ent_types::structure_cours::{LigneListeDto as LigneListe, ListeFiltreDto as ListeFiltre};

use crate::ref_commun::{db, introuvable, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::structure_etab::publier;
use crate::structure_etab::structure::aujourdhui;
use crate::tenant_tx::TenantTx;

impl PgEnt {
    pub async fn structure_liste_eleves(
        &self,
        a: &Acteur<'_>,
        f: &ListeFiltre,
    ) -> Result<Vec<LigneListe>, EntDbError> {
        self.exiger_referentiel(a, Action::StructureGerer).await?;
        let e = a.etablissement_id;
        let regime = f.regime.as_deref().map(str::trim).filter(|r| !r.is_empty());
        if f.classe_id.is_none()
            && f.groupe_id.is_none()
            && f.cours_id.is_none()
            && f.offre_id.is_none()
            && regime.is_none()
        {
            return Err(EntDbError::SaisieInvalide(
                "choisissez une classe, un groupe, un cours, un enseignement ou un régime",
            ));
        }
        let mut t = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let debut: Option<NaiveDate> = sqlx::query_scalar(
            "SELECT date_debut FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(e)
        .bind(f.annee_id)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?;
        let debut = debut.ok_or_else(introuvable)?;
        // Année pas encore commencée : la liste de rentrée est celle de son premier jour.
        let jour = aujourdhui(&mut t, e).await?.max(debut);
        let lignes: Vec<(Uuid, String, String, Option<String>, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT el.id, el.nom, el.prenom,
                    (SELECT c.code FROM ent_affectation af
                       JOIN ent_classe c ON c.id = af.classe_id AND c.etablissement_id = af.etablissement_id
                      WHERE af.etablissement_id = $1 AND af.eleve_id = el.id AND af.annee_id = $2
                        AND af.date_debut <= $3 AND (af.date_fin IS NULL OR af.date_fin >= $3)
                      LIMIT 1),
                    el.regime,
                    (SELECT string_agg(o.libelle, ', ' ORDER BY o.ordre, o.libelle)
                       FROM ent_eleve_enseignement s
                       JOIN ent_offre_enseignement o ON o.id = s.offre_id AND o.etablissement_id = s.etablissement_id
                      WHERE s.etablissement_id = $1 AND s.eleve_id = el.id AND s.annee_id = $2 AND s.etat = 'accepte'
                        AND o.modalite IN ('langue_1','langue_2','langue_3','option_obligatoire','option_facultative','specialite'))
               FROM ent_eleve el
              WHERE el.etablissement_id = $1 AND el.status = 'actif'
                AND EXISTS (SELECT 1 FROM ent_affectation af WHERE af.etablissement_id = $1 AND af.eleve_id = el.id
                              AND af.annee_id = $2 AND af.date_debut <= $3 AND (af.date_fin IS NULL OR af.date_fin >= $3))
                AND ($4::uuid IS NULL OR EXISTS (SELECT 1 FROM ent_affectation af WHERE af.etablissement_id = $1
                              AND af.eleve_id = el.id AND af.classe_id = $4 AND af.date_debut <= $3
                              AND (af.date_fin IS NULL OR af.date_fin >= $3)))
                AND ($5::uuid IS NULL OR EXISTS (SELECT 1 FROM ent_affectation af WHERE af.etablissement_id = $1
                              AND af.eleve_id = el.id AND af.groupe_id = $5 AND af.date_debut <= $3
                              AND (af.date_fin IS NULL OR af.date_fin >= $3)))
                AND ($6::uuid IS NULL OR el.id IN (SELECT eleve_id FROM ent_public_cours_jour($1, $3, $6, NULL, NULL)))
                AND ($7::uuid IS NULL OR EXISTS (SELECT 1 FROM ent_eleve_enseignement s WHERE s.etablissement_id = $1
                              AND s.eleve_id = el.id AND s.annee_id = $2 AND s.offre_id = $7 AND s.etat = 'accepte'))
                AND ($8::text IS NULL OR el.regime = $8)
              ORDER BY el.nom, el.prenom, el.id",
        )
        .bind(e)
        .bind(f.annee_id)
        .bind(jour)
        .bind(f.classe_id)
        .bind(f.groupe_id)
        .bind(f.cours_id)
        .bind(f.offre_id)
        .bind(regime)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let ev = publier(
            &mut t,
            a,
            "referentiel.liste_editee",
            f.annee_id,
            serde_json::json!({ "eleves": lignes.len(), "affichage": f.affichage }),
        )
        .await?;
        t.commit().await.map_err(db)?;
        self.diffuser_apres_commit(&[ev]);
        Ok(lignes
            .into_iter()
            .map(|(eleve_id, nom, prenom, classe, regime, enseignements)| {
                if f.affichage {
                    let initiale = nom
                        .chars()
                        .next()
                        .map(|c| format!("{c}."))
                        .unwrap_or_default();
                    LigneListe {
                        eleve_id,
                        nom: initiale,
                        prenom,
                        classe,
                        regime: None,
                        enseignements: None,
                    }
                } else {
                    LigneListe {
                        eleve_id,
                        nom,
                        prenom,
                        classe,
                        regime,
                        enseignements,
                    }
                }
            })
            .collect())
    }
}
