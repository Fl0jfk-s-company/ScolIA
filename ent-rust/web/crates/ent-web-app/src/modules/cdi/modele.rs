//! Logique d'écran pure du CDI (socle 45) : libellés, contrôles de saisie avant envoi, sections proposées.
//! Sans Leptos ni réseau, testée en natif. **Aucune règle métier** : plafonds de prêt, dérogations, doublons, transitions
//! de statut et droits sont jugés par le serveur ; ici on évite seulement d'envoyer ce qui est manifestement vide ou illisible.

use chrono::NaiveDate;
use ent_types::cdi::{
    libelle_de, AuteurNoticeDto, AuteurSaisiDto, ChangerStatutDto, CreerExemplairesDto,
    EmprunteurDto, ExemplaireDto, NoticeDto, NoticeSaisieDto, PretDto, PretsEnfantDto,
    ReservationDto, RetirerExemplaireDto, SerieClasseDto, ETATS_EXEMPLAIRE, NATURES,
    STATUTS_EXEMPLAIRE,
};
use ent_types::cdi_lieu::PerteCdiDto;
use uuid::Uuid;

/// Taille d'une page de résultats du catalogue (le serveur plafonne à 100).
pub const PAGE: i64 = 20;

// ---------------------------------------------------------------------------------------------------------------
// Sections de la page « CDI » selon les droits du moteur
// ---------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DroitsCdi {
    pub lire: bool,
    pub cataloguer: bool,
    pub exemplaires: bool,
    pub preter: bool,
    pub parametrer: bool,
    /// Vie scolaire : localiser des élèves (`assiduite.suivre`).
    pub localiser: bool,
}

/// Sections proposées, dans l'ordre. Une section absente n'est pas « cachée » : elle n'existe pas (le serveur juge de toute façon).
pub fn sections(d: DroitsCdi) -> Vec<(&'static str, &'static str)> {
    let mut v = Vec::new();
    if d.lire {
        v.push(("catalogue", "Catalogue"));
        v.push(("portail", "Portail"));
    }
    if d.preter {
        v.push(("comptoir", "Comptoir"));
        v.push(("series", "Séries de classe"));
        v.push(("pertes", "Pertes"));
        v.push(("avis", "Relances et avis"));
        v.push(("manuels", "Manuels"));
        v.push(("annee", "Rentrée et fin d'année"));
    }
    if d.exemplaires {
        v.push(("fonds", "Le fonds"));
        v.push(("periodiques", "Périodiques"));
    }
    if d.preter || d.localiser {
        v.push(("lieu", "Présences"));
    }
    if d.lire {
        v.push(("mes-prets", "Mes prêts"));
    }
    if d.cataloguer || d.parametrer {
        v.push(("bilan", "Bilan et informations"));
    }
    if d.parametrer {
        v.push(("reglages", "Réglages"));
    }
    v
}

/// La section demandée si elle est proposée, sinon la première.
/// Besoin d'un titre pour la classe choisie.
pub fn resume_besoin(b: &ent_types::cdi_manuels::BesoinManuelDto) -> String {
    let manque = if b.manque > 0 {
        format!(", il en manque {}", b.manque)
    } else {
        String::new()
    };
    format!(
        "{} : {} remis sur {} élève(s), {} disponible(s){manque}",
        b.titre, b.remis, b.attendus, b.disponibles
    )
}

/// États proposés au retour d'un manuel.
pub const ETATS_RETOUR: [(&str, &str); 5] = [
    ("neuf", "Neuf"),
    ("bon", "Bon"),
    ("use", "Usé"),
    ("abime", "Abîmé"),
    ("hors_service", "Hors service"),
];

/// R-CDI10 : attendu, et l'heure d'arrivée est dépassée de plus de dix minutes le jour même.
pub fn non_arrive(
    statut: &str,
    debut: chrono::NaiveTime,
    jour_courant: bool,
    maintenant: chrono::NaiveTime,
) -> bool {
    statut == "attendu" && jour_courant && maintenant > debut + chrono::Duration::minutes(10)
}

/// Les issues qu'un constat admet : celles qui effacent la dette sont réservées à qui paramètre le CDI.
pub fn issues_perte(nature: &str, parametrer: bool) -> Vec<(&'static str, &'static str)> {
    let mut v = if nature == "perte" {
        vec![("retrouve", "Retrouvé"), ("remplace", "Remplacé")]
    } else {
        vec![("repare", "Réparé"), ("remplace", "Remplacé")]
    };
    if parametrer {
        v.push(("remise", "Remise gracieuse"));
        v.push(("sans_suite", "Classer sans suite"));
    }
    v
}

pub fn libelle_issue(code: &str) -> &'static str {
    match code {
        "retrouve" => "Retrouvé",
        "remplace" => "Remplacé",
        "repare" => "Réparé",
        "remise" => "Remise gracieuse",
        _ => "Classé sans suite",
    }
}

/// « 12 attendus, 10 scannés, 2 manquants » : ce qui frappe d'abord.
pub fn resume_recolement(b: &ent_types::cdi_stock::BilanRecolementCdi) -> String {
    format!(
        "{} attendu(s), {} scanné(s), {} manquant(s).",
        b.attendus, b.scannes, b.manquants_total
    )
}

pub const JOURS_SEMAINE: [(&str, &str); 7] = [
    ("1", "Lundi"),
    ("2", "Mardi"),
    ("3", "Mercredi"),
    ("4", "Jeudi"),
    ("5", "Vendredi"),
    ("6", "Samedi"),
    ("7", "Dimanche"),
];

pub fn lire_heure(texte: &str) -> Option<chrono::NaiveTime> {
    chrono::NaiveTime::parse_from_str(texte.trim(), "%H:%M").ok()
}

pub fn section_valide(d: DroitsCdi, demandee: &str) -> &'static str {
    let s = sections(d);
    s.iter()
        .find(|(c, _)| *c == demandee)
        .or(s.first())
        .map_or("catalogue", |(c, _)| *c)
}

// ---------------------------------------------------------------------------------------------------------------
// Périodiques
// ---------------------------------------------------------------------------------------------------------------

