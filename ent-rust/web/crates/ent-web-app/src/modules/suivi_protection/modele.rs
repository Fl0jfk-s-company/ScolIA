//! Logique pure des écrans « protection de l'enfance » et « suivi : configuration » (socle 36, SO1 et SO2) : libellés, contrôles
//! de saisie avant envoi, gestes proposés selon l'état. Sans Leptos ni réseau ; le serveur reste l'autorité (droits, états, passkey,
//! accès de chaque personne).

use chrono::NaiveDate;
use ent_web_ui::TonEtat;

/// R-SOC8 : les numéros d'urgence s'affichent avant tout formulaire ; l'outil ne retarde jamais un appel.
pub const NUMEROS_URGENCE: [(&str, &str); 3] = [
    ("17", "Police, gendarmerie : danger immédiat"),
    ("15", "SAMU : urgence médicale"),
    ("119", "Enfance en danger (appel gratuit, 24 h sur 24)"),
];

pub const TEXTE_MAX: usize = 20_000;

pub fn libelle_nature(n: &str) -> &'static str {
    match n {
        "ip" => "Information préoccupante",
        "signalement" => "Signalement au procureur",
        _ => "Démarche inconnue",
    }
}

pub fn libelle_etat(e: &str) -> &'static str {
    match e {
        "redaction" => "En rédaction",
        "validee" => "Validée",
        "transmise" => "Transmise",
        "close" => "Close",
        _ => "État inconnu",
    }
}

pub fn ton_etat(e: &str) -> TonEtat {
    match e {
        "redaction" => TonEtat::Avertissement,
        "validee" => TonEtat::Info,
        "transmise" => TonEtat::Ok,
        _ => TonEtat::Neutre,
    }
}

pub fn libelle_niveau(n: &str) -> &'static str {
    match n {
        "n0" => "N-0 : protection (toujours actif)",
        "n1" => "N-1 : coordination (rendez-vous, veille, fonds social)",
        "n2" => "N-2 : cabinet (notes cliniques, hébergement HDS)",
        _ => "Niveau inconnu",
    }
}

pub fn libelle_role_cercle(r: &str) -> &'static str {
    match r {
        "titulaire" => "Titulaire",
        "delegue" => "Délégué",
        "membre" => "Membre",
        "remplacant" => "Remplaçant",
        _ => "Rôle inconnu",
    }
}

pub fn libelle_canal(c: &str) -> &'static str {
    match c {
        "courriel_securise" => "Courriel sécurisé",
        "formulaire" => "Formulaire en ligne",
        "courrier" => "Courrier",
        "main_propre" => "Remise en main propre",
        "telephone" => "Téléphone",
        _ => "Canal inconnu",
    }
}

pub fn libelle_destinataire(d: &str) -> &'static str {
    match d {
        "crip" => "CRIP",
        "parquet" => "Procureur de la République",
        _ => "Destinataire inconnu",
    }
}

pub fn libelle_motif_non_information(m: &str) -> &'static str {
    match m {
        "danger_pour_l_enfant" => "Danger pour l'enfant",
        "risque_de_pression" => "Risque de pression sur l'enfant",
        "auteur_presume_titulaire" => "Un titulaire est l'auteur présumé",
        "autre_interet_contraire" => "Autre intérêt contraire de l'enfant",
        _ => "Motif inconnu",
    }
}

pub fn libelle_nature_retour(n: &str) -> &'static str {
    match n {
        "accuse" => "Accusé de réception",
        "evaluation_en_cours" => "Évaluation en cours",
        "mesure" => "Mesure décidée",
        "classement" => "Classement",
        "demande_complement" => "Demande de complément",
        _ => "Autre retour",
    }
}

pub fn libelle_motif_empechement(m: &str) -> &'static str {
    match m {
        "auteur_presume" => "Auteur présumé",
        "absence" => "Absence",
        _ => "Autre",
    }
}

fn options(codes: &[&str], libelle: fn(&str) -> &'static str) -> Vec<(String, String)> {
    codes
        .iter()
        .map(|c| ((*c).to_string(), libelle(c).to_string()))
        .collect()
}

pub fn options_nature() -> Vec<(String, String)> {
    options(&["ip", "signalement"], libelle_nature)
}

