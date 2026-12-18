//! Logique d'écran pure des écrans « Qualité des fiches » (socle 2, lots E9d et E9e) : sans Leptos ni
//! réseau, testée en natif. **Aucune règle métier** : qui peut décider, ce qui s'applique et ce qui est
//! refusé sont décidés par le serveur ; ce module présente (libellés, tons, valeurs) et prépare ce qu'on
//! envoie (liste de champs acceptés, motifs choisis dans des listes fermées copiées du serveur).

use chrono::NaiveDate;
use ent_types::fusion::{DoublonDto, EleveComparaisonDto};
use ent_types::propositions::{ChampPropositionDto, DecisionPropositionBody, PropositionDto};
use ent_web_ui::TonEtat;
use serde_json::Value;

/// Nombre de propositions et de paires demandées au serveur (les plus récentes, les mieux notées).
pub const LIMITE_FILE: u32 = 100;

// ───────────────────────────── Propositions ─────────────────────────────

/// Choix du filtre de statut : (valeur envoyée, libellé). Une valeur vide : toutes.
pub const STATUTS_FILE: [(&str, &str); 6] = [
    ("en_attente", "À traiter"),
    ("acceptee", "Acceptées"),
    ("acceptee_partiellement", "Acceptées en partie"),
    ("refusee", "Refusées"),
    ("appliquee_auto", "Appliquées automatiquement"),
    ("", "Toutes"),
];

pub fn libelle_statut_proposition(statut: &str) -> &'static str {
    match statut {
        "en_attente" => "À traiter",
        "acceptee" => "Acceptée",
        "acceptee_partiellement" => "Acceptée en partie",
        "refusee" => "Refusée",
        "expiree" => "Expirée",
        "appliquee_auto" => "Appliquée automatiquement",
        "obsolete" => "Retirée ou remplacée",
        _ => "Statut inconnu",
    }
}

pub fn ton_statut_proposition(statut: &str) -> TonEtat {
    match statut {
        "en_attente" => TonEtat::Avertissement,
        "acceptee" | "appliquee_auto" => TonEtat::Ok,
        "acceptee_partiellement" => TonEtat::Info,
        "refusee" => TonEtat::Mal,
        _ => TonEtat::Neutre,
    }
}

/// D'où vient la proposition ? (famille, élève majeur, personnel, flux externe).
pub fn libelle_source(source: &str) -> &'static str {
    match source {
        "famille" => "Un responsable légal",
        "eleve" => "L'élève",
        "personnel" => "Un membre du personnel",
        "import" => "Un import de fichier",
        "educonnect" => "EduConnect",
        "systeme" => "Le système",
        "ancien_etablissement" => "L'ancien établissement",
        "admission" => "Un dossier d'admission",
        "verification_campagne" => "Une campagne de vérification",
        _ => "Source inconnue",
    }
}

/// Libellé d'un champ du catalogue des propositions (le code brut est repris si le champ est inconnu).
pub fn libelle_champ(code: &str) -> String {
    match code {
        "nom_naissance" => "Nom de naissance",
        "nom_usage" => "Nom d'usage",
        "prenoms" => "Prénoms",
        "prenom_usage" => "Prénom d'usage",
        "sexe" => "Mention de sexe",
        "date_naissance" => "Date de naissance",
        "naissance_commune" => "Commune de naissance",
        "naissance_commune_cog" => "Code de la commune de naissance",
        "naissance_pays_cog" => "Pays de naissance",
        "naissance_lieu_etranger" => "Lieu de naissance à l'étranger",
        "ine" => "INE",
        "siecle_eleve" => "Identifiant élève SIECLE",
        "onde" => "Identifiant ONDE",
        "photo" => "Photo d'identité",
        "email_eleve" => "Adresse e-mail de l'élève",
        "mobile_eleve" => "Numéro de mobile de l'élève",
        autre => return autre.to_string(),
    }
    .to_string()
}

