//! Logique d'écran des achats (socle 48, CG-W1 et CG-W2), sans Leptos ni réseau : libellés, phrases lisibles sans la couleur,
//! contrôle de saisie avant envoi. Aucune règle métier : droits, séparation des tâches, seuils et disponible sont ceux du serveur.

use chrono::NaiveDate;
use ent_types::comptabilite_achats::*;
use ent_web_ui::TonEtat;
use uuid::Uuid;

use crate::modules::finances::modele::{centimes_depuis_saisie, euros};

pub fn libelle_etat_fournisseur(etat: &str) -> &'static str {
    match etat {
        "actif" => "actif",
        "bloque" => "bloqué",
        "archive" => "archivé",
        "fusionne" => "fusionné",
        _ => "état inconnu",
    }
}

pub fn ton_fournisseur(etat: &str) -> TonEtat {
    match etat {
        "actif" => TonEtat::Ok,
        "bloque" => TonEtat::Mal,
        _ => TonEtat::Neutre,
    }
}

pub fn libelle_etat_iban(etat: &str) -> &'static str {
    match etat {
        "en_attente" => "en attente de décision",
        "valide" => "validé",
        "refuse" => "refusé",
        "remplace" => "remplacé",
        _ => "état inconnu",
    }
}

pub fn libelle_type_attestation(t: &str) -> &'static str {
    match t {
        "urssaf" => "attestation de vigilance URSSAF",
        "fiscale" => "attestation fiscale",
        "kbis" => "extrait Kbis",
        "assurance" => "assurance",
        "autre" => "autre attestation",
        _ => "attestation",
    }
}

pub fn libelle_critere_doublon(c: &str) -> &'static str {
    match c {
        "siren" => "même SIREN",
        "nom" => "nom proche",
        "iban" => "même IBAN",
        _ => "ressemblance",
    }
}

/// « F000012 — Papeterie Martin (actif, IBAN FR•• •••• 0189, carence jusqu'au 12/01/2027) ».
/// `jour` : la carence passée n'est plus annoncée.
pub fn phrase_fournisseur(f: &FournisseurDto, jour: chrono::NaiveDate) -> String {
    let mut s = format!(
        "{} — {} ({}",
        f.numero,
        f.raison_sociale,
        libelle_etat_fournisseur(&f.etat)
    );
    match (
        &f.iban_valide_masque,
        f.iban_carence_fin.filter(|fin| *fin > jour),
    ) {
        (Some(m), Some(fin)) => s.push_str(&format!(
            ", IBAN {m}, aucun paiement avant le {}",
            fin.format("%d/%m/%Y")
        )),
        (Some(m), None) => s.push_str(&format!(", IBAN {m}")),
        (None, _) => s.push_str(", aucun IBAN validé"),
    }
    if f.iban_en_attente {
        s.push_str(", un IBAN attend sa décision");
    }
    if let Some(m) = f.bloque_motif.as_deref() {
        s.push_str(&format!(", motif du blocage : {m}"));
    }
    s.push(')');
    s
}

/// Une attestation de vigilance : « attestation fiscale, échue le 01/12/2026 (expirée) ».
pub fn phrase_vigilance(v: &VigilanceDto) -> String {
    format!(
        "{} : {}, échéance le {}{}",
        v.fournisseur_numero,
        libelle_type_attestation(&v.type_attestation),
        v.echeance.format("%d/%m/%Y"),
        if v.expiree { " (expirée)" } else { "" }
    )
}

pub fn phrase_banque(b: &BanqueFournisseurDto) -> String {
    let mut s = format!("{} : {}", b.iban_masque, libelle_etat_iban(&b.etat));
    if b.contre_appel_le.is_some() {
        s.push_str(", contre-appel consigné");
    } else if b.etat == "en_attente" {
        s.push_str(", contre-appel à faire");
    }
    if let Some(fin) = b.carence_fin {
        s.push_str(&format!(", carence jusqu'au {}", fin.format("%d/%m/%Y")));
    }
    if let Some(m) = b.motif_decision.as_deref() {
        s.push_str(&format!(", motif : {m}"));
    }
    s
}

/// Ce que la personne qui confirme doit voir : les deux fiches, leurs deux IBAN et ce qui changera de bénéficiaire.
pub fn phrases_fusion(p: &PropositionFusionDto) -> Vec<String> {
    let iban = |m: &Option<String>| match m {
        Some(m) => format!("IBAN {m}"),
        None => "aucun IBAN validé".to_string(),
    };
    let factures = match p.factures_a_regler {
        0 => "Aucune facture en attente de règlement sur la fiche qui disparaît.".to_string(),
        1 => "1 facture non réglée sera payée sur l'IBAN de la fiche qui reste.".to_string(),
        n => format!("{n} factures non réglées seront payées sur l'IBAN de la fiche qui reste."),
    };
    vec![
        format!(
            "Fiche qui disparaît : {} — {} ({})",
            p.source_numero,
            p.source_raison_sociale,
            iban(&p.source_iban_masque)
        ),
        format!(
            "Fiche qui reste : {} — {} ({})",
            p.cible_numero,
            p.cible_raison_sociale,
            iban(&p.cible_iban_masque)
        ),
        factures,
        format!(
            "Proposée le {} : {}",
            p.propose_le.format("%d/%m/%Y"),
            p.motif
        ),
    ]
}

/// Message après une proposition : faite tout de suite, ou en attente d'une autre personne.
pub fn message_fusion(p: &PropositionFusionDto) -> String {
    if p.etat == "confirmee" {
        "Fiches fusionnées.".to_string()
    } else {
        "Fusion proposée : une autre personne doit la confirmer.".to_string()
    }
}

fn nettoye(s: &str) -> Option<String> {
    let t = s.trim();
    (!t.is_empty()).then(|| t.to_string())
}