pub fn options_canal() -> Vec<(String, String)> {
    options(
        &[
            "courriel_securise",
            "formulaire",
            "courrier",
            "main_propre",
            "telephone",
        ],
        libelle_canal,
    )
}

pub fn options_motif_non_information() -> Vec<(String, String)> {
    options(
        &[
            "danger_pour_l_enfant",
            "risque_de_pression",
            "auteur_presume_titulaire",
            "autre_interet_contraire",
        ],
        libelle_motif_non_information,
    )
}

pub fn options_nature_retour() -> Vec<(String, String)> {
    options(
        &[
            "accuse",
            "evaluation_en_cours",
            "mesure",
            "classement",
            "demande_complement",
            "autre",
        ],
        libelle_nature_retour,
    )
}

pub fn options_motif_empechement() -> Vec<(String, String)> {
    options(
        &["auteur_presume", "absence", "autre"],
        libelle_motif_empechement,
    )
}

/// Gestes proposés pour un dossier selon son état. Le serveur refuse ce que l'écran propose à tort (droits, passkey, rôle de la personne).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Gestes {
    pub rediger: bool,
    pub valider: bool,
    pub informer_titulaires: bool,
    pub transmettre: bool,
    pub retour: bool,
    pub cloturer: bool,
}

pub fn gestes(nature: &str, etat: &str, derniere_validee: bool, information_faite: bool) -> Gestes {
    let ouvert = etat != "close";
    Gestes {
        rediger: ouvert,
        valider: ouvert && !derniere_validee,
        informer_titulaires: nature == "ip" && ouvert && !information_faite,
        // Une IP ne part qu'après la décision sur l'information des titulaires ; un complément part après sa propre validation.
        transmettre: (etat == "validee" || etat == "transmise")
            && derniere_validee
            && (nature != "ip" || information_faite),
        retour: etat == "transmise",
        cloturer: ouvert,
    }
}

/// Texte d'une version : non vide, au plus 20 000 caractères.
pub fn valider_texte(t: &str) -> Result<String, String> {
    let t = t.trim();
    if t.is_empty() {
        return Err("Le texte est vide. Décrivez les faits datés, les propos entre guillemets, sans interprétation.".to_string());
    }
    if t.chars().count() > TEXTE_MAX {
        return Err("Le texte dépasse 20 000 caractères.".to_string());
    }
    Ok(t.to_string())
}

/// Décision sur l'information des titulaires : un motif est obligatoire si on ne les informe pas.
pub fn controle_information(informes: bool, motif: &str) -> Result<Option<String>, String> {
    match (informes, motif.trim()) {
        (true, _) => Ok(None),
        (false, "") => Err("Si les titulaires ne sont pas informés, indiquez le motif (intérêt contraire de l'enfant).".to_string()),
        (false, m) => Ok(Some(m.to_string())),
    }
}

/// Date d'un retour : valide et pas dans le futur.
pub fn valider_date_retour(saisie: &str, aujourdhui: NaiveDate) -> Result<NaiveDate, String> {
    let d = NaiveDate::parse_from_str(saisie.trim(), "%Y-%m-%d")
        .map_err(|_| "Indiquez la date de réception.".to_string())?;
    if d > aujourdhui {
        return Err("La date de réception ne peut pas être dans le futur.".to_string());
    }
    Ok(d)
}

// ── SO3 : préoccupations entrantes ─────────────────────────────────────────────────────────────

/// Conduite à tenir devant un élève qui se confie (R-SOC8 et suivantes) : écouter, sans enquêter ni promettre.
pub const CONSIGNES_ECOUTE: [&str; 4] = [
    "Écouter, sans questionner ni chercher à vérifier.",
    "Noter les mots exacts de l'élève, entre guillemets, avec la date.",
    "Ne rien promettre, surtout pas le secret.",
    "Ne pas confronter la personne mise en cause.",
];

pub fn libelle_origine(o: &str) -> &'static str {
    match o {
        "direct" => "Directement, par l'élève ou un témoin",
        "appel" => "Pendant l'appel",
        "message" => "Dans un message",
        "main_courante" => "Main courante",
        "discipline" => "Vie scolaire, discipline",
        "infirmerie" => "Infirmerie",
        "inclusion" => "Accompagnement, inclusion",
        "internat" => "Internat",
        _ => "Origine inconnue",
    }
}

