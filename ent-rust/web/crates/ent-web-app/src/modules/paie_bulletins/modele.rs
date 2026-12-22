//! Fonctions pures des pages de bulletins : libellés, explications en langage simple (RHP-276), phrases, motif.

use ent_types::paie_rh16::{MaLigneBulletinDto, MonBulletinDto};

const MOIS: [&str; 12] = [
    "janvier",
    "février",
    "mars",
    "avril",
    "mai",
    "juin",
    "juillet",
    "août",
    "septembre",
    "octobre",
    "novembre",
    "décembre",
];

/// « décembre 2026 » ; un mois hors 1..=12 donne « mois inconnu AAAA ».
pub fn phrase_mois(annee: i32, mois: i32) -> String {
    match usize::try_from(mois - 1).ok().and_then(|i| MOIS.get(i)) {
        Some(m) => format!("{m} {annee}"),
        None => format!("mois inconnu {annee}"),
    }
}

/// Montant en euros avec séparateur de milliers insécable fin : « 1 520,50 € ».
pub fn euros(centimes: i64) -> String {
    let signe = if centimes < 0 { "-" } else { "" };
    let a = centimes.unsigned_abs();
    let entier = (a / 100).to_string();
    let mut groupes = Vec::new();
    let octets = entier.as_bytes();
    let mut fin = octets.len();
    while fin > 0 {
        let debut = fin.saturating_sub(3);
        groupes.push(&entier[debut..fin]);
        fin = debut;
    }
    groupes.reverse();
    format!("{signe}{},{:02} €", groupes.join("\u{202f}"), a % 100)
}

/// Taux en millionièmes → « 6,90 % » (deux décimales, arrondi à l'inférieur au dix-millième).
pub fn phrase_taux(pm: i64) -> String {
    let signe = if pm < 0 { "-" } else { "" };
    let a = pm.unsigned_abs();
    format!("{signe}{},{:02} %", a / 10_000, (a % 10_000) / 100)
}

/// Libellé d'une rubrique du catalogue de paie ; un code inconnu reste lisible (sans soulignés).
pub fn libelle_rubrique(code: &str) -> String {
    let connu = match code {
        "salaire_base" => "Salaire de base",
        "absence_non_remuneree" => "Absence non rémunérée",
        "absence_arret" => "Absence pour arrêt",
        "absence_conge" => "Absence pour congé",
        "maintien_salaire" => "Maintien de salaire",
        "prime_anciennete" => "Prime d'ancienneté",
        "heures_supplementaires" => "Heures supplémentaires",
        "heures_complementaires" => "Heures complémentaires",
        "avantages_nature" => "Avantages en nature",
        "maladie_maternite_invalidite_deces" => "Santé : maladie, maternité, invalidité, décès",
        "vieillesse_plafonnee" => "Retraite de base (plafonnée)",
        "vieillesse_deplafonnee" => "Retraite de base (déplafonnée)",
        "allocations_familiales" => "Allocations familiales",
        "accident_travail_maladie_pro" => "Accidents du travail et maladies professionnelles",
        "fnal" => "Aide au logement (FNAL)",
        "contribution_solidarite_autonomie" => "Solidarité autonomie",
        "versement_mobilite" => "Versement mobilité",
        "assurance_chomage" => "Assurance chômage",
        "ags" => "Garantie des salaires (AGS)",
        "retraite_complementaire_t1" => "Retraite complémentaire (tranche 1)",
        "retraite_complementaire_t2" => "Retraite complémentaire (tranche 2)",
        "ceg_t1" => "Équilibre général (tranche 1)",
        "ceg_t2" => "Équilibre général (tranche 2)",
        "cet" => "Équilibre technique",
        "apec" => "Cadres : APEC",
        "prevoyance" => "Prévoyance",
        "mutuelle" => "Complémentaire santé",
        "formation_professionnelle" => "Formation professionnelle",
        "contribution_dialogue_social" => "Dialogue social",
        "cpf_cdd" => "Compte formation (CDD)",
        "reduction_cotisations_hs" => "Réduction de cotisations sur heures supplémentaires",
        "reduction_generale" => "Réduction générale",
        "csg_deductible" => "CSG déductible",
        "csg_non_deductible" => "CSG non déductible",
        "crds" => "CRDS",
        "primes_non_soumises" => "Primes non soumises à cotisations",
        "remboursement_frais" => "Remboursement de frais",
        "prelevement_source" => "Impôt sur le revenu (prélèvement à la source)",
        "reprise_avantages_nature" => "Reprise des avantages en nature",
        "acompte" => "Acompte",
        "saisie_sur_salaire" => "Saisie sur salaire",
        _ => "",
    };
    if !connu.is_empty() {
        return connu.to_string();
    }
    if let Some(reste) = code.strip_prefix("prime_") {
        return format!("Prime : {}", reste.replace('_', " "));
    }
    let mut s = code.replace('_', " ");
    if let Some(p) = s.get(..1).map(str::to_uppercase) {
        s.replace_range(..1, &p);
    }
    s
}

