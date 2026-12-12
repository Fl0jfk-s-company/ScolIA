//! Achats de la comptabilité (socle 48, lots CG5 à CG7a) : libellés, saisies et affichage. **Aucune règle comptable** :
//! séparation des tâches, seuils, circuit de validation, rapprochement, carence d'IBAN et double validation des lots sont ceux du
//! serveur. L'écran sait seulement refuser une saisie illisible avant de l'envoyer, dire où en est un dossier et ne proposer
//! que les boutons qui ont un sens à cet état (le serveur répond 403 ou 409 sinon). **Aucun IBAN complet n'est affiché** : le
//! serveur ne renvoie que des masques ; un IBAN saisi part une fois et n'est jamais relu.

use chrono::NaiveDate;
use ent_types::comptabilite_achats::*;
use uuid::Uuid;

use crate::modules::finances::modele::{centimes_depuis_saisie, euros};

// ───────────────────────── libellés ─────────────────────────

pub fn libelle_etat_fournisseur(etat: &str) -> &'static str {
    match etat {
        "actif" => "Actif",
        "bloque" => "Bloqué",
        "archive" => "Archivé",
        "fusionne" => "Fusionné",
        _ => "—",
    }
}

pub fn libelle_etat_demande(etat: &str) -> &'static str {
    match etat {
        "brouillon" => "Brouillon",
        "soumise" => "Soumise",
        "a_completer" => "À compléter",
        "validee" => "Validée",
        "refusee" => "Refusée",
        "commandee" => "Commandée",
        "close" => "Close",
        "annulee" => "Annulée",
        _ => "—",
    }
}

pub fn libelle_etat_commande(etat: &str) -> &'static str {
    match etat {
        "emise" => "Émise",
        "partielle" => "Reçue en partie",
        "recue" => "Reçue",
        "close" => "Close",
        "annulee" => "Annulée",
        _ => "—",
    }
}

pub fn libelle_etat_facture(etat: &str) -> &'static str {
    match etat {
        "a_rapprocher" => "À rapprocher",
        "rapprochee" => "Rapprochée",
        "bloquee" => "Bloquée",
        "litige" => "En litige",
        "bon_a_payer_1" => "Premier bon à payer donné",
        "bon_a_payer" => "Bon à payer",
        "payee" => "Payée",
        "annulee" => "Annulée",
        _ => "—",
    }
}

pub fn libelle_etat_lot(etat: &str) -> &'static str {
    match etat {
        "brouillon" => "Brouillon",
        "a_valider" => "À valider",
        "valide" => "Validé",
        "genere" => "Fichier généré, non remis",
        "remis" => "Remis à la banque",
        "annule" => "Annulé",
        _ => "—",
    }
}

pub fn libelle_etat_banque(etat: &str) -> &'static str {
    match etat {
        "en_attente" => "En attente de décision",
        "valide" => "Validé",
        "refuse" => "Refusé",
        "remplace" => "Remplacé",
        _ => "—",
    }
}

pub fn libelle_niveau(niveau: &str) -> &'static str {
    match niveau {
        "responsable" => "responsable d'enveloppe",
        "direction" => "direction",
        "comptable" => "comptable",
        _ => "—",
    }
}

pub fn libelle_blocage(motif: &str) -> &'static str {
    match motif {
        "doublon" => "doublon probable d'une autre facture",
        "iban_different" => "l'IBAN imprimé diffère de l'IBAN validé du fournisseur",
        _ => "blocage",
    }
}

pub fn libelle_critere_doublon(critere: &str) -> &'static str {
    match critere {
        "siren" => "même SIREN",
        "nom" => "nom proche",
        "iban" => "même IBAN",
        _ => "ressemblance",
    }
}

pub fn libelle_vigilance(type_attestation: &str) -> &'static str {
    match type_attestation {
        "urssaf" => "Attestation de vigilance URSSAF",
        "fiscale" => "Attestation fiscale",
        "kbis" => "Extrait Kbis",
        "assurance" => "Assurance",
        _ => "Autre attestation",
    }
}

/// Types d'attestation proposés (liste fermée du serveur).
pub const TYPES_VIGILANCE: [(&str, &str); 5] = [
    ("urssaf", "Attestation de vigilance URSSAF"),
    ("fiscale", "Attestation fiscale"),
    ("kbis", "Extrait Kbis"),
    ("assurance", "Assurance"),
    ("autre", "Autre"),
];

pub const NATURES_ECART: [(&str, &str); 3] = [
    ("manquant", "Manquant"),
    ("abime", "Abîmé"),
    ("non_conforme", "Non conforme"),
];

pub const RESOLUTIONS_LITIGE: [(&str, &str); 3] = [
    ("avoir", "L'avoir attendu est arrivé"),
    ("accord", "Accord trouvé"),
    ("maintenue", "Facture maintenue telle quelle"),
];

pub fn libelle_exclusion(exclusion: &str) -> &'static str {
    match exclusion {
        "aucun_iban_valide" => "aucun IBAN validé (absent, en carence ou fournisseur inactif)",
        "deja_en_lot" => "déjà dans un lot",
        _ => "exclue",
    }
}

pub fn libelle_resultat_rapprochement(resultat: &str) -> &'static str {
    match resultat {
        "conforme" => "Conforme à la commande et aux réceptions",
        "ecart" => "Écart avec la commande ou les réceptions",
        "sans_commande" => "Sans commande (rattachée à un contrat ou saisie directe)",
        _ => "—",
    }
}

pub fn libelle_etape_decision(etape: &str) -> String {
    match etape {
        "soumission" => "Soumission".into(),
        "responsable" => "Validation du responsable".into(),
        "direction" => "Validation de la direction".into(),
        "annulation" => "Annulation".into(),
        "commande" => "Mise en commande".into(),
        autre => autre.replace('_', " "),
    }
}