/// Valeur JSON d'un champ, lisible : texte, liste de prénoms, dates `AAAA-MM-JJ` en français,
/// `null` = « (aucune valeur) ».
pub fn valeur_affichee(champ: &str, v: &Value) -> String {
    match v {
        Value::Null => "(aucune valeur)".to_string(),
        Value::String(s) if champ == "date_naissance" => date_iso_fr(s),
        Value::String(s) if champ == "sexe" => match s.as_str() {
            "M" => "Masculin".to_string(),
            "F" => "Féminin".to_string(),
            autre => autre.to_string(),
        },
        Value::String(s) if s.trim().is_empty() => "(vide)".to_string(),
        Value::String(s) => s.clone(),
        Value::Array(l) => l
            .iter()
            .map(|x| valeur_affichee(champ, x))
            .collect::<Vec<_>>()
            .join(", "),
        Value::Bool(true) => "Oui".to_string(),
        Value::Bool(false) => "Non".to_string(),
        autre => autre.to_string(),
    }
}

/// `2012-03-14` → `14/03/2012` ; tout autre texte est repris tel quel.
pub fn date_iso_fr(s: &str) -> String {
    let p: Vec<&str> = s.split('-').collect();
    match p.as_slice() {
        [a, m, j] if a.len() == 4 && m.len() == 2 && j.len() == 2 => format!("{j}/{m}/{a}"),
        _ => s.to_string(),
    }
}

/// Le champ touche à l'état civil (nom, prénoms, sexe, naissance) : la décision demande alors la nature
/// de la modification et un motif codé. Les noms et prénoms d'usage, les identifiants et les
/// coordonnées n'en demandent pas (le serveur reste juge et répond par un message).
pub fn est_etat_civil(champ: &str) -> bool {
    matches!(
        champ,
        "nom_naissance"
            | "prenoms"
            | "sexe"
            | "date_naissance"
            | "naissance_commune"
            | "naissance_commune_cog"
            | "naissance_pays_cog"
            | "naissance_lieu_etranger"
    )
}

/// Listes fermées de la décision, **copiées du serveur** (`domain-eleve`) ; un test d'`ent-api` ne les
/// couvre pas : le serveur refuse tout code inconnu et l'écran affiche son message.
pub const NATURES: [(&str, &str); 2] = [
    (
        "correction",
        "Correction (la valeur était fausse depuis le début)",
    ),
    (
        "changement_etat_civil",
        "Changement réel d'état civil (pièce exigée)",
    ),
];

pub const MOTIFS_CORRECTION: [(&str, &str); 6] = [
    ("faute_de_frappe", "Faute de frappe"),
    ("casse_accents", "Majuscules ou accents"),
    ("erreur_de_transcription", "Erreur de transcription"),
    ("d_apres_piece", "D'après une pièce"),
    ("erreur_d_import", "Erreur d'import"),
    ("autre", "Autre (à préciser)"),
];

pub const MOTIFS_CHANGEMENT: [(&str, &str); 7] = [
    ("decision_etat_civil", "Décision d'état civil"),
    ("adoption", "Adoption"),
    ("changement_prenom", "Changement de prénom"),
    (
        "changement_mention_sexe",
        "Changement de la mention de sexe",
    ),
    ("reconnaissance", "Reconnaissance"),
    ("protection", "Protection"),
    ("autre", "Autre (à préciser)"),
];

pub const MOTIFS_REFUS: [(&str, &str); 6] = [
    (
        "a_corriger_dans_la_source",
        "À corriger dans la source (SIECLE, ONDE…)",
    ),
    ("piece_insuffisante", "Pièce insuffisante"),
    ("valeur_incorrecte", "Valeur incorrecte"),
    ("deja_traite", "Déjà traité"),
    ("hors_perimetre", "Hors périmètre"),
    ("autre", "Autre (à préciser)"),
];

/// Motifs proposés pour une nature donnée.
pub fn motifs_de_nature(nature: &str) -> Vec<(String, String)> {
    let l: &[(&str, &str)] = if nature == "changement_etat_civil" {
        &MOTIFS_CHANGEMENT
    } else {
        &MOTIFS_CORRECTION
    };
    l.iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect()
}

