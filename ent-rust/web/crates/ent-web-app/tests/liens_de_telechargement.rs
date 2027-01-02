//! Le cookie de session web n'est lu que sous `/web/api` : un lien de téléchargement qui vise directement une route
//! d'`ent-api` part sans session et échoue. Ce test relit les sources et refuse :
//! 1. tout `<a … download>` dont l'adresse n'a pas été vérifiée ici (liste ci-dessous) ;
//! 2. toute adresse écrite en dur vers un fichier sans le préfixe `/web/api`.

use std::path::{Path, PathBuf};

/// Expressions `href` admises sur un lien `download`, avec la raison : chacune donne une adresse sous `/web/api`
/// (le contrôle 2 et les tests unitaires le vérifient) ou une adresse `data:` fabriquée dans le navigateur.
const ADRESSES_VERIFIEES: &[&str] = &[
    // Test de `ent-web-api::postbac_cpge`.
    "adresse_liste_universite(unite, annee)",
    // Dossier transmis : `/public/…` sans session, hors du relais (qui exige le cookie), ouvert par un lien à 256 bits.
    "archive_publique.get_value()",
    "adresse_planning_colloscope(c.id, qui)",
    "adresse_attestation_cpge(a.id)",
    "adresse_mon_planning_cpge()",
    "ent_web_api::adresse_mon_planning_colleur()",
    // `data:` fabriquée sur place par `courriers/serie.rs::pdf`.
    "pdf(g)",
    "pdf(&d.pdf_base64)",
    "lien_archive_mes_bulletins()", // préfixe du relais
    "lien_telechargement(&r.contenu_csv, \"text/csv\")", // `data:` fabriquée par `finances_grilles/modele.rs`
    "lien_telechargement(modele::MODELE_MANIFESTE, \"text/csv\")", // `data:` fabriquée par `finances_grilles/modele.rs`
    "adresse",                    // `data:` CSV fabriqué par `espace_elu.rs::adresse_csv`
    "lien",                       // `data:` (FEC, grilles, virement) ou `lien_pdf_mon_bulletin`
    "href",                       // `data:` (exports de la facturation)
    "export",                     // `lien_export_coffre`
    "ics",                        // littéral `/web/api/agenda/…` (contrôle 2)
    "modele_tableur", // `data:` CSV fabriqué par `reprise_fichiers/modele.rs::adresse_csv`
    "dictionnaire",   // `data:` CSV fabriqué par `reprise_fichiers/modele.rs::adresse_csv`
    "ADRESSE_EXPORT_BOURSES_CSV", // `/web/api/assiduite/export/…`
    "adresse_export_employeur(id, d, f)", // test de `ent-web-api`
    "adresse_export_signalement(id, \"pdf\")", // test de `ent-web-api`
    "adresse_export_signalement(id, \"csv\")", // test de `ent-web-api`
    "move || lien_registre_pdf(&etat.get(), a_notifier.get())", // test de `modele`
    "pdf_appel_internat", // littéral `/web/api/internat/appels/{id}/pdf` (`internat/mod.rs`)
    "lien_fiche_pdf(v.id)", // test de `modele`
    "ent_web_api::lien_fichier_dsn(id)", // préfixe du relais, test de `ent-web-api`
    "ent_web_api::lien_fichier_duerp(id)", // préfixe du relais, test de `ent-web-api`
    "ent_web_api::lien_preuve_diffusion(id)", // test de `ent-web-api`
    "chemin_fichier(dossier_id, &p.code)", // pièces d'inscription (contrôle 2)
    "move || adresse_export_autorite(&organisateur.get())", // test de `ent-web-api`
    "lien_justificatif_crous(id)", // préfixe du relais (`ent-web-api::postbac_crous`)
    "lien_campagne_entreprises(c)", // préfixe du relais (`ent-web-api::apprentissage_qualite`)
    "lien_remerciement_taxe(id)", // préfixe du relais (`ent-web-api::apprentissage_qualite`)
    "ent_web_api::lien_export_attentes(id)", // préfixe du relais (`ent-web-api::publications_attentes`)
    "fichier", // `data:` CSV fabriqué par `adresse_donnees_csv` (heures_structure/listes.rs)
    // Lien rendu par le serveur : relatif, `adresse_signee` lui ajoute le préfixe du relais ; signé du stockage, pris tel quel.
    "session::client().adresse_signee(&url)",
    // `data:` fabriquées par `cdi/modele.rs::adresse_fichier` (test de `modele`).
    "ticket",
    "avis_de_somme_data",
    "export_pertes_csv(&l)",
    "bilan_data",
    "registre_data",
    // `data:` fabriquée par `materiel/suivi.rs::export_immobilises` (test du module).
    "immobilises_data",
];

