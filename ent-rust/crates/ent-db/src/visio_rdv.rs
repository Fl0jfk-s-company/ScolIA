//! Visio (socle 33), lot VI1c « rendez-vous » : entrer dans la salle d'un rendez-vous de la rencontre parents-professeurs
//! (`ent_creneau_rdv`, socle 19), admettre depuis la salle d'attente, et obtenir le jeton du serveur média.
//!
//! * Les participants attendus sont **lus dans le rendez-vous** (R-VI4) : l'enseignant du créneau est l'hôte (R-VI5, droit
//!   `visio.entrer`), le parent qui a réservé est le participant (aucun droit de catalogue : les familles n'en ont pas,
//!   c'est la réservation qui fait foi) ; toute autre personne reçoit « introuvable ».
//! * La salle d'un rendez-vous a toujours une **salle d'attente** (R-VI8) : le parent attend que l'hôte l'admette ; l'hôte
//!   ouvre la session en arrivant ; aucun jeton n'est émis avant l'admission (R-VI2).
//! * Le contrôle de l'horaire et des rôles est celui de la crate pure `ent-visio` (`controler_entree`).
//! * Le nom affiché est le nom d'usage du compte, jamais l'adresse électronique (R-VI9) ; à défaut : « Hôte » ou « Parent ».
//!
//! Chaque fonction `*_a` reçoit l'instant : aucun test ne dépend de l'heure réelle.

use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Duration, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_visio::port::{DemandeJeton, JetonMedia, ServeurMedia};
use ent_visio::regles::{
    controler_entree, entree_pour, nom_media, DemandeEntree, VALIDITE_JETON_SECONDES,
};
use ent_visio::{CauseFermeture, Contexte, Qualite, RoleSalle};
use uuid::Uuid;

/// Résultat d'une demande d'entrée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntreeVisio {
    /// Le parent attend d'être admis par l'hôte : aucun jeton.
    EnAttente { salle_id: Uuid, session_id: Uuid },
    /// Entrée permise : le jeton (2 minutes) et le nom opaque de la salle pour le client média.
    Admis {
        salle_id: Uuid,
        session_id: Uuid,
        role: RoleSalle,
        nom_media: String,
        jeton: JetonMedia,
    },
}

struct Creneau {
    enseignant: Uuid,
    reserve_par: Option<Uuid>,
    debut: DateTime<Utc>,
    fin: DateTime<Utc>,
    reserve: bool,
}

impl PgEnt {
    async fn visio_creneau(&self, etab: Uuid, creneau_id: Uuid) -> Result<Creneau, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(Uuid, Option<Uuid>, DateTime<Utc>, DateTime<Utc>, String)> = sqlx::query_as(
            "SELECT enseignant_user_id, reserve_par_user_id, debut, fin, statut FROM ent_creneau_rdv \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(creneau_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let (enseignant, reserve_par, debut, fin, statut) =
            l.ok_or(EntDbError::Domain(DomainError::NotFound))?;
        Ok(Creneau {
            enseignant,
            reserve_par,
            debut,
            fin,
            reserve: statut == "reserve",
        })
    }

