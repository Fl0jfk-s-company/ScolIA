//! Présentation des bourses : textes et tons, sans accès réseau (testés ci-dessous).

use ent_web_api::CompteCandidat;
use ent_web_ui::TonEtat;
use uuid::Uuid;

pub fn euros(centimes: i64) -> String {
    crate::modules::finances::modele::euros(centimes)
}

pub fn ton_statut(statut: &str) -> TonEtat {
    match statut {
        "accordee" => TonEtat::Ok,
        "instruction" | "demande" => TonEtat::Info,
        "refusee" => TonEtat::Mal,
        _ => TonEtat::Neutre,
    }
}

pub fn libelle_mode(mode: &str) -> &'static str {
    match mode {
        "deduction" => "Déduite de la facture de l'établissement",
        "famille" => "Versée à la famille",
        _ => "Mode de versement à préciser",
    }
}

/// Montant saisi en euros (« 450 », « 450,5 », « 450.50 ») vers des centimes entiers, jamais de flottant. 0,01 € à 5 000 €.
pub fn centimes_depuis(saisie: &str) -> Result<i64, String> {
    let t = saisie.trim().replace(',', ".").replace(' ', "");
    let (entier, frac) = t.split_once('.').unwrap_or((t.as_str(), ""));
    let valide = !entier.is_empty()
        && entier.chars().all(|c| c.is_ascii_digit())
        && frac.len() <= 2
        && frac.chars().all(|c| c.is_ascii_digit());
    if !valide {
        return Err("Montant en euros, par exemple 450 ou 450,50.".to_string());
    }
    let centimes = entier
        .parse::<i64>()
        .map_err(|_| "Montant trop grand.".to_string())?
        * 100
        + format!("{frac:0<2}").parse::<i64>().unwrap_or(0);
    if (1..=500_000).contains(&centimes) {
        Ok(centimes)
    } else {
        Err("Le montant annuel est compris entre 0,01 € et 5 000 €.".to_string())
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum ErreurMontant {
    Format,
    Hors,
}

/// Montant saisi en euros vers des centimes entiers, de 1 centime à `max` centimes.
pub fn centimes_borne(saisie: &str, max: i64) -> Result<i64, ErreurMontant> {
    let t = saisie.trim().replace(',', ".").replace(' ', "");
    let (entier, frac) = t.split_once('.').unwrap_or((t.as_str(), ""));
    let valide = !entier.is_empty()
        && entier.chars().all(|c| c.is_ascii_digit())
        && frac.len() <= 2
        && frac.chars().all(|c| c.is_ascii_digit());
    if !valide {
        return Err(ErreurMontant::Format);
    }
    let centimes = entier
        .parse::<i64>()
        .map_err(|_| ErreurMontant::Hors)?
        .saturating_mul(100)
        + format!("{frac:0<2}").parse::<i64>().unwrap_or(0);
    if (1..=max).contains(&centimes) {
        Ok(centimes)
    } else {
        Err(ErreurMontant::Hors)
    }
}

/// Motifs codés proposés pour un refus ou une annulation (mêmes codes que le serveur).
pub const MOTIFS_CODES: [(&str, &str); 8] = [
    ("", "Aucun (texte libre seul)"),
    ("plafond_depasse", "Ressources au-dessus du plafond"),
    ("depot_tardif", "Dépôt après la date limite"),
    ("pieces_manquantes", "Pièces manquantes"),
    ("hors_conditions", "Conditions non remplies"),
    ("doublon", "Dossier en double"),
    ("changement_de_situation", "Changement de situation"),
    ("erreur_de_saisie", "Erreur de saisie"),
];

/// Financeurs, dépenses visées, primes et motifs (mêmes codes que le serveur).
pub const FINANCEURS: [(&str, &str); 5] = [
    ("region", "Région"),
    ("departement", "Département"),
    ("commune", "Commune"),
    ("etablissement", "Établissement"),
    ("autre", "Autre financeur"),
];
pub const CIBLES_AIDE: [(&str, &str); 6] = [
    ("restauration", "Restauration"),
    ("internat", "Internat"),
    ("scolarite", "Scolarité"),
    ("voyage", "Voyage scolaire"),
    ("equipement", "Équipement"),
    ("autre", "Autre dépense"),
];
pub const PRIMES: [(&str, &str); 4] = [
    ("internat", "Prime d'internat"),
    ("equipement", "Prime d'équipement"),
    ("reprise_etudes", "Prime de reprise d'études"),
    ("merite", "Bourse au mérite"),
];
pub const MOTIFS_ANNULATION: [(&str, &str); 5] = [
    ("changement_de_situation", "Changement de situation"),
    ("erreur_de_saisie", "Erreur de saisie"),
    ("depart_de_l_etablissement", "Départ de l'établissement"),
    ("doublon", "Doublon"),
    ("autre", "Autre motif"),
];
pub const MOTIFS_RECOURS: [(&str, &str); 4] = [
    ("erreur_de_l_administration", "Erreur de l'administration"),
    ("pieces_nouvelles", "Pièces nouvelles"),
    ("changement_de_situation", "Changement de situation"),
    ("autre", "Autre motif"),
];

/// Liste de choix `(code, libellé)` pour un composant de sélection.
pub fn options(table: &[(&str, &str)]) -> Vec<(String, String)> {
    table
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect()
}

/// Cycles de la bourse nationale : collège (échelons 1 à 3), lycée (1 à 6).
pub const CYCLES: [(&str, &str); 2] = [("college", "Collège"), ("lycee", "Lycée")];

pub fn libelle_cycle(cycle: &str) -> &'static str {
    match cycle {
        "college" => "Collège",
        "lycee" => "Lycée",
        _ => "Sans cycle",
    }
}

/// Dernier échelon du cycle (le collège s'arrête à 3).
pub fn echelon_max(cycle: &str) -> i16 {
    if cycle == "college" {
        3
    } else {
        6
    }
}

/// Échelons proposés pour un cycle ; sans cycle, 1 à 6.
pub fn options_echelons(cycle: &str) -> Vec<(String, String)> {
    (1..=echelon_max(cycle))
        .map(|n| (n.to_string(), format!("Échelon {n}")))
        .collect()
}

/// Montant du barème pour (cycle, échelon), s'il est posé.
pub fn montant_du_bareme(
    lignes: &[ent_web_api::LigneBaremeBourse],
    cycle: &str,
    echelon: i16,
) -> Option<i64> {
    lignes
        .iter()
        .find(|l| l.cycle == cycle && l.echelon == echelon)
        .map(|l| l.montant_annuel_centimes)
}

/// Montant en centimes réécrit en euros pour un champ de saisie (« 450,50 », « 450 »), sans flottant.
pub fn saisie_euros(centimes: i64) -> String {
    if centimes % 100 == 0 {
        (centimes / 100).to_string()
    } else {
        format!("{},{:02}", centimes / 100, centimes % 100)
    }
}

/// Durée en heures lue en jours et heures (« 2 j 5 h »).
pub fn duree_lisible(heures: i64) -> String {
    let h = heures.max(0);
    if h < 24 {
        format!("{h} h")
    } else {
        format!("{} j {} h", h / 24, h % 24)
    }
}

/// Cibles d'une aide du fonds (mêmes codes que le serveur).
pub const CIBLES_FONDS: [(&str, &str); 5] = [
    ("restauration", "Restauration"),
    ("internat", "Internat"),
    ("scolarite", "Scolarité"),
    ("voyage", "Voyage scolaire"),
    ("autre", "Autre dépense"),
];

/// Motifs codés d'un refus ou d'une annulation au fonds (mêmes codes que le serveur ; jamais de texte libre).
pub const MOTIFS_FONDS: [(&str, &str); 8] = [
    ("situation_familiale", "Situation familiale"),
    (
        "ressources_insuffisantes",
        "Ressources insuffisantes du foyer",
    ),
    ("plafond_du_fonds", "Plafond du fonds atteint"),
    ("hors_conditions", "Hors des conditions du fonds"),
    ("pieces_manquantes", "Pièces manquantes"),
    ("doublon", "Demande en double"),
    ("erreur_de_saisie", "Erreur de saisie"),
    ("autre", "Autre motif"),
];

pub fn libelle_statut_fonds(statut: &str) -> &'static str {
    match statut {
        "deposee" => "Déposée",
        "commission" => "En commission",
        "accordee" => "Accordée",
        "refusee" => "Refusée",
        "annulee" => "Annulée",
        _ => "Inconnu",
    }
}

