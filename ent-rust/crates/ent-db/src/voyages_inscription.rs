//! Socle 42, lot V14a (migration 738) : inscription des familles à une sortie à places limitées (conception §9.1, VOY-141, VOY-144,
//! CV-19, CV-20).
//!
//! - **Ouvrir** (organisateur) : sortie **facultative**, `ouverte`, avec un nombre de **places** ; critère de classement `date` ou
//!   `pedagogique` (libellé déclaré obligatoire).
//! - **Candidater** (famille : titulaire ayant l'autorité parentale, ou élève majeur avec son compte) : un élève, une candidature,
//!   tant que l'inscription est ouverte et non fermée ; se retire avant l'attribution.
//! - **Fermer** les candidatures, puis **attribuer** les places : par date, par classement pédagogique, ou par **tirage au sort** —
//!   proposé, **rejouable** (la graine et l'ordre sont conservés), jamais fait par l'IA. Les retenus deviennent participants
//!   `inscrit`, les autres `liste_attente` avec un rang. Les places déjà occupées sont comptées.
//! - **Promouvoir** le suivant quand une place se libère (CV-19). Le délai de réponse de la famille et la proposition automatique
//!   relèvent du socle 19 (non fait ici).
//! - Rien n'est envoyé aux familles (R-SV3) ; les traces portent des nombres, jamais un nom.

use std::collections::HashSet;

