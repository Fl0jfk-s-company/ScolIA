//! Socle 37 (orientation), lot OR1 : paramètres de l'année, calendrier daté et sourcé, types d'activités, référentiel de la
//! fiche Avenir et catalogue des formations cibles (`docs/socles/37_ORIENTATION.md` §10.1, §19.1, §23, §25.3). Migrations 2740 et 2741.
//!
//! - **Paramètres de l'année** : demi-journées prévues par niveau (préréglage 4, R-OR8), dates de contrôle des « sans solution »
//!   (S37-04) et **mode « doublon »** (ORI-399, R-OR32) : tant que la direction n'a pas décidé « réel », la campagne se tient en
//!   parallèle d'un autre logiciel et aucun envoi aux familles n'est autorisé (les lots suivants lisent `mode_campagne`).
//! - **Calendrier** : dix-huit dates nationales ou académiques, chacune **datée et sourcée** (R-OR2), jamais une constante ; marquées
//!   « à vérifier » tant qu'elles viennent d'une reprise ou d'un texte non relu. Aucun calcul de barème ni de rang (R-OR13).
//! - **Types d'activités** (S37-02) : dix préréglages, jamais supprimés, archivés.
//! - **Référentiel annuel de la fiche Avenir** (ORI-108, RG-O13) : champs et échelle de l'avis du chef, **saisis depuis le texte de
//!   l'année** (ou repris de l'année précédente), jamais en dur.
//! - **Catalogue des formations cibles** (ORI-109, ORI-111) : ajout libre par le secrétariat, archivage, jamais de suppression.
//!
//! Droits : `orientation.plan_gerer` (paramètres, types ; direction) ; `orientation.catalogue_gerer` (catalogue ; secrétariat,
//! direction). Le calendrier et le référentiel de la fiche Avenir se gèrent avec l'un **ou** l'autre (ORI-105 et ORI-108 : secrétariat
//! et direction). Toute lecture exige l'un des deux.
//!
//! Hors de ce lot : liaison d'une formation à une destination du circuit du 23 (`orn_destination` n'existe pas encore : lot OR5),
//! import BCN et annuaire (socle 9, X4), désignation du référent orientation par mission, plan, activités et suivants (OR2 et suivants).

use chrono::{DateTime, Months, NaiveDate, NaiveTime, Utc};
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
    pub const CALENDRIER_MAJ: &str = "orientation.calendrier_maj";
}

const LISTE_MAX: i64 = 500;

// ───────────────────────────── Règles pures ─────────────────────────────

/// Les dix-huit dates du calendrier : `(code, libellé, groupe)`, dans l'ordre d'affichage (§23).
pub const NATURES_CALENDRIER: [(&str, &str, &str); 18] = [
    (
        "rencontres_debut",
        "Rencontres d'orientation : début",
        "Établissement",
    ),
    (
        "rencontres_fin",
        "Rencontres d'orientation : fin",
        "Établissement",
    ),
    (
        "affelnet_famille_debut",
        "Affelnet : saisie des demandes par les familles, début",
        "Affelnet",
    ),
    (
        "affelnet_famille_fin",
        "Affelnet : saisie des demandes par les familles, fin",
        "Affelnet",
    ),
    (
        "affelnet_etab_debut",
        "Affelnet : saisie en établissement, début",
        "Affelnet",
    ),
    (
        "affelnet_etab_fin",
        "Affelnet : saisie en établissement, fin",
        "Affelnet",
    ),
    (
        "affelnet_resultats",
        "Affelnet : publication des résultats du premier tour",
        "Affelnet",
    ),
    (
        "inscription_accueil_limite",
        "Affelnet : date limite d'inscription dans l'établissement d'accueil",
        "Affelnet",
    ),
    (
        "affelnet_tour2_debut",
        "Affelnet : second tour, début",
        "Affelnet",
    ),
    (
        "affelnet_tour2_fin",
        "Affelnet : second tour, fin",
        "Affelnet",
    ),
    (
        "psup_voeux_debut",
        "Parcoursup : saisie des vœux, début",
        "Parcoursup",
    ),
    (
        "psup_voeux_fin",
        "Parcoursup : saisie des vœux, fin",
        "Parcoursup",
    ),
    (
        "psup_confirmation_fin",
        "Parcoursup : confirmation des vœux, fin",
        "Parcoursup",
    ),
    (
        "fiche_avenir_limite",
        "Fiche Avenir : date limite de renseignement",
        "Parcoursup",
    ),
    (
        "fiche_avenir_consultable",
        "Fiche Avenir : consultable par l'élève à partir du",
        "Parcoursup",
    ),
    (
        "psup_admission_debut",
        "Parcoursup : phase d'admission, début",
        "Parcoursup",
    ),
    (
        "psup_admission_fin",
        "Parcoursup : phase d'admission, fin",
        "Parcoursup",
    ),
    (
        "psup_complementaire_fin",
        "Parcoursup : phase complémentaire, fin",
        "Parcoursup",
    ),
];

/// Couples `(avant, après)` : la première date ne peut pas suivre la seconde.
pub const ORDRES_CALENDRIER: [(&str, &str); 10] = [
    ("rencontres_debut", "rencontres_fin"),
    ("affelnet_famille_debut", "affelnet_famille_fin"),
    ("affelnet_etab_debut", "affelnet_etab_fin"),
    ("affelnet_tour2_debut", "affelnet_tour2_fin"),
    ("psup_voeux_debut", "psup_voeux_fin"),
    ("psup_voeux_fin", "psup_confirmation_fin"),
    ("psup_admission_debut", "psup_admission_fin"),
    ("psup_admission_fin", "psup_complementaire_fin"),
    ("fiche_avenir_limite", "fiche_avenir_consultable"),
    ("affelnet_famille_fin", "affelnet_resultats"),
];

/// Les dix types d'activités préréglés (S37-02) : `(code, libellé, compte en demi-journée)`.
pub const TYPES_PREREGLES: [(&str, &str, bool); 10] = [
    ("forum_metiers", "Forum des métiers", true),
    ("salon_orientation", "Salon de l'orientation", true),
    (
        "portes_ouvertes",
        "Portes ouvertes d'un lycée ou d'un établissement du supérieur",
        true,
    ),
    (
        "immersion",
        "Immersion en lycée ou en centre de formation d'apprentis",
        true,
    ),
    ("intervention_pro", "Intervention d'un professionnel", true),
    (
        "atelier_projet",
        "Atelier projet, CV et lettre de motivation",
        true,
    ),
    ("info_voies", "Information sur les voies de formation", true),
    (
        "stage_observation",
        "Stage d'observation en milieu professionnel",
        true,
    ),
    (
        "seance_psyen",
        "Séance avec la psychologue de l'Éducation nationale",
        false,
    ),
    (
        "heure_orientation",
        "Heure de vie de classe consacrée à l'orientation",
        false,
    ),
];

