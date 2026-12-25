//! Socle 48 (comptabilité), lot CG16b : **vérification autonome** d'une archive d'exercice (`GET /comptabilite/exercices/{id}/archive`).
//!
//! Un tiers vérifie un exercice avec cet outil seul, sans base de données ni serveur ScolIA : il recalcule la **chaîne d'empreintes**
//! de chaque journal (numérotation continue depuis 1, empreinte de chaque écriture recalculée, lien avec la précédente), l'équilibre
//! de chaque écriture et de l'exercice, puis les **sceaux** (têtes de journaux retrouvées dans les écritures, empreinte globale
//! recalculée). La **signature** d'un sceau repose sur le secret serveur : elle ne se vérifie pas ici (contrôle du service).
//! L'algorithme est volontairement recopié, pas importé : il fait foi indépendamment du code du serveur.

use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

#[derive(Debug, Deserialize)]
pub struct Archive {
    pub version: u32,
    pub etablissement_id: String,
    pub exercice_id: String,
    pub ecritures: Vec<Ecriture>,
    #[serde(default)]
    pub sceaux: Vec<Sceau>,
}

#[derive(Debug, Deserialize)]
pub struct Ecriture {
    pub journal_code: String,
    pub numero: i64,
    pub date_ecriture: String,
    pub date_piece: Option<String>,
    pub piece_ref: Option<String>,
    pub libelle: String,
    pub empreinte: String,
    pub empreinte_precedente: Option<String>,
    pub lignes: Vec<Ligne>,
}

#[derive(Debug, Deserialize)]
pub struct Ligne {
    pub ordre: i16,
    pub compte_numero: String,
    pub tiers_numero: Option<String>,
    pub debit_centimes: i64,
    pub credit_centimes: i64,
}

#[derive(Debug, Deserialize)]
pub struct Sceau {
    pub numero: i32,
    pub nb_ecritures: i64,
    pub empreinte: String,
    pub tetes: Vec<Tete>,
}

#[derive(Debug, Deserialize)]
pub struct Tete {
    pub journal_code: String,
    pub dernier_numero: i64,
    pub empreinte: String,
}

