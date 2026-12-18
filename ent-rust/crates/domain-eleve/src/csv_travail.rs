//! Cellules des exports CSV « de travail » (socle 9, lot X0).
//!
//! Ces exports ne sont **pas** des fichiers officiels : ni LSU, ni LSL, ni Notanet, ni ONDE,
//! ni Parcoursup ne les acceptent tels quels. Ils servent à relire et à corriger les données
//! avant une saisie ou un dépôt par le canal officiel. Le seul point commun, ici : protéger
//! la cellule d'une injection de formule et d'un séparateur parasite.

/// Mention à porter par tout écran, tout nom de fichier ou toute réponse d'API qui propose un de
/// ces CSV (jamais « export LSU », « export Parcoursup »… sans ce qualificatif).
pub const MENTION_EXPORT_TRAVAIL: &str = "export de travail (non officiel)";

/// Échappement CSV (séparateur `;`) **et** neutralisation de l'injection de formule : une
/// cellule qui commence par `=`, `+`, `-`, `@`, tabulation ou retour chariot serait interprétée
/// comme une formule par un tableur ; on la préfixe d'une apostrophe.
pub fn cellule_csv(s: &str) -> String {
    let proteger = s.starts_with(['=', '+', '-', '@', '\t', '\r']);
    let s = if proteger {
        format!("'{s}")
    } else {
        s.to_string()
    };
    if s.contains(';') || s.contains('"') || s.contains('\n') || s.contains('\r') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formule_neutralisee() {
        for d in ["=1+1", "+1", "-1", "@SUM(A1)", "\tx", "\rx"] {
            assert!(cellule_csv(d).trim_matches('"').starts_with('\''), "{d}");
        }
    }

    #[test]
    fn separateur_guillemet_et_saut_de_ligne() {
        assert_eq!(cellule_csv("a;b"), "\"a;b\"");
        assert_eq!(cellule_csv("a\"b"), "\"a\"\"b\"");
        assert_eq!(cellule_csv("a\nb"), "\"a\nb\"");
        assert_eq!(cellule_csv("simple"), "simple");
    }
}