/// Saisie d'un fournisseur ; les contrôles de forme (SIREN, TVA) restent au serveur, l'écran ne vérifie que l'évident.
pub fn composer_fournisseur(
    raison: &str,
    siren: &str,
    courriel: &str,
    telephone: &str,
    delai: &str,
    fin_de_mois: bool,
    ignorer_doublon: bool,
) -> Result<CreerFournisseurBody, String> {
    let raison = raison.trim();
    if raison.is_empty() || raison.chars().count() > 120 {
        return Err("Raison sociale : 1 à 120 caractères.".into());
    }
    let siren = siren
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>();
    if !siren.is_empty() && !(siren.len() == 9 && siren.bytes().all(|b| b.is_ascii_digit())) {
        return Err("SIREN : neuf chiffres.".into());
    }
    let c = courriel.trim();
    if !c.is_empty() && !c.contains('@') {
        return Err("Courriel : adresse invalide.".into());
    }
    let delai_reglement_jours = if delai.trim().is_empty() {
        None
    } else {
        let d: i32 = delai
            .trim()
            .parse()
            .map_err(|_| "Délai de règlement : un nombre de jours.".to_string())?;
        if !(0..=365).contains(&d) {
            return Err("Délai de règlement : de 0 à 365 jours.".into());
        }
        Some(d)
    };
    Ok(CreerFournisseurBody {
        raison_sociale: raison.to_string(),
        siren: nettoye(&siren),
        courriel: nettoye(c),
        telephone: nettoye(telephone),
        delai_reglement_jours,
        fin_de_mois,
        ignorer_doublon,
        ..Default::default()
    })
}

pub fn composer_iban(iban: &str, titulaire: &str) -> Result<ProposerIbanBody, String> {
    let i: String = iban.chars().filter(|c| !c.is_whitespace()).collect();
    if i.len() < 14 || i.len() > 34 || !i.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err("IBAN : 14 à 34 caractères, lettres et chiffres.".into());
    }
    let t = titulaire.trim();
    if t.is_empty() || t.chars().count() > 120 {
        return Err("Titulaire du compte : 1 à 120 caractères.".into());
    }
    Ok(ProposerIbanBody {
        iban: i.to_ascii_uppercase(),
        bic: None,
        titulaire: t.to_string(),
        rib_reference: None,
    })
}

pub fn composer_contre_appel(numero: &str, note: &str) -> Result<ContreAppelBody, String> {
    let n = numero.trim();
    if n.len() < 6 {
        return Err("Numéro appelé : celui d'un contact enregistré avant la proposition.".into());
    }
    let note = note.trim();
    if note.is_empty() {
        return Err(
            "Note du contre-appel : dites avec qui vous avez parlé et ce qui a été confirmé."
                .into(),
        );
    }
    Ok(ContreAppelBody {
        numero: n.to_string(),
        note: note.to_string(),
    })
}

pub fn composer_vigilance(
    type_attestation: &str,
    emise: &str,
    echeance: &str,
    reference: &str,
) -> Result<SaisirVigilanceBody, String> {
    let emise_le = NaiveDate::parse_from_str(emise.trim(), "%Y-%m-%d")
        .map_err(|_| "Date d'émission obligatoire.".to_string())?;
    let echeance = NaiveDate::parse_from_str(echeance.trim(), "%Y-%m-%d")
        .map_err(|_| "Date d'échéance obligatoire.".to_string())?;
    if echeance < emise_le {
        return Err("L'échéance ne peut pas précéder l'émission.".into());
    }
    Ok(SaisirVigilanceBody {
        type_attestation: type_attestation.to_string(),
        emise_le,
        echeance,
        reference: nettoye(reference),
    })
}

/// Un motif obligatoire (blocage, refus, renvoi, annulation).
pub fn motif_obligatoire(m: &str) -> Result<String, String> {
    let m = m.trim();
    if m.is_empty() {
        return Err("Le motif est obligatoire.".into());
    }
    if m.chars().count() > 300 {
        return Err("Motif : 300 caractères au plus.".into());
    }
    Ok(m.to_string())
}

// ───────────────────────── Contrats et abonnements ─────────────────────────

pub const PERIODICITES: [(&str, &str); 4] = [
    ("mensuelle", "Mensuelle"),
    ("trimestrielle", "Trimestrielle"),
    ("semestrielle", "Semestrielle"),
    ("annuelle", "Annuelle"),
];

pub fn libelle_periodicite(p: &str) -> &'static str {
    PERIODICITES
        .iter()
        .find(|(c, _)| *c == p)
        .map_or("Périodicité inconnue", |(_, l)| *l)
}

pub fn libelle_etat_contrat(etat: &str) -> &'static str {
    match etat {
        "actif" => "Actif",
        "resilie" => "Résilié",
        _ => "État inconnu",
    }
}

pub fn libelle_etat_echeance(etat: &str) -> &'static str {
    match etat {
        "prevue" => "Prévue",
        "commandee" => "Commandée",
        "annulee" => "Annulée",
        _ => "État inconnu",
    }
}

/// « Maintenance copieurs · F-0007 · Mensuelle · 120,00 € HT · fin le 31/08/2027 ; à résilier avant le 30/06/2027 ».
pub fn phrase_contrat(c: &ContratDto) -> String {
    let mut t = format!(
        "{} · {} · {} · {} HT · du {} au {}",
        c.objet,
        c.fournisseur_numero,
        libelle_periodicite(&c.periodicite),
        euros(c.montant_echeance_ht_centimes),
        c.date_debut.format("%d/%m/%Y"),
        c.date_fin.format("%d/%m/%Y")
    );
    if c.etat == "actif" {
        t.push_str(&format!(
            " · {} ; à résilier avant le {}",
            if c.reconduction_tacite {
                "reconduction tacite"
            } else {
                "sans reconduction"
            },
            c.date_limite_resiliation.format("%d/%m/%Y")
        ));
    }
    t
}

