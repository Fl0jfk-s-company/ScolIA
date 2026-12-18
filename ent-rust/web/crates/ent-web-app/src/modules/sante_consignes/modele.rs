//! Logique d'écran pure des consignes de santé (socle 34, S2c, écrans SW5) : libellés, contrôles de saisie
//! avant envoi, tri. **Le serveur décide** (cercle de soins, audiences lues, élèves à fiche protégée, durée) ;
//! les contrôles d'ici ne servent qu'à éviter un aller-retour et reprennent les messages de la règle. Une consigne
//! est une **instruction** à l'adulte (« Repas : servir sans arachide »), jamais un diagnostic : le texte vient
//! du catalogue fermé du serveur, l'écran n'en invente aucun.

use chrono::{Duration, Months, NaiveDate};
use ent_web_api::{ConsigneSante, EntreeConsigne, SaisieConsigne, TrousseConsigne};
use ent_web_ui::TonEtat;
use uuid::Uuid;

/// Audiences d'une consigne : (code, libellé).
pub const AUDIENCES: [(&str, &str); 4] = [
    ("restauration", "Restauration"),
    ("professeurs", "Professeurs"),
    ("sorties", "Sorties scolaires"),
    ("internat_nuit", "Internat de nuit"),
];

/// Motifs codés d'une consigne sans PAI : (code, libellé). Jamais de texte libre.
pub const MOTIFS: [(&str, &str); 4] = [
    ("pai_en_preparation", "PAI en préparation"),
    ("certificat_attendu", "Certificat attendu"),
    ("arrivee_recente", "Arrivée récente"),
    ("mesure_temporaire", "Mesure temporaire"),
];

/// Une consigne sans PAI dure trois mois au plus (S-184).
pub const MANUELLE_MOIS: u32 = 3;
/// Alerte de péremption d'une trousse : J-30.
pub const ALERTE_PEREMPTION_JOURS: i64 = 30;

fn libelle_dans(liste: &[(&str, &str)], code: &str, defaut: &'static str) -> String {
    liste
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| l.to_string())
        .unwrap_or_else(|| defaut.to_string())
}

/// Libellé d'une audience, y compris « aesh » (liste des élèves que l'AESH accompagne ce jour).
pub fn libelle_audience(code: &str) -> String {
    if code == "aesh" {
        return "AESH : mes élèves du jour".to_string();
    }
    libelle_dans(&AUDIENCES, code, "Audience inconnue")
}

pub fn libelle_motif(code: &str) -> String {
    libelle_dans(&MOTIFS, code, "Motif inconnu")
}

pub fn libelle_source(code: &str) -> &'static str {
    match code {
        "manuelle" => "Sans PAI",
        "pai" => "D'après un PAI",
        "certificat" => "D'après un certificat",
        _ => "Source inconnue",
    }
}

pub fn libelle_etat_trousse(code: &str) -> &'static str {
    match code {
        "presente" => "Présente",
        "sortie" => "Sortie",
        "manquante" => "Manquante",
        "retiree" => "Retirée",
        _ => "État inconnu",
    }
}

pub fn ton_etat_trousse(code: &str) -> TonEtat {
    match code {
        "presente" => TonEtat::Ok,
        "manquante" => TonEtat::Mal,
        "sortie" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

pub fn libelle_conservation(code: &str) -> &'static str {
    match code {
        "froid" => "Conservée au froid",
        "ambiante" => "Conservée à température ambiante",
        _ => "",
    }
}

/// Audiences proposées à la lecture : le serveur refuse celles que la personne n'a pas.
pub fn options_audiences() -> Vec<(String, String)> {
    AUDIENCES
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .chain(std::iter::once((
            "aesh".to_string(),
            libelle_audience("aesh"),
        )))
        .collect()
}

pub fn options_motifs() -> Vec<(String, String)> {
    MOTIFS
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect()
}

/// Options du catalogue (code, libellé), triées par libellé pour la lecture.
pub fn options_catalogue(catalogue: &[EntreeConsigne]) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = catalogue
        .iter()
        .map(|e| (e.code.clone(), e.libelle.clone()))
        .collect();
    v.sort_by(|a, b| a.1.cmp(&b.1));
    v
}

