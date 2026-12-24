//! Logique d'écran pure des appréciations (socle 21, V6), sans Leptos ni réseau, testée en natif.
//!
//! Aucune règle métier ici : qui peut saisir, la fenêtre de saisie, la limite de longueur par type, les versions
//! et les contrôles de cohérence (identiques, autre prénom, éloge sous la moyenne, santé, disciplinaire, mots à
//! éviter) viennent du serveur. L'écran met en forme, détecte ce qui a changé pour n'envoyer que cela, et refuse
//! seulement ce que le serveur refuserait (vide, longueur, bornes des motifs et des remarques).

use ent_types::evaluations_v6::{
    AppreciationV6Dto, ControleDto, LigneSerieDto, SaisirAppreciationBody,
};
use uuid::Uuid;

pub const REMARQUE_MIN: usize = 3;
pub const REMARQUE_MAX: usize = 500;
pub const MOTIF_MIN: usize = 10;
pub const MOTIF_MAX: usize = 500;
pub const PHRASE_MAX: usize = 500;
pub const MOT_MIN: usize = 2;
pub const MOT_MAX: usize = 60;

/// Millièmes de point → « 12,5 » (dixième, virgule française).
pub fn moyenne_texte(m: Option<i64>) -> String {
    match m {
        None => "—".to_string(),
        Some(m) => {
            let negatif = m < 0;
            let d = (m.abs() + 50) / 100;
            let t = format!("{},{}", d / 10, d % 10);
            if negatif && d != 0 {
                format!("−{t}")
            } else {
                t
            }
        }
    }
}

pub fn libelle_type(t: &str) -> &'static str {
    match t {
        "cours" => "Appréciation du cours",
        "generale" => "Appréciation générale",
        "vie_scolaire" => "Vie scolaire",
        "intermediaire" => "Appréciation intermédiaire",
        "dispositif" => "Dispositif",
        _ => "Autre appréciation",
    }
}

pub fn libelle_etat(etat: &str) -> &'static str {
    match etat {
        "validee" => "Validée",
        "brouillon" => "Brouillon",
        "jete" => "Jetée",
        _ => "État inconnu",
    }
}

/// « 120 / 400 caractères », avec le dépassement dit en toutes lettres.
pub fn compteur(texte: &str, limite: usize) -> String {
    let n = texte.chars().count();
    if n > limite {
        format!("{n} / {limite} caractères : {} de trop", n - limite)
    } else {
        format!("{n} / {limite} caractères")
    }
}

pub fn depasse(texte: &str, limite: usize) -> bool {
    texte.chars().count() > limite
}

/// Texte de départ d'une ligne : celui de l'appréciation lue, sinon vide.
pub fn texte_initial(l: &LigneSerieDto) -> String {
    l.appreciation
        .as_ref()
        .map(|a| a.texte.clone())
        .unwrap_or_default()
}

/// Une ligne est à envoyer si le texte saisi diffère de celui lu (espaces de bord ignorés).
pub fn a_change(l: &LigneSerieDto, saisi: &str) -> bool {
    saisi.trim() != texte_initial(l).trim()
}

/// Phrase lue pour une ligne : ce que la couleur ne dit pas seule.
pub fn phrase_ligne(l: &LigneSerieDto) -> String {
    let etat = match (&l.appreciation, l.brouillon_d_un_autre) {
        (Some(a), _) => libelle_etat(&a.etat).to_lowercase(),
        (None, true) => "brouillon d'un autre enseignant, non affiché".to_string(),
        (None, false) => "pas d'appréciation".to_string(),
    };
    let mut p = format!(
        "{} {} : moyenne {}, {etat}",
        l.prenom,
        l.nom,
        moyenne_texte(l.moyenne_m)
    );
    if !l.saisie_ouverte {
        p.push_str(", saisie fermée");
    }
    if !l.controles.is_empty() {
        p.push_str(&format!(", {} avertissement(s)", l.controles.len()));
    }
    p
}

/// Ce qui identifie une appréciation à saisir (clé et version lue).
#[derive(Debug, Clone)]
pub struct CibleSaisie {
    pub periode_id: Uuid,
    pub eleve_id: Uuid,
    pub type_appreciation: String,
    pub cours_id: Option<Uuid>,
    pub version_attendue: Option<i32>,
    pub limite: usize,
}

/// Corps d'une saisie : texte non vide, dans la limite du type (le serveur reste juge), motif de correction
/// facultatif mais borné.
pub fn corps_saisie(
    cible: &CibleSaisie,
    texte: &str,
    valider: bool,
    motif: &str,
) -> Result<SaisirAppreciationBody, String> {
    let texte = texte.trim();
    if texte.is_empty() {
        return Err("Écrivez un texte avant d'enregistrer.".to_string());
    }
    if depasse(texte, cible.limite) {
        return Err(format!("Le texte dépasse {} caractères.", cible.limite));
    }
    let motif = motif.trim();
    let motif_correction = if motif.is_empty() {
        None
    } else {
        let n = motif.chars().count();
        if !(MOTIF_MIN..=MOTIF_MAX).contains(&n) {
            return Err(format!(
                "Le motif de correction doit faire entre {MOTIF_MIN} et {MOTIF_MAX} caractères."
            ));
        }
        Some(motif.to_string())
    };
    Ok(SaisirAppreciationBody {
        periode_id: cible.periode_id,
        eleve_id: cible.eleve_id,
        type_appreciation: cible.type_appreciation.clone(),
        cours_id: cible.cours_id,
        texte: texte.to_string(),
        valider,
        version_attendue: cible.version_attendue,
        motif_correction,
    })
}

