//! Logique d'écran pure de la caisse de guichet : montants, coupures, composition des corps, phrases lisibles. Aucune règle métier
//! (plafond des espèces, double comptage, droits) : le serveur décide, l'écran prépare la saisie et affiche.

use ent_types::paiements_caisse::*;
use ent_types::paiements_reglement::ReglementListeDto;
use uuid::Uuid;

/// Au-delà, le serveur exige un second comptage identique (S-170) ; l'écran n'en fait qu'une aide d'affichage.
pub const SEUIL_DOUBLE_COMPTAGE_CENTIMES: i64 = 50_000;

/// Coupures et pièces comptées à la clôture, de la plus petite à la plus grande (liste fermée du serveur).
pub const COUPURES: [i32; 15] = [
    1, 2, 5, 10, 20, 50, 100, 200, 500, 1000, 2000, 5000, 10000, 20000, 50000,
];

/// `123456` → `1 234,56 €`.
pub fn euros(centimes: i64) -> String {
    let signe = if centimes < 0 { "-" } else { "" };
    let abs = centimes.unsigned_abs();
    let entiers = (abs / 100).to_string();
    let mut groupes = String::new();
    for (i, c) in entiers.chars().enumerate() {
        if i > 0 && (entiers.len() - i).is_multiple_of(3) {
            groupes.push('\u{202F}');
        }
        groupes.push(c);
    }
    format!("{signe}{groupes},{:02}\u{a0}€", abs % 100)
}

/// Saisie d'un montant en euros (`12`, `12,5`, `1 200,00`) → centimes, strictement positif.
pub fn centimes_depuis_saisie(s: &str) -> Result<i64, String> {
    match centimes_ou_zero(s)? {
        0 => Err("Le montant doit être supérieur à zéro.".into()),
        c => Ok(c),
    }
}

/// Même saisie, zéro admis : une enveloppe peut arriver vide.
pub fn centimes_ou_zero(s: &str) -> Result<i64, String> {
    let propre: String = s
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '€' && *c != '\u{202F}')
        .map(|c| if c == '.' { ',' } else { c })
        .collect();
    if propre.is_empty() {
        return Err("Montant obligatoire.".into());
    }
    let (e, d) = propre.split_once(',').unwrap_or((propre.as_str(), ""));
    if e.is_empty()
        || !e.chars().all(|c| c.is_ascii_digit())
        || d.len() > 2
        || !d.chars().all(|c| c.is_ascii_digit())
        || e.len() > 9
    {
        return Err("Montant invalide (exemple : 1 200,00).".into());
    }
    let cents = match d.len() {
        0 => 0,
        1 => d.parse::<i64>().map_err(|_| "Montant invalide.")? * 10,
        _ => d.parse::<i64>().map_err(|_| "Montant invalide.")?,
    };
    Ok(e.parse::<i64>().map_err(|_| "Montant invalide.")? * 100 + cents)
}

/// `5000` → `50 €`, `50` → `0,50 €`.
pub fn libelle_coupure(c: i32) -> String {
    if c < 100 {
        format!("{},{:02}\u{a0}€", c / 100, c % 100)
    } else {
        format!("{}\u{a0}€", c / 100)
    }
}

/// Total d'un comptage saisi par coupure : `(coupure, quantité)`.
pub fn total_comptage(l: &[(i32, i32)]) -> i64 {
    l.iter().map(|(c, q)| i64::from(*c) * i64::from(*q)).sum()
}

/// Lignes envoyées : seules les coupures comptées (quantité > 0).
pub fn lignes_comptage(l: &[(i32, i32)]) -> Vec<LigneComptage> {
    l.iter()
        .filter(|(_, q)| *q > 0)
        .map(|(c, q)| LigneComptage {
            coupure_centimes: *c,
            quantite: *q,
        })
        .collect()
}

/// Quantité saisie : vide = 0 ; entier positif seulement.
pub fn quantite_depuis_saisie(s: &str) -> Result<i32, String> {
    let t = s.trim();
    if t.is_empty() {
        return Ok(0);
    }
    t.parse::<i32>()
        .ok()
        .filter(|q| (0..=100_000).contains(q))
        .ok_or_else(|| "Quantité : un nombre entier positif.".to_string())
}

/// Un second comptage est-il à saisir ? (aide d'affichage : le serveur reste juge)
pub fn double_comptage_attendu(theorique: i64, compte: i64) -> bool {
    theorique > SEUIL_DOUBLE_COMPTAGE_CENTIMES || compte > SEUIL_DOUBLE_COMPTAGE_CENTIMES
}

