//! Socle 34 santé, lot S2a : mouvements de l'infirmerie et registre, éprouvés contre PostgreSQL (feature `labo`).
//! Sans `ENT_DATABASE_URL`, les scénarios sont ignorés. Chaque test part d'un établissement semé, en N-0.

use super::*;
use crate::sante_s1::AjoutMembre;
use crate::sante_s2::{
    Arrivee, Correction, DeclarationInfirmerie, Envoyer, Fermer, FiltreRegistre, Issue,
    PremiersSecours,
};
use chrono::{Duration, Utc};
use ent_auth::Role;
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    Some((ent, cast))
}

fn refus<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Refus(..)))
}

fn interdit<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Forbidden))
}

const INF: &str = "infirmerie";

/// N-1 (attestation fictive du labo) et la première infirmière au cercle.
async fn n1_avec_infirmiere(ent: &PgEnt, cast: &LaboCast) -> Uuid {
    let etab = cast.etablissement_id;
    ent.sante_niveau_labo(etab, true).await.unwrap();
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let inf = cast.infirmieres[0].user_id;
    ent.sante_cercle_ajouter_for_actor(
        etab,
        cast.direction.user_id,
        "direction",
        AjoutMembre {
            user_id: inf,
            fonction: "infirmier".into(),
            du: jour,
            au: None,
        },
    )
    .await
    .unwrap();
    inf
}

fn arrivee(eleve_id: Uuid) -> Arrivee {
    Arrivee {
        eleve_id,
        arrivee_le: None,
        contexte: None,
        confidentiel: false,
    }
}

fn issue(i: &str) -> Issue {
    Issue {
        issue: i.into(),
        issue_le: None,
        secours_numero: None,
        secours_appel_le: None,
    }
}

