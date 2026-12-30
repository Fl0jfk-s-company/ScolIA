//! Socle 44, lot M1 (migration 4400) : inventaire, prêts et retours, demandes d'intervention.
//! Contre la base locale de test (feature `labo`). Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use crate::materiel_m1::{
    BienSaisie, EtatSaisie, InterventionSaisie, PretSaisie, RetourSaisie, SuiviSaisie,
};
use crate::tests_voyages_v0d::cadre;
use chrono::Duration;
use ent_auth::Role;

fn bien(etiquette: &str) -> BienSaisie {
    BienSaisie {
        etiquette: etiquette.into(),
        categorie: "informatique".into(),
        libelle: "Tablette 10 pouces".into(),
        numero_serie: Some("SN-1".into()),
        acquis_le: None,
        lieu_libelle: Some("Salle info".into()),
    }
}

#[tokio::test]
async fn inventaire_prets_et_retards() {
    let Some(c) = cadre().await else { return };
    let dir = c.a(c.dir, Role::Direction);
    let prof = c.a(c.prof, Role::Prof);
    let parent = c.a(c.parent, Role::Parent);

    // Qui gère : la direction ; ni un professeur ni un parent ne tient l'inventaire.
    assert!(c
        .ent
        .materiel_bien_creer(&prof, bien("TAB-001"))
        .await
        .is_err());
    assert!(c.ent.materiel_biens(&parent, None, None).await.is_err());
    let b = c
        .ent
        .materiel_bien_creer(&dir, bien("TAB-001"))
        .await
        .unwrap();
    assert_eq!((b.etat.as_str(), b.prete), ("en_service", false));
    // Étiquette unique, catégorie connue.
    assert!(c
        .ent
        .materiel_bien_creer(&dir, bien("TAB-001"))
        .await
        .is_err());
    let mut mauvais = bien("TAB-002");
    mauvais.categorie = "voiture".into();
    assert!(c.ent.materiel_bien_creer(&dir, mauvais).await.is_err());

    // Prêt à un élève : ni les deux emprunteurs, ni aucun ; un seul prêt ouvert.
    let jour = c.ent.jour_etablissement(c.etab).await.unwrap();
    let saisie = |eleve, user| PretSaisie {
        bien_id: b.id,
        eleve_id: eleve,
        user_id: user,
        classe_id: None,
        responsable_user_id: None,
        retour_prevu: jour + Duration::days(7),
        etat_depart: Some("Écran intact".into()),
    };
    assert!(c
        .ent
        .materiel_preter(&dir, saisie(None, None))
        .await
        .is_err());
    assert!(c
        .ent
        .materiel_preter(&dir, saisie(Some(c.eleves[0]), Some(c.prof)))
        .await
        .is_err());
    assert!(c
        .ent
        .materiel_preter(&dir, saisie(Some(uuid::Uuid::new_v4()), None))
        .await
        .is_err());
    let mut passe = saisie(Some(c.eleves[0]), None);
    passe.retour_prevu = jour - Duration::days(1);
    assert!(c.ent.materiel_preter(&dir, passe).await.is_err());
    let p = c
        .ent
        .materiel_preter(&dir, saisie(Some(c.eleves[0]), None))
        .await
        .unwrap();
    assert!(!p.en_retard && p.retour_le.is_none());
    assert!(
        c.ent
            .materiel_preter(&dir, saisie(None, Some(c.prof)))
            .await
            .is_err(),
        "un seul prêt ouvert"
    );
    assert!(c.ent.materiel_biens(&dir, None, None).await.unwrap()[0].prete);

    // Un bien prêté ne part pas en réparation avant son retour.
    let v = b.version;
    assert!(c
        .ent
        .materiel_bien_etat(
            &dir,
            b.id,
            EtatSaisie {
                etat: "en_reparation".into(),
                version: v
            }
        )
        .await
        .is_err());

    // Retard : listé, jamais notifié (rien à vérifier côté envoi : aucune sortie d'outbox dans ce module).
    sqlx::query(
        "UPDATE ent_materiel_pret SET debut = debut - 3, retour_prevu = debut - 1 WHERE id = $1",
    )
    .bind(p.id)
    .execute(c.ent.pool_verif())
    .await
    .unwrap();
    let retards = c.ent.materiel_prets(&dir, true, true).await.unwrap();
    assert_eq!(retards.len(), 1);
    assert!(retards[0].en_retard);

    // Retour : constatation d'état, jamais une facture ; double retour refusé.
    let r = c
        .ent
        .materiel_retour(
            &dir,
            p.id,
            RetourSaisie {
                etat_retour: Some("Rayure sur l'écran".into()),
            },
        )
        .await
        .unwrap();
    assert!(r.retour_le.is_some() && !r.en_retard);
    assert!(c
        .ent
        .materiel_retour(&dir, p.id, RetourSaisie { etat_retour: None })
        .await
        .is_err());
    assert!(c
        .ent
        .materiel_prets(&dir, true, false)
        .await
        .unwrap()
        .is_empty());

    // Réparation : on ne prête pas ; réforme définitive.
    let b2 = c
        .ent
        .materiel_bien_etat(
            &dir,
            b.id,
            EtatSaisie {
                etat: "en_reparation".into(),
                version: b.version,
            },
        )
        .await
        .unwrap();
    assert!(c
        .ent
        .materiel_preter(&dir, saisie(Some(c.eleves[1]), None))
        .await
        .is_err());
    assert!(
        c.ent
            .materiel_bien_etat(
                &dir,
                b.id,
                EtatSaisie {
                    etat: "en_service".into(),
                    version: b.version
                }
            )
            .await
            .is_err(),
        "version périmée"
    );
    // La réforme passe par la sortie de l'inventaire (voir `tests_materiel_sortie`).
    assert!(c
        .ent
        .materiel_bien_etat(
            &dir,
            b.id,
            EtatSaisie {
                etat: "reforme".into(),
                version: b2.version,
            },
        )
        .await
        .is_err());
    c.ent
        .materiel_proprietaire(&dir, b.id, "etablissement")
        .await
        .unwrap();
    c.ent
        .materiel_effacement_attester(&dir, b.id, "reinitialisation", jour)
        .await
        .unwrap();
    let b3 = c
        .ent
        .materiel_sortie_biens(&dir)
        .await
        .unwrap()
        .into_iter()
        .find(|x| x.id == b.id)
        .unwrap();
    c.ent
        .materiel_sortir(
            &dir,
            b.id,
            ent_types::materiel::SortieSaisieDto {
                version: b3.version,
                devenir: "rebut".into(),
                decision_type: Some("deliberation_ca".into()),
                decision_reference: Some("DEL-1".into()),
                decision_date: Some(jour),
                derogation_motif: None,
            },
        )
        .await
        .unwrap();
    assert!(c
        .ent
        .materiel_bien_etat(
            &dir,
            b.id,
            EtatSaisie {
                etat: "en_service".into(),
                version: b3.version + 1
            }
        )
        .await
        .is_err());

    // Le journal est en ajout seul (SQLSTATE 42501).
    let r =
        sqlx::query("UPDATE ent_materiel_journal SET action = 'cree' WHERE etablissement_id = $1")
            .bind(c.etab)
            .execute(c.ent.pool_verif())
            .await;
    assert_eq!(
        crate::tests_voyages_v2a::code_sql(&r).as_deref(),
        Some("42501")
    );
}

