//! Logique d'écran pure de la cohabitation de l'an 1 (socle 21, V14), sans Leptos ni réseau, testée en natif.
//!
//! Aucune règle métier ici : le rapprochement automatique, la relecture des destinataires, « jamais distribué sans
//! rapprochement » (CE-89) et les droits viennent du serveur. L'écran met en forme, prépare les corps et refuse
//! seulement ce que le serveur refuserait (bornes, liste fermée, lien en https).

use ent_types::evaluations_v14::{
    BulletinTiersDto, LotTiersDto, OuvrirLotBody, RapportDistributionDto, ReglerCohabitationBody,
    LOGICIELS_TIERS,
};
use ent_web_api::ApiError;
use uuid::Uuid;

pub const MOTIF_MIN: usize = 3;
pub const MOTIF_MAX: usize = 500;
pub const LIBELLE_LOT_MAX: usize = 120;
pub const LOGICIEL_MAX: usize = 80;
pub const MESSAGE_MAX: usize = 600;
pub const URL_MAX: usize = 500;

pub fn libelle_statut(statut: &str) -> &'static str {
    match statut {
        "a_rapprocher" => "À rapprocher",
        "rapproche" => "Rapproché",
        "distribue" => "Distribué",
        "remplace" => "Remplacé",
        "retire" => "Retiré",
        "ecarte" => "Écarté",
        _ => "État inconnu",
    }
}

pub fn libelle_logiciel(l: &str) -> &'static str {
    match l {
        "charlemagne" => "Charlemagne",
        "autre" => "Autre logiciel",
        _ => "Logiciel inconnu",
    }
}

pub fn options_logiciels() -> Vec<(String, String)> {
    LOGICIELS_TIERS
        .iter()
        .map(|l| (l.to_string(), libelle_logiciel(l).to_string()))
        .collect()
}

pub fn libelle_rapprochement(r: &Option<String>) -> &'static str {
    match r.as_deref() {
        Some("ine") => "par l'INE",
        Some("identite") => "par l'identité (nom, prénom, naissance)",
        Some("manuel") => "à la main",
        _ => "",
    }
}

/// Une action n'est proposée que là où le serveur l'accepte (il reste juge).
pub fn peut_rapprocher(b: &BulletinTiersDto) -> bool {
    matches!(b.statut.as_str(), "a_rapprocher" | "rapproche")
}
pub fn peut_ecarter(b: &BulletinTiersDto) -> bool {
    matches!(b.statut.as_str(), "a_rapprocher" | "rapproche")
}
pub fn peut_retirer(b: &BulletinTiersDto) -> bool {
    b.statut == "distribue"
}

/// Nom lu pour un bulletin : l'élève rapproché, sinon les indices du fichier, sinon le nom du fichier.
pub fn designation(b: &BulletinTiersDto) -> String {
    match (&b.eleve_prenom, &b.eleve_nom) {
        (Some(p), Some(n)) => format!("{p} {n}"),
        _ => {
            let indices: Vec<&str> = [
                b.indice_prenom.as_deref(),
                b.indice_nom.as_deref(),
                b.indice_ine.as_deref(),
            ]
            .into_iter()
            .flatten()
            .collect();
            if indices.is_empty() {
                b.nom_fichier.clone()
            } else {
                format!("{} (indices du fichier)", indices.join(" "))
            }
        }
    }
}

/// Phrase lue pour un bulletin.
pub fn phrase_bulletin(b: &BulletinTiersDto) -> String {
    let mut p = format!(
        "{} : {}",
        designation(b),
        libelle_statut(&b.statut).to_lowercase()
    );
    let r = libelle_rapprochement(&b.rapprochement);
    if !r.is_empty() {
        p.push_str(&format!(", {r}"));
    }
    if b.statut == "distribue" {
        p.push_str(&format!(", {} destinataire(s)", b.destinataires));
    }
    p
}

pub fn phrase_lot(l: &LotTiersDto) -> String {
    format!(
        "{} fichier(s) : {} à rapprocher, {} rapproché(s), {} distribué(s), {} écarté(s).",
        l.fichiers, l.a_rapprocher, l.rapproches, l.distribues, l.ecartes
    )
}

pub fn taille_texte(octets: i32) -> String {
    if octets >= 1_048_576 {
        format!("{:.1} Mo", f64::from(octets) / 1_048_576.0).replace('.', ",")
    } else {
        format!("{} ko", (octets.max(0) + 1023) / 1024)
    }
}