pub fn jour(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

/// IBAN d'un fournisseur ou de l'établissement : toujours le masque du serveur, jamais le clair.
pub fn texte_iban(masque: &Option<String>) -> String {
    masque
        .clone()
        .unwrap_or_else(|| "aucun IBAN validé".to_string())
}

// ───────────────────────── saisies ─────────────────────────

fn date(s: &str, nom: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d")
        .map_err(|_| format!("{nom} : date obligatoire."))
}

fn date_facultative(s: &str, nom: &str) -> Result<Option<NaiveDate>, String> {
    if s.trim().is_empty() {
        Ok(None)
    } else {
        date(s, nom).map(Some)
    }
}

fn facultatif(s: &str) -> Option<String> {
    let s = s.trim();
    (!s.is_empty()).then(|| s.to_string())
}

fn identifiant(s: &str, nom: &str) -> Result<Uuid, String> {
    Uuid::parse_str(s.trim()).map_err(|_| format!("{nom} : choisissez une valeur."))
}

fn identifiant_facultatif(s: &str, nom: &str) -> Result<Option<Uuid>, String> {
    if s.trim().is_empty() {
        Ok(None)
    } else {
        identifiant(s, nom).map(Some)
    }
}

/// Motif obligatoire (3 caractères au moins), pour refuser, bloquer, annuler…
pub fn composer_motif(s: &str) -> Result<String, String> {
    let s = s.trim();
    if s.chars().count() < 3 {
        return Err("Le motif est obligatoire (3 caractères au moins).".into());
    }
    Ok(s.to_string())
}

/// Entier strictement positif (quantité).
pub fn quantite(s: &str, nom: &str) -> Result<i32, String> {
    match s.trim().parse::<i32>() {
        Ok(n) if n > 0 && n <= 1_000_000 => Ok(n),
        _ => Err(format!("{nom} : un entier positif.")),
    }
}

fn entier_positif_ou_nul(s: &str, nom: &str) -> Result<i32, String> {
    match s.trim() {
        "" => Ok(0),
        t => match t.parse::<i32>() {
            Ok(n) if (0..=1_000_000).contains(&n) => Ok(n),
            _ => Err(format!("{nom} : un entier positif ou nul.")),
        },
    }
}

/// TVA saisie en pourcentage (« 20 », « 5,5 ») → points de base ; vide : le serveur applique son taux par défaut.
pub fn tva_bp(s: &str) -> Result<Option<i32>, String> {
    let s = s.trim().replace(',', ".").replace('%', "");
    let s = s.trim();
    if s.is_empty() {
        return Ok(None);
    }
    let (e, d) = s.split_once('.').unwrap_or((s, ""));
    if e.is_empty()
        || !e.bytes().all(|b| b.is_ascii_digit())
        || d.len() > 2
        || !d.bytes().all(|b| b.is_ascii_digit())
    {
        return Err("TVA : un pourcentage (par exemple 20 ou 5,5).".into());
    }
    let entiers: i32 = e.parse().map_err(|_| "TVA invalide.".to_string())?;
    let dec: i32 = match d.len() {
        0 => 0,
        1 => d.parse::<i32>().unwrap_or(0) * 10,
        _ => d.parse().unwrap_or(0),
    };
    let bp = entiers * 100 + dec;
    if bp > 10_000 {
        return Err("TVA : au plus 100 %.".into());
    }
    Ok(Some(bp))
}

/// Clé de contrôle d'un IBAN (ISO 13616, mod 97) : refuse une faute de frappe avant l'envoi.
fn iban_cle_valide(iban: &str) -> bool {
    let (tete, queue) = iban.split_at(4);
    let mut reste: u32 = 0;
    for c in queue.chars().chain(tete.chars()) {
        let v = match c {
            '0'..='9' => c as u32 - '0' as u32,
            'A'..='Z' => c as u32 - 'A' as u32 + 10,
            _ => return false,
        };
        reste = if v >= 10 {
            (reste * 100 + v) % 97
        } else {
            (reste * 10 + v) % 97
        };
    }
    reste == 1
}

/// Nettoie un IBAN saisi (espaces, minuscules) et vérifie sa forme et sa clé ; le serveur revérifie.
pub fn normaliser_iban(s: &str) -> Result<String, String> {
    let n: String = s
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    let b = n.as_bytes();
    let forme = (14..=34).contains(&n.len())
        && n.is_ascii()
        && b[0].is_ascii_uppercase()
        && b[1].is_ascii_uppercase()
        && b[2].is_ascii_digit()
        && b[3].is_ascii_digit()
        && b.iter().all(|c| c.is_ascii_alphanumeric());
    if !forme {
        return Err(
            "IBAN illisible : deux lettres, deux chiffres, puis le numéro de compte.".into(),
        );
    }
    if !iban_cle_valide(&n) {
        return Err("La clé de cet IBAN est fausse : vérifiez la saisie.".into());
    }
    Ok(n)
}

#[allow(clippy::too_many_arguments)]
pub fn composer_fournisseur(
    raison: &str,
    siren: &str,
    siret: &str,
    tva_intracom: &str,
    courriel: &str,
    telephone: &str,
    delai: &str,
    fin_de_mois: bool,
    ignorer_doublon: bool,
) -> Result<CreerFournisseurBody, String> {
    let raison = raison.trim();
    if raison.is_empty() {
        return Err("La raison sociale est obligatoire.".into());
    }
    let siren = siren.trim();
    if !siren.is_empty() && (siren.len() != 9 || !siren.bytes().all(|b| b.is_ascii_digit())) {
        return Err("Le SIREN compte 9 chiffres.".into());
    }
    let siret = siret.trim().replace(' ', "");
    if !siret.is_empty() && (siret.len() != 14 || !siret.bytes().all(|b| b.is_ascii_digit())) {
        return Err("Le SIRET compte 14 chiffres.".into());
    }
    let courriel = courriel.trim();
    if !courriel.is_empty() && !courriel.contains('@') {
        return Err("Adresse de courriel illisible.".into());
    }
    let delai_reglement_jours = match delai.trim() {
        "" => None,
        t => Some(
            t.parse::<i32>()
                .ok()
                .filter(|n| (0..=365).contains(n))
                .ok_or("Délai de règlement : de 0 à 365 jours.")?,
        ),
    };
    Ok(CreerFournisseurBody {
        raison_sociale: raison.to_string(),
        siren: facultatif(siren),
        siret: facultatif(&siret),
        tva_intracom: facultatif(tva_intracom),
        courriel: facultatif(courriel),
        telephone: facultatif(telephone),
        delai_reglement_jours,
        fin_de_mois,
        ignorer_doublon,
        ..Default::default()
    })
}

/// Modification d'une fiche : seuls les champs remplis partent (une zone vide ne efface rien).
pub fn composer_modification_fournisseur(
    raison: &str,
    courriel: &str,
    telephone: &str,
    delai: &str,
) -> Result<ModifierFournisseurBody, String> {
    let courriel = courriel.trim();
    if !courriel.is_empty() && !courriel.contains('@') {
        return Err("Adresse de courriel illisible.".into());
    }
    let delai_reglement_jours = match delai.trim() {
        "" => None,
        t => Some(
            t.parse::<i32>()
                .ok()
                .filter(|n| (0..=365).contains(n))
                .ok_or("Délai de règlement : de 0 à 365 jours.")?,
        ),
    };
    let b = ModifierFournisseurBody {
        raison_sociale: facultatif(raison),
        courriel: facultatif(courriel),
        telephone: facultatif(telephone),
        delai_reglement_jours,
        ..Default::default()
    };
    if b.raison_sociale.is_none()
        && b.courriel.is_none()
        && b.telephone.is_none()
        && b.delai_reglement_jours.is_none()
    {
        return Err("Rien à modifier : remplissez au moins une zone.".into());
    }
    Ok(b)
}

pub fn composer_contact(
    nom: &str,
    fonction: &str,
    courriel: &str,
    telephone: &str,
    principal: bool,
) -> Result<AjouterContactBody, String> {
    if nom.trim().is_empty() {
        return Err("Le nom du contact est obligatoire.".into());
    }
    let courriel = courriel.trim();
    if !courriel.is_empty() && !courriel.contains('@') {
        return Err("Adresse de courriel illisible.".into());
    }
    Ok(AjouterContactBody {
        nom: nom.trim().to_string(),
        fonction: facultatif(fonction),
        courriel: facultatif(courriel),
        telephone: facultatif(telephone),
        principal,
    })
}

pub fn composer_proposition_iban(
    iban: &str,
    bic: &str,
    titulaire: &str,
    rib: &str,
) -> Result<ProposerIbanBody, String> {
    let iban = normaliser_iban(iban)?;
    if titulaire.trim().is_empty() {
        return Err("Le titulaire du compte est obligatoire.".into());
    }
    Ok(ProposerIbanBody {
        iban,
        bic: facultatif(bic),
        titulaire: titulaire.trim().to_string(),
        rib_reference: facultatif(rib),
    })
}

pub fn composer_contre_appel(numero: &str, note: &str) -> Result<ContreAppelBody, String> {
    if numero.trim().is_empty() {
        return Err("Le numéro appelé est obligatoire (celui d'un contact enregistré avant la proposition).".into());
    }
    let note =
        composer_motif(note).map_err(|_| "La note du contre-appel est obligatoire.".to_string())?;
    Ok(ContreAppelBody {
        numero: numero.trim().to_string(),
        note,
    })
}

pub fn composer_vigilance(
    type_attestation: &str,
    emise: &str,
    echeance: &str,
    reference: &str,
) -> Result<SaisirVigilanceBody, String> {
    if !TYPES_VIGILANCE.iter().any(|(c, _)| *c == type_attestation) {
        return Err("Type d'attestation : choisissez une valeur.".into());
    }
    let (emise_le, echeance) = (date(emise, "Émise le")?, date(echeance, "Échéance")?);
    if echeance < emise_le {
        return Err("L'échéance précède la date d'émission.".into());
    }
    Ok(SaisirVigilanceBody {
        type_attestation: type_attestation.to_string(),
        emise_le,
        echeance,
        reference: facultatif(reference),
    })
}

pub fn composer_fusion(cible: &str, motif: &str) -> Result<FusionnerFournisseursBody, String> {
    Ok(FusionnerFournisseursBody {
        cible_id: identifiant(cible, "Fournisseur qui absorbe la fiche")?,
        motif: composer_motif(motif)?,
    })
}

/// Une ligne de demande ou de commande en cours de saisie (toutes les zones sont du texte).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LigneSaisie {
    pub designation: String,
    pub quantite: String,
    pub prix_ht: String,
    pub tva: String,
    pub compte: String,
}

