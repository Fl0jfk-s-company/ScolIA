//! Socle 48 (comptabilité), lots CG1 et CG11 (début) : l'**analytique à axes fixes** (`§16`, D-048, migration 2965).
//!
//! Quatre axes livrés avec l'entité : **activité** (enseignement, restauration, internat, pastorale, séjours, périscolaire, location,
//! administration générale), **séjour** (une section par séjour du socle 42), **pôle ou discipline**, **site**. L'établissement ajoute
//! des sections, jamais des axes. Une ligne de charge ou de produit (classes 6 et 7) se répartit entre les sections d'un axe, en
//! brouillard seulement ; la répartition couvre exactement le montant de la ligne (contrôlé à la validation) et devient immuable avec
//! l'écriture. Le **réalisé** par section se lit sur les écritures validées.
//!
//! Hors de ce lot (CG11) : clés de répartition des charges communes (surface, effectifs), coûts de revient (élève, repas, nuitée),
//! répartition automatique des faits des socles 24 et 25 par nature d'article, synthèses séjour et APEL.

use crate::comptabilite::entite_id;
use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Utc};
use ent_auth::Action;
use ent_types::comptabilite::*;
use sqlx::PgConnection;
use std::collections::BTreeSet;
use uuid::Uuid;

const AXES: [(&str, &str); 4] = [
    ("activite", "Activité"),
    ("sejour", "Séjour"),
    ("pole", "Pôle ou discipline"),
    ("site", "Site"),
];

const ACTIVITES: [(&str, &str); 8] = [
    ("enseignement", "Enseignement"),
    ("restauration", "Restauration"),
    ("internat", "Internat"),
    ("pastorale", "Pastorale"),
    ("sejours", "Séjours"),
    ("periscolaire", "Périscolaire"),
    ("location", "Location de salles"),
    ("administration", "Administration générale"),
];