async fn compter(ent: &PgEnt, sql: &str, etab: Uuid, id: Uuid) -> i64 {
    sqlx::query_scalar(sql)
        .bind(etab)
        .bind(id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
}

#[tokio::test]
async fn s2a_n0_infirmerie_fermee_et_premiers_secours() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (cpe, dir, prof) = (
        (cast.cpe.user_id, "cpe"),
        (cast.direction.user_id, "direction"),
        (cast.prof.user_id, "prof"),
    );
    let lea = cast.eleve_lea_id;
    let ps = |eleve_id, mesures: &[&str]| PremiersSecours {
        eleve_id,
        survenu_le: None,
        contexte: None,
        mesures: mesures.iter().map(|m| m.to_string()).collect(),
        issue: None,
        secours_numero: None,
    };

    // N-0 : aucune ligne de santé (R-S35) ; l'état de l'infirmerie, qui n'en est pas une, répond.
    assert!(refus(
        ent.sante_envoyer_for_actor(
            etab,
            cpe.0,
            cpe.1,
            Envoyer {
                eleve_id: lea,
                urgent: false
            }
        )
        .await
    ));
    assert!(refus(
        ent.sante_premiers_secours_for_actor(etab, cpe.0, cpe.1, ps(lea, &["froid"]))
            .await
    ));
    assert!(ent
        .sante_infirmerie_etat_for_actor(etab, prof.0, prof.1)
        .await
        .is_ok());
    assert!(interdit(
        ent.sante_infirmerie_etat_for_actor(etab, cast.parent_lea.user_id, "parent")
            .await
    ));

    // N-1 sans soignant au cercle : infirmerie fermée (CS-63), envoi refusé avec la consigne, premiers secours admis.
    ent.sante_niveau_labo(etab, true).await.unwrap();
    let e = ent
        .sante_infirmerie_etat_for_actor(etab, cpe.0, cpe.1)
        .await
        .unwrap();
    assert_eq!((e.ouverte, e.cause), (false, Some("sans_soignant")));
    assert!(e.consigne.is_some());
    match ent
        .sante_envoyer_for_actor(
            etab,
            cpe.0,
            cpe.1,
            Envoyer {
                eleve_id: lea,
                urgent: true,
            },
        )
        .await
    {
        Err(EntDbError::Refus(_, m)) => assert!(m.contains("15"), "consigne d'urgence : {m}"),
        r => panic!("envoi refusé attendu : {r:?}"),
    }
    assert!(
        refus(
            ent.sante_premiers_secours_for_actor(etab, cpe.0, cpe.1, ps(lea, &[]))
                .await
        ),
        "au moins une mesure"
    );
    assert!(
        refus(
            ent.sante_premiers_secours_for_actor(etab, cpe.0, cpe.1, ps(lea, &["doliprane"]))
                .await
        ),
        "codes"
    );
    assert!(interdit(
        ent.sante_premiers_secours_for_actor(etab, prof.0, prof.1, ps(lea, &["froid"]))
            .await
    ));
    let p = ent
        .sante_premiers_secours_for_actor(etab, cpe.0, cpe.1, ps(lea, &["froid", "surveillance"]))
        .await
        .unwrap();
    assert_eq!(
        (p.origine.as_str(), p.issue.as_deref(), p.a_valider),
        ("premiers_secours", Some("retour_classe"), true)
    );
    assert_eq!(p.mesures, vec!["froid", "surveillance"]);

    // Une infirmière au cercle : ouverte ; les premiers secours de journée sont alors refusés (on envoie l'élève).
    let inf = n1_avec_infirmiere(&ent, &cast).await;
    assert!(
        ent.sante_infirmerie_etat_for_actor(etab, cpe.0, cpe.1)
            .await
            .unwrap()
            .ouverte
    );
    assert!(refus(
        ent.sante_premiers_secours_for_actor(etab, cpe.0, cpe.1, ps(lea, &["froid"]))
            .await
    ));
    let mut nuit = ps(lea, &["repos_allonge"]);
    nuit.contexte = Some("nuit_internat".into());
    ent.sante_premiers_secours_for_actor(etab, cpe.0, cpe.1, nuit)
        .await
        .unwrap();

    // Validation par l'infirmière, une fois ; jamais par la vie scolaire.
    assert!(interdit(
        ent.sante_valider_premiers_secours_for_actor(etab, cpe.0, cpe.1, p.id)
            .await
    ));
    let v = ent
        .sante_valider_premiers_secours_for_actor(etab, inf, INF, p.id)
        .await
        .unwrap();
    assert!(!v.a_valider);
    assert!(refus(
        ent.sante_valider_premiers_secours_for_actor(etab, inf, INF, p.id)
            .await
    ));

    // Fermeture déclarée (absence) par l'infirmière ; la direction rouvre ; une fermeture ne se chevauche pas.
    let f = ent
        .sante_infirmerie_fermer_for_actor(
            etab,
            inf,
            INF,
            Fermer {
                debut: None,
                fin_prevue: Some(Utc::now() + Duration::hours(4)),
                motif: "absence".into(),
            },
        )
        .await
        .unwrap();
    assert!(refus(
        ent.sante_infirmerie_fermer_for_actor(
            etab,
            dir.0,
            dir.1,
            Fermer {
                debut: None,
                fin_prevue: None,
                motif: "formation".into()
            }
        )
        .await
    ));
    assert!(refus(
        ent.sante_infirmerie_fermer_for_actor(
            etab,
            inf,
            INF,
            Fermer {
                debut: None,
                fin_prevue: None,
                motif: "vacances".into()
            }
        )
        .await
    ));
    assert!(interdit(
        ent.sante_infirmerie_fermer_for_actor(
            etab,
            cpe.0,
            cpe.1,
            Fermer {
                debut: None,
                fin_prevue: None,
                motif: "absence".into()
            }
        )
        .await
    ));
    let e = ent
        .sante_infirmerie_etat_for_actor(etab, cpe.0, cpe.1)
        .await
        .unwrap();
    assert_eq!((e.ouverte, e.cause), (false, Some("fermeture")));
    assert!(refus(
        ent.sante_envoyer_for_actor(
            etab,
            cpe.0,
            cpe.1,
            Envoyer {
                eleve_id: lea,
                urgent: false
            }
        )
        .await
    ));
    ent.sante_infirmerie_rouvrir_for_actor(etab, dir.0, dir.1, f.id)
        .await
        .unwrap();
    assert!(
        ent.sante_infirmerie_rouvrir_for_actor(etab, dir.0, dir.1, f.id)
            .await
            .is_err(),
        "une fois"
    );
    assert!(
        ent.sante_infirmerie_etat_for_actor(etab, cpe.0, cpe.1)
            .await
            .unwrap()
            .ouverte
    );

    // Défense en base : fermeture et mesures ne se réécrivent pas.
    let pv = ent.pool_verif();
    assert!(
        sqlx::query("UPDATE ent_san_fermeture SET motif = 'autre' WHERE id = $1")
            .bind(f.id)
            .execute(pv)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM ent_san_mouvement_mesure WHERE mouvement_id = $1")
            .bind(p.id)
            .execute(pv)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("UPDATE ent_san_mouvement SET valide_le = now() WHERE id = $1")
            .bind(p.id)
            .execute(pv)
            .await
            .is_err(),
        "validation posée une fois"
    );
}

