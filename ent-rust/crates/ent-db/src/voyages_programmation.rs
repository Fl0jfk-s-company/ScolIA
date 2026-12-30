//! Socle 42, lot V10a : programmation annuelle et pilotage (conception `42_SORTIES_VOYAGES.md` §4, VOY-103, V10).
//!
//! La programmation est la liste des **projets** de l'année (titre, forme, destination, budget prévisionnel global), soumise à la
//! validation de la direction (privé) ou au vote du conseil d'administration (public : date et référence de la délibération).
//! Elle ne contient aucune donnée d'élève. Une programmation validée se relie à la sortie qui la réalise. Les **indicateurs**
//! (coût moyen, taux de départ, aides agrégées) sont des nombres : jamais un nom, jamais une situation individuelle ; les aides
//! ne se voient qu'avec `voyages.argent`.
//!
//! Droits : proposer et modifier son projet (`voyages.creer`) ; décider, retirer, relier (`voyages.valider`) ; lire la liste
//! (`voyages.creer`, `voyages.lire` ou `voyages.valider`) ; lire les indicateurs (`voyages.lire` ou `voyages.valider`).

use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::ref_commun::{conflit, db, introuvable, invalide, Acteur};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::voyages_argent::centimes_de_texte;
use crate::voyages_repo::{interdit, refus, texte, texte_opt, tx};

const FORMES: [&str; 2] = ["sans_nuitee", "voyage"];
const DESTINATIONS: [&str; 4] = ["proximite", "france", "frontalier", "etranger"];

