//! Socle 34 santé, lot S3a : PAI v2 en N-1 — registre, versions figées, signatures par partie et par titulaire,
//! mise en vigueur, opposition, ordonnances et volet soins, retrait, reprise de l'existant (`34_SANTE.md` §10.6,
//! §14.6, §30.10 ; SAN-171 à 193 pour leur partie N-1 ; R-S10, R-S14, R-S22, R-S49 ; CS-02, CS-03, CS-22, CS-24 à
//! CS-26, CS-66). Migration 6413.
//!
//! Principes :
//! - **Le contenu médical reste au cabinet (N-2)**. En N-1, une version porte ce que l'établissement doit organiser :
//!   sorties (sans nuitée, avec nuitée, avec conditions), ordonnance requise, consignes du catalogue et leurs
//!   audiences. Son **empreinte SHA-256** couvre ce contenu canonique et la référence du contenu scellé (R-S10).
//! - **Aucune version modifiable** : toute modification crée une version ; l'ancienne reste en vigueur jusqu'aux
//!   signatures de la nouvelle (CS-24). Une seule version ouverte à la fois.
//! - **Version lue = version signée** : chaque signature recopie l'empreinte lue ; la base refuse une empreinte
//!   différente ou une version close. Une signature **par titulaire** (R-S14, CS-02) ; un médecin sans compte est
//!   consigné d'après le document signé (CS-26) ; plusieurs médecins possibles (CS-25).
//! - **Mise en vigueur** (SAN-180) automatique quand le médecin, un titulaire (l'élève s'il est majeur) et le chef
//!   d'établissement ont signé : l'ancienne version est remplacée, les consignes de la version sont publiées (et
//!   celles de l'ancienne retirées).
//! - **Opposition** (R-S49, CS-03, CS-66) : enregistrée par le cercle, d'un titulaire ; les mesures **non urgentes**
//!   contestées sont suspendues jusqu'à la décision ; la partie urgence s'applique toujours ; l'opposition n'est lue
//!   que du cercle et de la direction, jamais de l'adulte qui agit.
//! - **Ordonnance** (R-S22, CS-22) : sans ordonnance valide quand la version l'exige, le volet soins est suspendu et
//!   la fiche d'urgence dit « appeler le 15 » ; la famille est avisée (U0).
//! - **Qui lit** (SAN-182, SAN-192) : le cercle de soins lit tout ; la direction qui gère l'accompagnement lit la vue
//!   d'organisation (§9.2.3) et les oppositions ; titulaires et élève lisent les versions et signent ; personne d'autre.
//!   Chaque lecture est tracée avant d'être servie (R-S8). Chemins fermés en N-0 (R-S35).

use std::collections::BTreeSet;

use chrono::{DateTime, Duration, NaiveDate, Utc};
use ent_auth::Role;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::ntf::catalogue::{PAI_A_SIGNER, PAI_ORDONNANCE_ECHUE};
use crate::ntf::contrat::ValeurParam;
use crate::ntf::service::{aviser, DemandeAvis, RefusAvis};
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus, texte_ligne};
use crate::sante_s2::exiger_n1;
use crate::sante_s2c::{self as s2c, du_catalogue, AudienceConsigne, INFIRMERIE, SOIGNANTS};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const PAI_CREE: &str = "sante.pai_cree";
    pub const PAI_VERSION_CREEE: &str = "sante.pai_version_creee";
    pub const PAI_SIGNE: &str = "sante.pai_signe";
    pub const PAI_EN_VIGUEUR: &str = "sante.pai_en_vigueur";
    pub const PAI_OPPOSITION: &str = "sante.pai_opposition";
    pub const PAI_OPPOSITION_DECIDEE: &str = "sante.pai_opposition_decidee";
    pub const PAI_RETIRE: &str = "sante.pai_retire";
    pub const ORDONNANCE_ENREGISTREE: &str = "sante.ordonnance_enregistree";
    pub const PAI_SOINS_SUSPENDUS: &str = "sante.pai_soins_suspendus";
    pub const PAI_RECONDUIT: &str = "sante.pai_reconduit";
    pub const PAI_RECONDUCTION_REVUE: &str = "sante.pai_reconduction_revue";
    pub const PAI_FORMATION: &str = "sante.pai_formation";
    // Lot S4 : inaptitudes à l'EPS (SAN-240, SAN-245, SAN-237).
    pub const INAPTITUDE_ENREGISTREE: &str = "sante.inaptitude_enregistree";
    pub const INAPTITUDE_MODIFIEE: &str = "sante.inaptitude_modifiee";
    pub const AVIS_DEMANDE: &str = "sante.avis_demande";
    pub const AVIS_DONNE: &str = "sante.avis_donne";
    pub const RELEVE_PRODUIT: &str = "sante.releve_produit";
}

mod renouvellement;
pub(crate) use renouvellement::adultes_formes_de;
pub use renouvellement::{
    AjouterFormation, LigneAChef, LigneReleve, LigneRentree, Reconduire, ResultatSerie, SerieItem,
};
mod inaptitudes;
pub use inaptitudes::{
    EnregistrerInaptitude, InaptitudeVue, ResultatInaptitude, StatutInaptitude, INCAPACITES,
};

/// Texte de la fiche d'urgence quand le volet soins est suspendu (R-S22), pour le cercle de soins.
pub const SOINS_SUSPENDUS: &str =
    "Soins prévus au PAI suspendus (ordonnance échue) : en cas de besoin, appeler le 15.";
/// Même consigne pour les autres adultes : l'action, sans la cause (contre-revue S3a, constat 4).
pub const APPELER_LE_15: &str = "En cas de besoin : appeler le 15 d'abord, puis l'infirmerie.";

pub const ORIGINES: [&str; 3] = ["demande_famille", "proposition", "autre_etablissement"];
pub const SORTIES: [&str; 3] = ["avec_nuitee", "sans_nuitee", "avec_conditions"];
pub const PARTIES: [&str; 6] = [
    "medecin",
    "titulaire",
    "eleve",
    "chef",
    "infirmier",
    "collectivite",
];
pub const MOTIFS_RETRAIT: [&str; 3] = ["fin_de_besoin", "depart_eleve", "erreur_de_saisie"];
pub const DECISIONS: [&str; 3] = [
    "mesures_maintenues",
    "mesures_abandonnees",
    "opposition_retiree",
];
/// Partie urgence (R-S49) : jamais suspendue par une opposition.
pub const URGENCE: [&str; 7] = [
    "trousse_urgence",
    "sortie_avec_trousse",
    "nuitee_avec_trousse",
    "appeler_15_d_abord",
    "prevenir_infirmerie",
    "prevenir_infirmerie_malaise",
    "ne_pas_laisser_seul_en_crise",
];

// ── Règles pures ───────────────────────────────────────────────────────────────────────────────────────────

pub mod regles {
    use super::*;

    /// Contenu canonique d'une version (même forme que `ent_san_pai_reprendre`, migration 6413).
    pub fn canonique(
        pai_id: Uuid,
        version: i32,
        sorties: &str,
        ordonnance: bool,
        consignes: &[(String, Vec<String>)],
        instantane: Option<Uuid>,
        externe: bool,
    ) -> String {
        let mut c: Vec<(String, Vec<String>)> = consignes.to_vec();
        c.sort();
        let consignes = c
            .iter()
            .map(|(code, a)| {
                let mut a = a.clone();
                a.sort();
                format!("{code}:{}", a.join("+"))
            })
            .collect::<Vec<_>>()
            .join(";");
        format!(
            "pai-v2|{pai_id}|{version}|sorties={sorties}|ordonnance={}|consignes={consignes}|contenu={}|externe={}",
            u8::from(ordonnance),
            instantane.map(|i| i.to_string()).unwrap_or_else(|| "-".into()),
            u8::from(externe)
        )
    }

    pub fn empreinte(canonique: &str) -> String {
        Sha256::digest(canonique.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    /// Consignes d'une version : codes du catalogue, audiences permises par le code, sans doublon.
    pub fn consignes_de_version(
        c: &[ConsigneDeVersion],
    ) -> Result<Vec<(String, Vec<String>)>, &'static str> {
        let mut vus = BTreeSet::new();
        let mut out = Vec::new();
        for x in c {
            let e = du_catalogue(&x.code).ok_or("Consigne hors catalogue.")?;
            if !vus.insert(x.code.clone()) {
                return Err("Consigne en double dans la version.");
            }
            if x.audiences.is_empty() {
                return Err("Chaque consigne a au moins une audience.");
            }
            if x.audiences.iter().any(|a| !e.audiences.contains(a)) {
                return Err("Audience non permise pour cette consigne.");
            }
            let mut a: Vec<String> = x.audiences.iter().map(|a| a.as_str().to_string()).collect();
            a.sort();
            a.dedup();
            out.push((x.code.clone(), a));
        }
        out.sort();
        Ok(out)
    }

    /// Signatures minimales de la mise en vigueur (SAN-180) : médecin, un titulaire (l'élève s'il est majeur), chef.
    pub fn parties_manquantes(signees: &[&str], majeur: bool) -> Vec<&'static str> {
        let famille = if majeur { "eleve" } else { "titulaire" };
        ["medecin", famille, "chef"]
            .into_iter()
            .filter(|p| !signees.contains(p))
            .collect()
    }

