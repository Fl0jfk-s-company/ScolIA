//! Socle 38 examens, lot EX2 : sessions, épreuves, publics, candidats (`38_EXAMENS.md` §7, §20.2 ; EXA-120 à 125, 130 ;
//! R-EX4, R-EX5). Migration 2761.
//!
//! - **Session** (EXA-120) : brouillon → planifiée (au moins une épreuve prévue, toutes dans la période), ou annulée
//!   (direction ★, motif, épreuves annulées avec elle). Aucune suppression. **Duplication** (EXA-121) : nouvelle session en
//!   brouillon, dates décalées à valider, sans public ni candidat.
//! - **Épreuve** (EXA-122) : matière, nature, début, durée de base, matériel, anonymat ; modifiable tant qu'elle est prévue
//!   (version optimiste) ; annulable avec motif (direction ★, EXA-130).
//! - **Public** (EXA-123) : niveaux, classes, groupes, élèves ; **candidats calculés à la date de l'épreuve** (R-EX4) à chaque
//!   changement du public ou de la date ; un candidat sorti du public est retiré, jamais supprimé.
//! - **Exemption** (EXA-124) : direction ★, motif obligatoire, une fois.
//!
//! Droits : `examens.session_gerer` (direction, secrétariat) pour tout, sauf l'annulation et l'exemption, réservées à
//! `examens.parametrer` (direction). Les élèves sous confidentialité renforcée n'existent pas pour un tiers dans les listes.

use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::examens_ex1::exa_evenement;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus, texte_ligne};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const SESSION_CREEE: &str = "examens.session_creee";
    pub const SESSION_PLANIFIEE: &str = "examens.session_planifiee";
    pub const SESSION_ANNULEE: &str = "examens.session_annulee";
    pub const EPREUVE_MAJ: &str = "examens.epreuve_maj";
    pub const EPREUVE_ANNULEE: &str = "examens.epreuve_annulee";
    pub const EXEMPTION: &str = "examens.exemption";
}