#[tokio::test]
async fn s2a_envoi_arrivee_appel_repos_retour() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (cpe, dir, prof) = (
        (cast.cpe.user_id, "cpe"),
        (cast.direction.user_id, "direction"),
        (cast.prof.user_id, "prof"),
    );
    let lea = cast.eleve_lea_id;
    let inf = n1_avec_infirmiere(&ent, &cast).await;

    // Le professeur envoie un élève de sa classe (urgent), jamais deux fois ; aucun motif n'existe dans la saisie.
    let env = ent
        .sante_envoyer_for_actor(
            etab,
            prof.0,
            prof.1,
            Envoyer {
                eleve_id: lea,
                urgent: true,
            },
        )
        .await
        .unwrap();
    assert_eq!(env.statut, "en_route");
    assert!(refus(
        ent.sante_envoyer_for_actor(
            etab,
            cpe.0,
            cpe.1,
            Envoyer {
                eleve_id: lea,
                urgent: false
            }
        )
        .await
    ));
    assert!(interdit(
        ent.sante_envoyer_for_actor(
            etab,
            cast.parent_lea.user_id,
            "parent",
            Envoyer {
                eleve_id: lea,
                urgent: false
            }
        )
        .await
    ));

    // La vie scolaire le voit en route ; la file de l'infirmière aussi (prioritaire).
    let vs = ent
        .sante_vie_scolaire_for_actor(etab, cpe.0, cpe.1)
        .await
        .unwrap();
    assert!(vs.en_route.iter().any(|x| x.eleve_id == lea && x.urgent));
    assert!(interdit(
        ent.sante_vie_scolaire_for_actor(etab, prof.0, prof.1).await
    ));
    assert!(interdit(ent.sante_file_for_actor(etab, cpe.0, cpe.1).await));
    let file = ent.sante_file_for_actor(etab, inf, INF).await.unwrap();
    assert_eq!(file.en_route.first().map(|m| m.eleve_id), Some(lea));

    // Arrivée : l'infirmière du cercle seulement (une autre infirmière, hors cercle, est refusée).
    if let Some(autre) = cast.infirmieres.get(1) {
        assert!(interdit(
            ent.sante_arrivee_for_actor(etab, autre.user_id, INF, arrivee(lea))
                .await
        ));
    }
    assert!(interdit(
        ent.sante_arrivee_for_actor(etab, cpe.0, cpe.1, arrivee(lea))
            .await
    ));
    let m = ent
        .sante_arrivee_for_actor(etab, inf, INF, arrivee(lea))
        .await
        .unwrap();
    assert_eq!(
        (m.id, m.origine.as_str(), m.a_posteriori),
        (env.mouvement_id, "envoye", false)
    );
    assert!(
        refus(
            ent.sante_arrivee_for_actor(etab, inf, INF, arrivee(lea))
                .await
        ),
        "déjà présent"
    );

    // L'appel voit « à l'infirmerie » (situation publiée, sans motif) : l'élève n'est pas absent (CS-65).
    let lieu: Option<String> = sqlx::query_scalar(
        "SELECT lieu_code FROM ent_asd_situation WHERE etablissement_id = $1 AND origine_ref_id = $2 AND etat = 'active'")
        .bind(etab).bind(m.id).fetch_optional(ent.pool_verif()).await.unwrap();
    assert_eq!(lieu.as_deref(), Some("infirmerie"));

    // Vie scolaire et direction : présent, sans motif ; repos posé par l'infirmière.
    let r = ent
        .sante_repos_for_actor(etab, inf, INF, m.id, 30)
        .await
        .unwrap();
    assert!(r.repos_jusqua.is_some());
    assert!(refus(
        ent.sante_repos_for_actor(etab, inf, INF, m.id, 500).await
    ));
    for qui in [cpe, dir] {
        let vs = ent
            .sante_vie_scolaire_for_actor(etab, qui.0, qui.1)
            .await
            .unwrap();
        let p = vs
            .presents
            .iter()
            .find(|x| x.eleve_id == lea)
            .expect("présent");
        assert!(p.en_repos);
    }

    // Issue : la remise à la famille passe par l'écran de remise (S2b) ; retour en classe avec billet ; une fois.
    assert!(refus(
        ent.sante_issue_for_actor(etab, inf, INF, m.id, issue("domicile"))
            .await
    ));
    assert!(
        refus(
            ent.sante_issue_for_actor(etab, inf, INF, m.id, issue("non_arrive"))
                .await
        ),
        "il est arrivé"
    );
    let fin = ent
        .sante_issue_for_actor(etab, inf, INF, m.id, issue("retour_classe"))
        .await
        .unwrap();
    assert_eq!(fin.issue.as_deref(), Some("retour_classe"));
    assert!(refus(
        ent.sante_issue_for_actor(etab, inf, INF, m.id, issue("secours"))
            .await
    ));
    let fin_heure: Option<chrono::NaiveTime> = sqlx::query_scalar(
        "SELECT fin_heure FROM ent_asd_situation WHERE etablissement_id = $1 AND origine_ref_id = $2")
        .bind(etab).bind(m.id).fetch_one(ent.pool_verif()).await.unwrap();
    assert!(
        fin_heure.is_some(),
        "la situation de l'appel se termine à l'issue"
    );

    // Billet de retour : l'envoyeur voit « retour en classe » et l'heure, jamais de motif.
    let suivi = ent
        .sante_mes_envois_for_actor(etab, prof.0, prof.1)
        .await
        .unwrap();
    let s = suivi.iter().find(|x| x.mouvement_id == m.id).unwrap();
    assert_eq!(s.statut, "retour_en_classe");
    assert!(s.retour_le.is_some());
    assert!(!ent
        .sante_vie_scolaire_for_actor(etab, cpe.0, cpe.1)
        .await
        .unwrap()
        .presents
        .iter()
        .any(|x| x.eleve_id == lea));

    // Défense en base : l'issue ne se réécrit pas ; un mouvement ne se supprime pas ; un seul ouvert par élève.
    let pv = ent.pool_verif();
    assert!(
        sqlx::query("UPDATE ent_san_mouvement SET issue = 'secours' WHERE id = $1")
            .bind(m.id)
            .execute(pv)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("UPDATE ent_san_mouvement SET eleve_id = $2 WHERE id = $1")
            .bind(m.id)
            .bind(cast.eleve_tom_id)
            .execute(pv)
            .await
            .is_err()
    );
    assert!(sqlx::query("DELETE FROM ent_san_mouvement WHERE id = $1")
        .bind(m.id)
        .execute(pv)
        .await
        .is_err());

    // Un envoi jamais arrivé se clôt « jamais arrivé » ; l'envoyeur le lit.
    let env = ent
        .sante_envoyer_for_actor(
            etab,
            cpe.0,
            cpe.1,
            Envoyer {
                eleve_id: lea,
                urgent: false,
            },
        )
        .await
        .unwrap();
    assert!(refus(
        ent.sante_issue_for_actor(etab, inf, INF, env.mouvement_id, issue("retour_classe"))
            .await
    ));
    ent.sante_issue_for_actor(etab, inf, INF, env.mouvement_id, issue("non_arrive"))
        .await
        .unwrap();
    let suivi = ent
        .sante_mes_envois_for_actor(etab, cpe.0, cpe.1)
        .await
        .unwrap();
    assert_eq!(
        suivi
            .iter()
            .find(|x| x.mouvement_id == env.mouvement_id)
            .unwrap()
            .statut,
        "non_arrive"
    );
}

