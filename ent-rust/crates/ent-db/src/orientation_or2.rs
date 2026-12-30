//! Socle 37 orientation, lot OR2 (allégé) : plan par niveau, activités, public, encadrants, participations, pointage
//! (`37_ORIENTATION.md` §7 ; ORI-101, 104, 120, 123 à 129, 139, ORI-128). Migration 2742.
//!
//! - **Plan** : objectifs et demi-journées prévues par niveau ; trous signalés (niveau sans activité) ; reprise de l'année précédente.
//! - **Activité** : brouillon → publiée → tenue (ou annulée) ; public imposé **calculé à la date** de l'activité (R-OR : classe ou
//!   groupe ce jour-là), ou volontaires avec capacité et liste d'attente.
//! - **Pointage** : par un encadrant de l'activité ou un gestionnaire ; jamais pour un élève en attente.
//! - **Liste des élèves sans activité** (ORI-128) : aucun pointage « présent » dans l'année.
//!   Hors lot (D-069) : réservation de salle (19), séances touchées (10), intervenants extérieurs.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::orientation_or1::ori_evenement;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus, texte_ligne};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const PLAN_MAJ: &str = "orientation.plan_maj";
    pub const ACTIVITE_CREEE: &str = "orientation.activite_creee";
    pub const ACTIVITE_PUBLIEE: &str = "orientation.activite_publiee";
    pub const ACTIVITE_TENUE: &str = "orientation.activite_tenue";
    pub const ACTIVITE_ANNULEE: &str = "orientation.activite_annulee";
    pub const PARTICIPATION: &str = "orientation.participation";
}

/// Texte libre non vide, borné en caractères.
pub(crate) fn texte_libre(t: &str, max: usize) -> bool {
    !t.trim().is_empty() && t.chars().count() <= max
}

const PRESENCES: [&str; 3] = ["present", "absent", "excuse"];

