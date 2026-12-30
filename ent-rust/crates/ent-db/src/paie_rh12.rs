//! Socle 49 (paie), lot RH12b (`docs/socles/49_PAIE.md` §34.3, §34.13 ; RHP-283 à RHP-288 ; R-RH51) : le moteur de calcul `ent-paie`
//! branché sur la base.
//!
//! * **Profil de cotisation** d'un contrat (RHP-283) : population, classification EPNL, prévoyance, complémentaire santé, par périodes ;
//!   le salarié hérite du profil de son contrat, aucune case libre.
//! * **Référentiel à date** : les valeurs validées de RH11 (plateforme et employeur) en vigueur à la fin du mois sont lues dans un
//!   instantané ; chaque bulletin en garde la version de chaque valeur lue.
//! * **Calcul du mois** (RHP-284) : un calcul vivant par employeur et par mois ; tout ou rien (un salarié sans profil, sans
//!   rémunération ou un paramètre absent refuse le calcul entier, en listant tout ce qui manque). **Simulation** sans effet (RHP-285).
//! * **Contrôles** (RHP-286) enregistrés par bulletin ; un bulletin à anomalie bloquante empêche la validation.
//! * **Validation** (RHP-288) par une AUTRE personne que celle qui a lancé le calcul (`paie.valider`) : chaque bulletin est **rejoué**
//!   et doit rendre la même empreinte, les cumuls doivent être ceux du calcul ; puis les cumuls de l'année sont mis à jour.
//! * **Ajout seul** : un bulletin, ses lignes, ses entrées et ses références ne changent plus ; un calcul validé ne s'annule pas.
//!
//! Hors de ce lot : lecture d'un bulletin sur motif journalisé, PDF et coffre (RH16), absences et maintien (RH13), variables arrêtées
//! (RH4), DSN (RH17), paiement et journal comptable (RH19), levée motivée d'une anomalie (RHP-287), routes HTTP et écrans.

use crate::internat_nuit::{conflit, db, refus};
use crate::paie_rh1::journaliser_detail;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_paie as paie;
use ent_types::paie_rh::*;
use sqlx::{PgConnection, Row};
use std::collections::BTreeMap;
use uuid::Uuid;

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

fn exclusion(e: &sqlx::Error) -> bool {
    matches!(e, sqlx::Error::Database(d) if d.code().as_deref() == Some("23P01"))
}

fn unicite(e: &sqlx::Error) -> bool {
    matches!(e, sqlx::Error::Database(d) if d.code().as_deref() == Some("23505"))
}

const UN: i64 = 1_000_000;

/// Deux contrats couvrent le mois : le moteur ne paie qu'un contrat par bulletin. Ce salarié seul est écarté du calcul (jamais payé
/// à moitié en silence) ; les autres sont calculés.
const DEUX_CONTRATS: &str = "deux contrats couvrent ce mois et un bulletin n'en porte qu'un. Une simple prolongation s'enregistre \
    en avenant de durée du premier contrat, sans second contrat ; si le second est déjà signé ou s'il y a bien deux contrats, faire et \
    payer son bulletin hors de ScolIA ce mois-là";

/// Salariés de l'employeur sous contrat ce mois-là, avec leur nombre de contrats et leur nom.
async fn sous_contrat_sans_bulletin(
    conn: &mut PgConnection,
    etab: Uuid,
    employeur: Uuid,
    calcul: Uuid,
    debut: NaiveDate,
    fin: NaiveDate,
) -> Result<Vec<String>, EntDbError> {
    let l: Vec<(String, Option<String>, i64)> = sqlx::query_as(concat!(
        "SELECT s.matricule, ",
        crate::paie_rh1::sql_nom_salarie!(),
        ", (SELECT count(*) FROM ent_rh_contrat k WHERE k.etablissement_id = s.etablissement_id AND k.salarie_id = s.id \
              AND k.etat IN ('signe', 'en_cours', 'rompu', 'termine') \
              AND k.du <= $5 AND COALESCE(LEAST(k.au, k.fin_le), k.au, k.fin_le, $5) >= $4) \
           FROM ent_rh_salarie s WHERE s.etablissement_id = $1 AND s.employeur_id = $2 \
            AND NOT EXISTS (SELECT 1 FROM ent_paie_bulletin b WHERE b.etablissement_id = s.etablissement_id \
              AND b.calcul_id = $3 AND b.salarie_id = s.id) \
          ORDER BY s.matricule"
    ))
    .bind(etab)
    .bind(employeur)
    .bind(calcul)
    .bind(debut)
    .bind(fin)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .filter(|(_, _, n)| *n > 0)
        .map(|(matricule, nom, n)| {
            let qui = nom.map_or_else(|| matricule.clone(), |x| format!("{x} ({matricule})"));
            if n > 1 {
                format!("{qui} : {DEUX_CONTRATS}")
            } else {
                format!("{qui} : contrat ajouté après le calcul, annuler et recalculer (avant validation)")
            }
        })
        .collect())
}

/// Salariés de l'employeur que deux contrats écartent du calcul de ce mois.
pub(crate) async fn salaries_a_deux_contrats(
    conn: &mut PgConnection,
    etab: Uuid,
    employeur: Uuid,
    debut: NaiveDate,
    fin: NaiveDate,
) -> Result<Vec<Uuid>, EntDbError> {
    sqlx::query_scalar(
        "SELECT k.salarie_id FROM ent_rh_contrat k JOIN ent_rh_salarie s \
           ON s.etablissement_id = k.etablissement_id AND s.id = k.salarie_id \
          WHERE k.etablissement_id = $1 AND s.employeur_id = $2 AND k.etat IN ('signe', 'en_cours', 'rompu', 'termine') \
            AND k.du <= $4 AND COALESCE(LEAST(k.au, k.fin_le), k.au, k.fin_le, $4) >= $3 \
          GROUP BY k.salarie_id HAVING count(*) > 1",
    )
    .bind(etab)
    .bind(employeur)
    .bind(debut)
    .bind(fin)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// R-RH58 : retire d'un calcul tout ce qui dit l'impôt du foyer, pour qui n'établit pas la paie. L'empreinte est calculée sur le
/// taux et le montant : elle permettrait de les retrouver par essais, elle part aussi.
fn expurger_impot(mut d: CalculPaieDto) -> CalculPaieDto {
    for b in &mut d.bulletins {
        b.net_imposable_centimes = 0;
        b.pas_centimes = 0;
        b.net_a_payer_centimes = 0;
        b.empreinte = String::new();
        b.lignes.retain(|l| l.rubrique != paie::catalogue::PAS);
    }
    d
}

fn population_de(s: &str) -> Option<paie::Population> {
    match s {
        "non_cadre" => Some(paie::Population::NonCadre),
        "cadre" => Some(paie::Population::Cadre),
        "apprenti" => Some(paie::Population::Apprenti),
        "stagiaire" => Some(paie::Population::StagiaireGratifie),
        _ => None,
    }
}

fn nature_absence_de(s: &str) -> Option<paie::NatureAbsence> {
    match s {
        "non_remuneree" => Some(paie::NatureAbsence::NonRemuneree),
        "arret" => Some(paie::NatureAbsence::Arret),
        "conge" => Some(paie::NatureAbsence::Conge),
        _ => None,
    }
}

fn nature_absence_code(n: paie::NatureAbsence) -> &'static str {
    n.code()
}

fn nature_absence_depuis_code(c: &str) -> Option<paie::NatureAbsence> {
    [
        paie::NatureAbsence::NonRemuneree,
        paie::NatureAbsence::Arret,
        paie::NatureAbsence::Conge,
    ]
    .into_iter()
    .find(|n| nature_absence_code(*n) == c)
}

fn nature_ligne(n: paie::Nature) -> &'static str {
    match n {
        paie::Nature::Gain => "gain",
        paie::Nature::Cotisation => "cotisation",
        paie::Nature::Reduction => "reduction",
        paie::Nature::NonSoumis => "non_soumis",
        paie::Nature::Retenue => "retenue",
    }
}

