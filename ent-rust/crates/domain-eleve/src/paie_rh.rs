//! Socle 49 (paie et administration du personnel), lot RH1 : règles pures sur les identifiants des salariés
//! (`docs/socles/49_PAIE.md` §10, §22, RHP-247). Aucune base, aucune horloge.
//!
//! * **NIR** : 15 caractères, clé de contrôle `97 − (13 premiers mod 97)`, Corse `2A`/`2B` (remplacés par 19 et 18) ;
//! * **IBAN** : forme du pays, longueur, clé ISO 7064 mod 97-10 ;
//! * **masquage** : ce qui s'affiche d'un NIR ou d'un IBAN (jamais la valeur entière hors du geste qui la demande).

/// Normalise : retire espaces, tirets et points ; majuscules.
fn nettoyer(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '-' | '.'))
        .flat_map(char::to_uppercase)
        .collect()
}

/// Clé de contrôle d'un NIR dont on donne les 13 premiers caractères (Corse admise) ; `None` si le format est faux.
pub fn cle_nir(treize: &str) -> Option<u32> {
    if treize.chars().count() != 13 {
        return None;
    }
    let mut n: u64 = 0;
    let chars: Vec<char> = treize.chars().collect();
    // Département : indices 5 et 6 (0-indexé), `2A` → 19, `2B` → 18 (le numéro entier est alors diminué).
    let mut corse: u64 = 0;
    let mut texte = String::with_capacity(13);
    for (i, c) in chars.iter().enumerate() {
        if i == 6 && (*c == 'A' || *c == 'B') && chars[5] == '2' {
            corse = if *c == 'A' { 1_000_000 } else { 2_000_000 };
            texte.push('0');
        } else if c.is_ascii_digit() {
            texte.push(*c);
        } else {
            return None;
        }
    }
    n += texte.parse::<u64>().ok()?;
    n -= corse.min(n);
    Some((97 - (n % 97)) as u32)
}

/// NIR valide → valeur normalisée de 15 caractères ; sinon le motif du refus (sans jamais citer la valeur).
pub fn nir_valide(brut: &str) -> Result<String, &'static str> {
    let s = nettoyer(brut);
    if s.chars().count() != 15 {
        return Err("le numéro de sécurité sociale compte 15 caractères");
    }
    if !matches!(s.chars().next(), Some('1' | '2' | '3' | '4' | '7' | '8')) {
        return Err("le numéro de sécurité sociale commence par 1, 2, 3, 4, 7 ou 8");
    }
    let (base, cle) = s.split_at(13);
    // `parse` accepte un signe (`+5`) : la clé est faite de deux chiffres, rien d'autre.
    if !cle.chars().all(|c| c.is_ascii_digit()) {
        return Err("la clé du numéro de sécurité sociale est numérique");
    }
    let cle: u32 = cle
        .parse()
        .map_err(|_| "la clé du numéro de sécurité sociale est numérique")?;
    let attendue =
        cle_nir(base).ok_or("le numéro de sécurité sociale n'a pas la forme attendue")?;
    if attendue != cle {
        return Err("la clé de contrôle du numéro de sécurité sociale est fausse");
    }
    Ok(s)
}

/// `1 69 •• •• ••• ••• 46` : sexe, année et clé ; le reste est masqué (RHP-247 : la valeur n'est lue que sur demande).
pub fn nir_masque(nir: &str) -> String {
    let c: Vec<char> = nir.chars().collect();
    if c.len() != 15 {
        return "•••••••••••••••".to_string();
    }
    format!("{} {}{} •• •• ••• ••• {}{}", c[0], c[1], c[2], c[13], c[14])
}

fn longueur_iban(pays: &str) -> Option<usize> {
    Some(match pays {
        "FR" | "MC" => 27,
        "DE" => 22,
        "BE" => 16,
        "ES" => 24,
        "IT" => 27,
        "LU" => 20,
        "CH" => 21,
        "NL" => 18,
        "PT" => 25,
        "GB" => 22,
        "IE" => 22,
        "AT" => 20,
        _ => return None,
    })
}

/// IBAN valide → valeur normalisée (majuscules, sans espaces) ; sinon le motif du refus. Pays admis : zone SEPA courante ;
/// la longueur et la clé mod 97 sont contrôlées.
pub fn iban_valide(brut: &str) -> Result<String, &'static str> {
    let s = nettoyer(brut);
    if s.len() < 15 || s.len() > 34 || !s.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err("l'IBAN n'a pas la forme attendue");
    }
    let pays = &s[..2];
    if !pays.chars().all(|c| c.is_ascii_alphabetic())
        || !s[2..4].chars().all(|c| c.is_ascii_digit())
    {
        return Err("l'IBAN commence par deux lettres de pays et deux chiffres de clé");
    }
    match longueur_iban(pays) {
        Some(l) if l == s.len() => {}
        Some(_) => return Err("la longueur de l'IBAN ne correspond pas à son pays"),
        None => return Err("pays d'IBAN non pris en charge"),
    }
    // Déplacer les 4 premiers caractères à la fin, lettres → 10..35, reste mod 97 = 1.
    let reordonne = format!("{}{}", &s[4..], &s[..4]);
    let mut reste: u32 = 0;
    for c in reordonne.chars() {
        let v = c.to_digit(36).expect("alphanumérique");
        reste = if v >= 10 {
            (reste * 100 + v) % 97
        } else {
            (reste * 10 + v) % 97
        };
    }
    if reste != 1 {
        return Err("la clé de contrôle de l'IBAN est fausse");
    }
    Ok(s)
}

/// `FR•• •••• •••• •••• •••• •••• 189` : pays et quatre derniers caractères seulement.
pub fn iban_masque(iban: &str) -> String {
    let n = iban.chars().count();
    if n < 8 {
        return "••••".to_string();
    }
    let pays: String = iban.chars().take(2).collect();
    let fin: String = iban.chars().skip(n - 4).collect();
    format!("{pays}•• •••• •••• {fin}")
}

// ───────────────────────── RH3b : acquisition et régularisation (fonctions pures) ─────────────────────────

