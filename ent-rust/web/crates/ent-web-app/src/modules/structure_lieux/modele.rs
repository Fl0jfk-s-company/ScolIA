//! Logique de l'écran « Sites, bâtiments et salles » (pure, sans Leptos ni réseau, testée en natif) : saisie d'une
//! salle, modification d'un site, fermeture, import CSV. Le serveur reste l'autorité (rattachements, fermeture refusée
//! tant qu'une salle ou un créneau l'utilise, droits) : l'écran ne refuse que ce qui est manifestement incomplet.

use chrono::NaiveDate;
use ent_types::structure::{
    RapportImportSallesDto, RejetImportDto, SalleDetailDto, SalleSaisieDto, SiteDetailDto,
    SiteModifDto, TYPES_SALLE,
};
use uuid::Uuid;

/// Capacité maximale acceptée par le serveur.
pub const CAPACITE_MAX: i32 = 500;
/// Taille maximale d'un import (octets) : au-delà le serveur refuse le fichier.
pub const IMPORT_OCTETS_MAX: usize = 512 * 1024;
/// Colonnes reconnues par l'import (en-tête obligatoire, `code`, `libelle` et `site` requis).
pub const COLONNES_IMPORT: &str =
    "code;libelle;site;batiment;lieu;etage;type;capacite;equipements;accessible_pmr;reservable";

pub fn libelle_type(code: &str) -> &'static str {
    match code {
        "banalisee" => "Salle banalisée",
        "laboratoire" => "Laboratoire",
        "informatique" => "Salle informatique",
        "gymnase" => "Gymnase",
        "atelier" => "Atelier",
        "cdi" => "CDI",
        "musique" => "Salle de musique",
        "arts" => "Salle d'arts",
        "amphitheatre" => "Amphithéâtre",
        "exterieur" => "Espace extérieur",
        "autre" => "Autre",
        _ => "Type inconnu",
    }
}

/// Types proposés (valeur, libellé), dans l'ordre du serveur.
pub fn options_types() -> Vec<(String, String)> {
    TYPES_SALLE
        .iter()
        .map(|t| ((*t).to_string(), libelle_type(t).to_string()))
        .collect()
}

/// Choix « inconnu / oui / non » d'un champ facultatif : (valeur, libellé).
pub fn options_tri_etat(libelle_vide: &str) -> Vec<(String, String)> {
    vec![
        (String::new(), libelle_vide.to_string()),
        ("oui".to_string(), "Oui".to_string()),
        ("non".to_string(), "Non".to_string()),
    ]
}

fn tri_etat(texte: &str) -> Option<bool> {
    match texte {
        "oui" => Some(true),
        "non" => Some(false),
        _ => None,
    }
}

fn texte_tri_etat(v: Option<bool>) -> String {
    match v {
        Some(true) => "oui",
        Some(false) => "non",
        None => "",
    }
    .to_string()
}

/// Champs du formulaire d'une salle, tels que l'écran les lit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FormSalle {
    pub code: String,
    pub libelle: String,
    pub site: String,
    pub batiment: String,
    pub etage: String,
    pub type_salle: String,
    pub capacite: String,
    /// Équipements séparés par des virgules.
    pub equipements: String,
    pub pmr: String,
    pub reservable: String,
}

impl FormSalle {
    pub fn vierge() -> Self {
        Self {
            type_salle: "banalisee".into(),
            ..Self::default()
        }
    }

    pub fn depuis(s: &SalleDetailDto) -> Self {
        Self {
            code: s.code.clone(),
            libelle: s.libelle.clone(),
            site: s.site_id.map(|i| i.to_string()).unwrap_or_default(),
            batiment: s.batiment_id.map(|i| i.to_string()).unwrap_or_default(),
            etage: s.etage.clone().unwrap_or_default(),
            type_salle: s.type_salle.clone(),
            capacite: s.capacite.map(|c| c.to_string()).unwrap_or_default(),
            equipements: s.equipements.join(", "),
            pmr: texte_tri_etat(s.accessible_pmr),
            reservable: texte_tri_etat(Some(s.reservable)),
        }
    }
}

fn facultatif(t: &str) -> Option<String> {
    let t = t.trim();
    (!t.is_empty()).then(|| t.to_string())
}

