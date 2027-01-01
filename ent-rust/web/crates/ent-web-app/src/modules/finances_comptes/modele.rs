//! Logique pure des écrans de comptes payeurs (socle 24) : libellés, parts en pourcentage, validation d'une
//! proposition de répartition. Aucune règle métier : la somme des parts, la pièce exigée, les comptes liés à
//! l'élève et les droits sont décidés par le serveur. Ici on ne vérifie que la forme de la saisie.

use chrono::NaiveDate;
use ent_web_api::finances_comptes_types::{CompteDto, ConsequenceDto};
use ent_web_api::{
    SaisieDesignation, SaisieOrganisme, SaisiePart, SaisiePayeurMajeur, SaisiePiece,
    SaisiePriseEnCharge,
};
use uuid::Uuid;

/// Foyers payeurs distincts d'une liste de comptes, par libellé.
pub fn foyers_des_comptes(comptes: Vec<CompteDto>) -> Vec<(Uuid, String)> {
    let mut foyers: Vec<(Uuid, String)> = Vec::new();
    for c in comptes {
        if !foyers.iter().any(|f| f.0 == c.foyer_id) {
            foyers.push((c.foyer_id, c.libelle_facturation));
        }
    }
    foyers.sort_by_key(|f| f.1.to_lowercase());
    foyers
}

/// Preuves d'identité du payeur au guichet (CF-95), dans l'ordre d'affichage.
pub const PREUVES: [(&str, &str); 3] = [
    (
        "presentiel",
        "Le payeur est devant moi (pièce d'identité vue)",
    ),
    (
        "espace_connecte",
        "Le payeur est connecté à son espace famille",
    ),
    (
        "rappel_numero_enregistre",
        "Rappel au numéro enregistré au dossier",
    ),
];

/// Catégories de désignation (liste fermée du serveur), `toutes` d'abord.
pub const CATEGORIES: [(&str, &str); 8] = [
    ("toutes", "Toutes les catégories"),
    ("scolarite", "Scolarité"),
    ("restauration", "Restauration"),
    ("internat", "Internat"),
    ("activite", "Activités"),
    ("frais", "Frais"),
    ("voyages", "Voyages"),
    ("fournitures", "Fournitures"),
];

/// Natures de pièce de répartition.
pub const NATURES_PIECE: [(&str, &str); 3] = [
    ("accord_des_deux", "Accord des deux parents"),
    ("convention_homologuee", "Convention homologuée"),
    ("jugement", "Jugement"),
];

/// Corps de la demande de répartition d'un parent : l'enfant est obligatoire, le commentaire est facultatif.
pub fn composer_demande_repartition(
    eleve: &str,
    categorie: &str,
    commentaire: &str,
) -> Result<ent_web_api::SaisieDemandeRepartition, String> {
    let eleve_id = eleve
        .parse()
        .map_err(|_| "Choisissez l'enfant concerné.".to_string())?;
    if !CATEGORIES.iter().any(|(c, _)| *c == categorie) {
        return Err("Choisissez la facture concernée.".into());
    }
    let commentaire = commentaire.trim();
    Ok(ent_web_api::SaisieDemandeRepartition {
        eleve_id,
        categorie: categorie.to_string(),
        commentaire: (!commentaire.is_empty()).then(|| commentaire.to_string()),
    })
}

/// « 3 comptes créés, 2 pièces rattachées, 4 répartitions reprises ; 1 foyer à vérifier, 2 élèves à vérifier. »
pub fn phrase_reprise(r: &ent_web_api::finances_comptes_types::RapportRepriseDto) -> String {
    let pluriel =
        |n: i32, un: &str, plusieurs: &str| format!("{n} {}", if n > 1 { plusieurs } else { un });
    let mut t = format!(
        "{}, {}, {}",
        pluriel(r.comptes_crees, "compte créé", "comptes créés"),
        pluriel(r.pieces_rattachees, "pièce rattachée", "pièces rattachées"),
        pluriel(
            r.designations_creees,
            "répartition reprise",
            "répartitions reprises"
        ),
    );
    let mut a_verifier = Vec::new();
    if r.foyers_a_verifier > 0 {
        a_verifier.push(pluriel(
            r.foyers_a_verifier,
            "foyer à vérifier",
            "foyers à vérifier",
        ));
    }
    if r.eleves_a_verifier > 0 {
        a_verifier.push(pluriel(
            r.eleves_a_verifier,
            "élève à vérifier",
            "élèves à vérifier",
        ));
    }
    if !a_verifier.is_empty() {
        t.push_str(&format!(" ; {}", a_verifier.join(", ")));
    }
    t.push('.');
    t
}

