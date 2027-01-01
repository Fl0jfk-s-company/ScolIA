//! Logique d'écran des factures fournisseurs et des lots de paiement (socle 48, CG-W3 et CG-W4), sans Leptos ni réseau.
//! Aucune règle métier : rapprochement, tolérances, doublons, IBAN imprimé, séparation des tâches, seuils de double validation et
//! état « payé » sont décidés par le serveur. Les actions proposées suivent seulement l'état affiché (le serveur reste juge).

use chrono::NaiveDate;
use ent_types::comptabilite_achats::*;
use ent_web_ui::TonEtat;
use uuid::Uuid;

use crate::modules::finances::modele::{centimes_depuis_saisie, euros};

fn nettoye(s: &str) -> Option<String> {
    let t = s.trim();
    (!t.is_empty()).then(|| t.to_string())
}

// ───────────────────────── Factures ─────────────────────────

pub fn libelle_etat_facture(etat: &str) -> &'static str {
    match etat {
        "a_rapprocher" => "à rapprocher",
        "rapprochee" => "rapprochée",
        "bloquee" => "bloquée",
        "litige" => "en litige",
        "bon_a_payer_1" => "bon à payer, en attente de la direction",
        "bon_a_payer" => "bon à payer",
        "payee" => "payée",
        "annulee" => "annulée",
        _ => "état inconnu",
    }
}

pub fn ton_facture(etat: &str) -> TonEtat {
    match etat {
        "bon_a_payer" | "payee" => TonEtat::Ok,
        "bloquee" | "litige" => TonEtat::Mal,
        "a_rapprocher" | "bon_a_payer_1" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

pub fn libelle_blocage(motif: &str) -> &'static str {
    match motif {
        "doublon" => "doublon probable d'une facture déjà déposée",
        "iban_different" => "l'IBAN imprimé diffère de l'IBAN validé du fournisseur (risque de fraude, il ne sert jamais à payer)",
        _ => "blocage",
    }
}

/// « Papeterie Martin, facture FA-2026-118 du 03/12/2026 : 120,00 € TTC, échéance le 02/01/2027, à rapprocher ».
pub fn phrase_facture(f: &FactureFournisseurDto) -> String {
    let mut s = format!(
        "{} — {}, {} {} du {} : {} TTC, échéance le {}, {}",
        f.numero,
        f.fournisseur_nom,
        if f.nature == "avoir" {
            "avoir"
        } else {
            "facture"
        },
        f.reference_fournisseur,
        f.date_facture.format("%d/%m/%Y"),
        euros(f.total_ttc_centimes),
        f.date_echeance.format("%d/%m/%Y"),
        libelle_etat_facture(&f.etat)
    );
    if let Some(m) = f.blocage_motif.as_deref() {
        s.push_str(&format!(" ({})", libelle_blocage(m)));
    }
    s
}

pub fn phrase_rapprochement(r: &RapprochementDto) -> String {
    let base = match r.resultat.as_str() {
        "conforme" => "Rapprochement conforme à la commande et aux réceptions.".to_string(),
        "sans_commande" => "Facture sans commande (énergie, eau, téléphone…) : pas de rapprochement à trois voies.".to_string(),
        _ => format!(
            "Écart avec la commande : prix {} (tolérance {}), {} ligne(s) hors commande, {} ligne(s) facturée(s) au-delà de la réception{}.",
            euros(r.ecart_prix_centimes),
            euros(r.tolerance_centimes),
            r.lignes_hors_commande,
            r.lignes_non_recues,
            if r.dans_tolerance { ", dans la tolérance" } else { ", hors tolérance" }
        ),
    };
    match (&r.accepte_motif, r.accepte_le) {
        (Some(m), Some(le)) => format!("{base} Écart accepté le {} : {m}.", le.format("%d/%m/%Y")),
        _ => base,
    }
}

pub fn libelle_resolution(r: &str) -> &'static str {
    match r {
        "avoir" => "avoir reçu",
        "accord" => "accord trouvé",
        "maintenue" => "facture maintenue telle quelle",
        _ => "résolution inconnue",
    }
}

pub fn phrase_litige(l: &LitigeDto) -> String {
    let mut s = format!(
        "Litige ouvert le {} : {}",
        l.ouvert_le.format("%d/%m/%Y"),
        l.motif
    );
    if let Some(a) = l.avoir_attendu_centimes {
        s.push_str(&format!(" (avoir attendu {})", euros(a)));
    }
    match (&l.resolution, l.clos_le) {
        (Some(r), Some(le)) => s.push_str(&format!(
            ", clos le {} : {}",
            le.format("%d/%m/%Y"),
            libelle_resolution(r)
        )),
        _ => s.push_str(", en cours"),
    }
    s
}

