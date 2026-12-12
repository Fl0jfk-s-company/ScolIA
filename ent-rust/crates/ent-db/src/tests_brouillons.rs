//! Socle 30, lot CH3a : brouillons d'action. Tests contre la base locale de test (feature `labo`).
//! Sans `ENT_DATABASE_URL`, scénarios ignorés.

use crate::brouillons::{DestinataireBrouillon, NouveauBrouillon, NouvelElement, OrigineBrouillon};
use crate::registre_donnees::{neutraliser_files_restauration, PerimetreNeutralisation};
use crate::service::{EntDbError, PgEnt};
use crate::tests_evaluations::labo;
use chrono::{Duration, NaiveDate, Utc};
use domain_eleve::brouillon::{empreinte, Etat, Evenement, Parametre, Valeur};
use sqlx::Row;
use uuid::Uuid;

fn p(nom: &str, v: Valeur) -> Parametre {
    Parametre {
        nom: nom.into(),
        valeur: v,
    }
}

fn brouillon(auteur: Uuid) -> NouveauBrouillon {
    NouveauBrouillon {
        origine: OrigineBrouillon::Assistant,
        commande_code: "absence.justifier".into(),
        auteur_user_id: Some(auteur),
        destinataire: None,
        regle_execution_id: None,
        conversation_id: None,
        niveau: "N1".into(),
        apercu_texte: "Justifier l'absence de Léa du 3 décembre (maladie)".into(),
        commentaire_ia: Some("Préparé à partir du message de la famille".into()),
        parametres: vec![
            p("eleve_id", Valeur::Uuid(Uuid::from_u128(7))),
            p(
                "jour",
                Valeur::Date(NaiveDate::from_ymd_opt(2031, 12, 3).unwrap()),
            ),
            p("depuis", Valeur::Instant(Utc::now())),
            p("heures", Valeur::Entier(4)),
            p("taux", Valeur::Decimal("12.5".into())),
            p(
                "note",
                Valeur::TexteCourt("Certificat médical reçu par courrier".into()),
            ),
            p("motif", Valeur::Code("maladie".into())),
            p("notifier", Valeur::Booleen(true)),
        ],
        elements: vec![
            NouvelElement {
                objet_type: "absence".into(),
                objet_id: Uuid::new_v4(),
                apercu_ligne: "Lundi 3 décembre, 8 h".into(),
            },
            NouvelElement {
                objet_type: "absence".into(),
                objet_id: Uuid::new_v4(),
                apercu_ligne: "Lundi 3 décembre, 9 h".into(),
            },
        ],
        etat_simule: "etat-A".into(),
        validite_minutes: None,
        session_creation_id: None,
    }
}

async fn evenements(
    ent: &PgEnt,
    etab: Uuid,
    id: Uuid,
) -> Vec<(Option<String>, String, Option<String>)> {
    sqlx::query("SELECT etat_avant, etat_apres, motif FROM ent_brouillon_evenement WHERE etablissement_id = $1 AND brouillon_id = $2 ORDER BY instant, etat_apres")
        .bind(etab)
        .bind(id)
        .fetch_all(ent.pool_verif())
        .await
        .unwrap()
        .iter()
        .map(|r| (r.get("etat_avant"), r.get("etat_apres"), r.get("motif")))
        .collect()
}

