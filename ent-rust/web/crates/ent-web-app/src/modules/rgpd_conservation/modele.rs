//! Logique d'écran de la fin de conservation (sans Leptos ni réseau) : libellés, états, étape suivante d'une
//! relecture, regroupements et contrôles de saisie. Le serveur reste juge de tout.

use chrono::{Datelike, Months, NaiveDate};
use ent_web_api::conservation_types::{
    ConservationCategorieDto, ConservationEcheanceDto, FinContratDto, LotDto, PieceJointeReq,
    TriArchivesReq,
};

use crate::noyau::temps::nom_mois;

/// Motifs qu'une personne peut choisir pour « ne pas supprimer ». Les autres sont posés par le serveur.
pub const MOTIFS_GEL: &[(&str, &str)] = &[
    ("contentieux", "Affaire en justice"),
    ("recours", "Recours en cours"),
    ("signalement", "Signalement en cours"),
    ("limitation", "La personne a demandé de ne pas supprimer"),
];

pub const NATURES_REMISE: &[(&str, &str)] = &[
    ("extrait", "Extrait de ScolIA"),
    ("papier", "Document papier"),
    ("autre", "Autre"),
];

pub const CRITERES_TRI: &[(&str, &str)] = &[
    ("aucun", "Aucun dossier"),
    ("tous", "Tous les dossiers"),
    ("un_sur", "Un dossier sur un certain nombre"),
    ("initiale", "Les noms qui commencent par une lettre"),
];

pub fn libelle_motif_gel(motif: &str) -> &'static str {
    match motif {
        "requisition" => "Réquisition d'une autorité",
        "demande_droit" => "Demande de droits en cours",
        "creance" => "Somme encore due",
        m => MOTIFS_GEL
            .iter()
            .find(|(c, _)| *c == m)
            .map_or("Autre raison", |(_, l)| *l),
    }
}

pub fn libelle_nature_remise(n: &str) -> &'static str {
    NATURES_REMISE
        .iter()
        .find(|(c, _)| *c == n)
        .map_or("Autre", |(_, l)| *l)
}

pub fn libelle_sort(sort: &str) -> &'static str {
    match sort {
        "destruction" => "Suppression",
        "anonymisation" => "Anonymisation",
        "versement" | "tri" | "conservation_definitive" => "Archives",
        _ => "Fin de conservation",
    }
}

/// Une partie des dossiers peut être gardée pour les archives.
pub fn choix_archives_possible(sort: &str) -> bool {
    matches!(sort, "versement" | "tri")
}

pub fn libelle_etat_lot(etat: &str) -> &'static str {
    match etat {
        "propose" => "À relire",
        "en_relecture" => "À valider",
        "a_viser" => "En attente du visa des archives",
        "valide" | "vise" => "Prête à exécuter",
        "en_execution" => "Exécution en cours",
        "execute" => "Terminée",
        "annule" => "Annulée",
        _ => "État inconnu",
    }
}

pub fn lot_termine(etat: &str) -> bool {
    matches!(etat, "execute" | "annule")
}

/// Ce qu'il faut faire maintenant : une seule action principale à l'écran.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Etape {
    Relire,
    Valider,
    /// J'ai validé, une autre personne doit le faire.
    AttendreAutre,
    Visa,
    Executer,
    /// Validée, mais le serveur dit pourquoi ce n'est pas possible aujourd'hui.
    Bloque,
    EnCours,
    Termine,
    Annule,
}

pub fn etape(l: &LotDto) -> Etape {
    match l.etat.as_str() {
        "propose" => Etape::Relire,
        "en_relecture" if l.deja_valide_par_moi => Etape::AttendreAutre,
        "en_relecture" => Etape::Valider,
        "a_viser" => Etape::Visa,
        "valide" | "vise" if l.blocage.is_some() => Etape::Bloque,
        "valide" | "vise" => Etape::Executer,
        "en_execution" => Etape::EnCours,
        "execute" => Etape::Termine,
        _ => Etape::Annule,
    }
}

