//! Logique d'écran pure des punitions et retenues (sans Leptos ni réseau), testée en natif.
//!
//! Aucune règle métier ici : les natures admises (jamais de zéro, de lignes ni de punition collective), l'obligation
//! du travail, la règle du préavis, le contrôle du motif écrit pour la famille et les transitions d'état sont décidés
//! par le serveur (`ent-discipline`). L'écran prépare les corps, borne ce que le serveur refuserait de toute façon et
//! dit les états en mots simples.

use chrono::{DateTime, Duration, NaiveDate, NaiveTime, Utc};
use ent_types::discipline_d2::{
    BilanGenerationRetenueDto, DonnerPunitionsBody, EleveMotifBody, GabaritRetenueDto,
    LigneListeRetenueDto, NouveauGabaritRetenueBody, NouvelleSeanceRetenueBody, PointageBody,
    PunitionDto, SeanceRetenueDto,
};
use uuid::Uuid;

/// Bornes du serveur (`ent-discipline::regles::limites`), reprises pour prévenir avant l'envoi.
pub const MOTIF_FAMILLE_MAX: usize = 1000;
pub const MOTIF_INTERNE_MAX: usize = 1000;
pub const TRAVAIL_MAX: usize = 2000;
pub const ELEVES_MAX: usize = 40;

pub fn libelle_nature(code: &str) -> String {
    match code {
        "inscription_carnet" => "Inscription au carnet",
        "excuse" => "Excuse orale ou écrite",
        "devoir_supplementaire" => "Devoir supplémentaire",
        "retenue" => "Retenue",
        "exclusion_cours" => "Exclusion ponctuelle de cours",
        "travail_reparation" => "Travail d'intérêt scolaire",
        "autre" => "Autre punition",
        autre => return autre.to_string(),
    }
    .to_string()
}

/// État d'une punition en mots simples (ceux que lit aussi la famille).
pub fn libelle_etat_punition(code: &str) -> &'static str {
    match code {
        "donnee" => "À faire",
        "planifiee" => "Retenue prévue",
        "effectuee" => "Faite",
        "non_effectuee" => "Non faite",
        "annulee" => "Annulée",
        "levee" => "Levée",
        _ => "État inconnu",
    }
}

/// Ton d'un état : `ok`, `info`, `avertissement`, `mal` ou `neutre`.
pub fn ton_etat_punition(code: &str) -> &'static str {
    match code {
        "effectuee" => "ok",
        "planifiee" => "info",
        "donnee" => "avertissement",
        "non_effectuee" => "mal",
        _ => "neutre",
    }
}

/// Une punition est terminée : plus aucune action (le serveur refuse aussi toute transition).
pub fn est_terminee(etat: &str) -> bool {
    matches!(etat, "effectuee" | "annulee" | "levee")
}

/// Peut-on la marquer faite, l'annuler ou la lever depuis la liste ? (aide d'affichage ; le serveur tranche).
pub fn actions_possibles(p: &PunitionDto) -> bool {
    !est_terminee(&p.etat)
}

pub fn est_retenue(nature: &str) -> bool {
    nature == "retenue"
}

pub const PRESENCES: [(&str, &str); 4] = [
    ("present", "Présent"),
    ("retard", "En retard"),
    ("absent", "Absent"),
    ("excuse", "Excusé"),
];

pub fn libelle_presence(code: &str) -> String {
    PRESENCES
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| (*l).to_string())
        .unwrap_or_else(|| code.to_string())
}

pub fn libelle_etat_seance(code: &str) -> &'static str {
    match code {
        "planifiee" => "Planifiée",
        "tenue" => "Tenue",
        "annulee" => "Annulée",
        _ => "État inconnu",
    }
}

/// Texte court d'une séance : « lundi 7 décembre, 17:00 – 18:00, Salle 12 ».
pub fn libelle_seance(s: &SeanceRetenueDto) -> String {
    let jour = crate::noyau::temps::date_longue(s.jour);
    let h = |t: chrono::NaiveTime| t.format("%H:%M").to_string();
    let lieu = s
        .lieu
        .as_deref()
        .map(|l| format!(", {l}"))
        .unwrap_or_default();
    format!("{jour}, {} – {}{lieu}", h(s.heure_debut), h(s.heure_fin))
}

/// Places restantes (un nombre négatif ne s'affiche pas : « complète »).
pub fn places(s: &SeanceRetenueDto) -> String {
    let reste = i64::from(s.capacite) - s.affectes;
    if reste <= 0 {
        format!("complète ({}/{})", s.affectes, s.capacite)
    } else {
        format!("{} place(s) sur {}", reste, s.capacite)
    }
}