/// Actions proposées selon l'état seul (le serveur vérifie droits, séparation des tâches et seuils).
pub fn actions_facture(f: &FactureFournisseurDto) -> Vec<&'static str> {
    let e = f.etat.as_str();
    let mut v = Vec::new();
    match e {
        "a_rapprocher" => {
            v.push("rapprocher");
            v.push("accepter-ecart");
        }
        "rapprochee" | "bon_a_payer_1" => v.push("bon-a-payer"),
        "bloquee" => v.push("debloquer"),
        _ => {}
    }
    if matches!(
        e,
        "a_rapprocher" | "rapprochee" | "bloquee" | "bon_a_payer_1"
    ) {
        v.push("litige");
    }
    if matches!(
        e,
        "a_rapprocher" | "rapprochee" | "bloquee" | "litige" | "bon_a_payer_1"
    ) {
        v.push("annuler");
    }
    v
}

/// Droits dont l'un suffit pour afficher l'action (le serveur reste juge) : le premier bon à payer relève de `valider`, le second
/// de `budget.voter` ; débloquer relève de `valider`.
pub fn droits_action_facture(a: &str, etat: &str) -> &'static [&'static str] {
    match (a, etat) {
        ("bon-a-payer", "bon_a_payer_1") => &["budget.voter"],
        ("bon-a-payer", _) => &["factures_fournisseurs.valider"],
        ("debloquer", _) => &["factures_fournisseurs.valider"],
        _ => &["factures_fournisseurs.gerer"],
    }
}

/// Droits dont l'un suffit pour afficher l'action sur un lot.
pub fn droits_action_lot(a: &str) -> &'static [&'static str] {
    match a {
        "valider" => &["paiements_fournisseurs.valider", "budget.voter"],
        "fichier" | "remettre" => &["paiements_fournisseurs.valider"],
        "annuler" => &[
            "paiements_fournisseurs.preparer",
            "paiements_fournisseurs.valider",
        ],
        _ => &["paiements_fournisseurs.preparer"],
    }
}

pub fn libelle_action_facture(a: &str) -> &'static str {
    match a {
        "rapprocher" => "Lancer le rapprochement",
        "accepter-ecart" => "Accepter l'écart",
        "bon-a-payer" => "Donner le bon à payer",
        "debloquer" => "Débloquer",
        "litige" => "Ouvrir un litige",
        "annuler" => "Annuler la facture",
        _ => "Action",
    }
}

/// Phrase de confirmation après une action sans motif : dit où en est la facture, pas seulement « fait ».
pub fn message_apres_action(libelle: &str, etat: &str) -> String {
    let suite = match etat {
        "a_rapprocher" => " Écart hors tolérance : acceptez-le (motif) ou ouvrez un litige.",
        "bloquee" => " La facture est bloquée : voyez l'explication ci-dessous.",
        _ => "",
    };
    format!("{libelle} : facture {}.{suite}", libelle_etat_facture(etat))
}

/// Actions qui exigent un motif.
pub fn facture_motif_requis(a: &str) -> bool {
    matches!(a, "accepter-ecart" | "debloquer" | "annuler")
}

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

pub fn composer_ligne_facture(
    designation: &str,
    quantite: &str,
    pu_ht: &str,
    tva_pct: &str,
    compte: &str,
) -> Result<LigneFactureBody, String> {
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
        let pct: f64 = tva_pct
            .trim()
            .replace(',', ".")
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
    Ok(LigneFactureBody {
        designation: d.to_string(),
        quantite: q,
        prix_unitaire_ht_centimes: pu,
        tva_bp,
        compte_numero: nettoye(c),
        commande_ligne_id: None,
    })
}

