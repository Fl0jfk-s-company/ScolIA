//! Socle 42, lot V8-b (migration 7413) : honorabilité des accompagnateurs non EN (FIJAIS).
//! Contre la base locale de test. Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use crate::tests_voyages_v0a::{actions_journal, agent_de, personne_de, Cadre};
use crate::voyages_fijais::{
    AccordSaisie, DerogationSaisie, EtatCivilSaisie, ExemptionSaisie, GesteSaisie, ReglageSaisie,
};
use crate::voyages_repo::SortieLigne;
use chrono::{Duration, NaiveDate, Utc};
use ent_auth::Role;
use uuid::Uuid;

/// Un voyage dont prof2 (encadrant extérieur : employeur « association ») est accompagnateur ; renvoie la sortie et sa personne.
async fn voyage_avec_benevole(c: &Cadre) -> (SortieLigne, Uuid) {
    let s = c.creer("Voyage FIJAIS", "voyage").await;
    let agent = agent_de(&c.ent, c.etab, c.prof2).await;
    c.ent
        .voyage_encadrant_ajouter(&c.a(c.prof, Role::Prof), s.id, agent, "encadrant")
        .await
        .unwrap();
    sqlx::query("UPDATE ent_agent_engagement SET employeur_type = 'association' WHERE etablissement_id = $1 AND agent_id = $2")
        .bind(c.etab)
        .bind(agent)
        .execute(c.ent.pool_verif())
        .await
        .unwrap();
    let p = personne_de(&c.ent, c.etab, c.prof2).await;
    (s, p)
}

fn etat_civil() -> EtatCivilSaisie {
    EtatCivilSaisie {
        sexe: "F".into(),
        nom_naissance: "Durand".into(),
        premier_prenom: Some("Claire".into()),
        date_naissance: NaiveDate::from_ymd_opt(1985, 3, 14).unwrap(),
        lieu_naissance: "Lyon".into(),
    }
}

async fn nb_etat_civil(c: &Cadre) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM ent_sortie_fijais_etat_civil WHERE etablissement_id = $1",
    )
    .bind(c.etab)
    .fetch_one(c.ent.pool_verif())
    .await
    .unwrap()
}

async fn jour(c: &Cadre) -> NaiveDate {
    sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(c.etab)
        .fetch_one(c.ent.pool_verif())
        .await
        .unwrap()
}