#[tokio::test]
async fn s2a_confidentiel_secours_depart_et_corrections() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (cpe, prof) = ((cast.cpe.user_id, "cpe"), (cast.prof.user_id, "prof"));
    let (lea, tom) = (cast.eleve_lea_id, cast.eleve_tom_id);
    let inf = n1_avec_infirmiere(&ent, &cast).await;

    // Mouvement confidentiel (R-S50) : situation neutre, absent de la vue de la vie scolaire.
    let c = ent
        .sante_arrivee_for_actor(
            etab,
            inf,
            INF,
            Arrivee {
                confidentiel: true,
                ..arrivee(lea)
            },
        )
        .await
        .unwrap();
    assert!(c.confidentiel);
    let (lieu, ref_id, auteur): (Option<String>, Option<Uuid>, Option<Uuid>) = sqlx::query_as(
        "SELECT s.lieu_code, s.origine_ref_id, s.cree_par FROM ent_asd_situation s
           JOIN ent_san_mouvement m ON m.etablissement_id = s.etablissement_id AND m.situation_id = s.id
          WHERE m.etablissement_id = $1 AND m.id = $2")
        .bind(etab).bind(c.id).fetch_one(ent.pool_verif()).await.unwrap();
    assert_eq!(lieu.as_deref(), Some("autre_activite"), "aucun lieu publié");
    assert_eq!(
        (ref_id, auteur),
        (None, None),
        "ni lien vers le mouvement ni auteur sur la situation neutre"
    );
    assert_eq!(
        crate::assiduite_as2::libelle_court("localisation", Some("autre_activite")),
        "autre activité"
    );
    let vs = ent
        .sante_vie_scolaire_for_actor(etab, cpe.0, cpe.1)
        .await
        .unwrap();
    assert!(!vs.presents.iter().any(|x| x.eleve_id == lea));
    // Il quitte l'infirmerie sans autorisation (CS-18) : à rechercher, sans lieu, même confidentiel.
    ent.sante_issue_for_actor(etab, inf, INF, c.id, issue("parti_sans_autorisation"))
        .await
        .unwrap();
    let vs = ent
        .sante_vie_scolaire_for_actor(etab, cpe.0, cpe.1)
        .await
        .unwrap();
    assert!(vs.a_rechercher.iter().any(|x| x.eleve_id == lea));
    assert!(
        sqlx::query("UPDATE ent_san_mouvement SET confidentiel = false WHERE id = $1")
            .bind(c.id)
            .execute(ent.pool_verif())
            .await
            .is_err(),
        "la confidentialité se décide à l'arrivée"
    );

    // Saisie différée (SAN-301) : trois heures avant, tracée ; au-delà de 48 heures, refusée.
    let ancien = Utc::now() - Duration::hours(49);
    assert!(refus(
        ent.sante_arrivee_for_actor(
            etab,
            inf,
            INF,
            Arrivee {
                arrivee_le: Some(ancien),
                ..arrivee(tom)
            }
        )
        .await
    ));
    let a = ent
        .sante_arrivee_for_actor(
            etab,
            inf,
            INF,
            Arrivee {
                arrivee_le: Some(Utc::now() - Duration::hours(3)),
                contexte: Some("journee".into()),
                ..arrivee(tom)
            },
        )
        .await
        .unwrap();
    assert!(a.a_posteriori);

    // Secours (SAN-136, CS-17) : numéro exigé ; arrivée des secours une fois, après l'appel.
    assert!(refus(
        ent.sante_issue_for_actor(etab, inf, INF, a.id, issue("secours"))
            .await
    ));
    let s = ent
        .sante_issue_for_actor(
            etab,
            inf,
            INF,
            a.id,
            Issue {
                secours_numero: Some("15".into()),
                ..issue("secours")
            },
        )
        .await
        .unwrap();
    assert_eq!(s.secours_numero.as_deref(), Some("15"));
    let s = ent
        .sante_secours_arrives_for_actor(etab, inf, INF, a.id, None)
        .await
        .unwrap();
    assert!(s.secours_arrivee_le.is_some());
    assert!(refus(
        ent.sante_secours_arrives_for_actor(etab, inf, INF, a.id, None)
            .await
    ));

    // Corrections (R-S9) : motif d'une ligne ; heure cohérente ; le fait d'origine reste ; annulation tracée.
    let corr = |champ: &str, valeur, motif: &str| Correction {
        champ: champ.into(),
        valeur,
        motif: motif.into(),
    };
    let h = a.arrivee_le.unwrap() + Duration::minutes(10);
    assert!(refus(
        ent.sante_corriger_mouvement_for_actor(
            etab,
            inf,
            INF,
            a.id,
            corr("arrivee_le", Some(h), "court")
        )
        .await
    ));
    assert!(refus(
        ent.sante_corriger_mouvement_for_actor(
            etab,
            inf,
            INF,
            a.id,
            corr(
                "arrivee_le",
                Some(Utc::now() + Duration::hours(1)),
                "heure saisie trop tard"
            )
        )
        .await
    ));
    assert!(interdit(
        ent.sante_corriger_mouvement_for_actor(
            etab,
            cpe.0,
            cpe.1,
            a.id,
            corr("arrivee_le", Some(h), "heure saisie trop tôt")
        )
        .await
    ));
    let v = ent
        .sante_corriger_mouvement_for_actor(
            etab,
            inf,
            INF,
            a.id,
            corr("arrivee_le", Some(h), "arrivée notée dix minutes trop tôt"),
        )
        .await
        .unwrap();
    assert_eq!((v.arrivee_le, v.corrections), (Some(h), 1));
    let origine: chrono::DateTime<Utc> =
        sqlx::query_scalar("SELECT arrivee_le FROM ent_san_mouvement WHERE id = $1")
            .bind(a.id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_ne!(
        Some(origine),
        v.arrivee_le,
        "le fait d'origine n'est pas réécrit"
    );
    let v = ent
        .sante_corriger_mouvement_for_actor(
            etab,
            inf,
            INF,
            a.id,
            corr("annulation", None, "saisi sur le mauvais élève"),
        )
        .await
        .unwrap();
    assert!(v.annule);
    assert!(refus(
        ent.sante_corriger_mouvement_for_actor(
            etab,
            inf,
            INF,
            a.id,
            corr("annulation", None, "saisi sur le mauvais élève")
        )
        .await
    ));
    assert_eq!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_san_mouvement_correction WHERE etablissement_id = $1
                               AND mouvement_id = $2",
            etab,
            a.id
        )
        .await,
        2
    );

    // Défense en base : correction en ajout seul ; annulation sans correction refusée.
    let pv = ent.pool_verif();
    assert!(sqlx::query("UPDATE ent_san_mouvement_correction SET motif = 'autre motif tout neuf' WHERE mouvement_id = $1")
        .bind(a.id).execute(pv).await.is_err());
    let e = ent
        .sante_envoyer_for_actor(
            etab,
            prof.0,
            prof.1,
            Envoyer {
                eleve_id: lea,
                urgent: false,
            },
        )
        .await
        .unwrap();
    assert!(sqlx::query(
        "UPDATE ent_san_mouvement SET annule_le = now(), annule_par = $2 WHERE id = $1"
    )
    .bind(e.mouvement_id)
    .bind(inf)
    .execute(pv)
    .await
    .is_err());
}

