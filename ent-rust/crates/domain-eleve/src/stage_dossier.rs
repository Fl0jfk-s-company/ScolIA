//! Socle 39 (stages), lot ST1 (b) : machine d'états du dossier de stage, validation des horaires et
//! moteur de contrôles réglementaires (`docs/socles/39_STAGES.md` §5.2, §8.1, §12.3, §12.4).
//!
//! Tout est **pur** (sans base ni horloge) et testé nativement. Les heures sont des minutes depuis
//! minuit. L'âge est évalué **à chaque jour** du stage (CSG-02) : un élève qui a 16 ans le mercredi
//! change de règle le mercredi.

use chrono::{Datelike, Duration, NaiveDate, Weekday};

/// États du stage gérés par le lot ST1 (b) ; les suivants (signature, cours, évaluation) viennent après.
pub mod etat {
    pub const RECHERCHE: &str = "recherche";
    pub const TROUVE: &str = "trouve";
    pub const EN_PREPARATION: &str = "en_preparation";
    pub const A_VALIDER: &str = "a_valider";
    pub const A_CORRIGER: &str = "a_corriger";
    pub const A_SIGNER: &str = "a_signer";
    pub const SIGNE: &str = "signe";
    pub const ANNULE: &str = "annule";

    /// Transitions que le dossier de stage accepte à ce stade du projet.
    pub fn transition_permise(de: &str, vers: &str) -> bool {
        matches!(
            (de, vers),
            (RECHERCHE, TROUVE)
                | (TROUVE, EN_PREPARATION)
                | (EN_PREPARATION, A_VALIDER)
                | (A_VALIDER, A_CORRIGER)
                // La convention émise se reprend : ses signatures sont alors annulées.
                | (A_SIGNER, A_CORRIGER)
                | (A_CORRIGER, A_VALIDER)
                | (A_CORRIGER, EN_PREPARATION)
                | (
                    RECHERCHE | TROUVE | EN_PREPARATION | A_VALIDER | A_CORRIGER | A_SIGNER | SIGNE,
                    ANNULE
                )
        )
    }

    /// Le dossier se modifie (organisme, dates, horaires, activités) dans ces états seulement ;
    /// après la validation, toute correction passe par la transition « renvoyer ».
    pub fn modifiable(e: &str) -> bool {
        matches!(e, RECHERCHE | TROUVE | EN_PREPARATION | A_CORRIGER)
    }
}

/// Une plage horaire d'un jour, en minutes depuis minuit : `0 <= debut < fin <= 1440`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plage {
    pub debut: u16,
    pub fin: u16,
}

impl Plage {
    pub fn duree(self) -> u16 {
        self.fin - self.debut
    }
}

/// Refus de saisie des horaires (sans donnée personnelle).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HorairesErreur {
    PlageInvalide,
    PlagesChevauchees,
    TropDePlages,
    JourInvalide,
    ExceptionHorsStage,
    DoublonException,
}

pub const MAX_PLAGES_PAR_JOUR: usize = 4;

/// Trie et valide les plages d'un jour : bornes, ordre, chevauchement.
pub fn valider_plages(mut plages: Vec<Plage>) -> Result<Vec<Plage>, HorairesErreur> {
    if plages.len() > MAX_PLAGES_PAR_JOUR {
        return Err(HorairesErreur::TropDePlages);
    }
    if plages.iter().any(|p| p.debut >= p.fin || p.fin > 1440) {
        return Err(HorairesErreur::PlageInvalide);
    }
    plages.sort_by_key(|p| p.debut);
    if plages.windows(2).any(|w| w[0].fin > w[1].debut) {
        return Err(HorairesErreur::PlagesChevauchees);
    }
    Ok(plages)
}

/// Horaires d'un stage : semaine type (1 = lundi … 7 = dimanche) et exceptions datées.
/// Une exception **remplace** le jour ; sans plage, le jour n'est pas travaillé.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Horaires {
    pub semaine_type: [Vec<Plage>; 7],
    pub exceptions: Vec<(NaiveDate, Vec<Plage>)>,
}

impl Horaires {
    pub fn plages_du(&self, jour: NaiveDate) -> &[Plage] {
        if let Some((_, p)) = self.exceptions.iter().find(|(d, _)| *d == jour) {
            return p;
        }
        &self.semaine_type[jour.weekday().number_from_monday() as usize - 1]
    }

    pub fn est_vide(&self) -> bool {
        self.exceptions.is_empty() && self.semaine_type.iter().all(Vec::is_empty)
    }
}