pub(crate) const NATURES_SESSION: [&str; 4] = [
    "interne",
    "nationale_locale",
    "centre_national",
    "certification",
];
pub(crate) const REGLES_NOTES: [&str; 3] = [
    "evaluation_commune_comptee",
    "evaluation_commune_non_comptee",
    "hors_carnet",
];
pub(crate) const NATURES_EPREUVE: [&str; 5] = ["ecrit", "oral", "pratique", "qcm", "numerique"];
/// Décalage par défaut d'une duplication : 52 semaines, pour retomber sur le même jour de la semaine.
pub const DECALAGE_DEFAUT_JOURS: i64 = 364;

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelleSession {
    /// Absente : l'année courante.
    pub annee_id: Option<Uuid>,
    pub nature: String,
    pub gabarit_code: Option<String>,
    pub titre: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub responsable_user_id: Option<Uuid>,
    /// Absente : « évaluation commune comptée » (Q-EX6).
    pub regle_notes: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionVue {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub nature: String,
    pub gabarit_code: Option<String>,
    pub titre: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub responsable_user_id: Option<Uuid>,
    pub regle_notes: String,
    pub etat: String,
    pub version: i32,
    pub epreuves: i64,
    pub candidats: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelleEpreuve {
    pub matiere_id: Option<Uuid>,
    pub libelle: String,
    pub nature: String,
    pub debut: DateTime<Utc>,
    pub duree_minutes: i16,
    pub materiel: Option<String>,
    /// Absent : la règle de l'établissement.
    pub anonymat: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModifEpreuve {
    pub version: i32,
    pub matiere_id: Option<Uuid>,
    pub libelle: String,
    pub nature: String,
    pub debut: DateTime<Utc>,
    pub duree_minutes: i16,
    pub materiel: Option<String>,
    pub anonymat: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct EpreuveVue {
    pub id: Uuid,
    pub session_id: Uuid,
    pub matiere_id: Option<Uuid>,
    pub libelle: String,
    pub nature: String,
    pub debut: DateTime<Utc>,
    pub duree_minutes: i16,
    pub materiel: Option<String>,
    pub anonymat: bool,
    pub etat: String,
    pub version: i32,
    pub candidats: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionDetail {
    pub session: SessionVue,
    pub epreuves: Vec<EpreuveVue>,
}

/// Une cible de public : exactement l'un des quatre champs.
#[derive(Debug, Clone, Deserialize)]
pub struct CiblePublic {
    pub niveau_id: Option<Uuid>,
    pub classe_id: Option<Uuid>,
    pub groupe_id: Option<Uuid>,
    pub eleve_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PublicVue {
    pub id: Uuid,
    pub niveau_id: Option<Uuid>,
    pub classe_id: Option<Uuid>,
    pub groupe_id: Option<Uuid>,
    pub eleve_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CandidatVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub statut: String,
    pub motif_exemption: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DuplicationSession {
    pub titre: String,
    /// Absent : 364 jours.
    pub decalage_jours: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Motif {
    pub motif: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Version {
    pub version: i32,
}

type LigneSession = (
    Uuid,
    Uuid,
    String,
    Option<String>,
    String,
    NaiveDate,
    NaiveDate,
    Option<Uuid>,
    String,
    String,
    i32,
    i64,
    i64,
);

const SELECT_SESSION: &str =
    "SELECT s.id, s.annee_id, s.nature, s.gabarit_code, s.titre, s.du, s.au, s.responsable_user_id, s.regle_notes, s.etat, s.version,
            (SELECT count(*) FROM ent_exa_epreuve e WHERE e.etablissement_id = s.etablissement_id AND e.session_id = s.id AND e.etat = 'prevue'),
            (SELECT count(*) FROM ent_exa_candidat c JOIN ent_exa_epreuve e ON e.etablissement_id = c.etablissement_id AND e.id = c.epreuve_id
              WHERE e.etablissement_id = s.etablissement_id AND e.session_id = s.id AND c.retire_le IS NULL)
       FROM ent_exa_session s";

fn vue_session(l: LigneSession) -> SessionVue {
    SessionVue {
        id: l.0,
        annee_id: l.1,
        nature: l.2,
        gabarit_code: l.3,
        titre: l.4,
        du: l.5,
        au: l.6,
        responsable_user_id: l.7,
        regle_notes: l.8,
        etat: l.9,
        version: l.10,
        epreuves: l.11,
        candidats: l.12,
    }
}

type LigneEpreuve = (
    Uuid,
    Uuid,
    Option<Uuid>,
    String,
    String,
    DateTime<Utc>,
    i16,
    Option<String>,
    bool,
    String,
    i32,
    i64,
);

const SELECT_EPREUVE: &str =
    "SELECT e.id, e.session_id, e.matiere_id, e.libelle, e.nature, e.debut, e.duree_minutes, e.materiel, e.anonymat, e.etat, e.version,
            (SELECT count(*) FROM ent_exa_candidat c WHERE c.etablissement_id = e.etablissement_id AND c.epreuve_id = e.id AND c.retire_le IS NULL)
       FROM ent_exa_epreuve e";

fn vue_epreuve(l: LigneEpreuve) -> EpreuveVue {
    EpreuveVue {
        id: l.0,
        session_id: l.1,
        matiere_id: l.2,
        libelle: l.3,
        nature: l.4,
        debut: l.5,
        duree_minutes: l.6,
        materiel: l.7,
        anonymat: l.8,
        etat: l.9,
        version: l.10,
        candidats: l.11,
    }
}

async fn session_chargee(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    verrou: bool,
) -> Result<SessionVue, EntDbError> {
    // Le verrou porte sur la ligne de session seule (les sous-requêtes de comptage ne se verrouillent pas).
    if verrou {
        sqlx::query_scalar::<_, Uuid>("SELECT id FROM ent_exa_session WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE")
            .bind(etab).bind(id).fetch_optional(&mut *conn).await.map_err(db)?.ok_or_else(introuvable)?;
    }
    let l: LigneSession = sqlx::query_as(&format!(
        "{SELECT_SESSION} WHERE s.etablissement_id = $1 AND s.id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    Ok(vue_session(l))
}

/// Épreuve et son état de session ; verrou sur la ligne de l'épreuve.
async fn epreuve_chargee(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<(EpreuveVue, SessionVue), EntDbError> {
    let sid: Uuid = sqlx::query_scalar("SELECT session_id FROM ent_exa_epreuve WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE")
        .bind(etab).bind(id).fetch_optional(&mut *conn).await.map_err(db)?.ok_or_else(introuvable)?;
    let s = session_chargee(&mut *conn, etab, sid, false).await?;
    let e: LigneEpreuve = sqlx::query_as(&format!(
        "{SELECT_EPREUVE} WHERE e.etablissement_id = $1 AND e.id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    Ok((vue_epreuve(e), s))
}

fn valider_epreuve(
    libelle: &str,
    nature: &str,
    duree: i16,
    materiel: &Option<String>,
) -> Result<(), EntDbError> {
    if !texte_ligne(libelle, 1, 200) || !NATURES_EPREUVE.contains(&nature) {
        return Err(refus(
            RefusMetier::Invalide,
            "Libellé (200 caractères au plus) ou nature d'épreuve invalide.",
        ));
    }
    if !(5..=720).contains(&duree) {
        return Err(refus(
            RefusMetier::Invalide,
            "La durée de base va de 5 minutes à 12 heures.",
        ));
    }
    if materiel.as_ref().is_some_and(|m| m.chars().count() > 600) {
        return Err(refus(
            RefusMetier::Invalide,
            "Le matériel autorisé tient en 600 caractères au plus.",
        ));
    }
    Ok(())
}

/// Jour local de l'établissement d'un instant (le début d'une épreuve se compare à la période de la session).
pub(crate) async fn jour_local(
    conn: &mut PgConnection,
    etab: Uuid,
    instant: DateTime<Utc>,
) -> Result<NaiveDate, EntDbError> {
    sqlx::query_scalar("SELECT ent_aujourdhui_etab($1, $2)")
        .bind(etab)
        .bind(instant)
        .fetch_one(conn)
        .await
        .map_err(db)
}

/// Recalcule les candidats d'une épreuve prévue **à la date de l'épreuve** (R-EX4) : ajoute les nouveaux, retire ceux qui
/// ne sont plus dans le public (un exempté sorti du public est retiré aussi). Rend (ajoutés, retirés).
pub(crate) async fn recalculer_candidats(
    conn: &mut PgConnection,
    etab: Uuid,
    epreuve: Uuid,
) -> Result<(i64, i64), EntDbError> {
    let (debut, etat): (DateTime<Utc>, String) = sqlx::query_as(
        "SELECT debut, etat FROM ent_exa_epreuve WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(epreuve)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    if etat != "prevue" {
        return Ok((0, 0));
    }
    let jour = jour_local(&mut *conn, etab, debut).await?;
    let attendus: Vec<Uuid> = sqlx::query_scalar(
        "WITH pub AS (SELECT niveau_id, classe_id, groupe_id, eleve_id FROM ent_exa_epreuve_public WHERE etablissement_id = $1 AND epreuve_id = $2),
              ids AS (
                SELECT a.eleve_id FROM ent_affectation a
                  LEFT JOIN ent_classe c ON c.etablissement_id = a.etablissement_id AND c.id = a.classe_id
                  JOIN pub p ON (p.classe_id IS NOT NULL AND p.classe_id = a.classe_id)
                             OR (p.groupe_id IS NOT NULL AND p.groupe_id = a.groupe_id)
                             OR (p.niveau_id IS NOT NULL AND p.niveau_id = c.niveau_id)
                 WHERE a.etablissement_id = $1 AND a.date_debut <= $3 AND (a.date_fin IS NULL OR a.date_fin >= $3)
                UNION SELECT eleve_id FROM pub WHERE eleve_id IS NOT NULL)
         SELECT e.id FROM ent_eleve e JOIN ids ON ids.eleve_id = e.id
          WHERE e.etablissement_id = $1 AND e.status = 'actif' AND e.fusionne_dans IS NULL
            AND (e.date_sortie IS NULL OR e.date_sortie > $3)
          ORDER BY e.id")
        .bind(etab).bind(epreuve).bind(jour).fetch_all(&mut *conn).await.map_err(db)?;
    let retires = sqlx::query(
        "UPDATE ent_exa_candidat SET retire_le = now() WHERE etablissement_id = $1 AND epreuve_id = $2 AND retire_le IS NULL AND NOT (eleve_id = ANY($3))")
        .bind(etab).bind(epreuve).bind(&attendus).execute(&mut *conn).await.map_err(db)?.rows_affected() as i64;
    let ajoutes = sqlx::query(
        "INSERT INTO ent_exa_candidat (id, etablissement_id, epreuve_id, eleve_id)
         SELECT gen_random_uuid(), $1, $2, x FROM unnest($3::uuid[]) AS x
          WHERE NOT EXISTS (SELECT 1 FROM ent_exa_candidat c WHERE c.etablissement_id = $1 AND c.epreuve_id = $2 AND c.eleve_id = x AND c.retire_le IS NULL)")
        .bind(etab).bind(epreuve).bind(&attendus).execute(conn).await.map_err(db)?.rows_affected() as i64;
    Ok((ajoutes, retires))
}

impl PgEnt {
    // ── Sessions ──

    pub async fn examens_session_creer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: NouvelleSession,
    ) -> Result<Uuid, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let regle = n
            .regle_notes
            .clone()
            .unwrap_or_else(|| "evaluation_commune_comptee".into());
        if !NATURES_SESSION.contains(&n.nature.as_str()) || !REGLES_NOTES.contains(&regle.as_str())
        {
            return Err(refus(
                RefusMetier::Invalide,
                "Nature de session ou règle de notes invalide.",
            ));
        }
        if !texte_ligne(&n.titre, 1, 200)
            || n.gabarit_code
                .as_deref()
                .is_some_and(|g| g.len() > 40 || g.is_empty())
        {
            return Err(refus(
                RefusMetier::Invalide,
                "Titre (200 caractères au plus) ou gabarit invalide.",
            ));
        }
        if n.au < n.du {
            return Err(refus(
                RefusMetier::Invalide,
                "La session ne peut pas finir avant de commencer.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if let Some(u) = n.responsable_user_id {
            crate::examens_ex4::personnel(&mut tx, etab, u).await?;
        }
        let annee: (Uuid, NaiveDate, NaiveDate) = match n.annee_id {
            Some(a) => sqlx::query_as("SELECT id, date_debut, date_fin FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2").bind(etab).bind(a),
            None => sqlx::query_as("SELECT id, date_debut, date_fin FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante").bind(etab),
        }
        .fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        if n.du < annee.1 || n.au > annee.2 {
            return Err(refus(
                RefusMetier::Invalide,
                "La session doit tenir dans l'année scolaire.",
            ));
        }
        let id = Uuid::new_v4();
        let r = sqlx::query(
            "INSERT INTO ent_exa_session (id, etablissement_id, annee_id, nature, gabarit_code, titre, du, au, responsable_user_id, regle_notes, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)")
            .bind(id).bind(etab).bind(annee.0).bind(&n.nature).bind(&n.gabarit_code).bind(n.titre.trim()).bind(n.du).bind(n.au)
            .bind(n.responsable_user_id).bind(&regle).bind(acteur).execute(&mut *tx).await;
        if let Err(sqlx::Error::Database(e)) = &r {
            if e.is_unique_violation() {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Une session de cette année porte déjà ce titre.",
                ));
            }
        }
        r.map_err(db)?;
        exa_evenement(&mut tx, etab, types::SESSION_CREEE, id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn examens_sessions_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Option<Uuid>,
    ) -> Result<Vec<SessionVue>, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<LigneSession> = sqlx::query_as(&format!(
            "{SELECT_SESSION} WHERE s.etablissement_id = $1 AND ($2::uuid IS NULL OR s.annee_id = $2)
                AND ($2::uuid IS NOT NULL OR s.annee_id = (SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante))
              ORDER BY s.du, s.titre LIMIT 200"))
            .bind(etab).bind(annee).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(vue_session).collect())
    }

    pub async fn examens_session_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<SessionDetail, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let session = session_chargee(&mut tx, etab, id, false).await?;
        let l: Vec<LigneEpreuve> = sqlx::query_as(&format!("{SELECT_EPREUVE} WHERE e.etablissement_id = $1 AND e.session_id = $2 ORDER BY e.debut, e.libelle LIMIT 200"))
            .bind(etab).bind(id).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(SessionDetail {
            session,
            epreuves: l.into_iter().map(vue_epreuve).collect(),
        })
    }

    /// Duplique une session (EXA-121) : brouillon, dates décalées, épreuves reprises, ni public ni candidat.
    pub async fn examens_session_dupliquer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        d: DuplicationSession,
    ) -> Result<Uuid, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let decalage = d.decalage_jours.unwrap_or(DECALAGE_DEFAUT_JOURS);
        if !(-800..=800).contains(&decalage) || !texte_ligne(&d.titre, 1, 200) {
            return Err(refus(RefusMetier::Invalide, "Titre ou décalage invalide."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = session_chargee(&mut tx, etab, id, false).await?;
        let (du, au) = (
            s.du + Duration::days(decalage),
            s.au + Duration::days(decalage),
        );
        let annee: Uuid = sqlx::query_scalar("SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1 AND date_debut <= $2 AND date_fin >= $3")
            .bind(etab).bind(du).bind(au).fetch_optional(&mut *tx).await.map_err(db)?
            .ok_or_else(|| refus(RefusMetier::Invalide, "Les nouvelles dates ne tombent dans aucune année scolaire."))?;
        let nid = Uuid::new_v4();
        let r = sqlx::query(
            "INSERT INTO ent_exa_session (id, etablissement_id, annee_id, nature, gabarit_code, titre, du, au, responsable_user_id, regle_notes, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)")
            .bind(nid).bind(etab).bind(annee).bind(&s.nature).bind(&s.gabarit_code).bind(d.titre.trim()).bind(du).bind(au)
            .bind(s.responsable_user_id).bind(&s.regle_notes).bind(acteur).execute(&mut *tx).await;
        if let Err(sqlx::Error::Database(e)) = &r {
            if e.is_unique_violation() {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Une session de cette année porte déjà ce titre.",
                ));
            }
        }
        r.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_exa_epreuve (id, etablissement_id, session_id, matiere_id, libelle, nature, debut, duree_minutes, materiel, anonymat, cree_par)
             SELECT gen_random_uuid(), etablissement_id, $3, matiere_id, libelle, nature, debut + make_interval(days => $4::int), duree_minutes, materiel, anonymat, $5
               FROM ent_exa_epreuve WHERE etablissement_id = $1 AND session_id = $2 AND etat = 'prevue'")
            .bind(etab).bind(id).bind(nid).bind(decalage as i32).bind(acteur).execute(&mut *tx).await.map_err(db)?;
        exa_evenement(&mut tx, etab, types::SESSION_CREEE, nid, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(nid)
    }

    /// brouillon → planifiée : au moins une épreuve prévue, toutes dans la période de la session.
    pub async fn examens_session_planifier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        v: Version,
    ) -> Result<SessionVue, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = session_chargee(&mut tx, etab, id, true).await?;
        if s.version != v.version {
            return Err(refus(
                RefusMetier::Conflit,
                "La session a changé entre-temps : relisez-la.",
            ));
        }
        if s.etat != "brouillon" {
            return Err(refus(
                RefusMetier::Conflit,
                "Seule une session en brouillon se planifie.",
            ));
        }
        let debuts: Vec<DateTime<Utc>> = sqlx::query_scalar("SELECT debut FROM ent_exa_epreuve WHERE etablissement_id = $1 AND session_id = $2 AND etat = 'prevue'")
            .bind(etab).bind(id).fetch_all(&mut *tx).await.map_err(db)?;
        if debuts.is_empty() {
            return Err(refus(
                RefusMetier::Conflit,
                "Une session sans épreuve ne se planifie pas.",
            ));
        }
        for d in debuts {
            let j = jour_local(&mut tx, etab, d).await?;
            if j < s.du || j > s.au {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Une épreuve tombe hors de la période de la session.",
                ));
            }
        }
        sqlx::query("UPDATE ent_exa_session SET etat = 'planifiee', version = version + 1, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).execute(&mut *tx).await.map_err(db)?;
        exa_evenement(&mut tx, etab, types::SESSION_PLANIFIEE, id, acteur).await?;
        let r = session_chargee(&mut tx, etab, id, false).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// Annule la session et ses épreuves (direction ★) ; les candidats sont retirés, rien n'est supprimé.
    pub async fn examens_session_annuler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        m: Motif,
    ) -> Result<(), EntDbError> {
        self.exa_parametrage(etab, acteur, role).await?;
        if !texte_ligne(&m.motif, 1, 300) {
            return Err(refus(
                RefusMetier::Invalide,
                "Le motif tient en 300 caractères au plus.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = session_chargee(&mut tx, etab, id, true).await?;
        if s.etat == "annulee" {
            return Err(refus(
                RefusMetier::Conflit,
                "Cette session est déjà annulée.",
            ));
        }
        // Les candidats des épreuves prévues (et leurs responsables) sont prévenus avant d'être retirés.
        let prevues: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM ent_exa_epreuve WHERE etablissement_id = $1 AND session_id = $2 AND etat = 'prevue' ORDER BY id")
            .bind(etab).bind(id).fetch_all(&mut *tx).await.map_err(db)?;
        for epreuve in prevues {
            crate::notif_modules::annulation_epreuve(&mut tx, etab, epreuve).await?;
        }
        sqlx::query("UPDATE ent_exa_candidat SET retire_le = now() WHERE etablissement_id = $1 AND retire_le IS NULL
                      AND epreuve_id IN (SELECT id FROM ent_exa_epreuve WHERE etablissement_id = $1 AND session_id = $2)")
            .bind(etab).bind(id).execute(&mut *tx).await.map_err(db)?;
        sqlx::query("UPDATE ent_exa_epreuve SET etat = 'annulee', annulee_le = now(), annulee_motif = $3, version = version + 1, modifie_le = now()
                      WHERE etablissement_id = $1 AND session_id = $2 AND etat = 'prevue'")
            .bind(etab).bind(id).bind(m.motif.trim()).execute(&mut *tx).await.map_err(db)?;
        sqlx::query("UPDATE ent_exa_session SET etat = 'annulee', annulee_le = now(), annulee_par = $3, version = version + 1, modifie_le = now()
                      WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).bind(acteur).execute(&mut *tx).await.map_err(db)?;
        exa_evenement(&mut tx, etab, types::SESSION_ANNULEE, id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ── Épreuves ──

    pub async fn examens_epreuve_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        session: Uuid,
        n: NouvelleEpreuve,
    ) -> Result<Uuid, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        valider_epreuve(&n.libelle, &n.nature, n.duree_minutes, &n.materiel)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = session_chargee(&mut tx, etab, session, true).await?;
        if s.etat == "annulee" {
            return Err(refus(RefusMetier::Conflit, "Cette session est annulée."));
        }
        let j = jour_local(&mut tx, etab, n.debut).await?;
        if j < s.du || j > s.au {
            return Err(refus(
                RefusMetier::Invalide,
                "L'épreuve doit tomber dans la période de la session.",
            ));
        }
        let anonymat = match n.anonymat {
            Some(a) => a,
            None => {
                crate::examens_ex1::regles_ou_defaut(&mut tx, etab)
                    .await?
                    .anonymat_defaut
            }
        };
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_exa_epreuve (id, etablissement_id, session_id, matiere_id, libelle, nature, debut, duree_minutes, materiel, anonymat, cree_par)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)")
            .bind(id).bind(etab).bind(session).bind(n.matiere_id).bind(n.libelle.trim()).bind(&n.nature).bind(n.debut).bind(n.duree_minutes)
            .bind(n.materiel.as_deref().map(str::trim).filter(|m| !m.is_empty())).bind(anonymat).bind(acteur)
            .execute(&mut *tx).await.map_err(fk_ou_db)?;
        exa_evenement(&mut tx, etab, types::EPREUVE_MAJ, id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn examens_epreuve_modifier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        m: ModifEpreuve,
    ) -> Result<EpreuveVue, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        valider_epreuve(&m.libelle, &m.nature, m.duree_minutes, &m.materiel)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (e, s) = epreuve_chargee(&mut tx, etab, id).await?;
        if e.version != m.version {
            return Err(refus(
                RefusMetier::Conflit,
                "L'épreuve a changé entre-temps : relisez-la.",
            ));
        }
        if e.etat != "prevue" || s.etat == "annulee" {
            return Err(refus(
                RefusMetier::Conflit,
                "Une épreuve annulée ne se modifie plus.",
            ));
        }
        let j = jour_local(&mut tx, etab, m.debut).await?;
        if j < s.du || j > s.au {
            return Err(refus(
                RefusMetier::Invalide,
                "L'épreuve doit tomber dans la période de la session.",
            ));
        }
        sqlx::query("UPDATE ent_exa_epreuve SET matiere_id = $3, libelle = $4, nature = $5, debut = $6, duree_minutes = $7, materiel = $8, anonymat = $9,
                            version = version + 1, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).bind(m.matiere_id).bind(m.libelle.trim()).bind(&m.nature).bind(m.debut).bind(m.duree_minutes)
            .bind(m.materiel.as_deref().map(str::trim).filter(|x| !x.is_empty())).bind(m.anonymat)
            .execute(&mut *tx).await.map_err(fk_ou_db)?;
        // R-EX4 : les candidats se calculent à la date de l'épreuve ; une date reportée les recalcule.
        recalculer_candidats(&mut tx, etab, id).await?;
        // Heure, durée ou matériel modifiés : les candidats placés reçoivent leur convocation mise à jour.
        crate::notif_modules::convocations_epreuve(&mut tx, etab, id, None).await?;
        exa_evenement(&mut tx, etab, types::EPREUVE_MAJ, id, acteur).await?;
        let l: LigneEpreuve = sqlx::query_as(&format!(
            "{SELECT_EPREUVE} WHERE e.etablissement_id = $1 AND e.id = $2"
        ))
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(vue_epreuve(l))
    }

    /// Annule une épreuve (direction ★, motif) : ses candidats sont retirés ; une session sans épreuve prévue reste telle quelle.
    pub async fn examens_epreuve_annuler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        m: Motif,
    ) -> Result<(), EntDbError> {
        self.exa_parametrage(etab, acteur, role).await?;
        if !texte_ligne(&m.motif, 1, 300) {
            return Err(refus(
                RefusMetier::Invalide,
                "Le motif tient en 300 caractères au plus.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (e, _) = epreuve_chargee(&mut tx, etab, id).await?;
        if e.etat == "annulee" {
            return Err(refus(
                RefusMetier::Conflit,
                "Cette épreuve est déjà annulée.",
            ));
        }
        // Les candidats inscrits (et leurs responsables) sont prévenus avant d'être retirés.
        crate::notif_modules::annulation_epreuve(&mut tx, etab, id).await?;
        sqlx::query("UPDATE ent_exa_candidat SET retire_le = now() WHERE etablissement_id = $1 AND epreuve_id = $2 AND retire_le IS NULL").bind(etab).bind(id).execute(&mut *tx).await.map_err(db)?;
        sqlx::query("UPDATE ent_exa_epreuve SET etat = 'annulee', annulee_le = now(), annulee_motif = $3, version = version + 1, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).bind(m.motif.trim()).execute(&mut *tx).await.map_err(db)?;
        exa_evenement(&mut tx, etab, types::EPREUVE_ANNULEE, id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ── Public et candidats ──

    pub async fn examens_public_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
    ) -> Result<Vec<PublicVue>, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        epreuve_chargee(&mut tx, etab, epreuve).await?;
        let l: Vec<(Uuid, Option<Uuid>, Option<Uuid>, Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
            "SELECT id, niveau_id, classe_id, groupe_id, eleve_id FROM ent_exa_epreuve_public WHERE etablissement_id = $1 AND epreuve_id = $2 ORDER BY cree_le, id LIMIT 300")
            .bind(etab).bind(epreuve).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, niveau_id, classe_id, groupe_id, eleve_id)| PublicVue {
                    id,
                    niveau_id,
                    classe_id,
                    groupe_id,
                    eleve_id,
                },
            )
            .collect())
    }

    /// Ajoute une cible au public et recalcule les candidats ; rend le nombre de candidats vivants.
    pub async fn examens_public_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
        c: CiblePublic,
    ) -> Result<i64, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let n = [
            c.niveau_id.is_some(),
            c.classe_id.is_some(),
            c.groupe_id.is_some(),
            c.eleve_id.is_some(),
        ]
        .iter()
        .filter(|x| **x)
        .count();
        if n != 1 {
            return Err(refus(
                RefusMetier::Invalide,
                "Une cible est un niveau, une classe, un groupe ou un élève, pas plusieurs.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (e, _) = epreuve_chargee(&mut tx, etab, epreuve).await?;
        if e.etat != "prevue" {
            return Err(refus(
                RefusMetier::Conflit,
                "Une épreuve annulée n'a plus de public.",
            ));
        }
        if let Some(el) = c.eleve_id {
            self.exiger_eleve_visible_conn(&mut tx, etab, acteur, role, el)
                .await?;
        }
        let r = sqlx::query("INSERT INTO ent_exa_epreuve_public (id, etablissement_id, epreuve_id, niveau_id, classe_id, groupe_id, eleve_id, cree_par) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)")
            .bind(Uuid::new_v4()).bind(etab).bind(epreuve).bind(c.niveau_id).bind(c.classe_id).bind(c.groupe_id).bind(c.eleve_id).bind(acteur)
            .execute(&mut *tx).await;
        if let Err(sqlx::Error::Database(d)) = &r {
            if d.is_unique_violation() {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Cette cible est déjà dans le public.",
                ));
            }
        }
        r.map_err(fk_ou_db)?;
        recalculer_candidats(&mut tx, etab, epreuve).await?;
        exa_evenement(&mut tx, etab, types::EPREUVE_MAJ, epreuve, acteur).await?;
        let nb: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_exa_candidat WHERE etablissement_id = $1 AND epreuve_id = $2 AND retire_le IS NULL").bind(etab).bind(epreuve).fetch_one(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(nb)
    }

    pub async fn examens_public_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
        public: Uuid,
    ) -> Result<i64, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        epreuve_chargee(&mut tx, etab, epreuve).await?;
        let n = sqlx::query("DELETE FROM ent_exa_epreuve_public WHERE etablissement_id = $1 AND epreuve_id = $2 AND id = $3")
            .bind(etab).bind(epreuve).bind(public).execute(&mut *tx).await.map_err(db_garde)?.rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        recalculer_candidats(&mut tx, etab, epreuve).await?;
        exa_evenement(&mut tx, etab, types::EPREUVE_MAJ, epreuve, acteur).await?;
        let nb: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_exa_candidat WHERE etablissement_id = $1 AND epreuve_id = $2 AND retire_le IS NULL").bind(etab).bind(epreuve).fetch_one(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(nb)
    }

    /// Recalcule les candidats à la demande (par exemple après une arrivée ou un changement de classe).
    pub async fn examens_candidats_recalculer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
    ) -> Result<(i64, i64), EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        epreuve_chargee(&mut tx, etab, epreuve).await?;
        let r = recalculer_candidats(&mut tx, etab, epreuve).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    pub async fn examens_candidats_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
    ) -> Result<Vec<CandidatVue>, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        epreuve_chargee(&mut tx, etab, epreuve).await?;
        let l: Vec<(Uuid, Uuid, String, String, String, Option<String>)> = sqlx::query_as(
            "SELECT c.id, c.eleve_id, e.nom, e.prenom, c.statut, c.motif_exemption
               FROM ent_exa_candidat c JOIN ent_eleve e ON e.etablissement_id = c.etablissement_id AND e.id = c.eleve_id
              WHERE c.etablissement_id = $1 AND c.epreuve_id = $2 AND c.retire_le IS NULL ORDER BY e.nom, e.prenom, c.id LIMIT 1500")
            .bind(etab).bind(epreuve).fetch_all(&mut *tx).await.map_err(db)?;
        let mut v = Vec::with_capacity(l.len());
        for (id, eleve_id, nom, prenom, statut, motif_exemption) in l {
            if !self
                .eleve_cache_au_tiers_conn(&mut tx, etab, acteur, role, eleve_id)
                .await?
            {
                v.push(CandidatVue {
                    id,
                    eleve_id,
                    nom,
                    prenom,
                    statut,
                    motif_exemption,
                });
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Exempte un candidat (EXA-124, direction ★) : motif obligatoire, une seule fois.
    pub async fn examens_candidat_exempter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        candidat: Uuid,
        m: Motif,
    ) -> Result<(), EntDbError> {
        self.exa_parametrage(etab, acteur, role).await?;
        if !texte_ligne(&m.motif, 1, 400) {
            return Err(refus(
                RefusMetier::Invalide,
                "Le motif tient en 400 caractères au plus.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, statut): (Uuid, String) = sqlx::query_as("SELECT eleve_id, statut FROM ent_exa_candidat WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL FOR NO KEY UPDATE")
            .bind(etab).bind(candidat).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        self.exiger_eleve_visible_conn(&mut tx, etab, acteur, role, eleve)
            .await?;
        if statut == "exempte" {
            return Err(refus(RefusMetier::Conflit, "Ce candidat est déjà exempté."));
        }
        sqlx::query("UPDATE ent_exa_candidat SET statut = 'exempte', motif_exemption = $3, exempte_par = $4, exempte_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(candidat).bind(m.motif.trim()).bind(acteur).execute(&mut *tx).await.map_err(db)?;
        exa_evenement(&mut tx, etab, types::EXEMPTION, candidat, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}

/// Une clé étrangère violée (matière, niveau, classe, groupe, élève d'un autre établissement ou inexistant) : introuvable.
fn fk_ou_db(e: sqlx::Error) -> EntDbError {
    if let sqlx::Error::Database(d) = &e {
        if d.is_foreign_key_violation() {
            return introuvable();
        }
    }
    db(e)
}

fn db_garde(e: sqlx::Error) -> EntDbError {
    if let sqlx::Error::Database(d) = &e {
        if d.code().as_deref() == Some("23514") {
            return refus(
                RefusMetier::Conflit,
                "Une épreuve annulée n'a plus de public.",
            );
        }
    }
    db(e)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epreuve_valide() {
        assert!(valider_epreuve("Mathématiques", "ecrit", 120, &None).is_ok());
        assert!(valider_epreuve("  ", "ecrit", 120, &None).is_err());
        assert!(valider_epreuve("Maths", "inconnue", 120, &None).is_err());
        assert!(valider_epreuve("Maths", "ecrit", 4, &None).is_err());
        assert!(valider_epreuve("Maths", "ecrit", 721, &None).is_err());
        assert!(valider_epreuve("Maths", "ecrit", 60, &Some("x".repeat(601))).is_err());
    }
}
