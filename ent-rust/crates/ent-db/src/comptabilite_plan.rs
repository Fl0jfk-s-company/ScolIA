//! Socle 48, lot CG1 : plan de comptes livré (ANC 2018-06, associations — OGEC) et schémas comptables par défaut
//! (`48_COMPTABILITE.md` §9.2, D-048 : plan unique, schémas fixes livrés et versionnés par ScolIA).
//!
//! **À valider par l'expert-comptable** (§9.2, §35.15) avant toute remise réelle : les numéros ci-dessous suivent les comptes déjà
//! employés par l'export du socle 24 (411000, 512000, 511200, 530000, 706000, 709000, 627000). Aucun numéro de compte n'est codé
//! hors de ce fichier (R-CG6) : le service lit le plan de l'entité.

/// (numéro, libellé). Les comptes collectifs de tiers sont désignés par `est_collectif`.
pub(crate) const PLAN_ANC: &[(&str, &str)] = &[
    ("101000", "Fonds associatifs sans droit de reprise"),
    ("102000", "Fonds associatifs avec droit de reprise"),
    ("110000", "Report à nouveau (solde créditeur)"),
    ("119000", "Report à nouveau (solde débiteur)"),
    ("120000", "Résultat de l'exercice (excédent)"),
    ("129000", "Résultat de l'exercice (déficit)"),
    ("131000", "Subventions d'investissement"),
    (
        "139000",
        "Subventions d'investissement inscrites au compte de résultat",
    ),
    ("194000", "Fonds dédiés sur subventions de fonctionnement"),
    ("164000", "Emprunts auprès des établissements de crédit"),
    ("205000", "Logiciels"),
    ("213000", "Constructions"),
    ("215000", "Installations techniques, matériel et outillage"),
    ("218300", "Matériel de bureau et informatique"),
    ("218400", "Mobilier"),
    ("231000", "Immobilisations corporelles en cours"),
    ("280500", "Amortissements des logiciels"),
    ("281300", "Amortissements des constructions"),
    (
        "281500",
        "Amortissements des installations techniques, matériel et outillage",
    ),
    (
        "281830",
        "Amortissements du matériel de bureau et informatique",
    ),
    ("281840", "Amortissements du mobilier"),
    ("401000", "Fournisseurs"),
    ("404000", "Fournisseurs d'immobilisations"),
    ("408100", "Fournisseurs, factures non parvenues"),
    ("409000", "Fournisseurs débiteurs"),
    ("411000", "Usagers et familles (comptes payeurs)"),
    ("416000", "Usagers et familles douteux ou litigieux"),
    ("418000", "Produits non encore facturés"),
    ("419000", "Familles créditrices : avances et acomptes reçus"),
    ("421000", "Personnel, rémunérations dues"),
    ("425000", "Personnel, avances et acomptes"),
    ("427000", "Personnel, oppositions"),
    ("428200", "Personnel, dettes de congés payés (À CONFIRMER)"),
    ("431000", "Sécurité sociale"),
    ("437000", "Autres organismes sociaux"),
    (
        "438200",
        "Organismes sociaux, charges sur congés payés (À CONFIRMER)",
    ),
    (
        "441000",
        "État et organismes financeurs, subventions à recevoir",
    ),
    ("441700", "Organismes financeurs, aides affectées"),
    ("442100", "État, prélèvement à la source (À CONFIRMER)"),
    ("445660", "TVA déductible sur autres biens et services"),
    ("445620", "TVA déductible sur immobilisations"),
    ("447100", "Taxe sur les salaires"),
    ("467000", "Autres comptes débiteurs ou créditeurs"),
    ("486000", "Charges constatées d'avance"),
    ("487000", "Produits constatés d'avance"),
    ("511200", "Chèques à encaisser"),
    ("512000", "Banque"),
    ("512100", "Banque, compte d'épargne"),
    ("530000", "Caisse"),
    ("543000", "Régie d'avances"),
    ("580000", "Virements internes"),
    (
        "601000",
        "Achats de matières et fournitures (fournitures scolaires)",
    ),
    ("602000", "Achats stockés, autres approvisionnements"),
    ("606100", "Fournitures non stockables (énergie, eau)"),
    ("606300", "Fournitures d'entretien et de petit équipement"),
    ("606400", "Fournitures administratives"),
    ("606800", "Autres matières et fournitures"),
    ("607000", "Achats de marchandises (restauration)"),
    ("611000", "Sous-traitance générale"),
    ("613200", "Locations immobilières"),
    ("613500", "Locations mobilières"),
    ("615000", "Entretien et réparations"),
    ("616000", "Primes d'assurance"),
    ("618000", "Divers (documentation, colloques)"),
    ("622600", "Honoraires"),
    ("623000", "Publicité, publications"),
    ("624100", "Transports de biens"),
    ("624800", "Transports collectifs (sorties et voyages)"),
    ("625100", "Voyages et déplacements"),
    ("625600", "Missions"),
    ("626000", "Frais postaux et de télécommunications"),
    ("627000", "Services bancaires et assimilés"),
    ("628100", "Cotisations"),
    ("631000", "Taxe sur les salaires"),
    ("633100", "Versement mobilité"),
    ("633200", "Allocation logement (FNAL)"),
    (
        "633300",
        "Participation à la formation professionnelle continue",
    ),
    ("635100", "Impôts directs (taxes foncières)"),
    ("641000", "Rémunérations du personnel"),
    ("641200", "Congés payés, charges de personnel (À CONFIRMER)"),
    ("645000", "Charges de sécurité sociale et de prévoyance"),
    ("645100", "Charges sociales sur congés payés (À CONFIRMER)"),
    ("647000", "Autres charges sociales"),
    ("654000", "Pertes sur créances irrécouvrables"),
    ("658000", "Charges diverses de gestion courante"),
    ("661000", "Charges d'intérêts"),
    (
        "671000",
        "Charges exceptionnelles sur opérations de gestion",
    ),
    ("681100", "Dotations aux amortissements des immobilisations"),
    ("689000", "Engagements à réaliser sur ressources affectées"),
    (
        "706000",
        "Prestations de services (contributions des familles)",
    ),
    ("706100", "Contributions des familles"),
    ("706200", "Demi-pension et restauration"),
    ("706300", "Internat"),
    ("706400", "Séjours et voyages scolaires"),
    ("706500", "Activités périscolaires"),
    ("708000", "Produits des activités annexes"),
    ("709000", "Rabais, remises et ristournes accordés"),
    ("740000", "Subventions d'exploitation"),
    ("741000", "Forfait d'externat et participations publiques"),
    ("754000", "Collectes et dons"),
    ("756000", "Cotisations"),
    ("758000", "Produits divers de gestion courante"),
    ("761000", "Produits de participations"),
    ("762000", "Produits des autres immobilisations financières"),
    (
        "767000",
        "Produits nets sur cessions de valeurs mobilières de placement",
    ),
    ("771000", "Produits exceptionnels sur opérations de gestion"),
    (
        "777000",
        "Quote-part des subventions d'investissement virée au résultat",
    ),
    ("781000", "Reprises sur amortissements et provisions"),
    (
        "789000",
        "Report des ressources non utilisées des exercices antérieurs",
    ),
];

