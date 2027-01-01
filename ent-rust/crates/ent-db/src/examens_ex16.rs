//! Socle 38 examens, lot EX16 : centre d'examen, pilotage, traçabilité (EXA-400 à 406, 430, 431, 482 à 485). Migration 2775.
//!
//! - **Centre d'examen** (F38-2) : une session de nature `centre_national` reçoit les listes de l'autorité (candidats extérieurs en
//!   données minimales, surveillants convoqués) ; les sujets nationaux restent **hors ScolIA** : on trace seulement leur réception
//!   (heure, coffre, deux témoins), l'ouverture des enveloppes (deux témoins, scellés) et la remise des copies (bordereau), dans cet
//!   ordre. Ces traces sont en ajout seul. Les listes se purgent **après la fin de la session** (EXA-406) ; le rapport de purge ne
//!   garde que des nombres (EXA-484).
//! - **Tableau de bord** (EXA-430, 431) : par session de l'année courante, ce qui est prêt et ce qui pose problème, calculé par
//!   le serveur ; indicateurs de l'année (incidents, mesures servies). Aucune moyenne ni note : R-EX1.
//! - **Traçabilité** : registre des traitements du socle pour l'auditeur (EXA-482), nombre de données conservées sur une personne
//!   (EXA-483, l'extrait complet relève du socle des droits), journal de lecture des décisions d'aménagement (EXA-485).
//!
//! Droits : `examens.session_gerer` pour le centre et le tableau de bord, `conformite.lire` (direction, DPO) pour l'audit.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::examens_ex1::exa_evenement;
use crate::examens_ex12::texte_ok;
use crate::ref_commun::db;
use crate::registre_donnees::REGISTRE;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;
use ent_auth::Action;

pub mod types {
    pub const CENTRE_CANDIDATS_RECUS: &str = "centre.candidats_recus";
    pub const CENTRE_SUJETS_RECUS: &str = "centre.sujets_recus";
    pub const CENTRE_ENVELOPPES_OUVERTES: &str = "centre.enveloppes_ouvertes";
    pub const CENTRE_COPIES_REMISES: &str = "centre.copies_remises";
    pub const CENTRE_PURGE: &str = "centre.purge";
}

const LISTE_MAX: usize = 500;