/// Champs de la fiche Avenir proposés comme point de départ (RG-O13) : toujours marqués « à vérifier » avec le texte de l'année.
pub const CHAMPS_AVENIR_PREREGLES: [(&str, &str); 4] = [
    ("methode_travail", "Méthode de travail"),
    ("autonomie", "Autonomie"),
    ("capacite_investir", "Capacité à s'investir"),
    ("engagement", "Engagement et esprit d'initiative"),
];
const LONGUEUR_CHAMP_PREREGLEE: i16 = 1000;

pub const STATUTS_FORMATION: [&str; 6] = [
    "public",
    "prive_contrat",
    "prive_hors_contrat",
    "apprentissage",
    "superieur",
    "autre",
];

pub fn nature_calendrier_valide(n: &str) -> bool {
    NATURES_CALENDRIER.iter().any(|(c, _, _)| *c == n)
}

fn code_valide(c: &str) -> bool {
    let b = c.as_bytes();
    (2..=40).contains(&b.len())
        && b[0].is_ascii_lowercase()
        && b.iter()
            .all(|x| x.is_ascii_lowercase() || x.is_ascii_digit() || *x == b'_')
}

/// UAI : sept chiffres et une lettre majuscule.
pub fn uai_valide(u: &str) -> bool {
    let b = u.as_bytes();
    b.len() == 8 && b[..7].iter().all(u8::is_ascii_digit) && b[7].is_ascii_uppercase()
}

fn texte_opt(
    t: Option<&str>,
    max: usize,
    quoi: &'static str,
) -> Result<Option<String>, EntDbError> {
    match t.map(str::trim).filter(|x| !x.is_empty()) {
        None => Ok(None),
        Some(x) if texte_ligne(x, 1, max) => Ok(Some(x.to_string())),
        Some(_) => Err(refus(RefusMetier::Invalide, quoi)),
    }
}

/// Contrôle l'ordre d'une date qu'on pose contre les autres déjà posées ; renvoie le libellé de la date en conflit.
pub fn ordre_calendrier_viole(
    nature: &str,
    le: NaiveDate,
    autres: &[(String, NaiveDate)],
) -> Option<&'static str> {
    let date_de = |code: &str| autres.iter().find(|(n, _)| n == code).map(|(_, d)| *d);
    let libelle = |code: &str| {
        NATURES_CALENDRIER
            .iter()
            .find(|(c, _, _)| *c == code)
            .map_or("", |(_, l, _)| *l)
    };
    for (avant, apres) in ORDRES_CALENDRIER {
        if apres == nature {
            if let Some(d) = date_de(avant) {
                if d > le {
                    return Some(libelle(avant));
                }
            }
        }
        if avant == nature {
            if let Some(d) = date_de(apres) {
                if le > d {
                    return Some(libelle(apres));
                }
            }
        }
    }
    None
}

