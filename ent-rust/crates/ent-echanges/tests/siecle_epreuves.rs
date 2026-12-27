//! Épreuves du lecteur SIECLE sur des fichiers entièrement fictifs.

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use ent_echanges::siecle::{
    decoder_xml, lire, vers_csv_scolia, ErreurSiecle, FichiersSiecle, LectureSiecle,
};

fn eleves(parametres: &str, corps: &str) -> String {
    format!(
        "<BEE_ELEVES><PARAMETRES>{parametres}</PARAMETRES><DONNEES><ELEVES>{corps}</ELEVES></DONNEES></BEE_ELEVES>"
    )
}

fn responsables(parametres: &str, personnes: &str, liens: &str) -> String {
    format!(
        "<BEE_RESPONSABLES><PARAMETRES>{parametres}</PARAMETRES><DONNEES><PERSONNES>{personnes}</PERSONNES><RESPONSABLES>{liens}</RESPONSABLES></DONNEES></BEE_RESPONSABLES>"
    )
}

fn lu(e: &str, r: Option<&str>) -> LectureSiecle {
    lire(&FichiersSiecle {
        eleves: e,
        responsables: r,
    })
    .unwrap()
}

const ELEVE: &str = r#"<ELEVE ELEVE_ID="1"><NOM_DE_FAMILLE>Le Goff-N'Diaye</NOM_DE_FAMILLE><PRENOM>Anaïs</PRENOM><DATE_NAISS>03/04/2014</DATE_NAISS></ELEVE>"#;

/// Le code établissement s'écrit `UAJ` dans les fichiers nationaux (le lecteur STS-web l'accepte
/// déjà) : sans le lire, le garde-fou « autre établissement » ne s'applique pas.
#[test]
fn uaj_lue_comme_uai() {
    let l = lu(&eleves("<UAJ>0123456a</UAJ>", ELEVE), None);
    assert_eq!(l.rapport.uai.as_deref(), Some("0123456A"));
    let r = responsables(
        "<UAJ>0999999Z</UAJ>",
        r#"<PERSONNE PERSONNE_ID="P"><NOM_USAGE>X</NOM_USAGE></PERSONNE>"#,
        "",
    );
    assert!(matches!(
        lire(&FichiersSiecle {
            eleves: &eleves("<UAJ>0123456A</UAJ>", ELEVE),
            responsables: Some(&r)
        }),
        Err(ErreurSiecle::FichierInattendu(_))
    ));
}

/// Des responsables d'une autre année (identifiants SIECLE stables d'une année à l'autre) ne
/// doivent pas apporter leurs droits périmés aux élèves de l'année.
#[test]
fn responsables_d_une_autre_annee_refuses() {
    let r = responsables(
        "<ANNEE_SCOLAIRE>2025</ANNEE_SCOLAIRE>",
        r#"<PERSONNE PERSONNE_ID="P"><NOM_USAGE>X</NOM_USAGE></PERSONNE>"#,
        "",
    );
    assert!(matches!(
        lire(&FichiersSiecle {
            eleves: &eleves("<ANNEE_SCOLAIRE>2026</ANNEE_SCOLAIRE>", ELEVE),
            responsables: Some(&r)
        }),
        Err(ErreurSiecle::FichierInattendu(_))
    ));
}

/// Variantes de balises de nom : `NOM` (élève), `NOM_DE_FAMILLE` (responsable).
#[test]
fn variantes_de_balises_de_nom() {
    let e = eleves(
        "",
        r#"<ELEVE ELEVE_ID="1"><NOM>D'Ormesson</NOM><PRENOM_1>Zoé</PRENOM_1><DATE_NAISS>01/02/2014</DATE_NAISS></ELEVE>"#,
    );
    let r = responsables(
        "",
        r#"<PERSONNE PERSONNE_ID="P"><NOM_DE_FAMILLE>D'Ormesson</NOM_DE_FAMILLE></PERSONNE>"#,
        "<RESPONSABLE_ELEVE><ELEVE_ID>1</ELEVE_ID><PERSONNE_ID>P</PERSONNE_ID><RESP_LEGAL>1</RESP_LEGAL></RESPONSABLE_ELEVE>",
    );
    let l = lu(&e, Some(&r));
    assert_eq!(l.eleves[0].nom, "D'Ormesson");
    assert_eq!(l.eleves[0].prenom, "Zoé");
    assert_eq!(l.eleves[0].responsables[0].nom, "D'Ormesson");
}

/// Un groupe n'est pas une classe.
#[test]
fn un_groupe_seul_n_est_pas_une_division() {
    let e = format!(
        "<R><ELEVES>{ELEVE}</ELEVES><STRUCTURES><STRUCTURES_ELEVE ELEVE_ID=\"1\">\
         <STRUCTURE><CODE_STRUCTURE>3ALL2</CODE_STRUCTURE><TYPE_STRUCTURE>G</TYPE_STRUCTURE></STRUCTURE>\
         </STRUCTURES_ELEVE></STRUCTURES></R>"
    );
    let l = lu(&e, None);
    assert_eq!(l.eleves[0].division, None);
    assert_eq!(l.rapport.nb_sans_division, 1);
}

