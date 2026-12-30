//! Socle 22 (compétences), lot C1 : référentiel national en lecture, référentiels de l'établissement versionnés, paramètres
//! de l'année (`22_COMPETENCES.md` §17.1 CMP-100 à CMP-112, §18 R-C2, R-C3, R-C4, R-C17). Migrations 2441 à 2443.
//!
//! - **Référentiel national** (CMP-100) : 8 composantes du socle, échelles, types d'attestation ; fourni par ScolIA, en
//!   lecture seule, jamais modifiable par un établissement (R-C2).
//! - **Référentiels d'établissement** (CMP-101 à CMP-109) : un référentiel a des versions ; un brouillon se modifie, une
//!   version publiée ne change plus (R-C3, gardé par la base) ; un élément retiré n'est plus proposé mais reste lisible
//!   (R-C17). Chaque item est rattaché à une composante du socle, contrôlé à la publication (R-C2).
//! - **Paramètres de l'année** (CMP-111, CMP-112) : mode (notes, positionnements, les deux), échelle et méthode de synthèse,
//!   par niveau ; figés au premier arrêt des notes (R-C4, `fige_le`, posé au lot C3). En 3ᵉ, les notes restent obligatoires
//!   (arrêté du 10/04/2025, R-C04) : le mode « positionnements seuls » y est refusé.
//!
//! Droits : `competences.lire` (consulter), `competences.referentiels_gerer` (créer, éditer, publier, retirer),
//! `competences.parametrer` (paramètres), tous à l'échelle de l'établissement. Rien ici ne touche un élève : aucune donnée
//! personnelle, aucune publication aux familles.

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
    pub const REFERENTIEL_CREE: &str = "competences.referentiel_cree";
    pub const REFERENTIEL_PUBLIE: &str = "competences.referentiel_publie";
    pub const ELEMENT_RETIRE: &str = "competences.element_retire";
    pub const PARAMETRES_MODIFIES: &str = "competences.parametres_modifies";
}

pub(crate) const MODES: [&str; 3] = ["notes", "positionnements", "les_deux"];
pub(crate) const ECHELLES: [&str; 2] = ["maitrise", "atteinte"];
pub(crate) const METHODES: [&str; 2] = ["plus_recent", "meilleur"];
pub(crate) const NATURES: [&str; 3] = ["bloc", "competence", "item"];
pub(crate) const CODE_MAX: usize = 40;
pub(crate) const LIBELLE_REFERENTIEL_MAX: usize = 160;
pub(crate) const LIBELLE_ELEMENT_MAX: usize = 300;
const NIVEAUX_MAX: usize = 20;
const ELEMENTS_MAX: i64 = 2000;

pub(crate) fn code_valide(c: &str) -> bool {
    !c.is_empty()
        && c.len() <= CODE_MAX
        && c.chars()
            .all(|x| x.is_ascii_alphanumeric() || matches!(x, '.' | '_' | '-'))
}

// ───────────────────────────── Vues ─────────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct ComposanteVue {
    pub code: String,
    pub domaine: i16,
    pub libelle_officiel: String,
    pub ordre: i16,
}

