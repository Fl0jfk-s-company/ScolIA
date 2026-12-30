//! Socle 35 inclusion, lot IN2b : versions figées, signatures, mise en vigueur, reconduction
//! (`35_INCLUSION.md` §9.2, §13.3 ; INC-120, 122 à 128 ; R-INC4, R-INC9). Migration 6419.
//!
//! - **Version** : liste de mesures du catalogue d'aménagements, numérotée, avec une **empreinte SHA-256** de son contenu
//!   canonique ; figée dès sa création (déclencheurs). Une version « en cours » par dossier, une version en vigueur.
//! - **Soumission** (INC-122) : le gestionnaire soumet la version aux signatures ; le dossier passe à l'étape `signature`.
//! - **Signatures** (INC-123, 124) : le **chef d'établissement**, **chaque titulaire** de l'autorité parentale pour soi,
//!   l'**élève** (obligatoire s'il est majeur, facultatif sinon). Chaque signature recopie l'empreinte **lue** : la base
//!   et le service refusent une empreinte qui n'est plus celle de la version (R-INC9).
//! - **Mise en vigueur** (INC-125) automatique dès la signature du chef et d'un titulaire (de l'élève s'il est majeur) :
//!   l'ancienne version est close à la date du jour, la nouvelle commence ce jour (jour de l'établissement).
//! - **Révision** (INC-126) et **reconduction** (INC-127) : nouvelle version, ancienne gardée ; la reconduction recopie les
//!   mesures de la version en vigueur mais exige relecture et signatures.
//!
//! Piste MDPH exclue : son document est hors ScolIA. Aucun diagnostic ni donnée médicale. Événements à enveloppe neutre.

use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Role;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::accompagnement::amenagement_du_catalogue;
use crate::inclusion_in1::{evenement, inc_tracer};
use crate::inclusion_in2::{ajouter_etape, dossier_ouvert};
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::sante_s2c::jour_etab;
use crate::sante_s3::{eleve_majeur, est_titulaire};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const VERSION_CREEE: &str = "inclusion.version_creee";
    pub const A_SIGNER: &str = "inclusion.a_signer";
    pub const SIGNE: &str = "inclusion.signe";
    pub const EN_VIGUEUR: &str = "inclusion.en_vigueur";
}

pub const MESURES_MAX: usize = 30;
const PARTIES: [&str; 3] = ["chef", "titulaire", "eleve"];

/// Contenu canonique d'une version : identité du dossier, numéro, piste et codes triés.
pub fn canonique(
    dossier: Uuid,
    numero: i32,
    eleve: Uuid,
    piste: &str,
    codes_tries: &[String],
) -> String {
    format!(
        "inc-v1|{dossier}|{numero}|{eleve}|{piste}|{}",
        codes_tries.join(",")
    )
}

