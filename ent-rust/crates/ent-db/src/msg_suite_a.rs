//! Messagerie, compléments des lots M2, M3, M4, M6 et M9 (`docs/socles/16_MESSAGERIE.md` §11, §13, §19) :
//! participants d'un fil (MSG-140, 141, 320), fil sensible (148), historique par famille (150), clore (124, 147),
//! relance des non-lecteurs (154), envois différés (137, 326), retrait d'un modèle (136), délais d'une boîte (173),
//! redirection pendant l'absence (180), résumé au retour (185), mode crise (R-M52).
//!
//! Tout passe d'abord par `actor_can_access_fil` (R-M2) : un fil qu'on ne lit pas n'existe pas.

#![allow(clippy::too_many_arguments, clippy::type_complexity)]

use chrono::{DateTime, NaiveDate, Utc};
use domain_eleve::{DomainError, Message, MsgFil};
use ent_auth::{Action, Role};
use ent_events::{types, AggregateKind, MetierEventDraft};
use serde::Serialize;
use serde_json::json;
use sqlx::FromRow;
use uuid::Uuid;

use crate::service::{EntDbError, PgEnt, TITRE_PUSH_MESSAGE};
use crate::tenant_tx::TenantTx;

/// Texte neutre d'une relance : jamais le sujet ni le contenu (R-M16).
const TEXTE_RELANCE: &str = "Un message de l'établissement attend votre lecture.";

fn refus(m: &'static str) -> EntDbError {
    EntDbError::SaisieInvalide(m)
}

fn conflit(m: &'static str) -> EntDbError {
    EntDbError::ConflitDossier(m)
}

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::MsgFilIntrouvable)
}

fn personnel(role: &str) -> bool {
    Role::parse(role).is_some_and(|r| r.is_staff())
}

fn direction(role: &str) -> bool {
    matches!(Role::parse(role), Some(Role::Admin | Role::Direction))
}