pub fn libelle_refus(code: &str) -> String {
    match code {
        "remplacee" => return "Remplacée par une proposition plus récente".to_string(),
        "retiree" => return "Retirée par le déposant".to_string(),
        "expiree" => return "Expirée sans décision".to_string(),
        _ => {}
    }
    MOTIFS_REFUS
        .iter()
        .find(|(c, _)| *c == code)
        .map_or_else(|| code.to_string(), |(_, l)| (*l).to_string())
}

/// Ce que le secrétariat a coché pour une décision : un champ par ligne, coché ou non.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChoixChamp {
    pub champ: String,
    pub accepte: bool,
}

/// Saisie de la boîte de décision (tout en texte, comme les champs de la page).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaisieDecision {
    pub choix: Vec<ChoixChamp>,
    pub nature: String,
    pub motif_code: String,
    pub motif: String,
    pub refus_code: String,
    pub refus_motif: String,
}

/// Champs encore à décider d'une proposition (les autres l'ont déjà été).
pub fn champs_a_decider(p: &PropositionDto) -> Vec<&ChampPropositionDto> {
    p.champs
        .iter()
        .filter(|c| c.decision == "en_attente")
        .collect()
}

/// Décision préparée pour l'envoi, ou le message à afficher dans le formulaire. Les contrôles ici ne
/// sont que de la politesse (champ obligatoire vide) : le serveur refait tous les siens.
pub fn preparer_decision(
    s: &SaisieDecision,
    proposition: &PropositionDto,
) -> Result<DecisionPropositionBody, String> {
    if s.choix.is_empty() {
        return Err("Cette proposition n'a plus de champ à décider.".to_string());
    }
    let acceptes: Vec<String> = s
        .choix
        .iter()
        .filter(|c| c.accepte)
        .map(|c| c.champ.clone())
        .collect();
    let refus = s.choix.iter().any(|c| !c.accepte);
    let mut corps = DecisionPropositionBody {
        champs_acceptes: acceptes.clone(),
        ..Default::default()
    };
    if refus {
        let code = s.refus_code.trim();
        if code.is_empty() {
            return Err("Choisissez le motif du refus : il sera visible du déposant.".to_string());
        }
        let precision = s.refus_motif.trim();
        if code == "autre" && precision.is_empty() {
            return Err("Le motif « autre » demande une précision.".to_string());
        }
        corps.refus_code = Some(code.to_string());
        corps.refus_motif = (!precision.is_empty()).then(|| precision.to_string());
    }
    if acceptes.iter().any(|c| est_etat_civil(c)) {
        let nature = s.nature.trim();
        if nature.is_empty() {
            return Err(
                "Indiquez s'il s'agit d'une correction ou d'un changement d'état civil."
                    .to_string(),
            );
        }
        let motif = s.motif_code.trim();
        if motif.is_empty() {
            return Err("Choisissez le motif de la modification de l'état civil.".to_string());
        }
        let precision = s.motif.trim();
        if motif == "autre" && precision.is_empty() {
            return Err("Le motif « autre » demande une précision.".to_string());
        }
        if nature == "changement_etat_civil" && proposition.piece_document_id.is_none() {
            return Err(
                "Un changement d'état civil exige une pièce justificative : refusez la proposition ou demandez le dépôt d'une pièce."
                    .to_string(),
            );
        }
        corps.nature = Some(nature.to_string());
        corps.motif_code = Some(motif.to_string());
        corps.motif = (!precision.is_empty()).then(|| precision.to_string());
        if nature == "changement_etat_civil" {
            corps.piece_document_id = proposition.piece_document_id;
        }
    }
    Ok(corps)
}