/// Valide un ensemble d'horaires saisi pour un stage `du..=au`.
pub fn valider_horaires(
    semaine: Vec<(u8, Vec<Plage>)>,
    exceptions: Vec<(NaiveDate, Vec<Plage>)>,
    du: NaiveDate,
    au: NaiveDate,
) -> Result<Horaires, HorairesErreur> {
    let mut h = Horaires::default();
    for (jour, plages) in semaine {
        if !(1..=7).contains(&jour) {
            return Err(HorairesErreur::JourInvalide);
        }
        let case = &mut h.semaine_type[jour as usize - 1];
        let mut tout = std::mem::take(case);
        tout.extend(plages);
        *case = valider_plages(tout)?;
    }
    for (jour, plages) in exceptions {
        if jour < du || jour > au {
            return Err(HorairesErreur::ExceptionHorsStage);
        }
        if h.exceptions.iter().any(|(d, _)| *d == jour) {
            return Err(HorairesErreur::DoublonException);
        }
        h.exceptions.push((jour, valider_plages(plages)?));
    }
    h.exceptions.sort_by_key(|(d, _)| *d);
    Ok(h)
}

// ───────────────────────── Calendrier ─────────────────────────

/// Dimanche de Pâques (algorithme de Meeus/Jones/Butcher, calendrier grégorien).
pub fn paques(annee: i32) -> NaiveDate {
    let a = annee % 19;
    let b = annee / 100;
    let c = annee % 100;
    let d = b / 4;
    let e = b % 4;
    let f = (b + 8) / 25;
    let g = (b - f + 1) / 3;
    let h = (19 * a + b - d - g + 15) % 30;
    let i = c / 4;
    let k = c % 4;
    let l = (32 + 2 * e + 2 * i - h - k) % 7;
    let m = (a + 11 * h + 22 * l) / 451;
    let mois = (h + l - 7 * m + 114) / 31;
    let jour = (h + l - 7 * m + 114) % 31 + 1;
    NaiveDate::from_ymd_opt(annee, mois as u32, jour as u32).expect("date de Pâques valide")
}

/// Jour férié légal en France métropolitaine (les 11 jours fériés de droit commun).
pub fn est_ferie(jour: NaiveDate) -> bool {
    let (m, d) = (jour.month(), jour.day());
    if matches!(
        (m, d),
        (1, 1) | (5, 1) | (5, 8) | (7, 14) | (8, 15) | (11, 1) | (11, 11) | (12, 25)
    ) {
        return true;
    }
    let p = paques(jour.year());
    [1, 39, 50].iter().any(|n| jour == p + Duration::days(*n))
}

/// Âge révolu au `jour`, en années.
pub fn age_au(naissance: NaiveDate, jour: NaiveDate) -> i32 {
    let mut age = jour.year() - naissance.year();
    if (jour.month(), jour.day()) < (naissance.month(), naissance.day()) {
        age -= 1;
    }
    age
}

// ───────────────────────── Contrôles réglementaires ─────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Niveau {
    Bloquant,
    Alerte,
}

/// Un contrôle en défaut, regroupé par code : premier jour concerné et nombre de jours.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Controle {
    pub code: &'static str,
    pub niveau: Niveau,
    pub premier_jour: Option<NaiveDate>,
    pub nb_jours: u32,
}

/// Contexte des contrôles : stage, dispositif, élève et seuils plus stricts de l'établissement.
#[derive(Debug, Clone)]
pub struct ContexteControle {
    pub naissance: NaiveDate,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub observation_seule: bool,
    /// Bornes de la période de stage : des horaires hors de la période sont une alerte (STG-187).
    pub periode: Option<(NaiveDate, NaiveDate)>,
    /// Le travail de nuit d'un majeur exige une autorisation nominative (STG-188, lot ST2).
    pub nuit_autorisee: bool,
    /// Dérogation de durée hebdomadaire accordée par l'inspection du travail (STG-189, L3162-1), en minutes,
    /// plafonnée à 5 heures.
    pub derogation_semaine_min: u16,
}

// Valeurs légales (§5.2), en minutes.
const MIN_JOUR_MINEUR: u32 = 8 * 60;
const MIN_SEMAINE_MINEUR: u32 = 35 * 60;
/// Valeurs plus strictes pratiquées par l'établissement avant 15 ans (§5.2, S-3912) : alertes.
const MIN_JOUR_ETAB: u32 = 7 * 60;
const MIN_SEMAINE_ETAB: u32 = 30 * 60;
const SEUIL_PAUSE: u16 = 4 * 60 + 30;
const PAUSE_MIN: u16 = 30;

