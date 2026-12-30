//! Fils de classe et de délégués animés par un adulte (`docs/socles/16_MESSAGERIE.md` §10.4, MSG-233, MSG-126 ;
//! R-M43, CM-28). Tables `ent_msg_groupe*`, **séparées** des fils des familles : un compte parent n'y a aucun chemin.
//!
//! * **Participants** : calculés à chaque lecture par `ent_msg_groupe_participants` (élèves de la classe, ou délégués
//!   en mandat ; professeur principal et CPE référent) plus l'animateur qui a ouvert le fil. Quitter la classe ou
//!   perdre son mandat ferme le fil, sans rien à synchroniser.
//! * **Écrire** : les adultes du fil ; les élèves seulement si le réglage « élèves entre eux » de la messagerie le
//!   permet pour cette nature (relu à **chaque envoi**) et si l'animateur n'a pas passé le fil en lecture seule.
//! * **Modérer** : un adulte du fil retire un message ; un élève le signale. Aucun échange privé entre élèves.
//!   La direction et la vie scolaire peuvent lire et modérer tout fil ; un signalement leur parvient quand il vise un
//!   adulte ou que le fil n'a plus d'adulte. Un message signalé reste lisible des adultes après son retrait (preuve).

use chrono::{DateTime, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Role;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::msg_matrice::EleveVersEleve;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

/// Longueur maximale d'un message.
pub const GROUPE_CORPS_MAX: usize = 4000;
/// Messages au plus par personne et par heure (contre l'emballement et le harcèlement en rafale).
pub const GROUPE_MESSAGES_PAR_HEURE_ELEVE: i64 = 30;
pub const GROUPE_MESSAGES_PAR_HEURE_ADULTE: i64 = 200;
/// Les messages sont effacés après ce nombre de jours (une année scolaire et les vacances qui la suivent).
pub const GROUPE_CONSERVATION_JOURS: i32 = 425;
/// Nature des avis (neutre sur les canaux externes).
pub const KIND_AVIS_GROUPE: &str = "messagerie_classe";
const TITRE_AVIS: &str = "Nouveau message";
const CORPS_AVIS: &str = "Un message dans un fil de votre classe vous attend dans ScolIA.";
/// Motifs de signalement proposés.
pub const MOTIFS_SIGNALEMENT: &[&str] =
    &["moquerie", "insulte", "menace", "contenu_choquant", "autre"];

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
fn conflit(m: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Conflit, m)
}

/// L'auteur de la requête (session).
#[derive(Debug, Clone, Copy)]
pub struct ActeurGroupe<'a> {
    pub etablissement_id: Uuid,
    pub user_id: Uuid,
    pub role: &'a str,
}

