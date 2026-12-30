//! Socle 38 examens, lot EX4 (allégé) : surveillances (`38_EXAMENS.md` §20.3 ; EXA-150 à 158, R-EX15, CEX-11 à CEX-13).
//! Migration 2763.
//!
//! - **Surveillances** : une personne du personnel dans une salle d'épreuve, avec un rôle ; jamais deux salles au même créneau.
//! - **Indisponibilités** : créneau sans motif, déclaré par la personne ou par un gestionnaire.
//! - **Proposition équitable** : parmi une liste de personnes données, la moins chargée d'abord (minutes déjà affectées dans la
//!   session), en excluant les indisponibles et les personnes déjà prises ; lecture seule, puis application.
//! - **Mes surveillances** (EXA-155) : chacun voit les siennes (salle, créneau, rôle), jamais la liste des candidats.
//!   Les séances de cours touchées (socle 10) et les remplacements (socle 15) viennent avec leurs socles : choix par défaut D-069.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::examens_ex1::exa_evenement;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const SURVEILLANCE_MAJ: &str = "examens.surveillance_maj";
}

pub(crate) const ROLES: [&str; 4] = ["surveillant", "secretaire", "lecteur", "appariteur"];

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelleSurveillance {
    pub user_id: Uuid,
    pub role: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelleIndisponibilite {
    /// Absent : la personne qui déclare.
    pub user_id: Option<Uuid>,
    pub du: DateTime<Utc>,
    pub au: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DemandeProposition {
    /// Personnes parmi lesquelles choisir (au plus 200).
    pub pool: Vec<Uuid>,
    /// Surveillants voulus par salle (1 à 10).
    pub par_salle: i16,
}

#[derive(Debug, Clone, Serialize)]
pub struct SurveillanceVue {
    pub id: Uuid,
    pub salle_epreuve_id: Uuid,
    pub user_id: Uuid,
    pub role: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct MaSurveillance {
    pub id: Uuid,
    /// La salle de l'épreuve : sert à l'appel, à l'émargement et aux incidents depuis l'appli mobile (EXA-421).
    pub salle_epreuve_id: Uuid,
    pub epreuve_id: Uuid,
    pub libelle_epreuve: String,
    pub salle: String,
    pub role: String,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    /// Je propose cette surveillance à la reprise (EXA-152).
    pub echange_demande: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Affectation {
    pub salle_epreuve_id: Uuid,
    pub user_id: Uuid,
    pub role: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Proposition {
    pub affectations: Vec<Affectation>,
    /// Salles pour lesquelles le pool ne suffit pas (code `salle_sous_dotee`).
    pub manques: Vec<Uuid>,
    /// Personnes écartées d'au moins une salle, avec la raison en un mot (jamais le motif d'une absence).
    pub ecartes: Vec<Ecarte>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Ecarte {
    pub user_id: Uuid,
    /// `absent` ou `en_cours`.
    pub motif: &'static str,
}

pub(crate) fn erreur_garde(e: sqlx::Error) -> EntDbError {
    if let sqlx::Error::Database(d) = &e {
        if d.code().as_deref() == Some("23514") {
            return refus(RefusMetier::Conflit, "Cette personne surveille déjà une autre salle sur ce créneau, ou l'épreuve n'est plus prévue.");
        }
        if d.is_unique_violation() {
            return refus(
                RefusMetier::Conflit,
                "Cette personne est déjà dans cette salle.",
            );
        }
        if d.is_foreign_key_violation() {
            return introuvable();
        }
    }
    db(e)
}

pub(crate) async fn personnel(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    user: Uuid,
) -> Result<(), EntDbError> {
    let ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2 AND role NOT IN ('parent', 'eleve'))")
        .bind(etab).bind(user).fetch_one(conn).await.map_err(db)?;
    if ok {
        Ok(())
    } else {
        Err(refus(
            RefusMetier::Invalide,
            "Cette personne n'est pas un membre du personnel de l'établissement.",
        ))
    }
}

type Creneau = (Uuid, DateTime<Utc>, DateTime<Utc>);

impl PgEnt {
    pub async fn examens_surveillance_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        salle: Uuid,
        n: NouvelleSurveillance,
    ) -> Result<Uuid, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        if !ROLES.contains(&n.role.as_str()) {
            return Err(refus(
                RefusMetier::Invalide,
                "Rôle de surveillance inconnu.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        personnel(&mut tx, etab, n.user_id).await?;
        let (epreuve,): (Uuid,) = sqlx::query_as("SELECT epreuve_id FROM ent_exa_salle WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE")
            .bind(etab).bind(salle).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_exa_surveillance (id, etablissement_id, salle_epreuve_id, user_id, role, cree_par) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(id).bind(etab).bind(salle).bind(n.user_id).bind(&n.role).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        exa_evenement(&mut tx, etab, types::SURVEILLANCE_MAJ, epreuve, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn examens_surveillance_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let epreuve: Option<Uuid> = sqlx::query_scalar(
            "DELETE FROM ent_exa_surveillance x USING ent_exa_salle s WHERE x.etablissement_id = $1 AND x.id = $2 AND s.etablissement_id = x.etablissement_id AND s.id = x.salle_epreuve_id RETURNING s.epreuve_id")
            .bind(etab).bind(id).fetch_optional(&mut *tx).await.map_err(db)?;
        let epreuve = epreuve.ok_or_else(introuvable)?;
        exa_evenement(&mut tx, etab, types::SURVEILLANCE_MAJ, epreuve, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn examens_surveillances_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
    ) -> Result<Vec<SurveillanceVue>, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, Uuid, String)> = sqlx::query_as(
            "SELECT x.id, x.salle_epreuve_id, x.user_id, x.role FROM ent_exa_surveillance x JOIN ent_exa_salle s ON s.etablissement_id = x.etablissement_id AND s.id = x.salle_epreuve_id
              WHERE x.etablissement_id = $1 AND s.epreuve_id = $2 ORDER BY x.salle_epreuve_id, x.role, x.user_id LIMIT 1000")
            .bind(etab).bind(epreuve).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, salle_epreuve_id, user_id, role)| SurveillanceVue {
                id,
                salle_epreuve_id,
                user_id,
                role,
            })
            .collect())
    }

    /// Les surveillances de la personne connectée, depuis la veille (EXA-155) : aucune liste de candidats.
    pub async fn examens_mes_surveillances_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
    ) -> Result<Vec<MaSurveillance>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, Uuid, String, String, String, DateTime<Utc>, DateTime<Utc>, bool)> = sqlx::query_as(
            "SELECT x.id, x.salle_epreuve_id, e.id, e.libelle, r.libelle, x.role, e.debut, s.fin_prevue,
                    EXISTS (SELECT 1 FROM ent_exa_echange c WHERE c.etablissement_id = x.etablissement_id AND c.surveillance_id = x.id)
               FROM ent_exa_surveillance x
               JOIN ent_exa_salle s ON s.etablissement_id = x.etablissement_id AND s.id = x.salle_epreuve_id
               JOIN ent_exa_epreuve e ON e.etablissement_id = s.etablissement_id AND e.id = s.epreuve_id AND e.etat = 'prevue'
               JOIN ent_salle r ON r.etablissement_id = s.etablissement_id AND r.id = s.salle_id
              WHERE x.etablissement_id = $1 AND x.user_id = $2 AND s.fin_prevue >= now() - interval '1 day' ORDER BY e.debut, x.id LIMIT 200")
            .bind(etab).bind(acteur).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(
                    id,
                    salle_epreuve_id,
                    epreuve_id,
                    libelle_epreuve,
                    salle,
                    role,
                    debut,
                    fin,
                    echange_demande,
                )| MaSurveillance {
                    id,
                    salle_epreuve_id,
                    epreuve_id,
                    libelle_epreuve,
                    salle,
                    role,
                    debut,
                    fin,
                    echange_demande,
                },
            )
            .collect())
    }

    /// Déclare une indisponibilité (EXA-156) : soi-même, ou un gestionnaire pour une autre personne. Aucun motif.
    pub async fn examens_indisponibilite_declarer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: NouvelleIndisponibilite,
    ) -> Result<Uuid, EntDbError> {
        let cible = n.user_id.unwrap_or(acteur);
        if cible != acteur {
            self.exa_gestion(etab, acteur, role).await?;
        }
        if n.au <= n.du || n.au - n.du > chrono::Duration::days(366) {
            return Err(refus(
                RefusMetier::Invalide,
                "Le créneau doit finir après son début et tenir en un an.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        personnel(&mut tx, etab, cible).await?;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_exa_indisponibilite (id, etablissement_id, user_id, du, au, declare_par) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(id).bind(etab).bind(cible).bind(n.du).bind(n.au).bind(acteur).execute(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Propose (ou applique) les surveillances d'une épreuve (EXA-151, R-EX15). Les salles de l'épreuve manquant de monde sont
    /// complétées, la personne la moins chargée de la session d'abord (égalité : identifiant). Lecture seule si `appliquer` est faux.
    pub async fn examens_surveillances_proposer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
        d: DemandeProposition,
        appliquer: bool,
    ) -> Result<Proposition, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        if !(1..=10).contains(&d.par_salle) || d.pool.is_empty() || d.pool.len() > 200 {
            return Err(refus(
                RefusMetier::Invalide,
                "Indiquez de 1 à 200 personnes et de 1 à 10 surveillants par salle.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (session, etat): (Uuid, String) = sqlx::query_as("SELECT session_id, etat FROM ent_exa_epreuve WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE")
            .bind(etab).bind(epreuve).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        if etat != "prevue" {
            return Err(refus(RefusMetier::Conflit, "Cette épreuve est annulée."));
        }
        let mut personnes: Vec<Uuid> = d.pool.clone();
        personnes.sort();
        personnes.dedup();
        let membres: Vec<Uuid> = sqlx::query_scalar("SELECT user_id FROM ent_membership WHERE etablissement_id = $1 AND user_id = ANY($2) AND role NOT IN ('parent', 'eleve')")
            .bind(etab).bind(&personnes).fetch_all(&mut *tx).await.map_err(db)?;
        personnes.retain(|u| membres.contains(u));
        // Charge déjà affectée dans la session, en minutes.
        let charges: Vec<(Uuid, i64)> = sqlx::query_as(
            "SELECT x.user_id, COALESCE(sum(extract(epoch FROM (s.fin_prevue - e.debut)) / 60), 0)::bigint
               FROM ent_exa_surveillance x JOIN ent_exa_salle s ON s.etablissement_id = x.etablissement_id AND s.id = x.salle_epreuve_id
               JOIN ent_exa_epreuve e ON e.etablissement_id = s.etablissement_id AND e.id = s.epreuve_id AND e.session_id = $2 AND e.etat = 'prevue'
              WHERE x.etablissement_id = $1 AND x.user_id = ANY($3) GROUP BY x.user_id")
            .bind(etab).bind(session).bind(&personnes).fetch_all(&mut *tx).await.map_err(db)?;
        let charge = |u: Uuid| charges.iter().find(|c| c.0 == u).map(|c| c.1).unwrap_or(0);
        let mut totaux: Vec<(Uuid, i64)> = personnes.iter().map(|u| (*u, charge(*u))).collect();
        let salles: Vec<(Uuid, DateTime<Utc>, DateTime<Utc>, i64)> = sqlx::query_as(
            "SELECT s.id, e.debut, s.fin_prevue, (SELECT count(*) FROM ent_exa_surveillance x WHERE x.etablissement_id = s.etablissement_id AND x.salle_epreuve_id = s.id AND x.role = 'surveillant')
               FROM ent_exa_salle s JOIN ent_exa_epreuve e ON e.etablissement_id = s.etablissement_id AND e.id = s.epreuve_id
              WHERE s.etablissement_id = $1 AND s.epreuve_id = $2 ORDER BY s.id")
            .bind(etab).bind(epreuve).fetch_all(&mut *tx).await.map_err(db)?;
        // Créneaux déjà pris ou indisponibles, par personne.
        let occupes: Vec<(Uuid, DateTime<Utc>, DateTime<Utc>)> = sqlx::query_as(
            "SELECT x.user_id, e.debut, s.fin_prevue FROM ent_exa_surveillance x JOIN ent_exa_salle s ON s.etablissement_id = x.etablissement_id AND s.id = x.salle_epreuve_id
               JOIN ent_exa_epreuve e ON e.etablissement_id = s.etablissement_id AND e.id = s.epreuve_id AND e.etat = 'prevue'
              WHERE x.etablissement_id = $1 AND x.user_id = ANY($2)
              UNION ALL SELECT i.user_id, i.du, i.au FROM ent_exa_indisponibilite i WHERE i.etablissement_id = $1 AND i.user_id = ANY($2)")
            .bind(etab).bind(&personnes).fetch_all(&mut *tx).await.map_err(db)?;
        let mut occupes: Vec<Creneau> = occupes;
        // Absents (absence confirmée) et personnes qui ont cours : écartés. Une séance que l'emploi du temps a
        // neutralisée parce que la classe passe l'épreuve n'est plus « prévue » : son professeur reste libre.
        let debut_min = salles.iter().map(|s| s.1).min();
        let fin_max = salles.iter().map(|s| s.2).max();
        let mut empechements: Vec<(Uuid, DateTime<Utc>, DateTime<Utc>, &'static str)> = Vec::new();
        if let (Some(du), Some(au)) = (debut_min, fin_max) {
            let absences: Vec<(Uuid, DateTime<Utc>, DateTime<Utc>)> = sqlx::query_as(
                "SELECT p.user_id, pl.debut, pl.fin FROM ent_absp_absence a
                   JOIN ent_absp_plage pl ON pl.etablissement_id = a.etablissement_id AND pl.absence_id = a.id AND pl.retiree_le IS NULL
                   JOIN ent_agent ag ON ag.etablissement_id = a.etablissement_id AND ag.id = a.agent_id
                   JOIN ent_personne p ON p.etablissement_id = ag.etablissement_id AND p.id = ag.personne_id
                  WHERE a.etablissement_id = $1 AND a.cause = 'rh' AND a.etat NOT IN ('annulee', 'refusee', 'signalee')
                    AND p.user_id = ANY($2) AND pl.debut < $4 AND pl.fin > $3")
                .bind(etab).bind(&personnes).bind(du).bind(au).fetch_all(&mut *tx).await.map_err(db)?;
            let cours: Vec<(Uuid, DateTime<Utc>, DateTime<Utc>)> = sqlx::query_as(
                "WITH f AS (SELECT COALESCE((SELECT fuseau FROM ent_etablissement_parametre WHERE etablissement_id = $1), 'Europe/Paris') AS z),
                 s AS (SELECT COALESCE(remplacant_user_id, prof_user_id) AS user_id,
                              COALESCE(debut_utc, (jour + heure_debut) AT TIME ZONE f.z) AS debut,
                              COALESCE(fin_utc, (jour + heure_fin) AT TIME ZONE f.z) AS fin
                         FROM ent_edt_seance, f
                        WHERE etablissement_id = $1 AND etat = 'prevue' AND statut <> 'annulee'
                          AND jour BETWEEN ($3 AT TIME ZONE f.z)::date AND ($4 AT TIME ZONE f.z)::date)
                 SELECT user_id, debut, fin FROM s WHERE user_id = ANY($2) AND debut < $4 AND fin > $3")
                .bind(etab).bind(&personnes).bind(du).bind(au).fetch_all(&mut *tx).await.map_err(db)?;
            empechements.extend(absences.into_iter().map(|(u, a, b)| (u, a, b, "absent")));
            empechements.extend(cours.into_iter().map(|(u, a, b)| (u, a, b, "en_cours")));
        }
        let mut ecartes: Vec<Ecarte> = Vec::new();
        for (u, a, b, motif) in &empechements {
            occupes.push((*u, *a, *b));
            if salles.iter().any(|s| *a < s.2 && *b > s.1)
                && !ecartes.iter().any(|e| e.user_id == *u)
            {
                ecartes.push(Ecarte { user_id: *u, motif });
            }
        }
        let mut aff: Vec<Affectation> = Vec::new();
        let mut manques: Vec<Uuid> = Vec::new();
        for (salle, debut, fin, deja) in salles {
            let mut manque = (d.par_salle as i64 - deja).max(0);
            while manque > 0 {
                totaux.sort_by_key(|(u, t)| (*t, *u));
                let choix = totaux.iter().position(|(u, _)| {
                    !occupes
                        .iter()
                        .any(|(o, d0, f0)| o == u && *d0 < fin && *f0 > debut)
                        && !aff
                            .iter()
                            .any(|a| a.salle_epreuve_id == salle && a.user_id == *u)
                });
                let Some(i) = choix else { break };
                let u = totaux[i].0;
                totaux[i].1 += (fin - debut).num_minutes();
                occupes.push((u, debut, fin));
                aff.push(Affectation {
                    salle_epreuve_id: salle,
                    user_id: u,
                    role: "surveillant".into(),
                });
                manque -= 1;
            }
            if manque > 0 {
                manques.push(salle);
            }
        }
        if appliquer {
            for a in &aff {
                sqlx::query("INSERT INTO ent_exa_surveillance (id, etablissement_id, salle_epreuve_id, user_id, role, cree_par) VALUES ($1, $2, $3, $4, $5, $6)")
                    .bind(Uuid::new_v4()).bind(etab).bind(a.salle_epreuve_id).bind(a.user_id).bind(&a.role).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
            }
            if !aff.is_empty() {
                exa_evenement(&mut tx, etab, types::SURVEILLANCE_MAJ, epreuve, acteur).await?;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(Proposition {
            affectations: aff,
            manques,
            ecartes,
        })
    }
}
