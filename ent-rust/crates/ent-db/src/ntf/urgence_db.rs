//! Socle 8, lot N10 (urgence et crise) — alertes, exercices, points de situation, accusés, suivi.
//!
//! Déroulé (`08_NOTIFICATIONS.md` §14) : la direction **prépare** (choisit le modèle, voit l'audience comptée), puis
//! **confirme** (deuxième geste, valable quelques minutes, à usage unique, réservé à son auteur). Aucun délai d'annulation :
//! « envoyée par erreur » envoie tout de suite un correctif. Les personnels présents sont joints d'abord, les familles
//! quelques secondes après. Les personnes sous interdiction ou « ne pas solliciter » sont exclues et comptées.
//!
//! **Remise simulée.** Tant qu'aucun fournisseur (push, SMS, e-mail) n'est branché, chaque personne reçoit une ligne de
//! suivi au statut `simule` avec les canaux qui l'auraient jointe : l'alerte, le suivi, les accusés et les exercices
//! fonctionnent de bout en bout sans aucun envoi externe. L'envoi réel consommera les lignes `a_envoyer`.
//!
//! **Confirmation par passkey** : aucun mécanisme générique d'élévation d'authentification n'existe encore ; le second
//! geste serveur remplace la passkey en attendant (à brancher, signalé à la revue de sécurité).

use chrono::{DateTime, Duration, NaiveDate, Utc};
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

use super::contrat::DroitRequis;
use super::destinataires::{exclusion, personnes_de_l_eleve, sujet_gele};
use super::urgence::*;
use crate::notifications::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

fn conflit(m: &'static str) -> EntDbError {
    EntDbError::ConflitDossier(m)
}

fn invalide(m: &'static str) -> EntDbError {
    EntDbError::SaisieInvalide(m)
}

/// Aucun fournisseur branché : à passer à `false` avec l'envoi réel, en même temps que la passkey de confirmation.
const REMISE_SIMULEE: bool = true;

// ───────────────────────────── Vues ─────────────────────────────

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ModeleVue {
    pub code: String,
    pub titre: String,
    pub texte: String,
    /// Texte adapté par l'établissement (sinon texte livré).
    pub personnalise: bool,
    pub actif: bool,
    pub revu_le: Option<NaiveDate>,
    /// Plus d'un an depuis la dernière revue : la direction est rappelée.
    pub revision_due: bool,
    /// Se déclenche seul (sinon : suite d'une alerte en cours).
    pub declenchable: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DemandeUrgence {
    pub modele: String,
    #[serde(default)]
    pub exercice: bool,
    /// Exercice : familles jointes seulement si demandé (défaut : personnels seuls). Hors exercice : sans effet.
    #[serde(default)]
    pub avec_familles: bool,
    pub phrase: Option<String>,
    pub perimetre_type: Option<String>,
    pub perimetre_ref: Option<String>,
    /// Suite d'une alerte en cours : point de situation, fin d'alerte, correction.
    pub suite_de: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Default, PartialEq, Eq)]
