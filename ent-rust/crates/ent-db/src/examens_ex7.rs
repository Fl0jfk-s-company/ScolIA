//! Socle 38 examens, lot EX7 (allégé) : sujets confidentiels (`38_EXAMENS.md` §9 ; EXA-170 à 179, R-EX14). Migration 2766.
//!
//! - **Dépôt** : la gestion et les auteurs désignés déposent une version d'une variante (standard, agrandi, police adaptée,
//!   braille, secours). ScolIA ne garde que la **référence** du fichier (objet immuable du socle 7) et son empreinte.
//! - **Accès** : gestion et auteurs seulement ; **chaque ouverture et téléchargement est journalisé** (journal en ajout seul).
//!   Aucune prévisualisation par l'IA : la route rend la référence, jamais le contenu (R-EX14). Élèves et familles n'y ont aucun accès.
//! - **Validation** puis **gel** (déposé → validé → gelé) ; un sujet **compromis** est définitif et signale si une variante de secours
//!   validée existe.
//! - **Lot d'impression** : exemplaires par salle et par variante, calculés depuis le placement et les mesures « sujet » ; trace
//!   « imprimé le … par … ».
//!
//! Choix par défaut (D-069) : le gel est un geste explicite (le gel automatique à J-2 viendra avec le planificateur) ; la
//! publication du sujet et du corrigé après l'épreuve, et le dépôt du fichier lui-même (7), sont des lots suivants.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use ent_object::presign::{Disposition, LinkSpec};
use ent_object::upload::{TypeFichier, UsageFichier};
use ent_object::ObjectStore;
use sha2::{Digest, Sha256};

use crate::examens_ex1::exa_evenement;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const SUJET_DEPOSE: &str = "examens.sujet_depose";
    pub const SUJET_VALIDE: &str = "examens.sujet_valide";
    pub const SUJET_GELE: &str = "examens.sujet_gele";
    pub const SUJET_IMPRIME: &str = "examens.sujet_imprime";
    pub const SUJET_COMPROMIS: &str = "examens.sujet_compromis";
}

/// Préfixe des objets déposés par ce lot.
const ESPACE_SUJETS: &str = "examens_sujet";
const VARIANTES: [&str; 6] = ["standard", "agrandi", "police_adaptee", "braille", "secours", "corrige"];