#[tokio::test]
async fn un_brouillon_se_cree_se_relit_et_garde_une_empreinte_stable_dont_les_textes_sont_scelles()
{
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, auteur) = (cast.etablissement_id, cast.prof.user_id);
    let nouveau = brouillon(auteur);
    let id = ent.brouillon_creer(etab, nouveau.clone()).await.unwrap();

    let vue = ent
        .brouillon_lire_pour_acteur(etab, auteur, id)
        .await
        .unwrap()
        .expect("l'auteur lit son brouillon");
    assert_eq!(vue.etat, Etat::Propose);
    assert_eq!(vue.apercu_texte, nouveau.apercu_texte);
    assert_eq!(vue.commentaire_ia, nouveau.commentaire_ia);
    assert_eq!(vue.elements.len(), 2);
    assert_eq!((vue.elements[0].rang, vue.elements[1].rang), (1, 2));
    assert_eq!(vue.elements[1].apercu_ligne, "Lundi 3 décembre, 9 h");
    assert!(vue.elements.iter().all(|e| e.retenu));
    // Tous les paramètres reviennent à l'identique (le décimal en forme canonique), donc la même empreinte.
    assert_eq!(vue.parametres.len(), 8);
    assert!(vue
        .parametres
        .contains(&p("taux", Valeur::Decimal("12.5".into()))));
    assert!(vue.parametres.contains(&p(
        "note",
        Valeur::TexteCourt("Certificat médical reçu par courrier".into())
    )));
    assert_eq!(
        vue.empreinte,
        empreinte("absence.justifier", &nouveau.parametres, "etat-A")
    );
    assert!(vue.empreinte_inchangee("etat-A"));
    // Une donnée modifiée depuis la simulation change l'empreinte (re-vérification de CH3b).
    assert!(!vue.empreinte_inchangee("etat-B"));
    // Durée de vie par défaut : 15 minutes.
    let reste = vue.expire_le - vue.created_at;
    assert_eq!(reste.num_minutes(), 15);

    // Aucun contenu en clair en base.
    let brut: String =
        sqlx::query_scalar("SELECT apercu_texte_scelle FROM ent_brouillon_action WHERE id = $1")
            .bind(id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert!(
        !brut.contains("Léa") && !brut.contains("absence"),
        "aperçu scellé"
    );
    let note: String = sqlx::query_scalar("SELECT valeur_texte_scelle FROM ent_brouillon_parametre WHERE brouillon_id = $1 AND nom = 'note'").bind(id).fetch_one(ent.pool_verif()).await.unwrap();
    assert!(!note.contains("Certificat"), "texte court scellé");
    let ligne: String = sqlx::query_scalar("SELECT apercu_ligne_scelle FROM ent_brouillon_element WHERE brouillon_id = $1 AND rang = 1").bind(id).fetch_one(ent.pool_verif()).await.unwrap();
    assert!(!ligne.contains("décembre"), "ligne d'aperçu scellée");

    assert_eq!(
        evenements(&ent, etab, id).await,
        vec![(None, "propose".to_string(), None)]
    );
}

#[tokio::test]
async fn les_entrees_mal_formees_sont_refusees_sans_rien_ecrire() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, auteur) = (cast.etablissement_id, cast.prof.user_id);
    let avant: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_brouillon_action WHERE etablissement_id = $1")
            .bind(etab)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    let mut cas: Vec<(&str, NouveauBrouillon)> = Vec::new();
    let mut b = brouillon(auteur);
    b.niveau = "N9".into();
    cas.push(("niveau", b));
    let mut b = brouillon(auteur);
    b.commande_code = "Absence Justifier".into();
    cas.push(("commande", b));
    let mut b = brouillon(auteur);
    b.auteur_user_id = None;
    cas.push(("assistant sans auteur", b));
    let mut b = brouillon(auteur);
    b.origine = OrigineBrouillon::Regle;
    cas.push(("règle avec auteur et sans destinataire", b));
    let mut b = brouillon(auteur);
    b.elements = (0..51)
        .map(|i| NouvelElement {
            objet_type: "absence".into(),
            objet_id: Uuid::from_u128(i),
            apercu_ligne: "x".into(),
        })
        .collect();
    cas.push(("51 éléments", b));
    let mut b = brouillon(auteur);
    b.parametres.push(p("jour", Valeur::Entier(1)));
    cas.push(("paramètre en double", b));
    let mut b = brouillon(auteur);
    b.regle_execution_id = Some(Uuid::new_v4());
    cas.push(("exécution de règle sans règle", b));
    let mut b = brouillon(auteur);
    b.validite_minutes = Some(0);
    cas.push(("validité nulle", b));
    for (nom, b) in cas {
        assert!(ent.brouillon_creer(etab, b).await.is_err(), "{nom}");
    }
    // 50 éléments : accepté.
    let mut b = brouillon(auteur);
    b.elements = (0..50)
        .map(|i| NouvelElement {
            objet_type: "absence".into(),
            objet_id: Uuid::from_u128(i),
            apercu_ligne: "x".into(),
        })
        .collect();
    ent.brouillon_creer(etab, b).await.unwrap();
    let apres: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_brouillon_action WHERE etablissement_id = $1")
            .bind(etab)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(apres, avant + 1, "seul le lot de 50 a été écrit");
}