pub fn seance_complete(s: &SeanceRetenueDto) -> bool {
    i64::from(s.capacite) - s.affectes <= 0
}

/// Séances que l'on peut proposer pour une affectation : planifiées et pas complètes.
pub fn seances_proposables(seances: &[SeanceRetenueDto]) -> Vec<SeanceRetenueDto> {
    let mut v: Vec<SeanceRetenueDto> = seances
        .iter()
        .filter(|s| s.etat == "planifiee" && !seance_complete(s))
        .cloned()
        .collect();
    v.sort_by_key(|s| s.debut);
    v
}

/// Fenêtre de planning proposée : aujourd'hui et les deux semaines suivantes.
pub fn fenetre_planning(jour: NaiveDate) -> (NaiveDate, NaiveDate) {
    (jour, jour + Duration::days(14))
}

pub fn fenetre_valide(du: &str, au: &str) -> Result<(NaiveDate, NaiveDate), &'static str> {
    let d =
        NaiveDate::parse_from_str(du.trim(), "%Y-%m-%d").map_err(|_| "Date de début illisible.")?;
    let a =
        NaiveDate::parse_from_str(au.trim(), "%Y-%m-%d").map_err(|_| "Date de fin illisible.")?;
    if a < d {
        return Err("La fin doit être après le début.");
    }
    if (a - d).num_days() > 92 {
        return Err("Trois mois au plus.");
    }
    Ok((d, a))
}

// ── Donner une punition ─────────────────────────────────────────────────────────────────────────────────────────

/// Un élève de la saisie, avec le motif que **sa** famille lira.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EleveSaisi {
    pub cle: u32,
    pub eleve_id: Uuid,
    pub nom: String,
    pub motif_famille: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaisiePunition {
    pub type_id: String,
    pub eleves: Vec<EleveSaisi>,
    pub motif_interne: String,
    pub travail: String,
    pub echeance: String,
    pub duree: String,
    pub incident_id: Option<Uuid>,
}

/// Ajoute un élève (une seule fois : une punition par élève, jamais collective).
pub fn ajouter_eleve(
    liste: &mut Vec<EleveSaisi>,
    cle: u32,
    eleve_id: Uuid,
    nom: &str,
) -> Result<(), &'static str> {
    if liste.iter().any(|e| e.eleve_id == eleve_id) {
        return Err("Cet élève est déjà dans la liste.");
    }
    if liste.len() >= ELEVES_MAX {
        return Err("Quarante élèves au plus à la fois.");
    }
    liste.push(EleveSaisi {
        cle,
        eleve_id,
        nom: nom.to_string(),
        motif_famille: String::new(),
    });
    Ok(())
}

fn vide_si_blanc(s: &str) -> Option<String> {
    Some(s.trim().to_string()).filter(|t| !t.is_empty())
}

/// Contrôle local puis corps de la punition. Les messages sont ceux que l'on dirait à voix haute.
pub fn corps_punition(s: &SaisiePunition) -> Result<DonnerPunitionsBody, String> {
    let type_id = Uuid::parse_str(&s.type_id).map_err(|_| "Choisissez la punition.".to_string())?;
    if s.eleves.is_empty() {
        return Err("Choisissez au moins un élève.".into());
    }
    for e in &s.eleves {
        let n = e.motif_famille.trim().chars().count();
        if n == 0 {
            return Err(format!(
                "Écrivez le motif que la famille de {} lira : une punition sans motif ne peut pas être donnée.",
                e.nom
            ));
        }
        if n > MOTIF_FAMILLE_MAX {
            return Err(format!(
                "Le motif pour {} est trop long (1 000 caractères au plus).",
                e.nom
            ));
        }
    }
    if s.motif_interne.chars().count() > MOTIF_INTERNE_MAX {
        return Err("Le motif interne est trop long (1 000 caractères au plus).".into());
    }
    if s.travail.chars().count() > TRAVAIL_MAX {
        return Err("Le travail à faire est trop long (2 000 caractères au plus).".into());
    }
    let echeance = match s.echeance.trim() {
        "" => None,
        t => Some(
            NaiveDate::parse_from_str(t, "%Y-%m-%d")
                .map_err(|_| "Échéance illisible.".to_string())?,
        ),
    };
    let duree_minutes = match s.duree.trim() {
        "" => None,
        t => match t.parse::<i16>() {
            Ok(n) if n > 0 => Some(n),
            _ => return Err("La durée est un nombre de minutes (par exemple 60).".into()),
        },
    };
    Ok(DonnerPunitionsBody {
        type_id,
        eleves: s
            .eleves
            .iter()
            .map(|e| EleveMotifBody {
                eleve_id: e.eleve_id,
                motif_famille: e.motif_famille.trim().to_string(),
            })
            .collect(),
        motif_interne: vide_si_blanc(&s.motif_interne),
        travail: vide_si_blanc(&s.travail),
        echeance,
        duree_minutes,
        incident_id: s.incident_id,
    })
}

