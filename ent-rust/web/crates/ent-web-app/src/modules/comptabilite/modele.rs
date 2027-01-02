//! Comptabilité (socle 48, lot CG1b) : libellés et saisies. **Aucune règle comptable** : équilibre, période ouverte,
//! pièce obligatoire, auteur différent du valideur et immuabilité sont ceux du serveur. L'écran sait seulement refuser une
//! saisie illisible avant de l'envoyer et montrer les totaux saisis. Aucun nom de famille ni d'élève (R-CG21).

use chrono::NaiveDate;
use ent_types::comptabilite::{
    AjouterCompteBody, BalanceLigneDto, CreerEntiteBody, EcritureDto, FecDto, IntegriteDto,
    LigneOdBody, OuvrirExerciceBody, RapportFaitsDto, SaisirOdBody,
};
use uuid::Uuid;

use crate::modules::finances::modele::{centimes_depuis_saisie, euros};

pub fn libelle_etat_ecriture(etat: &str) -> &'static str {
    match etat {
        "brouillard" => "Brouillard",
        "validee" => "Validée",
        _ => "—",
    }
}

pub fn libelle_etat_periode(etat: &str) -> &'static str {
    match etat {
        "ouverte" => "Ouverte",
        "close" => "Close",
        _ => "—",
    }
}

fn date(s: &str, nom: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d")
        .map_err(|_| format!("{nom} : date obligatoire."))
}

pub fn composer_entite(raison: &str, siren: &str) -> Result<CreerEntiteBody, String> {
    let raison = raison.trim();
    if raison.is_empty() {
        return Err("La raison sociale est obligatoire.".into());
    }
    let siren = siren.trim();
    if !siren.is_empty() && (siren.len() != 9 || !siren.bytes().all(|b| b.is_ascii_digit())) {
        return Err("Le SIREN compte 9 chiffres.".into());
    }
    Ok(CreerEntiteBody {
        raison_sociale: raison.to_string(),
        siren: Some(siren.to_string()).filter(|s| !s.is_empty()),
        regime: None,
        seuil_double_validation_centimes: None,
    })
}

pub fn composer_exercice(du: &str, au: &str) -> Result<OuvrirExerciceBody, String> {
    let (du, au) = (date(du, "Début")?, date(au, "Fin")?);
    if au < du {
        return Err("La fin précède le début.".into());
    }
    Ok(OuvrirExerciceBody { du, au })
}

pub fn composer_compte(numero: &str, libelle: &str) -> Result<AjouterCompteBody, String> {
    let numero = numero.trim();
    if !(4..=10).contains(&numero.len()) || !numero.bytes().all(|b| b.is_ascii_digit()) {
        return Err("Le numéro de compte compte de 4 à 10 chiffres.".into());
    }
    let libelle = libelle.trim();
    if libelle.is_empty() {
        return Err("Le libellé est obligatoire.".into());
    }
    Ok(AjouterCompteBody {
        numero: numero.to_string(),
        libelle: libelle.to_string(),
    })
}

/// Ligne en cours de saisie d'une opération diverse (textes bruts du formulaire).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LigneSaisie {
    pub compte: String,
    /// Section de l'axe « activité » (identifiant en texte), vide si aucune.
    pub section: String,
    pub debit: String,
    pub credit: String,
}

impl LigneSaisie {
    fn vide(&self) -> bool {
        self.compte.trim().is_empty()
            && self.debit.trim().is_empty()
            && self.credit.trim().is_empty()
    }
}

fn montant_facultatif(s: &str) -> Result<i64, String> {
    if s.trim().is_empty() {
        Ok(0)
    } else {
        centimes_depuis_saisie(s)
    }
}

/// Totaux saisis (débit, crédit) ; une saisie illisible compte pour zéro (l'envoi la refuse).
pub fn totaux_saisie(lignes: &[LigneSaisie]) -> (i64, i64) {
    lignes.iter().fold((0, 0), |(d, c), l| {
        (
            d + montant_facultatif(&l.debit).unwrap_or(0),
            c + montant_facultatif(&l.credit).unwrap_or(0),
        )
    })
}

