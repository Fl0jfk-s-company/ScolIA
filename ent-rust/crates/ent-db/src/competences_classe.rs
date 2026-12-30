//! Socle 22 (compétences) : saisie **par cours**. Le professeur choisit son cours, puis positionne ses élèves un par un en un
//! geste (observation rapide, CMP-120) ou valide leurs synthèses de période en une fois (CMP-141).
//!
//! Aucune règle métier nouvelle : chaque écriture passe par `competences_positionner_for_actor` ou
//! `competences_synthese_valider_for_actor`, qui revérifient le droit sur l'élève et la période.

use chrono::NaiveDate;
use ent_auth::{Action, Role};
use ent_types::competences_suivi::{
    BilanSynthesesLotDto, CoursCompetencesDto, EleveCoursDto, LigneSyntheseCoursDto,
    RefusSyntheseDto, SynthesesLotDto,
};
use uuid::Uuid;

use crate::competences_c3::ValiderSynthese;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::sante_s2c::jour_etab;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

/// Un cours dépasse rarement quelques dizaines d'élèves : borne de sécurité d'un envoi en lot.
const LOT_MAX: usize = 200;

impl PgEnt {
    /// Les cours du jour sur lesquels l'acteur enseigne ; la direction les voit tous.
    pub async fn competences_mes_cours_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<CoursCompetencesDto>, EntDbError> {
        let parsed = Role::parse(role);
        if !parsed.is_some_and(|r| r.is_staff()) {
            return Err(EntDbError::Forbidden);
        }
        let direction = matches!(parsed, Some(Role::Admin | Role::Direction));
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour: NaiveDate = jour_etab(&mut tx, etab).await?;
        let lignes: Vec<(Uuid, String, String, Option<Uuid>)> = sqlx::query_as(
            "SELECT c.id, c.libelle, COALESCE(cl.code, g.code, ''), c.matiere_id
               FROM ent_cours c
               LEFT JOIN ent_classe cl ON cl.etablissement_id = c.etablissement_id AND cl.id = c.classe_id
               LEFT JOIN ent_groupe g ON g.etablissement_id = c.etablissement_id AND g.id = c.groupe_id
              WHERE c.etablissement_id = $1 AND c.ouvert_le <= $3 AND (c.ferme_le IS NULL OR c.ferme_le >= $3)
                AND ($4 OR ent_prof_sur_cours($1, c.id, $2, $3, true))
              ORDER BY 3, lower(c.libelle), c.id",
        )
        .bind(etab)
        .bind(acteur)
        .bind(jour)
        .bind(direction)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(lignes
            .into_iter()
            .map(
                |(id, libelle, cible_code, matiere_id)| CoursCompetencesDto {
                    id,
                    libelle,
                    cible_code,
                    matiere_id,
                },
            )
            .collect())
    }

    /// Le cours doit être l'un de ceux de l'acteur : sinon « introuvable », sans dire s'il existe.
    async fn competences_exiger_cours(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cours: Uuid,
    ) -> Result<CoursCompetencesDto, EntDbError> {
        self.competences_mes_cours_for_actor(etab, acteur, role)
            .await?
            .into_iter()
            .find(|c| c.id == cours)
            .ok_or_else(introuvable)
    }

