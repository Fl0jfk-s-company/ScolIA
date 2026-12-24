//! Logique de l'écran « Publication de l'emploi du temps » (pure, sans Leptos ni réseau, testée en natif) : état
//! lisible d'une version, actions proposées, saisie de la publication, libellés des contrôles et de l'aperçu.
//! Le serveur reste l'autorité (contrôles, date d'effet « demain au plus tôt », droits) : l'écran ne calcule rien
//! de métier et ne fait que refuser une saisie manifestement incomplète avant l'envoi.

use chrono::NaiveDate;
use ent_types::edt_t5::{
    ApercuPublicationDto, CmdPublierDto, ControleEdtDto, DifferenceCoursDto,
    DifferencesVersionsDto, FaitPublicationDto, PositionLisibleDto, ResultatPublicationDto,
    VersionHistoriqueDto,
};
use ent_web_ui::TonEtat;

use crate::noyau::temps::{date_longue, heure_courte, nom_jour};

/// Longueur maximale du motif d'un effet le jour même (le serveur refuse au-delà).
pub const MOTIF_MAX: usize = 300;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EtatVersion {
    /// Pas encore annoncée : on peut la contrôler et la publier.
    Brouillon,
    /// Annoncée aux personnels, pas encore diffusée aux familles.
    Annoncee,
    /// Publiée : c'est ce que voient les élèves, les familles et les professeurs.
    EnVigueur,
    Remplacee,
    Retiree,
    Inconnu,
}

pub fn etat_version(v: &VersionHistoriqueDto) -> EtatVersion {
    match v.etat.as_str() {
        "brouillon" if v.annoncee_le.is_some() => EtatVersion::Annoncee,
        "brouillon" => EtatVersion::Brouillon,
        "publiee" => EtatVersion::EnVigueur,
        "remplacee" => EtatVersion::Remplacee,
        "archivee" => EtatVersion::Retiree,
        _ => EtatVersion::Inconnu,
    }
}

pub fn libelle_etat(e: EtatVersion) -> &'static str {
    match e {
        EtatVersion::Brouillon => "Brouillon",
        EtatVersion::Annoncee => "Annoncée aux personnels",
        EtatVersion::EnVigueur => "En vigueur",
        EtatVersion::Remplacee => "Remplacée",
        EtatVersion::Retiree => "Retirée",
        EtatVersion::Inconnu => "État inconnu",
    }
}

pub fn ton_etat(e: EtatVersion) -> TonEtat {
    match e {
        EtatVersion::EnVigueur => TonEtat::Ok,
        EtatVersion::Annoncee => TonEtat::Info,
        EtatVersion::Brouillon => TonEtat::Avertissement,
        EtatVersion::Remplacee | EtatVersion::Retiree | EtatVersion::Inconnu => TonEtat::Neutre,
    }
}

pub fn libelle_nature(nature: &str) -> &'static str {
    match nature {
        "base" => "Emploi du temps de base",
        "temporaire" => "Version temporaire",
        _ => "Version",
    }
}

/// Ce que l'écran propose pour une version. Le serveur refuse ce que le rôle n'a pas le droit de faire.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ActionsVersion {
    pub controler: bool,
    pub publier: bool,
    pub diffuser: bool,
    pub retirer_annonce: bool,
    pub revenir: bool,
}

/// Le retour en arrière ne vaut que pour une version de base qui en a remplacé une autre.
pub fn retour_possible(v: &VersionHistoriqueDto) -> bool {
    v.nature == "base" && v.remplace_version_id.is_some()
}

pub fn actions(e: EtatVersion) -> ActionsVersion {
    match e {
        EtatVersion::Brouillon => ActionsVersion {
            controler: true,
            publier: true,
            ..Default::default()
        },
        EtatVersion::Annoncee => ActionsVersion {
            controler: true,
            diffuser: true,
            retirer_annonce: true,
            ..Default::default()
        },
        EtatVersion::EnVigueur => ActionsVersion {
            revenir: true,
            ..Default::default()
        },
        EtatVersion::Remplacee | EtatVersion::Retiree | EtatVersion::Inconnu => {
            ActionsVersion::default()
        }
    }
}

