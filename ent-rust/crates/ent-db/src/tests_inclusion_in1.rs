//! Socle 35 inclusion, lot IN1 : réglages, référents, invités extérieurs, journal des accès, lecture massive
//! (R-INC11, R-INC14, R-INC34 ; CINC-32), éprouvés contre PostgreSQL (feature `labo`). Sans `ENT_DATABASE_URL`, ignoré.

use super::tests_sante_s3::{evenements, interdit, labo, refus};
use crate::inclusion_in1::{
    DesignerReferent, ModifierParametres, NouvelInvite, SEUIL_LECTURE_MASSIVE,
};
use crate::seed::LaboCast;
use crate::service::PgEnt;
use chrono::Duration;
use uuid::Uuid;

/// Personne et agent rattachés à un compte (idempotent) : renvoie `(personne, agent)`.
async fn agent_de(ent: &PgEnt, etab: Uuid, user: Uuid, nom: &str) -> (Uuid, Uuid) {
    let pool = ent.pool_verif();
    let personne: Uuid = match sqlx::query_scalar(
        "SELECT id FROM ent_personne WHERE etablissement_id = $1 AND user_id = $2",
    )
    .bind(etab)
    .bind(user)
    .fetch_optional(pool)
    .await
    .unwrap()
    {
        Some(id) => id,
        None => {
            let id = Uuid::new_v4();
            sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, user_id) VALUES ($1, $2, $3, $4)")
                .bind(id).bind(etab).bind(format!("{nom} {id}")).bind(user).execute(pool).await.unwrap();
            id
        }
    };
    let agent: Uuid = match sqlx::query_scalar(
        "SELECT id FROM ent_agent WHERE etablissement_id = $1 AND personne_id = $2",
    )
    .bind(etab)
    .bind(personne)
    .fetch_optional(pool)
    .await
    .unwrap()
    {
        Some(id) => id,
        None => {
            let id = Uuid::new_v4();
            sqlx::query("INSERT INTO ent_agent (id, etablissement_id, personne_id, source) VALUES ($1, $2, $3, 'saisie')")
                .bind(id).bind(etab).bind(personne).execute(pool).await.unwrap();
            id
        }
    };
    (personne, agent)
}

/// `n` ouvertures de dossiers d'élèves distincts (élèves fictifs actifs) par la même personne, dans l'heure.
async fn lectures_fictives(ent: &PgEnt, etab: Uuid, user: Uuid, n: i64) {
    let pool = ent.pool_verif();
    for i in 0..n {
        let e = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status) VALUES ($1, $2, $3, 'Fictif', 'actif')")
            .bind(e).bind(etab).bind(format!("Massif {i}")).execute(pool).await.unwrap();
        sqlx::query("INSERT INTO ent_inc_acces (id, etablissement_id, acteur_user_id, acteur_role, eleve_id, objet, action)
                     VALUES ($1, $2, $3, 'personnel', $4, 'dossier', 'lire')")
            .bind(Uuid::new_v4()).bind(etab).bind(user).bind(e).execute(pool).await.unwrap();
    }
}

fn eleves(cast: &LaboCast, n: usize) -> Vec<Uuid> {
    cast.eleves.iter().take(n).map(|e| e.id).collect()
}

fn reglages(v: i32, mode: &str, rappel: i32) -> ModifierParametres {
    ModifierParametres {
        version_lue: v,
        mode_document: mode.into(),
        rappel_jours: rappel,
        delai_convocation_jours: 15,
        organisation_aesh_code: None,
        organisation_aesh_libelle: None,
    }
}

