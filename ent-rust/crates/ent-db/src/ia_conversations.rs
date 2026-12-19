//! Socle 30 (assistant IA), lot CH5a : conversations de l'assistant, préférences d'usage et formation (migrations 2606 et 2607).
//!
//! - **Propriétaire seul** (T22) : chaque lecture et chaque écriture filtre sur `user_id = acteur` ; la direction ne lit pas la conversation
//!   d'autrui, un identifiant d'autrui répond comme un identifiant inconnu (`NotFound`, sans rien révéler).
//! - **L'historique n'est jamais reçu du client** (R-CH11, T15) : la route ne reçoit que le nouveau message ; l'historique est relu en base.
//! - **Textes scellés** (titre, messages) par `champs_chiffres.rs`, échec fermé sans clé. Aucun texte dans le journal de l'IA (R-CH14).
//! - **Une conversation à contexte d'élève porte sur cet élève** (R-CH8) : l'élève doit être dans la portée de la personne (`ElevesLire`).
//! - **Effacement** à `effacer_apres` = création + conservation de l'établissement (0 à 30 jours) : une conversation échue n'est jamais
//!   rendue et est supprimée à l'accès suivant, y compris après une restauration (les échéances sont réappliquées, rien à neutraliser).
//! - **Formation** (art. 4 du règlement européen sur l'IA) : si l'établissement l'exige, une personne qui ne l'a pas suivie ne peut pas
//!   poser de question (refus neutre).
//! - Les réponses de ce lot sont **déterministes** (le copilote du personnel) : aucun modèle n'est appelé avant le lot CH8.

use crate::champs_chiffres::ChampsSensibles;
use crate::internat_nuit::{db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Utc};
use ent_auth::Action;
use ent_ia::Profil;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

const T_CONVERSATION: &str = "ent_ia_conversation";
const T_MESSAGE: &str = "ent_ia_message";

/// Longueur maximale d'une question (comme le copilote).
pub const QUESTION_MAX: usize = 300;
/// Nombre maximal de messages d'une conversation (la base le borne aussi).
pub const MESSAGES_MAX: i32 = 200;
/// Nombre maximal de conversations rendues dans la liste.
pub const LISTE_MAX: i64 = 50;

