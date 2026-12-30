//! Socle 35 inclusion, lot IN1 : droits, cercles, journal (`35_INCLUSION.md` §13.1, §20, §22 ; INC-100 à INC-106,
//! INC-270 ; R-INC11, R-INC14, R-INC29, R-INC34 ; CINC-32, CINC-38). Migration 6417.
//!
//! - **Gestionnaires** : la direction (`accompagnement.gerer`, D-069 : elle garde la gestion tant que les dossiers d'IN2
//!   n'existent pas) et les **référents inclusion** désignés par elle (INC-100, jamais par eux-mêmes).
//! - **Paramètres** de l'établissement (INC-101, 102, 106) : le mode du document est réservé à la direction.
//! - **Invités extérieurs** (INC-103, 104, CINC-32, CINC-38) : durée bornée, élèves désignés, révocation immédiate ;
//!   l'invité n'ouvre que ses élèves (`inclusion_invite_eleve_ouvrir`), chaque ouverture est tracée.
//! - **Journal des accès** (INC-270, R-INC11) : transactionnel et fail-closed, **sans aucun contenu** ; lecture réservée
//!   aux gestionnaires, elle-même tracée.
//! - **Lecture massive** (R-INC34) : au seuil, une alerte ; au double du seuil, blocage. Porte unique `inc_tracer_lecture`
//!   que les lots suivants (dossiers, mesures) empruntent (R-INC29).
//!
//! Aucune donnée médicale, aucun diagnostic, aucun libellé de dispositif dans ce lot.

use chrono::{DateTime, Duration, NaiveDate, Utc};
use ent_auth::{Action, Role};
use ent_events::{AggregateKind, MetierEventDraft};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::outbox::Publier;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus, texte_ligne};
use crate::sante_s2c::jour_etab;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const REFERENT_DESIGNE: &str = "inclusion.referent_designe";
    pub const REFERENT_RETIRE: &str = "inclusion.referent_retire";
    pub const INVITE_AJOUTE: &str = "inclusion.invite_ajoute";
    pub const INVITE_REVOQUE: &str = "inclusion.invite_revoque";
    pub const LECTURE_MASSIVE: &str = "inclusion.lecture_massive";
}