pub fn phrase_totaux(lignes: &[LigneSaisie]) -> String {
    let (d, c) = totaux_saisie(lignes);
    if d == c {
        format!("Débit {} · crédit {} : équilibrée.", euros(d), euros(c))
    } else {
        format!(
            "Débit {} · crédit {} : écart de {}.",
            euros(d),
            euros(c),
            euros((d - c).abs())
        )
    }
}

pub fn composer_od(
    journal: &str,
    jour: &str,
    piece: &str,
    libelle: &str,
    lignes: &[LigneSaisie],
) -> Result<SaisirOdBody, String> {
    let date_ecriture = date(jour, "Date de l'écriture")?;
    let libelle = libelle.trim();
    if libelle.is_empty() {
        return Err("Le libellé est obligatoire.".into());
    }
    let mut out = Vec::new();
    for (i, l) in lignes.iter().filter(|l| !l.vide()).enumerate() {
        let n = i + 1;
        let compte = l.compte.trim();
        if compte.is_empty() {
            return Err(format!("Ligne {n} : compte obligatoire."));
        }
        let debit = montant_facultatif(&l.debit).map_err(|m| format!("Ligne {n}, débit : {m}"))?;
        let credit =
            montant_facultatif(&l.credit).map_err(|m| format!("Ligne {n}, crédit : {m}"))?;
        if (debit == 0) == (credit == 0) {
            return Err(format!(
                "Ligne {n} : un débit ou un crédit, pas les deux, pas aucun."
            ));
        }
        let section_activite_id = match l.section.trim() {
            "" => None,
            t => Some(Uuid::parse_str(t).map_err(|_| format!("Ligne {n} : section illisible."))?),
        };
        out.push(LigneOdBody {
            compte_numero: compte.to_string(),
            section_activite_id,
            tiers_id: None,
            libelle: None,
            debit_centimes: debit,
            credit_centimes: credit,
            echeance: None,
        });
    }
    if out.len() < 2 {
        return Err("Une écriture compte au moins deux lignes.".into());
    }
    let piece = piece.trim();
    let journal = journal.trim();
    Ok(SaisirOdBody {
        journal_code: Some(journal.to_string()).filter(|j| !j.is_empty()),
        date_ecriture,
        date_piece: None,
        piece_ref: Some(piece.to_string()).filter(|p| !p.is_empty()),
        libelle: libelle.to_string(),
        lignes: out,
    })
}

/// Une écriture en une ligne de liste : journal, numéro (une fois validée), date, libellé, montant.
pub fn ligne_ecriture(e: &EcritureDto) -> String {
    let numero = e.numero.map(|n| format!(" n° {n}")).unwrap_or_default();
    format!(
        "{}{} · {} · {} · {} · {}",
        e.journal_code,
        numero,
        e.date_ecriture.format("%d/%m/%Y"),
        e.libelle,
        euros(e.total_centimes),
        libelle_etat_ecriture(&e.etat)
    )
}

/// Parmi les cases cochées, seules les écritures en brouillard se valident.
pub fn a_valider(ecritures: &[EcritureDto], cochees: &[Uuid]) -> Vec<Uuid> {
    ecritures
        .iter()
        .filter(|e| e.etat == "brouillard" && cochees.contains(&e.id))
        .map(|e| e.id)
        .collect()
}

/// Nombre maximal d'écritures validées en une fois (limite du serveur).
pub const LOT_VALIDATION: usize = 500;

/// Les brouillards les plus anciens de la liste (date puis journal), au plus `LOT_VALIDATION` : pour valider un mois
/// entier de faits comptabilisés sans cocher chaque ligne, dans l'ordre des dates.
pub fn plus_anciens_brouillards(ecritures: &[EcritureDto]) -> Vec<Uuid> {
    let mut b: Vec<&EcritureDto> = ecritures
        .iter()
        .filter(|e| e.etat == "brouillard")
        .collect();
    b.sort_by(|x, y| (x.date_ecriture, &x.journal_code).cmp(&(y.date_ecriture, &y.journal_code)));
    b.into_iter().take(LOT_VALIDATION).map(|e| e.id).collect()
}

