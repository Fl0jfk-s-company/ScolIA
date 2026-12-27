//! Écriture du fichier de la DSN mensuelle : une rubrique par ligne, `S21.G00.30.002,'NOM'`, valeur entre apostrophes
//! (apostrophe doublée), séparateur de ligne `\n`, ordre des blocs garanti par l'écrivain (le contrôle vérifie la présence du parent, pas l'ordre).

use crate::controle::{controler_declaration, controler_texte};
use crate::date::Date;
use crate::types::{latin1, *};
use ent_paie::empreinte::sha256_hex;

/// Montant décimal à deux chiffres : `-1234` → `-12.34`.
pub fn decimal(centimes: i64) -> String {
    let signe = if centimes < 0 { "-" } else { "" };
    let a = centimes.unsigned_abs();
    format!("{signe}{}.{:02}", a / 100, a % 100)
}

/// Valeur de texte : les caractères de contrôle deviennent des espaces, les signes typographiques courants absents
/// d'ISO-8859-1 sont translittérés (les autres sont laissés et bloqués par le contrôle), les apostrophes sont doublées à
/// l'écriture.
pub(crate) fn nettoyer(v: &str) -> String {
    let mut s = String::with_capacity(v.len());
    for c in v.chars() {
        match c {
            c if c.is_control() => s.push(' '),
            'œ' => s.push_str("oe"),
            'Œ' => s.push_str("OE"),
            'Ÿ' => s.push('Y'),
            '‘' | '’' => s.push('\''),
            '“' | '”' => s.push('"'),
            '‐' | '‑' | '–' | '—' => s.push('-'),
            '…' => s.push_str("..."),
            '€' => s.push_str("EUR"),
            '\u{202f}' | '\u{2009}' => s.push(' '),
            c => s.push(c),
        }
    }
    s.trim().to_string()
}

struct Ecrivain {
    lignes: Vec<(String, String)>,
}

impl Ecrivain {
    fn r(&mut self, numero: &str, valeur: impl AsRef<str>) {
        self.lignes
            .push((numero.to_string(), nettoyer(valeur.as_ref())));
    }
    fn d(&mut self, numero: &str, date: Date) {
        self.r(numero, date.jjmmaaaa());
    }
    fn m(&mut self, numero: &str, centimes: i64) {
        self.r(numero, decimal(centimes));
    }
    fn cotisation(&mut self, k: &CotisationIndividuelle) {
        self.r("S21.G00.81.001", &k.code);
        self.r("S21.G00.81.002", &k.organisme);
        self.m("S21.G00.81.003", k.assiette_centimes);
        self.m("S21.G00.81.004", k.montant_centimes);
        if let Some(t) = k.taux_centiemes {
            self.m("S21.G00.81.005", t);
        }
        self.r("S21.G00.81.006", &k.contrat);
    }
    fn adresse(&mut self, prefixe: &str, a: &Adresse, voie: &str, cp: &str, loc: &str) {
        self.r(&format!("{prefixe}.{voie}"), &a.voie);
        self.r(&format!("{prefixe}.{cp}"), &a.code_postal);
        self.r(&format!("{prefixe}.{loc}"), &a.localite);
    }
}

pub(crate) fn texte_de(lignes: &[(String, String)]) -> String {
    let mut s = String::new();
    for (n, v) in lignes {
        s.push_str(n);
        s.push_str(",'");
        s.push_str(&v.replace('\'', "''"));
        s.push_str("'\n");
    }
    s
}