impl LigneSaisie {
    fn vide(&self) -> bool {
        self.designation.trim().is_empty()
            && self.prix_ht.trim().is_empty()
            && self.compte.trim().is_empty()
            && (self.quantite.trim().is_empty() || self.quantite.trim() == "1")
    }
}

/// Lignes saisies → corps de l'API. Les lignes entièrement vides sont ignorées ; au moins une ligne est exigée.
pub fn composer_lignes(lignes: &[LigneSaisie]) -> Result<Vec<LigneDemandeBody>, String> {
    let mut sortie = Vec::new();
    for (i, l) in lignes.iter().enumerate() {
        if l.vide() {
            continue;
        }
        let n = i + 1;
        if l.designation.trim().is_empty() {
            return Err(format!("Ligne {n} : la désignation est obligatoire."));
        }
        let quantite = quantite(&l.quantite, &format!("Ligne {n}, quantité"))?;
        let pu = centimes_depuis_saisie(&l.prix_ht)
            .map_err(|m| format!("Ligne {n}, prix unitaire HT : {m}"))?;
        let tva = tva_bp(&l.tva).map_err(|m| format!("Ligne {n} : {m}"))?;
        sortie.push(LigneDemandeBody {
            designation: Some(l.designation.trim().to_string()),
            quantite,
            pu_ht_centimes: Some(pu),
            tva_bp: tva,
            compte_numero: facultatif(&l.compte),
            ..Default::default()
        });
    }
    if sortie.is_empty() {
        return Err("Ajoutez au moins une ligne.".into());
    }
    Ok(sortie)
}

/// Total HT indicatif des lignes saisies (les totaux faisant foi sont ceux du serveur).
pub fn total_ht_saisi(lignes: &[LigneSaisie]) -> i64 {
    lignes
        .iter()
        .filter_map(|l| {
            let q = l.quantite.trim().parse::<i64>().ok()?;
            let p = centimes_depuis_saisie(&l.prix_ht).ok()?;
            Some(q.saturating_mul(p))
        })
        .sum()
}

pub fn composer_demande(
    objet: &str,
    fournisseur: &str,
    suggere: &str,
    date_souhaitee: &str,
    lieu: &str,
    justification: &str,
    lignes: &[LigneSaisie],
) -> Result<CreerDemandeBody, String> {
    if objet.trim().is_empty() {
        return Err("L'objet de la demande est obligatoire.".into());
    }
    Ok(CreerDemandeBody {
        objet: objet.trim().to_string(),
        fournisseur_id: identifiant_facultatif(fournisseur, "Fournisseur")?,
        fournisseur_suggere: facultatif(suggere),
        date_souhaitee: date_facultative(date_souhaitee, "Date souhaitée")?,
        lieu_livraison: facultatif(lieu),
        justification: facultatif(justification),
        lignes: composer_lignes(lignes)?,
    })
}

pub fn composer_devis(
    libelle: &str,
    montant: &str,
    piece: &str,
    retenu: bool,
) -> Result<AjouterDevisBody, String> {
    if libelle.trim().is_empty() {
        return Err("Le libellé du devis est obligatoire.".into());
    }
    let montant_ttc_centimes =
        centimes_depuis_saisie(montant).map_err(|m| format!("Montant TTC : {m}"))?;
    Ok(AjouterDevisBody {
        libelle: libelle.trim().to_string(),
        montant_ttc_centimes,
        piece_reference: facultatif(piece),
        retenu,
    })
}

/// Soumission : une dérogation à la règle des deux devis s'écrit avec son motif ; vide, rien n'est dérogé.
pub fn composer_soumission(derogation: &str) -> SoumettreDemandeBody {
    SoumettreDemandeBody {
        derogation_devis_motif: facultatif(derogation),
    }
}

/// Commande à partir de demandes validées cochées (d'un même fournisseur : le serveur le vérifie).
pub fn composer_commande_demandes(
    demande_ids: &[Uuid],
    livraison: &str,
    lieu: &str,
) -> Result<CreerCommandeBody, String> {
    if demande_ids.is_empty() {
        return Err("Cochez au moins une demande validée.".into());
    }
    Ok(CreerCommandeBody {
        demande_ids: demande_ids.to_vec(),
        date_livraison_prevue: date_facultative(livraison, "Livraison prévue")?,
        lieu_livraison: facultatif(lieu),
        ..Default::default()
    })
}

/// Commande d'urgence (sans demande) : fournisseur, objet et motif obligatoires, motif lisible du responsable.
pub fn composer_commande_urgence(
    fournisseur: &str,
    objet: &str,
    motif: &str,
    livraison: &str,
    lieu: &str,
    lignes: &[LigneSaisie],
) -> Result<CreerCommandeBody, String> {
    if objet.trim().is_empty() {
        return Err("L'objet de la commande est obligatoire.".into());
    }
    let motif =
        composer_motif(motif).map_err(|_| "Le motif de l'urgence est obligatoire.".to_string())?;
    Ok(CreerCommandeBody {
        demande_ids: Vec::new(),
        fournisseur_id: Some(identifiant(fournisseur, "Fournisseur")?),
        objet: Some(objet.trim().to_string()),
        motif_sans_demande: Some(motif),
        lignes: composer_lignes(lignes)?,
        date_livraison_prevue: date_facultative(livraison, "Livraison prévue")?,
        lieu_livraison: facultatif(lieu),
    })
}

