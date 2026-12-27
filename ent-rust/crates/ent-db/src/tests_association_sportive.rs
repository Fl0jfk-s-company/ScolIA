//! Socle 43, lot PS4 : association sportive. Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use super::*;
use crate::association_sportive::saison_de;
use chrono::{Duration, NaiveDate, NaiveTime};
use ent_types::association_sportive::*;
use uuid::Uuid;

const MDP: &str = "MotDePasse-As43-Aa9!";

async fn connecter() -> Option<PgEnt> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    assert_local_postgres_url(&url).expect("ENT_DATABASE_URL doit être locale");
    let ent = PgEnt::connect(&url).await.expect("connect");
    ent.migrate().await.expect("migrate");
    Some(ent)
}

async fn compte(ent: &PgEnt, etab: Uuid, role: &str) -> Uuid {
    let email = format!("as43-{role}-{}@ent.local", Uuid::new_v4().simple());
    ent.register_user(&email, MDP, Some(&format!("Nom {role}")), etab, role)
        .await
        .expect("compte")
        .id
}

async fn eleve(ent: &PgEnt, etab: Uuid) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, created_at, updated_at) VALUES ($1,$2,'Nom','Prenom','actif', now(), now())")
        .bind(id).bind(etab).execute(ent.pool_verif()).await.unwrap();
    id
}

async fn notifs(ent: &PgEnt, etab: Uuid, user: Uuid, kind: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND destinataire_user_id = $2 AND kind = $3")
        .bind(etab).bind(user).bind(kind).fetch_one(ent.pool_verif()).await.unwrap()
}

