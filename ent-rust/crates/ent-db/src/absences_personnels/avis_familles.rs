//! Socle 15 : prévenir les familles qui avaient un rendez-vous avec la personne absente. Le message est
//! **préparé** (sans aucun motif), relu puis envoyé par une personne ; chaque compte n'est prévenu qu'une
//! fois par absence. Les engagements « maintenus » et les rendez-vous confidentiels sont exclus.

use super::*;
use crate::notifications::{notifier_personne, EnvoiAPlanifier};

const KIND: &str = "absence_rendez_vous";

/// Remplacé, pour chaque famille, par la date de son propre rendez-vous : la période de l'absence n'est pas dite.
const JOUR: &str = "{jour}";

struct Cibles {
    /// Compte et jours de ses rendez-vous encore à venir.
    nouvelles: Vec<(Uuid, Vec<chrono::NaiveDate>)>,
    deja: i64,
    confidentiels: i64,
}

impl PgEnt {
    async fn avis_exiger(&self, etab: Uuid, actor: Uuid, role: &str) -> Result<(), EntDbError> {
        if self
            .a_droit_abs(etab, actor, role, Action::PersonnelsAbsencesValider)
            .await?
            || self
                .a_droit_abs(etab, actor, role, Action::EdtGerer)
                .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    async fn avis_cibles(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        absence_id: Uuid,
        engagements: &[EngagementTouche],
    ) -> Result<Cibles, EntDbError> {
        let refs = |genre: &str| -> Vec<Uuid> {
            engagements
                .iter()
                .filter(|e| e.genre == genre && !e.maintenu)
                .map(|e| e.reference_id)
                .collect()
        };
        let rencontres = refs("rencontre");
        let rdv = refs("rendez_vous");
        // Rencontres : les comptes ayant réservé un créneau de cet agent pendant l'absence, avec un lien
        // « rendez-vous » toujours en vigueur avec l'enfant.
        // Rendez-vous : les responsables et l'élève participants (jamais « informés seulement »).
        let tz = crate::agenda::tz_sql("$1");
        let comptes: Vec<(Uuid, Vec<chrono::NaiveDate>)> = sqlx::query_as(&format!(
            "SELECT t.user_id, array_agg(DISTINCT (t.debut AT TIME ZONE {tz})::date ORDER BY (t.debut AT TIME ZONE {tz})::date)
               FROM (
             SELECT c.reserve_par_user_id AS user_id, c.debut
               FROM ent_absp_absence a
               JOIN ent_agent ag ON ag.etablissement_id = a.etablissement_id AND ag.id = a.agent_id
               JOIN ent_personne p ON p.etablissement_id = ag.etablissement_id AND p.id = ag.personne_id
               JOIN ent_creneau_rdv c ON c.etablissement_id = a.etablissement_id AND c.enseignant_user_id = p.user_id
               JOIN ent_eleve_lien_rendez_vous l ON l.etablissement_id = c.etablissement_id
                    AND l.user_id = c.reserve_par_user_id AND l.eleve_id = c.eleve_id AND l.autorite_parentale
              WHERE a.etablissement_id = $1 AND a.id = $2 AND c.statut = 'reserve' AND c.rencontre_id = ANY($3) AND c.debut > now()
                AND EXISTS (SELECT 1 FROM ent_absp_plage g
                             WHERE g.etablissement_id = $1 AND g.absence_id = $2 AND g.retiree_le IS NULL
                               AND g.debut < c.fin AND g.fin > c.debut)
             UNION
             SELECT x.user_id, d.debut
               FROM ent_agenda_rdv d
               JOIN ent_agenda_rdv_participant x ON x.etablissement_id = d.etablissement_id AND x.rdv_id = d.id
              WHERE d.etablissement_id = $1 AND d.id = ANY($4) AND NOT d.restreint AND d.debut > now()
                AND x.retire_le IS NULL AND NOT x.informe_seulement AND x.user_id <> d.hote_user_id
                AND (x.role = 'eleve' OR (x.role = 'responsable' AND EXISTS (
                        SELECT 1 FROM ent_eleve_lien_rubrique k
                         WHERE k.rubrique = 'rendez_vous' AND k.etablissement_id = $1 AND k.user_id = x.user_id
                           AND k.eleve_id = d.eleve_id AND k.autorite_parentale)))
             ) t GROUP BY t.user_id ORDER BY t.user_id"
        ))
        .bind(etab)
        .bind(absence_id)
        .bind(&rencontres)
        .bind(&rdv)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let prevenus: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT user_id FROM ent_absp_avis_famille WHERE etablissement_id = $1 AND absence_id = $2",
        )
        .bind(etab)
        .bind(absence_id)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let prevenus: HashSet<Uuid> = prevenus.into_iter().map(|x| x.0).collect();
        let confidentiels: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_agenda_rdv WHERE etablissement_id = $1 AND id = ANY($2) AND restreint",
        )
        .bind(etab)
        .bind(&rdv)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        let nouvelles = comptes
            .into_iter()
            .filter(|c| !prevenus.contains(&c.0))
            .collect();
        Ok(Cibles {
            nouvelles,
            deja: prevenus.len() as i64,
            confidentiels,
        })
    }

    /// Texte proposé : le nom et la date du rendez-vous, jamais la nature, le motif ni la durée de l'absence.
    async fn avis_texte(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        absence_id: Uuid,
    ) -> Result<(String, String), EntDbError> {
        let nom: String = sqlx::query_scalar(
            "SELECT trim(concat_ws(' ', p.prenom, p.nom))
               FROM ent_absp_absence a
               JOIN ent_agent ag ON ag.etablissement_id = a.etablissement_id AND ag.id = a.agent_id
               JOIN ent_personne p ON p.etablissement_id = ag.etablissement_id AND p.id = ag.personne_id
              WHERE a.etablissement_id = $1 AND a.id = $2",
        )
        .bind(etab)
        .bind(absence_id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        Ok((
            "Votre rendez-vous ne pourra pas avoir lieu".to_string(),
            format!(
                "Bonjour,\n\n{nom} ne pourra pas assurer le rendez-vous prévu le {JOUR}. Nous reviendrons vers vous \
                 pour un nouveau créneau.\n\nMerci de votre compréhension."
            ),
        ))
    }

    /// Ce qui serait envoyé, et à combien de comptes. Rien n'est écrit.
    pub async fn avis_familles_absence_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        absence_id: Uuid,
    ) -> Result<AvisFamillesApercu, EntDbError> {
        self.avis_exiger(etab, actor, role).await?;
        let engagements = self
            .engagements_absence_for_actor(etab, actor, role, absence_id)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let c = self
            .avis_cibles(&mut tx, etab, absence_id, &engagements)
            .await?;
        let (titre, corps) = self.avis_texte(&mut tx, etab, absence_id).await?;
        Ok(AvisFamillesApercu {
            titre,
            corps,
            a_prevenir: c.nouvelles.len() as i64,
            deja_prevenues: c.deja,
            rendez_vous_confidentiels: c.confidentiels,
        })
    }

    /// Envoi validé par une personne : seuls les comptes pas encore prévenus reçoivent le message.
    pub async fn avis_familles_absence_envoyer_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        absence_id: Uuid,
        corps: &EnvoyerAvisFamillesBody,
    ) -> Result<AvisFamillesApercu, EntDbError> {
        self.avis_exiger(etab, actor, role).await?;
        let titre = corps.titre.trim();
        let texte = corps.corps.trim();
        if !(3..=120).contains(&titre.chars().count())
            || !(10..=1500).contains(&texte.chars().count())
        {
            return Err(invalide(
                "titre de 3 à 120 caractères et message de 10 à 1500 caractères",
            ));
        }
        // R-AP41 : aucun motif de santé ni assimilé ne part vers les familles.
        if mot_exclu(titre).or_else(|| mot_exclu(texte)).is_some() {
            return Err(invalide(
                "retirez du message tout motif d'absence (santé, grossesse, grève…)",
            ));
        }
        let engagements = self
            .engagements_absence_for_actor(etab, actor, role, absence_id)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let c = self
            .avis_cibles(&mut tx, etab, absence_id, &engagements)
            .await?;
        if c.nouvelles.is_empty() {
            return Err(EntDbError::ConflitDossier("aucune famille à prévenir"));
        }
        let agent: Uuid = sqlx::query_scalar(
            "SELECT agent_id FROM ent_absp_absence WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(absence_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let evt = evenement(
            &mut tx,
            etab,
            "personnel.absence_familles_prevenues",
            absence_id,
            agent,
            json!({ "nombre": c.nouvelles.len() }),
            actor,
        )
        .await?;
        for (user, jours) in &c.nouvelles {
            let jours = jours
                .iter()
                .map(|j| j.format("%d/%m").to_string())
                .collect::<Vec<_>>()
                .join(" et ");
            let (titre, texte) = (titre.replace(JOUR, &jours), texte.replace(JOUR, &jours));
            // Deux validations simultanées : la seconde n'ajoute rien.
            let ajoute = sqlx::query(
                "INSERT INTO ent_absp_avis_famille (etablissement_id, absence_id, user_id, envoye_par_user_id)
                 VALUES ($1, $2, $3, $4) ON CONFLICT DO NOTHING",
            )
            .bind(etab)
            .bind(absence_id)
            .bind(user)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
            if ajoute == 0 {
                continue;
            }
            notifier_personne(
                &mut tx,
                EnvoiAPlanifier {
                    etablissement_id: etab,
                    user_id: *user,
                    kind: KIND,
                    titre: &titre,
                    corps: &texte,
                    eleve_id: None,
                    notification_id: None,
                    source_type: "evenement",
                    source_id: absence_id,
                    cle_dedup: format!("absp-avis:{absence_id}:{user}"),
                    droit_requis: None,
                    regroupable: false,
                    canaux_voulus: &["email", "push"],
                },
                evt.id,
                Utc::now(),
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        self.avis_familles_absence_for_actor(etab, actor, role, absence_id)
            .await
    }
}
