//! Socle 45, lot BIB5 (première tranche) : import, récolement, désherbage, inventaire. Tests contre la base locale
//! (feature `labo`). Sans `ENT_DATABASE_URL`, scénario ignoré.

use super::*;
use crate::cdi::*;
use crate::tests_cdi_lieu::est_refus;
use crate::tests_evaluations::labo;
use ent_types::cdi_periodiques::*;
use ent_types::cdi_stock::*;
use uuid::Uuid;

/// Import en aperçu puis réel, récolement (manquant, inconnu, clôture avec décision), droits, inventaire.
#[tokio::test]
async fn importer_recoler_et_inventorier() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, adm, dir, parent) = (
        cast.etablissement_id,
        cast.admin.user_id,
        cast.direction.user_id,
        cast.parent_lea.user_id,
    );
    let loc = ent
        .cdi_localisation_poser_for_actor(
            etab,
            dir,
            "direction",
            PoserLocalisationCdi {
                id: None,
                libelle: format!("Rayon {}", Uuid::new_v4().simple()),
                site_id: None,
                salle_id: None,
                actif: true,
            },
        )
        .await
        .unwrap()
        .id;
    let marque = Uuid::new_v4().simple().to_string();
    let csv = format!("titre;auteur;isbn;nature;nombre;cote\nAlpha {marque};Hugo {marque};;livre;2;R HUG\n;sans titre;;livre;1;\n");
    let demande = |apercu| ImportCatalogueCdi {
        csv: csv.clone(),
        localisation_id: loc,
        apercu,
    };
    assert!(matches!(
        ent.cdi_importer_for_actor(etab, parent, "parent", demande(true))
            .await,
        Err(EntDbError::Forbidden)
    ));
    let apercu = ent
        .cdi_importer_for_actor(etab, adm, "admin", demande(true))
        .await
        .unwrap();
    assert_eq!(
        (apercu.notices, apercu.exemplaires, apercu.erreurs.len()),
        (1, 2, 1)
    );
    let fait = ent
        .cdi_importer_for_actor(etab, adm, "admin", demande(false))
        .await
        .unwrap();
    assert_eq!(
        (fait.notices, fait.exemplaires, fait.erreurs.len()),
        (1, 2, 1),
        "{:?}",
        fait.erreurs
    );
    let redite = ent
        .cdi_importer_for_actor(etab, adm, "admin", demande(true))
        .await
        .unwrap();
    assert_eq!(
        (redite.notices, redite.erreurs.len()),
        (0, 2),
        "l'aperçu annonce le doublon"
    );
    let sans_entete = ImportCatalogueCdi {
        csv: format!("Gamma {marque};;;livre;1;\nDelta {marque};;;livre;1;"),
        localisation_id: loc,
        apercu: true,
    };
    assert!(
        ent.cdi_importer_for_actor(etab, adm, "admin", sans_entete)
            .await
            .is_err(),
        "sans en-tête, la première ligne serait perdue"
    );
    let encore = ent
        .cdi_importer_for_actor(etab, adm, "admin", demande(false))
        .await
        .unwrap();
    assert_eq!(encore.notices, 0, "un doublon n'est jamais forcé");

    let codes: Vec<String> = sqlx::query_scalar("SELECT code_barres FROM ent_exemplaire WHERE etablissement_id = $1 AND localisation_id = $2 ORDER BY code_barres")
        .bind(etab)
        .bind(loc)
        .fetch_all(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(codes.len(), 2);
    let r = ent
        .cdi_recolement_ouvrir_for_actor(
            etab,
            adm,
            "admin",
            NouveauRecolementCdi {
                libelle: "Rayon".into(),
                localisation_id: Some(loc),
            },
        )
        .await
        .unwrap();
    ent.cdi_recolement_scanner_for_actor(etab, adm, "admin", r.id, &codes[0])
        .await
        .unwrap();
    ent.cdi_recolement_scanner_for_actor(etab, adm, "admin", r.id, &codes[0])
        .await
        .unwrap();
    let apres = ent
        .cdi_recolement_scanner_for_actor(etab, adm, "admin", r.id, "INCONNU-1")
        .await
        .unwrap();
    assert_eq!(apres.scannes, 2);
    let b = ent
        .cdi_recolement_bilan_for_actor(etab, adm, "admin", r.id)
        .await
        .unwrap();
    assert_eq!(
        (
            b.attendus,
            b.manquants.len(),
            b.inconnus.len(),
            b.mal_ranges.len()
        ),
        (2, 1, 1, 0)
    );
    assert_eq!(b.manquants[0].code_barres, codes[1]);
    assert_eq!(b.manquants_total, 1);
    // Réservé entre-temps : le récolement ne le déclare pas perdu.
    let poser = |statut: &'static str| {
        sqlx::query("UPDATE ent_exemplaire SET statut = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(b.manquants[0].exemplaire_id)
            .bind(statut)
    };
    poser("reserve").execute(ent.pool_verif()).await.unwrap();
    let perdus = || CloreRecolementCdi {
        perdus: vec![b.manquants[0].exemplaire_id],
    };
    assert!(est_refus(
        &ent.cdi_recolement_clore_for_actor(etab, adm, "admin", r.id, perdus())
            .await,
        RefusMetier::Conflit
    ));
    poser("disponible").execute(ent.pool_verif()).await.unwrap();
    ent.cdi_recolement_clore_for_actor(
        etab,
        adm,
        "admin",
        r.id,
        CloreRecolementCdi {
            perdus: vec![b.manquants[0].exemplaire_id],
        },
    )
    .await
    .unwrap();
    assert!(
        ent.cdi_recolement_scanner_for_actor(etab, adm, "admin", r.id, &codes[1])
            .await
            .is_err(),
        "campagne close"
    );
    let statut: String = sqlx::query_scalar(
        "SELECT statut FROM ent_exemplaire WHERE etablissement_id = $1 AND code_barres = $2",
    )
    .bind(etab)
    .bind(&codes[1])
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(statut, "perdu");

    // Une campagne close ne bouge plus quand le fonds s'agrandit.
    let ajout = format!("titre;auteur;isbn;nature;nombre;cote\nBeta {marque};;;livre;1;\n");
    ent.cdi_importer_for_actor(
        etab,
        adm,
        "admin",
        ImportCatalogueCdi {
            csv: ajout,
            localisation_id: loc,
            apercu: false,
        },
    )
    .await
    .unwrap();
    let relu = ent
        .cdi_recolement_bilan_for_actor(etab, adm, "admin", r.id)
        .await
        .unwrap();
    assert!(
        relu.manquants.is_empty(),
        "le manquant a été tranché, le nouveau n'en est pas un"
    );
    assert!(
        ent.cdi_desherbage_for_actor(etab, adm, "admin", 5)
            .await
            .unwrap()
            .iter()
            .all(|p| !codes.contains(&p.code_barres)),
        "acquis aujourd'hui"
    );
    let annee = chrono::Datelike::year(&domain_eleve::horloge::jour_paris());
    let registre = ent
        .cdi_inventaire_csv_for_actor(etab, adm, "admin", annee)
        .await
        .unwrap();
    assert!(registre.contains(&codes[0]) && registre.contains("entree"));
    assert!(matches!(
        ent.cdi_inventaire_csv_for_actor(etab, parent, "parent", annee)
            .await,
        Err(EntDbError::Forbidden)
    ));
}