pub fn libelle_cercle_destinataire(c: &str) -> &'static str {
    match c {
        "protection" => "Cellule protection",
        "psy" => "Psychologue",
        "social" => "Assistant social",
        _ => "Destinataire inconnu",
    }
}

pub fn libelle_orientation(o: &str) -> &'static str {
    match o {
        "ip" => "Information préoccupante",
        "signalement" => "Signalement au procureur",
        "psy" => "Orienter vers la psychologue",
        "social" => "Orienter vers l'assistant social",
        "veille" => "Mettre en veille",
        "sans_suite" => "Sans suite",
        _ => "Orientation inconnue",
    }
}

pub fn libelle_motif_sans_suite(m: &str) -> &'static str {
    match m {
        "sans_objet" => "Sans objet",
        "deja_connu" => "Déjà connu et suivi",
        "complement_demande" => "Complément demandé à l'émetteur",
        "traite_ailleurs" => "Traité ailleurs",
        _ => "Autre",
    }
}

pub fn libelle_escalade(e: &str) -> &'static str {
    match e {
        "delegue" => "Non prise : portée au délégué",
        "chef" => "Non prise : portée au chef d'établissement",
        _ => "",
    }
}

pub fn options_origine() -> Vec<(String, String)> {
    options(
        &[
            "direct",
            "appel",
            "message",
            "main_courante",
            "discipline",
            "infirmerie",
            "inclusion",
            "internat",
        ],
        libelle_origine,
    )
}

pub fn options_cercle_destinataire() -> Vec<(String, String)> {
    options(
        &["protection", "psy", "social"],
        libelle_cercle_destinataire,
    )
}

pub fn options_orientation(cellule: bool) -> Vec<(String, String)> {
    // L'information préoccupante, le signalement et la veille relèvent de la cellule protection.
    let codes: &[&str] = if cellule {
        &["ip", "signalement", "psy", "social", "veille", "sans_suite"]
    } else {
        &["psy", "social", "sans_suite"]
    };
    options(codes, libelle_orientation)
}

pub fn options_motif_sans_suite() -> Vec<(String, String)> {
    options(
        &[
            "sans_objet",
            "deja_connu",
            "complement_demande",
            "traite_ailleurs",
            "autre",
        ],
        libelle_motif_sans_suite,
    )
}

/// Texte à l'état brut, tel que l'élève l'a dit : non vide, au plus 20 000 caractères.
pub fn valider_preoccupation(t: &str) -> Result<String, String> {
    valider_texte(t)
}

/// Orientation : « sans suite » exige un motif, et lui seul.
pub fn controle_orientation(orientation: &str, motif: &str) -> Result<Option<String>, String> {
    match (orientation == "sans_suite", motif.trim()) {
        (true, "") => Err("Choisissez le motif de l'absence de suite.".to_string()),
        (true, m) => Ok(Some(m.to_string())),
        (false, _) => Ok(None),
    }
}

// ── SO4 : demandes « parler à quelqu'un » et rendez-vous ─────────────────────────────────────────

/// Numéros affichés à l'élève avant d'écrire, notamment hors des horaires de réponse (CSOC-28) : réponse humaine préécrite.
pub const URGENCE_ELEVE: [(&str, &str); 3] = [
    ("15", "SAMU, si tu es en danger maintenant"),
    ("3114", "Prévention du suicide (gratuit, 24 h sur 24)"),
    ("3018", "Cyberharcèlement et violences numériques (gratuit)"),
];

pub fn libelle_type_demande(t: &str) -> &'static str {
    match t {
        "psy" => "La psychologue",
        "social" => "L'assistant social",
        "infirmerie" => "L'infirmerie",
        "cpe" => "La vie scolaire (CPE)",
        "adulte_confiance" => "Un adulte de confiance",
        _ => "Destinataire inconnu",
    }
}

