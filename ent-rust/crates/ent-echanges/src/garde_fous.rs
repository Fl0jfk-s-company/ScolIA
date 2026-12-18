//! Réception et garde-fous d'identité du fichier (§6.3, R-X5, R-X6).
//!
//! Fonction pure : aucune lecture du contenu n'est faite ici, seulement de l'identification
//! (`Identification`, produite par `Lecteur::identifier`) comparée au contexte de
//! l'établissement. Un refus d'UAI est définitif : le contenu n'est ni lu ni conservé.

use chrono::NaiveDate;
use sha2::{Digest, Sha256};

use crate::catalogue::ConnecteurDecl;

/// Ce que le lecteur a pu établir de l'en-tête du fichier.
#[derive(Debug, Clone, Default)]
pub struct Identification {
    pub version: Option<String>,
    pub uai: Option<String>,
    /// Année scolaire, par son millésime de début (2026 pour 2026-2027).
    pub annee: Option<i32>,
    pub date_extraction: Option<NaiveDate>,
}

/// Ce que la plateforme sait de l'établissement et de ses lots précédents.
#[derive(Debug, Clone)]
pub struct ContexteEtablissement {
    /// UAI des sites de l'établissement (un tenant peut en porter plusieurs).
    pub uai_sites: Vec<String>,
    /// Année visée par l'import (millésime de début).
    pub annee_visee: i32,
    /// L'utilisateur a choisi explicitement de préparer une autre année.
    pub annee_autre_autorisee: bool,
    /// Date d'extraction du dernier lot **appliqué** du même connecteur.
    pub derniere_extraction_appliquee: Option<NaiveDate>,
    /// Empreintes déjà reçues pour ce connecteur, avec la date de réception.
    pub empreintes_connues: Vec<(String, NaiveDate)>,
}

/// Motif de refus ou d'avertissement, rédigé pour l'écran (jamais de valeur personnelle).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Motif {
    FichierTropGros {
        taille: u64,
        max: u64,
    },
    VersionNonDeclaree {
        version: String,
    },
    VersionInconnue,
    UaiAbsente,
    UaiMalFormee,
    /// Le fichier concerne un autre établissement.
    UaiEtrangere {
        uai_fichier: String,
    },
    AnneeAbsente,
    AnneeDifferente {
        fichier: i32,
        visee: i32,
    },
    /// Plus ancien que le dernier lot appliqué : l'appliquer remettrait d'anciennes valeurs.
    FichierPlusAncien {
        extraction: NaiveDate,
        derniere: NaiveDate,
    },
    /// Même fichier déjà reçu (on peut le réanalyser, pas l'appliquer deux fois).
    DejaRecu {
        le: NaiveDate,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// Le fichier peut être lu.
    Accepte { avertissements: Vec<Motif> },
    /// Refus définitif : rien n'est lu, rien n'est conservé au-delà de la quarantaine.
    Refuse { motifs: Vec<Motif> },
    /// Bloquant mais levable par une confirmation renforcée (★).
    BloqueLevable {
        motifs: Vec<Motif>,
        avertissements: Vec<Motif>,
    },
}

/// Empreinte SHA-256 du fichier brut, en hexadécimal minuscule.
pub fn empreinte_sha256(octets: &[u8]) -> String {
    let h = Sha256::digest(octets);
    h.iter().map(|b| format!("{b:02x}")).collect()
}

/// UAI : sept chiffres suivis d'une lettre. Le contrôle de la lettre est **NV** (§2.2 point 9) :
/// on ne vérifie que la forme.
pub fn uai_bien_formee(uai: &str) -> bool {
    let b = uai.as_bytes();
    b.len() == 8 && b[..7].iter().all(u8::is_ascii_digit) && b[7].is_ascii_alphabetic()
}

fn normaliser_uai(uai: &str) -> String {
    uai.trim().to_ascii_uppercase()
}

