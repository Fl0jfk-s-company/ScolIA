//! Socle 49 (paie), lot RH19b : journal de paie et taxe sur les salaires (`docs/socles/49_PAIE.md` ; R-RH53, K-RH8, R-RH41).
//!
//! * **Journal de paie** d'un calcul validé : totaux par rubrique lus aux lignes des bulletins, jamais saisis ni conservés à part
//!   (le journal égale les bulletins par construction) ; écarts de concordance listés. Pas d'écriture comptable ici : le schéma
//!   comptable (comptes par rubrique) reste à faire valider par un expert-comptable avant la transmission au 48.
//! * **Taxe sur les salaires** d'un employeur et d'une année : barème par tranches appliqué à l'assiette annuelle de chaque salarié
//!   (assiette CSG sans abattement des bulletins validés, plus la part reprise de l'ancien logiciel), puis franchise, décote et
//!   abattement ; conservée agrégée en ajout seul (« brut annuel » = assiette). Taux, seuils, franchise, décote et abattement lus au
//!   référentiel validé : une valeur absente ou non validée refuse le calcul.

use crate::internat_nuit::{conflit, db, refus};
use crate::paie_rh1::journaliser_detail;
use crate::paie_rh12::referentiel_a;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_paie as paie;
use ent_types::paie_rh19b::*;
use std::collections::BTreeMap;
use uuid::Uuid;

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

const COLONNES_TAXE: &str =
    "id, employeur_id, annee, nb_salaries, brut_annuel_centimes, coefficient_pm, base_centimes, \
    taxe_brute_centimes, abattement_centimes, taxe_centimes, calcule_le";

type LigneTaxe = (
    Uuid,
    Uuid,
    i32,
    i32,
    i64,
    i64,
    i64,
    i64,
    i64,
    i64,
    DateTime<Utc>,
);

fn taxe_dto(l: LigneTaxe) -> TaxeSalairesDto {
    TaxeSalairesDto {
        id: l.0,
        employeur_id: l.1,
        annee: l.2,
        nb_salaries: l.3,
        brut_annuel_centimes: l.4,
        coefficient_pm: l.5,
        base_centimes: l.6,
        taxe_brute_centimes: l.7,
        abattement_centimes: l.8,
        taxe_centimes: l.9,
        calcule_le: l.10,
    }
}

/// Écarts entre les lignes (rubrique, nature, salarié, employeur) et les totaux des bulletins. Les totaux de cotisations des
/// bulletins comprennent les réductions, des deux côtés.
pub(crate) fn controles_concordance(
    lignes: &[(String, String, i64, i64)],
    total_sal: i64,
    total_pat: i64,
) -> Vec<String> {
    let cotisations = || {
        lignes
            .iter()
            .filter(|l| l.1 == "cotisation" || l.1 == "reduction")
    };
    let sal: i64 = cotisations().map(|l| l.2).sum();
    let pat: i64 = cotisations().map(|l| l.3).sum();
    let mut controles = Vec::new();
    if sal != total_sal {
        controles.push(format!(
            "cotisations salariales (réductions comprises) : lignes {sal} centimes, bulletins {total_sal} centimes"
        ));
    }
    if pat != total_pat {
        controles.push(format!(
            "cotisations patronales (réductions comprises) : lignes {pat} centimes, bulletins {total_pat} centimes"
        ));
    }
    controles
}

