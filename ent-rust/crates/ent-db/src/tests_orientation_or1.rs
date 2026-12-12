//! Socle 37, lot OR1 : paramètres, calendrier daté, types d'activités, référentiel de la fiche Avenir, catalogue des formations.
//! Tests d'attaque et de parcours contre la base locale de test (feature `labo`). Sans `ENT_DATABASE_URL`, scénarios ignorés.

use super::*;
use crate::orientation_or1::*;
use crate::tests_evaluations::labo;
use chrono::NaiveDate;
use uuid::Uuid;

fn d(a: i32, m: u32, j: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(a, m, j).unwrap()
}

/// Une année scolaire propre à la passe (libellé unique : la base de test est partagée).
async fn annee(ent: &PgEnt, etab: Uuid, debut: i32) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_annee_scolaire (id, etablissement_id, libelle, date_debut, date_fin, courante) VALUES ($1, $2, $3, $4, $5, false)")
        .bind(id)
        .bind(etab)
        .bind(format!("OR1 {id}"))
        .bind(d(debut, 9, 1))
        .bind(d(debut + 1, 7, 5))
        .execute(ent.pool_verif())
        .await
        .unwrap();
    id
}

fn poser(le: NaiveDate) -> PoserDateCalendrier {
    PoserDateCalendrier {
        le,
        heure: None,
        source: "BO n° 48 du 18 décembre 2025".into(),
        a_verifier: false,
    }
}

