//! Socle 39 : alerte de convention incomplète à J-7, J-3 et J-1 du départ (STG-216) et désignation d'un référent pour tous les
//! dossiers d'une période qui n'en ont pas (STG-133).

use ent_auth::Action;
use uuid::Uuid;

use crate::documents_signature_repo::jour_etab;
use crate::notif_modules::{notifier_comptes, Avis};
use crate::ref_commun::Acteur;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::stage_repo::ecriture;
use crate::stages_st1::{fin, introuvable, tenant};

#[derive(Debug, Clone, serde::Serialize)]
pub struct ReferentsAffectes {
    pub affectes: usize,
    /// Dossiers laissés sans référent parce que le maximum par référent est atteint.
    pub restants: usize,
}

impl PgEnt {
    pub async fn stages_affecter_referent_for_actor(
        &self,
        a: &Acteur<'_>,
        periode: Uuid,
        referent: Uuid,
    ) -> Result<ReferentsAffectes, EntDbError> {
        let etab = a.etablissement_id;
        self.exiger_stage(etab, a.user_id, a.role, Action::StagesPreparer)
            .await?;
        let mut tx = tenant(self.pool(), etab).await?;
        let existe: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_stage_periode WHERE etablissement_id = $1 AND id = $2)")
            .bind(etab).bind(periode).fetch_one(&mut *tx).await.map_err(ecriture)?;
        if !existe {
            return Err(introuvable());
        }
        let personnel: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_personne p JOIN ent_membership m ON m.user_id = p.user_id AND m.etablissement_id = p.etablissement_id
              WHERE p.etablissement_id = $1 AND p.id = $2 AND p.fusionnee_dans IS NULL AND m.role IN ('prof', 'cpe', 'direction', 'administratif'))")
            .bind(etab).bind(referent).fetch_one(&mut *tx).await.map_err(ecriture)?;
        if !personnel {
            return Err(crate::sante_s1::refus(
                RefusMetier::Invalide,
                "Choisissez un membre du personnel.",
            ));
        }
        let max: Option<i16> = sqlx::query_scalar("SELECT max(max_stagiaires_referent) FROM ent_stage_parametre WHERE etablissement_id = $1")
            .bind(etab).fetch_one(&mut *tx).await.map_err(ecriture)?;
        let deja: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_stage WHERE etablissement_id = $1 AND periode_id = $2 AND referent_personne_id = $3 AND etat <> 'annule'")
            .bind(etab).bind(periode).bind(referent).fetch_one(&mut *tx).await.map_err(ecriture)?;
        let sans: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_stage WHERE etablissement_id = $1 AND periode_id = $2 AND referent_personne_id IS NULL
               AND etat NOT IN ('annule', 'clos') ORDER BY id FOR UPDATE")
            .bind(etab).bind(periode).fetch_all(&mut *tx).await.map_err(ecriture)?;
        let place = max
            .map(|m| (i64::from(m) - deja).max(0) as usize)
            .unwrap_or(sans.len());
        let choisis: Vec<Uuid> = sans.iter().copied().take(place).collect();
        sqlx::query("UPDATE ent_stage SET referent_personne_id = $3, version = version + 1 WHERE etablissement_id = $1 AND id = ANY($2)")
            .bind(etab).bind(&choisis).bind(referent).execute(&mut *tx).await.map_err(ecriture)?;
        // STG-132 : le référent apprend ses nouveaux stagiaires, sans aucun nom dans l'avis.
        if let Some(premier) = choisis.first() {
            let compte: Option<Uuid> = sqlx::query_scalar(
                "SELECT user_id FROM ent_personne WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(referent)
            .fetch_optional(&mut *tx)
            .await
            .map_err(ecriture)?
            .flatten();
            if let Some(compte) = compte {
                let avis = Avis {
                    etablissement_id: etab,
                    kind: "stages.referent_designe",
                    titre: "Vous êtes référent de stage",
                    corps: "Des dossiers de stage vous sont confiés : la liste est dans ScolIA, rubrique Stages.",
                    eleve_id: None,
                    objet_id: periode,
                    cle: format!("stages:referent:{referent}:{premier}"),
                };
                notifier_comptes(&mut tx, &avis, &[compte]).await?;
            }
        }
        fin(tx).await?;
        Ok(ReferentsAffectes {
            affectes: choisis.len(),
            restants: sans.len() - choisis.len(),
        })
    }

    /// STG-216 : à sept, trois puis un jour du départ, le référent et ceux qui préparent les stages sont prévenus des dossiers
    /// dont la convention n'est pas signée.
    pub async fn stages_alerter_incompletes(&self, etab: Uuid) -> Result<u64, EntDbError> {
        let mut tx = tenant(self.pool(), etab).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        let l: Vec<(Uuid, i32, Option<Uuid>)> = sqlx::query_as(
            "SELECT s.id, (s.du - $2::date)::int, p.user_id FROM ent_stage s
               LEFT JOIN ent_personne p ON p.etablissement_id = s.etablissement_id AND p.id = s.referent_personne_id
              WHERE s.etablissement_id = $1 AND s.du - $2::date BETWEEN 1 AND 7 AND s.source <> 'reprise_rust_082'
                AND s.etat IN ('recherche', 'trouve', 'en_preparation', 'a_valider', 'a_corriger', 'a_signer')")
            .bind(etab).bind(jour).fetch_all(&mut *tx).await.map_err(ecriture)?;
        if l.is_empty() {
            fin(tx).await?;
            return Ok(0);
        }
        let preparateurs = self
            .porteurs_du_droit_conn(&mut tx, etab, Action::StagesPreparer)
            .await?;
        let mut total = 0;
        for (stage, reste, referent) in l {
            let palier = match reste {
                ..=1 => 1,
                2..=3 => 3,
                _ => 7,
            };
            let mut comptes = preparateurs.clone();
            comptes.extend(referent);
            let avis = Avis {
                etablissement_id: etab,
                kind: "stages.convention_incomplete",
                titre: "Convention de stage non signée",
                corps: "Un stage commence bientôt et sa convention n'est pas signée : le détail est dans ScolIA, rubrique Stages.",
                eleve_id: None,
                objet_id: stage,
                cle: format!("stages:incomplete:{stage}:{palier}"),
            };
            total += notifier_comptes(&mut tx, &avis, &comptes).await? as u64;
        }
        fin(tx).await?;
        Ok(total)
    }

    pub async fn stages_alertes_incompletes_tache(&self) -> Result<u64, EntDbError> {
        let etabs: Vec<(Uuid,)> = crate::tenant_tx::lire_par_etablissement(
            self.pool(),
            crate::tenant_tx::ContexteSysteme::JobPlanifie("stages_incompletes"),
            "SELECT DISTINCT etablissement_id FROM ent_stage WHERE du BETWEEN now()::date - 1 AND now()::date + 8",
        )
        .await
        .map_err(ecriture)?;
        let borne = crate::service::etablissements_du_test();
        let mut total = 0;
        for (etab,) in etabs {
            if borne.as_ref().is_some_and(|b| !b.contains(&etab)) {
                continue;
            }
            // Un établissement en erreur n'empêche pas les autres.
            match self.stages_alerter_incompletes(etab).await {
                Ok(n) => total += n,
                Err(e) => tracing::warn!(%etab, erreur = %e, "avis de convention non signée"),
            }
        }
        Ok(total)
    }
}