/// Les choix de l'élève : ceux que l'établissement propose (liste vide : inconnue, on les montre tous, le serveur
/// juge) ; l'adulte de confiance seulement si l'établissement en a désigné.
pub fn options_type_demande(proposes: &[String], avec_adulte: bool) -> Vec<(String, String)> {
    let codes: Vec<&str> = ["psy", "social", "infirmerie", "cpe", "adulte_confiance"]
        .into_iter()
        .filter(|c| proposes.is_empty() || proposes.iter().any(|p| p == c))
        .filter(|c| avec_adulte || *c != "adulte_confiance")
        .collect();
    options(&codes, libelle_type_demande)
}

pub fn options_redirection() -> Vec<(String, String)> {
    options(
        &["psy", "social", "infirmerie", "cpe"],
        libelle_type_demande,
    )
}

pub fn libelle_etat_rdv(e: &str) -> &'static str {
    match e {
        "propose" => "Proposé : à confirmer",
        "confirme" => "Confirmé",
        "annule" => "Annulé",
        "absent" => "Absence notée",
        "tenu" => "Tenu",
        _ => "État inconnu",
    }
}

pub fn ton_etat_rdv(e: &str) -> TonEtat {
    match e {
        "propose" => TonEtat::Avertissement,
        "confirme" => TonEtat::Ok,
        "tenu" => TonEtat::Info,
        _ => TonEtat::Neutre,
    }
}

/// Contrôle de la demande avant envoi : aucun motif n'est exigé ; un adulte de confiance se choisit dans la liste.
pub fn controle_demande(
    type_dest: &str,
    adulte_choisi: bool,
    message: &str,
) -> Result<Option<String>, String> {
    if type_dest == "adulte_confiance" && !adulte_choisi {
        return Err("Choisis l'adulte de confiance dans la liste.".to_string());
    }
    let m = message.trim();
    if m.chars().count() > 5_000 {
        return Err("Le message dépasse 5 000 caractères.".to_string());
    }
    Ok((!m.is_empty()).then(|| m.to_string()))
}

/// Créneau saisi en heure de l'établissement : début dans le futur, fin après le début, au plus 4 heures.
pub fn controle_creneau(
    debut: chrono::NaiveDateTime,
    fin: chrono::NaiveDateTime,
    maintenant: chrono::NaiveDateTime,
) -> Result<(), String> {
    if debut <= maintenant {
        return Err("Le créneau doit être dans le futur.".to_string());
    }
    if fin <= debut {
        return Err("La fin doit suivre le début.".to_string());
    }
    if fin - debut > chrono::Duration::hours(4) {
        return Err("Un rendez-vous dure 4 heures au plus.".to_string());
    }
    Ok(())
}

// ── SO11 : conservation ───────────────────────────────────────────────────────────────────────

pub fn libelle_categorie_conservation(c: &str) -> &'static str {
    match c {
        "preoccupation_sans_suite" => "Préoccupations sans suite",
        "demande" => "Demandes d'élèves closes",
        "rdv" => "Rendez-vous soldés",
        "journal_acces" => "Journal des accès",
        _ => "Catégorie inconnue",
    }
}

pub fn options_categorie_conservation() -> Vec<(String, String)> {
    options(
        &[
            "preoccupation_sans_suite",
            "demande",
            "rdv",
            "journal_acces",
        ],
        libelle_categorie_conservation,
    )
}

/// Durée saisie en mois : entier de 1 à 240.
pub fn controle_duree(saisie: &str) -> Result<i32, String> {
    match saisie.trim().parse::<i32>() {
        Ok(m) if (1..=240).contains(&m) => Ok(m),
        _ => Err("Saisissez un nombre de mois entre 1 et 240.".to_string()),
    }
}

/// Nature neutre d'un entretien (aucun libellé clinique, DSOC-12).
pub fn libelle_nature_entretien(code: &str) -> &'static str {
    match code {
        "individuel" => "Entretien individuel",
        "famille" => "Entretien avec la famille",
        "orientation" => "Orientation",
        "urgence" => "Entretien non programmé",
        "partenaire" => "Échange avec un partenaire",
        _ => "Entretien",
    }
}

pub fn options_nature_entretien() -> Vec<(String, String)> {
    options(
        &[
            "individuel",
            "famille",
            "orientation",
            "urgence",
            "partenaire",
        ],
        libelle_nature_entretien,
    )
}

