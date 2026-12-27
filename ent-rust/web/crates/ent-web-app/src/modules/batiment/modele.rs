//! Logique d'écran pure du bâtiment : compteurs, regroupement, libellés.

use chrono::NaiveDate;
use ent_types::batiment::{libelle_de, ControleDto, PassageDto, FAMILLES};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Compteurs {
    pub en_retard: usize,
    pub bientot: usize,
    pub reserves: i64,
    pub a_dater: usize,
}

/// Les contrôles désactivés ne comptent pas.
pub fn compteurs(l: &[ControleDto]) -> Compteurs {
    let mut c = Compteurs::default();
    for x in l.iter().filter(|x| x.actif) {
        match x.etat.as_str() {
            "en_retard" => c.en_retard += 1,
            "bientot" => c.bientot += 1,
            "a_dater" => c.a_dater += 1,
            _ => {}
        }
        c.reserves += x.reserves_ouvertes;
    }
    c
}

/// Groupes par famille, dans l'ordre du catalogue ; familles vides absentes.
pub fn par_famille(l: Vec<ControleDto>) -> Vec<(&'static str, Vec<ControleDto>)> {
    FAMILLES
        .iter()
        .filter_map(|(code, libelle)| {
            let v: Vec<_> = l.iter().filter(|c| c.famille == *code).cloned().collect();
            (!v.is_empty()).then_some((*libelle, v))
        })
        .collect()
}

/// Passages que l'on peut encore corriger : un passage déjà corrigé ne l'est pas deux fois.
pub fn corrigeables(l: &[PassageDto]) -> Vec<PassageDto> {
    l.iter().filter(|p| !p.corrige).cloned().collect()
}

pub fn libelle_etat(etat: &str) -> &'static str {
    libelle_de(
        &[
            ("a_dater", "À dater"),
            ("en_retard", "En retard"),
            ("bientot", "Bientôt"),
            ("a_jour", "À jour"),
        ],
        etat,
    )
}

pub fn jour(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

/// « 12 » → `Some(12)`, vide → `Some(None)`, autre → `None`.
pub fn periodicite(s: &str) -> Option<Option<i32>> {
    let s = s.trim();
    if s.is_empty() {
        return Some(None);
    }
    s.parse().ok().filter(|m| (1..=600).contains(m)).map(Some)
}

pub fn date_saisie(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok()
}

pub fn ligne_controle(c: &ControleDto) -> String {
    let mut s = vec![libelle_etat(&c.etat).to_string()];
    if let Some(d) = c.prochaine_le {
        s.push(format!("prochaine le {}", jour(d)));
    }
    if let Some(b) = &c.batiment_libelle {
        s.push(if c.batiment_ferme {
            format!("{b} (bâtiment fermé)")
        } else {
            b.clone()
        });
    }
    if let Some(r) = &c.responsable_nom {
        s.push(r.clone());
    }
    if c.reserves_ouvertes > 0 {
        s.push(format!("{} réserve(s) à lever", c.reserves_ouvertes));
    }
    if !c.actif {
        s.push("désactivé".into());
    }
    s.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(famille: &str, etat: &str, actif: bool) -> ControleDto {
        ControleDto {
            id: Default::default(),
            batiment_id: None,
            batiment_libelle: None,
            batiment_ferme: false,
            famille: famille.into(),
            libelle: "x".into(),
            modele_code: None,
            periodicite_mois: None,
            prochaine_le: None,
            rappel_jours: 60,
            responsable_user_id: None,
            responsable_nom: None,
            prestataire: None,
            reference_texte: None,
            cg_contrat_id: None,
            actif,
            version: 1,
            etat: etat.into(),
            reserves_ouvertes: 1,
        }
    }

    #[test]
    fn compteurs_ignorent_les_desactives_et_familles_dans_l_ordre() {
        let l = vec![
            c("eau", "en_retard", true),
            c("incendie", "a_dater", true),
            c("eau", "bientot", false),
        ];
        assert_eq!(
            compteurs(&l),
            Compteurs {
                en_retard: 1,
                bientot: 0,
                reserves: 2,
                a_dater: 1
            }
        );
        let g: Vec<_> = par_famille(l).into_iter().map(|g| g.0).collect();
        assert_eq!(g, ["Incendie", "Eau"]);
    }

    #[test]
    fn saisie_de_periodicite() {
        assert_eq!(periodicite(" "), Some(None));
        assert_eq!(periodicite("12"), Some(Some(12)));
        assert_eq!(periodicite("0"), None);
        assert_eq!(periodicite("un an"), None);
    }
}
