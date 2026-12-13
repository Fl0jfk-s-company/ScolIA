//! Socle 37 (orientation), lot OR3 : entretiens d'orientation, rencontres obligatoires de 3e et de 2de, faits partagés par la
//! psychologue, fil de parcours d'un élève (`docs/socles/37_ORIENTATION.md` §8, §19.3, §23). Migration 2744.
//!
//! - **Entretien** (ORI-150 à 153) : demandé, fixé, tenu avec un **compte rendu minimal** (points abordés 1500 caractères, suites
//!   800), annulé avec motif. Les **suites** ne deviennent visibles de la famille et de l'élève que **publiées** par l'auteur (R-OR20,
//!   portail : lots suivants). Le compte rendu n'est lu que par l'auteur et par qui tient les entretiens de cet élève ; qui ne
//!   fait que lire le parcours voit le fait « entretien tenu », jamais son contenu.
//! - **Rencontres obligatoires** (ORI-154 à 158, R-OR9) : la direction ouvre la campagne pour des niveaux (3e et 2de) ; une ligne
//!   par élève, suivie « attendue → proposée → faite / refusée / impossible (motif) ». Une rencontre faite peut renvoyer à
//!   l'entretien qui l'atteste. Aucune rencontre collective ne compte pour les absents (le suivi est individuel).
//! - **Psychologue** (ORI-161, R-OR21) : elle **choisit** de partager un fait (« entretien tenu le … »), sans contenu ; par défaut
//!   rien. Le dossier de la psychologue reste au socle 36 : la demande d'entretien avec elle est enregistrée ici (`avec_psy`) et sa
//!   transmission arrivera avec ce socle.
//! - **Fil de parcours** (§9, lecture minimale) : entretiens tenus, faits partagés, état de la rencontre, activités suivies.
//!
//! Droits (jugés **élève par élève**, D-022) : `orientation.entretien_tenir` (demander, fixer, tenir, annuler, marquer les
//! rencontres ; direction et vie scolaire par défaut, le professeur principal par sa mission), `orientation.parcours_lire` (lire
//! sans compte rendu ; le professeur pour ses classes), `orientation.fait_psy_partager` (la psychologue). Ouvrir la campagne :
//! `orientation.plan_gerer`.
//!
//! Hors de ce lot : demande par l'élève ou la famille, créneau de l'agenda (19), transmission au socle 36, réunion collective.

use std::collections::HashSet;

use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Action;
use ent_events::{AggregateKind, MetierEventDraft};
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::outbox::Publier;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus, texte_ligne};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const ENTRETIEN_DEMANDE: &str = "orientation.entretien_demande";
    pub const ENTRETIEN_TENU: &str = "orientation.entretien_tenu";
    pub const RENCONTRES_OUVERTES: &str = "orientation.rencontres_ouvertes";
    pub const RENCONTRE_PROPOSEE: &str = "orientation.rencontre_proposee";
    pub const RENCONTRE_FAITE: &str = "orientation.rencontre_faite";
}

const LISTE_MAX: i64 = 2000;
pub const NATURES_ENTRETIEN: [&str; 4] = ["orientation", "rencontre_obligatoire", "projet_motive", "reorientation"];
pub const QUALITES_PARTICIPANT: [&str; 6] = ["eleve", "titulaire", "pp", "referent", "direction", "autre"];
pub const ETATS_RENCONTRE: [&str; 5] = ["attendue", "proposee", "faite", "refusee", "impossible"];

// ───────────────────────────── Règles pures ─────────────────────────────

/// Un état de rencontre qui exige un motif (le refus de la famille, l'impossibilité) : R-OR9.
pub fn rencontre_exige_motif(etat: &str) -> bool {
    matches!(etat, "refusee" | "impossible")
}

/// La rencontre est « à relancer » tant qu'elle n'est ni faite ni définitivement écartée.
pub fn rencontre_a_relancer(etat: &str) -> bool {
    matches!(etat, "attendue" | "proposee")
}