/// Parcours complet : accord, liste DSDEN, transmise, avis reçu ; l'état civil disparaît à l'avis et rien n'est conservé du résultat.
#[tokio::test]
async fn parcours_accord_transmission_avis_et_effacement() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let (s, p) = voyage_avec_benevole(&c).await;
    let dir = c.a(c.dir, Role::Direction);
    let prof = c.a(c.prof, Role::Prof);
    let j = jour(&c).await;

    // Présumé extérieur : à contrôler, à demander.
    let e = c.ent.voyage_fijais(&dir, s.id).await.unwrap();
    assert!(e.exige && e.applicable);
    assert_eq!(e.nb_a_controler, 1);
    assert_eq!(e.accompagnateurs[0].etat, "a_demander");

    // Droits : l'encadrant simple et l'accueil n'ont rien ; le porteur saisit l'accord mais ne transmet pas.
    let enc = c.a(c.prof2, Role::Prof);
    assert!(c.ent.voyage_fijais(&enc, s.id).await.is_err());
    assert!(c
        .ent
        .voyage_fijais(&c.a(c.accueil, Role::Accueil), s.id)
        .await
        .is_err());
    assert!(c
        .ent
        .voyage_fijais_accord(
            &enc,
            s.id,
            p,
            AccordSaisie {
                accord_le: j,
                etat_civil: etat_civil()
            }
        )
        .await
        .is_err());
    let mauvais = EtatCivilSaisie {
        sexe: "X".into(),
        ..etat_civil()
    };
    assert!(c
        .ent
        .voyage_fijais_accord(
            &prof,
            s.id,
            p,
            AccordSaisie {
                accord_le: j,
                etat_civil: mauvais
            }
        )
        .await
        .is_err());
    assert!(c
        .ent
        .voyage_fijais_accord(
            &prof,
            s.id,
            p,
            AccordSaisie {
                accord_le: j + Duration::days(1),
                etat_civil: etat_civil()
            }
        )
        .await
        .is_err());
    let e = c
        .ent
        .voyage_fijais_accord(
            &prof,
            s.id,
            p,
            AccordSaisie {
                accord_le: j,
                etat_civil: etat_civil(),
            },
        )
        .await
        .unwrap();
    assert_eq!(e.accompagnateurs[0].etat, "accord_recueilli");
    assert!(e.accompagnateurs[0].etat_civil_saisi);
    assert_eq!(nb_etat_civil(&c).await, 1);
    let geste = || GesteSaisie {
        date: j,
        personnes: None,
    };
    assert!(c
        .ent
        .voyage_fijais_transmise(&prof, s.id, geste())
        .await
        .is_err());
    assert!(c.ent.voyage_fijais_liste_dsden(&prof, s.id).await.is_err());

    // Liste DSDEN : champs exigés seulement, réservée à la direction, journalisée sans nom.
    let l = c.ent.voyage_fijais_liste_dsden(&dir, s.id).await.unwrap();
    assert_eq!(l.personnes.len(), 1);
    assert_eq!(l.personnes[0].nom_naissance, "Durand");
    assert_eq!(l.personnes[0].premier_prenom.as_deref(), Some("Claire"));
    assert!(actions_journal(&c, s.id)
        .await
        .iter()
        .any(|a| a == "fijais_liste_exportee"));

    // « Avis reçu » avant « contrôle demandé » : refusé.
    assert!(c
        .ent
        .voyage_fijais_avis_recu(&dir, s.id, geste())
        .await
        .is_err());
    let e = c
        .ent
        .voyage_fijais_transmise(&dir, s.id, geste())
        .await
        .unwrap();
    assert_eq!(e.accompagnateurs[0].etat, "liste_transmise");
    assert_eq!(nb_etat_civil(&c).await, 1, "conservé jusqu'à la réponse");

    let e = c
        .ent
        .voyage_fijais_avis_recu(&dir, s.id, geste())
        .await
        .unwrap();
    assert_eq!(e.accompagnateurs[0].etat, "avis_recu");
    assert_eq!(e.accompagnateurs[0].avis_le, Some(j));
    assert_eq!(e.nb_sans_avis, 0);
    assert_eq!(nb_etat_civil(&c).await, 0, "état civil effacé à l'avis");
    let traces: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_sortie_fijais_effacement WHERE sortie_id = $1 AND cause = 'avis_recu'")
        .bind(s.id)
        .fetch_one(c.ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(traces, 1);
    // La trace est en ajout seul.
    assert!(
        sqlx::query("DELETE FROM ent_sortie_fijais_effacement WHERE sortie_id = $1")
            .bind(s.id)
            .execute(c.ent.pool_verif())
            .await
            .is_err()
    );
    // Plus rien à exporter.
    assert!(c
        .ent
        .voyage_fijais_liste_dsden(&dir, s.id)
        .await
        .unwrap()
        .personnes
        .is_empty());
}