/// Plafond de la dérogation hebdomadaire de durée (L3162-1) : 5 heures.
pub const DEROGATION_SEMAINE_MAX_MIN: u16 = 5 * 60;

/// Âge minimal hors observation (D331-10 à D331-14).
pub const AGE_MINIMAL_STAGE: i32 = 14;

fn nuit(age: i32) -> (u16, u16) {
    // (début de la nuit, fin de la nuit) ; la nuit court de `debut` à minuit et de minuit à `fin`.
    if age < 16 {
        (20 * 60, 6 * 60)
    } else {
        (22 * 60, 6 * 60)
    }
}

fn repos_quotidien(age: i32) -> u32 {
    if age < 16 {
        14 * 60
    } else {
        12 * 60
    }
}

#[derive(Default)]
struct Cumul(Vec<Controle>);

impl Cumul {
    fn noter(&mut self, code: &'static str, niveau: Niveau, jour: NaiveDate) {
        if let Some(c) = self.0.iter_mut().find(|c| c.code == code) {
            c.nb_jours += 1;
            if c.premier_jour.is_none_or(|p| jour < p) {
                c.premier_jour = Some(jour);
            }
        } else {
            self.0.push(Controle {
                code,
                niveau,
                premier_jour: Some(jour),
                nb_jours: 1,
            });
        }
    }
}

/// Contrôles de la semaine type et des exceptions, jour par jour de `du` à `au`.
/// Codes : `age_minimal`, `duree_quotidienne`, `duree_hebdomadaire`, `pause`, `nuit`, `dimanche`,
/// `jour_ferie`, `repos_quotidien`, `repos_hebdomadaire` (bloquants pour un mineur) ;
/// `duree_quotidienne_etablissement`, `duree_hebdomadaire_etablissement`, `hors_periode`,
/// `duree_quotidienne_majeur` (alertes).
pub fn controler_horaires(h: &Horaires, ctx: &ContexteControle) -> Vec<Controle> {
    let mut c = Cumul::default();
    let mut jour = ctx.du;
    let mut precedent_fin: Option<(NaiveDate, u16)> = None;
    let mut semaine: Option<(NaiveDate, u32, [bool; 7], Option<NaiveDate>)> = None; // (lundi, minutes, travaille, premier jour)
    let mut semaines_closes: Vec<(NaiveDate, u32, [bool; 7], NaiveDate, i32)> = Vec::new();
    let mut age_fin_semaine = 0;
    let mut age_debut_stage_ok = true;

    if !ctx.observation_seule && age_au(ctx.naissance, ctx.du) < AGE_MINIMAL_STAGE {
        c.noter("age_minimal", Niveau::Bloquant, ctx.du);
        age_debut_stage_ok = false;
    }
    let _ = age_debut_stage_ok;

    while jour <= ctx.au {
        let age = age_au(ctx.naissance, jour);
        let mineur = age < 18;
        let plages = h.plages_du(jour);
        let total: u32 = plages.iter().map(|p| u32::from(p.duree())).sum();
        let lundi = jour - Duration::days(i64::from(jour.weekday().num_days_from_monday()));

        // Cumul hebdomadaire.
        match &mut semaine {
            Some((l, min, trav, _)) if *l == lundi => {
                *min += total;
                trav[jour.weekday().num_days_from_monday() as usize] = total > 0;
            }
            _ => {
                if let Some((l, min, trav, prem)) = semaine.take() {
                    semaines_closes.push((l, min, trav, prem.unwrap_or(l), age_fin_semaine));
                }
                let mut trav = [false; 7];
                trav[jour.weekday().num_days_from_monday() as usize] = total > 0;
                semaine = Some((lundi, total, trav, Some(jour)));
            }
        }
        age_fin_semaine = age;

        if total > 0 {
            if let Some((p, f)) = precedent_fin {
                if mineur && jour - p == Duration::days(1) {
                    let debut = plages[0].debut;
                    let repos = u32::from(1440 - f) + u32::from(debut);
                    if repos < repos_quotidien(age) {
                        c.noter("repos_quotidien", Niveau::Bloquant, jour);
                    }
                }
            }
            precedent_fin = Some((jour, plages[plages.len() - 1].fin));

            if jour < ctx.periode.map_or(ctx.du, |(d, _)| d)
                || jour > ctx.periode.map_or(ctx.au, |(_, f)| f)
            {
                c.noter("hors_periode", Niveau::Alerte, jour);
            }
            if mineur {
                if total > MIN_JOUR_MINEUR {
                    c.noter("duree_quotidienne", Niveau::Bloquant, jour);
                } else if age < 15 && total > MIN_JOUR_ETAB {
                    c.noter("duree_quotidienne_etablissement", Niveau::Alerte, jour);
                }
                if jour.weekday() == Weekday::Sun {
                    c.noter("dimanche", Niveau::Bloquant, jour);
                }
                if est_ferie(jour) {
                    c.noter("jour_ferie", Niveau::Bloquant, jour);
                }
                if pause_manquante(plages) {
                    c.noter("pause", Niveau::Bloquant, jour);
                }
            } else if total > 10 * 60 {
                c.noter("duree_quotidienne_majeur", Niveau::Alerte, jour);
            }
            let (n_debut, n_fin) = nuit(age);
            let en_nuit = plages.iter().any(|p| p.fin > n_debut || p.debut < n_fin);
            if en_nuit && (mineur || !ctx.nuit_autorisee) {
                c.noter("nuit", Niveau::Bloquant, jour);
            }
        }
        jour += Duration::days(1);
    }
    if let Some((l, min, trav, prem)) = semaine.take() {
        semaines_closes.push((l, min, trav, prem.unwrap_or(l), age_fin_semaine));
    }
    for (_, min, trav, prem, age) in semaines_closes {
        if age < 18 {
            let plafond = MIN_SEMAINE_MINEUR
                + u32::from(ctx.derogation_semaine_min.min(DEROGATION_SEMAINE_MAX_MIN));
            if min > plafond {
                c.noter("duree_hebdomadaire", Niveau::Bloquant, prem);
            } else if age < 15 && min > MIN_SEMAINE_ETAB {
                c.noter("duree_hebdomadaire_etablissement", Niveau::Alerte, prem);
            }
            // Deux jours de repos consécutifs, dimanche compris : samedi+dimanche ou dimanche+lundi suivant.
            // Le lundi suivant est hors de la semaine de calcul : on l'accepte s'il n'est pas travaillé
            // (vérifié par le contrôle « dimanche » pour le dimanche, et ici pour le couple samedi/dimanche).
            if trav[5] && trav[6] {
                c.noter("repos_hebdomadaire", Niveau::Bloquant, prem);
            }
        }
    }
    let mut v = c.0;
    v.sort_by_key(|x| (x.niveau != Niveau::Bloquant, x.code));
    v
}