#[tokio::test]
async fn interventions_signalement_et_suivi() {
    let Some(c) = cadre().await else { return };
    let dir = c.a(c.dir, Role::Direction);
    let prof = c.a(c.prof, Role::Prof);
    let parent = c.a(c.parent, Role::Parent);
    let b = c
        .ent
        .materiel_bien_creer(&dir, bien("VP-001"))
        .await
        .unwrap();

    // Tout le personnel signale ; un parent non.
    let saisie = |bien_id, lieu: Option<&str>| InterventionSaisie {
        bien_id,
        lieu_libelle: lieu.map(String::from),
        nature: "panne".into(),
        urgence: Some("haute".into()),
        description: "Le vidéoprojecteur ne s'allume plus".into(),
    };
    assert!(c
        .ent
        .materiel_intervention_ouvrir(&parent, saisie(Some(b.id), None))
        .await
        .is_err());
    assert!(
        c.ent
            .materiel_intervention_ouvrir(&prof, saisie(None, None))
            .await
            .is_err(),
        "ni bien ni lieu"
    );
    let i = c
        .ent
        .materiel_intervention_ouvrir(&prof, saisie(Some(b.id), None))
        .await
        .unwrap();
    assert!(i.mienne && i.etat == "ouverte");
    // Pas de doublon sur un bien déjà signalé.
    assert!(c
        .ent
        .materiel_intervention_ouvrir(&prof, saisie(Some(b.id), None))
        .await
        .is_err());
    // Un lieu sans bien est admis (fuite d'eau).
    let fuite = c
        .ent
        .materiel_intervention_ouvrir(&prof, saisie(None, Some("Couloir B")))
        .await
        .unwrap();
    assert!(fuite.bien_id.is_none());

    // Le demandeur ne voit que les siennes ; la direction voit tout, urgence puis ancienneté.
    assert_eq!(
        c.ent
            .materiel_interventions(&prof, false)
            .await
            .unwrap()
            .len(),
        2
    );
    assert!(c
        .ent
        .materiel_interventions(&dir, true)
        .await
        .unwrap()
        .iter()
        .all(|x| x.etat == "ouverte"));

    // Suivi : réservé aux gestionnaires ; on avance sans rouvrir ; un refus se motive ; version obligatoire.
    assert!(c
        .ent
        .materiel_intervention_suivre(
            &prof,
            i.id,
            SuiviSaisie {
                etat: "en_cours".into(),
                version: i.version,
                note: None
            }
        )
        .await
        .is_err());
    let en = c
        .ent
        .materiel_intervention_suivre(
            &dir,
            i.id,
            SuiviSaisie {
                etat: "en_cours".into(),
                version: i.version,
                note: Some("Lampe commandée".into()),
            },
        )
        .await
        .unwrap();
    assert_eq!(en.etat, "en_cours");
    assert!(
        c.ent
            .materiel_intervention_suivre(
                &dir,
                i.id,
                SuiviSaisie {
                    etat: "resolue".into(),
                    version: i.version,
                    note: None
                }
            )
            .await
            .is_err(),
        "version périmée"
    );
    assert!(c
        .ent
        .materiel_intervention_suivre(
            &dir,
            fuite.id,
            SuiviSaisie {
                etat: "refusee".into(),
                version: fuite.version,
                note: None
            }
        )
        .await
        .is_err());
    let fin = c
        .ent
        .materiel_intervention_suivre(
            &dir,
            i.id,
            SuiviSaisie {
                etat: "resolue".into(),
                version: en.version,
                note: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(fin.etat, "resolue");
    assert!(c
        .ent
        .materiel_intervention_suivre(
            &dir,
            i.id,
            SuiviSaisie {
                etat: "ouverte".into(),
                version: fin.version,
                note: None
            }
        )
        .await
        .is_err());
    // Une fois résolue, le bien peut être signalé de nouveau.
    assert!(c
        .ent
        .materiel_intervention_ouvrir(&prof, saisie(Some(b.id), None))
        .await
        .is_ok());
}

#[tokio::test]
async fn recherche_d_emprunteurs() {
    let Some(c) = cadre().await else { return };
    let dir = c.a(c.dir, Role::Direction);
    let prof = c.a(c.prof, Role::Prof);
    let nom: String = sqlx::query_scalar("SELECT nom FROM ent_eleve WHERE id = $1")
        .bind(c.eleves[0])
        .fetch_one(c.ent.pool_verif())
        .await
        .unwrap();
    // Réservé à la gestion ; deux caractères au moins.
    assert!(c.ent.materiel_emprunteurs(&prof, &nom).await.is_err());
    assert!(c.ent.materiel_emprunteurs(&dir, "a").await.is_err());
    let r = c.ent.materiel_emprunteurs(&dir, &nom).await.unwrap();
    assert!(r.iter().any(|e| e.genre == "eleve" && e.id == c.eleves[0]));
    // Les caractères joker ne ratissent pas tout.
    assert!(c
        .ent
        .materiel_emprunteurs(&dir, "%%")
        .await
        .unwrap()
        .is_empty());
}

/// Un protégé caché au secrétariat n'est ni proposé comme emprunteur ni prêtable par identifiant.
#[tokio::test]
async fn emprunteur_protege_cache_au_secretariat() {
    let Some(c) = cadre().await else { return };
    let dir = c.a(c.dir, Role::Direction);
    let sec = c.a(c.sec, Role::Administratif);
    let b = c
        .ent
        .materiel_bien_creer(&dir, bien("PROT-1"))
        .await
        .unwrap();
    let nom = |id: uuid::Uuid| {
        sqlx::query_scalar::<_, String>("SELECT nom FROM ent_eleve WHERE id = $1")
            .bind(id)
            .fetch_one(c.ent.pool_verif())
    };
    let (cache, ouvert) = (c.eleves[0], c.eleves[1]);
    let (nom_cache, nom_ouvert) = (nom(cache).await.unwrap(), nom(ouvert).await.unwrap());
    sqlx::query(
        "INSERT INTO ent_eleve_confidentialite (id, etablissement_id, eleve_id, motif_scelle, du)
         VALUES ($1, $2, $3, 'enc:v1:x', '2026-01-01')",
    )
    .bind(uuid::Uuid::new_v4())
    .bind(c.etab)
    .bind(cache)
    .execute(c.ent.pool_verif())
    .await
    .unwrap();

    let r = c.ent.materiel_emprunteurs(&sec, &nom_cache).await.unwrap();
    assert!(r.iter().all(|e| e.id != cache));
    let r = c.ent.materiel_emprunteurs(&dir, &nom_cache).await.unwrap();
    assert!(r.iter().any(|e| e.id == cache));
    let r = c.ent.materiel_emprunteurs(&sec, &nom_ouvert).await.unwrap();
    assert!(r.iter().any(|e| e.id == ouvert));

    let jour = c.ent.jour_etablissement(c.etab).await.unwrap();
    let pret = |eleve| PretSaisie {
        bien_id: b.id,
        eleve_id: Some(eleve),
        user_id: None,
        classe_id: None,
        responsable_user_id: None,
        retour_prevu: jour + Duration::days(7),
        etat_depart: None,
    };
    assert!(c.ent.materiel_preter(&sec, pret(cache)).await.is_err());
    assert!(c.ent.materiel_preter(&sec, pret(ouvert)).await.is_ok());
}

/// « Mon matériel » (RSM-136) : le responsable lié et l'élève voient le prêt et sa date de retour, personne d'autre.
#[tokio::test]
async fn une_demande_resolue_se_rouvre_par_son_demandeur() {
    let Some(c) = cadre().await else { return };
    let dir = c.a(c.dir, Role::Direction);
    let prof = c.a(c.prof, Role::Prof);
    let saisie = InterventionSaisie {
        bien_id: None,
        lieu_libelle: Some("Salle 12".into()),
        nature: "panne".into(),
        urgence: None,
        description: "Le projecteur ne s'allume plus.".into(),
    };
    let d = c
        .ent
        .materiel_intervention_ouvrir(&prof, saisie)
        .await
        .unwrap();
    assert!(
        c.ent
            .materiel_intervention_rouvrir(&prof, d.id)
            .await
            .is_err(),
        "pas encore résolue"
    );
    let suivi = |etat: &str, version| SuiviSaisie {
        etat: etat.into(),
        version,
        note: None,
    };
    let d = c
        .ent
        .materiel_intervention_suivre(&dir, d.id, suivi("en_cours", d.version))
        .await
        .unwrap();
    let d = c
        .ent
        .materiel_intervention_suivre(&dir, d.id, suivi("resolue", d.version))
        .await
        .unwrap();
    let r = c
        .ent
        .materiel_intervention_rouvrir(&prof, d.id)
        .await
        .unwrap();
    assert_eq!((r.etat.as_str(), r.version), ("ouverte", d.version + 1));
    assert!(
        c.ent
            .materiel_intervention_rouvrir(&prof, d.id)
            .await
            .is_err(),
        "déjà ouverte"
    );
}

#[tokio::test]
async fn mon_materiel_de_l_eleve_et_de_sa_famille() {
    let Some(c) = cadre().await else { return };
    let dir = c.a(c.dir, Role::Direction);
    let b = c
        .ent
        .materiel_bien_creer(&dir, bien("TAB-MM1"))
        .await
        .unwrap();
    let jour = c.ent.jour_etablissement(c.etab).await.unwrap();
    let pret = PretSaisie {
        bien_id: b.id,
        eleve_id: Some(c.eleves[0]),
        user_id: None,
        classe_id: None,
        responsable_user_id: None,
        retour_prevu: jour + Duration::days(7),
        etat_depart: None,
    };
    c.ent.materiel_preter(&dir, pret).await.unwrap();
    let famille = c
        .ent
        .materiel_mon_materiel_for_user(c.etab, c.parent, "parent")
        .await
        .unwrap();
    assert_eq!(famille.len(), 1);
    assert_eq!(
        (famille[0].retour_prevu, famille[0].en_retard),
        (jour + Duration::days(7), false)
    );
    assert!(famille[0].enfant.is_some());
    assert!(c
        .ent
        .materiel_mon_materiel_for_user(c.etab, c.prof, "prof")
        .await
        .unwrap()
        .is_empty());
    let eleve = crate::tests_voyages_v0a::compte(&c.ent, c.etab, "eleve").await;
    assert!(
        c.ent
            .materiel_mon_materiel_for_user(c.etab, eleve, "eleve")
            .await
            .unwrap()
            .is_empty(),
        "compte non rattaché"
    );
    sqlx::query(
        "INSERT INTO ent_eleve_compte (etablissement_id, eleve_id, user_id) VALUES ($1, $2, $3)",
    )
    .bind(c.etab)
    .bind(c.eleves[0])
    .bind(eleve)
    .execute(c.ent.pool_verif())
    .await
    .unwrap();
    let mien = c
        .ent
        .materiel_mon_materiel_for_user(c.etab, eleve, "eleve")
        .await
        .unwrap();
    assert_eq!(mien.len(), 1);
    assert!(mien[0].enfant.is_none());

    // RSM-133 : rien tant que le retour n'est pas dépassé ; un rappel à l'élève et à sa famille le lendemain,
    // une seule fois par palier ; aucun si l'établissement les a coupés.
    let rappels = || async {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND kind = $2",
        )
        .bind(c.etab)
        .bind(crate::materiel_retards::KIND_RETARD)
        .fetch_one(c.ent.pool_verif())
        .await
        .unwrap()
    };
    // Un mercredi lointain, hors vacances du labo.
    let mercredi = chrono::NaiveDate::from_ymd_opt(2031, 3, 12).unwrap();
    c.ent
        .materiel_rappels_retard_au(c.etab, jour)
        .await
        .unwrap();
    assert_eq!(rappels().await, 0);
    let mut reglage = c.ent.materiel_astreinte_reglages(&dir).await.unwrap();
    reglage.rappels_retard = false;
    c.ent
        .materiel_astreinte_reglages_definir(&dir, reglage.clone())
        .await
        .unwrap();
    c.ent
        .materiel_rappels_retard_au(c.etab, mercredi)
        .await
        .unwrap();
    assert_eq!(rappels().await, 0, "rappels coupés");
    reglage.rappels_retard = true;
    c.ent
        .materiel_astreinte_reglages_definir(&dir, reglage)
        .await
        .unwrap();
    c.ent
        .materiel_rappels_retard_au(c.etab, mercredi)
        .await
        .unwrap();
    let une_fois = rappels().await;
    assert!(une_fois >= 2, "élève et famille : {une_fois}");
    c.ent
        .materiel_rappels_retard_au(c.etab, mercredi)
        .await
        .unwrap();
    assert_eq!(rappels().await, une_fois);
}

/// Une demande se confie à un agent, qui note temps et coût ; la transmission reste au gestionnaire ; la fiche d'un
/// bien porte salle, garantie et valeur.
#[tokio::test]
async fn traiter_une_demande_et_tenir_la_fiche_d_un_bien() {
    let Some((ent, cast)) = crate::tests_evaluations::labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let dir = crate::ref_commun::Acteur {
        etablissement_id: etab,
        user_id: cast.direction.user_id,
        role: "direction",
    };
    let prof = crate::ref_commun::Acteur {
        etablissement_id: etab,
        user_id: cast.prof.user_id,
        role: "prof",
    };
    let saisie = crate::materiel_m1::InterventionSaisie {
        bien_id: None,
        lieu_libelle: Some("Salle 12".into()),
        nature: "panne".into(),
        urgence: Some("haute".into()),
        description: "Radiateur froid".into(),
    };
    let d = ent
        .materiel_intervention_ouvrir(&dir, saisie)
        .await
        .unwrap();
    assert!(ent
        .materiel_traitements(&prof)
        .await
        .unwrap()
        .iter()
        .all(|x| x.id != d.id));
    let mut s = ent_types::materiel_suivi::TraitementSaisieDto {
        affecte_user_id: Some(cast.prof.user_id),
        transmise_a: "Collectivité".into(),
        ..Default::default()
    };
    ent.materiel_traiter(&dir, d.id, s.clone()).await.unwrap();
    s.affecte_user_id = None;
    s.transmise_a = String::new();
    s.temps_minutes = Some(20);
    s.attente_motif = "purgeur".into();
    ent.materiel_traiter(&prof, d.id, s).await.unwrap();
    let vue = ent
        .materiel_traitements(&prof)
        .await
        .unwrap()
        .into_iter()
        .find(|x| x.id == d.id)
        .unwrap();
    assert_eq!(
        (
            vue.affecte_user_id,
            vue.transmise_a.as_deref(),
            vue.temps_minutes
        ),
        (Some(cast.prof.user_id), Some("Collectivité"), Some(20))
    );
    assert!(ent.materiel_fiches(&prof).await.is_err());
    let etiquette = format!("F-{}", uuid::Uuid::new_v4().simple());
    let bien = ent
        .materiel_bien_creer(
            &dir,
            crate::materiel_m1::BienSaisie {
                etiquette,
                categorie: "audiovisuel".into(),
                libelle: "Vidéoprojecteur".into(),
                numero_serie: None,
                acquis_le: None,
                lieu_libelle: None,
            },
        )
        .await
        .unwrap();
    let f = ent_types::materiel_suivi::FicheBienDto {
        salle_id: None,
        garantie_fin: None,
        valeur_centimes: Some(95_000),
    };
    ent.materiel_bien_fiche(&dir, bien.id, f).await.unwrap();
    assert!(ent
        .materiel_fiches(&dir)
        .await
        .unwrap()
        .iter()
        .any(|x| x.id == bien.id && x.valeur_centimes == Some(95_000)));
}

/// Le stock ne descend pas sous zéro ; un état des lieux se constate par une autre personne, une seule fois.
#[tokio::test]
async fn stock_et_etat_des_lieux() {
    let Some((ent, cast)) = crate::tests_evaluations::labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let dir = crate::ref_commun::Acteur {
        etablissement_id: etab,
        user_id: cast.direction.user_id,
        role: "direction",
    };
    let prof = crate::ref_commun::Acteur {
        etablissement_id: etab,
        user_id: cast.prof.user_id,
        role: "prof",
    };
    let saisie = ent_types::materiel_suivi::StockSaisieDto {
        libelle: "Ampoules".into(),
        lieu: String::new(),
        quantite: 3,
        seuil: 2,
    };
    assert!(ent
        .materiel_stock_creer(&prof, saisie.clone())
        .await
        .is_err());
    let id = ent.materiel_stock_creer(&dir, saisie).await.unwrap();
    let m = |delta| ent_types::materiel_suivi::MouvementStockDto {
        delta,
        motif: String::new(),
    };
    assert!(ent.materiel_stock_mouvement(&dir, id, m(-4)).await.is_err());
    ent.materiel_stock_mouvement(&dir, id, m(-2)).await.unwrap();
    assert_eq!(
        ent.materiel_stocks(&dir)
            .await
            .unwrap()
            .into_iter()
            .find(|s| s.id == id)
            .unwrap()
            .quantite,
        1
    );
    let e = ent_types::materiel_suivi::EtatLieuxSaisieDto {
        lieu: "Chambre 12".into(),
        moment: "entree".into(),
        observations: "Lit et bureau en bon état".into(),
    };
    let etat = ent.materiel_etat_lieux_creer(&prof, e).await.unwrap();
    assert!(ent
        .materiel_etat_lieux_contresigner(&prof, etat)
        .await
        .is_err());
    ent.materiel_etat_lieux_contresigner(&dir, etat)
        .await
        .unwrap();
    assert!(ent
        .materiel_etat_lieux_contresigner(&dir, etat)
        .await
        .is_err());
    assert!(ent
        .materiel_etats_lieux(&prof)
        .await
        .unwrap()
        .iter()
        .any(|x| x.id == etat && x.contre_signe_par.is_some() && !x.a_contresigner));
}
