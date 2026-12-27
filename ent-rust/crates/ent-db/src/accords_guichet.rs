//! Socle 18, lot FO3 (suite) — « qui a consenti » et saisie d'une réponse reçue sur papier ou au guichet
//! (`docs/socles/18_FORMULAIRES.md` §10, §21.1 ; réponse du pilote du 2026-11-17 : on retient **G** (guichet confirmé) et
//! **P** (papier contrôlé), le niveau écrit par le canal de la décision ; G0 jamais).
//!
//! * La lecture et la saisie sont réservées à `autorisations.gerer` et journalisées.
//! * La saisie reste la décision **d'un titulaire désigné** (ou du majeur) : sa qualité est calculée comme pour une
//!   réponse en ligne ; l'agent est seulement tracé (`saisie_par_user_id`). Un objet exigeant une preuve S2 est refusé.
//! * Une réponse en ligne plus récente que la date du papier n'est jamais écrasée.
//! * Limite : seul un responsable qui a un compte peut être désigné (la décision porte son compte).

use crate::accords::*;
use crate::accords_service::{introuvable, journaliser, Preuve};
use crate::accords_verifier::{condition_droit_lien, objet_par_code, version_en_cours, ObjetLigne};
use crate::notifications::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

pub const CANAL_PAPIER: &str = "papier";
pub const CANAL_GUICHET: &str = "guichet";

#[derive(Debug, Clone, Serialize)]
pub struct DecisionSuivie {
    pub usage_code: String,
    pub accorde: bool,
    pub canal: String,
    pub decide_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DecideurSuivi {
    /// `None` : responsable sans compte (sa réponse ne peut pas encore être saisie).
    pub user_id: Option<Uuid>,
    pub nom: String,
    pub prenom: String,
    pub decisions: Vec<DecisionSuivie>,
}

#[derive(Debug, Clone, Serialize)]
pub struct UsageSuivi {
    pub code: String,
    pub libelle: String,
    /// Ce que l'établissement peut faire aujourd'hui (verdict du port `verifier`).
    pub verdict: Verdict,
}

#[derive(Debug, Clone, Serialize)]
pub struct SuiviEleve {
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub eleve_prenom: String,
    /// Le majeur (ou jugé capable) décide seul : ses parents ne décident plus.
    pub decide_seul: bool,
    pub version: Option<i32>,
    /// Preuve S2 exigée : aucune saisie par un agent.
    pub saisie_possible: bool,
    pub usages: Vec<UsageSuivi>,
    pub decideurs: Vec<DecideurSuivi>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SaisieAgent {
    pub objet_code: String,
    pub eleve_id: Uuid,
    /// Compte du responsable (ou du majeur) dont on recopie la réponse.
    pub decideur_user_id: Uuid,
    /// `papier` ou `guichet`.
    pub canal: String,
    /// Date portée sur le papier (obligatoire pour `papier`, interdite pour `guichet`).
    #[serde(default)]
    pub date_signature: Option<NaiveDate>,
    /// Version du texte signé ou lu.
    pub version_vue: i32,
    pub usages: Vec<ChoixUsage>,
}

/// Premier jour accepté pour la date d'un papier : le 1er août de l'année de rentrée en cours.
fn debut_de_rentree(jour: NaiveDate) -> NaiveDate {
    let annee = i32::from(crate::accords_fo8::annee_de_rentree(jour));
    NaiveDate::from_ymd_opt(annee, 8, 1).unwrap_or(jour)
}

/// Contrôle du canal et de la date saisis par l'agent. Rend le canal et la date à enregistrer.
pub fn controle_saisie(
    canal: &str,
    date: Option<NaiveDate>,
    jour: NaiveDate,
) -> Result<(&'static str, Option<NaiveDate>), &'static str> {
    match (canal, date) {
        (CANAL_GUICHET, None) => Ok((CANAL_GUICHET, None)),
        (CANAL_GUICHET, Some(_)) => Err("au guichet, la date est celle du jour : ne pas en saisir"),
        (CANAL_PAPIER, None) => Err("date de signature du papier requise"),
        (CANAL_PAPIER, Some(d)) if d > jour => Err("la date de signature est dans le futur"),
        (CANAL_PAPIER, Some(d)) if d < debut_de_rentree(jour) => {
            Err("papier d'une année scolaire passée : faites signer le texte de cette année")
        }
        (CANAL_PAPIER, Some(d)) => Ok((CANAL_PAPIER, Some(d))),
        _ => Err("canal inconnu (papier ou guichet)"),
    }
}

async fn decisions_de(
    conn: &mut PgConnection,
    etab: Uuid,
    objet: Uuid,
    decideur: Uuid,
    eleve: Uuid,
) -> Result<Vec<DecisionSuivie>, EntDbError> {
    let l: Vec<(String, bool, String, DateTime<Utc>)> = sqlx::query_as(
        "SELECT us.code, r.accorde, r.canal, r.decide_le FROM (
            SELECT DISTINCT ON (u.usage_id) u.usage_id, u.accorde, x.canal, x.decide_le
              FROM ent_acc_decision x
              JOIN ent_acc_decision_usage u ON u.decision_id = x.id AND u.etablissement_id = x.etablissement_id
             WHERE x.etablissement_id = $1 AND x.objet_id = $2 AND x.decideur_user_id = $3 AND x.sujet_eleve_id = $4
               AND x.decision <> 'annulee_par_etablissement'
             ORDER BY u.usage_id, x.decide_le DESC, x.id DESC) r
          JOIN ent_acc_usage us ON us.id = r.usage_id AND us.etablissement_id = $1
         ORDER BY us.ordre, us.code",
    )
    .bind(etab)
    .bind(objet)
    .bind(decideur)
    .bind(eleve)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|(usage_code, accorde, canal, decide_le)| DecisionSuivie {
            usage_code,
            accorde,
            canal,
            decide_le,
        })
        .collect())
}

