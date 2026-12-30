//! Socle 46 (instances et vie démocratique), lot DEM0 : référentiel des types, instances, sièges, mandats saisis
//! (`46_INSTANCES.md` §8, §20.1 IVD-100 à IVD-111, §22, §24.1). Migrations 2920 et 2921.
//!
//! - **Référentiel** (IVD-100) : types d'instances, collèges, règles de séance, lus en base (jamais codés ici). Une règle
//!   non vérifiée (`quorum_mode = non_defini`) n'est **jamais** déduite : [`regles::quorum_requis`] la refuse.
//! - **Instance** (IVD-101, IVD-102) : d'un type réglementaire (un exemplaire par année) ou libre.
//! - **Siège, mandat** (IVD-104 à IVD-107) : un mandat est daté, ne se supprime ni ne se réécrit, se **clôt** une fois
//!   (motif codé) ; un remplacement clôt l'ancien et ouvre le nouveau en une transaction ; deux mandats ne se chevauchent
//!   jamais sur un siège (contrainte d'exclusion) ; un élu exige sa pièce (PV) ou son scrutin.
//! - **Composition à une date** (IVD-103, IVD-115) : sièges, titulaires, vacances, collège incomplet ; aucune coordonnée.
//! - **Ports** consommés par les autres socles (13, 19, 23) : [`PgEnt::instances_composition`],
//!   [`PgEnt::instances_mandats_de`], [`PgEnt::instances_regle_quorum`].
//!
//! Droits : `instances.lire` (composition, mandats), `instances.gerer` (instances, sièges, mandats, clôtures),
//! `mandats.saisir` (mandats ; sans `instances.gerer`, **élèves seulement** : la CPE ne touche pas aux mandats d'adultes).
//! Le lot ne crée ni élection, ni séance, ni vote ; la conversion des saisies locales du 13 et du 23 (IVD-110) suit
//! avec l'écran du 13 (lot D5).

use chrono::NaiveDate;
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
    pub const INSTANCE_CREEE: &str = "instances.creee";
    pub const MANDAT_OUVERT: &str = "instances.mandat_ouvert";
    pub const MANDAT_CLOS: &str = "instances.mandat_clos";
}

pub const FONDEMENTS: [&str; 4] = ["election", "designation", "de_droit", "tirage_au_sort"];
/// Motifs de clôture posés à la main ; `remplacement` n'est posé que par le remplacement lui-même.
pub const MOTIFS_CLOTURE: [&str; 5] = ["fin", "demission", "perte_qualite", "deces", "annulation"];
const SIEGES_MAX: i64 = 200;

/// Règles pures (testées sans base).
pub mod regles {
    use super::*;

    /// Nombre de présents requis, pour un quorum « majorité des membres en exercice » : plus de la moitié.
    /// Un mode `non_defini` ou un effectif nul est **refusé** : on ne calcule pas un quorum que l'on ne connaît pas.
    pub fn quorum_requis(mode: &str, en_exercice: u32) -> Result<u32, EntDbError> {
        match mode {
            "majorite_en_exercice" if en_exercice > 0 => Ok(en_exercice / 2 + 1),
            "majorite_en_exercice" => Err(refus(
                RefusMetier::Conflit,
                "aucun membre en exercice : quorum impossible à calculer",
            )),
            "tiers" if en_exercice > 0 => Ok(en_exercice.div_ceil(3)),
            "aucun" => Ok(0),
            _ => Err(refus(
                RefusMetier::Conflit,
                "règle de quorum non définie pour ce type d'instance (non vérifiée)",
            )),
        }
    }

    /// Un mandat est en cours à `jour` : commencé, non clos avant ce jour, non échu (bornes `[du, fin)`).
    pub fn en_cours(
        du: NaiveDate,
        au_prevu: Option<NaiveDate>,
        clos_le: Option<NaiveDate>,
        jour: NaiveDate,
    ) -> bool {
        let fin = clos_le.or(au_prevu);
        du <= jour && fin.is_none_or(|f| jour < f)
    }

    pub fn fondement_valide(f: &str) -> bool {
        FONDEMENTS.contains(&f)
    }
}

// ───────────────────────────── Vues ─────────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct CollegeVue {
    pub code: String,
    pub libelle: String,
    pub voix: String,
    pub ordre: i16,
}