/// Équipements : séparés par des virgules, sans doublon (casse ignorée), 60 caractères et 40 éléments au plus.
pub fn lire_equipements(texte: &str) -> Result<Vec<String>, String> {
    let mut v: Vec<String> = Vec::new();
    for e in texte.split(',').map(str::trim).filter(|e| !e.is_empty()) {
        if e.chars().count() > 60 {
            return Err("Un équipement ne peut pas dépasser 60 caractères.".into());
        }
        if !v.iter().any(|x| x.to_lowercase() == e.to_lowercase()) {
            v.push(e.to_string());
        }
    }
    if v.len() > 40 {
        return Err("Au plus 40 équipements par salle.".into());
    }
    Ok(v)
}

/// Saisie envoyée au serveur. `lieu_id` est repris de la salle modifiée : un lieu extérieur n'accueille que des
/// salles de type « exterieur », et la modification remplace la salle entière (le lien ne doit pas être perdu).
pub fn saisie_salle(f: &FormSalle, lieu_id: Option<Uuid>) -> Result<SalleSaisieDto, String> {
    let code = f.code.trim();
    let libelle = f.libelle.trim();
    if code.is_empty() || libelle.is_empty() {
        return Err("Indiquez le code et le libellé de la salle.".into());
    }
    if code.chars().count() > 32 {
        return Err("Le code ne peut pas dépasser 32 caractères.".into());
    }
    if libelle.chars().count() > 120 {
        return Err("Le libellé ne peut pas dépasser 120 caractères.".into());
    }
    let site_id = Uuid::parse_str(f.site.trim())
        .map_err(|_| "Choisissez le site de la salle.".to_string())?;
    let batiment_id = match f.batiment.trim() {
        "" => None,
        b => Some(Uuid::parse_str(b).map_err(|_| "Bâtiment inconnu.".to_string())?),
    };
    if !TYPES_SALLE.contains(&f.type_salle.as_str()) {
        return Err("Choisissez un type de salle.".into());
    }
    if lieu_id.is_some() && f.type_salle != "exterieur" {
        return Err("Une salle d'un lieu extérieur reste de type « espace extérieur ».".into());
    }
    let capacite = match f.capacite.trim() {
        "" => None,
        c => {
            let n: i32 = c
                .parse()
                .map_err(|_| "La capacité doit être un nombre entier.".to_string())?;
            if !(0..=CAPACITE_MAX).contains(&n) {
                return Err(format!(
                    "La capacité doit être comprise entre 0 et {CAPACITE_MAX}."
                ));
            }
            Some(n)
        }
    };
    if f.etage.trim().chars().count() > 20 {
        return Err("L'étage ne peut pas dépasser 20 caractères.".into());
    }
    Ok(SalleSaisieDto {
        code: code.to_string(),
        libelle: libelle.to_string(),
        site_id,
        batiment_id,
        lieu_id,
        etage: facultatif(&f.etage),
        type_salle: f.type_salle.clone(),
        capacite,
        equipements: lire_equipements(&f.equipements)?,
        accessible_pmr: tri_etat(&f.pmr),
        reservable: tri_etat(&f.reservable),
    })
}

/// Phrase lue par un lecteur d'écran pour une ligne de salle.
pub fn phrase_salle(s: &SalleDetailDto) -> String {
    let mut p = vec![format!(
        "{}, {}",
        s.libelle,
        libelle_type(&s.type_salle).to_lowercase()
    )];
    if let Some(c) = s.capacite {
        p.push(format!("{c} places"));
    }
    match (&s.site_code, &s.batiment_code) {
        (Some(site), Some(bat)) => p.push(format!("site {site}, bâtiment {bat}")),
        (Some(site), None) => p.push(format!("site {site}")),
        _ => p.push("sans site".to_string()),
    }
    if s.ferme_le.is_some() {
        p.push("fermée".to_string());
    }
    p.join(", ")
}

/// Rattachement affiché : « Collège · B · étage 2 », ou « Sans site » pour une salle historique.
pub fn emplacement(s: &SalleDetailDto) -> String {
    let mut p = Vec::new();
    p.push(
        s.site_code
            .clone()
            .unwrap_or_else(|| "Sans site".to_string()),
    );
    if let Some(b) = &s.batiment_code {
        p.push(b.clone());
    }
    if let Some(l) = &s.lieu_code {
        p.push(format!("lieu {l}"));
    }
    if let Some(e) = &s.etage {
        p.push(format!("étage {e}"));
    }
    p.join(" · ")
}

/// Accessibilité PMR : le serveur peut ne pas la connaître.
pub fn libelle_pmr(v: Option<bool>) -> &'static str {
    match v {
        Some(true) => "Accessible PMR",
        Some(false) => "Non accessible PMR",
        None => "Accessibilité non renseignée",
    }
}

