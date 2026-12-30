//! Socle 51, lot PBA10 : **mineurs en travaux réglementés** : registre des déclarations de dérogation de l'établissement (3 ans),
//! alerte d'échéance, **avis d'aptitude** comme fait daté **sans contenu médical** (R-PBA26), formation à la sécurité, encadrant
//! désigné, blocage d'un mineur non conforme (R-PBA25), référents handicap et mobilité. Conception :
//! `docs/socles/51_POST_BAC_APPRENTISSAGE.md` §14.3, §20.8.
//!
//! * L'avis d'aptitude n'a aucune colonne de contenu médical : « apte aux travaux réglementés du lieu X jusqu'au … » et rien d'autre.
//! * La date du jour vient de la base (jour de l'établissement), jamais de l'horloge de la machine ; les fonctions `_le` prennent
//!   la date en argument pour être testées.
//! * Une personne dont la date de naissance est inconnue est traitée comme **mineure** (prudence).

use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{Duration, Months, NaiveDate};
use domain_eleve::DomainError;
use ent_auth::Action;
use sqlx::PgConnection;
use uuid::Uuid;

/// Alerte d'échéance d'une dérogation : nombre de jours avant l'échéance (S-5110).
pub const DEROGATION_ALERTE_JOURS: i64 = 30;

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct Derogation {
    pub id: Uuid,
    pub lieu_libelle: String,
    pub declaree_le: NaiveDate,
    pub echeance: NaiveDate,
    pub retiree_le: Option<NaiveDate>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DerogationEcheance {
    pub id: Uuid,
    pub lieu_libelle: String,
    pub echeance: NaiveDate,
    /// Négatif : déjà échue.
    pub jours_restants: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct Aptitude {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub derogation_id: Uuid,
    pub avis_le: NaiveDate,
    pub valide_jusqu_au: NaiveDate,
    pub formation_securite_le: Option<NaiveDate>,
    pub encadrant_personne_id: Option<Uuid>,
}

const COLS_APT: &str = "id, eleve_id, derogation_id, avis_le, valide_jusqu_au, formation_securite_le, encadrant_personne_id";

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct Referent {
    pub id: Uuid,
    pub nature: String,
    pub personne_id: Uuid,
    pub nom: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
}

/// Conformité d'un jeune pour une séance de travaux réglementés (R-PBA25).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conformite {
    pub mineur: bool,
    /// Ce qui manque, en clair, pour l'affichage au coordinateur ; vide = conforme.
    pub manques: Vec<&'static str>,
}

impl Conformite {
    pub fn conforme(&self) -> bool {
        self.manques.is_empty()
    }
}

/// Atelier déclaré à travaux réglementés (groupe ou activité périscolaire).
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct AtelierReglemente {
    pub id: Uuid,
    pub derogation_id: Uuid,
    pub lieu_libelle: String,
    pub groupe_id: Option<Uuid>,
    pub activite_id: Option<Uuid>,
    pub libelle: String,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct CibleDeclarable {
    /// `groupe` ou `activite`.
    pub nature: String,
    pub id: Uuid,
    pub libelle: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InscritAtelier {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub mineur: bool,
    pub manques: Vec<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct PersonneInterne {
    pub personne_id: Uuid,
    pub nom: String,
}

/// Cible d'une inscription que la garde doit contrôler.
#[derive(Debug, Clone, Copy)]
pub(crate) enum CibleAtelier {
    Groupe(Uuid),
    Activite(Uuid),
}

/// Message clair affiché à la personne qui inscrit (il nomme le premier manque et dit quoi faire). Sans donnée de santé.
pub fn message_refus_atelier(manques: &[&str]) -> &'static str {
    match manques.first().copied() {
        Some("dérogation inconnue") | Some("dérogation non valide à cette date") => {
            "inscription impossible : élève mineur en atelier à travaux réglementés, et la dérogation de l'atelier n'est pas valide à cette date (retirée ou échue)"
        }
        Some("avis d'aptitude absent ou échu") => {
            "inscription impossible : élève mineur en atelier à travaux réglementés, sans avis d'aptitude en cours de validité (à enregistrer dans Apprentissage, ateliers réglementés)"
        }
        Some("formation à la sécurité non faite") => {
            "inscription impossible : élève mineur en atelier à travaux réglementés, formation à la sécurité non enregistrée"
        }
        Some("encadrant non désigné") => {
            "inscription impossible : élève mineur en atelier à travaux réglementés, aucun encadrant désigné"
        }
        _ => "inscription impossible : élève mineur non conforme pour des travaux réglementés",
    }
}

pub(crate) async fn conformite_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    derogation: Uuid,
    jour: NaiveDate,
) -> Result<Conformite, EntDbError> {
    let naissance: Option<(Option<NaiveDate>,)> = sqlx::query_as(
        "SELECT date_naissance FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let (naissance,) = naissance.ok_or(EntDbError::Domain(DomainError::NotFound))?;
    let mineur = match naissance.and_then(|n| n.checked_add_months(Months::new(18 * 12))) {
        Some(majorite) => jour < majorite,
        None => true,
    };
    if !mineur {
        return Ok(Conformite {
            mineur: false,
            manques: vec![],
        });
    }
    let mut manques = Vec::new();
    let d: Option<(NaiveDate, NaiveDate, Option<NaiveDate>)> = sqlx::query_as(
        "SELECT declaree_le, echeance, retiree_le FROM ent_derogation_travaux WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(derogation)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    match d {
        None => manques.push("dérogation inconnue"),
        Some((declaree, echeance, retiree)) => {
            if jour < declaree || jour > echeance || retiree.is_some_and(|r| r <= jour) {
                manques.push("dérogation non valide à cette date");
            }
        }
    }
    let a: Option<(Option<NaiveDate>, Option<Uuid>)> = sqlx::query_as(
        "SELECT formation_securite_le, encadrant_personne_id FROM ent_jeune_aptitude \
          WHERE etablissement_id = $1 AND eleve_id = $2 AND derogation_id = $3 AND avis_le <= $4 AND valide_jusqu_au >= $4 \
          ORDER BY avis_le DESC, id DESC LIMIT 1",
    )
    .bind(etab)
    .bind(eleve)
    .bind(derogation)
    .bind(jour)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    match a {
        None => manques.push("avis d'aptitude absent ou échu"),
        Some((formation, encadrant)) => {
            if !formation.is_some_and(|f| f <= jour) {
                manques.push("formation à la sécurité non faite");
            }
            if encadrant.is_none() {
                manques.push("encadrant non désigné");
            }
        }
    }
    Ok(Conformite {
        mineur: true,
        manques,
    })
}

/// Manques de cet élève pour entrer dans cet atelier ce jour-là. Liste vide : atelier non réglementé, majeur ou conforme.
pub(crate) async fn atelier_manques_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    cible: CibleAtelier,
    eleve: Uuid,
    jour: NaiveDate,
) -> Result<Vec<&'static str>, EntDbError> {
    let (sql, id) = match cible {
        CibleAtelier::Groupe(g) => (
            "SELECT derogation_id FROM ent_atelier_reglemente WHERE etablissement_id = $1 AND groupe_id = $2 AND retire_le IS NULL",
            g,
        ),
        CibleAtelier::Activite(a) => (
            "SELECT derogation_id FROM ent_atelier_reglemente WHERE etablissement_id = $1 AND activite_id = $2 AND retire_le IS NULL",
            a,
        ),
    };
    let d: Option<(Uuid,)> = sqlx::query_as(sql)
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
    match d {
        Some((derogation,)) => Ok(conformite_tx(conn, etab, eleve, derogation, jour)
            .await?
            .manques),
        None => Ok(Vec::new()),
    }
}

/// Garde d'inscription utilisée par les services qui placent un élève dans un groupe ou une activité (R-PBA25). L'appelant a déjà
/// contrôlé le droit de l'acteur.
pub(crate) async fn atelier_exiger_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    cible: CibleAtelier,
    eleve: Uuid,
    jour: NaiveDate,
) -> Result<(), EntDbError> {
    let manques = atelier_manques_tx(conn, etab, cible, eleve, jour).await?;
    if manques.is_empty() {
        Ok(())
    } else {
        Err(conflit(message_refus_atelier(&manques)))
    }
}

