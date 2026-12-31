//! Rendu PDF (A4) — facture & quittance, via la brique `ent-pdf` (D-062).

use crate::facturation::{reste_a_payer, Facture, FactureLigne, FactureStatut, Quittance};
use chrono::NaiveDate;
use ent_pdf::{Align, Colonne, Document, Habillage, Ligne, Tableau};

/// Formate des centimes en « 70,00 EUR ».
pub fn euros_centimes(centimes: i64) -> String {
    let neg = centimes < 0;
    let abs = centimes.unsigned_abs();
    let euros = abs / 100;
    let cts = abs % 100;
    let s = format!("{euros},{cts:02} EUR");
    if neg {
        format!("-{s}")
    } else {
        s
    }
}

/// Ce qu'une famille doit lire sur la pièce et que l'entité facture ne porte pas.
#[derive(Debug, Clone, Default)]
pub struct MentionsFacture {
    /// La pièce est un avoir.
    pub avoir: bool,
    /// Personnes qui paient, sinon le libellé du compte.
    pub destinataire: String,
    pub adresse: Option<String>,
    pub echeances: Vec<(NaiveDate, i64)>,
    /// Avoirs déjà déduits de cette facture.
    pub avoirs_imputes_centimes: i64,
    /// Réglages de l'établissement : ordre des chèques et IBAN des virements. Absents : rien n'est écrit.
    pub ordre_cheque: Option<String>,
    pub iban: Option<String>,
    /// Compte prélevé (mandat utilisable) : ni chèque ni virement à envoyer, la facture serait payée deux fois.
    pub preleve: bool,
    /// Document conservé d'une pièce émise : sans état de paiement, encaissé ni reste à payer (R-F16).
    pub original: bool,
    /// Débiteur qui n'est pas une famille (organisme, entreprise) : mentions obligatoires entre professionnels.
    pub professionnel: Option<ClientProfessionnel>,
    /// SIREN du vendeur : entité de facturation, sinon entité comptable.
    pub siren: Option<String>,
    /// Numéro de la facture qu'un avoir corrige.
    pub facture_origine: Option<String>,
    /// Période des prestations facturées (première et dernière date portées par les lignes).
    pub periode: Option<(NaiveDate, NaiveDate)>,
    /// Totaux toutes taxes des lignes par régime de TVA des articles ; les lignes d'un article non qualifié n'y sont pas.
    pub tva: Vec<TotalTva>,
}

#[derive(Debug, Clone)]
pub struct TotalTva {
    pub regime: String,
    pub taux_bps: Option<i32>,
    pub total_centimes: i64,
}

/// Mention de TVA d'une pièce : le motif d'exonération ou la taxe comprise dans les prix (CGI ann. II art. 242 nonies A).
/// `total_piece` sert à n'écrire le montant d'une part que lorsque la pièce mêle plusieurs régimes.
pub fn mentions_tva(tva: &[TotalTva], total_piece: i64) -> Vec<String> {
    tva.iter()
        .filter_map(|t| {
            let seul = t.total_centimes == total_piece;
            match (t.regime.as_str(), t.taux_bps) {
                ("exonere_261_4_4", _) if seul => Some(
                    "TVA non applicable : exonération de l'article 261-4-4° a du Code général des impôts.".to_string(),
                ),
                ("exonere_261_4_4", _) => Some(format!(
                    "Exonéré de TVA (article 261-4-4° a du Code général des impôts) : {}",
                    euros_centimes(t.total_centimes)
                )),
                ("hors_champ", _) if seul => Some("Somme hors du champ de la TVA.".to_string()),
                ("hors_champ", _) => Some(format!(
                    "Hors du champ de la TVA : {}",
                    euros_centimes(t.total_centimes)
                )),
                ("taxable", Some(bps)) if bps > 0 => {
                    let ttc = i128::from(t.total_centimes);
                    let diviseur = 10_000 + i128::from(bps);
                    let ht = ((ttc.abs() * 10_000 + diviseur / 2) / diviseur * ttc.signum()) as i64;
                    let taux = match bps % 100 {
                        0 => format!("{}", bps / 100),
                        r => format!("{},{r:02}", bps / 100),
                    };
                    Some(format!(
                        "TVA à {taux} % : {} sur {} hors taxes",
                        euros_centimes(t.total_centimes - ht),
                        euros_centimes(ht)
                    ))
                }
                _ => None,
            }
        })
        .collect()
}

