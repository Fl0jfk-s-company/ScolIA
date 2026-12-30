//! Socle 13, lot D6 « conseil du privé » : dépôt de la brique `discipline` (`13_DISCIPLINE.md` §27.1, S-1301,
//! S-1302, DIS-211 ; migration 2268). Règles pures : `ent_discipline::conseil` et `ent_discipline::procedures`.
//!
//! Dans un établissement privé (sous contrat ou hors contrat), le conseil de discipline est l'instance prévue par le
//! règlement intérieur : il **rend un avis**, la **décision appartient au chef d'établissement**, prise dans un acte
//! distinct qui vise l'avis et **motive tout écart**. Le reste du conseil (membres, séance, composition, convocations
//! au délai du règlement en jours ouvrables ou ouvrés, quorum des membres appelés, votes, procès-verbal) est celui du
//! lot D5, adapté au cadre par `ProfilConseil`. Ce qui relève du public est refusé : conseil départemental, copie au
//! recteur, appel au recteur.
//!
//! Tout accès passe par `TenantTx` (RLS de l'établissement) ; journal et événements dans la transaction du fait.

use crate::discipline_d1::{journaliser, publier};
use crate::discipline_d3::{lire_procedure, Decision, SanctionVue};
use crate::discipline_d5::{
    aujourdhui, classer_tx, controle, exemplaires_decision, exiger_inscrite, lire_seance,
    parties_decision, prononcer_tx, refus, DecisionConseilVue, Prononce, VoteVue, COLONNES_VOTE,
};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use crate::vie_scolaire::db;
use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Action;
use ent_discipline::conseil::bornes;
use ent_discipline::evenements as ev;
use ent_discipline::procedures as rp;
use ent_discipline::regles::{self, Refus};
use ent_discipline::{CadreProcedure, EtatProcedure, EtatSeance, Origine, Sursis};
use serde::Serialize;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

/// Avis du conseil sur une procédure inscrite : la proposition adoptée au vote, ou aucune sanction (motif).
#[derive(Debug, Clone)]
pub struct AvisConseil {
    pub procedure_id: Uuid,
    pub vote_id: Option<Uuid>,
    pub motif_sans_sanction: Option<String>,
}

/// Avis rendu, tel que le chef le lit avant de décider.
#[derive(Debug, Clone, Serialize)]
pub struct AvisVue {
    pub procedure_id: Uuid,
    pub seance_id: Uuid,
    pub seance_numero: String,
    pub rendu_le: NaiveDate,
    /// Proposition adoptée (avec ses comptes, jamais nominatifs) ; `None` : aucune sanction proposée.
    pub vote: Option<VoteVue>,
    pub motif_sans_sanction: Option<String>,
    /// La procédure attend encore la décision du chef.
    pub decision_attendue: bool,
}

