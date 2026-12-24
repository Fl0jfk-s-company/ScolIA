//! Logique d'écran de la vie à l'internat (socle 41, lot I4) : liaison codée et événements de
//! nuit. Pure : ni Leptos ni réseau. Le serveur refuse les données de santé, masque le texte libre
//! à la vie scolaire de jour et décide des droits ; l'écran rappelle la règle et contrôle la forme.

use chrono::NaiveDate;
use ent_types::internat_vie::{
    ComplementSaisieDto, EvenementDto, EvenementSaisieDto, LiaisonDto, LiaisonGesteDto,
    LiaisonSaisieDto, ParticipantEvenementSaisieDto,
};
use ent_web_ui::TonEtat;
use uuid::Uuid;

use super::modele_commun::ErreurChamp;

pub const MAX_TEXTE_LIAISON: usize = 500;
pub const MAX_COMPLEMENT: usize = 2000;

pub const NATURES_EVENEMENT: [(&str, &str); 7] = [
    ("incident", "Incident"),
    ("comportement", "Comportement"),
    ("intrusion", "Intrusion"),
    ("alarme", "Alarme"),
    ("malaise", "Malaise"),
    ("degradation", "Dégradation"),
    ("objet_dangereux", "Objet dangereux"),
];

pub const NIVEAUX: [(&str, &str); 3] = [
    ("information", "Information"),
    ("important", "Important"),
    ("critique", "Critique"),
];

pub const MESURES: [(&str, &str); 8] = [
    ("aucune", "Aucune mesure"),
    ("adultes_sur_place", "Adultes sur place"),
    ("direction_prevenue", "Direction prévenue"),
    ("secours_appeles", "Secours appelés"),
    ("chambre_separee", "Chambre séparée"),
    ("objet_confisque", "Objet confisqué"),
    ("famille_prevenue", "Famille prévenue"),
    ("autre", "Autre"),
];

pub const ROLES_PARTICIPANT: [(&str, &str); 4] = [
    ("temoin", "Témoin"),
    ("victime", "Victime"),
    ("auteur_presume", "Auteur présumé"),
    ("present", "Présent"),
];

pub const MOTIFS_MASQUAGE: [(&str, &str); 5] = [
    ("erreur", "Erreur"),
    ("donnee_sensible", "Donnée sensible"),
    ("hors_perimetre", "Hors périmètre"),
    ("doublon", "Doublon"),
    ("autre", "Autre"),
];

fn chercher(table: &[(&str, &str)], code: &str) -> String {
    table
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| (*l).to_string())
        .unwrap_or_else(|| code.replace('_', " "))
}

pub fn libelle_nature(code: &str) -> String {
    chercher(&NATURES_EVENEMENT, code)
}

pub fn libelle_niveau(code: &str) -> String {
    chercher(&NIVEAUX, code)
}

pub fn libelle_mesure(code: &str) -> String {
    chercher(&MESURES, code)
}

pub fn libelle_role(code: &str) -> String {
    chercher(&ROLES_PARTICIPANT, code)
}

