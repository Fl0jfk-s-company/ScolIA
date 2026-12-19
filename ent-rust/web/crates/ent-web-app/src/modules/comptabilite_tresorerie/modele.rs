//! Trésorerie (socle 48, lot CG7b) : libellés et saisies. **Aucune règle comptable** : rapprochement (somme des lignes = montant),
//! signature d'un état (écart inexpliqué à zéro, signataire différent du préparateur), plafond et vérification de caisse sont ceux du
//! serveur. L'écran refuse une saisie illisible, dit où en est chaque chose et ne propose que ce qui a un sens à l'état.
//! **Aucun IBAN complet affiché** (masque du serveur) ; l'IBAN saisi part une fois.

use chrono::NaiveDate;
use ent_types::comptabilite::*;
use uuid::Uuid;

use crate::modules::finances::modele::{centimes_depuis_saisie, euros};

pub fn jour(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

pub fn libelle_etat_mouvement(etat: &str) -> &'static str {
    match etat {
        "a_rapprocher" => "À rapprocher",
        "rapproche" => "Rapproché",
        "ignore" => "Ignoré",
        _ => "—",
    }
}

pub const FORMATS_RELEVE: [(&str, &str); 3] = [
    ("camt053", "CAMT.053 (XML)"),
    ("ofx", "OFX"),
    ("csv", "CSV (séparateur « ; »)"),
];

pub const NATURES_PREVISION: [(&str, &str); 5] = [
    ("paie", "Paie"),
    ("subvention", "Subvention"),
    ("impot", "Impôt ou taxe"),
    ("emprunt", "Emprunt"),
    ("autre", "Autre"),
];

pub fn libelle_nature_prevision(nature: &str) -> &'static str {
    NATURES_PREVISION
        .iter()
        .find(|(c, _)| *c == nature)
        .map(|(_, l)| *l)
        .unwrap_or("Autre")
}

fn date(s: &str, nom: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d")
        .map_err(|_| format!("{nom} : date obligatoire."))
}

pub fn composer_motif(s: &str) -> Result<String, String> {
    let s = s.trim();
    if s.chars().count() < 3 {
        return Err("Le motif est obligatoire (3 caractères au moins).".into());
    }
    if s.chars().count() > 200 {
        return Err("Motif : 200 caractères au plus.".into());
    }
    Ok(s.to_string())
}

/// Montant signé saisi (`-12,50` accepté) → centimes.
pub fn montant_signe(s: &str, nom: &str) -> Result<i64, String> {
    let t = s.trim();
    let (negatif, reste) = match t.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, t),
    };
    let c = centimes_depuis_saisie(reste).map_err(|m| format!("{nom} : {m}"))?;
    Ok(if negatif { -c } else { c })
}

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

pub fn composer_compte(
    libelle: &str,
    compte: &str,
    iban: &str,
    bic: &str,
    depart: &str,
    solde: &str,
) -> Result<CreerCompteBancaireBody, String> {
    if libelle.trim().is_empty() {
        return Err("Le libellé du compte est obligatoire.".into());
    }
    let compte = compte.trim();
    if !compte.starts_with("512") || !compte.bytes().all(|b| b.is_ascii_digit()) {
        return Err("Le compte comptable d'une banque commence par 512.".into());
    }
    let bic_net: String = bic.chars().filter(|c| !c.is_whitespace()).collect();
    if !bic_net.is_empty()
        && (![8, 11].contains(&bic_net.len())
            || !bic_net.bytes().all(|b| b.is_ascii_alphanumeric()))
    {
        return Err("BIC : 8 ou 11 caractères, lettres et chiffres.".into());
    }
    Ok(CreerCompteBancaireBody {
        libelle: libelle.trim().to_string(),
        compte_numero: compte.to_string(),
        iban: normaliser_iban(iban)?,
        bic: Some(bic.trim().to_string()).filter(|b| !b.is_empty()),
        date_depart: date(depart, "Début du suivi")?,
        solde_depart_centimes: montant_signe(solde, "Solde de départ")?,
    })
}

