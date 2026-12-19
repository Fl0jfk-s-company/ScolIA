//! Validation de la sortie du modèle (lot CH4b, R-CH5, R-CH48). Le modèle **reformule ce qu'on lui a donné** : tout jeton, tout nombre et toute
//! date de la sortie doivent venir des sources. Sinon la sortie est rejetée et la réponse déterministe prend le relais. Les liens externes sont
//! supprimés, le rendu est du **texte**, jamais du HTML.

use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RejetSortie {
    Vide,
    TropLongue,
    JetonInconnu(String),
    NombreInvente(String),
}

pub const SORTIE_MAX_CARACTERES: usize = 4000;

/// Ce que la sortie a le droit de contenir : jetons et nombres des sources, et rien d'autre.
#[derive(Debug, Default, Clone)]
pub struct Sources {
    jetons: HashSet<String>,
    nombres: HashSet<String>,
}

fn est_jeton(m: &str) -> bool {
    match m.rsplit_once('_') {
        Some((p, n)) => {
            !p.is_empty()
                && p.chars().all(|c| c.is_ascii_uppercase() || c == '_')
                && !n.is_empty()
                && n.chars().all(|c| c.is_ascii_digit())
        }
        None => m == "PERSONNE_INCONNUE",
    }
}

/// Jetons (`ELEVE_3`) d'un texte, et le texte privé de ces jetons (les chiffres d'un jeton ne sont pas des nombres).
fn extraire_jetons(texte: &str) -> (Vec<String>, String) {
    let mut jetons = Vec::new();
    let mut sans = String::with_capacity(texte.len());
    let mut run = String::new();
    for c in texte.chars().chain(std::iter::once('\u{0}')) {
        if c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_' {
            run.push(c);
            continue;
        }
        if est_jeton(&run) {
            jetons.push(std::mem::take(&mut run));
            sans.push(' ');
        } else {
            sans.push_str(&run);
            run.clear();
        }
        if c != '\u{0}' {
            sans.push(c);
        }
    }
    (jetons, sans)
}

/// Groupes numériques (`12`, `12,5`, `03/12/2026`, `14:30`).
fn extraire_nombres(texte: &str) -> Vec<String> {
    let mut nombres = Vec::new();
    let mut num = String::new();
    for c in texte.chars().chain(std::iter::once(' ')) {
        if c.is_ascii_digit() || (matches!(c, ',' | '.' | '/' | ':' | '-') && !num.is_empty()) {
            num.push(c);
        } else if !num.is_empty() {
            let n = num.trim_end_matches([',', '.', '/', ':', '-']).to_owned();
            if !n.is_empty() {
                nombres.push(n);
            }
            num.clear();
        }
    }
    nombres
}

impl Sources {
    pub fn new() -> Self {
        Self::default()
    }

    /// Ajoute un texte source (vue rendue par un service, question de la personne) : ses jetons et ses nombres deviennent permis.
    pub fn ajouter(&mut self, texte: &str) {
        let (jetons, sans) = extraire_jetons(texte);
        self.jetons.extend(jetons);
        self.nombres.extend(extraire_nombres(&sans));
    }

    pub fn ajouter_jeton(&mut self, jeton: &str) {
        self.jetons.insert(jeton.to_owned());
    }
}