#[allow(clippy::too_many_arguments)]
pub fn composer_facture(
    fournisseur: &str,
    avoir: bool,
    commande: &str,
    reference: &str,
    date_facture: &str,
    echeance: &str,
    iban_imprime: &str,
    lignes: Vec<LigneFactureBody>,
) -> Result<DeposerFactureBody, String> {
    let fournisseur_id = Uuid::parse_str(fournisseur.trim())
        .map_err(|_| "Choisissez le fournisseur.".to_string())?;
    let commande_id = if commande.trim().is_empty() {
        None
    } else {
        Some(Uuid::parse_str(commande.trim()).map_err(|_| "Commande invalide.".to_string())?)
    };
    let r = reference.trim();
    if r.is_empty() || r.chars().count() > 60 {
        return Err(
            "Référence du fournisseur : 1 à 60 caractères (numéro imprimé sur la facture).".into(),
        );
    }
    let date_facture = NaiveDate::parse_from_str(date_facture.trim(), "%Y-%m-%d")
        .map_err(|_| "Date de la facture obligatoire.".to_string())?;
    let date_echeance = if echeance.trim().is_empty() {
        None
    } else {
        let e = NaiveDate::parse_from_str(echeance.trim(), "%Y-%m-%d")
            .map_err(|_| "Échéance invalide.".to_string())?;
        if e < date_facture {
            return Err("L'échéance ne peut pas précéder la date de la facture.".into());
        }
        Some(e)
    };
    if lignes.is_empty() {
        return Err("Ajoutez au moins une ligne.".into());
    }
    let iban: String = iban_imprime
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    if !iban.is_empty()
        && (iban.len() < 14 || iban.len() > 34 || !iban.bytes().all(|b| b.is_ascii_alphanumeric()))
    {
        return Err("IBAN imprimé : 14 à 34 caractères, lettres et chiffres.".into());
    }
    Ok(DeposerFactureBody {
        fournisseur_id,
        nature: avoir.then(|| "avoir".to_string()),
        facture_origine_id: None,
        commande_id,
        contrat_id: None,
        reference_fournisseur: r.to_string(),
        date_facture,
        date_echeance,
        iban_imprime: nettoye(&iban).map(|i| i.to_ascii_uppercase()),
        piece_reference: None,
        lignes,
    })
}

pub fn composer_litige(motif: &str, avoir_attendu: &str) -> Result<OuvrirLitigeBody, String> {
    let motif = motif_obligatoire(motif)?;
    let avoir = if avoir_attendu.trim().is_empty() {
        None
    } else {
        Some(centimes_depuis_saisie(avoir_attendu).map_err(|e| format!("Avoir attendu : {e}"))?)
    };
    Ok(OuvrirLitigeBody {
        motif,
        avoir_attendu_centimes: avoir,
    })
}

pub fn composer_cloture_litige(
    resolution: &str,
    message: &str,
) -> Result<ClorreLitigeBody, String> {
    if !["avoir", "accord", "maintenue"].contains(&resolution) {
        return Err("Choisissez la résolution du litige.".into());
    }
    Ok(ClorreLitigeBody {
        resolution: resolution.to_string(),
        message: nettoye(message),
    })
}

// ───────────────────────── Lots de paiement ─────────────────────────

pub fn libelle_etat_lot(etat: &str) -> &'static str {
    match etat {
        "brouillon" => "brouillon",
        "a_valider" => "à valider",
        "valide" => "validé",
        "genere" => "fichier généré, non remis",
        "remis" => "remis à la banque",
        "annule" => "annulé",
        _ => "état inconnu",
    }
}

pub fn ton_lot(etat: &str) -> TonEtat {
    match etat {
        "remis" => TonEtat::Ok,
        "a_valider" | "genere" => TonEtat::Avertissement,
        "annule" => TonEtat::Mal,
        _ => TonEtat::Neutre,
    }
}

/// « LOT-2026-004 — 3 paiements, 1 250,00 € le 18/12/2026, validé (double validation) ».
pub fn phrase_lot(l: &LotPaiementDto) -> String {
    format!(
        "{} — {} paiement{}, {} le {}, {}{}",
        l.numero,
        l.nb_paiements,
        if l.nb_paiements > 1 { "s" } else { "" },
        euros(l.total_centimes),
        l.date_execution.format("%d/%m/%Y"),
        libelle_etat_lot(&l.etat),
        if l.double_validation {
            " (double validation)"
        } else {
            ""
        }
    )
}

pub fn phrase_ligne_lot(l: &LigneLotDto) -> String {
    format!(
        "{}. {} — facture {} : {} sur {}",
        l.rang,
        l.fournisseur_nom,
        l.facture_numero,
        euros(l.montant_centimes),
        l.iban_masque
    )
}