pub fn empreinte(canonique: &str) -> String {
    Sha256::digest(canonique.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Parties dont la signature met la version en vigueur : le chef, et un titulaire (l'élève s'il est majeur).
pub fn parties_manquantes(signees: &[&str], majeur: bool) -> Vec<&'static str> {
    let famille = if majeur { "eleve" } else { "titulaire" };
    ["chef", famille]
        .into_iter()
        .filter(|p| !signees.contains(p))
        .collect()
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreerVersion {
    pub codes: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SignerVersion {
    pub partie: String,
    pub empreinte: String,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct VersionResume {
    pub id: Uuid,
    pub numero: i32,
    pub cree_le: DateTime<Utc>,
    pub soumise_le: Option<DateTime<Utc>>,
    pub abandonnee_le: Option<DateTime<Utc>>,
    pub en_vigueur_du: Option<NaiveDate>,
    pub en_vigueur_au: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MesureVue {
    pub code: String,
    pub libelle: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SignatureVue {
    pub partie: String,
    pub signe_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
struct Entete {
    id: Uuid,
    dossier_id: Uuid,
    eleve_id: Uuid,
    nom: String,
    prenom: String,
    piste: String,
    numero: i32,
    empreinte: String,
    soumise_le: Option<DateTime<Utc>>,
    abandonnee_le: Option<DateTime<Utc>>,
    en_vigueur_du: Option<NaiveDate>,
    en_vigueur_au: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize)]
pub struct VersionVue {
    pub id: Uuid,
    pub dossier_id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub piste: String,
    pub numero: i32,
    pub empreinte: String,
    pub soumise_le: Option<DateTime<Utc>>,
    pub abandonnee_le: Option<DateTime<Utc>>,
    pub en_vigueur_du: Option<NaiveDate>,
    pub en_vigueur_au: Option<NaiveDate>,
    pub mesures: Vec<MesureVue>,
    pub signatures: Vec<SignatureVue>,
    /// Parties dont la signature manque encore pour la mise en vigueur.
    pub parties_manquantes: Vec<String>,
    /// Le lecteur a déjà signé cette version (pour sa propre partie).
    pub vous_avez_signe: bool,
}

/// Qui agit sur une version : la gestion (direction, référents ; `chef` si c'est la direction), un titulaire, l'élève.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Qui {
    Gestion { chef: bool },
    Titulaire,
    Eleve,
}

/// Version et dossier d'un identifiant de version.
async fn version_dossier(
    conn: &mut PgConnection,
    etab: Uuid,
    version: Uuid,
) -> Result<(Uuid, Uuid), EntDbError> {
    let r: Option<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT v.dossier_id, d.eleve_id FROM ent_inc_version v
           JOIN ent_inc_dossier d ON d.etablissement_id = v.etablissement_id AND d.id = v.dossier_id
          WHERE v.etablissement_id = $1 AND v.id = $2",
    )
    .bind(etab)
    .bind(version)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    r.ok_or_else(introuvable)
}

async fn codes_de(
    conn: &mut PgConnection,
    etab: Uuid,
    version: Uuid,
) -> Result<Vec<String>, EntDbError> {
    sqlx::query_scalar("SELECT code FROM ent_inc_version_mesure WHERE etablissement_id = $1 AND version_id = $2 ORDER BY code")
        .bind(etab).bind(version).fetch_all(conn).await.map_err(db)
}

pub(crate) fn codes_valides(codes: &[String]) -> Result<Vec<String>, EntDbError> {
    if codes.is_empty() || codes.len() > MESURES_MAX {
        return Err(refus(
            RefusMetier::Invalide,
            "Une version compte de 1 à 30 mesures du catalogue.",
        ));
    }
    let mut v: Vec<String> = codes.iter().map(|c| c.trim().to_string()).collect();
    if v.iter().any(|c| amenagement_du_catalogue(c).is_none()) {
        return Err(refus(
            RefusMetier::Invalide,
            "Mesure hors du catalogue d'aménagements.",
        ));
    }
    v.sort();
    let n = v.len();
    v.dedup();
    if v.len() != n {
        return Err(refus(
            RefusMetier::Invalide,
            "Une mesure ne peut figurer qu'une fois dans une version.",
        ));
    }
    Ok(v)
}

async fn charger_vue(
    conn: &mut PgConnection,
    etab: Uuid,
    vid: Uuid,
    acteur: Uuid,
    qui: Qui,
) -> Result<VersionVue, EntDbError> {
    let e: Entete = sqlx::query_as(
        "SELECT v.id, v.dossier_id, d.eleve_id, e.nom, e.prenom, d.piste, v.numero, v.empreinte, v.soumise_le, v.abandonnee_le,
                v.en_vigueur_du, v.en_vigueur_au
           FROM ent_inc_version v
           JOIN ent_inc_dossier d ON d.etablissement_id = v.etablissement_id AND d.id = v.dossier_id
           JOIN ent_eleve e ON e.etablissement_id = d.etablissement_id AND e.id = d.eleve_id
          WHERE v.etablissement_id = $1 AND v.id = $2")
        .bind(etab).bind(vid).fetch_optional(&mut *conn).await.map_err(db)?.ok_or_else(introuvable)?;
    let mesures = codes_de(&mut *conn, etab, vid)
        .await?
        .into_iter()
        .map(|code| MesureVue {
            libelle: amenagement_du_catalogue(&code)
                .map(|a| a.libelle.to_string())
                .unwrap_or_default(),
            code,
        })
        .collect();
    let lignes: Vec<(String, DateTime<Utc>, Option<Uuid>, Uuid)> = sqlx::query_as(
        "SELECT partie, signe_le, personne_id, signe_par FROM ent_inc_signature
          WHERE etablissement_id = $1 AND version_id = $2 ORDER BY signe_le, id",
    )
    .bind(etab)
    .bind(vid)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let signees: Vec<&str> = lignes.iter().map(|l| l.0.as_str()).collect();
    let jour = jour_etab(&mut *conn, etab).await?;
    let majeur = eleve_majeur(&mut *conn, etab, e.eleve_id, jour).await?;
    let parties_manquantes = if e.en_vigueur_du.is_some() || e.abandonnee_le.is_some() {
        Vec::new()
    } else {
        parties_manquantes(&signees, majeur)
            .into_iter()
            .map(String::from)
            .collect()
    };
    let vous_avez_signe = lignes.iter().any(|l| match qui {
        Qui::Gestion { chef } => chef && l.0 == "chef",
        Qui::Eleve => l.0 == "eleve",
        Qui::Titulaire => l.0 == "titulaire" && l.3 == acteur,
    });
    Ok(VersionVue {
        id: e.id,
        dossier_id: e.dossier_id,
        eleve_id: e.eleve_id,
        nom: e.nom,
        prenom: e.prenom,
        piste: e.piste,
        numero: e.numero,
        empreinte: e.empreinte,
        soumise_le: e.soumise_le,
        abandonnee_le: e.abandonnee_le,
        en_vigueur_du: e.en_vigueur_du,
        en_vigueur_au: e.en_vigueur_au,
        mesures,
        signatures: lignes
            .iter()
            .map(|l| SignatureVue {
                partie: l.0.clone(),
                signe_le: l.1,
            })
            .collect(),
        parties_manquantes,
        vous_avez_signe,
    })
}

/// Diffusion (R-INC5) : resynchronise les aménagements de l'élève sur **toutes** ses versions en vigueur (un PAP et un
/// PPRE peuvent coexister). Chaque code d'une version en vigueur est actif ; un aménagement saisi à la main du même code
/// n'est jamais touché ; une ligne diffusée dont aucun dossier ne porte plus le code est retirée.
pub(crate) async fn diffuser_mesures(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
) -> Result<(), EntDbError> {
    let voulues: Vec<(String, Uuid, Uuid)> = sqlx::query_as(
        "SELECT DISTINCT ON (m.code) m.code, v.id, v.soumise_par FROM ent_inc_version v
           JOIN ent_inc_dossier d ON d.etablissement_id = v.etablissement_id AND d.id = v.dossier_id
           JOIN ent_inc_version_mesure m ON m.etablissement_id = v.etablissement_id AND m.version_id = v.id
          WHERE v.etablissement_id = $1 AND d.eleve_id = $2 AND v.en_vigueur_du IS NOT NULL AND v.en_vigueur_au IS NULL
          ORDER BY m.code, v.numero DESC")
        .bind(etab).bind(eleve).fetch_all(&mut *conn).await.map_err(db)?;
    for (code, version, auteur) in &voulues {
        sqlx::query(
            "INSERT INTO ent_amenagement (id, etablissement_id, eleve_id, code, portee, date_debut, defini_par_user_id, inc_version_id)
             VALUES ($1, $2, $3, $4, 'les_deux', ent_aujourdhui_etab($2), $5, $6)
             ON CONFLICT (etablissement_id, eleve_id, code) WHERE actif DO UPDATE SET inc_version_id = EXCLUDED.inc_version_id
               WHERE ent_amenagement.inc_version_id IS NOT NULL")
            .bind(Uuid::new_v4()).bind(etab).bind(eleve).bind(code).bind(auteur).bind(version)
            .execute(&mut *conn).await.map_err(db)?;
    }
    let codes: Vec<String> = voulues.into_iter().map(|v| v.0).collect();
    sqlx::query("UPDATE ent_amenagement SET actif = false, retire_at = now()
                  WHERE etablissement_id = $1 AND eleve_id = $2 AND actif AND inc_version_id IS NOT NULL AND code <> ALL($3)")
        .bind(etab).bind(eleve).bind(&codes).execute(conn).await.map_err(db)?;
    Ok(())
}

impl PgEnt {
    /// Familles et élève, hors transaction (leurs règles relationnelles ont leur propre lecture) ; `None` pour le personnel.
    async fn in2b_hors_tx(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Option<Qui>, EntDbError> {
        match Role::parse(role) {
            Some(r) if r.is_staff() => Ok(None),
            Some(Role::Parent) => {
                if self
                    .parent_titulaire_eleve_mineur(etab, acteur, eleve)
                    .await?
                {
                    Ok(Some(Qui::Titulaire))
                } else {
                    Err(EntDbError::Forbidden)
                }
            }
            Some(Role::Eleve) => {
                if self.eleve_id_for_compte(etab, acteur).await? == Some(eleve) {
                    Ok(Some(Qui::Eleve))
                } else {
                    Err(EntDbError::Forbidden)
                }
            }
            _ => Err(EntDbError::Forbidden),
        }
    }

    async fn in2b_qui(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        pre: Option<Qui>,
    ) -> Result<Qui, EntDbError> {
        match pre {
            Some(q) => Ok(q),
            None => {
                self.in1_gestionnaire(conn, etab, acteur, role).await?;
                Ok(Qui::Gestion {
                    chef: matches!(Role::parse(role), Some(Role::Direction)),
                })
            }
        }
    }

    /// Création (INC-120, 126) et reconduction (INC-127) : `codes = None` recopie la version en vigueur.
    async fn in2b_creer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        dossier: Uuid,
        codes: Option<Vec<String>>,
    ) -> Result<VersionVue, EntDbError> {
        let codes = codes.as_deref().map(codes_valides).transpose()?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        let (eleve, piste, etape) = dossier_ouvert(&mut tx, etab, dossier).await?;
        if piste == "mdph" {
            return Err(refus(
                RefusMetier::Conflit,
                "Une demande MDPH n'a pas de version signée dans ScolIA.",
            ));
        }
        if !matches!(etape.as_str(), "redaction" | "en_vigueur" | "revision") {
            return Err(refus(
                RefusMetier::Conflit,
                "La rédaction de ce dossier n'est pas ouverte.",
            ));
        }
        let en_cours: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_inc_version WHERE etablissement_id = $1 AND dossier_id = $2
                               AND abandonnee_le IS NULL AND en_vigueur_du IS NULL)")
            .bind(etab).bind(dossier).fetch_one(&mut *tx).await.map_err(db)?;
        if en_cours {
            return Err(refus(
                RefusMetier::Conflit,
                "Une version est déjà en cours : abandonnez-la ou menez-la à terme.",
            ));
        }
        let vigueur: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_inc_version WHERE etablissement_id = $1 AND dossier_id = $2 AND en_vigueur_du IS NOT NULL AND en_vigueur_au IS NULL")
            .bind(etab).bind(dossier).fetch_optional(&mut *tx).await.map_err(db)?;
        let codes = match (codes, vigueur) {
            (Some(c), _) => c,
            (None, Some(v)) => {
                // Un code retiré du catalogue depuis la version en vigueur n'est pas recopié en silence.
                let c = codes_de(&mut tx, etab, v).await?;
                codes_valides(&c)?
            }
            (None, None) => {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Aucune version en vigueur à reconduire.",
                ))
            }
        };
        let numero: i32 = sqlx::query_scalar("SELECT coalesce(max(numero), 0) + 1 FROM ent_inc_version WHERE etablissement_id = $1 AND dossier_id = $2")
            .bind(etab).bind(dossier).fetch_one(&mut *tx).await.map_err(db)?;
        let id = Uuid::new_v4();
        let emp = empreinte(&canonique(dossier, numero, eleve, &piste, &codes));
        sqlx::query("INSERT INTO ent_inc_version (id, etablissement_id, dossier_id, numero, empreinte, cree_par) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(id).bind(etab).bind(dossier).bind(numero).bind(&emp).bind(acteur).execute(&mut *tx).await.map_err(db)?;
        for c in &codes {
            sqlx::query("INSERT INTO ent_inc_version_mesure (id, etablissement_id, version_id, code) VALUES ($1, $2, $3, $4)")
                .bind(Uuid::new_v4()).bind(etab).bind(id).bind(c).execute(&mut *tx).await.map_err(db)?;
        }
        if etape == "en_vigueur" {
            ajouter_etape(&mut tx, etab, dossier, "revision", acteur).await?;
        }
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "dossier",
            "modifier",
        )
        .await?;
        evenement(&mut tx, etab, types::VERSION_CREEE, id, Some(eleve), acteur).await?;
        let qui = Qui::Gestion {
            chef: matches!(Role::parse(role), Some(Role::Direction)),
        };
        let v = charger_vue(&mut tx, etab, id, acteur, qui).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn inclusion_version_creer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        dossier: Uuid,
        c: CreerVersion,
    ) -> Result<VersionVue, EntDbError> {
        self.in2b_creer(etab, acteur, role, dossier, Some(c.codes))
            .await
    }

    pub async fn inclusion_version_reconduire_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        dossier: Uuid,
    ) -> Result<VersionVue, EntDbError> {
        self.in2b_creer(etab, acteur, role, dossier, None).await
    }

    /// Abandonne une version qui n'est pas en vigueur ; le dossier revient à son étape stable.
    pub async fn inclusion_version_abandonner_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        version: Uuid,
    ) -> Result<VersionVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        let (dossier, _) = version_dossier(&mut tx, etab, version).await?;
        let (eleve, _, etape) = dossier_ouvert(&mut tx, etab, dossier).await?;
        let n = sqlx::query("UPDATE ent_inc_version SET abandonnee_le = now()
                              WHERE etablissement_id = $1 AND id = $2 AND abandonnee_le IS NULL AND en_vigueur_du IS NULL")
            .bind(etab).bind(version).execute(&mut *tx).await.map_err(db)?.rows_affected();
        if n == 0 {
            return Err(refus(
                RefusMetier::Conflit,
                "Cette version est déjà abandonnée ou en vigueur.",
            ));
        }
        let vigueur: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_inc_version WHERE etablissement_id = $1 AND dossier_id = $2 AND en_vigueur_du IS NOT NULL AND en_vigueur_au IS NULL)")
            .bind(etab).bind(dossier).fetch_one(&mut *tx).await.map_err(db)?;
        let cible = if vigueur { "en_vigueur" } else { "redaction" };
        if etape != cible {
            ajouter_etape(&mut tx, etab, dossier, cible, acteur).await?;
        }
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "dossier",
            "modifier",
        )
        .await?;
        let qui = Qui::Gestion {
            chef: matches!(Role::parse(role), Some(Role::Direction)),
        };
        let v = charger_vue(&mut tx, etab, version, acteur, qui).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Soumet la version aux signatures (INC-122).
    pub async fn inclusion_version_soumettre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        version: Uuid,
    ) -> Result<VersionVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        let (dossier, _) = version_dossier(&mut tx, etab, version).await?;
        let (eleve, _, etape) = dossier_ouvert(&mut tx, etab, dossier).await?;
        if !matches!(etape.as_str(), "redaction" | "revision") {
            return Err(refus(
                RefusMetier::Conflit,
                "Ce dossier n'est pas en rédaction.",
            ));
        }
        let n = sqlx::query("UPDATE ent_inc_version SET soumise_le = now(), soumise_par = $3
                              WHERE etablissement_id = $1 AND id = $2 AND soumise_le IS NULL AND abandonnee_le IS NULL AND en_vigueur_du IS NULL")
            .bind(etab).bind(version).bind(acteur).execute(&mut *tx).await.map_err(db)?.rows_affected();
        if n == 0 {
            return Err(refus(
                RefusMetier::Conflit,
                "Cette version est déjà soumise, abandonnée ou en vigueur.",
            ));
        }
        ajouter_etape(&mut tx, etab, dossier, "signature", acteur).await?;
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "dossier",
            "modifier",
        )
        .await?;
        evenement(&mut tx, etab, types::A_SIGNER, version, Some(eleve), acteur).await?;
        let qui = Qui::Gestion {
            chef: matches!(Role::parse(role), Some(Role::Direction)),
        };
        let v = charger_vue(&mut tx, etab, version, acteur, qui).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Lecture d'une version : la gestion les voit toutes ; la famille (titulaire d'un élève mineur) et l'élève, seulement
    /// celles qui sont soumises aux signatures ou en vigueur.
    pub async fn inclusion_version_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        version: Uuid,
    ) -> Result<VersionVue, EntDbError> {
        let eleve = {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let r = version_dossier(&mut tx, etab, version).await;
            tx.commit().await.map_err(db)?;
            r?.1
        };
        let pre = self.in2b_hors_tx(etab, acteur, role, eleve).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let qui = self.in2b_qui(&mut tx, etab, acteur, role, pre).await?;
        let v = charger_vue(&mut tx, etab, version, acteur, qui).await?;
        if !matches!(qui, Qui::Gestion { .. })
            && (v.soumise_le.is_none() || (v.abandonnee_le.is_some() && v.en_vigueur_du.is_none()))
        {
            return Err(introuvable());
        }
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(v.eleve_id),
            "dossier",
            "lire",
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Versions que le lecteur doit signer (INC-122) : le chef pour tout l'établissement, un titulaire ou l'élève pour
    /// lui-même ; celles qu'il a déjà signées n'y figurent plus.
    pub async fn inclusion_a_signer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<VersionVue>, EntDbError> {
        let r = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let (qui, eleves): (Qui, Option<Vec<Uuid>>) = match r {
            Role::Direction => (Qui::Gestion { chef: true }, None),
            Role::Parent => {
                let liens: Vec<Uuid> = {
                    let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
                    let l = sqlx::query_scalar(
                        "SELECT DISTINCT eleve_id FROM ent_eleve_lien_famille WHERE etablissement_id = $1 AND user_id = $2 AND autorite_parentale")
                        .bind(etab).bind(acteur).fetch_all(&mut *tx).await.map_err(db);
                    tx.commit().await.map_err(db)?;
                    l?
                };
                let mut ok = Vec::new();
                for e in liens {
                    if self.parent_titulaire_eleve_mineur(etab, acteur, e).await? {
                        ok.push(e);
                    }
                }
                (Qui::Titulaire, Some(ok))
            }
            Role::Eleve => (
                Qui::Eleve,
                Some(
                    self.eleve_id_for_compte(etab, acteur)
                        .await?
                        .into_iter()
                        .collect(),
                ),
            ),
            _ => return Err(EntDbError::Forbidden),
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if qui == (Qui::Gestion { chef: true }) {
            self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        }
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT v.id FROM ent_inc_version v
               JOIN ent_inc_dossier d ON d.etablissement_id = v.etablissement_id AND d.id = v.dossier_id
              WHERE v.etablissement_id = $1 AND v.soumise_le IS NOT NULL AND v.abandonnee_le IS NULL AND v.en_vigueur_du IS NULL
                AND ($2::uuid[] IS NULL OR d.eleve_id = ANY($2))
                AND NOT EXISTS (SELECT 1 FROM ent_inc_signature s WHERE s.etablissement_id = v.etablissement_id AND s.version_id = v.id
                                   AND s.partie = $3 AND ($3 <> 'titulaire' OR s.signe_par = $4))
              ORDER BY v.soumise_le LIMIT 100")
            .bind(etab).bind(eleves.as_deref())
            .bind(match qui { Qui::Gestion { .. } => "chef", Qui::Titulaire => "titulaire", Qui::Eleve => "eleve" }).bind(acteur).fetch_all(&mut *tx).await.map_err(db)?;
        let mut vues = Vec::new();
        for id in ids {
            let v = charger_vue(&mut tx, etab, id, acteur, qui).await?;
            if !v.vous_avez_signe {
                vues.push(v);
            }
        }
        let vus: Vec<Uuid> = vues.iter().map(|v| v.eleve_id).collect();
        Self::in2_tracer_lot(&mut tx, etab, acteur, role, &vus).await?;
        tx.commit().await.map_err(db)?;
        Ok(vues)
    }

    /// Signature d'une version (INC-123, 124) : la partie doit être celle du signataire, l'empreinte celle qu'il a lue.
    pub async fn inclusion_version_signer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        version: Uuid,
        s: SignerVersion,
    ) -> Result<VersionVue, EntDbError> {
        if !PARTIES.contains(&s.partie.as_str()) {
            return Err(refus(
                RefusMetier::Invalide,
                "Partie : chef, titulaire ou eleve.",
            ));
        }
        let (dossier, eleve) = {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let r = version_dossier(&mut tx, etab, version).await;
            tx.commit().await.map_err(db)?;
            r?
        };
        let pre = self.in2b_hors_tx(etab, acteur, role, eleve).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let qui = self.in2b_qui(&mut tx, etab, acteur, role, pre).await?;
        let partie_ok = matches!(
            (qui, s.partie.as_str()),
            (Qui::Gestion { chef: true }, "chef")
                | (Qui::Titulaire, "titulaire")
                | (Qui::Eleve, "eleve")
        );
        if !partie_ok {
            return Err(EntDbError::Forbidden);
        }
        let (_, _, etape) = dossier_ouvert(&mut tx, etab, dossier).await?;
        if etape != "signature" {
            return Err(refus(
                RefusMetier::Conflit,
                "Cette version n'est plus à signer : lisez la version actuelle.",
            ));
        }
        let (num, emp, soumise, abandonnee, vigueur): (i32, String, Option<DateTime<Utc>>, Option<DateTime<Utc>>, Option<NaiveDate>) = sqlx::query_as(
            "SELECT numero, empreinte, soumise_le, abandonnee_le, en_vigueur_du FROM ent_inc_version
              WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab).bind(version).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        if soumise.is_none() || abandonnee.is_some() || vigueur.is_some() {
            return Err(refus(
                RefusMetier::Conflit,
                "Cette version n'est plus à signer : lisez la version actuelle.",
            ));
        }
        if emp != s.empreinte.trim().to_ascii_lowercase() {
            return Err(refus(
                RefusMetier::Conflit,
                "La version a changé depuis votre lecture : relisez-la avant de signer.",
            ));
        }
        // Défense en profondeur : l'empreinte stockée doit être celle des mesures stockées.
        let piste: String = sqlx::query_scalar(
            "SELECT piste FROM ent_inc_dossier WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(dossier)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let codes = codes_de(&mut tx, etab, version).await?;
        if empreinte(&canonique(dossier, num, eleve, &piste, &codes)) != emp {
            return Err(refus(
                RefusMetier::Conflit,
                "L'empreinte de la version ne correspond plus à son contenu : signature refusée.",
            ));
        }
        let jour = jour_etab(&mut tx, etab).await?;
        let majeur = eleve_majeur(&mut tx, etab, eleve, jour).await?;
        let mut personne: Option<Uuid> = None;
        if s.partie == "titulaire" {
            if majeur {
                return Err(EntDbError::Forbidden);
            }
            let p: Option<Uuid> = sqlx::query_scalar(
                "SELECT personne_id FROM ent_eleve_lien_famille WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3 AND autorite_parentale
                  ORDER BY personne_id LIMIT 1")
                .bind(etab).bind(eleve).bind(acteur).fetch_optional(&mut *tx).await.map_err(db)?;
            let p = p.ok_or(EntDbError::Forbidden)?;
            if !est_titulaire(&mut tx, etab, eleve, p).await? {
                return Err(EntDbError::Forbidden);
            }
            personne = Some(p);
        }
        let ins = sqlx::query(
            "INSERT INTO ent_inc_signature (id, etablissement_id, version_id, partie, personne_id, signe_par, empreinte)
             VALUES ($1, $2, $3, $4, $5, $6, $7)")
            .bind(Uuid::new_v4()).bind(etab).bind(version).bind(&s.partie).bind(personne).bind(acteur).bind(&emp)
            .execute(&mut *tx).await;
        if let Err(sqlx::Error::Database(d)) = &ins {
            if d.is_unique_violation() {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Cette signature est déjà enregistrée pour cette version.",
                ));
            }
        }
        ins.map_err(db)?;
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "dossier",
            "modifier",
        )
        .await?;
        evenement(&mut tx, etab, types::SIGNE, version, Some(eleve), acteur).await?;
        let parties: Vec<String> = sqlx::query_scalar("SELECT DISTINCT partie FROM ent_inc_signature WHERE etablissement_id = $1 AND version_id = $2")
            .bind(etab).bind(version).fetch_all(&mut *tx).await.map_err(db)?;
        let parties: Vec<&str> = parties.iter().map(String::as_str).collect();
        if parties_manquantes(&parties, majeur).is_empty() {
            // L'ancienne version en vigueur cesse ce jour ; la nouvelle commence ce jour (même jour : durée d'un jour).
            sqlx::query("UPDATE ent_inc_version SET en_vigueur_au = $3 WHERE etablissement_id = $1 AND dossier_id = $2
                          AND en_vigueur_du IS NOT NULL AND en_vigueur_au IS NULL")
                .bind(etab).bind(dossier).bind(jour).execute(&mut *tx).await.map_err(db)?;
            sqlx::query("UPDATE ent_inc_version SET en_vigueur_du = $3 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab).bind(version).bind(jour).execute(&mut *tx).await.map_err(db)?;
            diffuser_mesures(&mut tx, etab, eleve).await?;
            ajouter_etape(&mut tx, etab, dossier, "en_vigueur", acteur).await?;
            evenement(
                &mut tx,
                etab,
                types::EN_VIGUEUR,
                version,
                Some(eleve),
                acteur,
            )
            .await?;
        }
        let v = charger_vue(&mut tx, etab, version, acteur, qui).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l_empreinte_depend_du_contenu_et_de_l_ordre_normalise() {
        let d = Uuid::nil();
        let a = empreinte(&canonique(
            d,
            1,
            d,
            "pap",
            &["calculatrice".into(), "tiers_temps".into()],
        ));
        assert_eq!(a.len(), 64);
        assert_ne!(
            a,
            empreinte(&canonique(
                d,
                2,
                d,
                "pap",
                &["calculatrice".into(), "tiers_temps".into()]
            ))
        );
        assert_ne!(
            a,
            empreinte(&canonique(d, 1, d, "pap", &["tiers_temps".into()]))
        );
        assert_ne!(
            a,
            empreinte(&canonique(
                d,
                1,
                d,
                "ppre",
                &["calculatrice".into(), "tiers_temps".into()]
            ))
        );
    }

    #[test]
    fn la_mise_en_vigueur_demande_le_chef_et_une_partie_famille() {
        assert_eq!(parties_manquantes(&[], false), vec!["chef", "titulaire"]);
        assert_eq!(parties_manquantes(&["chef"], false), vec!["titulaire"]);
        assert_eq!(
            parties_manquantes(&["chef", "eleve"], false),
            vec!["titulaire"]
        );
        assert!(parties_manquantes(&["chef", "titulaire"], false).is_empty());
        assert_eq!(
            parties_manquantes(&["chef", "titulaire"], true),
            vec!["eleve"]
        );
        assert!(parties_manquantes(&["eleve", "chef"], true).is_empty());
    }

    #[test]
    fn les_codes_sont_valides_tries_et_uniques() {
        assert!(codes_valides(&[]).is_err());
        assert!(codes_valides(&["inconnu".into()]).is_err());
        assert!(codes_valides(&["tiers_temps".into(), "tiers_temps".into()]).is_err());
        assert_eq!(
            codes_valides(&["tiers_temps".into(), "calculatrice".into()]).unwrap(),
            vec!["calculatrice", "tiers_temps"]
        );
    }
}