pub fn composer_releve(format: &str, contenu: &str) -> Result<ImporterReleveBody, String> {
    if !FORMATS_RELEVE.iter().any(|(c, _)| *c == format) {
        return Err("Format : choisissez une valeur.".into());
    }
    if contenu.trim().is_empty() {
        return Err("Collez le contenu du relevé.".into());
    }
    Ok(ImporterReleveBody {
        format: format.to_string(),
        contenu: contenu.to_string(),
    })
}

/// Rapprochement manuel : lignes d'écriture cochées. La somme doit égaler le montant, le serveur le vérifie ; l'écran la montre.
pub fn composer_rapprochement(cochees: &[Uuid]) -> Result<RapprocherBody, String> {
    if cochees.is_empty() {
        return Err("Cochez au moins une ligne d'écriture.".into());
    }
    Ok(RapprocherBody {
        ligne_ids: cochees.to_vec(),
    })
}

pub fn somme_cochees(lignes: &[LigneBanqueDto], cochees: &[Uuid]) -> i64 {
    lignes
        .iter()
        .filter(|l| cochees.contains(&l.ligne_id))
        .map(|l| l.montant_centimes)
        .sum()
}

/// Écart entre le mouvement et les lignes cochées (zéro : le serveur acceptera).
pub fn phrase_somme(mouvement: i64, lignes: &[LigneBanqueDto], cochees: &[Uuid]) -> String {
    let s = somme_cochees(lignes, cochees);
    if s == mouvement {
        format!(
            "Les lignes cochées totalisent {} : le montant du mouvement.",
            euros(s)
        )
    } else {
        format!(
            "Les lignes cochées totalisent {}, le mouvement est de {} : écart de {}.",
            euros(s),
            euros(mouvement),
            euros(mouvement - s)
        )
    }
}

pub fn composer_etat(mois: &str) -> Result<PreparerEtatBody, String> {
    let m = mois.trim();
    let d = NaiveDate::parse_from_str(&format!("{m}-01"), "%Y-%m-%d")
        .map_err(|_| "Mois : choisissez un mois.".to_string())?;
    Ok(PreparerEtatBody { mois: d })
}

pub fn composer_caisse(
    libelle: &str,
    compte: &str,
    plafond: &str,
) -> Result<CreerCaisseBody, String> {
    if libelle.trim().is_empty() {
        return Err("Le libellé de la caisse est obligatoire.".into());
    }
    let compte = compte.trim();
    if !compte.starts_with("53") || !compte.bytes().all(|b| b.is_ascii_digit()) {
        return Err("Le compte comptable d'une caisse commence par 53.".into());
    }
    let plafond_centimes = centimes_depuis_saisie(plafond).map_err(|m| format!("Plafond : {m}"))?;
    Ok(CreerCaisseBody {
        libelle: libelle.trim().to_string(),
        compte_numero: compte.to_string(),
        plafond_centimes,
    })
}

pub fn composer_operation(
    jour_op: &str,
    sens: &str,
    montant: &str,
    libelle: &str,
    piece: &str,
) -> Result<OperationCaisseBody, String> {
    if sens != "entree" && sens != "sortie" {
        return Err("Sens : entrée ou sortie.".into());
    }
    let montant_centimes = centimes_depuis_saisie(montant).map_err(|m| format!("Montant : {m}"))?;
    if montant_centimes == 0 {
        return Err("Le montant ne peut pas être nul.".into());
    }
    if libelle.trim().is_empty() {
        return Err("Le libellé est obligatoire.".into());
    }
    Ok(OperationCaisseBody {
        date_operation: date(jour_op, "Date")?,
        sens: sens.to_string(),
        montant_centimes,
        libelle: libelle.trim().to_string(),
        piece_ref: Some(piece.trim().to_string()).filter(|p| !p.is_empty()),
    })
}