fn texte(v: &str, max: usize, msg: &'static str) -> Result<String, EntDbError> {
    let t = v.trim();
    if t.is_empty() || t.chars().count() > max {
        return Err(refus(msg));
    }
    Ok(t.to_string())
}

/// Délai d'annonce d'une échéance de dérogation à la direction (jours).
const ALERTE_DEROGATION_JOURS: i64 = 30;

impl PgEnt {
    async fn derogations_exiger(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, Action::ApprentissageDerogations)
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// PBA-227 : déclare une dérogation (lieu, travaux, preuve de date certaine). L'échéance par défaut est à 3 ans ; elle ne peut
    /// pas les dépasser.
    pub async fn derogation_declarer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        lieu: &str,
        travaux_codes: &[String],
        declaree_le: NaiveDate,
        preuve_objet: Uuid,
        echeance: Option<NaiveDate>,
    ) -> Result<Uuid, EntDbError> {
        self.derogations_exiger(etab, acteur, role).await?;
        let lieu = texte(lieu, 200, "lieu requis (200 caractères au plus)")?;
        if travaux_codes.is_empty() || travaux_codes.len() > 40 {
            return Err(refus(
                "au moins un type de travaux réglementés (40 au plus)",
            ));
        }
        let mut codes = Vec::new();
        for c in travaux_codes {
            let c = texte(c, 60, "code de travaux invalide (60 caractères au plus)")?;
            if !codes.contains(&c) {
                codes.push(c);
            }
        }
        let max = declaree_le
            .checked_add_months(Months::new(36))
            .ok_or_else(|| refus("date invalide"))?;
        let echeance = echeance.unwrap_or(max);
        if echeance <= declaree_le || echeance > max {
            return Err(refus(
                "l'échéance d'une dérogation est à 3 ans au plus de sa déclaration",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_derogation_travaux (id, etablissement_id, lieu_libelle, declaree_le, preuve_objet_id, echeance, cree_par_user_id) \
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(id)
        .bind(etab)
        .bind(lieu)
        .bind(declaree_le)
        .bind(preuve_objet)
        .bind(echeance)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for c in &codes {
            sqlx::query("INSERT INTO ent_derogation_travaux_code (etablissement_id, derogation_id, code) VALUES ($1,$2,$3)")
                .bind(etab)
                .bind(id)
                .bind(c)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        crate::postbac_pba8::evenement_apprentissage(
            &mut tx,
            etab,
            "apprentissage.derogation_declaree",
            id,
            Some(acteur),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Retire une dérogation (le registre la garde). Les avis qui s'y rattachent cessent d'ouvrir l'atelier.
    pub async fn derogation_retirer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        derogation: Uuid,
        le: NaiveDate,
    ) -> Result<(), EntDbError> {
        self.derogations_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query("UPDATE ent_derogation_travaux SET retiree_le = $3 WHERE etablissement_id = $1 AND id = $2 AND retiree_le IS NULL")
            .bind(etab)
            .bind(derogation)
            .bind(le)
            .execute(&mut *tx)
            .await
            .map_err(|e| match &e {
                sqlx::Error::Database(d) if d.code().as_deref() == Some("23514") => refus("date de retrait antérieure à la déclaration"),
                _ => db(e),
            })?;
        if r.rows_affected() == 0 {
            return Err(conflit("dérogation introuvable ou déjà retirée"));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn derogations(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<Derogation>, EntDbError> {
        self.derogations_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as("SELECT id, lieu_libelle, declaree_le, echeance, retiree_le FROM ent_derogation_travaux WHERE etablissement_id = $1 ORDER BY echeance, id")
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)
    }

    /// PBA-228 : dérogations en cours qui arrivent à échéance dans `horizon_jours` (ou déjà échues). Jour de l'établissement.
    pub async fn derogations_a_echeance(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        horizon_jours: i64,
    ) -> Result<Vec<DerogationEcheance>, EntDbError> {
        let jour = self.aujourdhui_etablissement(etab).await?;
        self.derogations_a_echeance_le(etab, acteur, role, jour, horizon_jours)
            .await
    }

    pub async fn derogations_a_echeance_le(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jour: NaiveDate,
        horizon_jours: i64,
    ) -> Result<Vec<DerogationEcheance>, EntDbError> {
        self.derogations_exiger(etab, acteur, role).await?;
        if !(0..=365).contains(&horizon_jours) {
            return Err(refus("horizon de 0 à 365 jours"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, NaiveDate)> = sqlx::query_as(
            "SELECT id, lieu_libelle, echeance FROM ent_derogation_travaux \
              WHERE etablissement_id = $1 AND retiree_le IS NULL AND echeance <= $2 ORDER BY echeance, id",
        )
        .bind(etab)
        .bind(jour + Duration::days(horizon_jours))
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, lieu_libelle, echeance)| DerogationEcheance {
                id,
                lieu_libelle,
                echeance,
                jours_restants: (echeance - jour).num_days(),
            })
            .collect())
    }

    /// PBA-228 : avise la direction (une fois à 30 jours, une fois à l'échéance) des dérogations qui expirent. Passage quotidien.
    pub(crate) async fn derogations_alerter(
        &self,
        etab: Uuid,
        jour: NaiveDate,
    ) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, NaiveDate)> = sqlx::query_as(
            "SELECT id, lieu_libelle, echeance FROM ent_derogation_travaux \
              WHERE etablissement_id = $1 AND retiree_le IS NULL AND echeance <= $2 AND echeance >= $3 ORDER BY echeance, id",
        )
        .bind(etab)
        .bind(jour + Duration::days(ALERTE_DEROGATION_JOURS))
        .bind(jour - Duration::days(ALERTE_DEROGATION_JOURS))
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if l.is_empty() {
            return Ok(0);
        }
        let comptes = crate::acces_controle::comptes_avec_action(
            self,
            &mut tx,
            etab,
            jour,
            Action::ApprentissageDerogations,
        )
        .await?;
        for (id, lieu, echeance) in &l {
            let (titre, palier) = if *echeance <= jour {
                ("Dérogation pour travaux réglementés échue", "echue")
            } else {
                (
                    "Dérogation pour travaux réglementés bientôt échue",
                    "proche",
                )
            };
            let corps = format!("Lieu : {lieu}. Échéance : {}.", echeance.format("%d/%m/%Y"));
            let avis = crate::notif_modules::Avis {
                etablissement_id: etab,
                kind: "apprentissage.derogation_echeance",
                titre,
                corps: &corps,
                eleve_id: None,
                objet_id: *id,
                cle: format!("derogation:{id}:{palier}"),
            };
            crate::notif_modules::notifier_comptes(&mut tx, &avis, &comptes).await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(l.len())
    }

    /// PBA-229 : enregistre l'avis d'aptitude d'un jeune pour une dérogation (date et validité seulement, R-PBA26). Un nouvel avis
    /// s'ajoute à l'ancien ; il ne le réécrit pas.
    pub async fn aptitude_enregistrer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        derogation: Uuid,
        avis_le: NaiveDate,
        valide_jusqu_au: NaiveDate,
    ) -> Result<Uuid, EntDbError> {
        self.derogations_exiger(etab, acteur, role).await?;
        if valide_jusqu_au <= avis_le {
            return Err(refus("la validité de l'avis doit suivre sa date"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_jeune_aptitude (id, etablissement_id, eleve_id, derogation_id, avis_le, valide_jusqu_au, cree_par_user_id) \
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(id)
        .bind(etab)
        .bind(eleve)
        .bind(derogation)
        .bind(avis_le)
        .bind(valide_jusqu_au)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(d) if d.code().as_deref() == Some("23503") => EntDbError::Domain(DomainError::NotFound),
            _ => db(e),
        })?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// PBA-230 : consigne la formation à la sécurité (date, formateur) sur l'avis le plus récent du jeune pour cette dérogation.
    pub async fn formation_securite_enregistrer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        aptitude: Uuid,
        le: NaiveDate,
    ) -> Result<(), EntDbError> {
        self.derogations_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query(
            "UPDATE ent_jeune_aptitude SET formation_securite_le = $3, formation_formateur_user_id = $4 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(aptitude)
        .bind(le)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(EntDbError::Domain(DomainError::NotFound));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Désigne l'encadrant compétent (une personne connue de l'établissement).
    pub async fn encadrant_designer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        aptitude: Uuid,
        personne: Uuid,
    ) -> Result<(), EntDbError> {
        self.derogations_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query("UPDATE ent_jeune_aptitude SET encadrant_personne_id = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(aptitude)
            .bind(personne)
            .execute(&mut *tx)
            .await
            .map_err(|e| match &e {
                sqlx::Error::Database(d) if d.code().as_deref() == Some("23503") => EntDbError::Domain(DomainError::NotFound),
                _ => db(e),
            })?;
        if r.rows_affected() == 0 {
            return Err(EntDbError::Domain(DomainError::NotFound));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn aptitudes_du_jeune(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Vec<Aptitude>, EntDbError> {
        self.derogations_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as(&format!("SELECT {COLS_APT} FROM ent_jeune_aptitude WHERE etablissement_id = $1 AND eleve_id = $2 ORDER BY avis_le, id"))
            .bind(etab)
            .bind(eleve)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)
    }

    /// PBA-231 (R-PBA25) : un mineur n'est inscrit à une séance de travaux réglementés qu'avec une dérogation valide (déclarée, non
    /// retirée, non échue), un avis d'aptitude valide ce jour-là, la formation à la sécurité et un encadrant désigné. Un majeur n'est
    /// pas concerné. Appelée par l'inscription à la séance, qui a déjà contrôlé le droit de l'acteur : aucune autorisation ici.
    pub async fn atelier_conformite(
        &self,
        etab: Uuid,
        eleve: Uuid,
        derogation: Uuid,
        jour: NaiveDate,
    ) -> Result<Conformite, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        conformite_tx(&mut tx, etab, eleve, derogation, jour).await
    }

    /// Garde d'inscription : refuse (conflit) un mineur non conforme avec le premier manque en clair.
    pub async fn atelier_inscription_exiger(
        &self,
        etab: Uuid,
        eleve: Uuid,
        derogation: Uuid,
        jour: NaiveDate,
    ) -> Result<(), EntDbError> {
        let c = self
            .atelier_conformite(etab, eleve, derogation, jour)
            .await?;
        if c.conforme() {
            Ok(())
        } else {
            Err(conflit(message_refus_atelier(&c.manques)))
        }
    }

    // ───────────────────────── Ateliers à travaux réglementés (R-PBA25) ─────────────────────────

    /// Déclare qu'un groupe (ou une activité périscolaire) est un atelier à travaux réglementés couvert par cette dérogation.
    /// Une seule cible ; une seule déclaration en cours par cible. Les inscriptions de mineurs y sont ensuite contrôlées.
    pub async fn atelier_reglemente_declarer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        derogation: Uuid,
        groupe: Option<Uuid>,
        activite: Option<Uuid>,
    ) -> Result<Uuid, EntDbError> {
        self.derogations_exiger(etab, acteur, role).await?;
        if groupe.is_some() == activite.is_some() {
            return Err(refus(
                "choisissez un groupe ou une activité (un seul des deux)",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let en_cours: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_derogation_travaux WHERE etablissement_id = $1 AND id = $2 AND retiree_le IS NULL)",
        )
        .bind(etab)
        .bind(derogation)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !en_cours {
            return Err(refus("dérogation inconnue ou retirée"));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_atelier_reglemente (id, etablissement_id, derogation_id, groupe_id, activite_id, cree_par_user_id) \
             VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(id)
        .bind(etab)
        .bind(derogation)
        .bind(groupe)
        .bind(activite)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => conflit("cet atelier est déjà déclaré à travaux réglementés"),
            sqlx::Error::Database(d) if d.code().as_deref() == Some("23503") => EntDbError::Domain(DomainError::NotFound),
            _ => db(e),
        })?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Retire la déclaration (conservée) : les inscriptions ne sont plus contrôlées pour cet atelier.
    pub async fn atelier_reglemente_retirer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        atelier: Uuid,
    ) -> Result<(), EntDbError> {
        self.derogations_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query("UPDATE ent_atelier_reglemente SET retire_le = now() WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL")
            .bind(etab)
            .bind(atelier)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(conflit("déclaration introuvable ou déjà retirée"));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn ateliers_reglementes(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<AtelierReglemente>, EntDbError> {
        self.derogations_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as(
            "SELECT a.id, a.derogation_id, d.lieu_libelle, a.groupe_id, a.activite_id, \
                    COALESCE(NULLIF(g.libelle, ''), g.code, p.libelle, '') AS libelle \
               FROM ent_atelier_reglemente a \
               JOIN ent_derogation_travaux d ON d.etablissement_id = a.etablissement_id AND d.id = a.derogation_id \
               LEFT JOIN ent_groupe g ON g.etablissement_id = a.etablissement_id AND g.id = a.groupe_id \
               LEFT JOIN ent_per_activite p ON p.etablissement_id = a.etablissement_id AND p.id = a.activite_id \
              WHERE a.etablissement_id = $1 AND a.retire_le IS NULL ORDER BY 6, a.id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)
    }

    /// Groupes ouverts et activités que l'on peut déclarer (libellés seulement).
    pub async fn ateliers_cibles(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<CibleDeclarable>, EntDbError> {
        self.derogations_exiger(etab, acteur, role).await?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as(
            "SELECT 'groupe' AS nature, id, COALESCE(NULLIF(libelle, ''), code) AS libelle FROM ent_groupe \
              WHERE etablissement_id = $1 AND (ferme_le IS NULL OR ferme_le >= $2) \
             UNION ALL \
             SELECT 'activite' AS nature, id, libelle FROM ent_per_activite WHERE etablissement_id = $1 \
             ORDER BY 1, 3, 2",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)
    }

    /// Élèves actuellement inscrits à un atelier déclaré, avec ce qui manque à chacun (pour régulariser avant la séance).
    pub async fn atelier_inscrits_conformite(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        atelier: Uuid,
    ) -> Result<Vec<InscritAtelier>, EntDbError> {
        self.derogations_exiger(etab, acteur, role).await?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a: Option<(Uuid, Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
            "SELECT derogation_id, groupe_id, activite_id FROM ent_atelier_reglemente \
              WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL",
        )
        .bind(etab)
        .bind(atelier)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (derogation, groupe, activite) = a.ok_or(EntDbError::Domain(DomainError::NotFound))?;
        let eleves: Vec<(Uuid, String, Option<String>)> = sqlx::query_as(
            "SELECT e.id, e.nom, e.prenom FROM ent_eleve e \
              WHERE e.etablissement_id = $1 AND e.id IN ( \
                    SELECT eleve_id FROM ent_affectation WHERE etablissement_id = $1 AND groupe_id = $2 \
                       AND date_debut <= $4 AND (date_fin IS NULL OR date_fin >= $4) \
                    UNION SELECT eleve_id FROM ent_per_inscription WHERE etablissement_id = $1 AND activite_id = $3 AND etat = 'inscrit') \
              ORDER BY lower(e.nom), lower(coalesce(e.prenom, '')), e.id",
        )
        .bind(etab)
        .bind(groupe)
        .bind(activite)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let ids: Vec<Uuid> = eleves.iter().map(|x| x.0).collect();
        let caches = self
            .eleves_caches_au_tiers_conn(&mut tx, etab, acteur, role, &ids)
            .await?;
        let mut res = Vec::with_capacity(eleves.len());
        for (eleve_id, nom, prenom) in eleves.into_iter().filter(|x| !caches.contains(&x.0)) {
            let c = conformite_tx(&mut tx, etab, eleve_id, derogation, jour).await?;
            res.push(InscritAtelier {
                eleve_id,
                nom,
                prenom: prenom.unwrap_or_default(),
                mineur: c.mineur,
                manques: c.manques,
            });
        }
        Ok(res)
    }

    /// Agents de l'établissement (nom et identifiant de personne seulement) pour désigner un encadrant ou un référent.
    pub async fn apprentissage_personnes_internes(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        q: &str,
    ) -> Result<Vec<PersonneInterne>, EntDbError> {
        self.derogations_exiger(etab, acteur, role).await?;
        let q = q.trim();
        if q.chars().count() < 2 {
            return Ok(Vec::new());
        }
        let motif = format!(
            "%{}%",
            q.replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_")
        );
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as(
            "SELECT p.id AS personne_id, btrim(coalesce(p.prenom, '') || ' ' || p.nom) AS nom \
               FROM ent_agent a JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id \
              WHERE a.etablissement_id = $1 AND p.fusionnee_dans IS NULL \
                AND (p.nom ILIKE $2 OR p.prenom ILIKE $2 OR (coalesce(p.prenom, '') || ' ' || p.nom) ILIKE $2) \
              ORDER BY lower(p.nom), p.id LIMIT 30",
        )
        .bind(etab)
        .bind(motif)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)
    }

    // ───────────────────────── Référents (PBA-232) ─────────────────────────

    /// Désigne le référent handicap ou mobilité à partir de `du` : le précédent est clos la veille.
    pub async fn referent_designer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        nature: &str,
        personne: Uuid,
        du: NaiveDate,
    ) -> Result<Uuid, EntDbError> {
        self.derogations_exiger(etab, acteur, role).await?;
        if !["handicap", "mobilite"].contains(&nature) {
            return Err(refus("nature de référent inconnue (handicap ou mobilite)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a_clore = sqlx::query(
            "UPDATE ent_apprentissage_referent SET au = $3 - 1 WHERE etablissement_id = $1 AND nature = $2 AND au IS NULL AND du < $3",
        )
        .bind(etab)
        .bind(nature)
        .bind(du)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let _ = a_clore;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_apprentissage_referent (id, etablissement_id, nature, personne_id, du, cree_par_user_id) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(id)
            .bind(etab)
            .bind(nature)
            .bind(personne)
            .bind(du)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(|e| match &e {
                sqlx::Error::Database(d) if d.code().as_deref() == Some("23P01") => conflit("un référent de cette nature est déjà en fonction à cette date"),
                sqlx::Error::Database(d) if d.code().as_deref() == Some("23503") => EntDbError::Domain(DomainError::NotFound),
                _ => db(e),
            })?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn referents(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<Referent>, EntDbError> {
        self.derogations_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as(
            "SELECT r.id, r.nature, r.personne_id, btrim(coalesce(p.prenom, '') || ' ' || p.nom) AS nom, r.du, r.au \
               FROM ent_apprentissage_referent r JOIN ent_personne p ON p.etablissement_id = r.etablissement_id AND p.id = r.personne_id \
              WHERE r.etablissement_id = $1 ORDER BY r.nature, r.du, r.id",
        )
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)
    }
}
