//! Socle 49 (paie), lot RH12c : du mois arrêté au calcul (`docs/socles/49_PAIE.md` §34.3 ; R-RH22, R-RH41, R-RH53).
//!
//! * `paie_calculer_periode_a` : calcule la paie d'un mois **arrêté** à partir des variables validées de la période (heures, absences,
//!   primes décidées, retenues, transport). Le calcul lui-même reste `paie_calculer_a` (`paie.calculer`, tout ou rien, un seul calcul
//!   vivant par mois) ; ici on **assemble** ses entrées.
//! * `paie_lancer_calcul_a` (`POST /paie/calculs`) : même calcul, désigné par l'employeur et le mois.
//! * **Majorations lues au référentiel** (`majoration_hs`, `majoration_hc`, `plafond_hc_legal`, R-RH53) : les heures supplémentaires
//!   sont coupées en tranches par semaine (8 premières heures, puis le reste), les heures complémentaires par rapport aux heures du
//!   contrat (fonctions pures de `ent-paie::majorations`). Une valeur non validée au référentiel **refuse le calcul** et la liste.
//! * **Liaison des natures d'absence** : une absence n'entre au calcul que si sa nature codée du socle 15 est liée à un traitement
//!   (`non_remuneree`, `arret`, `sans_retenue`) ; sinon le calcul est refusé et liste les natures à lier. Aucune devinette ([NV], Q-RH5).
//! * **Absence négative** (régularisation) sans maintien : rappel soumis, valorisé au salaire et à l'horaire du mois d'origine,
//!   seulement à hauteur de ce qui a été retenu. Avec maintien : bloquée, à régulariser à la main.
//! * **Primes** de même code : additionnées.
//! * Refusés explicitement, jamais ignorés : absence en jours (méthode de retenue à fixer, RH13a), heures négatives, rubrique sans
//!   traitement de paie connu (mission, avantage en nature, entrée/sortie, variable manuelle).

use crate::internat_nuit::{conflit, db, refus};
use crate::paie_rh1::journaliser_detail;
use crate::paie_rh12::{bornes_mois, charger, referentiel_a};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_paie as paie;
use ent_types::paie_rh::*;
use ent_types::paie_rh12c::*;
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

/// `sans_retenue` : congé payé ou absence sans incidence, salaire maintenu (rien n'entre au bulletin). L'ancien traitement
/// `conge` retenait le salaire sans indemnité : il n'est plus proposé et bloque le calcul s'il est encore en base.
const TRAITEMENTS: [&str; 3] = ["non_remuneree", "arret", "sans_retenue"];

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

fn nature_ok(c: &str) -> bool {
    (2..=60).contains(&c.len())
        && c.starts_with(|ch: char| ch.is_ascii_lowercase())
        && c.chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_')
}

/// Les valeurs du référentiel dont la répartition des heures a besoin.
struct Majorations {
    hs1: i64,
    hs2: i64,
    hc1: i64,
    hc2: i64,
    plafond_hc: i64,
}

fn majorations_de(r: &paie::Referentiel) -> Result<Majorations, Vec<String>> {
    let lire = |code: &str, cle: &str| r.get(code, cle).map(|v| v.valeur);
    let (hs1, hs2) = (
        lire("majoration_hs", "tranche_1"),
        lire("majoration_hs", "tranche_2"),
    );
    let (hc1, hc2) = (
        lire("majoration_hc", "tranche_1"),
        lire("majoration_hc", "tranche_2"),
    );
    let plafond = lire("plafond_hc_legal", "");
    match (hs1, hs2, hc1, hc2, plafond) {
        (Some(hs1), Some(hs2), Some(hc1), Some(hc2), Some(plafond_hc)) => Ok(Majorations {
            hs1,
            hs2,
            hc1,
            hc2,
            plafond_hc,
        }),
        _ => {
            let mut manque = Vec::new();
            for (code, cle, v) in [
                ("majoration_hs", "tranche_1", hs1),
                ("majoration_hs", "tranche_2", hs2),
                ("majoration_hc", "tranche_1", hc1),
                ("majoration_hc", "tranche_2", hc2),
                ("plafond_hc_legal", "", plafond),
            ] {
                if v.is_none() {
                    manque.push(if cle.is_empty() {
                        format!("valeur du référentiel à valider : {code}")
                    } else {
                        format!("valeur du référentiel à valider : {code} ({cle})")
                    });
                }
            }
            Err(manque)
        }
    }
}

/// Le calcul demandé est celui d'un employeur et d'un mois ; les variables validées de la période sont assemblées par salarié.
#[derive(Default)]
struct Cumul {
    hs_par_semaine: BTreeMap<(i32, u32), i64>,
    hc_centiemes: i64,
    /// (traitement de paie, méthode, heures en centièmes, jours en millièmes, mois du fait)
    absences: Vec<(String, paie::absences::MethodeRetenue, i64, i64, NaiveDate)>,
    primes: Vec<PrimeVariable>,
    /// Retenues d'absence à rendre : (nature, mois d'origine, méthode, heures, jours), quantités en valeur absolue.
    rappels: Vec<(String, NaiveDate, paie::absences::MethodeRetenue, i64, i64)>,
    acomptes: i64,
    transport: i64,
    /// Une absence d'une nature à maintien : (genre, mois du fait). Le maintien se calcule d'après les arrêts déclarés de ce mois,
    /// même quand l'absence est connue après l'arrêté.
    maintien: BTreeSet<(String, NaiveDate)>,
    /// Jours calendaires du mois d'une absence en jours entiers que l'employeur ne rémunère pas (plafond, CSS art. R242-2).
    jours_non_payes: BTreeSet<NaiveDate>,
}