#[tokio::test]
async fn seuls_l_auteur_le_destinataire_et_la_mission_active_lisent_et_agissent() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (prof, cpe, direction) = (cast.prof.user_id, cast.cpe.user_id, cast.direction.user_id);

    // Brouillon de l'assistant : l'auteur seul.
    let id = ent.brouillon_creer(etab, brouillon(prof)).await.unwrap();
    for autre in [cpe, direction, cast.parent_lea.user_id] {
        assert!(
            ent.brouillon_lire_pour_acteur(etab, autre, id)
                .await
                .unwrap()
                .is_none(),
            "jamais le brouillon d'autrui"
        );
        assert!(matches!(
            ent.brouillon_appliquer(etab, Some(autre), id, Evenement::Confirmer, None)
                .await,
            Err(EntDbError::Domain(_))
        ));
    }
    // Un autre établissement ne le voit pas non plus (RLS d'établissement).
    assert!(ent
        .brouillon_lire_pour_acteur(Uuid::new_v4(), prof, id)
        .await
        .unwrap()
        .is_none());
    assert_eq!(
        ent.brouillon_expirer_echus(Uuid::new_v4(), Utc::now() + Duration::days(1))
            .await
            .unwrap(),
        0
    );

    // Brouillon d'une règle destiné à une personne : le destinataire lit, pas l'auteur de rien.
    let mut regle = brouillon(prof);
    regle.origine = OrigineBrouillon::Regle;
    regle.auteur_user_id = None;
    regle.destinataire = Some(DestinataireBrouillon::Personne(direction));
    regle.regle_execution_id = Some(Uuid::new_v4());
    let id_regle = ent.brouillon_creer(etab, regle).await.unwrap();
    assert!(ent
        .brouillon_lire_pour_acteur(etab, direction, id_regle)
        .await
        .unwrap()
        .is_some());
    assert!(ent
        .brouillon_lire_pour_acteur(etab, prof, id_regle)
        .await
        .unwrap()
        .is_none());

    // Brouillon d'un contrôle destiné à la file « référent CPE » : une mission active ouvre la lecture, rien d'autre.
    let type_cpe: Uuid = sqlx::query_scalar(
        "SELECT id FROM ent_mission_type WHERE code = 'cpe_referent' AND etablissement_id IS NULL",
    )
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let agent: Uuid = sqlx::query_scalar(
        "SELECT a.id FROM ent_agent a JOIN ent_personne pe ON pe.etablissement_id = a.etablissement_id AND pe.id = a.personne_id
          WHERE a.etablissement_id = $1 AND pe.user_id = $2 AND a.fusionne_dans_agent_id IS NULL",
    )
    .bind(etab)
    .bind(cpe)
    .fetch_one(ent.pool_verif())
    .await
    .expect("le CPE du labo a un agent");
    let mut controle = brouillon(prof);
    controle.origine = OrigineBrouillon::Controle;
    controle.auteur_user_id = None;
    controle.destinataire = Some(DestinataireBrouillon::FileMission(type_cpe));
    let id_file = ent.brouillon_creer(etab, controle).await.unwrap();
    assert!(
        ent.brouillon_lire_pour_acteur(etab, cpe, id_file)
            .await
            .unwrap()
            .is_none(),
        "sans mission, pas de lecture"
    );
    let mission = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_mission (id, etablissement_id, type_id, agent_id, du) VALUES ($1, $2, $3, $4, '2020-09-01')")
        .bind(mission)
        .bind(etab)
        .bind(type_cpe)
        .bind(agent)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(
        ent.brouillon_lire_pour_acteur(etab, cpe, id_file)
            .await
            .unwrap()
            .is_some(),
        "mission active : lecture"
    );
    assert!(ent
        .brouillon_lire_pour_acteur(etab, prof, id_file)
        .await
        .unwrap()
        .is_none());
    assert_eq!(
        ent.brouillon_appliquer(
            etab,
            Some(cpe),
            id_file,
            Evenement::Abandonner,
            Some("refus_membre")
        )
        .await
        .unwrap(),
        Etat::Abandonne
    );
    // Mission annulée : plus d'accès.
    sqlx::query("UPDATE ent_mission SET annule_le = now() WHERE id = $1")
        .bind(mission)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(
        ent.brouillon_lire_pour_acteur(etab, cpe, id_file)
            .await
            .unwrap()
            .is_none(),
        "mission annulée : plus de lecture"
    );
}

