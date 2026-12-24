//! Logique d'écran pure de « Mes coordonnées » (socle 4, lot A2) : libellés, préparation des saisies.
//! Sans Leptos ni réseau, testée en natif. **Aucune règle métier** : normalisation des numéros, vérification
//! de possession, droits et historique sont au serveur ; les listes fermées sont copiées de `ent-db`.

use ent_types::dossier::{
    CoordonneeBody, CoordonneeDto, CoordonneeRemplacementBody, CoordonneeUsagesBody,
    HistoriqueCoordonneeDto,
};
use ent_web_ui::TonEtat;

pub const VALEUR_MAX: usize = 200;
pub const LIBELLE_MAX: usize = 80;

pub const TYPES: [(&str, &str); 5] = [
    ("email", "Adresse e-mail"),
    ("mobile", "Téléphone mobile"),
    ("fixe", "Téléphone fixe"),
    ("professionnel", "Téléphone professionnel"),
    ("adresse", "Adresse postale"),
];

pub const USAGES: [(&str, &str); 3] = [
    ("notifications", "Recevoir les notifications"),
    ("urgence", "Me joindre en cas d'urgence"),
    ("facturation", "Facturation"),
];

pub fn libelle_type(t: &str) -> &'static str {
    TYPES
        .iter()
        .find(|(c, _)| *c == t)
        .map_or("Autre coordonnée", |(_, l)| l)
}

pub fn libelle_usage(u: &str) -> &'static str {
    match u {
        "connexion" => "Connexion à mon compte",
        autre => USAGES
            .iter()
            .find(|(c, _)| *c == autre)
            .map_or("Usage inconnu", |(_, l)| l),
    }
}

/// Une coordonnée vérifiée a reçu un code (preuve de possession) ; sinon elle est « déclarée ».
pub fn libelle_verification(c: &CoordonneeDto) -> &'static str {
    if c.a_verifier {
        "À vérifier : la valeur n'a pas pu être contrôlée"
    } else if c.verifiee_le.is_some() {
        "Vérifiée"
    } else {
        "Déclarée, non vérifiée"
    }
}

pub fn ton_verification(c: &CoordonneeDto) -> TonEtat {
    if c.a_verifier {
        TonEtat::Avertissement
    } else if c.verifiee_le.is_some() {
        TonEtat::Ok
    } else {
        TonEtat::Neutre
    }
}

/// Les coordonnées en vigueur (sans date de fin), les principales d'abord, par type.
pub fn en_vigueur(l: &[CoordonneeDto]) -> Vec<CoordonneeDto> {
    let mut v: Vec<CoordonneeDto> = l.iter().filter(|c| c.au.is_none()).cloned().collect();
    v.sort_by(|a, b| (&a.type_, !a.principal, a.du).cmp(&(&b.type_, !b.principal, b.du)));
    v
}

fn valeur_valide(valeur: &str) -> Result<String, String> {
    let v = valeur.trim();
    if v.is_empty() {
        return Err("Indiquez la valeur.".to_string());
    }
    if v.chars().count() > VALEUR_MAX {
        return Err(format!(
            "La valeur ne peut pas dépasser {VALEUR_MAX} caractères."
        ));
    }
    Ok(v.to_string())
}

pub fn preparer_ajout(
    type_: &str,
    valeur: &str,
    libelle: &str,
    usages: &[String],
) -> Result<CoordonneeBody, String> {
    if !TYPES.iter().any(|(c, _)| *c == type_) {
        return Err("Choisissez le type de coordonnée.".to_string());
    }
    let valeur = valeur_valide(valeur)?;
    let libelle = libelle.trim();
    if libelle.chars().count() > LIBELLE_MAX {
        return Err(format!(
            "Le libellé ne peut pas dépasser {LIBELLE_MAX} caractères."
        ));
    }
    Ok(CoordonneeBody {
        type_: type_.to_string(),
        valeur,
        libelle: (!libelle.is_empty()).then(|| libelle.to_string()),
        usages: usages.to_vec(),
        principal: false,
        raison: None,
        motif: None,
    })
}

pub fn preparer_remplacement(
    valeur: &str,
    correction: bool,
) -> Result<CoordonneeRemplacementBody, String> {
    Ok(CoordonneeRemplacementBody {
        valeur: valeur_valide(valeur)?,
        nature: Some(
            if correction {
                "correction"
            } else {
                "remplacement"
            }
            .to_string(),
        ),
        raison: None,
        motif: None,
    })
}

pub fn preparer_usages(usages: &[String], principal: bool) -> CoordonneeUsagesBody {
    CoordonneeUsagesBody {
        usages: usages.to_vec(),
        principal,
    }
}

