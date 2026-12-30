//! Socle 37 orientation, lot OR1 : paramètres de l'année, calendrier Affelnet et Parcoursup daté, types d'activité,
//! catalogue des formations cibles, référentiels annuels de la fiche Avenir et des avis du chef (`37_ORIENTATION.md` §19.1,
//! §23 ; ORI-100 à 109, RG-O13, D-023). Migration 2740.
//!
//! - **Calendrier** : toute date nationale est un paramètre **daté et sourcé** ; une date corrigée est une nouvelle ligne,
//!   l'ancienne est retirée ; une seule date en vigueur par nature et par année.
//! - **Types d'activité** : préréglages chargés une fois, archivables, jamais supprimés.
//! - **Catalogue des formations** : saisi par l'établissement (BCN, UAI, statut) ; archivable.
//! - **Fiche Avenir et avis du chef** : **rien n'est codé de mémoire** (RG-O13) ; la direction charge les champs et les
//!   valeurs de l'année ; l'année précédente sert de point de départ (copie).
//!
//! Droits : `orientation.gerer` (direction, secrétariat) pour le calendrier, les types et le catalogue ;
//! `orientation.parametrer` (direction) pour les réglages de l'année et les référentiels de la fiche Avenir.

use chrono::{NaiveDate, NaiveTime};
use ent_auth::{Action, Role};
use ent_events::{AggregateKind, MetierEventDraft};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::outbox::Publier;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus, texte_ligne};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const CALENDRIER_MAJ: &str = "orientation.calendrier_maj";
    pub const PARAMETRES_MAJ: &str = "orientation.parametres_maj";
    pub const REFERENTIEL_MAJ: &str = "orientation.referentiel_maj";
}

/// Préréglages des types d'activité : (code, libellé, compte comme demi-journée).
pub const TYPES_PREREGLES: &[(&str, &str, bool)] = &[
    ("forum_metiers", "Forum des métiers", true),
    ("intervention", "Intervention d'un professionnel", true),
    ("visite", "Visite d'entreprise ou d'établissement", true),
    ("immersion", "Immersion", true),
    ("mini_stage", "Mini-stage", true),
    ("salon", "Salon de l'orientation", true),
    ("portes_ouvertes", "Journée portes ouvertes", false),
    ("semaine_orientation", "Semaine de l'orientation", true),
    ("atelier", "Atelier d'aide au choix", false),
];

const NATURES_DATE: [&str; 18] = [
    "affelnet_famille_debut",
    "affelnet_famille_fin",
    "affelnet_etab_debut",
    "affelnet_etab_fin",
    "affelnet_resultats",
    "affelnet_tour2_debut",
    "affelnet_tour2_fin",
    "inscription_accueil_limite",
    "psup_voeux_debut",
    "psup_voeux_fin",
    "psup_confirmation_fin",
    "fiche_avenir_limite",
    "fiche_avenir_consultable",
    "psup_admission_debut",
    "psup_admission_fin",
    "psup_complementaire_fin",
    "rencontres_debut",
    "rencontres_fin",
];
const STATUTS: [&str; 6] = [
    "public",
    "prive_contrat",
    "prive_hors_contrat",
    "apprentissage",
    "superieur",
    "autre",
];

