//! Socle 45 (CDI et ressources documentaires), lots BIB0–BIB1 : paramètres, localisations, catalogue (notices,
//! autorités, sujets, séries) et exemplaires (`docs/socles/45_CDI.md` §8, §9, §19.1–19.3, §25).
//!
//! * droits : `cdi.lire` (consulter), `cdi.parametrer`, `cdi.cataloguer`, `cdi.exemplaires` ; aucun contrôle de rôle
//!   en dur, l'autorité est `a_action_etablissement` ;
//! * CCD-16 : un ISBN ne décrit qu'une notice active ; le doublon par titre normalisé + premier auteur est refusé tant
//!   que l'appelant ne l'a pas confirmé (`confirmer_doublon`) ;
//! * verrou optimiste (`version`) sur les notices et les exemplaires ;
//! * R-CDI9 : le statut `en_pret` / `reserve` n'est jamais posé à la main ; le retrait d'un exemplaire passe par
//!   `cdi_exemplaire_retirer` (motif, devenir), jamais par un statut libre ;
//! * une notice ne se supprime pas : elle se retire, et seulement sans exemplaire en inventaire ;
//! * codes-barres : compteur par établissement (jamais réutilisé) ou code saisi sans le préfixe `CDI` ;
//! * chaque changement d'un exemplaire écrit un fait en ajout seul (avant, après, acteur).
//!
//! Hors de ce lot (BIB2 et suivants) : prêts, retours, réservations, relances, import/export, événements de l'outbox.

use chrono::{DateTime, NaiveDate, Utc};
use domain_eleve::{
    code_barres_depuis_numero, code_barres_saisi_admis, isbn13_depuis, issn_depuis,
    normaliser_texte, normaliser_titre, refus_transition_statut, Adaptation, DevenirRetrait,
    DomaineExemplaire, EtatExemplaire, ModeAcquisition, NatureNotice, NiveauLecture, RoleAuteur,
    StatutExemplaire,
};
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus, texte_ligne};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

/// Nombre maximal d'exemplaires créés d'un coup.
pub const EXEMPLAIRES_PAR_LOT_MAX: i32 = 200;
/// Taille maximale d'une page de résultats.
pub const PAGE_MAX: i64 = 100;