/// On retire un dossier tant qu'aucune validation n'est posée.
pub fn retrait_possible(l: &LotDto) -> bool {
    matches!(l.etat.as_str(), "propose" | "en_relecture") && l.validations_faites == 0
}

pub fn annulation_possible(etat: &str) -> bool {
    !matches!(etat, "en_execution" | "execute" | "annule")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Avancement {
    Fait,
    Maintenant,
    PlusTard,
}

impl Avancement {
    pub fn libelle(self) -> &'static str {
        match self {
            Self::Fait => "Fait",
            Self::Maintenant => "À faire maintenant",
            Self::PlusTard => "Plus tard",
        }
    }
}

/// Les étapes d'une relecture, dans l'ordre.
pub fn etapes(l: &LotDto) -> Vec<(String, Avancement)> {
    let e = etape(l);
    let rang_courant = match e {
        Etape::Relire => 0,
        Etape::Valider | Etape::AttendreAutre => 2,
        Etape::Visa => 3,
        Etape::Executer | Etape::Bloque | Etape::EnCours => 4,
        Etape::Termine => 5,
        Etape::Annule => 0,
    };
    let mut v: Vec<(u8, String)> = vec![(0, "Relire un échantillon".to_string())];
    if choix_archives_possible(&l.sort) {
        v.push((1, "Choisir les dossiers gardés pour les archives".into()));
    }
    v.push((
        2,
        if l.validations_requises > 1 {
            format!(
                "Valider à {} personnes ({} sur {})",
                l.validations_requises, l.validations_faites, l.validations_requises
            )
        } else {
            "Valider".into()
        },
    ));
    if l.visa_exige {
        v.push((3, "Obtenir le visa du service d'archives".into()));
    }
    v.push((4, "Exécuter".into()));
    v.into_iter()
        .map(|(rang, libelle)| {
            // Le choix des archives se fait pendant la validation ; il est fait dès que des dossiers sont mis à part.
            let pendant_validation = rang == 1 && rang_courant == 2 && l.objets_a_verser == 0;
            let a = if e == Etape::Annule {
                Avancement::PlusTard
            } else if rang == rang_courant || pendant_validation {
                Avancement::Maintenant
            } else if rang < rang_courant {
                Avancement::Fait
            } else {
                Avancement::PlusTard
            };
            (libelle, a)
        })
        .collect()
}

fn dossiers(n: i64) -> String {
    if n > 1 {
        format!("{n} dossiers")
    } else {
        format!("{n} dossier")
    }
}

/// Ce que l'exécution fera, en nombres.
pub fn phrase_execution(l: &LotDto) -> String {
    let gardes = l.objets_a_verser.clamp(0, l.objets.max(0));
    let autres = (l.objets - gardes).max(0);
    let pluriel = autres > 1;
    let mut p = match l.sort.as_str() {
        "destruction" | "tri" => format!(
            "{} {} supprimé{} définitivement.",
            dossiers(autres),
            if pluriel { "seront" } else { "sera" },
            if pluriel { "s" } else { "" }
        ),
        "anonymisation" => format!(
            "{} {} anonyme{}, définitivement.",
            dossiers(autres),
            if pluriel { "deviendront" } else { "deviendra" },
            if pluriel { "s" } else { "" }
        ),
        "versement" if autres > 0 => format!(
            "{} {} effacé{}, définitivement.",
            dossiers(autres),
            if pluriel { "seront" } else { "sera" },
            if pluriel { "s" } else { "" }
        ),
        _ => format!("Cette opération porte sur {}.", dossiers(l.objets)),
    };
    if gardes > 0 {
        p.push_str(&format!(
            " {} {} gardé{} pour les archives.",
            dossiers(gardes),
            if gardes > 1 { "sont" } else { "est" },
            if gardes > 1 { "s" } else { "" }
        ));
    }
    p
}

/// Catégories qui demandent un geste : des dossiers à traiter, ou une relecture déjà ouverte.
pub fn a_traiter(categories: &[ConservationCategorieDto]) -> Vec<ConservationCategorieDto> {
    categories
        .iter()
        .filter(|c| c.a_traiter > 0 || c.lot_ouvert.is_some())
        .cloned()
        .collect()
}

