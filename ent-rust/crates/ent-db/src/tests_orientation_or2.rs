//! Socle 37, lot OR2 : plan, couverture, activités, public, publication (participants calculés à la date), pointage, intervenants.
//! Tests d'attaque et de parcours contre la base locale de test (feature `labo`). Sans `ENT_DATABASE_URL`, scénarios ignorés.

use super::*;
use crate::orientation_or2::*;
use crate::tests_evaluations::labo;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use uuid::Uuid;

fn d(a: i32, m: u32, j: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(a, m, j).unwrap()
}

struct Decor {
    annee: Uuid,
    niveau: Uuid,
    classe: Uuid,
    eleves: Vec<Uuid>,
    type_id: Uuid,
}

/// Année propre à la passe, un niveau, une classe, trois élèves (le troisième part avant la date de l'activité), un type d'activité.
async fn decor(ent: &PgEnt, etab: Uuid, debut: i32) -> Decor {
    let p = ent.pool_verif();
    let annee = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_annee_scolaire (id, etablissement_id, libelle, date_debut, date_fin, courante) VALUES ($1, $2, $3, $4, $5, false)")
        .bind(annee)
        .bind(etab)
        .bind(format!("OR2 {annee}"))
        .bind(d(debut, 9, 1))
        .bind(d(debut + 1, 7, 5))
        .execute(p)
        .await
        .unwrap();
    let niveau = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_niveau (id, etablissement_id, code, libelle) VALUES ($1, $2, $3, $3)",
    )
    .bind(niveau)
    .bind(etab)
    .bind(format!("N{}", &niveau.to_string()[..8]))
    .execute(p)
    .await
    .unwrap();
    let classe = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_classe (id, etablissement_id, annee_id, code, libelle, niveau_id) VALUES ($1, $2, $3, 'C1', 'Classe un', $4)")
        .bind(classe)
        .bind(etab)
        .bind(annee)
        .bind(niveau)
        .execute(p)
        .await
        .unwrap();
    let mut eleves = Vec::new();
    for i in 0..3 {
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status) VALUES ($1, $2, $3, 'Test', 'actif')")
            .bind(id)
            .bind(etab)
            .bind(format!("Or2eleve{i}"))
            .execute(p)
            .await
            .unwrap();
        let fin = if i == 2 { Some(d(debut, 10, 1)) } else { None };
        sqlx::query(
            "INSERT INTO ent_affectation (id, etablissement_id, annee_id, eleve_id, classe_id, date_debut, date_fin) VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(annee)
        .bind(id)
        .bind(classe)
        .bind(d(debut, 9, 1))
        .bind(fin)
        .execute(p)
        .await
        .unwrap();
        eleves.push(id);
    }
    let tid = Uuid::new_v4();
    sqlx::query("INSERT INTO ori_type_activite (id, etablissement_id, code, libelle, compte_demi_journee, ordre) VALUES ($1, $2, $3, 'Forum', true, 1)")
        .bind(tid)
        .bind(etab)
        .bind(format!("t{}", tid.simple()))
        .execute(p)
        .await
        .unwrap();
    Decor {
        annee,
        niveau,
        classe,
        eleves,
        type_id: tid,
    }
}

fn le(a: i32, m: u32, j: u32, h: u32) -> DateTime<Utc> {
    d(a, m, j).and_hms_opt(h, 0, 0).unwrap().and_utc()
}

fn activite(
    type_id: Uuid,
    debut: DateTime<Utc>,
    heures: i64,
    mode: &str,
    capacite: Option<i32>,
) -> EcrireActivite {
    EcrireActivite {
        type_id,
        titre: "Forum des métiers".into(),
        description: None,
        debut,
        fin: debut + Duration::hours(heures),
        lieu: Some("Gymnase".into()),
        capacite,
        mode_public: mode.into(),
        version: 0,
    }
}