pub fn phrase_a_payer(f: &FacturePayableDto) -> String {
    let base = format!(
        "{} — {}, échéance le {} : {}",
        f.numero,
        f.fournisseur_nom,
        f.date_echeance.format("%d/%m/%Y"),
        euros(f.montant_centimes)
    );
    match (f.payable, f.exclusion.as_deref()) {
        (true, _) => base,
        (false, Some("aucun_iban_valide")) => {
            format!(
                "{base} — exclue : aucun IBAN validé (absent, en carence, ou fournisseur inactif)"
            )
        }
        (false, Some("deja_en_lot")) => format!("{base} — exclue : déjà dans un lot"),
        (false, _) => format!("{base} — exclue"),
    }
}

/// Actions proposées selon l'état du lot.
pub fn actions_lot(etat: &str) -> &'static [&'static str] {
    match etat {
        "brouillon" => &["soumettre", "annuler"],
        "a_valider" => &["valider", "annuler"],
        "valide" => &["fichier", "annuler"],
        "genere" => &["fichier", "remettre", "annuler"],
        _ => &[],
    }
}

pub fn libelle_action_lot(a: &str) -> &'static str {
    match a {
        "soumettre" => "Soumettre à validation",
        "valider" => "Valider le lot",
        "fichier" => "Télécharger le fichier de virement",
        "remettre" => "Constater la remise à la banque",
        "annuler" => "Annuler le lot",
        _ => "Action",
    }
}

pub fn composer_preparation(
    date: &str,
    horizon: &str,
    retenues: &[Uuid],
) -> Result<PreparerLotBody, String> {
    let date_execution = if date.trim().is_empty() {
        None
    } else {
        Some(
            NaiveDate::parse_from_str(date.trim(), "%Y-%m-%d")
                .map_err(|_| "Date d'exécution invalide.".to_string())?,
        )
    };
    let horizon_jours = if horizon.trim().is_empty() {
        None
    } else {
        let h: i32 = horizon
            .trim()
            .parse()
            .map_err(|_| "Horizon : un nombre de jours.".to_string())?;
        if !(0..=120).contains(&h) {
            return Err("Horizon : de 0 à 120 jours.".into());
        }
        Some(h)
    };
    if retenues.is_empty() {
        return Err("Cochez au moins une facture à payer.".into());
    }
    Ok(PreparerLotBody {
        date_execution,
        facture_ids: Some(retenues.to_vec()),
        horizon_jours,
    })
}

/// Le mot de passe de ré-authentification n'est jamais conservé : on vérifie seulement qu'il est saisi.
pub fn mot_de_passe_saisi(m: &str) -> Result<(), String> {
    if m.is_empty() {
        Err("Saisissez votre mot de passe pour valider : c'est une validation sensible.".into())
    } else {
        Ok(())
    }
}

pub fn nom_fichier_virement(f: &FichierVirementDto) -> String {
    f.nom
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || "-_.".contains(*c))
        .collect::<String>()
        .trim_start_matches('.')
        .to_string()
}