/// Acquisition d'un mois (millièmes) : `quantite_mensuelle` au prorata des `jours_au_contrat` du mois (jours calendaires
/// couverts par le contrat) sur `jours_du_mois`, arrondie au demi supérieur ; puis rognée pour que le solde ne dépasse pas
/// le `plafond` éventuel. Jamais négative. Aucune valeur réglementaire ici : tout vient de la règle paramétrée.
pub fn acquisition_mois(
    quantite_mensuelle_milli: i64,
    jours_au_contrat: u32,
    jours_du_mois: u32,
    solde_milli: i64,
    plafond_milli: Option<i64>,
) -> i64 {
    if jours_du_mois == 0 || quantite_mensuelle_milli <= 0 {
        return 0;
    }
    let j = i128::from(jours_au_contrat.min(jours_du_mois));
    let d = i128::from(jours_du_mois);
    let brut = (i128::from(quantite_mensuelle_milli) * j * 2 + d) / (2 * d);
    let mut q = brut as i64;
    if let Some(p) = plafond_milli {
        q = q.min((p - solde_milli).max(0));
    }
    q.max(0)
}

/// Jours de congé, en millièmes, couverts par des intervalles [début, fin[ en heure locale : jours du lundi au vendredi hors
/// `chomes`. Un jour couvert seulement à partir de midi, ou seulement jusqu'à 13 h, compte pour une demi-journée.
pub fn conge_millis(
    intervalles: &[(chrono::NaiveDateTime, chrono::NaiveDateTime)],
    chomes: &std::collections::BTreeSet<chrono::NaiveDate>,
) -> i64 {
    use chrono::{Datelike, Duration, Timelike};
    let mut jours: std::collections::BTreeMap<chrono::NaiveDate, (bool, bool)> =
        std::collections::BTreeMap::new();
    for &(debut, fin) in intervalles {
        let mut j = debut.date();
        while j.and_time(chrono::NaiveTime::MIN) < fin {
            let zero = j.and_time(chrono::NaiveTime::MIN);
            let de = debut.max(zero);
            let a = fin.min(zero + Duration::days(1));
            if de < a && j.weekday().number_from_monday() <= 5 && !chomes.contains(&j) {
                let apres_midi = de.hour() >= 12;
                let matin = a <= zero + Duration::hours(13);
                let e = jours.entry(j).or_insert((true, true));
                e.0 &= apres_midi;
                e.1 &= matin;
            }
            match j.succ_opt() {
                Some(x) => j = x,
                None => break,
            }
        }
    }
    jours
        .values()
        .map(|&(apres_midi, matin)| if apres_midi || matin { 500 } else { 1000 })
        .sum()
}

#[cfg(test)]
mod tests_conge_millis {
    use super::conge_millis;
    use chrono::NaiveDate;

    fn h(j: u32, heure: u32) -> chrono::NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 11, j)
            .unwrap()
            .and_hms_opt(heure, 0, 0)
            .unwrap()
    }

    #[test]
    fn demi_journees_plages_et_jours_chomes() {
        let rien = Default::default();
        // Lundi 2 novembre : après-midi seule, matin seul, journée entière.
        assert_eq!(conge_millis(&[(h(2, 13), h(2, 18))], &rien), 500);
        assert_eq!(conge_millis(&[(h(2, 8), h(2, 12))], &rien), 500);
        assert_eq!(
            conge_millis(&[(h(2, 8), h(2, 12)), (h(2, 14), h(2, 18))], &rien),
            1000
        );
        // Plages du lundi seulement : la semaine entre deux plages n'est pas débitée.
        assert_eq!(
            conge_millis(&[(h(2, 0), h(3, 0)), (h(9, 0), h(10, 0))], &rien),
            2000
        );
        // Du lundi au lundi suivant inclus, le mercredi 11 férié en moins.
        let chomes = [NaiveDate::from_ymd_opt(2026, 11, 11).unwrap()].into();
        assert_eq!(conge_millis(&[(h(9, 0), h(17, 0))], &chomes), 5000);
    }
}

/// Nombre de jours ouvrés (lundi à vendredi) d'un intervalle inclusif ; sert à décompter un congé pris.
pub fn jours_ouvres(du: chrono::NaiveDate, au: chrono::NaiveDate) -> u32 {
    use chrono::Datelike;
    if au < du {
        return 0;
    }
    let mut n = 0;
    let mut j = du;
    while j <= au {
        if j.weekday().number_from_monday() <= 5 {
            n += 1;
        }
        match j.succ_opt() {
            Some(x) => j = x,
            None => break,
        }
    }
    n
}

// ───────────────────────── RH22 : congés payés en jours ouvrables ou ouvrés ─────────────────────────

/// Mode de décompte des congés payés d'un employeur : `ouvrables` (6 jours par semaine, 30 par an) ou `ouvres` (5 par semaine,
/// 25 par an).
pub const CONGES_OUVRABLES: &str = "ouvrables";
pub const CONGES_OUVRES: &str = "ouvres";

/// Convertit une quantité de congés d'un mode à l'autre (5/6 ou 6/5), arrondie au millième **supérieur** : jamais au détriment
/// du salarié.
pub fn convertir_conges(quantite_milli: i64, de: &str, vers: &str) -> i64 {
    let (n, d): (i64, i64) = match (de, vers) {
        (CONGES_OUVRABLES, CONGES_OUVRES) => (5, 6),
        (CONGES_OUVRES, CONGES_OUVRABLES) => (6, 5),
        _ => return quantite_milli,
    };
    let x = quantite_milli.saturating_mul(n);
    x.div_euclid(d) + i64::from(x.rem_euclid(d) != 0)
}

