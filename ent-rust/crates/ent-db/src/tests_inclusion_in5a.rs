//! Socle 35 inclusion, lot IN5a : réunions d'équipe (planification, convoqués, tenue, relevé, compte rendu, diffusion),
//! éprouvé contre PostgreSQL (feature `labo`). Sans `ENT_DATABASE_URL`, ignoré.

use super::tests_sante_s3::{evenements, interdit, labo, refus};
use crate::inclusion_in5a::{
    AjouterConvoque, AnnulerReunion, DecisionSaisie, NouveauCompteRendu, PlanifierReunion,
    PresenceSaisie, ReporterReunion, TenirReunion,
};
use crate::service::{EntDbError, PgEnt};
use chrono::{Duration, NaiveDate};
use uuid::Uuid;

fn introuvable<T>(r: Result<T, EntDbError>) -> bool {
    matches!(
        r,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    )
}

async fn agent_de(ent: &PgEnt, etab: Uuid, user: Option<Uuid>, nom: &str) -> Uuid {
    let pool = ent.pool_verif();
    if let Some(u) = user {
        let existant: Option<Uuid> = sqlx::query_scalar(
            "SELECT g.id FROM ent_agent g JOIN ent_personne p ON p.etablissement_id = g.etablissement_id AND p.id = g.personne_id
              WHERE g.etablissement_id = $1 AND p.user_id = $2")
            .bind(etab).bind(u).fetch_optional(pool).await.unwrap();
        if let Some(id) = existant {
            return id;
        }
    }
    let personne = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_personne (id, etablissement_id, nom, user_id) VALUES ($1, $2, $3, $4)",
    )
    .bind(personne)
    .bind(etab)
    .bind(format!("{nom} {personne}"))
    .bind(user)
    .execute(pool)
    .await
    .unwrap();
    let agent = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_agent (id, etablissement_id, personne_id, source) VALUES ($1, $2, $3, 'saisie')")
        .bind(agent).bind(etab).bind(personne).execute(pool).await.unwrap();
    agent
}

fn plan(eleve: Uuid, jour: NaiveDate) -> PlanifierReunion {
    PlanifierReunion {
        eleve_id: eleve,
        nature: "ess".into(),
        jour,
        heure: None,
        lieu: Some("Salle 12".into()),
        dossier_id: None,
    }
}

fn famille(user: Uuid) -> AjouterConvoque {
    AjouterConvoque {
        qualite: "famille".into(),
        agent_id: None,
        user_id: Some(user),
        nom_externe: None,
    }
}

fn dec(d: &str, code: Option<&str>) -> DecisionSaisie {
    DecisionSaisie {
        decision: d.into(),
        mesure_code: code.map(String::from),
    }
}

