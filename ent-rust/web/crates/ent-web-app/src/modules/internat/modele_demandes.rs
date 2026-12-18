//! Logique pure des écrans « À traiter » et « Présents » de l'internat (socle 41, lots I3 et I6) : libellés, tons, actions
//! proposées selon l'état renvoyé par le serveur, texte du motif. Aucune règle métier : le serveur décide (droits,
//! qui peut trancher, élèves protégés jamais nommés).

use chrono::{DateTime, Utc};
use ent_types::internat_rentree::{
    AcceptationChambreDto, CapaciteUniteDto, ChambreProposeeDto, ClotureDto, PlaceAccepteeDto,
    TableauRentreeLigneDto,
};
use ent_types::internat_securite::PresentNuitDto;
use ent_types::internat_securite::PresentsNuitDto;
use ent_types::internat_sorties::{AbsenceDto, SortieDto};
use ent_types::internat_vie::{
    EvenementDto, EvenementSaisieDto, LiaisonDto, LiaisonSaisieDto, ParticipantEvenementSaisieDto,
};
use ent_web_ui::TonEtat;
use uuid::Uuid;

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

/// Libellé d'une unité d'hébergement (`filles`, `garcons`, `pmr`).
pub fn libelle_unite(code: &str) -> String {
    match code {
        "filles" => "Filles".into(),
        "garcons" => "Garçons".into(),
        "pmr" => "Accessibilité (PMR)".into(),
        autre => autre.to_string(),
    }
}

/// « 12 libres sur 40 (28 occupés) ».
pub fn resume_capacite(u: &CapaciteUniteDto) -> String {
    format!(
        "{} libres sur {} ({} occupés)",
        u.lits_libres, u.lits_actifs, u.lits_occupes
    )
}

/// Les lits libres sont une alerte quand il n'en reste aucun ; un bilan incohérent (négatif) n'est jamais masqué.
pub fn ton_capacite(u: &CapaciteUniteDto) -> TonEtat {
    if u.lits_libres < 0 {
        TonEtat::Mal
    } else if u.lits_libres == 0 {
        TonEtat::Avertissement
    } else {
        TonEtat::Ok
    }
}

/// État d'une ligne du tableau de rentrée.
pub fn etat_rentree(l: &TableauRentreeLigneDto) -> (&'static str, TonEtat) {
    if l.a_reconduire {
        (
            "À reconduire (chambre de l'an dernier)",
            TonEtat::Avertissement,
        )
    } else if l.chambre_code.is_none() {
        ("Pas encore logé", TonEtat::Mal)
    } else if l.installation.is_none() {
        ("Logé, installation à réserver", TonEtat::Avertissement)
    } else {
        ("Prêt", TonEtat::Ok)
    }
}

pub fn libelle_nature_evenement(code: &str) -> String {
    match code {
        "incident" => "Incident".into(),
        "comportement" => "Comportement".into(),
        "intrusion" => "Intrusion".into(),
        "alarme" => "Alarme".into(),
        "malaise" => "Malaise".into(),
        "degradation" => "Dégradation".into(),
        "objet_dangereux" => "Objet dangereux".into(),
        autre => autre.to_string(),
    }
}

pub fn libelle_niveau_evenement(code: &str) -> &'static str {
    match code {
        "information" => "Information",
        "important" => "Important",
        "critique" => "Critique",
        _ => "Niveau inconnu",
    }
}

