//! Socle 38, suite du lot EX2 (`38_EXAMENS.md` §7.3, §7.4 ; EXA-126 à 132, CEX-24 à 26).
//!
//! - **Salles réquisitionnées** : les salles d'une épreuve sont rendues indisponibles (socle 5, motif « examen »), puis les
//!   cours qui s'y tenaient sont déplacés d'un geste vers une salle libre assez grande (socle 10) ; ce qui ne trouve pas
//!   de salle reste listé, à traiter à la main.
//! - **Calendrier publié** (EXA-129) : élèves et titulaires voient les épreuves de l'élève, les personnels toutes les
//!   épreuves ; ensuite un report prévient les seuls candidats touchés.
//! - **Conflits** (EXA-132) : sortie, stage ou exclusion d'un candidat, sortie d'un surveillant. Signalés, jamais résolus seuls.

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use serde::Serialize;
use uuid::Uuid;

use crate::edt_modif::{ChangementSeance, CmdModifierSeance};
use crate::notif_modules::{comptes_convoques, notifier_comptes, Avis};
use crate::ref_commun::{db, Acteur};
use crate::sante_s1::introuvable;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

#[derive(Debug, Clone, Serialize)]
pub struct Requisition {
    /// Salles nouvellement rendues indisponibles (0 si c'était déjà fait).
    pub salles: usize,
    pub cours_deplaces: usize,
    /// Cours sans salle libre assez grande : à traiter à la main.
    pub cours_sans_salle: usize,
    /// Déplacements refusés par l'emploi du temps (droit, contrainte) : à traiter à la main.
    pub cours_refuses: usize,
}