/// Plafond de la liste rendue par le serveur (les plus récentes d'abord).
pub const PLAFOND_ECRITURES: usize = 2000;

/// Dit ce que la liste montre, et ce qu'elle ne montre pas quand le plafond est atteint.
pub fn phrase_liste_ecritures(affichees: usize, total: usize) -> String {
    let n = affichees.min(total);
    if total >= PLAFOND_ECRITURES {
        format!("{n} écriture(s) affichée(s) sur les {total} plus récentes. Pour les plus anciennes, filtrez par état ou consultez le grand livre.")
    } else {
        format!("{n} écriture(s) affichée(s) sur {total}, les plus récentes d'abord.")
    }
}

/// Une écriture validée se contrepasse une fois ; le serveur refuse la seconde et la contrepassation d'une contrepassation.
pub fn contrepassable(e: &EcritureDto) -> bool {
    e.etat == "validee" && e.contrepasse_ecriture_id.is_none()
}

pub fn composer_motif(motif: &str) -> Result<String, String> {
    let m = motif.trim();
    if m.chars().count() < 3 || m.chars().count() > 120 {
        return Err("Le motif compte de 3 à 120 caractères.".into());
    }
    Ok(m.to_string())
}

pub fn totaux_balance(l: &[BalanceLigneDto]) -> (i64, i64) {
    l.iter().fold((0, 0), |(d, c), x| {
        (d + x.debit_centimes, c + x.credit_centimes)
    })
}

pub fn phrase_integrite(i: &IntegriteDto) -> String {
    if i.anomalies.is_empty() {
        format!(
            "{} écriture(s) contrôlée(s) : aucune anomalie.",
            i.ecritures_controlees
        )
    } else {
        format!(
            "{} écriture(s) contrôlée(s) : {} anomalie(s). Prévenez l'administrateur.",
            i.ecritures_controlees,
            i.anomalies.len()
        )
    }
}

pub fn libelle_anomalie(code: &str) -> &'static str {
    match code {
        "trou_numerotation" => "Trou dans la numérotation",
        "empreinte_invalide" => "Empreinte invalide",
        "chainage_rompu" => "Chaînage rompu",
        "desequilibre" => "Écriture déséquilibrée",
        _ => "Anomalie",
    }
}

/// Période du rattrapage des faits des finances : deux dates lisibles, la fin après le début, un an au plus.
pub fn composer_periode_faits(du: &str, au: &str) -> Result<(NaiveDate, NaiveDate), String> {
    let (du, au) = (date(du, "Début")?, date(au, "Fin")?);
    if au < du {
        return Err("La fin précède le début.".into());
    }
    if (au - du).num_days() > 366 {
        return Err("Un an au plus par passage.".into());
    }
    Ok((du, au))
}

pub fn phrase_rapport_faits(r: &RapportFaitsDto) -> String {
    let n = r.factures + r.avoirs + r.encaissements + r.rejets + r.pertes;
    if n == 0 && r.refuses.is_empty() {
        return "Rien à comptabiliser : tout est déjà en écriture.".into();
    }
    format!(
        "{} facture(s), {} avoir(s), {} règlement(s), {} rejet(s), {} perte(s) mis en brouillard ; {} fait(s) à traiter.",
        r.factures,
        r.avoirs,
        r.encaissements,
        r.rejets,
        r.pertes,
        r.refuses.len()
    )
}

pub fn libelle_type_fait(t: &str) -> &'static str {
    match t {
        "facture_famille" | "facture_cfa" => "Facture",
        "avoir_famille" | "avoir_cfa" => "Avoir",
        "encaissement_cheque"
        | "encaissement_especes"
        | "encaissement_banque"
        | "encaissement_cfa" => "Règlement",
        "annulation_encaissement_cheque"
        | "annulation_encaissement_especes"
        | "annulation_encaissement_banque"
        | "annulation_encaissement_cfa" => "Annulation de règlement",
        "rejet_prelevement" => "Rejet de prélèvement",
        _ => "Fait",
    }
}

/// Réalisé d'une section en une ligne : charges et produits nets.
pub fn ligne_realise(s: &ent_types::comptabilite::RealiseSectionDto) -> String {
    format!(
        "{} : charges {}, produits {}",
        s.section_libelle,
        euros(s.charges_centimes),
        euros(s.produits_centimes)
    )
}