    /// Codes contestables par une opposition : ceux de la version, hors partie urgence (R-S49).
    pub fn contestation(
        codes_version: &[String],
        contestees: &[String],
    ) -> Result<Vec<String>, &'static str> {
        let mut out: Vec<String> = Vec::new();
        for c in contestees {
            if URGENCE.contains(&c.as_str()) {
                return Err(
                    "La partie urgence du PAI s'applique toujours : elle ne se suspend pas.",
                );
            }
            if !codes_version.contains(c) {
                return Err("Mesure contestée absente de la version.");
            }
            if !out.contains(c) {
                out.push(c.clone());
            }
        }
        out.sort();
        Ok(out)
    }

    /// Volet soins suspendu (R-S22) : ordonnance requise et aucune ordonnance valide ce jour.
    pub fn soins_suspendus(
        ordonnance_requise: bool,
        derniere_echeance: Option<NaiveDate>,
        jour: NaiveDate,
    ) -> bool {
        ordonnance_requise && derniere_echeance.is_none_or(|e| e < jour)
    }
}

// ── Entrées ────────────────────────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Deserialize)]
pub struct CreerPai {
    pub eleve_id: Uuid,
    pub origine: String,
    #[serde(default)]
    pub echeance: Option<NaiveDate>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ConsigneDeVersion {
    pub code: String,
    pub audiences: Vec<AudienceConsigne>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelleVersion {
    pub sorties: String,
    pub ordonnance_requise: bool,
    #[serde(default)]
    pub medecin_externe: bool,
    #[serde(default)]
    pub consignes: Vec<ConsigneDeVersion>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SignerPai {
    pub version: i32,
    /// Empreinte de la version lue : la signature porte sur elle et seulement sur elle.
    pub empreinte: String,
    pub partie: String,
    /// Signature consignée d'après un document signé (médecin externe, collectivité, titulaire ou élève sur papier).
    #[serde(default)]
    pub date_document: Option<NaiveDate>,
    #[serde(default)]
    pub signataire_nom: Option<String>,
    /// Titulaire dont le cercle consigne la signature papier.
    #[serde(default)]
    pub personne_id: Option<Uuid>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Opposer {
    pub version: i32,
    pub personne_id: Uuid,
    pub recue_le: NaiveDate,
    #[serde(default)]
    pub consignes_contestees: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct EnregistrerOrdonnance {
    pub recue_le: NaiveDate,
    pub echeance: NaiveDate,
}

// ── Vues ───────────────────────────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct ConsigneVersionVue {
    pub code: String,
    pub libelle: &'static str,
    pub audiences: Vec<String>,
    /// Suspendue par une opposition ouverte (cercle et direction seulement).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suspendue: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SignatureVue {
    pub partie: String,
    pub mode: String,
    pub signe_le: DateTime<Utc>,
    /// Nom du signataire : cercle de soins seulement (CS-02 : un titulaire ne lit rien de l'autre).
    pub signataire_nom: Option<String>,
    /// Signature du lecteur lui-même.
    pub moi: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct VersionVue {
    pub version: i32,
    /// `a_signer`, `en_vigueur`, `remplacee`, `abandonnee`.
    pub statut: &'static str,
    pub sorties: String,
    pub ordonnance_requise: bool,
    pub medecin_externe: bool,
    pub reprise: bool,
    pub consignes: Vec<ConsigneVersionVue>,
    pub empreinte: String,
    /// Empreinte recalculée sur le contenu canonique : vraie sauf altération.
    pub empreinte_verifiee: bool,
    pub cree_le: DateTime<Utc>,
    pub signatures: Vec<SignatureVue>,
    /// Signatures minimales encore attendues (version à signer).
    pub manquantes: Vec<&'static str>,
}

#[derive(Debug, Clone, Serialize)]
pub struct OppositionVue {
    pub id: Uuid,
    pub version: i32,
    pub personne_id: Uuid,
    pub recue_le: NaiveDate,
    pub consignes_contestees: Vec<String>,
    pub decision: Option<String>,
    pub decide_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FormationVue {
    pub id: Uuid,
    pub adulte_user_id: Uuid,
    pub nom: String,
    pub formee_le: NaiveDate,
    pub valable_jusqu: Option<NaiveDate>,
    pub valide: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReconductionVue {
    pub motif: String,
    pub debut: NaiveDate,
    pub jusqu_au: NaiveDate,
    pub revue: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct PaiVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub etat: String,
    pub origine: String,
    pub version_en_vigueur: Option<i32>,
    pub du: Option<NaiveDate>,
    pub au: Option<NaiveDate>,
    pub echeance: Option<NaiveDate>,
    /// `cercle`, `organisation` (direction), `titulaire`, `eleve`.
    pub lecture: &'static str,
    pub soins_suspendus: bool,
    /// Jusqu'à quand le volet soins est couvert : dernière ordonnance ou reconduction provisoire.
    pub couvert_jusqu: Option<NaiveDate>,
    pub versions: Vec<VersionVue>,
    /// Cercle et direction seulement (R-S49).
    pub oppositions: Option<Vec<OppositionVue>>,
    /// Cercle seulement : adultes formés au geste du PAI (SAN-321) et reconductions provisoires (SAN-184).
    pub formations: Option<Vec<FormationVue>>,
    pub reconductions: Option<Vec<ReconductionVue>>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct LigneRegistre {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub etat: String,
    pub origine: String,
    pub version_en_vigueur: Option<i32>,
    pub version_a_signer: Option<i32>,
    pub du: Option<NaiveDate>,
    pub au: Option<NaiveDate>,
    pub echeance: Option<NaiveDate>,
    pub ordonnance_requise: bool,
    pub couvert_jusqu: Option<NaiveDate>,
    pub oppositions_ouvertes: i64,
    /// Repris de l'existant, sorties à préciser : une nouvelle version est à préparer (SAN-193).
    pub a_regulariser: bool,
    #[sqlx(skip)]
    pub soins_suspendus: bool,
}

// ── Lignes internes ────────────────────────────────────────────────────────────────────────────────────────

#[derive(sqlx::FromRow)]
pub(crate) struct PaiLigne {
    id: Uuid,
    eleve_id: Uuid,
    etat: String,
    origine: String,
    version_en_vigueur: Option<i32>,
    du: Option<NaiveDate>,
    au: Option<NaiveDate>,
    echeance: Option<NaiveDate>,
}

#[derive(sqlx::FromRow)]
pub(crate) struct VersionLigne {
    id: Uuid,
    version: i32,
    sorties: String,
    ordonnance_requise: bool,
    instantane_id: Option<Uuid>,
    medecin_externe: bool,
    empreinte: String,
    cree_le: DateTime<Utc>,
    en_vigueur_le: Option<DateTime<Utc>>,
    remplacee_le: Option<DateTime<Utc>>,
    abandonnee_le: Option<DateTime<Utc>>,
}

impl VersionLigne {
    fn statut(&self) -> &'static str {
        match (self.en_vigueur_le, self.remplacee_le, self.abandonnee_le) {
            (_, _, Some(_)) => "abandonnee",
            (_, Some(_), _) => "remplacee",
            (Some(_), _, _) => "en_vigueur",
            _ => "a_signer",
        }
    }

    fn ouverte(&self) -> bool {
        self.remplacee_le.is_none() && self.abandonnee_le.is_none()
    }
}

const COLONNES_PAI: &str = "id, eleve_id, etat, origine, version_en_vigueur, du, au, echeance";
const COLONNES_VERSION: &str =
    "id, version, sorties, ordonnance_requise, instantane_id, medecin_externe, empreinte, \
                                cree_le, en_vigueur_le, remplacee_le, abandonnee_le";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Lecture {
    Cercle,
    Organisation,
    Titulaire(Uuid),
    Eleve,
}

impl Lecture {
    fn code(self) -> &'static str {
        match self {
            Self::Cercle => "cercle",
            Self::Organisation => "organisation",
            Self::Titulaire(_) => "titulaire",
            Self::Eleve => "eleve",
        }
    }

    fn voit_oppositions(self) -> bool {
        matches!(self, Self::Cercle | Self::Organisation)
    }
}

pub(crate) fn conflit(m: &'static str) -> EntDbError {
    refus(RefusMetier::Conflit, m)
}

pub(crate) fn invalide(m: &'static str) -> EntDbError {
    refus(RefusMetier::Invalide, m)
}

pub(crate) async fn jour(conn: &mut PgConnection, etab: Uuid) -> Result<NaiveDate, EntDbError> {
    sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(conn)
        .await
        .map_err(db)
}

pub(crate) async fn pai_ligne(
    conn: &mut PgConnection,
    etab: Uuid,
    pai_id: Uuid,
    verrou: bool,
) -> Result<PaiLigne, EntDbError> {
    sqlx::query_as(&format!(
        "SELECT {COLONNES_PAI} FROM ent_san_pai WHERE etablissement_id = $1 AND id = $2{}",
        if verrou { " FOR UPDATE" } else { "" }
    ))
    .bind(etab)
    .bind(pai_id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

pub(crate) async fn versions(
    conn: &mut PgConnection,
    etab: Uuid,
    pai_id: Uuid,
) -> Result<Vec<VersionLigne>, EntDbError> {
    sqlx::query_as(&format!(
        "SELECT {COLONNES_VERSION} FROM ent_san_pai_version WHERE etablissement_id = $1 AND pai_id = $2 ORDER BY version"
    ))
    .bind(etab)
    .bind(pai_id)
    .fetch_all(conn)
    .await
    .map_err(db)
}

pub(crate) async fn consignes_version(
    conn: &mut PgConnection,
    etab: Uuid,
    version_id: Uuid,
) -> Result<Vec<(String, Vec<String>)>, EntDbError> {
    sqlx::query_as(
        "SELECT code, audiences FROM ent_san_pai_version_consigne
          WHERE etablissement_id = $1 AND version_id = $2 ORDER BY code",
    )
    .bind(etab)
    .bind(version_id)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// Codes suspendus pour une version : contestés par une opposition **ouverte sur l'une des versions du PAI** (une
/// nouvelle version ne lève pas une opposition sans décision humaine, contre-revue S3a constat 1), ou abandonnés par
/// la décision prise sur cette version (R-S49).
async fn codes_suspendus(
    conn: &mut PgConnection,
    etab: Uuid,
    version_id: Uuid,
) -> Result<Vec<String>, EntDbError> {
    sqlx::query_scalar(
        "SELECT DISTINCT unnest(o.consignes_contestees) FROM ent_san_pai_opposition o
           JOIN ent_san_pai_version v ON v.etablissement_id = o.etablissement_id AND v.id = o.version_id
          WHERE o.etablissement_id = $1
            AND v.pai_id = (SELECT x.pai_id FROM ent_san_pai_version x WHERE x.etablissement_id = $1 AND x.id = $2)
            AND (o.decision IS NULL OR (o.decision = 'mesures_abandonnees' AND o.version_id = $2))",
    )
    .bind(etab)
    .bind(version_id)
    .fetch_all(conn)
    .await
    .map_err(db)
}

pub(crate) async fn derniere_ordonnance(
    conn: &mut PgConnection,
    etab: Uuid,
    pai_id: Uuid,
) -> Result<Option<NaiveDate>, EntDbError> {
    // Dernière ordonnance ou reconduction provisoire : jusqu'à quand le volet soins est couvert (migration 6414).
    sqlx::query_scalar("SELECT ent_san_pai_valide_jusqu($1, $2)")
        .bind(etab)
        .bind(pai_id)
        .fetch_one(conn)
        .await
        .map_err(db)
}

pub(crate) async fn eleve_majeur(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve_id: Uuid,
    j: NaiveDate,
) -> Result<bool, EntDbError> {
    sqlx::query_scalar("SELECT ent_internat_eleve_majeur($1, $2, $3)")
        .bind(etab)
        .bind(eleve_id)
        .bind(j)
        .fetch_one(conn)
        .await
        .map_err(db)
}

pub(crate) async fn nom_compte(conn: &mut PgConnection, user: Uuid) -> Result<String, EntDbError> {
    let n: Option<Option<String>> =
        sqlx::query_scalar("SELECT display_name FROM ent_user WHERE id = $1")
            .bind(user)
            .fetch_optional(conn)
            .await
            .map_err(db)?;
    let n = n
        .flatten()
        .map(|d| d.trim().chars().take(120).collect::<String>())
        .unwrap_or_default();
    Ok(if n.is_empty() {
        "Signataire".into()
    } else {
        n.replace(['\r', '\n'], " ")
    })
}

/// Titulaire de l'autorité parentale (lien actif), non visé par une interdiction en cours.
pub(crate) async fn est_titulaire(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve_id: Uuid,
    personne_id: Uuid,
) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_eleve_lien_actif l
                         WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND l.personne_id = $3
                           AND l.autorite_parentale
                           AND NOT EXISTS (SELECT 1 FROM ent_eleve_interdiction i
                                            WHERE i.etablissement_id = l.etablissement_id AND i.eleve_id = l.eleve_id
                                              AND i.levee_le IS NULL
                                              AND (i.au IS NULL OR i.au >= ent_aujourdhui_etab($1))
                                              AND i.personne_id IN (SELECT ent_internat_personne_chaine($1, l.personne_id))))",
    )
    .bind(etab)
    .bind(eleve_id)
    .bind(personne_id)
    .fetch_one(conn)
    .await
    .map_err(db)
}

/// Reprise rejouable des anciens PAI (SAN-193) écrits par l'ancien flux depuis la migration.
async fn reprendre(conn: &mut PgConnection, etab: Uuid) -> Result<(), EntDbError> {
    sqlx::query_scalar::<_, i32>("SELECT ent_san_pai_reprendre($1)")
        .bind(etab)
        .fetch_one(conn)
        .await
        .map_err(db)?;
    Ok(())
}

pub(crate) async fn medecin_a_signe(
    conn: &mut PgConnection,
    etab: Uuid,
    version_id: Uuid,
) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_san_pai_signature
                         WHERE etablissement_id = $1 AND version_id = $2 AND partie = 'medecin')",
    )
    .bind(etab)
    .bind(version_id)
    .fetch_one(conn)
    .await
    .map_err(db)
}

/// Volet soins suspendu pour l'un des dossiers (fiche d'urgence, R-S22).
pub(crate) async fn soins_suspendus_de(
    conn: &mut PgConnection,
    etab: Uuid,
    eleves: &[Uuid],
    j: NaiveDate,
) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_san_pai p
                          JOIN ent_san_pai_version v ON v.etablissement_id = p.etablissement_id AND v.pai_id = p.id
                                                    AND v.version = p.version_en_vigueur
                         WHERE p.etablissement_id = $1 AND p.eleve_id = ANY ($2) AND p.etat = 'en_vigueur'
                           AND (p.au IS NULL OR p.au >= $3) AND v.ordonnance_requise
                           AND COALESCE(ent_san_pai_valide_jusqu(p.etablissement_id, p.id), '-infinity'::date) < $3)",
    )
    .bind(etab)
    .bind(eleves)
    .bind(j)
    .fetch_one(conn)
    .await
    .map_err(db)
}