pub fn ton_statut_fonds(statut: &str) -> TonEtat {
    match statut {
        "accordee" => TonEtat::Ok,
        "deposee" | "commission" => TonEtat::Info,
        "refusee" => TonEtat::Mal,
        _ => TonEtat::Neutre,
    }
}

/// Part du plafond déjà accordée, en pourcentage entier borné à 100 (arithmétique entière, jamais de flottant).
pub fn pourcentage_engage(accorde: i64, plafond: i64) -> i64 {
    if plafond <= 0 {
        return 0;
    }
    (accorde.saturating_mul(100) / plafond).clamp(0, 100)
}

pub fn libelle_statut_personnel(statut: &str) -> &'static str {
    match statut {
        "demande" => "Demande",
        "instruction" => "En instruction",
        "accordee" => "Accordée",
        "refusee" => "Refusée",
        "annulee" => "Annulée",
        _ => "Inconnu",
    }
}

pub fn libelle_statut_echeance(statut: &str) -> &'static str {
    match statut {
        "prevue" => "À verser",
        "versee" => "Versée",
        "annulee" => "Annulée",
        _ => "Inconnu",
    }
}

pub fn ton_echeance(statut: &str) -> TonEtat {
    match statut {
        "versee" => TonEtat::Ok,
        "prevue" => TonEtat::Info,
        _ => TonEtat::Neutre,
    }
}

pub const NOMS_TRIMESTRES: [&str; 3] = ["1er trimestre", "2e trimestre", "3e trimestre"];

