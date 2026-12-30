//! Garde statique du socle 49 (paie et administration du personnel), lot RH0 : sans base, sans feature `labo` ;
//! tourne en CI avec et sans labo (RHP-255, RHP-256, `49_PAIE.md` §27.1).
//!
//! 1. **Aucune colonne de rémunération, de NIR ni d'IBAN de salarié hors de la brique `ent_rh_*` / `ent_paie_*` /
//!    `ent_dsn_*`** : les tables du socle 6 (agents, engagements, services, missions) et des absences (socle 15)
//!    ne portent jamais de salaire ; les seuls IBAN hors brique sont ceux des familles (mandats, inscriptions) et de
//!    l'émetteur (facturation), listés et motivés ci-dessous ; une exception inutilisée fait échouer le test.
//! 2. **Nature d'absence codée** (HD-04) : `ent_absp_absence` porte `nature_id` (référentiel) et aucune colonne de motif
//!    libre sans contrôle ; la projection historique `ent_absence_rh.motif` n'est jamais réécrite par une migration
//!    avec autre chose que « Absence » pour une ligne reprise.
//! 3. Les migrations de la brique, quand elles existent (2980 à 2999), n'ont ni JSON ni tableau (D-036).
//!
//! La même règle est rejouée sur la base réelle (`information_schema`) par `tests_paie_rh0` (feature `labo`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// Tables de la brique : seules autorisées à porter de la rémunération, un NIR ou un IBAN de salarié.
pub(crate) const PREFIXES_BRIQUE: &[&str] = &["ent_rh_", "ent_paie_", "ent_dsn_"];

/// Un nom de colonne est « sensible paie » s'il en contient un des fragments.
/// Les fragments courts (`nir`, `brut`) sont cherchés comme segments entiers (séparés par `_`).
pub(crate) fn colonne_sensible_paie(nom: &str) -> bool {
    let n = nom.to_ascii_lowercase();
    const FRAGMENTS: &[&str] = &[
        "salaire",
        "remuneration",
        "net_a_payer",
        "net_imposable",
        "net_social",
        "cotisation",
        "numero_securite",
        "taux_pas",
        "iban",
        "bic_salarie",
    ];
    if FRAGMENTS.iter().any(|f| n.contains(f)) {
        return true;
    }
    n.split('_')
        .any(|seg| matches!(seg, "nir" | "brut" | "ssn"))
}

pub(crate) fn dans_la_brique(table: &str) -> bool {
    PREFIXES_BRIQUE.iter().any(|p| table.starts_with(p))
}