/// Phrase du contrôle ou du rapport de distribution.
pub fn phrase_rapport(r: &RapportDistributionDto) -> String {
    let debut = if r.controle {
        "Contrôle (rien n'est écrit) : "
    } else {
        "Distribution faite : "
    };
    let mut p = format!(
        "{debut}{} bulletin(s) distribué(s) à {} destinataire(s)",
        r.distribues, r.destinataires
    );
    if r.remplacements > 0 {
        p.push_str(&format!(
            ", dont {} nouvelle(s) version(s) qui remplacent un bulletin déjà distribué",
            r.remplacements
        ));
    }
    p.push('.');
    if r.a_rapprocher > 0 {
        p.push_str(&format!(
            " {} bulletin(s) restent à rapprocher et ne seront pas distribués.",
            r.a_rapprocher
        ));
    }
    if !r.sans_destinataire.is_empty() {
        p.push_str(&format!(
            " {} élève(s) n'ont aucun destinataire en ligne : à remettre sur papier.",
            r.sans_destinataire.len()
        ));
    }
    p
}

/// On ne distribue qu'après un contrôle qui annonce quelque chose à distribuer.
pub fn distribuable(controle: &Option<RapportDistributionDto>) -> bool {
    controle
        .as_ref()
        .is_some_and(|c| c.controle && c.distribues > 0)
}

pub fn corps_lot(periode_id: Uuid, logiciel: &str, libelle: &str) -> Result<OuvrirLotBody, String> {
    if !LOGICIELS_TIERS.contains(&logiciel) {
        return Err("Choisissez le logiciel d'où viennent les bulletins.".to_string());
    }
    let l = libelle.trim();
    if l.chars().count() > LIBELLE_LOT_MAX {
        return Err(format!(
            "L'intitulé fait {LIBELLE_LOT_MAX} caractères au plus."
        ));
    }
    Ok(OuvrirLotBody {
        periode_id,
        logiciel: Some(logiciel.to_string()),
        libelle: (!l.is_empty()).then(|| l.to_string()),
    })
}

pub fn motif(texte: &str) -> Result<String, String> {
    let m = texte.trim();
    let n = m.chars().count();
    if (MOTIF_MIN..=MOTIF_MAX).contains(&n) {
        Ok(m.to_string())
    } else {
        Err(format!(
            "Le motif doit faire entre {MOTIF_MIN} et {MOTIF_MAX} caractères."
        ))
    }
}

/// Réglage du bandeau « où sont les notes » : nom du logiciel (1 à 80), message (1 à 600), lien https facultatif.
pub fn corps_cohabitation(
    actif: bool,
    logiciel: &str,
    url: &str,
    message: &str,
) -> Result<ReglerCohabitationBody, String> {
    let logiciel = logiciel.trim();
    if logiciel.is_empty() || logiciel.chars().count() > LOGICIEL_MAX {
        return Err(format!(
            "Le nom du logiciel fait de 1 à {LOGICIEL_MAX} caractères."
        ));
    }
    let message = message.trim();
    if message.is_empty() || message.chars().count() > MESSAGE_MAX {
        return Err(format!("Le message fait de 1 à {MESSAGE_MAX} caractères."));
    }
    let url = url.trim();
    let url = if url.is_empty() {
        None
    } else {
        let ok = url.len() <= URL_MAX
            && url.starts_with("https://")
            && url.len() > "https://".len()
            && !url.chars().any(|c| {
                c.is_whitespace() || c.is_control() || matches!(c, '<' | '>' | '"' | '\'')
            });
        if !ok {
            return Err(
                "Le lien doit commencer par https://, sans espace ni guillemet.".to_string(),
            );
        }
        Some(url.to_string())
    };
    Ok(ReglerCohabitationBody {
        actif,
        logiciel_libelle: logiciel.to_string(),
        url,
        message: message.to_string(),
    })
}

/// Un dépôt de plusieurs fichiers s'arrête sur session perdue, refus de droit ou limite de débit ; un fichier refusé
/// pour lui-même (déjà déposé, pas un PDF) n'arrête pas les suivants.
pub fn arret_sur_erreur(e: &ApiError) -> bool {
    matches!(
        e,
        ApiError::NonConnecte | ApiError::Interdit(_) | ApiError::TropDeRequetes
    )
}