impl ActeurGroupe<'_> {
    /// `true` pour un élève, `false` pour le personnel ; tout autre compte (parent compris) est refusé.
    fn est_eleve(&self) -> Result<bool, EntDbError> {
        match Role::parse(self.role) {
            Some(Role::Eleve) => Ok(true),
            Some(r) if r.is_staff() => Ok(false),
            _ => Err(interdit(
                "les fils de classe sont réservés aux élèves et au personnel",
            )),
        }
    }
    /// Direction et CPE ouvrent un fil pour toute classe ; les autres adultes, pour les classes qu'ils suivent.
    fn ouvre_partout(&self) -> bool {
        matches!(
            Role::parse(self.role),
            Some(Role::Direction | Role::Admin | Role::Cpe)
        )
    }
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct FilGroupe {
    pub id: Uuid,
    pub classe_id: Uuid,
    pub classe: String,
    /// `classe` ou `delegues`.
    pub nature: String,
    pub titre: String,
    pub animateur: String,
    pub dernier_message_le: DateTime<Utc>,
    pub extrait: Option<String>,
    pub non_lus: i64,
    pub clos: bool,
    pub muet: bool,
    /// L'élève a quitté le fil (il peut y revenir).
    pub quitte: bool,
    pub reponses_ouvertes: bool,
    /// Signalements non traités (adultes seulement ; 0 pour un élève).
    pub signalements: i64,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ParticipantGroupe {
    pub user_id: Uuid,
    pub nom: String,
    pub eleve: bool,
    pub animateur: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct DetailFilGroupe {
    pub fil: FilGroupe,
    pub participants: Vec<ParticipantGroupe>,
    /// Je peux écrire maintenant.
    pub peut_ecrire: bool,
    /// Pourquoi je ne peux pas écrire (phrase pour l'écran).
    pub raison_lecture_seule: Option<&'static str>,
    /// Je modère (retrait, lecture seule, clôture).
    pub peut_moderer: bool,
    /// Je peux quitter ou rejoindre le fil (élève).
    pub peut_quitter: bool,
    /// Mention permanente d'un échange encadré.
    pub mention: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct MessageGroupe {
    pub id: Uuid,
    pub auteur: String,
    pub auteur_eleve: bool,
    pub de_moi: bool,
    /// Vide si le message a été retiré ; un adulte garde le texte d'un message signalé.
    pub corps: String,
    pub cree_le: DateTime<Utc>,
    pub retire: bool,
    /// Motifs signalés et non traités (adultes seulement).
    pub signalements: Vec<String>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ClasseOuvrable {
    pub classe_id: Uuid,
    pub libelle: String,
    pub fil_classe_id: Option<Uuid>,
    pub fil_delegues_id: Option<Uuid>,
    /// Nombre de délégués en mandat aujourd'hui (0 : le fil de délégués n'aurait aucun élève).
    pub delegues: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OuvrirFilGroupe {
    pub classe_id: Uuid,
    pub nature: String,
    #[serde(default)]
    pub titre: Option<String>,
    pub message: String,
}

#[derive(FromRow)]
struct LigneFil {
    classe_id: Uuid,
    nature: String,
    animateur_user_id: Uuid,
    clos: bool,
    reponses_ouvertes: bool,
}

/// Mes droits sur un fil, relus à chaque appel.
struct Droits {
    fil: LigneFil,
    eleve: bool,
    adulte: bool,
    quitte: bool,
}

async fn jour_etab(c: &mut PgConnection, etab: Uuid) -> Result<NaiveDate, EntDbError> {
    sqlx::query_scalar("SELECT (now() AT TIME ZONE ent_internat_fuseau($1))::date")
        .bind(etab)
        .fetch_one(c)
        .await
        .map_err(db)
}

/// Les élèves entre eux : le réglage de la messagerie (socle 16, M2), fermé par défaut.
async fn reglage_eleves(c: &mut PgConnection, etab: Uuid) -> Result<EleveVersEleve, EntDbError> {
    let v: Option<String> = sqlx::query_scalar(
        "SELECT eleves_vers_eleves FROM ent_msg_reglage WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(c)
    .await
    .map_err(db)?;
    Ok(v.and_then(|v| EleveVersEleve::parse(&v))
        .unwrap_or(EleveVersEleve::Non))
}

fn eleves_peuvent_ecrire(reglage: EleveVersEleve, nature: &str) -> bool {
    match reglage {
        EleveVersEleve::Non => false,
        EleveVersEleve::Delegues => nature == "delegues",
        EleveVersEleve::Classe => true,
    }
}

/// Droits de `a` sur le fil ; `introuvable` pour qui n'est ni animateur, ni participant aujourd'hui, ni direction ou vie
/// scolaire (un fil d'élèves n'est jamais sans adulte capable de le modérer).
async fn droits(
    c: &mut PgConnection,
    a: ActeurGroupe<'_>,
    fil_id: Uuid,
) -> Result<Droits, EntDbError> {
    let eleve = a.est_eleve()?;
    let fil: LigneFil = sqlx::query_as(
        "SELECT classe_id, nature, animateur_user_id, clos_le IS NOT NULL AS clos, reponses_ouvertes
           FROM ent_msg_groupe WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(a.etablissement_id)
    .bind(fil_id)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    let jour = jour_etab(c, a.etablissement_id).await?;
    let participe: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_msg_groupe_participants($1, $2, $3, $4) p WHERE p.user_id = $5 AND p.est_eleve = $6)",
    )
    .bind(a.etablissement_id)
    .bind(fil.classe_id)
    .bind(&fil.nature)
    .bind(jour)
    .bind(a.user_id)
    .bind(eleve)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    let animateur = !eleve && fil.animateur_user_id == a.user_id;
    if !participe && !animateur && !a.ouvre_partout() {
        return Err(introuvable());
    }
    let quitte: bool = eleve
        && sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS (SELECT 1 FROM ent_msg_groupe_etat
              WHERE etablissement_id = $1 AND groupe_fil_id = $2 AND user_id = $3 AND sorti_le IS NOT NULL)",
        )
        .bind(a.etablissement_id)
        .bind(fil_id)
        .bind(a.user_id)
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
    Ok(Droits {
        fil,
        eleve,
        adulte: !eleve,
        quitte,
    })
}

async fn raison_lecture_seule(
    c: &mut PgConnection,
    etab: Uuid,
    d: &Droits,
) -> Result<Option<&'static str>, EntDbError> {
    if d.fil.clos {
        return Ok(Some("Ce fil est clos : il reste lisible."));
    }
    if d.quitte {
        return Ok(Some("Vous avez quitté ce fil."));
    }
    if d.eleve {
        if !d.fil.reponses_ouvertes {
            return Ok(Some("L'animateur a passé ce fil en lecture seule."));
        }
        if !eleves_peuvent_ecrire(reglage_eleves(c, etab).await?, &d.fil.nature) {
            return Ok(Some(
                "Dans votre établissement, les élèves lisent ce fil sans y répondre.",
            ));
        }
    }
    Ok(None)
}

const SELECT_FIL: &str = "
    SELECT g.id, g.classe_id, c.libelle AS classe, g.nature, g.titre, u.display_name AS animateur, g.dernier_message_le,
           CASE WHEN e.sorti_le IS NOT NULL AND $4 THEN NULL ELSE
             (SELECT left(CASE WHEN x.retire_le IS NOT NULL THEN 'Message retiré' ELSE x.corps END, 120)
                FROM ent_msg_groupe_message x WHERE x.etablissement_id = $1 AND x.groupe_fil_id = g.id
               ORDER BY x.cree_le DESC, x.id DESC LIMIT 1) END AS extrait,
           CASE WHEN e.sorti_le IS NOT NULL AND $4 THEN 0 ELSE
             (SELECT count(*) FROM ent_msg_groupe_message x
               WHERE x.etablissement_id = $1 AND x.groupe_fil_id = g.id AND x.auteur_user_id <> $2 AND x.retire_le IS NULL
                 AND x.cree_le > COALESCE(e.lu_le, '1970-01-01'::timestamptz)) END AS non_lus,
           g.clos_le IS NOT NULL AS clos,
           COALESCE(e.muet, false) AS muet,
           (e.sorti_le IS NOT NULL AND $4) AS quitte,
           g.reponses_ouvertes,
           CASE WHEN $4 THEN 0 ELSE
             (SELECT count(*) FROM ent_msg_groupe_signalement s
                JOIN ent_msg_groupe_message x ON x.etablissement_id = s.etablissement_id AND x.id = s.message_id
               WHERE s.etablissement_id = $1 AND x.groupe_fil_id = g.id AND s.traite_le IS NULL) END AS signalements
      FROM ent_msg_groupe g
      JOIN ent_classe c ON c.etablissement_id = g.etablissement_id AND c.id = g.classe_id
      JOIN ent_user u ON u.id = g.animateur_user_id
      LEFT JOIN ent_msg_groupe_etat e ON e.etablissement_id = g.etablissement_id AND e.groupe_fil_id = g.id AND e.user_id = $2
     WHERE g.etablissement_id = $1";

/// Mes fils ; pour la direction et la vie scolaire, aussi ceux où un signalement attend.
const MES_FILS: &str = "
       AND ((NOT $4 AND g.animateur_user_id = $2)
            OR EXISTS (SELECT 1 FROM ent_msg_groupe_participants($1, g.classe_id, g.nature, $3) p
                        WHERE p.user_id = $2 AND p.est_eleve = $4)
            OR ($5 AND EXISTS (SELECT 1 FROM ent_msg_groupe_signalement s
                                 JOIN ent_msg_groupe_message x ON x.etablissement_id = s.etablissement_id AND x.id = s.message_id
                                WHERE s.etablissement_id = $1 AND x.groupe_fil_id = g.id AND s.traite_le IS NULL)))";

impl PgEnt {
    async fn groupe_tx(&self, etab: Uuid) -> Result<TenantTx<'_>, EntDbError> {
        TenantTx::begin(self.pool(), etab).await.map_err(db)
    }

    /// Mes fils de classe et de délégués, les plus récents d'abord.
    pub async fn groupe_fils_for_actor(
        &self,
        a: ActeurGroupe<'_>,
    ) -> Result<Vec<FilGroupe>, EntDbError> {
        let eleve = a.est_eleve()?;
        let mut tx = self.groupe_tx(a.etablissement_id).await?;
        let jour = jour_etab(&mut tx, a.etablissement_id).await?;
        let sql = format!("{SELECT_FIL} {MES_FILS} ORDER BY (g.clos_le IS NOT NULL), g.dernier_message_le DESC, g.id LIMIT 200");
        sqlx::query_as::<_, FilGroupe>(&sql)
            .bind(a.etablissement_id)
            .bind(a.user_id)
            .bind(jour)
            .bind(eleve)
            .bind(a.ouvre_partout())
            .fetch_all(&mut *tx)
            .await
            .map_err(db)
    }

    /// Le fil tel que le voit `a`, dont [`droits`] a déjà jugé l'accès.
    async fn groupe_fil_conn(
        &self,
        c: &mut PgConnection,
        a: ActeurGroupe<'_>,
        fil_id: Uuid,
    ) -> Result<FilGroupe, EntDbError> {
        let eleve = a.est_eleve()?;
        let jour = jour_etab(c, a.etablissement_id).await?;
        let sql = format!("{SELECT_FIL} AND g.id = $5");
        sqlx::query_as::<_, FilGroupe>(&sql)
            .bind(a.etablissement_id)
            .bind(a.user_id)
            .bind(jour)
            .bind(eleve)
            .bind(fil_id)
            .fetch_optional(c)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)
    }

    /// Classes pour lesquelles je peux ouvrir un fil (vide pour un élève).
    pub async fn groupe_classes_ouvrables_for_actor(
        &self,
        a: ActeurGroupe<'_>,
    ) -> Result<Vec<ClasseOuvrable>, EntDbError> {
        if a.est_eleve()? {
            return Ok(Vec::new());
        }
        let mut tx = self.groupe_tx(a.etablissement_id).await?;
        let jour = jour_etab(&mut tx, a.etablissement_id).await?;
        sqlx::query_as::<_, ClasseOuvrable>(
            "SELECT c.id AS classe_id, c.libelle,
                    (SELECT g.id FROM ent_msg_groupe g WHERE g.etablissement_id = $1 AND g.classe_id = c.id
                        AND g.nature = 'classe' AND g.clos_le IS NULL) AS fil_classe_id,
                    (SELECT g.id FROM ent_msg_groupe g WHERE g.etablissement_id = $1 AND g.classe_id = c.id
                        AND g.nature = 'delegues' AND g.clos_le IS NULL) AS fil_delegues_id,
                    (SELECT count(*) FROM ent_msg_groupe_participants($1, c.id, 'delegues', $3) p WHERE p.est_eleve) AS delegues
               FROM ent_classe c
               JOIN ent_annee_scolaire y ON y.etablissement_id = c.etablissement_id AND y.id = c.annee_id
              WHERE c.etablissement_id = $1 AND y.date_debut <= $3 AND y.date_fin >= $3
                AND ($4 OR EXISTS (SELECT 1 FROM ent_msg_groupe_participants($1, c.id, 'classe', $3) p
                                    WHERE p.user_id = $2 AND NOT p.est_eleve))
              ORDER BY c.libelle, c.id",
        )
        .bind(a.etablissement_id)
        .bind(a.user_id)
        .bind(jour)
        .bind(a.ouvre_partout())
        .fetch_all(&mut *tx)
        .await
        .map_err(db)
    }

    /// Ouvre le fil d'une classe (ou de ses délégués) avec un premier message. Un fil déjà ouvert est un conflit.
    pub async fn groupe_ouvrir_for_actor(
        &self,
        a: ActeurGroupe<'_>,
        cmd: OuvrirFilGroupe,
    ) -> Result<Uuid, EntDbError> {
        if a.est_eleve()? {
            return Err(interdit("seul un adulte ouvre un fil de classe"));
        }
        if !matches!(cmd.nature.as_str(), "classe" | "delegues") {
            return Err(invalide("nature de fil inconnue"));
        }
        let corps = corps_valide(&cmd.message)?;
        let ouvrables = self.groupe_classes_ouvrables_for_actor(a).await?;
        let classe = ouvrables
            .iter()
            .find(|c| c.classe_id == cmd.classe_id)
            .ok_or_else(introuvable)?;
        let titre = match cmd
            .titre
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
        {
            Some(t) if t.chars().count() > 120 => {
                return Err(invalide("titre trop long (120 caractères au plus)"))
            }
            Some(t) => t.to_string(),
            None if cmd.nature == "classe" => format!("Classe {}", classe.libelle),
            None => format!("Délégués {}", classe.libelle),
        };
        let id = Uuid::new_v4();
        let mut tx = self.groupe_tx(a.etablissement_id).await?;
        sqlx::query(
            "INSERT INTO ent_msg_groupe (id, etablissement_id, classe_id, nature, titre, animateur_user_id)
             VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(id)
        .bind(a.etablissement_id)
        .bind(cmd.classe_id)
        .bind(&cmd.nature)
        .bind(&titre)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => conflit("ce fil est déjà ouvert"),
            _ => db(e),
        })?;
        sqlx::query(
            "INSERT INTO ent_msg_groupe_message (id, etablissement_id, groupe_fil_id, auteur_user_id, corps)
             VALUES ($1,$2,$3,$4,$5)",
        )
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(id)
        .bind(a.user_id)
        .bind(&corps)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        poser_lu(&mut tx, a.etablissement_id, id, a.user_id).await?;
        tx.commit().await.map_err(db)?;
        self.groupe_prevenir_sans_echec(a.etablissement_id, id, a.user_id)
            .await;
        Ok(id)
    }

    pub async fn groupe_detail_for_actor(
        &self,
        a: ActeurGroupe<'_>,
        fil_id: Uuid,
    ) -> Result<DetailFilGroupe, EntDbError> {
        let mut tx = self.groupe_tx(a.etablissement_id).await?;
        let d = droits(&mut tx, a, fil_id).await?;
        let fil = self.groupe_fil_conn(&mut tx, a, fil_id).await?;
        let raison = raison_lecture_seule(&mut tx, a.etablissement_id, &d).await?;
        let jour = jour_etab(&mut tx, a.etablissement_id).await?;
        // Un élève voit les noms des adultes et des élèves du fil (sa classe), jamais plus.
        let participants = if d.quitte {
            Vec::new()
        } else {
            sqlx::query_as::<_, ParticipantGroupe>(
                "SELECT u.id AS user_id, u.display_name AS nom, bool_and(p.est_eleve) AS eleve,
                        (u.id = $5) AS animateur
                   FROM (SELECT user_id, est_eleve FROM ent_msg_groupe_participants($1, $2, $3, $4)
                         UNION SELECT $5, false) p
                   JOIN ent_user u ON u.id = p.user_id
                  GROUP BY u.id, u.display_name
                  ORDER BY bool_and(p.est_eleve), lower(u.display_name), u.id",
            )
            .bind(a.etablissement_id)
            .bind(d.fil.classe_id)
            .bind(&d.fil.nature)
            .bind(jour)
            .bind(d.fil.animateur_user_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?
        };
        Ok(DetailFilGroupe {
            fil,
            participants,
            peut_ecrire: raison.is_none(),
            raison_lecture_seule: raison,
            peut_moderer: d.adulte,
            peut_quitter: d.eleve,
            mention: crate::msg_m8::MENTION_FIL_ENCADRE,
        })
    }

    /// Messages, du plus ancien au plus récent ; `avant` pour remonter l'historique.
    pub async fn groupe_messages_for_actor(
        &self,
        a: ActeurGroupe<'_>,
        fil_id: Uuid,
        avant: Option<Uuid>,
    ) -> Result<Vec<MessageGroupe>, EntDbError> {
        let mut tx = self.groupe_tx(a.etablissement_id).await?;
        let d = droits(&mut tx, a, fil_id).await?;
        if d.quitte {
            return Err(interdit(
                "vous avez quitté ce fil : rejoignez-le pour le lire",
            ));
        }
        #[derive(FromRow)]
        struct L {
            id: Uuid,
            auteur: String,
            auteur_eleve: bool,
            auteur_user_id: Uuid,
            corps: String,
            cree_le: DateTime<Utc>,
            retire: bool,
            signale: bool,
            signalements: Option<Vec<String>>,
        }
        let mut l = sqlx::query_as::<_, L>(
            "SELECT x.id, u.display_name AS auteur, x.auteur_eleve, x.auteur_user_id, x.corps, x.cree_le,
                    x.retire_le IS NOT NULL AS retire,
                    EXISTS (SELECT 1 FROM ent_msg_groupe_signalement s
                             WHERE s.etablissement_id = $1 AND s.message_id = x.id) AS signale,
                    CASE WHEN $5 THEN NULL ELSE
                      (SELECT array_agg(s.motif ORDER BY s.cree_le) FROM ent_msg_groupe_signalement s
                        WHERE s.etablissement_id = $1 AND s.message_id = x.id AND s.traite_le IS NULL) END AS signalements
               FROM ent_msg_groupe_message x JOIN ent_user u ON u.id = x.auteur_user_id
              WHERE x.etablissement_id = $1 AND x.groupe_fil_id = $2
                AND ($3::uuid IS NULL OR (x.cree_le, x.id) <
                     (SELECT b.cree_le, b.id FROM ent_msg_groupe_message b
                       WHERE b.etablissement_id = $1 AND b.groupe_fil_id = $2 AND b.id = $3))
              ORDER BY x.cree_le DESC, x.id DESC LIMIT $4",
        )
        .bind(a.etablissement_id)
        .bind(fil_id)
        .bind(avant)
        .bind(60_i64)
        .bind(d.eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        l.reverse();
        Ok(l.into_iter()
            .map(|m| MessageGroupe {
                id: m.id,
                auteur: m.auteur,
                auteur_eleve: m.auteur_eleve,
                de_moi: m.auteur_user_id == a.user_id,
                corps: if m.retire && (d.eleve || !m.signale) {
                    String::new()
                } else {
                    m.corps
                },
                cree_le: m.cree_le,
                retire: m.retire,
                signalements: m.signalements.unwrap_or_default(),
            })
            .collect())
    }

    /// Écrit dans le fil. `id` choisi par le client : un nouvel essai ne double pas le message.
    pub async fn groupe_ecrire_for_actor(
        &self,
        a: ActeurGroupe<'_>,
        fil_id: Uuid,
        id: Option<Uuid>,
        corps: &str,
    ) -> Result<Uuid, EntDbError> {
        let corps = corps_valide(corps)?;
        let id = id.unwrap_or_else(Uuid::new_v4);
        self.refuser_si_restreint(a.etablissement_id, a.user_id, None, false)
            .await?;
        let mut tx = self.groupe_tx(a.etablissement_id).await?;
        let d = droits(&mut tx, a, fil_id).await?;
        if let Some(r) = raison_lecture_seule(&mut tx, a.etablissement_id, &d).await? {
            return Err(interdit(r));
        }
        let recents: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_msg_groupe_message
              WHERE etablissement_id = $1 AND auteur_user_id = $2 AND id <> $3 AND cree_le > now() - interval '1 hour'",
        )
        .bind(a.etablissement_id)
        .bind(a.user_id)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let plafond = if d.eleve {
            GROUPE_MESSAGES_PAR_HEURE_ELEVE
        } else {
            GROUPE_MESSAGES_PAR_HEURE_ADULTE
        };
        if recents >= plafond {
            return Err(conflit(
                "trop de messages en une heure : réessayez un peu plus tard",
            ));
        }
        let n = sqlx::query(
            "INSERT INTO ent_msg_groupe_message (id, etablissement_id, groupe_fil_id, auteur_user_id, auteur_eleve, corps)
             VALUES ($1,$2,$3,$4,$5,$6) ON CONFLICT (id) DO NOTHING",
        )
        .bind(id)
        .bind(a.etablissement_id)
        .bind(fil_id)
        .bind(a.user_id)
        .bind(d.eleve)
        .bind(&corps)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            // Rejeu : le même message, de la même personne, dans le même fil ; sinon l'identifiant est pris.
            let meme: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_msg_groupe_message
                  WHERE etablissement_id = $1 AND id = $2 AND groupe_fil_id = $3 AND auteur_user_id = $4)",
            )
            .bind(a.etablissement_id)
            .bind(id)
            .bind(fil_id)
            .bind(a.user_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            return if meme {
                Ok(id)
            } else {
                Err(conflit("identifiant de message déjà utilisé"))
            };
        }
        sqlx::query("UPDATE ent_msg_groupe SET dernier_message_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(a.etablissement_id)
            .bind(fil_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        poser_lu(&mut tx, a.etablissement_id, fil_id, a.user_id).await?;
        tx.commit().await.map_err(db)?;
        self.groupe_prevenir_sans_echec(a.etablissement_id, fil_id, a.user_id)
            .await;
        Ok(id)
    }

    pub async fn groupe_marquer_lu_for_actor(
        &self,
        a: ActeurGroupe<'_>,
        fil_id: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = self.groupe_tx(a.etablissement_id).await?;
        droits(&mut tx, a, fil_id).await?;
        poser_lu(&mut tx, a.etablissement_id, fil_id, a.user_id).await?;
        tx.commit().await.map_err(db)
    }

    /// Sourdine (tout participant).
    pub async fn groupe_muet_for_actor(
        &self,
        a: ActeurGroupe<'_>,
        fil_id: Uuid,
        muet: bool,
    ) -> Result<(), EntDbError> {
        let mut tx = self.groupe_tx(a.etablissement_id).await?;
        droits(&mut tx, a, fil_id).await?;
        sqlx::query(
            "INSERT INTO ent_msg_groupe_etat (etablissement_id, groupe_fil_id, user_id, muet) VALUES ($1,$2,$3,$4)
             ON CONFLICT (groupe_fil_id, user_id) DO UPDATE SET muet = EXCLUDED.muet",
        )
        .bind(a.etablissement_id)
        .bind(fil_id)
        .bind(a.user_id)
        .bind(muet)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// MSG-126 : l'élève quitte le fil, ou le rejoint.
    pub async fn groupe_quitter_for_actor(
        &self,
        a: ActeurGroupe<'_>,
        fil_id: Uuid,
        quitter: bool,
    ) -> Result<(), EntDbError> {
        if !a.est_eleve()? {
            return Err(interdit("seul un élève quitte un fil de classe"));
        }
        let mut tx = self.groupe_tx(a.etablissement_id).await?;
        droits(&mut tx, a, fil_id).await?;
        sqlx::query(
            "INSERT INTO ent_msg_groupe_etat (etablissement_id, groupe_fil_id, user_id, sorti_le)
             VALUES ($1,$2,$3, CASE WHEN $4 THEN now() END)
             ON CONFLICT (groupe_fil_id, user_id) DO UPDATE SET sorti_le = EXCLUDED.sorti_le",
        )
        .bind(a.etablissement_id)
        .bind(fil_id)
        .bind(a.user_id)
        .bind(quitter)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// L'animateur ou un adulte du fil passe le fil en lecture seule, ou rouvre les réponses.
    pub async fn groupe_reponses_for_actor(
        &self,
        a: ActeurGroupe<'_>,
        fil_id: Uuid,
        ouvertes: bool,
    ) -> Result<(), EntDbError> {
        let mut tx = self.groupe_tx(a.etablissement_id).await?;
        let d = droits(&mut tx, a, fil_id).await?;
        if !d.adulte {
            return Err(interdit("seul un adulte du fil règle les réponses"));
        }
        sqlx::query("UPDATE ent_msg_groupe SET reponses_ouvertes = $3 WHERE etablissement_id = $1 AND id = $2 AND clos_le IS NULL")
            .bind(a.etablissement_id)
            .bind(fil_id)
            .bind(ouvertes)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// Clôt le fil (il reste lisible ; un nouveau fil peut être ouvert) : l'animateur, la direction ou la vie scolaire.
    pub async fn groupe_clore_for_actor(
        &self,
        a: ActeurGroupe<'_>,
        fil_id: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = self.groupe_tx(a.etablissement_id).await?;
        let d = droits(&mut tx, a, fil_id).await?;
        if !d.adulte || (d.fil.animateur_user_id != a.user_id && !a.ouvre_partout()) {
            return Err(interdit(
                "seul l'animateur, la direction ou la vie scolaire clôt ce fil",
            ));
        }
        sqlx::query(
            "UPDATE ent_msg_groupe SET clos_le = now(), clos_par = $3
              WHERE etablissement_id = $1 AND id = $2 AND clos_le IS NULL",
        )
        .bind(a.etablissement_id)
        .bind(fil_id)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// Fil d'un message lisible par `a`, avec mes droits, l'auteur du message et s'il est élève.
    async fn groupe_message_conn(
        &self,
        c: &mut PgConnection,
        a: ActeurGroupe<'_>,
        message_id: Uuid,
    ) -> Result<(Droits, Uuid, bool), EntDbError> {
        a.est_eleve()?;
        let l: Option<(Uuid, Uuid, bool)> = sqlx::query_as(
            "SELECT groupe_fil_id, auteur_user_id, auteur_eleve FROM ent_msg_groupe_message WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(a.etablissement_id)
        .bind(message_id)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?;
        let (fil_id, auteur, auteur_eleve) = l.ok_or_else(introuvable)?;
        let d = droits(c, a, fil_id).await?;
        if d.quitte {
            return Err(introuvable());
        }
        Ok((d, auteur, auteur_eleve))
    }

    /// Retrait d'un message : son auteur, ou un adulte du fil. L'adulte qui retire le message d'un
    /// autre traite ses signalements ; personne ne traite ceux qui visent son propre message.
    pub async fn groupe_retirer_for_actor(
        &self,
        a: ActeurGroupe<'_>,
        message_id: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = self.groupe_tx(a.etablissement_id).await?;
        let (d, auteur, _) = self.groupe_message_conn(&mut tx, a, message_id).await?;
        if !d.adulte && auteur != a.user_id {
            return Err(interdit(
                "seul l'auteur ou un adulte du fil retire ce message",
            ));
        }
        sqlx::query(
            "UPDATE ent_msg_groupe_message SET retire_le = now(), retire_par = $3
              WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL",
        )
        .bind(a.etablissement_id)
        .bind(message_id)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if d.adulte && auteur != a.user_id {
            traiter_signalements(&mut tx, a, message_id).await?;
        }
        tx.commit().await.map_err(db)
    }

    /// Un participant signale le message d'un autre aux adultes du fil.
    pub async fn groupe_signaler_for_actor(
        &self,
        a: ActeurGroupe<'_>,
        message_id: Uuid,
        motif: &str,
    ) -> Result<(), EntDbError> {
        if !MOTIFS_SIGNALEMENT.contains(&motif) {
            return Err(invalide("motif de signalement inconnu"));
        }
        let mut tx = self.groupe_tx(a.etablissement_id).await?;
        let (d, auteur, auteur_eleve) = self.groupe_message_conn(&mut tx, a, message_id).await?;
        if auteur == a.user_id {
            return Err(invalide("on ne signale pas son propre message"));
        }
        let n = sqlx::query(
            "INSERT INTO ent_msg_groupe_signalement (id, etablissement_id, message_id, par_user_id, motif)
             VALUES ($1,$2,$3,$4,$5) ON CONFLICT (etablissement_id, message_id, par_user_id) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(message_id)
        .bind(a.user_id)
        .bind(motif)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        let jour = jour_etab(&mut tx, a.etablissement_id).await?;
        // Les adultes du fil et l'animateur sont avisés, même en sourdine : un signalement ne s'ignore pas. Jamais
        // l'auteur du message ; la direction et la vie scolaire le sont si l'auteur est un adulte ou si nul adulte ne reste.
        let mut adultes: Vec<Uuid> = sqlx::query_scalar(
            "SELECT p.user_id FROM (SELECT user_id FROM ent_msg_groupe_participants($1, $2, $3, $4) WHERE NOT est_eleve
                                    UNION SELECT $5) p
              WHERE p.user_id <> $6 AND ent_acces_ouvert(p.user_id, $1)",
        )
        .bind(a.etablissement_id)
        .bind(d.fil.classe_id)
        .bind(&d.fil.nature)
        .bind(jour)
        .bind(d.fil.animateur_user_id)
        .bind(auteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if !auteur_eleve || adultes.is_empty() {
            let relais: Vec<Uuid> = sqlx::query_scalar(
                "SELECT DISTINCT m.user_id FROM ent_membership m
                  WHERE m.etablissement_id = $1 AND m.role IN ('direction', 'cpe') AND m.user_id <> $2
                    AND ent_acces_ouvert(m.user_id, $1)",
            )
            .bind(a.etablissement_id)
            .bind(auteur)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            adultes.extend(relais);
            adultes.sort_unstable();
            adultes.dedup();
        }
        if n > 0 {
            for u in adultes.into_iter().filter(|u| *u != a.user_id) {
                avis(
                    &mut tx,
                    a.etablissement_id,
                    u,
                    "Message signalé",
                    "Un message d'un fil de classe vous a été signalé. Ouvrez ScolIA pour le lire.",
                    message_id,
                    format!("msg_groupe_signal:{message_id}:{u}"),
                )
                .await?;
            }
        }
        tx.commit().await.map_err(db)
    }

    /// Un adulte classe les signalements d'un message sans le retirer.
    pub async fn groupe_classer_signalements_for_actor(
        &self,
        a: ActeurGroupe<'_>,
        message_id: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = self.groupe_tx(a.etablissement_id).await?;
        let (d, auteur, _) = self.groupe_message_conn(&mut tx, a, message_id).await?;
        if !d.adulte {
            return Err(interdit("seul un adulte du fil classe un signalement"));
        }
        if auteur == a.user_id {
            return Err(interdit(
                "un autre adulte classe le signalement de votre message",
            ));
        }
        traiter_signalements(&mut tx, a, message_id).await?;
        tx.commit().await.map_err(db)
    }

    async fn groupe_prevenir_sans_echec(&self, etab: Uuid, fil_id: Uuid, auteur: Uuid) {
        if let Err(e) = self.groupe_prevenir(etab, fil_id, auteur).await {
            tracing::error!(canal = "messagerie", fil = %fil_id, error = %e, "avis de fil de classe non émis");
        }
    }

    /// Un avis par destinataire et par série de messages non lus.
    async fn groupe_prevenir(
        &self,
        etab: Uuid,
        fil_id: Uuid,
        auteur: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = self.groupe_tx(etab).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        let dest: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT d.user_id, n.id
               FROM (SELECT p.user_id FROM ent_msg_groupe g,
                            LATERAL ent_msg_groupe_participants($1, g.classe_id, g.nature, $4) p
                      WHERE g.etablissement_id = $1 AND g.id = $2
                     UNION SELECT animateur_user_id FROM ent_msg_groupe WHERE etablissement_id = $1 AND id = $2) d
               LEFT JOIN ent_msg_groupe_etat e ON e.etablissement_id = $1 AND e.groupe_fil_id = $2 AND e.user_id = d.user_id
               CROSS JOIN LATERAL (
                     SELECT x.id FROM ent_msg_groupe_message x
                      WHERE x.etablissement_id = $1 AND x.groupe_fil_id = $2 AND x.auteur_user_id <> d.user_id
                        AND x.retire_le IS NULL AND x.cree_le > COALESCE(e.lu_le, '1970-01-01'::timestamptz)
                      ORDER BY x.cree_le, x.id LIMIT 1) n
              WHERE d.user_id <> $3 AND NOT COALESCE(e.muet, false) AND e.sorti_le IS NULL AND ent_acces_ouvert(d.user_id, $1)",
        )
        .bind(etab)
        .bind(fil_id)
        .bind(auteur)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (user, premier) in dest {
            avis(
                &mut tx,
                etab,
                user,
                TITRE_AVIS,
                CORPS_AVIS,
                fil_id,
                format!("msg_groupe:{fil_id}:{user}:{premier}"),
            )
            .await?;
        }
        tx.commit().await.map_err(db)
    }

    /// Conservation : efface les messages de plus de [`GROUPE_CONSERVATION_JOURS`] jours, puis les fils clos devenus vides.
    pub async fn groupe_purger(
        &self,
        etab: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<usize, EntDbError> {
        let seuil = maintenant - chrono::Duration::days(i64::from(GROUPE_CONSERVATION_JOURS));
        let mut tx = self.groupe_tx(etab).await?;
        sqlx::query("SELECT set_config('ent.msg_groupe_purge', 'on', true)")
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let n = sqlx::query(
            "DELETE FROM ent_msg_groupe_message WHERE etablissement_id = $1 AND cree_le < $2",
        )
        .bind(etab)
        .bind(seuil)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        sqlx::query(
            "DELETE FROM ent_msg_groupe_etat e USING ent_msg_groupe g
              WHERE e.etablissement_id = $1 AND g.etablissement_id = $1 AND g.id = e.groupe_fil_id
                AND g.dernier_message_le < $2 AND g.clos_le IS NOT NULL",
        )
        .bind(etab)
        .bind(seuil)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "DELETE FROM ent_msg_groupe g
              WHERE g.etablissement_id = $1 AND g.dernier_message_le < $2 AND g.clos_le IS NOT NULL
                AND NOT EXISTS (SELECT 1 FROM ent_msg_groupe_message x WHERE x.etablissement_id = $1 AND x.groupe_fil_id = g.id)",
        )
        .bind(etab)
        .bind(seuil)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(n as usize)
    }
}

fn corps_valide(corps: &str) -> Result<String, EntDbError> {
    let c = corps.trim();
    if c.is_empty() {
        return Err(invalide("message vide"));
    }
    if c.chars().count() > GROUPE_CORPS_MAX {
        return Err(invalide("message trop long (4 000 caractères au plus)"));
    }
    Ok(c.to_string())
}

async fn poser_lu(
    c: &mut PgConnection,
    etab: Uuid,
    fil_id: Uuid,
    user: Uuid,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_msg_groupe_etat (etablissement_id, groupe_fil_id, user_id, lu_le) VALUES ($1,$2,$3, clock_timestamp())
         ON CONFLICT (groupe_fil_id, user_id) DO UPDATE SET lu_le = GREATEST(ent_msg_groupe_etat.lu_le, EXCLUDED.lu_le)",
    )
    .bind(etab)
    .bind(fil_id)
    .bind(user)
    .execute(&mut *c)
    .await
    .map_err(db)?;
    Ok(())
}

async fn traiter_signalements(
    c: &mut PgConnection,
    a: ActeurGroupe<'_>,
    message_id: Uuid,
) -> Result<(), EntDbError> {
    sqlx::query(
        "UPDATE ent_msg_groupe_signalement SET traite_le = now(), traite_par = $3
          WHERE etablissement_id = $1 AND message_id = $2 AND traite_le IS NULL",
    )
    .bind(a.etablissement_id)
    .bind(message_id)
    .bind(a.user_id)
    .execute(&mut *c)
    .await
    .map_err(db)?;
    Ok(())
}

async fn avis(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    user: Uuid,
    titre: &str,
    corps: &str,
    source: Uuid,
    cle: String,
) -> Result<(), EntDbError> {
    let evenement = {
        use sha2::{Digest, Sha256};
        let h = Sha256::digest(cle.as_bytes());
        Uuid::from_slice(&h[..16]).expect("16 octets")
    };
    crate::notifications::notifier_personne(
        tx,
        crate::notifications::EnvoiAPlanifier {
            etablissement_id: etab,
            user_id: user,
            kind: KIND_AVIS_GROUPE,
            titre,
            corps,
            eleve_id: None,
            notification_id: None,
            source_type: "systeme",
            source_id: source,
            cle_dedup: cle,
            droit_requis: None,
            regroupable: false,
            canaux_voulus: &["push"],
        },
        evenement,
        Utc::now(),
    )
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_eleves_ecrivent_selon_le_reglage_et_la_nature() {
        assert!(!eleves_peuvent_ecrire(EleveVersEleve::Non, "classe"));
        assert!(!eleves_peuvent_ecrire(EleveVersEleve::Non, "delegues"));
        assert!(eleves_peuvent_ecrire(EleveVersEleve::Delegues, "delegues"));
        assert!(!eleves_peuvent_ecrire(EleveVersEleve::Delegues, "classe"));
        assert!(eleves_peuvent_ecrire(EleveVersEleve::Classe, "classe"));
        assert!(eleves_peuvent_ecrire(EleveVersEleve::Classe, "delegues"));
    }

    /// Les réponses que décodent le web, Android et l'iPhone (`contrat/mobile/messagerie_classes/`) sont celles d'ici.
    #[test]
    fn les_fixtures_mobiles_ont_la_forme_du_serveur() {
        let uid = |s: &str| Uuid::parse_str(s).unwrap();
        let (f, m, e) = (
            uid("11111111-1111-4111-8111-111111111111"),
            uid("22222222-2222-4222-8222-222222222222"),
            uid("33333333-3333-4333-8333-333333333333"),
        );
        let le: DateTime<Utc> = "2026-12-26T08:25:00Z".parse().unwrap();
        let fil = FilGroupe {
            id: f,
            classe_id: e,
            classe: "4B".into(),
            nature: "classe".into(),
            titre: "Classe 4B".into(),
            animateur: "S. Rogue".into(),
            dernier_message_le: le,
            extrait: Some("Sortie de jeudi".into()),
            non_lus: 1,
            clos: false,
            muet: false,
            quitte: false,
            reponses_ouvertes: true,
            signalements: 2,
        };
        let detail = DetailFilGroupe {
            fil: fil.clone(),
            participants: vec![ParticipantGroupe {
                user_id: e,
                nom: "S. Rogue".into(),
                eleve: false,
                animateur: true,
            }],
            peut_ecrire: false,
            raison_lecture_seule: Some("Ce fil est clos : il reste lisible."),
            peut_moderer: true,
            peut_quitter: false,
            mention: crate::msg_m8::MENTION_FIL_ENCADRE,
        };
        let message = MessageGroupe {
            id: m,
            auteur: "Léa M.".into(),
            auteur_eleve: true,
            de_moi: false,
            corps: "Texte signalé".into(),
            cree_le: le,
            retire: true,
            signalements: vec!["moquerie".into()],
        };
        let classe = ClasseOuvrable {
            classe_id: e,
            libelle: "4B".into(),
            fil_classe_id: Some(f),
            fil_delegues_id: None,
            delegues: 2,
        };
        let calme = FilGroupe {
            extrait: None,
            signalements: 0,
            ..fil.clone()
        };
        for (cas, attendu) in [
            ("fils", serde_json::json!([fil, calme])),
            ("detail", serde_json::json!(detail)),
            ("messages", serde_json::json!([message])),
            ("ouvrables", serde_json::json!([classe])),
        ] {
            let p = format!(
                "{}/../../contrat/mobile/messagerie_classes/{cas}.json",
                env!("CARGO_MANIFEST_DIR")
            );
            let lu: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(&p).expect(&p)).unwrap();
            assert_eq!(lu["corps"], attendu, "fixture {cas}");
        }
    }
}