/// Le type de ligne, en mots simples.
pub fn libelle_nature(nature: &str) -> &'static str {
    match nature {
        "gain" => "Ce que vous gagnez",
        "cotisation" => "Cotisation retenue sur votre salaire",
        "reduction" => "Réduction de charges",
        "non_soumis" => "Somme non soumise à cotisations",
        "retenue" => "Retenue sur votre net",
        _ => "Autre ligne",
    }
}

/// Explication d'une ligne en langage simple (RHP-276), lue par le salarié et, sans la ligne d'impôt, par la direction.
pub fn explication_ligne(l: &MaLigneBulletinDto) -> String {
    let taux = l
        .taux_sal_pm
        .map(|t| format!(" au taux de {}", phrase_taux(t)))
        .unwrap_or_default();
    match l.nature.as_str() {
        "gain" if l.montant_sal_centimes < 0 => format!(
            "{} diminue la rémunération brute de {}.",
            libelle_rubrique(&l.rubrique),
            euros(l.montant_sal_centimes.abs())
        ),
        "gain" => format!(
            "{} s'ajoute à la rémunération brute : {}.",
            libelle_rubrique(&l.rubrique),
            euros(l.montant_sal_centimes)
        ),
        "cotisation" => format!(
            "{} est calculée sur {}{taux} ; elle finance la protection sociale : {} retirés du brut.",
            libelle_rubrique(&l.rubrique),
            euros(l.base_centimes),
            euros(l.montant_sal_centimes.abs())
        ),
        "reduction" => format!(
            "{} diminue les cotisations de {}.",
            libelle_rubrique(&l.rubrique),
            euros(l.montant_sal_centimes.abs())
        ),
        "non_soumis" => format!(
            "{} : {}, versés sans cotisations.",
            libelle_rubrique(&l.rubrique),
            euros(l.montant_sal_centimes)
        ),
        "retenue" => format!(
            "{} : {} retirés de la somme versée.",
            libelle_rubrique(&l.rubrique),
            euros(l.montant_sal_centimes.abs())
        ),
        _ => format!(
            "{} : {}.",
            libelle_rubrique(&l.rubrique),
            euros(l.montant_sal_centimes)
        ),
    }
}

/// Le chemin du brut au net, en phrases courtes et dans l'ordre du bulletin.
pub fn parcours_du_net(b: &MonBulletinDto) -> Vec<String> {
    let mut p = vec![
        format!("Rémunération brute : {}.", euros(b.resume.brut_centimes)),
        format!(
            "Cotisations salariales retenues : {}.",
            euros(b.total_cotisations_sal_centimes)
        ),
        format!("Net avant impôt : {}.", euros(b.net_avant_pas_centimes)),
        format!(
            "Impôt à la source ({}) : {}.",
            phrase_taux(b.pas_taux_pm),
            euros(b.pas_centimes)
        ),
    ];
    let ecart = b.resume.net_a_payer_centimes - (b.net_avant_pas_centimes - b.pas_centimes);
    if ecart != 0 {
        p.push(format!(
            "Autres sommes et retenues (acomptes, saisies, remboursements) : {}.",
            euros(ecart)
        ));
    }
    p.push(format!(
        "Net à payer : {}.",
        euros(b.resume.net_a_payer_centimes)
    ));
    p
}