/// Saisie du formulaire de contrat ; les montants sont en euros hors taxe. La TVA est demandée :
/// vide, le serveur retiendrait 20 %, faux pour une assurance.
#[allow(clippy::too_many_arguments)]
pub fn composer_contrat(
    fournisseur: &str,
    objet: &str,
    compte: &str,
    periodicite: &str,
    montant: &str,
    tva: &str,
    debut: &str,
    fin: &str,
    tacite: bool,
    preavis: &str,
) -> Result<CreerContratBody, String> {
    let fournisseur_id = fournisseur
        .parse()
        .map_err(|_| "Choisissez le fournisseur.".to_string())?;
    let objet = objet.trim();
    if objet.is_empty() || objet.chars().count() > 200 {
        return Err("Objet : 1 à 200 caractères.".into());
    }
    let compte = compte.trim();
    if compte.is_empty() || !compte.bytes().all(|b| b.is_ascii_digit()) {
        return Err("Compte de charge : numéro du compte (chiffres).".into());
    }
    if !PERIODICITES.iter().any(|(c, _)| *c == periodicite) {
        return Err("Choisissez la périodicité.".into());
    }
    let montant_echeance_ht_centimes = centimes_depuis_saisie(montant)
        .map_err(|_| "Montant d'une échéance : un montant en euros, hors taxe.".to_string())?;
    if montant_echeance_ht_centimes <= 0 {
        return Err("Montant d'une échéance : supérieur à zéro.".into());
    }
    let tva_bp = tva_bp_depuis_saisie(tva)?
        .filter(|t| *t <= 3000)
        .ok_or_else(|| "TVA : de 0 à 30 %.".to_string())?;
    let date = |s: &str, nom: &str| {
        NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d")
            .map_err(|_| format!("{nom} : au format AAAA-MM-JJ."))
    };
    let date_debut = date(debut, "Début")?;
    let date_fin = date(fin, "Fin")?;
    if date_fin <= date_debut {
        return Err("La fin doit suivre le début.".into());
    }
    let preavis_jours = if preavis.trim().is_empty() {
        None
    } else {
        let p: i32 = preavis
            .trim()
            .parse()
            .map_err(|_| "Préavis : un nombre de jours.".to_string())?;
        if !(0..=730).contains(&p) {
            return Err("Préavis : de 0 à 730 jours.".into());
        }
        Some(p)
    };
    Ok(CreerContratBody {
        fournisseur_id,
        objet: objet.to_string(),
        compte_numero: compte.to_string(),
        tva_bp: Some(tva_bp),
        periodicite: periodicite.to_string(),
        montant_echeance_ht_centimes,
        date_debut,
        date_fin,
        reconduction_tacite: tacite,
        preavis_jours,
    })
}

// ───────────────────────── Catalogue d'achat ─────────────────────────

/// « BOITE-A4 · Ramette A4 500 feuilles · 4,20 € HT l'unité · TVA 20 % ». Un article désactivé le dit.
pub fn phrase_article(a: &ArticleCatalogueDto) -> String {
    let mut t = format!(
        "{} · {} · {} HT / {} · TVA {} %",
        a.code,
        a.designation,
        euros(a.prix_unitaire_ht_centimes),
        a.unite,
        format_tva(a.tva_bp)
    );
    if let Some(f) = &a.fournisseur_numero {
        t.push_str(&format!(" · fournisseur {f}"));
    }
    if !a.actif {
        t.push_str(" · désactivé");
    }
    t
}

/// 2000 points de base → « 20 » ; 550 → « 5,5 ».
pub fn format_tva(bp: i32) -> String {
    if bp % 100 == 0 {
        (bp / 100).to_string()
    } else {
        format!(
            "{},{}",
            bp / 100,
            format!("{:02}", bp % 100).trim_end_matches('0')
        )
    }
}

/// Taux de TVA saisi en pourcentage (« 20 », « 5,5 »), vide : le taux par défaut du serveur.
pub fn tva_bp_depuis_saisie(s: &str) -> Result<Option<i32>, String> {
    let s = s.trim().replace(',', ".").replace('%', "");
    let s = s.trim();
    if s.is_empty() {
        return Ok(None);
    }
    let v: f64 = s
        .parse()
        .map_err(|_| "TVA : un pourcentage (ex. 20 ou 5,5).".to_string())?;
    if !(0.0..=100.0).contains(&v) {
        return Err("TVA : de 0 à 100 %.".into());
    }
    Ok(Some((v * 100.0).round() as i32))
}

/// Prix hors taxe saisi en euros, strictement positif.
pub fn prix_ht_depuis_saisie(s: &str) -> Result<i64, String> {
    let c = centimes_depuis_saisie(s)
        .map_err(|_| "Prix unitaire : un montant en euros, hors taxe.".to_string())?;
    if c <= 0 {
        return Err("Prix unitaire : supérieur à zéro.".into());
    }
    Ok(c)
}

pub fn composer_article(
    code: &str,
    designation: &str,
    unite: &str,
    prix: &str,
    tva: &str,
    categorie: &str,
    fournisseur: &str,
) -> Result<CreerArticleBody, String> {
    let code = code.trim().to_uppercase();
    if code.len() < 2
        || code.len() > 30
        || !code
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_' || c == '-')
    {
        return Err("Code : 2 à 30 majuscules, chiffres, _ ou -.".into());
    }
    let designation = designation.trim();
    if designation.is_empty() || designation.chars().count() > 200 {
        return Err("Désignation : 1 à 200 caractères.".into());
    }
    let prix_unitaire_ht_centimes = centimes_depuis_saisie(prix)
        .map_err(|_| "Prix unitaire : un montant en euros, hors taxe.".to_string())?;
    if prix_unitaire_ht_centimes <= 0 {
        return Err("Prix unitaire : supérieur à zéro.".into());
    }
    let nettoye = |s: &str| (!s.trim().is_empty()).then(|| s.trim().to_string());
    Ok(CreerArticleBody {
        code,
        designation: designation.to_string(),
        unite: nettoye(unite),
        prix_unitaire_ht_centimes,
        tva_bp: tva_bp_depuis_saisie(tva)?,
        categorie_code: nettoye(categorie),
        fournisseur_id: nettoye(fournisseur).and_then(|f| f.parse().ok()),
    })
}

// ───────────────────────── Demandes ─────────────────────────

pub fn libelle_etat_demande(etat: &str) -> &'static str {
    match etat {
        "brouillon" => "brouillon",
        "soumise" => "soumise, à valider",
        "a_completer" => "à compléter",
        "validee" => "validée",
        "refusee" => "refusée",
        "commandee" => "commandée",
        "close" => "close",
        "annulee" => "annulée",
        _ => "état inconnu",
    }
}

pub fn ton_demande(etat: &str) -> TonEtat {
    match etat {
        "validee" | "commandee" | "close" => TonEtat::Ok,
        "soumise" | "a_completer" => TonEtat::Avertissement,
        "refusee" => TonEtat::Mal,
        _ => TonEtat::Neutre,
    }
}

fn libelle_niveau(n: &str) -> &'static str {
    match n {
        "direction" => "la direction",
        _ => "le responsable d'enveloppe",
    }
}

/// « A-2026-014 — Rames de papier : 120,00 € TTC, soumise, à valider (attendue : le responsable d'enveloppe) ».
pub fn phrase_demande(d: &DemandeDto) -> String {
    let mut s = format!(
        "{} — {} : {} TTC, {}",
        d.numero,
        d.objet,
        euros(d.total_ttc_centimes),
        libelle_etat_demande(&d.etat)
    );
    if d.etat == "soumise" {
        if let Some(e) = d.etape_attendue.as_deref() {
            s.push_str(&format!(" (attendue : {})", libelle_niveau(e)));
        }
    }
    if d.depassement {
        s.push_str(", dépasse le disponible");
    }
    if let Some(m) = d
        .motif_decision
        .as_deref()
        .filter(|_| matches!(d.etat.as_str(), "refusee" | "a_completer"))
    {
        s.push_str(&format!(", motif : {m}"));
    }
    s
}

