//! Socle 35 inclusion, lot IN11b : mes mesures expliquées et retour de l'élève (`35_INCLUSION.md` §13.12 ; INC-282,
//! 283). Migration 6428.
//!
//! - **Mes mesures** (INC-282) : l'élève (ou son titulaire, s'il est mineur) voit les mesures actuellement diffusées par
//!   un dossier en vigueur, chacune avec une explication en langage adapté (catalogue fermé, aucun trouble nommé) et son
//!   dernier avis.
//! - **Retour de l'élève** (INC-283) : seul l'élève dit d'une mesure qu'elle l'aide, le gêne ou qu'il ne sait pas ; aucun
//!   texte libre ; l'historique est conservé, le dernier avis fait foi ; événement `inclusion.retour_eleve`.
//! - **Lecture du référent** : le référent et la direction lisent, pour un élève, le dernier avis par mesure encore
//!   appliquée et les mesures qui le gênent ; lecture tracée. Le titulaire d'un élève mineur ne lit pas les avis.
//!
//! Donnée de santé indirecte : rien n'est servi aux autres rôles, aucune IA (R-INC19).

use chrono::{DateTime, Utc};
use ent_auth::Role;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::accompagnement::amenagement_du_catalogue;
use crate::inclusion_in1::{evenement, inc_tracer, inc_tracer_lecture};
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const RETOUR_ELEVE: &str = "inclusion.retour_eleve";
}

pub(crate) const AVIS: [&str; 3] = ["aide", "gene", "ne_sait_pas"];
const RETOURS_PAR_MESURE_MAX: i64 = 50;

/// Explication d'une mesure du catalogue, dite à l'élève : ce que la mesure change pour lui, sans trouble nommé.
pub fn explication_eleve(code: &str) -> &'static str {
    match code {
        "tiers_temps" => "Tu as un peu plus de temps que les autres pour finir tes contrôles.",
        "police_adaptee" => "Tes documents sont écrits avec des lettres plus faciles à lire pour toi.",
        "agrandissement_sujets" => "Tes sujets sont imprimés en plus grand.",
        "place_premier_rang" => "Tu es assis près du tableau pour mieux suivre le cours.",
        "ordinateur" => "Tu peux utiliser un ordinateur pour écrire.",
        "secretaire" => "Quelqu'un peut écrire à ta place pendant un examen.",
        "lecteur" => "Les consignes peuvent t'être lues à voix haute.",
        "salle_separee" => "Tu peux passer tes examens dans une salle plus calme.",
        "pauses_surveillees" => "Tu peux faire de courtes pauses pendant un contrôle.",
        "consignes_reformulees" => "Tes professeurs peuvent redire les consignes autrement.",
        "calculatrice" => "Tu peux utiliser une calculatrice quand les autres ne le peuvent pas.",
        "polycopies_fournis" => "Tes professeurs te donnent le cours sur papier.",
        "evaluation_orale" => "Tu peux parfois passer une évaluation à l'oral.",
        "mise_en_page_aeree" => "Tes évaluations sont présentées de façon plus aérée.",
        _ => "Cette mesure a été décidée avec ton établissement pour t'aider ; demande à ton référent de te l'expliquer.",
    }
}

fn libelle(code: &str) -> String {
    amenagement_du_catalogue(code)
        .map(|a| a.libelle.to_string())
        .unwrap_or_else(|| code.to_string())
}

