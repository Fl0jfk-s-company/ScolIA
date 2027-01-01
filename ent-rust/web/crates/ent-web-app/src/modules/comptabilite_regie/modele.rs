//! Logique d'écran de la régie d'avances, sans Leptos ni réseau : libellés, phrases lisibles sans la couleur, contrôle de saisie avant
//! envoi. Aucune règle métier : plafonds, espèces attendues, délai de justificatif et droits sont ceux du serveur.

use chrono::{DateTime, NaiveDate, Utc};
use ent_types::comptabilite_regie::*;
use ent_web_ui::TonEtat;
use uuid::Uuid;

use crate::modules::finances::modele::{centimes_depuis_saisie, euros};

pub fn libelle_etat_depense(etat: &str) -> &'static str {
    match etat {
        "a_justifier" => "Justificatif attendu",
        "a_valider" => "À valider",
        "validee" => "Validée",
        "refusee" => "Refusée",
        "regularisee" => "Régularisée",
        "annulee" => "Annulée",
        _ => "État inconnu",
    }
}

pub fn ton_depense(d: &DepenseRegieDto) -> TonEtat {
    if d.en_retard && matches!(d.etat.as_str(), "a_justifier" | "a_valider") {
        return TonEtat::Mal;
    }
    match d.etat.as_str() {
        "validee" | "regularisee" => TonEtat::Ok,
        "a_justifier" | "refusee" => TonEtat::Avertissement,
        "a_valider" => TonEtat::Info,
        _ => TonEtat::Neutre,
    }
}

fn jour(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

fn instant(d: DateTime<Utc>) -> String {
    d.format("%d/%m/%Y %H:%M").to_string()
}

/// Résumé d'une régie : soldes en clair, sans identifiant de personne.
pub fn phrase_regie(r: &RegieDto) -> String {
    let etat = if r.etat == "close" {
        " (clôturée)"
    } else {
        ""
    };
    let avance = if r.avance_consentie {
        format!(
            "espèces attendues {}, plafond d'avance {}, plafond par dépense {}",
            euros(r.especes_attendues_centimes),
            euros(r.plafond_avance_centimes),
            euros(r.plafond_depense_centimes)
        )
    } else {
        format!(
            "avance non consentie (plafond {})",
            euros(r.plafond_avance_centimes)
        )
    };
    format!("{} — {}{} : {}.", r.code, r.libelle, etat, avance)
}

/// Points d'attention d'une régie (retards, dépenses refusées, reconstitution possible), dits en mots.
pub fn alertes_regie(r: &RegieDto) -> Vec<String> {
    let mut v = Vec::new();
    if r.nb_en_retard > 0 {
        v.push(format!(
            "{} justificatif(s) manquent après le délai de {} h : aucune nouvelle dépense ne peut être saisie.",
            r.nb_en_retard, r.delai_justificatif_heures
        ));
    }
    if r.refusees_centimes > 0 {
        v.push(format!(
            "{} de dépenses refusées restent à la charge du régisseur jusqu'à régularisation.",
            euros(r.refusees_centimes)
        ));
    }
    if r.etat == "active" && r.avance_consentie && r.a_reconstituer_centimes > 0 {
        v.push(format!(
            "{} peuvent être reconstitués pour revenir au plafond d'avance.",
            euros(r.a_reconstituer_centimes)
        ));
    }
    v
}

pub fn phrase_depense(d: &DepenseRegieDto) -> String {
    let mut s = format!(
        "{} · {} · {} · {}",
        d.numero,
        jour(d.date_depense),
        euros(d.montant_centimes),
        d.libelle
    );
    if let Some(c) = &d.commercant {
        s.push_str(&format!(" ({c})"));
    }
    match d.etat.as_str() {
        "a_justifier" if d.en_retard => s.push_str(&format!(
            " — justificatif en retard depuis le {}",
            instant(d.echeance_justificatif)
        )),
        "a_justifier" => s.push_str(&format!(
            " — justificatif attendu avant le {}",
            instant(d.echeance_justificatif)
        )),
        "a_valider" if d.en_retard => s.push_str(" — justificatif déposé en retard"),
        "validee" => {
            if let Some(c) = &d.compte_charge_numero {
                s.push_str(&format!(" — imputée au compte {c}"));
            }
        }
        "refusee" | "regularisee" | "annulee" => {
            if let Some(m) = &d.motif {
                s.push_str(&format!(" — {m}"));
            }
        }
        _ => {}
    }
    if d.nb_relances > 0 && d.etat == "a_justifier" {
        s.push_str(&format!(" ({} relance(s))", d.nb_relances));
    }
    s
}

pub fn phrase_mouvement(m: &MouvementRegieDto) -> String {
    let nature = match m.nature.as_str() {
        "avance_initiale" => "Avance consentie",
        "reconstitution" => "Reconstitution",
        _ => "Restitution",
    };
    let mut s = format!(
        "{} {} — {}",
        jour(m.date_mouvement),
        nature,
        euros(m.montant_centimes)
    );
    if let Some(r) = &m.reference {
        s.push_str(&format!(" (réf. {r})"));
    }
    s
}

/// Actions possibles du comptable sur une dépense, selon son état.
pub fn actions_depense_gestion(etat: &str) -> &'static [&'static str] {
    match etat {
        "a_justifier" => &["refuser", "annuler"],
        "a_valider" => &["valider", "refuser", "annuler"],
        "refusee" => &["regulariser"],
        _ => &[],
    }
}