/// Une ligne de disponible : « 606300 Fournitures : voté 1 000,00 €, réalisé 400,00 €, réservé 100,00 €, disponible après 380,00 € ».
pub fn phrase_disponible(d: &DisponibleCompteDto) -> String {
    if !d.budgete {
        return format!(
            "{} {} : hors budget, aucun contrôle de disponible.",
            d.compte_numero, d.compte_libelle
        );
    }
    format!(
        "{} {} : voté {}, réalisé {}, réservé {}, disponible après cette demande {}{}",
        d.compte_numero,
        d.compte_libelle,
        euros(d.vote_centimes),
        euros(d.realise_centimes),
        euros(d.reserve_centimes),
        euros(d.disponible_apres_centimes),
        if d.disponible_apres_centimes < 0 {
            " (dépassement)"
        } else {
            ""
        }
    )
}

/// Les alertes du contrôle d'une demande, en phrases (jamais seulement une couleur).
pub fn alertes_controle(c: &ControleDemandeDto) -> Vec<String> {
    let mut v = Vec::new();
    if c.depassement {
        v.push(
            "Le disponible de l'enveloppe est dépassé : la validation doit être motivée."
                .to_string(),
        );
    }
    if let Some(n) = c.doublon_probable.as_deref() {
        v.push(format!(
            "Doublon probable : la demande {n} lui ressemble (même objet, même montant, 30 jours)."
        ));
    }
    if c.devis_requis && c.devis_fournis < 2 {
        v.push(format!(
            "Au-delà de {}, deux devis sont attendus ({} fourni{}). Sans eux, la soumission demande une dérogation motivée.",
            euros(c.seuil_devis_centimes),
            c.devis_fournis,
            if c.devis_fournis > 1 { "s" } else { "" }
        ));
    }
    if c.niveau_requis == "direction" {
        v.push(format!(
            "Au-delà de {}, la direction doit aussi valider.",
            euros(c.seuil_direction_centimes)
        ));
    }
    v
}

/// Ligne de demande saisie : désignation, quantité, prix unitaire HT en euros, taux de TVA en %, compte facultatif.
pub fn composer_ligne_demande(
    designation: &str,
    quantite: &str,
    pu_ht: &str,
    tva_pct: &str,
    compte: &str,
) -> Result<LigneDemandeBody, String> {
    let d = designation.trim();
    if d.is_empty() || d.chars().count() > 200 {
        return Err("Désignation : 1 à 200 caractères.".into());
    }
    let q: i32 = quantite
        .trim()
        .parse()
        .map_err(|_| "Quantité : un nombre entier.".to_string())?;
    if !(1..=100_000).contains(&q) {
        return Err("Quantité : de 1 à 100 000.".into());
    }
    let pu = centimes_depuis_saisie(pu_ht).map_err(|e| format!("Prix unitaire HT : {e}"))?;
    let tva_bp = if tva_pct.trim().is_empty() {
        None
    } else {
        let t = tva_pct.trim().replace(',', ".");
        let pct: f64 = t
            .parse()
            .map_err(|_| "TVA : un taux en pourcentage.".to_string())?;
        if !(0.0..=30.0).contains(&pct) {
            return Err("TVA : entre 0 et 30 %.".into());
        }
        Some((pct * 100.0).round() as i32)
    };
    let c = compte.trim();
    if !c.is_empty() && !(c.starts_with('6') || c.starts_with('2')) {
        return Err("Compte d'imputation : une charge (6…) ou une immobilisation (2…).".into());
    }
    Ok(LigneDemandeBody {
        designation: Some(d.to_string()),
        quantite: q,
        pu_ht_centimes: Some(pu),
        tva_bp,
        compte_numero: nettoye(c),
        ..Default::default()
    })
}

pub fn composer_demande(
    objet: &str,
    fournisseur: Option<Uuid>,
    suggere: &str,
    date_souhaitee: &str,
    lieu: &str,
    justification: &str,
    lignes: Vec<LigneDemandeBody>,
) -> Result<CreerDemandeBody, String> {
    let o = objet.trim();
    if o.is_empty() || o.chars().count() > 200 {
        return Err("Objet : 1 à 200 caractères.".into());
    }
    if lignes.is_empty() {
        return Err("Ajoutez au moins une ligne à la demande.".into());
    }
    let date = if date_souhaitee.trim().is_empty() {
        None
    } else {
        Some(
            NaiveDate::parse_from_str(date_souhaitee.trim(), "%Y-%m-%d")
                .map_err(|_| "Date souhaitée invalide.".to_string())?,
        )
    };
    Ok(CreerDemandeBody {
        objet: o.to_string(),
        fournisseur_id: fournisseur,
        fournisseur_suggere: nettoye(suggere),
        date_souhaitee: date,
        lieu_livraison: nettoye(lieu),
        justification: nettoye(justification),
        lignes,
    })
}

pub fn composer_devis(
    libelle: &str,
    montant: &str,
    retenu: bool,
) -> Result<AjouterDevisBody, String> {
    let l = libelle.trim();
    if l.is_empty() || l.chars().count() > 120 {
        return Err(
            "Devis : un libellé de 1 à 120 caractères (par exemple le nom du fournisseur).".into(),
        );
    }
    Ok(AjouterDevisBody {
        libelle: l.to_string(),
        montant_ttc_centimes: centimes_depuis_saisie(montant)
            .map_err(|e| format!("Montant TTC : {e}"))?,
        piece_reference: None,
        retenu,
    })
}

/// Qui peut encore agir sur la demande, d'après son seul état (le serveur reste juge).
pub fn actions_demande(d: &DemandeDto) -> &'static [&'static str] {
    match d.etat.as_str() {
        "brouillon" | "a_completer" => &["soumettre", "annuler"],
        "soumise" => &["valider", "refuser", "renvoyer", "annuler"],
        "validee" => &["annuler"],
        _ => &[],
    }
}

pub fn libelle_action_demande(a: &str) -> &'static str {
    match a {
        "soumettre" => "Soumettre",
        "valider" => "Valider",
        "refuser" => "Refuser",
        "renvoyer" => "Renvoyer au demandeur",
        "annuler" => "Annuler",
        _ => "Action",
    }
}