/// Retrait d'accord et exemption effacent l'état civil ; une exemption demande un motif.
#[tokio::test]
async fn retrait_d_accord_et_exemption() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let (s, p) = voyage_avec_benevole(&c).await;
    let dir = c.a(c.dir, Role::Direction);
    let j = jour(&c).await;
    c.ent
        .voyage_fijais_accord(
            &dir,
            s.id,
            p,
            AccordSaisie {
                accord_le: j,
                etat_civil: etat_civil(),
            },
        )
        .await
        .unwrap();
    let e = c
        .ent
        .voyage_fijais_retirer_accord(&dir, s.id, p)
        .await
        .unwrap();
    assert_eq!(e.accompagnateurs[0].etat, "a_demander");
    assert_eq!(nb_etat_civil(&c).await, 0);
    c.ent
        .voyage_fijais_accord(
            &dir,
            s.id,
            p,
            AccordSaisie {
                accord_le: j,
                etat_civil: etat_civil(),
            },
        )
        .await
        .unwrap();
    assert!(c
        .ent
        .voyage_fijais_exempter(&dir, s.id, p, ExemptionSaisie { motif: "  ".into() })
        .await
        .is_err());
    let e = c
        .ent
        .voyage_fijais_exempter(
            &dir,
            s.id,
            p,
            ExemptionSaisie {
                motif: "Personnel EN en détachement".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(e.accompagnateurs[0].etat, "exempte");
    assert!(!e.accompagnateurs[0].a_controler);
    assert_eq!(nb_etat_civil(&c).await, 0);
    // Rétablie au suivi.
    let e = c.ent.voyage_fijais_suivre(&dir, s.id, p).await.unwrap();
    assert_eq!(e.accompagnateurs[0].etat, "a_demander");
    assert!(e.accompagnateurs[0].a_controler);
}

/// Garde CV-28 : sans avis à J-3, `prete` est bloquée jusqu'à une dérogation motivée ; réglage désactivable ; loin du départ, rien.
#[tokio::test]
async fn garde_a_j_moins_3_derogation_et_reglage() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let (mut s, _p) = voyage_avec_benevole(&c).await;
    let dir = c.a(c.dir, Role::Direction);

    async fn garde(c: &Cadre, s: &SortieLigne) -> bool {
        let a = c.a(c.dir, Role::Direction);
        let mut t = crate::voyages_repo::tx(&c.ent, &a).await.unwrap();
        let r = crate::voyages_fijais::exiger_avant_prete(&mut t, &a, s).await;
        t.commit().await.unwrap();
        r.is_ok()
    }

    // Loin du départ : avertissement absent, pas de blocage.
    s.debut = Utc::now() + Duration::days(30);
    assert!(garde(&c, &s).await);
    assert!(c.ent.voyage_fijais(&dir, s.id).await.unwrap().applicable);

    // À J-2 sans avis : bloquée.
    s.debut = Utc::now() + Duration::days(2);
    assert!(!garde(&c, &s).await);

    // Dérogation motivée (ajout seul) : levée, tracée.
    assert!(c
        .ent
        .voyage_fijais_deroger(
            &c.a(c.prof, Role::Prof),
            s.id,
            DerogationSaisie {
                motif: "Retour attendu".into()
            }
        )
        .await
        .is_err());
    assert!(c
        .ent
        .voyage_fijais_deroger(&dir, s.id, DerogationSaisie { motif: " ".into() })
        .await
        .is_err());
    let e = c
        .ent
        .voyage_fijais_deroger(
            &dir,
            s.id,
            DerogationSaisie {
                motif: "Retour de la DSDEN attendu demain".into(),
            },
        )
        .await
        .unwrap();
    assert!(e.derogation.is_some());
    assert!(garde(&c, &s).await);
    assert!(sqlx::query(
        "UPDATE ent_sortie_fijais_derogation SET motif = 'x' WHERE sortie_id = $1"
    )
    .bind(s.id)
    .execute(c.ent.pool_verif())
    .await
    .is_err());
    assert!(actions_journal(&c, s.id)
        .await
        .iter()
        .any(|a| a == "fijais_derogation"));

    // Réglage : désactivation par la direction seule, sans dérogation nécessaire.
    let (mut s2, _) = voyage_avec_benevole(&c).await;
    s2.debut = Utc::now() + Duration::days(1);
    assert!(!garde(&c, &s2).await);
    assert!(c.ent.voyage_fijais_reglage(&dir).await.unwrap().par_defaut);
    assert!(c
        .ent
        .voyage_fijais_regler(&c.a(c.prof, Role::Prof), ReglageSaisie { exige: false })
        .await
        .is_err());
    let r = c
        .ent
        .voyage_fijais_regler(&dir, ReglageSaisie { exige: false })
        .await
        .unwrap();
    assert!(!r.exige && !r.par_defaut);
    assert!(garde(&c, &s2).await);
}

