//! Socle 37 orientation, lot OR7 : Parcoursup, vœux déclarés, fiche Avenir, avis du chef (`37_ORIENTATION.md` §11 ; ORI-240 à 255,
//! R-OR17, R-OR18, R-OR19, R-OR12). Migration 2748.
//!
//! - **Vœux déclarés** : facultatifs (R-OR17), par l'élève à son équipe, retirables ; jamais présentés comme obligatoires.
//! - **Fiche Avenir** : appréciations par champ du **référentiel annuel chargé** (RG-O13), rédigées par le professeur principal ou un
//!   gestionnaire ; brouillon → validée → reportée → figée à la date limite ; **contrôle de contenu** à la validation (aucune mention de
//!   vie scolaire, santé, dispositif, accompagnement ni sanction, R-OR19) ; correction après report = nouvelle version, motif, rappel de
//!   report. ScolIA prépare et trace le report, il ne transmet rien (R-OR12).
//! - **Avis du chef** : par vœu, valeur du référentiel annuel, proposé par l'équipe, **validé par la direction** ; une valeur qui exige une
//!   relecture se valide **un à un** ; la validation en lot laisse ces avis à relire (R-OR18).
//! - **Lecture par l'élève et la famille** : seulement à partir de la date nationale `fiche_avenir_consultable` du calendrier ; la famille d'un
//!   élève majeur (ou de naissance inconnue) ne lit rien (R-OR23).
//!   Délégation, journal de lecture, demande de correction et appréciations proposées à la reprise : `orientation_fiche_suite.rs`.
//!   Hors lot (D-069) : avis du chef pré-rempli depuis l'avis du conseil du socle 23, contrôle de
//!   contenu du socle 13 (CD-49, remplacé ici par une liste de termes déterministe), co-rédaction à deux professeurs principaux (une saisie
//!   remplace la précédente, la dernière fait foi), demande d'accès anticipée (ORI-254), pré-contrôle de remontée (ORI-256).

use chrono::{DateTime, Utc};
use ent_auth::Role;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::orientation_or1::ori_evenement;
use crate::orientation_or2::{annee_ou_courante, texte_libre};
use crate::orientation_or3::Acces;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus, texte_ligne};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const VOEU_DECLARE: &str = "parcoursup.voeu_declare";
    pub const FICHE_BROUILLON: &str = "parcoursup.fiche_brouillon";
    pub const FICHE_VALIDEE: &str = "parcoursup.fiche_validee";
    pub const FICHE_REPORTEE: &str = "parcoursup.fiche_reportee";
    pub const FICHES_FIGEES: &str = "parcoursup.fiches_figees";
    pub const AVIS_VALIDE: &str = "parcoursup.avis_valide";
}

const TYPES_FORMATION: [&str; 7] = [
    "licence",
    "but",
    "bts",
    "cpge",
    "ecole",
    "apprentissage",
    "autre",
];
const MAX_VOEUX: i64 = 30;

/// Termes que la fiche Avenir ne doit pas porter (R-OR19) : jetons exacts, et radicaux testés en préfixe. Liste déterministe ;
/// le contrôle du socle 13 (CD-49) la remplacera quand son port existera.
const JETONS_INTERDITS: [&str; 14] = [
    "pai",
    "pap",
    "pps",
    "ppre",
    "aesh",
    "dys",
    "ulis",
    "segpa",
    "tdah",
    "psy",
    "avertissement",
    "blame",
    "blâme",
    "dispositif",
];
const RADICAUX_INTERDITS: [&str; 17] = [
    "sanction",
    "exclu",
    "punit",
    "discipl",
    "absen",
    "retard",
    "maladi",
    "handicap",
    "médic",
    "medic",
    "psycho",
    "psychiatr",
    "thérap",
    "therap",
    "accompagn",
    "santé",
    "sante",
];

/// Un mot des radicaux interdits employé dans un sens ordinaire (VO23) : « les disciplines scientifiques », « absence de
/// difficulté », « a accompagné ses camarades ». Liste étroite : dans le doute, le mot reste signalé.
fn sens_ordinaire(jeton: &str, suivants: &[&str]) -> bool {
    match jeton {
        "disciplines" => true,
        "absence" => {
            matches!(suivants.first(), Some(&"de" | &"d"))
                && suivants.get(1).is_some_and(|m| {
                    ["difficult", "lacune", "problème", "doute"]
                        .iter()
                        .any(|r| m.starts_with(r))
                })
        }
        "accompagne" | "accompagné" | "accompagner" => {
            matches!(
                suivants.first(),
                Some(&"ses" | &"les" | &"des" | &"un" | &"une")
            ) && suivants
                .get(1)
                .is_some_and(|m| m.starts_with("camarade") || m.starts_with("élève"))
        }
        _ => false,
    }
}

