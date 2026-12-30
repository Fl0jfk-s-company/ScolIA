//! Socle 39 (stages), lot ST2 : **contrôles réglementaires complets** (`docs/socles/39_STAGES.md` §5.2,
//! §19.1, §19.7, §19.14, §32.2). Complète [`crate::stage_dossier`] (horaires, nuit, repos) sans le refaire :
//! travaux réglementés et dérogations, aptitude (avis oui / non / à revoir, **sans donnée médicale**),
//! habilitation électrique, gratification, plafond de six mois, quotas, indicateur de risque.
//!
//! Tout est **pur** (sans base ni horloge). Les valeurs légales sont des règles **versionnées**
//! ([`REGLES`]) : un changement de texte ajoute une version datée, on ne réécrit pas l'ancienne. Le minimum horaire de
//! gratification, revu chaque 1er janvier, vient de la base (`ref_stage_gratification`, `ent_stage_gratification`).

use chrono::{Datelike, Duration, Months, NaiveDate};

use crate::stage_dossier::{age_au, Controle, Exigence, Horaires, Niveau, StatutExigence};

/// Une version datée des seuils réglementaires (et des défauts d'alerte).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReglesStage {
    pub depuis: (i32, u32, u32),
    /// D124-6 : 7 heures de présence, consécutives ou non, valent un jour.
    pub minutes_par_jour: u32,
    /// L124-6 : gratification au-delà de deux mois (44 jours de 7 h) dans un même organisme sur l'année.
    pub gratification_jours: u32,
    /// Défaut d'alerte avant le seuil (réglage de bon sens, jamais un droit de dépasser).
    pub gratification_alerte_jours: u32,
    /// L124-5 : six mois (6 × 22 jours) au plus par année dans un même organisme.
    pub plafond_jours: u32,
    /// R4153-40 : travaux réglementés par dérogation à partir de 15 ans.
    pub age_travaux_reglementes: i32,
    /// R4153-41 : durée de validité d'une dérogation déclarée, en mois.
    pub derogation_mois: u32,
    /// Avis médical d'aptitude annuel.
    pub aptitude_mois: u32,
}

const BASE: ReglesStage = ReglesStage {
    depuis: (2015, 9, 1),
    minutes_par_jour: 7 * 60,
    gratification_jours: 44,
    gratification_alerte_jours: 35,
    plafond_jours: 6 * 22,
    age_travaux_reglementes: 15,
    derogation_mois: 36,
    aptitude_mois: 12,
};

/// Versions, de la plus ancienne à la plus récente.
pub const REGLES: &[ReglesStage] = &[BASE];

/// La version applicable au `jour` (la plus ancienne avant la première date).
pub fn regles_au(jour: NaiveDate) -> &'static ReglesStage {
    let cle = (jour.year(), jour.month(), jour.day());
    REGLES
        .iter()
        .rev()
        .find(|r| r.depuis <= cle)
        .unwrap_or(&REGLES[0])
}

/// Année d'enseignement contenant le `jour` (1er septembre – 31 août).
pub fn annee_enseignement(jour: NaiveDate) -> (NaiveDate, NaiveDate) {
    let a = if jour.month() >= 9 {
        jour.year()
    } else {
        jour.year() - 1
    };
    (
        NaiveDate::from_ymd_opt(a, 9, 1).expect("1er septembre"),
        NaiveDate::from_ymd_opt(a + 1, 8, 31).expect("31 août"),
    )
}

/// Dernier jour couvert par un document daté du `jour` et valable `mois` mois.
pub fn echeance(jour: NaiveDate, mois: u32) -> NaiveDate {
    jour.checked_add_months(Months::new(mois))
        .map_or(NaiveDate::MAX, |d| d - Duration::days(1))
}

/// Minutes de présence prévues d'un stage `du..=au` (semaine type et exceptions).
pub fn minutes_presence(h: &Horaires, du: NaiveDate, au: NaiveDate) -> u32 {
    let mut jour = du;
    let mut total = 0u32;
    while jour <= au {
        total += h
            .plages_du(jour)
            .iter()
            .map(|p| u32::from(p.duree()))
            .sum::<u32>();
        jour += Duration::days(1);
    }
    total
}

