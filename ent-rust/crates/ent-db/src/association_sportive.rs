//! Socle 43, lot PS4 : association sportive (`docs/socles/43_PERISCOLAIRE_TRANSPORTS.md` ; migration 7305).
//!
//! Droits : `periscolaire.gerer` (adhésions, équipes, cotisation et tout le reste), `periscolaire.lire` (lecture).
//! L'encadrant désigné d'une équipe (professeur d'EPS) compose son équipe, pose les créneaux, crée les rencontres,
//! convoque et saisit présences et résultats, sans droit de gestion. La famille (autorité parentale) et l'élève lisent
//! leurs convocations et répondent ; l'adhésion d'un mineur n'est valide qu'avec l'autorisation d'un titulaire.
//!
//! Aucun encaissement : la cotisation est une donnée. Aucune donnée de santé : l'aptitude est lue à la volée dans les
//! inaptitudes d'EPS (socle 34) et réduite à `apte` / `adaptee` / `non_apte`, montrée au seul encadrement. Aucun nom
//! d'élève dans les notifications ni le journal. Les faits ne se suppriment pas.

use std::collections::HashMap;

use chrono::{Datelike, Months, NaiveDate, NaiveTime};
use ent_auth::Action;
use ent_types::association_sportive::*;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::dossier_personnes::aujourdhui_tx;
use crate::periscolaire::{journal_tx, libelles_eleves_tx};
use crate::periscolaire_suites::prevenir_familles_tx;
use crate::personnels::{agent_du_compte_tx, conflit, db, ecriture, introuvable, invalide};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

const CATEGORIES: [&str; 5] = ["benjamins", "minimes", "cadets", "juniors_seniors", "mixte"];
const GENRES: [&str; 3] = ["entrainement", "rencontre", "competition"];
const CADRES: [&str; 4] = ["unss", "interne", "amical", "autre"];
const NIVEAUX: [&str; 4] = ["district", "departemental", "academique", "national"];

/// Saison (année civile de la rentrée) d'un jour : elle change au 1er août.
pub fn saison_de(jour: NaiveDate) -> i16 {
    let a = if jour.month() >= 8 {
        jour.year()
    } else {
        jour.year() - 1
    };
    a as i16
}

/// Majeur au jour donné ; date de naissance inconnue : traité comme mineur.
pub fn est_majeur(naissance: Option<NaiveDate>, jour: NaiveDate) -> bool {
    naissance
        .and_then(|n| n.checked_add_months(Months::new(216)))
        .is_some_and(|m| m <= jour)
}

/// Réduit les natures d'inaptitude en cours à un état sans donnée de santé.
pub fn aptitude_de(natures: &[String]) -> &'static str {
    if natures.iter().any(|n| n == "totale") {
        "non_apte"
    } else if natures.is_empty() {
        "apte"
    } else {
        "adaptee"
    }
}

fn texte<'a>(s: &'a str, max: usize, message: &'static str) -> Result<&'a str, EntDbError> {
    let t = s.trim();
    if t.is_empty() || t.chars().count() > max || t.chars().any(char::is_control) {
        return Err(invalide(message));
    }
    Ok(t)
}

fn texte_facultatif(
    s: Option<&str>,
    max: usize,
    message: &'static str,
) -> Result<Option<String>, EntDbError> {
    match s.map(str::trim).filter(|t| !t.is_empty()) {
        None => Ok(None),
        Some(t) => texte(t, max, message).map(|t| Some(t.to_string())),
    }
}

/// Ce que le compte peut faire.
struct Qui {
    gestion: bool,
    lecture: bool,
    agent: Option<Uuid>,
}

impl Qui {
    fn modifie(&self, encadrant: Option<Uuid>) -> bool {
        self.gestion || (self.agent.is_some() && self.agent == encadrant)
    }
}

#[derive(sqlx::FromRow)]
struct LigneEquipe {
    id: Uuid,
    saison: i16,
    code: String,
    libelle: String,
    sport: String,
    categorie: String,
    encadrant_agent_id: Option<Uuid>,
}

const COLS_EQUIPE: &str = "id, saison, code, libelle, sport, categorie, encadrant_agent_id";

#[derive(sqlx::FromRow)]
struct LigneRencontre {
    id: Uuid,
    equipe_id: Uuid,
    equipe_libelle: String,
    encadrant_agent_id: Option<Uuid>,
    genre: String,
    cadre: String,
    niveau: Option<String>,
    libelle: String,
    lieu: String,
    jour: NaiveDate,
    heure_rdv: NaiveTime,
    heure_retour: Option<NaiveTime>,
    etat: String,
    resultat: Option<String>,
    classement: Option<i16>,
    convoques: i64,
}

impl LigneRencontre {
    fn dto(self) -> RencontreAsDto {
        RencontreAsDto {
            id: self.id,
            equipe_id: self.equipe_id,
            equipe_libelle: self.equipe_libelle,
            genre: self.genre,
            cadre: self.cadre,
            niveau: self.niveau,
            libelle: self.libelle,
            lieu: self.lieu,
            jour: self.jour,
            heure_rdv: self.heure_rdv,
            heure_retour: self.heure_retour,
            etat: self.etat,
            resultat: self.resultat,
            classement: self.classement,
            convoques: self.convoques,
        }
    }
}

const SELECT_RENCONTRE: &str = "SELECT r.id, r.equipe_id, e.libelle AS equipe_libelle, e.encadrant_agent_id, r.genre, r.cadre, r.niveau,
        r.libelle, r.lieu, r.jour, r.heure_rdv, r.heure_retour, r.etat, r.resultat, r.classement,
        (SELECT count(*) FROM ent_as_convocation c WHERE c.etablissement_id = r.etablissement_id AND c.rencontre_id = r.id
            AND c.annulee_le IS NULL) AS convoques
   FROM ent_as_rencontre r JOIN ent_as_equipe e ON e.etablissement_id = r.etablissement_id AND e.id = r.equipe_id";

async fn equipe_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    verrou: bool,
) -> Result<LigneEquipe, EntDbError> {
    sqlx::query_as(&format!(
        "SELECT {COLS_EQUIPE} FROM ent_as_equipe WHERE etablissement_id = $1 AND id = $2 {}",
        if verrou { "FOR UPDATE" } else { "" }
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

async fn rencontre_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<LigneRencontre, EntDbError> {
    // Verrou sur la rencontre seule, puis lecture.
    sqlx::query(
        "SELECT 1 FROM ent_as_rencontre WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    sqlx::query_as(&format!(
        "{SELECT_RENCONTRE} WHERE r.etablissement_id = $1 AND r.id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_one(conn)
    .await
    .map_err(db)
}

/// Natures d'inaptitude d'EPS en cours au jour donné, par élève. Rien d'autre ne sort du module santé.
async fn aptitudes_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleves: &[Uuid],
    jour: NaiveDate,
) -> Result<HashMap<Uuid, &'static str>, EntDbError> {
    let l: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT eleve_id, nature FROM ent_san_inaptitude
          WHERE etablissement_id = $1 AND eleve_id = ANY($2) AND matiere = 'eps' AND du <= $3 AND au >= $3
            AND (levee_le IS NULL OR levee_le > $3)",
    )
    .bind(etab).bind(eleves).bind(jour).fetch_all(conn).await.map_err(db)?;
    let mut natures: HashMap<Uuid, Vec<String>> = HashMap::new();
    for (e, n) in l {
        natures.entry(e).or_default().push(n);
    }
    Ok(eleves
        .iter()
        .map(|e| {
            (
                *e,
                aptitude_de(natures.get(e).map(Vec::as_slice).unwrap_or(&[])),
            )
        })
        .collect())
}

async fn naissance_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
) -> Result<Option<NaiveDate>, EntDbError> {
    let l: Option<(Option<NaiveDate>,)> = sqlx::query_as(
        "SELECT date_naissance FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    l.map(|x| x.0).ok_or_else(introuvable)
}

async fn cotisation_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    saison: i16,
) -> Result<Option<i32>, EntDbError> {
    let l: Option<(Option<i32>,)> = sqlx::query_as(
        "SELECT cotisation_centimes FROM ent_as_saison WHERE etablissement_id = $1 AND saison = $2",
    )
    .bind(etab)
    .bind(saison)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    Ok(l.and_then(|x| x.0))
}

