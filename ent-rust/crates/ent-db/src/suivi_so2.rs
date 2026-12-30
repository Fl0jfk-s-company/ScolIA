//! Socle 36, lot SO2 : **information préoccupante (IP) et signalement au procureur** (N-0, actif par défaut : obligation légale).
//! Conception : `docs/socles/36_SUIVI_SOCIAL.md` §10.2, §10.3, §14 (SOC-130 à SOC-146).
//!
//! * Un dossier par démarche : rédaction (versions en ajout seul, texte scellé, empreinte SHA-256 : R-SOC18, R-SOC19), validation par
//!   un décideur de la cellule protection (**session ouverte avec une passkey**, R-SOC38), décision humaine sur l'information des
//!   titulaires (R-SOC9, IP seulement), transmission à la CRIP ou au parquet, accusé et retours, clôture motivée.
//! * **ScolIA n'envoie rien** (R-SOC6) : la transmission consigne le moyen, la date et l'empreinte de la version transmise.
//! * Accès : la cellule (membre actif, droit `suivi.ip.lire`) voit tout ; un rédacteur voit **son** dossier et son statut, pas les
//!   suites (R-SOC12). Un membre déclaré empêché comme **auteur présumé** (CSOC-02) n'a plus aucun accès, ni lecture ni trace visible.
//! * Chaque lecture et chaque geste écrivent leur trace dans `ent_sui_acces`, dans la même transaction (R-SOC17), sans contenu.
//! * Droits sans rôle par défaut : `suivi.ip.rediger|valider|transmettre|lire`, `suivi.signalement.rediger|transmettre`.

use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use sha2::{Digest, Sha256};
use uuid::Uuid;

const T_VERSION: &str = "ent_ip_version";
pub const NATURES: [&str; 2] = ["ip", "signalement"];
pub const CANAUX: [&str; 5] = [
    "courriel_securise",
    "formulaire",
    "courrier",
    "main_propre",
    "telephone",
];
pub const MOTIFS_NON_INFORMES: [&str; 4] = [
    "danger_pour_l_enfant",
    "risque_de_pression",
    "auteur_presume_titulaire",
    "autre_interet_contraire",
];
pub const MOYENS_INFORMATION: [&str; 4] = ["entretien", "telephone", "courrier", "autre"];
pub const NATURES_RETOUR: [&str; 6] = [
    "accuse",
    "evaluation_en_cours",
    "mesure",
    "classement",
    "demande_complement",
    "autre",
];
pub const MOTIFS_CLOTURE: [&str; 6] = [
    "suite_donnee",
    "classement",
    "sans_objet",
    "erreur",
    "majorite",
    "autre",
];
const TEXTE_MAX: usize = 20_000;

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

fn erreur_ecriture(e: sqlx::Error) -> EntDbError {
    match &e {
        sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => conflit("déjà présent"),
        sqlx::Error::Database(d) if d.code().as_deref() == Some("23503") => introuvable(),
        sqlx::Error::Database(d) if d.code().as_deref() == Some("23514") => refus("valeur refusée"),
        sqlx::Error::Database(d) if d.message().contains("R-SOC9") => {
            refus("la décision sur l'information des titulaires doit être consignée avant la transmission")
        }
        sqlx::Error::Database(d) if d.message().contains("non validée") => refus("la version n'est pas validée"),
        sqlx::Error::Database(d) if d.message().contains("ne recule pas") || d.message().contains("dossier clos") => {
            conflit("le dossier n'est plus dans cet état")
        }
        _ => db(e),
    }
}

/// Un dossier tel que le voit un rédacteur : son statut, jamais les suites (R-SOC12).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct DossierProtection {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nature: String,
    pub etat: String,
    pub ouvert_le: DateTime<Utc>,
    pub versions: i64,
    pub derniere_validee: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct VersionIp {
    pub id: Uuid,
    pub numero: i32,
    pub texte: String,
    pub empreinte: String,
    pub complement: bool,
    pub cree_par_user_id: Uuid,
    pub cree_le: DateTime<Utc>,
    pub validee: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, sqlx::FromRow)]
pub struct TransmissionIp {
    pub id: Uuid,
    pub version_id: Uuid,
    pub destinataire: String,
    pub canal: String,
    pub empreinte: String,
    pub transmis_le: DateTime<Utc>,
    pub accuse_objet_id: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, sqlx::FromRow)]
pub struct RetourIp {
    pub id: Uuid,
    pub nature_code: String,
    pub recu_le: NaiveDate,
    pub objet_id: Option<Uuid>,
}

