//! Socle 35 inclusion, lot IN3b : lecture, application et non-application des mesures
//! (`35_INCLUSION.md` §9.5 ; INC-164, 165, 167, 168, 169 ; R-INC23). Migration 6421.
//!
//! - **Accusé de lecture** (INC-164) : un membre du personnel qui a le droit de lire les aménagements de l'élève accuse
//!   lecture des mesures en vigueur ; le référent voit les versions sans aucune lecture (INC-167), à relancer après 7 jours.
//! - **Application** (INC-165) : « appliquée » ou « impossible aujourd'hui » (motif codé), facultatif, une note par mesure,
//!   élève, professeur et jour. Le référent n'en lit que l'**agrégat par mesure** : jamais de classement de professeurs (R-INC23).
//! - **Non-application** (INC-168, 169) : la famille (titulaire d'un élève mineur) ou l'élève signale une mesure non
//!   appliquée, sans nommer de professeur ; le référent répond par un code (corrigée, expliquée, sans suite).
//!
//! Aucune donnée médicale, aucun diagnostic. Événements à enveloppe neutre (identifiants seulement).

use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::{Action, Role};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::accompagnement::amenagement_du_catalogue;
use crate::inclusion_in1::{evenement, inc_tracer};
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::sante_s2c::jour_etab;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const MESURES_LUES: &str = "inclusion.mesures_lues";
    pub const NON_APPLICATION: &str = "inclusion.non_application";
    pub const NON_APPLICATION_TRAITEE: &str = "inclusion.non_application_traitee";
}

const MOTIFS: [&str; 4] = ["materiel", "temps", "absence_accompagnant", "autre"];
const REPONSES: [&str; 3] = ["corrigee", "expliquee", "sans_suite"];
/// Délai après lequel une version sans aucune lecture est à relancer (INC-164).
pub const RELANCE_JOURS: i64 = 7;
const OUVERTS_MAX: i64 = 10;