/// Ce que la facture d'un organisme doit porter (F11).
#[derive(Debug, Clone, Default)]
pub struct ClientProfessionnel {
    pub siret: Option<String>,
    /// Référence de commande ou d'engagement donnée par le client.
    pub reference_commande: Option<String>,
    /// Organisme public : intérêts moratoires de la commande publique, et non le code de commerce.
    pub public: bool,
}

fn iban_par_quatre(iban: &str) -> String {
    let brut: Vec<char> = iban.chars().filter(|c| !c.is_whitespace()).collect();
    brut.chunks(4)
        .map(|g| g.iter().collect::<String>())
        .collect::<Vec<_>>()
        .join(" ")
}

/// PDF facture ou avoir avec lignes et soldes, à l'allure de l'établissement (logo, style, couleur).
pub fn render_facture_pdf(
    habillage: &Habillage,
    facture: &Facture,
    lignes: &[FactureLigne],
    encaisse_centimes: i64,
    mentions: &MentionsFacture,
) -> Vec<u8> {
    // Un avoir est une pièce aux montants négatifs : il ne doit pas s'intituler « Facture ».
    let piece = if mentions.avoir || facture.total_centimes < 0 { "Avoir" } else { "Facture" };
    let jour = |d: NaiveDate| d.format("%d/%m/%Y").to_string();
    let mut d = Document::habille(
        crate::pdf_commun::meta(&format!("{piece} {}", facture.numero), None),
        habillage,
    );
    d.titre(piece);
    d.paragraphe(&format!("Numéro : {}", facture.numero));
    if let Some(o) = &mentions.facture_origine {
        d.paragraphe(&format!("Avoir sur la facture : {o}"));
    }
    if let Some(e) = facture.emise_at {
        d.paragraphe(&format!(
            "Date d'émission : {}",
            jour(crate::repas_r0::heure_paris(e).date())
        ));
    }
    if let Some(s) = &mentions.siren {
        d.paragraphe(&format!("SIREN de l'émetteur : {s}"));
    }
    if let Some((debut, fin)) = mentions.periode {
        d.paragraphe(&format!("Prestations du {} au {}", jour(debut), jour(fin)));
    }
    if !mentions.destinataire.is_empty() {
        d.paragraphe(&format!("Destinataire : {}", mentions.destinataire));
    }
    if let Some(p) = &mentions.professionnel {
        if let Some(s) = &p.siret {
            d.paragraphe(&format!("SIRET du client : {s}"));
        }
        if let Some(r) = &p.reference_commande {
            d.paragraphe(&format!("Référence de commande : {r}"));
        }
    }
    if let Some(a) = &mentions.adresse {
        d.paragraphe(&format!("Adresse : {a}"));
    }
    d.paragraphe(&format!("Libellé : {}", facture.libelle));
    let etat = match facture.statut {
        FactureStatut::Brouillon => "Brouillon, sans valeur de facture",
        FactureStatut::Emise if mentions.avoir => "Émis",
        FactureStatut::Emise => "À régler",
        FactureStatut::Soldee if mentions.avoir => "Déduit",
        FactureStatut::Soldee => "Réglée",
    };
    if !mentions.original {
        d.paragraphe(&format!("État : {etat}"));
    }
    if let Some(a) = &facture.annee_scolaire {
        d.paragraphe(&format!("Année : {a}"));
    }
    d.sous_titre("Lignes");
    let mut t = Tableau::new(vec![
        Colonne::new("Libellé", 5.0, Align::Gauche),
        Colonne::new("Qté", 1.0, Align::Droite),
        Colonne::new("Prix unitaire", 2.0, Align::Droite),
        Colonne::new("Total", 2.0, Align::Droite),
    ]);
    for l in lignes {
        t.lignes.push(Ligne::new(vec![
            l.libelle.clone(),
            l.quantite.to_string(),
            euros_centimes(l.montant_unitaire_centimes),
            euros_centimes(l.total_centimes()),
        ]));
    }
    d.tableau(&t);
    d.espace(6.0);
    d.ligne_droite("Total", &euros_centimes(facture.total_centimes), true);
    for m in mentions_tva(&mentions.tva, facture.total_centimes) {
        d.paragraphe(&m);
    }
    if !mentions.avoir {
        let regle = encaisse_centimes.saturating_add(mentions.avoirs_imputes_centimes);
        if !mentions.original {
            d.ligne_droite("Encaissé", &euros_centimes(encaisse_centimes), false);
            if mentions.avoirs_imputes_centimes != 0 {
                d.ligne_droite(
                    "Avoirs déduits",
                    &euros_centimes(mentions.avoirs_imputes_centimes),
                    false,
                );
            }
            d.ligne_droite(
                "Reste à payer",
                &euros_centimes(reste_a_payer(facture.total_centimes, regle)),
                true,
            );
        }
        let a_regler = facture.statut == FactureStatut::Emise
            && reste_a_payer(facture.total_centimes, regle) > 0;
        if a_regler && mentions.preleve {
            d.sous_titre("Comment régler");
            d.paragraphe("Cette facture est réglée par prélèvement sur votre compte bancaire : n'envoyez ni chèque ni virement.");
        } else if a_regler && (mentions.ordre_cheque.is_some() || mentions.iban.is_some()) {
            d.sous_titre("Comment régler");
            if let Some(o) = &mentions.ordre_cheque {
                d.paragraphe(&format!("Chèque à l'ordre de : {o}"));
            }
            if let Some(i) = &mentions.iban {
                d.paragraphe(&format!("Virement sur l'IBAN : {}", iban_par_quatre(i)));
                d.paragraphe(&format!("Référence à rappeler : {}", facture.numero));
            }
        }
        if let Some(p) = &mentions.professionnel {
            d.sous_titre("En cas de retard de paiement");
            d.paragraphe(if p.public {
                "Intérêts moratoires au taux de la commande publique et indemnité forfaitaire de 40 € pour frais de \
                 recouvrement, dus de plein droit (code de la commande publique, art. L2192-13)."
            } else {
                "Pénalités au taux de trois fois le taux d'intérêt légal et indemnité forfaitaire de 40 € pour frais \
                 de recouvrement, sans rappel préalable (code de commerce, art. L441-10 et D441-5). Pas d'escompte \
                 pour paiement anticipé."
            });
        }
        if !mentions.echeances.is_empty() {
            d.sous_titre("Échéances");
            for (date, montant) in &mentions.echeances {
                d.paragraphe(&format!("{} : {}", jour(*date), euros_centimes(*montant)));
            }
        }
    }
    d.octets()
}

