//! Socle 35 inclusion, lot IN7b : tutorat — tuteur adulte ou pair, rencontres, clôture (`35_INCLUSION.md` §9.10 ;
//! INC-154, 155, 156). Migration 6426.
//!
//! - **Désigner un tuteur** (INC-154) : le référent, la direction, le **professeur principal** de l'élève ou la vie scolaire
//!   (CPE) désigne un tuteur : un agent **avec compte** (professeur, AED…) ou un **élève pair** (autre élève actif) ; pour un
//!   pair, l'**accord des familles des deux élèves** est attesté par la personne qui désigne (accord numérique des familles
//!   à venir). Un objectif court, sans diagnostic ; événement `inclusion.tuteur_designe`.
//! - **Rencontres** (INC-155) : le tuteur adulte, ou ceux qui gèrent, notent une rencontre (date, note courte facultative sans
//!   donnée sensible) ; ajout seul ; un tuteur pair n'écrit pas.
//! - **Clore** (INC-156) : ceux qui gèrent ; une seule fois.
//! - **Lectures** : « mes tutorats » du tuteur adulte, la fiche de l'élève pour ceux qui gèrent, et la famille de l'élève
//!   (nature, objectif, dates des rencontres, **jamais** l'identité du tuteur pair ni les notes).
//!
//! Pas une donnée de santé ; aucune donnée d'un élève pair n'est exposée à l'autre.

use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::{Action, Role};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::inclusion_in1::{evenement, inc_tracer, inc_tracer_lecture};
use crate::inclusion_in2::{eleve_actif, nomme_un_diagnostic};
use crate::inclusion_in7a::peut_agir;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::sante_s2c::jour_etab;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const TUTEUR_DESIGNE: &str = "inclusion.tuteur_designe";
}

const OBJECTIF_MAX: usize = 300;
const RENCONTRES_MAX: i64 = 200;