fn hex(h: Sha256) -> String {
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// Empreinte d'une écriture (format `scolia-cg-v1`), recalculée indépendamment du serveur.
pub fn empreinte_ecriture(
    etab: &str,
    exercice: &str,
    e: &Ecriture,
    precedente: Option<&str>,
) -> String {
    let mut canon = format!(
        "scolia-cg-v1|{etab}|{exercice}|{}|{}|{}|{}|{}|{}|",
        e.journal_code,
        e.numero,
        e.date_ecriture,
        e.date_piece.as_deref().unwrap_or_default(),
        e.piece_ref.as_deref().unwrap_or_default(),
        e.libelle
    );
    for l in &e.lignes {
        canon.push_str(&format!(
            "{}:{}:{}:{}:{};",
            l.ordre,
            l.compte_numero,
            l.tiers_numero.as_deref().unwrap_or_default(),
            l.debit_centimes,
            l.credit_centimes
        ));
    }
    canon.push('|');
    canon.push_str(precedente.unwrap_or_default());
    let mut h = Sha256::new();
    h.update(canon.as_bytes());
    hex(h)
}

/// Empreinte globale d'un sceau (têtes triées).
pub fn empreinte_tetes(tetes: &[Tete]) -> String {
    let mut t: Vec<(&str, i64, &str)> = tetes
        .iter()
        .map(|x| {
            (
                x.journal_code.as_str(),
                x.dernier_numero,
                x.empreinte.as_str(),
            )
        })
        .collect();
    t.sort();
    let mut h = Sha256::new();
    h.update(b"scolia-cg-sceau-v1");
    for (j, n, e) in t {
        h.update(format!("|{j}:{n}:{e}").as_bytes());
    }
    hex(h)
}

/// Vérifie une archive : renvoie les anomalies (vide : conforme).
pub fn verifier(a: &Archive) -> Vec<String> {
    let mut anomalies = Vec::new();
    if a.version != 1 {
        anomalies.push(format!("version d'archive inconnue : {}", a.version));
        return anomalies;
    }
    let mut par_journal: BTreeMap<&str, Vec<&Ecriture>> = BTreeMap::new();
    for e in &a.ecritures {
        par_journal
            .entry(e.journal_code.as_str())
            .or_default()
            .push(e);
    }
    let (mut debit, mut credit) = (0_i64, 0_i64);
    for (journal, liste) in &mut par_journal {
        liste.sort_by_key(|e| e.numero);
        let mut precedente: Option<&str> = None;
        for (i, e) in liste.iter().enumerate() {
            let attendu = i as i64 + 1;
            if e.numero != attendu {
                anomalies.push(format!(
                    "journal {journal} : numérotation non continue (écriture {} au rang {attendu})",
                    e.numero
                ));
            }
            if e.empreinte_precedente.as_deref() != precedente {
                anomalies.push(format!(
                    "journal {journal} n° {} : chaînage rompu",
                    e.numero
                ));
            }
            if empreinte_ecriture(
                &a.etablissement_id,
                &a.exercice_id,
                e,
                e.empreinte_precedente.as_deref(),
            ) != e.empreinte
            {
                anomalies.push(format!(
                    "journal {journal} n° {} : empreinte recalculée différente (écriture altérée)",
                    e.numero
                ));
            }
            let d: i64 = e.lignes.iter().map(|l| l.debit_centimes).sum();
            let c: i64 = e.lignes.iter().map(|l| l.credit_centimes).sum();
            if d != c {
                anomalies.push(format!("journal {journal} n° {} : déséquilibrée", e.numero));
            }
            debit += d;
            credit += c;
            precedente = Some(e.empreinte.as_str());
        }
    }
    if debit != credit {
        anomalies.push("exercice : total des débits différent du total des crédits".to_string());
    }
    for s in &a.sceaux {
        if empreinte_tetes(&s.tetes) != s.empreinte {
            anomalies.push(format!(
                "sceau {} : empreinte globale recalculée différente",
                s.numero
            ));
        }
        let mut presentes = 0_i64;
        for t in &s.tetes {
            let liste = par_journal.get(t.journal_code.as_str());
            match liste.and_then(|l| l.iter().find(|e| e.numero == t.dernier_numero)) {
                None => anomalies.push(format!(
                    "sceau {} : écriture scellée {} n° {} absente",
                    s.numero, t.journal_code, t.dernier_numero
                )),
                Some(e) if e.empreinte != t.empreinte => anomalies.push(format!(
                    "sceau {} : écriture {} n° {} changée depuis le sceau",
                    s.numero, t.journal_code, t.dernier_numero
                )),
                _ => {}
            }
            presentes += liste
                .map(|l| l.iter().filter(|e| e.numero <= t.dernier_numero).count() as i64)
                .unwrap_or(0);
        }
        if presentes != s.nb_ecritures {
            anomalies.push(format!(
                "sceau {} : {presentes} écritures présentes sur {} scellées",
                s.numero, s.nb_ecritures
            ));
        }
    }
    anomalies
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ecriture(numero: i64, precedente: Option<&str>) -> Ecriture {
        let mut e = Ecriture {
            journal_code: "VT".into(),
            numero,
            date_ecriture: "2026-10-05".into(),
            date_piece: None,
            piece_ref: Some("F1".into()),
            libelle: "Facture".into(),
            empreinte: String::new(),
            empreinte_precedente: precedente.map(String::from),
            lignes: vec![
                Ligne {
                    ordre: 1,
                    compte_numero: "411000".into(),
                    tiers_numero: Some("C000001".into()),
                    debit_centimes: 100,
                    credit_centimes: 0,
                },
                Ligne {
                    ordre: 2,
                    compte_numero: "706100".into(),
                    tiers_numero: None,
                    debit_centimes: 0,
                    credit_centimes: 100,
                },
            ],
        };
        e.empreinte = empreinte_ecriture("E", "X", &e, precedente);
        e
    }

    fn archive() -> Archive {
        let e1 = ecriture(1, None);
        let e2 = ecriture(2, Some(&e1.empreinte));
        let tetes = vec![Tete {
            journal_code: "VT".into(),
            dernier_numero: 2,
            empreinte: e2.empreinte.clone(),
        }];
        let sceau = Sceau {
            numero: 1,
            nb_ecritures: 2,
            empreinte: empreinte_tetes(&tetes),
            tetes,
        };
        Archive {
            version: 1,
            etablissement_id: "E".into(),
            exercice_id: "X".into(),
            ecritures: vec![e1, e2],
            sceaux: vec![sceau],
        }
    }

    #[test]
    fn archive_propre() {
        assert_eq!(verifier(&archive()), Vec::<String>::new());
    }

    #[test]
    fn alterations_detectees() {
        let mut a = archive();
        a.ecritures[0].lignes[0].debit_centimes = 101;
        let m = verifier(&a);
        assert!(m.iter().any(|x| x.contains("altérée")), "{m:?}");
        assert!(m.iter().any(|x| x.contains("déséquilibrée")), "{m:?}");

        let mut a = archive();
        a.ecritures.remove(0);
        let m = verifier(&a);
        assert!(m.iter().any(|x| x.contains("numérotation")), "{m:?}");
        assert!(
            m.iter()
                .any(|x| x.contains("exhaustivité") || x.contains("présentes")),
            "{m:?}"
        );

        let mut a = archive();
        a.sceaux[0].tetes[0].empreinte = "0".repeat(64);
        assert!(verifier(&a).iter().any(|x| x.contains("sceau 1")));
    }
}