pub fn composer_comptage(
    jour_c: &str,
    compte: &str,
    motif: &str,
    theorique: i64,
) -> Result<ComptageCaisseBody, String> {
    let solde_compte_centimes =
        centimes_depuis_saisie(compte).map_err(|m| format!("Montant compté : {m}"))?;
    let motif = motif.trim();
    if solde_compte_centimes != theorique && motif.chars().count() < 3 {
        return Err("Le compté diffère du théorique : le motif de l'écart est obligatoire.".into());
    }
    if motif.chars().count() > 200 {
        return Err("Motif de l'écart : 200 caractères au plus.".into());
    }
    Ok(ComptageCaisseBody {
        date_comptage: date(jour_c, "Date du comptage")?,
        solde_compte_centimes,
        motif_ecart: Some(motif.to_string()).filter(|m| !m.is_empty()),
    })
}

pub fn composer_prevision(
    jour_p: &str,
    montant: &str,
    nature: &str,
    libelle: &str,
) -> Result<PrevisionBody, String> {
    if !NATURES_PREVISION.iter().any(|(c, _)| *c == nature) {
        return Err("Nature : choisissez une valeur.".into());
    }
    if libelle.trim().is_empty() {
        return Err("Le libellé est obligatoire.".into());
    }
    let montant_centimes = montant_signe(montant, "Montant")?;
    if montant_centimes == 0 {
        return Err(
            "Le montant ne peut pas être nul (positif : encaissement, négatif : décaissement)."
                .into(),
        );
    }
    Ok(PrevisionBody {
        date_prevue: date(jour_p, "Date prévue")?,
        montant_centimes,
        nature: nature.to_string(),
        libelle: libelle.trim().to_string(),
    })
}

pub fn phrase_compte(c: &CompteBancaireDto) -> String {
    format!(
        "{} · {} · {} · solde comptable {} · {} mouvement(s) à rapprocher{}",
        c.libelle,
        c.compte_numero,
        c.iban_masque,
        euros(c.solde_comptable_centimes),
        c.nb_a_rapprocher,
        if c.actif { "" } else { " · désactivé" }
    )
}

pub fn phrase_mouvement(m: &MouvementBancaireDto) -> String {
    format!(
        "{} · {} · {} · {}{}",
        jour(m.date_operation),
        euros(m.montant_centimes),
        m.libelle,
        libelle_etat_mouvement(&m.etat),
        m.motif_ignore
            .as_ref()
            .map(|x| format!(" ({x})"))
            .unwrap_or_default()
    )
}

pub fn phrase_ligne_banque(l: &LigneBanqueDto) -> String {
    format!(
        "{} · {} · {}{}{}",
        jour(l.date_ecriture),
        euros(l.montant_centimes),
        l.libelle,
        l.piece_ref
            .as_ref()
            .map(|p| format!(" · pièce {p}"))
            .unwrap_or_default(),
        if l.score > 0 {
            format!(" · correspondance {} %", l.score)
        } else {
            String::new()
        }
    )
}

pub fn phrase_releve(r: &ReleveDto) -> String {
    if r.deja_importe {
        return format!(
            "Ce relevé était déjà importé ({} mouvements) : rien n'a changé.",
            r.nb_mouvements
        );
    }
    format!(
        "Relevé du {} au {} : {} mouvement(s), dont {} nouveau(x){}.",
        jour(r.date_debut),
        jour(r.date_fin),
        r.nb_mouvements,
        r.nb_nouveaux,
        if r.nb_avant_depart > 0 {
            format!(
                ", {} antérieur(s) au début du suivi (ignorés)",
                r.nb_avant_depart
            )
        } else {
            String::new()
        }
    )
}

pub fn phrase_auto(r: &RapprochementAutoDto) -> String {
    format!(
        "{} rapproché(s) automatiquement ({} %), {} ambigu(s) à trancher à la main, {} sans candidat.",
        r.rapproches, r.taux_pour_cent, r.ambigus, r.sans_candidat
    )
}

