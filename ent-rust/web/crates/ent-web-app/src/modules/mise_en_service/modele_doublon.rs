//! Comparaison avec l'outil officiel (MS7) : lecture du fichier, tendance, bilan. Sans vue.

use ent_types::doublon::{
    libelle_ecart, libelle_indicateur, DepotVue, EcartVue, MesNotesComparees, DOMAINES_DOUBLON,
};
use ent_web_ui::{Niveau, TonEtat};

/// Texte d'un tableau exporté : UTF-8, sinon l'encodage des anciens logiciels sous Windows (les accents restent lisibles).
/// Ce que le professeur lit d'abord.
pub fn phrase_mes_notes(r: &MesNotesComparees) -> (String, Niveau) {
    match (r.elements, r.ecarts.len()) {
        (_, 0) => (
            format!("Tout concorde : {} élève(s) comparé(s).", r.elements),
            Niveau::Succes,
        ),
        (n, 1) => (
            format!("Une différence sur {n} élève(s) comparé(s)."),
            Niveau::Avertissement,
        ),
        (n, e) => (
            format!("{e} différences sur {n} élève(s) comparé(s)."),
            Niveau::Avertissement,
        ),
    }
}

pub fn decoder(octets: &[u8]) -> String {
    if let Ok(t) = std::str::from_utf8(octets) {
        return t.to_string();
    }
    octets
        .iter()
        .map(|o| match o {
            0x80 => '€',
            0x85 => '…',
            0x8C => 'Œ',
            0x91 | 0x92 => '\'',
            0x93 | 0x94 => '"',
            0x96 | 0x97 => '-',
            0x9C => 'œ',
            o => char::from(*o),
        })
        .collect()
}

pub fn ton_taux(taux: i32) -> TonEtat {
    match taux {
        100 => TonEtat::Ok,
        95..=99 => TonEtat::Info,
        80..=94 => TonEtat::Avertissement,
        _ => TonEtat::Mal,
    }
}

/// Où en est un domaine : première et dernière comparaison, nombre de comparaisons, écarts à traiter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bilan {
    pub titre: &'static str,
    pub premier: i32,
    pub dernier: i32,
    pub fois: usize,
    pub ouverts: i64,
}

/// `depots` : du plus récent au plus ancien.
pub fn bilan(depots: &[DepotVue]) -> Vec<Bilan> {
    DOMAINES_DOUBLON
        .iter()
        .filter_map(|(code, titre, _)| {
            let l: Vec<&DepotVue> = depots.iter().filter(|d| d.domaine == *code).collect();
            Some(Bilan {
                titre,
                premier: l.last()?.taux(),
                dernier: l.first()?.taux(),
                fois: l.len(),
                ouverts: l.iter().map(|d| d.ecarts_ouverts).sum(),
            })
        })
        .collect()
}

pub fn phrase_bilan(b: &Bilan) -> String {
    let ouverts = match b.ouverts {
        0 => "aucun écart à traiter".to_string(),
        1 => "un écart à traiter".to_string(),
        n => format!("{n} écarts à traiter"),
    };
    if b.fois < 2 {
        return format!("Une comparaison, {ouverts}.");
    }
    let sens = match b.dernier - b.premier {
        0 => "stable".to_string(),
        d if d > 0 => format!("en hausse depuis la première fois ({} %)", b.premier),
        _ => format!("en baisse depuis la première fois ({} %)", b.premier),
    };
    format!("{} comparaisons, {sens}, {ouverts}.", b.fois)
}

/// « ScolIA : 3 · Outil officiel : 5 ».
pub fn valeurs(e: &EcartVue) -> Option<String> {
    let dire = |v: &Option<String>| v.clone().unwrap_or_else(|| "rien".into());
    (e.valeur_scolia.is_some() || e.valeur_officiel.is_some()).then(|| {
        format!(
            "ScolIA : {} · Outil officiel : {}",
            dire(&e.valeur_scolia),
            dire(&e.valeur_officiel)
        )
    })
}

pub fn etat_ecart(etat: &str) -> (&'static str, TonEtat) {
    match etat {
        "explique" => ("Expliqué", TonEtat::Ok),
        "signale" => ("Signalé à ScolIA", TonEtat::Info),
        _ => ("À traiter", TonEtat::Avertissement),
    }
}