/// Les suites d'un dossier : réservées à la cellule.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct SuitesIp {
    pub information_titulaires: Option<String>,
    pub motif_non_information: Option<String>,
    pub transmissions: Vec<TransmissionIp>,
    pub retours: Vec<RetourIp>,
    pub pieces: Vec<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct DossierDetail {
    pub dossier: DossierProtection,
    /// `None` pour un rédacteur.
    pub suites: Option<SuitesIp>,
}

/// Rôle de l'acteur vis-à-vis de la cellule protection.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct PositionCellule {
    pub(crate) membre: bool,
    /// Chef ou délégué (peut valider, informer, transmettre un signalement), non empêché.
    pub(crate) decideur: bool,
    /// Auteur présumé : plus aucun accès (CSOC-02).
    pub(crate) bloque: bool,
}

impl PgEnt {
    pub(crate) async fn ip_exiger(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        action: Action,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, action)
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    pub(crate) async fn ip_position(
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        acteur: Uuid,
        jour: NaiveDate,
    ) -> Result<PositionCellule, EntDbError> {
        let Some(agent) = Self::suivi_agent_de(&mut *conn, etab, acteur).await? else {
            return Ok(PositionCellule::default());
        };
        let m: Option<(String,)> = sqlx::query_as(
            "SELECT role_cercle FROM ent_sui_cercle_membre WHERE etablissement_id = $1 AND cercle = 'protection' AND agent_id = $2 AND au IS NULL",
        )
        .bind(etab)
        .bind(agent)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        let Some((role_cercle,)) = m else {
            return Ok(PositionCellule::default());
        };
        let emp: Vec<(String,)> = sqlx::query_as(
            "SELECT motif_code FROM ent_ip_empechement WHERE etablissement_id = $1 AND agent_id = $2 AND du <= $3 AND (au IS NULL OR au >= $3)",
        )
        .bind(etab)
        .bind(agent)
        .bind(jour)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let bloque = emp.iter().any(|(m,)| m == "auteur_presume");
        let empeche = !emp.is_empty();
        Ok(PositionCellule {
            membre: !bloque,
            decideur: !empeche && (role_cercle == "titulaire" || role_cercle == "delegue"),
            bloque,
        })
    }

