//! Assemblage d'une DSN à partir des dossiers et des bulletins validés. Pur : rien n'est lu ni écrit ici. Tout ce qui manque est
//! rendu en une seule liste, par salarié, avec l'endroit où le saisir ; aucune valeur n'est devinée.

use crate::adaptateur::{adapter_bulletin, CodesBases, Correspondance, Part};
use crate::codes::{bases_de, Famille, CODES_PROPOSES};
use crate::date::Date;
use crate::signalement::{Evenement, Signalement};
use crate::types::*;
use ent_paie::types::Bulletin;
use std::collections::{BTreeMap, BTreeSet};

pub const ECRAN_EMPLOYEUR: &str = "Paie > DSN > Employeur et organismes";
pub const ECRAN_SALARIE: &str = "Paie > DSN > Données des salariés";
pub const ECRAN_CODES: &str = "Paie > DSN > Codes de cotisation complémentaires";

/// Une donnée absente ou inutilisable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manque {
    /// Nom du salarié, ou « Employeur ».
    pub qui: String,
    pub quoi: String,
    pub ou: String,
}

/// Saisies au niveau de l'employeur ; une chaîne vide vaut « non saisi ».
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Employeur {
    pub raison_sociale: String,
    pub siret: String,
    pub idcc: String,
    pub emetteur_siret: String,
    pub emetteur_raison_sociale: String,
    pub voie: String,
    pub code_postal: String,
    pub localite: String,
    pub contact_civilite: String,
    pub contact_nom: String,
    pub contact_courriel: String,
    pub siege_nic: String,
    pub code_apen: String,
    pub champ_declaration: String,
    pub pas_type_taux: String,
    pub regime_maladie: String,
    pub regime_vieillesse: String,
    /// Famille (`urssaf`, `retraite`…) → identifiant de l'organisme.
    pub organismes: BTreeMap<String, String>,
    /// Codes saisis : `(rubrique, code, famille)` ; ils l'emportent sur les codes proposés.
    pub codes: Vec<(String, String, String)>,
}

/// Dossier d'un salarié tel que la base le connaît.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Salarie {
    pub qui: String,
    pub nom: String,
    pub prenoms: String,
    pub nir: String,
    /// `01` homme, `02` femme ; vide : déduit du premier chiffre du NIR.
    pub sexe: String,
    pub naissance: Option<Date>,
    pub lieu_naissance: String,
    pub voie: String,
    pub code_postal: String,
    pub localite: String,
    pub contrat_numero: String,
    pub contrat_type: String,
    pub contrat_debut: Option<Date>,
    pub contrat_fin: Option<Date>,
    /// Heures mensuelles du contrat, en centièmes.
    pub heures_centiemes: i64,
    pub nature_contrat: String,
    pub statut_conventionnel: String,
    pub statut_retraite: String,
    pub pcs: String,
    pub libelle_emploi: String,
}

/// Données propres à l'envoi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cadrage {
    pub norme: Norme,
    pub envoi: Envoi,
    pub annee: i32,
    pub mois: u8,
    pub ordre: u8,
    pub date_constitution: Date,
    pub version_logiciel: String,
}

fn defaut<'a>(v: &'a str, d: &'a str) -> &'a str {
    if v.trim().is_empty() {
        d
    } else {
        v.trim()
    }
}

struct Liste(Vec<Manque>);

impl Liste {
    fn exiger(&mut self, qui: &str, v: &str, quoi: &str, ou: &str) {
        if v.trim().is_empty() {
            self.ajouter(qui, quoi, ou);
        }
    }
    fn ajouter(&mut self, qui: &str, quoi: &str, ou: &str) {
        self.0.push(Manque {
            qui: qui.into(),
            quoi: quoi.into(),
            ou: ou.into(),
        });
    }
}

fn couper(siret: &str) -> (String, String) {
    let s: String = siret.chars().filter(|c| !c.is_whitespace()).collect();
    match (s.get(..9), s.get(9..)) {
        (Some(a), Some(b)) => (a.into(), b.into()),
        _ => (s, String::new()),
    }
}

