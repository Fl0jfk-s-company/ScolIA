//! Logique d'écran pure du secrétariat des bulletins (socle 21, V15) : aucune dépendance à Leptos ni au réseau.
//! Aucune règle métier ici : le serveur décide des droits, des destinataires et des refus ; ce module ne fait que
//! contrôler la saisie avant l'envoi et mettre des mots sur ce que le serveur renvoie.

use chrono::{DateTime, NaiveDate, NaiveDateTime, NaiveTime, Utc};
use ent_types::evaluations_v15::{
    ControleBulletinsDto, LigneControleDto, LotImpressionDto, ProgrammationDto,
    RechercheArchivesBody,
};
use uuid::Uuid;

use crate::noyau::temps::paris_vers_utc;

/// Bornes du motif d'annulation, identiques à celles du serveur (3 à 300 caractères).
pub const MOTIF_MAX: usize = 300;
pub const MOTIF_MIN: usize = 3;

/// Libellé d'une nature de lot d'impression.
pub fn libelle_nature(code: &str) -> &'static str {
    match code {
        "initial" => "Premier envoi",
        "rectificatif" => "Renvoi de la version rectifiée",
        _ => "Lot d'impression",
    }
}

/// Libellé d'un statut de programmation.
pub fn libelle_statut(code: &str) -> &'static str {
    match code {
        "programmee" => "Programmée",
        "executee" => "Publiée",
        "annulee" => "Annulée",
        "echouee" => "Échec",
        _ => "Statut inconnu",
    }
}

/// Explication d'un échec de programmation (codes fermés du serveur).
pub fn libelle_echec(code: &str) -> &'static str {
    match code {
        "droit_retire" => "le droit de publier a été retiré à l'auteur de la programmation",
        "periode_rouverte" => "la période a été rouverte avant l'heure prévue",
        "controle_perime" => "les bulletins ont changé depuis le contrôle : relancer le contrôle",
        "controle_bloquant" => "un point bloquant est apparu avant l'heure prévue",
        "publication_impossible" => "la publication a été refusée par le serveur",
        _ => "raison non précisée",
    }
}

/// Une programmation peut encore être annulée tant qu'elle n'a pas été exécutée.
pub fn annulable(p: &ProgrammationDto) -> bool {
    p.statut == "programmee"
}

/// Phrase de synthèse d'un contrôle (lue telle quelle par le lecteur d'écran).
pub fn phrase_controle(c: &ControleBulletinsDto) -> String {
    let eleves = if c.nb_eleves == 1 {
        "1 élève".to_string()
    } else {
        format!("{} élèves", c.nb_eleves)
    };
    let bloquants = match c.nb_bloquants {
        0 => "aucun point bloquant".to_string(),
        1 => "1 point bloquant".to_string(),
        n => format!("{n} points bloquants"),
    };
    let avert = match c.nb_avertissements {
        0 => "aucun avertissement".to_string(),
        1 => "1 avertissement".to_string(),
        n => format!("{n} avertissements"),
    };
    format!("{eleves} contrôlés : {bloquants}, {avert}.")
}

/// La programmation n'est proposée que sur un contrôle sans bloquant (le serveur revérifie).
pub fn programmable(c: &ControleBulletinsDto) -> bool {
    c.nb_bloquants == 0
}

/// Lignes d'un contrôle regroupées par élève, bloquants d'abord, dans l'ordre du serveur sinon.
pub fn lignes_par_eleve(c: &ControleBulletinsDto) -> Vec<(String, Vec<LigneControleDto>)> {
    let mut groupes: Vec<(Uuid, String, Vec<LigneControleDto>)> = Vec::new();
    for l in &c.lignes {
        let nom = nom_complet(&l.eleve_prenom, &l.eleve_nom);
        match groupes.iter_mut().find(|(id, _, _)| *id == l.eleve_id) {
            Some((_, _, v)) => v.push(l.clone()),
            None => groupes.push((l.eleve_id, nom, vec![l.clone()])),
        }
    }
    groupes
        .into_iter()
        .map(|(_, nom, mut v)| {
            v.sort_by_key(|l| l.gravite != "bloquant");
            (nom, v)
        })
        .collect()
}

/// « Prénom Nom » ; un élève à confidentialité renforcée est compté sans identité (libellés vides).
pub fn nom_complet(prenom: &str, nom: &str) -> String {
    let s = format!("{} {}", prenom.trim(), nom.trim());
    let s = s.trim();
    if s.is_empty() {
        "Élève dont l'identité n'est pas communiquée".to_string()
    } else {
        s.to_string()
    }
}

