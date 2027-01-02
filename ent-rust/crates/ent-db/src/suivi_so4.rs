//! Socle 36, lot SO4 : **demandes et rendez-vous** (N-0 pour les demandes, N-1 pour les rendez-vous). Conception :
//! `docs/socles/36_SUIVI_SOCIAL.md` §14.4 (SOC-150 à SOC-160) ; R-SOC7, R-SOC11 ; CSOC-28, CSOC-29, CSOC-36.
//!
//! * L'élève demande à parler à quelqu'un (psychologue, assistant social, infirmerie, CPE ou adulte de confiance), pour lui ou pour un
//!   camarade, **sans motif** ; un message libre facultatif est scellé. Aucun avis aux parents. Seul le destinataire reçoit un
//!   avis **neutre** (ni nom, ni type, ni contenu), que l'établissement peut couper (activé par défaut ; R-SOC6 amendé).
//! * Le destinataire (selon sa fonction, son appartenance au cercle social, ou sa désignation comme adulte de confiance) prend en
//!   charge, répond, redirige ou clôt. Tout est en ajout seul ; chaque lecture du message est tracée (R-SOC17).
//! * L'élève voit ses demandes, la prise en compte et les réponses ; jamais le détail interne (redirections).
//! * Rendez-vous (N-1) : le professionnel propose un créneau, l'élève confirme ou refuse ; l'état avance sans retour (déclencheur) ;
//!   un professionnel n'a pas deux rendez-vous qui se chevauchent. Les rendez-vous sont invisibles des parents (R-SOC7).
//! * Hors du lot : le billet de sortie neutre à l'appel (socle 12), l'occupation de l'agenda (socle 19), la convocation de famille.

use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::structure_etab::structure::booleen;
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use uuid::Uuid;

const T_DEMANDE: &str = "ent_sui_demande";
const T_SUITE: &str = "ent_sui_demande_suite";
pub const TYPES_DESTINATAIRE: [&str; 5] =
    ["psy", "social", "infirmerie", "cpe", "adulte_confiance"];
const TEXTE_MAX: usize = 5_000;

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

fn erreur_ecriture(e: sqlx::Error) -> EntDbError {
    match &e {
        sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => conflit("déjà fait"),
        sqlx::Error::Database(d) if d.code().as_deref() == Some("23P01") => {
            conflit("ce créneau chevauche un autre rendez-vous")
        }
        sqlx::Error::Database(d) if d.code().as_deref() == Some("23503") => introuvable(),
        sqlx::Error::Database(d) if d.code().as_deref() == Some("23514") => refus("valeur refusée"),
        _ => db(e),
    }
}

fn cercle_de(type_dest: &str) -> &'static str {
    match type_dest {
        "psy" => "psy",
        "social" => "social",
        _ => "protection",
    }
}

/// Une réponse adressée à l'élève.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ReponseDemande {
    pub le: DateTime<Utc>,
    pub texte: String,
}

/// Un rendez-vous tel que le voit l'élève (sans autre information).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct RdvEleve {
    pub id: Uuid,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub etat: String,
}

/// Une demande vue par son auteur : statut, réponses, rendez-vous.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct MaDemande {
    pub id: Uuid,
    pub destinataire_type: String,
    pub pour_camarade: bool,
    pub le: DateTime<Utc>,
    pub prise_le: Option<DateTime<Utc>>,
    pub cloturee_le: Option<DateTime<Utc>>,
    pub reponses: Vec<ReponseDemande>,
    pub rendez_vous: Vec<RdvEleve>,
}

/// Une ligne de la file d'un destinataire (sans le message).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct LigneDemande {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub type_actuel: String,
    pub pour_camarade: bool,
    pub le: DateTime<Utc>,
    pub prise_le: Option<DateTime<Utc>>,
    pub cloturee_le: Option<DateTime<Utc>>,
    /// Pas encore prise en charge au-delà du délai de réponse réglé par l'établissement.
    pub en_retard: bool,
}

/// Une demande ouverte par son destinataire : message déchiffré (lecture tracée) et réponses déjà faites.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct DetailDemande {
    pub ligne: LigneDemande,
    pub message: Option<String>,
    pub reponses: Vec<ReponseDemande>,
}

/// Un adulte de confiance proposé aux élèves (volontaire désigné par l'établissement).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct AdulteProposable {
    pub agent_id: Uuid,
    pub nom: String,
}