/// Fin de vie : la clôture de la sortie efface l'état civil resté en base (trace sans nom, sans acteur), isolé par établissement.
#[tokio::test]
async fn cloture_efface_l_etat_civil_restant() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let (s, p) = voyage_avec_benevole(&c).await;
    let dir = c.a(c.dir, Role::Direction);
    let j = jour(&c).await;
    c.ent
        .voyage_fijais_accord(
            &dir,
            s.id,
            p,
            AccordSaisie {
                accord_le: j,
                etat_civil: etat_civil(),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        c.ent.voyages_fijais_effacer_echus(c.etab).await.unwrap(),
        0,
        "sortie en cours : rien d'échu"
    );
    sqlx::query("UPDATE ent_sortie SET etat = 'annulee' WHERE etablissement_id = $1 AND id = $2")
        .bind(c.etab)
        .bind(s.id)
        .execute(c.ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(c.ent.voyages_fijais_effacer_echus(c.etab).await.unwrap(), 1);
    assert_eq!(nb_etat_civil(&c).await, 0);
    let sans_acteur: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_sortie_fijais_effacement WHERE sortie_id = $1 AND cause = 'cloture' AND fait_par_user_id IS NULL",
    )
    .bind(s.id)
    .fetch_one(c.ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(sans_acteur, 1);
    assert_eq!(
        c.ent.voyages_fijais_effacer_echus(c.etab).await.unwrap(),
        0,
        "rejouable"
    );
}

/// L'arrêt du contrôle, puis son rétablissement, laissent chacun une trace en ajout seul ; un réglage identique n'en laisse pas.
#[tokio::test]
async fn le_changement_du_reglage_fijais_laisse_une_trace_en_ajout_seul() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let dir = c.a(c.dir, Role::Direction);
    let lignes = || async {
        sqlx::query_as::<_, (bool, bool, Uuid)>(
            "SELECT exige_avant, exige_apres, fait_par_user_id FROM ent_sortie_fijais_reglage_histo WHERE etablissement_id = $1 ORDER BY fait_le, id",
        )
        .bind(c.etab)
        .fetch_all(c.ent.pool_verif())
        .await
        .unwrap()
    };
    c.ent
        .voyage_fijais_regler(&dir, ReglageSaisie { exige: true })
        .await
        .unwrap();
    assert!(
        lignes().await.is_empty(),
        "valeur déjà en vigueur : rien à tracer"
    );
    c.ent
        .voyage_fijais_regler(&dir, ReglageSaisie { exige: false })
        .await
        .unwrap();
    c.ent
        .voyage_fijais_regler(&dir, ReglageSaisie { exige: true })
        .await
        .unwrap();
    let l = lignes().await;
    assert_eq!(l, vec![(true, false, c.dir), (false, true, c.dir)]);
    assert!(
        sqlx::query("DELETE FROM ent_sortie_fijais_reglage_histo WHERE etablissement_id = $1")
            .bind(c.etab)
            .execute(c.ent.pool_verif())
            .await
            .is_err()
    );
}