#[tokio::test]
async fn s2a_registre_export_et_traces() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (cpe, dir) = (
        (cast.cpe.user_id, "cpe"),
        (cast.direction.user_id, "direction"),
    );
    let lea = cast.eleve_lea_id;
    let inf = n1_avec_infirmiere(&ent, &cast).await;
    let m = ent
        .sante_arrivee_for_actor(etab, inf, INF, arrivee(lea))
        .await
        .unwrap();
    ent.sante_issue_for_actor(etab, inf, INF, m.id, issue("retour_classe"))
        .await
        .unwrap();

    // Registre : soignant du cercle seulement (la direction et la vie scolaire n'y ont pas accès, R-S1).
    assert!(interdit(
        ent.sante_registre_for_actor(etab, dir.0, dir.1, FiltreRegistre::default())
            .await
    ));
    assert!(interdit(
        ent.sante_registre_for_actor(etab, cpe.0, cpe.1, FiltreRegistre::default())
            .await
    ));
    if let Some(autre) = cast.infirmieres.get(1) {
        assert!(
            interdit(
                ent.sante_registre_for_actor(etab, autre.user_id, INF, FiltreRegistre::default())
                    .await
            ),
            "hors du cercle"
        );
    }
    let r = ent
        .sante_registre_for_actor(etab, inf, INF, FiltreRegistre::default())
        .await
        .unwrap();
    assert!(r.iter().any(|l| l.id == m.id));
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    assert!(refus(
        ent.sante_registre_for_actor(
            etab,
            inf,
            INF,
            FiltreRegistre {
                du: Some(jour),
                au: Some(jour - Duration::days(1)),
                eleve_id: None
            }
        )
        .await
    ));

    // Export pour l'inspection : CSV, empreinte, tracé.
    let x = ent
        .sante_registre_export_for_actor(
            etab,
            inf,
            INF,
            FiltreRegistre {
                eleve_id: Some(lea),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert!(x.contenu.starts_with("eleve;classe;origine"));
    assert_eq!(x.lignes, 1);
    assert_eq!(x.empreinte_sha256.len(), 64);
    assert!(
        !x.contenu.to_lowercase().contains("motif"),
        "aucun motif dans le registre N-1"
    );

    // Chaque lecture est tracée, sans contenu (R-S8).
    ent.sante_vie_scolaire_for_actor(etab, cpe.0, cpe.1)
        .await
        .unwrap();
    for (cat, lecteur) in [
        ("registre", inf),
        ("registre_export", inf),
        ("mouvements", cpe.0),
    ] {
        let n: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_san_acces WHERE etablissement_id = $1 AND categorie = $2 AND lecteur_id = $3")
            .bind(etab).bind(cat).bind(lecteur).fetch_one(ent.pool_verif()).await.unwrap();
        assert!(n >= 1, "trace {cat} absente");
    }
    assert_eq!(Role::parse(INF), Some(Role::Infirmerie));
}

/// Contre-revue S2a : billet confidentiel, envoi oublié d'un jour passé, correction d'arrivée vers le passé.
#[tokio::test]
async fn s2a_contre_revue_confidentiel_peremption_correction() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (cpe, prof) = ((cast.cpe.user_id, "cpe"), (cast.prof.user_id, "prof"));
    let (lea, tom) = (cast.eleve_lea_id, cast.eleve_tom_id);
    let inf = n1_avec_infirmiere(&ent, &cast).await;

    // Constat 1 : l'envoyeur d'un élève reçu en confidentiel ne lit que « pris en charge », sans heure de retour.
    let env = ent
        .sante_envoyer_for_actor(
            etab,
            prof.0,
            prof.1,
            Envoyer {
                eleve_id: lea,
                urgent: false,
            },
        )
        .await
        .unwrap();
    let c = ent
        .sante_arrivee_for_actor(
            etab,
            inf,
            INF,
            Arrivee {
                confidentiel: true,
                ..arrivee(lea)
            },
        )
        .await
        .unwrap();
    assert_eq!(c.id, env.mouvement_id);
    ent.sante_issue_for_actor(etab, inf, INF, c.id, issue("retour_classe"))
        .await
        .unwrap();
    let s = ent
        .sante_mes_envois_for_actor(etab, prof.0, prof.1)
        .await
        .unwrap();
    let s = s.iter().find(|x| x.mouvement_id == c.id).unwrap();
    assert_eq!((s.statut.as_str(), s.retour_le), ("pris_en_charge", None));

    // Constat 2 : un envoi d'avant-hier jamais arrivé ne bloque plus l'élève ; il est clos « jamais arrivé », sans auteur.
    let vieux = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_san_mouvement (id, etablissement_id, eleve_id, origine, envoye_par, envoye_le)
                 VALUES ($1, $2, $3, 'envoye', $4, now() - interval '2 days')")
        .bind(vieux).bind(etab).bind(tom).bind(cpe.0).execute(ent.pool_verif()).await.unwrap();
    let nouveau = ent
        .sante_envoyer_for_actor(
            etab,
            cpe.0,
            cpe.1,
            Envoyer {
                eleve_id: tom,
                urgent: false,
            },
        )
        .await
        .unwrap();
    assert_ne!(nouveau.mouvement_id, vieux);
    let (iss, par): (Option<String>, Option<Uuid>) =
        sqlx::query_as("SELECT issue, issue_par FROM ent_san_mouvement WHERE id = $1")
            .bind(vieux)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!((iss.as_deref(), par), (Some("non_arrive"), None));

    // Constat 3 : arrivée corrigée vers le passé, puis issue entre l'heure corrigée et l'heure brute : admise.
    let a = ent
        .sante_arrivee_for_actor(
            etab,
            inf,
            INF,
            Arrivee {
                arrivee_le: Some(Utc::now() - Duration::minutes(30)),
                ..arrivee(lea)
            },
        )
        .await
        .unwrap();
    assert!(sqlx::query("UPDATE ent_san_mouvement SET issue = 'retour_classe', issue_le = now(), issue_saisie_le = now()
                         WHERE id = $1")
        .bind(a.id).execute(ent.pool_verif()).await.is_err(), "une issue d'un élève arrivé a toujours un auteur");
    let corrigee = a.arrivee_le.unwrap() - Duration::minutes(20);
    ent.sante_corriger_mouvement_for_actor(
        etab,
        inf,
        INF,
        a.id,
        Correction {
            champ: "arrivee_le".into(),
            valeur: Some(corrigee),
            motif: "arrivée notée vingt minutes trop tard".into(),
        },
    )
    .await
    .unwrap();
    let fin = ent
        .sante_issue_for_actor(
            etab,
            inf,
            INF,
            a.id,
            Issue {
                issue_le: Some(corrigee + Duration::minutes(10)),
                ..issue("retour_classe")
            },
        )
        .await
        .unwrap();
    assert_eq!(fin.issue.as_deref(), Some("retour_classe"));
}

/// « Présents » à l'infirmerie : un protégé disparaît pour la vie scolaire sans santé ni G6.
#[tokio::test]
async fn presents_sans_protege_cache() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (cpe, dir, prof) = (
        (cast.cpe.user_id, "cpe"),
        (cast.direction.user_id, "direction"),
        (cast.prof.user_id, "prof"),
    );
    let lea = cast.eleve_lea_id;
    let inf = n1_avec_infirmiere(&ent, &cast).await;
    ent.sante_envoyer_for_actor(
        etab,
        prof.0,
        prof.1,
        Envoyer {
            eleve_id: lea,
            urgent: false,
        },
    )
    .await
    .unwrap();
    ent.sante_arrivee_for_actor(etab, inf, INF, arrivee(lea))
        .await
        .unwrap();
    let vs = ent
        .sante_vie_scolaire_for_actor(etab, cpe.0, cpe.1)
        .await
        .unwrap();
    assert!(
        vs.presents.iter().any(|x| x.eleve_id == lea),
        "élève ordinaire visible"
    );
    sqlx::query(
        "INSERT INTO ent_eleve_confidentialite (id, etablissement_id, eleve_id, motif_scelle, du)
         VALUES ($1, $2, $3, 'enc:v1:x', '2026-01-01')",
    )
    .bind(uuid::Uuid::new_v4())
    .bind(etab)
    .bind(lea)
    .execute(ent.pool_verif())
    .await
    .unwrap();

    let vs = ent
        .sante_vie_scolaire_for_actor(etab, cpe.0, cpe.1)
        .await
        .unwrap();
    assert!(vs.presents.iter().all(|x| x.eleve_id != lea));
    let vs = ent
        .sante_vie_scolaire_for_actor(etab, dir.0, dir.1)
        .await
        .unwrap();
    assert!(vs.presents.iter().any(|x| x.eleve_id == lea));
}