/// Un cours qui se tient dans une salle de l'épreuve, et la salle qui lui est proposée.
#[derive(Debug, Clone, Serialize)]
pub struct CoursADeplacer {
    pub seance_id: Uuid,
    pub jour: NaiveDate,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub classe: String,
    pub matiere: String,
    pub salle_actuelle: String,
    /// Vide : aucune salle libre assez grande, à déplacer à la main.
    pub salle_proposee: Option<String>,
    #[serde(skip)]
    pub salle_proposee_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct EpreuveCalendrier {
    pub epreuve_id: Uuid,
    pub session: String,
    pub libelle: String,
    pub debut: DateTime<Utc>,
    pub duree_minutes: i16,
    pub materiel: Option<String>,
    /// L'élève candidat, pour sa famille ; vide pour un personnel.
    pub eleve_id: Option<Uuid>,
    pub eleve: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Conflit {
    pub epreuve_id: Uuid,
    pub epreuve: String,
    pub debut: DateTime<Utc>,
    pub personne: String,
    /// `sortie`, `stage`, `exclusion` ou `surveillant_en_sortie`.
    pub nature: String,
    /// Titre de la sortie ; vide sinon (aucun motif disciplinaire).
    pub detail: Option<String>,
}

fn refus(m: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Conflit, m)
}

/// Lève les réservations de salles qui ne correspondent plus à l'épreuve (salle retirée, horaire changé).
pub(crate) async fn lever_reservations_perimees(conn: &mut sqlx::PgConnection, etab: Uuid, epreuve: Uuid, acteur: Uuid) -> Result<(), EntDbError> {
    sqlx::query(
        "UPDATE ent_salle_indisponibilite i SET annulee_le = now(), annulee_par = $3
          WHERE i.etablissement_id = $1 AND i.evenement_ref = $2 AND i.annulee_le IS NULL
            AND NOT EXISTS (SELECT 1 FROM ent_exa_salle s JOIN ent_exa_epreuve e
                    ON e.etablissement_id = s.etablissement_id AND e.id = s.epreuve_id
                  WHERE s.etablissement_id = $1 AND s.epreuve_id = $2 AND s.salle_id = i.salle_id
                    AND i.du = e.debut AND i.au = s.fin_prevue)")
        .bind(etab).bind(epreuve).bind(acteur).execute(conn).await.map_err(db)?;
    Ok(())
}

/// Prévient les candidats d'une épreuve (et leurs titulaires) que le calendrier publié la concernant a changé.
pub(crate) async fn avis_report(conn: &mut sqlx::PgConnection, etab: Uuid, epreuve: Uuid) -> Result<(), EntDbError> {
    let lignes: Vec<(Uuid, DateTime<Utc>, i16)> = sqlx::query_as(
        "SELECT c.eleve_id, e.debut, e.duree_minutes FROM ent_exa_candidat c
           JOIN ent_exa_epreuve e ON e.etablissement_id = c.etablissement_id AND e.id = c.epreuve_id AND e.etat = 'prevue'
           JOIN ent_exa_session s ON s.etablissement_id = e.etablissement_id AND s.id = e.session_id
          WHERE c.etablissement_id = $1 AND c.epreuve_id = $2 AND c.retire_le IS NULL AND c.statut = 'inscrit'
            AND s.calendrier_publie_le IS NOT NULL")
        .bind(etab).bind(epreuve).fetch_all(&mut *conn).await.map_err(db)?;
    for (eleve, debut, duree) in lignes {
        let comptes = comptes_convoques(conn, etab, eleve).await?;
        if comptes.is_empty() {
            continue;
        }
        let avis = Avis {
            etablissement_id: etab,
            kind: "examens.calendrier_maj",
            titre: "Calendrier des épreuves modifié",
            corps: "Une épreuve a changé de date, d'heure ou de durée : le calendrier à jour se lit dans ScolIA.",
            eleve_id: Some(eleve),
            objet_id: epreuve,
            cle: format!("exa:report:{epreuve}:{eleve}:{}:{duree}", debut.timestamp()),
        };
        notifier_comptes(conn, &avis, &comptes).await?;
    }
    Ok(())
}

impl PgEnt {
    /// Publie (une fois) le calendrier d'une session planifiée et prévient élèves, titulaires et surveillants.
    /// Rend le nombre d'élèves annoncés.
    pub async fn examens_calendrier_publier_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, session: Uuid) -> Result<usize, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ligne: Option<(String, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT etat, calendrier_publie_le FROM ent_exa_session WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE")
            .bind(etab).bind(session).fetch_optional(&mut *tx).await.map_err(db)?;
        let (etat, deja) = ligne.ok_or_else(introuvable)?;
        if etat != "planifiee" {
            return Err(refus("Le calendrier se publie pour une session planifiée."));
        }
        if deja.is_some() {
            return Err(refus("Ce calendrier est déjà publié."));
        }
        sqlx::query("UPDATE ent_exa_session SET calendrier_publie_le = now(), calendrier_publie_par = $3, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(session).bind(acteur).execute(&mut *tx).await.map_err(db)?;
        let eleves: Vec<Uuid> = sqlx::query_scalar(
            "SELECT DISTINCT c.eleve_id FROM ent_exa_candidat c
               JOIN ent_exa_epreuve e ON e.etablissement_id = c.etablissement_id AND e.id = c.epreuve_id AND e.etat = 'prevue'
              WHERE c.etablissement_id = $1 AND e.session_id = $2 AND c.retire_le IS NULL AND c.statut = 'inscrit' ORDER BY 1")
            .bind(etab).bind(session).fetch_all(&mut *tx).await.map_err(db)?;
        for eleve in &eleves {
            let comptes = comptes_convoques(&mut tx, etab, *eleve).await?;
            if comptes.is_empty() {
                continue;
            }
            let avis = Avis {
                etablissement_id: etab,
                kind: "examens.calendrier_publie",
                titre: "Calendrier des épreuves publié",
                corps: "Les dates et heures des épreuves se lisent dans ScolIA ; la salle arrivera avec la convocation.",
                eleve_id: Some(*eleve),
                objet_id: session,
                cle: format!("exa:calendrier:{session}:{eleve}"),
            };
            notifier_comptes(&mut tx, &avis, &comptes).await?;
        }
        let surveillants: Vec<Uuid> = sqlx::query_scalar(
            "SELECT DISTINCT v.user_id FROM ent_exa_surveillance v
               JOIN ent_exa_salle s ON s.etablissement_id = v.etablissement_id AND s.id = v.salle_epreuve_id
               JOIN ent_exa_epreuve e ON e.etablissement_id = s.etablissement_id AND e.id = s.epreuve_id AND e.etat = 'prevue'
              WHERE v.etablissement_id = $1 AND e.session_id = $2")
            .bind(etab).bind(session).fetch_all(&mut *tx).await.map_err(db)?;
        if !surveillants.is_empty() {
            let avis = Avis {
                etablissement_id: etab,
                kind: "examens.calendrier_publie",
                titre: "Calendrier des épreuves publié",
                corps: "Vous surveillez dans cette session : vos créneaux se lisent dans ScolIA.",
                eleve_id: None,
                objet_id: session,
                cle: format!("exa:calendrier:{session}:surveillants"),
            };
            notifier_comptes(&mut tx, &avis, &surveillants).await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(eleves.len())
    }

    /// Les épreuves à venir des sessions publiées : celles de l'élève ou des enfants du titulaire ; toutes pour un personnel.
    pub async fn examens_mes_epreuves_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<Vec<EpreuveCalendrier>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleves: Option<Vec<Uuid>> = match ent_auth::Role::parse(role) {
            Some(ent_auth::Role::Parent) => Some(crate::examens_ex6::eleves_convoques_du_titulaire(&mut tx, etab, acteur).await?),
            Some(ent_auth::Role::Eleve) => Some(sqlx::query_scalar("SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2")
                .bind(etab).bind(acteur).fetch_all(&mut *tx).await.map_err(db)?),
            Some(_) => {
                crate::examens_ex4::personnel(&mut tx, etab, acteur).await?;
                None
            }
            None => return Err(EntDbError::Forbidden),
        };
        let liste = match eleves {
            Some(ids) => sqlx::query_as::<_, EpreuveCalendrier>(
                "SELECT e.id AS epreuve_id, s.titre AS session, e.libelle, e.debut, e.duree_minutes, e.materiel,
                        c.eleve_id, m.prenom AS eleve
                   FROM ent_exa_candidat c
                   JOIN ent_exa_epreuve e ON e.etablissement_id = c.etablissement_id AND e.id = c.epreuve_id AND e.etat = 'prevue'
                   JOIN ent_exa_session s ON s.etablissement_id = e.etablissement_id AND s.id = e.session_id
                        AND s.calendrier_publie_le IS NOT NULL AND s.etat = 'planifiee'
                   JOIN ent_eleve m ON m.etablissement_id = c.etablissement_id AND m.id = c.eleve_id
                  WHERE c.etablissement_id = $1 AND c.eleve_id = ANY($2) AND c.retire_le IS NULL AND c.statut = 'inscrit'
                    AND e.debut >= now() - interval '1 day'
                  ORDER BY e.debut, e.id, c.eleve_id LIMIT 300")
                .bind(etab).bind(ids).fetch_all(&mut *tx).await.map_err(db)?,
            None => sqlx::query_as::<_, EpreuveCalendrier>(
                "SELECT e.id AS epreuve_id, s.titre AS session, e.libelle, e.debut, e.duree_minutes, e.materiel,
                        NULL::uuid AS eleve_id, NULL::text AS eleve
                   FROM ent_exa_epreuve e
                   JOIN ent_exa_session s ON s.etablissement_id = e.etablissement_id AND s.id = e.session_id
                        AND s.calendrier_publie_le IS NOT NULL AND s.etat = 'planifiee'
                  WHERE e.etablissement_id = $1 AND e.etat = 'prevue' AND e.debut >= now() - interval '1 day'
                  ORDER BY e.debut, e.id LIMIT 300")
                .bind(etab).fetch_all(&mut *tx).await.map_err(db)?,
        };
        tx.commit().await.map_err(db)?;
        Ok(liste)
    }

    /// EXA-132 : ce qui empêcherait un candidat ou un surveillant d'être là.
    pub async fn examens_conflits_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, session: Uuid) -> Result<Vec<Conflit>, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("SELECT 1 FROM ent_exa_session WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(session).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        // EXA-132 : un conseil de classe n'a pas de durée enregistrée, on compte une heure et demie.
        let requete = format!(
            "WITH ep AS (
                SELECT id, libelle, debut, debut + make_interval(mins => duree_minutes) AS fin,
                       ent_aujourdhui_etab($1, debut) AS jour
                  FROM ent_exa_epreuve WHERE etablissement_id = $1 AND session_id = $2 AND etat = 'prevue'),
             cand AS (
                SELECT ep.*, c.eleve_id, m.nom || ' ' || m.prenom AS personne
                  FROM ep
                  JOIN ent_exa_candidat c ON c.etablissement_id = $1 AND c.epreuve_id = ep.id
                       AND c.retire_le IS NULL AND c.statut = 'inscrit'
                  JOIN ent_eleve m ON m.etablissement_id = $1 AND m.id = c.eleve_id),
             sorties AS (
                SELECT id, titre, debut, fin FROM ent_sortie
                 WHERE etablissement_id = $1 AND etat NOT IN ('brouillon', 'refusee', 'annulee'))
             SELECT c.id, c.libelle, c.debut, c.eleve_id, c.personne, 'sortie' AS nature, s.titre AS detail
               FROM cand c
               JOIN ent_sortie_participant p ON p.etablissement_id = $1 AND p.eleve_id = c.eleve_id
                    AND p.etat NOT IN ('propose', 'liste_attente', 'desiste', 'retire', 'exclu_disciplinaire')
               JOIN sorties s ON s.id = p.sortie_id AND s.debut < c.fin AND s.fin > c.debut
             UNION
             SELECT c.id, c.libelle, c.debut, c.eleve_id, c.personne, 'stage', NULL
               FROM cand c
              WHERE EXISTS (SELECT 1 FROM ent_stage t WHERE t.etablissement_id = $1 AND t.eleve_id = c.eleve_id
                              AND c.jour BETWEEN t.du AND t.au
                              AND t.etat NOT IN ('recherche', 'interrompu', 'rompu', 'annule'))
             UNION
             SELECT c.id, c.libelle, c.debut, c.eleve_id, c.personne, 'exclusion', NULL
               FROM cand c
              WHERE EXISTS (SELECT 1 FROM ent_dis_sanction d WHERE d.etablissement_id = $1 AND d.eleve_id = c.eleve_id
                              AND d.categorie = 'exclusion_etablissement' AND d.etat IN ('prononcee', 'notifiee')
                              AND d.sursis <> 'total' AND c.jour BETWEEN d.debut AND d.fin)
                 OR EXISTS (SELECT 1 FROM ent_dis_mesure_conservatoire k WHERE k.etablissement_id = $1
                              AND k.eleve_id = c.eleve_id AND k.levee_le IS NULL AND c.jour BETWEEN k.debut AND k.fin)
             UNION
             SELECT ep.id, ep.libelle, ep.debut, NULL, coalesce(u.display_name, u.email), 'surveillant_en_sortie', s.titre
               FROM ep
               JOIN ent_exa_salle sa ON sa.etablissement_id = $1 AND sa.epreuve_id = ep.id
               JOIN ent_exa_surveillance v ON v.etablissement_id = $1 AND v.salle_epreuve_id = sa.id
               JOIN ent_user u ON u.id = v.user_id
               JOIN ent_personne pe ON pe.etablissement_id = $1 AND pe.user_id = v.user_id
               JOIN ent_sortie_encadrant en ON en.etablissement_id = $1 AND en.personne_id = pe.id
               JOIN sorties s ON s.id = en.sortie_id AND s.debut < ep.fin AND s.fin > ep.debut
             UNION
             SELECT ep.id, ep.libelle, ep.debut, NULL, coalesce(u.display_name, u.email), 'surveillant_en_conseil',
                    k.classe || ' · ' || k.periode_libelle
               FROM ep
               JOIN ent_exa_salle sa ON sa.etablissement_id = $1 AND sa.epreuve_id = ep.id
               JOIN ent_exa_surveillance v ON v.etablissement_id = $1 AND v.salle_epreuve_id = sa.id
               JOIN ent_user u ON u.id = v.user_id
               JOIN ent_conseil_classe k ON k.etablissement_id = $1 AND k.statut = 'planifie' AND k.jour = ep.jour
                    AND ((k.jour + k.heure) AT TIME ZONE {tz}) < ep.fin
                    AND ((k.jour + k.heure) AT TIME ZONE {tz}) + interval '90 minutes' > ep.debut
                    AND (k.president_user_id = v.user_id OR EXISTS (
                          SELECT 1 FROM ent_service_enseignement g WHERE g.etablissement_id = $1
                             AND g.prof_user_id = v.user_id AND g.classe_id = k.classe_id))
             ORDER BY 3, 5, 6 LIMIT 500",
            tz = crate::agenda::tz_sql("$1")
        );
        let lignes: Vec<(Uuid, String, DateTime<Utc>, Option<Uuid>, String, String, Option<String>)> = sqlx::query_as(&requete)
            .bind(etab).bind(session).fetch_all(&mut *tx).await.map_err(db)?;
        let mut v = Vec::with_capacity(lignes.len());
        for (epreuve_id, epreuve, debut, eleve, personne, nature, detail) in lignes {
            if let Some(e) = eleve {
                if self.eleve_cache_au_tiers_conn(&mut tx, etab, acteur, role, e).await? {
                    continue;
                }
            }
            v.push(Conflit { epreuve_id, epreuve, debut, personne, nature, detail });
        }
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Ce que ferait la réservation : les cours à déplacer et la salle proposée pour chacun. Rien n'est écrit.
    pub async fn examens_requisition_apercu_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, epreuve: Uuid) -> Result<Vec<CoursADeplacer>, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        self.examens_plan_deplacements(etab, epreuve).await
    }

    /// Réserve les salles d'une épreuve puis, si demandé, déplace les cours qui s'y tenaient. Rejouable.
    pub async fn examens_salles_requisitionner_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, epreuve: Uuid, deplacer: bool) -> Result<Requisition, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let libelle: String = sqlx::query_scalar("SELECT libelle FROM ent_exa_epreuve WHERE etablissement_id = $1 AND id = $2 AND etat = 'prevue'")
            .bind(etab).bind(epreuve).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        lever_reservations_perimees(&mut tx, etab, epreuve, acteur).await?;
        let a_reserver: Vec<(Uuid, DateTime<Utc>, DateTime<Utc>)> = sqlx::query_as(
            "SELECT s.salle_id, e.debut, s.fin_prevue FROM ent_exa_salle s
               JOIN ent_exa_epreuve e ON e.etablissement_id = s.etablissement_id AND e.id = s.epreuve_id
              WHERE s.etablissement_id = $1 AND s.epreuve_id = $2
                AND NOT EXISTS (SELECT 1 FROM ent_salle_indisponibilite i WHERE i.etablissement_id = $1
                        AND i.evenement_ref = $2 AND i.annulee_le IS NULL AND i.salle_id = s.salle_id)
              ORDER BY s.fin_prevue, s.salle_id")
            .bind(etab).bind(epreuve).fetch_all(&mut *tx).await.map_err(db)?;
        let total: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_exa_salle WHERE etablissement_id = $1 AND epreuve_id = $2")
            .bind(etab).bind(epreuve).fetch_one(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        if total == 0 {
            return Err(refus("Cette épreuve n'a pas encore de salle."));
        }
        let a = Acteur { etablissement_id: etab, user_id: acteur, role };
        let nouvelles = a_reserver.len();
        let mut lots: std::collections::BTreeMap<(DateTime<Utc>, DateTime<Utc>), Vec<Uuid>> = Default::default();
        for (salle, du, au) in a_reserver {
            lots.entry((du, au)).or_default().push(salle);
        }
        let motif = format!("Examen : {}", libelle.chars().take(280).collect::<String>());
        for ((du, au), salles) in lots {
            self.structure_indisponibilite_lot(&a, salles, du, au, "examen", Some(&motif), Some(epreuve)).await?;
        }
        let (mut deplaces, mut sans_salle, mut refuses) = (0, 0, 0);
        let plan = if deplacer { self.examens_plan_deplacements(etab, epreuve).await? } else { Vec::new() };
        for cours in plan {
            let Some(salle) = cours.salle_proposee_id else {
                sans_salle += 1;
                continue;
            };
            let cmd = CmdModifierSeance {
                seance_id: Some(cours.seance_id),
                changement: ChangementSeance::ChangementLieu { lieu_id: salle },
                motif_public_code: "examen".into(),
                motif_public: None,
                motif_interne: None,
                origine: None,
                origine_ref: Some(epreuve),
                cle: None,
                forcer: None,
                apercu: false,
            };
            match self.edt_modifier_seance(&a, &cmd).await {
                Ok(m) if m.applique => deplaces += 1,
                Ok(_) => refuses += 1,
                Err(e) => {
                    tracing::warn!(%etab, seance = %cours.seance_id, erreur = %e, "déplacement d'un cours pour un examen");
                    refuses += 1;
                }
            }
        }
        Ok(Requisition { salles: nouvelles, cours_deplaces: deplaces, cours_sans_salle: sans_salle, cours_refuses: refuses })
    }

    /// Les cours à déplacer et une salle proposée à chacun, sans proposer deux fois la même salle au même moment.
    async fn examens_plan_deplacements(&self, etab: Uuid, epreuve: Uuid) -> Result<Vec<CoursADeplacer>, EntDbError> {
        let mut plan: Vec<CoursADeplacer> = Vec::new();
        for seance in self.examens_cours_en_salle_requisitionnee(etab, epreuve).await? {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let (jour, de, a, classe, matiere, salle): (NaiveDate, NaiveTime, NaiveTime, String, String, String) = sqlx::query_as(
                "SELECT se.jour, se.heure_debut, se.heure_fin, se.classe, se.matiere_libelle,
                        COALESCE((SELECT string_agg(r.libelle, ', ' ORDER BY r.libelle) FROM ent_edt_seance_lieu l
                                    JOIN ent_salle r ON r.etablissement_id = l.etablissement_id AND r.id = l.lieu_id
                                   WHERE l.etablissement_id = $1 AND l.seance_id = se.id), '')
                   FROM ent_edt_seance se WHERE se.etablissement_id = $1 AND se.id = $2")
                .bind(etab).bind(seance).fetch_one(&mut *tx).await.map_err(db)?;
            tx.commit().await.map_err(db)?;
            let prises: Vec<Uuid> = plan.iter()
                .filter(|c| c.jour == jour && c.heure_debut < a && c.heure_fin > de)
                .filter_map(|c| c.salle_proposee_id)
                .collect();
            let libre = self.examens_salle_libre(etab, seance, &prises).await?;
            plan.push(CoursADeplacer {
                seance_id: seance, jour, heure_debut: de, heure_fin: a, classe, matiere, salle_actuelle: salle,
                salle_proposee: libre.as_ref().map(|l| l.1.clone()), salle_proposee_id: libre.map(|l| l.0),
            });
        }
        plan.sort_by(|x, y| (x.jour, x.heure_debut, &x.classe).cmp(&(y.jour, y.heure_debut, &y.classe)));
        Ok(plan)
    }

    /// Cours prévus, pas entièrement composés de candidats, dans une salle de l'épreuve pendant son créneau.
    async fn examens_cours_en_salle_requisitionnee(&self, etab: Uuid, epreuve: Uuid) -> Result<Vec<Uuid>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_scalar(
            "WITH cand AS (SELECT eleve_id FROM ent_exa_candidat
                            WHERE etablissement_id = $1 AND epreuve_id = $2 AND retire_le IS NULL AND statut = 'inscrit')
             SELECT DISTINCT se.id
               FROM ent_exa_salle s
               JOIN ent_exa_epreuve e ON e.etablissement_id = s.etablissement_id AND e.id = s.epreuve_id
               CROSS JOIN LATERAL (SELECT COALESCE((SELECT fuseau FROM ent_etablissement_parametre WHERE etablissement_id = $1),
                                                   'Europe/Paris') AS f) fz
               JOIN ent_edt_seance_lieu l ON l.etablissement_id = $1 AND l.lieu_id = s.salle_id
               JOIN ent_edt_seance se ON se.etablissement_id = $1 AND se.id = l.seance_id AND se.statut = 'prevue'
                    AND se.jour = (e.debut AT TIME ZONE fz.f)::date
                    AND se.heure_debut < (s.fin_prevue AT TIME ZONE fz.f)::time
                    AND se.heure_fin > (e.debut AT TIME ZONE fz.f)::time
               JOIN ent_edt_creneau cr ON cr.etablissement_id = se.etablissement_id AND cr.id = se.creneau_id
              WHERE s.etablissement_id = $1 AND s.epreuve_id = $2
                AND EXISTS (SELECT 1 FROM ent_affectation a
                             WHERE a.etablissement_id = $1 AND a.date_debut <= se.jour
                               AND (a.date_fin IS NULL OR a.date_fin >= se.jour)
                               AND a.eleve_id NOT IN (SELECT eleve_id FROM cand)
                               AND (a.groupe_id = cr.groupe_id OR (cr.groupe_id IS NULL AND a.classe_id IN
                                    (SELECT id FROM ent_classe WHERE etablissement_id = $1 AND code = se.classe))))")
            .bind(etab).bind(epreuve).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// La plus petite salle active qui contient la classe, sans cours ni indisponibilité à ce créneau, hors examen.
    async fn examens_salle_libre(&self, etab: Uuid, seance: Uuid, prises: &[Uuid]) -> Result<Option<(Uuid, String)>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as(
            "WITH se AS (
                SELECT se.jour, se.heure_debut, se.heure_fin, se.classe, cr.groupe_id,
                       (se.jour + se.heure_debut) AT TIME ZONE fz.f AS du, (se.jour + se.heure_fin) AT TIME ZONE fz.f AS au
                  FROM ent_edt_seance se
                  JOIN ent_edt_creneau cr ON cr.etablissement_id = se.etablissement_id AND cr.id = se.creneau_id
                  CROSS JOIN LATERAL (SELECT COALESCE((SELECT fuseau FROM ent_etablissement_parametre WHERE etablissement_id = $1),
                                                      'Europe/Paris') AS f) fz
                 WHERE se.etablissement_id = $1 AND se.id = $2),
             effectif AS (
                SELECT count(DISTINCT a.eleve_id) AS n FROM se JOIN ent_affectation a ON a.etablissement_id = $1
                     AND a.date_debut <= se.jour AND (a.date_fin IS NULL OR a.date_fin >= se.jour)
                     AND (a.groupe_id = se.groupe_id OR (se.groupe_id IS NULL AND a.classe_id IN
                          (SELECT id FROM ent_classe WHERE etablissement_id = $1 AND code = se.classe))))
             SELECT r.id, r.libelle FROM ent_salle r, se, effectif
              WHERE r.etablissement_id = $1 AND r.actif AND r.capacite >= effectif.n AND NOT (r.id = ANY($3))
                AND NOT EXISTS (SELECT 1 FROM ent_salle_indisponibilite i WHERE i.etablissement_id = $1
                        AND i.salle_id = r.id AND i.annulee_le IS NULL AND i.du < se.au AND i.au > se.du)
                AND NOT EXISTS (SELECT 1 FROM ent_edt_seance_lieu l
                        JOIN ent_edt_seance o ON o.etablissement_id = $1 AND o.id = l.seance_id AND o.statut = 'prevue'
                       WHERE l.etablissement_id = $1 AND l.lieu_id = r.id AND o.jour = se.jour
                         AND o.heure_debut < se.heure_fin AND o.heure_fin > se.heure_debut)
                AND NOT EXISTS (SELECT 1 FROM ent_exa_salle x
                        JOIN ent_exa_epreuve e ON e.etablissement_id = x.etablissement_id AND e.id = x.epreuve_id AND e.etat = 'prevue'
                       WHERE x.etablissement_id = $1 AND x.salle_id = r.id AND e.debut < se.au AND x.fin_prevue > se.du)
              ORDER BY r.capacite, r.code LIMIT 1")
            .bind(etab).bind(seance).bind(prises).fetch_optional(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }
}
