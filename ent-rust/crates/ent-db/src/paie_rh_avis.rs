//! Socle 49 : les avis de paie et de ressources humaines, par le canal commun (`notifier_personne` : dans l'ENT, puis
//! courriel ou push selon les préférences). Jamais de montant, de taux ni de motif dans le texte.

use chrono::{DateTime, NaiveDate, Utc};
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::internat_nuit::db;
use crate::notifications::{notifier_personne, EnvoiAPlanifier};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::{etablissements_systeme, ContexteSysteme, TenantTx};

pub(crate) struct Avis<'a> {
    pub kind: &'static str,
    pub titre: &'a str,
    pub corps: &'a str,
}

/// Identifiant stable d'un fait : un même avis ne part qu'une fois.
fn fait(cle: &str) -> Uuid {
    let h = Sha256::digest(cle.as_bytes());
    let mut o = [0u8; 16];
    o.copy_from_slice(&h[..16]);
    Uuid::from_bytes(o)
}

/// Prévient un agent sur le compte de sa fiche, le seul où « Mon espace salarié » montre le détail. Sans compte : rien.
pub(crate) async fn avertir_agent(
    conn: &mut PgConnection,
    etab: Uuid,
    agent: Uuid,
    avis: Avis<'_>,
    source: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<usize, EntDbError> {
    let compte: Option<Option<Uuid>> = sqlx::query_scalar(
        "SELECT p.user_id FROM ent_agent a JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id \
          WHERE a.etablissement_id = $1 AND a.id = $2",
    )
    .bind(etab)
    .bind(agent)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let Some(compte) = compte.flatten() else {
        return Ok(0);
    };
    notifier_personne(
        &mut *conn,
        EnvoiAPlanifier {
            etablissement_id: etab,
            user_id: compte,
            kind: avis.kind,
            titre: avis.titre,
            corps: avis.corps,
            eleve_id: None,
            notification_id: None,
            source_type: "systeme",
            source_id: source,
            cle_dedup: format!("{}:{source}", avis.kind),
            droit_requis: None,
            regroupable: false,
            canaux_voulus: &["email", "push"],
        },
        source,
        maintenant,
    )
    .await
}

/// Même chose depuis une fiche de salarié.
pub(crate) async fn avertir_salarie(
    conn: &mut PgConnection,
    etab: Uuid,
    salarie: Uuid,
    avis: Avis<'_>,
    source: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<usize, EntDbError> {
    let agent: Option<Uuid> = sqlx::query_scalar(
        "SELECT agent_id FROM ent_rh_salarie WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(salarie)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    match agent {
        Some(a) => avertir_agent(conn, etab, a, avis, source, maintenant).await,
        None => Ok(0),
    }
}

impl PgEnt {
    /// Tâche quotidienne : chacun apprend, une seule fois par échéance, qu'une formation obligatoire est à recycler ou périmée.
    /// Rend le nombre de situations signalées ; l'échec d'un établissement n'arrête pas les autres.
    pub async fn rh_prevenir_formations(
        &self,
        maintenant: DateTime<Utc>,
    ) -> Result<u32, EntDbError> {
        let au: NaiveDate = domain_eleve::horloge::date_paris(maintenant);
        let mut total = 0;
        for etab in etablissements_systeme(
            self.pool(),
            ContexteSysteme::JobPlanifie("paie_rh_formations"),
        )
        .await
        .map_err(db)?
        {
            match self.rh_prevenir_formations_de(etab, au, maintenant).await {
                Ok(n) => total += n,
                Err(e) => tracing::warn!(etablissement = %etab, "avis de formation : {e}"),
            }
        }
        Ok(total)
    }

    pub(crate) async fn rh_prevenir_formations_de(
        &self,
        etab: Uuid,
        au: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<u32, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let situations = crate::paie_rh8_obligations::situations(&mut tx, etab, None, au).await?;
        let mut n = 0;
        for s in situations {
            let (Some(echeance), "a_renouveler" | "expiree") = (s.echeance, s.statut.as_str())
            else {
                continue;
            };
            let source = fait(&format!(
                "rh_formation:{etab}:{}:{}:{echeance}:{}",
                s.agent_id, s.type_habilitation, s.statut
            ));
            let perimee = s.statut == "expiree";
            let corps = format!(
                "Une de vos formations obligatoires {} le {}. Le détail est dans « Mon espace salarié ».",
                if perimee { "est périmée depuis" } else { "est à recycler avant" },
                echeance.format("%d/%m/%Y")
            );
            let avis = Avis {
                kind: "rh_formation",
                titre: if perimee {
                    "Formation obligatoire périmée"
                } else {
                    "Formation obligatoire à recycler"
                },
                corps: &corps,
            };
            n += u32::from(
                avertir_agent(&mut tx, etab, s.agent_id, avis, source, maintenant).await? > 0,
            );
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }
}