/// Lignes à envoyer en série : seulement celles qui ont changé et ne sont pas vides, dans l'ordre affiché.
pub fn lignes_a_envoyer<'a>(
    lignes: &'a [LigneSerieDto],
    saisies: &[String],
) -> Vec<(&'a LigneSerieDto, String)> {
    lignes
        .iter()
        .zip(saisies.iter())
        .filter(|(l, s)| l.saisie_ouverte && a_change(l, s) && !s.trim().is_empty())
        .map(|(l, s)| (l, s.trim().to_string()))
        .collect()
}

/// Remarque à l'auteur : 3 à 500 caractères.
pub fn texte_remarque(texte: &str) -> Result<String, String> {
    let t = texte.trim();
    let n = t.chars().count();
    if (REMARQUE_MIN..=REMARQUE_MAX).contains(&n) {
        Ok(t.to_string())
    } else {
        Err(format!(
            "La remarque doit faire entre {REMARQUE_MIN} et {REMARQUE_MAX} caractères."
        ))
    }
}

/// Phrase de la banque : non vide, 500 caractères au plus ; étiquettes facultatives (200 au plus).
pub fn corps_phrase(
    texte: &str,
    etiquettes: &str,
) -> Result<ent_types::evaluations_v6::AjouterPhraseBody, String> {
    let t = texte.trim();
    if t.is_empty() {
        return Err("Écrivez la phrase à garder.".to_string());
    }
    if t.chars().count() > PHRASE_MAX {
        return Err(format!("La phrase dépasse {PHRASE_MAX} caractères."));
    }
    let e = etiquettes.trim();
    if e.chars().count() > 200 {
        return Err("Les étiquettes dépassent 200 caractères.".to_string());
    }
    Ok(ent_types::evaluations_v6::AjouterPhraseBody {
        texte: t.to_string(),
        etiquettes: (!e.is_empty()).then(|| e.to_string()),
    })
}

/// Mot à éviter : 2 à 60 caractères.
pub fn texte_mot(mot: &str) -> Result<String, String> {
    let m = mot.trim();
    let n = m.chars().count();
    if (MOT_MIN..=MOT_MAX).contains(&n) {
        Ok(m.to_string())
    } else {
        Err(format!(
            "Le mot doit faire entre {MOT_MIN} et {MOT_MAX} caractères."
        ))
    }
}

/// Insère une phrase de la banque à la fin du texte, séparée par une espace.
pub fn inserer_phrase(texte: &str, phrase: &str) -> String {
    let t = texte.trim_end();
    if t.is_empty() {
        phrase.trim().to_string()
    } else {
        format!("{t} {}", phrase.trim())
    }
}

/// Contrôles regroupés en phrases lues (code → message du serveur, jamais recalculés).
pub fn messages_controles(c: &[ControleDto]) -> Vec<String> {
    c.iter().map(|c| c.message.clone()).collect()
}