/// Avis d'aptitude le plus récent (aucune donnée médicale : seulement le sens et la validité).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AvisAptitude {
    pub favorable: bool,
    pub rendu_le: NaiveDate,
    pub valide_jusqu_au: NaiveDate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Habilitation {
    pub delivree_le: NaiveDate,
    pub valide_jusqu_au: Option<NaiveDate>,
    pub carnet_formation: bool,
}

/// Faits du stage relevés par le service en base.
#[derive(Debug, Clone)]
pub struct FaitsReglementaires {
    pub naissance: NaiveDate,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub observation_seule: bool,
    pub travaux_reglementes: bool,
    /// Dates des déclarations de dérogation de l'établissement.
    pub derogations_etablissement: Vec<NaiveDate>,
    pub derogation_organisme: Option<NaiveDate>,
    pub aptitude: Option<AvisAptitude>,
    pub habilitation_requise: bool,
    pub habilitations: Vec<Habilitation>,
    /// Clause de gratification : montant horaire en centimes (`None` : aucune clause).
    pub gratification_horaire_centimes: Option<i32>,
    /// L124-6 : minimum horaire en centimes au premier puis au dernier jour (15 % du plafond horaire de la sécurité
    /// sociale, ou version de l'établissement).
    pub gratification_min_debut: i32,
    pub gratification_min_fin: i32,
    /// Présence prévue de ce stage, puis des autres stages du même élève, même organisme, même année.
    pub minutes_stage: u32,
    pub minutes_autres: u32,
    /// Stagiaires simultanés (celui-ci compris) et quota fixé.
    pub stagiaires_referent: u32,
    pub quota_referent: Option<i16>,
    pub stagiaires_organisme: u32,
    pub quota_organisme: Option<i16>,
}

impl FaitsReglementaires {
    /// Le régime des travaux réglementés (dérogations, aptitude) ne concerne que les mineurs.
    pub fn regime_mineur(&self) -> bool {
        self.travaux_reglementes && !self.observation_seule && age_au(self.naissance, self.du) < 18
    }
}

fn controle(code: &'static str, niveau: Niveau, jour: Option<NaiveDate>, nb: u32) -> Controle {
    Controle {
        code,
        niveau,
        premier_jour: jour,
        nb_jours: nb,
    }
}

fn controler_derogation(
    out: &mut Vec<Controle>,
    declarations: &[NaiveDate],
    f: &FaitsReglementaires,
    codes: (&'static str, &'static str),
) {
    let mois = regles_au(f.du).derogation_mois;
    // La dérogation doit être déclarée au plus tard le premier jour et encore valable ce jour-là.
    let couvre = declarations
        .iter()
        .filter(|d| **d <= f.du && echeance(**d, mois) >= f.du)
        .map(|d| echeance(*d, mois))
        .max();
    match couvre {
        None => out.push(controle(codes.0, Niveau::Bloquant, None, 0)),
        Some(fin) if fin < f.au => out.push(controle(
            codes.1,
            Niveau::Alerte,
            Some(fin + Duration::days(1)),
            (f.au - fin).num_days() as u32,
        )),
        Some(_) => {}
    }
}