fn cadre(e: &Employeur, m: &Cadrage, l: &mut Liste) -> Declaration {
    let q = "Employeur";
    l.exiger(q, &e.voie, "adresse : numéro et voie", ECRAN_EMPLOYEUR);
    l.exiger(q, &e.code_postal, "adresse : code postal", ECRAN_EMPLOYEUR);
    l.exiger(q, &e.localite, "adresse : commune", ECRAN_EMPLOYEUR);
    l.exiger(
        q,
        &e.contact_civilite,
        "civilité du contact de l'émetteur (code à 2 chiffres)",
        ECRAN_EMPLOYEUR,
    );
    l.exiger(
        q,
        &e.contact_nom,
        "nom du contact de l'émetteur",
        ECRAN_EMPLOYEUR,
    );
    l.exiger(
        q,
        &e.contact_courriel,
        "courriel du contact de l'émetteur",
        ECRAN_EMPLOYEUR,
    );
    l.exiger(q, &e.code_apen, "code APEN (activité)", ECRAN_EMPLOYEUR);
    let (siren, nic) = couper(&e.siret);
    let (esiren, enic) = couper(defaut(&e.emetteur_siret, &e.siret));
    let adresse = Adresse {
        voie: e.voie.clone(),
        code_postal: e.code_postal.clone(),
        localite: e.localite.clone(),
    };
    Declaration {
        logiciel: Logiciel {
            nom: "ScolIA".into(),
            editeur: "ScolIA".into(),
            version: m.version_logiciel.clone(),
        },
        norme: m.norme,
        envoi: m.envoi,
        emetteur: Emetteur {
            siren: esiren,
            nic: enic,
            raison_sociale: defaut(&e.emetteur_raison_sociale, &e.raison_sociale).into(),
            adresse: adresse.clone(),
            contact_civilite: e.contact_civilite.trim().into(),
            contact_nom: e.contact_nom.clone(),
            contact_courriel: e.contact_courriel.clone(),
        },
        type_declaration: if m.ordre == 0 {
            TypeDeclaration::Normale
        } else {
            TypeDeclaration::AnnuleRemplace
        },
        ordre: m.ordre,
        annee: m.annee,
        mois: m.mois,
        date_constitution: m.date_constitution,
        champ_declaration: defaut(&e.champ_declaration, "01").into(),
        etablissement: Etablissement {
            siren,
            nic_siege: defaut(&e.siege_nic, &nic).into(),
            nic,
            code_activite: e.code_apen.trim().into(),
            adresse,
        },
        organismes: Vec::new(),
        individus: Vec::new(),
    }
}