pub fn libelle_action_depense(a: &str) -> &'static str {
    match a {
        "valider" => "Valider la dépense",
        "refuser" => "Refuser la dépense",
        "regulariser" => "Constater la régularisation",
        "annuler" => "Annuler la dépense",
        _ => "Action inconnue",
    }
}

/// La modification d'une régie : un champ laissé vide n'est pas changé. Mêmes bornes qu'à la création.
pub fn composer_modification(
    libelle: &str,
    regisseur: Option<Uuid>,
    plafond_avance: &str,
    plafond_depense: &str,
    delai_heures: &str,
) -> Result<ModifierRegieBody, String> {
    let libelle = Some(libelle.trim()).filter(|l| !l.is_empty());
    if libelle.is_some_and(|l| l.chars().count() > 120) {
        return Err("Libellé : 120 caractères au plus.".into());
    }
    let montant = |s: &str| {
        Some(s.trim())
            .filter(|s| !s.is_empty())
            .map(centimes_depuis_saisie)
            .transpose()
    };
    let delai = match delai_heures.trim() {
        "" => None,
        d => Some(
            d.parse::<i32>()
                .ok()
                .filter(|h| (1..=720).contains(h))
                .ok_or("Délai : de 1 à 720 heures.")?,
        ),
    };
    let b = ModifierRegieBody {
        libelle: libelle.map(str::to_string),
        regisseur_user_id: regisseur,
        plafond_avance_centimes: montant(plafond_avance)?,
        plafond_depense_centimes: montant(plafond_depense)?,
        delai_justificatif_heures: delai,
    };
    if b.libelle.is_none()
        && b.regisseur_user_id.is_none()
        && b.plafond_avance_centimes.is_none()
        && b.plafond_depense_centimes.is_none()
        && delai.is_none()
    {
        return Err("Remplissez au moins un champ.".into());
    }
    Ok(b)
}

pub fn composer_regie(
    code: &str,
    libelle: &str,
    regisseur: Option<Uuid>,
    plafond_avance: &str,
    plafond_depense: &str,
    delai_heures: &str,
) -> Result<CreerRegieBody, String> {
    let code = code.trim();
    if code.is_empty() || code.chars().count() > 20 {
        return Err("Code de régie : 1 à 20 caractères.".into());
    }
    let libelle = libelle.trim();
    if libelle.is_empty() || libelle.chars().count() > 120 {
        return Err("Libellé : 1 à 120 caractères.".into());
    }
    let regisseur_user_id = regisseur.ok_or("Choisissez le régisseur.")?;
    let plafond_avance_centimes = centimes_depuis_saisie(plafond_avance)?;
    let plafond_depense_centimes = if plafond_depense.trim().is_empty() {
        None
    } else {
        Some(centimes_depuis_saisie(plafond_depense)?)
    };
    let delai_justificatif_heures = if delai_heures.trim().is_empty() {
        None
    } else {
        Some(
            delai_heures
                .trim()
                .parse::<i32>()
                .ok()
                .filter(|h| (1..=720).contains(h))
                .ok_or("Délai de justificatif : 1 à 720 heures.")?,
        )
    };
    Ok(CreerRegieBody {
        code: code.to_string(),
        libelle: libelle.to_string(),
        regisseur_user_id,
        plafond_avance_centimes,
        plafond_depense_centimes,
        delai_justificatif_heures,
    })
}