/// Applique les garde-fous bloquants au fichier identifié.
pub fn evaluer_fichier(
    decl: &ConnecteurDecl,
    taille: u64,
    empreinte: &str,
    id: &Identification,
    ctx: &ContexteEtablissement,
) -> Verdict {
    let mut refus = Vec::new();
    let mut levables = Vec::new();
    let mut avertissements = Vec::new();

    if taille > decl.taille_max {
        refus.push(Motif::FichierTropGros {
            taille,
            max: decl.taille_max,
        });
    }

    match id.version.as_deref() {
        None => refus.push(Motif::VersionInconnue),
        Some(v) if !decl.comprend_version(v) => refus.push(Motif::VersionNonDeclaree {
            version: v.to_string(),
        }),
        Some(_) => {}
    }

    match id.uai.as_deref().map(normaliser_uai) {
        None if decl.uai_obligatoire => refus.push(Motif::UaiAbsente),
        None => {}
        Some(u) if !uai_bien_formee(&u) => refus.push(Motif::UaiMalFormee),
        Some(u) if !ctx.uai_sites.iter().any(|s| normaliser_uai(s) == u) => {
            refus.push(Motif::UaiEtrangere { uai_fichier: u })
        }
        Some(_) => {}
    }

    match id.annee {
        None if decl.annee_obligatoire => refus.push(Motif::AnneeAbsente),
        Some(a) if a != ctx.annee_visee => {
            let m = Motif::AnneeDifferente {
                fichier: a,
                visee: ctx.annee_visee,
            };
            if ctx.annee_autre_autorisee {
                avertissements.push(m);
            } else {
                refus.push(m);
            }
        }
        _ => {}
    }

    if let (Some(e), Some(d)) = (id.date_extraction, ctx.derniere_extraction_appliquee) {
        if e < d {
            levables.push(Motif::FichierPlusAncien {
                extraction: e,
                derniere: d,
            });
        }
    }

    if let Some((_, le)) = ctx.empreintes_connues.iter().find(|(h, _)| h == empreinte) {
        avertissements.push(Motif::DejaRecu { le: *le });
    }

    if !refus.is_empty() {
        refus.extend(levables);
        Verdict::Refuse { motifs: refus }
    } else if !levables.is_empty() {
        Verdict::BloqueLevable {
            motifs: levables,
            avertissements,
        }
    } else {
        Verdict::Accepte { avertissements }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalogue::{Canal, Famille, ProfilEtab, Sens, StatutConnecteur};

    fn decl() -> ConnecteurDecl {
        ConnecteurDecl {
            code: "siecle.bee.eleves",
            famille: Famille::Siecle,
            sens: Sens::Entrant,
            versions: &["2026"],
            profils: &[ProfilEtab::PriveContrat2d],
            canaux: &[Canal::DepotManuel],
            uai_obligatoire: true,
            annee_obligatoire: true,
            taille_max: 1000,
            statut: StatutConnecteur::Experimental,
        }
    }

    fn d(j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 9, j).unwrap()
    }

    fn ctx() -> ContexteEtablissement {
        ContexteEtablissement {
            uai_sites: vec!["0761234A".into()],
            annee_visee: 2026,
            annee_autre_autorisee: false,
            derniere_extraction_appliquee: Some(d(12)),
            empreintes_connues: vec![],
        }
    }

    fn bon() -> Identification {
        Identification {
            version: Some("2026".into()),
            uai: Some("0761234a".into()),
            annee: Some(2026),
            date_extraction: Some(d(20)),
        }
    }

    #[test]
    fn fichier_conforme_accepte() {
        assert_eq!(
            evaluer_fichier(&decl(), 10, "h", &bon(), &ctx()),
            Verdict::Accepte {
                avertissements: vec![]
            }
        );
    }

    #[test]
    fn uai_d_un_autre_etablissement_refusee() {
        let mut i = bon();
        i.uai = Some("0769999Z".into());
        match evaluer_fichier(&decl(), 10, "h", &i, &ctx()) {
            Verdict::Refuse { motifs } => {
                assert_eq!(
                    motifs,
                    vec![Motif::UaiEtrangere {
                        uai_fichier: "0769999Z".into()
                    }]
                )
            }
            v => panic!("{v:?}"),
        }
    }

    #[test]
    fn uai_absente_ou_mal_formee() {
        let mut i = bon();
        i.uai = None;
        assert!(matches!(evaluer_fichier(&decl(), 1, "h", &i, &ctx()),
            Verdict::Refuse { motifs } if motifs == vec![Motif::UaiAbsente]));
        i.uai = Some("12345".into());
        assert!(matches!(evaluer_fichier(&decl(), 1, "h", &i, &ctx()),
            Verdict::Refuse { motifs } if motifs == vec![Motif::UaiMalFormee]));
    }

    #[test]
    fn version_non_declaree_ou_inconnue_refusee() {
        let mut i = bon();
        i.version = Some("2019".into());
        assert!(matches!(evaluer_fichier(&decl(), 1, "h", &i, &ctx()),
            Verdict::Refuse { motifs } if motifs == vec![Motif::VersionNonDeclaree { version: "2019".into() }]));
        i.version = None;
        assert!(matches!(evaluer_fichier(&decl(), 1, "h", &i, &ctx()),
            Verdict::Refuse { motifs } if motifs == vec![Motif::VersionInconnue]));
    }

    #[test]
    fn annee_differente_refusee_sauf_choix_explicite() {
        let mut i = bon();
        i.annee = Some(2025);
        assert!(matches!(
            evaluer_fichier(&decl(), 1, "h", &i, &ctx()),
            Verdict::Refuse { .. }
        ));
        let mut c = ctx();
        c.annee_autre_autorisee = true;
        assert!(matches!(evaluer_fichier(&decl(), 1, "h", &i, &c),
            Verdict::Accepte { avertissements } if avertissements.len() == 1));
    }

    #[test]
    fn fichier_plus_ancien_bloque_mais_levable() {
        let mut i = bon();
        i.date_extraction = Some(d(1));
        assert!(matches!(evaluer_fichier(&decl(), 1, "h", &i, &ctx()),
            Verdict::BloqueLevable { motifs, .. } if motifs.len() == 1));
    }

    #[test]
    fn un_refus_l_emporte_sur_un_blocage_levable() {
        let mut i = bon();
        i.date_extraction = Some(d(1));
        i.uai = Some("0769999Z".into());
        assert!(matches!(evaluer_fichier(&decl(), 1, "h", &i, &ctx()),
            Verdict::Refuse { motifs } if motifs.len() == 2));
    }

    #[test]
    fn fichier_trop_gros_refuse() {
        assert!(matches!(
            evaluer_fichier(&decl(), 1001, "h", &bon(), &ctx()),
            Verdict::Refuse { .. }
        ));
    }

    #[test]
    fn meme_fichier_signale_pas_refuse() {
        let mut c = ctx();
        c.empreintes_connues = vec![("h".into(), d(3))];
        assert_eq!(
            evaluer_fichier(&decl(), 1, "h", &bon(), &c),
            Verdict::Accepte {
                avertissements: vec![Motif::DejaRecu { le: d(3) }]
            }
        );
    }

    #[test]
    fn empreinte_connue() {
        assert_eq!(
            empreinte_sha256(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