/// Corps de clôture : comptage, second comptage éventuel, motif de l'écart si le compté diffère du théorique.
pub fn composer_cloture(
    theorique: i64,
    comptage: &[(i32, i32)],
    second: &[(i32, i32)],
    motif: &str,
) -> Result<CloturerBody, String> {
    let compte = total_comptage(comptage);
    let double = double_comptage_attendu(theorique, compte);
    if double && total_comptage(second) != compte {
        return Err(if total_comptage(second) == 0 {
            "Au-delà de 500 €, comptez une seconde fois.".into()
        } else {
            "Les deux comptages diffèrent : recomptez.".into()
        });
    }
    let motif = motif.trim();
    if compte != theorique && motif.chars().count() < 3 {
        return Err(
            "Le comptage diffère du solde théorique : indiquez le motif de l'écart.".into(),
        );
    }
    Ok(CloturerBody {
        comptage: lignes_comptage(comptage),
        second_comptage: double.then(|| lignes_comptage(second)),
        // Un motif saisi part toujours : un mouvement passé entre-temps par un collègue change le théorique du serveur.
        motif_ecart: (motif.chars().count() >= 3).then(|| motif.to_string()),
    })
}

pub fn composer_caisse(libelle: &str, lieu: &str, nature: &str) -> Result<CreerCaisseBody, String> {
    let l = libelle.trim();
    if l.is_empty() {
        return Err("Libellé obligatoire.".into());
    }
    let lieu = lieu.trim();
    Ok(CreerCaisseBody {
        libelle: l.to_string(),
        lieu: (!lieu.is_empty()).then(|| lieu.to_string()),
        nature: Some(nature.to_string()),
    })
}

/// Mouvement manuel : `apport`, `retrait` (motif), `remise_banque` (référence du bordereau) ou `encaissement` d'un règlement en espèces.
pub fn composer_mouvement(
    nature: &str,
    montant: &str,
    reglement: &str,
    reference: &str,
    motif: &str,
) -> Result<MouvementBody, String> {
    let texte = |s: &str| {
        let t = s.trim();
        (!t.is_empty()).then(|| t.to_string())
    };
    match nature {
        "encaissement" => {
            // « recharge:<id> » désigne une recharge de porte-monnaie, sinon un règlement.
            let (recharge, brut) = match reglement.trim().strip_prefix("recharge:") {
                Some(r) => (true, r),
                None => (false, reglement.trim()),
            };
            let id = Uuid::parse_str(brut)
                .map_err(|_| "Choisissez le règlement en espèces à faire entrer.".to_string())?;
            Ok(MouvementBody {
                nature: nature.into(),
                montant_centimes: None,
                reglement_id: (!recharge).then_some(id),
                recharge_id: recharge.then_some(id),
                reference: None,
                motif: None,
            })
        }
        "apport" | "retrait" | "remise_banque" => {
            let m = centimes_depuis_saisie(montant)?;
            if nature != "remise_banque" && motif.trim().chars().count() < 3 {
                return Err(
                    "Un apport ou un retrait porte un motif (3 caractères au moins).".into(),
                );
            }
            if nature == "remise_banque" && texte(reference).is_none() {
                return Err("Indiquez la référence du bordereau de remise.".into());
            }
            Ok(MouvementBody {
                nature: nature.into(),
                montant_centimes: Some(m),
                reglement_id: None,
                recharge_id: None,
                reference: texte(reference),
                motif: texte(motif),
            })
        }
        _ => Err("Nature de mouvement inconnue.".into()),
    }
}

/// Le nom de la famille est exigé : sans lui, la comptabilité ne sait pas à qui rattacher l'enveloppe.
pub fn composer_enveloppe(
    moyen: &str,
    montant: &str,
    depose_par: &str,
) -> Result<RecevoirEnveloppeBody, String> {
    if moyen.is_empty() {
        return Err("Choisissez le moyen de paiement.".into());
    }
    let nom = depose_par.trim();
    if !(2..=120).contains(&nom.chars().count()) {
        return Err("Indiquez la famille ou l'élève (2 à 120 caractères).".into());
    }
    Ok(RecevoirEnveloppeBody {
        moyen: moyen.to_string(),
        montant_declare_centimes: centimes_depuis_saisie(montant)?,
        compte_id: None,
        depose_par: Some(nom.to_string()),
    })
}