pub fn composer_depense(
    date: &str,
    montant: &str,
    libelle: &str,
    commercant: &str,
) -> Result<SaisirDepenseBody, String> {
    let date_depense = NaiveDate::parse_from_str(date.trim(), "%Y-%m-%d")
        .map_err(|_| "Date de la dépense : jj/mm/aaaa.".to_string())?;
    let montant_centimes = centimes_depuis_saisie(montant)?;
    if montant_centimes <= 0 {
        return Err("Le montant doit être positif.".into());
    }
    let libelle = libelle.trim();
    if libelle.is_empty() || libelle.chars().count() > 200 {
        return Err("Objet de la dépense : 1 à 200 caractères.".into());
    }
    let commercant = commercant.trim();
    if commercant.chars().count() > 120 {
        return Err("Commerçant : 120 caractères au plus.".into());
    }
    Ok(SaisirDepenseBody {
        date_depense,
        montant_centimes,
        libelle: libelle.to_string(),
        commercant: (!commercant.is_empty()).then(|| commercant.to_string()),
        fichier: None,
    })
}

pub fn composer_compte_charge(n: &str) -> Result<String, String> {
    let n = n.trim();
    if n.len() == 6 && n.starts_with('6') && n.chars().all(|c| c.is_ascii_digit()) {
        Ok(n.to_string())
    } else {
        Err("Compte de charge : six chiffres, classe 6 (par exemple 606400).".into())
    }
}