/// Phrase de confirmation après la décision (« Demande validée. »).
pub fn confirmation_action_demande(a: &str) -> &'static str {
    match a {
        "soumettre" => "Demande soumise à validation.",
        "valider" => "Demande validée.",
        "refuser" => "Demande refusée.",
        "renvoyer" => "Demande renvoyée au demandeur.",
        "annuler" => "Demande annulée.",
        _ => "Action enregistrée.",
    }
}

/// Une décision autre que « valider » (et « soumettre ») exige un motif.
pub fn motif_requis(action: &str, depassement: bool) -> bool {
    matches!(action, "refuser" | "renvoyer" | "annuler") || (action == "valider" && depassement)
}

// ───────────────────────── Commandes et réceptions ─────────────────────────

pub fn libelle_etat_commande(etat: &str) -> &'static str {
    match etat {
        "emise" => "émise",
        "partielle" => "reçue en partie",
        "recue" => "reçue",
        "close" => "close",
        "annulee" => "annulée",
        _ => "état inconnu",
    }
}

pub fn ton_commande(etat: &str) -> TonEtat {
    match etat {
        "recue" | "close" => TonEtat::Ok,
        "partielle" => TonEtat::Avertissement,
        "annulee" => TonEtat::Mal,
        _ => TonEtat::Neutre,
    }
}

/// « CMD-2026-00012 — Papeterie Martin, rames de papier : 120,00 € TTC, reçue en partie (livraison prévue le 05/01/2027) ».
pub fn phrase_commande(c: &CommandeDto) -> String {
    let mut s = format!(
        "{} — {}, {} : {} TTC, {}",
        c.numero,
        c.fournisseur_nom,
        c.objet,
        euros(c.total_ttc_centimes),
        libelle_etat_commande(&c.etat)
    );
    if let Some(d) = c.date_livraison_prevue {
        s.push_str(&format!(" (livraison prévue le {})", d.format("%d/%m/%Y")));
    }
    if c.depassement {
        s.push_str(", a dépassé le disponible");
    }
    if let Some(m) = c.motif_sans_demande.as_deref() {
        s.push_str(&format!(", commande sans demande : {m}"));
    }
    s
}

pub fn phrase_reliquat(r: &ReliquatDto) -> String {
    let mut s = format!(
        "{} ({}) : {} × {} à recevoir",
        r.commande_numero, r.fournisseur_numero, r.reste_a_recevoir, r.designation
    );
    if let Some(d) = r.date_livraison_prevue {
        s.push_str(&format!(", prévu le {}", d.format("%d/%m/%Y")));
    }
    if r.en_retard {
        s.push_str(", en retard");
    }
    if r.relance_proposee {
        s.push_str(" — une relance au fournisseur est proposée");
    }
    s
}

pub fn libelle_ecart(n: &str) -> &'static str {
    match n {
        "manquant" => "manquant",
        "abime" => "abîmé",
        "non_conforme" => "non conforme",
        _ => "écart",
    }
}

pub fn phrase_ligne_commande(l: &LigneCommandeDto) -> String {
    let mut s = format!(
        "{} : {} commandé{}, {} conforme{}",
        l.designation,
        l.quantite,
        if l.quantite > 1 { "s" } else { "" },
        l.quantite_conforme,
        if l.quantite_conforme > 1 { "s" } else { "" }
    );
    if l.quantite_ecart > 0 {
        s.push_str(&format!(", {} en écart", l.quantite_ecart));
    }
    if l.reste_a_recevoir > 0 {
        s.push_str(&format!(", reste {} à recevoir", l.reste_a_recevoir));
    }
    s
}

/// Saisie d'une réception : une ligne par ligne de commande, avec la quantité conforme et l'écart éventuel.
#[derive(Clone, Debug)]
pub struct SaisieReception {
    pub ligne: Uuid,
    pub conforme: String,
    pub ecart: String,
    pub nature: String,
}

pub fn composer_reception(
    date: &str,
    bon_livraison: &str,
    commentaire: &str,
    saisies: &[SaisieReception],
) -> Result<EnregistrerReceptionBody, String> {
    let date_reception = NaiveDate::parse_from_str(date.trim(), "%Y-%m-%d")
        .map_err(|_| "Date de réception obligatoire.".to_string())?;
    let mut lignes = Vec::new();
    for s in saisies {
        let conforme: i32 = if s.conforme.trim().is_empty() {
            0
        } else {
            s.conforme
                .trim()
                .parse()
                .map_err(|_| "Quantités : des nombres entiers.".to_string())?
        };
        let ecart: i32 = if s.ecart.trim().is_empty() {
            0
        } else {
            s.ecart
                .trim()
                .parse()
                .map_err(|_| "Quantités : des nombres entiers.".to_string())?
        };
        if conforme < 0 || ecart < 0 {
            return Err("Les quantités ne peuvent pas être négatives.".into());
        }
        if conforme == 0 && ecart == 0 {
            continue;
        }
        if ecart > 0 && s.nature.is_empty() {
            return Err("Un écart demande sa nature : manquant, abîmé ou non conforme.".into());
        }
        lignes.push(ReceptionLigneBody {
            commande_ligne_id: s.ligne,
            quantite_conforme: conforme,
            quantite_ecart: ecart,
            ecart_nature: (ecart > 0).then(|| s.nature.clone()),
            commentaire: None,
        });
    }
    if lignes.is_empty() {
        return Err("Saisissez au moins une quantité reçue.".into());
    }
    Ok(EnregistrerReceptionBody {
        nature: None,
        date_reception,
        bon_livraison_reference: nettoye(bon_livraison),
        commentaire: nettoye(commentaire),
        lignes,
    })
}

pub fn phrase_resultat_reception(r: &ReceptionResultatDto) -> String {
    let mut s = format!(
        "Réception {} enregistrée : commande {}.",
        r.reception.numero,
        libelle_etat_commande(&r.commande_etat)
    );
    for a in &r.alertes {
        s.push(' ');
        s.push_str(match a.as_str() {
            "surlivraison" => "Alerte : plus que commandé.",
            _ => "Alerte levée.",
        });
    }
    s
}

/// La fiche telle qu'elle est à l'écran pendant sa correction (texte, même pour le délai).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SaisieFiche {
    pub raison_sociale: String,
    pub siren: String,
    pub siret: String,
    pub tva_intracom: String,
    pub adresse: String,
    pub code_postal: String,
    pub ville: String,
    pub courriel: String,
    pub telephone: String,
    pub delai: String,
    pub fin_de_mois: bool,
    pub categorie_code: String,
}