/// Tri de relecture : l'ordre du bulletin est celui du serveur ; l'écran ne trie pas.
pub fn libelle_appreciation(a: &AppreciationV6Dto) -> String {
    format!(
        "{} ({})",
        libelle_type(&a.type_appreciation),
        libelle_etat(&a.etat).to_lowercase()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn appreciation(texte: &str, etat: &str) -> AppreciationV6Dto {
        AppreciationV6Dto {
            id: id(10),
            periode_id: id(1),
            eleve_id: id(2),
            type_appreciation: "cours".into(),
            cours_id: Some(id(3)),
            texte: texte.into(),
            etat: etat.into(),
            version: 2,
            aide_ia: false,
            de_moi: true,
            maj_le: Utc::now(),
            longueur: texte.chars().count(),
            limite: 400,
        }
    }

    fn ligne(app: Option<AppreciationV6Dto>) -> LigneSerieDto {
        LigneSerieDto {
            eleve_id: id(2),
            nom: "Martin".into(),
            prenom: "Léa".into(),
            moyenne_m: Some(12_480),
            nb_comptees: 4,
            etat_periode: Some("ouverte".into()),
            saisie_ouverte: true,
            appreciation: app,
            brouillon_d_un_autre: false,
            controles: vec![],
        }
    }

    #[test]
    fn la_moyenne_s_ecrit_a_la_francaise() {
        assert_eq!(moyenne_texte(Some(12_480)), "12,5");
        assert_eq!(moyenne_texte(Some(8_000)), "8,0");
        assert_eq!(moyenne_texte(None), "—");
    }

    #[test]
    fn le_compteur_dit_le_depassement() {
        assert_eq!(compteur("abc", 400), "3 / 400 caractères");
        assert_eq!(compteur("éééé", 3), "4 / 3 caractères : 1 de trop");
        assert!(depasse("éééé", 3));
        assert!(!depasse("ééé", 3));
    }

    #[test]
    fn une_ligne_n_est_envoyee_que_si_elle_a_change() {
        let l = ligne(Some(appreciation("Bon trimestre.", "brouillon")));
        assert!(!a_change(&l, "  Bon trimestre. "));
        assert!(a_change(&l, "Bon trimestre, continuez."));
        assert!(a_change(&ligne(None), "Premier texte"));
        assert!(!a_change(&ligne(None), "   "));
    }

    #[test]
    fn la_serie_n_envoie_ni_vide_ni_ligne_fermee_ni_inchange() {
        let mut fermee = ligne(None);
        fermee.saisie_ouverte = false;
        let lignes = vec![
            ligne(Some(appreciation("Identique", "validee"))),
            ligne(None),
            ligne(None),
            fermee,
        ];
        let saisies = vec![
            "Identique".to_string(),
            "Nouveau texte ".to_string(),
            "   ".to_string(),
            "Texte sur ligne fermée".to_string(),
        ];
        let a_envoyer = lignes_a_envoyer(&lignes, &saisies);
        assert_eq!(a_envoyer.len(), 1);
        assert_eq!(a_envoyer[0].1, "Nouveau texte");
    }

    #[test]
    fn la_phrase_de_ligne_dit_l_etat_sans_la_couleur() {
        let mut l = ligne(Some(appreciation("x", "brouillon")));
        assert_eq!(phrase_ligne(&l), "Léa Martin : moyenne 12,5, brouillon");
        l.saisie_ouverte = false;
        l.controles = vec![ControleDto {
            code: "identique".into(),
            message: "m".into(),
        }];
        let p = phrase_ligne(&l);
        assert!(p.ends_with(", saisie fermée, 1 avertissement(s)"), "{p}");
        let mut autre = ligne(None);
        autre.brouillon_d_un_autre = true;
        assert!(phrase_ligne(&autre).contains("brouillon d'un autre enseignant"));
        assert!(phrase_ligne(&ligne(None)).contains("pas d'appréciation"));
    }

    #[test]
    fn la_saisie_refuse_vide_trop_long_et_motif_hors_bornes() {
        let cible = CibleSaisie {
            periode_id: id(1),
            eleve_id: id(2),
            type_appreciation: "cours".into(),
            cours_id: Some(id(3)),
            version_attendue: Some(2),
            limite: 10,
        };
        let b = |t: &str, m: &str| corps_saisie(&cible, t, true, m);
        assert!(b("  ", "").is_err());
        assert!(b("onze lettre", "").is_err());
        assert!(b("Bien", "court").is_err());
        assert!(b("Bien", &"m".repeat(501)).is_err());
        let ok = b(" Bien ", " Erreur de frappe corrigée ").unwrap();
        assert_eq!(ok.texte, "Bien");
        assert_eq!(ok.version_attendue, Some(2));
        assert_eq!(
            ok.motif_correction.as_deref(),
            Some("Erreur de frappe corrigée")
        );
        assert!(ok.valider);
        assert_eq!(b("Bien", "").unwrap().motif_correction, None);
    }

    #[test]
    fn remarque_phrase_et_mot_ont_les_bornes_du_serveur() {
        assert!(texte_remarque("ab").is_err());
        assert!(texte_remarque(&"x".repeat(501)).is_err());
        assert_eq!(texte_remarque("  Relisez  ").unwrap(), "Relisez");
        assert!(corps_phrase("  ", "").is_err());
        assert!(corps_phrase(&"x".repeat(501), "").is_err());
        assert!(corps_phrase("ok", &"e".repeat(201)).is_err());
        let p = corps_phrase(" Bon travail. ", " encouragement ").unwrap();
        assert_eq!(p.texte, "Bon travail.");
        assert_eq!(p.etiquettes.as_deref(), Some("encouragement"));
        assert_eq!(corps_phrase("ok", " ").unwrap().etiquettes, None);
        assert!(texte_mot("a").is_err());
        assert!(texte_mot(&"m".repeat(61)).is_err());
        assert_eq!(texte_mot(" paresseux ").unwrap(), "paresseux");
    }

    #[test]
    fn inserer_une_phrase_la_place_a_la_suite() {
        assert_eq!(inserer_phrase("", " Bon travail."), "Bon travail.");
        assert_eq!(inserer_phrase("Début. ", "Suite."), "Début. Suite.");
    }

    #[test]
    fn les_libelles_couvrent_les_types_et_etats_du_serveur() {
        for t in ent_types::evaluations_v6::TYPES_APPRECIATION {
            assert_ne!(libelle_type(t), "Autre appréciation", "{t}");
        }
        for e in ["validee", "brouillon", "jete"] {
            assert_ne!(libelle_etat(e), "État inconnu", "{e}");
        }
        assert_eq!(
            libelle_appreciation(&appreciation("x", "validee")),
            "Appréciation du cours (validée)"
        );
    }
}
