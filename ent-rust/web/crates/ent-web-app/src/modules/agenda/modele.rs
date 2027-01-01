//! Logique d'écran de « Mon agenda » (pure, sans Leptos ni réseau, testée en natif) : navigation par
//! semaine, regroupement des éléments par jour, libellés, composition d'un événement et d'une demande
//! de publication. Le serveur reste l'autorité : droits, audience sous les droits de l'auteur (R-AG8),
//! minimisation selon le lecteur (R-AG5) et fuseau de l'établissement (les jours et heures arrivent
//! déjà calculés).

use chrono::{Datelike, Duration, NaiveDate, NaiveTime, Timelike};
use ent_types::agenda::{
    ApercuPublication, AudienceDto, ElementAgenda, NouveauCoupon, NouvelEvenement,
    SourceIndisponible, VueAgenda,
};
use ent_web_ui::TonEtat;
use uuid::Uuid;

use crate::noyau::temps::{date_longue, nom_mois};

/// Années acceptées pour la navigation (aucune panique sur une date extrême).
pub const ANNEES_ACCEPTEES: std::ops::RangeInclusive<i32> = 2000..=2100;

/// Sources affichables : (code, libellé du filtre).
pub const SOURCES: [(&str, &str); 7] = [
    ("evenements", "Événements et réunions"),
    ("rendez_vous", "Rendez-vous"),
    ("edt", "Mes cours"),
    ("semaine_etablissement", "Semaine de l'établissement"),
    ("calendrier", "Fermetures"),
    ("echeances", "Échéances"),
    ("partages", "Agendas partagés"),
];

pub fn lundi_de(jour: NaiveDate) -> NaiveDate {
    jour.checked_sub_signed(Duration::days(i64::from(
        jour.weekday().num_days_from_monday(),
    )))
    .unwrap_or(jour)
}

/// Lundi de la semaine décalée de `decalage` semaines ; `None` hors de [`ANNEES_ACCEPTEES`].
pub fn semaine_voisine(lundi: NaiveDate, decalage: i64) -> Option<NaiveDate> {
    let d = lundi.checked_add_signed(Duration::try_weeks(decalage)?)?;
    ANNEES_ACCEPTEES.contains(&d.year()).then_some(d)
}

/// Dimanche de la semaine qui commence le `lundi`.
pub fn dimanche_de(lundi: NaiveDate) -> NaiveDate {
    lundi.checked_add_signed(Duration::days(6)).unwrap_or(lundi)
}

fn quantieme(d: NaiveDate) -> String {
    if d.day() == 1 {
        "1er".into()
    } else {
        d.day().to_string()
    }
}

/// « Semaine du 2 au 8 novembre », « Semaine du 28 décembre au 3 janvier ».
pub fn libelle_semaine(lundi: NaiveDate) -> String {
    let fin = dimanche_de(lundi);
    if lundi.month() == fin.month() {
        format!(
            "Semaine du {} au {} {}",
            quantieme(lundi),
            quantieme(fin),
            nom_mois(fin.month())
        )
    } else {
        format!(
            "Semaine du {} {} au {} {}",
            quantieme(lundi),
            nom_mois(lundi.month()),
            quantieme(fin),
            nom_mois(fin.month())
        )
    }
}

pub fn libelle_source(code: &str) -> &'static str {
    match code {
        "evenements" => "Événement",
        "rendez_vous" => "Rendez-vous",
        "edt" => "Cours",
        "calendrier" => "Fermeture",
        "semaine_etablissement" => "Semaine",
        "echeances" => "Échéance",
        "partages" => "Agenda partagé",
        "sorties" => "Sortie",
        _ => "Autre",
    }
}

pub fn libelle_reponse(r: &str) -> &'static str {
    match r {
        "oui" => "Je participe",
        "non" => "Je ne participe pas",
        "peut_etre" => "Peut-être",
        "en_attente" => "Réponse attendue",
        _ => "",
    }
}

pub fn ton_reponse(r: &str) -> TonEtat {
    match r {
        "oui" => TonEtat::Ok,
        "non" => TonEtat::Mal,
        "peut_etre" => TonEtat::Info,
        _ => TonEtat::Avertissement,
    }
}

pub fn libelle_statut(s: &str) -> Option<&'static str> {
    match s {
        "brouillon" => Some("Brouillon"),
        "annule" | "annulee" => Some("Annulé"),
        "clos" => Some("Clos"),
        "remplacee" => Some("Remplacé"),
        _ => None,
    }
}

