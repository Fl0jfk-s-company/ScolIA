//! Socle 38 examens, lot EX12 : inscriptions nationales (`38_EXAMENS.md` §13.1 à §13.3 ; EXA-320 à 327, RG-X09, R-EX22). Migration 2771.
//!
//! - **Préparation** (secrétariat des examens, direction) : une inscription par élève et par examen national (série, spécialités,
//!   options, langues, EPS) et une **liste de contrôle** avant la saisie dans Cyclades (INE, naissance, série, options manquants).
//! - **États déclarés** (R-EX22, rien n'est transmis à Cyclades, D-029) : « saisie déclarée » → confirmation déposée (référence
//!   d'objet du socle 7 et empreinte, jamais le contenu) → signée → « déposée dans Cyclades » déclarée.
//! - **Signature simple** (RG-X09) : le **candidat** signe ; s'il est **mineur**, **un titulaire** au moins signe aussi (Q-EX10 :
//!   un seul suffit par défaut, les autres titulaires voient l'état) ; le **majeur** signe seul, ses parents n'ont pas la main.
//!   Une signature porte sur **une version** de la confirmation ; une correction qui fait redéposer une confirmation redemande
//!   toutes les signatures.
//! - **Non signées** : liste pour le secrétariat avec la date limite (calendrier EX1, nature `confirmation_limite`), relance ciblée.
//! - **Corrections** : la famille ou le candidat majeur demande une correction (état civil, option, série) ; le secrétariat la traite.
//!
//! Choix par défaut (D-069) : aucun aménagement ni pièce médicale n'est joint (R-EX11) ; le dépôt du PDF lui-même (7), la
//! signature qualifiée et le rappel automatique J-2 (planificateur) sont des lots suivants.

use chrono::{DateTime, NaiveDate, Utc};
use ent_events::{AggregateKind, MetierEventDraft};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::eleve_photo::majeur_ou_emancipe_tx;
use crate::examens_ex1::exa_evenement;
use crate::outbox::Publier;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const SAISIE_DECLAREE: &str = "inscriptions.saisie_declaree";
    pub const CONFIRMATION_A_SIGNER: &str = "inscriptions.confirmation_a_signer";
    pub const CONFIRMATION_SIGNEE: &str = "inscriptions.confirmation_signee";
    pub const RAPPEL_SIGNATURE: &str = "inscriptions.rappel_signature";
    pub const DEPOSEE_CYCLADES: &str = "inscriptions.deposee_cyclades";
}

const EXAMENS: [&str; 7] = [
    "dnb",
    "bac_general",
    "bac_techno",
    "bac_pro",
    "cap",
    "eam",
    "autre",
];
const NATURES_OPTION: [&str; 6] = ["specialite", "option", "lv1", "lv2", "lv3", "eps"];
const NATURES_CORRECTION: [&str; 4] = ["etat_civil", "option", "serie", "autre"];