/// Contrôles réglementaires d'un stage daté. Codes bloquants : `travaux_observation`, `travaux_age`,
/// `derogation_etablissement`, `derogation_organisme`, `aptitude`, `habilitation_electrique`,
/// `gratification_sans_clause`, `gratification_sous_minimum`, `plafond_six_mois`. Alertes : les mêmes
/// documents qui expirent pendant le stage (`*_expire`), `gratification_seuil`, `gratification_hausse`, `quota_referent`,
/// `quota_organisme`.
pub fn controler_reglementaire(f: &FaitsReglementaires) -> Vec<Controle> {
    let mut v = Vec::new();
    let r = regles_au(f.du);
    if f.travaux_reglementes {
        if f.observation_seule {
            v.push(controle("travaux_observation", Niveau::Bloquant, None, 0));
        } else if age_au(f.naissance, f.du) < r.age_travaux_reglementes {
            v.push(controle("travaux_age", Niveau::Bloquant, Some(f.du), 0));
        }
    }
    if f.regime_mineur() {
        controler_derogation(
            &mut v,
            &f.derogations_etablissement,
            f,
            (
                "derogation_etablissement",
                "derogation_etablissement_expire",
            ),
        );
        controler_derogation(
            &mut v,
            f.derogation_organisme.as_slice(),
            f,
            ("derogation_organisme", "derogation_organisme_expire"),
        );
        match f.aptitude {
            Some(a) if a.favorable && a.valide_jusqu_au >= f.du => {
                if a.valide_jusqu_au < f.au {
                    v.push(controle(
                        "aptitude_expire",
                        Niveau::Alerte,
                        Some(a.valide_jusqu_au + Duration::days(1)),
                        (f.au - a.valide_jusqu_au).num_days() as u32,
                    ));
                }
            }
            _ => v.push(controle("aptitude", Niveau::Bloquant, None, 0)),
        }
    }
    if f.habilitation_requise {
        let couvre = f
            .habilitations
            .iter()
            .filter(|h| {
                h.carnet_formation
                    && h.delivree_le <= f.du
                    && h.valide_jusqu_au.is_none_or(|x| x >= f.du)
            })
            .map(|h| h.valide_jusqu_au.unwrap_or(NaiveDate::MAX))
            .max();
        match couvre {
            None => v.push(controle(
                "habilitation_electrique",
                Niveau::Bloquant,
                None,
                0,
            )),
            Some(fin) if fin < f.au => v.push(controle(
                "habilitation_expire",
                Niveau::Alerte,
                Some(fin + Duration::days(1)),
                (f.au - fin).num_days() as u32,
            )),
            Some(_) => {}
        }
    }
    // L124-5 et L124-6 : présence effective cumulée dans le même organisme sur l'année.
    let total = f.minutes_stage.saturating_add(f.minutes_autres);
    let jours = total / r.minutes_par_jour;
    if total > r.plafond_jours * r.minutes_par_jour {
        v.push(controle("plafond_six_mois", Niveau::Bloquant, None, jours));
    }
    if total > r.gratification_jours * r.minutes_par_jour {
        match f.gratification_horaire_centimes {
            None => v.push(controle(
                "gratification_sans_clause",
                Niveau::Bloquant,
                None,
                jours,
            )),
            Some(m) if m < f.gratification_min_debut => v.push(controle(
                "gratification_sous_minimum",
                Niveau::Bloquant,
                None,
                jours,
            )),
            // Le minimum augmente pendant le stage : la convention doit prévoir la hausse.
            Some(m) if m < f.gratification_min_fin => v.push(controle(
                "gratification_hausse",
                Niveau::Alerte,
                None,
                jours,
            )),
            Some(_) => {}
        }
    } else if total >= r.gratification_alerte_jours * r.minutes_par_jour {
        v.push(controle("gratification_seuil", Niveau::Alerte, None, jours));
    }
    let depasse = |n: u32, q: Option<i16>| q.is_some_and(|q| n > u32::from(q.unsigned_abs()));
    if depasse(f.stagiaires_referent, f.quota_referent) {
        v.push(controle("quota_referent", Niveau::Alerte, None, 0));
    }
    if depasse(f.stagiaires_organisme, f.quota_organisme) {
        v.push(controle("quota_organisme", Niveau::Alerte, None, 0));
    }
    v
}