pub fn ton_statut(s: &str) -> TonEtat {
    match s {
        "annule" | "annulee" => TonEtat::Mal,
        "brouillon" | "remplacee" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

/// L'élément n'a pas lieu (barré à l'écran).
pub fn est_annule(e: &ElementAgenda) -> bool {
    matches!(e.statut.as_str(), "annule" | "annulee")
}

/// « 17:00–18:00 », « Journée entière », « Jusqu'au 12 novembre ».
pub fn horaire(e: &ElementAgenda, jour: NaiveDate) -> String {
    let h = |t: NaiveTime| t.format("%H:%M").to_string();
    match (e.heure_debut, e.heure_fin) {
        (Some(d), Some(f)) if e.jour == e.jour_fin => format!("{}–{}", h(d), h(f)),
        (Some(d), _) if jour == e.jour => format!("dès {}", h(d)),
        (_, Some(f)) if jour == e.jour_fin => format!("jusqu'à {}", h(f)),
        _ if e.jour_fin > e.jour => {
            format!("{} au {}", date_courte(e.jour), date_courte(e.jour_fin))
        }
        _ => "Journée entière".to_string(),
    }
}

fn date_courte(d: NaiveDate) -> String {
    format!("{} {}", quantieme(d), nom_mois(d.month()))
}

#[derive(Debug, Clone, PartialEq)]
pub struct JourAgenda {
    pub jour: NaiveDate,
    pub titre: String,
    pub elements: Vec<ElementAgenda>,
}

/// Les sept jours de la semaine, chacun avec ses éléments (un événement sur plusieurs jours figure
/// sur chacun), journées entières d'abord puis par heure, à heure égale par titre.
pub fn regrouper_par_jour(vue: &VueAgenda, lundi: NaiveDate) -> Vec<JourAgenda> {
    (0..7)
        .filter_map(|i| lundi.checked_add_signed(Duration::days(i)))
        .map(|jour| {
            let mut elements: Vec<ElementAgenda> = vue
                .elements
                .iter()
                .filter(|e| e.jour <= jour && jour <= e.jour_fin)
                .cloned()
                .collect();
            elements.sort_by(|a, b| (a.heure_debut, &a.titre).cmp(&(b.heure_debut, &b.titre)));
            JourAgenda {
                jour,
                titre: date_longue(jour),
                elements,
            }
        })
        .collect()
}

/// Phrase annonçant les sources absentes (jamais un silence, R-AG1).
pub fn libelle_sources_indisponibles(s: &[SourceIndisponible]) -> Option<String> {
    if s.is_empty() {
        return None;
    }
    let liste: Vec<String> = s
        .iter()
        .map(|x| {
            format!(
                "{} ({})",
                libelle_source(&x.source).to_lowercase(),
                // Le détail technique entre parenthèses ne s'adresse pas à l'utilisateur.
                x.raison.split(" (").next().unwrap_or_default()
            )
        })
        .collect();
    Some(format!("Sources non affichées : {}.", liste.join(" ; ")))
}

/// Une personne peut-elle répondre à l'invitation ? (le serveur contrôle)
pub fn peut_repondre(statut: &str, ma_reponse: Option<&str>) -> bool {
    statut == "publie" && ma_reponse.is_some()
}

/// Champs saisis (texte brut des champs du formulaire).
pub struct SaisieEvenement<'a> {
    pub type_code: &'a str,
    pub titre: &'a str,
    pub jour: &'a str,
    pub jour_fin: &'a str,
    pub heure_debut: &'a str,
    pub heure_fin: &'a str,
    pub lieu: &'a str,
    pub confidentialite: &'a str,
}

/// Créneau de la feuille de semaine à partir des champs saisis.
pub fn composer_creneau_semaine(
    titre: &str,
    jour: &str,
    heure_debut: &str,
    heure_fin: &str,
    lieu: &str,
    notes: &str,
) -> Result<ent_types::agenda::CreneauSemaine, String> {
    let n = composer_evenement(&SaisieEvenement {
        type_code: "reunion",
        titre,
        jour,
        jour_fin: "",
        heure_debut,
        heure_fin,
        lieu,
        confidentialite: "etablissement",
    })?;
    let notes = notes.trim();
    if notes.chars().count() > 4000 {
        return Err("Les notes sont trop longues (4000 caractères au plus).".into());
    }
    Ok(ent_types::agenda::CreneauSemaine {
        jour: n.jour,
        titre: n.titre,
        heure_debut: n.heure_debut,
        heure_fin: n.heure_fin,
        lieu: n.lieu_texte,
        notes: (!notes.is_empty()).then(|| notes.to_string()),
    })
}

pub fn composer_evenement(s: &SaisieEvenement<'_>) -> Result<NouvelEvenement, String> {
    let SaisieEvenement {
        type_code,
        titre,
        jour,
        jour_fin,
        heure_debut,
        heure_fin,
        lieu,
        confidentialite,
    } = *s;
    let titre = titre.trim();
    if titre.is_empty() || titre.chars().count() > 200 {
        return Err("Le titre est obligatoire (200 caractères au plus).".into());
    }
    if type_code.trim().is_empty() {
        return Err("Choisissez un type.".into());
    }
    let jour = NaiveDate::parse_from_str(jour.trim(), "%Y-%m-%d")
        .map_err(|_| "Jour invalide.".to_string())?;
    let jour_fin = match jour_fin.trim() {
        "" => None,
        j => Some(
            NaiveDate::parse_from_str(j, "%Y-%m-%d")
                .map_err(|_| "Dernier jour invalide.".to_string())?,
        ),
    };
    if jour_fin.is_some_and(|f| f < jour) {
        return Err("Le dernier jour précède le premier.".into());
    }
    let heure = |t: &str, nom: &str| -> Result<Option<NaiveTime>, String> {
        match t.trim() {
            "" => Ok(None),
            h => NaiveTime::parse_from_str(h, "%H:%M")
                .map(Some)
                .map_err(|_| format!("{nom} invalide.")),
        }
    };
    let (hd, hf) = (
        heure(heure_debut, "Heure de début")?,
        heure(heure_fin, "Heure de fin")?,
    );
    if hd.is_some() != hf.is_some() {
        return Err("Renseignez les deux heures, ou aucune pour une journée entière.".into());
    }
    if let (Some(d), Some(f)) = (hd, hf) {
        if jour_fin.is_none_or(|j| j == jour) && f <= d {
            return Err("L'heure de fin doit suivre l'heure de début.".into());
        }
    }
    let lieu = lieu.trim();
    if lieu.chars().count() > 200 {
        return Err("Le lieu est trop long (200 caractères au plus).".into());
    }
    Ok(NouvelEvenement {
        type_code: type_code.trim().to_string(),
        titre: titre.to_string(),
        description: None,
        jour,
        jour_fin,
        heure_debut: hd,
        heure_fin: hf,
        salle_id: None,
        lieu_texte: (!lieu.is_empty()).then(|| lieu.to_string()),
        confidentialite: Some(confidentialite.to_string()).filter(|c| !c.is_empty()),
        invites: vec![],
        coupon: None,
    })
}

/// Description et coupon-réponse facultatifs d'un nouvel événement. Le coupon demande une question et au moins deux
/// réponses, une par ligne.
pub fn completer_evenement(
    mut n: NouvelEvenement,
    description: &str,
    question: &str,
    choix: &str,
) -> Result<NouvelEvenement, String> {
    n.description = Some(description.trim().to_string()).filter(|d| !d.is_empty());
    let question = question.trim();
    let choix: Vec<String> = choix
        .lines()
        .map(str::trim)
        .filter(|c| !c.is_empty())
        .map(str::to_string)
        .collect();
    n.coupon =
        match (question.is_empty(), choix.len()) {
            (true, 0) => None,
            (false, 2..) => Some(NouveauCoupon {
                question: question.to_string(),
                choix,
            }),
            _ => return Err(
                "Un coupon-réponse demande une question et au moins deux réponses, une par ligne."
                    .into(),
            ),
        };
    Ok(n)
}

/// Audiences possibles à la publication : (code, libellé). `classe` demande une classe.
pub const AUDIENCES: [(&str, &str); 4] = [
    (
        "aucune",
        "Personne d'autre (brouillon personnel ou invités)",
    ),
    ("classe", "Les familles d'une classe"),
    ("etablissement", "Toutes les familles de l'établissement"),
    ("tous_personnels", "Tous les personnels"),
];

pub fn composer_audience(code: &str, classe_id: &str) -> Result<Vec<AudienceDto>, String> {
    match code {
        "aucune" | "" => Ok(vec![]),
        "classe" => {
            let id = Uuid::parse_str(classe_id.trim())
                .map_err(|_| "Choisissez une classe.".to_string())?;
            Ok(vec![AudienceDto {
                kind: "classe".into(),
                cible_id: Some(id),
            }])
        }
        "etablissement" | "tous_personnels" => Ok(vec![AudienceDto {
            kind: code.into(),
            cible_id: None,
        }]),
        _ => Err("Audience inconnue.".into()),
    }
}

/// « 24 familles (31 responsables) seront prévenues. 2 élèves exclus faute de droits. »
pub fn resume_apercu(a: &ApercuPublication) -> String {
    let mut p = Vec::new();
    if a.nb_responsables > 0 || a.nb_familles > 0 {
        p.push(format!(
            "{} élèves concernés, {} responsables seront prévenus.",
            a.nb_familles, a.nb_responsables
        ));
    }
    if a.nb_personnels > 0 {
        p.push(format!(
            "{} membres du personnel seront prévenus.",
            a.nb_personnels
        ));
    }
    if p.is_empty() {
        p.push("Aucune personne à prévenir : l'événement ne sera visible que de vous et de vos invités.".into());
    }
    if a.exclus_hors_droits > 0 {
        p.push(format!(
            "{} élèves sont exclus : vous n'avez pas le droit de leur écrire.",
            a.exclus_hors_droits
        ));
    }
    p.join(" ")
}

// ---------------------------------------------------------------------------
// Réservation de salles (lot AG3)
// ---------------------------------------------------------------------------

/// Saisie brute d'une réservation (champs du formulaire).
pub struct SaisieReservation<'a> {
    pub salle_id: Uuid,
    pub jour: &'a str,
    pub heure_debut: &'a str,
    pub heure_fin: &'a str,
    pub intitule: &'a str,
    pub commentaire: &'a str,
}