/// Sites ouverts proposés pour une salle (valeur, libellé).
/// Le site courant d'une salle modifiée reste proposé même fermé : le serveur tolère un rattachement inchangé.
pub fn options_sites(sites: &[SiteDetailDto], courant: &str) -> Vec<(String, String)> {
    let mut v = vec![(String::new(), "Choisir un site…".to_string())];
    v.extend(
        sites
            .iter()
            .filter(|s| s.ferme_le.is_none() || s.id.to_string() == courant)
            .map(|s| (s.id.to_string(), format!("{} ({})", s.libelle, s.code))),
    );
    v
}

/// Tous les sites, pour filtrer la liste des salles.
pub fn options_filtre_sites(sites: &[SiteDetailDto]) -> Vec<(String, String)> {
    let mut v = vec![(String::new(), "Tous les sites".to_string())];
    v.extend(
        sites
            .iter()
            .map(|s| (s.id.to_string(), format!("{} ({})", s.libelle, s.code))),
    );
    v
}

/// Fermer un site : le serveur le refuse tant qu'une salle est ouverte ; l'écran le dit d'avance.
pub fn fermeture_site_possible(s: &SiteDetailDto) -> Result<(), String> {
    if s.ferme_le.is_some() {
        return Err("Ce site est déjà fermé.".into());
    }
    if s.nb_salles_ouvertes > 0 {
        return Err(format!(
            "{} {} ouverte{} : fermez-les ou déplacez-les avant de fermer le site.",
            s.nb_salles_ouvertes,
            if s.nb_salles_ouvertes > 1 {
                "salles"
            } else {
                "salle"
            },
            if s.nb_salles_ouvertes > 1 { "s" } else { "" }
        ));
    }
    Ok(())
}

/// Date de fermeture saisie : obligatoire.
pub fn date_fermeture(texte: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(texte.trim(), "%Y-%m-%d")
        .map_err(|_| "Indiquez la date de fermeture.".to_string())
}

/// Champs d'un site modifiables à l'écran.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FormSite {
    pub libelle: String,
    pub adresse: String,
    pub uai: String,
}

impl FormSite {
    pub fn depuis(s: &SiteDetailDto) -> Self {
        Self {
            libelle: s.libelle.clone(),
            adresse: s.adresse.clone().unwrap_or_default(),
            uai: s.uai.clone().unwrap_or_default(),
        }
    }
}

/// Ne renvoie que les champs changés (un champ absent est conservé côté serveur, une chaîne vide l'efface) ;
/// `None` si rien n'a changé.
pub fn modification_site(
    avant: &SiteDetailDto,
    f: &FormSite,
) -> Result<Option<SiteModifDto>, String> {
    let libelle = f.libelle.trim();
    if libelle.is_empty() {
        return Err("Le libellé du site est obligatoire.".into());
    }
    let uai = f.uai.trim().to_uppercase();
    if !uai.is_empty() && !(uai.len() == 8 && uai.chars().all(|c| c.is_ascii_alphanumeric())) {
        return Err("Un numéro UAI compte 8 caractères : 7 chiffres et une lettre.".into());
    }
    let adresse = f.adresse.trim();
    let mut m = SiteModifDto::default();
    if libelle != avant.libelle {
        m.libelle = Some(libelle.to_string());
    }
    if adresse != avant.adresse.as_deref().unwrap_or("") {
        m.adresse = Some(adresse.to_string());
    }
    if uai != avant.uai.as_deref().unwrap_or("") {
        m.uai = Some(uai);
    }
    Ok((m != SiteModifDto::default()).then_some(m))
}

/// Contrôle local d'un import avant l'envoi.
pub fn controler_import(csv: &str) -> Result<(), String> {
    if csv.trim().is_empty() {
        return Err("Collez le contenu du fichier CSV, en-tête compris.".into());
    }
    if csv.len() > IMPORT_OCTETS_MAX {
        return Err("Le fichier dépasse 512 Ko : découpez-le.".into());
    }
    Ok(())
}

/// Compte rendu d'un import ou de son aperçu.
pub fn phrase_rapport(r: &RapportImportSallesDto) -> String {
    let debut = if r.apercu {
        "Aperçu (rien n'est écrit)"
    } else {
        "Import terminé"
    };
    format!(
        "{debut} : {} ligne{}, {} à créer, {} à modifier, {} inchangée{}, {} rejet{}.",
        r.lignes,
        pluriel(r.lignes),
        r.creees,
        r.modifiees,
        r.inchangees,
        pluriel(r.inchangees),
        r.rejets.len(),
        pluriel(r.rejets.len())
    )
}

