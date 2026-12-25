use super::*;

fn tous() -> impl Iterator<Item = &'static Modele> {
    MODELES.iter().flat_map(|g| g.iter())
}

/// Toutes les valeurs remplies, un tableau d'une ligne.
fn plein(m: &Modele) -> Valeurs {
    let mut v = Valeurs::default();
    for c in m.champs {
        v.mettre(c.cle, format!("V-{}", c.cle));
    }
    for t in m.tables {
        v.tables.insert(
            t.cle.into(),
            vec![t.colonnes.iter().map(|_| "x".into()).collect()],
        );
    }
    v
}

fn texte(c: &Compose) -> String {
    format!("{:?} {:?}", c.objet, c.blocs)
}

#[test]
fn codes_uniques_et_retrouves() {
    let mut codes = BTreeSet::new();
    for m in tous() {
        assert!(codes.insert(m.code), "code en double : {}", m.code);
        assert_eq!(modele(m.code).unwrap().titre, m.titre);
    }
    assert!(codes.len() >= 40, "{}", codes.len());
    assert!(modele("inconnu").is_none());
}

#[test]
fn chaque_texte_ne_cite_que_ses_champs_et_tableaux() {
    for m in tous() {
        let cles: BTreeSet<String> = m.champs.iter().map(|c| c.cle.to_string()).collect();
        assert_eq!(cles.len(), m.champs.len(), "{} : champ en double", m.code);
        let mut cites = champs_cites(m.corps);
        cites.extend(champs_cites(m.objet));
        let inconnus: Vec<_> = cites.difference(&cles).collect();
        assert!(
            inconnus.is_empty(),
            "{} : champs non déclarés {inconnus:?}",
            m.code
        );
        let inutiles: Vec<_> = cles.difference(&cites).collect();
        assert!(
            inutiles.is_empty(),
            "{} : champs jamais utilisés {inutiles:?}",
            m.code
        );
        for t in m.tables {
            assert!(
                m.corps.contains(&format!("@table {}", t.cle)),
                "{} : tableau {}",
                m.code,
                t.cle
            );
        }
        for mention in m.mentions_obligatoires {
            assert!(m.corps.contains(mention), "{} : mention {mention}", m.code);
        }
    }
}

#[test]
fn chaque_document_se_compose_sans_reste_de_mise_en_forme() {
    for m in tous() {
        let c = composer(m, &plein(m), &Reglage::default()).unwrap();
        assert!(!c.blocs.is_empty(), "{}", m.code);
        let t = texte(&c);
        for reste in ["{", "@table", "@lignes", "## ", "--- ", "?"] {
            // Les accolades du format de débogage sont celles de `Tableau { … }`.
            let t = t
                .replace("Tableau {", "Tableau(")
                .replace("Coupon {", "Coupon(")
                .replace(" }", ")");
            assert!(!t.contains(reste), "{} : « {reste} » dans {t}", m.code);
        }
    }
}

#[test]
fn sans_les_champs_facultatifs_aucune_phrase_bancale() {
    for m in tous() {
        let mut v = plein(m);
        for c in m.champs.iter().filter(|c| !c.requis) {
            v.champs.remove(c.cle);
        }
        let c = composer(m, &v, &Reglage::default()).unwrap();
        let t = texte(&c);
        for bancal in [" : .", " : \"", "le .", "de .", " .\""] {
            assert!(!t.contains(bancal), "{} : « {bancal} » dans {t}", m.code);
        }
    }
}

#[test]
fn champ_requis_absent_refuse() {
    let m = modele("convocation_absenteisme").unwrap();
    let e = composer(m, &Valeurs::default(), &Reglage::default()).unwrap_err();
    let Erreur::ChampsManquants(l) = e else {
        panic!("{e}")
    };
    assert!(l.contains(&"Date".to_string()) && l.contains(&"Élève".to_string()));
}

#[test]
fn une_valeur_n_est_jamais_interpretee() {
    let m = modele("convocation_entretien_famille").unwrap();
    let v = plein(m).avec("motif", "{eleve}\n\n## titre ?x");
    let c = composer(m, &v, &Reglage::default()).unwrap();
    assert!(c.blocs.iter().any(
        |b| matches!(b, Bloc::Champs(p) if p.iter().any(|(_, v)| v == "{eleve}\n\n## titre ?x"))
    ));
    assert!(!c.blocs.iter().any(|b| matches!(b, Bloc::SousTitre(_))));
}

#[test]
fn reglage_etablissement_garde_les_mentions_et_les_champs_connus() {
    let m = modele("relance_absences").unwrap();
    let r = Reglage {
        corps: Some("Bonjour, merci de revenir en cours.".into()),
        ajout: None,
    };
    assert!(matches!(
        composer(m, &plein(m), &r),
        Err(Erreur::MentionRetiree(_))
    ));
    let r = Reglage {
        corps: Some("L131-8 {inconnu}".into()),
        ajout: None,
    };
    assert_eq!(
        controler_reglage(m, &r),
        Err(Erreur::ChampInconnu("inconnu".into()))
    );
    let r = Reglage {
        corps: Some("L131-8\n\n@table autre".into()),
        ajout: None,
    };
    assert_eq!(
        controler_reglage(m, &r),
        Err(Erreur::TableInconnue("autre".into()))
    );
    let r = Reglage {
        corps: Some("{eleve} : rappel de l'article L131-8.".into()),
        ajout: Some("Bien à vous {eleve}".into()),
    };
    let c = composer(m, &plein(m), &r).unwrap();
    assert_eq!(
        c.blocs[0],
        Bloc::Paragraphe("V-eleve : rappel de l'article L131-8.".into())
    );
    // Le paragraphe ajouté est repris tel quel.
    assert_eq!(c.blocs[1], Bloc::Paragraphe("Bien à vous {eleve}".into()));
}

#[test]
fn le_paragraphe_ajoute_reste_avant_le_coupon() {
    let m = modele("avis_absence").unwrap();
    let r = Reglage {
        corps: None,
        ajout: Some("Ajout.".into()),
    };
    let c = composer(m, &plein(m), &r).unwrap();
    let a = c
        .blocs
        .iter()
        .position(|b| *b == Bloc::Paragraphe("Ajout.".into()))
        .unwrap();
    assert!(matches!(c.blocs[a + 1], Bloc::Coupon { .. }));
}

#[test]
fn chaque_document_sort_en_pdf_avec_les_trois_styles() {
    use ent_pdf::{rendre_document, Habillage, Meta, Style};
    for style in [Style::Classique, Style::Contemporain, Style::Epure] {
        let mut h = Habillage::simple("Collège Sainte-Marie");
        h.style = style;
        for m in tous() {
            let c = composer(m, &plein(m), &Reglage::default()).unwrap();
            let e = Entete {
                destinataire: vec![
                    "Madame Camille Martin".into(),
                    "3 rue des Lilas".into(),
                    "75012 Paris".into(),
                ],
                lieu_date: Some("Le 12/03/2027".into()),
                ..Entete::default()
            };
            let pdf = rendre_document(
                Meta {
                    titre: m.titre.into(),
                    ..Meta::default()
                },
                &h,
                &contenu(c, e),
            );
            assert!(pdf.starts_with(b"%PDF-") && pdf.len() > 1000, "{}", m.code);
            if let Ok(dir) = std::env::var("ENT_PDF_SORTIE") {
                std::fs::write(format!("{dir}/{}-{}.pdf", m.code, style.code()), &pdf).unwrap();
            }
        }
    }
}