/// Compose une réservation unitaire. Les contrôles de fond (conflit, délai, horizon, durée, droits) sont
/// ceux du serveur ; ici seulement la forme, pour un message immédiat.
pub fn composer_reservation(
    s: &SaisieReservation<'_>,
) -> Result<ent_types::agenda::NouvelleReservation, String> {
    let jour = NaiveDate::parse_from_str(s.jour.trim(), "%Y-%m-%d")
        .map_err(|_| "Indiquez le jour de la réservation.".to_string())?;
    let debut = NaiveTime::parse_from_str(s.heure_debut.trim(), "%H:%M")
        .map_err(|_| "Indiquez l'heure de début.".to_string())?;
    let fin = NaiveTime::parse_from_str(s.heure_fin.trim(), "%H:%M")
        .map_err(|_| "Indiquez l'heure de fin.".to_string())?;
    if fin <= debut {
        return Err("L'heure de fin doit suivre l'heure de début.".to_string());
    }
    let intitule = s.intitule.trim();
    if intitule.is_empty() {
        return Err("Indiquez l'objet de la réservation.".to_string());
    }
    let commentaire = s.commentaire.trim();
    Ok(ent_types::agenda::NouvelleReservation {
        salle_id: s.salle_id,
        jour,
        heure_debut: debut,
        heure_fin: fin,
        intitule: intitule.to_string(),
        matiere: None,
        classe: None,
        motif_categorie: None,
        effectif: None,
        mise_en_place: None,
        commentaire: (!commentaire.is_empty()).then(|| commentaire.to_string()),
        pour_user_id: None,
        serie: None,
        confirmer_partiel: false,
    })
}

/// Champs ajoutés au formulaire de réservation : matière, classe, collègue, répétition.
#[derive(Default)]
pub struct Complements<'a> {
    pub matiere: &'a str,
    pub classe: &'a str,
    /// Identifiant du collègue ; vide = pour moi.
    pub pour: &'a str,
    /// `""` (une seule date), `"1"` (chaque semaine) ou `"2"` (toutes les deux semaines).
    pub repetition: &'a str,
    pub jusquau: &'a str,
}

fn non_vide(t: &str) -> Option<String> {
    let t = t.trim();
    (!t.is_empty()).then(|| t.to_string())
}

/// Ajoute à une réservation composée ses compléments. Les dates en conflit sont dites par le serveur.
pub fn completer_reservation(
    mut n: ent_types::agenda::NouvelleReservation,
    c: &Complements<'_>,
) -> Result<ent_types::agenda::NouvelleReservation, String> {
    n.matiere = non_vide(c.matiere);
    n.classe = non_vide(c.classe);
    n.pour_user_id = Uuid::parse_str(c.pour.trim()).ok();
    if !c.repetition.is_empty() {
        let au = NaiveDate::parse_from_str(c.jusquau.trim(), "%Y-%m-%d")
            .map_err(|_| "Indiquez jusqu'à quelle date répéter.".to_string())?;
        if au <= n.jour {
            return Err("La dernière date doit suivre la première.".to_string());
        }
        n.serie = Some(ent_types::agenda::SerieReservation {
            jours_semaine: vec![n.jour.weekday().number_from_monday() as i16],
            intervalle_semaines: Some(if c.repetition == "2" { 2 } else { 1 }),
            au,
        });
    }
    Ok(n)
}