    /// Élèves du cours que l'acteur a le droit d'évaluer (public du jour, classe ou groupe).
    pub async fn competences_cours_eleves_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cours: Uuid,
    ) -> Result<Vec<EleveCoursDto>, EntDbError> {
        self.competences_exiger_cours(etab, acteur, role, cours)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour: NaiveDate = jour_etab(&mut tx, etab).await?;
        let lignes: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT el.id, el.nom, el.prenom
               FROM ent_public_cours_jour($1, $2, $3) p
               JOIN ent_eleve el ON el.etablissement_id = $1 AND el.id = p.eleve_id
              ORDER BY lower(el.nom), lower(el.prenom), el.id",
        )
        .bind(etab)
        .bind(jour)
        .bind(cours)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut out = Vec::with_capacity(lignes.len());
        for (eleve_id, nom, prenom) in lignes {
            if self
                .autoriser_eleve(etab, acteur, role, Action::CompetencesEvaluer, eleve_id)
                .await?
            {
                out.push(EleveCoursDto {
                    eleve_id,
                    nom,
                    prenom,
                });
            }
        }
        Ok(out)
    }

    /// Une ligne par élève du cours : proposition expliquée et synthèse déjà saisie pour la période.
    pub async fn competences_syntheses_cours_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cours: Uuid,
        periode: Uuid,
    ) -> Result<Vec<LigneSyntheseCoursDto>, EntDbError> {
        let matiere = self
            .competences_exiger_cours(etab, acteur, role, cours)
            .await?
            .matiere_id
            .ok_or_else(|| {
                refus(
                    RefusMetier::Invalide,
                    "ce cours n'a pas de matière : il n'a pas de synthèse",
                )
            })?;
        let eleves = self
            .competences_cours_eleves_for_actor(etab, acteur, role, cours)
            .await?;
        let mut out = Vec::with_capacity(eleves.len());
        for e in eleves {
            let prop = self
                .competences_synthese_proposer_for_actor(
                    etab, acteur, role, e.eleve_id, matiere, periode,
                )
                .await?;
            let saisie = self
                .competences_syntheses_for_actor(etab, acteur, role, e.eleve_id, periode)
                .await?
                .into_iter()
                .find(|s| s.matiere_id == matiere);
            out.push(LigneSyntheseCoursDto {
                eleve_id: e.eleve_id,
                nom: e.nom,
                prenom: e.prenom,
                propose: prop.niveau_code,
                explication: prop.explication,
                statut: saisie.as_ref().map(|s| s.statut.clone()),
                niveau_code: saisie.and_then(|s| s.niveau_code),
            });
        }
        Ok(out)
    }

    /// Enregistre les synthèses choisies par le professeur. Chaque élève est traité à part : un refus (période close, droit)
    /// est rendu avec son motif et n'annule pas les autres.
    pub async fn competences_syntheses_lot_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cours: Uuid,
        lot: SynthesesLotDto,
    ) -> Result<BilanSynthesesLotDto, EntDbError> {
        let matiere = self
            .competences_exiger_cours(etab, acteur, role, cours)
            .await?
            .matiere_id
            .ok_or_else(|| {
                refus(
                    RefusMetier::Invalide,
                    "ce cours n'a pas de matière : il n'a pas de synthèse",
                )
            })?;
        if lot.lignes.is_empty() || lot.lignes.len() > LOT_MAX {
            return Err(refus(RefusMetier::Invalide, "choisissez de 1 à 200 élèves"));
        }
        let publics: std::collections::HashSet<Uuid> = self
            .competences_cours_eleves_for_actor(etab, acteur, role, cours)
            .await?
            .into_iter()
            .map(|e| e.eleve_id)
            .collect();
        let mut bilan = BilanSynthesesLotDto::default();
        for l in lot.lignes {
            if !publics.contains(&l.eleve_id) {
                bilan.refus.push(RefusSyntheseDto {
                    eleve_id: l.eleve_id,
                    motif: "élève hors de ce cours".into(),
                });
                continue;
            }
            let cmd = ValiderSynthese {
                eleve_id: l.eleve_id,
                matiere_id: matiere,
                periode_id: lot.periode_id,
                statut: l.statut,
                niveau: l.niveau,
            };
            match self
                .competences_synthese_valider_for_actor(etab, acteur, role, cmd)
                .await
            {
                Ok(_) => bilan.enregistrees += 1,
                Err(EntDbError::Refus(_, message)) => bilan.refus.push(RefusSyntheseDto {
                    eleve_id: l.eleve_id,
                    motif: message.to_string(),
                }),
                Err(EntDbError::Forbidden) => bilan.refus.push(RefusSyntheseDto {
                    eleve_id: l.eleve_id,
                    motif: "action non autorisée".into(),
                }),
                Err(e) => return Err(e),
            }
        }
        Ok(bilan)
    }
}