/// Exigences **légales** ajoutées au dossier, seulement quand elles s'appliquent (§12.4).
pub fn exigences_reglementaires(f: &FaitsReglementaires, controles: &[Controle]) -> Vec<Exigence> {
    let bloque = |code: &str| {
        controles
            .iter()
            .any(|c| c.code == code && c.niveau == Niveau::Bloquant)
    };
    let ligne = |code: &'static str, statut: StatutExigence| Exigence {
        code,
        statut,
        legale: true,
    };
    let selon = |code: &'static str, ko: bool| {
        ligne(
            code,
            if ko {
                StatutExigence::Bloquante
            } else {
                StatutExigence::Remplie
            },
        )
    };
    let mut v = Vec::new();
    if bloque("travaux_observation") || bloque("travaux_age") {
        v.push(ligne("travaux_reglementes", StatutExigence::Bloquante));
    }
    if f.regime_mineur() {
        for code in ["derogation_etablissement", "derogation_organisme"] {
            v.push(selon(code, bloque(code)));
        }
        v.push(ligne(
            "aptitude",
            match (bloque("aptitude"), f.aptitude) {
                (false, _) => StatutExigence::Remplie,
                (true, None) => StatutExigence::Attendue,
                (true, Some(_)) => StatutExigence::Bloquante,
            },
        ));
    }
    if f.habilitation_requise {
        v.push(selon(
            "habilitation_electrique",
            bloque("habilitation_electrique"),
        ));
    }
    let r = regles_au(f.du);
    if f.minutes_stage.saturating_add(f.minutes_autres) > r.gratification_jours * r.minutes_par_jour
    {
        v.push(selon(
            "gratification",
            bloque("gratification_sans_clause") || bloque("gratification_sous_minimum"),
        ));
    }
    if bloque("plafond_six_mois") {
        v.push(ligne("plafond_six_mois", StatutExigence::Bloquante));
    }
    v
}

/// STG-343 : indicateur de risque d'une convention, pour trier le parapheur. Aucun élève n'est classé :
/// il décrit le **dossier**.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FaitsRisque {
    pub mineur: bool,
    pub travaux_reglementes: bool,
    pub organisme_nouveau: bool,
    pub visite_prevue: bool,
}