/// Un rendez-vous dans l'agenda du professionnel.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct RdvAgenda {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub demande_id: Option<Uuid>,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub etat: String,
}

impl PgEnt {
    pub(crate) async fn dem_exiger(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        action: Action,
    ) -> Result<(), EntDbError> {
        let hors_personnel = ent_auth::Role::parse(role)
            .is_some_and(|r| !r.is_staff() && ent_auth::suivi_defaut_hors_personnel(r, action));
        if hors_personnel
            || self
                .a_action_etablissement(etab, acteur, role, action)
                .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Élève rattaché au compte (profil élève), sinon `Forbidden`.
    pub(crate) async fn dem_eleve_du_compte(
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        acteur: Uuid,
    ) -> Result<Uuid, EntDbError> {
        let r: Option<(Uuid,)> = sqlx::query_as(
            "SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2",
        )
        .bind(etab)
        .bind(acteur)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        r.map(|(e,)| e).ok_or(EntDbError::Forbidden)
    }

    /// Types de demandes que cet acteur reçoit (selon sa fonction et le cercle social) et son agent (adulte de confiance).
    async fn dem_mes_types(
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(Vec<String>, Option<Uuid>), EntDbError> {
        let agent = Self::suivi_agent_de(&mut *conn, etab, acteur).await?;
        let mut types: Vec<String> = Vec::new();
        match role {
            "psy" => types.push("psy".into()),
            "infirmerie" => types.push("infirmerie".into()),
            "cpe" => types.push("cpe".into()),
            _ => {}
        }
        if let Some(a) = agent {
            let social: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_sui_cercle_membre WHERE etablissement_id = $1 AND cercle = 'social' AND agent_id = $2 AND au IS NULL)",
            )
            .bind(etab)
            .bind(a)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
            if social {
                types.push("social".into());
            }
        }
        Ok((types, agent))
    }

    /// Vrai si la demande est adressée à cet acteur (type effectif, après redirection éventuelle).
    async fn dem_visible(
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        demande: Uuid,
    ) -> Result<Option<(String, Uuid)>, EntDbError> {
        let (types, agent) = Self::dem_mes_types(&mut *conn, etab, acteur, role).await?;
        let r: Option<(String, Uuid)> = sqlx::query_as(
            "WITH eff AS ( \
               SELECT d.id, d.eleve_id, COALESCE(rd.vers_type, d.destinataire_type) AS type_actuel, \
                      (rd.vers_type IS NULL) AS sans_redirection, d.destinataire_agent_id \
                 FROM ent_sui_demande d \
                 LEFT JOIN LATERAL (SELECT s.vers_type FROM ent_sui_demande_suite s WHERE s.etablissement_id = d.etablissement_id \
                      AND s.demande_id = d.id AND s.nature = 'redirection' ORDER BY s.le DESC, s.id DESC LIMIT 1) rd ON true \
                WHERE d.etablissement_id = $1 AND d.id = $2) \
             SELECT type_actuel, eleve_id FROM eff \
              WHERE type_actuel = ANY($3) OR (sans_redirection AND type_actuel = 'adulte_confiance' AND destinataire_agent_id = $4)",
        )
        .bind(etab)
        .bind(demande)
        .bind(&types)
        .bind(agent)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        Ok(r)
    }

