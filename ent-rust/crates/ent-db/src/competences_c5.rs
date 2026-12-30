//! Socle 22 (compétences), lot C5 : attestations (`22_COMPETENCES.md` §11, §13.4, §17.5 CMP-115, CMP-180, CMP-183 à CMP-187,
//! CMP-209, R-C15). Migration 2449.
//!
//! Une attestation est un **fait daté** (obtenue le …, par …), pas un niveau de maîtrise : elle ne se déduit jamais d'un
//! positionnement. Statuts : `obtenue`, `non_obtenue`, `dispense` (sans motif, CC-39), `annulee`.
//!
//! - **Types** : les six types nationaux (ASSN, ASSR 1, ASSR 2, AER, PSC, Pix) sont repris à la demande dans l'établissement
//!   (en lecture, opération idempotente) ; l'établissement ajoute les siens (D-022) et peut en archiver.
//! - **Saisie en liste** (CMP-180, CMP-186) : tout ou rien ; une ligne par élève ; un élève qui a déjà une attestation active du
//!   type se corrige, il ne se ressaisit pas. Le professeur saisit pour les élèves de ses classes ; le secrétariat pour tous.
//! - **Correction, renouvellement, annulation** (CMP-183) : motif obligatoire ; ancien état gardé à l'historique en ajout seul ;
//!   version contrôlée (modification concurrente refusée).
//! - **Lecture** : la famille et l'élève ne voient que les attestations `obtenue` (R-C15 : « non obtenue » n'est jamais transmise
//!   à un tiers, « dispensé » ne se montre pas) ; un responsable sous restriction ne lit rien.
//! - **Alertes** (CMP-185) : attestations à renouveler (durée de validité) et manquantes d'une classe pour un type (CMP-184).
//!
//! Hors de ce lot : émission du document (socle 7, CMP-182) et duplicata (CMP-189), import de fichier Pix/ASSR (CMP-181),
//! alerte envoyée à l'élève (CMP-188), attestations attendues par niveau.

use chrono::{DateTime, Datelike, Months, NaiveDate, Utc};
use ent_auth::{Action, Role};
use ent_events::{AggregateKind, MetierEventDraft};
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::evaluations_v15::famille_peut_lire_bulletins;
use crate::outbox::Publier;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus, texte_ligne};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const ATTESTATION_ENREGISTREE: &str = "competences.attestation_enregistree";
    pub const ATTESTATION_CORRIGEE: &str = "competences.attestation_corrigee";
}

const CODE_MAX: usize = 40;
const LIBELLE_MAX: usize = 160;
const MOTIF_MAX: usize = 300;
const REFERENCE_MAX: usize = 80;
const LISTE_MAX: usize = 500;