// ---------------------------------------------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct ParametresCdi {
    pub actif: bool,
    pub catalogue_public: bool,
    pub delai_deliement_jours: i32,
    pub mode: String,
    pub version: i32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReglerParametresCdi {
    pub actif: bool,
    pub catalogue_public: bool,
    pub delai_deliement_jours: i32,
    /// `sigb` ou `passerelle`.
    pub mode: String,
    /// Version lue ; absente à la première écriture.
    pub version: Option<i32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LocalisationVue {
    pub id: Uuid,
    pub libelle: String,
    pub site_id: Option<Uuid>,
    pub salle_id: Option<Uuid>,
    pub actif: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PoserLocalisationCdi {
    /// Absent : création.
    pub id: Option<Uuid>,
    pub libelle: String,
    pub site_id: Option<Uuid>,
    pub salle_id: Option<Uuid>,
    pub actif: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct AutoriteVue {
    pub id: Uuid,
    pub nom: String,
    pub prenom: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreerAutorite {
    pub nom: String,
    pub prenom: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SujetVue {
    pub id: Uuid,
    pub libelle: String,
    pub parent_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SerieVue {
    pub id: Uuid,
    pub titre: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AuteurSaisi {
    pub autorite_id: Uuid,
    pub role: String,
}

/// Saisie d'une notice (création ou remplacement des champs). Les codes sont validés contre les listes fermées.
#[derive(Debug, Clone, Deserialize)]
pub struct NoticeSaisie {
    pub nature: String,
    pub titre: String,
    pub sous_titre: Option<String>,
    pub serie_id: Option<Uuid>,
    pub rang_serie: Option<i32>,
    pub editeur: Option<String>,
    pub collection: Option<String>,
    pub annee: Option<i32>,
    /// ISBN-10 ou ISBN-13, avec ou sans tirets ; ramené à l'ISBN-13.
    pub isbn: Option<String>,
    pub issn: Option<String>,
    pub langue: Option<String>,
    pub pages: Option<i32>,
    pub niveau: Option<String>,
    pub genre_code: Option<String>,
    pub resume: Option<String>,
    pub cote: Option<String>,
    pub adaptation: Option<String>,
    pub avertissement: Option<String>,
    pub lien_ressource: Option<String>,
    pub origine: Option<String>,
    pub date_parution: Option<NaiveDate>,
    #[serde(default)]
    pub auteurs: Vec<AuteurSaisi>,
    #[serde(default)]
    pub sujets: Vec<Uuid>,
    /// Le documentaliste a vu le doublon probable (même titre et même premier auteur) et crée quand même.
    #[serde(default)]
    pub confirmer_doublon: bool,
    /// Version lue, pour une modification (verrou optimiste).
    pub version: Option<i32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct NoticeVue {
    pub id: Uuid,
    pub nature: String,
    pub titre: String,
    pub sous_titre: Option<String>,
    pub serie_id: Option<Uuid>,
    pub rang_serie: Option<i32>,
    pub editeur: Option<String>,
    pub collection: Option<String>,
    pub annee: Option<i32>,
    pub isbn13: Option<String>,
    pub issn: Option<String>,
    pub langue: String,
    pub pages: Option<i32>,
    pub niveau: String,
    pub genre_code: Option<String>,
    pub resume: Option<String>,
    pub cote: Option<String>,
    pub adaptation: String,
    pub avertissement: Option<String>,
    pub lien_ressource: Option<String>,
    pub origine: String,
    pub date_parution: Option<NaiveDate>,
    pub etat: String,
    pub version: i32,
    pub auteurs: Vec<AuteurNotice>,
    pub sujets: Vec<SujetVue>,
    /// Nombre d'exemplaires en inventaire (hors retirés) et d'exemplaires disponibles.
    pub exemplaires: i64,
    pub disponibles: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuteurNotice {
    pub autorite_id: Uuid,
    pub nom: String,
    pub prenom: Option<String>,
    pub role: String,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct RechercheNotices {
    /// Texte libre : titre, auteur, ISBN, cote.
    pub q: Option<String>,
    pub nature: Option<String>,
    #[serde(default)]
    pub avec_retirees: bool,
    pub limite: Option<i64>,
    pub decalage: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreerExemplaires {
    pub notice_id: Uuid,
    /// 1 à 200 ; plusieurs exemplaires reçoivent chacun leur code issu du compteur.
    pub nombre: i32,
    pub localisation_id: Uuid,
    pub etat: Option<String>,
    pub acquisition_mode: Option<String>,
    pub acquis_le: Option<NaiveDate>,
    pub prix_centimes: Option<i64>,
    pub cote: Option<String>,
    /// Code-barres saisi (un seul exemplaire) : exemplaire d'un don ou d'un autre SIGB. Sans préfixe `CDI`.
    pub code_barres: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExemplaireVue {
    pub id: Uuid,
    pub notice_id: Option<Uuid>,
    pub titre: Option<String>,
    pub domaine: String,
    pub code_barres: String,
    pub cote: Option<String>,
    pub localisation_id: Uuid,
    pub localisation: String,
    pub etat: String,
    pub statut: String,
    pub acquisition_mode: String,
    pub acquis_le: Option<NaiveDate>,
    pub prix_centimes: Option<i64>,
    pub retire_le: Option<DateTime<Utc>>,
    pub retrait_devenir: Option<String>,
    pub version: i32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModifierExemplaire {
    pub localisation_id: Option<Uuid>,
    pub etat: Option<String>,
    pub cote: Option<String>,
    pub version: i32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ChangerStatut {
    pub statut: String,
    pub motif: Option<String>,
    pub version: i32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RetirerExemplaire {
    pub devenir: String,
    /// Motif du désherbage (obligatoire : décision humaine, document par document).
    pub motif: String,
    pub version: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct FaitExemplaire {
    pub a: DateTime<Utc>,
    pub type_: String,
    pub avant: Option<String>,
    pub apres: Option<String>,
    pub acteur_user_id: Option<Uuid>,
    pub motif: Option<String>,
}

// ---------------------------------------------------------------------------------------------------------------
// Aides
// ---------------------------------------------------------------------------------------------------------------

fn invalide(m: &'static str) -> EntDbError {
    refus(RefusMetier::Invalide, m)
}

fn conflit(m: &'static str) -> EntDbError {
    refus(RefusMetier::Conflit, m)
}

fn opt_texte(
    t: &Option<String>,
    max: usize,
    m: &'static str,
) -> Result<Option<String>, EntDbError> {
    match t.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(s) if texte_ligne(s, 1, max) => Ok(Some(s.to_string())),
        Some(_) => Err(invalide(m)),
    }
}

fn opt_bloc(t: &Option<String>, max: usize, m: &'static str) -> Result<Option<String>, EntDbError> {
    match t.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(s) if s.chars().count() <= max => Ok(Some(s.to_string())),
        Some(_) => Err(invalide(m)),
    }
}

/// Champs d'une notice validés, prêts à écrire.
pub(crate) struct NoticeValide {
    pub(crate) nature: NatureNotice,
    titre: String,
    pub(crate) titre_normalise: String,
    sous_titre: Option<String>,
    pub(crate) isbn13: Option<String>,
    issn: Option<String>,
    langue: String,
    niveau: NiveauLecture,
    adaptation: Adaptation,
    editeur: Option<String>,
    collection: Option<String>,
    genre_code: Option<String>,
    resume: Option<String>,
    cote: Option<String>,
    avertissement: Option<String>,
    lien: Option<String>,
    origine: String,
}

pub(crate) fn valider_notice(n: &NoticeSaisie) -> Result<NoticeValide, EntDbError> {
    let nature =
        NatureNotice::parse(&n.nature).ok_or_else(|| invalide("nature de notice inconnue"))?;
    if !texte_ligne(&n.titre, 1, 500) {
        return Err(invalide("titre : 1 à 500 caractères sur une ligne"));
    }
    let isbn13 = match n.isbn.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        None => None,
        Some(i) => Some(
            isbn13_depuis(i).ok_or_else(|| invalide("ISBN invalide (forme ou clé de contrôle)"))?,
        ),
    };
    let issn = match n.issn.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        None => None,
        Some(i) => Some(
            issn_depuis(i).ok_or_else(|| invalide("ISSN invalide (forme ou clé de contrôle)"))?,
        ),
    };
    if let Some(a) = n.annee {
        if !(1400..=2200).contains(&a) {
            return Err(invalide("année : entre 1400 et 2200"));
        }
    }
    if matches!(n.pages, Some(p) if !(1..=100_000).contains(&p)) {
        return Err(invalide("nombre de pages invalide"));
    }
    if matches!(n.rang_serie, Some(r) if !(0..=10_000).contains(&r))
        || (n.rang_serie.is_some() && n.serie_id.is_none())
    {
        return Err(invalide("rang de série invalide (une série est requise)"));
    }
    let niveau = match n.niveau.as_deref() {
        None => NiveauLecture::Tous,
        Some(s) => NiveauLecture::parse(s).ok_or_else(|| invalide("niveau de lecture inconnu"))?,
    };
    let adaptation = match n.adaptation.as_deref() {
        None => Adaptation::Aucune,
        Some(s) => Adaptation::parse(s).ok_or_else(|| invalide("adaptation inconnue"))?,
    };
    let origine = n.origine.clone().unwrap_or_else(|| "saisie".into());
    if !matches!(
        origine.as_str(),
        "saisie" | "import_bnf" | "import_sigb" | "ia_valide"
    ) {
        return Err(invalide("origine de notice inconnue"));
    }
    let langue = n.langue.clone().unwrap_or_else(|| "fr".into());
    if !(2..=3).contains(&langue.len()) || !langue.chars().all(|c| c.is_ascii_lowercase()) {
        return Err(invalide("langue : code ISO 639 en minuscules"));
    }
    let lien = opt_texte(&n.lien_ressource, 500, "lien : 500 caractères au plus")?;
    if matches!(&lien, Some(l) if !l.starts_with("https://")) {
        return Err(invalide(
            "le lien d'une ressource doit commencer par https://",
        ));
    }
    if n.auteurs.len() > 30 || n.sujets.len() > 30 {
        return Err(invalide("30 auteurs et 30 sujets au plus par notice"));
    }
    for a in &n.auteurs {
        RoleAuteur::parse(&a.role).ok_or_else(|| invalide("rôle d'auteur inconnu"))?;
    }
    Ok(NoticeValide {
        nature,
        titre: n.titre.trim().to_string(),
        titre_normalise: normaliser_titre(&n.titre),
        sous_titre: opt_texte(
            &n.sous_titre,
            500,
            "sous-titre : 500 caractères sur une ligne",
        )?,
        isbn13,
        issn,
        langue,
        niveau,
        adaptation,
        editeur: opt_texte(&n.editeur, 200, "éditeur : 200 caractères sur une ligne")?,
        collection: opt_texte(
            &n.collection,
            200,
            "collection : 200 caractères sur une ligne",
        )?,
        genre_code: opt_texte(&n.genre_code, 60, "genre : 60 caractères sur une ligne")?,
        resume: opt_bloc(&n.resume, 4000, "résumé : 4000 caractères au plus")?,
        cote: opt_texte(&n.cote, 60, "cote : 60 caractères sur une ligne")?,
        avertissement: opt_bloc(
            &n.avertissement,
            500,
            "avertissement : 500 caractères au plus",
        )?,
        lien,
        origine,
    })
}

pub(crate) async fn manuel_non_remis(
    c: &mut PgConnection,
    etab: Uuid,
    exemplaire: Uuid,
) -> Result<(), EntDbError> {
    let remis: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_manuel_remise WHERE etablissement_id = $1 AND exemplaire_id = $2 AND rendu_le IS NULL)")
        .bind(etab)
        .bind(exemplaire)
        .fetch_one(c)
        .await
        .map_err(db)?;
    if remis {
        return Err(conflit(
            "ce manuel est entre les mains d'un élève : enregistrez d'abord son retour",
        ));
    }
    Ok(())
}

pub(crate) async fn journaliser_exemplaire(
    c: &mut PgConnection,
    etab: Uuid,
    exemplaire: Uuid,
    type_: &str,
    avant: Option<&str>,
    apres: Option<&str>,
    acteur: Uuid,
    motif: Option<&str>,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_exemplaire_fait (id, etablissement_id, exemplaire_id, type, avant, apres, acteur_user_id, motif, a)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, clock_timestamp())",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(exemplaire)
    .bind(type_)
    .bind(avant)
    .bind(apres)
    .bind(acteur)
    .bind(motif)
    .execute(c)
    .await
    .map_err(db)?;
    Ok(())
}

const SELECT_EXEMPLAIRE: &str = "SELECT e.id, e.notice_id, n.titre, e.domaine, e.code_barres, e.cote, e.localisation_id,
        l.libelle AS localisation, e.etat, e.statut, e.acquisition_mode, e.acquis_le, e.prix_centimes, e.retire_le,
        e.retrait_devenir, e.version
   FROM ent_exemplaire e
   JOIN ent_cdi_localisation l ON l.etablissement_id = e.etablissement_id AND l.id = e.localisation_id
   LEFT JOIN ent_cdi_notice n ON n.etablissement_id = e.etablissement_id AND n.id = e.notice_id";

fn exemplaire_depuis(r: &sqlx::postgres::PgRow) -> ExemplaireVue {
    ExemplaireVue {
        id: r.get("id"),
        notice_id: r.get("notice_id"),
        titre: r.get("titre"),
        domaine: r.get("domaine"),
        code_barres: r.get("code_barres"),
        cote: r.get("cote"),
        localisation_id: r.get("localisation_id"),
        localisation: r.get("localisation"),
        etat: r.get("etat"),
        statut: r.get("statut"),
        acquisition_mode: r.get("acquisition_mode"),
        acquis_le: r.get("acquis_le"),
        prix_centimes: r.get("prix_centimes"),
        retire_le: r.get("retire_le"),
        retrait_devenir: r.get("retrait_devenir"),
        version: r.get("version"),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Service
// ---------------------------------------------------------------------------------------------------------------

impl PgEnt {
    async fn cdi_exiger(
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

    // ── CDI-100, CDI-102 : paramètres ──

    pub async fn cdi_parametres_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<ParametresCdi, EntDbError> {
        self.cdi_exiger(etab, acteur, role, Action::CdiLire).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query(
            "SELECT actif, catalogue_public, delai_deliement_jours, mode, version FROM ent_cdi_parametres WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(match r {
            Some(r) => ParametresCdi {
                actif: r.get("actif"),
                catalogue_public: r.get("catalogue_public"),
                delai_deliement_jours: r.get("delai_deliement_jours"),
                mode: r.get("mode"),
                version: r.get("version"),
            },
            // Jamais réglé : module inactif, valeurs par défaut de la conception (R-CDI2 : 30 jours).
            None => ParametresCdi {
                actif: false,
                catalogue_public: false,
                delai_deliement_jours: 30,
                mode: "sigb".into(),
                version: 0,
            },
        })
    }

    pub async fn cdi_parametres_regler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        p: ReglerParametresCdi,
    ) -> Result<ParametresCdi, EntDbError> {
        self.cdi_exiger(etab, acteur, role, Action::CdiParametrer)
            .await?;
        if !matches!(p.mode.as_str(), "sigb" | "passerelle") {
            return Err(invalide("mode : sigb ou passerelle"));
        }
        if !(0..=120).contains(&p.delai_deliement_jours) {
            return Err(invalide("délai de déliement : 0 à 120 jours (R-CDI2)"));
        }
        // R-CDI9/S-4505 : un catalogue public ne s'ouvre pas sur un module inactif.
        if p.catalogue_public && !p.actif {
            return Err(invalide("le catalogue public suppose un module actif"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let existant: Option<i32> = sqlx::query_scalar(
            "SELECT version FROM ent_cdi_parametres WHERE etablissement_id = $1 FOR UPDATE",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let version = match existant {
            None => {
                sqlx::query(
                    "INSERT INTO ent_cdi_parametres (etablissement_id, actif, catalogue_public, delai_deliement_jours, mode, modifie_par)
                     VALUES ($1, $2, $3, $4, $5, $6)",
                )
                .bind(etab)
                .bind(p.actif)
                .bind(p.catalogue_public)
                .bind(p.delai_deliement_jours)
                .bind(&p.mode)
                .bind(acteur)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                1
            }
            Some(v) => {
                if p.version != Some(v) {
                    return Err(conflit(
                        "les paramètres ont changé : relire avant d'enregistrer",
                    ));
                }
                sqlx::query(
                    "UPDATE ent_cdi_parametres SET actif = $2, catalogue_public = $3, delai_deliement_jours = $4, mode = $5,
                            version = version + 1, modifie_le = now(), modifie_par = $6
                      WHERE etablissement_id = $1",
                )
                .bind(etab)
                .bind(p.actif)
                .bind(p.catalogue_public)
                .bind(p.delai_deliement_jours)
                .bind(&p.mode)
                .bind(acteur)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                v + 1
            }
        };
        tx.commit().await.map_err(db)?;
        Ok(ParametresCdi {
            actif: p.actif,
            catalogue_public: p.catalogue_public,
            delai_deliement_jours: p.delai_deliement_jours,
            mode: p.mode,
            version,
        })
    }

    // ── CDI-101 : localisations ──

    pub async fn cdi_localisations_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<LocalisationVue>, EntDbError> {
        self.cdi_exiger(etab, acteur, role, Action::CdiLire).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query("SELECT id, libelle, site_id, salle_id, actif FROM ent_cdi_localisation WHERE etablissement_id = $1 ORDER BY libelle_normalise")
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows
            .iter()
            .map(|r| LocalisationVue {
                id: r.get("id"),
                libelle: r.get("libelle"),
                site_id: r.get("site_id"),
                salle_id: r.get("salle_id"),
                actif: r.get("actif"),
            })
            .collect())
    }

    pub async fn cdi_localisation_poser_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        l: PoserLocalisationCdi,
    ) -> Result<LocalisationVue, EntDbError> {
        self.cdi_exiger(etab, acteur, role, Action::CdiParametrer)
            .await?;
        if !texte_ligne(&l.libelle, 1, 120) {
            return Err(invalide(
                "libellé de localisation : 1 à 120 caractères sur une ligne",
            ));
        }
        let libelle = l.libelle.trim().to_string();
        let norm = normaliser_texte(&libelle);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = match l.id {
            None => {
                let id = Uuid::new_v4();
                let r = sqlx::query(
                    "INSERT INTO ent_cdi_localisation (id, etablissement_id, libelle, libelle_normalise, site_id, salle_id, actif, cree_par)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
                )
                .bind(id)
                .bind(etab)
                .bind(&libelle)
                .bind(&norm)
                .bind(l.site_id)
                .bind(l.salle_id)
                .bind(l.actif)
                .bind(acteur)
                .execute(&mut *tx)
                .await;
                if let Err(sqlx::Error::Database(d)) = &r {
                    if d.is_unique_violation() {
                        return Err(conflit("une localisation porte déjà ce nom"));
                    }
                }
                r.map_err(db)?;
                id
            }
            Some(id) => {
                let r = sqlx::query(
                    "UPDATE ent_cdi_localisation SET libelle = $3, libelle_normalise = $4, site_id = $5, salle_id = $6, actif = $7, modifie_le = now()
                      WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(etab)
                .bind(id)
                .bind(&libelle)
                .bind(&norm)
                .bind(l.site_id)
                .bind(l.salle_id)
                .bind(l.actif)
                .execute(&mut *tx)
                .await;
                match r {
                    Err(sqlx::Error::Database(d)) if d.is_unique_violation() => {
                        return Err(conflit("une localisation porte déjà ce nom"))
                    }
                    Err(e) => return Err(db(e)),
                    Ok(x) if x.rows_affected() == 0 => return Err(introuvable()),
                    Ok(_) => {}
                }
                id
            }
        };
        tx.commit().await.map_err(db)?;
        Ok(LocalisationVue {
            id,
            libelle,
            site_id: l.site_id,
            salle_id: l.salle_id,
            actif: l.actif,
        })
    }

    // ── CDI-119, CDI-120, CDI-125 : autorités, sujets, séries ──

    /// Retourne l'autorité existante (même nom normalisé, prénom normalisé compris) ou la crée.
    pub async fn cdi_autorite_creer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        a: CreerAutorite,
    ) -> Result<AutoriteVue, EntDbError> {
        self.cdi_exiger(etab, acteur, role, Action::CdiCataloguer)
            .await?;
        if !texte_ligne(&a.nom, 1, 200) {
            return Err(invalide(
                "nom de l'auteur : 1 à 200 caractères sur une ligne",
            ));
        }
        let prenom = opt_texte(&a.prenom, 200, "prénom : 200 caractères sur une ligne")?;
        let norm = normaliser_texte(&format!("{} {}", a.nom, prenom.as_deref().unwrap_or("")));
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let existe = sqlx::query(
            "SELECT id, nom, prenom FROM ent_cdi_autorite WHERE etablissement_id = $1 AND nom_normalise = $2 AND fusionnee_dans IS NULL LIMIT 1",
        )
        .bind(etab)
        .bind(&norm)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let v = if let Some(r) = existe {
            AutoriteVue {
                id: r.get("id"),
                nom: r.get("nom"),
                prenom: r.get("prenom"),
            }
        } else {
            let id = Uuid::new_v4();
            sqlx::query("INSERT INTO ent_cdi_autorite (id, etablissement_id, nom, prenom, nom_normalise, cree_par) VALUES ($1,$2,$3,$4,$5,$6)")
                .bind(id)
                .bind(etab)
                .bind(a.nom.trim())
                .bind(&prenom)
                .bind(&norm)
                .bind(acteur)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            AutoriteVue {
                id,
                nom: a.nom.trim().to_string(),
                prenom,
            }
        };
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn cdi_autorites_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        q: Option<&str>,
    ) -> Result<Vec<AutoriteVue>, EntDbError> {
        self.cdi_exiger(etab, acteur, role, Action::CdiLire).await?;
        let motif = format!("%{}%", normaliser_texte(q.unwrap_or("")));
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(
            "SELECT id, nom, prenom FROM ent_cdi_autorite WHERE etablissement_id = $1 AND fusionnee_dans IS NULL AND nom_normalise LIKE $2
              ORDER BY nom_normalise LIMIT 100",
        )
        .bind(etab)
        .bind(motif)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows
            .iter()
            .map(|r| AutoriteVue {
                id: r.get("id"),
                nom: r.get("nom"),
                prenom: r.get("prenom"),
            })
            .collect())
    }

    pub async fn cdi_sujet_creer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        libelle: &str,
        parent_id: Option<Uuid>,
    ) -> Result<SujetVue, EntDbError> {
        self.cdi_exiger(etab, acteur, role, Action::CdiCataloguer)
            .await?;
        if !texte_ligne(libelle, 1, 200) {
            return Err(invalide("sujet : 1 à 200 caractères sur une ligne"));
        }
        let norm = normaliser_texte(libelle);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if let Some(r) = sqlx::query("SELECT id, libelle, parent_id FROM ent_cdi_sujet WHERE etablissement_id = $1 AND libelle_normalise = $2")
            .bind(etab)
            .bind(&norm)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
        {
            tx.commit().await.map_err(db)?;
            return Ok(SujetVue { id: r.get("id"), libelle: r.get("libelle"), parent_id: r.get("parent_id") });
        }
        let id = Uuid::new_v4();
        let r = sqlx::query("INSERT INTO ent_cdi_sujet (id, etablissement_id, libelle, libelle_normalise, parent_id, cree_par) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(id)
            .bind(etab)
            .bind(libelle.trim())
            .bind(&norm)
            .bind(parent_id)
            .bind(acteur)
            .execute(&mut *tx)
            .await;
        if let Err(sqlx::Error::Database(d)) = &r {
            if d.is_foreign_key_violation() {
                return Err(invalide("sujet parent inconnu"));
            }
        }
        r.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(SujetVue {
            id,
            libelle: libelle.trim().to_string(),
            parent_id,
        })
    }

    pub async fn cdi_sujets_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<SujetVue>, EntDbError> {
        self.cdi_exiger(etab, acteur, role, Action::CdiLire).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query("SELECT id, libelle, parent_id FROM ent_cdi_sujet WHERE etablissement_id = $1 ORDER BY libelle_normalise LIMIT 2000")
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows
            .iter()
            .map(|r| SujetVue {
                id: r.get("id"),
                libelle: r.get("libelle"),
                parent_id: r.get("parent_id"),
            })
            .collect())
    }

    pub async fn cdi_serie_creer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        titre: &str,
    ) -> Result<SerieVue, EntDbError> {
        self.cdi_exiger(etab, acteur, role, Action::CdiCataloguer)
            .await?;
        if !texte_ligne(titre, 1, 300) {
            return Err(invalide(
                "titre de la série : 1 à 300 caractères sur une ligne",
            ));
        }
        let norm = normaliser_titre(titre);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if let Some(r) = sqlx::query("SELECT id, titre FROM ent_cdi_serie WHERE etablissement_id = $1 AND titre_normalise = $2")
            .bind(etab)
            .bind(&norm)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
        {
            tx.commit().await.map_err(db)?;
            return Ok(SerieVue { id: r.get("id"), titre: r.get("titre") });
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_cdi_serie (id, etablissement_id, titre, titre_normalise, cree_par) VALUES ($1,$2,$3,$4,$5)")
            .bind(id)
            .bind(etab)
            .bind(titre.trim())
            .bind(&norm)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(SerieVue {
            id,
            titre: titre.trim().to_string(),
        })
    }

    pub async fn cdi_series_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<SerieVue>, EntDbError> {
        self.cdi_exiger(etab, acteur, role, Action::CdiLire).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query("SELECT id, titre FROM ent_cdi_serie WHERE etablissement_id = $1 ORDER BY titre_normalise LIMIT 2000")
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows
            .iter()
            .map(|r| SerieVue {
                id: r.get("id"),
                titre: r.get("titre"),
            })
            .collect())
    }

    // ── CDI-114 à CDI-118, CDI-121 à CDI-125 : notices ──

    /// Écrit les liens auteurs et sujets d'une notice (remplacement complet) et vérifie que chacun existe dans
    /// l'établissement : une clé étrangère composite refuserait de toute façon, mais avec un message de base.
    async fn cdi_lier_notice(
        c: &mut PgConnection,
        etab: Uuid,
        notice: Uuid,
        auteurs: &[AuteurSaisi],
        sujets: &[Uuid],
    ) -> Result<(), EntDbError> {
        sqlx::query(
            "DELETE FROM ent_cdi_notice_auteur WHERE etablissement_id = $1 AND notice_id = $2",
        )
        .bind(etab)
        .bind(notice)
        .execute(&mut *c)
        .await
        .map_err(db)?;
        sqlx::query(
            "DELETE FROM ent_cdi_notice_sujet WHERE etablissement_id = $1 AND notice_id = $2",
        )
        .bind(etab)
        .bind(notice)
        .execute(&mut *c)
        .await
        .map_err(db)?;
        for (i, a) in auteurs.iter().enumerate() {
            let r = sqlx::query(
                "INSERT INTO ent_cdi_notice_auteur (id, etablissement_id, notice_id, autorite_id, role_code, ordre)
                 VALUES ($1,$2,$3,$4,$5,$6) ON CONFLICT DO NOTHING",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(notice)
            .bind(a.autorite_id)
            .bind(&a.role)
            .bind(i as i32)
            .execute(&mut *c)
            .await;
            if let Err(sqlx::Error::Database(d)) = &r {
                if d.is_foreign_key_violation() {
                    return Err(invalide("auteur inconnu dans cet établissement"));
                }
            }
            r.map_err(db)?;
        }
        for s in sujets {
            let r = sqlx::query(
                "INSERT INTO ent_cdi_notice_sujet (id, etablissement_id, notice_id, sujet_id) VALUES ($1,$2,$3,$4) ON CONFLICT DO NOTHING",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(notice)
            .bind(s)
            .execute(&mut *c)
            .await;
            if let Err(sqlx::Error::Database(d)) = &r {
                if d.is_foreign_key_violation() {
                    return Err(invalide("sujet inconnu dans cet établissement"));
                }
            }
            r.map_err(db)?;
        }
        Ok(())
    }

    pub async fn cdi_notice_creer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: NoticeSaisie,
    ) -> Result<NoticeVue, EntDbError> {
        self.cdi_exiger(etab, acteur, role, Action::CdiCataloguer)
            .await?;
        let v = valider_notice(&n)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // CCD-16 : l'ISBN identifie une notice active.
        if let Some(isbn) = &v.isbn13 {
            let existe: Option<Uuid> = sqlx::query_scalar(
                "SELECT id FROM ent_cdi_notice WHERE etablissement_id = $1 AND isbn13 = $2 AND etat = 'active'",
            )
            .bind(etab)
            .bind(isbn)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            if existe.is_some() {
                return Err(conflit(
                    "une notice active porte déjà cet ISBN : ajouter un exemplaire à cette notice",
                ));
            }
        }
        // Doublon probable : même titre normalisé et même premier auteur (ou deux notices sans auteur), sans ISBN
        // qui les distingue. Refusé tant que le documentaliste ne l'a pas confirmé.
        if !n.confirmer_doublon && v.isbn13.is_none() {
            let premier = n.auteurs.first().map(|a| a.autorite_id);
            let doublon: Option<Uuid> = sqlx::query_scalar(
                "SELECT n.id FROM ent_cdi_notice n
                  WHERE n.etablissement_id = $1 AND n.etat = 'active' AND n.titre_normalise = $2 AND n.nature_code = $3
                    AND n.rang_serie IS NOT DISTINCT FROM $4
                    AND (SELECT a.autorite_id FROM ent_cdi_notice_auteur a WHERE a.etablissement_id = n.etablissement_id
                          AND a.notice_id = n.id ORDER BY a.ordre LIMIT 1) IS NOT DISTINCT FROM $5
                  LIMIT 1",
            )
            .bind(etab)
            .bind(&v.titre_normalise)
            .bind(v.nature.code())
            .bind(n.rang_serie)
            .bind(premier)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            if doublon.is_some() {
                return Err(conflit("doublon probable (même titre et même auteur) : confirmer pour créer quand même"));
            }
        }
        let id = Uuid::new_v4();
        let r = sqlx::query(
            "INSERT INTO ent_cdi_notice (id, etablissement_id, nature_code, titre, sous_titre, titre_normalise, serie_id, rang_serie,
                    editeur, collection, annee, isbn13, issn, langue, pages, niveau, genre_code, resume, cote, adaptation,
                    avertissement, lien_ressource, origine, date_parution, cree_par, modifie_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20,$21,$22,$23,$24,$25,$25)",
        )
        .bind(id)
        .bind(etab)
        .bind(v.nature.code())
        .bind(&v.titre)
        .bind(&v.sous_titre)
        .bind(&v.titre_normalise)
        .bind(n.serie_id)
        .bind(n.rang_serie)
        .bind(&v.editeur)
        .bind(&v.collection)
        .bind(n.annee)
        .bind(&v.isbn13)
        .bind(&v.issn)
        .bind(&v.langue)
        .bind(n.pages)
        .bind(v.niveau.code())
        .bind(&v.genre_code)
        .bind(&v.resume)
        .bind(&v.cote)
        .bind(v.adaptation.code())
        .bind(&v.avertissement)
        .bind(&v.lien)
        .bind(&v.origine)
        .bind(n.date_parution)
        .bind(acteur)
        .execute(&mut *tx)
        .await;
        if let Err(sqlx::Error::Database(d)) = &r {
            if d.is_foreign_key_violation() {
                return Err(invalide("série inconnue dans cet établissement"));
            }
            if d.is_unique_violation() {
                return Err(conflit("une notice active porte déjà cet ISBN"));
            }
        }
        r.map_err(db)?;
        Self::cdi_lier_notice(&mut tx, etab, id, &n.auteurs, &n.sujets).await?;
        let vue = Self::cdi_notice_lire_tx(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(vue)
    }

    pub async fn cdi_notice_modifier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        n: NoticeSaisie,
    ) -> Result<NoticeVue, EntDbError> {
        self.cdi_exiger(etab, acteur, role, Action::CdiCataloguer)
            .await?;
        let version = n
            .version
            .ok_or_else(|| invalide("version de la notice requise (verrou optimiste)"))?;
        let v = valider_notice(&n)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let actuel = sqlx::query("SELECT version, etat FROM ent_cdi_notice WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if actuel.get::<String, _>("etat") != "active" {
            return Err(conflit("une notice retirée ne se modifie plus"));
        }
        if actuel.get::<i32, _>("version") != version {
            return Err(conflit(
                "la notice a changé depuis sa lecture : relire avant d'enregistrer",
            ));
        }
        let r = sqlx::query(
            "UPDATE ent_cdi_notice SET nature_code=$3, titre=$4, sous_titre=$5, titre_normalise=$6, serie_id=$7, rang_serie=$8, editeur=$9,
                    collection=$10, annee=$11, isbn13=$12, issn=$13, langue=$14, pages=$15, niveau=$16, genre_code=$17, resume=$18, cote=$19,
                    adaptation=$20, avertissement=$21, lien_ressource=$22, origine=$23, date_parution=$24, version = version + 1,
                    modifie_le = now(), modifie_par = $25
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(v.nature.code())
        .bind(&v.titre)
        .bind(&v.sous_titre)
        .bind(&v.titre_normalise)
        .bind(n.serie_id)
        .bind(n.rang_serie)
        .bind(&v.editeur)
        .bind(&v.collection)
        .bind(n.annee)
        .bind(&v.isbn13)
        .bind(&v.issn)
        .bind(&v.langue)
        .bind(n.pages)
        .bind(v.niveau.code())
        .bind(&v.genre_code)
        .bind(&v.resume)
        .bind(&v.cote)
        .bind(v.adaptation.code())
        .bind(&v.avertissement)
        .bind(&v.lien)
        .bind(&v.origine)
        .bind(n.date_parution)
        .bind(acteur)
        .execute(&mut *tx)
        .await;
        if let Err(sqlx::Error::Database(d)) = &r {
            if d.is_unique_violation() {
                return Err(conflit("une autre notice active porte déjà cet ISBN"));
            }
            if d.is_foreign_key_violation() {
                return Err(invalide("série inconnue dans cet établissement"));
            }
        }
        r.map_err(db)?;
        Self::cdi_lier_notice(&mut tx, etab, id, &n.auteurs, &n.sujets).await?;
        let vue = Self::cdi_notice_lire_tx(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(vue)
    }

    /// CDI-118 : retire une notice qui n'a plus d'exemplaire en inventaire. Pas de `DELETE` (E6).
    pub async fn cdi_notice_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.cdi_exiger(etab, acteur, role, Action::CdiCataloguer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let etat: Option<String> = sqlx::query_scalar(
            "SELECT etat FROM ent_cdi_notice WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        match etat.as_deref() {
            None => return Err(introuvable()),
            Some("retiree") => return Err(conflit("la notice est déjà retirée")),
            _ => {}
        }
        let n: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_exemplaire WHERE etablissement_id = $1 AND notice_id = $2 AND statut <> 'retire'")
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if n > 0 {
            return Err(conflit(
                "la notice a encore des exemplaires en inventaire : les désherber d'abord",
            ));
        }
        sqlx::query("UPDATE ent_cdi_notice SET etat = 'retiree', retiree_le = now(), version = version + 1, modifie_le = now(), modifie_par = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    async fn cdi_notice_lire_tx(
        c: &mut PgConnection,
        etab: Uuid,
        id: Uuid,
    ) -> Result<NoticeVue, EntDbError> {
        let r = sqlx::query(
            "SELECT n.*,
                    (SELECT count(*) FROM ent_exemplaire e WHERE e.etablissement_id = n.etablissement_id AND e.notice_id = n.id AND e.statut <> 'retire') AS nb,
                    (SELECT count(*) FROM ent_exemplaire e WHERE e.etablissement_id = n.etablissement_id AND e.notice_id = n.id AND e.statut = 'disponible') AS dispo
               FROM ent_cdi_notice n WHERE n.etablissement_id = $1 AND n.id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let auteurs = sqlx::query(
            "SELECT a.autorite_id, au.nom, au.prenom, a.role_code FROM ent_cdi_notice_auteur a
               JOIN ent_cdi_autorite au ON au.etablissement_id = a.etablissement_id AND au.id = a.autorite_id
              WHERE a.etablissement_id = $1 AND a.notice_id = $2 ORDER BY a.ordre",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let sujets = sqlx::query(
            "SELECT s.id, s.libelle, s.parent_id FROM ent_cdi_notice_sujet ns
               JOIN ent_cdi_sujet s ON s.etablissement_id = ns.etablissement_id AND s.id = ns.sujet_id
              WHERE ns.etablissement_id = $1 AND ns.notice_id = $2 ORDER BY s.libelle_normalise",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        Ok(NoticeVue {
            id: r.get("id"),
            nature: r.get("nature_code"),
            titre: r.get("titre"),
            sous_titre: r.get("sous_titre"),
            serie_id: r.get("serie_id"),
            rang_serie: r.get("rang_serie"),
            editeur: r.get("editeur"),
            collection: r.get("collection"),
            annee: r.get("annee"),
            isbn13: r.get("isbn13"),
            issn: r.get("issn"),
            langue: r.get("langue"),
            pages: r.get("pages"),
            niveau: r.get("niveau"),
            genre_code: r.get("genre_code"),
            resume: r.get("resume"),
            cote: r.get("cote"),
            adaptation: r.get("adaptation"),
            avertissement: r.get("avertissement"),
            lien_ressource: r.get("lien_ressource"),
            origine: r.get("origine"),
            date_parution: r.get("date_parution"),
            etat: r.get("etat"),
            version: r.get("version"),
            auteurs: auteurs
                .iter()
                .map(|a| AuteurNotice {
                    autorite_id: a.get("autorite_id"),
                    nom: a.get("nom"),
                    prenom: a.get("prenom"),
                    role: a.get("role_code"),
                })
                .collect(),
            sujets: sujets
                .iter()
                .map(|s| SujetVue {
                    id: s.get("id"),
                    libelle: s.get("libelle"),
                    parent_id: s.get("parent_id"),
                })
                .collect(),
            exemplaires: r.get("nb"),
            disponibles: r.get("dispo"),
        })
    }

    pub async fn cdi_notice_lire_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<NoticeVue, EntDbError> {
        self.cdi_exiger(etab, acteur, role, Action::CdiLire).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = Self::cdi_notice_lire_tx(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Recherche tolérante : titre normalisé, nom d'auteur normalisé, ISBN (toute forme), cote. Un terme vide liste tout.
    pub async fn cdi_notices_chercher_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        rch: RechercheNotices,
    ) -> Result<Vec<NoticeVue>, EntDbError> {
        self.cdi_exiger(etab, acteur, role, Action::CdiLire).await?;
        if let Some(n) = &rch.nature {
            NatureNotice::parse(n).ok_or_else(|| invalide("nature de notice inconnue"))?;
        }
        let q = rch.q.clone().unwrap_or_default();
        let motif = format!("%{}%", normaliser_texte(&q));
        let isbn = isbn13_depuis(&q);
        let limite = rch.limite.unwrap_or(30).clamp(1, PAGE_MAX);
        let decalage = rch.decalage.unwrap_or(0).max(0);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT n.id FROM ent_cdi_notice n
              WHERE n.etablissement_id = $1
                AND ($2 OR n.etat = 'active')
                AND ($3::text IS NULL OR n.nature_code = $3)
                AND ($4 = '%%'
                     OR n.titre_normalise LIKE $4
                     OR ($5::text IS NOT NULL AND n.isbn13 = $5)
                     OR lower(coalesce(n.cote, '')) LIKE lower($6)
                     OR EXISTS (SELECT 1 FROM ent_cdi_notice_auteur a JOIN ent_cdi_autorite au
                                  ON au.etablissement_id = a.etablissement_id AND au.id = a.autorite_id
                                WHERE a.etablissement_id = n.etablissement_id AND a.notice_id = n.id AND au.nom_normalise LIKE $4))
              ORDER BY n.titre_normalise, n.rang_serie NULLS FIRST, n.id
              LIMIT $7 OFFSET $8",
        )
        .bind(etab)
        .bind(rch.avec_retirees)
        .bind(&rch.nature)
        .bind(&motif)
        .bind(&isbn)
        .bind(format!("%{}%", q.trim().replace(['%', '_'], "")))
        .bind(limite)
        .bind(decalage)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            out.push(Self::cdi_notice_lire_tx(&mut tx, etab, id).await?);
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    // ── CDI-131 à CDI-135, CDI-141, CDI-144 : exemplaires ──

    pub async fn cdi_exemplaires_creer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        c: CreerExemplaires,
    ) -> Result<Vec<ExemplaireVue>, EntDbError> {
        self.cdi_exiger(etab, acteur, role, Action::CdiExemplaires)
            .await?;
        if !(1..=EXEMPLAIRES_PAR_LOT_MAX).contains(&c.nombre) {
            return Err(invalide("nombre d'exemplaires : 1 à 200"));
        }
        let etat = match c.etat.as_deref() {
            None => EtatExemplaire::Bon,
            Some(s) => {
                EtatExemplaire::parse(s).ok_or_else(|| invalide("état d'exemplaire inconnu"))?
            }
        };
        let mode = match c.acquisition_mode.as_deref() {
            None => ModeAcquisition::Achat,
            Some(s) => {
                ModeAcquisition::parse(s).ok_or_else(|| invalide("mode d'acquisition inconnu"))?
            }
        };
        if matches!(c.prix_centimes, Some(p) if p < 0) {
            return Err(invalide("prix négatif"));
        }
        let cote = opt_texte(&c.cote, 60, "cote : 60 caractères sur une ligne")?;
        let saisi = match c
            .code_barres
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            None => None,
            Some(code) => {
                if c.nombre != 1 {
                    return Err(invalide(
                        "un code-barres saisi ne vaut que pour un seul exemplaire",
                    ));
                }
                if !code_barres_saisi_admis(code) {
                    return Err(invalide("code-barres saisi : 3 à 40 caractères visibles, sans espace, sans le préfixe CDI"));
                }
                Some(code.to_string())
            }
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let notice = sqlx::query("SELECT etat, nature_code, cote FROM ent_cdi_notice WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(c.notice_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if notice.get::<String, _>("etat") != "active" {
            return Err(conflit(
                "on ne crée pas d'exemplaire sur une notice retirée",
            ));
        }
        let nature = NatureNotice::parse(&notice.get::<String, _>("nature_code"));
        if matches!(nature, Some(n) if !n.physique()) {
            return Err(conflit(
                "cette nature de notice n'a pas d'exemplaire physique",
            ));
        }
        let cote = cote.or_else(|| notice.get::<Option<String>, _>("cote"));
        let loc_actif: Option<bool> = sqlx::query_scalar(
            "SELECT actif FROM ent_cdi_localisation WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(c.localisation_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        match loc_actif {
            None => return Err(invalide("localisation inconnue")),
            Some(false) => return Err(conflit("localisation désactivée")),
            Some(true) => {}
        }
        let mut ids = Vec::with_capacity(c.nombre as usize);
        for _ in 0..c.nombre {
            let code = match &saisi {
                Some(s) => s.clone(),
                None => {
                    // Le compteur avance dans la transaction ; une transaction annulée rend son numéro (pas de trou
                    // significatif : un trou n'est pas une erreur, un doublon en serait une).
                    let n: i64 = sqlx::query_scalar(
                        "INSERT INTO ent_cdi_compteur (etablissement_id, dernier_numero) VALUES ($1, 1)
                         ON CONFLICT (etablissement_id) DO UPDATE SET dernier_numero = ent_cdi_compteur.dernier_numero + 1, modifie_le = now()
                         RETURNING dernier_numero",
                    )
                    .bind(etab)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(|e| match &e {
                        sqlx::Error::Database(d) if d.code().as_deref() == Some("23514") => {
                            EntDbError::Refus(RefusMetier::Conflit, "le compteur de codes-barres est épuisé")
                        }
                        _ => db(e),
                    })?;
                    code_barres_depuis_numero(n as u64)
                        .ok_or_else(|| conflit("le compteur de codes-barres est épuisé"))?
                }
            };
            let id = Uuid::new_v4();
            let r = sqlx::query(
                "INSERT INTO ent_exemplaire (id, etablissement_id, domaine, notice_id, code_barres, cote, localisation_id, etat,
                        acquisition_mode, acquis_le, prix_centimes, cree_par, modifie_par)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$12)",
            )
            .bind(id)
            .bind(etab)
            .bind(DomaineExemplaire::Cdi.code())
            .bind(c.notice_id)
            .bind(&code)
            .bind(&cote)
            .bind(c.localisation_id)
            .bind(etat.code())
            .bind(mode.code())
            .bind(c.acquis_le)
            .bind(c.prix_centimes)
            .bind(acteur)
            .execute(&mut *tx)
            .await;
            if let Err(sqlx::Error::Database(d)) = &r {
                if d.is_unique_violation() {
                    return Err(conflit("ce code-barres existe déjà"));
                }
            }
            r.map_err(db)?;
            journaliser_exemplaire(
                &mut tx,
                etab,
                id,
                "creation",
                None,
                Some(&format!(
                    "{}/{}",
                    StatutExemplaire::Disponible.code(),
                    etat.code()
                )),
                acteur,
                None,
            )
            .await?;
            ids.push(id);
        }
        let rows = sqlx::query(&format!("{SELECT_EXEMPLAIRE} WHERE e.etablissement_id = $1 AND e.id = ANY($2) ORDER BY e.code_barres"))
            .bind(etab)
            .bind(&ids)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows.iter().map(exemplaire_depuis).collect())
    }

    pub async fn cdi_exemplaires_lister_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        notice_id: Uuid,
    ) -> Result<Vec<ExemplaireVue>, EntDbError> {
        self.cdi_exiger(etab, acteur, role, Action::CdiLire).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(&format!("{SELECT_EXEMPLAIRE} WHERE e.etablissement_id = $1 AND e.notice_id = $2 ORDER BY e.code_barres"))
            .bind(etab)
            .bind(notice_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows.iter().map(exemplaire_depuis).collect())
    }

    /// Lecture au scanner : un code-barres, un exemplaire.
    pub async fn cdi_exemplaire_par_code_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        code: &str,
    ) -> Result<ExemplaireVue, EntDbError> {
        self.cdi_exiger(etab, acteur, role, Action::CdiLire).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query(&format!(
            "{SELECT_EXEMPLAIRE} WHERE e.etablissement_id = $1 AND e.code_barres = $2"
        ))
        .bind(etab)
        .bind(code.trim())
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        tx.commit().await.map_err(db)?;
        Ok(exemplaire_depuis(&r))
    }

    pub async fn cdi_exemplaire_faits_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<Vec<FaitExemplaire>, EntDbError> {
        self.cdi_exiger(etab, acteur, role, Action::CdiExemplaires)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(
            "SELECT a, type, avant, apres, acteur_user_id, motif FROM ent_exemplaire_fait WHERE etablissement_id = $1 AND exemplaire_id = $2 ORDER BY a, id",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows
            .iter()
            .map(|r| FaitExemplaire {
                a: r.get("a"),
                type_: r.get("type"),
                avant: r.get("avant"),
                apres: r.get("apres"),
                acteur_user_id: r.get("acteur_user_id"),
                motif: r.get("motif"),
            })
            .collect())
    }

    /// Verrouille un exemplaire et contrôle sa version. Un exemplaire retiré ne se modifie plus.
    async fn cdi_exemplaire_verrou(
        c: &mut PgConnection,
        etab: Uuid,
        id: Uuid,
        version: i32,
    ) -> Result<(String, String, Uuid, Option<String>), EntDbError> {
        let r = sqlx::query("SELECT version, statut, etat, localisation_id, cote FROM ent_exemplaire WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if r.get::<i32, _>("version") != version {
            return Err(conflit(
                "l'exemplaire a changé depuis sa lecture : relire avant d'enregistrer",
            ));
        }
        let statut: String = r.get("statut");
        if statut == "retire" {
            return Err(conflit(
                "un exemplaire retiré de l'inventaire ne se modifie plus",
            ));
        }
        Ok((
            statut,
            r.get("etat"),
            r.get("localisation_id"),
            r.get("cote"),
        ))
    }

    /// CDI-133 : localisation, état, cote. Chaque changement écrit son fait.
    pub async fn cdi_exemplaire_modifier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        m: ModifierExemplaire,
    ) -> Result<ExemplaireVue, EntDbError> {
        self.cdi_exiger(etab, acteur, role, Action::CdiExemplaires)
            .await?;
        let nouvel_etat = match m.etat.as_deref() {
            None => None,
            Some(s) => Some(
                EtatExemplaire::parse(s).ok_or_else(|| invalide("état d'exemplaire inconnu"))?,
            ),
        };
        let cote = opt_texte(&m.cote, 60, "cote : 60 caractères sur une ligne")?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (_statut, etat, loc, cote_av) =
            Self::cdi_exemplaire_verrou(&mut tx, etab, id, m.version).await?;
        if let Some(n) = nouvel_etat {
            if n.code() != etat {
                sqlx::query(
                    "UPDATE ent_exemplaire SET etat = $3 WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(etab)
                .bind(id)
                .bind(n.code())
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                journaliser_exemplaire(
                    &mut tx,
                    etab,
                    id,
                    "etat",
                    Some(&etat),
                    Some(n.code()),
                    acteur,
                    None,
                )
                .await?;
            }
        }
        if let Some(l) = m.localisation_id {
            if l != loc {
                let actif: Option<bool> = sqlx::query_scalar("SELECT actif FROM ent_cdi_localisation WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(l)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(db)?;
                match actif {
                    None => return Err(invalide("localisation inconnue")),
                    Some(false) => return Err(conflit("localisation désactivée")),
                    Some(true) => {}
                }
                sqlx::query("UPDATE ent_exemplaire SET localisation_id = $3 WHERE etablissement_id = $1 AND id = $2").bind(etab).bind(id).bind(l).execute(&mut *tx).await.map_err(db)?;
                journaliser_exemplaire(
                    &mut tx,
                    etab,
                    id,
                    "localisation",
                    Some(&loc.to_string()),
                    Some(&l.to_string()),
                    acteur,
                    None,
                )
                .await?;
            }
        }
        if cote.is_some() && cote != cote_av {
            sqlx::query(
                "UPDATE ent_exemplaire SET cote = $3 WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(id)
            .bind(&cote)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            journaliser_exemplaire(
                &mut tx,
                etab,
                id,
                "cote",
                cote_av.as_deref(),
                cote.as_deref(),
                acteur,
                None,
            )
            .await?;
        }
        sqlx::query("UPDATE ent_exemplaire SET version = version + 1, modifie_le = now(), modifie_par = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let r = sqlx::query(&format!(
            "{SELECT_EXEMPLAIRE} WHERE e.etablissement_id = $1 AND e.id = $2"
        ))
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(exemplaire_depuis(&r))
    }

    /// CDI-134, CDI-135 : exclure du prêt, envoyer en réparation, déclarer perdu, remettre disponible.
    pub async fn cdi_exemplaire_statut_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        s: ChangerStatut,
    ) -> Result<ExemplaireVue, EntDbError> {
        self.cdi_exiger(etab, acteur, role, Action::CdiExemplaires)
            .await?;
        let vers = StatutExemplaire::parse(&s.statut)
            .ok_or_else(|| invalide("statut d'exemplaire inconnu"))?;
        let motif = opt_texte(&s.motif, 300, "motif : 300 caractères sur une ligne")?;
        // Déclarer un exemplaire perdu est une décision : le motif est exigé (R-CDI12 : aucun statut changé sans décision).
        if vers == StatutExemplaire::Perdu && motif.is_none() {
            return Err(invalide("déclarer un exemplaire perdu demande un motif"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (statut, _etat, _loc, _cote) =
            Self::cdi_exemplaire_verrou(&mut tx, etab, id, s.version).await?;
        let de =
            StatutExemplaire::parse(&statut).ok_or_else(|| invalide("statut actuel inconnu"))?;
        if let Some(m) = refus_transition_statut(de, vers) {
            return Err(conflit(m));
        }
        manuel_non_remis(&mut tx, etab, id).await?;
        sqlx::query("UPDATE ent_exemplaire SET statut = $3, version = version + 1, modifie_le = now(), modifie_par = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(vers.code())
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser_exemplaire(
            &mut tx,
            etab,
            id,
            "statut",
            Some(de.code()),
            Some(vers.code()),
            acteur,
            motif.as_deref(),
        )
        .await?;
        let r = sqlx::query(&format!(
            "{SELECT_EXEMPLAIRE} WHERE e.etablissement_id = $1 AND e.id = $2"
        ))
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(exemplaire_depuis(&r))
    }

    /// CDI-141 : désherbage, document par document, avec motif et devenir. Sortie d'inventaire datée.
    pub async fn cdi_exemplaire_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        r: RetirerExemplaire,
    ) -> Result<ExemplaireVue, EntDbError> {
        self.cdi_exiger(etab, acteur, role, Action::CdiExemplaires)
            .await?;
        let devenir = DevenirRetrait::parse(&r.devenir)
            .ok_or_else(|| invalide("devenir inconnu (pilon, don, vente, transfert, archive)"))?;
        if !texte_ligne(&r.motif, 3, 300) {
            return Err(invalide(
                "motif du retrait : 3 à 300 caractères sur une ligne",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (statut, _e, _l, _c) =
            Self::cdi_exemplaire_verrou(&mut tx, etab, id, r.version).await?;
        if matches!(statut.as_str(), "en_pret" | "reserve") {
            return Err(conflit(
                "enregistrer d'abord le retour ou l'annulation de la réservation",
            ));
        }
        manuel_non_remis(&mut tx, etab, id).await?;
        sqlx::query(
            "UPDATE ent_exemplaire SET statut = 'retire', retire_le = now(), retrait_motif = $3, retrait_devenir = $4,
                    version = version + 1, modifie_le = now(), modifie_par = $5
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(r.motif.trim())
        .bind(devenir.code())
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_exemplaire(
            &mut tx,
            etab,
            id,
            "retrait",
            Some(&statut),
            Some(devenir.code()),
            acteur,
            Some(r.motif.trim()),
        )
        .await?;
        let row = sqlx::query(&format!(
            "{SELECT_EXEMPLAIRE} WHERE e.etablissement_id = $1 AND e.id = $2"
        ))
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(exemplaire_depuis(&row))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saisie() -> NoticeSaisie {
        NoticeSaisie {
            nature: "livre".into(),
            titre: "Le Petit Prince".into(),
            sous_titre: None,
            serie_id: None,
            rang_serie: None,
            editeur: None,
            collection: None,
            annee: Some(1943),
            isbn: Some("978-2-07-040850-4".into()),
            issn: None,
            langue: None,
            pages: Some(96),
            niveau: None,
            genre_code: None,
            resume: None,
            cote: None,
            adaptation: None,
            avertissement: None,
            lien_ressource: None,
            origine: None,
            date_parution: None,
            auteurs: vec![],
            sujets: vec![],
            confirmer_doublon: false,
            version: None,
        }
    }

    #[test]
    fn une_notice_valide_est_normalisee() {
        let v = valider_notice(&saisie()).unwrap();
        assert_eq!(v.isbn13.as_deref(), Some("9782070408504"));
        assert_eq!(v.titre_normalise, "petit prince");
        assert_eq!(v.langue, "fr");
    }

    #[test]
    fn les_saisies_invalides_sont_refusees() {
        let mut n = saisie();
        n.isbn = Some("9782070408505".into());
        assert!(valider_notice(&n).is_err(), "clé de contrôle fausse");
        let mut n = saisie();
        n.nature = "roman".into();
        assert!(valider_notice(&n).is_err());
        let mut n = saisie();
        n.titre = "a\nb".into();
        assert!(valider_notice(&n).is_err(), "titre sur une ligne");
        let mut n = saisie();
        n.rang_serie = Some(2);
        assert!(valider_notice(&n).is_err(), "un rang suppose une série");
        let mut n = saisie();
        n.lien_ressource = Some("http://exemple.fr".into());
        assert!(valider_notice(&n).is_err(), "lien en https seulement");
        let mut n = saisie();
        n.langue = Some("FR".into());
        assert!(valider_notice(&n).is_err());
        let mut n = saisie();
        n.auteurs = vec![AuteurSaisi {
            autorite_id: Uuid::new_v4(),
            role: "mécène".into(),
        }];
        assert!(valider_notice(&n).is_err(), "rôle d'auteur fermé");
    }
}