/// Échéances dans l'ordre du temps, sans les mois vides.
pub fn echeances_utiles(e: &[ConservationEcheanceDto]) -> Vec<ConservationEcheanceDto> {
    let mut v: Vec<_> = e.iter().filter(|x| x.nombre > 0).cloned().collect();
    v.sort_by_key(|x| x.mois);
    v
}

/// « 3 novembre 2026 » : la date au milieu d'une phrase.
pub fn le_jour(d: NaiveDate) -> String {
    let jour = if d.day() == 1 {
        "1er".to_string()
    } else {
        d.day().to_string()
    };
    format!("{jour} {} {}", nom_mois(d.month()), d.year())
}

/// Date proposée pour revoir un blocage : dans un an, au format d'un champ date.
pub fn revue_proposee(aujourdhui: NaiveDate) -> String {
    aujourdhui
        .checked_add_months(Months::new(12))
        .unwrap_or(aujourdhui)
        .format("%Y-%m-%d")
        .to_string()
}

pub fn date_saisie(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok()
}

/// Texte entre `min` et `max` caractères une fois les blancs retirés.
pub fn texte_recevable(s: &str, min: usize, max: usize) -> Option<String> {
    let t = s.trim();
    (min..=max)
        .contains(&t.chars().count())
        .then(|| t.to_string())
}

/// Motif d'un geste (lever, annuler, clore, retirer).
pub fn motif(s: &str) -> Result<String, String> {
    texte_recevable(s, 3, 500).ok_or_else(|| "Dites pourquoi, en 3 à 500 caractères.".to_string())
}

pub fn corps_tri(critere: &str, pas: &str, initiales: &str) -> Result<TriArchivesReq, String> {
    let mut req = TriArchivesReq {
        critere: critere.to_string(),
        pas: None,
        initiales: None,
    };
    match critere {
        "aucun" | "tous" => {}
        "un_sur" => {
            let n = pas.trim().parse::<i32>().ok().filter(|n| *n >= 2);
            req.pas = Some(n.ok_or_else(|| "Donnez un nombre, à partir de 2.".to_string())?);
        }
        "initiale" => {
            let lettres: String = initiales
                .chars()
                .filter(|c| c.is_alphabetic())
                .flat_map(char::to_uppercase)
                .collect();
            if lettres.is_empty() {
                return Err("Donnez au moins une lettre.".into());
            }
            req.initiales = Some(lettres);
        }
        _ => return Err("Choisissez quels dossiers garder.".into()),
    }
    Ok(req)
}

pub const PIECE_MAX_OCTETS: usize = 10 * 1024 * 1024;

/// Pièce jointe : PDF ou image, 10 Mo au plus. Le serveur contrôle le contenu réel.
pub fn piece_jointe(nom: &str, octets: &[u8]) -> Result<PieceJointeReq, String> {
    let nom = nom.trim();
    let extension = nom.rsplit('.').next().unwrap_or_default().to_lowercase();
    if !matches!(extension.as_str(), "pdf" | "png" | "jpg" | "jpeg" | "webp") {
        return Err("Choisissez un PDF ou une image.".into());
    }
    if octets.is_empty() {
        return Err("Ce fichier est vide.".into());
    }
    if octets.len() > PIECE_MAX_OCTETS {
        return Err("Ce fichier dépasse 10 Mo.".into());
    }
    Ok(PieceJointeReq {
        nom: nom.to_string(),
        contenu_base64: ent_web_api::base64_encoder(octets),
    })
}

pub fn taille_lisible(octets: i64) -> String {
    match octets {
        o if o >= 1024 * 1024 => {
            format!("{:.1} Mo", o as f64 / (1024.0 * 1024.0)).replace('.', ",")
        }
        o if o >= 1024 => format!("{} Ko", o / 1024),
        o => format!("{o} octets"),
    }
}

