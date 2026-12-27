//! Modèle d'écran du désaccord des responsables et du guichet papier : libellés, filtres et contrôles
//! de forme de la saisie, sans aucune règle métier (le serveur décide de la qualité du signataire, de la
//! date du coupon, des droits et de l'état de la campagne).

use chrono::NaiveDate;
use ent_types::voyages::{
    DesaccordAttenteDto, MatriceExigencesDto, SignataireDto, SignatairesParticipantDto,
};

const AUTORISATION: &str = "autorisation_participation";

/// Phrase d'un désaccord en attente, pour la direction.
pub fn libelle_desaccord(d: &DesaccordAttenteDto) -> String {
    let eleve = format!("{} {}", d.prenom, d.nom);
    let eleve = match &d.classe {
        Some(c) => format!("{eleve} ({c})"),
        None => eleve,
    };
    match d.declare_par.as_deref().filter(|p| !p.is_empty()) {
        Some(p) => format!("{eleve} : désaccord déclaré par {p}"),
        None => format!("{eleve} : désaccord déclaré"),
    }
}

/// Un motif de décision doit être renseigné (le serveur le exige aussi).
pub fn motif_renseigne(m: &str) -> bool {
    !m.trim().is_empty()
}

/// Date lue d'un champ `<input type="date">` (AAAA-MM-JJ).
pub fn lire_date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok()
}

pub fn libelle_signataire(s: &SignataireDto) -> String {
    match s.prenom.as_deref().filter(|p| !p.is_empty()) {
        Some(p) => format!("{p} {}", s.nom),
        None => s.nom.clone(),
    }
}

/// Élèves pour qui un coupon peut encore compter : ni dérogée, ni levée. « Remplie » reste proposée, car le refus
/// papier du second responsable doit pouvoir être saisi après l'accord du premier.
pub fn a_recueillir<'a>(
    m: &MatriceExigencesDto,
    signataires: &'a [SignatairesParticipantDto],
) -> Vec<&'a SignatairesParticipantDto> {
    signataires
        .iter()
        .filter(|s| {
            m.lignes
                .iter()
                .find(|l| l.participant_id == s.participant_id)
                .and_then(|l| l.cellules.iter().find(|c| c.code == AUTORISATION))
                .is_some_and(|c| !matches!(c.etat.as_str(), "derogee" | "levee"))
        })
        .collect()
}

/// Cette sortie demande-t-elle une autorisation de participation ? (une sortie obligatoire n'en demande pas)
pub fn autorisation_demandee(m: &MatriceExigencesDto) -> bool {
    m.codes.iter().any(|c| c == AUTORISATION)
}

pub fn libelle_eleve(s: &SignatairesParticipantDto) -> String {
    let n = format!("{} {}", s.prenom, s.nom);
    match &s.classe {
        Some(c) => format!("{n} ({c})"),
        None => n,
    }
}

pub fn libelle_decision_guichet(d: &str) -> &'static str {
    match d {
        "accepte" => "Autorisation signée (oui)",
        "refuse" => "Refus signé (non)",
        _ => "Décision",
    }
}

pub fn resume_matrice(m: &MatriceExigencesDto) -> String {
    format!(
        "{} prêt(s) · {} à compléter · {} bloqué(s)",
        m.prets, m.manquants, m.bloques
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use ent_types::voyages::{CampagneDto, CelluleExigenceDto, LigneExigencesDto};
    use uuid::Uuid;

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn signataires(n: u128) -> SignatairesParticipantDto {
        SignatairesParticipantDto {
            participant_id: id(n),
            nom: "Martin".into(),
            prenom: "Léa".into(),
            classe: Some("5A".into()),
            signataires: vec![],
        }
    }

    fn ligne(n: u128, etat: &str) -> LigneExigencesDto {
        LigneExigencesDto {
            participant_id: id(n),
            nom: "Martin".into(),
            prenom: "Léa".into(),
            classe: None,
            etat: "inscrit".into(),
            cellules: vec![CelluleExigenceDto {
                code: AUTORISATION.into(),
                etat: etat.into(),
                bloquante: true,
            }],
            manque: etat != "remplie",
        }
    }

    fn matrice(lignes: Vec<LigneExigencesDto>) -> MatriceExigencesDto {
        MatriceExigencesDto {
            campagne: Some(CampagneDto {
                avec_image: false,
                avec_soins: false,
                statut: "ouverte".into(),
            }),
            codes: vec![AUTORISATION.into()],
            lignes,
            manquants: 0,
            bloques: 0,
            prets: 0,
            reprise: false,
        }
    }

    #[test]
    fn desaccord_dit_qui_l_a_declare_quand_on_le_sait() {
        let mut d = DesaccordAttenteDto {
            participant_id: id(1),
            nom: "Martin".into(),
            prenom: "Léa".into(),
            classe: Some("5A".into()),
            declare_par: Some("Paul Martin".into()),
            declare_le: Utc::now(),
        };
        assert_eq!(
            libelle_desaccord(&d),
            "Léa Martin (5A) : désaccord déclaré par Paul Martin"
        );
        d.declare_par = None;
        d.classe = None;
        assert_eq!(libelle_desaccord(&d), "Léa Martin : désaccord déclaré");
    }

    #[test]
    fn le_motif_est_obligatoire() {
        assert!(!motif_renseigne("   "));
        assert!(motif_renseigne("Accord présumé de l'autre responsable"));
    }

    #[test]
    fn lit_la_date_du_coupon() {
        assert_eq!(
            lire_date("2026-12-04"),
            NaiveDate::from_ymd_opt(2026, 12, 4)
        );
        assert_eq!(lire_date(""), None);
        assert_eq!(lire_date("04/12/2026"), None);
    }

    #[test]
    fn ne_propose_que_les_autorisations_encore_a_recueillir() {
        let m = matrice(vec![
            ligne(1, "attendue"),
            ligne(2, "remplie"),
            ligne(3, "refusee"),
        ]);
        let s = vec![
            signataires(1),
            signataires(2),
            signataires(3),
            signataires(4),
        ];
        let ids: Vec<Uuid> = a_recueillir(&m, &s)
            .iter()
            .map(|x| x.participant_id)
            .collect();
        assert_eq!(ids, vec![id(1), id(2), id(3)]);
    }

    #[test]
    fn une_sortie_obligatoire_ne_demande_pas_d_autorisation() {
        let mut m = matrice(vec![]);
        assert!(autorisation_demandee(&m));
        m.codes.clear();
        assert!(!autorisation_demandee(&m));
    }

    #[test]
    fn libelle_de_signataire_sans_prenom() {
        let s = SignataireDto {
            personne_id: id(1),
            nom: "Dupont".into(),
            prenom: None,
        };
        assert_eq!(libelle_signataire(&s), "Dupont");
        let s = SignataireDto {
            prenom: Some("Anne".into()),
            ..s
        };
        assert_eq!(libelle_signataire(&s), "Anne Dupont");
    }
}
