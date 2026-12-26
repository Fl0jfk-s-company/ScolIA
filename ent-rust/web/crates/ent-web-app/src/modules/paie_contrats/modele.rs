//! Logique d'écran pure des salariés et contrats de paie (socle 49) : libellés, saisies (quotité, durée, montant),
//! corps de la préparation d'un contrat. Aucune règle métier : le serveur reste l'autorité (types, motifs, dates, droits,
//! séparation préparation / signature).

use chrono::NaiveDate;
use ent_types::paie_rh::{ContratDto, DocumentRhDto, PieceAttendueDto};
use ent_web_ui::TonEtat;

use crate::noyau::temps::a_paris;
use serde_json::{json, Value};

/// Types de contrat proposés (liste fermée du serveur).
pub const TYPES_CONTRAT: [(&str, &str); 5] = [
    ("cdi", "CDI"),
    ("cdd", "CDD"),
    ("alternance", "Alternance"),
    ("vacation", "Vacation"),
    ("autre", "Autre"),
];

/// Motifs de CDD proposés. « Remplacement » exige de désigner le salarié remplacé.
pub const MOTIFS_CDD: [(&str, &str); 5] = [
    ("remplacement", "Remplacement d'un salarié"),
    (
        "accroissement_temporaire",
        "Accroissement temporaire d'activité",
    ),
    ("saisonnier", "Emploi saisonnier"),
    ("usage", "Contrat d'usage"),
    ("objet_defini", "Objet défini"),
];

pub fn libelle_type(code: &str) -> &'static str {
    match code {
        "cdi" => "CDI",
        "cdd" => "CDD",
        "alternance" => "Alternance",
        "vacation" => "Vacation",
        _ => "Autre contrat",
    }
}

pub fn libelle_etat(code: &str) -> &'static str {
    match code {
        "prepare" => "À signer",
        "signe" => "Signé",
        "en_cours" => "En cours",
        "termine" => "Terminé",
        "rompu" => "Rompu",
        "annule" => "Annulé",
        _ => "État inconnu",
    }
}

pub fn ton_etat(code: &str) -> TonEtat {
    match code {
        "prepare" => TonEtat::Avertissement,
        "signe" | "en_cours" => TonEtat::Ok,
        "rompu" => TonEtat::Mal,
        _ => TonEtat::Neutre,
    }
}

/// Un contrat se signe tant qu'il est « à signer » et seulement avec le droit de signature.
pub fn peut_signer(c: &ContratDto, droit_signer: bool) -> bool {
    droit_signer && c.etat == "prepare"
}

pub fn phrase_date(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

/// « Du 01/09/2026 », « Du 01/09/2026 au 30/06/2027 ».
pub fn phrase_periode(du: NaiveDate, au: Option<NaiveDate>) -> String {
    match au {
        Some(a) => format!("Du {} au {}", phrase_date(du), phrase_date(a)),
        None => format!("Depuis le {}", phrase_date(du)),
    }
}

/// Points de base → « 80 % », « 82,5 % ».
pub fn phrase_quotite(bps: i32) -> String {
    let (e, d) = (bps / 100, bps % 100);
    match d {
        0 => format!("{e} %"),
        d if d % 10 == 0 => format!("{e},{} %", d / 10),
        d => format!("{e},{d:02} %"),
    }
}

/// Minutes hebdomadaires → « 35 h », « 17 h 30 », « 45 min ».
pub fn phrase_duree(minutes: i32) -> String {
    let (h, m) = (minutes / 60, minutes % 60);
    match (h, m) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m:02}"),
    }
}

/// Centimes → « 1 825,00 € » (espace insécable fine avant le symbole non nécessaire : texte simple).
pub fn euros(centimes: i64) -> String {
    let signe = if centimes < 0 { "-" } else { "" };
    let a = centimes.unsigned_abs();
    let entier = (a / 100).to_string();
    let mut g = String::new();
    for (i, c) in entier.chars().enumerate() {
        if i > 0 && (entier.len() - i).is_multiple_of(3) {
            g.push(' ');
        }
        g.push(c);
    }
    format!("{signe}{g},{:02} €", a % 100)
}

fn normaliser(s: &str) -> String {
    s.trim().replace(',', ".").replace(' ', "")
}

