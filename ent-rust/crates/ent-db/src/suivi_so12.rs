//! Socle 36, lot SO12 : **reprise des signalements** de l'application actuelle (SOC-329, SOC-330, CSOC-38, CSOC-49).
//!
//! * Droits stricts : `suivi.psy.saisir` **et** membre actuel du cercle « psy ». Ni la direction, ni l'administrateur, ni la
//!   cellule protection ne voient cette reprise.
//! * Aucun contenu de l'ancien signalement n'arrive au serveur : la page lit le fichier sur le poste. Le serveur ne garde que
//!   l'identifiant d'origine haché, la décision et, le cas échéant, la préoccupation que le psychologue a **rédigée** (SO3,
//!   texte scellé). Rien n'est repris d'office, en particulier le résumé produit par l'IA.
//! * Chaque ouverture, décision, consultation du bilan et procès-verbal est tracé dans `ent_sui_acces`, dans la même
//!   transaction (R-SOC17).

use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use ent_auth::Action;
use ent_types::reprise_suivi::*;
use sha2::{Digest, Sha256};
use uuid::Uuid;

const CERCLE: &str = "psy";

fn empreinte(etab: Uuid, origine: &str) -> String {
    let mut h = Sha256::new();
    h.update(etab.as_bytes());
    h.update(origine.trim().as_bytes());
    h.finalize().iter().map(|o| format!("{o:02x}")).collect()
}

fn origine_valide(origine: &str) -> Result<&str, EntDbError> {
    let o = origine.trim();
    if o.is_empty() || o.chars().count() > 120 {
        return Err(refus("identifiant d'origine inutilisable"));
    }
    Ok(o)
}