type LigneVariable = (
    Uuid,
    String,
    String,
    String,
    i64,
    String,
    Option<Uuid>,
    NaiveDate,
);

/// Ajoute une prime ; deux primes du même code sont additionnées (le moteur refuse un code en double).
fn ajouter_prime(primes: &mut Vec<PrimeVariable>, code: &str, montant_centimes: i64) {
    match primes.iter_mut().find(|p| p.code == code) {
        Some(p) => p.montant_centimes += montant_centimes,
        None => primes.push(PrimeVariable {
            code: code.to_string(),
            montant_centimes,
            soumise: true,
        }),
    }
}

impl PgEnt {
    /// Les liaisons natures d'absence → traitement de paie (`paie.bulletins.lire`).
    pub async fn paie_liaisons_absence_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<LiaisonAbsenceDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieBulletinsLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(String, String)> = sqlx::query_as(
            "SELECT nature_code, traitement FROM ent_paie_absence_liaison WHERE etablissement_id = $1 ORDER BY nature_code",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(nature_code, traitement)| LiaisonAbsenceDto {
                nature_code,
                traitement,
            })
            .collect())
    }

    /// Lie (ou re-lie) une nature d'absence à un traitement de paie (`paie.calculer`) ; chaque changement est journalisé.
    pub async fn paie_definir_liaison_absence_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        nature: &str,
        s: &DefinirLiaisonBody,
        maintenant: DateTime<Utc>,
    ) -> Result<LiaisonAbsenceDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieCalculer)
            .await?;
        if !nature_ok(nature) {
            return Err(refus("nature d'absence invalide"));
        }
        if !TRAITEMENTS.contains(&s.traitement.as_str()) {
            return Err(refus(
                "traitement : non_remuneree, arret ou sans_retenue (congé payé, absence sans incidence sur la paie)",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ancien: Option<String> = sqlx::query_scalar(
            "SELECT traitement FROM ent_paie_absence_liaison WHERE etablissement_id = $1 AND nature_code = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(nature)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_paie_absence_liaison (id, etablissement_id, nature_code, traitement, modifie_par, modifie_le) \
             VALUES ($1, $2, $3, $4, $5, $6) \
             ON CONFLICT (etablissement_id, nature_code) DO UPDATE SET traitement = EXCLUDED.traitement, \
                modifie_par = EXCLUDED.modifie_par, modifie_le = EXCLUDED.modifie_le",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(nature)
        .bind(&s.traitement)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "liaison_absence_definie",
            None,
            None,
            Some(&{
                // Le détail du journal RH est borné à 40 caractères (a-z, 0-9, « _ », « . », « - ») : « nature.ancien.nouveau »,
                // la nature est tronquée au besoin, les deux traitements sont toujours entiers.
                let fin = format!(
                    ".{}.{}",
                    ancien.as_deref().unwrap_or("aucune"),
                    s.traitement
                );
                let place = 40usize.saturating_sub(fin.len());
                format!("{}{fin}", &nature[..nature.len().min(place)])
            }),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(LiaisonAbsenceDto {
            nature_code: nature.to_string(),
            traitement: s.traitement.clone(),
        })
    }

    /// Ce qui empêche (ou non) de calculer la paie d'un mois arrêté : natures à lier, valeurs du référentiel à valider, variables
    /// sans traitement de paie (`paie.calculer`). Ne calcule rien.
    pub async fn paie_apercu_periode_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        periode: Uuid,
    ) -> Result<ApercuPeriodeDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieCalculer)
            .await?;
        let a = self.assembler_periode(etab, periode).await?;
        Ok(ApercuPeriodeDto {
            salaries_avec_variables: a.corps.len() as u32,
            blocages: a.blocages,
        })
    }

    /// Calcule la paie d'un mois arrêté (`paie.calculer`) : assemble les entrées depuis les variables validées de la période.
    pub async fn paie_calculer_periode_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        periode: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<CalculPaieDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieCalculer)
            .await?;
        let a = self.assembler_periode(etab, periode).await?;
        if !a.blocages.is_empty() {
            return Err(conflit(
                "calcul impossible : des natures d'absence, des valeurs du référentiel ou des variables restent à traiter (voir l'aperçu de la période)",
            ));
        }
        self.paie_calculer_a(
            etab,
            actor,
            role,
            &CalculerPaieBody {
                employeur_id: a.employeur,
                annee: a.mois.year(),
                mois: a.mois.month(),
                variables: a.corps,
            },
            maintenant,
        )
        .await
    }

    /// `POST /paie/calculs` (`paie.calculer`) : calcule la paie d'un mois de l'employeur. Même règle que
    /// `paie_calculer_periode_a` (R-RH22) : le mois doit être arrêté, et les bulletins reprennent ses variables validées. Des
    /// variables envoyées à la main sont refusées : elles contourneraient l'arrêté (la simulation, elle, les accepte).
    pub async fn paie_lancer_calcul_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &CalculerPaieBody,
        maintenant: DateTime<Utc>,
    ) -> Result<CalculPaieDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieCalculer)
            .await?;
        if !s.variables.is_empty() {
            return Err(refus(
                "les variables viennent de la période arrêtée : les saisir dans les variables du mois",
            ));
        }
        let (debut, _) = bornes_mois(s.annee, s.mois)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let periode: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_rh_periode WHERE etablissement_id = $1 AND employeur_id = $2 AND mois = $3",
        )
        .bind(etab)
        .bind(s.employeur_id)
        .bind(debut)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let periode = periode.ok_or_else(|| {
            conflit(
                "aucune période de variables pour ce mois : l'ouvrir, puis l'arrêter, avant de calculer la paie",
            )
        })?;
        self.paie_calculer_periode_a(etab, actor, role, periode, maintenant)
            .await
    }

    async fn assembler_periode(&self, etab: Uuid, periode: Uuid) -> Result<Assemble, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let p: Option<(Uuid, NaiveDate, String)> = sqlx::query_as(
            "SELECT employeur_id, mois, etat FROM ent_rh_periode WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(periode)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (employeur, mois, etat) = p.ok_or_else(introuvable)?;
        if etat != "arretee" {
            return Err(conflit(
                "la période n'est pas arrêtée : arrêter les variables du mois avant de calculer la paie",
            ));
        }
        let (debut, fin) = bornes_mois(mois.year(), mois.month())?;
        let variables: Vec<LigneVariable> = sqlx::query_as(
            "SELECT v.salarie_id, r.code, r.origine, r.unite, v.quantite, v.source_type, v.source_id, v.mois_fait \
               FROM ent_rh_variable v \
               JOIN ent_rh_rubrique r ON r.etablissement_id = v.etablissement_id AND r.id = v.rubrique_id \
              WHERE v.etablissement_id = $1 AND v.periode_id = $2 AND v.etat = 'validee' \
              ORDER BY v.salarie_id, v.id",
        )
        .bind(etab)
        .bind(periode)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let jours_heures: BTreeMap<Uuid, NaiveDate> =
            sqlx::query_as::<_, (Uuid, NaiveDate)>(
                "SELECT h.id, h.le FROM ent_rh_heure h WHERE h.etablissement_id = $1 AND h.id IN \
                 (SELECT source_id FROM ent_rh_variable WHERE etablissement_id = $1 AND periode_id = $2 AND source_type = 'rh_heure')",
            )
            .bind(etab)
            .bind(periode)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?
            .into_iter()
            .collect();
        // Dates des absences en jours entiers à l'origine des variables de la période (élément de paie → [premier, dernier] jour).
        let dates_absences: BTreeMap<Uuid, (NaiveDate, NaiveDate)> =
            sqlx::query_as::<_, (Uuid, NaiveDate, NaiveDate)>(
                "SELECT e.id, (a.debut AT TIME ZONE 'Europe/Paris')::date, \
                        ((a.fin AT TIME ZONE 'Europe/Paris') - interval '1 second')::date \
                   FROM ent_absp_element_paie e JOIN ent_absp_absence a \
                     ON a.etablissement_id = e.etablissement_id AND a.id = e.absence_id \
                  WHERE e.etablissement_id = $1 AND e.unite = 'jour' AND e.id IN \
                    (SELECT source_id FROM ent_rh_variable WHERE etablissement_id = $1 AND periode_id = $2 AND source_type = 'absp_element')",
            )
            .bind(etab)
            .bind(periode)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?
            .into_iter()
            .map(|(id, du, au)| (id, (du, au)))
            .collect();
        let liaisons: BTreeMap<String, String> = sqlx::query_as::<_, (String, String)>(
            "SELECT nature_code, traitement FROM ent_paie_absence_liaison WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .collect();
        let regles: BTreeMap<String, (String, String)> = sqlx::query_as::<_, (String, String, String)>(
            "SELECT nature_code, methode_retenue, maintien FROM ent_paie_maintien_regle WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .map(|(n, m, t)| (n, (m, t)))
        .collect();
        let r = referentiel_a(&mut tx, etab, employeur, fin).await?;
        let salaries: BTreeMap<Uuid, String> = sqlx::query_as::<_, (Uuid, String)>(
            "SELECT id, matricule FROM ent_rh_salarie WHERE etablissement_id = $1 AND employeur_id = $2",
        )
        .bind(etab)
        .bind(employeur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .collect();

        // Ce qui reste retenu par (salarié, rubrique, mois d'origine) jusqu'à cette période : jamais négatif, sinon on rendrait une
        // somme qui n'a pas été retenue ici.
        let sur_rendus: BTreeSet<(Uuid, String, NaiveDate)> = sqlx::query_as::<_, (Uuid, String, NaiveDate)>(
            "SELECT v.salarie_id, replace(r.code, 'absp_regul_', 'absp_') AS code, v.mois_fait FROM ent_rh_variable v \
               JOIN ent_rh_rubrique r ON r.etablissement_id = v.etablissement_id AND r.id = v.rubrique_id \
               JOIN ent_rh_periode p ON p.etablissement_id = v.etablissement_id AND p.id = v.periode_id \
              WHERE v.etablissement_id = $1 AND p.employeur_id = $2 AND p.mois <= $3 AND v.etat = 'validee' \
                AND r.origine = 'absence' \
              GROUP BY v.salarie_id, replace(r.code, 'absp_regul_', 'absp_'), v.mois_fait HAVING sum(v.quantite) < 0",
        )
        .bind(etab)
        .bind(employeur)
        .bind(mois)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .collect();

        let mut blocages: Vec<String> = Vec::new();
        let mut a_retraiter: BTreeSet<String> = BTreeSet::new();
        let mut par_salarie: BTreeMap<Uuid, Cumul> = BTreeMap::new();
        let mut a_lier: BTreeSet<String> = BTreeSet::new();
        for (salarie, code, origine, unite, quantite, source_type, source_id, mois_fait) in
            &variables
        {
            if !salaries.contains_key(salarie) {
                return Err(refus("variable d'un salarié hors de l'employeur"));
            }
            let c = par_salarie.entry(*salarie).or_default();
            match origine.as_str() {
                "heure" if source_type == "rh_heure" => {
                    if *quantite <= 0 || quantite % 10 != 0 {
                        return Err(refus(
                            "heures négatives ou non entières au centième : à régulariser avant le calcul",
                        ));
                    }
                    let centi = quantite / 10;
                    if code == "rh_heure_supplementaire" {
                        let jour = source_id
                            .and_then(|i| jours_heures.get(&i))
                            .ok_or_else(|| refus("heure supplémentaire sans date"))?;
                        let sem = jour.iso_week();
                        *c.hs_par_semaine
                            .entry((sem.year(), sem.week()))
                            .or_default() += centi;
                    } else if code == "rh_heure_complementaire" {
                        c.hc_centiemes += centi;
                    } else {
                        return Err(refus("nature d'heure inconnue du calcul"));
                    }
                }
                "absence" => {
                    let nature = code
                        .strip_prefix("absp_")
                        .and_then(|x| x.strip_suffix("_h").or_else(|| x.strip_suffix("_j")))
                        .unwrap_or(code);
                    // Une régularisation du socle 15 suit le traitement et la règle de la nature qu'elle corrige.
                    let nature = nature.strip_prefix("regul_").unwrap_or(nature);
                    let Some(traitement) = liaisons.get(nature) else {
                        a_lier.insert(nature.to_string());
                        continue;
                    };
                    match traitement.as_str() {
                        // Salaire maintenu : ni retenue, ni rappel, ni complément (qui paierait deux fois).
                        "sans_retenue" => continue,
                        "conge" => {
                            a_retraiter.insert(nature.to_string());
                            continue;
                        }
                        _ => {}
                    }
                    if *quantite == 0 || quantite % 10 != 0 {
                        return Err(refus("absence nulle ou non entière au centième"));
                    }
                    let regle = regles.get(nature);
                    if let Some(r) = regle.filter(|r| r.1 != "aucun") {
                        if *quantite < 0 {
                            blocages.push(format!(
                                "salarié {} : régularisation négative de l'absence « {nature} » ({mois_fait}) à maintien de salaire : le complément déjà versé se corrige à la main (expert paie)",
                                salaries.get(salarie).map_or("", String::as_str)
                            ));
                            continue;
                        }
                        c.maintien.insert((r.1.clone(), *mois_fait));
                    }
                    if *quantite < 0
                        && sur_rendus.contains(&(
                            *salarie,
                            code.replace("absp_regul_", "absp_"),
                            *mois_fait,
                        ))
                    {
                        blocages.push(format!(
                            "salarié {} : régularisation négative de l'absence « {nature} » ({mois_fait}) supérieure à ce qui a été retenu : à vérifier",
                            salaries.get(salarie).map_or("", String::as_str)
                        ));
                        continue;
                    }
                    let methode = match regle
                        .and_then(|r| paie::absences::MethodeRetenue::depuis_code(&r.0))
                    {
                        Some(m) => m,
                        None if unite == "heure" => paie::absences::MethodeRetenue::HeuresReelles,
                        None => {
                            blocages.push(format!(
                                "nature « {nature} » comptée en jours : méthode de retenue à fixer (règles des absences)"
                            ));
                            continue;
                        }
                    };
                    // Jours non rémunérés du mois de paie : absence sans retenue maintenue (aucune règle de maintien).
                    if *quantite > 0 && *mois_fait == mois && regle.is_none_or(|r| r.1 == "aucun") {
                        if let Some((du, au)) = source_id.and_then(|i| dates_absences.get(&i)) {
                            let mut j = (*du).max(debut);
                            while j <= (*au).min(fin) {
                                c.jours_non_payes.insert(j);
                                let Some(s) = j.succ_opt() else { break };
                                j = s;
                            }
                        }
                    }
                    let (h, j) = if unite == "heure" {
                        (quantite.abs() / 10, 0)
                    } else {
                        (0, quantite.abs())
                    };
                    if *quantite < 0 {
                        c.rappels
                            .push((nature.to_string(), *mois_fait, methode, h, j));
                    } else {
                        c.absences
                            .push((traitement.clone(), methode, h, j, *mois_fait));
                    }
                }
                "prime" => {
                    ajouter_prime(
                        &mut c.primes,
                        if code == "indemnite" {
                            "prime_indemnite"
                        } else {
                            "prime_direction"
                        },
                        *quantite,
                    );
                }
                "retenue" => c.acomptes -= *quantite,
                "transport" => c.transport += *quantite,
                autre => {
                    blocages.push(format!(
                        "variable « {code} » ({autre}) sans traitement de paie connu"
                    ));
                }
            }
        }
        for n in a_lier {
            blocages.push(format!(
                "nature d'absence à lier à un traitement de paie : {n}"
            ));
        }
        for n in a_retraiter {
            blocages.push(format!(
                "nature d'absence liée à « congé », qui retiendrait le salaire sans verser d'indemnité : la relier à « sans_retenue » (congé payé) ou « non_remuneree » : {n}"
            ));
        }
        let a_des_heures = par_salarie
            .values()
            .any(|c| !c.hs_par_semaine.is_empty() || c.hc_centiemes > 0);
        let maj = if a_des_heures {
            match majorations_de(&r) {
                Ok(m) => Some(m),
                Err(l) => {
                    blocages.extend(l);
                    None
                }
            }
        } else {
            None
        };

        // Un salarié à deux contrats est écarté du calcul (RH12) : ses variables ne doivent pas bloquer les autres.
        for id in
            crate::paie_rh12::salaries_a_deux_contrats(&mut tx, etab, employeur, debut, fin).await?
        {
            par_salarie.remove(&id);
        }

        // Contrats qui finissent ce mois : le salarié entre au calcul même sans variable, son solde de tout compte est exigé.
        let deux = crate::paie_rh12::salaries_a_deux_contrats(&mut tx, etab, employeur, debut, fin)
            .await?;
        let sorties =
            crate::paie_rh_depart::sorties_du_mois(&mut tx, etab, employeur, debut, fin).await?;
        for (salarie, _, _) in &sorties {
            if !deux.contains(salarie) {
                par_salarie.entry(*salarie).or_default();
            }
        }
        // Heures supplémentaires déjà payées : une semaine à cheval sur deux mois ne recommence pas à la première tranche.
        let mut deja_payees: BTreeMap<(Uuid, (i32, u32)), i64> = BTreeMap::new();
        let anciennes: Vec<(Uuid, NaiveDate, i64)> = sqlx::query_as(
            "SELECT v.salarie_id, h.le, v.quantite FROM ent_rh_variable v \
               JOIN ent_rh_rubrique r ON r.etablissement_id = v.etablissement_id AND r.id = v.rubrique_id \
               JOIN ent_rh_periode p ON p.etablissement_id = v.etablissement_id AND p.id = v.periode_id \
               JOIN ent_rh_heure h ON h.etablissement_id = v.etablissement_id AND h.id = v.source_id \
              WHERE v.etablissement_id = $1 AND p.employeur_id = $2 AND p.mois < $3 AND h.le >= $3 - 62 AND v.etat = 'validee' \
                AND v.source_type = 'rh_heure' AND r.code = 'rh_heure_supplementaire'",
        )
        .bind(etab)
        .bind(employeur)
        .bind(mois)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (salarie, le, milli) in anciennes {
            let sem = le.iso_week();
            *deja_payees
                .entry((salarie, (sem.year(), sem.week())))
                .or_default() += milli / 10;
        }

        let mut corps = Vec::new();
        for (salarie, mut c) in par_salarie {
            let autre_que_absence = !c.hs_par_semaine.is_empty()
                || c.hc_centiemes > 0
                || !c.primes.is_empty()
                || !c.rappels.is_empty()
                || c.acomptes != 0
                || c.transport != 0;
            if c.absences.is_empty() && autre_que_absence {
                let matricule = salaries.get(&salarie).cloned().unwrap_or_default();
                if matches!(
                    charger(&mut tx, etab, salarie, &matricule, debut, fin).await?,
                    Ok(None)
                ) {
                    blocages.push(format!(
                        "salarié {matricule} : variables sans contrat ce mois-là (salarié parti ?) : les annuler et les régler hors de ScolIA"
                    ));
                    continue;
                }
            }
            // Une absence ne réduit le plafond que pour les jours où le contrat court (CSS art. R242-2).
            if !c.jours_non_payes.is_empty() {
                let contrats: Vec<(NaiveDate, Option<NaiveDate>)> = sqlx::query_as(
                    "SELECT du, COALESCE(fin_le, au) FROM ent_rh_contrat WHERE etablissement_id = $1 AND salarie_id = $2 \
                        AND etat IN ('signe', 'en_cours', 'rompu', 'termine')",
                )
                .bind(etab)
                .bind(salarie)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
                c.jours_non_payes.retain(|j| {
                    contrats
                        .iter()
                        .any(|(du, au)| du <= j && au.is_none_or(|a| *j <= a))
                });
            }
            let mut v = VariablesSalarie {
                salarie_id: salarie,
                jours_absence_non_payee: c.jours_non_payes.len() as u32,
                absences: Vec::new(),
                primes: c.primes,
                acomptes_centimes: c.acomptes,
                indemnites_non_soumises_centimes: c.transport,
                ..VariablesSalarie::default()
            };
            if !c.absences.is_empty() {
                let matricule = salaries.get(&salarie).cloned().unwrap_or_default();
                let contrat = match charger(&mut tx, etab, salarie, &matricule, debut, fin).await? {
                    Ok(Some(ch)) => {
                        if !c.maintien.is_empty() {
                            let genres: BTreeSet<&String> =
                                c.maintien.iter().map(|m| &m.0).collect();
                            let res: Result<i64, String> = if genres.len() > 1 {
                                Err(format!(
                                    "salarié {} : maintien légal et conventionnel mêlés dans le même mois, à régler d'abord",
                                    ch.matricule
                                ))
                            } else {
                                let mut total = Ok(0i64);
                                for (genre, mois_fait) in &c.maintien {
                                    let (d, f) = bornes_mois(mois_fait.year(), mois_fait.month())?;
                                    let origine = match charger(
                                        &mut tx, etab, salarie, &matricule, d, f,
                                    )
                                    .await?
                                    {
                                        Ok(Some(o)) => o,
                                        Ok(None) => {
                                            total = Err(format!(
                                                "salarié {matricule} : absence à maintien sans contrat au mois du fait ({mois_fait})"
                                            ));
                                            break;
                                        }
                                        Err(motif) => {
                                            total = Err(motif);
                                            break;
                                        }
                                    };
                                    match maintien_du_mois(
                                        &mut tx, etab, salarie, d, f, &origine, &r, genre,
                                    )
                                    .await?
                                    {
                                        Ok(m) => total = total.map(|t| t + m),
                                        Err(motif) => {
                                            total = Err(motif);
                                            break;
                                        }
                                    }
                                }
                                total
                            };
                            match res {
                                Ok(0) => {}
                                Ok(montant) => {
                                    ajouter_prime(&mut v.primes, "maintien_legal", montant)
                                }
                                Err(motif) => {
                                    blocages.push(motif);
                                    continue;
                                }
                            }
                        }
                        ch.entrees.contrat_heures_centiemes
                    }
                    Ok(None) => {
                        blocages.push("absence d'un salarié sans contrat ce mois-là".to_string());
                        continue;
                    }
                    Err(motif) => {
                        blocages.push(motif);
                        continue;
                    }
                };
                for (traitement, methode, h, j, mois_fait) in &c.absences {
                    let (ouvres, calendaires) =
                        paie::absences::jours_du_mois(mois_fait.year(), mois_fait.month())
                            .unwrap_or((1, 30));
                    let moisp = paie::absences::MoisPaie {
                        contrat_heures_centiemes: contrat,
                        jours_ouvres: ouvres,
                        jours_calendaires: calendaires,
                    };
                    v.absences.push(AbsenceVariable {
                        nature: traitement.clone(),
                        heures_centiemes: paie::absences::heures_equivalentes(
                            *methode, *h, *j, &moisp,
                        ),
                    });
                }
            }
            // Rappels : la retenue du mois d'origine est rendue, avec son salaire et son horaire (même formule que le moteur).
            for (nature, origine, methode, h, j) in &c.rappels {
                let matricule = salaries.get(&salarie).cloned().unwrap_or_default();
                let (d, f) = bornes_mois(origine.year(), origine.month())?;
                let entrees = match charger(&mut tx, etab, salarie, &matricule, d, f).await? {
                    Ok(Some(ch)) => ch.entrees,
                    Ok(None) => {
                        blocages.push(format!(
                            "salarié {matricule} : régularisation négative « {nature} » sans contrat au mois d'origine ({origine})"
                        ));
                        continue;
                    }
                    Err(motif) => {
                        blocages.push(motif);
                        continue;
                    }
                };
                let (ouvres, calendaires) =
                    paie::absences::jours_du_mois(origine.year(), origine.month())
                        .unwrap_or((1, 30));
                let moisp = paie::absences::MoisPaie {
                    contrat_heures_centiemes: entrees.contrat_heures_centiemes,
                    jours_ouvres: ouvres,
                    jours_calendaires: calendaires,
                };
                let heures = paie::absences::heures_equivalentes(*methode, *h, *j, &moisp);
                ajouter_prime(
                    &mut v.primes,
                    "rappel_absence",
                    paie::montant::rapport(
                        entrees.salaire_base_centimes,
                        heures,
                        entrees.contrat_heures_centiemes,
                    ),
                );
            }
            if let Some(m) = &maj {
                let (mut t1, mut t2) = (0, 0);
                for (semaine, heures) in &c.hs_par_semaine {
                    let avant = deja_payees.get(&(salarie, *semaine)).copied().unwrap_or(0);
                    let (a1, a2) = paie::majorations::repartir_hs_hebdo(&[avant + heures]);
                    let (b1, b2) = paie::majorations::repartir_hs_hebdo(&[avant]);
                    t1 += a1 - b1;
                    t2 += a2 - b2;
                }
                for (h, taux) in [(t1, m.hs1), (t2, m.hs2)] {
                    if h > 0 {
                        v.heures_supplementaires.push(HeuresVariable {
                            heures_centiemes: h,
                            majoration_pm: taux,
                        });
                    }
                }
                if c.hc_centiemes > 0 {
                    let matricule = salaries.get(&salarie).cloned().unwrap_or_default();
                    let contrat =
                        match charger(&mut tx, etab, salarie, &matricule, debut, fin).await? {
                            Ok(Some(ch)) => ch.entrees.contrat_heures_centiemes,
                            Ok(None) => return Err(refus(
                                "heures complémentaires pour un salarié sans contrat ce mois-là",
                            )),
                            Err(motif) => {
                                blocages.push(motif);
                                continue;
                            }
                        };
                    let (t1, t2) =
                        paie::majorations::repartir_hc(c.hc_centiemes, contrat, m.plafond_hc);
                    for (h, taux) in [(t1, m.hc1), (t2, m.hc2)] {
                        if h > 0 {
                            v.heures_complementaires.push(HeuresVariable {
                                heures_centiemes: h,
                                majoration_pm: taux,
                            });
                        }
                    }
                }
            }
            if let Some((_, _, fin_contrat)) = sorties.iter().find(|x| x.0 == salarie) {
                let matricule = salaries.get(&salarie).cloned().unwrap_or_default();
                let ch = match charger(&mut tx, etab, salarie, &matricule, debut, fin).await? {
                    Ok(Some(ch)) => ch,
                    Ok(None) => continue,
                    Err(motif) => {
                        blocages.push(motif);
                        continue;
                    }
                };
                match crate::paie_rh_depart::lignes_de_sortie(
                    &mut tx,
                    etab,
                    &ch,
                    *fin_contrat,
                    &v,
                    &r,
                    debut,
                )
                .await?
                {
                    Ok(lignes) => v.primes.extend(lignes),
                    Err(motif) => {
                        blocages.push(motif);
                        continue;
                    }
                }
            }
            corps.push(v);
        }
        tx.commit().await.map_err(db)?;
        Ok(Assemble {
            employeur,
            mois,
            corps,
            blocages,
        })
    }
}

struct Assemble {
    employeur: Uuid,
    mois: NaiveDate,
    corps: Vec<VariablesSalarie>,
    blocages: Vec<String>,
}

/// Maintien légal d'un mois pour un salarié : somme, sur les arrêts déclarés non annulés qui touchent le mois, du complément dû
/// par l'employeur (garanti moins les IJSS du mois). `Err(motif)` : de quoi débloquer le calcul (arrêt ou relevé d'IJSS manquant,
/// valeurs non validées, subrogation). **Subrogation : bloque** (traitement du bulletin À CONFIRMER par l'expert paie).
async fn maintien_du_mois(
    tx: &mut sqlx::PgConnection,
    etab: Uuid,
    salarie: Uuid,
    debut: NaiveDate,
    fin: NaiveDate,
    charge: &crate::paie_rh12::Charge,
    r: &paie::Referentiel,
    genre: &str,
) -> Result<Result<i64, String>, EntDbError> {
    let matricule = &charge.matricule;
    let (prefixe, libelle) = if genre == "conventionnel" {
        ("ccn_maintien", "conventionnel")
    } else {
        ("maintien_legal", "légal")
    };
    let Some(regle) = crate::paie_rh13a::regle_maintien_de(r, prefixe) else {
        return Ok(Err(format!(
            "salarié {matricule} : valeurs du maintien {libelle} non validées au référentiel ({prefixe}_*)"
        )));
    };
    // Tous les arrêts jusqu'à la fin du mois : une prolongation continue le même arrêt (pas de nouvelle carence), et le maintien
    // légal déjà accordé sur les douze mois précédents diminue les droits (art. D1226-4).
    let tous: Vec<(NaiveDate, NaiveDate, bool)> = sqlx::query_as(
        "SELECT du, au, professionnel FROM ent_paie_arret WHERE etablissement_id = $1 AND salarie_id = $2 \
            AND annule_le IS NULL AND du <= $3 ORDER BY du",
    )
    .bind(etab)
    .bind(salarie)
    .bind(fin)
    .fetch_all(&mut *tx)
    .await
    .map_err(db)?;
    let chaines = chainer_arrets(&tous);
    if !chaines.iter().any(|a| a.1 >= debut) {
        return Ok(Err(format!(
            "salarié {matricule} : absence à maintien (légal ou conventionnel) sans arrêt déclaré ce mois-là"
        )));
    }
    let ijss: Vec<(NaiveDate, NaiveDate, i64, bool)> = sqlx::query_as(
        "SELECT du, au, montant_centimes, subrogation FROM ent_paie_ijss WHERE etablissement_id = $1 AND salarie_id = $2 \
            AND du <= $4 AND au >= $3 ORDER BY du",
    )
    .bind(etab)
    .bind(salarie)
    .bind(debut)
    .bind(fin)
    .fetch_all(&mut *tx)
    .await
    .map_err(db)?;
    if ijss.is_empty() {
        return Ok(Err(format!(
            "salarié {matricule} : relevé d'IJSS à saisir pour ce mois d'arrêt (sinon le complément serait surévalué)"
        )));
    }
    if ijss.iter().any(|l| l.3) {
        return Ok(Err(format!(
            "salarié {matricule} : IJSS avec subrogation, traitement au bulletin À CONFIRMER par l'expert paie (pas encore calculé)"
        )));
    }
    let salaire_jour = paie::montant::rapport(charge.entrees.salaire_base_centimes, 1, 30);
    let mut total = 0i64;
    let anciennete = i64::from(charge.entrees.anciennete_annees);
    let duree = paie::absences::duree_periode(&regle, anciennete);
    let droits = droits_des_arrets(
        &chaines,
        debut,
        fin,
        regle.carence_jours,
        duree,
        // Les douze mois ne valent que pour le droit légal : la convention a ses règles.
        genre != "conventionnel" && anciennete >= regle.anciennete_min_annees,
    );
    for (a, b, deja_indemnises, a_indemniser) in droits {
        let mut ijss_mois = 0i64;
        for (idu, iau, montant, _) in &ijss {
            let (c, d) = (a.max(*idu), b.min(*iau));
            if d >= c {
                ijss_mois += paie::montant::rapport(
                    *montant,
                    (d - c).num_days() + 1,
                    (*iau - *idu).num_days() + 1,
                );
            }
        }
        let m = paie::absences::maintien_legal(
            &regle,
            anciennete,
            false,
            deja_indemnises,
            a_indemniser,
            salaire_jour,
            ijss_mois,
        );
        total += m.complement_centimes;
    }
    Ok(Ok(total))
}

/// Réunit les arrêts qui se suivent sans un jour entre eux (prolongations) ; l'origine est celle de l'arrêt initial.
/// Les arrêts sont fournis triés par date de début.
fn chainer_arrets(arrets: &[(NaiveDate, NaiveDate, bool)]) -> Vec<(NaiveDate, NaiveDate, bool)> {
    let mut chaines: Vec<(NaiveDate, NaiveDate, bool)> = Vec::new();
    for &(du, au, professionnel) in arrets {
        match chaines.last_mut() {
            Some(c) if c.2 == professionnel && c.1.succ_opt().is_some_and(|s| du <= s) => {
                c.1 = c.1.max(au)
            }
            _ => chaines.push((du, au, professionnel)),
        }
    }
    chaines
}

/// Pour chaque arrêt (prolongations réunies) qui touche le mois : (début et fin dans le mois, jours déjà indemnisés à compter,
/// jours à indemniser ce mois). La carence ne court qu'une fois par arrêt ; les jours indemnisés des arrêts précédents dans les
/// douze mois sont décomptés (art. D1226-4).
fn droits_des_arrets(
    chaines: &[(NaiveDate, NaiveDate, bool)],
    debut: NaiveDate,
    fin: NaiveDate,
    carence_jours: i64,
    duree: i64,
    douze_mois: bool,
) -> Vec<(NaiveDate, NaiveDate, i64, i64)> {
    let il_y_a_un_an = debut
        .checked_sub_months(chrono::Months::new(12))
        .unwrap_or(debut);
    let mut consommes = 0i64;
    let mut sortie = Vec::new();
    for &(du, au, professionnel) in chaines {
        let carence = if professionnel { 0 } else { carence_jours };
        // Jours indemnisés par cet arrêt : ils diminuent les droits des arrêts suivants, y compris du même mois.
        let indemnises = if douze_mois {
            let premier = du + chrono::Duration::days(carence);
            let dernier = au.min(premier + chrono::Duration::days((2 * duree - 1).max(0)));
            ((dernier - premier.max(il_y_a_un_an)).num_days() + 1).max(0)
        } else {
            0
        };
        if au < debut {
            consommes += indemnises;
            continue;
        }
        let (a, b) = (du.max(debut), au.min(fin));
        let jours_mois = (b - a).num_days() + 1;
        let jours_deja = (a - du).num_days().max(0);
        let carence_du_mois = (carence - jours_deja).clamp(0, jours_mois);
        sortie.push((
            a,
            b,
            consommes + (jours_deja - carence).max(0),
            jours_mois - carence_du_mois,
        ));
        consommes += indemnises;
    }
    sortie
}

#[cfg(test)]
mod tests_purs {
    use super::{chainer_arrets, droits_des_arrets};
    use chrono::NaiveDate;

    #[test]
    fn une_prolongation_est_le_meme_arret() {
        let d = |j| NaiveDate::from_ymd_opt(2026, 10, j).unwrap();
        assert_eq!(
            chainer_arrets(&[
                (d(1), d(5), false),
                (d(6), d(12), false),
                (d(20), d(22), false)
            ]),
            vec![(d(1), d(12), false), (d(20), d(22), false)]
        );
    }

    #[test]
    fn carence_une_fois_et_douze_mois() {
        let d = |m, j| NaiveDate::from_ymd_opt(2026, m, j).unwrap();
        // Arrêt du 28 septembre au 10 octobre : la carence (7 jours) est finie le 4 ; 6 jours indemnisables en octobre.
        assert_eq!(
            droits_des_arrets(
                &[(d(9, 28), d(10, 10), false)],
                d(10, 1),
                d(10, 31),
                7,
                30,
                true
            ),
            vec![(d(10, 1), d(10, 10), 0, 6)]
        );
        // Un arrêt de mars déjà indemnisé 13 jours : ils comptent ; le nouvel arrêt a sa carence.
        assert_eq!(
            droits_des_arrets(
                &[(d(3, 1), d(3, 20), false), (d(10, 1), d(10, 20), false)],
                d(10, 1),
                d(10, 31),
                7,
                30,
                true
            ),
            vec![(d(10, 1), d(10, 20), 13, 13)]
        );
        // Deux arrêts qui touchent le même mois : les jours indemnisés du premier (7 en septembre, 5 en octobre) comptent pour le second.
        assert_eq!(
            droits_des_arrets(
                &[(d(9, 17), d(10, 5), false), (d(10, 12), d(10, 31), false)],
                d(10, 1),
                d(10, 31),
                7,
                30,
                true
            ),
            vec![(d(10, 1), d(10, 5), 7, 5), (d(10, 12), d(10, 31), 12, 13)]
        );
    }
}
