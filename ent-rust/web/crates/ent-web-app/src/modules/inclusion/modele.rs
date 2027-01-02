//! Logique d'écran pure de l'accueil de l'inclusion (sans Leptos ni réseau) : quoi dire selon les capacités que le
//! serveur a données. Aucune règle de droit ici : le serveur décide, l'écran explique.

use crate::noyau::acces_inclusion::AccesInclusion;

/// Ce que l'accueil affiche pour des capacités données.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Accueil {
    /// Aucune capacité : message d'information, jamais une page vide ni une erreur.
    Aucun,
    /// Les capacités, une phrase chacune.
    Capacites(Vec<&'static str>),
}

pub fn accueil(acces: &AccesInclusion) -> Accueil {
    let phrases = acces.phrases();
    if phrases.is_empty() {
        Accueil::Aucun
    } else {
        Accueil::Capacites(phrases)
    }
}

/// Écrans ouverts depuis l'accueil, selon les capacités (aucun lien vers un écran qui n'existe pas encore).
pub fn liens(acces: &AccesInclusion) -> Vec<(&'static str, &'static str)> {
    let mut v = Vec::new();
    if acces.gere() {
        v.push(("PAP, PPS et PPRE", "/web/inclusion/dossiers"));
        v.push(("Suivi des mesures", "/web/inclusion/suivi-mesures"));
        v.push(("Accompagnants", "/web/inclusion/accompagnants"));
        v.push(("Réunions", "/web/inclusion/reunions"));
        v.push(("PPRE et tutorat", "/web/inclusion/ppre"));
        v.push(("Aménagements d'examen", "/web/inclusion/examens"));
        v.push(("Liaisons entre établissements", "/web/inclusion/liaisons"));
        v.push(("Pilotage", "/web/inclusion/pilotage"));
        v.push(("Reprise de l'ancien suivi", "/web/inclusion/reprise"));
        v.push(("Référents, invités et journal", "/web/inclusion/acces"));
    }
    if acces.gere() || acces.accompagnant() || acces.lecture_mesures() {
        v.push(("Signaler un besoin", "/web/inclusion/signaler"));
    }
    if acces.gere() || acces.famille() || acces.eleve() {
        v.push(("Documents à signer", "/web/inclusion/a-signer"));
    }
    if acces.gere() || acces.coordonnateur_upe2a() {
        v.push(("ULIS, UPE2A et SEGPA", "/web/inclusion/dispositifs"));
        v.push((
            "Modèles de documents traduits",
            "/web/inclusion/modeles-traduits",
        ));
    }
    if acces.lecture_mesures() {
        v.push(("Mes élèves à aménagement", "/web/inclusion/mes-eleves"));
        v.push(("Mes bilans à rédiger", "/web/inclusion/mes-bilans"));
        v.push(("Mes tutorés", "/web/inclusion/mes-tutores"));
    }
    if acces.accompagnant() {
        v.push(("Mes accompagnés", "/web/inclusion/mes-accompagnes"));
    }
    if acces.famille() || acces.eleve() {
        v.push(("Mes aménagements", "/web/inclusion/mes-amenagements"));
        v.push(("Mes convocations", "/web/inclusion/mes-convocations"));
    }
    if acces.invite() {
        v.push((
            "Élèves qui me sont confiés",
            "/web/inclusion/eleves-confies",
        ));
    }
    if acces.gere() {
        v.push(("Réglages de l'inclusion", "/web/inclusion/parametres"));
    }
    if acces.direction() {
        // Retiré du menu (socle 34 S12) mais joignable : ULIS, « autre » et aménagements saisis à la main.
        v.push(("Ancien suivi d'accompagnement", "/web/accompagnement"));
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use ent_types::inclusion::MesAccesInclusionDto;

    #[test]
    fn sans_capacite_on_le_dit() {
        assert_eq!(accueil(&AccesInclusion::default()), Accueil::Aucun);
    }

    #[test]
    fn avec_capacites_une_phrase_chacune() {
        let a = AccesInclusion::new(MesAccesInclusionDto {
            gestion: Some("droit".into()),
            famille: true,
            ..Default::default()
        });
        match accueil(&a) {
            Accueil::Capacites(v) => assert_eq!(v.len(), 2),
            autre => panic!("{autre:?}"),
        }
    }

    #[test]
    fn les_modeles_traduits_suivent_la_gestion_ou_la_coordination() {
        let dto = |f: fn(&mut MesAccesInclusionDto)| {
            let mut d = MesAccesInclusionDto::default();
            f(&mut d);
            AccesInclusion::new(d)
        };
        // La gestion ouvre aussi les réglages ; le coordonnateur seul a son dispositif et les modèles.
        assert_eq!(
            liens(&dto(|d| d.gestion = Some("referent".into()))).len(),
            15
        );
        assert!(liens(&dto(|d| d.coordonnateur_upe2a = true)).len() == 2);
        // La famille n'a pas les modèles traduits (ses écrans sont « mes aménagements » et « mes convocations »).
        assert!(!liens(&dto(|d| d.famille = true))
            .iter()
            .any(|(_, h)| h.ends_with("modeles-traduits")));
        assert!(liens(&AccesInclusion::default()).is_empty());
    }

    #[test]
    fn les_ecrans_quotidiens_suivent_les_capacites() {
        let dto = |f: fn(&mut MesAccesInclusionDto)| {
            let mut d = MesAccesInclusionDto::default();
            f(&mut d);
            AccesInclusion::new(d)
        };
        let l = liens(&dto(|d| d.lecture_mesures = true));
        assert_eq!(
            l,
            vec![
                ("Signaler un besoin", "/web/inclusion/signaler"),
                ("Mes élèves à aménagement", "/web/inclusion/mes-eleves"),
                ("Mes bilans à rédiger", "/web/inclusion/mes-bilans"),
                ("Mes tutorés", "/web/inclusion/mes-tutores"),
            ]
        );
        let l = liens(&dto(|d| d.accompagnant = true));
        assert_eq!(
            l,
            vec![
                ("Signaler un besoin", "/web/inclusion/signaler"),
                ("Mes accompagnés", "/web/inclusion/mes-accompagnes"),
            ]
        );
        // La famille et l'élève ont leurs deux écrans, pas ceux du personnel.
        for f in [
            (|d: &mut MesAccesInclusionDto| d.famille = true) as fn(&mut MesAccesInclusionDto),
            |d| d.eleve = true,
        ] {
            let l = liens(&dto(f));
            // Ni la famille ni l'élève ne signalent un besoin : c'est un geste du personnel.
            assert!(!l.iter().any(|(_, h)| h.ends_with("/signaler")));
            assert_eq!(
                l,
                vec![
                    ("Documents à signer", "/web/inclusion/a-signer"),
                    ("Mes aménagements", "/web/inclusion/mes-amenagements"),
                    ("Mes convocations", "/web/inclusion/mes-convocations"),
                ]
            );
        }
    }
}
