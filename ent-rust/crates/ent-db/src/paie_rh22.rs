//! Socle 49 (paie), lots RH5 et RH22 (`docs/socles/49_PAIE.md` §34.9 ; K-RH1 à K-RH3 ; RHP-189 ; R-RH65) : recette parallèle.
//!
//! * **import** (`paie.calculer`) du résultat officiel d'un mois, rapproché **par matricule** d'un calcul de ScolIA (calculé ou
//!   validé) ; un bulletin dont le matricule n'est pas rapproché reste en **quarantaine**, jamais ignoré ; un bulletin de
//!   ScolIA sans bulletin officiel est un écart `manquant_officiel` ;
//! * **comparaison** (`domain_eleve::paie_rh::comparer_bulletins`) : net à payer au centime (K-RH1), lignes à 0,01 € (K-RH2),
//!   brut, net social, net imposable et PAS au centime (K-RH3) ; chaque écart est conservé ;
//! * **explication** d'un écart (`paie.valider`) : documentée, jamais effacée ; la comparaison ne se **clôt** que sans écart
//!   ouvert (« aucun critère manqué ne se contourne », R-RH65) ;
//! * **reprise des cumuls** de l'année depuis le système précédent (`paie.calculer`), refusée pour un salarié dont un bulletin
//!   de l'année est déjà validé.
//!
//! Les droits sont ceux qui existent (`paie.calculer`, `paie.valider`, `paie.bulletins.lire`) : aucune action nouvelle. Les
//! codes de rubrique importés sont ceux de ScolIA : la conversion des codes d'un éditeur est celle de l'adaptateur (Q-RH2).

use crate::internat_nuit::{conflit, db, refus};
use crate::paie_rh1::journaliser_detail;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Utc};
use domain_eleve::paie_rh::{comparer_bulletins, BulletinCmp, LigneCmp};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_types::paie_rh22::*;
use sqlx::PgConnection;
use std::collections::BTreeMap;
use uuid::Uuid;

const MAX_BULLETINS: usize = 3000;
const MAX_LIGNES: usize = 300;
const MAX_CUMULS: usize = 5000;
const BORNE_CENTIMES: i64 = 100_000_000_000;

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

fn code_ok(c: &str, min: usize) -> bool {
    let n = c.chars().count();
    n >= min
        && n <= 60
        && c.chars().next().is_some_and(|x| x.is_ascii_lowercase())
        && c.chars()
            .all(|x| x.is_ascii_lowercase() || x.is_ascii_digit() || x == '_')
}

fn montant_ok(v: i64) -> bool {
    v.abs() <= BORNE_CENTIMES
}

fn matricule_ok(m: &str) -> bool {
    let n = m.trim().chars().count();
    (1..=30).contains(&n) && !m.chars().any(char::is_control)
}

fn texte_ok(t: &str, min: usize, max: usize) -> bool {
    let n = t.trim().chars().count();
    n >= min && n <= max && !t.chars().any(char::is_control)
}

fn valider_corps(s: &ImporterOfficielBody) -> Result<(), EntDbError> {
    if !texte_ok(&s.source_libelle, 3, 80) {
        return Err(refus("source du résultat officiel : 3 à 80 caractères"));
    }
    if s.bulletins.is_empty() || s.bulletins.len() > MAX_BULLETINS {
        return Err(refus("import : de 1 à 3000 bulletins"));
    }
    let mut vus = std::collections::BTreeSet::new();
    for b in &s.bulletins {
        if !matricule_ok(&b.matricule) {
            return Err(refus("matricule : 1 à 30 caractères"));
        }
        if !vus.insert(b.matricule.trim().to_string()) {
            return Err(refus("un matricule apparaît deux fois dans l'import"));
        }
        if b.lignes.len() > MAX_LIGNES {
            return Err(refus("un bulletin compte au plus 300 lignes"));
        }
        if ![
            b.brut_centimes,
            b.net_social_centimes,
            b.net_imposable_centimes,
            b.pas_centimes,
            b.net_a_payer_centimes,
        ]
        .iter()
        .all(|v| montant_ok(*v))
        {
            return Err(refus("montant hors bornes"));
        }
        for l in &b.lignes {
            if !code_ok(&l.rubrique, 3)
                || ![
                    l.base_centimes,
                    l.montant_sal_centimes,
                    l.montant_pat_centimes,
                ]
                .iter()
                .all(|v| montant_ok(*v))
            {
                return Err(refus("ligne officielle : rubrique ou montant invalide"));
            }
        }
    }
    Ok(())
}