/// Nombre décimal positif de 0 à 2 décimales → centièmes (« 80 » → 8000, « 82,5 » → 8250). Sans flottant.
fn centiemes(s: &str) -> Option<i64> {
    let n = normaliser(s);
    let (e, d) = match n.split_once('.') {
        Some((e, d)) => (e, d),
        None => (n.as_str(), ""),
    };
    if e.is_empty()
        || d.len() > 2
        || !e.chars().all(|c| c.is_ascii_digit())
        || !d.chars().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let dec: i64 = format!("{d:0<2}").parse().ok()?;
    e.parse::<i64>().ok()?.checked_mul(100)?.checked_add(dec)
}

/// Quotité saisie en pourcentage (« 80 », « 82,5 ») → points de base, de 1 % à 100 %.
pub fn analyser_quotite(s: &str) -> Result<i32, String> {
    let c = centiemes(s).ok_or("Quotité invalide : saisissez un pourcentage, par exemple 80.")?;
    if !(100..=10_000).contains(&c) {
        return Err("La quotité doit être comprise entre 1 % et 100 %.".to_string());
    }
    Ok(c as i32)
}

/// Durée hebdomadaire saisie (« 35 », « 17,5 », « 17h30 », « 17:30 ») → minutes ; vide = non renseignée.
pub fn analyser_duree(s: &str) -> Result<Option<i32>, String> {
    let t = s.trim().to_lowercase();
    if t.is_empty() {
        return Ok(None);
    }
    let invalide = || "Durée invalide : saisissez par exemple 35, 17,5 ou 17h30.".to_string();
    let minutes = if let Some((h, m)) = t.split_once([':', 'h']) {
        let h: i32 = h.trim().parse().map_err(|_| invalide())?;
        let m: i32 = if m.trim().is_empty() {
            0
        } else {
            m.trim().parse().map_err(|_| invalide())?
        };
        if !(0..60).contains(&m) {
            return Err(invalide());
        }
        h.checked_mul(60)
            .and_then(|x| x.checked_add(m))
            .ok_or_else(invalide)?
    } else {
        let c = centiemes(&t).ok_or_else(invalide)?;
        (c * 60 / 100) as i32
    };
    if !(1..=60 * 60).contains(&minutes) {
        return Err(
            "La durée hebdomadaire doit être comprise entre 1 minute et 60 heures.".to_string(),
        );
    }
    Ok(Some(minutes))
}

/// Montant saisi en euros (« 1825 », « 1 825,50 ») → centimes, strictement positif.
pub fn analyser_euros(s: &str) -> Result<i64, String> {
    let c = centiemes(s)
        .ok_or("Montant invalide : saisissez un montant en euros, par exemple 1825,50.")?;
    if c <= 0 {
        return Err("Le montant doit être supérieur à zéro.".to_string());
    }
    Ok(c)
}

/// Date saisie dans un champ `date` natif (AAAA-MM-JJ).
pub fn analyser_date(s: &str, quoi: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d")
        .map_err(|_| format!("{quoi} : choisissez une date."))
}

/// Les saisies du formulaire de préparation d'un contrat, telles qu'à l'écran.
#[derive(Clone, Debug, Default)]
pub struct SaisieContrat {
    pub type_contrat: String,
    pub motif_cdd: String,
    /// Motif « remplacement » seulement : le salarié remplacé.
    pub remplace: String,
    pub du: String,
    pub au: String,
    pub quotite: String,
    pub duree: String,
}

/// Corps de `POST /rh/salaries/{id}/contrats`. Contrôle seulement la forme ; le serveur juge le fond (motif, terme, essai).
pub fn corps_preparation(s: &SaisieContrat) -> Result<Value, String> {
    if !TYPES_CONTRAT.iter().any(|(c, _)| *c == s.type_contrat) {
        return Err("Choisissez le type de contrat.".to_string());
    }
    let cdd = s.type_contrat == "cdd";
    if cdd && !MOTIFS_CDD.iter().any(|(c, _)| *c == s.motif_cdd) {
        return Err("Un CDD exige un motif.".to_string());
    }
    let remplace = if cdd && s.motif_cdd == "remplacement" {
        Some(
            s.remplace
                .parse::<uuid::Uuid>()
                .map_err(|_| "Un CDD de remplacement désigne le salarié remplacé.".to_string())?,
        )
    } else {
        None
    };
    let du = analyser_date(&s.du, "Début du contrat")?;
    let au = if s.au.trim().is_empty() {
        None
    } else {
        Some(analyser_date(&s.au, "Fin du contrat")?)
    };
    if let Some(a) = au {
        if a < du {
            return Err("La fin du contrat précède son début.".to_string());
        }
    }
    let quotite = analyser_quotite(&s.quotite)?;
    let duree = analyser_duree(&s.duree)?;
    Ok(json!({
        "type_contrat": s.type_contrat,
        "motif_cdd": cdd.then_some(s.motif_cdd.as_str()),
        "remplace_salarie_id": remplace,
        "du": du,
        "au": au,
        "quotite_bps": quotite,
        "duree_hebdo_minutes": duree,
    }))
}