/// Import UNIMARC : aperçu puis réel, code-barres repris, doublon et code déjà pris jamais forcés, droits.
#[tokio::test]
async fn importer_un_export_unimarc() {
    use base64::Engine as _;
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, adm, dir, parent) = (
        cast.etablissement_id,
        cast.admin.user_id,
        cast.direction.user_id,
        cast.parent_lea.user_id,
    );
    let loc = ent
        .cdi_localisation_poser_for_actor(
            etab,
            dir,
            "direction",
            PoserLocalisationCdi {
                id: None,
                libelle: format!("Rayon {}", Uuid::new_v4().simple()),
                site_id: None,
                salle_id: None,
                actif: true,
            },
        )
        .await
        .unwrap()
        .id;
    let marque = Uuid::new_v4().simple().to_string();
    let titre = format!("Gamma {marque}");
    let code = format!("U{}", &marque[..20]);
    let mut fichier = crate::cdi_unimarc::tests::notice(&[
        ("200", &[(b'a', titre.as_bytes())]),
        ("995", &[(b'f', code.as_bytes())]),
    ]);
    let autre = format!("Delta {marque}");
    fichier.extend(crate::cdi_unimarc::tests::notice(&[
        ("200", &[(b'a', autre.as_bytes())]),
        ("995", &[(b'f', code.as_bytes())]),
    ]));
    let b64 = base64::engine::general_purpose::STANDARD.encode(&fichier);
    let demande = |apercu| ImportUnimarcCdi {
        fichier_base64: b64.clone(),
        localisation_id: loc,
        apercu,
    };
    assert!(matches!(
        ent.cdi_importer_unimarc_for_actor(etab, parent, "parent", demande(true))
            .await,
        Err(EntDbError::Forbidden)
    ));
    let apercu = ent
        .cdi_importer_unimarc_for_actor(etab, adm, "admin", demande(true))
        .await
        .unwrap();
    assert_eq!(
        (apercu.notices, apercu.exemplaires, apercu.erreurs.len()),
        (2, 1, 1),
        "{:?}",
        apercu.erreurs
    );
    let fait = ent
        .cdi_importer_unimarc_for_actor(etab, adm, "admin", demande(false))
        .await
        .unwrap();
    assert_eq!(
        (fait.notices, fait.exemplaires, fait.erreurs.len()),
        (2, 1, 1),
        "{:?}",
        fait.erreurs
    );
    let redite = ent
        .cdi_importer_unimarc_for_actor(etab, adm, "admin", demande(false))
        .await
        .unwrap();
    assert_eq!(
        (redite.notices, redite.exemplaires),
        (0, 0),
        "un doublon n'est jamais forcé"
    );
    let illisible = ImportUnimarcCdi {
        fichier_base64: "%%%".into(),
        localisation_id: loc,
        apercu: true,
    };
    assert!(ent
        .cdi_importer_unimarc_for_actor(etab, adm, "admin", illisible)
        .await
        .is_err());
}