// ── Suivi ───────────────────────────────────────────────────────────────────────────────────────────────────────

/// Motif obligatoire pour annuler ou lever une punition (conservé).
pub fn motif_recevable(motif: &str) -> Result<String, &'static str> {
    let t = motif.trim();
    if t.is_empty() {
        Err("Dites pourquoi : le motif est conservé et lu par la famille.")
    } else if t.chars().count() > MOTIF_INTERNE_MAX {
        Err("Le motif est trop long (1 000 caractères au plus).")
    } else {
        Ok(t.to_string())
    }
}

/// Ancienneté d'une punition à suivre, en jours entiers (pour la phrase « donnée il y a N jours »).
pub fn jours_depuis(donnee: DateTime<Utc>, maintenant: DateTime<Utc>) -> i64 {
    (maintenant - donnee).num_days().max(0)
}

// ── Pointage d'une séance ───────────────────────────────────────────────────────────────────────────────────────

/// Choix du surveillant pour une ligne : présence et travail rendu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChoixLigne {
    pub punition_id: Uuid,
    pub presence: String,
    pub travail_rendu: bool,
}

/// Valeur initiale d'une ligne : ce qui est déjà pointé, sinon rien (jamais « présent » par défaut : un oubli ne doit
/// pas valider une punition).
pub fn choix_initial(l: &LigneListeRetenueDto) -> ChoixLigne {
    ChoixLigne {
        punition_id: l.punition_id,
        presence: l.presence.clone().unwrap_or_default(),
        travail_rendu: l.travail_rendu.unwrap_or(false),
    }
}

/// Lignes à envoyer : seulement celles dont une présence est choisie et qui ont changé par rapport à la liste lue.
pub fn pointages(lignes: &[LigneListeRetenueDto], choix: &[ChoixLigne]) -> Vec<PointageBody> {
    choix
        .iter()
        .filter(|c| !c.presence.is_empty())
        .filter(|c| {
            lignes
                .iter()
                .find(|l| l.punition_id == c.punition_id)
                .is_none_or(|l| {
                    l.presence.as_deref() != Some(c.presence.as_str())
                        || l.travail_rendu.unwrap_or(false) != c.travail_rendu
                })
        })
        .map(|c| PointageBody {
            punition_id: c.punition_id,
            presence: c.presence.clone(),
            travail_rendu: Some(c.travail_rendu),
        })
        .collect()
}

/// Nombre de lignes encore sans présence (avant de clore la séance).
pub fn sans_presence(choix: &[ChoixLigne]) -> usize {
    choix.iter().filter(|c| c.presence.is_empty()).count()
}

pub fn lien_seance(id: Uuid) -> String {
    format!("/web/discipline/retenues/{id}")
}

// ── Créer des séances ───────────────────────────────────────────────────────────────────────

pub const JOURS: [&str; 7] = [
    "Lundi", "Mardi", "Mercredi", "Jeudi", "Vendredi", "Samedi", "Dimanche",
];

fn horaires(debut: &str, fin: &str) -> Result<(NaiveTime, NaiveTime), String> {
    let lire = |v: &str, nom: &str| {
        NaiveTime::parse_from_str(v.trim(), "%H:%M")
            .map_err(|_| format!("{nom} : indiquez une heure."))
    };
    let (d, f) = (lire(debut, "Début")?, lire(fin, "Fin")?);
    if f <= d {
        return Err("La fin doit suivre le début.".to_string());
    }
    Ok((d, f))
}

fn places_saisies(brut: &str) -> Result<i16, String> {
    brut.trim()
        .parse::<i16>()
        .ok()
        .filter(|n| *n > 0)
        .ok_or_else(|| "Les places sont un nombre positif.".to_string())
}