/// Audiences permises pour un code du catalogue (vide si le code est inconnu).
pub fn audiences_permises(catalogue: &[EntreeConsigne], code: &str) -> Vec<String> {
    catalogue
        .iter()
        .find(|e| e.code == code)
        .map(|e| e.audiences.clone())
        .unwrap_or_default()
}

/// « Prénom Nom ».
pub fn nom_complet(prenom: &str, nom: &str) -> String {
    format!("{prenom} {nom}").trim().to_string()
}

pub fn date_courte(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

/// « du 12/09/2026 au 12/12/2026 » ou « depuis le … » sans fin.
pub fn validite(c: &ConsigneSante) -> String {
    match c.au {
        Some(au) => format!("du {} au {}", date_courte(c.du), date_courte(au)),
        None => format!("depuis le {}", date_courte(c.du)),
    }
}

/// Audiences d'une consigne en toutes lettres.
pub fn audiences_texte(c: &ConsigneSante) -> String {
    c.audiences
        .iter()
        .map(|a| libelle_audience(a))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Le cercle de soins peut retirer ce qui est en vigueur (le serveur revérifie) : jamais ce qui l'est déjà plus.
pub fn peut_retirer(c: &ConsigneSante, cercle: bool) -> bool {
    cercle && c.retire_le.is_none()
}

/// Échéance d'une trousse (information du cercle) : `perimee`, `a_renouveler`, `ok` ou `sans_date`.
pub fn echeance_trousse(t: &TrousseConsigne, jour: NaiveDate) -> &'static str {
    match t.peremption {
        None => "sans_date",
        Some(p) if p < jour => "perimee",
        Some(p) if p <= jour + Duration::days(ALERTE_PEREMPTION_JOURS) => "a_renouveler",
        Some(_) => "ok",
    }
}

/// Ligne lue en entier par un lecteur d'écran : l'élève puis ses consignes.
pub fn phrase_ligne(nom: &str, classe: Option<&str>, consignes: &[ConsigneSante]) -> String {
    let c = consignes
        .iter()
        .map(|c| c.libelle.as_str())
        .collect::<Vec<_>>()
        .join(" ; ");
    match classe.filter(|c| !c.is_empty()) {
        Some(cl) => format!("{nom}, {cl} : {c}"),
        None => format!("{nom} : {c}"),
    }
}

/// Ce que le formulaire contient (texte brut des champs).
#[derive(Clone, Debug, Default)]
pub struct Brouillon {
    pub eleve: Option<Uuid>,
    pub code: String,
    /// Codes d'audience cochés.
    pub audiences: Vec<String>,
    pub motif: String,
    /// Vide = aujourd'hui.
    pub du: String,
    pub au: String,
}

pub fn lire_date(texte: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(texte.trim(), "%Y-%m-%d").ok()
}

/// Contrôles avant envoi (messages d'aide ; le serveur reste juge).
pub fn valider_publication(
    b: &Brouillon,
    catalogue: &[EntreeConsigne],
    jour: NaiveDate,
) -> Result<SaisieConsigne, String> {
    let eleve = b.eleve.ok_or("Choisissez l'élève.")?;
    let entree = catalogue
        .iter()
        .find(|e| e.code == b.code)
        .ok_or("Choisissez la consigne dans la liste.")?;
    let audiences: Vec<String> = AUDIENCES
        .iter()
        .filter(|(c, _)| b.audiences.iter().any(|x| x == c))
        .map(|(c, _)| c.to_string())
        .collect();
    if audiences.is_empty() {
        return Err("Choisissez au moins une audience.".into());
    }
    if audiences.iter().any(|a| !entree.audiences.contains(a)) {
        return Err("Une des audiences choisies n'est pas prévue pour cette consigne.".into());
    }
    if !MOTIFS.iter().any(|(c, _)| *c == b.motif) {
        return Err("Choisissez le motif : une consigne sans PAI a toujours un motif.".into());
    }
    let du = if b.du.trim().is_empty() {
        jour
    } else {
        lire_date(&b.du).ok_or("Premier jour illisible.")?
    };
    if du < jour {
        return Err("Une consigne ne se publie pas dans le passé.".into());
    }
    let au =
        lire_date(&b.au).ok_or("Indiquez le dernier jour : une consigne sans PAI a une fin.")?;
    if au < du {
        return Err("Le dernier jour ne précède pas le premier.".into());
    }
    let max = du
        .checked_add_months(Months::new(MANUELLE_MOIS))
        .unwrap_or(du);
    if au > max {
        return Err(format!(
            "Une consigne sans PAI dure {MANUELLE_MOIS} mois au plus (jusqu'au {}). Pour plus longtemps, faites un PAI.",
            date_courte(max)
        ));
    }
    Ok(SaisieConsigne {
        eleve_id: eleve,
        code: b.code.clone(),
        audiences,
        source: "manuelle".to_string(),
        source_ref: None,
        motif_manuelle: Some(b.motif.clone()),
        du: Some(du),
        au: Some(au),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jour() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 11, 10).unwrap()
    }

    fn catalogue() -> Vec<EntreeConsigne> {
        vec![
            EntreeConsigne {
                code: "repas_sans_arachide".into(),
                libelle: "Repas : servir sans arachide".into(),
                audiences: vec![
                    "restauration".into(),
                    "sorties".into(),
                    "internat_nuit".into(),
                ],
            },
            EntreeConsigne {
                code: "ne_pas_courir".into(),
                libelle: "Ne pas le faire courir".into(),
                audiences: vec!["professeurs".into(), "sorties".into()],
            },
        ]
    }

    fn brouillon() -> Brouillon {
        Brouillon {
            eleve: Some(Uuid::from_u128(1)),
            code: "repas_sans_arachide".into(),
            audiences: vec!["restauration".into()],
            motif: "mesure_temporaire".into(),
            du: String::new(),
            au: "2026-12-18".into(),
        }
    }

    fn consigne(retire: bool) -> ConsigneSante {
        ConsigneSante {
            id: Uuid::nil(),
            eleve_id: Uuid::nil(),
            code: "ne_pas_courir".into(),
            libelle: "Ne pas le faire courir".into(),
            audiences: vec!["professeurs".into(), "sorties".into()],
            du: jour(),
            au: Some(NaiveDate::from_ymd_opt(2026, 12, 18).unwrap()),
            source: None,
            motif_manuelle: None,
            retire_le: retire.then(chrono::Utc::now),
        }
    }

    #[test]
    fn publication_valide_envoie_le_motif_et_la_fin() {
        let s = valider_publication(&brouillon(), &catalogue(), jour()).unwrap();
        assert_eq!(s.source, "manuelle");
        assert_eq!(s.source_ref, None);
        assert_eq!(s.motif_manuelle.as_deref(), Some("mesure_temporaire"));
        assert_eq!(s.du, Some(jour()));
        assert_eq!(s.audiences, vec!["restauration".to_string()]);
    }

    #[test]
    fn publication_refuse_une_audience_non_prevue() {
        let mut b = brouillon();
        b.audiences = vec!["professeurs".into()];
        assert!(valider_publication(&b, &catalogue(), jour())
            .unwrap_err()
            .contains("pas prévue"));
        b.audiences.clear();
        assert!(valider_publication(&b, &catalogue(), jour())
            .unwrap_err()
            .contains("au moins une audience"));
    }

    #[test]
    fn publication_exige_motif_et_fin_de_trois_mois_au_plus() {
        let mut b = brouillon();
        b.motif.clear();
        assert!(valider_publication(&b, &catalogue(), jour())
            .unwrap_err()
            .contains("motif"));
        let mut b = brouillon();
        b.au.clear();
        assert!(valider_publication(&b, &catalogue(), jour())
            .unwrap_err()
            .contains("une fin"));
        let mut b = brouillon();
        b.au = "2027-02-10".into();
        assert!(valider_publication(&b, &catalogue(), jour()).is_ok());
        b.au = "2027-02-11".into();
        assert!(valider_publication(&b, &catalogue(), jour())
            .unwrap_err()
            .contains("3 mois au plus"));
    }

    #[test]
    fn publication_refuse_le_passe_et_les_dates_inversees() {
        let mut b = brouillon();
        b.du = "2026-11-09".into();
        assert!(valider_publication(&b, &catalogue(), jour())
            .unwrap_err()
            .contains("passé"));
        let mut b = brouillon();
        b.du = "2026-12-20".into();
        assert!(valider_publication(&b, &catalogue(), jour())
            .unwrap_err()
            .contains("ne précède pas"));
    }

    #[test]
    fn publication_refuse_code_hors_catalogue_et_sans_eleve() {
        let mut b = brouillon();
        b.code = "inconnu".into();
        assert!(valider_publication(&b, &catalogue(), jour()).is_err());
        let mut b = brouillon();
        b.eleve = None;
        assert!(valider_publication(&b, &catalogue(), jour()).is_err());
    }

    #[test]
    fn libelles_et_options() {
        assert_eq!(libelle_audience("aesh"), "AESH : mes élèves du jour");
        assert_eq!(libelle_audience("internat_nuit"), "Internat de nuit");
        assert_eq!(options_audiences().len(), 5);
        assert_eq!(libelle_motif("arrivee_recente"), "Arrivée récente");
        let o = options_catalogue(&catalogue());
        assert_eq!(o[0].0, "ne_pas_courir"); // « Ne pas… » avant « Repas… »
        assert_eq!(
            audiences_permises(&catalogue(), "ne_pas_courir"),
            vec!["professeurs", "sorties"]
        );
        assert!(audiences_permises(&catalogue(), "x").is_empty());
    }

    #[test]
    fn libelles_sans_nom_de_maladie() {
        for (_, l) in AUDIENCES.iter().chain(MOTIFS.iter()) {
            for interdit in ["asthme", "diabète", "épilepsie", "allergie"] {
                assert!(!l.to_lowercase().contains(interdit), "{l}");
            }
        }
    }

    #[test]
    fn retrait_seulement_par_le_cercle_et_en_vigueur() {
        assert!(peut_retirer(&consigne(false), true));
        assert!(!peut_retirer(&consigne(true), true));
        assert!(!peut_retirer(&consigne(false), false));
    }

    #[test]
    fn echeance_des_trousses() {
        let mut t = TrousseConsigne {
            id: Uuid::nil(),
            eleve_id: None,
            lieu: "Infirmerie".into(),
            portee_par_eleve: false,
            conservation: "ambiante".into(),
            etat: "presente".into(),
            peremption: None,
        };
        assert_eq!(echeance_trousse(&t, jour()), "sans_date");
        t.peremption = Some(jour() - Duration::days(1));
        assert_eq!(echeance_trousse(&t, jour()), "perimee");
        t.peremption = Some(jour() + Duration::days(30));
        assert_eq!(echeance_trousse(&t, jour()), "a_renouveler");
        t.peremption = Some(jour() + Duration::days(31));
        assert_eq!(echeance_trousse(&t, jour()), "ok");
    }

    #[test]
    fn validite_et_phrase() {
        let c = consigne(false);
        assert_eq!(validite(&c), "du 10/11/2026 au 18/12/2026");
        let mut sans_fin = consigne(false);
        sans_fin.au = None;
        assert_eq!(validite(&sans_fin), "depuis le 10/11/2026");
        assert_eq!(audiences_texte(&c), "Professeurs, Sorties scolaires");
        let p = phrase_ligne("Léa Martin", Some("4A"), &[c]);
        assert_eq!(p, "Léa Martin, 4A : Ne pas le faire courir");
    }
}