#[derive(Debug, Clone, Deserialize)]
pub struct NouveauSujet {
    pub variante: String,
    /// Référence de l'objet immuable (socle 7).
    pub fichier_ref: String,
    /// SHA-256 hexadécimal minuscule du fichier.
    pub empreinte: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SujetVue {
    pub id: Uuid,
    pub variante: String,
    pub version: i32,
    pub etat: String,
    pub depose_par: Uuid,
    pub depose_le: DateTime<Utc>,
    pub valide_le: Option<DateTime<Utc>>,
    pub gele_le: Option<DateTime<Utc>>,
    /// Publié aux élèves et aux titulaires (après l'épreuve).
    pub publie_le: Option<DateTime<Utc>>,
    /// Versé à la banque de sujets de l'établissement.
    pub banque_le: Option<DateTime<Utc>>,
    /// Version non gelée alors que le délai de gel réglé par l'établissement est atteint (épreuve à venir).
    pub gel_a_faire: bool,
}

/// Un sujet ou un corrigé publié, pour l'élève candidat ou ses titulaires.
#[derive(Debug, Clone, Serialize)]
pub struct SujetPublie {
    pub sujet_id: Uuid,
    pub eleve_id: Uuid,
    pub epreuve_id: Uuid,
    pub libelle: String,
    pub variante: String,
    pub fichier_ref: String,
    pub empreinte: String,
    pub publie_le: DateTime<Utc>,
}

/// Un ancien sujet de la banque de l'établissement (EXA-180).
#[derive(Debug, Clone, Serialize)]
pub struct SujetBanque {
    pub sujet_id: Uuid,
    pub epreuve: String,
    pub matiere: Option<String>,
    pub session: String,
    pub variante: String,
    pub debut: DateTime<Utc>,
}

/// Durée de consultation d'un sujet dans la banque (§17).
const BANQUE_ANNEES: i32 = 5;

#[derive(Debug, Clone, Serialize)]
pub struct OuvertureSujet {
    pub fichier_ref: String,
    pub empreinte: String,
    pub version: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct AccesVue {
    pub sujet_id: Uuid,
    pub version: i32,
    pub variante: String,
    pub user_id: Uuid,
    pub nature: String,
    pub acces_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LigneLot {
    pub salle_epreuve_id: Uuid,
    pub variante: String,
    pub exemplaires: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Compromission {
    /// Une variante de secours validée ou gelée peut remplacer le sujet.
    pub secours_disponible: bool,
}

/// L'épreuve est tenue : prévue (non annulée) et la dernière salle (à défaut la durée) est passée.
async fn exa_epreuve_finie(conn: &mut PgConnection, etab: Uuid, epreuve: Uuid) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "SELECT ep.etat = 'prevue' AND now() >= COALESCE(
                (SELECT max(s.fin_prevue) FROM ent_exa_salle s WHERE s.etablissement_id = ep.etablissement_id AND s.epreuve_id = ep.id),
                ep.debut + make_interval(mins => ep.duree_minutes::int))
           FROM ent_exa_epreuve ep WHERE ep.etablissement_id = $1 AND ep.id = $2")
        .bind(etab).bind(epreuve).fetch_one(conn).await.map_err(db)
}

fn erreur_garde(e: sqlx::Error) -> EntDbError {
    if let sqlx::Error::Database(d) = &e {
        if d.code().as_deref() == Some("23514") {
            return refus(RefusMetier::Conflit, "Opération impossible dans l'état actuel du sujet ou de l'épreuve.");
        }
        if d.is_unique_violation() {
            return refus(RefusMetier::Conflit, "Cette personne est déjà auteur, ou cette version existe déjà.");
        }
        if d.is_foreign_key_violation() {
            return introuvable();
        }
    }
    db(e)
}

impl PgEnt {
    /// La gestion, ou un auteur désigné de l'épreuve ; sinon `Forbidden`.
    async fn exa_sujet_acces(&self, conn: &mut PgConnection, etab: Uuid, acteur: Uuid, role: &str, epreuve: Uuid) -> Result<(), EntDbError> {
        match self.exa_gestion(etab, acteur, role).await {
            Ok(()) => return Ok(()),
            Err(EntDbError::Forbidden) => {}
            Err(e) => return Err(e),
        }
        let ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_exa_sujet_auteur WHERE etablissement_id = $1 AND epreuve_id = $2 AND user_id = $3)")
            .bind(etab).bind(epreuve).bind(acteur).fetch_one(conn).await.map_err(db)?;
        if ok { Ok(()) } else { Err(EntDbError::Forbidden) }
    }