/// Congés pris (millièmes de jour) pour une absence du `du` au `au` inclus. `chome` dit si un jour est un férié habituellement
/// chômé ; la semaine de travail habituelle est supposée aller du lundi au vendredi. `reprend_le_jour_meme` : l'absence
/// s'achève en matinée, rien n'est compté après `au`.
///
/// * **ouvrables** : du premier jour où le salarié aurait dû travailler jusqu'à la veille de la reprise, samedis compris,
///   dimanches et fériés chômés exclus ;
/// * **ouvrés** : les jours du lundi au vendredi, fériés chômés exclus. Si un férié chômé tombe un samedi de la période, le
///   décompte est ramené à l'équivalent des ouvrables (5/6) : le salarié n'a pas moins qu'en jours ouvrables.
pub fn conges_pris_milli(
    du: chrono::NaiveDate,
    au: chrono::NaiveDate,
    mode: &str,
    reprend_le_jour_meme: bool,
    chome: &dyn Fn(chrono::NaiveDate) -> bool,
) -> i64 {
    use chrono::{Datelike, Weekday};
    let travaille = |j: chrono::NaiveDate| j.weekday().number_from_monday() <= 5 && !chome(j);
    let Some(premier) = du
        .iter_days()
        .take_while(|j| *j <= au)
        .find(|j| travaille(*j))
    else {
        return 0;
    };
    // Veille de la reprise (un mois de recherche suffit : aucune suite de jours chômés n'est plus longue).
    let veille = if reprend_le_jour_meme {
        au
    } else {
        au.iter_days()
            .skip(1)
            .take(31)
            .find(|j| travaille(*j))
            .and_then(|r| r.pred_opt())
            .unwrap_or(au)
    };
    let periode = || premier.iter_days().take_while(move |j| *j <= veille);
    let ouvrables = periode()
        .filter(|j| j.weekday() != Weekday::Sun && !chome(*j))
        .count() as i64
        * 1000;
    if mode != CONGES_OUVRES {
        return ouvrables;
    }
    let ouvres = periode().filter(|j| *j <= au && travaille(*j)).count() as i64 * 1000;
    if periode().any(|j| j.weekday() == Weekday::Sat && chome(j)) {
        ouvres.min(ouvrables * 5 / 6)
    } else {
        ouvres
    }
}

/// Congés payés à décompter (millièmes de jour) pour les intervalles d'une absence, en heure locale, dans le mode de
/// l'employeur. Les plages qui se suivent forment un bloc, compté selon [`conges_pris_milli`] ; les demi-journées travaillées à
/// l'intérieur du bloc (départ à midi, retour l'après-midi, matinée entre deux plages) sont retirées.
pub fn conges_decomptes_milli(
    intervalles: &[(chrono::NaiveDateTime, chrono::NaiveDateTime)],
    mode: &str,
    chomes: &std::collections::BTreeSet<chrono::NaiveDate>,
) -> i64 {
    use chrono::{Datelike, Duration, NaiveTime};
    type Intervalle = (chrono::NaiveDateTime, chrono::NaiveDateTime);
    let travaille =
        |j: &chrono::NaiveDate| j.weekday().number_from_monday() <= 5 && !chomes.contains(j);
    // L'intervalle est [début, fin[ : la fin reculée de trois heures tombe sur le dernier jour d'absence.
    let dernier = |i: &Intervalle| (i.1 - Duration::hours(3)).date().max(i.0.date());
    let mut tries = intervalles.to_vec();
    tries.sort();
    let mut blocs: Vec<Vec<Intervalle>> = Vec::new();
    for i in tries {
        match blocs.last_mut() {
            Some(b)
                if b.iter()
                    .any(|x| i.0.date() <= dernier(x) + Duration::days(1)) =>
            {
                b.push(i)
            }
            _ => blocs.push(vec![i]),
        }
    }
    blocs
        .iter()
        .map(|b| {
            let du = b[0].0.date();
            let au = b.iter().map(dernier).max().unwrap_or(du);
            let presents = conge_millis(b, chomes);
            if du == au && presents == 500 {
                return 500;
            }
            // Une absence qui s'achève en matinée un jour travaillé : reprise le jour même, rien n'est compté après.
            let fin = b.iter().map(|x| x.1).max().unwrap_or(b[0].1);
            let heure = |h| NaiveTime::from_hms_opt(h, 0, 0).unwrap_or_default();
            let matinee = travaille(&au)
                && fin.date() == au
                && fin.time() > heure(3)
                && fin.time() <= heure(13);
            let entiers = du
                .iter_days()
                .take_while(|j| *j <= au)
                .filter(travaille)
                .count() as i64
                * 1000;
            let travaillees = (entiers - presents).max(0);
            (conges_pris_milli(du, au, mode, matinee, &|j| chomes.contains(&j)) - travaillees)
                .max(0)
        })
        .sum()
}

#[cfg(test)]
mod tests_conges_decomptes {
    use super::{conges_decomptes_milli, CONGES_OUVRABLES, CONGES_OUVRES};
    use chrono::{NaiveDate, NaiveDateTime};

    /// Novembre 2026 : le 2 est un lundi, le 11 un mercredi.
    fn h(j: u32, heure: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 11, j)
            .unwrap()
            .and_hms_opt(heure, 0, 0)
            .unwrap()
    }

    fn deux(i: &[(NaiveDateTime, NaiveDateTime)], chomes: &[u32]) -> (i64, i64) {
        let c = chomes.iter().map(|j| h(*j, 0).date()).collect();
        (
            conges_decomptes_milli(i, CONGES_OUVRABLES, &c),
            conges_decomptes_milli(i, CONGES_OUVRES, &c),
        )
    }

    #[test]
    fn semaines_et_feries() {
        // Du lundi au vendredi : samedi compris en ouvrables ; le mercredi férié n'est pas un congé.
        assert_eq!(deux(&[(h(2, 0), h(7, 0))], &[]), (6_000, 5_000));
        assert_eq!(deux(&[(h(9, 0), h(14, 0))], &[11]), (5_000, 4_000));
        // Vendredi puis lundi, en deux plages : comme une seule absence.
        assert_eq!(
            deux(&[(h(6, 0), h(7, 0)), (h(9, 0), h(10, 0))], &[]),
            (3_000, 2_000)
        );
        // Un samedi ou un férié seul ne coûte rien.
        assert_eq!(deux(&[(h(7, 0), h(8, 0))], &[]), (0, 0));
        assert_eq!(deux(&[(h(11, 0), h(12, 0))], &[11]), (0, 0));
    }

    #[test]
    fn demi_journees() {
        // Une matinée, un après-midi.
        assert_eq!(deux(&[(h(2, 8), h(2, 12))], &[]), (500, 500));
        assert_eq!(deux(&[(h(6, 13), h(6, 18))], &[]), (500, 500));
        // Départ le lundi à midi, reprise le mercredi après-midi.
        assert_eq!(deux(&[(h(2, 12), h(4, 12))], &[]), (2_000, 2_000));
        // Lundi matin et mardi après-midi : un jour en tout, pas deux.
        assert_eq!(
            deux(&[(h(2, 8), h(2, 12)), (h(3, 13), h(3, 18))], &[]),
            (1_000, 1_000)
        );
        // Matin et après-midi du même jour en deux plages : un jour.
        assert_eq!(
            deux(&[(h(2, 8), h(2, 12)), (h(2, 13), h(2, 18))], &[]),
            (1_000, 1_000)
        );
    }

    #[test]
    fn bornes_hors_du_temps_de_travail() {
        // Saisie du samedi 14 h au vendredi soir suivant : la semaine entière, sans demi-journée offerte.
        assert_eq!(deux(&[(h(7, 14), h(13, 18))], &[]), (6_000, 5_000));
        // Saisie du lundi au samedi midi : idem.
        assert_eq!(deux(&[(h(2, 0), h(7, 12))], &[]), (6_000, 5_000));
    }
}

