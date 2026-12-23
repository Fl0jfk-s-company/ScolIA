//! Logique d'écran pure du harcèlement (sans Leptos ni réseau), testée en natif.
//!
//! Aucune règle métier ici : les droits (`discipline.harcelement.gerer`, désignation comme référent d'une situation,
//! profil de direction pour une situation sensible, une transmission ou la non-information de la famille),
//! l'anonymat du signalant, l'accord de l'élève cible avant une mesure qui le contraint (R-DS38), la portée numérique
//! d'un éloignement et les refus sont décidés par le serveur. L'écran prépare les corps, dit les états en mots
//! simples et refuse seulement ce que le serveur refuserait de toute façon.

use chrono::NaiveDate;
use ent_types::discipline_d9::{
    ClotureBody, EloignerBody, FaireEtapeBody, FaitsEtablisBody, OuvrirSituationBody,
    PersonneSituationDto, PrevoirEtapeBody, ProtegerBody, SignalerBody, SuiteBody,
    TransmissionBody,
};
use uuid::Uuid;

pub const NATURES_SITUATION: &[(&str, &str)] = &[
    ("harcelement", "Harcèlement"),
    ("cyberharcelement", "Cyberharcèlement"),
    ("violence_sexiste_sexuelle", "Violence sexiste ou sexuelle"),
    ("menace", "Menace"),
    ("intimidation", "Intimidation"),
    ("sexisme", "Agissement sexiste"),
    ("autre", "Autre atteinte"),
];

pub const CADRES: &[(&str, &str)] = &[
    ("etablissement", "Dans l'établissement"),
    ("internat", "À l'internat"),
    ("voyage_nuitee", "Pendant un voyage avec nuitée"),
    ("en_ligne", "En ligne"),
    ("trajet", "Sur le trajet"),
    ("autre", "Ailleurs"),
];

pub const SOURCES: &[(&str, &str)] = &[
    ("eleve", "Un élève"),
    ("famille", "Une famille"),
    ("personnel", "Un personnel"),
    ("temoin", "Un témoin"),
    ("messagerie", "Un message signalé"),
    ("questionnaire", "Un questionnaire"),
    ("telephone_3018", "Information du 3018"),
    ("autre", "Autre"),
];

pub const ROLES: &[(&str, &str)] = &[
    ("cible", "Élève cible"),
    ("auteur_presume", "Auteur présumé"),
    ("temoin", "Témoin"),
];

pub const ETAPES: &[(&str, &str)] = &[
    ("accueil_cible", "Entretien de l'élève cible"),
    ("evaluation", "Évaluation de la situation"),
    ("entretien_auteur", "Entretien des auteurs"),
    (
        "information_famille_cible",
        "Information de la famille de l'élève cible",
    ),
    (
        "information_famille_auteur",
        "Information des familles des auteurs",
    ),
    ("mesure_protection", "Mesures de protection"),
    ("point_suivi", "Point de suivi"),
    ("transmission", "Transmission"),
    ("cloture", "Clôture"),
];

pub const ISSUES: &[(&str, &str)] = &[
    ("resolue", "Résolue"),
    ("transmise", "Transmise"),
    ("non_confirmee", "Non confirmée"),
];

pub const PORTEES: &[(&str, &str)] = &[
    ("classe", "Classe"),
    ("groupe", "Groupes"),
    ("cantine", "Cantine"),
    ("sortie", "Sorties et voyages"),
    ("chambre", "Chambre d'internat"),
    ("transport", "Transport"),
    ("messagerie", "Messagerie"),
    ("espaces_partages", "Espaces partagés"),
    ("tout", "Partout"),
];

pub const PROTECTIONS: &[(&str, &str)] = &[
    ("adulte_referent", "Adulte référent"),
    ("lieu_refuge", "Lieu refuge"),
    ("amenagement_horaires", "Aménagement des horaires"),
    ("autre", "Autre mesure"),
];

pub const DESTINATAIRES: &[(&str, &str)] = &[
    (
        "information_preoccupante",
        "Information préoccupante (CRIP)",
    ),
    ("procureur", "Avis au procureur de la République"),
];