pub fn libelle_categorie(code: &str) -> String {
    CATEGORIES
        .iter()
        .find(|(c, _)| *c == code)
        .map_or_else(|| code.replace('_', " "), |(_, l)| (*l).to_string())
}

pub fn libelle_preuve(code: &str) -> String {
    PREUVES
        .iter()
        .find(|(c, _)| *c == code)
        .map_or_else(|| code.to_string(), |(_, l)| (*l).to_string())
}

pub fn libelle_nature_piece(code: &str) -> String {
    NATURES_PIECE
        .iter()
        .find(|(c, _)| *c == code)
        .map_or_else(|| code.replace('_', " "), |(_, l)| (*l).to_string())
}

pub fn libelle_type_debiteur(code: &str) -> &'static str {
    match code {
        "personne" => "Personne",
        "organisme" => "Organisme",
        "foyer" => "Foyer (à vérifier)",
        _ => "Autre",
    }
}

pub fn libelle_type_piece(code: &str) -> String {
    match code {
        "facture" => "Facture".to_string(),
        "avoir" => "Avoir".to_string(),
        autre => autre.replace('_', " "),
    }
}

pub fn libelle_statut_piece(code: &str) -> String {
    match code {
        "brouillon" => "Brouillon".to_string(),
        "emise" => "Émise".to_string(),
        "payee" => "Payée".to_string(),
        "annulee" => "Annulée".to_string(),
        autre => autre.replace('_', " "),
    }
}

pub fn libelle_origine(code: &str) -> &'static str {
    match code {
        "designation" => "Désignation enregistrée",
        "liens" => "Liens du dossier élève",
        "aucune" => "Aucun payeur désigné",
        _ => "Origine inconnue",
    }
}

/// Résultat d'une proposition de répartition, en phrase.
pub fn phrase_designation(statut: &str, consequences: i32) -> String {
    let base = match statut {
        "effective" => "Répartition enregistrée : elle s'applique dès la date d'effet.",
        "en_attente" => {
            "Répartition proposée : elle s'appliquera quand chaque payeur désigné l'aura acceptée."
        }
        "refusee" => "Répartition refusée.",
        _ => "Répartition traitée.",
    };
    match consequences {
        0 => base.to_string(),
        1 => format!("{base} 1 conséquence est proposée sur les pièces déjà émises."),
        n => format!("{base} {n} conséquences sont proposées sur les pièces déjà émises."),
    }
}

pub fn libelle_sens(sens: &str) -> &'static str {
    match sens {
        "credit" => "Avoir proposé au payeur sortant",
        "debit" => "À facturer au payeur entrant",
        _ => "Ajustement",
    }
}

pub fn libelle_statut_consequence(code: &str) -> &'static str {
    match code {
        "proposee" => "À décider",
        "appliquee" => "Appliquée",
        "refusee" => "Refusée",
        _ => "—",
    }
}

/// Un montant en centimes, à la française : `1 234,50 €`.
pub fn euros(centimes: i64) -> String {
    crate::modules::finances::modele::euros(centimes)
}

/// Année scolaire en cours à une date : elle commence en septembre.
pub fn annee_scolaire_de(jour: chrono::NaiveDate) -> String {
    use chrono::Datelike;
    let debut = if jour.month() >= 9 {
        jour.year()
    } else {
        jour.year() - 1
    };
    format!("{debut}-{}", debut + 1)
}

/// Moyen de paiement du compte, en mots.
pub fn libelle_mode(mode: &str) -> &'static str {
    match mode {
        "prelevement" => "Prélèvement",
        "manuel" => "Règlement à la main (chèque, virement, espèces)",
        _ => "Autre moyen de paiement",
    }
}

/// Solde du guichet en phrase : positif = dû, négatif = crédit du payeur.
pub fn phrase_solde(centimes: i64) -> String {
    match centimes {
        0 => "Aucun solde : le compte est à jour.".to_string(),
        c if c > 0 => format!("Reste à payer : {}.", euros(c)),
        c => format!("Crédit en faveur du payeur : {}.", euros(-c)),
    }
}

/// Part affichée : points de base en pourcentage (`33,33 %`, `50 %`).
pub fn pourcentage(bps: i32) -> String {
    let entier = bps / 100;
    let reste = bps % 100;
    if reste == 0 {
        format!("{entier}\u{a0}%")
    } else if reste % 10 == 0 {
        format!("{entier},{}\u{a0}%", reste / 10)
    } else {
        format!("{entier},{reste:02}\u{a0}%")
    }
}