/// PDF quittance (reçu de paiement).
pub fn render_quittance_pdf(
    habillage: &Habillage,
    quittance: &Quittance,
    facture_numero: &str,
) -> Vec<u8> {
    let mut d = Document::habille(
        crate::pdf_commun::meta(&format!("Quittance {}", quittance.numero), None),
        habillage,
    );
    d.titre("Reçu de paiement");
    for ligne in [
        format!("Numéro de quittance : {}", quittance.numero),
        format!("Facture : {facture_numero}"),
        format!("Moyen : {}", quittance.moyen.as_str()),
        format!(
            "Émise le : {}",
            crate::repas_r0::heure_paris(quittance.emise_at).format("%d/%m/%Y à %H:%M")
        ),
    ] {
        d.paragraphe(&ligne);
    }
    d.espace(8.0);
    d.ligne_droite(
        "Montant reçu",
        &euros_centimes(quittance.montant_centimes),
        true,
    );
    d.octets()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facturation::MoyenPaiement;
    use chrono::Utc;
    use uuid::Uuid;

    fn tva(regime: &str, taux_bps: Option<i32>, total_centimes: i64) -> TotalTva {
        TotalTva { regime: regime.into(), taux_bps, total_centimes }
    }

    #[test]
    fn mentions_de_tva_selon_les_regimes() {
        let seule = mentions_tva(&[tva("exonere_261_4_4", None, 5000)], 5000);
        assert_eq!(seule.len(), 1);
        assert!(seule[0].starts_with("TVA non applicable"), "{}", seule[0]);
        let melange = mentions_tva(&[tva("exonere_261_4_4", None, 5000), tva("taxable", Some(2000), 1200)], 6200);
        assert!(melange[0].ends_with("50,00 EUR"), "{}", melange[0]);
        assert_eq!(melange[1], "TVA à 20 % : 2,00 EUR sur 10,00 EUR hors taxes");
        // Un avoir : mêmes mentions, montants négatifs.
        let avoir = mentions_tva(&[tva("taxable", Some(550), -10550)], -10550);
        assert_eq!(avoir[0], "TVA à 5,50 % : -5,50 EUR sur -100,00 EUR hors taxes");
        assert!(mentions_tva(&[], 100).is_empty());
    }

    #[test]
    fn facture_pdf_commence_par_header() {
        let f = Facture {
            id: Uuid::new_v4(),
            etablissement_id: Uuid::new_v4(),
            foyer_id: Uuid::new_v4(),
            numero: "F-PDF-1".into(),
            libelle: "Cantine octobre".into(),
            statut: FactureStatut::Emise,
            total_centimes: 7000,
            nature: None,
            annee_scolaire: None,
            created_by_user_id: None,
            created_at: Utc::now(),
            emise_at: Some(Utc::now()),
            soldee_at: None,
        };
        let lignes = vec![FactureLigne {
            id: Uuid::new_v4(),
            etablissement_id: f.etablissement_id,
            facture_id: f.id,
            eleve_id: None,
            libelle: "Cantine".into(),
            quantite: 20,
            montant_unitaire_centimes: 450,
        }];
        let pdf = render_facture_pdf(&Habillage::simple("Collège Test"), &f, &lignes, 0, &MentionsFacture::default());
        assert!(pdf.starts_with(b"%PDF-1.4"));
        let s = String::from_utf8_lossy(&pdf);
        assert!(s.contains("F-PDF-1"));
        assert!(s.contains("%%EOF"));
    }

    #[test]
    fn facture_dit_comment_regler_seulement_si_les_reglages_sont_remplis() {
        use ent_pdf::releve::texte;
        let f = Facture {
            id: Uuid::new_v4(),
            etablissement_id: Uuid::new_v4(),
            foyer_id: Uuid::new_v4(),
            numero: "F-R-1".into(),
            libelle: "Cantine".into(),
            statut: FactureStatut::Emise,
            total_centimes: 9000,
            nature: None,
            annee_scolaire: None,
            created_by_user_id: None,
            created_at: Utc::now(),
            emise_at: None,
            soldee_at: None,
        };
        let habillage = Habillage::simple("Collège Test");
        let pdf = |m: &MentionsFacture| texte(&render_facture_pdf(&habillage, &f, &[], 0, m));
        let t = pdf(&MentionsFacture::default());
        assert!(!t.contains("Comment régler") && !t.contains("IBAN"), "{t}");
        let t = pdf(&MentionsFacture {
            ordre_cheque: Some("OGEC Test".into()),
            iban: Some("FR7630006000011234567890189".into()),
            ..Default::default()
        });
        assert!(t.contains("OGEC Test"), "{t}");
        assert!(t.contains("FR76 3000 6000 0112 3456 7890 189"), "{t}");
        // Compte prélevé : donner l'IBAN ferait payer deux fois.
        let t = pdf(&MentionsFacture {
            ordre_cheque: Some("OGEC Test".into()),
            iban: Some("FR7630006000011234567890189".into()),
            preleve: true,
            ..Default::default()
        });
        assert!(t.contains("prélèvement") && !t.contains("OGEC Test") && !t.contains("FR76"), "{t}");
    }

    #[test]
    fn facture_d_un_professionnel_porte_ses_mentions() {
        use ent_pdf::releve::texte;
        let f = Facture {
            id: Uuid::new_v4(),
            etablissement_id: Uuid::new_v4(),
            foyer_id: Uuid::new_v4(),
            numero: "F-P-1".into(),
            libelle: "Prestation".into(),
            statut: FactureStatut::Emise,
            total_centimes: 9000,
            nature: None,
            annee_scolaire: None,
            created_by_user_id: None,
            created_at: Utc::now(),
            emise_at: None,
            soldee_at: None,
        };
        let m = MentionsFacture {
            professionnel: Some(ClientProfessionnel {
                siret: Some("73282932000074".into()),
                reference_commande: Some("BC-2030-17".into()),
                public: false,
            }),
            ..Default::default()
        };
        let t = texte(&render_facture_pdf(&Habillage::simple("Collège Test"), &f, &[], 0, &m));
        for attendu in ["73282932000074", "BC-2030-17", "40", "L441-10"] {
            assert!(t.contains(attendu), "{attendu} : {t}");
        }
    }

    #[test]
    fn quittance_pdf_ok() {
        let q = Quittance {
            id: Uuid::new_v4(),
            etablissement_id: Uuid::new_v4(),
            foyer_id: Uuid::new_v4(),
            facture_id: Uuid::new_v4(),
            encaissement_id: Uuid::new_v4(),
            numero: "Q-F-1-01".into(),
            montant_centimes: 3500,
            moyen: MoyenPaiement::Cheque,
            emise_at: Utc::now(),
            created_by_user_id: None,
        };
        let pdf = render_quittance_pdf(&Habillage::simple("Collège Test"), &q, "F-1");
        assert!(pdf.starts_with(b"%PDF-1.4"));
        assert!(String::from_utf8_lossy(&pdf).contains("Q-F-1-01"));
    }

    #[test]
    fn facture_accents_lisibles() {
        use ent_pdf::releve::{texte, verifier_structure};
        let f = Facture {
            id: Uuid::new_v4(),
            etablissement_id: Uuid::new_v4(),
            foyer_id: Uuid::new_v4(),
            numero: "F-É-1".into(),
            libelle: "Cantine — octobre, élèves demi-pensionnaires".into(),
            statut: FactureStatut::Emise,
            total_centimes: 9000,
            nature: Some("Restauration".into()),
            annee_scolaire: Some("2026-2027".into()),
            created_by_user_id: None,
            created_at: Utc::now(),
            emise_at: None,
            soldee_at: None,
        };
        let lignes = vec![FactureLigne {
            id: Uuid::new_v4(),
            etablissement_id: f.etablissement_id,
            facture_id: f.id,
            eleve_id: None,
            libelle: "Déjeuner « élève » — Hélène".into(),
            quantite: 20,
            montant_unitaire_centimes: 450,
        }];
        let pdf = render_facture_pdf(
            &Habillage::simple("Collège Test"),
            &f,
            &lignes,
            3000,
            &MentionsFacture {
                destinataire: "Hélène Martin".into(),
                avoirs_imputes_centimes: 6000,
                ..Default::default()
            },
        );
        verifier_structure(&pdf);
        let t = texte(&pdf);
        assert!(t.contains("Numéro : F-É-1"), "{t}");
        assert!(t.contains("Déjeuner « élève » — Hélène"));
        assert!(
            t.contains("Reste à payer") && t.contains("0,00 EUR") && t.contains("Avoirs déduits"),
            "{t}"
        );
        assert!(t.contains("Destinataire : Hélène Martin"), "{t}");
        assert!(t.contains("Année : 2026-2027"));
        let q = Quittance {
            id: Uuid::new_v4(),
            etablissement_id: f.etablissement_id,
            foyer_id: f.foyer_id,
            facture_id: f.id,
            encaissement_id: Uuid::new_v4(),
            numero: "Q-É-1".into(),
            montant_centimes: 3000,
            moyen: MoyenPaiement::Cheque,
            emise_at: Utc::now(),
            created_by_user_id: None,
        };
        let tq = texte(&render_quittance_pdf(&Habillage::simple("Collège Test"), &q, "F-É-1"));
        assert!(
            tq.contains("Reçu de paiement") && tq.contains("Émise le"),
            "{tq}"
        );
    }
}
