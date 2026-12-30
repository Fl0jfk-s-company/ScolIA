//! Socle 38 examens, lot EX14 : certifications Pix, ASSR, ASNS, PSC1 (EXA-360 à 368). Migration 2773.
//!
//! - Un **passage** relie un élève à une certification du référentiel EX1 (`ent_exa_certification_ref`, non archivée) avec son
//!   résultat : réussi, échoué ou absent. Un passage ne se réécrit pas : une erreur s'**annule** (motif obligatoire), puis on saisit
//!   un nouveau passage. Un élève n'a qu'une réussite vivante par certification.
//! - L'**attestation** (référence d'objet du socle 7 et empreinte, jamais le contenu) n'existe que pour une réussite enregistrée et
//!   non annulée ; la garde est aussi en SQL. Une nouvelle version s'ajoute, l'ancienne reste.
//! - Droit : `examens.session_gerer` (secrétariat des examens, direction). Choix par défaut : pas d'action dédiée
//!   `certifications.gerer` dans ce lot (le référentiel reste sous `examens.parametrer`, EX1).
//! - Lecture famille : l'élève et ses titulaires actifs voient leurs passages et attestations, jamais ceux des autres.
//! - Aucun score détaillé, aucune donnée de santé. Rien n'est transmis à un organisme certificateur.

use chrono::{DateTime, NaiveDate, Utc};
use ent_events::{AggregateKind, MetierEventDraft};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::examens_ex12::{lien_avec_eleve, texte_ok};
use crate::outbox::Publier;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const PASSAGE_ENREGISTRE: &str = "certifications.passage_enregistre";
    pub const ATTESTATION_GENEREE: &str = "certifications.attestation_generee";
}

const RESULTATS: [&str; 3] = ["reussi", "echoue", "absent"];

