//! Socle 47 (pilotage), lot PI4 (première tranche) : **ports de premier rang** des socles 2 (élève) et 5 (structure), calcul de nuit et
//! sur événement, et **comparaison N-1 à date équivalente** (R-PI11). Chaque port ne renvoie que des **comptages** (jamais un identifiant de
//! personne : le type [`CelluleCalculee`] n'en porte pas) ; l'écriture, le seuil k, le masquage secondaire et l'état de diffusion sont ceux
//! de la porte du lot PI3 (`pilotage_ecrire_calcul`). La lecture reste la seule `pilotage_valeur` (R-PI4).
//!
//! Indicateurs calculés ici : `effectifs.au_jour`, `effectifs.moyen`, `effectifs.majeurs`, `effectifs.nouveaux`, `effectifs.redoublants`,
//! `effectifs.entrees`, `effectifs.sorties`, `structure.divisions`. Axe : le niveau (modalité créée à la demande, clé source = identifiant du niveau), plus la cellule de l'établissement
//! entier. La période d'un jour ne porte que la cellule de l'établissement entier (règle 6 du §8.1).
//!
//! Les ports des socles 3, 12, 21 et 24 sont la seconde tranche du lot.

use crate::internat_nuit::{conflit, db, refus};
use crate::pilotage_pi3::{CelluleCalculee, ValeurDiffusee};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{Datelike, Duration, NaiveDate};
use domain_eleve::pilotage::Finesse;
use domain_eleve::DomainError;
use ent_auth::Action;
use std::sync::atomic::{AtomicU64, Ordering};
use uuid::Uuid;

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

/// Indicateurs que ce lot sait calculer, avec les natures de période calculées chaque nuit.
pub const INDICATEURS_PI4: &[(&str, &[&str])] = &[
    ("effectifs.au_jour", &["jour", "mois"]),
    ("effectifs.moyen", &["mois"]),
    ("effectifs.majeurs", &["mois"]),
    ("effectifs.nouveaux", &["annee"]),
    ("effectifs.redoublants", &["annee"]),
    ("effectifs.entrees", &["mois", "annee"]),
    ("effectifs.sorties", &["mois", "annee"]),
    ("structure.divisions", &["annee"]),
    // Mois arrêté (socle 12) : le mois civil précédent, une fois arrêté.
    ("assiduite.taux_absenteisme_depp", &["mois_prec"]),
    ("assiduite.eleves_seuil_r131_7", &["mois_prec"]),
    // Ports de la suite (`pilotage_pi7.rs`).
    ("inscriptions.entonnoir", &["mois", "annee"]),
    ("inscriptions.desistements", &["mois", "annee"]),
    ("inscriptions.reinscription_taux", &["mois", "annee"]),
    ("resultats.mentions_conseil", &["mois", "annee"]),
    ("resultats.non_notes", &["mois", "annee"]),
    ("finances.facture", &["mois", "annee"]),
    ("finances.encaisse", &["mois", "annee"]),
    ("finances.recouvrement", &["mois", "annee"]),
    ("finances.impayes_anciennete", &["mois", "annee"]),
    ("finances.charges", &["mois", "annee"]),
    ("discipline.punitions", &["mois", "annee"]),
    ("discipline.sanctions", &["mois", "annee"]),
    ("discipline.incidents", &["mois", "annee"]),
    ("services.sorties_nombre", &["mois", "annee"]),
    ("services.sorties_participation", &["mois", "annee"]),
    ("services.internat_occupation", &["mois", "annee"]),
    ("communication.lecture_informations", &["mois", "annee"]),
    ("personnels.effectifs", &["mois", "annee"]),
    ("democratie.participation", &["annee"]),
    ("automatismes.effets", &["mois", "annee"]),
    ("automatismes.non_pertinentes", &["mois", "annee"]),
    ("services.repas_passages", &["mois", "annee"]),
    ("services.repas_gaspillage", &["mois", "annee"]),
    ("resultats.reussite_examens", &["annee"]),
];

/// L'indicateur est-il calculé par un port de ce lot ?
pub fn port_pi4_connu(code: &str) -> bool {
    INDICATEURS_PI4.iter().any(|(c, _)| *c == code)
}

/// Cet indicateur se calcule-t-il sur une période de cette nature ? (« mois_prec » est un mois civil.) Un effectif moyen
/// n'a pas de sens sur un jour : un tel couple ne doit ni entrer dans la file « à recalculer » ni y rester.
pub fn nature_calculable(code: &str, nature: &str) -> bool {
    INDICATEURS_PI4.iter().any(|(c, natures)| {
        *c == code && natures.iter().any(|n| n.strip_suffix("_prec").unwrap_or(n) == nature)
    })
}

/// Période de comparaison à date équivalente (R-PI11) : même nature, un an plus tôt. Le jour garde le même quantième (le 29 février
/// devient le 28), la semaine est décalée de 52 semaines (même jour de semaine, donc même semaine de cours), le mois et l'année reculent
/// d'un an. `None` si la nature n'a pas de période équivalente.
pub fn periode_n1(
    nature: &str,
    debut: NaiveDate,
    fin: NaiveDate,
) -> Option<(NaiveDate, NaiveDate)> {
    let recule = |d: NaiveDate| {
        NaiveDate::from_ymd_opt(d.year() - 1, d.month(), d.day())
            .or_else(|| NaiveDate::from_ymd_opt(d.year() - 1, d.month(), 28))
    };
    match nature {
        "jour" => recule(debut).map(|d| (d, d)),
        "semaine" => Some((debut - Duration::days(364), fin - Duration::days(364))),
        "mois" | "annee" | "trimestre" | "periode_evaluation" => {
            let d = recule(debut)?;
            // La fin d'un mois recule au dernier jour du même mois (28 ou 29 février compris).
            let f = if nature == "mois" {
                dernier_jour_du_mois(d)
            } else {
                recule(fin)?
            };
            Some((d, f))
        }
        _ => None,
    }
}