/// Phrase de confirmation lue après une décision.
pub fn confirmation_decision(acceptes: usize, refuses: usize) -> String {
    match (acceptes, refuses) {
        (a, 0) => format!("{a} champ{} accepté{}.", pluriel(a), pluriel(a)),
        (0, r) => format!("{r} champ{} refusé{}.", pluriel(r), pluriel(r)),
        (a, r) => format!(
            "{a} champ{} accepté{}, {r} refusé{}.",
            pluriel(a),
            pluriel(a),
            pluriel(r)
        ),
    }
}

fn pluriel(n: usize) -> &'static str {
    if n > 1 {
        "s"
    } else {
        ""
    }
}

pub fn resume_file(n: usize, statut: &str) -> String {
    match (n, statut) {
        (0, "en_attente") => "Aucune proposition à traiter".to_string(),
        (0, _) => "Aucune proposition".to_string(),
        (1, "en_attente") => "1 proposition à traiter".to_string(),
        (1, _) => "1 proposition".to_string(),
        (n, "en_attente") => format!("{n} propositions à traiter"),
        (n, _) => format!("{n} propositions"),
    }
}

// ───────────────────────────── Doublons ─────────────────────────────

pub const MOTIFS_NON_DOUBLON: [(&str, &str); 4] = [
    ("jumeaux", "Ce sont des jumeaux"),
    ("homonymes", "Ce sont des homonymes"),
    ("fratrie", "Ce sont un frère et une sœur"),
    ("autre", "Autre raison"),
];

pub fn libelle_raison_doublon(code: &str) -> String {
    match code {
        "ine_identique" => "Même INE",
        "identite_exacte" => "Nom, prénom et date de naissance identiques",
        "nom_prenom_proches" => "Nom et prénom très proches",
        "meme_naissance" => "Même date de naissance",
        "ine_different" => "INE différents",
        "nom_prenom_exacts" => "Nom et prénom identiques",
        "nom_et_prenom_inverses" => "Nom et prénom inversés",
        "naissance_proche" => "Dates de naissance proches",
        "naissance_inconnue" => "Date de naissance inconnue d'un côté",
        autre => return autre.replace('_', " "),
    }
    .to_string()
}

/// Force du rapprochement, en mots (la couleur ne porte jamais seule l'information).
pub fn libelle_score(score: u8) -> &'static str {
    match score {
        90..=u8::MAX => "Très probable",
        75..=89 => "Probable",
        _ => "Possible",
    }
}

pub fn ton_score(score: u8) -> TonEtat {
    match score {
        90..=u8::MAX => TonEtat::Mal,
        75..=89 => TonEtat::Avertissement,
        _ => TonEtat::Info,
    }
}

/// Une paire se lit « A et B » (prénom, nom en capitales).
pub fn designation_comparaison(e: &EleveComparaisonDto) -> String {
    format!("{} {}", e.prenom.trim(), e.nom.trim().to_uppercase())
        .trim()
        .to_string()
}

/// Libellé du statut d'un élève (valeurs de `ent_eleve.status`).
pub fn libelle_statut_eleve(statut: &str) -> &'static str {
    match statut {
        "actif" => "Scolarisé",
        "preinscrit" => "Préinscrit",
        "sorti" => "Sorti de l'établissement",
        _ => "Statut inconnu",
    }
}