#[derive(Debug, Clone, Serialize)]
pub struct ParametresVue {
    pub annee_id: Uuid,
    pub demi_journees_prevues_defaut: i16,
    pub date_controle_sans_solution: Option<NaiveDate>,
    pub date_cloture_suivi: Option<NaiveDate>,
    pub version: i32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MajParametres {
    pub annee_id: Option<Uuid>,
    pub demi_journees_prevues_defaut: i16,
    pub date_controle_sans_solution: Option<NaiveDate>,
    pub date_cloture_suivi: Option<NaiveDate>,
    /// Version lue ; absente à la première écriture.
    pub version: Option<i32>,
}

/// Mode de l'année (ORI-399) : en « doublon », la campagne tourne à côté de l'outil actuel et rien ne part aux familles
/// sans décision explicite (R-OR32).
#[derive(Debug, Clone, Serialize)]
pub struct ModeCampagneVue {
    pub annee_id: Uuid,
    pub mode: String,
    pub avis_familles: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MajModeCampagne {
    pub annee_id: Option<Uuid>,
    pub mode: String,
    #[serde(default)]
    pub avis_familles: bool,
}

/// Vrai si l'année courante est en doublon sans accord d'envoi aux familles.
pub(crate) async fn avis_familles_suspendus(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_ori_campagne_mode m JOIN ent_annee_scolaire a ON a.etablissement_id = m.etablissement_id AND a.id = m.annee_id AND a.courante
                         WHERE m.etablissement_id = $1 AND m.mode = 'doublon' AND NOT m.avis_familles)")
        .bind(etab).fetch_one(conn).await.map_err(db)
}

#[derive(Debug, Clone, Serialize)]
pub struct DateVue {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub nature: String,
    pub le: NaiveDate,
    pub heure: Option<NaiveTime>,
    pub source: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelleDate {
    pub annee_id: Option<Uuid>,
    pub nature: String,
    pub le: NaiveDate,
    pub heure: Option<NaiveTime>,
    pub source: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct TypeActiviteVue {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    pub compte_demi_journee: bool,
    pub archive: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouveauType {
    pub code: String,
    pub libelle: String,
    pub compte_demi_journee: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct FormationVue {
    pub id: Uuid,
    pub libelle: String,
    pub code_bcn: Option<String>,
    pub uai: Option<String>,
    pub etablissement_libelle: String,
    pub commune: Option<String>,
    pub statut: String,
    pub voie: Option<String>,
    pub recrutement_particulier: bool,
    pub archive: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelleFormation {
    pub libelle: String,
    pub code_bcn: Option<String>,
    pub uai: Option<String>,
    pub etablissement_libelle: String,
    pub commune: Option<String>,
    pub statut: String,
    pub voie: Option<String>,
    #[serde(default)]
    pub recrutement_particulier: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ChampVue {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    pub longueur_max: i16,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouveauChamp {
    pub annee_id: Option<Uuid>,
    pub code: String,
    pub libelle: String,
    pub longueur_max: i16,
}

#[derive(Debug, Clone, Serialize)]
pub struct AvisValeurVue {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    pub rang: i16,
    pub exige_relecture: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelleAvisValeur {
    pub annee_id: Option<Uuid>,
    pub code: String,
    pub libelle: String,
    pub rang: i16,
    #[serde(default)]
    pub exige_relecture: bool,
}

/// Référentiel annuel : tables que l'on archive par identifiant.
#[derive(Debug, Clone, Copy)]
pub enum RefArchivable {
    Type,
    Formation,
    Champ,
    AvisValeur,
}

impl RefArchivable {
    /// Requête d'archivage : une instruction statique par table (aucune table dynamique).
    fn sql(self) -> &'static str {
        match self {
            Self::Type => "UPDATE ent_ori_type_activite SET archive_le = CASE WHEN $3 THEN COALESCE(archive_le, now()) ELSE NULL END WHERE etablissement_id = $1 AND id = $2",
            Self::Formation => "UPDATE ent_ori_formation_cible SET archive_le = CASE WHEN $3 THEN COALESCE(archive_le, now()) ELSE NULL END WHERE etablissement_id = $1 AND id = $2",
            Self::Champ => "UPDATE ent_ori_fiche_avenir_champ SET archive_le = CASE WHEN $3 THEN COALESCE(archive_le, now()) ELSE NULL END WHERE etablissement_id = $1 AND id = $2",
            Self::AvisValeur => "UPDATE ent_ori_avis_chef_valeur SET archive_le = CASE WHEN $3 THEN COALESCE(archive_le, now()) ELSE NULL END WHERE etablissement_id = $1 AND id = $2",
        }
    }
}

fn code_valide(c: &str) -> bool {
    c.len() >= 2
        && c.len() <= 40
        && c.as_bytes()[0].is_ascii_lowercase()
        && c.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

fn optionnel(t: &Option<String>, max: usize) -> bool {
    t.as_deref().is_none_or(|s| texte_ligne(s, 1, max))
}

pub(crate) async fn ori_evenement(
    conn: &mut PgConnection,
    etab: Uuid,
    type_name: &str,
    id: Uuid,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    conn.publier(MetierEventDraft {
        etablissement_id: etab,
        type_name: type_name.to_string(),
        aggregate: AggregateKind::Orientation,
        aggregate_id: id,
        eleve_id: None,
        payload: serde_json::json!({ "id": id }),
        actor_user_id: Some(acteur.to_string()),
    })
    .await?;
    Ok(())
}

async fn annee_ou_courante(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Option<Uuid>,
) -> Result<Uuid, EntDbError> {
    let r: Option<Uuid> = match annee {
        Some(a) => {
            sqlx::query_scalar(
                "SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(a)
            .fetch_optional(conn)
            .await
        }
        None => {
            sqlx::query_scalar(
                "SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante",
            )
            .bind(etab)
            .fetch_optional(conn)
            .await
        }
    }
    .map_err(db)?;
    r.ok_or_else(introuvable)
}

fn erreur_ecriture(e: sqlx::Error) -> EntDbError {
    if let sqlx::Error::Database(d) = &e {
        if d.is_unique_violation() {
            return refus(
                RefusMetier::Conflit,
                "Ce code, ou cette date en vigueur, existe déjà.",
            );
        }
        if d.code().as_deref() == Some("23514") {
            return refus(
                RefusMetier::Invalide,
                "Valeur refusée par les règles de l'établissement.",
            );
        }
    }
    db(e)
}

impl PgEnt {
    pub(crate) async fn ori_gestion(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        self.exiger_action_quelconque(etab, acteur, role, Action::OrientationGerer)
            .await
    }

    pub(crate) async fn ori_parametrage(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        self.exiger_action_quelconque(etab, acteur, role, Action::OrientationParametrer)
            .await
    }

    // ── Mode de l'année (ORI-399) ──

    pub async fn orientation_mode_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Option<Uuid>,
    ) -> Result<ModeCampagneVue, EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_ou_courante(&mut tx, etab, annee).await?;
        let l: Option<(String, bool)> = sqlx::query_as("SELECT mode, avis_familles FROM ent_ori_campagne_mode WHERE etablissement_id = $1 AND annee_id = $2")
            .bind(etab).bind(annee).fetch_optional(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        let (mode, avis_familles) = l.unwrap_or(("reel".to_string(), false));
        Ok(ModeCampagneVue {
            annee_id: annee,
            mode,
            avis_familles,
        })
    }

    /// Direction seule : bascule de l'année entre réel et doublon.
    pub async fn orientation_mode_maj_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        m: MajModeCampagne,
    ) -> Result<(), EntDbError> {
        self.ori_parametrage(etab, acteur, role).await?;
        if m.mode != "reel" && m.mode != "doublon" {
            return Err(refus(RefusMetier::Invalide, "Mode : réel ou doublon."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_ou_courante(&mut tx, etab, m.annee_id).await?;
        sqlx::query("INSERT INTO ent_ori_campagne_mode (etablissement_id, annee_id, mode, avis_familles, decide_par) VALUES ($1, $2, $3, $4, $5)
                     ON CONFLICT (etablissement_id, annee_id) DO UPDATE SET mode = EXCLUDED.mode, avis_familles = EXCLUDED.avis_familles, decide_par = EXCLUDED.decide_par, decide_le = now()")
            .bind(etab).bind(annee).bind(&m.mode).bind(m.mode == "doublon" && m.avis_familles).bind(acteur)
            .execute(&mut *tx).await.map_err(erreur_ecriture)?;
        ori_evenement(&mut tx, etab, types::PARAMETRES_MAJ, annee, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ── Paramètres de l'année (ORI-100) ──

    pub async fn orientation_parametres_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Option<Uuid>,
    ) -> Result<ParametresVue, EntDbError> {
        self.ori_parametrage(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_ou_courante(&mut tx, etab, annee).await?;
        let l: Option<(i16, Option<NaiveDate>, Option<NaiveDate>, i32)> = sqlx::query_as(
            "SELECT demi_journees_prevues_defaut, date_controle_sans_solution, date_cloture_suivi, version FROM ent_ori_parametre_annee WHERE etablissement_id = $1 AND annee_id = $2")
            .bind(etab).bind(annee).fetch_optional(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        // Sans ligne : le préréglage (4 demi-journées, aucune date), version 0.
        let (d, c, f, v) = l.unwrap_or((4, None, None, 0));
        Ok(ParametresVue {
            annee_id: annee,
            demi_journees_prevues_defaut: d,
            date_controle_sans_solution: c,
            date_cloture_suivi: f,
            version: v,
        })
    }

    pub async fn orientation_parametres_maj_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        m: MajParametres,
    ) -> Result<ParametresVue, EntDbError> {
        self.ori_parametrage(etab, acteur, role).await?;
        if !(0..=40).contains(&m.demi_journees_prevues_defaut) {
            return Err(refus(
                RefusMetier::Invalide,
                "De 0 à 40 demi-journées prévues.",
            ));
        }
        if let (Some(a), Some(b)) = (m.date_controle_sans_solution, m.date_cloture_suivi) {
            if b < a {
                return Err(refus(
                    RefusMetier::Invalide,
                    "La clôture du suivi ne précède pas le contrôle des élèves sans solution.",
                ));
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_ou_courante(&mut tx, etab, m.annee_id).await?;
        let existant: Option<i32> = sqlx::query_scalar("SELECT version FROM ent_ori_parametre_annee WHERE etablissement_id = $1 AND annee_id = $2 FOR UPDATE")
            .bind(etab).bind(annee).fetch_optional(&mut *tx).await.map_err(db)?;
        match (existant, m.version) {
            (None, _) => {
                sqlx::query("INSERT INTO ent_ori_parametre_annee (etablissement_id, annee_id, demi_journees_prevues_defaut, date_controle_sans_solution, date_cloture_suivi, modifie_par)
                             VALUES ($1, $2, $3, $4, $5, $6)")
                    .bind(etab).bind(annee).bind(m.demi_journees_prevues_defaut).bind(m.date_controle_sans_solution).bind(m.date_cloture_suivi).bind(acteur)
                    .execute(&mut *tx).await.map_err(erreur_ecriture)?;
            }
            (Some(v), Some(lue)) if v == lue => {
                sqlx::query("UPDATE ent_ori_parametre_annee SET demi_journees_prevues_defaut = $3, date_controle_sans_solution = $4, date_cloture_suivi = $5,
                                    version = version + 1, modifie_par = $6, modifie_le = now() WHERE etablissement_id = $1 AND annee_id = $2")
                    .bind(etab).bind(annee).bind(m.demi_journees_prevues_defaut).bind(m.date_controle_sans_solution).bind(m.date_cloture_suivi).bind(acteur)
                    .execute(&mut *tx).await.map_err(erreur_ecriture)?;
            }
            _ => {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Les paramètres ont changé depuis votre lecture : rechargez.",
                ))
            }
        }
        ori_evenement(&mut tx, etab, types::PARAMETRES_MAJ, annee, acteur).await?;
        tx.commit().await.map_err(db)?;
        self.orientation_parametres_for_actor(etab, acteur, role, Some(annee))
            .await
    }

    // ── Calendrier (ORI-101) ──

    pub async fn orientation_calendrier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Option<Uuid>,
    ) -> Result<Vec<DateVue>, EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_ou_courante(&mut tx, etab, annee).await?;
        let l: Vec<(Uuid, Uuid, String, NaiveDate, Option<NaiveTime>, String)> = sqlx::query_as(
            "SELECT id, annee_id, nature, le, heure, source FROM ent_ori_calendrier_date WHERE etablissement_id = $1 AND annee_id = $2 AND retire_le IS NULL ORDER BY le, heure NULLS FIRST, nature LIMIT 100")
            .bind(etab).bind(annee).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, annee_id, nature, le, heure, source)| DateVue {
                id,
                annee_id,
                nature,
                le,
                heure,
                source,
            })
            .collect())
    }

    /// Pose la date d'une nature pour l'année ; la date en vigueur est retirée dans la même transaction (jamais écrasée).
    pub async fn orientation_date_poser_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: NouvelleDate,
    ) -> Result<Uuid, EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        if !NATURES_DATE.contains(&n.nature.as_str()) {
            return Err(refus(RefusMetier::Invalide, "Nature de date inconnue."));
        }
        if !texte_ligne(&n.source, 1, 300) {
            return Err(refus(
                RefusMetier::Invalide,
                "Toute date nationale cite sa source.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_ou_courante(&mut tx, etab, n.annee_id).await?;
        sqlx::query("UPDATE ent_ori_calendrier_date SET retire_le = now() WHERE etablissement_id = $1 AND annee_id = $2 AND nature = $3 AND retire_le IS NULL")
            .bind(etab).bind(annee).bind(&n.nature).execute(&mut *tx).await.map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_ori_calendrier_date (id, etablissement_id, annee_id, nature, le, heure, source, saisi_par) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)")
            .bind(id).bind(etab).bind(annee).bind(&n.nature).bind(n.le).bind(n.heure).bind(n.source.trim()).bind(acteur)
            .execute(&mut *tx).await.map_err(erreur_ecriture)?;
        ori_evenement(&mut tx, etab, types::CALENDRIER_MAJ, id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn orientation_date_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_ori_calendrier_date SET retire_le = now() WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL")
            .bind(etab).bind(id).execute(&mut *tx).await.map_err(db)?.rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        ori_evenement(&mut tx, etab, types::CALENDRIER_MAJ, id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ── Types d'activité (ORI-102) ──

    pub async fn orientation_types_charger_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<usize, EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut n = 0;
        for (i, (code, lib, demi)) in TYPES_PREREGLES.iter().enumerate() {
            n += sqlx::query("INSERT INTO ent_ori_type_activite (id, etablissement_id, code, libelle, compte_demi_journee, ordre, cree_par) VALUES ($1, $2, $3, $4, $5, $6, $7)
                              ON CONFLICT (etablissement_id, code) DO NOTHING")
                .bind(Uuid::new_v4()).bind(etab).bind(code).bind(lib).bind(demi).bind(i as i16).bind(acteur)
                .execute(&mut *tx).await.map_err(db)?.rows_affected() as usize;
        }
        if n > 0 {
            ori_evenement(&mut tx, etab, types::REFERENTIEL_MAJ, etab, acteur).await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    pub async fn orientation_types_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        avec_archives: bool,
    ) -> Result<Vec<TypeActiviteVue>, EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, String, bool, bool)> = sqlx::query_as(
            "SELECT id, code, libelle, compte_demi_journee, archive_le IS NOT NULL FROM ent_ori_type_activite WHERE etablissement_id = $1 AND ($2 OR archive_le IS NULL) ORDER BY ordre, code LIMIT 200")
            .bind(etab).bind(avec_archives).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, code, libelle, compte_demi_journee, archive)| TypeActiviteVue {
                    id,
                    code,
                    libelle,
                    compte_demi_journee,
                    archive,
                },
            )
            .collect())
    }

    pub async fn orientation_type_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: NouveauType,
    ) -> Result<Uuid, EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        if !code_valide(&n.code) || !texte_ligne(&n.libelle, 1, 120) {
            return Err(refus(RefusMetier::Invalide, "Code (2 à 40 caractères : minuscules, chiffres, tiret bas) ou libellé (120 caractères) invalide."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_ori_type_activite (id, etablissement_id, code, libelle, compte_demi_journee, ordre, cree_par)
                     VALUES ($1, $2, $3, $4, $5, COALESCE((SELECT max(ordre) + 1 FROM ent_ori_type_activite WHERE etablissement_id = $2), 0), $6)")
            .bind(id).bind(etab).bind(&n.code).bind(n.libelle.trim()).bind(n.compte_demi_journee).bind(acteur)
            .execute(&mut *tx).await.map_err(erreur_ecriture)?;
        ori_evenement(&mut tx, etab, types::REFERENTIEL_MAJ, id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    // ── Catalogue des formations (ORI-103) ──

    pub async fn orientation_formations_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        avec_archivees: bool,
    ) -> Result<Vec<FormationVue>, EntDbError> {
        // La famille et le professeur principal saisissent des vœux : ils lisent le catalogue en service, jamais les archives.
        let avec_archivees = match self.ori_gestion(etab, acteur, role).await {
            Ok(()) => avec_archivees,
            Err(e) if !matches!(Role::parse(role), Some(Role::Parent | Role::Prof)) => {
                return Err(e)
            }
            Err(_) => false,
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        type L = (
            Uuid,
            String,
            Option<String>,
            Option<String>,
            String,
            Option<String>,
            String,
            Option<String>,
            bool,
            bool,
        );
        let l: Vec<L> = sqlx::query_as(
            "SELECT id, libelle, code_bcn, uai, etablissement_libelle, commune, statut, voie, recrutement_particulier, archive_le IS NOT NULL
               FROM ent_ori_formation_cible WHERE etablissement_id = $1 AND ($2 OR archive_le IS NULL) ORDER BY libelle, id LIMIT 1000")
            .bind(etab).bind(avec_archivees).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(
                    id,
                    libelle,
                    code_bcn,
                    uai,
                    etablissement_libelle,
                    commune,
                    statut,
                    voie,
                    recrutement_particulier,
                    archive,
                )| FormationVue {
                    id,
                    libelle,
                    code_bcn,
                    uai,
                    etablissement_libelle,
                    commune,
                    statut,
                    voie,
                    recrutement_particulier,
                    archive,
                },
            )
            .collect())
    }

    pub async fn orientation_formation_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: NouvelleFormation,
    ) -> Result<Uuid, EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        let uai_ok = n.uai.as_deref().is_none_or(|u| {
            u.len() == 8
                && u[..7].bytes().all(|b| b.is_ascii_digit())
                && u.as_bytes()[7].is_ascii_alphabetic()
        });
        let bcn_ok = n.code_bcn.as_deref().is_none_or(|c| {
            (1..=20).contains(&c.len()) && c.bytes().all(|b| b.is_ascii_alphanumeric())
        });
        if !texte_ligne(&n.libelle, 1, 300)
            || !texte_ligne(&n.etablissement_libelle, 1, 200)
            || !STATUTS.contains(&n.statut.as_str())
            || !uai_ok
            || !bcn_ok
            || !optionnel(&n.commune, 120)
            || !optionnel(&n.voie, 80)
        {
            return Err(refus(RefusMetier::Invalide, "Formation invalide : libellé, établissement, statut, UAI (7 chiffres et une lettre) ou code BCN."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_ori_formation_cible (id, etablissement_id, libelle, code_bcn, uai, etablissement_libelle, commune, statut, voie, recrutement_particulier, cree_par)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)")
            .bind(id).bind(etab).bind(n.libelle.trim()).bind(n.code_bcn.as_deref()).bind(n.uai.as_deref()).bind(n.etablissement_libelle.trim())
            .bind(n.commune.as_deref().map(str::trim)).bind(&n.statut).bind(n.voie.as_deref().map(str::trim)).bind(n.recrutement_particulier).bind(acteur)
            .execute(&mut *tx).await.map_err(erreur_ecriture)?;
        ori_evenement(&mut tx, etab, types::REFERENTIEL_MAJ, id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    // ── Fiche Avenir et avis du chef : référentiels annuels chargés (RG-O13) ──

    pub async fn orientation_champs_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Option<Uuid>,
    ) -> Result<Vec<ChampVue>, EntDbError> {
        self.ori_parametrage(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_ou_courante(&mut tx, etab, annee).await?;
        let l: Vec<(Uuid, String, String, i16)> = sqlx::query_as(
            "SELECT id, code, libelle, longueur_max FROM ent_ori_fiche_avenir_champ WHERE etablissement_id = $1 AND annee_id = $2 AND archive_le IS NULL ORDER BY ordre, code LIMIT 100")
            .bind(etab).bind(annee).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, code, libelle, longueur_max)| ChampVue {
                id,
                code,
                libelle,
                longueur_max,
            })
            .collect())
    }

    pub async fn orientation_champ_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: NouveauChamp,
    ) -> Result<Uuid, EntDbError> {
        self.ori_parametrage(etab, acteur, role).await?;
        if !code_valide(&n.code)
            || !texte_ligne(&n.libelle, 1, 200)
            || !(1..=4000).contains(&n.longueur_max)
        {
            return Err(refus(
                RefusMetier::Invalide,
                "Code, libellé (200 caractères) ou longueur (1 à 4000) invalide.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_ou_courante(&mut tx, etab, n.annee_id).await?;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_ori_fiche_avenir_champ (id, etablissement_id, annee_id, code, libelle, longueur_max, ordre, cree_par)
                     VALUES ($1, $2, $3, $4, $5, $6, COALESCE((SELECT max(ordre) + 1 FROM ent_ori_fiche_avenir_champ WHERE etablissement_id = $2 AND annee_id = $3), 0), $7)")
            .bind(id).bind(etab).bind(annee).bind(&n.code).bind(n.libelle.trim()).bind(n.longueur_max).bind(acteur)
            .execute(&mut *tx).await.map_err(erreur_ecriture)?;
        ori_evenement(&mut tx, etab, types::REFERENTIEL_MAJ, id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn orientation_avis_valeurs_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Option<Uuid>,
    ) -> Result<Vec<AvisValeurVue>, EntDbError> {
        self.ori_parametrage(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_ou_courante(&mut tx, etab, annee).await?;
        let l: Vec<(Uuid, String, String, i16, bool)> = sqlx::query_as(
            "SELECT id, code, libelle, rang, exige_relecture FROM ent_ori_avis_chef_valeur WHERE etablissement_id = $1 AND annee_id = $2 AND archive_le IS NULL ORDER BY rang, code LIMIT 50")
            .bind(etab).bind(annee).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, code, libelle, rang, exige_relecture)| AvisValeurVue {
                id,
                code,
                libelle,
                rang,
                exige_relecture,
            })
            .collect())
    }

    pub async fn orientation_avis_valeur_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: NouvelleAvisValeur,
    ) -> Result<Uuid, EntDbError> {
        self.ori_parametrage(etab, acteur, role).await?;
        if !code_valide(&n.code) || !texte_ligne(&n.libelle, 1, 120) || !(1..=20).contains(&n.rang)
        {
            return Err(refus(
                RefusMetier::Invalide,
                "Code, libellé (120 caractères) ou rang (1 à 20) invalide.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_ou_courante(&mut tx, etab, n.annee_id).await?;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_ori_avis_chef_valeur (id, etablissement_id, annee_id, code, libelle, rang, exige_relecture, cree_par) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)")
            .bind(id).bind(etab).bind(annee).bind(&n.code).bind(n.libelle.trim()).bind(n.rang).bind(n.exige_relecture).bind(acteur)
            .execute(&mut *tx).await.map_err(erreur_ecriture)?;
        ori_evenement(&mut tx, etab, types::REFERENTIEL_MAJ, id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Copie les champs de la fiche Avenir et les valeurs d'avis d'une année vers une autre (point de départ annuel, RG-O13) ;
    /// ce qui existe déjà dans l'année cible est conservé. Rend (champs, valeurs) ajoutés.
    pub async fn orientation_referentiels_copier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        de: Uuid,
        vers: Uuid,
    ) -> Result<(i64, i64), EntDbError> {
        self.ori_parametrage(etab, acteur, role).await?;
        if de == vers {
            return Err(refus(
                RefusMetier::Invalide,
                "Choisissez deux années différentes.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        annee_ou_courante(&mut tx, etab, Some(de)).await?;
        annee_ou_courante(&mut tx, etab, Some(vers)).await?;
        let c = sqlx::query("INSERT INTO ent_ori_fiche_avenir_champ (id, etablissement_id, annee_id, code, libelle, longueur_max, ordre, cree_par)
                             SELECT gen_random_uuid(), etablissement_id, $3, code, libelle, longueur_max, ordre, $4 FROM ent_ori_fiche_avenir_champ
                              WHERE etablissement_id = $1 AND annee_id = $2 AND archive_le IS NULL ON CONFLICT (etablissement_id, annee_id, code) DO NOTHING")
            .bind(etab).bind(de).bind(vers).bind(acteur).execute(&mut *tx).await.map_err(db)?.rows_affected() as i64;
        let v = sqlx::query("INSERT INTO ent_ori_avis_chef_valeur (id, etablissement_id, annee_id, code, libelle, rang, exige_relecture, cree_par)
                             SELECT gen_random_uuid(), etablissement_id, $3, code, libelle, rang, exige_relecture, $4 FROM ent_ori_avis_chef_valeur
                              WHERE etablissement_id = $1 AND annee_id = $2 AND archive_le IS NULL ON CONFLICT (etablissement_id, annee_id, code) DO NOTHING")
            .bind(etab).bind(de).bind(vers).bind(acteur).execute(&mut *tx).await.map_err(db)?.rows_affected() as i64;
        if c + v > 0 {
            ori_evenement(&mut tx, etab, types::REFERENTIEL_MAJ, vers, acteur).await?;
        }
        tx.commit().await.map_err(db)?;
        Ok((c, v))
    }

    /// Archive (ou rétablit) une ligne de référentiel : elle ne se supprime jamais. Droits : ceux de la famille de référentiel.
    pub async fn orientation_referentiel_archiver_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        quoi: RefArchivable,
        id: Uuid,
        archiver: bool,
    ) -> Result<(), EntDbError> {
        match quoi {
            RefArchivable::Type | RefArchivable::Formation => {
                self.ori_gestion(etab, acteur, role).await?
            }
            RefArchivable::Champ | RefArchivable::AvisValeur => {
                self.ori_parametrage(etab, acteur, role).await?
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(quoi.sql())
            .bind(etab)
            .bind(id)
            .bind(archiver)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        ori_evenement(&mut tx, etab, types::REFERENTIEL_MAJ, id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}