/// Modification envoyée : le formulaire entier (tout ou rien côté serveur). Une série ne change pas de
/// date. `avait_beneficiaire` : retirer le collègue s'envoie avec l'identifiant nul.
pub fn composer_modification(
    n: &ent_types::agenda::NouvelleReservation,
    serie: bool,
    avait_beneficiaire: bool,
    peut_choisir: bool,
) -> ent_types::agenda::ModificationReservation {
    ent_types::agenda::ModificationReservation {
        salle_id: Some(n.salle_id),
        jour: (!serie).then_some(n.jour),
        heure_debut: Some(n.heure_debut),
        heure_fin: Some(n.heure_fin),
        intitule: Some(n.intitule.clone()),
        matiere: Some(n.matiere.clone().unwrap_or_default()),
        classe: Some(n.classe.clone().unwrap_or_default()),
        commentaire: Some(n.commentaire.clone().unwrap_or_default()),
        pour_user_id: peut_choisir
            .then(|| {
                n.pour_user_id
                    .or_else(|| avait_beneficiaire.then(Uuid::nil))
            })
            .flatten(),
        portee: serie.then(|| "serie".to_string()),
    }
}

/// Règle d'une salle saisie ; les bornes sont revérifiées par le serveur.
pub fn composer_regle(
    mode: &str,
    valideur: &str,
    delai: &str,
    duree: &str,
    horizon: &str,
) -> Result<ent_types::agenda::RegleLieu, String> {
    let entier = |t: &str, nom: &str| {
        t.trim()
            .parse::<i32>()
            .map_err(|_| format!("{nom} : indiquez un nombre."))
    };
    let valideur = Uuid::parse_str(valideur.trim()).ok();
    if mode == "sur_validation" && valideur.is_none() {
        return Err("Désignez le valideur.".to_string());
    }
    Ok(ent_types::agenda::RegleLieu {
        mode: mode.to_string(),
        valideur_user_id: valideur,
        delai_min_heures: entier(delai, "Délai")?,
        duree_max_minutes: entier(duree, "Durée")?,
        horizon_jours: entier(horizon, "Horizon")?,
    })
}

// ───── Grille de la semaine d'une salle ─────

/// Ce qui occupe une case de la grille.
#[derive(Clone, Debug, PartialEq)]
pub struct Occupation {
    /// `cours`, `reservation`, `indisponible` ou `libere`.
    pub genre: &'static str,
    pub titre: String,
    pub detail: String,
    pub reservation: Option<Uuid>,
    /// Couleur par matière (classe CSS `agd-mat-N`), pour les cours et les réservations.
    pub couleur: Option<u8>,
}

/// Couleur stable d'une matière : la même d'une semaine et d'un appareil à l'autre.
pub fn couleur_matiere(matiere: Option<&str>) -> Option<u8> {
    let m = matiere?.trim().to_lowercase();
    if m.is_empty() {
        return None;
    }
    Some((m.chars().map(u32::from).sum::<u32>() % 6) as u8)
}

/// Jours de la grille : du lundi au vendredi, samedi et dimanche seulement s'ils sont occupés.
pub fn jours_grille(p: &ent_types::agenda::PlanningSalle, lundi: NaiveDate) -> Vec<NaiveDate> {
    let occupe = |j: NaiveDate| {
        p.reservations.iter().any(|r| r.jour == j)
            || p.cours.iter().any(|c| c.jour == j)
            || p.indisponibles.iter().any(|i| i.jour == j)
    };
    (0..7)
        .map(|i| (i, lundi + chrono::Duration::days(i)))
        .filter(|(i, j)| *i < 5 || occupe(*j))
        .map(|(_, j)| j)
        .collect()
}

/// Trou de la grille horaire à partir duquel il devient une ligne (pause méridienne).
const TROU_MINUTES: i64 = 30;

/// Une ligne de la grille : le créneau `[debut, fin)` prérempli au clic ; `jusqua` est le début de la
/// ligne suivante (ce qui tombe dans une récréation s'affiche sur la ligne d'avant).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LigneGrille {
    pub debut: NaiveTime,
    pub fin: NaiveTime,
    pub jusqua: NaiveTime,
}

fn hm(h: u32, m: u32) -> NaiveTime {
    NaiveTime::from_hms_opt(h, m, 0).unwrap_or(NaiveTime::MIN)
}

/// Lignes de la grille : les créneaux de l'établissement (à défaut, heures pleines dès 8 h 30), la pause
/// méridienne comprise, élargies à ce qui commence plus tôt ou finit plus tard, au moins jusqu'à 18 h.
pub fn lignes_grille(p: &ent_types::agenda::PlanningSalle) -> Vec<LigneGrille> {
    let une_heure = chrono::Duration::hours(1);
    let mut creneaux: Vec<(NaiveTime, NaiveTime)> = p
        .creneaux
        .iter()
        .map(|c| (c.heure_debut, c.heure_fin))
        .collect();
    if creneaux.is_empty() {
        creneaux = (8..18).map(|h| (hm(h, 30), hm(h + 1, 30))).collect();
    }
    creneaux.sort();
    let mut lignes: Vec<(NaiveTime, NaiveTime)> = Vec::new();
    for (d, f) in creneaux {
        if let Some(&(_, fin)) = lignes.last() {
            if d - fin >= chrono::Duration::minutes(TROU_MINUTES) {
                lignes.push((fin, d));
            }
        }
        lignes.push((d, f));
    }
    let plages: Vec<(NaiveTime, NaiveTime)> = p
        .reservations
        .iter()
        .map(|r| (r.heure_debut, r.heure_fin))
        .chain(p.cours.iter().map(|c| (c.heure_debut, c.heure_fin)))
        .collect();
    let tot = plages.iter().map(|x| x.0).min();
    let tard = plages
        .iter()
        .map(|x| x.1)
        .chain(std::iter::once(hm(18, 0)))
        .max()
        .unwrap_or_else(|| hm(18, 0));
    while let (Some(t), Some(&(premier, _))) = (tot, lignes.first()) {
        if t >= premier {
            break;
        }
        let (avant, tour) = premier.overflowing_sub_signed(une_heure);
        lignes.insert(0, (if tour != 0 { NaiveTime::MIN } else { avant }, premier));
    }
    while let Some(&(_, fin)) = lignes.last() {
        if fin >= tard {
            break;
        }
        let (apres, tour) = fin.overflowing_add_signed(une_heure);
        if tour != 0 {
            lignes.push((fin, hm(23, 59)));
            break;
        }
        lignes.push((fin, apres));
    }
    (0..lignes.len())
        .map(|i| {
            let (debut, fin) = lignes[i];
            let jusqua = lignes.get(i + 1).map_or(fin, |s| s.0.max(fin));
            LigneGrille { debut, fin, jusqua }
        })
        .collect()
}