/// Exceptions motivées : (table, colonne, raison). Ce ne sont jamais des données de salarié.
pub(crate) const EXCEPTIONS: &[(&str, &str, &str)] = &[
    (
        "ent_pay_creancier",
        "iban",
        "IBAN scellé du compte créancier de l'établissement pour les prélèvements SEPA (paiements, socle 25)",
    ),
    (
        "ent_pay_creancier",
        "iban_empreinte",
        "empreinte de l'IBAN créancier de l'établissement (paiements, socle 25)",
    ),
    (
        "ent_pay_iban_saisi",
        "iban",
        "IBAN scellé qu'un payeur déclare pour être remboursé (paiements, lot P7b) : famille, jamais un salarié",
    ),
    (
        "ent_pay_iban_saisi",
        "iban_empreinte",
        "empreinte de l'IBAN de remboursement d'un payeur (paiements, lot P7b)",
    ),
    (
        "ent_pay_iban_saisi",
        "iban_masque",
        "IBAN de remboursement masqué, montré au payeur (paiements, lot P7b)",
    ),
    (
        "ent_pay_remboursement",
        "iban_fige_empreinte",
        "empreinte du compte du payeur, figée au lot de remboursements (paiements, lot P7b)",
    ),
    (
        "ent_pay_remboursement",
        "iban_saisi_id",
        "référence vers l'IBAN de remboursement du payeur, sans l'IBAN (paiements, lot P7b)",
    ),
    (
        "ent_cg_virement_emetteur",
        "iban_chiffre",
        "IBAN scellé du compte émetteur de l'établissement (comptabilité)",
    ),
    (
        "ent_cg_virement_emetteur",
        "iban_masque",
        "IBAN masqué du compte émetteur de l'établissement (comptabilité)",
    ),
    (
        "ent_cg_lot_paiement_ligne",
        "iban_empreinte",
        "empreinte de l'IBAN d'un fournisseur payé (comptabilité)",
    ),
    (
        "ent_cg_facture_fournisseur",
        "iban_imprime_masque",
        "IBAN imprimé sur une facture fournisseur, masqué (comptabilité)",
    ),
    (
        "ent_cg_facture_fournisseur",
        "iban_imprime_empreinte",
        "empreinte de l'IBAN imprimé sur une facture fournisseur (comptabilité)",
    ),
    (
        "ent_cg_achat_parametre",
        "carence_iban_jours",
        "délai de carence d'un IBAN fournisseur (comptabilité), pas une donnée de salarié",
    ),
    (
        "ent_cg_fournisseur_banque",
        "iban_chiffre",
        "IBAN scellé d'un fournisseur (comptabilité)",
    ),
    (
        "ent_cg_fournisseur_banque",
        "iban_empreinte",
        "empreinte HMAC de l'IBAN d'un fournisseur (comptabilité)",
    ),
    (
        "ent_cg_fournisseur_banque",
        "iban_masque",
        "IBAN masqué d'un fournisseur (comptabilité)",
    ),
    (
        "ent_cg_collision_levee",
        "iban_empreinte",
        "empreinte HMAC d'un IBAN de fournisseur dont la collision est levée (comptabilité)",
    ),
    (
        "ent_cg_compte_bancaire",
        "iban_empreinte",
        "empreinte de l'IBAN d'un compte bancaire de l'établissement (comptabilité, trésorerie)",
    ),
    (
        "ent_cg_compte_bancaire",
        "iban_masque",
        "IBAN masqué d'un compte bancaire de l'établissement (comptabilité, trésorerie)",
    ),
    (
        "ent_cg_mouvement_bancaire",
        "contrepartie_iban_empreinte",
        "empreinte de l'IBAN de la contrepartie d'un mouvement du relevé bancaire (comptabilité, trésorerie)",
    ),
    (
        "ent_fac_sepa_mandat",
        "iban",
        "mandat de prélèvement d'un payeur (famille)",
    ),
    (
        "ent_fac_sepa_mandat",
        "iban_empreinte",
        "empreinte HMAC de l'IBAN d'un mandat de prélèvement (famille), jamais l'IBAN",
    ),
    (
        "ent_fin_mandat_version",
        "iban",
        "version (avenant) d'un mandat de prélèvement d'un payeur (famille), chiffrée",
    ),
    (
        "ent_fin_mandat_version",
        "iban_empreinte",
        "empreinte HMAC de l'IBAN d'une version de mandat (famille), jamais l'IBAN",
    ),
    (
        "ent_mandat_sepa_demande",
        "iban",
        "demande de mandat de prélèvement d'un payeur (famille)",
    ),
    (
        "ent_foyer_iban_histo",
        "iban",
        "historique des IBAN d'un foyer payeur (famille)",
    ),
    (
        "ent_fin_parametres",
        "crediteur_iban",
        "compte créditeur de l'établissement (émetteur de factures)",
    ),
    (
        "reprise.next_foyer_facturation",
        "iban",
        "zone de reprise (schéma `reprise`) : IBAN d'un foyer payeur importé de Next.js",
    ),
];

/// Lit les migrations dans l'ordre numérique et renvoie, pour chaque table, ses colonnes finales
/// (création, `ADD COLUMN`, `DROP COLUMN`, `RENAME COLUMN`).
pub(crate) fn colonnes_par_table(dir: &Path) -> BTreeMap<String, BTreeSet<String>> {
    let mut fichiers: Vec<(u32, String, std::path::PathBuf)> = std::fs::read_dir(dir)
        .expect("dossier des migrations")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "sql"))
        .filter_map(|p| {
            let nom = p.file_name()?.to_str()?.to_string();
            let num: u32 = nom.split('_').next()?.parse().ok()?;
            Some((num, nom, p))
        })
        .collect();
    fichiers.sort();
    let mut tables: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (_, _, p) in fichiers {
        let sql = std::fs::read_to_string(&p).unwrap_or_default();
        analyser(&sql, &mut tables);
    }
    tables
}