/// Comptes proposés à la désignation d'un membre ; la première ligne, vide, oblige à choisir.
pub fn options_comptes(candidats: &[CompteCandidat]) -> Vec<(String, String)> {
    std::iter::once((String::new(), "Choisir un compte".to_string()))
        .chain(
            candidats
                .iter()
                .map(|c| (c.user_id.to_string(), format!("{} ({})", c.libelle, c.role))),
        )
        .collect()
}

/// Compte à désigner : seulement s'il figure dans la liste affichée (jamais un choix d'une recherche précédente).
pub fn compte_retenu(choix: &str, candidats: &[CompteCandidat]) -> Option<Uuid> {
    let id = choix.trim().parse::<Uuid>().ok()?;
    candidats.iter().any(|c| c.user_id == id).then_some(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_compte_d_une_recherche_precedente_n_est_pas_designe() {
        let c = |n: u128, l: &str| CompteCandidat {
            user_id: Uuid::from_u128(n),
            libelle: l.into(),
            role: "parent".into(),
        };
        let dupont = Uuid::from_u128(1).to_string();
        assert_eq!(
            compte_retenu(&dupont, &[c(1, "Dupont")]),
            Some(Uuid::from_u128(1))
        );
        assert_eq!(compte_retenu(&dupont, &[c(2, "Martin")]), None);
        assert_eq!(compte_retenu("", &[c(2, "Martin")]), None);
        let options = options_comptes(&[c(2, "Martin")]);
        assert_eq!(options.len(), 2);
        assert!(options[0].0.is_empty());
    }

    #[test]
    fn les_montants_en_euros_deviennent_des_centimes_exacts() {
        assert_eq!(centimes_depuis("450"), Ok(45_000));
        assert_eq!(centimes_depuis("450,5"), Ok(45_050));
        assert_eq!(centimes_depuis(" 1 234.56 "), Ok(123_456));
        assert_eq!(centimes_depuis("5000"), Ok(500_000));
        for mauvais in [
            "", "0", "0,00", "5000,01", "12,345", "-3", "abc", "1,2,3", ",5",
        ] {
            assert!(centimes_depuis(mauvais).is_err(), "{mauvais}");
        }
    }

    #[test]
    fn les_durees_se_lisent_en_jours_et_heures() {
        assert_eq!(duree_lisible(5), "5 h");
        assert_eq!(duree_lisible(53), "2 j 5 h");
        assert_eq!(duree_lisible(-3), "0 h");
        assert_eq!(options(&PRIMES).len(), 4);
    }

    #[test]
    fn le_fonds_se_lit_en_pourcentage_entier() {
        assert_eq!(pourcentage_engage(25_000, 100_000), 25);
        assert_eq!(pourcentage_engage(100_000, 100_000), 100);
        assert_eq!(pourcentage_engage(1, 0), 0);
        assert_eq!(pourcentage_engage(200_000, 100_000), 100);
        assert_eq!(ton_statut_fonds("commission"), TonEtat::Info);
        assert_eq!(libelle_statut_fonds("refusee"), "Refusée");
    }

    #[test]
    fn le_ton_suit_le_statut() {
        assert_eq!(ton_statut("accordee"), TonEtat::Ok);
        assert_eq!(ton_statut("refusee"), TonEtat::Mal);
        assert_eq!(ton_statut("autre"), TonEtat::Neutre);
    }

    #[test]
    fn une_echeance_se_lit_en_toutes_lettres() {
        assert_eq!(libelle_statut_echeance("prevue"), "À verser");
        assert_eq!(libelle_statut_echeance("versee"), "Versée");
        assert_eq!(ton_echeance("versee"), TonEtat::Ok);
        assert_eq!(ton_echeance("annulee"), TonEtat::Neutre);
    }

    #[test]
    fn le_mode_de_versement_est_en_toutes_lettres() {
        assert!(libelle_mode("deduction").contains("facture"));
        assert!(libelle_mode("famille").contains("famille"));
        assert!(libelle_mode("?").contains("préciser"));
    }

    #[test]
    fn le_college_n_a_que_trois_echelons() {
        assert_eq!(options_echelons("college").len(), 3);
        assert_eq!(options_echelons("lycee").len(), 6);
        assert_eq!(options_echelons("").len(), 6);
        assert_eq!(libelle_cycle("college"), "Collège");
        assert_eq!(libelle_cycle(""), "Sans cycle");
    }

    #[test]
    fn le_montant_du_bareme_se_lit_par_cycle_et_echelon() {
        let l = vec![ent_web_api::LigneBaremeBourse {
            cycle: "lycee".into(),
            echelon: 2,
            montant_annuel_centimes: 45_050,
            plafond_ressources_centimes: None,
        }];
        assert_eq!(montant_du_bareme(&l, "lycee", 2), Some(45_050));
        assert_eq!(montant_du_bareme(&l, "college", 2), None);
        assert_eq!(montant_du_bareme(&l, "lycee", 3), None);
        assert_eq!(saisie_euros(45_050), "450,50");
        assert_eq!(saisie_euros(45_000), "450");
        assert_eq!(centimes_depuis(&saisie_euros(45_005)), Ok(45_005));
    }
}