#[test]
fn encodage_declare_mensonger_refuse_sans_charabia() {
    // Déclaré latin, réellement UTF-8 : « LÃ©a » serait enregistré sans un mot.
    for decl in ["ISO-8859-1", "ISO-8859-15", "windows-1252"] {
        let x = format!("<?xml version=\"1.0\" encoding=\"{decl}\"?><a>Léa</a>");
        assert!(
            matches!(decoder_xml(x.as_bytes()), Err(ErreurSiecle::Encodage(_))),
            "{decl}"
        );
    }
    // Un BOM UTF-8 contredisant la déclaration : même refus.
    let mut x = vec![0xEF, 0xBB, 0xBF];
    x.extend_from_slice(b"<?xml version=\"1.0\" encoding=\"ISO-8859-15\"?><a>x</a>");
    assert!(decoder_xml(&x).is_err());
    // Du latin sans aucun accent reste lisible.
    assert!(decoder_xml(b"<?xml version=\"1.0\" encoding=\"ISO-8859-15\"?><a>x</a>").is_ok());
}

#[test]
fn declaration_avec_espaces_autour_du_egal() {
    let x = b"<?xml version=\"1.0\" encoding = 'ISO-8859-15'?><a>\xBDuvre \xE9</a>";
    assert!(decoder_xml(x).unwrap().contains("œuvre é"));
}

#[test]
fn utf16_refuse_avec_un_message_clair() {
    let texte = "<?xml version=\"1.0\" encoding=\"UTF-16\"?><a>é</a>";
    for (bom, petit) in [([0xFF, 0xFE], true), ([0xFE, 0xFF], false)] {
        let mut x = bom.to_vec();
        for u in texte.encode_utf16() {
            x.extend_from_slice(&if petit {
                u.to_le_bytes()
            } else {
                u.to_be_bytes()
            });
        }
        let e = decoder_xml(&x).unwrap_err().to_string();
        assert!(e.contains("UTF-16"), "{e}");
    }
}

/// Fratrie, parents séparés (deux légaux, adresses différentes), contacts non légaux.
#[test]
fn fratrie_et_parents_separes() {
    let e = eleves(
        "",
        r#"<ELEVE ELEVE_ID="1"><NOM_DE_FAMILLE>Ben Ali</NOM_DE_FAMILLE><PRENOM>Jean-Noël</PRENOM><DATE_NAISS>31/02/2014</DATE_NAISS></ELEVE>
           <ELEVE ELEVE_ID="2"><NOM_DE_FAMILLE>Ben Ali</NOM_DE_FAMILLE><PRENOM>Inès</PRENOM><DATE_NAISS>01/02/2012</DATE_NAISS></ELEVE>"#,
    );
    let lien = |e: u8, p: &str, l: u8| {
        format!("<RESPONSABLE_ELEVE><ELEVE_ID>{e}</ELEVE_ID><PERSONNE_ID>{p}</PERSONNE_ID><RESP_LEGAL>{l}</RESP_LEGAL></RESPONSABLE_ELEVE>")
    };
    let r = responsables(
        "",
        r#"<PERSONNE PERSONNE_ID="M"><NOM_USAGE>Ben Ali</NOM_USAGE><ADRESSE_ID>1</ADRESSE_ID></PERSONNE>
           <PERSONNE PERSONNE_ID="P"><NOM_USAGE>O'Brien</NOM_USAGE><ADRESSE_ID>2</ADRESSE_ID></PERSONNE>
           <PERSONNE PERSONNE_ID="C"><NOM_USAGE>Voisin</NOM_USAGE></PERSONNE>"#,
        &[
            lien(1, "C", 0),
            lien(1, "M", 1),
            lien(1, "P", 2),
            lien(2, "M", 1),
            lien(2, "P", 2),
        ]
        .concat(),
    );
    let l = lu(&e, Some(&r));
    for e in &l.eleves {
        let noms: Vec<&str> = e.responsables.iter().map(|r| r.nom.as_str()).collect();
        assert_eq!(noms, ["Ben Ali", "O'Brien"]);
        assert!(e.responsables.iter().all(|r| r.legal));
    }
    // La date impossible est transmise telle quelle : le moteur d'import la rejette.
    assert!(vers_csv_scolia(&l.eleves).contains(";31/02/2014;"));
}