/// Périodiques : abonnement, numéros attendus, réception mise au fonds, réclamation, renouvellement décidé, droits.
#[tokio::test]
async fn bulletiner_un_periodique() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, adm, dir, parent) = (
        cast.etablissement_id,
        cast.admin.user_id,
        cast.direction.user_id,
        cast.parent_lea.user_id,
    );
    let loc = ent
        .cdi_localisation_poser_for_actor(
            etab,
            dir,
            "direction",
            PoserLocalisationCdi {
                id: None,
                libelle: format!("Presse {}", Uuid::new_v4().simple()),
                site_id: None,
                salle_id: None,
                actif: true,
            },
        )
        .await
        .unwrap()
        .id;
    let marque = Uuid::new_v4().simple().to_string();
    let csv = format!("titre;auteur;isbn;nature;nombre;cote\nRevue {marque};;;periodique;0;\n");
    ent.cdi_importer_for_actor(
        etab,
        adm,
        "admin",
        ImportCatalogueCdi {
            csv,
            localisation_id: loc,
            apercu: false,
        },
    )
    .await
    .unwrap();
    let notice: Uuid = sqlx::query_scalar(
        "SELECT id FROM ent_cdi_notice WHERE etablissement_id = $1 AND titre = $2",
    )
    .bind(etab)
    .bind(format!("Revue {marque}"))
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let jour = domain_eleve::horloge::jour_paris();
    let demande = || NouvelAbonnementCdi {
        notice_id: notice,
        fournisseur: Some("Presse Test".into()),
        du: jour - chrono::Days::new(90),
        au: jour + chrono::Days::new(30),
        periodicite: "mensuel".into(),
        premier_le: None,
        premier_numero: Some(10),
        cout_centimes: Some(4200),
        conservation_mois: 24,
    };
    assert!(matches!(
        ent.cdi_abonnement_creer_for_actor(etab, parent, "parent", demande())
            .await,
        Err(EntDbError::Forbidden)
    ));
    let abo = ent
        .cdi_abonnement_creer_for_actor(etab, adm, "admin", demande())
        .await
        .unwrap();
    assert!(abo.a_decider && abo.en_retard >= 2);
    assert!(
        est_refus(
            &ent.cdi_abonnement_creer_for_actor(etab, adm, "admin", demande())
                .await,
            RefusMetier::Conflit
        ),
        "période déjà couverte"
    );
    let numeros = ent
        .cdi_numeros_for_actor(etab, adm, "admin", abo.id)
        .await
        .unwrap();
    assert_eq!(numeros[0].libelle, "n° 10");
    let geste = |action: &str, loc: Option<Uuid>| BulletinageCdi {
        action: action.into(),
        localisation_id: loc,
    };
    let recu = ent
        .cdi_numero_bulletiner_for_actor(
            etab,
            adm,
            "admin",
            numeros[0].id,
            geste("recu", Some(loc)),
        )
        .await
        .unwrap();
    assert_eq!(recu.numero.etat, "recu");
    assert!(
        recu.numero.code_barres.is_some() && recu.avertissement.is_none(),
        "{:?}",
        recu.avertissement
    );
    assert!(
        ent.cdi_numero_bulletiner_for_actor(
            etab,
            adm,
            "admin",
            numeros[0].id,
            geste("attendu", None)
        )
        .await
        .is_err(),
        "déjà au fonds"
    );
    let reclame = ent
        .cdi_numero_bulletiner_for_actor(etab, adm, "admin", numeros[1].id, geste("reclame", None))
        .await
        .unwrap();
    assert_eq!(
        (reclame.numero.etat.as_str(), reclame.numero.nb_reclamations),
        ("reclame", 1)
    );
    assert!(ent
        .cdi_numeros_a_traiter_for_actor(etab, adm, "admin")
        .await
        .unwrap()
        .iter()
        .any(|n| n.id == numeros[1].id));
    let renouveler = || DecisionAbonnementCdi {
        renouveler: true,
        au: Some(jour + chrono::Days::new(395)),
        cout_centimes: None,
    };
    ent.cdi_abonnement_decider_for_actor(etab, adm, "admin", abo.id, renouveler())
        .await
        .unwrap();
    assert!(
        ent.cdi_abonnement_decider_for_actor(etab, adm, "admin", abo.id, renouveler())
            .await
            .is_err(),
        "déjà décidé"
    );
    let tous = ent
        .cdi_abonnements_for_actor(etab, adm, "admin")
        .await
        .unwrap();
    assert_eq!(tous.iter().filter(|a| a.notice_id == notice).count(), 2);
    assert!(matches!(
        ent.cdi_numeros_a_traiter_for_actor(etab, parent, "parent")
            .await,
        Err(EntDbError::Forbidden)
    ));
}