/// Quantités saisies pour une ligne de commande à réceptionner.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LigneReceptionSaisie {
    pub ligne_id: Option<Uuid>,
    pub conforme: String,
    pub ecart: String,
    pub nature_ecart: String,
    pub commentaire: String,
}

pub fn composer_reception(
    nature: &str,
    jour_reception: &str,
    bon_livraison: &str,
    commentaire: &str,
    lignes: &[LigneReceptionSaisie],
) -> Result<EnregistrerReceptionBody, String> {
    let date_reception = date(jour_reception, "Date de réception")?;
    let nature = if nature == "service_fait" {
        "service_fait"
    } else {
        "livraison"
    };
    let mut corps = Vec::new();
    if nature == "livraison" {
        for l in lignes {
            let id = match l.ligne_id {
                Some(id) => id,
                None => continue,
            };
            let conforme = entier_positif_ou_nul(&l.conforme, "Quantité conforme")?;
            let ecart = entier_positif_ou_nul(&l.ecart, "Quantité en écart")?;
            if conforme == 0 && ecart == 0 {
                continue;
            }
            if ecart > 0 && !NATURES_ECART.iter().any(|(c, _)| *c == l.nature_ecart) {
                return Err("Un écart demande sa nature (manquant, abîmé, non conforme).".into());
            }
            corps.push(ReceptionLigneBody {
                commande_ligne_id: id,
                quantite_conforme: conforme,
                quantite_ecart: ecart,
                ecart_nature: (ecart > 0).then(|| l.nature_ecart.clone()),
                commentaire: facultatif(&l.commentaire),
            });
        }
        if corps.is_empty() {
            return Err("Saisissez au moins une quantité reçue.".into());
        }
    }
    Ok(EnregistrerReceptionBody {
        nature: Some(nature.to_string()),
        date_reception,
        bon_livraison_reference: facultatif(bon_livraison),
        commentaire: facultatif(commentaire),
        lignes: corps,
    })
}

#[allow(clippy::too_many_arguments)]
pub fn composer_facture(
    fournisseur: &str,
    nature: &str,
    origine: &str,
    commande: &str,
    reference: &str,
    jour_facture: &str,
    echeance: &str,
    iban_imprime: &str,
    piece: &str,
    lignes: &[LigneSaisie],
) -> Result<DeposerFactureBody, String> {
    if reference.trim().is_empty() {
        return Err("La référence portée par la facture est obligatoire.".into());
    }
    let nature = if nature == "avoir" {
        "avoir"
    } else {
        "facture"
    };
    let origine = identifiant_facultatif(origine, "Facture d'origine")?;
    if nature == "avoir" && origine.is_none() {
        return Err("Un avoir se rattache à sa facture d'origine.".into());
    }
    let iban_imprime = match iban_imprime.trim() {
        "" => None,
        t => Some(normaliser_iban(t)?),
    };
    let mut corps = Vec::new();
    for (i, l) in lignes.iter().enumerate() {
        let n = i + 1;
        if l.designation.trim().is_empty() && l.prix_ht.trim().is_empty() {
            continue;
        }
        if l.designation.trim().is_empty() {
            return Err(format!("Ligne {n} : la désignation est obligatoire."));
        }
        corps.push(LigneFactureBody {
            designation: l.designation.trim().to_string(),
            quantite: quantite(&l.quantite, &format!("Ligne {n}, quantité"))?,
            prix_unitaire_ht_centimes: centimes_depuis_saisie(&l.prix_ht)
                .map_err(|m| format!("Ligne {n}, prix unitaire HT : {m}"))?,
            tva_bp: tva_bp(&l.tva).map_err(|m| format!("Ligne {n} : {m}"))?,
            compte_numero: facultatif(&l.compte),
            commande_ligne_id: None,
        });
    }
    if corps.is_empty() {
        return Err("Ajoutez au moins une ligne.".into());
    }
    Ok(DeposerFactureBody {
        fournisseur_id: identifiant(fournisseur, "Fournisseur")?,
        nature: Some(nature.to_string()),
        facture_origine_id: origine,
        commande_id: identifiant_facultatif(commande, "Commande")?,
        contrat_id: None,
        reference_fournisseur: reference.trim().to_string(),
        date_facture: date(jour_facture, "Date de la facture")?,
        date_echeance: date_facultative(echeance, "Échéance")?,
        iban_imprime,
        piece_reference: facultatif(piece),
        lignes: corps,
    })
}

/// Facture saisie depuis une pièce entrante : une facture (jamais un avoir), sans commande, la pièce étant posée par le serveur.
pub fn composer_facture_piece(
    fournisseur: &str,
    reference: &str,
    jour_facture: &str,
    echeance: &str,
    iban_imprime: &str,
    lignes: &[LigneSaisie],
) -> Result<DeposerFactureBody, String> {
    composer_facture(
        fournisseur,
        "facture",
        "",
        "",
        reference,
        jour_facture,
        echeance,
        iban_imprime,
        "",
        lignes,
    )
}

pub fn composer_litige(motif: &str, avoir_attendu: &str) -> Result<OuvrirLitigeBody, String> {
    let avoir_attendu_centimes = match avoir_attendu.trim() {
        "" => None,
        t => Some(centimes_depuis_saisie(t).map_err(|m| format!("Avoir attendu : {m}"))?),
    };
    Ok(OuvrirLitigeBody {
        motif: composer_motif(motif)?,
        avoir_attendu_centimes,
    })
}

pub fn composer_cloture_litige(
    resolution: &str,
    message: &str,
) -> Result<ClorreLitigeBody, String> {
    if !RESOLUTIONS_LITIGE.iter().any(|(c, _)| *c == resolution) {
        return Err("Résolution : choisissez une valeur.".into());
    }
    Ok(ClorreLitigeBody {
        resolution: resolution.to_string(),
        message: facultatif(message),
    })
}

pub fn composer_emetteur(
    libelle: &str,
    iban: &str,
    bic: &str,
    titulaire: &str,
) -> Result<DefinirEmetteurBody, String> {
    if libelle.trim().is_empty() || titulaire.trim().is_empty() {
        return Err("Le libellé et le titulaire du compte sont obligatoires.".into());
    }
    Ok(DefinirEmetteurBody {
        libelle: libelle.trim().to_string(),
        iban: normaliser_iban(iban)?,
        bic: facultatif(bic),
        titulaire: titulaire.trim().to_string(),
    })
}

/// Factures cochées **et** affichées **et** payables : seules celles-là partent dans un lot (jamais une sélection masquée).
pub fn factures_a_envoyer(affichees: &[FacturePayableDto], cochees: &[Uuid]) -> Vec<Uuid> {
    affichees
        .iter()
        .filter(|f| f.payable && cochees.contains(&f.facture_id))
        .map(|f| f.facture_id)
        .collect()
}

pub fn total_selection(affichees: &[FacturePayableDto], cochees: &[Uuid]) -> i64 {
    affichees
        .iter()
        .filter(|f| f.payable && cochees.contains(&f.facture_id))
        .map(|f| f.montant_centimes)
        .sum()
}