#[derive(Debug, Clone, Deserialize)]
pub struct DonnerRetour {
    pub eleve_id: Uuid,
    pub code: String,
    /// `aide`, `gene` ou `ne_sait_pas`.
    pub avis: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct MaMesure {
    pub code: String,
    pub libelle: String,
    pub explication: String,
    /// Dernier avis de l'élève sur cette mesure, s'il en a donné un.
    pub avis: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RetourMesure {
    pub code: String,
    pub libelle: String,
    pub avis: String,
    pub le: DateTime<Utc>,
    /// Nombre d'avis donnés sur cette mesure (historique).
    pub avis_donnes: i64,
}

/// Élève dont une mesure donnée est diffusée (INC-317) : nom seulement, jamais le contenu du dossier.
#[derive(Debug, Clone, Serialize)]
pub struct EleveParMesure {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
}

const ELEVES_PAR_MESURE_MAX: i64 = 300;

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
    /// Mes mesures expliquées (INC-282) : l'élève ou son titulaire (mineur).
    pub async fn inclusion_mes_mesures_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Vec<MaMesure>, EntDbError> {
        let lecteur = self.in3_famille(etab, acteur, role, eleve).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(String, Option<String>)> = sqlx::query_as(
            "SELECT a.code,
                    (SELECT r.avis FROM ent_inc_retour_eleve r WHERE r.etablissement_id = a.etablissement_id AND r.eleve_id = a.eleve_id
                        AND r.code = a.code ORDER BY r.cree_le DESC LIMIT 1)
               FROM (SELECT DISTINCT etablissement_id, eleve_id, code FROM ent_amenagement
                      WHERE etablissement_id = $1 AND eleve_id = $2 AND actif AND inc_version_id IS NOT NULL) a
              ORDER BY a.code LIMIT 50")
            .bind(etab).bind(eleve).fetch_all(&mut *tx).await.map_err(db)?;
        inc_tracer(&mut tx, etab, acteur, role, Some(eleve), "mesure", "lire").await?;
        tx.commit().await.map_err(db)?;
        // L'avis est celui de l'élève : son titulaire ne le lit pas (un mineur peut dire ce que sa famille ne sait pas).
        Ok(l.into_iter()
            .map(|(code, avis)| MaMesure {
                libelle: libelle(&code),
                explication: explication_eleve(&code).to_string(),
                code,
                avis: if lecteur == "eleve" { avis } else { None },
            })
            .collect())
    }

    /// Rechercher les élèves à qui une mesure du catalogue est diffusée (INC-317) : référent et direction seulement.
    /// Chaque élève nommé est tracé (« lister ») ; les élèves que l'acteur ne voit pas (socle 2) sont omis.
    pub async fn inclusion_eleves_par_mesure_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        code: &str,
    ) -> Result<Vec<EleveParMesure>, EntDbError> {
        if amenagement_du_catalogue(code).is_none() {
            return Err(refus(
                RefusMetier::Invalide,
                "Cette mesure n'existe pas au catalogue.",
            ));
        }
        let profil = self.profil_champs(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        let l: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT e.id, e.nom, e.prenom FROM ent_eleve e
              WHERE e.etablissement_id = $1
                AND EXISTS (SELECT 1 FROM ent_amenagement a WHERE a.etablissement_id = e.etablissement_id AND a.eleve_id = e.id
                              AND a.code = $2 AND a.actif AND a.inc_version_id IS NOT NULL)
              ORDER BY e.nom, e.prenom LIMIT $3")
            .bind(etab).bind(code).bind(ELEVES_PAR_MESURE_MAX).fetch_all(&mut *tx).await.map_err(db)?;
        let ids: Vec<Uuid> = l.iter().map(|r| r.0).collect();
        let caches = self
            .proteges_caches_conn(&mut tx, etab, role, &profil, &ids)
            .await?;
        let vus: Vec<EleveParMesure> = l
            .into_iter()
            .filter(|r| !caches.contains(&r.0))
            .map(|(eleve_id, nom, prenom)| EleveParMesure {
                eleve_id,
                nom,
                prenom,
            })
            .collect();
        let traces: Vec<Uuid> = vus.iter().map(|v| v.eleve_id).collect();
        Self::in2_tracer_lot(&mut tx, etab, acteur, role, &traces).await?;
        tx.commit().await.map_err(db)?;
        Ok(vus)
    }

    /// Donne un avis sur une mesure (INC-283) : seul l'élève, sur une mesure qui lui est appliquée.
    pub async fn inclusion_retour_eleve_donner_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        d: DonnerRetour,
    ) -> Result<Uuid, EntDbError> {
        if !matches!(Role::parse(role), Some(Role::Eleve)) {
            return Err(EntDbError::Forbidden);
        }
        if self.in3_famille(etab, acteur, role, d.eleve_id).await? != "eleve" {
            return Err(EntDbError::Forbidden);
        }
        if !AVIS.contains(&d.avis.as_str()) {
            return Err(refus(
                RefusMetier::Invalide,
                "L'avis est : cette mesure m'aide, me gêne, ou je ne sais pas.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Deux avis simultanés se suivent : le plafond et l'ordre du dernier avis ne se contournent pas.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 37))")
            .bind(format!("{etab}:{}:{}", d.eleve_id, d.code))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        mesure_diffusee(&mut tx, etab, d.eleve_id, &d.code).await?;
        let nb: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_inc_retour_eleve WHERE etablissement_id = $1 AND eleve_id = $2 AND code = $3")
            .bind(etab).bind(d.eleve_id).bind(&d.code).fetch_one(&mut *tx).await.map_err(db)?;
        if nb >= RETOURS_PAR_MESURE_MAX {
            return Err(refus(
                RefusMetier::Conflit,
                "Tu as déjà donné beaucoup d'avis sur cette mesure : parles-en au référent.",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_inc_retour_eleve (id, etablissement_id, eleve_id, code, avis, donne_par) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(id).bind(etab).bind(d.eleve_id).bind(&d.code).bind(&d.avis).bind(acteur).execute(&mut *tx).await.map_err(db)?;
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(d.eleve_id),
            "mesure",
            "creer",
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            types::RETOUR_ELEVE,
            id,
            Some(d.eleve_id),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Les derniers avis d'un élève, par mesure : référent et direction.
    pub async fn inclusion_retours_eleve_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Vec<RetourMesure>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        let existe: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2)",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !existe {
            return Err(introuvable());
        }
        let l: Vec<(String, String, DateTime<Utc>, i64)> = sqlx::query_as(
            "SELECT DISTINCT ON (r.code) r.code, r.avis, r.cree_le,
                    (SELECT count(*) FROM ent_inc_retour_eleve x WHERE x.etablissement_id = r.etablissement_id AND x.eleve_id = r.eleve_id AND x.code = r.code)
               FROM ent_inc_retour_eleve r WHERE r.etablissement_id = $1 AND r.eleve_id = $2
                AND EXISTS (SELECT 1 FROM ent_amenagement a WHERE a.etablissement_id = r.etablissement_id AND a.eleve_id = r.eleve_id
                              AND a.code = r.code AND a.actif AND a.inc_version_id IS NOT NULL)
              ORDER BY r.code, r.cree_le DESC LIMIT 50")
            .bind(etab).bind(eleve).fetch_all(&mut *tx).await.map_err(db)?;
        inc_tracer_lecture(&mut tx, etab, acteur, role, eleve, "mesure").await?;
        tx.commit().await.map_err(db)?;
        let mut v: Vec<RetourMesure> = l
            .into_iter()
            .map(|(code, avis, le, avis_donnes)| RetourMesure {
                libelle: libelle(&code),
                code,
                avis,
                le,
                avis_donnes,
            })
            .collect();
        // Les mesures qui gênent d'abord.
        v.sort_by_key(|r| (r.avis != "gene", r.code.clone()));
        Ok(v)
    }
}