pub fn libelle_etat_versement(etat: &str) -> &'static str {
    match etat {
        "prepare" => "Préparé, à transmettre",
        "transmis" => "Transmis, accusé attendu",
        "accuse" => "Reçu par les archives",
        "annule" => "Annulé",
        _ => "État inconnu",
    }
}

/// Étapes d'une fin de contrat, dans l'ordre. Seule la première non faite est « à faire maintenant ».
pub fn etapes_fin(f: Option<&FinContratDto>) -> Vec<(&'static str, Avancement)> {
    let faits = [
        ("Annoncer la fin du contrat", f.is_some()),
        (
            "Vérifier l'export des données",
            f.is_some_and(|f| f.export_verifie),
        ),
        (
            "Remettre les archives",
            f.is_some_and(|f| f.archives_remises),
        ),
        (
            "Obtenir l'accord de deux personnes",
            f.is_some_and(|f| f.etat == "suppression_approuvee"),
        ),
    ];
    let premier = faits.iter().position(|(_, fait)| !fait);
    faits
        .iter()
        .enumerate()
        .map(|(i, (libelle, fait))| {
            let a = if *fait {
                Avancement::Fait
            } else if Some(i) == premier {
                Avancement::Maintenant
            } else {
                Avancement::PlusTard
            };
            (*libelle, a)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn jour(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    fn lot(etat: &str, sort: &str) -> LotDto {
        LotDto {
            id: Uuid::nil(),
            categorie: "c".into(),
            libelle: "Dossiers".into(),
            sort: sort.into(),
            effet: String::new(),
            etat: etat.into(),
            visa_exige: true,
            validations_requises: 2,
            validations_faites: 0,
            deja_valide_par_moi: false,
            objets: 12,
            objets_retires: 0,
            objets_a_verser: 0,
            jour_de_reference: jour(2026, 1, 1),
            visa: None,
            resultat: None,
            blocage: None,
        }
    }

    #[test]
    fn l_etape_suit_l_etat() {
        assert_eq!(etape(&lot("propose", "destruction")), Etape::Relire);
        assert_eq!(etape(&lot("en_relecture", "destruction")), Etape::Valider);
        let mut l = lot("en_relecture", "destruction");
        l.deja_valide_par_moi = true;
        assert_eq!(etape(&l), Etape::AttendreAutre);
        assert_eq!(etape(&lot("a_viser", "destruction")), Etape::Visa);
        assert_eq!(etape(&lot("vise", "destruction")), Etape::Executer);
        let mut l = lot("valide", "destruction");
        l.blocage = Some("gel".into());
        assert_eq!(etape(&l), Etape::Bloque);
        assert_eq!(etape(&lot("execute", "destruction")), Etape::Termine);
        assert_eq!(etape(&lot("annule", "destruction")), Etape::Annule);
    }

    #[test]
    fn les_etapes_dependent_du_visa_et_du_tri() {
        let e = etapes(&lot("en_relecture", "tri"));
        assert_eq!(e.len(), 5);
        assert_eq!(e[0].1, Avancement::Fait);
        assert_eq!(e[1].1, Avancement::Maintenant);
        assert_eq!(e[2].1, Avancement::Maintenant);
        assert_eq!(e[3].1, Avancement::PlusTard);
        let mut l = lot("en_relecture", "tri");
        l.objets_a_verser = 2;
        assert_eq!(etapes(&l)[1].1, Avancement::Fait, "choix enregistré");
        let mut l = lot("valide", "destruction");
        l.visa_exige = false;
        let e = etapes(&l);
        assert_eq!(e.len(), 3);
        assert_eq!(e[2], ("Exécuter".to_string(), Avancement::Maintenant));
        assert!(etapes(&lot("annule", "tri"))
            .iter()
            .all(|x| x.1 == Avancement::PlusTard));
    }

    #[test]
    fn le_retrait_et_l_annulation_ont_des_limites() {
        let mut l = lot("en_relecture", "destruction");
        assert!(retrait_possible(&l));
        l.validations_faites = 1;
        assert!(!retrait_possible(&l));
        assert!(annulation_possible("vise"));
        assert!(!annulation_possible("execute"));
    }

    #[test]
    fn l_execution_dit_les_nombres() {
        let mut l = lot("vise", "destruction");
        assert_eq!(
            phrase_execution(&l),
            "12 dossiers seront supprimés définitivement."
        );
        l.sort = "tri".into();
        l.objets_a_verser = 11;
        assert_eq!(
            phrase_execution(&l),
            "1 dossier sera supprimé définitivement. 11 dossiers sont gardés pour les archives."
        );
        l.sort = "anonymisation".into();
        l.objets_a_verser = 0;
        assert_eq!(
            phrase_execution(&l),
            "12 dossiers deviendront anonymes, définitivement."
        );
        l.sort = "versement".into();
        l.objets_a_verser = 3;
        assert_eq!(
            phrase_execution(&l),
            "9 dossiers seront effacés, définitivement. 3 dossiers sont gardés pour les archives."
        );
    }

    #[test]
    fn les_saisies_sont_controlees() {
        assert!(motif("  ab ").is_err());
        assert_eq!(motif(" abc ").unwrap(), "abc");
        assert!(corps_tri("un_sur", "1", "").is_err());
        assert_eq!(corps_tri("un_sur", "10", "").unwrap().pas, Some(10));
        assert_eq!(
            corps_tri("initiale", "", "a, b").unwrap().initiales,
            Some("AB".into())
        );
        assert!(corps_tri("", "", "").is_err());
        assert!(piece_jointe("a.exe", b"x").is_err());
        assert!(piece_jointe("a.pdf", b"").is_err());
        assert_eq!(
            piece_jointe("a.PDF", b"Man").unwrap().contenu_base64,
            "TWFu"
        );
        assert_eq!(date_saisie("2026-02-28"), Some(jour(2026, 2, 28)));
        assert_eq!(date_saisie(""), None);
    }

    #[test]
    fn les_dates_et_les_libelles_sont_en_francais() {
        assert_eq!(le_jour(jour(2027, 3, 1)), "1er mars 2027");
        assert_eq!(revue_proposee(jour(2028, 2, 29)), "2029-02-28");
        assert_eq!(libelle_motif_gel("creance"), "Somme encore due");
        assert_eq!(libelle_motif_gel("recours"), "Recours en cours");
        assert_eq!(taille_lisible(2048), "2 Ko");
        assert_eq!(taille_lisible(1024 * 1024 * 3 / 2), "1,5 Mo");
    }

    #[test]
    fn on_ne_montre_que_ce_qui_demande_un_geste() {
        let c = |a, lot| ConservationCategorieDto {
            a_traiter: a,
            lot_ouvert: lot,
            ..Default::default()
        };
        assert_eq!(
            a_traiter(&[c(0, None), c(2, None), c(0, Some(Uuid::nil()))]).len(),
            2
        );
        let e = |m, n| ConservationEcheanceDto {
            mois: jour(2027, m, 1),
            libelle: String::new(),
            nombre: n,
        };
        let v = echeances_utiles(&[e(5, 1), e(2, 0), e(3, 4)]);
        assert_eq!(v.iter().map(|x| x.nombre).collect::<Vec<_>>(), [4, 1]);
    }

    #[test]
    fn la_fin_de_contrat_avance_pas_a_pas() {
        assert_eq!(etapes_fin(None)[0].1, Avancement::Maintenant);
        let f = FinContratDto {
            contrat_termine_le: jour(2027, 1, 1),
            suppression_prevue_le: jour(2027, 3, 1),
            etat: "export_verifie".into(),
            export_verifie: true,
            archives_remises: false,
            approbations: 0,
            approuve_par_moi: false,
        };
        let e = etapes_fin(Some(&f));
        assert_eq!(
            e.iter().map(|x| x.1).collect::<Vec<_>>(),
            [
                Avancement::Fait,
                Avancement::Fait,
                Avancement::Maintenant,
                Avancement::PlusTard
            ]
        );
    }
}
