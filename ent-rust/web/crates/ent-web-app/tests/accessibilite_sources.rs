//! Contrôle automatique d'accessibilité (RGAA 4.1) des sources des écrans : défauts détectables sans navigateur.
//! Il complète axe-core (parcours navigateur) mais ne le remplace pas ; voir `docs/FRONTEND_LEPTOS.md` § 6.

use std::fs;
use std::path::{Path, PathBuf};

fn fichiers_rs(dossier: &Path, sortie: &mut Vec<PathBuf>) {
    for e in fs::read_dir(dossier).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            fichiers_rs(&p, sortie);
        } else if p.extension().is_some_and(|x| x == "rs") {
            sortie.push(p);
        }
    }
}

fn sources() -> Vec<(String, String)> {
    let racine = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut v = Vec::new();
    fichiers_rs(&racine, &mut v);
    v.sort();
    v.into_iter()
        .map(|p| {
            let nom = p.strip_prefix(&racine).unwrap().display().to_string();
            (nom, fs::read_to_string(&p).unwrap())
        })
        .collect()
}

fn est_commentaire(s: &str, pos: usize) -> bool {
    let debut = s[..pos].rfind('\n').map_or(0, |i| i + 1);
    s[debut..pos].trim_start().starts_with("//")
}

/// Texte d'une balise ouvrante à partir de `pos` (jusqu'au `>` hors accolades).
fn balise(s: &str, pos: usize) -> &str {
    let o = s.as_bytes();
    let (mut j, mut prof) = (pos + 1, 0i32);
    while j < o.len() {
        match o[j] {
            b'{' => prof += 1,
            b'}' => prof -= 1,
            b'>' if prof == 0 && !matches!(o[j - 1], b'-' | b'=') => break,
            _ => {}
        }
        j += 1;
    }
    &s[pos..(j + 1).min(s.len())]
}

fn ligne(s: &str, pos: usize) -> usize {
    s[..pos].matches('\n').count() + 1
}

fn occurrences<'a>(s: &'a str, motif: &'a str) -> impl Iterator<Item = usize> + 'a {
    s.match_indices(motif)
        .map(|(i, _)| i)
        .filter(move |&i| !est_commentaire(s, i))
}

fn verifier(nom_regle: &str, defauts: Vec<String>) {
    assert!(
        defauts.is_empty(),
        "RGAA — {nom_regle} : {} défaut(s)\n{}",
        defauts.len(),
        defauts.join("\n")
    );
}

#[test]
fn cellules_d_en_tete_avec_portee() {
    // RGAA 5.7
    let mut d = vec![];
    for (f, s) in sources() {
        for i in occurrences(&s, "<th") {
            let suite = s.as_bytes().get(i + 3).copied();
            if matches!(suite, Some(b' ' | b'>')) && !balise(&s, i).contains("scope=") {
                d.push(format!("{f}:{} <th> sans scope", ligne(&s, i)));
            }
        }
    }
    verifier("5.7 en-têtes de tableau", d);
}

#[test]
fn tableaux_avec_titre() {
    // RGAA 5.4 : un tableau de données a un titre (<caption>, éventuellement masqué visuellement)
    let mut d = vec![];
    for (f, s) in sources() {
        for i in occurrences(&s, "<table") {
            let fin = (i + 600).min(s.len());
            let fin = (fin..=s.len())
                .find(|&k| s.is_char_boundary(k))
                .unwrap_or(s.len());
            if !s[i..fin].contains("<caption") && !balise(&s, i).contains("aria-label") {
                d.push(format!("{f}:{} <table> sans <caption>", ligne(&s, i)));
            }
        }
    }
    verifier("5.4 titre de tableau", d);
}

#[test]
fn champs_etiquetes() {
    // RGAA 11.1 : chaque champ a une étiquette (for/id, aria-label, aria-labelledby ou enveloppe <label>)
    let mut d = vec![];
    for (f, s) in sources() {
        for motif in ["<input", "<select", "<textarea"] {
            for i in occurrences(&s, motif) {
                let b = balise(&s, i);
                if b.contains("type=\"hidden\"") || b.contains("aria-label") || b.contains("id=") {
                    continue;
                }
                let debut = (i.saturating_sub(300)..=i)
                    .find(|&k| s.is_char_boundary(k))
                    .unwrap_or(i);
                let avant = &s[debut..i];
                let dans_label = avant
                    .rfind("<label")
                    .is_some_and(|a| avant.rfind("</label>").is_none_or(|c| c < a));
                if !dans_label {
                    d.push(format!("{f}:{} {motif}> sans étiquette", ligne(&s, i)));
                }
            }
        }
    }
    verifier("11.1 étiquettes de champs", d);
}

