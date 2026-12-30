//! Socle 37 orientation, lot OR5 : Affelnet, campagne, vœux préparés ou déclarés, liste de saisie, résultats par tour, inscription
//! effective (`37_ORIENTATION.md` §10 ; ORI-200 à 219, R-OR11 à R-OR16, R-OR30). Migration 2746.
//!
//! - **ScolIA prépare et trace, il ne transmet rien** (R-OR12) : la liste de saisie dit ce qui manque ; « saisi dans Affelnet le … » est
//!   horodaté et attribué ; toute correction porte un motif ; la trace est en ajout seul.
//! - **Aucun barème, rang ni probabilité d'affectation** (R-OR13) : seul un rang de liste supplémentaire **saisi** est stocké.
//! - **Résultats par tour** : le dernier fait foi, l'historique reste (R-OR14) ; les familles ne voient le résultat qu'**à la date nationale**
//!   paramétrée au calendrier (R-OR16) ; une déclaration de la famille est marquée telle jusqu'à confirmation du secrétariat et n'écrase
//!   jamais une saisie du secrétariat (R-OR30).
//! - **Vœu vers le privé** : la démarche directe est signalée et suivie (R-OR15).
//!   Préparation depuis les vœux définitifs, cohérence avec la décision, import tableur et relance : `orientation_or5_suite.rs`.
//!   Hors lot (D-069) : pièces (7), inscription reçue du socle 3 (ORI-216).

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::orientation_or1::ori_evenement;
use crate::orientation_or2::{annee_ou_courante, texte_libre};
use crate::orientation_or3::Acces;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const AFF_CAMPAGNE: &str = "affectation.campagne_creee";
    pub const AFF_SAISIE_DEMANDEE: &str = "affectation.saisie_demandee";
    pub const AFF_SAISI: &str = "affectation.saisi";
    pub const AFF_RESULTAT: &str = "affectation.resultat";
    pub const AFF_INSCRIT: &str = "affectation.inscrit";
}

const ISSUES: [&str; 3] = ["affecte", "liste_supplementaire", "non_affecte"];