/// Rend (niveau `faible` | `moyen` | `eleve`, facteurs).
pub fn indicateur_risque(f: FaitsRisque) -> (&'static str, Vec<&'static str>) {
    let mut facteurs = Vec::new();
    if f.mineur {
        facteurs.push("mineur");
    }
    if f.travaux_reglementes {
        facteurs.push("travaux_reglementes");
    }
    if f.organisme_nouveau {
        facteurs.push("organisme_nouveau");
    }
    if !f.visite_prevue {
        facteurs.push("pas_de_visite");
    }
    let niveau = if (f.mineur && f.travaux_reglementes) || facteurs.len() >= 3 {
        "eleve"
    } else if facteurs.len() == 2 {
        "moyen"
    } else {
        "faible"
    };
    (niveau, facteurs)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }
    /// Stage d'une semaine d'un élève de 16 ans, sans rien à signaler.
    fn faits() -> FaitsReglementaires {
        FaitsReglementaires {
            naissance: d(2011, 1, 1),
            du: d(2027, 3, 1),
            au: d(2027, 3, 5),
            observation_seule: false,
            travaux_reglementes: false,
            derogations_etablissement: vec![],
            derogation_organisme: None,
            aptitude: None,
            habilitation_requise: false,
            habilitations: vec![],
            gratification_horaire_centimes: None,
            gratification_min_debut: 450,
            gratification_min_fin: 450,
            minutes_stage: 35 * 60,
            minutes_autres: 0,
            stagiaires_referent: 1,
            quota_referent: None,
            stagiaires_organisme: 1,
            quota_organisme: None,
        }
    }
    fn travaux_conformes() -> FaitsReglementaires {
        FaitsReglementaires {
            travaux_reglementes: true,
            derogations_etablissement: vec![d(2026, 9, 1)],
            derogation_organisme: Some(d(2025, 6, 1)),
            aptitude: Some(AvisAptitude {
                favorable: true,
                rendu_le: d(2026, 10, 1),
                valide_jusqu_au: d(2027, 9, 30),
            }),
            ..faits()
        }
    }
    fn codes(f: &FaitsReglementaires) -> Vec<&'static str> {
        controler_reglementaire(f).iter().map(|c| c.code).collect()
    }
    fn jours(n: u32) -> u32 {
        n * 7 * 60
    }

    #[test]
    fn versions_des_regles_et_echeances() {
        assert_eq!(regles_au(d(2026, 1, 1)).gratification_jours, 44);
        assert_eq!(regles_au(d(2000, 1, 1)).gratification_jours, 44);
        assert_eq!(echeance(d(2024, 3, 1), 36), d(2027, 2, 28));
        assert_eq!(echeance(d(2026, 10, 1), 12), d(2027, 9, 30));
        assert_eq!(
            annee_enseignement(d(2027, 8, 31)),
            (d(2026, 9, 1), d(2027, 8, 31))
        );
        assert_eq!(
            annee_enseignement(d(2027, 9, 1)),
            (d(2027, 9, 1), d(2028, 8, 31))
        );
    }

    #[test]
    fn rien_a_signaler_sans_travaux_ni_cumul() {
        assert!(codes(&faits()).is_empty());
        assert!(exigences_reglementaires(&faits(), &[]).is_empty());
    }

    #[test]
    fn travaux_reglementes_table_de_cas() {
        assert!(
            codes(&travaux_conformes()).is_empty(),
            "{:?}",
            codes(&travaux_conformes())
        );
        type Cas = (&'static str, fn(&mut FaitsReglementaires), &'static str);
        let cas: &[Cas] = &[
            (
                "observation",
                |f| f.observation_seule = true,
                "travaux_observation",
            ),
            ("14 ans", |f| f.naissance = d(2013, 1, 1), "travaux_age"),
            (
                "pas de déclaration de l'établissement",
                |f| f.derogations_etablissement.clear(),
                "derogation_etablissement",
            ),
            (
                "déclaration échue",
                |f| f.derogations_etablissement = vec![d(2023, 9, 1)],
                "derogation_etablissement",
            ),
            (
                "déclarée après le début",
                |f| f.derogations_etablissement = vec![d(2027, 3, 2)],
                "derogation_etablissement",
            ),
            (
                "organisme absent",
                |f| f.derogation_organisme = None,
                "derogation_organisme",
            ),
            (
                "organisme échu pendant le stage",
                |f| f.derogation_organisme = Some(d(2024, 3, 3)),
                "derogation_organisme_expire",
            ),
            ("aucun avis", |f| f.aptitude = None, "aptitude"),
            (
                "avis non favorable",
                |f| f.aptitude.as_mut().unwrap().favorable = false,
                "aptitude",
            ),
            (
                "avis échu la veille (CSG-70)",
                |f| f.aptitude.as_mut().unwrap().valide_jusqu_au = d(2027, 2, 28),
                "aptitude",
            ),
            (
                "avis échu pendant",
                |f| f.aptitude.as_mut().unwrap().valide_jusqu_au = d(2027, 3, 3),
                "aptitude_expire",
            ),
        ];
        for (nom, modifier, attendu) in cas {
            let mut f = travaux_conformes();
            modifier(&mut f);
            assert!(codes(&f).contains(attendu), "{nom} : {:?}", codes(&f));
        }
        // Un majeur n'entre pas dans le régime des mineurs.
        let mut f = faits();
        f.travaux_reglementes = true;
        f.naissance = d(2008, 1, 1);
        assert!(codes(&f).is_empty());
        // Exigences : avis attendu, puis bloquant s'il est défavorable.
        let mut f = travaux_conformes();
        f.aptitude = None;
        let statut = |f: &FaitsReglementaires| {
            exigences_reglementaires(f, &controler_reglementaire(f))
                .into_iter()
                .find(|e| e.code == "aptitude")
                .unwrap()
                .statut
        };
        assert_eq!(statut(&f), StatutExigence::Attendue);
        f.aptitude = Some(AvisAptitude {
            favorable: false,
            rendu_le: d(2027, 1, 1),
            valide_jusqu_au: d(2027, 12, 31),
        });
        assert_eq!(statut(&f), StatutExigence::Bloquante);
    }

    #[test]
    fn habilitation_electrique_table_de_cas() {
        let h = Habilitation {
            delivree_le: d(2026, 10, 1),
            valide_jusqu_au: None,
            carnet_formation: true,
        };
        let cas = [
            (vec![], Some("habilitation_electrique")),
            (vec![h], None),
            (
                vec![Habilitation {
                    carnet_formation: false,
                    ..h
                }],
                Some("habilitation_electrique"),
            ),
            (
                vec![Habilitation {
                    delivree_le: d(2027, 3, 2),
                    ..h
                }],
                Some("habilitation_electrique"),
            ),
            (
                vec![Habilitation {
                    valide_jusqu_au: Some(d(2027, 2, 28)),
                    ..h
                }],
                Some("habilitation_electrique"),
            ),
            (
                vec![Habilitation {
                    valide_jusqu_au: Some(d(2027, 3, 3)),
                    ..h
                }],
                Some("habilitation_expire"),
            ),
        ];
        for (liste, attendu) in cas {
            let mut f = faits();
            f.habilitation_requise = true;
            f.habilitations = liste.clone();
            assert_eq!(codes(&f).first().copied(), attendu, "{liste:?}");
        }
    }

    #[test]
    fn gratification_et_plafond_table_de_cas() {
        // (jours ce stage, jours des autres, clause en centimes, codes attendus)
        let cas: &[(u32, u32, Option<i32>, &[&str])] = &[
            (34, 0, None, &[]),
            (35, 0, None, &["gratification_seuil"]),
            (10, 34, None, &["gratification_seuil"]),
            (44, 0, None, &["gratification_seuil"]),
            (45, 0, None, &["gratification_sans_clause"]),
            (10, 40, None, &["gratification_sans_clause"]),
            (45, 0, Some(449), &["gratification_sous_minimum"]),
            (45, 0, Some(450), &[]),
            (132, 0, Some(450), &[]),
            (133, 0, Some(450), &["plafond_six_mois"]),
            (
                100,
                40,
                None,
                &["plafond_six_mois", "gratification_sans_clause"],
            ),
        ];
        for (s, a, clause, attendu) in cas {
            let mut f = faits();
            f.minutes_stage = jours(*s);
            f.minutes_autres = jours(*a);
            f.gratification_horaire_centimes = *clause;
            assert_eq!(codes(&f), attendu.to_vec(), "{s}+{a} {clause:?}");
        }
        // 308 h exactes ne déclenchent pas, une minute de plus si.
        let mut f = faits();
        f.minutes_stage = jours(44) + 1;
        assert_eq!(codes(&f), vec!["gratification_sans_clause"]);
    }

    #[test]
    fn quotas_en_alerte_seulement() {
        let mut f = faits();
        f.stagiaires_referent = 7;
        f.stagiaires_organisme = 3;
        assert!(codes(&f).is_empty(), "sans quota fixé, rien");
        f.quota_referent = Some(7);
        f.quota_organisme = Some(2);
        assert_eq!(codes(&f), vec!["quota_organisme"]);
        f.quota_referent = Some(6);
        let v = controler_reglementaire(&f);
        assert_eq!(v.len(), 2);
        assert!(v.iter().all(|c| c.niveau == Niveau::Alerte));
    }

    #[test]
    fn minimum_de_gratification_qui_augmente_pendant_le_stage() {
        let mut f = faits();
        f.minutes_stage = jours(45);
        f.gratification_min_debut = 435;
        for (clause, attendu) in [
            (434, vec!["gratification_sous_minimum"]),
            (435, vec!["gratification_hausse"]),
            (450, vec![]),
        ] {
            f.gratification_horaire_centimes = Some(clause);
            assert_eq!(codes(&f), attendu, "{clause}");
        }
    }

    #[test]
    fn minutes_de_presence() {
        use crate::stage_dossier::Plage;
        let mut h = Horaires::default();
        for i in 0..5 {
            h.semaine_type[i] = vec![Plage {
                debut: 540,
                fin: 960,
            }];
        }
        h.exceptions.push((d(2027, 3, 3), vec![]));
        assert_eq!(minutes_presence(&h, d(2027, 3, 1), d(2027, 3, 7)), 4 * 420);
    }

    #[test]
    fn indicateur_de_risque_table_de_cas() {
        let base = FaitsRisque {
            visite_prevue: true,
            ..Default::default()
        };
        let cas = [
            (base, "faible"),
            (
                FaitsRisque {
                    mineur: true,
                    ..base
                },
                "faible",
            ),
            (
                FaitsRisque {
                    mineur: true,
                    organisme_nouveau: true,
                    ..base
                },
                "moyen",
            ),
            (
                FaitsRisque {
                    mineur: true,
                    travaux_reglementes: true,
                    ..base
                },
                "eleve",
            ),
            (
                FaitsRisque {
                    mineur: true,
                    organisme_nouveau: true,
                    visite_prevue: false,
                    ..base
                },
                "eleve",
            ),
        ];
        for (f, attendu) in cas {
            assert_eq!(indicateur_risque(f).0, attendu, "{f:?}");
        }
    }
}