/// Date et heure de Paris saisies → instant UTC, strictement à venir.
pub fn instant_programme(
    jour: &str,
    heure: &str,
    maintenant: DateTime<Utc>,
) -> Result<DateTime<Utc>, String> {
    let d = NaiveDate::parse_from_str(jour.trim(), "%Y-%m-%d")
        .map_err(|_| "Indiquez le jour de la mise en ligne.".to_string())?;
    let h = NaiveTime::parse_from_str(heure.trim(), "%H:%M")
        .map_err(|_| "Indiquez l'heure de la mise en ligne.".to_string())?;
    let instant = paris_vers_utc(NaiveDateTime::new(d, h));
    if instant <= maintenant {
        return Err("L'heure de mise en ligne doit être dans le futur.".to_string());
    }
    Ok(instant)
}

/// Jour facultatif de remise en main propre : vide = aucun.
pub fn remise_main_propre(jour: &str) -> Result<Option<NaiveDate>, String> {
    let j = jour.trim();
    if j.is_empty() {
        return Ok(None);
    }
    NaiveDate::parse_from_str(j, "%Y-%m-%d")
        .map(Some)
        .map_err(|_| "Le jour de remise en main propre n'est pas valide.".to_string())
}

/// Motif d'annulation : obligatoire, borné.
pub fn motif_annulation(saisie: &str) -> Result<String, String> {
    let m = saisie.trim();
    if m.is_empty() {
        return Err("Le motif de l'annulation est obligatoire.".to_string());
    }
    if m.chars().count() < MOTIF_MIN {
        return Err(format!(
            "Le motif doit faire au moins {MOTIF_MIN} caractères."
        ));
    }
    if m.chars().count() > MOTIF_MAX {
        return Err(format!(
            "Le motif ne peut pas dépasser {MOTIF_MAX} caractères."
        ));
    }
    Ok(m.to_string())
}

/// Corps de la recherche dans les archives : au moins un critère (le serveur revérifie), jamais de critère vide.
pub fn corps_recherche(
    nom: &str,
    prenom: &str,
    naissance: &str,
    ine: &str,
) -> Result<RechercheArchivesBody, String> {
    let net = |s: &str| {
        let t = s.trim();
        (!t.is_empty()).then(|| t.to_string())
    };
    let naissance = match net(naissance) {
        None => None,
        Some(n) => Some(
            NaiveDate::parse_from_str(&n, "%Y-%m-%d")
                .map_err(|_| "La date de naissance n'est pas valide.".to_string())?,
        ),
    };
    let ine = net(ine).map(|i| i.to_uppercase().replace(' ', ""));
    let corps = RechercheArchivesBody {
        nom: net(nom),
        prenom: net(prenom),
        naissance,
        ine,
        annee_id: None,
    };
    if corps.nom.is_none()
        && corps.prenom.is_none()
        && corps.naissance.is_none()
        && corps.ine.is_none()
    {
        return Err("Indiquez au moins un critère : nom, prénom, naissance ou INE.".to_string());
    }
    Ok(corps)
}

/// Durée de conservation du registre : 50 ans par défaut, 10 ans seulement si le registre matricule est complet.
pub fn dua_depuis_choix(choix: &str) -> Option<i32> {
    match choix {
        "10" => Some(10),
        _ => None,
    }
}

/// Phrase de synthèse d'un lot d'impression.
pub fn phrase_lot(l: &LotImpressionDto) -> String {
    let mut p = format!(
        "{} : {} enveloppe(s), {} bulletin(s), {} page(s).",
        libelle_nature(&l.nature),
        l.nb_envois,
        l.nb_bulletins,
        l.nb_pages
    );
    if l.nb_ecartes > 0 {
        p.push_str(&format!(
            " {} destinataire(s) écarté(s) : ils ne peuvent plus recevoir de courrier.",
            l.nb_ecartes
        ));
    }
    if l.nb_eleves_proteges > 0 {
        p.push_str(&format!(
            " {} élève(s) à confidentialité renforcée non imprimé(s) : leur envoi relève de la direction.",
            l.nb_eleves_proteges
        ));
    }
    p
}

