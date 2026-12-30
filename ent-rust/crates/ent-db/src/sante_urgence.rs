//! Socle 34, SAN-308 : « urgence en classe » depuis l'appel.
//!
//! Le professeur ou la vie scolaire alerte l'infirmerie et la vie scolaire d'un geste, sans aucun motif ni donnée de
//! santé : un lieu, éventuellement un élève. L'alerte part tout de suite (ni heures calmes ni résumé), elle ne remplace
//! jamais l'appel aux secours, et elle fonctionne même au niveau N-0 et infirmerie fermée.

use chrono::Utc;
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::notifications::{notifier_personne_cibles, EnvoiAPlanifier};
use crate::outbox::Publier;
use crate::ref_commun::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use ent_events::{AggregateKind, MetierEventDraft};

/// Numéros d'urgence français, toujours rendus avec l'alerte.
pub const NUMEROS_URGENCE: [(&str, &str); 3] = [
    ("Urgences (Europe)", "112"),
    ("SAMU", "15"),
    ("Pompiers", "18"),
];

#[derive(Debug, Clone, Deserialize)]
pub struct UrgenceClasse {
    #[serde(default)]
    pub eleve_id: Option<Uuid>,
    /// Salle ou lieu (80 caractères au plus) : rien d'autre, jamais un motif.
    pub lieu: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct UrgenceEnvoyee {
    /// Personnes prévenues ; zéro : il faut appeler soi-même l'accueil.
    pub prevenus: usize,
    pub numeros: Vec<(String, String)>,
}

impl PgEnt {
    pub async fn sante_urgence_classe_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        u: UrgenceClasse,
    ) -> Result<UrgenceEnvoyee, EntDbError> {
        let lieu = u.lieu.trim().to_string();
        if lieu.is_empty() || lieu.chars().count() > 80 || lieu.chars().any(char::is_control) {
            return Err(EntDbError::SaisieInvalide(
                "indiquez la salle ou le lieu (80 caractères au plus)",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Tout personnel qui envoie à l'infirmerie, fait l'appel ou suit les mouvements : en urgence, on ne
        // bloque pas sur la classe de l'élève. Familles et élèves n'ont aucune de ces actions.
        if !self
            .droits_effectifs_conn(&mut tx, etab, acteur, role)
            .await?
            .iter()
            .any(|d| {
                [
                    Action::SanteEnvoyer,
                    Action::SanteMouvementsLire,
                    Action::AppelFaire,
                ]
                .iter()
                .any(|a| crate::droits_ctx::accorde(d.action, *a))
            })
        {
            return Err(EntDbError::Forbidden);
        }
        if let Some(e) = u.eleve_id {
            let connu: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2)",
            )
            .bind(etab)
            .bind(e)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !connu {
                return Err(EntDbError::Forbidden);
            }
        }
        // Infirmerie (cercle en fonction) et vie scolaire ; à défaut de l'une et de l'autre, la direction.
        let mut comptes: Vec<Uuid> = sqlx::query_scalar(
            "SELECT DISTINCT m.user_id FROM ent_membership m
              WHERE m.etablissement_id = $1 AND m.user_id <> $2
                AND m.etat = 'ouvert' AND (m.date_fin IS NULL OR m.date_fin >= ent_aujourdhui_etab($1))
                AND (m.role = 'cpe' OR EXISTS (SELECT 1 FROM ent_san_cercle_membre c
                        WHERE c.etablissement_id = m.etablissement_id AND c.user_id = m.user_id AND c.retire_le IS NULL
                          AND c.fonction IN ('infirmier', 'remplacant', 'medecin')
                          AND c.du <= ent_aujourdhui_etab($1) AND (c.au IS NULL OR c.au >= ent_aujourdhui_etab($1))))",
        )
        .bind(etab)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if comptes.is_empty() {
            comptes = sqlx::query_scalar(
                "SELECT DISTINCT user_id FROM ent_membership WHERE etablissement_id = $1 AND role = 'direction' AND user_id <> $2
                    AND etat = 'ouvert' AND (date_fin IS NULL OR date_fin >= ent_aujourdhui_etab($1))",
            )
            .bind(etab)
            .bind(acteur)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        }
        let qui: Option<String> =
            sqlx::query_scalar("SELECT display_name FROM ent_user WHERE id = $1")
                .bind(acteur)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        let id = Uuid::new_v4();
        // Le nom de l'élève ne part pas sur un écran verrouillé.
        let corps = format!(
            "{} demande de l'aide : {lieu}. Si besoin, appelez le 112.",
            qui.as_deref().unwrap_or("Un membre du personnel")
        );
        let maintenant = Utc::now();
        let cibles = [
            ("push".to_string(), maintenant, false),
            ("email".to_string(), maintenant, false),
        ];
        for user in &comptes {
            notifier_personne_cibles(
                &mut tx,
                EnvoiAPlanifier {
                    etablissement_id: etab,
                    user_id: *user,
                    kind: "sante.urgence_classe",
                    titre: "URGENCE en classe",
                    corps: &corps,
                    eleve_id: u.eleve_id,
                    notification_id: None,
                    source_type: "systeme",
                    source_id: id,
                    cle_dedup: format!("urgence:{id}"),
                    droit_requis: None,
                    regroupable: false,
                    canaux_voulus: &["email", "push"],
                },
                id,
                &cibles,
            )
            .await?;
        }
        tx.publier(MetierEventDraft {
            etablissement_id: etab,
            type_name: "sante.urgence_classe".into(),
            aggregate: AggregateKind::Annonce,
            aggregate_id: id,
            eleve_id: u.eleve_id,
            payload: json!({ "urgence_id": id, "prevenus": comptes.len() }),
            actor_user_id: Some(acteur.to_string()),
        })
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(UrgenceEnvoyee {
            prevenus: comptes.len(),
            numeros: NUMEROS_URGENCE
                .iter()
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .collect(),
        })
    }
}