/// MSG-148 : qui peut marquer un fil « sensible ».
fn peut_marquer(role: &str) -> bool {
    matches!(
        Role::parse(role),
        Some(Role::Admin | Role::Direction | Role::Cpe | Role::Infirmerie | Role::Psy)
    )
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ParticipantFil {
    pub id: Uuid,
    pub personne_id: Option<Uuid>,
    pub nom: String,
    /// `etablissement`, `famille` ou `eleve`.
    pub cote: String,
    pub boite: bool,
    pub moi: bool,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct PassageFil {
    pub de: String,
    pub vers: String,
    pub note: Option<String>,
    pub cree_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct RedirectionAbsence {
    pub absent: String,
    pub jusqu_au: NaiveDate,
    pub vers: String,
    pub vers_boite_id: Option<Uuid>,
}

/// Ce qu'on peut faire d'un fil, tel que ce compte le voit.
#[derive(Debug, Clone, Serialize)]
pub struct SuiviFil {
    pub etat: String,
    pub sensible: bool,
    pub peut_ajouter: bool,
    pub peut_clore: bool,
    pub peut_dire_regle: bool,
    pub peut_marquer_sensible: bool,
    pub peut_relancer: bool,
    pub relancee_le: Option<DateTime<Utc>>,
    /// Personnel seulement : la famille ne reçoit jamais cette liste.
    pub participants: Vec<ParticipantFil>,
    pub passages: Vec<PassageFil>,
    pub redirections: Vec<RedirectionAbsence>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct CollegueAjoutable {
    pub personne_id: Uuid,
    pub nom: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct EchangeFamille {
    pub fil_id: Uuid,
    pub sujet: String,
    /// Les personnes d'un même fil côté famille : deux foyers ne sont jamais réunis.
    pub famille: String,
    pub dernier_message_le: DateTime<Utc>,
    pub etat: String,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct EnvoiDiffere {
    pub message_id: Uuid,
    pub fil_id: Uuid,
    pub sujet: String,
    pub corps: String,
    pub remise_prevue_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct AttenteRetour {
    pub fil_id: Uuid,
    pub sujet: String,
    pub nouveaux: i64,
    pub dernier_message_le: DateTime<Utc>,
    /// Le dernier message vient d'une famille ou d'un élève.
    pub attend_reponse: bool,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct DelaisBoite {
    pub ouverts: i64,
    pub plus_ancien_le: Option<DateTime<Utc>>,
    /// Médiane des premières réponses aux demandes des 90 derniers jours ; jamais par agent.
    pub mediane_heures: Option<f64>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct MaRedirection {
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub vers: String,
}

const NOM_COURT: &str =
    "btrim(coalesce(left(pe.prenom, 40), '') || ' ' || upper(left(pe.nom, 1)) || '.')";

impl PgEnt {
    /// R-M52, MSG-331 : pendant une intrusion ou un confinement réels, la messagerie n'émet aucun avis.
    pub async fn messagerie_en_crise(&self, etab: Uuid) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let (crise,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_accueil_alerte WHERE etablissement_id = $1 AND levee_le IS NULL
                              AND NOT exercice AND kind IN ('intrusion', 'confinement'))",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(crise)
    }

    async fn fil_lisible_ou_404(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        fil_id: Uuid,
    ) -> Result<MsgFil, EntDbError> {
        let fil = self
            .messages
            .get_fil(etab, fil_id)
            .await?
            .ok_or_else(introuvable)?;
        if !self.actor_can_access_fil(etab, user, role, &fil).await? {
            return Err(introuvable());
        }
        Ok(fil)
    }

    /// `(nature, sensibilite, etat, créateur)`.
    async fn etat_fil(
        &self,
        etab: Uuid,
        fil: Uuid,
    ) -> Result<(String, String, String, Uuid), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let l: (String, String, String, Uuid) = sqlx::query_as(
            "SELECT nature, sensibilite, etat, created_by_user_id FROM ent_msg_fil
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(fil)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(introuvable)?;
        tx.commit().await?;
        Ok(l)
    }

    async fn participants_fil(
        &self,
        etab: Uuid,
        fil: Uuid,
        user: Uuid,
    ) -> Result<Vec<ParticipantFil>, EntDbError> {
        let sql = format!(
            "SELECT p.id, p.personne_id, p.cote, p.boite_id IS NOT NULL AS boite,
                    coalesce(pe.user_id = $3, false) AS moi,
                    coalesce(
                        (SELECT b.libelle FROM ent_msg_boite b WHERE b.etablissement_id = p.etablissement_id AND b.id = p.boite_id),
                        CASE WHEN pe.id IS NOT NULL THEN {NOM_COURT} END,
                        (SELECT btrim(coalesce(left(e.prenom, 40), '') || ' ' || upper(left(e.nom, 1)) || '.')
                           FROM ent_eleve e WHERE e.etablissement_id = p.etablissement_id AND e.id = p.eleve_id),
                        'participant') AS nom
               FROM ent_msg_participant p
               LEFT JOIN ent_personne pe ON pe.etablissement_id = p.etablissement_id AND pe.id = p.personne_id
              WHERE p.etablissement_id = $1 AND p.fil_id = $2 AND p.au IS NULL AND p.suspendu_le IS NULL
              ORDER BY p.cote, p.cree_le, p.id"
        );
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let v = sqlx::query_as::<_, ParticipantFil>(&sql)
            .bind(etab)
            .bind(fil)
            .bind(user)
            .fetch_all(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(v)
    }

    /// Le dernier message écrit par ce compte (hors messages système et retirés), et sa relance éventuelle.
    async fn dernier_de_l_auteur(
        &self,
        etab: Uuid,
        fil: Uuid,
        user: Uuid,
    ) -> Result<Option<(Uuid, DateTime<Utc>, Option<DateTime<Utc>>)>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let l = sqlx::query_as(
            "SELECT m.id, m.created_at,
                    (SELECT r.cree_le FROM ent_msg_relance r WHERE r.etablissement_id = m.etablissement_id AND r.message_id = m.id)
               FROM ent_msg m
              WHERE m.etablissement_id = $1 AND m.fil_id = $2 AND m.auteur_user_id = $3 AND m.type <> 'systeme'
                AND m.retire_le IS NULL AND (m.remise_prevue_le IS NULL OR m.remise_prevue_le <= now())
              ORDER BY m.created_at DESC, m.id DESC LIMIT 1",
        )
        .bind(etab)
        .bind(fil)
        .bind(user)
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(l)
    }

    /// Comptes famille et élève du fil qui n'ont pas lu jusqu'à cet instant.
    async fn non_lecteurs(
        &self,
        etab: Uuid,
        fil: Uuid,
        depuis: DateTime<Utc>,
    ) -> Result<Vec<(Uuid, String)>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let v = sqlx::query_as(
            "SELECT coalesce(pe.user_id, c.user_id), p.cote
               FROM ent_msg_participant p
               LEFT JOIN ent_personne pe ON pe.etablissement_id = p.etablissement_id AND pe.id = p.personne_id
               LEFT JOIN ent_eleve_compte c ON c.etablissement_id = p.etablissement_id AND c.eleve_id = p.eleve_id
               LEFT JOIN ent_msg_lecture l ON l.etablissement_id = p.etablissement_id AND l.fil_id = p.fil_id
                                          AND l.participant_id = p.id
              WHERE p.etablissement_id = $1 AND p.fil_id = $2 AND p.au IS NULL AND p.suspendu_le IS NULL
                AND p.cote IN ('famille', 'eleve') AND NOT p.muet
                AND coalesce(pe.user_id, c.user_id) IS NOT NULL
                AND (l.lu_jusqua_message_le IS NULL OR l.lu_jusqua_message_le < $3)",
        )
        .bind(etab)
        .bind(fil)
        .bind(depuis)
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(v)
    }

    pub async fn suivi_du_fil_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        fil_id: Uuid,
    ) -> Result<SuiviFil, EntDbError> {
        self.fil_lisible_ou_404(etab, user, role, fil_id).await?;
        let (nature, sensibilite, etat, createur) = self.etat_fil(etab, fil_id).await?;
        let staff = personnel(role);
        let ouvert = etat == "ouvert";
        let tous = self.participants_fil(etab, fil_id, user).await?;
        let participe = tous.iter().any(|p| p.moi);
        let membre_boite = staff && self.boite_dont_je_suis_membre(etab, fil_id, user).await?;
        let mut relancee_le = None;
        let mut peut_relancer = false;
        if staff && ouvert {
            if let Some((_, le, relance)) = self.dernier_de_l_auteur(etab, fil_id, user).await? {
                relancee_le = relance;
                peut_relancer =
                    relance.is_none() && !self.non_lecteurs(etab, fil_id, le).await?.is_empty();
            }
        }
        let mut passages = Vec::new();
        if staff && participe {
            let sql = format!(
                "SELECT coalesce((SELECT {NOM_COURT} FROM ent_personne pe WHERE pe.etablissement_id = x.etablissement_id
                                    AND pe.user_id = x.de_user_id AND pe.fusionnee_dans IS NULL), 'un collègue') AS de,
                        coalesce((SELECT {NOM_COURT} FROM ent_personne pe WHERE pe.etablissement_id = x.etablissement_id
                                    AND pe.id = x.vers_personne_id), 'un collègue') AS vers,
                        x.note, x.cree_le
                   FROM ent_msg_passage x WHERE x.etablissement_id = $1 AND x.fil_id = $2 ORDER BY x.cree_le"
            );
            let mut tx = TenantTx::begin(self.pool(), etab).await?;
            passages = sqlx::query_as::<_, PassageFil>(&sql)
                .bind(etab)
                .bind(fil_id)
                .fetch_all(&mut *tx)
                .await?;
            tx.commit().await?;
        }
        let redirections = self.redirections_du_fil(etab, fil_id, user).await?;
        Ok(SuiviFil {
            sensible: sensibilite == "C3",
            peut_ajouter: staff && ouvert && nature != "boite" && (participe || direction(role)),
            peut_clore: staff && ouvert && (createur == user || direction(role) || membre_boite),
            peut_dire_regle: !staff && ouvert && participe,
            peut_marquer_sensible: peut_marquer(role) && nature != "boite",
            peut_relancer,
            relancee_le,
            etat,
            participants: if staff { tous } else { Vec::new() },
            passages,
            redirections,
        })
    }

    async fn boite_dont_je_suis_membre(
        &self,
        etab: Uuid,
        fil: Uuid,
        user: Uuid,
    ) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let boite: Option<(Uuid,)> = sqlx::query_as(
            "SELECT boite_id FROM ent_msg_participant
              WHERE etablissement_id = $1 AND fil_id = $2 AND boite_id IS NOT NULL AND au IS NULL LIMIT 1",
        )
        .bind(etab)
        .bind(fil)
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;
        match boite {
            Some((b,)) => self.est_membre_boite(etab, b, user).await,
            None => Ok(false),
        }
    }

    /// MSG-140 : collègues qu'on peut proposer (le droit sur l'élève est jugé à l'ajout).
    pub async fn collegues_ajoutables_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        fil_id: Uuid,
    ) -> Result<Vec<CollegueAjoutable>, EntDbError> {
        if !personnel(role) {
            return Err(EntDbError::Forbidden);
        }
        self.fil_lisible_ou_404(etab, user, role, fil_id).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let v = sqlx::query_as::<_, CollegueAjoutable>(
            "SELECT pe.id AS personne_id, btrim(coalesce(pe.prenom, '') || ' ' || pe.nom) AS nom
               FROM ent_personne pe
               JOIN ent_membership mb ON mb.etablissement_id = pe.etablissement_id AND mb.user_id = pe.user_id
              WHERE pe.etablissement_id = $1 AND pe.fusionnee_dans IS NULL AND pe.user_id <> $2
                AND mb.role NOT IN ('parent', 'eleve') AND mb.etat = 'ouvert'
              ORDER BY pe.nom, pe.prenom LIMIT 500",
        )
        .bind(etab)
        .bind(user)
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(v)
    }

    /// Le compte et le nom court d'un collègue qui a le droit de suivre l'élève du fil.
    async fn collegue_admissible(
        &self,
        etab: Uuid,
        personne: Uuid,
        fil: &MsgFil,
    ) -> Result<(Uuid, String), EntDbError> {
        let sql = format!(
            "SELECT pe.user_id, mb.role, {NOM_COURT}
               FROM ent_personne pe
               JOIN ent_membership mb ON mb.etablissement_id = pe.etablissement_id AND mb.user_id = pe.user_id
              WHERE pe.etablissement_id = $1 AND pe.id = $2 AND pe.fusionnee_dans IS NULL
                AND mb.role NOT IN ('parent', 'eleve') AND mb.etat = 'ouvert'"
        );
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let l: Option<(Uuid, String, String)> = sqlx::query_as(&sql)
            .bind(etab)
            .bind(personne)
            .fetch_optional(&mut *tx)
            .await?;
        tx.commit().await?;
        let (compte, role, nom) = l.ok_or_else(|| refus("choisissez un membre du personnel"))?;
        if !self
            .actor_can_access_msg_fil(etab, compte, &role, fil.eleve_id)
            .await?
        {
            return Err(refus("cette personne ne suit pas cet élève"));
        }
        Ok((compte, nom))
    }

    async fn nom_court_du_compte(&self, etab: Uuid, user: Uuid) -> Result<String, EntDbError> {
        let sql = format!(
            "SELECT {NOM_COURT} FROM ent_personne pe
              WHERE pe.etablissement_id = $1 AND pe.user_id = $2 AND pe.fusionnee_dans IS NULL"
        );
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let l: Option<(String,)> = sqlx::query_as(&sql)
            .bind(etab)
            .bind(user)
            .fetch_optional(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(l.map(|(n,)| n).unwrap_or_else(|| "Un collègue".to_string()))
    }

    /// Ligne « système » du fil (arrivée, départ, « c'est réglé ») : elle ne vaut jamais réponse (R-M45).
    async fn message_systeme(
        &self,
        etab: Uuid,
        fil: Uuid,
        auteur: Uuid,
        texte: &str,
    ) -> Result<(), EntDbError> {
        let msg = Message {
            id: Uuid::new_v4(),
            etablissement_id: etab,
            fil_id: fil,
            auteur_user_id: auteur,
            corps: texte.to_string(),
            created_at: Utc::now(),
        };
        self.messages
            .insert_message_remise(&msg, None, None)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        sqlx::query("UPDATE ent_msg SET type = 'systeme' WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(msg.id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        self.messages
            .touch_fil_last(etab, fil, msg.created_at)
            .await?;
        Ok(())
    }

    async fn publier_suite(
        &self,
        etab: Uuid,
        type_name: &str,
        fil: Uuid,
        acteur: Uuid,
        payload: serde_json::Value,
    ) -> Result<(), EntDbError> {
        self.events
            .publish(MetierEventDraft {
                etablissement_id: etab,
                type_name: type_name.to_string(),
                aggregate: AggregateKind::MsgFil,
                aggregate_id: fil,
                eleve_id: None,
                payload,
                actor_user_id: Some(acteur.to_string()),
            })
            .await?;
        Ok(())
    }

    /// MSG-140 : un participant du personnel (ou la direction) fait entrer un collègue.
    pub async fn ajouter_collegue_fil_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        fil_id: Uuid,
        personne: Uuid,
    ) -> Result<(), EntDbError> {
        if !personnel(role) {
            return Err(EntDbError::Forbidden);
        }
        let fil = self.fil_lisible_ou_404(etab, user, role, fil_id).await?;
        let (nature, _, etat, _) = self.etat_fil(etab, fil_id).await?;
        if nature == "boite" {
            return Err(conflit(
                "une conversation de service se transfère à une autre boîte",
            ));
        }
        if etat != "ouvert" {
            return Err(conflit("cette conversation est fermée"));
        }
        if !direction(role)
            && !self
                .participants_fil(etab, fil_id, user)
                .await?
                .iter()
                .any(|p| p.moi)
        {
            return Err(EntDbError::Forbidden);
        }
        let (compte, nom) = self.collegue_admissible(etab, personne, &fil).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let (nouveau,): (bool,) =
            sqlx::query_as("SELECT ent_msg_ajouter_participant($1, $2, 'ajoute', 'equipe')")
                .bind(fil_id)
                .bind(compte)
                .fetch_one(&mut *tx)
                .await?;
        tx.commit().await?;
        if !nouveau {
            return Err(conflit("cette personne est déjà dans la conversation"));
        }
        self.message_systeme(
            etab,
            fil_id,
            user,
            &format!("{nom} a rejoint la conversation."),
        )
        .await?;
        self.publier_suite(
            etab,
            types::MESSAGERIE_PARTICIPANT_AJOUTE,
            fil_id,
            user,
            json!({ "compte": compte, "raison": "ajoute" }),
        )
        .await
    }

    /// MSG-141 : retirer un participant du personnel (soi-même, l'auteur du fil ou la direction). Un fil ne reste
    /// jamais sans interlocuteur de l'établissement (R-M18).
    pub async fn retirer_participant_fil_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        fil_id: Uuid,
        participant: Uuid,
    ) -> Result<(), EntDbError> {
        if !personnel(role) {
            return Err(EntDbError::Forbidden);
        }
        self.fil_lisible_ou_404(etab, user, role, fil_id).await?;
        let (_, _, etat, createur) = self.etat_fil(etab, fil_id).await?;
        if etat != "ouvert" {
            return Err(conflit("cette conversation est fermée"));
        }
        let tous = self.participants_fil(etab, fil_id, user).await?;
        let cible = tous
            .iter()
            .find(|p| p.id == participant && p.cote == "etablissement" && !p.boite)
            .ok_or(EntDbError::Domain(DomainError::NotFound))?;
        if !(cible.moi || createur == user || direction(role)) {
            return Err(EntDbError::Forbidden);
        }
        if !tous
            .iter()
            .any(|p| p.cote == "etablissement" && p.id != participant)
        {
            return Err(conflit(
                "ajoutez d'abord une autre personne de l'établissement",
            ));
        }
        let (soi, nom) = (cible.moi, cible.nom.clone());
        // La ligne se pose avant la sortie : écrire après ferait rentrer l'auteur dans le fil.
        self.message_systeme(
            etab,
            fil_id,
            user,
            &format!("{nom} a quitté la conversation."),
        )
        .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        sqlx::query(
            "UPDATE ent_msg_participant SET au = now(), motif_sortie = $4
              WHERE etablissement_id = $1 AND fil_id = $2 AND id = $3 AND au IS NULL",
        )
        .bind(etab)
        .bind(fil_id)
        .bind(participant)
        .bind(if soi {
            "sortie_volontaire"
        } else {
            "retire_par_direction"
        })
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        self.publier_suite(
            etab,
            types::MESSAGERIE_PARTICIPANT_RETIRE,
            fil_id,
            user,
            json!({ "participant": participant }),
        )
        .await
    }

    /// MSG-320 : passer la main à un collègue, avec une note réservée au personnel, et sortir du fil.
    pub async fn passer_la_main_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        fil_id: Uuid,
        personne: Uuid,
        note: Option<&str>,
    ) -> Result<(), EntDbError> {
        let note = note.map(str::trim).filter(|n| !n.is_empty());
        if note.is_some_and(|n| n.chars().count() > 500) {
            return Err(refus("note : 500 caractères au plus"));
        }
        let moi = self
            .participants_fil(etab, fil_id, user)
            .await?
            .into_iter()
            .find(|p| p.moi)
            .map(|p| p.id)
            .ok_or_else(introuvable)?;
        match self
            .ajouter_collegue_fil_for_actor(etab, user, role, fil_id, personne)
            .await
        {
            // Déjà dans le fil : la main se passe quand même.
            Ok(())
            | Err(EntDbError::ConflitDossier("cette personne est déjà dans la conversation")) => {
            }
            Err(e) => return Err(e),
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        sqlx::query(
            "INSERT INTO ent_msg_passage (id, etablissement_id, fil_id, de_user_id, vers_personne_id, note)
             VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(fil_id)
        .bind(user)
        .bind(personne)
        .bind(note)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        self.retirer_participant_fil_for_actor(etab, user, role, fil_id, moi)
            .await
    }

    /// MSG-148 : lecture réservée aux participants (le pont des rôles réservés ne s'applique plus).
    pub async fn marquer_fil_sensible_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        fil_id: Uuid,
        sensible: bool,
    ) -> Result<(), EntDbError> {
        if !peut_marquer(role) {
            return Err(EntDbError::Forbidden);
        }
        self.fil_lisible_ou_404(etab, user, role, fil_id).await?;
        let (nature, _, _, _) = self.etat_fil(etab, fil_id).await?;
        if nature == "boite" {
            return Err(conflit(
                "la confidentialité d'une conversation de service est celle de sa boîte",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        sqlx::query("SELECT ent_msg_ajouter_participant($1, $2, 'ajoute', 'mission')")
            .bind(fil_id)
            .bind(user)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "UPDATE ent_msg_fil SET sensibilite = $3 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(fil_id)
        .bind(if sensible { "C3" } else { "C2" })
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        self.publier_suite(
            etab,
            types::MESSAGERIE_SENSIBILITE_CHANGEE,
            fil_id,
            user,
            json!({ "sensible": sensible }),
        )
        .await
    }

    /// MSG-147 : clore. Une demande d'une famille ou d'un élève restée sans réponse ne se clôt pas (R-M45).
    pub async fn clore_fil_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        fil_id: Uuid,
    ) -> Result<(), EntDbError> {
        if !personnel(role) {
            return Err(EntDbError::Forbidden);
        }
        self.fil_lisible_ou_404(etab, user, role, fil_id).await?;
        let (_, _, etat, createur) = self.etat_fil(etab, fil_id).await?;
        if etat != "ouvert" {
            return Err(conflit("cette conversation est déjà fermée"));
        }
        if !(createur == user
            || direction(role)
            || self.boite_dont_je_suis_membre(etab, fil_id, user).await?)
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let dernier: Option<(bool,)> = sqlx::query_as(
            "SELECT mb.role IN ('parent', 'eleve')
               FROM ent_msg m
               JOIN ent_membership mb ON mb.etablissement_id = m.etablissement_id AND mb.user_id = m.auteur_user_id
              WHERE m.etablissement_id = $1 AND m.fil_id = $2 AND m.type <> 'systeme' AND m.retire_le IS NULL
              ORDER BY m.created_at DESC, m.id DESC LIMIT 1",
        )
        .bind(etab)
        .bind(fil_id)
        .fetch_optional(&mut *tx)
        .await?;
        if dernier.is_some_and(|(famille,)| famille) {
            return Err(conflit("répondez à la famille avant de clore"));
        }
        sqlx::query(
            "UPDATE ent_msg_fil SET etat = 'clos', clos_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND etat = 'ouvert'",
        )
        .bind(etab)
        .bind(fil_id)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "UPDATE ent_msg_traitement SET statut = 'traite', traite_le = now(), maj_le = now()
              WHERE etablissement_id = $1 AND fil_id = $2 AND statut <> 'transfere'",
        )
        .bind(etab)
        .bind(fil_id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        self.publier_suite(etab, types::MESSAGERIE_FIL_CLOS, fil_id, user, json!({}))
            .await
    }

    /// MSG-124 : « merci, c'est réglé ». La conversation reste ouverte : l'établissement peut ajouter un mot.
    pub async fn dire_regle_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        fil_id: Uuid,
    ) -> Result<(), EntDbError> {
        if !matches!(Role::parse(role), Some(Role::Parent | Role::Eleve)) {
            return Err(EntDbError::Forbidden);
        }
        let fil = self.fil_lisible_ou_404(etab, user, role, fil_id).await?;
        if !self.peut_ecrire_fil(etab, user, role, &fil).await? {
            return Err(conflit("cette conversation est fermée"));
        }
        self.message_systeme(etab, fil_id, user, "C'est réglé, merci.")
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        sqlx::query(
            "UPDATE ent_msg_traitement SET statut = 'traite', traite_le = now(), maj_le = now()
              WHERE etablissement_id = $1 AND fil_id = $2 AND statut <> 'transfere'",
        )
        .bind(etab)
        .bind(fil_id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        self.publier_suite(
            etab,
            types::MESSAGERIE_FIL_CLOS,
            fil_id,
            user,
            json!({ "cote": "famille" }),
        )
        .await
    }

    /// MSG-154 : **une** relance par message, aux seuls non-lecteurs que la messagerie a le droit de solliciter ;
    /// texte neutre, remise après la plage calme. Rend le nombre de personnes relancées.
    pub async fn relancer_fil_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        fil_id: Uuid,
    ) -> Result<usize, EntDbError> {
        if !personnel(role) {
            return Err(EntDbError::Forbidden);
        }
        let fil = self.fil_lisible_ou_404(etab, user, role, fil_id).await?;
        let (message, le, deja) = self
            .dernier_de_l_auteur(etab, fil_id, user)
            .await?
            .ok_or_else(|| conflit("seul l'auteur d'un message peut relancer"))?;
        if deja.is_some() {
            return Err(conflit(
                "une relance a déjà été envoyée : joignez la famille autrement",
            ));
        }
        if self.messagerie_en_crise(etab).await? {
            return Err(conflit("aucun avis n'est envoyé pendant l'alerte en cours"));
        }
        let permis = self
            .responsables_a_prevenir(etab, fil.id, fil.eleve_id, fil.created_by_user_id, user)
            .await?;
        let cibles: Vec<Uuid> = self
            .non_lecteurs(etab, fil_id, le)
            .await?
            .into_iter()
            .filter(|(u, cote)| cote == "eleve" || permis.contains(u))
            .map(|(u, _)| u)
            .collect();
        if cibles.is_empty() {
            return Err(conflit("il n'y a personne à relancer"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let pose = sqlx::query(
            "INSERT INTO ent_msg_relance (id, etablissement_id, fil_id, message_id, par_user_id, destinataires)
             VALUES ($1,$2,$3,$4,$5,$6) ON CONFLICT (etablissement_id, message_id) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(fil_id)
        .bind(message)
        .bind(user)
        .bind(i32::try_from(cibles.len()).unwrap_or(i32::MAX))
        .execute(&mut *tx)
        .await?;
        if pose.rows_affected() == 0 {
            return Err(conflit(
                "une relance a déjà été envoyée : joignez la famille autrement",
            ));
        }
        for u in &cibles {
            sqlx::query(
                "INSERT INTO ent_notification_envoi
                    (id, etablissement_id, destinataire_user_id, canal, kind, titre, corps, eleve_id,
                     source_type, source_id, cle_dedup, droit_requis, planifie_pour)
                 VALUES ($1,$2,$3,'push','messagerie',$4,$5,$6,'systeme',$7,$8,'lien',
                         coalesce(ent_msg_remise_calme($2, now()), now()))
                 ON CONFLICT (etablissement_id, destinataire_user_id, canal, cle_dedup) DO NOTHING",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(u)
            .bind(TITRE_PUSH_MESSAGE)
            .bind(TEXTE_RELANCE)
            .bind(fil.eleve_id)
            .bind(message)
            .bind(format!("msg-relance:{message}"))
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        self.publier_suite(
            etab,
            types::MESSAGERIE_RELANCE,
            fil_id,
            user,
            json!({ "destinataires": cibles.len() }),
        )
        .await?;
        Ok(cibles.len())
    }

    /// MSG-150 : les échanges avec les familles d'un élève, parmi les fils que ce compte lit.
    pub async fn historique_familles_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Vec<EchangeFamille>, EntDbError> {
        if !matches!(
            Role::parse(role),
            Some(Role::Admin | Role::Direction | Role::Cpe)
        ) {
            return Err(EntDbError::Forbidden);
        }
        if !self
            .actor_can_access_msg_fil(etab, user, role, eleve)
            .await?
        {
            return Err(EntDbError::Domain(DomainError::NotFound));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let ids: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT id, etat FROM ent_msg_fil WHERE etablissement_id = $1 AND eleve_id = $2
              ORDER BY last_message_at DESC LIMIT 200",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        let mut v = Vec::new();
        for (id, etat) in ids {
            let Some(fil) = self.messages.get_fil(etab, id).await? else {
                continue;
            };
            if !self.actor_can_access_fil(etab, user, role, &fil).await? {
                continue;
            }
            let noms: Vec<String> = self
                .participants_fil(etab, id, user)
                .await?
                .into_iter()
                .filter(|p| p.cote == "famille")
                .map(|p| p.nom)
                .collect();
            if noms.is_empty() {
                continue;
            }
            v.push(EchangeFamille {
                fil_id: id,
                sujet: fil.sujet,
                famille: noms.join(", "),
                dernier_message_le: fil.last_message_at,
                etat,
            });
        }
        v.sort_by(|a, b| {
            a.famille
                .cmp(&b.famille)
                .then(b.dernier_message_le.cmp(&a.dernier_message_le))
        });
        Ok(v)
    }

    /// MSG-137, MSG-326 : mes messages pas encore remis.
    pub async fn mes_envois_differes_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
    ) -> Result<Vec<EnvoiDiffere>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let v = sqlx::query_as::<_, EnvoiDiffere>(
            "SELECT m.id AS message_id, m.fil_id, f.sujet, m.corps, m.remise_prevue_le
               FROM ent_msg m
               JOIN ent_msg_fil f ON f.etablissement_id = m.etablissement_id AND f.id = m.fil_id
              WHERE m.etablissement_id = $1 AND m.auteur_user_id = $2 AND m.retire_le IS NULL
                AND m.remise_prevue_le > now()
              ORDER BY m.remise_prevue_le LIMIT 100",
        )
        .bind(etab)
        .bind(user)
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(v)
    }

    /// MSG-136 : retirer un modèle (le sien, celui de sa boîte, ou celui de l'établissement pour la direction).
    pub async fn retirer_modele_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        modele: Uuid,
    ) -> Result<(), EntDbError> {
        if !personnel(role) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let n = sqlx::query(
            "UPDATE ent_msg_modele m SET actif = false
              WHERE m.etablissement_id = $1 AND m.id = $2 AND m.actif
                AND ((m.portee = 'personnel' AND m.created_by_user_id = $3)
                  OR (m.portee = 'etablissement' AND $4)
                  OR (m.portee = 'boite' AND EXISTS (SELECT 1 FROM ent_msg_boite_membres($1, m.boite_id) b
                                                      WHERE b.user_id = $3)))",
        )
        .bind(etab)
        .bind(modele)
        .bind(user)
        .bind(direction(role))
        .execute(&mut *tx)
        .await?
        .rows_affected();
        tx.commit().await?;
        if n == 0 {
            return Err(EntDbError::Domain(DomainError::NotFound));
        }
        Ok(())
    }

    /// MSG-173 : délais d'une boîte, pour ses membres ou qui gère les boîtes.
    pub async fn delais_boite_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        boite: Uuid,
    ) -> Result<DelaisBoite, EntDbError> {
        let gere = self
            .a_action_etablissement(etab, user, role, Action::MessagerieBoitesGerer)
            .await?;
        if !(gere || self.est_membre_boite(etab, boite, user).await?) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let v = sqlx::query_as::<_, DelaisBoite>(
            "SELECT
               (SELECT count(*) FROM ent_msg_traitement t WHERE t.etablissement_id = $1 AND t.boite_id = $2
                   AND t.statut IN ('nouveau', 'pris')) AS ouverts,
               (SELECT min(t.cree_le) FROM ent_msg_traitement t WHERE t.etablissement_id = $1 AND t.boite_id = $2
                   AND t.statut IN ('nouveau', 'pris')) AS plus_ancien_le,
               (SELECT percentile_cont(0.5) WITHIN GROUP (ORDER BY extract(epoch FROM (r.le - f.created_at))::float8 / 3600.0)
                  FROM ent_msg_traitement t
                  JOIN ent_msg_fil f ON f.etablissement_id = t.etablissement_id AND f.id = t.fil_id
                  JOIN LATERAL (SELECT min(m.created_at) AS le FROM ent_msg m
                                  JOIN ent_membership mb ON mb.etablissement_id = m.etablissement_id AND mb.user_id = m.auteur_user_id
                                 WHERE m.etablissement_id = f.etablissement_id AND m.fil_id = f.id
                                   AND mb.role NOT IN ('parent', 'eleve') AND m.type <> 'systeme' AND m.canal_entrant IS NULL) r
                    ON r.le IS NOT NULL
                 WHERE t.etablissement_id = $1 AND t.boite_id = $2 AND f.origine IN ('famille', 'eleve')
                   AND f.created_at >= now() - interval '90 days') AS mediane_heures",
        )
        .bind(etab)
        .bind(boite)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(v)
    }

    /// MSG-180 : ma redirection en cours ou à venir.
    pub async fn ma_redirection_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
    ) -> Result<Option<MaRedirection>, EntDbError> {
        let sql = format!(
            "SELECT r.du, r.au,
                    coalesce((SELECT {NOM_COURT} FROM ent_personne pe WHERE pe.etablissement_id = r.etablissement_id
                                AND pe.id = r.vers_personne_id),
                             (SELECT b.libelle FROM ent_msg_boite b WHERE b.etablissement_id = r.etablissement_id
                                AND b.id = r.vers_boite_id), 'un collègue') AS vers
               FROM ent_msg_redirection r
              WHERE r.etablissement_id = $1 AND r.user_id = $2 AND r.annulee_le IS NULL AND r.au >= ent_aujourdhui_etab($1)"
        );
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let v = sqlx::query_as::<_, MaRedirection>(&sql)
            .bind(etab)
            .bind(user)
            .fetch_optional(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(v)
    }

    /// MSG-180 : poser (ou remplacer) sa redirection vers un collègue **ou** une boîte. Sans motif.
    pub async fn poser_redirection_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        du: NaiveDate,
        au: NaiveDate,
        personne: Option<Uuid>,
        boite: Option<Uuid>,
    ) -> Result<(), EntDbError> {
        if !personnel(role) {
            return Err(EntDbError::Forbidden);
        }
        if au < du || au < self.aujourdhui_etablissement(etab).await? {
            return Err(refus("dates invalides"));
        }
        if personne.is_some() == boite.is_some() {
            return Err(refus("choisissez une personne ou un service"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let (cible_ok,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_personne pe
                              JOIN ent_membership mb ON mb.etablissement_id = pe.etablissement_id AND mb.user_id = pe.user_id
                             WHERE pe.etablissement_id = $1 AND pe.id = $2 AND pe.user_id <> $4
                               AND mb.role NOT IN ('parent', 'eleve') AND mb.etat = 'ouvert')
                 OR EXISTS (SELECT 1 FROM ent_msg_boite b WHERE b.etablissement_id = $1 AND b.id = $3 AND b.actif
                              AND b.sensibilite <> 'C3')",
        )
        .bind(etab)
        .bind(personne)
        .bind(boite)
        .bind(user)
        .fetch_one(&mut *tx)
        .await?;
        if !cible_ok {
            return Err(refus("destinataire de la redirection inconnu"));
        }
        sqlx::query(
            "UPDATE ent_msg_redirection SET annulee_le = now()
              WHERE etablissement_id = $1 AND user_id = $2 AND annulee_le IS NULL",
        )
        .bind(etab)
        .bind(user)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO ent_msg_redirection (id, etablissement_id, user_id, du, au, vers_personne_id, vers_boite_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(user)
        .bind(du)
        .bind(au)
        .bind(personne)
        .bind(boite)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn annuler_redirection_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        sqlx::query(
            "UPDATE ent_msg_redirection SET annulee_le = now()
              WHERE etablissement_id = $1 AND user_id = $2 AND annulee_le IS NULL",
        )
        .bind(etab)
        .bind(user)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Redirections en cours des personnels de ce fil (l'appelant a déjà jugé la lecture).
    async fn redirections_du_fil(
        &self,
        etab: Uuid,
        fil: Uuid,
        user: Uuid,
    ) -> Result<Vec<RedirectionAbsence>, EntDbError> {
        let sql = format!(
            "SELECT {NOM_COURT} AS absent, r.au AS jusqu_au, r.vers_boite_id,
                    coalesce((SELECT btrim(coalesce(left(v.prenom, 40), '') || ' ' || upper(left(v.nom, 1)) || '.')
                                FROM ent_personne v WHERE v.etablissement_id = r.etablissement_id AND v.id = r.vers_personne_id),
                             (SELECT b.libelle FROM ent_msg_boite b WHERE b.etablissement_id = r.etablissement_id
                                AND b.id = r.vers_boite_id), 'un collègue') AS vers
               FROM ent_msg_participant p
               JOIN ent_personne pe ON pe.etablissement_id = p.etablissement_id AND pe.id = p.personne_id
               JOIN ent_msg_redirection r ON r.etablissement_id = pe.etablissement_id AND r.user_id = pe.user_id
              WHERE p.etablissement_id = $1 AND p.fil_id = $2 AND p.au IS NULL AND p.cote = 'etablissement'
                AND pe.user_id <> $3 AND r.annulee_le IS NULL AND ent_aujourdhui_etab($1) BETWEEN r.du AND r.au"
        );
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let v = sqlx::query_as::<_, RedirectionAbsence>(&sql)
            .bind(etab)
            .bind(fil)
            .bind(user)
            .fetch_all(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(v)
    }

    /// MSG-185 : ce qui est arrivé depuis une date, les demandes sans réponse d'abord. Déterministe.
    pub async fn resume_retour_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        depuis: NaiveDate,
    ) -> Result<Vec<AttenteRetour>, EntDbError> {
        if !personnel(role) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let lignes = sqlx::query_as::<_, AttenteRetour>(
            "SELECT f.id AS fil_id, f.sujet,
                    count(*) FILTER (WHERE m.created_at >= $3::date AND m.auteur_user_id <> $2 AND m.type <> 'systeme') AS nouveaux,
                    max(m.created_at) AS dernier_message_le,
                    coalesce((array_agg(mb.role IN ('parent', 'eleve') AND m.type <> 'systeme' ORDER BY m.created_at DESC, m.id DESC))[1], false)
                        AS attend_reponse
               FROM ent_msg_fil f
               JOIN ent_msg m ON m.etablissement_id = f.etablissement_id AND m.fil_id = f.id
               LEFT JOIN ent_membership mb ON mb.etablissement_id = m.etablissement_id AND mb.user_id = m.auteur_user_id
              WHERE f.etablissement_id = $1 AND f.id IN (SELECT l.fil_id FROM ent_msg_fil_lisible($1, $2) l)
                AND m.retire_le IS NULL AND (m.remise_prevue_le IS NULL OR m.remise_prevue_le <= now())
              GROUP BY f.id, f.sujet
             HAVING count(*) FILTER (WHERE m.created_at >= $3::date AND m.auteur_user_id <> $2 AND m.type <> 'systeme') > 0
              ORDER BY 5 DESC, 4 ASC LIMIT 100",
        )
        .bind(etab)
        .bind(user)
        .bind(depuis)
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        let mut v = Vec::new();
        for l in lignes {
            if let Some(fil) = self.messages.get_fil(etab, l.fil_id).await? {
                if self.actor_can_access_fil(etab, user, role, &fil).await? {
                    v.push(l);
                }
            }
        }
        Ok(v)
    }
}
