//! Socle 38 examens, lot EX16 (`38_EXAMENS.md` §16) : les deux lectures de l'assistant, sans modèle.
//!
//! - **Contrôle des plans** : les contrôles déterministes de EXA-133 sur les épreuves à venir, comptés par problème. Aucun
//!   nom d'élève, aucun sujet, aucune note.
//! - **Mesures dans ma salle** : pour le surveillant affecté, numéro de table, mesure à appliquer et heure de fin de la salle.
//!   Jamais le motif, ni le nom (R-EX14, R-EX27).

use uuid::Uuid;

use crate::ref_commun::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Épreuves à venir contrôlées au plus en une demande.
const EPREUVES_MAX: i64 = 20;

fn probleme_en_clair(code: &str) -> &str {
    match code {
        "aucune_salle" => "aucune salle",
        "candidat_sans_place" => "candidat sans place",
        "salle_sans_responsable" => "salle sans responsable",
        "salle_sans_surveillant" => "salle sans surveillant",
        "capacite_depassee" => "salle au-delà de sa capacité",
        "voisins_adjacents" => "voisins à séparer assis côte à côte",
        "mesure_salle_non_servie" => "salle à part non servie",
        "mesure_temps_non_servie" => "temps majoré non servi",
        autre => autre,
    }
}

/// Jour et heure à l'heure de l'établissement (outre-mer compris).
const FORMAT_QUAND: &str = r#"'DD/MM à HH24 "h" MI'"#;

impl PgEnt {
    /// Liste des problèmes des épreuves à venir, à reformuler par l'assistant (gestion des examens seulement).
    pub(crate) async fn examens_ia_controle(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<(String, u32), EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let epreuves: Vec<(Uuid, String, String)> = sqlx::query_as(&format!(
            "SELECT id, libelle, to_char(debut AT TIME ZONE ent_internat_fuseau($1), {FORMAT_QUAND}) FROM ent_exa_epreuve
              WHERE etablissement_id = $1 AND etat = 'prevue' AND debut >= now() ORDER BY debut, id LIMIT $2"))
            .bind(etab).bind(EPREUVES_MAX).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        if epreuves.is_empty() {
            return Ok(("Aucune épreuve à venir à contrôler.".into(), 1));
        }
        let mut lignes = Vec::with_capacity(epreuves.len());
        for (id, libelle, debut) in &epreuves {
            let c = self.examens_controle_for_actor(etab, acteur, role, *id).await?;
            let mut comptes: std::collections::BTreeMap<&str, usize> = Default::default();
            for p in &c.problemes {
                *comptes.entry(p.code.as_str()).or_default() += 1;
            }
            let detail = if c.pret {
                "tout est prêt".to_string()
            } else {
                comptes.iter().map(|(code, n)| format!("{} ({n})", probleme_en_clair(code))).collect::<Vec<_>>().join(", ")
            };
            lignes.push(format!("{libelle}, {debut} : {detail}."));
        }
        let n = u32::try_from(lignes.len()).unwrap_or(u32::MAX);
        Ok((format!("Contrôle des plans des épreuves à venir.\n- {}", lignes.join("\n- ")), n))
    }

    /// Les mesures à appliquer dans les salles que la personne surveille : table, mesure, heure de fin. Jamais de motif.
    pub(crate) async fn examens_ia_mesures(&self, etab: Uuid, acteur: Uuid) -> Result<(String, u32), EntDbError> {
        let salles = self.examens_mes_surveillances_for_actor(etab, acteur).await?;
        if salles.is_empty() {
            return Ok(("Vous n'avez aucune surveillance à venir.".into(), 1));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut lignes = Vec::new();
        for s in salles.iter().take(EPREUVES_MAX as usize) {
            let mesures: Vec<(i16, String)> = sqlx::query_as(
                "SELECT p.numero_table, string_agg(r.libelle, ', ' ORDER BY r.ordre, r.libelle)
                   FROM ent_exa_place p
                   JOIN ent_exa_candidat c ON c.etablissement_id = p.etablissement_id AND c.id = p.candidat_id AND c.retire_le IS NULL AND c.statut = 'inscrit'
                   JOIN ent_exa_mesure_application m ON m.etablissement_id = p.etablissement_id AND m.candidat_id = p.candidat_id
                   JOIN ent_exa_mesure_ref r ON r.etablissement_id = m.etablissement_id AND r.id = m.mesure_ref_id
                  WHERE p.etablissement_id = $1 AND p.salle_epreuve_id = $2
                  GROUP BY p.numero_table ORDER BY p.numero_table LIMIT 200")
                .bind(etab).bind(s.salle_epreuve_id).fetch_all(&mut *tx).await.map_err(db)?;
            let detail = if mesures.is_empty() {
                "aucune mesure particulière".to_string()
            } else {
                mesures.iter().map(|(t, m)| format!("table {t} : {m}")).collect::<Vec<_>>().join(" ; ")
            };
            let (debut, fin): (String, String) = sqlx::query_as(&format!(
                "SELECT to_char($2::timestamptz AT TIME ZONE ent_internat_fuseau($1), {FORMAT_QUAND}),
                        to_char($3::timestamptz AT TIME ZONE ent_internat_fuseau($1), {FORMAT_QUAND})"))
                .bind(etab).bind(s.debut).bind(s.fin).fetch_one(&mut *tx).await.map_err(db)?;
            lignes.push(format!("{}, salle {}, {debut} (fin de salle {fin}) : {detail}.", s.libelle_epreuve, s.salle));
        }
        tx.commit().await.map_err(db)?;
        let n = u32::try_from(lignes.len()).unwrap_or(u32::MAX);
        Ok((format!("Mesures à appliquer dans vos salles.\n- {}", lignes.join("\n- ")), n))
    }
}