pub fn phrase_non_reparti(r: &ent_types::comptabilite::RealiseDto) -> Option<String> {
    (r.charges_non_reparties_centimes != 0 || r.produits_non_repartis_centimes != 0).then(|| {
        format!(
            "Sans section sur cet axe : charges {}, produits {}.",
            euros(r.charges_non_reparties_centimes),
            euros(r.produits_non_repartis_centimes)
        )
    })
}

pub fn composer_section(
    axe: &str,
    code: &str,
    libelle: &str,
) -> Result<ent_types::comptabilite::CreerSectionBody, String> {
    let code = code.trim();
    if !(2..=40).contains(&code.len())
        || !code
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    {
        return Err("Code : 2 à 40 caractères, minuscules, chiffres et tiret bas.".into());
    }
    let libelle = libelle.trim();
    if libelle.is_empty() {
        return Err("Le libellé est obligatoire.".into());
    }
    if axe.is_empty() {
        return Err("Choisissez un axe.".into());
    }
    Ok(ent_types::comptabilite::CreerSectionBody {
        axe_code: axe.into(),
        code: code.into(),
        libelle: libelle.into(),
    })
}

/// « Archive de l'exercice du 01/09/2026 au 31/08/2027 : 1 240 écritures validées, 12 sceaux (à vérifier hors ligne avec ent-verif). »
pub fn phrase_archive(a: &ent_types::comptabilite::ArchiveExerciceDto) -> String {
    format!(
        "Archive de l'exercice du {} au {} : {} écriture{} validée{}, {} sceau{} (vérifiable hors ligne avec l'outil ent-verif).",
        a.du.format("%d/%m/%Y"),
        a.au.format("%d/%m/%Y"),
        a.ecritures.len(),
        if a.ecritures.len() > 1 { "s" } else { "" },
        if a.ecritures.len() > 1 { "s" } else { "" },
        a.sceaux.len(),
        if a.sceaux.len() > 1 { "x" } else { "" },
    )
}