/// Saisie d'une part (`50`, `33,33`, `33.3 %`) en points de base. Forme seulement : le serveur juge la somme.
pub fn bps_depuis_saisie(saisie: &str) -> Result<i32, String> {
    let net: String = saisie
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '%' && *c != '\u{a0}')
        .map(|c| if c == '.' { ',' } else { c })
        .collect();
    let erreur =
        || "Part invalide : un pourcentage de 0,01 à 100 (par exemple 50 ou 33,33).".to_string();
    if net.is_empty() {
        return Err(erreur());
    }
    let (e, d) = net.split_once(',').unwrap_or((net.as_str(), ""));
    if e.is_empty() && d.is_empty() {
        return Err(erreur());
    }
    if !e.chars().all(|c| c.is_ascii_digit())
        || !d.chars().all(|c| c.is_ascii_digit())
        || d.len() > 2
    {
        return Err(erreur());
    }
    let entiers: i32 = if e.is_empty() {
        0
    } else {
        e.parse().map_err(|_| erreur())?
    };
    let dec: i32 = match d.len() {
        0 => 0,
        1 => d.parse::<i32>().map_err(|_| erreur())? * 10,
        _ => d.parse().map_err(|_| erreur())?,
    };
    let bps = entiers
        .checked_mul(100)
        .and_then(|v| v.checked_add(dec))
        .ok_or_else(erreur)?;
    if (1..=10_000).contains(&bps) {
        Ok(bps)
    } else {
        Err(erreur())
    }
}

/// Une ligne du formulaire de répartition (un emplacement de payeur).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LigneBrouillon {
    /// Compte payeur choisi ; vide = emplacement inutilisé.
    pub compte: String,
    pub part: String,
    /// `1` (principal) ou `2` (suivant).
    pub rang: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Brouillon {
    pub categorie: String,
    pub lignes: Vec<LigneBrouillon>,
    pub date_effet: String,
    pub nature_piece: String,
    pub reference_piece: String,
    pub motif: String,
}

/// Valide la forme de la saisie et la convertit en corps du serveur. Les emplacements vides sont ignorés.
pub fn valider_designation(b: &Brouillon) -> Result<SaisieDesignation, String> {
    if b.categorie.trim().is_empty() {
        return Err("Choisissez la catégorie concernée.".into());
    }
    let mut parts = Vec::new();
    for (i, l) in b.lignes.iter().enumerate() {
        if l.compte.trim().is_empty() && l.part.trim().is_empty() {
            continue;
        }
        let compte = Uuid::parse_str(l.compte.trim())
            .map_err(|_| format!("Payeur {} : choisissez un compte.", i + 1))?;
        let part_bps = bps_depuis_saisie(&l.part).map_err(|m| format!("Payeur {} : {m}", i + 1))?;
        let rang = match l.rang.trim() {
            "2" => 2,
            _ => 1,
        };
        parts.push(SaisiePart {
            compte_id: compte,
            part_bps,
            rang,
        });
    }
    if parts.is_empty() {
        return Err("Indiquez au moins un payeur.".into());
    }
    let date_effet = NaiveDate::parse_from_str(b.date_effet.trim(), "%Y-%m-%d")
        .map_err(|_| "Indiquez la date d'effet.".to_string())?;
    let nature = b.nature_piece.trim();
    let reference = b.reference_piece.trim();
    let piece = match (nature.is_empty(), reference.is_empty()) {
        (true, true) => None,
        (false, false) => Some(SaisiePiece {
            nature: nature.to_string(),
            reference: reference.to_string(),
            document_id: None,
        }),
        _ => {
            return Err("Une pièce se décrit par sa nature et sa référence, ou pas du tout.".into())
        }
    };
    let motif = b.motif.trim();
    Ok(SaisieDesignation {
        categorie: b.categorie.trim().to_string(),
        parts,
        date_effet,
        piece,
        motif: (!motif.is_empty()).then(|| motif.to_string()),
    })
}

/// Pièce jointe après coup à une répartition en attente : nature et référence, toutes deux obligatoires.
pub fn valider_piece(nature: &str, reference: &str) -> Result<SaisiePiece, String> {
    let (nature, reference) = (nature.trim(), reference.trim());
    if nature.is_empty() || reference.is_empty() {
        return Err("Indiquez la nature et la référence de la pièce.".into());
    }
    Ok(SaisiePiece {
        nature: nature.to_string(),
        reference: reference.to_string(),
        document_id: None,
    })
}

/// Transfert à l'élève majeur : `toutes` s'envoie comme une liste vide.
pub fn valider_transfert(
    categorie: &str,
    date: &str,
    motif: &str,
) -> Result<SaisiePayeurMajeur, String> {
    let date_effet = NaiveDate::parse_from_str(date.trim(), "%Y-%m-%d")
        .map_err(|_| "Indiquez la date d'effet.".to_string())?;
    let categorie = categorie.trim();
    let categories = if categorie.is_empty() || categorie == "toutes" {
        Vec::new()
    } else {
        vec![categorie.to_string()]
    };
    let motif = motif.trim();
    Ok(SaisiePayeurMajeur {
        date_effet,
        categories,
        motif: (!motif.is_empty()).then(|| motif.to_string()),
    })
}

