//! Logique d'écran des sorties et absences d'internat (socle 41, lot I3) : libellés, actions
//! proposées selon l'état, composition des décisions. Pure : ni Leptos ni réseau. Le moteur
//! d'autorisations, l'opposition et l'arbitrage restent côté serveur.

use chrono::NaiveDate;
use ent_types::internat_sorties::{
    AbsenceDto, DecisionDto, ListeRemiseLigneDto, SortieDto, TrancheDto,
};
use ent_web_ui::TonEtat;

use super::modele_commun::ErreurChamp;

/// Longueur maximale d'un motif court (aucune donnée de santé : R-IT6).
pub const MAX_MOTIF: usize = 300;

pub fn libelle_type_sortie(code: &str) -> String {
    match code {
        "mercredi" => "Sortie du mercredi".to_string(),
        "soiree" => "Soirée".to_string(),
        "nuit_correspondant" => "Nuit chez le correspondant".to_string(),
        "week_end" => "Week-end".to_string(),
        "retour_tardif" => "Retour tardif".to_string(),
        "exceptionnelle" => "Sortie exceptionnelle".to_string(),
        "absence" => "Absence annoncée".to_string(),
        autre => autre.replace('_', " "),
    }
}

pub fn libelle_statut_absence(code: &str) -> &'static str {
    match code {
        "demandee" => "Demandée",
        "annoncee" => "Annoncée",
        "acceptee" => "Acceptée",
        "refusee" => "Refusée",
        "bloquee" => "Bloquée (désaccord)",
        "regularisee" => "Régularisée",
        "annulee" => "Annulée",
        _ => "État inconnu",
    }
}

pub fn libelle_statut_sortie(code: &str) -> &'static str {
    match code {
        "demandee" => "Demandée",
        "autorisee" => "Autorisée",
        "refusee" => "Refusée",
        "bloquee" => "Bloquée (désaccord)",
        "suspendue" => "Suspendue",
        "partie" => "Partie",
        "rentree" => "Rentrée",
        "annulee" => "Annulée",
        "expiree" => "Expirée",
        _ => "État inconnu",
    }
}

/// Statut d'une ligne de remise : elle vient d'une sortie ou d'une absence, qui n'ont pas les mêmes états.
pub fn libelle_statut_remise(l: &ListeRemiseLigneDto) -> &'static str {
    if l.absence_id.is_some() {
        libelle_statut_absence(&l.statut)
    } else {
        libelle_statut_sortie(&l.statut)
    }
}

