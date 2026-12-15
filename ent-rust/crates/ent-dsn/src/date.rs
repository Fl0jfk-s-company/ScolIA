//! Dates civiles sans dépendance : validité, jour de la semaine, ajout de jours, jours fériés français.

/// Date du calendrier grégorien.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    pub annee: i32,
    pub mois: u8,
    pub jour: u8,
}

pub fn bissextile(annee: i32) -> bool {
    (annee % 4 == 0 && annee % 100 != 0) || annee % 400 == 0
}

pub fn jours_dans_mois(annee: i32, mois: u8) -> u8 {
    match mois {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if bissextile(annee) => 29,
        2 => 28,
        _ => 0,
    }
}

impl Date {
    /// `None` si la date n'existe pas.
    pub fn new(annee: i32, mois: u8, jour: u8) -> Option<Date> {
        if !(1900..=2200).contains(&annee) || jour == 0 || jour > jours_dans_mois(annee, mois) {
            return None;
        }
        Some(Date { annee, mois, jour })
    }

    /// Format de la DSN : `jjmmaaaa`.
    pub fn jjmmaaaa(&self) -> String {
        format!("{:02}{:02}{:04}", self.jour, self.mois, self.annee)
    }

    /// Lit le format `jjmmaaaa` ; `None` si le texte n'a pas ce format ou si la date n'existe pas.
    pub fn lire(texte: &str) -> Option<Date> {
        if texte.len() != 8 || !texte.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let j: u8 = texte[0..2].parse().ok()?;
        let m: u8 = texte[2..4].parse().ok()?;
        let a: i32 = texte[4..8].parse().ok()?;
        Date::new(a, m, j)
    }

    /// Nombre de jours depuis le 1er janvier 1970 (algorithme de Howard Hinnant).
    fn jours_civils(&self) -> i64 {
        let a = i64::from(self.annee) - i64::from(self.mois <= 2);
        let ere = a.div_euclid(400);
        let yoe = a - ere * 400;
        let m = i64::from(self.mois);
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(self.jour) - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        ere * 146_097 + doe - 719_468
    }

    fn depuis_jours_civils(z: i64) -> Date {
        let z = z + 719_468;
        let ere = z.div_euclid(146_097);
        let doe = z - ere * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let y = yoe + ere * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let jour = (doy - (153 * mp + 2) / 5 + 1) as u8;
        let mois = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
        let annee = (y + i64::from(mois <= 2)) as i32;
        Date { annee, mois, jour }
    }

    pub fn ajouter_jours(&self, n: i64) -> Date {
        Date::depuis_jours_civils(self.jours_civils() + n)
    }

    /// 0 = lundi … 6 = dimanche.
    pub fn jour_semaine(&self) -> u8 {
        // le 1er janvier 1970 était un jeudi (3)
        ((self.jours_civils() + 3).rem_euclid(7)) as u8
    }

    /// Ajoute des mois en ramenant le jour à la fin du mois d'arrivée si besoin (31 janvier + 1 mois = 28 ou 29 février).
    pub fn ajouter_mois(&self, n: i32) -> Date {
        let total = self.annee * 12 + i32::from(self.mois) - 1 + n.clamp(-12_000, 12_000);
        let annee = total.div_euclid(12);
        let mois = (total.rem_euclid(12) + 1) as u8;
        Date {
            annee,
            mois,
            jour: self.jour.min(jours_dans_mois(annee, mois)),
        }
    }

    pub fn dernier_jour_du_mois(&self) -> Date {
        Date {
            annee: self.annee,
            mois: self.mois,
            jour: jours_dans_mois(self.annee, self.mois),
        }
    }
}

/// Dimanche de Pâques (algorithme de Meeus, Jones et Butcher).
pub fn paques(annee: i32) -> Date {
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
    Date {
        annee,
        mois: mois as u8,
        jour: jour as u8,
    }
}

/// Jours fériés légaux de la France métropolitaine.
pub fn jours_feries(annee: i32) -> Vec<Date> {
    let p = paques(annee);
    let fixe = |m, j| Date {
        annee,
        mois: m,
        jour: j,
    };
    vec![
        fixe(1, 1),
        p.ajouter_jours(1),
        fixe(5, 1),
        fixe(5, 8),
        p.ajouter_jours(39),
        p.ajouter_jours(50),
        fixe(7, 14),
        fixe(8, 15),
        fixe(11, 1),
        fixe(11, 11),
        fixe(12, 25),
    ]
}

pub fn est_ouvre(d: &Date) -> bool {
    d.jour_semaine() < 5 && !jours_feries(d.annee).contains(d)
}