/// Recherche au guichet : nom et prénom complets (la recherche partielle est refusée par le serveur).
pub fn valider_recherche(nom: &str, prenom: &str) -> Result<(String, String), String> {
    let (n, p) = (nom.trim(), prenom.trim());
    if n.chars().count() < 2 || p.chars().count() < 2 {
        return Err("Saisissez le nom et le prénom complets du payeur.".into());
    }
    Ok((n.to_string(), p.to_string()))
}

/// Les conséquences d'un même changement de payeur, réunies pour une décision unique (appliquer ou refuser).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroupeConsequences {
    pub groupe: Uuid,
    pub categorie: String,
    pub date_effet: NaiveDate,
    pub lignes: Vec<ConsequenceDto>,
    /// Au moins une ligne attend encore une décision.
    pub a_decider: bool,
    pub credit_centimes: i64,
    pub debit_centimes: i64,
}

/// Réunit les lignes par changement de payeur, dans l'ordre du serveur ; les groupes à décider d'abord.
pub fn grouper(lignes: Vec<ConsequenceDto>) -> Vec<GroupeConsequences> {
    let mut groupes: Vec<GroupeConsequences> = Vec::new();
    for l in lignes {
        let existant = groupes
            .iter()
            .position(|g| g.groupe == l.designation_groupe_id);
        let g = match existant {
            Some(i) => &mut groupes[i],
            None => {
                groupes.push(GroupeConsequences {
                    groupe: l.designation_groupe_id,
                    categorie: l.categorie.clone(),
                    date_effet: l.date_effet,
                    lignes: Vec::new(),
                    a_decider: false,
                    credit_centimes: 0,
                    debit_centimes: 0,
                });
                groupes.last_mut().expect("groupe ajouté")
            }
        };
        g.a_decider |= l.statut == "proposee";
        match l.sens.as_str() {
            "credit" => g.credit_centimes += l.montant_centimes,
            "debit" => g.debit_centimes += l.montant_centimes,
            _ => {}
        }
        g.lignes.push(l);
    }
    groupes.sort_by_key(|g| !g.a_decider);
    groupes
}

/// Un mois facturé sur le total, pour la ligne d'une conséquence (« 4 mois sur 9 après le changement »).
pub fn phrase_mois(l: &ConsequenceDto) -> String {
    format!(
        "{} mois sur {} après la date d'effet",
        l.mois_apres, l.mois_total
    )
}

/// Un refus se motive (le serveur l'exige) : on le dit avant l'appel.
pub fn valider_refus(motif: &str) -> Result<String, String> {
    let m = motif.trim();
    if m.is_empty() {
        Err("Un refus se motive.".into())
    } else if m.chars().count() > 300 {
        Err("Motif trop long (300 caractères au plus).".into())
    } else {
        Ok(m.to_string())
    }
}

// ── Comptes débiteurs, prises en charge, tâches ────────────────────────────────────────────────

pub const TYPES_DEBITEUR: [(&str, &str); 3] = [
    ("", "Tous les types"),
    ("personne", "Personne"),
    ("organisme", "Organisme"),
];

pub fn libelle_nature_tache(code: &str) -> String {
    match code {
        "payeur_manquant" => "Payeur manquant".to_string(),
        "repartition_incomplete" => "Répartition incomplète".to_string(),
        "demande_repartition" => "Demande de répartition d'un parent".to_string(),
        "designation_a_accepter" => "Désignation à faire accepter".to_string(),
        "prise_en_charge_a_renouveler" => "Prise en charge à renouveler".to_string(),
        "part_non_couverte" => "Part non couverte".to_string(),
        "compte_a_verifier" => "Compte à vérifier".to_string(),
        "ligne_sans_periode" => "Ligne sans période".to_string(),
        "guichet_quota" => "Quota du guichet atteint".to_string(),
        "regularisation_regime_non_facturee" => "Régularisation de régime non facturée".to_string(),
        autre => autre.replace('_', " "),
    }
}

pub fn libelle_statut_prise(code: &str) -> &'static str {
    match code {
        "active" => "Active",
        "echue" => "Échue",
        "terminee" => "Terminée",
        _ => "—",
    }
}

pub fn libelle_statut_tache(code: &str) -> &'static str {
    match code {
        "ouverte" => "Ouverte",
        "resolue" => "Résolue",
        "abandonnee" => "Abandonnée",
        _ => "—",
    }
}