pub(crate) async fn evenement(
    conn: &mut PgConnection,
    etab: Uuid,
    type_name: &str,
    pai_id: Uuid,
    eleve_id: Uuid,
    payload: serde_json::Value,
    acteur: Option<Uuid>,
) -> Result<(), EntDbError> {
    use crate::outbox::Publier;
    use ent_events::{AggregateKind, MetierEventDraft};
    conn.publier(MetierEventDraft {
        etablissement_id: etab,
        type_name: type_name.to_string(),
        aggregate: AggregateKind::Infirmerie,
        aggregate_id: pai_id,
        eleve_id: Some(eleve_id),
        // Minimisation : identifiants, numéros de version et parties ; jamais un code de consigne ni un contenu.
        payload,
        actor_user_id: acteur.map(|a| a.to_string()),
    })
    .await?;
    Ok(())
}

/// Retire les consignes en vigueur tirées du PAI et, pour la version, publie ses consignes non suspendues (celles de
/// même code publiées par ailleurs sont remplacées : l'instruction reste, sa source devient le PAI).
async fn synchroniser_consignes(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve_id: Uuid,
    pai_id: Uuid,
    version_id: Option<Uuid>,
    acteur: Uuid,
    j: NaiveDate,
) -> Result<(), EntDbError> {
    let (a_publier, suspendus) = match version_id {
        Some(v) => (
            consignes_version(conn, etab, v).await?,
            codes_suspendus(conn, etab, v).await?,
        ),
        None => (Vec::new(), Vec::new()),
    };
    let a_publier: Vec<(String, Vec<String>)> = a_publier
        .into_iter()
        .filter(|(c, _)| !suspendus.contains(c))
        .collect();
    let codes: Vec<String> = a_publier.iter().map(|(c, _)| c.clone()).collect();
    let retirees: Vec<Uuid> = sqlx::query_scalar(
        "UPDATE ent_san_consigne SET retire_le = now(), retire_par = $5
          WHERE etablissement_id = $1 AND eleve_id = $2 AND retire_le IS NULL
            AND ((source = 'pai' AND source_ref = $3) OR code = ANY ($4))
          RETURNING id",
    )
    .bind(etab)
    .bind(eleve_id)
    .bind(pai_id)
    .bind(&codes)
    .bind(acteur)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    for id in retirees {
        s2c::evenement(
            conn,
            etab,
            s2c::types::CONSIGNE_RETIREE,
            id,
            Some(eleve_id),
            Some(acteur),
        )
        .await?;
    }
    for (code, audiences) in a_publier {
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_san_consigne (id, etablissement_id, eleve_id, code, source, source_ref, du, publie_par)
             VALUES ($1, $2, $3, $4, 'pai', $5, $6, $7)",
        )
        .bind(id)
        .bind(etab)
        .bind(eleve_id)
        .bind(&code)
        .bind(pai_id)
        .bind(j)
        .bind(acteur)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        for a in audiences {
            sqlx::query("INSERT INTO ent_san_consigne_audience (etablissement_id, consigne_id, audience) VALUES ($1, $2, $3)")
                .bind(etab)
                .bind(id)
                .bind(a)
                .execute(&mut *conn)
                .await
                .map_err(db)?;
        }
        s2c::evenement(
            conn,
            etab,
            s2c::types::CONSIGNE_PUBLIEE,
            id,
            Some(eleve_id),
            Some(acteur),
        )
        .await?;
    }
    Ok(())
}

