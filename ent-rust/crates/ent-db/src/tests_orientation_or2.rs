//! Socle 37 orientation, lot OR2 : plan par niveau, activités, public calculé, volontaires, pointage, éprouvés contre PostgreSQL.

use super::tests_sante_s3::{interdit, labo, refus};
use crate::orientation_or1::NouveauType;
use crate::orientation_or2::{
    CibleActivite, MajPlanNiveau, ModifActivite, NouvelleActivite, Pointage,
};
use crate::service::{EntDbError, RefusMetier};
use chrono::{Duration, Utc};
use uuid::Uuid;

fn conflit<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Refus(RefusMetier::Conflit, _)))
}

#[tokio::test]
async fn or2_plan_activites_participations() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, adm, cpe, par, prof) = (
        cast.direction.user_id,
        cast.administratif.user_id,
        cast.cpe.user_id,
        cast.parent_lea.user_id,
        cast.prof.user_id,
    );
    let lea = cast.eleve_lea_id;
    let pool = ent.pool_verif();
    ent.referentiel_annee_courante_assuree(etab).await.unwrap();
    let debut = Utc::now() + Duration::days(20);
    let nouv = |type_id: Uuid, mode: &str, cap: Option<i32>| NouvelleActivite {
        annee_id: None,
        type_id,
        titre: "Forum des métiers".into(),
        description: Some("Stands et témoignages".into()),
        debut,
        fin: debut + Duration::hours(3),
        lieu: Some("Gymnase".into()),
        capacite: cap,
        mode_public: mode.into(),
        compte_demi_journee: None,
    };

    for (u, r) in [(cpe, "cpe"), (par, "parent"), (prof, "prof")] {
        assert!(
            interdit(ent.orientation_plan_for_actor(etab, u, r, None).await),
            "{r}"
        );
    }
    let code = format!("f_{}", &Uuid::new_v4().simple().to_string()[..8]);
    let t = ent
        .orientation_type_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            NouveauType {
                code,
                libelle: "Forum".into(),
                compte_demi_journee: true,
            },
        )
        .await
        .unwrap();

    // Plan : niveaux avec trou tant qu'aucune activité ne les vise ; version optimiste.
    let niveau = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_niveau (id, etablissement_id, code, libelle) VALUES ($1, $2, $3, 'Troisième test OR2')")
        .bind(niveau).bind(etab).bind(format!("n_{}", &niveau.simple().to_string()[..8])).execute(pool).await.unwrap();
    let plan = ent
        .orientation_plan_for_actor(etab, dir, "direction", None)
        .await
        .unwrap();
    let nv = plan
        .iter()
        .find(|p| p.niveau_id == niveau)
        .expect("niveau dans le plan");
    assert!(
        nv.trou && nv.planifiees == 0 && nv.demi_journees_prevues == 4,
        "préréglage sans ligne"
    );
    let v0 = nv.version;
    assert!(refus(
        ent.orientation_plan_maj_for_actor(
            etab,
            dir,
            "direction",
            MajPlanNiveau {
                annee_id: None,
                niveau_id: niveau,
                objectifs: None,
                demi_journees_prevues: 41,
                version: (v0 > 0).then_some(v0)
            }
        )
        .await
    ));
    ent.orientation_plan_maj_for_actor(
        etab,
        dir,
        "direction",
        MajPlanNiveau {
            annee_id: None,
            niveau_id: niveau,
            objectifs: Some("Découvrir les voies".into()),
            demi_journees_prevues: 6,
            version: (v0 > 0).then_some(v0),
        },
    )
    .await
    .unwrap();
    assert!(conflit(
        ent.orientation_plan_maj_for_actor(
            etab,
            dir,
            "direction",
            MajPlanNiveau {
                annee_id: None,
                niveau_id: niveau,
                objectifs: None,
                demi_journees_prevues: 5,
                version: Some(v0 + 9)
            }
        )
        .await
    ));
    ent.orientation_plan_maj_for_actor(
        etab,
        dir,
        "direction",
        MajPlanNiveau {
            annee_id: None,
            niveau_id: niveau,
            objectifs: None,
            demi_journees_prevues: 5,
            version: Some(v0 + 1),
        },
    )
    .await
    .unwrap();

    // Création : validations.
    assert!(refus(
        ent.orientation_activite_creer_for_actor(
            etab,
            adm,
            "administratif",
            NouvelleActivite {
                titre: " ".into(),
                ..nouv(t, "impose", None)
            }
        )
        .await
    ));
    assert!(
        refus(
            ent.orientation_activite_creer_for_actor(
                etab,
                adm,
                "administratif",
                nouv(t, "volontaires", None)
            )
            .await
        ),
        "volontaires : capacité"
    );
    assert!(refus(
        ent.orientation_activite_creer_for_actor(
            etab,
            adm,
            "administratif",
            NouvelleActivite {
                fin: debut,
                ..nouv(t, "impose", None)
            }
        )
        .await
    ));
    assert!(refus(
        ent.orientation_activite_creer_for_actor(
            etab,
            adm,
            "administratif",
            nouv(t, "autre", None)
        )
        .await
    ));

    // Activité imposée : public = classe de Léa ; publication fige la liste ; pointage.
    let a = ent
        .orientation_activite_creer_for_actor(etab, adm, "administratif", nouv(t, "impose", None))
        .await
        .unwrap();
    let classe: Option<Uuid> = sqlx::query_scalar("SELECT classe_id FROM ent_affectation WHERE etablissement_id = $1 AND eleve_id = $2 AND classe_id IS NOT NULL
                                                    AND date_debut <= ent_aujourdhui_etab($1) AND (date_fin IS NULL OR date_fin >= ent_aujourdhui_etab($1)) LIMIT 1").bind(etab).bind(lea).fetch_optional(pool).await.unwrap();
    let cible = |classe_id| CibleActivite {
        niveau_id: None,
        classe_id,
        groupe_id: None,
        eleve_id: None,
    };
    assert!(refus(
        ent.orientation_public_ajouter_for_actor(etab, adm, "administratif", a, cible(None))
            .await
    ));
    ent.orientation_public_ajouter_for_actor(
        etab,
        adm,
        "administratif",
        a,
        CibleActivite {
            niveau_id: Some(niveau),
            classe_id: None,
            groupe_id: None,
            eleve_id: None,
        },
    )
    .await
    .unwrap();
    if let Some(classe) = classe {
        ent.orientation_public_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            a,
            cible(Some(classe)),
        )
        .await
        .unwrap();
        let n = ent
            .orientation_activite_publier_for_actor(etab, adm, "administratif", a)
            .await
            .unwrap();
        assert!(n >= 1, "les élèves de la classe sont inscrits d'office");
        let parts = ent
            .orientation_participants_for_actor(etab, adm, "administratif", a)
            .await
            .unwrap();
        assert!(parts
            .iter()
            .any(|p| p.eleve_id == lea && p.inscription == "imposee"));
        // Pointage : encadrant ou gestionnaire seulement.
        assert!(interdit(
            ent.orientation_pointer_for_actor(
                etab,
                prof,
                "prof",
                a,
                lea,
                Pointage {
                    presence: "present".into()
                }
            )
            .await
        ));
        assert!(refus(
            ent.orientation_pointer_for_actor(
                etab,
                adm,
                "administratif",
                a,
                lea,
                Pointage {
                    presence: "peut-etre".into()
                }
            )
            .await
        ));
        ent.orientation_encadrant_ajouter_for_actor(etab, adm, "administratif", a, prof)
            .await
            .unwrap();
        ent.orientation_pointer_for_actor(
            etab,
            prof,
            "prof",
            a,
            lea,
            Pointage {
                presence: "present".into(),
            },
        )
        .await
        .unwrap();
        let equipe = ent
            .orientation_equipe_for_actor(etab, adm, "administratif", a)
            .await
            .unwrap();
        assert!(equipe.encadrants.iter().any(|m| m.id == prof));
        assert!(
            equipe
                .publics
                .iter()
                .any(|m| m.libelle == "Niveau Troisième test OR2"),
            "{equipe:?}"
        );
        assert!(interdit(
            ent.orientation_equipe_for_actor(etab, par, "parent", a)
                .await
        ));
        assert!(!ent
            .orientation_activites_for_actor(etab, adm, "administratif", None)
            .await
            .unwrap()
            .is_empty());
        let m = ModifActivite {
            titre: "Forum des métiers 2027".into(),
            description: None,
            debut,
            fin: debut + Duration::hours(4),
            lieu: None,
            capacite: None,
            version: 0,
        };
        assert!(
            conflit(
                ent.orientation_activite_modifier_for_actor(
                    etab,
                    adm,
                    "administratif",
                    a,
                    m.clone()
                )
                .await
            ),
            "version périmée"
        );
        let v = ent
            .orientation_activites_for_actor(etab, adm, "administratif", None)
            .await
            .unwrap()
            .into_iter()
            .find(|x| x.id == a)
            .unwrap();
        ent.orientation_activite_modifier_for_actor(
            etab,
            adm,
            "administratif",
            a,
            ModifActivite {
                version: v.version,
                ..m
            },
        )
        .await
        .unwrap();
        ent.orientation_activite_clore_for_actor(etab, adm, "administratif", a)
            .await
            .unwrap();
        assert!(
            conflit(
                ent.orientation_activite_annuler_for_actor(etab, adm, "administratif", a)
                    .await
            ),
            "tenue : plus d'annulation"
        );
        // Garde SQL : une activité tenue ne se réécrit pas.
        assert!(sqlx::query(
            "UPDATE ent_ori_activite SET titre = 'x' WHERE etablissement_id = $1 AND id = $2"
        )
        .bind(etab)
        .bind(a)
        .execute(pool)
        .await
        .is_err());
    }

    ent.orientation_activite_publier_for_actor(etab, adm, "administratif", a)
        .await
        .ok();
    let plan = ent
        .orientation_plan_for_actor(etab, dir, "direction", None)
        .await
        .unwrap();
    let nv = plan.iter().find(|p| p.niveau_id == niveau).unwrap();
    assert!(
        !nv.trou && nv.planifiees >= 1,
        "l'activité comble le niveau"
    );

    // Volontaires : capacité 1, liste d'attente, promotion à la désinscription.
    let v = ent
        .orientation_activite_creer_for_actor(
            etab,
            adm,
            "administratif",
            nouv(t, "volontaires", Some(1)),
        )
        .await
        .unwrap();
    assert!(
        conflit(
            ent.orientation_inscrire_for_actor(etab, adm, "administratif", v, lea)
                .await
        ),
        "brouillon : pas d'inscription"
    );
    ent.orientation_activite_publier_for_actor(etab, adm, "administratif", v)
        .await
        .unwrap();
    let el2 = cast.eleve_tom_id;
    assert_eq!(
        ent.orientation_inscrire_for_actor(etab, adm, "administratif", v, lea)
            .await
            .unwrap(),
        "volontaire"
    );
    assert_eq!(
        ent.orientation_inscrire_for_actor(etab, adm, "administratif", v, el2)
            .await
            .unwrap(),
        "attente"
    );
    assert!(
        conflit(
            ent.orientation_inscrire_for_actor(etab, adm, "administratif", v, lea)
                .await
        ),
        "déjà inscrit"
    );
    assert!(refus(
        ent.orientation_pointer_for_actor(
            etab,
            adm,
            "administratif",
            v,
            el2,
            Pointage {
                presence: "present".into()
            }
        )
        .await
    ));
    ent.orientation_desinscrire_for_actor(etab, adm, "administratif", v, lea)
        .await
        .unwrap();
    let parts = ent
        .orientation_participants_for_actor(etab, adm, "administratif", v)
        .await
        .unwrap();
    assert!(
        parts
            .iter()
            .any(|p| p.eleve_id == el2 && p.inscription == "volontaire"),
        "le premier en attente prend la place"
    );
    ent.orientation_activite_annuler_for_actor(etab, adm, "administratif", v)
        .await
        .unwrap();
    assert!(conflit(
        ent.orientation_inscrire_for_actor(etab, adm, "administratif", v, lea)
            .await
    ));

    // Élèves sans activité : liste réservée aux gestionnaires.
    assert!(interdit(
        ent.orientation_sans_activite_for_actor(etab, cpe, "cpe", niveau, None)
            .await
    ));
    ent.orientation_sans_activite_for_actor(etab, adm, "administratif", niveau, None)
        .await
        .unwrap();
    // Élève protégé : absent pour le secrétariat, présent pour l'encadrant qui en répond ce jour-là.
    let p = ent
        .orientation_activite_creer_for_actor(
            etab,
            adm,
            "administratif",
            nouv(t, "volontaires", Some(5)),
        )
        .await
        .unwrap();
    ent.orientation_activite_publier_for_actor(etab, adm, "administratif", p)
        .await
        .unwrap();
    // ORI-125 : l'élève voit l'activité et s'inscrit lui-même ; sa famille la voit sans pouvoir inscrire.
    let lui = cast
        .eleves
        .iter()
        .find(|e| e.id == lea)
        .and_then(|e| e.compte.as_ref())
        .expect("compte élève")
        .user_id;
    let liste = ent
        .orientation_activites_eleve_for_actor(etab, lui, "eleve", lea)
        .await
        .unwrap();
    assert!(liste
        .iter()
        .any(|a| a.id == p && a.volontaires && a.ouverte && a.inscription.is_none()));
    assert!(interdit(
        ent.orientation_m_inscrire_for_actor(etab, par, "parent", p, lea)
            .await
    ));
    assert!(
        ent.orientation_activites_eleve_for_actor(etab, par, "parent", el2)
            .await
            .is_err(),
        "parent d'un autre élève"
    );
    assert!(
        ent.orientation_m_inscrire_for_actor(etab, lui, "eleve", p, el2)
            .await
            .is_err(),
        "pour un autre élève"
    );
    assert_eq!(
        ent.orientation_m_inscrire_for_actor(etab, lui, "eleve", p, lea)
            .await
            .unwrap(),
        "volontaire"
    );
    assert!(ent
        .orientation_activites_eleve_for_actor(etab, par, "parent", lea)
        .await
        .unwrap()
        .iter()
        .any(|a| a.id == p && a.inscription.as_deref() == Some("volontaire")));
    ent.orientation_me_desinscrire_for_actor(etab, lui, "eleve", p, lea)
        .await
        .unwrap();
    // Public défini sur une activité de volontaires : hors public, ni proposée ni ouverte à l'inscription.
    let hors = ent
        .orientation_activite_creer_for_actor(
            etab,
            adm,
            "administratif",
            nouv(t, "volontaires", Some(1)),
        )
        .await
        .unwrap();
    ent.orientation_activite_publier_for_actor(etab, adm, "administratif", hors)
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_ori_activite_public (id, etablissement_id, activite_id, niveau_id, cree_par) VALUES ($1, $2, $3, $4, $5)")
        .bind(Uuid::new_v4()).bind(etab).bind(hors).bind(niveau).bind(adm).execute(pool).await.unwrap();
    assert!(!ent
        .orientation_activites_eleve_for_actor(etab, lui, "eleve", lea)
        .await
        .unwrap()
        .iter()
        .any(|a| a.id == hors));
    assert!(
        ent.orientation_m_inscrire_for_actor(etab, lui, "eleve", hors, lea)
            .await
            .is_err(),
        "hors public"
    );
    // Liste d'attente : le départ d'un élève en attente ne promeut personne ; celui d'un inscrit en promeut un.
    let plein = ent
        .orientation_activite_creer_for_actor(
            etab,
            adm,
            "administratif",
            nouv(t, "volontaires", Some(1)),
        )
        .await
        .unwrap();
    ent.orientation_activite_publier_for_actor(etab, adm, "administratif", plein)
        .await
        .unwrap();
    let tom = cast.eleve_tom_id;
    let troisieme = cast
        .eleves
        .iter()
        .map(|e| e.id)
        .find(|e| *e != lea && *e != tom)
        .expect("troisième élève");
    for e in [lea, tom, troisieme] {
        ent.orientation_inscrire_for_actor(etab, adm, "administratif", plein, e)
            .await
            .unwrap();
    }
    let statut = |e: Uuid| async move {
        sqlx::query_scalar::<_, String>("SELECT inscription FROM ent_ori_participation WHERE activite_id = $1 AND eleve_id = $2")
            .bind(plein).bind(e).fetch_one(pool).await.unwrap()
    };
    ent.orientation_desinscrire_for_actor(etab, adm, "administratif", plein, tom)
        .await
        .unwrap();
    assert_eq!(
        statut(troisieme).await,
        "attente",
        "départ d'un élève en attente : aucune promotion"
    );
    ent.orientation_desinscrire_for_actor(etab, adm, "administratif", plein, lea)
        .await
        .unwrap();
    assert_eq!(
        statut(troisieme).await,
        "volontaire",
        "départ d'un inscrit : promotion"
    );
    for e in [lea, el2] {
        ent.orientation_inscrire_for_actor(etab, adm, "administratif", p, e)
            .await
            .unwrap();
    }
    ent.orientation_encadrant_ajouter_for_actor(etab, adm, "administratif", p, cpe)
        .await
        .unwrap();
    crate::tests_eleve_revue_securite::proteger(&ent, &cast, lea, &[]).await;
    let vus = |u: Uuid, r: &'static str| {
        let ent = &ent;
        async move {
            ent.orientation_participants_for_actor(etab, u, r, p)
                .await
                .unwrap()
                .iter()
                .map(|x| x.eleve_id)
                .collect::<Vec<_>>()
        }
    };
    let secretariat = vus(adm, "administratif").await;
    assert!(!secretariat.contains(&lea) && secretariat.contains(&el2));
    assert!(vus(cpe, "cpe").await.contains(&lea));
    if let Some(classe) = classe {
        let grille = ent
            .consentements_classe_for_actor(
                etab,
                adm,
                "administratif",
                crate::formulaires::OBJET_DROIT_IMAGE,
                classe,
            )
            .await
            .unwrap();
        assert!(!grille.is_empty() && grille.iter().all(|g| g.eleve_id != lea));
        assert!(ent
            .consentements_classe_for_actor(
                etab,
                dir,
                "direction",
                crate::formulaires::OBJET_DROIT_IMAGE,
                classe
            )
            .await
            .unwrap()
            .iter()
            .any(|g| g.eleve_id == lea));
    }
    let _ = ent
        .orientation_plan_copier_for_actor(
            etab,
            adm,
            "administratif",
            Uuid::new_v4(),
            Uuid::new_v4(),
        )
        .await
        .unwrap_err();
}
