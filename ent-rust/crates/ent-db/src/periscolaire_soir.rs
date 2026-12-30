//! Socle 43, études et garderie (PS2, PS3 ; migration 7300) : grille hebdomadaire, présence ponctuelle, liste
//! proposée à l'appel et tableau « hors cours ce soir » (vie scolaire, accueil, responsables d'activité).
//!
//! La liste proposée d'une séance = les inscrits dont la grille couvre le jour, plus les « reste exceptionnellement »,
//! moins les « ne reste pas ». Le serveur la calcule ; les écrans ne la recomposent jamais.

use chrono::{Datelike, NaiveDate, NaiveTime};
use ent_auth::Action;
use ent_types::periscolaire::*;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::dossier_personnes::aujourdhui_tx;
use crate::periscolaire::{activite_tx, journal_tx, libelles_eleves_tx};
use crate::personnels::{agent_du_compte_tx, conflit, db, ecriture, introuvable, invalide};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Un élève attendu à une séance.
pub(crate) struct Attendu {
    /// Inscription, ou présence ponctuelle.
    pub(crate) id: Uuid,
    pub(crate) eleve_id: Uuid,
    pub(crate) ponctuel: bool,
}

/// La liste proposée à l'appel d'une séance.
pub(crate) async fn attendus_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    seance_id: Uuid,
) -> Result<Vec<Attendu>, EntDbError> {
    let l: Vec<(Uuid, Uuid, bool)> = sqlx::query_as(
        "SELECT i.id, i.eleve_id, false
           FROM ent_per_seance s
           JOIN ent_per_inscription i ON i.etablissement_id = s.etablissement_id AND i.activite_id = s.activite_id AND i.etat = 'inscrit'
          WHERE s.etablissement_id = $1 AND s.id = $2
            AND (i.jours_presence IS NULL OR EXTRACT(ISODOW FROM s.jour)::smallint = ANY(i.jours_presence))
            AND NOT EXISTS (SELECT 1 FROM ent_per_ponctuel p WHERE p.etablissement_id = s.etablissement_id AND p.seance_id = s.id
                               AND p.eleve_id = i.eleve_id AND p.annule_le IS NULL)
         UNION ALL
         SELECT p.id, p.eleve_id, true FROM ent_per_ponctuel p
          WHERE p.etablissement_id = $1 AND p.seance_id = $2 AND p.sens = 'present' AND p.annule_le IS NULL",
    )
    .bind(etab).bind(seance_id).fetch_all(conn).await.map_err(db)?;
    Ok(l.into_iter()
        .map(|(id, eleve_id, ponctuel)| Attendu {
            id,
            eleve_id,
            ponctuel,
        })
        .collect())
}

/// Situation d'un élève dans le tableau du soir, de la plus décisive à la moins décisive.
pub(crate) fn situation(
    remis: bool,
    annulee: bool,
    ne_reste_pas: bool,
    statut: Option<&str>,
    parti: Option<&str>,
) -> &'static str {
    if remis {
        "remis"
    } else if let Some(mode) = parti {
        match mode {
            "seul" => "parti_seul",
            "car" => "parti_car",
            _ => "parti_internat",
        }
    } else if annulee {
        "annulee"
    } else if ne_reste_pas {
        "ne_reste_pas"
    } else {
        match statut {
            Some("present") | Some("retard") | Some("present_dispense") => "present",
            Some("absent") => "absent",
            Some("excuse") => "excuse",
            _ => "attendu",
        }
    }
}

