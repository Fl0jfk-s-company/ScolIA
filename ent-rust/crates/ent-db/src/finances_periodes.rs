//! Socle 24, lot F9 (§13.5 ; FAC-196 à FAC-200) : périodes comptables mensuelles.
//!
//! La comptabilité clôt un mois terminé après contrôle (numérotation sans trou, totaux des pièces, fichiers
//! d'export intacts) ; les mois se closent dans l'ordre. Ensuite la base ne laisse plus rien dater dedans
//! (migration 5408). La direction seule peut rouvrir le dernier mois clos, avec un motif.
//! L'état des produits constatés d'avance répartit au jour près les lignes qui couvrent l'après-date.

use chrono::{Datelike, Months, NaiveDate};
use ent_auth::Action;
use ent_types::finances::{
    AnomalieComptableDto, PeriodeComptableDto, PeriodesComptablesDto, ProduitsAvanceDto,
    ProduitsAvanceLigneDto,
};
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::facturation_service::{journaliser_tx, Acte, Chemin};
use crate::finances::{conflit, db, introuvable, invalide};
use crate::service::{EntDbError, PgEnt};

/// Mois affichés dans la liste (le mois courant compris).
const MOIS_MONTRES: u32 = 24;

fn premier(d: NaiveDate) -> NaiveDate {
    d.with_day(1).unwrap_or(d)
}

fn suivant(mois: NaiveDate) -> NaiveDate {
    mois.checked_add_months(Months::new(1)).unwrap_or(mois)
}

/// Le jour de l'établissement, celui que lit aussi la garde de la base : outre-mer, un mois ne finit pas à minuit
/// heure de Paris.
pub(crate) async fn jour_etab_tx(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<NaiveDate, EntDbError> {
    sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(conn)
        .await
        .map_err(db)
}

/// Part d'un montant qui revient à la période postérieure à `arret`, au jour près.
pub(crate) fn part_d_avance(
    montant: i64,
    debut: NaiveDate,
    fin: NaiveDate,
    arret: NaiveDate,
) -> i64 {
    if fin < debut || fin <= arret {
        return 0;
    }
    if debut > arret {
        return montant;
    }
    let total = i128::from((fin - debut).num_days() + 1);
    let apres = i128::from((fin - arret).num_days());
    // Arrondi au centime le plus proche, signe conservé (les avoirs sont négatifs).
    let produit = i128::from(montant) * apres;
    i64::try_from((produit + produit.signum() * total / 2) / total).unwrap_or(montant)
}

/// Contrôles d'intégrité (FAC-200). `bloquante` empêche la clôture.
async fn anomalies_tx(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<Vec<AnomalieComptableDto>, EntDbError> {
    let mut v = Vec::new();
    let trous: Vec<(String, i64)> = sqlx::query_as(
        "SELECT substring(numero from 1 for 5),
                max(substring(numero from 7)::bigint) - count(*)
           FROM ent_fac_facture
          WHERE etablissement_id = $1 AND emise_at IS NOT NULL AND numero ~ '^[FA][0-9]{4}-[0-9]{6}$'
          GROUP BY 1 HAVING max(substring(numero from 7)::bigint) <> count(*) ORDER BY 1",
    )
    .bind(etab)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    for (serie, manque) in trous {
        v.push(AnomalieComptableDto {
            code: "numerotation".into(),
            libelle: format!("Série {serie} : {manque} numéro(s) manquant(s)."),
            bloquante: true,
        });
    }
    let faux: Vec<(String,)> = sqlx::query_as(
        "SELECT f.numero FROM ent_fac_facture f
          WHERE f.etablissement_id = $1 AND f.emise_at IS NOT NULL
            AND EXISTS (SELECT 1 FROM ent_fac_ligne l WHERE l.etablissement_id = $1 AND l.facture_id = f.id)
            AND f.total_centimes <> (SELECT COALESCE(sum(l.quantite::bigint * l.montant_unitaire_centimes), 0)
                                       FROM ent_fac_ligne l WHERE l.etablissement_id = $1 AND l.facture_id = f.id)
          ORDER BY f.numero LIMIT 20",
    )
    .bind(etab)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    for (numero,) in faux {
        v.push(AnomalieComptableDto {
            code: "total".into(),
            libelle: format!("Pièce {numero} : le total ne correspond pas à ses lignes."),
            bloquante: true,
        });
    }
    let exports: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT numero, empreinte, contenu FROM ent_fin_export
          WHERE etablissement_id = $1 AND contenu IS NOT NULL AND annule_le IS NULL ORDER BY created_at DESC LIMIT 200",
    )
    .bind(etab)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    for (numero, empreinte, contenu) in exports {
        if format!("{:x}", Sha256::digest(contenu.as_bytes())) != empreinte {
            v.push(AnomalieComptableDto {
                code: "export".into(),
                libelle: format!(
                    "Export {numero} : le fichier conservé ne correspond plus à son empreinte."
                ),
                bloquante: true,
            });
        }
    }
    let documents: Vec<(String,)> = sqlx::query_as(
        "SELECT f.numero FROM ent_fin_document d
           JOIN ent_fac_facture f ON f.etablissement_id = d.etablissement_id AND f.id = d.facture_id
          WHERE d.etablissement_id = $1 AND encode(sha256(d.contenu), 'hex') <> d.empreinte
          ORDER BY f.numero LIMIT 20",
    )
    .bind(etab)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    for (numero,) in documents {
        v.push(AnomalieComptableDto {
            code: "document".into(),
            libelle: format!(
                "Pièce {numero} : le document conservé ne correspond plus à son empreinte."
            ),
            bloquante: true,
        });
    }
    Ok(v)
}

/// Ce qui reste à regarder dans un mois avant de le clore (n'empêche pas la clôture).
async fn a_voir_du_mois_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    mois: NaiveDate,
) -> Result<(i64, i64), EntDbError> {
    let brouillons: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_fac_facture
          WHERE etablissement_id = $1 AND statut = 'brouillon'
            AND date_trunc('month', ent_aujourdhui_etab($1, created_at))::date = $2",
    )
    .bind(etab)
    .bind(mois)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let non_exportees: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM ent_fac_facture f
                  WHERE f.etablissement_id = $1 AND f.emise_at IS NOT NULL
                    AND date_trunc('month', ent_aujourdhui_etab($1, f.emise_at))::date = $2
                    AND NOT EXISTS (SELECT 1 FROM ent_fin_export_piece x WHERE x.etablissement_id = $1
                          AND x.piece_type = f.type_piece AND x.piece_id = f.id AND x.annule_le IS NULL))
              + (SELECT count(*) FROM ent_fac_encaissement e
                  WHERE e.etablissement_id = $1
                    AND date_trunc('month', ent_aujourdhui_etab($1, e.encaisse_at))::date = $2
                    AND (e.montant_centimes > 0 OR e.contrepasse_encaissement_id IS NULL)
                    AND NOT EXISTS (SELECT 1 FROM ent_fin_export_piece x WHERE x.etablissement_id = $1
                          AND x.piece_type = 'encaissement' AND x.piece_id = e.id AND x.annule_le IS NULL))",
    )
    .bind(etab)
    .bind(mois)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    Ok((brouillons, non_exportees))
}