/// Synthèse d'un tableau de rencontres : nombre de lignes dans chaque état.
pub fn compter_etats(etats: &[&str]) -> [(&'static str, i64); 5] {
    ETATS_RENCONTRE.map(|e| (e, etats.iter().filter(|x| **x == e).count() as i64))
}

fn bloc_opt(t: Option<&str>, max: usize, quoi: &'static str) -> Result<Option<String>, EntDbError> {
    match t.map(str::trim).filter(|x| !x.is_empty()) {
        None => Ok(None),
        Some(x) if x.chars().count() <= max => Ok(Some(x.to_string())),
        Some(_) => Err(refus(RefusMetier::Invalide, quoi)),
    }
}

fn ligne_opt(t: Option<&str>, max: usize, quoi: &'static str) -> Result<Option<String>, EntDbError> {
    match t.map(str::trim).filter(|x| !x.is_empty()) {
        None => Ok(None),
        Some(x) if texte_ligne(x, 1, max) => Ok(Some(x.to_string())),
        Some(_) => Err(refus(RefusMetier::Invalide, quoi)),
    }
}

// ───────────────────────────── Vues ─────────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct ParticipantEntretienVue {
    pub personne_id: Uuid,
    pub nom: String,
    pub prenom: Option<String>,
    pub qualite: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct EntretienVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub annee_id: Uuid,
    pub nature: String,
    /// `demande`, `fixe`, `tenu` ou `annule`.
    pub etat: String,
    pub motif: Option<String>,
    pub avec_psy: bool,
    pub prevu_le: Option<DateTime<Utc>>,
    pub tenu_le: Option<DateTime<Utc>>,
    pub auteur: Option<String>,
    /// `true` : le lecteur ne voit que le fait (R-OR20) ; `points_abordes` et `suites` restent vides.
    pub compte_rendu_masque: bool,
    pub points_abordes: Option<String>,
    pub suites: Option<String>,
    pub suites_publiees_le: Option<DateTime<Utc>>,
    pub motif_annulation: Option<String>,
    pub version: i32,
    pub participants: Vec<ParticipantEntretienVue>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RencontreVue {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    /// `attendue`, `proposee`, `faite`, `refusee` ou `impossible`.
    pub etat: String,
    pub motif: Option<String>,
    pub entretien_id: Option<Uuid>,
    pub maj_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SyntheseRencontres {
    pub attendues: i64,
    pub proposees: i64,
    pub faites: i64,
    pub refusees: i64,
    pub impossibles: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct TableauRencontres {
    pub synthese: SyntheseRencontres,
    pub lignes: Vec<RencontreVue>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FaitPsyVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub le: NaiveDate,
    pub libelle: String,
    pub retire: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct FilEntree {
    /// `entretien`, `psy`, `rencontre` ou `activite`.
    pub genre: String,
    pub le: DateTime<Utc>,
    pub libelle: String,
    pub detail: Option<String>,
}

// ───────────────────────────── Commandes ─────────────────────────────

#[derive(Debug, Clone, Deserialize)]
pub struct ParticipantCmd {
    pub personne_id: Uuid,
    pub qualite: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DemanderEntretien {
    pub eleve_id: Uuid,
    pub nature: String,
    #[serde(default)]
    pub motif: Option<String>,
    #[serde(default)]
    pub avec_psy: bool,
    #[serde(default)]
    pub prevu_le: Option<DateTime<Utc>>,
    #[serde(default)]
    pub participants: Vec<ParticipantCmd>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FixerEntretien {
    pub prevu_le: DateTime<Utc>,
    #[serde(default)]
    pub participants: Vec<ParticipantCmd>,
    pub version: i32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TenirEntretien {
    #[serde(default)]
    pub points_abordes: Option<String>,
    #[serde(default)]
    pub suites: Option<String>,
    /// Maintenant si absent.
    #[serde(default)]
    pub tenu_le: Option<DateTime<Utc>>,
    pub version: i32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct VersionEntretien {
    pub version: i32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AnnulerEntretien {
    pub motif: String,
    pub version: i32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OuvrirRencontres {
    pub niveau_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MarquerRencontre {
    pub etat: String,
    #[serde(default)]
    pub motif: Option<String>,
    #[serde(default)]
    pub entretien_id: Option<Uuid>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PartagerFaitPsy {
    pub le: NaiveDate,
    pub libelle: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct FiltreRencontres {
    #[serde(default)]
    pub classe_id: Option<Uuid>,
    #[serde(default)]
    pub etat: Option<String>,
    /// `true` : seulement les rencontres à relancer (attendues ou proposées).
    #[serde(default)]
    pub a_relancer: bool,
}

struct EntretienEtat {
    eleve_id: Uuid,
    annee_id: Uuid,
    nature: String,
    etat: String,
    version: i32,
    auteur: Option<Uuid>,
    suites: Option<String>,
}

impl PgEnt {
    /// Droit sur **cet élève** (portée de l'acteur, D-022).
    async fn or3_sur_eleve(&self, etab: Uuid, acteur: Uuid, role: &str, action: Action, eleve: Uuid) -> Result<(), EntDbError> {
        if self.autoriser_eleve(etab, acteur, role, action, eleve).await? {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Lecture du parcours d'un élève : lire le parcours **ou** tenir ses entretiens. Renvoie `true` si l'acteur tient les entretiens.
    async fn or3_lecture_eleve(&self, etab: Uuid, acteur: Uuid, role: &str, eleve: Uuid) -> Result<bool, EntDbError> {
        if self.autoriser_eleve(etab, acteur, role, Action::OrientationEntretienTenir, eleve).await? {
            return Ok(true);
        }
        if self.autoriser_eleve(etab, acteur, role, Action::OrientationParcoursLire, eleve).await? {
            return Ok(false);
        }
        Err(EntDbError::Forbidden)
    }

    // ───────────── Entretiens ─────────────

    pub async fn orientation_entretien_demander_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, cmd: DemanderEntretien) -> Result<EntretienVue, EntDbError> {
        self.or3_sur_eleve(etab, acteur, role, Action::OrientationEntretienTenir, cmd.eleve_id).await?;
        if !NATURES_ENTRETIEN.contains(&cmd.nature.as_str()) {
            return Err(refus(RefusMetier::Invalide, "nature d'entretien inconnue"));
        }
        let motif = ligne_opt(cmd.motif.as_deref(), 400, "motif : 400 caractères sur une ligne")?;
        participants_valides(&cmd.participants)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_courante(&mut tx, etab).await?;
        let id = Uuid::new_v4();
        let etat = if cmd.prevu_le.is_some() { "fixe" } else { "demande" };
        sqlx::query(
            "INSERT INTO ori_entretien (id, etablissement_id, annee_id, eleve_id, nature, etat, motif, avec_psy, demande_par, prevu_le)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(id)
        .bind(etab)
        .bind(annee)
        .bind(cmd.eleve_id)
        .bind(&cmd.nature)
        .bind(etat)
        .bind(&motif)
        .bind(cmd.avec_psy)
        .bind(acteur)
        .bind(cmd.prevu_le)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        participants_ecrire(&mut tx, etab, id, &cmd.participants).await?;
        evenement(&mut tx, etab, acteur, types::ENTRETIEN_DEMANDE, id, Some(cmd.eleve_id), serde_json::json!({ "nature": cmd.nature, "avec_psy": cmd.avec_psy })).await?;
        let v = entretien_vue(&mut tx, etab, id, true).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Fixe (ou déplace) le rendez-vous d'un entretien demandé ou déjà fixé.
    pub async fn orientation_entretien_fixer_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, id: Uuid, cmd: FixerEntretien) -> Result<EntretienVue, EntDbError> {
        let eleve = self.or3_eleve_de_l_entretien(etab, id).await?;
        self.or3_sur_eleve(etab, acteur, role, Action::OrientationEntretienTenir, eleve).await?;
        participants_valides(&cmd.participants)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = entretien_verrouiller(&mut tx, etab, id, cmd.version).await?;
        if !matches!(e.etat.as_str(), "demande" | "fixe") {
            return Err(refus(RefusMetier::Conflit, "seul un entretien demandé ou fixé se fixe"));
        }
        sqlx::query("UPDATE ori_entretien SET etat = 'fixe', prevu_le = $3, version = version + 1, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(cmd.prevu_le)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if !cmd.participants.is_empty() {
            participants_ecrire(&mut tx, etab, id, &cmd.participants).await?;
        }
        let v = entretien_vue(&mut tx, etab, id, true).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Tient l'entretien : compte rendu minimal ; l'auteur est la personne de l'acteur. Une rencontre obligatoire tenue
    /// marque la rencontre de l'élève « faite » (R-OR9).
    pub async fn orientation_entretien_tenir_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, id: Uuid, cmd: TenirEntretien) -> Result<EntretienVue, EntDbError> {
        let eleve = self.or3_eleve_de_l_entretien(etab, id).await?;
        self.or3_sur_eleve(etab, acteur, role, Action::OrientationEntretienTenir, eleve).await?;
        let points = bloc_opt(cmd.points_abordes.as_deref(), 1500, "points abordés : 1500 caractères au plus")?;
        let suites = bloc_opt(cmd.suites.as_deref(), 800, "suites convenues : 800 caractères au plus")?;
        let tenu_le = cmd.tenu_le.unwrap_or_else(Utc::now);
        if tenu_le > Utc::now() + chrono::Duration::minutes(5) {
            return Err(refus(RefusMetier::Invalide, "un entretien ne se tient pas dans le futur"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = entretien_verrouiller(&mut tx, etab, id, cmd.version).await?;
        if !matches!(e.etat.as_str(), "demande" | "fixe") {
            return Err(refus(RefusMetier::Conflit, "seul un entretien demandé ou fixé se tient"));
        }
        let auteur = personne_de(&mut tx, etab, acteur)
            .await?
            .ok_or_else(|| refus(RefusMetier::Conflit, "aucune fiche de personne n'est rattachée à votre compte : l'auteur du compte rendu est inconnu"))?;
        sqlx::query(
            "UPDATE ori_entretien SET etat = 'tenu', tenu_le = $3, auteur_personne_id = $4, points_abordes = $5, suites = $6,
                    version = version + 1, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(tenu_le)
        .bind(auteur)
        .bind(&points)
        .bind(&suites)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if e.nature == "rencontre_obligatoire" {
            sqlx::query(
                "UPDATE ori_rencontre_attendue SET etat = 'faite', motif = NULL, entretien_id = $4, maj_par = $5, maj_le = now()
                  WHERE etablissement_id = $1 AND annee_id = $2 AND eleve_id = $3",
            )
            .bind(etab)
            .bind(e.annee_id)
            .bind(e.eleve_id)
            .bind(id)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        evenement(&mut tx, etab, acteur, types::ENTRETIEN_TENU, id, Some(e.eleve_id), serde_json::json!({ "nature": e.nature })).await?;
        let v = entretien_vue(&mut tx, etab, id, true).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Publie les suites convenues (visibles de la famille et de l'élève, R-OR20) : l'auteur, ou `orientation.plan_gerer`.
    pub async fn orientation_entretien_publier_suites_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, id: Uuid, cmd: VersionEntretien) -> Result<EntretienVue, EntDbError> {
        let eleve = self.or3_eleve_de_l_entretien(etab, id).await?;
        self.or3_sur_eleve(etab, acteur, role, Action::OrientationEntretienTenir, eleve).await?;
        let direction = self.a_action_etablissement(etab, acteur, role, Action::OrientationPlanGerer).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = entretien_verrouiller(&mut tx, etab, id, cmd.version).await?;
        if e.etat != "tenu" {
            return Err(refus(RefusMetier::Conflit, "seules les suites d'un entretien tenu se publient"));
        }
        if e.suites.is_none() {
            return Err(refus(RefusMetier::Invalide, "aucune suite convenue à publier"));
        }
        let moi = personne_de(&mut tx, etab, acteur).await?;
        if !direction && moi != e.auteur {
            return Err(EntDbError::Forbidden);
        }
        sqlx::query(
            "UPDATE ori_entretien SET suites_publiees_le = COALESCE(suites_publiees_le, now()), version = version + 1, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let v = entretien_vue(&mut tx, etab, id, true).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn orientation_entretien_annuler_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, id: Uuid, cmd: AnnulerEntretien) -> Result<EntretienVue, EntDbError> {
        let eleve = self.or3_eleve_de_l_entretien(etab, id).await?;
        self.or3_sur_eleve(etab, acteur, role, Action::OrientationEntretienTenir, eleve).await?;
        let motif = cmd.motif.trim().to_string();
        if !texte_ligne(&motif, 1, 300) {
            return Err(refus(RefusMetier::Invalide, "motif d'annulation obligatoire (300 caractères au plus)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = entretien_verrouiller(&mut tx, etab, id, cmd.version).await?;
        if !matches!(e.etat.as_str(), "demande" | "fixe") {
            return Err(refus(RefusMetier::Conflit, "seul un entretien demandé ou fixé s'annule"));
        }
        sqlx::query("UPDATE ori_entretien SET etat = 'annule', motif_annulation = $3, version = version + 1, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(&motif)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let v = entretien_vue(&mut tx, etab, id, true).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn orientation_entretien_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, id: Uuid) -> Result<EntretienVue, EntDbError> {
        let eleve = self.or3_eleve_de_l_entretien(etab, id).await?;
        let tient = self.or3_lecture_eleve(etab, acteur, role, eleve).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let moi = personne_de(&mut tx, etab, acteur).await?;
        let auteur = sqlx::query_scalar::<_, Option<Uuid>>("SELECT auteur_personne_id FROM ori_entretien WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let complet = tient || (moi.is_some() && moi == auteur);
        let v = entretien_vue(&mut tx, etab, id, complet).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn orientation_entretiens_eleve_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, eleve: Uuid) -> Result<Vec<EntretienVue>, EntDbError> {
        let tient = self.or3_lecture_eleve(etab, acteur, role, eleve).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let moi = personne_de(&mut tx, etab, acteur).await?;
        let ids: Vec<(Uuid, Option<Uuid>)> = sqlx::query_as(
            "SELECT id, auteur_personne_id FROM ori_entretien WHERE etablissement_id = $1 AND eleve_id = $2
              ORDER BY COALESCE(tenu_le, prevu_le, cree_le) DESC LIMIT 200",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut sortie = Vec::new();
        for (id, auteur) in ids {
            sortie.push(entretien_vue(&mut tx, etab, id, tient || (moi.is_some() && moi == auteur)).await?);
        }
        tx.commit().await.map_err(db)?;
        Ok(sortie)
    }

    async fn or3_eleve_de_l_entretien(&self, etab: Uuid, id: Uuid) -> Result<Uuid, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<(Uuid,)> = sqlx::query_as("SELECT eleve_id FROM ori_entretien WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        r.map(|(e,)| e).ok_or_else(introuvable)
    }

    // ───────────── Rencontres obligatoires ─────────────

    /// ORI-154 : ouvre la campagne pour des niveaux (3e, 2de…) de l'année courante : une rencontre « attendue » par élève
    /// affecté à une classe de ces niveaux aujourd'hui. Idempotent ; ne retire personne. Renvoie le nombre de lignes créées.
    pub async fn orientation_rencontres_ouvrir_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, cmd: OuvrirRencontres) -> Result<i64, EntDbError> {
        if !self.a_action_etablissement(etab, acteur, role, Action::OrientationPlanGerer).await? {
            return Err(EntDbError::Forbidden);
        }
        if cmd.niveau_ids.is_empty() || cmd.niveau_ids.len() > 20 {
            return Err(refus(RefusMetier::Invalide, "indiquez entre 1 et 20 niveaux"));
        }
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_courante(&mut tx, etab).await?;
        let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_niveau WHERE etablissement_id = $1 AND id = ANY($2)")
            .bind(etab)
            .bind(&cmd.niveau_ids)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if n != cmd.niveau_ids.len() as i64 {
            return Err(introuvable());
        }
        let crees = sqlx::query(
            "INSERT INTO ori_rencontre_attendue (id, etablissement_id, annee_id, eleve_id, maj_par)
             SELECT gen_random_uuid(), $1, $2, e.eleve_id, $4 FROM (
                 SELECT DISTINCT af.eleve_id
                   FROM ent_affectation af
                   JOIN ent_classe c ON c.etablissement_id = af.etablissement_id AND c.id = af.classe_id
                  WHERE af.etablissement_id = $1 AND af.annee_id = $2 AND c.annee_id = $2 AND c.niveau_id = ANY($3)
                    AND af.date_debut <= $5 AND (af.date_fin IS NULL OR af.date_fin >= $5)
             ) e
             ON CONFLICT (etablissement_id, annee_id, eleve_id) DO NOTHING",
        )
        .bind(etab)
        .bind(annee)
        .bind(&cmd.niveau_ids)
        .bind(acteur)
        .bind(jour)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected() as i64;
        evenement(&mut tx, etab, acteur, types::RENCONTRES_OUVERTES, annee, None, serde_json::json!({ "annee_id": annee, "crees": crees })).await?;
        tx.commit().await.map_err(db)?;
        Ok(crees)
    }

    /// ORI-158 : tableau des rencontres, limité aux élèves que l'acteur peut suivre (D-022).
    pub async fn orientation_rencontres_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, f: FiltreRencontres) -> Result<TableauRencontres, EntDbError> {
        if let Some(e) = f.etat.as_deref() {
            if !ETATS_RENCONTRE.contains(&e) {
                return Err(refus(RefusMetier::Invalide, "état de rencontre inconnu"));
            }
        }
        let perimetre = self.or3_perimetre(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_courante(&mut tx, etab).await?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        let rows = sqlx::query(&format!(
            "SELECT r.eleve_id, e.nom, e.prenom, r.etat, r.motif, r.entretien_id, r.maj_le,
                    (SELECT c.libelle FROM ent_affectation af JOIN ent_classe c ON c.etablissement_id = af.etablissement_id AND c.id = af.classe_id
                      WHERE af.etablissement_id = r.etablissement_id AND af.eleve_id = r.eleve_id AND af.annee_id = r.annee_id
                        AND af.date_debut <= $3 AND (af.date_fin IS NULL OR af.date_fin >= $3)
                      ORDER BY af.date_debut DESC LIMIT 1) AS classe,
                    (SELECT af.classe_id FROM ent_affectation af
                      WHERE af.etablissement_id = r.etablissement_id AND af.eleve_id = r.eleve_id AND af.annee_id = r.annee_id AND af.classe_id IS NOT NULL
                        AND af.date_debut <= $3 AND (af.date_fin IS NULL OR af.date_fin >= $3)
                      ORDER BY af.date_debut DESC LIMIT 1) AS classe_id
               FROM ori_rencontre_attendue r JOIN ent_eleve e ON e.etablissement_id = r.etablissement_id AND e.id = r.eleve_id
              WHERE r.etablissement_id = $1 AND r.annee_id = $2 AND ($4::text IS NULL OR r.etat = $4)
              ORDER BY lower(e.nom), lower(e.prenom) LIMIT {LISTE_MAX}"
        ))
        .bind(etab)
        .bind(annee)
        .bind(jour)
        .bind(f.etat.as_deref())
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut lignes = Vec::new();
        for r in &rows {
            let eleve: Uuid = r.get("eleve_id");
            if perimetre.as_ref().is_some_and(|p| !p.contains(&eleve)) {
                continue;
            }
            if f.classe_id.is_some() && r.get::<Option<Uuid>, _>("classe_id") != f.classe_id {
                continue;
            }
            let etat: String = r.get("etat");
            if f.a_relancer && !rencontre_a_relancer(&etat) {
                continue;
            }
            lignes.push(RencontreVue {
                eleve_id: eleve,
                nom: r.get("nom"),
                prenom: r.get("prenom"),
                classe: r.get("classe"),
                etat,
                motif: r.get("motif"),
                entretien_id: r.get("entretien_id"),
                maj_le: r.get("maj_le"),
            });
        }
        let etats: Vec<&str> = lignes.iter().map(|l| l.etat.as_str()).collect();
        let c = compter_etats(&etats);
        Ok(TableauRencontres {
            synthese: SyntheseRencontres { attendues: c[0].1, proposees: c[1].1, faites: c[2].1, refusees: c[3].1, impossibles: c[4].1 },
            lignes,
        })
    }

    /// ORI-155 à 157 : proposée, faite, refusée par la famille ou impossible (motif obligatoire pour les deux derniers).
    pub async fn orientation_rencontre_marquer_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, eleve: Uuid, cmd: MarquerRencontre) -> Result<RencontreVue, EntDbError> {
        self.or3_sur_eleve(etab, acteur, role, Action::OrientationEntretienTenir, eleve).await?;
        if !ETATS_RENCONTRE.contains(&cmd.etat.as_str()) || cmd.etat == "attendue" {
            return Err(refus(RefusMetier::Invalide, "état : proposee, faite, refusee ou impossible"));
        }
        let motif = ligne_opt(cmd.motif.as_deref(), 400, "motif : 400 caractères sur une ligne")?;
        if rencontre_exige_motif(&cmd.etat) && motif.is_none() {
            return Err(refus(RefusMetier::Invalide, "indiquez le motif (refus de la famille, impossibilité)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_courante(&mut tx, etab).await?;
        let actuel: Option<(String,)> = sqlx::query_as(
            "SELECT etat FROM ori_rencontre_attendue WHERE etablissement_id = $1 AND annee_id = $2 AND eleve_id = $3 FOR UPDATE",
        )
        .bind(etab)
        .bind(annee)
        .bind(eleve)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if actuel.is_none() {
            return Err(refus(RefusMetier::Conflit, "aucune rencontre n'est attendue pour cet élève : la campagne ne le concerne pas"));
        }
        if let Some(ent) = cmd.entretien_id {
            let (ok,): (i64,) = sqlx::query_as("SELECT count(*) FROM ori_entretien WHERE etablissement_id = $1 AND id = $2 AND eleve_id = $3 AND etat = 'tenu'")
                .bind(etab)
                .bind(ent)
                .bind(eleve)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
            if ok == 0 {
                return Err(refus(RefusMetier::Invalide, "l'entretien indiqué n'est pas un entretien tenu de cet élève"));
            }
        }
        sqlx::query(
            "UPDATE ori_rencontre_attendue SET etat = $4, motif = $5, entretien_id = $6, maj_par = $7, maj_le = now()
              WHERE etablissement_id = $1 AND annee_id = $2 AND eleve_id = $3",
        )
        .bind(etab)
        .bind(annee)
        .bind(eleve)
        .bind(&cmd.etat)
        .bind(&motif)
        .bind(cmd.entretien_id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        match cmd.etat.as_str() {
            "proposee" => evenement(&mut tx, etab, acteur, types::RENCONTRE_PROPOSEE, eleve, Some(eleve), serde_json::json!({ "annee_id": annee })).await?,
            "faite" => evenement(&mut tx, etab, acteur, types::RENCONTRE_FAITE, eleve, Some(eleve), serde_json::json!({ "annee_id": annee })).await?,
            _ => {}
        }
        let r = sqlx::query(
            "SELECT r.eleve_id, e.nom, e.prenom, r.etat, r.motif, r.entretien_id, r.maj_le, NULL::text AS classe
               FROM ori_rencontre_attendue r JOIN ent_eleve e ON e.etablissement_id = r.etablissement_id AND e.id = r.eleve_id
              WHERE r.etablissement_id = $1 AND r.annee_id = $2 AND r.eleve_id = $3",
        )
        .bind(etab)
        .bind(annee)
        .bind(eleve)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(RencontreVue {
            eleve_id: r.get("eleve_id"),
            nom: r.get("nom"),
            prenom: r.get("prenom"),
            classe: r.get("classe"),
            etat: r.get("etat"),
            motif: r.get("motif"),
            entretien_id: r.get("entretien_id"),
            maj_le: r.get("maj_le"),
        })
    }

    /// Élèves que l'acteur peut suivre : `None` = tous. Union des deux droits de lecture.
    async fn or3_perimetre(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<Option<HashSet<Uuid>>, EntDbError> {
        let a = self.eleves_autorises(etab, acteur, role, Action::OrientationEntretienTenir).await?;
        let b = self.eleves_autorises(etab, acteur, role, Action::OrientationParcoursLire).await?;
        match (a, b) {
            (None, _) | (_, None) => Ok(None),
            (Some(mut x), Some(y)) => {
                x.extend(y);
                if x.is_empty() {
                    Err(EntDbError::Forbidden)
                } else {
                    Ok(Some(x))
                }
            }
        }
    }

    // ───────────── Faits partagés par la psychologue ─────────────

    /// ORI-161 : la psychologue partage un fait, sans contenu. Par défaut rien n'est partagé (R-OR21).
    pub async fn orientation_fait_psy_partager_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, eleve: Uuid, cmd: PartagerFaitPsy) -> Result<FaitPsyVue, EntDbError> {
        if !self.a_action_etablissement(etab, acteur, role, Action::OrientationFaitPsyPartager).await? {
            return Err(EntDbError::Forbidden);
        }
        let libelle = cmd.libelle.trim().to_string();
        if !texte_ligne(&libelle, 1, 120) {
            return Err(refus(RefusMetier::Invalide, "libellé : 120 caractères sur une ligne, sans contenu clinique"));
        }
        let jour = self.aujourdhui_etablissement(etab).await?;
        if cmd.le > jour {
            return Err(refus(RefusMetier::Invalide, "un fait partagé n'est pas daté du futur"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (ok,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_eleve WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(eleve)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if ok == 0 {
            return Err(introuvable());
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ori_fait_psy_partage (id, etablissement_id, eleve_id, le, libelle, partage_par) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(id)
            .bind(etab)
            .bind(eleve)
            .bind(cmd.le)
            .bind(&libelle)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(FaitPsyVue { id, eleve_id: eleve, le: cmd.le, libelle, retire: false })
    }

    /// La psychologue retire un fait qu'elle avait partagé (jamais supprimé).
    pub async fn orientation_fait_psy_retirer_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, id: Uuid) -> Result<(), EntDbError> {
        if !self.a_action_etablissement(etab, acteur, role, Action::OrientationFaitPsyPartager).await? {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query("UPDATE ori_fait_psy_partage SET retire_le = COALESCE(retire_le, now()), modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn orientation_faits_psy_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, eleve: Uuid) -> Result<Vec<FaitPsyVue>, EntDbError> {
        self.or3_lecture_eleve(etab, acteur, role, eleve).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(
            "SELECT id, eleve_id, le, libelle, retire_le FROM ori_fait_psy_partage
              WHERE etablissement_id = $1 AND eleve_id = $2 AND retire_le IS NULL ORDER BY le DESC, cree_le DESC LIMIT 200",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows
            .iter()
            .map(|r| FaitPsyVue { id: r.get("id"), eleve_id: r.get("eleve_id"), le: r.get("le"), libelle: r.get("libelle"), retire: false })
            .collect())
    }

    // ───────────── Fil de parcours ─────────────

    /// Fil minimal d'un élève (faits seulement, jamais de compte rendu) : entretiens tenus, faits partagés par la psychologue,
    /// état de la rencontre obligatoire, activités suivies. Du plus récent au plus ancien.
    pub async fn orientation_fil_eleve_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, eleve: Uuid) -> Result<Vec<FilEntree>, EntDbError> {
        self.or3_lecture_eleve(etab, acteur, role, eleve).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut fil: Vec<FilEntree> = Vec::new();
        for r in sqlx::query(
            "SELECT nature, tenu_le FROM ori_entretien WHERE etablissement_id = $1 AND eleve_id = $2 AND etat = 'tenu' ORDER BY tenu_le DESC LIMIT 200",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        {
            let nature: String = r.get("nature");
            fil.push(FilEntree { genre: "entretien".into(), le: r.get("tenu_le"), libelle: libelle_entretien(&nature).into(), detail: None });
        }
        for r in sqlx::query("SELECT le, libelle FROM ori_fait_psy_partage WHERE etablissement_id = $1 AND eleve_id = $2 AND retire_le IS NULL")
            .bind(etab)
            .bind(eleve)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?
        {
            let le: NaiveDate = r.get("le");
            fil.push(FilEntree { genre: "psy".into(), le: le.and_hms_opt(0, 0, 0).unwrap_or_default().and_utc(), libelle: r.get("libelle"), detail: None });
        }
        for r in sqlx::query("SELECT etat, motif, maj_le FROM ori_rencontre_attendue WHERE etablissement_id = $1 AND eleve_id = $2 AND etat <> 'attendue'")
            .bind(etab)
            .bind(eleve)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?
        {
            let etat: String = r.get("etat");
            fil.push(FilEntree { genre: "rencontre".into(), le: r.get("maj_le"), libelle: format!("Rencontre obligatoire : {}", libelle_rencontre(&etat)), detail: None });
        }
        for r in sqlx::query(
            "SELECT a.titre, a.debut, p.presence FROM ori_participation p
               JOIN ori_activite a ON a.etablissement_id = p.etablissement_id AND a.id = p.activite_id
              WHERE p.etablissement_id = $1 AND p.eleve_id = $2 AND p.inscription <> 'attente' AND a.etat IN ('publiee', 'tenue', 'bilan')
              ORDER BY a.debut DESC LIMIT 200",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        {
            let presence: String = r.get("presence");
            fil.push(FilEntree { genre: "activite".into(), le: r.get("debut"), libelle: r.get("titre"), detail: Some(presence) });
        }
        tx.commit().await.map_err(db)?;
        fil.sort_by_key(|b| std::cmp::Reverse(b.le));
        Ok(fil)
    }
}

fn libelle_entretien(nature: &str) -> &'static str {
    match nature {
        "rencontre_obligatoire" => "Rencontre parents-élève-professeurs tenue",
        "projet_motive" => "Entretien sur le projet motivé tenu",
        "reorientation" => "Entretien de réorientation tenu",
        _ => "Entretien d'orientation tenu",
    }
}

fn libelle_rencontre(etat: &str) -> &'static str {
    match etat {
        "proposee" => "proposée à la famille",
        "faite" => "faite",
        "refusee" => "refusée par la famille",
        "impossible" => "impossible",
        _ => "attendue",
    }
}

// ───────────────────────────── Aides ─────────────────────────────

fn participants_valides(p: &[ParticipantCmd]) -> Result<(), EntDbError> {
    if p.len() > 12 {
        return Err(refus(RefusMetier::Invalide, "douze participants au plus"));
    }
    if p.iter().any(|x| !QUALITES_PARTICIPANT.contains(&x.qualite.as_str())) {
        return Err(refus(RefusMetier::Invalide, "qualité de participant inconnue"));
    }
    Ok(())
}

async fn participants_ecrire(conn: &mut PgConnection, etab: Uuid, entretien: Uuid, p: &[ParticipantCmd]) -> Result<(), EntDbError> {
    for x in p {
        let r = sqlx::query(
            "INSERT INTO ori_entretien_participant (id, etablissement_id, entretien_id, personne_id, qualite) VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (etablissement_id, entretien_id, personne_id) DO UPDATE SET qualite = EXCLUDED.qualite, modifie_le = now()",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(entretien)
        .bind(x.personne_id)
        .bind(&x.qualite)
        .execute(&mut *conn)
        .await;
        match r {
            Ok(_) => {}
            Err(sqlx::Error::Database(d)) if d.code().as_deref() == Some("23503") => return Err(introuvable()),
            Err(e) => return Err(db(e)),
        }
    }
    Ok(())
}

async fn annee_courante(conn: &mut PgConnection, etab: Uuid) -> Result<Uuid, EntDbError> {
    let r: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante")
        .bind(etab)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
    r.map(|(i,)| i).ok_or_else(|| refus(RefusMetier::Conflit, "aucune année scolaire courante"))
}

async fn personne_de(conn: &mut PgConnection, etab: Uuid, acteur: Uuid) -> Result<Option<Uuid>, EntDbError> {
    let r: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM ent_personne WHERE etablissement_id = $1 AND user_id = $2 AND fusionnee_dans IS NULL")
        .bind(etab)
        .bind(acteur)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
    Ok(r.map(|(i,)| i))
}

async fn entretien_verrouiller(conn: &mut PgConnection, etab: Uuid, id: Uuid, version_lue: i32) -> Result<EntretienEtat, EntDbError> {
    let r = sqlx::query(
        "SELECT eleve_id, annee_id, nature, etat, version, auteur_personne_id, suites FROM ori_entretien WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    let e = EntretienEtat {
        eleve_id: r.get("eleve_id"),
        annee_id: r.get("annee_id"),
        nature: r.get("nature"),
        etat: r.get("etat"),
        version: r.get("version"),
        auteur: r.get("auteur_personne_id"),
        suites: r.get("suites"),
    };
    if e.version != version_lue {
        return Err(refus(RefusMetier::Conflit, "l'entretien a été modifié entre-temps : rechargez"));
    }
    Ok(e)
}

async fn entretien_vue(conn: &mut PgConnection, etab: Uuid, id: Uuid, complet: bool) -> Result<EntretienVue, EntDbError> {
    let r = sqlx::query(
        "SELECT e.id, e.eleve_id, e.annee_id, e.nature, e.etat, e.motif, e.avec_psy, e.prevu_le, e.tenu_le, e.points_abordes, e.suites,
                e.suites_publiees_le, e.motif_annulation, e.version,
                NULLIF(btrim(COALESCE(a.prenom, '') || ' ' || a.nom), '') AS auteur
           FROM ori_entretien e LEFT JOIN ent_personne a ON a.etablissement_id = e.etablissement_id AND a.id = e.auteur_personne_id
          WHERE e.etablissement_id = $1 AND e.id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    let parts = sqlx::query(
        "SELECT p.id, p.nom, p.prenom, x.qualite FROM ori_entretien_participant x
           JOIN ent_personne p ON p.etablissement_id = x.etablissement_id AND p.id = x.personne_id
          WHERE x.etablissement_id = $1 AND x.entretien_id = $2 ORDER BY lower(p.nom)",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(EntretienVue {
        id: r.get("id"),
        eleve_id: r.get("eleve_id"),
        annee_id: r.get("annee_id"),
        nature: r.get("nature"),
        etat: r.get("etat"),
        motif: r.get("motif"),
        avec_psy: r.get("avec_psy"),
        prevu_le: r.get("prevu_le"),
        tenu_le: r.get("tenu_le"),
        auteur: r.get("auteur"),
        compte_rendu_masque: !complet,
        points_abordes: if complet { r.get("points_abordes") } else { None },
        suites: if complet { r.get("suites") } else { None },
        suites_publiees_le: r.get("suites_publiees_le"),
        motif_annulation: r.get("motif_annulation"),
        version: r.get("version"),
        participants: parts
            .iter()
            .map(|p| ParticipantEntretienVue { personne_id: p.get("id"), nom: p.get("nom"), prenom: p.get("prenom"), qualite: p.get("qualite") })
            .collect(),
    })
}

async fn evenement(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
    type_name: &str,
    aggregate_id: Uuid,
    eleve_id: Option<Uuid>,
    payload: serde_json::Value,
) -> Result<(), EntDbError> {
    conn.publier(MetierEventDraft {
        etablissement_id: etab,
        type_name: type_name.to_string(),
        aggregate: AggregateKind::Orientation,
        aggregate_id,
        eleve_id,
        payload,
        actor_user_id: Some(acteur.to_string()),
    })
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn motif_exige_pour_refus_et_impossibilite() {
        assert!(rencontre_exige_motif("refusee") && rencontre_exige_motif("impossible"));
        assert!(!rencontre_exige_motif("faite") && !rencontre_exige_motif("proposee"));
    }

    #[test]
    fn a_relancer_tant_que_ni_faite_ni_ecartee() {
        assert!(rencontre_a_relancer("attendue") && rencontre_a_relancer("proposee"));
        assert!(!rencontre_a_relancer("faite") && !rencontre_a_relancer("refusee") && !rencontre_a_relancer("impossible"));
    }

    #[test]
    fn synthese_par_etat() {
        let c = compter_etats(&["attendue", "faite", "faite", "refusee", "impossible", "proposee", "attendue"]);
        assert_eq!(c.iter().map(|(_, n)| *n).collect::<Vec<_>>(), vec![2, 1, 2, 1, 1]);
        assert_eq!(compter_etats(&[]).iter().map(|(_, n)| n).sum::<i64>(), 0);
    }

    #[test]
    fn participants_bornes_et_qualites() {
        let ok = vec![ParticipantCmd { personne_id: Uuid::nil(), qualite: "pp".into() }];
        assert!(participants_valides(&ok).is_ok());
        assert!(participants_valides(&[ParticipantCmd { personne_id: Uuid::nil(), qualite: "ami".into() }]).is_err());
        let trop: Vec<ParticipantCmd> = (0..13).map(|_| ParticipantCmd { personne_id: Uuid::nil(), qualite: "autre".into() }).collect();
        assert!(participants_valides(&trop).is_err());
    }
}
