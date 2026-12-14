//! Logique pure des écrans « À traiter » et « Présents » de l'internat (socle 41, lots I3 et I6) : libellés, tons, actions
//! proposées selon l'état renvoyé par le serveur, texte du motif. Aucune règle métier : le serveur décide (droits,
//! qui peut trancher, élèves protégés jamais nommés).

use chrono::{DateTime, Utc};
use ent_types::internat_securite::PresentNuitDto;
use ent_types::internat_sorties::{AbsenceDto, SortieDto};
use ent_web_ui::TonEtat;

use crate::noyau::temps::a_paris;

/// « 14/12 18:30 », à l'heure de Paris.
pub fn quand(t: DateTime<Utc>) -> String {
    a_paris(t).format("%d/%m %H:%M").to_string()
}

/// Libellé d'un type de sortie (codes connus ; un code inconnu est rendu tel quel, sans le deviner).
pub fn libelle_type_sortie(code: &str) -> String {
    match code {
        "mercredi" => "Sortie du mercredi".into(),
        "soiree" => "Soirée".into(),
        "nuit_correspondant" => "Nuit chez le correspondant".into(),
        "week_end" => "Week-end".into(),
        "retour_tardif" => "Retour tardif".into(),
        "exceptionnelle" => "Sortie exceptionnelle".into(),
        autre => autre.to_string(),
    }
}

pub fn libelle_statut_absence(code: &str) -> String {
    match code {
        "demandee" => "Demandée".into(),
        "annoncee" => "Annoncée".into(),
        "acceptee" => "Acceptée".into(),
        "refusee" => "Refusée".into(),
        "bloquee" => "Bloquée".into(),
        "regularisee" => "Régularisée".into(),
        "annulee" => "Annulée".into(),
        autre => autre.to_string(),
    }
}

pub fn libelle_statut_sortie(code: &str) -> String {
    match code {
        "demandee" => "Demandée".into(),
        "autorisee" => "Autorisée".into(),
        "refusee" => "Refusée".into(),
        "bloquee" => "Bloquée".into(),
        "suspendue" => "Suspendue".into(),
        "partie" => "Partie".into(),
        "rentree" => "Rentrée".into(),
        "annulee" => "Annulée".into(),
        "expiree" => "Expirée".into(),
        autre => autre.to_string(),
    }
}