/// Objets d'avenant (liste fermée du serveur).
pub const OBJETS_AVENANT: [(&str, &str); 6] = [
    ("quotite", "Quotité"),
    ("poste", "Poste"),
    ("classification", "Classification"),
    ("remuneration", "Rémunération"),
    ("duree", "Durée (nouveau terme)"),
    ("autre", "Autre"),
];

/// Motifs de fin de contrat (liste fermée du serveur).
pub const MOTIFS_FIN: [(&str, &str); 8] = [
    ("echeance_terme", "Arrivée du terme (CDD)"),
    ("demission", "Démission"),
    ("licenciement", "Licenciement"),
    ("rupture_conventionnelle", "Rupture conventionnelle"),
    ("rupture_periode_essai", "Rupture en période d'essai"),
    ("rupture_anticipee_cdd", "Rupture anticipée de CDD"),
    ("depart_retraite", "Départ à la retraite"),
    ("autre", "Autre"),
];

pub fn libelle_objet(code: &str) -> &'static str {
    OBJETS_AVENANT
        .iter()
        .find(|(c, _)| *c == code)
        .map_or("Avenant", |(_, l)| l)
}

/// Un avenant se prépare, et un contrat se termine, tant que le contrat est signé ou en cours.
pub fn contrat_vivant(c: &ContratDto) -> bool {
    matches!(c.etat.as_str(), "signe" | "en_cours")
}

/// Corps de `POST /rh/salaries` : la forme seulement (NIR de 15 caractères ; le serveur contrôle la clé).
pub fn controler_enrolement(
    agent: &str,
    employeur: &str,
    matricule: &str,
    nir: &str,
) -> Result<(uuid::Uuid, uuid::Uuid, String, String), String> {
    let agent = agent
        .parse()
        .map_err(|_| "Choisissez l'agent.".to_string())?;
    let employeur = employeur
        .parse()
        .map_err(|_| "Choisissez l'employeur.".to_string())?;
    let matricule = matricule.trim();
    if matricule.is_empty() || matricule.chars().count() > 40 {
        return Err("Le matricule est obligatoire (40 caractères au plus).".to_string());
    }
    let nir: String = nir.chars().filter(|c| !c.is_whitespace()).collect();
    if nir.chars().count() != 15 || !nir.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err("Le numéro de sécurité sociale compte 15 caractères.".to_string());
    }
    Ok((agent, employeur, matricule.to_string(), nir))
}

#[derive(Clone, Debug, Default)]
pub struct SaisieAvenant {
    pub effet_le: String,
    pub objet: String,
    pub quotite: String,
    pub nouveau_terme: String,
}

/// Corps de `POST /rh/contrats/{id}/avenants` : la quotité n'accompagne qu'un avenant de quotité, le terme qu'un avenant de durée.
pub fn corps_avenant(s: &SaisieAvenant) -> Result<Value, String> {
    if !OBJETS_AVENANT.iter().any(|(c, _)| *c == s.objet) {
        return Err("Choisissez l'objet de l'avenant.".to_string());
    }
    let effet = analyser_date(&s.effet_le, "Date d'effet")?;
    let quotite = if s.objet == "quotite" {
        Some(analyser_quotite(&s.quotite)?)
    } else {
        None
    };
    let terme = if s.objet == "duree" {
        Some(analyser_date(&s.nouveau_terme, "Nouveau terme")?)
    } else {
        None
    };
    Ok(json!({
        "effet_le": effet,
        "objet": s.objet,
        "nouvelle_quotite_bps": quotite,
        "nouveau_terme": terme,
    }))
}