pub fn libelle_nature(n: &str) -> &'static str {
    match n {
        "ajout" | "ajoutee" => "Ajout",
        "remplacement" | "remplacee" => "Remplacement",
        "correction" | "corrigee" => "Correction",
        "retrait" | "retiree" => "Retrait",
        "usages" => "Changement d'usage",
        "verification" | "verifiee" => "Vérification",
        _ => "Modification",
    }
}

pub fn libelle_via(v: &str) -> &'static str {
    match v {
        "personnel" => "par le secrétariat",
        "personne" => "par vous",
        "systeme" => "automatiquement",
        _ => "",
    }
}

/// Ligne d'historique lisible, jamais la valeur : « Remplacement · Adresse e-mail · par vous ».
pub fn ligne_historique(h: &HistoriqueCoordonneeDto) -> String {
    let via = libelle_via(&h.via);
    let base = format!("{} · {}", libelle_nature(&h.nature), libelle_type(&h.type_));
    if via.is_empty() {
        base
    } else {
        format!("{base} · {via}")
    }
}

pub fn resume(n: usize) -> String {
    match n {
        0 => "Aucune coordonnée".to_string(),
        1 => "1 coordonnée".to_string(),
        n => format!("{n} coordonnées"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use uuid::Uuid;

    fn coord(type_: &str, principal: bool, au: bool) -> CoordonneeDto {
        CoordonneeDto {
            id: Uuid::nil(),
            type_: type_.into(),
            valeur: "x".into(),
            libelle: None,
            usages: vec![],
            principal,
            verifiee_le: None,
            verification_voie: None,
            a_verifier: false,
            delivrabilite: "inconnue".into(),
            source: "personne".into(),
            du: Utc::now(),
            au: au.then(Utc::now),
            remplace_id: None,
        }
    }

    #[test]
    fn seules_les_coordonnees_en_vigueur_sont_montrees_principales_d_abord() {
        let l = vec![
            coord("mobile", false, false),
            coord("email", false, true),
            coord("mobile", true, false),
        ];
        let v = en_vigueur(&l);
        assert_eq!(v.len(), 2);
        assert!(v[0].principal);
    }

    #[test]
    fn verification_en_mots() {
        let mut c = coord("email", false, false);
        assert_eq!(libelle_verification(&c), "Déclarée, non vérifiée");
        c.verifiee_le = Some(Utc::now());
        assert_eq!(libelle_verification(&c), "Vérifiée");
        assert_eq!(ton_verification(&c), TonEtat::Ok);
        c.a_verifier = true;
        assert!(libelle_verification(&c).starts_with("À vérifier"));
    }

    #[test]
    fn ajout_controle_type_valeur_et_libelle() {
        assert!(preparer_ajout("fax", "x", "", &[]).is_err());
        assert!(preparer_ajout("email", "  ", "", &[]).is_err());
        assert!(preparer_ajout("email", "a@b.fr", &"l".repeat(LIBELLE_MAX + 1), &[]).is_err());
        let b =
            preparer_ajout("email", " a@b.fr ", " Travail ", &["notifications".into()]).unwrap();
        assert_eq!(b.valeur, "a@b.fr");
        assert_eq!(b.libelle.as_deref(), Some("Travail"));
        assert!(!b.principal && b.raison.is_none());
    }

    #[test]
    fn remplacement_et_usages() {
        let r = preparer_remplacement("0612345678", true).unwrap();
        assert_eq!(r.nature.as_deref(), Some("correction"));
        assert_eq!(
            preparer_remplacement("0612345678", false)
                .unwrap()
                .nature
                .as_deref(),
            Some("remplacement")
        );
        assert!(preparer_remplacement("", false).is_err());
        assert_eq!(
            preparer_usages(&["urgence".into()], false).usages,
            vec!["urgence"]
        );
    }

    #[test]
    fn libelles() {
        assert_eq!(libelle_type("mobile"), "Téléphone mobile");
        assert_eq!(libelle_type("zzz"), "Autre coordonnée");
        assert_eq!(libelle_usage("connexion"), "Connexion à mon compte");
        assert_eq!(libelle_usage("urgence"), "Me joindre en cas d'urgence");
        assert_eq!(resume(2), "2 coordonnées");
        let h = HistoriqueCoordonneeDto {
            id: Uuid::nil(),
            coordonnee_id: Uuid::nil(),
            type_: "email".into(),
            nature: "remplacement".into(),
            raison: "changement_declare".into(),
            motif: None,
            via: "personne".into(),
            par_nom: None,
            quand: Utc::now(),
        };
        assert_eq!(
            ligne_historique(&h),
            "Remplacement · Adresse e-mail · par vous"
        );
    }
}