pub fn ton_niveau(code: &str) -> TonEtat {
    match code {
        "critique" => TonEtat::Mal,
        "important" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

/// Gestes du CPE proposés sur un fait de liaison selon son état.
pub fn gestes_possibles(l: &LiaisonDto) -> Vec<(&'static str, &'static str)> {
    if l.masque {
        return Vec::new();
    }
    let mut v = Vec::new();
    if l.a_revoir {
        v.push(("lever_a_revoir", "Lever « à revoir »"));
    } else {
        v.push(("a_revoir", "Marquer « à revoir »"));
    }
    if !l.signale_pp {
        v.push(("signaler_pp", "Signaler au professeur principal"));
    }
    v.push(("masquer", "Masquer"));
    v
}

pub fn composer_geste(geste: &str, motif: &str) -> Result<LiaisonGesteDto, Vec<ErreurChamp>> {
    if geste == "masquer" {
        if !MOTIFS_MASQUAGE.iter().any(|(c, _)| *c == motif) {
            return Err(vec![(
                "liaison-motif".to_string(),
                "Masquer un fait exige un motif.".to_string(),
            )]);
        }
        return Ok(LiaisonGesteDto {
            geste: geste.to_string(),
            motif_code: Some(motif.to_string()),
        });
    }
    Ok(LiaisonGesteDto {
        geste: geste.to_string(),
        motif_code: None,
    })
}

/// `en_cours` : la nuit en cours au moment de l'envoi. Un fait de cette nuit part sans date : le serveur retient la sienne.
pub fn composer_liaison(
    eleve: Option<Uuid>,
    code: &str,
    texte: &str,
    nuit: NaiveDate,
    en_cours: NaiveDate,
) -> Result<LiaisonSaisieDto, Vec<ErreurChamp>> {
    let Some(eleve) = eleve else {
        return Err(vec![(
            "liaison-eleve".to_string(),
            "Choisissez l'élève.".to_string(),
        )]);
    };
    if code.trim().is_empty() {
        return Err(vec![(
            "liaison-code".to_string(),
            "Choisissez le code de liaison.".to_string(),
        )]);
    }
    let texte = texte.trim();
    if texte.chars().count() > MAX_TEXTE_LIAISON {
        return Err(vec![(
            "liaison-texte".to_string(),
            format!("Texte trop long ({MAX_TEXTE_LIAISON} caractères au plus)."),
        )]);
    }
    Ok(LiaisonSaisieDto {
        eleve_id: eleve,
        code: code.trim().to_string(),
        texte: (!texte.is_empty()).then(|| texte.to_string()),
        nuit: (nuit != en_cours).then_some(nuit),
    })
}

#[derive(Clone, Debug, Default)]
pub struct SaisieEvenement {
    pub nature: String,
    pub niveau: String,
    pub mesure: String,
    pub eleve: Option<Uuid>,
    pub role: String,
    pub complement: String,
}

pub fn composer_evenement(s: &SaisieEvenement) -> Result<EvenementSaisieDto, Vec<ErreurChamp>> {
    let err = |champ: &str, m: &str| Err(vec![(champ.to_string(), m.to_string())]);
    if !NATURES_EVENEMENT.iter().any(|(c, _)| *c == s.nature) {
        return err("evt-nature", "Choisissez la nature de l'événement.");
    }
    if !NIVEAUX.iter().any(|(c, _)| *c == s.niveau) {
        return err("evt-niveau", "Choisissez le niveau.");
    }
    let mesure = s.mesure.trim();
    if !mesure.is_empty() && !MESURES.iter().any(|(c, _)| *c == mesure) {
        return err("evt-mesure", "Mesure inconnue.");
    }
    if s.eleve.is_some() && !ROLES_PARTICIPANT.iter().any(|(c, _)| *c == s.role) {
        return err("evt-role", "Précisez le rôle de l'élève concerné.");
    }
    // Un malaise sans élève concerné autre qu'un témoin n'avertit personne côté santé.
    if s.nature == "malaise" && (s.eleve.is_none() || s.role == "temoin") {
        return err(
            "evt-eleve",
            "Un malaise concerne un élève : indiquez-le (autrement que comme témoin).",
        );
    }
    let complement = s.complement.trim();
    if complement.chars().count() > MAX_COMPLEMENT {
        return err(
            "evt-complement",
            "Texte trop long (2 000 caractères au plus).",
        );
    }
    Ok(EvenementSaisieDto {
        nature: s.nature.clone(),
        niveau: Some(s.niveau.clone()),
        a: None,
        zone_id: None,
        chambre_id: None,
        mesures_code: (!mesure.is_empty()).then(|| mesure.to_string()),
        participants: s
            .eleve
            .map(|e| {
                vec![ParticipantEvenementSaisieDto {
                    eleve_id: Some(e),
                    user_id: None,
                    role: s.role.clone(),
                }]
            })
            .unwrap_or_default(),
        complement: (!complement.is_empty()).then(|| complement.to_string()),
    })
}

pub fn composer_complement(texte: &str) -> Result<ComplementSaisieDto, Vec<ErreurChamp>> {
    let texte = texte.trim();
    if texte.is_empty() {
        return Err(vec![(
            "evt-complement".to_string(),
            "Écrivez le complément.".to_string(),
        )]);
    }
    if texte.chars().count() > MAX_COMPLEMENT {
        return Err(vec![(
            "evt-complement".to_string(),
            "Texte trop long (2 000 caractères au plus).".to_string(),
        )]);
    }
    Ok(ComplementSaisieDto {
        texte: texte.to_string(),
    })
}

/// Un événement n'est transmis ou signalé à l'intervention qu'une fois ; un accusé minimal
/// (hors périmètre) n'offre aucune action. Un malaise ou une alarme ne se transmet jamais à la discipline.
pub fn peut_transmettre(e: &EvenementDto) -> bool {
    !e.accuse_minimal
        && e.transmis_13_le.is_none()
        && !matches!(e.nature.as_str(), "malaise" | "alarme")
}

pub fn peut_demander_intervention(e: &EvenementDto) -> bool {
    !e.accuse_minimal && e.intervention_demandee_le.is_none()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{DateTime, Utc};

    fn id() -> Uuid {
        Uuid::from_u128(5)
    }

    fn fait(masque: bool, a_revoir: bool, pp: bool) -> LiaisonDto {
        LiaisonDto {
            id: id(),
            eleve_id: id(),
            nom: None,
            prenom: None,
            protege: false,
            code: "bonne_nuit".into(),
            libelle: "Bonne nuit".into(),
            texte: None,
            nuit: NaiveDate::from_ymd_opt(2026, 12, 7).unwrap(),
            par_user_id: id(),
            pour_le_jour: false,
            masque,
            a_revoir,
            signale_pp: pp,
            cree_le: DateTime::<Utc>::default(),
            avertissement: None,
        }
    }

    fn evenement(accuse: bool, transmis: bool, intervention: bool) -> EvenementDto {
        EvenementDto {
            id: id(),
            nature: "incident".into(),
            niveau: "important".into(),
            a: DateTime::<Utc>::default(),
            nuit: NaiveDate::from_ymd_opt(2026, 12, 7).unwrap(),
            zone_id: None,
            chambre_id: None,
            mesures_code: None,
            declare_par_user_id: id(),
            transmis_13_le: transmis.then(DateTime::<Utc>::default),
            intervention_demandee_le: intervention.then(DateTime::<Utc>::default),
            participants: vec![],
            complements: vec![],
            signaux_sante: 0,
            accuse_minimal: accuse,
            avertissement: None,
        }
    }

    fn saisie() -> SaisieEvenement {
        SaisieEvenement {
            nature: "incident".into(),
            niveau: "information".into(),
            mesure: String::new(),
            eleve: None,
            role: String::new(),
            complement: String::new(),
        }
    }

    #[test]
    fn gestes_selon_l_etat_du_fait() {
        let g: Vec<_> = gestes_possibles(&fait(false, false, false))
            .into_iter()
            .map(|x| x.0)
            .collect();
        assert_eq!(g, ["a_revoir", "signaler_pp", "masquer"]);
        let g: Vec<_> = gestes_possibles(&fait(false, true, true))
            .into_iter()
            .map(|x| x.0)
            .collect();
        assert_eq!(g, ["lever_a_revoir", "masquer"]);
        assert!(gestes_possibles(&fait(true, false, false)).is_empty());
    }

    #[test]
    fn masquer_exige_un_motif_du_catalogue() {
        assert!(composer_geste("masquer", "").is_err());
        assert!(composer_geste("masquer", "parce que").is_err());
        assert_eq!(
            composer_geste("masquer", "doublon")
                .unwrap()
                .motif_code
                .as_deref(),
            Some("doublon")
        );
        assert!(composer_geste("a_revoir", "").unwrap().motif_code.is_none());
    }

    #[test]
    fn liaison_forme() {
        let nuit = NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
        assert!(composer_liaison(None, "x", "", nuit, nuit).is_err());
        assert!(composer_liaison(Some(id()), " ", "", nuit, nuit).is_err());
        assert!(composer_liaison(Some(id()), "x", &"a".repeat(501), nuit, nuit).is_err());
        // Nuit en cours : sans date, le serveur retient la sienne. Une nuit antérieure est nommée.
        let l = composer_liaison(Some(id()), "bonne_nuit", "  ", nuit, nuit).unwrap();
        assert!(l.texte.is_none() && l.nuit.is_none());
        let suivante = nuit.succ_opt().unwrap();
        let l = composer_liaison(Some(id()), "bonne_nuit", "", nuit, suivante).unwrap();
        assert_eq!(l.nuit, Some(nuit));
    }

    #[test]
    fn evenement_minimal_et_participant() {
        let e = composer_evenement(&saisie()).unwrap();
        assert!(e.participants.is_empty() && e.mesures_code.is_none());
        let e = composer_evenement(&SaisieEvenement {
            eleve: Some(id()),
            role: "victime".into(),
            mesure: "famille_prevenue".into(),
            ..saisie()
        })
        .unwrap();
        assert_eq!(e.participants[0].role, "victime");
        assert_eq!(e.mesures_code.as_deref(), Some("famille_prevenue"));
    }

    #[test]
    fn evenement_refuse_les_incoherences() {
        for (champ, s) in [
            (
                "evt-nature",
                SaisieEvenement {
                    nature: "fete".into(),
                    ..saisie()
                },
            ),
            (
                "evt-niveau",
                SaisieEvenement {
                    niveau: "".into(),
                    ..saisie()
                },
            ),
            (
                "evt-mesure",
                SaisieEvenement {
                    mesure: "feu".into(),
                    ..saisie()
                },
            ),
            (
                "evt-role",
                SaisieEvenement {
                    eleve: Some(id()),
                    role: "".into(),
                    ..saisie()
                },
            ),
            (
                "evt-complement",
                SaisieEvenement {
                    complement: "a".repeat(2001),
                    ..saisie()
                },
            ),
            (
                "evt-eleve",
                SaisieEvenement {
                    nature: "malaise".into(),
                    ..saisie()
                },
            ),
            (
                "evt-eleve",
                SaisieEvenement {
                    nature: "malaise".into(),
                    eleve: Some(id()),
                    role: "temoin".into(),
                    ..saisie()
                },
            ),
        ] {
            assert_eq!(composer_evenement(&s).unwrap_err()[0].0, champ);
        }
        assert!(composer_evenement(&SaisieEvenement {
            nature: "malaise".into(),
            eleve: Some(id()),
            role: "victime".into(),
            ..saisie()
        })
        .is_ok());
    }

    #[test]
    fn complement_et_actions_sur_evenement() {
        assert!(composer_complement(" ").is_err());
        assert_eq!(composer_complement(" suite ").unwrap().texte, "suite");
        assert!(peut_transmettre(&evenement(false, false, false)));
        assert!(!peut_transmettre(&evenement(false, true, false)));
        assert!(!peut_transmettre(&evenement(true, false, false)));
        for nature in ["malaise", "alarme"] {
            let e = EvenementDto {
                nature: nature.into(),
                ..evenement(false, false, false)
            };
            assert!(!peut_transmettre(&e), "{nature}");
        }
        assert!(!peut_demander_intervention(&evenement(false, false, true)));
        assert_eq!(libelle_nature("objet_dangereux"), "Objet dangereux");
        assert_eq!(libelle_role("auteur_presume"), "Auteur présumé");
        assert!(matches!(ton_niveau("critique"), TonEtat::Mal));
    }
}