/// Cas calculés à la main (calendrier 2026-2027).
#[cfg(test)]
mod tests_decompte_cp {
    use super::{conges_decomptes_milli, CONGES_OUVRABLES, CONGES_OUVRES};
    use chrono::{NaiveDate, NaiveDateTime};

    type Intervalle = (NaiveDateTime, NaiveDateTime);

    fn h(a: i32, m: u32, j: u32, heure: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(a, m, j)
            .unwrap()
            .and_hms_opt(heure, 0, 0)
            .unwrap()
    }
    fn nov(j: u32, de: u32, a: u32) -> Intervalle {
        (h(2026, 11, j, de), h(2026, 11, j, a))
    }
    /// (ouvrables, ouvrés), fériés chômés : 11/11, 15/8, 25/12, 1/1.
    fn compte(i: &[Intervalle]) -> (i64, i64) {
        let chomes = [(2026, 8, 15), (2026, 11, 11), (2026, 12, 25), (2027, 1, 1)]
            .into_iter()
            .map(|(a, m, j)| NaiveDate::from_ymd_opt(a, m, j).unwrap())
            .collect();
        (
            conges_decomptes_milli(i, CONGES_OUVRABLES, &chomes),
            conges_decomptes_milli(i, CONGES_OUVRES, &chomes),
        )
    }

    #[test]
    fn semaines_vendredis_et_feries() {
        // Lundi 2 au vendredi 6 : reprise le 9, samedi compté en ouvrables.
        assert_eq!(
            compte(&[(h(2026, 11, 2, 0), h(2026, 11, 7, 0))]),
            (6000, 5000)
        );
        assert_eq!(
            compte(&[(h(2026, 11, 9, 0), h(2026, 11, 14, 0))]),
            (5000, 4000)
        );
        assert_eq!(compte(&[nov(6, 8, 18)]), (2000, 1000));
        // Férié un samedi : en ouvrés, jamais plus que les 5/6 des ouvrables.
        assert_eq!(
            compte(&[(h(2026, 8, 10, 0), h(2026, 8, 15, 0))]),
            (5000, 4166)
        );
        // Noël et jour de l'an : 10 ouvrables, 8 ouvrés.
        assert_eq!(
            compte(&[(h(2026, 12, 21, 0), h(2027, 1, 2, 0))]),
            (10000, 8000)
        );
    }

    #[test]
    fn demi_journees_aux_extremites() {
        assert_eq!(compte(&[nov(2, 13, 18)]), (500, 500));
        assert_eq!(
            compte(&[(h(2026, 11, 5, 13), h(2026, 11, 6, 18))]),
            (2500, 1500)
        );
        assert_eq!(
            compte(&[(h(2026, 11, 2, 8), h(2026, 11, 4, 12))]),
            (2500, 2500)
        );
        assert_eq!(
            compte(&[(h(2026, 11, 6, 13), h(2026, 11, 9, 18))]),
            (2500, 1500)
        );
        assert_eq!(compte(&[nov(2, 8, 12), nov(2, 14, 18)]), (1000, 1000));
    }

    #[test]
    fn plages_discontinues() {
        assert_eq!(compte(&[nov(2, 8, 18), nov(5, 8, 18)]), (2000, 2000));
        assert_eq!(compte(&[nov(6, 8, 18), nov(9, 8, 18)]), (3000, 2000));
        assert_eq!(
            compte(&(2..=6).map(|j| nov(j, 8, 18)).collect::<Vec<_>>()),
            (6000, 5000)
        );
        // Demi-journées de jours qui se suivent : seules les demi-journées prises comptent.
        assert_eq!(
            compte(&[nov(2, 8, 12), nov(3, 8, 12), nov(4, 8, 12)]),
            (1500, 1500)
        );
        assert_eq!(compte(&[nov(2, 14, 18), nov(3, 14, 18)]), (1000, 1000));
        assert_eq!(compte(&[nov(2, 8, 18), nov(3, 8, 12)]), (1500, 1500));
        assert_eq!(compte(&[nov(2, 14, 18), nov(3, 8, 18)]), (1500, 1500));
    }
}

/// Écart de fin de période d'annualisation : positif = heures dues par le salarié, négatif = heures à rémunérer en plus.
pub fn ecart_annualisation(heures_annuelles_milli: i64, heures_faites_milli: i64) -> i64 {
    heures_annuelles_milli - heures_faites_milli
}

// ───────────────────────── RH4b : contrôles de la période (fonction pure, RHP-176) ─────────────────────────