pub const LIENS: &[(&str, &str)] = &[
    ("incident", "Incident"),
    ("procedure", "Procédure disciplinaire"),
];

fn trouver(liste: &[(&str, &str)], code: &str) -> String {
    liste
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| (*l).to_string())
        .unwrap_or_else(|| code.to_string())
}

pub fn libelle_nature(code: &str) -> String {
    trouver(NATURES_SITUATION, code)
}
pub fn libelle_cadre(code: &str) -> String {
    trouver(CADRES, code)
}
pub fn libelle_source(code: &str) -> String {
    trouver(SOURCES, code)
}
pub fn libelle_role(code: &str) -> String {
    trouver(ROLES, code)
}
pub fn libelle_etape(code: &str) -> String {
    trouver(ETAPES, code)
}
pub fn libelle_issue(code: &str) -> String {
    trouver(ISSUES, code)
}
pub fn libelle_portee(code: &str) -> String {
    trouver(PORTEES, code)
}
pub fn libelle_protection(code: &str) -> String {
    trouver(PROTECTIONS, code)
}
pub fn libelle_destinataire(code: &str) -> String {
    trouver(DESTINATAIRES, code)
}
pub fn libelle_lien(code: &str) -> String {
    trouver(LIENS, code)
}

pub fn libelle_etat_situation(code: &str) -> String {
    match code {
        "signalee" => "Signalée",
        "evaluation" => "En évaluation",
        "prise_en_charge" => "Prise en charge",
        "suivi" => "En suivi",
        "close" => "Close",
        autre => return autre.to_string(),
    }
    .to_string()
}

pub fn ton_etat_situation(code: &str) -> &'static str {
    match code {
        "close" => "neutre",
        "signalee" => "avertissement",
        _ => "info",
    }
}

pub fn libelle_etat_signalement(code: &str) -> String {
    match code {
        "recu" => "Reçu",
        "rattache" => "Pris en charge",
        "non_fonde" => "Non fondé",
        autre => return autre.to_string(),
    }
    .to_string()
}

/// Une portée numérique est appliquée par la messagerie sans explication donnée à l'auteur (R-DS39).
pub fn portee_numerique(code: &str) -> bool {
    matches!(code, "messagerie" | "espaces_partages" | "tout")
}

/// Une mesure d'aménagement des horaires contraint l'élève cible : son accord est requis (R-DS38).
pub fn protection_contraint_la_cible(code: &str) -> bool {
    code == "amenagement_horaires"
}

/// Étapes encore ni prévues ni faites, proposées à la planification.
pub fn etapes_restantes(deja: &[String]) -> Vec<(&'static str, &'static str)> {
    ETAPES
        .iter()
        .filter(|(c, _)| !deja.iter().any(|d| d == c))
        .copied()
        .collect()
}

pub fn nom_personne(personnes: &[PersonneSituationDto], eleve: Uuid) -> String {
    personnes
        .iter()
        .find(|p| p.eleve_id == eleve)
        .map(|p| format!("{} {}", p.prenom, p.nom))
        .unwrap_or_else(|| "Élève".to_string())
}

/// Personnes encore dans la situation (sans date de fin), du rôle donné.
pub fn personnes_du_role<'a>(
    personnes: &'a [PersonneSituationDto],
    role: &str,
) -> Vec<&'a PersonneSituationDto> {
    personnes
        .iter()
        .filter(|p| p.fin.is_none() && p.role == role)
        .collect()
}

fn texte(brut: &str) -> Option<String> {
    let t = brut.trim();
    (!t.is_empty()).then(|| t.to_string())
}

fn texte_requis(brut: &str, message: &str) -> Result<String, String> {
    texte(brut).ok_or_else(|| message.to_string())
}

fn date_requise(brut: &str, nom: &str) -> Result<NaiveDate, String> {
    let t = brut.trim();
    if t.is_empty() {
        return Err(format!("{nom} : date obligatoire."));
    }
    NaiveDate::parse_from_str(t, "%Y-%m-%d").map_err(|_| format!("{nom} : date invalide."))
}

fn date_facultative(brut: &str, nom: &str) -> Result<Option<NaiveDate>, String> {
    if brut.trim().is_empty() {
        Ok(None)
    } else {
        date_requise(brut, nom).map(Some)
    }
}

