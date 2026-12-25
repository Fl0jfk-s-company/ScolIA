//! Arithmétique de la paie : entiers seulement (centimes, millionièmes), arrondi au centime « demi vers l'extérieur »,
//! puissance fractionnaire déterministe en virgule fixe (jamais de flottant : mêmes entrées, mêmes sorties, partout, R-RH51).

/// Un taux ou un coefficient de 1 (100 %) en millionièmes.
pub const UN: i64 = 1_000_000;

/// Division arrondie « demi vers l'extérieur » (0,5 centime → 1 centime ; −0,5 → −1).
pub fn arrondi_div(num: i128, den: i128) -> i128 {
    debug_assert!(den > 0);
    let q = num / den;
    let r = num % den;
    if r.abs() * 2 >= den {
        q + num.signum()
    } else {
        q
    }
}

fn en_i64(v: i128) -> i64 {
    i64::try_from(v).unwrap_or(if v < 0 { i64::MIN } else { i64::MAX })
}

/// `base × taux` (taux en millionièmes), arrondi au centime.
pub fn pm_de(base: i64, taux_pm: i64) -> i64 {
    en_i64(arrondi_div(base as i128 * taux_pm as i128, UN as i128))
}

/// `a × b / c`, arrondi au plus proche ; 0 si `c` est nul (le diviseur nul est un défaut d'entrée traité en amont).
pub fn rapport(a: i64, b: i64, c: i64) -> i64 {
    if c <= 0 {
        return 0;
    }
    en_i64(arrondi_div(a as i128 * b as i128, c as i128))
}

/// Arrondi au dix-millième le plus proche d'un coefficient en millionièmes (0,1234567 → 0,1235).
pub fn arrondi_dix_millieme(coef_pm: i64) -> i64 {
    en_i64(arrondi_div(coef_pm as i128, 100)) * 100
}

// --- puissance fractionnaire en virgule fixe (échelle 10^18) ---------------------------------------------------------------

const ECHELLE: i128 = 1_000_000_000_000_000_000;
const LN2: i128 = 693_147_180_559_945_309;

fn mul(a: i128, b: i128) -> i128 {
    arrondi_div(a * b, ECHELLE)
}

/// ln(x) pour x dans ]0, +∞[ (x en échelle 10^18), résultat en échelle 10^18.
fn ln(x: i128) -> i128 {
    debug_assert!(x > 0);
    // Réduction : x = m × 2^k avec m dans [0,5 ; 1[ ou [1 ; 2[ → ln x = ln m + k ln 2.
    let mut m = x;
    let mut k: i128 = 0;
    while m >= 2 * ECHELLE {
        m /= 2;
        k += 1;
    }
    while m < ECHELLE / 2 {
        m *= 2;
        k -= 1;
    }
    // ln m = 2 atanh((m−1)/(m+1)), |z| ≤ 1/3.
    let z = arrondi_div((m - ECHELLE) * ECHELLE, m + ECHELLE);
    let z2 = mul(z, z);
    let mut terme = z;
    let mut somme = 0i128;
    let mut n: i128 = 1;
    while terme != 0 && n < 120 {
        somme += terme / n;
        terme = mul(terme, z2);
        n += 2;
    }
    2 * somme + k * LN2
}

/// exp(−t) pour t ≥ 0 (échelle 10^18).
fn exp_neg(t: i128) -> i128 {
    debug_assert!(t >= 0);
    let k = t / LN2;
    if k >= 120 {
        return 0;
    }
    let r = t - k * LN2; // dans [0, ln 2[
                         // e^(−r) = Σ (−r)^n / n!
    let mut terme = ECHELLE;
    let mut somme = ECHELLE;
    for n in 1..40i128 {
        terme = mul(terme, r) / n;
        if n % 2 == 1 {
            somme -= terme;
        } else {
            somme += terme;
        }
        if terme == 0 {
            break;
        }
    }
    somme >> k
}

/// Échelle de la virgule fixe de `puissance_fixe` : 10^18.
pub const ECHELLE_FIXE: i128 = ECHELLE;

/// `base ^ exposant` pour une base dans [0 ; 1] **en virgule fixe 10^18** et un exposant ≥ 0 en millionièmes ; résultat en 10^18.
pub fn puissance_fixe(base_fp: i128, exposant_pm: i64) -> i128 {
    if exposant_pm <= 0 || base_fp >= ECHELLE {
        return ECHELLE;
    }
    if base_fp <= 0 {
        return 0;
    }
    let l = ln(base_fp); // ≤ 0
    let y = mul(-l, exposant_pm as i128 * (ECHELLE / UN as i128)); // ≥ 0
    exp_neg(y)
}

/// `base ^ exposant` pour une base dans [0 ; 1] et un exposant ≥ 0, tous deux en millionièmes ; résultat en millionièmes.
pub fn puissance_pm(base_pm: i64, exposant_pm: i64) -> i64 {
    let r = puissance_fixe(base_pm as i128 * (ECHELLE / UN as i128), exposant_pm);
    en_i64(arrondi_div(r, ECHELLE / UN as i128))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrondis_demi_vers_l_exterieur() {
        assert_eq!(pm_de(1, 500_000), 1);
        assert_eq!(pm_de(-1, 500_000), -1);
        assert_eq!(pm_de(1, 499_999), 0);
        assert_eq!(pm_de(100_000, 69_000), 6_900);
        assert_eq!(rapport(10, 1, 4), 3); // 2,5 → 3
        assert_eq!(rapport(10, 1, 0), 0);
    }

    #[test]
    fn dix_millieme() {
        assert_eq!(arrondi_dix_millieme(123_456), 123_500);
        assert_eq!(arrondi_dix_millieme(123_449), 123_400);
        assert_eq!(arrondi_dix_millieme(0), 0);
    }

    #[test]
    fn puissance() {
        // 0,5^1,75 = 0,297301779…
        assert_eq!(puissance_pm(500_000, 1_750_000), 297_302);
        // 0,25^1,75 = 0,088388347…
        assert_eq!(puissance_pm(250_000, 1_750_000), 88_388);
        // 0,01^1,75 = 0,000316227…
        assert_eq!(puissance_pm(10_000, 1_750_000), 316);
        assert_eq!(puissance_pm(UN, 1_750_000), UN);
        assert_eq!(puissance_pm(0, 1_750_000), 0);
        assert_eq!(puissance_pm(300_000, 0), UN);
        // 0,64^0,5 = 0,8
        assert_eq!(puissance_pm(640_000, 500_000), 800_000);
        // très petite base
        assert_eq!(puissance_pm(1, 1_750_000), 0);
    }
}