/// Un compte est collectif de tiers s'il porte le solde d'un tiers identifié (lettrage, balance âgée).
pub(crate) fn est_collectif(numero: &str) -> bool {
    ["401", "411", "416", "419", "421", "425", "441", "467"]
        .iter()
        .any(|p| numero.starts_with(p))
}

/// Compte sensible : fonds propres (classe 1) et comptes de personnel (double validation de la saisie manuelle, §9.4).
pub(crate) fn est_sensible(numero: &str) -> bool {
    numero.starts_with('1')
        || ["421", "425", "427", "431", "437"]
            .iter()
            .any(|p| numero.starts_with(p))
}

/// Journaux livrés : (code, libellé, type).
pub(crate) const JOURNAUX: &[(&str, &str, &str)] = &[
    ("VT", "Ventes (facturation des familles)", "ventes"),
    ("HA", "Achats", "achats"),
    ("BQ1", "Banque principale", "banque"),
    ("CA", "Caisse", "caisse"),
    ("OD", "Opérations diverses", "od"),
    ("PA", "Paie", "paie"),
    ("AN", "À-nouveaux", "a_nouveaux"),
];

pub(crate) enum Source {
    /// Compte du plan, figé par le schéma.
    Fixe(&'static str),
    /// Compte fourni par le fait (article, catégorie d'achat).
    Fait,
    /// Compte collectif du tiers de la ligne.
    Tiers,
}

pub(crate) struct LigneSchema {
    pub role: &'static str,
    pub sens: char,
    pub source: Source,
    pub optionnel: bool,
}

pub(crate) struct SchemaDef {
    pub type_fait: &'static str,
    pub libelle: &'static str,
    pub journal_type: &'static str,
    pub lignes: &'static [LigneSchema],
}

const fn l(role: &'static str, sens: char, source: Source, optionnel: bool) -> LigneSchema {
    LigneSchema {
        role,
        sens,
        source,
        optionnel,
    }
}

/// Schémas par défaut (§9.2). Un fait fournit des montants par rôle ; la somme des débits égale celle des crédits ou le fait est
/// refusé (aucune écriture déséquilibrée n'est jamais produite).
pub(crate) const SCHEMAS: &[SchemaDef] = &[
    SchemaDef {
        type_fait: "facture_famille",
        libelle: "Facture aux familles",
        journal_type: "ventes",
        lignes: &[
            l("ttc", 'D', Source::Tiers, false),
            l("reduction", 'D', Source::Fixe("709000"), true),
            l("produit", 'C', Source::Fait, false),
        ],
    },
    SchemaDef {
        type_fait: "avoir_famille",
        libelle: "Avoir aux familles",
        journal_type: "ventes",
        lignes: &[
            l("ttc", 'C', Source::Tiers, false),
            l("reduction", 'C', Source::Fixe("709000"), true),
            l("produit", 'D', Source::Fait, false),
        ],
    },
    SchemaDef {
        type_fait: "encaissement_cheque",
        libelle: "Encaissement d'un chèque",
        journal_type: "banque",
        lignes: &[
            l("montant", 'D', Source::Fixe("511200"), false),
            l("montant", 'C', Source::Tiers, false),
        ],
    },
    SchemaDef {
        type_fait: "remise_cheques",
        libelle: "Remise de chèques en banque",
        journal_type: "banque",
        lignes: &[
            l("montant", 'D', Source::Fixe("512000"), false),
            l("montant", 'C', Source::Fixe("511200"), false),
        ],
    },
    SchemaDef {
        type_fait: "encaissement_especes",
        libelle: "Encaissement d'espèces",
        journal_type: "caisse",
        lignes: &[
            l("montant", 'D', Source::Fixe("530000"), false),
            l("montant", 'C', Source::Tiers, false),
        ],
    },
    SchemaDef {
        type_fait: "encaissement_banque",
        libelle: "Prélèvement exécuté, virement ou paiement par carte reçu",
        journal_type: "banque",
        lignes: &[
            l("montant", 'D', Source::Fixe("512000"), false),
            l("montant", 'C', Source::Tiers, false),
        ],
    },
    SchemaDef {
        type_fait: "rejet_prelevement",
        libelle: "Rejet de prélèvement",
        journal_type: "banque",
        lignes: &[
            l("montant", 'D', Source::Tiers, false),
            l("frais", 'D', Source::Fixe("627000"), true),
            l("montant", 'C', Source::Fixe("512000"), false),
            l("frais", 'C', Source::Fixe("512000"), true),
        ],
    },
    SchemaDef {
        type_fait: "remboursement_famille",
        libelle: "Remboursement à une famille",
        journal_type: "banque",
        lignes: &[
            l("montant", 'D', Source::Tiers, false),
            l("montant", 'C', Source::Fixe("512000"), false),
        ],
    },
    SchemaDef {
        type_fait: "facture_fournisseur_charge",
        libelle: "Facture fournisseur (charge)",
        journal_type: "achats",
        lignes: &[
            l("ht", 'D', Source::Fait, false),
            l("tva", 'D', Source::Fixe("445660"), true),
            l("ttc", 'C', Source::Tiers, false),
        ],
    },
    SchemaDef {
        type_fait: "facture_fournisseur_immobilisation",
        libelle: "Facture fournisseur (immobilisation)",
        journal_type: "achats",
        lignes: &[
            l("ht", 'D', Source::Fait, false),
            l("tva", 'D', Source::Fixe("445620"), true),
            l("ttc", 'C', Source::Fixe("404000"), false),
        ],
    },
    SchemaDef {
        type_fait: "paiement_fournisseur",
        libelle: "Paiement d'un fournisseur",
        journal_type: "banque",
        lignes: &[
            l("montant", 'D', Source::Tiers, false),
            l("montant", 'C', Source::Fixe("512000"), false),
        ],
    },
    SchemaDef {
        type_fait: "note_frais",
        libelle: "Note de frais d'un agent (charge à rembourser)",
        journal_type: "achats",
        lignes: &[
            l("ht", 'D', Source::Fait, false),
            l("tva", 'D', Source::Fixe("445660"), true),
            l("ttc", 'C', Source::Tiers, false),
        ],
    },
    SchemaDef {
        type_fait: "reglement_note_frais",
        libelle: "Remboursement d'une note de frais",
        journal_type: "banque",
        lignes: &[
            l("montant", 'D', Source::Tiers, false),
            l("montant", 'C', Source::Fixe("512000"), false),
        ],
    },
    SchemaDef {
        type_fait: "facture_non_parvenue",
        libelle: "Réception sans facture à la clôture",
        journal_type: "od",
        lignes: &[
            l("montant", 'D', Source::Fait, false),
            l("montant", 'C', Source::Fixe("408100"), false),
        ],
    },
    SchemaDef {
        type_fait: "dotation_amortissement",
        libelle: "Dotation aux amortissements",
        journal_type: "od",
        lignes: &[
            l("montant", 'D', Source::Fixe("681100"), false),
            l("montant", 'C', Source::Fait, false),
        ],
    },
    SchemaDef {
        type_fait: "subvention_investissement_recue",
        libelle: "Subvention d'investissement reçue",
        journal_type: "banque",
        lignes: &[
            l("montant", 'D', Source::Fixe("512000"), false),
            l("montant", 'C', Source::Fixe("131000"), false),
        ],
    },
    SchemaDef {
        type_fait: "quote_part_subvention",
        libelle: "Quote-part de subvention virée au résultat",
        journal_type: "od",
        lignes: &[
            l("montant", 'D', Source::Fixe("139000"), false),
            l("montant", 'C', Source::Fixe("777000"), false),
        ],
    },
    SchemaDef {
        type_fait: "frais_bancaires",
        libelle: "Frais bancaires",
        journal_type: "banque",
        lignes: &[
            l("montant", 'D', Source::Fixe("627000"), false),
            l("montant", 'C', Source::Fixe("512000"), false),
        ],
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn plan_sans_doublon_et_numeros_valides() {
        let mut vus = HashSet::new();
        for (n, lib) in PLAN_ANC {
            assert!(vus.insert(*n), "doublon {n}");
            assert!(
                n.len() >= 3 && n.chars().all(|c| c.is_ascii_digit()) && !n.starts_with('0'),
                "{n}"
            );
            assert!(!lib.trim().is_empty());
        }
    }

    #[test]
    fn schemas_ne_citent_que_des_comptes_du_plan() {
        let plan: HashSet<&str> = PLAN_ANC.iter().map(|(n, _)| *n).collect();
        let mut types = HashSet::new();
        for s in SCHEMAS {
            assert!(
                types.insert(s.type_fait),
                "type de fait en double {}",
                s.type_fait
            );
            assert!(
                JOURNAUX.iter().any(|(_, _, t)| *t == s.journal_type),
                "{}",
                s.type_fait
            );
            let d = s.lignes.iter().filter(|x| x.sens == 'D').count();
            let c = s.lignes.iter().filter(|x| x.sens == 'C').count();
            assert!(
                d >= 1 && c >= 1,
                "{} : au moins un débit et un crédit",
                s.type_fait
            );
            for lg in s.lignes {
                if let Source::Fixe(n) = lg.source {
                    assert!(plan.contains(n), "{} cite {n}, absent du plan", s.type_fait);
                    assert!(
                        !est_collectif(n),
                        "{} : un collectif porte un tiers",
                        s.type_fait
                    );
                }
            }
        }
    }

    #[test]
    fn collectifs_et_sensibles() {
        assert!(est_collectif("411000") && est_collectif("401000") && !est_collectif("512000"));
        assert!(
            !est_collectif("404000"),
            "404 reste un compte fixe du schéma d'immobilisation (D-048 : pas de tiers)"
        );
        assert!(est_sensible("101000") && est_sensible("421000") && !est_sensible("706000"));
    }
}