fn dans(liste: &[(&str, &str)], code: &str, message: &str) -> Result<String, String> {
    liste
        .iter()
        .any(|(c, _)| *c == code)
        .then(|| code.to_string())
        .ok_or_else(|| message.to_string())
}

pub fn corps_signalement(
    nature: &str,
    cadre: &str,
    recit: &str,
    eleve: Option<Uuid>,
    anonyme: bool,
    temoin: bool,
) -> Result<SignalerBody, String> {
    Ok(SignalerBody {
        nature: dans(NATURES_SITUATION, nature, "Choisissez la nature des faits.")?,
        cadre: dans(CADRES, cadre, "Dites où les faits se sont passés.")?,
        recit: texte_requis(recit, "Racontez ce qui s'est passé.")?,
        eleve_id: eleve,
        anonyme,
        temoin,
    })
}

/// Champs saisis à l'ouverture d'une situation.
#[derive(Debug, Clone, Default)]
pub struct SaisieSituation {
    pub signalement: Option<Uuid>,
    pub source: String,
    pub nature: String,
    pub protocole_phare: bool,
    pub referents: Vec<Uuid>,
    /// (élève, rôle)
    pub personnes: Vec<(Uuid, String)>,
}

pub fn corps_situation(s: &SaisieSituation) -> Result<OuvrirSituationBody, String> {
    if s.referents.is_empty() {
        return Err("Désignez au moins un référent de la situation.".to_string());
    }
    let de_role = |r: &str| -> Vec<Uuid> {
        s.personnes
            .iter()
            .filter(|(_, role)| role == r)
            .map(|(u, _)| *u)
            .collect()
    };
    let cibles = de_role("cible");
    let auteurs = de_role("auteur_presume");
    if s.personnes
        .iter()
        .any(|(u, r)| r == "cible" && auteurs.contains(u))
    {
        return Err("Un élève ne peut pas être à la fois cible et auteur présumé ici : ajoutez-le ensuite avec le second rôle.".to_string());
    }
    let mut referents = s.referents.clone();
    referents.dedup();
    Ok(OuvrirSituationBody {
        signalement_id: s.signalement,
        source: dans(SOURCES, &s.source, "Choisissez d'où vient le signalement.")?,
        nature: dans(
            NATURES_SITUATION,
            &s.nature,
            "Choisissez la nature de la situation.",
        )?,
        protocole_phare: s.protocole_phare,
        referents,
        cibles,
        auteurs,
        temoins: de_role("temoin"),
    })
}

pub fn motif_requis(motif: &str) -> Result<String, String> {
    texte_requis(motif, "Le motif est obligatoire.")
}

pub fn corps_prevoir_etape(etape: &str, prevue: &str) -> Result<PrevoirEtapeBody, String> {
    Ok(PrevoirEtapeBody {
        etape: dans(ETAPES, etape, "Choisissez l'étape.")?,
        prevue_le: date_requise(prevue, "Date prévue")?,
    })
}

pub fn corps_faire_etape(etape: &str, note: &str) -> Result<FaireEtapeBody, String> {
    Ok(FaireEtapeBody {
        etape: dans(ETAPES, etape, "Choisissez l'étape.")?,
        note: texte(note),
    })
}

pub fn corps_faits_etablis(le: &str) -> Result<FaitsEtablisBody, String> {
    Ok(FaitsEtablisBody {
        le: date_requise(le, "Faits établis le")?,
    })
}

pub fn corps_suite(nature: &str, objet: &str, eleve: &str) -> Result<SuiteBody, String> {
    Ok(SuiteBody {
        nature: dans(LIENS, nature, "Choisissez la nature de la suite.")?,
        objet_id: Uuid::parse_str(objet.trim())
            .map_err(|_| "Indiquez l'identifiant de l'incident ou de la procédure.")?,
        eleve_id: Uuid::parse_str(eleve.trim()).map_err(|_| "Choisissez l'auteur concerné.")?,
    })
}

