//! Visio (socle 33), lots VI1 (fin) et VI2 : entrer, salle d'attente, modération, chat éphémère, main levée,
//! signalement, appels entre personnels, réglages. Le serveur média est derrière le port [`ServeurMedia`] ; l'état en
//! base fait foi et une panne du serveur média ne défait jamais un geste (les jetons expirent en 2 minutes).
//! Toutes les fonctions reçoivent l'instant : aucun test ne dépend de l'heure réelle.

use crate::internat_nuit::{conflit, db, refus};
use crate::notif_modules::{notifier_comptes, Avis};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use crate::visio_classe_acces::{est_personnel, Acces};
use crate::visio_vi1::{journaliser, SalleVisio};
use chrono::{DateTime, Duration, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_visio::port::{DemandeJeton, DroitsMedia, JetonMedia, ServeurMedia};
use ent_visio::regles::{
    attente_exigee, composition_valide, controler_entree, entree_pour, fenetre, geste_permis,
    nom_media, role_permis, DemandeEntree, GesteMedia, FERMETURE_TOLERANCE_MIN,
    OUVERTURE_ANTICIPEE_MIN, VALIDITE_JETON_SECONDES,
};
use ent_visio::{cadre, CauseFermeture, Contexte, Qualite, RoleSalle};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

/// Ouverture anticipée maximale pour l'hôte (VIS-107, S-3303).
const HOTE_AVANCE_MIN: i64 = 30;
/// Durée d'une sonnerie (VIS-111).
const SONNERIE_SECONDES: i64 = 60;
/// Durée par défaut d'une session sans horaire propre.
const DUREE_DEFAUT_MIN: i64 = 60;
const REACTIONS: [&str; 5] = ["pouce", "applaudir", "rire", "coeur", "question"];
const MESSAGES_PAR_MINUTE: i64 = 20;

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntreeClasse {
    EnAttente {
        session_id: Uuid,
    },
    Admis {
        session_id: Uuid,
        role: RoleSalle,
        nom_media: String,
        jeton: JetonMedia,
    },
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ParticipantVisio {
    pub personne_id: Uuid,
    pub nom: String,
    pub role: String,
    pub invite: bool,
    pub admis: bool,
    pub main_levee: bool,
    pub parole_retiree: bool,
    pub partage_autorise: bool,
    pub interprete: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq, sqlx::FromRow)]
pub struct MessageVisio {
    pub id: Uuid,
    pub auteur_id: Uuid,
    pub destinataire_id: Option<Uuid>,
    pub nature: String,
    pub texte: String,
    pub le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EtatClasse {
    pub session_id: Uuid,
    pub fin_prevue: DateTime<Utc>,
    pub role: &'static str,
    pub verrouillee: bool,
    pub chat_ouvert: bool,
    pub micros_verrouilles: bool,
    pub cameras_verrouillees: bool,
    pub support_element_id: Option<Uuid>,
    pub participants: Vec<ParticipantVisio>,
    pub messages: Vec<MessageVisio>,
    /// Signalements non traités (hôtes seulement).
    pub signalements: Vec<(Uuid, String)>,
    /// Sous-groupe en cours de la personne.
    pub sous_groupe_id: Option<Uuid>,
}

/// Geste de modération de l'hôte (VIS-121 à VIS-128, VIS-149).
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(tag = "geste", rename_all = "snake_case")]
pub enum ModerationVisio {
    AdmettreTous,
    Cohote {
        personne_id: Uuid,
    },
    Parole {
        personne_id: Uuid,
        donnee: bool,
    },
    Partage {
        personne_id: Uuid,
        autorise: bool,
    },
    /// Couper une fois (sans verrou) : micro d'un participant ou de tous.
    CouperMicro {
        personne_id: Option<Uuid>,
    },
    EteindreCamera {
        personne_id: Uuid,
    },
    VerrouillerMicros {
        verrouille: bool,
    },
    VerrouillerCameras {
        verrouille: bool,
    },
    VerrouillerSalle {
        verrouille: bool,
    },
    Chat {
        ouvert: bool,
    },
    Exclure {
        personne_id: Uuid,
        motif_code: String,
    },
    Prolonger,
    BaisserMain {
        personne_id: Uuid,
    },
    TraiterSignalement {
        signalement_id: Uuid,
    },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, sqlx::FromRow)]
pub struct ReglagesVisio {
    pub enregistrement_cours_permis: bool,
    pub ouverture_anticipee_min: i16,
    pub fermeture_tolerance_min: i16,
    pub retard_seuil_min: i16,
    pub filigrane: bool,
}