pub fn ton_niveau_evenement(code: &str) -> TonEtat {
    match code {
        "critique" => TonEtat::Mal,
        "important" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

/// Titre d'un événement : l'accusé minimal ne dit que la nature et l'heure (le détail n'est pas lisible par l'acteur).
pub fn titre_evenement(e: &EvenementDto) -> String {
    if e.accuse_minimal {
        format!(
            "{} (détail non accessible)",
            libelle_nature_evenement(&e.nature)
        )
    } else {
        libelle_nature_evenement(&e.nature)
    }
}

/// Nom d'un participant : adulte sans nom, élève protégé jamais nommé.
pub fn nom_participant(p: &ent_types::internat_vie::ParticipantEvenementDto) -> String {
    if p.eleve_id.is_none() {
        return "Adulte".to_string();
    }
    nom_eleve(&p.prenom, &p.nom, p.protege)
}

/// Texte d'un fait de liaison : le libellé du code ; le texte libre seulement s'il est rendu (jamais pour la vie scolaire de jour).
pub fn texte_liaison(l: &LiaisonDto) -> String {
    match &l.texte {
        Some(t) if !t.trim().is_empty() => format!("{} : {}", l.libelle, t.trim()),
        _ => l.libelle.clone(),
    }
}

/// Les places d'une chambre proposée, telles que le serveur attend leur acceptation (accessibilité : réglée à part).
pub fn acceptation(annee_id: Uuid, c: &ChambreProposeeDto) -> AcceptationChambreDto {
    AcceptationChambreDto {
        annee_id,
        places: c
            .places
            .iter()
            .map(|p| PlaceAccepteeDto {
                eleve_id: p.eleve_id,
                lit_id: p.lit_id,
                besoin_accessibilite: c.accessible_pmr,
            })
            .collect(),
    }
}

/// « Chambre 12 (garçons, 2 déjà logés, 3 places proposées) ».
pub fn resume_chambre(c: &ChambreProposeeDto) -> String {
    format!(
        "Chambre {} ({}{}, {} déjà logé(s), {} place(s) proposée(s))",
        c.chambre_code,
        c.public,
        if c.accessible_pmr { ", accessible" } else { "" },
        c.deja_occupes,
        c.places.len()
    )
}

/// Message après une clôture d'année.
pub fn message_cloture_annee(c: &ClotureDto) -> String {
    if c.deja_close {
        "L'année était déjà close : rien n'a changé.".to_string()
    } else {
        format!(
            "Année close : {} affectation(s) terminée(s), {} séjour(s) resynchronisé(s).",
            c.affectations_closes, c.sejours_resynchronises
        )
    }
}

/// Natures d'événement proposées (codes du serveur).
pub const NATURES_EVENEMENT: [(&str, &str); 7] = [
    ("incident", "Incident"),
    ("comportement", "Comportement"),
    ("intrusion", "Intrusion"),
    ("alarme", "Alarme"),
    ("malaise", "Malaise"),
    ("degradation", "Dégradation"),
    ("objet_dangereux", "Objet dangereux"),
];

pub const NIVEAUX_EVENEMENT: [(&str, &str); 3] = [
    ("information", "Information"),
    ("important", "Important"),
    ("critique", "Critique"),
];

/// Rôles d'un élève dans un événement.
pub const ROLES_PARTICIPANT: [(&str, &str); 4] = [
    ("present", "Présent"),
    ("temoin", "Témoin"),
    ("victime", "Victime"),
    ("auteur_presume", "Auteur présumé"),
];

/// Élèves de la nuit, pour choisir sur qui porte un fait ou un événement : `(identifiant, libellé)`. Un élève protégé
/// est retrouvé par son lit, jamais nommé.
pub fn options_eleves(p: &PresentsNuitDto) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = p
        .zones
        .iter()
        .flat_map(|z| z.lignes.iter())
        .map(|l| {
            (
                l.eleve_id.to_string(),
                format!(
                    "{} ({})",
                    nom_eleve(&l.prenom, &l.nom, l.protege),
                    lieu_present(l)
                ),
            )
        })
        .collect();
    v.sort_by(|a, b| a.1.cmp(&b.1));
    v
}

const LIMITE_TEXTE: usize = 1000;

/// Fait de liaison à envoyer : un élève et un code sont requis ; le texte libre est facultatif et borné.
pub fn composer_liaison(
    eleve: &str,
    code: &str,
    texte: &str,
) -> Result<LiaisonSaisieDto, &'static str> {
    let eleve_id = Uuid::parse_str(eleve).map_err(|_| "Choisissez l'élève.")?;
    if code.trim().is_empty() {
        return Err("Choisissez le code du fait.");
    }
    let t = texte.trim();
    if t.chars().count() > LIMITE_TEXTE {
        return Err("Le texte est limité à 1 000 caractères.");
    }
    Ok(LiaisonSaisieDto {
        eleve_id,
        code: code.trim().to_string(),
        texte: (!t.is_empty()).then(|| t.to_string()),
        nuit: None,
    })
}