type LigneAdhesion = (
    Uuid,
    Uuid,
    i16,
    String,
    Option<i32>,
    Option<NaiveDate>,
    Option<String>,
);

const COLS_ADHESION: &str =
    "id, eleve_id, saison, etat, cotisation_centimes, autorisee_le, autorisation_source";

fn dto_adhesion(l: LigneAdhesion, libelle: String) -> AdhesionAsDto {
    let (id, eleve_id, saison, etat, cotisation_centimes, autorisee_le, autorisation_source) = l;
    AdhesionAsDto {
        id,
        eleve_id,
        eleve_libelle: libelle,
        saison,
        etat,
        cotisation_centimes,
        autorisee_le,
        autorisation_source,
    }
}

async fn adhesion_en_cours_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    saison: i16,
) -> Result<Option<LigneAdhesion>, EntDbError> {
    sqlx::query_as(&format!(
        "SELECT {COLS_ADHESION} FROM ent_as_adhesion WHERE etablissement_id = $1 AND eleve_id = $2 AND saison = $3 AND etat <> 'retiree' FOR UPDATE"
    ))
    .bind(etab).bind(eleve).bind(saison).fetch_optional(conn).await.map_err(db)
}

async fn adhesion_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<LigneAdhesion, EntDbError> {
    sqlx::query_as(&format!("SELECT {COLS_ADHESION} FROM ent_as_adhesion WHERE etablissement_id = $1 AND id = $2 FOR UPDATE"))
        .bind(etab).bind(id).fetch_optional(conn).await.map_err(db)?.ok_or_else(introuvable)
}

/// Crée l'adhésion de la saison ; `autorisation` absente : en attente d'un titulaire.
async fn creer_adhesion_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    saison: i16,
    autorisation: Option<(NaiveDate, &str)>,
    actor: Uuid,
) -> Result<Uuid, EntDbError> {
    let id = Uuid::new_v4();
    let cotisation = cotisation_tx(&mut *conn, etab, saison).await?;
    sqlx::query(
        "INSERT INTO ent_as_adhesion (id, etablissement_id, eleve_id, saison, etat, cotisation_centimes, autorisee_le, autorisation_source, autorisee_par, cree_par)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
    )
    .bind(id).bind(etab).bind(eleve).bind(saison)
    .bind(if autorisation.is_some() { "valide" } else { "attente_autorisation" })
    .bind(cotisation).bind(autorisation.map(|a| a.0)).bind(autorisation.map(|a| a.1))
    .bind(autorisation.map(|_| actor)).bind(actor)
    .execute(conn).await
    .map_err(|e| {
        if matches!(&e, sqlx::Error::Database(d) if d.is_unique_violation()) { conflit("Cet élève a déjà une adhésion pour la saison.") } else { ecriture(e) }
    })?;
    Ok(id)
}

async fn valider_adhesion_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    date: NaiveDate,
    source: &str,
    actor: Uuid,
) -> Result<(), EntDbError> {
    sqlx::query("UPDATE ent_as_adhesion SET etat = 'valide', autorisee_le = $3, autorisation_source = $4, autorisee_par = $5 WHERE etablissement_id = $1 AND id = $2")
        .bind(etab).bind(id).bind(date).bind(source).bind(actor).execute(conn).await.map_err(ecriture)?;
    Ok(())
}

/// Retire l'adhésion : l'élève quitte ses équipes et ses convocations à venir sont annulées.
async fn retirer_adhesion_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    eleve: Uuid,
    jour: NaiveDate,
) -> Result<(), EntDbError> {
    sqlx::query("UPDATE ent_as_adhesion SET etat = 'retiree', retiree_le = now() WHERE etablissement_id = $1 AND id = $2 AND etat <> 'retiree'")
        .bind(etab).bind(id).execute(&mut *conn).await.map_err(ecriture)?;
    sqlx::query("UPDATE ent_as_membre SET retire_le = now() WHERE etablissement_id = $1 AND adhesion_id = $2 AND retire_le IS NULL")
        .bind(etab).bind(id).execute(&mut *conn).await.map_err(ecriture)?;
    sqlx::query(
        "UPDATE ent_as_convocation c SET annulee_le = now() FROM ent_as_rencontre r
          WHERE c.etablissement_id = $1 AND c.eleve_id = $2 AND c.annulee_le IS NULL
            AND r.etablissement_id = c.etablissement_id AND r.id = c.rencontre_id AND r.jour >= $3 AND r.etat = 'prevue'",
    )
    .bind(etab).bind(eleve).bind(jour).execute(conn).await.map_err(ecriture)?;
    Ok(())
}

/// Prévient les titulaires et l'élève (s'il a un compte). Aucun nom dans le texte.
async fn prevenir_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    kind: &str,
    titre: &str,
    corps: &str,
) -> Result<(), EntDbError> {
    let source = Uuid::new_v4();
    prevenir_familles_tx(&mut *conn, etab, &[eleve], source, kind, titre, corps).await?;
    sqlx::query(
        "INSERT INTO ent_notification (id, etablissement_id, destinataire_user_id, eleve_id, kind, titre, corps, source_event_id)
         SELECT gen_random_uuid(), etablissement_id, user_id, eleve_id, $3, $4, $5, $6 FROM ent_eleve_compte
          WHERE etablissement_id = $1 AND eleve_id = $2
         ON CONFLICT (source_event_id, destinataire_user_id, kind) DO NOTHING",
    )
    .bind(etab).bind(eleve).bind(kind).bind(titre).bind(corps).bind(source)
    .execute(conn).await.map_err(db)?;
    Ok(())
}

async fn dto_equipe_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    e: LigneEquipe,
    modifiable: bool,
) -> Result<EquipeAsDto, EntDbError> {
    let (membres,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_as_membre WHERE etablissement_id = $1 AND equipe_id = $2 AND retire_le IS NULL")
        .bind(etab).bind(e.id).fetch_one(&mut *conn).await.map_err(db)?;
    let creneaux: Vec<(Uuid, i16, NaiveTime, NaiveTime, String)> = sqlx::query_as(
        "SELECT id, jour_semaine, heure_debut, heure_fin, lieu FROM ent_as_creneau
          WHERE etablissement_id = $1 AND equipe_id = $2 AND retire_le IS NULL ORDER BY jour_semaine, heure_debut",
    )
    .bind(etab).bind(e.id).fetch_all(conn).await.map_err(db)?;
    Ok(EquipeAsDto {
        id: e.id,
        saison: e.saison,
        code: e.code,
        libelle: e.libelle,
        sport: e.sport,
        categorie: e.categorie,
        encadrant_agent_id: e.encadrant_agent_id,
        membres,
        modifiable,
        creneaux: creneaux
            .into_iter()
            .map(
                |(id, jour_semaine, heure_debut, heure_fin, lieu)| CreneauAsDto {
                    id,
                    jour_semaine,
                    heure_debut,
                    heure_fin,
                    lieu,
                },
            )
            .collect(),
    })
}

/// L'accord des titulaires suffit-il ? Un seul par défaut ; les deux si l'établissement l'exige. Un titulaire dont
/// l'autorité ou le droit de communication est suspendu n'est pas dans `actifs` : son accord ne compte pas et il n'est
/// pas attendu.
pub fn accord_suffisant(deux: bool, actifs: &[Uuid], accords: &[Uuid]) -> bool {
    if deux {
        !actifs.is_empty() && actifs.iter().all(|p| accords.contains(p))
    } else {
        actifs.iter().any(|p| accords.contains(p))
    }
}

async fn deux_titulaires_tx(conn: &mut PgConnection, etab: Uuid) -> Result<bool, EntDbError> {
    let v: Option<bool> = sqlx::query_scalar(
        "SELECT deux_titulaires FROM ent_as_reglage WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    Ok(v.unwrap_or(false))
}

/// Les titulaires de l'autorité parentale en droit d'agir : (personne, compte).
async fn titulaires_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
) -> Result<Vec<(Uuid, Option<Uuid>)>, EntDbError> {
    sqlx::query_as(
        "SELECT DISTINCT personne_id, user_id FROM ent_eleve_lien_rubrique
          WHERE rubrique = 'activites' AND NOT restreint AND autorite_parentale AND etablissement_id = $1 AND eleve_id = $2",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_all(conn)
    .await
    .map_err(db)
}

async fn accords_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    adhesion: Uuid,
) -> Result<Vec<Uuid>, EntDbError> {
    sqlx::query_scalar(
        "SELECT personne_id FROM ent_as_autorisation WHERE etablissement_id = $1 AND adhesion_id = $2",
    )
    .bind(etab)
    .bind(adhesion)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// Les élèves du compte : (élève, lui-même ?). Titulaire de l'autorité parentale sans interdiction, ou élève.
async fn mes_eleves_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
) -> Result<Vec<(Uuid, bool)>, EntDbError> {
    sqlx::query_as(
        "SELECT eleve_id, bool_or(soi) FROM (
            SELECT eleve_id, false AS soi FROM ent_eleve_lien_rubrique
             WHERE rubrique = 'activites' AND NOT restreint AND etablissement_id = $1 AND user_id = $2 AND autorite_parentale
            UNION ALL
            SELECT eleve_id, true FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2
         ) x GROUP BY eleve_id ORDER BY eleve_id",
    )
    .bind(etab).bind(user).fetch_all(conn).await.map_err(db)
}