#[tokio::test]
async fn adhesion_autorisation_convocation_et_presence() {
    let Some(ent) = connecter().await else { return };
    let etab = Uuid::new_v4();
    let jour: NaiveDate = ent.aujourdhui_etablissement(etab).await.unwrap();
    let direction = compte(&ent, etab, "direction").await;
    let e1 = eleve(&ent, etab).await;
    let e2 = eleve(&ent, etab).await;
    let parent = crate::tests_periscolaire_suites::parent_de(&ent, etab, e1).await;
    let inconnu = compte(&ent, etab, "parent").await;

    ent.as_fixer_cotisation_for_actor(
        etab,
        direction,
        "direction",
        &CotisationAsBody {
            cotisation_centimes: Some(2500),
        },
    )
    .await
    .unwrap();
    // La famille ne voit et n'autorise que son enfant.
    let mes = ent.as_mes_for_actor(etab, parent).await.unwrap();
    assert_eq!(mes.eleves.len(), 1);
    assert!(mes.eleves[0].peut_autoriser);
    assert!(ent
        .as_mon_adhesion_for_actor(etab, inconnu, &MonAdhesionAsBody { eleve_id: e1 })
        .await
        .is_err());
    let a = ent
        .as_mon_adhesion_for_actor(etab, parent, &MonAdhesionAsBody { eleve_id: e1 })
        .await
        .unwrap();
    assert_eq!(
        (a.etat.as_str(), a.cotisation_centimes),
        ("valide", Some(2500))
    );
    // Sans autorisation : en attente.
    let b = ent
        .as_adherer_for_actor(
            etab,
            direction,
            "direction",
            &AdhererAsBody {
                eleve_id: e2,
                autorisee_le: None,
                autorisation_source: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(b.etat, "attente_autorisation");

    let equipe = ent
        .as_creer_equipe_for_actor(
            etab,
            direction,
            "direction",
            &CreerEquipeAsBody {
                code: "hand_min".into(),
                libelle: "Handball minimes".into(),
                sport: "Handball".into(),
                categorie: "minimes".into(),
                encadrant_agent_id: None,
            },
        )
        .await
        .unwrap();
    for e in [e1, e2] {
        ent.as_ajouter_membre_for_actor(
            etab,
            direction,
            "direction",
            equipe.id,
            &AjouterMembreAsBody { eleve_id: e },
        )
        .await
        .unwrap();
    }
    // La famille ne gère rien.
    assert!(ent
        .as_equipes_for_actor(etab, parent, "parent")
        .await
        .is_err());
    assert!(ent
        .as_ajouter_membre_for_actor(
            etab,
            parent,
            "parent",
            equipe.id,
            &AjouterMembreAsBody { eleve_id: e1 }
        )
        .await
        .is_err());

    // Le jour même, pour rester dans la saison et pouvoir saisir la présence.
    let r = ent
        .as_creer_rencontre_for_actor(
            etab,
            direction,
            "direction",
            equipe.id,
            &CreerRencontreAsBody {
                genre: "competition".into(),
                cadre: "unss".into(),
                niveau: Some("district".into()),
                libelle: "District hand".into(),
                lieu: "Gymnase".into(),
                jour,
                heure_rdv: NaiveTime::from_hms_opt(13, 0, 0).unwrap(),
                heure_retour: None,
            },
        )
        .await
        .unwrap();
    let conv = ConvoquerAsBody {
        eleves: vec![
            LigneConvocationAsBody {
                eleve_id: e1,
                role: None,
            },
            LigneConvocationAsBody {
                eleve_id: e2,
                role: None,
            },
        ],
    };
    let res = ent
        .as_convoquer_for_actor(etab, direction, "direction", r.id, &conv)
        .await
        .unwrap();
    assert_eq!(res.convoques, 1);
    assert_eq!(res.refus.len(), 1);
    assert_eq!(
        (res.refus[0].eleve_id, res.refus[0].code.as_str()),
        (e2, "adhesion_non_valide")
    );
    assert_eq!(
        notifs(&ent, etab, parent, "association_sportive.convocation").await,
        1
    );
    let mes = ent.as_mes_for_actor(etab, parent).await.unwrap();
    let c = mes.eleves[0].convocations[0].clone();
    assert!(c.repondable);
    ent.as_repondre_for_actor(
        etab,
        parent,
        c.id,
        &ReponseConvocationAsBody {
            reponse: "confirme".into(),
        },
    )
    .await
    .unwrap();
    assert!(ent
        .as_repondre_for_actor(
            etab,
            inconnu,
            c.id,
            &ReponseConvocationAsBody {
                reponse: "confirme".into()
            }
        )
        .await
        .is_err());
    let liste = ent
        .as_presences_for_actor(
            etab,
            direction,
            "direction",
            r.id,
            &PresencesAsBody {
                presences: vec![LignePresenceAsBody {
                    eleve_id: e1,
                    presence: "present".into(),
                    performance: Some("3e".into()),
                    rang: Some(3),
                }],
            },
        )
        .await
        .unwrap();
    assert_eq!(
        (
            liste[0].presence.as_deref(),
            liste[0].reponse.as_deref(),
            liste[0].aptitude.as_deref()
        ),
        (Some("present"), Some("confirme"), Some("apte"))
    );
    let r = ent
        .as_resultat_for_actor(
            etab,
            direction,
            "direction",
            r.id,
            &ResultatRencontreAsBody {
                resultat: Some("2e sur 8".into()),
                classement: Some(2),
            },
        )
        .await
        .unwrap();
    assert_eq!((r.etat.as_str(), r.classement), ("terminee", Some(2)));

    // Retrait de l'adhésion : l'élève quitte l'équipe.
    ent.as_mon_retrait_for_actor(etab, parent, &MonAdhesionAsBody { eleve_id: e1 })
        .await
        .unwrap();
    let membres = ent
        .as_membres_for_actor(etab, direction, "direction", equipe.id)
        .await
        .unwrap();
    assert_eq!(membres.len(), 1);
    assert_eq!(saison_de(jour), equipe.saison);
}

#[tokio::test]
async fn inaptitude_totale_ecarte_le_participant_pas_l_officiel() {
    let Some(ent) = connecter().await else { return };
    let etab = Uuid::new_v4();
    let jour: NaiveDate = ent.aujourdhui_etablissement(etab).await.unwrap();
    let direction = compte(&ent, etab, "direction").await;
    let e = eleve(&ent, etab).await;
    sqlx::query(
        "INSERT INTO ent_san_inaptitude (id, etablissement_id, eleve_id, matiere, nature, du, au, remise_le, origine, saisie_par)
         VALUES ($1, $2, $3, 'eps', 'totale', $4, $5, $4, 'certificat', $6)",
    )
    .bind(Uuid::new_v4()).bind(etab).bind(e).bind(jour - Duration::days(1)).bind(jour + Duration::days(20)).bind(direction)
    .execute(ent.pool_verif()).await.unwrap();
    ent.as_adherer_for_actor(
        etab,
        direction,
        "direction",
        &AdhererAsBody {
            eleve_id: e,
            autorisee_le: Some(jour),
            autorisation_source: Some("secretariat".into()),
        },
    )
    .await
    .unwrap();
    let equipe = ent
        .as_creer_equipe_for_actor(
            etab,
            direction,
            "direction",
            &CreerEquipeAsBody {
                code: "cross".into(),
                libelle: "Cross".into(),
                sport: "Athlétisme".into(),
                categorie: "mixte".into(),
                encadrant_agent_id: None,
            },
        )
        .await
        .unwrap();
    ent.as_ajouter_membre_for_actor(
        etab,
        direction,
        "direction",
        equipe.id,
        &AjouterMembreAsBody { eleve_id: e },
    )
    .await
    .unwrap();
    let r = ent
        .as_creer_rencontre_for_actor(
            etab,
            direction,
            "direction",
            equipe.id,
            &CreerRencontreAsBody {
                genre: "competition".into(),
                cadre: "unss".into(),
                niveau: None,
                libelle: "Cross".into(),
                lieu: "Parc".into(),
                jour,
                heure_rdv: NaiveTime::from_hms_opt(13, 0, 0).unwrap(),
                heure_retour: None,
            },
        )
        .await
        .unwrap();
    let un = |role: Option<&str>| ConvoquerAsBody {
        eleves: vec![LigneConvocationAsBody {
            eleve_id: e,
            role: role.map(String::from),
        }],
    };
    let res = ent
        .as_convoquer_for_actor(etab, direction, "direction", r.id, &un(None))
        .await
        .unwrap();
    assert_eq!((res.convoques, res.refus[0].code.as_str()), (0, "non_apte"));
    let res = ent
        .as_convoquer_for_actor(etab, direction, "direction", r.id, &un(Some("officiel")))
        .await
        .unwrap();
    assert_eq!(res.convoques, 1);
}

#[tokio::test]
async fn deux_titulaires_exiges_puis_regle_assouplie() {
    let Some(ent) = connecter().await else { return };
    let etab = Uuid::new_v4();
    let direction = compte(&ent, etab, "direction").await;
    let regler = |deux: bool| {
        let ent = &ent;
        async move {
            ent.as_fixer_reglage_for_actor(
                etab,
                direction,
                "direction",
                &ReglageAsBody {
                    deux_titulaires: deux,
                },
            )
            .await
            .unwrap();
        }
    };
    let adherer = |qui: Uuid, eleve_id: Uuid| {
        let ent = &ent;
        async move {
            ent.as_mon_adhesion_for_actor(etab, qui, &MonAdhesionAsBody { eleve_id })
                .await
        }
    };
    let (e1, e2) = (eleve(&ent, etab).await, eleve(&ent, etab).await);
    let p1 = crate::tests_periscolaire_suites::parent_de(&ent, etab, e1).await;
    let p2 = crate::tests_periscolaire_suites::parent_de(&ent, etab, e1).await;
    let p3 = crate::tests_periscolaire_suites::parent_de(&ent, etab, e2).await;
    let _p4 = crate::tests_periscolaire_suites::parent_de(&ent, etab, e2).await;
    // La famille ne change pas la règle.
    assert!(ent
        .as_fixer_reglage_for_actor(
            etab,
            p1,
            "parent",
            &ReglageAsBody {
                deux_titulaires: true
            }
        )
        .await
        .is_err());
    regler(true).await;

    // Le premier accord attend le second ; le redonner ne vaut pas deux accords.
    assert_eq!(adherer(p1, e1).await.unwrap().etat, "attente_autorisation");
    assert!(adherer(p1, e1).await.is_err());
    let mes = ent.as_mes_for_actor(etab, p1).await.unwrap();
    assert!(mes.eleves[0].deja_autorise);
    let mes = ent.as_mes_for_actor(etab, p2).await.unwrap();
    assert!(!mes.eleves[0].deja_autorise);
    assert_eq!(adherer(p2, e1).await.unwrap().etat, "valide");

    // Règle assouplie pendant l'attente : le titulaire peut confirmer son accord, il n'est pas bloqué.
    assert_eq!(adherer(p3, e2).await.unwrap().etat, "attente_autorisation");
    regler(false).await;
    let mes = ent.as_mes_for_actor(etab, p3).await.unwrap();
    assert!(!mes.eleves[0].deja_autorise);
    assert_eq!(adherer(p3, e2).await.unwrap().etat, "valide");
}