impl SaisieFiche {
    pub fn depuis(f: &FournisseurDto) -> Self {
        let t = |v: &Option<String>| v.clone().unwrap_or_default();
        Self {
            raison_sociale: f.raison_sociale.clone(),
            siren: t(&f.siren),
            siret: t(&f.siret),
            tva_intracom: t(&f.tva_intracom),
            adresse: t(&f.adresse),
            code_postal: t(&f.code_postal),
            ville: t(&f.ville),
            courriel: t(&f.courriel),
            telephone: t(&f.telephone),
            delai: f.delai_reglement_jours.to_string(),
            fin_de_mois: f.fin_de_mois,
            categorie_code: t(&f.categorie_code),
        }
    }
}

/// Seuls les champs changés partent ; un champ vidé part vide, ce qui l'efface. L'IBAN ne se change pas ici.
pub fn composer_modification_fournisseur(
    avant: &SaisieFiche,
    apres: &SaisieFiche,
) -> Result<ModifierFournisseurBody, String> {
    let change = |a: &str, b: &str| (a.trim() != b.trim()).then(|| b.trim().to_string());
    let raison_sociale = change(&avant.raison_sociale, &apres.raison_sociale);
    if raison_sociale
        .as_deref()
        .is_some_and(|r| r.is_empty() || r.chars().count() > 120)
    {
        return Err("Raison sociale : 1 à 120 caractères.".into());
    }
    let courriel = change(&avant.courriel, &apres.courriel);
    if courriel
        .as_deref()
        .is_some_and(|c| !c.is_empty() && !c.contains('@'))
    {
        return Err("Courriel : adresse invalide.".into());
    }
    let delai_reglement_jours = match change(&avant.delai, &apres.delai) {
        None => None,
        Some(d) => Some(
            d.parse::<i32>()
                .ok()
                .filter(|d| (0..=365).contains(d))
                .ok_or_else(|| "Délai de règlement : de 0 à 365 jours.".to_string())?,
        ),
    };
    let b = ModifierFournisseurBody {
        raison_sociale,
        siren: change(&avant.siren, &apres.siren),
        siret: change(&avant.siret, &apres.siret),
        tva_intracom: change(&avant.tva_intracom, &apres.tva_intracom),
        adresse: change(&avant.adresse, &apres.adresse),
        code_postal: change(&avant.code_postal, &apres.code_postal),
        ville: change(&avant.ville, &apres.ville),
        courriel,
        telephone: change(&avant.telephone, &apres.telephone),
        delai_reglement_jours,
        fin_de_mois: (avant.fin_de_mois != apres.fin_de_mois).then_some(apres.fin_de_mois),
        categorie_code: change(&avant.categorie_code, &apres.categorie_code)
            .filter(|c| !c.is_empty()),
    };
    let rien = b.raison_sociale.is_none()
        && b.siren.is_none()
        && b.siret.is_none()
        && b.tva_intracom.is_none()
        && b.adresse.is_none()
        && b.code_postal.is_none()
        && b.ville.is_none()
        && b.courriel.is_none()
        && b.telephone.is_none()
        && b.delai_reglement_jours.is_none()
        && b.fin_de_mois.is_none()
        && b.categorie_code.is_none();
    if rien {
        return Err("Rien n'a changé.".into());
    }
    Ok(b)
}

