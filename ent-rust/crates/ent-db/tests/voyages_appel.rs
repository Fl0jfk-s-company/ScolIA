//! Socle 42 × appel (migration 6931, R-SV24) : un élève parti en sortie est « en sortie » à l'appel en classe, jamais absent
//! ni signalé ; la reprise de Next.js n'inscrit jamais un refus de famille. Test d'intégration contre la base locale de test
//! (bien plus léger à compiler que les tests de la bibliothèque). Sans `ENT_DATABASE_URL` : ignoré en local, échec en CI.
#![cfg(feature = "labo")]
use chrono::{Duration, NaiveTime};
use ent_db::{LigneEtat, PgEnt};
use uuid::Uuid;

#[tokio::test]
async fn l_eleve_en_sortie_n_est_jamais_absent() {
    let Some(url) = ent_db::url_base_de_test() else {
        return;
    };
    let ent = PgEnt::connect(&url).await.unwrap();
    ent.migrate().await.unwrap();
    let pool = sqlx::PgPool::connect(&url).await.unwrap();
    let etab = Uuid::new_v4();
    let prof = ent
        .register_user(
            &format!("t-{}@ent.local", Uuid::new_v4().simple()),
            "Motdepasse-Test-12345!",
            Some("Prof T"),
            etab,
            "prof",
        )
        .await
        .unwrap()
        .id;
    let dir = ent
        .register_user(
            &format!("d-{}@ent.local", Uuid::new_v4().simple()),
            "Motdepasse-Test-12345!",
            Some("Dir T"),
            etab,
            "direction",
        )
        .await
        .unwrap()
        .id;
    let annee = ent.referentiel_annee_courante_assuree(etab).await.unwrap();
    let jour = (domain_eleve::horloge::jour_paris() + Duration::days(3))
        .clamp(annee.date_debut, annee.date_fin - Duration::days(1));
    let nom_classe = format!("T{}", &Uuid::new_v4().simple().to_string()[..6]);
    let classe = ent
        .referentiel_creer_classe(
            "administratif",
            etab,
            Some(annee.id),
            &nom_classe,
            Some("4e"),
            Some("4EME"),
        )
        .await
        .unwrap();
    let mut el = Vec::new();
    for n in ["A", "B", "C"] {
        let e = ent
            .create_eleve(domain_eleve::CreateEleve {
                etablissement_id: etab,
                nom: n.into(),
                prenom: "P".into(),
                ine: None,
                sexe: None,
                date_naissance: None,
                numero_badge: None,
                redoublant: false,
                classe: Some(nom_classe.clone()),
                regime: None,
                mef: None,
                site: None,
                date_entree: Some(annee.date_debut),
                date_sortie: None,
                motif_sortie: None,
                actor_user_id: Some("t".into()),
            })
            .await
            .unwrap();
        ent.referentiel_affecter_eleve_classe(
            "administratif",
            etab,
            classe.id,
            e.id,
            Some(annee.date_debut),
        )
        .await
        .unwrap();
        el.push(e.id);
    }
    let personne = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, prenom, source) VALUES ($1,$2,'Porteur','T','saisie')").bind(personne).bind(etab).execute(&pool).await.unwrap();
    let sortie = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_sortie (id, etablissement_id, annee_id, reference, titre, nature, forme, destination, debut, fin, porteur_personne_id, etat)
                 VALUES ($1,$2,$3,$4,'Musée','facultative','sans_nuitee','france',($5::date + time '08:00') AT TIME ZONE 'Europe/Paris',($5::date + time '16:00') AT TIME ZONE 'Europe/Paris',$6,'ouverte')")
        .bind(sortie).bind(etab).bind(annee.id).bind(format!("T-{}", &sortie.simple().to_string()[..8])).bind(jour).bind(personne).execute(&pool).await.unwrap();
    for e in &el[..2] {
        sqlx::query("INSERT INTO ent_sortie_participant (id, etablissement_id, sortie_id, eleve_id) VALUES (gen_random_uuid(),$1,$2,$3)").bind(etab).bind(sortie).bind(e).execute(&pool).await.unwrap();
    }
    let h = |h| NaiveTime::from_hms_opt(h, 0, 0).unwrap();
    let creneau = ent
        .seed_creneau_du_jour(
            etab,
            &nom_classe,
            "Histoire",
            prof,
            jour,
            h(10),
            h(11),
            None,
        )
        .await
        .unwrap()
        .id;
    let (appel, l) = ent
        .ouvrir_appel(etab, creneau, jour, dir, "direction")
        .await
        .unwrap();
    assert_eq!(l.len(), 3);
    assert!(
        l.iter().all(|x| x.etat == LigneEtat::Present),
        "ouverte : personne en sortie"
    );
    let etat_sortie = |etat: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query("UPDATE ent_sortie SET etat = $2 WHERE id = $1")
                .bind(sortie)
                .bind(etat)
                .execute(&pool)
                .await
                .unwrap();
        }
    };
    let participant = |eleve: Uuid, etat: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query("UPDATE ent_sortie_participant SET etat = $3 WHERE sortie_id = $1 AND eleve_id = $2").bind(sortie).bind(eleve).bind(etat).execute(&pool).await.unwrap();
        }
    };
    let lire = || async {
        let (_, l) = ent
            .get_appel(etab, appel.id, dir, "direction")
            .await
            .unwrap()
            .unwrap();
        move |e: Uuid| l.iter().find(|x| x.eleve_id == e).unwrap().etat.clone()
    };
    etat_sortie("prete").await;
    let v = lire().await;
    assert_eq!(
        (v(el[0]), v(el[1]), v(el[2])),
        (
            LigneEtat::AttenduAilleurs,
            LigneEtat::AttenduAilleurs,
            LigneEtat::Present
        )
    );
    let lib = ent.libelles_courts_appel(etab, appel.id).await.unwrap();
    assert_eq!(lib.get(&el[0]).map(String::as_str), Some("en sortie"));
    participant(el[0], "desiste").await;
    assert_eq!(lire().await(el[0]), LigneEtat::Present);
    participant(el[0], "inscrit").await;
    assert_eq!(lire().await(el[0]), LigneEtat::AttenduAilleurs);
    participant(el[0], "parti").await;
    participant(el[1], "absent_depart").await;
    etat_sortie("en_cours").await;
    let v = lire().await;
    assert_eq!(
        (v(el[0]), v(el[1])),
        (LigneEtat::AttenduAilleurs, LigneEtat::Present)
    );
    etat_sortie("annulee").await;
    assert_eq!(lire().await(el[0]), LigneEtat::Present);
    let n: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_asd_situation WHERE etablissement_id = $1")
            .bind(etab)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(n, 2);
    etat_sortie("en_cours").await;
    // La saisie du professeur n'est pas écrasée ; la clôture ne crée aucune absence.
    assert_eq!(lire().await(el[0]), LigneEtat::AttenduAilleurs);
    ent.marquer_appel_ligne(etab, appel.id, dir, "direction", el[0], LigneEtat::Present)
        .await
        .unwrap();
    assert_eq!(lire().await(el[0]), LigneEtat::Present);
    ent.clore_appel(etab, appel.id, dir, "direction", None)
        .await
        .unwrap();
    let abs: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_absence WHERE etablissement_id = $1")
            .bind(etab)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(abs, 0);
}

