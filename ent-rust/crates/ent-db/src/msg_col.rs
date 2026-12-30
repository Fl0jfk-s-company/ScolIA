//! Messagerie entre membres du personnel : conversations à deux et salons (`docs/socles/16_MESSAGERIE.md` MSG-134 ;
//! R-M46). Tables `ent_col_*`, **séparées** des fils avec les familles : un compte parent ou élève n'y a aucun chemin.
//!
//! * **Lire** : `ent_col_visibles` (membre présent, salon ouvert à tous, salon de son rôle). La direction n'ouvre pas une
//!   conversation privée dont elle n'est pas membre. Hors de cette vue : « introuvable », sans indice.
//! * **Avis** : conversation privée, tous les membres ; salon ouvert, ceux qui l'ont choisi (`avis = 'tout'`). Texte
//!   neutre (ni auteur, ni nom de salon, ni contenu), notification puis e-mail de secours réglable ; les deux sont
//!   annulés à l'envoi si la conversation a été lue entre-temps.
//! * **Pièces** : même discipline que les familles (quarantaine, antivirus, fichier servi normalisé).

use std::sync::Arc;

use chrono::{DateTime, Duration, Utc};
use domain_eleve::DomainError;
use ent_auth::Role;
use ent_object::upload::{
    AnalyseurAntivirus, ContexteAnalyse, TypeFichier, UsageFichier, VerdictAnalyse,
};
use ent_object::ObjectStore;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::objets::{enregistrer_objet, marquer_objet_supprime};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

/// Longueur maximale d'un message.
pub const COL_CORPS_MAX: usize = 8000;
/// Pièces jointes au plus par message.
pub const COL_PIECES_MAX: i64 = 5;
/// Membres ajoutés au plus par appel.
pub const COL_AJOUT_MAX: usize = 500;
/// Un message retiré garde son texte et ses pièces ce nombre de jours, puis ils sont effacés.
pub const COL_RETRAIT_EFFACE_JOURS: i32 = 7;
/// Messages au plus par personne et par heure (plafond large, contre l'emballement).
pub const COL_MESSAGES_PAR_HEURE: i64 = 300;
/// Messages traités au plus par passage de la purge, et passages au plus par tâche et par établissement.
const COL_PURGE_LOT: usize = 500;
const COL_PURGE_PASSAGES: usize = 40;
/// Nature des avis (neutre sur tous les canaux externes : `canal_externe_neutre`).
pub const KIND_AVIS_COLLEGUE: &str = "messagerie_collegue";
pub const TITRE_AVIS: &str = "Nouveau message";
pub const CORPS_AVIS: &str = "Un collègue vous a écrit dans la messagerie ScolIA.";

const ESPACE_ORIGINAL: &str = "messages-collegues";
const ESPACE_SERVI: &str = "messages-collegues-servis";

/// Abonnement navigateur acceptable (adresse d'un service connu, clés bien formées).
pub fn abonnement_web_admis(adresse: &str, p256dh: &str, auth: &str) -> bool {
    ent_push::web::adresse_admise(adresse) && ent_push::web::cles_admises(p256dh, auth)
}

/// Clés de chiffrement d'un appareil « navigateur » ; `None` pour un téléphone ou un abonnement sans clés.
pub(crate) async fn cles_web_de(
    pool: &sqlx::PgPool,
    etab: Uuid,
    device: Uuid,
) -> Result<Option<ent_push::WebKeys>, sqlx::Error> {
    let mut tx = TenantTx::begin(pool, etab).await?;
    let l: Option<(Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT web_p256dh, web_auth FROM ent_push_device WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(device)
    .fetch_optional(&mut *tx)
    .await?;
    Ok(match l {
        Some((Some(p256dh), Some(auth))) => Some(ent_push::WebKeys { p256dh, auth }),
        _ => None,
    })
}

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Sqlx(e)
}
fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}
fn invalide(m: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Invalide, m)
}
fn interdit(m: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Interdit, m)
}

