//! Socle 34 santé, lot S2b : famille appelée, rappel, information neutre, remise contrôlée, éprouvés contre
//! PostgreSQL (feature `labo`). Sans `ENT_DATABASE_URL`, les scénarios sont ignorés.

use super::*;
use crate::dossier_personnes::InterdictionSaisie;
use crate::sante_s1::AjoutMembre;
use crate::sante_s2::{Arrivee, Issue};
use crate::sante_s2b::{AccordMajeur, AppelFamille, Presentation, Remise, CONSIGNE_DIRECTION};
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |e| {
        e.install_brain_p0();
    })
    .await;
    Some((ent, cast))
}

fn refus<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Refus(..)))
}

fn interdit<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Forbidden))
}

const INF: &str = "infirmerie";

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

fn arrivee(eleve_id: Uuid, confidentiel: bool) -> Arrivee {
    Arrivee {
        eleve_id,
        arrivee_le: None,
        contexte: None,
        confidentiel,
    }
}

fn appel(personne_id: Uuid) -> AppelFamille {
    AppelFamille {
        personne_id,
        resultat: "joint".into(),
        appele_le: None,
        accord_majeur: false,
    }
}

fn remise_famille(personne_id: Uuid) -> Remise {
    Remise {
        mode: "famille".into(),
        personne_id: Some(personne_id),
        piece_controlee: true,
        preuve: Some("signature_tablette".into()),
        remis_le: None,
        accord_majeur: false,
    }
}

/// Premier titulaire de l'autorité parentale au lien actif.
async fn titulaire(ent: &PgEnt, etab: Uuid, eleve: Uuid) -> Uuid {
    ent.responsables_bruts(etab, eleve)
        .await
        .unwrap()
        .into_iter()
        .find(|r| r.actif && r.autorite_parentale)
        .expect("titulaire")
        .personne
        .id
}

