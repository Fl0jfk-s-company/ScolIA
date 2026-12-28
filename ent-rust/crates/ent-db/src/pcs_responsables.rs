//! **Profession des responsables** (migration 7934) : la catégorie socioprofessionnelle des responsables légaux, qui sert
//! à l'indice de position sociale. Facultative : rien n'est bloqué sans elle. Saisie : `personnes.gerer` ; l'export
//! nominatif demande en plus `eleves.exporter` et laisse une trace.

use chrono::NaiveDate;
use ent_auth::Action;
use ent_types::obligations::*;
use uuid::Uuid;

use crate::internat_nuit::{db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Responsables légaux d'un élève présent : une ligne par personne.
const RESPONSABLES: &str = "SELECT p.id, p.nom, COALESCE(p.prenom, '') AS prenom,
        string_agg(DISTINCT e.prenom || ' ' || e.nom, ', ') AS eleves, s.code, s.profession
   FROM ent_eleve_lien l
   JOIN ent_eleve e ON e.etablissement_id = l.etablissement_id AND e.id = l.eleve_id AND e.status = 'actif'
        AND e.fusionne_dans IS NULL AND NOT ent_eleve_confidentiel(l.etablissement_id, e.id)
   JOIN ent_personne p ON p.etablissement_id = l.etablissement_id AND p.id = l.personne_id AND p.fusionnee_dans IS NULL
   LEFT JOIN ent_personne_pcs s ON s.etablissement_id = p.etablissement_id AND s.personne_id = p.id
  WHERE l.etablissement_id = $1 AND l.autorite_parentale AND l.suspendu_le IS NULL
    AND (l.date_fin IS NULL OR l.date_fin >= ent_aujourdhui_etab($1))
  GROUP BY p.id, p.nom, p.prenom, s.code, s.profession";

type Rang = (Uuid, String, String, String, Option<i16>, Option<String>);

impl PgEnt {
    pub async fn pcs_liste_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        recherche: &str,
    ) -> Result<ListePcsDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PersonnesGerer)
            .await?;
        let motif = recherche.trim().to_lowercase();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (total, renseignes): (i64, i64) = sqlx::query_as(&format!(
            "SELECT count(*), count(r.code) FROM ({RESPONSABLES}) r"
        ))
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let rangs: Vec<Rang> = sqlx::query_as(&format!(
            "SELECT * FROM ({RESPONSABLES}) r
              WHERE $2 = '' OR strpos(lower(r.nom || ' ' || r.prenom || ' ' || r.eleves), $2) > 0
              ORDER BY (r.code IS NOT NULL), lower(r.nom), lower(r.prenom), r.id LIMIT 200"
        ))
        .bind(etab)
        .bind(&motif)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(ListePcsDto {
            total,
            renseignes,
            responsables: rangs
                .into_iter()
                .map(
                    |(personne_id, nom, prenom, eleves, code, profession)| ResponsablePcsDto {
                        personne_id,
                        nom,
                        prenom,
                        eleves,
                        code,
                        profession,
                    },
                )
                .collect(),
        })
    }

    pub async fn pcs_saisir_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &SaisiePcsBody,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PersonnesGerer)
            .await?;
        if b.code.is_some_and(|c| !CODES_PCS.iter().any(|x| x.0 == c)) {
            return Err(refus("catégorie socioprofessionnelle inconnue"));
        }
        let profession = b
            .profession
            .as_deref()
            .map(str::trim)
            .filter(|p| !p.is_empty());
        if profession.is_some_and(|p| p.chars().count() > 120) {
            return Err(refus("profession : 120 caractères au plus"));
        }
        // Sans catégorie, la ligne s'efface : ne pas perdre en silence la profession écrite à côté.
        if b.code.is_none() && profession.is_some() {
            return Err(refus("choisissez la catégorie de cette profession"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Seuls les responsables d'un élève : jamais une profession posée sur un autre contact.
        let responsable: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve_lien l JOIN ent_personne p
                 ON p.etablissement_id = l.etablissement_id AND p.id = l.personne_id AND p.fusionnee_dans IS NULL
              WHERE l.etablissement_id = $1 AND l.personne_id = $2 AND l.autorite_parentale)",
        )
        .bind(etab)
        .bind(b.personne_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !responsable {
            return Err(crate::vie_scolaire::introuvable());
        }
        match b.code {
            Some(code) => {
                sqlx::query(
                    "INSERT INTO ent_personne_pcs (etablissement_id, personne_id, code, profession, saisi_par)
                     VALUES ($1,$2,$3,$4,$5)
                     ON CONFLICT (etablissement_id, personne_id) DO UPDATE
                        SET code = EXCLUDED.code, profession = EXCLUDED.profession, saisi_par = EXCLUDED.saisi_par, saisi_le = now()",
                )
                .bind(etab)
                .bind(b.personne_id)
                .bind(code)
                .bind(profession)
                .bind(actor)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
            None => {
                sqlx::query(
                    "DELETE FROM ent_personne_pcs WHERE etablissement_id = $1 AND personne_id = $2",
                )
                .bind(etab)
                .bind(b.personne_id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Une ligne par élève présent et par responsable, pour la saisie au système du ministère.
    pub async fn pcs_csv_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<u8>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PersonnesGerer)
            .await?;
        self.fin_exiger(etab, actor, role, Action::ElevesExporter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(String, String, Option<NaiveDate>, String, String, Option<i16>)> = sqlx::query_as(
            "SELECT e.nom, e.prenom, e.date_naissance, p.nom, COALESCE(p.prenom, ''), s.code
               FROM ent_eleve_lien l
               JOIN ent_eleve e ON e.etablissement_id = l.etablissement_id AND e.id = l.eleve_id AND e.status = 'actif'
                    AND e.fusionne_dans IS NULL AND NOT ent_eleve_confidentiel(l.etablissement_id, e.id)
               JOIN ent_personne p ON p.etablissement_id = l.etablissement_id AND p.id = l.personne_id AND p.fusionnee_dans IS NULL
               LEFT JOIN ent_personne_pcs s ON s.etablissement_id = p.etablissement_id AND s.personne_id = p.id
              WHERE l.etablissement_id = $1 AND l.autorite_parentale AND l.suspendu_le IS NULL
                AND (l.date_fin IS NULL OR l.date_fin >= ent_aujourdhui_etab($1))
              ORDER BY e.nom, e.prenom, e.id, p.nom, p.prenom",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let libelle = format!(
            "Export des professions des responsables ({} lignes)",
            l.len()
        );
        self.tracer_consultation(
            etab,
            actor,
            role,
            None,
            "professions_responsables",
            &libelle,
            false,
        )
        .await?;
        // Une cellule qui commence comme une formule de tableur est neutralisée.
        let cellule = |s: &str| {
            let s = s.replace('"', "\"\"");
            let garde = if s.starts_with(['=', '+', '-', '@', '\t']) {
                "'"
            } else {
                ""
            };
            format!("\"{garde}{s}\"")
        };
        let mut csv = String::from("\u{feff}Nom élève;Prénom élève;Naissance;Nom responsable;Prénom responsable;Code PCS\r\n");
        for (nom, prenom, naissance, rnom, rprenom, code) in l {
            let naissance = naissance
                .map(|d| d.format("%d/%m/%Y").to_string())
                .unwrap_or_default();
            let code = code.map(|c| c.to_string()).unwrap_or_default();
            csv.push_str(&format!(
                "{};{};{naissance};{};{};{code}\r\n",
                cellule(&nom),
                cellule(&prenom),
                cellule(&rnom),
                cellule(&rprenom)
            ));
        }
        Ok(csv.into_bytes())
    }
}