/// Pose les axes fixes et les activités livrées (idempotent) ; appelé à la création de l'entité.
pub(crate) async fn semer_axes(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<(), EntDbError> {
    for (code, libelle) in AXES {
        sqlx::query(
            "INSERT INTO ent_cg_axe (id, etablissement_id, entite_id, code, libelle, cree_le) VALUES ($1, $2, $3, $4, $5, $6) \
             ON CONFLICT (etablissement_id, entite_id, code) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(entite)
        .bind(code)
        .bind(libelle)
        .bind(maintenant)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    let axe: Uuid = sqlx::query_scalar(
        "SELECT id FROM ent_cg_axe WHERE etablissement_id = $1 AND entite_id = $2 AND code = 'activite'",
    )
    .bind(etab)
    .bind(entite)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    for (code, libelle) in ACTIVITES {
        sqlx::query(
            "INSERT INTO ent_cg_section (id, etablissement_id, entite_id, axe_id, code, libelle, cree_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT (etablissement_id, axe_id, code) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(entite)
        .bind(axe)
        .bind(code)
        .bind(libelle)
        .bind(maintenant)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    Ok(())
}

/// Pose la part d'une ligne sur une section (écriture en brouillard, ligne de classe 6 ou 7). `axe_attendu` : refuse une section d'un
/// autre axe.
pub(crate) async fn poser_part(
    conn: &mut PgConnection,
    etab: Uuid,
    ligne: Uuid,
    section: Uuid,
    montant: i64,
    axe_attendu: Option<&str>,
    maintenant: DateTime<Utc>,
) -> Result<(), EntDbError> {
    let axe: Option<String> = sqlx::query_scalar(
        "SELECT a.code FROM ent_cg_section s JOIN ent_cg_axe a ON a.etablissement_id = s.etablissement_id AND a.id = s.axe_id \
          WHERE s.etablissement_id = $1 AND s.id = $2",
    )
    .bind(etab)
    .bind(section)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let axe = axe.ok_or_else(|| refus("section inconnue"))?;
    if axe_attendu.is_some_and(|a| a != axe) {
        return Err(refus("section d'un autre axe que celui attendu"));
    }
    sqlx::query(
        "INSERT INTO ent_cg_ecriture_analytique (id, etablissement_id, ligne_id, section_id, montant_centimes, cree_le) \
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(ligne)
    .bind(section)
    .bind(montant)
    .bind(maintenant)
    .execute(&mut *conn)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(d) if d.message().starts_with("analytique") => conflit("répartition analytique refusée par la base"),
        sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => conflit("section déjà posée sur cette ligne"),
        _ => db(e),
    })?;
    Ok(())
}

impl PgEnt {
    /// Pose les axes fixes d'une entité créée avant l'analytique (`comptabilite.parametrer`) ; sans effet s'ils existent.
    pub async fn cg_analytique_initialiser_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<AxeDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        semer_axes(&mut tx, etab, entite, maintenant).await?;
        let axes = axes_de(&mut tx, etab, entite).await?;
        tx.commit().await.map_err(db)?;
        Ok(axes)
    }

    /// Axes et sections (`comptabilite.lire`).
    pub async fn cg_axes_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<AxeDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let axes = axes_de(&mut tx, etab, entite).await?;
        tx.commit().await.map_err(db)?;
        Ok(axes)
    }

    /// Ajoute une section à un axe (`comptabilite.parametrer`) : un séjour, un pôle, un site. Jamais un axe (D-048).
    pub async fn cg_creer_section_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &CreerSectionBody,
        maintenant: DateTime<Utc>,
    ) -> Result<SectionDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteParametrer)
            .await?;
        let code = b.code.trim();
        if !(2..=40).contains(&code.len())
            || !code
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
        {
            return Err(refus(
                "code de section : 2 à 40 caractères, minuscules, chiffres et tiret bas",
            ));
        }
        let libelle = b.libelle.trim();
        if libelle.is_empty() || libelle.chars().count() > 120 {
            return Err(refus("libellé de section de 1 à 120 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let axe: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_cg_axe WHERE etablissement_id = $1 AND entite_id = $2 AND code = $3",
        )
        .bind(etab)
        .bind(entite)
        .bind(&b.axe_code)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let axe = axe.ok_or_else(|| refus("axe inconnu : activité, séjour, pôle ou site"))?;
        let nb: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_cg_section WHERE etablissement_id = $1 AND axe_id = $2",
        )
        .bind(etab)
        .bind(axe)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if nb >= 300 {
            return Err(conflit("300 sections au plus par axe"));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_cg_section (id, etablissement_id, entite_id, axe_id, code, libelle, cree_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(id)
        .bind(etab)
        .bind(entite)
        .bind(axe)
        .bind(code)
        .bind(libelle)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => conflit("cette section existe déjà sur l'axe"),
            _ => db(e),
        })?;
        crate::comptabilite::geste(
            &mut tx,
            etab,
            actor,
            "section_creee",
            Some(id),
            Some(&b.axe_code),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(SectionDto {
            id,
            code: code.into(),
            libelle: libelle.into(),
            actif: true,
            source_type: None,
        })
    }

    /// Active ou masque une section (`comptabilite.parametrer`) ; les répartitions passées restent lisibles.
    pub async fn cg_activer_section_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        section: Uuid,
        actif: bool,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query(
            "UPDATE ent_cg_section SET actif = $3 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(section)
        .bind(actif)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(crate::internat_nuit::refus("section inconnue"));
        }
        crate::comptabilite::geste(
            &mut tx,
            etab,
            actor,
            if actif {
                "section_activee"
            } else {
                "section_masquee"
            },
            Some(section),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Remplace la répartition d'une ligne sur l'axe des sections citées (`comptabilite.saisir`, CGA-240) : ligne de charge ou de
    /// produit d'une écriture en brouillard ; les parts, toutes d'un même axe, totalisent exactement le montant de la ligne.
    pub async fn cg_repartir_ligne_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        ligne: Uuid,
        b: &RepartirLigneBody,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteSaisir)
            .await?;
        if b.parts.is_empty() || b.parts.len() > 50 {
            return Err(refus("de 1 à 50 parts par ligne"));
        }
        if b.parts.iter().any(|p| p.montant_centimes <= 0) {
            return Err(refus("chaque part est strictement positive"));
        }
        let distinctes: BTreeSet<Uuid> = b.parts.iter().map(|p| p.section_id).collect();
        if distinctes.len() != b.parts.len() {
            return Err(refus("une section ne figure qu'une fois"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(String, i64, i16)> = sqlx::query_as(
            "SELECT e.etat, l.debit_centimes + l.credit_centimes, c.classe FROM ent_cg_ecriture_ligne l \
               JOIN ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id \
               JOIN ent_cg_compte c ON c.etablissement_id = l.etablissement_id AND c.id = l.compte_id \
              WHERE l.etablissement_id = $1 AND l.id = $2 FOR UPDATE OF l",
        )
        .bind(etab)
        .bind(ligne)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (etat, montant, classe) = l.ok_or_else(|| refus("ligne inconnue"))?;
        if etat != "brouillard" {
            return Err(conflit(
                "écriture validée : la répartition ne change plus (contrepasser)",
            ));
        }
        if !(6..=7).contains(&classe) {
            return Err(refus(
                "seules les lignes de charge et de produit (classes 6 et 7) se répartissent",
            ));
        }
        if b.parts.iter().map(|p| p.montant_centimes).sum::<i64>() != montant {
            return Err(refus("les parts totalisent le montant de la ligne"));
        }
        let ids: Vec<Uuid> = b.parts.iter().map(|p| p.section_id).collect();
        let axes: Vec<Uuid> = sqlx::query_scalar(
            "SELECT DISTINCT axe_id FROM ent_cg_section WHERE etablissement_id = $1 AND id = ANY($2)",
        )
        .bind(etab)
        .bind(&ids)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if axes.len() != 1 {
            return Err(refus(
                "toutes les sections d'une répartition relèvent du même axe",
            ));
        }
        sqlx::query(
            "DELETE FROM ent_cg_ecriture_analytique a USING ent_cg_section s \
              WHERE a.etablissement_id = $1 AND a.ligne_id = $2 AND s.etablissement_id = a.etablissement_id \
                AND s.id = a.section_id AND s.axe_id = $3",
        )
        .bind(etab)
        .bind(ligne)
        .bind(axes[0])
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for p in &b.parts {
            poser_part(
                &mut tx,
                etab,
                ligne,
                p.section_id,
                p.montant_centimes,
                None,
                maintenant,
            )
            .await?;
        }
        crate::comptabilite::geste(
            &mut tx,
            etab,
            actor,
            "ligne_repartie",
            Some(ligne),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Réalisé d'un exercice par section d'un axe (`comptabilite.lire`) : charges (classe 6) et produits (classe 7) nets des écritures
    /// **validées**, et ce qui n'a pas de section sur cet axe.
    pub async fn cg_realise_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        exercice: Uuid,
        axe_code: &str,
    ) -> Result<RealiseDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let axe: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_cg_axe WHERE etablissement_id = $1 AND entite_id = $2 AND code = $3",
        )
        .bind(etab)
        .bind(entite)
        .bind(axe_code)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let axe = axe.ok_or_else(|| refus("axe inconnu"))?;
        let ok: Option<bool> = sqlx::query_scalar(
            "SELECT true FROM ent_cg_exercice WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(exercice)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if ok.is_none() {
            return Err(refus("exercice inconnu"));
        }
        let lignes: Vec<(String, String, i64, i64)> = sqlx::query_as(
            "SELECT s.code, s.libelle, \
                    COALESCE(sum(CASE WHEN x.classe = 6 THEN CASE WHEN x.debit > 0 THEN x.part ELSE -x.part END END), 0)::BIGINT, \
                    COALESCE(sum(CASE WHEN x.classe = 7 THEN CASE WHEN x.credit > 0 THEN x.part ELSE -x.part END END), 0)::BIGINT \
               FROM ent_cg_section s \
               LEFT JOIN (SELECT a.section_id, c.classe, l.debit_centimes AS debit, l.credit_centimes AS credit, a.montant_centimes AS part \
                            FROM ent_cg_ecriture_analytique a \
                            JOIN ent_cg_ecriture_ligne l ON l.etablissement_id = a.etablissement_id AND l.id = a.ligne_id \
                            JOIN ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id \
                                 AND e.etat = 'validee' AND e.exercice_id = $3 \
                            JOIN ent_cg_compte c ON c.etablissement_id = l.etablissement_id AND c.id = l.compte_id \
                           WHERE a.etablissement_id = $1) x ON x.section_id = s.id \
              WHERE s.etablissement_id = $1 AND s.axe_id = $2 \
              GROUP BY s.code, s.libelle ORDER BY s.code",
        )
        .bind(etab)
        .bind(axe)
        .bind(exercice)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        // Total des écritures validées de l'exercice, réparties ou non.
        let (charges, produits): (i64, i64) = sqlx::query_as(
            "SELECT COALESCE(sum(CASE WHEN c.classe = 6 THEN CASE WHEN l.debit_centimes > 0 THEN l.debit_centimes ELSE -l.credit_centimes END END), 0)::BIGINT, \
                    COALESCE(sum(CASE WHEN c.classe = 7 THEN CASE WHEN l.credit_centimes > 0 THEN l.credit_centimes ELSE -l.debit_centimes END END), 0)::BIGINT \
               FROM ent_cg_ecriture_ligne l \
               JOIN ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id \
                    AND e.etat = 'validee' AND e.exercice_id = $2 \
               JOIN ent_cg_compte c ON c.etablissement_id = l.etablissement_id AND c.id = l.compte_id \
              WHERE l.etablissement_id = $1",
        )
        .bind(etab)
        .bind(exercice)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let (reparti_c, reparti_p) = lignes.iter().fold((0, 0), |(c, p), l| (c + l.2, p + l.3));
        Ok(RealiseDto {
            axe_code: axe_code.to_string(),
            sections: lignes
                .into_iter()
                .map(
                    |(section_code, section_libelle, charges_centimes, produits_centimes)| {
                        RealiseSectionDto {
                            section_code,
                            section_libelle,
                            charges_centimes,
                            produits_centimes,
                        }
                    },
                )
                .collect(),
            charges_non_reparties_centimes: charges - reparti_c,
            produits_non_repartis_centimes: produits - reparti_p,
        })
    }
}

async fn axes_de(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
) -> Result<Vec<AxeDto>, EntDbError> {
    let axes: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT id, code, libelle FROM ent_cg_axe WHERE etablissement_id = $1 AND entite_id = $2 ORDER BY code",
    )
    .bind(etab)
    .bind(entite)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let sections: Vec<(Uuid, Uuid, String, String, bool, Option<String>)> = sqlx::query_as(
        "SELECT id, axe_id, code, libelle, actif, source_type FROM ent_cg_section WHERE etablissement_id = $1 AND entite_id = $2 \
          ORDER BY code",
    )
    .bind(etab)
    .bind(entite)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(axes
        .into_iter()
        .map(|(id, code, libelle)| AxeDto {
            id,
            code,
            libelle,
            sections: sections
                .iter()
                .filter(|s| s.1 == id)
                .map(|s| SectionDto {
                    id: s.0,
                    code: s.2.clone(),
                    libelle: s.3.clone(),
                    actif: s.4,
                    source_type: s.5.clone(),
                })
                .collect(),
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn axes_et_activites_livres() {
        // Quatre axes fixes (D-048) ; les codes passent le contrôle de la base.
        assert_eq!(AXES.len(), 4);
        for (c, l) in AXES.iter().chain(ACTIVITES.iter()) {
            assert!(
                (2..=40).contains(&c.len())
                    && c.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'),
                "{c}"
            );
            assert!(!l.is_empty());
        }
        let uniques: BTreeSet<&str> = ACTIVITES.iter().map(|a| a.0).collect();
        assert_eq!(uniques.len(), ACTIVITES.len());
    }
}