/// Libellé d'un contrôle (codes fermés du serveur) ; un code inconnu est affiché tel quel, sans l'inventer.
pub fn libelle_controle(code: &str) -> String {
    match code {
        "version_vide" => "La version ne contient aucun placement.",
        "date_hors_annee" => "La date d'effet sort de l'année scolaire.",
        "temporaire_sans_plage" => "Une version temporaire doit avoir une date de fin.",
        "temporaire_sans_base_publiee" => {
            "Une version temporaire a besoin d'un emploi du temps de base publié."
        }
        "precede_une_version_publiee" => "La date d'effet précède une version déjà publiée.",
        "trou_entre_versions" => "Un trou sépare cette version de la précédente.",
        "conflit_cours" => "Deux placements du même cours se chevauchent.",
        "conflit_intervenant" => "Un intervenant est placé sur deux cours en même temps.",
        "conflit_lieu" => "Un lieu est occupé par deux cours en même temps.",
        "conflit_eleve" => "Un élève est placé sur deux cours en même temps.",
        "placement_sans_creneau_de_grille" => {
            "Un placement ne correspond à aucun créneau de la grille."
        }
        "cours_sans_classe" => "Un cours n'est rattaché à aucune classe.",
        "cours_vacant" => "Un cours n'a aucun intervenant.",
        "heures_differentes_du_volume" => "Les heures placées diffèrent du volume prévu du cours.",
        autre => return autre.replace('_', " "),
    }
    .to_string()
}

/// « Un contrôle (3 placements) » : libellé et nombre, sans aucun nom de personne.
pub fn phrase_controle(c: &ControleEdtDto) -> String {
    let libelle = libelle_controle(&c.code);
    if c.nombre > 1 {
        format!("{libelle} ({} concernés)", c.nombre)
    } else {
        libelle
    }
}

/// Date lue dans un champ `date` ; vide = pas de date.
pub fn date_facultative(texte: &str) -> Result<Option<NaiveDate>, String> {
    let t = texte.trim();
    if t.is_empty() {
        return Ok(None);
    }
    NaiveDate::parse_from_str(t, "%Y-%m-%d")
        .map(Some)
        .map_err(|_| "Date illisible : utilisez le sélecteur de date.".to_string())
}

/// Saisie d'une publication, telle que l'écran la lit.
#[derive(Clone, Debug, Default)]
pub struct SaisiePublication {
    pub a_partir_du: String,
    pub au: String,
    /// `None` : réglage de l'établissement.
    pub deux_temps: Option<bool>,
    pub provisoire: bool,
    pub temporaire: bool,
    pub forcer: bool,
    pub motif: String,
}

/// Fenêtre (début, fin) d'un contrôle ou d'un aperçu.
pub fn fenetre(s: &SaisiePublication) -> Result<(Option<NaiveDate>, Option<NaiveDate>), String> {
    let debut = date_facultative(&s.a_partir_du)?;
    let fin = date_facultative(&s.au)?;
    if let (Some(d), Some(f)) = (debut, fin) {
        if f < d {
            return Err("La date de fin doit suivre la date de début.".into());
        }
    }
    Ok((debut, fin))
}

/// Commande de publication ; le serveur décide de la date d'effet réelle et des contrôles.
pub fn commande(s: &SaisiePublication) -> Result<CmdPublierDto, String> {
    let (debut, fin) = fenetre(s)?;
    if s.temporaire && fin.is_none() {
        return Err("Une version temporaire demande une date de fin.".into());
    }
    let motif = s.motif.trim();
    if s.forcer {
        if motif.is_empty() {
            return Err("Indiquez le motif d'un effet le jour même.".into());
        }
        if motif.chars().count() > MOTIF_MAX {
            return Err(format!(
                "Le motif ne peut pas dépasser {MOTIF_MAX} caractères."
            ));
        }
    }
    Ok(CmdPublierDto {
        a_partir_du: debut,
        au: fin,
        deux_temps: s.deux_temps,
        provisoire: s.provisoire,
        forcer_effet_immediat: s.forcer.then(|| motif.to_string()),
        ..Default::default()
    })
}

/// Chiffres de l'aperçu, dans l'ordre de lecture (libellé, valeur).
pub fn lignes_apercu(a: &ApercuPublicationDto) -> Vec<(&'static str, i64)> {
    vec![
        ("Séances créées", a.seances_creees),
        ("Séances retirées", a.seances_retirees),
        ("Séances modifiées", a.seances_modifiees),
        ("Séances inchangées", a.seances_conservees),
        ("Cours touchés", a.cours_touches),
        ("Classes touchées", a.classes_touchees),
        ("Intervenants touchés", a.intervenants_touches),
        (
            "Modifications ponctuelles conservées",
            a.modifications_conservees,
        ),
        (
            "Modifications ponctuelles à revoir",
            a.modifications_a_revoir,
        ),
        ("Messages aux personnels", a.notifications_personnels),
        ("Messages aux familles et élèves", a.notifications_familles),
    ]
}