impl PgEnt {
    async fn s3_soignant(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        fonctions: &[&str],
    ) -> Result<bool, EntDbError> {
        Ok(Role::parse(role).is_some_and(|r| r.is_staff())
            && s2c::soignant_du_cercle(conn, etab, acteur, fonctions).await?)
    }

    async fn s3_exiger_cercle(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<NaiveDate, EntDbError> {
        if !self
            .s3_soignant(conn, etab, acteur, role, &SOIGNANTS)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        exiger_n1(conn, etab).await?;
        jour(conn, etab).await
    }

    /// Qui lit ce PAI, et comment (hors transaction : les règles des familles et de la direction ont leur propre lecture).
    async fn s3_lecture(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Lecture, EntDbError> {
        let r = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let cercle = self
                .s3_soignant(&mut tx, etab, acteur, role, &SOIGNANTS)
                .await?;
            exiger_n1(&mut tx, etab).await?;
            tx.commit().await.map_err(db)?;
            if cercle {
                return Ok(Lecture::Cercle);
            }
        }
        match r {
            Role::Direction
                if self
                    .vue_organisation_pai(etab, acteur, role, eleve_id)
                    .await? =>
            {
                self.exiger_eleve_visible(etab, acteur, role, eleve_id)
                    .await?;
                Ok(Lecture::Organisation)
            }
            Role::Parent if self.famille_sante_autorisee(etab, acteur, eleve_id).await? => {
                let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
                let p: Option<Uuid> = sqlx::query_scalar(
                    "SELECT personne_id FROM ent_eleve_lien_actif
                      WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3 AND autorite_parentale
                      ORDER BY personne_id LIMIT 1",
                )
                .bind(etab)
                .bind(eleve_id)
                .bind(acteur)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
                tx.commit().await.map_err(db)?;
                p.map(Lecture::Titulaire).ok_or(EntDbError::Forbidden)
            }
            Role::Eleve if self.eleve_id_for_compte(etab, acteur).await? == Some(eleve_id) => {
                Ok(Lecture::Eleve)
            }
            _ => Err(EntDbError::Forbidden),
        }
    }

    async fn s3_eleve_du_pai(&self, etab: Uuid, pai_id: Uuid) -> Result<Uuid, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e: Option<Uuid> = sqlx::query_scalar(
            "SELECT eleve_id FROM ent_san_pai WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(pai_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        e.ok_or_else(introuvable)
    }

    async fn s3_vue(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        pai_id: Uuid,
        lecture: Lecture,
        acteur: Uuid,
        j: NaiveDate,
    ) -> Result<PaiVue, EntDbError> {
        let p = pai_ligne(conn, etab, pai_id, false).await?;
        let majeur = eleve_majeur(conn, etab, p.eleve_id, j).await?;
        let cercle = lecture == Lecture::Cercle;
        let mut vues = Vec::new();
        let mut ordonnance_requise = false;
        for v in versions(conn, etab, pai_id).await? {
            if !cercle
                && (v.abandonnee_le.is_some()
                    || (v.statut() == "a_signer" && !medecin_a_signe(conn, etab, v.id).await?))
            {
                continue;
            }
            let consignes = consignes_version(conn, etab, v.id).await?;
            let suspendus = codes_suspendus(conn, etab, v.id).await?;
            let attendue = regles::empreinte(&regles::canonique(
                pai_id,
                v.version,
                &v.sorties,
                v.ordonnance_requise,
                &consignes,
                v.instantane_id,
                v.medecin_externe,
            ));
            let sig: Vec<(String, String, DateTime<Utc>, String, Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
                "SELECT partie, mode, signe_le, signataire_nom, signataire_user_id, personne_id FROM ent_san_pai_signature
                  WHERE etablissement_id = $1 AND version_id = $2 ORDER BY signe_le, partie",
            )
            .bind(etab)
            .bind(v.id)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
            let parties: Vec<&str> = sig.iter().map(|s| s.0.as_str()).collect();
            let manquantes = if v.statut() == "a_signer" {
                regles::parties_manquantes(&parties, majeur)
            } else {
                vec![]
            };
            if v.statut() == "en_vigueur" {
                ordonnance_requise = v.ordonnance_requise;
            }
            let signatures = sig
                .iter()
                .map(|(partie, mode, signe_le, nom, user, personne)| {
                    let moi = *user == Some(acteur)
                        && (mode == "compte" || mode == "reprise")
                        && match lecture {
                            Lecture::Titulaire(pid) => {
                                partie == "titulaire" && personne.is_none_or(|x| x == pid)
                            }
                            Lecture::Eleve => partie == "eleve",
                            Lecture::Organisation => partie == "chef",
                            Lecture::Cercle => true,
                        };
                    SignatureVue {
                        partie: partie.clone(),
                        mode: mode.clone(),
                        signe_le: *signe_le,
                        signataire_nom: (cercle || moi).then(|| nom.clone()),
                        moi,
                    }
                })
                .collect();
            vues.push(VersionVue {
                version: v.version,
                statut: v.statut(),
                sorties: v.sorties.clone(),
                ordonnance_requise: v.ordonnance_requise,
                medecin_externe: v.medecin_externe,
                reprise: p.origine == "reprise" && v.version == 1,
                consignes: consignes
                    .into_iter()
                    .map(|(code, audiences)| ConsigneVersionVue {
                        libelle: du_catalogue(&code).map(|e| e.libelle).unwrap_or("Consigne"),
                        suspendue: lecture
                            .voit_oppositions()
                            .then(|| suspendus.contains(&code)),
                        code,
                        audiences,
                    })
                    .collect(),
                empreinte_verifiee: attendue == v.empreinte,
                empreinte: v.empreinte,
                cree_le: v.cree_le,
                signatures,
                manquantes,
            });
        }
        let oppositions = if lecture.voit_oppositions() {
            let o: Vec<(Uuid, i32, Uuid, NaiveDate, Vec<String>, Option<String>, Option<DateTime<Utc>>)> = sqlx::query_as(
                "SELECT o.id, v.version, o.personne_id, o.recue_le, o.consignes_contestees, o.decision, o.decide_le
                   FROM ent_san_pai_opposition o
                   JOIN ent_san_pai_version v ON v.etablissement_id = o.etablissement_id AND v.id = o.version_id
                  WHERE o.etablissement_id = $1 AND v.pai_id = $2 ORDER BY o.cree_le",
            )
            .bind(etab)
            .bind(pai_id)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
            Some(
                o.into_iter()
                    .map(
                        |(
                            id,
                            version,
                            personne_id,
                            recue_le,
                            consignes_contestees,
                            decision,
                            decide_le,
                        )| OppositionVue {
                            id,
                            version,
                            personne_id,
                            recue_le,
                            consignes_contestees,
                            decision,
                            decide_le,
                        },
                    )
                    .collect(),
            )
        } else {
            None
        };
        let couvert_jusqu = derniere_ordonnance(conn, etab, pai_id).await?;
        Ok(PaiVue {
            id: p.id,
            eleve_id: p.eleve_id,
            soins_suspendus: p.etat == "en_vigueur"
                && p.au.is_none_or(|a| a >= j)
                && regles::soins_suspendus(ordonnance_requise, couvert_jusqu, j),
            etat: p.etat,
            origine: p.origine,
            version_en_vigueur: p.version_en_vigueur,
            du: p.du,
            au: p.au,
            echeance: p.echeance,
            lecture: lecture.code(),
            couvert_jusqu,
            versions: vues,
            oppositions,
            formations: if cercle {
                Some(renouvellement::formations_vue(conn, etab, pai_id, j).await?)
            } else {
                None
            },
            reconductions: if cercle {
                Some(renouvellement::reconductions_vue(conn, etab, pai_id).await?)
            } else {
                None
            },
        })
    }

    async fn s3_tracer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
        lecture: Lecture,
    ) -> Result<(), EntDbError> {
        let categorie = if lecture == Lecture::Organisation {
            "pai_organisation"
        } else {
            "pai"
        };
        self.tracer_acces_sante(etab, acteur, role, Some(eleve_id), categorie)
            .await
    }