pub fn corps_transmission(
    destinataire: &str,
    le: &str,
    reference: &str,
    note: &str,
) -> Result<TransmissionBody, String> {
    Ok(TransmissionBody {
        destinataire: dans(DESTINATAIRES, destinataire, "Choisissez le destinataire.")?,
        transmise_le: date_requise(le, "Date de transmission")?,
        reference: texte(reference),
        note: texte(note),
    })
}

pub fn corps_cloture(issue: &str, bilan: &str, point_suivi: &str) -> Result<ClotureBody, String> {
    Ok(ClotureBody {
        issue: dans(ISSUES, issue, "Choisissez l'issue.")?,
        bilan: texte_requis(bilan, "Le bilan est obligatoire pour clore la situation.")?,
        point_suivi_le: date_requise(point_suivi, "Point de suivi")?,
    })
}

pub fn corps_eloignement(
    situation: Uuid,
    x: &str,
    y: &str,
    portee: &str,
    debut: &str,
    fin: &str,
) -> Result<EloignerBody, String> {
    let x = Uuid::parse_str(x.trim()).map_err(|_| "Choisissez le premier élève.")?;
    let y = Uuid::parse_str(y.trim()).map_err(|_| "Choisissez le second élève.")?;
    if x == y {
        return Err("Choisissez deux élèves différents.".to_string());
    }
    let debut = date_requise(debut, "Début")?;
    let fin = date_facultative(fin, "Fin")?;
    if fin.is_some_and(|f| f < debut) {
        return Err("La fin ne peut pas précéder le début.".to_string());
    }
    Ok(EloignerBody {
        situation_id: situation,
        eleve_x: x,
        eleve_y: y,
        portee: dans(PORTEES, portee, "Choisissez la portée de l'éloignement.")?,
        debut,
        fin,
    })
}

/// Champs saisis d'une mesure de protection.
#[derive(Debug, Clone, Default)]
pub struct SaisieProtection {
    pub eleve: String,
    pub type_mesure: String,
    pub precision: String,
    pub accord: String,
    pub debut: String,
    pub fin: String,
}

pub fn corps_protection(
    situation: Uuid,
    responsable: Option<Uuid>,
    s: &SaisieProtection,
) -> Result<ProtegerBody, String> {
    let type_mesure = dans(
        PROTECTIONS,
        &s.type_mesure,
        "Choisissez la mesure de protection.",
    )?;
    let accord = date_facultative(&s.accord, "Accord recueilli le")?;
    if protection_contraint_la_cible(&type_mesure) && accord.is_none() {
        return Err("Cette mesure contraint l'élève cible : indiquez la date où son accord a été recueilli.".to_string());
    }
    let debut = date_requise(&s.debut, "Début")?;
    let fin = date_facultative(&s.fin, "Fin")?;
    if fin.is_some_and(|f| f < debut) {
        return Err("La fin ne peut pas précéder le début.".to_string());
    }
    Ok(ProtegerBody {
        situation_id: situation,
        eleve_id: Uuid::parse_str(s.eleve.trim()).map_err(|_| "Choisissez l'élève protégé.")?,
        type_mesure,
        precision: texte(&s.precision),
        responsable_user_id: responsable.ok_or("Choisissez le responsable de la mesure.")?,
        accord_recueilli_le: accord,
        debut,
        fin,
    })
}

pub fn date_fin(fin: &str) -> Result<NaiveDate, String> {
    date_requise(fin, "Fin")
}

/// Jours avant une échéance (négatif : dépassée).
pub fn jours_avant(echeance: NaiveDate, aujourdhui: NaiveDate) -> i64 {
    (echeance - aujourdhui).num_days()
}

/// Désigner un référent : qui gère ; une situation sensible reste à la direction.
pub fn peut_ajouter_referent(gere: bool, sensible: bool, direction: bool) -> bool {
    gere && (!sensible || direction)
}

/// Retirer un référent : qui gère et a accès à la situation ; jamais le dernier d'une situation ouverte.
pub fn peut_retirer_referent(
    gere: bool,
    sensible: bool,
    direction: bool,
    est_referent: bool,
    actifs: usize,
    ouverte: bool,
) -> bool {
    gere && (!sensible || direction || est_referent) && (actifs > 1 || !ouverte)
}

