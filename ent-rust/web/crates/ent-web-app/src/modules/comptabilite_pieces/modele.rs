//! Logique pure de l'écran des pièces entrantes : libellés, formats d'affichage, préremplissage depuis la lecture, découpe d'une zone
//! surlignée, composition de la validation. Aucun Leptos, aucun réseau : testée en natif.

use chrono::NaiveDate;
use ent_types::comptabilite_achats::DeposerFactureBody;
use ent_types::comptabilite_pieces::*;

pub fn libelle_etat_piece(etat: &str) -> &'static str {
    match etat {
        "quarantaine" => "En quarantaine",
        "a_lire" => "À lire",
        "a_valider" => "À valider",
        "validee" => "Validée",
        "classee" => "Classée",
        "rejetee" => "Rejetée",
        _ => "État inconnu",
    }
}

pub fn libelle_type_piece(t: &str) -> &'static str {
    match t {
        "facture" => "Facture",
        "releve" => "Relevé",
        "autre" => "Autre pièce",
        _ => "Pièce",
    }
}

pub fn libelle_canal(c: &str) -> &'static str {
    match c {
        "mobile" => "Photo (mobile)",
        "courriel" => "Reçu par courriel",
        _ => "Dépôt web",
    }
}

pub fn libelle_champ(c: &str) -> &'static str {
    match c {
        "reference" => "Référence de la facture",
        "date_facture" => "Date de la facture",
        "date_echeance" => "Échéance",
        "total_ht" => "Total HT",
        "total_tva" => "Total TVA",
        "total_ttc" => "Total TTC",
        "taux_tva" => "Taux de TVA",
        "siren" => "SIREN",
        "tva_intracom" => "TVA intracommunautaire",
        "iban" => "IBAN imprimé",
        "numero_commande" => "Numéro de commande",
        _ => "Champ",
    }
}

pub fn libelle_source(s: &str) -> &'static str {
    match s {
        "texte_natif" => "texte du document",
        "modele_fournisseur" => "habitude de ce fournisseur",
        "structure" => "données structurées",
        "ocr_regle" => "lecture optique",
        "ia" => "assistant",
        _ => "source inconnue",
    }
}

pub fn libelle_etat_courriel(e: &str) -> &'static str {
    match e {
        "quarantaine" => "En quarantaine",
        "a_traiter" => "Traitement à reprendre",
        "traite" => "Traité",
        "rejete" => "Rejeté",
        _ => "État inconnu",
    }
}

/// Ce que sont devenues les pièces jointes d'un message, en une phrase par pièce.
pub fn phrase_piece_courriel(p: &ent_types::comptabilite_pieces::CourrielPieceDto) -> String {
    match (&p.piece_numero, &p.refus) {
        (Some(n), _) => format!("{} : pièce {n}", p.nom),
        (None, Some(r)) => format!("{} : non enregistrée ({r})", p.nom),
        (None, None) => p.nom.clone(),
    }
}

/// « élevée », « moyenne » ou « faible » : la confiance de la machine (0 à 1000), dite en mots.
pub fn niveau_confiance(c: i32) -> &'static str {
    match c {
        800.. => "élevée",
        600..=799 => "moyenne",
        _ => "faible",
    }
}

/// Montant en centimes écrit « 1 234,50 » (saisie et affichage).
pub fn montant_saisie(centimes: i64) -> String {
    let signe = if centimes < 0 { "-" } else { "" };
    let a = centimes.unsigned_abs();
    format!("{signe}{},{:02}", a / 100, a % 100)
}

/// Valeur de la machine telle qu'on la lit à l'écran (dates à la française, montants en euros, taux en pourcentage).
pub fn valeur_affichee(champ: &str, valeur: &str) -> String {
    match champ {
        "date_facture" | "date_echeance" => match NaiveDate::parse_from_str(valeur, "%Y-%m-%d") {
            Ok(d) => d.format("%d/%m/%Y").to_string(),
            Err(_) => valeur.to_string(),
        },
        "total_ht" | "total_tva" | "total_ttc" => valeur
            .parse::<i64>()
            .map(|c| format!("{} €", montant_saisie(c)))
            .unwrap_or_else(|_| valeur.to_string()),
        "taux_tva" => valeur
            .parse::<i32>()
            .map(|t| format!("{} %", pourcentage_saisie(t)))
            .unwrap_or_else(|_| valeur.to_string()),
        _ => valeur.to_string(),
    }
}

