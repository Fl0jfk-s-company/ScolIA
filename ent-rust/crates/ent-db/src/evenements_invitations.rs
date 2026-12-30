//! Socle 17, lot AN4 : invitations à un événement de l'agenda (PG8).
//!
//! * Équipe : `agenda.evenements.publier` ou `inscriptions.gerer`. Famille ou personnel invité : sa propre ligne.
//! * Places comptées sous verrou par événement (invité et accompagnants) ; au-delà, liste d'attente servie dans
//!   l'ordre d'arrivée. La date limite vaut pour les familles, pas pour le secrétariat.
//! * Noms sans compte : saisis par le secrétariat, aucun lien public, effacés 60 jours après l'événement
//!   (`purger_accueil_public`). Les avis ne portent aucun contenu personnel.

use std::collections::HashSet;

use chrono::{DateTime, Utc};
use ent_auth::Action;
use ent_types::evenements_invitations::*;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::accueil_public::tracer;
use crate::inscriptions::{commit, db, invalide, normaliser_email};
use crate::notifications::{notifier_personne, EnvoiAPlanifier};
use crate::portes_ouvertes::ligne_csv;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

const IMPORT_MAX: usize = 2000;

fn introuvable() -> EntDbError {
    EntDbError::Domain(domain_eleve::DomainError::NotFound)
}

fn conflit(message: &'static str) -> EntDbError {
    EntDbError::Refus(crate::RefusMetier::Conflit, message)
}

async fn verrouiller(conn: &mut PgConnection, evenement: Uuid) -> Result<(), EntDbError> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(format!("evt_inv:{evenement}"))
        .execute(conn)
        .await
        .map_err(db)?;
    Ok(())
}

#[derive(sqlx::FromRow)]
struct Evenement {
    titre: String,
    debut: DateTime<Utc>,
    statut: String,
}