pub fn ton_statut(code: &str) -> TonEtat {
    match code {
        "acceptee" | "autorisee" | "regularisee" | "rentree" => TonEtat::Ok,
        "refusee" | "bloquee" | "suspendue" => TonEtat::Mal,
        "demandee" | "annoncee" | "partie" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

/// Nom affiché : jamais celui d'un élève protégé (le serveur ne le rend pas, mais l'écran ne l'invente pas non plus).
pub fn nom_eleve(prenom: &Option<String>, nom: &Option<String>, protege: bool) -> String {
    if protege {
        return "Élève protégé".to_string();
    }
    match (prenom, nom) {
        (Some(p), Some(n)) => format!("{p} {n}"),
        (Some(x), None) | (None, Some(x)) => x.clone(),
        (None, None) => "Élève".to_string(),
    }
}

/// Geste proposé : `(code envoyé, libellé, refus ?)`. Un refus exige un motif lu par la famille.
pub type Geste = (&'static str, &'static str, bool);

/// Gestes d'une absence à traiter. Une opposition d'un titulaire se tranche (direction) ; le serveur refuse qui n'en a pas le droit.
pub fn gestes_absence(a: &AbsenceDto) -> Vec<Geste> {
    if a.opposition {
        return vec![
            ("lever", "Rétablir la demande", false),
            ("maintenir", "Maintenir le refus", true),
        ];
    }
    match a.statut.as_str() {
        "demandee" | "annoncee" | "bloquee" => vec![
            ("accepter", "Accepter", false),
            ("refuser", "Refuser", true),
        ],
        _ => Vec::new(),
    }
}

/// Gestes d'une sortie à traiter (demande, retard en attente, opposition).
pub fn gestes_sortie(s: &SortieDto) -> Vec<Geste> {
    if s.opposition {
        return vec![
            ("lever", "Rétablir la demande", false),
            ("maintenir", "Maintenir le refus", true),
        ];
    }
    if s.retard_demande.is_some() {
        return vec![
            ("accepter_retard", "Accepter le retard", false),
            ("refuser_retard", "Refuser le retard", true),
        ];
    }
    match s.statut.as_str() {
        "demandee" => vec![
            ("autoriser", "Autoriser", false),
            ("refuser", "Refuser", true),
        ],
        _ => Vec::new(),
    }
}

/// Un geste d'arbitrage passe par la route d'arbitrage, les autres par la route de décision.
pub fn est_arbitrage(code: &str) -> bool {
    matches!(code, "lever" | "maintenir")
}

/// Motif à envoyer : obligatoire (et non vide) pour un refus, facultatif sinon ; coupé aux espaces.
pub fn motif_pour(refus: bool, saisie: &str) -> Result<Option<String>, &'static str> {
    let t = saisie.trim();
    if t.is_empty() {
        if refus {
            Err("Un motif est demandé : la famille le lit.")
        } else {
            Ok(None)
        }
    } else if t.chars().count() > 500 {
        Err("Le motif est limité à 500 caractères.")
    } else {
        Ok(Some(t.to_string()))
    }
}

pub fn libelle_etat_present(code: &str) -> &'static str {
    match code {
        "present" => "Présent",
        "a_chercher" => "À chercher",
        "hors_internat" => "Hors de l'internat",
        "infirmerie" => "À l'infirmerie",
        "couvert" => "Couvert (absence ou sortie)",
        _ => "État inconnu",
    }
}