pub fn nb_cochees_masquees(affichees: &[FacturePayableDto], cochees: &[Uuid]) -> usize {
    cochees
        .iter()
        .filter(|c| !affichees.iter().any(|f| f.facture_id == **c && f.payable))
        .count()
}

pub fn composer_preparation_lot(
    execution: &str,
    affichees: &[FacturePayableDto],
    cochees: &[Uuid],
) -> Result<PreparerLotBody, String> {
    let ids = factures_a_envoyer(affichees, cochees);
    if ids.is_empty() {
        return Err("Cochez au moins une facture payable.".into());
    }
    Ok(PreparerLotBody {
        date_execution: date_facultative(execution, "Date d'exécution")?,
        facture_ids: Some(ids),
        horizon_jours: None,
    })
}

// ───────────────────────── phrases ─────────────────────────

pub fn phrase_totaux_facture(f: &FactureFournisseurDto) -> String {
    format!(
        "{} HT · TVA {} · {} TTC",
        euros(f.total_ht_centimes),
        euros(f.total_tva_centimes),
        euros(f.total_ttc_centimes)
    )
}

pub fn phrase_demande(d: &DemandeDto) -> String {
    format!(
        "{} · {} · {} TTC · {}",
        d.numero,
        d.objet,
        euros(d.total_ttc_centimes),
        libelle_etat_demande(&d.etat)
    )
}

/// Où en est la demande : qui doit agir ensuite (le serveur fixe le circuit).
pub fn phrase_circuit(d: &DemandeDto) -> String {
    match d.etat.as_str() {
        "soumise" => match d.etape_attendue.as_deref() {
            Some(e) => format!("Attend la validation : {}.", libelle_niveau(e)),
            None => "Soumise, en attente de validation.".to_string(),
        },
        "a_completer" => "Renvoyée au demandeur pour être complétée.".to_string(),
        "refusee" => format!(
            "Refusée{}.",
            d.motif_decision
                .as_deref()
                .map(|m| format!(" : {m}"))
                .unwrap_or_default()
        ),
        "validee" => "Validée : elle peut être mise en commande.".to_string(),
        "commandee" => "Mise en commande.".to_string(),
        _ => String::new(),
    }
}

pub fn phrase_disponible(d: &DisponibleCompteDto) -> String {
    if !d.budgete {
        return format!(
            "Compte {} ({}) : hors budget, aucun contrôle du disponible.",
            d.compte_numero, d.compte_libelle
        );
    }
    let apres = d.disponible_apres_centimes;
    let fin = if apres < 0 {
        format!("dépassement de {} (à décider, pas interdit)", euros(-apres))
    } else {
        format!("il restera {}", euros(apres))
    };
    format!(
        "Compte {} ({}) : voté {}, réalisé {}, réservé {}, cette demande {} : {}.",
        d.compte_numero,
        d.compte_libelle,
        euros(d.vote_centimes),
        euros(d.realise_centimes),
        euros(d.reserve_centimes),
        euros(d.demande_centimes),
        fin
    )
}

pub fn avertissements_controle(c: &ControleDemandeDto) -> Vec<String> {
    let mut v = Vec::new();
    if c.depassement {
        v.push(
            "Dépassement du disponible : le valideur devra le décider avec un motif.".to_string(),
        );
    }
    if let Some(n) = &c.doublon_probable {
        v.push(format!(
            "Doublon probable : la demande {n} lui ressemble (même objet, même montant, 30 jours)."
        ));
    }
    if c.devis_requis {
        v.push(format!(
            "Deux devis sont requis au-delà de {} : {} fourni(s).",
            euros(c.seuil_devis_centimes),
            c.devis_fournis
        ));
    }
    if c.niveau_requis == "direction" {
        v.push(format!(
            "Au-delà de {} : la direction valide aussi.",
            euros(c.seuil_direction_centimes)
        ));
    }
    v
}

pub fn phrase_commande(c: &CommandeDto) -> String {
    format!(
        "{} · {} · {} · {} TTC · {}",
        c.numero,
        c.fournisseur_nom,
        c.objet,
        euros(c.total_ttc_centimes),
        libelle_etat_commande(&c.etat)
    )
}

pub fn phrase_ligne_commande(l: &LigneCommandeDto) -> String {
    format!(
        "{} × {} {} à {} HT · conforme {} · écart {} · reste à recevoir {}",
        l.designation,
        l.quantite,
        l.unite,
        euros(l.prix_unitaire_ht_centimes),
        l.quantite_conforme,
        l.quantite_ecart,
        l.reste_a_recevoir
    )
}

pub fn phrase_reliquat(r: &ReliquatDto) -> String {
    let retard = if r.en_retard { " · en retard" } else { "" };
    let relance = if r.relance_proposee {
        " · relance proposée"
    } else {
        ""
    };
    let prevue = r
        .date_livraison_prevue
        .map(|d| format!(" · prévue le {}", jour(d)))
        .unwrap_or_default();
    format!(
        "{} · {} · {} : reste {}{prevue}{retard}{relance}",
        r.commande_numero, r.fournisseur_numero, r.designation, r.reste_a_recevoir
    )
}

pub fn phrase_facture(f: &FactureFournisseurDto) -> String {
    let nature = if f.nature == "avoir" {
        "Avoir"
    } else {
        "Facture"
    };
    format!(
        "{nature} {} · {} · réf. {} · échéance {} · {} TTC · {}",
        f.numero,
        f.fournisseur_nom,
        f.reference_fournisseur,
        jour(f.date_echeance),
        euros(f.total_ttc_centimes),
        libelle_etat_facture(&f.etat)
    )
}

pub fn phrase_blocage(f: &FactureFournisseurDto) -> Option<String> {
    let motif = f.blocage_motif.as_deref()?;
    Some(format!(
        "Facture bloquée : {}{}.",
        libelle_blocage(motif),
        f.blocage_detail
            .as_deref()
            .map(|d| format!(" ({d})"))
            .unwrap_or_default()
    ))
}

pub fn phrase_rapprochement(r: &RapprochementDto) -> String {
    let mut s = libelle_resultat_rapprochement(&r.resultat).to_string();
    if r.resultat == "ecart" {
        s.push_str(&format!(
            " : écart de prix {}, {} ligne(s) hors commande, {} ligne(s) non reçue(s) ; tolérance {} ({}).",
            euros(r.ecart_prix_centimes),
            r.lignes_hors_commande,
            r.lignes_non_recues,
            euros(r.tolerance_centimes),
            if r.dans_tolerance { "respectée" } else { "dépassée" }
        ));
    } else {
        s.push('.');
    }
    if let Some(m) = &r.accepte_motif {
        s.push_str(&format!(" Écart accepté : {m}."));
    }
    s
}

pub fn phrase_lot(l: &LotPaiementDto) -> String {
    format!(
        "{} · exécution le {} · {} paiement(s) · {} · {}",
        l.numero,
        jour(l.date_execution),
        l.nb_paiements,
        euros(l.total_centimes),
        libelle_etat_lot(&l.etat)
    )
}

