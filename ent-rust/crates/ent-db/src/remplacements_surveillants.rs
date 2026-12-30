//! Remplacements de surveillants. La gestion (vie scolaire, direction) crée une demande à créneaux et choisit
//! les personnes à prévenir ; chacune répond créneau par créneau dans l'ENT ; la gestion retient quelqu'un, qui
//! est prévenu. Le motif d'absence n'apparaît jamais. Chaque personne invitée ne voit que ses réponses.

use chrono::{DateTime, Utc};
use ent_auth::{Action, Role};
use ent_events::{AggregateKind, MetierEventDraft};
use ent_types::remplacements_surveillants::*;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::notifications::{notifier_personne, EnvoiAPlanifier};
use crate::outbox::Publier;
use crate::personnels::{conflit, db, introuvable, invalide};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::{etablissements_systeme, ContexteSysteme, TenantTx};

const CRENEAUX_MAX: usize = 12;
const INVITES_MAX: usize = 60;

async fn avis(
    conn: &mut PgConnection,
    etab: Uuid,
    demande: Uuid,
    evt: Uuid,
    user: Uuid,
    kind: &'static str,
    titre: &str,
    corps: &str,
    canaux: &'static [&'static str],
) -> Result<(), EntDbError> {
    notifier_personne(
        conn,
        EnvoiAPlanifier {
            etablissement_id: etab,
            user_id: user,
            kind,
            titre,
            corps,
            eleve_id: None,
            notification_id: None,
            source_type: "evenement",
            source_id: demande,
            cle_dedup: format!("rsv:{demande}:{kind}:{evt}:{user}"),
            droit_requis: None,
            regroupable: false,
            canaux_voulus: canaux,
        },
        evt,
        Utc::now(),
    )
    .await?;
    Ok(())
}

async fn evenement(
    conn: &mut PgConnection,
    etab: Uuid,
    demande: Uuid,
    nom: &str,
    actor: Uuid,
) -> Result<Uuid, EntDbError> {
    let e = conn
        .publier(MetierEventDraft {
            etablissement_id: etab,
            type_name: nom.to_string(),
            aggregate: AggregateKind::AbsenceRh,
            aggregate_id: demande,
            eleve_id: None,
            payload: json!({ "demande_id": demande }),
            actor_user_id: Some(actor.to_string()),
        })
        .await
        .map_err(EntDbError::from)?;
    Ok(e.id)
}

