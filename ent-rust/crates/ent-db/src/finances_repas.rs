//! Repas au réel : les brouillons de factures d'une période, à partir des passages au self.
//!
//! * un article de restauration vendu **au repas** (unité « repas ») porte le prix, avec les mêmes critères que les
//!   autres tarifs (niveau, régime, quotient, correction à la main) ; il n'entre jamais dans la facture annuelle ;
//! * un élève au forfait (restauration ou internat à l'année) n'est pas facturé une seconde fois ; ses remises
//!   accordées sont signalées pour un avoir, aucun montant n'est inventé ;
//! * un mois **entier et validé** par la restauration (socle 40, R6) fait foi : jours dus moins jours de remise ;
//!   ailleurs (et en garde alternée, où il faut le jour) ce sont les passages au self ;
//! * les paniers famille remis se facturent à l'article choisi pour eux, s'il y en a un ;
//! * rien n'est émis : les brouillons se relisent comme les autres, et préparer à nouveau la même période les refait.

use std::collections::{BTreeSet, HashMap};

use ent_auth::Action;
use ent_types::finances_auto::*;
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use crate::facturation_payeurs::payeurs_pour_facturer;
use crate::facturation_service::{journaliser_tx, Acte, Chemin};
use crate::finances_alternance::{alternance_active, imputer, payeur_du_jour};
use crate::finances::{annee_valide, aujourd_hui, db, introuvable, invalide, params_tx, LigneAFacturer};
use crate::finances_calcul::{self as calcul, TarifCandidat};
use crate::outbox::Causalite;
use crate::restauration_r6::bornes_mois;
use crate::service::{EntDbError, PgEnt};

/// `Some(vrai)` si la facture de l'année porte (ou portera) les repas de cet élève ; `None` si on ne peut pas le dire.
async fn au_forfait(conn: &mut PgConnection, etab: Uuid, annee: &str, eleve: Uuid) -> Result<Option<bool>, EntDbError> {
    let (posee,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM ent_fac_ligne l
                          JOIN ent_fac_facture f ON f.etablissement_id = l.etablissement_id AND f.id = l.facture_id
                         WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND f.statut <> 'annulee'
                           AND l.categorie IN ('restauration', 'internat') AND l.source_cle LIKE 'annuel:' || $3 || ':%')",
    )
    .bind(etab)
    .bind(eleve)
    .bind(annee)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if posee {
        return Ok(Some(true));
    }
    let mut sp = conn.begin().await.map_err(db)?;
    let prevues = crate::finances::lignes_annuelles(
        &mut sp,
        etab,
        annee,
        eleve,
        None,
        Some(&["restauration", "internat"]),
        &format!("annuel:{annee}"),
    )
    .await?;
    sp.rollback().await.map_err(db)?;
    Ok(prevues.ok().map(|l| !l.is_empty()))
}

/// Ce qu'un élève a consommé ou doit sur la période.
#[derive(Default, Clone, Copy)]
struct Compte {
    passages: i64,
    /// Passages des seuls mois non validés.
    passages_hors_valides: i64,
    dus_valides: i64,
    remises: i64,
    paniers: i64,
}

