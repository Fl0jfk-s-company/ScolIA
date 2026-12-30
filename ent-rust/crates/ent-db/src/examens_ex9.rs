//! Socle 38 examens, lot EX9 : fraude présumée (`38_EXAMENS.md` §11.6 ; EXA-230 à 233, R-EX24, R-EX22). Migration 2768.
//!
//! - **Constat** : par une personne affectée à la salle (ou la gestion), pour un candidat placé dans cette salle. Faits, pièces
//!   saisies, témoins ; épreuve interne : la note est marquée **suspendue**.
//! - **Rapport** : référence et empreinte du procès-verbal (objet immuable du socle 7) ; **contresignature** (ou refus mentionné)
//!   par les autres personnes de la salle. États : constaté → rapporté → clos, sans saut.
//! - **Suites** : décidées par la direction seule, à la clôture, avec un motif. **Aucune sanction n'est proposée ni appliquée
//!   par le système** (R-EX24) ; la procédure disciplinaire reste un geste humain au socle 13.
//! - **Transmission** : on enregistre la *déclaration* de transmission, jamais une transmission réelle (R-EX22).
//! - Les témoins ne sont visibles que de la gestion ; ni les élèves ni les familles n'ont de route sur ce lot.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::examens_ex1::exa_evenement;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const FRAUDE_PRESUMEE: &str = "examens.fraude_presumee";
    pub const FRAUDE_SUITES: &str = "examens.fraude_suites";
    pub const PV_FRAUDE: &str = "examens.pv_fraude";
}