#[tokio::test]
async fn droits_ecriture_direction_lecture_secretariat_et_encadrant() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let x = decor(&ent, etab, 2050).await;
    let dir = (cast.direction.user_id, "direction");
    let act = ent
        .orientation_activite_creer_for_actor(
            etab,
            dir.0,
            dir.1,
            x.annee,
            activite(x.type_id, le(2050, 11, 10, 9), 3, "impose", None),
        )
        .await
        .unwrap();
    // Le secrétariat lit mais n'écrit pas.
    let adm = (cast.administratif.user_id, "administratif");
    assert!(ent
        .orientation_plan_for_actor(etab, adm.0, adm.1, x.annee)
        .await
        .is_ok());
    assert!(ent
        .orientation_activites_for_actor(etab, adm.0, adm.1, x.annee, FiltreActivites::default())
        .await
        .is_ok());
    assert!(matches!(
        ent.orientation_activite_creer_for_actor(
            etab,
            adm.0,
            adm.1,
            x.annee,
            activite(x.type_id, le(2050, 11, 11, 9), 3, "impose", None)
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    // Un professeur sans lien, un parent, la comptabilité : rien.
    for (qui, role) in [
        (cast.prof.user_id, "prof"),
        (cast.parent_lea.user_id, "parent"),
        (cast.compta.user_id, "compta"),
    ] {
        assert!(
            matches!(
                ent.orientation_plan_for_actor(etab, qui, role, x.annee)
                    .await,
                Err(EntDbError::Forbidden)
            ),
            "{role}"
        );
        assert!(
            matches!(
                ent.orientation_activite_for_actor(etab, qui, role, act.resume.id)
                    .await,
                Err(EntDbError::Forbidden)
            ),
            "{role}"
        );
        assert!(
            matches!(
                ent.orientation_participations_for_actor(etab, qui, role, act.resume.id)
                    .await,
                Err(EntDbError::Forbidden)
            ),
            "{role}"
        );
        assert!(
            matches!(
                ent.orientation_pointer_for_actor(
                    etab,
                    qui,
                    role,
                    act.resume.id,
                    x.eleves[0],
                    Pointage {
                        presence: "present".into()
                    }
                )
                .await,
                Err(EntDbError::Forbidden)
            ),
            "{role}"
        );
    }
}

#[tokio::test]
async fn plan_niveaux_publication_reprise_et_couverture() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let dir = (cast.direction.user_id, "direction");
    let x = decor(&ent, etab, 2051).await;
    let v0 = ent
        .orientation_plan_for_actor(etab, dir.0, dir.1, x.annee)
        .await
        .unwrap();
    assert!(!v0.existe && v0.version == 0);
    assert!(ent
        .orientation_plan_publier_for_actor(etab, dir.0, dir.1, x.annee, VersionLue { version: 0 })
        .await
        .is_err());
    // Demi-journées hors bornes refusées.
    assert!(ent
        .orientation_plan_niveau_ecrire_for_actor(
            etab,
            dir.0,
            dir.1,
            x.annee,
            x.niveau,
            EcrirePlanNiveau {
                objectifs: None,
                demi_journees_prevues: 41
            }
        )
        .await
        .is_err());
    let p = ent
        .orientation_plan_niveau_ecrire_for_actor(
            etab,
            dir.0,
            dir.1,
            x.annee,
            x.niveau,
            EcrirePlanNiveau {
                objectifs: Some("Découvrir les métiers".into()),
                demi_journees_prevues: 4,
            },
        )
        .await
        .unwrap();
    assert!(p.existe && p.niveaux.len() == 1);
    // Une activité publiée de 3 h (1 demi-journée) et une de 7 h (2) couvrent 3 sur 4.
    for (jour, h) in [(10, 3), (17, 7)] {
        let a = ent
            .orientation_activite_creer_for_actor(
                etab,
                dir.0,
                dir.1,
                x.annee,
                activite(x.type_id, le(2051, 11, jour, 8), h, "impose", None),
            )
            .await
            .unwrap();
        ent.orientation_public_ajouter_for_actor(
            etab,
            dir.0,
            dir.1,
            a.resume.id,
            AjouterPublic {
                niveau_id: Some(x.niveau),
                classe_id: None,
                groupe_id: None,
            },
        )
        .await
        .unwrap();
        ent.orientation_activite_publier_for_actor(
            etab,
            dir.0,
            dir.1,
            a.resume.id,
            VersionLue {
                version: a.resume.version,
            },
        )
        .await
        .unwrap();
    }
    let c = ent
        .orientation_couverture_for_actor(etab, dir.0, dir.1, x.annee)
        .await
        .unwrap();
    assert_eq!(
        (c[0].prevues, c[0].planifiees, c[0].activites, c[0].ecart),
        (4, 3, 2, -1)
    );
    // Publication du plan : version lue exigée, une seule fois.
    let cur = ent
        .orientation_plan_for_actor(etab, dir.0, dir.1, x.annee)
        .await
        .unwrap();
    assert!(ent
        .orientation_plan_publier_for_actor(
            etab,
            dir.0,
            dir.1,
            x.annee,
            VersionLue {
                version: cur.version + 5
            }
        )
        .await
        .is_err());
    let pub_ = ent
        .orientation_plan_publier_for_actor(
            etab,
            dir.0,
            dir.1,
            x.annee,
            VersionLue {
                version: cur.version,
            },
        )
        .await
        .unwrap();
    assert_eq!(pub_.etat, "publie");
    assert!(ent
        .orientation_plan_publier_for_actor(
            etab,
            dir.0,
            dir.1,
            x.annee,
            VersionLue {
                version: pub_.version
            }
        )
        .await
        .is_err());
    // Reprise dans une année vide, refusée dans une année qui a déjà des niveaux.
    let y = decor(&ent, etab, 2052).await;
    let r = ent
        .orientation_plan_reprendre_for_actor(etab, dir.0, dir.1, y.annee, x.annee)
        .await
        .unwrap();
    assert_eq!(r.niveaux.len(), 1);
    assert_eq!(
        r.niveaux[0].objectifs.as_deref(),
        Some("Découvrir les métiers")
    );
    assert!(ent
        .orientation_plan_reprendre_for_actor(etab, dir.0, dir.1, y.annee, x.annee)
        .await
        .is_err());
}

#[tokio::test]
async fn publication_calcule_les_participants_a_la_date_et_pointage() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let dir = (cast.direction.user_id, "direction");
    let x = decor(&ent, etab, 2053).await;
    // L'élève 3 a quitté la classe le 1er octobre.
    let a = ent
        .orientation_activite_creer_for_actor(
            etab,
            dir.0,
            dir.1,
            x.annee,
            activite(x.type_id, le(2053, 11, 12, 8), 3, "impose", None),
        )
        .await
        .unwrap();
    // Publier sans public : refusé.
    assert!(ent
        .orientation_activite_publier_for_actor(
            etab,
            dir.0,
            dir.1,
            a.resume.id,
            VersionLue {
                version: a.resume.version
            }
        )
        .await
        .is_err());
    ent.orientation_public_ajouter_for_actor(
        etab,
        dir.0,
        dir.1,
        a.resume.id,
        AjouterPublic {
            niveau_id: None,
            classe_id: Some(x.classe),
            groupe_id: None,
        },
    )
    .await
    .unwrap();
    // Deux visées identiques : conflit. Trois cibles à la fois : invalide.
    assert!(ent
        .orientation_public_ajouter_for_actor(
            etab,
            dir.0,
            dir.1,
            a.resume.id,
            AjouterPublic {
                niveau_id: None,
                classe_id: Some(x.classe),
                groupe_id: None
            }
        )
        .await
        .is_err());
    assert!(ent
        .orientation_public_ajouter_for_actor(
            etab,
            dir.0,
            dir.1,
            a.resume.id,
            AjouterPublic {
                niveau_id: Some(x.niveau),
                classe_id: Some(x.classe),
                groupe_id: None
            }
        )
        .await
        .is_err());
    let cur = ent
        .orientation_activite_for_actor(etab, dir.0, dir.1, a.resume.id)
        .await
        .unwrap();
    let p = ent
        .orientation_activite_publier_for_actor(
            etab,
            dir.0,
            dir.1,
            a.resume.id,
            VersionLue {
                version: cur.resume.version,
            },
        )
        .await
        .unwrap();
    assert_eq!(p.resume.etat, "publiee");
    let parts = ent
        .orientation_participations_for_actor(etab, dir.0, dir.1, a.resume.id)
        .await
        .unwrap();
    // Les élèves 0 et 1 sont affectés au 12 novembre ; l'élève 2 est parti le 1er octobre (R-OR5).
    let ids: Vec<Uuid> = parts.iter().map(|q| q.eleve_id).collect();
    assert_eq!(parts.len(), 2);
    assert!(
        ids.contains(&x.eleves[0]) && ids.contains(&x.eleves[1]) && !ids.contains(&x.eleves[2])
    );
    assert!(parts
        .iter()
        .all(|q| q.inscription == "imposee" && q.presence == "inconnue"));
    // Publiée mais pas commencée : pointage refusé (activité future par rapport à maintenant ? non : 2053 est dans le futur).
    assert!(ent
        .orientation_pointer_for_actor(
            etab,
            dir.0,
            dir.1,
            a.resume.id,
            x.eleves[0],
            Pointage {
                presence: "present".into()
            }
        )
        .await
        .is_err());
    // Public figé après publication ; modification du jour refusée avec des participants.
    assert!(ent
        .orientation_public_ajouter_for_actor(
            etab,
            dir.0,
            dir.1,
            a.resume.id,
            AjouterPublic {
                niveau_id: Some(x.niveau),
                classe_id: None,
                groupe_id: None
            }
        )
        .await
        .is_err());
    let mut m = activite(x.type_id, le(2053, 11, 13, 8), 3, "impose", None);
    m.version = p.resume.version;
    assert!(ent
        .orientation_activite_modifier_for_actor(etab, dir.0, dir.1, a.resume.id, m)
        .await
        .is_err());
    // Un titre modifié le même jour passe.
    let mut m = activite(x.type_id, le(2053, 11, 12, 9), 3, "impose", None);
    m.titre = "Forum des métiers 2053".into();
    m.version = p.resume.version;
    let m = ent
        .orientation_activite_modifier_for_actor(etab, dir.0, dir.1, a.resume.id, m)
        .await
        .unwrap();
    assert_eq!(m.resume.titre, "Forum des métiers 2053");
    // Version périmée : conflit.
    let mut perimee = activite(x.type_id, le(2053, 11, 12, 9), 3, "impose", None);
    perimee.version = p.resume.version;
    assert!(ent
        .orientation_activite_modifier_for_actor(etab, dir.0, dir.1, a.resume.id, perimee)
        .await
        .is_err());
    // Activité non publiée : se supprime ; publiée : jamais.
    assert!(ent
        .orientation_activite_supprimer_for_actor(etab, dir.0, dir.1, a.resume.id)
        .await
        .is_err());
    // Annulation : motif obligatoire, puis plus de modification.
    let cur = m.resume.version;
    assert!(ent
        .orientation_activite_annuler_for_actor(
            etab,
            dir.0,
            dir.1,
            a.resume.id,
            AnnulerActivite {
                motif: "  ".into(),
                version: cur
            }
        )
        .await
        .is_err());
    let an = ent
        .orientation_activite_annuler_for_actor(
            etab,
            dir.0,
            dir.1,
            a.resume.id,
            AnnulerActivite {
                motif: "Intervenant indisponible".into(),
                version: cur,
            },
        )
        .await
        .unwrap();
    assert_eq!(
        (an.resume.etat.as_str(), an.motif_annulation.as_deref()),
        ("annulee", Some("Intervenant indisponible"))
    );
    assert!(ent
        .orientation_activite_tenir_for_actor(
            etab,
            dir.0,
            dir.1,
            a.resume.id,
            VersionLue {
                version: an.resume.version
            }
        )
        .await
        .is_err());
}