/// Taux en points de base écrit « 20 » ou « 5,5 ».
pub fn pourcentage_saisie(bp: i32) -> String {
    if bp % 100 == 0 {
        (bp / 100).to_string()
    } else if bp % 10 == 0 {
        format!("{},{}", bp / 100, (bp % 100) / 10)
    } else {
        format!("{},{:02}", bp / 100, bp % 100)
    }
}

/// Ce que la lecture propose pour préremplir le formulaire de validation (rien n'est validé tant que la personne ne l'a pas fait).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Prefill {
    pub reference: String,
    pub date_facture: String,
    pub echeance: String,
    pub prix_ht: String,
    pub tva: String,
}

pub fn prefill(champs: &[ChampLuDto]) -> Prefill {
    let v = |n: &str| {
        champs
            .iter()
            .find(|c| c.champ == n)
            .map(|c| c.valeur.clone())
    };
    let ht = v("total_ht").and_then(|x| x.parse::<i64>().ok());
    let tva_centimes = v("total_tva").and_then(|x| x.parse::<i64>().ok());
    let taux = v("taux_tva")
        .and_then(|x| x.parse::<i32>().ok())
        .or_else(|| match (ht, tva_centimes) {
            (Some(h), Some(t)) if h > 0 => {
                // Taux déduit des deux totaux, arrondi au point de base puis recalé sur un taux en vigueur s'il en est proche.
                let bp = ((t * 10_000) as f64 / h as f64).round() as i32;
                [0, 100, 210, 550, 1000, 2000]
                    .into_iter()
                    .find(|r| (r - bp).abs() <= 15)
            }
            _ => None,
        });
    Prefill {
        reference: v("reference").unwrap_or_default(),
        date_facture: v("date_facture").unwrap_or_default(),
        echeance: v("date_echeance").unwrap_or_default(),
        prix_ht: ht.map(montant_saisie).unwrap_or_default(),
        tva: taux.map(pourcentage_saisie).unwrap_or_default(),
    }
}

/// Texte d'une page découpé autour de la zone surlignée (positions en caractères) : (avant, zone, après).
pub fn decouper_zone(texte: &str, debut: i32, fin: i32) -> (String, String, String) {
    let n = texte.chars().count();
    let d = usize::try_from(debut).unwrap_or(0).min(n);
    let f = usize::try_from(fin).unwrap_or(0).clamp(d, n);
    let c: Vec<char> = texte.chars().collect();
    (
        c[..d].iter().collect(),
        c[d..f].iter().collect(),
        c[f..].iter().collect(),
    )
}

/// Champs que la personne peut confirmer en plus de la facture saisie (le serveur les enregistre comme valeurs validées).
pub const CHAMPS_CONFIRMABLES: [&str; 4] = ["siren", "tva_intracom", "numero_commande", "taux_tva"];

pub fn confirmables(champs: &[ChampLuDto]) -> Vec<ChampLuDto> {
    CHAMPS_CONFIRMABLES
        .iter()
        .filter_map(|n| champs.iter().find(|c| c.champ == *n).cloned())
        .collect()
}

/// Validation : la facture saisie et les seuls champs cochés. Rien n'est envoyé qui n'ait été coché.
pub fn composer_validation(
    facture: DeposerFactureBody,
    proposes: &[ChampLuDto],
    coches: &[bool],
) -> ValiderPieceBody {
    let champs = proposes
        .iter()
        .zip(coches.iter())
        .filter(|(_, c)| **c)
        .map(|(p, _)| ChampValideBody {
            champ: p.champ.clone(),
            valeur: p.valeur.clone(),
        })
        .collect();
    ValiderPieceBody { facture, champs }
}