pub fn montant_mouvement(saisie: &str) -> Result<i64, String> {
    let c = centimes_depuis_saisie(saisie)?;
    if c <= 0 {
        return Err("Le montant doit être positif.".into());
    }
    Ok(c)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn depense(etat: &str, retard: bool) -> DepenseRegieDto {
        let t = Utc.with_ymd_and_hms(2026, 12, 16, 10, 0, 0).unwrap();
        DepenseRegieDto {
            id: Uuid::nil(),
            regie_id: Uuid::nil(),
            regie_code: "VS".into(),
            numero: "RD-2026-00001".into(),
            date_depense: NaiveDate::from_ymd_opt(2026, 12, 14).unwrap(),
            montant_centimes: 4_000,
            libelle: "Ruban".into(),
            commercant: Some("Papeterie".into()),
            etat: etat.into(),
            saisi_par_user_id: Uuid::nil(),
            cree_le: t,
            echeance_justificatif: t,
            a_justificatif: false,
            justificatif_mime: None,
            justificatif_depose_le: None,
            en_retard: retard,
            compte_charge_numero: None,
            ecriture_id: None,
            decide_par_user_id: None,
            decide_le: None,
            motif: Some("Aucun ticket".into()),
            nb_relances: 2,
        }
    }

    fn regie() -> RegieDto {
        RegieDto {
            id: Uuid::nil(),
            code: "VS".into(),
            libelle: "Vie scolaire".into(),
            regisseur_user_id: Uuid::nil(),
            plafond_avance_centimes: 50_000,
            plafond_depense_centimes: 15_000,
            delai_justificatif_heures: 48,
            etat: "active".into(),
            cree_le: Utc::now(),
            clos_le: None,
            motif_cloture: None,
            solde_comptable_centimes: 30_000,
            en_attente_centimes: 4_000,
            refusees_centimes: 1_200,
            especes_attendues_centimes: 24_800,
            disponible_depense_centimes: 15_000,
            a_reconstituer_centimes: 20_000,
            nb_a_justifier: 1,
            nb_en_retard: 1,
            avance_consentie: true,
        }
    }

    #[test]
    fn l_etat_se_dit_en_mots_et_le_retard_prime_sur_la_couleur() {
        assert_eq!(libelle_etat_depense("a_justifier"), "Justificatif attendu");
        assert_eq!(ton_depense(&depense("a_justifier", true)), TonEtat::Mal);
        assert_eq!(
            ton_depense(&depense("a_justifier", false)),
            TonEtat::Avertissement
        );
        assert_eq!(ton_depense(&depense("validee", true)), TonEtat::Ok);
    }

    #[test]
    fn la_phrase_de_depense_dit_le_retard_et_les_relances() {
        let p = phrase_depense(&depense("a_justifier", true));
        assert!(
            p.contains("RD-2026-00001")
                && p.contains("40,00")
                && p.contains("en retard")
                && p.contains("2 relance")
        );
        let p = phrase_depense(&depense("refusee", false));
        assert!(p.ends_with("Aucun ticket") || p.contains("Aucun ticket"));
    }

    #[test]
    fn les_alertes_de_regie_disent_retard_refus_et_reconstitution() {
        let a = alertes_regie(&regie());
        assert_eq!(a.len(), 3);
        assert!(a[0].contains("48 h") && a[1].contains("12,00") && a[2].contains("200,00"));
        let mut close = regie();
        close.etat = "close".into();
        close.nb_en_retard = 0;
        close.refusees_centimes = 0;
        assert!(alertes_regie(&close).is_empty());
        assert!(phrase_regie(&close).contains("clôturée"));
    }

    #[test]
    fn les_actions_du_comptable_suivent_l_etat() {
        assert_eq!(
            actions_depense_gestion("a_valider"),
            ["valider", "refuser", "annuler"]
        );
        assert_eq!(
            actions_depense_gestion("a_justifier"),
            ["refuser", "annuler"]
        );
        assert_eq!(actions_depense_gestion("refusee"), ["regulariser"]);
        assert!(actions_depense_gestion("validee").is_empty());
    }

    #[test]
    fn composer_regie_controle_la_saisie() {
        let r = Uuid::from_u128(7);
        let b = composer_regie("vs", "Vie scolaire", Some(r), "500", "", "").unwrap();
        assert_eq!(
            (
                b.plafond_avance_centimes,
                b.plafond_depense_centimes,
                b.delai_justificatif_heures
            ),
            (50_000, None, None)
        );
        let b = composer_regie("VS", "Vie scolaire", Some(r), "500,00", "150", "24").unwrap();
        assert_eq!(
            (b.plafond_depense_centimes, b.delai_justificatif_heures),
            (Some(15_000), Some(24))
        );
        assert!(composer_regie("", "x", Some(r), "500", "", "").is_err());
        assert!(composer_regie("VS", "x", None, "500", "", "").is_err());
        assert!(composer_regie("VS", "x", Some(r), "abc", "", "").is_err());
        assert!(composer_regie("VS", "x", Some(r), "500", "", "0").is_err());
        assert!(composer_regie("VS", "x", Some(r), "500", "", "721").is_err());
    }

    #[test]
    fn composer_modification_ne_change_que_les_champs_remplis() {
        let b = composer_modification("", None, "", "200", "").unwrap();
        assert_eq!(
            (
                b.libelle,
                b.plafond_avance_centimes,
                b.plafond_depense_centimes,
                b.delai_justificatif_heures
            ),
            (None, None, Some(20_000), None)
        );
        assert!(composer_modification("", None, "", "", "").is_err());
        assert!(composer_modification("", None, "", "", "721").is_err());
    }

    #[test]
    fn composer_depense_controle_la_saisie() {
        let b = composer_depense("2026-12-14", "12,50", " Craies ", " ").unwrap();
        assert_eq!(
            (b.montant_centimes, b.libelle.as_str(), b.commercant),
            (1_250, "Craies", None)
        );
        assert!(composer_depense("14/12/2026", "12", "x", "").is_err());
        assert!(composer_depense("2026-12-14", "0", "x", "").is_err());
        assert!(composer_depense("2026-12-14", "12", " ", "").is_err());
    }

    #[test]
    fn comptes_et_motifs() {
        assert_eq!(composer_compte_charge(" 606400 ").unwrap(), "606400");
        assert!(composer_compte_charge("512000").is_err());
        assert!(composer_compte_charge("6064").is_err());
        assert!(montant_mouvement("0").is_err());
        assert_eq!(montant_mouvement("30").unwrap(), 3_000);
    }
}