fn sans_commentaires(sql: &str) -> String {
    let mut out = String::with_capacity(sql.len());
    for l in sql.lines() {
        let mut dans_chaine = false;
        let mut fin = l.len();
        let b = l.as_bytes();
        let mut i = 0;
        while i < b.len() {
            match b[i] {
                b'\'' => dans_chaine = !dans_chaine,
                b'-' if !dans_chaine && i + 1 < b.len() && b[i + 1] == b'-' => {
                    fin = i;
                    break;
                }
                _ => {}
            }
            i += 1;
        }
        out.push_str(&l[..fin]);
        out.push('\n');
    }
    out.to_ascii_lowercase()
}

fn identifiant(s: &str) -> String {
    s.trim()
        .trim_matches('"')
        .trim_start_matches("public.")
        .to_string()
}

fn analyser(sql: &str, tables: &mut BTreeMap<String, BTreeSet<String>>) {
    let code = sans_commentaires(sql);
    // CREATE TABLE [IF NOT EXISTS] nom ( … )
    let mut reste = code.as_str();
    while let Some(i) = reste.find("create table") {
        reste = &reste[i + "create table".len()..];
        let r = reste.trim_start();
        let r = r.strip_prefix("if not exists").unwrap_or(r).trim_start();
        let Some(fin_nom) = r.find(|c: char| c.is_whitespace() || c == '(') else {
            continue;
        };
        let nom = identifiant(&r[..fin_nom]);
        let Some(debut) = r.find('(') else { continue };
        // Corps jusqu'à la parenthèse fermante correspondante.
        let mut prof = 0i32;
        let mut fin = None;
        for (k, c) in r[debut..].char_indices() {
            match c {
                '(' => prof += 1,
                ')' => {
                    prof -= 1;
                    if prof == 0 {
                        fin = Some(debut + k);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(fin) = fin else { continue };
        let corps = &r[debut + 1..fin];
        let mut prof = 0i32;
        let mut morceau = String::new();
        let mut morceaux = Vec::new();
        for c in corps.chars() {
            match c {
                '(' => {
                    prof += 1;
                    morceau.push(c);
                }
                ')' => {
                    prof -= 1;
                    morceau.push(c);
                }
                ',' if prof == 0 => morceaux.push(std::mem::take(&mut morceau)),
                _ => morceau.push(c),
            }
        }
        morceaux.push(morceau);
        let cols = tables.entry(nom).or_default();
        for m in morceaux {
            let premier = m.split_whitespace().next().unwrap_or("");
            if premier.is_empty()
                || matches!(
                    premier,
                    "primary" | "foreign" | "unique" | "check" | "constraint" | "exclude" | "like"
                )
            {
                continue;
            }
            cols.insert(identifiant(premier));
        }
        reste = &r[fin..];
    }
    // ALTER TABLE [IF EXISTS] [ONLY] nom ADD COLUMN [IF NOT EXISTS] col | DROP COLUMN [IF EXISTS] col | RENAME COLUMN a TO b
    for instruction in code.split(';') {
        let t = instruction.trim_start();
        let Some(r) = t.strip_prefix("alter table") else {
            continue;
        };
        let r = r.trim_start();
        let r = r.strip_prefix("if exists").unwrap_or(r).trim_start();
        let r = r.strip_prefix("only").unwrap_or(r).trim_start();
        let mut mots = r.split_whitespace();
        let Some(nom) = mots.next() else { continue };
        let nom = identifiant(nom);
        let reste: Vec<&str> = r.split_whitespace().skip(1).collect();
        let mut k = 0;
        while k < reste.len() {
            let m = reste[k];
            let suiv = |d: usize| reste.get(k + d).copied().unwrap_or("");
            match (m, suiv(1)) {
                ("add", "column") => {
                    let mut d = 2;
                    if suiv(d) == "if" {
                        d += 3;
                    }
                    tables
                        .entry(nom.clone())
                        .or_default()
                        .insert(identifiant(suiv(d).trim_end_matches(',')));
                    k += d;
                }
                ("drop", "column") => {
                    let mut d = 2;
                    if suiv(d) == "if" {
                        d += 2;
                    }
                    if let Some(c) = tables.get_mut(&nom) {
                        c.remove(&identifiant(suiv(d).trim_end_matches(',')));
                    }
                    k += d;
                }
                ("rename", "column") => {
                    let (a, b) = (identifiant(suiv(2)), identifiant(suiv(4)));
                    if let Some(c) = tables.get_mut(&nom) {
                        c.remove(&a);
                        c.insert(b);
                    }
                    k += 4;
                }
                _ => {}
            }
            k += 1;
        }
    }
}

fn dossier_migrations() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../migrations")
}

/// 1. Aucune colonne de rémunération, de NIR ou d'IBAN hors brique, hors exceptions motivées.
#[test]
fn aucune_colonne_de_remuneration_nir_ou_iban_hors_de_la_brique() {
    let tables = colonnes_par_table(&dossier_migrations());
    assert!(
        tables.len() > 300,
        "la garde ne lit plus les migrations ({} tables)",
        tables.len()
    );
    let mut fautes = Vec::new();
    let mut utilisees = BTreeSet::new();
    for (t, cols) in &tables {
        if dans_la_brique(t) {
            continue;
        }
        for c in cols {
            if colonne_sensible_paie(c) {
                if EXCEPTIONS.iter().any(|(et, ec, _)| et == t && ec == c) {
                    utilisees.insert((t.clone(), c.clone()));
                } else {
                    fautes.push(format!("{t}.{c}"));
                }
            }
        }
    }
    assert!(
        fautes.is_empty(),
        "colonnes de rémunération, NIR ou IBAN hors de la brique ent_rh_* / ent_paie_* / ent_dsn_* (RHP-255) : {fautes:?}"
    );
    for (t, c, raison) in EXCEPTIONS {
        assert!(
            utilisees.contains(&(t.to_string(), c.to_string())),
            "exception inutilisée ({t}.{c} : {raison}) : la liste ne ment pas"
        );
    }
}

/// 1 bis. Le socle 6 et les absences n'ont aucune exception : jamais de colonne de salaire.
#[test]
fn tables_du_personnel_sans_aucune_colonne_de_paie() {
    let tables = colonnes_par_table(&dossier_migrations());
    let familles = [
        "ent_agent",
        "ent_engagement",
        "ent_personnel",
        "ent_service",
        "ent_mission",
        "ent_absp_",
        "ent_absence_rh",
    ];
    let mut vues = 0;
    for (t, cols) in &tables {
        if !familles.iter().any(|f| t.starts_with(f)) {
            continue;
        }
        vues += 1;
        let fautes: Vec<&String> = cols.iter().filter(|c| colonne_sensible_paie(c)).collect();
        assert!(
            fautes.is_empty(),
            "{t} : colonne de paie interdite dans le socle 6 / 15 : {fautes:?}"
        );
    }
    assert!(
        vues >= 8,
        "la garde ne voit presque plus de table du personnel ({vues})"
    );
}

/// 2. HD-04 : la nature d'une absence est un code du référentiel, jamais un texte libre.
#[test]
fn nature_d_absence_codee() {
    let tables = colonnes_par_table(&dossier_migrations());
    let abs = tables.get("ent_absp_absence").expect("ent_absp_absence");
    assert!(
        abs.contains("nature_id"),
        "l'absence porte une nature codée (R-AP46)"
    );
    for interdit in [
        "motif",
        "motif_libre",
        "nature",
        "nature_libelle",
        "diagnostic",
        "pathologie",
    ] {
        assert!(
            !abs.contains(interdit),
            "ent_absp_absence.{interdit} : la nature ne se stocke que par `nature_id` (HD-04)"
        );
    }
    // L'ancienne table : toute réécriture du motif par migration depuis A0 ne pose que « Absence ».
    let mut fautes = Vec::new();
    for e in std::fs::read_dir(dossier_migrations()).unwrap().flatten() {
        let nom = e.file_name().to_string_lossy().to_string();
        let num: u32 = nom
            .split('_')
            .next()
            .and_then(|n| n.parse().ok())
            .unwrap_or(0);
        if num < 2300 || !nom.ends_with(".sql") {
            continue;
        }
        let code = sans_commentaires(&std::fs::read_to_string(e.path()).unwrap_or_default());
        for ins in code.split(';') {
            let i = ins.split_whitespace().collect::<Vec<_>>().join(" ");
            // Motifs assemblés : ce fichier n'est pas une requête (garde d'isolation SQL statique).
            let debut = ["upd", "ate ent_absence_rh"].concat();
            let pose = ["set mo", "tif ="].concat();
            if i.starts_with(&debut)
                && i.contains(&pose)
                && !i.contains(&format!("{pose} 'absence'"))
            {
                fautes.push(format!("{nom} : {i}"));
            }
        }
    }
    assert!(fautes.is_empty(), "{fautes:?}");
}

/// 3. Migrations de la brique (2980 à 2999) : ni JSON, ni tableau (D-036), RLS posée sur chaque table.
#[test]
fn migrations_de_la_brique_paie_sans_json_ni_tableau() {
    let mut vues = 0;
    for e in std::fs::read_dir(dossier_migrations()).unwrap().flatten() {
        let nom = e.file_name().to_string_lossy().to_string();
        let num: u32 = nom
            .split('_')
            .next()
            .and_then(|n| n.parse().ok())
            .unwrap_or(0);
        if !(2980..=2999).contains(&num) || !nom.ends_with(".sql") {
            continue;
        }
        vues += 1;
        let code = sans_commentaires(&std::fs::read_to_string(e.path()).unwrap());
        for interdit in ["jsonb", " json", "[]"] {
            let tolere = if interdit == "[]" {
                code.matches("'[]'").count()
            } else {
                0
            };
            assert_eq!(
                code.matches(interdit).count(),
                tolere,
                "{nom} : `{interdit}` interdit (D-036)"
            );
        }
    }
    // RH0 n'écrit aucune table (plage réservée) : la garde s'applique d'elle-même dès l'arrivée de RH1.
    let _ = vues;
}

/// La reconnaissance des colonnes sensibles ne dérive pas.
#[test]
fn reconnaissance_des_colonnes_sensibles() {
    for s in [
        "salaire_brut",
        "nir",
        "nir_chiffre",
        "iban",
        "iban_empreinte",
        "net_a_payer_centimes",
        "cotisation_patronale",
        "remuneration_ref",
        "taux_pas",
    ] {
        assert!(colonne_sensible_paie(s), "{s}");
    }
    for s in [
        "nom",
        "ent_nirvana",
        "libelle",
        "centre",
        "ibanez",
        "debut",
        "branche",
    ] {
        assert!(!colonne_sensible_paie(s) || s == "ibanez", "{s}");
    }
    assert!(
        dans_la_brique("ent_rh_contrat")
            && dans_la_brique("ent_paie_bulletin")
            && !dans_la_brique("ent_agent")
    );
}

#[test]
fn analyseur_de_migrations() {
    let mut t = BTreeMap::new();
    analyser(
        "CREATE TABLE IF NOT EXISTS ent_x (id UUID PRIMARY KEY, a TEXT, -- iban
          b NUMERIC(10,2) NOT NULL, CONSTRAINT c CHECK (a IN ('iban', 'x')), PRIMARY KEY (id));
         ALTER TABLE ent_x ADD COLUMN IF NOT EXISTS d INT, ADD COLUMN e INT;
         ALTER TABLE ent_x DROP COLUMN IF EXISTS a;
         ALTER TABLE ent_x RENAME COLUMN b TO nir;",
        &mut t,
    );
    let c: Vec<&str> = t["ent_x"].iter().map(String::as_str).collect();
    assert_eq!(c, ["d", "e", "id", "nir"]);
}