type LigneComparaison = (Uuid, Uuid, String, String, DateTime<Utc>);

async fn lire_comparaison(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<ComparaisonDto, EntDbError> {
    let c: Option<LigneComparaison> = sqlx::query_as(
        "SELECT id, calcul_id, source_libelle, etat, importe_le FROM ent_paie_comparaison WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let (id, calcul_id, source_libelle, etat, importe_le) = c.ok_or_else(introuvable)?;
    let n = |v: i64| v.max(0) as u32;
    let scalaire = |sql: &'static str| sqlx::query_scalar::<_, i64>(sql).bind(etab).bind(id);
    let bulletins_scolia: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_paie_bulletin b JOIN ent_paie_comparaison c ON c.etablissement_id = b.etablissement_id \
          AND c.calcul_id = b.calcul_id WHERE c.etablissement_id = $1 AND c.id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let rapproches: i64 = scalaire(
        "SELECT count(*) FROM ent_paie_officiel_bulletin WHERE etablissement_id = $1 AND comparaison_id = $2 AND etat = 'rapproche'",
    )
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let quarantaine: i64 = scalaire(
        "SELECT count(*) FROM ent_paie_officiel_bulletin WHERE etablissement_id = $1 AND comparaison_id = $2 AND etat = 'quarantaine'",
    )
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let manquants: i64 = scalaire(
        "SELECT count(*) FROM ent_paie_ecart WHERE etablissement_id = $1 AND comparaison_id = $2 AND critere = 'manquant_officiel'",
    )
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let ouverts: i64 = scalaire(
        "SELECT count(*) FROM ent_paie_ecart WHERE etablissement_id = $1 AND comparaison_id = $2 AND etat = 'ouvert'",
    )
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let expliques: i64 = scalaire(
        "SELECT count(*) FROM ent_paie_ecart WHERE etablissement_id = $1 AND comparaison_id = $2 AND etat = 'explique'",
    )
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let non_k1: i64 = scalaire(
        "SELECT count(DISTINCT matricule) FROM ent_paie_ecart WHERE etablissement_id = $1 AND comparaison_id = $2 AND critere = 'K-RH1'",
    )
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let non_k3: i64 = scalaire(
        "SELECT count(DISTINCT matricule) FROM ent_paie_ecart WHERE etablissement_id = $1 AND comparaison_id = $2 AND critere = 'K-RH3'",
    )
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let lignes: i64 = scalaire(
        "SELECT count(*) FROM ent_paie_officiel_ligne l JOIN ent_paie_officiel_bulletin o ON o.etablissement_id = l.etablissement_id \
          AND o.id = l.officiel_bulletin_id WHERE o.etablissement_id = $1 AND o.comparaison_id = $2 AND o.etat = 'rapproche'",
    )
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let non_k2: i64 = scalaire(
        "SELECT count(DISTINCT (matricule, split_part(champ, '.', 1))) FROM ent_paie_ecart WHERE etablissement_id = $1 \
          AND comparaison_id = $2 AND critere = 'K-RH2' AND valeur_officielle IS NOT NULL",
    )
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    Ok(ComparaisonDto {
        id,
        calcul_id,
        source_libelle,
        etat,
        importe_le,
        bulletins_scolia: n(bulletins_scolia),
        bulletins_rapproches: n(rapproches),
        bulletins_quarantaine: n(quarantaine),
        bulletins_manquants: n(manquants),
        ecarts_ouverts: n(ouverts),
        ecarts_expliques: n(expliques),
        k1_conformes: n(rapproches - non_k1),
        k2_lignes: n(lignes),
        k2_conformes: n(lignes - non_k2),
        k3_conformes: n(rapproches - non_k3),
    })
}

type LigneEcart = (
    Uuid,
    String,
    String,
    String,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    String,
    Option<String>,
);

async fn lire_ecarts(
    conn: &mut PgConnection,
    etab: Uuid,
    comparaison: Uuid,
) -> Result<Vec<EcartDto>, EntDbError> {
    let l: Vec<LigneEcart> = sqlx::query_as(
        "SELECT id, matricule, critere, champ, valeur_scolia, valeur_officielle, ecart_centimes, etat, explication \
           FROM ent_paie_ecart WHERE etablissement_id = $1 AND comparaison_id = $2 ORDER BY matricule, critere, champ",
    )
    .bind(etab)
    .bind(comparaison)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|e| EcartDto {
            id: e.0,
            matricule: e.1,
            critere: e.2,
            champ: e.3,
            valeur_scolia: e.4,
            valeur_officielle: e.5,
            ecart_centimes: e.6,
            etat: e.7,
            explication: e.8,
        })
        .collect())
}