pub fn ton_etat_present(code: &str) -> TonEtat {
    match code {
        "present" => TonEtat::Ok,
        "a_chercher" => TonEtat::Mal,
        "hors_internat" | "infirmerie" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

/// Ordre d'une liste de présents : les élèves à chercher d'abord.
pub fn ordonner_presents(mut l: Vec<PresentNuitDto>) -> Vec<PresentNuitDto> {
    fn rang(e: &str) -> u8 {
        match e {
            "a_chercher" => 0,
            "hors_internat" => 1,
            "infirmerie" => 2,
            "present" => 3,
            _ => 4,
        }
    }
    l.sort_by(|a, b| {
        rang(&a.etat)
            .cmp(&rang(&b.etat))
            .then(a.chambre_code.cmp(&b.chambre_code))
            .then(a.lit_numero.cmp(&b.lit_numero))
    });
    l
}

/// « Chambre 12, lit 2 » ; élève protégé retrouvé par son lit.
pub fn lieu_present(p: &PresentNuitDto) -> String {
    match (&p.chambre_code, p.lit_numero) {
        (Some(c), Some(l)) => format!("Chambre {c}, lit {l}"),
        (Some(c), None) => format!("Chambre {c}"),
        _ => "Sans chambre".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use uuid::Uuid;

    fn absence(statut: &str, opposition: bool) -> AbsenceDto {
        AbsenceDto {
            id: Uuid::from_u128(1),
            eleve_id: Uuid::from_u128(2),
            nom: Some("Durand".into()),
            prenom: Some("Léa".into()),
            protege: false,
            du_nuit: chrono::NaiveDate::from_ymd_opt(2026, 12, 14).unwrap(),
            au_nuit: chrono::NaiveDate::from_ymd_opt(2026, 12, 14).unwrap(),
            mode: "annonce".into(),
            statut: statut.into(),
            tardive: false,
            annonce_qualite: "titulaire".into(),
            recupere_par_personne_id: None,
            retour_prevu: None,
            decide_le: None,
            motif_refus_texte: None,
            opposition,
            depart_effectif: None,
            cree_le: Utc.with_ymd_and_hms(2026, 12, 14, 8, 0, 0).unwrap(),
        }
    }

    fn sortie(statut: &str, opposition: bool, retard: bool) -> SortieDto {
        let t = Utc.with_ymd_and_hms(2026, 12, 14, 17, 0, 0).unwrap();
        SortieDto {
            id: Uuid::from_u128(3),
            eleve_id: Uuid::from_u128(2),
            nom: None,
            prenom: None,
            protege: true,
            type_code: "mercredi".into(),
            debut: t,
            fin_prevue: t,
            fin_ajustee: t,
            seul: true,
            avec_personne_id: None,
            correspondant_id: None,
            statut: statut.into(),
            accord_titulaire: true,
            decision_cpe: false,
            par_autorisation_annuelle: false,
            depart_effectif: None,
            retour_effectif: None,
            opposition,
            motif_refus_texte: None,
            retard_demande: retard.then_some(t),
            cree_le: t,
        }
    }

    #[test]
    fn gestes_selon_l_etat() {
        assert_eq!(gestes_absence(&absence("demandee", false)).len(), 2);
        assert!(gestes_absence(&absence("acceptee", false)).is_empty());
        let arb = gestes_absence(&absence("bloquee", true));
        assert!(arb.iter().all(|(c, _, _)| est_arbitrage(c)));
        assert_eq!(
            gestes_sortie(&sortie("demandee", false, false))[0].0,
            "autoriser"
        );
        assert_eq!(
            gestes_sortie(&sortie("autorisee", false, true))[0].0,
            "accepter_retard"
        );
        assert!(gestes_sortie(&sortie("partie", false, false)).is_empty());
        assert!(est_arbitrage("maintenir") && !est_arbitrage("refuser"));
    }

    #[test]
    fn le_refus_exige_un_motif() {
        assert!(motif_pour(true, "   ").is_err());
        assert_eq!(motif_pour(false, " ").unwrap(), None);
        assert_eq!(
            motif_pour(true, " hors délai ").unwrap().as_deref(),
            Some("hors délai")
        );
        assert!(motif_pour(true, &"x".repeat(501)).is_err());
    }

    #[test]
    fn eleve_protege_jamais_nomme() {
        let s = sortie("demandee", false, false);
        assert_eq!(nom_eleve(&s.prenom, &s.nom, s.protege), "Élève protégé");
        assert_eq!(
            nom_eleve(&Some("Léa".into()), &Some("Durand".into()), false),
            "Léa Durand"
        );
        assert_eq!(
            nom_eleve(&Some("Léa".into()), &Some("Durand".into()), true),
            "Élève protégé"
        );
    }

    #[test]
    fn libelles_et_heure_de_paris() {
        assert_eq!(libelle_type_sortie("week_end"), "Week-end");
        assert_eq!(libelle_type_sortie("zzz"), "zzz");
        assert_eq!(libelle_statut_sortie("bloquee"), "Bloquée");
        assert!(matches!(ton_statut("refusee"), TonEtat::Mal));
        // 17 h UTC en décembre = 18 h à Paris.
        assert_eq!(
            quand(Utc.with_ymd_and_hms(2026, 12, 14, 17, 30, 0).unwrap()),
            "14/12 18:30"
        );
    }

    #[test]
    fn presents_a_chercher_d_abord() {
        let mk = |etat: &str, ch: &str| PresentNuitDto {
            eleve_id: Uuid::from_u128(9),
            nom: None,
            prenom: None,
            protege: false,
            chambre_code: Some(ch.into()),
            lit_numero: Some(1),
            etat: etat.into(),
            derniere_marque: None,
            dernier_pointage_a: None,
            motif_code: None,
        };
        let l = ordonner_presents(vec![
            mk("present", "1"),
            mk("a_chercher", "9"),
            mk("infirmerie", "2"),
        ]);
        assert_eq!(l[0].etat, "a_chercher");
        assert_eq!(l[2].etat, "present");
        assert_eq!(lieu_present(&l[0]), "Chambre 9, lit 1");
        assert_eq!(libelle_etat_present("a_chercher"), "À chercher");
    }
}