    /// Lire le PAI v2 d'un élève (SAN-182, SAN-192) : le sien, sinon celui d'une fiche fusionnée dans la sienne.
    pub async fn sante_pai_v2_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Option<PaiVue>, EntDbError> {
        let lecture = self.s3_lecture(etab, acteur, role, eleve_id).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let j = jour(&mut tx, etab).await?;
        let dossiers = s2c::dossiers_de(&mut tx, etab, eleve_id).await?;
        let id: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_san_pai WHERE etablissement_id = $1 AND eleve_id = ANY ($2) AND ($4 OR etat <> 'retire')
              ORDER BY (eleve_id = $3) DESC, (etat <> 'retire') DESC, cree_le DESC LIMIT 1",
        )
        .bind(etab)
        .bind(&dossiers)
        .bind(eleve_id)
        .bind(lecture == Lecture::Cercle)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let vue = match id {
            Some(id) => Some(self.s3_vue(&mut tx, etab, id, lecture, acteur, j).await?),
            None => None,
        };
        tx.commit().await.map_err(db)?;
        self.s3_tracer(etab, acteur, role, eleve_id, lecture)
            .await?;
        Ok(vue)
    }

    async fn s3_relire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        pai_id: Uuid,
        eleve_id: Uuid,
    ) -> Result<PaiVue, EntDbError> {
        let lecture = self.s3_lecture(etab, acteur, role, eleve_id).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let j = jour(&mut tx, etab).await?;
        let v = self
            .s3_vue(&mut tx, etab, pai_id, lecture, acteur, j)
            .await?;
        tx.commit().await.map_err(db)?;
        self.s3_tracer(etab, acteur, role, eleve_id, lecture)
            .await?;
        Ok(v)
    }

    /// Ouvrir le PAI d'un élève au registre (SAN-170/171 pour la partie N-1) : cercle de soins ; un PAI par élève.
    pub async fn sante_pai_creer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        c: CreerPai,
    ) -> Result<PaiVue, EntDbError> {
        if !ORIGINES.contains(&c.origine.as_str()) {
            return Err(invalide(
                "Origine : demande de la famille, proposition ou autre établissement.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let j = self.s3_exiger_cercle(&mut tx, etab, acteur, role).await?;
        // Un ancien PAI écrit depuis la migration entre d'abord au registre : jamais deux PAI vivants pour un élève.
        reprendre(&mut tx, etab).await?;
        let existe: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2)",
        )
        .bind(etab)
        .bind(c.eleve_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !existe {
            return Err(introuvable());
        }
        if c.echeance.is_some_and(|e| e < j) {
            return Err(invalide("L'échéance de renouvellement est déjà passée."));
        }
        let id = Uuid::new_v4();
        let r = sqlx::query(
            "INSERT INTO ent_san_pai (id, etablissement_id, eleve_id, etat, origine, echeance, cree_par)
             VALUES ($1, $2, $3, 'en_preparation', $4, $5, $6)",
        )
        .bind(id)
        .bind(etab)
        .bind(c.eleve_id)
        .bind(&c.origine)
        .bind(c.echeance)
        .bind(acteur)
        .execute(&mut *tx)
        .await;
        if let Err(sqlx::Error::Database(d)) = &r {
            if d.is_unique_violation() {
                return Err(conflit(
                    "Cet élève a déjà un PAI : créez-en une nouvelle version (un PAI par élève).",
                ));
            }
        }
        r.map_err(db)?;
        evenement(
            &mut tx,
            etab,
            types::PAI_CREE,
            id,
            c.eleve_id,
            serde_json::json!({ "id": id }),
            Some(acteur),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.s3_relire(etab, acteur, role, id, c.eleve_id).await
    }

    /// Nouvelle version (SAN-181, partie N-1) : figée dès sa création ; l'éventuelle version encore à signer est
    /// abandonnée (ses signatures portaient sur autre chose) ; la version en vigueur le reste jusqu'aux signatures.
    pub async fn sante_pai_version_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        pai_id: Uuid,
        n: NouvelleVersion,
    ) -> Result<PaiVue, EntDbError> {
        if !SORTIES.contains(&n.sorties.as_str()) {
            return Err(invalide(
                "Sorties : avec nuitée, sans nuitée ou avec conditions.",
            ));
        }
        let consignes = regles::consignes_de_version(&n.consignes).map_err(invalide)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s3_exiger_cercle(&mut tx, etab, acteur, role).await?;
        let p = pai_ligne(&mut tx, etab, pai_id, true).await?;
        if p.etat == "retire" {
            return Err(conflit("PAI retiré : ouvrez-en un nouveau."));
        }
        sqlx::query(
            "UPDATE ent_san_pai_version SET abandonnee_le = now()
              WHERE etablissement_id = $1 AND pai_id = $2 AND en_vigueur_le IS NULL AND abandonnee_le IS NULL",
        )
        .bind(etab)
        .bind(pai_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let numero: i32 = sqlx::query_scalar(
            "SELECT COALESCE(max(version), 0) + 1 FROM ent_san_pai_version WHERE etablissement_id = $1 AND pai_id = $2",
        )
        .bind(etab)
        .bind(pai_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let empreinte = regles::empreinte(&regles::canonique(
            pai_id,
            numero,
            &n.sorties,
            n.ordonnance_requise,
            &consignes,
            None,
            n.medecin_externe,
        ));
        let vid = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_san_pai_version (id, etablissement_id, pai_id, version, sorties, ordonnance_requise,
                                              medecin_externe, empreinte, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(vid)
        .bind(etab)
        .bind(pai_id)
        .bind(numero)
        .bind(&n.sorties)
        .bind(n.ordonnance_requise)
        .bind(n.medecin_externe)
        .bind(&empreinte)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for (code, audiences) in &consignes {
            sqlx::query(
                "INSERT INTO ent_san_pai_version_consigne (etablissement_id, version_id, code, audiences)
                 VALUES ($1, $2, $3, $4)",
            )
            .bind(etab)
            .bind(vid)
            .bind(code)
            .bind(audiences)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        evenement(
            &mut tx,
            etab,
            types::PAI_VERSION_CREEE,
            pai_id,
            p.eleve_id,
            serde_json::json!({ "id": pai_id, "version": numero }),
            Some(acteur),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.s3_relire(etab, acteur, role, pai_id, p.eleve_id).await
    }

    /// Signer une version (SAN-173 à 178) : la partie se déduit du lecteur et de son rôle ; un document signé hors
    /// ScolIA est consigné par le cercle (CS-26). Mise en vigueur automatique quand les signatures minimales sont
    /// réunies (SAN-180) ; la signature du médecin avise les titulaires (CS-02).
    pub async fn sante_pai_signer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        pai_id: Uuid,
        s: SignerPai,
    ) -> Result<PaiVue, EntDbError> {
        if !PARTIES.contains(&s.partie.as_str()) {
            return Err(invalide("Partie inconnue."));
        }
        let eleve_id = self.s3_eleve_du_pai(etab, pai_id).await?;
        let r = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let document = s.date_document.is_some();
        // Règles relationnelles hors transaction (familles, direction, élève).
        let mut personne: Option<Uuid> = None;
        if !document {
            match (s.partie.as_str(), r) {
                ("titulaire", Role::Parent) => {
                    match self.s3_lecture(etab, acteur, role, eleve_id).await? {
                        Lecture::Titulaire(p) => personne = Some(p),
                        _ => return Err(EntDbError::Forbidden),
                    }
                }
                ("eleve", Role::Eleve) | ("chef", Role::Direction) => {
                    let l = self.s3_lecture(etab, acteur, role, eleve_id).await?;
                    if !matches!(
                        (s.partie.as_str(), l),
                        ("eleve", Lecture::Eleve) | ("chef", Lecture::Organisation)
                    ) {
                        return Err(EntDbError::Forbidden);
                    }
                }
                ("medecin" | "infirmier", _) => {}
                _ => return Err(EntDbError::Forbidden),
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_n1(&mut tx, etab).await?;
        let j = jour(&mut tx, etab).await?;
        let (mode, nom) = if document {
            // Consigné d'après le document signé : cercle de soins seulement.
            if !self
                .s3_soignant(&mut tx, etab, acteur, role, &SOIGNANTS)
                .await?
                || s.partie == "chef"
                || s.partie == "infirmier"
            {
                return Err(EntDbError::Forbidden);
            }
            if s.date_document.is_some_and(|d| d > j) {
                return Err(invalide(
                    "Le document signé ne peut pas être daté de demain.",
                ));
            }
            let nom = s.signataire_nom.as_deref().unwrap_or("").trim().to_string();
            if !texte_ligne(&nom, 1, 120) {
                return Err(invalide(
                    "Nom du signataire : une ligne, 120 caractères au plus.",
                ));
            }
            if s.partie == "titulaire" {
                let pid = s
                    .personne_id
                    .ok_or(invalide("Indiquez le titulaire qui a signé."))?;
                if !est_titulaire(&mut tx, etab, eleve_id, pid).await? {
                    return Err(invalide(
                        "Cette personne n'est pas titulaire de l'autorité parentale.",
                    ));
                }
                personne = Some(pid);
            }
            ("document", nom)
        } else {
            let ok = match s.partie.as_str() {
                "medecin" => {
                    self.s3_soignant(&mut tx, etab, acteur, role, &["medecin"])
                        .await?
                }
                "infirmier" => {
                    self.s3_soignant(&mut tx, etab, acteur, role, &INFIRMERIE)
                        .await?
                }
                _ => true,
            };
            if !ok {
                return Err(EntDbError::Forbidden);
            }
            ("compte", nom_compte(&mut tx, acteur).await?)
        };
        let p = pai_ligne(&mut tx, etab, pai_id, true).await?;
        if p.etat == "retire" {
            return Err(conflit("PAI retiré."));
        }
        let v: VersionLigne = sqlx::query_as(&format!(
            "SELECT {COLONNES_VERSION} FROM ent_san_pai_version WHERE etablissement_id = $1 AND pai_id = $2 AND version = $3"
        ))
        .bind(etab)
        .bind(pai_id)
        .bind(s.version)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if !v.ouverte() {
            return Err(conflit(
                "Cette version n'est plus à signer : lisez la version actuelle.",
            ));
        }
        if v.empreinte != s.empreinte.trim().to_ascii_lowercase() {
            return Err(conflit(
                "Le PAI a changé depuis votre lecture : relisez-le avant de signer.",
            ));
        }
        // Contre-revue S3a (constat 5) : la signature d'un médecin consignée d'après un document n'existe que pour une
        // version déclarée « médecin externe » (CS-26).
        if mode == "document" && s.partie == "medecin" && !v.medecin_externe {
            return Err(invalide(
                "Cette version n'est pas déclarée signée par un médecin externe.",
            ));
        }
        // Contre-revue S3a (constat 7) : les autres parties signent ce que le médecin a signé (§10.6 : rédaction et
        // signature du médecin, puis les autres signatures).
        if !matches!(s.partie.as_str(), "medecin" | "infirmier")
            && !medecin_a_signe(&mut tx, etab, v.id).await?
        {
            return Err(conflit("Le médecin n'a pas encore signé cette version."));
        }
        let ins = sqlx::query(
            "INSERT INTO ent_san_pai_signature (id, etablissement_id, version_id, partie, personne_id, signataire_user_id,
                                                signataire_nom, mode, date_document, empreinte)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(v.id)
        .bind(&s.partie)
        .bind(personne)
        .bind(acteur)
        .bind(&nom)
        .bind(mode)
        .bind(s.date_document)
        .bind(&v.empreinte)
        .execute(&mut *tx)
        .await;
        if let Err(sqlx::Error::Database(d)) = &ins {
            if d.is_unique_violation() {
                return Err(conflit(
                    "Cette signature est déjà enregistrée pour cette version.",
                ));
            }
        }
        ins.map_err(db)?;
        evenement(&mut tx, etab, types::PAI_SIGNE, pai_id, eleve_id,
                  serde_json::json!({ "id": pai_id, "version": v.version, "partie": s.partie, "mode": mode }),
                  Some(acteur)).await?;
        if v.en_vigueur_le.is_none() {
            let parties: Vec<String> = sqlx::query_scalar(
                "SELECT DISTINCT partie FROM ent_san_pai_signature WHERE etablissement_id = $1 AND version_id = $2",
            )
            .bind(etab)
            .bind(v.id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let parties: Vec<&str> = parties.iter().map(String::as_str).collect();
            let majeur = eleve_majeur(&mut tx, etab, eleve_id, j).await?;
            if regles::parties_manquantes(&parties, majeur).is_empty() {
                self.s3_mettre_en_vigueur(&mut tx, etab, &p, &v, acteur, j)
                    .await?;
            } else if s.partie == "medecin" {
                aviser_a_signer(&mut tx, etab, eleve_id, v.id, j).await?;
            }
        }
        tx.commit().await.map_err(db)?;
        self.s3_relire(etab, acteur, role, pai_id, eleve_id).await
    }

    async fn s3_mettre_en_vigueur(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        p: &PaiLigne,
        v: &VersionLigne,
        acteur: Uuid,
        j: NaiveDate,
    ) -> Result<(), EntDbError> {
        sqlx::query(
            "UPDATE ent_san_pai_version SET remplacee_le = now()
              WHERE etablissement_id = $1 AND pai_id = $2 AND en_vigueur_le IS NOT NULL AND remplacee_le IS NULL",
        )
        .bind(etab)
        .bind(p.id)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        sqlx::query("UPDATE ent_san_pai_version SET en_vigueur_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(v.id)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
        sqlx::query(
            "UPDATE ent_san_pai SET etat = 'en_vigueur', version_en_vigueur = $3, du = COALESCE(du, $4)
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(p.id)
        .bind(v.version)
        .bind(j)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        synchroniser_consignes(conn, etab, p.eleve_id, p.id, Some(v.id), acteur, j).await?;
        evenement(
            conn,
            etab,
            types::PAI_EN_VIGUEUR,
            p.id,
            p.eleve_id,
            serde_json::json!({ "id": p.id, "version": v.version }),
            Some(acteur),
        )
        .await
    }

    /// Enregistrer l'opposition écrite d'un titulaire (SAN-179, R-S49, CS-03) : mesures non urgentes contestées
    /// suspendues jusqu'à la décision ; transmise (événement) au médecin et à la direction, qui la lisent au registre.
    pub async fn sante_pai_opposition_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        pai_id: Uuid,
        o: Opposer,
    ) -> Result<PaiVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let j = self.s3_exiger_cercle(&mut tx, etab, acteur, role).await?;
        if o.recue_le > j {
            return Err(invalide("L'opposition ne peut pas être datée de demain."));
        }
        let p = pai_ligne(&mut tx, etab, pai_id, true).await?;
        if p.etat == "retire" {
            return Err(conflit("PAI retiré."));
        }
        if !est_titulaire(&mut tx, etab, p.eleve_id, o.personne_id).await? {
            return Err(invalide(
                "Cette personne n'est pas titulaire de l'autorité parentale.",
            ));
        }
        let v: VersionLigne = sqlx::query_as(&format!(
            "SELECT {COLONNES_VERSION} FROM ent_san_pai_version WHERE etablissement_id = $1 AND pai_id = $2 AND version = $3"
        ))
        .bind(etab)
        .bind(pai_id)
        .bind(o.version)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if !v.ouverte() {
            return Err(conflit(
                "Cette version n'est plus ni en vigueur ni à signer.",
            ));
        }
        let codes: Vec<String> = consignes_version(&mut tx, etab, v.id)
            .await?
            .into_iter()
            .map(|(c, _)| c)
            .collect();
        let contestees = regles::contestation(&codes, &o.consignes_contestees).map_err(invalide)?;
        let r = sqlx::query(
            "INSERT INTO ent_san_pai_opposition (id, etablissement_id, version_id, personne_id, recue_le,
                                                 consignes_contestees, enregistree_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(v.id)
        .bind(o.personne_id)
        .bind(o.recue_le)
        .bind(&contestees)
        .bind(acteur)
        .execute(&mut *tx)
        .await;
        if let Err(sqlx::Error::Database(d)) = &r {
            if d.is_unique_violation() {
                return Err(conflit(
                    "Une opposition de ce titulaire est déjà ouverte sur cette version.",
                ));
            }
        }
        r.map_err(db)?;
        if v.en_vigueur_le.is_some() && !contestees.is_empty() {
            synchroniser_consignes(&mut tx, etab, p.eleve_id, pai_id, Some(v.id), acteur, j)
                .await?;
        }
        evenement(
            &mut tx,
            etab,
            types::PAI_OPPOSITION,
            pai_id,
            p.eleve_id,
            serde_json::json!({ "id": pai_id, "version": v.version }),
            Some(acteur),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.s3_relire(etab, acteur, role, pai_id, p.eleve_id).await
    }

    /// Décision sur une opposition (R-S49) : médecin du cercle ou direction qui gère l'accompagnement de l'élève.
    /// Mesures maintenues ou opposition retirée : les mesures sont publiées ; abandonnées : elles restent suspendues
    /// et le médecin prépare une nouvelle version.
    pub async fn sante_pai_opposition_decider_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        pai_id: Uuid,
        opposition_id: Uuid,
        decision: &str,
    ) -> Result<PaiVue, EntDbError> {
        if !DECISIONS.contains(&decision) {
            return Err(invalide(
                "Décision : mesures maintenues, mesures abandonnées ou opposition retirée.",
            ));
        }
        let eleve_id = self.s3_eleve_du_pai(etab, pai_id).await?;
        let lecture = self.s3_lecture(etab, acteur, role, eleve_id).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let medecin = self
            .s3_soignant(&mut tx, etab, acteur, role, &["medecin"])
            .await?;
        if !(medecin || lecture == Lecture::Organisation) {
            return Err(EntDbError::Forbidden);
        }
        exiger_n1(&mut tx, etab).await?;
        let j = jour(&mut tx, etab).await?;
        let p = pai_ligne(&mut tx, etab, pai_id, true).await?;
        let v: Option<(Uuid, bool)> = sqlx::query_as(
            "UPDATE ent_san_pai_opposition o SET decision = $4, decide_le = now(), decide_par = $5
               FROM ent_san_pai_version v
              WHERE o.etablissement_id = $1 AND o.id = $3 AND o.decision IS NULL
                AND v.etablissement_id = o.etablissement_id AND v.id = o.version_id AND v.pai_id = $2
             RETURNING v.id, true",
        )
        .bind(etab)
        .bind(pai_id)
        .bind(opposition_id)
        .bind(decision)
        .bind(acteur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        // Une opposition reste décidable après le remplacement de sa version : elle suspend les mesures contestées
        // de toute version du PAI tant qu'elle est ouverte (constat 1) ; on resynchronise la version en vigueur.
        v.ok_or(conflit("Opposition introuvable ou déjà décidée."))?;
        if p.etat == "retire" {
            return Err(conflit("PAI retiré."));
        }
        if p.etat == "en_vigueur" {
            let courante: Uuid = sqlx::query_scalar(
                "SELECT id FROM ent_san_pai_version WHERE etablissement_id = $1 AND pai_id = $2 AND version = $3",
            )
            .bind(etab)
            .bind(pai_id)
            .bind(p.version_en_vigueur)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            synchroniser_consignes(&mut tx, etab, p.eleve_id, pai_id, Some(courante), acteur, j)
                .await?;
        }
        evenement(
            &mut tx,
            etab,
            types::PAI_OPPOSITION_DECIDEE,
            pai_id,
            p.eleve_id,
            serde_json::json!({ "id": pai_id, "decision": decision }),
            Some(acteur),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.s3_relire(etab, acteur, role, pai_id, p.eleve_id).await
    }

    /// Enregistrer l'ordonnance du PAI et son échéance (SAN-186, partie N-1) : la pièce va au pli ; ici, dates seules.
    pub async fn sante_pai_ordonnance_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        pai_id: Uuid,
        o: EnregistrerOrdonnance,
    ) -> Result<PaiVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let j = self.s3_exiger_cercle(&mut tx, etab, acteur, role).await?;
        if o.recue_le > j || o.echeance < o.recue_le {
            return Err(invalide(
                "Dates : reçue au plus tard aujourd'hui, échéance après la réception.",
            ));
        }
        if o.echeance > o.recue_le + Duration::days(366) {
            return Err(invalide("Une ordonnance de PAI vaut un an au plus."));
        }
        let p = pai_ligne(&mut tx, etab, pai_id, true).await?;
        if p.etat == "retire" {
            return Err(conflit("PAI retiré."));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_san_pai_ordonnance (id, etablissement_id, pai_id, recue_le, echeance, saisie_par)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(id)
        .bind(etab)
        .bind(pai_id)
        .bind(o.recue_le)
        .bind(o.echeance)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        evenement(
            &mut tx,
            etab,
            types::ORDONNANCE_ENREGISTREE,
            pai_id,
            p.eleve_id,
            serde_json::json!({ "id": pai_id, "echeance": o.echeance.to_string() }),
            Some(acteur),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.s3_relire(etab, acteur, role, pai_id, p.eleve_id).await
    }

    /// Retirer un PAI (SAN-183 ★) : motif codé ; version ouverte abandonnée ; consignes tirées du PAI retirées.
    pub async fn sante_pai_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        pai_id: Uuid,
        motif: &str,
    ) -> Result<PaiVue, EntDbError> {
        if !MOTIFS_RETRAIT.contains(&motif) {
            return Err(invalide(
                "Motif : fin de besoin, départ de l'élève ou erreur de saisie.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let j = self.s3_exiger_cercle(&mut tx, etab, acteur, role).await?;
        // SAN-183 (★) : le médecin ou l'infirmier titulaire du poste, pas la remplaçante (contre-revue S3a, constat 6).
        if !self
            .s3_soignant(&mut tx, etab, acteur, role, &["infirmier", "medecin"])
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let p = pai_ligne(&mut tx, etab, pai_id, true).await?;
        if p.etat == "retire" {
            return Err(conflit("PAI déjà retiré."));
        }
        sqlx::query(
            "UPDATE ent_san_pai_version SET abandonnee_le = now()
              WHERE etablissement_id = $1 AND pai_id = $2 AND en_vigueur_le IS NULL AND abandonnee_le IS NULL",
        )
        .bind(etab)
        .bind(pai_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "UPDATE ent_san_pai SET etat = 'retire', retire_le = now(), retire_par = $3, motif_retrait = $4
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(pai_id)
        .bind(acteur)
        .bind(motif)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        synchroniser_consignes(&mut tx, etab, p.eleve_id, pai_id, None, acteur, j).await?;
        evenement(
            &mut tx,
            etab,
            types::PAI_RETIRE,
            pai_id,
            p.eleve_id,
            serde_json::json!({ "id": pai_id, "motif": motif }),
            Some(acteur),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.s3_relire(etab, acteur, role, pai_id, p.eleve_id).await
    }

    /// Registre des PAI (SAN-190) : existence, dates, versions, signatures attendues, ordonnances, oppositions,
    /// reprises à régulariser. Cercle de soins ; tracé.
    pub async fn sante_pai_registre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        retires: bool,
    ) -> Result<Vec<LigneRegistre>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let j = self.s3_exiger_cercle(&mut tx, etab, acteur, role).await?;
        reprendre(&mut tx, etab).await?;
        let mut l: Vec<LigneRegistre> = sqlx::query_as(
            "SELECT p.id, p.eleve_id, e.nom, e.prenom, e.classe, p.etat, p.origine, p.version_en_vigueur,
                    (SELECT v.version FROM ent_san_pai_version v
                      WHERE v.etablissement_id = p.etablissement_id AND v.pai_id = p.id
                        AND v.en_vigueur_le IS NULL AND v.abandonnee_le IS NULL) AS version_a_signer,
                    p.du, p.au, p.echeance,
                    COALESCE((SELECT v.ordonnance_requise FROM ent_san_pai_version v
                               WHERE v.etablissement_id = p.etablissement_id AND v.pai_id = p.id
                                 AND v.version = p.version_en_vigueur), false) AS ordonnance_requise,
                    ent_san_pai_valide_jusqu(p.etablissement_id, p.id) AS couvert_jusqu,
                    (SELECT count(*) FROM ent_san_pai_opposition o
                       JOIN ent_san_pai_version v ON v.etablissement_id = o.etablissement_id AND v.id = o.version_id
                      WHERE o.etablissement_id = p.etablissement_id AND v.pai_id = p.id AND o.decision IS NULL
                        AND p.etat <> 'retire') AS oppositions_ouvertes,
                    (p.etat <> 'retire' AND EXISTS (SELECT 1 FROM ent_san_pai_version v
                      WHERE v.etablissement_id = p.etablissement_id AND v.pai_id = p.id
                        AND v.version = p.version_en_vigueur AND v.sorties = 'a_preciser')) AS a_regulariser
               FROM ent_san_pai p
               JOIN ent_eleve e ON e.etablissement_id = p.etablissement_id AND e.id = p.eleve_id
              WHERE p.etablissement_id = $1 AND ($2 OR p.etat <> 'retire')
              ORDER BY e.nom, e.prenom, p.cree_le",
        )
        .bind(etab)
        .bind(retires)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        for x in &mut l {
            x.soins_suspendus = x.etat == "en_vigueur"
                && regles::soins_suspendus(x.ordonnance_requise, x.couvert_jusqu, j);
        }
        self.tracer_acces_sante(etab, acteur, role, None, "pai")
            .await?;
        Ok(l)
    }

    /// Passage quotidien (SAN-187, CS-22) : PAI en vigueur dont l'ordonnance requise est échue ou absente ; la famille
    /// est avisée (U0) et l'événement « volet soins suspendu » est émis, une fois par échéance. Hors N-1 : rien.
    pub async fn sante_pai_ordonnances_echues_au(
        &self,
        etab: Uuid,
        j: NaiveDate,
    ) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        match exiger_n1(&mut tx, etab).await {
            Ok(()) => {}
            Err(EntDbError::Refus(..)) => return Ok(0),
            Err(e) => return Err(e),
        }
        let l: Vec<(Uuid, Uuid, NaiveDate, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT p.id, p.eleve_id, p.du,
                    ent_san_pai_valide_jusqu(p.etablissement_id, p.id)
               FROM ent_san_pai p
               JOIN ent_san_pai_version v ON v.etablissement_id = p.etablissement_id AND v.pai_id = p.id
                                         AND v.version = p.version_en_vigueur
              WHERE p.etablissement_id = $1 AND p.etat = 'en_vigueur' AND (p.au IS NULL OR p.au >= $2)
                AND v.ordonnance_requise
              ORDER BY p.id",
        )
        .bind(etab)
        .bind(j)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let maintenant: DateTime<Utc> = crate::sante_s2::maintenant(&mut tx).await?;
        let mut n = 0;
        for (id, eleve_id, du, echeance) in l {
            if !regles::soins_suspendus(true, echeance, j) {
                continue;
            }
            let depuis = echeance.map(|e| e + Duration::days(1)).unwrap_or(du);
            let cle = format!(
                "san:pai:{id}:ordonnance:{}",
                echeance.map(|e| e.to_string()).unwrap_or("aucune".into())
            );
            let deja: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_metier_event WHERE etablissement_id = $1 AND type = $2
                                  AND aggregate_id = $3 AND payload->>'cle' = $4)",
            )
            .bind(etab)
            .bind(types::PAI_SOINS_SUSPENDUS)
            .bind(id)
            .bind(&cle)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if deja {
                continue;
            }
            evenement(
                &mut tx,
                etab,
                types::PAI_SOINS_SUSPENDUS,
                id,
                eleve_id,
                serde_json::json!({ "id": id, "cle": cle }),
                None,
            )
            .await?;
            n += 1;
            let r = aviser(
                &mut tx,
                DemandeAvis {
                    etablissement_id: etab,
                    nature: &PAI_ORDONNANCE_ECHUE,
                    eleve_id: Some(eleve_id),
                    cle,
                    parametres: vec![("jour", ValeurParam::Jour(depuis))],
                    emetteur_brique: Some("sante"),
                    source_type: "sante_pai".into(),
                    source_id: Some(id),
                    cause_event_id: None,
                    effet_le: maintenant,
                    urgence_plus: None,
                    delai_min: None,
                },
            )
            .await;
            match r {
                Ok(_) => {}
                Err(RefusAvis::Base(e)) => return Err(db(e)),
                Err(e) => {
                    tracing::debug!(%etab, %id, "ordonnance du PAI échue : avis non émis ({e})")
                }
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }
}

/// Avis « PAI à signer » aux titulaires (et à l'élève majeur) quand le médecin a signé une version (CS-02).
async fn aviser_a_signer(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve_id: Uuid,
    version_id: Uuid,
    j: NaiveDate,
) -> Result<(), EntDbError> {
    let maintenant: DateTime<Utc> = crate::sante_s2::maintenant(conn).await?;
    let r = aviser(
        conn,
        DemandeAvis {
            etablissement_id: etab,
            nature: &PAI_A_SIGNER,
            eleve_id: Some(eleve_id),
            cle: format!("san:pai:{version_id}:a_signer"),
            parametres: vec![("jour", ValeurParam::Jour(j))],
            emetteur_brique: Some("sante"),
            source_type: "sante_pai".into(),
            source_id: Some(version_id),
            cause_event_id: None,
            effet_le: maintenant,
            urgence_plus: None,
            delai_min: None,
        },
    )
    .await;
    match r {
        Ok(_) => Ok(()),
        Err(RefusAvis::Base(e)) => Err(db(e)),
        Err(e) => {
            tracing::warn!(%etab, %version_id, "PAI à signer : avis non émis ({e})");
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::regles::*;
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn canonique_stable_et_ordonne() {
        let id = Uuid::nil();
        let a = canonique(
            id,
            2,
            "sans_nuitee",
            true,
            &[
                (
                    "repas_sans_lait".into(),
                    vec!["sorties".into(), "restauration".into()],
                ),
                ("ascenseur".into(), vec!["professeurs".into()]),
            ],
            None,
            false,
        );
        let b = canonique(
            id,
            2,
            "sans_nuitee",
            true,
            &[
                ("ascenseur".into(), vec!["professeurs".into()]),
                (
                    "repas_sans_lait".into(),
                    vec!["restauration".into(), "sorties".into()],
                ),
            ],
            None,
            false,
        );
        assert_eq!(a, b);
        assert_eq!(
            a,
            format!(
                "pai-v2|{id}|2|sorties=sans_nuitee|ordonnance=1|consignes=ascenseur:professeurs;\
                               repas_sans_lait:restauration+sorties|contenu=-|externe=0"
            )
        );
        assert_eq!(empreinte(&a).len(), 64);
        assert_ne!(
            empreinte(&a),
            empreinte(&canonique(id, 2, "sans_nuitee", false, &[], None, false))
        );
    }

    #[test]
    fn consignes_de_version_controlees() {
        use AudienceConsigne::*;
        let c = |code: &str, a: Vec<AudienceConsigne>| ConsigneDeVersion {
            code: code.into(),
            audiences: a,
        };
        assert!(consignes_de_version(&[c("repas_sans_lait", vec![Restauration, Sorties])]).is_ok());
        assert!(consignes_de_version(&[c("allergie_lait", vec![Restauration])]).is_err());
        assert!(consignes_de_version(&[c("place_proche_sortie", vec![Restauration])]).is_err());
        assert!(consignes_de_version(&[c("ascenseur", vec![])]).is_err());
        assert!(consignes_de_version(&[
            c("ascenseur", vec![Professeurs]),
            c("ascenseur", vec![Sorties])
        ])
        .is_err());
    }

    #[test]
    fn signatures_minimales() {
        assert_eq!(
            parties_manquantes(&[], false),
            vec!["medecin", "titulaire", "chef"]
        );
        assert!(parties_manquantes(&["medecin", "titulaire", "chef"], false).is_empty());
        // Élève majeur : sa signature, pas celle des parents.
        assert_eq!(
            parties_manquantes(&["medecin", "titulaire", "chef"], true),
            vec!["eleve"]
        );
        assert!(parties_manquantes(&["medecin", "eleve", "chef", "infirmier"], true).is_empty());
    }

    #[test]
    fn opposition_jamais_sur_l_urgence() {
        let v: Vec<String> = vec!["trousse_urgence".into(), "pas_de_piscine".into()];
        assert!(contestation(&v, &["trousse_urgence".into()]).is_err());
        assert!(contestation(&v, &["ascenseur".into()]).is_err());
        assert_eq!(
            contestation(&v, &["pas_de_piscine".into(), "pas_de_piscine".into()]).unwrap(),
            vec!["pas_de_piscine".to_string()]
        );
        for c in URGENCE {
            assert!(du_catalogue(c).is_some(), "{c} hors catalogue");
        }
    }

    #[test]
    fn volet_soins() {
        let j = d("2026-12-01");
        assert!(!soins_suspendus(false, None, j));
        assert!(soins_suspendus(true, None, j));
        assert!(soins_suspendus(true, Some(d("2026-11-30")), j));
        assert!(!soins_suspendus(true, Some(j), j));
    }
}