/// Nom du fichier enregistré : sans espace ni donnée d'élève.
pub fn nom_fichier(nature: &str, id: Uuid) -> String {
    format!("{nature}-{}.pdf", id.simple())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn ligne(e: u128, prenom: &str, grav: &str, code: &str) -> LigneControleDto {
        LigneControleDto {
            eleve_id: Uuid::from_u128(e),
            eleve_nom: "Martin".into(),
            eleve_prenom: prenom.into(),
            gravite: grav.into(),
            code: code.into(),
            libelle: code.into(),
            detail: None,
        }
    }

    fn controle(lignes: Vec<LigneControleDto>, bloq: u32, avert: u32) -> ControleBulletinsDto {
        ControleBulletinsDto {
            id: Uuid::nil(),
            classe_id: Uuid::nil(),
            periode_id: Uuid::nil(),
            nb_eleves: 2,
            nb_bloquants: bloq,
            nb_avertissements: avert,
            realise_le: Utc.with_ymd_and_hms(2026, 12, 1, 10, 0, 0).unwrap(),
            lignes,
        }
    }

    #[test]
    fn programmation_refusee_a_l_ecran_s_il_y_a_un_bloquant() {
        assert!(!programmable(&controle(vec![], 1, 0)));
        assert!(programmable(&controle(vec![], 0, 3)));
    }

    #[test]
    fn bloquants_en_premier_par_eleve() {
        let c = controle(
            vec![
                ligne(1, "Léa", "avertissement", "appreciation_vide"),
                ligne(2, "Tom", "avertissement", "texte_trop_long"),
                ligne(1, "Léa", "bloquant", "sans_moyenne"),
            ],
            1,
            2,
        );
        let g = lignes_par_eleve(&c);
        assert_eq!(g.len(), 2);
        assert_eq!(g[0].0, "Léa Martin");
        assert_eq!(g[0].1[0].code, "sans_moyenne");
    }

    #[test]
    fn eleve_sans_identite_est_dit_sans_la_deviner() {
        assert_eq!(
            nom_complet("", " "),
            "Élève dont l'identité n'est pas communiquée"
        );
    }

    #[test]
    fn phrase_du_controle_accorde_les_nombres() {
        let c = controle(vec![], 1, 0);
        assert_eq!(
            phrase_controle(&c),
            "2 élèves contrôlés : 1 point bloquant, aucun avertissement."
        );
    }

    #[test]
    fn instant_a_venir_en_heure_de_paris() {
        let now = Utc.with_ymd_and_hms(2026, 12, 6, 6, 0, 0).unwrap();
        // 7 h 30 à Paris en décembre = 6 h 30 UTC.
        let t = instant_programme("2026-12-06", "07:30", now).unwrap();
        assert_eq!(t, Utc.with_ymd_and_hms(2026, 12, 6, 6, 30, 0).unwrap());
        assert!(instant_programme("2026-12-06", "07:00", now).is_err());
        assert!(instant_programme("", "07:30", now).is_err());
        assert!(instant_programme("2026-12-07", "", now).is_err());
    }

    #[test]
    fn motif_obligatoire_et_borne() {
        assert!(motif_annulation("  ").is_err());
        assert_eq!(
            motif_annulation(" erreur de classe ").unwrap(),
            "erreur de classe"
        );
        assert!(motif_annulation(&"x".repeat(MOTIF_MAX + 1)).is_err());
        assert!(motif_annulation(&"x".repeat(MOTIF_MAX)).is_ok());
        assert!(motif_annulation("ab").is_err());
    }

    #[test]
    fn recherche_exige_un_critere_et_ne_garde_pas_les_vides() {
        assert!(corps_recherche(" ", "", "", "").is_err());
        assert!(corps_recherche("", "", "31/12/2012", "").is_err());
        let c = corps_recherche(" Martin ", "", "2012-03-04", "12 ab").unwrap();
        assert_eq!(c.nom.as_deref(), Some("Martin"));
        assert!(c.prenom.is_none());
        assert_eq!(c.ine.as_deref(), Some("12AB"));
        assert!(c.naissance.is_some());
    }

    #[test]
    fn duree_de_conservation_par_defaut_laissee_au_serveur() {
        assert_eq!(dua_depuis_choix("50"), None);
        assert_eq!(dua_depuis_choix("10"), Some(10));
    }

    #[test]
    fn lot_dit_les_ecartes_sans_les_nommer() {
        let l = LotImpressionDto {
            id: Uuid::nil(),
            nature: "initial".into(),
            nb_envois: 3,
            nb_bulletins: 4,
            nb_pages: 8,
            nb_ecartes: 1,
            nb_eleves_proteges: 2,
            enveloppes: vec![],
        };
        let p = phrase_lot(&l);
        assert!(p.contains("3 enveloppe(s)") && p.contains("1 destinataire(s) écarté(s)"));
        assert!(p.contains("2 élève(s) à confidentialité renforcée"));
    }

    #[test]
    fn seule_une_programmation_en_attente_s_annule() {
        let mut p = ProgrammationDto {
            id: Uuid::nil(),
            classe_id: Uuid::nil(),
            periode_id: Uuid::nil(),
            publier_a: Utc::now(),
            remise_main_propre_le: None,
            statut: "programmee".into(),
            executee_le: None,
            nb_publies: None,
            echec_code: None,
        };
        assert!(annulable(&p));
        p.statut = "executee".into();
        assert!(!annulable(&p));
    }

    #[test]
    fn nom_de_fichier_sans_donnee_d_eleve() {
        assert_eq!(
            nom_fichier("lot", Uuid::nil()),
            "lot-00000000000000000000000000000000.pdf"
        );
    }
}