#[derive(Debug, Clone, Serialize)]
pub struct NiveauEchelleVue {
    pub rang: i16,
    pub code: String,
    pub libelle: String,
    pub equivalent_maitrise: Option<i16>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EchelleVue {
    pub code: String,
    pub libelle: String,
    pub modifiable: bool,
    pub niveaux: Vec<NiveauEchelleVue>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AttestationTypeVue {
    pub code: String,
    pub libelle: String,
    pub niveau_habituel: String,
    pub source_texte: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReferentielNational {
    pub composantes: Vec<ComposanteVue>,
    pub echelles: Vec<EchelleVue>,
    pub attestations: Vec<AttestationTypeVue>,
}

#[derive(Debug, Clone, Serialize)]
pub struct VersionVue {
    pub id: Uuid,
    pub numero: i32,
    pub etat: String,
    pub valable_du: Option<NaiveDate>,
    pub valable_au: Option<NaiveDate>,
    pub publie_le: Option<DateTime<Utc>>,
    pub nb_elements: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReferentielVue {
    pub id: Uuid,
    pub origine: String,
    pub code: String,
    pub libelle: String,
    pub matiere_id: Option<Uuid>,
    pub diplome_code: Option<String>,
    pub versions: Vec<VersionVue>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ElementVue {
    pub id: Uuid,
    pub parent_id: Option<Uuid>,
    pub nature: String,
    pub code: String,
    pub libelle_officiel: String,
    pub libelle_famille: Option<String>,
    pub composante: Option<String>,
    pub adapte: bool,
    pub ordre: i32,
    pub retire_le: Option<DateTime<Utc>>,
    pub niveaux: Vec<Uuid>,
}

#[derive(Debug, Clone, Serialize)]
pub struct VersionDetail {
    pub referentiel_id: Uuid,
    pub version: VersionVue,
    pub elements: Vec<ElementVue>,
    /// L'acteur peut créer des éléments adaptés (C7b) : gestion des référentiels ou coordonnateur d'un dispositif.
    pub peut_adapter: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ParametreVue {
    pub annee_id: Uuid,
    pub niveau_id: Uuid,
    pub mode: String,
    pub echelle_code: String,
    pub methode_synthese: String,
    pub seuil_elements: i16,
    pub ouverture_bilan_jours: i16,
    pub fige: bool,
    pub version: i32,
}

// ───────────────────────────── Commandes ─────────────────────────────

#[derive(Debug, Clone, Deserialize)]
pub struct CreerReferentiel {
    pub code: String,
    pub libelle: String,
    pub matiere_id: Option<Uuid>,
    /// Présent pour un référentiel de diplôme (lycée professionnel).
    pub diplome_code: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AjouterElement {
    pub parent_id: Option<Uuid>,
    /// `bloc`, `competence` ou `item`.
    pub nature: String,
    pub code: String,
    pub libelle_officiel: String,
    pub libelle_famille: Option<String>,
    /// Code de la composante du socle (`fra`, `lve`, `msi`, `arc`, `d2` à `d5`) ; obligatoire pour un item d'établissement
    /// au plus tard à la publication.
    pub composante: Option<String>,
    pub ordre: Option<i32>,
    #[serde(default)]
    pub niveaux: Vec<Uuid>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModifierElement {
    pub libelle_officiel: String,
    pub libelle_famille: Option<String>,
    pub composante: Option<String>,
    pub ordre: Option<i32>,
    #[serde(default)]
    pub niveaux: Vec<Uuid>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReglerParametre {
    pub annee_id: Uuid,
    pub niveau_id: Uuid,
    pub mode: String,
    pub echelle_code: String,
    pub methode_synthese: String,
    pub seuil_elements: Option<i16>,
    pub ouverture_bilan_jours: Option<i16>,
}

impl PgEnt {
    pub(crate) async fn c1_exiger(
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

    // ── CMP-100 : référentiel national ──

    pub async fn competences_national_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<ReferentielNational, EntDbError> {
        self.c1_exiger(etab, acteur, role, Action::CompetencesLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let composantes = sqlx::query(
            "SELECT c.code, c.domaine, c.libelle_officiel, c.ordre
               FROM ref_cmp_composante c JOIN ref_cmp_version v ON v.id = c.version_id
              WHERE v.code = 'socle_commun' ORDER BY c.ordre",
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .iter()
        .map(|r| ComposanteVue {
            code: r.get("code"),
            domaine: r.get("domaine"),
            libelle_officiel: r.get("libelle_officiel"),
            ordre: r.get("ordre"),
        })
        .collect();
        let mut echelles: Vec<EchelleVue> = Vec::new();
        for e in
            sqlx::query("SELECT id, code, libelle, modifiable FROM ref_cmp_echelle ORDER BY code")
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?
        {
            let id: Uuid = e.get("id");
            let niveaux = sqlx::query("SELECT rang, code, libelle, equivalent_maitrise FROM ref_cmp_echelle_niveau WHERE echelle_id = $1 ORDER BY rang")
                .bind(id)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?
                .iter()
                .map(|n| NiveauEchelleVue { rang: n.get("rang"), code: n.get("code"), libelle: n.get("libelle"), equivalent_maitrise: n.get("equivalent_maitrise") })
                .collect();
            echelles.push(EchelleVue {
                code: e.get("code"),
                libelle: e.get("libelle"),
                modifiable: e.get("modifiable"),
                niveaux,
            });
        }
        let attestations = sqlx::query("SELECT code, libelle, niveau_habituel, source_texte FROM ref_cmp_attestation_type ORDER BY code")
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?
            .iter()
            .map(|a| AttestationTypeVue { code: a.get("code"), libelle: a.get("libelle"), niveau_habituel: a.get("niveau_habituel"), source_texte: a.get("source_texte") })
            .collect();
        Ok(ReferentielNational {
            composantes,
            echelles,
            attestations,
        })
    }

    // ── CMP-101 : créer un référentiel (brouillon) ──

    pub async fn competences_referentiel_creer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: CreerReferentiel,
    ) -> Result<ReferentielVue, EntDbError> {
        self.c1_exiger(etab, acteur, role, Action::CompetencesReferentielsGerer)
            .await?;
        let code = cmd.code.trim().to_string();
        let libelle = cmd.libelle.trim().to_string();
        if !code_valide(&code) || !texte_ligne(&libelle, 1, LIBELLE_REFERENTIEL_MAX) {
            return Err(refus(
                RefusMetier::Invalide,
                "code ou libellé de référentiel invalide",
            ));
        }
        let diplome = cmd
            .diplome_code
            .as_deref()
            .map(str::trim)
            .filter(|d| !d.is_empty());
        if diplome.is_some_and(|d| !texte_ligne(d, 1, CODE_MAX)) {
            return Err(refus(RefusMetier::Invalide, "code de diplôme invalide"));
        }
        let (id, version_id) = (Uuid::new_v4(), Uuid::new_v4());
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let existe: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM cmp_referentiel WHERE etablissement_id = $1 AND code = $2",
        )
        .bind(etab)
        .bind(&code)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if existe.is_some() {
            return Err(refus(
                RefusMetier::Conflit,
                "un référentiel porte déjà ce code",
            ));
        }
        if let Some(m) = cmd.matiere_id {
            let ok: Option<(Uuid,)> = sqlx::query_as(
                "SELECT id FROM ent_matiere WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(m)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            if ok.is_none() {
                return Err(introuvable());
            }
        }
        sqlx::query(
            "INSERT INTO cmp_referentiel (id, etablissement_id, origine, code, libelle, matiere_id, diplome_code, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(id)
        .bind(etab)
        .bind(if diplome.is_some() { "diplome" } else { "etablissement" })
        .bind(&code)
        .bind(&libelle)
        .bind(cmd.matiere_id)
        .bind(diplome)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query("INSERT INTO cmp_referentiel_version (id, etablissement_id, referentiel_id, numero, cree_par) VALUES ($1, $2, $3, 1, $4)")
            .bind(version_id)
            .bind(etab)
            .bind(id)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        c1_journal(&mut tx, etab, id, Some(version_id), None, "cree", acteur).await?;
        c1_evenement(&mut tx, etab, types::REFERENTIEL_CREE, id, acteur).await?;
        tx.commit().await.map_err(db)?;
        self.competences_referentiel_for_actor(etab, acteur, role, id)
            .await
    }

    // ── Lectures ──

    pub async fn competences_referentiels_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<ReferentielVue>, EntDbError> {
        self.c1_exiger(etab, acteur, role, Action::CompetencesLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ids: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM cmp_referentiel WHERE etablissement_id = $1 ORDER BY libelle, id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for (id,) in ids {
            out.push(c1_referentiel(&mut tx, etab, id).await?);
        }
        Ok(out)
    }

    pub async fn competences_referentiel_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<ReferentielVue, EntDbError> {
        self.c1_exiger(etab, acteur, role, Action::CompetencesLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        c1_referentiel(&mut tx, etab, id).await
    }

    pub async fn competences_version_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        version_id: Uuid,
    ) -> Result<VersionDetail, EntDbError> {
        self.c1_exiger(etab, acteur, role, Action::CompetencesLire)
            .await?;
        let gestion = self
            .a_action_etablissement(etab, acteur, role, Action::CompetencesReferentielsGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut detail = c1_version_detail(&mut tx, etab, version_id).await?;
        detail.peut_adapter = gestion
            || (ent_auth::Role::parse(role).is_some_and(|r| r.is_staff())
                && crate::competences_c7b::est_coordonnateur_dispositif(&mut tx, etab, acteur)
                    .await?);
        Ok(detail)
    }

    // ── CMP-102 : éléments d'un brouillon ──

    pub async fn competences_element_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        version_id: Uuid,
        cmd: AjouterElement,
    ) -> Result<ElementVue, EntDbError> {
        self.c1_exiger(etab, acteur, role, Action::CompetencesReferentielsGerer)
            .await?;
        if !NATURES.contains(&cmd.nature.as_str()) {
            return Err(refus(RefusMetier::Invalide, "nature d'élément inconnue"));
        }
        let code = cmd.code.trim().to_string();
        let officiel = cmd.libelle_officiel.trim().to_string();
        let famille = c1_famille(&cmd.libelle_famille)?;
        if !code_valide(&code) || !texte_ligne(&officiel, 1, LIBELLE_ELEMENT_MAX) {
            return Err(refus(
                RefusMetier::Invalide,
                "code ou libellé d'élément invalide",
            ));
        }
        if cmd.niveaux.len() > NIVEAUX_MAX {
            return Err(refus(RefusMetier::Invalide, "trop de niveaux"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        c1_exiger_brouillon(&mut tx, etab, version_id).await?;
        let (n,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM cmp_element WHERE etablissement_id = $1 AND version_id = $2",
        )
        .bind(etab)
        .bind(version_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if n >= ELEMENTS_MAX {
            return Err(refus(RefusMetier::Conflit, "version trop volumineuse"));
        }
        let composante = c1_composante_id(&mut tx, cmd.composante.as_deref()).await?;
        if let Some(p) = cmd.parent_id {
            let ok: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM cmp_element WHERE etablissement_id = $1 AND id = $2 AND version_id = $3")
                .bind(etab)
                .bind(p)
                .bind(version_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
            if ok.is_none() {
                return Err(introuvable());
            }
        }
        let doublon: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM cmp_element WHERE etablissement_id = $1 AND version_id = $2 AND code = $3")
            .bind(etab)
            .bind(version_id)
            .bind(&code)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        if doublon.is_some() {
            return Err(refus(
                RefusMetier::Conflit,
                "un élément porte déjà ce code dans cette version",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO cmp_element (id, etablissement_id, version_id, parent_id, nature, code, libelle_officiel, libelle_famille, composante_id, ordre)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(id)
        .bind(etab)
        .bind(version_id)
        .bind(cmd.parent_id)
        .bind(&cmd.nature)
        .bind(&code)
        .bind(&officiel)
        .bind(famille.as_deref())
        .bind(composante)
        .bind(cmd.ordre.unwrap_or(n as i32))
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        c1_poser_niveaux(&mut tx, etab, id, &cmd.niveaux).await?;
        let v = c1_element(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn competences_element_modifier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        element_id: Uuid,
        cmd: ModifierElement,
    ) -> Result<ElementVue, EntDbError> {
        self.c1_exiger(etab, acteur, role, Action::CompetencesReferentielsGerer)
            .await?;
        let officiel = cmd.libelle_officiel.trim().to_string();
        let famille = c1_famille(&cmd.libelle_famille)?;
        if !texte_ligne(&officiel, 1, LIBELLE_ELEMENT_MAX) || cmd.niveaux.len() > NIVEAUX_MAX {
            return Err(refus(RefusMetier::Invalide, "libellé ou niveaux invalides"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let version = c1_version_de_element(&mut tx, etab, element_id).await?;
        c1_exiger_brouillon(&mut tx, etab, version).await?;
        let composante = c1_composante_id(&mut tx, cmd.composante.as_deref()).await?;
        sqlx::query(
            "UPDATE cmp_element SET libelle_officiel = $3, libelle_famille = $4, composante_id = $5,
                    ordre = COALESCE($6, ordre), modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(element_id)
        .bind(&officiel)
        .bind(famille.as_deref())
        .bind(composante)
        .bind(cmd.ordre)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "DELETE FROM cmp_element_niveau WHERE etablissement_id = $1 AND element_id = $2",
        )
        .bind(etab)
        .bind(element_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        c1_poser_niveaux(&mut tx, etab, element_id, &cmd.niveaux).await?;
        let v = c1_element(&mut tx, etab, element_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Supprime un élément **d'un brouillon** (un élément publié ne s'efface jamais : il se retire). Refusé s'il a des enfants.
    pub async fn competences_element_supprimer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        element_id: Uuid,
    ) -> Result<(), EntDbError> {
        self.c1_exiger(etab, acteur, role, Action::CompetencesReferentielsGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let version = c1_version_de_element(&mut tx, etab, element_id).await?;
        c1_exiger_brouillon(&mut tx, etab, version).await?;
        let (enfants,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM cmp_element WHERE etablissement_id = $1 AND parent_id = $2",
        )
        .bind(etab)
        .bind(element_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if enfants > 0 {
            return Err(refus(
                RefusMetier::Conflit,
                "l'élément a des éléments enfants",
            ));
        }
        sqlx::query("DELETE FROM cmp_element WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(element_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ── CMP-103 : publier ; CMP-107 : nouvelle version ──

    /// Publie le brouillon : la version devient la version en vigueur à la date de l'établissement ; la précédente est
    /// retirée la veille (une seule version publiée à la fois). Une version publiée ne change plus (R-C3).
    pub async fn competences_version_publier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        version_id: Uuid,
    ) -> Result<VersionDetail, EntDbError> {
        self.c1_exiger(etab, acteur, role, Action::CompetencesReferentielsGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (referentiel_id, etat) = c1_version_ligne(&mut tx, etab, version_id).await?;
        if etat != "brouillon" {
            return Err(refus(RefusMetier::Conflit, "seul un brouillon se publie"));
        }
        let jour = crate::sante_s2c::jour_etab(&mut tx, etab).await?;
        // La version en vigueur est retirée la veille de la nouvelle (le jour même au plus tôt : une version publiée aujourd'hui puis
        // remplacée aujourd'hui n'a pas une validité négative) ; son contenu ne change pas.
        sqlx::query(
            "UPDATE cmp_referentiel_version SET etat = 'retiree', valable_au = GREATEST(valable_du, $3::date - 1), retire_le = now(), retire_par = $4
              WHERE etablissement_id = $1 AND referentiel_id = $2 AND etat = 'publiee'",
        )
        .bind(etab)
        .bind(referentiel_id)
        .bind(jour)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let publie = sqlx::query(
            "UPDATE cmp_referentiel_version SET etat = 'publiee', valable_du = $3, publie_le = now(), publie_par = $4
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(version_id)
        .bind(jour)
        .bind(acteur)
        .execute(&mut *tx)
        .await;
        match publie {
            Ok(_) => {}
            Err(sqlx::Error::Database(e)) if e.code().as_deref() == Some("23514") => {
                // Version vide ou item sans composante : message de la garde de la base.
                return Err(refus(RefusMetier::Conflit, "publication refusée : une version non vide, dont chaque item est rattaché à une composante du socle"));
            }
            Err(e) => return Err(db(e)),
        }
        c1_journal(
            &mut tx,
            etab,
            referentiel_id,
            Some(version_id),
            None,
            "publie",
            acteur,
        )
        .await?;
        c1_evenement(
            &mut tx,
            etab,
            types::REFERENTIEL_PUBLIE,
            referentiel_id,
            acteur,
        )
        .await?;
        let v = c1_version_detail(&mut tx, etab, version_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Ouvre un nouveau brouillon à partir de la version en vigueur (CMP-107) : les éléments retirés restent retirés (non
    /// repris), la structure et les niveaux sont copiés. Un seul brouillon à la fois.
    pub async fn competences_brouillon_ouvrir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        referentiel_id: Uuid,
    ) -> Result<VersionDetail, EntDbError> {
        self.c1_exiger(etab, acteur, role, Action::CompetencesReferentielsGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ok: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM cmp_referentiel WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(referentiel_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if ok.is_none() {
            return Err(introuvable());
        }
        let brouillon: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM cmp_referentiel_version WHERE etablissement_id = $1 AND referentiel_id = $2 AND etat = 'brouillon'")
            .bind(etab)
            .bind(referentiel_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        if brouillon.is_some() {
            return Err(refus(RefusMetier::Conflit, "un brouillon est déjà ouvert"));
        }
        // Source : la version en vigueur, à défaut la plus récente.
        let source: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM cmp_referentiel_version WHERE etablissement_id = $1 AND referentiel_id = $2
              ORDER BY (etat = 'publiee') DESC, numero DESC LIMIT 1",
        )
        .bind(etab)
        .bind(referentiel_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (source_id,): (Uuid,) = source.ok_or_else(introuvable)?;
        let (maxn,): (i32,) = sqlx::query_as("SELECT COALESCE(max(numero), 0) FROM cmp_referentiel_version WHERE etablissement_id = $1 AND referentiel_id = $2")
            .bind(etab)
            .bind(referentiel_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let nouvelle = Uuid::new_v4();
        sqlx::query("INSERT INTO cmp_referentiel_version (id, etablissement_id, referentiel_id, numero, cree_par) VALUES ($1, $2, $3, $4, $5)")
            .bind(nouvelle)
            .bind(etab)
            .bind(referentiel_id)
            .bind(maxn + 1)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        // Copie dans l'ordre de profondeur : un parent est copié avant ses enfants (identifiants neufs, table de passage).
        let lignes = sqlx::query(
            "SELECT id, parent_id, nature, code, libelle_officiel, libelle_famille, composante_id, adapte, ordre
               FROM cmp_element WHERE etablissement_id = $1 AND version_id = $2 AND retire_le IS NULL ORDER BY ordre, code",
        )
        .bind(etab)
        .bind(source_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut passage: std::collections::HashMap<Uuid, Uuid> = std::collections::HashMap::new();
        let mut restantes: Vec<&sqlx::postgres::PgRow> = lignes.iter().collect();
        while !restantes.is_empty() {
            let avant = restantes.len();
            let mut suite = Vec::new();
            for l in restantes {
                let ancien: Uuid = l.get("id");
                let parent: Option<Uuid> = l.get("parent_id");
                // Parent retiré ou absent de la copie : l'enfant remonte à la racine plutôt que de disparaître.
                let parent_pret = match parent {
                    None => Some(None),
                    Some(p) => match passage.get(&p) {
                        Some(n) => Some(Some(*n)),
                        None if !lignes.iter().any(|x| x.get::<Uuid, _>("id") == p) => Some(None),
                        None => None,
                    },
                };
                let Some(parent_neuf) = parent_pret else {
                    suite.push(l);
                    continue;
                };
                let neuf = Uuid::new_v4();
                sqlx::query(
                    "INSERT INTO cmp_element (id, etablissement_id, version_id, parent_id, nature, code, libelle_officiel, libelle_famille, composante_id, adapte, ordre)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
                )
                .bind(neuf)
                .bind(etab)
                .bind(nouvelle)
                .bind(parent_neuf)
                .bind(l.get::<String, _>("nature"))
                .bind(l.get::<String, _>("code"))
                .bind(l.get::<String, _>("libelle_officiel"))
                .bind(l.get::<Option<String>, _>("libelle_famille"))
                .bind(l.get::<Option<Uuid>, _>("composante_id"))
                .bind(l.get::<bool, _>("adapte"))
                .bind(l.get::<i32, _>("ordre"))
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                sqlx::query(
                    "INSERT INTO cmp_element_niveau (etablissement_id, element_id, niveau_id)
                     SELECT etablissement_id, $3, niveau_id FROM cmp_element_niveau WHERE etablissement_id = $1 AND element_id = $2",
                )
                .bind(etab)
                .bind(ancien)
                .bind(neuf)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                // L'échelle propre d'un élément (CECRL, LSL, acquis : lot C7a) suit l'élément dans la nouvelle version.
                sqlx::query(
                    "INSERT INTO cmp_element_echelle (etablissement_id, element_id, echelle_code, defini_par)
                     SELECT etablissement_id, $3, echelle_code, defini_par FROM cmp_element_echelle WHERE etablissement_id = $1 AND element_id = $2",
                )
                .bind(etab)
                .bind(ancien)
                .bind(neuf)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                passage.insert(ancien, neuf);
            }
            restantes = suite;
            if restantes.len() == avant {
                return Err(refus(
                    RefusMetier::Conflit,
                    "hiérarchie du référentiel incohérente",
                ));
            }
        }
        // Le rattachement d'un élément adapté (lot C7b) à son élément ordinaire suit les deux éléments copiés.
        for (ancien, neuf) in &passage {
            let ordinaire: Option<Uuid> = sqlx::query_scalar("SELECT ordinaire_element_id FROM cmp_element_adapte_de WHERE etablissement_id = $1 AND element_id = $2")
                .bind(etab)
                .bind(ancien)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
            if let Some(nouveau_ordinaire) = ordinaire.and_then(|o| passage.get(&o)) {
                sqlx::query("INSERT INTO cmp_element_adapte_de (etablissement_id, element_id, ordinaire_element_id, cree_par) VALUES ($1, $2, $3, $4)")
                    .bind(etab)
                    .bind(neuf)
                    .bind(nouveau_ordinaire)
                    .bind(acteur)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
            }
        }
        c1_journal(
            &mut tx,
            etab,
            referentiel_id,
            Some(nouvelle),
            None,
            "brouillon_ouvert",
            acteur,
        )
        .await?;
        let v = c1_version_detail(&mut tx, etab, nouvelle).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ── CMP-109 : retirer un élément publié ──

    pub async fn competences_element_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        element_id: Uuid,
    ) -> Result<ElementVue, EntDbError> {
        self.c1_exiger(etab, acteur, role, Action::CompetencesReferentielsGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let version = c1_version_de_element(&mut tx, etab, element_id).await?;
        let (referentiel_id, etat) = c1_version_ligne(&mut tx, etab, version).await?;
        if etat != "publiee" {
            return Err(refus(
                RefusMetier::Conflit,
                "on retire un élément d'une version publiée ; dans un brouillon, il se supprime",
            ));
        }
        let fait = sqlx::query("UPDATE cmp_element SET retire_le = now(), retire_par = $3 WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL")
            .bind(etab)
            .bind(element_id)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if fait.rows_affected() == 0 {
            return Err(refus(RefusMetier::Conflit, "élément déjà retiré"));
        }
        c1_journal(
            &mut tx,
            etab,
            referentiel_id,
            Some(version),
            Some(element_id),
            "element_retire",
            acteur,
        )
        .await?;
        c1_evenement(&mut tx, etab, types::ELEMENT_RETIRE, element_id, acteur).await?;
        let v = c1_element(&mut tx, etab, element_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ── CMP-111 et CMP-112 : paramètres de l'année ──

    pub async fn competences_parametres_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee_id: Uuid,
    ) -> Result<Vec<ParametreVue>, EntDbError> {
        self.c1_exiger(etab, acteur, role, Action::CompetencesLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(
            "SELECT annee_id, niveau_id, mode, echelle_code, methode_synthese, seuil_elements, ouverture_bilan_jours, fige_le, version
               FROM cmp_parametre_annee WHERE etablissement_id = $1 AND annee_id = $2 ORDER BY niveau_id",
        )
        .bind(etab)
        .bind(annee_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(rows.iter().map(c1_parametre).collect())
    }

    pub async fn competences_parametre_regler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: ReglerParametre,
    ) -> Result<ParametreVue, EntDbError> {
        self.c1_exiger(etab, acteur, role, Action::CompetencesParametrer)
            .await?;
        if !MODES.contains(&cmd.mode.as_str())
            || !ECHELLES.contains(&cmd.echelle_code.as_str())
            || !METHODES.contains(&cmd.methode_synthese.as_str())
        {
            return Err(refus(
                RefusMetier::Invalide,
                "mode, échelle ou méthode inconnus",
            ));
        }
        let seuil = cmd.seuil_elements.unwrap_or(2);
        let ouverture = cmd.ouverture_bilan_jours.unwrap_or(30);
        if !(1..=10).contains(&seuil) || !(0..=120).contains(&ouverture) {
            return Err(refus(RefusMetier::Invalide, "seuil ou délai hors bornes"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let niveau: Option<(String,)> =
            sqlx::query_as("SELECT code FROM ent_niveau WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(cmd.niveau_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        let (code_niveau,) = niveau.ok_or_else(introuvable)?;
        let annee: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(cmd.annee_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if annee.is_none() {
            return Err(introuvable());
        }
        // 3ᵉ : la note est obligatoire (arrêté du 10/04/2025, R-C04) ; le niveau se reconnaît à son code (décision D-069 :
        // code commençant par « 3 », ex. `3EME`, `3E`).
        if code_niveau.trim_start().starts_with('3') && cmd.mode == "positionnements" {
            return Err(refus(RefusMetier::Invalide, "en 3e, les notes sont obligatoires : le mode « positionnements seuls » n'existe pas"));
        }
        let existant = sqlx::query(
            "SELECT id, version, fige_le FROM cmp_parametre_annee WHERE etablissement_id = $1 AND annee_id = $2 AND niveau_id = $3 FOR UPDATE",
        )
        .bind(etab)
        .bind(cmd.annee_id)
        .bind(cmd.niveau_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (id, version) = match existant {
            Some(r) => {
                if r.get::<Option<DateTime<Utc>>, _>("fige_le").is_some() {
                    return Err(refus(
                        RefusMetier::Conflit,
                        "paramètres figés pour l'année (premier arrêt des notes, R-C4)",
                    ));
                }
                let (id, v): (Uuid, i32) = (r.get("id"), r.get::<i32, _>("version") + 1);
                sqlx::query(
                    "UPDATE cmp_parametre_annee SET mode = $3, echelle_code = $4, methode_synthese = $5, seuil_elements = $6,
                            ouverture_bilan_jours = $7, version = $8, modifie_par = $9, modifie_le = now()
                      WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(etab)
                .bind(id)
                .bind(&cmd.mode)
                .bind(&cmd.echelle_code)
                .bind(&cmd.methode_synthese)
                .bind(seuil)
                .bind(ouverture)
                .bind(v)
                .bind(acteur)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                (id, v)
            }
            None => {
                let id = Uuid::new_v4();
                sqlx::query(
                    "INSERT INTO cmp_parametre_annee (id, etablissement_id, annee_id, niveau_id, mode, echelle_code, methode_synthese,
                            seuil_elements, ouverture_bilan_jours, modifie_par)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
                )
                .bind(id)
                .bind(etab)
                .bind(cmd.annee_id)
                .bind(cmd.niveau_id)
                .bind(&cmd.mode)
                .bind(&cmd.echelle_code)
                .bind(&cmd.methode_synthese)
                .bind(seuil)
                .bind(ouverture)
                .bind(acteur)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                (id, 1)
            }
        };
        sqlx::query(
            "INSERT INTO cmp_parametre_annee_journal (id, etablissement_id, parametre_id, version, mode, echelle_code, methode_synthese,
                    seuil_elements, ouverture_bilan_jours, auteur_user_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(version)
        .bind(&cmd.mode)
        .bind(&cmd.echelle_code)
        .bind(&cmd.methode_synthese)
        .bind(seuil)
        .bind(ouverture)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        c1_evenement(&mut tx, etab, types::PARAMETRES_MODIFIES, id, acteur).await?;
        let r = sqlx::query(
            "SELECT annee_id, niveau_id, mode, echelle_code, methode_synthese, seuil_elements, ouverture_bilan_jours, fige_le, version
               FROM cmp_parametre_annee WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let vue = c1_parametre(&r);
        tx.commit().await.map_err(db)?;
        Ok(vue)
    }
}

// ───────────────────────────── Aides ─────────────────────────────

fn c1_parametre(r: &sqlx::postgres::PgRow) -> ParametreVue {
    ParametreVue {
        annee_id: r.get("annee_id"),
        niveau_id: r.get("niveau_id"),
        mode: r.get("mode"),
        echelle_code: r.get("echelle_code"),
        methode_synthese: r.get("methode_synthese"),
        seuil_elements: r.get("seuil_elements"),
        ouverture_bilan_jours: r.get("ouverture_bilan_jours"),
        fige: r.get::<Option<DateTime<Utc>>, _>("fige_le").is_some(),
        version: r.get("version"),
    }
}

pub(crate) fn c1_famille(f: &Option<String>) -> Result<Option<String>, EntDbError> {
    match f.as_deref().map(str::trim).filter(|x| !x.is_empty()) {
        None => Ok(None),
        Some(t) if texte_ligne(t, 1, LIBELLE_ELEMENT_MAX) => Ok(Some(t.to_string())),
        Some(_) => Err(refus(RefusMetier::Invalide, "libellé famille invalide")),
    }
}

async fn c1_journal(
    conn: &mut PgConnection,
    etab: Uuid,
    referentiel: Uuid,
    version: Option<Uuid>,
    element: Option<Uuid>,
    geste: &str,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO cmp_referentiel_journal (id, etablissement_id, referentiel_id, version_id, element_id, geste, auteur_user_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(referentiel)
    .bind(version)
    .bind(element)
    .bind(geste)
    .bind(acteur)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// Événement à enveloppe neutre (l'identifiant seulement) : aucun libellé ni contenu du référentiel.
async fn c1_evenement(
    conn: &mut PgConnection,
    etab: Uuid,
    type_name: &str,
    id: Uuid,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    conn.publier(MetierEventDraft {
        etablissement_id: etab,
        type_name: type_name.to_string(),
        aggregate: AggregateKind::Competence,
        aggregate_id: id,
        eleve_id: None,
        payload: serde_json::json!({ "id": id }),
        actor_user_id: Some(acteur.to_string()),
    })
    .await?;
    Ok(())
}

async fn c1_version_ligne(
    conn: &mut PgConnection,
    etab: Uuid,
    version_id: Uuid,
) -> Result<(Uuid, String), EntDbError> {
    sqlx::query_as("SELECT referentiel_id, etat FROM cmp_referentiel_version WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
        .bind(etab)
        .bind(version_id)
        .fetch_optional(conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
}

pub(crate) async fn c1_exiger_brouillon(
    conn: &mut PgConnection,
    etab: Uuid,
    version_id: Uuid,
) -> Result<(), EntDbError> {
    let (_, etat) = c1_version_ligne(conn, etab, version_id).await?;
    if etat == "brouillon" {
        Ok(())
    } else {
        Err(refus(
            RefusMetier::Conflit,
            "cette version est publiée et ne change plus (R-C3) : ouvrez un brouillon",
        ))
    }
}

pub(crate) async fn c1_version_de_element(
    conn: &mut PgConnection,
    etab: Uuid,
    element_id: Uuid,
) -> Result<Uuid, EntDbError> {
    let r: Option<(Uuid,)> = sqlx::query_as(
        "SELECT version_id FROM cmp_element WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(element_id)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    r.map(|(v,)| v).ok_or_else(introuvable)
}

async fn c1_composante_id(
    conn: &mut PgConnection,
    code: Option<&str>,
) -> Result<Option<Uuid>, EntDbError> {
    let Some(code) = code.map(str::trim).filter(|c| !c.is_empty()) else {
        return Ok(None);
    };
    let r: Option<(Uuid,)> = sqlx::query_as(
        "SELECT c.id FROM ref_cmp_composante c JOIN ref_cmp_version v ON v.id = c.version_id WHERE v.code = 'socle_commun' AND c.code = $1",
    )
    .bind(code)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    r.map(|(i,)| Some(i))
        .ok_or_else(|| refus(RefusMetier::Invalide, "composante du socle inconnue"))
}

async fn c1_poser_niveaux(
    conn: &mut PgConnection,
    etab: Uuid,
    element: Uuid,
    niveaux: &[Uuid],
) -> Result<(), EntDbError> {
    let mut vus = std::collections::HashSet::new();
    for n in niveaux {
        if !vus.insert(*n) {
            continue;
        }
        let ok: Option<(Uuid,)> =
            sqlx::query_as("SELECT id FROM ent_niveau WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(n)
                .fetch_optional(&mut *conn)
                .await
                .map_err(db)?;
        if ok.is_none() {
            return Err(introuvable());
        }
        sqlx::query("INSERT INTO cmp_element_niveau (etablissement_id, element_id, niveau_id) VALUES ($1, $2, $3)")
            .bind(etab)
            .bind(element)
            .bind(n)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
    }
    Ok(())
}

pub(crate) async fn c1_element(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<ElementVue, EntDbError> {
    let r = sqlx::query(
        "SELECT e.id, e.parent_id, e.nature, e.code, e.libelle_officiel, e.libelle_famille, c.code AS composante, e.adapte, e.ordre, e.retire_le
           FROM cmp_element e LEFT JOIN ref_cmp_composante c ON c.id = e.composante_id
          WHERE e.etablissement_id = $1 AND e.id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    let niveaux: Vec<(Uuid,)> = sqlx::query_as("SELECT niveau_id FROM cmp_element_niveau WHERE etablissement_id = $1 AND element_id = $2 ORDER BY niveau_id")
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
    Ok(ElementVue {
        id: r.get("id"),
        parent_id: r.get("parent_id"),
        nature: r.get("nature"),
        code: r.get("code"),
        libelle_officiel: r.get("libelle_officiel"),
        libelle_famille: r.get("libelle_famille"),
        composante: r.get("composante"),
        adapte: r.get("adapte"),
        ordre: r.get("ordre"),
        retire_le: r.get("retire_le"),
        niveaux: niveaux.into_iter().map(|(n,)| n).collect(),
    })
}

async fn c1_version_vue(
    conn: &mut PgConnection,
    etab: Uuid,
    version_id: Uuid,
) -> Result<(Uuid, VersionVue), EntDbError> {
    let r = sqlx::query(
        "SELECT v.referentiel_id, v.id, v.numero, v.etat, v.valable_du, v.valable_au, v.publie_le,
                (SELECT count(*) FROM cmp_element e WHERE e.etablissement_id = v.etablissement_id AND e.version_id = v.id) AS nb
           FROM cmp_referentiel_version v WHERE v.etablissement_id = $1 AND v.id = $2",
    )
    .bind(etab)
    .bind(version_id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    Ok((
        r.get("referentiel_id"),
        VersionVue {
            id: r.get("id"),
            numero: r.get("numero"),
            etat: r.get("etat"),
            valable_du: r.get("valable_du"),
            valable_au: r.get("valable_au"),
            publie_le: r.get("publie_le"),
            nb_elements: r.get("nb"),
        },
    ))
}

async fn c1_version_detail(
    conn: &mut PgConnection,
    etab: Uuid,
    version_id: Uuid,
) -> Result<VersionDetail, EntDbError> {
    let (referentiel_id, version) = c1_version_vue(&mut *conn, etab, version_id).await?;
    let ids: Vec<(Uuid,)> = sqlx::query_as("SELECT id FROM cmp_element WHERE etablissement_id = $1 AND version_id = $2 ORDER BY ordre, code")
        .bind(etab)
        .bind(version_id)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
    let mut elements = Vec::with_capacity(ids.len());
    for (id,) in ids {
        elements.push(c1_element(&mut *conn, etab, id).await?);
    }
    Ok(VersionDetail {
        referentiel_id,
        version,
        elements,
        peut_adapter: false,
    })
}

async fn c1_referentiel(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<ReferentielVue, EntDbError> {
    let r = sqlx::query("SELECT id, origine, code, libelle, matiere_id, diplome_code FROM cmp_referentiel WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
    let ids: Vec<(Uuid,)> = sqlx::query_as("SELECT id FROM cmp_referentiel_version WHERE etablissement_id = $1 AND referentiel_id = $2 ORDER BY numero DESC")
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
    let mut versions = Vec::new();
    for (v,) in ids {
        versions.push(c1_version_vue(&mut *conn, etab, v).await?.1);
    }
    Ok(ReferentielVue {
        id: r.get("id"),
        origine: r.get("origine"),
        code: r.get("code"),
        libelle: r.get("libelle"),
        matiere_id: r.get("matiere_id"),
        diplome_code: r.get("diplome_code"),
        versions,
    })
}