// ───────────────────────────── Vues ─────────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct ParametreAnneeVue {
    pub annee_id: Uuid,
    /// `false` : aucune ligne enregistrée, les valeurs sont les préréglages (version 0).
    pub existe: bool,
    pub demi_journees_prevues_defaut: i16,
    pub date_controle_sans_solution: Option<NaiveDate>,
    pub date_cloture_suivi: Option<NaiveDate>,
    /// `doublon` (préréglage : aucun envoi aux familles) ou `reel`.
    pub mode_campagne: String,
    pub mode_decide_le: Option<DateTime<Utc>>,
    pub version: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct DateCalendrierVue {
    pub nature: String,
    pub libelle: String,
    pub groupe: String,
    pub le: Option<NaiveDate>,
    pub heure: Option<NaiveTime>,
    pub source: Option<String>,
    pub a_verifier: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct TypeActiviteVue {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    pub compte_demi_journee: bool,
    pub ordre: i16,
    pub archive: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ChampAvenirVue {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub code: String,
    pub libelle: String,
    pub longueur_max: i16,
    pub ordre: i16,
    pub a_verifier: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct AvisChefValeurVue {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub code: String,
    pub libelle: String,
    pub rang: i16,
    pub exige_relecture: bool,
    pub a_verifier: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct FormationCibleVue {
    pub id: Uuid,
    pub libelle: String,
    pub code_bcn: Option<String>,
    pub uai: Option<String>,
    pub etablissement_libelle: String,
    pub commune: Option<String>,
    pub statut: String,
    pub voie: Option<String>,
    pub recrutement_particulier: bool,
    pub origine: String,
    pub archive: bool,
    pub version: i32,
}

// ───────────────────────────── Commandes ─────────────────────────────

#[derive(Debug, Clone, Deserialize)]
pub struct ModifierParametreAnnee {
    pub demi_journees_prevues_defaut: i16,
    #[serde(default)]
    pub date_controle_sans_solution: Option<NaiveDate>,
    #[serde(default)]
    pub date_cloture_suivi: Option<NaiveDate>,
    /// Version lue (0 : aucune ligne enregistrée).
    pub version: i32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DecisionModeCampagne {
    /// `reel` ou `doublon`.
    pub mode: String,
    pub version: i32,
    /// Passer en mode « réel » autorise les envois aux familles : confirmation renforcée (★).
    #[serde(default)]
    pub confirme: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PoserDateCalendrier {
    pub le: NaiveDate,
    #[serde(default)]
    pub heure: Option<NaiveTime>,
    pub source: String,
    #[serde(default)]
    pub a_verifier: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReprendreAnnee {
    pub depuis_annee_id: Uuid,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreerTypeActivite {
    pub code: String,
    pub libelle: String,
    #[serde(default = "vrai")]
    pub compte_demi_journee: bool,
    #[serde(default)]
    pub ordre: i16,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModifierTypeActivite {
    pub libelle: String,
    pub compte_demi_journee: bool,
    pub ordre: i16,
}

#[derive(Debug, Clone, Deserialize)]
pub struct EcrireChampAvenir {
    pub code: String,
    pub libelle: String,
    pub longueur_max: i16,
    #[serde(default)]
    pub ordre: i16,
    /// `false` : la direction a relu le texte de l'année.
    #[serde(default = "vrai")]
    pub a_verifier: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct EcrireAvisChefValeur {
    pub code: String,
    pub libelle: String,
    pub rang: i16,
    #[serde(default)]
    pub exige_relecture: bool,
    #[serde(default = "vrai")]
    pub a_verifier: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct EcrireFormationCible {
    pub libelle: String,
    #[serde(default)]
    pub code_bcn: Option<String>,
    #[serde(default)]
    pub uai: Option<String>,
    pub etablissement_libelle: String,
    #[serde(default)]
    pub commune: Option<String>,
    pub statut: String,
    #[serde(default)]
    pub voie: Option<String>,
    #[serde(default)]
    pub recrutement_particulier: bool,
    /// Version lue (modification seulement).
    #[serde(default)]
    pub version: i32,
}

fn vrai() -> bool {
    true
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct FiltreFormations {
    #[serde(default)]
    pub q: Option<String>,
    #[serde(default)]
    pub statut: Option<String>,
    #[serde(default)]
    pub archivees: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Niveau {
    Plan,
    PlanOuCatalogue,
    Catalogue,
}

fn est_doublon(e: &sqlx::Error) -> bool {
    matches!(e, sqlx::Error::Database(d) if d.code().as_deref() == Some("23505"))
}

impl PgEnt {
    async fn or1_droit(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        niveau: Niveau,
    ) -> Result<(), EntDbError> {
        let plan = niveau != Niveau::Catalogue
            && self
                .a_action_etablissement(etab, acteur, role, Action::OrientationPlanGerer)
                .await?;
        let catalogue = !plan
            && niveau != Niveau::Plan
            && self
                .a_action_etablissement(etab, acteur, role, Action::OrientationCatalogueGerer)
                .await?;
        if plan || catalogue {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Lecture : l'un ou l'autre droit.
    async fn or1_lecture(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<(), EntDbError> {
        self.or1_droit(etab, acteur, role, Niveau::PlanOuCatalogue)
            .await
    }

    // ───────────── Paramètres de l'année ─────────────

    pub async fn orientation_parametre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Uuid,
    ) -> Result<ParametreAnneeVue, EntDbError> {
        self.or1_lecture(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        annee_bornes(&mut tx, etab, annee).await?;
        let v = parametre_vue(&mut tx, etab, annee).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn orientation_parametre_modifier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Uuid,
        cmd: ModifierParametreAnnee,
    ) -> Result<ParametreAnneeVue, EntDbError> {
        self.or1_droit(etab, acteur, role, Niveau::Plan).await?;
        if !(0..=40).contains(&cmd.demi_journees_prevues_defaut) {
            return Err(refus(
                RefusMetier::Invalide,
                "demi-journées prévues : entre 0 et 40",
            ));
        }
        if let (Some(c), Some(f)) = (cmd.date_controle_sans_solution, cmd.date_cloture_suivi) {
            if f < c {
                return Err(refus(
                    RefusMetier::Invalide,
                    "la clôture du suivi ne précède pas le contrôle des sans-solution",
                ));
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        annee_bornes(&mut tx, etab, annee).await?;
        parametre_verrouiller(&mut tx, etab, annee, cmd.version).await?;
        sqlx::query(
            "UPDATE ori_parametre_annee SET demi_journees_prevues_defaut = $3, date_controle_sans_solution = $4,
                    date_cloture_suivi = $5, version = version + 1, modifie_par = $6, modifie_le = now()
              WHERE etablissement_id = $1 AND annee_id = $2",
        )
        .bind(etab)
        .bind(annee)
        .bind(cmd.demi_journees_prevues_defaut)
        .bind(cmd.date_controle_sans_solution)
        .bind(cmd.date_cloture_suivi)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let v = parametre_vue(&mut tx, etab, annee).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// ORI-399 : le mode « doublon » (aucun envoi aux familles) ou « réel » (décision de la direction, confirmée).
    pub async fn orientation_mode_decider_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Uuid,
        cmd: DecisionModeCampagne,
    ) -> Result<ParametreAnneeVue, EntDbError> {
        self.or1_droit(etab, acteur, role, Niveau::Plan).await?;
        if !matches!(cmd.mode.as_str(), "reel" | "doublon") {
            return Err(refus(RefusMetier::Invalide, "mode : reel ou doublon"));
        }
        if cmd.mode == "reel" && !cmd.confirme {
            return Err(refus(
                RefusMetier::Invalide,
                "passer en mode réel autorise les envois aux familles : confirmation requise",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        annee_bornes(&mut tx, etab, annee).await?;
        parametre_verrouiller(&mut tx, etab, annee, cmd.version).await?;
        sqlx::query(
            "UPDATE ori_parametre_annee SET mode_campagne = $3, mode_decide_par = $4, mode_decide_le = now(),
                    version = version + 1, modifie_par = $4, modifie_le = now()
              WHERE etablissement_id = $1 AND annee_id = $2",
        )
        .bind(etab)
        .bind(annee)
        .bind(&cmd.mode)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let v = parametre_vue(&mut tx, etab, annee).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ───────────── Calendrier ─────────────

    pub async fn orientation_calendrier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Uuid,
    ) -> Result<Vec<DateCalendrierVue>, EntDbError> {
        self.or1_lecture(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        annee_bornes(&mut tx, etab, annee).await?;
        let v = calendrier_vue(&mut tx, etab, annee).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// ORI-105 : pose ou remplace une date, avec sa source. Une date hors de l'année scolaire (à un an près) ou hors d'ordre avec
    /// une date voisine est refusée.
    pub async fn orientation_calendrier_poser_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Uuid,
        nature: &str,
        cmd: PoserDateCalendrier,
    ) -> Result<Vec<DateCalendrierVue>, EntDbError> {
        self.or1_droit(etab, acteur, role, Niveau::PlanOuCatalogue)
            .await?;
        if !nature_calendrier_valide(nature) {
            return Err(refus(RefusMetier::Invalide, "nature de date inconnue"));
        }
        let source = cmd.source.trim().to_string();
        if !texte_ligne(&source, 1, 300) {
            return Err(refus(RefusMetier::Invalide, "source obligatoire (300 caractères au plus, sur une ligne) : texte, note de service ou page"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (debut, fin) = annee_bornes(&mut tx, etab, annee).await?;
        let (min, max) = (
            debut - chrono::Duration::days(366),
            fin + chrono::Duration::days(366),
        );
        if cmd.le < min || cmd.le > max {
            return Err(refus(
                RefusMetier::Invalide,
                "date éloignée de plus d'un an de l'année scolaire",
            ));
        }
        let autres = dates_posees(&mut tx, etab, annee, Some(nature)).await?;
        if ordre_calendrier_viole(nature, cmd.le, &autres).is_some() {
            return Err(refus(
                RefusMetier::Conflit,
                "cette date est incohérente avec une date voisine du calendrier",
            ));
        }
        sqlx::query(
            "INSERT INTO ori_calendrier_date (id, etablissement_id, annee_id, nature, le, heure, source, a_verifier, modifie_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
             ON CONFLICT (etablissement_id, annee_id, nature) DO UPDATE
                SET le = EXCLUDED.le, heure = EXCLUDED.heure, source = EXCLUDED.source, a_verifier = EXCLUDED.a_verifier,
                    modifie_par = EXCLUDED.modifie_par, modifie_le = now()",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(annee)
        .bind(nature)
        .bind(cmd.le)
        .bind(cmd.heure)
        .bind(&source)
        .bind(cmd.a_verifier)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        evenement_calendrier(&mut tx, etab, annee, acteur).await?;
        let v = calendrier_vue(&mut tx, etab, annee).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn orientation_calendrier_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Uuid,
        nature: &str,
    ) -> Result<Vec<DateCalendrierVue>, EntDbError> {
        self.or1_droit(etab, acteur, role, Niveau::PlanOuCatalogue)
            .await?;
        if !nature_calendrier_valide(nature) {
            return Err(refus(RefusMetier::Invalide, "nature de date inconnue"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        annee_bornes(&mut tx, etab, annee).await?;
        let r = sqlx::query("DELETE FROM ori_calendrier_date WHERE etablissement_id = $1 AND annee_id = $2 AND nature = $3")
            .bind(etab)
            .bind(annee)
            .bind(nature)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if r.rows_affected() > 0 {
            evenement_calendrier(&mut tx, etab, annee, acteur).await?;
        }
        let v = calendrier_vue(&mut tx, etab, annee).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Reprend les dates de l'année précédente, décalées d'un an et **toutes marquées « à vérifier »** ; ne remplace aucune date posée.
    pub async fn orientation_calendrier_reprendre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Uuid,
        cmd: ReprendreAnnee,
    ) -> Result<Vec<DateCalendrierVue>, EntDbError> {
        self.or1_droit(etab, acteur, role, Niveau::PlanOuCatalogue)
            .await?;
        if cmd.depuis_annee_id == annee {
            return Err(refus(
                RefusMetier::Invalide,
                "l'année source est l'année cible",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        annee_bornes(&mut tx, etab, annee).await?;
        annee_bornes(&mut tx, etab, cmd.depuis_annee_id).await?;
        let rows = sqlx::query("SELECT nature, le, heure, source FROM ori_calendrier_date WHERE etablissement_id = $1 AND annee_id = $2")
            .bind(etab)
            .bind(cmd.depuis_annee_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let mut repris = 0;
        for r in rows {
            let le: NaiveDate = r.get("le");
            let Some(decale) = le.checked_add_months(Months::new(12)) else {
                continue;
            };
            let source: String = r.get("source");
            let source = format!("Reprise de l'année précédente, à confirmer : {source}");
            let source: String = source.chars().take(300).collect();
            let n = sqlx::query(
                "INSERT INTO ori_calendrier_date (id, etablissement_id, annee_id, nature, le, heure, source, a_verifier, modifie_par)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, true, $8) ON CONFLICT (etablissement_id, annee_id, nature) DO NOTHING",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(annee)
            .bind(r.get::<String, _>("nature"))
            .bind(decale)
            .bind(r.get::<Option<NaiveTime>, _>("heure"))
            .bind(source)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
            repris += n;
        }
        if repris > 0 {
            evenement_calendrier(&mut tx, etab, annee, acteur).await?;
        }
        let v = calendrier_vue(&mut tx, etab, annee).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ───────────── Types d'activités ─────────────

    pub async fn orientation_types_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        archives: bool,
    ) -> Result<Vec<TypeActiviteVue>, EntDbError> {
        self.or1_lecture(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = types_vue(&mut tx, etab, archives).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn orientation_type_creer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: CreerTypeActivite,
    ) -> Result<TypeActiviteVue, EntDbError> {
        self.or1_droit(etab, acteur, role, Niveau::Plan).await?;
        let libelle = cmd.libelle.trim().to_string();
        if !code_valide(&cmd.code)
            || !texte_ligne(&libelle, 1, 120)
            || !(0..=999).contains(&cmd.ordre)
        {
            return Err(refus(
                RefusMetier::Invalide,
                "code (minuscules, chiffres, tiret bas), libellé ou ordre invalide",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        let r = sqlx::query(
            "INSERT INTO ori_type_activite (id, etablissement_id, code, libelle, compte_demi_journee, ordre)
             VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT (etablissement_id, code) DO NOTHING",
        )
        .bind(id)
        .bind(etab)
        .bind(&cmd.code)
        .bind(&libelle)
        .bind(cmd.compte_demi_journee)
        .bind(cmd.ordre)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(refus(
                RefusMetier::Conflit,
                "un type d'activité porte déjà ce code",
            ));
        }
        let v = type_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn orientation_type_modifier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        cmd: ModifierTypeActivite,
    ) -> Result<TypeActiviteVue, EntDbError> {
        self.or1_droit(etab, acteur, role, Niveau::Plan).await?;
        let libelle = cmd.libelle.trim().to_string();
        if !texte_ligne(&libelle, 1, 120) || !(0..=999).contains(&cmd.ordre) {
            return Err(refus(RefusMetier::Invalide, "libellé ou ordre invalide"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query(
            "UPDATE ori_type_activite SET libelle = $3, compte_demi_journee = $4, ordre = $5, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(&libelle)
        .bind(cmd.compte_demi_journee)
        .bind(cmd.ordre)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        let v = type_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Archive (`archiver = true`) ou restaure un type ; idempotent. Un type ne se supprime jamais.
    pub async fn orientation_type_archiver_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        archiver: bool,
    ) -> Result<TypeActiviteVue, EntDbError> {
        self.or1_droit(etab, acteur, role, Niveau::Plan).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query(
            "UPDATE ori_type_activite
                SET archive_le = CASE WHEN $3 THEN COALESCE(archive_le, now()) ELSE NULL END, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(archiver)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        let v = type_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Ajoute les dix types préréglés (S37-02) qui manquent ; ne modifie ni ne restaure aucun type existant. Idempotent.
    pub async fn orientation_types_preregler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<TypeActiviteVue>, EntDbError> {
        self.or1_droit(etab, acteur, role, Niveau::Plan).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        for (i, (code, libelle, demi)) in TYPES_PREREGLES.iter().enumerate() {
            sqlx::query(
                "INSERT INTO ori_type_activite (id, etablissement_id, code, libelle, compte_demi_journee, ordre)
                 VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT (etablissement_id, code) DO NOTHING",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(code)
            .bind(libelle)
            .bind(demi)
            .bind(((i + 1) * 10) as i16)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        let v = types_vue(&mut tx, etab, true).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ───────────── Référentiel de la fiche Avenir ─────────────

    pub async fn orientation_champs_avenir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Uuid,
    ) -> Result<Vec<ChampAvenirVue>, EntDbError> {
        self.or1_lecture(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        annee_bornes(&mut tx, etab, annee).await?;
        let v = champs_vue(&mut tx, etab, annee).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn orientation_champ_avenir_ecrire_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Uuid,
        id: Option<Uuid>,
        cmd: EcrireChampAvenir,
    ) -> Result<ChampAvenirVue, EntDbError> {
        self.or1_droit(etab, acteur, role, Niveau::PlanOuCatalogue)
            .await?;
        let libelle = cmd.libelle.trim().to_string();
        if !code_valide(&cmd.code)
            || !texte_ligne(&libelle, 1, 120)
            || !(50..=4000).contains(&cmd.longueur_max)
            || !(0..=999).contains(&cmd.ordre)
        {
            return Err(refus(
                RefusMetier::Invalide,
                "code, libellé, longueur (50 à 4000) ou ordre invalide",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        annee_bornes(&mut tx, etab, annee).await?;
        let id = match id {
            None => {
                let id = Uuid::new_v4();
                let r = sqlx::query(
                    "INSERT INTO ori_fiche_avenir_champ (id, etablissement_id, annee_id, code, libelle, longueur_max, ordre, a_verifier)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8) ON CONFLICT (etablissement_id, annee_id, code) DO NOTHING",
                )
                .bind(id)
                .bind(etab)
                .bind(annee)
                .bind(&cmd.code)
                .bind(&libelle)
                .bind(cmd.longueur_max)
                .bind(cmd.ordre)
                .bind(cmd.a_verifier)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                if r.rows_affected() == 0 {
                    return Err(refus(
                        RefusMetier::Conflit,
                        "un champ porte déjà ce code cette année",
                    ));
                }
                id
            }
            Some(id) => {
                let r = sqlx::query(
                    "UPDATE ori_fiche_avenir_champ SET code = $4, libelle = $5, longueur_max = $6, ordre = $7, a_verifier = $8, modifie_le = now()
                      WHERE etablissement_id = $1 AND annee_id = $2 AND id = $3",
                )
                .bind(etab)
                .bind(annee)
                .bind(id)
                .bind(&cmd.code)
                .bind(&libelle)
                .bind(cmd.longueur_max)
                .bind(cmd.ordre)
                .bind(cmd.a_verifier)
                .execute(&mut *tx)
                .await;
                match r {
                    Err(e) if est_doublon(&e) => {
                        return Err(refus(
                            RefusMetier::Conflit,
                            "un champ porte déjà ce code cette année",
                        ))
                    }
                    Err(e) => return Err(db(e)),
                    Ok(r) if r.rows_affected() == 0 => return Err(introuvable()),
                    Ok(_) => id,
                }
            }
        };
        let v = champs_vue(&mut tx, etab, annee)
            .await?
            .into_iter()
            .find(|c| c.id == id)
            .ok_or_else(introuvable)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn orientation_champ_avenir_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Uuid,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.or1_droit(etab, acteur, role, Niveau::PlanOuCatalogue)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query("DELETE FROM ori_fiche_avenir_champ WHERE etablissement_id = $1 AND annee_id = $2 AND id = $3")
            .bind(etab)
            .bind(annee)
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

    /// Propose les quatre champs connus de la fiche Avenir, **à vérifier** avec le texte de l'année ; n'écrase rien.
    pub async fn orientation_champs_avenir_preregler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Uuid,
    ) -> Result<Vec<ChampAvenirVue>, EntDbError> {
        self.or1_droit(etab, acteur, role, Niveau::PlanOuCatalogue)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        annee_bornes(&mut tx, etab, annee).await?;
        for (i, (code, libelle)) in CHAMPS_AVENIR_PREREGLES.iter().enumerate() {
            sqlx::query(
                "INSERT INTO ori_fiche_avenir_champ (id, etablissement_id, annee_id, code, libelle, longueur_max, ordre, a_verifier)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, true) ON CONFLICT (etablissement_id, annee_id, code) DO NOTHING",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(annee)
            .bind(code)
            .bind(libelle)
            .bind(LONGUEUR_CHAMP_PREREGLEE)
            .bind(((i + 1) * 10) as i16)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        let v = champs_vue(&mut tx, etab, annee).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn orientation_avis_chef_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Uuid,
    ) -> Result<Vec<AvisChefValeurVue>, EntDbError> {
        self.or1_lecture(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        annee_bornes(&mut tx, etab, annee).await?;
        let v = avis_vue(&mut tx, etab, annee).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn orientation_avis_chef_ecrire_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Uuid,
        id: Option<Uuid>,
        cmd: EcrireAvisChefValeur,
    ) -> Result<AvisChefValeurVue, EntDbError> {
        self.or1_droit(etab, acteur, role, Niveau::PlanOuCatalogue)
            .await?;
        let libelle = cmd.libelle.trim().to_string();
        if !code_valide(&cmd.code)
            || !texte_ligne(&libelle, 1, 120)
            || !(1..=20).contains(&cmd.rang)
        {
            return Err(refus(
                RefusMetier::Invalide,
                "code, libellé ou rang (1 à 20) invalide",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        annee_bornes(&mut tx, etab, annee).await?;
        let id = match id {
            None => {
                let id = Uuid::new_v4();
                let r = sqlx::query(
                    "INSERT INTO ori_avis_chef_valeur (id, etablissement_id, annee_id, code, libelle, rang, exige_relecture, a_verifier)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8) ON CONFLICT DO NOTHING",
                )
                .bind(id)
                .bind(etab)
                .bind(annee)
                .bind(&cmd.code)
                .bind(&libelle)
                .bind(cmd.rang)
                .bind(cmd.exige_relecture)
                .bind(cmd.a_verifier)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                if r.rows_affected() == 0 {
                    return Err(refus(
                        RefusMetier::Conflit,
                        "un avis porte déjà ce code ou ce rang cette année",
                    ));
                }
                id
            }
            Some(id) => {
                let r = sqlx::query(
                    "UPDATE ori_avis_chef_valeur SET code = $4, libelle = $5, rang = $6, exige_relecture = $7, a_verifier = $8, modifie_le = now()
                      WHERE etablissement_id = $1 AND annee_id = $2 AND id = $3",
                )
                .bind(etab)
                .bind(annee)
                .bind(id)
                .bind(&cmd.code)
                .bind(&libelle)
                .bind(cmd.rang)
                .bind(cmd.exige_relecture)
                .bind(cmd.a_verifier)
                .execute(&mut *tx)
                .await;
                match r {
                    Err(e) if est_doublon(&e) => {
                        return Err(refus(
                            RefusMetier::Conflit,
                            "un avis porte déjà ce code ou ce rang cette année",
                        ))
                    }
                    Err(e) => return Err(db(e)),
                    Ok(r) if r.rows_affected() == 0 => return Err(introuvable()),
                    Ok(_) => id,
                }
            }
        };
        let v = avis_vue(&mut tx, etab, annee)
            .await?
            .into_iter()
            .find(|c| c.id == id)
            .ok_or_else(introuvable)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn orientation_avis_chef_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Uuid,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.or1_droit(etab, acteur, role, Niveau::PlanOuCatalogue)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query("DELETE FROM ori_avis_chef_valeur WHERE etablissement_id = $1 AND annee_id = $2 AND id = $3")
            .bind(etab)
            .bind(annee)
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

    /// Reprend champs et échelle de l'avis de l'année précédente (ORI-108) : tout est marqué « à vérifier » ; rien n'est écrasé.
    pub async fn orientation_referentiel_avenir_reprendre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Uuid,
        cmd: ReprendreAnnee,
    ) -> Result<(Vec<ChampAvenirVue>, Vec<AvisChefValeurVue>), EntDbError> {
        self.or1_droit(etab, acteur, role, Niveau::PlanOuCatalogue)
            .await?;
        if cmd.depuis_annee_id == annee {
            return Err(refus(
                RefusMetier::Invalide,
                "l'année source est l'année cible",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        annee_bornes(&mut tx, etab, annee).await?;
        annee_bornes(&mut tx, etab, cmd.depuis_annee_id).await?;
        sqlx::query(
            "INSERT INTO ori_fiche_avenir_champ (id, etablissement_id, annee_id, code, libelle, longueur_max, ordre, a_verifier)
             SELECT gen_random_uuid(), etablissement_id, $2, code, libelle, longueur_max, ordre, true
               FROM ori_fiche_avenir_champ WHERE etablissement_id = $1 AND annee_id = $3
             ON CONFLICT DO NOTHING",
        )
        .bind(etab)
        .bind(annee)
        .bind(cmd.depuis_annee_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "INSERT INTO ori_avis_chef_valeur (id, etablissement_id, annee_id, code, libelle, rang, exige_relecture, a_verifier)
             SELECT gen_random_uuid(), etablissement_id, $2, code, libelle, rang, exige_relecture, true
               FROM ori_avis_chef_valeur WHERE etablissement_id = $1 AND annee_id = $3
             ON CONFLICT DO NOTHING",
        )
        .bind(etab)
        .bind(annee)
        .bind(cmd.depuis_annee_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let champs = champs_vue(&mut tx, etab, annee).await?;
        let avis = avis_vue(&mut tx, etab, annee).await?;
        tx.commit().await.map_err(db)?;
        Ok((champs, avis))
    }

    // ───────────── Catalogue des formations cibles ─────────────

    pub async fn orientation_formations_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        f: FiltreFormations,
    ) -> Result<Vec<FormationCibleVue>, EntDbError> {
        self.or1_lecture(etab, acteur, role).await?;
        if f.statut
            .as_deref()
            .is_some_and(|s| !STATUTS_FORMATION.contains(&s))
        {
            return Err(refus(RefusMetier::Invalide, "statut inconnu"));
        }
        let motif =
            f.q.as_deref()
                .map(str::trim)
                .filter(|q| !q.is_empty())
                .map(|q| {
                    let q: String = q.chars().take(80).collect();
                    format!(
                        "%{}%",
                        q.replace('\\', "\\\\")
                            .replace('%', "\\%")
                            .replace('_', "\\_")
                    )
                });
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(&format!(
            "{SELECT_FORMATION} WHERE etablissement_id = $1 AND ($2 OR archive_le IS NULL)
               AND ($3::text IS NULL OR statut = $3)
               AND ($4::text IS NULL OR libelle ILIKE $4 OR etablissement_libelle ILIKE $4 OR commune ILIKE $4 OR uai ILIKE $4)
             ORDER BY lower(libelle), lower(etablissement_libelle) LIMIT {LISTE_MAX}"
        ))
        .bind(etab)
        .bind(f.archivees)
        .bind(f.statut)
        .bind(motif)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows.iter().map(formation_ligne).collect())
    }

    pub async fn orientation_formation_creer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: EcrireFormationCible,
    ) -> Result<FormationCibleVue, EntDbError> {
        self.or1_droit(etab, acteur, role, Niveau::PlanOuCatalogue)
            .await?;
        let f = formation_valide(&cmd)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        let r = sqlx::query(
            "INSERT INTO ori_formation_cible (id, etablissement_id, libelle, code_bcn, uai, etablissement_libelle, commune, statut, voie,
                    recrutement_particulier, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11) ON CONFLICT DO NOTHING",
        )
        .bind(id)
        .bind(etab)
        .bind(&f.libelle)
        .bind(&f.code_bcn)
        .bind(&f.uai)
        .bind(&f.etablissement_libelle)
        .bind(&f.commune)
        .bind(&cmd.statut)
        .bind(&f.voie)
        .bind(cmd.recrutement_particulier)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(refus(
                RefusMetier::Conflit,
                "cette formation existe déjà dans le catalogue",
            ));
        }
        let v = formation_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn orientation_formation_modifier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        cmd: EcrireFormationCible,
    ) -> Result<FormationCibleVue, EntDbError> {
        self.or1_droit(etab, acteur, role, Niveau::PlanOuCatalogue)
            .await?;
        let f = formation_valide(&cmd)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query(
            "UPDATE ori_formation_cible SET libelle = $4, code_bcn = $5, uai = $6, etablissement_libelle = $7, commune = $8, statut = $9,
                    voie = $10, recrutement_particulier = $11, version = version + 1, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND version = $3",
        )
        .bind(etab)
        .bind(id)
        .bind(cmd.version)
        .bind(&f.libelle)
        .bind(&f.code_bcn)
        .bind(&f.uai)
        .bind(&f.etablissement_libelle)
        .bind(&f.commune)
        .bind(&cmd.statut)
        .bind(&f.voie)
        .bind(cmd.recrutement_particulier)
        .execute(&mut *tx)
        .await;
        match r {
            Err(e) if est_doublon(&e) => {
                return Err(refus(
                    RefusMetier::Conflit,
                    "cette formation existe déjà dans le catalogue",
                ))
            }
            Err(e) => return Err(db(e)),
            Ok(r) if r.rows_affected() == 0 => {
                // Introuvable, ou lue dans une version périmée.
                formation_vue(&mut tx, etab, id).await?;
                return Err(refus(
                    RefusMetier::Conflit,
                    "la formation a été modifiée entre-temps : rechargez",
                ));
            }
            Ok(_) => {}
        }
        let v = formation_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// ORI-111 : archive (ou restaure) une formation ; jamais de suppression. Idempotent.
    pub async fn orientation_formation_archiver_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        archiver: bool,
    ) -> Result<FormationCibleVue, EntDbError> {
        self.or1_droit(etab, acteur, role, Niveau::PlanOuCatalogue)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query(
            "UPDATE ori_formation_cible
                SET archive_le = CASE WHEN $3 THEN COALESCE(archive_le, now()) ELSE NULL END,
                    version = CASE WHEN ($3) = (archive_le IS NOT NULL) THEN version ELSE version + 1 END, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(archiver)
        .execute(&mut *tx)
        .await;
        match r {
            Err(e) if est_doublon(&e) => {
                return Err(refus(
                    RefusMetier::Conflit,
                    "une formation active identique existe déjà : impossible de restaurer",
                ))
            }
            Err(e) => return Err(db(e)),
            Ok(r) if r.rows_affected() == 0 => return Err(introuvable()),
            Ok(_) => {}
        }
        let v = formation_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }
}

// ───────────────────────────── Lectures et aides ─────────────────────────────

struct FormationValidee {
    libelle: String,
    code_bcn: Option<String>,
    uai: Option<String>,
    etablissement_libelle: String,
    commune: Option<String>,
    voie: Option<String>,
}

fn formation_valide(c: &EcrireFormationCible) -> Result<FormationValidee, EntDbError> {
    let libelle = c.libelle.trim().to_string();
    let etablissement_libelle = c.etablissement_libelle.trim().to_string();
    if !texte_ligne(&libelle, 1, 300) || !texte_ligne(&etablissement_libelle, 1, 200) {
        return Err(refus(
            RefusMetier::Invalide,
            "libellé de la formation (300) et de l'établissement (200) obligatoires, sur une ligne",
        ));
    }
    if !STATUTS_FORMATION.contains(&c.statut.as_str()) {
        return Err(refus(
            RefusMetier::Invalide,
            "statut : public, prive_contrat, prive_hors_contrat, apprentissage, superieur ou autre",
        ));
    }
    let uai = texte_opt(c.uai.as_deref(), 8, "UAI invalide")?;
    if uai.as_deref().is_some_and(|u| !uai_valide(u)) {
        return Err(refus(
            RefusMetier::Invalide,
            "UAI : sept chiffres et une lettre majuscule",
        ));
    }
    let code_bcn = texte_opt(c.code_bcn.as_deref(), 20, "code BCN invalide")?;
    if code_bcn
        .as_deref()
        .is_some_and(|b| !b.chars().all(|x| x.is_ascii_alphanumeric()))
    {
        return Err(refus(
            RefusMetier::Invalide,
            "code BCN : lettres et chiffres seulement",
        ));
    }
    Ok(FormationValidee {
        libelle,
        code_bcn,
        uai,
        etablissement_libelle,
        commune: texte_opt(c.commune.as_deref(), 120, "commune invalide")?,
        voie: texte_opt(c.voie.as_deref(), 80, "voie invalide")?,
    })
}

/// Bornes de l'année scolaire ; introuvable si l'année n'est pas celle de l'établissement.
async fn annee_bornes(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Uuid,
) -> Result<(NaiveDate, NaiveDate), EntDbError> {
    let r: Option<(NaiveDate, NaiveDate)> = sqlx::query_as("SELECT date_debut, date_fin FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(annee)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
    r.ok_or_else(introuvable)
}

/// Crée la ligne de paramètres si elle manque, la verrouille et vérifie la version lue (0 : aucune ligne à la lecture).
async fn parametre_verrouiller(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Uuid,
    version_lue: i32,
) -> Result<(), EntDbError> {
    let cree = sqlx::query(
        "INSERT INTO ori_parametre_annee (id, etablissement_id, annee_id) VALUES ($1, $2, $3)
         ON CONFLICT (etablissement_id, annee_id) DO NOTHING",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(annee)
    .execute(&mut *conn)
    .await
    .map_err(db)?
    .rows_affected()
        > 0;
    let (v,): (i32,) = sqlx::query_as("SELECT version FROM ori_parametre_annee WHERE etablissement_id = $1 AND annee_id = $2 FOR UPDATE")
        .bind(etab)
        .bind(annee)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
    if (cree && version_lue == 0) || v == version_lue {
        Ok(())
    } else {
        Err(refus(
            RefusMetier::Conflit,
            "les paramètres ont été modifiés entre-temps : rechargez",
        ))
    }
}

async fn parametre_vue(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Uuid,
) -> Result<ParametreAnneeVue, EntDbError> {
    let r = sqlx::query(
        "SELECT demi_journees_prevues_defaut, date_controle_sans_solution, date_cloture_suivi, mode_campagne, mode_decide_le, version
           FROM ori_parametre_annee WHERE etablissement_id = $1 AND annee_id = $2",
    )
    .bind(etab)
    .bind(annee)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    Ok(match r {
        Some(r) => ParametreAnneeVue {
            annee_id: annee,
            existe: true,
            demi_journees_prevues_defaut: r.get("demi_journees_prevues_defaut"),
            date_controle_sans_solution: r.get("date_controle_sans_solution"),
            date_cloture_suivi: r.get("date_cloture_suivi"),
            mode_campagne: r.get("mode_campagne"),
            mode_decide_le: r.get("mode_decide_le"),
            version: r.get("version"),
        },
        None => ParametreAnneeVue {
            annee_id: annee,
            existe: false,
            demi_journees_prevues_defaut: 4,
            date_controle_sans_solution: None,
            date_cloture_suivi: None,
            mode_campagne: "doublon".into(),
            mode_decide_le: None,
            version: 0,
        },
    })
}

async fn dates_posees(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Uuid,
    sauf: Option<&str>,
) -> Result<Vec<(String, NaiveDate)>, EntDbError> {
    sqlx::query_as("SELECT nature, le FROM ori_calendrier_date WHERE etablissement_id = $1 AND annee_id = $2 AND nature <> COALESCE($3, '')")
        .bind(etab)
        .bind(annee)
        .bind(sauf)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)
}

async fn calendrier_vue(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Uuid,
) -> Result<Vec<DateCalendrierVue>, EntDbError> {
    let rows = sqlx::query("SELECT nature, le, heure, source, a_verifier FROM ori_calendrier_date WHERE etablissement_id = $1 AND annee_id = $2")
        .bind(etab)
        .bind(annee)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
    Ok(NATURES_CALENDRIER
        .iter()
        .map(|(code, libelle, groupe)| {
            let r = rows.iter().find(|r| r.get::<String, _>("nature") == *code);
            DateCalendrierVue {
                nature: (*code).into(),
                libelle: (*libelle).into(),
                groupe: (*groupe).into(),
                le: r.map(|r| r.get("le")),
                heure: r.and_then(|r| r.get("heure")),
                source: r.map(|r| r.get("source")),
                a_verifier: r.is_none_or(|r| r.get("a_verifier")),
            }
        })
        .collect())
}

async fn evenement_calendrier(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Uuid,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    conn.publier(MetierEventDraft {
        etablissement_id: etab,
        type_name: types::CALENDRIER_MAJ.to_string(),
        aggregate: AggregateKind::Orientation,
        aggregate_id: annee,
        eleve_id: None,
        payload: serde_json::json!({ "annee_id": annee }),
        actor_user_id: Some(acteur.to_string()),
    })
    .await?;
    Ok(())
}

fn type_ligne(r: &sqlx::postgres::PgRow) -> TypeActiviteVue {
    TypeActiviteVue {
        id: r.get("id"),
        code: r.get("code"),
        libelle: r.get("libelle"),
        compte_demi_journee: r.get("compte_demi_journee"),
        ordre: r.get("ordre"),
        archive: r.get::<Option<DateTime<Utc>>, _>("archive_le").is_some(),
    }
}

const SELECT_TYPE: &str =
    "SELECT id, code, libelle, compte_demi_journee, ordre, archive_le FROM ori_type_activite";

async fn types_vue(
    conn: &mut PgConnection,
    etab: Uuid,
    archives: bool,
) -> Result<Vec<TypeActiviteVue>, EntDbError> {
    let rows = sqlx::query(&format!("{SELECT_TYPE} WHERE etablissement_id = $1 AND ($2 OR archive_le IS NULL) ORDER BY ordre, libelle"))
        .bind(etab)
        .bind(archives)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
    Ok(rows.iter().map(type_ligne).collect())
}

async fn type_vue(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<TypeActiviteVue, EntDbError> {
    let r = sqlx::query(&format!(
        "{SELECT_TYPE} WHERE etablissement_id = $1 AND id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    Ok(type_ligne(&r))
}

async fn champs_vue(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Uuid,
) -> Result<Vec<ChampAvenirVue>, EntDbError> {
    let rows = sqlx::query(
        "SELECT id, annee_id, code, libelle, longueur_max, ordre, a_verifier FROM ori_fiche_avenir_champ
          WHERE etablissement_id = $1 AND annee_id = $2 ORDER BY ordre, libelle",
    )
    .bind(etab)
    .bind(annee)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(rows
        .iter()
        .map(|r| ChampAvenirVue {
            id: r.get("id"),
            annee_id: r.get("annee_id"),
            code: r.get("code"),
            libelle: r.get("libelle"),
            longueur_max: r.get("longueur_max"),
            ordre: r.get("ordre"),
            a_verifier: r.get("a_verifier"),
        })
        .collect())
}

async fn avis_vue(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Uuid,
) -> Result<Vec<AvisChefValeurVue>, EntDbError> {
    let rows = sqlx::query(
        "SELECT id, annee_id, code, libelle, rang, exige_relecture, a_verifier FROM ori_avis_chef_valeur
          WHERE etablissement_id = $1 AND annee_id = $2 ORDER BY rang",
    )
    .bind(etab)
    .bind(annee)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(rows
        .iter()
        .map(|r| AvisChefValeurVue {
            id: r.get("id"),
            annee_id: r.get("annee_id"),
            code: r.get("code"),
            libelle: r.get("libelle"),
            rang: r.get("rang"),
            exige_relecture: r.get("exige_relecture"),
            a_verifier: r.get("a_verifier"),
        })
        .collect())
}

const SELECT_FORMATION: &str = "SELECT id, libelle, code_bcn, uai, etablissement_libelle, commune, statut, voie, recrutement_particulier,
        origine, archive_le, version FROM ori_formation_cible";

fn formation_ligne(r: &sqlx::postgres::PgRow) -> FormationCibleVue {
    FormationCibleVue {
        id: r.get("id"),
        libelle: r.get("libelle"),
        code_bcn: r.get("code_bcn"),
        uai: r.get("uai"),
        etablissement_libelle: r.get("etablissement_libelle"),
        commune: r.get("commune"),
        statut: r.get("statut"),
        voie: r.get("voie"),
        recrutement_particulier: r.get("recrutement_particulier"),
        origine: r.get("origine"),
        archive: r.get::<Option<DateTime<Utc>>, _>("archive_le").is_some(),
        version: r.get("version"),
    }
}

async fn formation_vue(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<FormationCibleVue, EntDbError> {
    let r = sqlx::query(&format!(
        "{SELECT_FORMATION} WHERE etablissement_id = $1 AND id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    Ok(formation_ligne(&r))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    #[test]
    fn dix_huit_dates_dont_les_codes_sont_ceux_de_la_base() {
        assert_eq!(NATURES_CALENDRIER.len(), 18);
        let mut codes: Vec<&str> = NATURES_CALENDRIER.iter().map(|(c, _, _)| *c).collect();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), 18, "codes distincts");
        for (a, b) in ORDRES_CALENDRIER {
            assert!(
                nature_calendrier_valide(a) && nature_calendrier_valide(b),
                "{a} {b}"
            );
        }
        let sql =
            include_str!("../../../migrations/2740_orientation_or1_parametres_calendrier.sql");
        for c in codes {
            assert!(
                sql.contains(&format!("'{c}'")),
                "{c} absent du CHECK de 2740"
            );
        }
    }

    #[test]
    fn l_ordre_des_dates_est_controle_dans_les_deux_sens() {
        let autres = vec![("affelnet_famille_fin".to_string(), d(2027, 5, 26))];
        assert!(
            ordre_calendrier_viole("affelnet_famille_debut", d(2027, 5, 27), &autres).is_some()
        );
        assert!(ordre_calendrier_viole("affelnet_famille_debut", d(2027, 5, 4), &autres).is_none());
        // Les résultats ne précèdent pas la fin de saisie des familles.
        assert!(ordre_calendrier_viole("affelnet_resultats", d(2027, 5, 1), &autres).is_some());
        assert!(ordre_calendrier_viole("affelnet_resultats", d(2027, 6, 25), &autres).is_none());
        // Sans date voisine, aucune contrainte.
        assert!(ordre_calendrier_viole("psup_voeux_fin", d(2027, 3, 12), &[]).is_none());
    }

    #[test]
    fn dix_types_preregles_aux_codes_valides_et_distincts() {
        assert_eq!(TYPES_PREREGLES.len(), 10);
        let mut codes: Vec<&str> = TYPES_PREREGLES.iter().map(|(c, _, _)| *c).collect();
        assert!(codes.iter().all(|c| code_valide(c)));
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), 10);
        assert!(CHAMPS_AVENIR_PREREGLES.iter().all(|(c, _)| code_valide(c)));
    }

    #[test]
    fn codes_et_uai() {
        assert!(code_valide("forum_metiers") && code_valide("a1"));
        for mauvais in ["", "a", "1abc", "Forum", "a b", "é_é", &"a".repeat(41)] {
            assert!(!code_valide(mauvais), "{mauvais}");
        }
        assert!(uai_valide("0760001A") && uai_valide("0761234Z"));
        for mauvais in ["0760001a", "076000A", "07600011", "0760001AB", ""] {
            assert!(!uai_valide(mauvais), "{mauvais}");
        }
    }

    #[test]
    fn la_formation_est_validee_avant_la_base() {
        let base = EcrireFormationCible {
            libelle: "2de générale et technologique".into(),
            code_bcn: None,
            uai: Some("0760001A".into()),
            etablissement_libelle: "Lycée Exemple".into(),
            commune: Some("Rouen".into()),
            statut: "public".into(),
            voie: None,
            recrutement_particulier: false,
            version: 0,
        };
        assert!(formation_valide(&base).is_ok());
        for mauvais in [
            EcrireFormationCible {
                statut: "inconnu".into(),
                ..base.clone()
            },
            EcrireFormationCible {
                uai: Some("123".into()),
                ..base.clone()
            },
            EcrireFormationCible {
                libelle: "  ".into(),
                ..base.clone()
            },
            EcrireFormationCible {
                etablissement_libelle: "a\nb".into(),
                ..base.clone()
            },
            EcrireFormationCible {
                code_bcn: Some("a-b".into()),
                ..base.clone()
            },
        ] {
            assert!(formation_valide(&mauvais).is_err());
        }
    }
}
