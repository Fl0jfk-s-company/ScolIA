//! Socle 35 inclusion, IN8b suite : modèles de documents traduits (INC-237). Migration 6434.
//!
//! - Un **modèle** est un texte générique (aucune donnée d'élève) pour un document du catalogue fermé et une langue ;
//!   il est validé par la personne qui le crée (direction ou référent) ; ajout seul : une correction crée la version
//!   suivante, le texte validé ne change jamais.
//! - **Lecture** : la gestion et le coordonnateur d'un dispositif UPE2A ouvert voient la dernière version de chaque
//!   modèle (filtrable par document et langue).
//! - **Aucune traduction automatique** (R-INC24) ni IA (R-INC19) : sans modèle validé dans la langue, l'appelant garde
//!   la langue de l'établissement. Un document signé n'est jamais réécrit : le modèle ne sert qu'à une copie jointe.

use chrono::{DateTime, Utc};
use ent_auth::Role;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::inclusion_in1::inc_tracer;
use crate::ref_commun::db;
use crate::sante_s1::refus;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

/// Catalogue fermé des documents pour lesquels un modèle traduit peut exister.
pub const DOCUMENTS: [&str; 5] = [
    "convocation_reunion",
    "invitation_ess",
    "information_dispositif",
    "accord_famille",
    "compte_rendu_reunion",
];
pub(crate) const TEXTE_MAX: usize = 8000;
const LISTE_MAX: i64 = 200;

#[derive(Debug, Clone, Deserialize)]
pub struct NouveauModele {
    pub code: String,
    pub langue: String,
    pub texte: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ModeleVue {
    pub id: Uuid,
    pub code: String,
    pub langue: String,
    pub version: i32,
    pub texte: String,
    pub valide_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct FiltreModeles {
    pub code: Option<String>,
    pub langue: Option<String>,
}

pub(crate) fn langue_valide(l: &str) -> bool {
    (2..=3).contains(&l.len()) && l.bytes().all(|b| b.is_ascii_lowercase())
}

/// L'acteur est coordonnateur d'un dispositif UPE2A ouvert (agent non fusionné) : la même règle pour la lecture des modèles
/// et pour la sonde d'accès du web.
pub(crate) async fn est_coordonnateur_upe2a(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    user: Uuid,
) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_inc_collectif c
                          JOIN ent_agent a ON a.etablissement_id = c.etablissement_id AND a.id = c.coordonnateur_agent_id
                          JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
                         WHERE c.etablissement_id = $1 AND c.nature = 'upe2a' AND c.ferme_le IS NULL
                           AND a.fusionne_dans_agent_id IS NULL AND p.user_id = $2)")
        .bind(etab).bind(user).fetch_one(conn).await.map_err(db)
}

/// Dernière version validée du modèle `code` dans `langue`, ou rien (l'appelant garde alors la langue de l'établissement).
/// Pas de contrôle de rôle ici : l'appelant a déjà établi le droit de lecture du document auquel le modèle se joint.
pub(crate) async fn modele_valide(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    code: &str,
    langue: &str,
) -> Result<Option<ModeleVue>, EntDbError> {
    let l: Option<(Uuid, String, String, i32, String, DateTime<Utc>)> = sqlx::query_as(
        "SELECT id, code, langue, version, texte, valide_le FROM ent_inc_modele_traduit
          WHERE etablissement_id = $1 AND code = $2 AND langue = $3 ORDER BY version DESC LIMIT 1",
    )
    .bind(etab)
    .bind(code)
    .bind(langue)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    Ok(
        l.map(|(id, code, langue, version, texte, valide_le)| ModeleVue {
            id,
            code,
            langue,
            version,
            texte,
            valide_le,
        }),
    )
}

impl PgEnt {
    /// Crée et valide un modèle (version suivante pour le couple document et langue) : direction ou référent.
    pub async fn inclusion_modele_traduit_creer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: NouveauModele,
    ) -> Result<ModeleVue, EntDbError> {
        let texte = n.texte.trim().to_string();
        if !DOCUMENTS.contains(&n.code.as_str()) {
            return Err(refus(RefusMetier::Invalide, "Document inconnu."));
        }
        if !langue_valide(&n.langue) {
            return Err(refus(
                RefusMetier::Invalide,
                "Langue : code ISO 639 en minuscules (2 ou 3 lettres).",
            ));
        }
        if texte.is_empty() || texte.chars().count() > TEXTE_MAX {
            return Err(refus(
                RefusMetier::Invalide,
                "Le texte tient en 8000 caractères au plus.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        // Sérialise les créations d'un même couple : deux versions concurrentes ne peuvent pas prendre le même numéro.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(format!("inc_modele:{etab}:{}:{}", n.code, n.langue))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let version: i32 = sqlx::query_scalar("SELECT COALESCE(max(version), 0)::int + 1 FROM ent_inc_modele_traduit WHERE etablissement_id = $1 AND code = $2 AND langue = $3")
            .bind(etab).bind(&n.code).bind(&n.langue).fetch_one(&mut *tx).await.map_err(db)?;
        let id = Uuid::new_v4();
        let valide_le: DateTime<Utc> = sqlx::query_scalar(
            "INSERT INTO ent_inc_modele_traduit (id, etablissement_id, code, langue, version, texte, valide_par) VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING valide_le")
            .bind(id).bind(etab).bind(&n.code).bind(&n.langue).bind(version).bind(&texte).bind(acteur)
            .fetch_one(&mut *tx).await.map_err(db)?;
        inc_tracer(&mut tx, etab, acteur, role, None, "collectif", "creer").await?;
        tx.commit().await.map_err(db)?;
        Ok(ModeleVue {
            id,
            code: n.code,
            langue: n.langue,
            version,
            texte,
            valide_le,
        })
    }

    /// Dernière version de chaque modèle : gestion, ou coordonnateur d'un dispositif UPE2A ouvert.
    pub async fn inclusion_modeles_traduits_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        f: FiltreModeles,
    ) -> Result<Vec<ModeleVue>, EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let gestion = match self.in1_gestionnaire(&mut tx, etab, acteur, role).await {
            Ok(_) => true,
            Err(EntDbError::Forbidden) => false,
            Err(e) => return Err(e),
        };
        if !gestion {
            let coordonnateur = est_coordonnateur_upe2a(&mut tx, etab, acteur).await?;
            if !coordonnateur {
                return Err(EntDbError::Forbidden);
            }
        }
        let l: Vec<(Uuid, String, String, i32, String, DateTime<Utc>)> = sqlx::query_as(
            "SELECT DISTINCT ON (code, langue) id, code, langue, version, texte, valide_le
               FROM ent_inc_modele_traduit
              WHERE etablissement_id = $1 AND ($2::text IS NULL OR code = $2) AND ($3::text IS NULL OR langue = $3)
              ORDER BY code, langue, version DESC LIMIT $4")
            .bind(etab).bind(f.code.as_deref()).bind(f.langue.as_deref()).bind(LISTE_MAX).fetch_all(&mut *tx).await.map_err(db)?;
        inc_tracer(&mut tx, etab, acteur, role, None, "collectif", "lister").await?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, code, langue, version, texte, valide_le)| ModeleVue {
                id,
                code,
                langue,
                version,
                texte,
                valide_le,
            })
            .collect())
    }
}