fn pluriel(n: usize) -> &'static str {
    if n > 1 {
        "s"
    } else {
        ""
    }
}

pub fn phrase_rejet(r: &RejetImportDto) -> String {
    match &r.code {
        Some(c) => format!("Ligne {} ({c}) : {}", r.ligne, r.raison),
        None => format!("Ligne {} : {}", r.ligne, r.raison),
    }
}

/// L'import réel n'est proposé qu'après un aperçu sans rejet de ce même texte.
pub fn import_possible(
    apercu: Option<&RapportImportSallesDto>,
    texte_apercu: &str,
    texte: &str,
) -> bool {
    apercu.is_some_and(|a| a.apercu && a.rejets.is_empty() && texte_apercu == texte)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn salle() -> SalleDetailDto {
        SalleDetailDto {
            id: Uuid::from_u128(1),
            code: "A101".into(),
            libelle: "Salle 101".into(),
            site_id: Some(Uuid::from_u128(10)),
            site_code: Some("COL".into()),
            batiment_id: None,
            batiment_code: None,
            lieu_id: None,
            lieu_code: None,
            etage: Some("1".into()),
            type_salle: "laboratoire".into(),
            capacite: Some(24),
            equipements: vec!["Hotte".into(), "Projecteur".into()],
            accessible_pmr: None,
            reservable: true,
            actif: true,
            ferme_le: None,
            sans_site: false,
        }
    }

    fn site(ouvertes: i64) -> SiteDetailDto {
        SiteDetailDto {
            id: Uuid::from_u128(10),
            code: "COL".into(),
            libelle: "Collège".into(),
            adresse: Some("1 rue des Écoles".into()),
            uai: Some("0761234A".into()),
            degres: vec![],
            couleur: None,
            fuseau_horaire: None,
            actif: true,
            ferme_le: None,
            nb_salles_ouvertes: ouvertes,
        }
    }

    #[test]
    fn modifier_une_salle_renvoie_ce_qui_a_ete_lu() {
        let s = salle();
        let f = FormSalle::depuis(&s);
        let saisie = saisie_salle(&f, None).unwrap();
        assert_eq!(saisie.code, "A101");
        assert_eq!(saisie.capacite, Some(24));
        assert_eq!(saisie.equipements, vec!["Hotte", "Projecteur"]);
        assert_eq!(saisie.accessible_pmr, None);
        assert_eq!(saisie.reservable, Some(true));
        assert_eq!(saisie.site_id, Uuid::from_u128(10));
    }

    #[test]
    fn la_saisie_d_une_salle_est_controlee() {
        let mut f = FormSalle::vierge();
        assert!(saisie_salle(&f, None).is_err());
        f.code = " B2 ".into();
        f.libelle = "Salle B2".into();
        assert!(saisie_salle(&f, None).unwrap_err().contains("site"));
        f.site = Uuid::from_u128(10).to_string();
        assert_eq!(saisie_salle(&f, None).unwrap().code, "B2");
        f.capacite = "501".into();
        assert!(saisie_salle(&f, None).is_err());
        f.capacite = "vingt".into();
        assert!(saisie_salle(&f, None).is_err());
        f.capacite = "0".into();
        assert_eq!(saisie_salle(&f, None).unwrap().capacite, Some(0));
        f.type_salle = "inventé".into();
        assert!(saisie_salle(&f, None).is_err());
    }

    #[test]
    fn un_lieu_exterieur_garde_son_type() {
        let mut f = FormSalle::vierge();
        f.code = "TERRAIN".into();
        f.libelle = "Terrain".into();
        f.site = Uuid::from_u128(10).to_string();
        let lieu = Some(Uuid::from_u128(5));
        assert!(saisie_salle(&f, lieu).is_err());
        f.type_salle = "exterieur".into();
        assert_eq!(saisie_salle(&f, lieu).unwrap().lieu_id, lieu);
    }

    #[test]
    fn les_equipements_sont_dedoublonnes_et_bornes() {
        assert_eq!(
            lire_equipements("TNI, tni , Hotte,,").unwrap(),
            vec!["TNI", "Hotte"]
        );
        assert!(lire_equipements(&"x".repeat(61)).is_err());
        let beaucoup: Vec<String> = (0..41).map(|i| format!("e{i}")).collect();
        assert!(lire_equipements(&beaucoup.join(",")).is_err());
    }

    #[test]
    fn fermer_un_site_avec_des_salles_ouvertes_est_dit_d_avance() {
        assert!(fermeture_site_possible(&site(0)).is_ok());
        let e = fermeture_site_possible(&site(1)).unwrap_err();
        assert!(e.starts_with("1 salle ouverte"));
        assert!(fermeture_site_possible(&site(3))
            .unwrap_err()
            .starts_with("3 salles ouvertes"));
        let mut s = site(0);
        s.ferme_le = NaiveDate::from_ymd_opt(2026, 7, 4);
        assert!(fermeture_site_possible(&s).is_err());
        assert!(date_fermeture("").is_err());
        assert!(date_fermeture("2026-07-04").is_ok());
    }

    #[test]
    fn modifier_un_site_n_envoie_que_ce_qui_change() {
        let s = site(0);
        let mut f = FormSite::depuis(&s);
        assert_eq!(modification_site(&s, &f).unwrap(), None);
        f.adresse = String::new();
        let m = modification_site(&s, &f).unwrap().unwrap();
        // Une chaîne vide efface l'adresse ; le reste est conservé (absent).
        assert_eq!(m.adresse.as_deref(), Some(""));
        assert_eq!(m.libelle, None);
        assert_eq!(m.uai, None);
        f.libelle = "  ".into();
        assert!(modification_site(&s, &f).is_err());
        f.libelle = "Collège Jean Moulin".into();
        f.uai = "123".into();
        assert!(modification_site(&s, &f).is_err());
        f.uai = "0761234a".into();
        let m = modification_site(&s, &f).unwrap().unwrap();
        assert_eq!(m.uai, None, "la casse seule ne change pas l'UAI");
        assert_eq!(m.libelle.as_deref(), Some("Collège Jean Moulin"));
    }

    #[test]
    fn l_import_reel_exige_un_apercu_propre_du_meme_texte() {
        let propre = RapportImportSallesDto {
            apercu: true,
            lignes: 2,
            creees: 2,
            modifiees: 0,
            inchangees: 0,
            rejets: vec![],
        };
        let mut avec_rejet = propre.clone();
        avec_rejet.rejets.push(RejetImportDto {
            ligne: 3,
            code: Some("X".into()),
            raison: "site inconnu".into(),
        });
        assert!(import_possible(Some(&propre), "a", "a"));
        assert!(
            !import_possible(Some(&propre), "a", "b"),
            "texte modifié depuis l'aperçu"
        );
        assert!(!import_possible(Some(&avec_rejet), "a", "a"));
        assert!(!import_possible(None, "a", "a"));
        let mut fait = propre.clone();
        fait.apercu = false;
        assert!(!import_possible(Some(&fait), "a", "a"));
        assert!(phrase_rapport(&propre).starts_with("Aperçu (rien n'est écrit)"));
        assert!(phrase_rejet(&avec_rejet.rejets[0]).contains("(X)"));
        assert!(controler_import("  ").is_err());
        assert!(controler_import(&"x".repeat(IMPORT_OCTETS_MAX + 1)).is_err());
    }

    #[test]
    fn une_salle_historique_sans_site_est_dite() {
        let mut s = salle();
        s.site_id = None;
        s.site_code = None;
        s.sans_site = true;
        assert!(emplacement(&s).starts_with("Sans site"));
        assert!(phrase_salle(&s).contains("sans site"));
        s.ferme_le = NaiveDate::from_ymd_opt(2026, 7, 4);
        assert!(phrase_salle(&s).ends_with("fermée"));
        assert_eq!(libelle_pmr(None), "Accessibilité non renseignée");
    }

    #[test]
    fn les_sites_fermes_ne_sont_plus_proposes_pour_une_salle() {
        let mut ferme = site(0);
        ferme.id = Uuid::from_u128(11);
        ferme.ferme_le = NaiveDate::from_ymd_opt(2026, 7, 4);
        let tous = [site(0), ferme];
        assert_eq!(options_sites(&tous, "").len(), 2);
        assert_eq!(
            options_sites(&tous, &Uuid::from_u128(11).to_string()).len(),
            3
        );
        assert_eq!(options_filtre_sites(&tous).len(), 3);
        assert_eq!(options_types().len(), TYPES_SALLE.len());
    }
}