#[tokio::test]
async fn reprise_un_refus_de_famille_n_est_jamais_inscrit() {
    use ent_db::voyages_reprise_repo::{ParamsReprise, ParticipantImport, SejourImport};
    let Some(url) = ent_db::url_base_de_test() else {
        return;
    };
    let ent = PgEnt::connect(&url).await.unwrap();
    ent.migrate().await.unwrap();
    let pool = sqlx::PgPool::connect(&url).await.unwrap();
    let etab = Uuid::new_v4();
    let u = ent
        .register_user(
            &format!("a-{}@ent.local", Uuid::new_v4().simple()),
            "Motdepasse-Test-12345!",
            Some("Adm T"),
            etab,
            "admin",
        )
        .await
        .unwrap()
        .id;
    let annee = ent.referentiel_annee_courante_assuree(etab).await.unwrap();
    let e = ent
        .create_eleve(domain_eleve::CreateEleve {
            etablissement_id: etab,
            nom: "A".into(),
            prenom: "P".into(),
            ine: None,
            sexe: None,
            date_naissance: None,
            numero_badge: None,
            redoublant: false,
            classe: None,
            regime: None,
            mef: None,
            site: None,
            date_entree: Some(annee.date_debut),
            date_sortie: None,
            motif_sortie: None,
            actor_user_id: Some("t".into()),
        })
        .await
        .unwrap()
        .id;
    let adm = ent_db::Acteur {
        etablissement_id: etab,
        user_id: u,
        role: "admin",
    };
    let jour = (domain_eleve::horloge::jour_paris() + Duration::days(20))
        .clamp(annee.date_debut, annee.date_fin - Duration::days(1));
    let debut = jour.and_hms_opt(8, 0, 0).unwrap().and_utc();
    let params = ParamsReprise {
        gel: jour - Duration::days(10),
        fin_vol: jour - Duration::days(5),
    };
    let importer = |reponse: Option<&str>| {
        vec![SejourImport {
            source_id: "NX".into(),
            statut_source: "VALIDE".into(),
            statut_precedent: None,
            type_source: "SIMPLE".into(),
            titre: "Voyage".into(),
            debut,
            fin: debut + Duration::hours(8),
            nature: None,
            nuitees: false,
            besoin_car: false,
            classes_texte: None,
            porteur_personne_id: None,
            budget_total: None,
            part_annoncee: None,
            part_recalculee: None,
            pieces_attendues: 0,
            aides_nominatives: 0,
            participants: vec![ParticipantImport {
                source_id: "a".into(),
                nom: Some("A".into()),
                prenom: None,
                ine: None,
                classe: None,
                eleve_id: Some(e),
                reponse_famille: reponse.map(String::from),
            }],
        }]
    };
    let statut = || async {
        sqlx::query_as::<_, (String, Option<Uuid>)>("SELECT statut, eleve_id FROM ent_sortie_reprise_participant WHERE etablissement_id = $1").bind(etab).fetch_one(&pool).await.unwrap()
    };
    // Rapproché sans réponse, puis refus : écarté ; accord : de retour.
    ent.voyages_reprise_importer(&adm, params, importer(None))
        .await
        .unwrap();
    assert_eq!(statut().await, ("rapproche".to_string(), Some(e)));
    let r = ent
        .voyages_reprise_importer(&adm, params, importer(Some("non")))
        .await
        .unwrap();
    assert_eq!(r.refus_des_familles, 1);
    assert_eq!(statut().await, ("exclu".to_string(), None));
    ent.voyages_reprise_importer(&adm, params, importer(None))
        .await
        .unwrap();
    assert_eq!(statut().await.0, "exclu");
    let r = ent
        .voyages_reprise_importer(&adm, params, importer(Some("oui")))
        .await
        .unwrap();
    assert_eq!((r.accords_a_attester, r.participants_rapproches), (1, 1));
    assert_eq!(statut().await, ("rapproche".to_string(), Some(e)));
    assert!(ent
        .voyages_reprise_importer(&adm, params, importer(Some("peut-être")))
        .await
        .is_err());
}