pub fn phrase_etat(e: &EtatRapprochementDto) -> String {
    format!(
        "{} · relevé {} · comptabilité {} · {} mouvement(s) en attente ({}) · {} écriture(s) en attente ({}) · écart inexpliqué {} · {}",
        e.mois.format("%m/%Y"),
        euros(e.solde_releve_centimes),
        euros(e.solde_comptable_centimes),
        e.nb_mouvements_en_attente,
        euros(e.mouvements_en_attente_centimes),
        e.nb_ecritures_en_attente,
        euros(e.ecritures_en_attente_centimes),
        euros(e.ecart_inexplique_centimes),
        if e.etat == "signe" { "signé" } else { "préparé" }
    )
}

/// Un état se signe seulement à écart nul (le serveur revérifie) ; sinon l'écran explique pourquoi.
pub fn peut_signer(e: &EtatRapprochementDto) -> bool {
    e.etat == "prepare" && e.ecart_inexplique_centimes == 0
}

pub fn phrase_caisse(c: &CaisseDto) -> String {
    format!(
        "{} · {} · théorique {} · plafond {}{}",
        c.libelle,
        c.compte_numero,
        euros(c.solde_theorique_centimes),
        euros(c.plafond_centimes),
        if c.au_dessus_du_plafond {
            " · AU-DESSUS DU PLAFOND : à déposer en banque"
        } else {
            ""
        }
    )
}

pub fn phrase_operation(o: &OperationCaisseDto) -> String {
    format!(
        "{} · {} {} · {}{}",
        jour(o.date_operation),
        if o.sens == "entree" {
            "entrée"
        } else {
            "sortie"
        },
        euros(o.montant_centimes),
        o.libelle,
        if o.annulee {
            format!(
                " · annulée ({})",
                o.motif_annulation.clone().unwrap_or_default()
            )
        } else {
            String::new()
        }
    )
}

pub fn phrase_comptage(c: &ComptageCaisseDto) -> String {
    format!(
        "{} · compté {} pour {} attendu · écart {}{}{}",
        jour(c.date_comptage),
        euros(c.solde_compte_centimes),
        euros(c.solde_theorique_centimes),
        euros(c.ecart_centimes),
        c.motif_ecart
            .as_ref()
            .map(|m| format!(" ({m})"))
            .unwrap_or_default(),
        if c.verifie_par.is_some() {
            " · vérifié"
        } else {
            " · à faire vérifier par une autre personne"
        }
    )
}

pub fn phrase_semaine(s: &SemainePrevisionDto) -> String {
    format!(
        "Semaine du {} : clients {} · fournisseurs {} · prévisions {} · solde en fin de semaine {}",
        jour(s.debut),
        euros(s.encaissements_clients_centimes),
        euros(s.decaissements_fournisseurs_centimes),
        euros(s.manuel_centimes),
        euros(s.solde_fin_centimes)
    )
}

