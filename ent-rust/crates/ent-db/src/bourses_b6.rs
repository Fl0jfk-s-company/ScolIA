//! Socle 26 (bourses), lots B6, B7, B7b et B9 : aides locales, quotient familial, primes, recours, pilotage, lecture famille.
//! Migrations 2521 et 2522. Droit du personnel : `bourses.gerer`. Montants en centimes entiers.
//!
//! - **Aide locale** : un dispositif par année (financeur, dépense visée, plafond par élève, budget facultatif). Le règlement n'est lu
//!   par les familles qu'une fois publié. Une attribution ne dépasse ni le plafond par élève ni le budget (garde de la base).
//! - **Quotient familial** : ajout seul, une version par saisie, la dernière fait foi. Lu par le personnel seulement.
//! - **Prime** (B7) : ligne d'accord distincte d'un dossier accordé ; une par nature ; cumul avec la bourse sous 4 000 €.
//! - **Recours** (B7b) : après un refus ; accepté, il ouvre un dossier de remplacement ; rejeté, il clôt la contestation.
//! - **Pilotage** (B9) : comptes, montants et délais d'une campagne, sans identité.
//! - **Famille** : primes et aides locales publiées des enfants dont la personne est responsable (ou de l'élève majeur).

use chrono::{DateTime, Utc};
use ent_events::{AggregateKind, MetierEventDraft};
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::bourses_b0::annee_scolaire_valide;
use crate::outbox::Publier;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus, texte_ligne};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const RECOURS_DECIDE: &str = "bourses.recours_decide";
}

const LIBELLE_MAX: usize = 120;
const MONTANT_AIDE_MAX: i64 = 5_000_000;
const BUDGET_MAX: i64 = 100_000_000;
const PRIME_MAX: i64 = 200_000;
/// Cumul maximal de la bourse et de ses primes (conception §8).
pub const CUMUL_BOURSE_PRIMES_MAX: i64 = 400_000;
const LISTE_MAX: i64 = 1000;

pub const FINANCEURS: [(&str, &str); 5] = [
    ("region", "Région"),
    ("departement", "Département"),
    ("commune", "Commune"),
    ("etablissement", "Établissement"),
    ("autre", "Autre financeur"),
];
pub const CIBLES: [(&str, &str); 6] = [
    ("restauration", "Restauration"),
    ("internat", "Internat"),
    ("scolarite", "Scolarité"),
    ("voyage", "Voyage scolaire"),
    ("equipement", "Équipement"),
    ("autre", "Autre dépense"),
];
pub const PRIMES: [(&str, &str); 4] = [
    ("internat", "Prime d'internat"),
    ("equipement", "Prime d'équipement"),
    ("reprise_etudes", "Prime de reprise d'études"),
    ("merite", "Bourse au mérite"),
];
pub const MOTIFS_ANNULATION: [(&str, &str); 5] = [
    ("changement_de_situation", "Changement de situation"),
    ("erreur_de_saisie", "Erreur de saisie"),
    ("depart_de_l_etablissement", "Départ de l'établissement"),
    ("doublon", "Doublon"),
    ("autre", "Autre motif"),
];
pub const MOTIFS_RECOURS: [(&str, &str); 4] = [
    ("erreur_de_l_administration", "Erreur de l'administration"),
    ("pieces_nouvelles", "Pièces nouvelles"),
    ("changement_de_situation", "Changement de situation"),
    ("autre", "Autre motif"),
];
pub const NATURES_RECOURS: [&str; 2] = ["contestation", "changement_de_situation"];

fn libelle_de(table: &[(&'static str, &'static str)], code: &str) -> &'static str {
    table
        .iter()
        .find(|(k, _)| *k == code)
        .map(|(_, l)| *l)
        .unwrap_or("Autre")
}
fn connu(table: &[(&'static str, &'static str)], code: &str) -> bool {
    table.iter().any(|(k, _)| *k == code)
}
fn motif(table: &[(&'static str, &'static str)], code: &str) -> Result<String, EntDbError> {
    if connu(table, code.trim()) {
        Ok(code.trim().to_string())
    } else {
        Err(refus(
            RefusMetier::Invalide,
            "motif codé obligatoire et connu",
        ))
    }
}

/// Le cumul de la bourse annuelle et des primes tient-il sous le plafond ? (pur, testé sans base)
pub fn cumul_admis(
    bourse_centimes: i64,
    primes_actives_centimes: i64,
    nouvelle_centimes: i64,
) -> bool {
    bourse_centimes
        .saturating_add(primes_actives_centimes)
        .saturating_add(nouvelle_centimes)
        <= CUMUL_BOURSE_PRIMES_MAX
}