/// « 8 h 30 », « 14 h ».
pub fn libelle_heure(t: NaiveTime) -> String {
    match t.minute() {
        0 => format!("{} h", t.hour()),
        m => format!("{} h {m:02}", t.hour()),
    }
}

/// Ce qui chevauche la plage `[de, a)` du jour.
pub fn cellule(
    p: &ent_types::agenda::PlanningSalle,
    jour: NaiveDate,
    de: NaiveTime,
    a: NaiveTime,
) -> Vec<Occupation> {
    let touche = |d: NaiveTime, f: NaiveTime| d < a && de < f;
    let horaire =
        |d: NaiveTime, f: NaiveTime| format!("{}–{}", d.format("%H:%M"), f.format("%H:%M"));
    let mut out = Vec::new();
    for c in p
        .cours
        .iter()
        .filter(|c| c.jour == jour && touche(c.heure_debut, c.heure_fin))
    {
        out.push(Occupation {
            genre: "cours",
            titre: [c.matiere.clone().unwrap_or_default(), c.classe.clone()]
                .into_iter()
                .filter(|t| !t.is_empty())
                .collect::<Vec<_>>()
                .join(" · "),
            detail: [
                horaire(c.heure_debut, c.heure_fin),
                c.professeur.clone().unwrap_or_default(),
            ]
            .into_iter()
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join(" · "),
            reservation: None,
            couleur: couleur_matiere(c.matiere.as_deref()),
        });
    }
    for r in p
        .reservations
        .iter()
        .filter(|r| r.jour == jour && touche(r.heure_debut, r.heure_fin))
    {
        let qui = r
            .pour_nom
            .clone()
            .or_else(|| r.demandeur_nom.clone())
            .unwrap_or_default();
        let mut detail = vec![horaire(r.heure_debut, r.heure_fin), qui];
        detail.extend(r.classe.clone());
        if r.statut == "demandee" {
            detail.push("à valider".into());
        }
        detail.extend(r.commentaire.clone());
        detail.retain(|t| !t.is_empty());
        out.push(Occupation {
            genre: "reservation",
            titre: r.intitule.clone(),
            detail: detail.join(" · "),
            reservation: Some(r.id),
            couleur: couleur_matiere(r.matiere.as_deref()),
        });
    }
    for i in p
        .indisponibles
        .iter()
        .filter(|i| i.jour == jour && touche(i.heure_debut, i.heure_fin))
    {
        out.push(Occupation {
            genre: "indisponible",
            titre: "Indisponible".into(),
            detail: horaire(i.heure_debut, i.heure_fin),
            reservation: None,
            couleur: None,
        });
    }
    if out.is_empty() {
        for l in p
            .liberees
            .iter()
            .filter(|l| l.jour == jour && touche(l.heure_debut, l.heure_fin))
        {
            out.push(Occupation {
                genre: "libere",
                titre: "Libre".into(),
                detail: l.raison.clone(),
                reservation: None,
                couleur: None,
            });
        }
    }
    out
}

/// Annulation envoyée. Le motif est facultatif pour ses propres réservations, obligatoire pour le
/// gestionnaire qui annule celle d'un autre (le serveur le revérifie).
pub fn composer_annulation(
    concerne: bool,
    motif: &str,
    serie: bool,
) -> Result<ent_types::agenda::AnnulationReservation, String> {
    let motif = motif.trim();
    if !concerne && motif.is_empty() {
        return Err("Indiquez le motif : il est communiqué à la personne concernée.".to_string());
    }
    if motif.chars().count() > 300 {
        return Err("Le motif dépasse 300 caractères.".to_string());
    }
    Ok(ent_types::agenda::AnnulationReservation {
        motif: non_vide(motif),
        portee: serie.then(|| "serie".to_string()),
    })
}

/// Minuscules sans accents, pour chercher un nom.
fn pour_recherche(t: &str) -> String {
    t.to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            '-' => ' ',
            autre => autre,
        })
        .collect()
}

/// Vrai si le nom contient chaque mot cherché, dans n'importe quel ordre.
pub fn nom_correspond(nom: &str, recherche: &str) -> bool {
    let nom = pour_recherche(nom);
    pour_recherche(recherche)
        .split_whitespace()
        .all(|mot| nom.contains(mot))
}

pub fn libelle_statut_reservation(statut: &str) -> &'static str {
    match statut {
        "demandee" => "En attente de validation",
        "confirmee" => "Confirmée",
        "refusee" => "Refusée",
        "annulee" => "Annulée",
        "tombee" => "Annulée : le cours est rétabli",
        _ => "—",
    }
}

