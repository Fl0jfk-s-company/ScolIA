//! Socle 48 (comptabilité), lot CG13b : les **comptes annuels** d'un exercice (bilan et compte de résultat, ANC 2018-06, migration 2977).
//!
//! Calculés des écritures **validées** de l'exercice (à-nouveaux compris), en versions de travail, puis **figés** après la clôture :
//! un état figé ne change plus (déclencheur) et sert de colonne N-1 à l'exercice suivant, repris tel quel. Le bilan est équilibré par
//! construction (actif = passif, contrôlé en base) : chaque compte de bilan va à l'actif ou au passif selon son solde, le résultat
//! (produits moins charges) fermant l'équilibre. Pas de nom ni de salaire individuel (R-CG21, R-CG22) : des postes agrégés.
//!
//! Hors de ce lot : annexe détaillée (fonds dédiés, contributions volontaires en nature classe 87), affectation du résultat par
//! délibération d'assemblée générale, paquet de publication, validation par l'expert-comptable (jalon externe K-CG3).

use crate::comptabilite::{entite_id, geste};
use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Utc};
use ent_auth::Action;
use ent_types::comptabilite::*;
use sqlx::PgConnection;
use std::collections::BTreeMap;
use uuid::Uuid;

/// Un poste calculé : (type, code, libellé, montant).
pub(crate) type Poste = (&'static str, String, String, i64);

/// Calcule les postes à partir des soldes (débit moins crédit, en centimes) de chaque compte, par numéro et par tiers : en classe 4, un
/// tiers créditeur va aux dettes sans réduire les créances des autres.
/// Renvoie `(postes, total actif, total passif, résultat)`.
pub(crate) fn calculer(soldes: &[(String, i64)]) -> (Vec<Poste>, i64, i64, i64) {
    let classe = |n: &str| n.bytes().next().map(|b| b.wrapping_sub(b'0')).unwrap_or(0);
    let (mut c1, mut c2, mut c3) = (0_i64, 0_i64, 0_i64);
    let (mut cr_deb, mut dettes, mut dispo, mut concours) = (0_i64, 0_i64, 0_i64, 0_i64);
    let mut resultat = 0_i64;
    // Classe 1 hors fonds propres : provisions (15), emprunts (16, 17), fonds dédiés (19). Dépréciations de tiers et de trésorerie.
    let (mut provisions, mut emprunts, mut dedies) = (0_i64, 0_i64, 0_i64);
    let (mut dep_tiers, mut dep_tresorerie) = (0_i64, 0_i64);
    let mut gestion: BTreeMap<String, i64> = BTreeMap::new();
    for (numero, solde) in soldes {
        match classe(numero) {
            1 => match numero.get(..2) {
                Some("15") => provisions += solde,
                Some("16" | "17") => emprunts += solde,
                Some("19") => dedies += solde,
                _ => c1 += solde,
            },
            // Les dépréciations 29x et 39x se déduisent déjà en restant dans le solde de leur classe.
            4 if numero.starts_with("49") && *solde < 0 => dep_tiers += solde,
            5 if numero.starts_with("59") && *solde < 0 => dep_tresorerie += solde,
            2 => c2 += solde,
            3 => c3 += solde,
            4 => {
                if *solde > 0 {
                    cr_deb += solde;
                } else {
                    dettes -= solde;
                }
            }
            5 => {
                if *solde > 0 {
                    dispo += solde;
                } else {
                    concours -= solde;
                }
            }
            6 | 7 => {
                resultat -= solde;
                let prefixe: String = numero.chars().take(2).collect();
                *gestion.entry(prefixe).or_default() += solde;
            }
            _ => {}
        }
    }
    // Un groupe anormalement débiteur reste dans les fonds propres : l'équilibre est préservé.
    for groupe in [&mut provisions, &mut emprunts, &mut dedies] {
        if *groupe > 0 {
            c1 += *groupe;
            *groupe = 0;
        }
    }
    let mut p: Vec<Poste> = Vec::new();
    let actif = |code: &str, libelle: &str, m: i64, toujours: bool, p: &mut Vec<Poste>| {
        if m != 0 || toujours {
            p.push(("bilan_actif", code.into(), libelle.into(), m));
        }
        m
    };
    let mut total_actif = 0;
    total_actif += actif(
        "immobilisations",
        "Immobilisations (nettes)",
        c2.max(0),
        true,
        &mut p,
    );
    total_actif += actif("stocks", "Stocks", c3.max(0), true, &mut p);
    total_actif += actif("creances", "Créances", cr_deb + dep_tiers, true, &mut p);
    total_actif += actif(
        "disponibilites",
        "Disponibilités",
        dispo + dep_tresorerie,
        true,
        &mut p,
    );
    total_actif += actif(
        "fonds_propres_debiteur",
        "Fonds propres débiteurs",
        c1.max(0),
        false,
        &mut p,
    );
    total_actif += actif(
        "resultat_deficit",
        "Déficit de l'exercice",
        (-resultat).max(0),
        false,
        &mut p,
    );
    let passif = |code: &str, libelle: &str, m: i64, toujours: bool, p: &mut Vec<Poste>| {
        if m != 0 || toujours {
            p.push(("bilan_passif", code.into(), libelle.into(), m));
        }
        m
    };
    let mut total_passif = 0;
    total_passif += passif("fonds_propres", "Fonds propres", (-c1).max(0), true, &mut p);
    total_passif += passif(
        "resultat_excedent",
        "Excédent de l'exercice",
        resultat.max(0),
        true,
        &mut p,
    );
    total_passif += passif("fonds_dedies", "Fonds dédiés", -dedies, false, &mut p);
    total_passif += passif("provisions", "Provisions", -provisions, false, &mut p);
    total_passif += passif(
        "emprunts",
        "Emprunts et dettes assimilées",
        -emprunts,
        false,
        &mut p,
    );
    total_passif += passif("dettes", "Dettes", dettes, true, &mut p);
    total_passif += passif(
        "concours_bancaires",
        "Concours bancaires",
        concours,
        false,
        &mut p,
    );
    total_passif += passif(
        "immobilisations_crediteur",
        "Immobilisations créditrices",
        (-c2).max(0),
        false,
        &mut p,
    );
    total_passif += passif(
        "stocks_crediteur",
        "Stocks créditeurs",
        (-c3).max(0),
        false,
        &mut p,
    );
    for (prefixe, solde) in &gestion {
        let (code, libelle, m) = if prefixe.starts_with('7') {
            (
                format!("produits_{prefixe}"),
                format!("Produits, comptes {prefixe}"),
                -solde,
            )
        } else {
            (
                format!("charges_{prefixe}"),
                format!("Charges, comptes {prefixe}"),
                *solde,
            )
        };
        p.push(("resultat", code, libelle, m));
    }
    p.push((
        "resultat",
        "resultat".into(),
        "Résultat de l'exercice".into(),
        resultat,
    ));
    (p, total_actif, total_passif, resultat)
}

async fn charger(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<EtatAnnuelDto, EntDbError> {
    let h: Option<(Uuid, i32, String, i64, i64, i64)> = sqlx::query_as(
        "SELECT exercice_id, version, etat, total_actif_centimes, total_passif_centimes, resultat_centimes \
           FROM ent_cg_etat_annuel WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let (exercice_id, version, etat, ta, tp, resultat) =
        h.ok_or_else(|| refus("comptes annuels inconnus"))?;
    let l: Vec<(String, String, String, i16, i64, Option<i64>)> = sqlx::query_as(
        "SELECT etat_type, code, libelle, ordre, montant_centimes, montant_n1_centimes FROM ent_cg_etat_annuel_ligne \
          WHERE etablissement_id = $1 AND etat_id = $2 ORDER BY ordre",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(EtatAnnuelDto {
        id,
        exercice_id,
        version,
        etat,
        total_actif_centimes: ta,
        total_passif_centimes: tp,
        resultat_centimes: resultat,
        lignes: l
            .into_iter()
            .map(
                |(etat_type, code, libelle, ordre, montant_centimes, montant_n1_centimes)| {
                    EtatAnnuelLigneDto {
                        etat_type,
                        code,
                        libelle,
                        ordre,
                        montant_centimes,
                        montant_n1_centimes,
                    }
                },
            )
            .collect(),
    })
}

impl PgEnt {
    /// Calcule une nouvelle version de travail des comptes annuels (`comptabilite.valider`). Refusée si l'exercice a déjà un état figé.
    pub async fn cg_generer_etats_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        exercice: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<EtatAnnuelDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteValider)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let ex: Option<chrono::NaiveDate> = sqlx::query_scalar(
            "SELECT du FROM ent_cg_exercice WHERE etablissement_id = $1 AND entite_id = $2 AND id = $3 FOR UPDATE",
        )
        .bind(etab)
        .bind(entite)
        .bind(exercice)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let du = ex.ok_or_else(|| refus("exercice inconnu"))?;
        let fige: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_cg_etat_annuel WHERE etablissement_id = $1 AND exercice_id = $2 AND etat = 'fige')",
        )
        .bind(etab)
        .bind(exercice)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if fige {
            return Err(conflit("comptes annuels déjà figés pour cet exercice"));
        }
        let soldes: Vec<(String, i64)> = sqlx::query_as(
            "SELECT c.numero, (sum(l.debit_centimes) - sum(l.credit_centimes))::BIGINT \
               FROM ent_cg_ecriture_ligne l \
               JOIN ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id \
               JOIN ent_cg_compte c ON c.etablissement_id = l.etablissement_id AND c.id = l.compte_id \
              WHERE l.etablissement_id = $1 AND e.exercice_id = $2 AND e.etat = 'validee' \
              GROUP BY c.numero, l.tiers_id",
        )
        .bind(etab)
        .bind(exercice)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let (postes, ta, tp, resultat) = calculer(&soldes);
        if ta != tp {
            return Err(conflit(
                "bilan déséquilibré : contrôler l'intégrité de l'exercice",
            ));
        }
        // N-1 : l'état figé de l'exercice qui précède immédiatement.
        let n1: Vec<(String, String, i64)> = sqlx::query_as(
            "SELECT l.etat_type, l.code, l.montant_centimes FROM ent_cg_etat_annuel_ligne l \
               JOIN ent_cg_etat_annuel a ON a.etablissement_id = l.etablissement_id AND a.id = l.etat_id AND a.etat = 'fige' \
               JOIN ent_cg_exercice x ON x.etablissement_id = a.etablissement_id AND x.id = a.exercice_id \
              WHERE l.etablissement_id = $1 AND x.entite_id = $2 AND x.au = $3",
        )
        .bind(etab)
        .bind(entite)
        .bind(du - chrono::Days::new(1))
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        // Sans exercice précédent tenu ici, la balance N-1 reprise à la bascule (CG18).
        let n1 = if n1.is_empty() {
            let repris: Vec<(String, i64)> = sqlx::query_as(
                "SELECT compte_numero, solde_centimes FROM ent_cg_balance_n1 WHERE etablissement_id = $1 AND exercice_id = $2",
            )
            .bind(etab)
            .bind(exercice)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            if repris.is_empty() {
                n1
            } else {
                calculer(&repris)
                    .0
                    .into_iter()
                    .map(|(t, c, _, m)| (t.to_string(), c, m))
                    .collect()
            }
        } else {
            n1
        };
        let a_n1 = !n1.is_empty();
        let n1: BTreeMap<(String, String), i64> =
            n1.into_iter().map(|(t, c, m)| ((t, c), m)).collect();
        let version: i32 = sqlx::query_scalar(
            "SELECT COALESCE(max(version), 0)::INT + 1 FROM ent_cg_etat_annuel WHERE etablissement_id = $1 AND exercice_id = $2",
        )
        .bind(etab)
        .bind(exercice)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_cg_etat_annuel (id, etablissement_id, entite_id, exercice_id, version, total_actif_centimes, \
                    total_passif_centimes, resultat_centimes, cree_par_user_id, cree_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(id)
        .bind(etab)
        .bind(entite)
        .bind(exercice)
        .bind(version)
        .bind(ta)
        .bind(tp)
        .bind(resultat)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for (i, (type_, code, libelle, montant)) in postes.iter().enumerate() {
            // Un poste absent de N-1 vaut zéro quand un état N-1 existe.
            let m1 = a_n1.then(|| {
                n1.get(&(type_.to_string(), code.clone()))
                    .copied()
                    .unwrap_or(0)
            });
            sqlx::query(
                "INSERT INTO ent_cg_etat_annuel_ligne (id, etablissement_id, etat_id, etat_type, code, libelle, ordre, \
                        montant_centimes, montant_n1_centimes) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(type_)
            .bind(code)
            .bind(libelle)
            .bind(i16::try_from(i + 1).unwrap_or(i16::MAX))
            .bind(montant)
            .bind(m1)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        geste(
            &mut tx,
            etab,
            actor,
            "etats_annuels_generes",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let dto = charger(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Comptes annuels d'un exercice (`comptabilite.lire`) : l'état figé, sinon la dernière version de travail.
    pub async fn cg_etats_annuels_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        exercice: Uuid,
    ) -> Result<Option<EtatAnnuelDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_cg_etat_annuel WHERE etablissement_id = $1 AND exercice_id = $2 \
              ORDER BY (etat = 'fige') DESC, version DESC LIMIT 1",
        )
        .bind(etab)
        .bind(exercice)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let r = match id {
            Some(id) => Some(charger(&mut tx, etab, id).await?),
            None => None,
        };
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// Fige une version de travail (`comptabilite.parametrer`) : l'exercice doit être clos ; la version doit être la dernière.
    pub async fn cg_figer_etats_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        etat: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<EtatAnnuelDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<(Uuid, i32, String, String, Option<bool>)> = sqlx::query_as(
            "SELECT a.exercice_id, a.version, a.etat, x.etat, a.cree_le >= x.clos_le FROM ent_cg_etat_annuel a \
               JOIN ent_cg_exercice x ON x.etablissement_id = a.etablissement_id AND x.id = a.exercice_id \
              WHERE a.etablissement_id = $1 AND a.id = $2 FOR UPDATE OF a",
        )
        .bind(etab)
        .bind(etat)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (exercice, version, e, x, apres_cloture) =
            r.ok_or_else(|| refus("comptes annuels inconnus"))?;
        if e == "fige" {
            return Err(conflit("comptes annuels déjà figés"));
        }
        if x != "clos" {
            return Err(conflit(
                "les comptes annuels se figent après la clôture de l'exercice",
            ));
        }
        // Une version calculée avant la clôture peut ignorer des écritures validées depuis : un état figé ne se corrige plus.
        if apres_cloture != Some(true) {
            return Err(conflit(
                "version calculée avant la clôture : recalculer les comptes annuels puis les figer",
            ));
        }
        let derniere: i32 = sqlx::query_scalar(
            "SELECT max(version) FROM ent_cg_etat_annuel WHERE etablissement_id = $1 AND exercice_id = $2",
        )
        .bind(etab)
        .bind(exercice)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if version != derniere {
            return Err(conflit("seule la dernière version se fige"));
        }
        sqlx::query(
            "UPDATE ent_cg_etat_annuel SET etat = 'fige', fige_le = $3, fige_par_user_id = $4 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(etat)
        .bind(maintenant)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "etats_annuels_figes",
            Some(etat),
            None,
            maintenant,
        )
        .await?;
        let dto = charger(&mut tx, etab, etat).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(n: &str, v: i64) -> (String, i64) {
        (n.to_string(), v)
    }

    #[test]
    fn bilan_equilibre_par_construction() {
        // Encaissement 100 € (banque contre produit), 30 € de charge payée, une créance de 50 € contre un produit.
        let soldes = [
            s("512000", 7_000),
            s("411000", 5_000),
            s("706100", -15_000),
            s("627000", 3_000),
        ];
        let (p, a, pa, r) = calculer(&soldes);
        assert_eq!((a, pa, r), (12_000, 12_000, 12_000));
        let m = |c: &str| p.iter().find(|x| x.1 == c).map(|x| x.3);
        assert_eq!(m("disponibilites"), Some(7_000));
        assert_eq!(m("creances"), Some(5_000));
        assert_eq!(m("resultat_excedent"), Some(12_000));
        assert_eq!(m("produits_70"), Some(15_000));
        assert_eq!(m("charges_62"), Some(3_000));
        assert_eq!(m("resultat"), Some(12_000));
    }

    #[test]
    fn un_payeur_crediteur_ne_reduit_pas_les_creances_des_autres() {
        let soldes = [s("411000", 8_000), s("411000", -3_000), s("706100", -5_000)];
        let (p, a, pa, _) = calculer(&soldes);
        assert_eq!(a, pa);
        let m = |c: &str| p.iter().find(|x| x.1 == c).map(|x| x.3);
        assert_eq!((m("creances"), m("dettes")), (Some(8_000), Some(3_000)));
    }

    #[test]
    fn deficit_a_l_actif_et_amortissements_nets() {
        // Immobilisation 1000 € amortie 400 €, fonds propres 500 €, charge de 100 € payée par la banque (déficit).
        let soldes = [
            s("215000", 100_000),
            s("281500", -40_000),
            s("101000", -50_000),
            s("512000", 10_000),
            s("606000", 10_000),
            s("164000", -30_000),
        ];
        let (p, a, pa, r) = calculer(&soldes);
        assert_eq!(r, -10_000);
        assert_eq!(a, pa);
        let m = |c: &str| p.iter().find(|x| x.1 == c).map(|x| x.3);
        assert_eq!(m("immobilisations"), Some(60_000));
        assert_eq!(m("resultat_deficit"), Some(10_000));
    }
}