/// Ce que le lot doit encore franchir (le serveur décide, l'écran le dit).
pub fn phrase_etape_lot(l: &LotPaiementDto) -> String {
    match l.etat.as_str() {
        "brouillon" => "À soumettre à la validation.".to_string(),
        "a_valider" => {
            if l.double_validation {
                let faites = u8::from(l.valide_1_par_user_id.is_some());
                format!(
                    "Double validation : {faites} sur 2 donnée(s) ; chaque valideur se réauthentifie et ne peut pas être le préparateur ni l'autre valideur."
                )
            } else {
                "À valider : le valideur se réauthentifie et n'est pas le préparateur.".to_string()
            }
        }
        "valide" => "Validé : le fichier de virement peut être généré.".to_string(),
        "genere" => "Fichier généré mais pas remis à la banque : aucun paiement n'est enregistré tant qu'il n'est pas remis.".to_string(),
        "remis" => "Remis : les paiements sont enregistrés.".to_string(),
        "annule" => format!(
            "Lot annulé{}.",
            l.annule_motif.as_deref().map(|m| format!(" : {m}")).unwrap_or_default()
        ),
        _ => String::new(),
    }
}

pub fn phrase_iban_banque(b: &BanqueFournisseurDto) -> String {
    let carence = b
        .carence_fin
        .map(|d| format!(" · aucun paiement avant le {}", jour(d)))
        .unwrap_or_default();
    format!(
        "{} · {}{carence}",
        b.iban_masque,
        libelle_etat_banque(&b.etat)
    )
}

pub fn phrase_vigilance(v: &VigilanceDto) -> String {
    format!(
        "{} · échéance {}{}",
        libelle_vigilance(&v.type_attestation),
        jour(v.echeance),
        if v.expiree { " · expirée" } else { "" }
    )
}

pub fn phrase_fusion(f: &FusionFournisseursDto) -> String {
    format!(
        "{} absorbé par {} : {} demande(s), {} commande(s), {} contrat(s), {} facture(s), {} article(s) rattachés.",
        f.source_numero, f.cible_numero, f.demandes, f.commandes, f.contrats, f.factures, f.articles
    )
}

// ───────────────────────── boutons selon l'état ─────────────────────────

/// Boutons qui ont un sens à cet état de demande ; le serveur juge des droits et du circuit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ActionsDemande {
    pub soumettre: bool,
    pub devis: bool,
    pub decider: bool,
    pub annuler: bool,
}

