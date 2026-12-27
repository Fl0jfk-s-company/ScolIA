//! Brique de contrôle locale (RR-32, §34.6) : contrôle de la structure et des formats du fichier, et cohérence des données de la
//! déclaration. Elle **ne remplace pas** DSN-Val : elle bloque les erreurs que ScolIA sait détecter seul (R-RH55) ; la recette
//! officielle (K-RH4) reste à faire. Une anomalie ne contient jamais la valeur fautive (NIR, montant) : elle peut être journalisée.

use crate::date::Date;
use crate::dictionnaire::{bloc, bloc_de, rubrique, Format, BLOCS, RUBRIQUES};
use crate::types::*;
use std::collections::{BTreeSet, HashMap, HashSet};

fn anomalie(
    code: &'static str,
    gravite: Gravite,
    rubrique: &str,
    ligne: Option<usize>,
    message: impl Into<String>,
) -> Anomalie {
    Anomalie {
        code,
        gravite,
        rubrique: rubrique.to_string(),
        ligne,
        message: message.into(),
    }
}

/// Clé de Luhn d'un SIRET (SIREN + NIC). Les établissements de La Poste (SIREN 356000000) ont une règle propre : acceptés.
pub fn luhn_valide(chiffres: &str) -> bool {
    if chiffres.is_empty() || !chiffres.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let mut somme = 0u32;
    for (i, b) in chiffres.bytes().rev().enumerate() {
        let mut v = u32::from(b - b'0');
        if i % 2 == 1 {
            v *= 2;
            if v > 9 {
                v -= 9;
            }
        }
        somme += v;
    }
    somme.is_multiple_of(10)
}

pub fn siret_valide(siren: &str, nic: &str) -> bool {
    if siren.len() != 9 || nic.len() != 5 {
        return false;
    }
    if siren == "356000000" {
        return true;
    }
    luhn_valide(&format!("{siren}{nic}"))
}

/// Clé du NIR : 97 − (13 premiers caractères mod 97), la Corse (2A, 2B) étant ramenée à 19 et 18.
pub fn nir_valide(nir: &str) -> bool {
    if nir.len() != 15 || !nir.is_char_boundary(13) {
        return false;
    }
    let (corps, cle) = nir.split_at(13);
    if !cle.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let Ok(cle) = cle.parse::<u64>() else {
        return false;
    };
    let mut c = corps.to_string();
    if corps.get(5..7) == Some("2A") {
        c = c.replacen("2A", "19", 1);
    } else if corps.get(5..7) == Some("2B") {
        c = c.replacen("2B", "18", 1);
    }
    if !c.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let Ok(n) = c.parse::<u64>() else {
        return false;
    };
    97 - (n % 97) == cle
}

fn valide(f: Format, v: &str) -> bool {
    match f {
        Format::Texte(n) => {
            let l = v.chars().count();
            l >= 1 && l <= n && !v.chars().any(char::is_control)
        }
        Format::Chiffres(n) => {
            !v.is_empty() && v.len() <= n && v.bytes().all(|b| b.is_ascii_digit())
        }
        Format::ChiffresExact(n) => v.len() == n && v.bytes().all(|b| b.is_ascii_digit()),
        Format::Date => Date::lire(v).is_some(),
        Format::Decimal => {
            let s = v.strip_prefix('-').unwrap_or(v);
            match s.split_once('.') {
                Some((e, d)) => {
                    !e.is_empty()
                        && e.len() <= 14
                        && d.len() == 2
                        && e.bytes().all(|b| b.is_ascii_digit())
                        && d.bytes().all(|b| b.is_ascii_digit())
                        && !(v.starts_with('-') && e == "0" && d == "00")
                }
                None => false,
            }
        }
        Format::Code(liste) => liste.contains(&v),
        Format::Siren => v.len() == 9 && luhn_valide(v),
        Format::Nic => v.len() == 5 && v.bytes().all(|b| b.is_ascii_digit()),
        Format::Nir => {
            v.len() == 13
                && v.bytes().enumerate().all(|(i, b)| {
                    b.is_ascii_digit() || (i == 6 && matches!(b, b'A' | b'B') && &v[5..6] == "2")
                })
        }
    }
}