/// Décision du chef d'établissement après l'avis du conseil (DIS-211).
#[derive(Debug, Clone)]
pub struct DecisionApresAvis {
    /// Sanction prononcée (toute l'échelle, exclusion définitive comprise) ; `None` : aucune sanction (motif).
    pub sanction: Option<Decision>,
    pub motif_sans_sanction: Option<String>,
    /// Obligatoire quand la décision s'écarte de l'avis (autre sanction, autre durée, sursis différent, sanction
    /// contre un avis sans sanction ou l'inverse) ; joint à la motivation notifiée.
    pub motif_ecart: Option<String>,
    /// En plus du recommandé, une remise en main propre.
    pub remise_main_propre: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct DecisionApresAvisVue {
    pub decision: DecisionConseilVue,
    pub ecart_avis: bool,
}

/// Une décision s'écarte-t-elle de l'avis ? Toute différence de catégorie, de durée ou de sursis compte ; une sanction
/// contre un avis sans sanction aussi, et l'inverse.
pub(crate) fn ecart(avis: Option<&VoteVue>, decision: Option<&Decision>) -> bool {
    match (avis, decision) {
        (None, None) => false,
        (Some(v), Some(d)) => {
            v.categorie != d.categorie.code()
                || v.duree_jours != d.duree_jours
                || v.avec_sursis != (d.sursis != Sursis::Aucun)
        }
        _ => true,
    }
}

/// Dernier avis rendu sur une procédure (la plus récente des séances qui l'ont examinée).
async fn dernier_avis(
    conn: &mut PgConnection,
    etab: Uuid,
    procedure: Uuid,
) -> Result<Option<AvisVue>, EntDbError> {
    let r: Option<(Uuid, String, DateTime<Utc>, Option<Uuid>, Option<String>, String)> = sqlx::query_as(
        "SELECT i.seance_id, s.numero, i.issue_le, i.avis_vote_id, i.avis_motif, p.etat
           FROM ent_dis_seance_procedure i
           JOIN ent_dis_seance s ON s.etablissement_id = i.etablissement_id AND s.id = i.seance_id
           JOIN ent_dis_procedure p ON p.etablissement_id = i.etablissement_id AND p.id = i.procedure_id
          WHERE i.etablissement_id = $1 AND i.procedure_id = $2 AND i.issue = 'avis'
          ORDER BY i.issue_le DESC LIMIT 1",
    )
    .bind(etab)
    .bind(procedure)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let Some((seance_id, seance_numero, issue_le, vote_id, motif, etat)) = r else {
        return Ok(None);
    };
    let vote = match vote_id {
        Some(v) => Some(
            sqlx::query_as::<_, VoteVue>(&format!(
                "SELECT {COLONNES_VOTE} FROM ent_dis_conseil_vote WHERE etablissement_id = $1 AND id = $2"
            ))
            .bind(etab)
            .bind(v)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?,
        ),
        None => None,
    };
    let rendu_le = crate::discipline_d3::jour_local(conn, etab, issue_le).await?;
    Ok(Some(AvisVue {
        procedure_id: procedure,
        seance_id,
        seance_numero,
        rendu_le,
        vote,
        motif_sans_sanction: motif,
        decision_attendue: etat == EtatProcedure::ConseilSaisi.code(),
    }))
}

impl PgEnt {
    /// Avis du conseil consultatif (privé) sur une procédure inscrite à la séance ouverte : la proposition adoptée au
    /// vote, ou aucune sanction (motif). La procédure reste devant le chef, qui décide ensuite.
    pub async fn discipline_conseil_avis_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        seance_id: Uuid,
        cmd: AvisConseil,
    ) -> Result<AvisVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_seance(&mut tx, etab, seance_id, true).await?;
        self.d5_tenir(etab, acteur, role, &s).await?;
        if s.etat() != EtatSeance::Ouverte {
            return Err(refus(Refus::SeanceNonOuverte));
        }
        let p = lire_procedure(&mut tx, etab, cmd.procedure_id, true).await?;
        if p.cadre() == CadreProcedure::Eple {
            return Err(refus(Refus::ConseilDecisionnel));
        }
        let issue: Option<Option<String>> = sqlx::query_scalar(
            "SELECT issue FROM ent_dis_seance_procedure WHERE etablissement_id = $1 AND seance_id = $2 AND procedure_id = $3",
        )
        .bind(etab)
        .bind(s.id)
        .bind(p.id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if issue == Some(Some("avis".to_string())) {
            return Err(refus(Refus::AvisDejaRendu));
        }
        exiger_inscrite(&mut tx, etab, s.id, p.id).await?;
        if p.etat() != EtatProcedure::ConseilSaisi {
            return Err(refus(Refus::ProcedureNonSaisie));
        }
        let (vote_id, motif) = match (cmd.vote_id, cmd.motif_sans_sanction.as_deref()) {
            (Some(v), None) => {
                let adoptee: Option<bool> = sqlx::query_scalar(
                    "SELECT adoptee FROM ent_dis_conseil_vote
                      WHERE etablissement_id = $1 AND id = $2 AND seance_id = $3 AND procedure_id = $4",
                )
                .bind(etab)
                .bind(v)
                .bind(s.id)
                .bind(p.id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
                if adoptee != Some(true) {
                    return Err(refus(Refus::PropositionNonAdoptee));
                }
                (Some(v), None)
            }
            (None, Some(m)) => {
                let m = regles::texte(m, bornes::MOTIF).map_err(refus)?;
                // Contre-revue M1 : pas d'avis « sans sanction » contre une proposition adoptée au vote.
                crate::discipline_d5::exiger_aucune_adoptee(&mut tx, etab, s.id, p.id).await?;
                (None, Some(m))
            }
            _ => return Err(refus(Refus::PropositionNonAdoptee)),
        };
        sqlx::query(
            "UPDATE ent_dis_seance_procedure SET issue = 'avis', issue_le = now(), avis_vote_id = $4, avis_motif = $5
              WHERE etablissement_id = $1 AND seance_id = $2 AND procedure_id = $3 AND issue IS NULL",
        )
        .bind(etab)
        .bind(s.id)
        .bind(p.id)
        .bind(vote_id)
        .bind(motif.as_deref())
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "procedure",
            p.id,
            "conseil_avis",
            Some(acteur),
            Origine::Ecran,
            Some(if vote_id.is_some() {
                "sanction"
            } else {
                "sans_sanction"
            }),
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::CONSEIL_AVIS,
            s.id,
            Some(p.eleve_id),
            json!({ "seance_id": s.id, "procedure_id": p.id, "avec_sanction": vote_id.is_some() }),
            acteur,
        )
        .await?;
        let vue = dernier_avis(&mut tx, etab, p.id)
            .await?
            .ok_or(refus(Refus::AvisManquant))?;
        tx.commit().await.map_err(db)?;
        Ok(vue)
    }