/// La base exige un lieu (ou une salle) sur chaque séance.
fn lieu_requis(brut: &str) -> Result<Option<String>, String> {
    facultatif(brut)
        .map(Some)
        .ok_or_else(|| "Indiquez le lieu de la retenue.".to_string())
}

fn facultatif(brut: &str) -> Option<String> {
    Some(brut.trim().to_string()).filter(|t| !t.is_empty())
}

/// Le pointage ouvre quinze minutes avant le début (même règle que le serveur).
pub fn pointage_ouvert(debut: DateTime<Utc>, maintenant: DateTime<Utc>) -> bool {
    maintenant >= debut - Duration::minutes(15)
}

pub fn corps_seance_retenue(
    jour: &str,
    debut: &str,
    fin: &str,
    lieu: &str,
    capacite: &str,
) -> Result<NouvelleSeanceRetenueBody, String> {
    let jour = NaiveDate::parse_from_str(jour.trim(), "%Y-%m-%d")
        .map_err(|_| "Jour : indiquez une date.".to_string())?;
    let (heure_debut, heure_fin) = horaires(debut, fin)?;
    Ok(NouvelleSeanceRetenueBody {
        jour,
        heure_debut,
        heure_fin,
        salle_id: None,
        lieu_texte: lieu_requis(lieu)?,
        surveillant_user_id: None,
        capacite: places_saisies(capacite)?,
    })
}

pub fn corps_gabarit(
    libelle: &str,
    jour_semaine: &str,
    debut: &str,
    fin: &str,
    lieu: &str,
    capacite: &str,
) -> Result<NouveauGabaritRetenueBody, String> {
    let libelle =
        facultatif(libelle).ok_or_else(|| "Donnez un nom à cette retenue.".to_string())?;
    let jour_semaine = jour_semaine
        .parse::<i16>()
        .ok()
        .filter(|j| (1..=7).contains(j))
        .ok_or_else(|| "Choisissez le jour de la semaine.".to_string())?;
    let (heure_debut, heure_fin) = horaires(debut, fin)?;
    Ok(NouveauGabaritRetenueBody {
        libelle,
        jour_semaine,
        heure_debut,
        heure_fin,
        salle_id: None,
        lieu_texte: lieu_requis(lieu)?,
        surveillant_user_id: None,
        capacite: places_saisies(capacite)?,
    })
}

pub fn libelle_gabarit(g: &GabaritRetenueDto) -> String {
    let jour = usize::try_from(g.jour_semaine - 1)
        .ok()
        .and_then(|i| JOURS.get(i))
        .copied()
        .unwrap_or("Jour inconnu");
    let lieu = g
        .lieu_texte
        .as_deref()
        .map(|l| format!(" · {l}"))
        .unwrap_or_default();
    format!(
        "{jour} de {} à {} · {} places{lieu}",
        g.heure_debut.format("%H:%M"),
        g.heure_fin.format("%H:%M"),
        g.capacite
    )
}