#[tokio::test]
async fn s2b_famille_appel_rappel_information_et_confidentiel() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (lea, tom) = (cast.eleve_lea_id, cast.eleve_tom_id);
    let inf = n1_avec_infirmiere(&ent, &cast).await;
    let p_lea = titulaire(&ent, etab, lea).await;
    let m = ent
        .sante_arrivee_for_actor(etab, inf, INF, arrivee(lea, false))
        .await
        .unwrap();

    // Écran « famille et remise » : l'infirmière du cercle seulement ; le titulaire est joignable et peut récupérer.
    assert!(interdit(
        ent.sante_famille_for_actor(etab, cast.cpe.user_id, "cpe", m.id)
            .await
    ));
    assert!(interdit(
        ent.sante_famille_for_actor(etab, cast.direction.user_id, "direction", m.id)
            .await
    ));
    let f = ent
        .sante_famille_for_actor(etab, inf, INF, m.id)
        .await
        .unwrap();
    let j = f
        .joignables
        .iter()
        .find(|j| j.personne_id == p_lea)
        .expect("titulaire joignable");
    assert!(j.titulaire && j.peut_recuperer);
    assert!(f.interdites.is_empty() && !f.confidentiel && f.consigne.is_none());

    // Appel journalisé ; une personne inconnue de l'élève n'est pas joignable ; résultat hors liste refusé.
    let f = ent
        .sante_appeler_famille_for_actor(etab, inf, INF, m.id, appel(p_lea))
        .await
        .unwrap();
    assert_eq!(f.appels.len(), 1);
    assert!(refus(
        ent.sante_appeler_famille_for_actor(etab, inf, INF, m.id, appel(Uuid::new_v4()))
            .await
    ));
    assert!(refus(
        ent.sante_appeler_famille_for_actor(
            etab,
            inf,
            INF,
            m.id,
            AppelFamille {
                resultat: "dispute".into(),
                ..appel(p_lea)
            }
        )
        .await
    ));

    // « Merci de rappeler » : une fois par passage ; information neutre de la famille : idempotente.
    let f = ent
        .sante_rappel_famille_for_actor(etab, inf, INF, m.id, AccordMajeur::default())
        .await
        .unwrap();
    assert!(f.rappel_demande);
    assert!(refus(
        ent.sante_rappel_famille_for_actor(etab, inf, INF, m.id, AccordMajeur::default())
            .await
    ));
    assert!(ent
        .sante_informer_famille_for_actor(etab, inf, INF, m.id, AccordMajeur::default())
        .await
        .unwrap());
    assert!(!ent
        .sante_informer_famille_for_actor(etab, inf, INF, m.id, AccordMajeur::default())
        .await
        .unwrap());
    let avis: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_ntf_avis WHERE etablissement_id = $1
                                          AND nature = 'sante.rappeler_infirmerie'",
    )
    .bind(etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(avis, 1, "un seul avis U3");

    // Passage confidentiel (R-S12) : ni appel, ni rappel, ni information ; l'écran le dit.
    let c = ent
        .sante_arrivee_for_actor(etab, inf, INF, arrivee(tom, true))
        .await
        .unwrap();
    let p_tom = titulaire(&ent, etab, tom).await;
    assert!(refus(
        ent.sante_appeler_famille_for_actor(etab, inf, INF, c.id, appel(p_tom))
            .await
    ));
    assert!(refus(
        ent.sante_rappel_famille_for_actor(etab, inf, INF, c.id, AccordMajeur::default())
            .await
    ));
    assert!(refus(
        ent.sante_informer_famille_for_actor(etab, inf, INF, c.id, AccordMajeur::default())
            .await
    ));
    assert!(
        ent.sante_famille_for_actor(etab, inf, INF, c.id)
            .await
            .unwrap()
            .confidentiel
    );

    // Journal en ajout seul.
    assert!(
        sqlx::query("DELETE FROM ent_san_appel_famille WHERE mouvement_id = $1")
            .bind(m.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn s2b_remise_interdiction_absence_et_garde() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (lea, tom) = (cast.eleve_lea_id, cast.eleve_tom_id);
    let inf = n1_avec_infirmiere(&ent, &cast).await;
    let p_lea = titulaire(&ent, etab, lea).await;
    let m = ent
        .sante_arrivee_for_actor(etab, inf, INF, arrivee(lea, false))
        .await
        .unwrap();

    // Contrôles de saisie : pièce, preuve ; un mineur ne part jamais seul.
    assert!(refus(
        ent.sante_remettre_for_actor(
            etab,
            inf,
            INF,
            m.id,
            Remise {
                piece_controlee: false,
                ..remise_famille(p_lea)
            }
        )
        .await
    ));
    assert!(refus(
        ent.sante_remettre_for_actor(
            etab,
            inf,
            INF,
            m.id,
            Remise {
                preuve: None,
                ..remise_famille(p_lea)
            }
        )
        .await
    ));
    assert!(refus(
        ent.sante_remettre_for_actor(
            etab,
            inf,
            INF,
            m.id,
            Remise {
                mode: "majeur_seul".into(),
                personne_id: None,
                piece_controlee: false,
                preuve: None,
                remis_le: None,
                accord_majeur: true
            }
        )
        .await
    ));

    // Une interdiction de remise visant le titulaire (CS-01) : il n'est plus proposé, il figure en rouge (nom seul),
    // et s'il se présente la remise est refusée, tracée, avec la consigne « appeler la direction ».
    ent.poser_interdiction_for_actor(
        etab,
        cast.direction.user_id,
        "direction",
        lea,
        &InterdictionSaisie {
            personne_id: Some(p_lea),
            objet: vec!["remise".into()],
            fondement: "decision_justice".into(),
            motif: Some("motif sensible".into()),
            consigne: "Ne pas remettre ; prévenir la direction".into(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let f = ent
        .sante_famille_for_actor(etab, inf, INF, m.id)
        .await
        .unwrap();
    assert!(
        !f.joignables.iter().any(|j| j.personne_id == p_lea),
        "jamais proposé"
    );
    assert!(f.interdites.iter().any(|i| i.personne_id == p_lea));
    assert!(refus(
        ent.sante_appeler_famille_for_actor(etab, inf, INF, m.id, appel(p_lea))
            .await
    ));
    match ent
        .sante_remettre_for_actor(etab, inf, INF, m.id, remise_famille(p_lea))
        .await
    {
        Err(EntDbError::Refus(_, msg)) => assert_eq!(msg, CONSIGNE_DIRECTION),
        r => panic!("remise refusée attendue : {r:?}"),
    }
    let f = ent
        .sante_famille_for_actor(etab, inf, INF, m.id)
        .await
        .unwrap();
    assert_eq!(
        f.presentations_refusees, 1,
        "la présentation refusée reste tracée"
    );
    assert_eq!(f.consigne, Some(CONSIGNE_DIRECTION));
    assert!(f.remise.is_none());
    let r = ent
        .sante_presentation_refusee_for_actor(
            etab,
            inf,
            INF,
            m.id,
            Presentation {
                personne_id: None,
                cause: "inconnue".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(r.consigne, CONSIGNE_DIRECTION);
    assert!(
        refus(
            ent.sante_presentation_refusee_for_actor(
                etab,
                inf,
                INF,
                m.id,
                Presentation {
                    personne_id: None,
                    cause: "interdite".into()
                }
            )
            .await
        ),
        "sans personne : cause « inconnue »"
    );

    // Défense en base : une issue de remise sans remise écrite est refusée.
    assert!(sqlx::query("UPDATE ent_san_mouvement SET issue = 'domicile', issue_le = now(), issue_saisie_le = now(),
                         issue_par = $2 WHERE id = $1")
        .bind(m.id).bind(inf).execute(ent.pool_verif()).await.is_err());

    // Remise de Tom à son titulaire : issue « domicile », absence des séances restantes publiée à l'appel,
    // situation « à l'infirmerie » terminée ; la remise ne se réécrit pas.
    let p_tom = titulaire(&ent, etab, tom).await;
    let t = ent
        .sante_arrivee_for_actor(etab, inf, INF, arrivee(tom, false))
        .await
        .unwrap();
    // Contre-revue S2b : une interdiction de communication retire la personne des appels, pas de la remise.
    ent.poser_interdiction_for_actor(
        etab,
        cast.direction.user_id,
        "direction",
        tom,
        &InterdictionSaisie {
            personne_id: Some(p_tom),
            objet: vec!["communication".into()],
            fondement: "decision_justice".into(),
            motif: Some("motif sensible".into()),
            consigne: "Ne pas contacter".into(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let f = ent
        .sante_famille_for_actor(etab, inf, INF, t.id)
        .await
        .unwrap();
    assert!(
        !f.joignables.iter().any(|j| j.personne_id == p_tom),
        "pas d'appel"
    );
    assert!(refus(
        ent.sante_appeler_famille_for_actor(etab, inf, INF, t.id, appel(p_tom))
            .await
    ));
    // Personne inconnue de l'établissement : introuvable, rien n'est tracé ; une personne autorisée ne se « refuse »
    // pas, sauf pièce absente ; la cause d'une personne nommée est calculée, pas déclarée.
    assert!(ent
        .sante_remettre_for_actor(etab, inf, INF, t.id, remise_famille(Uuid::new_v4()))
        .await
        .is_err());
    assert!(refus(
        ent.sante_presentation_refusee_for_actor(
            etab,
            inf,
            INF,
            t.id,
            Presentation {
                personne_id: Some(p_tom),
                cause: "interdite".into()
            }
        )
        .await
    ));
    ent.sante_presentation_refusee_for_actor(
        etab,
        inf,
        INF,
        t.id,
        Presentation {
            personne_id: Some(p_tom),
            cause: "piece_absente".into(),
        },
    )
    .await
    .unwrap();
    let causes: Vec<String> = sqlx::query_scalar(
        "SELECT cause FROM ent_san_presentation_refusee WHERE mouvement_id = $1 ORDER BY le",
    )
    .bind(t.id)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(causes, vec!["piece_absente"]);
    // Une remise d'un autre jour ne se saisit pas ici.
    assert!(refus(
        ent.sante_remettre_for_actor(
            etab,
            inf,
            INF,
            t.id,
            Remise {
                remis_le: Some(chrono::Utc::now() - chrono::Duration::hours(30)),
                ..remise_famille(p_tom)
            }
        )
        .await
    ));
    let v = ent
        .sante_remettre_for_actor(etab, inf, INF, t.id, remise_famille(p_tom))
        .await
        .unwrap();
    assert_eq!(v.issue.as_deref(), Some("domicile"));
    let nature: Option<String> = sqlx::query_scalar(
        "SELECT s.nature FROM ent_asd_situation s JOIN ent_san_remise r
             ON r.etablissement_id = s.etablissement_id AND r.situation_id = s.id
          WHERE r.etablissement_id = $1 AND r.mouvement_id = $2",
    )
    .bind(etab)
    .bind(t.id)
    .fetch_optional(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(
        nature.as_deref(),
        Some("sortie_anticipee"),
        "absent prévenu pour les séances restantes"
    );
    let fin: Option<chrono::NaiveTime> = sqlx::query_scalar(
        "SELECT s.fin_heure FROM ent_asd_situation s JOIN ent_san_mouvement m
             ON m.etablissement_id = s.etablissement_id AND m.situation_id = s.id WHERE m.id = $1",
    )
    .bind(t.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!(
        fin.is_some(),
        "la situation « à l'infirmerie » se termine à la remise"
    );
    assert!(
        refus(
            ent.sante_remettre_for_actor(etab, inf, INF, t.id, remise_famille(p_tom))
                .await
        ),
        "une fois"
    );
    assert!(sqlx::query(
        "UPDATE ent_san_remise SET piece_controlee = false WHERE mouvement_id = $1"
    )
    .bind(t.id)
    .execute(ent.pool_verif())
    .await
    .is_err());
    // L'issue de remise ne passe pas par la route d'issue de S2a.
    let u = ent
        .sante_arrivee_for_actor(etab, inf, INF, arrivee(tom, false))
        .await
        .unwrap();
    assert!(refus(
        ent.sante_issue_for_actor(
            etab,
            inf,
            INF,
            u.id,
            Issue {
                issue: "domicile".into(),
                issue_le: None,
                secours_numero: None,
                secours_appel_le: None
            }
        )
        .await
    ));
}