/// « 42,5 » → 4250 centimes ; vide : pas de coût.
pub fn centimes_saisis(texte: &str) -> Result<Option<i64>, String> {
    let t = texte.trim().replace(',', ".");
    if t.is_empty() {
        return Ok(None);
    }
    let (euros, centimes) = t.split_once('.').unwrap_or((t.as_str(), ""));
    let chiffres = |s: &str| s.chars().all(|c| c.is_ascii_digit());
    if euros.is_empty()
        || euros.len() > 9
        || !chiffres(euros)
        || centimes.len() > 2
        || !chiffres(centimes)
    {
        return Err("Coût invalide (exemple : 42,50).".to_string());
    }
    let e: i64 = euros.parse().map_err(|_| "Coût invalide.".to_string())?;
    let c: i64 = format!("{centimes:0<2}")
        .parse()
        .map_err(|_| "Coût invalide.".to_string())?;
    Ok(Some(e * 100 + c))
}

/// Une date saisie (`AAAA-MM-JJ`, ce que rend un champ de date).
pub fn date_saisie(texte: &str) -> Option<chrono::NaiveDate> {
    chrono::NaiveDate::parse_from_str(texte.trim(), "%Y-%m-%d").ok()
}

/// Gestes de bulletinage proposés selon l'état (le serveur reste juge).
pub fn gestes_numero(etat: &str) -> &'static [(&'static str, &'static str)] {
    match etat {
        "attendu" => &[
            ("recu", "Reçu"),
            ("manquant", "Manquant"),
            ("reclame", "Réclamer"),
        ],
        "manquant" => &[
            ("recu", "Reçu"),
            ("reclame", "Réclamer"),
            ("attendu", "Remettre en attente"),
        ],
        "reclame" => &[
            ("recu", "Reçu"),
            ("reclame", "Relancer"),
            ("manquant", "Manquant"),
        ],
        "recu" => &[("attendu", "Annuler la réception")],
        _ => &[],
    }
}

pub fn libelle_etat_numero(etat: &str) -> &str {
    match etat {
        "attendu" => "attendu",
        "recu" => "reçu",
        "manquant" => "manquant",
        "reclame" => "réclamé",
        autre => autre,
    }
}