/// L'élève doit être celui du compte (404 uniforme). Renvoie « lui-même ».
async fn exiger_le_mien_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
    eleve: Uuid,
) -> Result<bool, EntDbError> {
    mes_eleves_tx(conn, etab, user)
        .await?
        .into_iter()
        .find(|x| x.0 == eleve)
        .map(|x| x.1)
        .ok_or_else(introuvable)
}

impl PgEnt {
    async fn as_qui(&self, etab: Uuid, actor: Uuid, role: &str) -> Result<Qui, EntDbError> {
        let gestion = self
            .a_action_etablissement(etab, actor, role, Action::PeriscolaireGerer)
            .await?;
        let lecture = gestion
            || self
                .a_action_etablissement(etab, actor, role, Action::PeriscolaireLire)
                .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let agent = agent_du_compte_tx(&mut tx, etab, actor, jour)
            .await?
            .map(|x| x.agent_id);
        Ok(Qui {
            gestion,
            lecture,
            agent,
        })
    }

    async fn as_gestion(&self, etab: Uuid, actor: Uuid, role: &str) -> Result<(), EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PeriscolaireGerer)
            .await
    }

    pub async fn as_acces_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<AccesAsDto, EntDbError> {
        let q = self.as_qui(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let saison = saison_de(aujourdhui_tx(&mut tx, etab).await?);
        let encadrant: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_as_equipe WHERE etablissement_id = $1 AND saison = $2 AND encadrant_agent_id = $3)")
            .bind(etab).bind(saison).bind(q.agent).fetch_one(&mut *tx).await.map_err(db)?;
        Ok(AccesAsDto {
            gestion: q.gestion,
            lecture: q.lecture,
            encadrant,
        })
    }

    // ---- Saison et adhésions --------------------------------------------------------------------------------------

    pub async fn as_saison_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<SaisonAsDto, EntDbError> {
        let q = self.as_qui(etab, actor, role).await?;
        if !q.lecture && q.agent.is_none() {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let saison = saison_de(aujourdhui_tx(&mut tx, etab).await?);
        let cotisation_centimes = cotisation_tx(&mut tx, etab, saison).await?;
        Ok(SaisonAsDto {
            saison,
            cotisation_centimes,
            deux_titulaires: deux_titulaires_tx(&mut tx, etab).await?,
        })
    }

    /// La cotisation de la saison courante ; les adhésions déjà créées gardent leur montant.
    pub async fn as_fixer_cotisation_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &CotisationAsBody,
    ) -> Result<SaisonAsDto, EntDbError> {
        self.as_gestion(etab, actor, role).await?;
        if b.cotisation_centimes
            .is_some_and(|c| !(0..=100_000).contains(&c))
        {
            return Err(invalide("Cotisation invalide (1 000 € au plus)."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let saison = saison_de(aujourdhui_tx(&mut tx, etab).await?);
        sqlx::query(
            "INSERT INTO ent_as_saison (id, etablissement_id, saison, cotisation_centimes, maj_par) VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (etablissement_id, saison) DO UPDATE SET cotisation_centimes = EXCLUDED.cotisation_centimes, maj_par = EXCLUDED.maj_par, maj_le = now()",
        )
        .bind(Uuid::new_v4()).bind(etab).bind(saison).bind(b.cotisation_centimes).bind(actor)
        .execute(&mut *tx).await.map_err(ecriture)?;
        journal_tx(
            &mut tx,
            etab,
            None,
            "as_cotisation",
            "Cotisation de l'association sportive",
            json!({ "saison": saison, "centimes": b.cotisation_centimes }),
            actor,
        )
        .await?;
        let deux_titulaires = deux_titulaires_tx(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(SaisonAsDto {
            saison,
            cotisation_centimes: b.cotisation_centimes,
            deux_titulaires,
        })
    }

    /// Réglage : un titulaire suffit (défaut) ou les deux. Les adhésions déjà validées ne changent pas.
    pub async fn as_fixer_reglage_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ReglageAsBody,
    ) -> Result<(), EntDbError> {
        self.as_gestion(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_as_reglage (etablissement_id, deux_titulaires, maj_par) VALUES ($1, $2, $3)
             ON CONFLICT (etablissement_id) DO UPDATE SET deux_titulaires = EXCLUDED.deux_titulaires, maj_par = EXCLUDED.maj_par, maj_le = now()",
        )
        .bind(etab).bind(b.deux_titulaires).bind(actor)
        .execute(&mut *tx).await.map_err(ecriture)?;
        journal_tx(
            &mut tx,
            etab,
            None,
            "as_reglage",
            "Autorisation d'adhésion à l'association sportive",
            json!({ "deux_titulaires": b.deux_titulaires }),
            actor,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Les adhésions de la saison courante (lecture, ou encadrant d'une équipe pour la composer).
    pub async fn as_adhesions_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<AdhesionAsDto>, EntDbError> {
        let q = self.as_qui(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let saison = saison_de(aujourdhui_tx(&mut tx, etab).await?);
        if !q.lecture {
            let encadrant: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_as_equipe WHERE etablissement_id = $1 AND saison = $2 AND encadrant_agent_id = $3)")
                .bind(etab).bind(saison).bind(q.agent).fetch_one(&mut *tx).await.map_err(db)?;
            if !encadrant {
                return Err(EntDbError::Forbidden);
            }
        }
        let l: Vec<LigneAdhesion> = sqlx::query_as(&format!(
            "SELECT {COLS_ADHESION} FROM ent_as_adhesion WHERE etablissement_id = $1 AND saison = $2 AND etat <> 'retiree' ORDER BY cree_le, id"
        ))
        .bind(etab).bind(saison).fetch_all(&mut *tx).await.map_err(db)?;
        let noms =
            libelles_eleves_tx(&mut tx, etab, &l.iter().map(|x| x.1).collect::<Vec<_>>()).await?;
        Ok(l.into_iter()
            .map(|x| {
                let n = noms.get(&x.1).cloned().unwrap_or_default();
                dto_adhesion(x, n)
            })
            .collect())
    }

    /// Autorisation reçue par l'établissement : date passée (un an au plus) ; `majeur` exige un élève majeur.
    async fn as_verifier_autorisation_tx(
        conn: &mut PgConnection,
        etab: Uuid,
        eleve: Uuid,
        date: NaiveDate,
        source: &str,
        jour: NaiveDate,
    ) -> Result<(), EntDbError> {
        if !matches!(source, "secretariat" | "majeur")
            || date > jour
            || (jour - date).num_days() > 366
        {
            return Err(invalide(
                "Autorisation invalide (date passée et source connue).",
            ));
        }
        if source == "majeur" && !est_majeur(naissance_tx(conn, etab, eleve).await?, date) {
            return Err(invalide(
                "L'élève n'est pas majeur : l'autorisation d'un titulaire est nécessaire.",
            ));
        }
        Ok(())
    }

    pub async fn as_adherer_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &AdhererAsBody,
    ) -> Result<AdhesionAsDto, EntDbError> {
        self.as_gestion(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        naissance_tx(&mut tx, etab, b.eleve_id).await?;
        let autorisation = match (b.autorisee_le, b.autorisation_source.as_deref()) {
            (None, None) => None,
            (Some(d), Some(s)) => {
                Self::as_verifier_autorisation_tx(&mut tx, etab, b.eleve_id, d, s, jour).await?;
                Some((d, s))
            }
            _ => {
                return Err(invalide(
                    "La date et la source de l'autorisation vont ensemble.",
                ))
            }
        };
        let id = creer_adhesion_tx(
            &mut tx,
            etab,
            b.eleve_id,
            saison_de(jour),
            autorisation,
            actor,
        )
        .await?;
        journal_tx(
            &mut tx,
            etab,
            Some(b.eleve_id),
            "as_adhesion",
            "Adhésion à l'association sportive",
            json!({ "adhesion_id": id }),
            actor,
        )
        .await?;
        let l = adhesion_tx(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto_adhesion(l, String::new()))
    }

    pub async fn as_autoriser_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &AutoriserAsBody,
    ) -> Result<AdhesionAsDto, EntDbError> {
        self.as_gestion(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let l = adhesion_tx(&mut tx, etab, id).await?;
        if l.3 != "attente_autorisation" {
            return Err(conflit("Cette adhésion n'attend pas d'autorisation."));
        }
        Self::as_verifier_autorisation_tx(
            &mut tx,
            etab,
            l.1,
            b.autorisee_le,
            &b.autorisation_source,
            jour,
        )
        .await?;
        valider_adhesion_tx(
            &mut tx,
            etab,
            id,
            b.autorisee_le,
            &b.autorisation_source,
            actor,
        )
        .await?;
        journal_tx(
            &mut tx,
            etab,
            Some(l.1),
            "as_autorisation",
            "Autorisation reçue (association sportive)",
            json!({ "adhesion_id": id }),
            actor,
        )
        .await?;
        let l = adhesion_tx(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto_adhesion(l, String::new()))
    }

    pub async fn as_retirer_adhesion_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<AdhesionAsDto, EntDbError> {
        self.as_gestion(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let l = adhesion_tx(&mut tx, etab, id).await?;
        if l.3 == "retiree" {
            return Err(conflit("Cette adhésion est déjà retirée."));
        }
        retirer_adhesion_tx(&mut tx, etab, id, l.1, jour).await?;
        journal_tx(
            &mut tx,
            etab,
            Some(l.1),
            "as_retrait",
            "Adhésion retirée",
            json!({ "adhesion_id": id }),
            actor,
        )
        .await?;
        let l = adhesion_tx(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto_adhesion(l, String::new()))
    }

    // ---- Équipes, créneaux, membres --------------------------------------------------------------------------------

    pub async fn as_creer_equipe_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &CreerEquipeAsBody,
    ) -> Result<EquipeAsDto, EntDbError> {
        self.as_gestion(etab, actor, role).await?;
        if b.code.is_empty()
            || b.code.len() > 40
            || !b
                .code
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        {
            return Err(invalide(
                "Code invalide (minuscules, chiffres et _, 40 caractères au plus).",
            ));
        }
        let libelle = texte(
            &b.libelle,
            100,
            "Libellé invalide (100 caractères au plus).",
        )?;
        let sport = texte(&b.sport, 60, "Sport invalide (60 caractères au plus).")?;
        if !CATEGORIES.contains(&b.categorie.as_str()) {
            return Err(invalide("Catégorie inconnue."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let saison = saison_de(aujourdhui_tx(&mut tx, etab).await?);
        if let Some(a) = b.encadrant_agent_id {
            let ok: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_agent WHERE etablissement_id = $1 AND id = $2)",
            )
            .bind(etab)
            .bind(a)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !ok {
                return Err(introuvable());
            }
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_as_equipe (id, etablissement_id, saison, code, libelle, sport, categorie, encadrant_agent_id, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(id).bind(etab).bind(saison).bind(&b.code).bind(libelle).bind(sport).bind(&b.categorie).bind(b.encadrant_agent_id).bind(actor)
        .execute(&mut *tx).await
        .map_err(|e| {
            if matches!(&e, sqlx::Error::Database(d) if d.is_unique_violation()) { conflit("Une équipe porte déjà ce code cette saison.") } else { ecriture(e) }
        })?;
        journal_tx(
            &mut tx,
            etab,
            None,
            "as_equipe_creee",
            "Équipe sportive créée",
            json!({ "equipe_id": id }),
            actor,
        )
        .await?;
        let e = equipe_tx(&mut tx, etab, id, false).await?;
        let dto = dto_equipe_tx(&mut tx, etab, e, true).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Les équipes de la saison : toutes (lecture), sinon celles que le compte encadre.
    pub async fn as_equipes_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<EquipeAsDto>, EntDbError> {
        let q = self.as_qui(etab, actor, role).await?;
        if !q.lecture && q.agent.is_none() {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let saison = saison_de(aujourdhui_tx(&mut tx, etab).await?);
        let l: Vec<LigneEquipe> = sqlx::query_as(&format!(
            "SELECT {COLS_EQUIPE} FROM ent_as_equipe WHERE etablissement_id = $1 AND saison = $2 AND ($3 OR encadrant_agent_id = $4) ORDER BY libelle, id"
        ))
        .bind(etab).bind(saison).bind(q.lecture).bind(q.agent).fetch_all(&mut *tx).await.map_err(db)?;
        let mut out = Vec::new();
        for e in l {
            let m = q.modifie(e.encadrant_agent_id);
            out.push(dto_equipe_tx(&mut tx, etab, e, m).await?);
        }
        Ok(out)
    }

    pub async fn as_ajouter_creneau_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        equipe: Uuid,
        b: &CreerCreneauAsBody,
    ) -> Result<EquipeAsDto, EntDbError> {
        let q = self.as_qui(etab, actor, role).await?;
        if !(1..=7).contains(&b.jour_semaine) || b.heure_fin <= b.heure_debut {
            return Err(invalide(
                "Créneau invalide (jour de 1 à 7, fin après le début).",
            ));
        }
        let lieu = texte(&b.lieu, 100, "Lieu invalide (100 caractères au plus).")?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = equipe_tx(&mut tx, etab, equipe, true).await?;
        if !q.modifie(e.encadrant_agent_id) {
            return Err(EntDbError::Forbidden);
        }
        sqlx::query("INSERT INTO ent_as_creneau (id, etablissement_id, equipe_id, jour_semaine, heure_debut, heure_fin, lieu) VALUES ($1, $2, $3, $4, $5, $6, $7)")
            .bind(Uuid::new_v4()).bind(etab).bind(equipe).bind(b.jour_semaine).bind(b.heure_debut).bind(b.heure_fin).bind(lieu)
            .execute(&mut *tx).await.map_err(ecriture)?;
        let dto = dto_equipe_tx(&mut tx, etab, e, true).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    pub async fn as_retirer_creneau_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        creneau: Uuid,
    ) -> Result<EquipeAsDto, EntDbError> {
        let q = self.as_qui(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (equipe,): (Uuid,) = sqlx::query_as("SELECT equipe_id FROM ent_as_creneau WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL FOR UPDATE")
            .bind(etab).bind(creneau).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        let e = equipe_tx(&mut tx, etab, equipe, false).await?;
        if !q.modifie(e.encadrant_agent_id) {
            return Err(EntDbError::Forbidden);
        }
        sqlx::query(
            "UPDATE ent_as_creneau SET retire_le = now() WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(creneau)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        let dto = dto_equipe_tx(&mut tx, etab, e, true).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    pub async fn as_membres_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        equipe: Uuid,
    ) -> Result<Vec<MembreAsDto>, EntDbError> {
        let q = self.as_qui(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = equipe_tx(&mut tx, etab, equipe, false).await?;
        if !q.lecture && !q.modifie(e.encadrant_agent_id) {
            return Err(EntDbError::Forbidden);
        }
        let l: Vec<(Uuid, Uuid)> = sqlx::query_as("SELECT id, eleve_id FROM ent_as_membre WHERE etablissement_id = $1 AND equipe_id = $2 AND retire_le IS NULL ORDER BY ajoute_le, id")
            .bind(etab).bind(equipe).fetch_all(&mut *tx).await.map_err(db)?;
        let noms =
            libelles_eleves_tx(&mut tx, etab, &l.iter().map(|x| x.1).collect::<Vec<_>>()).await?;
        Ok(l.into_iter()
            .map(|(id, eleve_id)| MembreAsDto {
                id,
                eleve_id,
                eleve_libelle: noms.get(&eleve_id).cloned().unwrap_or_default(),
            })
            .collect())
    }

    /// Seul un adhérent (adhésion en cours, même en attente d'autorisation) rejoint une équipe.
    pub async fn as_ajouter_membre_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        equipe: Uuid,
        b: &AjouterMembreAsBody,
    ) -> Result<MembreAsDto, EntDbError> {
        let q = self.as_qui(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = equipe_tx(&mut tx, etab, equipe, true).await?;
        if !q.modifie(e.encadrant_agent_id) {
            return Err(EntDbError::Forbidden);
        }
        let Some(adhesion) = adhesion_en_cours_tx(&mut tx, etab, b.eleve_id, e.saison).await?
        else {
            return Err(conflit(
                "Cet élève n'adhère pas à l'association sportive cette saison.",
            ));
        };
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_as_membre (id, etablissement_id, equipe_id, adhesion_id, eleve_id, ajoute_par) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(id).bind(etab).bind(equipe).bind(adhesion.0).bind(b.eleve_id).bind(actor)
            .execute(&mut *tx).await
            .map_err(|e| {
                if matches!(&e, sqlx::Error::Database(d) if d.is_unique_violation()) { conflit("Cet élève est déjà dans l'équipe.") } else { ecriture(e) }
            })?;
        journal_tx(
            &mut tx,
            etab,
            Some(b.eleve_id),
            "as_membre",
            "Ajout à une équipe sportive",
            json!({ "equipe_id": equipe }),
            actor,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(MembreAsDto {
            id,
            eleve_id: b.eleve_id,
            eleve_libelle: String::new(),
        })
    }

    pub async fn as_retirer_membre_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        membre: Uuid,
    ) -> Result<(), EntDbError> {
        let q = self.as_qui(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let (equipe, eleve): (Uuid, Uuid) = sqlx::query_as("SELECT equipe_id, eleve_id FROM ent_as_membre WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL FOR UPDATE")
            .bind(etab).bind(membre).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        let e = equipe_tx(&mut tx, etab, equipe, false).await?;
        if !q.modifie(e.encadrant_agent_id) {
            return Err(EntDbError::Forbidden);
        }
        sqlx::query(
            "UPDATE ent_as_membre SET retire_le = now() WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(membre)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        sqlx::query(
            "UPDATE ent_as_convocation c SET annulee_le = now() FROM ent_as_rencontre r
              WHERE c.etablissement_id = $1 AND c.eleve_id = $2 AND c.annulee_le IS NULL AND r.etablissement_id = c.etablissement_id
                AND r.id = c.rencontre_id AND r.equipe_id = $3 AND r.jour >= $4 AND r.etat = 'prevue'",
        )
        .bind(etab).bind(eleve).bind(equipe).bind(jour).execute(&mut *tx).await.map_err(ecriture)?;
        journal_tx(
            &mut tx,
            etab,
            Some(eleve),
            "as_membre_retire",
            "Retrait d'une équipe sportive",
            json!({ "equipe_id": equipe }),
            actor,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ---- Rencontres et convocations --------------------------------------------------------------------------------

    pub async fn as_creer_rencontre_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        equipe: Uuid,
        b: &CreerRencontreAsBody,
    ) -> Result<RencontreAsDto, EntDbError> {
        let q = self.as_qui(etab, actor, role).await?;
        if !GENRES.contains(&b.genre.as_str())
            || !CADRES.contains(&b.cadre.as_str())
            || b.niveau.as_deref().is_some_and(|n| !NIVEAUX.contains(&n))
            || b.heure_retour.is_some_and(|h| h <= b.heure_rdv)
        {
            return Err(invalide(
                "Rencontre invalide (genre, cadre, niveau ou heures).",
            ));
        }
        let libelle = texte(
            &b.libelle,
            100,
            "Libellé invalide (100 caractères au plus).",
        )?;
        let lieu = texte(&b.lieu, 100, "Lieu invalide (100 caractères au plus).")?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = equipe_tx(&mut tx, etab, equipe, false).await?;
        if !q.modifie(e.encadrant_agent_id) {
            return Err(EntDbError::Forbidden);
        }
        let aujourdhui = aujourdhui_tx(&mut tx, etab).await?;
        if b.jour < aujourdhui || saison_de(b.jour) != e.saison {
            return Err(invalide(
                "Le jour d'une rencontre est à venir, dans la saison de l'équipe.",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_as_rencontre (id, etablissement_id, equipe_id, genre, cadre, niveau, libelle, lieu, jour, heure_rdv, heure_retour, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
        )
        .bind(id).bind(etab).bind(equipe).bind(&b.genre).bind(&b.cadre).bind(&b.niveau).bind(libelle).bind(lieu)
        .bind(b.jour).bind(b.heure_rdv).bind(b.heure_retour).bind(actor)
        .execute(&mut *tx).await.map_err(ecriture)?;
        journal_tx(
            &mut tx,
            etab,
            None,
            "as_rencontre_creee",
            "Rencontre sportive créée",
            json!({ "rencontre_id": id }),
            actor,
        )
        .await?;
        let r = rencontre_tx(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(r.dto())
    }

    /// Les rencontres de la saison, les plus récentes d'abord.
    pub async fn as_rencontres_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<RencontreAsDto>, EntDbError> {
        let q = self.as_qui(etab, actor, role).await?;
        if !q.lecture && q.agent.is_none() {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let saison = saison_de(aujourdhui_tx(&mut tx, etab).await?);
        let l: Vec<LigneRencontre> = sqlx::query_as(&format!(
            "{SELECT_RENCONTRE} WHERE r.etablissement_id = $1 AND e.saison = $2 AND ($3 OR e.encadrant_agent_id = $4) ORDER BY r.jour DESC, r.heure_rdv, r.id"
        ))
        .bind(etab).bind(saison).bind(q.lecture).bind(q.agent).fetch_all(&mut *tx).await.map_err(db)?;
        Ok(l.into_iter().map(LigneRencontre::dto).collect())
    }

    pub async fn as_annuler_rencontre_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<RencontreAsDto, EntDbError> {
        let q = self.as_qui(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = rencontre_tx(&mut tx, etab, id).await?;
        if !q.modifie(r.encadrant_agent_id) {
            return Err(EntDbError::Forbidden);
        }
        if r.etat != "prevue" {
            return Err(conflit("Seule une rencontre prévue s'annule."));
        }
        sqlx::query(
            "UPDATE ent_as_rencontre SET etat = 'annulee' WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        let l: Vec<(Uuid,)> = sqlx::query_as("SELECT eleve_id FROM ent_as_convocation WHERE etablissement_id = $1 AND rencontre_id = $2 AND annulee_le IS NULL")
            .bind(etab).bind(id).fetch_all(&mut *tx).await.map_err(db)?;
        let corps = format!(
            "« {} » du {} est annulé(e).",
            r.libelle,
            r.jour.format("%d/%m/%Y")
        );
        for (eleve,) in l {
            prevenir_tx(
                &mut tx,
                etab,
                eleve,
                "association_sportive.rencontre_annulee",
                "Rendez-vous sportif annulé",
                &corps,
            )
            .await?;
        }
        journal_tx(
            &mut tx,
            etab,
            None,
            "as_rencontre_annulee",
            "Rencontre sportive annulée",
            json!({ "rencontre_id": id }),
            actor,
        )
        .await?;
        let r = rencontre_tx(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(r.dto())
    }

    /// Convoque des membres de l'équipe ; chaque refus est codé (sans motif de santé). Les autres sont prévenus.
    pub async fn as_convoquer_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &ConvoquerAsBody,
    ) -> Result<ResultatConvocationAsDto, EntDbError> {
        let q = self.as_qui(etab, actor, role).await?;
        if b.eleves.is_empty() || b.eleves.len() > 200 {
            return Err(invalide(
                "Liste d'élèves vide ou trop longue (200 au plus).",
            ));
        }
        if b.eleves.iter().any(|x| {
            x.role
                .as_deref()
                .is_some_and(|r| !matches!(r, "participant" | "officiel"))
        }) {
            return Err(invalide("Rôle de convocation inconnu."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = rencontre_tx(&mut tx, etab, id).await?;
        if !q.modifie(r.encadrant_agent_id) {
            return Err(EntDbError::Forbidden);
        }
        let aujourdhui = aujourdhui_tx(&mut tx, etab).await?;
        if r.etat != "prevue" || r.jour < aujourdhui {
            return Err(conflit(
                "On ne convoque que pour une rencontre prévue et à venir.",
            ));
        }
        let ids: Vec<Uuid> = b.eleves.iter().map(|x| x.eleve_id).collect();
        let aptitudes = aptitudes_tx(&mut tx, etab, &ids, r.jour).await?;
        let noms = libelles_eleves_tx(&mut tx, etab, &ids).await?;
        let saison = equipe_tx(&mut tx, etab, r.equipe_id, false).await?.saison;
        let mut convoques = 0;
        let mut refus = Vec::new();
        for x in &b.eleves {
            let role_conv = x.role.as_deref().unwrap_or("participant");
            let membre: Option<(String, i16)> = sqlx::query_as(
                "SELECT a.etat, a.saison FROM ent_as_membre m JOIN ent_as_adhesion a ON a.etablissement_id = m.etablissement_id AND a.id = m.adhesion_id
                  WHERE m.etablissement_id = $1 AND m.equipe_id = $2 AND m.eleve_id = $3 AND m.retire_le IS NULL",
            )
            .bind(etab).bind(r.equipe_id).bind(x.eleve_id).fetch_optional(&mut *tx).await.map_err(db)?;
            let code = match membre {
                None => Some("non_membre"),
                Some((etat, s)) if etat != "valide" || s != saison => Some("adhesion_non_valide"),
                Some(_)
                    if role_conv == "participant"
                        && aptitudes.get(&x.eleve_id) == Some(&"non_apte") =>
                {
                    Some("non_apte")
                }
                Some(_) => None,
            };
            let code = match code {
                Some(c) => Some(c),
                None => {
                    let n = sqlx::query(
                        "INSERT INTO ent_as_convocation (id, etablissement_id, rencontre_id, eleve_id, role) VALUES ($1, $2, $3, $4, $5)
                         ON CONFLICT (etablissement_id, rencontre_id, eleve_id) DO UPDATE
                            SET role = EXCLUDED.role, annulee_le = NULL, reponse = NULL, reponse_le = NULL, reponse_par = NULL
                          WHERE ent_as_convocation.annulee_le IS NOT NULL",
                    )
                    .bind(Uuid::new_v4()).bind(etab).bind(id).bind(x.eleve_id).bind(role_conv)
                    .execute(&mut *tx).await.map_err(ecriture)?.rows_affected();
                    (n == 0).then_some("deja_convoque")
                }
            };
            match code {
                Some(c) => refus.push(RefusConvocationAsDto {
                    eleve_id: x.eleve_id,
                    eleve_libelle: noms.get(&x.eleve_id).cloned().unwrap_or_default(),
                    code: c.to_string(),
                }),
                None => {
                    convoques += 1;
                    let corps = format!(
                        "Convocation : « {} » le {}, rendez-vous à {} ({}). Merci de répondre.",
                        r.libelle,
                        r.jour.format("%d/%m/%Y"),
                        r.heure_rdv.format("%H:%M"),
                        r.lieu
                    );
                    prevenir_tx(
                        &mut tx,
                        etab,
                        x.eleve_id,
                        "association_sportive.convocation",
                        "Convocation de l'association sportive",
                        &corps,
                    )
                    .await?;
                }
            }
        }
        journal_tx(
            &mut tx,
            etab,
            None,
            "as_convocations",
            "Convocations sportives",
            json!({ "rencontre_id": id, "convoques": convoques }),
            actor,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(ResultatConvocationAsDto { convoques, refus })
    }

    pub async fn as_convocations_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        rencontre: Uuid,
    ) -> Result<Vec<ConvocationAsDto>, EntDbError> {
        let q = self.as_qui(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = rencontre_tx(&mut tx, etab, rencontre).await?;
        let encadre = q.modifie(r.encadrant_agent_id);
        if !q.lecture && !encadre {
            return Err(EntDbError::Forbidden);
        }
        let l: Vec<(Uuid, Uuid, String, Option<String>, Option<String>, Option<String>, Option<i16>)> = sqlx::query_as(
            "SELECT id, eleve_id, role, reponse, presence, performance, rang FROM ent_as_convocation
              WHERE etablissement_id = $1 AND rencontre_id = $2 AND annulee_le IS NULL ORDER BY cree_le, id",
        )
        .bind(etab).bind(rencontre).fetch_all(&mut *tx).await.map_err(db)?;
        let ids: Vec<Uuid> = l.iter().map(|x| x.1).collect();
        let noms = libelles_eleves_tx(&mut tx, etab, &ids).await?;
        // L'aptitude n'est lue et montrée qu'à l'encadrement.
        let aptitudes = if encadre {
            aptitudes_tx(&mut tx, etab, &ids, r.jour).await?
        } else {
            HashMap::new()
        };
        Ok(l.into_iter()
            .map(
                |(id, eleve_id, role, reponse, presence, performance, rang)| ConvocationAsDto {
                    id,
                    eleve_id,
                    eleve_libelle: noms.get(&eleve_id).cloned().unwrap_or_default(),
                    role,
                    reponse,
                    presence,
                    performance,
                    rang,
                    aptitude: aptitudes.get(&eleve_id).map(|a| a.to_string()),
                },
            )
            .collect())
    }

    /// Retire une convocation à venir et prévient la famille.
    pub async fn as_annuler_convocation_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        let q = self.as_qui(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (rencontre, eleve): (Uuid, Uuid) = sqlx::query_as("SELECT rencontre_id, eleve_id FROM ent_as_convocation WHERE etablissement_id = $1 AND id = $2 AND annulee_le IS NULL")
            .bind(etab).bind(id).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        let r = rencontre_tx(&mut tx, etab, rencontre).await?;
        if !q.modifie(r.encadrant_agent_id) {
            return Err(EntDbError::Forbidden);
        }
        if r.etat != "prevue" || r.jour < aujourdhui_tx(&mut tx, etab).await? {
            return Err(conflit("Cette convocation n'est plus à venir."));
        }
        sqlx::query("UPDATE ent_as_convocation SET annulee_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).execute(&mut *tx).await.map_err(ecriture)?;
        let corps = format!(
            "La convocation pour « {} » du {} est retirée.",
            r.libelle,
            r.jour.format("%d/%m/%Y")
        );
        prevenir_tx(
            &mut tx,
            etab,
            eleve,
            "association_sportive.convocation_retiree",
            "Convocation retirée",
            &corps,
        )
        .await?;
        journal_tx(
            &mut tx,
            etab,
            Some(eleve),
            "as_convocation_retiree",
            "Convocation retirée",
            json!({ "rencontre_id": rencontre }),
            actor,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Présence et résultat individuels, le jour venu. Les convoqués non cités ne changent pas.
    pub async fn as_presences_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &PresencesAsBody,
    ) -> Result<Vec<ConvocationAsDto>, EntDbError> {
        let q = self.as_qui(etab, actor, role).await?;
        {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let r = rencontre_tx(&mut tx, etab, id).await?;
            if !q.modifie(r.encadrant_agent_id) {
                return Err(EntDbError::Forbidden);
            }
            if r.etat == "annulee" || r.jour > aujourdhui_tx(&mut tx, etab).await? {
                return Err(conflit(
                    "La présence se saisit le jour venu, pour une rencontre maintenue.",
                ));
            }
            for p in &b.presences {
                if !matches!(p.presence.as_str(), "present" | "absent" | "excuse")
                    || p.rang.is_some_and(|x| !(1..=999).contains(&x))
                {
                    return Err(invalide("Présence ou rang invalide."));
                }
                let performance = texte_facultatif(
                    p.performance.as_deref(),
                    80,
                    "Résultat invalide (80 caractères au plus).",
                )?;
                let n = sqlx::query(
                    "UPDATE ent_as_convocation SET presence = $4, performance = $5, rang = $6, saisie_par = $7
                      WHERE etablissement_id = $1 AND rencontre_id = $2 AND eleve_id = $3 AND annulee_le IS NULL",
                )
                .bind(etab).bind(id).bind(p.eleve_id).bind(&p.presence).bind(performance).bind(p.rang).bind(actor)
                .execute(&mut *tx).await.map_err(ecriture)?.rows_affected();
                if n != 1 {
                    return Err(invalide("Un élève cité n'est pas convoqué."));
                }
            }
            journal_tx(
                &mut tx,
                etab,
                None,
                "as_presences",
                "Présences sportives",
                json!({ "rencontre_id": id }),
                actor,
            )
            .await?;
            tx.commit().await.map_err(db)?;
        }
        self.as_convocations_for_actor(etab, actor, role, id).await
    }

    /// Résultat de l'équipe ; la rencontre devient `terminee` (corrigeable).
    pub async fn as_resultat_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &ResultatRencontreAsBody,
    ) -> Result<RencontreAsDto, EntDbError> {
        let q = self.as_qui(etab, actor, role).await?;
        if b.classement.is_some_and(|c| !(1..=999).contains(&c)) {
            return Err(invalide("Classement invalide."));
        }
        let resultat = texte_facultatif(
            b.resultat.as_deref(),
            200,
            "Résultat invalide (200 caractères au plus).",
        )?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = rencontre_tx(&mut tx, etab, id).await?;
        if !q.modifie(r.encadrant_agent_id) {
            return Err(EntDbError::Forbidden);
        }
        if r.etat == "annulee" || r.jour > aujourdhui_tx(&mut tx, etab).await? {
            return Err(conflit(
                "Le résultat se saisit le jour venu, pour une rencontre maintenue.",
            ));
        }
        sqlx::query("UPDATE ent_as_rencontre SET resultat = $3, classement = $4, etat = 'terminee' WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).bind(resultat).bind(b.classement).execute(&mut *tx).await.map_err(ecriture)?;
        journal_tx(
            &mut tx,
            etab,
            None,
            "as_resultat",
            "Résultat sportif",
            json!({ "rencontre_id": id }),
            actor,
        )
        .await?;
        let r = rencontre_tx(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(r.dto())
    }

    // ---- Famille et élève -----------------------------------------------------------------------------------------

    /// Adhésions et convocations des élèves du compte (titulaire ou élève lui-même).
    pub async fn as_mes_for_actor(&self, etab: Uuid, actor: Uuid) -> Result<MesAsDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let saison = saison_de(jour);
        let cotisation_centimes = cotisation_tx(&mut tx, etab, saison).await?;
        let miens = mes_eleves_tx(&mut tx, etab, actor).await?;
        let noms = libelles_eleves_tx(
            &mut tx,
            etab,
            &miens.iter().map(|x| x.0).collect::<Vec<_>>(),
        )
        .await?;
        let mut eleves = Vec::new();
        for (eleve, soi) in miens {
            let majeur = est_majeur(naissance_tx(&mut tx, etab, eleve).await?, jour);
            let adhesion = adhesion_en_cours_tx(&mut tx, etab, eleve, saison).await?;
            type L = (
                Uuid,
                String,
                String,
                String,
                String,
                NaiveDate,
                NaiveTime,
                Option<NaiveTime>,
                String,
                String,
                Option<String>,
                Option<String>,
                Option<String>,
                Option<i16>,
            );
            let l: Vec<L> = sqlx::query_as(
                "SELECT c.id, r.libelle, e.libelle, r.genre, r.lieu, r.jour, r.heure_rdv, r.heure_retour, r.etat, c.role, c.reponse, c.presence, c.performance, c.rang
                   FROM ent_as_convocation c
                   JOIN ent_as_rencontre r ON r.etablissement_id = c.etablissement_id AND r.id = c.rencontre_id
                   JOIN ent_as_equipe e ON e.etablissement_id = r.etablissement_id AND e.id = r.equipe_id
                  WHERE c.etablissement_id = $1 AND c.eleve_id = $2 AND c.annulee_le IS NULL AND e.saison = $3
                  ORDER BY r.jour DESC, r.heure_rdv, c.id",
            )
            .bind(etab).bind(eleve).bind(saison).fetch_all(&mut *tx).await.map_err(db)?;
            let resultats: Vec<(Uuid, Option<String>, Option<i16>)> = sqlx::query_as(
                "SELECT c.id, r.resultat, r.classement FROM ent_as_convocation c
                   JOIN ent_as_rencontre r ON r.etablissement_id = c.etablissement_id AND r.id = c.rencontre_id
                  WHERE c.etablissement_id = $1 AND c.eleve_id = $2",
            )
            .bind(etab).bind(eleve).fetch_all(&mut *tx).await.map_err(db)?;
            let resultats: HashMap<Uuid, (Option<String>, Option<i16>)> =
                resultats.into_iter().map(|(i, r, c)| (i, (r, c))).collect();
            let convocations = l
                .into_iter()
                .map(
                    |(
                        id,
                        libelle,
                        equipe_libelle,
                        genre,
                        lieu,
                        j,
                        heure_rdv,
                        heure_retour,
                        etat,
                        role,
                        reponse,
                        presence,
                        performance,
                        rang,
                    )| {
                        let (resultat, classement) =
                            resultats.get(&id).cloned().unwrap_or_default();
                        let repondable = etat == "prevue" && j >= jour;
                        MaConvocationAsDto {
                            id,
                            libelle,
                            equipe_libelle,
                            genre,
                            lieu,
                            jour: j,
                            heure_rdv,
                            heure_retour,
                            etat,
                            role,
                            reponse,
                            presence,
                            performance,
                            rang,
                            resultat,
                            classement,
                            repondable,
                        }
                    },
                )
                .collect();
            let libelle = noms.get(&eleve).cloned().unwrap_or_default();
            let deja_autorise = match adhesion.as_ref() {
                Some(a) if !soi => {
                    let accords = accords_tx(&mut tx, etab, a.0).await?;
                    let titulaires = titulaires_tx(&mut tx, etab, eleve).await?;
                    let actifs: Vec<Uuid> = titulaires.iter().map(|t| t.0).collect();
                    // Règle assouplie ou autre titulaire suspendu depuis : l'accord suffit, il peut être confirmé.
                    let deux = deux_titulaires_tx(&mut tx, etab).await?;
                    !accord_suffisant(deux, &actifs, &accords)
                        && titulaires
                            .iter()
                            .any(|t| t.1 == Some(actor) && accords.contains(&t.0))
                }
                _ => false,
            };
            eleves.push(MonEleveAsDto {
                eleve_id: eleve,
                eleve_libelle: libelle.clone(),
                adhesion: adhesion.map(|a| dto_adhesion(a, libelle)),
                // Le majeur décide lui-même ; pour le mineur, seul un titulaire.
                peut_autoriser: soi == majeur,
                deja_autorise,
                convocations,
            });
        }
        eleves.sort_by(|a, b| {
            a.eleve_libelle
                .cmp(&b.eleve_libelle)
                .then(a.eleve_id.cmp(&b.eleve_id))
        });
        Ok(MesAsDto {
            saison,
            cotisation_centimes,
            eleves,
        })
    }

    /// Le titulaire (ou l'élève majeur) autorise et adhère ; l'élève mineur dépose une demande à autoriser.
    pub async fn as_mon_adhesion_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        b: &MonAdhesionAsBody,
    ) -> Result<AdhesionAsDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let soi = exiger_le_mien_tx(&mut tx, etab, actor, b.eleve_id).await?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let majeur = est_majeur(naissance_tx(&mut tx, etab, b.eleve_id).await?, jour);
        if !soi && majeur {
            return Err(conflit(
                "L'élève est majeur : il décide lui-même de son adhésion.",
            ));
        }
        let saison = saison_de(jour);
        let existante = adhesion_en_cours_tx(&mut tx, etab, b.eleve_id, saison).await?;
        let attente = existante
            .as_ref()
            .is_some_and(|a| a.3 == "attente_autorisation");
        // Le majeur, ou un titulaire pour le mineur ; l'élève mineur ne fait que demander.
        let peut = soi == majeur;
        if existante.is_some() && !(attente && peut) {
            return Err(conflit("Une adhésion existe déjà pour cette saison."));
        }
        let id = match existante {
            Some(a) => a.0,
            None => creer_adhesion_tx(&mut tx, etab, b.eleve_id, saison, None, actor).await?,
        };
        let mut valide = false;
        if peut && soi {
            valider_adhesion_tx(&mut tx, etab, id, jour, "majeur", actor).await?;
            valide = true;
        } else if peut {
            let titulaires = titulaires_tx(&mut tx, etab, b.eleve_id).await?;
            let deja = accords_tx(&mut tx, etab, id).await?;
            let mut nouveau = false;
            for (personne, _) in titulaires.iter().filter(|t| t.1 == Some(actor)) {
                if !deja.contains(personne) {
                    sqlx::query(
                        "INSERT INTO ent_as_autorisation (etablissement_id, adhesion_id, personne_id, autorisee_le, autorisee_par)
                         VALUES ($1, $2, $3, $4, $5)",
                    )
                    .bind(etab).bind(id).bind(personne).bind(jour).bind(actor)
                    .execute(&mut *tx).await.map_err(ecriture)?;
                    nouveau = true;
                }
            }
            let actifs: Vec<Uuid> = titulaires.iter().map(|t| t.0).collect();
            let accords = accords_tx(&mut tx, etab, id).await?;
            if accord_suffisant(deux_titulaires_tx(&mut tx, etab).await?, &actifs, &accords) {
                valider_adhesion_tx(&mut tx, etab, id, jour, "famille", actor).await?;
                valide = true;
            } else if !nouveau {
                return Err(conflit(
                    "Votre autorisation est déjà enregistrée ; celle de l'autre titulaire est attendue.",
                ));
            }
        }
        if !valide {
            prevenir_familles_tx(
                &mut tx,
                etab,
                &[b.eleve_id],
                id,
                "association_sportive.autorisation",
                "Autorisation demandée",
                "Une adhésion à l'association sportive attend votre autorisation.",
            )
            .await?;
        }
        journal_tx(
            &mut tx,
            etab,
            Some(b.eleve_id),
            "as_adhesion",
            "Adhésion à l'association sportive",
            json!({ "adhesion_id": id }),
            actor,
        )
        .await?;
        let l = adhesion_tx(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto_adhesion(l, String::new()))
    }

    pub async fn as_mon_retrait_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        b: &MonAdhesionAsBody,
    ) -> Result<AdhesionAsDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let soi = exiger_le_mien_tx(&mut tx, etab, actor, b.eleve_id).await?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let majeur = est_majeur(naissance_tx(&mut tx, etab, b.eleve_id).await?, jour);
        if soi != majeur {
            return Err(conflit(
                "Le retrait revient au titulaire de l'autorité parentale, ou à l'élève majeur.",
            ));
        }
        let a = adhesion_en_cours_tx(&mut tx, etab, b.eleve_id, saison_de(jour))
            .await?
            .ok_or_else(introuvable)?;
        retirer_adhesion_tx(&mut tx, etab, a.0, b.eleve_id, jour).await?;
        journal_tx(
            &mut tx,
            etab,
            Some(b.eleve_id),
            "as_retrait",
            "Adhésion retirée",
            json!({ "adhesion_id": a.0 }),
            actor,
        )
        .await?;
        let l = adhesion_tx(&mut tx, etab, a.0).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto_adhesion(l, String::new()))
    }

    /// Réponse à une convocation (titulaire ou élève), tant que la rencontre est à venir.
    pub async fn as_repondre_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        id: Uuid,
        b: &ReponseConvocationAsBody,
    ) -> Result<(), EntDbError> {
        if !matches!(b.reponse.as_str(), "confirme" | "indisponible") {
            return Err(invalide("Réponse inconnue."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, jour_r, etat): (Uuid, NaiveDate, String) = sqlx::query_as(
            "SELECT c.eleve_id, r.jour, r.etat FROM ent_as_convocation c
               JOIN ent_as_rencontre r ON r.etablissement_id = c.etablissement_id AND r.id = c.rencontre_id
              WHERE c.etablissement_id = $1 AND c.id = $2 AND c.annulee_le IS NULL FOR UPDATE OF c",
        )
        .bind(etab).bind(id).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        exiger_le_mien_tx(&mut tx, etab, actor, eleve).await?;
        if etat != "prevue" || jour_r < aujourdhui_tx(&mut tx, etab).await? {
            return Err(conflit("La réponse n'est plus possible."));
        }
        sqlx::query("UPDATE ent_as_convocation SET reponse = $3, reponse_le = now(), reponse_par = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).bind(&b.reponse).bind(actor).execute(&mut *tx).await.map_err(ecriture)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn accord_des_titulaires() {
        let (a, b) = (uuid::Uuid::from_u128(1), uuid::Uuid::from_u128(2));
        assert!(super::accord_suffisant(false, &[a, b], &[b]));
        assert!(!super::accord_suffisant(true, &[a, b], &[b]));
        assert!(super::accord_suffisant(true, &[a, b], &[a, b]));
        // Le titulaire suspendu n'est plus actif : son accord ne compte pas, il n'est pas attendu.
        assert!(!super::accord_suffisant(false, &[a], &[b]));
        assert!(super::accord_suffisant(true, &[a], &[a]));
        assert!(!super::accord_suffisant(true, &[], &[]));
    }

    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn saison_change_au_premier_aout() {
        assert_eq!(saison_de(d("2026-07-31")), 2025);
        assert_eq!(saison_de(d("2026-08-01")), 2026);
        assert_eq!(saison_de(d("2027-01-15")), 2026);
    }

    #[test]
    fn majorite_a_dix_huit_ans_revolus() {
        assert!(!est_majeur(Some(d("2009-03-10")), d("2027-03-09")));
        assert!(est_majeur(Some(d("2009-03-10")), d("2027-03-10")));
        assert!(!est_majeur(None, d("2027-03-10")));
    }

    #[test]
    fn aptitude_sans_motif() {
        assert_eq!(aptitude_de(&[]), "apte");
        assert_eq!(aptitude_de(&["partielle".to_string()]), "adaptee");
        assert_eq!(
            aptitude_de(&["partielle".to_string(), "totale".to_string()]),
            "non_apte"
        );
    }
}