async fn comptes_de_la_periode(
    conn: &mut PgConnection,
    etab: Uuid,
    du: chrono::NaiveDate,
    au: chrono::NaiveDate,
) -> Result<HashMap<Uuid, Compte>, EntDbError> {
    let mut comptes: HashMap<Uuid, Compte> = HashMap::new();
    let mut jour = du;
    while jour <= au {
        let (debut, fin) = bornes_mois(jour);
        let valide: Option<Uuid> = if du <= debut && au >= fin {
            sqlx::query_scalar(
                "SELECT id FROM ent_repas_mois WHERE etablissement_id = $1 AND mois = $2 ORDER BY version DESC LIMIT 1",
            )
            .bind(etab)
            .bind(debut)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?
        } else {
            None
        };
        let passages: Vec<(Uuid, i64)> = sqlx::query_as(
            "SELECT eleve_id, count(*) FROM ent_repas_passage
              WHERE etablissement_id = $1 AND NOT annule AND eleve_id IS NOT NULL AND jour BETWEEN $2 AND $3
              GROUP BY eleve_id",
        )
        .bind(etab)
        .bind(du.max(debut))
        .bind(au.min(fin))
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        for (eleve, n) in passages {
            let c = comptes.entry(eleve).or_default();
            c.passages += n;
            if valide.is_none() {
                c.passages_hors_valides += n;
            }
        }
        if let Some(mois) = valide {
            let lignes: Vec<(Uuid, i64, i64)> = sqlx::query_as(
                "SELECT eleve_id, sum(dus)::bigint, sum(remises)::bigint FROM ent_repas_mois_ligne
                  WHERE etablissement_id = $1 AND mois_id = $2 GROUP BY eleve_id",
            )
            .bind(etab)
            .bind(mois)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
            for (eleve, dus, remises) in lignes {
                let c = comptes.entry(eleve).or_default();
                c.dus_valides += dus;
                c.remises += remises;
            }
            // Un panier famille remplace le repas du jour (socle 40) : ce jour sort des jours dus, sauf s'il en
            // est déjà sorti (cause de non-repas) ou s'il est couvert par une remise accordée.
            let remplaces: Vec<(Uuid, i64)> = sqlx::query_as(
                "SELECT p.eleve_id, count(*) FROM ent_repas_panier_remis p
                  WHERE p.etablissement_id = $1 AND p.jour BETWEEN $2 AND $3
                    AND NOT EXISTS (SELECT 1 FROM ent_repas_non_repas_v n
                                     WHERE n.etablissement_id = p.etablissement_id AND n.eleve_id = p.eleve_id
                                       AND n.activite_id = p.activite_id AND n.jour = p.jour)
                    AND NOT EXISTS (SELECT 1 FROM ent_repas_demande_remise r
                                     WHERE r.etablissement_id = p.etablissement_id AND r.eleve_id = p.eleve_id
                                       AND r.statut = 'accordee' AND p.jour BETWEEN r.du AND r.au)
                  GROUP BY p.eleve_id",
            )
            .bind(etab)
            .bind(debut)
            .bind(fin)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
            for (eleve, n) in remplaces {
                let c = comptes.entry(eleve).or_default();
                c.dus_valides = (c.dus_valides - n).max(0);
            }
        }
        jour = fin + chrono::Duration::days(1);
    }
    let paniers: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT eleve_id, count(*) FROM ent_repas_panier_remis
          WHERE etablissement_id = $1 AND jour BETWEEN $2 AND $3 GROUP BY eleve_id",
    )
    .bind(etab)
    .bind(du)
    .bind(au)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    for (eleve, n) in paniers {
        comptes.entry(eleve).or_default().paniers += n;
    }
    Ok(comptes)
}

/// Le prix d'un article pour un élève, par la grille (mêmes critères que les autres tarifs).
struct Prix<'a> {
    sql: &'a str,
    etab: Uuid,
    annee: &'a str,
    eleve: Uuid,
    du: chrono::NaiveDate,
    niveau: Option<&'a str>,
    regime: &'a str,
    qf: Option<i64>,
}

impl Prix<'_> {
    async fn lire(&self, conn: &mut PgConnection, article: Uuid) -> Result<Option<i64>, EntDbError> {
        type Ligne = (Uuid, Option<String>, Option<String>, Option<i64>, Option<i64>, i64, i32);
        let tarifs: Vec<Ligne> = sqlx::query_as(self.sql)
            .bind(self.etab)
            .bind(self.annee)
            .bind(self.du)
            .bind(self.eleve)
            .bind(article)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
        let mut grilles = HashMap::from([(
            (),
            tarifs
                .into_iter()
                .map(|t| TarifCandidat {
                    id: t.0,
                    article_id: article,
                    niveau: t.1,
                    regime: t.2,
                    qf_min: t.3,
                    qf_max: t.4,
                    montant_annuel: t.5,
                    precision: t.6 as u8,
                })
                .collect::<Vec<_>>(),
        )]);
        crate::finances_ajustements::appliquer_forcages(conn, self.etab, self.annee, self.eleve, &mut grilles).await?;
        Ok(grilles
            .get(&())
            .and_then(|g| calcul::choisir_tarif(g, article, self.niveau, self.regime, self.qf))
            .map(|t| t.montant_annuel))
    }
}

