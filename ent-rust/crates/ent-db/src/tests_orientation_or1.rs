//! Socle 37 orientation, lot OR1 : paramètres, calendrier daté, types, formations, référentiels annuels, éprouvés contre PostgreSQL.

use super::tests_sante_s3::{interdit, labo, refus};
use crate::orientation_or1::{
    MajParametres, NouveauChamp, NouveauType, NouvelleAvisValeur, NouvelleDate, NouvelleFormation,
    RefArchivable,
};
use crate::service::{EntDbError, RefusMetier};
use chrono::NaiveDate;
use uuid::Uuid;

fn conflit<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Refus(RefusMetier::Conflit, _)))
}

fn introuvable<T>(r: Result<T, EntDbError>) -> bool {
    matches!(
        r,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    )
}

#[tokio::test]
async fn or1_referentiels_calendrier_parametres() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, adm, cpe, par) = (
        cast.direction.user_id,
        cast.administratif.user_id,
        cast.cpe.user_id,
        cast.parent_lea.user_id,
    );
    ent.referentiel_annee_courante_assuree(etab).await.unwrap();
    let jour = |m, d| NaiveDate::from_ymd_opt(2027, m, d).unwrap();

    // Droits : le secrétariat gère, la direction paramètre ; la vie scolaire et les familles n'ont rien.
    for (u, r) in [(cpe, "cpe"), (par, "parent")] {
        assert!(
            interdit(ent.orientation_calendrier_for_actor(etab, u, r, None).await),
            "{r}"
        );
        assert!(
            interdit(ent.orientation_types_charger_for_actor(etab, u, r).await),
            "{r}"
        );
    }
    assert!(
        interdit(
            ent.orientation_parametres_for_actor(etab, adm, "administratif", None)
                .await
        ),
        "paramétrer : direction seule"
    );

    // Paramètres : préréglage sans ligne, première écriture, version optimiste, dates cohérentes.
    let p0 = ent
        .orientation_parametres_for_actor(etab, dir, "direction", None)
        .await
        .unwrap();
    assert_eq!((p0.demi_journees_prevues_defaut, p0.version), (4, 0));
    let annee = p0.annee_id;
    assert!(refus(
        ent.orientation_parametres_maj_for_actor(
            etab,
            dir,
            "direction",
            MajParametres {
                annee_id: None,
                demi_journees_prevues_defaut: 41,
                date_controle_sans_solution: None,
                date_cloture_suivi: None,
                version: None
            }
        )
        .await
    ));
    assert!(refus(
        ent.orientation_parametres_maj_for_actor(
            etab,
            dir,
            "direction",
            MajParametres {
                annee_id: None,
                demi_journees_prevues_defaut: 4,
                date_controle_sans_solution: Some(jour(9, 15)),
                date_cloture_suivi: Some(jour(9, 1)),
                version: None
            }
        )
        .await
    ));
    let p1 = ent
        .orientation_parametres_maj_for_actor(
            etab,
            dir,
            "direction",
            MajParametres {
                annee_id: None,
                demi_journees_prevues_defaut: 6,
                date_controle_sans_solution: Some(jour(9, 15)),
                date_cloture_suivi: Some(jour(10, 31)),
                version: None,
            },
        )
        .await
        .unwrap();
    assert_eq!((p1.demi_journees_prevues_defaut, p1.version), (6, 1));
    let p2 = ent
        .orientation_parametres_maj_for_actor(
            etab,
            dir,
            "direction",
            MajParametres {
                annee_id: None,
                demi_journees_prevues_defaut: 5,
                date_controle_sans_solution: None,
                date_cloture_suivi: None,
                version: Some(1),
            },
        )
        .await
        .unwrap();
    assert_eq!(p2.version, 2);
    assert!(
        conflit(
            ent.orientation_parametres_maj_for_actor(
                etab,
                dir,
                "direction",
                MajParametres {
                    annee_id: None,
                    demi_journees_prevues_defaut: 5,
                    date_controle_sans_solution: None,
                    date_cloture_suivi: None,
                    version: Some(1)
                }
            )
            .await
        ),
        "version périmée"
    );

    // Calendrier : nature inconnue, source obligatoire, une date en vigueur par nature (la nouvelle retire l'ancienne).
    let date = |nature: &str, le, source: &str| NouvelleDate {
        annee_id: None,
        nature: nature.into(),
        le,
        heure: None,
        source: source.into(),
    };
    assert!(refus(
        ent.orientation_date_poser_for_actor(
            etab,
            adm,
            "administratif",
            date("inconnue", jour(3, 1), "BO")
        )
        .await
    ));
    assert!(refus(
        ent.orientation_date_poser_for_actor(
            etab,
            adm,
            "administratif",
            date("psup_voeux_fin", jour(3, 12), " ")
        )
        .await
    ));
    let d1 = ent
        .orientation_date_poser_for_actor(
            etab,
            adm,
            "administratif",
            date("psup_voeux_fin", jour(3, 12), "Calendrier officiel"),
        )
        .await
        .unwrap();
    let d2 = ent
        .orientation_date_poser_for_actor(
            etab,
            adm,
            "administratif",
            date("psup_voeux_fin", jour(3, 13), "Calendrier officiel corrigé"),
        )
        .await
        .unwrap();
    let cal = ent
        .orientation_calendrier_for_actor(etab, dir, "direction", Some(annee))
        .await
        .unwrap();
    assert!(
        cal.iter().filter(|d| d.nature == "psup_voeux_fin").count() == 1
            && cal.iter().any(|d| d.id == d2)
            && !cal.iter().any(|d| d.id == d1)
    );
    assert!(
        introuvable(
            ent.orientation_date_retirer_for_actor(etab, adm, "administratif", d1)
                .await
        ),
        "déjà retirée"
    );
    ent.orientation_date_retirer_for_actor(etab, adm, "administratif", d2)
        .await
        .unwrap();
    // Garde SQL : une date posée ne se réécrit pas.
    let pool = ent.pool_verif();
    assert!(sqlx::query(
        "UPDATE ent_ori_calendrier_date SET le = le + 1 WHERE etablissement_id = $1 AND id = $2"
    )
    .bind(etab)
    .bind(d1)
    .execute(pool)
    .await
    .is_err());

    // Types d'activité : chargement idempotent, ajout, doublon, archivage.
    let n = ent
        .orientation_types_charger_for_actor(etab, adm, "administratif")
        .await
        .unwrap();
    assert!(n >= 1);
    assert_eq!(
        ent.orientation_types_charger_for_actor(etab, adm, "administratif")
            .await
            .unwrap(),
        0
    );
    let code = format!("t_{}", &Uuid::new_v4().simple().to_string()[..8]);
    let t = ent
        .orientation_type_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            NouveauType {
                code: code.clone(),
                libelle: "Rencontre anciens".into(),
                compte_demi_journee: false,
            },
        )
        .await
        .unwrap();
    assert!(conflit(
        ent.orientation_type_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            NouveauType {
                code,
                libelle: "Autre".into(),
                compte_demi_journee: true
            }
        )
        .await
    ));
    assert!(refus(
        ent.orientation_type_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            NouveauType {
                code: "Mauvais Code".into(),
                libelle: "x".into(),
                compte_demi_journee: true
            }
        )
        .await
    ));
    ent.orientation_referentiel_archiver_for_actor(
        etab,
        adm,
        "administratif",
        RefArchivable::Type,
        t,
        true,
    )
    .await
    .unwrap();
    assert!(!ent
        .orientation_types_for_actor(etab, adm, "administratif", false)
        .await
        .unwrap()
        .iter()
        .any(|x| x.id == t));
    assert!(ent
        .orientation_types_for_actor(etab, adm, "administratif", true)
        .await
        .unwrap()
        .iter()
        .any(|x| x.id == t && x.archive));
    assert!(
        sqlx::query("DELETE FROM ent_ori_type_activite WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(t)
            .execute(pool)
            .await
            .is_err(),
        "un référentiel ne se supprime pas"
    );

    // Catalogue : UAI et statut contrôlés.
    let f = |uai: Option<&str>, statut: &str| NouvelleFormation {
        libelle: "Seconde générale et technologique".into(),
        code_bcn: Some("2GT".into()),
        uai: uai.map(Into::into),
        etablissement_libelle: "Lycée Victor Hugo".into(),
        commune: Some("Caen".into()),
        statut: statut.into(),
        voie: None,
        recrutement_particulier: false,
    };
    assert!(refus(
        ent.orientation_formation_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            f(Some("123"), "public")
        )
        .await
    ));
    assert!(refus(
        ent.orientation_formation_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            f(Some("0140001A"), "inconnu")
        )
        .await
    ));
    let fid = ent
        .orientation_formation_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            f(Some("0140001A"), "public"),
        )
        .await
        .unwrap();
    assert!(ent
        .orientation_formations_for_actor(etab, adm, "administratif", false)
        .await
        .unwrap()
        .iter()
        .any(|x| x.id == fid));
    for r in ["parent", "prof"] {
        assert!(
            ent.orientation_formations_for_actor(etab, adm, r, false)
                .await
                .unwrap()
                .iter()
                .any(|x| x.id == fid),
            "{r}"
        );
    }
    assert!(ent
        .orientation_formations_for_actor(etab, adm, "eleve", false)
        .await
        .is_err());
    ent.orientation_referentiel_archiver_for_actor(
        etab,
        adm,
        "administratif",
        RefArchivable::Formation,
        fid,
        true,
    )
    .await
    .unwrap();
    assert!(!ent
        .orientation_formations_for_actor(etab, adm, "administratif", false)
        .await
        .unwrap()
        .iter()
        .any(|x| x.id == fid));
    assert!(
        !ent.orientation_formations_for_actor(etab, adm, "parent", true)
            .await
            .unwrap()
            .iter()
            .any(|x| x.id == fid),
        "archives réservées à la gestion"
    );
    assert!(introuvable(
        ent.orientation_referentiel_archiver_for_actor(
            etab,
            adm,
            "administratif",
            RefArchivable::Formation,
            Uuid::new_v4(),
            true
        )
        .await
    ));

    // Fiche Avenir et avis du chef : direction seule ; référentiel annuel, copie sans écraser.
    assert!(interdit(
        ent.orientation_champ_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            NouveauChamp {
                annee_id: None,
                code: "methode".into(),
                libelle: "Méthode de travail".into(),
                longueur_max: 500
            }
        )
        .await
    ));
    let c = ent
        .orientation_champ_ajouter_for_actor(
            etab,
            dir,
            "direction",
            NouveauChamp {
                annee_id: None,
                code: "methode".into(),
                libelle: "Méthode de travail".into(),
                longueur_max: 500,
            },
        )
        .await
        .unwrap();
    assert!(conflit(
        ent.orientation_champ_ajouter_for_actor(
            etab,
            dir,
            "direction",
            NouveauChamp {
                annee_id: None,
                code: "methode".into(),
                libelle: "Autre".into(),
                longueur_max: 100
            }
        )
        .await
    ));
    assert!(refus(
        ent.orientation_champ_ajouter_for_actor(
            etab,
            dir,
            "direction",
            NouveauChamp {
                annee_id: None,
                code: "long".into(),
                libelle: "x".into(),
                longueur_max: 0
            }
        )
        .await
    ));
    ent.orientation_avis_valeur_ajouter_for_actor(
        etab,
        dir,
        "direction",
        NouvelleAvisValeur {
            annee_id: None,
            code: "reserve".into(),
            libelle: "Réservé".into(),
            rang: 4,
            exige_relecture: true,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        ent.orientation_champs_for_actor(etab, dir, "direction", None)
            .await
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        ent.orientation_avis_valeurs_for_actor(etab, dir, "direction", None)
            .await
            .unwrap()[0]
            .rang,
        4
    );
    // Copie vers une autre année (créée pour le test).
    let suivante = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_annee_scolaire (id, etablissement_id, libelle, date_debut, date_fin, courante) VALUES ($1, $2, $3, '2090-09-01', '2091-07-05', false)")
        .bind(suivante).bind(etab).bind(format!("2090-{}", &suivante.simple().to_string()[..4])).execute(pool).await.unwrap();
    assert!(refus(
        ent.orientation_referentiels_copier_for_actor(etab, dir, "direction", annee, annee)
            .await
    ));
    assert_eq!(
        ent.orientation_referentiels_copier_for_actor(etab, dir, "direction", annee, suivante)
            .await
            .unwrap(),
        (1, 1)
    );
    assert_eq!(
        ent.orientation_referentiels_copier_for_actor(etab, dir, "direction", annee, suivante)
            .await
            .unwrap(),
        (0, 0),
        "rejouable, rien n'est écrasé"
    );
    ent.orientation_referentiel_archiver_for_actor(
        etab,
        dir,
        "direction",
        RefArchivable::Champ,
        c,
        true,
    )
    .await
    .unwrap();
    assert!(ent
        .orientation_champs_for_actor(etab, dir, "direction", None)
        .await
        .unwrap()
        .is_empty());
}