/// Une adresse écrite sur place sous `/web/api`, ou un contenu `data:`, se vérifie d'elle-même.
fn adresse_evidente(h: &str) -> bool {
    [
        "\"/web/api/",
        "format!(\"/web/api/",
        "move || format!(\"/web/api/",
        "format!(\"data:",
    ]
    .iter()
    .any(|d| h.starts_with(d))
}

fn sources(racine: &Path, sortie: &mut Vec<PathBuf>) {
    for entree in std::fs::read_dir(racine).expect("dossier des sources") {
        let chemin = entree.expect("entrée").path();
        if chemin.is_dir() {
            sources(&chemin, sortie);
        } else if chemin.extension().is_some_and(|e| e == "rs") {
            sortie.push(chemin);
        }
    }
}

fn toutes_les_sources() -> Vec<PathBuf> {
    let app = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut v = Vec::new();
    for dossier in ["src", "../ent-web-api/src", "../ent-web-ui/src"] {
        sources(&app.join(dossier), &mut v);
    }
    v
}

/// Les balises `<a …>` d'un source de vue, jusqu'au `>` qui les ferme (hors chaînes, parenthèses et accolades).
fn balises_a(source: &str) -> Vec<&str> {
    let mut v = Vec::new();
    for (debut, _) in source.match_indices("<a ") {
        let (mut profondeur, mut chaine, mut echappe) = (0i32, false, false);
        for (i, c) in source[debut..].char_indices() {
            match c {
                _ if echappe => echappe = false,
                '\\' if chaine => echappe = true,
                '"' => chaine = !chaine,
                '(' | '{' | '[' if !chaine => profondeur += 1,
                ')' | '}' | ']' if !chaine => profondeur -= 1,
                '>' if !chaine && profondeur == 0 && i > 0 => {
                    v.push(&source[debut..debut + i]);
                    break;
                }
                _ => {}
            }
        }
    }
    v
}

/// Valeur de l'attribut `href` : jusqu'au premier blanc hors chaînes et parenthèses (ou `move || expr(...)`).
fn href(balise: &str) -> Option<String> {
    let reste = &balise[balise.find("href=")? + 5..];
    let (mut profondeur, mut chaine) = (0i32, false);
    let prefixe = if reste.starts_with("move || ") { 8 } else { 0 };
    for (i, c) in reste.char_indices().skip(prefixe) {
        match c {
            '"' => chaine = !chaine,
            '(' | '{' if !chaine => profondeur += 1,
            ')' | '}' if !chaine => profondeur -= 1,
            c if c.is_whitespace() && !chaine && profondeur == 0 => {
                return Some(reste[..i].to_string())
            }
            _ => {}
        }
    }
    Some(reste.to_string())
}