/// Retirer un accompagnateur efface son état civil (trace sans nom) et son accord : rien n'est gardé « au cas où ».
#[tokio::test]
async fn le_retrait_d_un_accompagnateur_efface_son_etat_civil() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let (s, p) = voyage_avec_benevole(&c).await;
    let dir = c.a(c.dir, Role::Direction);
    let j = jour(&c).await;
    c.ent
        .voyage_fijais_accord(
            &dir,
            s.id,
            p,
            AccordSaisie {
                accord_le: j,
                etat_civil: etat_civil(),
            },
        )
        .await
        .unwrap();
    assert_eq!(nb_etat_civil(&c).await, 1);
    let encadrant: Uuid = sqlx::query_scalar(
        "SELECT id FROM ent_sortie_encadrant WHERE sortie_id = $1 AND personne_id = $2",
    )
    .bind(s.id)
    .bind(p)
    .fetch_one(c.ent.pool_verif())
    .await
    .unwrap();
    c.ent
        .voyage_encadrant_retirer(&c.a(c.prof, Role::Prof), s.id, encadrant)
        .await
        .unwrap();
    assert_eq!(nb_etat_civil(&c).await, 0);
    let (etat, accord): (String, Option<NaiveDate>) =
        sqlx::query_as("SELECT etat, accord_le FROM ent_sortie_fijais_suivi WHERE sortie_id = $1")
            .bind(s.id)
            .fetch_one(c.ent.pool_verif())
            .await
            .unwrap();
    assert_eq!((etat.as_str(), accord), ("a_demander", None));
    let causes: Vec<String> =
        sqlx::query_scalar("SELECT cause FROM ent_sortie_fijais_effacement WHERE sortie_id = $1")
            .bind(s.id)
            .fetch_all(c.ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(causes, ["retrait_encadrant"]);
    assert!(c
        .ent
        .voyage_fijais_liste_dsden(&dir, s.id)
        .await
        .unwrap()
        .personnes
        .is_empty());
}

/// La dérogation porte sur les accompagnateurs présents : une personne ajoutée ensuite bloque de nouveau.
#[tokio::test]
async fn la_derogation_ne_couvre_pas_un_accompagnateur_ajoute_ensuite() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let (s, p) = voyage_avec_benevole(&c).await;
    let dir = c.a(c.dir, Role::Direction);
    sqlx::query("UPDATE ent_sortie SET debut = now() + interval '2 days', fin = now() + interval '4 days' WHERE id = $1").bind(s.id).execute(c.ent.pool_verif()).await.unwrap();
    let motif = || DerogationSaisie {
        motif: "Retour attendu".into(),
    };
    assert!(
        !c.ent
            .voyage_fijais_deroger(&dir, s.id, motif())
            .await
            .unwrap()
            .bloque_prete
    );
    sqlx::query("UPDATE ent_sortie_encadrant SET cree_le = now() + interval '1 second' WHERE sortie_id = $1 AND personne_id = $2").bind(s.id).bind(p).execute(c.ent.pool_verif()).await.unwrap();
    let e = c.ent.voyage_fijais(&dir, s.id).await.unwrap();
    assert!(e.bloque_prete && e.derogation.is_some());
}

/// Une sortie déjà « prête » avant J-3 : la direction est prévenue une seule fois, sans nom.
#[tokio::test]
async fn avis_manquant_a_j_moins_3_signale_une_fois_a_la_direction() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let (s, _) = voyage_avec_benevole(&c).await;
    sqlx::query("UPDATE ent_sortie SET etat = 'prete' WHERE id = $1")
        .bind(s.id)
        .execute(c.ent.pool_verif())
        .await
        .unwrap();
    let debut: chrono::DateTime<Utc> =
        sqlx::query_scalar("SELECT debut FROM ent_sortie WHERE id = $1")
            .bind(s.id)
            .fetch_one(c.ent.pool_verif())
            .await
            .unwrap();
    let nb = || async {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM ent_outbox WHERE etablissement_id = $1 AND type = 'voyages.fijais_avis_manquant'").bind(c.etab).fetch_one(c.ent.pool_verif()).await.unwrap()
    };
    c.ent
        .voyages_rappels_traiter(c.etab, debut - Duration::days(6))
        .await
        .unwrap();
    assert_eq!(nb().await, 0, "trop tôt");
    c.ent
        .voyages_rappels_traiter(c.etab, debut - Duration::days(3))
        .await
        .unwrap();
    c.ent
        .voyages_rappels_traiter(c.etab, debut - Duration::days(2))
        .await
        .unwrap();
    assert_eq!(nb().await, 1, "une seule fois par sortie");
}
