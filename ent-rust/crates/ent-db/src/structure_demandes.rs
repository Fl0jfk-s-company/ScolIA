//! Demandes de changement d'enseignement ou de classe (STR-100, STR-108, R-S16).
//!
//! * Déposée par le responsable légal d'un élève mineur (autorité parentale, sans interdiction), par l'élève majeur ou
//!   émancipé, ou par le personnel qui gère la structure.
//! * Avis du professeur principal ; décision par `referentiel.gerer`. Une acceptation applique le changement avec les
//!   mêmes règles que la saisie directe : enseignements, ou classe (aperçu des conséquences, puis confirmation).

use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::{Action, Role};
use ent_types::structure_demandes::*;
use serde_json::json;
use uuid::Uuid;

use crate::ref_commun::{conflit, db, introuvable, invalide, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::structure_composition::{ApercuChangementClasse, ChangementClasseSaisie};
use crate::structure_enseignements::{Ajout, Modification, Sortie};
use crate::structure_etab::{journaliser, net};
use crate::tenant_tx::TenantTx;

const AVIS: [&str; 3] = ["favorable", "defavorable", "reserve"];
const SQL: &str = "SELECT d.id, d.eleve_id, e.prenom || ' ' || e.nom, d.nature, oa.libelle, orr.libelle, d.motif,
        d.demandeur_qualite, d.etat, d.avis, d.avis_texte, d.decision_motif, d.effet, d.cree_le
   FROM ent_demande_structure d
   JOIN ent_eleve e ON e.id = d.eleve_id AND e.etablissement_id = d.etablissement_id
   LEFT JOIN ent_offre_enseignement oa ON oa.id = d.offre_ajout_id AND oa.etablissement_id = d.etablissement_id
   LEFT JOIN ent_offre_enseignement orr ON orr.id = d.offre_retrait_id AND orr.etablissement_id = d.etablissement_id";

type Ligne = (
    Uuid,
    Uuid,
    String,
    String,
    Option<String>,
    Option<String>,
    String,
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<NaiveDate>,
    DateTime<Utc>,
);

fn dto(l: Ligne) -> DemandeStructureDto {
    DemandeStructureDto {
        id: l.0,
        eleve_id: l.1,
        eleve_nom: l.2,
        nature: l.3,
        offre_ajout: l.4,
        offre_retrait: l.5,
        motif: l.6,
        demandeur_qualite: l.7,
        etat: l.8,
        avis: l.9,
        avis_texte: l.10,
        decision_motif: l.11,
        effet: l.12,
        cree_le: l.13,
    }
}

impl PgEnt {
    async fn demande_structure_annee(&self, etab: Uuid) -> Result<Uuid, EntDbError> {
        sqlx::query_scalar(
            "SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante",
        )
        .bind(etab)
        .fetch_optional(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
    }

    /// Met les noms des classes et des groupes sur l'aperçu du changement de classe.
    async fn demande_structure_apercu(
        &self,
        etab: Uuid,
        r: ApercuChangementClasse,
    ) -> Result<ApercuDemandeClasseDto, EntDbError> {
        let mut t = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let classes: Vec<(Uuid, String)> =
            sqlx::query_as("SELECT id, libelle FROM ent_classe WHERE etablissement_id = $1")
                .bind(etab)
                .fetch_all(&mut *t)
                .await
                .map_err(db)?;
        let groupes: Vec<(Uuid, String)> =
            sqlx::query_as("SELECT id, libelle FROM ent_groupe WHERE etablissement_id = $1")
                .bind(etab)
                .fetch_all(&mut *t)
                .await
                .map_err(db)?;
        let nom = |l: &[(Uuid, String)], id: Uuid| {
            l.iter().find(|x| x.0 == id).map(|x| x.1.clone()).unwrap_or_default()
        };
        let offre = |id: Uuid| DemandeStructureOffreDto { id, libelle: nom(&groupes, id) };
        Ok(ApercuDemandeClasseDto {
            classe_avant: r.classe_avant.map(|c| nom(&classes, c)),
            classe_apres: nom(&classes, r.classe_apres),
            groupes_quittes: r.groupes_quittes.iter().map(|g| nom(&groupes, *g)).collect(),
            groupes_proposes: r.groupes_proposes.iter().map(|g| offre(*g)).collect(),
            groupes_a_choisir: r
                .groupes_a_choisir
                .iter()
                .map(|c| c.groupes.iter().map(|g| offre(*g)).collect())
                .collect(),
            cours_quittes: r.cours_quittes.len(),
            cours_rejoints: r.cours_rejoints.len(),
            avertissements: r.avertissements,
        })
    }

    /// Qualité sous laquelle l'acteur agit pour cet élève ; « introuvable » sinon (pas d'oracle d'existence).
    async fn demande_structure_qualite(
        &self,
        a: &Acteur<'_>,
        eleve: Uuid,
    ) -> Result<&'static str, EntDbError> {
        let etab = a.etablissement_id;
        let jour = self.aujourdhui_etablissement(etab).await?;
        let majeur = {
            let mut t = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            crate::eleve_photo::majeur_ou_emancipe_tx(&mut t, etab, eleve, jour).await?
        };
        match Role::parse(a.role) {
            Some(Role::Parent)
                if !majeur && self.est_titulaire_autorise(etab, a.user_id, eleve).await? =>
            {
                Ok("famille")
            }
            Some(Role::Eleve)
                if majeur && self.eleve_id_for_compte(etab, a.user_id).await? == Some(eleve) =>
            {
                Ok("eleve")
            }
            Some(Role::Parent | Role::Eleve) => Err(introuvable()),
            _ => {
                self.exiger_referentiel(a, Action::ReferentielGerer).await?;
                // Élève protégé : absent pour un agent qui n'a pas accès à sa fiche.
                self.exiger_eleve_visible(etab, a.user_id, a.role, eleve).await?;
                Ok("personnel")
            }
        }
    }

    pub async fn demande_structure_contexte(
        &self,
        a: &Acteur<'_>,
        eleve: Uuid,
    ) -> Result<DemandeStructureContexteDto, EntDbError> {
        self.demande_structure_qualite(a, eleve).await?;
        let etab = a.etablissement_id;
        let annee = self.demande_structure_annee(etab).await?;
        let mut t = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let suivis: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT o.id, o.libelle FROM ent_eleve_enseignement s
               JOIN ent_offre_enseignement o ON o.id = s.offre_id AND o.etablissement_id = s.etablissement_id
              WHERE s.etablissement_id = $1 AND s.eleve_id = $2 AND s.annee_id = $3 AND s.etat IN ('choisi','accepte')
              ORDER BY o.ordre, o.libelle",
        )
        .bind(etab).bind(eleve).bind(annee)
        .fetch_all(&mut *t).await.map_err(db)?;
        // Une offre réservée à d'autres niveaux que celui de l'élève ne lui est pas proposée.
        let offres: Vec<(Uuid, String)> = sqlx::query_as(
            "WITH niveau AS (
                 SELECT c.niveau_id FROM ent_affectation a
                   JOIN ent_classe c ON c.id = a.classe_id AND c.etablissement_id = a.etablissement_id
                  WHERE a.etablissement_id = $1 AND a.eleve_id = $3 AND a.annee_id = $2
                    AND a.date_debut <= $4 AND (a.date_fin IS NULL OR a.date_fin >= $4)
                  ORDER BY a.date_debut DESC LIMIT 1)
             SELECT o.id, o.libelle FROM ent_offre_enseignement o
              WHERE o.etablissement_id = $1 AND o.annee_id = $2 AND o.ferme_le IS NULL AND o.modalite <> 'commun'
                AND (NOT EXISTS (SELECT 1 FROM ent_offre_cible c WHERE c.etablissement_id = $1
                                    AND c.offre_id = o.id AND c.niveau_id IS NOT NULL)
                     OR NOT EXISTS (SELECT 1 FROM niveau WHERE niveau_id IS NOT NULL)
                     OR EXISTS (SELECT 1 FROM ent_offre_cible c JOIN niveau n ON n.niveau_id = c.niveau_id
                                 WHERE c.etablissement_id = $1 AND c.offre_id = o.id)
                     OR EXISTS (SELECT 1 FROM ent_offre_cible c WHERE c.etablissement_id = $1
                                    AND c.offre_id = o.id AND c.mef_id IS NOT NULL))
              ORDER BY o.ordre, o.libelle",
        )
        .bind(etab).bind(annee).bind(eleve).bind(domain_eleve::horloge::jour_paris())
        .fetch_all(&mut *t).await.map_err(db)?;
        let vers = |l: Vec<(Uuid, String)>| {
            l.into_iter()
                .map(|(id, libelle)| DemandeStructureOffreDto { id, libelle })
                .collect::<Vec<_>>()
        };
        let offres = offres
            .into_iter()
            .filter(|o| !suivis.iter().any(|s| s.0 == o.0))
            .collect();
        Ok(DemandeStructureContexteDto {
            suivis: vers(suivis),
            offres: vers(offres),
        })
    }

    pub async fn demande_structure_deposer(
        &self,
        a: &Acteur<'_>,
        s: DemandeStructureSaisie,
    ) -> Result<Uuid, EntDbError> {
        let qualite = self.demande_structure_qualite(a, s.eleve_id).await?;
        let motif = net(Some(&s.motif), 300)?.ok_or_else(invalide)?;
        match s.nature.as_str() {
            "enseignement" if s.offre_ajout_id.is_some() || s.offre_retrait_id.is_some() => {}
            "classe" if s.offre_ajout_id.is_none() && s.offre_retrait_id.is_none() => {}
            _ => return Err(invalide()),
        }
        let ctx = self.demande_structure_contexte(a, s.eleve_id).await?;
        if s.offre_ajout_id
            .is_some_and(|o| !ctx.offres.iter().any(|x| x.id == o))
            || s.offre_retrait_id
                .is_some_and(|o| !ctx.suivis.iter().any(|x| x.id == o))
        {
            return Err(introuvable());
        }
        let etab = a.etablissement_id;
        let annee = self.demande_structure_annee(etab).await?;
        let mut t = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        let ecrit = sqlx::query(
            "INSERT INTO ent_demande_structure (id, etablissement_id, eleve_id, annee_id, nature, offre_ajout_id,
                    offre_retrait_id, motif, demandeur_user_id, demandeur_qualite)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)
             ON CONFLICT (etablissement_id, eleve_id, nature) WHERE etat = 'deposee' DO NOTHING",
        )
        .bind(id).bind(etab).bind(s.eleve_id).bind(annee).bind(&s.nature).bind(s.offre_ajout_id)
        .bind(s.offre_retrait_id).bind(&motif).bind(a.user_id).bind(qualite)
        .execute(&mut *t).await.map_err(db)?
        .rows_affected();
        if ecrit == 0 {
            return Err(conflit());
        }
        journaliser(
            &mut t,
            a,
            "demande_structure",
            &id.to_string(),
            "deposee",
            None,
            Some(json!({ "eleve_id": s.eleve_id, "nature": s.nature })),
        )
        .await?;
        t.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Les demandes de l'année courante : toutes pour la direction ; celles de ses élèves pour le professeur
    /// principal ; celles d'un élève donné pour sa famille ou lui-même.
    pub async fn demandes_structure(
        &self,
        a: &Acteur<'_>,
        eleve: Option<Uuid>,
    ) -> Result<Vec<DemandeStructureDto>, EntDbError> {
        let etab = a.etablissement_id;
        let famille = matches!(Role::parse(a.role), Some(Role::Parent | Role::Eleve));
        let toutes = if famille {
            self.demande_structure_qualite(a, eleve.ok_or_else(invalide)?)
                .await?;
            true
        } else {
            self.exiger_referentiel(a, Action::ReferentielGerer)
                .await
                .is_ok()
        };
        let annee = self.demande_structure_annee(etab).await?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        let l: Vec<Ligne> = sqlx::query_as(&format!(
            "{SQL} WHERE d.etablissement_id = $1 AND d.annee_id = $2 AND ($3::uuid IS NULL OR d.eleve_id = $3)
                AND ($4 OR EXISTS (SELECT 1 FROM ent_service_enseignement se
                      JOIN ent_affectation af ON af.etablissement_id = se.etablissement_id AND af.classe_id = se.classe_id
                     WHERE se.etablissement_id = d.etablissement_id AND se.professeur_principal AND se.prof_user_id = $5
                       AND af.eleve_id = d.eleve_id AND af.date_debut <= $6 AND (af.date_fin IS NULL OR af.date_fin >= $6)))
              ORDER BY (d.etat <> 'deposee'), d.cree_le DESC"
        ))
        .bind(etab).bind(annee).bind(eleve).bind(toutes).bind(a.user_id).bind(jour)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
        .await
        .map_err(db)?;
        let mut v: Vec<DemandeStructureDto> = l.into_iter().map(dto).collect();
        // La demande porte le nom et le motif : un élève protégé en sort pour qui ne voit pas sa fiche.
        self.retirer_eleves_caches(etab, a.user_id, a.role, &mut v, |d| d.eleve_id).await?;
        Ok(v)
    }

    pub async fn demande_structure_avis(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        s: DemandeStructureAvisSaisie,
    ) -> Result<(), EntDbError> {
        if !AVIS.contains(&s.avis.as_str()) {
            return Err(invalide());
        }
        if matches!(Role::parse(a.role), Some(Role::Parent | Role::Eleve)) {
            return Err(EntDbError::Forbidden);
        }
        let texte = net(s.texte.as_deref(), 300)?;
        // Seul le professeur principal de l'élève (ou la direction) voit la demande, donc peut donner un avis.
        if !self
            .demandes_structure(a, None)
            .await?
            .iter()
            .any(|d| d.id == id && d.etat == "deposee")
        {
            return Err(introuvable());
        }
        let etab = a.etablissement_id;
        let mut t = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "UPDATE ent_demande_structure SET avis = $3, avis_texte = $4, avis_par_user_id = $5
              WHERE etablissement_id = $1 AND id = $2 AND etat = 'deposee'",
        )
        .bind(etab)
        .bind(id)
        .bind(&s.avis)
        .bind(&texte)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        journaliser(
            &mut t,
            a,
            "demande_structure",
            &id.to_string(),
            "avis",
            None,
            Some(json!({ "avis": s.avis })),
        )
        .await?;
        t.commit().await.map_err(db)
    }

    pub async fn demande_structure_retirer(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        let etab = a.etablissement_id;
        let eleve: Uuid = sqlx::query_scalar(
            "SELECT eleve_id FROM ent_demande_structure WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        self.demande_structure_qualite(a, eleve).await?;
        let mut t = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_demande_structure SET etat = 'retiree' WHERE etablissement_id = $1 AND id = $2 AND etat = 'deposee'")
            .bind(etab).bind(id).execute(&mut *t).await.map_err(db)?.rows_affected();
        if n == 0 {
            return Err(conflit());
        }
        journaliser(
            &mut t,
            a,
            "demande_structure",
            &id.to_string(),
            "retiree",
            None,
            None,
        )
        .await?;
        t.commit().await.map_err(db)
    }

    pub async fn demande_structure_decider(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        s: DemandeStructureDecisionSaisie,
    ) -> Result<DemandeStructureDecisionDto, EntDbError> {
        self.exiger_referentiel(a, Action::ReferentielGerer).await?;
        let accepter = match s.decision.as_str() {
            "accepter" => true,
            "refuser" => false,
            _ => return Err(invalide()),
        };
        let motif = net(s.motif.as_deref(), 300)?;
        if !accepter && motif.is_none() {
            return Err(invalide());
        }
        let etab = a.etablissement_id;
        type D = (
            Uuid,
            Uuid,
            String,
            Option<Uuid>,
            Option<Uuid>,
            String,
            String,
        );
        let d: D = sqlx::query_as(
            "SELECT eleve_id, annee_id, nature, offre_ajout_id, offre_retrait_id, motif, etat
               FROM ent_demande_structure WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let (eleve, annee, nature, ajout, retrait, motif_demande, etat) = d;
        self.exiger_eleve_visible(etab, a.user_id, a.role, eleve).await?;
        if etat != "deposee" {
            return Err(conflit());
        }
        let effet = match s.effet {
            Some(j) => j,
            None => self.aujourdhui_etablissement(etab).await?,
        };
        if accepter && nature == "enseignement" {
            let m = Modification {
                ajouter: ajout
                    .map(|offre_id| Ajout {
                        offre_id,
                        forcer_capacite: false,
                    })
                    .into_iter()
                    .collect(),
                quitter: retrait
                    .map(|offre_id| Sortie {
                        offre_id,
                        fin_nature: "changement_en_cours_annee".into(),
                        motif: motif_demande,
                    })
                    .into_iter()
                    .collect(),
                effet: Some(effet),
                ..Default::default()
            };
            let r = self
                .structure_enseignements_modifier(a, eleve, annee, m)
                .await?;
            if !r.ecrit {
                return Ok(DemandeStructureDecisionDto {
                    decidee: false,
                    blocages: r
                        .violations
                        .into_iter()
                        .filter(|v| v.bloquant)
                        .map(|v| v.message)
                        .collect(),
                    apercu: None,
                });
            }
        }
        if accepter && nature == "classe" {
            let classe_id = s.classe_id.ok_or_else(invalide)?;
            let r = self
                .structure_eleve_classe_changer(
                    a,
                    ChangementClasseSaisie {
                        eleve_id: eleve,
                        classe_id,
                        date_effet: Some(effet),
                        apercu: s.apercu,
                        entrer_dans: s.entrer_dans.clone(),
                    },
                )
                .await?;
            if s.apercu {
                return Ok(DemandeStructureDecisionDto {
                    decidee: false,
                    blocages: Vec::new(),
                    apercu: Some(self.demande_structure_apercu(etab, r).await?),
                });
            }
        }
        let mut t = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let nouvel = if accepter { "acceptee" } else { "refusee" };
        let n = sqlx::query(
            "UPDATE ent_demande_structure SET etat = $3, decision_motif = $4, decide_par_user_id = $5, decide_le = now(),
                    effet = $6
              WHERE etablissement_id = $1 AND id = $2 AND etat = 'deposee'",
        )
        .bind(etab).bind(id).bind(nouvel).bind(&motif).bind(a.user_id).bind(accepter.then_some(effet))
        .execute(&mut *t).await.map_err(db)?.rows_affected();
        if n == 0 {
            return Err(conflit());
        }
        journaliser(
            &mut t,
            a,
            "demande_structure",
            &id.to_string(),
            nouvel,
            None,
            Some(json!({ "eleve_id": eleve, "effet": accepter.then_some(effet) })),
        )
        .await?;
        t.commit().await.map_err(db)?;
        Ok(DemandeStructureDecisionDto {
            decidee: true,
            blocages: Vec::new(),
            apercu: None,
        })
    }
}