/// CDI-130 : l'export du catalogue reprend les colonnes de l'import (guillemets compris) et se refuse à une famille.
#[tokio::test]
async fn le_catalogue_exporte_se_relit_a_l_import() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, adm, dir, parent) = (
        cast.etablissement_id,
        cast.admin.user_id,
        cast.direction.user_id,
        cast.parent_lea.user_id,
    );
    let loc = ent
        .cdi_localisation_poser_for_actor(
            etab,
            dir,
            "direction",
            PoserLocalisationCdi {
                id: None,
                libelle: format!("Export {}", Uuid::new_v4().simple()),
                site_id: None,
                salle_id: None,
                actif: true,
            },
        )
        .await
        .unwrap()
        .id;
    let marque = Uuid::new_v4().simple().to_string();
    let csv = format!("titre;auteur;isbn;nature;nombre;cote\n\"Le \"\"petit\"\" ; {marque}\";Hugo;;livre;2;R HUG\n");
    ent.cdi_importer_for_actor(
        etab,
        adm,
        "admin",
        ImportCatalogueCdi {
            csv,
            localisation_id: loc,
            apercu: false,
        },
    )
    .await
    .unwrap();
    let sortie = ent
        .cdi_catalogue_csv_for_actor(etab, adm, "admin")
        .await
        .unwrap();
    assert!(sortie.starts_with("\u{feff}titre;auteur;isbn;nature;nombre;cote\n"));
    let ligne = sortie
        .lines()
        .find(|l| l.contains(&marque))
        .expect("la notice importée est exportée");
    assert_eq!(
        ligne,
        format!("\"Le \"\"petit\"\" ; {marque}\";\"Hugo\";;livre;2;\"R HUG\"")
    );
    let relu = ImportCatalogueCdi {
        csv: sortie
            .lines()
            .take(1)
            .chain([ligne])
            .collect::<Vec<_>>()
            .join("\n"),
        localisation_id: loc,
        apercu: true,
    };
    let r = ent
        .cdi_importer_for_actor(etab, adm, "admin", relu)
        .await
        .unwrap();
    assert_eq!(
        r.notices, 0,
        "relu comme le même document : {:?}",
        r.erreurs
    );
    assert!(ent
        .cdi_catalogue_csv_for_actor(etab, parent, "parent")
        .await
        .is_err());
}