#[derive(Debug, Clone, Deserialize)]
pub struct DesignerTuteur {
    pub eleve_id: Uuid,
    /// Agent avec compte (tuteur adulte).
    pub agent_id: Option<Uuid>,
    /// Élève pair (tuteur pair) : exige l'accord attesté des deux familles.
    pub eleve_pair_id: Option<Uuid>,
    #[serde(default)]
    pub accord_famille_eleve: bool,
    #[serde(default)]
    pub accord_famille_pair: bool,
    pub objectif: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelleRencontre {
    pub le: NaiveDate,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TutoratVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    /// `adulte` ou `pair`.
    pub nature: String,
    pub tuteur_agent_id: Option<Uuid>,
    pub tuteur_eleve_id: Option<Uuid>,
    pub objectif: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub rencontres: i64,
    pub derniere_rencontre: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RencontreVue {
    pub id: Uuid,
    pub le: NaiveDate,
    pub note: Option<String>,
    pub cree_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MonTutore {
    pub tutorat_id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub objectif: String,
    pub du: NaiveDate,
    pub derniere_rencontre: Option<NaiveDate>,
}

/// Vue de la famille : jamais l'identité du tuteur pair, jamais les notes.
#[derive(Debug, Clone, Serialize)]
pub struct MonTutorat {
    pub nature: String,
    pub objectif: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub rencontres: Vec<NaiveDate>,
}

type LigneTutorat = (
    Uuid,
    Uuid,
    Option<Uuid>,
    Option<Uuid>,
    String,
    NaiveDate,
    Option<NaiveDate>,
    i64,
    Option<NaiveDate>,
);

const SQL_TUTORAT: &str = "SELECT t.id, t.eleve_id, t.tuteur_agent_id, t.tuteur_eleve_id, t.objectif, t.du, t.au,
        (SELECT count(*) FROM ent_inc_tutorat_rencontre r WHERE r.etablissement_id = t.etablissement_id AND r.tutorat_id = t.id),
        (SELECT max(r.le) FROM ent_inc_tutorat_rencontre r WHERE r.etablissement_id = t.etablissement_id AND r.tutorat_id = t.id)
   FROM ent_inc_tutorat t";

fn vue(l: LigneTutorat) -> TutoratVue {
    TutoratVue {
        id: l.0,
        eleve_id: l.1,
        nature: if l.3.is_some() { "pair" } else { "adulte" }.into(),
        tuteur_agent_id: l.2,
        tuteur_eleve_id: l.3,
        objectif: l.4,
        du: l.5,
        au: l.6,
        rencontres: l.7,
        derniere_rencontre: l.8,
    }
}

impl PgEnt {
    /// Gère le tutorat d'un élève : référent, direction, professeur principal, ou vie scolaire.
    async fn in7b_gere(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<bool, EntDbError> {
        if peut_agir(self, &mut *conn, etab, acteur, role, eleve).await? {
            return Ok(true);
        }
        // La vie scolaire : seulement pour les élèves de son périmètre de suivi.
        if matches!(Role::parse(role), Some(Role::Cpe)) {
            return self
                .staff_eleve(etab, acteur, role, Action::SuiviEleve, eleve)
                .await;
        }
        Ok(false)
    }

    /// Désigne un tuteur (INC-154) ; renvoie l'identifiant du tutorat.
    pub async fn inclusion_tutorat_designer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        d: DesignerTuteur,
    ) -> Result<Uuid, EntDbError> {
        let objectif = d.objectif.trim().to_string();
        if objectif.is_empty() || objectif.chars().count() > OBJECTIF_MAX {
            return Err(refus(
                RefusMetier::Invalide,
                "L'objectif tient en 300 caractères au plus.",
            ));
        }
        if nomme_un_diagnostic(&objectif) {
            return Err(refus(
                RefusMetier::Invalide,
                "Décrivez ce que le tutorat vise, sans nommer de trouble ni de diagnostic.",
            ));
        }
        if d.agent_id.is_some() == d.eleve_pair_id.is_some() {
            return Err(refus(
                RefusMetier::Invalide,
                "Désignez un tuteur adulte (agent) ou un élève pair, pas les deux.",
            ));
        }
        if d.eleve_pair_id.is_some() && !(d.accord_famille_eleve && d.accord_famille_pair) {
            return Err(refus(
                RefusMetier::Invalide,
                "Un tuteur pair exige l'accord des familles des deux élèves.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if !self
            .in7b_gere(&mut tx, etab, acteur, role, d.eleve_id)
            .await?
        {
            return Err(introuvable());
        }
        if d.eleve_pair_id.is_some() {
            // Tant que l'accord numérique des familles n'existe pas, l'attestation est réservée à la gestion.
            match self.in1_gestionnaire(&mut tx, etab, acteur, role).await {
                Ok(_) => {}
                Err(EntDbError::Forbidden) => {
                    return Err(refus(
                        RefusMetier::Invalide,
                        "Un tuteur pair se désigne par le référent ou la direction.",
                    ))
                }
                Err(e) => return Err(e),
            }
        }
        eleve_actif(&mut tx, etab, d.eleve_id).await?;
        if let Some(pair) = d.eleve_pair_id {
            if pair == d.eleve_id {
                return Err(refus(
                    RefusMetier::Invalide,
                    "Un élève ne se tutore pas lui-même.",
                ));
            }
            eleve_actif(&mut tx, etab, pair).await?;
            let croise: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_inc_tutorat WHERE etablissement_id = $1 AND eleve_id = $2 AND tuteur_eleve_id = $3 AND au IS NULL)")
                .bind(etab).bind(pair).bind(d.eleve_id).fetch_one(&mut *tx).await.map_err(db)?;
            if croise {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Ces deux élèves ne se tutorent pas l'un l'autre.",
                ));
            }
        }
        if let Some(agent) = d.agent_id {
            let ok: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_agent a JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
                                 WHERE a.etablissement_id = $1 AND a.id = $2 AND a.fusionne_dans_agent_id IS NULL AND p.user_id IS NOT NULL)")
                .bind(etab).bind(agent).fetch_one(&mut *tx).await.map_err(db)?;
            if !ok {
                return Err(refus(
                    RefusMetier::Invalide,
                    "Le tuteur adulte doit être un agent avec un compte.",
                ));
            }
        }
        let jour = jour_etab(&mut tx, etab).await?;
        let id = Uuid::new_v4();
        let ins = sqlx::query(
            "INSERT INTO ent_inc_tutorat (id, etablissement_id, eleve_id, tuteur_agent_id, tuteur_eleve_id, objectif, du, accord_le, accord_par, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, CASE WHEN $5::uuid IS NULL THEN NULL ELSE now() END, CASE WHEN $5::uuid IS NULL THEN NULL ELSE $8::uuid END, $8)")
            .bind(id).bind(etab).bind(d.eleve_id).bind(d.agent_id).bind(d.eleve_pair_id).bind(&objectif).bind(jour).bind(acteur)
            .execute(&mut *tx).await;
        if let Err(sqlx::Error::Database(e)) = &ins {
            if e.is_unique_violation() {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Ce tuteur suit déjà cet élève.",
                ));
            }
        }
        ins.map_err(db)?;
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(d.eleve_id),
            "dossier",
            "creer",
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            types::TUTEUR_DESIGNE,
            id,
            Some(d.eleve_id),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// (élève, clos, tuteur adulte est l'acteur) d'un tutorat, pour ceux qui gèrent ou le tuteur adulte ; sinon introuvable.
    async fn in7b_acces(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        gestion_seule: bool,
    ) -> Result<(Uuid, bool, bool), EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(EntDbError::Forbidden);
        }
        let (eleve, clos, tuteur_user): (Uuid, bool, Option<Uuid>) = sqlx::query_as(
            "SELECT t.eleve_id, t.au IS NOT NULL,
                    (SELECT p.user_id FROM ent_agent a JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
                      WHERE a.etablissement_id = t.etablissement_id AND a.id = t.tuteur_agent_id AND a.fusionne_dans_agent_id IS NULL)
               FROM ent_inc_tutorat t WHERE t.etablissement_id = $1 AND t.id = $2 FOR SHARE OF t")
            .bind(etab).bind(id).fetch_optional(&mut *conn).await.map_err(db)?.ok_or_else(introuvable)?;
        let est_tuteur = tuteur_user == Some(acteur);
        self.exiger_eleve_visible_conn(conn, etab, acteur, role, eleve)
            .await?;
        if self.in7b_gere(conn, etab, acteur, role, eleve).await? || (!gestion_seule && est_tuteur)
        {
            Ok((eleve, clos, est_tuteur))
        } else {
            Err(introuvable())
        }
    }

