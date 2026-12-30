//! Socle 44, lot RM9 (migration 7492) : entretien préventif récurrent, et passage de fond `materiel.preventif` (demandes
//! d'intervention à l'approche de l'échéance, rappels de fin de convention ou d'assurance).
//!
//! Une seule demande par échéance ; aucune tant que la précédente n'est pas traitée. La demande est au nom de l'auteur du plan.

use chrono::{Duration, NaiveDate};
use ent_types::materiel_conventions::*;
use sqlx::FromRow;
use uuid::Uuid;

use crate::materiel_conventions::{reglage_tx, KIND_FIN};
use crate::notif_modules::{notifier_comptes, Avis};
use crate::ref_commun::{conflit, db, introuvable, invalide, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::voyages_repo::{texte, texte_opt, tx};

pub const KIND_PREVENTIF: &str = "materiel.preventif";

/// Première échéance strictement postérieure au jour, au rythme du plan.
pub fn suivante(echeance: NaiveDate, periode: i32, jour: NaiveDate) -> NaiveDate {
    let p = Duration::days(i64::from(periode.max(1)));
    let mut d = echeance + p;
    while d <= jour {
        d += p;
    }
    d
}

#[derive(FromRow)]
struct LignePlan {
    id: Uuid,
    libelle: String,
    bien_id: Option<Uuid>,
    bien_libelle: Option<String>,
    lieu_libelle: Option<String>,
    periodicite_jours: i32,
    prochaine_le: NaiveDate,
    responsable_user_id: Option<Uuid>,
    consigne: Option<String>,
    actif: bool,
    version: i32,
    en_attente: bool,
}

impl PgEnt {
    pub async fn preventif_tableau(
        &self,
        a: &Acteur<'_>,
    ) -> Result<PreventifTableauDto, EntDbError> {
        self.materiel_gerer(a).await?;
        let etab = a.etablissement_id;
        let mut t = tx(self, a).await?;
        let plans = sqlx::query_as::<_, LignePlan>(
            "SELECT p.id, p.libelle, p.bien_id, b.etiquette || ' · ' || b.libelle AS bien_libelle, p.lieu_libelle, p.periodicite_jours, \
                p.prochaine_le, p.responsable_user_id, p.consigne, p.actif, p.version, \
                EXISTS (SELECT 1 FROM ent_materiel_conventions_preventif_passage x JOIN ent_materiel_intervention i \
                    ON i.etablissement_id = x.etablissement_id AND i.id = x.intervention_id \
                  WHERE x.etablissement_id = p.etablissement_id AND x.preventif_id = p.id AND i.etat IN ('ouverte', 'en_cours')) AS en_attente \
             FROM ent_materiel_conventions_preventif p \
             LEFT JOIN ent_materiel_bien b ON b.etablissement_id = p.etablissement_id AND b.id = p.bien_id \
             WHERE p.etablissement_id = $1 ORDER BY p.actif DESC, p.prochaine_le LIMIT 500",
        )
        .bind(etab)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let biens: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT id, etiquette || ' · ' || libelle FROM ent_materiel_bien WHERE etablissement_id = $1 AND etat <> 'reforme' \
              ORDER BY etiquette LIMIT 1000",
        )
        .bind(etab)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let personnes: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT DISTINCT m.user_id, COALESCE(u.display_name, 'Compte sans nom') AS nom FROM ent_membership m \
               JOIN ent_user u ON u.id = m.user_id \
              WHERE m.etablissement_id = $1 AND m.role NOT IN ('parent', 'eleve') AND COALESCE(m.etat, 'ouvert') = 'ouvert' \
              ORDER BY nom LIMIT 1000",
        )
        .bind(etab)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        let choix = |l: Vec<(Uuid, String)>| -> Vec<ConventionsChoixDto> {
            l.into_iter()
                .map(|(id, libelle)| ConventionsChoixDto { id, libelle })
                .collect()
        };
        Ok(PreventifTableauDto {
            plans: plans
                .into_iter()
                .map(|p| PreventifDto {
                    id: p.id,
                    libelle: p.libelle,
                    bien_id: p.bien_id,
                    bien_libelle: p.bien_libelle,
                    lieu_libelle: p.lieu_libelle,
                    periodicite_jours: p.periodicite_jours,
                    prochaine_le: p.prochaine_le,
                    responsable_user_id: p.responsable_user_id,
                    consigne: p.consigne,
                    actif: p.actif,
                    version: p.version,
                    en_attente: p.en_attente,
                })
                .collect(),
            biens: choix(biens),
            personnes: choix(personnes),
        })
    }

    pub async fn preventif_creer(
        &self,
        a: &Acteur<'_>,
        s: PreventifSaisieDto,
    ) -> Result<(), EntDbError> {
        self.materiel_gerer(a).await?;
        let libelle = texte(&s.libelle, 160)?;
        let lieu = texte_opt(s.lieu_libelle.as_deref(), 120)?;
        let consigne = texte_opt(s.consigne.as_deref(), 600)?;
        if !(1..=3650).contains(&s.periodicite_jours) || (s.bien_id.is_none() && lieu.is_none()) {
            return Err(invalide());
        }
        let etab = a.etablissement_id;
        let mut t = tx(self, a).await?;
        if let Some(b) = s.bien_id {
            let ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_materiel_bien WHERE etablissement_id = $1 AND id = $2)")
                .bind(etab)
                .bind(b)
                .fetch_one(&mut *t)
                .await
                .map_err(db)?;
            if !ok {
                return Err(introuvable());
            }
        }
        if let Some(r) = s.responsable_user_id {
            let ok: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2 AND role NOT IN ('parent', 'eleve') \
                 AND COALESCE(etat, 'ouvert') = 'ouvert' AND (date_fin IS NULL OR date_fin >= ent_aujourdhui_etab($1)))",
            )
            .bind(etab)
            .bind(r)
            .fetch_one(&mut *t)
            .await
            .map_err(db)?;
            if !ok {
                return Err(invalide());
            }
        }
        sqlx::query(
            "INSERT INTO ent_materiel_conventions_preventif (id, etablissement_id, libelle, bien_id, lieu_libelle, periodicite_jours, \
                prochaine_le, responsable_user_id, consigne, cree_par_user_id) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(&libelle)
        .bind(s.bien_id)
        .bind(&lieu)
        .bind(s.periodicite_jours)
        .bind(s.prochaine_le)
        .bind(s.responsable_user_id)
        .bind(&consigne)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn preventif_modifier(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        s: PreventifModifDto,
    ) -> Result<(), EntDbError> {
        self.materiel_gerer(a).await?;
        if !(1..=3650).contains(&s.periodicite_jours) {
            return Err(invalide());
        }
        let mut t = tx(self, a).await?;
        let n = sqlx::query(
            "UPDATE ent_materiel_conventions_preventif SET periodicite_jours = $4, prochaine_le = $5, actif = $6, version = version + 1 \
              WHERE etablissement_id = $1 AND id = $2 AND version = $3",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(s.version)
        .bind(s.periodicite_jours)
        .bind(s.prochaine_le)
        .bind(s.actif)
        .execute(&mut *t)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit());
        }
        t.commit().await.map_err(db)?;
        Ok(())
    }

    /// Passage d'un établissement : rend le nombre de demandes créées. Rejouable.
    #[allow(clippy::type_complexity)]
    pub(crate) async fn preventif_passage_a(
        &self,
        etab: Uuid,
        jour: NaiveDate,
    ) -> Result<usize, EntDbError> {
        let mut t = crate::tenant_tx::TenantTx::begin(self.pool(), etab)
            .await
            .map_err(db)?;
        let r = reglage_tx(&mut t, etab).await?;
        let dus: Vec<(Uuid, String, Option<Uuid>, Option<String>, i32, NaiveDate, Option<Uuid>, Option<String>, Uuid)> = sqlx::query_as(
            "SELECT p.id, p.libelle, p.bien_id, p.lieu_libelle, p.periodicite_jours, p.prochaine_le, p.responsable_user_id, p.consigne, \
                p.cree_par_user_id FROM ent_materiel_conventions_preventif p \
              WHERE p.etablissement_id = $1 AND p.actif AND p.prochaine_le <= $2 \
                AND NOT EXISTS (SELECT 1 FROM ent_materiel_conventions_preventif_passage x JOIN ent_materiel_intervention i \
                    ON i.etablissement_id = x.etablissement_id AND i.id = x.intervention_id \
                  WHERE x.etablissement_id = p.etablissement_id AND x.preventif_id = p.id AND i.etat IN ('ouverte', 'en_cours')) \
                AND NOT EXISTS (SELECT 1 FROM ent_materiel_conventions_preventif_passage x \
                  WHERE x.etablissement_id = p.etablissement_id AND x.preventif_id = p.id AND x.echeance = p.prochaine_le) \
              ORDER BY p.prochaine_le LIMIT 200 FOR UPDATE OF p SKIP LOCKED",
        )
        .bind(etab)
        .bind(jour + Duration::days(i64::from(r.preventif_anticipation_jours)))
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let n = dus.len();
        for (id, libelle, bien, lieu, periode, echeance, responsable, consigne, auteur) in dus {
            let intervention = Uuid::new_v4();
            let description: String = format!(
                "Entretien préventif : {libelle}, prévu le {}.{}",
                echeance.format("%d/%m/%Y"),
                consigne.map(|c| format!(" {c}")).unwrap_or_default()
            )
            .chars()
            .take(1000)
            .collect();
            sqlx::query(
                "INSERT INTO ent_materiel_intervention (id, etablissement_id, bien_id, lieu_libelle, demandeur_user_id, nature, urgence, description) \
                 VALUES ($1,$2,$3,$4,$5,'besoin','normale',$6)",
            )
            .bind(intervention)
            .bind(etab)
            .bind(bien)
            .bind(&lieu)
            .bind(auteur)
            .bind(&description)
            .execute(&mut *t)
            .await
            .map_err(db)?;
            sqlx::query(
                "INSERT INTO ent_materiel_intervention_suivi (id, etablissement_id, intervention_id, vers_etat, note, par_user_id) \
                 VALUES ($1,$2,$3,'ouverte','Créée par l''entretien préventif',$4)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(intervention)
            .bind(auteur)
            .execute(&mut *t)
            .await
            .map_err(db)?;
            sqlx::query(
                "INSERT INTO ent_materiel_conventions_preventif_passage (etablissement_id, preventif_id, echeance, intervention_id) \
                 VALUES ($1,$2,$3,$4)",
            )
            .bind(etab)
            .bind(id)
            .bind(echeance)
            .bind(intervention)
            .execute(&mut *t)
            .await
            .map_err(db)?;
            sqlx::query("UPDATE ent_materiel_conventions_preventif SET prochaine_le = $3, version = version + 1 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .bind(suivante(echeance, periode, jour))
                .execute(&mut *t)
                .await
                .map_err(db)?;
            if let Some(u) = responsable {
                notifier_comptes(
                    &mut t,
                    &Avis {
                        etablissement_id: etab,
                        kind: KIND_PREVENTIF,
                        titre: "Entretien préventif",
                        corps: &description,
                        eleve_id: None,
                        objet_id: intervention,
                        cle: format!("preventif:{id}:{echeance}"),
                    },
                    &[u],
                )
                .await?;
            }
        }
        // Conventions signées dont la période ou l'assurance se termine.
        let fins: Vec<(Uuid, String, NaiveDate)> = sqlx::query_as(
            "SELECT id, tiers_nom, LEAST(au, COALESCE(assurance_fin, au)) FROM ent_materiel_conventions \
              WHERE etablissement_id = $1 AND etat = 'signee' AND au >= $2 AND LEAST(au, COALESCE(assurance_fin, au)) <= $3 LIMIT 200",
        )
        .bind(etab)
        .bind(jour)
        .bind(jour + Duration::days(i64::from(r.fin_rappel_jours)))
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        if !fins.is_empty() {
            let gestionnaires = self.materiel_gestionnaires(&mut t, etab, jour).await?;
            for (id, tiers, fin) in fins {
                let corps = format!(
                    "Convention avec {tiers} : elle-même ou son assurance se termine le {}.",
                    fin.format("%d/%m/%Y")
                );
                notifier_comptes(
                    &mut t,
                    &Avis {
                        etablissement_id: etab,
                        kind: KIND_FIN,
                        titre: "Mise à disposition de locaux",
                        corps: &corps,
                        eleve_id: None,
                        objet_id: id,
                        cle: format!("convention:{id}:{fin}"),
                    },
                    &gestionnaires,
                )
                .await?;
            }
        }
        t.commit().await.map_err(db)?;
        Ok(n)
    }

    /// Passage de la tâche de fond `materiel.preventif`, établissement par établissement.
    pub async fn preventif_tache(&self) -> Result<usize, EntDbError> {
        let borne = crate::service::etablissements_du_test();
        let mut total = 0;
        for etab in crate::tenant_tx::etablissements_systeme(
            self.pool(),
            crate::tenant_tx::ContexteSysteme::JobPlanifie("materiel_preventif"),
        )
        .await
        .map_err(db)?
        {
            if borne.as_ref().is_some_and(|b| !b.contains(&etab)) {
                continue;
            }
            let jour = self.jour_etablissement(etab).await?;
            match self.preventif_passage_a(etab, jour).await {
                Ok(n) => total += n,
                Err(e) => {
                    tracing::warn!(error = %e, "entretien préventif non exécuté pour un établissement")
                }
            }
        }
        Ok(total)
    }
}