const DECISIONS: [&str; 4] = [
    "maintien",
    "annulation_epreuve",
    "procedure_disciplinaire",
    "sans_suite",
];

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelleFraude {
    pub salle_epreuve_id: Uuid,
    pub candidat_id: Uuid,
    pub incident_id: Option<Uuid>,
    pub constat: String,
    pub pieces_saisies: Option<String>,
    #[serde(default)]
    pub temoins: Vec<Uuid>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RapportFraude {
    pub rapport_ref: String,
    pub empreinte: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SignaturePv {
    #[serde(default)]
    pub refus: bool,
    pub observation: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DecisionFraude {
    /// `maintien`, `annulation_epreuve`, `procedure_disciplinaire` ou `sans_suite`.
    pub decision: String,
    pub motif: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct FraudeVue {
    pub id: Uuid,
    pub epreuve_id: Uuid,
    pub salle_epreuve_id: Uuid,
    pub candidat_id: Uuid,
    pub etat: String,
    pub note_suspendue: bool,
    pub declare_par: Uuid,
    pub declare_le: DateTime<Utc>,
    pub rapporte_le: Option<DateTime<Utc>>,
    pub transmission_declaree_le: Option<DateTime<Utc>>,
    pub decision: Option<String>,
    pub clos_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SignatureVue {
    pub user_id: Uuid,
    pub refus: bool,
    pub observation: Option<String>,
    pub signe_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FraudeDetail {
    pub fraude: FraudeVue,
    pub constat: String,
    pub pieces_saisies: Option<String>,
    pub rapport_ref: Option<String>,
    pub decision_motif: Option<String>,
    pub temoins: Vec<Uuid>,
    pub signatures: Vec<SignatureVue>,
}

fn erreur_garde(e: sqlx::Error) -> EntDbError {
    if let sqlx::Error::Database(d) = &e {
        if d.code().as_deref() == Some("23514") {
            return refus(
                RefusMetier::Conflit,
                "Opération impossible dans l'état actuel de ce dossier de fraude.",
            );
        }
        if d.is_unique_violation() {
            return refus(RefusMetier::Conflit, "Déjà enregistré.");
        }
        if d.is_foreign_key_violation() {
            return introuvable();
        }
    }
    db(e)
}

type LigneFraude = (
    Uuid,
    Uuid,
    Uuid,
    Uuid,
    String,
    bool,
    Uuid,
    DateTime<Utc>,
    Option<DateTime<Utc>>,
    Option<DateTime<Utc>>,
    Option<String>,
    Option<DateTime<Utc>>,
);
const COLS: &str = "id, epreuve_id, salle_epreuve_id, candidat_id, etat, note_suspendue, declare_par, declare_le, rapporte_le, transmission_declaree_le, decision, clos_le";

fn vue(l: LigneFraude) -> FraudeVue {
    FraudeVue {
        id: l.0,
        epreuve_id: l.1,
        salle_epreuve_id: l.2,
        candidat_id: l.3,
        etat: l.4,
        note_suspendue: l.5,
        declare_par: l.6,
        declare_le: l.7,
        rapporte_le: l.8,
        transmission_declaree_le: l.9,
        decision: l.10,
        clos_le: l.11,
    }
}

impl PgEnt {
    /// Déclare une fraude présumée (EXA-230) : gestion ou personne affectée à la salle ; le candidat doit y être placé.
    pub async fn examens_fraude_declarer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: NouvelleFraude,
    ) -> Result<Uuid, EntDbError> {
        let constat = n.constat.trim();
        if constat.is_empty() || constat.chars().count() > 1500 {
            return Err(refus(
                RefusMetier::Invalide,
                "Décrivez les faits constatés en 1500 caractères au plus.",
            ));
        }
        let pieces = n
            .pieces_saisies
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if pieces.is_some_and(|p| p.chars().count() > 600) {
            return Err(refus(
                RefusMetier::Invalide,
                "Pièces saisies : 600 caractères au plus.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.exa_salle_ou_gestion(&mut tx, etab, acteur, role, n.salle_epreuve_id)
            .await?;
        let r: Option<(Uuid, String)> = sqlx::query_as(
            "SELECT s.epreuve_id, se.nature FROM ent_exa_salle s JOIN ent_exa_epreuve e ON e.etablissement_id = s.etablissement_id AND e.id = s.epreuve_id
               JOIN ent_exa_session se ON se.etablissement_id = e.etablissement_id AND se.id = e.session_id
              WHERE s.etablissement_id = $1 AND s.id = $2")
            .bind(etab).bind(n.salle_epreuve_id).fetch_optional(&mut *tx).await.map_err(db)?;
        let (epreuve, nature) = r.ok_or_else(introuvable)?;
        if let Some(i) = n.incident_id {
            let ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_exa_incident WHERE etablissement_id = $1 AND id = $2 AND epreuve_id = $3)")
                .bind(etab).bind(i).bind(epreuve).fetch_one(&mut *tx).await.map_err(db)?;
            if !ok {
                return Err(introuvable());
            }
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_exa_fraude (id, etablissement_id, epreuve_id, salle_epreuve_id, candidat_id, incident_id, constat, pieces_saisies, note_suspendue, declare_par)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)")
            .bind(id).bind(etab).bind(epreuve).bind(n.salle_epreuve_id).bind(n.candidat_id).bind(n.incident_id).bind(constat).bind(pieces)
            .bind(nature == "interne").bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        for t in n.temoins {
            let membre: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2 AND role NOT IN ('parent', 'eleve'))")
                .bind(etab).bind(t).fetch_one(&mut *tx).await.map_err(db)?;
            if !membre {
                return Err(refus(
                    RefusMetier::Invalide,
                    "Un témoin est un membre du personnel.",
                ));
            }
            sqlx::query("INSERT INTO ent_exa_fraude_temoin (id, etablissement_id, fraude_id, user_id, ajoute_par) VALUES ($1, $2, $3, $4, $5) ON CONFLICT DO NOTHING")
                .bind(Uuid::new_v4()).bind(etab).bind(id).bind(t).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        }
        exa_evenement(&mut tx, etab, types::FRAUDE_PRESUMEE, epreuve, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Salle de la fraude, après contrôle d'accès (gestion ou personne de la salle).
    async fn exa_fraude_salle(
        &self,
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(Uuid, Uuid, String, Uuid), EntDbError> {
        let r: Option<(Uuid, Uuid, String, Uuid)> = sqlx::query_as("SELECT epreuve_id, salle_epreuve_id, etat, declare_par FROM ent_exa_fraude WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE")
            .bind(etab).bind(id).fetch_optional(&mut *conn).await.map_err(db)?;
        let Some((epreuve, salle, etat, declarant)) = r else {
            return Err(EntDbError::Forbidden);
        };
        self.exa_salle_ou_gestion(conn, etab, acteur, role, salle)
            .await?;
        Ok((epreuve, salle, etat, declarant))
    }

    /// Remet le rapport (procès-verbal) : constaté → rapporté. Référence et empreinte seulement.
    pub async fn examens_fraude_rapporter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        r: RapportFraude,
    ) -> Result<(), EntDbError> {
        if r.rapport_ref.trim().is_empty()
            || r.rapport_ref.chars().count() > 300
            || r.empreinte.len() != 64
            || !r
                .empreinte
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(refus(
                RefusMetier::Invalide,
                "Référence du rapport ou empreinte invalide.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (epreuve, _, etat, _) = self
            .exa_fraude_salle(&mut tx, etab, acteur, role, id)
            .await?;
        if etat != "constate" {
            return Err(refus(RefusMetier::Conflit, "Le rapport est déjà remis."));
        }
        sqlx::query("UPDATE ent_exa_fraude SET etat = 'rapporte', rapport_ref = $3, rapport_empreinte = $4, rapporte_par = $5, rapporte_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).bind(r.rapport_ref.trim()).bind(&r.empreinte).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        exa_evenement(&mut tx, etab, types::PV_FRAUDE, epreuve, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Contresigne le procès-verbal (ou mentionne un refus) : une personne de la salle autre que le déclarant.
    pub async fn examens_fraude_signer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        s: SignaturePv,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (_, _, etat, declarant) = self
            .exa_fraude_salle(&mut tx, etab, acteur, role, id)
            .await?;
        if declarant == acteur {
            return Err(refus(
                RefusMetier::Conflit,
                "Le déclarant ne contresigne pas son propre procès-verbal.",
            ));
        }
        if etat != "rapporte" {
            return Err(refus(
                RefusMetier::Conflit,
                "Le procès-verbal se contresigne une fois le rapport remis et avant la clôture.",
            ));
        }
        let obs = s
            .observation
            .as_deref()
            .map(str::trim)
            .filter(|o| !o.is_empty());
        if obs.is_some_and(|o| o.chars().count() > 400) {
            return Err(refus(
                RefusMetier::Invalide,
                "Observation : 400 caractères au plus.",
            ));
        }
        sqlx::query("INSERT INTO ent_exa_fraude_signature (id, etablissement_id, fraude_id, user_id, refus, observation) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(Uuid::new_v4()).bind(etab).bind(id).bind(acteur).bind(s.refus).bind(obs).execute(&mut *tx).await.map_err(erreur_garde)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Déclare que le rapport a été transmis au chef de centre (direction). Une déclaration, jamais une preuve de transmission (R-EX22).
    pub async fn examens_fraude_transmission_declarer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.exa_parametrage(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_exa_fraude SET transmission_declaree_par = $3, transmission_declaree_le = now()
                              WHERE etablissement_id = $1 AND id = $2 AND etat IN ('rapporte', 'clos') AND transmission_declaree_le IS NULL")
            .bind(etab).bind(id).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?.rows_affected();
        if n == 0 {
            let existe: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_exa_fraude WHERE etablissement_id = $1 AND id = $2)").bind(etab).bind(id).fetch_one(&mut *tx).await.map_err(db)?;
            return Err(if existe {
                refus(
                    RefusMetier::Conflit,
                    "Rapport non remis, ou transmission déjà déclarée.",
                )
            } else {
                introuvable()
            });
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Décide des suites et clôt (EXA-231) : direction seule, rapport remis, motif obligatoire. Aucune sanction automatique.
    pub async fn examens_fraude_decider_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        d: DecisionFraude,
    ) -> Result<(), EntDbError> {
        self.exa_parametrage(etab, acteur, role).await?;
        if !DECISIONS.contains(&d.decision.as_str()) {
            return Err(refus(RefusMetier::Invalide, "Décision inconnue."));
        }
        let motif = d.motif.trim();
        if motif.is_empty() || motif.chars().count() > 600 {
            return Err(refus(
                RefusMetier::Invalide,
                "Motivez la décision en 600 caractères au plus.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<(Uuid, String)> = sqlx::query_as("SELECT epreuve_id, etat FROM ent_exa_fraude WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE").bind(etab).bind(id).fetch_optional(&mut *tx).await.map_err(db)?;
        let (epreuve, etat) = r.ok_or_else(introuvable)?;
        if etat != "rapporte" {
            return Err(refus(
                RefusMetier::Conflit,
                "Impossible de clore sans rapport remis, ou dossier déjà clos.",
            ));
        }
        sqlx::query("UPDATE ent_exa_fraude SET etat = 'clos', decision = $3, decision_motif = $4, clos_par = $5, clos_le = now(), note_suspendue = false WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).bind(&d.decision).bind(motif).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        exa_evenement(&mut tx, etab, types::FRAUDE_SUITES, epreuve, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Dossiers de fraude d'une épreuve (gestion).
    pub async fn examens_fraudes_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
    ) -> Result<Vec<FraudeVue>, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<LigneFraude> = sqlx::query_as(&format!("SELECT {COLS} FROM ent_exa_fraude WHERE etablissement_id = $1 AND epreuve_id = $2 ORDER BY declare_le DESC, id LIMIT 500"))
            .bind(etab).bind(epreuve).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(vue).collect())
    }

    /// Dossier complet, témoins compris : gestion seulement.
    pub async fn examens_fraude_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<FraudeDetail, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<LigneFraude> = sqlx::query_as(&format!(
            "SELECT {COLS} FROM ent_exa_fraude WHERE etablissement_id = $1 AND id = $2"
        ))
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let l = l.ok_or_else(introuvable)?;
        let (constat, pieces_saisies, rapport_ref, decision_motif): (String, Option<String>, Option<String>, Option<String>) =
            sqlx::query_as("SELECT constat, pieces_saisies, rapport_ref, decision_motif FROM ent_exa_fraude WHERE etablissement_id = $1 AND id = $2").bind(etab).bind(id).fetch_one(&mut *tx).await.map_err(db)?;
        let temoins: Vec<Uuid> = sqlx::query_scalar("SELECT user_id FROM ent_exa_fraude_temoin WHERE etablissement_id = $1 AND fraude_id = $2 ORDER BY ajoute_le, id")
            .bind(etab).bind(id).fetch_all(&mut *tx).await.map_err(db)?;
        let sig: Vec<(Uuid, bool, Option<String>, DateTime<Utc>)> = sqlx::query_as("SELECT user_id, refus, observation, signe_le FROM ent_exa_fraude_signature WHERE etablissement_id = $1 AND fraude_id = $2 ORDER BY signe_le, id")
            .bind(etab).bind(id).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(FraudeDetail {
            fraude: vue(l),
            constat,
            pieces_saisies,
            rapport_ref,
            decision_motif,
            temoins,
            signatures: sig
                .into_iter()
                .map(|(user_id, refus, observation, signe_le)| SignatureVue {
                    user_id,
                    refus,
                    observation,
                    signe_le,
                })
                .collect(),
        })
    }
}