/// Étapes que le serveur ne laisse pas cocher : le geste qui les accomplit.
pub fn geste_dedie(etape: &str) -> Option<&'static str> {
    match etape {
        "information_famille_cible" => Some("Se fait par « Informer la famille »."),
        "transmission" => Some("Se fait en enregistrant une transmission (direction)."),
        "cloture" => Some("Se fait en clôturant la situation."),
        _ => None,
    }
}

/// Identifiant de la suite à lier : le choix de la liste, sinon la saisie de secours.
pub fn objet_suite(choisi: &str, saisi: &str) -> String {
    if choisi.is_empty() || choisi == AUTRE {
        saisi.to_string()
    } else {
        choisi.to_string()
    }
}

/// Valeur de l'option « Autre : saisir l'identifiant ».
pub const AUTRE: &str = "autre";

#[cfg(test)]
mod tests {
    #[test]
    fn referents_selon_les_droits() {
        assert!(peut_ajouter_referent(true, false, false));
        assert!(!peut_ajouter_referent(false, false, true));
        assert!(!peut_ajouter_referent(true, true, false));
        assert!(peut_retirer_referent(true, false, false, false, 2, true));
        assert!(!peut_retirer_referent(true, false, false, false, 1, true));
        assert!(peut_retirer_referent(true, false, false, false, 1, false));
        assert!(!peut_retirer_referent(true, true, false, false, 2, true));
        assert!(peut_retirer_referent(true, true, false, true, 2, true));
        assert!(!peut_retirer_referent(false, false, true, true, 2, true));
    }

    #[test]
    fn etapes_a_geste_dedie_et_saisie_de_secours() {
        for e in ["information_famille_cible", "transmission", "cloture"] {
            assert!(geste_dedie(e).is_some());
        }
        assert!(geste_dedie("mesure_protection").is_none());
        assert_eq!(objet_suite("abc", "xyz"), "abc");
        assert_eq!(objet_suite(AUTRE, "xyz"), "xyz");
        assert_eq!(objet_suite("", "xyz"), "xyz");
    }

    use super::*;
    use chrono::{DateTime, Utc};