/// Date d'effet réelle, avec la mention d'un report à demain.
pub fn phrase_effet(a: &ApercuPublicationDto) -> String {
    let jour = date_longue(a.effet_reel).to_lowercase();
    if a.decalee {
        format!("Prise d'effet le {jour} : la publication ne peut pas jouer le jour même, elle est reportée au lendemain.")
    } else {
        format!("Prise d'effet le {jour}.")
    }
}

/// Compte rendu d'une publication ou d'un retour en arrière.
pub fn phrase_resultat(r: &ResultatPublicationDto) -> String {
    if r.deja_fait {
        return "Déjà fait : rien n'a changé.".to_string();
    }
    let effet = r
        .effet
        .map(|d| format!(" Prise d'effet le {}.", date_longue(d).to_lowercase()))
        .unwrap_or_default();
    if r.diffusee {
        format!("Version publiée : élèves, familles et professeurs la voient.{effet}")
    } else if r.applique {
        format!("Version annoncée aux personnels ; la diffusion aux familles suivra.{effet}")
    } else {
        "Aucun changement.".to_string()
    }
}

/// Phrase d'un fait de l'historique : « Diffusée aux familles le … ».
pub fn phrase_fait(f: &FaitPublicationDto) -> String {
    match f.fait.as_str() {
        "annoncee" => "Annoncée aux personnels",
        "diffusee" => "Diffusée aux familles",
        "annonce_retiree" => "Annonce retirée",
        "diffusion_reglee" => "Date de diffusion réglée",
        "retour_arriere" => "Retour à la version précédente",
        "copie_retour" => "Copie de la version précédente publiée",
        autre => return autre.replace('_', " "),
    }
    .to_string()
}

/// « Du mardi 1er septembre au vendredi 4 juillet » ; une version sans date n'a pas encore d'effet.
pub fn phrase_validite(v: &VersionHistoriqueDto) -> String {
    match (v.valable_du, v.valable_au) {
        (Some(d), Some(f)) => format!(
            "Du {} au {}",
            date_longue(d).to_lowercase(),
            date_longue(f).to_lowercase()
        ),
        (Some(d), None) => format!("À partir du {}", date_longue(d).to_lowercase()),
        _ => "Pas encore de date d'effet".to_string(),
    }
}

/// Versions comparables : l'état « brouillon » ou plus ; ordre : la plus récente d'abord (le serveur trie déjà).
pub fn options_versions(versions: &[VersionHistoriqueDto]) -> Vec<(String, String)> {
    versions
        .iter()
        .map(|v| {
            (
                v.id.to_string(),
                format!(
                    "{} ({})",
                    v.libelle,
                    libelle_etat(etat_version(v)).to_lowercase()
                ),
            )
        })
        .collect()
}

/// Comparaison de deux versions : refusée si c'est la même.
pub fn comparaison_valide(de: &str, vers: &str) -> Result<(uuid::Uuid, uuid::Uuid), String> {
    let (Ok(a), Ok(b)) = (uuid::Uuid::parse_str(de), uuid::Uuid::parse_str(vers)) else {
        return Err("Choisissez deux versions.".into());
    };
    if a == b {
        return Err("Choisissez deux versions différentes.".into());
    }
    Ok((a, b))
}

/// « Lundi 08:00–09:00, semaine A » (la semaine n'est dite que si elle n'est pas « toutes »).
pub fn phrase_position(p: &PositionLisibleDto) -> String {
    let jour = match p.jour_semaine {
        1 => nom_jour(chrono::Weekday::Mon),
        2 => nom_jour(chrono::Weekday::Tue),
        3 => nom_jour(chrono::Weekday::Wed),
        4 => nom_jour(chrono::Weekday::Thu),
        5 => nom_jour(chrono::Weekday::Fri),
        6 => nom_jour(chrono::Weekday::Sat),
        _ => nom_jour(chrono::Weekday::Sun),
    };
    let debut = p.debut.format("%H:%M").to_string();
    let fin = p.fin.format("%H:%M").to_string();
    let semaine = if p.semaine_type == "toutes" {
        String::new()
    } else {
        format!(", semaine {}", p.semaine_type)
    };
    format!(
        "{} {}–{}{semaine}",
        capitaliser(jour),
        heure_courte(&debut),
        heure_courte(&fin)
    )
}