    pub(crate) async fn visio_nom_usage(
        &self,
        etab: Uuid,
        user: Uuid,
        defaut: &str,
    ) -> Result<String, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n: Option<(Option<String>,)> = sqlx::query_as(
            "SELECT u.display_name FROM ent_user u JOIN ent_membership m ON m.user_id = u.id AND m.etablissement_id = $1 \
              WHERE u.id = $2",
        )
        .bind(etab)
        .bind(user)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(n.and_then(|(d,)| d)
            .map(|d| d.trim().to_string())
            .filter(|d| !d.is_empty())
            .unwrap_or_else(|| defaut.to_string()))
    }

    /// Entrer dans la salle du rendez-vous `creneau_id`. L'hôte ouvre la session et entre ; le parent attend l'admission.
    pub async fn visio_rejoindre_rdv_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        creneau_id: Uuid,
        serveur: &(dyn ServeurMedia + Sync),
        maintenant: DateTime<Utc>,
    ) -> Result<EntreeVisio, EntDbError> {
        let c = self.visio_creneau(etab, creneau_id).await?;
        if !c.reserve {
            return Err(EntDbError::Domain(DomainError::NotFound));
        }
        let (qualite, role_salle, defaut) = if actor == c.enseignant {
            // L'hôte est un personnel : le droit `visio.entrer` du modèle s'applique.
            self.fin_exiger(etab, actor, role, Action::VisioEntrer)
                .await?;
            (Qualite::Personnel, RoleSalle::Hote, "Hôte")
        } else if c.reserve_par == Some(actor) && role == "parent" {
            // Une famille n'a aucun droit de catalogue (D-017) : le rendez-vous qu'elle a réservé fait foi.
            (Qualite::Parent, RoleSalle::Participant, "Parent")
        } else {
            // Ni l'hôte ni le parent du créneau : on ne dit pas que la salle existe.
            return Err(EntDbError::Domain(DomainError::NotFound));
        };
        controler_entree(&DemandeEntree {
            contexte: Contexte::Rdv,
            qualite,
            role: role_salle,
            attendu: true,
            exclu_de_la_session: false,
            maintenant,
            debut: c.debut,
            fin: c.fin,
        })
        .map_err(|r| refus(r.message()))?;
        let salle = self
            .visio_salle_pour_a(etab, Contexte::Rdv, creneau_id, Some(actor), maintenant)
            .await?;
        let session = self.visio_session_ouverte(etab, salle.id).await?;
        let session_id = match (session, role_salle) {
            (Some(s), _) => s,
            (None, RoleSalle::Hote) => {
                self.visio_ouvrir_session_a(etab, salle.id, actor, c.debut, c.fin, maintenant)
                    .await?
            }
            (None, _) => return Err(conflit("l'hôte n'est pas encore arrivé")),
        };
        let admis = self
            .visio_participation_admise(etab, session_id, actor)
            .await?;
        match (role_salle, admis) {
            (RoleSalle::Hote, None) => {
                self.visio_entrer_a(
                    etab,
                    session_id,
                    actor,
                    RoleSalle::Hote,
                    Some(actor),
                    maintenant,
                )
                .await?;
            }
            (_, None) => {
                self.visio_entrer_a(etab, session_id, actor, role_salle, None, maintenant)
                    .await?;
                return Ok(EntreeVisio::EnAttente {
                    salle_id: salle.id,
                    session_id,
                });
            }
            (_, Some(false)) => {
                return Ok(EntreeVisio::EnAttente {
                    salle_id: salle.id,
                    session_id,
                })
            }
            (_, Some(true)) => {}
        }
        let nom = self.visio_nom_usage(etab, actor, defaut).await?;
        let droits = entree_pour(qualite, role_salle);
        let nom_salle = nom_media(salle.cle_media);
        let jeton = serveur
            .emettre_jeton(&DemandeJeton {
                salle: nom_salle.clone(),
                identite: actor,
                nom_affiche: nom,
                role: role_salle,
                peut_publier: droits.peut_publier,
                peut_partager_ecran: droits.peut_partager_ecran,
                peut_moderer: droits.peut_moderer,
                micro: droits.peut_publier,
                camera: droits.peut_publier,
                donnees: droits.peut_publier,
                valide_jusqu_a: maintenant + Duration::seconds(VALIDITE_JETON_SECONDES),
            })
            .map_err(|_| conflit("le serveur de visioconférence est indisponible"))?;
        Ok(EntreeVisio::Admis {
            salle_id: salle.id,
            session_id,
            role: role_salle,
            nom_media: nom_salle,
            jeton,
        })
    }

    /// L'hôte du rendez-vous admet la personne qui attend (R-VI8).
    pub async fn visio_admettre_rdv_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        creneau_id: Uuid,
        personne: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::VisioAnimer)
            .await?;
        let c = self.visio_creneau(etab, creneau_id).await?;
        if actor != c.enseignant || !c.reserve {
            return Err(EntDbError::Domain(DomainError::NotFound));
        }
        let salle = self
            .visio_salle_pour_a(etab, Contexte::Rdv, creneau_id, Some(actor), maintenant)
            .await?;
        let session = self
            .visio_session_ouverte(etab, salle.id)
            .await?
            .ok_or_else(|| conflit("aucune session ouverte"))?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_visio_participation SET admis_par = $4, updated_at = now() \
              WHERE etablissement_id = $1 AND session_id = $2 AND personne_id = $3 \
                AND sortie_le IS NULL AND exclu_par IS NULL AND admis_par IS NULL",
        )
        .bind(etab)
        .bind(session)
        .bind(personne)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(EntDbError::Domain(DomainError::NotFound));
        }
        sqlx::query(
            "INSERT INTO ent_visio_journal (id, etablissement_id, salle_id, session_id, acteur_personne_id, action_code, le) \
             VALUES ($1,$2,$3,$4,$5,'admission',$6)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(salle.id)
        .bind(session)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Le rendez-vous est annulé ou n'est plus réservé (R-VI3) : si sa salle a une session ouverte, on la ferme (cause
    /// `contexte_annule`, sorties de tous) puis on coupe la salle côté serveur média. À appeler **après** l'annulation
    /// réussie ; l'appelant a déjà contrôlé les droits. Sans salle ni session ouverte, rien à faire (`false`). L'état en
    /// base fait foi : un serveur média injoignable n'annule pas la fermeture (les jetons expirent en 2 minutes).
    pub async fn visio_fermer_rdv_annule_a(
        &self,
        etab: Uuid,
        creneau_id: Uuid,
        serveur: &(dyn ServeurMedia + Sync),
        maintenant: DateTime<Utc>,
    ) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let salle: Option<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT id, cle_media FROM ent_visio_salle WHERE etablissement_id = $1 AND contexte = $2 AND contexte_id = $3",
        )
        .bind(etab)
        .bind(Contexte::Rdv.code())
        .bind(creneau_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let Some((salle_id, cle_media)) = salle else {
            return Ok(false);
        };
        let Some(session) = self.visio_session_ouverte(etab, salle_id).await? else {
            return Ok(false);
        };
        self.visio_fermer_session_a(
            etab,
            session,
            CauseFermeture::ContexteAnnule,
            None,
            maintenant,
        )
        .await?;
        let _ = serveur.fermer(&nom_media(cle_media));
        Ok(true)
    }

    /// La session ouverte de la salle, s'il y en a une.
    pub(crate) async fn visio_session_ouverte(
        &self,
        etab: Uuid,
        salle_id: Uuid,
    ) -> Result<Option<Uuid>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_visio_session WHERE etablissement_id = $1 AND salle_id = $2 \
               AND ouverte_le IS NOT NULL AND fermee_le IS NULL",
        )
        .bind(etab)
        .bind(salle_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(s.map(|(i,)| i))
    }

    /// `None` : aucune participation en cours ; `Some(false)` : en attente ; `Some(true)` : admis.
    pub(crate) async fn visio_participation_admise(
        &self,
        etab: Uuid,
        session_id: Uuid,
        personne: Uuid,
    ) -> Result<Option<bool>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let p: Option<(bool,)> = sqlx::query_as(
            "SELECT admis_par IS NOT NULL FROM ent_visio_participation \
              WHERE etablissement_id = $1 AND session_id = $2 AND personne_id = $3 \
                AND sortie_le IS NULL AND exclu_par IS NULL ORDER BY entree_le DESC LIMIT 1",
        )
        .bind(etab)
        .bind(session_id)
        .bind(personne)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(p.map(|(a,)| a))
    }
}