/// Bilan d'un dépôt en série, dit en une phrase.
pub fn bilan_depot(deposes: usize, echecs: &[(String, String)], interrompu: bool) -> String {
    let mut p = format!("{deposes} fichier(s) déposé(s)");
    if !echecs.is_empty() {
        let liste: Vec<String> = echecs
            .iter()
            .map(|(nom, m)| format!("{nom} ({m})"))
            .collect();
        p.push_str(&format!(
            ", {} refusé(s) : {}",
            echecs.len(),
            liste.join(" ; ")
        ));
    }
    if interrompu {
        p.push_str(". Le dépôt s'est arrêté : les fichiers suivants n'ont pas été envoyés");
    }
    p.push('.');
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use ent_types::evaluations_v14::EleveSansDestinataireDto;

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn bulletin(statut: &str) -> BulletinTiersDto {
        BulletinTiersDto {
            id: id(1),
            lot_id: id(2),
            periode_id: id(3),
            nom_fichier: "bulletin_12345.pdf".into(),
            taille: 2_000_000,
            statut: statut.into(),
            indice_ine: None,
            indice_nom: None,
            indice_prenom: None,
            indice_naissance: None,
            eleve_id: None,
            eleve_nom: None,
            eleve_prenom: None,
            rapprochement: None,
            motif: None,
            distribue_le: None,
            destinataires: 0,
        }
    }

    fn rapport(controle: bool, distribues: u32) -> RapportDistributionDto {
        RapportDistributionDto {
            controle,
            lot_id: id(2),
            distribues,
            remplacements: 0,
            a_rapprocher: 0,
            destinataires: 0,
            sans_destinataire: vec![],
        }
    }

    #[test]
    fn les_actions_suivent_le_statut() {
        for s in ["a_rapprocher", "rapproche"] {
            assert!(peut_rapprocher(&bulletin(s)) && peut_ecarter(&bulletin(s)));
            assert!(!peut_retirer(&bulletin(s)));
        }
        let d = bulletin("distribue");
        assert!(peut_retirer(&d) && !peut_rapprocher(&d) && !peut_ecarter(&d));
        for s in ["remplace", "retire", "ecarte"] {
            let b = bulletin(s);
            assert!(!peut_rapprocher(&b) && !peut_ecarter(&b) && !peut_retirer(&b));
        }
    }

    #[test]
    fn tous_les_statuts_du_serveur_ont_un_libelle() {
        for s in ent_types::evaluations_v14::STATUTS_BULLETIN_TIERS {
            assert_ne!(libelle_statut(s), "État inconnu", "{s}");
        }
        for l in LOGICIELS_TIERS {
            assert_ne!(libelle_logiciel(l), "Logiciel inconnu", "{l}");
        }
    }

    #[test]
    fn la_designation_prefere_l_eleve_puis_les_indices_puis_le_fichier() {
        let mut b = bulletin("a_rapprocher");
        assert_eq!(designation(&b), "bulletin_12345.pdf");
        b.indice_nom = Some("MARTIN".into());
        b.indice_prenom = Some("Léa".into());
        assert_eq!(designation(&b), "Léa MARTIN (indices du fichier)");
        b.eleve_nom = Some("Martin".into());
        b.eleve_prenom = Some("Léa".into());
        assert_eq!(designation(&b), "Léa Martin");
    }

    #[test]
    fn la_phrase_de_bulletin_dit_l_etat_et_le_mode() {
        let mut b = bulletin("distribue");
        b.eleve_nom = Some("Martin".into());
        b.eleve_prenom = Some("Léa".into());
        b.rapprochement = Some("ine".into());
        b.destinataires = 3;
        assert_eq!(
            phrase_bulletin(&b),
            "Léa Martin : distribué, par l'INE, 3 destinataire(s)"
        );
    }

    #[test]
    fn le_rapport_dit_ce_qui_ne_sera_pas_distribue() {
        let mut r = rapport(true, 4);
        r.destinataires = 7;
        r.a_rapprocher = 2;
        r.remplacements = 1;
        r.sans_destinataire = vec![EleveSansDestinataireDto {
            bulletin_id: id(1),
            eleve_id: id(2),
            nom: "A".into(),
            prenom: "B".into(),
        }];
        let p = phrase_rapport(&r);
        assert!(p.starts_with("Contrôle (rien n'est écrit)"));
        assert!(p.contains("4 bulletin(s) distribué(s) à 7 destinataire(s)"));
        assert!(p.contains("1 nouvelle(s) version(s)"));
        assert!(p.contains("2 bulletin(s) restent à rapprocher et ne seront pas distribués"));
        assert!(p.contains("1 élève(s) n'ont aucun destinataire en ligne"));
        assert!(phrase_rapport(&rapport(false, 1)).starts_with("Distribution faite"));
    }

    #[test]
    fn on_ne_distribue_qu_apres_un_controle_non_vide() {
        assert!(!distribuable(&None));
        assert!(!distribuable(&Some(rapport(true, 0))));
        assert!(!distribuable(&Some(rapport(false, 3))));
        assert!(distribuable(&Some(rapport(true, 3))));
    }

    #[test]
    fn l_ouverture_d_un_lot_suit_la_liste_fermee() {
        assert!(corps_lot(id(1), "pronote", "").is_err());
        assert!(corps_lot(id(1), "charlemagne", &"x".repeat(121)).is_err());
        let b = corps_lot(id(1), "charlemagne", "  Bulletins T1 ").unwrap();
        assert_eq!(b.libelle.as_deref(), Some("Bulletins T1"));
        assert_eq!(corps_lot(id(1), "autre", " ").unwrap().libelle, None);
    }

    #[test]
    fn le_motif_a_les_bornes_du_serveur() {
        assert!(motif("ab").is_err());
        assert!(motif(&"m".repeat(501)).is_err());
        assert_eq!(motif("  Mauvais élève ").unwrap(), "Mauvais élève");
    }

    #[test]
    fn le_bandeau_exige_un_nom_un_message_et_un_lien_https() {
        let ok = |url: &str| {
            corps_cohabitation(true, "Charlemagne", url, "Les notes sont dans Charlemagne.")
        };
        assert!(corps_cohabitation(true, " ", "", "m").is_err());
        assert!(corps_cohabitation(true, "C", "", " ").is_err());
        assert!(corps_cohabitation(true, "C", "", &"m".repeat(601)).is_err());
        assert!(ok("http://exemple.fr").is_err());
        assert!(ok("https://").is_err());
        assert!(ok("https://exemple.fr/a b").is_err());
        assert!(ok("https://exemple.fr/\"x").is_err());
        assert_eq!(ok("").unwrap().url, None);
        assert_eq!(
            ok(" https://exemple.fr/notes ").unwrap().url.as_deref(),
            Some("https://exemple.fr/notes")
        );
    }

    #[test]
    fn un_depot_s_arrete_sur_session_droit_ou_debit_seulement() {
        assert!(arret_sur_erreur(&ApiError::NonConnecte));
        assert!(arret_sur_erreur(&ApiError::Interdit("x".into())));
        assert!(arret_sur_erreur(&ApiError::TropDeRequetes));
        assert!(!arret_sur_erreur(&ApiError::Conflit("déjà déposé".into())));
        assert!(!arret_sur_erreur(&ApiError::Invalide("pas un PDF".into())));
    }

    #[test]
    fn le_bilan_de_depot_liste_les_refus() {
        assert_eq!(bilan_depot(3, &[], false), "3 fichier(s) déposé(s).");
        let b = bilan_depot(1, &[("a.pdf".into(), "déjà déposé".into())], true);
        assert!(b.contains("1 refusé(s) : a.pdf (déjà déposé)"));
        assert!(b.contains("s'est arrêté"));
    }

    #[test]
    fn la_taille_se_lit() {
        assert_eq!(taille_texte(500), "1 ko");
        assert_eq!(taille_texte(2_097_152), "2,0 Mo");
    }

    #[test]
    fn la_phrase_de_lot_donne_les_comptes() {
        let l = LotTiersDto {
            id: id(1),
            periode_id: id(2),
            periode_libelle: "T1".into(),
            logiciel: "charlemagne".into(),
            libelle: "L".into(),
            depose_le: chrono::Utc::now(),
            fichiers: 10,
            a_rapprocher: 2,
            rapproches: 3,
            distribues: 4,
            ecartes: 1,
        };
        assert_eq!(
            phrase_lot(&l),
            "10 fichier(s) : 2 à rapprocher, 3 rapproché(s), 4 distribué(s), 1 écarté(s)."
        );
    }
}