/// Événement à déclarer : nature et niveau requis ; un élève concerné est facultatif (avec son rôle).
pub fn composer_evenement(
    nature: &str,
    niveau: &str,
    complement: &str,
    eleve: &str,
    role: &str,
) -> Result<EvenementSaisieDto, &'static str> {
    if !NATURES_EVENEMENT.iter().any(|(c, _)| *c == nature) {
        return Err("Choisissez la nature de l'événement.");
    }
    if !NIVEAUX_EVENEMENT.iter().any(|(c, _)| *c == niveau) {
        return Err("Choisissez le niveau.");
    }
    let t = complement.trim();
    if t.chars().count() > LIMITE_TEXTE {
        return Err("Le complément est limité à 1 000 caractères.");
    }
    let participants = if eleve.trim().is_empty() {
        Vec::new()
    } else {
        let eleve_id = Uuid::parse_str(eleve).map_err(|_| "Élève inconnu.")?;
        if !ROLES_PARTICIPANT.iter().any(|(c, _)| *c == role) {
            return Err("Choisissez le rôle de l'élève.");
        }
        vec![ParticipantEvenementSaisieDto {
            eleve_id: Some(eleve_id),
            user_id: None,
            role: role.to_string(),
        }]
    };
    Ok(EvenementSaisieDto {
        nature: nature.to_string(),
        niveau: Some(niveau.to_string()),
        a: None,
        zone_id: None,
        chambre_id: None,
        mesures_code: None,
        participants,
        complement: (!t.is_empty()).then(|| t.to_string()),
    })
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

    #[test]
    fn capacite_et_rentree() {
        let u = |l: i64| CapaciteUniteDto {
            unite: "filles".into(),
            lits_actifs: 40,
            lits_occupes: 40 - l,
            lits_libres: l,
        };
        assert!(matches!(ton_capacite(&u(0)), TonEtat::Avertissement));
        assert!(matches!(ton_capacite(&u(3)), TonEtat::Ok));
        assert!(matches!(ton_capacite(&u(-1)), TonEtat::Mal));
        assert_eq!(resume_capacite(&u(12)), "12 libres sur 40 (28 occupés)");
        assert_eq!(libelle_unite("pmr"), "Accessibilité (PMR)");
        let mut l = TableauRentreeLigneDto {
            eleve_id: Uuid::from_u128(1),
            nom: None,
            prenom: None,
            chambre_code: None,
            lit_numero: None,
            installation: None,
            voeux: 0,
            reinscrit: false,
            a_reconduire: false,
        };
        assert_eq!(etat_rentree(&l).0, "Pas encore logé");
        l.chambre_code = Some("12".into());
        assert_eq!(etat_rentree(&l).0, "Logé, installation à réserver");
        l.a_reconduire = true;
        assert!(etat_rentree(&l).0.starts_with("À reconduire"));
    }

    #[test]
    fn evenements_et_liaison() {
        assert_eq!(
            libelle_nature_evenement("objet_dangereux"),
            "Objet dangereux"
        );
        assert_eq!(libelle_niveau_evenement("critique"), "Critique");
        assert!(matches!(ton_niveau_evenement("critique"), TonEtat::Mal));
        let p = ent_types::internat_vie::ParticipantEvenementDto {
            eleve_id: None,
            nom: None,
            prenom: None,
            protege: false,
            user_id: Some(Uuid::from_u128(5)),
            role: "temoin".into(),
        };
        assert_eq!(nom_participant(&p), "Adulte");
        let p2 = ent_types::internat_vie::ParticipantEvenementDto {
            eleve_id: Some(Uuid::from_u128(6)),
            protege: true,
            ..p
        };
        assert_eq!(nom_participant(&p2), "Élève protégé");
    }

    #[test]
    fn acceptation_et_clôture() {
        use ent_types::internat_rentree::PlaceProposeeDto;
        let c = ChambreProposeeDto {
            chambre_id: Uuid::from_u128(1),
            chambre_code: "12".into(),
            public: "garcons".into(),
            accessible_pmr: true,
            deja_occupes: 1,
            places: vec![PlaceProposeeDto {
                eleve_id: Uuid::from_u128(2),
                nom: None,
                prenom: None,
                niveau: None,
                lit_id: Uuid::from_u128(3),
                lit_numero: 1,
                raisons: vec![],
            }],
        };
        let a = acceptation(Uuid::from_u128(9), &c);
        assert_eq!(a.places.len(), 1);
        assert!(a.places[0].besoin_accessibilite);
        assert!(resume_chambre(&c).contains("accessible"));
        let mut r = ClotureDto {
            annee_id: Uuid::from_u128(9),
            fin: chrono::NaiveDate::from_ymd_opt(2027, 7, 4).unwrap(),
            affectations_closes: 40,
            sejours_resynchronises: 3,
            deja_close: false,
        };
        assert!(message_cloture_annee(&r).contains("40 affectation"));
        r.deja_close = true;
        assert!(message_cloture_annee(&r).contains("déjà close"));
    }

    #[test]
    fn composition_des_saisies_de_nuit() {
        let id = Uuid::from_u128(4).to_string();
        assert!(composer_liaison("", "calme", "").is_err());
        assert!(composer_liaison(&id, " ", "").is_err());
        assert!(composer_liaison(&id, "calme", &"x".repeat(1001)).is_err());
        let l = composer_liaison(&id, "calme", "  RAS  ").unwrap();
        assert_eq!(l.texte.as_deref(), Some("RAS"));
        assert!(composer_liaison(&id, "calme", " ").unwrap().texte.is_none());

        assert!(composer_evenement("zzz", "important", "", "", "").is_err());
        assert!(composer_evenement("incident", "zzz", "", "", "").is_err());
        let e = composer_evenement("malaise", "critique", " vertige ", "", "").unwrap();
        assert!(e.participants.is_empty());
        assert_eq!(e.complement.as_deref(), Some("vertige"));
        assert!(composer_evenement("incident", "important", "", &id, "zzz").is_err());
        let e = composer_evenement("incident", "important", "", &id, "temoin").unwrap();
        assert_eq!(e.participants.len(), 1);
        assert!(composer_evenement("incident", "important", "", "pas-un-uuid", "temoin").is_err());
    }
}