fn capitaliser(t: &str) -> String {
    let mut c = t.chars();
    match c.next() {
        Some(p) => p.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// Positions d'un cours, séparées par « ; » ; « aucune » si vide.
pub fn phrase_positions(p: &[PositionLisibleDto]) -> String {
    if p.is_empty() {
        "aucune".to_string()
    } else {
        p.iter()
            .map(phrase_position)
            .collect::<Vec<_>>()
            .join(" ; ")
    }
}

/// Intitulé d'un cours dans la comparaison : libellé et classe.
pub fn intitule_cours(c: &DifferenceCoursDto) -> String {
    match c.classe.as_deref() {
        Some(classe) if !classe.is_empty() => format!("{} — {classe}", c.libelle),
        _ => c.libelle.clone(),
    }
}

/// Phrase de synthèse d'une comparaison.
pub fn resume_difference(d: &DifferencesVersionsDto) -> String {
    format!(
        "{} cours ajoutés, {} retirés, {} modifiés, {} inchangés.",
        d.ajoutes.len(),
        d.retires.len(),
        d.modifies.len(),
        d.inchanges
    )
}

/// Rien ne change entre les deux versions.
pub fn difference_vide(d: &DifferencesVersionsDto) -> bool {
    d.ajoutes.is_empty() && d.retires.is_empty() && d.modifies.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{DateTime, NaiveTime, Utc};
    use uuid::Uuid;

    fn version(etat: &str, annoncee: bool) -> VersionHistoriqueDto {
        VersionHistoriqueDto {
            id: Uuid::nil(),
            libelle: "Rentrée".into(),
            nature: "base".into(),
            etat: etat.into(),
            valable_du: None,
            valable_au: None,
            provisoire: false,
            annoncee_le: annoncee.then(|| DateTime::<Utc>::from_timestamp(0, 0).unwrap()),
            diffusion_familles_le: None,
            publiee_le: None,
            remplace_version_id: None,
            copie_de_version_id: None,
            faits: vec![],
        }
    }

    #[test]
    fn un_brouillon_annonce_n_est_plus_un_brouillon() {
        assert_eq!(
            etat_version(&version("brouillon", false)),
            EtatVersion::Brouillon
        );
        assert_eq!(
            etat_version(&version("brouillon", true)),
            EtatVersion::Annoncee
        );
        assert_eq!(
            etat_version(&version("publiee", true)),
            EtatVersion::EnVigueur
        );
        assert_eq!(
            etat_version(&version("archivee", false)),
            EtatVersion::Retiree
        );
        assert_eq!(
            etat_version(&version("nouveau", false)),
            EtatVersion::Inconnu
        );
    }

    #[test]
    fn le_retour_en_arriere_exige_une_base_qui_en_remplace_une() {
        let mut v = version("publiee", true);
        assert!(!retour_possible(&v));
        v.remplace_version_id = Some(Uuid::from_u128(3));
        assert!(retour_possible(&v));
        v.nature = "temporaire".into();
        assert!(!retour_possible(&v));
    }

    #[test]
    fn les_actions_suivent_l_etat() {
        let b = actions(EtatVersion::Brouillon);
        assert!(b.publier && b.controler && !b.diffuser && !b.revenir);
        let a = actions(EtatVersion::Annoncee);
        assert!(a.diffuser && a.retirer_annonce && !a.publier);
        let e = actions(EtatVersion::EnVigueur);
        assert!(e.revenir && !e.publier && !e.diffuser);
        for etat in [
            EtatVersion::Remplacee,
            EtatVersion::Retiree,
            EtatVersion::Inconnu,
        ] {
            assert_eq!(actions(etat), ActionsVersion::default());
        }
    }

    #[test]
    fn un_code_de_controle_inconnu_est_dit_sans_etre_invente() {
        assert_eq!(
            libelle_controle("cours_vacant"),
            "Un cours n'a aucun intervenant."
        );
        assert_eq!(libelle_controle("code_nouveau"), "code nouveau");
        let c = ControleEdtDto {
            code: "conflit_lieu".into(),
            nombre: 3,
            cours: vec![],
            placements: vec![],
        };
        assert!(phrase_controle(&c).ends_with("(3 concernés)"));
    }

    #[test]
    fn la_saisie_est_controlee_avant_l_envoi() {
        let mut s = SaisiePublication::default();
        assert!(commande(&s).is_ok());
        s.a_partir_du = "n'importe quoi".into();
        assert!(commande(&s).is_err());
        s.a_partir_du = "2026-09-10".into();
        s.au = "2026-09-01".into();
        assert!(commande(&s).unwrap_err().contains("fin"));
        s.au = String::new();
        s.temporaire = true;
        assert!(commande(&s).unwrap_err().contains("temporaire"));
        s.au = "2026-09-20".into();
        assert!(commande(&s).is_ok());
    }

    #[test]
    fn l_effet_le_jour_meme_exige_un_motif_borne() {
        let mut s = SaisiePublication {
            forcer: true,
            ..Default::default()
        };
        assert!(commande(&s).unwrap_err().contains("motif"));
        s.motif = "   ".into();
        assert!(commande(&s).is_err());
        s.motif = "x".repeat(MOTIF_MAX + 1);
        assert!(commande(&s).is_err());
        s.motif = " Salle fermée en urgence ".into();
        let c = commande(&s).unwrap();
        assert_eq!(
            c.forcer_effet_immediat.as_deref(),
            Some("Salle fermée en urgence")
        );
        // Sans forçage, aucun motif n'est envoyé même s'il reste saisi.
        s.forcer = false;
        assert_eq!(commande(&s).unwrap().forcer_effet_immediat, None);
    }

    #[test]
    fn deux_temps_et_provisoire_partent_tels_quels() {
        let s = SaisiePublication {
            deux_temps: Some(true),
            provisoire: true,
            ..Default::default()
        };
        let c = commande(&s).unwrap();
        assert_eq!(c.deux_temps, Some(true));
        assert!(c.provisoire);
    }

    #[test]
    fn le_compte_rendu_distingue_annonce_publication_et_rien() {
        let mut r = ResultatPublicationDto {
            version_id: Uuid::nil(),
            applique: true,
            deja_fait: false,
            bloquants: vec![],
            avertissements: vec![],
            effet: NaiveDate::from_ymd_opt(2026, 9, 2),
            decalee: false,
            diffusee: false,
            diffusion_le: None,
            apercu: None,
        };
        assert!(phrase_resultat(&r).starts_with("Version annoncée"));
        r.diffusee = true;
        assert!(phrase_resultat(&r).starts_with("Version publiée"));
        r.deja_fait = true;
        assert!(phrase_resultat(&r).starts_with("Déjà fait"));
        r.deja_fait = false;
        r.applique = false;
        r.diffusee = false;
        assert_eq!(phrase_resultat(&r), "Aucun changement.");
    }

    #[test]
    fn l_apercu_dit_le_report_au_lendemain() {
        let mut a = ApercuPublicationDto {
            effet_reel: NaiveDate::from_ymd_opt(2026, 9, 2).unwrap(),
            ..Default::default()
        };
        assert!(!phrase_effet(&a).contains("reportée"));
        a.decalee = true;
        assert!(phrase_effet(&a).contains("reportée au lendemain"));
        assert_eq!(lignes_apercu(&a).len(), 11);
    }

    #[test]
    fn deux_versions_identiques_ne_se_comparent_pas() {
        let a = Uuid::from_u128(1);
        let b = Uuid::from_u128(2);
        assert!(comparaison_valide(&a.to_string(), &a.to_string()).is_err());
        assert!(comparaison_valide("", &b.to_string()).is_err());
        assert_eq!(
            comparaison_valide(&a.to_string(), &b.to_string()).unwrap(),
            (a, b)
        );
    }

    #[test]
    fn une_position_dit_le_jour_l_heure_et_la_semaine_seulement_si_elle_compte() {
        let p = |semaine: &str| PositionLisibleDto {
            jour_semaine: 1,
            debut: NaiveTime::from_hms_opt(8, 0, 0).unwrap(),
            fin: NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
            semaine_type: semaine.into(),
            lieux: vec![],
        };
        assert_eq!(phrase_position(&p("toutes")), "Lundi 08:00–09:00");
        assert_eq!(phrase_position(&p("A")), "Lundi 08:00–09:00, semaine A");
        assert_eq!(phrase_positions(&[]), "aucune");
    }

    #[test]
    fn une_version_dit_sa_validite() {
        let mut v = version("publiee", true);
        assert_eq!(phrase_validite(&v), "Pas encore de date d'effet");
        v.valable_du = NaiveDate::from_ymd_opt(2026, 9, 1);
        assert!(phrase_validite(&v).starts_with("À partir du"));
        v.valable_au = NaiveDate::from_ymd_opt(2027, 7, 4);
        assert!(phrase_validite(&v).starts_with("Du "));
    }

    #[test]
    fn controles_et_apercu_ne_rechargent_pas_la_liste() {
        let vue = include_str!("mod.rs");
        let debut = vue.find("let controler = ").expect("lecture des contrôles");
        let fin = vue
            .find("let demander = ")
            .expect("demande de confirmation");
        let lecture = &vue[debut..fin];
        assert!(lecture.contains("lecture.lancer("));
        assert!(!lecture.contains("ecriture."));
        assert!(vue.contains("let lecture = Ecriture::nouveau(Callback::new(|_| {}));"));
    }
}