impl PgEnt {
    async fn rsv_est_gestion(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<bool, EntDbError> {
        if matches!(
            Role::parse(role),
            Some(Role::Admin | Role::Direction | Role::Cpe)
        ) {
            return Ok(true);
        }
        self.a_action_etablissement(etab, actor, role, Action::PersonnelsAbsencesValider)
            .await
    }

    async fn rsv_exiger_gestion(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if self.rsv_est_gestion(etab, actor, role).await? {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Durée de conservation réglée par l'établissement (lisible par le personnel).
    pub async fn conservation_remplacements_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<ConservationRsvDto, EntDbError> {
        if !self.rsv_est_gestion(etab, actor, role).await? {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n: Option<i16> = sqlx::query_scalar(
            "SELECT annees_apres FROM ent_rsv_reglage WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        Ok(ConservationRsvDto {
            annees_apres: n.unwrap_or(1),
        })
    }

    /// Seules la direction et l'administration règlent la conservation.
    pub async fn regler_conservation_remplacements_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: ConservationRsvDto,
    ) -> Result<ConservationRsvDto, EntDbError> {
        if !matches!(Role::parse(role), Some(Role::Admin | Role::Direction)) {
            return Err(EntDbError::Forbidden);
        }
        if !(0..=10).contains(&b.annees_apres) {
            return Err(invalide("Entre 0 et 10 années."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_rsv_reglage (etablissement_id, annees_apres, maj_par) VALUES ($1, $2, $3)
             ON CONFLICT (etablissement_id) DO UPDATE SET annees_apres = $2, maj_le = now(), maj_par = $3",
        )
        .bind(etab)
        .bind(b.annees_apres)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(b)
    }

    /// Efface les demandes dont la durée de conservation est passée : l'année scolaire finit le 31 août, et la
    /// demande est gardée jusqu'à la fin de l'année réglée après celle de son jour.
    pub async fn purger_remplacements_echus_etab(&self, etab: Uuid) -> Result<u64, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "DELETE FROM ent_rsv_demande d
              WHERE d.etablissement_id = $1
                AND make_date(extract(year FROM d.jour)::int + (extract(month FROM d.jour) >= 9)::int
                              + coalesce((SELECT annees_apres FROM ent_rsv_reglage r WHERE r.etablissement_id = $1), 1)::int, 8, 31)
                    < ent_jour_etablissement($1)",
        )
        .bind(etab)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    pub async fn purger_remplacements_echus(&self) -> Result<u64, EntDbError> {
        let mut total = 0;
        for etab in etablissements_systeme(
            self.pool(),
            ContexteSysteme::JobPlanifie("remplacements_surveillants_purge"),
        )
        .await
        .map_err(db)?
        {
            total += self.purger_remplacements_echus_etab(etab).await?;
        }
        Ok(total)
    }

    /// Crée la demande et prévient tout de suite les personnes choisies (l'envoi est le geste de validation).
    pub async fn creer_remplacement_surveillant_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &NouvelleDemandeRemplacement,
    ) -> Result<Vec<DemandeRemplacementDto>, EntDbError> {
        self.rsv_exiger_gestion(etab, actor, role).await?;
        let (remplace, mission) = (b.remplace.trim(), b.mission.trim());
        let lieu = b.lieu.as_deref().map(str::trim).filter(|l| !l.is_empty());
        if remplace.is_empty() || remplace.chars().count() > 120 {
            return Err(invalide(
                "Indiquez qui est remplacé (120 caractères au plus).",
            ));
        }
        if mission.is_empty() || mission.chars().count() > 200 {
            return Err(invalide("Indiquez la mission (200 caractères au plus)."));
        }
        if lieu.is_some_and(|l| l.chars().count() > 120) {
            return Err(invalide("Lieu : 120 caractères au plus."));
        }
        if b.creneaux.is_empty()
            || b.creneaux.len() > CRENEAUX_MAX
            || b.creneaux.iter().any(|c| c.fin <= c.debut)
        {
            return Err(invalide(
                "De 1 à 12 créneaux, chacun avec une fin après son début.",
            ));
        }
        if b.limite <= Utc::now() {
            return Err(invalide("La limite de réponse doit être à venir."));
        }
        let mut invites = b.destinataires.clone();
        invites.sort();
        invites.dedup();
        if invites.is_empty() || invites.len() > INVITES_MAX {
            return Err(invalide("Choisissez de 1 à 60 personnes à prévenir."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let aujourdhui: chrono::NaiveDate = sqlx::query_scalar("SELECT ent_jour_etablissement($1)")
            .bind(etab)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if b.jour < aujourdhui {
            return Err(invalide("Ce jour est déjà passé."));
        }
        let personnels: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_membership WHERE etablissement_id = $1 AND user_id = ANY($2)
                AND role NOT IN ('parent', 'eleve') AND etat = 'ouvert'",
        )
        .bind(etab)
        .bind(&invites)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if usize::try_from(personnels).ok() != Some(invites.len()) {
            return Err(invalide(
                "Seuls des membres du personnel peuvent être prévenus.",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rsv_demande (id, etablissement_id, jour, remplace, mission, lieu, limite, cree_par_user_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(id)
        .bind(etab)
        .bind(b.jour)
        .bind(remplace)
        .bind(mission)
        .bind(lieu)
        .bind(b.limite)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for c in &b.creneaux {
            sqlx::query("INSERT INTO ent_rsv_creneau (id, etablissement_id, demande_id, debut, fin) VALUES ($1, $2, $3, $4, $5)")
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(id)
                .bind(c.debut)
                .bind(c.fin)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        let evt = evenement(
            &mut tx,
            etab,
            id,
            "personnel.remplacement_surveillant_demande",
            actor,
        )
        .await?;
        let texte = format!(
            "Le {} : {mission}. Répondez avant la limite, créneau par créneau.",
            b.jour.format("%d/%m/%Y")
        );
        for user in &invites {
            sqlx::query("INSERT INTO ent_rsv_invitation (etablissement_id, demande_id, user_id) VALUES ($1, $2, $3)")
                .bind(etab)
                .bind(id)
                .bind(user)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            avis(
                &mut tx,
                etab,
                id,
                evt,
                *user,
                "remplacement_demande",
                "Remplacement proposé",
                &texte,
                &["email", "sms", "push"],
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        self.remplacements_surveillants_for_actor(etab, actor, role)
            .await
    }

    /// Demandes récentes : toutes pour la gestion, celles où l'on est invité sinon.
    pub async fn remplacements_surveillants_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<DemandeRemplacementDto>, EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(EntDbError::Forbidden);
        }
        let gestion = self.rsv_est_gestion(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let demandes: Vec<(Uuid, chrono::NaiveDate, String, String, Option<String>, DateTime<Utc>, String, i64, bool)> = sqlx::query_as(
            "SELECT d.id, d.jour, d.remplace, d.mission, d.lieu, d.limite, d.etat,
                    (SELECT count(*) FROM ent_rsv_invitation i WHERE i.etablissement_id = $1 AND i.demande_id = d.id),
                    EXISTS (SELECT 1 FROM ent_rsv_invitation i
                             WHERE i.etablissement_id = $1 AND i.demande_id = d.id AND i.user_id = $3)
               FROM ent_rsv_demande d
              WHERE d.etablissement_id = $1 AND d.jour >= ent_jour_etablissement($1) - 30
                AND ($2 OR EXISTS (SELECT 1 FROM ent_rsv_invitation i
                                    WHERE i.etablissement_id = $1 AND i.demande_id = d.id AND i.user_id = $3))
              ORDER BY d.jour, d.cree_le LIMIT 100",
        )
        .bind(etab)
        .bind(gestion)
        .bind(actor)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let ids: Vec<Uuid> = demandes.iter().map(|d| d.0).collect();
        let creneaux: Vec<(Uuid, Uuid, chrono::NaiveTime, chrono::NaiveTime, Option<String>)> = sqlx::query_as(
            "SELECT c.id, c.demande_id, c.debut, c.fin,
                    CASE WHEN c.retenu_user_id IS NOT NULL THEN COALESCE((SELECT trim(concat_ws(' ', p.prenom, p.nom)) FROM ent_personne p
                        WHERE p.etablissement_id = $1 AND p.user_id = c.retenu_user_id AND p.fusionnee_dans IS NULL LIMIT 1),
                      (SELECT u.display_name FROM ent_user u WHERE u.id = c.retenu_user_id), 'Membre du personnel') END
               FROM ent_rsv_creneau c WHERE c.etablissement_id = $1 AND c.demande_id = ANY($2) ORDER BY c.debut, c.id",
        )
        .bind(etab)
        .bind(&ids)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let reponses: Vec<(Uuid, Uuid, String, bool)> = sqlx::query_as(
            "SELECT r.creneau_id, r.user_id, COALESCE((SELECT trim(concat_ws(' ', p.prenom, p.nom)) FROM ent_personne p
                        WHERE p.etablissement_id = $1 AND p.user_id = r.user_id AND p.fusionnee_dans IS NULL LIMIT 1),
                      (SELECT u.display_name FROM ent_user u WHERE u.id = r.user_id), 'Membre du personnel'), r.disponible
               FROM ent_rsv_reponse r
               JOIN ent_rsv_creneau c ON c.etablissement_id = r.etablissement_id AND c.id = r.creneau_id
              WHERE r.etablissement_id = $1 AND c.demande_id = ANY($2) AND ($3 OR r.user_id = $4)
              ORDER BY r.repondu_le, r.user_id",
        )
        .bind(etab)
        .bind(&ids)
        .bind(gestion)
        .bind(actor)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(demandes
            .into_iter()
            .map(
                |(id, jour, remplace, mission, lieu, limite, etat, invites, invite)| {
                    DemandeRemplacementDto {
                        creneaux: creneaux
                            .iter()
                            .filter(|c| c.1 == id)
                            .map(|c| CreneauRemplacementDto {
                                id: c.0,
                                debut: c.2,
                                fin: c.3,
                                retenu: c.4.clone(),
                                reponses: reponses
                                    .iter()
                                    .filter(|r| r.0 == c.0)
                                    .map(|r| ReponseCreneauDto {
                                        user_id: r.1,
                                        nom: r.2.clone(),
                                        disponible: r.3,
                                    })
                                    .collect(),
                            })
                            .collect(),
                        id,
                        jour,
                        remplace,
                        mission,
                        lieu,
                        limite,
                        etat,
                        invites,
                        invite,
                    }
                },
            )
            .collect())
    }

    /// La personne invitée dit, créneau par créneau, si elle est disponible. Modifiable jusqu'à la limite.
    pub async fn repondre_remplacement_surveillant_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        demande_id: Uuid,
        b: &ReponsesRemplacementBody,
    ) -> Result<Vec<DemandeRemplacementDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d: Option<(String, DateTime<Utc>)> = sqlx::query_as(
            "SELECT d.etat, d.limite FROM ent_rsv_demande d
               JOIN ent_rsv_invitation i ON i.etablissement_id = d.etablissement_id AND i.demande_id = d.id AND i.user_id = $3
              WHERE d.etablissement_id = $1 AND d.id = $2 FOR UPDATE OF d",
        )
        .bind(etab)
        .bind(demande_id)
        .bind(actor)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (etat, limite) = d.ok_or_else(introuvable)?;
        if etat != "ouverte" || limite <= Utc::now() {
            return Err(conflit("Les réponses sont closes."));
        }
        for (creneau, disponible) in &b.reponses {
            let n = sqlx::query(
                "INSERT INTO ent_rsv_reponse (etablissement_id, creneau_id, user_id, disponible)
                 SELECT $1, c.id, $3, $4 FROM ent_rsv_creneau c
                  WHERE c.etablissement_id = $1 AND c.id = $2 AND c.demande_id = $5
                 ON CONFLICT (etablissement_id, creneau_id, user_id)
                 DO UPDATE SET disponible = EXCLUDED.disponible, repondu_le = now()",
            )
            .bind(etab)
            .bind(creneau)
            .bind(actor)
            .bind(disponible)
            .bind(demande_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
            if n == 0 {
                return Err(introuvable());
            }
        }
        tx.commit().await.map_err(db)?;
        self.remplacements_surveillants_for_actor(etab, actor, role)
            .await
    }

    /// Retient quelqu'un pour un créneau (ou revient dessus). La personne retenue est prévenue ; quand tous les
    /// créneaux sont pourvus, la demande est close et les autres invités en sont informés.
    pub async fn choisir_remplacant_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        demande_id: Uuid,
        b: &ChoisirRemplacantBody,
    ) -> Result<Vec<DemandeRemplacementDto>, EntDbError> {
        self.rsv_exiger_gestion(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d: Option<(String, chrono::NaiveDate)> =
            sqlx::query_as("SELECT etat, jour FROM ent_rsv_demande WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
                .bind(etab)
                .bind(demande_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        let (etat, jour) = d.ok_or_else(introuvable)?;
        if etat == "annulee" {
            return Err(conflit("Cette demande est annulée."));
        }
        if let Some(user) = b.user_id {
            let invite: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_rsv_invitation WHERE etablissement_id = $1 AND demande_id = $2 AND user_id = $3)",
            )
            .bind(etab)
            .bind(demande_id)
            .bind(user)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !invite {
                return Err(invalide("Cette personne n'a pas été prévenue."));
            }
        }
        let ancien: Option<(Option<Uuid>,)> = sqlx::query_as(
            "SELECT retenu_user_id FROM ent_rsv_creneau WHERE etablissement_id = $1 AND id = $2 AND demande_id = $3",
        )
        .bind(etab)
        .bind(b.creneau_id)
        .bind(demande_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (ancien,) = ancien.ok_or_else(introuvable)?;
        if ancien == b.user_id {
            drop(tx);
            return self
                .remplacements_surveillants_for_actor(etab, actor, role)
                .await;
        }
        let heures: Option<(chrono::NaiveTime, chrono::NaiveTime)> = sqlx::query_as(
            "UPDATE ent_rsv_creneau SET retenu_user_id = $3
              WHERE etablissement_id = $1 AND id = $2 AND demande_id = $4 RETURNING debut, fin",
        )
        .bind(etab)
        .bind(b.creneau_id)
        .bind(b.user_id)
        .bind(demande_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (debut, fin) = heures.ok_or_else(introuvable)?;
        let restants: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_rsv_creneau WHERE etablissement_id = $1 AND demande_id = $2 AND retenu_user_id IS NULL",
        )
        .bind(etab)
        .bind(demande_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query("UPDATE ent_rsv_demande SET etat = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(demande_id)
            .bind(if restants == 0 { "close" } else { "ouverte" })
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if let Some(remplace) = ancien {
            let evt = evenement(
                &mut tx,
                etab,
                demande_id,
                "personnel.remplacement_surveillant_retire",
                actor,
            )
            .await?;
            let texte = format!(
                "Vous n'êtes plus retenu pour le remplacement du {} de {} à {}.",
                jour.format("%d/%m/%Y"),
                debut.format("%H:%M"),
                fin.format("%H:%M")
            );
            avis(
                &mut tx,
                etab,
                demande_id,
                evt,
                remplace,
                "remplacement_retire",
                "Remplacement retiré",
                &texte,
                &["email", "sms", "push"],
            )
            .await?;
        }
        if let Some(user) = b.user_id {
            let evt = evenement(
                &mut tx,
                etab,
                demande_id,
                "personnel.remplacement_surveillant_retenu",
                actor,
            )
            .await?;
            let texte = format!(
                "Vous remplacez le {} de {} à {}.",
                jour.format("%d/%m/%Y"),
                debut.format("%H:%M"),
                fin.format("%H:%M")
            );
            avis(
                &mut tx,
                etab,
                demande_id,
                evt,
                user,
                "remplacement_retenu",
                "Remplacement confirmé",
                &texte,
                &["email", "sms", "push"],
            )
            .await?;
            if restants == 0 {
                let autres: Vec<(Uuid,)> = sqlx::query_as(
                    "SELECT user_id FROM ent_rsv_invitation i WHERE i.etablissement_id = $1 AND i.demande_id = $2
                        AND NOT EXISTS (SELECT 1 FROM ent_rsv_creneau c WHERE c.etablissement_id = $1
                                          AND c.demande_id = $2 AND c.retenu_user_id = i.user_id)",
                )
                .bind(etab)
                .bind(demande_id)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
                let texte = format!(
                    "Le remplacement du {} est pourvu. Merci de vos réponses.",
                    jour.format("%d/%m/%Y")
                );
                for (u,) in autres {
                    avis(
                        &mut tx,
                        etab,
                        demande_id,
                        evt,
                        u,
                        "remplacement_pourvu",
                        "Remplacement pourvu",
                        &texte,
                        &["push"],
                    )
                    .await?;
                }
            }
        }
        tx.commit().await.map_err(db)?;
        self.remplacements_surveillants_for_actor(etab, actor, role)
            .await
    }

    /// Annule la demande : les invités sont prévenus, rien n'est effacé.
    pub async fn annuler_remplacement_surveillant_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        demande_id: Uuid,
    ) -> Result<Vec<DemandeRemplacementDto>, EntDbError> {
        self.rsv_exiger_gestion(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour: Option<(chrono::NaiveDate,)> = sqlx::query_as(
            "UPDATE ent_rsv_demande SET etat = 'annulee'
              WHERE etablissement_id = $1 AND id = $2 AND etat <> 'annulee' RETURNING jour",
        )
        .bind(etab)
        .bind(demande_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (jour,) = jour.ok_or_else(introuvable)?;
        let evt = evenement(
            &mut tx,
            etab,
            demande_id,
            "personnel.remplacement_surveillant_annule",
            actor,
        )
        .await?;
        let invites: Vec<(Uuid,)> =
            sqlx::query_as("SELECT user_id FROM ent_rsv_invitation WHERE etablissement_id = $1 AND demande_id = $2")
                .bind(etab)
                .bind(demande_id)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
        let texte = format!(
            "Le remplacement du {} n'est plus nécessaire.",
            jour.format("%d/%m/%Y")
        );
        for (u,) in invites {
            avis(
                &mut tx,
                etab,
                demande_id,
                evt,
                u,
                "remplacement_annule",
                "Remplacement annulé",
                &texte,
                &["email", "push"],
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        self.remplacements_surveillants_for_actor(etab, actor, role)
            .await
    }
}