    /// Note une rencontre (INC-155).
    pub async fn inclusion_tutorat_rencontre_noter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        n: NouvelleRencontre,
    ) -> Result<Uuid, EntDbError> {
        let note = match n.note.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(t) if t.chars().count() <= 300 => Some(t.to_string()),
            Some(_) => {
                return Err(refus(
                    RefusMetier::Invalide,
                    "La note tient en 300 caractères au plus.",
                ))
            }
        };
        if note.as_deref().is_some_and(nomme_un_diagnostic) {
            return Err(refus(
                RefusMetier::Invalide,
                "Notez ce qui a été fait, sans donnée sensible ni diagnostic.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, clos, _) = self
            .in7b_acces(&mut tx, etab, acteur, role, id, false)
            .await?;
        let jour = jour_etab(&mut tx, etab).await?;
        if clos {
            return Err(refus(RefusMetier::Conflit, "Ce tutorat est clos."));
        }
        eleve_actif(&mut tx, etab, eleve).await?;
        let du: NaiveDate = sqlx::query_scalar(
            "SELECT du FROM ent_inc_tutorat WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if n.le > jour || n.le < du {
            return Err(refus(
                RefusMetier::Invalide,
                "La rencontre a eu lieu depuis le début du tutorat et au plus tard aujourd'hui.",
            ));
        }
        let nb: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_inc_tutorat_rencontre WHERE etablissement_id = $1 AND tutorat_id = $2")
            .bind(etab).bind(id).fetch_one(&mut *tx).await.map_err(db)?;
        if nb >= RENCONTRES_MAX {
            return Err(refus(
                RefusMetier::Conflit,
                "Deux cents rencontres au plus par tutorat.",
            ));
        }
        let rid = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_inc_tutorat_rencontre (id, etablissement_id, tutorat_id, le, note, cree_par) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(rid).bind(etab).bind(id).bind(n.le).bind(note).bind(acteur).execute(&mut *tx).await.map_err(db)?;
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "dossier",
            "modifier",
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(rid)
    }

    /// Clôt un tutorat (INC-156), une fois.
    pub async fn inclusion_tutorat_clore_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, _, _) = self
            .in7b_acces(&mut tx, etab, acteur, role, id, true)
            .await?;
        let jour = jour_etab(&mut tx, etab).await?;
        let n = sqlx::query("UPDATE ent_inc_tutorat SET au = GREATEST($3::date, du) WHERE etablissement_id = $1 AND id = $2 AND au IS NULL")
            .bind(etab).bind(id).bind(jour).execute(&mut *tx).await.map_err(db)?.rows_affected();
        if n == 0 {
            return Err(refus(RefusMetier::Conflit, "Ce tutorat est déjà clos."));
        }
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "dossier",
            "modifier",
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Les tutorats d'un élève (ouverts et clos), pour ceux qui gèrent.
    pub async fn inclusion_tutorats_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Vec<TutoratVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if !self.in7b_gere(&mut tx, etab, acteur, role, eleve).await? {
            return Err(introuvable());
        }
        let l: Vec<LigneTutorat> = sqlx::query_as(&format!("{SQL_TUTORAT} WHERE t.etablissement_id = $1 AND t.eleve_id = $2 ORDER BY t.du DESC, t.cree_le DESC LIMIT 50"))
            .bind(etab).bind(eleve).fetch_all(&mut *tx).await.map_err(db)?;
        inc_tracer_lecture(&mut tx, etab, acteur, role, eleve, "dossier").await?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(vue).collect())
    }

    /// Les rencontres d'un tutorat : ceux qui gèrent et le tuteur adulte.
    pub async fn inclusion_tutorat_rencontres_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<Vec<RencontreVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, _, _) = self
            .in7b_acces(&mut tx, etab, acteur, role, id, false)
            .await?;
        let l: Vec<(Uuid, NaiveDate, Option<String>, DateTime<Utc>)> = sqlx::query_as(
            "SELECT id, le, note, cree_le FROM ent_inc_tutorat_rencontre WHERE etablissement_id = $1 AND tutorat_id = $2 ORDER BY le DESC, cree_le DESC LIMIT 200")
            .bind(etab).bind(id).fetch_all(&mut *tx).await.map_err(db)?;
        inc_tracer_lecture(&mut tx, etab, acteur, role, eleve, "dossier").await?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, le, note, cree_le)| RencontreVue {
                id,
                le,
                note,
                cree_le,
            })
            .collect())
    }

    /// Mes élèves tutorés (tuteur adulte) : tutorats ouverts.
    pub async fn inclusion_mes_tutores_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<MonTutore>, EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, String, String, String, NaiveDate, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT t.id, t.eleve_id, e.nom, e.prenom, t.objectif, t.du,
                    (SELECT max(r.le) FROM ent_inc_tutorat_rencontre r WHERE r.etablissement_id = t.etablissement_id AND r.tutorat_id = t.id)
               FROM ent_inc_tutorat t
               JOIN ent_agent a ON a.etablissement_id = t.etablissement_id AND a.id = t.tuteur_agent_id AND a.fusionne_dans_agent_id IS NULL
               JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
               JOIN ent_eleve e ON e.etablissement_id = t.etablissement_id AND e.id = t.eleve_id AND e.status = 'actif'
              WHERE t.etablissement_id = $1 AND t.au IS NULL AND p.user_id = $2
              ORDER BY e.nom, e.prenom LIMIT 100")
            .bind(etab).bind(acteur).fetch_all(&mut *tx).await.map_err(db)?;
        let ids: Vec<Uuid> = l.iter().map(|x| x.1).collect();
        let caches = self
            .eleves_caches_au_tiers_conn(&mut tx, etab, acteur, role, &ids)
            .await?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .filter(|x| !caches.contains(&x.1))
            .map(
                |(tutorat_id, eleve_id, nom, prenom, objectif, du, derniere_rencontre)| MonTutore {
                    tutorat_id,
                    eleve_id,
                    nom,
                    prenom,
                    objectif,
                    du,
                    derniere_rencontre,
                },
            )
            .collect())
    }

    /// Le tutorat de l'élève vu de la famille (titulaire d'un élève mineur) ou de l'élève.
    pub async fn inclusion_mon_tutorat_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Vec<MonTutorat>, EntDbError> {
        self.in3_famille(etab, acteur, role, eleve).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, bool, String, NaiveDate, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT id, tuteur_eleve_id IS NOT NULL, objectif, du, au FROM ent_inc_tutorat
              WHERE etablissement_id = $1 AND eleve_id = $2 ORDER BY du DESC, cree_le DESC LIMIT 20")
            .bind(etab).bind(eleve).fetch_all(&mut *tx).await.map_err(db)?;
        let mut v = Vec::with_capacity(l.len());
        for (id, pair, objectif, du, au) in l {
            let rencontres: Vec<NaiveDate> = sqlx::query_scalar(
                "SELECT le FROM ent_inc_tutorat_rencontre WHERE etablissement_id = $1 AND tutorat_id = $2 ORDER BY le DESC LIMIT 50")
                .bind(etab).bind(id).fetch_all(&mut *tx).await.map_err(db)?;
            v.push(MonTutorat {
                nature: if pair { "pair" } else { "adulte" }.into(),
                objectif,
                du,
                au,
                rencontres,
            });
        }
        inc_tracer(&mut tx, etab, acteur, role, Some(eleve), "dossier", "lire").await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }
}