pub fn phrase_piece(p: &PieceEntranteDto) -> String {
    let mut s = format!(
        "{} · {} · {} · {}",
        p.numero,
        libelle_type_piece(&p.type_piece),
        p.nom_affiche,
        libelle_etat_piece(&p.etat)
    );
    if let Some(f) = &p.fournisseur_nom {
        s.push_str(&format!(" · {f}"));
    }
    if p.alertes > 0 {
        s.push_str(&format!(
            " · {} alerte{}",
            p.alertes,
            if p.alertes > 1 { "s" } else { "" }
        ));
    }
    s
}

/// Phrase de l'exactitude d'un champ chez un fournisseur.
pub fn phrase_exactitude(e: &ExactitudeFournisseurDto) -> String {
    let pct = if e.validations > 0 {
        e.identiques * 100 / e.validations
    } else {
        0
    };
    let ancres = match e.ancres {
        0 => "aucune habitude mémorisée".to_string(),
        1 => "1 habitude mémorisée".to_string(),
        n => format!("{n} habitudes mémorisées"),
    };
    format!(
        "{} · {} : {} validation{}, {} lue{} juste{} ({pct} %), {ancres}",
        e.fournisseur_nom,
        libelle_champ(&e.champ),
        e.validations,
        if e.validations > 1 { "s" } else { "" },
        e.identiques,
        if e.identiques > 1 { "s" } else { "" },
        if e.identiques > 1 { "s" } else { "" }
    )
}