/// Le seul mois que l'on peut clore maintenant : le plus ancien rouvert, sinon celui qui suit le dernier clos.
/// `None` = aucune clôture encore, tout mois terminé convient.
async fn prochain_a_clore_tx(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<Option<NaiveDate>, EntDbError> {
    let (rouvert, dernier): (Option<NaiveDate>, Option<NaiveDate>) = sqlx::query_as(
        "SELECT min(mois) FILTER (WHERE statut = 'rouverte'), max(mois) FILTER (WHERE statut = 'close')
           FROM ent_fin_periode WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    Ok(rouvert.or_else(|| dernier.map(suivant)))
}

impl PgEnt {
    /// FAC-200 : le contrôle d'intégrité de chaque nuit. Une anomalie prévient la comptabilité, une fois par jour.
    pub async fn alerter_integrite_comptable(
        &self,
        etab: Uuid,
        jour: NaiveDate,
    ) -> Result<usize, EntDbError> {
        let mut tx = self.fin_tx(etab).await?;
        let anomalies = anomalies_tx(&mut tx, etab).await?;
        if anomalies.is_empty() {
            tx.commit().await.map_err(db)?;
            return Ok(0);
        }
        let comptes = self
            .porteurs_du_droit_conn(&mut tx, etab, Action::FacturationCloturer)
            .await?;
        if !comptes.is_empty() {
            let corps = format!(
                "{} anomalie(s) dans les pièces comptables : voyez Facturation, Périodes.",
                anomalies.len()
            );
            let avis = crate::notif_modules::Avis {
                etablissement_id: etab,
                kind: "fin.integrite",
                titre: "Contrôle des comptes : anomalie",
                corps: &corps,
                eleve_id: None,
                objet_id: etab,
                cle: format!("fin.integrite:{etab}:{jour}"),
            };
            crate::notif_modules::notifier_comptes(&mut tx, &avis, &comptes).await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(anomalies.len())
    }

    /// Les mois (les deux dernières années), leur état, ce qui reste à voir et les anomalies.
    pub async fn periodes_comptables_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<PeriodesComptablesDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let peut_clore = self
            .a_action_etablissement(etab, actor, role, Action::FacturationCloturer)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let courant = premier(jour_etab_tx(&mut tx, etab).await?);
        let depuis = courant
            .checked_sub_months(Months::new(MOIS_MONTRES - 1))
            .unwrap_or(courant);
        type Ligne = (
            NaiveDate,
            String,
            Option<String>,
            chrono::DateTime<chrono::Utc>,
            Option<String>,
        );
        let lignes: Vec<Ligne> = sqlx::query_as(
            "SELECT p.mois, p.statut, COALESCE(NULLIF(btrim(u.display_name), ''), u.email), p.close_le, p.motif_reouverture
               FROM ent_fin_periode p LEFT JOIN ent_user u ON u.id = p.close_par
              WHERE p.etablissement_id = $1 AND p.mois >= $2",
        )
        .bind(etab)
        .bind(depuis)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let attendu = prochain_a_clore_tx(&mut tx, etab).await?;
        let dernier_clos: Option<NaiveDate> = sqlx::query_scalar(
            "SELECT max(mois) FROM ent_fin_periode WHERE etablissement_id = $1 AND statut = 'close'",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let mut periodes = Vec::new();
        let mut mois = courant;
        while mois >= depuis {
            let ligne = lignes.iter().find(|l| l.0 == mois);
            let statut = ligne.map_or("ouverte", |l| l.1.as_str()).to_string();
            // Les mois d'avant la première clôture sont clos avec elle.
            let close = statut == "close"
                || (statut == "ouverte" && dernier_clos.is_some_and(|d| mois < d));
            let (brouillons, non_exportees) = if close {
                (0, 0)
            } else {
                a_voir_du_mois_tx(&mut tx, etab, mois).await?
            };
            periodes.push(PeriodeComptableDto {
                mois,
                close,
                rouverte: statut == "rouverte",
                close_par: ligne.filter(|_| close).and_then(|l| l.2.clone()),
                close_le: ligne.filter(|_| close).map(|l| l.3),
                motif_reouverture: ligne.filter(|_| !close).and_then(|l| l.4.clone()),
                brouillons,
                non_exportees,
                cloturable: peut_clore
                    && !close
                    && mois < courant
                    && attendu.is_none_or(|a| a == mois),
                reouvrable: peut_clore
                    && matches!(role, "direction" | "admin")
                    && dernier_clos == Some(mois),
            });
            mois = match mois.checked_sub_months(Months::new(1)) {
                Some(m) => m,
                None => break,
            };
        }
        let anomalies = anomalies_tx(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(PeriodesComptablesDto {
            periodes,
            anomalies,
        })
    }

    /// FAC-199 ★ : clôt un mois terminé, dans l'ordre, si aucun contrôle ne bloque.
    pub async fn clore_periode_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        mois: NaiveDate,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationCloturer)
            .await?;
        let mois = premier(mois);
        let mut tx = self.fin_tx(etab).await?;
        if suivant(mois) > jour_etab_tx(&mut tx, etab).await? {
            return Err(invalide("le mois n'est pas terminé"));
        }
        sqlx::query(
            "SELECT pg_advisory_xact_lock(hashtextextended('ent_fin_periode:' || $1::TEXT, 0))",
        )
        .bind(etab)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let close: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_fin_periode WHERE etablissement_id = $1 AND mois = $2 AND statut = 'close')",
        )
        .bind(etab)
        .bind(mois)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if close {
            return Err(conflit("ce mois est déjà clos"));
        }
        if prochain_a_clore_tx(&mut tx, etab)
            .await?
            .is_some_and(|a| a != mois)
        {
            return Err(conflit(
                "les mois se closent dans l'ordre : clore d'abord le plus ancien encore ouvert",
            ));
        }
        if anomalies_tx(&mut tx, etab)
            .await?
            .iter()
            .any(|a| a.bloquante)
        {
            return Err(conflit(
                "un contrôle comptable est en échec : le corriger avant de clore",
            ));
        }
        sqlx::query(
            "INSERT INTO ent_fin_periode (id, etablissement_id, mois, statut, close_par) VALUES ($1, $2, $3, 'close', $4)
             ON CONFLICT (etablissement_id, mois) DO UPDATE SET statut = 'close', close_par = $4, close_le = now()",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(mois)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "periode.clore",
                "periode",
            )
            .detail(&format!("mois {}", mois.format("%m/%Y"))),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Réouverture du dernier mois clos : direction, motif obligatoire, tracée.
    pub async fn rouvrir_periode_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        mois: NaiveDate,
        motif: &str,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationCloturer)
            .await?;
        if !matches!(role, "direction" | "admin") {
            return Err(EntDbError::Forbidden);
        }
        let motif = motif.trim();
        if !(5..=500).contains(&motif.chars().count()) {
            return Err(invalide("motif de réouverture : de 5 à 500 caractères"));
        }
        let mois = premier(mois);
        let mut tx = self.fin_tx(etab).await?;
        sqlx::query(
            "SELECT pg_advisory_xact_lock(hashtextextended('ent_fin_periode:' || $1::TEXT, 0))",
        )
        .bind(etab)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let dernier: Option<NaiveDate> = sqlx::query_scalar(
            "SELECT max(mois) FROM ent_fin_periode WHERE etablissement_id = $1 AND statut = 'close'",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        match dernier {
            None => return Err(introuvable()),
            Some(d) if d != mois => {
                return Err(conflit("seul le dernier mois clos peut être rouvert"))
            }
            Some(_) => {}
        }
        sqlx::query(
            "UPDATE ent_fin_periode SET statut = 'rouverte', rouverte_par = $3, rouverte_le = now(), motif_reouverture = $4
              WHERE etablissement_id = $1 AND mois = $2",
        )
        .bind(etab)
        .bind(mois)
        .bind(actor)
        .bind(motif)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "periode.rouvrir",
                "periode",
            )
            .motif(motif)
            .detail(&format!("mois {}", mois.format("%m/%Y"))),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// FAC-198 : produits constatés d'avance à la date d'arrêté (part des pièces émises qui couvre l'après-date).
    pub async fn produits_d_avance_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        arret: NaiveDate,
    ) -> Result<ProduitsAvanceDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        // Une ligne sans période d'une pièce annuelle couvre l'année scolaire de la pièce.
        let lignes: Vec<(String, i64, Option<NaiveDate>, Option<NaiveDate>, bool)> = sqlx::query_as(
            "SELECT COALESCE(l.categorie, 'autre'), l.quantite::bigint * l.montant_unitaire_centimes,
                    COALESCE(l.periode_debut, CASE WHEN f.origine = 'annuelle' THEN a.date_debut END),
                    COALESCE(l.periode_fin, CASE WHEN f.origine = 'annuelle' THEN a.date_fin END),
                    f.origine IS NOT DISTINCT FROM 'annuelle'
               FROM ent_fac_facture f
               JOIN ent_fac_ligne l ON l.etablissement_id = f.etablissement_id AND l.facture_id = f.id
               LEFT JOIN ent_annee_scolaire a ON a.etablissement_id = f.etablissement_id AND a.libelle = f.annee_scolaire
              WHERE f.etablissement_id = $1 AND f.emise_at IS NOT NULL AND ent_aujourdhui_etab($1, f.emise_at) <= $2",
        )
        .bind(etab)
        .bind(arret)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut par_categorie = std::collections::BTreeMap::<String, i64>::new();
        let mut sans_periode = 0;
        for (categorie, montant, debut, fin, annuelle) in lignes {
            match (debut, fin) {
                (Some(d), Some(f)) => {
                    let part = part_d_avance(montant, d, f, arret);
                    if part != 0 {
                        *par_categorie.entry(categorie).or_default() += part;
                    }
                }
                _ if annuelle => sans_periode += montant,
                _ => {}
            }
        }
        Ok(ProduitsAvanceDto {
            arret,
            total_centimes: par_categorie.values().sum(),
            lignes: par_categorie
                .into_iter()
                .map(|(categorie, montant_centimes)| ProduitsAvanceLigneDto {
                    categorie,
                    montant_centimes,
                })
                .collect(),
            annuel_sans_periode_centimes: sans_periode,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    #[test]
    fn part_d_avance_au_jour_pres() {
        let (debut, fin) = (d(2026, 9, 1), d(2027, 6, 30));
        assert_eq!(part_d_avance(30_300, debut, fin, d(2026, 8, 31)), 30_300);
        assert_eq!(part_d_avance(30_300, debut, fin, d(2027, 6, 30)), 0);
        // 303 jours, 181 après le 31 décembre.
        assert_eq!(part_d_avance(30_300, debut, fin, d(2026, 12, 31)), 18_100);
        assert_eq!(part_d_avance(-30_300, debut, fin, d(2026, 12, 31)), -18_100);
        assert_eq!(part_d_avance(100, fin, debut, d(2026, 8, 31)), 0);
    }
}