/// Motif de consultation : 10 à 500 caractères après nettoyage des espaces. Renvoie le motif propre, ou le message d'erreur.
pub fn motif_valide(saisie: &str) -> Result<String, &'static str> {
    let m = saisie.trim();
    let n = m.chars().count();
    if n < 10 {
        Err("Le motif est obligatoire : au moins 10 caractères.")
    } else if n > 500 {
        Err("Le motif est trop long : 500 caractères au plus.")
    } else {
        Ok(m.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ent_types::paie_rh16::MonBulletinResumeDto;
    use uuid::Uuid;

    fn ligne(
        rubrique: &str,
        nature: &str,
        base: i64,
        taux: Option<i64>,
        montant: i64,
    ) -> MaLigneBulletinDto {
        MaLigneBulletinDto {
            rubrique: rubrique.into(),
            nature: nature.into(),
            base_centimes: base,
            taux_sal_pm: taux,
            montant_sal_centimes: montant,
        }
    }

    #[test]
    fn mois_et_montants() {
        assert_eq!(phrase_mois(2026, 12), "décembre 2026");
        assert_eq!(phrase_mois(2026, 13), "mois inconnu 2026");
        assert_eq!(phrase_mois(2026, 0), "mois inconnu 2026");
        assert_eq!(euros(152_050), "1\u{202f}520,50 €");
        assert_eq!(euros(-13_800), "-138,00 €");
        assert_eq!(euros(0), "0,00 €");
        assert_eq!(euros(123_456_789), "1\u{202f}234\u{202f}567,89 €");
        assert_eq!(phrase_taux(69_000), "6,90 %");
        assert_eq!(phrase_taux(0), "0,00 %");
    }

    #[test]
    fn libelles_connus_et_inconnus() {
        assert_eq!(libelle_rubrique("salaire_base"), "Salaire de base");
        assert_eq!(libelle_rubrique("prime_assiduite"), "Prime : assiduite");
        assert_eq!(libelle_rubrique("rubrique_nouvelle"), "Rubrique nouvelle");
        assert_eq!(
            libelle_nature("cotisation"),
            "Cotisation retenue sur votre salaire"
        );
        assert_eq!(libelle_nature("?"), "Autre ligne");
    }

    #[test]
    fn explications_par_nature() {
        let g = explication_ligne(&ligne("salaire_base", "gain", 200_000, None, 200_000));
        assert!(
            g.contains("Salaire de base") && g.contains("2\u{202f}000,00 €"),
            "{g}"
        );
        let c = explication_ligne(&ligne(
            "vieillesse_plafonnee",
            "cotisation",
            200_000,
            Some(69_000),
            -13_800,
        ));
        assert!(
            c.contains("6,90 %") && c.contains("138,00 €") && !c.contains('-'),
            "{c}"
        );
        let r = explication_ligne(&ligne("reduction_generale", "reduction", 0, None, 5_000));
        assert!(r.contains("diminue") && r.contains("50,00 €"), "{r}");
        let a = explication_ligne(&ligne("absence_non_remuneree", "gain", 0, None, -13_800));
        assert!(a.contains("diminue") && !a.contains('-'), "{a}");
        let x = explication_ligne(&ligne("acompte", "retenue", 0, None, -10_000));
        assert!(x.contains("retirés") && x.contains("100,00 €"), "{x}");
    }

    #[test]
    fn parcours_dans_l_ordre() {
        let b = MonBulletinDto {
            resume: MonBulletinResumeDto {
                id: Uuid::nil(),
                numero: "202612-M1".into(),
                annee: 2026,
                mois: 12,
                brut_centimes: 200_000,
                net_a_payer_centimes: 152_000,
            },
            total_cotisations_sal_centimes: 40_000,
            net_social_centimes: 160_000,
            net_imposable_centimes: 165_000,
            pas_centimes: 8_000,
            pas_taux_pm: 50_000,
            net_avant_pas_centimes: 160_000,
            lignes: vec![],
        };
        let p = parcours_du_net(&b);
        assert_eq!(p.len(), 5);
        assert!(p[0].starts_with("Rémunération brute"));
        assert!(p[3].contains("5,00 %"));
        assert!(p[4].contains("1\u{202f}520,00 €"));
        let mut avec_acompte = b.clone();
        avec_acompte.resume.net_a_payer_centimes = 142_000;
        let p = parcours_du_net(&avec_acompte);
        assert_eq!(p.len(), 6);
        assert!(p[4].contains("-100,00 €"), "{}", p[4]);
    }

    #[test]
    fn motif_borne() {
        assert!(motif_valide("").is_err());
        assert!(motif_valide("   court   ").is_err());
        assert_eq!(
            motif_valide("  Vérification demandée  ").unwrap(),
            "Vérification demandée"
        );
        assert!(motif_valide(&"x".repeat(501)).is_err());
        assert!(motif_valide(&"x".repeat(500)).is_ok());
    }
}