// ───────────────────────────── Vues ─────────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct DispositifVue {
    pub id: Uuid,
    pub annee_scolaire: String,
    pub libelle: String,
    pub financeur: String,
    pub financeur_libelle: String,
    pub cible: String,
    pub cible_libelle: String,
    pub plafond_eleve_centimes: i64,
    pub budget_centimes: Option<i64>,
    pub attribue_centimes: i64,
    pub reste_centimes: Option<i64>,
    pub publie: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct AttributionVue {
    pub id: Uuid,
    pub dispositif_id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub eleve_prenom: String,
    pub montant_centimes: i64,
    pub statut: String,
    pub motif_libelle: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct QuotientVue {
    pub eleve_id: Uuid,
    pub annee_scolaire: String,
    pub version: i32,
    pub quotient_euros: i32,
    pub document_id: Option<Uuid>,
    pub saisi_par: Uuid,
    pub cree_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PrimeVue {
    pub id: Uuid,
    pub dossier_id: Uuid,
    pub nature: String,
    pub nature_libelle: String,
    pub montant_centimes: i64,
    pub statut: String,
    pub motif_libelle: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RecoursVue {
    pub id: Uuid,
    pub dossier_id: Uuid,
    pub nature: String,
    pub statut: String,
    pub motif_code: String,
    pub motif_libelle: String,
    pub dossier_remplacant_id: Option<Uuid>,
    pub version: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct EchelonPilotage {
    pub echelon: i16,
    pub dossiers: i64,
    pub montant_centimes: i64,
}

/// Pilotage d'une campagne : aucun nom, aucun élève.
#[derive(Debug, Clone, Serialize)]
pub struct PilotageVue {
    pub campagne_id: Uuid,
    pub demandes: i64,
    pub instruction: i64,
    pub accordees: i64,
    pub refusees: i64,
    pub annulees: i64,
    /// Part de dossiers décidés (accordés ou refusés) parmi les dossiers non annulés, en pourcentage entier.
    pub taux_instruction_pct: i64,
    /// Délai moyen entre le dépôt et la décision, en heures (arrondi), si au moins un dossier est décidé.
    pub delai_moyen_heures: Option<i64>,
    pub montant_accorde_centimes: i64,
    pub par_echelon: Vec<EchelonPilotage>,
    pub primes_centimes: i64,
    pub recours_ouverts: i64,
}

impl PilotageVue {
    /// Export CSV du pilotage (séparateur `;`, nombres entiers et euros avec virgule, aucune identité). Pur : testable sans base.
    pub fn en_csv(&self) -> String {
        fn euros(c: i64) -> String {
            format!("{},{:02}", c / 100, c % 100)
        }
        let mut o = String::from("\u{feff}indicateur;valeur\r\n");
        let mut l = |k: &str, v: String| {
            o.push_str(k);
            o.push(';');
            o.push_str(&v);
            o.push_str("\r\n");
        };
        l("demandes", self.demandes.to_string());
        l("en_instruction", self.instruction.to_string());
        l("accordees", self.accordees.to_string());
        l("refusees", self.refusees.to_string());
        l("annulees", self.annulees.to_string());
        l(
            "taux_instruction_pct",
            self.taux_instruction_pct.to_string(),
        );
        l(
            "delai_moyen_heures",
            self.delai_moyen_heures
                .map(|h| h.to_string())
                .unwrap_or_default(),
        );
        l(
            "montant_accorde_euros",
            euros(self.montant_accorde_centimes),
        );
        l("primes_euros", euros(self.primes_centimes));
        l("recours_ouverts", self.recours_ouverts.to_string());
        o.push_str("\r\nechelon;dossiers;montant_euros\r\n");
        for e in &self.par_echelon {
            o.push_str(&format!(
                "{};{};{}\r\n",
                e.echelon,
                e.dossiers,
                euros(e.montant_centimes)
            ));
        }
        o
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct PrimeFamilleVue {
    pub eleve_prenom: String,
    pub nature_libelle: String,
    pub montant_centimes: i64,
    pub annee_scolaire: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AideFamilleVue {
    pub eleve_prenom: String,
    pub dispositif_libelle: String,
    pub financeur_libelle: String,
    pub cible_libelle: String,
    pub montant_centimes: i64,
    pub annee_scolaire: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AidesFamilleVue {
    pub primes: Vec<PrimeFamilleVue>,
    pub aides_locales: Vec<AideFamilleVue>,
}

// ───────────────────────────── Commandes ─────────────────────────────

#[derive(Debug, Clone, Deserialize)]
pub struct CreerDispositif {
    pub annee_scolaire: String,
    pub libelle: String,
    pub financeur: String,
    pub cible: String,
    pub plafond_eleve_centimes: i64,
    #[serde(default)]
    pub budget_centimes: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AttribuerAide {
    pub dispositif_id: Uuid,
    pub eleve_id: Uuid,
    pub montant_centimes: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MotiverAnnulation {
    pub motif_code: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PoserQuotient {
    pub eleve_id: Uuid,
    pub annee_scolaire: String,
    pub quotient_euros: i32,
    #[serde(default)]
    pub document_id: Option<Uuid>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AttribuerPrime {
    pub dossier_id: Uuid,
    pub nature: String,
    pub montant_centimes: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DeposerRecours {
    pub dossier_id: Uuid,
    pub nature: String,
    pub motif_code: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DecisionRecours {
    pub version: i32,
    /// `accepte` ouvre un dossier de remplacement ; `rejete` clôt le recours.
    pub accepte: bool,
}

/// Lien famille : responsable avec autorité parentale (sans interdiction en cours) ou payeur actif, ou l'élève majeur (même règle qu'au lot B1).
pub(crate) const LIEN_FAMILLE: &str = "(EXISTS (SELECT 1 FROM ent_eleve_lien_actif l
                              WHERE l.etablissement_id = x.etablissement_id AND l.eleve_id = x.eleve_id AND l.user_id = $2
                                AND (l.est_payeur OR EXISTS (SELECT 1 FROM ent_eleve_lien_famille t
                                                                WHERE t.etablissement_id = l.etablissement_id AND t.id = l.id
                                                                  AND t.autorite_parentale)))
                     OR EXISTS (SELECT 1 FROM ent_eleve_compte ec
                                  JOIN ent_eleve m ON m.etablissement_id = ec.etablissement_id AND m.id = ec.eleve_id
                                 WHERE ec.etablissement_id = x.etablissement_id AND ec.eleve_id = x.eleve_id AND ec.user_id = $2
                                   AND ent_eleve_est_majeur(m.date_naissance, m.date_naissance_precision, m.date_naissance_statut, ent_aujourdhui())))";

/// Lignes qui ne disent qu'un montant : payeur, partage accordé, élève majeur, ou titulaire si l'établissement l'a voulu (6456).
pub(crate) const MONTANTS_VISIBLES: &str =
    "ent_brs_montants_visibles(x.etablissement_id, x.eleve_id, $2)";

/// Réglage de l'établissement : les montants vont-ils aussi au titulaire de l'autorité parentale qui ne paie pas ?
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglageMontantsBourse {
    pub montants_aux_titulaires: bool,
}

impl PgEnt {
    /// Réglage de lecture des montants par les familles (`bourses.gerer`).
    pub async fn bourses_reglage_famille_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<ReglageMontantsBourse, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v: Option<bool> = sqlx::query_scalar(
            "SELECT montants_aux_titulaires FROM brs_reglage_famille WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(ReglageMontantsBourse {
            montants_aux_titulaires: v.unwrap_or(false),
        })
    }

    pub async fn bourses_regler_famille_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        r: ReglageMontantsBourse,
    ) -> Result<ReglageMontantsBourse, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO brs_reglage_famille (etablissement_id, montants_aux_titulaires, modifie_par) VALUES ($1, $2, $3)
             ON CONFLICT (etablissement_id) DO UPDATE
                SET montants_aux_titulaires = EXCLUDED.montants_aux_titulaires, modifie_par = EXCLUDED.modifie_par, modifie_le = now()",
        )
        .bind(etab)
        .bind(r.montants_aux_titulaires)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    // ── Aides locales (B6) ──

    pub async fn bourses_dispositif_creer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: CreerDispositif,
    ) -> Result<DispositifVue, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        let libelle = cmd.libelle.trim().to_string();
        if !annee_scolaire_valide(&cmd.annee_scolaire)
            || !texte_ligne(&libelle, 1, LIBELLE_MAX)
            || !connu(&FINANCEURS, &cmd.financeur)
            || !connu(&CIBLES, &cmd.cible)
            || !(1..=MONTANT_AIDE_MAX).contains(&cmd.plafond_eleve_centimes)
            || cmd
                .budget_centimes
                .is_some_and(|b| !(cmd.plafond_eleve_centimes..=BUDGET_MAX).contains(&b))
        {
            return Err(refus(
                RefusMetier::Invalide,
                "année, libellé, financeur, dépense, plafond ou budget invalides",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        let r = sqlx::query(
            "INSERT INTO brs_aide_dispositif (id, etablissement_id, annee_scolaire, libelle, financeur, cible, plafond_eleve_centimes, budget_centimes, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) ON CONFLICT (etablissement_id, annee_scolaire, libelle) DO NOTHING",
        )
        .bind(id)
        .bind(etab)
        .bind(&cmd.annee_scolaire)
        .bind(&libelle)
        .bind(&cmd.financeur)
        .bind(&cmd.cible)
        .bind(cmd.plafond_eleve_centimes)
        .bind(cmd.budget_centimes)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(refus(
                RefusMetier::Conflit,
                "un dispositif de même libellé existe déjà cette année",
            ));
        }
        let v = b6_dispositif(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn bourses_dispositifs_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<DispositifVue>, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ids: Vec<(Uuid,)> = sqlx::query_as("SELECT id FROM brs_aide_dispositif WHERE etablissement_id = $1 ORDER BY annee_scolaire DESC, libelle LIMIT $2")
            .bind(etab)
            .bind(LISTE_MAX)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let mut out = Vec::with_capacity(ids.len());
        for (id,) in ids {
            out.push(b6_dispositif(&mut tx, etab, id).await?);
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// Publie le règlement aux familles (une seule fois).
    pub async fn bourses_dispositif_publier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<DispositifVue, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let cur = sqlx::query("SELECT publie_le FROM brs_aide_dispositif WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if cur.get::<Option<DateTime<Utc>>, _>("publie_le").is_some() {
            return Err(refus(RefusMetier::Conflit, "le règlement est déjà publié"));
        }
        sqlx::query("UPDATE brs_aide_dispositif SET publie_le = now() WHERE etablissement_id = $1 AND id = $2").bind(etab).bind(id).execute(&mut *tx).await.map_err(db)?;
        let v = b6_dispositif(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn bourses_aide_attribuer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: AttribuerAide,
    ) -> Result<AttributionVue, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        if !(1..=MONTANT_AIDE_MAX).contains(&cmd.montant_centimes) {
            return Err(refus(RefusMetier::Invalide, "montant hors bornes"));
        }
        self.exiger_pas_de_conflit(etab, acteur, role, cmd.eleve_id)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d = sqlx::query("SELECT plafond_eleve_centimes, budget_centimes FROM brs_aide_dispositif WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(cmd.dispositif_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if cmd.montant_centimes > d.get::<i64, _>("plafond_eleve_centimes") {
            return Err(refus(
                RefusMetier::Conflit,
                "le plafond par élève du dispositif serait dépassé",
            ));
        }
        if let Some(budget) = d.get::<Option<i64>, _>("budget_centimes") {
            let engage: i64 = sqlx::query_scalar(
                "SELECT COALESCE(SUM(montant_centimes), 0)::bigint FROM brs_aide_attribution WHERE etablissement_id = $1 AND dispositif_id = $2 AND statut = 'accordee'",
            )
            .bind(etab)
            .bind(cmd.dispositif_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if engage + cmd.montant_centimes > budget {
                return Err(refus(
                    RefusMetier::Conflit,
                    "le budget du dispositif serait dépassé",
                ));
            }
        }
        if sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(cmd.eleve_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?
            == 0
        {
            return Err(introuvable());
        }
        let id = Uuid::new_v4();
        let r = sqlx::query(
            "INSERT INTO brs_aide_attribution (id, etablissement_id, dispositif_id, eleve_id, montant_centimes, decide_par) VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (etablissement_id, dispositif_id, eleve_id) WHERE statut = 'accordee' DO NOTHING",
        )
        .bind(id)
        .bind(etab)
        .bind(cmd.dispositif_id)
        .bind(cmd.eleve_id)
        .bind(cmd.montant_centimes)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(refus(
                RefusMetier::Conflit,
                "cet élève a déjà une aide de ce dispositif",
            ));
        }
        let v = b6_attribution(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn bourses_aide_annuler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        cmd: MotiverAnnulation,
    ) -> Result<AttributionVue, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        let code = motif(&MOTIFS_ANNULATION, &cmd.motif_code)?;
        self.b0_sans_conflit(
            etab,
            acteur,
            role,
            "SELECT eleve_id FROM brs_aide_attribution WHERE etablissement_id = $1 AND id = $2",
            id,
        )
        .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let cur = sqlx::query("SELECT statut FROM brs_aide_attribution WHERE etablissement_id = $1 AND id = $2 FOR UPDATE").bind(etab).bind(id).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        if cur.get::<String, _>("statut") != "accordee" {
            return Err(refus(RefusMetier::Conflit, "cette aide est déjà annulée"));
        }
        sqlx::query("UPDATE brs_aide_attribution SET statut = 'annulee', motif_code = $3, annule_par = $4, annule_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(&code)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let v = b6_attribution(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn bourses_aide_attributions_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        dispositif: Uuid,
    ) -> Result<Vec<AttributionVue>, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        b6_dispositif(&mut tx, etab, dispositif).await?;
        let ids: Vec<(Uuid,)> = sqlx::query_as("SELECT id FROM brs_aide_attribution WHERE etablissement_id = $1 AND dispositif_id = $2 ORDER BY cree_le, id LIMIT $3")
            .bind(etab)
            .bind(dispositif)
            .bind(LISTE_MAX)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let mut out = Vec::with_capacity(ids.len());
        for (id,) in ids {
            out.push(b6_attribution(&mut tx, etab, id).await?);
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    // ── Quotient familial (B6) ──

    /// Pose une nouvelle version du quotient (la précédente reste lisible à l'historique).
    pub async fn bourses_quotient_poser_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: PoserQuotient,
    ) -> Result<QuotientVue, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        if !annee_scolaire_valide(&cmd.annee_scolaire)
            || !(0..=20_000).contains(&cmd.quotient_euros)
        {
            return Err(refus(
                RefusMetier::Invalide,
                "année ou quotient (0 à 20 000 €) invalides",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(cmd.eleve_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?
            == 0
        {
            return Err(introuvable());
        }
        if let Some(doc) = cmd.document_id {
            let d: Option<(Uuid,)> = sqlx::query_as(
                "SELECT eleve_id FROM ent_eleve_document WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(doc)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            if d.map(|x| x.0) != Some(cmd.eleve_id) {
                return Err(introuvable());
            }
        }
        // Verrou consultatif : deux saisies simultanées pour le même élève et la même année se suivent.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(format!(
                "brs_quotient:{etab}:{}:{}",
                cmd.eleve_id, cmd.annee_scolaire
            ))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let version: i32 = sqlx::query_scalar("SELECT COALESCE(MAX(version), 0)::int + 1 FROM brs_quotient WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_scolaire = $3")
            .bind(etab)
            .bind(cmd.eleve_id)
            .bind(&cmd.annee_scolaire)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query("INSERT INTO brs_quotient (id, etablissement_id, eleve_id, annee_scolaire, version, quotient_euros, document_id, saisi_par) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(cmd.eleve_id)
            .bind(&cmd.annee_scolaire)
            .bind(version)
            .bind(cmd.quotient_euros)
            .bind(cmd.document_id)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let v = b6_quotients(&mut tx, etab, cmd.eleve_id, &cmd.annee_scolaire)
            .await?
            .pop()
            .ok_or_else(introuvable)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Versions du quotient d'un élève pour une année, la plus récente en dernier.
    pub async fn bourses_quotients_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        annee: &str,
    ) -> Result<Vec<QuotientVue>, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        if !annee_scolaire_valide(annee) {
            return Err(refus(RefusMetier::Invalide, "année invalide"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = b6_quotients(&mut tx, etab, eleve, annee).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ── Primes (B7) ──

    pub async fn bourses_prime_attribuer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: AttribuerPrime,
    ) -> Result<PrimeVue, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        if !connu(&PRIMES, &cmd.nature) || !(1..=PRIME_MAX).contains(&cmd.montant_centimes) {
            return Err(refus(
                RefusMetier::Invalide,
                "nature ou montant de la prime invalides",
            ));
        }
        self.b0_sans_conflit(
            etab,
            acteur,
            role,
            "SELECT eleve_id FROM brs_dossier WHERE etablissement_id = $1 AND id = $2",
            cmd.dossier_id,
        )
        .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d = sqlx::query("SELECT eleve_id, statut, montant_annuel_centimes FROM brs_dossier WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(cmd.dossier_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if d.get::<String, _>("statut") != "accordee" {
            return Err(refus(
                RefusMetier::Conflit,
                "une prime se rattache à un dossier de bourse accordé",
            ));
        }
        let (eleve, bourse): (Uuid, i64) = (d.get("eleve_id"), d.get("montant_annuel_centimes"));
        let primes: i64 = sqlx::query_scalar("SELECT COALESCE(SUM(montant_centimes), 0)::bigint FROM brs_prime WHERE etablissement_id = $1 AND dossier_id = $2 AND statut = 'accordee'")
            .bind(etab)
            .bind(cmd.dossier_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if !cumul_admis(bourse, primes, cmd.montant_centimes) {
            return Err(refus(
                RefusMetier::Conflit,
                "le cumul de la bourse et de ses primes dépasserait 4 000 €",
            ));
        }
        let id = Uuid::new_v4();
        let r = sqlx::query(
            "INSERT INTO brs_prime (id, etablissement_id, dossier_id, eleve_id, nature, montant_centimes, decide_par) VALUES ($1, $2, $3, $4, $5, $6, $7)
             ON CONFLICT (etablissement_id, dossier_id, nature) WHERE statut = 'accordee' DO NOTHING",
        )
        .bind(id)
        .bind(etab)
        .bind(cmd.dossier_id)
        .bind(eleve)
        .bind(&cmd.nature)
        .bind(cmd.montant_centimes)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(refus(
                RefusMetier::Conflit,
                "cette prime est déjà accordée pour ce dossier",
            ));
        }
        let v = b6_prime(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn bourses_prime_annuler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        cmd: MotiverAnnulation,
    ) -> Result<PrimeVue, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        let code = motif(&MOTIFS_ANNULATION, &cmd.motif_code)?;
        self.b0_sans_conflit(etab, acteur, role, "SELECT d.eleve_id FROM brs_prime p JOIN brs_dossier d ON d.etablissement_id = p.etablissement_id AND d.id = p.dossier_id WHERE p.etablissement_id = $1 AND p.id = $2", id).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let cur = sqlx::query(
            "SELECT statut FROM brs_prime WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if cur.get::<String, _>("statut") != "accordee" {
            return Err(refus(RefusMetier::Conflit, "cette prime est déjà annulée"));
        }
        let versee: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_pay_credit WHERE etablissement_id = $1 AND source_prime_id = $2)")
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if versee {
            return Err(refus(
                RefusMetier::Conflit,
                "cette prime est déjà portée au crédit de la famille : elle ne s'annule plus",
            ));
        }
        sqlx::query("UPDATE brs_prime SET statut = 'annulee', motif_code = $3, annule_par = $4, annule_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(&code)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let v = b6_prime(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn bourses_primes_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        dossier: Uuid,
    ) -> Result<Vec<PrimeVue>, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ids: Vec<(Uuid,)> = sqlx::query_as("SELECT id FROM brs_prime WHERE etablissement_id = $1 AND dossier_id = $2 ORDER BY cree_le, id").bind(etab).bind(dossier).fetch_all(&mut *tx).await.map_err(db)?;
        let mut out = Vec::with_capacity(ids.len());
        for (id,) in ids {
            out.push(b6_prime(&mut tx, etab, id).await?);
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    // ── Recours (B7b) ──

    pub async fn bourses_recours_deposer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: DeposerRecours,
    ) -> Result<RecoursVue, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        if !NATURES_RECOURS.contains(&cmd.nature.as_str()) {
            return Err(refus(RefusMetier::Invalide, "nature de recours inconnue"));
        }
        let code = motif(&MOTIFS_RECOURS, &cmd.motif_code)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d = sqlx::query("SELECT eleve_id, statut FROM brs_dossier WHERE etablissement_id = $1 AND id = $2 FOR SHARE").bind(etab).bind(cmd.dossier_id).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        if d.get::<String, _>("statut") != "refusee" {
            return Err(refus(
                RefusMetier::Conflit,
                "un recours ne porte que sur un dossier refusé",
            ));
        }
        let eleve: Uuid = d.get("eleve_id");
        let deja: i64 = sqlx::query_scalar("SELECT count(*) FROM brs_recours WHERE etablissement_id = $1 AND dossier_id = $2 AND statut = 'depose'").bind(etab).bind(cmd.dossier_id).fetch_one(&mut *tx).await.map_err(db)?;
        if deja > 0 {
            return Err(refus(
                RefusMetier::Conflit,
                "un recours est déjà en cours pour ce dossier",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO brs_recours (id, etablissement_id, dossier_id, eleve_id, nature, motif_code, depose_par) VALUES ($1, $2, $3, $4, $5, $6, $7)")
            .bind(id)
            .bind(etab)
            .bind(cmd.dossier_id)
            .bind(eleve)
            .bind(&cmd.nature)
            .bind(&code)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let v = b6_recours(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Décide un recours. Accepté : ouvre un dossier de remplacement (même élève, même campagne) ; rejeté : clôt la contestation.
    pub async fn bourses_recours_decider_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        cmd: DecisionRecours,
    ) -> Result<RecoursVue, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        self.b0_sans_conflit(
            etab,
            acteur,
            role,
            "SELECT eleve_id FROM brs_recours WHERE etablissement_id = $1 AND id = $2",
            id,
        )
        .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let cur = sqlx::query("SELECT r.statut, r.version, r.dossier_id, r.eleve_id, d.campagne_id FROM brs_recours r JOIN brs_dossier d ON d.etablissement_id = r.etablissement_id AND d.id = r.dossier_id WHERE r.etablissement_id = $1 AND r.id = $2 FOR UPDATE OF r")
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if cur.get::<i32, _>("version") != cmd.version {
            return Err(refus(
                RefusMetier::Conflit,
                "le recours a changé depuis votre lecture",
            ));
        }
        if cur.get::<String, _>("statut") != "depose" {
            return Err(refus(RefusMetier::Conflit, "ce recours est déjà décidé"));
        }
        let (eleve, campagne): (Uuid, Uuid) = (cur.get("eleve_id"), cur.get("campagne_id"));
        let remplacant = if cmd.accepte {
            // Un autre dossier actif de l'élève dans la campagne (ouvert entre-temps) interdit le remplacement.
            let actif: i64 = sqlx::query_scalar("SELECT count(*) FROM brs_dossier WHERE etablissement_id = $1 AND campagne_id = $2 AND eleve_id = $3 AND statut NOT IN ('annulee', 'refusee')")
                .bind(etab)
                .bind(campagne)
                .bind(eleve)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
            if actif > 0 {
                return Err(refus(
                    RefusMetier::Conflit,
                    "cet élève a déjà un dossier actif dans cette campagne",
                ));
            }
            let nid = Uuid::new_v4();
            sqlx::query("INSERT INTO brs_dossier (id, etablissement_id, campagne_id, eleve_id, saisi_par) VALUES ($1, $2, $3, $4, $5)").bind(nid).bind(etab).bind(campagne).bind(eleve).bind(acteur).execute(&mut *tx).await.map_err(db)?;
            sqlx::query(
                "INSERT INTO brs_dossier_historique (id, etablissement_id, dossier_id, version, geste, statut, auteur_user_id) VALUES ($1, $2, $3, 1, 'demande', 'demande', $4)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(nid)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            Some(nid)
        } else {
            None
        };
        sqlx::query("UPDATE brs_recours SET statut = $3, dossier_remplacant_id = $4, decide_par = $5, decide_le = now(), version = version + 1 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(if cmd.accepte { "accepte" } else { "rejete" })
            .bind(remplacant)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        b6_evenement(&mut tx, etab, id, eleve, acteur).await?;
        let v = b6_recours(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn bourses_recours_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        dossier: Uuid,
    ) -> Result<Vec<RecoursVue>, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ids: Vec<(Uuid,)> = sqlx::query_as("SELECT id FROM brs_recours WHERE etablissement_id = $1 AND dossier_id = $2 ORDER BY cree_le, id").bind(etab).bind(dossier).fetch_all(&mut *tx).await.map_err(db)?;
        let mut out = Vec::with_capacity(ids.len());
        for (id,) in ids {
            out.push(b6_recours(&mut tx, etab, id).await?);
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    // ── Pilotage (B9) ──

    /// Export CSV du pilotage d'une campagne (même droit que la lecture ; aucune identité).
    pub async fn bourses_pilotage_csv_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
    ) -> Result<String, EntDbError> {
        Ok(self
            .bourses_pilotage_for_actor(etab, acteur, role, campagne)
            .await?
            .en_csv())
    }

    pub async fn bourses_pilotage_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
    ) -> Result<PilotageVue, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM brs_campagne WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(campagne)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?
            == 0
        {
            return Err(introuvable());
        }
        let r = sqlx::query(
            "SELECT count(*) FILTER (WHERE statut = 'demande') AS demandes,
                    count(*) FILTER (WHERE statut = 'instruction') AS instruction,
                    count(*) FILTER (WHERE statut = 'accordee') AS accordees,
                    count(*) FILTER (WHERE statut = 'refusee') AS refusees,
                    count(*) FILTER (WHERE statut = 'annulee') AS annulees,
                    COALESCE(SUM(montant_annuel_centimes) FILTER (WHERE statut = 'accordee'), 0)::bigint AS montant,
                    (AVG(EXTRACT(EPOCH FROM (decide_le - cree_le))) FILTER (WHERE statut IN ('accordee', 'refusee') AND decide_le IS NOT NULL) / 3600.0)::float8 AS delai
               FROM brs_dossier WHERE etablissement_id = $1 AND campagne_id = $2",
        )
        .bind(etab)
        .bind(campagne)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let echelons = sqlx::query(
            "SELECT echelon, count(*) AS n, COALESCE(SUM(montant_annuel_centimes), 0)::bigint AS m FROM brs_dossier
              WHERE etablissement_id = $1 AND campagne_id = $2 AND statut = 'accordee' GROUP BY echelon ORDER BY echelon",
        )
        .bind(etab)
        .bind(campagne)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let primes: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(p.montant_centimes), 0)::bigint FROM brs_prime p JOIN brs_dossier d ON d.etablissement_id = p.etablissement_id AND d.id = p.dossier_id
              WHERE p.etablissement_id = $1 AND d.campagne_id = $2 AND p.statut = 'accordee'",
        )
        .bind(etab)
        .bind(campagne)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let recours: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM brs_recours r JOIN brs_dossier d ON d.etablissement_id = r.etablissement_id AND d.id = r.dossier_id
              WHERE r.etablissement_id = $1 AND d.campagne_id = $2 AND r.statut = 'depose'",
        )
        .bind(etab)
        .bind(campagne)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let (dem, ins, acc, ref_, ann): (i64, i64, i64, i64, i64) = (
            r.get("demandes"),
            r.get("instruction"),
            r.get("accordees"),
            r.get("refusees"),
            r.get("annulees"),
        );
        Ok(PilotageVue {
            campagne_id: campagne,
            demandes: dem,
            instruction: ins,
            accordees: acc,
            refusees: ref_,
            annulees: ann,
            taux_instruction_pct: taux_pct(acc + ref_, dem + ins + acc + ref_),
            delai_moyen_heures: r.get::<Option<f64>, _>("delai").map(|h| h.round() as i64),
            montant_accorde_centimes: r.get("montant"),
            par_echelon: echelons
                .into_iter()
                .map(|e| EchelonPilotage {
                    echelon: e.get("echelon"),
                    dossiers: e.get("n"),
                    montant_centimes: e.get("m"),
                })
                .collect(),
            primes_centimes: primes,
            recours_ouverts: recours,
        })
    }

    // ── Famille ──

    /// Primes et aides locales publiées des enfants de la personne connectée (ou d'elle-même, majeure).
    pub async fn bourses_mes_aides_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<AidesFamilleVue, EntDbError> {
        if !matches!(
            ent_auth::Role::parse(role),
            Some(ent_auth::Role::Parent | ent_auth::Role::Eleve)
        ) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let primes = sqlx::query(&format!(
            "SELECT e.prenom, x.nature, x.montant_centimes, c.annee_scolaire
               FROM brs_prime x JOIN brs_dossier d ON d.etablissement_id = x.etablissement_id AND d.id = x.dossier_id
               JOIN brs_campagne c ON c.etablissement_id = d.etablissement_id AND c.id = d.campagne_id
               JOIN ent_eleve e ON e.etablissement_id = x.etablissement_id AND e.id = x.eleve_id
              WHERE x.etablissement_id = $1 AND x.statut = 'accordee' AND {MONTANTS_VISIBLES}
              ORDER BY c.annee_scolaire DESC, e.prenom, x.nature LIMIT 200"
        ))
        .bind(etab)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let aides = sqlx::query(&format!(
            "SELECT e.prenom, p.libelle, p.financeur, p.cible, x.montant_centimes, p.annee_scolaire
               FROM brs_aide_attribution x JOIN brs_aide_dispositif p ON p.etablissement_id = x.etablissement_id AND p.id = x.dispositif_id
               JOIN ent_eleve e ON e.etablissement_id = x.etablissement_id AND e.id = x.eleve_id
              WHERE x.etablissement_id = $1 AND x.statut = 'accordee' AND p.publie_le IS NOT NULL AND {MONTANTS_VISIBLES}
              ORDER BY p.annee_scolaire DESC, e.prenom, p.libelle LIMIT 200"
        ))
        .bind(etab)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(AidesFamilleVue {
            primes: primes
                .into_iter()
                .map(|r| PrimeFamilleVue {
                    eleve_prenom: r.get("prenom"),
                    nature_libelle: libelle_de(&PRIMES, &r.get::<String, _>("nature")).to_string(),
                    montant_centimes: r.get("montant_centimes"),
                    annee_scolaire: r.get("annee_scolaire"),
                })
                .collect(),
            aides_locales: aides
                .into_iter()
                .map(|r| AideFamilleVue {
                    eleve_prenom: r.get("prenom"),
                    dispositif_libelle: r.get("libelle"),
                    financeur_libelle: libelle_de(&FINANCEURS, &r.get::<String, _>("financeur"))
                        .to_string(),
                    cible_libelle: libelle_de(&CIBLES, &r.get::<String, _>("cible")).to_string(),
                    montant_centimes: r.get("montant_centimes"),
                    annee_scolaire: r.get("annee_scolaire"),
                })
                .collect(),
        })
    }
}

/// Pourcentage entier, 0 si le dénominateur est nul.
pub fn taux_pct(num: i64, den: i64) -> i64 {
    if den <= 0 {
        0
    } else {
        (num.saturating_mul(100) / den).clamp(0, 100)
    }
}

async fn b6_dispositif(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<DispositifVue, EntDbError> {
    let r = sqlx::query(
        "SELECT p.id, p.annee_scolaire, p.libelle, p.financeur, p.cible, p.plafond_eleve_centimes, p.budget_centimes, p.publie_le,
                COALESCE((SELECT SUM(a.montant_centimes) FROM brs_aide_attribution a
                           WHERE a.etablissement_id = p.etablissement_id AND a.dispositif_id = p.id AND a.statut = 'accordee'), 0)::bigint AS attribue
           FROM brs_aide_dispositif p WHERE p.etablissement_id = $1 AND p.id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    let (financeur, cible): (String, String) = (r.get("financeur"), r.get("cible"));
    let (budget, attribue): (Option<i64>, i64) = (r.get("budget_centimes"), r.get("attribue"));
    Ok(DispositifVue {
        id: r.get("id"),
        annee_scolaire: r.get("annee_scolaire"),
        libelle: r.get("libelle"),
        financeur_libelle: libelle_de(&FINANCEURS, &financeur).to_string(),
        financeur,
        cible_libelle: libelle_de(&CIBLES, &cible).to_string(),
        cible,
        plafond_eleve_centimes: r.get("plafond_eleve_centimes"),
        budget_centimes: budget,
        attribue_centimes: attribue,
        reste_centimes: budget.map(|b| b - attribue),
        publie: r.get::<Option<DateTime<Utc>>, _>("publie_le").is_some(),
    })
}

async fn b6_attribution(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<AttributionVue, EntDbError> {
    let r = sqlx::query(
        "SELECT a.id, a.dispositif_id, a.eleve_id, e.nom, e.prenom, a.montant_centimes, a.statut, a.motif_code
           FROM brs_aide_attribution a JOIN ent_eleve e ON e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id
          WHERE a.etablissement_id = $1 AND a.id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    let code: Option<String> = r.get("motif_code");
    Ok(AttributionVue {
        id: r.get("id"),
        dispositif_id: r.get("dispositif_id"),
        eleve_id: r.get("eleve_id"),
        eleve_nom: r.get("nom"),
        eleve_prenom: r.get("prenom"),
        montant_centimes: r.get("montant_centimes"),
        statut: r.get("statut"),
        motif_libelle: code
            .as_deref()
            .map(|c| libelle_de(&MOTIFS_ANNULATION, c).to_string()),
    })
}

async fn b6_quotients(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    annee: &str,
) -> Result<Vec<QuotientVue>, EntDbError> {
    let rows = sqlx::query("SELECT eleve_id, annee_scolaire, version, quotient_euros, document_id, saisi_par, cree_le FROM brs_quotient WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_scolaire = $3 ORDER BY version")
        .bind(etab)
        .bind(eleve)
        .bind(annee)
        .fetch_all(conn)
        .await
        .map_err(db)?;
    Ok(rows
        .into_iter()
        .map(|r| QuotientVue {
            eleve_id: r.get("eleve_id"),
            annee_scolaire: r.get("annee_scolaire"),
            version: r.get("version"),
            quotient_euros: r.get("quotient_euros"),
            document_id: r.get("document_id"),
            saisi_par: r.get("saisi_par"),
            cree_le: r.get("cree_le"),
        })
        .collect())
}

async fn b6_prime(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<PrimeVue, EntDbError> {
    let r = sqlx::query("SELECT id, dossier_id, nature, montant_centimes, statut, motif_code FROM brs_prime WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(id)
        .fetch_optional(conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
    let (nature, code): (String, Option<String>) = (r.get("nature"), r.get("motif_code"));
    Ok(PrimeVue {
        id: r.get("id"),
        dossier_id: r.get("dossier_id"),
        nature_libelle: libelle_de(&PRIMES, &nature).to_string(),
        nature,
        montant_centimes: r.get("montant_centimes"),
        statut: r.get("statut"),
        motif_libelle: code
            .as_deref()
            .map(|c| libelle_de(&MOTIFS_ANNULATION, c).to_string()),
    })
}

async fn b6_recours(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<RecoursVue, EntDbError> {
    let r = sqlx::query("SELECT id, dossier_id, nature, statut, motif_code, dossier_remplacant_id, version FROM brs_recours WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(id)
        .fetch_optional(conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
    let code: String = r.get("motif_code");
    Ok(RecoursVue {
        id: r.get("id"),
        dossier_id: r.get("dossier_id"),
        nature: r.get("nature"),
        statut: r.get("statut"),
        motif_libelle: libelle_de(&MOTIFS_RECOURS, &code).to_string(),
        motif_code: code,
        dossier_remplacant_id: r.get("dossier_remplacant_id"),
        version: r.get("version"),
    })
}

/// Enveloppe neutre : l'identifiant du recours seulement (ni statut, ni motif, ni montant).
async fn b6_evenement(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    eleve: Uuid,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    conn.publier(MetierEventDraft {
        etablissement_id: etab,
        type_name: types::RECOURS_DECIDE.to_string(),
        aggregate: AggregateKind::Bourse,
        aggregate_id: id,
        eleve_id: Some(eleve),
        payload: serde_json::json!({ "id": id }),
        actor_user_id: Some(acteur.to_string()),
    })
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_cumul_bourse_et_primes_reste_sous_4000_euros() {
        assert!(cumul_admis(300_000, 50_000, 50_000));
        assert!(!cumul_admis(300_000, 50_000, 50_001));
        assert!(!cumul_admis(i64::MAX, 1, 1));
    }

    #[test]
    fn le_taux_est_un_pourcentage_entier_borne() {
        assert_eq!(taux_pct(1, 3), 33);
        assert_eq!(taux_pct(5, 5), 100);
        assert_eq!(taux_pct(1, 0), 0);
    }

    #[test]
    fn les_tables_de_codes_sont_fermees_et_libellees() {
        assert!(connu(&PRIMES, "merite") && !connu(&PRIMES, "luxe"));
        assert_eq!(libelle_de(&FINANCEURS, "region"), "Région");
        assert!(motif(&MOTIFS_RECOURS, "n'importe quoi").is_err());
        assert!(motif(&MOTIFS_ANNULATION, "doublon").is_ok());
    }
}