#[derive(Debug, Clone, Deserialize)]
pub struct OptionInscription {
    pub nature: String,
    pub code: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelleInscription {
    pub eleve_id: Uuid,
    pub examen: String,
    pub serie: Option<String>,
    /// Absente : l'année courante.
    pub annee_id: Option<Uuid>,
    #[serde(default)]
    pub options: Vec<OptionInscription>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelleConfirmation {
    /// Référence de l'objet immuable (socle 7).
    pub fichier_ref: String,
    /// SHA-256 hexadécimal minuscule du PDF.
    pub empreinte: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct InscriptionVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub examen: String,
    pub serie: Option<String>,
    pub etat: String,
    pub options: Vec<String>,
    pub confirmation_id: Option<Uuid>,
    pub confirmation_version: Option<i32>,
    pub signatures: i64,
    pub signee: bool,
    pub saisie_le: Option<DateTime<Utc>>,
    pub deposee_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Anomalie {
    pub inscription_id: Uuid,
    pub eleve_id: Uuid,
    /// `ine_absent`, `naissance_absente`, `serie_absente`, `aucune_option`.
    pub code: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct NonSignee {
    pub inscription_id: Uuid,
    pub eleve_id: Uuid,
    pub examen: String,
    pub confirmation_id: Uuid,
    pub deposee_le: DateTime<Utc>,
    pub signatures: i64,
    pub limite: Option<NaiveDate>,
    pub en_retard: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Signature {
    /// Vrai quand les signatures requises sont réunies.
    pub complete: bool,
    pub qualite: String,
}

/// Ce que voit la famille ou le candidat : jamais d'autre élève.
#[derive(Debug, Clone, Serialize)]
pub struct MonInscription {
    pub inscription_id: Uuid,
    pub eleve_id: Uuid,
    pub examen: String,
    pub serie: Option<String>,
    pub etat: String,
    pub options: Vec<String>,
    /// Confirmation à signer (la dernière, non encore complète).
    pub a_signer: Option<Uuid>,
    pub deja_signee_par_moi: bool,
    pub signee: bool,
    pub peut_signer: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct CorrectionVue {
    pub id: Uuid,
    pub inscription_id: Uuid,
    pub nature: String,
    pub texte: String,
    pub demandee_par: Uuid,
    pub demandee_le: DateTime<Utc>,
    pub etat: String,
    pub reponse: Option<String>,
}

pub(crate) fn erreur_garde(e: sqlx::Error) -> EntDbError {
    if let sqlx::Error::Database(d) = &e {
        if d.code().as_deref() == Some("23514") {
            return refus(
                RefusMetier::Conflit,
                "Opération impossible dans l'état actuel de l'inscription.",
            );
        }
        if d.is_unique_violation() {
            return refus(
                RefusMetier::Conflit,
                "Cette inscription, option ou signature existe déjà.",
            );
        }
        if d.is_foreign_key_violation() {
            return introuvable();
        }
    }
    db(e)
}

pub(crate) fn texte_ok(t: &str, max: usize) -> bool {
    !t.trim().is_empty() && t.chars().count() <= max
}

pub(crate) async fn aujourdhui(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<NaiveDate, EntDbError> {
    sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(conn)
        .await
        .map_err(db)
}

async fn evenement_eleve(
    conn: &mut PgConnection,
    etab: Uuid,
    type_name: &str,
    inscription: Uuid,
    eleve: Uuid,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    conn.publier(MetierEventDraft {
        etablissement_id: etab,
        type_name: type_name.to_string(),
        aggregate: AggregateKind::Examen,
        aggregate_id: inscription,
        eleve_id: Some(eleve),
        payload: serde_json::json!({ "id": inscription }),
        actor_user_id: Some(acteur.to_string()),
    })
    .await?;
    Ok(())
}

/// (élève, état) d'une inscription, verrouillée.
async fn charger(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<(Uuid, String), EntDbError> {
    let r: Option<(Uuid, String)> = sqlx::query_as("SELECT eleve_id, etat FROM ent_exa_inscription WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE")
        .bind(etab).bind(id).fetch_optional(conn).await.map_err(db)?;
    r.ok_or_else(introuvable)
}

/// L'acteur est l'élève lui-même ou un titulaire de l'autorité parentale, sans interdiction en cours ; rend `(est_eleve, majeur)`. Sinon `introuvable` (pas d'oracle).
pub(crate) async fn lien_avec_eleve(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
    role: &str,
    eleve: Uuid,
) -> Result<(bool, bool), EntDbError> {
    let est_eleve = match ent_auth::Role::parse(role) {
        Some(ent_auth::Role::Eleve) => {
            let ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_eleve_compte WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3)")
                .bind(etab).bind(eleve).bind(acteur).fetch_one(&mut *conn).await.map_err(db)?;
            if !ok {
                return Err(introuvable());
            }
            true
        }
        Some(ent_auth::Role::Parent) => {
            let ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_eleve_lien_famille WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3 AND autorite_parentale)")
                .bind(etab).bind(eleve).bind(acteur).fetch_one(&mut *conn).await.map_err(db)?;
            if !ok {
                return Err(introuvable());
            }
            false
        }
        _ => return Err(EntDbError::Forbidden),
    };
    let jour = aujourdhui(conn, etab).await?;
    let majeur = majeur_ou_emancipe_tx(conn, etab, eleve, jour).await?;
    Ok((est_eleve, majeur))
}

async fn options_de(
    conn: &mut PgConnection,
    etab: Uuid,
    ids: &[Uuid],
) -> Result<Vec<(Uuid, String)>, EntDbError> {
    sqlx::query_as("SELECT inscription_id, nature || ':' || code FROM ent_exa_inscription_option WHERE etablissement_id = $1 AND inscription_id = ANY($2) ORDER BY nature, code")
        .bind(etab).bind(ids).fetch_all(conn).await.map_err(db)
}

impl PgEnt {
    /// EXA-320 : prépare l'inscription d'un élève à un examen national.
    pub async fn examens_inscription_preparer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: NouvelleInscription,
    ) -> Result<Uuid, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        if !EXAMENS.contains(&n.examen.as_str())
            || n.serie.as_deref().is_some_and(|s| !texte_ok(s, 80))
            || n.options.len() > 30
            || n.options
                .iter()
                .any(|o| !NATURES_OPTION.contains(&o.nature.as_str()) || !texte_ok(&o.code, 80))
        {
            return Err(refus(
                RefusMetier::Invalide,
                "Examen, série ou option invalide.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee: Uuid =
            match n.annee_id {
                Some(a) => {
                    sqlx::query_scalar(
                        "SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2",
                    )
                    .bind(etab)
                    .bind(a)
                    .fetch_optional(&mut *tx)
                    .await
                }
                None => sqlx::query_scalar(
                    "SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante",
                )
                .bind(etab)
                .fetch_optional(&mut *tx)
                .await,
            }
            .map_err(db)?
            .ok_or_else(introuvable)?;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_exa_inscription (id, etablissement_id, annee_id, examen, eleve_id, serie, cree_par) VALUES ($1, $2, $3, $4, $5, $6, $7)")
            .bind(id).bind(etab).bind(annee).bind(&n.examen).bind(n.eleve_id).bind(n.serie.as_deref().map(str::trim)).bind(acteur)
            .execute(&mut *tx).await.map_err(erreur_garde)?;
        for o in &n.options {
            sqlx::query("INSERT INTO ent_exa_inscription_option (id, etablissement_id, inscription_id, nature, code, ajoute_par) VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT DO NOTHING")
                .bind(Uuid::new_v4()).bind(etab).bind(id).bind(&o.nature).bind(o.code.trim()).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn examens_inscription_option_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        o: OptionInscription,
    ) -> Result<(), EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        if !NATURES_OPTION.contains(&o.nature.as_str()) || !texte_ok(&o.code, 80) {
            return Err(refus(RefusMetier::Invalide, "Option invalide."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        charger(&mut tx, etab, id).await?;
        sqlx::query("INSERT INTO ent_exa_inscription_option (id, etablissement_id, inscription_id, nature, code, ajoute_par) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(Uuid::new_v4()).bind(etab).bind(id).bind(&o.nature).bind(o.code.trim()).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn examens_inscription_option_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        o: OptionInscription,
    ) -> Result<(), EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        charger(&mut tx, etab, id).await?;
        let n = sqlx::query("DELETE FROM ent_exa_inscription_option WHERE etablissement_id = $1 AND inscription_id = $2 AND nature = $3 AND code = $4")
            .bind(etab).bind(id).bind(&o.nature).bind(o.code.trim()).execute(&mut *tx).await.map_err(erreur_garde)?.rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Les inscriptions d'une année (gestion), avec l'état de la confirmation.
    pub async fn examens_inscriptions_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Option<Uuid>,
        examen: Option<String>,
    ) -> Result<Vec<InscriptionVue>, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, String, Option<String>, String, Option<DateTime<Utc>>, Option<DateTime<Utc>>, Option<Uuid>, Option<i32>, Option<DateTime<Utc>>, i64)> = sqlx::query_as(
            "SELECT i.id, i.eleve_id, i.examen, i.serie, i.etat, i.saisie_le, i.deposee_le, c.id, c.version, c.signee_le,
                    (SELECT count(*) FROM ent_exa_inscription_signature s WHERE s.etablissement_id = i.etablissement_id AND s.confirmation_id = c.id)
               FROM ent_exa_inscription i
               LEFT JOIN ent_exa_inscription_confirmation c ON c.etablissement_id = i.etablissement_id AND c.inscription_id = i.id
                    AND c.version = (SELECT max(version) FROM ent_exa_inscription_confirmation WHERE etablissement_id = i.etablissement_id AND inscription_id = i.id)
              WHERE i.etablissement_id = $1 AND i.annee_id = COALESCE($2, (SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante))
                AND ($3::text IS NULL OR i.examen = $3)
              ORDER BY i.examen, i.cree_le, i.id LIMIT 2000")
            .bind(etab).bind(annee).bind(examen).fetch_all(&mut *tx).await.map_err(db)?;
        let ids: Vec<Uuid> = l.iter().map(|x| x.0).collect();
        let opts = options_de(&mut tx, etab, &ids).await?;
        let eleves: Vec<Uuid> = l.iter().map(|x| x.1).collect();
        let noms: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT id, nom, prenom FROM ent_eleve WHERE etablissement_id = $1 AND id = ANY($2)",
        )
        .bind(etab)
        .bind(&eleves)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(
                    id,
                    eleve_id,
                    examen,
                    serie,
                    etat,
                    saisie_le,
                    deposee_le,
                    confirmation_id,
                    confirmation_version,
                    signee_le,
                    signatures,
                )| {
                    let (nom, prenom) = noms
                        .iter()
                        .find(|n| n.0 == eleve_id)
                        .map(|n| (n.1.clone(), n.2.clone()))
                        .unwrap_or_default();
                    InscriptionVue {
                        nom,
                        prenom,
                        options: opts
                            .iter()
                            .filter(|o| o.0 == id)
                            .map(|o| o.1.clone())
                            .collect(),
                        id,
                        eleve_id,
                        examen,
                        serie,
                        etat,
                        confirmation_id,
                        confirmation_version,
                        signatures,
                        signee: signee_le.is_some(),
                        saisie_le,
                        deposee_le,
                    }
                },
            )
            .collect())
    }

    /// EXA-321 : liste de contrôle avant la saisie dans Cyclades (inscriptions préparées ou saisies).
    pub async fn examens_inscriptions_controle_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Option<Uuid>,
    ) -> Result<Vec<Anomalie>, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
            "SELECT i.id, i.eleve_id, a.code FROM ent_exa_inscription i
               JOIN ent_eleve e ON e.etablissement_id = i.etablissement_id AND e.id = i.eleve_id
               CROSS JOIN LATERAL (VALUES
                  ('ine_absent', e.ine IS NULL OR btrim(e.ine) = ''),
                  ('naissance_absente', e.date_naissance IS NULL),
                  ('serie_absente', i.serie IS NULL AND i.examen IN ('bac_general', 'bac_techno', 'bac_pro', 'cap')),
                  ('aucune_option', i.examen IN ('bac_general', 'bac_techno') AND NOT EXISTS (
                        SELECT 1 FROM ent_exa_inscription_option o WHERE o.etablissement_id = i.etablissement_id AND o.inscription_id = i.id))
               ) AS a(code, ko)
              WHERE i.etablissement_id = $1 AND i.etat IN ('preparee', 'saisie') AND a.ko
                AND i.annee_id = COALESCE($2, (SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante))
              ORDER BY a.code, i.id LIMIT 2000")
            .bind(etab).bind(annee).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(inscription_id, eleve_id, code)| Anomalie {
                inscription_id,
                eleve_id,
                code,
            })
            .collect())
    }

    /// EXA-322 : « saisi dans Cyclades le … », déclaré.
    pub async fn examens_inscription_saisie_declarer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, etat) = charger(&mut tx, etab, id).await?;
        if etat != "preparee" {
            return Err(refus(
                RefusMetier::Conflit,
                "Cette inscription n'est plus à saisir.",
            ));
        }
        sqlx::query("UPDATE ent_exa_inscription SET etat = 'saisie', saisie_par = $3, saisie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        exa_evenement(&mut tx, etab, types::SAISIE_DECLAREE, id, acteur).await?;
        let _ = eleve;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// EXA-323 : dépose la confirmation reçue de Cyclades (nouvelle version) ; l'élève et ses titulaires sont avertis.
    pub async fn examens_inscription_confirmation_deposer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        c: NouvelleConfirmation,
    ) -> Result<Uuid, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        if !texte_ok(&c.fichier_ref, 300)
            || c.empreinte.len() != 64
            || !c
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
        let (eleve, etat) = charger(&mut tx, etab, id).await?;
        if etat != "saisie" {
            return Err(refus(RefusMetier::Conflit, "La saisie dans Cyclades doit être déclarée (ou reprise) avant de déposer la confirmation."));
        }
        let version: i32 = sqlx::query_scalar("SELECT COALESCE(max(version), 0) + 1 FROM ent_exa_inscription_confirmation WHERE etablissement_id = $1 AND inscription_id = $2")
            .bind(etab).bind(id).fetch_one(&mut *tx).await.map_err(db)?;
        let cid = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_exa_inscription_confirmation (id, etablissement_id, inscription_id, version, fichier_ref, empreinte, deposee_par) VALUES ($1, $2, $3, $4, $5, $6, $7)")
            .bind(cid).bind(etab).bind(id).bind(version).bind(c.fichier_ref.trim()).bind(&c.empreinte).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        sqlx::query("UPDATE ent_exa_inscription SET etat = 'confirmee' WHERE etablissement_id = $1 AND id = $2").bind(etab).bind(id).execute(&mut *tx).await.map_err(erreur_garde)?;
        evenement_eleve(
            &mut tx,
            etab,
            types::CONFIRMATION_A_SIGNER,
            id,
            eleve,
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(cid)
    }

    /// Reprend la saisie après une correction (la confirmation en cours est abandonnée, ses signatures ne comptent plus).
    pub async fn examens_inscription_reprendre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (_, etat) = charger(&mut tx, etab, id).await?;
        if etat != "confirmee" {
            return Err(refus(
                RefusMetier::Conflit,
                "Seule une inscription confirmée se reprend.",
            ));
        }
        sqlx::query("UPDATE ent_exa_inscription SET etat = 'saisie' WHERE etablissement_id = $1 AND id = $2").bind(etab).bind(id).execute(&mut *tx).await.map_err(erreur_garde)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// EXA-324 : signature simple du candidat ou d'un titulaire sur la dernière confirmation.
    pub async fn examens_inscription_signer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        confirmation: Uuid,
    ) -> Result<Signature, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT i.id, i.eleve_id FROM ent_exa_inscription_confirmation c JOIN ent_exa_inscription i ON i.etablissement_id = c.etablissement_id AND i.id = c.inscription_id
              WHERE c.etablissement_id = $1 AND c.id = $2")
            .bind(etab).bind(confirmation).fetch_optional(&mut *tx).await.map_err(db)?;
        let (inscription, eleve) = r.ok_or_else(introuvable)?;
        let (est_eleve, majeur) = lien_avec_eleve(&mut tx, etab, acteur, role, eleve).await?;
        if majeur && !est_eleve {
            return Err(refus(
                RefusMetier::Conflit,
                "Le candidat est majeur : il signe seul.",
            ));
        }
        charger(&mut tx, etab, inscription).await?;
        let qualite = if est_eleve { "candidat" } else { "titulaire" };
        sqlx::query("INSERT INTO ent_exa_inscription_signature (id, etablissement_id, confirmation_id, user_id, qualite) VALUES ($1, $2, $3, $4, $5)")
            .bind(Uuid::new_v4()).bind(etab).bind(confirmation).bind(acteur).bind(qualite).execute(&mut *tx).await.map_err(erreur_garde)?;
        let (candidat, titulaires): (bool, i64) = sqlx::query_as(
            "SELECT bool_or(qualite = 'candidat'), count(*) FILTER (WHERE qualite = 'titulaire') FROM ent_exa_inscription_signature WHERE etablissement_id = $1 AND confirmation_id = $2")
            .bind(etab).bind(confirmation).fetch_one(&mut *tx).await.map_err(db)?;
        let complete = candidat && (majeur || titulaires >= 1);
        if complete {
            sqlx::query("UPDATE ent_exa_inscription_confirmation SET signee_le = now() WHERE etablissement_id = $1 AND id = $2").bind(etab).bind(confirmation).execute(&mut *tx).await.map_err(erreur_garde)?;
            evenement_eleve(
                &mut tx,
                etab,
                types::CONFIRMATION_SIGNEE,
                inscription,
                eleve,
                acteur,
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(Signature {
            complete,
            qualite: qualite.into(),
        })
    }

    /// EXA-325 : les confirmations déposées et non signées, avec la date limite et le retard.
    pub async fn examens_inscriptions_non_signees_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Option<Uuid>,
    ) -> Result<Vec<NonSignee>, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        let l: Vec<(Uuid, Uuid, String, Uuid, DateTime<Utc>, i64, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT i.id, i.eleve_id, i.examen, c.id, c.deposee_le,
                    (SELECT count(*) FROM ent_exa_inscription_signature s WHERE s.etablissement_id = c.etablissement_id AND s.confirmation_id = c.id),
                    (SELECT min(d.le) FROM ent_exa_calendrier_date d WHERE d.etablissement_id = i.etablissement_id AND d.annee_id = i.annee_id AND d.nature = 'confirmation_limite' AND d.retire_le IS NULL)
               FROM ent_exa_inscription i
               JOIN ent_exa_inscription_confirmation c ON c.etablissement_id = i.etablissement_id AND c.inscription_id = i.id AND c.signee_le IS NULL
                    AND c.version = (SELECT max(version) FROM ent_exa_inscription_confirmation WHERE etablissement_id = i.etablissement_id AND inscription_id = i.id)
              WHERE i.etablissement_id = $1 AND i.etat = 'confirmee'
                AND i.annee_id = COALESCE($2, (SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante))
              ORDER BY c.deposee_le, i.id LIMIT 2000")
            .bind(etab).bind(annee).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(
                    inscription_id,
                    eleve_id,
                    examen,
                    confirmation_id,
                    deposee_le,
                    signatures,
                    limite,
                )| NonSignee {
                    en_retard: limite.is_some_and(|d| jour > d),
                    inscription_id,
                    eleve_id,
                    examen,
                    confirmation_id,
                    deposee_le,
                    signatures,
                    limite,
                },
            )
            .collect())
    }

    /// Relance ciblée d'une confirmation non signée (CEX-37) : avis à l'élève et à ses titulaires.
    pub async fn examens_inscription_relancer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, etat) = charger(&mut tx, etab, id).await?;
        let a_signer: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_exa_inscription_confirmation c WHERE c.etablissement_id = $1 AND c.inscription_id = $2 AND c.signee_le IS NULL
                AND c.version = (SELECT max(version) FROM ent_exa_inscription_confirmation WHERE etablissement_id = $1 AND inscription_id = $2))")
            .bind(etab).bind(id).fetch_one(&mut *tx).await.map_err(db)?;
        if etat != "confirmee" || !a_signer {
            return Err(refus(
                RefusMetier::Conflit,
                "Aucune signature en attente pour cette inscription.",
            ));
        }
        evenement_eleve(&mut tx, etab, types::RAPPEL_SIGNATURE, id, eleve, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// EXA-326 : « confirmations déposées dans Cyclades », déclaré ; exige la signature de la dernière version.
    pub async fn examens_inscription_deposee_declarer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (_, etat) = charger(&mut tx, etab, id).await?;
        if etat != "confirmee" {
            return Err(refus(
                RefusMetier::Conflit,
                "Seule une inscription confirmée et signée se dépose.",
            ));
        }
        sqlx::query("UPDATE ent_exa_inscription SET etat = 'deposee', deposee_par = $3, deposee_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        exa_evenement(&mut tx, etab, types::DEPOSEE_CYCLADES, id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Retire une inscription (définitif), avec un motif.
    pub async fn examens_inscription_retirer_for_actor(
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
                "Motif obligatoire (300 caractères au plus).",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        charger(&mut tx, etab, id).await?;
        sqlx::query("UPDATE ent_exa_inscription SET etat = 'retiree', retiree_par = $3, retiree_le = now(), motif_retrait = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).bind(acteur).bind(motif.trim()).execute(&mut *tx).await.map_err(erreur_garde)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Les inscriptions de l'élève connecté ou des enfants mineurs du titulaire connecté ; jamais celles d'un autre.
    /// Le titulaire d'un candidat majeur n'y a pas accès (R-S13 : le majeur décide).
    pub async fn examens_mes_inscriptions_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<MonInscription>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleves: Vec<Uuid> = match ent_auth::Role::parse(role) {
            Some(ent_auth::Role::Parent) => sqlx::query_scalar("SELECT eleve_id FROM ent_eleve_lien_famille WHERE etablissement_id = $1 AND user_id = $2 AND autorite_parentale").bind(etab).bind(acteur).fetch_all(&mut *tx).await.map_err(db)?,
            Some(ent_auth::Role::Eleve) => sqlx::query_scalar("SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2").bind(etab).bind(acteur).fetch_all(&mut *tx).await.map_err(db)?,
            _ => return Err(EntDbError::Forbidden),
        };
        let est_eleve = matches!(ent_auth::Role::parse(role), Some(ent_auth::Role::Eleve));
        let jour = aujourdhui(&mut tx, etab).await?;
        let mut visibles = vec![];
        for e in eleves {
            if est_eleve || !majeur_ou_emancipe_tx(&mut tx, etab, e, jour).await? {
                visibles.push(e);
            }
        }
        if visibles.is_empty() {
            tx.commit().await.map_err(db)?;
            return Ok(vec![]);
        }
        let l: Vec<(Uuid, Uuid, String, Option<String>, String, Option<Uuid>, Option<DateTime<Utc>>, bool)> = sqlx::query_as(
            "SELECT i.id, i.eleve_id, i.examen, i.serie, i.etat, c.id, c.signee_le,
                    EXISTS (SELECT 1 FROM ent_exa_inscription_signature s WHERE s.etablissement_id = c.etablissement_id AND s.confirmation_id = c.id AND s.user_id = $3)
               FROM ent_exa_inscription i
               LEFT JOIN ent_exa_inscription_confirmation c ON c.etablissement_id = i.etablissement_id AND c.inscription_id = i.id
                    AND c.version = (SELECT max(version) FROM ent_exa_inscription_confirmation WHERE etablissement_id = i.etablissement_id AND inscription_id = i.id)
              WHERE i.etablissement_id = $1 AND i.eleve_id = ANY($2) AND i.etat <> 'retiree'
              ORDER BY i.cree_le, i.id LIMIT 200")
            .bind(etab).bind(&visibles).bind(acteur).fetch_all(&mut *tx).await.map_err(db)?;
        let ids: Vec<Uuid> = l.iter().map(|x| x.0).collect();
        let opts = options_de(&mut tx, etab, &ids).await?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(inscription_id, eleve_id, examen, serie, etat, conf, signee_le, moi)| {
                    MonInscription {
                        options: opts
                            .iter()
                            .filter(|o| o.0 == inscription_id)
                            .map(|o| o.1.clone())
                            .collect(),
                        a_signer: if etat == "confirmee" && signee_le.is_none() {
                            conf
                        } else {
                            None
                        },
                        peut_signer: etat == "confirmee" && signee_le.is_none() && !moi,
                        deja_signee_par_moi: moi,
                        signee: signee_le.is_some(),
                        inscription_id,
                        eleve_id,
                        examen,
                        serie,
                        etat,
                    }
                },
            )
            .collect())
    }

    /// EXA-327 : demande de correction par le candidat ou son titulaire (mineur) ; le majeur seul pour lui-même.
    pub async fn examens_inscription_correction_demander_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        nature: String,
        texte: String,
    ) -> Result<Uuid, EntDbError> {
        if !NATURES_CORRECTION.contains(&nature.as_str()) || !texte_ok(&texte, 400) {
            return Err(refus(
                RefusMetier::Invalide,
                "Nature ou texte invalide (400 caractères au plus).",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<Uuid> = sqlx::query_scalar(
            "SELECT eleve_id FROM ent_exa_inscription WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let eleve = r.ok_or_else(introuvable)?;
        let (est_eleve, majeur) = lien_avec_eleve(&mut tx, etab, acteur, role, eleve).await?;
        if majeur && !est_eleve {
            return Err(introuvable());
        }
        let (_, etat) = charger(&mut tx, etab, id).await?;
        if etat == "retiree" {
            return Err(refus(
                RefusMetier::Conflit,
                "Cette inscription est retirée.",
            ));
        }
        let cid = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_exa_inscription_correction (id, etablissement_id, inscription_id, nature, texte, demandee_par) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(cid).bind(etab).bind(id).bind(&nature).bind(texte.trim()).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        tx.commit().await.map_err(db)?;
        Ok(cid)
    }

    /// Les demandes de correction ouvertes (gestion), ou toutes.
    pub async fn examens_inscription_corrections_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        ouvertes_seulement: bool,
    ) -> Result<Vec<CorrectionVue>, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, String, String, Uuid, DateTime<Utc>, String, Option<String>)> = sqlx::query_as(
            "SELECT id, inscription_id, nature, texte, demandee_par, demandee_le, etat, reponse FROM ent_exa_inscription_correction
              WHERE etablissement_id = $1 AND (NOT $2 OR etat = 'ouverte') ORDER BY demandee_le, id LIMIT 1000")
            .bind(etab).bind(ouvertes_seulement).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, inscription_id, nature, texte, demandee_par, demandee_le, etat, reponse)| {
                    CorrectionVue {
                        id,
                        inscription_id,
                        nature,
                        texte,
                        demandee_par,
                        demandee_le,
                        etat,
                        reponse,
                    }
                },
            )
            .collect())
    }

    /// Traite une demande : acceptée (`traitee`) ou refusée, avec une réponse.
    pub async fn examens_inscription_correction_traiter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        acceptee: bool,
        reponse: String,
    ) -> Result<(), EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        if !texte_ok(&reponse, 400) {
            return Err(refus(
                RefusMetier::Invalide,
                "Réponse obligatoire (400 caractères au plus).",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_exa_inscription_correction SET etat = $3, traitee_par = $4, traitee_le = now(), reponse = $5 WHERE etablissement_id = $1 AND id = $2 AND etat = 'ouverte'")
            .bind(etab).bind(id).bind(if acceptee { "traitee" } else { "refusee" }).bind(acteur).bind(reponse.trim()).execute(&mut *tx).await.map_err(erreur_garde)?.rows_affected();
        if n == 0 {
            let existe: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_exa_inscription_correction WHERE etablissement_id = $1 AND id = $2)").bind(etab).bind(id).fetch_one(&mut *tx).await.map_err(db)?;
            return Err(if existe {
                refus(RefusMetier::Conflit, "Cette demande est déjà traitée.")
            } else {
                introuvable()
            });
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}