/// Correction d'une demande : les lignes ne partent que si on les remplace.
pub fn composer_modification_demande(
    objet: &str,
    fournisseur: Option<Uuid>,
    suggere: &str,
    date_souhaitee: &str,
    lieu: &str,
    justification: &str,
    lignes: Option<Vec<LigneDemandeBody>>,
) -> Result<ModifierDemandeBody, String> {
    // Mêmes contrôles de forme qu'à la création.
    let controle = lignes.clone().unwrap_or_else(|| vec![Default::default()]);
    let c = composer_demande(
        objet,
        fournisseur,
        suggere,
        date_souhaitee,
        lieu,
        justification,
        controle,
    )?;
    Ok(ModifierDemandeBody {
        objet: Some(c.objet),
        fournisseur_id: c.fournisseur_id,
        fournisseur_suggere: c.fournisseur_suggere,
        date_souhaitee: c.date_souhaitee,
        lieu_livraison: c.lieu_livraison,
        justification: c.justification,
        lignes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seuls_les_champs_changes_de_la_fiche_partent() {
        let avant = SaisieFiche {
            raison_sociale: "Papeterie".into(),
            telephone: "0102030405".into(),
            delai: "30".into(),
            ..Default::default()
        };
        assert!(composer_modification_fournisseur(&avant, &avant).is_err());
        let apres = SaisieFiche {
            telephone: String::new(),
            delai: "45".into(),
            ..avant.clone()
        };
        let b = composer_modification_fournisseur(&avant, &apres).unwrap();
        assert_eq!(b.telephone.as_deref(), Some(""));
        assert_eq!(b.delai_reglement_jours, Some(45));
        assert!(b.raison_sociale.is_none() && b.siren.is_none() && b.fin_de_mois.is_none());
        let vide = SaisieFiche {
            raison_sociale: " ".into(),
            ..avant.clone()
        };
        assert!(composer_modification_fournisseur(&avant, &vide).is_err());
        let courriel = SaisieFiche {
            courriel: "x".into(),
            ..avant.clone()
        };
        assert!(composer_modification_fournisseur(&avant, &courriel).is_err());
    }

    #[test]
    fn corriger_une_demande_sans_toucher_aux_lignes() {
        let b = composer_modification_demande("Ramettes", None, "", "", "CDI", "", None).unwrap();
        assert_eq!(b.objet.as_deref(), Some("Ramettes"));
        assert!(b.lignes.is_none());
        assert!(composer_modification_demande(" ", None, "", "", "", "", None).is_err());
    }

    #[test]
    fn prix_modifie() {
        assert_eq!(prix_ht_depuis_saisie("12,5"), Ok(1250));
        for mauvais in ["", "0", "-3", "abc"] {
            assert!(prix_ht_depuis_saisie(mauvais).is_err(), "{mauvais}");
        }
    }

    #[test]
    fn catalogue_saisie_et_phrase() {
        let b = composer_article(" boite-a4 ", "Ramette A4", "", "4,20", "5,5", "", "").unwrap();
        assert_eq!(
            (
                b.code.as_str(),
                b.prix_unitaire_ht_centimes,
                b.tva_bp,
                b.unite
            ),
            ("BOITE-A4", 420, Some(550), None)
        );
        assert_eq!(
            composer_article("AB", "x", "boîte", "1", "", "", "")
                .unwrap()
                .tva_bp,
            None
        );
        for mauvais in [
            composer_article("a", "x", "", "1", "", "", ""),
            composer_article("AB", " ", "", "1", "", "", ""),
            composer_article("AB", "x", "", "0", "", "", ""),
            composer_article("AB", "x", "", "1", "150", "", ""),
            composer_article("A B", "x", "", "1", "", "", ""),
        ] {
            assert!(mauvais.is_err());
        }
        assert_eq!(
            (
                format_tva(2000).as_str(),
                format_tva(550).as_str(),
                format_tva(210).as_str()
            ),
            ("20", "5,5", "2,1")
        );
    }

    #[test]
    fn contrat_saisie_et_phrase() {
        let f = "6f1c1f0e-0000-4000-8000-000000000001";
        let b = composer_contrat(
            f,
            " Maintenance copieurs ",
            "6135",
            "mensuelle",
            "120,50",
            "20",
            "2027-01-01",
            "2027-12-31",
            true,
            "60",
        )
        .unwrap();
        assert_eq!(
            (
                b.montant_echeance_ht_centimes,
                b.preavis_jours,
                b.objet.as_str()
            ),
            (12_050, Some(60), "Maintenance copieurs")
        );
        assert_eq!(b.tva_bp, Some(2000));
        for tva in ["", "31"] {
            let r = composer_contrat(
                f,
                "x",
                "616",
                "annuelle",
                "1",
                tva,
                "2027-01-01",
                "2027-02-01",
                false,
                "",
            );
            assert!(r.is_err(), "TVA {tva:?}");
        }
        for (champ, mauvais) in [
            (
                "fournisseur",
                composer_contrat(
                    "",
                    "x",
                    "6135",
                    "mensuelle",
                    "1",
                    "20",
                    "2027-01-01",
                    "2027-02-01",
                    false,
                    "",
                ),
            ),
            (
                "objet",
                composer_contrat(
                    f,
                    " ",
                    "6135",
                    "mensuelle",
                    "1",
                    "20",
                    "2027-01-01",
                    "2027-02-01",
                    false,
                    "",
                ),
            ),
            (
                "compte",
                composer_contrat(
                    f,
                    "x",
                    "61a",
                    "mensuelle",
                    "1",
                    "20",
                    "2027-01-01",
                    "2027-02-01",
                    false,
                    "",
                ),
            ),
            (
                "périodicité",
                composer_contrat(
                    f,
                    "x",
                    "6135",
                    "hebdo",
                    "1",
                    "20",
                    "2027-01-01",
                    "2027-02-01",
                    false,
                    "",
                ),
            ),
            (
                "montant",
                composer_contrat(
                    f,
                    "x",
                    "6135",
                    "annuelle",
                    "0",
                    "20",
                    "2027-01-01",
                    "2027-02-01",
                    false,
                    "",
                ),
            ),
            (
                "dates",
                composer_contrat(
                    f,
                    "x",
                    "6135",
                    "annuelle",
                    "1",
                    "20",
                    "2027-02-01",
                    "2027-01-01",
                    false,
                    "",
                ),
            ),
            (
                "préavis",
                composer_contrat(
                    f,
                    "x",
                    "6135",
                    "annuelle",
                    "1",
                    "20",
                    "2027-01-01",
                    "2027-02-01",
                    false,
                    "9999",
                ),
            ),
        ] {
            assert!(mauvais.is_err(), "{champ}");
        }
        assert_eq!(libelle_periodicite("trimestrielle"), "Trimestrielle");
        assert_eq!(libelle_etat_echeance("commandee"), "Commandée");
    }

    fn fournisseur(etat: &str) -> FournisseurDto {
        FournisseurDto {
            id: Uuid::nil(),
            numero: "F000012".into(),
            raison_sociale: "Papeterie Martin".into(),
            siren: None,
            siret: None,
            tva_intracom: None,
            adresse: None,
            code_postal: None,
            ville: None,
            pays: "FR".into(),
            courriel: None,
            telephone: None,
            delai_reglement_jours: 30,
            fin_de_mois: false,
            categorie_id: None,
            categorie_code: None,
            etat: etat.into(),
            bloque_motif: None,
            fusionne_dans_id: None,
            iban_valide_masque: Some("FR•• •••• 0189".into()),
            iban_carence_fin: NaiveDate::from_ymd_opt(2027, 1, 12),
            iban_en_attente: true,
        }
    }

    #[test]
    fn la_fiche_dit_la_carence_et_l_iban_en_attente_en_mots() {
        let jour = chrono::NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
        let p = phrase_fournisseur(&fournisseur("actif"), jour);
        let apres = chrono::NaiveDate::from_ymd_opt(2027, 2, 1).unwrap();
        assert!(!phrase_fournisseur(&fournisseur("actif"), apres).contains("aucun paiement avant"));
        assert!(p.contains("F000012"));
        assert!(p.contains("aucun paiement avant le 12/01/2027"));
        assert!(p.contains("attend sa décision"));
        assert!(!p.contains("FR76"));
    }

    #[test]
    fn la_fusion_montre_les_deux_iban_et_les_factures_qui_changent_de_beneficiaire() {
        let mut p = PropositionFusionDto {
            id: Uuid::nil(),
            source_id: Uuid::nil(),
            source_numero: "F000013".into(),
            source_raison_sociale: "Papeterie Martin SARL".into(),
            source_iban_masque: None,
            cible_id: Uuid::nil(),
            cible_numero: "F000012".into(),
            cible_raison_sociale: "Papeterie Martin".into(),
            cible_iban_masque: Some("FR•• •••• 0189".into()),
            factures_a_regler: 2,
            motif: "Même société".into(),
            etat: "proposee".into(),
            propose_par_user_id: Uuid::nil(),
            propose_le: Default::default(),
            proposee_par_moi: false,
            decide_par_user_id: None,
            decide_le: None,
            motif_decision: None,
            bilan: None,
        };
        let l = phrases_fusion(&p);
        assert!(l[0].contains("F000013") && l[0].contains("aucun IBAN validé"));
        assert!(l[1].contains("F000012") && l[1].contains("FR•• •••• 0189"));
        assert!(l[2].starts_with("2 factures"));
        assert!(message_fusion(&p).contains("une autre personne"));
        p.etat = "confirmee".into();
        assert_eq!(message_fusion(&p), "Fiches fusionnées.");
    }

    #[test]
    fn un_fournisseur_bloque_est_en_danger() {
        assert_eq!(ton_fournisseur("bloque"), TonEtat::Mal);
        assert_eq!(libelle_etat_fournisseur("fusionne"), "fusionné");
    }

    #[test]
    fn la_saisie_fournisseur_refuse_siren_et_courriel_evidents() {
        assert!(composer_fournisseur("", "", "", "", "", false, false).is_err());
        assert!(composer_fournisseur("A", "12345", "", "", "", false, false).is_err());
        assert!(composer_fournisseur("A", "", "sans-arobase", "", "", false, false).is_err());
        assert!(composer_fournisseur("A", "", "", "", "400", false, false).is_err());
        let ok = composer_fournisseur(" A ", "123 456 789", "", "", "45", true, false).unwrap();
        assert_eq!(ok.raison_sociale, "A");
        assert_eq!(ok.siren.as_deref(), Some("123456789"));
        assert_eq!(ok.delai_reglement_jours, Some(45));
        assert!(ok.fin_de_mois);
    }

    #[test]
    fn l_iban_est_normalise_avant_envoi() {
        let b = composer_iban("fr76 3000 6000 0112 3456 7890 189", "OGEC").unwrap();
        assert_eq!(b.iban, "FR7630006000011234567890189");
        assert!(composer_iban("FR76", "OGEC").is_err());
        assert!(composer_iban("FR7630006000011234567890189", " ").is_err());
    }

    #[test]
    fn le_contre_appel_demande_un_numero_et_une_note() {
        assert!(composer_contre_appel("01", "ok").is_err());
        assert!(composer_contre_appel("0102030405", "").is_err());
        assert!(composer_contre_appel(
            "0102030405",
            "IBAN confirmé par la comptable du fournisseur"
        )
        .is_ok());
    }

    #[test]
    fn la_vigilance_refuse_une_echeance_avant_l_emission() {
        assert!(composer_vigilance("urssaf", "2026-12-01", "2026-06-01", "").is_err());
        assert!(composer_vigilance("urssaf", "2026-06-01", "2026-12-01", "").is_ok());
    }

    #[test]
    fn la_ligne_de_demande_convertit_euros_et_tva() {
        let l = composer_ligne_demande("Rames A4", "10", "4,50", "20", "").unwrap();
        assert_eq!(l.pu_ht_centimes, Some(450));
        assert_eq!(l.tva_bp, Some(2000));
        assert_eq!(l.quantite, 10);
        assert!(composer_ligne_demande("Rames", "0", "1", "", "").is_err());
        assert!(composer_ligne_demande("Rames", "1", "x", "", "").is_err());
        assert!(composer_ligne_demande("Rames", "1", "1", "55", "").is_err());
        assert!(composer_ligne_demande("Rames", "1", "1", "", "512000").is_err());
    }

    #[test]
    fn une_demande_sans_ligne_est_refusee() {
        assert!(composer_demande("Papier", None, "", "", "", "", vec![]).is_err());
        let l = composer_ligne_demande("Rames", "1", "1", "", "").unwrap();
        assert!(
            composer_demande("Papier", None, "", "2026-13-40", "", "", vec![l.clone()]).is_err()
        );
        assert!(composer_demande("Papier", None, "", "2027-01-05", "", "", vec![l]).is_ok());
    }

    #[test]
    fn les_motifs_sont_exiges_comme_au_serveur() {
        assert!(motif_requis("refuser", false));
        assert!(motif_requis("renvoyer", false));
        assert!(motif_requis("annuler", false));
        assert!(!motif_requis("valider", false));
        assert!(motif_requis("valider", true));
        assert!(!motif_requis("soumettre", false));
        assert!(motif_obligatoire("  ").is_err());
    }

    #[test]
    fn les_alertes_de_controle_sont_des_phrases() {
        let c = ControleDemandeDto {
            disponibles: vec![],
            depassement: true,
            doublon_probable: Some("A-2026-003".into()),
            devis_requis: true,
            devis_fournis: 1,
            seuil_devis_centimes: 150_000,
            seuil_direction_centimes: 500_000,
            niveau_requis: "direction".into(),
        };
        let a = alertes_controle(&c);
        assert_eq!(a.len(), 4);
        assert!(a[1].contains("A-2026-003"));
        assert!(a[2].contains("deux devis"));
        assert!(a[3].contains("direction"));
    }

    #[test]
    fn le_disponible_negatif_se_dit_dans_la_phrase() {
        let d = DisponibleCompteDto {
            compte_numero: "606300".into(),
            compte_libelle: "Fournitures".into(),
            budgete: true,
            vote_centimes: 100_000,
            realise_centimes: 90_000,
            reserve_centimes: 5_000,
            demande_centimes: 10_000,
            disponible_apres_centimes: -5_000,
        };
        assert!(phrase_disponible(&d).contains("(dépassement)"));
        let hors = DisponibleCompteDto {
            budgete: false,
            ..d
        };
        assert!(phrase_disponible(&hors).contains("hors budget"));
    }

    #[test]
    fn la_reception_ignore_les_lignes_vides_et_exige_la_nature_d_un_ecart() {
        let l = Uuid::nil();
        let vide = SaisieReception {
            ligne: l,
            conforme: "".into(),
            ecart: "".into(),
            nature: "".into(),
        };
        assert!(composer_reception("2027-01-05", "", "", std::slice::from_ref(&vide)).is_err());
        let sans_nature = SaisieReception {
            ligne: l,
            conforme: "3".into(),
            ecart: "1".into(),
            nature: "".into(),
        };
        assert!(composer_reception("2027-01-05", "", "", &[sans_nature]).is_err());
        let bon = SaisieReception {
            ligne: l,
            conforme: "3".into(),
            ecart: "1".into(),
            nature: "abime".into(),
        };
        let b = composer_reception("2027-01-05", " BL-1 ", "", &[vide, bon]).unwrap();
        assert_eq!(b.lignes.len(), 1);
        assert_eq!(b.lignes[0].ecart_nature.as_deref(), Some("abime"));
        assert_eq!(b.bon_livraison_reference.as_deref(), Some("BL-1"));
        assert!(composer_reception("pas une date", "", "", &[]).is_err());
    }
}