#[derive(Debug, Clone, Deserialize)]
pub struct NouveauCandidatExterne {
    pub numero: String,
    pub nom: String,
    pub prenom: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CandidatExterneVue {
    pub numero: String,
    pub nom: String,
    pub prenom: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouveauSurveillantCentre {
    pub user_id: Option<Uuid>,
    pub nom: String,
    pub prenom: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SurveillantCentreVue {
    pub user_id: Option<Uuid>,
    pub nom: String,
    pub prenom: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReceptionSujets {
    pub recu_le: DateTime<Utc>,
    pub coffre: String,
    pub temoin_1: Uuid,
    pub temoin_2: Uuid,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OuvertureEnveloppes {
    pub ouverte_le: DateTime<Utc>,
    pub temoin_1: Uuid,
    pub temoin_2: Uuid,
    pub scelles_intacts: bool,
    pub observation: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RemiseCopies {
    pub remis_le: DateTime<Utc>,
    pub nombre_copies: i32,
    pub remis_a: String,
}

/// Où en est la chaîne des sujets nationaux pour une épreuve.
#[derive(Debug, Clone, Serialize)]
pub struct ChaineEpreuve {
    pub epreuve_id: Uuid,
    pub libelle: String,
    pub debut: DateTime<Utc>,
    pub recu_le: Option<DateTime<Utc>>,
    pub coffre: Option<String>,
    pub ouverte_le: Option<DateTime<Utc>>,
    pub scelles_intacts: Option<bool>,
    pub observation: Option<String>,
    pub remis_le: Option<DateTime<Utc>>,
    pub nombre_copies: Option<i32>,
    /// `a_recevoir`, `a_ouvrir`, `a_remettre`, `terminee` : calculé par le serveur.
    pub etape: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SuiviCentre {
    pub session_id: Uuid,
    pub titre: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub candidats_exterieurs: i64,
    pub surveillants_convoques: i64,
    pub purgee: bool,
    pub epreuves: Vec<ChaineEpreuve>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PurgeVue {
    pub session_id: Uuid,
    pub candidats: i32,
    pub surveillants: i32,
    pub purgee_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LigneTableauBord {
    pub session_id: Uuid,
    pub titre: String,
    pub nature: String,
    pub etat: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub epreuves: i64,
    pub epreuves_sans_salle: i64,
    pub salles_sans_responsable: i64,
    pub incidents_ouverts: i64,
    pub candidats: i64,
    /// Candidats qui ont au moins une mesure d'aménagement appliquée : aucune identité ici.
    pub candidats_avec_mesure: i64,
    /// Prête : au moins une épreuve, chacune avec une salle, chaque salle avec un responsable.
    pub prete: bool,
    /// Codes des problèmes (`sans_epreuve`, `epreuve_sans_salle`, `salle_sans_responsable`, `incident_ouvert`).
    pub problemes: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Indicateurs {
    pub sessions: i64,
    pub sessions_pretes: i64,
    pub epreuves: i64,
    pub candidats: i64,
    pub candidats_avec_mesure: i64,
    pub incidents: i64,
    pub incidents_ouverts: i64,
}

/// Réussite d'un examen et d'une session (EXA-431, R-EX28) : agrégée, masquée sous [`EFFECTIF_MINIMAL`] présents.
#[derive(Debug, Clone, Serialize)]
pub struct Reussite {
    pub examen_code: String,
    pub session_libelle: String,
    /// `None` : effectif trop petit pour être montré.
    pub presents: Option<i64>,
    pub admis: Option<i64>,
    /// Pourcentage entier d'admis parmi les présents.
    pub taux_pct: Option<i64>,
}

/// Sous cet effectif, aucun nombre n'est montré (R-EX28).
const EFFECTIF_MINIMAL: i64 = 5;

#[derive(Debug, Clone, Serialize)]
pub struct TableauBord {
    pub lignes: Vec<LigneTableauBord>,
    pub indicateurs: Indicateurs,
    pub reussite: Vec<Reussite>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LigneRegistre {
    pub table: String,
    pub domaine: String,
    pub donnees_personnelles: bool,
    pub sante: bool,
    pub export_portabilite: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct RubriqueDonnees {
    pub rubrique: String,
    pub nombre: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct LectureAmenagement {
    pub decision_id: Uuid,
    pub lecteur_id: Uuid,
    pub lu_le: DateTime<Utc>,
}

/// Étape de la chaîne des sujets nationaux : calculée par le serveur, dans l'ordre imposé par la base.
fn etape_chaine(recu: bool, ouvert: bool, remis: bool) -> &'static str {
    if !recu {
        "a_recevoir"
    } else if !ouvert {
        "a_ouvrir"
    } else if !remis {
        "a_remettre"
    } else {
        "terminee"
    }
}

fn erreur_garde(e: sqlx::Error) -> EntDbError {
    if let sqlx::Error::Database(d) = &e {
        if d.code().as_deref() == Some("23514") {
            return refus(RefusMetier::Conflit, "Opération impossible : ordre des étapes, deux témoins distincts ou scellés expliqués.");
        }
        if d.is_unique_violation() {
            return refus(RefusMetier::Conflit, "Déjà enregistré.");
        }
        if d.is_foreign_key_violation() {
            return introuvable();
        }
    }
    db(e)
}

/// La session doit exister et être de nature `centre_national`, sinon `introuvable` ou conflit explicite.
async fn exiger_centre(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    session: Uuid,
) -> Result<(), EntDbError> {
    let n: Option<String> = sqlx::query_scalar(
        "SELECT nature FROM ent_exa_session WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(session)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    match n.as_deref() {
        None => Err(introuvable()),
        Some("centre_national") => Ok(()),
        Some(_) => Err(refus(
            RefusMetier::Conflit,
            "Cette session n'est pas une session de centre d'examen.",
        )),
    }
}

/// L'épreuve doit appartenir à une session de centre ; rend la session.
async fn session_centre_de(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    epreuve: Uuid,
) -> Result<Uuid, EntDbError> {
    let s: Option<Uuid> = sqlx::query_scalar("SELECT session_id FROM ent_exa_epreuve WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE")
        .bind(etab).bind(epreuve).fetch_optional(&mut *conn).await.map_err(db)?;
    let s = s.ok_or_else(introuvable)?;
    exiger_centre(conn, etab, s).await?;
    Ok(s)
}

impl PgEnt {
    /// EXA-401 : reçoit la liste des candidats extérieurs (idempotent par numéro) ; rend le nombre ajouté.
    pub async fn examens_centre_candidats_recevoir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        session: Uuid,
        liste: Vec<NouveauCandidatExterne>,
    ) -> Result<usize, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        if liste.is_empty() || liste.len() > LISTE_MAX {
            return Err(refus(
                RefusMetier::Invalide,
                "Entre 1 et 500 candidats à la fois.",
            ));
        }
        if liste
            .iter()
            .any(|c| !texte_ok(&c.numero, 30) || !texte_ok(&c.nom, 80) || !texte_ok(&c.prenom, 80))
        {
            return Err(refus(
                RefusMetier::Invalide,
                "Numéro, nom ou prénom invalide.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_centre(&mut tx, etab, session).await?;
        let mut n = 0;
        for c in &liste {
            n += sqlx::query("INSERT INTO ent_exa_centre_candidat (id, etablissement_id, session_id, numero, nom, prenom, recu_par) VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT DO NOTHING")
                .bind(Uuid::new_v4()).bind(etab).bind(session).bind(c.numero.trim()).bind(c.nom.trim()).bind(c.prenom.trim()).bind(acteur)
                .execute(&mut *tx).await.map_err(erreur_garde)?.rows_affected() as usize;
        }
        exa_evenement(
            &mut tx,
            etab,
            types::CENTRE_CANDIDATS_RECUS,
            session,
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    pub async fn examens_centre_candidats_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        session: Uuid,
    ) -> Result<Vec<CandidatExterneVue>, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_centre(&mut tx, etab, session).await?;
        let l: Vec<(String, String, String)> = sqlx::query_as("SELECT numero, nom, prenom FROM ent_exa_centre_candidat WHERE etablissement_id = $1 AND session_id = $2 ORDER BY nom, prenom, numero LIMIT 2000")
            .bind(etab).bind(session).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(numero, nom, prenom)| CandidatExterneVue {
                numero,
                nom,
                prenom,
            })
            .collect())
    }

    /// EXA-402 : reçoit la liste des surveillants convoqués par l'autorité ; rend le nombre ajouté.
    pub async fn examens_centre_surveillants_recevoir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        session: Uuid,
        liste: Vec<NouveauSurveillantCentre>,
    ) -> Result<usize, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        if liste.is_empty() || liste.len() > LISTE_MAX {
            return Err(refus(
                RefusMetier::Invalide,
                "Entre 1 et 500 surveillants à la fois.",
            ));
        }
        if liste
            .iter()
            .any(|c| !texte_ok(&c.nom, 80) || !texte_ok(&c.prenom, 80))
        {
            return Err(refus(RefusMetier::Invalide, "Nom ou prénom invalide."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_centre(&mut tx, etab, session).await?;
        let mut n = 0;
        for c in &liste {
            if let Some(u) = c.user_id {
                crate::examens_ex4::personnel(&mut tx, etab, u).await?;
            }
            n += sqlx::query("INSERT INTO ent_exa_centre_surveillant (id, etablissement_id, session_id, user_id, nom, prenom, recu_par) VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT DO NOTHING")
                .bind(Uuid::new_v4()).bind(etab).bind(session).bind(c.user_id).bind(c.nom.trim()).bind(c.prenom.trim()).bind(acteur)
                .execute(&mut *tx).await.map_err(erreur_garde)?.rows_affected() as usize;
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    pub async fn examens_centre_surveillants_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        session: Uuid,
    ) -> Result<Vec<SurveillantCentreVue>, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_centre(&mut tx, etab, session).await?;
        let l: Vec<(Option<Uuid>, String, String)> = sqlx::query_as("SELECT user_id, nom, prenom FROM ent_exa_centre_surveillant WHERE etablissement_id = $1 AND session_id = $2 ORDER BY nom, prenom LIMIT 2000")
            .bind(etab).bind(session).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(user_id, nom, prenom)| SurveillantCentreVue {
                user_id,
                nom,
                prenom,
            })
            .collect())
    }

    /// EXA-403 : trace la réception des sujets nationaux (heure, coffre, deux témoins). Une seule fois par épreuve.
    pub async fn examens_centre_reception_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
        r: ReceptionSujets,
    ) -> Result<Uuid, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        if !texte_ok(&r.coffre, 80) {
            return Err(refus(RefusMetier::Invalide, "Coffre invalide."));
        }
        if r.temoin_1 == r.temoin_2 {
            return Err(refus(
                RefusMetier::Invalide,
                "Deux témoins distincts sont exigés.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        session_centre_de(&mut tx, etab, epreuve).await?;
        for t in [r.temoin_1, r.temoin_2] {
            crate::examens_ex4::personnel(&mut tx, etab, t).await?;
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_exa_centre_reception (id, etablissement_id, epreuve_id, recu_le, coffre, temoin_1, temoin_2, enregistre_par) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)")
            .bind(id).bind(etab).bind(epreuve).bind(r.recu_le).bind(r.coffre.trim()).bind(r.temoin_1).bind(r.temoin_2).bind(acteur)
            .execute(&mut *tx).await.map_err(erreur_garde)?;
        exa_evenement(&mut tx, etab, types::CENTRE_SUJETS_RECUS, epreuve, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// EXA-404 : trace l'ouverture des enveloppes (procès-verbal). Exige la réception ; des scellés abîmés exigent une observation.
    pub async fn examens_centre_ouverture_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
        o: OuvertureEnveloppes,
    ) -> Result<Uuid, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        if o.temoin_1 == o.temoin_2 {
            return Err(refus(
                RefusMetier::Invalide,
                "Deux témoins distincts sont exigés.",
            ));
        }
        if o.observation.as_deref().is_some_and(|t| !texte_ok(t, 300))
            || (!o.scelles_intacts && o.observation.is_none())
        {
            return Err(refus(RefusMetier::Invalide, "Observation invalide ou manquante (obligatoire si les scellés ne sont pas intacts)."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        session_centre_de(&mut tx, etab, epreuve).await?;
        for t in [o.temoin_1, o.temoin_2] {
            crate::examens_ex4::personnel(&mut tx, etab, t).await?;
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_exa_centre_ouverture (id, etablissement_id, epreuve_id, ouverte_le, temoin_1, temoin_2, scelles_intacts, observation, enregistre_par) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)")
            .bind(id).bind(etab).bind(epreuve).bind(o.ouverte_le).bind(o.temoin_1).bind(o.temoin_2).bind(o.scelles_intacts).bind(o.observation.as_deref().map(str::trim)).bind(acteur)
            .execute(&mut *tx).await.map_err(erreur_garde)?;
        exa_evenement(
            &mut tx,
            etab,
            types::CENTRE_ENVELOPPES_OUVERTES,
            epreuve,
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// EXA-405 : bordereau de remise des copies. Exige l'ouverture des enveloppes.
    pub async fn examens_centre_bordereau_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
        b: RemiseCopies,
    ) -> Result<Uuid, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        if !(0..=5000).contains(&b.nombre_copies) || !texte_ok(&b.remis_a, 120) {
            return Err(refus(
                RefusMetier::Invalide,
                "Nombre de copies ou destinataire invalide.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        session_centre_de(&mut tx, etab, epreuve).await?;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_exa_centre_bordereau (id, etablissement_id, epreuve_id, remis_le, nombre_copies, remis_a, enregistre_par) VALUES ($1, $2, $3, $4, $5, $6, $7)")
            .bind(id).bind(etab).bind(epreuve).bind(b.remis_le).bind(b.nombre_copies).bind(b.remis_a.trim()).bind(acteur)
            .execute(&mut *tx).await.map_err(erreur_garde)?;
        exa_evenement(&mut tx, etab, types::CENTRE_COPIES_REMISES, epreuve, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Suivi d'une session de centre : listes reçues et chaîne des sujets épreuve par épreuve.
    pub async fn examens_centre_suivi_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        session: Uuid,
    ) -> Result<SuiviCentre, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_centre(&mut tx, etab, session).await?;
        let (titre, du, au): (String, NaiveDate, NaiveDate) = sqlx::query_as(
            "SELECT titre, du, au FROM ent_exa_session WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(session)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let candidats: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_exa_centre_candidat WHERE etablissement_id = $1 AND session_id = $2").bind(etab).bind(session).fetch_one(&mut *tx).await.map_err(db)?;
        let surveillants: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_exa_centre_surveillant WHERE etablissement_id = $1 AND session_id = $2").bind(etab).bind(session).fetch_one(&mut *tx).await.map_err(db)?;
        let purgee: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_exa_purge_rapport WHERE etablissement_id = $1 AND session_id = $2)").bind(etab).bind(session).fetch_one(&mut *tx).await.map_err(db)?;
        type Ligne = (
            Uuid,
            String,
            DateTime<Utc>,
            Option<DateTime<Utc>>,
            Option<String>,
            Option<DateTime<Utc>>,
            Option<bool>,
            Option<String>,
            Option<DateTime<Utc>>,
            Option<i32>,
        );
        let l: Vec<Ligne> = sqlx::query_as(
            "SELECT e.id, e.libelle, e.debut, r.recu_le, r.coffre, o.ouverte_le, o.scelles_intacts, o.observation, b.remis_le, b.nombre_copies
               FROM ent_exa_epreuve e
               LEFT JOIN ent_exa_centre_reception r ON r.etablissement_id = e.etablissement_id AND r.epreuve_id = e.id
               LEFT JOIN ent_exa_centre_ouverture o ON o.etablissement_id = e.etablissement_id AND o.epreuve_id = e.id
               LEFT JOIN ent_exa_centre_bordereau b ON b.etablissement_id = e.etablissement_id AND b.epreuve_id = e.id
              WHERE e.etablissement_id = $1 AND e.session_id = $2 AND e.etat = 'prevue' ORDER BY e.debut, e.id LIMIT 500")
            .bind(etab).bind(session).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        let epreuves = l
            .into_iter()
            .map(
                |(
                    epreuve_id,
                    libelle,
                    debut,
                    recu_le,
                    coffre,
                    ouverte_le,
                    scelles_intacts,
                    observation,
                    remis_le,
                    nombre_copies,
                )| {
                    let etape =
                        etape_chaine(recu_le.is_some(), ouverte_le.is_some(), remis_le.is_some());
                    ChaineEpreuve {
                        epreuve_id,
                        libelle,
                        debut,
                        recu_le,
                        coffre,
                        ouverte_le,
                        scelles_intacts,
                        observation,
                        remis_le,
                        nombre_copies,
                        etape: etape.to_string(),
                    }
                },
            )
            .collect();
        Ok(SuiviCentre {
            session_id: session,
            titre,
            du,
            au,
            candidats_exterieurs: candidats,
            surveillants_convoques: surveillants,
            purgee,
            epreuves,
        })
    }

    /// EXA-406 et EXA-484 : purge les listes reçues après la **fin** de la session et garde un rapport (nombres seulement).
    /// Les traces de la chaîne des sujets (réception, ouverture, bordereau) restent : elles ne portent aucune identité de candidat.
    pub async fn examens_centre_purger_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        session: Uuid,
    ) -> Result<PurgeVue, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_centre(&mut tx, etab, session).await?;
        let (au,): (NaiveDate,) = sqlx::query_as("SELECT au FROM ent_exa_session WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE").bind(etab).bind(session).fetch_one(&mut *tx).await.map_err(db)?;
        let aujourdhui = crate::examens_ex12::aujourdhui(&mut tx, etab).await?;
        if au >= aujourdhui {
            return Err(refus(RefusMetier::Conflit, "La session n'est pas terminée : la purge est possible le lendemain de sa dernière journée."));
        }
        let deja: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_exa_purge_rapport WHERE etablissement_id = $1 AND session_id = $2)").bind(etab).bind(session).fetch_one(&mut *tx).await.map_err(db)?;
        if deja {
            return Err(refus(
                RefusMetier::Conflit,
                "Cette session est déjà purgée.",
            ));
        }
        let c = sqlx::query(
            "DELETE FROM ent_exa_centre_candidat WHERE etablissement_id = $1 AND session_id = $2",
        )
        .bind(etab)
        .bind(session)
        .execute(&mut *tx)
        .await
        .map_err(erreur_garde)?
        .rows_affected() as i32;
        let s = sqlx::query("DELETE FROM ent_exa_centre_surveillant WHERE etablissement_id = $1 AND session_id = $2").bind(etab).bind(session).execute(&mut *tx).await.map_err(erreur_garde)?.rows_affected() as i32;
        let (purgee_le,): (DateTime<Utc>,) = sqlx::query_as("INSERT INTO ent_exa_purge_rapport (id, etablissement_id, session_id, candidats, surveillants, purgee_par) VALUES ($1, $2, $3, $4, $5, $6) RETURNING purgee_le")
            .bind(Uuid::new_v4()).bind(etab).bind(session).bind(c).bind(s).bind(acteur).fetch_one(&mut *tx).await.map_err(erreur_garde)?;
        exa_evenement(&mut tx, etab, types::CENTRE_PURGE, session, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(PurgeVue {
            session_id: session,
            candidats: c,
            surveillants: s,
            purgee_le,
        })
    }

    /// EXA-484 : les rapports de purge de l'établissement, du plus récent au plus ancien.
    pub async fn examens_purges_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<PurgeVue>, EntDbError> {
        self.exiger_action_quelconque(etab, acteur, role, Action::ConformiteLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, i32, i32, DateTime<Utc>)> = sqlx::query_as("SELECT session_id, candidats, surveillants, purgee_le FROM ent_exa_purge_rapport WHERE etablissement_id = $1 ORDER BY purgee_le DESC LIMIT 200")
            .bind(etab).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(session_id, candidats, surveillants, purgee_le)| PurgeVue {
                    session_id,
                    candidats,
                    surveillants,
                    purgee_le,
                },
            )
            .collect())
    }

    /// EXA-430 et EXA-431 : tableau de bord des examens de l'année courante et indicateurs. Calculé ; rien n'est stocké.
    pub async fn examens_tableau_bord_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<TableauBord, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        type Ligne = (
            Uuid,
            String,
            String,
            String,
            NaiveDate,
            NaiveDate,
            i64,
            i64,
            i64,
            i64,
            i64,
            i64,
        );
        let l: Vec<Ligne> = sqlx::query_as(
            "SELECT s.id, s.titre, s.nature, s.etat, s.du, s.au,
                    (SELECT count(*) FROM ent_exa_epreuve e WHERE e.etablissement_id = s.etablissement_id AND e.session_id = s.id AND e.etat = 'prevue'),
                    (SELECT count(*) FROM ent_exa_epreuve e WHERE e.etablissement_id = s.etablissement_id AND e.session_id = s.id AND e.etat = 'prevue'
                        AND NOT EXISTS (SELECT 1 FROM ent_exa_salle sa WHERE sa.etablissement_id = e.etablissement_id AND sa.epreuve_id = e.id)),
                    (SELECT count(*) FROM ent_exa_salle sa JOIN ent_exa_epreuve e ON e.etablissement_id = sa.etablissement_id AND e.id = sa.epreuve_id
                      WHERE e.etablissement_id = s.etablissement_id AND e.session_id = s.id AND e.etat = 'prevue' AND sa.responsable_user_id IS NULL),
                    (SELECT count(*) FROM ent_exa_incident i JOIN ent_exa_epreuve e ON e.etablissement_id = i.etablissement_id AND e.id = i.epreuve_id
                      WHERE e.etablissement_id = s.etablissement_id AND e.session_id = s.id AND i.clos_le IS NULL),
                    (SELECT count(*) FROM ent_exa_candidat c JOIN ent_exa_epreuve e ON e.etablissement_id = c.etablissement_id AND e.id = c.epreuve_id
                      WHERE e.etablissement_id = s.etablissement_id AND e.session_id = s.id AND e.etat = 'prevue' AND c.retire_le IS NULL AND c.statut = 'inscrit'),
                    (SELECT count(DISTINCT m.candidat_id) FROM ent_exa_mesure_application m JOIN ent_exa_candidat c ON c.etablissement_id = m.etablissement_id AND c.id = m.candidat_id
                       JOIN ent_exa_epreuve e ON e.etablissement_id = c.etablissement_id AND e.id = c.epreuve_id
                      WHERE e.etablissement_id = s.etablissement_id AND e.session_id = s.id AND e.etat = 'prevue' AND c.retire_le IS NULL)
               FROM ent_exa_session s
              WHERE s.etablissement_id = $1 AND s.etat <> 'annulee'
                AND s.annee_id = (SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante LIMIT 1)
              ORDER BY s.du, s.id LIMIT 200")
            .bind(etab).fetch_all(&mut *tx).await.map_err(db)?;
        let tot_incidents: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_exa_incident i JOIN ent_exa_epreuve e ON e.etablissement_id = i.etablissement_id AND e.id = i.epreuve_id
               JOIN ent_exa_session s ON s.etablissement_id = e.etablissement_id AND s.id = e.session_id
              WHERE i.etablissement_id = $1 AND s.etat <> 'annulee' AND s.annee_id = (SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante LIMIT 1)")
            .bind(etab).fetch_one(&mut *tx).await.map_err(db)?;
        // Les quatre dernières sessions dont les décisions finales sont connues ; absents et second groupe en attente hors du compte.
        let resultats: Vec<(String, String, i64, i64)> = sqlx::query_as(
            "SELECT examen_code, session_libelle, count(*), count(*) FILTER (WHERE decision IN ('admis', 'admis_apres_second_groupe'))
               FROM ent_exa_resultat_officiel
              WHERE etablissement_id = $1 AND decision IN ('admis', 'admis_apres_second_groupe', 'ajourne')
                AND date_resultat <= ent_aujourdhui_etab($1)
              GROUP BY examen_code, session_libelle ORDER BY max(date_resultat) DESC, examen_code LIMIT 4")
            .bind(etab).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        let reussite = resultats
            .into_iter()
            .map(|(examen_code, session_libelle, presents, admis)| {
                let montre = presents >= EFFECTIF_MINIMAL;
                Reussite {
                    examen_code,
                    session_libelle,
                    presents: montre.then_some(presents),
                    admis: montre.then_some(admis),
                    taux_pct: montre.then(|| (admis * 100 + presents / 2) / presents),
                }
            })
            .collect();
        let lignes: Vec<LigneTableauBord> = l
            .into_iter()
            .map(
                |(
                    session_id,
                    titre,
                    nature,
                    etat,
                    du,
                    au,
                    epreuves,
                    sans_salle,
                    salles_sans_resp,
                    inc_ouverts,
                    candidats,
                    avec_mesure,
                )| {
                    let mut problemes = Vec::new();
                    if epreuves == 0 {
                        problemes.push("sans_epreuve".to_string());
                    }
                    if sans_salle > 0 {
                        problemes.push("epreuve_sans_salle".to_string());
                    }
                    if salles_sans_resp > 0 {
                        problemes.push("salle_sans_responsable".to_string());
                    }
                    if inc_ouverts > 0 {
                        problemes.push("incident_ouvert".to_string());
                    }
                    let prete = epreuves > 0 && sans_salle == 0 && salles_sans_resp == 0;
                    LigneTableauBord {
                        session_id,
                        titre,
                        nature,
                        etat,
                        du,
                        au,
                        epreuves,
                        epreuves_sans_salle: sans_salle,
                        salles_sans_responsable: salles_sans_resp,
                        incidents_ouverts: inc_ouverts,
                        candidats,
                        candidats_avec_mesure: avec_mesure,
                        prete,
                        problemes,
                    }
                },
            )
            .collect();
        let indicateurs = Indicateurs {
            sessions: lignes.len() as i64,
            sessions_pretes: lignes.iter().filter(|x| x.prete).count() as i64,
            epreuves: lignes.iter().map(|x| x.epreuves).sum(),
            candidats: lignes.iter().map(|x| x.candidats).sum(),
            candidats_avec_mesure: lignes.iter().map(|x| x.candidats_avec_mesure).sum(),
            incidents: tot_incidents,
            incidents_ouverts: lignes.iter().map(|x| x.incidents_ouverts).sum(),
        };
        Ok(TableauBord {
            lignes,
            indicateurs,
            reussite,
        })
    }

    /// EXA-482 : le registre des traitements du socle (tables d'examens et leur classement) pour l'auditeur. Aucune donnée de personne.
    pub async fn examens_registre_traitements_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<LigneRegistre>, EntDbError> {
        self.exiger_action_quelconque(etab, acteur, role, Action::ConformiteLire)
            .await?;
        let mut v: Vec<LigneRegistre> = REGISTRE
            .iter()
            .filter(|t| t.nom.starts_with("ent_exa_"))
            .map(|t| LigneRegistre {
                table: t.nom.to_string(),
                domaine: t.domaine.to_string(),
                donnees_personnelles: t.donnees_personnelles,
                sante: t.sante,
                export_portabilite: t.export_portabilite,
            })
            .collect();
        v.sort_by(|a, b| a.table.cmp(&b.table));
        Ok(v)
    }

    /// EXA-483 : ce que le socle des examens conserve sur un élève (nombres par rubrique). L'extrait complet relève du socle des droits.
    pub async fn examens_donnees_eleve_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Vec<RubriqueDonnees>, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.exiger_eleve_visible_conn(&mut tx, etab, acteur, role, eleve)
            .await?;
        let mut v = Vec::new();
        for (rubrique, requete) in [
            ("inscriptions", "SELECT count(*) FROM ent_exa_inscription WHERE etablissement_id = $1 AND eleve_id = $2"),
            ("candidatures", "SELECT count(*) FROM ent_exa_candidat WHERE etablissement_id = $1 AND eleve_id = $2"),
            ("decisions_amenagement", "SELECT count(*) FROM ent_exa_amenagement_decision WHERE etablissement_id = $1 AND eleve_id = $2"),
            ("passages_certification", "SELECT count(*) FROM ent_exa_certification_passage WHERE etablissement_id = $1 AND eleve_id = $2"),
            ("invitations_ceremonie", "SELECT count(*) FROM ent_exa_ceremonie_invite WHERE etablissement_id = $1 AND eleve_id = $2"),
            ("oppositions_ceremonie", "SELECT count(*) FROM ent_exa_ceremonie_opposition WHERE etablissement_id = $1 AND eleve_id = $2"),
        ] {
            let nombre: i64 = sqlx::query_scalar(requete).bind(etab).bind(eleve).fetch_one(&mut *tx).await.map_err(db)?;
            v.push(RubriqueDonnees { rubrique: rubrique.to_string(), nombre });
        }
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// EXA-485 : qui a lu les décisions d'aménagement d'un élève, et quand (jamais le contenu). Direction et DPO.
    pub async fn examens_lectures_amenagement_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Vec<LectureAmenagement>, EntDbError> {
        self.exiger_action_quelconque(etab, acteur, role, Action::ConformiteLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.exiger_eleve_visible_conn(&mut tx, etab, acteur, role, eleve)
            .await?;
        let l: Vec<(Uuid, Uuid, DateTime<Utc>)> = sqlx::query_as(
            "SELECT l.decision_id, l.lecteur_id, l.lu_le FROM ent_exa_amenagement_lecture l
               JOIN ent_exa_amenagement_decision d ON d.etablissement_id = l.etablissement_id AND d.id = l.decision_id
              WHERE l.etablissement_id = $1 AND d.eleve_id = $2 ORDER BY l.lu_le DESC LIMIT 500")
            .bind(etab).bind(eleve).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(decision_id, lecteur_id, lu_le)| LectureAmenagement {
                decision_id,
                lecteur_id,
                lu_le,
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::etape_chaine;

    #[test]
    fn etapes_de_la_chaine_sont_ordonnees() {
        assert_eq!(etape_chaine(false, false, false), "a_recevoir");
        assert_eq!(etape_chaine(true, false, false), "a_ouvrir");
        assert_eq!(etape_chaine(true, true, false), "a_remettre");
        assert_eq!(etape_chaine(true, true, true), "terminee");
        // Une étape ne passe pas devant la précédente : sans réception, rien d'autre ne compte.
        assert_eq!(etape_chaine(false, true, true), "a_recevoir");
    }
}