fn gros_fichiers(n: usize) -> (String, String) {
    let (mut e, mut s, mut p, mut l) = (String::new(), String::new(), String::new(), String::new());
    for i in 0..n {
        write!(e, "<ELEVE ELEVE_ID=\"{i}\"><ID_NATIONAL>{i:011}</ID_NATIONAL><NOM_DE_FAMILLE>Nom{i}</NOM_DE_FAMILLE><PRENOM>Éloïse</PRENOM><DATE_NAISS>03/04/2014</DATE_NAISS><CODE_SEXE>2</CODE_SEXE></ELEVE>").unwrap();
        write!(s, "<STRUCTURES_ELEVE ELEVE_ID=\"{i}\"><STRUCTURE><CODE_STRUCTURE>6A</CODE_STRUCTURE><TYPE_STRUCTURE>D</TYPE_STRUCTURE></STRUCTURE></STRUCTURES_ELEVE>").unwrap();
        for k in 1..=2 {
            write!(p, "<PERSONNE PERSONNE_ID=\"{i}-{k}\"><NOM_USAGE>Nom{i}</NOM_USAGE><PRENOM>Parent</PRENOM><MEL>p{i}.{k}@example.org</MEL></PERSONNE>").unwrap();
            write!(l, "<RESPONSABLE_ELEVE><ELEVE_ID>{i}</ELEVE_ID><PERSONNE_ID>{i}-{k}</PERSONNE_ID><RESP_LEGAL>{k}</RESP_LEGAL></RESPONSABLE_ELEVE>").unwrap();
        }
    }
    (
        format!("<R><ELEVES>{e}</ELEVES><STRUCTURES>{s}</STRUCTURES></R>"),
        responsables("", &p, &l),
    )
}

fn chrono_lecture(nom: &str, e: &str, r: Option<&str>) -> Duration {
    let t = Instant::now();
    let res = lire(&FichiersSiecle {
        eleves: e,
        responsables: r,
    });
    if let Ok(l) = &res {
        let _ = vers_csv_scolia(&l.eleves);
    }
    let d = t.elapsed();
    eprintln!(
        "{nom} : {d:?} ({} + {} octets)",
        e.len(),
        r.map_or(0, str::len)
    );
    d
}

#[test]
fn gros_volume_lineaire() {
    for n in [1_250, 2_500, 5_000] {
        let (e, r) = gros_fichiers(n);
        assert!(chrono_lecture(&format!("{n} élèves"), &e, Some(&r)) < Duration::from_secs(20));
    }
}

/// Un seul élève désigné par des dizaines de milliers de responsables distincts (fichier de
/// moins de 6 Mo) ne doit pas occuper le serveur.
#[test]
fn hostile_liens_sur_un_seul_eleve() {
    let n = 60_000;
    let (mut p, mut l) = (String::new(), String::new());
    for i in 0..n {
        write!(p, "<PERSONNE PERSONNE_ID=\"{i}\"><NOM>a</NOM></PERSONNE>").unwrap();
        write!(l, "<L ELEVE_ID=\"1\" PERSONNE_ID=\"{i}\"/>").unwrap();
    }
    let r = responsables("", &p, &l);
    assert!(r.len() < 6 * 1024 * 1024);
    let d = chrono_lecture("liens sur un élève", &eleves("", ELEVE), Some(&r));
    assert!(d < Duration::from_secs(5), "{d:?}");
}

#[test]
fn hostile_textes_fragmentes() {
    for (nom, motif) in [
        ("CDATA", "<![CDATA[a]]>"),
        ("commentaires", "a<!---->"),
        ("entités", "&amp;"),
    ] {
        let x = eleves(
            "",
            &format!(
                "<ELEVE ELEVE_ID=\"1\"><NOM_DE_FAMILLE>{}</NOM_DE_FAMILLE></ELEVE>",
                motif.repeat(5 * 1024 * 1024 / motif.len())
            ),
        );
        let d = chrono_lecture(nom, &x, None);
        // Les sections CDATA accolées sont refusées avant l'analyseur (coût quadratique).
        let limite = if nom == "CDATA" { 1 } else { 5 };
        assert!(d < Duration::from_secs(limite), "{nom} {d:?}");
    }
}

#[test]
fn regime_repris_du_code_national() {
    let eleve = |id: u32, code: &str| {
        format!("<ELEVE ELEVE_ID=\"{id}\"><NOM_DE_FAMILLE>Nom{id}</NOM_DE_FAMILLE><PRENOM>Lou</PRENOM><DATE_NAISS>03/04/2014</DATE_NAISS>{code}</ELEVE>")
    };
    let corps: String = ["0", "1", "2", "3", "4", "5", "6", "9"]
        .iter()
        .zip(1..)
        .map(|(c, i)| eleve(i, &format!("<CODE_REGIME>{c}</CODE_REGIME>")))
        .chain([eleve(9, "")])
        .collect();
    let l = lu(&eleves("", &corps), None);
    let regimes: Vec<_> = l.eleves.iter().map(|e| e.regime.as_deref()).collect();
    let (ex, dp, int) = (Some("externe"), Some("demi_pension"), Some("interne"));
    assert_eq!(regimes, [ex, ex, dp, int, dp, int, dp, None, None]);
    let codes: Vec<_> = l.rapport.avertissements.iter().map(|a| a.code).collect();
    assert!(codes.contains(&"regime_a_verifier") && codes.contains(&"regime_inconnu"), "{codes:?}");
    assert!(vers_csv_scolia(&l.eleves[3..4]).contains(";interne;"));
}
