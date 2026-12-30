//! Logique d'écran pure du coffre de documents (sans Leptos ni réseau), testée en natif. Le serveur décide de tout
//! (lien avec autorité parentale, sensibilité, document annulé ou remplacé) ; ces fonctions préparent filtres,
//! libellés et saisies.

use ent_types::documents_coffre::{AccuseDto, FiltreCoffreDto, LigneCoffreDto, NonOuvertDto};
use ent_web_ui::TonEtat;
use uuid::Uuid;

/// Familles de natures proposées au filtre (préfixe du code de nature).
pub const FAMILLES: [(&str, &str); 2] = [
    ("inscriptions.", "Inscriptions"),
    ("eleve.", "Dossier de l'élève"),
];

/// Natures connues, avec leurs accents ; les autres sont lues dans leur code.
const NATURES: [(&str, &str); 6] = [
    ("eleve.certificat_scolarite", "Certificat de scolarité"),
    (
        "inscriptions.attestation_inscription",
        "Attestation d'inscription",
    ),
    (
        "inscriptions.notification_decision",
        "Notification de décision d'inscription",
    ),
    ("courriers.scolarite", "Courrier de l'établissement"),
    ("courriers.financier", "Courrier sur les frais"),
    ("courriers.vie_scolaire", "Courrier de vie scolaire"),
];

/// Libellé lisible d'un code de nature (`eleve.certificat_scolarite` → « Certificat de scolarité »).
pub fn libelle_nature(code: &str) -> String {
    if let Some((_, l)) = NATURES.iter().find(|(c, _)| *c == code) {
        return (*l).to_string();
    }
    let fin = code.rsplit('.').next().unwrap_or(code).replace('_', " ");
    let mut c = fin.chars();
    match c.next() {
        Some(p) => p.to_uppercase().collect::<String>() + c.as_str(),
        None => "Document".to_string(),
    }
}

/// Titre d'une ligne : titre du document, numéro entre parenthèses s'il existe.
pub fn titre_ligne(l: &LigneCoffreDto) -> String {
    match l
        .numero_affiche
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
    {
        Some(n) => format!("{} ({n})", l.titre),
        None => l.titre.clone(),
    }
}

/// État d'ouverture d'une ligne : jamais ouvert (à voir) ou ouvert à telle date.
pub fn etat_ouverture(l: &LigneCoffreDto) -> (String, TonEtat) {
    match l.premiere_ouverture_le {
        Some(d) => (format!("Ouvert le {}", d.format("%d/%m/%Y")), TonEtat::Ok),
        None => ("Jamais ouvert".to_string(), TonEtat::Info),
    }
}

/// Du plus récent au plus ancien ; à date égale, les documents jamais ouverts d'abord.
pub fn trier(mut l: Vec<LigneCoffreDto>) -> Vec<LigneCoffreDto> {
    l.sort_by(|a, b| {
        b.depuis.cmp(&a.depuis).then(
            a.premiere_ouverture_le
                .is_some()
                .cmp(&b.premiere_ouverture_le.is_some()),
        )
    });
    l
}

/// Nombre de documents jamais ouverts.
pub fn nb_non_ouverts(l: &[LigneCoffreDto]) -> usize {
    l.iter()
        .filter(|x| x.premiere_ouverture_le.is_none())
        .count()
}

pub fn phrase_compte(n: usize, non_ouverts: usize) -> String {
    let docs = match n {
        0 => "Aucun document".to_string(),
        1 => "1 document".to_string(),
        n => format!("{n} documents"),
    };
    match non_ouverts {
        0 => docs,
        1 => format!("{docs}, dont 1 jamais ouvert"),
        k => format!("{docs}, dont {k} jamais ouverts"),
    }
}

/// Année saisie : vide = pas de filtre, sinon un entier de 2000 à 2100.
pub fn analyser_annee(s: &str) -> Result<Option<i32>, String> {
    let s = s.trim();
    if s.is_empty() {
        return Ok(None);
    }
    match s.parse::<i32>() {
        Ok(a) if (2000..=2100).contains(&a) => Ok(Some(a)),
        _ => Err("Année invalide (quatre chiffres, entre 2000 et 2100).".to_string()),
    }
}

/// Filtre de la liste à partir des champs de l'écran. « Pour moi » (documents qui ne parlent d'aucun élève) exclut le
/// choix d'un enfant.
pub fn composer_filtre(
    eleve: &str,
    pour_moi: bool,
    annee: &str,
    famille: &str,
) -> Result<FiltreCoffreDto, String> {
    let annee = analyser_annee(annee)?;
    let eleve_id = match eleve.trim() {
        "" => None,
        e => Some(Uuid::parse_str(e).map_err(|_| "Enfant inconnu.".to_string())?),
    };
    if pour_moi && eleve_id.is_some() {
        return Err(
            "Choisissez soit un enfant, soit « Mes documents personnels », pas les deux."
                .to_string(),
        );
    }
    Ok(FiltreCoffreDto {
        eleve_id,
        pour_moi,
        annee,
        famille: Some(famille.trim().to_string()).filter(|f| !f.is_empty()),
    })
}