/// Identité et contrat d'un salarié ; les absences sont ajoutées à la liste.
fn individu(e: &Employeur, s: &Salarie, l: &mut Liste) -> Individu {
    let q = s.qui.as_str();
    l.exiger(
        q,
        &s.nom,
        "nom de famille",
        "Personnels > fiche de la personne",
    );
    l.exiger(q, &s.prenoms, "prénom", "Personnels > fiche de la personne");
    l.exiger(
        q,
        &s.nir,
        "numéro de sécurité sociale (NIR)",
        "Paie > Salariés et contrats",
    );
    let sexe = match (s.sexe.trim(), s.nir.chars().next()) {
        ("01", _) | ("", Some('1')) => Sexe::Homme,
        ("02", _) | ("", Some('2')) => Sexe::Femme,
        _ => {
            l.ajouter(q, "sexe (01 homme, 02 femme)", ECRAN_SALARIE);
            Sexe::Femme
        }
    };
    if s.naissance.is_none() {
        l.ajouter(q, "date de naissance", ECRAN_SALARIE);
    }
    l.exiger(
        q,
        &s.lieu_naissance,
        "lieu de naissance (commune)",
        ECRAN_SALARIE,
    );
    l.exiger(q, &s.voie, "adresse : numéro et voie", ECRAN_SALARIE);
    l.exiger(q, &s.code_postal, "adresse : code postal", ECRAN_SALARIE);
    l.exiger(q, &s.localite, "adresse : commune", ECRAN_SALARIE);
    l.exiger(
        q,
        &s.statut_conventionnel,
        "statut conventionnel (code à 2 chiffres)",
        ECRAN_SALARIE,
    );
    l.exiger(
        q,
        &s.statut_retraite,
        "statut catégoriel retraite complémentaire (code à 2 chiffres)",
        ECRAN_SALARIE,
    );
    l.exiger(q, &s.pcs, "code PCS-ESE de l'emploi", ECRAN_SALARIE);
    l.exiger(q, &s.libelle_emploi, "libellé de l'emploi", ECRAN_SALARIE);
    let nature = match (s.nature_contrat.trim(), s.contrat_type.as_str()) {
        ("", "cdi") => "01".to_string(),
        ("", "cdd") => "02".to_string(),
        ("", _) => {
            l.ajouter(
                q,
                "nature du contrat (code DSN à 2 chiffres)",
                ECRAN_SALARIE,
            );
            String::new()
        }
        (n, _) => n.to_string(),
    };
    if s.contrat_debut.is_none() {
        l.ajouter(q, "contrat signé", "Paie > Salariés et contrats");
    }
    if e.idcc.trim().is_empty() {
        l.ajouter(
            "Employeur",
            "convention collective (IDCC)",
            "Paie > Salariés et contrats, déclaration de l'employeur",
        );
    }
    // Temps plein légal mensuel : 151,67 heures.
    let reference = 15_167;
    Individu {
        nir: s.nir.clone(),
        nom: s.nom.clone(),
        prenoms: s.prenoms.clone(),
        sexe,
        naissance: s.naissance.unwrap_or(Date {
            annee: 1900,
            mois: 1,
            jour: 1,
        }),
        lieu_naissance: s.lieu_naissance.clone(),
        adresse: Some(Adresse {
            voie: s.voie.clone(),
            code_postal: s.code_postal.clone(),
            localite: s.localite.clone(),
        }),
        contrats: vec![Contrat {
            numero: s.contrat_numero.clone(),
            debut: s.contrat_debut.unwrap_or(Date {
                annee: 1900,
                mois: 1,
                jour: 1,
            }),
            fin_previsionnelle: s.contrat_fin,
            nature,
            statut_conventionnel: s.statut_conventionnel.trim().into(),
            statut_categoriel_retraite: s.statut_retraite.trim().into(),
            pcs: s.pcs.trim().into(),
            libelle_emploi: s.libelle_emploi.clone(),
            unite_quotite: "10".into(),
            quotite_reference_centiemes: reference,
            quotite_contrat_centiemes: s.heures_centiemes,
            modalite_temps: if s.heures_centiemes >= reference {
                "10"
            } else {
                "20"
            }
            .into(),
            convention_collective: e.idcc.trim().into(),
            regime_maladie: defaut(&e.regime_maladie, "200").into(),
            regime_vieillesse: defaut(&e.regime_vieillesse, "200").into(),
        }],
        bases: Vec::new(),
        cotisations: Vec::new(),
        versements: Vec::new(),
    }
}

/// Code et famille d'une rubrique : la saisie de l'employeur, sinon le code proposé.
fn code_de<'a>(e: &'a Employeur, rubrique: &str) -> Option<(&'a str, Famille)> {
    if let Some((_, c, f)) = e.codes.iter().find(|x| x.0 == rubrique) {
        return Famille::lire(f).map(|f| (c.as_str(), f));
    }
    CODES_PROPOSES
        .iter()
        .find(|x| x.0 == rubrique)
        .map(|x| (x.1, x.2))
}