#[derive(Debug, Clone, Deserialize)]
pub struct AccuserLecture {
    pub eleve_id: Uuid,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NoterApplication {
    pub eleve_id: Uuid,
    pub code: String,
    /// `appliquee` ou `impossible`.
    pub statut: String,
    pub motif: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SignalerNonApplication {
    pub eleve_id: Uuid,
    pub code: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TraiterSignalement {
    pub reponse: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct MesureServie {
    pub code: String,
    pub libelle: String,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct VersionSansLecture {
    pub version_id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub en_vigueur_du: NaiveDate,
    pub jours: i32,
    pub a_relancer: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SyntheseApplication {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub code: String,
    pub libelle: String,
    pub appliquees: i64,
    pub impossibles: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SignalementVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub code: String,
    pub libelle: String,
    pub origine: String,
    pub signale_le: DateTime<Utc>,
}

/// Ce que la famille ou l'élève relit de ses propres signalements : la réponse codée, jamais un nom.
#[derive(Debug, Clone, Serialize)]
pub struct MonSignalement {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    /// Prénom de l'enfant concerné (une famille de plusieurs enfants doit savoir de qui il s'agit).
    pub prenom: String,
    pub signale_le: DateTime<Utc>,
    pub traite_le: Option<DateTime<Utc>>,
    pub reponse: Option<String>,
}

/// Un élève de mes classes qui a des mesures en vigueur (diffusées par un dossier d'inclusion), pour la liste du professeur.
#[derive(Debug, Clone, Serialize)]
pub struct EleveAmenage {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    /// Libellés du catalogue seulement : ni dispositif, ni piste, ni diagnostic.
    pub mesures: Vec<MesureServie>,
    /// J'ai accusé lecture de toutes les versions en vigueur de cet élève.
    pub lu: bool,
}

fn libelle(code: &str) -> String {
    amenagement_du_catalogue(code)
        .map(|a| a.libelle.to_string())
        .unwrap_or_else(|| code.to_string())
}

/// La mesure est actuellement diffusée à l'élève par un dossier en vigueur (IN3a).
async fn mesure_diffusee(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    code: &str,
) -> Result<(), EntDbError> {
    let ok: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_amenagement WHERE etablissement_id = $1 AND eleve_id = $2 AND code = $3
                           AND actif AND inc_version_id IS NOT NULL)")
        .bind(etab).bind(eleve).bind(code).fetch_one(conn).await.map_err(db)?;
    if ok {
        Ok(())
    } else {
        Err(introuvable())
    }
}

impl PgEnt {
    /// Le personnel qui lit les aménagements de cet élève (professeur de l'élève, vie scolaire, infirmerie…).
    pub(crate) async fn in3_personnel(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<(), EntDbError> {
        if self
            .staff_eleve(etab, acteur, role, Action::AmenagementsLire, eleve)
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Familles et élève, hors transaction : titulaire d'un élève mineur, ou l'élève lui-même.
    pub(crate) async fn in3_famille(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<&'static str, EntDbError> {
        match Role::parse(role) {
            Some(Role::Parent)
                if self
                    .parent_titulaire_eleve_mineur(etab, acteur, eleve)
                    .await? =>
            {
                Ok("famille")
            }
            Some(Role::Eleve) if self.eleve_id_for_compte(etab, acteur).await? == Some(eleve) => {
                Ok("eleve")
            }
            _ => Err(EntDbError::Forbidden),
        }
    }

    // ── Accusé de lecture (INC-164) ──

    /// Accuse lecture des mesures en vigueur de l'élève et les sert (sans dispositif, sans piste).
    pub async fn inclusion_mesures_accuser_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        a: AccuserLecture,
    ) -> Result<Vec<MesureServie>, EntDbError> {
        self.in3_personnel(etab, acteur, role, a.eleve_id).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Acte courant d'un professeur (toutes ses classes) : tracé, sans le seuil de lecture massive des dossiers.
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(a.eleve_id),
            "mesure",
            "lire",
        )
        .await?;
        let versions: Vec<Uuid> = sqlx::query_scalar(
            "SELECT v.id FROM ent_inc_version v JOIN ent_inc_dossier d ON d.etablissement_id = v.etablissement_id AND d.id = v.dossier_id
              WHERE v.etablissement_id = $1 AND d.eleve_id = $2 AND v.en_vigueur_du IS NOT NULL AND v.en_vigueur_au IS NULL")
            .bind(etab).bind(a.eleve_id).fetch_all(&mut *tx).await.map_err(db)?;
        if versions.is_empty() {
            return Err(introuvable());
        }
        for v in &versions {
            sqlx::query("INSERT INTO ent_inc_lecture_mesures (id, etablissement_id, version_id, user_id) VALUES ($1, $2, $3, $4)
                         ON CONFLICT (etablissement_id, version_id, user_id) DO NOTHING")
                .bind(Uuid::new_v4()).bind(etab).bind(v).bind(acteur).execute(&mut *tx).await.map_err(db)?;
        }
        evenement(
            &mut tx,
            etab,
            types::MESURES_LUES,
            versions[0],
            Some(a.eleve_id),
            acteur,
        )
        .await?;
        let codes: Vec<String> = sqlx::query_scalar(
            "SELECT code FROM ent_amenagement WHERE etablissement_id = $1 AND eleve_id = $2 AND actif AND inc_version_id IS NOT NULL ORDER BY code")
            .bind(etab).bind(a.eleve_id).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(codes
            .into_iter()
            .map(|code| MesureServie {
                libelle: libelle(&code),
                code,
            })
            .collect())
    }

    /// « Mes élèves à aménagement » : les élèves que l'acteur peut lire (`amenagements.lire`, selon sa portée) et qui ont une
    /// mesure en vigueur ; ceux dont je n'ai pas encore accusé lecture passent en premier. Ne sert pas les mesures détaillées
    /// d'un élève hors de ma portée ; la lecture est tracée par élève (comme les autres listes nominatives).
    pub async fn inclusion_mes_eleves_amenages_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<EleveAmenage>, EntDbError> {
        self.inclusion_amenages_parmi_for_actor(etab, acteur, role, None)
            .await
    }

    /// Même liste, restreinte aux élèves d'une feuille d'appel (INC-162) : seules ces lectures sont tracées.
    pub async fn inclusion_amenages_parmi_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        parmi: Option<&[Uuid]>,
    ) -> Result<Vec<EleveAmenage>, EntDbError> {
        if !self
            .a_action_quelconque(etab, acteur, role, Action::AmenagementsLire)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let limite = self
            .eleves_autorises(etab, acteur, role, Action::AmenagementsLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes: Vec<(Uuid, String, String, Option<String>, String, bool)> = sqlx::query_as(
            "SELECT a.eleve_id, e.nom, e.prenom, e.classe, a.code,
                    EXISTS (SELECT 1 FROM ent_inc_lecture_mesures l WHERE l.etablissement_id = a.etablissement_id
                               AND l.version_id = a.inc_version_id AND l.user_id = $2) AS lu
               FROM ent_amenagement a JOIN ent_eleve e ON e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id
              WHERE a.etablissement_id = $1 AND a.actif AND a.inc_version_id IS NOT NULL
                AND ($3::uuid[] IS NULL OR a.eleve_id = ANY($3))
              ORDER BY e.nom, e.prenom, a.eleve_id, a.code")
            .bind(etab).bind(acteur).bind(parmi).fetch_all(&mut *tx).await.map_err(db)?;
        let mut v: Vec<EleveAmenage> = Vec::new();
        for (eleve_id, nom, prenom, classe, code, lu) in lignes {
            if limite.as_ref().is_some_and(|ens| !ens.contains(&eleve_id)) {
                continue;
            }
            let m = MesureServie {
                libelle: libelle(&code),
                code,
            };
            match v.last_mut() {
                Some(e) if e.eleve_id == eleve_id => {
                    e.mesures.push(m);
                    e.lu &= lu;
                }
                _ => v.push(EleveAmenage {
                    eleve_id,
                    nom,
                    prenom,
                    classe,
                    mesures: vec![m],
                    lu,
                }),
            }
        }
        v.truncate(500);
        v.sort_by_key(|e| e.lu); // stable : les non lus d'abord, l'ordre alphabétique est conservé
        let vus: Vec<Uuid> = v.iter().map(|e| e.eleve_id).collect();
        Self::in2_tracer_lot(&mut tx, etab, acteur, role, &vus).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Versions en vigueur sans aucune lecture (INC-167) : le référent relance après 7 jours.
    pub async fn inclusion_mesures_non_lues_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<VersionSansLecture>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        let l: Vec<VersionSansLecture> = sqlx::query_as(
            "SELECT v.id AS version_id, d.eleve_id, e.nom, e.prenom, v.en_vigueur_du,
                    ($2::date - v.en_vigueur_du)::int AS jours, ($2::date - v.en_vigueur_du) >= $3 AS a_relancer
               FROM ent_inc_version v
               JOIN ent_inc_dossier d ON d.etablissement_id = v.etablissement_id AND d.id = v.dossier_id
               JOIN ent_eleve e ON e.etablissement_id = d.etablissement_id AND e.id = d.eleve_id
              WHERE v.etablissement_id = $1 AND v.en_vigueur_du IS NOT NULL AND v.en_vigueur_au IS NULL
                AND NOT EXISTS (SELECT 1 FROM ent_inc_lecture_mesures l WHERE l.etablissement_id = v.etablissement_id AND l.version_id = v.id)
              ORDER BY v.en_vigueur_du, e.nom, e.prenom LIMIT 200")
            .bind(etab).bind(jour).bind(RELANCE_JOURS as i32).fetch_all(&mut *tx).await.map_err(db)?;
        let vus: Vec<Uuid> = l.iter().map(|v| v.eleve_id).collect();
        Self::in2_tracer_lot(&mut tx, etab, acteur, role, &vus).await?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    // ── Application (INC-165) ──

    pub async fn inclusion_application_noter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: NoterApplication,
    ) -> Result<(), EntDbError> {
        match (n.statut.as_str(), n.motif.as_deref()) {
            ("appliquee", None) => {}
            ("impossible", Some(m)) if MOTIFS.contains(&m) => {}
            ("appliquee", Some(_)) => {
                return Err(refus(
                    RefusMetier::Invalide,
                    "Une mesure appliquée n'a pas de motif.",
                ))
            }
            ("impossible", _) => {
                return Err(refus(
                    RefusMetier::Invalide,
                    "Motif : materiel, temps, absence_accompagnant ou autre.",
                ))
            }
            _ => {
                return Err(refus(
                    RefusMetier::Invalide,
                    "Statut : appliquee ou impossible.",
                ))
            }
        }
        self.in3_personnel(etab, acteur, role, n.eleve_id).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        mesure_diffusee(&mut tx, etab, n.eleve_id, &n.code).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        let ins = sqlx::query("INSERT INTO ent_inc_application (id, etablissement_id, eleve_id, code, user_id, jour, statut, motif)
                               VALUES ($1, $2, $3, $4, $5, $6, $7, $8)")
            .bind(Uuid::new_v4()).bind(etab).bind(n.eleve_id).bind(&n.code).bind(acteur).bind(jour).bind(&n.statut).bind(&n.motif)
            .execute(&mut *tx).await;
        if let Err(sqlx::Error::Database(d)) = &ins {
            if d.is_unique_violation() {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Vous avez déjà noté cette mesure aujourd'hui pour cet élève.",
                ));
            }
        }
        ins.map_err(db)?;
        // R-INC23 : ni ligne de journal ni événement nominatif pour une note d'application ; la table garde la preuve datée.
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Agrégat par mesure sur 30 jours, pour le référent : aucun nom de professeur, aucun classement (R-INC23).
    pub async fn inclusion_application_synthese_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<SyntheseApplication>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        let l: Vec<(Uuid, String, String, String, i64, i64)> = sqlx::query_as(
            "SELECT a.eleve_id, e.nom, e.prenom, a.code,
                    count(*) FILTER (WHERE a.statut = 'appliquee'), count(*) FILTER (WHERE a.statut = 'impossible')
               FROM ent_inc_application a JOIN ent_eleve e ON e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id
              WHERE a.etablissement_id = $1 AND a.jour > ($2::date - 30)
              GROUP BY a.eleve_id, e.nom, e.prenom, a.code ORDER BY e.nom, e.prenom, a.code LIMIT 500")
            .bind(etab).bind(jour).fetch_all(&mut *tx).await.map_err(db)?;
        let vus: Vec<Uuid> = l.iter().map(|x| x.0).collect();
        Self::in2_tracer_lot(&mut tx, etab, acteur, role, &vus).await?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(eleve_id, nom, prenom, code, appliquees, impossibles)| SyntheseApplication {
                    eleve_id,
                    nom,
                    prenom,
                    libelle: libelle(&code),
                    code,
                    appliquees,
                    impossibles,
                },
            )
            .collect())
    }

    // ── Non-application signalée (INC-168, 169) ──

    pub async fn inclusion_non_application_signaler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        s: SignalerNonApplication,
    ) -> Result<Uuid, EntDbError> {
        let origine = self.in3_famille(etab, acteur, role, s.eleve_id).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        mesure_diffusee(&mut tx, etab, s.eleve_id, &s.code).await?;
        let ouverts: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_inc_signalement WHERE etablissement_id = $1 AND signale_par = $2 AND traite_le IS NULL")
            .bind(etab).bind(acteur).fetch_one(&mut *tx).await.map_err(db)?;
        if ouverts >= OUVERTS_MAX {
            return Err(refus(
                RefusMetier::Conflit,
                "Vous avez déjà plusieurs signalements en attente de réponse.",
            ));
        }
        let refuse: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_inc_signalement WHERE etablissement_id = $1 AND eleve_id = $2 AND code = $3
                               AND reponse = 'sans_suite' AND traite_le > now() - interval '7 days')")
            .bind(etab).bind(s.eleve_id).bind(&s.code).fetch_one(&mut *tx).await.map_err(db)?;
        if refuse {
            return Err(refus(RefusMetier::Conflit, "Ce signalement a été classé sans suite il y a moins de 7 jours : parlez-en au référent."));
        }
        let id = Uuid::new_v4();
        let ins = sqlx::query("INSERT INTO ent_inc_signalement (id, etablissement_id, eleve_id, code, signale_par, origine) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(id).bind(etab).bind(s.eleve_id).bind(&s.code).bind(acteur).bind(origine).execute(&mut *tx).await;
        if let Err(sqlx::Error::Database(d)) = &ins {
            if d.is_unique_violation() {
                return Err(refus(RefusMetier::Conflit, "Un signalement est déjà en attente de réponse pour cette mesure (le vôtre, ou celui de votre enfant ou de l'autre responsable)."));
            }
        }
        ins.map_err(db)?;
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(s.eleve_id),
            "mesure",
            "creer",
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            types::NON_APPLICATION,
            id,
            Some(s.eleve_id),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Les signalements du lecteur et leur réponse codée, tant qu'il reste titulaire d'un élève mineur (ou l'élève).
    pub async fn inclusion_mes_signalements_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<MonSignalement>, EntDbError> {
        if !matches!(Role::parse(role), Some(Role::Parent | Role::Eleve)) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, String, String, DateTime<Utc>, Option<DateTime<Utc>>, Option<String>)> = sqlx::query_as(
            "SELECT s.id, s.eleve_id, s.code, COALESCE(e.prenom, ''), s.signale_le, s.traite_le, s.reponse FROM ent_inc_signalement s
               LEFT JOIN ent_eleve e ON e.etablissement_id = s.etablissement_id AND e.id = s.eleve_id
              WHERE s.etablissement_id = $1 AND s.signale_par = $2 ORDER BY s.signale_le DESC LIMIT 50")
            .bind(etab).bind(acteur).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut permis: std::collections::HashMap<Uuid, bool> = std::collections::HashMap::new();
        let mut v = Vec::new();
        for (id, eleve, code, prenom, signale_le, traite_le, reponse) in l {
            let ok = match permis.get(&eleve) {
                Some(b) => *b,
                None => {
                    let b = self.in3_famille(etab, acteur, role, eleve).await.is_ok();
                    permis.insert(eleve, b);
                    b
                }
            };
            if ok {
                v.push(MonSignalement {
                    id,
                    libelle: libelle(&code),
                    code,
                    prenom,
                    signale_le,
                    traite_le,
                    reponse,
                });
            }
        }
        Ok(v)
    }

    /// Signalements en attente, pour le référent : l'élève, la mesure, l'origine ; jamais de professeur.
    pub async fn inclusion_signalements_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<SignalementVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        let l: Vec<(Uuid, Uuid, String, String, String, String, DateTime<Utc>)> = sqlx::query_as(
            "SELECT s.id, s.eleve_id, e.nom, e.prenom, s.code, s.origine, s.signale_le FROM ent_inc_signalement s
               JOIN ent_eleve e ON e.etablissement_id = s.etablissement_id AND e.id = s.eleve_id
              WHERE s.etablissement_id = $1 AND s.traite_le IS NULL ORDER BY s.signale_le LIMIT 200")
            .bind(etab).fetch_all(&mut *tx).await.map_err(db)?;
        let vus: Vec<Uuid> = l.iter().map(|x| x.1).collect();
        Self::in2_tracer_lot(&mut tx, etab, acteur, role, &vus).await?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, eleve_id, nom, prenom, code, origine, signale_le)| SignalementVue {
                    id,
                    eleve_id,
                    nom,
                    prenom,
                    libelle: libelle(&code),
                    code,
                    origine,
                    signale_le,
                },
            )
            .collect())
    }

    pub async fn inclusion_signalement_traiter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        t: TraiterSignalement,
    ) -> Result<(), EntDbError> {
        if !REPONSES.contains(&t.reponse.as_str()) {
            return Err(refus(
                RefusMetier::Invalide,
                "Réponse : corrigee, expliquee ou sans_suite.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        let eleve: Option<Uuid> = sqlx::query_scalar(
            "UPDATE ent_inc_signalement SET traite_le = now(), traite_par = $3, reponse = $4
              WHERE etablissement_id = $1 AND id = $2 AND traite_le IS NULL RETURNING eleve_id",
        )
        .bind(etab)
        .bind(id)
        .bind(acteur)
        .bind(&t.reponse)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let eleve = eleve.ok_or_else(introuvable)?;
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "mesure",
            "modifier",
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            types::NON_APPLICATION_TRAITEE,
            id,
            Some(eleve),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}