pub(crate) fn dernier_jour_du_mois(d: NaiveDate) -> NaiveDate {
    let (y, m) = if d.month() == 12 {
        (d.year() + 1, 1)
    } else {
        (d.year(), d.month() + 1)
    };
    NaiveDate::from_ymd_opt(y, m, 1).expect("mois valide") - Duration::days(1)
}

/// Nombre de jours du lundi au vendredi dans [debut, fin].
fn jours_ouvres(debut: NaiveDate, fin: NaiveDate) -> i64 {
    let mut n = 0;
    let mut j = debut;
    while j <= fin {
        if j.weekday().num_days_from_monday() < 5 {
            n += 1;
        }
        j += Duration::days(1);
    }
    n
}

fn arrondi_dixieme(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

/// Résultat brut d'un port : un niveau (ou l'établissement entier), une valeur, un effectif de base.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Brute {
    pub(crate) niveau: Option<NiveauSource>,
    pub(crate) numerateur: f64,
    pub(crate) effectif_base: i64,
    /// Dénominateur d'un taux (`None` pour un effectif ou une moyenne).
    pub(crate) denominateur: Option<f64>,
    /// Effectif complémentaire (population moins comptés) quand le complément est un risque de divulgation.
    pub(crate) complement: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct NiveauSource {
    pub(crate) id: Uuid,
    pub(crate) libelle: String,
    pub(crate) ordre: i16,
}

pub(crate) struct PeriodeCalcul {
    pub(crate) annee: Uuid,
    pub(crate) nature: String,
    pub(crate) debut: NaiveDate,
    /// Fin **comptée** : jamais au-delà d'aujourd'hui (une période en cours n'affiche pas une projection comme un fait).
    pub(crate) fin: NaiveDate,
    /// Fin de la période telle qu'ouverte.
    pub(crate) fin_periode: NaiveDate,
    pub(crate) jour: NaiveDate,
}

/// Inscription valide à la date `$jour` (colonnes de `i`) : confirmée, en cours ou terminée, bornes de dates respectées.
const INSCRIPTION_A_LA_DATE: &str = "i.etat IN ('confirmee','en_cours','terminee') \
     AND (i.date_debut IS NULL OR i.date_debut <= {JOUR}) AND (i.date_fin IS NULL OR i.date_fin >= {JOUR})";

pub(crate) fn inscription_a(jour: &str) -> String {
    INSCRIPTION_A_LA_DATE.replace("{JOUR}", jour)
}

static CALCULS_OK: AtomicU64 = AtomicU64::new(0);
static CALCULS_ECHEC: AtomicU64 = AtomicU64::new(0);
static CALCULS_MICROS: AtomicU64 = AtomicU64::new(0);

/// Cumuls depuis le démarrage : calculs réussis, calculs en échec, durée totale en microsecondes. Aucun identifiant.
pub fn mesures_calcul_pilotage() -> (u64, u64, u64) {
    (CALCULS_OK.load(Ordering::Relaxed), CALCULS_ECHEC.load(Ordering::Relaxed), CALCULS_MICROS.load(Ordering::Relaxed))
}

impl PgEnt {
    async fn pilotage_periode_lire(
        &self,
        etab: Uuid,
        periode: Uuid,
    ) -> Result<PeriodeCalcul, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(Uuid, String, NaiveDate, NaiveDate)> =
            sqlx::query_as("SELECT annee_id, nature, debut, fin FROM pil_periode WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(periode)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        let (annee, nature, debut, fin_periode) = l.ok_or_else(introuvable)?;
        let jour = self.aujourdhui_etablissement_conn(&mut tx, etab).await?;
        Ok(PeriodeCalcul {
            annee,
            nature,
            debut,
            fin: fin_periode.min(jour),
            fin_periode,
            jour,
        })
    }

    /// Calcule les cellules brutes d'un indicateur pour une période. Lecture seule, dans le service du socle propriétaire (ici l'élève et la
    /// structure) ; aucune sortie ne porte un identifiant de personne.
    async fn pilotage_port_effectifs(
        &self,
        etab: Uuid,
        code: &str,
        p: &PeriodeCalcul,
    ) -> Result<Vec<Brute>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour_seul = p.nature == "jour";
        let mut sortie: Vec<Brute> = Vec::new();
        let scolarise = |d: &str| {
            format!("s.date_entree <= {d} AND (s.date_sortie IS NULL OR s.date_sortie > {d})")
        };
        match code {
            "effectifs.au_jour" => {
                let s = scolarise("$3");
                let (total,): (i64,) = sqlx::query_as(&format!(
                    "SELECT count(DISTINCT s.eleve_id) FROM ent_eleve_scolarisation s \
                       JOIN ent_eleve e ON e.etablissement_id = s.etablissement_id AND e.id = s.eleve_id AND e.fusionne_dans IS NULL \
                      WHERE s.etablissement_id = $1 AND {}",
                    scolarise("$2")
                ))
                .bind(etab)
                .bind(p.fin)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                sortie.push(Brute {
                    niveau: None,
                    numerateur: total as f64,
                    effectif_base: total,
                    denominateur: None,
                    complement: None,
                });
                if !jour_seul {
                    let l: Vec<(Uuid, String, i16, i64)> = sqlx::query_as(&format!(
                        "SELECT n.id, n.libelle, n.ordre, count(DISTINCT s.eleve_id) \
                           FROM ent_eleve_scolarisation s \
                           JOIN ent_eleve e ON e.etablissement_id = s.etablissement_id AND e.id = s.eleve_id AND e.fusionne_dans IS NULL \
                           JOIN ent_eleve_inscription i ON i.etablissement_id = s.etablissement_id AND i.eleve_id = s.eleve_id AND i.annee_id = $2 AND {} \
                           JOIN ent_niveau n ON n.etablissement_id = i.etablissement_id AND n.id = i.niveau_id \
                          WHERE s.etablissement_id = $1 AND {s} GROUP BY n.id, n.libelle, n.ordre",
                        inscription_a("$3")
                    ))
                    .bind(etab)
                    .bind(p.annee)
                    .bind(p.fin)
                    .fetch_all(&mut *tx)
                    .await
                    .map_err(db)?;
                    for (id, libelle, ordre, n) in l {
                        sortie.push(Brute {
                            niveau: Some(NiveauSource { id, libelle, ordre }),
                            numerateur: n as f64,
                            effectif_base: n,
                            denominateur: None,
                            complement: None,
                        });
                    }
                }
            }
            "effectifs.moyen" => {
                // Jours ouvrés (du lundi au vendredi) de la période ; effectif moyen = élèves-jours / jours.
                let jours = jours_ouvres(p.debut, p.fin);
                if jours > 0 {
                    let cte = |d: &str, f: &str| {
                        format!("WITH j AS (SELECT g.d::date AS d FROM generate_series({d}::date, {f}::date, interval '1 day') g(d) WHERE extract(isodow FROM g.d) <= 5)")
                    };
                    let (eleves_jours, base): (i64, i64) = sqlx::query_as(&format!(
                        "{} SELECT count(DISTINCT (j.d, s.eleve_id)), count(DISTINCT s.eleve_id) FROM j \
                           JOIN ent_eleve_scolarisation s ON s.etablissement_id = $1 AND s.date_entree <= j.d AND (s.date_sortie IS NULL OR s.date_sortie > j.d) \
                           JOIN ent_eleve e ON e.etablissement_id = s.etablissement_id AND e.id = s.eleve_id AND e.fusionne_dans IS NULL",
                        cte("$2", "$3")
                    ))
                    .bind(etab)
                    .bind(p.debut)
                    .bind(p.fin)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(db)?;
                    sortie.push(Brute {
                        niveau: None,
                        numerateur: arrondi_dixieme(eleves_jours as f64 / jours as f64),
                        effectif_base: base,
                        denominateur: None,
                        complement: None,
                    });
                    let l: Vec<(Uuid, String, i16, i64, i64)> = sqlx::query_as(&format!(
                        "{} SELECT n.id, n.libelle, n.ordre, count(DISTINCT (j.d, s.eleve_id)), count(DISTINCT s.eleve_id) FROM j \
                           JOIN ent_eleve_scolarisation s ON s.etablissement_id = $1 AND s.date_entree <= j.d AND (s.date_sortie IS NULL OR s.date_sortie > j.d) \
                           JOIN ent_eleve e ON e.etablissement_id = s.etablissement_id AND e.id = s.eleve_id AND e.fusionne_dans IS NULL \
                           JOIN ent_eleve_inscription i ON i.etablissement_id = s.etablissement_id AND i.eleve_id = s.eleve_id AND i.annee_id = $2 AND {} \
                           JOIN ent_niveau n ON n.etablissement_id = i.etablissement_id AND n.id = i.niveau_id \
                          GROUP BY n.id, n.libelle, n.ordre",
                        cte("$3", "$4"),
                        inscription_a("j.d")
                    ))
                    .bind(etab)
                    .bind(p.annee)
                    .bind(p.debut)
                    .bind(p.fin)
                    .fetch_all(&mut *tx)
                    .await
                    .map_err(db)?;
                    for (id, libelle, ordre, ej, b) in l {
                        sortie.push(Brute {
                            niveau: Some(NiveauSource { id, libelle, ordre }),
                            numerateur: arrondi_dixieme(ej as f64 / jours as f64),
                            effectif_base: b,
                            denominateur: None,
                            complement: None,
                        });
                    }
                }
            }
            "effectifs.majeurs" => {
                let majeur = |d: &str| {
                    format!("ent_eleve_est_majeur(e.date_naissance, e.date_naissance_precision, e.date_naissance_statut, {d})")
                };
                let (total,): (i64,) = sqlx::query_as(&format!(
                    "SELECT count(DISTINCT s.eleve_id) FROM ent_eleve_scolarisation s \
                       JOIN ent_eleve e ON e.etablissement_id = s.etablissement_id AND e.id = s.eleve_id AND e.fusionne_dans IS NULL \
                      WHERE s.etablissement_id = $1 AND {} AND {}",
                    scolarise("$2"),
                    majeur("$2")
                ))
                .bind(etab)
                .bind(p.fin)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                sortie.push(Brute {
                    niveau: None,
                    numerateur: total as f64,
                    effectif_base: total,
                    denominateur: None,
                    complement: None,
                });
                let l: Vec<(Uuid, String, i16, i64)> = sqlx::query_as(&format!(
                    "SELECT n.id, n.libelle, n.ordre, count(DISTINCT s.eleve_id) FROM ent_eleve_scolarisation s \
                       JOIN ent_eleve e ON e.etablissement_id = s.etablissement_id AND e.id = s.eleve_id AND e.fusionne_dans IS NULL \
                       JOIN ent_eleve_inscription i ON i.etablissement_id = s.etablissement_id AND i.eleve_id = s.eleve_id AND i.annee_id = $2 AND {} \
                       JOIN ent_niveau n ON n.etablissement_id = i.etablissement_id AND n.id = i.niveau_id \
                      WHERE s.etablissement_id = $1 AND {} AND {} GROUP BY n.id, n.libelle, n.ordre",
                    inscription_a("$3"),
                    scolarise("$3"),
                    majeur("$3")
                ))
                .bind(etab)
                .bind(p.annee)
                .bind(p.fin)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
                for (id, libelle, ordre, n) in l {
                    sortie.push(Brute {
                        niveau: Some(NiveauSource { id, libelle, ordre }),
                        numerateur: n as f64,
                        effectif_base: n,
                        denominateur: None,
                        complement: None,
                    });
                }
            }
            "effectifs.nouveaux" => {
                // Nouveau = première scolarisation dans l'établissement, entrée pendant la période (donc aucune entrée avant son début).
                let nouveau = |d: &str, f: &str| {
                    format!(
                        "s.date_entree BETWEEN {d} AND {f} AND NOT EXISTS (SELECT 1 FROM ent_eleve_scolarisation a \
                          WHERE a.etablissement_id = s.etablissement_id AND a.eleve_id = s.eleve_id AND a.date_entree < {d})"
                    )
                };
                let (total,): (i64,) = sqlx::query_as(&format!(
                    "SELECT count(DISTINCT s.eleve_id) FROM ent_eleve_scolarisation s \
                       JOIN ent_eleve e ON e.etablissement_id = s.etablissement_id AND e.id = s.eleve_id AND e.fusionne_dans IS NULL \
                      WHERE s.etablissement_id = $1 AND {}",
                    nouveau("$2", "$3")
                ))
                .bind(etab)
                .bind(p.debut)
                .bind(p.fin)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                sortie.push(Brute {
                    niveau: None,
                    numerateur: total as f64,
                    effectif_base: total,
                    denominateur: None,
                    complement: None,
                });
                let l: Vec<(Uuid, String, i16, i64)> = sqlx::query_as(&format!(
                    "SELECT n.id, n.libelle, n.ordre, count(DISTINCT s.eleve_id) FROM ent_eleve_scolarisation s \
                       JOIN ent_eleve e ON e.etablissement_id = s.etablissement_id AND e.id = s.eleve_id AND e.fusionne_dans IS NULL \
                       JOIN ent_eleve_inscription i ON i.etablissement_id = s.etablissement_id AND i.eleve_id = s.eleve_id AND i.annee_id = $2 \
                            AND i.etat IN ('confirmee','en_cours','terminee') \
                       JOIN ent_niveau n ON n.etablissement_id = i.etablissement_id AND n.id = i.niveau_id \
                      WHERE s.etablissement_id = $1 AND {} GROUP BY n.id, n.libelle, n.ordre",
                    nouveau("$3", "$4")
                ))
                .bind(etab)
                .bind(p.annee)
                .bind(p.debut)
                .bind(p.fin)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
                for (id, libelle, ordre, n) in l {
                    sortie.push(Brute {
                        niveau: Some(NiveauSource { id, libelle, ordre }),
                        numerateur: n as f64,
                        effectif_base: n,
                        denominateur: None,
                        complement: None,
                    });
                }
            }
            "effectifs.redoublants" => {
                const REDOUBLANT: &str = "i.annee_id = $2 AND i.redoublement IS TRUE AND i.etat IN ('confirmee','en_cours','terminee')";
                let (total,): (i64,) = sqlx::query_as(&format!(
                    "SELECT count(DISTINCT i.eleve_id) FROM ent_eleve_inscription i \
                       JOIN ent_eleve e ON e.etablissement_id = i.etablissement_id AND e.id = i.eleve_id AND e.fusionne_dans IS NULL \
                      WHERE i.etablissement_id = $1 AND {REDOUBLANT}"
                ))
                .bind(etab)
                .bind(p.annee)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                sortie.push(Brute {
                    niveau: None,
                    numerateur: total as f64,
                    effectif_base: total,
                    denominateur: None,
                    complement: None,
                });
                let l: Vec<(Uuid, String, i16, i64)> = sqlx::query_as(&format!(
                    "SELECT n.id, n.libelle, n.ordre, count(DISTINCT i.eleve_id) FROM ent_eleve_inscription i \
                       JOIN ent_eleve e ON e.etablissement_id = i.etablissement_id AND e.id = i.eleve_id AND e.fusionne_dans IS NULL \
                       JOIN ent_niveau n ON n.etablissement_id = i.etablissement_id AND n.id = i.niveau_id \
                      WHERE i.etablissement_id = $1 AND {REDOUBLANT} GROUP BY n.id, n.libelle, n.ordre"
                ))
                .bind(etab)
                .bind(p.annee)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
                for (id, libelle, ordre, n) in l {
                    sortie.push(Brute {
                        niveau: Some(NiveauSource { id, libelle, ordre }),
                        numerateur: n as f64,
                        effectif_base: n,
                        denominateur: None,
                        complement: None,
                    });
                }
            }
            "effectifs.entrees" | "effectifs.sorties" => {
                // « En cours d'année » : une arrivée compte à partir du 16e jour de l'année (la rentrée n'en est pas une), un départ jusqu'au
                // 30 juin (la fin de scolarité ordinaire n'en est pas un). Le niveau est celui de l'inscription de l'année.
                let (a_debut, a_fin): (NaiveDate, NaiveDate) =
                    sqlx::query_as("SELECT date_debut, date_fin FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2")
                        .bind(etab)
                        .bind(p.annee)
                        .fetch_one(&mut *tx)
                        .await
                        .map_err(db)?;
                let (colonne, debut, fin) = if code == "effectifs.entrees" {
                    ("s.date_entree", p.debut.max(a_debut + Duration::days(15)), p.fin)
                } else {
                    let juin = NaiveDate::from_ymd_opt(a_fin.year(), 6, 30).unwrap_or(a_fin);
                    ("s.date_sortie", p.debut.max(a_debut), p.fin.min(juin))
                };
                // Période hors de la fenêtre : rien à compter, pas un zéro.
                if debut <= fin {
                    let (total,): (i64,) = sqlx::query_as(&format!(
                        "SELECT count(DISTINCT s.eleve_id) FROM ent_eleve_scolarisation s \
                           JOIN ent_eleve e ON e.etablissement_id = s.etablissement_id AND e.id = s.eleve_id AND e.fusionne_dans IS NULL \
                          WHERE s.etablissement_id = $1 AND {colonne} BETWEEN $2 AND $3"
                    ))
                    .bind(etab)
                    .bind(debut)
                    .bind(fin)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(db)?;
                    sortie.push(Brute {
                        niveau: None,
                        numerateur: total as f64,
                        effectif_base: total,
                        denominateur: None,
                        complement: None,
                    });
                    let l: Vec<(Uuid, String, i16, i64)> = sqlx::query_as(&format!(
                        "SELECT n.id, n.libelle, n.ordre, count(DISTINCT s.eleve_id) FROM ent_eleve_scolarisation s \
                           JOIN ent_eleve e ON e.etablissement_id = s.etablissement_id AND e.id = s.eleve_id AND e.fusionne_dans IS NULL \
                           JOIN ent_eleve_inscription i ON i.etablissement_id = s.etablissement_id AND i.eleve_id = s.eleve_id AND i.annee_id = $2 \
                                AND i.etat IN ('confirmee','en_cours','terminee') \
                           JOIN ent_niveau n ON n.etablissement_id = i.etablissement_id AND n.id = i.niveau_id \
                          WHERE s.etablissement_id = $1 AND {colonne} BETWEEN $3 AND $4 GROUP BY n.id, n.libelle, n.ordre"
                    ))
                    .bind(etab)
                    .bind(p.annee)
                    .bind(debut)
                    .bind(fin)
                    .fetch_all(&mut *tx)
                    .await
                    .map_err(db)?;
                    for (id, libelle, ordre, n) in l {
                        sortie.push(Brute {
                            niveau: Some(NiveauSource { id, libelle, ordre }),
                            numerateur: n as f64,
                            effectif_base: n,
                            denominateur: None,
                            complement: None,
                        });
                    }
                }
            }
            "structure.divisions" => {
                // Le port lit l'état courant des divisions : recalculer une année terminée écraserait sa valeur d'époque (et fausserait le N-1).
                if p.fin_periode < p.jour {
                    return Err(refus("les divisions se calculent sur l'état courant : une période passée garde sa valeur d'époque"));
                }
                // Taille moyenne des divisions d'un niveau : élèves scolarisés rattachés à une division / nombre de divisions.
                let l: Vec<(Uuid, String, i16, i64, i64)> = sqlx::query_as(
                    "SELECT n.id, n.libelle, n.ordre, count(DISTINCT c.id), \
                            count(DISTINCT e.id) FILTER (WHERE e.statut = 'scolarise' AND e.fusionne_dans IS NULL) \
                       FROM ent_classe c \
                       JOIN ent_niveau n ON n.etablissement_id = c.etablissement_id AND n.id = c.niveau_id \
                       LEFT JOIN ent_eleve e ON e.etablissement_id = c.etablissement_id AND e.classe_id = c.id \
                      WHERE c.etablissement_id = $1 AND c.annee_id = $2 AND c.archivee_le IS NULL GROUP BY n.id, n.libelle, n.ordre",
                )
                .bind(etab)
                .bind(p.annee)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
                for (id, libelle, ordre, divisions, eleves) in l {
                    if divisions > 0 {
                        sortie.push(Brute {
                            niveau: Some(NiveauSource { id, libelle, ordre }),
                            numerateur: arrondi_dixieme(eleves as f64 / divisions as f64),
                            effectif_base: eleves,
                            denominateur: None,
                            complement: None,
                        });
                    }
                }
            }
            _ => return Err(refus("aucun port de ce lot ne calcule cet indicateur")),
        }
        Ok(sortie)
    }

    /// Ouvre (ou retrouve) la modalité d'axe « niveau » d'un niveau, pour un établissement.
    async fn pilotage_modalite_niveau(
        tx: &mut sqlx::PgConnection,
        etab: Uuid,
        n: &NiveauSource,
    ) -> Result<Uuid, EntDbError> {
        let (id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO pil_modalite (id, etablissement_id, axe_code, cle_source, libelle, ordre, valide_du) \
             VALUES ($1,$2,'niv',$3,left($4,120),$5,DATE '2000-01-01') \
             ON CONFLICT (etablissement_id, axe_code, cle_source) WHERE cle_source IS NOT NULL \
             DO UPDATE SET libelle = EXCLUDED.libelle, ordre = EXCLUDED.ordre RETURNING id",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(n.id)
        .bind(&n.libelle)
        .bind(n.ordre)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        Ok(id)
    }

    /// **Calcul** (système : worker de nuit, consommateur d'événements, demande de la direction) d'un indicateur sur une période : appelle le
    /// port, crée les modalités de niveau, puis écrit par la porte du lot PI3. Idempotent. Rend l'identifiant du calcul.
    pub async fn pilotage_calculer_systeme(
        &self,
        etab: Uuid,
        code: &str,
        periode: Uuid,
        declencheur: &str,
    ) -> Result<Uuid, EntDbError> {
        self.pilotage_calculer_interne(etab, code, periode, declencheur)
            .await?
            .ok_or_else(|| conflit("aucune donnée à compter pour cette période"))
    }

    /// `Ok(None)` : le port n'a rien à compter pour cette période (rien n'est écrit). Chaque passage est compté et chronométré
    /// pour la supervision (§ observabilité du socle 47), sans établissement ni valeur.
    async fn pilotage_calculer_interne(
        &self,
        etab: Uuid,
        code: &str,
        periode: Uuid,
        declencheur: &str,
    ) -> Result<Option<Uuid>, EntDbError> {
        let debut = std::time::Instant::now();
        let r = self.pilotage_calculer_mesure(etab, code, periode, declencheur).await;
        let micros = u64::try_from(debut.elapsed().as_micros()).unwrap_or(u64::MAX);
        CALCULS_MICROS.fetch_add(micros, Ordering::Relaxed);
        match &r {
            Ok(_) => CALCULS_OK.fetch_add(1, Ordering::Relaxed),
            Err(_) => CALCULS_ECHEC.fetch_add(1, Ordering::Relaxed),
        };
        r
    }

    async fn pilotage_calculer_mesure(
        &self,
        etab: Uuid,
        code: &str,
        periode: Uuid,
        declencheur: &str,
    ) -> Result<Option<Uuid>, EntDbError> {
        if !port_pi4_connu(code) {
            return Err(refus("aucun port de ce lot ne calcule cet indicateur"));
        }
        let p = self.pilotage_periode_lire(etab, periode).await?;
        if p.debut > p.jour {
            // Période à venir : rien à compter (jamais l'effectif du jour présenté comme celui d'une date future).
            return Ok(None);
        }
        if crate::pilotage_pi7::INDICATEURS_PI7.contains(&code) {
            let cellules = self.pilotage_port_suite(etab, code, &p).await?;
            if cellules.is_empty() {
                return Ok(None);
            }
            return self.pilotage_ecrire_calcul(etab, code, periode, declencheur, &cellules).await.map(Some);
        }
        let brutes = if code.starts_with("assiduite.") {
            self.pilotage_port_assiduite(etab, code, &p).await?
        } else {
            self.pilotage_port_effectifs(etab, code, &p).await?
        };
        if brutes.is_empty() {
            return Ok(None);
        }
        let mut cellules = Vec::with_capacity(brutes.len());
        {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            for b in &brutes {
                let m = match &b.niveau {
                    Some(n) => Some(Self::pilotage_modalite_niveau(&mut tx, etab, n).await?),
                    None => None,
                };
                cellules.push(CelluleCalculee {
                    modalite_1: m,
                    modalite_2: None,
                    numerateur: b.numerateur,
                    denominateur: b.denominateur,
                    effectif_base: b.effectif_base,
                    effectif_complement: b.complement,
                    incomplet: false,
                    fiabilite_pct: None,
                });
            }
            tx.commit().await.map_err(db)?;
        }
        self.pilotage_ecrire_calcul(etab, code, periode, declencheur, &cellules)
            .await
            .map(Some)
    }

    /// **Demande de recalcul** par la direction (droit `pilotage.parametrer`) : calcule tout de suite une période pour un indicateur.
    pub async fn pilotage_recalculer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        code: &str,
        periode: Uuid,
    ) -> Result<Uuid, EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::PilotageParametrer)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        self.pilotage_calculer_systeme(etab, code, periode, "demande")
            .await
    }

    /// Traite la file « à recalculer » (au plus `limite` couples) : seulement les indicateurs qu'un port de ce lot calcule (les autres restent
    /// en file pour leur port et ne bloquent pas la lecture). Un couple sans rien à compter sort de la file. Un échec isolé ne bloque pas les
    /// suivants. Rend (calculés, échecs).
    pub async fn pilotage_traiter_a_recalculer_systeme(
        &self,
        etab: Uuid,
        limite: i64,
    ) -> Result<(usize, usize), EntDbError> {
        let codes: Vec<String> = INDICATEURS_PI4.iter().map(|(c, _)| c.to_string()).collect();
        let file: Vec<(String, Uuid)> = {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            sqlx::query_as(
                "SELECT indicateur_code, periode_id FROM pil_a_recalculer WHERE etablissement_id = $1 AND indicateur_code = ANY($2) \
                  ORDER BY marque_le, indicateur_code LIMIT $3",
            )
            .bind(etab)
            .bind(&codes)
            .bind(limite.clamp(1, 500))
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?
        };
        let (mut faits, mut echecs) = (0, 0);
        for (code, periode) in file {
            // Couple impossible (déposé par une version antérieure) : retiré comme « rien à compter », sans échec.
            // Une période illisible ne compte que comme l'échec de sa ligne : la file continue.
            let resultat = match self.pilotage_periode_lire(etab, periode).await {
                Ok(p) if nature_calculable(&code, &p.nature) => {
                    self.pilotage_calculer_interne(etab, &code, periode, "evenement").await
                }
                Ok(_) => Ok(None),
                Err(e) => Err(e),
            };
            match resultat {
                Ok(Some(_)) => faits += 1,
                Ok(None) => {
                    let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
                    sqlx::query("DELETE FROM pil_a_recalculer WHERE etablissement_id = $1 AND indicateur_code = $2 AND periode_id = $3")
                        .bind(etab)
                        .bind(&code)
                        .bind(periode)
                        .execute(&mut *tx)
                        .await
                        .map_err(db)?;
                    tx.commit().await.map_err(db)?;
                }
                Err(e) => {
                    echecs += 1;
                    tracing::warn!(%etab, code = %code, erreur = %e, "pilotage : recalcul de la file en échec");
                }
            }
        }
        Ok((faits, echecs))
    }

    /// **Calcul de nuit** (§24.1) : ouvre les périodes courantes (jour, mois, année scolaire en cours) et recalcule, pour chaque indicateur de
    /// ce lot, celles qui n'ont pas encore été calculées ce jour. Ne fait rien hors année scolaire courante. Idempotent. Rend le nombre de
    /// calculs écrits.
    pub async fn pilotage_calcul_nuit_systeme(
        &self,
        etab: Uuid,
        jour: NaiveDate,
    ) -> Result<usize, EntDbError> {
        let annee: Option<(Uuid, NaiveDate, NaiveDate)> = {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            sqlx::query_as(
                "SELECT id, date_debut, date_fin FROM ent_annee_scolaire \
                  WHERE etablissement_id = $1 AND date_debut <= $2 AND date_fin >= $2 ORDER BY courante DESC, date_debut DESC LIMIT 1",
            )
            .bind(etab)
            .bind(jour)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
        };
        let Some((annee_id, a_debut, a_fin)) = annee else {
            return Ok(0);
        };
        let mois_debut =
            NaiveDate::from_ymd_opt(jour.year(), jour.month(), 1).expect("mois valide");
        let mois_fin = dernier_jour_du_mois(mois_debut);
        let mut ecrits = 0;
        let precedent = mois_debut - Duration::days(1);
        let mois_prec_debut =
            NaiveDate::from_ymd_opt(precedent.year(), precedent.month(), 1).expect("mois valide");
        for nature_nuit in ["jour", "mois", "mois_prec", "annee"] {
            let nature = if nature_nuit == "mois_prec" {
                "mois"
            } else {
                nature_nuit
            };
            if nature_nuit == "mois_prec" && precedent < a_debut {
                continue;
            }
            let (debut, fin) = match nature_nuit {
                "jour" => (jour, jour),
                "mois_prec" => (mois_prec_debut, precedent),
                // Mois civil entier, comme à l'ouverture par la route (jamais rogné) : même période, donc même N-1.
                "mois" => (mois_debut, mois_fin),
                _ => (a_debut, a_fin),
            };
            let periode = self
                .pilotage_periode_systeme(etab, annee_id, nature, debut, fin)
                .await?;
            for (code, natures) in INDICATEURS_PI4 {
                if !natures.contains(&nature_nuit) {
                    continue;
                }
                if self
                    .pilotage_deja_calcule(etab, code, periode, jour)
                    .await?
                {
                    continue;
                }
                match self
                    .pilotage_calculer_interne(etab, code, periode, "nuit")
                    .await
                {
                    Ok(Some(_)) => ecrits += 1,
                    Ok(None) => {}
                    Err(_) => {
                        tracing::warn!(%etab, code = %code, nature, "pilotage : calcul de nuit en échec")
                    }
                }
            }
        }
        Ok(ecrits)
    }

    async fn pilotage_periode_systeme(
        &self,
        etab: Uuid,
        annee: Uuid,
        nature: &str,
        debut: NaiveDate,
        fin: NaiveDate,
    ) -> Result<Uuid, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO pil_periode (id, etablissement_id, annee_id, nature, debut, fin) VALUES ($1,$2,$3,$4,$5,$6) \
             ON CONFLICT (etablissement_id, nature, debut, fin) DO UPDATE SET annee_id = pil_periode.annee_id RETURNING id",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(annee)
        .bind(nature)
        .bind(debut)
        .bind(fin)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Un calcul de cet indicateur sur cette période a-t-il déjà été écrit ce jour (jour de l'établissement) ?
    async fn pilotage_deja_calcule(
        &self,
        etab: Uuid,
        code: &str,
        periode: Uuid,
        jour: NaiveDate,
    ) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (n,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM pil_calcul c JOIN ref_pil_indicateur_version v ON v.id = c.indicateur_version_id \
              WHERE c.etablissement_id = $1 AND v.indicateur_code = $2 AND c.periode_id = $3 AND c.etat = 'fait' AND c.declencheur = 'nuit' \
                AND (c.fin AT TIME ZONE coalesce((SELECT f.fuseau FROM ent_param_eleve_fuseau f WHERE f.etablissement_id = $1), 'Europe/Paris'))::date = $4",
        )
        .bind(etab)
        .bind(code)
        .bind(periode)
        .bind(jour)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        Ok(n > 0)
    }

    /// **Comparaison N-1 à date équivalente** (R-PI11) : les valeurs de la période et celles de la période équivalente un an plus tôt, toutes
    /// deux par la porte unique (masquage appliqué des deux côtés). Droit `pilotage.lire`. `precedente` est `None` quand l'année dernière n'a
    /// pas été calculée : jamais un zéro inventé.
    pub async fn pilotage_comparaison_n1(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        code: &str,
        periode: Uuid,
    ) -> Result<ComparaisonN1, EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::PilotageLire)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let actuelle = self
            .pilotage_valeur(etab, acteur, role, code, periode)
            .await?;
        let p = self.pilotage_periode_lire(etab, periode).await?;
        let cible = periode_n1(&p.nature, p.debut, p.fin);
        let mut precedente_id = None;
        if let Some((d, f)) = cible {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let l: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM pil_periode WHERE etablissement_id = $1 AND nature = $2 AND debut = $3 AND fin = $4")
                .bind(etab)
                .bind(&p.nature)
                .bind(d)
                .bind(f)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
            precedente_id = l.map(|(i,)| i);
            // Une année scolaire ne commence pas toujours à la même date que la précédente : on prend l'année qui la précède.
            if precedente_id.is_none() && p.nature == "annee" {
                let l: Option<(Uuid,)> = sqlx::query_as(
                    "SELECT id FROM pil_periode WHERE etablissement_id = $1 AND nature = 'annee' AND fin < $2 ORDER BY fin DESC LIMIT 1",
                )
                .bind(etab)
                .bind(p.debut)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
                precedente_id = l.map(|(i,)| i);
            }
        }
        let (precedente, valeurs_precedentes) = match precedente_id {
            Some(id) => {
                let v = self.pilotage_valeur(etab, acteur, role, code, id).await?;
                if v.is_empty() {
                    (None, Vec::new())
                } else {
                    (Some(id), v)
                }
            }
            None => (None, Vec::new()),
        };
        // Sans calcul de ScolIA pour l'an dernier, les chiffres repris de l'ancien logiciel, rattachés aux mêmes cellules.
        let externe = if precedente.is_some() || actuelle.is_empty() {
            Vec::new()
        } else {
            self.pilotage_externe_pour(etab, acteur, role, code, periode, &actuelle).await?
        };
        let mention = self.pilotage_mention_simulation(etab, code).await?;
        Ok(ComparaisonN1 {
            actuelle,
            periode_precedente: precedente,
            precedente: valeurs_precedentes,
            externe,
            mention,
        })
    }
}