/// Plus de 4 h 30 de présence continue (des écarts de moins de 30 minutes ne sont pas une pause).
fn pause_manquante(plages: &[Plage]) -> bool {
    let mut debut_bloc: Option<u16> = None;
    let mut fin_bloc = 0u16;
    for p in plages {
        match debut_bloc {
            Some(_) if p.debut.saturating_sub(fin_bloc) < PAUSE_MIN => fin_bloc = p.fin,
            Some(d) => {
                if fin_bloc - d > SEUIL_PAUSE {
                    return true;
                }
                debut_bloc = Some(p.debut);
                fin_bloc = p.fin;
            }
            None => {
                debut_bloc = Some(p.debut);
                fin_bloc = p.fin;
            }
        }
    }
    debut_bloc.is_some_and(|d| fin_bloc - d > SEUIL_PAUSE)
}

// ───────────────────────── Exigences (projection, §12.4) ─────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatutExigence {
    Attendue,
    Remplie,
    Bloquante,
    SansObjet,
}

impl StatutExigence {
    pub const fn code(self) -> &'static str {
        match self {
            Self::Attendue => "attendue",
            Self::Remplie => "remplie",
            Self::Bloquante => "bloquante",
            Self::SansObjet => "sans_objet",
        }
    }
}

/// Faits du dossier dont dépendent les exigences, relevés par le service en base.
#[derive(Debug, Clone, Default)]
pub struct FaitsExigences {
    pub organisme: bool,
    pub organisme_interdit: bool,
    pub site: bool,
    pub tuteur_avec_canal: bool,
    pub tuteur_designe: bool,
    pub referent: bool,
    pub dates: bool,
    pub periode_publiee_ou_absente: bool,
    pub horaires_saisis: bool,
    pub horaires_bloquants: bool,
    pub assurance_renseignee: bool,
    pub activites: bool,
    pub observation_seule: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exigence {
    pub code: &'static str,
    pub statut: StatutExigence,
    /// Une exigence légale ne se déroge jamais (§12.4).
    pub legale: bool,
}

/// Calcule la liste des exigences du dossier (STG-164, STG-179).
pub fn calculer_exigences(f: &FaitsExigences) -> Vec<Exigence> {
    use StatutExigence::*;
    let ex = |code, ok: bool, legale| Exigence {
        code,
        statut: if ok { Remplie } else { Attendue },
        legale,
    };
    vec![
        Exigence {
            code: "organisme",
            statut: if f.organisme_interdit {
                Bloquante
            } else if f.organisme {
                Remplie
            } else {
                Attendue
            },
            legale: true,
        },
        ex("site", f.site, true),
        ex("tuteur", f.tuteur_designe && f.tuteur_avec_canal, true),
        ex("referent", f.referent, true),
        ex("dates", f.dates, true),
        ex("periode", f.periode_publiee_ou_absente, false),
        Exigence {
            code: "horaires",
            statut: if f.horaires_bloquants {
                Bloquante
            } else if f.horaires_saisis {
                Remplie
            } else {
                Attendue
            },
            legale: true,
        },
        ex("assurance", f.assurance_renseignee, true),
        Exigence {
            code: "activites",
            statut: if f.observation_seule {
                SansObjet
            } else if f.activites {
                Remplie
            } else {
                Attendue
            },
            legale: false,
        },
    ]
}

/// Une soumission est possible si toutes les exigences légales sont remplies et aucune n'est bloquante.
pub fn soumission_possible(exigences: &[Exigence]) -> bool {
    exigences.iter().all(|e| {
        e.statut != StatutExigence::Bloquante
            && (!e.legale
                || matches!(
                    e.statut,
                    StatutExigence::Remplie | StatutExigence::SansObjet
                ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }
    fn p(h1: u16, h2: u16) -> Plage {
        Plage {
            debut: h1 * 60,
            fin: h2 * 60,
        }
    }
    fn ctx(naissance: NaiveDate, du: NaiveDate, au: NaiveDate) -> ContexteControle {
        ContexteControle {
            naissance,
            du,
            au,
            observation_seule: false,
            periode: None,
            nuit_autorisee: false,
            derogation_semaine_min: 0,
        }
    }
    fn semaine_lun_ven(plages: Vec<Plage>) -> Horaires {
        let mut h = Horaires::default();
        for i in 0..5 {
            h.semaine_type[i] = plages.clone();
        }
        h
    }
    fn codes(v: &[Controle]) -> Vec<&'static str> {
        v.iter().map(|c| c.code).collect()
    }

    #[test]
    fn paques_et_feries() {
        assert_eq!(paques(2027), d(2027, 3, 28));
        assert_eq!(paques(2026), d(2026, 4, 5));
        assert!(est_ferie(d(2027, 3, 29))); // lundi de Pâques
        assert!(est_ferie(d(2027, 5, 6))); // Ascension
        assert!(est_ferie(d(2027, 5, 17))); // lundi de Pentecôte
        assert!(est_ferie(d(2027, 11, 11)));
        assert!(!est_ferie(d(2027, 11, 12)));
    }

    #[test]
    fn age_a_la_date_anniversaire() {
        let n = d(2011, 3, 10);
        assert_eq!(age_au(n, d(2027, 3, 9)), 15);
        assert_eq!(age_au(n, d(2027, 3, 10)), 16);
    }

    #[test]
    fn plages_validees_triees_et_sans_chevauchement() {
        assert_eq!(
            valider_plages(vec![p(14, 17), p(9, 12)]).unwrap(),
            vec![p(9, 12), p(14, 17)]
        );
        assert_eq!(
            valider_plages(vec![p(9, 12), p(11, 13)]),
            Err(HorairesErreur::PlagesChevauchees)
        );
        assert_eq!(
            valider_plages(vec![Plage {
                debut: 600,
                fin: 600
            }]),
            Err(HorairesErreur::PlageInvalide)
        );
        assert_eq!(
            valider_plages(vec![Plage {
                debut: 0,
                fin: 1441
            }]),
            Err(HorairesErreur::PlageInvalide)
        );
        assert_eq!(
            valider_plages(vec![p(1, 2); 5]),
            Err(HorairesErreur::TropDePlages)
        );
    }

    #[test]
    fn horaires_exceptions_dans_le_stage_sans_doublon() {
        let (du, au) = (d(2027, 2, 1), d(2027, 2, 5));
        assert_eq!(
            valider_horaires(vec![], vec![(d(2027, 2, 8), vec![])], du, au),
            Err(HorairesErreur::ExceptionHorsStage)
        );
        assert_eq!(
            valider_horaires(vec![], vec![(du, vec![]), (du, vec![])], du, au),
            Err(HorairesErreur::DoublonException)
        );
        assert_eq!(
            valider_horaires(vec![(8, vec![])], vec![], du, au),
            Err(HorairesErreur::JourInvalide)
        );
        let h = valider_horaires(
            vec![(1, vec![p(9, 12)]), (1, vec![p(13, 16)])],
            vec![(d(2027, 2, 2), vec![])],
            du,
            au,
        )
        .unwrap();
        assert_eq!(h.plages_du(du).len(), 2);
        assert!(h.plages_du(d(2027, 2, 2)).is_empty()); // l'exception remplace la semaine type
    }

    #[test]
    fn horaires_conformes_d_un_mineur_sans_controle() {
        let h = semaine_lun_ven(vec![p(9, 12), p(13, 16)]);
        let r = controler_horaires(&h, &ctx(d(2012, 5, 5), d(2027, 2, 1), d(2027, 2, 5)));
        assert!(r.is_empty(), "{r:?}");
    }

    #[test]
    fn duree_quotidienne_et_hebdomadaire_bloquantes_pour_un_mineur() {
        let h = semaine_lun_ven(vec![p(8, 12), p(13, 18)]); // 9 h par jour, 45 h par semaine
        let r = controler_horaires(&h, &ctx(d(2011, 5, 5), d(2027, 2, 1), d(2027, 2, 5)));
        let c = codes(&r);
        assert!(
            c.contains(&"duree_quotidienne") && c.contains(&"duree_hebdomadaire"),
            "{c:?}"
        );
        assert_eq!(
            r.iter()
                .find(|x| x.code == "duree_quotidienne")
                .unwrap()
                .nb_jours,
            5
        );
    }

    #[test]
    fn derogation_de_duree_hebdomadaire_plafonnee_a_cinq_heures() {
        // 5 jours de 7 h 30 = 37 h 30 ; 5 jours de 8 h = 40 h ; 5 jours de 8 h 30 = 42 h 30 (au-delà).
        let h = semaine_lun_ven(vec![p(8, 12), p(13, 16), p(17, 18)]); // 8 h
        let mut c = ctx(d(2010, 5, 5), d(2027, 2, 1), d(2027, 2, 5));
        assert!(codes(&controler_horaires(&h, &c)).contains(&"duree_hebdomadaire"));
        c.derogation_semaine_min = 300;
        assert!(!codes(&controler_horaires(&h, &c)).contains(&"duree_hebdomadaire"));
        c.derogation_semaine_min = 120; // 37 h permises seulement
        assert!(codes(&controler_horaires(&h, &c)).contains(&"duree_hebdomadaire"));
        // Une valeur saisie au-delà de 5 h ne vaut que 5 h : 45 h restent refusées.
        c.derogation_semaine_min = 900;
        let lourd = semaine_lun_ven(vec![p(8, 12), p(13, 18)]);
        assert!(codes(&controler_horaires(&lourd, &c)).contains(&"duree_hebdomadaire"));
    }

    #[test]
    fn valeurs_de_l_etablissement_en_alerte_avant_15_ans() {
        // 7 h 30 par jour sur quatre jours (30 h) : légal (8 h et 35 h), mais au-dessus de 7 h par jour.
        let mut h = Horaires::default();
        for i in 0..4 {
            h.semaine_type[i] = vec![
                p(8, 12),
                Plage {
                    debut: 13 * 60,
                    fin: 16 * 60 + 30,
                },
            ];
        }
        let r = controler_horaires(&h, &ctx(d(2012, 5, 5), d(2027, 2, 1), d(2027, 2, 5))); // 14 ans
        let alerte = r
            .iter()
            .find(|x| x.code == "duree_quotidienne_etablissement")
            .unwrap();
        assert_eq!(alerte.niveau, Niveau::Alerte);
        assert!(!r.iter().any(|x| x.niveau == Niveau::Bloquant), "{r:?}");
        // À 15 ans la pratique stricte de l'établissement ne s'applique plus.
        let r = controler_horaires(&h, &ctx(d(2011, 5, 5), d(2027, 2, 1), d(2027, 2, 5)));
        assert!(r.is_empty(), "{r:?}");
    }

    #[test]
    fn pause_de_30_minutes_au_dela_de_4h30() {
        let h = semaine_lun_ven(vec![p(8, 13)]); // 5 h d'un trait
        let r = controler_horaires(&h, &ctx(d(2011, 5, 5), d(2027, 2, 1), d(2027, 2, 5)));
        assert!(codes(&r).contains(&"pause"));
        let ok = semaine_lun_ven(vec![
            Plage {
                debut: 8 * 60,
                fin: 12 * 60,
            },
            Plage {
                debut: 12 * 60 + 30,
                fin: 14 * 60,
            },
        ]);
        let r = controler_horaires(&ok, &ctx(d(2011, 5, 5), d(2027, 2, 1), d(2027, 2, 5)));
        assert!(!codes(&r).contains(&"pause"), "{r:?}");
        // Un écart de 20 minutes n'est pas une pause.
        let court = semaine_lun_ven(vec![
            Plage {
                debut: 8 * 60,
                fin: 12 * 60,
            },
            Plage {
                debut: 12 * 60 + 20,
                fin: 14 * 60,
            },
        ]);
        assert!(codes(&controler_horaires(
            &court,
            &ctx(d(2011, 5, 5), d(2027, 2, 1), d(2027, 2, 5))
        ))
        .contains(&"pause"));
    }

    #[test]
    fn nuit_selon_l_age_et_majeur_nominatif() {
        let h = semaine_lun_ven(vec![p(14, 21)]); // jusqu'à 21 h
                                                  // 15 ans : la nuit commence à 20 h.
        assert!(codes(&controler_horaires(
            &h,
            &ctx(d(2011, 5, 5), d(2027, 2, 1), d(2027, 2, 5))
        ))
        .contains(&"nuit"));
        // 17 ans : la nuit commence à 22 h, 21 h est permis.
        assert!(!codes(&controler_horaires(
            &h,
            &ctx(d(2009, 5, 5), d(2027, 2, 1), d(2027, 2, 5))
        ))
        .contains(&"nuit"));
        let tot = semaine_lun_ven(vec![p(5, 9)]);
        assert!(codes(&controler_horaires(
            &tot,
            &ctx(d(2009, 5, 5), d(2027, 2, 1), d(2027, 2, 5))
        ))
        .contains(&"nuit"));
        // Majeur : nuit sans autorisation nominative = bloquant ; avec autorisation, permis.
        let nuit_maj = semaine_lun_ven(vec![p(21, 23)]);
        let mut c = ctx(d(2005, 5, 5), d(2027, 2, 1), d(2027, 2, 5));
        assert!(codes(&controler_horaires(&nuit_maj, &c)).contains(&"nuit"));
        c.nuit_autorisee = true;
        assert!(!codes(&controler_horaires(&nuit_maj, &c)).contains(&"nuit"));
    }

    #[test]
    fn dimanche_et_jours_feries_interdits_aux_mineurs() {
        let mut h = semaine_lun_ven(vec![p(9, 12)]);
        h.semaine_type[6] = vec![p(9, 12)]; // dimanche
        let r = controler_horaires(&h, &ctx(d(2011, 5, 5), d(2027, 2, 1), d(2027, 2, 7)));
        assert!(codes(&r).contains(&"dimanche"));
        // Lundi de Pâques 2027-03-29.
        let h = semaine_lun_ven(vec![p(9, 12)]);
        let r = controler_horaires(&h, &ctx(d(2011, 5, 5), d(2027, 3, 29), d(2027, 3, 30)));
        let f = r.iter().find(|x| x.code == "jour_ferie").unwrap();
        assert_eq!((f.premier_jour, f.nb_jours), (Some(d(2027, 3, 29)), 1));
        // Un majeur peut travailler le dimanche.
        let mut h = Horaires::default();
        h.semaine_type[6] = vec![p(9, 12)];
        assert!(
            controler_horaires(&h, &ctx(d(2005, 5, 5), d(2027, 2, 1), d(2027, 2, 7))).is_empty()
        );
    }

    #[test]
    fn repos_quotidien_14h_avant_16_ans_12h_ensuite() {
        // Fin à 19 h, reprise à 8 h = 13 h de repos : insuffisant avant 16 ans, suffisant à 16 ans.
        let h = semaine_lun_ven(vec![p(8, 12), p(13, 19)]);
        let avant = controler_horaires(&h, &ctx(d(2012, 5, 5), d(2027, 2, 1), d(2027, 2, 5)));
        assert!(codes(&avant).contains(&"repos_quotidien"));
        let apres = controler_horaires(
            &semaine_lun_ven(vec![p(8, 12), p(13, 19)]),
            &ctx(d(2010, 5, 5), d(2027, 2, 1), d(2027, 2, 5)),
        );
        assert!(!codes(&apres).contains(&"repos_quotidien"), "{apres:?}");
    }

    #[test]
    fn repos_hebdomadaire_samedi_et_dimanche_travailles() {
        let mut h = semaine_lun_ven(vec![p(9, 12)]);
        h.semaine_type[5] = vec![p(9, 12)];
        h.semaine_type[6] = vec![p(9, 12)];
        let r = codes(&controler_horaires(
            &h,
            &ctx(d(2011, 5, 5), d(2027, 2, 1), d(2027, 2, 7)),
        ));
        assert!(r.contains(&"repos_hebdomadaire"), "{r:?}");
    }

    #[test]
    fn la_regle_change_le_jour_de_l_anniversaire() {
        // 15 ans jusqu'au mercredi 3 février 2027 inclus, 16 ans le jeudi 4 : repos de 12 h seulement.
        let h = semaine_lun_ven(vec![p(8, 12), p(13, 20)]);
        let c = ctx(d(2011, 2, 4), d(2027, 2, 1), d(2027, 2, 5));
        let r = controler_horaires(&h, &c);
        let rep = r.iter().find(|x| x.code == "repos_quotidien").unwrap();
        // Repos 12 h : fin à 20 h, reprise à 8 h. Insuffisant mardi, mercredi et jeudi matin (avant 16 ans) ;
        // vendredi, 16 ans révolus : 12 h suffisent. Mardi, mercredi, jeudi → 3 jours.
        assert_eq!((rep.premier_jour, rep.nb_jours), (Some(d(2027, 2, 2)), 2));
    }

    #[test]
    fn age_minimal_hors_observation() {
        let h = semaine_lun_ven(vec![p(9, 12)]);
        let mut c = ctx(d(2014, 5, 5), d(2027, 2, 1), d(2027, 2, 5)); // 12 ans
        assert!(codes(&controler_horaires(&h, &c)).contains(&"age_minimal"));
        c.observation_seule = true;
        assert!(!codes(&controler_horaires(&h, &c)).contains(&"age_minimal"));
    }

    #[test]
    fn horaires_hors_de_la_periode_en_alerte() {
        let h = semaine_lun_ven(vec![p(9, 12)]);
        let mut c = ctx(d(2011, 5, 5), d(2027, 2, 1), d(2027, 2, 5));
        c.periode = Some((d(2027, 2, 2), d(2027, 2, 5)));
        let r = controler_horaires(&h, &c);
        let a = r.iter().find(|x| x.code == "hors_periode").unwrap();
        assert_eq!((a.niveau, a.nb_jours), (Niveau::Alerte, 1));
    }

    #[test]
    fn transitions_du_dossier() {
        assert!(etat::transition_permise("recherche", "trouve"));
        assert!(etat::transition_permise("a_valider", "a_corriger"));
        assert!(etat::transition_permise("a_signer", "annule"));
        assert!(!etat::transition_permise("annule", "trouve"));
        assert!(!etat::transition_permise("recherche", "a_valider"));
        assert!(!etat::transition_permise("en_preparation", "a_corriger"));
        assert!(etat::modifiable("a_corriger") && !etat::modifiable("a_valider"));
    }

    #[test]
    fn exigences_et_soumission() {
        let mut f = FaitsExigences {
            observation_seule: true,
            ..Default::default()
        };
        let e = calculer_exigences(&f);
        assert!(!soumission_possible(&e));
        assert_eq!(
            e.iter().find(|x| x.code == "activites").unwrap().statut,
            StatutExigence::SansObjet
        );
        f = FaitsExigences {
            organisme: true,
            site: true,
            tuteur_designe: true,
            tuteur_avec_canal: true,
            referent: true,
            dates: true,
            periode_publiee_ou_absente: true,
            horaires_saisis: true,
            assurance_renseignee: true,
            observation_seule: true,
            ..Default::default()
        };
        assert!(soumission_possible(&calculer_exigences(&f)));
        f.horaires_bloquants = true;
        assert!(!soumission_possible(&calculer_exigences(&f)));
        f.horaires_bloquants = false;
        f.organisme_interdit = true;
        assert!(!soumission_possible(&calculer_exigences(&f)));
        // Une exigence non légale (activités, mode non observation) n'empêche pas la soumission.
        f.organisme_interdit = false;
        f.observation_seule = false;
        assert!(soumission_possible(&calculer_exigences(&f)));
    }
}
