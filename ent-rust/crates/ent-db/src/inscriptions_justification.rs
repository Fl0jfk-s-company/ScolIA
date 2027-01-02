//! INS-67 : chronologie, avis, pièces et décisions d'un dossier en un seul document, pour un
//! recours ou un contrôle. Réservé à qui décide ; chaque production est tracée.

use ent_auth::Action;
use ent_types::inscriptions_justification::{JustificationDto, SectionJustification};
use uuid::Uuid;

use crate::inscriptions::{db, dossier_tx};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Extrait demandé par la famille d'un candidat non admis (droit d'accès) : son identité et les responsables
/// déclarés. Les coordonnées des autres responsables ne sortent pas (données de tiers).
const IDENTITE: &str = "
SELECT d.eleve_prenom || ' ' || upper(d.eleve_nom)
       || COALESCE(' · né(e) le ' || to_char(d.eleve_date_naissance, 'DD/MM/YYYY'), '')
       || COALESCE(' à ' || d.eleve_lieu_naissance, '')
       || COALESCE(' · INE ' || d.eleve_ine, '')
       || COALESCE(' · niveau demandé ' || d.niveau_demande, '')
       || COALESCE(' · régime ' || d.regime_demande, '')
       || COALESCE(' · établissement d''origine ' || d.etablissement_origine, '')
  FROM ent_inscription_dossier d WHERE d.etablissement_id = $1 AND d.id = $2";

const RESPONSABLES: &str = "
SELECT COALESCE(r.prenom || ' ', '') || r.nom || ' · ' || r.lien
       || CASE WHEN r.autorite_parentale THEN ' · autorité parentale' ELSE '' END
  FROM ent_inscription_responsable r WHERE r.etablissement_id = $1 AND r.dossier_id = $2 ORDER BY r.rang";

const DECISIONS: &str = "
SELECT to_char(d.decide_le AT TIME ZONE 'Europe/Paris', 'DD/MM/YYYY HH24:MI') || ' · ' || d.sens
       || ' · ' || COALESCE(u.email, 'système') || ' · motif : ' || d.motif_interne
       || COALESCE(' · réserve : ' || d.reserve, '')
       || COALESCE(' · communiqué : ' || d.motif_communique, '')
       || CASE WHEN d.publiee_le IS NULL THEN ' · non publiée' ELSE '' END
  FROM ent_inscription_decision d
  LEFT JOIN ent_user u ON u.id = d.decide_par
 WHERE d.etablissement_id = $1 AND d.dossier_id = $2
 ORDER BY d.decide_le";

const AVIS: &str = "
SELECT to_char(a.cree_le AT TIME ZONE 'Europe/Paris', 'DD/MM/YYYY') || ' · ' || a.contexte || ' · '
       || a.sens || ' · ' || COALESCE(u.email, '') || ' : ' || a.texte
  FROM ent_inscription_avis a
  LEFT JOIN ent_user u ON u.id = a.auteur_id
 WHERE a.etablissement_id = $1 AND a.dossier_id = $2
 ORDER BY a.cree_le";

const PIECES: &str = "
SELECT p.libelle || ' · ' || p.statut
  FROM ent_inscription_piece p
 WHERE p.etablissement_id = $1 AND p.dossier_id = $2
 ORDER BY p.libelle";

const CHRONOLOGIE: &str = "
SELECT to_char(s.created_at AT TIME ZONE 'Europe/Paris', 'DD/MM/YYYY HH24:MI') || ' · '
       || CASE WHEN s.kind = 'statut' THEN COALESCE(s.statut_avant, '—') || ' puis ' || COALESCE(s.statut_apres, '—')
               ELSE s.kind END
       || COALESCE(' · ' || s.texte, '') || COALESCE(' · ' || u.email, '')
  FROM ent_inscription_suivi_dossier s
  LEFT JOIN ent_user u ON u.id = s.auteur_user_id
 WHERE s.etablissement_id = $1 AND s.dossier_id = $2
 ORDER BY s.created_at, s.id";

const RECOURS: &str = "
SELECT to_char(r.recu_le, 'DD/MM/YYYY') || ' · ' || r.auteur || ' : ' || r.objet
       || COALESCE(' · réponse : ' || r.reponse, ' · sans réponse à ce jour')
  FROM ent_inscription_recours r
 WHERE r.etablissement_id = $1 AND r.dossier_id = $2
 ORDER BY r.recu_le";

impl PgEnt {
    pub async fn justification_dossier_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<JustificationDto, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsDecider)
            .await?;
        self.refuser_si_ecarte(etab, actor, role, id).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d = dossier_tx(&mut tx, etab, id).await?;
        let (qui, quand): (Option<String>, String) = sqlx::query_as(
            "SELECT (SELECT email FROM ent_user WHERE id = $1),
                    to_char(now() AT TIME ZONE 'Europe/Paris', 'DD/MM/YYYY à HH24:MI')",
        )
        .bind(actor)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let identite: String = sqlx::query_scalar(
            "SELECT d.eleve_prenom || ' ' || upper(d.eleve_nom) || ' · ' || c.libelle || ' (' || c.annee_cible || ')'
               FROM ent_inscription_dossier d
               JOIN ent_inscription_campagne c ON c.etablissement_id = d.etablissement_id AND c.id = d.campagne_id
              WHERE d.etablissement_id = $1 AND d.id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let mut sections = Vec::new();
        for (titre, requete) in [
            ("Identité de l'enfant", IDENTITE),
            ("Responsables déclarés", RESPONSABLES),
            ("Décisions", DECISIONS),
            ("Avis", AVIS),
            ("Pièces", PIECES),
            ("Recours", RECOURS),
            ("Chronologie", CHRONOLOGIE),
        ] {
            let lignes: Vec<String> = sqlx::query_scalar(requete)
                .bind(etab)
                .bind(id)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
            sections.push(SectionJustification {
                titre: titre.to_string(),
                lignes,
            });
        }
        drop(tx);
        self.tracer_acces_sensible(
            etab,
            actor,
            role,
            d.eleve_id,
            "export",
            "justification_inscription",
            "Dossier de justification d'une décision produit",
        )
        .await?;
        Ok(JustificationDto {
            titre: identite,
            filigrane: format!(
                "Document confidentiel produit le {quand} par {}",
                qui.unwrap_or_default()
            ),
            sections,
        })
    }
}