#[test]
fn tout_lien_de_telechargement_a_une_adresse_verifiee() {
    let mut refus = Vec::new();
    let mut vus = 0;
    for f in toutes_les_sources() {
        let source = std::fs::read_to_string(&f).expect("source lisible");
        for balise in balises_a(&source) {
            // Attribut `download` seul ou avec valeur, pas le mot dans un libellé (il est après `>`).
            if !balise
                .split_whitespace()
                .any(|m| m == "download" || m.starts_with("download="))
            {
                continue;
            }
            vus += 1;
            match href(balise) {
                Some(h) if adresse_evidente(&h) || ADRESSES_VERIFIEES.contains(&h.as_str()) => {}
                h => refus.push(format!("{} : href={h:?}", f.display())),
            }
        }
    }
    assert!(vus >= 15, "le test ne voit plus les liens ({vus})");
    assert!(
        refus.is_empty(),
        "lien(s) de téléchargement non vérifié(s) : l'adresse doit commencer par /web/api (ou être `data:`), \
         puis s'ajouter à ADRESSES_VERIFIEES.\n{}",
        refus.join("\n")
    );
}

/// Une adresse de fichier écrite en dur (`"/…​.csv"`, `.pdf`, `.zip`, `.ics`, `/ics`, `/pdf`, `/fichier`) doit passer
/// par le relais. Les appels de l'API (`self.appel(…)`, `self.url(…)`) ajoutent eux-mêmes le préfixe : ignorés.
#[test]
fn aucune_adresse_de_fichier_en_dur_hors_du_relais() {
    const FINS: [&str; 8] = [
        ".csv", ".pdf", ".zip", ".ics", ".xlsx", "/ics", "/pdf", "/fichier",
    ];
    let mut refus = Vec::new();
    for f in toutes_les_sources() {
        let source = std::fs::read_to_string(&f).expect("source lisible");
        // Les modules de test comparent des chemins : ils ne sont pas des liens.
        let code = source.split("#[cfg(test)]").next().unwrap_or_default();
        let lignes: Vec<&str> = code.lines().collect();
        for (n, ligne) in lignes.iter().enumerate() {
            let avant = lignes[n.saturating_sub(3)..=n].join(" ");
            if ligne.trim_start().starts_with("//")
                || [
                    "self.",
                    "appel",
                    "Methode::",
                    "absp_csv",
                    "adresse_complete",
                    "calendrier",
                ]
                .iter()
                .any(|m| avant.contains(m))
            {
                continue;
            }
            for (i, morceau) in ligne.split('"').enumerate() {
                let chemin = morceau.split('?').next().unwrap_or_default();
                if i % 2 == 1
                    && chemin.starts_with('/')
                    && !chemin.starts_with("/web/api/")
                    && FINS.iter().any(|fin| chemin.ends_with(fin))
                {
                    refus.push(format!("{}:{} : {morceau}", f.display(), n + 1));
                }
            }
        }
    }
    assert!(
        refus.is_empty(),
        "adresse(s) de fichier sans /web/api :\n{}",
        refus.join("\n")
    );
}

/// Une adresse rendue par le serveur (lien signé court) est relative à `ent-api` : sans `adresse_signee`, elle part sans
/// le préfixe `/web/api`, donc sans session (401). Les deux contrôles ci-dessus ne voyaient pas ces adresses, qui ne sont
/// ni des `<a download>` ni des chaînes écrites en dur.
#[test]
fn aucune_adresse_rendue_par_le_serveur_ouverte_sans_le_relais() {
    let mut refus = Vec::new();
    for f in toutes_les_sources() {
        let source = std::fs::read_to_string(&f).expect("source lisible");
        for (n, ligne) in source.lines().enumerate() {
            let ouvre = ligne.contains("ouvrir_adresse(") || ligne.contains("lien.set(Some(");
            if ouvre && ligne.contains(".url)") && !ligne.contains("adresse_signee") {
                refus.push(format!("{}:{} : {}", f.display(), n + 1, ligne.trim()));
            }
        }
    }
    assert!(
        refus.is_empty(),
        "adresse(s) du serveur ouverte(s) sans `adresse_signee` :\n{}",
        refus.join("\n")
    );
}