#[derive(Debug, Clone, Deserialize)]
pub struct NouveauPassage {
    pub certification_id: Uuid,
    pub eleve_id: Uuid,
    pub passe_le: NaiveDate,
    pub resultat: String,
    pub niveau: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelleAttestation {
    /// Référence de l'objet immuable (socle 7).
    pub fichier_ref: String,
    /// SHA-256 hexadécimal minuscule du PDF.
    pub empreinte: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PassageVue {
    pub id: Uuid,
    pub certification_id: Uuid,
    pub certification: String,
    pub eleve_id: Uuid,
    pub passe_le: NaiveDate,
    pub resultat: String,
    pub niveau: Option<String>,
    pub annule: bool,
    pub attestation_version: Option<i32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MonPassage {
    pub passage_id: Uuid,
    pub eleve_id: Uuid,
    pub certification: String,
    pub passe_le: NaiveDate,
    pub resultat: String,
    pub niveau: Option<String>,
    pub attestation_id: Option<Uuid>,
    pub attestation_le: Option<DateTime<Utc>>,
}

fn erreur_garde(e: sqlx::Error) -> EntDbError {
    if let sqlx::Error::Database(d) = &e {
        if d.code().as_deref() == Some("23514") {
            return refus(
                RefusMetier::Conflit,
                "Opération impossible dans l'état actuel de ce passage.",
            );
        }
        if d.is_unique_violation() {
            return refus(
                RefusMetier::Conflit,
                "Une réussite est déjà enregistrée pour cet élève et cette certification.",
            );
        }
        if d.is_foreign_key_violation() {
            return introuvable();
        }
    }
    db(e)
}

async fn evenement(
    conn: &mut PgConnection,
    etab: Uuid,
    type_name: &str,
    passage: Uuid,
    eleve: Uuid,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    conn.publier(MetierEventDraft {
        etablissement_id: etab,
        type_name: type_name.to_string(),
        aggregate: AggregateKind::Examen,
        aggregate_id: passage,
        eleve_id: Some(eleve),
        payload: serde_json::json!({ "id": passage }),
        actor_user_id: Some(acteur.to_string()),
    })
    .await?;
    Ok(())
}

impl PgEnt {
    /// EXA-360 : enregistre un passage ; la certification doit exister au référentiel et ne pas être archivée.
    pub async fn examens_certification_passage_enregistrer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: NouveauPassage,
    ) -> Result<Uuid, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        if !RESULTATS.contains(&n.resultat.as_str())
            || n.niveau.as_deref().is_some_and(|s| !texte_ok(s, 40))
        {
            return Err(refus(RefusMetier::Invalide, "Résultat ou niveau invalide."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let actif: Option<bool> = sqlx::query_scalar("SELECT archive_le IS NULL FROM ent_exa_certification_ref WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(n.certification_id).fetch_optional(&mut *tx).await.map_err(db)?;
        match actif {
            None => {
                return Err(refus(
                    RefusMetier::Invalide,
                    "Cette certification n'existe pas au référentiel.",
                ))
            }
            Some(false) => {
                return Err(refus(
                    RefusMetier::Invalide,
                    "Cette certification est archivée.",
                ))
            }
            Some(true) => {}
        }
        let annee: Uuid = sqlx::query_scalar(
            "SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_exa_certification_passage (id, etablissement_id, annee_id, certification_id, eleve_id, passe_le, resultat, niveau, saisi_par) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)")
            .bind(id).bind(etab).bind(annee).bind(n.certification_id).bind(n.eleve_id).bind(n.passe_le).bind(&n.resultat)
            .bind(n.niveau.as_deref().map(str::trim)).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        evenement(
            &mut tx,
            etab,
            types::PASSAGE_ENREGISTRE,
            id,
            n.eleve_id,
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// EXA-361 : annule un passage saisi à tort (motif obligatoire) ; ses attestations ne sont plus générables.
    pub async fn examens_certification_passage_annuler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        motif: String,
    ) -> Result<(), EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        if !texte_ok(&motif, 300) {
            return Err(refus(
                RefusMetier::Invalide,
                "Le motif est obligatoire (300 caractères au plus).",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_exa_certification_passage SET annule_par = $3, annule_le = now(), motif_annulation = $4 WHERE etablissement_id = $1 AND id = $2 AND annule_le IS NULL")
            .bind(etab).bind(id).bind(acteur).bind(motif.trim()).execute(&mut *tx).await.map_err(erreur_garde)?.rows_affected();
        if n == 0 {
            let existe: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_exa_certification_passage WHERE etablissement_id = $1 AND id = $2)")
                .bind(etab).bind(id).fetch_one(&mut *tx).await.map_err(db)?;
            return Err(if existe {
                refus(RefusMetier::Conflit, "Ce passage est déjà annulé.")
            } else {
                introuvable()
            });
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// EXA-362 : les passages (gestion), filtrables par certification ou par élève ; les annulés sont marqués.
    pub async fn examens_certification_passages_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        certification: Option<Uuid>,
        eleve: Option<Uuid>,
    ) -> Result<Vec<PassageVue>, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, String, Uuid, NaiveDate, String, Option<String>, bool, Option<i32>)> = sqlx::query_as(
            "SELECT p.id, p.certification_id, r.libelle, p.eleve_id, p.passe_le, p.resultat, p.niveau, p.annule_le IS NOT NULL,
                    (SELECT max(a.version) FROM ent_exa_certification_attestation a WHERE a.etablissement_id = p.etablissement_id AND a.passage_id = p.id)
               FROM ent_exa_certification_passage p
               JOIN ent_exa_certification_ref r ON r.etablissement_id = p.etablissement_id AND r.id = p.certification_id
              WHERE p.etablissement_id = $1 AND ($2::uuid IS NULL OR p.certification_id = $2) AND ($3::uuid IS NULL OR p.eleve_id = $3)
              ORDER BY p.passe_le DESC, p.id LIMIT 2000")
            .bind(etab).bind(certification).bind(eleve).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(
                    id,
                    certification_id,
                    certification,
                    eleve_id,
                    passe_le,
                    resultat,
                    niveau,
                    annule,
                    attestation_version,
                )| PassageVue {
                    id,
                    certification_id,
                    certification,
                    eleve_id,
                    passe_le,
                    resultat,
                    niveau,
                    annule,
                    attestation_version,
                },
            )
            .collect())
    }

    /// EXA-363 : ajoute une version d'attestation, seulement si la réussite est enregistrée et non annulée.
    pub async fn examens_certification_attestation_generer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        passage: Uuid,
        a: NouvelleAttestation,
    ) -> Result<Uuid, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        if !texte_ok(&a.fichier_ref, 300)
            || a.empreinte.len() != 64
            || !a
                .empreinte
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(refus(
                RefusMetier::Invalide,
                "Référence du fichier ou empreinte invalide.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let p: Option<(Uuid, String, bool)> = sqlx::query_as("SELECT eleve_id, resultat, annule_le IS NOT NULL FROM ent_exa_certification_passage WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE")
            .bind(etab).bind(passage).fetch_optional(&mut *tx).await.map_err(db)?;
        let (eleve, resultat, annule) = p.ok_or_else(introuvable)?;
        if resultat != "reussi" || annule {
            return Err(refus(
                RefusMetier::Conflit,
                "Une attestation n'existe que pour une réussite enregistrée.",
            ));
        }
        let version: i32 = sqlx::query_scalar("SELECT COALESCE(max(version), 0) + 1 FROM ent_exa_certification_attestation WHERE etablissement_id = $1 AND passage_id = $2")
            .bind(etab).bind(passage).fetch_one(&mut *tx).await.map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_exa_certification_attestation (id, etablissement_id, passage_id, version, fichier_ref, empreinte, generee_par) VALUES ($1, $2, $3, $4, $5, $6, $7)")
            .bind(id).bind(etab).bind(passage).bind(version).bind(a.fichier_ref.trim()).bind(&a.empreinte).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        evenement(
            &mut tx,
            etab,
            types::ATTESTATION_GENEREE,
            passage,
            eleve,
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// EXA-364 : l'élève ou un de ses titulaires lit les passages non annulés de l'élève (et la dernière attestation).
    pub async fn examens_mes_certifications_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Vec<MonPassage>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (est_eleve, majeur) = lien_avec_eleve(&mut tx, etab, acteur, role, eleve).await?;
        // Élève majeur ou émancipé : ses résultats ne se lisent plus par ses responsables (comme en EX13).
        if !est_eleve && majeur {
            return Err(introuvable());
        }
        let l: Vec<(Uuid, String, NaiveDate, String, Option<String>, Option<Uuid>, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT p.id, r.libelle, p.passe_le, p.resultat, p.niveau, a.id, a.generee_le
               FROM ent_exa_certification_passage p
               JOIN ent_exa_certification_ref r ON r.etablissement_id = p.etablissement_id AND r.id = p.certification_id
               LEFT JOIN ent_exa_certification_attestation a ON a.etablissement_id = p.etablissement_id AND a.passage_id = p.id
                    AND a.version = (SELECT max(version) FROM ent_exa_certification_attestation WHERE etablissement_id = p.etablissement_id AND passage_id = p.id)
              WHERE p.etablissement_id = $1 AND p.eleve_id = $2 AND p.annule_le IS NULL
              ORDER BY p.passe_le DESC, p.id LIMIT 200")
            .bind(etab).bind(eleve).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(
                    passage_id,
                    certification,
                    passe_le,
                    resultat,
                    niveau,
                    attestation_id,
                    attestation_le,
                )| MonPassage {
                    passage_id,
                    eleve_id: eleve,
                    certification,
                    passe_le,
                    resultat,
                    niveau,
                    attestation_id,
                    attestation_le,
                },
            )
            .collect())
    }
}
