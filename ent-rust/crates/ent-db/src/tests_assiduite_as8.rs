//! Socle 12, lot AS8 (dispenses de présence, demandes de dispense). Réf. : `12_ASSIDUITE.md` §12, §17.7 ; RA-27, R-AS4, DA-16,
//! CA-21, CA-22. Sans `ENT_DATABASE_URL` : ignorés par absence de base (le test échoue en CI, qui fournit Postgres).

use super::*;
use crate::assiduite_as8::{DecisionDispense, DemandeDispense, PoserDispense, TerminerDispense};
use chrono::{Duration, NaiveDate, NaiveTime};
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    Some(
        crate::tests_rls_stricte::labo_selon_mode(&url, |e| {
            e.install_brain_p0();
        })
        .await,
    )
}

fn t(h: u32, m: u32) -> NaiveTime {
    NaiveTime::from_hms_opt(h, m, 0).unwrap()
}

/// Appel ouvert d'un créneau de 4B dont la matière a un identifiant ; rend (appel, créneau, matière).
async fn appel_avec_matiere(ent: &PgEnt, cast: &LaboCast, jour: NaiveDate) -> (Uuid, Uuid, Uuid) {
    let etab = cast.etablissement_id;
    let creneau = ent
        .seed_creneau_du_jour(
            etab,
            "4B",
            "EPS",
            cast.prof.user_id,
            jour,
            t(8, 0),
            t(9, 0),
            None,
        )
        .await
        .expect("créneau")
        .id;
    let matiere = Uuid::new_v4();
    sqlx::query(
        "UPDATE ent_edt_creneau SET matiere_id = $3 WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(creneau)
    .bind(matiere)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let appel = ent
        .ouvrir_appel(etab, creneau, jour, cast.prof.user_id, "prof")
        .await
        .expect("ouvrir")
        .0
        .id;
    (appel, creneau, matiere)
}

fn pose(
    eleve: Uuid,
    portee: &str,
    debut: NaiveDate,
    fin: NaiveDate,
    requise: bool,
) -> PoserDispense {
    PoserDispense {
        eleve_id: eleve,
        portee: portee.into(),
        matiere_id: None,
        cours_id: None,
        seance_id: None,
        debut,
        fin,
        presence_requise: requise,
        intitule: Some("Piscine du jeudi".into()),
    }
}

#[tokio::test]
async fn as8_dispense_de_presence_et_appel() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (prof, cpe) = (cast.prof.user_id, cast.cpe.user_id);
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let (appel, creneau, matiere) = appel_avec_matiere(&ent, &cast, jour).await;
    let lu = ent.appel_v2_lu(etab, appel, prof, "prof").await.unwrap();
    let (a, b) = (lu.lignes[0].eleve_id, lu.lignes[1].eleve_id);
    let etat = |l: &crate::assiduite_as2::AppelV2, e: Uuid| {
        l.lignes.iter().find(|x| x.eleve_id == e).unwrap().clone()
    };

    // Droits : la famille ne pose pas (DA-16) ; un professeur ne pose pas à la matière (seulement sa séance).
    let mut p = pose(a, "matiere", jour, jour, false);
    p.matiere_id = Some(matiere);
    assert!(ent
        .dispense_poser_for_actor(etab, cast.parent_lea.user_id, "parent", p.clone())
        .await
        .is_err());
    assert!(matches!(
        ent.dispense_poser_for_actor(etab, prof, "prof", p.clone())
            .await,
        Err(EntDbError::Forbidden)
    ));

    // Contrôles : jamais rétroactive, jamais au-delà de l'année, portée cohérente, libellé borné.
    let mut hier = p.clone();
    hier.debut = jour - Duration::days(1);
    assert!(matches!(
        ent.dispense_poser_for_actor(etab, cpe, "cpe", hier).await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    let mut longue = p.clone();
    longue.fin = jour + Duration::days(400);
    assert!(ent
        .dispense_poser_for_actor(etab, cpe, "cpe", longue)
        .await
        .is_err());
    let mut double = p.clone();
    double.cours_id = Some(creneau);
    assert!(matches!(
        ent.dispense_poser_for_actor(etab, cpe, "cpe", double).await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    let mut inconnue = p.clone();
    inconnue.matiere_id = Some(Uuid::new_v4());
    assert!(ent
        .dispense_poser_for_actor(etab, cpe, "cpe", inconnue)
        .await
        .is_err());
    let mut bavard = p.clone();
    bavard.intitule = Some("x".repeat(81));
    assert!(matches!(
        ent.dispense_poser_for_actor(etab, cpe, "cpe", bavard).await,
        Err(EntDbError::SaisieInvalide(_))
    ));

    // CA-22 : dispense de présence sur la matière, sans présence requise : « attendu ailleurs (dispensé) », jamais absent.
    let d = ent
        .dispense_poser_for_actor(etab, cpe, "cpe", p.clone())
        .await
        .unwrap();
    assert_eq!(
        (d.portee.as_str(), d.etat.as_str(), d.presence_requise),
        ("matiere", "active", false)
    );
    assert_eq!(d.cible.as_deref(), Some("EPS"));
    let ligne = etat(
        &ent.appel_v2_lu(etab, appel, prof, "prof").await.unwrap(),
        a,
    );
    assert_eq!(
        (ligne.etat.as_str(), ligne.libelle_court.as_deref()),
        ("attendu_ailleurs", Some("dispensé"))
    );
    assert!(
        matches!(
            ent.dispense_poser_for_actor(etab, cpe, "cpe", p.clone())
                .await,
            Err(EntDbError::ConflitDossier(_))
        ),
        "doublon refusé"
    );

    // La vie scolaire la liste ; la famille voit celle de son enfant ; l'autre famille ne voit rien.
    assert!(ent
        .dispenses_for_actor(etab, cpe, "cpe", Some(a), true)
        .await
        .unwrap()
        .iter()
        .any(|x| x.id == d.id));
    assert!(matches!(
        ent.dispenses_for_actor(etab, prof, "prof", None, true)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(ent
        .dispenses_famille_for_actor(etab, cast.parent_tom.user_id, "parent", a)
        .await
        .is_err());

    // Raccourcir à partir d'aujourd'hui avant le début → annulée ; l'appel redevient normal, l'historique garde la trace.
    let fin = ent
        .dispense_terminer_for_actor(
            etab,
            cpe,
            "cpe",
            d.id,
            TerminerDispense { a_partir_du: None },
        )
        .await
        .unwrap();
    assert_eq!(fin.etat, "annulee");
    assert!(matches!(
        ent.dispense_terminer_for_actor(
            etab,
            cpe,
            "cpe",
            d.id,
            TerminerDispense { a_partir_du: None }
        )
        .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    assert_eq!(
        etat(
            &ent.appel_v2_lu(etab, appel, prof, "prof").await.unwrap(),
            a
        )
        .etat,
        "present"
    );
    let versions: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_asd_dispense_version WHERE etablissement_id = $1 AND dispense_id = $2")
        .bind(etab)
        .bind(d.id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(versions, 2, "posée puis annulée");

    // CA-21 / AS-162 : dispense ponctuelle de sa séance par le professeur, présence requise : « présent, dispensé de pratique ».
    let mut s = pose(b, "seance", jour, jour, true);
    s.seance_id = Some(appel);
    let autre = cast.profs[1].user_id;
    assert!(
        ent.dispense_poser_for_actor(etab, autre, "prof", s.clone())
            .await
            .is_err(),
        "pas la main sur cet appel"
    );
    let ds = ent
        .dispense_poser_for_actor(etab, prof, "prof", s.clone())
        .await
        .unwrap();
    assert_eq!(ds.portee, "seance");
    let ligne = etat(
        &ent.appel_v2_lu(etab, appel, prof, "prof").await.unwrap(),
        b,
    );
    assert_eq!(
        (ligne.etat.as_str(), ligne.libelle_court.as_deref()),
        ("present_dispense", Some("dispensé de pratique"))
    );
    // Un élève attendu mais dispensé de pratique qui manque reste une absence ordinaire.
    ent.pointer_ligne_v2(
        etab,
        appel,
        b,
        prof,
        "prof",
        SaisieLigne {
            etat: "absent".into(),
            minutes: None,
            lieu_code: None,
        },
        "web",
    )
    .await
    .unwrap();
    assert_eq!(
        etat(
            &ent.appel_v2_lu(etab, appel, prof, "prof").await.unwrap(),
            b
        )
        .etat,
        "absent"
    );
    let _ = (creneau, ());
}

#[tokio::test]
async fn as8_demande_de_dispense_par_la_famille() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (prof, cpe) = (cast.prof.user_id, cast.cpe.user_id);
    let (parent, parent_autre) = (cast.parent_lea.user_id, cast.parent_tom.user_id);
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let (appel, _creneau, matiere) = appel_avec_matiere(&ent, &cast, jour).await;
    let lea = cast.eleve_lea_id;
    let demande = DemandeDispense {
        eleve_id: lea,
        portee: "matiere".into(),
        matiere_id: Some(matiere),
        cours_id: None,
        debut: jour,
        fin: jour,
        intitule: Some("Piscine".into()),
    };

    // Seul le responsable habilité de cet élève demande ; la période est à venir.
    assert!(ent
        .dispense_demander_for_actor(etab, parent_autre, "parent", demande.clone())
        .await
        .is_err());
    assert!(ent
        .dispense_demander_for_actor(etab, prof, "prof", demande.clone())
        .await
        .is_err());
    let mut passee = demande.clone();
    passee.debut = jour - Duration::days(2);
    assert!(matches!(
        ent.dispense_demander_for_actor(etab, parent, "parent", passee)
            .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    let v = ent
        .dispense_demander_for_actor(etab, parent, "parent", demande.clone())
        .await
        .unwrap();
    assert_eq!(v.etat, "en_attente");
    assert!(matches!(
        ent.dispense_demander_for_actor(etab, parent, "parent", demande.clone())
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));

    // La demande n'est pas une dispense : l'appel n'en tient pas compte tant que la vie scolaire n'a pas décidé.
    assert!(ent
        .dispenses_famille_for_actor(etab, parent, "parent", lea)
        .await
        .unwrap()
        .is_empty());
    let avant = ent.appel_v2_lu(etab, appel, prof, "prof").await.unwrap();
    assert_ne!(
        avant
            .lignes
            .iter()
            .find(|l| l.eleve_id == lea)
            .map(|l| l.etat.as_str()),
        Some("attendu_ailleurs")
    );

    // File de la vie scolaire ; ni le professeur ni l'autre famille.
    assert!(ent
        .demandes_dispense_for_actor(etab, cpe, "cpe", None)
        .await
        .unwrap()
        .iter()
        .any(|x| x.id == v.id));
    assert!(ent
        .demandes_dispense_for_actor(etab, prof, "prof", None)
        .await
        .is_err());
    assert!(ent
        .demandes_dispense_for_actor(etab, parent_autre, "parent", Some(lea))
        .await
        .is_err());
    assert_eq!(
        ent.demandes_dispense_for_actor(etab, parent, "parent", Some(lea))
            .await
            .unwrap()
            .len(),
        1
    );

    // Décision : la présence requise est obligatoire ; un refus porte un code ; le professeur ne décide pas.
    let sans = DecisionDispense {
        decision: "accordee".into(),
        presence_requise: None,
        decision_code: None,
    };
    assert!(matches!(
        ent.dispense_decider_for_actor(etab, cpe, "cpe", v.id, sans)
            .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    let accord = DecisionDispense {
        decision: "accordee".into(),
        presence_requise: Some(false),
        decision_code: None,
    };
    assert!(matches!(
        ent.dispense_decider_for_actor(etab, prof, "prof", v.id, accord.clone())
            .await,
        Err(EntDbError::Forbidden)
    ));
    let decidee = ent
        .dispense_decider_for_actor(etab, cpe, "cpe", v.id, accord.clone())
        .await
        .unwrap();
    assert_eq!(decidee.etat, "accordee");
    assert!(decidee.dispense_id.is_some());
    assert!(
        matches!(
            ent.dispense_decider_for_actor(etab, cpe, "cpe", v.id, accord)
                .await,
            Err(EntDbError::ConflitDossier(_))
        ),
        "une seule décision"
    );

    // La dispense existe (origine demande), la famille la voit, l'appel ouvert du jour est rafraîchi.
    let vues = ent
        .dispenses_famille_for_actor(etab, parent, "parent", lea)
        .await
        .unwrap();
    assert!(vues.iter().any(|x| Some(x.id) == decidee.dispense_id
        && x.origine == "demande"
        && !x.presence_requise));
    let apres = ent.appel_v2_lu(etab, appel, prof, "prof").await.unwrap();
    assert_eq!(
        apres
            .lignes
            .iter()
            .find(|l| l.eleve_id == lea)
            .unwrap()
            .etat,
        "attendu_ailleurs"
    );

    // Un refus d'une autre demande (autre période) : code obligatoire, aucune dispense.
    let mut demain = demande.clone();
    demain.debut = jour + Duration::days(1);
    demain.fin = jour + Duration::days(1);
    if let Ok(v2) = ent
        .dispense_demander_for_actor(etab, parent, "parent", demain)
        .await
    {
        let sans_code = DecisionDispense {
            decision: "refusee".into(),
            presence_requise: None,
            decision_code: None,
        };
        assert!(matches!(
            ent.dispense_decider_for_actor(etab, cpe, "cpe", v2.id, sans_code)
                .await,
            Err(EntDbError::SaisieInvalide(_))
        ));
        let refus = DecisionDispense {
            decision: "refusee".into(),
            presence_requise: None,
            decision_code: Some("refusee_autre".into()),
        };
        let r = ent
            .dispense_decider_for_actor(etab, cpe, "cpe", v2.id, refus)
            .await
            .unwrap();
        assert_eq!((r.etat.as_str(), r.dispense_id), ("refusee", None));
    }
}

/// VS31 : l'ancienne pose directe (`POST /eleves/{id}/dispenses-vs`) rend la dispense active aussitôt : ni un parent, même
/// habilité, ni un élève ne la pose. Ils passent par une demande, décidée par l'établissement ; la vie scolaire pose toujours.
#[tokio::test]
async fn vs31_ni_parent_ni_eleve_ne_posent_une_dispense_active() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let eleve = cast
        .eleves
        .iter()
        .find(|e| e.compte.is_some())
        .expect("un élève avec compte au labo");
    let compte = eleve.compte.as_ref().unwrap().user_id;
    let commande = |acteur: Uuid| domain_eleve::PoserDispenseVs {
        etablissement_id: etab,
        eleve_id: eleve.id,
        motif: "eps".into(),
        debut: jour + Duration::days(40),
        fin: jour + Duration::days(41),
        commentaire: "VS31".into(),
        actor_user_id: acteur,
    };
    for (role, acteur) in [("parent", eleve.parent.user_id), ("eleve", compte)] {
        assert!(
            matches!(
                ent.poser_dispense_vs_for_actor(role, commande(acteur))
                    .await,
                Err(EntDbError::Forbidden)
            ),
            "{role} pose une dispense active sans décision"
        );
    }
    ent.poser_dispense_vs_for_actor("cpe", commande(cast.cpe.user_id))
        .await
        .expect("la vie scolaire pose");
    let posees: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_dispense_vs WHERE etablissement_id = $1 AND eleve_id = $2 AND commentaire = 'VS31'",
    )
    .bind(etab)
    .bind(eleve.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(posees, 1, "seule celle de la vie scolaire existe");
}