/// Une ligne lue : numéro de rubrique et valeur.
fn lire_ligne(l: &str) -> Option<(&str, String)> {
    let (n, reste) = l.split_once(',')?;
    let v = reste.strip_prefix('\'')?.strip_suffix('\'')?;
    // une apostrophe seule dans la valeur est une erreur ; elles doivent être doublées
    let mut sortie = String::new();
    let mut it = v.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\'' {
            if it.peek() == Some(&'\'') {
                it.next();
                sortie.push('\'');
            } else {
                return None;
            }
        } else {
            sortie.push(c);
        }
    }
    let ok = n.len() == 14
        && n.starts_with('S')
        && n.as_bytes()[3] == b'.'
        && n.as_bytes()[7] == b'.'
        && n.as_bytes()[10] == b'.';
    ok.then_some((n, sortie))
}

/// Contrôle la structure et les formats du fichier (pas les montants entre eux).
pub fn controler_texte(texte: &str, norme: Norme) -> Vec<Anomalie> {
    let mut an = Vec::new();
    let mut ouverts: HashSet<&'static str> = HashSet::new();
    let mut instance: Option<(&'static str, String, BTreeSet<String>, usize)> = None; // bloc, derniere rubrique, rubriques, ligne
    let mut compte: HashMap<&'static str, usize> = HashMap::new();
    let mut total_declare: Option<usize> = None;
    let mut declarations_declarees: Option<usize> = None;
    let mut nb_lignes = 0usize;
    let mut declarations = 0usize;

    fn fermer(
        an: &mut Vec<Anomalie>,
        inst: Option<(&'static str, String, BTreeSet<String>, usize)>,
    ) {
        let Some((b, _, vues, ligne)) = inst else {
            return;
        };
        for r in RUBRIQUES
            .iter()
            .filter(|r| bloc_de(r.numero) == b && r.obligatoire)
        {
            if !vues.contains(r.numero) {
                an.push(anomalie(
                    "RUBRIQUE_OBLIGATOIRE_ABSENTE",
                    Gravite::Bloquante,
                    r.numero,
                    Some(ligne),
                    format!("rubrique obligatoire absente : {}", r.libelle),
                ));
            }
        }
    }

    for (idx, l) in texte.lines().enumerate() {
        let no = idx + 1;
        if l.is_empty() {
            continue;
        }
        nb_lignes += 1;
        if l.chars().any(|c| u32::from(c) > 0xFF) {
            an.push(anomalie(
                "CARACTERE_NON_ISO_8859_1",
                Gravite::Bloquante,
                l.get(..14).unwrap_or("-"),
                Some(no),
                "caractère absent d'ISO-8859-1 : corriger la saisie",
            ));
        }
        let Some((n, v)) = lire_ligne(l) else {
            an.push(anomalie(
                "LIGNE_ILLISIBLE",
                Gravite::Bloquante,
                "-",
                Some(no),
                "ligne qui n'a pas la forme rubrique,'valeur'",
            ));
            continue;
        };
        let Some(def) = rubrique(n) else {
            an.push(anomalie(
                "RUBRIQUE_INCONNUE",
                Gravite::Bloquante,
                n,
                Some(no),
                "rubrique absente du dictionnaire",
            ));
            continue;
        };
        if n == "S10.G00.00.006" && v != norme.code() {
            an.push(anomalie(
                "NORME_INCOHERENTE",
                Gravite::Bloquante,
                n,
                Some(no),
                "la norme écrite n'est pas celle de la déclaration",
            ));
        }
        if !valide(def.format, &v) {
            an.push(anomalie(
                "FORMAT_INVALIDE",
                Gravite::Bloquante,
                n,
                Some(no),
                format!("valeur au mauvais format : {}", def.libelle),
            ));
        }
        let b: &'static str = BLOCS
            .iter()
            .find(|b| b.nom == bloc_de(n))
            .map(|b| b.nom)
            .unwrap_or("?");
        let nouvelle = match &instance {
            Some((cb, derniere, _, _)) => *cb != b || n <= derniere.as_str(),
            None => true,
        };
        if nouvelle {
            fermer(&mut an, instance.take());
            let def_bloc = bloc(b);
            if let Some(parent) = def_bloc.and_then(|x| x.parent) {
                if !ouverts.contains(parent) {
                    an.push(anomalie(
                        "BLOC_SANS_PARENT",
                        Gravite::Bloquante,
                        n,
                        Some(no),
                        "bloc écrit hors de son bloc parent",
                    ));
                }
            }
            // un nouveau bloc ferme ses descendants
            let descendants: Vec<&'static str> = BLOCS
                .iter()
                .filter(|x| {
                    let mut p = x.parent;
                    while let Some(pp) = p {
                        if pp == b {
                            return true;
                        }
                        p = bloc(pp).and_then(|y| y.parent);
                    }
                    false
                })
                .map(|x| x.nom)
                .collect();
            for dsc in descendants {
                ouverts.remove(dsc);
            }
            ouverts.insert(b);
            *compte.entry(b).or_insert(0) += 1;
            if b == "S20.G00.05" {
                declarations += 1;
            }
            instance = Some((b, String::new(), BTreeSet::new(), no));
        }
        if let Some((_, derniere, vues, _)) = instance.as_mut() {
            *derniere = n.to_string();
            vues.insert(n.to_string());
        }
        if n == "S90.G00.90.001" {
            total_declare = v.parse().ok();
        }
        if n == "S90.G00.90.002" {
            declarations_declarees = v.parse().ok();
        }
    }
    fermer(&mut an, instance.take());

    for b in BLOCS {
        let c = compte.get(b.nom).copied().unwrap_or(0);
        if c < b.min {
            an.push(anomalie(
                "BLOC_ABSENT",
                Gravite::Bloquante,
                b.nom,
                None,
                format!("bloc obligatoire absent : {}", b.libelle),
            ));
        }
        if b.max > 0 && c > b.max {
            an.push(anomalie(
                "BLOC_EN_TROP",
                Gravite::Bloquante,
                b.nom,
                None,
                format!("bloc répété à tort : {}", b.libelle),
            ));
        }
    }
    if let Some(t) = total_declare {
        if t != nb_lignes {
            an.push(anomalie(
                "TOTAL_RUBRIQUES_FAUX",
                Gravite::Bloquante,
                "S90.G00.90.001",
                None,
                "le total de rubriques ne correspond pas au nombre de lignes",
            ));
        }
    }
    if let Some(t) = declarations_declarees {
        if t != declarations {
            an.push(anomalie(
                "TOTAL_DECLARATIONS_FAUX",
                Gravite::Bloquante,
                "S90.G00.90.002",
                None,
                "le nombre de déclarations ne correspond pas au fichier",
            ));
        }
    }
    an
}

fn somme<'a>(it: impl Iterator<Item = &'a i64>) -> i64 {
    it.fold(0i64, |a, b| a.saturating_add(*b))
}

/// Contrôle de cohérence des données : identités, dates, rattachements, agrégats.
pub fn controler_declaration(d: &Declaration) -> Vec<Anomalie> {
    let mut an = Vec::new();
    let mut bloque = |code: &'static str, rub: &str, msg: &str| {
        an.push(anomalie(code, Gravite::Bloquante, rub, None, msg))
    };
    let mut avertit = Vec::new();

    if !(1..=12).contains(&d.mois) {
        bloque(
            "MOIS_INVALIDE",
            "S20.G00.05.005",
            "mois principal déclaré hors 1 à 12",
        );
        return an;
    }
    if !siret_valide(&d.emetteur.siren, &d.emetteur.nic) {
        bloque(
            "SIRET_EMETTEUR_INVALIDE",
            "S10.G00.01.001",
            "SIRET de l'émetteur invalide (clé de Luhn)",
        );
    }
    if !siret_valide(&d.etablissement.siren, &d.etablissement.nic) {
        bloque(
            "SIRET_ETABLISSEMENT_INVALIDE",
            "S21.G00.11.001",
            "SIRET de l'établissement invalide (clé de Luhn)",
        );
    }
    if !siret_valide(&d.etablissement.siren, &d.etablissement.nic_siege) {
        bloque(
            "SIRET_SIEGE_INVALIDE",
            "S21.G00.06.002",
            "SIRET du siège invalide (clé de Luhn)",
        );
    }
    match d.type_declaration {
        TypeDeclaration::Neant => {
            if !d.individus.is_empty() || !d.organismes.is_empty() {
                bloque(
                    "NEANT_AVEC_DONNEES",
                    "S20.G00.05.002",
                    "une déclaration néant ne porte ni individu ni organisme",
                );
            }
        }
        _ => {
            if d.individus.is_empty() {
                bloque(
                    "DECLARATION_SANS_INDIVIDU",
                    "S20.G00.05.002",
                    "déclaration normale sans individu : utiliser le type néant",
                );
            }
        }
    }
    if d.type_declaration == TypeDeclaration::AnnuleRemplace && d.ordre == 0 {
        bloque(
            "ORDRE_ANNULE_REMPLACE",
            "S20.G00.05.004",
            "un annule et remplace ne peut pas avoir l'ordre 0",
        );
    }
    if d.type_declaration != TypeDeclaration::AnnuleRemplace && d.ordre != 0 {
        bloque(
            "ORDRE_NON_NUL",
            "S20.G00.05.004",
            "seul un annule et remplace a un ordre différent de 0",
        );
    }

    let premier = Date::new(d.annee, d.mois, 1);
    let dernier = premier.map(|p| p.dernier_jour_du_mois());
    let dans_le_mois = |x: &Date| x.annee == d.annee && x.mois == d.mois;

    // organismes
    let mut sans_detail = false;
    let mut ids = HashSet::new();
    for o in &d.organismes {
        if !ids.insert(o.identifiant.clone()) {
            bloque(
                "ORGANISME_EN_DOUBLE",
                "S21.G00.20.001",
                "organisme déclaré deux fois",
            );
        }
        if somme(o.bordereaux.iter().map(|b| &b.montant_centimes)) != o.versement_centimes {
            bloque(
                "VERSEMENT_ORGANISME_INCOHERENT",
                "S21.G00.20.005",
                "le versement d'un organisme n'égale pas la somme de ses bordereaux",
            );
        }
        for b in &o.bordereaux {
            if b.cotisations.is_empty() {
                sans_detail = true;
            }
            if b.fin < b.debut {
                bloque(
                    "BORDEREAU_DATES",
                    "S21.G00.22.004",
                    "période de bordereau inversée",
                );
            }
            if !b.cotisations.is_empty()
                && somme(b.cotisations.iter().map(|c| &c.montant_centimes)) != b.montant_centimes
            {
                bloque(
                    "BORDEREAU_INCOHERENT",
                    "S21.G00.22.005",
                    "le bordereau n'égale pas la somme de ses cotisations",
                );
            }
        }
    }

    // individus
    let mut nirs = HashSet::new();
    let mut agrege_individuel: HashMap<(String, String), i64> = HashMap::new();
    for i in &d.individus {
        if !nirs.insert(i.nir.clone()) {
            bloque(
                "INDIVIDU_EN_DOUBLE",
                "S21.G00.30.001",
                "un même NIR est déclaré deux fois",
            );
        }
        if !nir_valide(&i.nir) {
            // un NIR provisoire (étranger en attente) est possible : non bloquant
            avertit.push(anomalie(
                "NIR_CLE_INVALIDE",
                Gravite::NonBloquante,
                "S21.G00.30.001",
                None,
                "clé du NIR invalide : NIR provisoire ou erreur de saisie",
            ));
        }
        if i.contrats.is_empty() {
            bloque(
                "INDIVIDU_SANS_CONTRAT",
                "S21.G00.40.009",
                "individu sans contrat",
            );
        }
        let numeros: HashSet<&str> = i.contrats.iter().map(|c| c.numero.as_str()).collect();
        if numeros.len() != i.contrats.len() {
            bloque(
                "CONTRAT_EN_DOUBLE",
                "S21.G00.40.009",
                "deux contrats de même numéro pour un individu",
            );
        }
        for c in &i.contrats {
            if let Some(f) = c.fin_previsionnelle {
                if f < c.debut {
                    bloque(
                        "CONTRAT_DATES",
                        "S21.G00.40.010",
                        "fin prévisionnelle avant le début du contrat",
                    );
                }
            }
            if c.nature == "02" && c.fin_previsionnelle.is_none() {
                bloque(
                    "CDD_SANS_FIN",
                    "S21.G00.40.010",
                    "un CDD porte une date de fin prévisionnelle",
                );
            }
            if c.quotite_contrat_centiemes > c.quotite_reference_centiemes
                && c.modalite_temps != "10"
            {
                avertit.push(anomalie(
                    "QUOTITE_SUPERIEURE",
                    Gravite::NonBloquante,
                    "S21.G00.40.013",
                    None,
                    "quotité du contrat supérieure à celle de l'entreprise",
                ));
            }
            if c.quotite_contrat_centiemes <= 0 {
                bloque(
                    "QUOTITE_NULLE",
                    "S21.G00.40.013",
                    "quotité du contrat nulle ou négative",
                );
            }
            if c.debut > dernier.unwrap_or(c.debut) {
                bloque(
                    "CONTRAT_FUTUR",
                    "S21.G00.40.001",
                    "contrat commençant après le mois déclaré",
                );
            }
        }
        for b in &i.bases {
            if !numeros.contains(b.contrat.as_str()) {
                bloque(
                    "BASE_SANS_CONTRAT",
                    "S21.G00.78.005",
                    "base rattachée à un contrat inconnu",
                );
            }
            if b.fin < b.debut || !dans_le_mois(&b.debut) || !dans_le_mois(&b.fin) {
                bloque(
                    "BASE_PERIODE",
                    "S21.G00.78.002",
                    "période de base hors du mois déclaré",
                );
            }
        }
        for k in &i.cotisations {
            if !numeros.contains(k.contrat.as_str()) {
                bloque(
                    "COTISATION_SANS_CONTRAT",
                    "S21.G00.81.006",
                    "cotisation rattachée à un contrat inconnu",
                );
            }
            if !ids.contains(&k.organisme) {
                bloque(
                    "COTISATION_ORGANISME_INCONNU",
                    "S21.G00.81.002",
                    "cotisation d'un organisme sans versement déclaré",
                );
            }
            agrege_individuel
                .entry((k.organisme.clone(), k.code.clone()))
                .and_modify(|v| *v = i64::saturating_add(*v, k.montant_centimes))
                .or_insert(k.montant_centimes);
        }
        if i.versements.is_empty() {
            bloque(
                "INDIVIDU_SANS_VERSEMENT",
                "S21.G00.50.001",
                "individu sans versement dans le mois",
            );
        }
        for v in &i.versements {
            if !dans_le_mois(&v.date) && v.date.annee == d.annee && v.date.mois < d.mois {
                avertit.push(anomalie(
                    "VERSEMENT_AVANT_MOIS",
                    Gravite::NonBloquante,
                    "S21.G00.50.001",
                    None,
                    "versement daté avant le mois déclaré",
                ));
            }
            if v.net_verse_centimes < 0 {
                bloque("NET_VERSE_NEGATIF", "S21.G00.50.004", "net versé négatif");
            }
            if let Some(p) = &v.pas {
                if p.type_taux == "99" {
                    if p.taux_centiemes != 0 || p.montant_centimes != 0 {
                        bloque(
                            "PAS_INDU_NON_NUL",
                            "S21.G00.50.009",
                            "type de taux 99 : taux et montant du PAS doivent être nuls",
                        );
                    }
                } else {
                    // montant = net fiscal × taux, à 1 euro près (le « montant soumis au PAS » n'est pas géré)
                    let attendu =
                        i128::from(v.net_fiscal_centimes) * i128::from(p.taux_centiemes) / 10_000;
                    if (attendu - i128::from(p.montant_centimes)).abs() > 100 {
                        bloque(
                            "PAS_MONTANT_INCOHERENT",
                            "S21.G00.50.009",
                            "montant du PAS différent du net fiscal multiplié par le taux",
                        );
                    }
                }
            }
            if v.remunerations.is_empty() {
                bloque(
                    "VERSEMENT_SANS_REMUNERATION",
                    "S21.G00.51.001",
                    "versement sans rémunération",
                );
            }
            for r in &v.remunerations {
                if !numeros.contains(r.contrat.as_str()) {
                    bloque(
                        "REMUNERATION_SANS_CONTRAT",
                        "S21.G00.51.010",
                        "rémunération rattachée à un contrat inconnu",
                    );
                }
                if r.fin < r.debut {
                    bloque(
                        "REMUNERATION_DATES",
                        "S21.G00.51.002",
                        "période de rémunération inversée",
                    );
                }
            }
        }
    }

    // cotisations agrégées = somme des cotisations individuelles, par organisme et code (R-RH55)
    let mut agrege: HashMap<(String, String), i64> = HashMap::new();
    for o in &d.organismes {
        for b in &o.bordereaux {
            for c in &b.cotisations {
                agrege
                    .entry((o.identifiant.clone(), c.code.clone()))
                    .and_modify(|v| *v = i64::saturating_add(*v, c.montant_centimes))
                    .or_insert(c.montant_centimes);
            }
        }
    }
    for (cle, individuel) in &agrege_individuel {
        // organisme déclaré au total seulement : rien à rapprocher, l'avertissement ci-dessous le dit
        if d.organismes.iter().any(|o| {
            o.identifiant == cle.0 && o.bordereaux.iter().all(|b| b.cotisations.is_empty())
        }) {
            continue;
        }
        match agrege.get(cle) {
            Some(a) if a == individuel => {}
            _ => bloque(
                "AGREGE_INDIVIDUEL_ECART",
                "S21.G00.23.005",
                "une cotisation agrégée ne correspond pas à la somme des cotisations individuelles",
            ),
        }
    }
    if sans_detail {
        avertit.push(anomalie(
            "BORDEREAU_SANS_DETAIL",
            Gravite::NonBloquante,
            "S21.G00.23.001",
            None,
            "les cotisations agrégées (codes types de personnel URSSAF compris) ne sont pas produites : à compléter ou vérifier avant tout dépôt réel",
        ));
    }
    an.extend(avertit);
    an
}