/// Motif d'un retrait ou d'une remise : 3 à 500 caractères, tel que le serveur l'exige.
pub fn valider_motif(s: &str) -> Result<String, String> {
    let m = s.trim();
    match m.chars().count() {
        0..=2 => Err("Indiquez le motif (au moins 3 caractères).".to_string()),
        3..=500 => Ok(m.to_string()),
        _ => Err("Motif trop long (500 caractères au plus).".to_string()),
    }
}

/// Phrase annoncée après un retrait : prévient si le titulaire avait déjà ouvert le document.
pub fn phrase_retrait(ouvert_avant: bool) -> String {
    if ouvert_avant {
        "Mise à disposition retirée. Le titulaire avait déjà ouvert ce document : il a pu le conserver.".to_string()
    } else {
        "Mise à disposition retirée. Le titulaire ne l'avait pas ouvert.".to_string()
    }
}

pub fn libelle_titulaire(t: &str) -> &'static str {
    match t {
        "personne" => "Parent ou responsable",
        "eleve" => "Élève",
        "agent" => "Agent",
        _ => "Titulaire",
    }
}

/// État d'un accusé : retiré (avec motif), ouvert, ou en attente (avertissement si la nature demande l'accusé).
pub fn etat_accuse(a: &AccuseDto) -> (String, TonEtat) {
    if let Some(d) = a.retiree_le {
        let motif = a
            .retrait_motif
            .as_deref()
            .filter(|m| !m.trim().is_empty())
            .map(|m| format!(" : {m}"))
            .unwrap_or_default();
        return (
            format!("Retiré le {}{motif}", d.format("%d/%m/%Y")),
            TonEtat::Mal,
        );
    }
    match a.premiere_ouverture_le {
        Some(d) => (format!("Ouvert le {}", d.format("%d/%m/%Y")), TonEtat::Ok),
        None if a.accuse_demande => (
            "Accusé attendu : pas encore ouvert".to_string(),
            TonEtat::Avertissement,
        ),
        None => ("Pas encore ouvert".to_string(), TonEtat::Neutre),
    }
}

/// Un accusé peut être retiré tant qu'il ne l'est pas ; rendu une fois retiré.
pub fn peut_retirer(a: &AccuseDto) -> bool {
    a.retiree_le.is_none()
}

pub fn peut_rendre(a: &AccuseDto) -> bool {
    a.retiree_le.is_some()
}

