//! Socle 35 inclusion, lot IN5a : réunions (équipe éducative, ESS, suivi) — planification, convocés, présences, relevé de
//! décisions codé, compte rendu scellé, diffusion (`35_INCLUSION.md` §9.7 ; INC-200, 201, 204 à 209). Migration 6423.
//!
//! - **Planifier** (INC-200) : le référent ou la direction, pour un élève : nature, jour, heure, lieu ; reporter (au plus
//!   5 fois), annuler avec un motif codé (INC-208).
//! - **Convoquer** (INC-201) : chaque convoqué l'est **pour soi** : famille (titulaire d'un élève mineur), élève, agent avec
//!   compte, ou intervenant extérieur sans compte. Il est prévenu dans l'ENT (et par courriel ou push selon ses préférences).
//! - **Tenir** (INC-204, 205) : présences puis **relevé de décisions codé** (mesure ajoutée ou retirée, demande MDPH,
//!   orientation) ; le relevé ne modifie pas les mesures : elles passent par une version signée (IN2b).
//! - **Compte rendu** (INC-206) : texte libre scellé, compléments ajoutés, jamais modifié ; avertissement doux si le texte
//!   semble nommer un trouble. Lu par le référent seulement.
//! - **Diffuser** (INC-207) : une fois, le relevé **codé** (jamais le compte rendu) devient lisible des convoqués.
//! - **Historique** (INC-209) : réunions d'un élève, pour le référent.
//!
//! Aucune donnée médicale dans les décisions. Événements à enveloppe neutre (identifiants seulement).

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use ent_auth::Role;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::accompagnement::amenagement_du_catalogue;
use crate::inclusion_in1::{evenement, inc_tracer};
use crate::inclusion_in2::nomme_un_diagnostic;
use crate::notif_modules::{notifier_comptes, Avis};
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::sante_s2c::jour_etab;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const PLANIFIEE: &str = "inclusion.reunion_planifiee";
    pub const CONVOCATION: &str = "inclusion.convocation";
    pub const REPORTEE: &str = "inclusion.reunion_reportee";
    pub const ANNULEE: &str = "inclusion.reunion_annulee";
    pub const TENUE: &str = "inclusion.reunion_tenue";
    pub const RELEVE_DIFFUSE: &str = "inclusion.releve_diffuse";
}

const T_CR: &str = "ent_inc_reunion_compte_rendu";
const NATURES: [&str; 4] = ["equipe_educative", "ess", "suivi", "bilan"];
const QUALITES: [&str; 10] = [
    "famille",
    "eleve",
    "enseignant_referent",
    "professeur",
    "aesh",
    "cpe",
    "infirmiere",
    "psychologue",
    "direction",
    "autre",
];
const MOTIFS_ANNULATION: [&str; 4] = ["indisponibilite", "famille_absente", "sans_objet", "autre"];
const DECISIONS: [&str; 5] = [
    "mesure_ajoutee",
    "mesure_retiree",
    "demande_mdph",
    "orientation",
    "autre",
];
const PARTICIPANTS_MAX: i64 = 30;
const DECISIONS_MAX: usize = 20;
pub const COMPTE_RENDU_MAX: usize = 4000;