/// Réception : le compté est saisi, le motif n'est exigé que si le compté diffère du déclaré.
pub fn composer_reception(
    declare: i64,
    compte: &str,
    motif: &str,
) -> Result<ReceptionnerEnveloppeBody, String> {
    let c = centimes_ou_zero(compte)?;
    let motif = motif.trim();
    if c != declare && motif.chars().count() < 3 {
        return Err("Le montant compté diffère du déclaré : indiquez le motif de l'écart.".into());
    }
    Ok(ReceptionnerEnveloppeBody {
        montant_compte_centimes: c,
        motif_ecart: (c != declare).then(|| motif.to_string()),
    })
}

pub fn composer_motif(s: &str) -> Result<ContrePasserBody, String> {
    let t = s.trim();
    if t.chars().count() < 3 {
        return Err("Motif de 3 caractères au moins.".into());
    }
    Ok(ContrePasserBody {
        motif: t.to_string(),
    })
}

/// Mouvements déjà corrigés : c'est la contre-passation qui désigne le mouvement d'origine, pas l'inverse.
pub fn mouvements_corriges(l: &[MouvementDto]) -> Vec<Uuid> {
    l.iter().filter_map(|m| m.contre_passe_id).collect()
}

pub fn composer_remise(cochees: &[Uuid]) -> Result<CreerRemiseBody, String> {
    if cochees.is_empty() {
        return Err("Cochez au moins un chèque.".into());
    }
    if cochees.len() > 500 {
        return Err("Une remise compte 500 chèques au plus.".into());
    }
    Ok(CreerRemiseBody {
        reglement_ids: cochees.to_vec(),
    })
}

pub fn somme_cochees(l: &[ReglementListeDto], cochees: &[Uuid]) -> i64 {
    l.iter()
        .filter(|r| cochees.contains(&r.id))
        .map(|r| r.montant_centimes)
        .sum()
}

pub fn libelle_nature_mouvement(n: &str) -> &'static str {
    match n {
        "encaissement" => "Encaissement en espèces",
        "apport" => "Apport de monnaie",
        "retrait" => "Retrait",
        "remise_banque" => "Remise en banque",
        "contre_passation" => "Contre-passation",
        _ => "Mouvement",
    }
}

pub fn libelle_moyen(m: &str) -> &'static str {
    match m {
        "cheque" => "Chèque",
        "especes" => "Espèces",
        _ => "Autre",
    }
}

pub fn libelle_statut_enveloppe(s: &str) -> &'static str {
    match s {
        "a_remettre" => "À remettre à la comptabilité",
        "receptionnee" => "Reçue par la comptabilité",
        "annulee" => "Annulée",
        _ => "Enveloppe",
    }
}

pub fn phrase_caisse(c: &CaisseDto) -> String {
    let etat = if c.etat == "archivee" {
        "archivée".to_string()
    } else {
        match (c.session_ouverte_id, c.solde_theorique_centimes) {
            (Some(_), Some(s)) => format!("session ouverte, solde théorique {}", euros(s)),
            _ => "fermée".to_string(),
        }
    };
    let lieu = c
        .lieu
        .as_deref()
        .map(|l| format!(" · {l}"))
        .unwrap_or_default();
    let nature = if c.nature == "temporaire" {
        " · temporaire"
    } else {
        ""
    };
    format!("{}{lieu}{nature} — {etat}", c.libelle)
}

pub fn phrase_mouvement(m: &MouvementDto, corrige: bool) -> String {
    let mut t = format!(
        "{} · {}",
        libelle_nature_mouvement(&m.nature),
        euros(m.montant_centimes)
    );
    if let Some(r) = &m.reference {
        t.push_str(&format!(" · bordereau {r}"));
    }
    if let Some(x) = &m.motif {
        t.push_str(&format!(" · {x}"));
    }
    if corrige {
        t.push_str(" · contre-passé");
    }
    t
}

pub fn phrase_session(s: &SessionDto) -> String {
    if s.statut == "ouverte" {
        format!(
            "Session ouverte avec un fond de {} · solde théorique {}",
            euros(s.fond_ouverture_centimes),
            euros(s.solde_theorique_centimes)
        )
    } else {
        let ecart = s.ecart_centimes.unwrap_or(0);
        let fin = if ecart == 0 {
            "sans écart".to_string()
        } else {
            format!("écart {}", euros(ecart))
        };
        format!(
            "Session close : compté {}, {fin}{}",
            euros(s.compte_centimes.unwrap_or(0)),
            if s.double_comptage == Some(true) {
                " (double comptage)"
            } else {
                ""
            }
        )
    }
}