/// Seuil d'ouvertures de dossier par heure et par personne (R-INC34, S-2710 : 30 par heure comme la conception et l'IN0) : alerte au seuil, blocage au
/// double.
pub const SEUIL_LECTURE_MASSIVE: i64 = 30;
/// Durée maximale d'une invitation, en jours.
pub const DUREE_MAX_INVITATION: i64 = 366;
/// Élèves désignés au plus par invitation.
pub const ELEVES_MAX_PAR_INVITE: usize = 50;
/// Lignes du journal servies au plus par lecture.
pub const JOURNAL_LIMITE_MAX: i64 = 200;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Gest {
    Direction,
    Referent,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Parametres {
    pub mode_document: String,
    pub rappel_jours: i32,
    pub delai_convocation_jours: i32,
    pub organisation_aesh_code: Option<String>,
    pub organisation_aesh_libelle: Option<String>,
    /// 0 tant que l'établissement n'a rien réglé (valeurs par défaut).
    pub version: i32,
}

impl Parametres {
    fn defaut() -> Self {
        Self {
            mode_document: "scolia".into(),
            rappel_jours: 30,
            delai_convocation_jours: 15,
            organisation_aesh_code: None,
            organisation_aesh_libelle: None,
            version: 0,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModifierParametres {
    /// Version lue : une modification sur une version périmée est refusée.
    pub version_lue: i32,
    pub mode_document: String,
    pub rappel_jours: i32,
    pub delai_convocation_jours: i32,
    pub organisation_aesh_code: Option<String>,
    pub organisation_aesh_libelle: Option<String>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct ReferentVue {
    pub id: Uuid,
    pub agent_id: Uuid,
    pub nom: String,
    pub prenom: Option<String>,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub actif: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DesignerReferent {
    pub agent_id: Uuid,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelInvite {
    pub personne_id: Uuid,
    pub qualite: String,
    /// Premier jour (aujourd'hui par défaut) et dernier jour de l'invitation.
    pub du: Option<NaiveDate>,
    pub au: NaiveDate,
    pub eleves: Vec<Uuid>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct InviteVue {
    pub id: Uuid,
    pub personne_id: Uuid,
    pub nom: String,
    pub prenom: Option<String>,
    pub qualite: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub revoque_le: Option<DateTime<Utc>>,
    pub nb_eleves: i64,
    /// `active`, `a_venir`, `expiree` ou `revoquee`.
    #[sqlx(skip)]
    pub etat: &'static str,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct EleveInvite {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct LigneJournal {
    pub id: Uuid,
    pub le: DateTime<Utc>,
    pub acteur_user_id: Uuid,
    pub acteur_role: String,
    pub eleve_id: Option<Uuid>,
    pub objet: String,
    pub action: String,
    pub acteur_nom: Option<String>,
    /// Absent sans élève visé, ou pour un élève protégé que le lecteur ne doit pas connaître.
    pub eleve_nom: Option<String>,
}

fn etat_invite(
    du: NaiveDate,
    au: NaiveDate,
    revoque: Option<DateTime<Utc>>,
    jour: NaiveDate,
) -> &'static str {
    if revoque.is_some() {
        "revoquee"
    } else if jour < du {
        "a_venir"
    } else if jour > au {
        "expiree"
    } else {
        "active"
    }
}

pub(crate) async fn evenement(
    conn: &mut PgConnection,
    etab: Uuid,
    type_name: &str,
    id: Uuid,
    eleve_id: Option<Uuid>,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    conn.publier(MetierEventDraft {
        etablissement_id: etab,
        type_name: type_name.to_string(),
        aggregate: AggregateKind::Eleve,
        aggregate_id: id,
        eleve_id,
        // Enveloppe neutre (R-INC12) : l'identifiant seulement.
        payload: serde_json::json!({ "id": id }),
        actor_user_id: Some(acteur.to_string()),
    })
    .await?;
    Ok(())
}

/// Écrit une ligne du journal dans la transaction de l'acte : si elle échoue, l'acte échoue (fail-closed, R-INC11).
pub(crate) async fn inc_tracer(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
    role: &str,
    eleve: Option<Uuid>,
    objet: &str,
    action: &str,
) -> Result<(), EntDbError> {
    sqlx::query("INSERT INTO ent_inc_acces (id, etablissement_id, acteur_user_id, acteur_role, eleve_id, objet, action)
                 VALUES ($1, $2, $3, $4, $5, $6, $7)")
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(acteur)
        .bind(role)
        .bind(eleve)
        .bind(objet)
        .bind(action)
        .execute(conn)
        .await
        .map_err(db)?;
    Ok(())
}

/// Porte unique de toute lecture nominative du socle (R-INC29) : trace l'ouverture d'un dossier d'élève et applique la
/// protection contre la lecture massive (R-INC34). À appeler **avant** de servir la donnée, dans la même transaction.
pub(crate) async fn inc_tracer_lecture(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
    role: &str,
    eleve: Uuid,
    objet: &str,
) -> Result<(), EntDbError> {
    // Verrou par personne : deux lectures simultanées ne passent pas toutes deux sous le seuil.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 35))")
        .bind(format!("{etab}:{acteur}"))
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    let (n, alertee): (i64, bool) = sqlx::query_as(
        "SELECT count(DISTINCT eleve_id) FILTER (WHERE action = 'lire' AND objet IN ('dossier', 'mesure')),
                coalesce(bool_or(action = 'alerte'), false)
           FROM ent_inc_acces
          WHERE etablissement_id = $1 AND acteur_user_id = $2 AND le > now() - interval '1 hour'",
    )
    .bind(etab)
    .bind(acteur)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let deja: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_inc_acces WHERE etablissement_id = $1 AND acteur_user_id = $2 AND eleve_id = $3 AND action = 'lire' AND objet IN ('dossier', 'mesure') AND le > now() - interval '1 hour')")
        .bind(etab).bind(acteur).bind(eleve).fetch_one(&mut *conn).await.map_err(db)?;
    let n = if deja { n - 1 } else { n };
    if n >= 2 * SEUIL_LECTURE_MASSIVE {
        return Err(refus(RefusMetier::Conflit,
            "Trop de dossiers ouverts en une heure : l'accès est suspendu, adressez-vous au référent inclusion."));
    }
    if n + 1 >= SEUIL_LECTURE_MASSIVE && !alertee {
        inc_tracer(conn, etab, acteur, role, None, objet, "alerte").await?;
        evenement(
            conn,
            etab,
            types::LECTURE_MASSIVE,
            Uuid::new_v4(),
            None,
            acteur,
        )
        .await?;
    }
    inc_tracer(conn, etab, acteur, role, Some(eleve), objet, "lire").await
}

async fn delais(conn: &mut PgConnection, etab: Uuid) -> Result<(i32, i32), EntDbError> {
    let regle: Option<(i32, i32)> = sqlx::query_as(
        "SELECT rappel_jours, delai_convocation_jours FROM ent_inc_parametre WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    let d = Parametres::defaut();
    Ok(regle.unwrap_or((d.rappel_jours, d.delai_convocation_jours)))
}

/// Nombre de jours avant son échéance à partir duquel un dossier est rappelé au pilotage.
pub(crate) async fn rappel_jours(conn: &mut PgConnection, etab: Uuid) -> Result<i32, EntDbError> {
    Ok(delais(conn, etab).await?.0)
}

/// Préavis voulu entre la convocation et la réunion.
pub(crate) async fn delai_convocation_jours(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<i32, EntDbError> {
    Ok(delais(conn, etab).await?.1)
}

impl PgEnt {
    /// Direction (`accompagnement.gerer`) ou référent inclusion en fonction. Tout autre : interdit.
    pub(crate) async fn in1_gestionnaire(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Gest, EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(EntDbError::Forbidden);
        }
        if self
            .a_action_quelconque(etab, acteur, role, Action::AccompagnementGerer)
            .await?
        {
            return Ok(Gest::Direction);
        }
        let referent: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_inc_referent r
                              JOIN ent_agent a ON a.etablissement_id = r.etablissement_id AND a.id = r.agent_id
                              JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
                             WHERE r.etablissement_id = $1 AND r.au IS NULL AND a.fusionne_dans_agent_id IS NULL
                               AND p.user_id = $2)",
        )
        .bind(etab)
        .bind(acteur)
        .fetch_one(conn)
        .await
        .map_err(db)?;
        if referent {
            Ok(Gest::Referent)
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Le gestionnaire n'est jamais refusé en silence : on exige d'abord la gestion, puis la direction si l'acte l'exige.
    pub(crate) async fn in1_direction(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        match self.in1_gestionnaire(conn, etab, acteur, role).await? {
            Gest::Direction => Ok(()),
            Gest::Referent => Err(EntDbError::Forbidden),
        }
    }

    // ── Paramètres (INC-101, INC-102, INC-106) ──

    pub async fn inclusion_parametres_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Parametres, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        let p = sqlx::query_as::<_, Parametres>(
            "SELECT mode_document, rappel_jours, delai_convocation_jours, organisation_aesh_code, organisation_aesh_libelle, version
               FROM ent_inc_parametre WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .unwrap_or_else(Parametres::defaut);
        inc_tracer(&mut tx, etab, acteur, role, None, "parametre", "lire").await?;
        tx.commit().await.map_err(db)?;
        Ok(p)
    }

    pub async fn inclusion_parametres_modifier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        m: ModifierParametres,
    ) -> Result<Parametres, EntDbError> {
        if !matches!(m.mode_document.as_str(), "scolia" | "lpi") {
            return Err(refus(
                RefusMetier::Invalide,
                "Mode du document : scolia ou lpi.",
            ));
        }
        if !(1..=365).contains(&m.rappel_jours) || !(0..=90).contains(&m.delai_convocation_jours) {
            return Err(refus(
                RefusMetier::Invalide,
                "Rappel : 1 à 365 jours ; délai de convocation : 0 à 90 jours.",
            ));
        }
        let libelle = m
            .organisation_aesh_libelle
            .as_deref()
            .map(str::trim)
            .filter(|l| !l.is_empty());
        if let Some(c) = m.organisation_aesh_code.as_deref() {
            if !matches!(c, "pial" | "pas" | "autre") {
                return Err(refus(
                    RefusMetier::Invalide,
                    "Organisation des AESH : pial, pas ou autre.",
                ));
            }
        }
        if libelle.is_some() && m.organisation_aesh_code.is_none() {
            return Err(refus(
                RefusMetier::Invalide,
                "Un libellé d'organisation des AESH suppose son type.",
            ));
        }
        if libelle.is_some_and(|l| !texte_ligne(l, 1, 120)) {
            return Err(refus(
                RefusMetier::Invalide,
                "Libellé de l'organisation des AESH : 1 à 120 caractères, sur une ligne.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let gest = self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 3501))")
            .bind(etab.to_string())
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let actuel: Option<(String, i32)> = sqlx::query_as(
            "SELECT mode_document, version FROM ent_inc_parametre WHERE etablissement_id = $1 FOR UPDATE")
            .bind(etab).fetch_optional(&mut *tx).await.map_err(db)?;
        let (mode_actuel, version) = actuel.clone().unwrap_or(("scolia".into(), 0));
        if version != m.version_lue {
            return Err(refus(
                RefusMetier::Conflit,
                "Les réglages ont changé depuis votre lecture : relisez-les.",
            ));
        }
        // Le mode du document engage l'établissement : la direction seule le change (INC-101).
        if gest != Gest::Direction && m.mode_document != mode_actuel {
            return Err(EntDbError::Forbidden);
        }
        if actuel.is_some() {
            sqlx::query("UPDATE ent_inc_parametre SET mode_document = $2, rappel_jours = $3, delai_convocation_jours = $4,
                                organisation_aesh_code = $5, organisation_aesh_libelle = $6, version = version + 1,
                                modifie_le = now(), modifie_par = $7
                          WHERE etablissement_id = $1")
                .bind(etab).bind(&m.mode_document).bind(m.rappel_jours).bind(m.delai_convocation_jours)
                .bind(m.organisation_aesh_code.as_deref()).bind(libelle).bind(acteur)
                .execute(&mut *tx).await.map_err(db)?;
        } else {
            sqlx::query("INSERT INTO ent_inc_parametre (id, etablissement_id, mode_document, rappel_jours, delai_convocation_jours,
                                organisation_aesh_code, organisation_aesh_libelle, version, modifie_par)
                         VALUES ($1, $2, $3, $4, $5, $6, $7, 1, $8)")
                .bind(Uuid::new_v4()).bind(etab).bind(&m.mode_document).bind(m.rappel_jours).bind(m.delai_convocation_jours)
                .bind(m.organisation_aesh_code.as_deref()).bind(libelle).bind(acteur)
                .execute(&mut *tx).await.map_err(db)?;
        }
        inc_tracer(&mut tx, etab, acteur, role, None, "parametre", "modifier").await?;
        let p = sqlx::query_as::<_, Parametres>(
            "SELECT mode_document, rappel_jours, delai_convocation_jours, organisation_aesh_code, organisation_aesh_libelle, version
               FROM ent_inc_parametre WHERE etablissement_id = $1")
            .bind(etab).fetch_one(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(p)
    }

    // ── Référents (INC-100) ──

    pub async fn inclusion_referents_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<ReferentVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        let l = sqlx::query_as::<_, ReferentVue>(
            "SELECT r.id, r.agent_id, p.nom, p.prenom, r.du, r.au, (r.au IS NULL) AS actif
               FROM ent_inc_referent r
               JOIN ent_agent a ON a.etablissement_id = r.etablissement_id AND a.id = r.agent_id
               JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
              WHERE r.etablissement_id = $1
              ORDER BY (r.au IS NULL) DESC, p.nom, r.du DESC",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        inc_tracer(&mut tx, etab, acteur, role, None, "referent", "lister").await?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    /// La direction désigne un référent parmi les agents de l'établissement ; elle ne se désigne pas elle-même, et un
    /// référent ne désigne personne (INC-100).
    pub async fn inclusion_referent_designer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        d: DesignerReferent,
    ) -> Result<ReferentVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_direction(&mut tx, etab, acteur, role).await?;
        let agent: Option<(Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
            "SELECT p.user_id, a.fusionne_dans_agent_id FROM ent_agent a
               JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
              WHERE a.etablissement_id = $1 AND a.id = $2")
            .bind(etab).bind(d.agent_id).fetch_optional(&mut *tx).await.map_err(db)?;
        let (user, fusionne) = agent.ok_or_else(introuvable)?;
        if fusionne.is_some() {
            return Err(refus(
                RefusMetier::Conflit,
                "Cet agent a été fusionné dans un autre : désignez l'agent conservé.",
            ));
        }
        let user = user.ok_or(refus(
            RefusMetier::Invalide,
            "Le référent doit avoir un compte.",
        ))?;
        if user == acteur {
            return Err(refus(
                RefusMetier::Conflit,
                "On ne se désigne pas soi-même référent inclusion.",
            ));
        }
        let jour = jour_etab(&mut tx, etab).await?;
        let id = Uuid::new_v4();
        let insere = sqlx::query("INSERT INTO ent_inc_referent (id, etablissement_id, agent_id, du, designe_par) VALUES ($1, $2, $3, $4, $5)")
            .bind(id).bind(etab).bind(d.agent_id).bind(jour).bind(acteur).execute(&mut *tx).await;
        if let Err(e) = insere {
            return Err(match e.as_database_error().and_then(|x| x.constraint()) {
                Some("ent_inc_referent_actif_uq") => refus(
                    RefusMetier::Conflit,
                    "Cet agent est déjà référent inclusion.",
                ),
                _ => db(e),
            });
        }
        inc_tracer(&mut tx, etab, acteur, role, None, "referent", "creer").await?;
        evenement(&mut tx, etab, types::REFERENT_DESIGNE, id, None, acteur).await?;
        let v = sqlx::query_as::<_, ReferentVue>(
            "SELECT r.id, r.agent_id, p.nom, p.prenom, r.du, r.au, (r.au IS NULL) AS actif
               FROM ent_inc_referent r
               JOIN ent_agent a ON a.etablissement_id = r.etablissement_id AND a.id = r.agent_id
               JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
              WHERE r.etablissement_id = $1 AND r.id = $2")
            .bind(etab).bind(id).fetch_one(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Retrait daté d'un référent (la ligne reste) ; ses invitations restent, révocables par la direction.
    pub async fn inclusion_referent_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        referent_id: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_direction(&mut tx, etab, acteur, role).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        let n = sqlx::query(
            "UPDATE ent_inc_referent SET au = $3, retire_par = $4
                              WHERE etablissement_id = $1 AND id = $2 AND au IS NULL",
        )
        .bind(etab)
        .bind(referent_id)
        .bind(jour)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        inc_tracer(&mut tx, etab, acteur, role, None, "referent", "retirer").await?;
        evenement(
            &mut tx,
            etab,
            types::REFERENT_RETIRE,
            referent_id,
            None,
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ── Invités (INC-103, INC-104) ──

    pub async fn inclusion_invites_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<InviteVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        let mut l = sqlx::query_as::<_, InviteVue>(
            "SELECT i.id, i.personne_id, p.nom, p.prenom, i.qualite, i.du, i.au, i.revoque_le,
                    (SELECT count(*) FROM ent_inc_invite_eleve e WHERE e.etablissement_id = i.etablissement_id AND e.invite_id = i.id) AS nb_eleves
               FROM ent_inc_invite i
               JOIN ent_personne p ON p.etablissement_id = i.etablissement_id AND p.id = i.personne_id
              WHERE i.etablissement_id = $1
              ORDER BY i.cree_le DESC LIMIT 500",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for i in &mut l {
            i.etat = etat_invite(i.du, i.au, i.revoque_le, jour);
        }
        inc_tracer(&mut tx, etab, acteur, role, None, "invite", "lister").await?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    /// Invite un enseignant référent (ou autre) à voir **ses** élèves, pour une durée bornée.
    pub async fn inclusion_invite_creer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: NouvelInvite,
    ) -> Result<InviteVue, EntDbError> {
        if !matches!(n.qualite.as_str(), "enseignant_referent" | "autre") {
            return Err(refus(
                RefusMetier::Invalide,
                "Qualité de l'invité : enseignant_referent ou autre.",
            ));
        }
        let mut eleves = n.eleves.clone();
        eleves.sort();
        eleves.dedup();
        if eleves.is_empty() || eleves.len() > ELEVES_MAX_PAR_INVITE {
            return Err(refus(
                RefusMetier::Invalide,
                "Désignez entre 1 et 50 élèves.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        // Élève protégé : un tiers ne peut pas y donner accès à un intervenant.
        for e in &eleves {
            self.exiger_eleve_visible_conn(&mut tx, etab, acteur, role, *e)
                .await?;
        }
        let jour = jour_etab(&mut tx, etab).await?;
        let du = n.du.unwrap_or(jour);
        if du < jour {
            return Err(refus(
                RefusMetier::Invalide,
                "Une invitation ne commence pas dans le passé.",
            ));
        }
        if n.au < du || n.au > du + Duration::days(DUREE_MAX_INVITATION) {
            return Err(refus(
                RefusMetier::Invalide,
                "Durée de l'invitation : au plus une année.",
            ));
        }
        let user: Option<Option<Uuid>> = sqlx::query_scalar(
            "SELECT user_id FROM ent_personne WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(n.personne_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let user = user.ok_or_else(introuvable)?.ok_or(refus(
            RefusMetier::Invalide,
            "L'invité doit avoir un compte (identité fédérée ou compte invité).",
        ))?;
        if user == acteur {
            return Err(refus(RefusMetier::Conflit, "On ne s'invite pas soi-même."));
        }
        let existants: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_eleve WHERE etablissement_id = $1 AND id = ANY($2) AND status = 'actif'")
            .bind(etab).bind(&eleves).fetch_one(&mut *tx).await.map_err(db)?;
        if existants != eleves.len() as i64 {
            return Err(introuvable());
        }
        // Une invitation échue (non révoquée) ne bloque pas la suivante : elle est close ici, avec sa date.
        sqlx::query("UPDATE ent_inc_invite SET revoque_le = now(), revoque_par = $3 WHERE etablissement_id = $1 AND personne_id = $2
                        AND revoque_le IS NULL AND au < $4")
            .bind(etab).bind(n.personne_id).bind(acteur).bind(jour).execute(&mut *tx).await.map_err(db)?;
        let id = Uuid::new_v4();
        let insere = sqlx::query("INSERT INTO ent_inc_invite (id, etablissement_id, personne_id, qualite, du, au, invite_par)
                                  VALUES ($1, $2, $3, $4, $5, $6, $7)")
            .bind(id).bind(etab).bind(n.personne_id).bind(&n.qualite).bind(du).bind(n.au).bind(acteur)
            .execute(&mut *tx).await;
        if let Err(e) = insere {
            return Err(match e.as_database_error().and_then(|x| x.constraint()) {
                Some("ent_inc_invite_actif_uq") => refus(
                    RefusMetier::Conflit,
                    "Cette personne a déjà une invitation en cours : révoquez-la d'abord.",
                ),
                _ => db(e),
            });
        }
        for e in &eleves {
            sqlx::query("INSERT INTO ent_inc_invite_eleve (id, etablissement_id, invite_id, eleve_id) VALUES ($1, $2, $3, $4)")
                .bind(Uuid::new_v4()).bind(etab).bind(id).bind(e).execute(&mut *tx).await.map_err(db)?;
        }
        inc_tracer(&mut tx, etab, acteur, role, None, "invite", "creer").await?;
        evenement(&mut tx, etab, types::INVITE_AJOUTE, id, None, acteur).await?;
        let mut v = sqlx::query_as::<_, InviteVue>(
            "SELECT i.id, i.personne_id, p.nom, p.prenom, i.qualite, i.du, i.au, i.revoque_le, $3::bigint AS nb_eleves
               FROM ent_inc_invite i JOIN ent_personne p ON p.etablissement_id = i.etablissement_id AND p.id = i.personne_id
              WHERE i.etablissement_id = $1 AND i.id = $2")
            .bind(etab).bind(id).bind(eleves.len() as i64).fetch_one(&mut *tx).await.map_err(db)?;
        v.etat = etat_invite(v.du, v.au, v.revoque_le, jour);
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Révocation immédiate (INC-104, CINC-32) : la lecture suivante de l'invité est refusée.
    pub async fn inclusion_invite_revoquer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        invite_id: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        let n = sqlx::query(
            "UPDATE ent_inc_invite SET revoque_le = now(), revoque_par = $3
                              WHERE etablissement_id = $1 AND id = $2 AND revoque_le IS NULL",
        )
        .bind(etab)
        .bind(invite_id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        inc_tracer(&mut tx, etab, acteur, role, None, "invite", "revoquer").await?;
        evenement(
            &mut tx,
            etab,
            types::INVITE_REVOQUE,
            invite_id,
            None,
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Invitation active de l'acteur (compte rattaché à la personne invitée), sinon interdit. Les profils famille et
    /// élève ne sont jamais invités.
    async fn in1_invite_actif(
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jour: NaiveDate,
    ) -> Result<Uuid, EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(EntDbError::Forbidden);
        }
        sqlx::query_scalar(
            "SELECT i.id FROM ent_inc_invite i
               JOIN ent_personne p ON p.etablissement_id = i.etablissement_id AND p.id = i.personne_id
              WHERE i.etablissement_id = $1 AND p.user_id = $2 AND i.revoque_le IS NULL AND i.du <= $3 AND i.au >= $3
              LIMIT 1")
            .bind(etab).bind(acteur).bind(jour).fetch_optional(conn).await.map_err(db)?
            .ok_or(EntDbError::Forbidden)
    }

    /// Les élèves de l'invité (R-INC14) : ceux qui lui ont été désignés, rien d'autre.
    pub async fn inclusion_invite_mes_eleves_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<EleveInvite>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = jour_etab(&mut tx, etab).await?;
        let invite = Self::in1_invite_actif(&mut tx, etab, acteur, role, jour).await?;
        let l = sqlx::query_as::<_, EleveInvite>(
            "SELECT e.id AS eleve_id, e.nom, e.prenom, e.classe FROM ent_inc_invite_eleve x
               JOIN ent_eleve e ON e.etablissement_id = x.etablissement_id AND e.id = x.eleve_id
              WHERE x.etablissement_id = $1 AND x.invite_id = $2 ORDER BY e.nom, e.prenom",
        )
        .bind(etab)
        .bind(invite)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        inc_tracer(&mut tx, etab, acteur, role, None, "invite", "lister").await?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    /// Ouverture du dossier d'un élève par un invité : seulement ses élèves, tracée avant la lecture, sous la
    /// protection contre la lecture massive. Les dossiers eux-mêmes arrivent en IN2 par cette même porte.
    pub async fn inclusion_invite_eleve_ouvrir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<EleveInvite, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = jour_etab(&mut tx, etab).await?;
        let invite = Self::in1_invite_actif(&mut tx, etab, acteur, role, jour).await?;
        let e = sqlx::query_as::<_, EleveInvite>(
            "SELECT e.id AS eleve_id, e.nom, e.prenom, e.classe FROM ent_inc_invite_eleve x
               JOIN ent_eleve e ON e.etablissement_id = x.etablissement_id AND e.id = x.eleve_id
              WHERE x.etablissement_id = $1 AND x.invite_id = $2 AND x.eleve_id = $3 AND e.status = 'actif'")
            .bind(etab).bind(invite).bind(eleve_id).fetch_optional(&mut *tx).await.map_err(db)?
            .ok_or(EntDbError::Forbidden)?;
        inc_tracer_lecture(&mut tx, etab, acteur, role, eleve_id, "dossier").await?;
        tx.commit().await.map_err(db)?;
        Ok(e)
    }

    // ── Journal (INC-270) ──

    /// Journal des accès : qui, quand, quel acte, sur quel élève ; jamais de contenu. Sa lecture est elle-même tracée.
    pub async fn inclusion_journal_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Option<Uuid>,
        limite: Option<i64>,
    ) -> Result<Vec<LigneJournal>, EntDbError> {
        let limite = limite.unwrap_or(100).clamp(1, JOURNAL_LIMITE_MAX);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        if let Some(e) = eleve {
            let existe: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2)",
            )
            .bind(etab)
            .bind(e)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !existe {
                return Err(introuvable());
            }
        }
        let mut l = sqlx::query_as::<_, LigneJournal>(
            "SELECT a.id, a.le, a.acteur_user_id, a.acteur_role, a.eleve_id, a.objet, a.action,
                    (SELECT coalesce(nullif(u.display_name, ''), u.email) FROM ent_user u WHERE u.id = a.acteur_user_id) AS acteur_nom,
                    (SELECT concat_ws(' ', e.prenom, e.nom) FROM ent_eleve e
                      WHERE e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id) AS eleve_nom
               FROM ent_inc_acces a
              WHERE a.etablissement_id = $1 AND ($2::uuid IS NULL OR a.eleve_id = $2)
              ORDER BY a.le DESC, a.id LIMIT $3")
            .bind(etab).bind(eleve).bind(limite).fetch_all(&mut *tx).await.map_err(db)?;
        let ids: Vec<Uuid> = l.iter().filter_map(|x| x.eleve_id).collect();
        let caches = self
            .eleves_caches_au_tiers_conn(&mut tx, etab, acteur, role, &ids)
            .await?;
        for x in &mut l {
            if x.eleve_id.is_some_and(|e| caches.contains(&e)) {
                x.eleve_nom = None;
            }
        }
        inc_tracer(&mut tx, etab, acteur, role, eleve, "journal", "lire").await?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }
}

// ── Sonde d'accès du web (conception 35_INCLUSION_WEB_CONCEPTION.md §2.1) ──

/// Ce que l'appelant peut ouvrir dans l'inclusion : une aide à l'affichage (menu, accueil), **jamais** une autorité.
/// Chaque route reste juge et son refus se traite à l'écran. Ne concerne que l'appelant lui-même.
#[derive(Debug, Clone, Serialize)]
pub struct MesAcces {
    /// `droit` (`accompagnement.gerer`), `referent` (référent en fonction) ou rien.
    pub gestion: Option<&'static str>,
    /// Coordonnateur d'un dispositif UPE2A ouvert.
    pub coordonnateur_upe2a: bool,
    /// Affectation d'accompagnant en cours (une affectation future n'ouvre rien).
    pub accompagnant: bool,
    /// Pré-filtre : `amenagements.lire` avec une portée quelconque ; la route juge élève par élève.
    pub lecture_mesures: bool,
    /// Au moins un élève mineur dont l'appelant est titulaire de l'autorité parentale (lien communicant).
    pub famille: bool,
    /// Compte d'élève lié à un élève.
    pub eleve: bool,
    /// Intervenant invité : une invitation en cours.
    pub invite: bool,
}

impl PgEnt {
    /// Sonde `GET /inclusion/mes-acces` : mêmes règles que les routes, sans verrou, sans trace nominative (aucun élève lu).
    pub async fn inclusion_mes_acces_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<MesAcces, EntDbError> {
        let r = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let mut acces = MesAcces {
            gestion: None,
            coordonnateur_upe2a: false,
            accompagnant: false,
            lecture_mesures: false,
            famille: false,
            eleve: false,
            invite: false,
        };
        if r.is_staff() {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            acces.gestion = match self.in1_gestionnaire(&mut tx, etab, acteur, role).await {
                Ok(Gest::Direction) => Some("droit"),
                Ok(Gest::Referent) => Some("referent"),
                Err(EntDbError::Forbidden) => None,
                Err(e) => return Err(e),
            };
            acces.coordonnateur_upe2a =
                crate::inclusion_in8d::est_coordonnateur_upe2a(&mut tx, etab, acteur).await?;
            let jour = jour_etab(&mut tx, etab).await?;
            acces.accompagnant = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_inc_accompagnement a
                                  JOIN ent_agent g ON g.etablissement_id = a.etablissement_id AND g.id = a.agent_id
                                  JOIN ent_personne p ON p.etablissement_id = g.etablissement_id AND p.id = g.personne_id
                                 WHERE a.etablissement_id = $1 AND a.au IS NULL AND a.du <= $3 AND (a.fin_prevue IS NULL OR a.fin_prevue >= $3)
                                   AND g.fusionne_dans_agent_id IS NULL AND p.user_id = $2)")
                .bind(etab).bind(acteur).bind(jour).fetch_one(&mut *tx).await.map_err(db)?;
            acces.invite = match Self::in1_invite_actif(&mut tx, etab, acteur, role, jour).await {
                Ok(_) => true,
                Err(EntDbError::Forbidden) => false,
                Err(e) => return Err(e),
            };
            tx.commit().await.map_err(db)?;
            acces.lecture_mesures = self
                .a_action_quelconque(etab, acteur, role, Action::AmenagementsLire)
                .await?;
        }
        match r {
            Role::Parent => {
                for eleve in self.eleves_lies(etab, acteur).await? {
                    if self
                        .parent_titulaire_eleve_mineur(etab, acteur, eleve)
                        .await?
                    {
                        acces.famille = true;
                        break;
                    }
                }
            }
            Role::Eleve => acces.eleve = self.eleve_id_for_compte(etab, acteur).await?.is_some(),
            _ => {}
        }
        Ok(acces)
    }
}