fn date_saisie(s: &str, quoi: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").map_err(|_| format!("Indiquez {quoi}."))
}

/// Forme d'un nouveau compte d'organisme. Le contrôle du SIRET (clé) et des règles Chorus Pro reste au serveur.
pub fn valider_organisme(
    libelle: &str,
    siret: &str,
    reference: &str,
    public: bool,
    chorus: bool,
) -> Result<SaisieOrganisme, String> {
    let l = libelle.trim();
    if l.is_empty() {
        return Err("Indiquez le nom de l'organisme.".into());
    }
    let s: String = siret.chars().filter(|c| !c.is_whitespace()).collect();
    if !s.is_empty() && (s.len() != 14 || !s.chars().all(|c| c.is_ascii_digit())) {
        return Err("Le SIRET compte 14 chiffres.".into());
    }
    let r = reference.trim();
    Ok(SaisieOrganisme {
        libelle: l.to_string(),
        siret: (!s.is_empty()).then_some(s),
        reference_client: (!r.is_empty()).then(|| r.to_string()),
        organisme_public: public,
        chorus_pro: chorus,
    })
}

/// Brouillon d'une prise en charge d'organisme.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BrouillonPrise {
    pub compte: String,
    pub eleve: Option<Uuid>,
    pub reference: String,
    pub du: String,
    pub au: String,
    pub categories: Vec<String>,
    pub plafond: String,
}

pub fn valider_prise(b: &BrouillonPrise) -> Result<SaisiePriseEnCharge, String> {
    let compte =
        Uuid::parse_str(b.compte.trim()).map_err(|_| "Choisissez l'organisme.".to_string())?;
    let eleve = b
        .eleve
        .ok_or_else(|| "Choisissez l'élève pris en charge.".to_string())?;
    let reference = b.reference.trim();
    if reference.is_empty() {
        return Err("Indiquez la référence du dossier de l'organisme.".into());
    }
    let du = date_saisie(&b.du, "le premier jour de la prise en charge")?;
    let au = date_saisie(&b.au, "le dernier jour de la prise en charge")?;
    if au < du {
        return Err("Le dernier jour précède le premier.".into());
    }
    if b.categories.is_empty() {
        return Err("Cochez au moins une catégorie prise en charge.".into());
    }
    let plafond = b.plafond.trim();
    let plafond_centimes = if plafond.is_empty() {
        None
    } else {
        Some(crate::modules::finances::modele::centimes_depuis_saisie(
            plafond,
        )?)
    };
    Ok(SaisiePriseEnCharge {
        compte_id: compte,
        eleve_id: eleve,
        reference: reference.to_string(),
        du,
        au,
        categories: b.categories.clone(),
        plafond_centimes,
    })
}

/// Réactivation d'une prise en charge échue : nouvelle fin et motif de 3 à 200 caractères.
pub fn valider_reactivation(au: &str, motif: &str) -> Result<(NaiveDate, String), String> {
    let au = date_saisie(au, "la nouvelle date de fin")?;
    let m = motif.trim();
    if m.chars().count() < 3 || m.chars().count() > 200 {
        return Err("Le motif compte de 3 à 200 caractères.".into());
    }
    Ok((au, m.to_string()))
}

/// Abandon d'une tâche : motif obligatoire, 300 caractères au plus.
pub fn valider_abandon(motif: &str) -> Result<String, String> {
    let m = motif.trim();
    if m.is_empty() {
        Err("Un abandon se motive.".into())
    } else if m.chars().count() > 300 {
        Err("Motif trop long (300 caractères au plus).".into())
    } else {
        Ok(m.to_string())
    }
}

/// Résumé du rapport d'alertes des prises en charge.
pub fn phrase_alertes(a_renouveler: i32, echues: i32) -> String {
    match (a_renouveler, echues) {
        (0, 0) => "Aucune prise en charge à renouveler ni échue.".to_string(),
        (r, e) => format!("{r} prise(s) en charge à renouveler, {e} échue(s)."),
    }
}

/// Combien d'autres payeurs sont désignés (nombre seulement : leur identité n'est jamais montrée).
pub fn phrase_autres_payeurs(n: i32) -> String {
    match n {
        0 => "Vous êtes le seul payeur désigné.".to_string(),
        1 => "1 autre payeur est désigné dans cette répartition.".to_string(),
        n => format!("{n} autres payeurs sont désignés dans cette répartition."),
    }
}

/// Retour après la réponse d'un payeur.
pub fn phrase_reponse(accepte: bool, statut: &str) -> String {
    match (accepte, statut) {
        (false, _) => "Répartition refusée : rien ne change, le secrétariat est prévenu.".to_string(),
        (true, "effective") => "Répartition acceptée : tous les payeurs ont répondu, elle s'applique à la date d'effet.".to_string(),
        (true, _) => "Répartition acceptée : elle s'appliquera quand les autres payeurs désignés l'auront acceptée.".to_string(),
    }
}