#[derive(Debug, Clone, Deserialize)]
pub struct MajPlanNiveau {
    pub annee_id: Option<Uuid>,
    pub niveau_id: Uuid,
    pub objectifs: Option<String>,
    pub demi_journees_prevues: i16,
    pub version: Option<i32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlanNiveauVue {
    pub niveau_id: Uuid,
    pub niveau: String,
    pub objectifs: Option<String>,
    pub demi_journees_prevues: i16,
    pub version: i32,
    /// Activités non annulées qui comptent comme demi-journée et visent ce niveau.
    pub planifiees: i64,
    pub tenues: i64,
    /// Aucune activité prévue : à combler.
    pub trou: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelleActivite {
    pub annee_id: Option<Uuid>,
    pub type_id: Uuid,
    pub titre: String,
    pub description: Option<String>,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub lieu: Option<String>,
    pub capacite: Option<i32>,
    pub mode_public: String,
    pub compte_demi_journee: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModifActivite {
    pub titre: String,
    pub description: Option<String>,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub lieu: Option<String>,
    pub capacite: Option<i32>,
    pub version: i32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CibleActivite {
    pub niveau_id: Option<Uuid>,
    pub classe_id: Option<Uuid>,
    pub groupe_id: Option<Uuid>,
    pub eleve_id: Option<Uuid>,
}

/// Encadrants et public visé d'une activité, pour pouvoir les retirer.
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct EquipeActivite {
    pub encadrants: Vec<MembreActivite>,
    pub publics: Vec<MembreActivite>,
}

#[derive(Debug, Clone, serde::Serialize, sqlx::FromRow)]
pub struct MembreActivite {
    pub id: Uuid,
    pub libelle: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ActiviteVue {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub type_id: Uuid,
    pub titre: String,
    pub description: Option<String>,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub lieu: Option<String>,
    pub capacite: Option<i32>,
    pub mode_public: String,
    pub compte_demi_journee: bool,
    pub etat: String,
    pub version: i32,
    pub participants: i64,
    pub en_attente: i64,
}

/// Une activité vue par l'élève ou sa famille.
#[derive(Debug, Clone, Serialize)]
pub struct MonActivite {
    pub id: Uuid,
    pub titre: String,
    pub description: Option<String>,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub lieu: Option<String>,
    pub volontaires: bool,
    /// `volontaire`, `attente`, `impose` ou rien.
    pub inscription: Option<String>,
    pub presence: Option<String>,
    pub complet: bool,
    /// Publiée et pas encore commencée.
    pub ouverte: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ParticipantVue {
    pub participation_id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub inscription: String,
    pub presence: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Pointage {
    pub presence: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct EleveSansActivite {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
}

type LigneActivite = (
    Uuid,
    Uuid,
    Uuid,
    String,
    Option<String>,
    DateTime<Utc>,
    DateTime<Utc>,
    Option<String>,
    Option<i32>,
    String,
    bool,
    String,
    i32,
    i64,
    i64,
);

const SELECT_ACTIVITE: &str =
    "SELECT a.id, a.annee_id, a.type_id, a.titre, a.description, a.debut, a.fin, a.lieu, a.capacite, a.mode_public, a.compte_demi_journee, a.etat, a.version,
            (SELECT count(*) FROM ent_ori_participation p WHERE p.etablissement_id = a.etablissement_id AND p.activite_id = a.id AND p.retire_le IS NULL AND p.inscription <> 'attente'),
            (SELECT count(*) FROM ent_ori_participation p WHERE p.etablissement_id = a.etablissement_id AND p.activite_id = a.id AND p.retire_le IS NULL AND p.inscription = 'attente')
       FROM ent_ori_activite a";

fn vue(l: LigneActivite) -> ActiviteVue {
    let (
        id,
        annee_id,
        type_id,
        titre,
        description,
        debut,
        fin,
        lieu,
        capacite,
        mode_public,
        compte_demi_journee,
        etat,
        version,
        participants,
        en_attente,
    ) = l;
    ActiviteVue {
        id,
        annee_id,
        type_id,
        titre,
        description,
        debut,
        fin,
        lieu,
        capacite,
        mode_public,
        compte_demi_journee,
        etat,
        version,
        participants,
        en_attente,
    }
}

pub(crate) fn erreur_garde(e: sqlx::Error) -> EntDbError {
    if let sqlx::Error::Database(d) = &e {
        if d.code().as_deref() == Some("23514") {
            return refus(
                RefusMetier::Conflit,
                "L'activité n'est plus modifiable dans cet état, ou elle est complète.",
            );
        }
        if d.is_unique_violation() {
            return refus(RefusMetier::Conflit, "Déjà présent.");
        }
        if d.is_foreign_key_violation() {
            return introuvable();
        }
    }
    db(e)
}

pub(crate) async fn annee_ou_courante(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Option<Uuid>,
) -> Result<Uuid, EntDbError> {
    let r: Option<Uuid> = match annee {
        Some(a) => {
            sqlx::query_scalar(
                "SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(a)
            .fetch_optional(conn)
            .await
        }
        None => {
            sqlx::query_scalar(
                "SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante",
            )
            .bind(etab)
            .fetch_optional(conn)
            .await
        }
    }
    .map_err(db)?;
    r.ok_or_else(introuvable)
}

/// Charge l'activité (verrouillée) : (état, mode, début, version).
async fn activite_chargee(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<(String, String, DateTime<Utc>, i32), EntDbError> {
    sqlx::query_as("SELECT etat, mode_public, debut, version FROM ent_ori_activite WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE")
        .bind(etab).bind(id).fetch_optional(conn).await.map_err(db)?.ok_or_else(introuvable)
}

async fn exiger_eleve_lui_meme(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
    role: &str,
    eleve: Uuid,
) -> Result<(), EntDbError> {
    let (est_eleve, _) =
        crate::examens_ex12::lien_avec_eleve(conn, etab, acteur, role, eleve).await?;
    if est_eleve {
        Ok(())
    } else {
        Err(EntDbError::Forbidden)
    }
}

async fn exiger_pas_commencee(
    conn: &mut PgConnection,
    etab: Uuid,
    activite: Uuid,
) -> Result<(), EntDbError> {
    let (_, _, debut, _) = activite_chargee(conn, etab, activite).await?;
    if debut <= Utc::now() {
        return Err(refus(
            RefusMetier::Conflit,
            "L'activité a commencé : adressez-vous à l'équipe d'orientation.",
        ));
    }
    Ok(())
}

async fn inscrire_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
    activite: Uuid,
    eleve: Uuid,
) -> Result<String, EntDbError> {
    let (etat, mode, _, _) = activite_chargee(conn, etab, activite).await?;
    if etat != "publiee" || mode != "volontaires" {
        return Err(refus(
            RefusMetier::Conflit,
            "Les inscriptions ne s'ouvrent que sur une activité publiée de volontaires.",
        ));
    }
    let (cap, pris): (Option<i32>, i64) = sqlx::query_as(
            "SELECT a.capacite, (SELECT count(*) FROM ent_ori_participation p WHERE p.etablissement_id = a.etablissement_id AND p.activite_id = a.id AND p.inscription = 'volontaire' AND p.retire_le IS NULL)
               FROM ent_ori_activite a WHERE a.etablissement_id = $1 AND a.id = $2")
            .bind(etab).bind(activite).fetch_one(&mut *conn).await.map_err(db)?;
    let statut = if cap.is_some_and(|c| pris >= c as i64) {
        "attente"
    } else {
        "volontaire"
    };
    let existant: Option<(Uuid, Option<DateTime<Utc>>)> = sqlx::query_as("SELECT id, retire_le FROM ent_ori_participation WHERE etablissement_id = $1 AND activite_id = $2 AND eleve_id = $3 FOR UPDATE")
            .bind(etab).bind(activite).bind(eleve).fetch_optional(&mut *conn).await.map_err(db)?;
    match existant {
        Some((_, None)) => return Err(refus(RefusMetier::Conflit, "Cet élève est déjà inscrit.")),
        Some((id, Some(_))) => {
            sqlx::query("UPDATE ent_ori_participation SET inscription = $3, retire_le = NULL, presence = 'inconnue', cree_le = now() WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab).bind(id).bind(statut).execute(&mut *conn).await.map_err(erreur_garde)?;
        }
        None => {
            sqlx::query("INSERT INTO ent_ori_participation (id, etablissement_id, activite_id, eleve_id, inscription) VALUES ($1, $2, $3, $4, $5)")
                    .bind(Uuid::new_v4()).bind(etab).bind(activite).bind(eleve).bind(statut).execute(&mut *conn).await.map_err(erreur_garde)?;
        }
    }
    ori_evenement(conn, etab, types::PARTICIPATION, activite, acteur).await?;
    Ok(statut.into())
}

async fn desinscrire_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
    activite: Uuid,
    eleve: Uuid,
) -> Result<(), EntDbError> {
    let (etat, mode, _, _) = activite_chargee(conn, etab, activite).await?;
    if etat != "publiee" || mode != "volontaires" {
        return Err(refus(
            RefusMetier::Conflit,
            "Désinscription impossible sur cette activité.",
        ));
    }
    let parti: Option<String> = sqlx::query_scalar("UPDATE ent_ori_participation SET retire_le = now(), presence = 'inconnue' WHERE etablissement_id = $1 AND activite_id = $2 AND eleve_id = $3 AND retire_le IS NULL RETURNING inscription")
        .bind(etab).bind(activite).bind(eleve).fetch_optional(&mut *conn).await.map_err(erreur_garde)?;
    let Some(parti) = parti else {
        return Err(introuvable());
    };
    // Seule une place libérée fait monter la liste d'attente, et jamais au-delà de la capacité.
    if parti == "volontaire" {
        sqlx::query("UPDATE ent_ori_participation SET inscription = 'volontaire' WHERE etablissement_id = $1 AND id = (
                        SELECT p.id FROM ent_ori_participation p WHERE p.etablissement_id = $1 AND p.activite_id = $2 AND p.inscription = 'attente' AND p.retire_le IS NULL
                         ORDER BY p.cree_le, p.id LIMIT 1)
                       AND (SELECT a.capacite IS NULL OR (SELECT count(*) FROM ent_ori_participation q WHERE q.etablissement_id = a.etablissement_id AND q.activite_id = a.id AND q.inscription = 'volontaire' AND q.retire_le IS NULL) < a.capacite
                              FROM ent_ori_activite a WHERE a.etablissement_id = $1 AND a.id = $2)")
            .bind(etab).bind(activite).execute(&mut *conn).await.map_err(erreur_garde)?;
    }
    ori_evenement(conn, etab, types::PARTICIPATION, activite, acteur).await?;
    Ok(())
}

/// Vrai (SQL) si l'activité `a` n'a pas de public, ou si l'élève `$2` en fait partie à la date de l'activité.
const DANS_LE_PUBLIC: &str = "(NOT EXISTS (SELECT 1 FROM ent_ori_activite_public v WHERE v.etablissement_id = a.etablissement_id AND v.activite_id = a.id)
    OR EXISTS (SELECT 1 FROM ent_ori_activite_public v WHERE v.etablissement_id = a.etablissement_id AND v.activite_id = a.id AND (v.eleve_id = $2
        OR EXISTS (SELECT 1 FROM ent_affectation f LEFT JOIN ent_classe c ON c.etablissement_id = f.etablissement_id AND c.id = f.classe_id
                    WHERE f.etablissement_id = a.etablissement_id AND f.eleve_id = $2 AND f.date_debut <= (a.debut AT TIME ZONE 'Europe/Paris')::date
                      AND (f.date_fin IS NULL OR f.date_fin >= (a.debut AT TIME ZONE 'Europe/Paris')::date)
                      AND (f.classe_id = v.classe_id OR f.groupe_id = v.groupe_id OR c.niveau_id = v.niveau_id)))))";

/// Recalcule les participants **imposés** à la date de l'activité : ajoute les nouveaux, retire (retire_le) ceux qui ne sont
/// plus dans le public. Sans effet pour une activité de volontaires. Rend (ajoutés, retirés).
pub(crate) async fn recalculer_imposes(
    conn: &mut PgConnection,
    etab: Uuid,
    activite: Uuid,
) -> Result<(i64, i64), EntDbError> {
    let (debut, mode): (DateTime<Utc>, String) = sqlx::query_as(
        "SELECT debut, mode_public FROM ent_ori_activite WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(activite)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    if mode != "impose" {
        return Ok((0, 0));
    }
    let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1, $2)")
        .bind(etab)
        .bind(debut)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
    let attendus: Vec<Uuid> = sqlx::query_scalar(
        "WITH pub AS (SELECT niveau_id, classe_id, groupe_id, eleve_id FROM ent_ori_activite_public WHERE etablissement_id = $1 AND activite_id = $2),
              ids AS (
                SELECT a.eleve_id FROM ent_affectation a
                  LEFT JOIN ent_classe c ON c.etablissement_id = a.etablissement_id AND c.id = a.classe_id
                  JOIN pub p ON (p.classe_id IS NOT NULL AND p.classe_id = a.classe_id)
                             OR (p.groupe_id IS NOT NULL AND p.groupe_id = a.groupe_id)
                             OR (p.niveau_id IS NOT NULL AND p.niveau_id = c.niveau_id)
                 WHERE a.etablissement_id = $1 AND a.date_debut <= $3 AND (a.date_fin IS NULL OR a.date_fin >= $3)
                UNION SELECT eleve_id FROM pub WHERE eleve_id IS NOT NULL)
         SELECT e.id FROM ent_eleve e JOIN ids ON ids.eleve_id = e.id
          WHERE e.etablissement_id = $1 AND e.status = 'actif' AND e.fusionne_dans IS NULL AND (e.date_sortie IS NULL OR e.date_sortie > $3)
          ORDER BY e.id")
        .bind(etab).bind(activite).bind(jour).fetch_all(&mut *conn).await.map_err(db)?;
    let retires = sqlx::query(
        "UPDATE ent_ori_participation SET retire_le = now(), presence = 'inconnue' WHERE etablissement_id = $1 AND activite_id = $2 AND inscription = 'imposee'
            AND retire_le IS NULL AND presence = 'inconnue' AND NOT (eleve_id = ANY($3))")
        .bind(etab).bind(activite).bind(&attendus).execute(&mut *conn).await.map_err(db)?.rows_affected() as i64;
    // Un élève retiré puis de nouveau attendu reprend sa ligne ; les autres sont créés.
    sqlx::query("UPDATE ent_ori_participation SET retire_le = NULL WHERE etablissement_id = $1 AND activite_id = $2 AND inscription = 'imposee' AND retire_le IS NOT NULL AND eleve_id = ANY($3)")
        .bind(etab).bind(activite).bind(&attendus).execute(&mut *conn).await.map_err(db)?;
    let ajoutes = sqlx::query(
        "INSERT INTO ent_ori_participation (id, etablissement_id, activite_id, eleve_id, inscription)
         SELECT gen_random_uuid(), $1, $2, x, 'imposee' FROM unnest($3::uuid[]) AS x ON CONFLICT (etablissement_id, activite_id, eleve_id) DO NOTHING")
        .bind(etab).bind(activite).bind(&attendus).execute(&mut *conn).await.map_err(erreur_garde)?.rows_affected() as i64;
    Ok((ajoutes, retires))
}

impl PgEnt {
    // ── Plan (ORI-101, 104) ──

    pub async fn orientation_plan_maj_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        m: MajPlanNiveau,
    ) -> Result<(), EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        if !(0..=40).contains(&m.demi_journees_prevues)
            || m.objectifs
                .as_deref()
                .is_some_and(|o| !texte_libre(o, 1500))
        {
            return Err(refus(
                RefusMetier::Invalide,
                "De 0 à 40 demi-journées ; objectifs de 1500 caractères au plus.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_ou_courante(&mut tx, etab, m.annee_id).await?;
        let objectifs = m
            .objectifs
            .as_deref()
            .map(str::trim)
            .filter(|o| !o.is_empty());
        let v: Option<i32> = sqlx::query_scalar("SELECT version FROM ent_ori_plan_niveau WHERE etablissement_id = $1 AND annee_id = $2 AND niveau_id = $3 FOR UPDATE")
            .bind(etab).bind(annee).bind(m.niveau_id).fetch_optional(&mut *tx).await.map_err(db)?;
        match (v, m.version) {
            (None, _) => {
                sqlx::query("INSERT INTO ent_ori_plan_niveau (etablissement_id, annee_id, niveau_id, objectifs, demi_journees_prevues, modifie_par) VALUES ($1, $2, $3, $4, $5, $6)")
                    .bind(etab).bind(annee).bind(m.niveau_id).bind(objectifs).bind(m.demi_journees_prevues).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
            }
            (Some(x), Some(lue)) if x == lue => {
                sqlx::query("UPDATE ent_ori_plan_niveau SET objectifs = $4, demi_journees_prevues = $5, version = version + 1, modifie_par = $6, modifie_le = now()
                              WHERE etablissement_id = $1 AND annee_id = $2 AND niveau_id = $3")
                    .bind(etab).bind(annee).bind(m.niveau_id).bind(objectifs).bind(m.demi_journees_prevues).bind(acteur).execute(&mut *tx).await.map_err(db)?;
            }
            _ => {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Le plan de ce niveau a changé depuis votre lecture : rechargez.",
                ))
            }
        }
        ori_evenement(&mut tx, etab, types::PLAN_MAJ, m.niveau_id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Le plan de l'année : un niveau par ligne, avec les activités prévues et tenues ; `trou` si aucune activité ne le vise.
    pub async fn orientation_plan_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Option<Uuid>,
    ) -> Result<Vec<PlanNiveauVue>, EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_ou_courante(&mut tx, etab, annee).await?;
        let defaut: Option<i16> = sqlx::query_scalar("SELECT demi_journees_prevues_defaut FROM ent_ori_parametre_annee WHERE etablissement_id = $1 AND annee_id = $2")
            .bind(etab).bind(annee).fetch_optional(&mut *tx).await.map_err(db)?;
        type L = (
            Uuid,
            String,
            Option<String>,
            Option<i16>,
            Option<i32>,
            i64,
            i64,
        );
        let l: Vec<L> = sqlx::query_as(
            "SELECT n.id, n.libelle, p.objectifs, p.demi_journees_prevues, p.version,
                    (SELECT count(DISTINCT a.id) FROM ent_ori_activite a JOIN ent_ori_activite_public ap ON ap.etablissement_id = a.etablissement_id AND ap.activite_id = a.id
                       LEFT JOIN ent_classe c ON c.etablissement_id = ap.etablissement_id AND c.id = ap.classe_id
                      WHERE a.etablissement_id = n.etablissement_id AND a.annee_id = $2 AND a.etat <> 'annulee' AND a.compte_demi_journee
                        AND (ap.niveau_id = n.id OR c.niveau_id = n.id)),
                    (SELECT count(DISTINCT a.id) FROM ent_ori_activite a JOIN ent_ori_activite_public ap ON ap.etablissement_id = a.etablissement_id AND ap.activite_id = a.id
                       LEFT JOIN ent_classe c ON c.etablissement_id = ap.etablissement_id AND c.id = ap.classe_id
                      WHERE a.etablissement_id = n.etablissement_id AND a.annee_id = $2 AND a.etat = 'tenue' AND a.compte_demi_journee
                        AND (ap.niveau_id = n.id OR c.niveau_id = n.id))
               FROM ent_niveau n LEFT JOIN ent_ori_plan_niveau p ON p.etablissement_id = n.etablissement_id AND p.annee_id = $2 AND p.niveau_id = n.id
              WHERE n.etablissement_id = $1 ORDER BY n.libelle, n.id LIMIT 100")
            .bind(etab).bind(annee).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(niveau_id, niveau, objectifs, prevues, version, planifiees, tenues)| {
                    PlanNiveauVue {
                        niveau_id,
                        niveau,
                        objectifs,
                        demi_journees_prevues: prevues.or(defaut).unwrap_or(4),
                        version: version.unwrap_or(0),
                        planifiees,
                        tenues,
                        trou: planifiees == 0,
                    }
                },
            )
            .collect())
    }

    /// Reprend le plan (objectifs, demi-journées) d'une année vers une autre, sans écraser (ORI-101). Rend le nombre de niveaux copiés.
    pub async fn orientation_plan_copier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        de: Uuid,
        vers: Uuid,
    ) -> Result<i64, EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        if de == vers {
            return Err(refus(
                RefusMetier::Invalide,
                "Choisissez deux années différentes.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        annee_ou_courante(&mut tx, etab, Some(de)).await?;
        annee_ou_courante(&mut tx, etab, Some(vers)).await?;
        let n = sqlx::query("INSERT INTO ent_ori_plan_niveau (etablissement_id, annee_id, niveau_id, objectifs, demi_journees_prevues, modifie_par)
                             SELECT etablissement_id, $3, niveau_id, objectifs, demi_journees_prevues, $4 FROM ent_ori_plan_niveau WHERE etablissement_id = $1 AND annee_id = $2
                             ON CONFLICT (etablissement_id, annee_id, niveau_id) DO NOTHING")
            .bind(etab).bind(de).bind(vers).bind(acteur).execute(&mut *tx).await.map_err(db)?.rows_affected() as i64;
        if n > 0 {
            ori_evenement(&mut tx, etab, types::PLAN_MAJ, vers, acteur).await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    // ── Activités (ORI-120, 123, 127, 129) ──

    pub async fn orientation_activite_creer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: NouvelleActivite,
    ) -> Result<Uuid, EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        if !texte_ligne(&n.titre, 1, 200)
            || !["impose", "volontaires"].contains(&n.mode_public.as_str())
            || n.fin <= n.debut
            || n.description
                .as_deref()
                .is_some_and(|d| !texte_libre(d, 3000))
            || n.lieu.as_deref().is_some_and(|l| !texte_ligne(l, 1, 300))
            || n.capacite.is_some_and(|c| !(1..=2000).contains(&c))
        {
            return Err(refus(RefusMetier::Invalide, "Titre (200 caractères), description (3000), lieu (300), capacité (1 à 2000), mode ou horaires invalides."));
        }
        if n.mode_public == "volontaires" && n.capacite.is_none() {
            return Err(refus(
                RefusMetier::Invalide,
                "Une activité de volontaires porte une capacité.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_ou_courante(&mut tx, etab, n.annee_id).await?;
        let (demi, archive): (bool, bool) = sqlx::query_as("SELECT compte_demi_journee, archive_le IS NOT NULL FROM ent_ori_type_activite WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(n.type_id).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        if archive {
            return Err(refus(
                RefusMetier::Invalide,
                "Ce type d'activité est archivé.",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_ori_activite (id, etablissement_id, annee_id, type_id, titre, description, debut, fin, lieu, capacite, mode_public, compte_demi_journee, cree_par)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)")
            .bind(id).bind(etab).bind(annee).bind(n.type_id).bind(n.titre.trim()).bind(n.description.as_deref().map(str::trim)).bind(n.debut).bind(n.fin)
            .bind(n.lieu.as_deref().map(str::trim)).bind(n.capacite).bind(&n.mode_public).bind(n.compte_demi_journee.unwrap_or(demi)).bind(acteur)
            .execute(&mut *tx).await.map_err(erreur_garde)?;
        ori_evenement(&mut tx, etab, types::ACTIVITE_CREEE, id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Qui encadre et qui est visé (gestion).
    pub async fn orientation_equipe_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<EquipeActivite, EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        activite_chargee(&mut tx, etab, id).await?;
        let encadrants = sqlx::query_as::<_, MembreActivite>(
            "SELECT e.user_id AS id, u.display_name AS libelle FROM ent_ori_activite_encadrant e JOIN ent_user u ON u.id = e.user_id \
              WHERE e.etablissement_id = $1 AND e.activite_id = $2 ORDER BY 2, 1",
        )
        .bind(etab).bind(id).fetch_all(&mut *tx).await.map_err(db)?;
        let publics = sqlx::query_as::<_, MembreActivite>(
            "SELECT p.id, COALESCE('Niveau ' || n.libelle, 'Classe ' || c.libelle, 'Groupe ' || g.libelle, trim(el.prenom || ' ' || el.nom), 'Public') AS libelle \
               FROM ent_ori_activite_public p \
               LEFT JOIN ent_niveau n ON n.etablissement_id = p.etablissement_id AND n.id = p.niveau_id \
               LEFT JOIN ent_classe c ON c.etablissement_id = p.etablissement_id AND c.id = p.classe_id \
               LEFT JOIN ent_groupe g ON g.etablissement_id = p.etablissement_id AND g.id = p.groupe_id \
               LEFT JOIN ent_eleve el ON el.etablissement_id = p.etablissement_id AND el.id = p.eleve_id \
              WHERE p.etablissement_id = $1 AND p.activite_id = $2 ORDER BY 2, 1",
        )
        .bind(etab).bind(id).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(EquipeActivite {
            encadrants,
            publics,
        })
    }

    pub async fn orientation_activite_modifier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        m: ModifActivite,
    ) -> Result<(), EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        if !texte_ligne(&m.titre, 1, 200)
            || m.fin <= m.debut
            || m.lieu.as_deref().is_some_and(|l| !texte_ligne(l, 1, 300))
            || m.capacite.is_some_and(|c| !(1..=2000).contains(&c))
        {
            return Err(refus(
                RefusMetier::Invalide,
                "Titre, lieu, capacité ou horaires invalides.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (etat, mode, _, version) = activite_chargee(&mut tx, etab, id).await?;
        if version != m.version {
            return Err(refus(
                RefusMetier::Conflit,
                "L'activité a changé depuis votre lecture : rechargez.",
            ));
        }
        if mode == "volontaires" && m.capacite.is_none() {
            return Err(refus(
                RefusMetier::Invalide,
                "Une activité de volontaires porte une capacité.",
            ));
        }
        if etat == "tenue" || etat == "annulee" {
            return Err(refus(
                RefusMetier::Conflit,
                "Une activité tenue ou annulée ne se modifie plus.",
            ));
        }
        sqlx::query("UPDATE ent_ori_activite SET titre = $3, description = $4, debut = $5, fin = $6, lieu = $7, capacite = $8, version = version + 1, modifie_le = now()
                      WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).bind(m.titre.trim()).bind(m.description.as_deref().map(str::trim)).bind(m.debut).bind(m.fin).bind(m.lieu.as_deref().map(str::trim)).bind(m.capacite)
            .execute(&mut *tx).await.map_err(erreur_garde)?;
        if etat == "publiee" {
            recalculer_imposes(&mut tx, etab, id).await?;
        }
        ori_evenement(&mut tx, etab, types::ACTIVITE_CREEE, id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn orientation_activites_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Option<Uuid>,
    ) -> Result<Vec<ActiviteVue>, EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_ou_courante(&mut tx, etab, annee).await?;
        let l: Vec<LigneActivite> = sqlx::query_as(&format!("{SELECT_ACTIVITE} WHERE a.etablissement_id = $1 AND a.annee_id = $2 ORDER BY a.debut, a.id LIMIT 500"))
            .bind(etab).bind(annee).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(vue).collect())
    }

    /// Les activités dont la personne est encadrante (pointage mobile, ORI-126) : publiées ou tenues des trente derniers jours.
    pub async fn orientation_mes_encadrements_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
    ) -> Result<Vec<ActiviteVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<LigneActivite> = sqlx::query_as(&format!(
            "{SELECT_ACTIVITE} WHERE a.etablissement_id = $1 AND a.etat IN ('publiee', 'tenue') AND a.debut > now() - interval '30 days'
                AND EXISTS (SELECT 1 FROM ent_ori_activite_encadrant x WHERE x.etablissement_id = a.etablissement_id AND x.activite_id = a.id AND x.user_id = $2)
              ORDER BY a.debut, a.id LIMIT 100"))
            .bind(etab).bind(acteur).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(vue).collect())
    }

    pub async fn orientation_public_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        activite: Uuid,
        c: CibleActivite,
    ) -> Result<i64, EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        if [
            c.niveau_id.is_some(),
            c.classe_id.is_some(),
            c.groupe_id.is_some(),
            c.eleve_id.is_some(),
        ]
        .iter()
        .filter(|x| **x)
        .count()
            != 1
        {
            return Err(refus(
                RefusMetier::Invalide,
                "Une cible est un niveau, une classe, un groupe ou un élève, pas plusieurs.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (etat, mode, _, _) = activite_chargee(&mut tx, etab, activite).await?;
        if mode != "impose" {
            return Err(refus(
                RefusMetier::Conflit,
                "Une activité de volontaires n'a pas de public imposé.",
            ));
        }
        if let Some(el) = c.eleve_id {
            self.exiger_eleve_visible_conn(&mut tx, etab, acteur, role, el)
                .await?;
        }
        sqlx::query("INSERT INTO ent_ori_activite_public (id, etablissement_id, activite_id, niveau_id, classe_id, groupe_id, eleve_id, cree_par) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)")
            .bind(Uuid::new_v4()).bind(etab).bind(activite).bind(c.niveau_id).bind(c.classe_id).bind(c.groupe_id).bind(c.eleve_id).bind(acteur)
            .execute(&mut *tx).await.map_err(erreur_garde)?;
        if etat == "publiee" {
            recalculer_imposes(&mut tx, etab, activite).await?;
        }
        let nb: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_ori_participation WHERE etablissement_id = $1 AND activite_id = $2 AND retire_le IS NULL").bind(etab).bind(activite).fetch_one(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(nb)
    }

    pub async fn orientation_public_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        activite: Uuid,
        public: Uuid,
    ) -> Result<(), EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (etat, _, _, _) = activite_chargee(&mut tx, etab, activite).await?;
        let n = sqlx::query("DELETE FROM ent_ori_activite_public WHERE etablissement_id = $1 AND activite_id = $2 AND id = $3")
            .bind(etab).bind(activite).bind(public).execute(&mut *tx).await.map_err(erreur_garde)?.rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        if etat == "publiee" {
            recalculer_imposes(&mut tx, etab, activite).await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn orientation_encadrant_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        activite: Uuid,
        user: Uuid,
    ) -> Result<(), EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        activite_chargee(&mut tx, etab, activite).await?;
        let ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2 AND role NOT IN ('parent', 'eleve'))")
            .bind(etab).bind(user).fetch_one(&mut *tx).await.map_err(db)?;
        if !ok {
            return Err(refus(
                RefusMetier::Invalide,
                "Cette personne n'est pas un membre du personnel de l'établissement.",
            ));
        }
        sqlx::query("INSERT INTO ent_ori_activite_encadrant (id, etablissement_id, activite_id, user_id, cree_par) VALUES ($1, $2, $3, $4, $5)")
            .bind(Uuid::new_v4()).bind(etab).bind(activite).bind(user).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn orientation_encadrant_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        activite: Uuid,
        user: Uuid,
    ) -> Result<(), EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("DELETE FROM ent_ori_activite_encadrant WHERE etablissement_id = $1 AND activite_id = $2 AND user_id = $3")
            .bind(etab).bind(activite).bind(user).execute(&mut *tx).await.map_err(erreur_garde)?.rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Publie l'activité aux élèves et aux familles (ORI-123) : elle doit avoir un public imposé (ou être de volontaires) ;
    /// les participants imposés sont calculés à la date de l'activité. Rend le nombre d'imposés.
    pub async fn orientation_activite_publier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<i64, EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (etat, mode, _, _) = activite_chargee(&mut tx, etab, id).await?;
        if etat != "brouillon" {
            return Err(refus(RefusMetier::Conflit, "Seul un brouillon se publie."));
        }
        let publics: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_ori_activite_public WHERE etablissement_id = $1 AND activite_id = $2").bind(etab).bind(id).fetch_one(&mut *tx).await.map_err(db)?;
        if mode == "impose" && publics == 0 {
            return Err(refus(RefusMetier::Invalide, "Une activité imposée a un public : ajoutez un niveau, une classe, un groupe ou un élève."));
        }
        sqlx::query("UPDATE ent_ori_activite SET etat = 'publiee', version = version + 1, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).execute(&mut *tx).await.map_err(erreur_garde)?;
        let (ajoutes, _) = recalculer_imposes(&mut tx, etab, id).await?;
        ori_evenement(&mut tx, etab, types::ACTIVITE_PUBLIEE, id, acteur).await?;
        crate::orientation_avis::prevenir_participants(
            &mut tx,
            etab,
            id,
            "orientation.activite",
            "Une activité d'orientation est prévue",
            "Ouvrez ScolIA pour voir la date.",
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(ajoutes)
    }

    /// Annule une activité (ORI-129) : un brouillon ou une activité publiée ; l'événement avertit les inscrits.
    pub async fn orientation_activite_annuler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (etat, _, _, _) = activite_chargee(&mut tx, etab, id).await?;
        if etat != "brouillon" && etat != "publiee" {
            return Err(refus(
                RefusMetier::Conflit,
                "Cette activité est déjà tenue ou annulée.",
            ));
        }
        sqlx::query("UPDATE ent_ori_activite SET etat = 'annulee', version = version + 1, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).execute(&mut *tx).await.map_err(erreur_garde)?;
        ori_evenement(&mut tx, etab, types::ACTIVITE_ANNULEE, id, acteur).await?;
        // Un brouillon n'a jamais été annoncé : son abandon ne prévient personne.
        if etat == "publiee" {
            crate::orientation_avis::prevenir_participants(
                &mut tx,
                etab,
                id,
                "orientation.activite_annulee",
                "Une activité d'orientation est annulée",
                "Ouvrez ScolIA pour voir le détail.",
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Clôt une activité publiée (ORI-127) : elle passe à « tenue » ; les présences non pointées restent « inconnue » et sont
    /// rendues pour relance. Rend leur nombre.
    pub async fn orientation_activite_clore_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<i64, EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (etat, _, _, _) = activite_chargee(&mut tx, etab, id).await?;
        if etat != "publiee" {
            return Err(refus(
                RefusMetier::Conflit,
                "Seule une activité publiée se clôt.",
            ));
        }
        let non_pointes: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_ori_participation WHERE etablissement_id = $1 AND activite_id = $2 AND retire_le IS NULL AND inscription <> 'attente' AND presence = 'inconnue'")
            .bind(etab).bind(id).fetch_one(&mut *tx).await.map_err(db)?;
        sqlx::query("UPDATE ent_ori_activite SET etat = 'tenue', version = version + 1, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).execute(&mut *tx).await.map_err(erreur_garde)?;
        ori_evenement(&mut tx, etab, types::ACTIVITE_TENUE, id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(non_pointes)
    }

    // ── Participations (ORI-124 à 126) ──

    pub async fn orientation_participants_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        activite: Uuid,
    ) -> Result<Vec<ParticipantVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.exiger_gestion_ou_encadrant(&mut tx, etab, acteur, role, activite)
            .await?;
        let encadrant: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_ori_activite_encadrant WHERE etablissement_id = $1 AND activite_id = $2 AND user_id = $3)")
            .bind(etab).bind(activite).bind(acteur).fetch_one(&mut *tx).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, String, String, String, String)> = sqlx::query_as(
            "SELECT p.id, p.eleve_id, e.nom, e.prenom, p.inscription, p.presence FROM ent_ori_participation p
               JOIN ent_eleve e ON e.etablissement_id = p.etablissement_id AND e.id = p.eleve_id
              WHERE p.etablissement_id = $1 AND p.activite_id = $2 AND p.retire_le IS NULL ORDER BY p.inscription = 'attente', e.nom, e.prenom, p.id LIMIT 2000")
            .bind(etab).bind(activite).fetch_all(&mut *tx).await.map_err(db)?;
        // L'encadrant du jour garde la liste entière : il fait l'appel et répond des élèves présents.
        let caches = if encadrant {
            std::collections::HashSet::new()
        } else {
            let ids: Vec<Uuid> = l.iter().map(|x| x.1).collect();
            self.eleves_caches_au_tiers_conn(&mut tx, etab, acteur, role, &ids)
                .await?
        };
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .filter(|x| !caches.contains(&x.1))
            .map(
                |(participation_id, eleve_id, nom, prenom, inscription, presence)| ParticipantVue {
                    participation_id,
                    eleve_id,
                    nom,
                    prenom,
                    inscription,
                    presence,
                },
            )
            .collect())
    }

    /// Droit de gestion d'orientation, ou encadrant de cette activité.
    async fn exiger_gestion_ou_encadrant(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        activite: Uuid,
    ) -> Result<(), EntDbError> {
        if self.ori_gestion(etab, acteur, role).await.is_ok() {
            return Ok(());
        }
        let ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_ori_activite_encadrant WHERE etablissement_id = $1 AND activite_id = $2 AND user_id = $3)")
            .bind(etab).bind(activite).bind(acteur).fetch_one(conn).await.map_err(db)?;
        if ok {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Inscrit un élève comme volontaire (ORI-125) ; activité pleine : liste d'attente. Rend `volontaire` ou `attente`.
    pub async fn orientation_inscrire_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        activite: Uuid,
        eleve: Uuid,
    ) -> Result<String, EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.exiger_eleve_visible_conn(&mut tx, etab, acteur, role, eleve)
            .await?;
        let statut = inscrire_tx(&mut tx, etab, acteur, activite, eleve).await?;
        tx.commit().await.map_err(db)?;
        Ok(statut)
    }

    /// ORI-125 : l'élève s'inscrit lui-même, jusqu'au début de l'activité.
    pub async fn orientation_m_inscrire_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        activite: Uuid,
        eleve: Uuid,
    ) -> Result<String, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_eleve_lui_meme(&mut tx, etab, acteur, role, eleve).await?;
        exiger_pas_commencee(&mut tx, etab, activite).await?;
        let dans: Option<bool> = sqlx::query_scalar(&format!("SELECT {DANS_LE_PUBLIC} FROM ent_ori_activite a WHERE a.etablissement_id = $1 AND a.id = $3"))
            .bind(etab).bind(eleve).bind(activite).fetch_optional(&mut *tx).await.map_err(db)?;
        if dans != Some(true) {
            return Err(introuvable());
        }
        let statut = inscrire_tx(&mut tx, etab, acteur, activite, eleve).await?;
        tx.commit().await.map_err(db)?;
        Ok(statut)
    }

    /// ORI-125 : l'élève se désinscrit, jusqu'au début de l'activité.
    pub async fn orientation_me_desinscrire_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        activite: Uuid,
        eleve: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_eleve_lui_meme(&mut tx, etab, acteur, role, eleve).await?;
        exiger_pas_commencee(&mut tx, etab, activite).await?;
        desinscrire_tx(&mut tx, etab, acteur, activite, eleve).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// ORI-123 : les activités publiées à venir ou suivies par cet élève, lues par lui ou ses responsables. Les activités
    /// imposées n'apparaissent que si l'élève y est attendu ; les activités de volontaires sont toutes proposées.
    pub async fn orientation_activites_eleve_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Vec<MonActivite>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        crate::examens_ex12::lien_avec_eleve(&mut tx, etab, acteur, role, eleve).await?;
        let annee = annee_ou_courante(&mut tx, etab, None).await?;
        let l: Vec<(Uuid, String, Option<String>, DateTime<Utc>, DateTime<Utc>, Option<String>, String, Option<String>, Option<String>, bool, bool)> = sqlx::query_as(&format!(
            "SELECT a.id, a.titre, a.description, a.debut, a.fin, a.lieu, a.mode_public, p.inscription, p.presence,
                    a.capacite IS NOT NULL AND (SELECT count(*) FROM ent_ori_participation q WHERE q.etablissement_id = a.etablissement_id AND q.activite_id = a.id AND q.inscription = 'volontaire' AND q.retire_le IS NULL) >= a.capacite,
                    a.etat = 'publiee' AND a.debut > now()
               FROM ent_ori_activite a
               LEFT JOIN ent_ori_participation p ON p.etablissement_id = a.etablissement_id AND p.activite_id = a.id AND p.eleve_id = $2 AND p.retire_le IS NULL
              WHERE a.etablissement_id = $1 AND a.annee_id = $3 AND a.etat IN ('publiee', 'tenue')
                AND (p.id IS NOT NULL OR (a.mode_public = 'volontaires' AND a.etat = 'publiee' AND a.debut > now() AND {DANS_LE_PUBLIC}))
              ORDER BY a.debut, a.id LIMIT 200"))
            .bind(etab).bind(eleve).bind(annee).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(
                    id,
                    titre,
                    description,
                    debut,
                    fin,
                    lieu,
                    mode,
                    inscription,
                    presence,
                    complet,
                    ouverte,
                )| MonActivite {
                    id,
                    titre,
                    description,
                    debut,
                    fin,
                    lieu,
                    volontaires: mode == "volontaires",
                    inscription,
                    presence,
                    complet,
                    ouverte,
                },
            )
            .collect())
    }

    /// Désinscrit un volontaire ; le premier en attente prend la place (ORI-125, ORI-124).
    pub async fn orientation_desinscrire_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        activite: Uuid,
        eleve: Uuid,
    ) -> Result<(), EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        desinscrire_tx(&mut tx, etab, acteur, activite, eleve).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Pointe la présence d'un élève (ORI-126) : encadrant de l'activité ou gestionnaire ; activité publiée ou tenue.
    pub async fn orientation_pointer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        activite: Uuid,
        eleve: Uuid,
        p: Pointage,
    ) -> Result<(), EntDbError> {
        if !PRESENCES.contains(&p.presence.as_str()) {
            return Err(refus(
                RefusMetier::Invalide,
                "Présence : présent, absent ou excusé.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.exiger_gestion_ou_encadrant(&mut tx, etab, acteur, role, activite)
            .await?;
        let (etat, _, _, _) = activite_chargee(&mut tx, etab, activite).await?;
        if etat != "publiee" && etat != "tenue" {
            return Err(refus(
                RefusMetier::Conflit,
                "On ne pointe qu'une activité publiée ou tenue.",
            ));
        }
        let n = sqlx::query("UPDATE ent_ori_participation SET presence = $4, pointe_par = $5, pointe_le = now()
                              WHERE etablissement_id = $1 AND activite_id = $2 AND eleve_id = $3 AND retire_le IS NULL")
            .bind(etab).bind(activite).bind(eleve).bind(&p.presence).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?.rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        ori_evenement(&mut tx, etab, types::PARTICIPATION, activite, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Élèves du niveau (affectation du jour) sans aucune présence pointée dans l'année (ORI-128).
    pub async fn orientation_sans_activite_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        niveau: Uuid,
        annee: Option<Uuid>,
    ) -> Result<Vec<EleveSansActivite>, EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_ou_courante(&mut tx, etab, annee).await?;
        let l: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT e.id, e.nom, e.prenom FROM ent_eleve e
               JOIN ent_affectation a ON a.etablissement_id = e.etablissement_id AND a.eleve_id = e.id
                AND a.date_debut <= ent_aujourdhui_etab($1) AND (a.date_fin IS NULL OR a.date_fin >= ent_aujourdhui_etab($1))
               JOIN ent_classe c ON c.etablissement_id = a.etablissement_id AND c.id = a.classe_id AND c.niveau_id = $3
              WHERE e.etablissement_id = $1 AND e.status = 'actif' AND e.fusionne_dans IS NULL
                AND NOT EXISTS (SELECT 1 FROM ent_ori_participation p JOIN ent_ori_activite x ON x.etablissement_id = p.etablissement_id AND x.id = p.activite_id
                                 WHERE p.etablissement_id = e.etablissement_id AND p.eleve_id = e.id AND x.annee_id = $2 AND p.presence = 'present')
              GROUP BY e.id, e.nom, e.prenom ORDER BY e.nom, e.prenom, e.id LIMIT 2000")
            .bind(etab).bind(annee).bind(niveau).fetch_all(&mut *tx).await.map_err(db)?;
        let ids: Vec<Uuid> = l.iter().map(|x| x.0).collect();
        let caches = self
            .eleves_caches_au_tiers_conn(&mut tx, etab, acteur, role, &ids)
            .await?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .filter(|x| !caches.contains(&x.0))
            .map(|(eleve_id, nom, prenom)| EleveSansActivite {
                eleve_id,
                nom,
                prenom,
            })
            .collect())
    }
}
