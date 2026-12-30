//! Socle 45, lots BIB0–BIB1 : paramètres, localisations, catalogue, exemplaires. Tests contre la base locale
//! (feature `labo`). Sans `ENT_DATABASE_URL`, scénarios ignorés.

use super::*;
use crate::cdi::*;
use crate::tests_evaluations::labo;
use uuid::Uuid;

fn notice(titre: &str, isbn: Option<&str>) -> NoticeSaisie {
    NoticeSaisie {
        nature: "livre".into(),
        titre: titre.into(),
        sous_titre: None,
        serie_id: None,
        rang_serie: None,
        editeur: None,
        collection: None,
        annee: None,
        isbn: isbn.map(str::to_string),
        issn: None,
        langue: None,
        pages: None,
        niveau: None,
        genre_code: None,
        resume: None,
        cote: None,
        adaptation: None,
        avertissement: None,
        lien_ressource: None,
        origine: None,
        date_parution: None,
        auteurs: vec![],
        sujets: vec![],
        confirmer_doublon: false,
        version: None,
    }
}

/// ISBN-13 valide dérivé d'un entier (unique par test).
fn isbn_unique() -> String {
    let n = (Uuid::new_v4().as_u128() % 1_000_000_000) as u64;
    let corps = format!("978{:09}", n);
    let ch: Vec<u32> = corps.chars().map(|c| c.to_digit(10).unwrap()).collect();
    let s: u32 = ch
        .iter()
        .enumerate()
        .map(|(i, d)| if i % 2 == 0 { *d } else { 3 * d })
        .sum();
    format!("{corps}{}", (10 - s % 10) % 10)
}

fn est_refus<T>(r: &Result<T, EntDbError>, nature: RefusMetier) -> bool {
    matches!(r, Err(EntDbError::Refus(n, _)) if *n == nature)
}

async fn localisation(ent: &PgEnt, etab: Uuid, dir: Uuid, nom: &str) -> Uuid {
    ent.cdi_localisation_poser_for_actor(
        etab,
        dir,
        "direction",
        PoserLocalisationCdi {
            id: None,
            libelle: format!("{nom} {}", Uuid::new_v4().simple()),
            site_id: None,
            salle_id: None,
            actif: true,
        },
    )
    .await
    .unwrap()
    .id
}

#[tokio::test]
async fn droits_parametres_et_isolation() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir, prof, parent) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.prof.user_id,
        cast.parent_lea.user_id,
    );
    // Le professeur consulte, ne paramètre ni ne catalogue ; ni famille ni élève n'entrent.
    assert!(ent
        .cdi_parametres_for_actor(etab, prof, "prof")
        .await
        .is_ok());
    let r = ent
        .cdi_parametres_regler_for_actor(
            etab,
            prof,
            "prof",
            ReglerParametresCdi {
                actif: true,
                catalogue_public: false,
                delai_deliement_jours: 30,
                mode: "sigb".into(),
                version: None,
            },
        )
        .await;
    assert!(matches!(r, Err(EntDbError::Forbidden)));
    assert!(matches!(
        ent.cdi_notice_creer_for_actor(etab, prof, "prof", notice("X", None))
            .await,
        Err(EntDbError::Forbidden)
    ));
    for role in ["parent", "eleve"] {
        assert!(
            matches!(
                ent.cdi_parametres_for_actor(etab, parent, role).await,
                Err(EntDbError::Forbidden)
            ),
            "{role}"
        );
    }
    // Direction : création puis verrou optimiste.
    let p = ent
        .cdi_parametres_regler_for_actor(
            etab,
            dir,
            "direction",
            ReglerParametresCdi {
                actif: true,
                catalogue_public: false,
                delai_deliement_jours: 30,
                mode: "sigb".into(),
                version: None,
            },
        )
        .await;
    // La ligne peut exister d'un essai précédent : on relit la version.
    let p = match p {
        Ok(p) => p,
        Err(_) => {
            let v = ent
                .cdi_parametres_for_actor(etab, dir, "direction")
                .await
                .unwrap()
                .version;
            ent.cdi_parametres_regler_for_actor(
                etab,
                dir,
                "direction",
                ReglerParametresCdi {
                    actif: true,
                    catalogue_public: false,
                    delai_deliement_jours: 30,
                    mode: "sigb".into(),
                    version: Some(v),
                },
            )
            .await
            .unwrap()
        }
    };
    let ancienne = p.version;
    let ok = ent
        .cdi_parametres_regler_for_actor(
            etab,
            dir,
            "direction",
            ReglerParametresCdi {
                actif: true,
                catalogue_public: false,
                delai_deliement_jours: 45,
                mode: "passerelle".into(),
                version: Some(ancienne),
            },
        )
        .await
        .unwrap();
    assert_eq!(ok.version, ancienne + 1);
    let perime = ent
        .cdi_parametres_regler_for_actor(
            etab,
            dir,
            "direction",
            ReglerParametresCdi {
                actif: true,
                catalogue_public: false,
                delai_deliement_jours: 30,
                mode: "sigb".into(),
                version: Some(ancienne),
            },
        )
        .await;
    assert!(est_refus(&perime, RefusMetier::Conflit), "{perime:?}");
    // Bornes : déliement ≤ 120 jours (R-CDI2), catalogue public sans module actif.
    for (actif, public, jours, mode) in [
        (true, false, 121, "sigb"),
        (false, true, 30, "sigb"),
        (true, false, 30, "autre"),
    ] {
        let r = ent
            .cdi_parametres_regler_for_actor(
                etab,
                dir,
                "direction",
                ReglerParametresCdi {
                    actif,
                    catalogue_public: public,
                    delai_deliement_jours: jours,
                    mode: mode.into(),
                    version: Some(ok.version),
                },
            )
            .await;
        assert!(
            est_refus(&r, RefusMetier::Invalide),
            "{actif} {public} {jours} {mode} : {r:?}"
        );
    }
}