#[derive(Debug, Clone, Deserialize)]
pub struct ProgrammationSaisie {
    /// Année visée ; l'année courante à défaut (la programmation se prépare l'année d'avant : juin à septembre).
    #[serde(default)]
    pub annee_id: Option<Uuid>,
    pub titre: String,
    pub forme: String,
    pub destination: String,
    #[serde(default)]
    pub public_vise: Option<String>,
    #[serde(default)]
    pub objectifs: Option<String>,
    #[serde(default)]
    pub effectif_prevu: Option<i32>,
    /// Budget prévisionnel global en euros (texte : « 12500,50 »).
    #[serde(default)]
    pub budget_previsionnel: Option<String>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ProgrammationVue {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub titre: String,
    pub forme: String,
    pub destination: String,
    pub public_vise: Option<String>,
    pub objectifs: Option<String>,
    pub effectif_prevu: Option<i32>,
    pub budget_previsionnel_centimes: i64,
    pub etat: String,
    pub propose_par_user_id: Uuid,
    pub cree_le: DateTime<Utc>,
    pub version: i32,
    pub decide_le: Option<DateTime<Utc>>,
    pub deliberation_le: Option<NaiveDate>,
    pub reference_decision: Option<String>,
    pub decision_motif: Option<String>,
    pub sortie_id: Option<Uuid>,
}

const COLONNES: &str = "id, annee_id, titre, forme, destination, public_vise, objectifs, effectif_prevu,
    budget_previsionnel_centimes, etat, propose_par_user_id, cree_le, version, decide_le, deliberation_le,
    reference_decision, decision_motif, sortie_id";

#[derive(Debug, Clone, Serialize)]
pub struct ProgrammationListe {
    pub projets: Vec<ProgrammationVue>,
    /// Somme des budgets prévisionnels des projets validés et réalisés (le budget global de l'année).
    pub budget_valide_centimes: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DecisionProgrammation {
    /// `valider` ou `refuser`.
    pub decision: String,
    #[serde(default)]
    pub motif: Option<String>,
    /// Public : date de la délibération du conseil d'administration.
    #[serde(default)]
    pub deliberation_le: Option<NaiveDate>,
    #[serde(default)]
    pub reference: Option<String>,
    pub version: i32,
}

/// Indicateurs de pilotage d'une année : des nombres, jamais un nom.
#[derive(Debug, Clone, Serialize)]
pub struct Indicateurs {
    pub annee_id: Uuid,
    /// Sorties de l'année par état.
    pub sorties_par_etat: Vec<(String, i64)>,
    /// Participants comptés : ni désistés, ni retirés, ni en attente, ni seulement proposés.
    pub participants: i64,
    /// Parmi eux, partis (parti, rentré, remis, parti seul).
    pub partis: i64,
    /// Taux de départ en points de base (10 000 = 100 %) ; `None` sans participant.
    pub taux_depart_bps: Option<i64>,
    /// Coût moyen par participant, pondéré par les participants (prix annoncé figé) ; `None` sans prix figé.
    pub cout_moyen_centimes: Option<i64>,
    /// Aides accordées (nettes des annulations) : seulement avec `voyages.argent`.
    pub aides_centimes: Option<i64>,
    pub programmation_proposee: i64,
    pub programmation_validee: i64,
    pub programmation_budget_valide_centimes: i64,
}

fn valider_saisie(
    s: &ProgrammationSaisie,
) -> Result<(String, i64, Option<String>, Option<String>), EntDbError> {
    let titre = texte(&s.titre, 200)?;
    if !FORMES.contains(&s.forme.as_str()) || !DESTINATIONS.contains(&s.destination.as_str()) {
        return Err(invalide());
    }
    // Un voyage avec nuitées de proximité n'existe pas ; une destination étrangère est un voyage.
    if (s.forme == "sans_nuitee" && s.destination == "etranger")
        || (s.forme == "voyage" && s.destination == "proximite")
    {
        return Err(refus(
            RefusMetier::Invalide,
            "Cette forme et cette destination ne vont pas ensemble.",
        ));
    }
    if let Some(n) = s.effectif_prevu {
        if !(1..=2000).contains(&n) {
            return Err(invalide());
        }
    }
    let budget = match s
        .budget_previsionnel
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
    {
        None => 0,
        Some(t) => centimes_de_texte(t)
            .filter(|c| *c <= 100_000_000_000)
            .ok_or_else(invalide)?,
    };
    let public = texte_opt(s.public_vise.as_deref(), 500)?;
    let objectifs = texte_opt(s.objectifs.as_deref(), 2000)?;
    Ok((titre, budget, public, objectifs))
}

async fn annee_de_l_etablissement(
    conn: &mut PgConnection,
    etab: Uuid,
    demandee: Option<Uuid>,
) -> Result<Uuid, EntDbError> {
    let annee: Option<Uuid> = match demandee {
        Some(id) => sqlx::query_scalar(
            "SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(conn)
        .await
        .map_err(db)?,
        None => sqlx::query_scalar(
            "SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante",
        )
        .bind(etab)
        .fetch_optional(conn)
        .await
        .map_err(db)?,
    };
    annee.ok_or_else(introuvable)
}

async fn fait(
    conn: &mut PgConnection,
    a: &Acteur<'_>,
    programmation: Uuid,
    action: &str,
    avant: Option<&str>,
    apres: &str,
    motif: Option<&str>,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_sortie_programmation_fait
             (id, etablissement_id, programmation_id, acteur_user_id, action, etat_avant, etat_apres, motif)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
    )
    .bind(Uuid::new_v4())
    .bind(a.etablissement_id)
    .bind(programmation)
    .bind(a.user_id)
    .bind(action)
    .bind(avant)
    .bind(apres)
    .bind(motif)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

async fn charger(
    conn: &mut PgConnection,
    a: &Acteur<'_>,
    id: Uuid,
) -> Result<ProgrammationVue, EntDbError> {
    sqlx::query_as::<_, ProgrammationVue>(&format!(
        "SELECT {COLONNES} FROM ent_sortie_programmation WHERE etablissement_id = $1 AND id = $2 FOR UPDATE"
    ))
    .bind(a.etablissement_id)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

impl PgEnt {
    /// VOY-103 : inscrit un projet à la programmation annuelle.
    pub async fn voyage_programmation_proposer(
        &self,
        a: &Acteur<'_>,
        s: ProgrammationSaisie,
    ) -> Result<ProgrammationVue, EntDbError> {
        let (titre, budget, public, objectifs) = valider_saisie(&s)?;
        let d = self.voyages_droits(a).await?;
        if !d.contains(&Action::VoyagesCreer) {
            return Err(interdit());
        }
        let mut t = tx(self, a).await?;
        let annee = annee_de_l_etablissement(&mut t, a.etablissement_id, s.annee_id).await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_sortie_programmation
                 (id, etablissement_id, annee_id, titre, forme, destination, public_vise, objectifs, effectif_prevu,
                  budget_previsionnel_centimes, propose_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)",
        )
        .bind(id)
        .bind(a.etablissement_id)
        .bind(annee)
        .bind(&titre)
        .bind(&s.forme)
        .bind(&s.destination)
        .bind(&public)
        .bind(&objectifs)
        .bind(s.effectif_prevu)
        .bind(budget)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        fait(&mut t, a, id, "proposee", None, "proposee", None).await?;
        let v = charger(&mut t, a, id).await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Liste de la programmation d'une année (l'année courante à défaut), avec le budget global validé.
    pub async fn voyage_programmation_lister(
        &self,
        a: &Acteur<'_>,
        annee: Option<Uuid>,
    ) -> Result<ProgrammationListe, EntDbError> {
        let d = self.voyages_droits(a).await?;
        if !(d.contains(&Action::VoyagesCreer)
            || d.contains(&Action::VoyagesLire)
            || d.contains(&Action::VoyagesValider))
        {
            return Err(interdit());
        }
        let mut t = tx(self, a).await?;
        let annee = annee_de_l_etablissement(&mut t, a.etablissement_id, annee).await?;
        let projets = sqlx::query_as::<_, ProgrammationVue>(&format!(
            "SELECT {COLONNES} FROM ent_sortie_programmation WHERE etablissement_id = $1 AND annee_id = $2
              ORDER BY (etat = 'proposee') DESC, cree_le, id LIMIT 500"
        ))
        .bind(a.etablissement_id)
        .bind(annee)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        let budget_valide_centimes = projets
            .iter()
            .filter(|p| matches!(p.etat.as_str(), "validee" | "realisee"))
            .map(|p| p.budget_previsionnel_centimes)
            .sum();
        Ok(ProgrammationListe {
            projets,
            budget_valide_centimes,
        })
    }

    /// Modifie un projet encore « proposé » : son auteur, ou la direction. Verrou optimiste sur la version.
    pub async fn voyage_programmation_modifier(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        version: i32,
        s: ProgrammationSaisie,
    ) -> Result<ProgrammationVue, EntDbError> {
        let (titre, budget, public, objectifs) = valider_saisie(&s)?;
        let d = self.voyages_droits(a).await?;
        let mut t = tx(self, a).await?;
        let p = charger(&mut t, a, id).await?;
        if !(d.contains(&Action::VoyagesValider)
            || (d.contains(&Action::VoyagesCreer) && p.propose_par_user_id == a.user_id))
        {
            return Err(interdit());
        }
        if p.etat != "proposee" {
            return Err(conflit());
        }
        if p.version != version {
            return Err(refus(
                RefusMetier::Conflit,
                "Le projet a été modifié entre-temps : rechargez-le avant de recommencer.",
            ));
        }
        sqlx::query(
            "UPDATE ent_sortie_programmation
                SET titre = $3, forme = $4, destination = $5, public_vise = $6, objectifs = $7, effectif_prevu = $8,
                    budget_previsionnel_centimes = $9, version = version + 1, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(&titre)
        .bind(&s.forme)
        .bind(&s.destination)
        .bind(&public)
        .bind(&objectifs)
        .bind(s.effectif_prevu)
        .bind(budget)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        fait(
            &mut t,
            a,
            id,
            "modifiee",
            Some("proposee"),
            "proposee",
            None,
        )
        .await?;
        let v = charger(&mut t, a, id).await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Décision de la direction (privé) ou délibération du conseil d'administration (public) : valider ou refuser.
    pub async fn voyage_programmation_decider(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        dec: DecisionProgrammation,
    ) -> Result<ProgrammationVue, EntDbError> {
        if !matches!(dec.decision.as_str(), "valider" | "refuser") {
            return Err(invalide());
        }
        let motif = texte_opt(dec.motif.as_deref(), 1000)?;
        let reference = texte_opt(dec.reference.as_deref(), 60)?;
        if dec.decision == "refuser" && motif.is_none() {
            return Err(refus(RefusMetier::Invalide, "Un refus est motivé."));
        }
        let d = self.voyages_droits(a).await?;
        if !d.contains(&Action::VoyagesValider) {
            return Err(interdit());
        }
        let mut t = tx(self, a).await?;
        let p = charger(&mut t, a, id).await?;
        if p.etat != "proposee" {
            return Err(conflit());
        }
        if p.version != dec.version {
            return Err(refus(
                RefusMetier::Conflit,
                "Le projet a été modifié entre-temps : rechargez-le avant de décider.",
            ));
        }
        let vers = if dec.decision == "valider" {
            "validee"
        } else {
            "refusee"
        };
        sqlx::query(
            "UPDATE ent_sortie_programmation
                SET etat = $3, decide_par_user_id = $4, decide_le = now(), deliberation_le = $5, reference_decision = $6,
                    decision_motif = $7, version = version + 1, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(vers)
        .bind(a.user_id)
        .bind(dec.deliberation_le)
        .bind(&reference)
        .bind(&motif)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        fait(
            &mut t,
            a,
            id,
            vers,
            Some("proposee"),
            vers,
            motif.as_deref(),
        )
        .await?;
        let v = charger(&mut t, a, id).await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Retire un projet (son auteur tant qu'il est proposé, la direction tant qu'il n'est pas réalisé).
    pub async fn voyage_programmation_retirer(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<ProgrammationVue, EntDbError> {
        let d = self.voyages_droits(a).await?;
        let mut t = tx(self, a).await?;
        let p = charger(&mut t, a, id).await?;
        let direction = d.contains(&Action::VoyagesValider);
        let auteur = d.contains(&Action::VoyagesCreer)
            && p.propose_par_user_id == a.user_id
            && p.etat == "proposee";
        if !(direction || auteur) {
            return Err(interdit());
        }
        if !matches!(p.etat.as_str(), "proposee" | "validee") {
            return Err(conflit());
        }
        sqlx::query(
            "UPDATE ent_sortie_programmation SET etat = 'retiree', version = version + 1, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        fait(&mut t, a, id, "retiree", Some(&p.etat), "retiree", None).await?;
        let v = charger(&mut t, a, id).await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Relie un projet validé à la sortie qui le réalise (même année, une sortie pour un seul projet).
    pub async fn voyage_programmation_relier(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        sortie_id: Uuid,
    ) -> Result<ProgrammationVue, EntDbError> {
        let d = self.voyages_droits(a).await?;
        if !d.contains(&Action::VoyagesValider) {
            return Err(interdit());
        }
        let mut t = tx(self, a).await?;
        let p = charger(&mut t, a, id).await?;
        if p.etat != "validee" {
            return Err(conflit());
        }
        let annee_sortie: Option<Uuid> = sqlx::query_scalar(
            "SELECT annee_id FROM ent_sortie WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(a.etablissement_id)
        .bind(sortie_id)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?;
        let annee_sortie = annee_sortie.ok_or_else(introuvable)?;
        if annee_sortie != p.annee_id {
            return Err(refus(
                RefusMetier::Conflit,
                "La sortie n'est pas de l'année de la programmation.",
            ));
        }
        let deja: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_sortie_programmation WHERE etablissement_id = $1 AND sortie_id = $2)",
        )
        .bind(a.etablissement_id)
        .bind(sortie_id)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        if deja {
            return Err(conflit());
        }
        sqlx::query(
            "UPDATE ent_sortie_programmation SET etat = 'realisee', sortie_id = $3, version = version + 1, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(sortie_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        fait(&mut t, a, id, "realisee", Some("validee"), "realisee", None).await?;
        let v = charger(&mut t, a, id).await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    /// V10 : indicateurs de pilotage d'une année (l'année courante à défaut).
    pub async fn voyage_indicateurs(
        &self,
        a: &Acteur<'_>,
        annee: Option<Uuid>,
    ) -> Result<Indicateurs, EntDbError> {
        let d = self.voyages_droits(a).await?;
        if !(d.contains(&Action::VoyagesLire) || d.contains(&Action::VoyagesValider)) {
            return Err(interdit());
        }
        let mut t = tx(self, a).await?;
        let annee = annee_de_l_etablissement(&mut t, a.etablissement_id, annee).await?;
        let etab = a.etablissement_id;
        let sorties_par_etat: Vec<(String, i64)> = sqlx::query_as(
            "SELECT etat, count(*) FROM ent_sortie WHERE etablissement_id = $1 AND annee_id = $2 GROUP BY etat ORDER BY etat",
        )
        .bind(etab)
        .bind(annee)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let (participants, partis): (i64, i64) = sqlx::query_as(
            "SELECT count(*) FILTER (WHERE p.etat IN ('inscrit','pret','bloque','parti','absent_depart','rentre','remis','parti_seul_autorise')),
                    count(*) FILTER (WHERE p.etat IN ('parti','rentre','remis','parti_seul_autorise'))
               FROM ent_sortie_participant p
               JOIN ent_sortie s ON s.etablissement_id = p.etablissement_id AND s.id = p.sortie_id
              WHERE p.etablissement_id = $1 AND s.annee_id = $2 AND s.etat NOT IN ('brouillon', 'refusee', 'annulee')",
        )
        .bind(etab)
        .bind(annee)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        let taux_depart_bps = (participants > 0).then(|| partis * 10_000 / participants);
        // Coût moyen par participant : dernier prix annoncé figé de chaque sortie, pondéré par ses participants comptés.
        let (somme, poids): (Option<i64>, Option<i64>) = sqlx::query_as(
            "WITH prix AS (
                 SELECT DISTINCT ON (pf.sortie_id) pf.sortie_id, pf.montant_centimes
                   FROM ent_sortie_prix_fige pf
                   JOIN ent_sortie s ON s.etablissement_id = pf.etablissement_id AND s.id = pf.sortie_id
                  WHERE pf.etablissement_id = $1 AND s.annee_id = $2 AND s.etat NOT IN ('brouillon', 'refusee', 'annulee')
                  ORDER BY pf.sortie_id, pf.rang DESC),
             eff AS (
                 SELECT p.sortie_id, count(*) AS n
                   FROM ent_sortie_participant p
                  WHERE p.etablissement_id = $1
                    AND p.etat IN ('inscrit','pret','bloque','parti','absent_depart','rentre','remis','parti_seul_autorise')
                  GROUP BY p.sortie_id)
             SELECT sum(prix.montant_centimes * eff.n)::bigint, sum(eff.n)::bigint
               FROM prix JOIN eff ON eff.sortie_id = prix.sortie_id",
        )
        .bind(etab)
        .bind(annee)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        let cout_moyen_centimes = match (somme, poids) {
            (Some(s), Some(p)) if p > 0 => Some(s / p),
            _ => None,
        };
        let aides_centimes = if d.contains(&Action::VoyagesArgent) {
            let v: Option<i64> = sqlx::query_scalar(
                "SELECT sum(CASE ai.sens WHEN 'aide' THEN ai.montant_centimes ELSE -ai.montant_centimes END)::bigint
                   FROM ent_sortie_aide ai
                   JOIN ent_sortie s ON s.etablissement_id = ai.etablissement_id AND s.id = ai.sortie_id
                  WHERE ai.etablissement_id = $1 AND s.annee_id = $2",
            )
            .bind(etab)
            .bind(annee)
            .fetch_one(&mut *t)
            .await
            .map_err(db)?;
            Some(v.unwrap_or(0))
        } else {
            None
        };
        let (proposee, validee, budget): (i64, i64, Option<i64>) = sqlx::query_as(
            "SELECT count(*) FILTER (WHERE etat = 'proposee'),
                    count(*) FILTER (WHERE etat IN ('validee', 'realisee')),
                    sum(budget_previsionnel_centimes) FILTER (WHERE etat IN ('validee', 'realisee'))::bigint
               FROM ent_sortie_programmation WHERE etablissement_id = $1 AND annee_id = $2",
        )
        .bind(etab)
        .bind(annee)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(Indicateurs {
            annee_id: annee,
            sorties_par_etat,
            participants,
            partis,
            taux_depart_bps,
            cout_moyen_centimes,
            aides_centimes,
            programmation_proposee: proposee,
            programmation_validee: validee,
            programmation_budget_valide_centimes: budget.unwrap_or(0),
        })
    }
}