#[tokio::test]
async fn droits_seuls_la_direction_et_le_secretariat_entrent() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let a = annee(&ent, etab, 2040).await;
    for (qui, role) in [
        (cast.prof.user_id, "prof"),
        (cast.parent_lea.user_id, "parent"),
        (cast.compta.user_id, "compta"),
    ] {
        assert!(
            matches!(
                ent.orientation_calendrier_for_actor(etab, qui, role, a)
                    .await,
                Err(EntDbError::Forbidden)
            ),
            "{role}"
        );
        assert!(
            matches!(
                ent.orientation_types_for_actor(etab, qui, role, false)
                    .await,
                Err(EntDbError::Forbidden)
            ),
            "{role}"
        );
        assert!(
            matches!(
                ent.orientation_formations_for_actor(etab, qui, role, FiltreFormations::default())
                    .await,
                Err(EntDbError::Forbidden)
            ),
            "{role}"
        );
    }
    // Le secrétariat tient le catalogue et le calendrier, pas les paramètres ni les types.
    let adm = (cast.administratif.user_id, "administratif");
    assert!(ent
        .orientation_calendrier_for_actor(etab, adm.0, adm.1, a)
        .await
        .is_ok());
    assert!(matches!(
        ent.orientation_types_preregler_for_actor(etab, adm.0, adm.1)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let p = ModifierParametreAnnee {
        demi_journees_prevues_defaut: 4,
        date_controle_sans_solution: None,
        date_cloture_suivi: None,
        version: 0,
    };
    assert!(matches!(
        ent.orientation_parametre_modifier_for_actor(etab, adm.0, adm.1, a, p)
            .await,
        Err(EntDbError::Forbidden)
    ));
}

#[tokio::test]
async fn parametres_version_et_mode_doublon() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let a = annee(&ent, etab, 2041).await;
    let v0 = ent
        .orientation_parametre_for_actor(etab, dir, "direction", a)
        .await
        .unwrap();
    assert!(!v0.existe);
    assert_eq!(
        (
            v0.demi_journees_prevues_defaut,
            v0.mode_campagne.as_str(),
            v0.version
        ),
        (4, "doublon", 0)
    );
    let cmd = |n, v| ModifierParametreAnnee {
        demi_journees_prevues_defaut: n,
        date_controle_sans_solution: Some(d(2042, 7, 1)),
        date_cloture_suivi: Some(d(2042, 9, 1)),
        version: v,
    };
    for mauvais in [cmd(41, 0), cmd(-1, 0)] {
        assert!(matches!(
            ent.orientation_parametre_modifier_for_actor(etab, dir, "direction", a, mauvais)
                .await,
            Err(EntDbError::Refus(RefusMetier::Invalide, _))
        ));
    }
    let inverse = ModifierParametreAnnee {
        date_cloture_suivi: Some(d(2042, 6, 1)),
        ..cmd(4, 0)
    };
    assert!(matches!(
        ent.orientation_parametre_modifier_for_actor(etab, dir, "direction", a, inverse)
            .await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    let v1 = ent
        .orientation_parametre_modifier_for_actor(etab, dir, "direction", a, cmd(6, 0))
        .await
        .unwrap();
    assert_eq!(
        (v1.existe, v1.demi_journees_prevues_defaut, v1.version),
        (true, 6, 2)
    );
    // Version périmée refusée.
    assert!(matches!(
        ent.orientation_parametre_modifier_for_actor(etab, dir, "direction", a, cmd(5, 0))
            .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    // Année d'un autre établissement ou inconnue : introuvable.
    assert!(ent
        .orientation_parametre_for_actor(etab, dir, "direction", Uuid::new_v4())
        .await
        .is_err());
    // Mode réel : confirmation obligatoire, décision tracée.
    let sans = DecisionModeCampagne {
        mode: "reel".into(),
        version: v1.version,
        confirme: false,
    };
    assert!(matches!(
        ent.orientation_mode_decider_for_actor(etab, dir, "direction", a, sans)
            .await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    let reel = DecisionModeCampagne {
        mode: "reel".into(),
        version: v1.version,
        confirme: true,
    };
    let v2 = ent
        .orientation_mode_decider_for_actor(etab, dir, "direction", a, reel)
        .await
        .unwrap();
    assert_eq!(v2.mode_campagne, "reel");
    assert!(v2.mode_decide_le.is_some());
    let inconnu = DecisionModeCampagne {
        mode: "autre".into(),
        version: v2.version,
        confirme: true,
    };
    assert!(matches!(
        ent.orientation_mode_decider_for_actor(etab, dir, "direction", a, inconnu)
            .await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
}

#[tokio::test]
async fn calendrier_source_ordonne_et_repris_a_verifier() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let a = annee(&ent, etab, 2043).await;
    let vide = ent
        .orientation_calendrier_for_actor(etab, dir, "direction", a)
        .await
        .unwrap();
    assert_eq!(vide.len(), 18);
    assert!(vide.iter().all(|x| x.le.is_none() && x.a_verifier));
    let fin = ent
        .orientation_calendrier_poser_for_actor(
            etab,
            dir,
            "direction",
            a,
            "affelnet_famille_fin",
            poser(d(2044, 5, 26)),
        )
        .await
        .unwrap();
    assert_eq!(fin.iter().filter(|x| x.le.is_some()).count(), 1);
    // Une date sans source, hors année, inconnue ou hors d'ordre est refusée.
    let sans_source = PoserDateCalendrier {
        source: "  ".into(),
        ..poser(d(2044, 5, 4))
    };
    assert!(matches!(
        ent.orientation_calendrier_poser_for_actor(
            etab,
            dir,
            "direction",
            a,
            "affelnet_famille_debut",
            sans_source
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    assert!(matches!(
        ent.orientation_calendrier_poser_for_actor(
            etab,
            dir,
            "direction",
            a,
            "affelnet_famille_debut",
            poser(d(2060, 5, 4))
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    assert!(matches!(
        ent.orientation_calendrier_poser_for_actor(
            etab,
            dir,
            "direction",
            a,
            "nimporte_quoi",
            poser(d(2044, 5, 4))
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    assert!(matches!(
        ent.orientation_calendrier_poser_for_actor(
            etab,
            dir,
            "direction",
            a,
            "affelnet_famille_debut",
            poser(d(2044, 5, 27))
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    ent.orientation_calendrier_poser_for_actor(
        etab,
        dir,
        "direction",
        a,
        "affelnet_famille_debut",
        poser(d(2044, 5, 4)),
    )
    .await
    .unwrap();
    // Remplacer une date est permis ; la lecture suit.
    let v = ent
        .orientation_calendrier_poser_for_actor(
            etab,
            dir,
            "direction",
            a,
            "affelnet_famille_debut",
            poser(d(2044, 5, 5)),
        )
        .await
        .unwrap();
    let ligne = v
        .iter()
        .find(|x| x.nature == "affelnet_famille_debut")
        .unwrap();
    assert_eq!((ligne.le, ligne.a_verifier), (Some(d(2044, 5, 5)), false));
    // Reprise : décalage d'un an, « à vérifier », rien d'écrasé.
    let b = annee(&ent, etab, 2044).await;
    ent.orientation_calendrier_poser_for_actor(
        etab,
        dir,
        "direction",
        b,
        "affelnet_famille_debut",
        poser(d(2045, 5, 9)),
    )
    .await
    .unwrap();
    let r = ent
        .orientation_calendrier_reprendre_for_actor(
            etab,
            dir,
            "direction",
            b,
            ReprendreAnnee { depuis_annee_id: a },
        )
        .await
        .unwrap();
    let deb = r
        .iter()
        .find(|x| x.nature == "affelnet_famille_debut")
        .unwrap();
    assert_eq!(
        deb.le,
        Some(d(2045, 5, 9)),
        "la date déjà posée n'est pas écrasée"
    );
    let fi = r
        .iter()
        .find(|x| x.nature == "affelnet_famille_fin")
        .unwrap();
    assert_eq!(fi.le, Some(d(2045, 5, 26)));
    assert!(fi.a_verifier && fi.source.as_deref().unwrap().starts_with("Reprise"));
    assert!(matches!(
        ent.orientation_calendrier_reprendre_for_actor(
            etab,
            dir,
            "direction",
            b,
            ReprendreAnnee { depuis_annee_id: b }
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    // Retrait.
    let v = ent
        .orientation_calendrier_retirer_for_actor(etab, dir, "direction", a, "affelnet_famille_fin")
        .await
        .unwrap();
    assert_eq!(v.iter().filter(|x| x.le.is_some()).count(), 1);
}

#[tokio::test]
async fn types_preregles_archives_jamais_supprimes() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let l = ent
        .orientation_types_preregler_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    assert!(l.len() >= 10);
    let n = l.len();
    assert_eq!(
        ent.orientation_types_preregler_for_actor(etab, dir, "direction")
            .await
            .unwrap()
            .len(),
        n,
        "idempotent"
    );
    let forum = l
        .iter()
        .find(|t| t.code == "forum_metiers")
        .unwrap()
        .clone();
    let a = ent
        .orientation_type_archiver_for_actor(etab, dir, "direction", forum.id, true)
        .await
        .unwrap();
    assert!(a.archive);
    assert!(!ent
        .orientation_types_for_actor(etab, dir, "direction", false)
        .await
        .unwrap()
        .iter()
        .any(|t| t.id == forum.id));
    // Le préréglage ne ressuscite ni ne modifie un type archivé.
    ent.orientation_types_preregler_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    assert!(
        ent.orientation_types_for_actor(etab, dir, "direction", true)
            .await
            .unwrap()
            .iter()
            .find(|t| t.id == forum.id)
            .unwrap()
            .archive
    );
    let r = ent
        .orientation_type_archiver_for_actor(etab, dir, "direction", forum.id, false)
        .await
        .unwrap();
    assert!(!r.archive);
    // Création : code libre mais valide et unique.
    let code = format!("t_{}", &Uuid::new_v4().simple().to_string()[..8]);
    let cmd = CreerTypeActivite {
        code: code.clone(),
        libelle: "Visite d'entreprise".into(),
        compte_demi_journee: true,
        ordre: 5,
    };
    let t = ent
        .orientation_type_creer_for_actor(etab, dir, "direction", cmd.clone())
        .await
        .unwrap();
    assert!(matches!(
        ent.orientation_type_creer_for_actor(etab, dir, "direction", cmd)
            .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    let mauvais = CreerTypeActivite {
        code: "Mauvais Code".into(),
        libelle: "x".into(),
        compte_demi_journee: true,
        ordre: 0,
    };
    assert!(matches!(
        ent.orientation_type_creer_for_actor(etab, dir, "direction", mauvais)
            .await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    let m = ent
        .orientation_type_modifier_for_actor(
            etab,
            dir,
            "direction",
            t.id,
            ModifierTypeActivite {
                libelle: "Visite".into(),
                compte_demi_journee: false,
                ordre: 7,
            },
        )
        .await
        .unwrap();
    assert_eq!(
        (m.libelle.as_str(), m.compte_demi_journee, m.ordre),
        ("Visite", false, 7)
    );
    // Aucune suppression en base, même pour le propriétaire de la ligne.
    let r = sqlx::query("DELETE FROM ori_type_activite WHERE id = $1")
        .bind(t.id)
        .execute(ent.pool_verif())
        .await;
    assert!(r.is_err(), "la base refuse la suppression d'un type");
}

#[tokio::test]
async fn referentiel_fiche_avenir_saisi_repris_et_a_verifier() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let a = annee(&ent, etab, 2046).await;
    let c = ent
        .orientation_champs_avenir_preregler_for_actor(etab, dir, "direction", a)
        .await
        .unwrap();
    assert_eq!(c.len(), 4);
    assert!(c.iter().all(|x| x.a_verifier));
    assert_eq!(
        ent.orientation_champs_avenir_preregler_for_actor(etab, dir, "direction", a)
            .await
            .unwrap()
            .len(),
        4
    );
    let mut cmd = EcrireChampAvenir {
        code: "methode_travail".into(),
        libelle: "Méthode de travail".into(),
        longueur_max: 1500,
        ordre: 10,
        a_verifier: false,
    };
    // Un code déjà pris est un conflit ; mise à jour par identifiant.
    assert!(matches!(
        ent.orientation_champ_avenir_ecrire_for_actor(etab, dir, "direction", a, None, cmd.clone())
            .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    let id = c.iter().find(|x| x.code == "methode_travail").unwrap().id;
    let maj = ent
        .orientation_champ_avenir_ecrire_for_actor(etab, dir, "direction", a, Some(id), cmd.clone())
        .await
        .unwrap();
    assert_eq!((maj.longueur_max, maj.a_verifier), (1500, false));
    cmd.longueur_max = 10;
    assert!(matches!(
        ent.orientation_champ_avenir_ecrire_for_actor(etab, dir, "direction", a, Some(id), cmd)
            .await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    // Échelle de l'avis : rang et code uniques.
    let avis = |code: &str, rang| EcrireAvisChefValeur {
        code: code.into(),
        libelle: format!("Avis {code}"),
        rang,
        exige_relecture: rang > 1,
        a_verifier: false,
    };
    ent.orientation_avis_chef_ecrire_for_actor(
        etab,
        dir,
        "direction",
        a,
        None,
        avis("tres_favorable", 1),
    )
    .await
    .unwrap();
    let reserve = ent
        .orientation_avis_chef_ecrire_for_actor(etab, dir, "direction", a, None, avis("reserve", 2))
        .await
        .unwrap();
    assert!(reserve.exige_relecture);
    assert!(matches!(
        ent.orientation_avis_chef_ecrire_for_actor(
            etab,
            dir,
            "direction",
            a,
            None,
            avis("autre", 2)
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    assert!(matches!(
        ent.orientation_avis_chef_ecrire_for_actor(
            etab,
            dir,
            "direction",
            a,
            None,
            avis("reserve", 3)
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    // Reprise sur l'année suivante : tout « à vérifier ».
    let b = annee(&ent, etab, 2047).await;
    let (champs, avis_b) = ent
        .orientation_referentiel_avenir_reprendre_for_actor(
            etab,
            dir,
            "direction",
            b,
            ReprendreAnnee { depuis_annee_id: a },
        )
        .await
        .unwrap();
    assert_eq!((champs.len(), avis_b.len()), (4, 2));
    assert!(champs.iter().all(|x| x.a_verifier) && avis_b.iter().all(|x| x.a_verifier));
    // Retrait d'un champ ; introuvable ensuite.
    ent.orientation_champ_avenir_retirer_for_actor(etab, dir, "direction", a, id)
        .await
        .unwrap();
    assert!(ent
        .orientation_champ_avenir_retirer_for_actor(etab, dir, "direction", a, id)
        .await
        .is_err());
}

#[tokio::test]
async fn catalogue_ajout_libre_doublon_version_archivage() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, adm) = (cast.etablissement_id, cast.administratif.user_id);
    let marque = Uuid::new_v4().simple().to_string()[..8].to_string();
    let cmd = EcrireFormationCible {
        libelle: format!("2de générale et technologique {marque}"),
        code_bcn: None,
        uai: Some("0760001A".into()),
        etablissement_libelle: "Lycée Exemple".into(),
        commune: Some("Rouen".into()),
        statut: "public".into(),
        voie: Some("Générale".into()),
        recrutement_particulier: false,
        version: 0,
    };
    let f = ent
        .orientation_formation_creer_for_actor(etab, adm, "administratif", cmd.clone())
        .await
        .unwrap();
    assert_eq!(
        (f.version, f.archive, f.origine.as_str()),
        (1, false, "saisie")
    );
    assert!(matches!(
        ent.orientation_formation_creer_for_actor(etab, adm, "administratif", cmd.clone())
            .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    for mauvais in [
        EcrireFormationCible {
            uai: Some("12".into()),
            ..cmd.clone()
        },
        EcrireFormationCible {
            statut: "x".into(),
            ..cmd.clone()
        },
        EcrireFormationCible {
            libelle: "".into(),
            ..cmd.clone()
        },
    ] {
        assert!(matches!(
            ent.orientation_formation_creer_for_actor(etab, adm, "administratif", mauvais)
                .await,
            Err(EntDbError::Refus(RefusMetier::Invalide, _))
        ));
    }
    let maj = EcrireFormationCible {
        commune: Some("Le Havre".into()),
        version: 1,
        ..cmd.clone()
    };
    let f2 = ent
        .orientation_formation_modifier_for_actor(etab, adm, "administratif", f.id, maj.clone())
        .await
        .unwrap();
    assert_eq!((f2.version, f2.commune.as_deref()), (2, Some("Le Havre")));
    assert!(matches!(
        ent.orientation_formation_modifier_for_actor(etab, adm, "administratif", f.id, maj)
            .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    // Recherche : texte, statut, archives.
    let q = FiltreFormations {
        q: Some(marque.clone()),
        ..Default::default()
    };
    assert_eq!(
        ent.orientation_formations_for_actor(etab, adm, "administratif", q.clone())
            .await
            .unwrap()
            .len(),
        1
    );
    let autre_statut = FiltreFormations {
        statut: Some("apprentissage".into()),
        ..q.clone()
    };
    assert!(ent
        .orientation_formations_for_actor(etab, adm, "administratif", autre_statut)
        .await
        .unwrap()
        .is_empty());
    let joker = FiltreFormations {
        q: Some("%".into()),
        ..Default::default()
    };
    // Le joker SQL est neutralisé : « % » ne ramène que les libellés qui contiennent ce caractère.
    assert!(ent
        .orientation_formations_for_actor(etab, adm, "administratif", joker)
        .await
        .unwrap()
        .is_empty());
    let a = ent
        .orientation_formation_archiver_for_actor(etab, adm, "administratif", f.id, true)
        .await
        .unwrap();
    assert!(a.archive);
    assert!(ent
        .orientation_formations_for_actor(etab, adm, "administratif", q.clone())
        .await
        .unwrap()
        .is_empty());
    assert_eq!(
        ent.orientation_formations_for_actor(
            etab,
            adm,
            "administratif",
            FiltreFormations {
                archivees: true,
                ..q
            }
        )
        .await
        .unwrap()
        .len(),
        1
    );
    // Une fois archivée, la même formation peut être recréée ; la restaurer ensuite est alors en conflit.
    let nouvelle = ent
        .orientation_formation_creer_for_actor(etab, adm, "administratif", cmd)
        .await
        .unwrap();
    assert!(matches!(
        ent.orientation_formation_archiver_for_actor(etab, adm, "administratif", f.id, false)
            .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    assert!(!nouvelle.archive);
    // Jamais de suppression en base.
    assert!(sqlx::query("DELETE FROM ori_formation_cible WHERE id = $1")
        .bind(f.id)
        .execute(ent.pool_verif())
        .await
        .is_err());
}