    pub async fn examens_sujet_auteur_ajouter_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, epreuve: Uuid, user: Uuid) -> Result<(), EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2 AND role NOT IN ('parent', 'eleve'))")
            .bind(etab).bind(user).fetch_one(&mut *tx).await.map_err(db)?;
        if !ok {
            return Err(refus(RefusMetier::Invalide, "Cette personne n'est pas un membre du personnel de l'établissement."));
        }
        sqlx::query("INSERT INTO ent_exa_sujet_auteur (id, etablissement_id, epreuve_id, user_id, ajoute_par) VALUES ($1, $2, $3, $4, $5)")
            .bind(Uuid::new_v4()).bind(etab).bind(epreuve).bind(user).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn examens_sujet_auteur_retirer_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, epreuve: Uuid, user: Uuid) -> Result<(), EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("DELETE FROM ent_exa_sujet_auteur WHERE etablissement_id = $1 AND epreuve_id = $2 AND user_id = $3")
            .bind(etab).bind(epreuve).bind(user).execute(&mut *tx).await.map_err(db)?.rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Dépose une nouvelle version d'une variante (EXA-170). Après un gel, la nouvelle version doit être validée à nouveau.
    pub async fn examens_sujet_deposer_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, epreuve: Uuid, n: NouveauSujet) -> Result<Uuid, EntDbError> {
        self.exa_sujet_inserer(etab, acteur, role, epreuve, Uuid::new_v4(), n).await
    }

    async fn exa_sujet_inserer(&self, etab: Uuid, acteur: Uuid, role: &str, epreuve: Uuid, id: Uuid, n: NouveauSujet) -> Result<Uuid, EntDbError> {
        if !VARIANTES.contains(&n.variante.as_str()) {
            return Err(refus(RefusMetier::Invalide, "Variante de sujet inconnue."));
        }
        if n.fichier_ref.trim().is_empty() || n.fichier_ref.chars().count() > 300 || n.empreinte.len() != 64 || !n.empreinte.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
            return Err(refus(RefusMetier::Invalide, "Référence du fichier ou empreinte invalide."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.exa_sujet_acces(&mut tx, etab, acteur, role, epreuve).await?;
        let ok: Option<String> = sqlx::query_scalar("SELECT etat FROM ent_exa_epreuve WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE").bind(etab).bind(epreuve).fetch_optional(&mut *tx).await.map_err(db)?;
        ok.ok_or_else(introuvable)?;
        let version: i32 = sqlx::query_scalar("SELECT COALESCE(max(version), 0) + 1 FROM ent_exa_sujet WHERE etablissement_id = $1 AND epreuve_id = $2 AND variante = $3")
            .bind(etab).bind(epreuve).bind(&n.variante).fetch_one(&mut *tx).await.map_err(db)?;
        sqlx::query("INSERT INTO ent_exa_sujet (id, etablissement_id, epreuve_id, variante, version, fichier_ref, empreinte, depose_par) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)")
            .bind(id).bind(etab).bind(epreuve).bind(&n.variante).bind(version).bind(n.fichier_ref.trim()).bind(&n.empreinte).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        exa_evenement(&mut tx, etab, types::SUJET_DEPOSE, epreuve, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Dépose le fichier lui-même (PDF contrôlé) comme nouvelle version d'une variante. L'objet porte l'identifiant de
    /// la version : un lien ne peut désigner que le fichier déposé ici.
    pub async fn examens_sujet_deposer_fichier_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, epreuve: Uuid, variante: &str, nom: &str, octets: &[u8]) -> Result<Uuid, EntDbError> {
        // Droits avant tout : rien n'est écrit dans le magasin pour un tiers.
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.exa_sujet_acces(&mut tx, etab, acteur, role, epreuve).await?;
        tx.commit().await.map_err(db)?;
        if !VARIANTES.contains(&variante) {
            return Err(refus(RefusMetier::Invalide, "Variante de sujet inconnue."));
        }
        let pdf = self
            .politique_fichiers()
            .valider(UsageFichier::Document, nom.trim(), None, octets)
            .is_ok_and(|v| v.type_fichier == TypeFichier::Pdf);
        if !pdf {
            return Err(refus(RefusMetier::Invalide, "Un sujet se dépose en PDF, non vide et dans la taille permise."));
        }
        let id = Uuid::new_v4();
        let cle = ObjectStore::key_for(etab, ESPACE_SUJETS, id, "pdf");
        let empreinte: String = Sha256::digest(octets).iter().map(|b| format!("{b:02x}")).collect();
        let info = self.objet_put(&cle, octets).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        crate::objets::enregistrer_objet(&mut *tx, etab, &info, Some("application/pdf")).await?;
        tx.commit().await.map_err(db)?;
        let r = self
            .exa_sujet_inserer(etab, acteur, role, epreuve, id, NouveauSujet { variante: variante.to_string(), fichier_ref: cle.clone(), empreinte })
            .await;
        if r.is_err() {
            self.objet_supprimer(&cle).await?;
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            crate::objets::marquer_objet_supprime(&mut *tx, etab, &cle).await?;
            tx.commit().await.map_err(db)?;
        }
        r
    }

    /// Lien court de téléchargement pour la gestion et les auteurs ; le téléchargement est journalisé.
    pub async fn examens_sujet_lien_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, id: Uuid) -> Result<String, EntDbError> {
        let o = self.examens_sujet_ouvrir_for_actor(etab, acteur, role, id, true).await?;
        self.exa_sujet_signer(etab, acteur, id, &o.fichier_ref)
    }

    /// Lien court vers un sujet ou un corrigé **publié** à l'élève candidat ou à ses titulaires ; journalisé.
    pub async fn examens_sujet_publie_lien_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, id: Uuid) -> Result<String, EntDbError> {
        let publie = self.examens_mes_sujets_publies_for_actor(etab, acteur, role).await?;
        let s = publie.into_iter().find(|s| s.sujet_id == id).ok_or_else(introuvable)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("INSERT INTO ent_exa_sujet_acces (id, etablissement_id, sujet_id, user_id, nature) VALUES ($1, $2, $3, $4, 'telechargement')")
            .bind(Uuid::new_v4()).bind(etab).bind(id).bind(acteur).execute(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.exa_sujet_signer(etab, acteur, id, &s.fichier_ref)
    }

    fn exa_sujet_signer(&self, etab: Uuid, acteur: Uuid, id: Uuid, cle: &str) -> Result<String, EntDbError> {
        if cle != ObjectStore::key_for(etab, ESPACE_SUJETS, id, "pdf") {
            return Err(refus(RefusMetier::Conflit, "Cette version n'a pas de fichier déposé dans ScolIA."));
        }
        let spec = LinkSpec {
            key: cle.to_string(),
            user_id: acteur,
            etablissement_id: etab,
            disposition: Disposition::Attachment,
            filename: "sujet.pdf".into(),
            mime: "application/pdf".into(),
        };
        self.presigner()
            .issue(&spec, ent_object::presign::now_unix())
            .map(|l| l.url)
            .map_err(|_| refus(RefusMetier::Conflit, "Le téléchargement est indisponible."))
    }

    /// Valide un sujet déposé (gestion : coordonnateur ou direction).
    pub async fn examens_sujet_valider_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, id: Uuid) -> Result<(), EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let epreuve: Option<Uuid> = sqlx::query_scalar(
            "UPDATE ent_exa_sujet SET etat = 'valide', valide_par = $3, valide_le = now() WHERE etablissement_id = $1 AND id = $2 AND etat = 'depose' RETURNING epreuve_id")
            .bind(etab).bind(id).bind(acteur).fetch_optional(&mut *tx).await.map_err(erreur_garde)?;
        let Some(epreuve) = epreuve else {
            let existe: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_exa_sujet WHERE etablissement_id = $1 AND id = $2)").bind(etab).bind(id).fetch_one(&mut *tx).await.map_err(db)?;
            return Err(if existe { refus(RefusMetier::Conflit, "Ce sujet n'est plus à valider.") } else { introuvable() });
        };
        exa_evenement(&mut tx, etab, types::SUJET_VALIDE, epreuve, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Gèle les sujets validés d'une épreuve ; rend le nombre de sujets gelés.
    pub async fn examens_sujets_geler_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, epreuve: Uuid) -> Result<i64, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let existe: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_exa_epreuve WHERE etablissement_id = $1 AND id = $2)").bind(etab).bind(epreuve).fetch_one(&mut *tx).await.map_err(db)?;
        if !existe {
            return Err(introuvable());
        }
        let n = sqlx::query("UPDATE ent_exa_sujet SET etat = 'gele', gele_le = now() WHERE etablissement_id = $1 AND epreuve_id = $2 AND etat = 'valide'")
            .bind(etab).bind(epreuve).execute(&mut *tx).await.map_err(erreur_garde)?.rows_affected() as i64;
        if n > 0 {
            exa_evenement(&mut tx, etab, types::SUJET_GELE, epreuve, acteur).await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    /// « Sujet compromis » (EXA-178) : définitif ; dit si une variante de secours validée peut le remplacer.
    pub async fn examens_sujet_compromettre_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, id: Uuid) -> Result<Compromission, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let epreuve: Option<Uuid> = sqlx::query_scalar(
            "UPDATE ent_exa_sujet SET etat = 'compromis', compromis_par = $3, compromis_le = now() WHERE etablissement_id = $1 AND id = $2 AND etat <> 'compromis' RETURNING epreuve_id")
            .bind(etab).bind(id).bind(acteur).fetch_optional(&mut *tx).await.map_err(erreur_garde)?;
        let Some(epreuve) = epreuve else {
            let existe: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_exa_sujet WHERE etablissement_id = $1 AND id = $2)").bind(etab).bind(id).fetch_one(&mut *tx).await.map_err(db)?;
            return Err(if existe { refus(RefusMetier::Conflit, "Ce sujet est déjà marqué compromis.") } else { introuvable() });
        };
        let secours: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_exa_sujet WHERE etablissement_id = $1 AND epreuve_id = $2 AND variante = 'secours' AND etat IN ('valide', 'gele'))")
            .bind(etab).bind(epreuve).fetch_one(&mut *tx).await.map_err(db)?;
        exa_evenement(&mut tx, etab, types::SUJET_COMPROMIS, epreuve, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(Compromission { secours_disponible: secours })
    }

    /// Les versions déposées (sans fichier) pour la gestion et les auteurs.
    pub async fn examens_sujets_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, epreuve: Uuid) -> Result<Vec<SujetVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.exa_sujet_acces(&mut tx, etab, acteur, role, epreuve).await?;
        let l: Vec<(Uuid, String, i32, String, Uuid, DateTime<Utc>, Option<DateTime<Utc>>, Option<DateTime<Utc>>, Option<DateTime<Utc>>, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT id, variante, version, etat, depose_par, depose_le, valide_le, gele_le, publie_le, banque_le FROM ent_exa_sujet WHERE etablissement_id = $1 AND epreuve_id = $2 ORDER BY variante, version LIMIT 500")
            .bind(etab).bind(epreuve).fetch_all(&mut *tx).await.map_err(db)?;
        let a_geler: bool = sqlx::query_scalar(
            "SELECT COALESCE((SELECT now() >= debut - make_interval(days => COALESCE((SELECT gel_sujet_jours FROM ent_exa_regle WHERE etablissement_id = $1), 2)::int)
                        AND now() < debut FROM ent_exa_epreuve WHERE etablissement_id = $1 AND id = $2), false)")
            .bind(etab).bind(epreuve).fetch_one(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(|(id, variante, version, etat, depose_par, depose_le, valide_le, gele_le, publie_le, banque_le)| SujetVue { gel_a_faire: a_geler && (etat == "depose" || etat == "valide"), id, variante, version, etat, depose_par, depose_le, valide_le, gele_le, publie_le, banque_le }).collect())
    }

    /// EXA-179 : publie (ou retire) un sujet ou un corrigé aux élèves. Au choix de l'auteur ou de la gestion, **après la fin
    /// de l'épreuve** seulement (R-EX14).
    pub async fn examens_sujet_publier_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, id: Uuid, publier: bool) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<(Uuid, String)> = sqlx::query_as("SELECT epreuve_id, etat FROM ent_exa_sujet WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE")
            .bind(etab).bind(id).fetch_optional(&mut *tx).await.map_err(db)?;
        let (epreuve, etat) = r.ok_or(EntDbError::Forbidden)?;
        self.exa_sujet_acces(&mut tx, etab, acteur, role, epreuve).await?;
        if publier {
            if etat != "valide" && etat != "gele" {
                return Err(refus(RefusMetier::Conflit, "Seule une version validée ou gelée se publie."));
            }
            let finie = exa_epreuve_finie(&mut tx, etab, epreuve).await?;
            if !finie {
                return Err(refus(RefusMetier::Conflit, "La publication attend la fin de l'épreuve."));
            }
        }
        sqlx::query("UPDATE ent_exa_sujet SET publie_par = CASE WHEN $3 THEN $4 END, publie_le = CASE WHEN $3 THEN COALESCE(publie_le, now()) END
                      WHERE etablissement_id = $1 AND id = $2 AND etat <> 'compromis'")
            .bind(etab).bind(id).bind(publier).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Verse (ou retire) une version à la banque de sujets : décision de l'auteur ou de la gestion, épreuve tenue seulement.
    pub async fn examens_sujet_banque_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, id: Uuid, verser: bool) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<(Uuid, String)> = sqlx::query_as("SELECT epreuve_id, etat FROM ent_exa_sujet WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE")
            .bind(etab).bind(id).fetch_optional(&mut *tx).await.map_err(db)?;
        let (epreuve, etat) = r.ok_or(EntDbError::Forbidden)?;
        self.exa_sujet_acces(&mut tx, etab, acteur, role, epreuve).await?;
        if verser {
            if etat != "valide" && etat != "gele" {
                return Err(refus(RefusMetier::Conflit, "Seule une version validée ou gelée entre dans la banque."));
            }
            if !exa_epreuve_finie(&mut tx, etab, epreuve).await? {
                return Err(refus(RefusMetier::Conflit, "La banque attend la fin de l'épreuve."));
            }
        }
        sqlx::query("UPDATE ent_exa_sujet SET banque_par = CASE WHEN $3 THEN $4 END, banque_le = CASE WHEN $3 THEN COALESCE(banque_le, now()) END
                      WHERE etablissement_id = $1 AND id = $2 AND etat <> 'compromis'")
            .bind(etab).bind(id).bind(verser).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// La banque, pour les professeurs, la direction et la gestion des examens ; jamais les familles ni les élèves.
    pub async fn examens_banque_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<Vec<SujetBanque>, EntDbError> {
        match ent_auth::Role::parse(role) {
            Some(ent_auth::Role::Prof | ent_auth::Role::Direction) => {}
            Some(ent_auth::Role::Parent | ent_auth::Role::Eleve) | None => return Err(EntDbError::Forbidden),
            Some(_) => self.exa_gestion(etab, acteur, role).await?,
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, Option<String>, String, String, DateTime<Utc>)> = sqlx::query_as(
            "SELECT s.id, ep.libelle, m.libelle, se.titre, s.variante, ep.debut
               FROM ent_exa_sujet s
               JOIN ent_exa_epreuve ep ON ep.etablissement_id = s.etablissement_id AND ep.id = s.epreuve_id
               JOIN ent_exa_session se ON se.etablissement_id = ep.etablissement_id AND se.id = ep.session_id
               LEFT JOIN ent_matiere m ON m.etablissement_id = ep.etablissement_id AND m.id = ep.matiere_id
              WHERE s.etablissement_id = $1 AND s.banque_le IS NOT NULL AND s.etat <> 'compromis'
                AND ep.debut >= now() - make_interval(years => $2)
              ORDER BY m.libelle NULLS LAST, ep.debut DESC, s.variante, s.id LIMIT 500")
            .bind(etab).bind(BANQUE_ANNEES).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(|(sujet_id, epreuve, matiere, session, variante, debut)| SujetBanque { sujet_id, epreuve, matiere, session, variante, debut }).collect())
    }

    /// Lien court vers un sujet de la banque ; le téléchargement est journalisé.
    pub async fn examens_banque_lien_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, id: Uuid) -> Result<String, EntDbError> {
        if !self.examens_banque_for_actor(etab, acteur, role).await?.iter().any(|s| s.sujet_id == id) {
            return Err(introuvable());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let cle: String = sqlx::query_scalar("SELECT fichier_ref FROM ent_exa_sujet WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).fetch_one(&mut *tx).await.map_err(db)?;
        sqlx::query("INSERT INTO ent_exa_sujet_acces (id, etablissement_id, sujet_id, user_id, nature) VALUES ($1, $2, $3, $4, 'telechargement')")
            .bind(Uuid::new_v4()).bind(etab).bind(id).bind(acteur).execute(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.exa_sujet_signer(etab, acteur, id, &cle)
    }

    /// Les sujets et corrigés publiés des épreuves de l'élève connecté ou des enfants du titulaire.
    pub async fn examens_mes_sujets_publies_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<Vec<SujetPublie>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleves: Vec<Uuid> = match ent_auth::Role::parse(role) {
            Some(ent_auth::Role::Parent) => crate::examens_ex6::eleves_convoques_du_titulaire(&mut tx, etab, acteur).await?,
            Some(ent_auth::Role::Eleve) => sqlx::query_scalar("SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2")
                .bind(etab).bind(acteur).fetch_all(&mut *tx).await.map_err(db)?,
            _ => return Err(EntDbError::Forbidden),
        };
        let l: Vec<(Uuid, Uuid, Uuid, String, String, String, String, DateTime<Utc>)> = sqlx::query_as(
            "SELECT s.id, c.eleve_id, ep.id, ep.libelle, s.variante, s.fichier_ref, s.empreinte, s.publie_le
               FROM ent_exa_candidat c
               JOIN ent_exa_epreuve ep ON ep.etablissement_id = c.etablissement_id AND ep.id = c.epreuve_id AND ep.etat = 'prevue'
               JOIN ent_exa_sujet s ON s.etablissement_id = ep.etablissement_id AND s.epreuve_id = ep.id AND s.publie_le IS NOT NULL AND s.etat <> 'compromis'
              WHERE c.etablissement_id = $1 AND c.eleve_id = ANY($2) AND c.retire_le IS NULL AND c.statut = 'inscrit'
              ORDER BY ep.debut DESC, s.variante, s.version DESC LIMIT 200")
            .bind(etab).bind(&eleves).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(|(sujet_id, eleve_id, epreuve_id, libelle, variante, fichier_ref, empreinte, publie_le)| SujetPublie { sujet_id, eleve_id, epreuve_id, libelle, variante, fichier_ref, empreinte, publie_le }).collect())
    }

    /// Ouvre ou télécharge un sujet : rend la référence du fichier et **journalise** l'accès (R-EX14). Jamais le contenu.
    pub async fn examens_sujet_ouvrir_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, id: Uuid, telechargement: bool) -> Result<OuvertureSujet, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<(Uuid, String, String, i32)> = sqlx::query_as("SELECT epreuve_id, fichier_ref, empreinte, version FROM ent_exa_sujet WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).fetch_optional(&mut *tx).await.map_err(db)?;
        let (epreuve, fichier_ref, empreinte, version) = r.ok_or_else(|| EntDbError::Forbidden)?;
        self.exa_sujet_acces(&mut tx, etab, acteur, role, epreuve).await?;
        sqlx::query("INSERT INTO ent_exa_sujet_acces (id, etablissement_id, sujet_id, user_id, nature) VALUES ($1, $2, $3, $4, $5)")
            .bind(Uuid::new_v4()).bind(etab).bind(id).bind(acteur).bind(if telechargement { "telechargement" } else { "ouverture" }).execute(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(OuvertureSujet { fichier_ref, empreinte, version })
    }

    /// Journal des accès aux sujets d'une épreuve (gestion).
    pub async fn examens_sujets_journal_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, epreuve: Uuid) -> Result<Vec<AccesVue>, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, i32, String, Uuid, String, DateTime<Utc>)> = sqlx::query_as(
            "SELECT s.id, s.version, s.variante, a.user_id, a.nature, a.acces_le FROM ent_exa_sujet_acces a
               JOIN ent_exa_sujet s ON s.etablissement_id = a.etablissement_id AND s.id = a.sujet_id
              WHERE a.etablissement_id = $1 AND s.epreuve_id = $2 ORDER BY a.acces_le DESC, a.id LIMIT 1000")
            .bind(etab).bind(epreuve).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(|(sujet_id, version, variante, user_id, nature, acces_le)| AccesVue { sujet_id, version, variante, user_id, nature, acces_le }).collect())
    }

    /// Lot d'impression : exemplaires par salle et par variante (EXA-175). Un candidat avec la mesure « agrandissement_sujets » reçoit
    /// l'agrandi, avec « police_adaptee » la police adaptée, sinon le standard (l'agrandissement l'emporte).
    pub async fn examens_impression_lot_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, epreuve: Uuid) -> Result<Vec<LigneLot>, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_exa_epreuve WHERE etablissement_id = $1 AND id = $2)").bind(etab).bind(epreuve).fetch_one(&mut *tx).await.map_err(db)?;
        if !ok {
            return Err(introuvable());
        }
        let l: Vec<(Uuid, String, i64)> = sqlx::query_as(
            "SELECT p.salle_epreuve_id,
                    CASE WHEN EXISTS (SELECT 1 FROM ent_exa_mesure_application m JOIN ent_exa_mesure_ref r ON r.etablissement_id = m.etablissement_id AND r.id = m.mesure_ref_id
                                       WHERE m.etablissement_id = p.etablissement_id AND m.candidat_id = p.candidat_id AND r.code = 'agrandissement_sujets') THEN 'agrandi'
                         WHEN EXISTS (SELECT 1 FROM ent_exa_mesure_application m JOIN ent_exa_mesure_ref r ON r.etablissement_id = m.etablissement_id AND r.id = m.mesure_ref_id
                                       WHERE m.etablissement_id = p.etablissement_id AND m.candidat_id = p.candidat_id AND r.code = 'police_adaptee') THEN 'police_adaptee'
                         ELSE 'standard' END AS variante, count(*)
               FROM ent_exa_place p
               JOIN ent_exa_salle s ON s.etablissement_id = p.etablissement_id AND s.id = p.salle_epreuve_id AND s.epreuve_id = $2
               JOIN ent_exa_candidat c ON c.etablissement_id = p.etablissement_id AND c.id = p.candidat_id AND c.retire_le IS NULL AND c.statut = 'inscrit'
              WHERE p.etablissement_id = $1 GROUP BY 1, 2 ORDER BY 1, 2")
            .bind(etab).bind(epreuve).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(|(salle_epreuve_id, variante, exemplaires)| LigneLot { salle_epreuve_id, variante, exemplaires }).collect())
    }

    /// Trace « imprimé le … par … » ; seulement pour un sujet validé ou gelé.
    pub async fn examens_impression_tracer_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, sujet: Uuid, salle: Option<Uuid>, exemplaires: i16) -> Result<(), EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        if !(1..=1000).contains(&exemplaires) {
            return Err(refus(RefusMetier::Invalide, "De 1 à 1000 exemplaires."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<(Uuid, String)> = sqlx::query_as("SELECT epreuve_id, etat FROM ent_exa_sujet WHERE etablissement_id = $1 AND id = $2").bind(etab).bind(sujet).fetch_optional(&mut *tx).await.map_err(db)?;
        let (epreuve, etat) = r.ok_or_else(introuvable)?;
        if etat != "valide" && etat != "gele" {
            return Err(refus(RefusMetier::Conflit, "Seul un sujet validé ou gelé s'imprime."));
        }
        if let Some(s) = salle {
            let de_l_epreuve: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_exa_salle WHERE etablissement_id = $1 AND id = $2 AND epreuve_id = $3)").bind(etab).bind(s).bind(epreuve).fetch_one(&mut *tx).await.map_err(db)?;
            if !de_l_epreuve {
                return Err(introuvable());
            }
        }
        sqlx::query("INSERT INTO ent_exa_sujet_impression (id, etablissement_id, sujet_id, salle_epreuve_id, exemplaires, imprime_par) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(Uuid::new_v4()).bind(etab).bind(sujet).bind(salle).bind(exemplaires).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        exa_evenement(&mut tx, etab, types::SUJET_IMPRIME, epreuve, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}