impl PgEnt {
    async fn so12_exiger(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<(), EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::SuiviPsySaisir)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let membre: bool = match Self::suivi_agent_de(&mut tx, etab, acteur).await? {
            Some(agent) => sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_sui_cercle_membre WHERE etablissement_id = $1 AND cercle = $2 AND agent_id = $3 AND au IS NULL)",
            )
            .bind(etab)
            .bind(CERCLE)
            .bind(agent)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?,
            None => false,
        };
        tx.commit().await.map_err(db)?;
        if membre {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Le psychologue a ouvert des signalements sur son poste : la lecture est tracée, les décisions déjà prises reviennent.
    pub async fn reprise_suivi_ouvrir(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        origines: &[String],
    ) -> Result<Vec<DecisionLue>, EntDbError> {
        self.so12_exiger(etab, acteur, role).await?;
        if origines.is_empty() || origines.len() > SIGNALEMENTS_MAX {
            return Err(refus("aucun signalement, ou trop à la fois (500 au plus)"));
        }
        let mut par_empreinte = std::collections::HashMap::new();
        for o in origines {
            let o = origine_valide(o)?;
            par_empreinte.insert(empreinte(etab, o), o.to_string());
        }
        let cles: Vec<String> = par_empreinte.keys().cloned().collect();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes: Vec<(
            String,
            String,
            Option<String>,
            chrono::DateTime<chrono::Utc>,
        )> = sqlx::query_as(
            "SELECT origine_empreinte, decision, motif_code, cree_le FROM ent_sui_reprise_nextjs \
             WHERE etablissement_id = $1 AND origine_empreinte = ANY ($2)",
        )
        .bind(etab)
        .bind(&cles)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            CERCLE,
            "reprise_nextjs_ouverture",
            None,
            Some(&format!("{} signalement(s)", par_empreinte.len())),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(lignes
            .into_iter()
            .filter_map(|(e, decision, motif_code, le)| {
                par_empreinte.get(&e).map(|o| DecisionLue {
                    origine_id: o.clone(),
                    decision,
                    motif_code,
                    le,
                })
            })
            .collect())
    }

    /// Enregistre la décision d'un signalement ; une transmission crée la préoccupation dans la même transaction et
    /// dit si quelqu'un a été prévenu ou pourra l'ouvrir (`None` : classé sans suite).
    pub async fn reprise_suivi_decider(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        body: &DecisionBody,
    ) -> Result<Option<bool>, EntDbError> {
        self.so12_exiger(etab, acteur, role).await?;
        let origine = origine_valide(&body.origine_id)?;
        let marque = empreinte(etab, origine);
        let ligne_id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (decision, motif, preoccupation, prevenue) = match &body.choix {
            Choix::SansSuite { motif_code } => {
                if !MOTIFS.iter().any(|(c, _)| c == motif_code) {
                    return Err(refus("motif inconnu"));
                }
                ("sans_suite", Some(motif_code.as_str()), None, None)
            }
            Choix::Preoccupation {
                eleve_id,
                destinataire_cercle,
                danger_immediat,
                texte,
            } => {
                if !self
                    .a_action_etablissement(etab, acteur, role, Action::SuiviPreoccupationSignaler)
                    .await?
                {
                    return Err(EntDbError::Forbidden);
                }
                if !matches!(destinataire_cercle.as_str(), "psy" | "protection") {
                    return Err(refus("destinataire : vous-même ou la cellule protection"));
                }
                let texte = texte.trim();
                if texte.is_empty() || texte.chars().count() > 20_000 {
                    return Err(refus("le texte est vide ou trop long (20 000 caractères)"));
                }
                let agent = if destinataire_cercle == "psy" {
                    Self::suivi_agent_de(&mut tx, etab, acteur).await?
                } else {
                    None
                };
                let id = Uuid::new_v4();
                let prevenue = self
                    .pre_signaler_dans_tx(
                        &mut tx,
                        id,
                        etab,
                        acteur,
                        role,
                        *eleve_id,
                        "direct",
                        Some(ligne_id),
                        destinataire_cercle,
                        agent,
                        *danger_immediat,
                        texte,
                    )
                    .await?;
                ("preoccupation", None, Some(id), Some(prevenue))
            }
        };
        sqlx::query(
            "INSERT INTO ent_sui_reprise_nextjs (id, etablissement_id, origine_empreinte, decision, motif_code, preoccupation_id, decide_par_user_id) \
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(ligne_id)
        .bind(etab)
        .bind(&marque)
        .bind(decision)
        .bind(motif)
        .bind(preoccupation)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => conflit("ce signalement a déjà été traité"),
            _ => db(e),
        })?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            CERCLE,
            "reprise_nextjs_decision",
            Some(ligne_id),
            Some(decision),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(prevenue)
    }

    /// Nombre de décisions et procès-verbaux de destruction.
    pub async fn reprise_suivi_bilan(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<BilanReprise, EntDbError> {
        self.so12_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (transmis, sans_suite): (i64, i64) = sqlx::query_as(
            "SELECT count(*) FILTER (WHERE decision = 'preoccupation'), count(*) FILTER (WHERE decision = 'sans_suite') \
             FROM ent_sui_reprise_nextjs WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let lignes: Vec<(
            i32,
            chrono::NaiveDate,
            String,
            chrono::DateTime<chrono::Utc>,
        )> = sqlx::query_as(
            "SELECT nombre, detruit_le, decide_par, cree_le FROM ent_sui_reprise_destruction \
             WHERE etablissement_id = $1 ORDER BY cree_le, id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            CERCLE,
            "reprise_nextjs_bilan",
            None,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(BilanReprise {
            transmis,
            sans_suite,
            destructions: lignes
                .into_iter()
                .map(
                    |(nombre, detruit_le, decide_par, consigne_le)| Destruction {
                        nombre,
                        detruit_le,
                        decide_par,
                        consigne_le,
                    },
                )
                .collect(),
        })
    }

    /// Consigne la destruction des fichiers d'origine, faite hors de ScolIA.
    pub async fn reprise_suivi_destruction(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        body: &DestructionBody,
    ) -> Result<(), EntDbError> {
        self.so12_exiger(etab, acteur, role).await?;
        let decide_par = body.decide_par.trim();
        if decide_par.is_empty() || decide_par.chars().count() > 120 {
            return Err(refus(
                "indiquez qui a décidé la destruction (120 caractères au plus)",
            ));
        }
        if !(0..=100_000).contains(&body.nombre) {
            return Err(refus("nombre de fichiers détruits inattendu"));
        }
        let jour = self.aujourdhui_etablissement(etab).await?;
        if body.detruit_le > jour {
            return Err(refus("la date de destruction est à venir"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_sui_reprise_destruction (id, etablissement_id, nombre, detruit_le, decide_par, consigne_par_user_id) \
             VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(id)
        .bind(etab)
        .bind(body.nombre)
        .bind(body.detruit_le)
        .bind(decide_par)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            CERCLE,
            "reprise_nextjs_destruction",
            Some(id),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)
    }
}