/// Retire les liens externes (`http://`, `https://`, `www.`, `[texte](lien)`) et les chevrons : le rendu est du texte.
pub fn nettoyer(sortie: &str) -> String {
    let mut s = String::new();
    let mut reste = sortie;
    // Liens markdown : on garde le texte, on retire la cible.
    while let Some(i) = reste.find("](") {
        let avant = &reste[..i];
        let Some(fin) = reste[i + 2..].find(')') else {
            break;
        };
        let (debut, _) = match avant.rfind('[') {
            Some(d) => (&avant[..d], &avant[d + 1..]),
            None => (avant, ""),
        };
        let texte_lien = avant.rfind('[').map(|d| &avant[d + 1..]).unwrap_or("");
        s.push_str(debut);
        s.push_str(texte_lien);
        reste = &reste[i + 2 + fin + 1..];
    }
    s.push_str(reste);
    let s: String = s
        .split(' ')
        .map(|m| {
            let l = m.to_lowercase();
            if l.starts_with("http://")
                || l.starts_with("https://")
                || l.starts_with("www.")
                || l.starts_with("ftp://")
            {
                "[lien retiré]"
            } else {
                m
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    s.replace(['<', '>'], "")
}

/// Valide et nettoie une sortie de modèle. `Ok` : texte prêt (avec jetons, à restituer ensuite).
pub fn valider(sortie: &str, sources: &Sources) -> Result<String, RejetSortie> {
    let propre = nettoyer(sortie.trim());
    if propre.trim().is_empty() {
        return Err(RejetSortie::Vide);
    }
    if propre.chars().count() > SORTIE_MAX_CARACTERES {
        return Err(RejetSortie::TropLongue);
    }
    let (jetons, sans) = extraire_jetons(&propre);
    for j in jetons {
        if !sources.jetons.contains(&j) {
            return Err(RejetSortie::JetonInconnu(j));
        }
    }
    for n in extraire_nombres(&sans) {
        if !sources.nombres.contains(&n) {
            return Err(RejetSortie::NombreInvente(n));
        }
    }
    Ok(propre)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sources() -> Sources {
        let mut s = Sources::new();
        s.ajouter("ELEVE_1 : 3 absences non justifiées depuis le 03/12/2026, moyenne 12,5 ; ELEVE_2 : 1 retard à 08:05.");
        s
    }

    #[test]
    fn une_reformulation_fidele_passe() {
        let r = valider(
            "ELEVE_1 a 3 absences non justifiées (moyenne 12,5). ELEVE_2 a eu 1 retard à 08:05.",
            &sources(),
        );
        assert!(r.is_ok(), "{r:?}");
    }

    #[test]
    fn un_jeton_inconnu_est_rejete() {
        assert_eq!(
            valider("ELEVE_9 a 3 absences", &sources()),
            Err(RejetSortie::JetonInconnu("ELEVE_9".into()))
        );
        assert!(matches!(
            valider("PROF_1 a 3 absences", &sources()),
            Err(RejetSortie::JetonInconnu(_))
        ));
    }

    #[test]
    fn un_nombre_invente_est_rejete() {
        assert_eq!(
            valider("ELEVE_1 a 7 absences", &sources()),
            Err(RejetSortie::NombreInvente("7".into()))
        );
        assert!(matches!(
            valider("ELEVE_1 a eu 13,5 de moyenne", &sources()),
            Err(RejetSortie::NombreInvente(_))
        ));
        assert!(matches!(
            valider("depuis le 04/12/2026, ELEVE_1", &sources()),
            Err(RejetSortie::NombreInvente(_))
        ));
    }

    #[test]
    fn les_chiffres_d_un_jeton_ne_sont_pas_des_nombres() {
        let mut s = Sources::new();
        s.ajouter("ELEVE_1 est présent.");
        assert!(valider("ELEVE_1 est présent.", &s).is_ok());
    }

    #[test]
    fn les_liens_externes_sont_retires() {
        let mut s = Sources::new();
        s.ajouter("ELEVE_1");
        let r = valider(
            "Voir https://evil.test/x et [ici](https://evil.test) pour ELEVE_1 <b>ok</b>",
            &s,
        )
        .unwrap();
        assert!(
            !r.contains("evil.test")
                && !r.contains('<')
                && r.contains("ici")
                && r.contains("ELEVE_1"),
            "{r}"
        );
    }

    #[test]
    fn vide_et_trop_long() {
        assert_eq!(valider("   ", &sources()), Err(RejetSortie::Vide));
        assert_eq!(
            valider(&"a".repeat(SORTIE_MAX_CARACTERES + 1), &sources()),
            Err(RejetSortie::TropLongue)
        );
    }
}