/// Fin de contrat : date et motif de la liste fermée.
pub fn controler_fin(fin_le: &str, motif: &str) -> Result<NaiveDate, String> {
    if !MOTIFS_FIN.iter().any(|(c, _)| *c == motif) {
        return Err("Choisissez le motif de fin de contrat.".to_string());
    }
    analyser_date(fin_le, "Date de fin")
}

/// Natures de pièces du dossier d'embauche (liste fermée du serveur).
pub const NATURES_PIECE: [(&str, &str); 10] = [
    ("identite", "Pièce d'identité"),
    ("titre_sejour", "Titre de séjour"),
    ("carte_vitale", "Carte vitale"),
    ("rib", "RIB"),
    ("diplome", "Diplôme"),
    ("casier_b3", "Extrait de casier judiciaire (B3)"),
    ("justificatif_domicile", "Justificatif de domicile"),
    ("contrat_signe", "Contrat signé"),
    ("photo_identite", "Photo d'identité"),
    ("attestation_formation", "Attestation de formation"),
];

pub fn libelle_piece(code: &str) -> String {
    NATURES_PIECE
        .iter()
        .find(|(c, _)| *c == code)
        .map_or_else(|| "Pièce".to_string(), |(_, l)| (*l).to_string())
}

/// Résumé de complétude du dossier : ce qui manque et ce qui est échu, dit en clair.
pub fn phrase_completude(manquantes: &[String], expirees: &[String], complet: bool) -> String {
    if complet {
        return "Dossier complet.".to_string();
    }
    let liste = |l: &[String]| {
        l.iter()
            .map(|c| libelle_piece(c))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut p = Vec::new();
    if !manquantes.is_empty() {
        p.push(format!("Pièces manquantes : {}.", liste(manquantes)));
    }
    if !expirees.is_empty() {
        p.push(format!("Pièces échues : {}.", liste(expirees)));
    }
    if p.is_empty() {
        p.push("Dossier incomplet.".to_string());
    }
    p.join(" ")
}

/// Dépôt d'une pièce : nature de la liste fermée, référence du document RH de l'agent, dates facultatives.
pub fn controler_piece(
    nature: &str,
    document: &str,
    valide_du: &str,
    expire_le: &str,
) -> Result<(uuid::Uuid, Option<NaiveDate>, Option<NaiveDate>), String> {
    if !NATURES_PIECE.iter().any(|(c, _)| *c == nature) {
        return Err("Choisissez la nature de la pièce.".to_string());
    }
    let doc = document
        .trim()
        .parse()
        .map_err(|_| "Choisissez le document RH à rattacher.".to_string())?;
    let optionnelle = |s: &str, q: &str| {
        if s.trim().is_empty() {
            Ok(None)
        } else {
            analyser_date(s, q).map(Some)
        }
    };
    let du = optionnelle(valide_du, "Valable à partir du")?;
    let fin = optionnelle(expire_le, "Expire le")?;
    if let (Some(d), Some(f)) = (du, fin) {
        if f < d {
            return Err("La pièce ne peut pas expirer avant d'être valable.".to_string());
        }
    }
    Ok((doc, du, fin))
}

/// Intitulé d'un document RH téléversé : 1 à 200 caractères, jamais le nom du fichier (le serveur reste juge).
pub fn controler_titre_document(titre: &str) -> Result<String, String> {
    let t = titre.trim();
    if t.is_empty() {
        return Err("Donnez un intitulé au document.".to_string());
    }
    if t.chars().count() > 200 || t.chars().any(char::is_control) {
        return Err("L'intitulé du document doit faire 200 caractères au plus.".to_string());
    }
    Ok(t.to_string())
}

pub fn libelle_etat_document(code: &str) -> &'static str {
    match code {
        "depose" => "Déposé",
        "emis" => "Émis",
        "accepte" => "Accepté",
        "verse" => "Versé",
        _ => "État inconnu",
    }
}

/// « Diplôme master (déposé le 19/12/2026), rattaché : Diplôme ».
pub fn phrase_document(d: &DocumentRhDto) -> String {
    let base = format!(
        "{} ({} le {})",
        d.titre,
        libelle_etat_document(&d.etat).to_lowercase(),
        phrase_date(a_paris(d.depose_le).date())
    );
    match &d.nature_piece {
        Some(n) => format!("{base}, rattaché : {}", libelle_piece(n)),
        None => base,
    }
}