/// Durée d'un entretien en minutes : entier de 5 à 480.
pub fn controle_duree_entretien(saisie: &str) -> Result<i32, String> {
    match saisie.trim().parse::<i32>() {
        Ok(m) if (5..=480).contains(&m) => Ok(m),
        _ => Err("Saisissez une durée en minutes, de 5 à 480.".to_string()),
    }
}

/// Nature d'une aide du fonds social.
pub fn libelle_nature_aide(code: &str) -> &'static str {
    match code {
        "cantine" => "Cantine",
        "internat" => "Internat",
        "voyage" => "Voyage",
        "fournitures" => "Fournitures",
        "transport" => "Transport",
        _ => "Aide",
    }
}

/// État d'une demande d'aide, tel que la famille le lit.
pub fn etat_aide_libelle(code: &str) -> &'static str {
    match code {
        "deposee" => "Demande déposée",
        "en_commission" => "Dossier instruit, en attente de la commission",
        "decidee" => "Décision prise",
        "appliquee" => "Aide appliquée",
        _ => "En cours",
    }
}

/// Montant en centimes, affiché en euros (« 12,50 € »).
pub fn montant_euros(centimes: i64) -> String {
    format!("{},{:02} €", centimes / 100, (centimes % 100).abs())
}

/// Motif codé d'une inscription à la cellule de veille (jamais clinique).
pub fn libelle_motif_veille(code: &str) -> &'static str {
    match code {
        "assiduite" => "Assiduité",
        "resultats" => "Résultats",
        "comportement" => "Comportement",
        "isolement_signale" => "Isolement signalé",
        "situation_familiale" => "Situation familiale difficile",
        "risque_decrochage" => "Risque de décrochage",
        _ => "Autre",
    }
}

pub fn options_motif_veille() -> Vec<(String, String)> {
    options(
        &[
            "assiduite",
            "resultats",
            "comportement",
            "isolement_signale",
            "situation_familiale",
            "risque_decrochage",
            "autre",
        ],
        libelle_motif_veille,
    )
}