    /// Avis rendu sur une procédure (dernière séance qui l'a examinée).
    pub async fn discipline_avis_procedure_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        procedure_id: Uuid,
    ) -> Result<AvisVue, EntDbError> {
        self.d5_gerer(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        lire_procedure(&mut tx, etab, procedure_id, false).await?;
        let vue = dernier_avis(&mut tx, etab, procedure_id)
            .await?
            .ok_or(refus(Refus::AvisManquant))?;
        tx.commit().await.map_err(db)?;
        Ok(vue)
    }

    /// Décision du chef d'établissement après l'avis du conseil (privé, DIS-211) : sanction contrôlée et motivée de
    /// toute l'échelle, ou aucune sanction ; tout écart avec l'avis est motivé et joint à la motivation. Notifiée par
    /// recommandé (et en main propre sur demande) ; la notification vise l'avis et sa date.
    pub async fn discipline_decider_apres_avis_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        procedure_id: Uuid,
        cmd: DecisionApresAvis,
    ) -> Result<DecisionApresAvisVue, EntDbError> {
        self.d5_gerer(etab, acteur, role).await?;
        self.exiger_action_etab(etab, acteur, role, Action::SanctionsPrononcer)
            .await?;
        crate::discipline_d0::exiger_profil_direction(role)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let p = lire_procedure(&mut tx, etab, procedure_id, true).await?;
        if p.cadre() == CadreProcedure::Eple {
            return Err(refus(Refus::ConseilDecisionnel));
        }
        let avis = dernier_avis(&mut tx, etab, p.id)
            .await?
            .ok_or(refus(Refus::AvisManquant))?;
        if !avis.decision_attendue {
            return Err(refus(Refus::TransitionInterdite));
        }
        let jour = aujourdhui(&mut tx, etab).await?;
        let ecart_avis = ecart(avis.vote.as_ref(), cmd.sanction.as_ref());
        let motif_ecart = if ecart_avis {
            let m = cmd
                .motif_ecart
                .as_deref()
                .map(str::trim)
                .filter(|m| !m.is_empty())
                .ok_or(refus(Refus::EcartAvisNonMotive))?;
            Some(regles::texte(m, bornes::MOTIF).map_err(refus)?)
        } else {
            None
        };
        let parties = parties_decision(&mut tx, etab, p.id).await?;
        let vue = match (cmd.sanction.as_ref(), cmd.motif_sans_sanction.as_deref()) {
            (Some(dec), _) => {
                controle(dec, jour, true)?;
                let mut motivation = rp::motivation(&dec.motivation).map_err(refus)?;
                if let Some(m) = &motif_ecart {
                    motivation = format!("{motivation}\n\nLa présente décision s'écarte de l'avis du conseil de discipline : {m}");
                }
                let (sanction, al, autorite) = prononcer_tx(
                    &mut tx,
                    etab,
                    &p,
                    dec,
                    &motivation,
                    Prononce {
                        instance: "chef_apres_avis",
                        avis: Some((avis.seance_id, avis.rendu_le, ecart_avis)),
                        conseil: false,
                        remise_main_propre: cmd.remise_main_propre,
                    },
                    &parties,
                    jour,
                    acteur,
                )
                .await?;
                DecisionConseilVue {
                    procedure_id: p.id,
                    sanction: Some(sanction),
                    alertes: al,
                    exemplaires: Vec::new(),
                    autorite_a_informer: autorite,
                }
            }
            (None, Some(m)) => {
                let mut motif = regles::texte(m, bornes::MOTIF).map_err(refus)?;
                if let Some(e) = &motif_ecart {
                    motif = format!("{motif} — Écart avec l'avis du conseil : {e}");
                }
                classer_tx(&mut tx, etab, &p, &motif, &parties, acteur).await?;
                DecisionConseilVue {
                    procedure_id: p.id,
                    sanction: None,
                    alertes: Vec::new(),
                    exemplaires: Vec::new(),
                    autorite_a_informer: false,
                }
            }
            (None, None) => return Err(refus(Refus::MotifObligatoire)),
        };
        journaliser(
            &mut tx,
            etab,
            "procedure",
            p.id,
            "decision_apres_avis",
            Some(acteur),
            Origine::Ecran,
            Some(if ecart_avis { "ecart" } else { "conforme" }),
        )
        .await?;
        let sanction_id = vue.sanction.as_ref().map(|x: &SanctionVue| x.id);
        publier(&mut tx, etab, ev::CONSEIL_DECIDE, avis.seance_id, Some(p.eleve_id),
                json!({ "seance_id": avis.seance_id, "procedure_id": p.id, "sanction_id": sanction_id,
                        "apres_avis": true, "ecart_avis": ecart_avis, "autorite_a_informer": false }), acteur).await?;
        let exemplaires = exemplaires_decision(&mut tx, etab, p.id).await?;
        tx.commit().await.map_err(db)?;
        Ok(DecisionApresAvisVue {
            decision: DecisionConseilVue { exemplaires, ..vue },
            ecart_avis,
        })
    }

    /// Procédures dont le conseil a rendu son avis et qui attendent la décision du chef.
    pub async fn discipline_decisions_apres_avis_dues_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<AvisVue>, EntDbError> {
        self.d5_gerer(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT DISTINCT i.procedure_id FROM ent_dis_seance_procedure i
               JOIN ent_dis_procedure p ON p.etablissement_id = i.etablissement_id AND p.id = i.procedure_id
              WHERE i.etablissement_id = $1 AND i.issue = 'avis' AND p.etat = 'conseil_saisi'",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some(a) = dernier_avis(&mut tx, etab, id).await? {
                out.push(a);
            }
        }
        out.sort_by_key(|a| (a.rendu_le, a.procedure_id));
        tx.commit().await.map_err(db)?;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ent_discipline::CategorieSanction;

    fn vote(cat: &str, duree: Option<i16>, sursis: bool) -> VoteVue {
        VoteVue {
            id: Uuid::nil(),
            procedure_id: Uuid::nil(),
            tour: 1,
            categorie: cat.into(),
            duree_jours: duree,
            avec_sursis: sursis,
            proposition: String::new(),
            pour: 3,
            contre: 0,
            blancs_nuls: 0,
            preponderante: false,
            adoptee: true,
        }
    }

    fn dec(cat: CategorieSanction, duree: Option<i16>, sursis: Sursis) -> Decision {
        Decision {
            categorie: cat,
            service: None,
            duree_jours: duree,
            debut: None,
            heures: None,
            sursis,
            sursis_jours: None,
            revocable_jusqu_au: None,
            alternative_proposee: false,
            motivation: String::new(),
        }
    }

    #[test]
    fn ecart_avec_l_avis() {
        let v = vote("exclusion_etablissement", Some(3), false);
        assert!(!ecart(
            Some(&v),
            Some(&dec(
                CategorieSanction::ExclusionEtablissement,
                Some(3),
                Sursis::Aucun
            ))
        ));
        assert!(ecart(
            Some(&v),
            Some(&dec(
                CategorieSanction::ExclusionEtablissement,
                Some(4),
                Sursis::Aucun
            ))
        ));
        assert!(ecart(
            Some(&v),
            Some(&dec(
                CategorieSanction::ExclusionEtablissement,
                Some(3),
                Sursis::Total
            ))
        ));
        assert!(
            ecart(
                Some(&v),
                Some(&dec(CategorieSanction::Blame, None, Sursis::Aucun))
            ),
            "plus clément aussi"
        );
        assert!(ecart(Some(&v), None));
        assert!(ecart(
            None,
            Some(&dec(CategorieSanction::Avertissement, None, Sursis::Aucun))
        ));
        assert!(!ecart(None, None));
    }
}