// ── Journal financier et quota du guichet ──────────────────────────────────────────────────────

/// Nombres de lignes proposés (le serveur borne à 500).
pub const LIMITES_JOURNAL: [(&str, &str); 3] = [
    ("50", "50 dernières"),
    ("100", "100 dernières"),
    ("500", "500 dernières"),
];

/// Geste du journal en français ; un code inconnu reste lisible.
pub fn libelle_geste(code: &str) -> String {
    match code {
        "guichet.rechercher" => "Recherche au guichet".to_string(),
        "guichet.consulter" => "Consultation au guichet".to_string(),
        "compte.consulter_protege" => {
            "Consultation d'un compte protégé ou de sa famille".to_string()
        }
        "alternance.conso" => "Repas et consommations selon la garde".to_string(),
        "compte.proteger" => "Compte protégé".to_string(),
        "compte.deproteger" => "Protection d'un compte levée".to_string(),
        "compte.protection_reglage" => "Réglage des comptes protégés".to_string(),
        "lot.fichier" => "Fichier de prélèvements téléchargé".to_string(),
        "lot_remboursement.generer" => "Fichier de virements produit".to_string(),
        "lot_remboursement.telecharger" => "Fichier de virements téléchargé".to_string(),
        "designation.accepter" => "Répartition acceptée par un payeur".to_string(),
        "designation.refuser" => "Répartition refusée par un payeur".to_string(),
        "consequences.refuser" => "Conséquences refusées".to_string(),
        "consequences.appliquer" => "Conséquences appliquées".to_string(),
        "prise_en_charge.reactiver" => "Prise en charge réactivée".to_string(),
        "prise_en_charge.creer" => "Prise en charge créée".to_string(),
        "guichet.quota_depasse" => "Quota du guichet dépassé".to_string(),
        "guichet.quota_regle" => "Quota du guichet modifié".to_string(),
        "compte.consulter" => "Compte consulté".to_string(),
        "compte.creer_organisme" => "Compte d'organisme créé".to_string(),
        autre => autre.replace(['.', '_'], " "),
    }
}

/// Casquette (rôle porté lors du geste) en clair ; inconnue = telle quelle.
pub fn libelle_casquette(code: &str) -> String {
    code.replace('_', " ")
}

/// Quota du guichet : entier de 1 à 1 000 ; le serveur contrôle aussi.
pub fn valider_quota(saisie: &str) -> Result<i32, String> {
    let n: i32 = saisie
        .trim()
        .parse()
        .map_err(|_| "Indiquez un nombre entier d'actions par jour.".to_string())?;
    if (1..=1000).contains(&n) {
        Ok(n)
    } else {
        Err("Le quota va de 1 à 1 000 actions par jour.".into())
    }
}