impl PgEnt {
    /// Aperçu ou préparation des repas d'une période. Les montants sont toujours recalculés ici.
    pub async fn repas_periode_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &RepasPeriodeBody,
    ) -> Result<RepasPeriodeDto, EntDbError> {
        let action = if b.apercu { Action::FacturationLire } else { Action::FacturationGerer };
        self.fin_exiger(etab, actor, role, action).await?;
        annee_valide(&b.annee_scolaire)?;
        let annee = b.annee_scolaire.as_str();
        let mut tx = self.fin_tx(etab).await?;
        // Une préparation à la fois : deux périodes qui se chevauchent, lancées ensemble, factureraient deux fois.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('fin_repas:' || $1::text, 0))")
            .bind(etab)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let p = params_tx(&mut tx, etab).await?;
        let cal = p.calendrier(annee).ok_or_else(|| invalide("année scolaire invalide"))?;
        let (an, mois) = cal.mois(0);
        let debut = chrono::NaiveDate::from_ymd_opt(an, mois, 1).expect("date valide");
        if b.du > b.au || b.du < debut || b.au > cal.dernier_jour() || (b.au - b.du).num_days() > 100 {
            return Err(invalide("période : 100 jours au plus, à l'intérieur de l'année scolaire"));
        }
        if b.au >= aujourd_hui() {
            return Err(invalide("la période doit être terminée : arrêtez-la au plus tard à la veille"));
        }
        let (libelle_article,): (String,) = sqlx::query_as(
            "SELECT libelle FROM ent_fin_article
              WHERE etablissement_id = $1 AND id = $2 AND actif AND categorie = 'restauration' AND unite = 'repas'",
        )
        .bind(etab)
        .bind(b.article_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let libelle_panier: Option<String> = match b.article_panier_id {
            Some(id) if id == b.article_id => return Err(invalide("le panier se facture à un autre article que le repas")),
            Some(id) => Some(
                sqlx::query_scalar(
                    "SELECT libelle FROM ent_fin_article
                      WHERE etablissement_id = $1 AND id = $2 AND actif AND categorie = 'restauration' AND unite = 'repas'",
                )
                .bind(etab)
                .bind(id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?
                .ok_or_else(introuvable)?,
            ),
            None => None,
        };
        let comptes = comptes_de_la_periode(&mut tx, etab, b.du, b.au).await?;
        let concernes: BTreeSet<Uuid> = comptes
            .iter()
            .filter(|(_, c)| {
                c.passages > 0 || c.dus_valides > 0 || (libelle_panier.is_some() && c.paniers > 0)
            })
            .map(|(e, _)| *e)
            .collect();
        if concernes.len() >= 5000 {
            return Err(invalide("plus de 5 000 élèves sur la période : choisissez une période plus courte"));
        }
        let ids: Vec<Uuid> = concernes.into_iter().collect();
        let pris: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT id, btrim(prenom || ' ' || nom) FROM ent_eleve WHERE etablissement_id = $1 AND id = ANY($2)
              ORDER BY nom, prenom, id",
        )
        .bind(etab)
        .bind(&ids)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let sql = format!(
            "SELECT t.id, t.niveau, t.regime, t.qf_min_centimes, t.qf_max_centimes, t.montant_annuel_centimes,
                    (CASE WHEN t.classe_id IS NULL THEN 0 ELSE 8 END + CASE WHEN t.mef_id IS NULL THEN 0 ELSE 4 END
                     + CASE WHEN t.statut_apprenant IS NULL THEN 0 ELSE 2 END + CASE WHEN t.site_id IS NULL THEN 0 ELSE 1 END)::INT
               FROM ent_fin_tarif t
               JOIN ent_eleve e ON e.etablissement_id = t.etablissement_id AND e.id = $4
               LEFT JOIN ent_classe c ON c.id = e.classe_id AND c.etablissement_id = e.etablissement_id
              WHERE t.etablissement_id = $1 AND t.annee_scolaire = $2 AND t.article_id = $5 AND t.actif
                AND (t.classe_id IS NULL OR t.classe_id = e.classe_id)
                AND (t.mef_id IS NULL OR t.mef_id = c.mef_id)
                AND (t.site_id IS NULL OR t.site_id = c.site_id)
                AND (t.statut_apprenant IS NULL OR t.statut_apprenant = CASE WHEN EXISTS (
                       SELECT 1 FROM ent_apprentissage_contrat k WHERE k.etablissement_id = e.etablissement_id
                          AND k.eleve_id = e.id AND k.fin >= $3
                          AND k.etat IN ('signe', 'transmis_opco', 'depose', 'en_cours')) THEN 'apprenti' ELSE 'scolaire' END)
                AND {}",
            crate::finances::sql_tarif_applicable("$3")
        );
        let mut lignes = Vec::new();
        let mut a_poser: Vec<LigneAFacturer> = Vec::new();
        let mut total = 0_i64;
        for (eleve, nom) in pris {
            let compte = comptes.get(&eleve).copied().unwrap_or_default();
            // Garde alternée : il faut le jour de chaque repas, que le mois validé ne garde pas.
            let alternance = alternance_active(&mut tx, etab, eleve).await?;
            let (repas, remises) = if alternance {
                (compte.passages, 0)
            } else {
                (
                    compte.passages_hors_valides + (compte.dus_valides - compte.remises).max(0),
                    compte.remises,
                )
            };
            let paniers = if libelle_panier.is_some() { compte.paniers } else { 0 };
            let mut ligne = RepasLigneDto {
                eleve_id: eleve,
                eleve: nom.clone(),
                repas,
                paniers,
                remises,
                prix_centimes: None,
                total_centimes: 0,
                ecarte: None,
            };
            let ecarter = |l: &mut RepasLigneDto, m: &str| l.ecarte = Some(m.to_string());
            let cle_periode = format!("repas:{}:{}:{}:{eleve}", b.du, b.au, b.article_id);
            let (chevauche,): (bool,) = sqlx::query_as(
                "SELECT EXISTS (SELECT 1 FROM ent_fac_ligne l
                                  JOIN ent_fac_facture f ON f.etablissement_id = l.etablissement_id AND f.id = l.facture_id
                                 WHERE l.etablissement_id = $1 AND l.eleve_id = $2
                                   AND f.statut <> 'annulee' AND l.source_cle LIKE 'repas:%'
                                   AND l.periode_debut <= $4 AND l.periode_fin >= $3
                                   AND NOT (f.statut = 'brouillon' AND l.source_cle LIKE $5 || ':%'))",
            )
            .bind(etab)
            .bind(eleve)
            .bind(b.du)
            .bind(b.au)
            .bind(&cle_periode)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            let fiche = crate::finances::eleve_facturable(&mut tx, etab, eleve).await?;
            let Some(fiche) = fiche else { continue };
            if b.exclus.contains(&eleve) {
                ecarter(&mut ligne, "Laissé de côté à la main");
            } else if chevauche {
                ecarter(&mut ligne, "Repas déjà facturés sur une partie de cette période (avec cet article ou un autre article repas)");
            } else {
                match au_forfait(&mut tx, etab, annee, eleve).await? {
                    Some(false) => {}
                    Some(true) if compte.remises > 0 => ecarter(
                        &mut ligne,
                        &format!(
                            "Au forfait : les repas sont sur la facture de l'année ; {} jour(s) de remise accordée à déduire par un avoir",
                            compte.remises
                        ),
                    ),
                    Some(true) => ecarter(&mut ligne, "Au forfait : les repas sont sur la facture de l'année"),
                    None => ecarter(&mut ligne, "Forfait à vérifier : la facture de l'année ne se calcule pas (payeur ?)"),
                }
            }
            if ligne.ecarte.is_none() && repas == 0 && paniers == 0 {
                ecarter(&mut ligne, "Rien à facturer : les jours dus sont couverts par une remise accordée");
            }
            if ligne.ecarte.is_some() {
                lignes.push(ligne);
                continue;
            }
            let lus = payeurs_pour_facturer(&mut tx, etab, eleve, "restauration", b.du).await?;
            // Rang 1 seulement : le payeur suivant ne reçoit que ce qu'un plafond d'organisme ne couvre pas.
            let organisme = lus.as_ref().is_some_and(|l| l.rang1().any(|p| p.type_debiteur == "organisme"));
            let parts: Vec<(Uuid, i64)> =
                lus.map(|l| l.rang1().map(|p| (p.foyer_id, p.part_bps)).collect()).unwrap_or_default();
            if parts.is_empty() {
                ecarter(&mut ligne, "Aucun payeur pour la restauration");
                lignes.push(ligne);
                continue;
            }
            // La prise en charge (période, plafond) n'est pas vérifiée ici : rien à un organisme d'office.
            if organisme {
                ecarter(&mut ligne, "Payeur organisme : vérifiez la prise en charge et facturez à la main");
                lignes.push(ligne);
                continue;
            }
            let tranches = crate::facturation_payeurs::tranches(&mut tx, etab, eleve, "restauration", b.du, b.au).await?;
            let repartitions: Vec<Vec<(Uuid, i64)>> = tranches
                .into_iter()
                .map(|mut t| {
                    t.parts.sort_unstable();
                    t.parts
                })
                .collect();
            if repartitions.windows(2).any(|w| w[0] != w[1]) {
                ecarter(&mut ligne, "Le payeur change pendant la période : préparez une période avant et une après");
                lignes.push(ligne);
                continue;
            }
            // Quotient du payeur principal (la plus grosse part).
            let principal = parts.iter().max_by_key(|p| p.1).map(|p| p.0);
            let qf: Option<i64> = sqlx::query_scalar(
                "SELECT quotient_centimes FROM (
                    SELECT quotient_centimes, 1 AS rang FROM ent_foyer_quotient
                     WHERE etablissement_id = $1 AND annee_scolaire = $2 AND foyer_id = $3
                    UNION ALL
                    SELECT quotient_centimes, 0 FROM ent_fin_tranche_imposee
                     WHERE etablissement_id = $1 AND annee_scolaire = $2 AND foyer_id = $3 AND retire_le IS NULL) q
                  ORDER BY rang LIMIT 1",
            )
            .bind(etab)
            .bind(annee)
            .bind(principal)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            let regime = calcul::regime_normalise(Some(&fiche.regime));
            let ctx = Prix { sql: &sql, etab, annee, eleve, du: b.du, niveau: fiche.niveau.as_deref(), regime: &regime, qf };
            let prix = if repas > 0 { ctx.lire(&mut tx, b.article_id).await? } else { Some(0) };
            let Some(prix) = prix else {
                ecarter(&mut ligne, "Aucun prix du repas dans la grille pour cet élève");
                lignes.push(ligne);
                continue;
            };
            let prix_panier = match b.article_panier_id {
                Some(article) if paniers > 0 => match ctx.lire(&mut tx, article).await? {
                    Some(p) => p,
                    None => {
                        ecarter(&mut ligne, "Aucun prix du panier dans la grille pour cet élève");
                        lignes.push(ligne);
                        continue;
                    }
                },
                _ => 0,
            };
            ligne.prix_centimes = Some(prix);
            let total_repas = prix.saturating_mul(repas);
            let total_paniers = prix_panier.saturating_mul(paniers);
            ligne.total_centimes = total_repas.saturating_add(total_paniers);
            total = total.saturating_add(ligne.total_centimes);
            // Garde alternée (option de l'élève) : chaque repas au parent qui héberge l'enfant ce jour-là.
            let (du, au) = (b.du.format("%d/%m/%Y"), b.au.format("%d/%m/%Y"));
            let libelle = if alternance {
                // Sans nombre : chaque parent n'en paie qu'une partie, portée par la quantité ou le montant de sa ligne.
                format!("{libelle_article} — {nom} : repas du {du} au {au} (selon la garde)")
            } else {
                format!("{libelle_article} — {nom} : {repas} repas du {du} au {au}")
            };
            let montants = if alternance {
                let par_jour: Vec<(chrono::NaiveDate, i64)> = sqlx::query_as(
                    "SELECT jour, count(*) FROM ent_repas_passage
                      WHERE etablissement_id = $1 AND eleve_id = $2 AND NOT annule AND jour BETWEEN $3 AND $4
                      GROUP BY jour ORDER BY jour",
                )
                .bind(etab)
                .bind(eleve)
                .bind(b.du)
                .bind(b.au)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
                let mut jours = Vec::new();
                for (jour, n) in par_jour {
                    jours.push((payeur_du_jour(&mut tx, etab, eleve, jour, &parts).await?, n));
                }
                imputer(&jours, &parts, prix)
            } else {
                calcul::repartir(total_repas, &parts)
            };
            for (foyer, part) in montants {
                if part == 0 {
                    continue;
                }
                // Une ligne entière garde « quantité × prix » ; une part partagée est un montant.
                let entier = part == total_repas || (alternance && prix > 0 && part % prix == 0);
                a_poser.push(LigneAFacturer {
                    foyer_id: foyer,
                    eleve_id: Some(eleve),
                    article_id: Some(b.article_id),
                    categorie: "restauration".into(),
                    libelle: libelle.clone(),
                    quantite: if entier { i32::try_from(if prix > 0 { part / prix } else { repas }).unwrap_or(i32::MAX) } else { 1 },
                    unitaire: if entier { prix } else { part },
                    source_cle: format!("{cle_periode}:{foyer}"),
                    periode: Some((b.du, b.au)),
                });
            }
            if let (Some(article), Some(nom_panier)) = (b.article_panier_id, libelle_panier.as_deref()) {
                for (foyer, part) in calcul::repartir(total_paniers, &parts) {
                    if part == 0 {
                        continue;
                    }
                    let entier = part == total_paniers;
                    a_poser.push(LigneAFacturer {
                        foyer_id: foyer,
                        eleve_id: Some(eleve),
                        article_id: Some(article),
                        categorie: "restauration".into(),
                        libelle: format!("{nom_panier} — {nom} : {paniers} panier(s) du {du} au {au}"),
                        quantite: if entier { i32::try_from(paniers).unwrap_or(i32::MAX) } else { 1 },
                        unitaire: if entier { prix_panier } else { part },
                        source_cle: format!("{cle_periode}:panier:{foyer}"),
                        periode: Some((b.du, b.au)),
                    });
                }
            }
            lignes.push(ligne);
        }
        let mut posees = 0;
        if b.apercu {
            // La consultation n'écrit rien (le calcul peut ouvrir des tâches de payeur).
            tx.rollback().await.map_err(db)?;
        } else {
            let prefixe = format!("repas:{}:{}:{}:%", b.du, b.au, b.article_id);
            crate::finances_auto::retirer_lignes_brouillon(&mut tx, etab, &prefixe, None, None).await?;
            posees = crate::finances::inserer_lignes(
                &mut tx,
                etab,
                Some(annee),
                "evenement",
                &format!("Repas du {} au {}", b.du.format("%d/%m/%Y"), b.au.format("%d/%m/%Y")),
                a_poser,
                Some(actor),
                Causalite::default(),
            )
            .await?
            .creees;
            journaliser_tx(
                &mut tx,
                &Acte::new(etab, Some(actor), role, Chemin::Finances, "repas.preparer", "facture")
                    .detail(&format!("{posees} lignes de repas du {} au {}", b.du, b.au)),
            )
            .await?;
            tx.commit().await.map_err(db)?;
        }
        Ok(RepasPeriodeDto { apercu: b.apercu, lignes, total_centimes: total, posees })
    }
}
