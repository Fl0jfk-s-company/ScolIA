//! Socle 48 (comptabilité), lot CG11 (suite) : **clés de répartition** des charges communes, **unités d'œuvre**, **coûts de revient**
//! et **synthèses** par section (`§16`, migration 2978).
//!
//! Une clé (surface, effectifs, manuelle) porte un poids par section d'un même axe ; l'appliquer à une ligne de charge ou de produit
//! en brouillard la répartit au prorata des poids, **à la somme exacte** (plus grand reste). Une unité d'œuvre (repas, nuitée, élève,
//! jour) donne la quantité d'une section sur un exercice ; le coût de revient d'une unité est les charges validées de la section
//! divisées par cette quantité. La synthèse d'un axe joint le réalisé, les unités et les coûts ; l'invariant « somme analytique =
//! somme comptable » se lit dans les montants non répartis. Aucune donnée nominative.
//!
//! Hors de ce lot : répartition automatique des faits des socles 24 et 25 par nature d'article, indicateurs au pilotage (47) avec
//! seuil de diffusion, emploi des contributions (APEL).

use crate::comptabilite::{entite_id, geste};
use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Utc};
use ent_auth::Action;
use ent_types::comptabilite::*;
use std::collections::BTreeSet;
use uuid::Uuid;

/// Répartit `montant` au prorata des `poids`, la somme des parts valant exactement `montant` (méthode du plus grand reste ; à reste
/// égal, la part de rang le plus petit passe d'abord). Les poids sont strictement positifs.
pub(crate) fn repartir_proportionnel(montant: i64, poids: &[i64]) -> Vec<i64> {
    let total: i128 = poids.iter().map(|p| i128::from(*p)).sum();
    if total == 0 || montant <= 0 {
        return vec![0; poids.len()];
    }
    let mut parts: Vec<i64> = Vec::with_capacity(poids.len());
    let mut restes: Vec<(i128, usize)> = Vec::with_capacity(poids.len());
    for (i, p) in poids.iter().enumerate() {
        let num = i128::from(montant) * i128::from(*p);
        parts.push(i64::try_from(num / total).unwrap_or(i64::MAX));
        restes.push((num % total, i));
    }
    let reste: i64 = montant - parts.iter().sum::<i64>();
    restes.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    for (_, i) in restes.into_iter().take(usize::try_from(reste).unwrap_or(0)) {
        parts[i] += 1;
    }
    parts
}