/// La DSN mensuelle du mois, ou la liste complète de ce qui manque.
pub fn assembler_mensuelle(
    e: &Employeur,
    m: &Cadrage,
    salaries: &[(Salarie, Bulletin)],
) -> Result<Declaration, Vec<Manque>> {
    let mut l = Liste(Vec::new());
    let mut d = cadre(e, m, &mut l);
    if salaries.is_empty() {
        l.ajouter(
            "Employeur",
            "aucun bulletin validé pour ce mois",
            "Paie > Calculs : calculer puis faire valider",
        );
    }
    let premier = Date::new(m.annee, m.mois, 1).unwrap_or(m.date_constitution);
    let paiement = premier.dernier_jour_du_mois();
    let mut sans_code = BTreeSet::new();
    let mut sans_organisme = BTreeSet::new();
    // organisme → total des cotisations
    let mut totaux: BTreeMap<String, i64> = BTreeMap::new();
    for (s, b) in salaries {
        let mut ind = individu(e, s, &mut l);
        let mut corr = Vec::new();
        for ligne in &b.lignes {
            let Some((code, famille)) = code_de(e, &ligne.rubrique) else {
                continue;
            };
            let organisme = e
                .organismes
                .get(famille.code())
                .map(|x| x.trim())
                .filter(|x| !x.is_empty());
            let organisme = match organisme {
                Some(o) => o.to_string(),
                None => {
                    if ligne.montant_sal_centimes != 0 || ligne.montant_pat_centimes != 0 {
                        sans_organisme.insert(famille.libelle());
                    }
                    String::new()
                }
            };
            for part in [Part::Salariale, Part::Patronale] {
                let c = Correspondance {
                    rubrique: ligne.rubrique.clone(),
                    part,
                    code_cotisation: code.to_string(),
                    organisme: organisme.clone(),
                    qualifiant_assiette: String::new(),
                };
                if !corr.contains(&c) {
                    corr.push(c);
                }
            }
        }
        match adapter_bulletin(
            b,
            &s.contrat_numero,
            m.annee,
            m.mois,
            paiement,
            &corr,
            &CodesBases::default(),
            defaut(&e.pas_type_taux, "01"),
        ) {
            Ok(mut el) => {
                for k in &el.cotisations {
                    let t = totaux.entry(k.organisme.clone()).or_insert(0);
                    *t = t.saturating_add(k.montant_centimes);
                    // bases chômage et prévoyance : l'assiette de la ligne
                    let base = bases_de(&k.code)[0];
                    if (base == "07" || base == "31") && !el.bases.iter().any(|x| x.code == base) {
                        el.bases.push(Base {
                            code: base.into(),
                            debut: premier,
                            fin: paiement,
                            montant_centimes: k.assiette_centimes,
                            contrat: k.contrat.clone(),
                        });
                    }
                }
                ind.bases = el.bases;
                ind.cotisations = el.cotisations;
                ind.versements = vec![el.versement];
            }
            Err(crate::adaptateur::ErreurAdaptation::RubriquesNonParametrees(r)) => {
                sans_code.extend(r);
            }
            Err(crate::adaptateur::ErreurAdaptation::MoisIncoherent) => {
                l.ajouter(
                    &s.qui,
                    "le bulletin ne porte pas le mois déclaré",
                    "Paie > Calculs",
                );
            }
        }
        d.individus.push(ind);
    }
    for r in sans_code {
        let nom = ent_paie::catalogue::libelle(&r)
            .unwrap_or(r.as_str())
            .to_string();
        l.ajouter(
            "Employeur",
            &format!("code DSN de la cotisation « {nom} » (rubrique {r})"),
            ECRAN_CODES,
        );
    }
    for o in sans_organisme {
        l.ajouter(
            "Employeur",
            &format!("identifiant de l'organisme pour {o}"),
            ECRAN_EMPLOYEUR,
        );
    }
    d.organismes = totaux
        .into_iter()
        .map(|(identifiant, total)| Organisme {
            identifiant,
            entite_affectation: None,
            bic: None,
            iban: None,
            versement_centimes: total,
            bordereaux: vec![Bordereau {
                debut: premier,
                fin: paiement,
                montant_centimes: total,
                cotisations: Vec::new(),
            }],
        })
        .collect();
    rendre(l, d)
}

fn rendre<T>(mut l: Liste, t: T) -> Result<T, Vec<Manque>> {
    l.0.sort_by(|a, b| (&a.qui, &a.quoi).cmp(&(&b.qui, &b.quoi)));
    l.0.dedup();
    if l.0.is_empty() {
        Ok(t)
    } else {
        Err(l.0)
    }
}

/// Un signalement (arrêt, reprise, fin de contrat), ou la liste de ce qui manque.
pub fn assembler_signalement(
    e: &Employeur,
    m: &Cadrage,
    s: &Salarie,
    evenement: Evenement,
    connaissance: Date,
) -> Result<Signalement, Vec<Manque>> {
    let mut l = Liste(Vec::new());
    let cadre = cadre(e, m, &mut l);
    let individu = individu(e, s, &mut l);
    match &evenement {
        Evenement::Arret { motif, .. } | Evenement::Reprise { motif, .. } => {
            l.exiger(
                &s.qui,
                motif,
                "motif de l'arrêt (code à 2 chiffres)",
                "le formulaire du signalement",
            );
        }
        Evenement::FinContrat { motif_rupture, .. } => {
            l.exiger(
                &s.qui,
                motif_rupture,
                "motif de rupture (code à 3 chiffres)",
                "le formulaire du signalement",
            );
        }
    }
    rendre(
        l,
        Signalement {
            cadre,
            individu,
            contrat: s.contrat_numero.clone(),
            evenement,
            connaissance,
        },
    )
}