impl PgEnt {
    async fn pilotage_externe_pour(&self, etab: Uuid, acteur: Uuid, role: &str, code: &str, periode: Uuid, actuelle: &[ValeurDiffusee]) -> Result<Vec<ValeurExterne>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(String, f64, String)> = sqlx::query_as(
            "SELECT cellule, valeur, source FROM pil_valeur_externe WHERE etablissement_id = $1 AND indicateur_code = $2 AND periode_id = $3 ORDER BY cellule")
            .bind(etab).bind(code).bind(periode).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        if l.is_empty() {
            return Ok(Vec::new());
        }
        let ids: Vec<Uuid> = actuelle.iter().filter_map(|v| v.modalite_1).collect();
        let noms = self.pilotage_modalites_libelles(etab, acteur, role, &ids).await?;
        // Seules les cellules affichées pour la période sont rapprochées ; « Établissement » désigne le total.
        Ok(l.into_iter()
            .filter_map(|(cellule, valeur, source)| {
                let cle = cellule.to_lowercase();
                let modalite_id = if cle == "établissement" {
                    None
                } else {
                    Some(noms.iter().find(|(_, n)| n.to_lowercase() == cle)?.0)
                };
                Some(ValeurExterne { modalite_id, cellule, valeur, source })
            })
            .collect())
    }

    /// Pendant le doublon, un chiffre financier tiré de ce que l'ancien logiciel tient encore n'est pas officiel (régime
    /// de comptabilité, §17.1 et `ent_cg_regime_fonction`).
    pub(crate) async fn pilotage_mention_simulation(&self, etab: Uuid, code: &str) -> Result<Option<String>, EntDbError> {
        let fonction = match code {
            "finances.charges" => "budget_achats",
            c if c.starts_with("finances.") => "facturation_familles",
            _ => return Ok(None),
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let regime: Option<String> = sqlx::query_scalar(
            "SELECT regime FROM ent_cg_regime_fonction WHERE etablissement_id = $1 AND fonction = $2 ORDER BY decide_le DESC, id LIMIT 1")
            .bind(etab).bind(fonction).fetch_optional(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        let regime = regime.unwrap_or_else(|| {
            crate::comptabilite_cg11::FONCTIONS_REGIME.iter().find(|(f, _)| *f == fonction).map_or("reel", |(_, d)| *d).to_string()
        });
        Ok((regime != "reel").then(|| "Simulation pendant le doublon : chiffre non officiel.".to_string()))
    }

    /// La mention de simulation d'une tuile (voir [`Self::pilotage_mention_simulation`]) : aucun chiffre, juste le statut.
    pub async fn pilotage_mention_simulation_de(&self, etab: Uuid, code: &str) -> Result<Option<String>, EntDbError> {
        self.pilotage_mention_simulation(etab, code).await
    }

    /// Libellés des modalités d'axe (niveau, etc.) pour afficher une valeur : droit `pilotage.lire`, cloisonné par établissement.
    pub async fn pilotage_modalites_libelles(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        ids: &[Uuid],
    ) -> Result<Vec<(Uuid, String)>, EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::PilotageLire)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as("SELECT id, libelle FROM pil_modalite WHERE etablissement_id = $1 AND id = ANY($2) ORDER BY ordre, libelle")
            .bind(etab)
            .bind(ids)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)
    }
}