pub fn bilan_generation(b: &BilanGenerationRetenueDto) -> String {
    let mut m = format!("{} séance(s) créée(s)", b.creees);
    if b.deja_presentes > 0 {
        m.push_str(&format!(", {} déjà là", b.deja_presentes));
    }
    if !b.ignorees.is_empty() {
        m.push_str(&format!(
            ", {} écartée(s) (jour férié ou salle prise)",
            b.ignorees.len()
        ));
    }
    m.push('.');
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_pointage_ouvre_un_quart_d_heure_avant() {
        let debut = Utc.with_ymd_and_hms(2026, 12, 9, 13, 30, 0).unwrap();
        assert!(!pointage_ouvert(debut, debut - Duration::minutes(16)));
        assert!(pointage_ouvert(debut, debut - Duration::minutes(15)));
    }

    #[test]
    fn seance_et_modele_de_retenue_sont_controles_avant_l_envoi() {
        assert!(corps_seance_retenue("2026-12-09", "13:30", "15:30", "Perm", "20").is_ok());
        assert!(corps_seance_retenue("2026-12-09", "13:30", "15:30", " ", "20").is_err());
        assert!(corps_seance_retenue("2026-12-09", "15:30", "13:30", "Perm", "20").is_err());
        assert!(corps_seance_retenue("2026-12-09", "13:30", "15:30", "Perm", "0").is_err());
        assert!(corps_gabarit("", "3", "13:30", "15:30", "", "20").is_err());
        assert!(corps_gabarit("Mercredi", "8", "13:30", "15:30", "", "20").is_err());
        assert_eq!(
            corps_gabarit("Mercredi", "3", "13:30", "15:30", "Perm", "20")
                .unwrap()
                .jour_semaine,
            3
        );
    }
    use chrono::{NaiveTime, TimeZone};

    fn eleve(n: u128) -> (Uuid, String) {
        (Uuid::from_u128(n), format!("Élève {n}"))
    }

    fn saisie() -> SaisiePunition {
        let mut s = SaisiePunition {
            type_id: Uuid::from_u128(7).to_string(),
            ..Default::default()
        };
        let (id, nom) = eleve(1);
        ajouter_eleve(&mut s.eleves, 1, id, &nom).unwrap();
        s.eleves[0].motif_famille = "Bavardages répétés malgré deux rappels.".into();
        s
    }

    fn seance(capacite: i16, affectes: i64, etat: &str, heure: u32) -> SeanceRetenueDto {
        SeanceRetenueDto {
            id: Uuid::from_u128(u128::from(heure)),
            gabarit_id: None,
            debut: Utc.with_ymd_and_hms(2026, 12, 7, heure, 0, 0).unwrap(),
            fin: Utc.with_ymd_and_hms(2026, 12, 7, heure + 1, 0, 0).unwrap(),
            jour: NaiveDate::from_ymd_opt(2026, 12, 7).unwrap(),
            heure_debut: NaiveTime::from_hms_opt(heure, 0, 0).unwrap(),
            heure_fin: NaiveTime::from_hms_opt(heure + 1, 0, 0).unwrap(),
            salle_id: None,
            lieu: Some("Salle 12".into()),
            surveillant_user_id: None,
            capacite,
            affectes,
            etat: etat.into(),
        }
    }

    fn ligne(n: u128, presence: Option<&str>, rendu: Option<bool>) -> LigneListeRetenueDto {
        LigneListeRetenueDto {
            affectation_id: Uuid::from_u128(n + 1000),
            punition_id: Uuid::from_u128(n),
            eleve_id: Uuid::from_u128(n + 2000),
            eleve_nom: format!("Élève {n}"),
            classe: None,
            travail: None,
            duree_minutes: None,
            presence: presence.map(str::to_string),
            travail_rendu: rendu,
        }
    }

    #[test]
    fn la_punition_valide_donne_un_motif_par_eleve() {
        let mut s = saisie();
        let (id, nom) = eleve(2);
        ajouter_eleve(&mut s.eleves, 2, id, &nom).unwrap();
        s.eleves[1].motif_famille = "  Oubli répété du matériel.  ".into();
        s.motif_interne = "  ".into();
        s.duree = "60".into();
        s.echeance = "2026-12-10".into();
        let b = corps_punition(&s).unwrap();
        assert_eq!(b.eleves.len(), 2);
        assert_eq!(b.eleves[1].motif_famille, "Oubli répété du matériel.");
        assert_eq!(b.motif_interne, None);
        assert_eq!(b.duree_minutes, Some(60));
        assert_eq!(b.echeance, NaiveDate::from_ymd_opt(2026, 12, 10));
    }

    #[test]
    fn pas_de_punition_sans_type_sans_eleve_ni_sans_motif() {
        let mut s = saisie();
        s.type_id = String::new();
        assert!(corps_punition(&s).unwrap_err().contains("punition"));
        let mut s = saisie();
        s.eleves.clear();
        assert!(corps_punition(&s).unwrap_err().contains("élève"));
        let mut s = saisie();
        s.eleves[0].motif_famille = "   ".into();
        let m = corps_punition(&s).unwrap_err();
        assert!(m.contains("Élève 1") && m.contains("motif"));
    }

    #[test]
    fn les_bornes_et_formats_sont_prevenus() {
        let mut s = saisie();
        s.eleves[0].motif_famille = "m".repeat(MOTIF_FAMILLE_MAX + 1);
        assert!(corps_punition(&s).is_err());
        let mut s = saisie();
        s.travail = "t".repeat(TRAVAIL_MAX + 1);
        assert!(corps_punition(&s).is_err());
        let mut s = saisie();
        s.duree = "une heure".into();
        assert!(corps_punition(&s).is_err());
        s.duree = "0".into();
        assert!(corps_punition(&s).is_err());
        let mut s = saisie();
        s.echeance = "demain".into();
        assert!(corps_punition(&s).is_err());
    }

    #[test]
    fn un_eleve_ne_peut_etre_ajoute_qu_une_fois() {
        let mut l = Vec::new();
        let (id, nom) = eleve(1);
        ajouter_eleve(&mut l, 1, id, &nom).unwrap();
        assert!(ajouter_eleve(&mut l, 2, id, &nom).is_err());
        for i in 10..(10 + ELEVES_MAX as u32) {
            let _ = ajouter_eleve(&mut l, i, Uuid::from_u128(u128::from(i) + 500), "x");
        }
        assert_eq!(l.len(), ELEVES_MAX);
        assert!(ajouter_eleve(&mut l, 99, Uuid::from_u128(9999), "y").is_err());
    }

    #[test]
    fn les_etats_se_disent_en_mots_simples() {
        assert_eq!(libelle_etat_punition("donnee"), "À faire");
        assert_eq!(libelle_etat_punition("planifiee"), "Retenue prévue");
        assert_eq!(libelle_etat_punition("?"), "État inconnu");
        assert!(
            est_terminee("levee") && est_terminee("effectuee") && !est_terminee("non_effectuee")
        );
        assert_eq!(libelle_nature("retenue"), "Retenue");
        assert_eq!(libelle_nature("autre_nature"), "autre_nature");
        assert_eq!(ton_etat_punition("non_effectuee"), "mal");
        assert!(est_retenue("retenue") && !est_retenue("excuse"));
    }

    #[test]
    fn les_seances_proposables_sont_planifiees_et_pas_completes() {
        let v = vec![
            seance(10, 3, "planifiee", 17),
            seance(5, 5, "planifiee", 16),
            seance(10, 0, "annulee", 15),
            seance(10, 9, "planifiee", 12),
        ];
        let p = seances_proposables(&v);
        let h: Vec<u32> = p
            .iter()
            .map(|s| s.heure_debut.format("%H").to_string().parse().unwrap())
            .collect();
        assert_eq!(h, vec![12, 17]);
        assert!(places(&v[1]).contains("complète"));
        assert_eq!(places(&v[0]), "7 place(s) sur 10");
        assert!(libelle_seance(&v[0]).contains("17:00 – 18:00, Salle 12"));
    }

    #[test]
    fn la_fenetre_du_planning_est_bornee() {
        let (d, a) = fenetre_planning(NaiveDate::from_ymd_opt(2026, 12, 7).unwrap());
        assert!(fenetre_valide(&d.to_string(), &a.to_string()).is_ok());
        assert!(fenetre_valide("2026-12-10", "2026-12-01").is_err());
        assert!(fenetre_valide("2026-01-01", "2026-12-31").is_err());
        assert!(fenetre_valide("x", "2026-12-31").is_err());
    }

    #[test]
    fn annuler_ou_lever_exige_un_motif() {
        assert!(motif_recevable("  ").is_err());
        assert_eq!(
            motif_recevable(" Erreur de personne ").unwrap(),
            "Erreur de personne"
        );
        assert!(motif_recevable(&"m".repeat(MOTIF_INTERNE_MAX + 1)).is_err());
        let donnee = Utc.with_ymd_and_hms(2026, 12, 1, 10, 0, 0).unwrap();
        let maintenant = Utc.with_ymd_and_hms(2026, 12, 4, 9, 0, 0).unwrap();
        assert_eq!(jours_depuis(donnee, maintenant), 2);
        assert_eq!(jours_depuis(maintenant, donnee), 0);
    }

    #[test]
    fn le_pointage_n_envoie_que_les_lignes_choisies_et_modifiees() {
        let lignes = vec![
            ligne(1, None, None),
            ligne(2, Some("present"), Some(true)),
            ligne(3, None, None),
        ];
        let mut choix: Vec<ChoixLigne> = lignes.iter().map(choix_initial).collect();
        // Rien n'est choisi : rien ne part, jamais « présent » par défaut.
        assert_eq!(choix[0].presence, "");
        assert!(pointages(&lignes, &choix).is_empty());
        assert_eq!(sans_presence(&choix), 2);
        // Élève 1 : absent ; élève 2 : inchangé ; élève 3 : présent avec travail rendu.
        choix[0].presence = "absent".into();
        choix[2].presence = "present".into();
        choix[2].travail_rendu = true;
        let p = pointages(&lignes, &choix);
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].presence, "absent");
        assert_eq!(p[1].travail_rendu, Some(true));
        assert_eq!(sans_presence(&choix), 0);
        // Un travail rendu modifié sur une ligne déjà pointée repart.
        choix[1].travail_rendu = false;
        assert_eq!(pointages(&lignes, &choix).len(), 3);
        assert_eq!(libelle_presence("retard"), "En retard");
    }
}
