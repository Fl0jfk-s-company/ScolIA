//! Socle 37 orientation, lot OR5 : Affelnet (campagne, vœux, liste de saisie, résultats par tour, inscription), éprouvé contre PostgreSQL.

use super::tests_sante_s3::{interdit, labo, refus};
use crate::orientation_or1::{MajParametres, NouvelleDate, NouvelleFormation};
use crate::orientation_or5::{NouveauResultat, NouveauVoeu, OuvertureCampagne};
use crate::service::{EntDbError, RefusMetier};
use chrono::{Duration, NaiveDate, Utc};
use uuid::Uuid;

fn conflit<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Refus(RefusMetier::Conflit, _)))
}

#[tokio::test]
async fn or5_affelnet_voeux_saisie_resultats() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, adm, cpe, par, par_tom) = (
        cast.direction.user_id,
        cast.administratif.user_id,
        cast.cpe.user_id,
        cast.parent_lea.user_id,
        cast.parent_tom.user_id,
    );
    let (lea, tom) = (cast.eleve_lea_id, cast.eleve_tom_id);
    let pool = ent.pool_verif();
    ent.referentiel_annee_courante_assuree(etab).await.unwrap();
    let _ = ent
        .orientation_parametres_maj_for_actor(
            etab,
            dir,
            "direction",
            MajParametres {
                annee_id: None,
                demi_journees_prevues_defaut: 4,
                date_controle_sans_solution: None,
                date_cloture_suivi: None,
                version: None,
            },
        )
        .await;

    // Campagne : gestionnaires ; une par année ; nombre de vœux paramétré.
    assert!(interdit(
        ent.orientation_aff_campagne_ouvrir_for_actor(
            etab,
            par,
            "parent",
            OuvertureCampagne {
                annee_id: None,
                nb_voeux_max: None
            }
        )
        .await
    ));
    assert!(refus(
        ent.orientation_aff_campagne_ouvrir_for_actor(
            etab,
            adm,
            "administratif",
            OuvertureCampagne {
                annee_id: None,
                nb_voeux_max: Some(0)
            }
        )
        .await
    ));
    let _ = ent
        .orientation_aff_campagne_ouvrir_for_actor(
            etab,
            adm,
            "administratif",
            OuvertureCampagne {
                annee_id: None,
                nb_voeux_max: Some(3),
            },
        )
        .await;
    assert!(conflit(
        ent.orientation_aff_campagne_ouvrir_for_actor(
            etab,
            adm,
            "administratif",
            OuvertureCampagne {
                annee_id: None,
                nb_voeux_max: None
            }
        )
        .await
    ));
    let c = ent
        .orientation_aff_campagne_for_actor(etab, dir, "direction", None)
        .await
        .unwrap();
    let nb = c.nb_voeux_max;
    assert!(interdit(
        ent.orientation_aff_campagne_for_actor(etab, cpe, "cpe", None)
            .await
    ));

    // Catalogue : un lycée public complet, un lycée privé sans codes.
    let f = |libelle: &str, uai: Option<&str>, bcn: Option<&str>, statut: &str| NouvelleFormation {
        libelle: libelle.into(),
        code_bcn: bcn.map(Into::into),
        uai: uai.map(Into::into),
        etablissement_libelle: "Lycée test OR5".into(),
        commune: Some("Caen".into()),
        statut: statut.into(),
        voie: None,
        recrutement_particulier: false,
    };
    let pub_ = ent
        .orientation_formation_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            f("2de GT OR5", Some("0140001A"), Some("2GT"), "public"),
        )
        .await
        .unwrap();
    let priv_ = ent
        .orientation_formation_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            f("2de pro OR5", None, None, "prive_contrat"),
        )
        .await
        .unwrap();

    // Vœux : un par rang et par formation ; rang dans la limite de la campagne ; la famille déclare, la famille d'un autre élève non.
    let voeu = |eleve, formation_id, rang| NouveauVoeu {
        eleve_id: eleve,
        formation_id,
        rang,
    };
    let ancien: Vec<_> = ent
        .orientation_aff_voeux_eleve_for_actor(etab, adm, "administratif", lea)
        .await
        .unwrap();
    for v in ancien {
        ent.orientation_aff_voeu_retirer_for_actor(etab, adm, "administratif", v.id)
            .await
            .unwrap();
    }
    assert!(refus(
        ent.orientation_aff_voeu_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            voeu(lea, pub_, nb + 1)
        )
        .await
    ));
    assert!(
        ent.orientation_aff_voeu_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            voeu(lea, Uuid::new_v4(), 1)
        )
        .await
        .is_err(),
        "formation inconnue"
    );
    assert!(
        ent.orientation_aff_voeu_ajouter_for_actor(etab, par_tom, "parent", voeu(lea, pub_, 1))
            .await
            .is_err(),
        "pas son enfant"
    );
    assert!(interdit(
        ent.orientation_aff_voeu_ajouter_for_actor(etab, cpe, "cpe", voeu(lea, pub_, 1))
            .await
    ));
    let v1 = ent
        .orientation_aff_voeu_ajouter_for_actor(etab, par, "parent", voeu(lea, pub_, 1))
        .await
        .unwrap();
    assert!(
        conflit(
            ent.orientation_aff_voeu_ajouter_for_actor(
                etab,
                adm,
                "administratif",
                voeu(lea, priv_, 1)
            )
            .await
        ),
        "rang pris"
    );
    assert!(
        conflit(
            ent.orientation_aff_voeu_ajouter_for_actor(
                etab,
                adm,
                "administratif",
                voeu(lea, pub_, 2)
            )
            .await
        ),
        "formation déjà demandée"
    );
    let v2 = ent
        .orientation_aff_voeu_ajouter_for_actor(etab, adm, "administratif", voeu(lea, priv_, 2))
        .await
        .unwrap();
    let lv = ent
        .orientation_aff_voeux_eleve_for_actor(etab, par, "parent", lea)
        .await
        .unwrap();
    assert_eq!(
        lv.iter()
            .map(|v| (v.rang, v.origine.as_str(), v.demarche_requise))
            .collect::<Vec<_>>(),
        vec![(1, "famille", false), (2, "equipe", true)]
    );
    assert!(
        interdit(
            ent.orientation_aff_voeu_retirer_for_actor(etab, par, "parent", v2)
                .await
        ),
        "la famille ne retire que ce qu'elle a déclaré"
    );

    // Démarche directe : vœu privé seulement, pas par la famille.
    let jour = NaiveDate::from_ymd_opt(2027, 2, 1).unwrap();
    assert!(conflit(
        ent.orientation_aff_demarche_faite_for_actor(etab, adm, "administratif", v1, jour)
            .await
    ));
    assert!(interdit(
        ent.orientation_aff_demarche_faite_for_actor(etab, par, "parent", v2, jour)
            .await
    ));
    ent.orientation_aff_demarche_faite_for_actor(etab, adm, "administratif", v2, jour)
        .await
        .unwrap();

    // Liste de saisie : ce qui manque ; saisie demandée par la famille ; coche horodatée ; correction motivée ; vœu modifié → coche levée.
    assert!(interdit(
        ent.orientation_aff_liste_saisie_for_actor(etab, par, "parent")
            .await
    ));
    ent.orientation_aff_saisie_demander_for_actor(etab, par, "parent", lea)
        .await
        .unwrap();
    assert!(interdit(
        ent.orientation_aff_saisie_demander_for_actor(etab, adm, "administratif", lea)
            .await
    ));
    let ligne = |l: Vec<crate::orientation_or5::LigneSaisie>| {
        l.into_iter().find(|x| x.eleve_id == lea).unwrap()
    };
    let l = ligne(
        ent.orientation_aff_liste_saisie_for_actor(etab, adm, "administratif")
            .await
            .unwrap(),
    );
    assert!(l.saisie_demandee && l.saisi_le.is_none() && l.voeux.len() == 2);
    assert!(
        l.manque.contains(&"code_bcn_manquant:2".to_string())
            && l.manque.contains(&"uai_manquant:2".to_string())
            && !l.manque.iter().any(|m| m.ends_with(":1"))
    );
    assert!(
        conflit(
            ent.orientation_aff_saisie_cocher_for_actor(etab, adm, "administratif", tom)
                .await
        ),
        "aucun vœu à saisir"
    );
    assert!(interdit(
        ent.orientation_aff_saisie_cocher_for_actor(etab, par, "parent", lea)
            .await
    ));
    ent.orientation_aff_saisie_cocher_for_actor(etab, adm, "administratif", lea)
        .await
        .unwrap();
    assert!(conflit(
        ent.orientation_aff_saisie_cocher_for_actor(etab, adm, "administratif", lea)
            .await
    ));
    assert!(ligne(
        ent.orientation_aff_liste_saisie_for_actor(etab, adm, "administratif")
            .await
            .unwrap()
    )
    .saisi_le
    .is_some());
    assert!(refus(
        ent.orientation_aff_saisie_corriger_for_actor(etab, adm, "administratif", lea, " ".into())
            .await
    ));
    ent.orientation_aff_saisie_corriger_for_actor(
        etab,
        adm,
        "administratif",
        lea,
        "Coché pour le mauvais élève".into(),
    )
    .await
    .unwrap();
    ent.orientation_aff_saisie_cocher_for_actor(etab, adm, "administratif", lea)
        .await
        .unwrap();
    ent.orientation_aff_voeu_retirer_for_actor(etab, par, "parent", v1)
        .await
        .unwrap();
    assert!(
        ligne(
            ent.orientation_aff_liste_saisie_for_actor(etab, adm, "administratif")
                .await
                .unwrap()
        )
        .saisi_le
        .is_none(),
        "un vœu change : la saisie est à refaire"
    );
    assert!(
        sqlx::query("UPDATE ent_ori_aff_trace SET motif = 'x' WHERE etablissement_id = $1")
            .bind(etab)
            .execute(pool)
            .await
            .is_err(),
        "trace en ajout seul"
    );
    assert!(sqlx::query(
        "UPDATE ent_ori_aff_voeu SET rang = 9 WHERE etablissement_id = $1 AND id = $2"
    )
    .bind(etab)
    .bind(v2)
    .execute(pool)
    .await
    .is_err());
    assert!(
        sqlx::query("DELETE FROM ent_ori_aff_voeu WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(v2)
            .execute(pool)
            .await
            .is_err()
    );

    // Résultats : validations ; tour remplacé avec historique ; la famille ne voit le résultat du secrétariat qu'à la date nationale (R-OR16),
    // sa propre déclaration n'écrase jamais le secrétariat (R-OR30).
    let res = |eleve, tour, issue: &str, formation_id, rang_liste| NouveauResultat {
        eleve_id: eleve,
        tour,
        issue: issue.into(),
        formation_id,
        rang_liste,
    };
    assert!(refus(
        ent.orientation_aff_resultat_saisir_for_actor(
            etab,
            adm,
            "administratif",
            res(lea, 4, "non_affecte", None, None)
        )
        .await
    ));
    assert!(refus(
        ent.orientation_aff_resultat_saisir_for_actor(
            etab,
            adm,
            "administratif",
            res(lea, 1, "affecte", None, None)
        )
        .await
    ));
    assert!(refus(
        ent.orientation_aff_resultat_saisir_for_actor(
            etab,
            adm,
            "administratif",
            res(lea, 1, "liste_supplementaire", None, None)
        )
        .await
    ));
    assert!(refus(
        ent.orientation_aff_resultat_saisir_for_actor(
            etab,
            adm,
            "administratif",
            res(lea, 1, "non_affecte", Some(pub_), None)
        )
        .await
    ));
    assert!(interdit(
        ent.orientation_aff_resultat_saisir_for_actor(
            etab,
            par,
            "parent",
            res(lea, 1, "non_affecte", None, None)
        )
        .await
    ));
    let r1 = ent
        .orientation_aff_resultat_saisir_for_actor(
            etab,
            adm,
            "administratif",
            res(lea, 1, "liste_supplementaire", None, Some(12)),
        )
        .await
        .unwrap();
    let r2 = ent
        .orientation_aff_resultat_saisir_for_actor(
            etab,
            adm,
            "administratif",
            res(lea, 1, "affecte", Some(pub_), None),
        )
        .await
        .unwrap();
    let staff = ent
        .orientation_aff_resultats_eleve_for_actor(etab, adm, "administratif", lea)
        .await
        .unwrap();
    assert_eq!(
        (staff.len(), staff.iter().filter(|r| r.actif).count()),
        (2, 1),
        "le dernier fait foi, l'historique reste"
    );
    assert!(
        staff.iter().any(|r| r.id == r1 && !r.actif) && staff.iter().any(|r| r.id == r2 && r.actif)
    );
    assert!(
        ent.orientation_aff_resultats_eleve_for_actor(etab, par, "parent", lea)
            .await
            .unwrap()
            .is_empty(),
        "pas de date nationale : rien pour la famille"
    );
    assert!(
        conflit(
            ent.orientation_aff_resultat_declarer_for_actor(
                etab,
                par,
                "parent",
                res(lea, 1, "non_affecte", None, None)
            )
            .await
        ),
        "n'écrase jamais le secrétariat"
    );
    let d2 = ent
        .orientation_aff_resultat_declarer_for_actor(
            etab,
            par,
            "parent",
            res(lea, 2, "affecte", Some(pub_), None),
        )
        .await
        .unwrap();
    assert!(interdit(
        ent.orientation_aff_resultat_declarer_for_actor(
            etab,
            adm,
            "administratif",
            res(lea, 2, "non_affecte", None, None)
        )
        .await
    ));
    let vf = ent
        .orientation_aff_resultats_eleve_for_actor(etab, par, "parent", lea)
        .await
        .unwrap();
    assert!(
        vf.len() == 1 && vf[0].declare_par == "famille" && !vf[0].confirme,
        "marquée « déclarée par la famille » jusqu'à confirmation"
    );
    ent.orientation_aff_resultat_confirmer_for_actor(etab, adm, "administratif", d2)
        .await
        .unwrap();
    assert!(
        conflit(
            ent.orientation_aff_resultat_confirmer_for_actor(etab, adm, "administratif", d2)
                .await
        ) || ent
            .orientation_aff_resultat_confirmer_for_actor(etab, adm, "administratif", d2)
            .await
            .is_err()
    );
    // Date nationale atteinte : la famille voit le résultat du secrétariat.
    let hier = (Utc::now() - Duration::days(1)).date_naive();
    ent.orientation_date_poser_for_actor(
        etab,
        adm,
        "administratif",
        NouvelleDate {
            annee_id: None,
            nature: "affelnet_resultats".into(),
            le: hier,
            heure: None,
            source: "Calendrier test OR5".into(),
        },
    )
    .await
    .unwrap();
    let vf = ent
        .orientation_aff_resultats_eleve_for_actor(etab, par, "parent", lea)
        .await
        .unwrap();
    assert!(
        vf.iter().any(|r| r.id == r2) && !vf.iter().any(|r| r.id == r1 && r.actif),
        "à la date nationale, le résultat du secrétariat est visible"
    );
    assert!(ent
        .orientation_aff_resultats_eleve_for_actor(etab, par_tom, "parent", lea)
        .await
        .is_err());
    assert!(interdit(
        ent.orientation_aff_resultats_eleve_for_actor(etab, cpe, "cpe", lea)
            .await
    ));

    // Inscription effective : une fois ; non affecté impossible ; liste des non inscrits.
    assert!(ent
        .orientation_aff_non_inscrits_for_actor(etab, dir, "direction")
        .await
        .unwrap()
        .iter()
        .any(|x| x.eleve_id == lea));
    assert!(
        conflit(
            ent.orientation_aff_inscription_declarer_for_actor(
                etab,
                adm,
                "administratif",
                r1,
                None
            )
            .await
        ) || ent
            .orientation_aff_inscription_declarer_for_actor(etab, adm, "administratif", r1, None)
            .await
            .is_err(),
        "résultat remplacé"
    );
    ent.orientation_aff_inscription_declarer_for_actor(etab, par, "parent", r2, Some(jour))
        .await
        .unwrap();
    assert!(conflit(
        ent.orientation_aff_inscription_declarer_for_actor(etab, adm, "administratif", r2, None)
            .await
    ));
    assert!(!ent
        .orientation_aff_non_inscrits_for_actor(etab, dir, "direction")
        .await
        .unwrap()
        .iter()
        .any(|x| x.eleve_id == lea && x.tour == 1));
    assert!(sqlx::query("UPDATE ent_ori_aff_resultat SET issue = 'non_affecte', formation_id = NULL WHERE etablissement_id = $1 AND id = $2").bind(etab).bind(r2).execute(pool).await.is_err());
    assert!(sqlx::query(
        "DELETE FROM ent_ori_aff_resultat WHERE etablissement_id = $1 AND id = $2"
    )
    .bind(etab)
    .bind(r2)
    .execute(pool)
    .await
    .is_err());
    let c = ent
        .orientation_aff_campagne_for_actor(etab, dir, "direction", None)
        .await
        .unwrap();
    assert!(c.affectes >= 1 && c.eleves_avec_voeux >= 1);
}