/// Valeurs d'une période et de sa période équivalente un an plus tôt.
#[derive(Debug, Clone, PartialEq)]
pub struct ComparaisonN1 {
    pub actuelle: Vec<ValeurDiffusee>,
    /// `None` : pas de période équivalente calculée.
    pub periode_precedente: Option<Uuid>,
    pub precedente: Vec<ValeurDiffusee>,
    /// Chiffres repris de l'ancien logiciel, quand ScolIA n'a rien pour l'an dernier.
    pub externe: Vec<ValeurExterne>,
    /// « Simulation » pour un chiffre financier non officiel pendant le doublon.
    pub mention: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ValeurExterne {
    pub modalite_id: Option<Uuid>,
    pub cellule: String,
    pub valeur: f64,
    pub source: String,
}

/// Les natures de période d'un indicateur sont permises à partir de sa période minimale (sert aux tests et à la lecture du catalogue).
pub fn nature_permise(periode_min: &str, nature: &str) -> bool {
    match (Finesse::depuis(nature), Finesse::depuis(periode_min)) {
        (Some(n), Some(m)) => n >= m,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, j).unwrap()
    }

    #[test]
    fn periode_n1_du_jour_garde_le_quantieme_et_replie_le_29_fevrier() {
        assert_eq!(
            periode_n1("jour", d(2027, 1, 12), d(2027, 1, 12)),
            Some((d(2026, 1, 12), d(2026, 1, 12)))
        );
        assert_eq!(
            periode_n1("jour", d(2028, 2, 29), d(2028, 2, 29)),
            Some((d(2027, 2, 28), d(2027, 2, 28)))
        );
    }