#[tokio::test]
async fn pointage_tenue_bilan_par_un_encadrant() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let dir = (cast.direction.user_id, "direction");
    let x = decor(&ent, etab, 2020).await;
    // Activité commencée hier (dans l'année 2020-2021, donc passée).
    let a = ent
        .orientation_activite_creer_for_actor(
            etab,
            dir.0,
            dir.1,
            x.annee,
            activite(x.type_id, le(2020, 11, 12, 8), 3, "impose", None),
        )
        .await
        .unwrap();
    ent.orientation_public_ajouter_for_actor(
        etab,
        dir.0,
        dir.1,
        a.resume.id,
        AjouterPublic {
            niveau_id: Some(x.niveau),
            classe_id: None,
            groupe_id: None,
        },
    )
    .await
    .unwrap();
    // L'encadrant : la personne du professeur du labo (créée au besoin).
    let prof = cast.prof.user_id;
    let personne: Option<(Uuid,)> =
        sqlx::query_as("SELECT id FROM ent_personne WHERE etablissement_id = $1 AND user_id = $2")
            .bind(etab)
            .bind(prof)
            .fetch_optional(ent.pool_verif())
            .await
            .unwrap();
    let personne = match personne {
        Some((id,)) => id,
        None => {
            let id = Uuid::new_v4();
            sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, user_id) VALUES ($1, $2, 'Prof Or2', $3)")
                .bind(id)
                .bind(etab)
                .bind(prof)
                .execute(ent.pool_verif())
                .await
                .unwrap();
            id
        }
    };
    // Avant de l'avoir désigné : refusé.
    let p = ent
        .orientation_activite_for_actor(etab, dir.0, dir.1, a.resume.id)
        .await
        .unwrap();
    ent.orientation_activite_publier_for_actor(
        etab,
        dir.0,
        dir.1,
        a.resume.id,
        VersionLue {
            version: p.resume.version,
        },
    )
    .await
    .unwrap();
    assert!(matches!(
        ent.orientation_activite_for_actor(etab, prof, "prof", a.resume.id)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let av = ent
        .orientation_encadrant_ajouter_for_actor(etab, dir.0, dir.1, a.resume.id, personne)
        .await
        .unwrap();
    assert_eq!(av.encadrants.len(), 1);
    // L'encadrant lit sa liste, l'activité et les participants, mais n'écrit pas l'activité.
    let liste = ent
        .orientation_activites_for_actor(etab, prof, "prof", x.annee, FiltreActivites::default())
        .await
        .unwrap();
    assert_eq!(liste.len(), 1);
    // Mobile : « mes activités » rend celles de l'encadrant sans année ; un compte sans lien reçoit une liste vide.
    let mes = ent.orientation_mes_activites_for_actor(etab, prof, "prof").await.unwrap();
    assert_eq!(mes.iter().filter(|m| m.id == a.resume.id).count(), 1);
    assert!(ent.orientation_mes_activites_for_actor(etab, cast.parent_lea.user_id, "parent").await.unwrap().iter().all(|m| m.id != a.resume.id));
    assert!(ent
        .orientation_activite_for_actor(etab, prof, "prof", a.resume.id)
        .await
        .is_ok());
    assert!(matches!(
        ent.orientation_activite_annuler_for_actor(
            etab,
            prof,
            "prof",
            a.resume.id,
            AnnulerActivite {
                motif: "x".into(),
                version: av.resume.version
            }
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    // Pointage : présence, absence excusée, retour à inconnu ; valeur inconnue refusée ; élève hors liste introuvable.
    let id = a.resume.id;
    let pt = |s: &str| Pointage {
        presence: s.to_string(),
    };
    let r = ent
        .orientation_pointer_for_actor(etab, prof, "prof", id, x.eleves[0], pt("present"))
        .await
        .unwrap();
    assert_eq!(
        (r.presence.as_str(), r.source.as_deref()),
        ("present", Some("pointage"))
    );
    assert!(r.pointe_le.is_some());
    let r = ent
        .orientation_pointer_for_actor(etab, prof, "prof", id, x.eleves[1], pt("excuse"))
        .await
        .unwrap();
    assert_eq!(r.presence, "excuse");
    let r = ent
        .orientation_pointer_for_actor(etab, prof, "prof", id, x.eleves[1], pt("inconnue"))
        .await
        .unwrap();
    assert_eq!((r.presence.as_str(), r.pointe_le), ("inconnue", None));
    assert!(ent
        .orientation_pointer_for_actor(etab, prof, "prof", id, x.eleves[0], pt("peut-etre"))
        .await
        .is_err());
    assert!(ent
        .orientation_pointer_for_actor(etab, prof, "prof", id, Uuid::new_v4(), pt("present"))
        .await
        .is_err());
    // Tenue puis bilan (par l'encadrant) ; bilan trop long refusé.
    let cur = ent
        .orientation_activite_for_actor(etab, dir.0, dir.1, id)
        .await
        .unwrap()
        .resume
        .version;
    let t = ent
        .orientation_activite_tenir_for_actor(etab, dir.0, dir.1, id, VersionLue { version: cur })
        .await
        .unwrap();
    assert_eq!(t.resume.etat, "tenue");
    assert!(ent
        .orientation_activite_bilan_for_actor(
            etab,
            prof,
            "prof",
            id,
            EcrireBilan {
                bilan: "a".repeat(2001),
                version: t.resume.version
            }
        )
        .await
        .is_err());
    let b = ent
        .orientation_activite_bilan_for_actor(
            etab,
            prof,
            "prof",
            id,
            EcrireBilan {
                bilan: "Très bien reçu par les élèves.".into(),
                version: t.resume.version,
            },
        )
        .await
        .unwrap();
    assert_eq!(
        (b.resume.etat.as_str(), b.bilan.as_deref()),
        ("bilan", Some("Très bien reçu par les élèves."))
    );
    // Activité close : plus d'encadrant à retirer ; l'annulation d'une activité au bilan est refusée.
    assert!(ent
        .orientation_encadrant_retirer_for_actor(etab, dir.0, dir.1, id, personne)
        .await
        .is_err());
    assert!(ent
        .orientation_activite_annuler_for_actor(
            etab,
            dir.0,
            dir.1,
            id,
            AnnulerActivite {
                motif: "x".into(),
                version: b.resume.version
            }
        )
        .await
        .is_err());
}

#[tokio::test]
async fn volontaires_capacite_attente_et_intervenants() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let dir = (cast.direction.user_id, "direction");
    let x = decor(&ent, etab, 2054).await;
    // Une activité à volontaires exige une capacité à la publication.
    let sans = ent
        .orientation_activite_creer_for_actor(
            etab,
            dir.0,
            dir.1,
            x.annee,
            activite(x.type_id, le(2054, 12, 1, 9), 3, "volontaires", None),
        )
        .await
        .unwrap();
    ent.orientation_public_ajouter_for_actor(
        etab,
        dir.0,
        dir.1,
        sans.resume.id,
        AjouterPublic {
            niveau_id: Some(x.niveau),
            classe_id: None,
            groupe_id: None,
        },
    )
    .await
    .unwrap();
    assert!(ent
        .orientation_activite_publier_for_actor(
            etab,
            dir.0,
            dir.1,
            sans.resume.id,
            VersionLue {
                version: sans.resume.version
            }
        )
        .await
        .is_err());
    // Un brouillon se supprime.
    ent.orientation_activite_supprimer_for_actor(etab, dir.0, dir.1, sans.resume.id)
        .await
        .unwrap();
    let a = ent
        .orientation_activite_creer_for_actor(
            etab,
            dir.0,
            dir.1,
            x.annee,
            activite(x.type_id, le(2054, 12, 2, 9), 3, "volontaires", Some(1)),
        )
        .await
        .unwrap();
    ent.orientation_public_ajouter_for_actor(
        etab,
        dir.0,
        dir.1,
        a.resume.id,
        AjouterPublic {
            niveau_id: Some(x.niveau),
            classe_id: None,
            groupe_id: None,
        },
    )
    .await
    .unwrap();
    // Intervenant : lié à l'activité, confirmé ; archivé, il ne se lie plus.
    let iv = ent
        .orientation_intervenant_creer_for_actor(
            etab,
            dir.0,
            dir.1,
            EcrireIntervenant {
                nom: "Mme Durand".into(),
                structure: Some("Chambre de métiers".into()),
                domaine: None,
                courriel_pro: Some("durand@exemple.fr".into()),
                telephone_pro: None,
            },
        )
        .await
        .unwrap();
    let av = ent
        .orientation_intervenant_lier_for_actor(etab, dir.0, dir.1, a.resume.id, iv.id, true)
        .await
        .unwrap();
    assert_eq!(av.intervenants.len(), 1);
    assert!(av.intervenants[0].confirme_le.is_some());
    let cur = av.resume.version;
    let p = ent
        .orientation_activite_publier_for_actor(
            etab,
            dir.0,
            dir.1,
            a.resume.id,
            VersionLue { version: cur },
        )
        .await
        .unwrap();
    // Imposée : aucune inscription manuelle ; ici volontaires : le premier est inscrit, le second en attente.
    let l = ent
        .orientation_inscrire_for_actor(etab, dir.0, dir.1, a.resume.id, x.eleves[0])
        .await
        .unwrap();
    assert_eq!(l[0].inscription, "volontaire");
    let l = ent
        .orientation_inscrire_for_actor(etab, dir.0, dir.1, a.resume.id, x.eleves[1])
        .await
        .unwrap();
    assert_eq!(
        l.iter()
            .find(|q| q.eleve_id == x.eleves[1])
            .unwrap()
            .inscription,
        "attente"
    );
    // Idempotent.
    let l = ent
        .orientation_inscrire_for_actor(etab, dir.0, dir.1, a.resume.id, x.eleves[1])
        .await
        .unwrap();
    assert_eq!(l.len(), 2);
    // Un élève d'un autre établissement ou inconnu : introuvable.
    assert!(ent
        .orientation_inscrire_for_actor(etab, dir.0, dir.1, a.resume.id, Uuid::new_v4())
        .await
        .is_err());
    // Désinscription du volontaire : la liste d'attente avance.
    let l = ent
        .orientation_desinscrire_for_actor(etab, dir.0, dir.1, a.resume.id, x.eleves[0])
        .await
        .unwrap();
    assert_eq!(l.len(), 1);
    assert_eq!(l[0].eleve_id, x.eleves[1]);
    assert_eq!(l[0].inscription, "volontaire");
    let vue = ent
        .orientation_activites_for_actor(
            etab,
            dir.0,
            dir.1,
            x.annee,
            FiltreActivites {
                etat: Some("publiee".into()),
                niveau_id: Some(x.niveau),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        (
            vue.len(),
            vue[0].inscrits,
            vue[0].en_attente,
            vue[0].version
        ),
        (1, 1, 0, p.resume.version)
    );
    // Archivage d'un intervenant : plus de lien possible.
    ent.orientation_intervenant_archiver_for_actor(etab, dir.0, dir.1, iv.id, true)
        .await
        .unwrap();
    let a2 = ent
        .orientation_activite_creer_for_actor(
            etab,
            dir.0,
            dir.1,
            x.annee,
            activite(x.type_id, le(2054, 12, 3, 9), 3, "impose", None),
        )
        .await
        .unwrap();
    assert!(ent
        .orientation_intervenant_lier_for_actor(etab, dir.0, dir.1, a2.resume.id, iv.id, false)
        .await
        .is_err());
    assert!(ent
        .orientation_intervenants_for_actor(etab, dir.0, dir.1, false)
        .await
        .unwrap()
        .iter()
        .all(|i| i.id != iv.id));
    // Dates hors de l'année scolaire refusées.
    assert!(ent
        .orientation_activite_creer_for_actor(
            etab,
            dir.0,
            dir.1,
            x.annee,
            activite(x.type_id, le(2060, 1, 1, 9), 3, "impose", None)
        )
        .await
        .is_err());
}