impl PgEnt {
    /// L'élève visé existe et n'est pas caché à cet agent (identité protégée).
    async fn eleve_du_suivi(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<(String, String, bool), EntDbError> {
        if self
            .eleves_caches_au_tiers_conn(&mut *conn, etab, acteur, role, &[eleve_id])
            .await?
            .contains(&eleve_id)
        {
            return Err(introuvable());
        }
        let e: Option<(String, String, bool)> = sqlx::query_as(
            "SELECT nom, prenom, COALESCE(ent_eleve_decide_seul($1, id), false) FROM ent_eleve
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(eleve_id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        e.ok_or_else(introuvable)
    }

    /// « Qui a consenti » : pour un élève et un accord, les décideurs, leur dernière réponse par usage et le verdict.
    pub async fn accords_suivi_eleve(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        objet_code: &str,
        eleve_id: Uuid,
    ) -> Result<SuiviEleve, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AutorisationsGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let o: ObjetLigne = objet_par_code(&mut tx, etab, objet_code)
            .await?
            .ok_or_else(introuvable)?;
        if o.sujet_type != "eleve" {
            return Err(EntDbError::SaisieInvalide(
                "cet accord n'a pas d'élève pour sujet",
            ));
        }
        let (eleve_nom, eleve_prenom, decide_seul) = self
            .eleve_du_suivi(&mut tx, etab, acteur, role, eleve_id)
            .await?;
        let version = version_en_cours(&mut tx, etab, o.id)
            .await?
            .map(|v| (v.0, v.1));
        let usages: Vec<(String, String)> = match version {
            Some((vid, _)) => sqlx::query_as(
                "SELECT u.code, u.libelle FROM ent_acc_version_usage vu
                   JOIN ent_acc_usage u ON u.etablissement_id = vu.etablissement_id AND u.id = vu.usage_id
                  WHERE vu.etablissement_id = $1 AND vu.version_id = $2 AND NOT u.mission ORDER BY u.ordre, u.code",
            )
            .bind(etab)
            .bind(vid)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?,
            None => Vec::new(),
        };
        let personnes: Vec<(Option<Uuid>, String, String)> = if decide_seul {
            let compte: Option<(Uuid,)> =
                sqlx::query_as("SELECT user_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND eleve_id = $2 LIMIT 1")
                    .bind(etab)
                    .bind(eleve_id)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(db)?;
            vec![(compte.map(|c| c.0), eleve_nom.clone(), eleve_prenom.clone())]
        } else if o.regle == "eleve_seul" {
            Vec::new()
        } else {
            let cond = condition_droit_lien(o.droit_lien_code.as_deref());
            sqlx::query_as(&format!(
                "SELECT DISTINCT l.user_id, p.nom, COALESCE(p.prenom, '')
                   FROM ent_eleve_lien_famille l
                   JOIN ent_personne p ON p.etablissement_id = l.etablissement_id AND p.id = l.personne_id
                  WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND l.autorite_parentale AND {cond}
                  ORDER BY p.nom, 3"
            ))
            .bind(etab)
            .bind(eleve_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?
        };
        let mut decideurs = Vec::new();
        for (user_id, nom, prenom) in personnes {
            let decisions = match user_id {
                Some(u) => decisions_de(&mut tx, etab, o.id, u, eleve_id).await?,
                None => Vec::new(),
            };
            decideurs.push(DecideurSuivi {
                user_id,
                nom,
                prenom,
                decisions,
            });
        }
        journaliser(
            &mut tx,
            etab,
            "lecture_detaillee",
            Some(o.id),
            None,
            Some(eleve_id),
            None,
            acteur,
            Some(1),
            Some("suivi_eleve"),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        let mut vus = Vec::with_capacity(usages.len());
        for (code, libelle) in usages {
            let demande = DemandeVerification {
                objet_code: objet_code.to_string(),
                usage_code: code.clone(),
                sujets: vec![Sujet::Eleve(eleve_id)],
                jour: None,
            };
            let verdict = self
                .accords_verifier(etab, &demande)
                .await
                .into_iter()
                .next()
                .map_or(Verdict::Inconnu, |v| v.verdict);
            vus.push(UsageSuivi {
                code,
                libelle,
                verdict,
            });
        }
        Ok(SuiviEleve {
            eleve_id,
            eleve_nom,
            eleve_prenom,
            decide_seul,
            version: version.map(|v| v.1),
            saisie_possible: o.actif && version.is_some() && o.preuve_min != "S2",
            usages: vus,
            decideurs,
        })
    }

    /// Recopie la réponse qu'un responsable a donnée sur papier ou au guichet. La décision est la sienne (qualité
    /// calculée) ; l'agent, le canal et la date du papier sont tracés.
    pub async fn accords_saisir_agent(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        s: SaisieAgent,
    ) -> Result<MaDecision, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AutorisationsGerer)
            .await?;
        if s.decideur_user_id == acteur {
            return Err(EntDbError::SaisieInvalide(
                "votre propre réponse se donne en ligne, pas par saisie",
            ));
        }
        let jour = self.aujourdhui_etablissement(etab).await?;
        let (canal, date_papier) = controle_saisie(&s.canal, s.date_signature, jour)
            .map_err(EntDbError::SaisieInvalide)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let o = objet_par_code(&mut tx, etab, &s.objet_code)
            .await?
            .ok_or_else(introuvable)?;
        if o.sujet_type != "eleve" {
            return Err(EntDbError::SaisieInvalide(
                "cet accord n'a pas d'élève pour sujet",
            ));
        }
        if o.preuve_min == "S2" {
            return Err(EntDbError::ConflitDossier(
                "cet accord exige la signature du responsable lui-même",
            ));
        }
        self.eleve_du_suivi(&mut tx, etab, acteur, role, s.eleve_id)
            .await?;
        let version = version_en_cours(&mut tx, etab, o.id)
            .await?
            .ok_or(EntDbError::ConflitDossier("aucune version publiée"))?;
        if version.1 != s.version_vue {
            return Err(EntDbError::ConflitDossier(
                "le texte a changé : faites signer la version en cours",
            ));
        }
        if let Some(date) = date_papier {
            let derniere: (Option<DateTime<Utc>>,) = sqlx::query_as(
                "SELECT max(decide_le) FROM ent_acc_decision
                  WHERE etablissement_id = $1 AND objet_id = $2 AND decideur_user_id = $3 AND sujet_eleve_id = $4",
            )
            .bind(etab)
            .bind(o.id)
            .bind(s.decideur_user_id)
            .bind(s.eleve_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if derniere
                .0
                .is_some_and(|le| domain_eleve::horloge::date_paris(le) > date)
            {
                return Err(EntDbError::ConflitDossier(
                    "ce responsable a répondu depuis la date de ce papier",
                ));
            }
        }
        let saisie = DecisionSaisie {
            objet_code: s.objet_code,
            eleve_id: Some(s.eleve_id),
            usages: s.usages,
        };
        let preuve = Preuve::Agent {
            canal,
            date_papier,
            agent: acteur,
        };
        let (objet, eleve) = (saisie.objet_code.clone(), saisie.eleve_id);
        let (tx, m) = self
            .decider_dans_tx(tx, etab, s.decideur_user_id, saisie, preuve, false, None)
            .await?;
        tx.commit().await.map_err(db)?;
        self.accords_reverifier(etab, &objet, eleve).await;
        Ok(m)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn j(a: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, d).unwrap()
    }

    #[test]
    fn saisie_guichet_et_papier() {
        let jour = j(2026, 12, 26);
        assert_eq!(
            controle_saisie("guichet", None, jour),
            Ok(("guichet", None))
        );
        assert!(controle_saisie("guichet", Some(jour), jour).is_err());
        assert!(controle_saisie("papier", None, jour).is_err());
        assert_eq!(
            controle_saisie("papier", Some(j(2026, 9, 2)), jour),
            Ok(("papier", Some(j(2026, 9, 2))))
        );
        assert_eq!(
            controle_saisie("papier", Some(j(2026, 8, 1)), jour),
            Ok(("papier", Some(j(2026, 8, 1))))
        );
        assert!(controle_saisie("papier", Some(j(2026, 7, 31)), jour).is_err());
        assert!(controle_saisie("papier", Some(j(2026, 12, 27)), jour).is_err());
        assert!(controle_saisie("en_ligne", None, jour).is_err());
    }
}