#[tokio::test]
async fn le_cycle_de_vie_suit_la_table_du_domaine_et_le_journal_est_en_ajout_seul() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, auteur) = (cast.etablissement_id, cast.prof.user_id);

    let id = ent.brouillon_creer(etab, brouillon(auteur)).await.unwrap();
    assert_eq!(
        ent.brouillon_appliquer(etab, Some(auteur), id, Evenement::Confirmer, None)
            .await
            .unwrap(),
        Etat::Confirme
    );
    // Pas de second « confirmer », pas d'abandon après confirmation, pas de sortie du système.
    assert!(matches!(
        ent.brouillon_appliquer(etab, Some(auteur), id, Evenement::Confirmer, None)
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    assert!(matches!(
        ent.brouillon_appliquer(etab, Some(auteur), id, Evenement::Abandonner, None)
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    assert!(matches!(
        ent.brouillon_appliquer(etab, None, id, Evenement::Executer, None)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert_eq!(
        ent.brouillon_appliquer(etab, Some(auteur), id, Evenement::Executer, None)
            .await
            .unwrap(),
        Etat::Execute
    );
    // État final : plus rien ne passe.
    for ev in Evenement::TOUS {
        assert!(
            ent.brouillon_appliquer(etab, Some(auteur), id, ev, None)
                .await
                .is_err(),
            "{ev:?} après exécution"
        );
    }
    let trace = evenements(&ent, etab, id).await;
    assert_eq!(
        trace.len(),
        3,
        "création, confirmation, exécution : les refus n'écrivent rien"
    );
    assert_eq!(trace[1], (Some("propose".into()), "confirme".into(), None));
    assert_eq!(trace[2], (Some("confirme".into()), "execute".into(), None));

    // Abandon, refus de re-vérification, échec : trois sorties depuis « propose ».
    let a = ent.brouillon_creer(etab, brouillon(auteur)).await.unwrap();
    assert_eq!(
        ent.brouillon_appliquer(etab, Some(auteur), a, Evenement::Abandonner, None)
            .await
            .unwrap(),
        Etat::Abandonne
    );
    let r = ent.brouillon_creer(etab, brouillon(auteur)).await.unwrap();
    assert_eq!(
        ent.brouillon_appliquer(
            etab,
            Some(auteur),
            r,
            Evenement::RefuserReverification,
            Some("etat_modifie")
        )
        .await
        .unwrap(),
        Etat::RefuseReverification
    );
    assert_eq!(
        evenements(&ent, etab, r).await[1].2.as_deref(),
        Some("etat_modifie")
    );
    let e = ent.brouillon_creer(etab, brouillon(auteur)).await.unwrap();
    assert_eq!(
        ent.brouillon_appliquer(etab, Some(auteur), e, Evenement::Echouer, None)
            .await
            .unwrap(),
        Etat::Echec
    );
    // Un motif libre est refusé.
    let m = ent.brouillon_creer(etab, brouillon(auteur)).await.unwrap();
    assert!(ent
        .brouillon_appliquer(
            etab,
            Some(auteur),
            m,
            Evenement::Abandonner,
            Some("Parce que Léa")
        )
        .await
        .is_err());

    // La base refuse aussi, sans passer par le dépôt : transition hors table, état figé, journal en ajout seul.
    let pool = ent.pool_verif();
    assert!(
        sqlx::query("UPDATE ent_brouillon_action SET etat = 'propose' WHERE id = $1")
            .bind(id)
            .execute(pool)
            .await
            .is_err(),
        "un état final ne repart pas"
    );
    assert!(
        sqlx::query("UPDATE ent_brouillon_action SET etat = 'execute' WHERE id = $1")
            .bind(m)
            .execute(pool)
            .await
            .is_err(),
        "propose -> execute interdit"
    );
    assert!(
        sqlx::query("UPDATE ent_brouillon_action SET empreinte = repeat('0', 64) WHERE id = $1")
            .bind(m)
            .execute(pool)
            .await
            .is_err(),
        "empreinte figée"
    );
    assert!(
        sqlx::query("UPDATE ent_brouillon_action SET auteur_user_id = $2 WHERE id = $1")
            .bind(m)
            .bind(Uuid::new_v4())
            .execute(pool)
            .await
            .is_err(),
        "auteur figé"
    );
    assert!(
        sqlx::query("UPDATE ent_brouillon_evenement SET motif = 'x1' WHERE brouillon_id = $1")
            .bind(id)
            .execute(pool)
            .await
            .is_err(),
        "journal : pas de mise à jour"
    );
    assert!(
        sqlx::query("DELETE FROM ent_brouillon_evenement WHERE brouillon_id = $1")
            .bind(id)
            .execute(pool)
            .await
            .is_err(),
        "journal : pas de suppression"
    );
}

#[tokio::test]
async fn le_delai_depasse_interdit_la_confirmation_et_l_expiration_en_masse_ne_touche_que_les_brouillons_proposes(
) {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, auteur) = (cast.etablissement_id, cast.prof.user_id);
    let pool = ent.pool_verif();

    // Confirmation après le délai : refusée, le brouillon passe « expire » et l'événement est écrit.
    let tard = ent.brouillon_creer(etab, brouillon(auteur)).await.unwrap();
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SET LOCAL session_replication_role = replica")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("UPDATE ent_brouillon_action SET created_at = now() - interval '2 hours', expire_le = now() - interval '1 hour' WHERE id = $1")
        .bind(tard)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert!(matches!(
        ent.brouillon_appliquer(etab, Some(auteur), tard, Evenement::Confirmer, None)
            .await,
        Err(EntDbError::ConflitDossier("brouillon expiré"))
    ));
    let vue = ent
        .brouillon_lire_pour_acteur(etab, auteur, tard)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(vue.etat, Etat::Expire);
    assert_eq!(
        evenements(&ent, etab, tard).await[1],
        (
            Some("propose".into()),
            "expire".into(),
            Some("delai_depasse".into())
        )
    );

    // Expiration en masse : seuls les « propose » échus tombent ; un « confirme » reste confirmé.
    let mut court = brouillon(auteur);
    court.validite_minutes = Some(1);
    let a = ent.brouillon_creer(etab, court.clone()).await.unwrap();
    let b = ent.brouillon_creer(etab, court).await.unwrap();
    let long = ent.brouillon_creer(etab, brouillon(auteur)).await.unwrap();
    ent.brouillon_appliquer(etab, Some(auteur), b, Evenement::Confirmer, None)
        .await
        .unwrap();
    assert_eq!(
        ent.brouillon_expirer_echus(etab, Utc::now()).await.unwrap(),
        0,
        "rien n'est encore échu"
    );
    assert_eq!(
        ent.brouillon_expirer_echus(etab, Utc::now() + Duration::minutes(2))
            .await
            .unwrap(),
        1,
        "a seul"
    );
    let ent_ref = &ent;
    let etat = |id| async move {
        ent_ref
            .brouillon_lire_pour_acteur(etab, auteur, id)
            .await
            .unwrap()
            .unwrap()
            .etat
    };
    assert_eq!(etat(a).await, Etat::Expire);
    assert_eq!(etat(b).await, Etat::Confirme);
    assert_eq!(etat(long).await, Etat::Propose);
    assert_eq!(
        ent.brouillon_expirer_echus(etab, Utc::now() + Duration::minutes(2))
            .await
            .unwrap(),
        0,
        "idempotent"
    );
    // Une personne n'expire pas un brouillon (réservé au système), et un brouillon expiré ne se confirme plus.
    assert!(matches!(
        ent.brouillon_appliquer(etab, Some(auteur), long, Evenement::Expirer, None)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert_eq!(etat(long).await, Etat::Propose);
    assert_eq!(
        ent.brouillon_appliquer(etab, None, long, Evenement::Expirer, None)
            .await
            .unwrap(),
        Etat::Expire
    );
    assert!(ent
        .brouillon_appliquer(etab, Some(auteur), a, Evenement::Confirmer, None)
        .await
        .is_err());
}

#[tokio::test]
async fn la_base_garde_ses_invariants_sans_le_depot() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, auteur) = (cast.etablissement_id, cast.prof.user_id);
    let pool = ent.pool_verif();
    let id = ent.brouillon_creer(etab, brouillon(auteur)).await.unwrap();
    let action = |origine: &'static str, auteur: Option<Uuid>, dest: Option<Uuid>| {
        let q = sqlx::query(
            "INSERT INTO ent_brouillon_action (etablissement_id, origine, commande_code, auteur_user_id, destinataire_user_id, niveau, empreinte, apercu_texte_scelle)
             VALUES ($1, $2, 'x.y', $3, $4, 'N1', repeat('a', 64), 'a')",
        )
        .bind(etab)
        .bind(origine)
        .bind(auteur)
        .bind(dest);
        async move { q.execute(pool).await }
    };
    assert!(action("assistant", Some(auteur), None).await.is_ok());
    assert!(
        action("assistant", None, None).await.is_err(),
        "l'assistant a un auteur"
    );
    assert!(
        action("regle", Some(auteur), Some(auteur)).await.is_err(),
        "une règle n'a pas d'auteur"
    );
    assert!(
        action("regle", None, None).await.is_err(),
        "une règle a un destinataire"
    );
    assert!(action("regle", None, Some(auteur)).await.is_ok());
    assert!(
        action("autre", Some(auteur), None).await.is_err(),
        "origine fermée"
    );
    // Deux destinataires à la fois.
    let deux = sqlx::query(
        "INSERT INTO ent_brouillon_action (etablissement_id, origine, commande_code, destinataire_user_id, destinataire_mission_type_id, niveau, empreinte, apercu_texte_scelle)
         SELECT $1, 'controle', 'x.y', $2, id, 'N1', repeat('a', 64), 'a' FROM ent_mission_type LIMIT 1",
    )
    .bind(etab)
    .bind(auteur)
    .execute(pool)
    .await;
    assert!(deux.is_err(), "un seul destinataire");

    let param = |nom: &'static str, typ: &'static str, col: &'static str, valeur: &'static str| {
        let sql = format!(
            "INSERT INTO ent_brouillon_parametre (etablissement_id, brouillon_id, nom, type, {col}) VALUES ($1, $2, $3, $4, $5::{})",
            match col { "valeur_entier" => "bigint", "valeur_booleen" => "boolean", _ => "text" }
        );
        let q = sqlx::query(Box::leak(sql.into_boxed_str()))
            .bind(etab)
            .bind(id)
            .bind(nom)
            .bind(typ)
            .bind(valeur);
        async move { q.execute(pool).await }
    };
    assert!(param("z1", "entier", "valeur_entier", "5").await.is_ok());
    assert!(
        param("z2", "entier", "valeur_booleen", "true")
            .await
            .is_err(),
        "colonne qui n'est pas celle du type"
    );
    assert!(
        param("z3", "code", "valeur_code", "Majuscule")
            .await
            .is_err(),
        "code hors forme"
    );
    assert!(
        param("z1", "entier", "valeur_entier", "6").await.is_err(),
        "nom en double"
    );
    let deux_valeurs = sqlx::query(
        "INSERT INTO ent_brouillon_parametre (etablissement_id, brouillon_id, nom, type, valeur_entier, valeur_booleen) VALUES ($1, $2, 'z4', 'entier', 1, true)",
    )
    .bind(etab)
    .bind(id)
    .execute(pool)
    .await;
    assert!(deux_valeurs.is_err(), "une seule colonne de valeur");
    let rang = |r: i16| {
        sqlx::query("INSERT INTO ent_brouillon_element (etablissement_id, brouillon_id, rang, objet_type, objet_id, apercu_ligne_scelle) VALUES ($1, $2, $3, 'absence', $4, 'a')")
        .bind(etab).bind(id).bind(r).bind(Uuid::new_v4())
    };
    assert!(rang(51).execute(pool).await.is_err());
    assert!(rang(0).execute(pool).await.is_err());
    assert!(rang(3).execute(pool).await.is_ok());
}

#[tokio::test]
async fn la_restauration_neutralise_les_brouillons_ouverts() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, auteur) = (cast.etablissement_id, cast.prof.user_id);
    let ouvert = ent.brouillon_creer(etab, brouillon(auteur)).await.unwrap();
    let confirme = ent.brouillon_creer(etab, brouillon(auteur)).await.unwrap();
    ent.brouillon_appliquer(etab, Some(auteur), confirme, Evenement::Confirmer, None)
        .await
        .unwrap();
    let execute = ent.brouillon_creer(etab, brouillon(auteur)).await.unwrap();
    ent.brouillon_appliquer(etab, Some(auteur), execute, Evenement::Confirmer, None)
        .await
        .unwrap();
    ent.brouillon_appliquer(etab, Some(auteur), execute, Evenement::Executer, None)
        .await
        .unwrap();

    // Dans une transaction annulée à la fin : la neutralisation d'un établissement ne doit pas toucher les autres tests.
    let mut tx = ent.pool_verif().begin().await.unwrap();
    let rapport =
        neutraliser_files_restauration(&mut tx, PerimetreNeutralisation::Etablissement(etab))
            .await
            .unwrap();
    let ligne = rapport
        .tables
        .iter()
        .find(|l| l.table == "ent_brouillon_action")
        .expect("la table est neutralisée par la restauration");
    assert!(
        ligne.lignes >= 2,
        "au moins le brouillon proposé et le brouillon confirmé"
    );
    let etat = |id: Uuid| {
        let q =
            sqlx::query_scalar::<_, String>("SELECT etat FROM ent_brouillon_action WHERE id = $1")
                .bind(id);
        q
    };
    assert_eq!(etat(ouvert).fetch_one(&mut *tx).await.unwrap(), "expire");
    assert_eq!(etat(confirme).fetch_one(&mut *tx).await.unwrap(), "echec");
    assert_eq!(
        etat(execute).fetch_one(&mut *tx).await.unwrap(),
        "execute",
        "ce qui a été exécuté reste exécuté"
    );
    let reste: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_brouillon_action WHERE etablissement_id = $1 AND etat IN ('propose', 'confirme')")
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(reste, 0, "plus aucun brouillon ouvert");
    // Idempotente : une seconde passe ne trouve plus rien.
    let second =
        neutraliser_files_restauration(&mut tx, PerimetreNeutralisation::Etablissement(etab))
            .await
            .unwrap();
    assert_eq!(
        second
            .tables
            .iter()
            .find(|l| l.table == "ent_brouillon_action")
            .unwrap()
            .lignes,
        0
    );
    tx.rollback().await.unwrap();
}