/// Réponse rendue aux profils qui n'ont pas encore de tâche ouverte dans ce lot.
const REPONSE_PROFIL_FERME: &str =
    "L'assistant ne répond pas encore à ce profil. Les écrans de l'ENT restent disponibles.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversationResume {
    pub id: Uuid,
    pub eleve_id: Option<Uuid>,
    pub titre: String,
    pub nb_messages: i32,
    pub mise_a_jour: DateTime<Utc>,
    pub effacer_apres: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageIa {
    pub rang: i32,
    /// `personne` ou `assistant`.
    pub auteur: String,
    pub texte: String,
    pub intention: Option<String>,
    pub avec_modele: bool,
    pub cree_le: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversationComplete {
    pub resume: ConversationResume,
    pub messages: Vec<MessageIa>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TonIa {
    Neutre,
    Chaleureux,
    Formel,
}

impl TonIa {
    pub const fn code(self) -> &'static str {
        match self {
            Self::Neutre => "neutre",
            Self::Chaleureux => "chaleureux",
            Self::Formel => "formel",
        }
    }
    pub fn depuis_code(c: &str) -> Option<Self> {
        Some(match c {
            "neutre" => Self::Neutre,
            "chaleureux" => Self::Chaleureux,
            "formel" => Self::Formel,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LongueurIa {
    Courte,
    Moyenne,
    Detaillee,
}

impl LongueurIa {
    pub const fn code(self) -> &'static str {
        match self {
            Self::Courte => "courte",
            Self::Moyenne => "moyenne",
            Self::Detaillee => "detaillee",
        }
    }
    pub fn depuis_code(c: &str) -> Option<Self> {
        Some(match c {
            "courte" => Self::Courte,
            "moyenne" => Self::Moyenne,
            "detaillee" => Self::Detaillee,
            _ => return None,
        })
    }
}

/// Préférences typées : jamais de mémoire de faits sur la personne (R-CH9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PreferencesIa {
    pub ton: TonIa,
    pub longueur: LongueurIa,
}

impl Default for PreferencesIa {
    fn default() -> Self {
        Self {
            ton: TonIa::Neutre,
            longueur: LongueurIa::Courte,
        }
    }
}

/// État de la formation d'une personne.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormationIa {
    /// L'établissement exige la formation avant tout usage.
    pub exigee: bool,
    pub suivie_le: Option<DateTime<Utc>>,
}

impl FormationIa {
    /// L'usage est-il permis ? (Pure : testable sans base.)
    pub fn usage_permis(&self) -> bool {
        !self.exigee || self.suivie_le.is_some()
    }
}

/// Titre d'une conversation : début de la première question, sans retour à la ligne, 60 caractères au plus.
pub fn titre_depuis(question: &str) -> String {
    let une_ligne: String = question.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut t: String = une_ligne.chars().take(60).collect();
    if une_ligne.chars().count() > 60 {
        t.push('…');
    }
    t
}

/// Valide et nettoie une question : non vide, `QUESTION_MAX` caractères au plus, sans caractère de contrôle.
pub fn question_valide(q: &str) -> Result<String, EntDbError> {
    let q = q.trim();
    if q.is_empty() {
        return Err(refus("question vide"));
    }
    if q.chars().count() > QUESTION_MAX {
        return Err(refus("question trop longue (300 caractères au plus)"));
    }
    if q.chars().any(|c| c.is_control() && c != '\n' && c != '\t') {
        return Err(refus("caractère interdit dans la question"));
    }
    Ok(q.to_owned())
}

fn introuvable() -> EntDbError {
    EntDbError::Domain(domain_eleve::DomainError::NotFound)
}

fn profil_de(role: &str) -> Profil {
    if matches!(role, "parent" | "eleve") {
        Profil::Responsable
    } else {
        Profil::Personnel
    }
}

/// Supprime les conversations échues de l'établissement (messages en cascade). Rend leur nombre.
async fn purger_echues_conn(conn: &mut PgConnection, etab: Uuid) -> Result<u64, EntDbError> {
    let r = sqlx::query(
        "DELETE FROM ent_ia_conversation WHERE etablissement_id = $1 AND effacer_apres <= now()",
    )
    .bind(etab)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(r.rows_affected())
}

async fn conservation_jours(conn: &mut PgConnection, etab: Uuid) -> Result<i16, EntDbError> {
    let j: Option<i16> = sqlx::query_scalar(
        "SELECT conservation_jours FROM ent_ia_reglage WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    Ok(j.unwrap_or(30))
}

async fn formation_de(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
) -> Result<FormationIa, EntDbError> {
    let exigee: Option<bool> = sqlx::query_scalar(
        "SELECT formation_obligatoire FROM ent_ia_reglage WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let suivie: Option<DateTime<Utc>> = sqlx::query_scalar(
        "SELECT suivie_le FROM ent_ia_formation WHERE etablissement_id = $1 AND user_id = $2",
    )
    .bind(etab)
    .bind(user)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    Ok(FormationIa {
        exigee: exigee.unwrap_or(true),
        suivie_le: suivie,
    })
}

impl PgEnt {
    /// L'assistant est-il utilisable par cette personne maintenant ? (Coupe-circuit, droit `ia.utiliser`, tâche ouverte à son profil.)
    /// Tout refus est le même `Forbidden` neutre.
    async fn ia_conversation_autorisee(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Profil, EntDbError> {
        let profil = profil_de(role);
        match self
            .ia_decider(etab, acteur, role, profil, "assistant.etat")
            .await?
        {
            Ok(_) => Ok(profil),
            Err(_) => Err(EntDbError::Forbidden),
        }
    }

    /// Ouvre une conversation (générale, ou sur un élève de la portée de la personne).
    pub async fn ia_conversation_creer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Option<Uuid>,
    ) -> Result<Uuid, EntDbError> {
        self.ia_conversation_autorisee(etab, acteur, role).await?;
        if let Some(e) = eleve_id {
            let portee = self
                .eleves_autorises(etab, acteur, role, Action::ElevesLire)
                .await?;
            if portee.is_some_and(|s| !s.contains(&e)) {
                // Même réponse qu'un élève inconnu : on ne révèle pas son existence.
                return Err(introuvable());
            }
        }
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        purger_echues_conn(&mut tx, etab).await?;
        let jours = conservation_jours(&mut tx, etab).await?;
        sqlx::query(
            "INSERT INTO ent_ia_conversation (id, etablissement_id, user_id, eleve_id, effacer_apres)
             VALUES ($1, $2, $3, $4, now() + make_interval(days => $5::int))",
        )
        .bind(id)
        .bind(etab)
        .bind(acteur)
        .bind(eleve_id)
        .bind(i32::from(jours))
        .execute(&mut *tx)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(ref d) if d.code().as_deref() == Some("23503") => {
                introuvable()
            }
            e => db(e),
        })?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Les conversations **de la personne**, les plus récentes d'abord.
    pub async fn ia_conversation_lister(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<ConversationResume>, EntDbError> {
        self.ia_conversation_autorisee(etab, acteur, role).await?;
        let champs = ChampsSensibles::depuis_env();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        purger_echues_conn(&mut tx, etab).await?;
        let lignes = sqlx::query(
            "SELECT id, eleve_id, titre_scelle, nb_messages, updated_at, effacer_apres
               FROM ent_ia_conversation
              WHERE etablissement_id = $1 AND user_id = $2 AND effacer_apres > now()
              ORDER BY updated_at DESC, id LIMIT $3",
        )
        .bind(etab)
        .bind(acteur)
        .bind(LISTE_MAX)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        lignes.iter().map(|r| resume_depuis(r, &champs)).collect()
    }

    /// Une conversation de la personne, **relue en base** avec ses messages. Celle d'autrui ou échue : `NotFound`.
    pub async fn ia_conversation_lire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<ConversationComplete, EntDbError> {
        self.ia_conversation_autorisee(etab, acteur, role).await?;
        let champs = ChampsSensibles::depuis_env();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        purger_echues_conn(&mut tx, etab).await?;
        let r = sqlx::query(
            "SELECT id, eleve_id, titre_scelle, nb_messages, updated_at, effacer_apres
               FROM ent_ia_conversation
              WHERE etablissement_id = $1 AND id = $2 AND user_id = $3 AND effacer_apres > now()",
        )
        .bind(etab)
        .bind(id)
        .bind(acteur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(introuvable())?;
        let resume = resume_depuis(&r, &champs)?;
        let lignes = sqlx::query(
            "SELECT id, rang, auteur, texte_scelle, intention_code, avec_modele, created_at
               FROM ent_ia_message WHERE etablissement_id = $1 AND conversation_id = $2 ORDER BY rang",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut messages = Vec::with_capacity(lignes.len());
        for l in &lignes {
            let mid: Uuid = l.get("id");
            let stocke: String = l.get("texte_scelle");
            messages.push(MessageIa {
                rang: l.get("rang"),
                auteur: l.get("auteur"),
                texte: champs.ouvrir(T_MESSAGE, "texte_scelle", mid, &stocke)?,
                intention: l.get("intention_code"),
                avec_modele: l.get("avec_modele"),
                cree_le: l.get("created_at"),
            });
        }
        Ok(ConversationComplete { resume, messages })
    }

    /// Pose une question dans une conversation de la personne : le message est enregistré, la réponse déterministe est calculée **avec les
    /// droits de la personne à cet instant**, puis enregistrée. Rend la conversation relue.
    pub async fn ia_conversation_poser(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        question: &str,
    ) -> Result<ConversationComplete, EntDbError> {
        let question = question_valide(question)?;
        self.ia_conversation_autorisee(etab, acteur, role).await?;
        let formation = {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let f = formation_de(&mut tx, etab, acteur).await?;
            tx.commit().await.map_err(db)?;
            f
        };
        if !formation.usage_permis() {
            return Err(EntDbError::Forbidden);
        }
        // Vérifie le propriétaire et l'état (échue : NotFound) avant tout calcul.
        let avant = self.ia_conversation_lire(etab, acteur, role, id).await?;
        if avant.resume.nb_messages + 2 > MESSAGES_MAX {
            return Err(refus("conversation pleine : ouvrez-en une nouvelle"));
        }
        // La réponse vient du copilote déterministe : droits du moteur D-017, journal sans contenu, plafonds de lignes.
        let (texte, intention) = if profil_de(role) == Profil::Personnel {
            let r = self
                .copilote_repondre(etab, acteur, role, &question)
                .await?;
            (r.reponse, Some(r.intention))
        } else {
            (REPONSE_PROFIL_FERME.to_owned(), None)
        };
        let champs = ChampsSensibles::depuis_env();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Verrou de la ligne : deux questions simultanées ne prennent pas le même rang.
        let (nb, titre): (i32, String) = sqlx::query_as(
            "SELECT nb_messages, titre_scelle FROM ent_ia_conversation
              WHERE etablissement_id = $1 AND id = $2 AND user_id = $3 AND effacer_apres > now() FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .bind(acteur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(introuvable())?;
        if nb + 2 > MESSAGES_MAX {
            return Err(refus("conversation pleine : ouvrez-en une nouvelle"));
        }
        for (i, (auteur, contenu, code)) in [
            ("personne", question.as_str(), None),
            ("assistant", texte.as_str(), intention.as_deref()),
        ]
        .into_iter()
        .enumerate()
        {
            let mid = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_ia_message (id, etablissement_id, conversation_id, rang, auteur, texte_scelle, intention_code, avec_modele)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, false)",
            )
            .bind(mid)
            .bind(etab)
            .bind(id)
            .bind(nb + 1 + i as i32)
            .bind(auteur)
            .bind(champs.sceller(T_MESSAGE, "texte_scelle", mid, contenu)?)
            .bind(code)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        let nouveau_titre = if titre.is_empty() {
            champs.sceller(T_CONVERSATION, "titre_scelle", id, &titre_depuis(&question))?
        } else {
            titre
        };
        sqlx::query(
            "UPDATE ent_ia_conversation SET nb_messages = $3, titre_scelle = $4, updated_at = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(nb + 2)
        .bind(nouveau_titre)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.ia_conversation_lire(etab, acteur, role, id).await
    }

    /// Efface une conversation de la personne (messages en cascade). Celle d'autrui : `NotFound`.
    pub async fn ia_conversation_effacer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.ia_conversation_autorisee(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query(
            "DELETE FROM ent_ia_conversation WHERE etablissement_id = $1 AND id = $2 AND user_id = $3",
        )
        .bind(etab)
        .bind(id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        Ok(())
    }

    /// Efface toutes les conversations échues de l'établissement (appelée aussi à chaque accès). Rend leur nombre.
    pub async fn ia_conversation_purger_echues(&self, etab: Uuid) -> Result<u64, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = purger_echues_conn(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    pub async fn ia_preferences_lire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<PreferencesIa, EntDbError> {
        self.ia_conversation_autorisee(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(String, String)> = sqlx::query_as(
            "SELECT ton, longueur FROM ent_ia_preference WHERE etablissement_id = $1 AND user_id = $2",
        )
        .bind(etab)
        .bind(acteur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.and_then(|(t, l)| {
            Some(PreferencesIa {
                ton: TonIa::depuis_code(&t)?,
                longueur: LongueurIa::depuis_code(&l)?,
            })
        })
        .unwrap_or_default())
    }

    pub async fn ia_preferences_ecrire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        p: PreferencesIa,
    ) -> Result<PreferencesIa, EntDbError> {
        self.ia_conversation_autorisee(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_ia_preference (etablissement_id, user_id, ton, longueur) VALUES ($1, $2, $3, $4)
             ON CONFLICT (etablissement_id, user_id) DO UPDATE SET ton = EXCLUDED.ton, longueur = EXCLUDED.longueur, updated_at = now()",
        )
        .bind(etab)
        .bind(acteur)
        .bind(p.ton.code())
        .bind(p.longueur.code())
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(p)
    }

    /// État de la formation de la personne (lisible même si la formation n'est pas encore suivie : c'est ce qui la débloque).
    pub async fn ia_formation_lire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<FormationIa, EntDbError> {
        self.ia_conversation_autorisee(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let f = formation_de(&mut tx, etab, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(f)
    }

    /// La personne atteste avoir suivi la formation. Idempotent : la première date est gardée.
    pub async fn ia_formation_suivie(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<FormationIa, EntDbError> {
        self.ia_conversation_autorisee(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_ia_formation (etablissement_id, user_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
        )
        .bind(etab)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let f = formation_de(&mut tx, etab, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(f)
    }
}

fn resume_depuis(
    r: &sqlx::postgres::PgRow,
    champs: &ChampsSensibles,
) -> Result<ConversationResume, EntDbError> {
    let id: Uuid = r.get("id");
    let titre: String = r.get("titre_scelle");
    Ok(ConversationResume {
        id,
        eleve_id: r.get("eleve_id"),
        titre: champs.ouvrir(T_CONVERSATION, "titre_scelle", id, &titre)?,
        nb_messages: r.get("nb_messages"),
        mise_a_jour: r.get("updated_at"),
        effacer_apres: r.get("effacer_apres"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titre_une_ligne_et_borne() {
        assert_eq!(
            titre_depuis("  combien\nd'élèves   en 4B ? "),
            "combien d'élèves en 4B ?"
        );
        let long = "a".repeat(100);
        let t = titre_depuis(&long);
        assert_eq!(t.chars().count(), 61);
        assert!(t.ends_with('…'));
    }

    #[test]
    fn question_bornee_et_sans_controle() {
        assert!(question_valide("   ").is_err());
        assert!(question_valide(&"x".repeat(301)).is_err());
        assert!(question_valide(&"x".repeat(300)).is_ok());
        assert!(question_valide("bonjour\u{0007}").is_err());
        assert_eq!(question_valide("  oui  ").unwrap(), "oui");
    }

    #[test]
    fn formation_exigee_bloque_tant_que_non_suivie() {
        let f = FormationIa {
            exigee: true,
            suivie_le: None,
        };
        assert!(!f.usage_permis());
        let f = FormationIa {
            exigee: true,
            suivie_le: Some(Utc::now()),
        };
        assert!(f.usage_permis());
        let f = FormationIa {
            exigee: false,
            suivie_le: None,
        };
        assert!(f.usage_permis());
    }

    #[test]
    fn codes_de_preferences_fermes() {
        for t in [TonIa::Neutre, TonIa::Chaleureux, TonIa::Formel] {
            assert_eq!(TonIa::depuis_code(t.code()), Some(t));
        }
        for l in [
            LongueurIa::Courte,
            LongueurIa::Moyenne,
            LongueurIa::Detaillee,
        ] {
            assert_eq!(LongueurIa::depuis_code(l.code()), Some(l));
        }
        assert_eq!(TonIa::depuis_code("sarcastique"), None);
        assert_eq!(LongueurIa::depuis_code(""), None);
    }

    #[test]
    fn profil_famille_pour_parent_et_eleve() {
        assert_eq!(profil_de("parent"), Profil::Responsable);
        assert_eq!(profil_de("eleve"), Profil::Responsable);
        assert_eq!(profil_de("enseignant"), Profil::Personnel);
    }
}