    #[test]
    fn periode_n1_de_la_semaine_garde_le_jour_de_semaine() {
        let (a, b) = periode_n1("semaine", d(2027, 1, 11), d(2027, 1, 17)).unwrap();
        assert_eq!(a, d(2026, 1, 12));
        assert_eq!(a.weekday(), d(2027, 1, 11).weekday());
        assert_eq!(b, d(2026, 1, 18));
    }

    #[test]
    fn periode_n1_du_mois_prend_le_dernier_jour_du_meme_mois() {
        assert_eq!(
            periode_n1("mois", d(2028, 2, 1), d(2028, 2, 29)),
            Some((d(2027, 2, 1), d(2027, 2, 28)))
        );
        assert_eq!(
            periode_n1("mois", d(2027, 3, 1), d(2027, 3, 31)),
            Some((d(2026, 3, 1), d(2026, 3, 31)))
        );
    }

    #[test]
    fn periode_n1_de_l_annee_recule_d_un_an() {
        assert_eq!(
            periode_n1("annee", d(2026, 9, 1), d(2027, 8, 31)),
            Some((d(2025, 9, 1), d(2026, 8, 31)))
        );
        assert_eq!(periode_n1("inconnue", d(2026, 9, 1), d(2027, 8, 31)), None);
    }

    #[test]
    fn les_ports_de_ce_lot_sont_declares() {
        assert!(port_pi4_connu("effectifs.au_jour"));
        assert!(!port_pi4_connu("assiduite.taux_absence"));
        assert!(nature_permise("mois", "annee"));
        assert!(!nature_permise("mois", "semaine"));
    }

    #[test]
    fn jours_ouvres_compte_du_lundi_au_vendredi() {
        assert_eq!(jours_ouvres(d(2027, 1, 11), d(2027, 1, 17)), 5);
        assert_eq!(jours_ouvres(d(2027, 1, 16), d(2027, 1, 17)), 0);
        assert_eq!(jours_ouvres(d(2027, 1, 1), d(2027, 1, 31)), 21);
    }

    #[test]
    fn arrondi_a_une_decimale() {
        assert_eq!(arrondi_dixieme(24.34), 24.3);
        assert_eq!(arrondi_dixieme(24.35), 24.4);
    }
}