pub fn ton_statut(code: &str) -> TonEtat {
    match code {
        "acceptee" | "autorisee" | "rentree" | "regularisee" => TonEtat::Ok,
        "refusee" | "bloquee" | "suspendue" | "expiree" => TonEtat::Mal,
        "demandee" | "annoncee" | "partie" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

/// Décisions proposées au CPE sur une absence.
pub fn decisions_absence(a: &AbsenceDto) -> Vec<(&'static str, &'static str)> {
    match a.statut.as_str() {
        "demandee" | "annoncee" if a.mode == "regularisation" => {
            vec![("regulariser", "Régulariser"), ("refuser", "Refuser")]
        }
        "demandee" | "annoncee" => vec![("accepter", "Accepter"), ("refuser", "Refuser")],
        _ => Vec::new(),
    }
}

/// Décisions proposées sur une sortie : autorisation, ou réponse à un retard demandé (E-2).
pub fn decisions_sortie(s: &SortieDto) -> Vec<(&'static str, &'static str)> {
    if s.retard_demande.is_some() {
        return vec![
            ("accepter_retard", "Accepter le retard"),
            ("refuser_retard", "Refuser le retard"),
        ];
    }
    if s.statut == "demandee" {
        return vec![("autoriser", "Autoriser"), ("refuser", "Refuser")];
    }
    Vec::new()
}

/// Un désaccord (opposition d'un titulaire ou blocage) se tranche à la direction.
pub fn a_arbitrer_absence(a: &AbsenceDto) -> bool {
    a.opposition || a.statut == "bloquee"
}

pub fn a_arbitrer_sortie(s: &SortieDto) -> bool {
    s.opposition || s.statut == "bloquee"
}

/// Un refus s'écrit avec un motif lu par la famille ; les autres décisions n'en exigent pas.
pub fn composer_decision(decision: &str, motif: &str) -> Result<DecisionDto, Vec<ErreurChamp>> {
    let motif = motif.trim();
    let refus = decision.starts_with("refuser");
    if refus && motif.is_empty() {
        return Err(vec![(
            "sor-motif".to_string(),
            "Un refus s'accompagne d'un motif lisible par la famille.".to_string(),
        )]);
    }
    if motif.chars().count() > MAX_MOTIF {
        return Err(vec![(
            "sor-motif".to_string(),
            format!("Motif trop long ({MAX_MOTIF} caractères au plus)."),
        )]);
    }
    if decision.is_empty() {
        return Err(vec![(
            "sor-decision".to_string(),
            "Choisissez une décision.".to_string(),
        )]);
    }
    Ok(DecisionDto {
        decision: decision.to_string(),
        motif_texte: (!motif.is_empty()).then(|| motif.to_string()),
    })
}

/// Arbitrage de la direction : `maintenir` (refus) ou `lever` (rétablie).
pub fn composer_arbitrage(decision: &str, motif: &str) -> Result<TrancheDto, Vec<ErreurChamp>> {
    if decision != "maintenir" && decision != "lever" {
        return Err(vec![(
            "sor-decision".to_string(),
            "Choisissez de maintenir ou de lever le blocage.".to_string(),
        )]);
    }
    let motif = motif.trim();
    if motif.is_empty() {
        return Err(vec![(
            "sor-motif".to_string(),
            "L'arbitrage s'écrit avec un motif tracé.".to_string(),
        )]);
    }
    if motif.chars().count() > MAX_MOTIF {
        return Err(vec![(
            "sor-motif".to_string(),
            format!("Motif trop long ({MAX_MOTIF} caractères au plus)."),
        )]);
    }
    Ok(TrancheDto {
        decision: decision.to_string(),
        motif_texte: Some(motif.to_string()),
    })
}

/// Période d'une absence : « nuit du 8 » ou « nuits du 8 au 10 ».
pub fn periode(du: NaiveDate, au: NaiveDate) -> String {
    if du == au {
        format!("nuit du {}", du.format("%d/%m"))
    } else {
        format!("nuits du {} au {}", du.format("%d/%m"), au.format("%d/%m"))
    }
}

/// Consigne affichée en tête d'une ligne de remise : la plus restrictive d'abord.
pub fn consigne_remise(l: &ListeRemiseLigneDto) -> Option<String> {
    if l.interdiction_non_nominative {
        return Some(
            "Interdiction en vigueur sans personne désignée : aucune remise accompagnée sans la direction."
                .to_string(),
        );
    }
    if l.personnes_interdites.is_empty() {
        return None;
    }
    let noms = l
        .personnes_interdites
        .iter()
        .map(|p| format!("{} {}", p.prenom, p.nom))
        .collect::<Vec<_>>()
        .join(", ");
    Some(format!("Ne pas remettre l'élève à : {noms}."))
}

/// Qui peut prendre l'élève : la personne prévue d'abord, puis les autres autorisées aujourd'hui.
pub fn personnes_a_proposer(l: &ListeRemiseLigneDto) -> Vec<String> {
    let mut v = Vec::new();
    if let Some(p) = &l.personne_prevue {
        v.push(format!("{} {} (prévue)", p.prenom, p.nom));
    }
    for p in &l.personnes_autorisees {
        let nom = format!("{} {}", p.prenom, p.nom);
        if !v.iter().any(|x| x.starts_with(&nom)) {
            v.push(nom);
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{DateTime, Utc};
    use ent_types::internat_sorties::PersonneRemiseDto;
    use uuid::Uuid;

    fn absence(statut: &str, mode: &str, opposition: bool) -> AbsenceDto {
        AbsenceDto {
            id: Uuid::from_u128(1),
            eleve_id: Uuid::from_u128(2),
            nom: None,
            prenom: None,
            protege: false,
            du_nuit: NaiveDate::from_ymd_opt(2026, 12, 8).unwrap(),
            au_nuit: NaiveDate::from_ymd_opt(2026, 12, 10).unwrap(),
            mode: mode.into(),
            statut: statut.into(),
            tardive: false,
            annonce_qualite: "titulaire".into(),
            recupere_par_personne_id: None,
            retour_prevu: None,
            decide_le: None,
            motif_refus_texte: None,
            opposition,
            depart_effectif: None,
            cree_le: DateTime::<Utc>::default(),
        }
    }

    fn sortie(statut: &str, retard: bool) -> SortieDto {
        SortieDto {
            id: Uuid::from_u128(3),
            eleve_id: Uuid::from_u128(4),
            nom: None,
            prenom: None,
            protege: false,
            type_code: "mercredi".into(),
            debut: DateTime::<Utc>::default(),
            fin_prevue: DateTime::<Utc>::default(),
            fin_ajustee: DateTime::<Utc>::default(),
            seul: false,
            avec_personne_id: None,
            correspondant_id: None,
            statut: statut.into(),
            accord_titulaire: false,
            decision_cpe: false,
            par_autorisation_annuelle: false,
            depart_effectif: None,
            retour_effectif: None,
            opposition: false,
            motif_refus_texte: None,
            retard_demande: retard.then(DateTime::<Utc>::default),
            cree_le: DateTime::<Utc>::default(),
        }
    }

    fn personne(prenom: &str, nom: &str) -> PersonneRemiseDto {
        PersonneRemiseDto {
            personne_id: Uuid::from_u128(9),
            nom: nom.into(),
            prenom: prenom.into(),
            relation: "mere".into(),
        }
    }

    fn ligne() -> ListeRemiseLigneDto {
        ListeRemiseLigneDto {
            sortie_id: Some(Uuid::from_u128(3)),
            absence_id: None,
            eleve_id: Uuid::from_u128(4),
            nom: None,
            prenom: None,
            protege: false,
            type_code: "week_end".into(),
            debut: DateTime::<Utc>::default(),
            fin_ajustee: DateTime::<Utc>::default(),
            seul: false,
            statut: "autorisee".into(),
            personne_prevue: None,
            personnes_autorisees: vec![],
            personnes_interdites: vec![],
            interdiction_non_nominative: false,
        }
    }

    #[test]
    fn decisions_selon_etat_et_mode() {
        assert_eq!(
            decisions_absence(&absence("annoncee", "annonce", false))[0].0,
            "accepter"
        );
        assert_eq!(
            decisions_absence(&absence("demandee", "regularisation", false))[0].0,
            "regulariser"
        );
        assert!(decisions_absence(&absence("acceptee", "annonce", false)).is_empty());
        assert_eq!(
            decisions_sortie(&sortie("demandee", false))[0].0,
            "autoriser"
        );
        assert_eq!(
            decisions_sortie(&sortie("autorisee", true))[0].0,
            "accepter_retard"
        );
        assert!(decisions_sortie(&sortie("partie", false)).is_empty());
    }

    #[test]
    fn arbitrage_propose_sur_opposition_ou_blocage() {
        assert!(a_arbitrer_absence(&absence("annoncee", "annonce", true)));
        assert!(a_arbitrer_absence(&absence("bloquee", "annonce", false)));
        assert!(!a_arbitrer_absence(&absence("annoncee", "annonce", false)));
        assert!(a_arbitrer_sortie(&sortie("bloquee", false)));
    }

    #[test]
    fn un_refus_exige_un_motif() {
        assert!(composer_decision("refuser", "  ").is_err());
        assert!(composer_decision("refuser_retard", "").is_err());
        assert_eq!(
            composer_decision("refuser", "Pas de correspondant")
                .unwrap()
                .decision,
            "refuser"
        );
        assert!(composer_decision("accepter", "")
            .unwrap()
            .motif_texte
            .is_none());
        assert!(composer_decision("", "x").is_err());
        assert!(composer_decision("accepter", &"x".repeat(301)).is_err());
    }

    #[test]
    fn arbitrage_motive_et_borne() {
        assert!(composer_arbitrage("autre", "motif").is_err());
        assert!(composer_arbitrage("lever", " ").is_err());
        assert_eq!(
            composer_arbitrage("maintenir", "Désaccord persistant")
                .unwrap()
                .decision,
            "maintenir"
        );
    }

    #[test]
    fn periodes_et_libelles() {
        let d = NaiveDate::from_ymd_opt(2026, 12, 8).unwrap();
        assert_eq!(periode(d, d), "nuit du 08/12");
        assert_eq!(
            periode(d, NaiveDate::from_ymd_opt(2026, 12, 10).unwrap()),
            "nuits du 08/12 au 10/12"
        );
        assert_eq!(libelle_type_sortie("week_end"), "Week-end");
        assert_eq!(libelle_type_sortie("autre_chose"), "autre chose");
        assert_eq!(libelle_statut_sortie("bloquee"), "Bloquée (désaccord)");
    }

    #[test]
    fn statut_de_remise_d_une_absence() {
        let mut l = ligne();
        assert_eq!(libelle_statut_remise(&l), "Autorisée");
        l.sortie_id = None;
        l.absence_id = Some(Uuid::from_u128(1));
        l.statut = "annoncee".into();
        assert_eq!(libelle_statut_remise(&l), "Annoncée");
        l.statut = "acceptee".into();
        assert_eq!(libelle_statut_remise(&l), "Acceptée");
    }

    #[test]
    fn consigne_et_personnes_de_remise() {
        let mut l = ligne();
        assert!(consigne_remise(&l).is_none());
        l.personnes_interdites = vec![personne("Paul", "Martin")];
        assert!(consigne_remise(&l).unwrap().contains("Paul Martin"));
        l.interdiction_non_nominative = true;
        assert!(consigne_remise(&l).unwrap().contains("direction"));
        l.personne_prevue = Some(personne("Anne", "Durand"));
        l.personnes_autorisees = vec![personne("Anne", "Durand"), personne("Luc", "Durand")];
        assert_eq!(
            personnes_a_proposer(&l),
            vec!["Anne Durand (prévue)", "Luc Durand"]
        );
    }
}