pub fn phrase_fec(f: &FecDto) -> String {
    let nature = if f.provisoire {
        "provisoire"
    } else {
        "définitif"
    };
    let anomalies = if f.controles.is_empty() {
        "aucune anomalie au contrôle de format".to_string()
    } else {
        format!("{} anomalie(s) au contrôle de format", f.controles.len())
    };
    format!(
        "{} ({nature}) : {} écriture(s), {} ligne(s), {anomalies}.",
        f.nom_fichier, f.nb_ecritures, f.nb_lignes
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phrase_d_archive() {
        let a = ent_types::comptabilite::ArchiveExerciceDto {
            version: 1,
            etablissement_id: Uuid::nil(),
            exercice_id: Uuid::nil(),
            du: "2026-09-01".parse().unwrap(),
            au: "2027-08-31".parse().unwrap(),
            ecritures: vec![],
            sceaux: vec![],
        };
        let p = phrase_archive(&a);
        assert!(
            p.contains("du 01/09/2026 au 31/08/2027")
                && p.contains("0 écriture validée")
                && p.contains("0 sceau "),
            "{p}"
        );
    }

    fn l(c: &str, d: &str, k: &str) -> LigneSaisie {
        LigneSaisie {
            compte: c.into(),
            section: String::new(),
            debit: d.into(),
            credit: k.into(),
        }
    }

    #[test]
    fn la_liste_dit_quand_elle_est_plafonnee() {
        assert!(phrase_liste_ecritures(100, 42).starts_with("42 écriture(s) affichée(s) sur 42"));
        let p = phrase_liste_ecritures(300, PLAFOND_ECRITURES);
        assert!(p.starts_with("300 ") && p.contains("grand livre"));
    }

    #[test]
    fn entite_et_siren() {
        assert!(composer_entite(" ", "").is_err());
        assert!(composer_entite("OGEC", "12345").is_err());
        let e = composer_entite(" OGEC ", "123456789").unwrap();
        assert_eq!(
            (e.raison_sociale.as_str(), e.siren.as_deref()),
            ("OGEC", Some("123456789"))
        );
        assert_eq!(composer_entite("OGEC", " ").unwrap().siren, None);
    }

    #[test]
    fn exercice_dates() {
        assert!(composer_exercice("", "2027-08-31").is_err());
        assert!(composer_exercice("2027-09-01", "2026-09-01").is_err());
        assert!(composer_exercice("2026-09-01", "2027-08-31").is_ok());
    }

    #[test]
    fn compte_sous_compte() {
        assert!(composer_compte("70", "x").is_err());
        assert!(composer_compte("7061a", "x").is_err());
        assert!(composer_compte("706101", " ").is_err());
        assert_eq!(
            composer_compte(" 706101 ", " Cantine ").unwrap().libelle,
            "Cantine"
        );
    }

    #[test]
    fn od_lignes_et_montants() {
        let ok = [
            l("606100", "12,50", ""),
            l("512000", "", "12,50"),
            l("", "", ""),
        ];
        let b = composer_od("OD", "2026-09-10", " P1 ", "Achat", &ok).unwrap();
        assert_eq!(b.lignes.len(), 2);
        assert_eq!(
            (b.lignes[0].debit_centimes, b.lignes[1].credit_centimes),
            (1250, 1250)
        );
        assert_eq!(b.piece_ref.as_deref(), Some("P1"));
        assert!(composer_od("OD", "", "P1", "x", &ok).is_err());
        assert!(composer_od("OD", "2026-09-10", "P1", " ", &ok).is_err());
        assert!(composer_od("OD", "2026-09-10", "P1", "x", &ok[..1]).is_err());
        let deux = [l("606100", "1", "1"), l("512000", "", "1")];
        assert!(composer_od("OD", "2026-09-10", "P1", "x", &deux).is_err());
        let sans_montant = [l("606100", "", ""), l("512000", "", "1")];
        assert!(composer_od("OD", "2026-09-10", "P1", "x", &sans_montant).is_err());
        let sans_compte = [l("", "1", ""), l("512000", "", "1")];
        assert!(composer_od("OD", "2026-09-10", "P1", "x", &sans_compte).is_err());
    }

    #[test]
    fn section_d_activite_d_une_ligne() {
        let mut a = l("606100", "5", "");
        a.section = Uuid::from_u128(9).to_string();
        let b = composer_od(
            "OD",
            "2026-09-10",
            "P1",
            "x",
            &[a.clone(), l("512000", "", "5")],
        )
        .unwrap();
        assert_eq!(b.lignes[0].section_activite_id, Some(Uuid::from_u128(9)));
        assert_eq!(b.lignes[1].section_activite_id, None);
        a.section = "pas-un-identifiant".into();
        assert!(composer_od("OD", "2026-09-10", "P1", "x", &[a, l("512000", "", "5")]).is_err());
    }

    #[test]
    fn totaux_et_ecart() {
        let eq = [l("a", "10", ""), l("b", "", "10")];
        assert_eq!(totaux_saisie(&eq), (1000, 1000));
        assert!(phrase_totaux(&eq).contains("équilibrée"));
        let ecart = [l("a", "10", ""), l("b", "", "4")];
        assert!(phrase_totaux(&ecart).contains("écart de 6,00"));
    }

    #[test]
    fn periode_des_faits() {
        assert!(composer_periode_faits("2026-09-01", "2026-08-01").is_err());
        assert!(composer_periode_faits("2025-01-01", "2026-09-01").is_err());
        assert!(composer_periode_faits("", "2026-09-01").is_err());
        assert!(composer_periode_faits("2026-09-01", "2026-09-30").is_ok());
    }

    #[test]
    fn rapport_des_faits_en_phrase() {
        let vide = RapportFaitsDto::default();
        assert!(phrase_rapport_faits(&vide).contains("Rien à comptabiliser"));
        let r = RapportFaitsDto {
            factures: 2,
            encaissements: 1,
            ..Default::default()
        };
        assert!(phrase_rapport_faits(&r).starts_with("2 facture(s), 0 avoir(s), 1 règlement(s)"));
        assert_eq!(libelle_type_fait("encaissement_especes"), "Règlement");
        assert_eq!(
            libelle_type_fait("annulation_encaissement_cfa"),
            "Annulation de règlement"
        );
    }

    #[test]
    fn fec_en_phrase() {
        let mut f = FecDto {
            nom_fichier: "123456789FEC20270831.txt".into(),
            provisoire: true,
            nb_ecritures: 2,
            nb_lignes: 5,
            controles: vec![],
            contenu: String::new(),
        };
        let p = phrase_fec(&f);
        assert!(
            p.contains("provisoire")
                && p.contains("aucune anomalie")
                && p.contains("2 écriture(s)")
        );
        f.provisoire = false;
        f.controles = vec!["x".into()];
        let p = phrase_fec(&f);
        assert!(p.contains("définitif") && p.contains("1 anomalie(s)"));
    }

    #[test]
    fn section_a_creer() {
        assert!(composer_section("", "rome", "Rome").is_err());
        assert!(composer_section("sejour", "Rome 27", "Rome").is_err());
        assert!(composer_section("sejour", "rome_27", " ").is_err());
        let b = composer_section("sejour", " rome_27 ", " Voyage à Rome ").unwrap();
        assert_eq!(
            (b.code.as_str(), b.libelle.as_str()),
            ("rome_27", "Voyage à Rome")
        );
    }

    #[test]
    fn realise_en_phrases() {
        use ent_types::comptabilite::{RealiseDto, RealiseSectionDto};
        let s = RealiseSectionDto {
            section_code: "restauration".into(),
            section_libelle: "Restauration".into(),
            charges_centimes: 6_000,
            produits_centimes: 0,
        };
        assert!(ligne_realise(&s).starts_with("Restauration : charges 60,00"));
        let mut r = RealiseDto {
            axe_code: "activite".into(),
            sections: vec![s],
            charges_non_reparties_centimes: 0,
            produits_non_repartis_centimes: 0,
        };
        assert_eq!(phrase_non_reparti(&r), None);
        r.charges_non_reparties_centimes = 10_000;
        assert!(phrase_non_reparti(&r).unwrap().contains("100,00"));
    }

    #[test]
    fn motif_borne() {
        assert!(composer_motif("ab").is_err());
        assert!(composer_motif(&"x".repeat(121)).is_err());
        assert_eq!(
            composer_motif(" erreur de compte ").unwrap(),
            "erreur de compte"
        );
    }

    #[test]
    fn integrite_en_phrase() {
        let i = IntegriteDto {
            exercice_id: Uuid::nil(),
            ecritures_controlees: 3,
            anomalies: vec![],
        };
        assert!(phrase_integrite(&i).contains("aucune anomalie"));
        assert_eq!(
            libelle_anomalie("trou_numerotation"),
            "Trou dans la numérotation"
        );
    }
}

#[cfg(test)]
mod tests_lot_validation {
    use super::*;

    fn ecr(n: u128, jour: u32, etat: &str) -> EcritureDto {
        serde_json::from_value(serde_json::json!({
            "id": Uuid::from_u128(n), "journal_code": "VT", "etat": etat, "numero": null,
            "date_ecriture": format!("2026-09-{jour:02}"), "date_piece": null, "piece_ref": null,
            "libelle": "x", "origine_type": null, "saisie_manuelle": false, "contrepasse_ecriture_id": null,
            "total_centimes": 0, "empreinte": null, "valide_le": null, "lignes": []
        }))
        .expect("écriture de test")
    }

    #[test]
    fn les_plus_anciens_brouillards_d_abord_sans_les_validees() {
        let l = vec![
            ecr(1, 20, "brouillard"),
            ecr(2, 3, "validee"),
            ecr(3, 5, "brouillard"),
        ];
        let ids = plus_anciens_brouillards(&l);
        assert_eq!(ids, vec![l[2].id, l[0].id]);
    }

    #[test]
    fn au_plus_un_lot() {
        let l: Vec<EcritureDto> = (0..LOT_VALIDATION + 10)
            .map(|i| ecr(i as u128, 1 + (i % 28) as u32, "brouillard"))
            .collect();
        assert_eq!(plus_anciens_brouillards(&l).len(), LOT_VALIDATION);
    }
}