impl PgEnt {
    /// Définit ou remplace une clé de répartition (`comptabilite.parametrer`) : poids par section, toutes d'un même axe et actives.
    pub async fn cg_definir_cle_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &DefinirCleBody,
        maintenant: DateTime<Utc>,
    ) -> Result<CleRepartitionDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteParametrer)
            .await?;
        let code = b.code.trim();
        let libelle = b.libelle.trim();
        if code.len() < 2
            || code.len() > 40
            || !code
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
        {
            return Err(refus("code de clé : 2 à 40 caractères a-z, 0-9 ou _"));
        }
        if libelle.is_empty() || libelle.chars().count() > 120 {
            return Err(refus("libellé de clé de 1 à 120 caractères"));
        }
        if !matches!(b.mode.as_str(), "surface" | "effectifs" | "manuelle") {
            return Err(refus("mode de clé : surface, effectifs ou manuelle"));
        }
        if b.parts.len() < 2 || b.parts.len() > 50 {
            return Err(refus("une clé répartit entre 2 et 50 sections"));
        }
        if b.parts
            .iter()
            .any(|p| p.poids <= 0 || p.poids > 1_000_000_000)
        {
            return Err(refus("chaque poids est strictement positif"));
        }
        let ids: BTreeSet<Uuid> = b.parts.iter().map(|p| p.section_id).collect();
        if ids.len() != b.parts.len() {
            return Err(refus("une section ne figure qu'une fois"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let liste: Vec<Uuid> = ids.iter().copied().collect();
        let sections: Vec<(Uuid, bool)> = sqlx::query_as(
            "SELECT axe_id, actif FROM ent_cg_section WHERE etablissement_id = $1 AND entite_id = $2 AND id = ANY($3)",
        )
        .bind(etab)
        .bind(entite)
        .bind(&liste)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if sections.len() != liste.len() {
            return Err(refus("section inconnue de l'entité"));
        }
        if sections.iter().any(|(_, actif)| !actif) {
            return Err(refus("section désactivée"));
        }
        if sections
            .iter()
            .map(|(a, _)| *a)
            .collect::<BTreeSet<_>>()
            .len()
            != 1
        {
            return Err(refus("toutes les sections d'une clé relèvent du même axe"));
        }
        let cle: Uuid = match sqlx::query_scalar::<_, Uuid>(
            "SELECT id FROM ent_cg_cle_repartition WHERE etablissement_id = $1 AND entite_id = $2 AND code = $3 FOR UPDATE",
        )
        .bind(etab)
        .bind(entite)
        .bind(code)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        {
            Some(id) => {
                sqlx::query("UPDATE ent_cg_cle_repartition SET libelle = $3, mode = $4, maj_le = $5 WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(id)
                    .bind(libelle)
                    .bind(&b.mode)
                    .bind(maintenant)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                sqlx::query("DELETE FROM ent_cg_cle_part WHERE etablissement_id = $1 AND cle_id = $2")
                    .bind(etab)
                    .bind(id)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                id
            }
            None => {
                let id = Uuid::new_v4();
                sqlx::query(
                    "INSERT INTO ent_cg_cle_repartition (id, etablissement_id, entite_id, code, libelle, mode, cree_par_user_id, cree_le, maj_le) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $8)",
                )
                .bind(id)
                .bind(etab)
                .bind(entite)
                .bind(code)
                .bind(libelle)
                .bind(&b.mode)
                .bind(actor)
                .bind(maintenant)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                id
            }
        };
        for p in &b.parts {
            sqlx::query("INSERT INTO ent_cg_cle_part (id, etablissement_id, cle_id, section_id, poids) VALUES ($1, $2, $3, $4, $5)")
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(cle)
                .bind(p.section_id)
                .bind(p.poids)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        geste(
            &mut tx,
            etab,
            actor,
            "cle_repartition_definie",
            Some(cle),
            None,
            maintenant,
        )
        .await?;
        let dto = cle_dto(&mut tx, etab, cle).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Clés de répartition de l'entité (`comptabilite.lire`).
    pub async fn cg_cles_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<CleRepartitionDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_cg_cle_repartition WHERE etablissement_id = $1 ORDER BY code",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            out.push(cle_dto(&mut tx, etab, id).await?);
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// Applique une clé à une ligne de charge ou de produit en brouillard (`comptabilite.saisir`) : parts au prorata des poids, somme
    /// exacte, remplaçant la répartition de la ligne sur l'axe de la clé.
    pub async fn cg_appliquer_cle_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        ligne: Uuid,
        cle_code: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteSaisir)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let montant: Option<i64> = sqlx::query_scalar(
            "SELECT debit_centimes + credit_centimes FROM ent_cg_ecriture_ligne WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(ligne)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let montant = montant.ok_or_else(|| refus("ligne inconnue"))?;
        let parts: Vec<(Uuid, i64)> = sqlx::query_as(
            "SELECT p.section_id, p.poids FROM ent_cg_cle_part p \
               JOIN ent_cg_cle_repartition c ON c.etablissement_id = p.etablissement_id AND c.id = p.cle_id \
              WHERE p.etablissement_id = $1 AND c.code = $2 ORDER BY p.section_id",
        )
        .bind(etab)
        .bind(cle_code)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        if parts.is_empty() {
            return Err(refus("clé de répartition inconnue"));
        }
        let poids: Vec<i64> = parts.iter().map(|p| p.1).collect();
        let montants = repartir_proportionnel(montant, &poids);
        let corps = RepartirLigneBody {
            parts: parts
                .iter()
                .zip(montants)
                .filter(|(_, m)| *m > 0)
                .map(|((section_id, _), montant_centimes)| PartAnalytiqueBody {
                    section_id: *section_id,
                    montant_centimes,
                })
                .collect(),
        };
        self.cg_repartir_ligne_a(etab, actor, role, ligne, &corps, maintenant)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "cle_repartition_appliquee",
            Some(ligne),
            Some(cle_code),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Saisit la quantité d'une unité d'œuvre d'une section sur un exercice (`comptabilite.parametrer`), remplaçant la précédente.
    pub async fn cg_saisir_unite_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        exercice: Uuid,
        b: &SaisirUniteBody,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteParametrer)
            .await?;
        if !matches!(b.code.as_str(), "repas" | "nuitee" | "eleve" | "jour") {
            return Err(refus("unité d'œuvre : repas, nuitee, eleve ou jour"));
        }
        if b.quantite <= 0 || b.quantite > 1_000_000_000 {
            return Err(refus("quantité strictement positive"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let etat: Option<String> = sqlx::query_scalar(
            "SELECT etat FROM ent_cg_exercice WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(exercice)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if etat.ok_or_else(|| refus("exercice inconnu"))? == "clos" {
            return Err(conflit(
                "exercice clos : les unités d'œuvre ne changent plus",
            ));
        }
        let section: Option<bool> = sqlx::query_scalar(
            "SELECT actif FROM ent_cg_section WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(b.section_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if section != Some(true) {
            return Err(refus("section inconnue ou désactivée"));
        }
        sqlx::query(
            "INSERT INTO ent_cg_unite_oeuvre (id, etablissement_id, exercice_id, section_id, code, quantite, saisi_par_user_id, maj_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8) \
             ON CONFLICT (etablissement_id, exercice_id, section_id, code) \
             DO UPDATE SET quantite = EXCLUDED.quantite, saisi_par_user_id = EXCLUDED.saisi_par_user_id, maj_le = EXCLUDED.maj_le",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(exercice)
        .bind(b.section_id)
        .bind(&b.code)
        .bind(b.quantite)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "unite_oeuvre_saisie",
            Some(b.section_id),
            Some(&b.code),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Synthèse d'un axe (`comptabilite.lire`) : réalisé par section, unités d'œuvre et coût de revient de chaque unité.
    pub async fn cg_synthese_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        exercice: Uuid,
        axe_code: &str,
    ) -> Result<SyntheseDto, EntDbError> {
        let realise = self
            .cg_realise_a(etab, actor, role, exercice, axe_code)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let unites: Vec<(String, String, i64)> = sqlx::query_as(
            "SELECT s.code, u.code, u.quantite FROM ent_cg_unite_oeuvre u \
               JOIN ent_cg_section s ON s.etablissement_id = u.etablissement_id AND s.id = u.section_id \
              WHERE u.etablissement_id = $1 AND u.exercice_id = $2 ORDER BY s.code, u.code",
        )
        .bind(etab)
        .bind(exercice)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let sections = realise
            .sections
            .into_iter()
            .map(|s| {
                let couts: Vec<CoutUniteDto> = unites
                    .iter()
                    .filter(|(sc, _, _)| *sc == s.section_code)
                    .map(|(_, code, q)| CoutUniteDto {
                        unite: code.clone(),
                        quantite: *q,
                        // Arrondi au centime le plus proche.
                        cout_unitaire_centimes: (s.charges_centimes.saturating_mul(2) + q)
                            / (2 * q),
                    })
                    .collect();
                SyntheseSectionDto {
                    section_code: s.section_code,
                    section_libelle: s.section_libelle,
                    charges_centimes: s.charges_centimes,
                    produits_centimes: s.produits_centimes,
                    resultat_centimes: s.produits_centimes - s.charges_centimes,
                    couts,
                }
            })
            .collect();
        Ok(SyntheseDto {
            axe_code: realise.axe_code,
            sections,
            charges_non_reparties_centimes: realise.charges_non_reparties_centimes,
            produits_non_repartis_centimes: realise.produits_non_repartis_centimes,
        })
    }
}

async fn cle_dto(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<CleRepartitionDto, EntDbError> {
    let (code, libelle, mode): (String, String, String) =
        sqlx::query_as("SELECT code, libelle, mode FROM ent_cg_cle_repartition WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
    let parts: Vec<(Uuid, String, i64)> = sqlx::query_as(
        "SELECT p.section_id, s.code, p.poids FROM ent_cg_cle_part p \
           JOIN ent_cg_section s ON s.etablissement_id = p.etablissement_id AND s.id = p.section_id \
          WHERE p.etablissement_id = $1 AND p.cle_id = $2 ORDER BY s.code",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(CleRepartitionDto {
        id,
        code,
        libelle,
        mode,
        parts: parts
            .into_iter()
            .map(|(section_id, section_code, poids)| ClePartDto {
                section_id,
                section_code,
                poids,
            })
            .collect(),
    })
}

/// Fonctions soumises à un régime pendant le doublon et leur régime par défaut (§33.1).
pub const FONCTIONS_REGIME: [(&str, &str); 5] = [
    ("budget_achats", "reel"),
    ("factures_paiements", "reel"),
    ("facturation_familles", "hors_scolia"),
    ("realise_produits", "reel"),
    ("rapprochement_caisse", "parallele"),
];

impl PgEnt {
    /// Régime en vigueur de chaque fonction : la dernière décision, sinon la valeur par défaut du doublon (`comptabilite.lire`).
    pub async fn cg_regimes_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<RegimeFonctionDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(String, String, String, DateTime<Utc>)> = sqlx::query_as(
            "SELECT DISTINCT ON (fonction) fonction, regime, motif, decide_le FROM ent_cg_regime_fonction \
              WHERE etablissement_id = $1 ORDER BY fonction, decide_le DESC, id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(FONCTIONS_REGIME
            .iter()
            .map(
                |(fonction, defaut)| match l.iter().find(|(f, ..)| f == fonction) {
                    Some((_, regime, motif, le)) => RegimeFonctionDto {
                        fonction: (*fonction).to_string(),
                        regime: regime.clone(),
                        par_defaut: false,
                        motif: Some(motif.clone()),
                        decide_le: Some(*le),
                    },
                    None => RegimeFonctionDto {
                        fonction: (*fonction).to_string(),
                        regime: (*defaut).to_string(),
                        par_defaut: true,
                        motif: None,
                        decide_le: None,
                    },
                },
            )
            .collect())
    }

    /// Décide le régime d'une fonction (`comptabilite.parametrer`, décision de la direction, jamais automatique) : motif obligatoire,
    /// historique conservé. Décider le régime déjà en vigueur est refusé (rien à changer).
    pub async fn cg_decider_regime_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &DecideRegimeBody,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<RegimeFonctionDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteParametrer)
            .await?;
        if !FONCTIONS_REGIME.iter().any(|(f, _)| *f == b.fonction) {
            return Err(refus("fonction inconnue"));
        }
        if !matches!(b.regime.as_str(), "reel" | "parallele" | "hors_scolia") {
            return Err(refus("régime : réel, parallèle ou hors ScolIA"));
        }
        let motif = b.motif.trim();
        if motif.chars().count() < 3 || motif.chars().count() > 300 {
            return Err(refus("motif de 3 à 300 caractères"));
        }
        let en_vigueur = self
            .cg_regimes_a(etab, actor, role)
            .await
            .ok()
            .and_then(|l| l.into_iter().find(|r| r.fonction == b.fonction));
        if let Some(r) = en_vigueur {
            if r.regime == b.regime && !r.par_defaut {
                return Err(conflit("ce régime est déjà en vigueur"));
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_cg_regime_fonction (id, etablissement_id, fonction, regime, motif, decide_par_user_id, decide_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(id)
        .bind(etab)
        .bind(&b.fonction)
        .bind(&b.regime)
        .bind(motif)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "regime_fonction_decide",
            Some(id),
            Some(&format!("{}:{}", b.fonction, b.regime)),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.cg_regimes_a(etab, actor, role).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_somme_des_parts_est_exacte() {
        assert_eq!(repartir_proportionnel(100, &[1, 1, 1]), vec![34, 33, 33]);
        assert_eq!(repartir_proportionnel(1_000, &[3, 1]), vec![750, 250]);
        assert_eq!(repartir_proportionnel(1, &[1, 1, 1]), vec![1, 0, 0]);
        for (m, p) in [
            (12_345_i64, vec![7_i64, 11, 13, 17]),
            (999_999, vec![1, 2, 3, 4, 5, 6]),
        ] {
            let r = repartir_proportionnel(m, &p);
            assert_eq!(r.iter().sum::<i64>(), m, "{m} {p:?}");
            assert!(r.iter().all(|x| *x >= 0));
        }
    }

    #[test]
    fn plus_grand_reste() {
        // 10 € répartis 2/3, 1/3 : 666,67 et 333,33 centimes (en centimes : 1000 × 2/3 = 666,67).
        assert_eq!(repartir_proportionnel(1_000, &[2, 1]), vec![667, 333]);
    }
}