#[tokio::test]
async fn s2_declaration_de_l_infirmerie() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (cpe, dir, parent) = (
        (cast.cpe.user_id, "cpe"),
        (cast.direction.user_id, "direction"),
        (cast.parent_lea.user_id, "parent"),
    );
    let saisie = DeclarationInfirmerie {
        lieu: Some("  Bâtiment A, rez-de-chaussée ".into()),
        horaires: Some("8 h - 17 h".into()),
        telephone: Some("01 02 03 04 05".into()),
        astreinte: Some("Proviseur d'astreinte".into()),
    };
    assert!(interdit(
        ent.sante_infirmerie_declarer_for_actor(etab, cpe.0, cpe.1, saisie.clone())
            .await
    ));
    assert!(interdit(
        ent.sante_infirmerie_declarer_for_actor(etab, parent.0, parent.1, saisie.clone())
            .await
    ));
    let d = ent
        .sante_infirmerie_declarer_for_actor(etab, dir.0, dir.1, saisie)
        .await
        .unwrap();
    assert_eq!(d.lieu.as_deref(), Some("Bâtiment A, rez-de-chaussée"));
    // La famille lit le lieu et le téléphone, jamais l'astreinte.
    let f = ent
        .sante_infirmerie_declaration_for_actor(etab, parent.1)
        .await
        .unwrap();
    assert_eq!(
        (f.telephone.as_deref(), f.astreinte),
        (Some("01 02 03 04 05"), None)
    );
    let p = ent
        .sante_infirmerie_declaration_for_actor(etab, cpe.1)
        .await
        .unwrap();
    assert_eq!(p.astreinte.as_deref(), Some("Proviseur d'astreinte"));
    // Trop long : refus ; vide : efface.
    let long = DeclarationInfirmerie {
        telephone: Some("1".repeat(41)),
        ..Default::default()
    };
    assert!(refus(
        ent.sante_infirmerie_declarer_for_actor(etab, dir.0, dir.1, long)
            .await
    ));
    let vide = ent
        .sante_infirmerie_declarer_for_actor(etab, dir.0, dir.1, DeclarationInfirmerie::default())
        .await
        .unwrap();
    assert!(vide.lieu.is_none() && vide.telephone.is_none());
}