#[tokio::test]
async fn in5a_reunions_convocations_releve_compte_rendu_et_diffusion() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, prof, cpe) = (cast.direction.user_id, cast.prof.user_id, cast.cpe.user_id);
    let (par, par_tom) = (cast.parent_lea.user_id, cast.parent_tom.user_id);
    let (lea, tom) = (cast.eleve_lea_id, cast.eleve_tom_id);
    let pool = ent.pool_verif();
    let aujourdhui: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(pool)
        .await
        .unwrap();
    let demain = aujourdhui + Duration::days(1);
    let agent_cpe = agent_de(&ent, etab, Some(cpe), "Vie scolaire").await;
    let agent_sans_compte = agent_de(&ent, etab, None, "Sans compte").await;

    // Planification : gestionnaires seulement ; nature, dates, élève et dossier contrôlés.
    assert!(interdit(
        ent.inclusion_reunion_planifier_for_actor(etab, prof, "prof", plan(lea, aujourdhui))
            .await
    ));
    assert!(interdit(
        ent.inclusion_reunion_planifier_for_actor(etab, par, "parent", plan(lea, aujourdhui))
            .await
    ));
    assert!(refus(
        ent.inclusion_reunion_planifier_for_actor(
            etab,
            dir,
            "direction",
            PlanifierReunion {
                nature: "kermesse".into(),
                ..plan(lea, aujourdhui)
            }
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_reunion_planifier_for_actor(
            etab,
            dir,
            "direction",
            plan(lea, aujourdhui - Duration::days(1))
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_reunion_planifier_for_actor(
            etab,
            dir,
            "direction",
            plan(lea, aujourdhui + Duration::days(400))
        )
        .await
    ));
    assert!(introuvable(
        ent.inclusion_reunion_planifier_for_actor(
            etab,
            dir,
            "direction",
            plan(Uuid::new_v4(), aujourdhui)
        )
        .await
    ));
    assert!(introuvable(
        ent.inclusion_reunion_planifier_for_actor(
            etab,
            dir,
            "direction",
            PlanifierReunion {
                dossier_id: Some(Uuid::new_v4()),
                ..plan(lea, aujourdhui)
            }
        )
        .await
    ));
    let r = ent
        .inclusion_reunion_planifier_for_actor(etab, dir, "direction", plan(lea, aujourdhui))
        .await
        .unwrap();
    assert_eq!(
        (r.statut.as_str(), r.reports, r.lieu.as_deref()),
        ("planifiee", 0, Some("Salle 12"))
    );

    // Report puis retour à aujourd'hui ; réservé aux gestionnaires.
    let rep = |j| ReporterReunion {
        jour: j,
        heure: None,
    };
    assert!(interdit(
        ent.inclusion_reunion_reporter_for_actor(etab, prof, "prof", r.id, rep(demain))
            .await
    ));
    assert!(refus(
        ent.inclusion_reunion_reporter_for_actor(
            etab,
            dir,
            "direction",
            r.id,
            rep(aujourdhui - Duration::days(2))
        )
        .await
    ));
    assert_eq!(
        ent.inclusion_reunion_reporter_for_actor(etab, dir, "direction", r.id, rep(demain))
            .await
            .unwrap()
            .reports,
        1
    );
    let v = ent
        .inclusion_reunion_reporter_for_actor(etab, dir, "direction", r.id, rep(aujourdhui))
        .await
        .unwrap();
    assert_eq!((v.reports, v.jour), (2, aujourdhui));

    // Convoqués : famille titulaire, agent avec compte, intervenant extérieur ; jamais un compte étranger à l'élève.
    let conv =
        |q: &str, agent: Option<Uuid>, user: Option<Uuid>, nom: Option<&str>| AjouterConvoque {
            qualite: q.into(),
            agent_id: agent,
            user_id: user,
            nom_externe: nom.map(String::from),
        };
    assert!(interdit(
        ent.inclusion_reunion_convoquer_for_actor(etab, prof, "prof", r.id, famille(par))
            .await
    ));
    assert!(
        refus(
            ent.inclusion_reunion_convoquer_for_actor(
                etab,
                dir,
                "direction",
                r.id,
                famille(par_tom)
            )
            .await
        ),
        "pas titulaire de Léa"
    );
    assert!(refus(
        ent.inclusion_reunion_convoquer_for_actor(
            etab,
            dir,
            "direction",
            r.id,
            conv("eleve", None, Some(par), None)
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_reunion_convoquer_for_actor(
            etab,
            dir,
            "direction",
            r.id,
            conv("fantome", None, None, Some("X"))
        )
        .await
    ));
    assert!(
        refus(
            ent.inclusion_reunion_convoquer_for_actor(
                etab,
                dir,
                "direction",
                r.id,
                conv("cpe", Some(agent_cpe), None, Some("X"))
            )
            .await
        ),
        "un seul des trois"
    );
    assert!(refus(
        ent.inclusion_reunion_convoquer_for_actor(
            etab,
            dir,
            "direction",
            r.id,
            conv("cpe", Some(agent_sans_compte), None, None)
        )
        .await
    ));
    assert!(introuvable(
        ent.inclusion_reunion_convoquer_for_actor(
            etab,
            dir,
            "direction",
            r.id,
            conv("cpe", Some(Uuid::new_v4()), None, None)
        )
        .await
    ));
    // Liste des personnes convocables : les titulaires de cet élève, jamais ceux d'un autre ; gestionnaires seulement.
    assert!(interdit(
        ent.inclusion_reunion_convocables_for_actor(etab, prof, "prof", r.id)
            .await
    ));
    let possibles = ent
        .inclusion_reunion_convocables_for_actor(etab, dir, "direction", r.id)
        .await
        .unwrap();
    assert!(possibles
        .iter()
        .any(|c| c.user_id == par && c.qualite == "famille"));
    assert!(possibles.iter().all(|c| c.user_id != par_tom));
    ent.inclusion_reunion_convoquer_for_actor(etab, dir, "direction", r.id, famille(par))
        .await
        .unwrap();
    assert!(
        refus(
            ent.inclusion_reunion_convoquer_for_actor(etab, dir, "direction", r.id, famille(par))
                .await
        ),
        "déjà convoquée"
    );
    ent.inclusion_reunion_convoquer_for_actor(
        etab,
        dir,
        "direction",
        r.id,
        conv("cpe", Some(agent_cpe), None, None),
    )
    .await
    .unwrap();
    ent.inclusion_reunion_convoquer_for_actor(
        etab,
        dir,
        "direction",
        r.id,
        conv("enseignant_referent", None, None, Some("Mme Durand")),
    )
    .await
    .unwrap();
    let a_retirer = ent
        .inclusion_reunion_convoquer_for_actor(
            etab,
            dir,
            "direction",
            r.id,
            conv("autre", None, None, Some("Erreur")),
        )
        .await
        .unwrap();
    let erreur = a_retirer
        .convoques
        .iter()
        .find(|c| c.libelle.as_deref() == Some("Erreur"))
        .unwrap()
        .id;
    assert!(interdit(
        ent.inclusion_reunion_deconvoquer_for_actor(etab, prof, "prof", r.id, erreur)
            .await
    ));
    ent.inclusion_reunion_deconvoquer_for_actor(etab, dir, "direction", r.id, erreur)
        .await
        .unwrap();
    assert!(introuvable(
        ent.inclusion_reunion_deconvoquer_for_actor(etab, dir, "direction", r.id, erreur)
            .await
    ));
    let v = ent
        .inclusion_reunions_for_actor(etab, dir, "direction", lea)
        .await
        .unwrap();
    assert_eq!(v[0].convoques.len(), 3);
    assert!(evenements(&ent, etab, "inclusion.convocation").await >= 4);

    // Chacun lit sa convocation, et seulement la sienne ; pas de relevé avant la diffusion.
    let mp = ent
        .inclusion_mes_convocations_for_actor(etab, par, "parent")
        .await
        .unwrap();
    assert_eq!(
        (
            mp.len(),
            mp[0].reunion_id,
            mp[0].qualite.as_str(),
            mp[0].releve.is_none()
        ),
        (1, r.id, "famille", true)
    );
    assert_eq!(
        ent.inclusion_mes_convocations_for_actor(etab, cpe, "cpe")
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(ent
        .inclusion_mes_convocations_for_actor(etab, par_tom, "parent")
        .await
        .unwrap()
        .is_empty());
    assert!(ent
        .inclusion_mes_convocations_for_actor(etab, prof, "prof")
        .await
        .unwrap()
        .is_empty());

    // Modèle traduit (INC-237) : joint à la convocation de la famille dans la langue demandée, seulement s'il est validé.
    let sans = ent
        .inclusion_mes_convocations_langue_for_actor(etab, par, "parent", Some("ar"))
        .await
        .unwrap();
    assert!(
        sans[0].modele_traduit.is_none(),
        "pas de modèle validé : langue de l'établissement"
    );
    let nouveau = |texte: &str| crate::inclusion_in8d::NouveauModele {
        code: "convocation_reunion".into(),
        langue: "ar".into(),
        texte: texte.into(),
    };
    ent.inclusion_modele_traduit_creer_for_actor(etab, dir, "direction", nouveau("v1"))
        .await
        .unwrap();
    ent.inclusion_modele_traduit_creer_for_actor(etab, dir, "direction", nouveau("v2"))
        .await
        .unwrap();
    let avec = ent
        .inclusion_mes_convocations_langue_for_actor(etab, par, "parent", Some("ar"))
        .await
        .unwrap();
    let m = avec[0]
        .modele_traduit
        .as_ref()
        .expect("modèle validé joint");
    assert_eq!((m.version, m.texte.as_str()), (2, "v2"), "dernière version");
    assert!(ent
        .inclusion_mes_convocations_langue_for_actor(etab, par, "parent", Some("zz"))
        .await
        .unwrap()[0]
        .modele_traduit
        .is_none());
    assert!(
        ent.inclusion_mes_convocations_langue_for_actor(etab, par, "parent", Some("AR; DROP"))
            .await
            .unwrap()[0]
            .modele_traduit
            .is_none(),
        "langue mal formée ignorée"
    );
    assert!(
        ent.inclusion_mes_convocations_langue_for_actor(etab, cpe, "cpe", Some("ar"))
            .await
            .unwrap()[0]
            .modele_traduit
            .is_none(),
        "le personnel ne reçoit pas le modèle"
    );
    assert!(ent
        .inclusion_mes_convocations_for_actor(etab, par, "parent")
        .await
        .unwrap()[0]
        .modele_traduit
        .is_none());

    // Une réunion à venir ne se tient pas ; annulée, elle ne change plus.
    let futur = ent
        .inclusion_reunion_planifier_for_actor(etab, dir, "direction", plan(lea, demain))
        .await
        .unwrap();
    assert!(refus(
        ent.inclusion_reunion_tenir_for_actor(
            etab,
            dir,
            "direction",
            futur.id,
            TenirReunion {
                presences: vec![],
                decisions: vec![]
            }
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_reunion_compte_rendu_ajouter_for_actor(
            etab,
            dir,
            "direction",
            futur.id,
            NouveauCompteRendu {
                texte: "Trop tôt".into()
            }
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_reunion_diffuser_for_actor(etab, dir, "direction", futur.id)
            .await
    ));
    for _ in 0..5 {
        ent.inclusion_reunion_reporter_for_actor(etab, dir, "direction", futur.id, rep(demain))
            .await
            .unwrap();
    }
    assert!(
        refus(
            ent.inclusion_reunion_reporter_for_actor(etab, dir, "direction", futur.id, rep(demain))
                .await
        ),
        "cinq reports au plus"
    );
    assert!(interdit(
        ent.inclusion_reunion_annuler_for_actor(
            etab,
            prof,
            "prof",
            futur.id,
            AnnulerReunion {
                motif: "autre".into()
            }
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_reunion_annuler_for_actor(
            etab,
            dir,
            "direction",
            futur.id,
            AnnulerReunion {
                motif: "caprice".into()
            }
        )
        .await
    ));
    ent.inclusion_reunion_annuler_for_actor(
        etab,
        dir,
        "direction",
        futur.id,
        AnnulerReunion {
            motif: "famille_absente".into(),
        },
    )
    .await
    .unwrap();
    assert!(refus(
        ent.inclusion_reunion_annuler_for_actor(
            etab,
            dir,
            "direction",
            futur.id,
            AnnulerReunion {
                motif: "autre".into()
            }
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_reunion_convoquer_for_actor(etab, dir, "direction", futur.id, famille(par))
            .await
    ));
    assert!(sqlx::query(
        "UPDATE ent_inc_reunion SET statut = 'planifiee', annulee_motif = NULL WHERE id = $1"
    )
    .bind(futur.id)
    .execute(pool)
    .await
    .is_err());

    // Tenir : présences et relevé codé ; tout ou rien.
    let convoques = v[0].convoques.clone();
    let pid = |q: &str| convoques.iter().find(|c| c.qualite == q).unwrap().id;
    let tenir = |p: Vec<PresenceSaisie>, d: Vec<DecisionSaisie>| TenirReunion {
        presences: p,
        decisions: d,
    };
    let pres = |id: Uuid, present: bool| PresenceSaisie {
        participant_id: id,
        present,
    };
    assert!(interdit(
        ent.inclusion_reunion_tenir_for_actor(etab, prof, "prof", r.id, tenir(vec![], vec![]))
            .await
    ));
    assert!(refus(
        ent.inclusion_reunion_tenir_for_actor(
            etab,
            dir,
            "direction",
            r.id,
            tenir(vec![], vec![dec("mesure_ajoutee", None)])
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_reunion_tenir_for_actor(
            etab,
            dir,
            "direction",
            r.id,
            tenir(
                vec![],
                vec![dec("mesure_ajoutee", Some("baguette_magique"))]
            )
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_reunion_tenir_for_actor(
            etab,
            dir,
            "direction",
            r.id,
            tenir(vec![], vec![dec("demande_mdph", Some("tiers_temps"))])
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_reunion_tenir_for_actor(
            etab,
            dir,
            "direction",
            r.id,
            tenir(vec![], vec![dec("exclusion", None)])
        )
        .await
    ));
    assert!(
        refus(
            ent.inclusion_reunion_tenir_for_actor(
                etab,
                dir,
                "direction",
                r.id,
                tenir(
                    vec![],
                    vec![
                        dec("mesure_ajoutee", Some("tiers_temps")),
                        dec("mesure_ajoutee", Some("tiers_temps"))
                    ]
                )
            )
            .await
        ),
        "doublon"
    );
    assert!(
        refus(
            ent.inclusion_reunion_tenir_for_actor(
                etab,
                dir,
                "direction",
                r.id,
                tenir(
                    vec![],
                    vec![
                        dec("mesure_ajoutee", Some("tiers_temps")),
                        dec("mesure_retiree", Some("tiers_temps"))
                    ]
                )
            )
            .await
        ),
        "contradiction"
    );
    assert!(refus(
        ent.inclusion_reunion_tenir_for_actor(
            etab,
            dir,
            "direction",
            r.id,
            tenir(vec![pres(Uuid::new_v4(), true)], vec![])
        )
        .await
    ));
    let rien: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_inc_reunion_decision WHERE reunion_id = $1")
            .bind(r.id)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(rien, 0, "un refus n'écrit rien");
    let t = ent
        .inclusion_reunion_tenir_for_actor(
            etab,
            dir,
            "direction",
            r.id,
            tenir(
                vec![
                    pres(pid("famille"), true),
                    pres(pid("cpe"), true),
                    pres(pid("enseignant_referent"), false),
                ],
                vec![
                    dec("mesure_ajoutee", Some("tiers_temps")),
                    dec("demande_mdph", None),
                ],
            ),
        )
        .await
        .unwrap();
    assert_eq!((t.statut.as_str(), t.decisions.len()), ("tenue", 2));
    assert_eq!(
        t.convoques
            .iter()
            .filter(|c| c.present == Some(true))
            .count(),
        2
    );
    assert!(
        refus(
            ent.inclusion_reunion_tenir_for_actor(
                etab,
                dir,
                "direction",
                r.id,
                tenir(vec![], vec![])
            )
            .await
        ),
        "une seule fois"
    );
    assert!(refus(
        ent.inclusion_reunion_reporter_for_actor(etab, dir, "direction", r.id, rep(demain))
            .await
    ));
    assert!(evenements(&ent, etab, "inclusion.reunion_tenue").await >= 1);
    assert!(
        sqlx::query("UPDATE ent_inc_reunion SET jour = $2 WHERE id = $1")
            .bind(r.id)
            .bind(demain)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM ent_inc_reunion_decision WHERE reunion_id = $1")
            .bind(r.id)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(sqlx::query("UPDATE ent_inc_reunion_participant SET present = NOT present WHERE reunion_id = $1 AND present IS NOT NULL").bind(r.id).execute(pool).await.is_err());

    // Compte rendu : référent seulement, scellé, compléments ajoutés, avertissement doux.
    let cr = |s: &str| NouveauCompteRendu { texte: s.into() };
    assert!(interdit(
        ent.inclusion_reunion_compte_rendu_ajouter_for_actor(
            etab,
            prof,
            "prof",
            r.id,
            cr("Compte rendu")
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_reunion_compte_rendu_ajouter_for_actor(
            etab,
            dir,
            "direction",
            r.id,
            cr("   ")
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_reunion_compte_rendu_ajouter_for_actor(
            etab,
            dir,
            "direction",
            r.id,
            cr(&"a".repeat(4001))
        )
        .await
    ));
    let long = ent
        .inclusion_reunion_compte_rendu_ajouter_for_actor(
            etab,
            dir,
            "direction",
            r.id,
            cr(&"€".repeat(4000)),
        )
        .await;
    assert!(
        long.is_ok(),
        "4000 caractères de 3 octets tiennent une fois scellés : {long:?}"
    );
    let c1 = ent
        .inclusion_reunion_compte_rendu_ajouter_for_actor(
            etab,
            dir,
            "direction",
            r.id,
            cr("La famille souhaite un point en janvier."),
        )
        .await
        .unwrap();
    assert!(!c1.avertissement);
    let c2 = ent
        .inclusion_reunion_compte_rendu_ajouter_for_actor(
            etab,
            dir,
            "direction",
            r.id,
            cr("Complément : la dyslexie a été évoquée."),
        )
        .await
        .unwrap();
    assert!(c2.avertissement, "avertissement doux, le texte est accepté");
    let brut: String =
        sqlx::query_scalar("SELECT texte FROM ent_inc_reunion_compte_rendu WHERE id = $1")
            .bind(c1.id)
            .fetch_one(pool)
            .await
            .unwrap();
    assert!(brut.starts_with("enc:v1:"));
    assert!(
        sqlx::query("DELETE FROM ent_inc_reunion_compte_rendu WHERE id = $1")
            .bind(c1.id)
            .execute(pool)
            .await
            .is_err()
    );
    let l = ent
        .inclusion_reunion_comptes_rendus_for_actor(etab, dir, "direction", r.id)
        .await
        .unwrap();
    assert_eq!(
        (l.len(), l[1].texte.as_str()),
        (3, "La famille souhaite un point en janvier.")
    );
    for (u, ro) in [(prof, "prof"), (par, "parent"), (cpe, "cpe")] {
        assert!(interdit(
            ent.inclusion_reunion_comptes_rendus_for_actor(etab, u, ro, r.id)
                .await
        ));
    }
    assert!(introuvable(
        ent.inclusion_reunion_comptes_rendus_for_actor(etab, dir, "direction", Uuid::new_v4())
            .await
    ));

    // Diffusion : une fois ; la famille lit alors le relevé codé, jamais le compte rendu.
    assert!(interdit(
        ent.inclusion_reunion_diffuser_for_actor(etab, prof, "prof", r.id)
            .await
    ));
    assert!(ent
        .inclusion_mes_convocations_for_actor(etab, par, "parent")
        .await
        .unwrap()[0]
        .releve
        .is_none());
    ent.inclusion_reunion_diffuser_for_actor(etab, dir, "direction", r.id)
        .await
        .unwrap();
    assert!(
        refus(
            ent.inclusion_reunion_diffuser_for_actor(etab, dir, "direction", r.id)
                .await
        ),
        "une seule diffusion"
    );
    assert!(evenements(&ent, etab, "inclusion.releve_diffuse").await >= 1);
    let mp = ent
        .inclusion_mes_convocations_for_actor(etab, par, "parent")
        .await
        .unwrap();
    let releve = mp[0].releve.as_ref().unwrap();
    assert_eq!(releve.len(), 2);
    let traces_lecture: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_inc_acces WHERE objet = 'reunion' AND action = 'lire' AND acteur_user_id = $1").bind(par).fetch_one(pool).await.unwrap();
    assert!(
        traces_lecture >= 1,
        "la lecture d'une convocation est tracée"
    );
    assert!(releve
        .iter()
        .any(|d| d.mesure_code.as_deref() == Some("tiers_temps")
            && d.mesure_libelle.as_deref().is_some_and(|l| !l.is_empty())));
    let brut = serde_json::to_string(&mp).unwrap();
    assert!(
        !brut.contains("famille souhaite") && !brut.contains("texte"),
        "jamais le compte rendu"
    );
    // Le complément après diffusion reste possible, sans rien changer au relevé.
    ent.inclusion_reunion_compte_rendu_ajouter_for_actor(
        etab,
        dir,
        "direction",
        r.id,
        cr("Suite donnée."),
    )
    .await
    .unwrap();

    // Historique du référent ; journal sans contenu.
    assert!(interdit(
        ent.inclusion_reunions_for_actor(etab, prof, "prof", lea)
            .await
    ));
    let h = ent
        .inclusion_reunions_for_actor(etab, dir, "direction", lea)
        .await
        .unwrap();
    assert!(h.len() >= 2 && h.iter().any(|x| x.statut == "annulee"));
    assert!(ent
        .inclusion_reunions_for_actor(etab, dir, "direction", tom)
        .await
        .unwrap()
        .is_empty());

    // Titulaire qui perd l'autorité (élève majeur) : plus de convocation lue.
    let ancienne: Option<NaiveDate> =
        sqlx::query_scalar("SELECT date_naissance FROM ent_eleve WHERE id = $1")
            .bind(lea)
            .fetch_one(pool)
            .await
            .unwrap();
    let majeur = NaiveDate::from_ymd_opt(2000, 1, 1);
    for d in [majeur, ancienne] {
        let mut tx = pool.begin().await.unwrap();
        sqlx::query("SELECT set_config('ent.identite_projection', 'on', true)")
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query("UPDATE ent_eleve SET date_naissance = $2 WHERE id = $1")
            .bind(lea)
            .bind(d)
            .execute(&mut *tx)
            .await
            .unwrap();
        tx.commit().await.unwrap();
        let n = ent
            .inclusion_mes_convocations_for_actor(etab, par, "parent")
            .await
            .unwrap()
            .len();
        assert_eq!(n, if d == majeur { 0 } else { 1 });
    }
    let traces: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_inc_acces WHERE objet = 'reunion' AND acteur_user_id = $1",
    )
    .bind(dir)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(traces >= 10);
}

/// Élève protégé : un référent qui n'est pas dans le cercle ne planifie rien, ne lit ni réunions ni tutorat, et le
/// journal ne lui donne pas son nom ; la direction garde l'accès.
#[tokio::test]
async fn in5a_eleve_protege_ferme_au_referent_tiers() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, compta, lea) = (
        cast.direction.user_id,
        cast.compta.user_id,
        cast.eleve_lea_id,
    );
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let agent = agent_de(&ent, etab, Some(compta), "Referent protege").await;
    ent.inclusion_referent_designer_for_actor(
        etab,
        dir,
        "direction",
        crate::inclusion_in1::DesignerReferent { agent_id: agent },
    )
    .await
    .unwrap();
    let r = ent
        .inclusion_reunion_planifier_for_actor(etab, compta, "compta", plan(lea, jour))
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_eleve_confidentialite (id, etablissement_id, eleve_id, niveau, motif_scelle, du, decide_par)
                 VALUES ($1, $2, $3, 'renforcee', 'enc:v1:mesure', '2020-01-01', $4)")
        .bind(Uuid::new_v4()).bind(etab).bind(lea).bind(dir).execute(ent.pool_verif()).await.unwrap();
    assert!(introuvable(
        ent.inclusion_reunion_planifier_for_actor(etab, compta, "compta", plan(lea, jour))
            .await
    ));
    assert!(introuvable(
        ent.inclusion_reunions_for_actor(etab, compta, "compta", lea)
            .await
    ));
    assert!(introuvable(
        ent.inclusion_reunion_comptes_rendus_for_actor(etab, compta, "compta", r.id)
            .await
    ));
    assert!(introuvable(
        ent.inclusion_reunion_bilans_for_actor(etab, compta, "compta", r.id)
            .await
    ));
    assert!(introuvable(
        ent.inclusion_tutorats_for_actor(etab, compta, "compta", lea)
            .await
    ));
    let j = ent
        .inclusion_journal_for_actor(etab, compta, "compta", None, None)
        .await
        .unwrap();
    assert!(
        j.iter().any(|l| l.eleve_id == Some(lea))
            && j.iter()
                .filter(|l| l.eleve_id == Some(lea))
                .all(|l| l.eleve_nom.is_none())
    );
    let d = ent
        .inclusion_reunions_for_actor(etab, dir, "direction", lea)
        .await
        .unwrap();
    assert_eq!(d.len(), 1);
}