pub fn alerte_previsionnel(p: &PrevisionnelDto) -> Option<String> {
    p.premiere_semaine_negative.map(|d| {
        format!(
            "Alerte de trésorerie : le solde devient négatif la semaine du {}.",
            jour(d)
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(i: u128) -> Uuid {
        Uuid::from_u128(i)
    }

    fn ligne(i: u128, m: i64) -> LigneBanqueDto {
        LigneBanqueDto {
            ligne_id: n(i),
            ecriture_id: n(100 + i),
            date_ecriture: NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
            piece_ref: None,
            libelle: "x".into(),
            montant_centimes: m,
            score: 0,
        }
    }

    #[test]
    fn compte_bancaire_controle() {
        let iban = "FR76 3000 6000 0112 3456 7890 189";
        assert!(composer_compte("", "512", iban, "", "2026-09-01", "0").is_err());
        assert!(composer_compte("Principal", "411", iban, "", "2026-09-01", "0").is_err());
        assert!(composer_compte("Principal", "512", "FR00", "", "2026-09-01", "0").is_err());
        assert!(composer_compte("Principal", "512", iban, "", "septembre", "0").is_err());
        let b = composer_compte("Principal", "5121", iban, "", "2026-09-01", "-1 200,50").unwrap();
        assert_eq!(b.iban, "FR7630006000011234567890189");
        assert_eq!(b.solde_depart_centimes, -120_050);
    }

    #[test]
    fn releve_format_et_contenu() {
        assert!(composer_releve("pdf", "x").is_err());
        assert!(composer_releve("csv", "  ").is_err());
        assert!(composer_releve("ofx", "<OFX>").is_ok());
    }

    #[test]
    fn rapprochement_somme_dite() {
        let l = vec![ligne(1, 1000), ligne(2, 500)];
        assert!(composer_rapprochement(&[]).is_err());
        assert_eq!(somme_cochees(&l, &[n(1), n(2), n(9)]), 1500);
        assert!(phrase_somme(1500, &l, &[n(1), n(2)]).contains("le montant du mouvement"));
        assert!(phrase_somme(1500, &l, &[n(1)]).contains("écart"));
    }

    #[test]
    fn etat_mois_et_signature() {
        assert!(composer_etat("").is_err());
        assert_eq!(
            composer_etat("2026-11").unwrap().mois,
            NaiveDate::from_ymd_opt(2026, 11, 1).unwrap()
        );
        let mut e = EtatRapprochementDto {
            id: n(1),
            compte_bancaire_id: n(2),
            mois: NaiveDate::from_ymd_opt(2026, 11, 1).unwrap(),
            solde_releve_centimes: 0,
            solde_comptable_centimes: 0,
            mouvements_en_attente_centimes: 0,
            nb_mouvements_en_attente: 0,
            ecritures_en_attente_centimes: 0,
            nb_ecritures_en_attente: 0,
            ecart_inexplique_centimes: 500,
            etat: "prepare".into(),
            prepare_par: n(3),
            signe_par: None,
            empreinte: String::new(),
        };
        assert!(!peut_signer(&e));
        e.ecart_inexplique_centimes = 0;
        assert!(peut_signer(&e));
        e.etat = "signe".into();
        assert!(!peut_signer(&e));
    }

    #[test]
    fn caisse_operation_comptage() {
        assert!(composer_caisse("Caisse", "512", "100").is_err());
        assert!(composer_caisse("Caisse", "531", "abc").is_err());
        assert_eq!(
            composer_caisse("Caisse", "531", "150")
                .unwrap()
                .plafond_centimes,
            15_000
        );
        assert!(composer_operation("2026-12-01", "autre", "5", "x", "").is_err());
        assert!(composer_operation("2026-12-01", "entree", "0", "x", "").is_err());
        assert!(composer_operation("2026-12-01", "entree", "5", "", "").is_err());
        assert!(composer_operation("2026-12-01", "sortie", "5", "Timbres", "T1").is_ok());
        assert!(composer_comptage("2026-12-01", "100", "", 12_000).is_err());
        assert!(composer_comptage("2026-12-01", "120", "", 12_000).is_ok());
        assert!(composer_comptage("2026-12-01", "100", "Pièce manquante", 12_000).is_ok());
    }

    #[test]
    fn prevision_montant_signe() {
        assert!(composer_prevision("2026-12-01", "0", "paie", "x").is_err());
        assert!(composer_prevision("2026-12-01", "5", "inconnue", "x").is_err());
        assert_eq!(
            composer_prevision("2026-12-01", "-1 500", "paie", "Salaires")
                .unwrap()
                .montant_centimes,
            -150_000
        );
    }

    #[test]
    fn alerte_et_caisse_au_dessus_du_plafond() {
        let p = PrevisionnelDto {
            solde_depart_centimes: 0,
            semaines: vec![],
            premiere_semaine_negative: NaiveDate::from_ymd_opt(2027, 1, 4),
        };
        assert!(alerte_previsionnel(&p).unwrap().contains("04/01/2027"));
        let c = CaisseDto {
            id: n(1),
            libelle: "Caisse".into(),
            compte_numero: "531".into(),
            plafond_centimes: 10_000,
            solde_theorique_centimes: 20_000,
            au_dessus_du_plafond: true,
            actif: true,
        };
        assert!(phrase_caisse(&c).contains("AU-DESSUS DU PLAFOND"));
    }
}