/// Variable telle que la voit le contrôle.
#[derive(Clone, Debug)]
pub struct VariableCtl {
    pub salarie: uuid::Uuid,
    pub rubrique: String,
    /// `absence`, `heure`, `prime`, `retenue`, `transport`, `manuelle`… (origine de la rubrique).
    pub origine: String,
    /// `heure`, `jour` ou `centimes`.
    pub unite: String,
    pub quantite: i64,
    pub mois_fait: chrono::NaiveDate,
    pub source_type: String,
    pub source_id: Option<uuid::Uuid>,
    pub a_decision: bool,
    pub a_motif: bool,
}

/// Données de contexte du contrôle d'un salarié.
#[derive(Clone, Debug)]
pub struct SalarieCtl {
    pub salarie: uuid::Uuid,
    /// Plus sous contrat au premier jour de la période.
    pub sorti: bool,
    /// Heures demandées et non encore décidées sur le mois.
    pub heures_en_attente: u32,
    /// Total absolu des montants (centimes) du mois précédent, pour la comparaison.
    pub montants_mois_precedent: i64,
}

/// Seuils paramétrables (jamais en dur : R-RH53).
#[derive(Clone, Copy, Debug)]
pub struct SeuilsCtl {
    /// Écart toléré avec le mois précédent, en pourcents (paramètre S-4904).
    pub ecart_pct: i64,
    /// Heures du mois au-delà desquelles on alerte, en millièmes d'heure ([NV] juriste) ; `None` : pas de contrôle.
    pub heures_max_milli: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Anomalie {
    pub code: &'static str,
    /// `bloquante` ou `avertissement`.
    pub gravite: &'static str,
    pub salarie: uuid::Uuid,
    pub message: String,
}

/// Contrôles de la période ; rend les anomalies triées par (salarié, code). Les bloquantes empêchent l'arrêté tant
/// qu'elles ne sont pas motivées par la personne qui arrête.
pub fn controler_periode(
    variables: &[VariableCtl],
    salaries: &[SalarieCtl],
    seuils: SeuilsCtl,
) -> Vec<Anomalie> {
    let mut a: Vec<Anomalie> = Vec::new();
    let mut ajoute =
        |code: &'static str, gravite: &'static str, salarie: uuid::Uuid, message: &str| {
            if !a.iter().any(|x| x.code == code && x.salarie == salarie) {
                a.push(Anomalie {
                    code,
                    gravite,
                    salarie,
                    message: message.to_string(),
                });
            }
        };
    for v in variables {
        if v.origine == "prime" && !v.a_decision {
            ajoute(
                "prime_sans_decision",
                "bloquante",
                v.salarie,
                "une prime ou indemnité exige une décision de la direction",
            );
        }
        if v.source_type == "manuelle" && !v.a_motif {
            ajoute(
                "manuelle_sans_motif",
                "bloquante",
                v.salarie,
                "une variable saisie à la main est motivée",
            );
        }
    }
    // Double source : même salarié, rubrique, mois du fait et quantité, issus de sources distinctes.
    for (i, v) in variables.iter().enumerate() {
        if variables[..i].iter().any(|w| {
            w.salarie == v.salarie
                && w.rubrique == v.rubrique
                && w.mois_fait == v.mois_fait
                && w.quantite == v.quantite
                && (w.source_id != v.source_id || w.source_id.is_none())
        }) {
            ajoute(
                "double_source",
                "bloquante",
                v.salarie,
                "la même variable semble saisie deux fois",
            );
        }
    }
    for s in salaries {
        if s.heures_en_attente > 0 {
            ajoute(
                "heures_non_validees",
                "bloquante",
                s.salarie,
                "des heures demandées ne sont pas encore décidées",
            );
        }
        let propres: Vec<&VariableCtl> = variables
            .iter()
            .filter(|v| v.salarie == s.salarie)
            .collect();
        if s.sorti && !propres.is_empty() {
            ajoute(
                "variable_salarie_sorti",
                "avertissement",
                s.salarie,
                "variable sur un salarié qui n'est plus sous contrat",
            );
        }
        if let Some(max) = seuils.heures_max_milli {
            let h: i64 = propres
                .iter()
                .filter(|v| v.unite == "heure" && v.origine == "heure")
                .map(|v| v.quantite)
                .sum();
            if h > max {
                ajoute(
                    "heures_hors_limites",
                    "avertissement",
                    s.salarie,
                    "heures du mois au-delà de la limite paramétrée",
                );
            }
        }
        let montants: i64 = propres
            .iter()
            .filter(|v| v.unite == "centimes")
            .map(|v| v.quantite.abs())
            .sum();
        let ref_ = s.montants_mois_precedent;
        if ref_ > 0
            && seuils.ecart_pct > 0
            && (montants - ref_).abs() * 100 > ref_ * seuils.ecart_pct
        {
            ajoute(
                "ecart_mois_precedent",
                "avertissement",
                s.salarie,
                "écart important avec les montants du mois précédent",
            );
        }
    }
    a.sort_by(|x, y| (x.salarie, x.code).cmp(&(y.salarie, y.code)));
    a
}

// ───────────────────────── Recette parallèle (RH5, RH22) : comparaison avec le résultat officiel ─────────────────────────

/// Écart toléré sur une ligne de cotisation (K-RH2 : 0,01 €). Les totaux (K-RH1, K-RH3) se comparent au centime : aucune tolérance.
pub const TOLERANCE_LIGNE_CENTIMES: i64 = 1;

/// Une ligne d'un bulletin, d'un côté ou de l'autre de la comparaison.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LigneCmp {
    pub rubrique: String,
    pub base_centimes: i64,
    pub montant_sal_centimes: i64,
    pub montant_pat_centimes: i64,
}

/// Les montants d'un bulletin que la recette compare.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BulletinCmp {
    pub brut_centimes: i64,
    pub net_social_centimes: i64,
    pub net_imposable_centimes: i64,
    pub pas_centimes: i64,
    pub net_a_payer_centimes: i64,
    pub lignes: Vec<LigneCmp>,
}

/// Un écart constaté : `critere` vaut `K-RH1`, `K-RH2` ou `K-RH3` ; `champ` est le montant ou `rubrique.base|sal|pat`
/// (la rubrique seule quand elle manque d'un côté).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EcartCalc {
    pub critere: &'static str,
    pub champ: String,
    pub scolia: Option<i64>,
    pub officiel: Option<i64>,
}