#[derive(Debug, Clone, Deserialize)]
pub struct OuvertureCampagne {
    pub annee_id: Option<Uuid>,
    /// Paramètre de la campagne (jamais codé en dur) ; 10 par défaut.
    pub nb_voeux_max: Option<i16>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CampagneAff {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub nb_voeux_max: i16,
    pub eleves_avec_voeux: i64,
    pub saisis: i64,
    pub saisies_demandees_non_saisies: i64,
    pub affectes: i64,
    pub liste_supplementaire: i64,
    pub non_affectes: i64,
    pub affectes_non_inscrits: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouveauVoeu {
    pub eleve_id: Uuid,
    pub formation_id: Uuid,
    pub rang: i16,
}

#[derive(Debug, Clone, Serialize)]
pub struct VoeuVue {
    pub id: Uuid,
    pub rang: i16,
    pub formation_id: Uuid,
    pub formation: String,
    pub etablissement: String,
    pub uai: Option<String>,
    pub code_bcn: Option<String>,
    pub statut: String,
    pub origine: String,
    /// Vœu vers le privé : démarche directe auprès de l'établissement (R-OR15).
    pub demarche_requise: bool,
    pub demarche_faite_le: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LigneSaisie {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub ine: Option<String>,
    pub voeux: Vec<VoeuVue>,
    /// Ce qui empêche la saisie : `aucun_voeu`, `code_bcn_manquant:<rang>`, `uai_manquant:<rang>`.
    pub manque: Vec<String>,
    pub saisie_demandee: bool,
    pub saisi_le: Option<DateTime<Utc>>,
    /// `ecart_decision` ou `attente_decision` : une alerte, jamais un blocage (R-OR11).
    pub coherence: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouveauResultat {
    pub eleve_id: Uuid,
    pub tour: i16,
    pub issue: String,
    pub formation_id: Option<Uuid>,
    pub rang_liste: Option<i16>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResultatVue {
    pub id: Uuid,
    pub tour: i16,
    pub issue: String,
    pub formation_id: Option<Uuid>,
    pub formation: Option<String>,
    pub etablissement: Option<String>,
    pub rang_liste: Option<i16>,
    /// `secretariat` ou `famille` ; une déclaration de famille non confirmée est marquée telle (R-OR30).
    pub declare_par: String,
    pub confirme: bool,
    pub inscrit_le: Option<NaiveDate>,
    pub actif: bool,
    pub cree_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AffecteNonInscrit {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub tour: i16,
    pub formation: Option<String>,
    pub etablissement: Option<String>,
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
            return refus(
                RefusMetier::Conflit,
                "Ce rang ou cette formation est déjà pris pour cet élève.",
            );
        }
        if d.is_foreign_key_violation() {
            return introuvable();
        }
    }
    db(e)
}

type LigneVoeu = (
    Uuid,
    i16,
    Uuid,
    String,
    String,
    Option<String>,
    Option<String>,
    String,
    String,
    Option<NaiveDate>,
);

const SELECT_VOEU: &str = "SELECT v.id, v.rang, v.formation_id, f.libelle, f.etablissement_libelle, f.uai, f.code_bcn, f.statut, v.origine, v.demarche_faite_le
    FROM ent_ori_aff_voeu v JOIN ent_ori_formation_cible f ON f.etablissement_id = v.etablissement_id AND f.id = v.formation_id";

fn vue_voeu(l: LigneVoeu) -> VoeuVue {
    let (
        id,
        rang,
        formation_id,
        formation,
        etablissement,
        uai,
        code_bcn,
        statut,
        origine,
        demarche_faite_le,
    ) = l;
    let demarche_requise = statut.starts_with("prive");
    VoeuVue {
        id,
        rang,
        formation_id,
        formation,
        etablissement,
        uai,
        code_bcn,
        statut,
        origine,
        demarche_requise,
        demarche_faite_le,
    }
}

/// Campagne de l'année : (id, nombre maximal de vœux).
async fn campagne_de(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Option<Uuid>,
) -> Result<(Uuid, Uuid, i16), EntDbError> {
    let annee = annee_ou_courante(conn, etab, annee).await?;
    let c: Option<(Uuid, i16)> = sqlx::query_as("SELECT id, nb_voeux_max FROM ent_ori_aff_campagne WHERE etablissement_id = $1 AND annee_id = $2").bind(etab).bind(annee).fetch_optional(conn).await.map_err(db)?;
    let (id, nb) = c.ok_or_else(|| {
        refus(
            RefusMetier::Conflit,
            "Aucune campagne d'affectation n'est ouverte pour cette année.",
        )
    })?;
    Ok((id, annee, nb))
}

impl PgEnt {
    // ── Campagne (ORI-200) ──

    pub async fn orientation_aff_campagne_ouvrir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        o: OuvertureCampagne,
    ) -> Result<Uuid, EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        let nb = o.nb_voeux_max.unwrap_or(10);
        if !(1..=30).contains(&nb) {
            return Err(refus(
                RefusMetier::Invalide,
                "Le nombre maximal de vœux va de 1 à 30.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_ou_courante(&mut tx, etab, o.annee_id).await?;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_ori_aff_campagne (id, etablissement_id, annee_id, nb_voeux_max, ouverte_par) VALUES ($1, $2, $3, $4, $5)")
            .bind(id).bind(etab).bind(annee).bind(nb).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        ori_evenement(&mut tx, etab, types::AFF_CAMPAGNE, id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// La campagne de l'année avec ses effectifs (gestionnaires).
    pub async fn orientation_aff_campagne_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Option<Uuid>,
    ) -> Result<CampagneAff, EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (id, annee, nb) = campagne_de(&mut tx, etab, annee).await?;
        type L = (i64, i64, i64, i64, i64, i64, i64);
        let l: L = sqlx::query_as(
            "SELECT (SELECT count(DISTINCT eleve_id) FROM ent_ori_aff_voeu WHERE etablissement_id = $1 AND campagne_id = $2 AND retire_le IS NULL),
                    (SELECT count(*) FROM ent_ori_aff_suivi WHERE etablissement_id = $1 AND campagne_id = $2 AND saisi_le IS NOT NULL),
                    (SELECT count(*) FROM ent_ori_aff_suivi WHERE etablissement_id = $1 AND campagne_id = $2 AND saisie_demandee AND saisi_le IS NULL),
                    (SELECT count(*) FROM ent_ori_aff_resultat WHERE etablissement_id = $1 AND campagne_id = $2 AND retire_le IS NULL AND issue = 'affecte'),
                    (SELECT count(*) FROM ent_ori_aff_resultat WHERE etablissement_id = $1 AND campagne_id = $2 AND retire_le IS NULL AND issue = 'liste_supplementaire'),
                    (SELECT count(*) FROM ent_ori_aff_resultat WHERE etablissement_id = $1 AND campagne_id = $2 AND retire_le IS NULL AND issue = 'non_affecte'),
                    (SELECT count(*) FROM ent_ori_aff_resultat WHERE etablissement_id = $1 AND campagne_id = $2 AND retire_le IS NULL AND issue = 'affecte' AND inscrit_le IS NULL)")
            .bind(etab).bind(id).fetch_one(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(CampagneAff {
            id,
            annee_id: annee,
            nb_voeux_max: nb,
            eleves_avec_voeux: l.0,
            saisis: l.1,
            saisies_demandees_non_saisies: l.2,
            affectes: l.3,
            liste_supplementaire: l.4,
            non_affectes: l.5,
            affectes_non_inscrits: l.6,
        })
    }

    // ── Vœux (ORI-202, 203) ──

    /// Ajoute un vœu : l'équipe (gestionnaire ou professeur principal) le prépare ; la famille copie ce qu'elle a saisi au téléservice (facultatif).
    pub async fn orientation_aff_voeu_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: NouveauVoeu,
    ) -> Result<Uuid, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let acces = self
            .ori_acces_eleve(&mut tx, etab, acteur, role, n.eleve_id)
            .await?;
        let (campagne, _, nb) = campagne_de(&mut tx, etab, None).await?;
        if !(1..=nb).contains(&n.rang) {
            return Err(refus(
                RefusMetier::Invalide,
                "Rang hors du nombre de vœux autorisés par la campagne.",
            ));
        }
        let ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_ori_formation_cible WHERE etablissement_id = $1 AND id = $2 AND archive_le IS NULL)").bind(etab).bind(n.formation_id).fetch_one(&mut *tx).await.map_err(db)?;
        if !ok {
            return Err(introuvable());
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_ori_aff_voeu (id, etablissement_id, campagne_id, eleve_id, rang, formation_id, origine, saisi_par) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)")
            .bind(id).bind(etab).bind(campagne).bind(n.eleve_id).bind(n.rang).bind(n.formation_id).bind(if acces == Acces::Famille { "famille" } else { "equipe" }).bind(acteur)
            .execute(&mut *tx).await.map_err(erreur_garde)?;
        // Un vœu change la liste à saisir : une saisie déjà cochée est à refaire (la trace garde l'historique).
        sqlx::query("UPDATE ent_ori_aff_suivi SET saisi_le = NULL, saisi_par = NULL, modifie_le = now() WHERE etablissement_id = $1 AND campagne_id = $2 AND eleve_id = $3 AND saisi_le IS NOT NULL")
            .bind(etab).bind(campagne).bind(n.eleve_id).execute(&mut *tx).await.map_err(erreur_garde)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Retire un vœu : un gestionnaire ou le professeur principal retire tout ; la famille ne retire que ce qu'elle a déclaré.
    pub async fn orientation_aff_voeu_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, campagne, origine): (Uuid, Uuid, String) = sqlx::query_as("SELECT eleve_id, campagne_id, origine FROM ent_ori_aff_voeu WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL FOR NO KEY UPDATE")
            .bind(etab).bind(id).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        let acces = self
            .ori_acces_eleve(&mut tx, etab, acteur, role, eleve)
            .await?;
        if acces == Acces::Famille && origine != "famille" {
            return Err(EntDbError::Forbidden);
        }
        sqlx::query(
            "UPDATE ent_ori_aff_voeu SET retire_le = now() WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(erreur_garde)?;
        sqlx::query("UPDATE ent_ori_aff_suivi SET saisi_le = NULL, saisi_par = NULL, modifie_le = now() WHERE etablissement_id = $1 AND campagne_id = $2 AND eleve_id = $3 AND saisi_le IS NOT NULL")
            .bind(etab).bind(campagne).bind(eleve).execute(&mut *tx).await.map_err(erreur_garde)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Les vœux d'un élève (équipe habilitée ou famille), par rang.
    pub async fn orientation_aff_voeux_eleve_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Vec<VoeuVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.ori_acces_eleve(&mut tx, etab, acteur, role, eleve)
            .await?;
        let (campagne, _, _) = campagne_de(&mut tx, etab, None).await?;
        let l: Vec<LigneVoeu> = sqlx::query_as(&format!("{SELECT_VOEU} WHERE v.etablissement_id = $1 AND v.campagne_id = $2 AND v.eleve_id = $3 AND v.retire_le IS NULL ORDER BY v.rang LIMIT 40"))
            .bind(etab).bind(campagne).bind(eleve).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(vue_voeu).collect())
    }

    /// Marque la démarche directe faite auprès d'un établissement privé (ORI-208, R-OR15).
    pub async fn orientation_aff_demarche_faite_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        voeu: Uuid,
        le: NaiveDate,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, statut): (Uuid, String) = sqlx::query_as("SELECT v.eleve_id, f.statut FROM ent_ori_aff_voeu v JOIN ent_ori_formation_cible f ON f.etablissement_id = v.etablissement_id AND f.id = v.formation_id
                                                               WHERE v.etablissement_id = $1 AND v.id = $2 AND v.retire_le IS NULL FOR NO KEY UPDATE OF v")
            .bind(etab).bind(voeu).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        if self
            .ori_acces_eleve(&mut tx, etab, acteur, role, eleve)
            .await?
            == Acces::Famille
        {
            return Err(EntDbError::Forbidden);
        }
        if !statut.starts_with("prive") {
            return Err(refus(
                RefusMetier::Conflit,
                "Seul un vœu vers le privé appelle une démarche directe.",
            ));
        }
        sqlx::query("UPDATE ent_ori_aff_voeu SET demarche_faite_le = $3 WHERE etablissement_id = $1 AND id = $2").bind(etab).bind(voeu).bind(le).execute(&mut *tx).await.map_err(erreur_garde)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ── Liste de saisie et trace « saisi dans Affelnet » (ORI-204, 206, 207, 218) ──

    /// La famille demande que l'établissement saisisse à sa place.
    pub async fn orientation_aff_saisie_demander_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if self
            .ori_acces_eleve(&mut tx, etab, acteur, role, eleve)
            .await?
            != Acces::Famille
        {
            return Err(EntDbError::Forbidden);
        }
        let (campagne, _, _) = campagne_de(&mut tx, etab, None).await?;
        sqlx::query("INSERT INTO ent_ori_aff_suivi (etablissement_id, campagne_id, eleve_id, saisie_demandee) VALUES ($1, $2, $3, true)
                     ON CONFLICT (etablissement_id, campagne_id, eleve_id) DO UPDATE SET saisie_demandee = true, modifie_le = now()")
            .bind(etab).bind(campagne).bind(eleve).execute(&mut *tx).await.map_err(erreur_garde)?;
        sqlx::query("INSERT INTO ent_ori_aff_trace (id, etablissement_id, campagne_id, eleve_id, action, par) VALUES ($1, $2, $3, $4, 'demande', $5)")
            .bind(Uuid::new_v4()).bind(etab).bind(campagne).bind(eleve).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        ori_evenement(&mut tx, etab, types::AFF_SAISIE_DEMANDEE, eleve, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Coche « saisi dans Affelnet » (horodaté, par qui) : l'élève doit avoir au moins un vœu.
    pub async fn orientation_aff_saisie_cocher_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<(), EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (campagne, _, _) = campagne_de(&mut tx, etab, None).await?;
        let n: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_ori_aff_voeu WHERE etablissement_id = $1 AND campagne_id = $2 AND eleve_id = $3 AND retire_le IS NULL").bind(etab).bind(campagne).bind(eleve).fetch_one(&mut *tx).await.map_err(db)?;
        if n == 0 {
            return Err(refus(
                RefusMetier::Conflit,
                "Aucun vœu à saisir pour cet élève.",
            ));
        }
        let deja: Option<DateTime<Utc>> = sqlx::query_scalar("SELECT saisi_le FROM ent_ori_aff_suivi WHERE etablissement_id = $1 AND campagne_id = $2 AND eleve_id = $3").bind(etab).bind(campagne).bind(eleve).fetch_optional(&mut *tx).await.map_err(db)?.flatten();
        if deja.is_some() {
            return Err(refus(
                RefusMetier::Conflit,
                "Déjà coché ; corrigez avec un motif pour le refaire.",
            ));
        }
        sqlx::query("INSERT INTO ent_ori_aff_suivi (etablissement_id, campagne_id, eleve_id, saisi_le, saisi_par) VALUES ($1, $2, $3, now(), $4)
                     ON CONFLICT (etablissement_id, campagne_id, eleve_id) DO UPDATE SET saisi_le = now(), saisi_par = $4, modifie_le = now()")
            .bind(etab).bind(campagne).bind(eleve).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        sqlx::query("INSERT INTO ent_ori_aff_trace (id, etablissement_id, campagne_id, eleve_id, action, par) VALUES ($1, $2, $3, $4, 'saisie', $5)")
            .bind(Uuid::new_v4()).bind(etab).bind(campagne).bind(eleve).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        ori_evenement(&mut tx, etab, types::AFF_SAISI, eleve, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Corrige une saisie cochée par erreur (motif obligatoire, COR-37) : la coche est levée, la trace garde l'historique.
    pub async fn orientation_aff_saisie_corriger_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        motif: String,
    ) -> Result<(), EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        if !texte_libre(&motif, 500) {
            return Err(refus(
                RefusMetier::Invalide,
                "Le motif est obligatoire (500 caractères au plus).",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (campagne, _, _) = campagne_de(&mut tx, etab, None).await?;
        let n = sqlx::query("UPDATE ent_ori_aff_suivi SET saisi_le = NULL, saisi_par = NULL, modifie_le = now() WHERE etablissement_id = $1 AND campagne_id = $2 AND eleve_id = $3 AND saisi_le IS NOT NULL")
            .bind(etab).bind(campagne).bind(eleve).execute(&mut *tx).await.map_err(erreur_garde)?.rows_affected();
        if n == 0 {
            return Err(refus(
                RefusMetier::Conflit,
                "Rien n'est coché pour cet élève.",
            ));
        }
        sqlx::query("INSERT INTO ent_ori_aff_trace (id, etablissement_id, campagne_id, eleve_id, action, motif, par) VALUES ($1, $2, $3, $4, 'correction', $5, $6)")
            .bind(Uuid::new_v4()).bind(etab).bind(campagne).bind(eleve).bind(motif.trim()).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// La liste de saisie du secrétariat : les élèves qui ont des vœux ou dont la famille demande la saisie, avec ce qui manque.
    pub async fn orientation_aff_liste_saisie_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<LigneSaisie>, EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (campagne, annee, _) = campagne_de(&mut tx, etab, None).await?;
        type E = (
            Uuid,
            String,
            String,
            Option<String>,
            bool,
            Option<DateTime<Utc>>,
        );
        let eleves: Vec<E> = sqlx::query_as(
            "SELECT e.id, e.nom, e.prenom, e.ine, COALESCE(s.saisie_demandee, false), s.saisi_le
               FROM ent_eleve e LEFT JOIN ent_ori_aff_suivi s ON s.etablissement_id = e.etablissement_id AND s.campagne_id = $2 AND s.eleve_id = e.id
              WHERE e.etablissement_id = $1 AND (COALESCE(s.saisie_demandee, false) OR EXISTS (SELECT 1 FROM ent_ori_aff_voeu v WHERE v.etablissement_id = e.etablissement_id AND v.campagne_id = $2 AND v.eleve_id = e.id AND v.retire_le IS NULL))
              ORDER BY (s.saisi_le IS NOT NULL), e.nom, e.prenom, e.id LIMIT 1000")
            .bind(etab).bind(campagne).fetch_all(&mut *tx).await.map_err(db)?;
        let ids: Vec<Uuid> = eleves.iter().map(|e| e.0).collect();
        let voeux: Vec<(Uuid, Uuid, i16, Uuid, String, String, Option<String>, Option<String>, String, String, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT v.eleve_id, v.id, v.rang, v.formation_id, f.libelle, f.etablissement_libelle, f.uai, f.code_bcn, f.statut, v.origine, v.demarche_faite_le
               FROM ent_ori_aff_voeu v JOIN ent_ori_formation_cible f ON f.etablissement_id = v.etablissement_id AND f.id = v.formation_id
              WHERE v.etablissement_id = $1 AND v.campagne_id = $2 AND v.eleve_id = ANY($3) AND v.retire_le IS NULL ORDER BY v.eleve_id, v.rang")
            .bind(etab).bind(campagne).bind(&ids).fetch_all(&mut *tx).await.map_err(db)?;
        let coherences =
            crate::orientation_or5_suite::coherence_voeux(&mut tx, etab, annee, &ids).await?;
        tx.commit().await.map_err(db)?;
        Ok(eleves
            .into_iter()
            .map(|(eleve_id, nom, prenom, ine, saisie_demandee, saisi_le)| {
                let v: Vec<VoeuVue> = voeux
                    .iter()
                    .filter(|x| x.0 == eleve_id)
                    .map(|x| {
                        vue_voeu((
                            x.1,
                            x.2,
                            x.3,
                            x.4.clone(),
                            x.5.clone(),
                            x.6.clone(),
                            x.7.clone(),
                            x.8.clone(),
                            x.9.clone(),
                            x.10,
                        ))
                    })
                    .collect();
                let mut manque = Vec::new();
                if v.is_empty() {
                    manque.push("aucun_voeu".to_string());
                }
                for x in &v {
                    if x.code_bcn.is_none() {
                        manque.push(format!("code_bcn_manquant:{}", x.rang));
                    }
                    if x.uai.is_none() {
                        manque.push(format!("uai_manquant:{}", x.rang));
                    }
                }
                let coherence = coherences.get(&eleve_id).cloned();
                LigneSaisie {
                    eleve_id,
                    nom,
                    prenom,
                    ine,
                    voeux: v,
                    manque,
                    saisie_demandee,
                    saisi_le,
                    coherence,
                }
            })
            .collect())
    }

    // ── Résultats et inscription (ORI-211, 213, 215, 217) ──

    pub(crate) async fn resultat_inserer(
        &self,
        tx: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        n: &NouveauResultat,
        declare_par: &str,
    ) -> Result<Uuid, EntDbError> {
        if !(1..=3).contains(&n.tour)
            || !ISSUES.contains(&n.issue.as_str())
            || (n.issue == "affecte") != n.formation_id.is_some()
                && n.issue != "liste_supplementaire"
            || (n.issue == "liste_supplementaire") != n.rang_liste.is_some()
            || n.rang_liste.is_some_and(|r| !(1..=9999).contains(&r))
        {
            return Err(refus(RefusMetier::Invalide, "Tour de 1 à 3 ; affecté : formation ; liste supplémentaire : rang saisi ; non affecté : rien d'autre."));
        }
        if let Some(f) = n.formation_id {
            let ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_ori_formation_cible WHERE etablissement_id = $1 AND id = $2)").bind(etab).bind(f).fetch_one(&mut *tx).await.map_err(db)?;
            if !ok {
                return Err(introuvable());
            }
        }
        let (campagne, _, _) = campagne_de(tx, etab, None).await?;
        let actif: Option<(Uuid, String)> = sqlx::query_as("SELECT id, declare_par FROM ent_ori_aff_resultat WHERE etablissement_id = $1 AND campagne_id = $2 AND eleve_id = $3 AND tour = $4 AND retire_le IS NULL FOR UPDATE")
            .bind(etab).bind(campagne).bind(n.eleve_id).bind(n.tour).fetch_optional(&mut *tx).await.map_err(db)?;
        if let Some((id, par)) = actif {
            // Une déclaration de la famille n'efface jamais une saisie du secrétariat (R-OR30) ; l'inverse remplace, l'historique reste (R-OR14).
            if declare_par == "famille" && par == "secretariat" {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Le secrétariat a déjà saisi ce tour.",
                ));
            }
            sqlx::query("UPDATE ent_ori_aff_resultat SET retire_le = now() WHERE etablissement_id = $1 AND id = $2").bind(etab).bind(id).execute(&mut *tx).await.map_err(erreur_garde)?;
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_ori_aff_resultat (id, etablissement_id, campagne_id, eleve_id, tour, issue, formation_id, rang_liste, declare_par, saisi_par) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)")
            .bind(id).bind(etab).bind(campagne).bind(n.eleve_id).bind(n.tour).bind(&n.issue).bind(n.formation_id).bind(n.rang_liste).bind(declare_par).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        ori_evenement(tx, etab, types::AFF_RESULTAT, id, acteur).await?;
        Ok(id)
    }

    /// Saisit le résultat d'un tour pour un élève (secrétariat) ; remplace le précédent du même tour, l'historique reste.
    pub async fn orientation_aff_resultat_saisir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: NouveauResultat,
    ) -> Result<Uuid, EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ok: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2)",
        )
        .bind(etab)
        .bind(n.eleve_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !ok {
            return Err(introuvable());
        }
        let id = self
            .resultat_inserer(&mut tx, etab, acteur, &n, "secretariat")
            .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// La famille déclare le résultat reçu au téléservice : marqué « déclaré par la famille » jusqu'à confirmation (R-OR30).
    pub async fn orientation_aff_resultat_declarer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: NouveauResultat,
    ) -> Result<Uuid, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if self
            .ori_acces_eleve(&mut tx, etab, acteur, role, n.eleve_id)
            .await?
            != Acces::Famille
        {
            return Err(EntDbError::Forbidden);
        }
        let id = self
            .resultat_inserer(&mut tx, etab, acteur, &n, "famille")
            .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Le secrétariat confirme une déclaration de famille (ORI-371).
    pub async fn orientation_aff_resultat_confirmer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_ori_aff_resultat SET confirme_par = $3, confirme_le = now() WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL AND confirme_le IS NULL")
            .bind(etab).bind(id).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?.rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Les résultats d'un élève. L'équipe habilitée voit tout ; la famille ne voit les résultats du secrétariat qu'**à la date nationale**
    /// du calendrier (R-OR16) et ses propres déclarations à tout moment.
    pub async fn orientation_aff_resultats_eleve_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Vec<ResultatVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let acces = self
            .ori_acces_eleve(&mut tx, etab, acteur, role, eleve)
            .await?;
        let (campagne, annee, _) = campagne_de(&mut tx, etab, None).await?;
        type L = (
            Uuid,
            i16,
            String,
            Option<Uuid>,
            Option<String>,
            Option<String>,
            Option<i16>,
            String,
            bool,
            Option<NaiveDate>,
            bool,
            DateTime<Utc>,
        );
        let l: Vec<L> = sqlx::query_as(
            "SELECT r.id, r.tour, r.issue, r.formation_id, f.libelle, f.etablissement_libelle, r.rang_liste, r.declare_par, r.confirme_le IS NOT NULL, r.inscrit_le, r.retire_le IS NULL, r.cree_le
               FROM ent_ori_aff_resultat r LEFT JOIN ent_ori_formation_cible f ON f.etablissement_id = r.etablissement_id AND f.id = r.formation_id
              WHERE r.etablissement_id = $1 AND r.campagne_id = $2 AND r.eleve_id = $3
                AND ($4 OR r.declare_par = 'famille' OR EXISTS (SELECT 1 FROM ent_ori_calendrier_date d WHERE d.etablissement_id = r.etablissement_id AND d.annee_id = $5
                       AND d.nature = 'affelnet_resultats' AND d.retire_le IS NULL AND d.le <= ent_aujourdhui_etab($1)))
              ORDER BY r.tour, r.cree_le, r.id LIMIT 100")
            .bind(etab).bind(campagne).bind(eleve).bind(acces != Acces::Famille).bind(annee).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .filter(|x| acces != Acces::Famille || x.10)
            .map(
                |(
                    id,
                    tour,
                    issue,
                    formation_id,
                    formation,
                    etablissement,
                    rang_liste,
                    declare_par,
                    confirme,
                    inscrit_le,
                    actif,
                    cree_le,
                )| ResultatVue {
                    id,
                    tour,
                    issue,
                    formation_id,
                    formation,
                    etablissement,
                    rang_liste,
                    declare_par,
                    confirme,
                    inscrit_le,
                    actif,
                    cree_le,
                },
            )
            .collect())
    }

    /// Déclare l'inscription effective au lycée d'accueil (ORI-215) : la famille (résultat visible pour elle) ou le secrétariat ; une seule fois.
    pub async fn orientation_aff_inscription_declarer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        resultat: Uuid,
        le: Option<NaiveDate>,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, issue, par, inscrit): (Uuid, String, String, Option<NaiveDate>) = sqlx::query_as(
            "SELECT eleve_id, issue, declare_par, inscrit_le FROM ent_ori_aff_resultat WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL FOR NO KEY UPDATE")
            .bind(etab).bind(resultat).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        let acces = self
            .ori_acces_eleve(&mut tx, etab, acteur, role, eleve)
            .await?;
        if acces == Acces::ProfPrincipal {
            return Err(EntDbError::Forbidden);
        }
        if acces == Acces::Famille && par != "famille" {
            // Une famille ne déclare l'inscription que d'un résultat qu'elle peut voir (publié) ; on réutilise la lecture filtrée.
            let vu = self
                .orientation_aff_resultats_eleve_for_actor(etab, acteur, role, eleve)
                .await?;
            if !vu.iter().any(|v| v.id == resultat) {
                return Err(introuvable());
            }
        }
        if issue != "affecte" {
            return Err(refus(
                RefusMetier::Conflit,
                "Seul un élève affecté s'inscrit.",
            ));
        }
        if inscrit.is_some() {
            return Err(refus(
                RefusMetier::Conflit,
                "L'inscription est déjà déclarée.",
            ));
        }
        sqlx::query("UPDATE ent_ori_aff_resultat SET inscrit_le = COALESCE($3, ent_aujourdhui_etab($1)), inscription_declaree_par = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(resultat).bind(le).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        ori_evenement(&mut tx, etab, types::AFF_INSCRIT, resultat, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Les affectés pas encore inscrits (ORI-217) : liste de relance du secrétariat et de la direction.
    pub async fn orientation_aff_non_inscrits_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<AffecteNonInscrit>, EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (campagne, _, _) = campagne_de(&mut tx, etab, None).await?;
        let l: Vec<(Uuid, String, String, i16, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT e.id, e.nom, e.prenom, r.tour, f.libelle, f.etablissement_libelle
               FROM ent_ori_aff_resultat r JOIN ent_eleve e ON e.etablissement_id = r.etablissement_id AND e.id = r.eleve_id
               LEFT JOIN ent_ori_formation_cible f ON f.etablissement_id = r.etablissement_id AND f.id = r.formation_id
              WHERE r.etablissement_id = $1 AND r.campagne_id = $2 AND r.retire_le IS NULL AND r.issue = 'affecte' AND r.inscrit_le IS NULL
              ORDER BY e.nom, e.prenom, e.id LIMIT 1000")
            .bind(etab).bind(campagne).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(eleve_id, nom, prenom, tour, formation, etablissement)| AffecteNonInscrit {
                    eleve_id,
                    nom,
                    prenom,
                    tour,
                    formation,
                    etablissement,
                },
            )
            .collect())
    }
}