/// « 14/03/2012 » : une date de naissance se lit en chiffres, sans jour de la semaine.
pub fn date_naissance_fr(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

pub fn titre_paire(d: &DoublonDto) -> String {
    format!(
        "{} et {}",
        designation_comparaison(&d.a),
        designation_comparaison(&d.b)
    )
}

pub fn resume_doublons(n: usize) -> String {
    match n {
        0 => "Aucun doublon à examiner".to_string(),
        1 => "1 paire à examiner".to_string(),
        n => format!("{n} paires à examiner"),
    }
}

/// Bilan de la détection, en une phrase.
pub fn phrase_bilan(paires: usize, nouvelles: usize, obsoletes: usize) -> String {
    format!(
        "Détection terminée : {paires} paire{} au total, {nouvelles} nouvelle{}, {obsoletes} devenue{} sans objet.",
        if paires > 1 { "s" } else { "" },
        if nouvelles > 1 { "s" } else { "" },
        if obsoletes > 1 { "s" } else { "" },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use serde_json::json;
    use uuid::Uuid;

    fn proposition(champs: &[(&str, &str)], piece: bool) -> PropositionDto {
        PropositionDto {
            id: Uuid::nil(),
            eleve_id: Some(Uuid::nil()),
            cible: "identite".into(),
            source: "famille".into(),
            origine: None,
            depose_par: None,
            piece_document_id: piece.then(Uuid::nil),
            commentaire: None,
            statut: "en_attente".into(),
            regle_auto: None,
            decision_code: None,
            decision_motif: None,
            decide_le: None,
            cree_le: Utc::now(),
            expire_le: None,
            champs: champs
                .iter()
                .map(|(c, d)| ChampPropositionDto {
                    champ: (*c).into(),
                    actuel: Some(json!("x")),
                    propose: json!("y"),
                    decision: (*d).into(),
                })
                .collect(),
        }
    }

    fn saisie(choix: &[(&str, bool)]) -> SaisieDecision {
        SaisieDecision {
            choix: choix
                .iter()
                .map(|(c, a)| ChoixChamp {
                    champ: (*c).into(),
                    accepte: *a,
                })
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn valeurs_lisibles() {
        assert_eq!(
            valeur_affichee("date_naissance", &json!("2012-03-14")),
            "14/03/2012"
        );
        assert_eq!(valeur_affichee("sexe", &json!("F")), "Féminin");
        assert_eq!(
            valeur_affichee("prenoms", &json!(["Léa", "Rose"])),
            "Léa, Rose"
        );
        assert_eq!(
            valeur_affichee("nom_usage", &Value::Null),
            "(aucune valeur)"
        );
        assert_eq!(valeur_affichee("nom_usage", &json!("  ")), "(vide)");
        assert_eq!(date_iso_fr("pas une date"), "pas une date");
    }

    #[test]
    fn champ_inconnu_garde_son_code() {
        assert_eq!(libelle_champ("ine"), "INE");
        assert_eq!(libelle_champ("zzz"), "zzz");
    }

    #[test]
    fn tout_accepter_sans_etat_civil_ne_demande_rien() {
        let p = proposition(&[("email_eleve", "en_attente")], false);
        let c = preparer_decision(&saisie(&[("email_eleve", true)]), &p).unwrap();
        assert_eq!(c.champs_acceptes, vec!["email_eleve"]);
        assert!(c.nature.is_none() && c.motif_code.is_none() && c.refus_code.is_none());
    }

    #[test]
    fn un_refus_exige_son_motif() {
        let p = proposition(&[("email_eleve", "en_attente")], false);
        let mut s = saisie(&[("email_eleve", false)]);
        assert!(preparer_decision(&s, &p)
            .unwrap_err()
            .contains("motif du refus"));
        s.refus_code = "autre".into();
        assert!(preparer_decision(&s, &p).unwrap_err().contains("précision"));
        s.refus_motif = " adresse invalide ".into();
        let c = preparer_decision(&s, &p).unwrap();
        assert!(c.champs_acceptes.is_empty());
        assert_eq!(c.refus_code.as_deref(), Some("autre"));
        assert_eq!(c.refus_motif.as_deref(), Some("adresse invalide"));
    }

    #[test]
    fn etat_civil_exige_nature_et_motif() {
        let p = proposition(&[("nom_naissance", "en_attente")], false);
        let mut s = saisie(&[("nom_naissance", true)]);
        assert!(preparer_decision(&s, &p)
            .unwrap_err()
            .contains("correction"));
        s.nature = "correction".into();
        assert!(preparer_decision(&s, &p).unwrap_err().contains("motif"));
        s.motif_code = "faute_de_frappe".into();
        let c = preparer_decision(&s, &p).unwrap();
        assert_eq!(c.nature.as_deref(), Some("correction"));
        assert_eq!(c.motif_code.as_deref(), Some("faute_de_frappe"));
        assert!(c.piece_document_id.is_none());
    }

    #[test]
    fn changement_d_etat_civil_reprend_la_piece_du_depot() {
        let sans = proposition(&[("prenoms", "en_attente")], false);
        let mut s = saisie(&[("prenoms", true)]);
        s.nature = "changement_etat_civil".into();
        s.motif_code = "changement_prenom".into();
        assert!(preparer_decision(&s, &sans).unwrap_err().contains("pièce"));
        let avec = proposition(&[("prenoms", "en_attente")], true);
        let c = preparer_decision(&s, &avec).unwrap();
        assert_eq!(c.piece_document_id, avec.piece_document_id);
    }

    #[test]
    fn decision_mixte_accepte_et_refuse() {
        let p = proposition(
            &[
                ("email_eleve", "en_attente"),
                ("mobile_eleve", "en_attente"),
            ],
            false,
        );
        let mut s = saisie(&[("email_eleve", true), ("mobile_eleve", false)]);
        s.refus_code = "valeur_incorrecte".into();
        let c = preparer_decision(&s, &p).unwrap();
        assert_eq!(c.champs_acceptes, vec!["email_eleve"]);
        assert_eq!(c.refus_code.as_deref(), Some("valeur_incorrecte"));
        assert_eq!(confirmation_decision(1, 1), "1 champ accepté, 1 refusé.");
        assert_eq!(confirmation_decision(2, 0), "2 champs acceptés.");
        assert_eq!(confirmation_decision(0, 3), "3 champs refusés.");
    }

    #[test]
    fn rien_a_decider() {
        let p = proposition(&[("ine", "acceptee")], false);
        assert!(champs_a_decider(&p).is_empty());
        assert!(preparer_decision(&saisie(&[]), &p).is_err());
    }

    #[test]
    fn les_listes_fermees_sont_sans_doublon_et_finissent_par_autre() {
        for l in [
            &MOTIFS_CORRECTION[..],
            &MOTIFS_CHANGEMENT[..],
            &MOTIFS_REFUS[..],
        ] {
            let mut codes: Vec<_> = l.iter().map(|(c, _)| *c).collect();
            assert_eq!(codes.last(), Some(&"autre"));
            codes.sort_unstable();
            codes.dedup();
            assert_eq!(codes.len(), l.len());
        }
        assert_eq!(motifs_de_nature("changement_etat_civil").len(), 7);
        assert_eq!(motifs_de_nature("correction").len(), 6);
        assert_eq!(libelle_refus("piece_insuffisante"), "Pièce insuffisante");
        assert_eq!(libelle_refus("inconnu"), "inconnu");
    }

    #[test]
    fn libelles_de_file() {
        assert_eq!(resume_file(0, "en_attente"), "Aucune proposition à traiter");
        assert_eq!(resume_file(1, ""), "1 proposition");
        assert_eq!(resume_file(4, "en_attente"), "4 propositions à traiter");
        assert_eq!(libelle_statut_proposition("expiree"), "Expirée");
        assert_eq!(ton_statut_proposition("refusee"), TonEtat::Mal);
    }

    #[test]
    fn doublons_en_mots() {
        assert_eq!(libelle_score(95), "Très probable");
        assert_eq!(libelle_score(80), "Probable");
        assert_eq!(libelle_score(60), "Possible");
        assert_eq!(libelle_raison_doublon("ine_identique"), "Même INE");
        assert_eq!(libelle_raison_doublon("autre_raison"), "autre raison");
        assert_eq!(resume_doublons(2), "2 paires à examiner");
        assert!(phrase_bilan(1, 1, 0).contains("1 paire au total, 1 nouvelle, 0 devenue"));
        assert_eq!(MOTIFS_NON_DOUBLON.len(), 4);
        assert_eq!(libelle_statut_eleve("sorti"), "Sorti de l'établissement");
        assert_eq!(
            date_naissance_fr(NaiveDate::from_ymd_opt(2012, 3, 4).unwrap()),
            "04/03/2012"
        );
    }
}