/// R-RH58 : un écart qui peut dire l'impôt. Ne restent lisibles que le brut, le net social et les lignes d'une rubrique connue de
/// ScolIA autre que le prélèvement à la source (un code inconnu d'un autre éditeur peut désigner l'impôt).
fn ecart_dit_l_impot(champ: &str) -> bool {
    if champ.is_empty() || champ == "brut" || champ == "net_social" {
        return false;
    }
    let rubrique = champ.split('.').next().unwrap_or(champ);
    let connue = ent_paie::catalogue::libelle(rubrique).is_some()
        || rubrique.starts_with(ent_paie::catalogue::PRIME_PREFIXE);
    !connue || rubrique == ent_paie::catalogue::PAS
}

/// L'écart reste dans la liste (il s'explique et conditionne la clôture), sans ses montants ni son explication.
fn masquer_impot(mut e: EcartDto) -> EcartDto {
    if ecart_dit_l_impot(&e.champ) {
        e.valeur_scolia = None;
        e.valeur_officielle = None;
        e.ecart_centimes = None;
        e.explication = None;
    }
    e
}

#[allow(clippy::too_many_arguments)]
async fn poser_ecart(
    conn: &mut PgConnection,
    etab: Uuid,
    comparaison: Uuid,
    matricule: &str,
    salarie: Option<Uuid>,
    critere: &str,
    champ: &str,
    scolia: Option<i64>,
    officiel: Option<i64>,
) -> Result<(), EntDbError> {
    let ecart = match (scolia, officiel) {
        (Some(s), Some(o)) => Some(o - s),
        _ => None,
    };
    sqlx::query(
        "INSERT INTO ent_paie_ecart (id, etablissement_id, comparaison_id, matricule, salarie_id, critere, champ, valeur_scolia, \
         valeur_officielle, ecart_centimes) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(comparaison)
    .bind(matricule)
    .bind(salarie)
    .bind(critere)
    .bind(champ)
    .bind(scolia)
    .bind(officiel)
    .bind(ecart)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(())
}

impl PgEnt {
    /// Importe le résultat officiel d'un calcul et le compare à celui de ScolIA (`paie.calculer`). Une seule comparaison
    /// ouverte par calcul : la clore (sans écart ouvert) avant d'en importer une autre.
    pub async fn paie_importer_officiel_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        calcul: Uuid,
        s: &ImporterOfficielBody,
        maintenant: DateTime<Utc>,
    ) -> Result<ComparaisonDetailDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieCalculer)
            .await?;
        valider_corps(s)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let etat: Option<String> = sqlx::query_scalar(
            "SELECT etat FROM ent_paie_calcul WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(calcul)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        match etat.as_deref() {
            None => return Err(introuvable()),
            Some("annule") => return Err(conflit("un calcul annulé ne se compare pas")),
            Some(_) => {}
        }
        let ouverte: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_paie_comparaison WHERE etablissement_id = $1 AND calcul_id = $2 AND etat = 'ouverte'",
        )
        .bind(etab)
        .bind(calcul)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if ouverte > 0 {
            return Err(conflit(
                "une comparaison est déjà ouverte pour ce calcul : la clore avant d'en importer une autre",
            ));
        }
        // Bulletins de ScolIA, par matricule.
        let bulletins: Vec<(Uuid, Uuid, String, i64, i64, i64, i64, i64)> = sqlx::query_as(
            "SELECT b.id, b.salarie_id, s.matricule, b.brut_centimes, b.net_social_centimes, b.net_imposable_centimes, \
                    b.pas_centimes, b.net_a_payer_centimes \
               FROM ent_paie_bulletin b JOIN ent_rh_salarie s ON s.etablissement_id = b.etablissement_id AND s.id = b.salarie_id \
              WHERE b.etablissement_id = $1 AND b.calcul_id = $2",
        )
        .bind(etab)
        .bind(calcul)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let lignes_scolia: Vec<(Uuid, String, i64, i64, i64)> = sqlx::query_as(
            "SELECT l.bulletin_id, l.rubrique, l.base_centimes, l.montant_sal_centimes, l.montant_pat_centimes \
               FROM ent_paie_bulletin_ligne l JOIN ent_paie_bulletin b ON b.etablissement_id = l.etablissement_id AND b.id = l.bulletin_id \
              WHERE b.etablissement_id = $1 AND b.calcul_id = $2 ORDER BY l.bulletin_id, l.ordre",
        )
        .bind(etab)
        .bind(calcul)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut lignes_par_bulletin: BTreeMap<Uuid, Vec<LigneCmp>> = BTreeMap::new();
        for (b, rubrique, base, sal, pat) in lignes_scolia {
            lignes_par_bulletin.entry(b).or_default().push(LigneCmp {
                rubrique,
                base_centimes: base,
                montant_sal_centimes: sal,
                montant_pat_centimes: pat,
            });
        }
        let par_matricule: BTreeMap<String, (Uuid, Uuid, BulletinCmp)> = bulletins
            .into_iter()
            .map(|(id, sal, mat, brut, ns, ni, pas, net)| {
                (
                    mat,
                    (
                        id,
                        sal,
                        BulletinCmp {
                            brut_centimes: brut,
                            net_social_centimes: ns,
                            net_imposable_centimes: ni,
                            pas_centimes: pas,
                            net_a_payer_centimes: net,
                            lignes: lignes_par_bulletin.remove(&id).unwrap_or_default(),
                        },
                    ),
                )
            })
            .collect();
        let comparaison = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_paie_comparaison (id, etablissement_id, calcul_id, source_libelle, importe_par, importe_le) \
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(comparaison)
        .bind(etab)
        .bind(calcul)
        .bind(s.source_libelle.trim())
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let mut vus = std::collections::BTreeSet::new();
        for o in &s.bulletins {
            let matricule = o.matricule.trim();
            let rapproche = par_matricule.get(matricule);
            let oid = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_paie_officiel_bulletin (id, etablissement_id, comparaison_id, matricule, salarie_id, etat, \
                 brut_centimes, net_social_centimes, net_imposable_centimes, pas_centimes, net_a_payer_centimes) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
            )
            .bind(oid)
            .bind(etab)
            .bind(comparaison)
            .bind(matricule)
            .bind(rapproche.map(|r| r.1))
            .bind(if rapproche.is_some() { "rapproche" } else { "quarantaine" })
            .bind(o.brut_centimes)
            .bind(o.net_social_centimes)
            .bind(o.net_imposable_centimes)
            .bind(o.pas_centimes)
            .bind(o.net_a_payer_centimes)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            for l in &o.lignes {
                sqlx::query(
                    "INSERT INTO ent_paie_officiel_ligne (id, etablissement_id, officiel_bulletin_id, rubrique, base_centimes, \
                     montant_sal_centimes, montant_pat_centimes) VALUES ($1, $2, $3, $4, $5, $6, $7) \
                     ON CONFLICT (etablissement_id, officiel_bulletin_id, rubrique) DO UPDATE SET \
                       base_centimes = ent_paie_officiel_ligne.base_centimes + EXCLUDED.base_centimes, \
                       montant_sal_centimes = ent_paie_officiel_ligne.montant_sal_centimes + EXCLUDED.montant_sal_centimes, \
                       montant_pat_centimes = ent_paie_officiel_ligne.montant_pat_centimes + EXCLUDED.montant_pat_centimes",
                )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(oid)
                .bind(&l.rubrique)
                .bind(l.base_centimes)
                .bind(l.montant_sal_centimes)
                .bind(l.montant_pat_centimes)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
            vus.insert(matricule.to_string());
            match rapproche {
                None => {
                    poser_ecart(
                        &mut tx,
                        etab,
                        comparaison,
                        matricule,
                        None,
                        "quarantaine",
                        "",
                        None,
                        None,
                    )
                    .await?;
                }
                Some((_, salarie, scolia)) => {
                    let officiel = BulletinCmp {
                        brut_centimes: o.brut_centimes,
                        net_social_centimes: o.net_social_centimes,
                        net_imposable_centimes: o.net_imposable_centimes,
                        pas_centimes: o.pas_centimes,
                        net_a_payer_centimes: o.net_a_payer_centimes,
                        lignes: o
                            .lignes
                            .iter()
                            .map(|l| LigneCmp {
                                rubrique: l.rubrique.clone(),
                                base_centimes: l.base_centimes,
                                montant_sal_centimes: l.montant_sal_centimes,
                                montant_pat_centimes: l.montant_pat_centimes,
                            })
                            .collect(),
                    };
                    for e in comparer_bulletins(scolia, &officiel) {
                        poser_ecart(
                            &mut tx,
                            etab,
                            comparaison,
                            matricule,
                            Some(*salarie),
                            e.critere,
                            &e.champ,
                            e.scolia,
                            e.officiel,
                        )
                        .await?;
                    }
                }
            }
        }
        for (mat, (_, salarie, _)) in &par_matricule {
            if !vus.contains(mat) {
                poser_ecart(
                    &mut tx,
                    etab,
                    comparaison,
                    mat,
                    Some(*salarie),
                    "manquant_officiel",
                    "",
                    None,
                    None,
                )
                .await?;
            }
        }
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "officiel_importe",
            None,
            Some(comparaison),
            Some(&format!("{}_bulletins", s.bulletins.len())),
            maintenant,
        )
        .await?;
        let c = lire_comparaison(&mut tx, etab, comparaison).await?;
        let ecarts = lire_ecarts(&mut tx, etab, comparaison).await?;
        tx.commit().await.map_err(db)?;
        Ok(ComparaisonDetailDto {
            comparaison: c,
            ecarts,
        })
    }

    /// Les comparaisons d'un calcul, la plus récente d'abord (`paie.calculer` ou `paie.valider`).
    pub async fn paie_comparaisons_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        calcul: Uuid,
    ) -> Result<Vec<ComparaisonDto>, EntDbError> {
        self.paie_exiger_montants(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_paie_comparaison WHERE etablissement_id = $1 AND calcul_id = $2 ORDER BY importe_le DESC, id",
        )
        .bind(etab)
        .bind(calcul)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut r = Vec::new();
        for id in ids {
            r.push(lire_comparaison(&mut tx, etab, id).await?);
        }
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// Une comparaison et tous ses écarts (`paie.calculer` ou `paie.valider`).
    pub async fn paie_comparaison_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        comparaison: Uuid,
    ) -> Result<ComparaisonDetailDto, EntDbError> {
        self.paie_exiger_montants(etab, actor, role).await?;
        let voit_impot = self.paie_voit_impot(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let c = lire_comparaison(&mut tx, etab, comparaison).await?;
        let mut ecarts = lire_ecarts(&mut tx, etab, comparaison).await?;
        tx.commit().await.map_err(db)?;
        if !voit_impot {
            ecarts = ecarts.into_iter().map(masquer_impot).collect();
        }
        Ok(ComparaisonDetailDto {
            comparaison: c,
            ecarts,
        })
    }

    /// Explique un écart (`paie.valider`) : documenté, jamais effacé ; seule une comparaison ouverte s'explique.
    pub async fn paie_expliquer_ecart_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        ecart: Uuid,
        s: &ExpliquerEcartBody,
        maintenant: DateTime<Utc>,
    ) -> Result<EcartDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieValider)
            .await?;
        if !texte_ok(&s.explication, 10, 500) {
            return Err(refus("explication de 10 à 500 caractères"));
        }
        let voit_impot = self.paie_voit_impot(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(Uuid, String)> = sqlx::query_as(
            "SELECT e.comparaison_id, c.etat FROM ent_paie_ecart e JOIN ent_paie_comparaison c \
               ON c.etablissement_id = e.etablissement_id AND c.id = e.comparaison_id \
              WHERE e.etablissement_id = $1 AND e.id = $2",
        )
        .bind(etab)
        .bind(ecart)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (comparaison, etat) = l.ok_or_else(introuvable)?;
        if etat != "ouverte" {
            return Err(conflit("la comparaison est close"));
        }
        let n = sqlx::query(
            "UPDATE ent_paie_ecart SET etat = 'explique', explication = $3, explique_par = $4, explique_le = $5 \
              WHERE etablissement_id = $1 AND id = $2 AND etat = 'ouvert'",
        )
        .bind(etab)
        .bind(ecart)
        .bind(s.explication.trim())
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n != 1 {
            return Err(conflit("cet écart est déjà expliqué"));
        }
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "ecart_explique",
            None,
            Some(ecart),
            None,
            maintenant,
        )
        .await?;
        let e = lire_ecarts(&mut tx, etab, comparaison)
            .await?
            .into_iter()
            .find(|e| e.id == ecart)
            .ok_or_else(introuvable)?;
        tx.commit().await.map_err(db)?;
        Ok(if voit_impot { e } else { masquer_impot(e) })
    }

    /// Clôt une comparaison (`paie.valider`) : refusée tant qu'un écart est ouvert (R-RH65) ; rejouée, elle rend la même.
    pub async fn paie_clore_comparaison_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        comparaison: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<ComparaisonDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieValider)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let etat: Option<String> = sqlx::query_scalar(
            "SELECT etat FROM ent_paie_comparaison WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(comparaison)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        match etat.as_deref() {
            None => return Err(introuvable()),
            Some("close") => {
                let c = lire_comparaison(&mut tx, etab, comparaison).await?;
                tx.commit().await.map_err(db)?;
                return Ok(c);
            }
            Some(_) => {}
        }
        let ouverts: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_paie_ecart WHERE etablissement_id = $1 AND comparaison_id = $2 AND etat = 'ouvert'",
        )
        .bind(etab)
        .bind(comparaison)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if ouverts > 0 {
            return Err(conflit(
                "des écarts restent ouverts : aucun critère manqué ne se contourne, les expliquer d'abord",
            ));
        }
        sqlx::query(
            "UPDATE ent_paie_comparaison SET etat = 'close', clos_par = $3, clos_le = $4 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(comparaison)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "comparaison_close",
            None,
            Some(comparaison),
            None,
            maintenant,
        )
        .await?;
        let c = lire_comparaison(&mut tx, etab, comparaison).await?;
        tx.commit().await.map_err(db)?;
        Ok(c)
    }

    /// Reprend les cumuls de l'année du système précédent (`paie.calculer`). Refusée pour un salarié dont un bulletin de
    /// l'année est déjà validé (les cumuls viennent alors des bulletins) ; rejouée avec les mêmes valeurs, sans effet.
    pub async fn paie_reprendre_cumuls_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &ReprendreCumulsBody,
        maintenant: DateTime<Utc>,
    ) -> Result<RepriseCumulsDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieCalculer)
            .await?;
        if !(2000..=2200).contains(&s.annee) {
            return Err(refus("année hors bornes"));
        }
        if s.cumuls.is_empty() || s.cumuls.len() > MAX_CUMULS {
            return Err(refus("reprise : de 1 à 5000 cumuls"));
        }
        for c in &s.cumuls {
            if !matricule_ok(&c.matricule)
                || !code_ok(&c.code, 3)
                || !montant_ok(c.montant_centimes)
            {
                return Err(refus("cumul : matricule, code ou montant invalide"));
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut reprises = 0u32;
        let mut salaries: BTreeMap<String, Uuid> = BTreeMap::new();
        for c in &s.cumuls {
            let m = c.matricule.trim().to_string();
            let sal = match salaries.get(&m) {
                Some(id) => *id,
                None => {
                    let id: Option<Uuid> = sqlx::query_scalar(
                        "SELECT id FROM ent_rh_salarie WHERE etablissement_id = $1 AND matricule = $2",
                    )
                    .bind(etab)
                    .bind(&m)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(db)?;
                    let id =
                        id.ok_or_else(|| refus("matricule inconnu dans la reprise des cumuls"))?;
                    // Personne ne reprend ses propres cumuls : tout l'envoi est refusé, rien n'est écrit.
                    if crate::paie_rh3b::est_soi_meme(&mut tx, etab, id, actor).await? {
                        return Err(EntDbError::Forbidden);
                    }
                    let valide: i64 = sqlx::query_scalar(
                        "SELECT count(*) FROM ent_paie_bulletin b JOIN ent_paie_calcul k ON k.etablissement_id = b.etablissement_id \
                          AND k.id = b.calcul_id WHERE b.etablissement_id = $1 AND b.salarie_id = $2 AND k.annee = $3 AND k.etat = 'valide'",
                    )
                    .bind(etab)
                    .bind(id)
                    .bind(s.annee)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(db)?;
                    if valide > 0 {
                        return Err(conflit(
                            "un bulletin de l'année est déjà validé pour ce salarié : les cumuls viennent des bulletins",
                        ));
                    }
                    salaries.insert(m.clone(), id);
                    id
                }
            };
            sqlx::query(
                "INSERT INTO ent_paie_cumul (etablissement_id, salarie_id, annee, code, montant_centimes, maj_le) \
                 VALUES ($1, $2, $3, $4, $5, $6) \
                 ON CONFLICT (etablissement_id, salarie_id, annee, code) DO UPDATE SET montant_centimes = EXCLUDED.montant_centimes, maj_le = EXCLUDED.maj_le",
            )
            .bind(etab)
            .bind(sal)
            .bind(s.annee)
            .bind(&c.code)
            .bind(c.montant_centimes)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            reprises += 1;
        }
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "cumuls_repris",
            None,
            None,
            Some(&format!("annee_{}.{}_cumuls", s.annee, reprises)),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(RepriseCumulsDto {
            annee: s.annee,
            reprises,
        })
    }
}

#[cfg(test)]
mod confidentialite {
    use super::ecart_dit_l_impot;

    /// R-RH58 : seuls le brut, le net social et les lignes connues hors prélèvement à la source gardent leurs montants.
    #[test]
    fn les_ecarts_qui_disent_l_impot() {
        for champ in [
            "pas",
            "net_a_payer",
            "net_imposable",
            "prelevement_source",
            "prelevement_source.base",
            "code_inconnu_editeur.sal",
        ] {
            assert!(ecart_dit_l_impot(champ), "{champ}");
        }
        for champ in ["", "brut", "net_social", "vieillesse_plafonnee.sal"] {
            assert!(!ecart_dit_l_impot(champ), "{champ}");
        }
    }
}
