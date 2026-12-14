//! Logique d'écran pure de « Mes aménagements » (sans Leptos ni réseau) : qui regarde quel élève, libellés des avis,
//! avis courant. Aucune règle de droit ici : le serveur décide (la famille ne reçoit jamais l'avis de l'élève).

use ent_types::inclusion::{MaMesureDto, AVIS_ELEVE};
use uuid::Uuid;

/// Qui consulte, d'après la sonde `mes-acces` (menu seulement) : l'élève passe son propre identifiant, la famille
/// choisit d'abord un enfant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lecteur {
    /// Compte élève lié : son identifiant d'élève.
    Eleve(Uuid),
    /// Compte famille : l'enfant se choisit dans la liste de ses enfants.
    Famille,
    /// Ni l'un ni l'autre : l'écran ne s'applique pas.
    Aucun,
}

/// `eleve_id` : celui que la session donne au compte élève ; `est_eleve` et `est_famille` : la sonde.
pub fn lecteur(est_eleve: bool, eleve_id: Option<Uuid>, est_famille: bool) -> Lecteur {
    match (est_eleve, eleve_id, est_famille) {
        (true, Some(id), _) => Lecteur::Eleve(id),
        (_, _, true) => Lecteur::Famille,
        _ => Lecteur::Aucun,
    }
}

pub fn libelle_avis(code: &str) -> &'static str {
    match code {
        "aide" => "Cette mesure m'aide",
        "gene" => "Cette mesure me gêne",
        "ne_sait_pas" => "Je ne sais pas",
        _ => "Avis inconnu",
    }
}

/// Avis proposés dans l'ordre d'affichage : (code, libellé).
pub fn avis_proposes() -> Vec<(&'static str, &'static str)> {
    AVIS_ELEVE.iter().map(|c| (*c, libelle_avis(c))).collect()
}

/// Phrase de l'avis courant, ou invitation à en donner un.
pub fn phrase_avis(m: &MaMesureDto) -> String {
    match m.avis.as_deref() {
        Some(a) => format!("Ton dernier avis : « {} ».", libelle_avis(a)),
        None => "Tu n'as pas encore donné ton avis.".to_string(),
    }
}

/// Un avis est-il encore possible depuis l'écran ? Seul l'élève en donne ; le serveur plafonne le nombre d'avis par
/// mesure (409 : « parles-en au référent »), message affiché tel quel.
pub fn peut_donner_avis(lecteur: &Lecteur) -> bool {
    matches!(lecteur, Lecteur::Eleve(_))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mesure(avis: Option<&str>) -> MaMesureDto {
        MaMesureDto {
            code: "tiers_temps".into(),
            libelle: "Tiers-temps".into(),
            explication: "x".into(),
            avis: avis.map(Into::into),
        }
    }

    #[test]
    fn le_lecteur_suit_la_sonde_et_la_session() {
        let id = Uuid::from_u128(7);
        assert_eq!(lecteur(true, Some(id), false), Lecteur::Eleve(id));
        assert_eq!(lecteur(true, Some(id), true), Lecteur::Eleve(id));
        assert_eq!(lecteur(false, None, true), Lecteur::Famille);
        // Un compte élève sans identifiant d'élève ne se fait jamais passer pour une famille.
        assert_eq!(lecteur(true, None, false), Lecteur::Aucun);
        assert_eq!(lecteur(false, Some(id), false), Lecteur::Aucun);
    }

    #[test]
    fn avis_nommes_dans_l_ordre_du_serveur() {
        let a = avis_proposes();
        assert_eq!(a.len(), 3);
        assert_eq!(a[0].0, "aide");
        assert!(a.iter().all(|(_, l)| *l != "Avis inconnu"));
        assert_eq!(libelle_avis("?"), "Avis inconnu");
    }

    #[test]
    fn phrase_de_l_avis_courant() {
        assert_eq!(
            phrase_avis(&mesure(None)),
            "Tu n'as pas encore donné ton avis."
        );
        assert!(phrase_avis(&mesure(Some("gene"))).contains("me gêne"));
    }

    #[test]
    fn seul_l_eleve_donne_un_avis() {
        assert!(peut_donner_avis(&Lecteur::Eleve(Uuid::nil())));
        assert!(!peut_donner_avis(&Lecteur::Famille));
        assert!(!peut_donner_avis(&Lecteur::Aucun));
    }
}