use chrono::{DateTime, Utc};
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::ref_commun::{conflit, db, invalide, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::voyages_repo::{charger_avec_acces, fait_participant_a, interdit, journaliser, tx, Acces, Fait, SortieLigne};

/// États qui occupent une place.
const ETATS_SANS_PLACE: [&str; 5] = ["propose", "liste_attente", "desiste", "retire", "exclu_disciplinaire"];

#[derive(Debug, Clone, Deserialize)]
pub struct OuvertureSaisie {
    /// `date` ou `pedagogique`.
    pub critere: String,
    /// Critère pédagogique déclaré (obligatoire pour `pedagogique`).
    #[serde(default)]
    pub critere_libelle: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CandidatureSaisie {
    pub eleve_id: Uuid,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ClassementSaisie {
    /// Élèves candidats, du premier au dernier.
    pub ordre: Vec<Uuid>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TirageSaisie {
    /// Graine (générée par le serveur si absente).
    #[serde(default)]
    pub graine: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AttributionSaisie {
    /// `date`, `pedagogique` ou `tirage`.
    pub mode: String,
    /// Obligatoire pour `tirage` : le tirage retenu.
    #[serde(default)]
    pub tirage_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TirageVue {
    pub id: Uuid,
    pub graine: String,
    pub nb_candidats: i32,
    /// Élèves candidats dans l'ordre du tirage (identifiants).
    pub ordre: Vec<Uuid>,
    pub fait_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct InscriptionVue {
    pub critere: String,
    pub critere_libelle: Option<String>,
    pub ferme: bool,
    pub attribuee: bool,
    pub attribuee_mode: Option<String>,
    pub places: i32,
    pub occupees: i64,
    pub candidats: i64,
    pub en_liste_attente: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResultatAttribution {
    pub retenus: i64,
    pub en_liste_attente: i64,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct OuverteFamille {
    pub sortie_id: Uuid,
    pub titre: String,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub destination_libelle: Option<String>,
    pub critere: String,
    pub critere_libelle: Option<String>,
    pub ferme: bool,
}

#[derive(Debug, FromRow)]
struct InscriptionLigne {
    critere: String,
    critere_libelle: Option<String>,
    ferme_le: Option<DateTime<Utc>>,
    attribuee_le: Option<DateTime<Utc>>,
    attribuee_mode: Option<String>,
}

#[derive(Debug, FromRow)]
struct CandidatLigne {
    id: Uuid,
    eleve_id: Uuid,
    candidate_le: DateTime<Utc>,
    rang_pedagogique: Option<i32>,
}

fn organise(acces: &Acces) -> bool {
    acces.gere(Action::VoyagesParticipants)
}

/// Ordre d'un tirage : tri par l'empreinte SHA-256 de « graine | identifiant de candidature » — déterministe, rejouable.
fn ordre_du_tirage(graine: &str, candidats: &[(Uuid, Uuid)]) -> Vec<Uuid> {
    let mut v: Vec<(String, Uuid)> = candidats
        .iter()
        .map(|(cand, eleve)| (format!("{:x}", Sha256::digest(format!("{graine}|{cand}").as_bytes())), *eleve))
        .collect();
    v.sort();
    v.into_iter().map(|(_, e)| e).collect()
}

async fn inscription_de(conn: &mut PgConnection, a: &Acteur<'_>, sortie: Uuid, verrou: bool) -> Result<Option<InscriptionLigne>, EntDbError> {
    let sql = format!(
        "SELECT critere, critere_libelle, ferme_le, attribuee_le, attribuee_mode FROM ent_sortie_inscription
          WHERE etablissement_id = $1 AND sortie_id = $2{}",
        if verrou { " FOR UPDATE" } else { "" }
    );
    sqlx::query_as(&sql).bind(a.etablissement_id).bind(sortie).fetch_optional(conn).await.map_err(db)
}

async fn occupees(conn: &mut PgConnection, a: &Acteur<'_>, sortie: Uuid) -> Result<i64, EntDbError> {
    sqlx::query_scalar(
        "SELECT count(*) FROM ent_sortie_participant WHERE etablissement_id = $1 AND sortie_id = $2 AND NOT (etat = ANY($3))",
    )
    .bind(a.etablissement_id)
    .bind(sortie)
    .bind(ETATS_SANS_PLACE.iter().map(|x| x.to_string()).collect::<Vec<_>>())
    .fetch_one(conn)
    .await
    .map_err(db)
}

/// La famille de l'élève : un titulaire de l'autorité parentale (lien actif), ou l'élève lui-même (compte).
async fn famille_de(conn: &mut PgConnection, a: &Acteur<'_>, eleve: Uuid) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_eleve_lien l
                         WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND l.user_id = $3 AND l.autorite_parentale
                           AND l.suspendu_le IS NULL
                           AND (l.date_debut IS NULL OR l.date_debut <= ent_aujourdhui_etab($1))
                           AND (l.date_fin IS NULL OR l.date_fin >= ent_aujourdhui_etab($1)))
             OR EXISTS (SELECT 1 FROM ent_eleve_compte c WHERE c.etablissement_id = $1 AND c.eleve_id = $2 AND c.user_id = $3)",
    )
    .bind(a.etablissement_id)
    .bind(eleve)
    .bind(a.user_id)
    .fetch_one(conn)
    .await
    .map_err(db)
}

async fn vue(conn: &mut PgConnection, a: &Acteur<'_>, s: &SortieLigne, i: &InscriptionLigne) -> Result<InscriptionVue, EntDbError> {
    let candidats: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_sortie_candidature WHERE etablissement_id = $1 AND sortie_id = $2 AND statut <> 'retiree'",
    )
    .bind(a.etablissement_id)
    .bind(s.id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let attente: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_sortie_participant WHERE etablissement_id = $1 AND sortie_id = $2 AND etat = 'liste_attente'",
    )
    .bind(a.etablissement_id)
    .bind(s.id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    Ok(InscriptionVue {
        critere: i.critere.clone(),
        critere_libelle: i.critere_libelle.clone(),
        ferme: i.ferme_le.is_some(),
        attribuee: i.attribuee_le.is_some(),
        attribuee_mode: i.attribuee_mode.clone(),
        places: s.places.unwrap_or(0),
        occupees: occupees(conn, a, s.id).await?,
        candidats,
        en_liste_attente: attente,
    })
}

impl PgEnt {
    /// VOY-141 : ouvrir l'inscription aux familles.
    pub async fn voyage_inscription_ouvrir(&self, a: &Acteur<'_>, id: Uuid, saisie: OuvertureSaisie) -> Result<InscriptionVue, EntDbError> {
        let libelle = saisie.critere_libelle.as_deref().map(str::trim).filter(|l| !l.is_empty()).map(|l| l.chars().take(500).collect::<String>());
        if !matches!(saisie.critere.as_str(), "date" | "pedagogique") || (saisie.critere == "pedagogique" && libelle.is_none()) {
            return Err(invalide());
        }
        let mut t = tx(self, a).await?;
        crate::voyages_argent_repo::verrou_sortie(&mut t, id).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !organise(&acces) {
            return Err(interdit());
        }
        if s.nature != "facultative" || s.etat != "ouverte" || s.places.is_none() {
            return Err(conflit());
        }
        if inscription_de(&mut t, a, id, false).await?.is_some() {
            return Err(conflit());
        }
        sqlx::query(
            "INSERT INTO ent_sortie_inscription (id, etablissement_id, sortie_id, critere, critere_libelle, ouverte_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(id)
        .bind(&saisie.critere)
        .bind(&libelle)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        journaliser(&mut t, a, id, Fait { apres: Some(saisie.critere.clone()), ..Fait::simple("inscription_ouverte") }).await?;
        let i = inscription_de(&mut t, a, id, false).await?.ok_or_else(conflit)?;
        let v = vue(&mut t, a, &s, &i).await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    /// L'état de l'inscription (organisateur).
    pub async fn voyage_inscription(&self, a: &Acteur<'_>, id: Uuid) -> Result<InscriptionVue, EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        if !organise(&acces) {
            return Err(interdit());
        }
        let i = inscription_de(&mut t, a, id, false).await?.ok_or_else(conflit)?;
        let v = vue(&mut t, a, &s, &i).await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Les sorties ouvertes à l'inscription pour la famille (les enfants dont l'appelant est titulaire ou l'élève lui-même).
    pub async fn voyages_inscriptions_ouvertes(&self, a: &Acteur<'_>) -> Result<Vec<OuverteFamille>, EntDbError> {
        let mut t = tx(self, a).await?;
        let l = sqlx::query_as(
            "SELECT DISTINCT s.id AS sortie_id, s.titre, s.debut, s.fin, s.destination_libelle, i.critere, i.critere_libelle,
                    (i.ferme_le IS NOT NULL) AS ferme
               FROM ent_sortie_inscription i
               JOIN ent_sortie s ON s.etablissement_id = i.etablissement_id AND s.id = i.sortie_id
              WHERE i.etablissement_id = $1 AND s.etat = 'ouverte' AND i.attribuee_le IS NULL
                AND (EXISTS (SELECT 1 FROM ent_eleve_lien l
                              WHERE l.etablissement_id = $1 AND l.user_id = $2 AND l.autorite_parentale AND l.suspendu_le IS NULL
                                AND (l.date_debut IS NULL OR l.date_debut <= ent_aujourdhui_etab($1))
                                AND (l.date_fin IS NULL OR l.date_fin >= ent_aujourdhui_etab($1)))
                  OR EXISTS (SELECT 1 FROM ent_eleve_compte c WHERE c.etablissement_id = $1 AND c.user_id = $2))
              ORDER BY s.debut",
        )
        .bind(a.etablissement_id)
        .bind(a.user_id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(l)
    }

    /// Candidater pour un élève (famille).
    pub async fn voyage_candidater(&self, a: &Acteur<'_>, id: Uuid, saisie: CandidatureSaisie) -> Result<(), EntDbError> {
        let mut t = tx(self, a).await?;
        crate::voyages_argent_repo::verrou_sortie(&mut t, id).await?;
        // La sortie se charge par son identifiant : la famille n'a pas de droit de lecture général sur la sortie.
        let s: SortieLigne = sqlx::query_as("SELECT * FROM ent_sortie WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(a.etablissement_id)
            .bind(id)
            .fetch_optional(&mut *t)
            .await
            .map_err(db)?
            .ok_or_else(crate::ref_commun::introuvable)?;
        if !famille_de(&mut t, a, saisie.eleve_id).await? {
            return Err(crate::ref_commun::introuvable());
        }
        let i = inscription_de(&mut t, a, id, false).await?.ok_or_else(conflit)?;
        if s.etat != "ouverte" || i.ferme_le.is_some() || i.attribuee_le.is_some() {
            return Err(conflit());
        }
        let valide: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve e WHERE e.etablissement_id = $1 AND e.id = $2 AND e.status = 'actif'
                              AND EXISTS (SELECT 1 FROM ent_affectation af WHERE af.etablissement_id = e.etablissement_id AND af.eleve_id = e.id
                                           AND af.classe_id IS NOT NULL AND af.date_debut <= ($3::timestamptz AT TIME ZONE 'Europe/Paris')::date
                                           AND (af.date_fin IS NULL OR af.date_fin >= ($3::timestamptz AT TIME ZONE 'Europe/Paris')::date)))",
        )
        .bind(a.etablissement_id)
        .bind(saisie.eleve_id)
        .bind(s.debut)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        let deja_participant: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_sortie_participant WHERE etablissement_id = $1 AND sortie_id = $2 AND eleve_id = $3
                              AND etat NOT IN ('desiste', 'retire'))",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(saisie.eleve_id)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        if !valide || deja_participant {
            return Err(conflit());
        }
        let existante: Option<String> = sqlx::query_scalar(
            "SELECT statut FROM ent_sortie_candidature WHERE etablissement_id = $1 AND sortie_id = $2 AND eleve_id = $3 FOR UPDATE",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(saisie.eleve_id)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?;
        match existante.as_deref() {
            None => {
                sqlx::query(
                    "INSERT INTO ent_sortie_candidature (id, etablissement_id, sortie_id, eleve_id, candidate_par_user_id) VALUES ($1,$2,$3,$4,$5)",
                )
                .bind(Uuid::new_v4())
                .bind(a.etablissement_id)
                .bind(id)
                .bind(saisie.eleve_id)
                .bind(a.user_id)
                .execute(&mut *t)
                .await
                .map_err(db)?;
            }
            Some("retiree") => {
                sqlx::query(
                    "UPDATE ent_sortie_candidature SET statut = 'en_attente', candidate_le = now(), candidate_par_user_id = $4, rang_pedagogique = NULL
                      WHERE etablissement_id = $1 AND sortie_id = $2 AND eleve_id = $3",
                )
                .bind(a.etablissement_id)
                .bind(id)
                .bind(saisie.eleve_id)
                .bind(a.user_id)
                .execute(&mut *t)
                .await
                .map_err(db)?;
            }
            Some(_) => return Err(conflit()),
        }
        journaliser(&mut t, a, id, Fait::simple("inscription_candidature")).await?;
        t.commit().await.map_err(db)?;
        Ok(())
    }

    /// Retirer une candidature (la famille, ou l'organisateur), avant l'attribution.
    pub async fn voyage_candidature_retirer(&self, a: &Acteur<'_>, id: Uuid, eleve: Uuid) -> Result<(), EntDbError> {
        let mut t = tx(self, a).await?;
        crate::voyages_argent_repo::verrou_sortie(&mut t, id).await?;
        // L'organisateur, ou la famille de l'élève (qui n'a pas de droit de lecture général sur la sortie).
        let acces = charger_avec_acces(self, &mut t, a, id, true).await.ok().map(|x| x.1);
        let permis = acces.as_ref().is_some_and(organise) || famille_de(&mut t, a, eleve).await?;
        if !permis {
            return Err(crate::ref_commun::introuvable());
        }
        let i = inscription_de(&mut t, a, id, false).await?.ok_or_else(conflit)?;
        if i.attribuee_le.is_some() {
            return Err(conflit());
        }
        let n = sqlx::query(
            "UPDATE ent_sortie_candidature SET statut = 'retiree'
              WHERE etablissement_id = $1 AND sortie_id = $2 AND eleve_id = $3 AND statut = 'en_attente'",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(eleve)
        .execute(&mut *t)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit());
        }
        journaliser(&mut t, a, id, Fait::simple("inscription_candidature_retiree")).await?;
        t.commit().await.map_err(db)?;
        Ok(())
    }

    /// Fermer les candidatures (organisateur).
    pub async fn voyage_inscription_fermer(&self, a: &Acteur<'_>, id: Uuid) -> Result<InscriptionVue, EntDbError> {
        let mut t = tx(self, a).await?;
        crate::voyages_argent_repo::verrou_sortie(&mut t, id).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !organise(&acces) {
            return Err(interdit());
        }
        let i = inscription_de(&mut t, a, id, true).await?.ok_or_else(conflit)?;
        if i.ferme_le.is_some() {
            return Err(conflit());
        }
        sqlx::query("UPDATE ent_sortie_inscription SET ferme_le = now() WHERE etablissement_id = $1 AND sortie_id = $2")
            .bind(a.etablissement_id)
            .bind(id)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        journaliser(&mut t, a, id, Fait::simple("inscription_fermee")).await?;
        let i = inscription_de(&mut t, a, id, false).await?.ok_or_else(conflit)?;
        let v = vue(&mut t, a, &s, &i).await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Classement pédagogique (critère déclaré) : les candidats cités passent dans cet ordre, les autres après, par date.
    pub async fn voyage_inscription_classer(&self, a: &Acteur<'_>, id: Uuid, saisie: ClassementSaisie) -> Result<(), EntDbError> {
        let mut t = tx(self, a).await?;
        crate::voyages_argent_repo::verrou_sortie(&mut t, id).await?;
        let (_, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !organise(&acces) {
            return Err(interdit());
        }
        let i = inscription_de(&mut t, a, id, true).await?.ok_or_else(conflit)?;
        let vus: HashSet<Uuid> = saisie.ordre.iter().copied().collect();
        if i.critere != "pedagogique" || i.attribuee_le.is_some() || vus.len() != saisie.ordre.len() || saisie.ordre.len() > 2000 {
            return Err(if i.critere != "pedagogique" || i.attribuee_le.is_some() { conflit() } else { invalide() });
        }
        sqlx::query("UPDATE ent_sortie_candidature SET rang_pedagogique = NULL WHERE etablissement_id = $1 AND sortie_id = $2")
            .bind(a.etablissement_id)
            .bind(id)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        for (rang, eleve) in saisie.ordre.iter().enumerate() {
            let n = sqlx::query(
                "UPDATE ent_sortie_candidature SET rang_pedagogique = $4
                  WHERE etablissement_id = $1 AND sortie_id = $2 AND eleve_id = $3 AND statut = 'en_attente'",
            )
            .bind(a.etablissement_id)
            .bind(id)
            .bind(eleve)
            .bind(rang as i32 + 1)
            .execute(&mut *t)
            .await
            .map_err(db)?
            .rows_affected();
            if n == 0 {
                return Err(invalide());
            }
        }
        journaliser(&mut t, a, id, Fait { apres: Some(format!("{} classés", saisie.ordre.len())), ..Fait::simple("inscription_classement") }).await?;
        t.commit().await.map_err(db)?;
        Ok(())
    }

    /// VOY-144 : proposer un tirage au sort (candidatures fermées) ; la graine et l'ordre sont conservés.
    pub async fn voyage_inscription_tirer(&self, a: &Acteur<'_>, id: Uuid, saisie: TirageSaisie) -> Result<TirageVue, EntDbError> {
        let graine = saisie.graine.as_deref().map(str::trim).filter(|g| !g.is_empty()).map(str::to_string).unwrap_or_else(|| Uuid::new_v4().to_string());
        if !(8..=100).contains(&graine.chars().count()) {
            return Err(invalide());
        }
        let mut t = tx(self, a).await?;
        crate::voyages_argent_repo::verrou_sortie(&mut t, id).await?;
        let (_, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !(organise(&acces) || acces.a(Action::VoyagesValider)) {
            return Err(interdit());
        }
        let i = inscription_de(&mut t, a, id, false).await?.ok_or_else(conflit)?;
        if i.ferme_le.is_none() || i.attribuee_le.is_some() {
            return Err(conflit());
        }
        let candidats: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT id, eleve_id FROM ent_sortie_candidature WHERE etablissement_id = $1 AND sortie_id = $2 AND statut = 'en_attente'",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let ordre = ordre_du_tirage(&graine, &candidats);
        let tid = Uuid::new_v4();
        let fait_le: DateTime<Utc> = sqlx::query_scalar(
            "INSERT INTO ent_sortie_tirage (id, etablissement_id, sortie_id, graine, nb_candidats, ordre, fait_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7) RETURNING fait_le",
        )
        .bind(tid)
        .bind(a.etablissement_id)
        .bind(id)
        .bind(&graine)
        .bind(ordre.len() as i32)
        .bind(sqlx::types::Json(&ordre))
        .bind(a.user_id)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        journaliser(&mut t, a, id, Fait { apres: Some(format!("{} candidats", ordre.len())), ..Fait::simple("inscription_tirage") }).await?;
        t.commit().await.map_err(db)?;
        Ok(TirageVue { id: tid, graine, nb_candidats: ordre.len() as i32, ordre, fait_le })
    }

    /// CV-20 : rejouer un tirage contesté — l'ordre recalculé depuis la graine doit être celui qui est conservé.
    pub async fn voyage_inscription_tirage_verifier(&self, a: &Acteur<'_>, id: Uuid, tirage: Uuid) -> Result<bool, EntDbError> {
        let mut t = tx(self, a).await?;
        let (_, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        if !(organise(&acces) || acces.a(Action::VoyagesValider)) {
            return Err(interdit());
        }
        let (graine, ordre): (String, sqlx::types::Json<Vec<Uuid>>) = sqlx::query_as(
            "SELECT graine, ordre FROM ent_sortie_tirage WHERE etablissement_id = $1 AND sortie_id = $2 AND id = $3",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(tirage)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?
        .ok_or_else(crate::ref_commun::introuvable)?;
        // Les candidatures retenues par ce tirage sont les mêmes que celles qui l'ont produit : on rejoue sur les candidatures dont
        // l'élève figure dans l'ordre conservé.
        let candidats: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT id, eleve_id FROM ent_sortie_candidature WHERE etablissement_id = $1 AND sortie_id = $2 AND eleve_id = ANY($3)",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(&ordre.0)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(ordre_du_tirage(&graine, &candidats) == ordre.0)
    }

    /// Attribuer les places : retenus → participants `inscrit` ; les autres → `liste_attente` ordonnée.
    pub async fn voyage_inscription_attribuer(&self, a: &Acteur<'_>, id: Uuid, saisie: AttributionSaisie) -> Result<ResultatAttribution, EntDbError> {
        if !matches!(saisie.mode.as_str(), "date" | "pedagogique" | "tirage") || (saisie.mode == "tirage") != saisie.tirage_id.is_some() {
            return Err(invalide());
        }
        let mut t = tx(self, a).await?;
        crate::voyages_argent_repo::verrou_sortie(&mut t, id).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !organise(&acces) {
            return Err(interdit());
        }
        let i = inscription_de(&mut t, a, id, true).await?.ok_or_else(conflit)?;
        if i.ferme_le.is_none() || i.attribuee_le.is_some() || s.etat != "ouverte" || (saisie.mode == "pedagogique" && i.critere != "pedagogique") {
            return Err(conflit());
        }
        let mut candidats: Vec<CandidatLigne> = sqlx::query_as(
            "SELECT id, eleve_id, candidate_le, rang_pedagogique FROM ent_sortie_candidature
              WHERE etablissement_id = $1 AND sortie_id = $2 AND statut = 'en_attente' FOR UPDATE",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        match saisie.mode.as_str() {
            "date" => candidats.sort_by_key(|c| (c.candidate_le, c.id)),
            "pedagogique" => candidats.sort_by_key(|c| (c.rang_pedagogique.is_none(), c.rang_pedagogique, c.candidate_le, c.id)),
            _ => {
                let tid = saisie.tirage_id.ok_or_else(invalide)?;
                let ordre: sqlx::types::Json<Vec<Uuid>> = sqlx::query_scalar(
                    "SELECT ordre FROM ent_sortie_tirage WHERE etablissement_id = $1 AND sortie_id = $2 AND id = $3",
                )
                .bind(a.etablissement_id)
                .bind(id)
                .bind(tid)
                .fetch_optional(&mut *t)
                .await
                .map_err(db)?
                .ok_or_else(invalide)?;
                let pos = |e: Uuid| ordre.0.iter().position(|x| *x == e).unwrap_or(usize::MAX);
                // Le tirage doit couvrir toutes les candidatures en attente (aucune n'a pu arriver après la fermeture).
                if candidats.iter().any(|c| pos(c.eleve_id) == usize::MAX) {
                    return Err(conflit());
                }
                candidats.sort_by_key(|c| pos(c.eleve_id));
            }
        }
        let libres = (i64::from(s.places.unwrap_or(0)) - occupees(&mut t, a, id).await?).max(0) as usize;
        let (mut retenus, mut attente) = (0i64, 0i64);
        for (rang, c) in candidats.iter().enumerate() {
            let retenu = rang < libres;
            let etat = if retenu { "inscrit" } else { "liste_attente" };
            let rang_attente: Option<i32> = if retenu { None } else { Some((rang - libres) as i32 + 1) };
            let existant: Option<(Uuid, String)> = sqlx::query_as(
                "SELECT id, etat FROM ent_sortie_participant WHERE etablissement_id = $1 AND sortie_id = $2 AND eleve_id = $3 FOR UPDATE",
            )
            .bind(a.etablissement_id)
            .bind(id)
            .bind(c.eleve_id)
            .fetch_optional(&mut *t)
            .await
            .map_err(db)?;
            let (pid, avant, type_fait) = match existant {
                Some((pid, avant)) if matches!(avant.as_str(), "desiste" | "retire") => {
                    sqlx::query(
                        "UPDATE ent_sortie_participant SET etat = $3, rang_attente = $4, modifie_le = now() WHERE etablissement_id = $1 AND id = $2",
                    )
                    .bind(a.etablissement_id)
                    .bind(pid)
                    .bind(etat)
                    .bind(rang_attente)
                    .execute(&mut *t)
                    .await
                    .map_err(db)?;
                    (pid, Some(avant), "reintegration")
                }
                Some(_) => return Err(conflit()),
                None => {
                    let pid = Uuid::new_v4();
                    sqlx::query(
                        "INSERT INTO ent_sortie_participant (id, etablissement_id, sortie_id, eleve_id, etat, rang_attente, cree_par_user_id)
                         VALUES ($1,$2,$3,$4,$5,$6,$7)",
                    )
                    .bind(pid)
                    .bind(a.etablissement_id)
                    .bind(id)
                    .bind(c.eleve_id)
                    .bind(etat)
                    .bind(rang_attente)
                    .bind(a.user_id)
                    .execute(&mut *t)
                    .await
                    .map_err(db)?;
                    (pid, None, "inscription")
                }
            };
            fait_participant_a(&mut t, a, pid, type_fait, avant.as_deref(), etat, None, None, Utc::now()).await?;
            sqlx::query("UPDATE ent_sortie_candidature SET statut = $2 WHERE etablissement_id = $1 AND id = $3")
                .bind(a.etablissement_id)
                .bind(if retenu { "retenue" } else { "liste_attente" })
                .bind(c.id)
                .execute(&mut *t)
                .await
                .map_err(db)?;
            if retenu {
                retenus += 1;
            } else {
                attente += 1;
            }
        }
        sqlx::query(
            "UPDATE ent_sortie_inscription SET attribuee_le = now(), attribuee_par_user_id = $3, attribuee_mode = $4, tirage_id = $5
              WHERE etablissement_id = $1 AND sortie_id = $2",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(a.user_id)
        .bind(&saisie.mode)
        .bind(saisie.tirage_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        if retenus > 0 {
            crate::voyages_argent_repo::synchroniser(&mut t, a, &s).await?;
        }
        journaliser(
            &mut t,
            a,
            id,
            Fait { apres: Some(format!("{retenus} retenus, {attente} en liste d'attente ({})", saisie.mode)), ..Fait::simple("inscription_attribuee") },
        )
        .await?;
        t.commit().await.map_err(db)?;
        Ok(ResultatAttribution { retenus, en_liste_attente: attente })
    }

    /// CV-19 : une place se libère — le suivant de la liste d'attente (rang le plus petit) devient `inscrit`.
    pub async fn voyage_inscription_promouvoir(&self, a: &Acteur<'_>, id: Uuid) -> Result<Option<Uuid>, EntDbError> {
        let mut t = tx(self, a).await?;
        crate::voyages_argent_repo::verrou_sortie(&mut t, id).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !organise(&acces) {
            return Err(interdit());
        }
        let i = inscription_de(&mut t, a, id, true).await?.ok_or_else(conflit)?;
        if i.attribuee_le.is_none() || s.etat != "ouverte" {
            return Err(conflit());
        }
        if occupees(&mut t, a, id).await? >= i64::from(s.places.unwrap_or(0)) {
            return Err(conflit());
        }
        let suivant: Option<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT id, eleve_id FROM ent_sortie_participant WHERE etablissement_id = $1 AND sortie_id = $2 AND etat = 'liste_attente'
              ORDER BY rang_attente, id LIMIT 1 FOR UPDATE",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?;
        let Some((pid, eleve)) = suivant else {
            t.commit().await.map_err(db)?;
            return Ok(None);
        };
        sqlx::query("UPDATE ent_sortie_participant SET etat = 'inscrit', rang_attente = NULL, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(a.etablissement_id)
            .bind(pid)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        fait_participant_a(&mut t, a, pid, "etat", Some("liste_attente"), "inscrit", None, None, Utc::now()).await?;
        sqlx::query("UPDATE ent_sortie_candidature SET statut = 'retenue' WHERE etablissement_id = $1 AND sortie_id = $2 AND eleve_id = $3")
            .bind(a.etablissement_id)
            .bind(id)
            .bind(eleve)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        crate::voyages_argent_repo::synchroniser(&mut t, a, &s).await?;
        journaliser(&mut t, a, id, Fait::simple("inscription_suivant_promu")).await?;
        t.commit().await.map_err(db)?;
        Ok(Some(pid))
    }
}