/// Pourquoi une pièce ne se valide pas ici (vide : elle se valide).
pub fn motif_non_validable(p: &PieceEntranteDto) -> Option<&'static str> {
    match (p.etat.as_str(), p.type_piece.as_str()) {
        ("quarantaine", _) => {
            Some("Cette pièce a été refusée par l'antivirus : elle n'est ni lue ni conservée.")
        }
        ("validee", _) => Some("Cette pièce est déjà validée : la facture a été créée."),
        ("classee", _) => Some("Cette pièce est classée sans écriture."),
        ("rejetee", _) => Some("Cette pièce a été rejetée."),
        (_, t) if t != "facture" => Some("Seule une facture se valide."),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn champ(n: &str, v: &str) -> ChampLuDto {
        ChampLuDto {
            champ: n.into(),
            valeur: v.into(),
            source: "texte_natif".into(),
            confiance: 800,
            page: Some(1),
            debut: Some(0),
            fin: Some(1),
            moteur: "regles-1".into(),
        }
    }

    #[test]
    fn formats_a_la_francaise() {
        assert_eq!(valeur_affichee("total_ttc", "12000"), "120,00 €");
        assert_eq!(valeur_affichee("total_ht", "5"), "0,05 €");
        assert_eq!(valeur_affichee("date_facture", "2026-11-15"), "15/11/2026");
        assert_eq!(valeur_affichee("taux_tva", "550"), "5,5 %");
        assert_eq!(valeur_affichee("taux_tva", "2000"), "20 %");
        assert_eq!(valeur_affichee("reference", "FA-1"), "FA-1");
        assert_eq!(
            valeur_affichee("date_facture", "n'importe quoi"),
            "n'importe quoi"
        );
        assert_eq!(niveau_confiance(950), "élevée");
        assert_eq!(niveau_confiance(700), "moyenne");
        assert_eq!(niveau_confiance(450), "faible");
    }

    #[test]
    fn prefill_depuis_la_lecture() {
        let p = prefill(&[
            champ("reference", "FA-1"),
            champ("date_facture", "2026-11-15"),
            champ("total_ht", "10000"),
            champ("total_tva", "2000"),
        ]);
        assert_eq!(
            (
                p.reference.as_str(),
                p.date_facture.as_str(),
                p.prix_ht.as_str(),
                p.tva.as_str(),
                p.echeance.as_str()
            ),
            ("FA-1", "2026-11-15", "100,00", "20", "")
        );
        assert_eq!(
            prefill(&[champ("total_ht", "1000"), champ("taux_tva", "550")]).tva,
            "5,5"
        );
        assert_eq!(prefill(&[]), Prefill::default());
        // Des totaux sans taux plausible ne donnent pas de taux inventé.
        assert_eq!(
            prefill(&[champ("total_ht", "1000"), champ("total_tva", "777")]).tva,
            ""
        );
    }

    #[test]
    fn zone_surlignee_en_caracteres() {
        let (a, z, b) = decouper_zone("Total : 120,00 € net", 8, 14);
        assert_eq!(
            (a.as_str(), z.as_str(), b.as_str()),
            ("Total : ", "120,00", " € net")
        );
        // Positions hors du texte : jamais de panique.
        let (a, z, b) = decouper_zone("é€", 5, 2);
        assert_eq!((a.as_str(), z.as_str(), b.as_str()), ("é€", "", ""));
        assert_eq!(
            decouper_zone("abc", -3, 99),
            (String::new(), "abc".into(), String::new())
        );
    }

    #[test]
    fn seuls_les_champs_coches_sont_envoyes() {
        let proposes = confirmables(&[
            champ("siren", "552081317"),
            champ("reference", "X"),
            champ("taux_tva", "2000"),
            champ("numero_commande", "CMD-2026-00012"),
        ]);
        assert_eq!(
            proposes
                .iter()
                .map(|c| c.champ.as_str())
                .collect::<Vec<_>>(),
            ["siren", "numero_commande", "taux_tva"]
        );
        let facture = DeposerFactureBody {
            fournisseur_id: uuid::Uuid::nil(),
            nature: None,
            facture_origine_id: None,
            commande_id: None,
            contrat_id: None,
            reference_fournisseur: "X".into(),
            date_facture: NaiveDate::from_ymd_opt(2026, 11, 15).unwrap(),
            date_echeance: None,
            iban_imprime: None,
            piece_reference: None,
            lignes: vec![],
        };
        let b = composer_validation(facture.clone(), &proposes, &[false, true, false]);
        assert_eq!(b.champs.len(), 1);
        assert_eq!(
            (b.champs[0].champ.as_str(), b.champs[0].valeur.as_str()),
            ("numero_commande", "CMD-2026-00012")
        );
        assert!(
            composer_validation(facture, &proposes, &[false, false, false])
                .champs
                .is_empty()
        );
    }

    #[test]
    fn pieces_non_validables_et_phrases() {
        let mut p = PieceEntranteDto {
            id: uuid::Uuid::nil(),
            numero: "PE-2026-00001".into(),
            canal: "web".into(),
            type_piece: "facture".into(),
            etat: "a_valider".into(),
            nom_affiche: "f.pdf".into(),
            mime: "application/pdf".into(),
            taille_octets: 10,
            nb_pages: 1,
            sha256: "0".repeat(64),
            neutralises: None,
            quarantaine_motif: None,
            texte_natif: true,
            texte_ocr: false,
            fournisseur_id: None,
            fournisseur_numero: None,
            fournisseur_nom: Some("Papeterie".into()),
            facture_id: None,
            facture_numero: None,
            motif_rejet: None,
            alertes: 2,
            depose_le: chrono::Utc::now(),
        };
        assert!(motif_non_validable(&p).is_none());
        assert_eq!(
            phrase_piece(&p),
            "PE-2026-00001 · Facture · f.pdf · À valider · Papeterie · 2 alertes"
        );
        p.etat = "quarantaine".into();
        assert!(motif_non_validable(&p).unwrap().contains("antivirus"));
        p.etat = "a_valider".into();
        p.type_piece = "releve".into();
        assert!(motif_non_validable(&p).is_some());
    }

    #[test]
    fn phrase_d_exactitude() {
        let e = ExactitudeFournisseurDto {
            fournisseur_id: uuid::Uuid::nil(),
            fournisseur_numero: "F000001".into(),
            fournisseur_nom: "Papeterie".into(),
            champ: "total_ttc".into(),
            validations: 3,
            identiques: 2,
            ancres: 1,
        };
        assert_eq!(
            phrase_exactitude(&e),
            "Papeterie · Total TTC : 3 validations, 2 lues justes (66 %), 1 habitude mémorisée"
        );
    }
}