pub fn actions_demande(etat: &str) -> ActionsDemande {
    ActionsDemande {
        soumettre: matches!(etat, "brouillon" | "a_completer"),
        devis: matches!(etat, "brouillon" | "a_completer"),
        decider: etat == "soumise",
        annuler: matches!(etat, "brouillon" | "soumise" | "a_completer" | "validee"),
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ActionsCommande {
    pub envoyer: bool,
    pub receptionner: bool,
    pub solder: bool,
    pub annuler: bool,
}

pub fn actions_commande(c: &CommandeDto) -> ActionsCommande {
    ActionsCommande {
        envoyer: c.etat == "emise" && c.envoyee_le.is_none(),
        receptionner: matches!(c.etat.as_str(), "emise" | "partielle"),
        solder: matches!(c.etat.as_str(), "partielle" | "recue"),
        annuler: matches!(c.etat.as_str(), "emise"),
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ActionsFacture {
    pub rapprocher: bool,
    pub accepter_ecart: bool,
    pub debloquer: bool,
    pub bon_a_payer: bool,
    pub litige: bool,
    pub echanger: bool,
    pub clore_litige: bool,
    pub annuler: bool,
}

pub fn actions_facture(etat: &str) -> ActionsFacture {
    ActionsFacture {
        rapprocher: etat == "a_rapprocher",
        accepter_ecart: etat == "a_rapprocher",
        debloquer: etat == "bloquee",
        bon_a_payer: matches!(etat, "rapprochee" | "bon_a_payer_1"),
        litige: matches!(etat, "a_rapprocher" | "rapprochee" | "bloquee"),
        echanger: etat == "litige",
        clore_litige: etat == "litige",
        annuler: matches!(
            etat,
            "a_rapprocher" | "rapprochee" | "bloquee" | "litige" | "bon_a_payer_1" | "bon_a_payer"
        ),
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ActionsLot {
    pub soumettre: bool,
    pub valider: bool,
    pub fichier: bool,
    pub remettre: bool,
    pub annuler: bool,
}

pub fn actions_lot(etat: &str) -> ActionsLot {
    ActionsLot {
        soumettre: etat == "brouillon",
        valider: etat == "a_valider",
        fichier: matches!(etat, "valide" | "genere"),
        remettre: etat == "genere",
        annuler: matches!(etat, "brouillon" | "a_valider" | "valide" | "genere"),
    }
}

/// Nom de fichier proposé au téléchargement : celui du serveur, réduit à des caractères sûrs.
pub fn nom_fichier_sur(nom: &str) -> String {
    let n: String = nom
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .take(80)
        .collect();
    if n.is_empty() || n.starts_with('.') {
        "virement.xml".to_string()
    } else {
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ligne(d: &str, q: &str, p: &str, t: &str) -> LigneSaisie {
        LigneSaisie {
            designation: d.into(),
            quantite: q.into(),
            prix_ht: p.into(),
            tva: t.into(),
            compte: String::new(),
        }
    }

    fn identifiant_n(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    #[test]
    fn iban_normalise_et_cle_controlee() {
        assert_eq!(
            normaliser_iban("fr76 3000 6000 0112 3456 7890 189").unwrap(),
            "FR7630006000011234567890189"
        );
        assert!(normaliser_iban("FR7630006000011234567890188").is_err());
        assert!(normaliser_iban("12345").is_err());
        assert!(normaliser_iban("FR76 3000 é").is_err());
        assert!(normaliser_iban("").is_err());
    }

    #[test]
    fn tva_en_points_de_base() {
        assert_eq!(tva_bp("").unwrap(), None);
        assert_eq!(tva_bp("20").unwrap(), Some(2000));
        assert_eq!(tva_bp("5,5 %").unwrap(), Some(550));
        assert_eq!(tva_bp("2.1").unwrap(), Some(210));
        assert!(tva_bp("abc").is_err());
        assert!(tva_bp("101").is_err());
        assert!(tva_bp("5,555").is_err());
    }

    #[test]
    fn fournisseur_saisie_refusee_si_illisible() {
        assert!(composer_fournisseur("", "", "", "", "", "", "", false, false).is_err());
        assert!(
            composer_fournisseur("Papeterie", "123", "", "", "", "", "", false, false).is_err()
        );
        assert!(
            composer_fournisseur("Papeterie", "", "123", "", "", "", "", false, false).is_err()
        );
        assert!(composer_fournisseur(
            "Papeterie",
            "",
            "",
            "",
            "sans-arobase",
            "",
            "",
            false,
            false
        )
        .is_err());
        assert!(
            composer_fournisseur("Papeterie", "", "", "", "", "", "400", false, false).is_err()
        );
        let b = composer_fournisseur(
            " Papeterie ",
            "123456789",
            "",
            "",
            "a@b.fr",
            "",
            "30",
            true,
            false,
        )
        .unwrap();
        assert_eq!(b.raison_sociale, "Papeterie");
        assert_eq!(b.siren.as_deref(), Some("123456789"));
        assert_eq!(b.delai_reglement_jours, Some(30));
        assert!(b.fin_de_mois && !b.ignorer_doublon);
    }

    #[test]
    fn modification_sans_rien_est_refusee_et_les_zones_vides_ne_effacent_pas() {
        assert!(composer_modification_fournisseur("", "", "", "").is_err());
        let b = composer_modification_fournisseur("", "x@y.fr", "", "").unwrap();
        assert_eq!(b.courriel.as_deref(), Some("x@y.fr"));
        assert!(b.raison_sociale.is_none() && b.telephone.is_none());
    }

    #[test]
    fn proposition_iban_ne_garde_que_l_iban_normalise() {
        let b =
            composer_proposition_iban("FR76 3000 6000 0112 3456 7890 189", "", "Papeterie SA", "")
                .unwrap();
        assert_eq!(b.iban, "FR7630006000011234567890189");
        assert!(
            composer_proposition_iban("FR76 3000 6000 0112 3456 7890 189", "", " ", "").is_err()
        );
        assert!(composer_proposition_iban("FR00", "", "X", "").is_err());
    }

    #[test]
    fn contre_appel_exige_numero_et_note() {
        assert!(composer_contre_appel("", "ok").is_err());
        assert!(composer_contre_appel("0102030405", "").is_err());
        assert!(
            composer_contre_appel("0102030405", "Confirmé par la comptable du fournisseur").is_ok()
        );
    }

    #[test]
    fn vigilance_echeance_apres_emission() {
        assert!(composer_vigilance("urssaf", "2026-12-01", "2026-06-01", "").is_err());
        assert!(composer_vigilance("inconnu", "2026-01-01", "2026-06-01", "").is_err());
        assert!(composer_vigilance("urssaf", "2026-01-01", "2026-06-01", "A1").is_ok());
    }

    #[test]
    fn lignes_vides_ignorees_et_au_moins_une_exigee() {
        assert!(composer_lignes(&[LigneSaisie::default()]).is_err());
        let l = composer_lignes(&[
            ligne("Ramettes", "10", "4,50", "20"),
            LigneSaisie::default(),
        ])
        .unwrap();
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].pu_ht_centimes, Some(450));
        assert_eq!(l[0].tva_bp, Some(2000));
        assert!(composer_lignes(&[ligne("", "1", "4", "")]).is_err());
        assert!(composer_lignes(&[ligne("X", "0", "4", "")]).is_err());
        assert!(composer_lignes(&[ligne("X", "1", "abc", "")]).is_err());
    }

    #[test]
    fn total_indicatif_ignore_les_lignes_illisibles() {
        let t = total_ht_saisi(&[
            ligne("a", "2", "10", ""),
            ligne("b", "x", "5", ""),
            ligne("c", "1", "0,50", ""),
        ]);
        assert_eq!(t, 2050);
    }

    #[test]
    fn demande_objet_et_lignes_obligatoires() {
        assert!(composer_demande("", "", "", "", "", "", &[ligne("a", "1", "1", "")]).is_err());
        assert!(composer_demande("Objet", "", "", "", "", "", &[]).is_err());
        assert!(composer_demande(
            "Objet",
            "pas-un-uuid",
            "",
            "",
            "",
            "",
            &[ligne("a", "1", "1", "")]
        )
        .is_err());
        assert!(composer_demande(
            "Objet",
            "",
            "",
            "demain",
            "",
            "",
            &[ligne("a", "1", "1", "")]
        )
        .is_err());
        let b = composer_demande(
            "Objet",
            "",
            "Fournisseur X",
            "2027-01-15",
            "Accueil",
            "",
            &[ligne("a", "1", "1", "")],
        )
        .unwrap();
        assert_eq!(b.fournisseur_suggere.as_deref(), Some("Fournisseur X"));
        assert!(b.fournisseur_id.is_none());
    }

    #[test]
    fn devis_et_soumission() {
        assert!(composer_devis("", "10", "", true).is_err());
        assert!(composer_devis("Devis A", "abc", "", true).is_err());
        assert_eq!(
            composer_devis("Devis A", "1 200,00", "", true)
                .unwrap()
                .montant_ttc_centimes,
            120_000
        );
        assert!(composer_soumission("  ").derogation_devis_motif.is_none());
        assert!(composer_soumission("Fournisseur unique")
            .derogation_devis_motif
            .is_some());
    }

    #[test]
    fn commande_depuis_demandes_et_urgence() {
        assert!(composer_commande_demandes(&[], "", "").is_err());
        assert_eq!(
            composer_commande_demandes(&[identifiant_n(1)], "", "")
                .unwrap()
                .demande_ids
                .len(),
            1
        );
        let f = identifiant_n(9).to_string();
        assert!(
            composer_commande_urgence(&f, "Fuite", "", "", "", &[ligne("a", "1", "1", "")])
                .is_err()
        );
        assert!(composer_commande_urgence(
            "",
            "Fuite",
            "Fuite d'eau",
            "",
            "",
            &[ligne("a", "1", "1", "")]
        )
        .is_err());
        let b = composer_commande_urgence(
            &f,
            "Fuite",
            "Fuite d'eau",
            "",
            "",
            &[ligne("a", "1", "1", "")],
        )
        .unwrap();
        assert!(b.demande_ids.is_empty());
        assert_eq!(b.motif_sans_demande.as_deref(), Some("Fuite d'eau"));
    }

    #[test]
    fn reception_ecart_demande_sa_nature_et_service_fait_sans_ligne() {
        let id = identifiant_n(5);
        let l = LigneReceptionSaisie {
            ligne_id: Some(id),
            conforme: "8".into(),
            ecart: "2".into(),
            nature_ecart: String::new(),
            commentaire: String::new(),
        };
        assert!(
            composer_reception("livraison", "2026-12-12", "", "", std::slice::from_ref(&l))
                .is_err()
        );
        let ok = LigneReceptionSaisie {
            nature_ecart: "abime".into(),
            ..l
        };
        let b = composer_reception("livraison", "2026-12-12", "BL1", "", &[ok]).unwrap();
        assert_eq!(b.lignes[0].ecart_nature.as_deref(), Some("abime"));
        assert!(composer_reception(
            "livraison",
            "2026-12-12",
            "",
            "",
            &[LigneReceptionSaisie {
                ligne_id: Some(id),
                ..Default::default()
            }]
        )
        .is_err());
        assert!(composer_reception("livraison", "", "", "", &[]).is_err());
        let sf = composer_reception("service_fait", "2026-12-12", "", "", &[]).unwrap();
        assert!(sf.lignes.is_empty());
    }

    fn lf() -> LigneSaisie {
        LigneSaisie {
            designation: "Papier".into(),
            quantite: "2".into(),
            prix_ht: "10".into(),
            tva: "20".into(),
            compte: "606".into(),
        }
    }

    #[test]
    fn facture_avoir_exige_son_origine_et_iban_imprime_controle() {
        let f = identifiant_n(3).to_string();
        assert!(
            composer_facture(&f, "facture", "", "", "", "2026-12-01", "", "", "", &[lf()]).is_err()
        );
        assert!(
            composer_facture(&f, "avoir", "", "", "R1", "2026-12-01", "", "", "", &[lf()]).is_err()
        );
        assert!(composer_facture(
            &f,
            "facture",
            "",
            "",
            "R1",
            "2026-12-01",
            "",
            "FR00",
            "",
            &[lf()]
        )
        .is_err());
        assert!(
            composer_facture(&f, "facture", "", "", "R1", "2026-12-01", "", "", "", &[]).is_err()
        );
        assert!(composer_facture(
            "",
            "facture",
            "",
            "",
            "R1",
            "2026-12-01",
            "",
            "",
            "",
            &[lf()]
        )
        .is_err());
        let b = composer_facture(
            &f,
            "facture",
            "",
            "",
            "R1",
            "2026-12-01",
            "2027-01-01",
            "FR76 3000 6000 0112 3456 7890 189",
            "",
            &[lf()],
        )
        .unwrap();
        assert_eq!(
            b.iban_imprime.as_deref(),
            Some("FR7630006000011234567890189")
        );
        assert_eq!(b.lignes[0].prix_unitaire_ht_centimes, 1000);
        let a = composer_facture(
            &f,
            "avoir",
            &identifiant_n(4).to_string(),
            "",
            "AV1",
            "2026-12-01",
            "",
            "",
            "",
            &[lf()],
        )
        .unwrap();
        assert_eq!(a.nature.as_deref(), Some("avoir"));
    }

    #[test]
    fn litige_et_cloture() {
        assert!(composer_litige("", "").is_err());
        assert!(composer_litige("Marchandise abîmée", "x").is_err());
        assert_eq!(
            composer_litige("Marchandise abîmée", "50,00")
                .unwrap()
                .avoir_attendu_centimes,
            Some(5000)
        );
        assert!(composer_cloture_litige("autre", "").is_err());
        assert!(composer_cloture_litige("avoir", "").is_ok());
    }

    fn payable(n: u128, ok: bool, montant: i64) -> FacturePayableDto {
        FacturePayableDto {
            facture_id: identifiant_n(n),
            numero: format!("FF{n}"),
            fournisseur_id: identifiant_n(100),
            fournisseur_nom: "X".into(),
            date_echeance: NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
            montant_centimes: montant,
            payable: ok,
            exclusion: (!ok).then(|| "aucun_iban_valide".to_string()),
        }
    }

    #[test]
    fn un_lot_ne_part_qu_avec_les_factures_payables_cochees_et_affichees() {
        let l = vec![
            payable(1, true, 1000),
            payable(2, false, 500),
            payable(3, true, 250),
        ];
        let coches = vec![identifiant_n(1), identifiant_n(2), identifiant_n(99)];
        assert_eq!(factures_a_envoyer(&l, &coches), vec![identifiant_n(1)]);
        assert_eq!(total_selection(&l, &coches), 1000);
        assert_eq!(nb_cochees_masquees(&l, &coches), 2);
        assert!(composer_preparation_lot("", &l, &[]).is_err());
        assert!(composer_preparation_lot("", &l, &[identifiant_n(2)]).is_err());
        assert!(composer_preparation_lot("hier", &l, &coches).is_err());
        let b = composer_preparation_lot("2026-12-20", &l, &coches).unwrap();
        assert_eq!(b.facture_ids.unwrap().len(), 1);
    }

    #[test]
    fn emetteur_iban_controle() {
        assert!(composer_emetteur("", "FR7630006000011234567890189", "", "Lycée").is_err());
        assert!(composer_emetteur("Compte principal", "FR00", "", "Lycée").is_err());
        assert!(composer_emetteur(
            "Compte principal",
            "FR76 3000 6000 0112 3456 7890 189",
            "",
            "Lycée"
        )
        .is_ok());
    }

    #[test]
    fn boutons_selon_l_etat() {
        assert!(actions_demande("brouillon").soumettre && !actions_demande("brouillon").decider);
        assert!(actions_demande("soumise").decider && !actions_demande("soumise").soumettre);
        assert_eq!(actions_demande("close"), ActionsDemande::default());
        let f = actions_facture("a_rapprocher");
        assert!(f.rapprocher && f.accepter_ecart && !f.bon_a_payer);
        assert!(actions_facture("rapprochee").bon_a_payer);
        assert!(actions_facture("bloquee").debloquer);
        assert!(actions_facture("litige").clore_litige && !actions_facture("litige").bon_a_payer);
        assert_eq!(actions_facture("payee"), ActionsFacture::default());
        assert_eq!(actions_facture("annulee"), ActionsFacture::default());
        assert!(actions_lot("a_valider").valider && !actions_lot("a_valider").fichier);
        assert!(actions_lot("valide").fichier && !actions_lot("valide").remettre);
        assert!(actions_lot("genere").remettre);
        assert_eq!(actions_lot("remis"), ActionsLot::default());
    }

    #[test]
    fn un_fichier_genere_n_est_jamais_dit_paye() {
        let l = LotPaiementDto {
            id: identifiant_n(1),
            numero: "LOT-1".into(),
            etat: "genere".into(),
            date_execution: NaiveDate::from_ymd_opt(2026, 12, 20).unwrap(),
            total_centimes: 1000,
            nb_paiements: 1,
            double_validation: false,
            emetteur_libelle: "Principal".into(),
            emetteur_iban_masque: "FR•• 0189".into(),
            prepare_par_user_id: identifiant_n(2),
            prepare_le: chrono::DateTime::from_timestamp(0, 0).unwrap(),
            soumis_le: None,
            valide_1_par_user_id: None,
            valide_1_le: None,
            valide_2_par_user_id: None,
            valide_2_le: None,
            genere_le: None,
            fichier_sha256: None,
            message_id: None,
            remis_le: None,
            reference_remise: None,
            annule_motif: None,
        };
        let p = phrase_etape_lot(&l);
        assert!(p.contains("pas remis") && p.contains("aucun paiement"));
        assert!(!phrase_lot(&l).to_lowercase().contains("payé"));
    }

    #[test]
    fn disponible_negatif_se_dit_depassement_sans_interdire() {
        let d = DisponibleCompteDto {
            compte_numero: "606".into(),
            compte_libelle: "Fournitures".into(),
            budgete: true,
            vote_centimes: 100_000,
            realise_centimes: 50_000,
            reserve_centimes: 40_000,
            demande_centimes: 20_000,
            disponible_apres_centimes: -10_000,
        };
        let p = phrase_disponible(&d);
        assert!(p.contains("dépassement") && p.contains("pas interdit"));
        let hors = DisponibleCompteDto {
            budgete: false,
            ..d
        };
        assert!(phrase_disponible(&hors).contains("hors budget"));
    }

    #[test]
    fn nom_de_fichier_reduit_a_des_caracteres_surs() {
        assert_eq!(nom_fichier_sur("virement 2026.xml"), "virement_2026.xml");
        assert_eq!(nom_fichier_sur("../../etc"), "virement.xml");
        assert_eq!(nom_fichier_sur(""), "virement.xml");
        assert_eq!(nom_fichier_sur(".cache"), "virement.xml");
    }

    #[test]
    fn iban_jamais_en_clair() {
        assert_eq!(texte_iban(&None), "aucun IBAN validé");
        assert_eq!(texte_iban(&Some("FR•• •••• 0189".into())), "FR•• •••• 0189");
    }
}