#[derive(Debug, Clone, Deserialize)]
pub struct PlanifierReunion {
    pub eleve_id: Uuid,
    pub nature: String,
    pub jour: NaiveDate,
    pub heure: Option<NaiveTime>,
    pub lieu: Option<String>,
    pub dossier_id: Option<Uuid>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReporterReunion {
    pub jour: NaiveDate,
    pub heure: Option<NaiveTime>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AnnulerReunion {
    pub motif: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AjouterConvoque {
    pub qualite: String,
    /// Agent avec compte (qualités du personnel).
    pub agent_id: Option<Uuid>,
    /// Compte de la famille (titulaire d'un élève mineur) ou de l'élève.
    pub user_id: Option<Uuid>,
    /// Intervenant extérieur sans compte (enseignant référent, par exemple).
    pub nom_externe: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PresenceSaisie {
    pub participant_id: Uuid,
    pub present: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DecisionSaisie {
    pub decision: String,
    pub mesure_code: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TenirReunion {
    #[serde(default)]
    pub presences: Vec<PresenceSaisie>,
    #[serde(default)]
    pub decisions: Vec<DecisionSaisie>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouveauCompteRendu {
    pub texte: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DecisionVue {
    pub decision: String,
    pub mesure_code: Option<String>,
    pub mesure_libelle: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Convocable {
    pub user_id: Uuid,
    /// `famille` ou `eleve`.
    pub qualite: String,
    pub libelle: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ConvoqueVue {
    pub id: Uuid,
    pub qualite: String,
    /// Nom du convoqué (agent, intervenant extérieur, responsable ou élève), pour distinguer deux responsables.
    pub libelle: Option<String>,
    pub present: Option<bool>,
    /// Responsable ou élève qui n'a plus le droit d'être convoqué (autorité retirée, majorité) ; jugé à la lecture.
    pub droit_perdu: bool,
    #[serde(skip)]
    pub user_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReunionVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub nature: String,
    pub jour: NaiveDate,
    pub heure: Option<NaiveTime>,
    pub lieu: Option<String>,
    pub statut: String,
    pub annulee_motif: Option<String>,
    pub reports: i16,
    pub diffuse_le: Option<DateTime<Utc>>,
    /// Délai de convocation de l'établissement (jours) quand la date choisie ne le laisse pas ; renseigné à la
    /// planification et au report, pour avertir sans bloquer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preavis_court: Option<i32>,
    pub convoques: Vec<ConvoqueVue>,
    pub decisions: Vec<DecisionVue>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CompteRenduVue {
    pub id: Uuid,
    pub le: DateTime<Utc>,
    pub texte: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CompteRenduAjoute {
    pub id: Uuid,
    /// Le texte ressemble à un diagnostic : avertissement doux, rien n'est refusé.
    pub avertissement: bool,
}

/// Ce que lit un convoqué : la convocation et, une fois diffusé, le relevé codé (jamais le compte rendu).
#[derive(Debug, Clone, Serialize)]
pub struct MaConvocation {
    pub reunion_id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub nature: String,
    pub jour: NaiveDate,
    pub heure: Option<NaiveTime>,
    pub lieu: Option<String>,
    pub statut: String,
    pub qualite: String,
    pub releve: Option<Vec<DecisionVue>>,
    /// Texte générique validé de la convocation dans la langue demandée (INC-237), pour la famille et l'élève seulement ;
    /// absent sans modèle validé : l'appli garde alors la langue de l'établissement. Jamais de donnée d'élève dedans.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub modele_traduit: Option<crate::inclusion_in8d::ModeleVue>,
}

#[derive(Debug, sqlx::FromRow)]
struct Ligne {
    id: Uuid,
    eleve_id: Uuid,
    nom: String,
    prenom: String,
    nature: String,
    jour: NaiveDate,
    heure: Option<NaiveTime>,
    lieu: Option<String>,
    statut: String,
    annulee_motif: Option<String>,
    reports: i16,
    diffuse_le: Option<DateTime<Utc>>,
}

fn libelle_mesure(code: &str) -> String {
    amenagement_du_catalogue(code)
        .map(|a| a.libelle.to_string())
        .unwrap_or_else(|| code.to_string())
}

async fn decisions_de(
    conn: &mut PgConnection,
    etab: Uuid,
    ids: &[Uuid],
) -> Result<std::collections::HashMap<Uuid, Vec<DecisionVue>>, EntDbError> {
    let l: Vec<(Uuid, String, Option<String>)> = sqlx::query_as(
        "SELECT reunion_id, decision, mesure_code FROM ent_inc_reunion_decision
          WHERE etablissement_id = $1 AND reunion_id = ANY($2) ORDER BY decision, mesure_code",
    )
    .bind(etab)
    .bind(ids)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    let mut m: std::collections::HashMap<Uuid, Vec<DecisionVue>> = std::collections::HashMap::new();
    for (r, decision, mesure_code) in l {
        let mesure_libelle = mesure_code.as_deref().map(libelle_mesure);
        m.entry(r).or_default().push(DecisionVue {
            decision,
            mesure_code,
            mesure_libelle,
        });
    }
    Ok(m)
}

/// Réunions (d'un élève ou une seule) avec leurs convoqués et décisions, pour le référent.
async fn charger(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Option<Uuid>,
    id: Option<Uuid>,
) -> Result<Vec<ReunionVue>, EntDbError> {
    let lignes: Vec<Ligne> = sqlx::query_as(
        "SELECT r.id, r.eleve_id, e.nom, e.prenom, r.nature, r.jour, r.heure, r.lieu, r.statut, r.annulee_motif, r.reports, r.diffuse_le
           FROM ent_inc_reunion r JOIN ent_eleve e ON e.etablissement_id = r.etablissement_id AND e.id = r.eleve_id
          WHERE r.etablissement_id = $1 AND ($2::uuid IS NULL OR r.eleve_id = $2) AND ($3::uuid IS NULL OR r.id = $3)
          ORDER BY r.jour DESC, r.cree_le DESC LIMIT 200")
        .bind(etab).bind(eleve).bind(id).fetch_all(&mut *conn).await.map_err(db)?;
    let ids: Vec<Uuid> = lignes.iter().map(|l| l.id).collect();
    let conv: Vec<(Uuid, Uuid, String, Option<String>, Option<bool>, Option<Uuid>)> = sqlx::query_as(
        "SELECT p.reunion_id, p.id, p.qualite,
                coalesce(pe.nom || ' ' || coalesce(pe.prenom, ''), p.nom_externe,
                         (SELECT concat_ws(' ', pu.prenom, pu.nom) FROM ent_personne pu
                           WHERE pu.etablissement_id = p.etablissement_id AND pu.user_id = p.user_id LIMIT 1),
                         (SELECT coalesce(nullif(u.display_name, ''), u.email) FROM ent_user u WHERE u.id = p.user_id)),
                p.present, p.user_id
           FROM ent_inc_reunion_participant p
           LEFT JOIN ent_agent g ON g.etablissement_id = p.etablissement_id AND g.id = p.agent_id
           LEFT JOIN ent_personne pe ON pe.etablissement_id = g.etablissement_id AND pe.id = g.personne_id
          WHERE p.etablissement_id = $1 AND p.reunion_id = ANY($2) AND p.retire_le IS NULL ORDER BY p.convoque_le, p.id")
        .bind(etab).bind(&ids).fetch_all(&mut *conn).await.map_err(db)?;
    let mut convoques: std::collections::HashMap<Uuid, Vec<ConvoqueVue>> =
        std::collections::HashMap::new();
    for (r, id, qualite, libelle, present, user_id) in conv {
        convoques.entry(r).or_default().push(ConvoqueVue {
            id,
            qualite,
            libelle,
            present,
            droit_perdu: false,
            user_id,
        });
    }
    let mut decisions = decisions_de(conn, etab, &ids).await?;
    Ok(lignes
        .into_iter()
        .map(|l| ReunionVue {
            preavis_court: None,
            convoques: convoques.remove(&l.id).unwrap_or_default(),
            decisions: decisions.remove(&l.id).unwrap_or_default(),
            id: l.id,
            eleve_id: l.eleve_id,
            nom: l.nom,
            prenom: l.prenom,
            nature: l.nature,
            jour: l.jour,
            heure: l.heure,
            lieu: l.lieu,
            statut: l.statut,
            annulee_motif: l.annulee_motif,
            reports: l.reports,
            diffuse_le: l.diffuse_le,
        })
        .collect())
}

/// Verrouille une réunion et renvoie `(élève, statut, jour)`.
async fn verrouiller(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<(Uuid, String, NaiveDate), EntDbError> {
    sqlx::query_as("SELECT eleve_id, statut, jour FROM ent_inc_reunion WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
        .bind(etab).bind(id).fetch_optional(conn).await.map_err(db)?.ok_or_else(introuvable)
}

fn lieu_propre(l: &Option<String>) -> Result<Option<String>, EntDbError> {
    match l.as_deref().map(str::trim) {
        None | Some("") => Ok(None),
        Some(s) if s.chars().count() <= 120 => Ok(Some(s.to_string())),
        Some(_) => Err(refus(
            RefusMetier::Invalide,
            "Le lieu tient en 120 caractères au plus.",
        )),
    }
}

/// Le délai de convocation réglé, si la réunion du `prevu` ne le laisse pas à compter d'`aujourdhui`.
async fn preavis_court(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    aujourdhui: NaiveDate,
    prevu: NaiveDate,
) -> Result<Option<i32>, EntDbError> {
    let delai = crate::inclusion_in1::delai_convocation_jours(conn, etab).await?;
    Ok((prevu < aujourdhui + chrono::Duration::days(delai.into())).then_some(delai))
}

impl PgEnt {
    // ── Planifier, reporter, annuler (INC-200, 208) ──

    pub async fn inclusion_reunion_planifier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        p: PlanifierReunion,
    ) -> Result<ReunionVue, EntDbError> {
        if !NATURES.contains(&p.nature.as_str()) {
            return Err(refus(
                RefusMetier::Invalide,
                "Nature : equipe_educative, ess, suivi ou bilan.",
            ));
        }
        let lieu = lieu_propre(&p.lieu)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        // Élève protégé : un tiers, même gestionnaire, ne planifie ni ne lit rien à son sujet.
        self.exiger_eleve_visible_conn(&mut tx, etab, acteur, role, p.eleve_id)
            .await?;
        let actif: Option<String> = sqlx::query_scalar(
            "SELECT status FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(p.eleve_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if actif.as_deref() != Some("actif") {
            return Err(introuvable());
        }
        if let Some(d) = p.dossier_id {
            let ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_inc_dossier WHERE etablissement_id = $1 AND id = $2 AND eleve_id = $3)")
                .bind(etab).bind(d).bind(p.eleve_id).fetch_one(&mut *tx).await.map_err(db)?;
            if !ok {
                return Err(introuvable());
            }
        }
        let jour = jour_etab(&mut tx, etab).await?;
        if p.jour < jour || p.jour > jour + chrono::Duration::days(366) {
            return Err(refus(
                RefusMetier::Invalide,
                "La réunion se planifie entre aujourd'hui et dans un an.",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_inc_reunion (id, etablissement_id, eleve_id, dossier_id, nature, jour, heure, lieu, cree_par)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)")
            .bind(id).bind(etab).bind(p.eleve_id).bind(p.dossier_id).bind(&p.nature).bind(p.jour).bind(p.heure).bind(&lieu).bind(acteur)
            .execute(&mut *tx).await.map_err(db)?;
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(p.eleve_id),
            "reunion",
            "creer",
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            types::PLANIFIEE,
            id,
            Some(p.eleve_id),
            acteur,
        )
        .await?;
        let mut v = charger(&mut tx, etab, None, Some(id))
            .await?
            .pop()
            .ok_or_else(introuvable)?;
        v.preavis_court = preavis_court(&mut tx, etab, jour, p.jour).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn inclusion_reunion_reporter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        r: ReporterReunion,
    ) -> Result<ReunionVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        let (eleve, statut, _) = verrouiller(&mut tx, etab, id).await?;
        self.exiger_eleve_visible_conn(&mut tx, etab, acteur, role, eleve)
            .await?;
        if statut != "planifiee" {
            return Err(refus(
                RefusMetier::Conflit,
                "Seule une réunion planifiée se reporte.",
            ));
        }
        let jour = jour_etab(&mut tx, etab).await?;
        if r.jour < jour || r.jour > jour + chrono::Duration::days(366) {
            return Err(refus(
                RefusMetier::Invalide,
                "Le report tient entre aujourd'hui et dans un an.",
            ));
        }
        let n = sqlx::query(
            "UPDATE ent_inc_reunion SET jour = $3, heure = $4, reports = reports + 1
                              WHERE etablissement_id = $1 AND id = $2 AND reports < 5",
        )
        .bind(etab)
        .bind(id)
        .bind(r.jour)
        .bind(r.heure)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(refus(RefusMetier::Conflit, "Cette réunion a déjà été reportée cinq fois : annulez-la et planifiez-en une autre."));
        }
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "reunion",
            "modifier",
        )
        .await?;
        evenement(&mut tx, etab, types::REPORTEE, id, Some(eleve), acteur).await?;
        let mut v = charger(&mut tx, etab, None, Some(id))
            .await?
            .pop()
            .ok_or_else(introuvable)?;
        v.preavis_court = preavis_court(&mut tx, etab, jour, r.jour).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn inclusion_reunion_annuler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        a: AnnulerReunion,
    ) -> Result<(), EntDbError> {
        if !MOTIFS_ANNULATION.contains(&a.motif.as_str()) {
            return Err(refus(
                RefusMetier::Invalide,
                "Motif : indisponibilite, famille_absente, sans_objet ou autre.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        let (eleve, statut, _) = verrouiller(&mut tx, etab, id).await?;
        self.exiger_eleve_visible_conn(&mut tx, etab, acteur, role, eleve)
            .await?;
        if statut != "planifiee" {
            return Err(refus(
                RefusMetier::Conflit,
                "Seule une réunion planifiée s'annule.",
            ));
        }
        sqlx::query("UPDATE ent_inc_reunion SET statut = 'annulee', annulee_motif = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).bind(&a.motif).execute(&mut *tx).await.map_err(db)?;
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "reunion",
            "modifier",
        )
        .await?;
        evenement(&mut tx, etab, types::ANNULEE, id, Some(eleve), acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ── Convoqués (INC-201) ──

    /// Comptes de la famille et de l'élève qu'on peut convoquer : les écrans ne connaissent pas ces identifiants.
    /// Mêmes règles que la convocation (titulaire de l'autorité parentale d'un élève mineur, ou l'élève).
    pub async fn inclusion_reunion_convocables_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<Vec<Convocable>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        let (eleve, _, _) = verrouiller(&mut tx, etab, id).await?;
        // Élève protégé : les noms de ses responsables restent fermés aux tiers.
        self.exiger_eleve_visible_conn(&mut tx, etab, acteur, role, eleve)
            .await?;
        let l: Vec<(Uuid, String, Option<String>)> = sqlx::query_as(
            "SELECT c.user_id, c.qualite,
                    coalesce((SELECT nullif(concat_ws(' ', p.prenom, p.nom), '') FROM ent_personne p
                               WHERE p.etablissement_id = $1 AND p.user_id = c.user_id LIMIT 1),
                             (SELECT coalesce(nullif(u.display_name, ''), u.email) FROM ent_user u WHERE u.id = c.user_id))
               FROM (SELECT DISTINCT user_id, 'famille' AS qualite FROM ent_eleve_lien_famille
                      WHERE etablissement_id = $1 AND eleve_id = $2 AND autorite_parentale
                     UNION
                     SELECT user_id, 'eleve' FROM ent_eleve_compte WHERE etablissement_id = $1 AND eleve_id = $2) c
              ORDER BY c.qualite, 3")
            .bind(etab).bind(eleve).fetch_all(&mut *tx).await.map_err(db)?;
        inc_tracer(&mut tx, etab, acteur, role, Some(eleve), "reunion", "lire").await?;
        tx.commit().await.map_err(db)?;
        let mut v = Vec::new();
        for (user_id, qualite, nom) in l {
            let permis = if qualite == "famille" {
                self.parent_titulaire_eleve_mineur(etab, user_id, eleve)
                    .await?
            } else {
                self.eleve_id_for_compte(etab, user_id).await? == Some(eleve)
            };
            if permis {
                let libelle = match nom.filter(|n| !n.is_empty()) {
                    Some(n) => n,
                    None if qualite == "eleve" => "L'élève".to_string(),
                    None => "Responsable légal".to_string(),
                };
                v.push(Convocable {
                    user_id,
                    qualite,
                    libelle,
                });
            }
        }
        Ok(v)
    }

    pub async fn inclusion_reunion_convoquer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        c: AjouterConvoque,
    ) -> Result<ReunionVue, EntDbError> {
        if !QUALITES.contains(&c.qualite.as_str()) {
            return Err(refus(
                RefusMetier::Invalide,
                "Qualité du convoqué inconnue.",
            ));
        }
        let personnel_ou_externe = !matches!(c.qualite.as_str(), "famille" | "eleve");
        let nom_externe = c
            .nom_externe
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let bien_forme = if personnel_ou_externe {
            c.user_id.is_none() && (c.agent_id.is_some() != nom_externe.is_some())
        } else {
            c.user_id.is_some() && c.agent_id.is_none() && nom_externe.is_none()
        };
        if !bien_forme || nom_externe.as_ref().is_some_and(|n| n.chars().count() > 80) {
            return Err(refus(RefusMetier::Invalide, "Famille et élève : un compte ; les autres : un agent avec compte ou le nom d'un intervenant extérieur."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        let (eleve, statut, _) = verrouiller(&mut tx, etab, id).await?;
        self.exiger_eleve_visible_conn(&mut tx, etab, acteur, role, eleve)
            .await?;
        if statut != "planifiee" {
            return Err(refus(
                RefusMetier::Conflit,
                "On ne convoque que pour une réunion planifiée.",
            ));
        }
        // Famille et élève : l'autorité est vérifiée au moment de la convocation et relue à la lecture.
        if let Some(u) = c.user_id {
            let ok = if c.qualite == "famille" {
                self.parent_titulaire_eleve_mineur(etab, u, eleve).await?
            } else {
                self.eleve_id_for_compte(etab, u).await? == Some(eleve)
            };
            if !ok {
                return Err(refus(RefusMetier::Invalide, "Ce compte n'est pas celui d'un titulaire de l'autorité parentale d'un élève mineur, ni celui de l'élève."));
            }
        }
        if let Some(a) = c.agent_id {
            let agent: Option<(Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
                "SELECT p.user_id, g.fusionne_dans_agent_id FROM ent_agent g
                   JOIN ent_personne p ON p.etablissement_id = g.etablissement_id AND p.id = g.personne_id
                  WHERE g.etablissement_id = $1 AND g.id = $2")
                .bind(etab).bind(a).fetch_optional(&mut *tx).await.map_err(db)?;
            let (user, fusionne) = agent.ok_or_else(introuvable)?;
            if fusionne.is_some() || user.is_none() {
                return Err(refus(
                    RefusMetier::Invalide,
                    "L'agent convoqué doit avoir un compte et ne pas avoir été fusionné.",
                ));
            }
        }
        let n: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_inc_reunion_participant WHERE etablissement_id = $1 AND reunion_id = $2 AND retire_le IS NULL")
            .bind(etab).bind(id).fetch_one(&mut *tx).await.map_err(db)?;
        if n >= PARTICIPANTS_MAX {
            return Err(refus(
                RefusMetier::Conflit,
                "Trente convoqués au plus par réunion.",
            ));
        }
        let pid = Uuid::new_v4();
        let ins = sqlx::query("INSERT INTO ent_inc_reunion_participant (id, etablissement_id, reunion_id, qualite, agent_id, user_id, nom_externe, cree_par)
                               VALUES ($1, $2, $3, $4, $5, $6, $7, $8)")
            .bind(pid).bind(etab).bind(id).bind(&c.qualite).bind(c.agent_id).bind(c.user_id).bind(&nom_externe).bind(acteur)
            .execute(&mut *tx).await;
        if let Err(sqlx::Error::Database(d)) = &ins {
            if d.is_unique_violation() {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Cette personne est déjà convoquée.",
                ));
            }
        }
        ins.map_err(db)?;
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "reunion",
            "modifier",
        )
        .await?;
        evenement(&mut tx, etab, types::CONVOCATION, pid, Some(eleve), acteur).await?;
        prevenir(&mut tx, etab, id, pid, false).await?;
        let v = charger(&mut tx, etab, None, Some(id))
            .await?
            .pop()
            .ok_or_else(introuvable)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn inclusion_reunion_deconvoquer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        participant: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        let (eleve, statut, _) = verrouiller(&mut tx, etab, id).await?;
        self.exiger_eleve_visible_conn(&mut tx, etab, acteur, role, eleve)
            .await?;
        if statut != "planifiee" {
            return Err(refus(
                RefusMetier::Conflit,
                "On ne retire un convoqué que d'une réunion planifiée.",
            ));
        }
        let n = sqlx::query("UPDATE ent_inc_reunion_participant SET retire_le = now()
                              WHERE etablissement_id = $1 AND reunion_id = $2 AND id = $3 AND retire_le IS NULL")
            .bind(etab).bind(id).bind(participant).execute(&mut *tx).await.map_err(db)?.rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "reunion",
            "retirer",
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ── Tenir : présences et relevé de décisions (INC-204, 205) ──

    pub async fn inclusion_reunion_tenir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        t: TenirReunion,
    ) -> Result<ReunionVue, EntDbError> {
        if t.decisions.len() > DECISIONS_MAX {
            return Err(refus(
                RefusMetier::Invalide,
                "Vingt décisions au plus par réunion.",
            ));
        }
        for d in &t.decisions {
            let mesure = d.decision == "mesure_ajoutee" || d.decision == "mesure_retiree";
            let valide = DECISIONS.contains(&d.decision.as_str())
                && match (&d.mesure_code, mesure) {
                    (Some(c), true) => amenagement_du_catalogue(c).is_some(),
                    (None, false) => true,
                    _ => false,
                };
            if !valide {
                return Err(refus(RefusMetier::Invalide, "Décision codée : une mesure du catalogue pour ajoutée ou retirée, aucun code sinon."));
            }
        }
        let mut vues = std::collections::HashSet::new();
        for d in &t.decisions {
            if !vues.insert((d.decision.as_str(), d.mesure_code.as_deref())) {
                return Err(refus(
                    RefusMetier::Invalide,
                    "Une même décision ne s'inscrit qu'une fois.",
                ));
            }
            let contraire = match d.decision.as_str() {
                "mesure_ajoutee" => Some("mesure_retiree"),
                "mesure_retiree" => Some("mesure_ajoutee"),
                _ => None,
            };
            if contraire.is_some_and(|c| {
                t.decisions
                    .iter()
                    .any(|x| x.decision == c && x.mesure_code == d.mesure_code)
            }) {
                return Err(refus(
                    RefusMetier::Invalide,
                    "Une mesure ne peut être à la fois ajoutée et retirée.",
                ));
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        let (eleve, statut, jour_reunion) = verrouiller(&mut tx, etab, id).await?;
        self.exiger_eleve_visible_conn(&mut tx, etab, acteur, role, eleve)
            .await?;
        if statut != "planifiee" {
            return Err(refus(
                RefusMetier::Conflit,
                "Seule une réunion planifiée se tient.",
            ));
        }
        let jour = jour_etab(&mut tx, etab).await?;
        if jour_reunion > jour {
            return Err(refus(
                RefusMetier::Conflit,
                "Une réunion à venir ne peut pas être déclarée tenue.",
            ));
        }
        for p in &t.presences {
            let n = sqlx::query("UPDATE ent_inc_reunion_participant SET present = $4
                                  WHERE etablissement_id = $1 AND reunion_id = $2 AND id = $3 AND retire_le IS NULL AND present IS NULL")
                .bind(etab).bind(id).bind(p.participant_id).bind(p.present).execute(&mut *tx).await.map_err(db)?.rows_affected();
            if n == 0 {
                return Err(refus(
                    RefusMetier::Invalide,
                    "Présence : un convoqué de cette réunion, une seule fois.",
                ));
            }
        }
        for d in &t.decisions {
            sqlx::query("INSERT INTO ent_inc_reunion_decision (id, etablissement_id, reunion_id, decision, mesure_code) VALUES ($1, $2, $3, $4, $5)")
                .bind(Uuid::new_v4()).bind(etab).bind(id).bind(&d.decision).bind(&d.mesure_code).execute(&mut *tx).await.map_err(db)?;
        }
        sqlx::query("UPDATE ent_inc_reunion SET statut = 'tenue', tenue_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).execute(&mut *tx).await.map_err(db)?;
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "reunion",
            "modifier",
        )
        .await?;
        evenement(&mut tx, etab, types::TENUE, id, Some(eleve), acteur).await?;
        let v = charger(&mut tx, etab, None, Some(id))
            .await?
            .pop()
            .ok_or_else(introuvable)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ── Compte rendu (INC-206) ──

    pub async fn inclusion_reunion_compte_rendu_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        n: NouveauCompteRendu,
    ) -> Result<CompteRenduAjoute, EntDbError> {
        let texte = n.texte.trim().to_string();
        let nb = texte.chars().count();
        if nb == 0 || nb > COMPTE_RENDU_MAX {
            return Err(refus(RefusMetier::Invalide, "Le compte rendu tient en 4000 caractères au plus ; ajoutez un complément si besoin."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        let (eleve, statut, _) = verrouiller(&mut tx, etab, id).await?;
        self.exiger_eleve_visible_conn(&mut tx, etab, acteur, role, eleve)
            .await?;
        if statut != "tenue" {
            return Err(refus(
                RefusMetier::Conflit,
                "Le compte rendu s'écrit une fois la réunion tenue.",
            ));
        }
        let deja: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_inc_reunion_compte_rendu WHERE etablissement_id = $1 AND reunion_id = $2")
            .bind(etab).bind(id).fetch_one(&mut *tx).await.map_err(db)?;
        if deja >= 50 {
            return Err(refus(
                RefusMetier::Conflit,
                "Cinquante compléments au plus par réunion.",
            ));
        }
        let cid = Uuid::new_v4();
        let scelle = self
            .infirmerie_repo()
            .champs()
            .sceller(T_CR, "texte", cid, &texte)?;
        sqlx::query("INSERT INTO ent_inc_reunion_compte_rendu (id, etablissement_id, reunion_id, par, texte) VALUES ($1, $2, $3, $4, $5)")
            .bind(cid).bind(etab).bind(id).bind(acteur).bind(scelle).execute(&mut *tx).await.map_err(db)?;
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "reunion",
            "modifier",
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(CompteRenduAjoute {
            id: cid,
            avertissement: nomme_un_diagnostic(&texte),
        })
    }

    pub async fn inclusion_reunion_comptes_rendus_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<Vec<CompteRenduVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        let eleve: Uuid = sqlx::query_scalar(
            "SELECT eleve_id FROM ent_inc_reunion WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        self.exiger_eleve_visible_conn(&mut tx, etab, acteur, role, eleve)
            .await?;
        let l: Vec<(Uuid, DateTime<Utc>, String)> = sqlx::query_as(
            "SELECT id, le, texte FROM ent_inc_reunion_compte_rendu WHERE etablissement_id = $1 AND reunion_id = $2 ORDER BY le LIMIT 100")
            .bind(etab).bind(id).fetch_all(&mut *tx).await.map_err(db)?;
        inc_tracer(&mut tx, etab, acteur, role, Some(eleve), "reunion", "lire").await?;
        tx.commit().await.map_err(db)?;
        let champs = self.infirmerie_repo().champs();
        let mut v = Vec::with_capacity(l.len());
        for (cid, le, stocke) in l {
            v.push(CompteRenduVue {
                id: cid,
                le,
                texte: champs.ouvrir(T_CR, "texte", cid, &stocke)?,
            });
        }
        Ok(v)
    }

    // ── Diffuser le relevé (INC-207) ──

    pub async fn inclusion_reunion_diffuser_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        let (eleve, statut, _) = verrouiller(&mut tx, etab, id).await?;
        self.exiger_eleve_visible_conn(&mut tx, etab, acteur, role, eleve)
            .await?;
        if statut != "tenue" {
            return Err(refus(
                RefusMetier::Conflit,
                "Le relevé se diffuse une fois la réunion tenue.",
            ));
        }
        let n = sqlx::query("UPDATE ent_inc_reunion SET diffuse_le = now() WHERE etablissement_id = $1 AND id = $2 AND diffuse_le IS NULL")
            .bind(etab).bind(id).execute(&mut *tx).await.map_err(db)?.rows_affected();
        if n == 0 {
            return Err(refus(RefusMetier::Conflit, "Le relevé a déjà été diffusé."));
        }
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "reunion",
            "modifier",
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            types::RELEVE_DIFFUSE,
            id,
            Some(eleve),
            acteur,
        )
        .await?;
        let convoques: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_inc_reunion_participant WHERE etablissement_id = $1 AND reunion_id = $2 AND retire_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for participant in convoques {
            prevenir(&mut tx, etab, id, participant, true).await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ── Lectures ──

    /// Historique des réunions d'un élève (INC-209), pour le référent.
    pub async fn inclusion_reunions_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Vec<ReunionVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        self.exiger_eleve_visible_conn(&mut tx, etab, acteur, role, eleve)
            .await?;
        let mut l = charger(&mut tx, etab, Some(eleve), None).await?;
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "reunion",
            "lister",
        )
        .await?;
        tx.commit().await.map_err(db)?;
        for c in l.iter_mut().flat_map(|r| r.convoques.iter_mut()) {
            let Some(u) = c.user_id else { continue };
            c.droit_perdu = match c.qualite.as_str() {
                "famille" => !self.parent_titulaire_eleve_mineur(etab, u, eleve).await?,
                "eleve" => self.eleve_id_for_compte(etab, u).await? != Some(eleve),
                _ => false,
            };
        }
        Ok(l)
    }

    /// Mes convocations : réunions où je suis convoqué (pour moi seulement) ; le relevé codé une fois diffusé.
    pub async fn inclusion_mes_convocations_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<MaConvocation>, EntDbError> {
        self.inclusion_mes_convocations_langue_for_actor(etab, acteur, role, None)
            .await
    }

    /// Comme `inclusion_mes_convocations_for_actor`, avec en plus le modèle validé de la convocation dans `langue`
    /// (code ISO 639 en minuscules) pour la famille et l'élève ; une langue mal formée est ignorée, sans erreur.
    pub async fn inclusion_mes_convocations_langue_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        langue: Option<&str>,
    ) -> Result<Vec<MaConvocation>, EntDbError> {
        let r = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes: Vec<(Uuid, Uuid, String, String, String, NaiveDate, Option<NaiveTime>, Option<String>, String, String, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT r.id, r.eleve_id, e.nom, e.prenom, r.nature, r.jour, r.heure, r.lieu, r.statut, p.qualite, r.diffuse_le
               FROM ent_inc_reunion_participant p
               JOIN ent_inc_reunion r ON r.etablissement_id = p.etablissement_id AND r.id = p.reunion_id
               JOIN ent_eleve e ON e.etablissement_id = r.etablissement_id AND e.id = r.eleve_id
               LEFT JOIN ent_agent g ON g.etablissement_id = p.etablissement_id AND g.id = p.agent_id AND g.fusionne_dans_agent_id IS NULL
               LEFT JOIN ent_personne pe ON pe.etablissement_id = g.etablissement_id AND pe.id = g.personne_id
              WHERE p.etablissement_id = $1 AND p.retire_le IS NULL
                AND (p.user_id = $2 OR pe.user_id = $2)
              ORDER BY r.jour DESC LIMIT 100")
            .bind(etab).bind(acteur).fetch_all(&mut *tx).await.map_err(db)?;
        let ids: Vec<Uuid> = lignes.iter().map(|l| l.0).collect();
        let mut decisions = decisions_de(&mut tx, etab, &ids).await?;
        tx.commit().await.map_err(db)?;
        let mut tr = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let modele = match langue {
            Some(l) if crate::inclusion_in8d::langue_valide(l) => {
                crate::inclusion_in8d::modele_valide(&mut tr, etab, "convocation_reunion", l)
                    .await?
            }
            _ => None,
        };
        let mut v = Vec::new();
        for (
            reunion_id,
            eleve_id,
            nom,
            prenom,
            nature,
            jour,
            heure,
            lieu,
            statut,
            qualite,
            diffuse_le,
        ) in lignes
        {
            // La famille et l'élève relisent leur autorité à chaque lecture : un titulaire qui l'a perdue ne voit plus rien.
            let ok = match qualite.as_str() {
                "famille" => {
                    r == Role::Parent
                        && self
                            .parent_titulaire_eleve_mineur(etab, acteur, eleve_id)
                            .await?
                }
                "eleve" => {
                    r == Role::Eleve
                        && self.eleve_id_for_compte(etab, acteur).await? == Some(eleve_id)
                }
                _ => r.is_staff(),
            };
            if !ok {
                continue;
            }
            // Lecture nominative tracée : une ligne par élève et par heure (une appli qui rafraîchit ne noie pas le journal).
            let deja: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_inc_acces WHERE etablissement_id = $1 AND acteur_user_id = $2 AND eleve_id = $3
                                   AND objet = 'reunion' AND action = 'lire' AND le > now() - interval '1 hour')")
                .bind(etab).bind(acteur).bind(eleve_id).fetch_one(&mut *tr).await.map_err(db)?;
            if !deja {
                inc_tracer(
                    &mut tr,
                    etab,
                    acteur,
                    role,
                    Some(eleve_id),
                    "reunion",
                    "lire",
                )
                .await?;
            }
            let releve = diffuse_le.map(|_| decisions.remove(&reunion_id).unwrap_or_default());
            let modele_traduit = if matches!(qualite.as_str(), "famille" | "eleve") {
                modele.clone()
            } else {
                None
            };
            v.push(MaConvocation {
                reunion_id,
                eleve_id,
                nom,
                prenom,
                nature,
                jour,
                heure,
                lieu,
                statut,
                qualite,
                releve,
                modele_traduit,
            });
        }
        tr.commit().await.map_err(db)?;
        Ok(v)
    }
}

/// Avis au convoqué qui a un compte : ni nom d'élève ni nature de la réunion (écran verrouillé). Les intervenants sans compte sont
/// prévenus hors de l'ENT.
async fn prevenir(
    conn: &mut PgConnection,
    etab: Uuid,
    reunion: Uuid,
    participant: Uuid,
    releve: bool,
) -> Result<(), EntDbError> {
    let compte: Option<Uuid> = sqlx::query_scalar(
        "SELECT COALESCE(x.user_id, p.user_id) FROM ent_inc_reunion_participant x
           LEFT JOIN ent_agent g ON g.etablissement_id = x.etablissement_id AND g.id = x.agent_id
           LEFT JOIN ent_personne p ON p.etablissement_id = g.etablissement_id AND p.id = g.personne_id
          WHERE x.etablissement_id = $1 AND x.id = $2",
    )
    .bind(etab)
    .bind(participant)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let Some(compte) = compte else { return Ok(()) };
    let (kind, titre, corps) = if releve {
        (
            "inclusion.releve",
            "Un relevé de réunion est disponible",
            "Ouvrez ScolIA pour le consulter.",
        )
    } else {
        (
            "inclusion.convocation",
            "Vous êtes convoqué à une réunion",
            "Ouvrez ScolIA pour voir la date et le lieu.",
        )
    };
    let avis = Avis {
        etablissement_id: etab,
        kind,
        titre,
        corps,
        eleve_id: None,
        objet_id: reunion,
        cle: format!("{kind}:{participant}"),
    };
    notifier_comptes(conn, &avis, &[compte]).await?;
    Ok(())
}