impl PgEnt {
    /// Le journal de paie d'un calcul validé (`paie.calculer` ou `paie.valider` : il rend l'impôt et le net).
    pub async fn paie_journal_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        calcul: Uuid,
    ) -> Result<JournalPaieDto, EntDbError> {
        self.paie_exiger_montants(etab, actor, role).await?;
        // R-RH58 : sans `paie.calculer`, ni prélèvement à la source ni net à payer (individuels avec un seul salarié).
        let voit_impot = self.paie_voit_impot(etab, actor, role).await?;
        let mut j = self.paie_journal_complet(etab, calcul).await?;
        if !voit_impot {
            j.pas_centimes = 0;
            j.net_a_payer_centimes = 0;
            j.lignes.retain(|l| l.rubrique != "prelevement_source");
        }
        Ok(j)
    }

    /// Le journal entier, sans contrôle de droit ni masque : réservé aux traitements du serveur (écriture comptable), dont
    /// l'appelant a vérifié le droit et masque sa réponse.
    pub(crate) async fn paie_journal_complet(
        &self,
        etab: Uuid,
        calcul: Uuid,
    ) -> Result<JournalPaieDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let k: Option<(i32, i32, String)> = sqlx::query_as(
            "SELECT annee, mois, etat FROM ent_paie_calcul WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(calcul)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (annee, mois, etat) = k.ok_or_else(introuvable)?;
        if etat != "valide" {
            return Err(conflit(
                "le journal de paie ne se produit que pour un calcul validé",
            ));
        }
        let t: (i64, i64, i64, i64, i64, i64, i64) = sqlx::query_as(
            "SELECT count(*), COALESCE(sum(brut_centimes), 0)::BIGINT, COALESCE(sum(total_cotisations_sal_centimes), 0)::BIGINT, \
                    COALESCE(sum(total_cotisations_pat_centimes), 0)::BIGINT, COALESCE(sum(pas_centimes), 0)::BIGINT, \
                    COALESCE(sum(net_a_payer_centimes), 0)::BIGINT, COALESCE(sum(cout_employeur_centimes), 0)::BIGINT \
               FROM ent_paie_bulletin WHERE etablissement_id = $1 AND calcul_id = $2",
        )
        .bind(etab)
        .bind(calcul)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let lignes: Vec<(String, String, i64, i64)> = sqlx::query_as(
            "SELECT l.rubrique, l.nature, sum(l.montant_sal_centimes)::BIGINT, sum(l.montant_pat_centimes)::BIGINT \
               FROM ent_paie_bulletin_ligne l JOIN ent_paie_bulletin b \
                 ON b.etablissement_id = l.etablissement_id AND b.id = l.bulletin_id \
              WHERE b.etablissement_id = $1 AND b.calcul_id = $2 \
              GROUP BY l.rubrique, l.nature ORDER BY l.nature, l.rubrique",
        )
        .bind(etab)
        .bind(calcul)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let controles = controles_concordance(&lignes, t.2, t.3);
        Ok(JournalPaieDto {
            calcul_id: calcul,
            annee,
            mois,
            nb_bulletins: i32::try_from(t.0).unwrap_or(i32::MAX),
            brut_centimes: t.1,
            cotisations_sal_centimes: t.2,
            cotisations_pat_centimes: t.3,
            pas_centimes: t.4,
            net_a_payer_centimes: t.5,
            cout_employeur_centimes: t.6,
            lignes: lignes
                .into_iter()
                .map(|l| JournalLigneDto {
                    rubrique: l.0,
                    nature: l.1,
                    montant_sal_centimes: l.2,
                    montant_pat_centimes: l.3,
                })
                .collect(),
            controles,
        })
    }

    /// Calcule et conserve la taxe sur les salaires d'un employeur pour une année (`paie.calculer`). Agrégée en sortie.
    pub async fn paie_taxe_salaires_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        employeur: Uuid,
        s: &CalculerTaxeSalairesBody,
        maintenant: DateTime<Utc>,
    ) -> Result<TaxeSalairesDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieCalculer)
            .await?;
        if !(2000..=2200).contains(&s.annee) || !(0..=1_000_000).contains(&s.coefficient_pm) {
            return Err(refus("année ou coefficient d'assujettissement hors bornes"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let existe: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_rh_employeur WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(employeur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if existe.is_none() {
            return Err(introuvable());
        }
        let fin =
            NaiveDate::from_ymd_opt(s.annee, 12, 31).ok_or_else(|| refus("année invalide"))?;
        let r = referentiel_a(&mut tx, etab, employeur, fin).await?;
        let v = |code: &str| r.get(code, "").map(|x| x.valeur);
        let (Some(t1), Some(t2), Some(t3), Some(s1), Some(s2), Some(ab)) = (
            v("taxe_salaires_taux_1"),
            v("taxe_salaires_taux_2"),
            v("taxe_salaires_taux_3"),
            v("taxe_salaires_seuil_1"),
            v("taxe_salaires_seuil_2"),
            v("taxe_salaires_abattement"),
        ) else {
            return Err(conflit(
                "valeurs de la taxe sur les salaires non saisies ou non validées au référentiel (taxe_salaires_taux_1 à 3, seuil_1, seuil_2, abattement)",
            ));
        };
        if !(0 < s1 && s1 < s2) {
            return Err(conflit(
                "seuils de la taxe sur les salaires incohérents au référentiel",
            ));
        }
        let (Some(franchise), Some(decote)) = (
            v("taxe_salaires_franchise"),
            v("taxe_salaires_decote_plafond"),
        ) else {
            return Err(conflit(
                "franchise et décote de la taxe sur les salaires non saisies ou non validées au référentiel (taxe_salaires_franchise, taxe_salaires_decote_plafond)",
            ));
        };
        // Assiette par salarié : bulletins validés (assiette CSG sans abattement), puis la part reprise de l'ancien logiciel
        // (cumul « brut » de l'année, moins le brut des bulletins validés).
        type B = (Uuid, i64, String, i64, i64, i64);
        let bulletins: Vec<B> = sqlx::query_as(
            "SELECT b.salarie_id, b.brut_centimes, b.population, \
               COALESCE((SELECT sum(l.montant_pat_centimes) FROM ent_paie_bulletin_ligne l WHERE l.etablissement_id = b.etablissement_id \
                 AND l.bulletin_id = b.id AND l.rubrique IN ('prevoyance', 'mutuelle')), 0)::BIGINT, \
               COALESCE((SELECT sum(l.base_centimes) FROM ent_paie_bulletin_ligne l WHERE l.etablissement_id = b.etablissement_id \
                 AND l.bulletin_id = b.id AND l.rubrique = 'csg_deductible'), 0)::BIGINT, \
               COALESCE((SELECT max(r.valeur) FROM ent_paie_bulletin_reference r WHERE r.etablissement_id = b.etablissement_id \
                 AND r.bulletin_id = b.id AND r.code = 'abattement_csg_crds'), 0)::BIGINT \
             FROM ent_paie_bulletin b JOIN ent_paie_calcul k \
               ON k.etablissement_id = b.etablissement_id AND k.id = b.calcul_id \
              WHERE b.etablissement_id = $1 AND k.employeur_id = $2 AND k.etat = 'valide' AND k.annee = $3",
        )
        .bind(etab)
        .bind(employeur)
        .bind(s.annee)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut assiettes: BTreeMap<Uuid, i64> = BTreeMap::new();
        let mut bruts_valides: BTreeMap<Uuid, i64> = BTreeMap::new();
        for (sal, brut, population, prevoyance_sante, base_csg, abattement) in bulletins {
            *bruts_valides.entry(sal).or_insert(0) += brut;
            *assiettes.entry(sal).or_insert(0) += paie::taxes::assiette_bulletin(
                brut,
                prevoyance_sante,
                base_csg,
                abattement,
                population == "apprenti" || population == "stagiaire",
            );
        }
        let cumuls: Vec<(Uuid, i64)> = sqlx::query_as(
            "SELECT c.salarie_id, c.montant_centimes FROM ent_paie_cumul c JOIN ent_rh_salarie s \
               ON s.etablissement_id = c.etablissement_id AND s.id = c.salarie_id \
              WHERE c.etablissement_id = $1 AND s.employeur_id = $2 AND c.annee = $3 AND c.code = 'brut'",
        )
        .bind(etab)
        .bind(employeur)
        .bind(s.annee)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (sal, brut) in cumuls {
            let repris = brut - bruts_valides.get(&sal).copied().unwrap_or(0);
            if repris > 0 {
                *assiettes.entry(sal).or_insert(0) += repris;
            }
        }
        let bruts: Vec<i64> = assiettes.into_values().collect();
        if bruts.is_empty() {
            return Err(conflit(
                "aucun bulletin validé cette année-là : taxe non calculable",
            ));
        }
        let (base, brute, due) = paie::taxes::taxe_salaires_avec_franchise(
            &bruts,
            s.coefficient_pm,
            s1,
            s2,
            (t1, t2, t3),
            (franchise, decote),
            ab,
        );
        let total: i64 = bruts.iter().sum();
        let nb = i32::try_from(bruts.len()).unwrap_or(i32::MAX);
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_paie_taxe_salaires (id, etablissement_id, employeur_id, annee, nb_salaries, brut_annuel_centimes, \
             coefficient_pm, base_centimes, taxe_brute_centimes, abattement_centimes, taxe_centimes, calcule_par, calcule_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
        )
        .bind(id)
        .bind(etab)
        .bind(employeur)
        .bind(s.annee)
        .bind(nb)
        .bind(total)
        .bind(s.coefficient_pm)
        .bind(base)
        .bind(brute)
        .bind(ab)
        .bind(due)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "taxe_salaires_calculee",
            None,
            Some(id),
            Some(&format!("{}", s.annee)),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(TaxeSalairesDto {
            id,
            employeur_id: employeur,
            annee: s.annee,
            nb_salaries: nb,
            brut_annuel_centimes: total,
            coefficient_pm: s.coefficient_pm,
            base_centimes: base,
            taxe_brute_centimes: brute,
            abattement_centimes: ab,
            taxe_centimes: due,
            calcule_le: maintenant,
        })
    }

    /// Les calculs de taxe sur les salaires d'un employeur (`paie.bulletins.lire`), le plus récent d'abord. Agrégés.
    pub async fn paie_taxes_salaires_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        employeur: Uuid,
    ) -> Result<Vec<TaxeSalairesDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieBulletinsLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<LigneTaxe> = sqlx::query_as(&format!(
            "SELECT {COLONNES_TAXE} FROM ent_paie_taxe_salaires WHERE etablissement_id = $1 AND employeur_id = $2 \
             ORDER BY calcule_le DESC, id"
        ))
        .bind(etab)
        .bind(employeur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(taxe_dto).collect())
    }
}