pub fn phrase_enveloppe(e: &EnveloppeDto) -> String {
    let mut t = format!(
        "Reçu n° {} · {} · {} déclarés · {}",
        e.numero_recu,
        libelle_moyen(&e.moyen),
        euros(e.montant_declare_centimes),
        libelle_statut_enveloppe(&e.statut)
    );
    if let Some(d) = &e.depose_par {
        t.push_str(&format!(" · de la part de {d}"));
    }
    if let Some(c) = e.montant_compte_centimes {
        t.push_str(&format!(" · compté {}", euros(c)));
    }
    if let Some(m) = &e.motif_ecart {
        t.push_str(&format!(" · {m}"));
    }
    if e.reglement_id.is_some() {
        t.push_str(" · règlement saisi");
    }
    t
}

/// Une enveloppe comptée attend son règlement : lien vers la saisie, qui reprend le moyen et le montant compté.
pub fn adresse_saisie_reglement(e: &EnveloppeDto) -> Option<String> {
    (e.statut == "receptionnee" && e.reglement_id.is_none())
        .then(|| format!("/web/reglements?enveloppe={}", e.id))
}

pub fn phrase_remise(r: &RemiseDto) -> String {
    format!(
        "Bordereau n° {} · {} chèque(s) · {}",
        r.numero,
        r.nombre,
        euros(r.total_centimes)
    )
}