/// Motif de clôture codé.
pub fn libelle_cloture_veille(code: &str) -> &'static str {
    match code {
        "objectifs_atteints" => "Objectifs atteints",
        "sortie_etablissement" => "Sortie de l'établissement",
        "orientation" => "Orientation",
        _ => "Autre",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn veille_motifs_codes() {
        assert_eq!(options_motif_veille().len(), 7);
        assert!(options_motif_veille()
            .iter()
            .all(|(_, l)| !l.contains("psych")));
        assert_eq!(libelle_cloture_veille("orientation"), "Orientation");
    }

    #[test]
    fn aides_libelles_et_montants() {
        assert_eq!(montant_euros(1250), "12,50 €");
        assert_eq!(montant_euros(5), "0,05 €");
        assert_eq!(libelle_nature_aide("voyage"), "Voyage");
        assert_eq!(etat_aide_libelle("appliquee"), "Aide appliquée");
    }

    #[test]
    fn entretien_nature_et_duree() {
        assert_eq!(options_nature_entretien().len(), 5);
        assert_eq!(
            libelle_nature_entretien("urgence"),
            "Entretien non programmé"
        );
        assert_eq!(controle_duree_entretien(" 45 "), Ok(45));
        assert!(controle_duree_entretien("4").is_err());
        assert!(controle_duree_entretien("481").is_err());
        assert!(controle_duree_entretien("abc").is_err());
    }

    #[test]
    fn gestes_selon_l_etat() {
        let g = gestes("ip", "redaction", false, false);
        assert!(
            g.rediger
                && g.valider
                && g.informer_titulaires
                && !g.transmettre
                && !g.retour
                && g.cloturer
        );
        // Validée : une IP ne part pas sans décision sur l'information des titulaires.
        let g = gestes("ip", "validee", true, false);
        assert!(!g.valider && g.informer_titulaires && !g.transmettre);
        let g = gestes("ip", "validee", true, true);
        assert!(g.transmettre && !g.informer_titulaires);
        // Un signalement n'a pas d'information des titulaires.
        let g = gestes("signalement", "validee", true, false);
        assert!(!g.informer_titulaires && g.transmettre);
        // Transmise : retours et complément (nouvelle version à valider avant une nouvelle transmission).
        let g = gestes("ip", "transmise", false, true);
        assert!(g.retour && g.valider && !g.transmettre);
        assert!(
            gestes("ip", "transmise", true, true).transmettre,
            "complément validé : peut repartir"
        );
        // Close : plus rien.
        assert_eq!(gestes("ip", "close", true, true), Gestes::default());
    }

    #[test]
    fn controles_de_saisie() {
        assert!(valider_texte("   ").is_err());
        assert_eq!(valider_texte("  Faits.  ").unwrap(), "Faits.");
        assert!(valider_texte(&"a".repeat(TEXTE_MAX + 1)).is_err());
        assert_eq!(controle_information(true, "ignoré"), Ok(None));
        assert!(controle_information(false, "  ").is_err());
        assert_eq!(
            controle_information(false, "risque_de_pression"),
            Ok(Some("risque_de_pression".to_string()))
        );
        let jour = NaiveDate::from_ymd_opt(2026, 12, 13).unwrap();
        assert!(valider_date_retour("", jour).is_err());
        assert!(valider_date_retour("2026-12-14", jour).is_err());
        assert_eq!(valider_date_retour("2026-12-13", jour).unwrap(), jour);
    }

    #[test]
    fn urgence_d_abord_et_libelles_complets() {
        assert_eq!(NUMEROS_URGENCE[0].0, "17");
        assert!(NUMEROS_URGENCE.iter().any(|n| n.0 == "119"));
        for (c, _) in options_canal()
            .iter()
            .chain(options_nature_retour().iter())
            .chain(options_motif_non_information().iter())
        {
            assert!(!c.is_empty());
        }
        assert_eq!(libelle_etat("zzz"), "État inconnu");
        assert_eq!(ton_etat("transmise"), TonEtat::Ok);
    }

    #[test]
    fn preoccupation_controles_et_options() {
        assert!(valider_preoccupation(" ").is_err());
        assert!(controle_orientation("sans_suite", " ").is_err());
        assert_eq!(
            controle_orientation("sans_suite", "deja_connu"),
            Ok(Some("deja_connu".to_string()))
        );
        assert_eq!(controle_orientation("ip", "ignoré"), Ok(None));
        assert!(options_orientation(true).iter().any(|(c, _)| c == "ip"));
        assert!(!options_orientation(false)
            .iter()
            .any(|(c, _)| c == "ip" || c == "veille"));
        assert_eq!(options_origine().len(), 8);
        assert_eq!(CONSIGNES_ECOUTE.len(), 4);
        assert_eq!(
            libelle_escalade("chef"),
            "Non prise : portée au chef d'établissement"
        );
    }

    #[test]
    fn demande_sans_motif_et_creneau() {
        assert_eq!(controle_demande("psy", false, "  "), Ok(None));
        assert_eq!(
            controle_demande("cpe", false, " Je voudrais parler. "),
            Ok(Some("Je voudrais parler.".to_string()))
        );
        assert!(controle_demande("adulte_confiance", false, "").is_err());
        assert!(controle_demande("psy", false, &"a".repeat(5_001)).is_err());
        assert!(!options_type_demande(&[], false)
            .iter()
            .any(|(c, _)| c == "adulte_confiance"));
        assert!(options_type_demande(&[], true)
            .iter()
            .any(|(c, _)| c == "adulte_confiance"));
        assert_eq!(URGENCE_ELEVE[1].0, "3114");
        let j = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        let t = |h| j.and_hms_opt(h, 0, 0).unwrap();
        assert!(controle_creneau(t(9), t(10), t(8)).is_ok());
        assert!(controle_creneau(t(9), t(10), t(9)).is_err());
        assert!(controle_creneau(t(10), t(10), t(8)).is_err());
        assert!(controle_creneau(t(9), t(14), t(8)).is_err());
        assert_eq!(libelle_etat_rdv("confirme"), "Confirmé");
        assert_eq!(ton_etat_rdv("tenu"), TonEtat::Info);
    }

    #[test]
    fn conservation_controles() {
        assert_eq!(controle_duree(" 12 "), Ok(12));
        assert!(controle_duree("0").is_err());
        assert!(controle_duree("241").is_err());
        assert!(controle_duree("abc").is_err());
        assert_eq!(options_categorie_conservation().len(), 4);
        assert_eq!(libelle_categorie_conservation("rdv"), "Rendez-vous soldés");
    }
}