    fn u(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn personne(n: u128, role: &str, fin: bool) -> PersonneSituationDto {
        let t = DateTime::<Utc>::from_timestamp(1_790_000_000, 0).unwrap();
        PersonneSituationDto {
            id: u(100 + n),
            eleve_id: u(n),
            prenom: "Camille".into(),
            nom: format!("Martin{n}"),
            role: role.into(),
            debut: t,
            fin: fin.then_some(t),
        }
    }

    #[test]
    fn libelles_et_codes_inconnus() {
        assert_eq!(libelle_nature("cyberharcelement"), "Cyberharcèlement");
        assert_eq!(libelle_nature("zzz"), "zzz");
        assert_eq!(libelle_etat_situation("prise_en_charge"), "Prise en charge");
        assert_eq!(ton_etat_situation("signalee"), "avertissement");
        assert_eq!(libelle_etat_signalement("non_fonde"), "Non fondé");
        assert_eq!(libelle_protection("lieu_refuge"), "Lieu refuge");
    }

    #[test]
    fn portees_et_protections() {
        assert!(portee_numerique("messagerie") && portee_numerique("tout"));
        assert!(!portee_numerique("classe"));
        assert!(protection_contraint_la_cible("amenagement_horaires"));
        assert!(!protection_contraint_la_cible("adulte_referent"));
    }

    #[test]
    fn etapes_non_encore_planifiees() {
        let deja = vec!["accueil_cible".to_string(), "cloture".to_string()];
        let reste = etapes_restantes(&deja);
        assert_eq!(reste.len(), 7);
        assert!(!reste.iter().any(|(c, _)| *c == "accueil_cible"));
    }

    #[test]
    fn personnes_par_role_sans_les_sorties() {
        let l = vec![
            personne(1, "cible", false),
            personne(2, "cible", true),
            personne(3, "temoin", false),
        ];
        assert_eq!(personnes_du_role(&l, "cible").len(), 1);
        assert_eq!(nom_personne(&l, u(3)), "Camille Martin3");
        assert_eq!(nom_personne(&l, u(9)), "Élève");
    }

    #[test]
    fn signalement_valide() {
        let b = corps_signalement(
            "harcelement",
            "en_ligne",
            " Des messages tous les soirs ",
            None,
            true,
            false,
        )
        .unwrap();
        assert_eq!(
            (b.recit.as_str(), b.anonyme),
            ("Des messages tous les soirs", true)
        );
        assert!(corps_signalement("x", "en_ligne", "r", None, false, false).is_err());
        assert!(corps_signalement("harcelement", "x", "r", None, false, false).is_err());
        assert!(corps_signalement("harcelement", "en_ligne", " ", None, false, false).is_err());
    }

    #[test]
    fn ouverture_de_situation() {
        let mut s = SaisieSituation {
            source: "famille".into(),
            nature: "harcelement".into(),
            protocole_phare: true,
            referents: vec![u(1)],
            personnes: vec![
                (u(2), "cible".into()),
                (u(3), "auteur_presume".into()),
                (u(4), "temoin".into()),
            ],
            ..Default::default()
        };
        let b = corps_situation(&s).unwrap();
        assert_eq!(
            (b.cibles, b.auteurs, b.temoins),
            (vec![u(2)], vec![u(3)], vec![u(4)])
        );
        s.personnes.push((u(2), "auteur_presume".into()));
        assert!(corps_situation(&s).is_err(), "même élève cible et auteur");
        s.personnes.pop();
        s.referents.clear();
        assert!(corps_situation(&s).is_err(), "référent obligatoire");
        s.referents.push(u(1));
        s.source = "x".into();
        assert!(corps_situation(&s).is_err());
    }

    #[test]
    fn etapes_faits_suites_transmission_cloture() {
        assert!(corps_prevoir_etape("evaluation", "2026-12-10").is_ok());
        assert!(corps_prevoir_etape("evaluation", "").is_err());
        assert!(corps_prevoir_etape("x", "2026-12-10").is_err());
        assert!(corps_faire_etape("evaluation", " ").unwrap().note.is_none());
        assert!(corps_faits_etablis("2026-12-10").is_ok());
        assert!(corps_faits_etablis("10/12").is_err());
        assert!(corps_suite("procedure", &u(1).to_string(), &u(2).to_string()).is_ok());
        assert!(corps_suite("procedure", "x", &u(2).to_string()).is_err());
        assert!(corps_suite("autre", &u(1).to_string(), &u(2).to_string()).is_err());
        assert!(corps_transmission("procureur", "2026-12-10", "", "").is_ok());
        assert!(corps_transmission("police", "2026-12-10", "", "").is_err());
        assert!(corps_cloture("resolue", "Apaisée", "2027-01-10").is_ok());
        assert!(corps_cloture("resolue", " ", "2027-01-10").is_err());
        assert!(corps_cloture("resolue", "ok", "").is_err());
        assert!(corps_cloture("x", "ok", "2027-01-10").is_err());
    }

    #[test]
    fn eloignement_et_protection() {
        let (s, x, y) = (u(1), u(2).to_string(), u(3).to_string());
        assert!(corps_eloignement(s, &x, &y, "classe", "2026-12-10", "")
            .unwrap()
            .fin
            .is_none());
        assert!(corps_eloignement(s, &x, &x, "classe", "2026-12-10", "").is_err());
        assert!(corps_eloignement(s, &x, &y, "classe", "2026-12-10", "2026-12-01").is_err());
        assert!(corps_eloignement(s, &x, &y, "lune", "2026-12-10", "").is_err());
        let mut p = SaisieProtection {
            eleve: u(2).to_string(),
            type_mesure: "adulte_referent".into(),
            debut: "2026-12-10".into(),
            ..Default::default()
        };
        assert!(corps_protection(s, Some(u(9)), &p).is_ok());
        assert!(corps_protection(s, None, &p).is_err());
        p.type_mesure = "amenagement_horaires".into();
        assert!(
            corps_protection(s, Some(u(9)), &p).is_err(),
            "accord de la cible requis"
        );
        p.accord = "2026-12-09".into();
        assert!(corps_protection(s, Some(u(9)), &p).is_ok());
        p.eleve = "".into();
        assert!(corps_protection(s, Some(u(9)), &p).is_err());
        assert!(date_fin("").is_err());
    }
}