/// Limite choisie → nombre de lignes demandé (défaut 100).
pub fn limite_depuis(code: &str) -> u32 {
    code.parse()
        .ok()
        .filter(|n| (1..=500).contains(n))
        .unwrap_or(100)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn piece_et_transfert_au_majeur() {
        assert!(valider_piece("jugement", "  ").is_err());
        assert_eq!(
            valider_piece("jugement", " RG 12 ").unwrap().reference,
            "RG 12"
        );
        assert!(valider_transfert("toutes", "", "").is_err());
        assert!(valider_transfert("toutes", "2026-09-01", "")
            .unwrap()
            .categories
            .is_empty());
        assert_eq!(
            valider_transfert("cantine", "2026-09-01", "")
                .unwrap()
                .categories,
            ["cantine"]
        );
    }

    #[test]
    fn demande_de_repartition() {
        let id = "6f1c1f0e-0000-4000-8000-000000000001";
        let b = composer_demande_repartition(id, "scolarite", "  père absent  ").unwrap();
        assert_eq!(
            (b.categorie.as_str(), b.commentaire.as_deref()),
            ("scolarite", Some("père absent"))
        );
        assert_eq!(
            composer_demande_repartition(id, "toutes", " ")
                .unwrap()
                .commentaire,
            None
        );
        assert!(composer_demande_repartition("", "toutes", "").is_err());
        assert!(composer_demande_repartition(id, "inconnue", "").is_err());
    }

    #[test]
    fn rapport_de_reprise() {
        let r = ent_web_api::finances_comptes_types::RapportRepriseDto {
            comptes_crees: 3,
            pieces_rattachees: 2,
            foyers_a_verifier: 1,
            designations_creees: 4,
            eleves_a_verifier: 0,
        };
        let p = phrase_reprise(&r);
        assert!(
            p.contains("3 comptes créés") && p.contains("1 foyer à vérifier"),
            "{p}"
        );
        assert!(!p.contains("élève"), "{p}");
    }

    #[test]
    fn parts_en_points_de_base() {
        assert_eq!(bps_depuis_saisie("50"), Ok(5000));
        assert_eq!(bps_depuis_saisie("33,33"), Ok(3333));
        assert_eq!(bps_depuis_saisie("33.3 %"), Ok(3330));
        assert_eq!(bps_depuis_saisie("100"), Ok(10_000));
        assert_eq!(bps_depuis_saisie("0,01"), Ok(1));
        assert_eq!(bps_depuis_saisie(",5"), Ok(50));
        for mauvais in ["", "0", "100,01", "101", "abc", "1,234", "-5", ",", "5,,5"] {
            assert!(bps_depuis_saisie(mauvais).is_err(), "{mauvais}");
        }
    }

    #[test]
    fn pourcentage_lisible() {
        assert_eq!(pourcentage(10_000), "100\u{a0}%");
        assert_eq!(pourcentage(3333), "33,33\u{a0}%");
        assert_eq!(pourcentage(5050), "50,5\u{a0}%");
        assert_eq!(pourcentage(1), "0,01\u{a0}%");
    }

    #[test]
    fn solde_en_phrase() {
        assert!(phrase_solde(0).contains("à jour"));
        assert!(phrase_solde(12_345).starts_with("Reste à payer : 123,45"));
        assert!(phrase_solde(-500).contains("Crédit"));
    }

    fn ligne(compte: &str, part: &str, rang: &str) -> LigneBrouillon {
        LigneBrouillon {
            compte: compte.into(),
            part: part.into(),
            rang: rang.into(),
        }
    }

    #[test]
    fn designation_valide_et_emplacements_vides_ignores() {
        let a = Uuid::from_u128(1);
        let b = Uuid::from_u128(2);
        let d = Brouillon {
            categorie: "scolarite".into(),
            lignes: vec![
                ligne(&a.to_string(), "50", "1"),
                ligne(&b.to_string(), "50", "1"),
                ligne("", "", ""),
            ],
            date_effet: "2026-09-01".into(),
            ..Brouillon::default()
        };
        let s = valider_designation(&d).expect("valide");
        assert_eq!(s.parts.len(), 2);
        assert_eq!(s.parts[0].part_bps, 5000);
        assert!(s.piece.is_none() && s.motif.is_none());
    }

    #[test]
    fn designation_refusee_sur_la_forme() {
        let a = Uuid::from_u128(1).to_string();
        let base = Brouillon {
            categorie: "toutes".into(),
            lignes: vec![ligne(&a, "100", "1")],
            date_effet: "2026-09-01".into(),
            ..Brouillon::default()
        };
        assert!(valider_designation(&base).is_ok());
        let mut b = base.clone();
        b.categorie.clear();
        assert!(valider_designation(&b).is_err());
        let mut b = base.clone();
        b.lignes = vec![ligne("", "", "")];
        assert!(valider_designation(&b).is_err());
        let mut b = base.clone();
        b.lignes = vec![ligne(&a, "", "1")];
        assert!(valider_designation(&b).unwrap_err().contains("Payeur 1"));
        let mut b = base.clone();
        b.date_effet = "demain".into();
        assert!(valider_designation(&b).is_err());
        let mut b = base.clone();
        b.nature_piece = "jugement".into();
        assert!(valider_designation(&b).is_err());
        b.reference_piece = "RG 24/123".into();
        assert!(valider_designation(&b).unwrap().piece.is_some());
    }

    #[test]
    fn recherche_au_guichet_exige_nom_et_prenom() {
        assert!(valider_recherche("Dupont", "Marie").is_ok());
        assert!(valider_recherche("D", "Marie").is_err());
        assert!(valider_recherche("Dupont", " ").is_err());
    }

    #[test]
    fn designation_en_phrase() {
        assert!(phrase_designation("en_attente", 0).contains("acceptée"));
        assert!(phrase_designation("effective", 2).contains("2 conséquences"));
    }

    fn conseq(groupe: u128, sens: &str, montant: i64, statut: &str) -> ConsequenceDto {
        ConsequenceDto {
            id: Uuid::from_u128(1000 + montant as u128),
            designation_groupe_id: Uuid::from_u128(groupe),
            eleve_id: Uuid::from_u128(9),
            categorie: "scolarite".into(),
            date_effet: NaiveDate::from_ymd_opt(2026, 9, 1).unwrap(),
            sens: sens.into(),
            compte_id: Uuid::from_u128(5),
            ligne_id: Uuid::from_u128(6),
            facture_id: Uuid::from_u128(7),
            mois_total: 9,
            mois_apres: 4,
            montant_centimes: montant,
            statut: statut.into(),
        }
    }

    #[test]
    fn consequences_groupees_et_a_decider_en_premier() {
        let g = grouper(vec![
            conseq(1, "credit", 10_000, "appliquee"),
            conseq(2, "credit", 5000, "proposee"),
            conseq(2, "debit", 4000, "proposee"),
        ]);
        assert_eq!(g.len(), 2);
        assert_eq!(g[0].groupe, Uuid::from_u128(2));
        assert!(g[0].a_decider && !g[1].a_decider);
        assert_eq!((g[0].credit_centimes, g[0].debit_centimes), (5000, 4000));
        assert!(phrase_mois(&g[0].lignes[0]).starts_with("4 mois sur 9"));
    }

    #[test]
    fn refus_motive() {
        assert!(valider_refus("  ").is_err());
        assert!(valider_refus(&"x".repeat(301)).is_err());
        assert_eq!(valider_refus(" ok ").unwrap(), "ok");
    }

    #[test]
    fn organisme_forme_seulement() {
        let o = valider_organisme(" Mairie ", "123 456 789 00012", "", true, false).unwrap();
        assert_eq!(o.siret.as_deref(), Some("12345678900012"));
        assert!(o.reference_client.is_none());
        assert!(valider_organisme("", "", "", false, false).is_err());
        assert!(valider_organisme("X", "123", "", false, false).is_err());
        assert!(valider_organisme("X", "", "", false, false)
            .unwrap()
            .siret
            .is_none());
    }

    #[test]
    fn prise_en_charge_validee_sur_la_forme() {
        let base = BrouillonPrise {
            compte: Uuid::from_u128(3).to_string(),
            eleve: Some(Uuid::from_u128(4)),
            reference: "DOS-1".into(),
            du: "2026-09-01".into(),
            au: "2027-06-30".into(),
            categories: vec!["restauration".into()],
            plafond: "1 200,50".into(),
        };
        let s = valider_prise(&base).unwrap();
        assert_eq!(s.plafond_centimes, Some(120_050));
        let mut b = base.clone();
        b.plafond.clear();
        assert_eq!(valider_prise(&b).unwrap().plafond_centimes, None);
        let mut b = base.clone();
        b.au = "2026-08-01".into();
        assert!(valider_prise(&b).unwrap_err().contains("précède"));
        let mut b = base.clone();
        b.categories.clear();
        assert!(valider_prise(&b).is_err());
        let mut b = base.clone();
        b.eleve = None;
        assert!(valider_prise(&b).is_err());
        let mut b = base.clone();
        b.reference = " ".into();
        assert!(valider_prise(&b).is_err());
        let mut b = base;
        b.plafond = "abc".into();
        assert!(valider_prise(&b).is_err());
    }

    #[test]
    fn reactivation_et_abandon_motives() {
        assert!(valider_reactivation("2027-01-31", "ok").is_err());
        assert!(valider_reactivation("demain", "accord reçu").is_err());
        assert!(valider_reactivation("2027-01-31", "accord reçu").is_ok());
        assert!(valider_abandon(" ").is_err());
        assert!(valider_abandon(&"x".repeat(301)).is_err());
        assert!(valider_abandon("doublon").is_ok());
        assert!(libelle_nature_tache("compte_a_verifier").contains("vérifier"));
        assert!(phrase_alertes(0, 0).starts_with("Aucune"));
    }

    #[test]
    fn reponse_du_payeur_en_phrases() {
        assert!(phrase_autres_payeurs(0).contains("seul"));
        assert!(phrase_autres_payeurs(2).starts_with("2 autres"));
        assert!(phrase_reponse(false, "refusee").contains("secrétariat"));
        assert!(phrase_reponse(true, "effective").contains("s'applique"));
        assert!(phrase_reponse(true, "en_attente").contains("autres payeurs"));
    }

    #[test]
    fn journal_et_quota() {
        assert_eq!(
            libelle_geste("guichet.consulter"),
            "Consultation au guichet"
        );
        assert_eq!(
            libelle_geste("guichet.quota_regle"),
            "Quota du guichet modifié"
        );
        assert_eq!(libelle_geste("compte.verifier_x"), "compte verifier x");
        assert_eq!(valider_quota(" 30 "), Ok(30));
        for m in ["0", "1001", "x", "", "2,5"] {
            assert!(valider_quota(m).is_err(), "{m}");
        }
        assert_eq!(limite_depuis("500"), 500);
        assert_eq!(limite_depuis("9999"), 100);
        assert_eq!(limite_depuis("abc"), 100);
    }
}