#[test]
fn liens_nouvel_onglet_annonces() {
    // RGAA 13.2 : l'ouverture dans un nouvel onglet est annoncée
    let mut d = vec![];
    for (f, s) in sources() {
        for i in occurrences(&s, "target=\"_blank\"") {
            let debut = (i.saturating_sub(1200)..=i)
                .find(|&k| s.is_char_boundary(k))
                .unwrap_or(i);
            let fin = (i + 400..=s.len())
                .find(|&k| s.is_char_boundary(k))
                .unwrap_or(s.len());
            let voisinage = &s[debut..fin];
            if !voisinage.contains("nouvel onglet") || !voisinage.contains("noopener") {
                d.push(format!(
                    "{f}:{} lien target=_blank sans « nouvel onglet » ou sans noopener",
                    ligne(&s, i)
                ));
            }
        }
    }
    verifier("13.2 nouvel onglet", d);
}

#[test]
fn images_avec_alternative_et_pas_de_tabindex_positif() {
    // RGAA 1.1 et 12.8
    let mut d = vec![];
    for (f, s) in sources() {
        for i in occurrences(&s, "<img") {
            if !balise(&s, i).contains("alt=") {
                d.push(format!("{f}:{} <img> sans alt", ligne(&s, i)));
            }
        }
        for n in 1..=9 {
            for i in occurrences(&s, &format!("tabindex=\"{n}\"")) {
                d.push(format!("{f}:{} tabindex positif", ligne(&s, i)));
            }
        }
    }
    verifier("1.1 alternatives, 12.8 ordre de tabulation", d);
}

#[test]
fn classes_de_boutons_existantes() {
    // Une classe inexistante (`ui-bouton`) rendait des liens-boutons sans style ni cible tactile.
    let mut d = vec![];
    for (f, s) in sources() {
        for i in occurrences(&s, "ui-bouton") {
            d.push(format!(
                "{f}:{} classe `ui-bouton` inexistante (utiliser `ui-btn ui-btn--…`)",
                ligne(&s, i)
            ));
        }
    }
    verifier("classes de boutons", d);
}

/// La politique de sécurité (`style-src 'self'`) jette tout style écrit dans la page : la mise en forme passe par une classe de
/// la feuille de style (ou, pour un dessin, par un attribut SVG comme `width`).
#[test]
fn aucun_style_en_ligne() {
    // Pages téléchargées puis ouvertes depuis le poste : elles ne passent pas par la politique du site.
    const A_IMPRIMER: [&str; 2] = [
        "modules/agenda/reunions_complements.rs",
        "modules/agenda/soiree.rs",
    ];
    let mut d = vec![];
    let mut tout = sources();
    let ui = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ent-web-ui/src");
    let mut chemins = Vec::new();
    fichiers_rs(&ui, &mut chemins);
    tout.extend(
        chemins
            .into_iter()
            .map(|p| (p.display().to_string(), fs::read_to_string(&p).unwrap())),
    );
    for (f, s) in tout {
        for motif in ["style=", "style:", "<style", "set_attribute(\"style\""] {
            if motif == "<style" && A_IMPRIMER.contains(&f.as_str()) {
                continue;
            }
            for i in occurrences(&s, motif) {
                // `?style=` dans une adresse ou `mon_style:` ne sont pas des attributs.
                let avant = s[..i].chars().next_back();
                let attribut = motif.starts_with('<')
                    || motif.starts_with('s') && motif.contains('(')
                    || avant.is_none_or(char::is_whitespace);
                if attribut {
                    d.push(format!(
                        "{f}:{} style en ligne : utiliser une classe",
                        ligne(&s, i)
                    ));
                }
            }
        }
    }
    assert!(
        d.is_empty(),
        "{} style(s) en ligne\n{}",
        d.len(),
        d.join("\n")
    );
}