impl EcartCalc {
    /// Écart en centimes (officiel moins ScolIA) ; absent quand une valeur manque d'un côté.
    pub fn ecart(&self) -> Option<i64> {
        Some(self.officiel? - self.scolia?)
    }
}

fn cumuler(l: &[LigneCmp]) -> std::collections::BTreeMap<&str, (i64, i64, i64)> {
    let mut m = std::collections::BTreeMap::new();
    for x in l {
        let e = m.entry(x.rubrique.as_str()).or_insert((0, 0, 0));
        e.0 += x.base_centimes;
        e.1 += x.montant_sal_centimes;
        e.2 += x.montant_pat_centimes;
    }
    m
}

/// Compare un bulletin de ScolIA et le bulletin officiel du même salarié. Ordre stable : net à payer (K-RH1), brut, net social,
/// net imposable, PAS (K-RH3), puis les lignes par rubrique (K-RH2). Une rubrique présente d'un seul côté est un écart.
pub fn comparer_bulletins(scolia: &BulletinCmp, officiel: &BulletinCmp) -> Vec<EcartCalc> {
    let mut v = Vec::new();
    let mut total = |critere: &'static str, champ: &str, s: i64, o: i64| {
        if s != o {
            v.push(EcartCalc {
                critere,
                champ: champ.to_string(),
                scolia: Some(s),
                officiel: Some(o),
            });
        }
    };
    total(
        "K-RH1",
        "net_a_payer",
        scolia.net_a_payer_centimes,
        officiel.net_a_payer_centimes,
    );
    total(
        "K-RH3",
        "brut",
        scolia.brut_centimes,
        officiel.brut_centimes,
    );
    total(
        "K-RH3",
        "net_social",
        scolia.net_social_centimes,
        officiel.net_social_centimes,
    );
    total(
        "K-RH3",
        "net_imposable",
        scolia.net_imposable_centimes,
        officiel.net_imposable_centimes,
    );
    total("K-RH3", "pas", scolia.pas_centimes, officiel.pas_centimes);
    let (a, b) = (cumuler(&scolia.lignes), cumuler(&officiel.lignes));
    let mut codes: Vec<&str> = a.keys().chain(b.keys()).copied().collect();
    codes.sort_unstable();
    codes.dedup();
    for r in codes {
        match (a.get(r), b.get(r)) {
            (Some(s), Some(o)) => {
                for (nom, sv, ov) in [("base", s.0, o.0), ("sal", s.1, o.1), ("pat", s.2, o.2)] {
                    if (sv - ov).abs() > TOLERANCE_LIGNE_CENTIMES {
                        v.push(EcartCalc {
                            critere: "K-RH2",
                            champ: format!("{r}.{nom}"),
                            scolia: Some(sv),
                            officiel: Some(ov),
                        });
                    }
                }
            }
            (Some(s), None) => v.push(EcartCalc {
                critere: "K-RH2",
                champ: r.to_string(),
                scolia: Some(s.1 + s.2),
                officiel: None,
            }),
            (None, Some(o)) => v.push(EcartCalc {
                critere: "K-RH2",
                champ: r.to_string(),
                scolia: None,
                officiel: Some(o.1 + o.2),
            }),
            (None, None) => {}
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nir_connu_valide_et_normalise() {
        assert_eq!(
            nir_valide("2 69 05 49 588 157 80").unwrap(),
            "269054958815780"
        );
        assert_eq!(nir_valide("269054958815780").unwrap(), "269054958815780");
    }

    #[test]
    fn nir_refuse_cle_fausse_longueur_et_premier_chiffre() {
        assert!(nir_valide("269054958815781").unwrap_err().contains("clé"));
        assert!(nir_valide("26905495881578").unwrap_err().contains("15"));
        assert!(nir_valide("969054958815780")
            .unwrap_err()
            .contains("commence"));
        assert!(nir_valide("2690549588157AB").is_err());
    }

    #[test]
    fn nir_refuse_une_cle_signee() {
        // Une clé attendue à un chiffre ne s'écrit pas `+5` : la valeur normalisée ne contiendrait pas que des chiffres.
        let base = (1..=999u32)
            .map(|i| format!("26905495{i:05}"))
            .find(|b| cle_nir(b).is_some_and(|c| c < 10))
            .expect("une base à clé courte");
        let cle = cle_nir(&base).unwrap();
        assert!(nir_valide(&format!("{base}{cle:02}")).is_ok());
        assert!(nir_valide(&format!("{base}+{cle}")).is_err());
    }

    #[test]
    fn nir_corse() {
        // 1 84 12 2A 004 001 : clé calculée sur le numéro avec 2A → 19 (soustraction de 1 000 000).
        let base = "1841 22A004001".replace(' ', "");
        let cle = cle_nir(&base).unwrap();
        assert!((1..=97).contains(&cle));
        let nir = format!("{base}{cle:02}");
        assert_eq!(nir_valide(&nir).unwrap(), nir);
        // 2B : autre clé.
        let base_b = "1841 22B004001".replace(' ', "");
        assert_ne!(cle_nir(&base_b), cle_nir(&base));
    }

    #[test]
    fn nir_masque_ne_garde_que_sexe_annee_et_cle() {
        let m = nir_masque("269054958815780");
        assert_eq!(m, "2 69 •• •• ••• ••• 80");
        assert!(!m.contains("0549"));
    }

    #[test]
    fn iban_valides_et_refus() {
        assert_eq!(
            iban_valide("FR76 3000 6000 0112 3456 7890 189").unwrap(),
            "FR7630006000011234567890189"
        );
        assert_eq!(
            iban_valide("de89 3704 0044 0532 0130 00").unwrap(),
            "DE89370400440532013000"
        );
        assert!(iban_valide("FR76 3000 6000 0112 3456 7890 188")
            .unwrap_err()
            .contains("clé"));
        assert!(iban_valide("FR76 3000").is_err());
        assert!(iban_valide("XX89 3704 0044 0532 0130 00")
            .unwrap_err()
            .contains("pays"));
        assert!(iban_valide("DE89 3704 0044 0532 0130 0")
            .unwrap_err()
            .contains("longueur"));
    }

    #[test]
    fn iban_masque_ne_garde_que_pays_et_fin() {
        let m = iban_masque("FR7630006000011234567890189");
        assert_eq!(m, "FR•• •••• •••• 0189");
        assert!(!m.contains("3000"));
    }

    #[test]
    fn acquisition_prorata_plafond() {
        assert_eq!(acquisition_mois(2_500, 30, 30, 0, None), 2_500);
        assert_eq!(acquisition_mois(2_500, 15, 30, 0, None), 1_250);
        assert_eq!(acquisition_mois(2_500, 1, 30, 0, None), 83);
        assert_eq!(acquisition_mois(2_500, 31, 30, 0, None), 2_500);
        assert_eq!(acquisition_mois(2_500, 30, 30, 29_000, Some(30_000)), 1_000);
        assert_eq!(acquisition_mois(2_500, 30, 30, 31_000, Some(30_000)), 0);
        assert_eq!(acquisition_mois(0, 30, 30, 0, None), 0);
        assert_eq!(acquisition_mois(2_500, 5, 0, 0, None), 0);
    }

    #[test]
    fn conges_ouvrables_et_ouvres() {
        use chrono::NaiveDate;
        let j = |m, d| NaiveDate::from_ymd_opt(2026, m, d).unwrap();
        // Fériés chômés de l'exemple : 14 juillet (mardi), 15 août (samedi), 25 décembre (vendredi).
        let chome = |x: NaiveDate| [j(7, 14), j(8, 15), j(12, 25)].contains(&x);
        let n = |du, au, mode| conges_pris_milli(du, au, mode, false, &chome);
        // Semaine entière : 6 ouvrables (samedi compris), 5 ouvrés.
        assert_eq!(n(j(6, 1), j(6, 5), "ouvrables"), 6_000);
        assert_eq!(n(j(6, 1), j(6, 5), "ouvres"), 5_000);
        // Un vendredi : reprise lundi, deux ouvrables.
        assert_eq!(n(j(6, 5), j(6, 5), "ouvrables"), 2_000);
        // Vendredi matin seulement : reprise le jour même.
        assert_eq!(
            conges_pris_milli(j(6, 5), j(6, 5), "ouvrables", true, &chome),
            1_000
        );
        // Commencé un samedi : on compte à partir du lundi.
        assert_eq!(n(j(6, 6), j(6, 9), "ouvrables"), 2_000);
        assert_eq!(n(j(6, 6), j(6, 7), "ouvrables"), 0);
        // Férié chômé en semaine : jamais décompté ; travaillé, il l'est.
        assert_eq!(n(j(7, 13), j(7, 17), "ouvrables"), 5_000);
        assert_eq!(n(j(7, 13), j(7, 17), "ouvres"), 4_000);
        assert_eq!(
            conges_pris_milli(j(7, 13), j(7, 17), "ouvres", false, &|_| false),
            5_000
        );
        // Férié chômé un samedi : en ouvrés, ramené à 5/6 des ouvrables (5 × 5/6).
        assert_eq!(n(j(8, 10), j(8, 14), "ouvrables"), 5_000);
        assert_eq!(n(j(8, 10), j(8, 14), "ouvres"), 4_166);
        // Conversion : arrondie en faveur du salarié.
        assert_eq!(convertir_conges(2_500, "ouvrables", "ouvres"), 2_084);
        assert_eq!(convertir_conges(30_000, "ouvrables", "ouvres"), 25_000);
        assert_eq!(convertir_conges(25_000, "ouvres", "ouvrables"), 30_000);
        assert_eq!(convertir_conges(-6_001, "ouvrables", "ouvres"), -5_000);
        assert_eq!(convertir_conges(7, "ouvres", "ouvres"), 7);
    }

    #[test]
    fn jours_ouvres_et_ecart() {
        let d = |m, j| chrono::NaiveDate::from_ymd_opt(2026, m, j).unwrap();
        assert_eq!(jours_ouvres(d(12, 7), d(12, 11)), 5);
        assert_eq!(jours_ouvres(d(12, 7), d(12, 13)), 5);
        assert_eq!(jours_ouvres(d(12, 12), d(12, 13)), 0);
        assert_eq!(jours_ouvres(d(12, 8), d(12, 7)), 0);
        assert_eq!(ecart_annualisation(1_607_000, 1_600_000), 7_000);
        assert_eq!(ecart_annualisation(1_607_000, 1_610_000), -3_000);
    }

    fn var(s: uuid::Uuid, rub: &str, origine: &str, unite: &str, q: i64) -> VariableCtl {
        VariableCtl {
            salarie: s,
            rubrique: rub.into(),
            origine: origine.into(),
            unite: unite.into(),
            quantite: q,
            mois_fait: chrono::NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
            source_type: "absp_element".into(),
            source_id: Some(uuid::Uuid::new_v4()),
            a_decision: false,
            a_motif: false,
        }
    }
    fn ctx(s: uuid::Uuid) -> SalarieCtl {
        SalarieCtl {
            salarie: s,
            sorti: false,
            heures_en_attente: 0,
            montants_mois_precedent: 0,
        }
    }
    const SEUILS: SeuilsCtl = SeuilsCtl {
        ecart_pct: 50,
        heures_max_milli: Some(10_000),
    };
    fn codes(a: &[Anomalie]) -> Vec<&'static str> {
        a.iter().map(|x| x.code).collect()
    }

    #[test]
    fn controles_se_declenchent_et_se_taisent() {
        let s = uuid::Uuid::new_v4();
        // Cas sain : aucune anomalie.
        let ok = vec![var(s, "absp_maladie_j", "absence", "jour", 3_000)];
        assert!(controler_periode(&ok, &[ctx(s)], SEUILS).is_empty());
        // Prime sans décision : bloquante ; avec décision : rien.
        let mut p = var(s, "prime", "prime", "centimes", 10_000);
        p.source_type = "decision".into();
        p.source_id = None;
        let r = controler_periode(std::slice::from_ref(&p), &[ctx(s)], SEUILS);
        assert_eq!(codes(&r), ["prime_sans_decision"]);
        assert_eq!(r[0].gravite, "bloquante");
        p.a_decision = true;
        assert!(controler_periode(&[p], &[ctx(s)], SEUILS).is_empty());
        // Manuelle sans motif.
        let mut m = var(s, "retenue", "retenue", "centimes", 5_000);
        m.source_type = "manuelle".into();
        m.source_id = None;
        assert_eq!(
            codes(&controler_periode(
                std::slice::from_ref(&m),
                &[ctx(s)],
                SEUILS
            )),
            ["manuelle_sans_motif"]
        );
        m.a_motif = true;
        assert!(controler_periode(&[m], &[ctx(s)], SEUILS).is_empty());
        // Double source.
        let v1 = var(s, "absp_maladie_j", "absence", "jour", 3_000);
        let v2 = var(s, "absp_maladie_j", "absence", "jour", 3_000);
        assert_eq!(
            codes(&controler_periode(&[v1.clone(), v2], &[ctx(s)], SEUILS)),
            ["double_source"]
        );
        let mut v3 = var(s, "absp_maladie_j", "absence", "jour", 2_000);
        v3.source_id = v1.source_id;
        assert!(controler_periode(&[v1, v3], &[ctx(s)], SEUILS).is_empty());
        // Heures non décidées.
        let mut c = ctx(s);
        c.heures_en_attente = 2;
        assert_eq!(
            codes(&controler_periode(&[], &[c], SEUILS)),
            ["heures_non_validees"]
        );
        // Salarié sorti avec variable : avertissement ; sans variable : rien.
        let mut c = ctx(s);
        c.sorti = true;
        assert!(controler_periode(&[], std::slice::from_ref(&c), SEUILS).is_empty());
        let r = controler_periode(&[var(s, "x", "absence", "jour", 1_000)], &[c], SEUILS);
        assert_eq!(codes(&r), ["variable_salarie_sorti"]);
        assert_eq!(r[0].gravite, "avertissement");
        // Heures hors limites ; sans limite, rien.
        let h = var(s, "rh_heure_supplementaire", "heure", "heure", 12_000);
        assert_eq!(
            codes(&controler_periode(
                std::slice::from_ref(&h),
                &[ctx(s)],
                SEUILS
            )),
            ["heures_hors_limites"]
        );
        assert!(controler_periode(
            &[h],
            &[ctx(s)],
            SeuilsCtl {
                heures_max_milli: None,
                ..SEUILS
            }
        )
        .is_empty());
        // Écart avec le mois précédent : au-dessus du seuil seulement.
        let mut c = ctx(s);
        c.montants_mois_precedent = 10_000;
        let grand = var(s, "prime", "retenue", "centimes", 16_000);
        assert_eq!(
            codes(&controler_periode(
                &[grand],
                std::slice::from_ref(&c),
                SEUILS
            )),
            ["ecart_mois_precedent"]
        );
        let petit = var(s, "prime", "retenue", "centimes", 14_000);
        assert!(controler_periode(&[petit], &[c], SEUILS).is_empty());
    }

    fn bul(net: i64, lignes: Vec<LigneCmp>) -> BulletinCmp {
        BulletinCmp {
            brut_centimes: 250_000,
            net_social_centimes: 200_000,
            net_imposable_centimes: 205_000,
            pas_centimes: 10_000,
            net_a_payer_centimes: net,
            lignes,
        }
    }

    fn lig(r: &str, base: i64, sal: i64, pat: i64) -> LigneCmp {
        LigneCmp {
            rubrique: r.into(),
            base_centimes: base,
            montant_sal_centimes: sal,
            montant_pat_centimes: pat,
        }
    }

    #[test]
    fn bulletins_identiques_sans_ecart() {
        let l = vec![lig("vieillesse", 250_000, 17_000, 21_000)];
        assert!(comparer_bulletins(&bul(190_000, l.clone()), &bul(190_000, l)).is_empty());
    }

    #[test]
    fn net_a_payer_au_centime_et_lignes_a_un_centime() {
        let s = bul(190_000, vec![lig("vieillesse", 250_000, 17_000, 21_000)]);
        let o = bul(190_001, vec![lig("vieillesse", 250_000, 17_001, 21_002)]);
        let e = comparer_bulletins(&s, &o);
        // K-RH1 : un centime suffit ; K-RH2 : un centime est toléré, deux ne le sont pas.
        assert_eq!(e.len(), 2, "{e:?}");
        assert_eq!(
            (e[0].critere, e[0].champ.as_str(), e[0].ecart()),
            ("K-RH1", "net_a_payer", Some(1))
        );
        assert_eq!(
            (e[1].critere, e[1].champ.as_str(), e[1].ecart()),
            ("K-RH2", "vieillesse.pat", Some(2))
        );
    }

    #[test]
    fn totaux_k_rh3_et_rubrique_manquante() {
        let mut o = bul(190_000, vec![lig("csg", 1, 100, 0)]);
        o.brut_centimes += 5;
        o.pas_centimes -= 1;
        let s = bul(190_000, vec![lig("vieillesse", 1, 100, 0)]);
        let e = comparer_bulletins(&s, &o);
        let noms: Vec<_> = e.iter().map(|x| (x.critere, x.champ.as_str())).collect();
        assert_eq!(
            noms,
            [
                ("K-RH3", "brut"),
                ("K-RH3", "pas"),
                ("K-RH2", "csg"),
                ("K-RH2", "vieillesse")
            ]
        );
        assert_eq!(e[2].scolia, None);
        assert_eq!(e[3].officiel, None);
        assert_eq!(e[2].ecart(), None);
    }

    #[test]
    fn lignes_dupliquees_cumulees() {
        let s = bul(1, vec![lig("prime", 0, 100, 0), lig("prime", 0, 50, 0)]);
        let o = bul(1, vec![lig("prime", 0, 150, 0)]);
        assert!(comparer_bulletins(&s, &o).is_empty());
    }
}