pub struct AudienceVue {
    pub personnels: i64,
    pub familles: i64,
    /// Exclus par une mesure de protection : la direction décide d'un contact individuel.
    pub exclus: i64,
    pub non_joignables: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ApercuUrgence {
    pub preparation_id: Uuid,
    pub modele: String,
    pub texte: String,
    pub exercice: bool,
    pub audience: AudienceVue,
    /// `true` : aucun push, SMS ni e-mail ne part, l'alerte n'est visible que dans l'ENT. L'écran doit le dire.
    pub remise_simulee: bool,
    pub expire_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct UrgenceVue {
    pub id: Uuid,
    pub modele: String,
    pub exercice: bool,
    pub texte: String,
    pub statut: String,
    pub suite_de: Option<Uuid>,
    pub declenche_le: DateTime<Utc>,
    pub clos_le: Option<DateTime<Utc>>,
    pub audience: AudienceVue,
    /// `true` : aucun push, SMS ni e-mail n'est parti ; joindre les personnes par un autre moyen.
    pub remise_simulee: bool,
}

#[derive(Debug, Clone, Serialize, Default, PartialEq, Eq)]
pub struct Taux {
    pub total: i64,
    pub accuses: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SansAccuse {
    pub compte_id: Uuid,
    pub nom: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SuiviUrgence {
    pub urgence: UrgenceVue,
    pub personnels: Taux,
    pub familles: Taux,
    /// Personnels sans accusé après deux minutes.
    pub sans_accuse: Vec<SansAccuse>,
    pub non_joignables: i64,
    pub exclus: i64,
    pub suites: Vec<UrgenceVue>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MonAlerte {
    pub urgence_id: Uuid,
    pub modele: String,
    pub exercice: bool,
    pub texte: String,
    pub statut: String,
    pub declenche_le: DateTime<Utc>,
    pub accuse_le: Option<DateTime<Utc>>,
}

// ───────────────────────────── Audience ─────────────────────────────

pub(super) struct CiblePrete {
    pub(super) vague: i16,
    pub(super) role: &'static str,
    pub(super) compte_id: Option<Uuid>,
    pub(super) personne_id: Option<Uuid>,
    pub(super) eleve_id: Option<Uuid>,
    pub(super) exclusion: Option<String>,
    pub(super) canaux: Vec<&'static str>,
}

impl CiblePrete {
    fn statut(&self) -> &'static str {
        if self.exclusion.is_some() {
            "exclu"
        } else if self.canaux.is_empty() {
            "non_joignable"
        } else {
            "simule"
        }
    }
}

fn audience_de(cibles: &[CiblePrete]) -> AudienceVue {
    let mut a = AudienceVue::default();
    for c in cibles {
        match c.statut() {
            "exclu" => a.exclus += 1,
            "non_joignable" => a.non_joignables += 1,
            _ if c.role == "personnel" => a.personnels += 1,
            _ => a.familles += 1,
        }
    }
    a
}

/// Personnels de l'établissement (tout profil sauf parent et élève) dont l'accès est ouvert aujourd'hui : un agent parti,
/// suspendu ou en fin de contrat ne reçoit pas l'alerte.
pub(super) async fn personnels(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<Vec<CiblePrete>, EntDbError> {
    let lignes: Vec<(Uuid, Option<String>, Option<String>, bool)> = sqlx::query_as(
        "SELECT m.user_id, u.email, u.telephone,
                EXISTS (SELECT 1 FROM ent_push_device d
                         WHERE d.etablissement_id = m.etablissement_id AND d.user_id = m.user_id
                           AND ent_push_actif(d.revoked_at, d.session_id, d.last_seen_at, d.user_id, d.etablissement_id)) AS push
           FROM ent_membership m
           JOIN ent_user u ON u.id = m.user_id
          WHERE m.etablissement_id = $1 AND m.role NOT IN ('parent', 'eleve')
            AND ent_acces_ouvert(m.user_id, m.etablissement_id)
            AND NOT ent_agent_acces_suspendu(m.user_id, m.etablissement_id)
          ORDER BY m.user_id",
    )
    .bind(etab)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(lignes
        .into_iter()
        .map(|(compte, email, tel, push)| {
            let mut canaux = vec!["inapp"];
            if push {
                canaux.push("push");
            }
            if tel
                .as_deref()
                .is_some_and(|t| !ent_sms::normalize_phone(t).is_empty())
            {
                canaux.push("sms");
            }
            if email.as_deref().is_some_and(|e| e.contains('@')) {
                canaux.push("email");
            }
            CiblePrete {
                vague: 1,
                role: "personnel",
                compte_id: Some(compte),
                personne_id: None,
                eleve_id: None,
                exclusion: None,
                canaux,
            }
        })
        .collect())
}

/// Familles des élèves actifs : une fois par personne, protections respectées (`urgence::fusionner_familles`).
async fn familles(
    conn: &mut PgConnection,
    etab: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<Vec<CiblePrete>, EntDbError> {
    let eleves: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM ent_eleve WHERE etablissement_id = $1 AND status = 'actif' ORDER BY id",
    )
    .bind(etab)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    familles_de(conn, etab, eleves, maintenant).await
}

/// Familles d'une liste d'élèves (une classe, par exemple), mêmes règles de protection que l'alerte.
pub(super) async fn familles_de(
    conn: &mut PgConnection,
    etab: Uuid,
    eleves: Vec<Uuid>,
    maintenant: DateTime<Utc>,
) -> Result<Vec<CiblePrete>, EntDbError> {
    let mut entrees = Vec::new();
    for eleve in eleves {
        // Dossier gelé (décès de l'élève) : sa famille n'est pas jointe pour lui.
        let gele = sujet_gele(conn, etab, "eleve", eleve).await.map_err(db)?;
        for mut r in personnes_de_l_eleve(conn, etab, eleve, DroitRequis::Lien, maintenant)
            .await
            .map_err(db)?
        {
            if gele && r.exclusion.is_none() {
                r.exclusion = Some(exclusion::GEL);
            }
            entrees.push((eleve, r));
        }
    }
    Ok(fusionner_familles(entrees)
        .into_iter()
        .map(|c| CiblePrete {
            vague: 2,
            role: "famille",
            compte_id: c.compte_id,
            personne_id: Some(c.personne_id),
            eleve_id: Some(c.eleve_id),
            exclusion: c.exclusion,
            canaux: c.canaux,
        })
        .collect())
}

async fn audience_neuve(
    conn: &mut PgConnection,
    etab: Uuid,
    avec_familles: bool,
    maintenant: DateTime<Utc>,
) -> Result<Vec<CiblePrete>, EntDbError> {
    let mut v = personnels(conn, etab).await?;
    if avec_familles {
        // Un personnel qui est aussi parent est joint une seule fois, avec les personnels.
        let agents: HashSet<Uuid> = v.iter().filter_map(|c| c.compte_id).collect();
        v.extend(
            familles(conn, etab, maintenant)
                .await?
                .into_iter()
                .filter(|c| c.compte_id.is_none_or(|id| !agents.contains(&id))),
        );
    }
    Ok(v)
}

/// Une suite (point, fin, correction) rejoint les personnes déjà jointes par l'alerte d'origine : elle n'élargit jamais
/// l'audience. Les mesures de protection sont relues : une famille interdite depuis l'alerte est exclue et comptée.
async fn audience_de_l_origine(
    conn: &mut PgConnection,
    etab: Uuid,
    origine: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<Vec<CiblePrete>, EntDbError> {
    let lignes: Vec<(i16, String, Option<Uuid>, Option<Uuid>, Option<Uuid>, String)> = sqlx::query_as(
        "SELECT vague, role, compte_id, personne_id, eleve_id, canaux
           FROM ent_ntf_urgence_cible
          WHERE etablissement_id = $1 AND urgence_id = $2 AND statut IN ('simule', 'envoye', 'a_envoyer')",
    )
    .bind(etab)
    .bind(origine)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let proteges: HashMap<Uuid, String> = if lignes.iter().any(|l| l.1 == "famille") {
        familles(conn, etab, maintenant)
            .await?
            .into_iter()
            .filter_map(|c| {
                let code = c
                    .exclusion
                    .filter(|e| exclusion::SENSIBLES.contains(&e.as_str()))?;
                Some((c.personne_id?, code))
            })
            .collect()
    } else {
        HashMap::new()
    };
    Ok(lignes
        .into_iter()
        .map(|(vague, role, compte_id, personne_id, eleve_id, canaux)| {
            let famille = role != "personnel";
            let exclusion = personne_id
                .filter(|_| famille)
                .and_then(|p| proteges.get(&p).cloned());
            CiblePrete {
                vague,
                role: if famille { "famille" } else { "personnel" },
                compte_id,
                personne_id,
                eleve_id,
                canaux: if exclusion.is_some() {
                    Vec::new()
                } else {
                    ["inapp", "push", "sms", "email"]
                        .into_iter()
                        .filter(|c| canaux.split(',').any(|x| x == *c))
                        .collect()
                },
                exclusion,
            }
        })
        .collect())
}

// ───────────────────────────── Modèles ─────────────────────────────

async fn texte_du_modele(
    conn: &mut PgConnection,
    etab: Uuid,
    m: &ModeleUrgence,
) -> Result<String, EntDbError> {
    let perso: Option<(String, bool)> = sqlx::query_as(
        "SELECT texte, actif FROM ent_ntf_urgence_modele WHERE etablissement_id = $1 AND modele = $2",
    )
    .bind(etab)
    .bind(m.code)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    match perso {
        Some((_, false)) => Err(conflit("ce modèle est désactivé pour l'établissement")),
        Some((t, true)) => Ok(t),
        None => Ok(m.texte.to_string()),
    }
}

impl PgEnt {
    /// Modèles d'urgence de l'établissement, avec le rappel de revue annuelle.
    pub async fn ntf_urgence_modeles_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<ModeleVue>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::NotificationsUrgenceDeclencher)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let lignes: Vec<(String, String, bool, NaiveDate, bool)> = sqlx::query_as(
            "SELECT modele, texte, actif, revu_le, (revu_le < current_date - 365) AS due
               FROM ent_ntf_urgence_modele WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(MODELES
            .iter()
            .map(|m| {
                let perso = lignes.iter().find(|l| l.0 == m.code);
                ModeleVue {
                    code: m.code.to_string(),
                    titre: m.titre.to_string(),
                    texte: perso.map_or(m.texte, |l| l.1.as_str()).to_string(),
                    personnalise: perso.is_some(),
                    actif: perso.is_none_or(|l| l.2),
                    revu_le: perso.map(|l| l.3),
                    revision_due: perso.is_some_and(|l| l.4),
                    declenchable: m.genre == Genre::Alerte,
                }
            })
            .collect())
    }

    /// Valide à froid le texte d'un modèle (ou le désactive) ; la revue annuelle repart de ce jour.
    pub async fn ntf_urgence_regler_modele_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        code: &str,
        texte: &str,
        actif: bool,
    ) -> Result<ModeleVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::NotificationsUrgenceModelesGerer)
            .await?;
        let Some(m) = modele(code) else {
            return Err(invalide("modèle d'urgence inconnu"));
        };
        let texte = texte.trim();
        if !(10..=600).contains(&texte.chars().count()) {
            return Err(invalide(
                "le texte d'un modèle compte de 10 à 600 caractères",
            ));
        }
        if texte.chars().any(|c| c.is_control() && c != '\n') {
            return Err(invalide("le texte contient un caractère interdit"));
        }
        if parle_d_exercice(texte) {
            return Err(invalide(MENTION_EXERCICE_RESERVEE));
        }
        if !actif && m.genre == Genre::Suite {
            return Err(invalide(
                "le point de situation, la fin d'alerte et la correction restent disponibles : sans eux, une alerte ne pourrait plus être close",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        sqlx::query(
            "INSERT INTO ent_ntf_urgence_modele (etablissement_id, modele, texte, actif, revu_le, maj_par, maj_le)
             VALUES ($1, $2, $3, $4, current_date, $5, now())
             ON CONFLICT (etablissement_id, modele) DO UPDATE
                SET texte = EXCLUDED.texte, actif = EXCLUDED.actif, revu_le = current_date,
                    maj_par = EXCLUDED.maj_par, maj_le = now()",
        )
        .bind(etab)
        .bind(m.code)
        .bind(texte)
        .bind(actif)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(ModeleVue {
            code: m.code.to_string(),
            titre: m.titre.to_string(),
            texte: texte.to_string(),
            personnalise: true,
            actif,
            revu_le: Some(Utc::now().date_naive()),
            revision_due: false,
            declenchable: m.genre == Genre::Alerte,
        })
    }

    // ───────────────────── Premier geste : l'aperçu ─────────────────────

    pub async fn ntf_urgence_preparer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        d: DemandeUrgence,
    ) -> Result<ApercuUrgence, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::NotificationsUrgenceDeclencher)
            .await?;
        let Some(m) = modele(&d.modele) else {
            return Err(invalide("modèle d'urgence inconnu"));
        };
        let phrase = match d.phrase.as_deref().map(str::trim).filter(|p| !p.is_empty()) {
            Some(p) => Some(phrase_valide(p).map_err(invalide)?),
            None => None,
        };
        let (ptype, pref) = (
            d.perimetre_type.as_deref().unwrap_or("etablissement"),
            d.perimetre_ref.as_deref(),
        );
        perimetre_valide(ptype, pref).map_err(invalide)?;
        match (m.genre, d.suite_de) {
            (Genre::Alerte, Some(_)) => {
                return Err(invalide("ce modèle ne se rattache à aucune alerte"))
            }
            (Genre::Suite, None) => {
                return Err(invalide("ce message se rattache à une alerte en cours"))
            }
            _ => {}
        }
        if m.code == POINT_DE_SITUATION && phrase.is_none() {
            return Err(invalide(
                "un point de situation dit ce qui a changé : ajoutez une phrase",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let maintenant = Utc::now();
        let (cibles, exercice) = if let Some(origine) = d.suite_de {
            let o: Option<(bool, String)> = sqlx::query_as(
                "SELECT exercice, statut FROM ent_ntf_urgence
                  WHERE etablissement_id = $1 AND id = $2 AND suite_de IS NULL",
            )
            .bind(etab)
            .bind(origine)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            let Some((exercice, statut)) = o else {
                return Err(conflit("alerte introuvable"));
            };
            if statut != "en_cours" {
                return Err(conflit("cette alerte est déjà close"));
            }
            (
                audience_de_l_origine(&mut tx, etab, origine, maintenant).await?,
                exercice,
            )
        } else {
            let familles = if d.exercice {
                d.avec_familles
            } else {
                m.familles
            };
            (
                audience_neuve(&mut tx, etab, familles, maintenant).await?,
                d.exercice,
            )
        };
        let texte = texte_final(
            &texte_du_modele(&mut tx, etab, m).await?,
            phrase.as_deref(),
            exercice,
        );
        if texte.chars().count() > TEXTE_MAX {
            return Err(invalide("le message est trop long"));
        }
        let id = Uuid::new_v4();
        let expire_le = maintenant + Duration::seconds(VALIDITE_PREPARATION_SECONDES);
        sqlx::query(
            "INSERT INTO ent_ntf_urgence_preparation
                (id, etablissement_id, acteur, modele, exercice, avec_familles, phrase, perimetre_type, perimetre_ref,
                 suite_de, expire_le, texte)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12)",
        )
        .bind(id)
        .bind(etab)
        .bind(acteur)
        .bind(m.code)
        .bind(exercice)
        .bind(d.avec_familles)
        .bind(phrase.as_deref())
        .bind(ptype)
        .bind(pref)
        .bind(d.suite_de)
        .bind(expire_le)
        .bind(&texte)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(ApercuUrgence {
            preparation_id: id,
            modele: m.code.to_string(),
            texte,
            exercice,
            audience: audience_de(&cibles),
            remise_simulee: REMISE_SIMULEE,
            expire_le,
        })
    }

    // ───────────────────── Second geste : l'envoi ─────────────────────

    pub async fn ntf_urgence_declencher_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        preparation_id: Uuid,
    ) -> Result<UrgenceVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::NotificationsUrgenceDeclencher)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        // Usage unique, réservé à son auteur, valable quelques minutes : le deuxième geste ne se rejoue pas.
        // Le texte envoyé est celui de l'aperçu, même si le modèle a été modifié entre les deux gestes.
        let prep: Option<(String, bool, bool, Option<String>, String, Option<String>, Option<Uuid>, String)> =
            sqlx::query_as(
                "UPDATE ent_ntf_urgence_preparation SET utilisee_le = now()
                  WHERE etablissement_id = $1 AND id = $2 AND acteur = $3 AND utilisee_le IS NULL AND expire_le > now()
              RETURNING modele, exercice, avec_familles, phrase, perimetre_type, perimetre_ref, suite_de, texte",
            )
            .bind(etab)
            .bind(preparation_id)
            .bind(acteur)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        let Some((code, exercice, avec_familles, phrase, ptype, pref, suite_de, texte)) = prep
        else {
            return Err(conflit(
                "confirmation expirée, déjà utilisée ou introuvable : préparez à nouveau",
            ));
        };
        let Some(m) = modele(&code) else {
            return Err(invalide("modèle d'urgence inconnu"));
        };
        let maintenant = Utc::now();
        let cibles = match suite_de {
            Some(origine) => {
                let statut: Option<String> = sqlx::query_scalar(
                    "SELECT statut FROM ent_ntf_urgence WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
                )
                .bind(etab)
                .bind(origine)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
                if statut.as_deref() != Some("en_cours") {
                    return Err(conflit("cette alerte est déjà close"));
                }
                audience_de_l_origine(&mut tx, etab, origine, maintenant).await?
            }
            None => {
                let familles = if exercice { avec_familles } else { m.familles };
                audience_neuve(&mut tx, etab, familles, maintenant).await?
            }
        };
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_ntf_urgence
                (id, etablissement_id, modele, exercice, texte, phrase, perimetre_type, perimetre_ref, suite_de,
                 declenche_par, declenche_le)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)",
        )
        .bind(id)
        .bind(etab)
        .bind(m.code)
        .bind(exercice)
        .bind(&texte)
        .bind(phrase.as_deref())
        .bind(&ptype)
        .bind(pref.as_deref())
        .bind(suite_de)
        .bind(acteur)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for c in &cibles {
            let ecart = if c.vague == 2 {
                Duration::seconds(ECART_FAMILLES_SECONDES)
            } else {
                Duration::zero()
            };
            let statut = c.statut();
            let envoye = (statut == "simule").then_some(maintenant + ecart);
            sqlx::query(
                "INSERT INTO ent_ntf_urgence_cible
                    (id, etablissement_id, urgence_id, vague, role, compte_id, personne_id, eleve_id, statut,
                     exclusion_code, canaux, envoi_prevu_le, envoye_le)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13)
                 ON CONFLICT DO NOTHING",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(c.vague)
            .bind(c.role)
            .bind(c.compte_id)
            .bind(c.personne_id)
            .bind(c.eleve_id)
            .bind(statut)
            .bind(c.exclusion.as_deref())
            .bind(c.canaux.join(","))
            .bind(maintenant + ecart)
            .bind(envoye)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        // Fin d'alerte ou correction : l'alerte d'origine est close, jamais supprimée.
        if let Some(origine) = suite_de {
            let nouveau = match m.code {
                FIN_ALERTE => Some("levee"),
                ENVOYE_PAR_ERREUR => Some("annulee"),
                _ => None,
            };
            if let Some(statut) = nouveau {
                sqlx::query(
                    "UPDATE ent_ntf_urgence SET statut = $3, clos_par = $4, clos_le = now()
                      WHERE etablissement_id = $1 AND id = $2 AND statut = 'en_cours'",
                )
                .bind(etab)
                .bind(origine)
                .bind(statut)
                .bind(acteur)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
        }
        let vue = vue_urgence(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        vue.ok_or_else(|| conflit("alerte introuvable"))
    }

    /// Inscrit au journal comment l'auteur d'une alerte **déjà envoyée** s'est confirmé (`forte` ou `repli`).
    pub async fn ntf_urgence_journaliser(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        u: &UrgenceVue,
        saisie: Option<&str>,
    ) {
        let confirmation = self.confirmation_ou_repli(etab, acteur, saisie).await;
        let charge = serde_json::json!({
            "alerte_id": u.id,
            "modele": u.modele,
            "exercice": u.exercice,
            "confirmation": confirmation.as_str(),
        });
        self.audit_compte(
            etab,
            acteur,
            role,
            "urgence_declenchee",
            "Alerte d'urgence envoyée",
            charge,
        )
        .await;
    }

    /// Après l'envoi : l'auteur confirme que c'est bien lui (voir `confirmer_alerte_partie`). Une alerte inconnue ou
    /// d'un autre auteur répond « introuvable ».
    #[allow(clippy::too_many_arguments)]
    pub async fn ntf_urgence_confirmer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        urgence_id: Uuid,
        saisie: Option<&str>,
        maintenant: DateTime<Utc>,
    ) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let le: Option<DateTime<Utc>> = sqlx::query_scalar(
            "SELECT declenche_le FROM ent_ntf_urgence WHERE etablissement_id = $1 AND id = $2 AND declenche_par = $3",
        )
        .bind(etab)
        .bind(urgence_id)
        .bind(acteur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let Some(le) = le else {
            return Err(domain_eleve::DomainError::NotFound.into());
        };
        self.confirmer_alerte_partie(
            etab,
            acteur,
            role,
            urgence_id,
            le,
            saisie,
            maintenant,
            "urgence_confirmee",
            "Alerte d'urgence confirmée par son auteur",
        )
        .await
    }

    // ───────────────────── Suivi ─────────────────────

    /// Alertes en cours puis récentes de l'établissement (tableau de la direction).
    pub async fn ntf_urgence_liste_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<UrgenceVue>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::NotificationsUrgenceDeclencher)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_ntf_urgence
              WHERE etablissement_id = $1 AND suite_de IS NULL
              ORDER BY (statut = 'en_cours') DESC, declenche_le DESC LIMIT 30",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut v = Vec::new();
        for id in ids {
            if let Some(u) = vue_urgence(&mut tx, etab, id).await? {
                v.push(u);
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Tableau des accusés d'une alerte : personnels sans accusé après deux minutes, familles non jointes, exclus.
    pub async fn ntf_urgence_suivi_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<Option<SuiviUrgence>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::NotificationsUrgenceDeclencher)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let Some(urgence) = vue_urgence(&mut tx, etab, id).await? else {
            return Ok(None);
        };
        let taux = |role: &'static str| {
            sqlx::query_as::<_, (i64, i64)>(
                "SELECT count(*), count(accuse_le) FROM ent_ntf_urgence_cible
                  WHERE etablissement_id = $1 AND urgence_id = $2 AND role = $3 AND statut IN ('simule','envoye','a_envoyer')",
            )
            .bind(etab)
            .bind(id)
            .bind(role)
        };
        let (pt, pa) = taux("personnel").fetch_one(&mut *tx).await.map_err(db)?;
        let (ft, fa) = taux("famille").fetch_one(&mut *tx).await.map_err(db)?;
        let sans: Vec<(Uuid, Option<String>)> = sqlx::query_as(
            "SELECT c.compte_id, u.display_name
               FROM ent_ntf_urgence_cible c LEFT JOIN ent_user u ON u.id = c.compte_id
              WHERE c.etablissement_id = $1 AND c.urgence_id = $2 AND c.role = 'personnel' AND c.accuse_le IS NULL
                AND c.statut IN ('simule','envoye','a_envoyer') AND c.compte_id IS NOT NULL
                AND c.envoye_le <= now() - make_interval(secs => $3)
              ORDER BY u.display_name NULLS LAST, c.compte_id LIMIT 200",
        )
        .bind(etab)
        .bind(id)
        .bind(SANS_ACCUSE_APRES_SECONDES as f64)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let suite_ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_ntf_urgence WHERE etablissement_id = $1 AND suite_de = $2 ORDER BY declenche_le",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut suites = Vec::new();
        for s in suite_ids {
            if let Some(u) = vue_urgence(&mut tx, etab, s).await? {
                suites.push(u);
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(Some(SuiviUrgence {
            non_joignables: urgence.audience.non_joignables,
            exclus: urgence.audience.exclus,
            urgence,
            personnels: Taux {
                total: pt,
                accuses: pa,
            },
            familles: Taux {
                total: ft,
                accuses: fa,
            },
            sans_accuse: sans
                .into_iter()
                .map(|(compte_id, nom)| SansAccuse { compte_id, nom })
                .collect(),
            suites,
        }))
    }

    // ───────────────────── Côté destinataire ─────────────────────

    /// Alertes que la personne connectée a reçues (en cours, ou des dernières 24 heures).
    pub async fn ntf_urgence_mes_alertes(
        &self,
        etab: Uuid,
        compte: Uuid,
    ) -> Result<Vec<MonAlerte>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let lignes: Vec<(Uuid, String, bool, String, String, DateTime<Utc>, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT u.id, u.modele, u.exercice, u.texte, COALESCE(o.statut, u.statut), u.declenche_le, c.accuse_le
               FROM ent_ntf_urgence_cible c
               JOIN ent_ntf_urgence u ON u.etablissement_id = c.etablissement_id AND u.id = c.urgence_id
               LEFT JOIN ent_ntf_urgence o ON o.etablissement_id = u.etablissement_id AND o.id = u.suite_de
              WHERE c.etablissement_id = $1 AND c.compte_id = $2 AND c.statut IN ('simule','envoye','a_envoyer')
                AND c.envoi_prevu_le <= now() + interval '1 minute'
                AND (COALESCE(o.statut, u.statut) = 'en_cours' OR u.declenche_le > now() - interval '24 hours')
              ORDER BY u.declenche_le DESC LIMIT 20",
        )
        .bind(etab)
        .bind(compte)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(lignes
            .into_iter()
            .map(
                |(urgence_id, modele, exercice, texte, statut, declenche_le, accuse_le)| {
                    MonAlerte {
                        urgence_id,
                        modele,
                        exercice,
                        texte,
                        statut,
                        declenche_le,
                        accuse_le,
                    }
                },
            )
            .collect())
    }