pub(crate) fn bornes_mois(annee: i32, mois: u32) -> Result<(NaiveDate, NaiveDate), EntDbError> {
    if !(2000..=2200).contains(&annee) || !(1..=12).contains(&mois) {
        return Err(refus("période de paie hors bornes"));
    }
    let debut =
        NaiveDate::from_ymd_opt(annee, mois, 1).ok_or_else(|| refus("période de paie invalide"))?;
    let suivant = if mois == 12 {
        NaiveDate::from_ymd_opt(annee + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(annee, mois + 1, 1)
    }
    .ok_or_else(|| refus("période de paie invalide"))?;
    Ok((debut, suivant - Duration::days(1)))
}

fn libelle(rubrique: &str) -> String {
    match paie::catalogue::libelle(rubrique) {
        Some(l) => l.to_string(),
        None => format!(
            "Prime {}",
            rubrique.trim_start_matches(paie::catalogue::PRIME_PREFIXE)
        ),
    }
}

fn lignes_dto(b: &paie::Bulletin) -> Vec<LigneBulletinDto> {
    b.lignes
        .iter()
        .map(|l| LigneBulletinDto {
            rubrique: l.rubrique.clone(),
            libelle: libelle(&l.rubrique),
            nature: nature_ligne(l.nature).to_string(),
            base_centimes: l.base_centimes,
            taux_sal_pm: l.taux_sal_pm,
            taux_pat_pm: l.taux_pat_pm,
            montant_sal_centimes: l.montant_sal_centimes,
            montant_pat_centimes: l.montant_pat_centimes,
        })
        .collect()
}

fn anomalies_dto(a: &[paie::Anomalie]) -> Vec<AnomaliePaieDto> {
    a.iter()
        .map(|x| AnomaliePaieDto {
            code: x.code.to_string(),
            gravite: match x.gravite {
                paie::Gravite::Bloquante => "bloquante",
                paie::Gravite::Avertissement => "avertissement",
            }
            .to_string(),
            message: x.message.clone(),
        })
        .collect()
}

fn bulletin_dto(
    id: Option<Uuid>,
    salarie: Uuid,
    numero: &str,
    b: &paie::Bulletin,
    anomalies: &[paie::Anomalie],
) -> BulletinPaieDto {
    BulletinPaieDto {
        id,
        salarie_id: salarie,
        salarie_nom: None,
        numero: numero.to_string(),
        brut_centimes: b.brut_centimes,
        total_cotisations_sal_centimes: b.total_cotisations_sal_centimes,
        total_cotisations_pat_centimes: b.total_cotisations_pat_centimes,
        net_social_centimes: b.net_social_centimes,
        net_imposable_centimes: b.net_imposable_centimes,
        pas_centimes: b.pas_centimes,
        net_a_payer_centimes: b.net_a_payer_centimes,
        cout_employeur_centimes: b.cout_employeur_centimes,
        empreinte: b.empreinte.clone(),
        anomalies: anomalies_dto(anomalies),
        lignes: lignes_dto(b),
    }
}

/// Instantané du référentiel en vigueur à `date` : valeurs validées de la plateforme puis de l'employeur ; la version d'une valeur est
/// l'identifiant de sa ligne (R-RH51).
pub(crate) async fn referentiel_a(
    conn: &mut PgConnection,
    etab: Uuid,
    employeur: Uuid,
    date: NaiveDate,
) -> Result<paie::Referentiel, EntDbError> {
    let mut r = paie::Referentiel::new();
    let nationaux: Vec<(String, String, i64, Uuid)> = sqlx::query_as(
        "SELECT code, cle, valeur, id FROM ent_paie_parametre WHERE etat = 'valide' AND du <= $1 AND (au IS NULL OR au >= $1)",
    )
    .bind(date)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    for (code, cle, valeur, id) in nationaux {
        r.inserer(&code, &cle, valeur, &id.to_string());
    }
    let propres: Vec<(String, String, i64, Uuid)> = sqlx::query_as(
        "SELECT code, cle, valeur, id FROM ent_paie_param_employeur WHERE etablissement_id = $1 AND employeur_id = $2 \
         AND etat = 'valide' AND du <= $3 AND (au IS NULL OR au >= $3)",
    )
    .bind(etab)
    .bind(employeur)
    .bind(date)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    for (code, cle, valeur, id) in propres {
        r.inserer(&code, &cle, valeur, &id.to_string());
    }
    Ok(r)
}

async fn cumuls_de(
    conn: &mut PgConnection,
    etab: Uuid,
    salarie: Uuid,
    annee: i32,
) -> Result<paie::Cumuls, EntDbError> {
    let l: Vec<(String, i64)> = sqlx::query_as(
        "SELECT code, montant_centimes FROM ent_paie_cumul WHERE etablissement_id = $1 AND salarie_id = $2 AND annee = $3",
    )
    .bind(etab)
    .bind(salarie)
    .bind(annee)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut c = paie::Cumuls::vides(annee);
    c.valeurs = l.into_iter().collect();
    Ok(c)
}

/// Ce que la base sait d'un salarié pour un mois : contrat, rémunération, profil.
pub(crate) struct Charge {
    pub(crate) salarie: Uuid,
    pub(crate) matricule: String,
    pub(crate) contrat: Uuid,
    pub(crate) entrees: paie::Entrees,
}

fn anciennete_annees(depuis: NaiveDate, au: NaiveDate) -> u32 {
    if au <= depuis {
        return 0;
    }
    let mut a = au.year() - depuis.year();
    if (au.month(), au.day()) < (depuis.month(), depuis.day()) {
        a -= 1;
    }
    a.max(0) as u32
}

/// Moyenne des salaires des périodes, pondérée par leurs jours dans `[du, au]` ; `None` si une seule période (ou aucune).
fn salaire_pondere(
    segments: &[(NaiveDate, Option<NaiveDate>, i64)],
    du: NaiveDate,
    au: NaiveDate,
) -> Option<i64> {
    if segments.len() < 2 {
        return None;
    }
    let (mut somme, mut jours) = (0i64, 0i64);
    for (d, f, montant) in segments {
        let n = (f.map_or(au, |f| f.min(au)) - (*d).max(du)).num_days() + 1;
        if n > 0 {
            somme += montant * n;
            jours += n;
        }
    }
    (jours > 0).then(|| paie::montant::rapport(somme, 1, jours))
}

/// Charge le contrat vivant du mois, la rémunération à date et le profil ; `Ok(None)` : aucun contrat ce mois-là (rien à payer).
/// `Err(motif)` : de quoi expliquer ce qui manque au dossier (le calcul entier est refusé) ; le motif nomme le salarié.
pub(crate) async fn charger(
    conn: &mut PgConnection,
    etab: Uuid,
    salarie: Uuid,
    matricule: &str,
    debut: NaiveDate,
    fin: NaiveDate,
) -> Result<Result<Option<Charge>, String>, EntDbError> {
    let motif = match charger_dossier(&mut *conn, etab, salarie, matricule, debut, fin).await? {
        Ok(c) => return Ok(Ok(c)),
        Err(m) => m,
    };
    let nom: Option<Option<String>> = sqlx::query_scalar(concat!(
        "SELECT ",
        crate::paie_rh1::sql_nom_salarie!(),
        " FROM ent_rh_salarie s WHERE s.etablissement_id = $1 AND s.id = $2"
    ))
    .bind(etab)
    .bind(salarie)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    Ok(Err(match nom.flatten() {
        Some(n) => motif.replacen(matricule, &format!("{n} ({matricule})"), 1),
        None => motif,
    }))
}

async fn charger_dossier(
    conn: &mut PgConnection,
    etab: Uuid,
    salarie: Uuid,
    matricule: &str,
    debut: NaiveDate,
    fin: NaiveDate,
) -> Result<Result<Option<Charge>, String>, EntDbError> {
    type K = (
        Uuid,
        String,
        i32,
        Option<i32>,
        NaiveDate,
        NaiveDate,
        Option<NaiveDate>,
        Option<NaiveDate>,
    );
    let k: Vec<K> = sqlx::query_as(
        "SELECT id, type_contrat, quotite_bps, duree_hebdo_minutes, anciennete_du, du, au, fin_le FROM ent_rh_contrat \
         WHERE etablissement_id = $1 AND salarie_id = $2 AND etat IN ('signe', 'en_cours', 'rompu', 'termine') \
           AND du <= $4 AND COALESCE(LEAST(au, fin_le), au, fin_le, $4) >= $3 \
         ORDER BY du DESC LIMIT 2",
    )
    .bind(etab)
    .bind(salarie)
    .bind(debut)
    .bind(fin)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    if k.len() > 1 {
        return Ok(Err(format!("{matricule} : {DEUX_CONTRATS}")));
    }
    let Some((contrat, type_contrat, quotite, hebdo, anciennete_du, du, au, fin_le)) =
        k.into_iter().next()
    else {
        return Ok(Ok(None));
    };
    let fin_contrat = [au, fin_le].into_iter().flatten().min();
    let debut_eff = du.max(debut);
    let fin_eff = fin_contrat.map_or(fin, |f| f.min(fin));
    let jours_mois = (fin - debut).num_days() + 1;
    let jours = ((fin_eff - debut_eff).num_days() + 1).clamp(1, jours_mois);
    let presence = paie::montant::rapport(jours, UN, jours_mois).clamp(1, UN);

    // Quotité effective : dernier avenant signé de quotité en vigueur à la fin de la période de présence.
    let avenant: Option<i32> = sqlx::query_scalar(
        "SELECT nouvelle_quotite_bps FROM ent_rh_avenant WHERE etablissement_id = $1 AND contrat_id = $2 AND signe_le IS NOT NULL \
         AND nouvelle_quotite_bps IS NOT NULL AND effet_le <= $3 ORDER BY effet_le DESC, cree_le DESC LIMIT 1",
    )
    .bind(etab)
    .bind(contrat)
    .bind(fin_eff)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let quotite_eff = avenant.unwrap_or(quotite);
    // Heures mensuelles : la durée hebdomadaire × 52 / 12 (rapportée à l'avenant de quotité) ; à défaut, le temps plein légal.
    let base_hebdo =
        hebdo.map_or(2_100, i64::from) * i64::from(quotite_eff) / i64::from(quotite).max(1);
    let heures = paie::montant::rapport(base_hebdo * 100, 52, 12 * 60).clamp(1, 30_000);
    let heures = if hebdo.is_none() {
        paie::montant::rapport(15_167, i64::from(quotite_eff), 10_000).clamp(1, 30_000)
    } else {
        heures
    };

    let jour_paie = fin_eff;
    let salaire: Option<i64> = sqlx::query_scalar(
        "SELECT salaire_base_mensuel_centimes FROM ent_rh_remuneration WHERE etablissement_id = $1 AND contrat_id = $2 \
         AND du <= $3 AND (au IS NULL OR au >= $3)",
    )
    .bind(etab)
    .bind(contrat)
    .bind(jour_paie)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let Some(salaire) = salaire else {
        return Ok(Err(format!(
            "{matricule} : aucune rémunération de référence au {jour_paie}"
        )));
    };
    // Rémunération (ou quotité payée) changée en cours de mois : le salaire de base est la moyenne des périodes, au prorata des
    // jours calendaires de présence, comme la présence elle-même.
    let segments: Vec<(NaiveDate, Option<NaiveDate>, i64)> = sqlx::query_as(
        "SELECT du, au, salaire_base_mensuel_centimes FROM ent_rh_remuneration WHERE etablissement_id = $1 AND contrat_id = $2 \
         AND du <= $4 AND (au IS NULL OR au >= $3) ORDER BY du",
    )
    .bind(etab)
    .bind(contrat)
    .bind(debut_eff)
    .bind(fin_eff)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let salaire = salaire_pondere(&segments, debut_eff, fin_eff).unwrap_or(salaire);
    type P = (String, Option<String>, bool, bool);
    let p: Option<P> = sqlx::query_as(
        "SELECT population, classification, couvert_prevoyance, couvert_mutuelle FROM ent_paie_profil \
         WHERE etablissement_id = $1 AND contrat_id = $2 AND du <= $3 AND (au IS NULL OR au >= $3)",
    )
    .bind(etab)
    .bind(contrat)
    .bind(jour_paie)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let Some((population, classification, prev, mutu)) = p else {
        return Ok(Err(format!(
            "{matricule} : aucun profil de cotisation au {jour_paie}"
        )));
    };
    let Some(population) = population_de(&population) else {
        return Ok(Err(format!("{matricule} : profil inconnu")));
    };
    let mut e = paie::Entrees::simple(
        &salarie.to_string(),
        paie::Periode {
            annee: fin.year(),
            mois: fin.month(),
        },
        population,
        salaire,
    );
    e.cdd = type_contrat == "cdd";
    e.contrat_heures_centiemes = heures;
    e.prorata_presence_pm = presence;
    e.prorata_plafond_pm = presence;
    e.anciennete_annees = anciennete_annees(anciennete_du, fin_eff);
    e.classification = classification;
    e.couvert_prevoyance = prev;
    e.couvert_mutuelle = mutu;
    e.apprentissage_avant_mars_2025 = apprentissage_ancien(population, du);
    Ok(Ok(Some(Charge {
        salarie,
        matricule: matricule.to_string(),
        contrat,
        entrees: e,
    })))
}

/// Apprenti sous contrat antérieur au 1er mars 2025 (date de début du contrat).
fn apprentissage_ancien(population: paie::Population, du: NaiveDate) -> bool {
    population == paie::Population::Apprenti
        && NaiveDate::from_ymd_opt(2025, 3, 1).is_some_and(|d| du < d)
}

/// Variables du mois → entrées du moteur (validation de forme ; les bornes sont celles du moteur).
fn appliquer_variables(e: &mut paie::Entrees, v: &VariablesSalarie) -> Result<(), EntDbError> {
    e.absences = v
        .absences
        .iter()
        .map(|a| {
            nature_absence_de(&a.nature)
                .map(|nature| paie::Absence {
                    nature,
                    heures_centiemes: a.heures_centiemes,
                })
                .ok_or_else(|| refus("nature d'absence inconnue (non_remuneree, arret, conge)"))
        })
        .collect::<Result<_, _>>()?;
    let heures = |l: &[HeuresVariable]| -> Vec<paie::HeuresMajorees> {
        l.iter()
            .map(|h| paie::HeuresMajorees {
                heures_centiemes: h.heures_centiemes,
                majoration_pm: h.majoration_pm,
            })
            .collect()
    };
    e.heures_supplementaires = heures(&v.heures_supplementaires);
    e.heures_complementaires = heures(&v.heures_complementaires);
    e.primes = v
        .primes
        .iter()
        .map(|p| paie::Prime {
            code: p.code.clone(),
            montant_centimes: p.montant_centimes,
            soumise: p.soumise,
        })
        .collect();
    e.maintien_centimes = v.maintien_centimes;
    e.avantages_nature_centimes = v.avantages_nature_centimes;
    e.indemnites_non_soumises_centimes = v.indemnites_non_soumises_centimes;
    e.acomptes_centimes = v.acomptes_centimes;
    e.saisies_centimes = v.saisies_centimes;
    if let Some(p) = v.prorata_presence_pm {
        e.prorata_presence_pm = p;
        e.prorata_plafond_pm = p;
    }
    e.taux_pas_pm = v.taux_pas_pm;
    plafond_apres_absences(e, v.jours_absence_non_payee);
    paie::valider(e).map_err(|_| refus("variables hors bornes (heures, montants, taux ou primes)"))
}

/// Réduit le plafond des jours calendaires d'absence non rémunérée (CSS art. R242-2), sur les jours d'emploi du mois.
fn plafond_apres_absences(e: &mut paie::Entrees, jours_non_payes: u32) {
    if jours_non_payes == 0 {
        return;
    }
    let (a, m) = (e.periode.annee, e.periode.mois);
    let Some((_, jours_mois)) = paie::absences::jours_du_mois(a, m) else {
        return;
    };
    let jours_mois = jours_mois as u32;
    let employes = paie::montant::rapport(e.prorata_plafond_pm, i64::from(jours_mois), UN);
    e.prorata_plafond_pm = paie::prorata_plafond(
        jours_mois,
        u32::try_from(employes).unwrap_or(jours_mois),
        jours_non_payes,
    );
}

fn erreur_calcul(e: paie::ErreurCalcul) -> EntDbError {
    match e {
        paie::ErreurCalcul::ParametresAbsents(_) => {
            conflit("référentiel incomplet à cette date : des paramètres de paie restent à saisir ou à valider")
        }
        paie::ErreurCalcul::EntreeInvalide(_) => {
            refus("entrée du calcul invalide : voir la simulation")
        }
        paie::ErreurCalcul::CumulsAutreAnnee { .. } => refus("cumuls d'une autre année"),
    }
}

impl PgEnt {
    /// RHP-283 : affecte un profil de cotisation à un contrat signé, à partir de `du` (`paie.calculer`). Le profil en cours est fermé la
    /// veille ; un profil qui commence à cette date ou après est refusé.
    pub async fn paie_profil_affecter_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        contrat_id: Uuid,
        s: &AffecterProfilBody,
        maintenant: DateTime<Utc>,
    ) -> Result<ProfilDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieCalculer)
            .await?;
        let Some(population) = population_de(&s.population) else {
            return Err(refus(
                "population : non_cadre, cadre, apprenti ou stagiaire",
            ));
        };
        let classification = s
            .classification
            .as_deref()
            .map(str::trim)
            .filter(|c| !c.is_empty());
        if let Some(c) = classification {
            let ok = c.len() <= 60
                && c.chars()
                    .next()
                    .is_some_and(|x| x.is_ascii_lowercase() || x.is_ascii_digit())
                && c.chars().all(|x| {
                    x.is_ascii_lowercase() || x.is_ascii_digit() || matches!(x, '_' | '.' | '-')
                });
            if !ok {
                return Err(refus("classification invalide"));
            }
            if matches!(
                population,
                paie::Population::Apprenti | paie::Population::StagiaireGratifie
            ) {
                return Err(refus(
                    "pas de classification pour un apprenti ou un stagiaire",
                ));
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let contrat: Option<(String, Uuid)> = sqlx::query_as(
            "SELECT etat, salarie_id FROM ent_rh_contrat WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(contrat_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((etat, salarie)) = contrat else {
            return Err(introuvable());
        };
        // Un contrat court peut être fini avant que le profil soit fixé : sans lui, la paie de l'employeur resterait bloquée.
        if !matches!(etat.as_str(), "signe" | "en_cours" | "rompu" | "termine") {
            return Err(refus("le profil se fixe sur un contrat signé"));
        }
        // Personne ne fixe son propre profil de cotisation.
        if crate::paie_rh3b::est_soi_meme(&mut tx, etab, salarie, actor).await? {
            return Err(EntDbError::Forbidden);
        }
        let posterieur: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_paie_profil WHERE etablissement_id = $1 AND contrat_id = $2 AND du >= $3",
        )
        .bind(etab)
        .bind(contrat_id)
        .bind(s.du)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if posterieur > 0 {
            return Err(conflit("un profil commence à cette date ou après"));
        }
        sqlx::query(
            "UPDATE ent_paie_profil SET au = $3 WHERE etablissement_id = $1 AND contrat_id = $2 AND du < $4 AND (au IS NULL OR au >= $4)",
        )
        .bind(etab)
        .bind(contrat_id)
        .bind(s.du - Duration::days(1))
        .bind(s.du)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_paie_profil (id, etablissement_id, contrat_id, du, population, classification, couvert_prevoyance, \
             couvert_mutuelle, decide_par_user_id, decide_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(id)
        .bind(etab)
        .bind(contrat_id)
        .bind(s.du)
        .bind(population.code())
        .bind(classification)
        .bind(s.couvert_prevoyance)
        .bind(s.couvert_mutuelle)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(|e| {
            if exclusion(&e) {
                conflit("profil en chevauchement")
            } else {
                db(e)
            }
        })?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "profil_affecte",
            Some(salarie),
            Some(id),
            Some(population.code()),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(ProfilDto {
            id,
            contrat_id,
            du: s.du,
            au: None,
            population: population.code().to_string(),
            classification: classification.map(str::to_string),
            couvert_prevoyance: s.couvert_prevoyance,
            couvert_mutuelle: s.couvert_mutuelle,
        })
    }

    /// Profils d'un contrat signé et, s'il n'en a aucun, la proposition à confirmer (`paie.calculer`). Jamais pour soi.
    pub async fn paie_profils_contrat_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        contrat_id: Uuid,
    ) -> Result<ProfilsContratDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieCalculer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let k: Option<(Uuid, String, NaiveDate)> = sqlx::query_as(
            "SELECT salarie_id, type_contrat, du FROM ent_rh_contrat WHERE etablissement_id = $1 AND id = $2 \
             AND etat IN ('signe', 'en_cours', 'rompu', 'termine')",
        )
        .bind(etab)
        .bind(contrat_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (salarie, type_contrat, debut) = k.ok_or_else(introuvable)?;
        if crate::paie_rh3b::est_soi_meme(&mut tx, etab, salarie, actor).await? {
            return Err(EntDbError::Forbidden);
        }
        type L = (
            Uuid,
            NaiveDate,
            Option<NaiveDate>,
            String,
            Option<String>,
            bool,
            bool,
        );
        let lignes: Vec<L> = sqlx::query_as(
            "SELECT id, du, au, population, classification, couvert_prevoyance, couvert_mutuelle FROM ent_paie_profil \
             WHERE etablissement_id = $1 AND contrat_id = $2 ORDER BY du DESC",
        )
        .bind(etab)
        .bind(contrat_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let proposition = if !lignes.is_empty() {
            None
        } else if type_contrat == "alternance" {
            Some(PropositionProfilDto {
                du: debut,
                population: "apprenti".into(),
                classification: None,
                couvert_prevoyance: true,
                couvert_mutuelle: true,
                motif: "contrat en alternance : proposé « apprenti » ; pour un contrat de professionnalisation, choisir non cadre \
                        ou cadre"
                    .into(),
            })
        } else {
            let precedent: Option<(String, Option<String>, bool, bool)> = sqlx::query_as(
                "SELECT p.population, p.classification, p.couvert_prevoyance, p.couvert_mutuelle FROM ent_paie_profil p \
                   JOIN ent_rh_contrat k ON k.etablissement_id = p.etablissement_id AND k.id = p.contrat_id \
                  WHERE p.etablissement_id = $1 AND k.salarie_id = $2 AND p.population IN ('cadre', 'non_cadre') \
                  ORDER BY p.du DESC LIMIT 1",
            )
            .bind(etab)
            .bind(salarie)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            Some(match precedent {
                Some((population, classification, couvert_prevoyance, couvert_mutuelle)) => PropositionProfilDto {
                    du: debut,
                    population,
                    classification,
                    couvert_prevoyance,
                    couvert_mutuelle,
                    motif: "repris du profil du contrat précédent de ce salarié : à vérifier".into(),
                },
                None => PropositionProfilDto {
                    du: debut,
                    population: "non_cadre".into(),
                    classification: None,
                    couvert_prevoyance: true,
                    couvert_mutuelle: true,
                    motif: "proposé « non cadre » : choisir « cadre » si le contrat ou la classification le prévoit".into(),
                },
            })
        };
        tx.commit().await.map_err(db)?;
        Ok(ProfilsContratDto {
            profils: lignes
                .into_iter()
                .map(
                    |(
                        id,
                        du,
                        au,
                        population,
                        classification,
                        couvert_prevoyance,
                        couvert_mutuelle,
                    )| ProfilDto {
                        id,
                        contrat_id,
                        du,
                        au,
                        population,
                        classification,
                        couvert_prevoyance,
                        couvert_mutuelle,
                    },
                )
                .collect(),
            proposition,
        })
    }

    /// RHP-285 : simule le bulletin d'un salarié pour un mois, sans rien enregistrer (`paie.calculer`).
    pub async fn paie_simuler_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &SimulerBulletinBody,
    ) -> Result<BulletinPaieDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieCalculer)
            .await?;
        let (debut, fin) = bornes_mois(s.annee, s.mois)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let matricule: Option<String> = sqlx::query_scalar(
            "SELECT matricule FROM ent_rh_salarie WHERE etablissement_id = $1 AND id = $2 AND employeur_id = $3",
        )
        .bind(etab)
        .bind(s.variables.salarie_id)
        .bind(s.employeur_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let matricule = matricule.ok_or_else(introuvable)?;
        let charge = match charger(
            &mut tx,
            etab,
            s.variables.salarie_id,
            &matricule,
            debut,
            fin,
        )
        .await?
        {
            Ok(Some(c)) => c,
            Ok(None) => return Err(refus("aucun contrat ce mois-là")),
            Err(m) => return Err(EntDbError::ConflitDossierDetail(m)),
        };
        let mut e = charge.entrees.clone();
        appliquer_variables(&mut e, &s.variables)?;
        let r = referentiel_a(&mut tx, etab, s.employeur_id, fin).await?;
        let cumuls = cumuls_de(&mut tx, etab, charge.salarie, s.annee).await?;
        tx.commit().await.map_err(db)?;
        let b = paie::calculer(&e, &r, &cumuls).map_err(erreur_calcul)?;
        let anomalies = paie::controler(&e, &b, &r, &paie::ContexteControle::default());
        Ok(bulletin_dto(
            None,
            charge.salarie,
            &numero(s.annee, s.mois, &charge.matricule),
            &b,
            &anomalies,
        ))
    }

    /// Pré-contrôle de la paie du mois (RHP-286) : ce qui empêcherait le calcul (salariés sans profil ni rémunération, valeurs absentes
    /// du référentiel à la fin du mois), sans rien écrire (`paie.calculer`).
    pub async fn paie_precontrole_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        employeur_id: Uuid,
        annee: i32,
        mois: u32,
    ) -> Result<PrecontroleDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieCalculer)
            .await?;
        let (debut, fin) = bornes_mois(annee, mois)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let existe: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_rh_employeur WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(employeur_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if existe.is_none() {
            return Err(introuvable());
        }
        let salaries: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT id, matricule FROM ent_rh_salarie WHERE etablissement_id = $1 AND employeur_id = $2 ORDER BY matricule",
        )
        .bind(etab)
        .bind(employeur_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut charges = Vec::new();
        let mut manques = Vec::new();
        for (id, matricule) in &salaries {
            match charger(&mut tx, etab, *id, matricule, debut, fin).await? {
                Ok(Some(c)) => charges.push(c),
                Ok(None) => {}
                Err(m) => manques.push(m),
            }
        }
        let r = referentiel_a(&mut tx, etab, employeur_id, fin).await?;
        tx.commit().await.map_err(db)?;
        let mut absents = std::collections::BTreeSet::new();
        for c in &charges {
            absents.extend(paie::parametres_manquants(&c.entrees, &r));
        }
        Ok(PrecontroleDto {
            salaries_sous_contrat: charges.len() as i32,
            manques,
            parametres_absents: absents
                .into_iter()
                .map(|(code, cle)| ParametreAbsentDto { code, cle })
                .collect(),
        })
    }

    /// RHP-284 : calcule la paie du mois de l'employeur (`paie.calculer`). Tout ou rien ; un seul calcul vivant par mois.
    pub async fn paie_calculer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &CalculerPaieBody,
        maintenant: DateTime<Utc>,
    ) -> Result<CalculPaieDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieCalculer)
            .await?;
        let (debut, fin) = bornes_mois(s.annee, s.mois)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let employeur: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_rh_employeur WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(s.employeur_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if employeur.is_none() {
            return Err(introuvable());
        }
        let anterieur: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_paie_calcul WHERE etablissement_id = $1 AND employeur_id = $2 AND annee = $3 AND mois < $4 \
             AND etat = 'calcule'",
        )
        .bind(etab)
        .bind(s.employeur_id)
        .bind(s.annee)
        .bind(s.mois as i32)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if anterieur > 0 {
            return Err(conflit(
                "un mois précédent de l'année est calculé mais pas validé : le valider ou l'annuler d'abord (cumuls)",
            ));
        }
        let salaries: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT id, matricule FROM ent_rh_salarie WHERE etablissement_id = $1 AND employeur_id = $2 ORDER BY matricule",
        )
        .bind(etab)
        .bind(s.employeur_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut charges = Vec::new();
        let mut manques = Vec::new();
        let mut ecartes = Vec::new();
        let mut motifs_ecartes = Vec::new();
        for (id, matricule) in &salaries {
            match charger(&mut tx, etab, *id, matricule, debut, fin).await? {
                Ok(Some(c)) => charges.push(c),
                Ok(None) => {}
                Err(m) if m.ends_with(DEUX_CONTRATS) => {
                    ecartes.push(*id);
                    motifs_ecartes.push(m);
                }
                Err(m) => manques.push(m),
            }
        }
        if !manques.is_empty() {
            return Err(EntDbError::ConflitDossierDetail(format!(
                "calcul impossible : {}",
                manques.join(" ; ")
            )));
        }
        if charges.is_empty() {
            return Err(if ecartes.is_empty() {
                refus("aucun salarié sous contrat ce mois-là")
            } else {
                EntDbError::ConflitDossierDetail(motifs_ecartes.join(" ; "))
            });
        }
        for v in s
            .variables
            .iter()
            .filter(|v| !ecartes.contains(&v.salarie_id))
        {
            if !charges.iter().any(|c| c.salarie == v.salarie_id) {
                return Err(refus(
                    "variables fournies pour un salarié sans contrat ce mois-là",
                ));
            }
        }
        if s.variables.iter().enumerate().any(|(i, v)| {
            s.variables[..i]
                .iter()
                .any(|w| w.salarie_id == v.salarie_id)
        }) {
            return Err(refus("variables en double pour un salarié"));
        }
        let r = referentiel_a(&mut tx, etab, s.employeur_id, fin).await?;

        // Calculs et contrôles d'abord (rien n'est écrit tant que tout n'est pas calculé).
        struct Calcule {
            charge: Charge,
            entrees: paie::Entrees,
            cumuls: paie::Cumuls,
            bulletin: paie::Bulletin,
            anomalies: Vec<paie::Anomalie>,
        }
        let mut calcules = Vec::new();
        for c in charges {
            let mut e = c.entrees.clone();
            if let Some(v) = s.variables.iter().find(|v| v.salarie_id == c.salarie) {
                appliquer_variables(&mut e, v)?;
            }
            let cumuls = cumuls_de(&mut tx, etab, c.salarie, s.annee).await?;
            let b = paie::calculer(&e, &r, &cumuls).map_err(erreur_calcul)?;
            let precedent: Option<i64> = sqlx::query_scalar(
                "SELECT b.net_a_payer_centimes FROM ent_paie_bulletin b JOIN ent_paie_calcul k \
                   ON k.etablissement_id = b.etablissement_id AND k.id = b.calcul_id \
                 WHERE b.etablissement_id = $1 AND b.salarie_id = $2 AND k.etat = 'valide' \
                 ORDER BY k.annee DESC, k.mois DESC LIMIT 1",
            )
            .bind(etab)
            .bind(c.salarie)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            let ctx = paie::ContexteControle {
                net_precedent_centimes: precedent,
                ..Default::default()
            };
            let anomalies = paie::controler(&e, &b, &r, &ctx);
            calcules.push(Calcule {
                charge: c,
                entrees: e,
                cumuls,
                bulletin: b,
                anomalies,
            });
        }

        let calcul_id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_paie_calcul (id, etablissement_id, employeur_id, annee, mois, lance_par, lance_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(calcul_id)
        .bind(etab)
        .bind(s.employeur_id)
        .bind(s.annee)
        .bind(s.mois as i32)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(|e| {
            if unicite(&e) {
                conflit("un calcul de ce mois existe déjà : l'annuler d'abord (s'il n'est pas validé)")
            } else {
                db(e)
            }
        })?;
        let mut bulletins = Vec::new();
        for c in &calcules {
            let id = Uuid::new_v4();
            let num = numero(s.annee, s.mois, &c.charge.matricule);
            enregistrer(
                &mut tx,
                etab,
                calcul_id,
                id,
                &num,
                c.charge.contrat,
                c.charge.salarie,
                &c.entrees,
                &c.cumuls,
                &c.bulletin,
                &c.anomalies,
                maintenant,
            )
            .await?;
            bulletins.push(bulletin_dto(
                Some(id),
                c.charge.salarie,
                &num,
                &c.bulletin,
                &c.anomalies,
            ));
        }
        let sans_bulletin =
            sous_contrat_sans_bulletin(&mut tx, etab, s.employeur_id, calcul_id, debut, fin)
                .await?;
        tx.commit().await.map_err(db)?;
        Ok(CalculPaieDto {
            sans_bulletin,
            id: calcul_id,
            employeur_id: s.employeur_id,
            annee: s.annee,
            mois: s.mois,
            etat: "calcule".into(),
            bulletins,
        })
    }

    /// RHP-288 : valide un calcul (`paie.valider`), par une autre personne que celle qui l'a lancé. Chaque bulletin est rejoué ; les
    /// cumuls de l'année sont mis à jour.
    pub async fn paie_valider_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        calcul_id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<CalculPaieDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieValider)
            .await?;
        // Lu avant la transaction : le droit se vérifie sur une autre connexion.
        let voit_impot = self.paie_voit_impot(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let k: Option<(Uuid, i32, i32, String, Uuid)> = sqlx::query_as(
            "SELECT employeur_id, annee, mois, etat, lance_par FROM ent_paie_calcul WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(calcul_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (employeur, annee, mois, etat, lance_par) = k.ok_or_else(introuvable)?;
        if etat != "calcule" {
            return Err(conflit("seul un calcul à l'état calculé se valide"));
        }
        if crate::individu::meme_individu(&mut tx, etab, lance_par, actor).await? {
            return Err(refus(
                "la paie est validée par une autre personne que celle qui a lancé le calcul",
            ));
        }
        // R-RH62 : personne ne valide un calcul qui contient sa propre paie.
        let la_sienne: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_paie_bulletin b \
               JOIN ent_rh_salarie s ON s.etablissement_id = b.etablissement_id AND s.id = b.salarie_id \
               JOIN ent_agent a ON a.etablissement_id = s.etablissement_id AND a.id = s.agent_id \
              WHERE b.etablissement_id = $1 AND b.calcul_id = $2 \
                AND a.personne_id = ANY (public.ent_individu_personnes_du_compte($1, $3)))",
        )
        .bind(etab)
        .bind(calcul_id)
        .bind(actor)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if la_sienne {
            return Err(refus(
                "ce calcul contient votre propre paie : une autre personne habilitée, par exemple le président, la valide",
            ));
        }
        let anterieur: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_paie_calcul WHERE etablissement_id = $1 AND employeur_id = $2 AND annee = $3 AND mois < $4 \
             AND etat = 'calcule'",
        )
        .bind(etab)
        .bind(employeur)
        .bind(annee)
        .bind(mois)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if anterieur > 0 {
            return Err(conflit(
                "un mois précédent est calculé mais pas validé : le valider d'abord (cumuls)",
            ));
        }
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_paie_bulletin WHERE etablissement_id = $1 AND calcul_id = $2 ORDER BY numero",
        )
        .bind(etab)
        .bind(calcul_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut a_ecrire: Vec<(Uuid, paie::Cumuls)> = Vec::new();
        for id in &ids {
            let rb = relire(&mut tx, etab, *id).await?;
            if rb.bloquantes > 0 {
                return Err(conflit(
                    "un bulletin porte une anomalie bloquante : la lever avant de valider",
                ));
            }
            let courant = cumuls_de(&mut tx, etab, rb.salarie, annee).await?;
            if courant != rb.cumuls_avant {
                return Err(conflit(
                    "les cumuls du salarié ont changé depuis le calcul : annuler et recalculer",
                ));
            }
            paie::rejouer(&rb.entrees, &rb.referentiel, &rb.cumuls_avant, &rb.bulletin)
                .map_err(|_| conflit("rejeu différent du bulletin conservé"))?;
            a_ecrire.push((rb.salarie, rb.bulletin.cumuls.clone()));
        }
        for (salarie, c) in a_ecrire {
            for (code, montant) in &c.valeurs {
                sqlx::query(
                    "INSERT INTO ent_paie_cumul (etablissement_id, salarie_id, annee, code, montant_centimes, maj_le) \
                     VALUES ($1, $2, $3, $4, $5, $6) \
                     ON CONFLICT (etablissement_id, salarie_id, annee, code) \
                     DO UPDATE SET montant_centimes = EXCLUDED.montant_centimes, maj_le = EXCLUDED.maj_le",
                )
                .bind(etab)
                .bind(salarie)
                .bind(annee)
                .bind(code)
                .bind(montant)
                .bind(maintenant)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
        }
        sqlx::query(
            "UPDATE ent_paie_calcul SET etat = 'valide', valide_par = $3, valide_le = $4 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(calcul_id)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // Le bulletin complet (R3243-1) se fige à la validation, dans la même transaction.
        for id in &ids {
            crate::paie_bulletin_fige::figer(&mut tx, etab, *id, maintenant).await?;
            // Chacun apprend que son bulletin est là (sans aucun montant).
            let salarie: Uuid = sqlx::query_scalar(
                "SELECT salarie_id FROM ent_paie_bulletin WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            let avis = crate::paie_rh_avis::Avis {
                kind: "rh_bulletin",
                titre: "Votre bulletin de paie est disponible",
                corps: "Il se consulte dans « Mes bulletins de paie ».",
            };
            crate::paie_rh_avis::avertir_salarie(&mut tx, etab, salarie, avis, *id, maintenant)
                .await?;
        }
        let dto = lire_calcul(&mut tx, etab, calcul_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(if voit_impot { dto } else { expurger_impot(dto) })
    }

    /// Annule un calcul **non validé** (`paie.calculer`), motif obligatoire ; un calcul validé se régularise le mois suivant (R-RH60).
    pub async fn paie_annuler_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        calcul_id: Uuid,
        motif: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieCalculer)
            .await?;
        let m = motif.trim();
        if !(5..=300).contains(&m.chars().count()) || m.chars().any(char::is_control) {
            return Err(refus("motif d'annulation : 5 à 300 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let etat: Option<String> = sqlx::query_scalar(
            "SELECT etat FROM ent_paie_calcul WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(calcul_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        match etat.as_deref() {
            None => return Err(introuvable()),
            Some("calcule") => {}
            Some(_) => return Err(conflit("seul un calcul non validé s'annule ; une paie validée se régularise le mois suivant")),
        }
        sqlx::query(
            "UPDATE ent_paie_calcul SET etat = 'annule', annule_par = $3, annule_le = $4, annule_motif = $5 \
             WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(calcul_id)
        .bind(actor)
        .bind(maintenant)
        .bind(m)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Les lectures qui rendent le net ou l'impôt de tous les salariés sont réservées à qui établit la paie (`paie.calculer` ou
    /// `paie.valider`) : `paie.bulletins.lire` seul (direction) passe par la consultation motivée, sans rien sur l'impôt (R-RH58).
    pub(crate) async fn paie_exiger_montants(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if self
            .fin_exiger(etab, actor, role, Action::PaieCalculer)
            .await
            .is_ok()
        {
            return Ok(());
        }
        self.fin_exiger(etab, actor, role, Action::PaieValider)
            .await
    }

    /// R-RH58 : le taux et les montants d'impôt ne sont visibles que du salarié et de qui établit la paie (`paie.calculer`), jamais
    /// de la direction, même avec `paie.valider`.
    pub(crate) async fn paie_voit_impot(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<bool, EntDbError> {
        match self
            .fin_exiger(etab, actor, role, Action::PaieCalculer)
            .await
        {
            Ok(()) => Ok(true),
            Err(EntDbError::Forbidden) => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// Lit un calcul et ses bulletins (`paie.calculer` ou `paie.valider` ; sans `paie.calculer`, rien sur l'impôt). La lecture est
    /// journalisée (tous les bulletins de l'employeur sortent).
    pub async fn paie_calcul_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        calcul_id: Uuid,
    ) -> Result<CalculPaieDto, EntDbError> {
        self.paie_exiger_montants(etab, actor, role).await?;
        let voit_impot = self.paie_voit_impot(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d = lire_calcul(&mut tx, etab, calcul_id).await?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "calcul_lu",
            None,
            Some(calcul_id),
            Some(&format!("{}_bulletins", d.bulletins.len())),
            Utc::now(),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(if voit_impot { d } else { expurger_impot(d) })
    }

    /// R-RH51 : rejoue un bulletin enregistré avec ses entrées, ses versions de référentiel et ses cumuls d'alors ; `Ok(())` si l'empreinte
    /// est identique (`paie.bulletins.lire`).
    pub async fn paie_rejouer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        bulletin_id: Uuid,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieBulletinsLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rb = relire(&mut tx, etab, bulletin_id).await?;
        tx.commit().await.map_err(db)?;
        paie::rejouer(&rb.entrees, &rb.referentiel, &rb.cumuls_avant, &rb.bulletin)
            .map_err(|_| conflit("rejeu différent du bulletin conservé"))
    }
}

fn numero(annee: i32, mois: u32, matricule: &str) -> String {
    format!("{annee}{mois:02}-{matricule}")
}

#[allow(clippy::too_many_arguments)]
async fn enregistrer(
    conn: &mut PgConnection,
    etab: Uuid,
    calcul: Uuid,
    id: Uuid,
    numero: &str,
    contrat: Uuid,
    salarie: Uuid,
    e: &paie::Entrees,
    cumuls_avant: &paie::Cumuls,
    b: &paie::Bulletin,
    anomalies: &[paie::Anomalie],
    le: DateTime<Utc>,
) -> Result<(), EntDbError> {
    let bloquantes = anomalies
        .iter()
        .filter(|a| a.gravite == paie::Gravite::Bloquante)
        .count() as i32;
    sqlx::query(
        "INSERT INTO ent_paie_bulletin (id, etablissement_id, calcul_id, salarie_id, contrat_id, numero, population, cdd, \
         contrat_heures_centiemes, salaire_base_centimes, prorata_presence_pm, prorata_plafond_pm, anciennete_annees, classification, \
         maintien_centimes, avantages_nature_centimes, indemnites_non_soumises_centimes, acomptes_centimes, saisies_centimes, \
         couvert_prevoyance, couvert_mutuelle, taux_pas_pm, brut_centimes, non_soumis_centimes, assiette_plafonnee_centimes, \
         total_cotisations_sal_centimes, total_cotisations_pat_centimes, csg_crds_assiette_centimes, net_social_centimes, \
         net_imposable_centimes, pas_base_centimes, pas_taux_pm, pas_centimes, net_avant_pas_centimes, net_a_payer_centimes, \
         cout_employeur_centimes, heures_remunerees_centiemes, anomalies_bloquantes, anomalies_avertissements, empreinte, cree_le) \
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20,$21,$22,$23,$24,$25,$26,$27,$28,$29,$30,\
         $31,$32,$33,$34,$35,$36,$37,$38,$39,$40,$41)",
    )
    .bind(id)
    .bind(etab)
    .bind(calcul)
    .bind(salarie)
    .bind(contrat)
    .bind(numero)
    .bind(e.population.code())
    .bind(e.cdd)
    .bind(e.contrat_heures_centiemes)
    .bind(e.salaire_base_centimes)
    .bind(e.prorata_presence_pm)
    .bind(e.prorata_plafond_pm)
    .bind(e.anciennete_annees as i32)
    .bind(e.classification.as_deref())
    .bind(e.maintien_centimes)
    .bind(e.avantages_nature_centimes)
    .bind(e.indemnites_non_soumises_centimes)
    .bind(e.acomptes_centimes)
    .bind(e.saisies_centimes)
    .bind(e.couvert_prevoyance)
    .bind(e.couvert_mutuelle)
    .bind(e.taux_pas_pm)
    .bind(b.brut_centimes)
    .bind(b.non_soumis_centimes)
    .bind(b.assiette_plafonnee_centimes)
    .bind(b.total_cotisations_sal_centimes)
    .bind(b.total_cotisations_pat_centimes)
    .bind(b.csg_crds_assiette_centimes)
    .bind(b.net_social_centimes)
    .bind(b.net_imposable_centimes)
    .bind(b.pas_base_centimes)
    .bind(b.pas_taux_pm)
    .bind(b.pas_centimes)
    .bind(b.net_avant_pas_centimes)
    .bind(b.net_a_payer_centimes)
    .bind(b.cout_employeur_centimes)
    .bind(b.heures_remunerees_centiemes)
    .bind(bloquantes)
    .bind(anomalies.len() as i32 - bloquantes)
    .bind(&b.empreinte)
    .bind(le)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    for l in &b.lignes {
        sqlx::query(
            "INSERT INTO ent_paie_bulletin_ligne (id, etablissement_id, bulletin_id, ordre, rubrique, nature, base_centimes, taux_sal_pm, \
             taux_pat_pm, montant_sal_centimes, montant_pat_centimes, cree_le) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(i64::from(l.ordre))
        .bind(&l.rubrique)
        .bind(nature_ligne(l.nature))
        .bind(l.base_centimes)
        .bind(l.taux_sal_pm)
        .bind(l.taux_pat_pm)
        .bind(l.montant_sal_centimes)
        .bind(l.montant_pat_centimes)
        .bind(le)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    // Entrées en lignes typées.
    let mut variables: Vec<(&str, String, i64, Option<i64>)> = Vec::new();
    for a in &e.absences {
        variables.push((
            "absence",
            nature_absence_code(a.nature).to_string(),
            a.heures_centiemes,
            None,
        ));
    }
    for h in &e.heures_supplementaires {
        variables.push((
            "heures_sup",
            String::new(),
            h.heures_centiemes,
            Some(h.majoration_pm),
        ));
    }
    for h in &e.heures_complementaires {
        variables.push((
            "heures_compl",
            String::new(),
            h.heures_centiemes,
            Some(h.majoration_pm),
        ));
    }
    for p in &e.primes {
        variables.push((
            "prime",
            p.code.clone(),
            p.montant_centimes,
            Some(i64::from(p.soumise)),
        ));
    }
    for (code, v) in &cumuls_avant.valeurs {
        variables.push(("cumul_avant", code.clone(), *v, None));
    }
    for (code, v) in &b.cumuls.valeurs {
        variables.push(("cumul_apres", code.clone(), *v, None));
    }
    let mut rangs: BTreeMap<&str, i32> = BTreeMap::new();
    for (genre, code, valeur, valeur2) in variables {
        let rang = rangs.entry(genre).or_insert(0);
        sqlx::query(
            "INSERT INTO ent_paie_bulletin_variable (id, etablissement_id, bulletin_id, genre, rang, code, valeur, valeur2, cree_le) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(genre)
        .bind(*rang)
        .bind(&code)
        .bind(valeur)
        .bind(valeur2)
        .bind(le)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        *rang += 1;
    }
    for r in &b.references {
        sqlx::query(
            "INSERT INTO ent_paie_bulletin_reference (id, etablissement_id, bulletin_id, code, cle, valeur, version_id, cree_le) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(&r.code)
        .bind(&r.cle)
        .bind(r.valeur)
        .bind(&r.version)
        .bind(le)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    Ok(())
}

/// Un bulletin relu avec tout ce qu'il faut pour le rejouer.
struct Relu {
    salarie: Uuid,
    entrees: paie::Entrees,
    referentiel: paie::Referentiel,
    cumuls_avant: paie::Cumuls,
    bulletin: paie::Bulletin,
    bloquantes: i32,
}

async fn relire(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<Relu, EntDbError> {
    let row = sqlx::query(
        "SELECT b.*, k.annee, k.mois FROM ent_paie_bulletin b JOIN ent_paie_calcul k \
           ON k.etablissement_id = b.etablissement_id AND k.id = b.calcul_id \
         WHERE b.etablissement_id = $1 AND b.id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    let g = |c: &str| -> Result<i64, EntDbError> { row.try_get::<i64, _>(c).map_err(db) };
    let gi = |c: &str| -> Result<i32, EntDbError> { row.try_get::<i32, _>(c).map_err(db) };
    let annee = gi("annee")?;
    let mois = gi("mois")? as u32;
    let salarie: Uuid = row.try_get("salarie_id").map_err(db)?;
    let population: String = row.try_get("population").map_err(db)?;
    let population = population_de(&population).ok_or_else(|| refus("profil inconnu"))?;
    let mut e = paie::Entrees::simple(
        &salarie.to_string(),
        paie::Periode { annee, mois },
        population,
        g("salaire_base_centimes")?,
    );
    e.cdd = row.try_get("cdd").map_err(db)?;
    e.contrat_heures_centiemes = g("contrat_heures_centiemes")?;
    e.prorata_presence_pm = g("prorata_presence_pm")?;
    e.prorata_plafond_pm = g("prorata_plafond_pm")?;
    e.anciennete_annees = gi("anciennete_annees")? as u32;
    e.classification = row.try_get("classification").map_err(db)?;
    e.maintien_centimes = g("maintien_centimes")?;
    e.avantages_nature_centimes = g("avantages_nature_centimes")?;
    e.indemnites_non_soumises_centimes = g("indemnites_non_soumises_centimes")?;
    e.acomptes_centimes = g("acomptes_centimes")?;
    e.saisies_centimes = g("saisies_centimes")?;
    e.couvert_prevoyance = row.try_get("couvert_prevoyance").map_err(db)?;
    e.couvert_mutuelle = row.try_get("couvert_mutuelle").map_err(db)?;
    e.taux_pas_pm = row.try_get("taux_pas_pm").map_err(db)?;
    let bloquantes = gi("anomalies_bloquantes")?;
    let empreinte: String = row.try_get("empreinte").map_err(db)?;

    let vars: Vec<(String, String, i64, Option<i64>)> = sqlx::query_as(
        "SELECT genre, code, valeur, valeur2 FROM ent_paie_bulletin_variable WHERE etablissement_id = $1 AND bulletin_id = $2 \
         ORDER BY genre, rang",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let contrat_du: NaiveDate =
        sqlx::query_scalar("SELECT du FROM ent_rh_contrat WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(row.try_get::<Uuid, _>("contrat_id").map_err(db)?)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
    e.apprentissage_avant_mars_2025 = apprentissage_ancien(population, contrat_du);
    let mut cumuls = paie::Cumuls::vides(annee);
    let mut apres = paie::Cumuls::vides(annee);
    for (genre, code, valeur, valeur2) in vars {
        match genre.as_str() {
            "absence" => e.absences.push(paie::Absence {
                nature: nature_absence_depuis_code(&code)
                    .ok_or_else(|| refus("nature d'absence conservée inconnue"))?,
                heures_centiemes: valeur,
            }),
            "heures_sup" => e.heures_supplementaires.push(paie::HeuresMajorees {
                heures_centiemes: valeur,
                majoration_pm: valeur2.unwrap_or(0),
            }),
            "heures_compl" => e.heures_complementaires.push(paie::HeuresMajorees {
                heures_centiemes: valeur,
                majoration_pm: valeur2.unwrap_or(0),
            }),
            "prime" => e.primes.push(paie::Prime {
                code,
                montant_centimes: valeur,
                soumise: valeur2 == Some(1),
            }),
            "cumul_apres" => {
                apres.valeurs.insert(code, valeur);
            }
            _ => {
                cumuls.valeurs.insert(code, valeur);
            }
        }
    }
    let refs: Vec<(String, String, i64, String)> = sqlx::query_as(
        "SELECT code, cle, valeur, version_id FROM ent_paie_bulletin_reference WHERE etablissement_id = $1 AND bulletin_id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut r = paie::Referentiel::new();
    let mut references = Vec::new();
    for (code, cle, valeur, version) in refs {
        r.inserer(&code, &cle, valeur, &version);
        references.push(paie::ReferenceUtilisee {
            code,
            cle,
            valeur,
            version,
        });
    }
    let b = if apres.valeurs.is_empty() {
        // Bulletin antérieur à la conservation des cumuls d'arrivée : rejeu, empreinte vérifiée.
        let b = paie::calculer(&e, &r, &cumuls).map_err(erreur_calcul)?;
        if b.empreinte != empreinte {
            return Err(conflit(
                "le bulletin conservé ne se rejoue plus à l'identique (empreinte différente)",
            ));
        }
        b
    } else {
        // Le bulletin conservé se lit depuis ses lignes enregistrées, sans recalcul.
        type L = (i64, String, String, i64, Option<i64>, Option<i64>, i64, i64);
        let l: Vec<L> = sqlx::query_as(
            "SELECT ordre, rubrique, nature, base_centimes, taux_sal_pm, taux_pat_pm, montant_sal_centimes, montant_pat_centimes \
             FROM ent_paie_bulletin_ligne WHERE etablissement_id = $1 AND bulletin_id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let mut lignes = Vec::with_capacity(l.len());
        for (ordre, rubrique, nature, base, ts, tp, ms, mp) in l {
            lignes.push(paie::Ligne {
                ordre: u32::try_from(ordre).map_err(|_| refus("ligne conservée illisible"))?,
                rubrique,
                nature: match nature.as_str() {
                    "gain" => paie::Nature::Gain,
                    "cotisation" => paie::Nature::Cotisation,
                    "reduction" => paie::Nature::Reduction,
                    "non_soumis" => paie::Nature::NonSoumis,
                    "retenue" => paie::Nature::Retenue,
                    _ => return Err(refus("ligne conservée illisible")),
                },
                base_centimes: base,
                taux_sal_pm: ts,
                taux_pat_pm: tp,
                montant_sal_centimes: ms,
                montant_pat_centimes: mp,
            });
        }
        paie::reconstituer(paie::Bulletin {
            salarie: e.salarie.clone(),
            periode: e.periode,
            population: e.population,
            lignes,
            brut_centimes: g("brut_centimes")?,
            non_soumis_centimes: g("non_soumis_centimes")?,
            assiette_plafonnee_centimes: g("assiette_plafonnee_centimes")?,
            total_cotisations_sal_centimes: g("total_cotisations_sal_centimes")?,
            total_cotisations_pat_centimes: g("total_cotisations_pat_centimes")?,
            csg_crds_assiette_centimes: g("csg_crds_assiette_centimes")?,
            net_social_centimes: g("net_social_centimes")?,
            net_imposable_centimes: g("net_imposable_centimes")?,
            pas_base_centimes: g("pas_base_centimes")?,
            pas_taux_pm: g("pas_taux_pm")?,
            pas_centimes: g("pas_centimes")?,
            net_avant_pas_centimes: g("net_avant_pas_centimes")?,
            net_a_payer_centimes: g("net_a_payer_centimes")?,
            cout_employeur_centimes: g("cout_employeur_centimes")?,
            heures_remunerees_centiemes: g("heures_remunerees_centiemes")?,
            references,
            cumuls: apres,
            empreinte,
        })
        .map_err(|_| conflit("le bulletin conservé ne correspond plus à son empreinte"))?
    };
    Ok(Relu {
        salarie,
        entrees: e,
        referentiel: r,
        cumuls_avant: cumuls,
        bulletin: b,
        bloquantes,
    })
}

async fn lire_calcul(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<CalculPaieDto, EntDbError> {
    let k: Option<(Uuid, i32, i32, String)> = sqlx::query_as(
        "SELECT employeur_id, annee, mois, etat FROM ent_paie_calcul WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let (employeur_id, annee, mois, etat) = k.ok_or_else(introuvable)?;
    let ids: Vec<(Uuid, String, Option<String>)> = sqlx::query_as(concat!(
        "SELECT b.id, b.numero, ",
        crate::paie_rh1::sql_nom_salarie!(),
        " FROM ent_paie_bulletin b \
          JOIN ent_rh_salarie s ON s.etablissement_id = b.etablissement_id AND s.id = b.salarie_id \
         WHERE b.etablissement_id = $1 AND b.calcul_id = $2 ORDER BY b.numero"
    ))
    .bind(etab)
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut bulletins = Vec::new();
    for (bid, num, nom) in ids {
        let rb = relire(conn, etab, bid).await?;
        let (r, ctx) = (
            &rb.referentiel,
            paie::ContexteControle {
                rejeu: true,
                ..Default::default()
            },
        );
        let anomalies = paie::controler(&rb.entrees, &rb.bulletin, r, &ctx);
        bulletins.push(BulletinPaieDto {
            salarie_nom: nom,
            ..bulletin_dto(Some(bid), rb.salarie, &num, &rb.bulletin, &anomalies)
        });
    }
    let (debut, fin) = bornes_mois(annee, mois as u32)?;
    let sans_bulletin =
        sous_contrat_sans_bulletin(conn, etab, employeur_id, id, debut, fin).await?;
    Ok(CalculPaieDto {
        sans_bulletin,
        id,
        employeur_id,
        annee,
        mois: mois as u32,
        etat,
        bulletins,
    })
}

#[cfg(test)]
mod tests_salaire_pondere {
    use super::salaire_pondere;
    use chrono::NaiveDate;

    #[test]
    fn changement_en_cours_de_mois() {
        let d = |j| NaiveDate::from_ymd_opt(2026, 9, j).unwrap();
        // 3 000 € jusqu'au 15, puis 1 500 € : 2 250 € sur les 30 jours.
        let l = [(d(1), Some(d(15)), 300_000), (d(16), None, 150_000)];
        assert_eq!(salaire_pondere(&l, d(1), d(30)), Some(225_000));
        assert_eq!(salaire_pondere(&l[..1], d(1), d(30)), None);
    }
}

#[cfg(test)]
mod tests_plafond_absences {
    use super::*;

    fn entrees() -> paie::Entrees {
        paie::Entrees::simple(
            "s",
            paie::Periode {
                annee: 2026,
                mois: 4,
            },
            paie::Population::NonCadre,
            200_000,
        )
    }

    #[test]
    fn jours_non_payes_reduisent_le_plafond_en_jours_calendaires() {
        let mut e = entrees();
        plafond_apres_absences(&mut e, 0);
        assert_eq!(e.prorata_plafond_pm, UN);
        plafond_apres_absences(&mut e, 15);
        assert_eq!(e.prorata_plafond_pm, 500_000);
        // Entrée le 16 (15 jours d'emploi sur 30), dont 3 non payés.
        let mut e = entrees();
        e.prorata_plafond_pm = 500_000;
        plafond_apres_absences(&mut e, 3);
        assert_eq!(e.prorata_plafond_pm, 400_000);
    }
}