    /// Élèves dont le compte est responsable ou proche (lien de famille), sous ce compte ou sous un autre
    /// compte de la même personne. Un membre du personnel n'accède jamais au suivi de protection de ces
    /// élèves (préoccupations, dossiers IP, journal), même membre de la cellule. Tout lien compte, même
    /// suspendu, échu ou visé par une interdiction.
    pub(crate) async fn eleves_proches(
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        user: Uuid,
    ) -> Result<Vec<Uuid>, EntDbError> {
        let l: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT DISTINCT eleve_id FROM ent_eleve_lien \
              WHERE etablissement_id = $1 AND (user_id = $2 OR personne_id = ANY (ent_individu_personnes_du_compte($1, $2)))",
        )
        .bind(etab)
        .bind(user)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        Ok(l.into_iter().map(|(e,)| e).collect())
    }

    async fn ip_est_redacteur(
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        dossier: Uuid,
        user: Uuid,
    ) -> Result<bool, EntDbError> {
        let (b,): (bool,) =
            sqlx::query_as("SELECT EXISTS (SELECT 1 FROM ent_ip_redacteur WHERE etablissement_id = $1 AND dossier_id = $2 AND user_id = $3)")
                .bind(etab)
                .bind(dossier)
                .bind(user)
                .fetch_one(&mut *conn)
                .await
                .map_err(db)?;
        Ok(b)
    }

    /// Charge un dossier (verrouillé) et vérifie que l'acteur y a accès : cellule (membre, droit de lecture) ou rédacteur.
    pub(crate) async fn ip_charger(
        &self,
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        dossier: Uuid,
        verrou: bool,
    ) -> Result<(String, String, PositionCellule, bool), EntDbError> {
        let sql = if verrou {
            "SELECT nature, etat, eleve_id FROM ent_ip_dossier WHERE etablissement_id = $1 AND id = $2 FOR UPDATE"
        } else {
            "SELECT nature, etat, eleve_id FROM ent_ip_dossier WHERE etablissement_id = $1 AND id = $2"
        };
        let d: Option<(String, String, Uuid)> = sqlx::query_as(sql)
            .bind(etab)
            .bind(dossier)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?;
        let (nature, etat, eleve) = d.ok_or_else(introuvable)?;
        if Self::eleves_proches(&mut *conn, etab, acteur)
            .await?
            .contains(&eleve)
        {
            return Err(introuvable());
        }
        let jour = self.aujourdhui_etablissement_conn(&mut *conn, etab).await?;
        let pos = Self::ip_position(&mut *conn, etab, acteur, jour).await?;
        if pos.bloque {
            return Err(EntDbError::Forbidden);
        }
        let cellule = pos.membre
            && self
                .a_action_etablissement(etab, acteur, role, Action::SuiviIpLire)
                .await?;
        let redige = if nature == "ip" {
            Action::SuiviIpRediger
        } else {
            Action::SuiviSignalementRediger
        };
        let redacteur = Self::ip_est_redacteur(&mut *conn, etab, dossier, acteur).await?
            && self
                .a_action_etablissement(etab, acteur, role, redige)
                .await?;
        if !cellule && !redacteur {
            // Introuvable plutôt qu'interdit : on ne révèle pas l'existence d'un dossier.
            return Err(introuvable());
        }
        Ok((
            nature,
            etat,
            PositionCellule {
                membre: cellule,
                ..pos
            },
            redacteur,
        ))
    }

    fn ip_empreinte(texte: &str) -> String {
        let mut h = Sha256::new();
        h.update(texte.as_bytes());
        h.finalize().iter().map(|b| format!("{b:02x}")).collect()
    }

    // ─────────────────────────── Ouverture, rédaction ───────────────────────────

    /// Ouvre un dossier (SOC-130, SOC-140). L'ouvreur en est le rédacteur ; rien n'est notifié (R-SOC6).
    pub async fn ip_ouvrir(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
        nature: &str,
    ) -> Result<Uuid, EntDbError> {
        let droit = match nature {
            "ip" => Action::SuiviIpRediger,
            "signalement" => Action::SuiviSignalementRediger,
            _ => return Err(refus("démarche inconnue (ip ou signalement)")),
        };
        self.ip_exiger(etab, acteur, role, droit).await?;
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = self.aujourdhui_etablissement_conn(&mut tx, etab).await?;
        if Self::ip_position(&mut tx, etab, acteur, jour).await?.bloque {
            return Err(EntDbError::Forbidden);
        }
        if Self::eleves_proches(&mut tx, etab, acteur)
            .await?
            .contains(&eleve_id)
        {
            return Err(introuvable());
        }
        sqlx::query("INSERT INTO ent_ip_dossier (id, etablissement_id, eleve_id, nature, ouvert_par_user_id) VALUES ($1,$2,$3,$4,$5)")
            .bind(id)
            .bind(etab)
            .bind(eleve_id)
            .bind(nature)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(erreur_ecriture)?;
        sqlx::query(
            "INSERT INTO ent_ip_redacteur (etablissement_id, dossier_id, user_id, role_redaction, designe_par_user_id) VALUES ($1,$2,$3,'auteur',$3)",
        )
        .bind(etab)
        .bind(id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "protection",
            "ip_ouverture",
            Some(id),
            Some(nature),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Désigne un co-rédacteur (SOC-132) : un membre du personnel de l'établissement (un agent).
    pub async fn ip_co_redacteur_designer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        dossier: Uuid,
        user_id: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (nature, etat, pos, _) = self
            .ip_charger(&mut tx, etab, acteur, role, dossier, true)
            .await?;
        let auteur: Option<(Uuid,)> =
            sqlx::query_as("SELECT user_id FROM ent_ip_redacteur WHERE etablissement_id = $1 AND dossier_id = $2 AND role_redaction = 'auteur'")
                .bind(etab)
                .bind(dossier)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        if !(pos.membre || auteur.is_some_and(|(a,)| a == acteur)) {
            return Err(EntDbError::Forbidden);
        }
        if etat == "close" {
            return Err(conflit("dossier clos"));
        }
        if Self::suivi_agent_de(&mut tx, etab, user_id)
            .await?
            .is_none()
        {
            return Err(refus("le co-rédacteur doit être un membre du personnel"));
        }
        let _ = nature;
        let proche: (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_ip_dossier WHERE etablissement_id = $1 AND id = $2 AND eleve_id = ANY ($3))",
        )
        .bind(etab)
        .bind(dossier)
        .bind(Self::eleves_proches(&mut tx, etab, user_id).await?)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if proche.0 {
            return Err(refus(
                "cette personne ne peut pas être désignée sur ce dossier",
            ));
        }
        sqlx::query(
            "INSERT INTO ent_ip_redacteur (etablissement_id, dossier_id, user_id, role_redaction, designe_par_user_id) VALUES ($1,$2,$3,'co',$4)",
        )
        .bind(etab)
        .bind(dossier)
        .bind(user_id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "protection",
            "ip_co_redacteur",
            Some(dossier),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Ajoute une version (corriger = ajouter). Après transmission, une version est un **complément** (SOC-142) : le dossier reste transmis.
    pub async fn ip_version_ajouter(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        dossier: Uuid,
        texte: &str,
    ) -> Result<Uuid, EntDbError> {
        let texte = texte.trim();
        if texte.is_empty() {
            return Err(refus("le texte est vide"));
        }
        if texte.chars().count() > TEXTE_MAX {
            return Err(refus("texte trop long (20 000 caractères)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (nature, etat, pos, redacteur) = self
            .ip_charger(&mut tx, etab, acteur, role, dossier, true)
            .await?;
        let droit = if nature == "ip" {
            Action::SuiviIpRediger
        } else {
            Action::SuiviSignalementRediger
        };
        if !(redacteur
            || (pos.membre
                && self
                    .a_action_etablissement(etab, acteur, role, droit)
                    .await?))
        {
            return Err(EntDbError::Forbidden);
        }
        if etat == "close" {
            return Err(conflit("dossier clos"));
        }
        let complement = etat == "transmise";
        let (n,): (i32,) = sqlx::query_as("SELECT COALESCE(max(numero), 0) + 1 FROM ent_ip_version WHERE etablissement_id = $1 AND dossier_id = $2")
            .bind(etab)
            .bind(dossier)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let id = Uuid::new_v4();
        let scelle = self
            .infirmerie_repo()
            .champs()
            .sceller(T_VERSION, "texte", id, texte)?;
        sqlx::query(
            "INSERT INTO ent_ip_version (id, etablissement_id, dossier_id, numero, texte, empreinte, complement, cree_par_user_id) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(id)
        .bind(etab)
        .bind(dossier)
        .bind(n)
        .bind(scelle)
        .bind(Self::ip_empreinte(texte))
        .bind(complement)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        // Une nouvelle version avant transmission redemande une validation : le dossier revient en rédaction n'est pas permis
        // (l'état ne recule pas) ; la validation porte sur la dernière version, ce que contrôlent `ip_valider` et la transmission.
        sqlx::query(
            "UPDATE ent_ip_dossier SET modifie_le = now() WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(dossier)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "protection",
            "ip_version",
            Some(id),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Versions d'un dossier (texte déchiffré), pour le rédacteur et la cellule. La lecture est tracée.
    pub async fn ip_versions_lire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        dossier: Uuid,
    ) -> Result<Vec<VersionIp>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.ip_charger(&mut tx, etab, acteur, role, dossier, false)
            .await?;
        #[allow(clippy::type_complexity)]
        let l: Vec<(Uuid, i32, String, String, bool, Uuid, DateTime<Utc>, bool)> = sqlx::query_as(
            "SELECT v.id, v.numero, v.texte, v.empreinte, v.complement, v.cree_par_user_id, v.cree_le, \
                    EXISTS (SELECT 1 FROM ent_ip_validation w WHERE w.etablissement_id = v.etablissement_id AND w.version_id = v.id) \
             FROM ent_ip_version v WHERE v.etablissement_id = $1 AND v.dossier_id = $2 ORDER BY v.numero",
        )
        .bind(etab)
        .bind(dossier)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let champs = self.infirmerie_repo().champs();
        let mut v = Vec::with_capacity(l.len());
        for (id, numero, stocke, empreinte, complement, par, le, validee) in l {
            v.push(VersionIp {
                id,
                numero,
                texte: champs.ouvrir(T_VERSION, "texte", id, &stocke)?,
                empreinte,
                complement,
                cree_par_user_id: par,
                cree_le: le,
                validee,
            });
        }
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "protection",
            "ip_lecture",
            Some(dossier),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ─────────────────────────── Validation, information, transmission ───────────────────────────

    /// Valide la **dernière** version (SOC-134) : décideur non empêché de la cellule, session ouverte avec une passkey.
    pub async fn ip_valider(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        dossier: Uuid,
        session_id: Uuid,
        passkey: bool,
    ) -> Result<Uuid, EntDbError> {
        self.ip_exiger(etab, acteur, role, Action::SuiviIpValider)
            .await?;
        if !passkey {
            return Err(refus(
                "la validation exige une session ouverte avec une passkey",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (_, etat, pos, _) = self
            .ip_charger(&mut tx, etab, acteur, role, dossier, true)
            .await?;
        if !pos.decideur {
            return Err(EntDbError::Forbidden);
        }
        if etat == "close" {
            return Err(conflit("dossier clos"));
        }
        let derniere: Option<(Uuid, bool)> = sqlx::query_as(
            "SELECT v.id, EXISTS (SELECT 1 FROM ent_ip_validation w WHERE w.etablissement_id = v.etablissement_id AND w.version_id = v.id) \
             FROM ent_ip_version v WHERE v.etablissement_id = $1 AND v.dossier_id = $2 ORDER BY v.numero DESC LIMIT 1",
        )
        .bind(etab)
        .bind(dossier)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (version, deja) = derniere.ok_or_else(|| refus("aucune version à valider"))?;
        if deja {
            return Err(conflit("la dernière version est déjà validée"));
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_ip_validation (id, etablissement_id, version_id, valide_par_user_id, preuve_session_id) VALUES ($1,$2,$3,$4,$5)")
            .bind(id)
            .bind(etab)
            .bind(version)
            .bind(acteur)
            .bind(session_id)
            .execute(&mut *tx)
            .await
            .map_err(erreur_ecriture)?;
        // Un complément validé après transmission laisse le dossier « transmis » (l'état ne recule pas).
        sqlx::query(
            "UPDATE ent_ip_dossier SET etat = CASE WHEN etat = 'redaction' THEN 'validee' ELSE etat END, modifie_le = now() \
             WHERE etablissement_id = $1 AND id = $2",
        )
            .bind(etab)
            .bind(dossier)
            .execute(&mut *tx)
            .await
            .map_err(erreur_ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "protection",
            "ip_validation",
            Some(version),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Consigne la décision humaine sur l'information des titulaires (SOC-135, R-SOC9). Aucun envoi (R-SOC6).
    pub async fn ip_titulaires_consigner(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        dossier: Uuid,
        informes: bool,
        motif: Option<&str>,
        moyen: Option<&str>,
    ) -> Result<(), EntDbError> {
        self.ip_exiger(etab, acteur, role, Action::SuiviIpValider)
            .await?;
        if informes && motif.is_some() {
            return Err(refus(
                "un motif n'a de sens que si les titulaires ne sont pas informés",
            ));
        }
        if !informes && (motif.is_none() || moyen.is_some()) {
            return Err(refus("si les titulaires ne sont pas informés, indiquer le motif (intérêt contraire de l'enfant)"));
        }
        if motif.is_some_and(|m| !MOTIFS_NON_INFORMES.contains(&m))
            || moyen.is_some_and(|m| !MOYENS_INFORMATION.contains(&m))
        {
            return Err(refus("code inconnu"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (nature, etat, pos, _) = self
            .ip_charger(&mut tx, etab, acteur, role, dossier, true)
            .await?;
        if !pos.decideur {
            return Err(EntDbError::Forbidden);
        }
        if nature != "ip" {
            return Err(refus(
                "l'information des titulaires ne concerne que l'information préoccupante",
            ));
        }
        if etat == "close" {
            return Err(conflit("dossier clos"));
        }
        sqlx::query(
            "INSERT INTO ent_ip_information_titulaires (id, etablissement_id, dossier_id, decision, motif_code, par_user_id, moyen) VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(dossier)
        .bind(if informes { "informes" } else { "non_informes" })
        .bind(motif)
        .bind(acteur)
        .bind(moyen)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "protection",
            "ip_titulaires",
            Some(dossier),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Transmet la dernière version validée (SOC-136, SOC-141) : à la CRIP pour une IP, au parquet pour un signalement ; un
    /// signalement peut ajouter une copie à la CRIP. Le signalement exige une session passkey. Renvoie les identifiants de transmission.
    pub async fn ip_transmettre(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        dossier: Uuid,
        canal: &str,
        copie_crip: bool,
        passkey: bool,
    ) -> Result<Vec<Uuid>, EntDbError> {
        if !CANAUX.contains(&canal) {
            return Err(refus("canal inconnu"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (nature, etat, pos, _) = self
            .ip_charger(&mut tx, etab, acteur, role, dossier, true)
            .await?;
        let droit = if nature == "ip" {
            Action::SuiviIpTransmettre
        } else {
            Action::SuiviSignalementTransmettre
        };
        if !pos.membre
            || !self
                .a_action_etablissement(etab, acteur, role, droit)
                .await?
        {
            return Err(EntDbError::Forbidden);
        }
        if nature == "signalement" {
            if !pos.decideur {
                return Err(EntDbError::Forbidden);
            }
            if !passkey {
                return Err(refus(
                    "la transmission d'un signalement exige une session ouverte avec une passkey",
                ));
            }
        }
        if nature == "ip" && copie_crip {
            return Err(refus("la copie à la CRIP ne concerne que le signalement"));
        }
        if etat != "validee" && etat != "transmise" {
            return Err(conflit("le dossier doit être validé avant d'être transmis"));
        }
        let derniere: Option<(Uuid, String)> =
            sqlx::query_as("SELECT id, empreinte FROM ent_ip_version WHERE etablissement_id = $1 AND dossier_id = $2 ORDER BY numero DESC LIMIT 1")
                .bind(etab)
                .bind(dossier)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        let (version, empreinte) = derniere.ok_or_else(|| refus("aucune version"))?;
        let (deja,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_ip_transmission WHERE etablissement_id = $1 AND version_id = $2 AND destinataire = $3)",
        )
        .bind(etab)
        .bind(version)
        .bind(if nature == "ip" { "crip" } else { "parquet" })
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if deja {
            return Err(conflit("cette version a déjà été transmise"));
        }
        let mut destinataires = vec![if nature == "ip" { "crip" } else { "parquet" }];
        if copie_crip {
            destinataires.push("crip");
        }
        let mut ids = Vec::new();
        for d in destinataires {
            let id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_ip_transmission (id, etablissement_id, dossier_id, version_id, destinataire, canal, empreinte, transmis_par_user_id) \
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
            )
            .bind(id)
            .bind(etab)
            .bind(dossier)
            .bind(version)
            .bind(d)
            .bind(canal)
            .bind(&empreinte)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(erreur_ecriture)?;
            Self::suivi_tracer(
                &mut tx,
                etab,
                acteur,
                role,
                "protection",
                "ip_transmission",
                Some(id),
                Some(d),
            )
            .await?;
            ids.push(id);
        }
        sqlx::query("UPDATE ent_ip_dossier SET etat = 'transmise', modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(dossier)
            .execute(&mut *tx)
            .await
            .map_err(erreur_ecriture)?;
        tx.commit().await.map_err(db)?;
        Ok(ids)
    }

    /// Dépose l'accusé de réception d'une transmission (SOC-137).
    pub async fn ip_accuse_deposer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        transmission: Uuid,
        objet_id: Uuid,
    ) -> Result<(), EntDbError> {
        self.ip_exiger(etab, acteur, role, Action::SuiviIpTransmettre)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d: Option<(Uuid,)> = sqlx::query_as(
            "SELECT dossier_id FROM ent_ip_transmission WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(transmission)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (dossier,) = d.ok_or_else(introuvable)?;
        let (_, _, pos, _) = self
            .ip_charger(&mut tx, etab, acteur, role, dossier, true)
            .await?;
        if !pos.membre {
            return Err(EntDbError::Forbidden);
        }
        let r = sqlx::query("UPDATE ent_ip_transmission SET accuse_objet_id = $3 WHERE etablissement_id = $1 AND id = $2 AND accuse_objet_id IS NULL")
            .bind(etab)
            .bind(transmission)
            .bind(objet_id)
            .execute(&mut *tx)
            .await
            .map_err(erreur_ecriture)?;
        if r.rows_affected() == 0 {
            return Err(conflit("accusé déjà déposé"));
        }
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "protection",
            "ip_accuse",
            Some(transmission),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Enregistre un retour de la CRIP ou du parquet (SOC-138).
    pub async fn ip_retour_enregistrer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        dossier: Uuid,
        nature_code: &str,
        recu_le: NaiveDate,
        objet_id: Option<Uuid>,
    ) -> Result<Uuid, EntDbError> {
        self.ip_exiger(etab, acteur, role, Action::SuiviIpTransmettre)
            .await?;
        if !NATURES_RETOUR.contains(&nature_code) {
            return Err(refus("nature de retour inconnue"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (_, etat, pos, _) = self
            .ip_charger(&mut tx, etab, acteur, role, dossier, true)
            .await?;
        if !pos.membre {
            return Err(EntDbError::Forbidden);
        }
        if etat != "transmise" {
            return Err(conflit(
                "aucun retour n'est attendu avant la transmission ou après la clôture",
            ));
        }
        let jour = self.aujourdhui_etablissement_conn(&mut tx, etab).await?;
        if recu_le > jour {
            return Err(refus("date de réception dans le futur"));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_ip_retour (id, etablissement_id, dossier_id, nature_code, recu_le, objet_id, saisi_par_user_id) VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(id)
        .bind(etab)
        .bind(dossier)
        .bind(nature_code)
        .bind(recu_le)
        .bind(objet_id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "protection",
            "ip_retour",
            Some(id),
            Some(nature_code),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Joint une pièce du coffre (SOC-133).
    pub async fn ip_piece_ajouter(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        dossier: Uuid,
        objet_id: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (_, etat, _, _) = self
            .ip_charger(&mut tx, etab, acteur, role, dossier, true)
            .await?;
        if etat == "close" {
            return Err(conflit("dossier clos"));
        }
        sqlx::query("INSERT INTO ent_ip_piece (id, etablissement_id, dossier_id, objet_id, ajoutee_par_user_id) VALUES ($1,$2,$3,$4,$5)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(dossier)
            .bind(objet_id)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(erreur_ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "protection",
            "ip_piece",
            Some(dossier),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Clôt le dossier (SOC-144), motif codé.
    pub async fn ip_cloturer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        dossier: Uuid,
        motif: &str,
    ) -> Result<(), EntDbError> {
        self.ip_exiger(etab, acteur, role, Action::SuiviIpTransmettre)
            .await?;
        if !MOTIFS_CLOTURE.contains(&motif) {
            return Err(refus("motif de clôture inconnu"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (_, etat, pos, _) = self
            .ip_charger(&mut tx, etab, acteur, role, dossier, true)
            .await?;
        if !pos.membre {
            return Err(EntDbError::Forbidden);
        }
        if etat == "close" {
            return Err(conflit("dossier déjà clos"));
        }
        sqlx::query(
            "UPDATE ent_ip_dossier SET etat = 'close', clos_le = now(), motif_cloture_code = $3, modifie_le = now() WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(dossier)
        .bind(motif)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "protection",
            "ip_cloture",
            Some(dossier),
            Some(motif),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ─────────────────────────── Lecture ───────────────────────────

    async fn ip_resume(
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        dossier: Uuid,
    ) -> Result<DossierProtection, EntDbError> {
        #[allow(clippy::type_complexity)]
        let r: Option<(Uuid, Uuid, String, String, DateTime<Utc>, i64, bool)> = sqlx::query_as(
            "SELECT d.id, d.eleve_id, d.nature, d.etat, d.ouvert_le, \
                    (SELECT count(*) FROM ent_ip_version v WHERE v.etablissement_id = d.etablissement_id AND v.dossier_id = d.id), \
                    COALESCE((SELECT EXISTS (SELECT 1 FROM ent_ip_validation w WHERE w.etablissement_id = d.etablissement_id AND w.version_id = \
                        (SELECT v.id FROM ent_ip_version v WHERE v.etablissement_id = d.etablissement_id AND v.dossier_id = d.id ORDER BY v.numero DESC LIMIT 1))), false) \
             FROM ent_ip_dossier d WHERE d.etablissement_id = $1 AND d.id = $2",
        )
        .bind(etab)
        .bind(dossier)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        let (id, eleve_id, nature, etat, ouvert_le, versions, derniere_validee) =
            r.ok_or_else(introuvable)?;
        Ok(DossierProtection {
            id,
            eleve_id,
            nature,
            etat,
            ouvert_le,
            versions,
            derniere_validee,
        })
    }

    /// Un dossier : statut pour un rédacteur, statut et suites pour la cellule (R-SOC12).
    pub async fn ip_dossier_lire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        dossier: Uuid,
    ) -> Result<DossierDetail, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (_, _, pos, _) = self
            .ip_charger(&mut tx, etab, acteur, role, dossier, false)
            .await?;
        let resume = Self::ip_resume(&mut tx, etab, dossier).await?;
        let suites = if pos.membre {
            let info: Option<(String, Option<String>)> =
                sqlx::query_as("SELECT decision, motif_code FROM ent_ip_information_titulaires WHERE etablissement_id = $1 AND dossier_id = $2")
                    .bind(etab)
                    .bind(dossier)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(db)?;
            let transmissions = sqlx::query_as::<_, TransmissionIp>(
                "SELECT id, version_id, destinataire, canal, empreinte, transmis_le, accuse_objet_id FROM ent_ip_transmission \
                 WHERE etablissement_id = $1 AND dossier_id = $2 ORDER BY transmis_le, id",
            )
            .bind(etab)
            .bind(dossier)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let retours = sqlx::query_as::<_, RetourIp>(
                "SELECT id, nature_code, recu_le, objet_id FROM ent_ip_retour WHERE etablissement_id = $1 AND dossier_id = $2 ORDER BY recu_le, id",
            )
            .bind(etab)
            .bind(dossier)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let pieces: Vec<(Uuid,)> = sqlx::query_as("SELECT objet_id FROM ent_ip_piece WHERE etablissement_id = $1 AND dossier_id = $2 ORDER BY le, id")
                .bind(etab)
                .bind(dossier)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
            Some(SuitesIp {
                information_titulaires: info.as_ref().map(|i| i.0.clone()),
                motif_non_information: info.and_then(|i| i.1),
                transmissions,
                retours,
                pieces: pieces.into_iter().map(|p| p.0).collect(),
            })
        } else {
            None
        };
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "protection",
            "ip_statut",
            Some(dossier),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(DossierDetail {
            dossier: resume,
            suites,
        })
    }

    /// Dossiers visibles de l'acteur : tous pour la cellule (éventuellement d'un élève, SOC-143), les siens pour un rédacteur.
    pub async fn ip_dossiers_lister(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Option<Uuid>,
    ) -> Result<Vec<DossierProtection>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = self.aujourdhui_etablissement_conn(&mut tx, etab).await?;
        let pos = Self::ip_position(&mut tx, etab, acteur, jour).await?;
        if pos.bloque {
            return Err(EntDbError::Forbidden);
        }
        let cellule = pos.membre
            && self
                .a_action_etablissement(etab, acteur, role, Action::SuiviIpLire)
                .await?;
        let redacteur = self
            .a_action_etablissement(etab, acteur, role, Action::SuiviIpRediger)
            .await?
            || self
                .a_action_etablissement(etab, acteur, role, Action::SuiviSignalementRediger)
                .await?;
        if !cellule && !redacteur {
            return Err(EntDbError::Forbidden);
        }
        let proches = Self::eleves_proches(&mut tx, etab, acteur).await?;
        let ids: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT d.id FROM ent_ip_dossier d WHERE d.etablissement_id = $1 AND ($2::uuid IS NULL OR d.eleve_id = $2) \
               AND NOT (d.eleve_id = ANY ($5)) \
               AND ($3 OR EXISTS (SELECT 1 FROM ent_ip_redacteur r WHERE r.etablissement_id = d.etablissement_id AND r.dossier_id = d.id AND r.user_id = $4)) \
             ORDER BY d.ouvert_le DESC, d.id",
        )
        .bind(etab)
        .bind(eleve)
        .bind(cellule)
        .bind(acteur)
        .bind(&proches)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut v = Vec::with_capacity(ids.len());
        for (id,) in ids {
            v.push(Self::ip_resume(&mut tx, etab, id).await?);
        }
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "protection",
            "ip_liste",
            None,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Dossiers transmis sans retour depuis plus que le délai de relance de l'établissement (SOC-139). Cellule seulement.
    pub async fn ip_relances_dues(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<Uuid>, EntDbError> {
        self.ip_exiger(etab, acteur, role, Action::SuiviIpLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = self.aujourdhui_etablissement_conn(&mut tx, etab).await?;
        let pos = Self::ip_position(&mut tx, etab, acteur, jour).await?;
        if !pos.membre {
            return Err(EntDbError::Forbidden);
        }
        let proches = Self::eleves_proches(&mut tx, etab, acteur).await?;
        let v: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT d.id FROM ent_ip_dossier d \
               LEFT JOIN ent_sui_parametre p ON p.etablissement_id = d.etablissement_id \
              WHERE d.etablissement_id = $1 AND d.etat = 'transmise' AND NOT (d.eleve_id = ANY ($2)) \
                AND NOT EXISTS (SELECT 1 FROM ent_ip_retour r WHERE r.etablissement_id = d.etablissement_id AND r.dossier_id = d.id) \
                AND (SELECT max(t.transmis_le) FROM ent_ip_transmission t WHERE t.etablissement_id = d.etablissement_id AND t.dossier_id = d.id) \
                    < now() - make_interval(days => COALESCE(p.relance_ip_jours, 15)::int) \
              ORDER BY d.ouvert_le, d.id",
        )
        .bind(etab)
        .bind(&proches)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "protection",
            "ip_relances",
            None,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(v.into_iter().map(|(i,)| i).collect())
    }
}