/// L'événement, s'il est visible de cet agent (un `restreint` reste à son organisateur).
async fn evenement(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    id: Uuid,
) -> Result<Evenement, EntDbError> {
    sqlx::query_as(
        "SELECT titre, debut, statut FROM ent_agenda_evenement
          WHERE etablissement_id = $1 AND id = $2 AND statut <> 'brouillon'
            AND (confidentialite <> 'restreint' OR organisateur_user_id = $3)",
    )
    .bind(etab)
    .bind(id)
    .bind(actor)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

#[derive(sqlx::FromRow)]
struct Reglage {
    places: Option<i32>,
    accompagnants_max: i16,
    reponse_avant: Option<DateTime<Utc>>,
    message: String,
    etat: String,
}

async fn reglage(
    conn: &mut PgConnection,
    etab: Uuid,
    evenement: Uuid,
) -> Result<Option<Reglage>, EntDbError> {
    sqlx::query_as(
        "SELECT places, accompagnants_max, reponse_avant, message, etat FROM ent_evt_invitation
          WHERE etablissement_id = $1 AND evenement_id = $2",
    )
    .bind(etab)
    .bind(evenement)
    .fetch_optional(conn)
    .await
    .map_err(db)
}

/// Personnes attendues, sans compter `sauf`.
async fn places_prises(
    conn: &mut PgConnection,
    etab: Uuid,
    evenement: Uuid,
    sauf: Option<Uuid>,
) -> Result<i64, EntDbError> {
    sqlx::query_scalar(
        "SELECT coalesce(sum(1 + accompagnants), 0)::bigint FROM ent_evt_invite
          WHERE etablissement_id = $1 AND evenement_id = $2 AND etat = 'vient' AND id IS DISTINCT FROM $3",
    )
    .bind(etab)
    .bind(evenement)
    .bind(sauf)
    .fetch_one(conn)
    .await
    .map_err(db)
}

async fn avertir(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
    evenement: Uuid,
    titre: &str,
    corps: &str,
    cle: String,
) -> Result<(), EntDbError> {
    notifier_personne(
        conn,
        EnvoiAPlanifier {
            etablissement_id: etab,
            user_id: user,
            kind: "annonce",
            titre,
            corps,
            eleve_id: None,
            notification_id: None,
            source_type: "systeme",
            source_id: evenement,
            cle_dedup: cle,
            droit_requis: None,
            regroupable: false,
            canaux_voulus: &["email", "push"],
        },
        Uuid::new_v4(),
        Utc::now(),
    )
    .await?;
    Ok(())
}

/// Sert la liste d'attente dans l'ordre : on s'arrête au premier qui ne tient pas.
async fn promouvoir(
    conn: &mut PgConnection,
    etab: Uuid,
    evenement: Uuid,
    places: Option<i32>,
) -> Result<(), EntDbError> {
    loop {
        let premier: Option<(Uuid, Option<Uuid>, i16)> = sqlx::query_as(
            "SELECT id, personne_id, accompagnants FROM ent_evt_invite
              WHERE etablissement_id = $1 AND evenement_id = $2 AND etat = 'attente'
              ORDER BY attente_depuis, id LIMIT 1",
        )
        .bind(etab)
        .bind(evenement)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        let Some((id, personne, acc)) = premier else {
            return Ok(());
        };
        let prises = places_prises(&mut *conn, etab, evenement, None).await?;
        if places.is_some_and(|p| prises + 1 + i64::from(acc) > i64::from(p)) {
            return Ok(());
        }
        sqlx::query(
            "UPDATE ent_evt_invite SET etat = 'vient', attente_depuis = NULL
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        if let Some(u) = personne {
            avertir(
                &mut *conn,
                etab,
                u,
                evenement,
                "Une place s'est libérée",
                "Votre réponse à une invitation est passée de la liste d'attente à « inscrit ». Voir dans l'ENT.",
                format!("evtplace:{id}:{}", Utc::now().timestamp()),
            )
            .await?;
        }
    }
}

/// Enregistre une réponse (le verrou de l'événement est déjà pris).
#[allow(clippy::too_many_arguments)]
async fn repondre(
    conn: &mut PgConnection,
    etab: Uuid,
    evenement: Uuid,
    invite: Uuid,
    r: &Reglage,
    vient: bool,
    accompagnants: i16,
    saisi_par: Option<Uuid>,
) -> Result<(), EntDbError> {
    let (avant, acc_avant): (String, i16) = sqlx::query_as(
        "SELECT etat, accompagnants FROM ent_evt_invite
          WHERE etablissement_id = $1 AND evenement_id = $2 AND id = $3",
    )
    .bind(etab)
    .bind(evenement)
    .bind(invite)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    let (etat, acc) = if !vient {
        ("ne_vient_pas", 0)
    } else {
        // Réduire ou garder son nombre reste possible même si le maximum a baissé depuis.
        let garde = avant == "vient" && accompagnants <= acc_avant;
        if accompagnants < 0 || (accompagnants > r.accompagnants_max && !garde) {
            return Err(invalide("nombre d'accompagnants non autorisé"));
        }
        let autres = places_prises(&mut *conn, etab, evenement, Some(invite)).await?;
        let tient = r
            .places
            .is_none_or(|p| autres + 1 + i64::from(accompagnants) <= i64::from(p));
        let devant: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_evt_invite o, ent_evt_invite m
              WHERE m.etablissement_id = $1 AND m.id = $3 AND o.etablissement_id = $1 AND o.evenement_id = $2
                AND o.id <> m.id AND o.etat = 'attente'
                AND (m.attente_depuis IS NULL OR o.attente_depuis < m.attente_depuis))",
        )
        .bind(etab)
        .bind(evenement)
        .bind(invite)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        if garde || (tient && (avant == "vient" || r.places.is_none() || !devant)) {
            ("vient", accompagnants)
        } else if avant == "vient" {
            return Err(conflit(
                "il ne reste pas assez de places ; votre réponse précédente est conservée",
            ));
        } else {
            ("attente", accompagnants)
        }
    };
    sqlx::query(
        "UPDATE ent_evt_invite SET etat = $3, accompagnants = $4, repondu_le = now(), saisi_par_user_id = $5,
                attente_depuis = CASE WHEN $3 = 'attente' THEN coalesce(attente_depuis, clock_timestamp()) END
          WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(invite)
    .bind(etat)
    .bind(acc)
    .bind(saisi_par)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    promouvoir(conn, etab, evenement, r.places).await
}

const MIENNES: &str =
    "SELECT i.id, i.evenement_id, v.titre, v.debut, coalesce(s.libelle, v.lieu_texte) AS lieu, iv.message,
        i.etat, i.accompagnants, iv.accompagnants_max, iv.reponse_avant AS repondre_avant,
        (iv.etat <> 'ouverte' OR v.statut <> 'publie' OR v.debut <= now()
         OR coalesce(iv.reponse_avant <= now(), false)) AS close
   FROM ent_evt_invite i
   JOIN ent_evt_invitation iv ON iv.etablissement_id = i.etablissement_id AND iv.evenement_id = i.evenement_id
   JOIN ent_agenda_evenement v ON v.etablissement_id = i.etablissement_id AND v.id = i.evenement_id
   LEFT JOIN ent_salle s ON s.etablissement_id = v.etablissement_id AND s.id = v.salle_id
  WHERE i.etablissement_id = $1 AND i.personne_id = $2 AND iv.etat <> 'brouillon'
    AND v.statut IN ('publie', 'clos')";

#[derive(sqlx::FromRow)]
struct LigneMienne {
    id: Uuid,
    evenement_id: Uuid,
    titre: String,
    debut: DateTime<Utc>,
    lieu: Option<String>,
    message: String,
    etat: String,
    accompagnants: i16,
    accompagnants_max: i16,
    repondre_avant: Option<DateTime<Utc>>,
    close: bool,
}

impl From<LigneMienne> for MonInvitationDto {
    fn from(l: LigneMienne) -> Self {
        Self {
            id: l.id,
            evenement_id: l.evenement_id,
            titre: l.titre,
            debut: l.debut,
            lieu: l.lieu,
            message: l.message,
            etat: l.etat,
            accompagnants: l.accompagnants,
            accompagnants_max: l.accompagnants_max,
            repondre_avant: l.repondre_avant,
            close: l.close,
        }
    }
}

impl PgEnt {
    async fn evt_inv_exiger(&self, etab: Uuid, actor: Uuid, role: &str) -> Result<(), EntDbError> {
        for a in [Action::AgendaEvenementsPublier, Action::InscriptionsGerer] {
            if self.a_action_etablissement(etab, actor, role, a).await? {
                return Ok(());
            }
        }
        Err(EntDbError::Forbidden)
    }

    // -- Invités avec compte -----------------------------------------------------

    pub async fn evt_inv_miennes(
        &self,
        etab: Uuid,
        user: Uuid,
    ) -> Result<Vec<MonInvitationDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<LigneMienne> = sqlx::query_as(&format!(
            "{MIENNES} AND v.fin > now() - interval '1 day' ORDER BY v.debut, i.id"
        ))
        .bind(etab)
        .bind(user)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        commit(tx).await?;
        Ok(l.into_iter().map(Into::into).collect())
    }

    pub async fn evt_inv_repondre(
        &self,
        etab: Uuid,
        user: Uuid,
        invite: Uuid,
        b: &ReponseInvitationBody,
    ) -> Result<MonInvitationDto, EntDbError> {
        let sql = format!("{MIENNES} AND i.id = $3");
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let evenement: Uuid = sqlx::query_scalar(
            "SELECT evenement_id FROM ent_evt_invite
              WHERE etablissement_id = $1 AND personne_id = $2 AND id = $3",
        )
        .bind(etab)
        .bind(user)
        .bind(invite)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        verrouiller(&mut tx, evenement).await?;
        let avant: LigneMienne = sqlx::query_as(&sql)
            .bind(etab)
            .bind(user)
            .bind(invite)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if avant.close {
            return Err(conflit("les réponses sont closes"));
        }
        let r = reglage(&mut tx, etab, evenement)
            .await?
            .ok_or_else(introuvable)?;
        repondre(
            &mut tx,
            etab,
            evenement,
            invite,
            &r,
            b.vient,
            b.accompagnants,
            None,
        )
        .await?;
        let apres: LigneMienne = sqlx::query_as(&sql)
            .bind(etab)
            .bind(user)
            .bind(invite)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        commit(tx).await?;
        Ok(apres.into())
    }

    // -- Équipe ------------------------------------------------------------------

    pub async fn evt_inv_evenements(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<EvenementInvitableDto>, EntDbError> {
        self.evt_inv_exiger(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, DateTime<Utc>, Option<String>)> = sqlx::query_as(
            "SELECT v.id, v.titre, v.debut, iv.etat FROM ent_agenda_evenement v
               LEFT JOIN ent_evt_invitation iv ON iv.etablissement_id = v.etablissement_id AND iv.evenement_id = v.id
              WHERE v.etablissement_id = $1
                AND (v.confidentialite <> 'restreint' OR v.organisateur_user_id = $2)
                AND ((v.statut = 'publie' AND v.fin > now() - interval '1 day')
                     OR (iv.evenement_id IS NOT NULL AND v.fin > now() - interval '60 days'))
              ORDER BY v.debut LIMIT 200",
        )
        .bind(etab)
        .bind(actor)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        commit(tx).await?;
        Ok(l.into_iter()
            .map(|(evenement_id, titre, debut, etat)| EvenementInvitableDto {
                evenement_id,
                titre,
                debut,
                etat,
            })
            .collect())
    }

    pub async fn evt_inv_tableau(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<TableauInvitationDto, EntDbError> {
        self.evt_inv_exiger(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = evenement(&mut tx, etab, actor, id).await?;
        let r = reglage(&mut tx, etab, id).await?;
        type Ligne = (
            Uuid,
            Option<Uuid>,
            String,
            bool,
            String,
            i16,
            Option<i16>,
        );
        let lignes: Vec<Ligne> = sqlx::query_as(
            "SELECT i.id, i.eleve_id,
                    coalesce(i.nom, nullif(btrim(u.display_name), ''), 'Compte sans nom') AS qui,
                    i.personne_id IS NULL, i.etat, i.accompagnants, i.presents
               FROM ent_evt_invite i LEFT JOIN ent_user u ON u.id = i.personne_id
              WHERE i.etablissement_id = $1 AND i.evenement_id = $2
              ORDER BY qui, i.id",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        commit(tx).await?;

        let eleves: Vec<Uuid> = lignes.iter().filter_map(|l| l.1).collect();
        let caches: HashSet<Uuid> = self
            .eleves_caches_au_tiers(etab, actor, role, &eleves)
            .await?
            .into_iter()
            .collect();
        let compte = |etat: &str| lignes.iter().filter(|l| l.4 == etat).count() as i64;
        let (sans_reponse, refus, en_attente) = (
            compte("invite"),
            compte("ne_vient_pas"),
            compte("attente"),
        );
        let places_prises = lignes
            .iter()
            .filter(|l| l.4 == "vient")
            .map(|l| 1 + i64::from(l.5))
            .sum();
        let presents = lignes.iter().filter_map(|l| l.6).map(i64::from).sum();
        let total = lignes.len();
        let invites: Vec<LigneInviteDto> = lignes
            .into_iter()
            .filter(|l| !l.1.is_some_and(|x| caches.contains(&x)))
            .map(|l| LigneInviteDto {
                id: l.0,
                nom: l.2,
                externe: l.3,
                etat: l.4,
                accompagnants: l.5,
                presents: l.6,
            })
            .collect();
        let (etat, reglage) = match r {
            Some(r) => (
                r.etat,
                ReglageInvitationBody {
                    places: r.places,
                    accompagnants_max: r.accompagnants_max,
                    reponse_avant: r.reponse_avant,
                    message: r.message,
                },
            ),
            None => ("aucune".to_string(), ReglageInvitationBody::default()),
        };
        Ok(TableauInvitationDto {
            evenement_id: id,
            titre: e.titre,
            debut: e.debut,
            etat,
            reglage,
            masques: (total - invites.len()) as i64,
            invites,
            sans_reponse,
            refus,
            en_attente,
            places_prises,
            presents,
        })
    }

    /// Crée ou modifie l'invitation d'un événement publié.
    pub async fn evt_inv_regler(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &ReglageInvitationBody,
    ) -> Result<(), EntDbError> {
        self.evt_inv_exiger(etab, actor, role).await?;
        if b.places.is_some_and(|p| p < 1) {
            return Err(invalide("nombre de places : au moins une"));
        }
        if !(0..=20).contains(&b.accompagnants_max) {
            return Err(invalide("accompagnants : de 0 à 20"));
        }
        let message = b.message.replace('\r', "");
        if message.chars().count() > 2000 {
            return Err(invalide("message trop long"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        verrouiller(&mut tx, id).await?;
        let e = evenement(&mut tx, etab, actor, id).await?;
        if e.statut != "publie" {
            return Err(conflit("l'événement n'est pas ouvert aux invitations"));
        }
        sqlx::query(
            "INSERT INTO ent_evt_invitation (evenement_id, etablissement_id, places, accompagnants_max,
                    reponse_avant, message, cree_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7)
             ON CONFLICT (evenement_id) DO UPDATE SET places = EXCLUDED.places,
                    accompagnants_max = EXCLUDED.accompagnants_max, reponse_avant = EXCLUDED.reponse_avant,
                    message = EXCLUDED.message, maj_le = now()",
        )
        .bind(id)
        .bind(etab)
        .bind(b.places)
        .bind(b.accompagnants_max)
        .bind(b.reponse_avant)
        .bind(message.trim())
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        promouvoir(&mut tx, etab, id, b.places).await?;
        tracer(
            &mut tx,
            etab,
            actor,
            role,
            "evt_inv_regler",
            "Invitation à un événement réglée",
        )
        .await?;
        commit(tx).await
    }

    /// Ouvre (ou rouvre) les réponses et reprend les participants actuels de l'événement ; chaque nouvel invité
    /// est averti une fois. Rend le nombre d'invités ajoutés.
    pub async fn evt_inv_ouvrir(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<i64, EntDbError> {
        self.evt_inv_exiger(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        verrouiller(&mut tx, id).await?;
        let e = evenement(&mut tx, etab, actor, id).await?;
        if e.statut != "publie" || e.debut <= Utc::now() {
            return Err(conflit("l'événement n'est pas ouvert aux invitations"));
        }
        let n = sqlx::query(
            "UPDATE ent_evt_invitation SET etat = 'ouverte', maj_le = now()
              WHERE etablissement_id = $1 AND evenement_id = $2",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        // Un participant retiré de l'événement et qui n'a pas répondu n'est plus invité.
        sqlx::query(
            "DELETE FROM ent_evt_invite i WHERE i.etablissement_id = $1 AND i.evenement_id = $2
                AND i.personne_id IS NOT NULL AND i.etat = 'invite'
                AND NOT EXISTS (SELECT 1 FROM ent_agenda_participant p WHERE p.etablissement_id = i.etablissement_id
                      AND p.evenement_id = i.evenement_id AND p.user_id = i.personne_id)",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let nouveaux: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "INSERT INTO ent_evt_invite (id, etablissement_id, evenement_id, personne_id, eleve_id)
             SELECT gen_random_uuid(), p.etablissement_id, p.evenement_id, p.user_id, p.eleve_contexte_id
               FROM ent_agenda_participant p
              WHERE p.etablissement_id = $1 AND p.evenement_id = $2 AND p.role <> 'organisateur'
             ON CONFLICT (etablissement_id, evenement_id, personne_id) WHERE personne_id IS NOT NULL DO NOTHING
             RETURNING id, personne_id",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (invite, user) in &nouveaux {
            avertir(
                &mut tx,
                etab,
                *user,
                id,
                "Invitation",
                "Une invitation de l'établissement vous attend dans l'ENT.",
                format!("evtinv:{invite}"),
            )
            .await?;
        }
        tracer(
            &mut tx,
            etab,
            actor,
            role,
            "evt_inv_ouvrir",
            "Invitation à un événement ouverte",
        )
        .await?;
        commit(tx).await?;
        Ok(nouveaux.len() as i64)
    }

    pub async fn evt_inv_clore(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.evt_inv_exiger(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        evenement(&mut tx, etab, actor, id).await?;
        let n = sqlx::query(
            "UPDATE ent_evt_invitation SET etat = 'close', maj_le = now()
              WHERE etablissement_id = $1 AND evenement_id = $2",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tracer(
            &mut tx,
            etab,
            actor,
            role,
            "evt_inv_clore",
            "Invitation à un événement close",
        )
        .await?;
        commit(tx).await
    }

    /// Relance les comptes sans réponse (un avis au plus par jour et par personne).
    pub async fn evt_inv_relancer(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<i64, EntDbError> {
        self.evt_inv_exiger(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        verrouiller(&mut tx, id).await?;
        let e = evenement(&mut tx, etab, actor, id).await?;
        let ouverte = reglage(&mut tx, etab, id).await?.is_some_and(|r| {
            r.etat == "ouverte" && r.reponse_avant.is_none_or(|d| d > Utc::now())
        });
        if !ouverte || e.statut != "publie" || e.debut <= Utc::now() {
            return Err(conflit("les réponses sont closes"));
        }
        let cibles: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT id, personne_id FROM ent_evt_invite
              WHERE etablissement_id = $1 AND evenement_id = $2 AND etat = 'invite' AND personne_id IS NOT NULL",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let jour: chrono::NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
            .bind(etab)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        for (invite, user) in &cibles {
            avertir(
                &mut tx,
                etab,
                *user,
                id,
                "Rappel : invitation sans réponse",
                "Une invitation de l'établissement attend votre réponse dans l'ENT.",
                format!("evtrel:{invite}:{jour}"),
            )
            .await?;
        }
        tracer(
            &mut tx,
            etab,
            actor,
            role,
            "evt_inv_relancer",
            "Invitation à un événement relancée",
        )
        .await?;
        commit(tx).await?;
        Ok(cibles.len() as i64)
    }

    /// Noms sans compte, collés ou issus d'un tableur.
    pub async fn evt_inv_importer(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &ImportInvitesBody,
    ) -> Result<ImportInvitesDto, EntDbError> {
        self.evt_inv_exiger(etab, actor, role).await?;
        let lignes: Vec<&str> = b
            .texte
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect();
        if lignes.len() > IMPORT_MAX {
            return Err(invalide("au plus 2000 lignes à la fois"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        verrouiller(&mut tx, id).await?;
        evenement(&mut tx, etab, actor, id).await?;
        if reglage(&mut tx, etab, id).await?.is_none() {
            return Err(conflit("réglez d'abord l'invitation"));
        }
        let deja: Vec<(String, String)> = sqlx::query_as(
            "SELECT lower(nom), lower(coalesce(courriel, '')) FROM ent_evt_invite
              WHERE etablissement_id = $1 AND evenement_id = $2 AND personne_id IS NULL",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut vus: HashSet<(String, String)> = deja.into_iter().collect();
        let mut bilan = ImportInvitesDto {
            ajoutes: 0,
            doublons: 0,
            rejetes: 0,
        };
        for l in lignes {
            let mut champs = l.split([';', '\t']).map(str::trim);
            let nom = champs.next().unwrap_or_default();
            let courriel = champs.next().unwrap_or_default();
            let courriel = if courriel.is_empty() {
                None
            } else {
                match normaliser_email(courriel) {
                    Ok(c) => Some(c),
                    Err(_) => {
                        bilan.rejetes += 1;
                        continue;
                    }
                }
            };
            if nom.is_empty() || nom.chars().count() > 120 {
                bilan.rejetes += 1;
                continue;
            }
            let cle = (
                nom.to_lowercase(),
                courriel.clone().unwrap_or_default().to_lowercase(),
            );
            if !vus.insert(cle) {
                bilan.doublons += 1;
                continue;
            }
            sqlx::query(
                "INSERT INTO ent_evt_invite (id, etablissement_id, evenement_id, nom, courriel, saisi_par_user_id)
                 VALUES ($1,$2,$3,$4,$5,$6)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(nom)
            .bind(courriel)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            bilan.ajoutes += 1;
        }
        tracer(
            &mut tx,
            etab,
            actor,
            role,
            "evt_inv_importer",
            "Invités saisis pour un événement",
        )
        .await?;
        commit(tx).await?;
        Ok(bilan)
    }

    /// Réponse reçue par le secrétariat : ni la date limite ni la clôture ne s'appliquent.
    pub async fn evt_inv_saisir(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        invite: Uuid,
        b: &ReponseInvitationBody,
    ) -> Result<(), EntDbError> {
        self.evt_inv_exiger(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        verrouiller(&mut tx, id).await?;
        if evenement(&mut tx, etab, actor, id).await?.statut == "annule" {
            return Err(conflit("l'événement est annulé"));
        }
        let r = reglage(&mut tx, etab, id).await?.ok_or_else(introuvable)?;
        repondre(
            &mut tx,
            etab,
            id,
            invite,
            &r,
            b.vient,
            b.accompagnants,
            Some(actor),
        )
        .await?;
        tracer(
            &mut tx,
            etab,
            actor,
            role,
            "evt_inv_saisir",
            "Réponse à une invitation saisie",
        )
        .await?;
        commit(tx).await
    }

    /// Pointage à l'entrée.
    pub async fn evt_inv_pointer(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        invite: Uuid,
        presents: Option<i16>,
    ) -> Result<(), EntDbError> {
        self.evt_inv_exiger(etab, actor, role).await?;
        if presents.is_some_and(|p| !(0..=21).contains(&p)) {
            return Err(invalide("personnes entrées : de 0 à 21"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        evenement(&mut tx, etab, actor, id).await?;
        let n = sqlx::query(
            "UPDATE ent_evt_invite SET presents = $4
              WHERE etablissement_id = $1 AND evenement_id = $2 AND id = $3",
        )
        .bind(etab)
        .bind(id)
        .bind(invite)
        .bind(presents)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        commit(tx).await
    }

    /// Liste (émargement) en tableur, formules neutralisées, élèves protégés écartés ; export journalisé.
    pub async fn evt_inv_csv(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<String, EntDbError> {
        let t = self.evt_inv_tableau(etab, actor, role, id).await?;
        let mut csv = ligne_csv(&["Nom", "Compte", "Réponse", "Accompagnants", "Présents"]);
        for i in &t.invites {
            csv.push_str(&ligne_csv(&[
                &i.nom,
                if i.externe { "non" } else { "oui" },
                match i.etat.as_str() {
                    "vient" => "vient",
                    "ne_vient_pas" => "ne vient pas",
                    "attente" => "liste d'attente",
                    _ => "sans réponse",
                },
                &i.accompagnants.to_string(),
                &i.presents.map(|p| p.to_string()).unwrap_or_default(),
            ]));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        tracer(
            &mut tx,
            etab,
            actor,
            role,
            "evt_inv_exporter",
            "Liste des invités exportée",
        )
        .await?;
        commit(tx).await?;
        Ok(csv)
    }
}