pub fn ton_statut_reservation(statut: &str) -> TonEtat {
    match statut {
        "confirmee" => TonEtat::Ok,
        "demandee" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

/// Résumé du rapport d'une réservation : ce qui est écrit, ce qui est en conflit (dit par date).
pub fn resume_rapport(r: &ent_types::agenda::RapportReservation) -> String {
    let ecrites = r
        .occurrences
        .iter()
        .filter(|o| o.reservation_id.is_some())
        .count();
    let conflits: Vec<String> = r
        .occurrences
        .iter()
        .filter_map(|o| {
            o.conflit
                .as_ref()
                .map(|c| format!("{} : {c}", o.jour.format("%d/%m/%Y")))
        })
        .collect();
    match (r.ecrit, conflits.is_empty()) {
        (true, true) if ecrites <= 1 => "Salle réservée.".to_string(),
        (true, true) => format!("{ecrites} dates réservées."),
        (true, false) => format!(
            "{ecrites} dates réservées ; non réservées — {}",
            conflits.join(" ; ")
        ),
        (false, _) => format!("Rien n'est réservé — {}", conflits.join(" ; ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    fn el(titre: &str, jour: NaiveDate, fin: NaiveDate, h: Option<(u32, u32)>) -> ElementAgenda {
        let t = |(a, b): (u32, u32)| NaiveTime::from_hms_opt(a, b, 0).unwrap();
        ElementAgenda {
            source: "evenements".into(),
            id: Some(Uuid::nil()),
            titre: titre.into(),
            debut: Utc.with_ymd_and_hms(2026, 11, 10, 9, 0, 0).unwrap(),
            fin: Utc.with_ymd_and_hms(2026, 11, 10, 10, 0, 0).unwrap(),
            jour,
            jour_fin: fin,
            heure_debut: h.map(t),
            heure_fin: h.map(|(a, b)| t((a + 1, b))),
            journee_entiere: h.is_none(),
            lieu: None,
            statut: "publie".into(),
            nature: "reunion".into(),
            role: Some("invite".into()),
            reponse: None,
            eleve_id: None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn saisie<'a>(
        t: &'a str,
        ti: &'a str,
        j: &'a str,
        jf: &'a str,
        hd: &'a str,
        hf: &'a str,
        l: &'a str,
        c: &'a str,
    ) -> SaisieEvenement<'a> {
        SaisieEvenement {
            type_code: t,
            titre: ti,
            jour: j,
            jour_fin: jf,
            heure_debut: hd,
            heure_fin: hf,
            lieu: l,
            confidentialite: c,
        }
    }

    #[test]
    fn navigation_par_semaine_sans_panique_aux_extremes() {
        let lundi = lundi_de(d(2026, 11, 11));
        assert_eq!(lundi, d(2026, 11, 9));
        assert_eq!(dimanche_de(lundi), d(2026, 11, 15));
        assert_eq!(semaine_voisine(lundi, 1), Some(d(2026, 11, 16)));
        assert_eq!(semaine_voisine(d(2100, 12, 28), 5), None);
        assert_eq!(semaine_voisine(d(2000, 1, 3), -5), None);
        assert_eq!(libelle_semaine(lundi), "Semaine du 9 au 15 novembre");
        assert_eq!(
            libelle_semaine(d(2026, 12, 28)),
            "Semaine du 28 décembre au 3 janvier"
        );
        assert_eq!(
            libelle_semaine(d(2026, 6, 29)),
            "Semaine du 29 juin au 5 juillet"
        );
    }

    #[test]
    fn regroupement_par_jour_trie_journees_entieres_d_abord_et_etale_les_evenements_longs() {
        let lundi = d(2026, 11, 9);
        let vue = VueAgenda {
            du: lundi,
            au: dimanche_de(lundi),
            elements: vec![
                el("Réunion", d(2026, 11, 10), d(2026, 11, 10), Some((17, 0))),
                el("Cours", d(2026, 11, 10), d(2026, 11, 10), Some((8, 0))),
                el("Voyage", d(2026, 11, 10), d(2026, 11, 12), None),
            ],
            sources_indisponibles: vec![],
        };
        let j = regrouper_par_jour(&vue, lundi);
        assert_eq!(j.len(), 7);
        let titres = |i: usize| {
            j[i].elements
                .iter()
                .map(|e| e.titre.as_str())
                .collect::<Vec<_>>()
        };
        assert!(titres(0).is_empty());
        assert_eq!(titres(1), ["Voyage", "Cours", "Réunion"]);
        assert_eq!(
            titres(3),
            ["Voyage"],
            "l'événement long figure sur chaque jour"
        );
        assert!(titres(4).is_empty());
    }

    #[test]
    fn horaires_lisibles() {
        let e = el("R", d(2026, 11, 10), d(2026, 11, 10), Some((17, 0)));
        assert_eq!(horaire(&e, e.jour), "17:00–18:00");
        let v = el("V", d(2026, 11, 10), d(2026, 11, 12), None);
        assert_eq!(horaire(&v, d(2026, 11, 11)), "10 novembre au 12 novembre");
        let j = el("J", d(2026, 11, 10), d(2026, 11, 10), None);
        assert_eq!(horaire(&j, j.jour), "Journée entière");
    }

    #[test]
    fn sources_indisponibles_dites() {
        assert_eq!(libelle_sources_indisponibles(&[]), None);
        let m = libelle_sources_indisponibles(&[SourceIndisponible {
            source: "sorties".into(),
            raison: "pas encore branchée".into(),
        }])
        .unwrap();
        assert!(
            m.contains("sortie") && m.contains("pas encore branchée"),
            "{m}"
        );
    }

    #[test]
    fn composition_d_un_evenement_valide_et_refus() {
        let ok = composer_evenement(&saisie(
            "reunion",
            " Conseil ",
            "2026-11-12",
            "",
            "17:00",
            "18:30",
            " Salle 3 ",
            "participants",
        ))
        .unwrap();
        assert_eq!(
            (ok.titre.as_str(), ok.lieu_texte.as_deref(), ok.jour_fin),
            ("Conseil", Some("Salle 3"), None)
        );
        let entiere = composer_evenement(&saisie(
            "evenement",
            "Sortie",
            "2026-11-12",
            "2026-11-13",
            "",
            "",
            "",
            "",
        ))
        .unwrap();
        assert!(entiere.heure_debut.is_none() && entiere.confidentialite.is_none());
        for (t, j, jf, hd, hf) in [
            ("", "2026-11-12", "", "", ""),
            ("x", "pas-une-date", "", "", ""),
            ("x", "2026-11-12", "2026-11-11", "", ""),
            ("x", "2026-11-12", "", "17:00", ""),
            ("x", "2026-11-12", "", "18:00", "17:00"),
            ("x", "2026-11-12", "", "25:00", "26:00"),
        ] {
            assert!(
                composer_evenement(&saisie("reunion", t, j, jf, hd, hf, "", "")).is_err(),
                "{t}/{j}/{jf}/{hd}/{hf}"
            );
        }
        assert!(composer_evenement(&saisie("", "x", "2026-11-12", "", "", "", "", "")).is_err());
        assert!(composer_evenement(&saisie(
            "reunion",
            &"é".repeat(201),
            "2026-11-12",
            "",
            "",
            "",
            "",
            ""
        ))
        .is_err());
        // Plusieurs jours : une heure de fin avant celle de début est permise.
        assert!(composer_evenement(&saisie(
            "reunion",
            "Stage",
            "2026-11-12",
            "2026-11-13",
            "18:00",
            "09:00",
            "",
            ""
        ))
        .is_ok());
    }

    #[test]
    fn creneau_de_la_feuille_de_semaine() {
        let c = composer_creneau_semaine(
            " Conseil de direction ",
            "2026-11-16",
            "8:30",
            "9:30",
            "",
            " à préparer ",
        )
        .unwrap();
        assert_eq!(
            (c.titre.as_str(), c.notes.as_deref(), c.lieu),
            ("Conseil de direction", Some("à préparer"), None)
        );
        assert!(composer_creneau_semaine("", "2026-11-16", "08:30", "09:30", "", "").is_err());
        assert!(composer_creneau_semaine("x", "2026-11-16", "09:30", "08:30", "", "").is_err());
        assert_eq!(SOURCES.len(), 7);
        assert!(
            SOURCES
                .iter()
                .all(|(c, _)| ent_types::agenda::SOURCES.contains(c)),
            "calques connus du serveur"
        );
    }

    #[test]
    fn audience_et_apercu() {
        assert_eq!(composer_audience("aucune", "").unwrap(), vec![]);
        assert!(composer_audience("classe", "").is_err());
        let id = Uuid::from_u128(7);
        assert_eq!(
            composer_audience("classe", &id.to_string()).unwrap()[0].cible_id,
            Some(id)
        );
        assert_eq!(
            composer_audience("etablissement", "").unwrap()[0].kind,
            "etablissement"
        );
        assert!(composer_audience("tout-le-monde", "").is_err());
        let a = ApercuPublication {
            nb_familles: 24,
            nb_responsables: 31,
            nb_personnels: 0,
            exclus_hors_droits: 2,
            empreinte: "x".into(),
        };
        let r = resume_apercu(&a);
        assert!(
            r.contains("24 élèves")
                && r.contains("31 responsables")
                && r.contains("2 élèves sont exclus"),
            "{r}"
        );
        let vide = ApercuPublication {
            nb_familles: 0,
            nb_responsables: 0,
            nb_personnels: 0,
            exclus_hors_droits: 0,
            empreinte: "x".into(),
        };
        assert!(resume_apercu(&vide).contains("Aucune personne à prévenir"));
    }

    #[test]
    fn reponse_possible_seulement_sur_un_evenement_publie_ou_je_suis_invite() {
        assert!(peut_repondre("publie", Some("en_attente")));
        assert!(!peut_repondre("annule", Some("oui")));
        assert!(!peut_repondre("publie", None));
        assert_eq!(libelle_statut("annule"), Some("Annulé"));
        assert_eq!(libelle_statut("publie"), None);
        assert!(!est_annule(&el("x", d(2026, 1, 1), d(2026, 1, 1), None)));
    }

    #[test]
    fn reservation_composee_ou_refusee_avec_message() {
        let id = Uuid::nil();
        let base = SaisieReservation {
            salle_id: id,
            jour: "2026-11-23",
            heure_debut: "14:00",
            heure_fin: "15:30",
            intitule: " Soutien ",
            commentaire: " ",
        };
        let n = composer_reservation(&base).unwrap();
        assert_eq!(n.intitule, "Soutien");
        assert!(n.commentaire.is_none());
        let inverse = SaisieReservation {
            heure_fin: "13:00",
            ..base
        };
        assert!(composer_reservation(&inverse).unwrap_err().contains("fin"));
        let sans_objet = SaisieReservation {
            intitule: "  ",
            heure_fin: "15:00",
            ..inverse
        };
        assert!(composer_reservation(&sans_objet)
            .unwrap_err()
            .contains("objet"));
    }

    #[test]
    fn rapport_de_reservation_dit_les_conflits() {
        use ent_types::agenda::{OccurrenceReservation, RapportReservation};
        let occ = |j: u32, id: Option<Uuid>, c: Option<&str>| OccurrenceReservation {
            jour: d(2026, 11, j),
            reservation_id: id,
            statut: id.map(|_| "confirmee".to_string()),
            conflit: c.map(str::to_string),
        };
        let r = RapportReservation {
            ecrit: false,
            occurrences: vec![
                occ(16, None, None),
                occ(23, None, Some("occupée par un cours de 4B")),
            ],
        };
        assert!(
            resume_rapport(&r).contains("Rien n'est réservé")
                && resume_rapport(&r).contains("23/11/2026")
        );
        let ok = RapportReservation {
            ecrit: true,
            occurrences: vec![occ(16, Some(Uuid::nil()), None)],
        };
        assert_eq!(resume_rapport(&ok), "Salle réservée.");
        assert_eq!(
            libelle_statut_reservation("tombee"),
            "Annulée : le cours est rétabli"
        );
    }
    #[test]
    fn serie_collegue_et_modification_composes() {
        let salle = Uuid::from_u128(1);
        let n = composer_reservation(&SaisieReservation {
            salle_id: salle,
            jour: "2026-11-23",
            heure_debut: "14:00",
            heure_fin: "15:00",
            intitule: "Atelier",
            commentaire: "",
        })
        .unwrap();
        let collegue = Uuid::from_u128(2).to_string();
        let c = Complements {
            matiere: " SVT ",
            pour: &collegue,
            repetition: "2",
            jusquau: "2026-12-07",
            ..Default::default()
        };
        let r = completer_reservation(n.clone(), &c).unwrap();
        let serie = r.serie.clone().unwrap();
        assert_eq!(
            (serie.jours_semaine, serie.intervalle_semaines),
            (vec![1], Some(2))
        );
        assert_eq!(r.matiere.as_deref(), Some("SVT"));
        assert!(r.pour_user_id.is_some() && r.classe.is_none());
        let sans_fin = Complements {
            repetition: "1",
            ..Default::default()
        };
        assert!(completer_reservation(n.clone(), &sans_fin).is_err());
        // Série : pas de jour ; retirer le collègue envoie l'identifiant nul.
        let m = composer_modification(&n, true, true, true);
        assert!(m.jour.is_none() && m.portee.as_deref() == Some("serie"));
        assert_eq!(m.pour_user_id, Some(Uuid::nil()));
        assert!(composer_modification(&n, false, true, false)
            .pour_user_id
            .is_none());
    }

    #[test]
    fn grille_de_la_semaine() {
        use ent_types::agenda::{CoursSalleVue, PlanningSalle};
        let lundi = lundi_de(d(2026, 11, 25));
        assert_eq!(lundi, d(2026, 11, 23));
        let h = |h: u32, m: u32| NaiveTime::from_hms_opt(h, m, 0).unwrap();
        let p = PlanningSalle {
            salle_id: Uuid::nil(),
            salle_libelle: "B12".into(),
            du: lundi,
            au: lundi + chrono::Duration::days(6),
            reservations: vec![],
            cours: vec![CoursSalleVue {
                jour: lundi + chrono::Duration::days(5),
                heure_debut: h(7, 30),
                heure_fin: h(9, 30),
                classe: "4B".into(),
                matiere: Some("Maths".into()),
                professeur: None,
            }],
            liberees: vec![],
            indisponibles: vec![],
            creneaux: vec![],
            semaine_ab: None,
        };
        // Le samedi occupé apparaît, pas le dimanche ; sans grille, les lignes sont à la demie, élargies
        // à ce qui commence plus tôt.
        assert_eq!(jours_grille(&p, lundi).len(), 6);
        let lignes = lignes_grille(&p);
        assert_eq!(lignes.first().map(|l| l.debut), Some(h(7, 30)));
        assert!(lignes.iter().any(|l| l.debut == h(8, 30)));
        let samedi = lundi + chrono::Duration::days(5);
        let c = cellule(&p, samedi, h(8, 30), h(9, 30));
        assert_eq!(c[0].titre, "Maths · 4B");
        assert!(cellule(&p, samedi, h(9, 30), h(10, 30)).is_empty());
    }

    #[test]
    fn lignes_de_la_grille_de_l_etablissement() {
        use ent_types::agenda::{CreneauGrilleSalle, PlanningSalle};
        let h = |h: u32, m: u32| NaiveTime::from_hms_opt(h, m, 0).unwrap();
        let c = |a, b| CreneauGrilleSalle {
            heure_debut: a,
            heure_fin: b,
        };
        let p = PlanningSalle {
            salle_id: Uuid::nil(),
            salle_libelle: "B12".into(),
            du: d(2026, 11, 23),
            au: d(2026, 11, 29),
            reservations: vec![],
            cours: vec![],
            liberees: vec![],
            indisponibles: vec![],
            creneaux: vec![
                c(h(8, 30), h(9, 25)),
                c(h(9, 30), h(10, 25)),
                c(h(13, 30), h(14, 25)),
            ],
            semaine_ab: None,
        };
        let l = lignes_grille(&p);
        // La récréation de 5 minutes n'a pas de ligne, la pause méridienne si.
        assert_eq!(l[0].jusqua, h(9, 30));
        assert_eq!((l[2].debut, l[2].fin), (h(10, 25), h(13, 30)));
        assert_eq!(l.last().map(|x| x.fin >= h(18, 0)), Some(true));
        assert_eq!(libelle_heure(h(8, 30)), "8 h 30");
        assert_eq!(libelle_heure(h(14, 0)), "14 h");
    }

    #[test]
    fn annulation_motif_obligatoire_pour_autrui() {
        assert!(composer_annulation(false, "  ", false).is_err());
        let a = composer_annulation(true, "  ", true).unwrap();
        assert_eq!((a.motif, a.portee.as_deref()), (None, Some("serie")));
        let a = composer_annulation(false, " Travaux ", false).unwrap();
        assert_eq!(a.motif.as_deref(), Some("Travaux"));
        assert!(composer_annulation(true, &"x".repeat(301), false).is_err());
    }

    #[test]
    fn recherche_d_un_collegue() {
        assert!(nom_correspond("Hélène Le-Goff", "goff hele"));
        assert!(nom_correspond("Hélène Le-Goff", ""));
        assert!(!nom_correspond("Hélène Le-Goff", "martin"));
    }
}

#[cfg(test)]
mod tests_completer {
    use super::*;

    fn nu() -> NouvelEvenement {
        composer_evenement(&SaisieEvenement {
            type_code: "reunion",
            titre: "Point",
            jour: "2027-03-04",
            jour_fin: "",
            heure_debut: "",
            heure_fin: "",
            lieu: "",
            confidentialite: "",
        })
        .unwrap()
    }

    #[test]
    fn coupon_et_description_sont_facultatifs_mais_complets() {
        let n = completer_evenement(nu(), " ", "", "").unwrap();
        assert!(n.description.is_none() && n.coupon.is_none());
        let n =
            completer_evenement(nu(), "Ordre du jour", "Viendrez-vous ?", "Oui\n\nNon\n").unwrap();
        assert_eq!(
            n.coupon.unwrap().choix,
            vec!["Oui".to_string(), "Non".to_string()]
        );
        assert!(completer_evenement(nu(), "", "Viendrez-vous ?", "Oui").is_err());
        assert!(completer_evenement(nu(), "", "", "Oui\nNon").is_err());
    }
}