    /// « J'ai pris connaissance » : `None` = alerte inconnue pour cette personne, `Some(true)` = enregistré, `Some(false)` = déjà fait.
    pub async fn ntf_urgence_accuser(
        &self,
        etab: Uuid,
        compte: Uuid,
        urgence_id: Uuid,
        canal: &str,
    ) -> Result<Option<bool>, EntDbError> {
        let canal = if ["inapp", "push", "sms", "email"].contains(&canal) {
            canal
        } else {
            "inapp"
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let fait = sqlx::query(
            "UPDATE ent_ntf_urgence_cible SET accuse_le = now(), accuse_canal = $4
              WHERE etablissement_id = $1 AND urgence_id = $2 AND compte_id = $3 AND accuse_le IS NULL
                AND statut IN ('simule','envoye','a_envoyer')",
        )
        .bind(etab)
        .bind(urgence_id)
        .bind(compte)
        .bind(canal)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        let existe: bool = if fait > 0 {
            true
        } else {
            sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_ntf_urgence_cible WHERE etablissement_id = $1 AND urgence_id = $2
                                   AND compte_id = $3 AND statut IN ('simule','envoye','a_envoyer'))",
            )
            .bind(etab)
            .bind(urgence_id)
            .bind(compte)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?
        };
        tx.commit().await.map_err(db)?;
        Ok(if fait > 0 {
            Some(true)
        } else if existe {
            Some(false)
        } else {
            None
        })
    }
}