#[derive(Debug, Clone, Serialize)]
pub struct RegleVue {
    pub quorum_mode: String,
    pub delai_convocation_jours: Option<i32>,
    pub delai_urgence_jours: Option<i32>,
    pub seconde_conv_min_jours: Option<i32>,
    pub seconde_conv_max_jours: Option<i32>,
    pub seances_min_par_an: Option<i32>,
    pub procurations_max: Option<i32>,
    pub vote_secret_sur_demande: Option<bool>,
    pub voix_preponderante_president: Option<bool>,
    pub distance_autorisee: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TypeInstanceVue {
    pub code: String,
    pub regime: String,
    pub libelle: String,
    pub duree_mandat_mois: Option<i32>,
    pub publicite: String,
    pub source_ref: String,
    pub verifie: bool,
    pub colleges: Vec<CollegeVue>,
    pub regle: Option<RegleVue>,
}

#[derive(Debug, Clone, Serialize)]
pub struct InstanceVue {
    pub id: Uuid,
    pub type_code: Option<String>,
    pub libelle: String,
    pub annee_id: Uuid,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub etat: String,
}

/// L'année scolaire courante de l'établissement (point d'entrée des écrans : instances et campagne des délégués).
#[derive(Debug, Clone, Serialize)]
pub struct AnneeCourante {
    pub annee_id: Uuid,
    pub libelle: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SiegeVue {
    pub id: Uuid,
    pub college_code: Option<String>,
    pub rang: i32,
    pub qualite: String,
    pub voix: String,
    pub titulaire_siege_id: Option<Uuid>,
    pub libelle: Option<String>,
}

/// Un siège et son occupant à la date demandée. `personne_nom` : nom et prénom, **jamais** de coordonnées.
#[derive(Debug, Clone, Serialize)]
pub struct LigneComposition {
    pub siege: SiegeVue,
    pub mandat_id: Option<Uuid>,
    pub personne_id: Option<Uuid>,
    pub personne_nom: Option<String>,
    pub fondement: Option<String>,
    pub du: Option<NaiveDate>,
    pub au_prevu: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CollegeEtat {
    pub college_code: Option<String>,
    pub sieges: u32,
    pub pourvus: u32,
    pub vacants: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct Composition {
    pub instance: InstanceVue,
    pub date: NaiveDate,
    pub lignes: Vec<LigneComposition>,
    pub par_college: Vec<CollegeEtat>,
    /// Titulaires à voix délibérative en exercice : base du quorum.
    pub en_exercice_deliberatif: u32,
    pub vacants: u32,
    /// Tous les sièges sont pourvus (IVD-115 : sinon la composition est signalée incomplète).
    pub complete: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct MandatVue {
    pub id: Uuid,
    pub instance_id: Uuid,
    pub instance_libelle: String,
    pub siege_id: Uuid,
    pub college_code: Option<String>,
    pub qualite: String,
    pub voix: String,
    pub fondement: String,
    pub du: NaiveDate,
    pub au_prevu: Option<NaiveDate>,
    pub clos_le: Option<NaiveDate>,
    pub motif_cloture: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RegleQuorum {
    pub quorum_mode: String,
    pub en_exercice: u32,
    /// `None` quand la règle n'est pas définie : le consommateur ne doit pas inventer de quorum.
    pub quorum_requis: Option<u32>,
}

// ───────────────────────────── Commandes ─────────────────────────────

#[derive(Debug, Clone, Deserialize)]
pub struct CreerInstance {
    /// Code d'un type du référentiel ; absent = instance libre (sans règle réglementaire).
    pub type_code: Option<String>,
    /// Libellé ; par défaut, celui du type.
    pub libelle: Option<String>,
    pub annee_id: Uuid,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AjouterSiege {
    pub college_code: Option<String>,
    /// `titulaire` (défaut) ou `suppleant`.
    pub qualite: Option<String>,
    /// Pour un suppléant : le siège du titulaire.
    pub titulaire_siege_id: Option<Uuid>,
    /// `deliberative` ou `consultative` ; par défaut, celle du collège (délibérative sinon).
    pub voix: Option<String>,
    pub libelle: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SaisirMandat {
    pub siege_id: Uuid,
    pub personne_id: Uuid,
    pub fondement: String,
    pub du: NaiveDate,
    pub au_prevu: Option<NaiveDate>,
    pub designant: Option<String>,
    /// PV d'élection papier (pièce du socle 7), obligatoire pour un élu saisi à la main.
    pub piece_id: Option<Uuid>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CloreMandat {
    pub clos_le: NaiveDate,
    pub motif: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RemplacerMandat {
    pub personne_id: Uuid,
    pub fondement: String,
    pub a_partir_du: NaiveDate,
    pub au_prevu: Option<NaiveDate>,
    pub designant: Option<String>,
    pub piece_id: Option<Uuid>,
}

/// Une personne que l'on peut désigner à un siège : une fiche personne, ou un élève qui n'en a pas encore.
#[derive(Debug, Clone, Serialize)]
pub struct PersonneChoix {
    pub personne_id: Option<Uuid>,
    pub eleve_id: Option<Uuid>,
    pub nom: String,
    /// `eleve` ou `adulte`.
    pub sorte: String,
}

// ───────────────────────────── Actions ─────────────────────────────

impl PgEnt {
    async fn dem0_exiger(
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

    /// IVD-100 : le référentiel des types, avec collèges et règles de séance.
    pub async fn instances_types_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<TypeInstanceVue>, EntDbError> {
        self.dem0_exiger(etab, acteur, role, Action::InstancesLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let types = sqlx::query(
            "SELECT t.id, t.code, t.regime, t.libelle, t.duree_mandat_mois, t.publicite, t.source_ref, t.verifie,
                    r.quorum_mode, r.delai_convocation_jours, r.delai_urgence_jours, r.seconde_conv_min_jours,
                    r.seconde_conv_max_jours, r.seances_min_par_an, r.procurations_max, r.vote_secret_sur_demande,
                    r.voix_preponderante_president, r.distance_autorisee
               FROM ref_instance_type t LEFT JOIN ref_instance_regle r ON r.type_id = t.id
              WHERE t.au IS NULL ORDER BY t.code",
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::with_capacity(types.len());
        for t in types {
            let id: Uuid = t.get("id");
            let colleges = sqlx::query("SELECT code, libelle, voix, ordre FROM ref_instance_college WHERE type_id = $1 ORDER BY ordre")
                .bind(id)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?
                .into_iter()
                .map(|c| CollegeVue { code: c.get("code"), libelle: c.get("libelle"), voix: c.get("voix"), ordre: c.get("ordre") })
                .collect();
            let regle = t
                .get::<Option<String>, _>("quorum_mode")
                .map(|quorum_mode| RegleVue {
                    quorum_mode,
                    delai_convocation_jours: t.get("delai_convocation_jours"),
                    delai_urgence_jours: t.get("delai_urgence_jours"),
                    seconde_conv_min_jours: t.get("seconde_conv_min_jours"),
                    seconde_conv_max_jours: t.get("seconde_conv_max_jours"),
                    seances_min_par_an: t.get("seances_min_par_an"),
                    procurations_max: t.get("procurations_max"),
                    vote_secret_sur_demande: t.get("vote_secret_sur_demande"),
                    voix_preponderante_president: t.get("voix_preponderante_president"),
                    distance_autorisee: t.get("distance_autorisee"),
                });
            out.push(TypeInstanceVue {
                code: t.get("code"),
                regime: t.get("regime"),
                libelle: t.get("libelle"),
                duree_mandat_mois: t.get("duree_mandat_mois"),
                publicite: t.get("publicite"),
                source_ref: t.get("source_ref"),
                verifie: t.get("verifie"),
                colleges,
                regle,
            });
        }
        Ok(out)
    }

    /// IVD-101, IVD-102 : crée une instance d'un type pour l'année, ou une instance libre.
    pub async fn instance_creer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: CreerInstance,
    ) -> Result<InstanceVue, EntDbError> {
        self.dem0_exiger(etab, acteur, role, Action::InstancesGerer)
            .await?;
        if cmd.au.is_some_and(|a| a < cmd.du) {
            return Err(refus(RefusMetier::Invalide, "la fin précède le début"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (type_id, libelle_type): (Option<Uuid>, Option<String>) = match cmd.type_code.as_deref()
        {
            None => (None, None),
            Some(code) => {
                let r: Option<(Uuid, String)> = sqlx::query_as(
                    "SELECT id, libelle FROM ref_instance_type WHERE code = $1 AND au IS NULL",
                )
                .bind(code)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
                let (id, l) =
                    r.ok_or_else(|| refus(RefusMetier::Invalide, "type d'instance inconnu"))?;
                (Some(id), Some(l))
            }
        };
        let libelle = match (
            cmd.libelle
                .as_deref()
                .map(str::trim)
                .filter(|l| !l.is_empty()),
            libelle_type,
        ) {
            (Some(l), _) => l.to_string(),
            (None, Some(l)) => l,
            (None, None) => {
                return Err(refus(
                    RefusMetier::Invalide,
                    "une instance libre exige un libellé",
                ))
            }
        };
        if !texte_ligne(&libelle, 1, 160) {
            return Err(refus(
                RefusMetier::Invalide,
                "libellé de l'instance : 1 à 160 caractères, sur une ligne",
            ));
        }
        let id = Uuid::new_v4();
        let ok = sqlx::query(
            "INSERT INTO ent_instance (id, etablissement_id, type_id, libelle, annee_id, du, au, cree_par)
             SELECT $1, $2, $3, $4, a.id, $6, $7, $8 FROM ent_annee_scolaire a WHERE a.etablissement_id = $2 AND a.id = $5",
        )
        .bind(id)
        .bind(etab)
        .bind(type_id)
        .bind(&libelle)
        .bind(cmd.annee_id)
        .bind(cmd.du)
        .bind(cmd.au)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => {
                refus(RefusMetier::Conflit, "cette instance existe déjà pour l'année")
            }
            _ => db(e),
        })?;
        if ok.rows_affected() == 0 {
            return Err(introuvable());
        }
        evenement(&mut tx, etab, types::INSTANCE_CREEE, id, acteur).await?;
        let v = instance_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn instances_liste_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee_id: Uuid,
    ) -> Result<Vec<InstanceVue>, EntDbError> {
        self.dem0_exiger(etab, acteur, role, Action::InstancesLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ids: Vec<(Uuid,)> = sqlx::query_as("SELECT id FROM ent_instance WHERE etablissement_id = $1 AND annee_id = $2 ORDER BY libelle")
            .bind(etab)
            .bind(annee_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let mut out = Vec::with_capacity(ids.len());
        for (id,) in ids {
            out.push(instance_vue(&mut tx, etab, id).await?);
        }
        Ok(out)
    }

    /// Année courante de l'établissement (droit `instances.lire`) ; `None` si aucune année n'est ouverte.
    pub async fn instances_annee_courante_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Option<AnneeCourante>, EntDbError> {
        self.dem0_exiger(etab, acteur, role, Action::InstancesLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<(Uuid, String)> = sqlx::query_as(
            "SELECT id, libelle FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        Ok(r.map(|(annee_id, libelle)| AnneeCourante { annee_id, libelle }))
    }

    /// Ajoute un siège (titulaire ou suppléant) à une instance ouverte.
    pub async fn instance_siege_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        instance_id: Uuid,
        cmd: AjouterSiege,
    ) -> Result<SiegeVue, EntDbError> {
        self.dem0_exiger(etab, acteur, role, Action::InstancesGerer)
            .await?;
        let qualite = cmd.qualite.as_deref().unwrap_or("titulaire");
        if !["titulaire", "suppleant"].contains(&qualite) {
            return Err(refus(RefusMetier::Invalide, "qualité de siège inconnue"));
        }
        if cmd
            .libelle
            .as_deref()
            .is_some_and(|l| !texte_ligne(l, 1, 120))
        {
            return Err(refus(
                RefusMetier::Invalide,
                "libellé du siège : 1 à 120 caractères, sur une ligne",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (etat, type_id) = instance_ouverte(&mut tx, etab, instance_id).await?;
        // Collège : doit appartenir au type de l'instance ; une instance libre n'en a pas.
        let voix_college: Option<String> = match (cmd.college_code.as_deref(), type_id) {
            (None, _) => None,
            (Some(_), None) => {
                return Err(refus(
                    RefusMetier::Invalide,
                    "une instance libre n'a pas de collège",
                ))
            }
            (Some(c), Some(t)) => {
                let r: Option<(String,)> = sqlx::query_as(
                    "SELECT voix FROM ref_instance_college WHERE type_id = $1 AND code = $2",
                )
                .bind(t)
                .bind(c)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
                Some(
                    r.ok_or_else(|| {
                        refus(
                            RefusMetier::Invalide,
                            "collège inconnu pour ce type d'instance",
                        )
                    })?
                    .0,
                )
            }
        };
        debug_assert!(etat != "close");
        let voix = match cmd.voix.as_deref() {
            Some(v) if ["deliberative", "consultative"].contains(&v) => v.to_string(),
            Some(_) => return Err(refus(RefusMetier::Invalide, "voix inconnue")),
            None => voix_college.unwrap_or_else(|| "deliberative".into()),
        };
        if qualite == "suppleant" {
            let t = cmd.titulaire_siege_id.ok_or_else(|| {
                refus(
                    RefusMetier::Invalide,
                    "un suppléant désigne le siège de son titulaire",
                )
            })?;
            let ok: Option<(String,)> =
                sqlx::query_as("SELECT qualite FROM ent_instance_siege WHERE etablissement_id = $1 AND id = $2 AND instance_id = $3")
                    .bind(etab)
                    .bind(t)
                    .bind(instance_id)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(db)?;
            match ok {
                Some((q,)) if q == "titulaire" => {}
                Some(_) => {
                    return Err(refus(
                        RefusMetier::Invalide,
                        "le siège du titulaire doit être un siège de titulaire",
                    ))
                }
                None => return Err(introuvable()),
            }
        } else if cmd.titulaire_siege_id.is_some() {
            return Err(refus(
                RefusMetier::Invalide,
                "seul un suppléant désigne un titulaire",
            ));
        }
        let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_instance_siege WHERE etablissement_id = $1 AND instance_id = $2")
            .bind(etab)
            .bind(instance_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if n >= SIEGES_MAX {
            return Err(refus(
                RefusMetier::Conflit,
                "trop de sièges dans cette instance",
            ));
        }
        let (rang,): (i32,) = sqlx::query_as(
            "SELECT COALESCE(max(rang), 0)::int + 1 FROM ent_instance_siege
              WHERE etablissement_id = $1 AND instance_id = $2 AND college_code IS NOT DISTINCT FROM $3 AND qualite = $4",
        )
        .bind(etab)
        .bind(instance_id)
        .bind(cmd.college_code.as_deref())
        .bind(qualite)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_instance_siege (id, etablissement_id, instance_id, college_code, rang, qualite, voix, titulaire_siege_id, libelle)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(id)
        .bind(etab)
        .bind(instance_id)
        .bind(cmd.college_code.as_deref())
        .bind(rang)
        .bind(qualite)
        .bind(&voix)
        .bind(cmd.titulaire_siege_id)
        .bind(cmd.libelle.as_deref().map(str::trim))
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let v = SiegeVue {
            id,
            college_code: cmd.college_code,
            rang,
            qualite: qualite.into(),
            voix,
            titulaire_siege_id: cmd.titulaire_siege_id,
            libelle: cmd.libelle.map(|l| l.trim().to_string()),
        };
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Recherche par nom de la personne à désigner (nom et prénom, jamais de coordonnées). Sans `instances.gerer`, les
    /// élèves seulement, comme pour la saisie elle-même.
    pub async fn instances_personnes_chercher_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        q: &str,
    ) -> Result<Vec<PersonneChoix>, EntDbError> {
        let gere = self
            .a_action_etablissement(etab, acteur, role, Action::InstancesGerer)
            .await?;
        if !gere
            && !self
                .a_action_etablissement(etab, acteur, role, Action::MandatsSaisir)
                .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let q = q.trim();
        if q.chars().count() < 2 {
            return Err(refus(
                RefusMetier::Invalide,
                "saisissez au moins 2 caractères",
            ));
        }
        let motif = format!(
            "%{}%",
            q.replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_")
        );
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(
            "SELECT personne_id, eleve_id, nom, sorte FROM (
                 SELECT p.id AS personne_id, p.eleve_id, btrim(p.nom || ' ' || COALESCE(p.prenom, '')) AS nom,
                        CASE WHEN p.eleve_id IS NULL THEN 'adulte' ELSE 'eleve' END AS sorte
                   FROM ent_personne p
                  WHERE p.etablissement_id = $1 AND p.fusionnee_dans IS NULL AND ($3 OR p.eleve_id IS NOT NULL)
                 UNION ALL
                 SELECT NULL, e.id, btrim(e.nom || ' ' || e.prenom), 'eleve'
                   FROM ent_eleve e
                  WHERE e.etablissement_id = $1
                    AND NOT EXISTS (SELECT 1 FROM ent_personne p WHERE p.etablissement_id = e.etablissement_id AND p.eleve_id = e.id)
             ) x WHERE nom ILIKE $2 ORDER BY nom LIMIT 20",
        )
        .bind(etab)
        .bind(motif)
        .bind(gere)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        drop(tx);
        // Un élève protégé n'apparaît pas à qui n'a pas à connaître son dossier.
        let ids: Vec<Uuid> = rows.iter().filter_map(|r| r.get("eleve_id")).collect();
        let (_, caches) = self
            .masquer_proteges(etab, acteur, role, &ids, "instances.personnes")
            .await?;
        Ok(rows
            .iter()
            .filter(|r| {
                r.get::<Option<Uuid>, _>("eleve_id")
                    .is_none_or(|e| !caches.contains(&e))
            })
            .map(|r| PersonneChoix {
                personne_id: r.get("personne_id"),
                eleve_id: r.get("eleve_id"),
                nom: r.get("nom"),
                sorte: r.get("sorte"),
            })
            .collect())
    }

    /// Fiche personne d'un élève (créée au besoin) : un mandat désigne toujours une personne.
    pub async fn instances_personne_de_l_eleve_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Uuid, EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::InstancesGerer)
            .await?
            && !self
                .a_action_etablissement(etab, acteur, role, Action::MandatsSaisir)
                .await?
        {
            return Err(EntDbError::Forbidden);
        }
        self.exiger_eleve_visible(etab, acteur, role, eleve_id)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = crate::elections_dem1::personne_de_eleve(&mut tx, etab, eleve_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// IVD-104 : saisit un mandat (avec le PV papier pour un élu).
    pub async fn mandat_saisir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: SaisirMandat,
    ) -> Result<MandatVue, EntDbError> {
        let gere = self
            .a_action_etablissement(etab, acteur, role, Action::InstancesGerer)
            .await?;
        if !gere
            && !self
                .a_action_etablissement(etab, acteur, role, Action::MandatsSaisir)
                .await?
        {
            return Err(EntDbError::Forbidden);
        }
        ouvrir_controle(
            &cmd.fondement,
            cmd.du,
            cmd.au_prevu,
            cmd.designant.as_deref(),
            cmd.piece_id,
        )?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = ouvrir_mandat(&mut tx, etab, acteur, gere, &cmd, None).await?;
        evenement(&mut tx, etab, types::MANDAT_OUVERT, id, acteur).await?;
        let v = mandat_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// IVD-105 : clôt un mandat (une seule fois, motif codé). Le remplacement passe par [`Self::mandat_remplacer_for_actor`].
    pub async fn mandat_clore_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        mandat_id: Uuid,
        cmd: CloreMandat,
    ) -> Result<MandatVue, EntDbError> {
        let gere = self
            .a_action_etablissement(etab, acteur, role, Action::InstancesGerer)
            .await?;
        if !gere
            && !self
                .a_action_etablissement(etab, acteur, role, Action::MandatsSaisir)
                .await?
        {
            return Err(EntDbError::Forbidden);
        }
        if !MOTIFS_CLOTURE.contains(&cmd.motif.as_str()) {
            return Err(refus(
                RefusMetier::Invalide,
                "motif de clôture inconnu (le remplacement a sa propre action)",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        clore(
            &mut tx,
            etab,
            acteur,
            gere,
            mandat_id,
            cmd.clos_le,
            &cmd.motif,
        )
        .await?;
        evenement(&mut tx, etab, types::MANDAT_CLOS, mandat_id, acteur).await?;
        let v = mandat_vue(&mut tx, etab, mandat_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// IVD-106 : remplace le titulaire d'un siège (clôture « remplacement » + nouveau mandat, en une transaction).
    pub async fn mandat_remplacer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        mandat_id: Uuid,
        cmd: RemplacerMandat,
    ) -> Result<MandatVue, EntDbError> {
        let gere = self
            .a_action_etablissement(etab, acteur, role, Action::InstancesGerer)
            .await?;
        if !gere
            && !self
                .a_action_etablissement(etab, acteur, role, Action::MandatsSaisir)
                .await?
        {
            return Err(EntDbError::Forbidden);
        }
        ouvrir_controle(
            &cmd.fondement,
            cmd.a_partir_du,
            cmd.au_prevu,
            cmd.designant.as_deref(),
            cmd.piece_id,
        )?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (siege_id,): (Uuid,) = sqlx::query_as(
            "SELECT siege_id FROM ent_mandat WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(mandat_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        clore(
            &mut tx,
            etab,
            acteur,
            gere,
            mandat_id,
            cmd.a_partir_du,
            "remplacement",
        )
        .await?;
        let saisie = SaisirMandat {
            siege_id,
            personne_id: cmd.personne_id,
            fondement: cmd.fondement,
            du: cmd.a_partir_du,
            au_prevu: cmd.au_prevu,
            designant: cmd.designant,
            piece_id: cmd.piece_id,
        };
        let nouveau = ouvrir_mandat(&mut tx, etab, acteur, gere, &saisie, Some(mandat_id)).await?;
        evenement(&mut tx, etab, types::MANDAT_CLOS, mandat_id, acteur).await?;
        evenement(&mut tx, etab, types::MANDAT_OUVERT, nouveau, acteur).await?;
        let v = mandat_vue(&mut tx, etab, nouveau).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// IVD-103, IVD-115 : composition d'une instance à une date (sièges, occupants, vacances, collèges incomplets).
    pub async fn instance_composition_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        instance_id: Uuid,
        date: NaiveDate,
    ) -> Result<Composition, EntDbError> {
        self.dem0_exiger(etab, acteur, role, Action::InstancesLire)
            .await?;
        self.instances_composition(etab, instance_id, date).await
    }

    /// IVD-111 : mes mandats (en cours à la date), pour l'élu connecté.
    pub async fn mes_mandats_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        date: NaiveDate,
    ) -> Result<Vec<MandatVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let personnes: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_personne WHERE etablissement_id = $1 AND user_id = $2",
        )
        .bind(etab)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for (p,) in personnes {
            out.extend(mandats_de(&mut tx, etab, p, date).await?);
        }
        Ok(out)
    }

    // ── Ports (consommés par les socles 13, 19, 23 ; sans rôle : appelés par les services du cœur) ──

    /// Composition d'une instance à une date.
    pub async fn instances_composition(
        &self,
        etab: Uuid,
        instance_id: Uuid,
        date: NaiveDate,
    ) -> Result<Composition, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let instance = instance_vue(&mut tx, etab, instance_id).await?;
        let rows = sqlx::query(
            "SELECT s.id, s.college_code, s.rang, s.qualite, s.voix, s.titulaire_siege_id, s.libelle,
                    m.id AS mandat_id, m.personne_id, m.fondement, m.du, m.au_prevu,
                    CASE WHEN p.id IS NULL THEN NULL
                         ELSE btrim(p.nom || ' ' || COALESCE(p.prenom, '')) END AS personne_nom
               FROM ent_instance_siege s
               LEFT JOIN ent_mandat m ON m.etablissement_id = s.etablissement_id AND m.siege_id = s.id
                    AND m.du <= $3 AND (COALESCE(m.clos_le, m.au_prevu) IS NULL OR $3 < COALESCE(m.clos_le, m.au_prevu))
               LEFT JOIN ent_personne p ON p.etablissement_id = m.etablissement_id AND p.id = m.personne_id
              WHERE s.etablissement_id = $1 AND s.instance_id = $2
              ORDER BY s.college_code NULLS LAST, s.qualite DESC, s.rang",
        )
        .bind(etab)
        .bind(instance_id)
        .bind(date)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut lignes = Vec::with_capacity(rows.len());
        for r in rows {
            lignes.push(LigneComposition {
                siege: SiegeVue {
                    id: r.get("id"),
                    college_code: r.get("college_code"),
                    rang: r.get("rang"),
                    qualite: r.get("qualite"),
                    voix: r.get("voix"),
                    titulaire_siege_id: r.get("titulaire_siege_id"),
                    libelle: r.get("libelle"),
                },
                mandat_id: r.get("mandat_id"),
                personne_id: r.get("personne_id"),
                personne_nom: r.get("personne_nom"),
                fondement: r.get("fondement"),
                du: r.get("du"),
                au_prevu: r.get("au_prevu"),
            });
        }
        // Un siège de suppléant vacant n'est pas une vacance : il ne siège que si le titulaire est empêché.
        let comptes = |l: &LigneComposition| l.siege.qualite == "titulaire";
        let mut par_college: Vec<CollegeEtat> = Vec::new();
        for l in lignes.iter().filter(|l| comptes(l)) {
            let pourvu = l.mandat_id.is_some();
            match par_college
                .iter_mut()
                .find(|c| c.college_code == l.siege.college_code)
            {
                Some(c) => {
                    c.sieges += 1;
                    c.pourvus += u32::from(pourvu);
                    c.vacants += u32::from(!pourvu);
                }
                None => par_college.push(CollegeEtat {
                    college_code: l.siege.college_code.clone(),
                    sieges: 1,
                    pourvus: u32::from(pourvu),
                    vacants: u32::from(!pourvu),
                }),
            }
        }
        let vacants = par_college.iter().map(|c| c.vacants).sum();
        let en_exercice_deliberatif = lignes
            .iter()
            .filter(|l| comptes(l) && l.siege.voix == "deliberative" && l.mandat_id.is_some())
            .count() as u32;
        Ok(Composition {
            instance,
            date,
            lignes,
            par_college,
            en_exercice_deliberatif,
            vacants,
            complete: vacants == 0,
        })
    }

    /// Mandats d'une personne en cours à une date.
    pub async fn instances_mandats_de(
        &self,
        etab: Uuid,
        personne_id: Uuid,
        date: NaiveDate,
    ) -> Result<Vec<MandatVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        mandats_de(&mut tx, etab, personne_id, date).await
    }

    /// Règle de quorum d'une instance à une date : `quorum_requis` vaut `None` si la règle n'est pas définie (instance
    /// libre, type non vérifié) ; le consommateur ne calcule alors aucun quorum.
    pub async fn instances_regle_quorum(
        &self,
        etab: Uuid,
        instance_id: Uuid,
        date: NaiveDate,
    ) -> Result<RegleQuorum, EntDbError> {
        let c = self.instances_composition(etab, instance_id, date).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mode: Option<(String,)> = sqlx::query_as(
            "SELECT r.quorum_mode FROM ent_instance i JOIN ref_instance_regle r ON r.type_id = i.type_id
              WHERE i.etablissement_id = $1 AND i.id = $2",
        )
        .bind(etab)
        .bind(instance_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let mode = mode.map_or_else(|| "non_defini".to_string(), |m| m.0);
        let quorum_requis = regles::quorum_requis(&mode, c.en_exercice_deliberatif).ok();
        Ok(RegleQuorum {
            quorum_mode: mode,
            en_exercice: c.en_exercice_deliberatif,
            quorum_requis,
        })
    }
}

// ───────────────────────────── Aides ─────────────────────────────

fn ouvrir_controle(
    fondement: &str,
    du: NaiveDate,
    au_prevu: Option<NaiveDate>,
    designant: Option<&str>,
    piece: Option<Uuid>,
) -> Result<(), EntDbError> {
    if !regles::fondement_valide(fondement) {
        return Err(refus(RefusMetier::Invalide, "fondement du mandat inconnu"));
    }
    if au_prevu.is_some_and(|a| a <= du) {
        return Err(refus(
            RefusMetier::Invalide,
            "la fin prévue doit suivre le début",
        ));
    }
    if designant.is_some_and(|d| !texte_ligne(d, 1, 120)) {
        return Err(refus(
            RefusMetier::Invalide,
            "désignant : 1 à 120 caractères, sur une ligne",
        ));
    }
    if fondement == "election" && piece.is_none() {
        return Err(refus(
            RefusMetier::Invalide,
            "un élu saisi à la main exige le procès-verbal d'élection",
        ));
    }
    Ok(())
}

pub(crate) async fn evenement(
    conn: &mut PgConnection,
    etab: Uuid,
    type_name: &str,
    id: Uuid,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    conn.publier(MetierEventDraft {
        etablissement_id: etab,
        type_name: type_name.to_string(),
        aggregate: AggregateKind::Instance,
        aggregate_id: id,
        eleve_id: None,
        payload: serde_json::json!({ "id": id }),
        actor_user_id: Some(acteur.to_string()),
    })
    .await?;
    Ok(())
}

async fn instance_vue(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<InstanceVue, EntDbError> {
    let r = sqlx::query(
        "SELECT i.id, t.code AS type_code, i.libelle, i.annee_id, i.du, i.au, i.etat
           FROM ent_instance i LEFT JOIN ref_instance_type t ON t.id = i.type_id
          WHERE i.etablissement_id = $1 AND i.id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    Ok(InstanceVue {
        id: r.get("id"),
        type_code: r.get("type_code"),
        libelle: r.get("libelle"),
        annee_id: r.get("annee_id"),
        du: r.get("du"),
        au: r.get("au"),
        etat: r.get("etat"),
    })
}

/// L'instance existe et n'est pas close ; renvoie son état et son type.
pub(crate) async fn instance_ouverte(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<(String, Option<Uuid>), EntDbError> {
    let r: Option<(String, Option<Uuid>)> = sqlx::query_as(
        "SELECT etat, type_id FROM ent_instance WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    match r {
        None => Err(introuvable()),
        Some((e, _)) if e == "close" => Err(refus(
            RefusMetier::Conflit,
            "instance close : ses sièges et mandats ne changent plus",
        )),
        Some(x) => Ok(x),
    }
}

/// Un mandat d'adulte ne s'ouvre ni ne se clôt par le seul droit `mandats.saisir` : élèves seulement.
async fn exiger_eleve_si_restreint(
    conn: &mut PgConnection,
    etab: Uuid,
    personne_id: Uuid,
    gere: bool,
) -> Result<(), EntDbError> {
    if gere {
        return Ok(());
    }
    let r: Option<(Option<Uuid>,)> =
        sqlx::query_as("SELECT eleve_id FROM ent_personne WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(personne_id)
            .fetch_optional(conn)
            .await
            .map_err(db)?;
    match r {
        Some((Some(_),)) => Ok(()),
        Some((None,)) => Err(EntDbError::Forbidden),
        None => Err(introuvable()),
    }
}

async fn ouvrir_mandat(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
    gere: bool,
    cmd: &SaisirMandat,
    remplace: Option<Uuid>,
) -> Result<Uuid, EntDbError> {
    exiger_eleve_si_restreint(conn, etab, cmd.personne_id, gere).await?;
    let siege: Option<(Uuid,)> = sqlx::query_as(
        "SELECT instance_id FROM ent_instance_siege WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(cmd.siege_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let (instance_id,) = siege.ok_or_else(introuvable)?;
    instance_ouverte(conn, etab, instance_id).await?;
    if cmd.au_prevu.is_some_and(|a| a < cmd.du) {
        return Err(refus(
            RefusMetier::Invalide,
            "la fin prévue précède le début du mandat",
        ));
    }
    // IVD-114, IVD-273 : une personne n'occupe jamais deux sièges de la même instance à la même période.
    let cumul: Option<(i32,)> = sqlx::query_as(
        "SELECT 1 FROM ent_mandat
          WHERE etablissement_id = $1 AND instance_id = $2 AND personne_id = $3 AND id IS DISTINCT FROM $6
            AND daterange(du, COALESCE(clos_le, au_prevu), '[)') && daterange($4, $5, '[)')",
    )
    .bind(etab)
    .bind(instance_id)
    .bind(cmd.personne_id)
    .bind(cmd.du)
    .bind(cmd.au_prevu)
    .bind(remplace)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    if cumul.is_some() {
        return Err(refus(
            RefusMetier::Conflit,
            "cette personne siège déjà dans cette instance sur cette période",
        ));
    }
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_mandat (id, etablissement_id, instance_id, siege_id, personne_id, fondement, designant, piece_id,
                                 du, au_prevu, remplace_mandat_id, saisi_par)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
    )
    .bind(id)
    .bind(etab)
    .bind(instance_id)
    .bind(cmd.siege_id)
    .bind(cmd.personne_id)
    .bind(&cmd.fondement)
    .bind(cmd.designant.as_deref().map(str::trim))
    .bind(cmd.piece_id)
    .bind(cmd.du)
    .bind(cmd.au_prevu)
    .bind(remplace)
    .bind(acteur)
    .execute(conn)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(d) if d.code().as_deref() == Some("23P01") => refus(RefusMetier::Conflit, "ce siège est déjà occupé sur cette période"),
        _ => db(e),
    })?;
    Ok(id)
}

async fn clore(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
    gere: bool,
    mandat_id: Uuid,
    clos_le: NaiveDate,
    motif: &str,
) -> Result<(), EntDbError> {
    let r: Option<(Uuid, NaiveDate, Option<NaiveDate>)> =
        sqlx::query_as("SELECT personne_id, du, clos_le FROM ent_mandat WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(mandat_id)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?;
    let (personne_id, du, deja) = r.ok_or_else(introuvable)?;
    exiger_eleve_si_restreint(conn, etab, personne_id, gere).await?;
    if deja.is_some() {
        return Err(refus(RefusMetier::Conflit, "ce mandat est déjà clos"));
    }
    if clos_le < du {
        return Err(refus(
            RefusMetier::Invalide,
            "la clôture précède le début du mandat",
        ));
    }
    sqlx::query("UPDATE ent_mandat SET clos_le = $3, motif_cloture = $4, clos_par = $5 WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(mandat_id)
        .bind(clos_le)
        .bind(motif)
        .bind(acteur)
        .execute(conn)
        .await
        .map_err(db)?;
    Ok(())
}

const SELECT_MANDAT: &str = "SELECT m.id, m.instance_id, i.libelle AS instance_libelle, m.siege_id, s.college_code, s.qualite, s.voix,
        m.fondement, m.du, m.au_prevu, m.clos_le, m.motif_cloture
   FROM ent_mandat m
   JOIN ent_instance i ON i.etablissement_id = m.etablissement_id AND i.id = m.instance_id
   JOIN ent_instance_siege s ON s.etablissement_id = m.etablissement_id AND s.id = m.siege_id";

fn ligne_mandat(r: &sqlx::postgres::PgRow) -> MandatVue {
    MandatVue {
        id: r.get("id"),
        instance_id: r.get("instance_id"),
        instance_libelle: r.get("instance_libelle"),
        siege_id: r.get("siege_id"),
        college_code: r.get("college_code"),
        qualite: r.get("qualite"),
        voix: r.get("voix"),
        fondement: r.get("fondement"),
        du: r.get("du"),
        au_prevu: r.get("au_prevu"),
        clos_le: r.get("clos_le"),
        motif_cloture: r.get("motif_cloture"),
    }
}

async fn mandat_vue(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<MandatVue, EntDbError> {
    let r = sqlx::query(&format!(
        "{SELECT_MANDAT} WHERE m.etablissement_id = $1 AND m.id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    Ok(ligne_mandat(&r))
}

async fn mandats_de(
    conn: &mut PgConnection,
    etab: Uuid,
    personne_id: Uuid,
    date: NaiveDate,
) -> Result<Vec<MandatVue>, EntDbError> {
    let rows = sqlx::query(&format!(
        "{SELECT_MANDAT} WHERE m.etablissement_id = $1 AND m.personne_id = $2 AND m.du <= $3
            AND (COALESCE(m.clos_le, m.au_prevu) IS NULL OR $3 < COALESCE(m.clos_le, m.au_prevu))
          ORDER BY m.du, i.libelle"
    ))
    .bind(etab)
    .bind(personne_id)
    .bind(date)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(rows.iter().map(ligne_mandat).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn j(a: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, d).unwrap()
    }

    #[test]
    fn quorum_majorite_des_membres_en_exercice() {
        assert_eq!(
            regles::quorum_requis("majorite_en_exercice", 30).unwrap(),
            16
        );
        assert_eq!(
            regles::quorum_requis("majorite_en_exercice", 24).unwrap(),
            13
        );
        assert_eq!(regles::quorum_requis("majorite_en_exercice", 1).unwrap(), 1);
        assert_eq!(
            regles::quorum_requis("majorite_en_exercice", 29).unwrap(),
            15
        );
    }

    #[test]
    fn un_quorum_non_defini_ou_sans_membre_est_refuse() {
        assert!(regles::quorum_requis("non_defini", 10).is_err());
        assert!(regles::quorum_requis("inconnu", 10).is_err());
        assert!(regles::quorum_requis("majorite_en_exercice", 0).is_err());
        assert_eq!(regles::quorum_requis("aucun", 0).unwrap(), 0);
        assert_eq!(regles::quorum_requis("tiers", 10).unwrap(), 4);
    }

    #[test]
    fn un_mandat_est_en_cours_sur_un_intervalle_ferme_ouvert() {
        let (du, fin) = (j(2026, 9, 1), j(2027, 9, 1));
        assert!(!regles::en_cours(du, Some(fin), None, j(2026, 8, 31)));
        assert!(regles::en_cours(du, Some(fin), None, du));
        assert!(regles::en_cours(du, Some(fin), None, j(2027, 8, 31)));
        assert!(!regles::en_cours(du, Some(fin), None, fin));
        // La clôture l'emporte sur la fin prévue ; sans fin, le mandat court.
        assert!(!regles::en_cours(
            du,
            Some(fin),
            Some(j(2026, 12, 1)),
            j(2026, 12, 1)
        ));
        assert!(regles::en_cours(du, None, None, j(2040, 1, 1)));
    }

    #[test]
    fn les_controles_d_ouverture_refusent_l_irregulier() {
        let d = j(2026, 9, 1);
        assert!(
            ouvrir_controle("election", d, None, None, None).is_err(),
            "élu sans PV"
        );
        assert!(ouvrir_controle("election", d, None, None, Some(Uuid::nil())).is_ok());
        assert!(ouvrir_controle("de_droit", d, None, None, None).is_ok());
        assert!(ouvrir_controle("inconnu", d, None, None, None).is_err());
        assert!(
            ouvrir_controle("designation", d, Some(d), None, None).is_err(),
            "fin = début"
        );
        assert!(ouvrir_controle("designation", d, None, Some("deux\nlignes"), None).is_err());
    }
}