/// Les documents qui peuvent encore être rattachés au dossier (aucune pièce active ne s'appuie dessus), en liste de choix.
pub fn documents_rattachables(docs: &[DocumentRhDto]) -> Vec<(String, String)> {
    std::iter::once((String::new(), "Choisir…".to_string()))
        .chain(
            docs.iter()
                .filter(|d| d.nature_piece.is_none())
                .map(|d| (d.id.to_string(), phrase_document(d))),
        )
        .collect()
}

/// Choix possibles pour une nature de pièce attendue d'un type de contrat.
pub const CHOIX_PIECE_ATTENDUE: [(&str, &str); 3] = [
    ("non", "Non demandée"),
    ("facultative", "Facultative"),
    ("obligatoire", "Obligatoire"),
];

/// Choix actuel d'une nature de pièce d'après la liste enregistrée.
pub fn choix_piece_attendue(courantes: &[PieceAttendueDto], nature: &str) -> &'static str {
    match courantes.iter().find(|p| p.nature_piece == nature) {
        None => "non",
        Some(p) if p.obligatoire => "obligatoire",
        Some(_) => "facultative",
    }
}

/// Liste à envoyer au serveur depuis les choix de l'écran (nature, choix) : les natures « non demandées » sont omises.
pub fn pieces_depuis_choix(
    type_contrat: &str,
    choix: &[(String, String)],
) -> Result<Vec<PieceAttendueDto>, String> {
    if !TYPES_CONTRAT.iter().any(|(c, _)| *c == type_contrat) {
        return Err("Choisissez le type de contrat.".to_string());
    }
    let mut pieces = Vec::new();
    for (nature, c) in choix {
        if !NATURES_PIECE.iter().any(|(n, _)| n == nature) {
            return Err("Nature de pièce inconnue.".to_string());
        }
        match c.as_str() {
            "non" => {}
            "facultative" | "obligatoire" => pieces.push(PieceAttendueDto {
                nature_piece: nature.clone(),
                obligatoire: c == "obligatoire",
            }),
            _ => return Err("Choix de pièce inconnu.".to_string()),
        }
    }
    Ok(pieces)
}

/// Résumé en clair de la liste enregistrée : « 2 obligatoires (Pièce d'identité, RIB), 1 facultative (Diplôme). »
pub fn phrase_pieces_attendues(pieces: &[PieceAttendueDto]) -> String {
    if pieces.is_empty() {
        return "Aucune pièce attendue pour ce type de contrat.".to_string();
    }
    let liste = |obligatoire: bool| {
        pieces
            .iter()
            .filter(|p| p.obligatoire == obligatoire)
            .map(|p| libelle_piece(&p.nature_piece))
            .collect::<Vec<_>>()
    };
    let (ob, fa) = (liste(true), liste(false));
    let mut p = Vec::new();
    if !ob.is_empty() {
        p.push(format!(
            "{} obligatoire{} ({})",
            ob.len(),
            if ob.len() > 1 { "s" } else { "" },
            ob.join(", ")
        ));
    }
    if !fa.is_empty() {
        p.push(format!(
            "{} facultative{} ({})",
            fa.len(),
            if fa.len() > 1 { "s" } else { "" },
            fa.join(", ")
        ));
    }
    format!("{}.", p.join(", "))
}

/// Un renouvellement d'essai n'a de sens que sur un contrat vivant dont l'essai est en cours et pas déjà renouvelé.
pub fn peut_renouveler_essai(c: &ContratDto) -> bool {
    contrat_vivant(c) && c.essai_fin.is_some() && c.essai_renouvele_fin.is_none()
}