/// Écrit les rubriques de la déclaration, sans le bloc de total.
pub(crate) fn rubriques(d: &Declaration) -> Vec<(String, String)> {
    let mut w = Ecrivain { lignes: Vec::new() };
    let premier = Date {
        annee: d.annee,
        mois: d.mois,
        jour: 1,
    };
    // envoi
    w.r("S10.G00.00.001", &d.logiciel.nom);
    w.r("S10.G00.00.002", &d.logiciel.editeur);
    w.r("S10.G00.00.003", &d.logiciel.version);
    w.r(
        "S10.G00.00.005",
        match d.envoi {
            Envoi::Test => "01",
            Envoi::Reel => "02",
        },
    );
    w.r("S10.G00.00.006", d.norme.code());
    w.r("S10.G00.00.007", "01");
    w.r("S10.G00.00.008", "01");
    w.r("S10.G00.01.001", &d.emetteur.siren);
    w.r("S10.G00.01.002", &d.emetteur.nic);
    w.r("S10.G00.01.003", &d.emetteur.raison_sociale);
    w.adresse("S10.G00.01", &d.emetteur.adresse, "004", "005", "006");
    w.r("S10.G00.02.001", &d.emetteur.contact_civilite);
    w.r("S10.G00.02.002", &d.emetteur.contact_nom);
    w.r("S10.G00.02.004", &d.emetteur.contact_courriel);
    // déclaration
    w.r("S20.G00.05.001", "01");
    w.r(
        "S20.G00.05.002",
        match d.type_declaration {
            TypeDeclaration::Normale => "01",
            TypeDeclaration::Neant => "02",
            TypeDeclaration::AnnuleRemplace => "03",
        },
    );
    w.r("S20.G00.05.003", "11");
    w.r("S20.G00.05.004", d.ordre.to_string());
    w.d("S20.G00.05.005", premier);
    w.d("S20.G00.05.007", d.date_constitution);
    w.r("S20.G00.05.008", &d.champ_declaration);
    w.r("S20.G00.05.010", "01");
    // entreprise et établissement
    let e = &d.etablissement;
    w.r("S21.G00.06.001", &e.siren);
    w.r("S21.G00.06.002", &e.nic_siege);
    w.r("S21.G00.11.001", &e.nic);
    w.r("S21.G00.11.002", &e.code_activite);
    w.adresse("S21.G00.11", &e.adresse, "003", "004", "005");
    for o in &d.organismes {
        w.r("S21.G00.20.001", &o.identifiant);
        if let Some(e) = &o.entite_affectation {
            w.r("S21.G00.20.002", e);
        }
        if let Some(bic) = &o.bic {
            w.r("S21.G00.20.003", bic);
        }
        if let Some(iban) = &o.iban {
            w.r("S21.G00.20.004", iban);
        }
        w.m("S21.G00.20.005", o.versement_centimes);
        for b in &o.bordereaux {
            w.r("S21.G00.22.001", &o.identifiant);
            if let Some(e) = &o.entite_affectation {
                w.r("S21.G00.22.002", e);
            }
            w.d("S21.G00.22.003", b.debut);
            w.d("S21.G00.22.004", b.fin);
            w.m("S21.G00.22.005", b.montant_centimes);
            for c in &b.cotisations {
                w.r("S21.G00.23.001", &c.code);
                w.r("S21.G00.23.002", &c.qualifiant_assiette);
                if let Some(t) = c.taux_centiemes {
                    w.m("S21.G00.23.003", t);
                }
                w.m("S21.G00.23.004", c.assiette_centimes);
                w.m("S21.G00.23.005", c.montant_centimes);
            }
        }
    }
    for i in &d.individus {
        // la clé (deux derniers caractères) ne se déclare pas
        let nir = match i.nir.get(..13) {
            Some(corps) if i.nir.len() == 15 => corps,
            _ => &i.nir,
        };
        w.r("S21.G00.30.001", nir);
        w.r("S21.G00.30.002", &i.nom);
        w.r("S21.G00.30.004", &i.prenoms);
        w.r(
            "S21.G00.30.005",
            match i.sexe {
                Sexe::Homme => "01",
                Sexe::Femme => "02",
            },
        );
        w.d("S21.G00.30.006", i.naissance);
        w.r("S21.G00.30.007", &i.lieu_naissance);
        if let Some(a) = &i.adresse {
            w.adresse("S21.G00.30", a, "008", "009", "010");
        }
        for c in &i.contrats {
            w.d("S21.G00.40.001", c.debut);
            w.r("S21.G00.40.002", &c.statut_conventionnel);
            w.r("S21.G00.40.003", &c.statut_categoriel_retraite);
            w.r("S21.G00.40.004", &c.pcs);
            w.r("S21.G00.40.006", &c.libelle_emploi);
            w.r("S21.G00.40.007", &c.nature);
            w.r("S21.G00.40.009", &c.numero);
            if let Some(f) = c.fin_previsionnelle {
                w.d("S21.G00.40.010", f);
            }
            w.r("S21.G00.40.011", &c.unite_quotite);
            w.m("S21.G00.40.012", c.quotite_reference_centiemes);
            w.m("S21.G00.40.013", c.quotite_contrat_centiemes);
            w.r("S21.G00.40.014", &c.modalite_temps);
            w.r("S21.G00.40.017", &c.convention_collective);
            w.r("S21.G00.40.018", &c.regime_maladie);
            w.r("S21.G00.40.020", &c.regime_vieillesse);
            // chaque cotisation suit la base à laquelle elle se rattache ; les autres ferment la liste
            let mut reste: Vec<&CotisationIndividuelle> = i
                .cotisations
                .iter()
                .filter(|k| k.contrat == c.numero)
                .collect();
            let bases: Vec<&Base> = i.bases.iter().filter(|b| b.contrat == c.numero).collect();
            let parent = |k: &CotisationIndividuelle| -> Option<usize> {
                let prefs = crate::codes::bases_de(&k.code);
                // vieillesse : la base dont le montant est l'assiette de la ligne, sinon la première préférée
                bases
                    .iter()
                    .position(|b| prefs.contains(&b.code.as_str()) && b.montant_centimes == k.assiette_centimes)
                    .or_else(|| {
                        prefs
                            .iter()
                            .find_map(|p| bases.iter().position(|b| b.code == *p))
                    })
            };
            for (rang, b) in bases.iter().enumerate() {
                w.r("S21.G00.78.001", &b.code);
                w.d("S21.G00.78.002", b.debut);
                w.d("S21.G00.78.003", b.fin);
                w.m("S21.G00.78.004", b.montant_centimes);
                w.r("S21.G00.78.005", &b.contrat);
                let (ici, autres): (Vec<_>, Vec<_>) =
                    reste.into_iter().partition(|k| parent(k) == Some(rang));
                reste = autres;
                for k in ici {
                    w.cotisation(k);
                }
            }
            for k in reste {
                w.cotisation(k);
            }
        }
        for (n, v) in i.versements.iter().enumerate() {
            w.d("S21.G00.50.001", v.date);
            w.m("S21.G00.50.002", v.net_fiscal_centimes);
            w.r("S21.G00.50.003", (n + 1).to_string());
            w.m("S21.G00.50.004", v.net_verse_centimes);
            if let Some(p) = &v.pas {
                w.m("S21.G00.50.006", p.taux_centiemes);
                w.r("S21.G00.50.007", &p.type_taux);
                w.m("S21.G00.50.009", p.montant_centimes);
            }
            for r in &v.remunerations {
                w.d("S21.G00.51.001", r.debut);
                w.d("S21.G00.51.002", r.fin);
                w.r("S21.G00.51.010", &r.contrat);
                w.r("S21.G00.51.011", &r.type_code);
                w.m("S21.G00.51.013", r.montant_centimes);
            }
        }
    }
    w.lignes
}

/// Génère le fichier et le contrôle. Le fichier est toujours rendu, même avec des anomalies : c'est `Fichier::deposable` qui
/// décide s'il peut partir. Une déclaration « néant » ne porte ni organisme ni individu (CRH-61).
pub fn generer(d: &Declaration) -> Fichier {
    let mut lignes = rubriques(d);
    // le total compte aussi ses propres deux rubriques
    let total = lignes.len() + 2;
    lignes.push(("S90.G00.90.001".to_string(), total.to_string()));
    lignes.push(("S90.G00.90.002".to_string(), "1".to_string()));
    let texte = texte_de(&lignes);
    let mut anomalies = controler_declaration(d);
    anomalies.extend(controler_texte(&texte, d.norme));
    Fichier {
        empreinte: sha256_hex(&latin1(&texte)),
        nombre_rubriques: lignes.len(),
        texte,
        anomalies,
    }
}
