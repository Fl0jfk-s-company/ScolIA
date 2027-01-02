//! Famille vers le professeur principal ou un professeur de son enfant : la liste des personnes joignables est
//! calculée côté serveur, puis le fil reste privé au responsable et au professeur choisi (la direction le lit par
//! les droits réservés habituels). Interdictions, restrictions et matrice s'appliquent comme partout.

use chrono::Utc;
use ent_auth::Role;
use ent_events::{types, AggregateKind, MetierEventDraft};
use ent_types::messagerie_boites::ProfesseurJoignableDto;
use serde_json::json;
use uuid::Uuid;

use crate::msg_matrice::{Cible, Decision};
use crate::msg_repo::PorteeFil;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

impl PgEnt {
    /// Professeurs à qui ce responsable peut écrire à propos de cet enfant, professeur principal en tête.
    pub async fn professeurs_joignables_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Vec<ProfesseurJoignableDto>, EntDbError> {
        if Role::parse(role) != Some(Role::Parent)
            || !self.actor_can_access_msg_fil(etab, user, role, eleve).await?
        {
            return Err(EntDbError::Forbidden);
        }
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let pp_ouvert =
            crate::structure_etab::structure::booleen(&mut tx, etab, "messagerie.familles_vers_pp").await?;
        // (compte, nom, matières, professeur principal)
        let candidats: Vec<(Uuid, String, Option<String>, bool)> = sqlx::query_as(
            "WITH classes AS (
                SELECT c.id FROM ent_eleve e
                  JOIN ent_classe c ON c.etablissement_id = e.etablissement_id
                  JOIN ent_annee_scolaire y ON y.etablissement_id = c.etablissement_id AND y.id = c.annee_id
                       AND y.date_debut <= $3 AND y.date_fin >= $3
                 WHERE e.etablissement_id = $1 AND e.id = $2 AND (e.date_sortie IS NULL OR e.date_sortie > $3)
                   AND (e.classe IN (c.code, c.libelle) OR EXISTS (SELECT 1 FROM ent_affectation a
                        WHERE a.etablissement_id = c.etablissement_id AND a.classe_id = c.id AND a.eleve_id = e.id
                          AND a.date_debut <= $3 AND (a.date_fin IS NULL OR a.date_fin >= $3)))
             ), groupes AS (
                SELECT a.groupe_id FROM ent_affectation a
                 WHERE a.etablissement_id = $1 AND a.eleve_id = $2 AND a.groupe_id IS NOT NULL
                   AND a.date_debut <= $3 AND (a.date_fin IS NULL OR a.date_fin >= $3)
             ), liens AS (
                SELECT s.prof_user_id AS user_id, s.matiere_libelle AS matiere, s.professeur_principal AS pp
                  FROM ent_service_enseignement s
                 WHERE s.etablissement_id = $1 AND s.etat = 'ouvert' AND s.prof_user_id IS NOT NULL
                   AND (s.du IS NULL OR s.du <= $3) AND (s.au IS NULL OR s.au >= $3)
                   AND ((s.groupe_id IS NULL AND s.classe_id IN (SELECT id FROM classes))
                        OR s.groupe_id IN (SELECT groupe_id FROM groupes))
                UNION ALL
                SELECT pe.user_id, NULL, true
                  FROM ent_mission m
                  JOIN ent_mission_type t ON t.id = m.type_id AND t.code = 'professeur_principal'
                  JOIN ent_agent ag ON ag.etablissement_id = m.etablissement_id AND ag.id = m.agent_id
                  JOIN ent_personne pe ON pe.etablissement_id = ag.etablissement_id AND pe.id = ag.personne_id
                  JOIN ent_mission_perimetre p ON p.etablissement_id = m.etablissement_id AND p.mission_id = m.id
                       AND p.nature = 'classe' AND p.cible_id IN (SELECT id FROM classes)
                 WHERE m.etablissement_id = $1 AND pe.user_id IS NOT NULL AND m.annule_le IS NULL
                   AND m.du <= $3 AND (m.au IS NULL OR m.au >= $3)
             )
             SELECT l.user_id, btrim(concat_ws(' ', pe.prenom, pe.nom)),
                    string_agg(DISTINCT l.matiere, ', '), bool_or(l.pp)
               FROM liens l
               JOIN ent_personne pe ON pe.etablissement_id = $1 AND pe.user_id = l.user_id AND pe.fusionnee_dans IS NULL
              GROUP BY l.user_id, pe.prenom, pe.nom
              ORDER BY 4 DESC, pe.nom, pe.prenom",
        )
        .bind(etab)
        .bind(eleve)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        let mut joignables = Vec::new();
        for (prof, nom, matieres, principal) in candidats {
            let principal_ouvert = principal && pp_ouvert;
            let cible = if principal_ouvert { Cible::ProfPrincipal } else { Cible::Professeur };
            if !matches!(
                self.peut_ecrire_for_actor(etab, user, role, cible, eleve, None, true).await?,
                Decision::Permis(_)
            ) {
                continue;
            }
            joignables.push(ProfesseurJoignableDto {
                user_id: prof,
                nom,
                matieres,
                professeur_principal: principal,
            });
        }
        Ok(joignables)
    }

    /// Ouvre un fil privé entre le responsable et le professeur choisi parmi les joignables.
    #[allow(clippy::too_many_arguments)]
    pub async fn ouvrir_fil_professeur_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        eleve: Uuid,
        professeur: Uuid,
        sujet: &str,
        corps: &str,
    ) -> Result<Uuid, EntDbError> {
        let prof = self
            .professeurs_joignables_for_actor(etab, user, role, eleve)
            .await?
            .into_iter()
            .find(|p| p.user_id == professeur)
            .ok_or(EntDbError::Forbidden)?;
        let (fil, msg) = domain_eleve::plan_ouvrir_fil(domain_eleve::OuvrirFil {
            etablissement_id: etab,
            eleve_id: eleve,
            sujet: sujet.to_string(),
            premier_message: corps.to_string(),
            actor_user_id: user,
        })?;
        self.refuser_si_restreint(etab, user, None, false).await?;
        self.messages.insert_fil_portee(&fil, PorteeFil::prive_parent(user)).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        sqlx::query(
            "INSERT INTO ent_msg_participant (id, etablissement_id, fil_id, personne_id, cote, qualite, raison)
             VALUES ($1, $2, $3, ent_msg_personne_du_compte($2, $4), 'etablissement', 'destinataire', $5)
             ON CONFLICT DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(fil.id)
        .bind(professeur)
        .bind(if prof.professeur_principal { "pp" } else { "professeur_cours" })
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        self.messages.insert_message_remise(&msg, None, None).await?;
        self.messages.touch_fil_last(etab, fil.id, msg.created_at).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: etab,
                type_name: types::MSG_FIL_OUVERT.to_string(),
                aggregate: AggregateKind::MsgFil,
                aggregate_id: fil.id,
                eleve_id: Some(eleve),
                payload: json!({ "message_id": msg.id }),
                actor_user_id: Some(user.to_string()),
            })
            .await?;
        self.publier_ouverture_fil(&fil, msg.id).await?;
        self.prevenir_personnels_famille(&fil, &msg, Utc::now()).await;
        Ok(fil.id)
    }
}