pub fn phrase_reglement(r: &ReglementListeDto) -> String {
    format!(
        "{} · {} · {}{}",
        r.recu_le.format("%d/%m/%Y"),
        r.foyer,
        euros(r.montant_centimes),
        r.reference
            .as_deref()
            .map(|x| format!(" · {x}"))
            .unwrap_or_default()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn enveloppe(statut: &str, reglement: Option<Uuid>) -> EnveloppeDto {
        EnveloppeDto {
            id: Uuid::from_u128(5),
            moyen: "cheque".into(),
            montant_declare_centimes: 31_100,
            numero_recu: 7,
            compte_id: None,
            depose_par: None,
            statut: statut.into(),
            recue_le: chrono::Utc::now(),
            montant_compte_centimes: Some(31_100),
            motif_ecart: None,
            reglement_id: reglement,
        }
    }

    #[test]
    fn enveloppe_comptee_propose_la_saisie_du_reglement_une_seule_fois() {
        let a_saisir = enveloppe("receptionnee", None);
        assert_eq!(
            adresse_saisie_reglement(&a_saisir).as_deref(),
            Some("/web/reglements?enveloppe=00000000-0000-0000-0000-000000000005")
        );
        assert!(!phrase_enveloppe(&a_saisir).contains("règlement saisi"));
        assert_eq!(
            adresse_saisie_reglement(&enveloppe("a_remettre", None)),
            None
        );
        let liee = enveloppe("receptionnee", Some(Uuid::from_u128(9)));
        assert_eq!(adresse_saisie_reglement(&liee), None);
        assert!(phrase_enveloppe(&liee).ends_with("règlement saisi"));
    }

    fn reglement(n: u128) -> ReglementListeDto {
        ReglementListeDto {
            id: Uuid::from_u128(n),
            foyer_id: Uuid::from_u128(99),
            foyer: "Foyer".into(),
            montant_centimes: 1_000,
            moyen: "cheque".into(),
            reference: None,
            recu_le: NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
            non_impute_centimes: 0,
            recu_id: None,
            recu_numero: None,
            remis: false,
            annule: None,
        }
    }

    #[test]
    fn montants_et_coupures() {
        assert_eq!(centimes_depuis_saisie("1 200,5"), Ok(120_050));
        assert!(centimes_depuis_saisie("0").is_err());
        assert!(centimes_depuis_saisie("1,234").is_err());
        assert_eq!(libelle_coupure(50), "0,50\u{a0}€");
        assert_eq!(libelle_coupure(2000), "20\u{a0}€");
        assert_eq!(total_comptage(&[(2000, 3), (50, 4)]), 6_200);
        assert_eq!(lignes_comptage(&[(2000, 3), (50, 0)]).len(), 1);
        assert!(quantite_depuis_saisie("-1").is_err());
        assert_eq!(quantite_depuis_saisie(""), Ok(0));
    }

    #[test]
    fn cloture_exige_motif_et_second_comptage() {
        // Compté = théorique : rien d'autre à dire.
        let b = composer_cloture(6_200, &[(2000, 3), (50, 4)], &[], "").unwrap();
        assert!(b.motif_ecart.is_none() && b.second_comptage.is_none());
        // Écart : motif obligatoire.
        assert!(composer_cloture(6_000, &[(2000, 3), (50, 4)], &[], "").is_err());
        let b = composer_cloture(6_000, &[(2000, 3), (50, 4)], &[], "monnaie rendue").unwrap();
        assert_eq!(b.motif_ecart.as_deref(), Some("monnaie rendue"));
        // Au-delà de 500 € : second comptage identique.
        let gros = [(10000, 6)];
        assert!(composer_cloture(60_000, &gros, &[], "").is_err());
        assert!(composer_cloture(60_000, &gros, &[(10000, 5)], "").is_err());
        let b = composer_cloture(60_000, &gros, &[(10000, 6)], "").unwrap();
        assert!(b.second_comptage.is_some());
    }

    #[test]
    fn mouvements_composes() {
        assert!(composer_mouvement("retrait", "10", "", "", "").is_err());
        assert!(composer_mouvement("apport", "10", "", "", "").is_err());
        assert!(composer_mouvement("apport", "10", "", "", "monnaie du matin").is_ok());
        assert!(composer_mouvement("remise_banque", "10", "", "", "").is_err());
        let b = composer_mouvement("remise_banque", "100", "", "BORD-1", "").unwrap();
        assert_eq!(
            (b.montant_centimes, b.reference.as_deref()),
            (Some(10_000), Some("BORD-1"))
        );
        assert!(composer_mouvement("encaissement", "", "pas-un-id", "", "").is_err());
        let id = Uuid::from_u128(7);
        let r = composer_mouvement("encaissement", "", &format!("recharge:{id}"), "", "").unwrap();
        assert_eq!((r.reglement_id, r.recharge_id), (None, Some(id)));
        let b = composer_mouvement("encaissement", "", &id.to_string(), "", "").unwrap();
        assert_eq!(b.reglement_id, Some(id));
        assert!(composer_mouvement("autre", "1", "", "", "").is_err());
    }

    #[test]
    fn reception_exige_motif_si_ecart() {
        assert!(composer_reception(5_000, "50", "").is_ok());
        assert!(composer_reception(5_000, "48", "").is_err());
        let b = composer_reception(5_000, "48", "un chèque manquant").unwrap();
        assert_eq!(b.montant_compte_centimes, 4_800);
        // Enveloppe vide : zéro compté, avec son motif.
        assert!(composer_reception(5_000, "0", "").is_err());
        let vide = composer_reception(5_000, "0", "enveloppe vide").unwrap();
        assert_eq!(vide.montant_compte_centimes, 0);
    }

    #[test]
    fn enveloppe_porte_le_nom_de_la_famille() {
        assert!(composer_enveloppe("cheque", "250", " ").is_err());
        assert!(composer_enveloppe("", "250", "Famille Martin").is_err());
        let b = composer_enveloppe("cheque", "250", " Famille Martin ").unwrap();
        assert_eq!(b.depose_par.as_deref(), Some("Famille Martin"));
    }

    #[test]
    fn le_mouvement_d_origine_est_celui_qui_est_corrige() {
        let m = |n: u128, nature: &str, vise: Option<u128>| MouvementDto {
            id: Uuid::from_u128(n),
            session_id: Uuid::from_u128(9),
            nature: nature.into(),
            montant_centimes: 100,
            reglement_id: None,
            contre_passe_id: vise.map(Uuid::from_u128),
            reference: None,
            motif: None,
            cree_le: chrono::DateTime::UNIX_EPOCH,
        };
        let l = [m(1, "apport", None), m(2, "contre_passation", Some(1))];
        assert_eq!(mouvements_corriges(&l), vec![Uuid::from_u128(1)]);
        assert!(phrase_mouvement(&l[0], true).ends_with("contre-passé"));
    }

    #[test]
    fn remise_bornee_et_somme_des_cheques_coches() {
        let l: Vec<_> = [1, 2, 4].map(reglement).into();
        assert!(composer_remise(&[]).is_err());
        assert_eq!(
            somme_cochees(&l, &[Uuid::from_u128(1), Uuid::from_u128(4)]),
            2_000
        );
        let trop: Vec<Uuid> = (0..501).map(Uuid::from_u128).collect();
        assert!(composer_remise(&trop).is_err());
    }

    #[test]
    fn phrases() {
        let c = CaisseDto {
            id: Uuid::from_u128(1),
            libelle: "Accueil".into(),
            lieu: Some("Hall".into()),
            nature: "permanente".into(),
            etat: "active".into(),
            session_ouverte_id: Some(Uuid::from_u128(2)),
            solde_theorique_centimes: Some(12_000),
        };
        assert!(phrase_caisse(&c).contains("session ouverte"));
        assert_eq!(
            libelle_nature_mouvement("remise_banque"),
            "Remise en banque"
        );
    }
}