#[derive(Debug, Clone, Serialize, FromRow, PartialEq, Eq)]
pub struct Collegue {
    pub user_id: Uuid,
    pub nom: String,
    pub role: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReglageColleguesSaisie {
    pub salons_libres: bool,
    pub email_secours: bool,
    pub email_delai_minutes: i32,
    /// Messages et salons fermés effacés après ce nombre de mois.
    #[serde(default = "conservation_par_defaut")]
    pub conservation_mois: i32,
}

fn conservation_par_defaut() -> i32 {
    12
}

impl Default for ReglageColleguesSaisie {
    fn default() -> Self {
        Self {
            salons_libres: true,
            email_secours: true,
            email_delai_minutes: 15,
            conservation_mois: conservation_par_defaut(),
        }
    }
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct Conversation {
    pub id: Uuid,
    /// `direct` ou `salon`.
    pub nature: String,
    /// Nom du salon, ou nom de l'interlocuteur d'une conversation à deux.
    pub nom: String,
    pub description: String,
    /// `tous`, `prive` ou `role`.
    pub visibilite: String,
    pub role_reserve: Option<String>,
    pub general: bool,
    pub dernier_message_le: DateTime<Utc>,
    pub dernier_extrait: Option<String>,
    pub non_lus: i64,
    pub avis: String,
    pub membre: bool,
    pub gerant: bool,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct MembreConversation {
    pub user_id: Uuid,
    pub nom: String,
    pub role: String,
    pub gerant: bool,
    /// Dernier message lu par ce membre (accusé entre collègues).
    pub lu_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DetailConversation {
    pub conversation: Conversation,
    pub membres: Vec<MembreConversation>,
    pub peut_gerer: bool,
}

#[derive(Debug, Clone, Serialize, FromRow, PartialEq, Eq)]
pub struct PieceCollegue {
    pub id: Uuid,
    pub message_id: Uuid,
    pub nom: String,
    pub mime: String,
    pub taille: i32,
    pub etat: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct MessageCollegue {
    pub id: Uuid,
    pub auteur_user_id: Uuid,
    pub auteur_nom: String,
    /// Vide quand le message est retiré.
    pub corps: String,
    pub reponse_a: Option<Uuid>,
    pub cree_le: DateTime<Utc>,
    pub modifie_le: Option<DateTime<Utc>>,
    pub retire: bool,
    pub de_moi: bool,
    pub pieces: Vec<PieceCollegue>,
}

#[derive(FromRow)]
struct LigneMessage {
    id: Uuid,
    auteur_user_id: Uuid,
    auteur_nom: String,
    corps: String,
    reponse_a: Option<Uuid>,
    cree_le: DateTime<Utc>,
    modifie_le: Option<DateTime<Utc>>,
    retire_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouveauSalon {
    pub nom: String,
    #[serde(default)]
    pub description: String,
    /// `tous`, `prive` ou `role`.
    pub visibilite: String,
    #[serde(default)]
    pub role_reserve: Option<String>,
    #[serde(default)]
    pub membres: Vec<Uuid>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouveauMessageCollegue {
    /// Identifiant choisi par le client : un nouvel essai ne double pas le message.
    #[serde(default)]
    pub id: Option<Uuid>,
    pub corps: String,
    #[serde(default)]
    pub reponse_a: Option<Uuid>,
    /// Des pièces suivent : le texte peut alors être vide.
    #[serde(default)]
    pub avec_pieces: bool,
}

#[derive(Debug, Clone)]
pub struct FichierCollegue {
    pub nom: String,
    pub mime: String,
    pub contenu: Vec<u8>,
}

/// L'auteur de la requête : toujours un membre du personnel (les routes ne transmettent que la session).
#[derive(Debug, Clone, Copy)]
pub struct Collaborateur<'a> {
    pub etablissement_id: Uuid,
    pub user_id: Uuid,
    pub role: &'a str,
}

impl Collaborateur<'_> {
    fn exiger_personnel(&self) -> Result<Role, EntDbError> {
        match Role::parse(self.role) {
            Some(r) if r.is_staff() => Ok(r),
            _ => Err(interdit(
                "la messagerie entre collègues est réservée au personnel",
            )),
        }
    }
    fn est_direction(&self) -> bool {
        matches!(Role::parse(self.role), Some(Role::Direction | Role::Admin))
    }
}

const SELECT_CONV: &str = "
    SELECT c.id, c.nature,
           CASE WHEN c.nature = 'direct' THEN COALESCE((
                    SELECT u.display_name FROM ent_col_membre o JOIN ent_user u ON u.id = o.user_id
                     WHERE o.conv_id = c.id AND o.user_id <> $2 LIMIT 1), 'Collègue')
                ELSE c.nom END AS nom,
           c.description, c.visibilite, c.role_reserve, c.general, c.dernier_message_le,
           (SELECT left(CASE WHEN x.retire_le IS NOT NULL THEN 'Message retiré'
                             WHEN x.corps = '' THEN 'Pièce jointe' ELSE x.corps END, 120)
              FROM ent_col_msg x WHERE x.etablissement_id = $1 AND x.conv_id = c.id
             ORDER BY x.cree_le DESC, x.id DESC LIMIT 1) AS dernier_extrait,
           CASE WHEN m.user_id IS NULL THEN 0 ELSE (
                SELECT count(*) FROM ent_col_msg x
                 WHERE x.etablissement_id = $1 AND x.conv_id = c.id AND x.cree_le > m.lu_le
                   AND x.auteur_user_id <> $2 AND x.retire_le IS NULL) END AS non_lus,
           COALESCE(m.avis, CASE WHEN c.visibilite = 'prive' THEN 'tout' ELSE 'rien' END) AS avis,
           (m.user_id IS NOT NULL) AS membre,
           -- Salon dont plus aucun responsable n'a d'accès (départ de l'établissement) : ses membres reprennent la main.
           COALESCE(m.gerant OR (c.nature = 'salon' AND c.visibilite = 'prive' AND NOT EXISTS (
                SELECT 1 FROM ent_col_membre g
                  JOIN ent_membership gm ON gm.user_id = g.user_id AND gm.etablissement_id = g.etablissement_id
                 WHERE g.etablissement_id = $1 AND g.conv_id = c.id AND g.gerant AND g.parti_le IS NULL
                   AND gm.role NOT IN ('parent', 'eleve') AND ent_acces_ouvert(g.user_id, $1))), false) AS gerant
      FROM ent_col_conv c
      LEFT JOIN ent_col_membre m ON m.conv_id = c.id AND m.user_id = $2 AND m.parti_le IS NULL
     WHERE c.etablissement_id = $1
       AND c.id IN (SELECT conv_id FROM ent_col_visibles($1, $2, $3))";

impl PgEnt {
    async fn col_tx(&self, etab: Uuid) -> Result<TenantTx<'_>, EntDbError> {
        TenantTx::begin(self.pool(), etab).await.map_err(db)
    }

    /// Comptes du personnel de l'établissement dont l'accès est ouvert (hors soi).
    pub async fn col_annuaire_for_actor(
        &self,
        a: Collaborateur<'_>,
        recherche: Option<&str>,
    ) -> Result<Vec<Collegue>, EntDbError> {
        a.exiger_personnel()?;
        let motif = recherche.map(str::trim).filter(|s| !s.is_empty()).map(|s| {
            format!(
                "%{}%",
                s.chars()
                    .take(60)
                    .collect::<String>()
                    .replace('\\', "\\\\")
                    .replace('%', "\\%")
                    .replace('_', "\\_")
            )
        });
        let mut tx = self.col_tx(a.etablissement_id).await?;
        let l = sqlx::query_as::<_, Collegue>(
            "SELECT u.id AS user_id, u.display_name AS nom, m.role
               FROM ent_membership m JOIN ent_user u ON u.id = m.user_id
              WHERE m.etablissement_id = $1 AND m.role NOT IN ('parent', 'eleve') AND u.id <> $2
                AND ent_acces_ouvert(u.id, $1)
                AND ($3::text IS NULL OR u.display_name ILIKE $3)
              ORDER BY lower(u.display_name), u.id LIMIT 500",
        )
        .bind(a.etablissement_id)
        .bind(a.user_id)
        .bind(motif)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l)
    }

    async fn col_reglage_conn(
        &self,
        c: &mut PgConnection,
        etab: Uuid,
    ) -> Result<ReglageColleguesSaisie, EntDbError> {
        let l: Option<(bool, bool, i32, i32)> = sqlx::query_as(
            "SELECT salons_libres, email_secours, email_delai_minutes, conservation_mois FROM ent_col_reglage WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?;
        Ok(l.map(
            |(salons_libres, email_secours, email_delai_minutes, conservation_mois)| {
                ReglageColleguesSaisie {
                    salons_libres,
                    email_secours,
                    email_delai_minutes,
                    conservation_mois,
                }
            },
        )
        .unwrap_or_default())
    }

    /// E-mail de secours d'un message non lu (réglage de toute la messagerie) : `Some(délai en minutes)` s'il est actif.
    pub(crate) async fn msg_delai_courriel(&self, etab: Uuid) -> Result<Option<i64>, EntDbError> {
        let mut tx = self.col_tx(etab).await?;
        let r = self.col_reglage_conn(&mut tx, etab).await?;
        Ok(r.email_secours.then_some(i64::from(r.email_delai_minutes)))
    }

    /// Réglages (lisibles de tout le personnel : l'écran sait ainsi s'il propose « Nouveau salon »).
    pub async fn col_reglage_for_actor(
        &self,
        a: Collaborateur<'_>,
    ) -> Result<ReglageColleguesSaisie, EntDbError> {
        a.exiger_personnel()?;
        let mut tx = self.col_tx(a.etablissement_id).await?;
        self.col_reglage_conn(&mut tx, a.etablissement_id).await
    }

    pub async fn col_definir_reglage_for_actor(
        &self,
        a: Collaborateur<'_>,
        r: ReglageColleguesSaisie,
    ) -> Result<ReglageColleguesSaisie, EntDbError> {
        a.exiger_personnel()?;
        if !a.est_direction() {
            return Err(interdit("réglage réservé à la direction"));
        }
        if !(0..=1440).contains(&r.email_delai_minutes) {
            return Err(invalide("délai de l'e-mail : de 0 à 1440 minutes"));
        }
        if !(1..=120).contains(&r.conservation_mois) {
            return Err(invalide("conservation : de 1 à 120 mois"));
        }
        let mut tx = self.col_tx(a.etablissement_id).await?;
        sqlx::query(
            "INSERT INTO ent_col_reglage (etablissement_id, salons_libres, email_secours, email_delai_minutes, modifie_par, conservation_mois)
             VALUES ($1,$2,$3,$4,$5,$6)
             ON CONFLICT (etablissement_id) DO UPDATE SET salons_libres = $2, email_secours = $3,
                 email_delai_minutes = $4, modifie_par = $5, conservation_mois = $6, modifie_le = now()",
        )
        .bind(a.etablissement_id)
        .bind(r.salons_libres)
        .bind(r.email_secours)
        .bind(r.email_delai_minutes)
        .bind(a.user_id)
        .bind(r.conservation_mois)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        // Le réglage de l'e-mail de secours vaut aussi pour les familles : trace de qui l'a changé.
        tracing::info!(
            etablissement = %a.etablissement_id, acteur = %a.user_id,
            email_secours = r.email_secours, delai_minutes = r.email_delai_minutes,
            conservation_mois = r.conservation_mois, "réglage de la messagerie modifié"
        );
        Ok(r)
    }

    /// Le salon « Général » existe d'office : créé à la première consultation.
    async fn col_assurer_general(&self, etab: Uuid) -> Result<(), EntDbError> {
        let mut tx = self.col_tx(etab).await?;
        let (existe,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_col_conv WHERE etablissement_id = $1 AND general)",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if existe {
            return Ok(());
        }
        sqlx::query(
            "INSERT INTO ent_col_conv (id, etablissement_id, nature, nom, description, visibilite, general)
             VALUES ($1,$2,'salon','Général','Tout le personnel de l''établissement','tous',true)
             ON CONFLICT DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Mes conversations et les salons que je peux lire, les plus récentes d'abord. Une conversation à deux sans
    /// aucun message n'apparaît qu'à la personne qui l'a ouverte.
    pub async fn col_conversations_for_actor(
        &self,
        a: Collaborateur<'_>,
    ) -> Result<Vec<Conversation>, EntDbError> {
        a.exiger_personnel()?;
        self.col_assurer_general(a.etablissement_id).await?;
        let mut tx = self.col_tx(a.etablissement_id).await?;
        let l = sqlx::query_as::<_, Conversation>(&format!(
            "{SELECT_CONV}
               AND (c.nature <> 'direct' OR c.cree_par = $2
                    OR EXISTS (SELECT 1 FROM ent_col_msg x WHERE x.etablissement_id = $1 AND x.conv_id = c.id))
             ORDER BY c.dernier_message_le DESC, c.id LIMIT 500"
        ))
        .bind(a.etablissement_id)
        .bind(a.user_id)
        .bind(a.role)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l)
    }

    async fn col_conv_conn(
        &self,
        c: &mut PgConnection,
        a: Collaborateur<'_>,
        conv: Uuid,
    ) -> Result<Conversation, EntDbError> {
        a.exiger_personnel()?;
        sqlx::query_as::<_, Conversation>(&format!("{SELECT_CONV} AND c.id = $4"))
            .bind(a.etablissement_id)
            .bind(a.user_id)
            .bind(a.role)
            .bind(conv)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)
    }

    fn col_peut_gerer(a: Collaborateur<'_>, c: &Conversation) -> bool {
        c.nature == "salon" && (c.gerant || (c.visibilite != "prive" && a.est_direction()))
    }

    pub async fn col_detail_for_actor(
        &self,
        a: Collaborateur<'_>,
        conv: Uuid,
    ) -> Result<DetailConversation, EntDbError> {
        let mut tx = self.col_tx(a.etablissement_id).await?;
        let conversation = self.col_conv_conn(&mut tx, a, conv).await?;
        let membres = sqlx::query_as::<_, MembreConversation>(
            "SELECT m.user_id, u.display_name AS nom, ms.role, m.gerant, m.lu_le
               FROM ent_col_membre m
               JOIN ent_user u ON u.id = m.user_id
               JOIN ent_membership ms ON ms.user_id = m.user_id AND ms.etablissement_id = m.etablissement_id
              WHERE m.etablissement_id = $1 AND m.conv_id = $2 AND m.parti_le IS NULL
                AND ms.role NOT IN ('parent', 'eleve')
              ORDER BY lower(u.display_name), m.user_id",
        )
        .bind(a.etablissement_id)
        .bind(conv)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let peut_gerer = Self::col_peut_gerer(a, &conversation);
        Ok(DetailConversation {
            conversation,
            membres,
            peut_gerer,
        })
    }

    /// Les comptes proposés sont-ils tous du personnel, avec un accès ouvert ?
    async fn col_exiger_collegues(
        &self,
        c: &mut PgConnection,
        etab: Uuid,
        users: &[Uuid],
    ) -> Result<(), EntDbError> {
        let (n,): (i64,) = sqlx::query_as(
            "SELECT count(DISTINCT m.user_id) FROM ent_membership m
              WHERE m.etablissement_id = $1 AND m.user_id = ANY($2) AND m.role NOT IN ('parent', 'eleve')
                AND ent_acces_ouvert(m.user_id, $1)",
        )
        .bind(etab)
        .bind(users)
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
        if n != users.len() as i64 {
            return Err(invalide("destinataire inconnu ou hors du personnel"));
        }
        Ok(())
    }

    async fn col_poser_membre(
        c: &mut PgConnection,
        etab: Uuid,
        conv: Uuid,
        user: Uuid,
        gerant: bool,
        avis: &str,
    ) -> Result<(), EntDbError> {
        // Une personne ajoutée ou revenue ne reçoit pas tout l'historique comme « non lu ».
        sqlx::query(
            "INSERT INTO ent_col_membre (etablissement_id, conv_id, user_id, gerant, avis, lu_le)
             VALUES ($1,$2,$3,$4,$5, now())
             ON CONFLICT (conv_id, user_id) DO UPDATE SET
                 gerant = ent_col_membre.gerant OR EXCLUDED.gerant,
                 avis = CASE WHEN ent_col_membre.parti_le IS NULL THEN ent_col_membre.avis ELSE EXCLUDED.avis END,
                 lu_le = CASE WHEN ent_col_membre.parti_le IS NULL THEN ent_col_membre.lu_le ELSE now() END,
                 parti_le = NULL",
        )
        .bind(etab)
        .bind(conv)
        .bind(user)
        .bind(gerant)
        .bind(avis)
        .execute(&mut *c)
        .await
        .map_err(db)?;
        Ok(())
    }

    /// Conversation à deux avec `autre` : retrouvée ou créée (une seule par paire).
    pub async fn col_ouvrir_directe_for_actor(
        &self,
        a: Collaborateur<'_>,
        autre: Uuid,
    ) -> Result<Conversation, EntDbError> {
        a.exiger_personnel()?;
        if autre == a.user_id {
            return Err(invalide("on ne s'écrit pas à soi-même"));
        }
        let mut paire = [a.user_id, autre];
        paire.sort();
        let paire = format!("{}:{}", paire[0], paire[1]);
        let mut tx = self.col_tx(a.etablissement_id).await?;
        self.col_exiger_collegues(&mut tx, a.etablissement_id, &[autre])
            .await?;
        sqlx::query(
            "INSERT INTO ent_col_conv (id, etablissement_id, nature, visibilite, paire, cree_par)
             VALUES ($1,$2,'direct','prive',$3,$4) ON CONFLICT DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(&paire)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let (id,): (Uuid,) = sqlx::query_as(
            "SELECT id FROM ent_col_conv WHERE etablissement_id = $1 AND paire = $2",
        )
        .bind(a.etablissement_id)
        .bind(&paire)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        Self::col_poser_membre(&mut tx, a.etablissement_id, id, a.user_id, false, "tout").await?;
        Self::col_poser_membre(&mut tx, a.etablissement_id, id, autre, false, "tout").await?;
        let conv = self.col_conv_conn(&mut tx, a, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(conv)
    }

    pub async fn col_creer_salon_for_actor(
        &self,
        a: Collaborateur<'_>,
        s: NouveauSalon,
    ) -> Result<Conversation, EntDbError> {
        a.exiger_personnel()?;
        let nom = s.nom.trim().to_string();
        let description = s.description.trim().to_string();
        if nom.is_empty() || nom.chars().count() > 80 {
            return Err(invalide("nom du salon : de 1 à 80 caractères"));
        }
        if description.chars().count() > 500 {
            return Err(invalide("description : 500 caractères au plus"));
        }
        let role_reserve = match s.visibilite.as_str() {
            "tous" | "prive" => None,
            "role" => {
                let r = s
                    .role_reserve
                    .as_deref()
                    .and_then(Role::parse)
                    .filter(|r| r.is_staff());
                let r = r.ok_or_else(|| invalide("choisissez un rôle du personnel"))?;
                // Un salon de rôle qu'on ne pourrait pas lire soi-même ne se crée que par la direction.
                if r.as_str() != a.role && !a.est_direction() {
                    return Err(interdit(
                        "vous ne pouvez réserver un salon qu'à votre propre rôle",
                    ));
                }
                Some(r.as_str().to_string())
            }
            _ => return Err(invalide("visibilité inconnue")),
        };
        let mut membres = s.membres.clone();
        membres.sort();
        membres.dedup();
        membres.retain(|u| *u != a.user_id);
        if membres.len() > COL_AJOUT_MAX {
            return Err(invalide("trop de membres d'un coup"));
        }
        let mut tx = self.col_tx(a.etablissement_id).await?;
        if !self
            .col_reglage_conn(&mut tx, a.etablissement_id)
            .await?
            .salons_libres
            && !a.est_direction()
        {
            return Err(interdit(
                "la direction crée les salons de cet établissement",
            ));
        }
        self.col_exiger_collegues(&mut tx, a.etablissement_id, &membres)
            .await?;
        let id = Uuid::new_v4();
        let r = sqlx::query(
            "INSERT INTO ent_col_conv (id, etablissement_id, nature, nom, description, visibilite, role_reserve, cree_par)
             VALUES ($1,$2,'salon',$3,$4,$5,$6,$7) ON CONFLICT DO NOTHING",
        )
        .bind(id)
        .bind(a.etablissement_id)
        .bind(&nom)
        .bind(&description)
        .bind(&s.visibilite)
        .bind(&role_reserve)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(EntDbError::Refus(
                RefusMetier::Conflit,
                "un salon porte déjà ce nom",
            ));
        }
        // Privé : les membres sont avisés ; ouvert : chacun choisit, sauf le créateur et les personnes invitées.
        Self::col_poser_membre(&mut tx, a.etablissement_id, id, a.user_id, true, "tout").await?;
        for u in &membres {
            Self::col_poser_membre(&mut tx, a.etablissement_id, id, *u, false, "tout").await?;
        }
        // Un salon de rôle que le créateur (direction) ne porte pas lui reste visible par son adhésion.
        let conv = self.col_conv_conn(&mut tx, a, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(conv)
    }

    pub async fn col_modifier_salon_for_actor(
        &self,
        a: Collaborateur<'_>,
        conv: Uuid,
        nom: &str,
        description: &str,
    ) -> Result<(), EntDbError> {
        let (nom, description) = (nom.trim(), description.trim());
        if nom.is_empty() || nom.chars().count() > 80 || description.chars().count() > 500 {
            return Err(invalide("nom ou description hors limites"));
        }
        let mut tx = self.col_tx(a.etablissement_id).await?;
        let c = self.col_conv_conn(&mut tx, a, conv).await?;
        if !Self::col_peut_gerer(a, &c) {
            return Err(interdit("seul un gérant du salon le modifie"));
        }
        if c.general && nom != c.nom {
            return Err(invalide("le salon Général garde son nom"));
        }
        let r = sqlx::query(
            "UPDATE ent_col_conv c SET nom = $3, description = $4
              WHERE c.etablissement_id = $1 AND c.id = $2
                AND NOT EXISTS (SELECT 1 FROM ent_col_conv o
                                 WHERE o.etablissement_id = $1 AND o.id <> $2 AND o.nature = 'salon'
                                   AND o.archive_le IS NULL AND lower(btrim(o.nom)) = lower($3))",
        )
        .bind(a.etablissement_id)
        .bind(conv)
        .bind(nom)
        .bind(description)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(EntDbError::Refus(
                RefusMetier::Conflit,
                "un salon porte déjà ce nom",
            ));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Ferme un salon : il disparaît des listes, les messages restent en base (rien n'est effacé ici).
    pub async fn col_fermer_salon_for_actor(
        &self,
        a: Collaborateur<'_>,
        conv: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = self.col_tx(a.etablissement_id).await?;
        let c = self.col_conv_conn(&mut tx, a, conv).await?;
        if !Self::col_peut_gerer(a, &c) {
            return Err(interdit("seul un gérant du salon le ferme"));
        }
        if c.general {
            return Err(invalide("le salon Général ne se ferme pas"));
        }
        sqlx::query(
            "UPDATE ent_col_conv SET archive_le = now(), ferme_par = $3
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(a.etablissement_id)
        .bind(conv)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn col_ajouter_membres_for_actor(
        &self,
        a: Collaborateur<'_>,
        conv: Uuid,
        users: &[Uuid],
    ) -> Result<(), EntDbError> {
        let mut users = users.to_vec();
        users.sort();
        users.dedup();
        if users.is_empty() || users.len() > COL_AJOUT_MAX {
            return Err(invalide("choisissez au moins une personne"));
        }
        let mut tx = self.col_tx(a.etablissement_id).await?;
        let c = self.col_conv_conn(&mut tx, a, conv).await?;
        if !Self::col_peut_gerer(a, &c) {
            return Err(interdit("seul un gérant du salon ajoute des membres"));
        }
        self.col_exiger_collegues(&mut tx, a.etablissement_id, &users)
            .await?;
        for u in users {
            Self::col_poser_membre(&mut tx, a.etablissement_id, conv, u, false, "tout").await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Retire un membre (gérant), ou quitte le salon (`user` = soi). S'il ne reste aucun gérant, le plus ancien
    /// membre le devient.
    pub async fn col_retirer_membre_for_actor(
        &self,
        a: Collaborateur<'_>,
        conv: Uuid,
        user: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = self.col_tx(a.etablissement_id).await?;
        let c = self.col_conv_conn(&mut tx, a, conv).await?;
        if c.nature != "salon" {
            return Err(invalide(
                "une conversation à deux ne se quitte pas : coupez ses avis",
            ));
        }
        if user != a.user_id && !Self::col_peut_gerer(a, &c) {
            return Err(interdit("seul un gérant du salon retire un membre"));
        }
        sqlx::query(
            "UPDATE ent_col_membre SET parti_le = now(), gerant = false
              WHERE etablissement_id = $1 AND conv_id = $2 AND user_id = $3 AND parti_le IS NULL",
        )
        .bind(a.etablissement_id)
        .bind(conv)
        .bind(user)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "UPDATE ent_col_membre SET gerant = true
              WHERE etablissement_id = $1 AND conv_id = $2
                AND user_id = (SELECT user_id FROM ent_col_membre
                                WHERE etablissement_id = $1 AND conv_id = $2 AND parti_le IS NULL
                                ORDER BY cree_le, user_id LIMIT 1)
                AND NOT EXISTS (SELECT 1 FROM ent_col_membre
                                 WHERE etablissement_id = $1 AND conv_id = $2 AND parti_le IS NULL AND gerant)",
        )
        .bind(a.etablissement_id)
        .bind(conv)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Choisit d'être avisé (`tout`) ou non (`rien`) des messages d'une conversation.
    pub async fn col_regler_avis_for_actor(
        &self,
        a: Collaborateur<'_>,
        conv: Uuid,
        avis: &str,
    ) -> Result<(), EntDbError> {
        if !matches!(avis, "tout" | "rien") {
            return Err(invalide("choix d'avis inconnu"));
        }
        let mut tx = self.col_tx(a.etablissement_id).await?;
        self.col_conv_conn(&mut tx, a, conv).await?;
        Self::col_poser_membre(&mut tx, a.etablissement_id, conv, a.user_id, false, avis).await?;
        sqlx::query("UPDATE ent_col_membre SET avis = $4 WHERE etablissement_id = $1 AND conv_id = $2 AND user_id = $3")
            .bind(a.etablissement_id)
            .bind(conv)
            .bind(a.user_id)
            .bind(avis)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Messages d'une conversation, du plus ancien au plus récent ; `avant` pour remonter l'historique.
    pub async fn col_messages_for_actor(
        &self,
        a: Collaborateur<'_>,
        conv: Uuid,
        avant: Option<Uuid>,
        limite: Option<i64>,
    ) -> Result<Vec<MessageCollegue>, EntDbError> {
        let limite = limite.unwrap_or(50).clamp(1, 200);
        let mut tx = self.col_tx(a.etablissement_id).await?;
        self.col_conv_conn(&mut tx, a, conv).await?;
        let mut lignes = sqlx::query_as::<_, LigneMessage>(
            "SELECT x.id, x.auteur_user_id, u.display_name AS auteur_nom, x.corps, x.reponse_a, x.cree_le,
                    x.modifie_le, x.retire_le
               FROM ent_col_msg x JOIN ent_user u ON u.id = x.auteur_user_id
              WHERE x.etablissement_id = $1 AND x.conv_id = $2
                AND ($3::uuid IS NULL OR (x.cree_le, x.id) <
                     (SELECT b.cree_le, b.id FROM ent_col_msg b
                       WHERE b.etablissement_id = $1 AND b.conv_id = $2 AND b.id = $3))
              ORDER BY x.cree_le DESC, x.id DESC LIMIT $4",
        )
        .bind(a.etablissement_id)
        .bind(conv)
        .bind(avant)
        .bind(limite)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        lignes.reverse();
        let ids: Vec<Uuid> = lignes
            .iter()
            .filter(|l| l.retire_le.is_none())
            .map(|l| l.id)
            .collect();
        let pieces = sqlx::query_as::<_, PieceCollegue>(
            "SELECT id, message_id, nom, COALESCE(mime_servi, mime) AS mime, taille, etat FROM ent_col_piece
              WHERE etablissement_id = $1 AND message_id = ANY($2) ORDER BY cree_le, id",
        )
        .bind(a.etablissement_id)
        .bind(&ids)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(lignes
            .into_iter()
            .map(|l| {
                let retire = l.retire_le.is_some();
                MessageCollegue {
                    id: l.id,
                    auteur_user_id: l.auteur_user_id,
                    auteur_nom: l.auteur_nom,
                    corps: if retire { String::new() } else { l.corps },
                    reponse_a: l.reponse_a,
                    cree_le: l.cree_le,
                    modifie_le: l.modifie_le,
                    retire,
                    de_moi: l.auteur_user_id == a.user_id,
                    pieces: pieces
                        .iter()
                        .filter(|p| p.message_id == l.id)
                        .cloned()
                        .collect(),
                }
            })
            .collect())
    }

    /// Écrit un message, puis prévient les destinataires (au mieux : un avis manqué ne fait pas échouer l'envoi).
    pub async fn col_ecrire_for_actor(
        &self,
        a: Collaborateur<'_>,
        conv: Uuid,
        m: NouveauMessageCollegue,
    ) -> Result<Uuid, EntDbError> {
        self.col_ecrire_a(a, conv, m, Utc::now()).await
    }

    pub(crate) async fn col_ecrire_a(
        &self,
        a: Collaborateur<'_>,
        conv: Uuid,
        m: NouveauMessageCollegue,
        maintenant: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        let corps = m.corps.trim().to_string();
        if corps.is_empty() && !m.avec_pieces {
            return Err(invalide("message vide"));
        }
        if corps.chars().count() > COL_CORPS_MAX {
            return Err(invalide("message trop long (8 000 caractères au plus)"));
        }
        let id = m.id.unwrap_or_else(Uuid::new_v4);
        let mut tx = self.col_tx(a.etablissement_id).await?;
        let c = self.col_conv_conn(&mut tx, a, conv).await?;
        if c.nature == "direct" {
            let (ouvert,): (bool,) = sqlx::query_as(
                "SELECT COALESCE(bool_and(ms.role NOT IN ('parent', 'eleve') AND ent_acces_ouvert(o.user_id, $1)), false)
                   FROM ent_col_membre o
                   JOIN ent_membership ms ON ms.user_id = o.user_id AND ms.etablissement_id = o.etablissement_id
                  WHERE o.etablissement_id = $1 AND o.conv_id = $2 AND o.user_id <> $3",
            )
            .bind(a.etablissement_id)
            .bind(conv)
            .bind(a.user_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !ouvert {
                return Err(EntDbError::Refus(
                    RefusMetier::Conflit,
                    "ce collègue n'a plus accès : la conversation reste lisible",
                ));
            }
        }
        if let Some(r) = m.reponse_a {
            let (ok,): (bool,) = sqlx::query_as(
                "SELECT EXISTS (SELECT 1 FROM ent_col_msg WHERE etablissement_id = $1 AND conv_id = $2 AND id = $3)",
            )
            .bind(a.etablissement_id)
            .bind(conv)
            .bind(r)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !ok {
                return Err(invalide(
                    "le message cité n'est pas dans cette conversation",
                ));
            }
        }
        let (recents,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_col_msg
              WHERE etablissement_id = $1 AND auteur_user_id = $2 AND id <> $3 AND cree_le > now() - interval '1 hour'",
        )
        .bind(a.etablissement_id)
        .bind(a.user_id)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if recents >= COL_MESSAGES_PAR_HEURE {
            return Err(EntDbError::Refus(
                RefusMetier::Conflit,
                "trop de messages en une heure : réessayez un peu plus tard",
            ));
        }
        let n = sqlx::query(
            "INSERT INTO ent_col_msg (id, etablissement_id, conv_id, auteur_user_id, corps, reponse_a)
             VALUES ($1,$2,$3,$4,$5,$6) ON CONFLICT (id) DO NOTHING",
        )
        .bind(id)
        .bind(a.etablissement_id)
        .bind(conv)
        .bind(a.user_id)
        .bind(&corps)
        .bind(m.reponse_a)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if n.rows_affected() == 0 {
            // Nouvel essai du même envoi : le même auteur retrouve son message ; sinon, refus.
            let (meme,): (bool,) = sqlx::query_as(
                "SELECT EXISTS (SELECT 1 FROM ent_col_msg
                                 WHERE etablissement_id = $1 AND conv_id = $2 AND id = $3 AND auteur_user_id = $4)",
            )
            .bind(a.etablissement_id)
            .bind(conv)
            .bind(id)
            .bind(a.user_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            return if meme {
                Ok(id)
            } else {
                Err(EntDbError::Refus(
                    RefusMetier::Conflit,
                    "identifiant déjà pris",
                ))
            };
        }
        sqlx::query("UPDATE ent_col_conv SET dernier_message_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(a.etablissement_id)
            .bind(conv)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        // Écrire dans un salon ouvert vaut adhésion ; écrire vaut lecture.
        let avis = if c.visibilite == "prive" {
            "tout"
        } else {
            "rien"
        };
        if !c.membre {
            Self::col_poser_membre(&mut tx, a.etablissement_id, conv, a.user_id, false, avis)
                .await?;
        }
        sqlx::query(
            "UPDATE ent_col_membre SET lu_le = now() WHERE etablissement_id = $1 AND conv_id = $2 AND user_id = $3",
        )
        .bind(a.etablissement_id)
        .bind(conv)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        if let Err(e) = self
            .col_prevenir(a.etablissement_id, conv, a.user_id, maintenant)
            .await
        {
            tracing::error!(canal = "messagerie", conv = %conv, error = %e, "avis aux collègues non émis");
        }
        Ok(id)
    }

    /// Un avis par destinataire et par série de messages non lus : dans l'ENT et en notification tout de suite,
    /// puis par e-mail après le délai réglé (annulé si la conversation a été lue).
    async fn col_prevenir(
        &self,
        etab: Uuid,
        conv: Uuid,
        auteur: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let mut tx = self.col_tx(etab).await?;
        let reglage = self.col_reglage_conn(&mut tx, etab).await?;
        // Destinataires : membres présents qui veulent l'avis, encore au personnel, avec un accès ouvert et une
        // conversation toujours visible pour leur rôle.
        let dest: Vec<(Uuid, Option<Uuid>)> = sqlx::query_as(
            "SELECT m.user_id,
                    (SELECT x.id FROM ent_col_msg x
                      WHERE x.etablissement_id = $1 AND x.conv_id = m.conv_id AND x.cree_le > m.lu_le
                        AND x.auteur_user_id <> m.user_id AND x.retire_le IS NULL
                      ORDER BY x.cree_le, x.id LIMIT 1)
               FROM ent_col_membre m
               JOIN ent_membership ms ON ms.user_id = m.user_id AND ms.etablissement_id = m.etablissement_id
              WHERE m.etablissement_id = $1 AND m.conv_id = $2 AND m.user_id <> $3 AND m.parti_le IS NULL
                AND m.avis = 'tout' AND ms.role NOT IN ('parent', 'eleve') AND ent_acces_ouvert(m.user_id, $1)
                AND m.conv_id IN (SELECT conv_id FROM ent_col_visibles($1, m.user_id, ms.role))",
        )
        .bind(etab)
        .bind(conv)
        .bind(auteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (user, premier_non_lu) in dest {
            // La série est désignée par son plus ancien message non lu : s'il est retiré, son avis est annulé et le
            // message suivant doit pouvoir en déclencher un autre.
            let Some(premier) = premier_non_lu else {
                continue;
            };
            let cle = format!("col:{conv}:{user}:{premier}");
            let evenement = {
                use sha2::{Digest, Sha256};
                let h = Sha256::digest(cle.as_bytes());
                Uuid::from_slice(&h[..16]).expect("16 octets")
            };
            let mut canaux: Vec<(&[&str], DateTime<Utc>)> = vec![(&["push"], maintenant)];
            if reglage.email_secours {
                canaux.push((
                    &["email"],
                    maintenant + Duration::minutes(i64::from(reglage.email_delai_minutes)),
                ));
            }
            for (voulus, quand) in canaux {
                crate::notifications::notifier_personne(
                    &mut tx,
                    crate::notifications::EnvoiAPlanifier {
                        etablissement_id: etab,
                        user_id: user,
                        kind: KIND_AVIS_COLLEGUE,
                        titre: TITRE_AVIS,
                        corps: CORPS_AVIS,
                        eleve_id: None,
                        notification_id: None,
                        source_type: "systeme",
                        source_id: conv,
                        cle_dedup: cle.clone(),
                        droit_requis: None,
                        regroupable: false,
                        canaux_voulus: voulus,
                    },
                    evenement,
                    quand,
                )
                .await?;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Marque la conversation lue jusqu'au message donné (le dernier si absent). Ne recule jamais.
    pub async fn col_marquer_lu_for_actor(
        &self,
        a: Collaborateur<'_>,
        conv: Uuid,
        message: Option<Uuid>,
    ) -> Result<(), EntDbError> {
        let mut tx = self.col_tx(a.etablissement_id).await?;
        let c = self.col_conv_conn(&mut tx, a, conv).await?;
        let jusqua: Option<(DateTime<Utc>,)> = sqlx::query_as(
            "SELECT cree_le FROM ent_col_msg WHERE etablissement_id = $1 AND conv_id = $2
                AND ($3::uuid IS NULL OR id = $3) ORDER BY cree_le DESC, id DESC LIMIT 1",
        )
        .bind(a.etablissement_id)
        .bind(conv)
        .bind(message)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if message.is_some() && jusqua.is_none() {
            return Err(introuvable());
        }
        if !c.membre {
            let avis = if c.visibilite == "prive" {
                "tout"
            } else {
                "rien"
            };
            Self::col_poser_membre(&mut tx, a.etablissement_id, conv, a.user_id, false, avis)
                .await?;
        }
        if let Some((le,)) = jusqua {
            sqlx::query(
                "UPDATE ent_col_membre SET lu_le = GREATEST(lu_le, $4)
                  WHERE etablissement_id = $1 AND conv_id = $2 AND user_id = $3",
            )
            .bind(a.etablissement_id)
            .bind(conv)
            .bind(a.user_id)
            .bind(le)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        // Plus rien à lire : les avis de l'ENT de cette messagerie sont lus avec elle.
        sqlx::query(
            "UPDATE ent_notification SET lu_le = now()
              WHERE etablissement_id = $1 AND destinataire_user_id = $2 AND kind = $3 AND lu_le IS NULL
                AND NOT EXISTS (
                    SELECT 1 FROM ent_col_msg x
                      JOIN ent_col_membre m ON m.conv_id = x.conv_id AND m.user_id = $2 AND m.parti_le IS NULL
                     WHERE x.etablissement_id = $1 AND x.cree_le > m.lu_le AND x.auteur_user_id <> $2
                       AND x.retire_le IS NULL AND m.avis = 'tout')",
        )
        .bind(a.etablissement_id)
        .bind(a.user_id)
        .bind(KIND_AVIS_COLLEGUE)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Nombre total de messages non lus (pastille).
    pub async fn col_non_lus_for_actor(&self, a: Collaborateur<'_>) -> Result<i64, EntDbError> {
        a.exiger_personnel()?;
        let mut tx = self.col_tx(a.etablissement_id).await?;
        let (n,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_col_msg x
               JOIN ent_col_membre m ON m.conv_id = x.conv_id AND m.user_id = $2 AND m.parti_le IS NULL
              WHERE x.etablissement_id = $1 AND x.cree_le > m.lu_le AND x.auteur_user_id <> $2
                AND x.retire_le IS NULL AND x.conv_id IN (SELECT conv_id FROM ent_col_visibles($1, $2, $3))",
        )
        .bind(a.etablissement_id)
        .bind(a.user_id)
        .bind(a.role)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        Ok(n)
    }

    /// La conversation d'un message lisible par `a` : (conversation, auteur, retiré).
    async fn col_message_conn(
        &self,
        c: &mut PgConnection,
        a: Collaborateur<'_>,
        message: Uuid,
    ) -> Result<(Conversation, Uuid, bool), EntDbError> {
        a.exiger_personnel()?;
        let l: Option<(Uuid, Uuid, bool)> = sqlx::query_as(
            "SELECT conv_id, auteur_user_id, retire_le IS NOT NULL FROM ent_col_msg
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(a.etablissement_id)
        .bind(message)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?;
        let (conv, auteur, retire) = l.ok_or_else(introuvable)?;
        Ok((self.col_conv_conn(c, a, conv).await?, auteur, retire))
    }

    /// Corrige son propre message ; l'ancien texte est conservé.
    pub async fn col_corriger_for_actor(
        &self,
        a: Collaborateur<'_>,
        message: Uuid,
        corps: &str,
    ) -> Result<(), EntDbError> {
        let corps = corps.trim();
        if corps.is_empty() || corps.chars().count() > COL_CORPS_MAX {
            return Err(invalide("message vide ou trop long"));
        }
        let mut tx = self.col_tx(a.etablissement_id).await?;
        let (_, auteur, retire) = self.col_message_conn(&mut tx, a, message).await?;
        if auteur != a.user_id {
            return Err(interdit("on ne corrige que ses propres messages"));
        }
        if retire {
            return Err(EntDbError::Refus(RefusMetier::Conflit, "message retiré"));
        }
        sqlx::query(
            "INSERT INTO ent_col_msg_version (id, etablissement_id, message_id, corps)
             SELECT $1, etablissement_id, id, corps FROM ent_col_msg
              WHERE etablissement_id = $2 AND id = $3 AND corps <> $4",
        )
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(message)
        .bind(corps)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "UPDATE ent_col_msg SET corps = $3, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND corps <> $3",
        )
        .bind(a.etablissement_id)
        .bind(message)
        .bind(corps)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Retire un message (le sien ; dans un salon, un gérant ou la direction d'un salon ouvert modère).
    pub async fn col_retirer_for_actor(
        &self,
        a: Collaborateur<'_>,
        message: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = self.col_tx(a.etablissement_id).await?;
        let (conv, auteur, retire) = self.col_message_conn(&mut tx, a, message).await?;
        if auteur != a.user_id && !Self::col_peut_gerer(a, &conv) {
            return Err(interdit("vous ne pouvez pas retirer ce message"));
        }
        if !retire {
            sqlx::query(
                "UPDATE ent_col_msg SET retire_le = now(), retire_par = $3 WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(a.etablissement_id)
            .bind(message)
            .bind(a.user_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Joint un fichier à l'un de ses messages. Il reste en quarantaine jusqu'à l'analyse antivirus.
    pub async fn col_joindre_for_actor(
        &self,
        a: Collaborateur<'_>,
        message: Uuid,
        f: FichierCollegue,
    ) -> Result<PieceCollegue, EntDbError> {
        let nom: String = f
            .nom
            .chars()
            .filter(|c| !c.is_control() && *c != '/' && *c != '\\')
            .take(180)
            .collect();
        let nom = nom.trim().to_string();
        if nom.is_empty() {
            return Err(invalide("nom de fichier manquant"));
        }
        {
            let mut tx = self.col_tx(a.etablissement_id).await?;
            let (_, auteur, retire) = self.col_message_conn(&mut tx, a, message).await?;
            if auteur != a.user_id || retire {
                return Err(interdit("on ne joint un fichier qu'à son propre message"));
            }
        }
        let valide = self
            .uploads
            .valider(UsageFichier::PieceMessage, &nom, Some(&f.mime), &f.contenu)
            .map_err(|_| invalide("fichier refusé (type ou taille non admis)"))?;
        let id = Uuid::new_v4();
        let cle = ObjectStore::key_for(a.etablissement_id, ESPACE_ORIGINAL, id, valide.extension);
        let info = self.objet_put(&cle, &f.contenu).await?;
        let mut tx = self.col_tx(a.etablissement_id).await?;
        // Verrou du message : la limite tient même à deux dépôts simultanés.
        sqlx::query("SELECT 1 FROM ent_col_msg WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(a.etablissement_id)
            .bind(message)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let (n,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_col_piece WHERE etablissement_id = $1 AND message_id = $2",
        )
        .bind(a.etablissement_id)
        .bind(message)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if n >= COL_PIECES_MAX {
            return Err(EntDbError::Refus(
                RefusMetier::Conflit,
                "cinq pièces au plus par message",
            ));
        }
        enregistrer_objet(&mut *tx, a.etablissement_id, &info, Some(valide.mime)).await?;
        let taille = f.contenu.len() as i32;
        sqlx::query(
            "INSERT INTO ent_col_piece (id, etablissement_id, message_id, nom, mime, taille, cle_original, sha256)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(id)
        .bind(a.etablissement_id)
        .bind(message)
        .bind(&nom)
        .bind(valide.mime)
        .bind(taille)
        .bind(&info.key)
        .bind(&info.sha256)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(PieceCollegue {
            id,
            message_id: message,
            nom,
            mime: valide.mime.to_string(),
            taille,
            etat: "en_quarantaine".into(),
        })
    }

    /// Fichier servi d'une pièce : droits relus au téléchargement ; rien tant qu'elle n'est pas analysée saine.
    pub async fn col_telecharger_for_actor(
        &self,
        a: Collaborateur<'_>,
        piece: Uuid,
    ) -> Result<FichierCollegue, EntDbError> {
        let mut tx = self.col_tx(a.etablissement_id).await?;
        let l: Option<(
            Uuid,
            String,
            String,
            Option<String>,
            Option<String>,
            Option<String>,
        )> = sqlx::query_as(
            "SELECT message_id, nom, etat, cle_servie, sha256_servi, mime_servi FROM ent_col_piece
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(a.etablissement_id)
        .bind(piece)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (message, nom, etat, cle, sha, mime) = l.ok_or_else(introuvable)?;
        let (_, _, retire) = self.col_message_conn(&mut tx, a, message).await?;
        if retire {
            return Err(introuvable());
        }
        if etat != "saine" {
            return Err(EntDbError::Refus(
                RefusMetier::Conflit,
                "pièce pas encore disponible ou refusée",
            ));
        }
        let (Some(cle), Some(mime)) = (cle, mime) else {
            return Err(introuvable());
        };
        drop(tx);
        let contenu = self
            .lire_objet_empreinte(a.etablissement_id, &cle, sha.as_deref())
            .await?;
        Ok(FichierCollegue { nom, mime, contenu })
    }

    /// Analyse les pièces en quarantaine d'un établissement. Antivirus indisponible : elles y restent.
    pub async fn col_analyser_pieces(
        &self,
        etab: Uuid,
        antivirus: Arc<dyn AnalyseurAntivirus>,
        limite: i64,
    ) -> Result<usize, EntDbError> {
        let mut tx = self.col_tx(etab).await?;
        let l: Vec<(Uuid, String, String, String, String)> = sqlx::query_as(
            "SELECT id, nom, mime, cle_original, sha256 FROM ent_col_piece
              WHERE etablissement_id = $1 AND etat = 'en_quarantaine' ORDER BY cree_le, id LIMIT $2",
        )
        .bind(etab)
        .bind(limite.clamp(1, 500))
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        drop(tx);
        let mut saines = 0usize;
        for (id, nom, mime, cle, sha) in l {
            if !cle.starts_with(&format!("{etab}/{ESPACE_ORIGINAL}/")) {
                continue;
            }
            let original = self.lire_objet_empreinte(etab, &cle, Some(&sha)).await?;
            let type_fichier = crate::msg_m5::detecter_type(&original).unwrap_or(TypeFichier::Pdf);
            let a_scanner = original.clone();
            let av = antivirus.clone();
            let verdict = tokio::task::spawn_blocking(move || {
                av.analyser(&ContexteAnalyse {
                    usage: UsageFichier::PieceMessage,
                    type_fichier,
                    nom: "piece",
                    octets: &a_scanner,
                })
            })
            .await
            .map_err(|_| EntDbError::Refus(RefusMetier::Conflit, "analyse interrompue"))?;
            match verdict {
                VerdictAnalyse::Indisponible => break,
                VerdictAnalyse::Infecte(_) => self.col_conclure(etab, id, "infectee").await?,
                VerdictAnalyse::Sain => {
                    let Ok(valide) = self.uploads.valider(
                        UsageFichier::PieceMessage,
                        &nom,
                        Some(&mime),
                        &original,
                    ) else {
                        self.col_conclure(etab, id, "rejetee").await?;
                        continue;
                    };
                    let servi = match valide.type_fichier {
                        TypeFichier::Pdf => ent_pdf::piece::desarmer_pdf(&original)
                            .map(|d| d.octets)
                            .ok(),
                        TypeFichier::Jpeg => {
                            crate::photo_nettoyage::sans_metadonnees("image/jpeg", &original).ok()
                        }
                        TypeFichier::Png => crate::msg_m5::png_nettoye(&original).ok(),
                        _ => Some(original.clone()),
                    };
                    let Some(servi) = servi else {
                        self.col_conclure(etab, id, "rejetee").await?;
                        continue;
                    };
                    let cle_servie =
                        ObjectStore::key_for(etab, ESPACE_SERVI, Uuid::new_v4(), valide.extension);
                    let info = self.objet_put(&cle_servie, &servi).await?;
                    let mut tx = self.col_tx(etab).await?;
                    enregistrer_objet(&mut *tx, etab, &info, Some(valide.mime)).await?;
                    sqlx::query(
                        "UPDATE ent_col_piece SET etat = 'saine', cle_servie = $3, sha256_servi = $4, mime_servi = $5,
                                taille = $6, analysee_le = now()
                          WHERE etablissement_id = $1 AND id = $2 AND etat = 'en_quarantaine'",
                    )
                    .bind(etab)
                    .bind(id)
                    .bind(&info.key)
                    .bind(&info.sha256)
                    .bind(valide.mime)
                    .bind(servi.len() as i32)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                    tx.commit().await.map_err(db)?;
                    saines += 1;
                }
            }
        }
        Ok(saines)
    }

    /// Clés d'un abonnement navigateur, posées sur l'appareil que la personne vient d'inscrire.
    pub async fn enregistrer_cles_web(
        &self,
        etab: Uuid,
        user: Uuid,
        device: Uuid,
        p256dh: &str,
        auth: &str,
    ) -> Result<(), EntDbError> {
        let mut tx = self.col_tx(etab).await?;
        sqlx::query(
            "UPDATE ent_push_device SET web_p256dh = $4, web_auth = $5
              WHERE etablissement_id = $1 AND user_id = $2 AND id = $3 AND platform = 'web'",
        )
        .bind(etab)
        .bind(user)
        .bind(device)
        .bind(p256dh)
        .bind(auth)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Tâche planifiée : les pièces en quarantaine de tous les établissements.
    pub async fn col_analyser_pieces_tache(
        &self,
        antivirus: Arc<dyn AnalyseurAntivirus>,
        limite: i64,
    ) -> Result<usize, EntDbError> {
        let etabs: Vec<(Uuid,)> = crate::tenant_tx::lire_par_etablissement(
            self.pool(),
            crate::tenant_tx::ContexteSysteme::JobPlanifie("pieces_messagerie_analyse"),
            "SELECT DISTINCT etablissement_id FROM ent_col_piece WHERE etat = 'en_quarantaine'",
        )
        .await?;
        let mut saines = 0;
        for (etab,) in etabs {
            match self
                .col_analyser_pieces(etab, antivirus.clone(), limite)
                .await
            {
                Ok(n) => saines += n,
                Err(e) => {
                    tracing::warn!(etablissement = %etab, error = %e, "analyse des pièces entre collègues en échec")
                }
            }
        }
        Ok(saines)
    }

    async fn col_conclure(&self, etab: Uuid, piece: Uuid, etat: &str) -> Result<(), EntDbError> {
        let mut tx = self.col_tx(etab).await?;
        sqlx::query(
            "UPDATE ent_col_piece SET etat = $3, analysee_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND etat = 'en_quarantaine'",
        )
        .bind(etab)
        .bind(piece)
        .bind(etat)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Purge de conservation d'un établissement : texte et pièces des messages retirés depuis
    /// [`COL_RETRAIT_EFFACE_JOURS`], messages plus vieux que la durée réglée, salons fermés depuis cette durée.
    /// Les objets stockés sont supprimés avant leur ligne ; un échec laisse tout en place pour le passage suivant.
    pub async fn col_purger(
        &self,
        etab: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<usize, EntDbError> {
        let mut tx = self.col_tx(etab).await?;
        let mois = self
            .col_reglage_conn(&mut tx, etab)
            .await?
            .conservation_mois;
        // (message, expiré) : « expiré » disparaît, sinon (retiré) seul son contenu est effacé.
        let cibles: Vec<(Uuid, bool)> = sqlx::query_as(
            "SELECT x.id,
                    (x.cree_le < $2::timestamptz - make_interval(months => $3)
                     OR COALESCE(c.archive_le < $2::timestamptz - make_interval(months => $3), false)) AS expire
               FROM ent_col_msg x
               JOIN ent_col_conv c ON c.etablissement_id = x.etablissement_id AND c.id = x.conv_id
              WHERE x.etablissement_id = $1
                AND (x.cree_le < $2::timestamptz - make_interval(months => $3)
                     OR c.archive_le < $2::timestamptz - make_interval(months => $3)
                     OR (x.retire_le < $2::timestamptz - make_interval(days => $4)
                         AND (x.corps <> ''
                              OR EXISTS (SELECT 1 FROM ent_col_piece p WHERE p.message_id = x.id)
                              OR EXISTS (SELECT 1 FROM ent_col_msg_version v WHERE v.message_id = x.id))))
              ORDER BY x.cree_le LIMIT $5",
        )
        .bind(etab)
        .bind(maintenant)
        .bind(mois)
        .bind(COL_RETRAIT_EFFACE_JOURS)
        .bind(COL_PURGE_LOT as i64)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let ids: Vec<Uuid> = cibles.iter().map(|(i, _)| *i).collect();
        let pieces: Vec<(Uuid, String, Option<String>)> = sqlx::query_as(
            "SELECT id, cle_original, cle_servie FROM ent_col_piece
              WHERE etablissement_id = $1 AND message_id = ANY($2)",
        )
        .bind(etab)
        .bind(&ids)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        drop(tx);
        for (id, original, servie) in pieces {
            let mut efface = true;
            for cle in std::iter::once(original).chain(servie) {
                if let Err(e) = self.objet_supprimer(&cle).await {
                    tracing::warn!(etablissement = %etab, error = %e, "pièce entre collègues non supprimée du stockage");
                    efface = false;
                    continue;
                }
                let mut tx = self.col_tx(etab).await?;
                marquer_objet_supprime(&mut *tx, etab, &cle).await?;
                tx.commit().await.map_err(db)?;
            }
            if efface {
                let mut tx = self.col_tx(etab).await?;
                sqlx::query("DELETE FROM ent_col_piece WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(id)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                tx.commit().await.map_err(db)?;
            }
        }
        let expires: Vec<Uuid> = cibles.iter().filter(|(_, e)| *e).map(|(i, _)| *i).collect();
        let mut tx = self.col_tx(etab).await?;
        sqlx::query("SELECT set_config('ent.col_purge', 'on', true)")
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query(
            "DELETE FROM ent_col_msg_version WHERE etablissement_id = $1 AND message_id = ANY($2)",
        )
        .bind(etab)
        .bind(&ids)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "UPDATE ent_col_msg SET corps = '' WHERE etablissement_id = $1 AND id = ANY($2)",
        )
        .bind(etab)
        .bind(&ids)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "DELETE FROM ent_col_msg x WHERE x.etablissement_id = $1 AND x.id = ANY($2)
                AND NOT EXISTS (SELECT 1 FROM ent_col_piece p WHERE p.message_id = x.id)",
        )
        .bind(etab)
        .bind(&expires)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // Salons fermés depuis plus que la durée, une fois vidés.
        let vides: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT c.id FROM ent_col_conv c
              WHERE c.etablissement_id = $1 AND c.archive_le < $2::timestamptz - make_interval(months => $3)
                AND NOT EXISTS (SELECT 1 FROM ent_col_msg x WHERE x.etablissement_id = $1 AND x.conv_id = c.id)",
        )
        .bind(etab)
        .bind(maintenant)
        .bind(mois)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let vides: Vec<Uuid> = vides.into_iter().map(|(i,)| i).collect();
        sqlx::query("DELETE FROM ent_col_membre WHERE etablissement_id = $1 AND conv_id = ANY($2)")
            .bind(etab)
            .bind(&vides)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query("DELETE FROM ent_col_conv WHERE etablissement_id = $1 AND id = ANY($2)")
            .bind(etab)
            .bind(&vides)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(cibles.len())
    }

    /// Tâche planifiée : la purge de conservation de tous les établissements.
    pub async fn col_purger_tache(&self) -> Result<usize, EntDbError> {
        let etabs: Vec<(Uuid,)> = crate::tenant_tx::lire_par_etablissement(
            self.pool(),
            crate::tenant_tx::ContexteSysteme::JobPlanifie("messagerie_collegues_purge"),
            "SELECT DISTINCT etablissement_id FROM ent_col_conv",
        )
        .await?;
        let mut n = 0;
        for (etab,) in etabs {
            // Un gros établissement écrit plus d'un lot par jour : on continue tant que le lot est plein.
            for _ in 0..COL_PURGE_PASSAGES {
                match self.col_purger(etab, Utc::now()).await {
                    Ok(x) => {
                        n += x;
                        if x < COL_PURGE_LOT {
                            break;
                        }
                    }
                    Err(e) => {
                        tracing::warn!(etablissement = %etab, error = %e, "purge de la messagerie entre collègues en échec");
                        break;
                    }
                }
            }
        }
        // Même passage : les messages des fils de classe et de délégués arrivés au terme de leur conservation.
        let etabs: Vec<(Uuid,)> = crate::tenant_tx::lire_par_etablissement(
            self.pool(),
            crate::tenant_tx::ContexteSysteme::JobPlanifie("messagerie_collegues_purge"),
            "SELECT DISTINCT etablissement_id FROM ent_msg_groupe",
        )
        .await?;
        for (etab,) in etabs {
            match self.groupe_purger(etab, Utc::now()).await {
                Ok(x) => n += x,
                Err(e) => {
                    tracing::warn!(etablissement = %etab, error = %e, "purge des fils de classe en échec")
                }
            }
        }
        Ok(n)
    }
}