#[tokio::test]
async fn notices_doublons_isbn_et_verrou() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let hugo = ent
        .cdi_autorite_creer_for_actor(
            etab,
            dir,
            "direction",
            CreerAutorite {
                nom: format!("Hugo{}", Uuid::new_v4().simple()),
                prenom: Some("Victor".into()),
            },
        )
        .await
        .unwrap();
    // Même autorité : retrouvée, pas dupliquée.
    let encore = ent
        .cdi_autorite_creer_for_actor(
            etab,
            dir,
            "direction",
            CreerAutorite {
                nom: hugo.nom.to_uppercase(),
                prenom: Some("victor".into()),
            },
        )
        .await
        .unwrap();
    assert_eq!(hugo.id, encore.id);
    let isbn = isbn_unique();
    let mut n = notice(
        &format!("Les Misérables {}", Uuid::new_v4().simple()),
        Some(&isbn),
    );
    n.auteurs = vec![AuteurSaisi {
        autorite_id: hugo.id,
        role: "auteur".into(),
    }];
    let cree = ent
        .cdi_notice_creer_for_actor(etab, dir, "direction", n.clone())
        .await
        .unwrap();
    assert_eq!(cree.isbn13.as_deref(), Some(isbn.as_str()));
    assert_eq!(cree.auteurs.len(), 1);
    // CCD-16 : le même ISBN (saisi avec tirets, ou en ISBN-10 équivalent) ne crée pas de seconde notice active.
    let mut avec_tirets = n.clone();
    avec_tirets.isbn = Some(format!("{}-{}", &isbn[..3], &isbn[3..]));
    assert!(est_refus(
        &ent.cdi_notice_creer_for_actor(etab, dir, "direction", avec_tirets)
            .await,
        RefusMetier::Conflit
    ));
    // Clé fausse : refusée sans toucher la base.
    let mut faux = n.clone();
    faux.isbn = Some(format!(
        "{}{}",
        &isbn[..12],
        (isbn.as_bytes()[12] - b'0' + 1) % 10
    ));
    assert!(est_refus(
        &ent.cdi_notice_creer_for_actor(etab, dir, "direction", faux)
            .await,
        RefusMetier::Invalide
    ));
    // Doublon probable sans ISBN : refusé, puis accepté une fois confirmé.
    let mut sans_isbn = n.clone();
    sans_isbn.isbn = None;
    assert!(est_refus(
        &ent.cdi_notice_creer_for_actor(etab, dir, "direction", sans_isbn.clone())
            .await,
        RefusMetier::Conflit
    ));
    sans_isbn.confirmer_doublon = true;
    assert!(ent
        .cdi_notice_creer_for_actor(etab, dir, "direction", sans_isbn)
        .await
        .is_ok());
    // Modification avec verrou optimiste ; la recherche retrouve la notice par ISBN, titre accentué et auteur.
    let mut m = n.clone();
    m.titre = format!("{} (édition illustrée)", cree.titre);
    m.version = Some(cree.version);
    let modif = ent
        .cdi_notice_modifier_for_actor(etab, dir, "direction", cree.id, m.clone())
        .await
        .unwrap();
    assert_eq!(modif.version, cree.version + 1);
    assert!(
        est_refus(
            &ent.cdi_notice_modifier_for_actor(etab, dir, "direction", cree.id, m)
                .await,
            RefusMetier::Conflit
        ),
        "version périmée"
    );
    for q in [
        isbn.clone(),
        "illustree".to_string(),
        hugo.nom.to_lowercase(),
    ] {
        let r = ent
            .cdi_notices_chercher_for_actor(
                etab,
                dir,
                "direction",
                RechercheNotices {
                    q: Some(q.clone()),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        assert!(r.iter().any(|x| x.id == cree.id), "recherche « {q} »");
    }
    // Pas de suppression, même par le propriétaire des tables.
    let r = sqlx::query("DELETE FROM ent_cdi_notice WHERE id = $1")
        .bind(cree.id)
        .execute(ent.pool_verif())
        .await;
    assert!(r.is_err(), "une notice ne se supprime pas");
}

#[tokio::test]
async fn exemplaires_codes_statuts_faits_et_retrait() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let loc = localisation(&ent, etab, dir, "Rayon A").await;
    let loc2 = localisation(&ent, etab, dir, "Réserve").await;
    let n = ent
        .cdi_notice_creer_for_actor(
            etab,
            dir,
            "direction",
            notice(
                &format!("Titre {}", Uuid::new_v4().simple()),
                Some(&isbn_unique()),
            ),
        )
        .await
        .unwrap();
    let creation = |nombre, code: Option<&str>| CreerExemplaires {
        notice_id: n.id,
        nombre,
        localisation_id: loc,
        etat: Some("neuf".into()),
        acquisition_mode: None,
        acquis_le: None,
        prix_centimes: Some(1290),
        cote: Some("R HUG".into()),
        code_barres: code.map(str::to_string),
    };
    let lot = ent
        .cdi_exemplaires_creer_for_actor(etab, dir, "direction", creation(3, None))
        .await
        .unwrap();
    assert_eq!(lot.len(), 3);
    let mut codes: Vec<_> = lot.iter().map(|e| e.code_barres.clone()).collect();
    codes.sort();
    codes.dedup();
    assert_eq!(codes.len(), 3, "trois codes distincts issus du compteur");
    assert!(codes.iter().all(|c| domain_eleve::code_barres_valide(c)));
    assert!(lot
        .iter()
        .all(|e| e.cote.as_deref() == Some("R HUG") && e.statut == "disponible"));
    // Code saisi : un seul exemplaire, jamais le préfixe CDI, unique.
    let code = format!("DON-{}", Uuid::new_v4().simple());
    assert!(ent
        .cdi_exemplaires_creer_for_actor(etab, dir, "direction", creation(1, Some(&code)))
        .await
        .is_ok());
    assert!(est_refus(
        &ent.cdi_exemplaires_creer_for_actor(etab, dir, "direction", creation(1, Some(&code)))
            .await,
        RefusMetier::Conflit
    ));
    assert!(est_refus(
        &ent.cdi_exemplaires_creer_for_actor(etab, dir, "direction", creation(2, Some("AAA-1")))
            .await,
        RefusMetier::Invalide
    ));
    assert!(est_refus(
        &ent.cdi_exemplaires_creer_for_actor(
            etab,
            dir,
            "direction",
            creation(1, Some("CDI000000013"))
        )
        .await,
        RefusMetier::Invalide
    ));
    assert!(est_refus(
        &ent.cdi_exemplaires_creer_for_actor(etab, dir, "direction", creation(201, None))
            .await,
        RefusMetier::Invalide
    ));
    // Le scanner retrouve l'exemplaire par son code.
    let un = ent
        .cdi_exemplaire_par_code_for_actor(etab, dir, "direction", &lot[0].code_barres)
        .await
        .unwrap();
    assert_eq!(un.id, lot[0].id);
    // Statuts : le prêt n'est pas un statut libre ; perdu demande un motif.
    let e = &lot[0];
    let sans_motif = ent
        .cdi_exemplaire_statut_for_actor(
            etab,
            dir,
            "direction",
            e.id,
            ChangerStatut {
                statut: "perdu".into(),
                motif: None,
                version: e.version,
            },
        )
        .await;
    assert!(est_refus(&sans_motif, RefusMetier::Invalide));
    let pret = ent
        .cdi_exemplaire_statut_for_actor(
            etab,
            dir,
            "direction",
            e.id,
            ChangerStatut {
                statut: "en_pret".into(),
                motif: None,
                version: e.version,
            },
        )
        .await;
    assert!(
        est_refus(&pret, RefusMetier::Conflit),
        "R-CDI9 : pas de prêt fantôme"
    );
    let rep = ent
        .cdi_exemplaire_statut_for_actor(
            etab,
            dir,
            "direction",
            e.id,
            ChangerStatut {
                statut: "en_reparation".into(),
                motif: None,
                version: e.version,
            },
        )
        .await
        .unwrap();
    assert_eq!(rep.statut, "en_reparation");
    // Verrou : l'ancienne version est refusée.
    let perime = ent
        .cdi_exemplaire_statut_for_actor(
            etab,
            dir,
            "direction",
            e.id,
            ChangerStatut {
                statut: "disponible".into(),
                motif: None,
                version: e.version,
            },
        )
        .await;
    assert!(est_refus(&perime, RefusMetier::Conflit));
    // Localisation, état, cote : un fait par changement.
    let mv = ent
        .cdi_exemplaire_modifier_for_actor(
            etab,
            dir,
            "direction",
            e.id,
            ModifierExemplaire {
                localisation_id: Some(loc2),
                etat: Some("use".into()),
                cote: None,
                version: rep.version,
            },
        )
        .await
        .unwrap();
    assert_eq!((mv.localisation_id, mv.etat.as_str()), (loc2, "use"));
    let faits = ent
        .cdi_exemplaire_faits_for_actor(etab, dir, "direction", e.id)
        .await
        .unwrap();
    let types: Vec<_> = faits.iter().map(|f| f.type_.as_str()).collect();
    assert_eq!(types, vec!["creation", "statut", "etat", "localisation"]);
    // Journal en ajout seul.
    let r = sqlx::query("UPDATE ent_exemplaire_fait SET motif = 'x' WHERE exemplaire_id = $1")
        .bind(e.id)
        .execute(ent.pool_verif())
        .await;
    assert!(r.is_err());
    // La notice garde un exemplaire en inventaire : pas de retrait de la notice.
    assert!(est_refus(
        &ent.cdi_notice_retirer_for_actor(etab, dir, "direction", n.id)
            .await,
        RefusMetier::Conflit
    ));
    // Désherbage : motif et devenir, puis l'exemplaire ne bouge plus.
    let retire = ent
        .cdi_exemplaire_retirer_for_actor(
            etab,
            dir,
            "direction",
            e.id,
            RetirerExemplaire {
                devenir: "pilon".into(),
                motif: "abîmé, irréparable".into(),
                version: mv.version,
            },
        )
        .await
        .unwrap();
    assert_eq!(
        (retire.statut.as_str(), retire.retrait_devenir.as_deref()),
        ("retire", Some("pilon"))
    );
    let apres = ent
        .cdi_exemplaire_modifier_for_actor(
            etab,
            dir,
            "direction",
            e.id,
            ModifierExemplaire {
                localisation_id: None,
                etat: Some("bon".into()),
                cote: None,
                version: retire.version,
            },
        )
        .await;
    assert!(est_refus(&apres, RefusMetier::Conflit));
    assert!(sqlx::query("DELETE FROM ent_exemplaire WHERE id = $1")
        .bind(e.id)
        .execute(ent.pool_verif())
        .await
        .is_err());
    // Retirer les autres exemplaires libère la notice.
    for x in lot.iter().skip(1).chain(
        ent.cdi_exemplaires_lister_for_actor(etab, dir, "direction", n.id)
            .await
            .unwrap()
            .iter()
            .filter(|x| x.code_barres == code),
    ) {
        let cur = ent
            .cdi_exemplaire_par_code_for_actor(etab, dir, "direction", &x.code_barres)
            .await
            .unwrap();
        ent.cdi_exemplaire_retirer_for_actor(
            etab,
            dir,
            "direction",
            cur.id,
            RetirerExemplaire {
                devenir: "don".into(),
                motif: "fin de test".into(),
                version: cur.version,
            },
        )
        .await
        .unwrap();
    }
    ent.cdi_notice_retirer_for_actor(etab, dir, "direction", n.id)
        .await
        .unwrap();
    // Notice retirée : plus d'exemplaire ni de modification, l'ISBN est libéré.
    assert!(est_refus(
        &ent.cdi_exemplaires_creer_for_actor(etab, dir, "direction", creation(1, None))
            .await,
        RefusMetier::Conflit
    ));
    let nouvelle = notice("Autre", n.isbn13.as_deref());
    assert!(
        ent.cdi_notice_creer_for_actor(etab, dir, "direction", nouvelle)
            .await
            .is_ok(),
        "l'ISBN d'une notice retirée est libre"
    );
}