/// Saisie du compte émetteur ; la clé de l'IBAN est recontrôlée par le serveur.
pub fn composer_emetteur(
    libelle: &str,
    titulaire: &str,
    iban: &str,
    bic: &str,
) -> Result<DefinirEmetteurBody, String> {
    let libelle = libelle.trim();
    if libelle.is_empty() || libelle.chars().count() > 80 {
        return Err("Libellé : 1 à 80 caractères.".into());
    }
    let titulaire = titulaire.trim();
    if titulaire.is_empty() || titulaire.chars().count() > 70 {
        return Err("Titulaire : 1 à 70 caractères.".into());
    }
    let iban: String = iban.chars().filter(|c| !c.is_whitespace()).collect();
    if iban.len() < 14 || iban.len() > 34 || !iban.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err("IBAN : 14 à 34 caractères, lettres et chiffres.".into());
    }
    let bic: String = bic.chars().filter(|c| !c.is_whitespace()).collect();
    if !bic.is_empty() && !(matches!(bic.len(), 8 | 11) && bic.is_ascii()) {
        return Err("BIC : 8 ou 11 caractères.".into());
    }
    Ok(DefinirEmetteurBody {
        libelle: libelle.to_string(),
        iban,
        bic: (!bic.is_empty()).then_some(bic),
        titulaire: titulaire.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compte_emetteur_saisi() {
        let b = composer_emetteur(" Courant ", "OGEC", "FR76 3000 6000 0112 3456 7890 189", "")
            .unwrap();
        assert_eq!(b.iban, "FR7630006000011234567890189");
        assert_eq!((b.libelle.as_str(), b.bic), ("Courant", None));
        assert!(composer_emetteur("", "OGEC", "FR7630006000011234567890189", "").is_err());
        assert!(composer_emetteur("C", "", "FR7630006000011234567890189", "").is_err());
        assert!(composer_emetteur("C", "OGEC", "FR76", "").is_err());
        assert!(composer_emetteur("C", "OGEC", "FR7630006000011234567890189", "ABC").is_err());
    }

    fn facture(etat: &str) -> FactureFournisseurDto {
        FactureFournisseurDto {
            id: Uuid::nil(),
            numero: "FF-2026-001".into(),
            nature: "facture".into(),
            facture_origine_id: None,
            fournisseur_id: Uuid::nil(),
            fournisseur_numero: "F000001".into(),
            fournisseur_nom: "Papeterie Martin".into(),
            commande_id: None,
            contrat_id: None,
            reference_fournisseur: "FA-118".into(),
            date_facture: NaiveDate::from_ymd_opt(2026, 12, 3).unwrap(),
            date_echeance: NaiveDate::from_ymd_opt(2027, 1, 2).unwrap(),
            total_ht_centimes: 10_000,
            total_tva_centimes: 2_000,
            total_ttc_centimes: 12_000,
            iban_imprime_masque: None,
            piece_reference: None,
            etat: etat.into(),
            blocage_motif: None,
            blocage_detail: None,
            niveau_bap: "comptable".into(),
            depose_par_user_id: Uuid::nil(),
            depose_le: chrono::Utc::now(),
            bap_1_par_user_id: None,
            bap_1_le: None,
            bap_2_par_user_id: None,
            bap_2_le: None,
            ecriture_id: None,
            annulee_motif: None,
        }
    }

    #[test]
    fn une_facture_bloquee_dit_pourquoi_en_mots() {
        let mut f = facture("bloquee");
        f.blocage_motif = Some("iban_different".into());
        let p = phrase_facture(&f);
        assert!(p.contains("bloquée"));
        assert!(p.contains("ne sert jamais à payer"));
        assert!(p.contains("120,00"));
    }

    #[test]
    fn les_actions_suivent_l_etat() {
        assert_eq!(actions_facture(&facture("a_rapprocher"))[0], "rapprocher");
        assert!(actions_facture(&facture("a_rapprocher")).contains(&"accepter-ecart"));
        assert!(!actions_facture(&facture("rapprochee")).contains(&"accepter-ecart"));
        assert!(actions_facture(&facture("rapprochee")).contains(&"bon-a-payer"));
        assert!(actions_facture(&facture("bon_a_payer")).is_empty());
        assert_eq!(
            droits_action_facture("bon-a-payer", "bon_a_payer_1"),
            &["budget.voter"]
        );
        assert_eq!(
            droits_action_facture("debloquer", "bloquee"),
            &["factures_fournisseurs.valider"]
        );
        assert!(droits_action_lot("valider").contains(&"budget.voter"));
        assert_eq!(
            droits_action_lot("fichier"),
            &["paiements_fournisseurs.valider"]
        );
        assert!(actions_facture(&facture("bloquee")).contains(&"debloquer"));
        assert!(actions_facture(&facture("payee")).is_empty());
        assert!(!actions_facture(&facture("litige")).contains(&"litige"));
        assert!(actions_facture(&facture("litige")).contains(&"annuler"));
        assert!(facture_motif_requis("annuler"));
        assert!(!facture_motif_requis("bon-a-payer"));
    }

    #[test]
    fn la_ligne_de_facture_convertit_et_controle() {
        let l = composer_ligne_facture("Rames", "5", "4,50", "20", "606300").unwrap();
        assert_eq!(l.prix_unitaire_ht_centimes, 450);
        assert_eq!(l.tva_bp, Some(2000));
        assert!(composer_ligne_facture("", "1", "1", "", "").is_err());
        assert!(composer_ligne_facture("A", "1", "1", "", "512000").is_err());
        assert!(composer_ligne_facture("A", "0", "1", "", "").is_err());
    }

    #[test]
    fn le_depot_controle_fournisseur_dates_et_iban() {
        let l = composer_ligne_facture("Rames", "1", "1", "", "606300").unwrap();
        let f = Uuid::from_u128(7).to_string();
        assert!(
            composer_facture("", false, "", "FA", "2026-12-03", "", "", vec![l.clone()]).is_err()
        );
        assert!(
            composer_facture(&f, false, "", "", "2026-12-03", "", "", vec![l.clone()]).is_err()
        );
        assert!(composer_facture(
            &f,
            false,
            "",
            "FA",
            "2026-12-03",
            "2026-11-01",
            "",
            vec![l.clone()]
        )
        .is_err());
        assert!(composer_facture(
            &f,
            false,
            "",
            "FA",
            "2026-12-03",
            "",
            "FR76",
            vec![l.clone()]
        )
        .is_err());
        assert!(composer_facture(&f, false, "", "FA", "2026-12-03", "", "", vec![]).is_err());
        let ok = composer_facture(
            &f,
            true,
            "",
            " FA ",
            "2026-12-03",
            "",
            "fr76 3000 6000 0112 3456 7890 189",
            vec![l],
        )
        .unwrap();
        assert_eq!(ok.nature.as_deref(), Some("avoir"));
        assert_eq!(ok.reference_fournisseur, "FA");
        assert_eq!(
            ok.iban_imprime.as_deref(),
            Some("FR7630006000011234567890189")
        );
    }

    #[test]
    fn litige_et_cloture() {
        assert!(composer_litige(" ", "").is_err());
        let l = composer_litige("Quantité facturée trop élevée", "12,50").unwrap();
        assert_eq!(l.avoir_attendu_centimes, Some(1250));
        assert!(composer_cloture_litige("autre", "").is_err());
        assert!(composer_cloture_litige("avoir", "reçu").is_ok());
    }

    #[test]
    fn les_lots_proposent_les_etapes_dans_l_ordre() {
        assert_eq!(actions_lot("brouillon"), &["soumettre", "annuler"]);
        assert!(actions_lot("a_valider").contains(&"valider"));
        assert!(!actions_lot("valide").contains(&"remettre"));
        assert!(actions_lot("genere").contains(&"remettre"));
        assert!(actions_lot("remis").is_empty());
        assert!(actions_lot("annule").is_empty());
    }

    #[test]
    fn un_lot_genere_n_est_pas_dit_paye() {
        assert_eq!(libelle_etat_lot("genere"), "fichier généré, non remis");
        assert_eq!(ton_lot("genere"), TonEtat::Avertissement);
    }

    #[test]
    fn la_facture_exclue_dit_pourquoi() {
        let f = FacturePayableDto {
            facture_id: Uuid::nil(),
            numero: "FF-1".into(),
            fournisseur_id: Uuid::nil(),
            fournisseur_nom: "Martin".into(),
            date_echeance: NaiveDate::from_ymd_opt(2026, 12, 20).unwrap(),
            montant_centimes: 5_000,
            payable: false,
            exclusion: Some("aucun_iban_valide".into()),
        };
        assert!(phrase_a_payer(&f).contains("aucun IBAN validé"));
    }

    #[test]
    fn la_preparation_exige_des_factures_et_un_horizon_borne() {
        let id = Uuid::from_u128(1);
        assert!(composer_preparation("", "", &[]).is_err());
        assert!(composer_preparation("", "400", &[id]).is_err());
        assert!(composer_preparation("31/12", "", &[id]).is_err());
        let b = composer_preparation("2026-12-18", "15", &[id]).unwrap();
        assert_eq!(b.facture_ids.unwrap().len(), 1);
        assert_eq!(b.horizon_jours, Some(15));
    }

    #[test]
    fn la_validation_exige_le_mot_de_passe() {
        assert!(mot_de_passe_saisi("").is_err());
        assert!(mot_de_passe_saisi("x").is_ok());
    }

    #[test]
    fn le_nom_de_fichier_est_assaini() {
        let f = FichierVirementDto {
            nom: "../vir ement:1.xml".into(),
            sha256: String::new(),
            contenu: String::new(),
        };
        assert_eq!(nom_fichier_virement(&f), "virement1.xml");
    }
}

#[cfg(test)]
mod tests_message_action {
    use super::*;

    #[test]
    fn le_message_dit_ou_en_est_la_facture() {
        assert_eq!(
            message_apres_action("Donner le bon à payer", "bon_a_payer"),
            "Donner le bon à payer : facture bon à payer."
        );
        assert!(
            message_apres_action("Lancer le rapprochement", "a_rapprocher")
                .contains("Écart hors tolérance")
        );
        assert!(message_apres_action("Lancer le rapprochement", "bloquee").contains("bloquée"));
    }
}