/// Qui prévient les familles d'une absence : jamais les deux outils (R-MSE9).
pub fn qui_avise(regime: &str, scolia_avise: bool) -> &'static str {
    match (regime, scolia_avise) {
        ("officiel", _) => "ScolIA est en usage réel pour les absences : c'est elle qui prévient les familles.",
        (_, true) => "ScolIA prévient les familles des absences. Coupez ces avis dans l'ancien logiciel, sinon elles les reçoivent deux fois.",
        (_, false) => "L'ancien logiciel prévient les familles des absences. ScolIA se tait sur ce sujet.",
    }
}

/// « Effectif : absent de l'outil officiel » : le nom de ScolIA garde ses majuscules.
pub fn phrase_ecart(indicateur: &str, nature: &str) -> String {
    let n = libelle_ecart(nature);
    let mut c = n.chars();
    let suite = match c.next() {
        Some(p) if !n.starts_with("ScolIA") => p.to_lowercase().chain(c).collect(),
        _ => n.to_string(),
    };
    format!("{} : {suite}", libelle_indicateur(indicateur))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{DateTime, NaiveDate};

    #[test]
    fn l_ecart_se_lit_en_une_phrase() {
        assert_eq!(
            phrase_ecart("effectif", "absent_scolia"),
            "Effectif : absent de ScolIA"
        );
        assert_eq!(
            phrase_ecart("effectif", "scolia_plus"),
            "Effectif : ScolIA en compte plus"
        );
    }

    fn depot(domaine: &str, concordants: i32, ouverts: i64) -> DepotVue {
        let j = NaiveDate::from_ymd_opt(2027, 9, 6).unwrap();
        DepotVue {
            id: uuid::Uuid::nil(),
            domaine: domaine.into(),
            periode_debut: j,
            periode_fin: j,
            semaine: j,
            elements: 100,
            concordants,
            ecarts_ouverts: ouverts,
            depose_le: DateTime::UNIX_EPOCH,
            depose_par: "Direction".into(),
        }
    }

    #[test]
    fn bilan_des_notes_du_professeur() {
        let mut r = MesNotesComparees {
            elements: 28,
            concordants: 28,
            ecarts: Vec::new(),
        };
        assert!(phrase_mes_notes(&r).0.starts_with("Tout concorde"));
        r.ecarts.push(ent_types::doublon::EcartMesNotes {
            eleve: "X".into(),
            valeur_scolia: None,
            valeur_officiel: None,
            nature: "differentes".into(),
        });
        assert!(phrase_mes_notes(&r).0.starts_with("Une différence"));
    }

    #[test]
    fn un_export_windows_garde_ses_accents() {
        assert_eq!(decoder("Élève".as_bytes()), "Élève");
        assert_eq!(
            decoder(b"Pr\xe9nom;\xc9l\xe8ve;L\x92an"),
            "Prénom;Élève;L'an"
        );
    }

    #[test]
    fn bilan_du_plus_recent_au_plus_ancien() {
        let l = [
            depot("absences", 98, 2),
            depot("effectifs", 100, 0),
            depot("absences", 90, 1),
        ];
        let b = bilan(&l);
        assert_eq!(b.len(), 2, "rien pour les moyennes, jamais comparées");
        assert_eq!((b[1].premier, b[1].dernier, b[1].ouverts), (90, 98, 3));
        assert_eq!(
            phrase_bilan(&b[1]),
            "2 comparaisons, en hausse depuis la première fois (90 %), 3 écarts à traiter."
        );
        assert_eq!(
            phrase_bilan(&b[0]),
            "Une comparaison, aucun écart à traiter."
        );
    }

    #[test]
    fn un_seul_outil_previent() {
        assert!(qui_avise("doublon", true).contains("deux fois"));
        assert!(qui_avise("doublon", false).contains("se tait"));
        assert!(qui_avise("officiel", false).starts_with("ScolIA est en usage réel"));
    }

    #[test]
    fn cent_pour_cent_seulement_sans_ecart() {
        assert_eq!(ton_taux(100), TonEtat::Ok);
        assert_ne!(ton_taux(99), TonEtat::Ok);
    }
}
