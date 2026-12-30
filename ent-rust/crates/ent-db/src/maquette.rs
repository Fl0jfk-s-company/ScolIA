//! Socle 5, lots S10 et S11 : maquette horaire, dotation en heures, comparaison des besoins et exports de la
//! structure. Aucune règle nationale codée : l'établissement saisit ses volumes.

use chrono::NaiveDate;
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

use crate::ref_commun::{db, introuvable, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use crate::voyages::champ_csv;

const NATURES: [&str; 3] = ["heures_poste", "heures_supplementaires", "autre"];

#[derive(Debug, Clone, Deserialize)]
pub struct MaquetteSaisie {
    pub annee_id: Uuid,
    pub offre_id: Uuid,
    pub niveau_id: Option<Uuid>,
    pub heures_eleve: f64,
    #[serde(default)]
    pub heures_dedoublement: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DotationSaisie {
    pub annee_id: Uuid,
    pub nature: String,
    pub heures: f64,
    pub source: Option<String>,
    pub notifiee_le: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct LigneMaquette {
    pub id: Uuid,
    pub offre_id: Uuid,
    pub offre: String,
    pub niveau_id: Option<Uuid>,
    pub niveau: Option<String>,
    pub heures_eleve: f64,
    pub heures_dedoublement: f64,
    /// Classes (enseignement en classe entière) ou groupes ouverts concernés.
    pub structures: i64,
    pub besoin: f64,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct LigneDotation {
    pub id: Uuid,
    pub nature: String,
    pub heures: f64,
    pub source: Option<String>,
    pub notifiee_le: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TableauHeures {
    pub maquette: Vec<LigneMaquette>,
    pub dotation: Vec<LigneDotation>,
    pub besoin_total: f64,
    pub dotation_totale: f64,
    /// Dotation moins besoin : négatif, il manque des heures.
    pub ecart: f64,
    /// Heures des cours ouverts de l'année (ce qui est réellement posé).
    pub heures_cours: f64,
    pub cours_sans_heures: i64,
}

fn saisie_fausse(m: &'static str) -> EntDbError {
    EntDbError::SaisieInvalide(m)
}

fn heures_valides(h: f64, min: f64, max: f64) -> Result<f64, EntDbError> {
    if h.is_finite() && h >= min && h <= max {
        Ok((h * 100.0).round() / 100.0)
    } else {
        Err(saisie_fausse("nombre d'heures hors des limites"))
    }
}

async fn tx(e: &PgEnt, a: &Acteur<'_>) -> Result<TenantTx<'static>, EntDbError> {
    TenantTx::begin(e.pool(), a.etablissement_id)
        .await
        .map_err(db)
}

async fn annee_ouverte(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    annee: Uuid,
) -> Result<(), EntDbError> {
    let cloturee: Option<bool> = sqlx::query_scalar(
        "SELECT cloturee_le IS NOT NULL FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(annee)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    match cloturee {
        None => Err(introuvable()),
        Some(true) => Err(saisie_fausse("année clôturée")),
        Some(false) => Ok(()),
    }
}

impl PgEnt {
    pub async fn structure_heures(
        &self,
        a: &Acteur<'_>,
        annee_id: Uuid,
    ) -> Result<TableauHeures, EntDbError> {
        self.exiger_referentiel(a, Action::ReferentielLire).await?;
        let etab = a.etablissement_id;
        let mut t = tx(self, a).await?;
        let mut maquette: Vec<LigneMaquette> = sqlx::query_as(
            "SELECT m.id, m.offre_id, o.libelle AS offre, m.niveau_id, n.libelle AS niveau,
                    m.heures_eleve::float8 AS heures_eleve, m.heures_dedoublement::float8 AS heures_dedoublement,
                    CASE WHEN o.public_type = 'classe' THEN
                      (SELECT count(*) FROM ent_classe c
                        WHERE c.etablissement_id = $1 AND c.annee_id = m.annee_id AND c.archivee_le IS NULL
                          AND (m.niveau_id IS NULL OR c.niveau_id = m.niveau_id)
                          -- La ligne « tous les niveaux » ne recompte pas un niveau qui a sa propre ligne.
                          AND (m.niveau_id IS NOT NULL OR NOT EXISTS (
                                SELECT 1 FROM ent_maquette_horaire p
                                 WHERE p.etablissement_id = $1 AND p.annee_id = m.annee_id
                                   AND p.offre_id = m.offre_id AND p.niveau_id = c.niveau_id)))
                    ELSE
                      (SELECT count(*) FROM ent_groupe g
                        WHERE g.etablissement_id = $1 AND g.annee_id = m.annee_id
                          AND EXISTS (SELECT 1 FROM ent_offre_groupe og
                                       WHERE og.etablissement_id = $1 AND og.offre_id = m.offre_id
                                         AND og.groupe_id = g.id)
                          AND (g.ferme_le IS NULL OR g.ferme_le >= ent_aujourdhui_etab($1))
                          AND (m.niveau_id IS NULL OR EXISTS (
                                SELECT 1 FROM ent_groupe_classe gc JOIN ent_classe c
                                    ON c.etablissement_id = gc.etablissement_id AND c.id = gc.classe_id
                                 WHERE gc.etablissement_id = $1 AND gc.groupe_id = g.id AND c.niveau_id = m.niveau_id))
                          AND (m.niveau_id IS NOT NULL OR NOT EXISTS (
                                SELECT 1 FROM ent_maquette_horaire p
                                  JOIN ent_classe c ON c.etablissement_id = p.etablissement_id AND c.niveau_id = p.niveau_id
                                  JOIN ent_groupe_classe gc ON gc.etablissement_id = c.etablissement_id AND gc.classe_id = c.id
                                 WHERE p.etablissement_id = $1 AND p.annee_id = m.annee_id
                                   AND p.offre_id = m.offre_id AND gc.groupe_id = g.id)))
                    END AS structures,
                    0::float8 AS besoin
               FROM ent_maquette_horaire m
               JOIN ent_offre_enseignement o ON o.etablissement_id = m.etablissement_id AND o.id = m.offre_id
               LEFT JOIN ent_niveau n ON n.etablissement_id = m.etablissement_id AND n.id = m.niveau_id
              WHERE m.etablissement_id = $1 AND m.annee_id = $2
              ORDER BY n.libelle NULLS FIRST, o.libelle",
        )
        .bind(etab)
        .bind(annee_id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        for l in &mut maquette {
            l.besoin = (l.heures_eleve + l.heures_dedoublement) * l.structures as f64;
        }
        let dotation: Vec<LigneDotation> = sqlx::query_as(
            "SELECT id, nature, heures::float8 AS heures, source, notifiee_le FROM ent_dotation
              WHERE etablissement_id = $1 AND annee_id = $2 AND annulee_le IS NULL ORDER BY cree_le",
        )
        .bind(etab)
        .bind(annee_id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let (heures_cours, cours_sans_heures): (f64, i64) = sqlx::query_as(
            "SELECT coalesce(sum(heures_hebdo), 0)::float8, count(*) FILTER (WHERE heures_hebdo IS NULL)
               FROM ent_cours
              WHERE etablissement_id = $1 AND annee_id = $2
                AND (ferme_le IS NULL OR ferme_le >= ent_aujourdhui_etab($1))",
        )
        .bind(etab)
        .bind(annee_id)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        let besoin_total: f64 = maquette.iter().map(|l| l.besoin).sum();
        let dotation_totale: f64 = dotation.iter().map(|l| l.heures).sum();
        Ok(TableauHeures {
            maquette,
            dotation,
            besoin_total,
            dotation_totale,
            ecart: dotation_totale - besoin_total,
            heures_cours,
            cours_sans_heures,
        })
    }

    /// Une ligne par enseignement et par niveau : la saisir de nouveau la remplace.
    pub async fn structure_maquette_definir(
        &self,
        a: &Acteur<'_>,
        s: MaquetteSaisie,
    ) -> Result<(), EntDbError> {
        self.exiger_referentiel(a, Action::ReferentielGerer).await?;
        let h = heures_valides(s.heures_eleve, 0.25, 40.0)?;
        let d = heures_valides(s.heures_dedoublement, 0.0, 40.0)?;
        let etab = a.etablissement_id;
        let mut t = tx(self, a).await?;
        annee_ouverte(&mut t, etab, s.annee_id).await?;
        let offre: Option<i32> = sqlx::query_scalar(
            "SELECT 1 FROM ent_offre_enseignement WHERE etablissement_id = $1 AND id = $2 AND annee_id = $3",
        )
        .bind(etab)
        .bind(s.offre_id)
        .bind(s.annee_id)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?;
        offre.ok_or_else(introuvable)?;
        if let Some(n) = s.niveau_id {
            let connu: Option<i32> = sqlx::query_scalar(
                "SELECT 1 FROM ent_niveau WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(n)
            .fetch_optional(&mut *t)
            .await
            .map_err(db)?;
            connu.ok_or_else(introuvable)?;
        }
        sqlx::query(
            "INSERT INTO ent_maquette_horaire
               (id, etablissement_id, annee_id, offre_id, niveau_id, heures_eleve, heures_dedoublement, modifie_par)
             VALUES ($1,$2,$3,$4,$5,$6::float8::numeric,$7::float8::numeric,$8)
             ON CONFLICT (etablissement_id, annee_id, offre_id, niveau_id) DO UPDATE
               SET heures_eleve = EXCLUDED.heures_eleve, heures_dedoublement = EXCLUDED.heures_dedoublement,
                   modifie_le = now(), modifie_par = EXCLUDED.modifie_par",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(s.annee_id)
        .bind(s.offre_id)
        .bind(s.niveau_id)
        .bind(h)
        .bind(d)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)
    }

    pub async fn structure_maquette_retirer(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.exiger_referentiel(a, Action::ReferentielGerer).await?;
        let mut t = tx(self, a).await?;
        let annee: Uuid = sqlx::query_scalar(
            "SELECT annee_id FROM ent_maquette_horaire WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        annee_ouverte(&mut t, a.etablissement_id, annee).await?;
        let n =
            sqlx::query("DELETE FROM ent_maquette_horaire WHERE etablissement_id = $1 AND id = $2")
                .bind(a.etablissement_id)
                .bind(id)
                .execute(&mut *t)
                .await
                .map_err(db)?
                .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        t.commit().await.map_err(db)
    }

    pub async fn structure_dotation_ajouter(
        &self,
        a: &Acteur<'_>,
        s: DotationSaisie,
    ) -> Result<(), EntDbError> {
        self.exiger_referentiel(a, Action::ReferentielGerer).await?;
        if !NATURES.contains(&s.nature.as_str()) {
            return Err(saisie_fausse("nature de dotation inconnue"));
        }
        let h = heures_valides(s.heures, 0.25, 99_999.0)?;
        let source = s
            .source
            .map(|v| v.trim().chars().take(200).collect::<String>());
        let mut t = tx(self, a).await?;
        annee_ouverte(&mut t, a.etablissement_id, s.annee_id).await?;
        sqlx::query(
            "INSERT INTO ent_dotation (id, etablissement_id, annee_id, nature, heures, source, notifiee_le, cree_par)
             VALUES ($1,$2,$3,$4,$5::float8::numeric,$6,$7,$8)",
        )
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(s.annee_id)
        .bind(&s.nature)
        .bind(h)
        .bind(source.filter(|v| !v.is_empty()))
        .bind(s.notifiee_le)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)
    }

    /// La ligne reste en base (historique), elle ne compte plus.
    pub async fn structure_dotation_annuler(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.exiger_referentiel(a, Action::ReferentielGerer).await?;
        let mut t = tx(self, a).await?;
        let annee: Uuid = sqlx::query_scalar(
            "SELECT annee_id FROM ent_dotation WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        annee_ouverte(&mut t, a.etablissement_id, annee).await?;
        let n = sqlx::query(
            "UPDATE ent_dotation SET annulee_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND annulee_le IS NULL",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .execute(&mut *t)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        t.commit().await.map_err(db)
    }

    /// STR-S11 : export CSV (`classes`, `groupes`, `cours`, `salles`) de l'année, avec les effectifs du jour.
    /// Aucune donnée d'élève : des structures et des nombres.
    pub async fn structure_export_csv(
        &self,
        a: &Acteur<'_>,
        annee_id: Uuid,
        quoi: &str,
    ) -> Result<String, EntDbError> {
        self.exiger_referentiel(a, Action::ReferentielLire).await?;
        let etab = a.etablissement_id;
        let (entete, sql): (&str, &str) = match quoi {
            "classes" => (
                "Code;Libellé;Niveau;Effectif",
                "SELECT c.code, c.libelle, coalesce(n.libelle, ''),
                        (SELECT count(*) FROM ent_affectation m
                          WHERE m.etablissement_id = $1 AND m.classe_id = c.id
                            AND m.date_debut <= ent_aujourdhui_etab($1)
                            AND (m.date_fin IS NULL OR m.date_fin >= ent_aujourdhui_etab($1)))::text
                   FROM ent_classe c LEFT JOIN ent_niveau n
                     ON n.etablissement_id = c.etablissement_id AND n.id = c.niveau_id
                  WHERE c.etablissement_id = $1 AND c.annee_id = $2 AND c.archivee_le IS NULL
                  ORDER BY c.code",
            ),
            "groupes" => (
                "Code;Libellé;Nature;Effectif",
                "SELECT g.code, g.libelle, g.nature,
                        (SELECT count(*) FROM ent_affectation m
                          WHERE m.etablissement_id = $1 AND m.groupe_id = g.id
                            AND m.date_debut <= ent_aujourdhui_etab($1)
                            AND (m.date_fin IS NULL OR m.date_fin >= ent_aujourdhui_etab($1)))::text
                   FROM ent_groupe g WHERE g.etablissement_id = $1 AND g.annee_id = $2 ORDER BY g.code",
            ),
            "cours" => (
                "Cours;Classe;Groupe;Heures par semaine",
                "SELECT k.libelle, coalesce(c.code, ''), coalesce(g.code, ''), coalesce(k.heures_hebdo::text, '')
                   FROM ent_cours k
                   LEFT JOIN ent_classe c ON c.etablissement_id = k.etablissement_id AND c.id = k.classe_id
                   LEFT JOIN ent_groupe g ON g.etablissement_id = k.etablissement_id AND g.id = k.groupe_id
                  WHERE k.etablissement_id = $1 AND k.annee_id = $2
                    AND (k.ferme_le IS NULL OR k.ferme_le >= ent_aujourdhui_etab($1))
                  ORDER BY c.code NULLS LAST, g.code, k.libelle",
            ),
            "salles" => (
                "Code;Libellé;Capacité;Type",
                "SELECT s.code, s.libelle, coalesce(s.capacite::text, ''), s.type
                   FROM ent_salle s
                  WHERE s.etablissement_id = $1 AND s.ferme_le IS NULL AND $2::uuid IS NOT NULL
                  ORDER BY s.code",
            ),
            _ => return Err(saisie_fausse("export inconnu")),
        };
        let mut t = tx(self, a).await?;
        let lignes: Vec<(String, String, String, String)> = sqlx::query_as(sql)
            .bind(etab)
            .bind(annee_id)
            .fetch_all(&mut *t)
            .await
            .map_err(db)?;
        t.commit().await.map_err(db)?;
        let mut csv = format!("{entete}\r\n");
        for (x, y, z, w) in lignes {
            let ligne = [x, y, z, w].map(|v| champ_csv(&v)).join(";");
            csv.push_str(&ligne);
            csv.push_str("\r\n");
        }
        Ok(csv)
    }
}