/// Une suite n'a pas d'état propre : elle suit l'alerte d'origine (en cours, levée, annulée).
async fn vue_urgence(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<Option<UrgenceVue>, EntDbError> {
    let u: Option<(String, bool, String, String, Option<Uuid>, DateTime<Utc>, Option<DateTime<Utc>>)> = sqlx::query_as(
        "SELECT u.modele, u.exercice, u.texte, COALESCE(o.statut, u.statut), u.suite_de, u.declenche_le,
                COALESCE(o.clos_le, u.clos_le)
           FROM ent_ntf_urgence u
           LEFT JOIN ent_ntf_urgence o ON o.etablissement_id = u.etablissement_id AND o.id = u.suite_de
          WHERE u.etablissement_id = $1 AND u.id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let Some((modele, exercice, texte, statut, suite_de, declenche_le, clos_le)) = u else {
        return Ok(None);
    };
    let lignes: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT role, statut, count(*) FROM ent_ntf_urgence_cible
          WHERE etablissement_id = $1 AND urgence_id = $2 GROUP BY role, statut",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut a = AudienceVue::default();
    for (role, st, n) in lignes {
        match (st.as_str(), role.as_str()) {
            ("exclu", _) => a.exclus += n,
            ("non_joignable", _) => a.non_joignables += n,
            (_, "personnel") => a.personnels += n,
            _ => a.familles += n,
        }
    }
    Ok(Some(UrgenceVue {
        id,
        modele,
        exercice,
        texte,
        statut,
        suite_de,
        declenche_le,
        clos_le,
        audience: a,
        remise_simulee: REMISE_SIMULEE,
    }))
}