/// Les mises à disposition non ouvertes, les plus anciennes d'abord (ce sont elles qu'il faut relancer).
pub fn trier_non_ouverts(mut l: Vec<NonOuvertDto>) -> Vec<NonOuvertDto> {
    l.sort_by_key(|n| n.depuis);
    l
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};

    fn ligne(jour: u32, ouvert: bool) -> LigneCoffreDto {
        LigneCoffreDto {
            mise_a_disposition_id: Uuid::from_u128(jour as u128),
            document_id: Uuid::from_u128(100 + jour as u128),
            nature_code: "eleve.certificat_scolarite".into(),
            titre: "Certificat".into(),
            numero_affiche: None,
            eleve_id: None,
            sensibilite: "C2".into(),
            depuis: Utc.with_ymd_and_hms(2026, 9, jour, 8, 0, 0).unwrap(),
            premiere_ouverture_le: ouvert
                .then(|| Utc.with_ymd_and_hms(2026, 9, jour, 9, 0, 0).unwrap()),
            numero_version: 1,
        }
    }

    fn accuse(ouvert: bool, retire: bool, demande: bool) -> AccuseDto {
        let d = Utc.with_ymd_and_hms(2026, 10, 2, 8, 0, 0).unwrap();
        AccuseDto {
            mise_a_disposition_id: Uuid::from_u128(1),
            titulaire: "personne".into(),
            destinataire: "Mme Martin".into(),
            canal: "coffre".into(),
            depuis: d,
            premiere_ouverture_le: ouvert.then_some(d),
            retiree_le: retire.then_some(d),
            retrait_motif: retire.then(|| "Erreur de destinataire".to_string()),
            accuse_demande: demande,
        }
    }

    #[test]
    fn la_nature_se_lit_sans_code_technique() {
        assert_eq!(
            libelle_nature("eleve.certificat_scolarite"),
            "Certificat de scolarité"
        );
        assert_eq!(
            libelle_nature("inscriptions.convocation_rentree"),
            "Convocation rentree"
        );
        assert_eq!(libelle_nature(""), "Document");
    }

    #[test]
    fn le_numero_s_affiche_entre_parentheses() {
        let mut l = ligne(1, false);
        assert_eq!(titre_ligne(&l), "Certificat");
        l.numero_affiche = Some(" 2026-0042 ".into());
        assert_eq!(titre_ligne(&l), "Certificat (2026-0042)");
        l.numero_affiche = Some("  ".into());
        assert_eq!(titre_ligne(&l), "Certificat");
    }

    #[test]
    fn jamais_ouvert_se_distingue_d_ouvert_le() {
        assert_eq!(
            etat_ouverture(&ligne(3, false)),
            ("Jamais ouvert".to_string(), TonEtat::Info)
        );
        assert_eq!(
            etat_ouverture(&ligne(3, true)),
            ("Ouvert le 03/09/2026".to_string(), TonEtat::Ok)
        );
    }

    #[test]
    fn le_tri_met_le_plus_recent_d_abord_et_le_non_ouvert_avant_l_ouvert() {
        let l = trier(vec![ligne(1, false), ligne(5, true), ligne(3, false)]);
        let jours: Vec<_> = l
            .iter()
            .map(|x| x.mise_a_disposition_id.as_u128())
            .collect();
        assert_eq!(jours, vec![5, 3, 1]);
        let mut a = ligne(4, true);
        let b = ligne(4, false);
        a.mise_a_disposition_id = Uuid::from_u128(40);
        let l = trier(vec![a, b]);
        assert!(l[0].premiere_ouverture_le.is_none());
    }

    #[test]
    fn le_compte_accorde_le_pluriel() {
        assert_eq!(phrase_compte(0, 0), "Aucun document");
        assert_eq!(phrase_compte(1, 0), "1 document");
        assert_eq!(phrase_compte(1, 1), "1 document, dont 1 jamais ouvert");
        assert_eq!(phrase_compte(4, 2), "4 documents, dont 2 jamais ouverts");
        assert_eq!(nb_non_ouverts(&[ligne(1, true), ligne(2, false)]), 1);
    }

    #[test]
    fn l_annee_est_vide_ou_valide() {
        assert_eq!(analyser_annee(""), Ok(None));
        assert_eq!(analyser_annee(" 2026 "), Ok(Some(2026)));
        assert!(analyser_annee("26").is_err());
        assert!(analyser_annee("abcd").is_err());
        assert!(analyser_annee("2101").is_err());
    }

    #[test]
    fn le_filtre_compose_les_champs_et_refuse_les_contradictions() {
        let e = Uuid::from_u128(9);
        let f = composer_filtre(&e.to_string(), false, "2026", " eleve. ").unwrap();
        assert_eq!(f.eleve_id, Some(e));
        assert_eq!(f.annee, Some(2026));
        assert_eq!(f.famille.as_deref(), Some("eleve."));
        assert_eq!(
            composer_filtre("", false, "", "").unwrap(),
            FiltreCoffreDto::default()
        );
        assert!(composer_filtre(&e.to_string(), true, "", "").is_err());
        assert!(composer_filtre("pas-un-id", false, "", "").is_err());
        assert!(composer_filtre("", false, "x", "").is_err());
        assert!(composer_filtre("", true, "", "").unwrap().pour_moi);
    }

    #[test]
    fn le_motif_a_entre_3_et_500_caracteres() {
        assert!(valider_motif("  ab ").is_err());
        assert_eq!(valider_motif(" Erreur ").unwrap(), "Erreur");
        assert!(valider_motif(&"é".repeat(500)).is_ok());
        assert!(valider_motif(&"é".repeat(501)).is_err());
    }

    #[test]
    fn le_retrait_previent_si_le_document_avait_ete_ouvert() {
        assert!(phrase_retrait(true).contains("déjà ouvert"));
        assert!(phrase_retrait(false).contains("pas ouvert"));
    }

    #[test]
    fn les_accuses_se_lisent_selon_leur_etat() {
        assert_eq!(etat_accuse(&accuse(true, false, true)).1, TonEtat::Ok);
        assert_eq!(
            etat_accuse(&accuse(false, false, true)).1,
            TonEtat::Avertissement
        );
        assert_eq!(etat_accuse(&accuse(false, false, false)).1, TonEtat::Neutre);
        let (txt, ton) = etat_accuse(&accuse(true, true, true));
        assert_eq!(ton, TonEtat::Mal);
        assert_eq!(txt, "Retiré le 02/10/2026 : Erreur de destinataire");
    }

    #[test]
    fn retirer_et_rendre_s_excluent() {
        let actif = accuse(false, false, false);
        let retire = accuse(false, true, false);
        assert!(peut_retirer(&actif) && !peut_rendre(&actif));
        assert!(!peut_retirer(&retire) && peut_rendre(&retire));
        assert_eq!(libelle_titulaire("eleve"), "Élève");
        assert_eq!(libelle_titulaire("zzz"), "Titulaire");
    }

    #[test]
    fn les_non_ouverts_les_plus_anciens_viennent_en_premier() {
        let n = |j: u32| NonOuvertDto {
            document_id: Uuid::from_u128(j as u128),
            mise_a_disposition_id: Uuid::from_u128(j as u128),
            nature_code: "x.y".into(),
            depuis: Utc.with_ymd_and_hms(2026, 9, j, 8, 0, 0).unwrap(),
        };
        let l = trier_non_ouverts(vec![n(9), n(2), n(5)]);
        assert_eq!(
            l.iter()
                .map(|x| x.document_id.as_u128())
                .collect::<Vec<_>>(),
            vec![2, 5, 9]
        );
    }
}