impl PgEnt {
    /// Liste proposée à l'appel (responsable, suppléant ou droit de lecture).
    pub async fn attendus_seance_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        seance_id: Uuid,
    ) -> Result<Vec<AttenduDto>, EntDbError> {
        let activite_id = self.activite_de_seance(etab, seance_id).await?;
        self.exiger_lecture_activite(etab, actor, role, activite_id)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = attendus_tx(&mut tx, etab, seance_id).await?;
        let noms = libelles_eleves_tx(
            &mut tx,
            etab,
            &l.iter().map(|x| x.eleve_id).collect::<Vec<_>>(),
        )
        .await?;
        let mut annonces =
            crate::periscolaire_annonces::annonces_tx(&mut tx, etab, &[seance_id]).await?;
        let mut out: Vec<AttenduDto> = l
            .into_iter()
            .map(|x| AttenduDto {
                id: x.id,
                eleve_id: x.eleve_id,
                eleve_libelle: noms.get(&x.eleve_id).cloned().unwrap_or_default(),
                etat: "inscrit".to_string(),
                ponctuel: x.ponctuel,
                annonce: annonces.remove(&(seance_id, x.eleve_id)),
            })
            .collect();
        out.sort_by(|a, b| {
            a.eleve_libelle
                .cmp(&b.eleve_libelle)
                .then(a.eleve_id.cmp(&b.eleve_id))
        });
        Ok(out)
    }

    async fn activite_de_seance(&self, etab: Uuid, seance_id: Uuid) -> Result<Uuid, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id: Option<Uuid> = sqlx::query_scalar(
            "SELECT activite_id FROM ent_per_seance WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(seance_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        id.ok_or_else(introuvable)
    }

    /// La grille hebdomadaire des inscrits d'une activité.
    pub async fn grille_soir_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        activite_id: Uuid,
    ) -> Result<Vec<GrilleLigneDto>, EntDbError> {
        self.exiger_lecture_activite(etab, actor, role, activite_id)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = activite_tx(&mut tx, etab, activite_id, false).await?;
        let l: Vec<(Uuid, Uuid, Option<Vec<i16>>)> = sqlx::query_as(
            "SELECT id, eleve_id, jours_presence FROM ent_per_inscription WHERE etablissement_id = $1 AND activite_id = $2 AND etat = 'inscrit' ORDER BY eleve_id",
        )
        .bind(etab).bind(activite_id).fetch_all(&mut *tx).await.map_err(db)?;
        let noms =
            libelles_eleves_tx(&mut tx, etab, &l.iter().map(|x| x.1).collect::<Vec<_>>()).await?;
        let mut out: Vec<GrilleLigneDto> = l
            .into_iter()
            .map(|(inscription_id, eleve_id, jours)| GrilleLigneDto {
                inscription_id,
                eleve_id,
                eleve_libelle: noms.get(&eleve_id).cloned().unwrap_or_default(),
                jours: jours.unwrap_or_else(|| a.jours.clone()),
            })
            .collect();
        out.sort_by(|a, b| {
            a.eleve_libelle
                .cmp(&b.eleve_libelle)
                .then(a.eleve_id.cmp(&b.eleve_id))
        });
        Ok(out)
    }

    /// Pose les jours d'un inscrit (parmi ceux de l'activité). Tous les jours = grille remise à « sans restriction ».
    pub async fn poser_grille_soir_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        inscription_id: Uuid,
        b: &PoserGrilleBody,
    ) -> Result<GrilleLigneDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PeriscolaireGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (activite_id, eleve_id, etat): (Uuid, Uuid, String) =
            sqlx::query_as("SELECT activite_id, eleve_id, etat FROM ent_per_inscription WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
                .bind(etab).bind(inscription_id).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        if etat == "retire" {
            return Err(conflit("Cette inscription est retirée."));
        }
        let a = activite_tx(&mut tx, etab, activite_id, false).await?;
        let mut jours = b.jours.clone();
        jours.sort_unstable();
        jours.dedup();
        if jours.is_empty() || jours.iter().any(|j| !a.jours.contains(j)) {
            return Err(invalide(
                "Choisissez au moins un jour parmi ceux de l'activité.",
            ));
        }
        let complet = a.jours.iter().all(|j| jours.contains(j));
        sqlx::query("UPDATE ent_per_inscription SET jours_presence = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(inscription_id).bind((!complet).then(|| jours.clone())).execute(&mut *tx).await.map_err(ecriture)?;
        journal_tx(
            &mut tx,
            etab,
            Some(eleve_id),
            "activite_grille",
            "Grille hebdomadaire modifiée",
            json!({ "inscription_id": inscription_id, "jours": jours }),
            actor,
        )
        .await?;
        let noms = libelles_eleves_tx(&mut tx, etab, &[eleve_id]).await?;
        tx.commit().await.map_err(db)?;
        Ok(GrilleLigneDto {
            inscription_id,
            eleve_id,
            eleve_libelle: noms.get(&eleve_id).cloned().unwrap_or_default(),
            jours,
        })
    }

    /// Exception d'un jour : `present` (reste exceptionnellement), `absent` (ne reste pas), ou retour à la grille.
    /// Signaler une absence demande la lecture (l'accueil reçoit l'appel du parent) ; ajouter un élève demande d'être
    /// responsable ou suppléant de la séance, ou un droit de gestion.
    pub async fn poser_ponctuel_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        seance_id: Uuid,
        b: &PoserPonctuelBody,
    ) -> Result<Vec<AttenduDto>, EntDbError> {
        if !matches!(b.sens.as_deref(), None | Some("present") | Some("absent")) {
            return Err(invalide("Sens inconnu."));
        }
        let activite_id = self.activite_de_seance(etab, seance_id).await?;
        if b.sens.as_deref() == Some("absent") {
            self.exiger_lecture_activite(etab, actor, role, activite_id)
                .await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Verrou de l'activité : les places d'un soir ne se dépassent pas sous concurrence.
        let a = activite_tx(&mut tx, etab, activite_id, true).await?;
        if b.sens.as_deref() != Some("absent") {
            self.exiger_responsable_ou_gestion(&mut tx, etab, actor, role, &a, Some(seance_id))
                .await?;
        }
        let (etat, jour): (String, NaiveDate) = sqlx::query_as(
            "SELECT etat, jour FROM ent_per_seance WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(seance_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if etat == "annulee" || jour < aujourdhui_tx(&mut tx, etab).await? {
            return Err(conflit("Seule une séance du jour ou à venir se modifie."));
        }
        let existe: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2)",
        )
        .bind(etab)
        .bind(b.eleve_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !existe {
            return Err(introuvable());
        }
        sqlx::query("UPDATE ent_per_ponctuel SET annule_le = now(), annule_par = $4 WHERE etablissement_id = $1 AND seance_id = $2 AND eleve_id = $3 AND annule_le IS NULL")
            .bind(etab).bind(seance_id).bind(b.eleve_id).bind(actor).execute(&mut *tx).await.map_err(ecriture)?;
        if let Some(sens) = b.sens.as_deref() {
            let attendus = attendus_tx(&mut tx, etab, seance_id).await?;
            let attendu = attendus.iter().any(|x| x.eleve_id == b.eleve_id);
            if sens == "present"
                && !attendu
                && a.places.is_some_and(|p| attendus.len() >= p as usize)
            {
                return Err(conflit("Toutes les places de ce soir sont prises."));
            }
            // Une exception qui répète la grille n'est pas écrite.
            if (sens == "present") != attendu {
                sqlx::query("INSERT INTO ent_per_ponctuel (id, etablissement_id, seance_id, eleve_id, sens, saisi_par) VALUES ($1, $2, $3, $4, $5, $6)")
                    .bind(Uuid::new_v4()).bind(etab).bind(seance_id).bind(b.eleve_id).bind(sens).bind(actor)
                    .execute(&mut *tx).await.map_err(ecriture)?;
            }
        }
        journal_tx(
            &mut tx,
            etab,
            Some(b.eleve_id),
            "activite_ponctuel",
            "Présence exceptionnelle modifiée",
            json!({ "seance_id": seance_id, "sens": b.sens }),
            actor,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.attendus_seance_for_actor(etab, actor, role, seance_id)
            .await
    }

    /// « Hors cours ce soir » : qui est attendu, présent ou parti, dans quelle activité et avec quel adulte. Droit de
    /// lecture : tout ; responsable ou suppléant sans ce droit : ses seules séances.
    pub async fn hors_cours_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        jour: Option<NaiveDate>,
    ) -> Result<HorsCoursDto, EntDbError> {
        let lecture = self
            .exiger_personnels(etab, actor, role, Action::PeriscolaireLire)
            .await;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let aujourdhui = aujourdhui_tx(&mut tx, etab).await?;
        let jour = jour.unwrap_or(aujourdhui);
        // Un responsable sans droit de lecture ne voit que les siennes, et seulement à partir d'aujourd'hui.
        let agent = match lecture {
            Ok(_) => None,
            Err(refus) => {
                let Some(a) = agent_du_compte_tx(&mut tx, etab, actor, aujourdhui)
                    .await?
                    .map(|x| x.agent_id)
                else {
                    return Err(refus);
                };
                if jour < aujourdhui {
                    return Err(refus);
                }
                Some(a)
            }
        };
        let wd = jour.weekday().number_from_monday() as i16;
        type L = (
            Uuid,
            Uuid,
            String,
            String,
            NaiveTime,
            NaiveTime,
            Option<String>,
            bool,
            bool,
            bool,
            bool,
            Option<String>,
            Option<String>,
        );
        let l: Vec<L> = sqlx::query_as(
            "WITH soir AS (
                SELECT s.id AS seance_id, s.etat, s.appel_id, a.libelle, a.nature, a.heure_debut, a.heure_fin, a.id AS activite_id,
                       coalesce(s.suppleant_agent_id, a.responsable_agent_id) AS agent_id
                  FROM ent_per_seance s
                  JOIN ent_per_activite a ON a.etablissement_id = s.etablissement_id AND a.id = s.activite_id
                 WHERE s.etablissement_id = $1 AND s.jour = $2
                   AND ($4::uuid IS NULL OR a.responsable_agent_id = $4 OR s.suppleant_agent_id = $4 OR $4 = ANY(s.renfort_agent_ids))
             ), eleves AS (
                SELECT o.seance_id, i.eleve_id, false AS ponctuel
                  FROM soir o JOIN ent_per_inscription i ON i.etablissement_id = $1 AND i.activite_id = o.activite_id AND i.etat = 'inscrit'
                 WHERE i.jours_presence IS NULL OR $3 = ANY(i.jours_presence)
                UNION
                SELECT p.seance_id, p.eleve_id, true FROM soir o
                  JOIN ent_per_ponctuel p ON p.etablissement_id = $1 AND p.seance_id = o.seance_id AND p.sens = 'present' AND p.annule_le IS NULL
             )
             SELECT e.eleve_id, o.seance_id, o.libelle, o.nature, o.heure_debut, o.heure_fin,
                    nullif(btrim(coalesce(pe.prenom, '') || ' ' || coalesce(pe.nom, '')), ''),
                    bool_or(e.ponctuel),
                    EXISTS (SELECT 1 FROM ent_per_remise r WHERE r.etablissement_id = $1 AND r.seance_id = o.seance_id AND r.eleve_id = e.eleve_id),
                    o.etat = 'annulee',
                    EXISTS (SELECT 1 FROM ent_per_ponctuel p WHERE p.etablissement_id = $1 AND p.seance_id = o.seance_id AND p.eleve_id = e.eleve_id
                               AND p.sens = 'absent' AND p.annule_le IS NULL),
                    coalesce(
                      (SELECT pr.statut FROM ent_per_presence pr WHERE pr.etablissement_id = $1 AND pr.seance_id = o.seance_id AND pr.eleve_id = e.eleve_id),
                      (SELECT al.etat FROM ent_appel ap JOIN ent_appel_ligne al ON al.etablissement_id = ap.etablissement_id AND al.appel_id = ap.id
                        WHERE ap.etablissement_id = $1 AND ap.id = o.appel_id AND ap.etat = 'valide' AND al.eleve_id = e.eleve_id)),
                    (SELECT d.mode FROM ent_per_depart d WHERE d.etablissement_id = $1 AND d.seance_id = o.seance_id AND d.eleve_id = e.eleve_id)
               FROM eleves e
               JOIN soir o ON o.seance_id = e.seance_id
          LEFT JOIN ent_agent ag ON ag.etablissement_id = $1 AND ag.id = o.agent_id
          LEFT JOIN ent_personne pe ON pe.etablissement_id = $1 AND pe.id = ag.personne_id
           GROUP BY e.eleve_id, o.seance_id, o.libelle, o.nature, o.heure_debut, o.heure_fin, o.etat, o.appel_id, pe.prenom, pe.nom",
        )
        .bind(etab).bind(jour).bind(wd).bind(agent).fetch_all(&mut *tx).await.map_err(db)?;
        let noms =
            libelles_eleves_tx(&mut tx, etab, &l.iter().map(|x| x.0).collect::<Vec<_>>()).await?;
        let mut annonces = crate::periscolaire_annonces::annonces_tx(
            &mut tx,
            etab,
            &l.iter().map(|x| x.1).collect::<Vec<_>>(),
        )
        .await?;
        let mut lignes: Vec<HorsCoursLigneDto> = l
            .into_iter()
            .map(
                |(
                    eleve_id,
                    seance_id,
                    activite_libelle,
                    nature,
                    heure_debut,
                    heure_fin,
                    encadrant,
                    ponctuel,
                    remis,
                    annulee,
                    absent,
                    statut,
                    parti,
                )| HorsCoursLigneDto {
                    eleve_id,
                    eleve_libelle: noms.get(&eleve_id).cloned().unwrap_or_default(),
                    seance_id,
                    activite_libelle,
                    nature,
                    heure_debut,
                    heure_fin,
                    encadrant,
                    ponctuel,
                    annonce: annonces.remove(&(seance_id, eleve_id)),
                    situation: situation(
                        remis,
                        annulee,
                        absent,
                        statut.as_deref(),
                        parti.as_deref(),
                    )
                    .to_string(),
                },
            )
            .collect();
        lignes.sort_by(|a, b| {
            (&a.eleve_libelle, a.heure_debut, a.eleve_id).cmp(&(
                &b.eleve_libelle,
                b.heure_debut,
                b.eleve_id,
            ))
        });
        Ok(HorsCoursDto { jour, lignes })
    }
}

#[cfg(test)]
mod tests {
    use super::situation;

    #[test]
    fn la_remise_prime_puis_l_annulation_puis_l_exception_puis_l_appel() {
        assert_eq!(situation(true, true, true, Some("present"), None), "remis");
        assert_eq!(situation(false, true, false, None, None), "annulee");
        assert_eq!(
            situation(false, false, true, Some("absent"), None),
            "ne_reste_pas"
        );
        assert_eq!(
            situation(false, false, false, Some("retard"), None),
            "present"
        );
        assert_eq!(
            situation(false, false, false, Some("excuse"), None),
            "excuse"
        );
        assert_eq!(situation(false, false, false, None, None), "attendu");
    }
}