/// Mots d'une appréciation qui n'ont pas leur place dans une fiche Avenir ; vide si le texte est propre.
pub fn controle_contenu(texte: &str) -> Vec<String> {
    let bas = texte.to_lowercase();
    let mut trouves: Vec<String> = Vec::new();
    let jetons: Vec<&str> = bas
        .split(|c: char| !c.is_alphabetic())
        .filter(|j| !j.is_empty())
        .collect();
    for (i, jeton) in jetons.iter().copied().enumerate() {
        let interdit = JETONS_INTERDITS.contains(&jeton)
            || (RADICAUX_INTERDITS.iter().any(|r| jeton.starts_with(r))
                && !sens_ordinaire(jeton, &jetons[i + 1..]));
        if interdit && !trouves.iter().any(|t| t == jeton) {
            trouves.push(jeton.to_string());
        }
    }
    trouves
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouveauPsupVoeu {
    pub type_formation: String,
    pub formation_libelle: String,
    pub etablissement_libelle: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PsupVoeuVue {
    pub id: Uuid,
    pub type_formation: String,
    pub formation_libelle: String,
    pub etablissement_libelle: Option<String>,
    pub cree_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ValeurFicheVue {
    pub champ_id: Uuid,
    pub code: String,
    pub libelle: String,
    pub longueur_max: i16,
    pub texte: Option<String>,
    /// Termes à reprendre (R-OR19) ; vide pour l'élève et la famille.
    pub alertes: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FicheVue {
    pub id: Uuid,
    pub version: i32,
    pub etat: String,
    pub a_reporter_de_nouveau: bool,
    pub motif_correction: Option<String>,
    pub validee_le: Option<DateTime<Utc>>,
    pub reportee_le: Option<DateTime<Utc>>,
    pub figee_le: Option<DateTime<Utc>>,
    pub valeurs: Vec<ValeurFicheVue>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LigneFiche {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub etat: String,
    pub a_reporter_de_nouveau: bool,
    pub champs_remplis: i64,
    pub champs_total: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct AvancementFiches {
    pub brouillons: i64,
    pub validees: i64,
    pub reportees: i64,
    pub figees: i64,
    pub lignes: Vec<LigneFiche>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResultatFigeage {
    pub figees: i64,
    pub brouillons_restants: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct AvisVue {
    pub id: Uuid,
    pub voeu_id: Uuid,
    pub formation_libelle: String,
    pub avis_code: String,
    pub avis_libelle: String,
    pub exige_relecture: bool,
    pub etat: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct LotAvis {
    pub valides: i64,
    /// Avis laissés à relire un à un (R-OR18).
    pub a_relire: Vec<Uuid>,
}

/// Qui lit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Lecteur {
    Eleve,
    Equipe,
    Famille,
}

fn erreur_garde(e: sqlx::Error) -> EntDbError {
    if let sqlx::Error::Database(d) = &e {
        if d.code().as_deref() == Some("23514") {
            return refus(
                RefusMetier::Conflit,
                "L'état actuel ne permet plus cette action.",
            );
        }
        if d.is_unique_violation() {
            return refus(RefusMetier::Conflit, "Déjà présent.");
        }
        if d.is_foreign_key_violation() {
            return introuvable();
        }
    }
    db(e)
}

/// La date nationale `nature` du calendrier de l'année est-elle atteinte ? (aucune date : non).
async fn date_atteinte(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Uuid,
    nature: &str,
) -> Result<bool, EntDbError> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_ori_calendrier_date WHERE etablissement_id = $1 AND annee_id = $2 AND nature = $3 AND retire_le IS NULL AND le <= ent_aujourdhui_etab($1))")
        .bind(etab).bind(annee).bind(nature).fetch_one(conn).await.map_err(db)
}

impl PgEnt {
    /// Qui lit le dossier Parcoursup de `eleve` : l'élève lui-même, l'équipe habilitée, ou la famille d'un élève **mineur**.
    pub(crate) async fn psup_lecteur(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Option<Uuid>,
    ) -> Result<(Uuid, Lecteur), EntDbError> {
        if Role::parse(role) == Some(Role::Eleve) {
            let propre: Uuid = sqlx::query_scalar("SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2").bind(etab).bind(acteur)
                .fetch_optional(&mut *conn).await.map_err(db)?.ok_or(EntDbError::Forbidden)?;
            if eleve.is_some_and(|e| e != propre) {
                return Err(introuvable());
            }
            return Ok((propre, Lecteur::Eleve));
        }
        let e = eleve.ok_or_else(introuvable)?;
        match self.ori_acces_eleve(conn, etab, acteur, role, e).await? {
            Acces::Famille => {
                let mineur: bool = sqlx::query_scalar("SELECT COALESCE((SELECT NOT ent_eleve_est_majeur(date_naissance, date_naissance_precision, date_naissance_statut, ent_aujourdhui_etab($1)) FROM ent_eleve WHERE etablissement_id = $1 AND id = $2), false)")
                    .bind(etab).bind(e).fetch_one(&mut *conn).await.map_err(db)?;
                if mineur {
                    Ok((e, Lecteur::Famille))
                } else {
                    Err(introuvable())
                }
            }
            _ => Ok((e, Lecteur::Equipe)),
        }
    }

    /// L'équipe qui rédige : gestionnaire ou professeur principal de l'élève (jamais la famille ni l'élève).
    pub(crate) async fn psup_redacteur(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<(), EntDbError> {
        if Role::parse(role) == Some(Role::Eleve) {
            return Err(EntDbError::Forbidden);
        }
        if self
            .ori_acces_eleve(conn, etab, acteur, role, eleve)
            .await?
            == Acces::Famille
        {
            return Err(EntDbError::Forbidden);
        }
        Ok(())
    }

    // ── Vœux déclarés (ORI-241, 242, 243) ──

    /// L'élève déclare un vœu à son équipe (facultatif, R-OR17).
    pub async fn orientation_psup_voeu_declarer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: NouveauPsupVoeu,
    ) -> Result<Uuid, EntDbError> {
        if !TYPES_FORMATION.contains(&n.type_formation.as_str())
            || !texte_ligne(&n.formation_libelle, 1, 200)
            || n.etablissement_libelle
                .as_deref()
                .is_some_and(|e| !texte_ligne(e, 1, 200))
        {
            return Err(refus(
                RefusMetier::Invalide,
                "Type de formation, formation (200 caractères) ou établissement (200) invalides.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if Role::parse(role) != Some(Role::Eleve) {
            return Err(EntDbError::Forbidden);
        }
        let (eleve, _) = self.psup_lecteur(&mut tx, etab, acteur, role, None).await?;
        let annee = annee_ou_courante(&mut tx, etab, None).await?;
        let n_actifs: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_ori_psup_voeu WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_id = $3 AND retire_le IS NULL").bind(etab).bind(eleve).bind(annee).fetch_one(&mut *tx).await.map_err(db)?;
        if n_actifs >= MAX_VOEUX {
            return Err(refus(
                RefusMetier::Conflit,
                "Nombre de vœux déclarés atteint.",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_ori_psup_voeu (id, etablissement_id, eleve_id, annee_id, type_formation, formation_libelle, etablissement_libelle, declare_par) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)")
            .bind(id).bind(etab).bind(eleve).bind(annee).bind(&n.type_formation).bind(n.formation_libelle.trim()).bind(n.etablissement_libelle.as_deref().map(str::trim)).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        ori_evenement(&mut tx, etab, types::VOEU_DECLARE, id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// L'élève retire un vœu déclaré (ORI-242) ; un avis du chef déjà validé sur ce vœu l'interdit.
    pub async fn orientation_psup_voeu_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if Role::parse(role) != Some(Role::Eleve) {
            return Err(EntDbError::Forbidden);
        }
        let (eleve, _) = self.psup_lecteur(&mut tx, etab, acteur, role, None).await?;
        let valide: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_ori_avis_chef WHERE etablissement_id = $1 AND psup_voeu_id = $2 AND etat = 'valide')").bind(etab).bind(id).fetch_one(&mut *tx).await.map_err(db)?;
        if valide {
            return Err(refus(
                RefusMetier::Conflit,
                "Un avis du chef est déjà validé sur ce vœu.",
            ));
        }
        let n = sqlx::query("UPDATE ent_ori_psup_voeu SET retire_le = now() WHERE etablissement_id = $1 AND id = $2 AND eleve_id = $3 AND retire_le IS NULL").bind(etab).bind(id).bind(eleve).execute(&mut *tx).await.map_err(erreur_garde)?.rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Les vœux déclarés : l'élève les siens ; l'équipe ceux d'un élève de son périmètre ; la famille d'un mineur.
    pub async fn orientation_psup_voeux_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Option<Uuid>,
    ) -> Result<Vec<PsupVoeuVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (cible, _) = self
            .psup_lecteur(&mut tx, etab, acteur, role, eleve)
            .await?;
        let annee = annee_ou_courante(&mut tx, etab, None).await?;
        let l: Vec<(Uuid, String, String, Option<String>, DateTime<Utc>)> = sqlx::query_as(
            "SELECT id, type_formation, formation_libelle, etablissement_libelle, cree_le FROM ent_ori_psup_voeu WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_id = $3 AND retire_le IS NULL ORDER BY cree_le, id LIMIT 40")
            .bind(etab).bind(cible).bind(annee).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, type_formation, formation_libelle, etablissement_libelle, cree_le)| {
                    PsupVoeuVue {
                        id,
                        type_formation,
                        formation_libelle,
                        etablissement_libelle,
                        cree_le,
                    }
                },
            )
            .collect())
    }

    // ── Fiche Avenir (ORI-244 à 253, 255) ──

    /// Écrit l'appréciation d'un champ (brouillon) : professeur principal ou gestionnaire ; la dernière saisie fait foi.
    pub async fn orientation_fiche_saisir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        champ: Uuid,
        texte: String,
    ) -> Result<(), EntDbError> {
        if !texte_libre(&texte, 4000) {
            return Err(refus(
                RefusMetier::Invalide,
                "Appréciation non vide, 4000 caractères au plus.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.fiche_redacteur(&mut tx, etab, acteur, role, eleve)
            .await?;
        let annee = annee_ou_courante(&mut tx, etab, None).await?;
        let (max, archive): (i16, bool) = sqlx::query_as("SELECT longueur_max, archive_le IS NOT NULL FROM ent_ori_fiche_avenir_champ WHERE etablissement_id = $1 AND annee_id = $2 AND id = $3")
            .bind(etab).bind(annee).bind(champ).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        if archive || texte.trim().chars().count() > max as usize {
            return Err(refus(
                RefusMetier::Invalide,
                "Champ archivé ou texte plus long que la limite du champ.",
            ));
        }
        let (fiche, version, etat) = Self::fiche_ouverte(&mut tx, etab, eleve, annee).await?;
        if etat != "brouillon" {
            return Err(refus(
                RefusMetier::Conflit,
                "La fiche n'est plus en brouillon : corrigez-la pour la rouvrir.",
            ));
        }
        sqlx::query("INSERT INTO ent_ori_fiche_avenir_valeur (id, etablissement_id, fiche_id, champ_id, version, texte, auteur_user_id) VALUES ($1, $2, $3, $4, $5, $6, $7)
                     ON CONFLICT (etablissement_id, fiche_id, champ_id, version) DO UPDATE SET texte = EXCLUDED.texte, auteur_user_id = EXCLUDED.auteur_user_id, cree_le = now()")
            .bind(Uuid::new_v4()).bind(etab).bind(fiche).bind(champ).bind(version).bind(texte.trim()).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        ori_evenement(&mut tx, etab, types::FICHE_BROUILLON, fiche, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// La fiche de l'élève pour l'année, créée en brouillon au besoin : (id, version, état).
    async fn fiche_ouverte(
        conn: &mut PgConnection,
        etab: Uuid,
        eleve: Uuid,
        annee: Uuid,
    ) -> Result<(Uuid, i32, String), EntDbError> {
        sqlx::query("INSERT INTO ent_ori_fiche_avenir (id, etablissement_id, eleve_id, annee_id) VALUES ($1, $2, $3, $4) ON CONFLICT (etablissement_id, eleve_id, annee_id) DO NOTHING")
            .bind(Uuid::new_v4()).bind(etab).bind(eleve).bind(annee).execute(&mut *conn).await.map_err(erreur_garde)?;
        sqlx::query_as("SELECT id, version, etat FROM ent_ori_fiche_avenir WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_id = $3 FOR NO KEY UPDATE")
            .bind(etab).bind(eleve).bind(annee).fetch_one(conn).await.map_err(db)
    }

    /// Valide la fiche (ORI-246) : tous les champs du référentiel renseignés, aucun terme interdit (R-OR19).
    pub async fn orientation_fiche_valider_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.fiche_redacteur(&mut tx, etab, acteur, role, eleve)
            .await?;
        let annee = annee_ou_courante(&mut tx, etab, None).await?;
        let (fiche, version, etat): (Uuid, i32, String) = sqlx::query_as("SELECT id, version, etat FROM ent_ori_fiche_avenir WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_id = $3 FOR NO KEY UPDATE")
            .bind(etab).bind(eleve).bind(annee).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        if etat != "brouillon" {
            return Err(refus(RefusMetier::Conflit, "La fiche est déjà validée."));
        }
        let l: Vec<(String, Option<String>)> = sqlx::query_as(
            "SELECT c.libelle, v.texte FROM ent_ori_fiche_avenir_champ c
               LEFT JOIN ent_ori_fiche_avenir_valeur v ON v.etablissement_id = c.etablissement_id AND v.champ_id = c.id AND v.fiche_id = $3 AND v.version = $4
              WHERE c.etablissement_id = $1 AND c.annee_id = $2 AND c.archive_le IS NULL ORDER BY c.ordre, c.libelle")
            .bind(etab).bind(annee).bind(fiche).bind(version).fetch_all(&mut *tx).await.map_err(db)?;
        if l.is_empty() {
            return Err(refus(
                RefusMetier::Conflit,
                "Aucun champ de fiche Avenir n'est chargé pour cette année.",
            ));
        }
        if l.iter().any(|(_, t)| t.is_none()) {
            return Err(refus(
                RefusMetier::Conflit,
                "Un champ de la fiche n'est pas renseigné.",
            ));
        }
        // Le détail des termes à reprendre est rendu à l'équipe par la lecture de la fiche (`alertes`).
        if l.iter()
            .any(|(_, t)| !controle_contenu(t.as_deref().unwrap_or("")).is_empty())
        {
            return Err(refus(RefusMetier::Invalide, "La fiche mentionne des termes qui n'ont pas leur place (vie scolaire, santé, dispositif, accompagnement, sanction) : reprenez-les."));
        }
        sqlx::query("UPDATE ent_ori_fiche_avenir SET etat = 'validee', validee_par = $3, validee_le = now(), modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(fiche).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        ori_evenement(&mut tx, etab, types::FICHE_VALIDEE, fiche, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Marque la fiche « reportée dans Parcoursup » (ORI-250) : recopiée à la main, tracée, jamais transmise par ScolIA.
    pub async fn orientation_fiche_reporter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.fiche_redacteur(&mut tx, etab, acteur, role, eleve)
            .await?;
        let annee = annee_ou_courante(&mut tx, etab, None).await?;
        let (fiche, etat): (Uuid, String) = sqlx::query_as("SELECT id, etat FROM ent_ori_fiche_avenir WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_id = $3 FOR NO KEY UPDATE")
            .bind(etab).bind(eleve).bind(annee).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        if etat != "validee" {
            return Err(refus(
                RefusMetier::Conflit,
                "Seule une fiche validée se reporte.",
            ));
        }
        sqlx::query("UPDATE ent_ori_fiche_avenir SET etat = 'reportee', reportee_par = $3, reportee_le = now(), a_reporter_de_nouveau = false, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(fiche).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        ori_evenement(&mut tx, etab, types::FICHE_REPORTEE, fiche, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Rouvre une fiche validée ou reportée par une **nouvelle version** avec motif (ORI-252) ; une fiche déjà reportée garde le rappel
    /// « à reporter aussi dans Parcoursup ». Une fiche figée ne se rouvre pas.
    pub async fn orientation_fiche_corriger_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        motif: String,
    ) -> Result<(), EntDbError> {
        if !texte_libre(&motif, 500) {
            return Err(refus(
                RefusMetier::Invalide,
                "Le motif est obligatoire (500 caractères au plus).",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.fiche_redacteur(&mut tx, etab, acteur, role, eleve)
            .await?;
        let annee = annee_ou_courante(&mut tx, etab, None).await?;
        let (fiche, version, etat): (Uuid, i32, String) = sqlx::query_as("SELECT id, version, etat FROM ent_ori_fiche_avenir WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_id = $3 FOR NO KEY UPDATE")
            .bind(etab).bind(eleve).bind(annee).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        if etat != "validee" && etat != "reportee" {
            return Err(refus(
                RefusMetier::Conflit,
                "Seule une fiche validée ou reportée se corrige (une fiche figée ne bouge plus).",
            ));
        }
        sqlx::query("UPDATE ent_ori_fiche_avenir SET etat = 'brouillon', version = version + 1, a_reporter_de_nouveau = $3, motif_correction = $4, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(fiche).bind(etat == "reportee").bind(motif.trim()).execute(&mut *tx).await.map_err(erreur_garde)?;
        sqlx::query("INSERT INTO ent_ori_fiche_avenir_valeur (id, etablissement_id, fiche_id, champ_id, version, texte, auteur_user_id)
                     SELECT gen_random_uuid(), etablissement_id, fiche_id, champ_id, $4, texte, auteur_user_id FROM ent_ori_fiche_avenir_valeur WHERE etablissement_id = $1 AND fiche_id = $2 AND version = $3")
            .bind(etab).bind(fiche).bind(version).bind(version + 1).execute(&mut *tx).await.map_err(erreur_garde)?;
        ori_evenement(&mut tx, etab, types::FICHE_BROUILLON, fiche, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Fige les fiches validées ou reportées une fois la date limite atteinte (ORI-251) : gestionnaires ; les brouillons restent à traiter.
    pub async fn orientation_fiches_figer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<ResultatFigeage, EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_ou_courante(&mut tx, etab, None).await?;
        if !date_atteinte(&mut tx, etab, annee, "fiche_avenir_limite").await? {
            return Err(refus(
                RefusMetier::Conflit,
                "La date limite des fiches n'est pas atteinte (ou non renseignée au calendrier).",
            ));
        }
        let figees = sqlx::query("UPDATE ent_ori_fiche_avenir SET etat = 'figee', figee_le = now(), modifie_le = now() WHERE etablissement_id = $1 AND annee_id = $2 AND etat IN ('validee', 'reportee')")
            .bind(etab).bind(annee).execute(&mut *tx).await.map_err(erreur_garde)?.rows_affected() as i64;
        let brouillons_restants: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_ori_fiche_avenir WHERE etablissement_id = $1 AND annee_id = $2 AND etat = 'brouillon'").bind(etab).bind(annee).fetch_one(&mut *tx).await.map_err(db)?;
        if figees > 0 {
            ori_evenement(&mut tx, etab, types::FICHES_FIGEES, annee, acteur).await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(ResultatFigeage {
            figees,
            brouillons_restants,
        })
    }

    /// La fiche d'un élève. L'équipe voit tout, avec les termes à reprendre ; l'élève et la famille d'un mineur ne la voient qu'une fois validée
    /// **et** la date nationale de consultation atteinte (R-OR18).
    pub async fn orientation_fiche_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Option<Uuid>,
    ) -> Result<Option<FicheVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Le délégué désigné par la direction lit comme l'équipe (ORI-381).
        let delegue = match eleve {
            Some(e)
                if !matches!(Role::parse(role), Some(Role::Eleve | Role::Parent))
                    && crate::orientation_fiche_suite::est_delegue(&mut tx, etab, acteur, e)
                        .await? =>
            {
                Some(e)
            }
            _ => None,
        };
        let (cible, lecteur) = match delegue {
            Some(e) => (e, Lecteur::Equipe),
            None => {
                self.psup_lecteur(&mut tx, etab, acteur, role, eleve)
                    .await?
            }
        };
        let annee = annee_ou_courante(&mut tx, etab, None).await?;
        type F = (
            Uuid,
            i32,
            String,
            bool,
            Option<String>,
            Option<DateTime<Utc>>,
            Option<DateTime<Utc>>,
            Option<DateTime<Utc>>,
        );
        let f: Option<F> = sqlx::query_as("SELECT id, version, etat, a_reporter_de_nouveau, motif_correction, validee_le, reportee_le, figee_le FROM ent_ori_fiche_avenir WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_id = $3")
            .bind(etab).bind(cible).bind(annee).fetch_optional(&mut *tx).await.map_err(db)?;
        let Some((
            id,
            version,
            etat,
            a_reporter_de_nouveau,
            motif_correction,
            validee_le,
            reportee_le,
            figee_le,
        )) = f
        else {
            return Ok(None);
        };
        if lecteur != Lecteur::Equipe
            && (etat == "brouillon"
                || !date_atteinte(&mut tx, etab, annee, "fiche_avenir_consultable").await?)
        {
            return Ok(None);
        }
        let v: Vec<(Uuid, String, String, i16, Option<String>)> = sqlx::query_as(
            "SELECT c.id, c.code, c.libelle, c.longueur_max, v.texte FROM ent_ori_fiche_avenir_champ c
               LEFT JOIN ent_ori_fiche_avenir_valeur v ON v.etablissement_id = c.etablissement_id AND v.champ_id = c.id AND v.fiche_id = $3 AND v.version = $4
              WHERE c.etablissement_id = $1 AND c.annee_id = $2 AND (c.archive_le IS NULL OR v.id IS NOT NULL) ORDER BY c.ordre, c.libelle, c.id")
            .bind(etab).bind(annee).bind(id).bind(version).fetch_all(&mut *tx).await.map_err(db)?;
        crate::orientation_fiche_suite::noter_lecture(&mut tx, etab, id, acteur).await?;
        tx.commit().await.map_err(db)?;
        let valeurs = v
            .into_iter()
            .map(|(champ_id, code, libelle, longueur_max, texte)| {
                let alertes = if lecteur == Lecteur::Equipe {
                    texte.as_deref().map(controle_contenu).unwrap_or_default()
                } else {
                    Vec::new()
                };
                ValeurFicheVue {
                    champ_id,
                    code,
                    libelle,
                    longueur_max,
                    texte,
                    alertes,
                }
            })
            .collect();
        let (a_reporter_de_nouveau, motif_correction) = if lecteur == Lecteur::Equipe {
            (a_reporter_de_nouveau, motif_correction)
        } else {
            (false, None)
        };
        Ok(Some(FicheVue {
            id,
            version,
            etat,
            a_reporter_de_nouveau,
            motif_correction,
            validee_le,
            reportee_le,
            figee_le,
            valeurs,
        }))
    }

    /// Tableau d'avancement des fiches (ORI-255) : tous les élèves pour un gestionnaire, ceux de ses classes pour un professeur principal.
    pub async fn orientation_fiches_avancement_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<AvancementFiches, EntDbError> {
        let gestion = self.ori_gestion(etab, acteur, role).await.is_ok();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_ou_courante(&mut tx, etab, None).await?;
        let total: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_ori_fiche_avenir_champ WHERE etablissement_id = $1 AND annee_id = $2 AND archive_le IS NULL").bind(etab).bind(annee).fetch_one(&mut *tx).await.map_err(db)?;
        let l: Vec<(Uuid, String, String, String, bool, i64)> = sqlx::query_as(
            "SELECT e.id, e.nom, e.prenom, f.etat, f.a_reporter_de_nouveau,
                    (SELECT count(*) FROM ent_ori_fiche_avenir_valeur v WHERE v.etablissement_id = f.etablissement_id AND v.fiche_id = f.id AND v.version = f.version)
               FROM ent_ori_fiche_avenir f JOIN ent_eleve e ON e.etablissement_id = f.etablissement_id AND e.id = f.eleve_id
              WHERE f.etablissement_id = $1 AND f.annee_id = $2
                AND ($4 OR EXISTS (SELECT 1 FROM ent_ori_fiche_delegation dg WHERE dg.etablissement_id = f.etablissement_id AND dg.eleve_id = f.eleve_id AND dg.annee_id = f.annee_id AND dg.delegue_user_id = $3 AND dg.retire_le IS NULL) OR EXISTS (
                      SELECT 1 FROM ent_mission m
                        JOIN ent_mission_type t ON t.id = m.type_id AND t.code = 'professeur_principal'
                        JOIN ent_mission_perimetre p ON p.etablissement_id = m.etablissement_id AND p.mission_id = m.id
                        JOIN ent_affectation a ON a.etablissement_id = m.etablissement_id AND a.classe_id = p.cible_id AND a.eleve_id = f.eleve_id
                       WHERE m.etablissement_id = $1 AND m.agent_id = $3 AND m.annule_le IS NULL
                         AND m.du <= ent_aujourdhui_etab($1) AND (m.au IS NULL OR m.au >= ent_aujourdhui_etab($1)) AND p.nature = 'classe'
                         AND a.date_debut <= ent_aujourdhui_etab($1) AND (a.date_fin IS NULL OR a.date_fin >= ent_aujourdhui_etab($1))))
              ORDER BY f.etat, e.nom, e.prenom, e.id LIMIT 1000")
            .bind(etab).bind(annee).bind(acteur).bind(gestion).fetch_all(&mut *tx).await.map_err(db)?;
        if !gestion {
            // Un professeur principal sans fiche dans son périmètre doit tout de même être professeur principal de quelqu'un.
            let pp: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_mission m JOIN ent_mission_type t ON t.id = m.type_id AND t.code = 'professeur_principal' WHERE m.etablissement_id = $1 AND m.agent_id = $2 AND m.annule_le IS NULL)")
                .bind(etab).bind(acteur).fetch_one(&mut *tx).await.map_err(db)?;
            if !pp {
                return Err(EntDbError::Forbidden);
            }
        }
        tx.commit().await.map_err(db)?;
        let compte = |e: &str| l.iter().filter(|x| x.3 == e).count() as i64;
        Ok(AvancementFiches {
            brouillons: compte("brouillon"),
            validees: compte("validee"),
            reportees: compte("reportee"),
            figees: compte("figee"),
            lignes: l
                .into_iter()
                .map(
                    |(eleve_id, nom, prenom, etat, a_reporter_de_nouveau, champs_remplis)| {
                        LigneFiche {
                            eleve_id,
                            nom,
                            prenom,
                            etat,
                            a_reporter_de_nouveau,
                            champs_remplis,
                            champs_total: total,
                        }
                    },
                )
                .collect(),
        })
    }

    // ── Avis du chef d'établissement (ORI-247, 248) ──

    /// Propose l'avis sur un vœu déclaré (brouillon) : équipe ; la valeur est celle du référentiel annuel chargé par la direction.
    pub async fn orientation_avis_proposer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        voeu: Uuid,
        valeur: Uuid,
    ) -> Result<Uuid, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, annee): (Uuid, Uuid) = sqlx::query_as("SELECT eleve_id, annee_id FROM ent_ori_psup_voeu WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL")
            .bind(etab).bind(voeu).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        self.psup_redacteur(&mut tx, etab, acteur, role, eleve)
            .await?;
        let ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_ori_avis_chef_valeur WHERE etablissement_id = $1 AND id = $2 AND annee_id = $3 AND archive_le IS NULL)").bind(etab).bind(valeur).bind(annee).fetch_one(&mut *tx).await.map_err(db)?;
        if !ok {
            return Err(introuvable());
        }
        let existant: Option<(Uuid, String)> = sqlx::query_as("SELECT id, etat FROM ent_ori_avis_chef WHERE etablissement_id = $1 AND psup_voeu_id = $2 FOR UPDATE").bind(etab).bind(voeu).fetch_optional(&mut *tx).await.map_err(db)?;
        let id = match existant {
            Some((_, etat)) if etat == "valide" => {
                return Err(refus(RefusMetier::Conflit, "L'avis est déjà validé."))
            }
            Some((id, _)) => {
                sqlx::query("UPDATE ent_ori_avis_chef SET avis_valeur_id = $3, propose_par = $4, relu_le = NULL WHERE etablissement_id = $1 AND id = $2").bind(etab).bind(id).bind(valeur).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
                id
            }
            None => {
                let id = Uuid::new_v4();
                sqlx::query("INSERT INTO ent_ori_avis_chef (id, etablissement_id, eleve_id, annee_id, psup_voeu_id, avis_valeur_id, propose_par) VALUES ($1, $2, $3, $4, $5, $6, $7)")
                    .bind(id).bind(etab).bind(eleve).bind(annee).bind(voeu).bind(valeur).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
                id
            }
        };
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Valide un avis (direction seule). Une valeur qui exige une relecture ne se valide que si `relu` atteste la relecture de cet avis (R-OR18).
    pub async fn orientation_avis_valider_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        relu: bool,
    ) -> Result<(), EntDbError> {
        self.ori_parametrage(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (etat, exige): (String, bool) = sqlx::query_as(
            "SELECT a.etat, v.exige_relecture FROM ent_ori_avis_chef a JOIN ent_ori_avis_chef_valeur v ON v.etablissement_id = a.etablissement_id AND v.id = a.avis_valeur_id
              WHERE a.etablissement_id = $1 AND a.id = $2 FOR UPDATE OF a")
            .bind(etab).bind(id).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        if etat == "valide" {
            return Err(refus(RefusMetier::Conflit, "L'avis est déjà validé."));
        }
        if exige && !relu {
            return Err(refus(
                RefusMetier::Invalide,
                "Cet avis (réservé ou défavorable) se relit et se valide un par un.",
            ));
        }
        sqlx::query("UPDATE ent_ori_avis_chef SET etat = 'valide', valide_par = $3, valide_le = now(), relu_le = CASE WHEN $4 THEN now() ELSE relu_le END WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).bind(acteur).bind(relu).execute(&mut *tx).await.map_err(erreur_garde)?;
        ori_evenement(&mut tx, etab, types::AVIS_VALIDE, id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Valide en lot les avis qui n'exigent pas de relecture ; rend ceux qui restent à relire un à un (R-OR18).
    pub async fn orientation_avis_valider_lot_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<LotAvis, EntDbError> {
        self.ori_parametrage(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_ou_courante(&mut tx, etab, None).await?;
        let valides = sqlx::query(
            "UPDATE ent_ori_avis_chef a SET etat = 'valide', valide_par = $3, valide_le = now()
              FROM ent_ori_avis_chef_valeur v WHERE v.etablissement_id = a.etablissement_id AND v.id = a.avis_valeur_id AND NOT v.exige_relecture
               AND a.etablissement_id = $1 AND a.annee_id = $2 AND a.etat = 'brouillon'")
            .bind(etab).bind(annee).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?.rows_affected() as i64;
        let a_relire: Vec<Uuid> = sqlx::query_scalar("SELECT a.id FROM ent_ori_avis_chef a WHERE a.etablissement_id = $1 AND a.annee_id = $2 AND a.etat = 'brouillon' ORDER BY a.cree_le, a.id LIMIT 1000")
            .bind(etab).bind(annee).fetch_all(&mut *tx).await.map_err(db)?;
        if valides > 0 {
            ori_evenement(&mut tx, etab, types::AVIS_VALIDE, annee, acteur).await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(LotAvis { valides, a_relire })
    }

    /// Les avis d'un élève : l'équipe tous ; l'élève et la famille d'un mineur les avis **validés**, à partir de la date nationale de consultation.
    pub async fn orientation_avis_eleve_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Option<Uuid>,
    ) -> Result<Vec<AvisVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (cible, lecteur) = self
            .psup_lecteur(&mut tx, etab, acteur, role, eleve)
            .await?;
        let annee = annee_ou_courante(&mut tx, etab, None).await?;
        if lecteur != Lecteur::Equipe
            && !date_atteinte(&mut tx, etab, annee, "fiche_avenir_consultable").await?
        {
            return Ok(Vec::new());
        }
        let l: Vec<(Uuid, Uuid, String, String, String, bool, String)> = sqlx::query_as(
            "SELECT a.id, a.psup_voeu_id, p.formation_libelle, v.code, v.libelle, v.exige_relecture, a.etat
               FROM ent_ori_avis_chef a JOIN ent_ori_psup_voeu p ON p.etablissement_id = a.etablissement_id AND p.id = a.psup_voeu_id AND p.retire_le IS NULL
               JOIN ent_ori_avis_chef_valeur v ON v.etablissement_id = a.etablissement_id AND v.id = a.avis_valeur_id
              WHERE a.etablissement_id = $1 AND a.eleve_id = $2 AND a.annee_id = $3 AND ($4 OR a.etat = 'valide') ORDER BY p.cree_le, a.id LIMIT 100")
            .bind(etab).bind(cible).bind(annee).bind(lecteur == Lecteur::Equipe).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, voeu_id, formation_libelle, avis_code, avis_libelle, exige, etat)| AvisVue {
                    id,
                    voeu_id,
                    formation_libelle,
                    avis_code,
                    avis_libelle,
                    exige_relecture: exige && lecteur == Lecteur::Equipe,
                    etat,
                },
            )
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::controle_contenu;

    #[test]
    fn le_controle_de_contenu_repere_les_termes_interdits_sans_fausse_alerte() {
        assert!(controle_contenu(
            "Élève sérieux, autonome et investi dans les projets collectifs."
        )
        .is_empty());
        assert_eq!(
            controle_contenu("Plusieurs absences et un avertissement ce trimestre."),
            vec!["absences", "avertissement"]
        );
        assert_eq!(
            controle_contenu("Suivi par la psychologue, PAI en place, dispositif ULIS."),
            vec!["psychologue", "pai", "dispositif", "ulis"]
        );
        assert_eq!(
            controle_contenu("Handicap moteur ; traitement médical"),
            vec!["handicap", "médical"]
        );
        // VO23 : phrases ordinaires d'une fiche Avenir ; les mêmes mots, dans leur sens de vie scolaire ou de dispositif,
        // restent signalés.
        for phrase in [
            "À l'aise dans les disciplines scientifiques.",
            "Absence de difficulté à l'oral, absence de lacunes à l'écrit.",
            "Il a accompagné ses camarades lors du forum.",
        ] {
            assert!(controle_contenu(phrase).is_empty(), "{phrase}");
        }
        assert_eq!(
            controle_contenu("Passé en conseil de discipline."),
            vec!["discipline"]
        );
        assert_eq!(
            controle_contenu("Son absence de trois semaines a pesé."),
            vec!["absence"]
        );
        assert_eq!(
            controle_contenu("Accompagné par une éducatrice, accompagnement personnalisé."),
            vec!["accompagné", "accompagnement"]
        );
        // Les mots courants proches ne sont pas signalés.
        assert!(
            controle_contenu("Il pratique la natation, le papier recyclé et la patience.")
                .is_empty()
        );
    }
}