/// Texte de réclamation à copier, un par fournisseur, pour les numéros en souffrance.
pub fn lettres_reclamation(
    numeros: &[ent_types::cdi_periodiques::NumeroCdiDto],
) -> Vec<(String, String)> {
    let mut par: std::collections::BTreeMap<String, Vec<String>> =
        std::collections::BTreeMap::new();
    for n in numeros {
        par.entry(
            n.fournisseur
                .clone()
                .unwrap_or_else(|| "Fournisseur non renseigné".to_string()),
        )
        .or_default()
        .push(format!(
            "- {}, {} (attendu le {})",
            n.titre,
            n.libelle,
            n.date_prevue.format("%d/%m/%Y")
        ));
    }
    par.into_iter()
        .map(|(f, lignes)| {
            let texte = format!(
                "Madame, Monsieur,\n\nSauf erreur de notre part, nous n'avons pas reçu les numéros suivants :\n{}\n\nMerci de nous les faire parvenir.\nCordialement,\nLe CDI",
                lignes.join("\n")
            );
            (f, texte)
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------------------------
// Libellés
// ---------------------------------------------------------------------------------------------------------------

fn nom_complet(prenom: Option<&str>, nom: &str) -> String {
    match prenom.map(str::trim).filter(|p| !p.is_empty()) {
        Some(p) => format!("{p} {nom}"),
        None => nom.to_string(),
    }
}

/// « Victor Hugo, Jean Valjean (illustrateur) » : le rôle n'est dit que s'il n'est pas « auteur ».
pub fn auteurs_texte(a: &[AuteurNoticeDto]) -> String {
    a.iter()
        .map(|x| {
            let n = nom_complet(x.prenom.as_deref(), &x.nom);
            if x.role == "auteur" {
                n
            } else {
                format!("{n} ({})", x.role.replace('_', " "))
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn libelle_nature(code: &str) -> &str {
    libelle_de(NATURES, code)
}

pub fn libelle_etat(code: &str) -> &str {
    libelle_de(ETATS_EXEMPLAIRE, code)
}

pub fn libelle_statut(code: &str) -> &str {
    libelle_de(STATUTS_EXEMPLAIRE, code)
}

/// Catégories d'emprunteurs amorcées par le serveur ; un code inconnu est repris tel quel.
pub fn libelle_categorie(code: &str) -> String {
    match code {
        "eleve_college" => "élève de collège".to_string(),
        "eleve_lycee" => "élève de lycée".to_string(),
        "eleve_interne" => "élève interne".to_string(),
        "personnel" => "personnel".to_string(),
        "intervenant" => "intervenant".to_string(),
        autre => autre.replace('_', " "),
    }
}

/// Disponibilité en une phrase, lisible sans la couleur.
pub fn phrase_disponibilite(n: &NoticeDto) -> String {
    if n.etat != "active" {
        return "Notice retirée du catalogue".to_string();
    }
    match (n.exemplaires, n.disponibles) {
        (0, _) => "Aucun exemplaire en inventaire".to_string(),
        (t, 0) => format!("Aucun exemplaire disponible sur {t}"),
        (1, _) => "1 exemplaire disponible".to_string(),
        (t, d) => format!(
            "{d} exemplaire{} disponible{} sur {t}",
            pluriel(d),
            pluriel(d)
        ),
    }
}

fn pluriel(n: i64) -> &'static str {
    if n > 1 {
        "s"
    } else {
        ""
    }
}

/// Ligne de résultat : « Les Misérables — Victor Hugo · Livre · 2 exemplaires disponibles sur 3 ».
pub fn ligne_notice(n: &NoticeDto) -> String {
    let mut parts = vec![n.titre.clone()];
    let a = auteurs_texte(&n.auteurs);
    let tete = if a.is_empty() {
        parts.remove(0)
    } else {
        format!("{} — {a}", parts.remove(0))
    };
    let mut v = vec![tete, libelle_nature(&n.nature).to_string()];
    if let Some(c) = n.cote.as_deref().filter(|c| !c.trim().is_empty()) {
        v.push(format!("cote {c}"));
    }
    v.push(phrase_disponibilite(n));
    v.join(" · ")
}

pub fn ligne_exemplaire(e: &ExemplaireDto) -> String {
    let mut v = vec![
        format!("Code {}", e.code_barres),
        libelle_statut(&e.statut).to_string(),
        format!("état : {}", libelle_etat(&e.etat).to_lowercase()),
        e.localisation.clone(),
    ];
    if let Some(c) = e.cote.as_deref().filter(|c| !c.trim().is_empty()) {
        v.push(format!("cote {c}"));
    }
    v.join(" · ")
}

/// « 12/03/2027 » (le serveur donne des dates calendaires de l'établissement).
pub fn date_fr(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

pub fn ligne_pret(p: &PretDto) -> String {
    let titre = p.titre.as_deref().unwrap_or("Document sans titre");
    let mut s = format!(
        "{titre} (code {}) · à rendre le {}",
        p.code_barres,
        date_fr(p.echeance)
    );
    if p.en_retard {
        s.push_str(" · EN RETARD");
    }
    if p.prolongations > 0 {
        s.push_str(&format!(" · prolongé {} fois", p.prolongations));
    }
    s
}

pub fn euros(centimes: i32) -> String {
    format!("{},{:02}", centimes / 100, centimes % 100)
}

/// « 12 », « 12,5 » ou « 12.50 » en centimes, sans flottant.
pub fn centimes(saisie: &str) -> Option<i32> {
    let t = saisie.trim().replace(',', ".");
    let (e, d) = t.split_once('.').unwrap_or((&t, ""));
    if e.is_empty() || d.len() > 2 || !e.chars().chain(d.chars()).all(|c| c.is_ascii_digit()) {
        return None;
    }
    let cents: i32 = format!("{d:0<2}").parse().ok()?;
    e.parse::<i32>().ok()?.checked_mul(100)?.checked_add(cents)
}

/// Fichier texte à télécharger (ticket, avis, export) : le contenu entier est dans l'adresse.
pub fn adresse_fichier(genre: &str, contenu: &str) -> String {
    let code: String = contenu
        .bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' => char::from(b).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect();
    format!("data:{genre};charset=utf-8,{code}")
}

/// CDI-284 : l'avis remis à la famille (ou à l'emprunteur majeur) quand les factures sont dans un autre outil.
pub fn avis_de_somme(p: &PerteCdiDto, montant: i32) -> String {
    let objet = if p.nature == "perte" {
        "non rendu ou perdu"
    } else {
        "dégradé"
    };
    let s = format!(
        "AVIS DE SOMME À PAYER\r\n\r\nCDI\r\nEmprunteur : {}\r\nDocument {objet} : {} (code {})\r\nConstat du {}\r\nSomme : {} euros\r\n\r\nMerci de vous rapprocher du service comptable de l'établissement.\r\n",
        p.emprunteur.as_deref().unwrap_or(""),
        p.titre,
        p.code_barres,
        date_fr(p.constate_le),
        euros(montant)
    );
    adresse_fichier("text/plain", &s)
}

/// Constats ouverts avec une somme, pour la comptabilité. Une cellule qui commence par un signe de formule est neutralisée.
pub fn export_pertes_csv(l: &[PerteCdiDto]) -> String {
    let cellule = |t: &str| {
        let t = t.replace('"', "\"\"");
        let garde = if t.starts_with(['=', '+', '-', '@', '\t']) {
            "'"
        } else {
            ""
        };
        format!("\"{garde}{t}\"")
    };
    let mut s =
        String::from("\u{feff}emprunteur;titre;code_barres;constat;date;somme;reference\r\n");
    for p in l
        .iter()
        .filter(|p| p.issue.is_none() && p.montant_centimes.unwrap_or(0) > 0)
    {
        let ligne = [
            cellule(p.emprunteur.as_deref().unwrap_or("")),
            cellule(&p.titre),
            cellule(&p.code_barres),
            cellule(&p.nature),
            p.constate_le.to_string(),
            euros(p.montant_centimes.unwrap_or(0)),
            cellule(p.reference_externe.as_deref().unwrap_or("")),
        ];
        s.push_str(&ligne.join(";"));
        s.push_str("\r\n");
    }
    adresse_fichier("text/csv", &s)
}

/// CDI-265, CDI-282 : le ticket remis au comptoir, à imprimer. Des titres et des dates, aucun nom.
pub fn ticket_de_pret(prets: &[PretDto]) -> String {
    let mut s = String::from("CDI : documents empruntés\r\n\r\n");
    for p in prets {
        s.push_str(p.titre.as_deref().unwrap_or("Document sans titre"));
        s.push_str(&format!("\r\nÀ rendre le {}\r\n\r\n", date_fr(p.echeance)));
    }
    adresse_fichier("text/plain", &s)
}

pub fn ligne_reservation(r: &ReservationDto) -> String {
    let titre = r.titre.as_deref().unwrap_or("Document");
    match (r.etat.as_str(), r.rang, r.expire_le) {
        ("disponible", _, Some(fin)) => format!(
            "{titre} · mis de côté pour vous jusqu'au {} (jour UTC)",
            fin.format("%d/%m/%Y")
        ),
        ("disponible", _, None) => format!("{titre} · mis de côté pour vous"),
        (_, Some(rang), _) => format!("{titre} · en attente, rang {rang} dans la file"),
        _ => format!("{titre} · en attente"),
    }
}

pub fn ligne_emprunteur(e: &EmprunteurDto) -> String {
    let nom = nom_complet(e.prenom.as_deref(), &e.nom);
    let mut s = format!(
        "{nom} · {} · {} prêt{} sur {} autorisés",
        libelle_categorie(&e.categorie),
        e.en_cours,
        pluriel(e.en_cours),
        e.max_documents
    );
    if e.en_retard > 0 {
        s.push_str(&format!(" · {} en retard", e.en_retard));
    }
    s
}

/// Famille : des nombres et une échéance, jamais un titre.
pub fn phrase_famille(p: &PretsEnfantDto) -> String {
    if p.en_cours == 0 {
        return "Aucun livre emprunté au CDI en ce moment.".to_string();
    }
    let mut s = format!(
        "{} document{} emprunté{} au CDI",
        p.en_cours,
        pluriel(p.en_cours),
        pluriel(p.en_cours)
    );
    if p.en_retard > 0 {
        s.push_str(&format!(", dont {} en retard", p.en_retard));
    }
    if let Some(d) = p.prochaine_echeance {
        s.push_str(&format!(". Prochain retour attendu le {}", date_fr(d)));
    }
    s.push('.');
    s
}

pub fn resume_serie(s: &SerieClasseDto) -> String {
    let titre = s.titre.as_deref().unwrap_or("Série de classe");
    let etat = if s.close_le.is_some() {
        "terminée".to_string()
    } else {
        format!("{} à rendre", s.a_rendre)
    };
    format!(
        "{titre} · {} · {} exemplaire{} dont {} rendu{} · {} attribué{} à un élève · {etat}",
        s.professeur_nom,
        s.total,
        pluriel(s.total),
        s.rendus,
        pluriel(s.rendus),
        s.attribues,
        pluriel(s.attribues)
    )
}

/// Le jeton lu sur une carte : espaces et sauts de ligne du lecteur retirés, vide refusé.
pub fn nettoyer_jeton(brut: &str) -> Result<String, String> {
    let j: String = brut.chars().filter(|c| !c.is_whitespace()).collect();
    if j.is_empty() {
        Err("Passez la carte devant le lecteur ou saisissez son code.".to_string())
    } else if j.chars().count() > 200 {
        Err("Ce code est trop long pour être un code de carte.".to_string())
    } else {
        Ok(j)
    }
}

/// Un code-barres d'exemplaire : espaces retirés, vide refusé. Le serveur contrôle la clé et le format.
pub fn nettoyer_code(brut: &str) -> Result<String, String> {
    let c: String = brut.chars().filter(|c| !c.is_whitespace()).collect();
    if c.is_empty() {
        Err("Scannez ou saisissez le code-barres du document.".to_string())
    } else if c.chars().count() > 40 {
        Err("Ce code est trop long pour être un code-barres.".to_string())
    } else {
        Ok(c)
    }
}

/// Liste de codes-barres collés ou scannés à la suite (séparés par espace, virgule, point-virgule ou saut de ligne).
pub fn codes_depuis_texte(brut: &str, max: usize) -> Result<Vec<String>, String> {
    let mut v: Vec<String> = Vec::new();
    for c in brut
        .split(|c: char| c.is_whitespace() || c == ',' || c == ';')
        .map(str::trim)
        .filter(|c| !c.is_empty())
    {
        if !v.iter().any(|x| x == c) {
            v.push(c.to_string());
        }
    }
    if v.is_empty() {
        Err("Scannez au moins un document.".to_string())
    } else if v.len() > max {
        Err(format!("Une série compte {max} documents au plus."))
    } else {
        Ok(v)
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Compositions
// ---------------------------------------------------------------------------------------------------------------

fn opt(s: &str) -> Option<String> {
    let t = s.trim();
    (!t.is_empty()).then(|| t.to_string())
}

fn opt_i32(s: &str, nom: &str, min: i32, max: i32) -> Result<Option<i32>, String> {
    let t = s.trim();
    if t.is_empty() {
        return Ok(None);
    }
    match t.parse::<i32>() {
        Ok(n) if (min..=max).contains(&n) => Ok(Some(n)),
        _ => Err(format!("{nom} : un nombre entre {min} et {max}.")),
    }
}

/// Champs saisis d'une notice (texte brut des formulaires).
#[derive(Clone, Debug, Default)]
pub struct SaisieNotice {
    pub nature: String,
    pub titre: String,
    pub sous_titre: String,
    pub editeur: String,
    pub collection: String,
    pub annee: String,
    pub isbn: String,
    pub pages: String,
    pub niveau: String,
    pub resume: String,
    pub cote: String,
    pub adaptation: String,
    pub avertissement: String,
    pub lien_ressource: String,
    pub serie_id: String,
    pub rang_serie: String,
    pub auteur_id: String,
    pub auteur_role: String,
    pub sujet_id: String,
    pub confirmer_doublon: bool,
}

/// `base` : la notice lue quand on la modifie. Le serveur remplace tous les champs : ce que l'écran ne propose pas
/// (ISSN, genre, origine, langue, date de parution, auteurs et sujets au-delà du premier) est donc renvoyé tel que lu.
pub fn composer_notice(
    s: &SaisieNotice,
    base: Option<&NoticeDto>,
) -> Result<NoticeSaisieDto, String> {
    let version = base.map(|b| b.version);
    if s.titre.trim().is_empty() {
        return Err("Le titre est obligatoire.".into());
    }
    if s.nature.trim().is_empty() {
        return Err("Choisissez la nature du document.".into());
    }
    let annee = opt_i32(&s.annee, "Année", 1400, 2200)?;
    let pages = opt_i32(&s.pages, "Pages", 1, 100_000)?;
    let rang = opt_i32(&s.rang_serie, "Rang dans la série", 1, 10_000)?;
    let serie_id = match opt(&s.serie_id) {
        None => None,
        Some(t) => Some(Uuid::parse_str(&t).map_err(|_| "Série inconnue.".to_string())?),
    };
    if rang.is_some() && serie_id.is_none() {
        return Err("Un rang dans la série suppose de choisir la série.".into());
    }
    let isbn = opt(&s.isbn);
    if let Some(i) = &isbn {
        let utiles: Vec<char> = i.chars().filter(|c| !matches!(c, '-' | ' ')).collect();
        let ok = (utiles.len() == 10 || utiles.len() == 13)
            && utiles.iter().enumerate().all(|(k, c)| {
                c.is_ascii_digit() || (k == 9 && utiles.len() == 10 && matches!(c, 'X' | 'x'))
            });
        if !ok {
            return Err("ISBN : 10 ou 13 chiffres, avec ou sans tirets.".into());
        }
    }
    if let Some(l) = opt(&s.lien_ressource) {
        if !l.starts_with("https://") {
            return Err("Le lien d'une ressource commence par https://.".into());
        }
    }
    // Le formulaire règle le premier auteur et le premier sujet ; les suivants de la notice lue sont conservés.
    let mut auteurs: Vec<AuteurSaisiDto> = base
        .map(|b| {
            b.auteurs
                .iter()
                .map(|a| AuteurSaisiDto {
                    autorite_id: a.autorite_id,
                    role: a.role.clone(),
                })
                .collect()
        })
        .unwrap_or_default();
    let premier_auteur = match opt(&s.auteur_id) {
        None => None,
        Some(a) => {
            let id = Uuid::parse_str(&a).map_err(|_| "Auteur inconnu.".to_string())?;
            let role = opt(&s.auteur_role).unwrap_or_else(|| "auteur".to_string());
            Some(AuteurSaisiDto {
                autorite_id: id,
                role,
            })
        }
    };
    match (auteurs.is_empty(), premier_auteur) {
        (true, Some(a)) => auteurs.push(a),
        (false, Some(a)) => auteurs[0] = a,
        (false, None) => {
            auteurs.remove(0);
        }
        (true, None) => {}
    }
    let mut sujets: Vec<Uuid> = base
        .map(|b| b.sujets.iter().map(|x| x.id).collect())
        .unwrap_or_default();
    let premier_sujet = match opt(&s.sujet_id) {
        None => None,
        Some(t) => Some(Uuid::parse_str(&t).map_err(|_| "Sujet inconnu.".to_string())?),
    };
    match (sujets.is_empty(), premier_sujet) {
        (true, Some(x)) => sujets.push(x),
        (false, Some(x)) => sujets[0] = x,
        (false, None) => {
            sujets.remove(0);
        }
        (true, None) => {}
    }
    Ok(NoticeSaisieDto {
        nature: s.nature.trim().to_string(),
        titre: s.titre.trim().to_string(),
        sous_titre: opt(&s.sous_titre),
        serie_id,
        rang_serie: rang,
        editeur: opt(&s.editeur),
        collection: opt(&s.collection),
        annee,
        isbn,
        issn: base.and_then(|b| b.issn.clone()),
        langue: base.map(|b| b.langue.clone()),
        pages,
        niveau: opt(&s.niveau),
        genre_code: base.and_then(|b| b.genre_code.clone()),
        resume: opt(&s.resume),
        cote: opt(&s.cote),
        adaptation: opt(&s.adaptation),
        avertissement: opt(&s.avertissement),
        lien_ressource: opt(&s.lien_ressource),
        origine: base.map(|b| b.origine.clone()),
        date_parution: base.and_then(|b| b.date_parution),
        auteurs,
        sujets,
        confirmer_doublon: s.confirmer_doublon,
        version,
    })
}

/// Reprend une notice lue pour préremplir le formulaire de modification.
pub fn saisie_depuis_notice(n: &NoticeDto) -> SaisieNotice {
    SaisieNotice {
        nature: n.nature.clone(),
        titre: n.titre.clone(),
        sous_titre: n.sous_titre.clone().unwrap_or_default(),
        editeur: n.editeur.clone().unwrap_or_default(),
        collection: n.collection.clone().unwrap_or_default(),
        annee: n.annee.map(|a| a.to_string()).unwrap_or_default(),
        isbn: n.isbn13.clone().unwrap_or_default(),
        pages: n.pages.map(|p| p.to_string()).unwrap_or_default(),
        niveau: n.niveau.clone(),
        resume: n.resume.clone().unwrap_or_default(),
        cote: n.cote.clone().unwrap_or_default(),
        adaptation: n.adaptation.clone(),
        avertissement: n.avertissement.clone().unwrap_or_default(),
        lien_ressource: n.lien_ressource.clone().unwrap_or_default(),
        serie_id: n.serie_id.map(|s| s.to_string()).unwrap_or_default(),
        rang_serie: n.rang_serie.map(|r| r.to_string()).unwrap_or_default(),
        auteur_id: n
            .auteurs
            .first()
            .map(|a| a.autorite_id.to_string())
            .unwrap_or_default(),
        auteur_role: n
            .auteurs
            .first()
            .map(|a| a.role.clone())
            .unwrap_or_default(),
        sujet_id: n
            .sujets
            .first()
            .map(|s| s.id.to_string())
            .unwrap_or_default(),
        confirmer_doublon: false,
    }
}

// Un champ de formulaire par argument : regrouper dans une structure n'apporterait rien ici.
#[allow(clippy::too_many_arguments)]
pub fn composer_exemplaires(
    notice_id: Uuid,
    nombre: &str,
    localisation: &str,
    etat: &str,
    acquisition: &str,
    prix_euros: &str,
    cote: &str,
    code_barres: &str,
) -> Result<CreerExemplairesDto, String> {
    let nombre = nombre
        .trim()
        .parse::<i32>()
        .ok()
        .filter(|n| (1..=200).contains(n))
        .ok_or_else(|| "Le nombre d'exemplaires : de 1 à 200.".to_string())?;
    let localisation_id = Uuid::parse_str(localisation.trim())
        .map_err(|_| "Choisissez où ranger les exemplaires.".to_string())?;
    let code = opt(code_barres);
    if code.is_some() && nombre != 1 {
        return Err("Un code-barres saisi vaut pour un seul exemplaire.".into());
    }
    Ok(CreerExemplairesDto {
        notice_id,
        nombre,
        localisation_id,
        etat: opt(etat),
        acquisition_mode: opt(acquisition),
        acquis_le: None,
        prix_centimes: prix_en_centimes(prix_euros)?,
        cote: opt(cote),
        code_barres: code,
    })
}

/// « 12,50 » ou « 12.5 » → 1250 centimes ; vide → aucun.
pub fn prix_en_centimes(brut: &str) -> Result<Option<i64>, String> {
    let t = brut.trim().replace(',', ".").replace(' ', "");
    if t.is_empty() {
        return Ok(None);
    }
    let (ent, dec) = match t.split_once('.') {
        Some((e, d)) => (e, d),
        None => (t.as_str(), ""),
    };
    if ent.is_empty()
        || !ent.chars().all(|c| c.is_ascii_digit())
        || dec.len() > 2
        || !dec.chars().all(|c| c.is_ascii_digit())
    {
        return Err("Prix : un montant en euros, par exemple 12,50.".into());
    }
    let e: i64 = ent.parse().map_err(|_| "Prix trop grand.".to_string())?;
    let d: i64 = format!("{dec:0<2}").parse().unwrap_or(0);
    e.checked_mul(100)
        .and_then(|x| x.checked_add(d))
        .filter(|c| *c <= 100_000_000)
        .map(Some)
        .ok_or_else(|| "Prix trop grand.".to_string())
}

pub fn composer_statut(
    statut: &str,
    motif: &str,
    version: i32,
) -> Result<ChangerStatutDto, String> {
    if statut.trim().is_empty() {
        return Err("Choisissez le nouveau statut.".into());
    }
    if statut == "perdu" && motif.trim().is_empty() {
        return Err("Déclarer un exemplaire perdu demande un motif.".into());
    }
    if motif.trim().chars().count() > 300 {
        return Err("Motif : 300 caractères au plus.".into());
    }
    Ok(ChangerStatutDto {
        statut: statut.trim().to_string(),
        motif: opt(motif),
        version,
    })
}

pub fn composer_retrait(
    devenir: &str,
    motif: &str,
    version: i32,
) -> Result<RetirerExemplaireDto, String> {
    if devenir.trim().is_empty() {
        return Err("Choisissez le devenir du document.".into());
    }
    if motif.trim().is_empty() {
        return Err("Le désherbage se motive, document par document.".into());
    }
    if motif.trim().chars().count() > 300 {
        return Err("Motif : 300 caractères au plus.".into());
    }
    Ok(RetirerExemplaireDto {
        devenir: devenir.trim().to_string(),
        motif: motif.trim().to_string(),
        version,
    })
}

/// Un exemplaire peut recevoir un changement de statut ou un désherbage tant qu'il n'est pas retiré.
pub fn exemplaire_actif(e: &ExemplaireDto) -> bool {
    e.retire_le.is_none() && e.statut != "retire"
}

#[cfg(test)]
mod tests {
    #[test]
    fn les_fichiers_fabriques_sont_des_adresses_data() {
        assert!(ticket_de_pret(&[]).starts_with("data:text/plain;charset=utf-8,"));
        assert!(export_pertes_csv(&[]).starts_with("data:text/csv;charset=utf-8,"));
        assert_eq!(centimes("12,5"), Some(1250));
        assert_eq!(centimes("-1"), None);
        assert_eq!(euros(905), "9,05");
    }

    use super::*;
    use chrono::{DateTime, TimeZone, Utc};

    fn notice() -> NoticeDto {
        NoticeDto {
            id: Uuid::nil(),
            nature: "livre".into(),
            titre: "Les Misérables".into(),
            sous_titre: None,
            serie_id: None,
            rang_serie: None,
            editeur: None,
            collection: None,
            annee: Some(1862),
            isbn13: None,
            issn: None,
            langue: "fr".into(),
            pages: None,
            niveau: "tous".into(),
            genre_code: None,
            resume: None,
            cote: Some("R HUG".into()),
            adaptation: "aucune".into(),
            avertissement: None,
            lien_ressource: None,
            origine: "achat".into(),
            date_parution: None,
            etat: "active".into(),
            version: 3,
            auteurs: vec![AuteurNoticeDto {
                autorite_id: Uuid::nil(),
                nom: "Hugo".into(),
                prenom: Some("Victor".into()),
                role: "auteur".into(),
            }],
            sujets: vec![],
            exemplaires: 3,
            disponibles: 2,
        }
    }

    fn pret(retard: bool, prolong: i32) -> PretDto {
        PretDto {
            id: Uuid::nil(),
            exemplaire_id: Uuid::nil(),
            code_barres: "CDI00000012".into(),
            titre: Some("Germinal".into()),
            ouvert_le: DateTime::from_timestamp(0, 0).unwrap(),
            echeance: NaiveDate::from_ymd_opt(2027, 3, 12).unwrap(),
            prolongations: prolong,
            en_retard: retard,
        }
    }

    #[test]
    fn sections_selon_les_droits() {
        let lecteur = DroitsCdi {
            lire: true,
            cataloguer: false,
            exemplaires: false,
            preter: false,
            parametrer: false,
            localiser: false,
        };
        let codes = |d| sections(d).into_iter().map(|(c, _)| c).collect::<Vec<_>>();
        assert_eq!(codes(lecteur), ["catalogue", "portail", "mes-prets"]);
        let docu = DroitsCdi {
            lire: true,
            cataloguer: true,
            exemplaires: true,
            preter: true,
            parametrer: true,
            localiser: false,
        };
        assert_eq!(
            codes(docu),
            [
                "catalogue",
                "portail",
                "comptoir",
                "series",
                "pertes",
                "avis",
                "manuels",
                "annee",
                "fonds",
                "periodiques",
                "lieu",
                "mes-prets",
                "bilan",
                "reglages"
            ]
        );
        let rien = DroitsCdi {
            lire: false,
            cataloguer: false,
            exemplaires: false,
            preter: false,
            parametrer: false,
            localiser: false,
        };
        assert!(sections(rien).is_empty());
        assert_eq!(
            section_valide(lecteur, "reglages"),
            "catalogue",
            "une section non proposée retombe sur la première"
        );
        assert_eq!(section_valide(docu, "series"), "series");
    }

    #[test]
    fn phrases_de_disponibilite() {
        let mut n = notice();
        assert_eq!(phrase_disponibilite(&n), "2 exemplaires disponibles sur 3");
        n.disponibles = 0;
        assert_eq!(
            phrase_disponibilite(&n),
            "Aucun exemplaire disponible sur 3"
        );
        n.exemplaires = 0;
        assert_eq!(phrase_disponibilite(&n), "Aucun exemplaire en inventaire");
        n.exemplaires = 1;
        n.disponibles = 1;
        assert_eq!(phrase_disponibilite(&n), "1 exemplaire disponible");
        n.etat = "retiree".into();
        assert_eq!(phrase_disponibilite(&n), "Notice retirée du catalogue");
    }

    #[test]
    fn ligne_de_notice_complete() {
        let l = ligne_notice(&notice());
        assert_eq!(
            l,
            "Les Misérables — Victor Hugo · Livre · cote R HUG · 2 exemplaires disponibles sur 3"
        );
    }

    #[test]
    fn le_role_d_un_auteur_n_est_dit_que_s_il_n_est_pas_auteur() {
        let a = vec![
            AuteurNoticeDto {
                autorite_id: Uuid::nil(),
                nom: "Hugo".into(),
                prenom: Some("Victor".into()),
                role: "auteur".into(),
            },
            AuteurNoticeDto {
                autorite_id: Uuid::nil(),
                nom: "Brion".into(),
                prenom: None,
                role: "illustrateur".into(),
            },
        ];
        assert_eq!(auteurs_texte(&a), "Victor Hugo, Brion (illustrateur)");
    }

    #[test]
    fn un_pret_en_retard_est_dit_en_toutes_lettres() {
        assert_eq!(
            ligne_pret(&pret(false, 0)),
            "Germinal (code CDI00000012) · à rendre le 12/03/2027"
        );
        assert!(ligne_pret(&pret(true, 1)).contains("EN RETARD"));
        assert!(ligne_pret(&pret(true, 1)).contains("prolongé 1 fois"));
    }

    #[test]
    fn la_famille_ne_voit_aucun_titre() {
        let p = PretsEnfantDto {
            en_cours: 2,
            en_retard: 1,
            prochaine_echeance: NaiveDate::from_ymd_opt(2027, 3, 12),
        };
        let t = phrase_famille(&p);
        assert_eq!(t, "2 documents empruntés au CDI, dont 1 en retard. Prochain retour attendu le 12/03/2027.");
        let aucun = PretsEnfantDto {
            en_cours: 0,
            en_retard: 0,
            prochaine_echeance: None,
        };
        assert_eq!(
            phrase_famille(&aucun),
            "Aucun livre emprunté au CDI en ce moment."
        );
        let un = PretsEnfantDto {
            en_cours: 1,
            en_retard: 0,
            prochaine_echeance: None,
        };
        assert_eq!(phrase_famille(&un), "1 document emprunté au CDI.");
    }

    #[test]
    fn reservation_en_attente_et_disponible() {
        let mut r = ReservationDto {
            id: Uuid::nil(),
            notice_id: Uuid::nil(),
            titre: Some("Dune".into()),
            etat: "en_attente".into(),
            rang: Some(2),
            expire_le: None,
        };
        assert_eq!(
            ligne_reservation(&r),
            "Dune · en attente, rang 2 dans la file"
        );
        r.etat = "disponible".into();
        r.expire_le = Some(Utc.with_ymd_and_hms(2027, 3, 12, 8, 0, 0).unwrap());
        assert!(
            ligne_reservation(&r).contains("mis de côté pour vous jusqu'au 12/03/2027 (jour UTC)")
        );
    }

    #[test]
    fn jeton_et_code_nettoyes() {
        assert_eq!(nettoyer_jeton("  abc\n").unwrap(), "abc");
        assert!(nettoyer_jeton("   ").is_err());
        assert!(nettoyer_jeton(&"x".repeat(201)).is_err());
        assert_eq!(nettoyer_code(" CDI 0001 ").unwrap(), "CDI0001");
        assert!(nettoyer_code("").is_err());
    }

    #[test]
    fn codes_d_une_serie() {
        let v = codes_depuis_texte("A1, A2;A3\nA2  A4", 10).unwrap();
        assert_eq!(
            v,
            ["A1", "A2", "A3", "A4"],
            "doublons retirés, ordre conservé"
        );
        assert!(codes_depuis_texte("", 10).is_err());
        assert!(codes_depuis_texte("A B C", 2).is_err());
    }

    #[test]
    fn prix() {
        assert_eq!(prix_en_centimes("12,50").unwrap(), Some(1250));
        assert_eq!(prix_en_centimes("12.5").unwrap(), Some(1250));
        assert_eq!(prix_en_centimes("8").unwrap(), Some(800));
        assert_eq!(prix_en_centimes("").unwrap(), None);
        assert!(prix_en_centimes("12,505").is_err());
        assert!(prix_en_centimes("-3").is_err());
        assert!(prix_en_centimes("abc").is_err());
        assert!(prix_en_centimes("99999999999").is_err());
    }

    #[test]
    fn notice_composee_avec_controles() {
        let mut s = SaisieNotice {
            nature: "livre".into(),
            titre: " Germinal ".into(),
            ..Default::default()
        };
        let n = composer_notice(&s, None).unwrap();
        assert_eq!(n.titre, "Germinal");
        assert!(n.auteurs.is_empty() && n.version.is_none());
        s.titre = "  ".into();
        assert_eq!(
            composer_notice(&s, None).unwrap_err(),
            "Le titre est obligatoire."
        );
        s.titre = "Germinal".into();
        s.nature = String::new();
        assert!(composer_notice(&s, None).is_err());
        s.nature = "livre".into();
        s.annee = "abc".into();
        assert!(composer_notice(&s, None).unwrap_err().starts_with("Année"));
        s.annee = "1885".into();
        s.isbn = "978-2-07-036002-4".into();
        assert!(composer_notice(&s, None).is_ok());
        s.isbn = "12345".into();
        assert!(composer_notice(&s, None).unwrap_err().starts_with("ISBN"));
        s.isbn = String::new();
        s.rang_serie = "2".into();
        assert!(composer_notice(&s, None).unwrap_err().contains("série"));
        s.rang_serie = String::new();
        s.lien_ressource = "javascript:alert(1)".into();
        assert!(
            composer_notice(&s, None).is_err(),
            "seuls http(s) sont admis"
        );
        s.lien_ressource = "https://exemple.fr/doc".into();
        s.auteur_id = Uuid::nil().to_string();
        let n = composer_notice(
            &s,
            Some(&NoticeDto {
                version: 4,
                ..notice()
            }),
        )
        .unwrap();
        assert_eq!(n.auteurs.len(), 1);
        assert_eq!(n.auteurs[0].role, "auteur", "rôle par défaut");
        assert_eq!(n.version, Some(4));
        assert_eq!(
            n.auteurs.len(),
            1,
            "l'auteur du formulaire remplace celui de la notice lue"
        );
    }

    #[test]
    fn modifier_une_notice_renvoie_ce_que_l_ecran_ne_change_pas() {
        let n = notice();
        let s = saisie_depuis_notice(&n);
        let c = composer_notice(&s, Some(&n)).unwrap();
        assert_eq!(c.titre, n.titre);
        assert_eq!(c.cote.as_deref(), Some("R HUG"));
        assert_eq!(c.annee, Some(1862));
        assert_eq!(c.auteurs.len(), 1);
    }

    #[test]
    fn modifier_ne_perd_ni_champs_caches_ni_auteurs_supplementaires() {
        let mut n = notice();
        n.issn = Some("12345679".into());
        n.genre_code = Some("roman".into());
        n.langue = "en".into();
        n.origine = "import_bnf".into();
        n.date_parution = NaiveDate::from_ymd_opt(1862, 4, 1);
        let autre = Uuid::from_u128(9);
        n.auteurs.push(AuteurNoticeDto {
            autorite_id: autre,
            nom: "Brion".into(),
            prenom: None,
            role: "illustrateur".into(),
        });
        n.sujets = vec![
            ent_types::cdi::SujetDto {
                id: Uuid::from_u128(1),
                libelle: "A".into(),
                parent_id: None,
            },
            ent_types::cdi::SujetDto {
                id: Uuid::from_u128(2),
                libelle: "B".into(),
                parent_id: None,
            },
        ];
        let mut s = saisie_depuis_notice(&n);
        s.titre = "Titre corrigé".into();
        let c = composer_notice(&s, Some(&n)).unwrap();
        assert_eq!(
            (
                c.issn.as_deref(),
                c.genre_code.as_deref(),
                c.langue.as_deref(),
                c.origine.as_deref()
            ),
            (
                Some("12345679"),
                Some("roman"),
                Some("en"),
                Some("import_bnf")
            )
        );
        assert_eq!(c.date_parution, n.date_parution);
        assert_eq!(c.auteurs.len(), 2);
        assert_eq!(c.auteurs[1].autorite_id, autre);
        assert_eq!(c.sujets, [Uuid::from_u128(1), Uuid::from_u128(2)]);
        // Vider le premier auteur ne retire que lui.
        s.auteur_id = String::new();
        let c = composer_notice(&s, Some(&n)).unwrap();
        assert_eq!(c.auteurs.len(), 1);
        assert_eq!(c.auteurs[0].autorite_id, autre);
    }

    #[test]
    fn exemplaires_composes() {
        let n = Uuid::nil();
        let loc = Uuid::nil().to_string();
        let c = composer_exemplaires(n, "3", &loc, "neuf", "achat", "12,50", "", "").unwrap();
        assert_eq!((c.nombre, c.prix_centimes), (3, Some(1250)));
        assert!(composer_exemplaires(n, "0", &loc, "", "", "", "", "").is_err());
        assert!(composer_exemplaires(n, "201", &loc, "", "", "", "", "").is_err());
        assert!(
            composer_exemplaires(n, "1", "", "", "", "", "", "").is_err(),
            "un lieu est obligatoire"
        );
        assert!(
            composer_exemplaires(n, "2", &loc, "", "", "", "", "00012345").is_err(),
            "code saisi : un seul exemplaire"
        );
        assert!(composer_exemplaires(n, "1", &loc, "", "", "", "", "00012345").is_ok());
    }

    #[test]
    fn statut_perdu_et_desherbage_se_motivent() {
        assert!(composer_statut("perdu", " ", 1).is_err());
        assert!(composer_statut("perdu", "disparu en prêt", 1).is_ok());
        assert!(composer_statut("en_reparation", "", 1).is_ok());
        assert!(composer_statut("", "", 1).is_err());
        assert!(composer_statut("en_reparation", &"x".repeat(301), 1).is_err());
        assert!(composer_retrait("pilon", "", 1).is_err());
        assert!(composer_retrait("", "abîmé", 1).is_err());
        let r = composer_retrait("pilon", " page manquante ", 2).unwrap();
        assert_eq!((r.motif.as_str(), r.version), ("page manquante", 2));
    }

    #[test]
    fn emprunteur_au_comptoir() {
        let e = EmprunteurDto {
            personne_id: Uuid::nil(),
            nom: "Martin".into(),
            prenom: Some("Léa".into()),
            categorie: "eleve_college".into(),
            max_documents: 3,
            en_cours: 2,
            en_retard: 1,
        };
        assert_eq!(
            ligne_emprunteur(&e),
            "Léa Martin · élève de collège · 2 prêts sur 3 autorisés · 1 en retard"
        );
    }

    #[test]
    fn le_non_arrive_se_compte_apres_dix_minutes_le_jour_meme() {
        let h = |m| chrono::NaiveTime::from_hms_opt(10, m, 0).unwrap();
        assert!(!non_arrive("attendu", h(0), true, h(10)));
        assert!(non_arrive("attendu", h(0), true, h(11)));
        assert!(!non_arrive("attendu", h(0), false, h(30)));
        assert!(!non_arrive("present", h(0), true, h(30)));
    }

    #[test]
    fn la_remise_est_reservee_a_qui_parametre() {
        assert!(!issues_perte("perte", false)
            .iter()
            .any(|(c, _)| *c == "remise"));
        assert!(issues_perte("perte", true)
            .iter()
            .any(|(c, _)| *c == "remise"));
        assert!(issues_perte("degradation", false)
            .iter()
            .any(|(c, _)| *c == "repare"));
    }

    #[test]
    fn les_saisies_des_periodiques() {
        assert_eq!(centimes_saisis("42,5"), Ok(Some(4250)));
        assert_eq!(centimes_saisis(""), Ok(None));
        assert!(centimes_saisis("-3").is_err());
        assert!(centimes_saisis("1.234").is_err());
        assert!(date_saisie("2026-09-01").is_some());
        assert_eq!(gestes_numero("recu").len(), 1);
    }
}