impl Default for ReglagesVisio {
    fn default() -> Self {
        Self {
            enregistrement_cours_permis: false,
            ouverture_anticipee_min: 10,
            fermeture_tolerance_min: 15,
            retard_seuil_min: 10,
            filigrane: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SalleDuJour {
    pub contexte: &'static str,
    pub contexte_id: Uuid,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub hote: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq, sqlx::FromRow)]
pub struct AppelEntrant {
    pub appel_id: Uuid,
    pub conversation_id: Uuid,
    pub appelant: String,
    pub le: DateTime<Utc>,
}

/// Session ouverte, avec sa salle.
#[derive(Debug, Clone, sqlx::FromRow)]
pub(crate) struct SessionVisio {
    pub id: Uuid,
    pub salle_id: Uuid,
    pub hote_personne_id: Uuid,
    pub debut_prevu: DateTime<Utc>,
    pub fin_prevue: DateTime<Utc>,
    pub verrouillee: bool,
    pub chat_ouvert: bool,
    pub micros_verrouilles: bool,
    pub cameras_verrouillees: bool,
    pub support_element_id: Option<Uuid>,
    pub cle_media: Uuid,
    pub contexte: String,
    pub contexte_id: Uuid,
}

impl SessionVisio {
    pub(crate) fn contexte(&self) -> Result<Contexte, EntDbError> {
        Contexte::depuis_code(&self.contexte).ok_or_else(introuvable)
    }
    pub(crate) fn nom_media(&self) -> String {
        nom_media(self.cle_media)
    }
}

/// Ligne de participation en cours.
#[derive(Debug, Clone, sqlx::FromRow)]
pub(crate) struct Participation {
    pub qui: Uuid,
    pub invite: bool,
    pub role: String,
    pub qualite: Option<String>,
    pub admis: bool,
    pub parole_retiree: bool,
    pub partage_autorise: bool,
}

impl Participation {
    pub(crate) fn role(&self) -> RoleSalle {
        RoleSalle::depuis_code(&self.role).unwrap_or(RoleSalle::Observateur)
    }
    /// Sans qualité enregistrée (lot VI1c), l'hôte est un personnel et les autres un parent.
    pub(crate) fn qualite(&self) -> Qualite {
        self.qualite
            .as_deref()
            .and_then(Qualite::depuis_code)
            .unwrap_or(if self.role == "hote" {
                Qualite::Personnel
            } else {
                Qualite::Parent
            })
    }
    fn moderateur(&self) -> bool {
        matches!(self.role(), RoleSalle::Hote | RoleSalle::Cohote)
    }
}

const COLONNES_PART: &str =
    "COALESCE(personne_id, invite_id) AS qui, invite_id IS NOT NULL AS invite, role, qualite, \
    admis_par IS NOT NULL AS admis, parole_retiree, partage_autorise";

pub(crate) async fn participations(
    c: &mut PgConnection,
    etab: Uuid,
    session: Uuid,
) -> Result<Vec<Participation>, EntDbError> {
    sqlx::query_as(&format!(
        "SELECT {COLONNES_PART} FROM ent_visio_participation WHERE etablissement_id = $1 AND session_id = $2 \
           AND sortie_le IS NULL AND exclu_par IS NULL ORDER BY entree_le, id"
    ))
    .bind(etab)
    .bind(session)
    .fetch_all(c)
    .await
    .map_err(db)
}

/// Droits de publication d'une personne selon son rôle, sa qualité et les verrous de l'hôte (R-VI6, R-VI16).
pub(crate) fn droits_media(s: &SessionVisio, p: &Participation) -> DroitsMedia {
    let e = entree_pour(p.qualite(), p.role());
    let mineur = p.qualite().est_eleve_mineur();
    let publier = e.peut_publier && !p.parole_retiree;
    let libre = p.moderateur();
    DroitsMedia {
        micro: publier && (libre || !(mineur && s.micros_verrouilles)),
        camera: publier && (libre || !(mineur && s.cameras_verrouillees)),
        ecran: publier && (e.peut_partager_ecran || p.partage_autorise),
        donnees: publier && !mineur,
    }
}

impl PgEnt {
    pub(crate) async fn visio_session(
        &self,
        etab: Uuid,
        session_id: Uuid,
    ) -> Result<SessionVisio, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s: Option<SessionVisio> = sqlx::query_as(
            "SELECT se.id, se.salle_id, se.hote_personne_id, se.debut_prevu, se.fin_prevue, se.verrouillee, se.chat_ouvert, \
                    se.micros_verrouilles, se.cameras_verrouillees, se.support_element_id, sa.cle_media, sa.contexte, \
                    sa.contexte_id \
               FROM ent_visio_session se JOIN ent_visio_salle sa ON sa.etablissement_id = se.etablissement_id AND sa.id = se.salle_id \
              WHERE se.etablissement_id = $1 AND se.id = $2 AND se.ouverte_le IS NOT NULL AND se.fermee_le IS NULL",
        )
        .bind(etab)
        .bind(session_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        s.ok_or_else(introuvable)
    }

    pub async fn visio_reglages(&self, etab: Uuid) -> Result<ReglagesVisio, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<ReglagesVisio> = sqlx::query_as(
            "SELECT enregistrement_cours_permis, ouverture_anticipee_min, fermeture_tolerance_min, retard_seuil_min, filigrane \
               FROM ent_visio_reglage WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(r.unwrap_or_default())
    }

    /// Réglages de l'établissement (VIS-240), bornés par la base. L'enregistrement des cours reste désactivé par
    /// défaut ; son activation n'a d'effet qu'avec le lot VI8.
    pub async fn visio_regler(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        r: ReglagesVisio,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::VisioParametrer)
            .await?;
        if !(0..=30).contains(&r.ouverture_anticipee_min)
            || !(0..=60).contains(&r.fermeture_tolerance_min)
            || !(1..=60).contains(&r.retard_seuil_min)
        {
            return Err(refus("réglage hors bornes"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_visio_reglage (etablissement_id, enregistrement_cours_permis, ouverture_anticipee_min, \
               fermeture_tolerance_min, retard_seuil_min, filigrane) VALUES ($1,$2,$3,$4,$5,$6) \
             ON CONFLICT (etablissement_id) DO UPDATE SET enregistrement_cours_permis = EXCLUDED.enregistrement_cours_permis, \
               ouverture_anticipee_min = EXCLUDED.ouverture_anticipee_min, fermeture_tolerance_min = EXCLUDED.fermeture_tolerance_min, \
               retard_seuil_min = EXCLUDED.retard_seuil_min, filigrane = EXCLUDED.filigrane, updated_at = now()",
        )
        .bind(etab)
        .bind(r.enregistrement_cours_permis)
        .bind(r.ouverture_anticipee_min)
        .bind(r.fermeture_tolerance_min)
        .bind(r.retard_seuil_min)
        .bind(r.filigrane)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    async fn visio_session_de(
        &self,
        etab: Uuid,
        salle: Uuid,
    ) -> Result<Option<SessionVisio>, EntDbError> {
        match self.visio_session_ouverte(etab, salle).await? {
            Some(id) => Ok(Some(self.visio_session(etab, id).await?)),
            None => Ok(None),
        }
    }

    /// Entrer dans la salle d'un contexte (VIS-115). L'hôte ouvre la session ; les autres l'attendent, et passent par la
    /// salle d'attente quand le contexte ou leur qualité l'exige.
    #[allow(clippy::too_many_arguments)]
    pub async fn visio_classe_rejoindre_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        contexte: Contexte,
        contexte_id: Uuid,
        serveur: &(dyn ServeurMedia + Sync),
        maintenant: DateTime<Utc>,
    ) -> Result<EntreeClasse, EntDbError> {
        let mut acces = self
            .visio_classe_acces(etab, actor, role, contexte, contexte_id, maintenant)
            .await?;
        let salle: SalleVisio = self
            .visio_salle_pour_a(etab, contexte, contexte_id, Some(actor), maintenant)
            .await?;
        let mut session = self.visio_session_de(etab, salle.id).await?;
        // Appel entre personnels : celui qui lance tient la salle.
        if contexte == Contexte::Fil && session.as_ref().is_none_or(|s| s.hote_personne_id == actor)
        {
            acces.role = RoleSalle::Hote;
        }
        // Salle d'essai (VIS-252) : chacun ouvre la sienne, y compris un élève, qui y reste simple participant.
        let tient = acces.role == RoleSalle::Hote || contexte == Contexte::Essai;
        let (debut, fin) = match (&acces.horaire, &session) {
            (Some(h), _) => *h,
            (None, Some(s)) => (s.debut_prevu, s.fin_prevue),
            (None, None) if tient => (maintenant, maintenant + Duration::minutes(DUREE_DEFAUT_MIN)),
            (None, None) => return Err(conflit("l'hôte n'est pas encore arrivé")),
        };
        let fin = session.as_ref().map_or(fin, |s| s.fin_prevue.max(fin));
        // Les réglages déplacent la fenêtre autour de celle de la brique (10 min avant, 15 min après).
        let r = self.visio_reglages(etab).await?;
        let avance = if tient {
            HOTE_AVANCE_MIN
        } else {
            i64::from(r.ouverture_anticipee_min)
        };
        let debut_f = debut - Duration::minutes(avance - OUVERTURE_ANTICIPEE_MIN);
        let fin_f =
            fin + Duration::minutes(i64::from(r.fermeture_tolerance_min) - FERMETURE_TOLERANCE_MIN);
        controler_entree(&DemandeEntree {
            contexte,
            qualite: acces.qualite,
            role: acces.role,
            attendu: true,
            exclu_de_la_session: false,
            maintenant,
            debut: debut_f,
            fin: fin_f,
        })
        .map_err(|e| refus(e.message()))?;
        if session.is_none() {
            if !tient {
                return Err(conflit("l'hôte n'est pas encore arrivé"));
            }
            // Ouvrir un appel demande le droit d'appeler ; rejoindre l'appel en cours, non (VIS-110, VIS-112).
            if contexte == Contexte::Fil {
                self.fin_exiger(etab, actor, role, Action::VisioAppeler)
                    .await?;
            }
            let id = self
                .visio_ouvrir_session_a(etab, salle.id, actor, debut, fin, maintenant)
                .await?;
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            sqlx::query("UPDATE ent_visio_session SET chat_ouvert = $3 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .bind(salle.chat_ouvert)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            tx.commit().await.map_err(db)?;
            session = Some(self.visio_session(etab, id).await?);
        }
        let session = session.ok_or_else(introuvable)?;
        self.visio_classe_installer(etab, &session, actor, &acces, debut, serveur, maintenant)
            .await
    }

    /// Inscrit la personne dans la session (ou la retrouve) et rend le jeton si elle est admise.
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn visio_classe_installer(
        &self,
        etab: Uuid,
        session: &SessionVisio,
        actor: Uuid,
        acces: &Acces,
        debut: DateTime<Utc>,
        serveur: &(dyn ServeurMedia + Sync),
        maintenant: DateTime<Utc>,
    ) -> Result<EntreeClasse, EntDbError> {
        let contexte = session.contexte()?;
        role_permis(acces.qualite, acces.role).map_err(|e| refus(e.message()))?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Sérialise les entrées d'une même session.
        sqlx::query(
            "SELECT id FROM ent_visio_session WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(session.id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let (exclu,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_visio_participation WHERE etablissement_id = $1 AND session_id = $2 \
               AND personne_id = $3 AND exclu_par IS NOT NULL)",
        )
        .bind(etab)
        .bind(session.id)
        .bind(actor)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if exclu {
            journaliser(
                &mut tx,
                etab,
                Some(session.salle_id),
                Some(session.id),
                Some(actor),
                "jeton_refuse",
                maintenant,
            )
            .await?;
            tx.commit().await.map_err(db)?;
            return Err(conflit("vous ne pouvez plus rejoindre cette session"));
        }
        let presents = participations(&mut tx, etab, session.id).await?;
        let moi = presents.iter().find(|p| p.qui == actor).cloned();
        let moi = match moi {
            Some(p) => {
                if p.admis {
                    // Seconde connexion de la même personne : la nouvelle remplace l'ancienne côté serveur média (CVI-05).
                    journaliser(
                        &mut tx,
                        etab,
                        Some(session.salle_id),
                        Some(session.id),
                        Some(actor),
                        "double_connexion",
                        maintenant,
                    )
                    .await?;
                }
                p
            }
            None => {
                if session.verrouillee && acces.role != RoleSalle::Hote {
                    return Err(conflit("la salle est verrouillée"));
                }
                let admis = acces.role == RoleSalle::Hote
                    || acces.role == RoleSalle::Cohote
                    || !attente_exigee(contexte, acces.qualite, maintenant, debut);
                if admis {
                    let mut compo: Vec<Qualite> = presents
                        .iter()
                        .filter(|p| p.admis)
                        .map(Participation::qualite)
                        .collect();
                    compo.push(acces.qualite);
                    composition_valide(contexte, &compo).map_err(|e| conflit(e.message()))?;
                }
                let reconnexions: (i64,) = sqlx::query_as(
                    "SELECT count(*) FROM ent_visio_participation WHERE etablissement_id = $1 AND session_id = $2 AND personne_id = $3",
                )
                .bind(etab)
                .bind(session.id)
                .bind(actor)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                sqlx::query(
                    "INSERT INTO ent_visio_participation (id, etablissement_id, session_id, personne_id, role, qualite, entree_le, \
                       admis_par, deconnexions) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
                )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(session.id)
                .bind(actor)
                .bind(acces.role.code())
                .bind(acces.qualite.code())
                .bind(maintenant)
                .bind(admis.then_some(actor))
                .bind(reconnexions.0 as i32)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                journaliser(
                    &mut tx,
                    etab,
                    Some(session.salle_id),
                    Some(session.id),
                    Some(actor),
                    "entree",
                    maintenant,
                )
                .await?;
                Participation {
                    qui: actor,
                    invite: false,
                    role: acces.role.code().to_string(),
                    qualite: Some(acces.qualite.code().to_string()),
                    admis,
                    parole_retiree: false,
                    partage_autorise: false,
                }
            }
        };
        tx.commit().await.map_err(db)?;
        if !moi.admis {
            return Ok(EntreeClasse::EnAttente {
                session_id: session.id,
            });
        }
        let nom = self.visio_nom_usage(etab, actor, "Participant").await?;
        let jeton =
            self.visio_classe_jeton(session, &moi, session.nom_media(), nom, serveur, maintenant)?;
        Ok(EntreeClasse::Admis {
            session_id: session.id,
            role: moi.role(),
            nom_media: session.nom_media(),
            jeton,
        })
    }

    /// Jeton de 2 minutes, droits minimaux du rôle et des verrous (R-VI2).
    pub(crate) fn visio_classe_jeton(
        &self,
        session: &SessionVisio,
        p: &Participation,
        salle: String,
        nom: String,
        serveur: &(dyn ServeurMedia + Sync),
        maintenant: DateTime<Utc>,
    ) -> Result<JetonMedia, EntDbError> {
        let d = droits_media(session, p);
        serveur
            .emettre_jeton(&DemandeJeton {
                salle,
                identite: p.qui,
                nom_affiche: nom,
                role: p.role(),
                peut_publier: d.micro || d.camera || d.ecran,
                peut_partager_ecran: d.ecran,
                peut_moderer: entree_pour(p.qualite(), p.role()).peut_moderer,
                micro: d.micro,
                camera: d.camera,
                donnees: d.donnees,
                valide_jusqu_a: maintenant + Duration::seconds(VALIDITE_JETON_SECONDES),
            })
            .map_err(|_| conflit("le serveur de visioconférence est indisponible"))
    }

    /// La participation en cours et admise de l'acteur ; « conflit » s'il patiente, « introuvable » sinon.
    pub(crate) async fn visio_classe_moi(
        &self,
        etab: Uuid,
        session_id: Uuid,
        actor: Uuid,
    ) -> Result<(SessionVisio, Participation, Vec<Participation>), EntDbError> {
        let s = self.visio_session(etab, session_id).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let tous = participations(&mut tx, etab, session_id).await?;
        tx.commit().await.map_err(db)?;
        let moi = tous
            .iter()
            .find(|p| p.qui == actor)
            .cloned()
            .ok_or_else(introuvable)?;
        // Mise à part le temps d'un point individuel (VIS-187) ou pas encore admise : dite, pour que l'écran attende.
        if !moi.admis {
            return Err(conflit("vous êtes en salle d'attente"));
        }
        Ok((s, moi, tous))
    }

    /// Comme [`Self::visio_classe_moi`], mais réservé à l'hôte et au co-hôte.
    pub(crate) async fn visio_classe_hote(
        &self,
        etab: Uuid,
        session_id: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<(SessionVisio, Participation, Vec<Participation>), EntDbError> {
        let r = self.visio_classe_moi(etab, session_id, actor).await?;
        if !r.1.moderateur() || !est_personnel(role) {
            return Err(EntDbError::Forbidden);
        }
        Ok(r)
    }

    /// L'hôte admet ou refuse une personne de la salle d'attente (VIS-120, R-VI8).
    #[allow(clippy::too_many_arguments)]
    pub async fn visio_classe_decider_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        session_id: Uuid,
        personne: Uuid,
        admettre: bool,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let (s, _, tous) = self
            .visio_classe_hote(etab, session_id, actor, role)
            .await?;
        let cible = tous
            .iter()
            .find(|p| p.qui == personne && !p.admis)
            .ok_or_else(introuvable)?;
        if admettre {
            let mut compo: Vec<Qualite> = tous
                .iter()
                .filter(|p| p.admis)
                .map(Participation::qualite)
                .collect();
            compo.push(cible.qualite());
            composition_valide(s.contexte()?, &compo).map_err(|e| conflit(e.message()))?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let sql = if admettre {
            "UPDATE ent_visio_participation SET admis_par = $4, updated_at = now() WHERE etablissement_id = $1 AND session_id = $2 \
               AND COALESCE(personne_id, invite_id) = $3 AND sortie_le IS NULL AND exclu_par IS NULL AND admis_par IS NULL"
        } else {
            // Refusé : sorti et ne frappe plus à la porte de cette session.
            "UPDATE ent_visio_participation SET exclu_par = $4, exclu_motif_code = 'autre', sortie_le = entree_le, updated_at = now() \
              WHERE etablissement_id = $1 AND session_id = $2 AND COALESCE(personne_id, invite_id) = $3 AND sortie_le IS NULL \
                AND exclu_par IS NULL AND admis_par IS NULL"
        };
        let n = sqlx::query(sql)
            .bind(etab)
            .bind(session_id)
            .bind(personne)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        let action = if admettre { "admission" } else { "refus" };
        journaliser(
            &mut tx,
            etab,
            Some(s.salle_id),
            Some(session_id),
            Some(actor),
            action,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Gestes de modération de l'hôte. Le serveur média est prévenu après l'écriture ; on retire, on ne force jamais
    /// l'allumage (R-VI16).
    pub async fn visio_classe_moderer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        session_id: Uuid,
        geste: ModerationVisio,
        serveur: &(dyn ServeurMedia + Sync),
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let (s, moi, tous) = self
            .visio_classe_hote(etab, session_id, actor, role)
            .await?;
        let cible = |id: Uuid| tous.iter().find(|p| p.qui == id).ok_or_else(introuvable);
        // Un co-hôte ne modère ni l'hôte ni les autres co-hôtes.
        let visable = |p: &Participation| -> Result<(), EntDbError> {
            if p.qui != moi.qui && p.moderateur() && moi.role() != RoleSalle::Hote {
                return Err(EntDbError::Forbidden);
            }
            Ok(())
        };
        match &geste {
            ModerationVisio::AdmettreTous => {
                // Jamais les extérieurs en lot (VIS-121).
                let attente: Vec<Uuid> = tous
                    .iter()
                    .filter(|p| !p.admis && !p.invite && !p.qualite().est_exterieur())
                    .map(|p| p.qui)
                    .collect();
                for qui in attente {
                    self.visio_classe_decider_a(
                        etab, actor, role, session_id, qui, true, maintenant,
                    )
                    .await?;
                }
                return Ok(());
            }
            ModerationVisio::Exclure {
                personne_id,
                motif_code,
            } => {
                let p = cible(*personne_id)?;
                visable(p)?;
                if p.qui == moi.qui {
                    return Err(refus("on ne s'exclut pas soi-même"));
                }
                if p.invite {
                    let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
                    sqlx::query(
                        "UPDATE ent_visio_participation SET exclu_par = $4, exclu_motif_code = 'autre', \
                           sortie_le = GREATEST($5, entree_le) WHERE etablissement_id = $1 AND session_id = $2 AND invite_id = $3 AND sortie_le IS NULL",
                    )
                    .bind(etab)
                    .bind(session_id)
                    .bind(*personne_id)
                    .bind(actor)
                    .bind(maintenant)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                    sqlx::query("UPDATE ent_visio_invite SET revoque_le = $3 WHERE etablissement_id = $1 AND id = $2")
                        .bind(etab)
                        .bind(*personne_id)
                        .bind(maintenant)
                        .execute(&mut *tx)
                        .await
                        .map_err(db)?;
                    journaliser(
                        &mut tx,
                        etab,
                        Some(s.salle_id),
                        Some(session_id),
                        Some(actor),
                        "exclusion",
                        maintenant,
                    )
                    .await?;
                    tx.commit().await.map_err(db)?;
                } else {
                    self.visio_exclure_a(
                        etab,
                        session_id,
                        *personne_id,
                        actor,
                        motif_code,
                        maintenant,
                    )
                    .await?;
                }
                let _ = serveur.retirer(&s.nom_media(), *personne_id);
                self.visio_classe_apres_depart(etab, session_id, serveur, maintenant)
                    .await?;
                return Ok(());
            }
            _ => {}
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Personnes dont les droits média sont à recalculer, et celles dont le micro est coupé une fois.
        let mut a_recalculer: Vec<Uuid> = Vec::new();
        let mut coupes: Vec<(Uuid, GesteMedia)> = Vec::new();
        match geste {
            ModerationVisio::Cohote { personne_id } => {
                let p = cible(personne_id)?;
                if moi.role() != RoleSalle::Hote || !p.admis || p.invite {
                    return Err(EntDbError::Forbidden);
                }
                role_permis(p.qualite(), RoleSalle::Cohote).map_err(|e| refus(e.message()))?;
                maj_participation(&mut tx, etab, session_id, personne_id, "role = 'cohote'")
                    .await?;
                a_recalculer.push(personne_id);
            }
            ModerationVisio::Parole {
                personne_id,
                donnee,
            } => {
                visable(cible(personne_id)?)?;
                let set = if donnee {
                    "parole_retiree = false, main_levee_le = NULL"
                } else {
                    "parole_retiree = true"
                };
                maj_participation(&mut tx, etab, session_id, personne_id, set).await?;
                a_recalculer.push(personne_id);
            }
            ModerationVisio::Partage {
                personne_id,
                autorise,
            } => {
                visable(cible(personne_id)?)?;
                let set = if autorise {
                    "partage_autorise = true"
                } else {
                    "partage_autorise = false"
                };
                maj_participation(&mut tx, etab, session_id, personne_id, set).await?;
                a_recalculer.push(personne_id);
            }
            ModerationVisio::CouperMicro { personne_id } => match personne_id {
                Some(id) => {
                    visable(cible(id)?)?;
                    coupes.push((id, GesteMedia::EteindreMicro));
                }
                None => coupes.extend(
                    tous.iter()
                        .filter(|p| p.admis && !p.moderateur())
                        .map(|p| (p.qui, GesteMedia::EteindreMicro)),
                ),
            },
            ModerationVisio::EteindreCamera { personne_id } => {
                visable(cible(personne_id)?)?;
                coupes.push((personne_id, GesteMedia::EteindreCamera));
            }
            ModerationVisio::VerrouillerMicros { verrouille } => {
                maj_session(&mut tx, etab, session_id, "micros_verrouilles", verrouille).await?;
                a_recalculer.extend(tous.iter().filter(|p| p.admis).map(|p| p.qui));
            }
            ModerationVisio::VerrouillerCameras { verrouille } => {
                maj_session(
                    &mut tx,
                    etab,
                    session_id,
                    "cameras_verrouillees",
                    verrouille,
                )
                .await?;
                a_recalculer.extend(tous.iter().filter(|p| p.admis).map(|p| p.qui));
            }
            ModerationVisio::VerrouillerSalle { verrouille } => {
                maj_session(&mut tx, etab, session_id, "verrouillee", verrouille).await?;
            }
            ModerationVisio::Chat { ouvert } => {
                if ouvert && !cadre(s.contexte()?).chat_ouvert {
                    return Err(refus("le chat n'existe pas dans ce type de salle"));
                }
                maj_session(&mut tx, etab, session_id, "chat_ouvert", ouvert).await?;
            }
            ModerationVisio::Prolonger => {
                sqlx::query(
                    "UPDATE ent_visio_session SET fin_prevue = fin_prevue + interval '15 minutes', updated_at = now() \
                      WHERE etablissement_id = $1 AND id = $2 AND fin_prevue < debut_prevu + interval '6 hours'",
                )
                .bind(etab)
                .bind(session_id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                journaliser(
                    &mut tx,
                    etab,
                    Some(s.salle_id),
                    Some(session_id),
                    Some(actor),
                    "prolongation",
                    maintenant,
                )
                .await?;
            }
            ModerationVisio::BaisserMain { personne_id } => {
                maj_participation(
                    &mut tx,
                    etab,
                    session_id,
                    personne_id,
                    "main_levee_le = NULL",
                )
                .await?;
            }
            ModerationVisio::TraiterSignalement { signalement_id } => {
                let n = sqlx::query(
                    "UPDATE ent_visio_signalement SET traite_par = $4 WHERE etablissement_id = $1 AND session_id = $2 AND id = $3",
                )
                .bind(etab)
                .bind(session_id)
                .bind(signalement_id)
                .bind(actor)
                .execute(&mut *tx)
                .await
                .map_err(db)?
                .rows_affected();
                if n == 0 {
                    return Err(introuvable());
                }
            }
            ModerationVisio::AdmettreTous | ModerationVisio::Exclure { .. } => {}
        }
        for (_, g) in &coupes {
            geste_permis(moi.role(), *g).map_err(|e| refus(e.message()))?;
        }
        journaliser(
            &mut tx,
            etab,
            Some(s.salle_id),
            Some(session_id),
            Some(actor),
            "moderation",
            maintenant,
        )
        .await?;
        let apres = participations(&mut tx, etab, session_id).await?;
        tx.commit().await.map_err(db)?;
        let s = self.visio_session(etab, session_id).await?;
        let nom = s.nom_media();
        for p in apres
            .iter()
            .filter(|p| a_recalculer.contains(&p.qui) && p.admis)
        {
            let _ = serveur.appliquer_droits(&nom, p.qui, droits_media(&s, p));
        }
        for (qui, g) in coupes {
            if let Some(p) = apres.iter().find(|p| p.qui == qui) {
                let d = droits_media(&s, p);
                let mut coupe = d;
                match g {
                    GesteMedia::EteindreCamera => coupe.camera = false,
                    _ => coupe.micro = false,
                }
                // Le retrait dépublie la piste ; le droit est ensuite rendu, la personne seule rallume.
                let _ = serveur.appliquer_droits(&nom, qui, coupe);
                let _ = serveur.appliquer_droits(&nom, qui, d);
            }
        }
        Ok(())
    }

    /// Quitter (VIS-113) : le départ du dernier adulte d'une salle avec élèves ferme la session (R-VI12) ; un appel se
    /// ferme quand le dernier participant est parti.
    pub async fn visio_classe_quitter_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        session_id: Uuid,
        serveur: &(dyn ServeurMedia + Sync),
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let s = self.visio_session(etab, session_id).await?;
        self.visio_sortir_a(etab, session_id, actor, maintenant)
            .await?;
        let _ = serveur.retirer(&s.nom_media(), actor);
        self.visio_classe_apres_depart(etab, session_id, serveur, maintenant)
            .await
    }

    pub(crate) async fn visio_classe_apres_depart(
        &self,
        etab: Uuid,
        session_id: Uuid,
        serveur: &(dyn ServeurMedia + Sync),
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let s = self.visio_session(etab, session_id).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let restants: Vec<Qualite> = participations(&mut tx, etab, session_id)
            .await?
            .iter()
            .filter(|p| p.admis)
            .map(Participation::qualite)
            .collect();
        tx.commit().await.map_err(db)?;
        let contexte = s.contexte()?;
        let cause = if composition_valide(contexte, &restants).is_err() {
            Some(CauseFermeture::DernierAdulte)
        } else if restants.is_empty() && matches!(contexte, Contexte::Fil | Contexte::Essai) {
            Some(CauseFermeture::Hote)
        } else {
            None
        };
        if let Some(c) = cause {
            self.visio_classe_cloturer(etab, &s, c, None, serveur, maintenant)
                .await?;
        }
        Ok(())
    }

    /// Ferme la session : résumé de présence (séances), chat effacé, salle média coupée.
    pub(crate) async fn visio_classe_cloturer(
        &self,
        etab: Uuid,
        s: &SessionVisio,
        cause: CauseFermeture,
        acteur: Option<Uuid>,
        serveur: &(dyn ServeurMedia + Sync),
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.visio_fermer_session_a(etab, s.id, cause, acteur, maintenant)
            .await?;
        if s.contexte()? == Contexte::Seance {
            self.visio_presence_resumer_a(etab, s.id, maintenant)
                .await?;
        }
        let _ = serveur.fermer(&s.nom_media());
        Ok(())
    }

    /// Terminer pour tous (VIS-108, VIS-114) : hôte ou co-hôte ; pour un appel, le lanceur seulement.
    pub async fn visio_classe_terminer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        session_id: Uuid,
        serveur: &(dyn ServeurMedia + Sync),
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let (s, _, _) = self
            .visio_classe_hote(etab, session_id, actor, role)
            .await?;
        if s.contexte()? == Contexte::Fil && s.hote_personne_id != actor {
            return Err(EntDbError::Forbidden);
        }
        self.visio_classe_cloturer(
            etab,
            &s,
            CauseFermeture::Hote,
            Some(actor),
            serveur,
            maintenant,
        )
        .await
    }

    /// Passage périodique (R-VI10, VIS-274) : ferme les sessions dépassées, et les salles de séance sans aucun élève.
    pub async fn visio_classe_balayer_a(
        &self,
        etab: Uuid,
        serveur: &(dyn ServeurMedia + Sync),
        maintenant: DateTime<Utc>,
    ) -> Result<u64, EntDbError> {
        let tolerance = i64::from(self.visio_reglages(etab).await?.fermeture_tolerance_min);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ouvertes: Vec<(Uuid, DateTime<Utc>, DateTime<Utc>, String, bool)> = sqlx::query_as(
            "SELECT se.id, se.debut_prevu, se.fin_prevue, sa.contexte, \
                    EXISTS (SELECT 1 FROM ent_visio_participation p WHERE p.etablissement_id = se.etablissement_id AND p.session_id = se.id \
                              AND p.qualite IN ('eleve', 'eleve_majeur')) \
               FROM ent_visio_session se JOIN ent_visio_salle sa ON sa.etablissement_id = se.etablissement_id AND sa.id = se.salle_id \
              WHERE se.etablissement_id = $1 AND se.ouverte_le IS NOT NULL AND se.fermee_le IS NULL",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut n = 0;
        for (id, debut, fin, contexte, eleve_entre) in ouvertes {
            let cause = if maintenant >= fin + Duration::minutes(tolerance) {
                CauseFermeture::Horaire
            } else if contexte == "seance"
                && !eleve_entre
                && maintenant >= debut + Duration::minutes(ent_visio::regles::AUCUN_ELEVE_MIN)
            {
                CauseFermeture::AucunEleve
            } else {
                continue;
            };
            // Une session fermée entre-temps par son hôte (ou en échec) n'empêche pas de fermer les suivantes.
            let ferme = match self.visio_session(etab, id).await {
                Ok(s) => {
                    self.visio_classe_cloturer(etab, &s, cause, None, serveur, maintenant)
                        .await
                }
                Err(e) => Err(e),
            };
            match ferme {
                Ok(()) => n += 1,
                Err(e) => tracing::warn!(%etab, session = %id, erreur = %e, "visio : fermeture"),
            }
        }
        Ok(n)
    }

    /// Passage de la tâche de fond sur tous les établissements : rappels de rendez-vous, et fermeture des sessions
    /// dépassées si un serveur média est configuré (sans lui, personne n'a pu entrer).
    pub async fn visio_passage_tache(
        &self,
        serveur: Option<&(dyn ServeurMedia + Send + Sync)>,
        maintenant: DateTime<Utc>,
    ) -> Result<u64, EntDbError> {
        let etabs = crate::tenant_tx::etablissements_systeme(
            self.pool(),
            crate::tenant_tx::ContexteSysteme::JobPlanifie("visio"),
        )
        .await
        .map_err(db)?;
        let mut n = 0;
        for etab in etabs {
            // Un échec chez l'un n'arrête ni les rappels ni les fermetures des autres.
            match self.visio_rappels_rdv_a(etab, maintenant).await {
                Ok(k) => n += k,
                Err(e) => tracing::warn!(%etab, erreur = %e, "visio : rappels de rendez-vous"),
            }
            if let Some(m) = serveur {
                match self.visio_classe_balayer_a(etab, m, maintenant).await {
                    Ok(k) => n += k,
                    Err(e) => {
                        tracing::warn!(%etab, erreur = %e, "visio : fermeture des sessions dépassées")
                    }
                }
            }
        }
        Ok(n)
    }

    /// Lever ou baisser sa main (VIS-147).
    pub async fn visio_classe_main_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        session_id: Uuid,
        levee: bool,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.visio_classe_moi(etab, session_id, actor).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "UPDATE ent_visio_participation SET main_levee_le = $4 WHERE etablissement_id = $1 AND session_id = $2 AND personne_id = $3 \
               AND sortie_le IS NULL",
        )
        .bind(etab)
        .bind(session_id)
        .bind(actor)
        .bind(levee.then_some(maintenant))
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Écrire dans le chat (VIS-148), réagir (liste fermée) ou diffuser à toute la salle (VIS-131).
    #[allow(clippy::too_many_arguments)]
    pub async fn visio_classe_ecrire_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        session_id: Uuid,
        nature: &str,
        texte: &str,
        destinataire: Option<Uuid>,
        maintenant: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        let (s, moi, tous) = self.visio_classe_moi(etab, session_id, actor).await?;
        let texte = texte.trim();
        if texte.is_empty() || texte.chars().count() > 500 {
            return Err(refus("un message fait de 1 à 500 caractères"));
        }
        match nature {
            "annonce" => {
                if !moi.moderateur() {
                    return Err(EntDbError::Forbidden);
                }
            }
            "reaction" => {
                if !REACTIONS.contains(&texte) {
                    return Err(refus("réaction inconnue"));
                }
            }
            "message" => {
                if !s.chat_ouvert {
                    return Err(conflit("le chat est fermé"));
                }
            }
            _ => return Err(refus("nature de message inconnue")),
        }
        if let Some(d) = destinataire {
            let cible = tous
                .iter()
                .find(|p| p.qui == d && p.admis)
                .ok_or_else(introuvable)?;
            ent_visio::regles::chat_prive_permis(moi.qualite(), cible.role(), cible.qualite())
                .map_err(|e| refus(e.message()))?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (recents,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_visio_message WHERE etablissement_id = $1 AND session_id = $2 AND auteur_personne_id = $3 AND le > $4",
        )
        .bind(etab)
        .bind(session_id)
        .bind(actor)
        .bind(maintenant - Duration::minutes(1))
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if recents >= MESSAGES_PAR_MINUTE {
            return Err(conflit("trop de messages en peu de temps"));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_visio_message (id, etablissement_id, session_id, auteur_personne_id, destinataire_id, nature, texte, le) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(id)
        .bind(etab)
        .bind(session_id)
        .bind(actor)
        .bind(destinataire)
        .bind(nature)
        .bind(texte)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Signaler un intrus, une captation ou un propos (VIS-129).
    pub async fn visio_classe_signaler_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        session_id: Uuid,
        motif_code: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let (s, _, _) = self.visio_classe_moi(etab, session_id, actor).await?;
        if !["intrus", "captation", "propos", "autre"].contains(&motif_code) {
            return Err(refus("motif de signalement inconnu"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_visio_signalement (id, etablissement_id, session_id, auteur_personne_id, motif_code, le) VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(session_id)
        .bind(actor)
        .bind(motif_code)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            Some(s.salle_id),
            Some(session_id),
            Some(actor),
            "signalement",
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Ce que voit une personne admise (VIS-117) : participants, verrous, messages qui la concernent.
    pub async fn visio_classe_etat(
        &self,
        etab: Uuid,
        actor: Uuid,
        session_id: Uuid,
    ) -> Result<EtatClasse, EntDbError> {
        let (s, moi, _) = self.visio_classe_moi(etab, session_id, actor).await?;
        let hote = moi.moderateur();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        type Ligne = (
            Uuid,
            Option<String>,
            String,
            bool,
            bool,
            bool,
            bool,
            bool,
            bool,
        );
        let lignes: Vec<Ligne> = sqlx::query_as(
            "SELECT COALESCE(p.personne_id, p.invite_id), COALESCE(i.nom_affiche, NULLIF(btrim(u.display_name), '')), p.role, \
                    p.invite_id IS NOT NULL, p.admis_par IS NOT NULL, p.main_levee_le IS NOT NULL, p.parole_retiree, \
                    p.partage_autorise, COALESCE(i.interprete, false) \
               FROM ent_visio_participation p \
               LEFT JOIN ent_user u ON u.id = p.personne_id \
               LEFT JOIN ent_visio_invite i ON i.etablissement_id = p.etablissement_id AND i.id = p.invite_id \
              WHERE p.etablissement_id = $1 AND p.session_id = $2 AND p.sortie_le IS NULL AND p.exclu_par IS NULL \
              ORDER BY p.main_levee_le NULLS LAST, p.entree_le, p.id",
        )
        .bind(etab)
        .bind(session_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let participants = lignes
            .into_iter()
            .filter(|l| hote || l.4)
            .map(
                |(personne_id, nom, role, invite, admis, main, parole, partage, interprete)| {
                    ParticipantVisio {
                        personne_id,
                        nom: nom.unwrap_or_else(|| "Participant".to_string()),
                        role,
                        invite,
                        admis,
                        main_levee: main,
                        parole_retiree: parole,
                        partage_autorise: partage,
                        interprete,
                    }
                },
            )
            .collect();
        let messages: Vec<MessageVisio> = sqlx::query_as(
            "SELECT id, COALESCE(auteur_personne_id, invite_id) AS auteur_id, destinataire_id, nature, texte, le FROM ent_visio_message \
              WHERE etablissement_id = $1 AND session_id = $2 \
                AND (destinataire_id IS NULL OR destinataire_id = $3 OR auteur_personne_id = $3) ORDER BY le DESC, id LIMIT 200",
        )
        .bind(etab)
        .bind(session_id)
        .bind(actor)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let signalements: Vec<(Uuid, String)> = if hote {
            sqlx::query_as(
                "SELECT id, motif_code FROM ent_visio_signalement WHERE etablissement_id = $1 AND session_id = $2 AND traite_par IS NULL ORDER BY le",
            )
            .bind(etab)
            .bind(session_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?
        } else {
            Vec::new()
        };
        let sg: Option<(Uuid,)> = sqlx::query_as(
            "SELECT g.id FROM ent_visio_sous_groupe g JOIN ent_visio_sous_groupe_membre m \
                 ON m.etablissement_id = g.etablissement_id AND m.sous_groupe_id = g.id \
              WHERE g.etablissement_id = $1 AND g.session_id = $2 AND m.personne_id = $3 AND g.fin IS NULL LIMIT 1",
        )
        .bind(etab)
        .bind(session_id)
        .bind(actor)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut messages = messages;
        messages.reverse();
        Ok(EtatClasse {
            session_id,
            fin_prevue: s.fin_prevue,
            role: moi.role().code(),
            verrouillee: s.verrouillee,
            chat_ouvert: s.chat_ouvert,
            micros_verrouilles: s.micros_verrouilles,
            cameras_verrouillees: s.cameras_verrouillees,
            support_element_id: s.support_element_id,
            participants,
            messages,
            signalements,
            sous_groupe_id: sg.map(|(i,)| i),
        })
    }

    /// Conserver le chat d'une réunion pour le compte rendu (VIS-189, R-VI17) : hôte, annoncé à tous par un message.
    pub async fn visio_classe_conserver_chat_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        session_id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let (s, _, _) = self
            .visio_classe_hote(etab, session_id, actor, role)
            .await?;
        if !cadre(s.contexte()?).chat_conservable {
            return Err(refus("le chat de ce type de salle ne se conserve pas"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("UPDATE ent_visio_salle SET chat_conserve = true, updated_at = now() WHERE etablissement_id = $1 AND id = $2 AND chat_ouvert")
            .bind(etab)
            .bind(s.salle_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_visio_message (etablissement_id, session_id, auteur_personne_id, nature, texte, le) \
             VALUES ($1,$2,$3,'annonce','La conversation écrite de cette réunion est conservée avec le compte rendu.',$4)",
        )
        .bind(etab)
        .bind(session_id)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Charte visio (VIS-275) : lue cette année ?
    pub async fn visio_charte_lue(
        &self,
        etab: Uuid,
        actor: Uuid,
        annee: i32,
    ) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (lue,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_visio_charte_lecture WHERE etablissement_id = $1 AND personne_id = $2 AND annee = $3)",
        )
        .bind(etab)
        .bind(actor)
        .bind(annee)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(lue)
    }

    pub async fn visio_charte_accuser_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        annee: i32,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_visio_charte_lecture (etablissement_id, personne_id, annee, lu_le) VALUES ($1,$2,$3,$4) ON CONFLICT DO NOTHING",
        )
        .bind(etab)
        .bind(actor)
        .bind(annee)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Appeler une conversation entre personnels (VIS-110) : ouvre la salle (ou rejoint l'appel en cours, VIS-112) et
    /// fait sonner les autres membres.
    pub async fn visio_appeler_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        conversation_id: Uuid,
        serveur: &(dyn ServeurMedia + Sync),
        maintenant: DateTime<Utc>,
    ) -> Result<EntreeClasse, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::VisioAppeler)
            .await?;
        let r = self
            .visio_classe_rejoindre_a(
                etab,
                actor,
                role,
                Contexte::Fil,
                conversation_id,
                serveur,
                maintenant,
            )
            .await?;
        let session_id = match &r {
            EntreeClasse::Admis { session_id, .. } | EntreeClasse::EnAttente { session_id } => {
                *session_id
            }
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let appel = Uuid::new_v4();
        let nouveau = sqlx::query(
            "INSERT INTO ent_visio_appel (id, etablissement_id, session_id, conversation_id, lance_par, le) VALUES ($1,$2,$3,$4,$5,$6) \
             ON CONFLICT (etablissement_id, session_id) DO NOTHING",
        )
        .bind(appel)
        .bind(etab)
        .bind(session_id)
        .bind(conversation_id)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected()
            == 1;
        if nouveau {
            let membres: Vec<(Uuid,)> = sqlx::query_as(
                "SELECT m.user_id FROM ent_col_membre m JOIN ent_membership k ON k.etablissement_id = m.etablissement_id AND k.user_id = m.user_id \
                  WHERE m.etablissement_id = $1 AND m.conv_id = $2 AND m.parti_le IS NULL AND m.user_id <> $3 \
                    AND k.role NOT IN ('parent', 'eleve') GROUP BY m.user_id LIMIT 100",
            )
            .bind(etab)
            .bind(conversation_id)
            .bind(actor)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let comptes: Vec<Uuid> = membres.into_iter().map(|(u,)| u).collect();
            for u in &comptes {
                sqlx::query(
                    "INSERT INTO ent_visio_appel_destinataire (etablissement_id, appel_id, personne_id) VALUES ($1,$2,$3)",
                )
                .bind(etab)
                .bind(appel)
                .bind(u)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
            // Texte neutre : ni nom, ni conversation, sur les canaux externes.
            notifier_comptes(
                &mut tx,
                &Avis {
                    etablissement_id: etab,
                    kind: "visio_appel_entrant",
                    titre: "Appel en visio",
                    corps: "Un collègue vous appelle dans ScolIA.",
                    eleve_id: None,
                    objet_id: appel,
                    cle: format!("visio-appel:{appel}"),
                },
                &comptes,
            )
            .await?;
            let (salle,): (Uuid,) = sqlx::query_as(
                "SELECT salle_id FROM ent_visio_session WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(session_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            journaliser(
                &mut tx,
                etab,
                Some(salle),
                Some(session_id),
                Some(actor),
                "appel",
                maintenant,
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// Les appels qui sonnent pour la personne (VIS-111).
    pub async fn visio_appels_entrants_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<AppelEntrant>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<AppelEntrant> = sqlx::query_as(
            "SELECT a.id AS appel_id, a.conversation_id, COALESCE(NULLIF(btrim(u.display_name), ''), 'Un collègue') AS appelant, a.le \
               FROM ent_visio_appel a \
               JOIN ent_visio_appel_destinataire d ON d.etablissement_id = a.etablissement_id AND d.appel_id = a.id \
               JOIN ent_visio_session s ON s.etablissement_id = a.etablissement_id AND s.id = a.session_id AND s.fermee_le IS NULL \
               JOIN ent_user u ON u.id = a.lance_par \
              WHERE a.etablissement_id = $1 AND d.personne_id = $2 AND d.reponse IS NULL AND a.le > $3 ORDER BY a.le",
        )
        .bind(etab)
        .bind(actor)
        .bind(maintenant - Duration::seconds(SONNERIE_SECONDES))
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    /// Accepter ou refuser un appel (VIS-111). Refusé : la sonnerie s'arrête pour cette personne.
    #[allow(clippy::too_many_arguments)]
    pub async fn visio_appel_repondre_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        appel_id: Uuid,
        accepte: bool,
        serveur: &(dyn ServeurMedia + Sync),
        maintenant: DateTime<Utc>,
    ) -> Result<Option<EntreeClasse>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let conv: Option<(Uuid, bool)> = sqlx::query_as(
            "SELECT a.conversation_id, EXISTS (SELECT 1 FROM ent_visio_session s WHERE s.etablissement_id = a.etablissement_id \
                       AND s.id = a.session_id AND s.fermee_le IS NULL) FROM ent_visio_appel a JOIN ent_visio_appel_destinataire d \
               ON d.etablissement_id = a.etablissement_id AND d.appel_id = a.id \
              WHERE a.etablissement_id = $1 AND a.id = $2 AND d.personne_id = $3",
        )
        .bind(etab)
        .bind(appel_id)
        .bind(actor)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (conv, en_cours) = conv.ok_or_else(introuvable)?;
        // Répondre trop tard n'ouvre pas une nouvelle salle vide.
        if accepte && !en_cours {
            return Err(conflit("l'appel est terminé"));
        }
        sqlx::query(
            "UPDATE ent_visio_appel_destinataire SET reponse = $4, repondu_le = $5 \
              WHERE etablissement_id = $1 AND appel_id = $2 AND personne_id = $3",
        )
        .bind(etab)
        .bind(appel_id)
        .bind(actor)
        .bind(if accepte { "accepte" } else { "refuse" })
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        if !accepte {
            return Ok(None);
        }
        Ok(Some(
            self.visio_classe_rejoindre_a(
                etab,
                actor,
                role,
                Contexte::Fil,
                conv,
                serveur,
                maintenant,
            )
            .await?,
        ))
    }

    /// Les salles du jour de la personne (VIS-106) : séances, rendez-vous et conseils auxquels elle est attendue.
    /// Le professeur voit toutes ses séances (il peut en ouvrir une pour un élève empêché, VIS-101) ; l'élève seulement
    /// celles qui se tiennent à distance pour lui : séance passée en distance, salle déjà ouverte, dispositif « suit à
    /// distance » (VIS-246) ou continuité pédagogique active.
    pub async fn visio_classe_du_jour_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        jour: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<SalleDuJour>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let continuite = if est_personnel(role) {
            false
        } else {
            match crate::visio_classe_acces::eleve_du_compte(&mut tx, etab, actor, jour).await? {
                Some((eleve, _)) => {
                    crate::visio_continuite_activation::eleve_en_continuite(
                        &mut tx, etab, eleve, jour,
                    )
                    .await?
                }
                None => false,
            }
        };
        let candidats: Vec<(String, Uuid)> = sqlx::query_as(
            "SELECT 'seance', s.id FROM ent_edt_seance s WHERE s.etablissement_id = $1 AND s.jour = $2 AND s.etat <> 'retiree' \
                AND (COALESCE(s.remplacant_user_id, s.prof_user_id) = $3 \
                     OR EXISTS (SELECT 1 FROM ent_eleve_compte k WHERE k.etablissement_id = $1 AND k.user_id = $3 AND ( \
                        EXISTS (SELECT 1 FROM ent_public_cours_jour($1, s.jour, s.cours_id, NULL, k.eleve_id) p WHERE s.cours_id IS NOT NULL) \
                        OR (s.cours_id IS NULL AND s.classe_id IN (SELECT classe_id FROM ent_affectation f WHERE f.etablissement_id = $1 \
                              AND f.eleve_id = k.eleve_id AND f.date_debut <= s.jour AND (f.date_fin IS NULL OR f.date_fin >= s.jour)))) \
                        AND ($4 OR EXISTS (SELECT 1 FROM ent_edt_modification m WHERE m.etablissement_id = $1 AND m.seance_id = s.id \
                                 AND m.type = 'distance' AND m.levee_le IS NULL) \
                             OR EXISTS (SELECT 1 FROM ent_visio_session se JOIN ent_visio_salle sa ON sa.etablissement_id = se.etablissement_id \
                                 AND sa.id = se.salle_id WHERE se.etablissement_id = $1 AND sa.contexte = 'seance' AND sa.contexte_id = s.id \
                                 AND se.ouverte_le IS NOT NULL AND se.fermee_le IS NULL) \
                             OR EXISTS (SELECT 1 FROM ent_visio_distance d WHERE d.etablissement_id = $1 AND d.eleve_id = k.eleve_id \
                                 AND d.leve_le IS NULL AND d.du <= s.jour AND d.au >= s.jour \
                                 AND (NOT EXISTS (SELECT 1 FROM ent_visio_distance_cours q WHERE q.etablissement_id = $1 AND q.distance_id = d.id) \
                                      OR EXISTS (SELECT 1 FROM ent_visio_distance_cours q WHERE q.etablissement_id = $1 AND q.distance_id = d.id \
                                                    AND q.cours_id = s.cours_id)))))) \
             UNION ALL SELECT 'rdv', c.id FROM ent_creneau_rdv c WHERE c.etablissement_id = $1 AND c.statut = 'reserve' \
                AND (c.enseignant_user_id = $3 OR c.reserve_par_user_id = $3) AND (c.debut AT TIME ZONE 'Europe/Paris')::date = $2 \
             UNION ALL SELECT 'rdv', r.id FROM ent_agenda_rdv r WHERE r.etablissement_id = $1 AND r.modalite = 'visio' AND r.statut = 'confirme' \
                AND (r.debut AT TIME ZONE 'Europe/Paris')::date = $2 AND (r.hote_user_id = $3 OR EXISTS (SELECT 1 FROM ent_agenda_rdv_participant q \
                     WHERE q.etablissement_id = $1 AND q.rdv_id = r.id AND q.user_id = $3 AND q.retire_le IS NULL AND NOT q.informe_seulement)) \
             UNION ALL SELECT 'conseil', n.id FROM cns_conseil n WHERE n.etablissement_id = $1 AND n.etat <> 'annule' \
                AND (n.debut AT TIME ZONE 'Europe/Paris')::date = $2 AND (n.president_user_id = $3 OR n.secretaire_user_id = $3 \
                     OR EXISTS (SELECT 1 FROM cns_participant q WHERE q.etablissement_id = $1 AND q.conseil_id = n.id AND q.user_id = $3))",
        )
        .bind(etab)
        .bind(jour)
        .bind(actor)
        .bind(continuite)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut salles = Vec::new();
        for (c, id) in candidats {
            let Some(contexte) = Contexte::depuis_code(&c) else {
                continue;
            };
            // Séances annulées et contextes non attendus : simplement absents de la liste.
            let Ok(a) = self
                .visio_classe_acces(etab, actor, role, contexte, id, maintenant)
                .await
            else {
                continue;
            };
            let Some((debut, fin)) = a.horaire else {
                continue;
            };
            if fenetre(debut, fin).1 < maintenant {
                continue;
            }
            salles.push(SalleDuJour {
                contexte: contexte.code(),
                contexte_id: id,
                debut,
                fin,
                hote: a.role == RoleSalle::Hote,
            });
        }
        salles.sort_by_key(|s| (s.debut, s.contexte_id));
        Ok(salles)
    }

    /// Rappel 15 minutes avant un rendez-vous en visio (VIS-183). Idempotent (une clé par rendez-vous et horaire).
    pub async fn visio_rappels_rdv_a(
        &self,
        etab: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<u64, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rdvs: Vec<(Uuid, DateTime<Utc>, Vec<Uuid>)> = sqlx::query_as(
            "SELECT r.id, r.debut, r.hote_user_id || ARRAY(SELECT q.user_id FROM ent_agenda_rdv_participant q \
                     WHERE q.etablissement_id = r.etablissement_id AND q.rdv_id = r.id AND q.retire_le IS NULL AND NOT q.informe_seulement) \
               FROM ent_agenda_rdv r WHERE r.etablissement_id = $1 AND r.modalite = 'visio' AND r.statut = 'confirme' \
                AND r.debut > $2 AND r.debut <= $3",
        )
        .bind(etab)
        .bind(maintenant)
        .bind(maintenant + Duration::minutes(15))
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let n = rdvs.len() as u64;
        for (id, debut, comptes) in rdvs {
            notifier_comptes(
                &mut tx,
                &Avis {
                    etablissement_id: etab,
                    kind: "visio_rappel_rdv",
                    titre: "Rendez-vous en visio bientôt",
                    corps: "Votre rendez-vous en visio commence dans moins de 15 minutes.",
                    eleve_id: None,
                    objet_id: id,
                    cle: format!("visio-rappel:{id}:{}", debut.timestamp()),
                },
                &comptes,
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }
}

pub(crate) async fn maj_participation(
    c: &mut PgConnection,
    etab: Uuid,
    session: Uuid,
    qui: Uuid,
    set: &'static str,
) -> Result<(), EntDbError> {
    let n = sqlx::query(&format!(
        "UPDATE ent_visio_participation SET {set}, updated_at = now() WHERE etablissement_id = $1 AND session_id = $2 \
           AND COALESCE(personne_id, invite_id) = $3 AND sortie_le IS NULL AND exclu_par IS NULL"
    ))
    .bind(etab)
    .bind(session)
    .bind(qui)
    .execute(c)
    .await
    .map_err(db)?
    .rows_affected();
    if n == 0 {
        return Err(introuvable());
    }
    Ok(())
}

async fn maj_session(
    c: &mut PgConnection,
    etab: Uuid,
    session: Uuid,
    colonne: &'static str,
    valeur: bool,
) -> Result<(), EntDbError> {
    sqlx::query(&format!(
        "UPDATE ent_visio_session SET {colonne} = $3, updated_at = now() WHERE etablissement_id = $1 AND id = $2"
    ))
    .bind(etab)
    .bind(session)
    .bind(valeur)
    .execute(c)
    .await
    .map_err(db)?;
    Ok(())
}