    pub(crate) async fn dem_niveau_n1(conn: &mut sqlx::PgConnection, etab: Uuid) -> Result<bool, EntDbError> {
        sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_sui_niveau WHERE etablissement_id = $1 AND niveau = 'n1' AND actif)",
        )
        .bind(etab)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)
    }

    // ─────────────────────────── Élève ───────────────────────────

    /// « Je voudrais parler à quelqu'un » (SOC-150) ou « pour un camarade » (SOC-152). Aucun motif exigé.
    pub async fn demande_emettre(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        destinataire_type: &str,
        destinataire_agent_id: Option<Uuid>,
        pour_camarade: bool,
        message: Option<&str>,
    ) -> Result<Uuid, EntDbError> {
        self.dem_exiger(etab, acteur, role, Action::SuiviDemandeEmettre)
            .await?;
        if !TYPES_DESTINATAIRE.contains(&destinataire_type)
            || (destinataire_type == "adulte_confiance") != destinataire_agent_id.is_some()
        {
            return Err(refus(
                "destinataire inconnu : un adulte de confiance se choisit dans la liste, les autres par leur fonction",
            ));
        }
        let message = message.map(str::trim).filter(|m| !m.is_empty());
        if message.is_some_and(|m| m.chars().count() > TEXTE_MAX) {
            return Err(refus("message trop long"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if !Self::dem_types_proposes(&mut tx, etab)
            .await?
            .iter()
            .any(|t| t == destinataire_type)
        {
            return Err(refus("votre établissement ne propose pas ce destinataire"));
        }
        let eleve = Self::dem_eleve_du_compte(&mut tx, etab, acteur).await?;
        if let Some(agent) = destinataire_agent_id {
            let ok: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_sui_adulte_confiance WHERE etablissement_id = $1 AND agent_id = $2 AND au IS NULL)",
            )
            .bind(etab)
            .bind(agent)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !ok {
                return Err(refus(
                    "cet adulte n'est pas dans la liste de l'établissement",
                ));
            }
            if !self.dem_adulte_peut_lire(&mut tx, etab, agent).await? {
                return Err(refus(
                    "cet adulte ne peut pas recevoir de demande pour le moment : choisissez une autre personne",
                ));
            }
        }
        let id = Uuid::new_v4();
        let scelle = match message {
            Some(m) => Some(
                self.infirmerie_repo()
                    .champs()
                    .sceller(T_DEMANDE, "message", id, m)?,
            ),
            None => None,
        };
        sqlx::query(
            "INSERT INTO ent_sui_demande (id, etablissement_id, eleve_id, demandeur_user_id, pour_camarade, destinataire_type, destinataire_agent_id, message) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(id)
        .bind(etab)
        .bind(eleve)
        .bind(acteur)
        .bind(pour_camarade)
        .bind(destinataire_type)
        .bind(destinataire_agent_id)
        .bind(scelle)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        tx.commit().await.map_err(db)?;
        // Après la validation, dans sa propre transaction : un avis en échec ne fait jamais perdre la demande.
        if let Err(e) = self.demande_aviser(etab, id, destinataire_type, destinataire_agent_id).await {
            tracing::error!(error = %e, "suivi : avis au destinataire non envoyé");
        }
        Ok(id)
    }

    /// Avis neutre au destinataire d'une nouvelle demande, si l'établissement ne l'a pas coupé.
    async fn demande_aviser(
        &self,
        etab: Uuid,
        demande: Uuid,
        destinataire_type: &str,
        destinataire_agent_id: Option<Uuid>,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if !Self::dem_avis_actif(&mut tx, etab).await? {
            return Ok(());
        }
        let comptes: Vec<Uuid> = match destinataire_type {
            "adulte_confiance" => match destinataire_agent_id {
                Some(a) => crate::notif_modules::compte_de_agent(&mut tx, etab, a)
                    .await?
                    .into_iter()
                    .collect(),
                None => Vec::new(),
            },
            "social" => sqlx::query_scalar(
                "SELECT p.user_id FROM ent_sui_cercle_membre c \
                   JOIN ent_agent a ON a.etablissement_id = c.etablissement_id AND a.id = c.agent_id \
                   JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id \
                  WHERE c.etablissement_id = $1 AND c.cercle = 'social' AND c.au IS NULL AND p.user_id IS NOT NULL",
            )
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?,
            // « psy », « infirmerie », « cpe » : la fonction est le profil du compte (comme la file des demandes).
            profil => sqlx::query_scalar(
                "SELECT user_id FROM ent_membership WHERE etablissement_id = $1 AND role = $2",
            )
            .bind(etab)
            .bind(profil)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?,
        };
        let avis = crate::notif_modules::Avis {
            etablissement_id: etab,
            kind: "suivi.demande_recue",
            titre: "Nouvelle demande à consulter",
            corps: "Une nouvelle demande vous attend dans l'ENT. Connectez-vous pour la consulter.",
            eleve_id: None,
            objet_id: demande,
            cle: format!("suivi.demande_recue|{demande}"),
        };
        crate::notif_modules::notifier_comptes(&mut tx, &avis, &comptes).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    async fn dem_avis_actif(conn: &mut sqlx::PgConnection, etab: Uuid) -> Result<bool, EntDbError> {
        let r: Option<bool> = sqlx::query_scalar(
            "SELECT avis_destinataire FROM ent_sui_demande_reglage WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        Ok(r.unwrap_or(true))
    }

    /// Réglage de l'avis au destinataire (`suivi.parametrer`).
    pub async fn demande_reglage_lire(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<bool, EntDbError> {
        self.dem_exiger(etab, acteur, role, Action::SuiviParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let actif = Self::dem_avis_actif(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(actif)
    }

    pub async fn demande_reglage_ecrire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        avis_destinataire: bool,
    ) -> Result<(), EntDbError> {
        self.dem_exiger(etab, acteur, role, Action::SuiviParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_sui_demande_reglage (etablissement_id, avis_destinataire, modifie_par) VALUES ($1, $2, $3) \
             ON CONFLICT (etablissement_id) DO UPDATE SET avis_destinataire = EXCLUDED.avis_destinataire, \
                 modifie_par = EXCLUDED.modifie_par, modifie_le = now()",
        )
        .bind(etab)
        .bind(avis_destinataire)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Destinataires que l'établissement propose aux élèves (réglages `suivi.parler_*`). Tout décocher laisse
    /// la vie scolaire : une demande a toujours quelqu'un pour la lire.
    async fn dem_types_proposes(
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
    ) -> Result<Vec<String>, EntDbError> {
        let mut proposes = Vec::new();
        for t in TYPES_DESTINATAIRE {
            if booleen(&mut *conn, etab, &format!("suivi.parler_{t}")).await? {
                proposes.push(t.to_string());
            }
        }
        if proposes.is_empty() {
            proposes.push("cpe".to_string());
        }
        Ok(proposes)
    }

    /// Ce que l'écran de l'élève propose (web et mobile).
    pub async fn demande_destinataires_proposes(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<String>, EntDbError> {
        self.dem_exiger(etab, acteur, role, Action::SuiviDemandeEmettre)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = Self::dem_types_proposes(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    /// Liste des adultes de confiance que l'élève peut choisir (SOC-108, SOC-150).
    pub async fn demande_adultes_proposables(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<AdulteProposable>, EntDbError> {
        self.dem_exiger(etab, acteur, role, Action::SuiviDemandeEmettre)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT ac.agent_id, COALESCE(pe.prenom, ''), pe.nom FROM ent_sui_adulte_confiance ac \
               JOIN ent_agent ag ON ag.etablissement_id = ac.etablissement_id AND ag.id = ac.agent_id \
               JOIN ent_personne pe ON pe.etablissement_id = ag.etablissement_id AND pe.id = ag.personne_id \
              WHERE ac.etablissement_id = $1 AND ac.au IS NULL ORDER BY pe.nom, pe.prenom, ac.agent_id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        // Seuls ceux qui pourront lire la demande : désigner un adulte n'accorde aucun droit.
        let mut lisent = Vec::with_capacity(l.len());
        for (agent_id, prenom, nom) in l {
            if self.dem_adulte_peut_lire(&mut tx, etab, agent_id).await? {
                lisent.push(AdulteProposable {
                    agent_id,
                    nom: format!("{prenom} {nom}").trim().to_string(),
                });
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(lisent)
    }

    /// Vrai si le compte ouvert de cet agent porte le droit de recevoir et lire les demandes.
    pub(crate) async fn dem_adulte_peut_lire(
        &self,
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        agent: Uuid,
    ) -> Result<bool, EntDbError> {
        let Some(user) = crate::notif_modules::compte_de_agent(&mut *conn, etab, agent).await? else {
            return Ok(false);
        };
        let jour = self.aujourdhui_etablissement_conn(&mut *conn, etab).await?;
        let role: Option<String> = sqlx::query_scalar(
            "SELECT role FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2 \
               AND COALESCE(etat, 'ouvert') = 'ouvert' AND (date_fin IS NULL OR date_fin >= $3)",
        )
        .bind(etab)
        .bind(user)
        .bind(jour)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        match role {
            Some(r) => self
                .a_action_etablissement_conn(conn, etab, user, &r, Action::SuiviDemandeTraiter)
                .await,
            None => Ok(false),
        }
    }

    /// Demandes encore ouvertes, adressées à un adulte de confiance qui ne peut pas les lire : la direction est avertie
    /// (avis neutre, une fois par demande). Passage de la tâche de fond `suivi.demandes_sans_lecteur`.
    pub async fn demandes_sans_lecteur_tache(&self) -> Result<usize, EntDbError> {
        let borne = crate::service::etablissements_du_test();
        let mut total = 0;
        for etab in crate::tenant_tx::etablissements_systeme(
            self.pool(),
            crate::tenant_tx::ContexteSysteme::JobPlanifie("suivi_demandes"),
        )
        .await
        .map_err(db)?
        {
            if borne.as_ref().is_some_and(|b| !b.contains(&etab)) {
                continue;
            }
            match self.demandes_sans_lecteur_avertir(etab).await {
                Ok(n) => total += n,
                Err(e) => tracing::warn!(error = %e, "demandes sans lecteur non vérifiées pour un établissement"),
            }
        }
        Ok(total)
    }

    pub(crate) async fn demandes_sans_lecteur_avertir(&self, etab: Uuid) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ouvertes: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT d.id, d.destinataire_agent_id FROM ent_sui_demande d \
              WHERE d.etablissement_id = $1 AND d.destinataire_type = 'adulte_confiance' AND d.destinataire_agent_id IS NOT NULL \
                AND NOT EXISTS (SELECT 1 FROM ent_sui_demande_suite s WHERE s.etablissement_id = d.etablissement_id \
                     AND s.demande_id = d.id AND s.nature IN ('redirection', 'cloture')) \
              ORDER BY d.le, d.id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut orphelines = Vec::new();
        for (demande, agent) in ouvertes {
            if !self.dem_adulte_peut_lire(&mut tx, etab, agent).await? {
                orphelines.push(demande);
            }
        }
        if orphelines.is_empty() {
            return Ok(0);
        }
        let jour = self.aujourdhui_etablissement_conn(&mut tx, etab).await?;
        let comptes = crate::acces_controle::comptes_avec_action(
            self,
            &mut tx,
            etab,
            jour,
            Action::SuiviParametrer,
        )
        .await?;
        for demande in &orphelines {
            let avis = crate::notif_modules::Avis {
                etablissement_id: etab,
                kind: "suivi.demande_sans_lecteur",
                titre: "Une demande d'élève n'a pas de lecteur",
                corps: "Un élève a écrit à un adulte de confiance qui n'a pas le droit de lire sa demande. \
                        Ouvrez Suivi, cercles : donnez le droit à la personne signalée.",
                eleve_id: None,
                objet_id: *demande,
                cle: format!("suivi.demande_sans_lecteur|{demande}"),
            };
            crate::notif_modules::notifier_comptes(&mut tx, &avis, &comptes).await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(orphelines.len())
    }

    /// Mes demandes (élève) : statut, réponses reçues, rendez-vous à venir. Jamais les redirections internes.
    pub async fn demandes_mes(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<MaDemande>, EntDbError> {
        self.dem_exiger(etab, acteur, role, Action::SuiviDemandeEmettre)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let base: Vec<(Uuid, String, bool, DateTime<Utc>)> = sqlx::query_as(
            "SELECT id, destinataire_type, pour_camarade, le FROM ent_sui_demande \
              WHERE etablissement_id = $1 AND demandeur_user_id = $2 ORDER BY le DESC, id",
        )
        .bind(etab)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut sortie = Vec::with_capacity(base.len());
        for (id, destinataire_type, pour_camarade, le) in base {
            let suites: Vec<(String, Option<String>, DateTime<Utc>)> = sqlx::query_as(
                "SELECT nature, texte, le FROM ent_sui_demande_suite WHERE etablissement_id = $1 AND demande_id = $2 ORDER BY le, id",
            )
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let mut prise_le = None;
            let mut cloturee_le = None;
            let mut reponses = Vec::new();
            for (nature, texte, quand) in suites {
                match nature.as_str() {
                    "prise" => prise_le = Some(quand),
                    "cloture" => cloturee_le = Some(quand),
                    "reponse" => {
                        if let Some(t) = texte {
                            reponses.push(ReponseDemande {
                                le: quand,
                                texte: self
                                    .infirmerie_repo()
                                    .champs()
                                    .ouvrir(T_SUITE, "texte", id, &t)?,
                            });
                        }
                    }
                    _ => {}
                }
            }
            let rendez_vous: Vec<(Uuid, DateTime<Utc>, DateTime<Utc>, String)> = sqlx::query_as(
                "SELECT id, debut, fin, etat FROM ent_sui_rdv WHERE etablissement_id = $1 AND demande_id = $2 \
                  AND etat IN ('propose','confirme') ORDER BY debut",
            )
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            sortie.push(MaDemande {
                id,
                destinataire_type,
                pour_camarade,
                le,
                prise_le,
                cloturee_le,
                reponses,
                rendez_vous: rendez_vous
                    .into_iter()
                    .map(|(id, debut, fin, etat)| RdvEleve {
                        id,
                        debut,
                        fin,
                        etat,
                    })
                    .collect(),
            });
        }
        tx.commit().await.map_err(db)?;
        Ok(sortie)
    }

    /// L'élève confirme ou refuse un rendez-vous proposé (invisible des parents : R-SOC7).
    pub async fn rdv_repondre_eleve(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        rdv: Uuid,
        accepter: bool,
    ) -> Result<(), EntDbError> {
        self.dem_exiger(etab, acteur, role, Action::SuiviDemandeEmettre)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleve = Self::dem_eleve_du_compte(&mut tx, etab, acteur).await?;
        let r = sqlx::query(
            "UPDATE ent_sui_rdv SET etat = $4, etat_le = now() \
              WHERE etablissement_id = $1 AND id = $2 AND eleve_id = $3 AND etat = 'propose' AND debut > now()",
        )
        .bind(etab)
        .bind(rdv)
        .bind(eleve)
        .bind(if accepter { "confirme" } else { "annule" })
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ─────────────────────────── Destinataire ───────────────────────────

    /// File des demandes adressées à l'acteur (SOC-153), les plus anciennes d'abord.
    pub async fn demandes_file(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        ouvertes_seulement: bool,
    ) -> Result<Vec<LigneDemande>, EntDbError> {
        self.dem_exiger(etab, acteur, role, Action::SuiviDemandeTraiter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (types, agent) = Self::dem_mes_types(&mut tx, etab, acteur, role).await?;
        #[allow(clippy::type_complexity)]
        let l: Vec<(
            Uuid,
            Uuid,
            String,
            bool,
            DateTime<Utc>,
            Option<DateTime<Utc>>,
            Option<DateTime<Utc>>,
            bool,
        )> = sqlx::query_as(
            "SELECT d.id, d.eleve_id, COALESCE(rd.vers_type, d.destinataire_type), d.pour_camarade, d.le, pr.le, cl.le, \
                    pr.id IS NULL AND cl.id IS NULL AND d.le < now() - make_interval(hours => COALESCE( \
                        (SELECT delai_reponse_demande_heures FROM ent_sui_parametre WHERE etablissement_id = $1), 48)::int) \
               FROM ent_sui_demande d \
               LEFT JOIN LATERAL (SELECT s.vers_type FROM ent_sui_demande_suite s WHERE s.etablissement_id = d.etablissement_id \
                    AND s.demande_id = d.id AND s.nature = 'redirection' ORDER BY s.le DESC, s.id DESC LIMIT 1) rd ON true \
               LEFT JOIN ent_sui_demande_suite pr ON pr.demande_id = d.id AND pr.nature = 'prise' \
               LEFT JOIN ent_sui_demande_suite cl ON cl.demande_id = d.id AND cl.nature = 'cloture' \
              WHERE d.etablissement_id = $1 \
                AND (COALESCE(rd.vers_type, d.destinataire_type) = ANY($2) \
                     OR (rd.vers_type IS NULL AND d.destinataire_type = 'adulte_confiance' AND d.destinataire_agent_id = $3)) \
                AND (NOT $4 OR cl.id IS NULL) \
              ORDER BY d.le, d.id",
        )
        .bind(etab)
        .bind(&types)
        .bind(agent)
        .bind(ouvertes_seulement)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, eleve_id, type_actuel, pour_camarade, le, prise_le, cloturee_le, en_retard)| {
                    LigneDemande {
                        id,
                        eleve_id,
                        type_actuel,
                        pour_camarade,
                        le,
                        prise_le,
                        cloturee_le,
                        en_retard,
                    }
                },
            )
            .collect())
    }

    /// Ouvre une demande qui nous est adressée : message déchiffré, réponses faites. La lecture est tracée (R-SOC17).
    pub async fn demande_lire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        demande: Uuid,
    ) -> Result<DetailDemande, EntDbError> {
        self.dem_exiger(etab, acteur, role, Action::SuiviDemandeTraiter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (type_actuel, eleve_id) = Self::dem_visible(&mut tx, etab, acteur, role, demande)
            .await?
            .ok_or_else(introuvable)?;
        let (pour_camarade, le, message): (bool, DateTime<Utc>, Option<String>) = sqlx::query_as(
            "SELECT pour_camarade, le, message FROM ent_sui_demande WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(demande)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let suites: Vec<(String, Option<String>, DateTime<Utc>)> = sqlx::query_as(
            "SELECT nature, texte, le FROM ent_sui_demande_suite WHERE etablissement_id = $1 AND demande_id = $2 ORDER BY le, id",
        )
        .bind(etab)
        .bind(demande)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut prise_le = None;
        let mut cloturee_le = None;
        let mut reponses = Vec::new();
        for (nature, texte, quand) in suites {
            match nature.as_str() {
                "prise" => prise_le = Some(quand),
                "cloture" => cloturee_le = Some(quand),
                "reponse" => {
                    if let Some(t) = texte {
                        reponses.push(ReponseDemande {
                            le: quand,
                            texte: self
                                .infirmerie_repo()
                                .champs()
                                .ouvrir(T_SUITE, "texte", demande, &t)?,
                        });
                    }
                }
                _ => {}
            }
        }
        let message = match message {
            Some(m) => Some(
                self.infirmerie_repo()
                    .champs()
                    .ouvrir(T_DEMANDE, "message", demande, &m)?,
            ),
            None => None,
        };
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            cercle_de(&type_actuel),
            "demande_lue",
            Some(demande),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(DetailDemande {
            ligne: LigneDemande {
                id: demande,
                eleve_id,
                type_actuel,
                pour_camarade,
                le,
                prise_le,
                cloturee_le,
                // Le retard se lit dans la file ; une demande ouverte est en cours de lecture.
                en_retard: false,
            },
            message,
            reponses,
        })
    }

    async fn dem_suite(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        demande: Uuid,
        nature: &str,
        texte: Option<&str>,
        vers: Option<&str>,
    ) -> Result<(), EntDbError> {
        self.dem_exiger(etab, acteur, role, Action::SuiviDemandeTraiter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (type_actuel, _) = Self::dem_visible(&mut tx, etab, acteur, role, demande)
            .await?
            .ok_or_else(introuvable)?;
        let clos: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_sui_demande_suite WHERE etablissement_id = $1 AND demande_id = $2 AND nature = 'cloture')",
        )
        .bind(etab)
        .bind(demande)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if clos {
            return Err(conflit("demande déjà close"));
        }
        let id = Uuid::new_v4();
        let scelle = match texte {
            Some(t) => Some(
                self.infirmerie_repo()
                    .champs()
                    .sceller(T_SUITE, "texte", demande, t)?,
            ),
            None => None,
        };
        sqlx::query(
            "INSERT INTO ent_sui_demande_suite (id, etablissement_id, demande_id, nature, texte, vers_type, par_user_id) VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(id)
        .bind(etab)
        .bind(demande)
        .bind(nature)
        .bind(scelle)
        .bind(vers)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            cercle_de(&type_actuel),
            &format!("demande_{nature}"),
            Some(demande),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Prend en charge (une seule fois).
    pub async fn demande_prendre(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        demande: Uuid,
    ) -> Result<(), EntDbError> {
        self.dem_suite(etab, acteur, role, demande, "prise", None, None)
            .await
    }

    /// Répond à l'élève (texte scellé, lu par lui seul).
    pub async fn demande_repondre(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        demande: Uuid,
        texte: &str,
    ) -> Result<(), EntDbError> {
        let t = texte.trim();
        if t.is_empty() || t.chars().count() > TEXTE_MAX {
            return Err(refus("réponse vide ou trop longue"));
        }
        self.dem_suite(etab, acteur, role, demande, "reponse", Some(t), None)
            .await
    }

    /// Redirige vers une autre fonction (jamais vers un adulte de confiance nommé : l'élève le choisit lui-même).
    pub async fn demande_rediriger(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        demande: Uuid,
        vers_type: &str,
    ) -> Result<(), EntDbError> {
        if !TYPES_DESTINATAIRE.contains(&vers_type) || vers_type == "adulte_confiance" {
            return Err(refus("redirection inconnue"));
        }
        self.dem_suite(
            etab,
            acteur,
            role,
            demande,
            "redirection",
            None,
            Some(vers_type),
        )
        .await
    }

    /// Clôt la demande (une seule fois).
    pub async fn demande_cloturer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        demande: Uuid,
    ) -> Result<(), EntDbError> {
        self.dem_suite(etab, acteur, role, demande, "cloture", None, None)
            .await
    }

    // ─────────────────────────── Rendez-vous (N-1) ───────────────────────────

    /// Propose un créneau (SOC-154) : niveau 1 actif, pas de chevauchement, dans le futur. Si la demande est donnée, elle doit nous être adressée.
    pub async fn rdv_proposer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
        demande_id: Option<Uuid>,
        debut: DateTime<Utc>,
        fin: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        self.dem_exiger(etab, acteur, role, Action::SuiviRdvGerer)
            .await?;
        if fin <= debut || debut <= Utc::now() {
            return Err(refus(
                "créneau invalide : dans le futur, fin après le début",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if !Self::dem_niveau_n1(&mut tx, etab).await? {
            return Err(refus("les rendez-vous exigent le niveau 1 du suivi"));
        }
        let eleve = match demande_id {
            Some(d) => {
                let (_, e) = Self::dem_visible(&mut tx, etab, acteur, role, d)
                    .await?
                    .ok_or_else(introuvable)?;
                if e != eleve_id {
                    return Err(refus("la demande ne concerne pas cet élève"));
                }
                e
            }
            None => eleve_id,
        };
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_sui_rdv (id, etablissement_id, eleve_id, demande_id, professionnel_user_id, debut, fin) VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(id)
        .bind(etab)
        .bind(eleve)
        .bind(demande_id)
        .bind(acteur)
        .bind(debut)
        .bind(fin)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "psy",
            "rdv_propose",
            Some(id),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Mon agenda de rendez-vous (SOC-156, SOC-159) : proposés et confirmés, à venir, puis les passés non soldés.
    pub async fn rdv_agenda(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<RdvAgenda>, EntDbError> {
        self.dem_exiger(etab, acteur, role, Action::SuiviRdvGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, Option<Uuid>, DateTime<Utc>, DateTime<Utc>, String)> = sqlx::query_as(
            "SELECT id, eleve_id, demande_id, debut, fin, etat FROM ent_sui_rdv \
              WHERE etablissement_id = $1 AND professionnel_user_id = $2 \
                AND (etat IN ('propose','confirme') OR debut > now() - interval '30 days') ORDER BY debut, id",
        )
        .bind(etab)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, eleve_id, demande_id, debut, fin, etat)| RdvAgenda {
                id,
                eleve_id,
                demande_id,
                debut,
                fin,
                etat,
            })
            .collect())
    }

    /// Annule, note l'absence ou la tenue d'un rendez-vous (SOC-156). Aucun avis à la famille. Absence et tenue après le début.
    pub async fn rdv_etat(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        rdv: Uuid,
        etat: &str,
    ) -> Result<(), EntDbError> {
        self.dem_exiger(etab, acteur, role, Action::SuiviRdvGerer)
            .await?;
        if !["annule", "absent", "tenu"].contains(&etat) {
            return Err(refus("état inconnu"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query(
            "UPDATE ent_sui_rdv SET etat = $4, etat_le = now() \
              WHERE etablissement_id = $1 AND id = $2 AND professionnel_user_id = $3 \
                AND (($4 = 'annule' AND etat IN ('propose','confirme')) OR ($4 IN ('absent','tenu') AND etat = 'confirme' AND debut <= now()))",
        )
        .bind(etab)
        .bind(rdv)
        .bind(acteur)
        .bind(etat)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        if etat == "annule" {
            // Le billet de sortie d'un rendez-vous annulé ne vaut plus (SOC-155).
            sqlx::query(
                "WITH ecrit AS (UPDATE ent_asd_situation SET etat = 'annulee', modifie_le = now() \
                                 WHERE etablissement_id = $1 AND origine_ref_type = 'socle_suivi_sortie' AND origine_ref_id = $2 \
                                   AND etat = 'active' RETURNING id) \
                 INSERT INTO ent_asd_situation_version (id, etablissement_id, situation_id, etat_avant, etat_apres) \
                 SELECT gen_random_uuid(), $1, id, 'active', 'annulee' FROM ecrit",
            )
            .bind(etab)
            .bind(rdv)
            .execute(&mut *tx)
            .await
            .map_err(erreur_ecriture)?;
        }
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "psy",
            &format!("rdv_{etat}"),
            Some(rdv),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}