// ───────────────────────────── Vues ─────────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct TypeAttestationVue {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    /// Code du type national dont il est issu (`assn`, `assr1`…), absent pour un type propre à l'établissement.
    pub national: Option<String>,
    pub duree_validite_mois: Option<i16>,
    pub archive: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct AttestationVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub type_id: Uuid,
    pub type_code: String,
    pub type_libelle: String,
    pub statut: String,
    pub obtenue_le: Option<NaiveDate>,
    pub valable_au: Option<NaiveDate>,
    pub origine: String,
    pub reference_externe: Option<String>,
    pub version: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct HistoriqueVue {
    pub version: i32,
    pub geste: String,
    pub statut: String,
    pub obtenue_le: Option<NaiveDate>,
    pub valable_au: Option<NaiveDate>,
    pub motif: Option<String>,
    pub auteur_user_id: Uuid,
    pub cree_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ARenouvelerVue {
    pub attestation_id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub type_code: String,
    pub type_libelle: String,
    pub valable_au: NaiveDate,
    /// Vrai si la validité est déjà dépassée.
    pub expiree: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ManquanteVue {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
}

// ───────────────────────────── Commandes ─────────────────────────────

#[derive(Debug, Clone, Deserialize)]
pub struct CreerTypeAttestation {
    pub code: String,
    pub libelle: String,
    pub duree_validite_mois: Option<i16>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LigneAttestation {
    pub eleve_id: Uuid,
    /// `obtenue`, `non_obtenue` ou `dispense`.
    pub statut: String,
    /// Obligatoire pour `obtenue`, interdite sinon.
    pub obtenue_le: Option<NaiveDate>,
    pub reference_externe: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SaisirAttestations {
    pub type_id: Uuid,
    /// `saisie` (défaut), `import`, `ecole` (attestation obtenue à l'école, CC-38) ou `reprise`.
    pub origine: Option<String>,
    pub lignes: Vec<LigneAttestation>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CorrigerAttestation {
    /// Version lue par l'auteur de la correction.
    pub version: i32,
    pub statut: String,
    pub obtenue_le: Option<NaiveDate>,
    pub reference_externe: Option<String>,
    /// Obligatoire.
    pub motif: String,
    /// Vrai pour un renouvellement (nouvelle date d'obtention d'un type à durée de validité).
    #[serde(default)]
    pub renouvellement: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AnnulerAttestation {
    pub version: i32,
    pub motif: String,
}

fn statut_saisissable(s: &str) -> bool {
    matches!(s, "obtenue" | "non_obtenue" | "dispense")
}

fn reference_valide(r: &Option<String>) -> Result<Option<String>, EntDbError> {
    match r.as_deref().map(str::trim).filter(|x| !x.is_empty()) {
        None => Ok(None),
        Some(t) if texte_ligne(t, 1, REFERENCE_MAX) => Ok(Some(t.to_string())),
        Some(_) => Err(refus(RefusMetier::Invalide, "référence invalide")),
    }
}

fn motif_valide(m: &str) -> Result<String, EntDbError> {
    let m = m.trim();
    if texte_ligne(m, 1, MOTIF_MAX) {
        Ok(m.to_string())
    } else {
        Err(refus(
            RefusMetier::Invalide,
            "motif obligatoire (300 caractères au plus, sur une ligne)",
        ))
    }
}

/// Fin de validité : date d'obtention + durée du type (CC-41).
pub fn fin_de_validite(obtenue_le: NaiveDate, duree_mois: Option<i16>) -> Option<NaiveDate> {
    let mois = u32::try_from(duree_mois?).ok()?;
    obtenue_le
        .checked_add_months(Months::new(mois))
        .or_else(|| NaiveDate::from_ymd_opt(obtenue_le.year() + 100, 1, 1))
}

/// Contrôle commun d'un état (statut, date) face au jour de l'établissement.
fn etat_valide(
    statut: &str,
    obtenue_le: Option<NaiveDate>,
    aujourdhui: NaiveDate,
) -> Result<(), EntDbError> {
    if !statut_saisissable(statut) {
        return Err(refus(
            RefusMetier::Invalide,
            "statut inconnu (obtenue, non_obtenue, dispense)",
        ));
    }
    match (statut, obtenue_le) {
        ("obtenue", None) => Err(refus(
            RefusMetier::Invalide,
            "une attestation obtenue porte sa date",
        )),
        ("obtenue", Some(d)) if d > aujourdhui => Err(refus(
            RefusMetier::Invalide,
            "la date d'obtention n'est pas dans l'avenir",
        )),
        ("obtenue", Some(d)) if d.year() < 1990 => Err(refus(
            RefusMetier::Invalide,
            "date d'obtention invraisemblable",
        )),
        ("obtenue", Some(_)) => Ok(()),
        (_, Some(_)) => Err(refus(
            RefusMetier::Invalide,
            "seule une attestation obtenue porte une date",
        )),
        (_, None) => Ok(()),
    }
}

impl PgEnt {
    async fn c5_etab(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        action: Action,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, action)
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    // ── Types (CMP-115) ──

    pub async fn competences_attestation_types_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<TypeAttestationVue>, EntDbError> {
        self.c5_etab(etab, acteur, role, Action::CompetencesLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        c5_reprendre_nationaux(&mut tx, etab, acteur).await?;
        let out = c5_types(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    pub async fn competences_attestation_type_creer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: CreerTypeAttestation,
    ) -> Result<TypeAttestationVue, EntDbError> {
        self.c5_etab(etab, acteur, role, Action::CompetencesReferentielsGerer)
            .await?;
        let code = cmd.code.trim().to_string();
        let libelle = cmd.libelle.trim().to_string();
        let code_ok = !code.is_empty()
            && code.len() <= CODE_MAX
            && code
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
        if !code_ok || !texte_ligne(&libelle, 1, LIBELLE_MAX) {
            return Err(refus(
                RefusMetier::Invalide,
                "code ou libellé de type invalide",
            ));
        }
        if cmd
            .duree_validite_mois
            .is_some_and(|d| !(1..=240).contains(&d))
        {
            return Err(refus(
                RefusMetier::Invalide,
                "durée de validité entre 1 et 240 mois",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        c5_reprendre_nationaux(&mut tx, etab, acteur).await?;
        let id = Uuid::new_v4();
        // Le code d'un type national (`assn`…) est réservé : les types nationaux sont déjà repris sous ce code.
        let r = sqlx::query(
            "INSERT INTO cmp_attestation_type (id, etablissement_id, code, libelle, duree_validite_mois, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT (etablissement_id, code) DO NOTHING",
        )
        .bind(id)
        .bind(etab)
        .bind(&code)
        .bind(&libelle)
        .bind(cmd.duree_validite_mois)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(refus(
                RefusMetier::Conflit,
                "un type d'attestation porte déjà ce code",
            ));
        }
        let vue = c5_type(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(vue)
    }

    /// Règle la durée de validité d'un type (national ou propre) ; les attestations déjà saisies gardent leur fin de validité.
    pub async fn competences_attestation_type_regler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        type_id: Uuid,
        duree_validite_mois: Option<i16>,
    ) -> Result<TypeAttestationVue, EntDbError> {
        self.c5_etab(etab, acteur, role, Action::CompetencesReferentielsGerer)
            .await?;
        if duree_validite_mois.is_some_and(|d| !(1..=240).contains(&d)) {
            return Err(refus(
                RefusMetier::Invalide,
                "durée de validité entre 1 et 240 mois",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query("UPDATE cmp_attestation_type SET duree_validite_mois = $3, modifie_le = now() WHERE etablissement_id = $1 AND id = $2 AND archive_le IS NULL")
            .bind(etab)
            .bind(type_id)
            .bind(duree_validite_mois)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        let vue = c5_type(&mut tx, etab, type_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(vue)
    }

    pub async fn competences_attestation_type_archiver_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        type_id: Uuid,
    ) -> Result<TypeAttestationVue, EntDbError> {
        self.c5_etab(etab, acteur, role, Action::CompetencesReferentielsGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query("UPDATE cmp_attestation_type SET archive_le = COALESCE(archive_le, now()), modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(type_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        let vue = c5_type(&mut tx, etab, type_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(vue)
    }

    // ── CMP-180, CMP-186 : saisie en liste ──

    pub async fn competences_attestations_saisir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: SaisirAttestations,
    ) -> Result<Vec<AttestationVue>, EntDbError> {
        if cmd.lignes.is_empty() || cmd.lignes.len() > LISTE_MAX {
            return Err(refus(
                RefusMetier::Invalide,
                "la liste compte entre 1 et 500 élèves",
            ));
        }
        let origine = cmd.origine.as_deref().unwrap_or("saisie");
        if !matches!(origine, "saisie" | "import" | "ecole" | "reprise") {
            return Err(refus(RefusMetier::Invalide, "origine inconnue"));
        }
        // Une liste ne nomme pas deux fois le même élève.
        let mut vus = std::collections::HashSet::new();
        if !cmd.lignes.iter().all(|l| vus.insert(l.eleve_id)) {
            return Err(refus(
                RefusMetier::Invalide,
                "un élève figure deux fois dans la liste",
            ));
        }
        let aujourdhui = self.aujourdhui_etablissement(etab).await?;
        for l in &cmd.lignes {
            etat_valide(&l.statut, l.obtenue_le, aujourdhui)?;
            reference_valide(&l.reference_externe)?;
        }
        // Droit sur chacun des élèves : professeur sur ses classes, secrétariat sur tous. Un refus arrête toute la liste.
        for l in &cmd.lignes {
            if !self
                .autoriser_eleve(
                    etab,
                    acteur,
                    role,
                    Action::CompetencesAttestationsSaisir,
                    l.eleve_id,
                )
                .await?
            {
                return Err(EntDbError::Forbidden);
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let t = sqlx::query("SELECT duree_validite_mois, archive_le FROM cmp_attestation_type WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(cmd.type_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if t.get::<Option<DateTime<Utc>>, _>("archive_le").is_some() {
            return Err(refus(
                RefusMetier::Conflit,
                "ce type d'attestation est archivé",
            ));
        }
        let duree: Option<i16> = t.get("duree_validite_mois");
        let mut ids = Vec::with_capacity(cmd.lignes.len());
        for l in &cmd.lignes {
            let eleve_ok: Option<(Uuid,)> =
                sqlx::query_as("SELECT id FROM ent_eleve WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(l.eleve_id)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(db)?;
            if eleve_ok.is_none() {
                return Err(introuvable());
            }
            let deja: Option<(Uuid, String, i32)> = sqlx::query_as(
                "SELECT id, statut, version FROM cmp_attestation WHERE etablissement_id = $1 AND eleve_id = $2 AND type_id = $3 AND statut <> 'annulee' FOR UPDATE",
            )
            .bind(etab)
            .bind(l.eleve_id)
            .bind(cmd.type_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            let reference = reference_valide(&l.reference_externe)?;
            let valable_au = l.obtenue_le.and_then(|d| fin_de_validite(d, duree));
            if let Some((id, statut, version)) = deja {
                // Un premier essai « non obtenu » figure parmi les manquants : la nouvelle saisie le remplace, historique gardé.
                if statut != "non_obtenue" {
                    return Err(refus(
                        RefusMetier::Conflit,
                        "un élève a déjà cette attestation : corrigez-la ou annulez-la",
                    ));
                }
                sqlx::query(
                    "UPDATE cmp_attestation SET statut = $3, obtenue_le = $4, valable_au = $5, reference_externe = $6, version = version + 1, modifie_le = now()
                      WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(etab)
                .bind(id)
                .bind(&l.statut)
                .bind(l.obtenue_le)
                .bind(valable_au)
                .bind(&reference)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                c5_historique(
                    &mut tx,
                    etab,
                    id,
                    version + 1,
                    "correction",
                    Some("Nouvelle saisie après un essai non obtenu"),
                    acteur,
                )
                .await?;
                c5_evenement(
                    &mut tx,
                    etab,
                    types::ATTESTATION_CORRIGEE,
                    id,
                    l.eleve_id,
                    acteur,
                )
                .await?;
                ids.push(id);
                continue;
            }
            let id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO cmp_attestation (id, etablissement_id, eleve_id, type_id, statut, obtenue_le, valable_au, origine, reference_externe, saisi_par)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
            )
            .bind(id)
            .bind(etab)
            .bind(l.eleve_id)
            .bind(cmd.type_id)
            .bind(&l.statut)
            .bind(l.obtenue_le)
            .bind(valable_au)
            .bind(origine)
            .bind(&reference)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            c5_historique(&mut tx, etab, id, 1, "saisie", None, acteur).await?;
            c5_evenement(
                &mut tx,
                etab,
                types::ATTESTATION_ENREGISTREE,
                id,
                l.eleve_id,
                acteur,
            )
            .await?;
            ids.push(id);
        }
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            out.push(c5_attestation(&mut tx, etab, id).await?);
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    // ── CMP-183 : corriger, renouveler, annuler ──

    pub async fn competences_attestation_corriger_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        cmd: CorrigerAttestation,
    ) -> Result<AttestationVue, EntDbError> {
        self.c5_etab(etab, acteur, role, Action::CompetencesAttestationsCorriger)
            .await?;
        let motif = motif_valide(&cmd.motif)?;
        let reference = reference_valide(&cmd.reference_externe)?;
        let aujourdhui = self.aujourdhui_etablissement(etab).await?;
        etat_valide(&cmd.statut, cmd.obtenue_le, aujourdhui)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (version, statut_actuel, duree) = c5_verrouiller(&mut tx, etab, id).await?;
        if statut_actuel == "annulee" {
            return Err(refus(
                RefusMetier::Conflit,
                "une attestation annulée ne se corrige pas : saisissez-la à nouveau",
            ));
        }
        if version != cmd.version {
            return Err(refus(
                RefusMetier::Conflit,
                "l'attestation a été modifiée entre-temps : relisez-la",
            ));
        }
        let valable_au = cmd.obtenue_le.and_then(|d| fin_de_validite(d, duree));
        sqlx::query(
            "UPDATE cmp_attestation SET statut = $3, obtenue_le = $4, valable_au = $5, reference_externe = $6, version = version + 1, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(&cmd.statut)
        .bind(cmd.obtenue_le)
        .bind(valable_au)
        .bind(&reference)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let geste = if cmd.renouvellement {
            "renouvellement"
        } else {
            "correction"
        };
        c5_historique(&mut tx, etab, id, version + 1, geste, Some(&motif), acteur).await?;
        let eleve = c5_eleve_de(&mut tx, etab, id).await?;
        c5_evenement(
            &mut tx,
            etab,
            types::ATTESTATION_CORRIGEE,
            id,
            eleve,
            acteur,
        )
        .await?;
        let vue = c5_attestation(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(vue)
    }

    pub async fn competences_attestation_annuler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        cmd: AnnulerAttestation,
    ) -> Result<AttestationVue, EntDbError> {
        self.c5_etab(etab, acteur, role, Action::CompetencesAttestationsCorriger)
            .await?;
        let motif = motif_valide(&cmd.motif)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (version, statut_actuel, _) = c5_verrouiller(&mut tx, etab, id).await?;
        if statut_actuel == "annulee" {
            return Err(refus(RefusMetier::Conflit, "attestation déjà annulée"));
        }
        if version != cmd.version {
            return Err(refus(
                RefusMetier::Conflit,
                "l'attestation a été modifiée entre-temps : relisez-la",
            ));
        }
        sqlx::query("UPDATE cmp_attestation SET statut = 'annulee', version = version + 1, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        c5_historique(
            &mut tx,
            etab,
            id,
            version + 1,
            "annulation",
            Some(&motif),
            acteur,
        )
        .await?;
        let eleve = c5_eleve_de(&mut tx, etab, id).await?;
        c5_evenement(
            &mut tx,
            etab,
            types::ATTESTATION_CORRIGEE,
            id,
            eleve,
            acteur,
        )
        .await?;
        let vue = c5_attestation(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(vue)
    }

    // ── Lectures ──

    /// Attestations d'un élève. Famille et élève : `obtenue` seulement (R-C15) et seulement si la lecture des bulletins
    /// leur est ouverte. Personnel : toutes celles de sa portée sauf les annulées, réservées à qui corrige.
    pub async fn competences_attestations_eleve_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Vec<AttestationVue>, EntDbError> {
        let r = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        // Même règle que les notes : lien « voir les notes » du responsable, compte de l'élève, portée du personnel.
        if !self.actor_can_read_notes(etab, acteur, role, eleve).await? {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (statuts, ok): (&[&str], bool) = match r {
            Role::Parent | Role::Eleve => (
                &["obtenue"],
                famille_peut_lire_bulletins(&mut tx, etab, acteur, r, eleve, Utc::now()).await?,
            ),
            _ => {
                let voit_tout = self
                    .a_action_etablissement_conn(
                        &mut tx,
                        etab,
                        acteur,
                        role,
                        Action::CompetencesAttestationsCorriger,
                    )
                    .await?;
                let saisit = !voit_tout
                    && self
                        .autoriser_eleve(
                            etab,
                            acteur,
                            role,
                            Action::CompetencesAttestationsSaisir,
                            eleve,
                        )
                        .await?;
                if voit_tout {
                    (&["obtenue", "non_obtenue", "dispense", "annulee"], true)
                } else if saisit {
                    (&["obtenue", "non_obtenue", "dispense"], true)
                } else {
                    (&["obtenue"], true)
                }
            }
        };
        if !ok {
            return Err(EntDbError::Forbidden);
        }
        let statuts: Vec<String> = statuts.iter().map(|s| (*s).to_string()).collect();
        let ids: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT a.id FROM cmp_attestation a JOIN cmp_attestation_type t ON t.etablissement_id = a.etablissement_id AND t.id = a.type_id
              WHERE a.etablissement_id = $1 AND a.eleve_id = $2 AND a.statut = ANY($3) ORDER BY t.libelle, a.cree_le",
        )
        .bind(etab)
        .bind(eleve)
        .bind(&statuts)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::with_capacity(ids.len());
        for (id,) in ids {
            out.push(c5_attestation(&mut tx, etab, id).await?);
        }
        Ok(out)
    }

    /// CMP-182 : le document d'une attestation **obtenue**, pour qui peut la lire (famille et élève compris).
    pub async fn competences_attestation_document_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(String, Vec<u8>), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ligne: Option<(Uuid, String, String, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT e.id, e.prenom, e.nom, e.date_naissance FROM cmp_attestation a
               JOIN ent_eleve e ON e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id
              WHERE a.etablissement_id = $1 AND a.id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let (eleve, prenom, nom, naissance) = ligne.ok_or_else(introuvable)?;
        // La liste applique le droit et ne montre à la famille que ce qui est « obtenue » : hors d'elle, « introuvable ».
        let a = self
            .competences_attestations_eleve_for_actor(etab, acteur, role, eleve)
            .await?
            .into_iter()
            .find(|a| a.id == id && a.statut == "obtenue")
            .ok_or_else(introuvable)?;
        let etablissement = self.eva_nom_etablissement(etab).await?;
        let date = |d: NaiveDate| d.format("%d/%m/%Y").to_string();
        let mut champs = vec![("Élève".to_string(), format!("{prenom} {nom}"))];
        if let Some(n) = naissance {
            champs.push(("Né(e) le".to_string(), date(n)));
        }
        champs.push(("Attestation".to_string(), a.type_libelle.clone()));
        if let Some(o) = a.obtenue_le {
            champs.push(("Obtenue le".to_string(), date(o)));
        }
        if let Some(v) = a.valable_au {
            champs.push(("Valable jusqu'au".to_string(), date(v)));
        }
        if let Some(r) = &a.reference_externe {
            champs.push(("Référence".to_string(), r.clone()));
        }
        let mut habillage = ent_pdf::Habillage::simple(&etablissement);
        habillage.etablissement = etablissement.clone();
        let contenu = ent_pdf::Contenu {
            gabarit: ent_pdf::Gabarit::Attestation,
            titre: "Attestation".to_string(),
            blocs: vec![
                ent_pdf::Bloc::Champs(champs),
                ent_pdf::Bloc::Paragraphe(
                    "Document établi d'après le registre des attestations de l'établissement."
                        .to_string(),
                ),
            ],
            ..ent_pdf::Contenu::default()
        };
        let meta = ent_pdf::Meta {
            titre: a.type_libelle,
            auteur: etablissement,
            creation: None,
        };
        Ok((
            format!("attestation-{}.pdf", a.type_code),
            ent_pdf::rendre_document(meta, &habillage, &contenu),
        ))
    }

    /// Historique d'une attestation (CC-40) : secrétariat et direction.
    pub async fn competences_attestation_historique_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<Vec<HistoriqueVue>, EntDbError> {
        self.c5_etab(etab, acteur, role, Action::CompetencesAttestationsCorriger)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        c5_eleve_de(&mut tx, etab, id).await?;
        let rows = sqlx::query(
            "SELECT version, geste, statut, obtenue_le, valable_au, motif, auteur_user_id, cree_le FROM cmp_attestation_historique
              WHERE etablissement_id = $1 AND attestation_id = $2 ORDER BY version",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(rows
            .iter()
            .map(|r| HistoriqueVue {
                version: r.get("version"),
                geste: r.get("geste"),
                statut: r.get("statut"),
                obtenue_le: r.get("obtenue_le"),
                valable_au: r.get("valable_au"),
                motif: r.get("motif"),
                auteur_user_id: r.get("auteur_user_id"),
                cree_le: r.get("cree_le"),
            })
            .collect())
    }

    /// CMP-185 : attestations obtenues dont la validité se termine dans les `dans_jours` jours (défaut 60) ou est dépassée.
    pub async fn competences_attestations_a_renouveler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        dans_jours: Option<i64>,
    ) -> Result<Vec<ARenouvelerVue>, EntDbError> {
        self.c5_etab(etab, acteur, role, Action::CompetencesAttestationsCorriger)
            .await?;
        let jours = dans_jours.unwrap_or(60).clamp(0, 730);
        let aujourdhui = self.aujourdhui_etablissement(etab).await?;
        let limite = aujourdhui + chrono::Duration::days(jours);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(
            "SELECT a.id, a.eleve_id, e.nom, e.prenom, t.code, t.libelle, a.valable_au FROM cmp_attestation a
               JOIN cmp_attestation_type t ON t.etablissement_id = a.etablissement_id AND t.id = a.type_id
               JOIN ent_eleve e ON e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id AND e.status = 'actif'
              WHERE a.etablissement_id = $1 AND a.statut = 'obtenue' AND a.valable_au IS NOT NULL AND a.valable_au <= $2
              ORDER BY a.valable_au, a.id LIMIT 1000",
        )
        .bind(etab)
        .bind(limite)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(rows
            .iter()
            .map(|r| {
                let fin: NaiveDate = r.get("valable_au");
                ARenouvelerVue {
                    attestation_id: r.get("id"),
                    eleve_id: r.get("eleve_id"),
                    nom: r.get("nom"),
                    prenom: r.get("prenom"),
                    type_code: r.get("code"),
                    type_libelle: r.get("libelle"),
                    valable_au: fin,
                    expiree: fin < aujourdhui,
                }
            })
            .collect())
    }

    /// CMP-184 : élèves actifs d'une classe sans attestation `obtenue` du type (ni « dispense », qui n'est pas un manque).
    pub async fn competences_attestations_manquantes_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        type_id: Uuid,
        classe_id: Uuid,
    ) -> Result<Vec<ManquanteVue>, EntDbError> {
        self.c5_etab(etab, acteur, role, Action::CompetencesAttestationsCorriger)
            .await?;
        let aujourdhui = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let existe: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM cmp_attestation_type WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(type_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if existe.is_none() {
            return Err(introuvable());
        }
        let rows = sqlx::query(
            "SELECT e.id, e.nom, e.prenom FROM ent_eleve e
              WHERE e.etablissement_id = $1 AND e.status = 'actif'
                AND EXISTS (SELECT 1 FROM ent_affectation f WHERE f.etablissement_id = e.etablissement_id AND f.eleve_id = e.id
                               AND f.classe_id = $2 AND f.date_debut <= $4 AND (f.date_fin IS NULL OR f.date_fin >= $4))
                AND NOT EXISTS (SELECT 1 FROM cmp_attestation a WHERE a.etablissement_id = e.etablissement_id AND a.eleve_id = e.id
                                   AND a.type_id = $3 AND a.statut IN ('obtenue', 'dispense'))
              ORDER BY e.nom, e.prenom, e.id",
        )
        .bind(etab)
        .bind(classe_id)
        .bind(type_id)
        .bind(aujourdhui)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(rows
            .iter()
            .map(|r| ManquanteVue {
                eleve_id: r.get("id"),
                nom: r.get("nom"),
                prenom: r.get("prenom"),
            })
            .collect())
    }
}

// ───────────────────────────── Aides ─────────────────────────────

/// Reprend dans l'établissement les types nationaux qui n'y sont pas encore (idempotent).
async fn c5_reprendre_nationaux(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO cmp_attestation_type (id, etablissement_id, ref_type_id, code, libelle, cree_par)
         SELECT gen_random_uuid(), $1, r.id, r.code, r.libelle, $2 FROM ref_cmp_attestation_type r
         ON CONFLICT (etablissement_id, code) DO NOTHING",
    )
    .bind(etab)
    .bind(acteur)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

async fn c5_type(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<TypeAttestationVue, EntDbError> {
    let r = sqlx::query(
        "SELECT t.id, t.code, t.libelle, r.code AS national, t.duree_validite_mois, t.archive_le FROM cmp_attestation_type t
           LEFT JOIN ref_cmp_attestation_type r ON r.id = t.ref_type_id WHERE t.etablissement_id = $1 AND t.id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    Ok(c5_type_vue(&r))
}

fn c5_type_vue(r: &sqlx::postgres::PgRow) -> TypeAttestationVue {
    TypeAttestationVue {
        id: r.get("id"),
        code: r.get("code"),
        libelle: r.get("libelle"),
        national: r.get("national"),
        duree_validite_mois: r.get("duree_validite_mois"),
        archive: r.get::<Option<DateTime<Utc>>, _>("archive_le").is_some(),
    }
}

async fn c5_types(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<Vec<TypeAttestationVue>, EntDbError> {
    let rows = sqlx::query(
        "SELECT t.id, t.code, t.libelle, r.code AS national, t.duree_validite_mois, t.archive_le FROM cmp_attestation_type t
           LEFT JOIN ref_cmp_attestation_type r ON r.id = t.ref_type_id WHERE t.etablissement_id = $1 ORDER BY t.libelle, t.code",
    )
    .bind(etab)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(rows.iter().map(c5_type_vue).collect())
}

async fn c5_attestation(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<AttestationVue, EntDbError> {
    let r = sqlx::query(
        "SELECT a.id, a.eleve_id, a.type_id, t.code, t.libelle, a.statut, a.obtenue_le, a.valable_au, a.origine, a.reference_externe, a.version
           FROM cmp_attestation a JOIN cmp_attestation_type t ON t.etablissement_id = a.etablissement_id AND t.id = a.type_id
          WHERE a.etablissement_id = $1 AND a.id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    Ok(AttestationVue {
        id: r.get("id"),
        eleve_id: r.get("eleve_id"),
        type_id: r.get("type_id"),
        type_code: r.get("code"),
        type_libelle: r.get("libelle"),
        statut: r.get("statut"),
        obtenue_le: r.get("obtenue_le"),
        valable_au: r.get("valable_au"),
        origine: r.get("origine"),
        reference_externe: r.get("reference_externe"),
        version: r.get("version"),
    })
}

/// Verrouille l'attestation et rend (version, statut, durée de validité du type).
async fn c5_verrouiller(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<(i32, String, Option<i16>), EntDbError> {
    let r = sqlx::query(
        "SELECT a.version, a.statut, t.duree_validite_mois FROM cmp_attestation a
           JOIN cmp_attestation_type t ON t.etablissement_id = a.etablissement_id AND t.id = a.type_id
          WHERE a.etablissement_id = $1 AND a.id = $2 FOR UPDATE OF a",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    Ok((
        r.get("version"),
        r.get("statut"),
        r.get("duree_validite_mois"),
    ))
}

async fn c5_eleve_de(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<Uuid, EntDbError> {
    let r: Option<(Uuid,)> = sqlx::query_as(
        "SELECT eleve_id FROM cmp_attestation WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    r.map(|(e,)| e).ok_or_else(introuvable)
}

/// Copie l'état courant de l'attestation à l'historique (ajout seul).
async fn c5_historique(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    version: i32,
    geste: &str,
    motif: Option<&str>,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO cmp_attestation_historique (id, etablissement_id, attestation_id, version, geste, statut, obtenue_le, valable_au, origine,
                reference_externe, motif, auteur_user_id)
         SELECT $1, etablissement_id, id, $3, $4, statut, obtenue_le, valable_au, origine, reference_externe, $5, $6
           FROM cmp_attestation WHERE etablissement_id = $2 AND id = $7",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(version)
    .bind(geste)
    .bind(motif)
    .bind(acteur)
    .bind(id)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// Enveloppe neutre : identifiants seulement, jamais un statut ni une date (R-V17).
async fn c5_evenement(
    conn: &mut PgConnection,
    etab: Uuid,
    type_name: &str,
    id: Uuid,
    eleve: Uuid,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    conn.publier(MetierEventDraft {
        etablissement_id: etab,
        type_name: type_name.to_string(),
        aggregate: AggregateKind::Competence,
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

    fn d(y: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, j).unwrap()
    }

    #[test]
    fn la_fin_de_validite_ajoute_la_duree_du_type() {
        assert_eq!(
            fin_de_validite(d(2026, 3, 15), Some(24)),
            Some(d(2028, 3, 15))
        );
        assert_eq!(
            fin_de_validite(d(2026, 1, 31), Some(1)),
            Some(d(2026, 2, 28))
        );
        assert_eq!(fin_de_validite(d(2026, 3, 15), None), None);
    }

    #[test]
    fn un_etat_se_controle_contre_le_statut_et_la_date() {
        let jour = d(2026, 12, 5);
        assert!(etat_valide("obtenue", Some(d(2026, 6, 1)), jour).is_ok());
        assert!(
            etat_valide("obtenue", None, jour).is_err(),
            "obtenue sans date"
        );
        assert!(
            etat_valide("obtenue", Some(d(2027, 1, 1)), jour).is_err(),
            "date dans l'avenir"
        );
        assert!(
            etat_valide("non_obtenue", Some(d(2026, 6, 1)), jour).is_err(),
            "date sans obtention"
        );
        assert!(etat_valide("dispense", None, jour).is_ok());
        assert!(
            etat_valide("annulee", None, jour).is_err(),
            "l'annulation a son geste"
        );
        assert!(etat_valide("inconnu", None, jour).is_err());
    }
}