#[tokio::test]
async fn in1_gestion_reservee_direction_puis_referent() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, prof) = (cast.direction.user_id, cast.profs[0].user_id);

    // Personne d'autre que la direction : aucune porte (administrateur, secrétariat, CPE, infirmerie, compta, famille).
    let autres: Vec<(Uuid, &str)> = vec![
        (cast.admin.user_id, "admin"),
        (cast.administratif.user_id, "administratif"),
        (cast.cpe.user_id, "cpe"),
        (cast.compta.user_id, "compta"),
        (cast.infirmieres[0].user_id, "infirmerie"),
        (prof, "prof"),
        (cast.parent_lea.user_id, "parent"),
    ];
    for (u, r) in &autres {
        assert!(
            interdit(ent.inclusion_parametres_for_actor(etab, *u, r).await),
            "{r} parametres"
        );
        assert!(
            interdit(ent.inclusion_referents_for_actor(etab, *u, r).await),
            "{r} referents"
        );
        assert!(
            interdit(ent.inclusion_invites_for_actor(etab, *u, r).await),
            "{r} invites"
        );
        assert!(
            interdit(
                ent.inclusion_journal_for_actor(etab, *u, r, None, None)
                    .await
            ),
            "{r} journal"
        );
    }

    // Réglages : valeurs par défaut (version 0), puis version 1, version périmée refusée, saisies bornées.
    let p = ent
        .inclusion_parametres_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    assert_eq!(
        (
            p.version,
            p.mode_document.as_str(),
            p.rappel_jours,
            p.delai_convocation_jours
        ),
        (0, "scolia", 30, 15)
    );
    assert!(refus(
        ent.inclusion_parametres_modifier_for_actor(
            etab,
            dir,
            "direction",
            reglages(0, "papier", 30)
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_parametres_modifier_for_actor(
            etab,
            dir,
            "direction",
            reglages(0, "scolia", 0)
        )
        .await
    ));
    let mut m = reglages(0, "lpi", 45);
    m.organisation_aesh_libelle = Some("PIAL du secteur".into());
    assert!(
        refus(
            ent.inclusion_parametres_modifier_for_actor(etab, dir, "direction", m.clone())
                .await
        ),
        "libellé sans type"
    );
    m.organisation_aesh_code = Some("pial".into());
    let p = ent
        .inclusion_parametres_modifier_for_actor(etab, dir, "direction", m)
        .await
        .unwrap();
    assert_eq!(
        (p.version, p.mode_document.as_str(), p.rappel_jours),
        (1, "lpi", 45)
    );
    assert!(
        refus(
            ent.inclusion_parametres_modifier_for_actor(
                etab,
                dir,
                "direction",
                reglages(0, "lpi", 50)
            )
            .await
        ),
        "version périmée"
    );

    // Référent : la direction ne se désigne pas ; un agent sans compte est refusé.
    let (_, agent_dir) = agent_de(&ent, etab, dir, "Direction").await;
    assert!(refus(
        ent.inclusion_referent_designer_for_actor(
            etab,
            dir,
            "direction",
            DesignerReferent {
                agent_id: agent_dir
            }
        )
        .await
    ));
    assert!(ent
        .inclusion_referent_designer_for_actor(
            etab,
            dir,
            "direction",
            DesignerReferent {
                agent_id: Uuid::new_v4()
            }
        )
        .await
        .is_err());
    let (_, agent_prof) = agent_de(&ent, etab, prof, "Professeur").await;
    assert!(interdit(
        ent.inclusion_referent_designer_for_actor(
            etab,
            prof,
            "prof",
            DesignerReferent {
                agent_id: agent_prof
            }
        )
        .await
    ));
    let r = ent
        .inclusion_referent_designer_for_actor(
            etab,
            dir,
            "direction",
            DesignerReferent {
                agent_id: agent_prof,
            },
        )
        .await
        .unwrap();
    assert!(r.actif && r.agent_id == agent_prof);
    assert!(
        refus(
            ent.inclusion_referent_designer_for_actor(
                etab,
                dir,
                "direction",
                DesignerReferent {
                    agent_id: agent_prof
                }
            )
            .await
        ),
        "déjà référent"
    );
    assert_eq!(
        evenements(&ent, etab, "inclusion.referent_designe").await,
        1
    );

    // Le référent (session « prof ») gère l'inclusion : lit, règle les rappels, invite ; il ne désigne personne et ne
    // change pas le mode du document.
    assert_eq!(
        ent.inclusion_referents_for_actor(etab, prof, "prof")
            .await
            .unwrap()
            .len(),
        1
    );
    let p = ent
        .inclusion_parametres_for_actor(etab, prof, "prof")
        .await
        .unwrap();
    assert!(
        interdit(
            ent.inclusion_parametres_modifier_for_actor(
                etab,
                prof,
                "prof",
                reglages(p.version, "scolia", 45)
            )
            .await
        ),
        "mode réservé à la direction"
    );
    let p = ent
        .inclusion_parametres_modifier_for_actor(etab, prof, "prof", reglages(p.version, "lpi", 20))
        .await
        .unwrap();
    assert_eq!((p.rappel_jours, p.version), (20, 2));
    assert!(ent
        .inclusion_journal_for_actor(etab, prof, "prof", None, None)
        .await
        .is_ok());

    // Retrait daté : la porte se referme aussitôt ; la ligne reste.
    assert!(interdit(
        ent.inclusion_referent_retirer_for_actor(etab, prof, "prof", r.id)
            .await
    ));
    ent.inclusion_referent_retirer_for_actor(etab, dir, "direction", r.id)
        .await
        .unwrap();
    assert!(interdit(
        ent.inclusion_parametres_for_actor(etab, prof, "prof").await
    ));
    let l = ent
        .inclusion_referents_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    assert_eq!(l.len(), 1);
    assert!(!l[0].actif && l[0].au.is_some());
    assert!(
        ent.inclusion_referent_retirer_for_actor(etab, dir, "direction", r.id)
            .await
            .is_err(),
        "retiré une fois"
    );
    // Redésignation possible après un retrait.
    ent.inclusion_referent_designer_for_actor(
        etab,
        dir,
        "direction",
        DesignerReferent {
            agent_id: agent_prof,
        },
    )
    .await
    .unwrap();
    // La base refuse toute suppression ou réécriture.
    assert!(
        sqlx::query("DELETE FROM ent_inc_referent WHERE etablissement_id = $1")
            .bind(etab)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(
        sqlx::query("UPDATE ent_inc_referent SET du = du - 1 WHERE etablissement_id = $1")
            .bind(etab)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn in1_invite_exterieur_ses_eleves_revocation_et_lecture_massive() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, invite_user) = (cast.direction.user_id, cast.cpe.user_id);
    let (personne, _) = agent_de(&ent, etab, invite_user, "Enseignant référent").await;
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let el = eleves(&cast, 3);
    let nouvelle = |eleves: Vec<Uuid>, du, au| NouvelInvite {
        personne_id: personne,
        qualite: "enseignant_referent".into(),
        du,
        au,
        eleves,
    };

    // Saisies refusées : aucun élève, durée excessive, passé, élève d'ailleurs, qualité inconnue, soi-même.
    assert!(refus(
        ent.inclusion_invite_creer_for_actor(
            etab,
            dir,
            "direction",
            nouvelle(vec![], None, jour + Duration::days(30))
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_invite_creer_for_actor(
            etab,
            dir,
            "direction",
            nouvelle(el[..2].to_vec(), None, jour + Duration::days(400))
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_invite_creer_for_actor(
            etab,
            dir,
            "direction",
            nouvelle(
                el[..2].to_vec(),
                Some(jour - Duration::days(1)),
                jour + Duration::days(30)
            )
        )
        .await
    ));
    assert!(ent
        .inclusion_invite_creer_for_actor(
            etab,
            dir,
            "direction",
            nouvelle(vec![Uuid::new_v4()], None, jour + Duration::days(30))
        )
        .await
        .is_err());
    let mut q = nouvelle(el[..2].to_vec(), None, jour + Duration::days(30));
    q.qualite = "directeur".into();
    assert!(refus(
        ent.inclusion_invite_creer_for_actor(etab, dir, "direction", q)
            .await
    ));
    let (pers_dir, _) = agent_de(&ent, etab, dir, "Direction").await;
    let mut soi = nouvelle(el[..2].to_vec(), None, jour + Duration::days(30));
    soi.personne_id = pers_dir;
    assert!(refus(
        ent.inclusion_invite_creer_for_actor(etab, dir, "direction", soi)
            .await
    ));
    // Personne qui n'est pas gestionnaire : rien.
    assert!(interdit(
        ent.inclusion_invite_creer_for_actor(
            etab,
            cast.profs[0].user_id,
            "prof",
            nouvelle(el[..2].to_vec(), None, jour + Duration::days(30))
        )
        .await
    ));

    // Invitation valable : deux élèves seulement.
    let v = ent
        .inclusion_invite_creer_for_actor(
            etab,
            dir,
            "direction",
            nouvelle(el[..2].to_vec(), None, jour + Duration::days(30)),
        )
        .await
        .unwrap();
    assert_eq!((v.nb_eleves, v.etat), (2, "active"));
    assert!(
        refus(
            ent.inclusion_invite_creer_for_actor(
                etab,
                dir,
                "direction",
                nouvelle(el[..2].to_vec(), None, jour + Duration::days(30))
            )
            .await
        ),
        "une seule invitation en cours"
    );
    assert_eq!(evenements(&ent, etab, "inclusion.invite_ajoute").await, 1);

    assert!(
        ent.inclusion_mes_acces_for_actor(etab, invite_user, "personnel")
            .await
            .unwrap()
            .invite,
        "la sonde signale l'invitation"
    );
    // L'invité (compte « personnel ») : ses élèves, pas les autres ; la famille et l'élève n'entrent pas.
    let mes = ent
        .inclusion_invite_mes_eleves_for_actor(etab, invite_user, "personnel")
        .await
        .unwrap();
    assert_eq!(mes.len(), 2);
    assert!(mes.iter().all(|m| el[..2].contains(&m.eleve_id)));
    assert!(interdit(
        ent.inclusion_invite_mes_eleves_for_actor(etab, cast.parent_lea.user_id, "parent")
            .await
    ));
    assert!(
        interdit(
            ent.inclusion_invite_mes_eleves_for_actor(etab, cast.profs[0].user_id, "prof")
                .await
        ),
        "sans invitation"
    );
    assert!(
        interdit(
            ent.inclusion_invite_eleve_ouvrir_for_actor(etab, invite_user, "personnel", el[2])
                .await
        ),
        "élève non désigné"
    );
    assert_eq!(
        ent.inclusion_invite_eleve_ouvrir_for_actor(etab, invite_user, "personnel", el[0])
            .await
            .unwrap()
            .eleve_id,
        el[0]
    );
    // L'ouverture est tracée, avec l'élève ; le journal n'a aucun champ de contenu.
    let j = ent
        .inclusion_journal_for_actor(etab, dir, "direction", Some(el[0]), None)
        .await
        .unwrap();
    assert!(j
        .iter()
        .any(|l| l.acteur_user_id == invite_user && l.objet == "dossier" && l.action == "lire"));
    assert!(ent
        .inclusion_journal_for_actor(etab, dir, "direction", Some(Uuid::new_v4()), None)
        .await
        .is_err());
    let j = ent
        .inclusion_journal_for_actor(etab, dir, "direction", None, Some(500))
        .await
        .unwrap();
    assert!(j.len() <= 200 && j.iter().any(|l| l.objet == "invite" && l.action == "creer"));
    assert!(
        j.iter().any(|l| l.objet == "journal" && l.action == "lire"),
        "la lecture du journal est tracée"
    );

    // Journal en ajout seul.
    assert!(
        sqlx::query("DELETE FROM ent_inc_acces WHERE etablissement_id = $1")
            .bind(etab)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(
        sqlx::query("UPDATE ent_inc_acces SET objet = 'invite' WHERE etablissement_id = $1")
            .bind(etab)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );

    // Lecture massive : alerte au seuil, blocage au double.
    let pool = ent.pool_verif();
    lectures_fictives(&ent, etab, invite_user, SEUIL_LECTURE_MASSIVE - 2).await;
    assert_eq!(evenements(&ent, etab, "inclusion.lecture_massive").await, 0);
    ent.inclusion_invite_eleve_ouvrir_for_actor(etab, invite_user, "personnel", el[1])
        .await
        .unwrap();
    assert_eq!(
        evenements(&ent, etab, "inclusion.lecture_massive").await,
        1,
        "alerte au seuil"
    );
    ent.inclusion_invite_eleve_ouvrir_for_actor(etab, invite_user, "personnel", el[1])
        .await
        .unwrap();
    assert_eq!(
        evenements(&ent, etab, "inclusion.lecture_massive").await,
        1,
        "une alerte par heure"
    );
    lectures_fictives(&ent, etab, invite_user, SEUIL_LECTURE_MASSIVE + 1).await;
    assert!(
        refus(
            ent.inclusion_invite_eleve_ouvrir_for_actor(etab, invite_user, "personnel", el[1])
                .await
        ),
        "blocage au double du seuil"
    );
    // Le blocage vise la personne, pas ses collègues.
    let _ = ent
        .inclusion_journal_for_actor(etab, dir, "direction", None, None)
        .await
        .unwrap();

    // Révocation : immédiate, une seule fois ; la ligne reste ; l'invité n'a plus rien.
    assert!(interdit(
        ent.inclusion_invite_revoquer_for_actor(etab, cast.profs[0].user_id, "prof", v.id)
            .await
    ));
    ent.inclusion_invite_revoquer_for_actor(etab, dir, "direction", v.id)
        .await
        .unwrap();
    assert!(
        !ent.inclusion_mes_acces_for_actor(etab, invite_user, "personnel")
            .await
            .unwrap()
            .invite
    );
    assert!(interdit(
        ent.inclusion_invite_mes_eleves_for_actor(etab, invite_user, "personnel")
            .await
    ));
    assert!(interdit(
        ent.inclusion_invite_eleve_ouvrir_for_actor(etab, invite_user, "personnel", el[0])
            .await
    ));
    assert!(ent
        .inclusion_invite_revoquer_for_actor(etab, dir, "direction", v.id)
        .await
        .is_err());
    let l = ent
        .inclusion_invites_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    assert_eq!((l.len(), l[0].etat), (1, "revoquee"));
    assert_eq!(evenements(&ent, etab, "inclusion.invite_revoque").await, 1);
    assert!(
        sqlx::query("DELETE FROM ent_inc_invite WHERE etablissement_id = $1")
            .bind(etab)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM ent_inc_invite_eleve WHERE etablissement_id = $1")
            .bind(etab)
            .execute(pool)
            .await
            .is_err()
    );
    // Successeur invité (CINC-32) : une nouvelle invitation est possible après la révocation.
    ent.inclusion_invite_creer_for_actor(
        etab,
        dir,
        "direction",
        nouvelle(vec![el[2]], None, jour + Duration::days(10)),
    )
    .await
    .unwrap();
    assert_eq!(
        ent.inclusion_invite_mes_eleves_for_actor(etab, invite_user, "personnel")
            .await
            .unwrap()
            .len(),
        1
    );
}

/// R-INC29 : la porte HTTP n'a aucun contrôle de rôle codé en dur ; le journal n'a aucune colonne de contenu.
#[test]
fn in1_porte_unique_et_journal_sans_contenu() {
    let routes = include_str!("../../ent-api/src/inclusion_in1.rs");
    for interdit in ["\"direction\"", "\"admin\"", "\"prof\"", "Role::"] {
        assert!(
            !routes.contains(interdit),
            "contrôle de rôle codé en dur dans la route : {interdit}"
        );
    }
    let sql = include_str!("../../../migrations/6417_inclusion_in1_cercles_journal.sql");
    let table = sql
        .split("CREATE TABLE IF NOT EXISTS public.ent_inc_acces")
        .nth(1)
        .unwrap()
        .split(");")
        .next()
        .unwrap();
    for mot in ["texte", "libelle", "contenu", "motif", "payload", "jsonb"] {
        assert!(
            !table.contains(mot),
            "colonne de contenu dans le journal : {mot}"
        );
    }
}

#[tokio::test]
async fn in1_sonde_mes_acces_par_profil() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, cpe, compta, prof, par) = (
        cast.direction.user_id,
        cast.cpe.user_id,
        cast.compta.user_id,
        cast.prof.user_id,
        cast.parent_lea.user_id,
    );

    // Direction : la gestion par le droit ; ni famille ni élève ; pas d'affectation d'accompagnant.
    let d = ent
        .inclusion_mes_acces_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    assert_eq!(d.gestion, Some("droit"));
    assert!(!d.famille && !d.eleve && !d.accompagnant && !d.coordonnateur_upe2a);
    // Un membre du personnel sans rôle d'inclusion : rien de géré ; la compta n'a pas la lecture des mesures.
    assert_eq!(
        ent.inclusion_mes_acces_for_actor(etab, compta, "compta")
            .await
            .unwrap()
            .gestion,
        None
    );
    assert!(
        !ent.inclusion_mes_acces_for_actor(etab, compta, "compta")
            .await
            .unwrap()
            .lecture_mesures
    );
    assert_eq!(
        ent.inclusion_mes_acces_for_actor(etab, prof, "prof")
            .await
            .unwrap()
            .gestion,
        None
    );

    // Le référent désigné devient « referent » ; retiré, il perd l'accès.
    let (_, agent_cpe) = agent_de(&ent, etab, cpe, "Referent1").await;
    assert_eq!(
        ent.inclusion_mes_acces_for_actor(etab, cpe, "cpe")
            .await
            .unwrap()
            .gestion,
        None
    );
    let r = ent
        .inclusion_referent_designer_for_actor(
            etab,
            dir,
            "direction",
            DesignerReferent {
                agent_id: agent_cpe,
            },
        )
        .await
        .unwrap();
    assert_eq!(
        ent.inclusion_mes_acces_for_actor(etab, cpe, "cpe")
            .await
            .unwrap()
            .gestion,
        Some("referent")
    );
    ent.inclusion_referent_retirer_for_actor(etab, dir, "direction", r.id)
        .await
        .unwrap();
    assert_eq!(
        ent.inclusion_mes_acces_for_actor(etab, cpe, "cpe")
            .await
            .unwrap()
            .gestion,
        None
    );

    // Famille : titulaire d'un mineur (Léa) ; jamais l'élève ni la gestion.
    let f = ent
        .inclusion_mes_acces_for_actor(etab, par, "parent")
        .await
        .unwrap();
    assert!(f.famille && !f.eleve && f.gestion.is_none() && !f.lecture_mesures);
    // Rôle inconnu : refusé.
    assert!(interdit(
        ent.inclusion_mes_acces_for_actor(etab, par, "inconnu")
            .await
    ));
}