/// Un contrat « à signer » seul s'annule.
pub fn peut_annuler_contrat(c: &ContratDto) -> bool {
    c.etat == "prepare"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saisie() -> SaisieContrat {
        SaisieContrat {
            type_contrat: "cdi".into(),
            du: "2026-09-01".into(),
            quotite: "80".into(),
            duree: "28".into(),
            ..Default::default()
        }
    }

    #[test]
    fn quotites() {
        assert_eq!(analyser_quotite("80"), Ok(8000));
        assert_eq!(analyser_quotite("82,5"), Ok(8250));
        assert_eq!(analyser_quotite(" 100 "), Ok(10_000));
        assert!(analyser_quotite("0").is_err());
        assert!(analyser_quotite("101").is_err());
        assert!(analyser_quotite("abc").is_err());
        assert!(analyser_quotite("80,555").is_err());
        assert!(analyser_quotite("-5").is_err());
        assert_eq!(phrase_quotite(8000), "80 %");
        assert_eq!(phrase_quotite(8250), "82,5 %");
        assert_eq!(phrase_quotite(8205), "82,05 %");
    }

    #[test]
    fn durees() {
        assert_eq!(analyser_duree(""), Ok(None));
        assert_eq!(analyser_duree("35"), Ok(Some(2100)));
        assert_eq!(analyser_duree("17,5"), Ok(Some(1050)));
        assert_eq!(analyser_duree("17h30"), Ok(Some(1050)));
        assert_eq!(analyser_duree("17:30"), Ok(Some(1050)));
        assert_eq!(analyser_duree("7h"), Ok(Some(420)));
        assert!(analyser_duree("17h75").is_err());
        assert!(analyser_duree("0").is_err());
        assert!(analyser_duree("61").is_err());
        assert!(analyser_duree("x").is_err());
        assert_eq!(phrase_duree(2100), "35 h");
        assert_eq!(phrase_duree(1050), "17 h 30");
        assert_eq!(phrase_duree(45), "45 min");
    }

    #[test]
    fn montants() {
        assert_eq!(analyser_euros("1825"), Ok(182_500));
        assert_eq!(analyser_euros("1 825,50"), Ok(182_550));
        assert_eq!(analyser_euros("1825.5"), Ok(182_550));
        assert!(analyser_euros("0").is_err());
        assert!(analyser_euros("12,345").is_err());
        assert!(analyser_euros("").is_err());
        assert_eq!(euros(182_550), "1 825,50 €");
        assert_eq!(euros(5), "0,05 €");
    }

    #[test]
    fn etats_et_signature() {
        assert_eq!(libelle_etat("prepare"), "À signer");
        assert_eq!(ton_etat("rompu"), TonEtat::Mal);
        assert_eq!(libelle_type("alternance"), "Alternance");
        assert_eq!(libelle_type("zzz"), "Autre contrat");
        assert_eq!(
            phrase_periode(NaiveDate::from_ymd_opt(2026, 9, 1).unwrap(), None),
            "Depuis le 01/09/2026"
        );
    }

    #[test]
    fn corps_cdi() {
        let v = corps_preparation(&saisie()).unwrap();
        assert_eq!(v["type_contrat"], "cdi");
        assert_eq!(v["motif_cdd"], Value::Null);
        assert_eq!(v["quotite_bps"], 8000);
        assert_eq!(v["duree_hebdo_minutes"], 1680);
        assert_eq!(v["du"], "2026-09-01");
        assert_eq!(v["au"], Value::Null);
    }

    #[test]
    fn corps_cdd_et_refus() {
        let mut s = saisie();
        s.type_contrat = "cdd".into();
        assert!(corps_preparation(&s).is_err(), "un CDD exige un motif");
        s.motif_cdd = "saisonnier".into();
        s.au = "2026-08-31".into();
        assert!(corps_preparation(&s).unwrap_err().contains("précède"));
        s.au = "2027-06-30".into();
        let v = corps_preparation(&s).unwrap();
        assert_eq!(v["motif_cdd"], "saisonnier");
        assert_eq!(v["au"], "2027-06-30");
        s.type_contrat = "remplacement".into();
        assert!(corps_preparation(&s).is_err());
        let mut s = saisie();
        s.du = String::new();
        assert!(corps_preparation(&s).is_err());
        let mut s = saisie();
        s.motif_cdd = "saisonnier".into();
        assert_eq!(
            corps_preparation(&s).unwrap()["motif_cdd"],
            Value::Null,
            "motif ignoré hors CDD"
        );
    }

    #[test]
    fn signature_seulement_a_signer() {
        let mut c: ContratDto = serde_json::from_value(json!({
            "id": "00000000-0000-0000-0000-000000000001", "salarie_id": "00000000-0000-0000-0000-000000000002",
            "type_contrat": "cdi", "motif_cdd": null, "remplace_salarie_id": null, "du": "2026-09-01", "au": null,
            "terme_imprecis": false, "quotite_bps": 10000, "duree_hebdo_minutes": null, "anciennete_du": "2026-09-01",
            "essai_fin": null, "essai_renouvele_fin": null, "document_id": null, "etat": "prepare",
            "signe_salarie_le": null, "signe_employeur_le": null, "fin_le": null, "fin_motif": null,
            "quotite_effective_bps": 10000, "avenants": []
        })).unwrap();
        assert!(peut_signer(&c, true));
        assert!(!peut_signer(&c, false));
        c.etat = "signe".into();
        assert!(!peut_signer(&c, true));
    }

    #[test]
    fn enrolement() {
        let a = "00000000-0000-0000-0000-000000000001";
        assert!(controler_enrolement(a, a, "M1", "1 85 05 78 006 084 36").is_ok());
        assert!(controler_enrolement("", a, "M1", "185057800608436").is_err());
        assert!(controler_enrolement(a, "x", "M1", "185057800608436").is_err());
        assert!(controler_enrolement(a, a, " ", "185057800608436").is_err());
        assert!(controler_enrolement(a, a, "M1", "1234").is_err());
        assert!(controler_enrolement(a, a, "M1", "18505780060843é").is_err());
    }

    #[test]
    fn avenants() {
        let mut s = SaisieAvenant {
            effet_le: "2027-01-01".into(),
            objet: "quotite".into(),
            quotite: "60".into(),
            ..Default::default()
        };
        let v = corps_avenant(&s).unwrap();
        assert_eq!(v["nouvelle_quotite_bps"], 6000);
        assert_eq!(v["nouveau_terme"], Value::Null);
        s.quotite = String::new();
        assert!(corps_avenant(&s).is_err());
        s.objet = "duree".into();
        assert!(corps_avenant(&s).unwrap_err().contains("terme"));
        s.nouveau_terme = "2027-12-31".into();
        let v = corps_avenant(&s).unwrap();
        assert_eq!(v["nouveau_terme"], "2027-12-31");
        assert_eq!(v["nouvelle_quotite_bps"], Value::Null);
        s.objet = "poste".into();
        let v = corps_avenant(&s).unwrap();
        assert_eq!(
            v["nouveau_terme"],
            Value::Null,
            "le terme n'accompagne qu'un avenant de durée"
        );
        s.objet = "zzz".into();
        assert!(corps_avenant(&s).is_err());
        s.objet = "poste".into();
        s.effet_le = String::new();
        assert!(corps_avenant(&s).is_err());
        assert_eq!(libelle_objet("quotite"), "Quotité");
        assert_eq!(libelle_objet("x"), "Avenant");
    }

    #[test]
    fn fin_de_contrat() {
        assert!(controler_fin("2027-06-30", "demission").is_ok());
        assert!(controler_fin("2027-06-30", "faute").is_err());
        assert!(controler_fin("", "demission").is_err());
    }

    #[test]
    fn cdd_de_remplacement() {
        let autre = "00000000-0000-0000-0000-000000000009";
        let mut s = saisie();
        s.type_contrat = "cdd".into();
        s.motif_cdd = "remplacement".into();
        s.au = "2027-06-30".into();
        assert!(corps_preparation(&s).unwrap_err().contains("remplacé"));
        s.remplace = autre.into();
        let v = corps_preparation(&s).unwrap();
        assert_eq!(v["remplace_salarie_id"], autre);
        s.motif_cdd = "saisonnier".into();
        assert_eq!(
            corps_preparation(&s).unwrap()["remplace_salarie_id"],
            Value::Null
        );
    }

    #[test]
    fn pieces_et_completude() {
        let d = "00000000-0000-0000-0000-000000000001";
        assert!(controler_piece("rib", d, "", "").is_ok());
        assert!(controler_piece("zzz", d, "", "").is_err());
        assert!(controler_piece("rib", "x", "", "").is_err());
        assert!(controler_piece("rib", d, "2027-01-02", "2027-01-01").is_err());
        assert!(controler_piece("rib", d, "2027-01-01", "2027-12-31").is_ok());
        assert_eq!(phrase_completude(&[], &[], true), "Dossier complet.");
        let p = phrase_completude(&["rib".into()], &["identite".into()], false);
        assert!(p.contains("manquantes : RIB") && p.contains("échues : Pièce d'identité"));
        assert_eq!(libelle_piece("?"), "Pièce");
    }

    #[test]
    fn essai_et_annulation() {
        let mut c: ContratDto = serde_json::from_value(json!({
            "id": "00000000-0000-0000-0000-000000000001", "salarie_id": "00000000-0000-0000-0000-000000000002",
            "type_contrat": "cdi", "motif_cdd": null, "remplace_salarie_id": null, "du": "2026-09-01", "au": null,
            "terme_imprecis": false, "quotite_bps": 10000, "duree_hebdo_minutes": null, "anciennete_du": "2026-09-01",
            "essai_fin": "2026-12-31", "essai_renouvele_fin": null, "document_id": null, "etat": "signe",
            "signe_salarie_le": null, "signe_employeur_le": null, "fin_le": null, "fin_motif": null,
            "quotite_effective_bps": 10000, "avenants": []
        })).unwrap();
        assert!(peut_renouveler_essai(&c));
        assert!(!peut_annuler_contrat(&c));
        c.essai_renouvele_fin = c.essai_fin;
        assert!(!peut_renouveler_essai(&c));
        c.etat = "prepare".into();
        assert!(peut_annuler_contrat(&c));
        assert!(!peut_renouveler_essai(&c));
    }

    #[test]
    fn titre_de_document_borne() {
        assert_eq!(
            controler_titre_document("  Diplôme master ").unwrap(),
            "Diplôme master"
        );
        assert!(controler_titre_document("   ").is_err());
        assert!(controler_titre_document(&"x".repeat(201)).is_err());
        assert!(controler_titre_document("a\nb").is_err());
    }

    #[test]
    fn documents_a_rattacher_sans_ceux_deja_au_dossier() {
        let doc = |titre: &str, nature: Option<&str>| DocumentRhDto {
            id: uuid::Uuid::from_u128(titre.len() as u128 + 1),
            titre: titre.into(),
            etat: "depose".into(),
            depose_le: chrono::DateTime::parse_from_rfc3339("2026-12-19T10:00:00Z")
                .unwrap()
                .into(),
            nature_piece: nature.map(str::to_string),
        };
        let docs = [doc("RIB 2026", None), doc("Diplôme", Some("diplome"))];
        let o = documents_rattachables(&docs);
        assert_eq!(o.len(), 2);
        assert_eq!(o[0].0, "");
        assert!(o[1].1.starts_with("RIB 2026 (déposé le 19/12/2026)"));
        assert!(phrase_document(&docs[1]).ends_with("rattaché : Diplôme"));
        // La date du dépôt est celle de Paris : 23 h 30 UTC en décembre est déjà le lendemain.
        let mut nuit = doc("Nuit", None);
        nuit.depose_le = chrono::DateTime::parse_from_rfc3339("2026-12-19T23:30:00Z")
            .unwrap()
            .into();
        assert!(phrase_document(&nuit).starts_with("Nuit (déposé le 20/12/2026)"));
    }

    #[test]
    fn pieces_attendues_depuis_les_choix() {
        let choix = |l: &[(&str, &str)]| -> Vec<(String, String)> {
            l.iter()
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .collect()
        };
        let p = pieces_depuis_choix(
            "cdi",
            &choix(&[
                ("identite", "obligatoire"),
                ("rib", "obligatoire"),
                ("diplome", "facultative"),
                ("photo_identite", "non"),
            ]),
        )
        .unwrap();
        assert_eq!(p.len(), 3);
        assert!(p[0].obligatoire && !p[2].obligatoire);
        assert!(pieces_depuis_choix("zzz", &[]).is_err());
        assert!(pieces_depuis_choix("cdi", &choix(&[("zzz", "non")])).is_err());
        assert!(pieces_depuis_choix("cdi", &choix(&[("rib", "peut-etre")])).is_err());
        assert_eq!(pieces_depuis_choix("cdd", &[]).unwrap(), vec![]);
        assert_eq!(choix_piece_attendue(&p, "rib"), "obligatoire");
        assert_eq!(choix_piece_attendue(&p, "diplome"), "facultative");
        assert_eq!(choix_piece_attendue(&p, "carte_vitale"), "non");
        assert_eq!(
            phrase_pieces_attendues(&p),
            "2 obligatoires (Pièce d'identité, RIB), 1 facultative (Diplôme)."
        );
        assert_eq!(
            phrase_pieces_attendues(&[]),
            "Aucune pièce attendue pour ce type de contrat."
        );
    }
}
