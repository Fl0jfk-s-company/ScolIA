//! D-017 — rôles paramétrables contre la base locale de test (feature `labo`).
//! Distribution du labo : Rogue (`profs[0]`) enseigne en 4B (Harry), pas en 5A (Draco).

use super::*;
use domain_eleve::{today_utc, CreerTauxTva, DomainError};
use ent_auth::{Action, Portee, Role};
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    ent.activer_module_sante_test(cast.etablissement_id).await;
    Some((ent, cast))
}

fn droit(action: Action, portee: Portee) -> Droit {
    Droit {
        action,
        portee,
        cibles: vec![],
    }
}

fn saisie(nom: &str, droits: Vec<Droit>) -> RoleSaisie {
    RoleSaisie {
        nom: format!("{nom} {}", &Uuid::new_v4().simple().to_string()[..6]),
        description: None,
        modele: None,
        droits,
    }
}

#[tokio::test]
async fn roles_professeur_de_theatre_voit_son_atelier_sans_les_notes() {
    let Some((ent, cast)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = cast.etablissement_id;
    let dir = (cast.direction.user_id, cast.direction.role.as_str());
    let rogue = cast.profs[0].user_id;
    let (harry, draco) = (cast.eleve_lea_id, cast.eleve_tom_id);
    let prof = Role::Prof.as_str();

    // L'établissement crée l'atelier Théâtre, y inscrit Draco, nomme Rogue responsable.
    let code = format!("THEA-{}", &Uuid::new_v4().simple().to_string()[..6]);
    let g = ent
        .referentiel_creer_groupe(
            Role::Administratif.as_str(),
            etab,
            None,
            &code,
            Some("Atelier théâtre"),
            None,
        )
        .await
        .unwrap();
    ent.referentiel_affecter_eleve_groupe(
        Role::Administratif.as_str(),
        etab,
        g.id,
        draco,
        Some(today_utc()),
    )
    .await
    .unwrap();
    ent.definir_responsables_groupe_for_actor(etab, dir.0, dir.1, g.id, &[rogue])
        .await
        .unwrap();

    // Avant le rôle : Rogue ne voit pas Draco (hors de ses classes).
    assert!(!ent
        .actor_can_read_absences(etab, rogue, prof, draco)
        .await
        .unwrap());

    let role = ent
        .creer_role_for_actor(
            etab,
            dir.0,
            dir.1,
            saisie(
                "Professeur de théâtre",
                vec![
                    droit(Action::AbsencesLire, Portee::MesGroupes),
                    droit(Action::DossierLire, Portee::MesGroupes),
                    droit(Action::MessagerieEleve, Portee::MesGroupes),
                ],
            ),
        )
        .await
        .unwrap();
    ent.attribuer_role_for_actor(etab, dir.0, dir.1, role.id, rogue, None)
        .await
        .unwrap();

    // Cumul : ses classes (profil) + son atelier (rôle), sans les notes de l'atelier.
    assert!(ent
        .actor_can_read_absences(etab, rogue, prof, draco)
        .await
        .unwrap());
    assert!(ent
        .actor_can_access_msg_fil(etab, rogue, prof, draco)
        .await
        .unwrap());
    assert!(!ent
        .actor_can_read_notes(etab, rogue, prof, draco)
        .await
        .unwrap());
    assert!(ent
        .actor_can_read_notes(etab, rogue, prof, harry)
        .await
        .unwrap());
    let vs = ent
        .eleves_autorises(etab, rogue, prof, Action::AbsencesLire)
        .await
        .unwrap()
        .expect("ensemble");
    assert!(vs.contains(&draco) && vs.contains(&harry));

    // Retrait : effet immédiat.
    assert!(ent
        .retirer_role_for_actor(etab, dir.0, dir.1, role.id, rogue)
        .await
        .unwrap());
    assert!(!ent
        .actor_can_read_absences(etab, rogue, prof, draco)
        .await
        .unwrap());
    ent.supprimer_role_for_actor(etab, dir.0, dir.1, role.id)
        .await
        .unwrap();
}

#[tokio::test]
async fn roles_garde_fous_escalade_familles_et_cibles() {
    let Some((ent, cast)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = cast.etablissement_id;
    let dir = (cast.direction.user_id, cast.direction.role.as_str());
    let adm = (cast.administratif.user_id, cast.administratif.role.as_str());
    let cpe = (cast.cpe.user_id, cast.cpe.role.as_str());

    // Sans « roles.gerer » : refusé.
    let r = ent
        .creer_role_for_actor(
            etab,
            adm.0,
            adm.1,
            saisie(
                "Accueil",
                vec![droit(Action::AbsencesLire, Portee::Etablissement)],
            ),
        )
        .await;
    assert!(matches!(r, Err(EntDbError::Forbidden)), "{r:?}");

    // Portée interdite pour une action d'administration.
    let r = ent
        .creer_role_for_actor(
            etab,
            dir.0,
            dir.1,
            saisie("x", vec![droit(Action::RolesGerer, Portee::MesClasses)]),
        )
        .await;
    assert!(
        matches!(r, Err(EntDbError::Domain(DomainError::ValeurInvalide))),
        "{r:?}"
    );

    // Délégation : la direction donne à la CPE la gestion des rôles + l'absentéisme.
    let gestion = ent
        .creer_role_for_actor(
            etab,
            dir.0,
            dir.1,
            saisie(
                "Gestion VS",
                vec![droit(Action::RolesGerer, Portee::Etablissement)],
            ),
        )
        .await
        .unwrap();
    ent.attribuer_role_for_actor(etab, dir.0, dir.1, gestion.id, cpe.0, None)
        .await
        .unwrap();
    // La CPE crée un rôle qu'elle couvre (absences) : accepté…
    let ok = ent
        .creer_role_for_actor(
            etab,
            cpe.0,
            cpe.1,
            saisie(
                "Accueil",
                vec![droit(Action::AbsencesLire, Portee::Etablissement)],
            ),
        )
        .await
        .unwrap();
    // … mais pas un rôle donnant la politique de sécurité ou la saisie de notes (escalade).
    for a in [Action::SecuritePolitique, Action::NotesSaisir] {
        let r = ent
            .creer_role_for_actor(
                etab,
                cpe.0,
                cpe.1,
                saisie("Escalade", vec![droit(a, Portee::Etablissement)]),
            )
            .await;
        assert!(matches!(r, Err(EntDbError::Forbidden)), "{a:?} : {r:?}");
    }
    // Ni s'attribuer un rôle qu'elle ne couvre pas.
    let sup = ent
        .creer_role_for_actor(
            etab,
            dir.0,
            dir.1,
            saisie(
                "Notes",
                vec![droit(Action::NotesSaisir, Portee::Etablissement)],
            ),
        )
        .await
        .unwrap();
    assert!(matches!(
        ent.attribuer_role_for_actor(etab, cpe.0, cpe.1, sup.id, cpe.0, None)
            .await,
        Err(EntDbError::Forbidden)
    ));

    // Familles et élèves : jamais de rôle libre.
    assert!(matches!(
        ent.attribuer_role_for_actor(etab, dir.0, dir.1, ok.id, cast.parent_lea.user_id, None)
            .await,
        Err(EntDbError::Domain(DomainError::ValeurInvalide))
    ));
    // Cible désignée d'un autre établissement (ou inconnue) : refusée.
    let r = ent
        .creer_role_for_actor(
            etab,
            dir.0,
            dir.1,
            saisie(
                "Désigné",
                vec![Droit {
                    action: Action::NotesLire,
                    portee: Portee::Designes,
                    cibles: vec![Uuid::new_v4()],
                }],
            ),
        )
        .await;
    assert!(
        matches!(r, Err(EntDbError::Domain(DomainError::ValeurInvalide))),
        "{r:?}"
    );
    // Un autre établissement ne voit pas ces rôles.
    let autre = Uuid::new_v4();
    assert!(ent
        .list_roles_for_actor(autre, dir.0, dir.1)
        .await
        .unwrap()
        .is_empty());

    for id in [ok.id, sup.id, gestion.id] {
        ent.supprimer_role_for_actor(etab, dir.0, dir.1, id)
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn roles_portee_designee_sur_une_classe() {
    let Some((ent, cast)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = cast.etablissement_id;
    let dir = (cast.direction.user_id, cast.direction.role.as_str());
    let compta = (cast.compta.user_id, cast.compta.role.as_str());
    let (harry, draco) = (cast.eleve_lea_id, cast.eleve_tom_id);
    let classes = ent
        .referentiel_classes(Role::Direction.as_str(), etab, None, today_utc())
        .await
        .unwrap();
    let c5a = classes.iter().find(|c| c.code == "5A").expect("5A").id;
    assert!(!ent
        .actor_can_read_notes(etab, compta.0, compta.1, draco)
        .await
        .unwrap());
    let role = ent
        .creer_role_for_actor(
            etab,
            dir.0,
            dir.1,
            saisie(
                "Notes 5A",
                vec![Droit {
                    action: Action::NotesLire,
                    portee: Portee::Designes,
                    cibles: vec![c5a],
                }],
            ),
        )
        .await
        .unwrap();
    ent.attribuer_role_for_actor(etab, dir.0, dir.1, role.id, compta.0, None)
        .await
        .unwrap();
    assert!(
        ent.actor_can_read_notes(etab, compta.0, compta.1, draco)
            .await
            .unwrap(),
        "5A désignée"
    );
    assert!(
        !ent.actor_can_read_notes(etab, compta.0, compta.1, harry)
            .await
            .unwrap(),
        "4B non désignée"
    );
    ent.supprimer_role_for_actor(etab, dir.0, dir.1, role.id)
        .await
        .unwrap();
    assert!(!ent
        .actor_can_read_notes(etab, compta.0, compta.1, draco)
        .await
        .unwrap());
}

// ─────────────────────── R2 : domaines sensibles ───────────────────────

async fn passage(ent: &PgEnt, etab: Uuid, par: &LaboPersona, eleve: Uuid) {
    ent.creer_passage_infirmerie_for_actor(
        par.role.as_str(),
        domain_eleve::CreerPassageInfirmerie {
            etablissement_id: etab,
            eleve_id: eleve,
            jour: today_utc(),
            motif: domain_eleve::PassageInfirmerieMotif::Soins,
            note_soins: "r2".into(),
            visible_famille: false,
            actor_user_id: par.user_id,
        },
    )
    .await
    .expect("passage");
}

#[tokio::test]
async fn r2_infirmiere_vacataire_cantonnee_a_une_classe() {
    let Some((ent, cast)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = cast.etablissement_id;
    let dir = (cast.direction.user_id, cast.direction.role.as_str());
    let inf = &cast.infirmieres[0];
    // « Vacataire » : un personnel sans droit santé dans son profil de base.
    let vac = (cast.compta.user_id, cast.compta.role.as_str());
    let (harry, draco) = (cast.eleve_lea_id, cast.eleve_tom_id);
    passage(&ent, etab, inf, harry).await;
    passage(&ent, etab, inf, draco).await;

    // Sans le rôle : refusé partout, y compris les listes.
    assert!(matches!(
        ent.get_fiche_sante_for_actor(etab, vac.0, vac.1, draco)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.list_passages_infirmerie_for_actor(etab, vac.0, vac.1, None, None)
            .await,
        Err(EntDbError::Forbidden)
    ));

    let classes = ent
        .referentiel_classes(Role::Direction.as_str(), etab, None, today_utc())
        .await
        .unwrap();
    let c5a = classes.iter().find(|c| c.code == "5A").expect("5A").id;
    // Socle 34 S0 (SD-01) : la direction ne détient plus `sante.lire` et ne peut donc pas le déléguer (pas d'escalade) ;
    // le rôle de vacataire est posé en base (il viendra du socle 6, rôles infirmier et remplaçant, lot S1).
    assert!(ent
        .creer_role_for_actor(
            etab,
            dir.0,
            dir.1,
            saisie(
                "Infirmière vacataire",
                vec![Droit {
                    action: Action::SanteLire,
                    portee: Portee::Designes,
                    cibles: vec![c5a]
                }],
            ),
        )
        .await
        .is_err());
    let role = role_en_base(
        &ent,
        etab,
        "Infirmière vacataire",
        &[Droit {
            action: Action::SanteLire,
            portee: Portee::Designes,
            cibles: vec![c5a],
        }],
    )
    .await;
    attribuer_en_base(&ent, etab, role.id, vac.0).await;

    // Lecture : seulement la classe désignée (5A = Draco), pas 4B (Harry).
    assert!(ent
        .get_fiche_sante_for_actor(etab, vac.0, vac.1, draco)
        .await
        .is_ok());
    assert!(matches!(
        ent.get_fiche_sante_for_actor(etab, vac.0, vac.1, harry)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(ent
        .get_pai_for_actor(etab, vac.0, vac.1, draco)
        .await
        .is_ok());
    assert!(matches!(
        ent.get_pai_for_actor(etab, vac.0, vac.1, harry).await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.list_passages_infirmerie_for_actor(etab, vac.0, vac.1, Some(harry), None)
            .await,
        Err(EntDbError::Forbidden)
    ));
    // Liste du jour : filtrée sur la portée.
    let jour = ent
        .list_passages_infirmerie_for_actor(etab, vac.0, vac.1, None, None)
        .await
        .unwrap();
    assert!(!jour.is_empty());
    assert!(
        jour.iter().all(|p| p.eleve_id == draco),
        "fuite hors portée"
    );
    // Lire n'est pas saisir : la saisie reste refusée.
    let r = ent
        .creer_passage_infirmerie_for_actor(
            vac.1,
            domain_eleve::CreerPassageInfirmerie {
                etablissement_id: etab,
                eleve_id: draco,
                jour: today_utc(),
                motif: domain_eleve::PassageInfirmerieMotif::Autre,
                note_soins: String::new(),
                visible_famille: false,
                actor_user_id: vac.0,
            },
        )
        .await;
    assert!(matches!(r, Err(EntDbError::Forbidden)), "{r:?}");
    // La consultation autorisée est tracée (acteur réel).
    let (n,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_san_acces
          WHERE etablissement_id = $1 AND lecteur_id = $2 AND categorie = 'fiche'",
    )
    .bind(etab)
    .bind(vac.0)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(n, 1);

    // Retrait : effet immédiat.
    retirer_en_base(&ent, etab, role.id, vac.0).await;
    assert!(matches!(
        ent.get_fiche_sante_for_actor(etab, vac.0, vac.1, draco)
            .await,
        Err(EntDbError::Forbidden)
    ));
    // Le rôle porte un droit que la direction ne détient pas : elle ne le supprime pas non plus (pas d'escalade).
}

#[tokio::test]
async fn r2_psy_sanctions_documents_audit_sans_role_refuses_puis_ouverts() {
    let Some((ent, cast)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = cast.etablissement_id;
    let dir = (cast.direction.user_id, cast.direction.role.as_str());
    let cpe = (cast.cpe.user_id, cast.cpe.role.as_str());
    let compta = (cast.compta.user_id, cast.compta.role.as_str());
    let draco = cast.eleve_tom_id;

    // Profils historiques inchangés (aucun rôle paramétré) : la CPE n'a ni psy,
    // ni documents ; la compta n'a ni sanctions, ni audit.
    assert!(matches!(
        ent.get_dossier_psy_for_actor(etab, cpe.0, cpe.1, draco)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.list_grants_pending_pour_acteur(etab, cpe.0, cpe.1)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.discipline_membres_commission_for_actor(etab, compta.0, compta.1, None)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.list_journal_domaine_for_actor(etab, compta.0, compta.1, "consultation", 10)
            .await,
        Err(EntDbError::Forbidden)
    ));
    // … et la CPE garde ses sanctions, la direction son audit.
    assert!(ent
        .discipline_membres_commission_for_actor(etab, cpe.0, cpe.1, None)
        .await
        .is_ok());
    assert!(ent
        .list_journal_domaine_for_actor(etab, dir.0, dir.1, "consultation", 10)
        .await
        .is_ok());

    // Rôle paramétré : psy.lire (établissement), sanctions, audit, documents.
    // Socle 34 S0 (SD-01) : `psy.lire` n'est plus délégable par la direction (elle ne le détient plus) ; rôle posé en base.
    let role = role_en_base(
        &ent,
        etab,
        "Référent sensible",
        &[
            droit(Action::PsyLire, Portee::Etablissement),
            droit(Action::DisciplineCommissionGerer, Portee::Etablissement),
            droit(Action::AuditLire, Portee::Etablissement),
            droit(Action::DocumentsGererDroits, Portee::Etablissement),
        ],
    )
    .await;
    attribuer_en_base(&ent, etab, role.id, compta.0).await;
    assert!(ent
        .get_dossier_psy_for_actor(etab, compta.0, compta.1, draco)
        .await
        .is_ok());
    assert!(ent
        .discipline_membres_commission_for_actor(etab, compta.0, compta.1, None)
        .await
        .is_ok());
    assert!(ent
        .list_journal_domaine_for_actor(etab, compta.0, compta.1, "consultation", 10)
        .await
        .is_ok());
    assert!(ent
        .list_grants_pending_pour_acteur(etab, compta.0, compta.1)
        .await
        .is_ok());
    // psy.lire n'ouvre pas la saisie psy.
    let r = ent
        .upsert_dossier_psy_for_actor(
            compta.1,
            domain_eleve::UpsertDossierPsy {
                etablissement_id: etab,
                eleve_id: draco,
                suivi_actif: true,
                axes_suivi: String::new(),
                contacts_externes: String::new(),
                note_confidentielle: String::new(),
                signale_famille: false,
                actor_user_id: compta.0,
            },
        )
        .await;
    assert!(matches!(r, Err(EntDbError::Forbidden)), "{r:?}");
    retirer_en_base(&ent, etab, role.id, compta.0).await;
    assert!(matches!(
        ent.get_dossier_psy_for_actor(etab, compta.0, compta.1, draco)
            .await,
        Err(EntDbError::Forbidden)
    ));

    // Anti-escalade : la CPE (roles.gerer délégué) ne peut pas donner santé/psy/audit.
    let gestion = ent
        .creer_role_for_actor(
            etab,
            dir.0,
            dir.1,
            saisie(
                "Gestion R2",
                vec![droit(Action::RolesGerer, Portee::Etablissement)],
            ),
        )
        .await
        .unwrap();
    ent.attribuer_role_for_actor(etab, dir.0, dir.1, gestion.id, cpe.0, None)
        .await
        .unwrap();
    for a in [
        Action::SanteLire,
        Action::SanteSaisir,
        Action::PsyLire,
        Action::PsySaisir,
        Action::AuditLire,
        Action::DocumentsLire,
    ] {
        let r = ent
            .creer_role_for_actor(
                etab,
                cpe.0,
                cpe.1,
                saisie("Escalade R2", vec![droit(a, Portee::Etablissement)]),
            )
            .await;
        assert!(matches!(r, Err(EntDbError::Forbidden)), "{a:?} : {r:?}");
    }
    // Elle peut en revanche déléguer ce qu'elle a (commissions de vie scolaire).
    let ok = ent
        .creer_role_for_actor(
            etab,
            cpe.0,
            cpe.1,
            saisie(
                "Commissions déléguées",
                vec![droit(
                    Action::DisciplineCommissionGerer,
                    Portee::Etablissement,
                )],
            ),
        )
        .await
        .unwrap();
    for id in [ok.id, gestion.id] {
        ent.supprimer_role_for_actor(etab, dir.0, dir.1, id)
            .await
            .unwrap();
    }
}

// ─────────────── R2 (D-017) : domaines de gestion basculés sur le moteur ───────────────

/// Les 13 contrôles `role_can_*` de gestion et l'action qui les porte.
fn controles_r2() -> Vec<(&'static str, Action, fn(&str) -> bool)> {
    vec![
        (
            "facturation",
            Action::FacturationGerer,
            PgEnt::role_can_manage_facturation,
        ),
        (
            "bourses",
            Action::BoursesGerer,
            PgEnt::role_can_manage_bourses,
        ),
        ("edt", Action::EdtGerer, PgEnt::role_can_manage_edt),
        (
            "annonces",
            Action::AnnoncesPublier,
            PgEnt::role_can_publier_annonces,
        ),
        ("repas", Action::RepasGerer, PgEnt::role_can_manage_repas),
        (
            "scan repas",
            Action::RepasScanner,
            PgEnt::role_can_scan_repas,
        ),
        (
            "internat",
            Action::InternatGerer,
            PgEnt::role_can_gerer_internat,
        ),
        (
            "sorties",
            Action::SortiesGerer,
            PgEnt::role_can_gerer_sorties,
        ),
        (
            "contrôle sortie",
            Action::SortiesControler,
            PgEnt::role_can_controle_sortie,
        ),
        ("élèves", Action::ElevesGerer, PgEnt::role_can_manage_eleves),
        (
            "matières",
            Action::MatieresGerer,
            PgEnt::role_can_manage_matieres,
        ),
        (
            "conseils",
            Action::ConseilsGerer,
            PgEnt::role_can_gerer_conseil_classe,
        ),
        (
            "docs à signer",
            Action::DocsSignerPublier,
            PgEnt::role_can_publier_docs_a_signer,
        ),
    ]
}

fn ancien(role: Role, action: Action) -> bool {
    match action {
        Action::FacturationGerer => role.can_manage_facturation(),
        Action::FacturationLire => role.can_lire_facturation(),
        Action::BoursesGerer => role.can_manage_bourses(),
        Action::EdtGerer => role.can_manage_edt(),
        Action::AnnoncesPublier => role.can_publier_annonces(),
        Action::RepasGerer => role.can_manage_repas(),
        Action::RepasScanner => role.can_scan_repas(),
        Action::InternatGerer => role.can_gerer_internat(),
        Action::SortiesGerer => role.can_gerer_sorties(),
        Action::SortiesControler => role.can_controle_sortie(),
        Action::ElevesGerer => role.can_manage_eleves(),
        Action::MatieresGerer => role.can_manage_matieres(),
        Action::ConseilsGerer => role.can_gerer_conseil_classe(),
        Action::DocsSignerPublier => role.can_publier_docs_a_signer(),
        _ => unreachable!(),
    }
}

#[tokio::test]
async fn r2_non_regression_profils_hors_et_dans_le_contexte() {
    let Some((ent, cast)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = cast.etablissement_id;
    let personas = [
        (&cast.admin, Role::Admin),
        (&cast.direction, Role::Direction),
        (&cast.administratif, Role::Administratif),
        (&cast.compta, Role::Compta),
        (&cast.prof, Role::Prof),
        (&cast.cpe, Role::Cpe),
        (&cast.parent_lea, Role::Parent),
    ];
    for (persona, role) in personas {
        let r = role.as_str();
        for (nom, action, f) in controles_r2() {
            // Sans contexte : modèle du profil.
            assert_eq!(f(r), ancien(role, action), "hors contexte {r} × {nom}");
            // Avec le contexte réel de la personne (aucun rôle attribué) : identique.
            let dans = ent
                .avec_acteur(etab, persona.user_id, r, async { f(r) })
                .await
                .unwrap();
            assert_eq!(dans, ancien(role, action), "dans le contexte {r} × {nom}");
        }
        assert_eq!(
            PgEnt::role_can_lire_facturation(r),
            role.can_lire_facturation(),
            "lecture facturation {r}"
        );
    }
}

#[tokio::test]
async fn r2_role_accueil_obtient_exactement_ses_droits() {
    let Some((ent, cast)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = cast.etablissement_id;
    let dir = (cast.direction.user_id, cast.direction.role.as_str());
    let (user, base) = (cast.compta.user_id, Role::Compta.as_str());

    let annonce = |titre: &str| CreerAnnonce {
        etablissement_id: etab,
        titre: titre.into(),
        corps: "Fermeture exceptionnelle.".into(),
        audience: "parents".into(),
        cible_classe: None,
        actor_user_id: user,
    };
    // Avant : la comptable ne publie pas et ne contrôle pas les sorties.
    assert!(matches!(
        ent.publier_annonce_for_actor(base, annonce("Avant")).await,
        Err(EntDbError::Forbidden)
    ));

    let accueil = ent
        .creer_role_for_actor(
            etab,
            dir.0,
            dir.1,
            saisie(
                "Accueil",
                vec![
                    droit(Action::SortiesControler, Portee::Etablissement),
                    droit(Action::AnnoncesPublier, Portee::Etablissement),
                ],
            ),
        )
        .await
        .unwrap();
    ent.attribuer_role_for_actor(etab, dir.0, dir.1, accueil.id, user, None)
        .await
        .unwrap();

    let jour = today_utc();
    ent.avec_acteur(etab, user, base, async {
        // Exactement ces deux droits…
        assert!(PgEnt::role_can_controle_sortie(base));
        assert!(PgEnt::role_can_publier_annonces(base));
        ent.publier_annonce_for_actor(base, annonce("Fermeture"))
            .await
            .unwrap();
        ent.list_controles_sortie_jour_for_actor(etab, base, jour)
            .await
            .unwrap();
        // … et pas un de plus (sorties.gerer, EDT, élèves, docs à signer, internat).
        assert!(!PgEnt::role_can_gerer_sorties(base));
        assert!(!PgEnt::role_can_manage_edt(base));
        assert!(!PgEnt::role_can_manage_eleves(base));
        assert!(!PgEnt::role_can_publier_docs_a_signer(base));
        assert!(!PgEnt::role_can_gerer_internat(base));
        // Ce que le profil Compta donne déjà reste acquis.
        assert!(PgEnt::role_can_manage_facturation(base));
        assert!(matches!(
            ent.list_sortie_regles_niveau_for_actor(etab, base).await,
            Err(EntDbError::Forbidden)
        ));
    })
    .await
    .unwrap();

    // Le contexte d'un autre profil n'est jamais appliqué à un profil différent.
    ent.avec_acteur(etab, user, base, async {
        assert!(!PgEnt::role_can_publier_annonces(Role::Prof.as_str()));
    })
    .await
    .unwrap();

    // Retrait : effet immédiat à la requête suivante.
    ent.retirer_role_for_actor(etab, dir.0, dir.1, accueil.id, user)
        .await
        .unwrap();
    ent.avec_acteur(etab, user, base, async {
        assert!(!PgEnt::role_can_controle_sortie(base));
        assert!(!PgEnt::role_can_publier_annonces(base));
    })
    .await
    .unwrap();
    ent.supprimer_role_for_actor(etab, dir.0, dir.1, accueil.id)
        .await
        .unwrap();
}

#[tokio::test]
async fn r2_comptable_adjoint_lit_sans_emettre() {
    let Some((ent, cast)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = cast.etablissement_id;
    let dir = (cast.direction.user_id, cast.direction.role.as_str());
    // La CPE n'a aucun droit de facturation par son profil.
    let (user, base) = (cast.cpe.user_id, Role::Cpe.as_str());
    let tva = |code: &str| CreerTauxTva {
        etablissement_id: etab,
        code: format!("{code}{}", &Uuid::new_v4().simple().to_string()[..4]),
        libelle: "Test".into(),
        taux_bps: 550,
        actor_user_id: user,
    };
    ent.avec_acteur(etab, user, base, async {
        assert!(matches!(
            ent.list_rappels_for_actor(etab, base).await,
            Err(EntDbError::Forbidden)
        ));
    })
    .await
    .unwrap();

    let lecteur = ent
        .creer_role_for_actor(
            etab,
            dir.0,
            dir.1,
            saisie(
                "Comptable adjoint",
                vec![droit(Action::FacturationLire, Portee::Etablissement)],
            ),
        )
        .await
        .unwrap();
    ent.attribuer_role_for_actor(etab, dir.0, dir.1, lecteur.id, user, None)
        .await
        .unwrap();
    ent.avec_acteur(etab, user, base, async {
        // Lit…
        ent.list_rappels_for_actor(etab, base).await.unwrap();
        ent.list_factures_for_actor(etab, user, base).await.unwrap();
        // … n'émet ni ne paramètre rien.
        assert!(!PgEnt::role_can_manage_facturation(base));
        assert!(matches!(
            ent.creer_taux_tva_for_actor(base, tva("A")).await,
            Err(EntDbError::Forbidden)
        ));
    })
    .await
    .unwrap();
    ent.retirer_role_for_actor(etab, dir.0, dir.1, lecteur.id, user)
        .await
        .unwrap();
    ent.supprimer_role_for_actor(etab, dir.0, dir.1, lecteur.id)
        .await
        .unwrap();

    // `facturation.gerer` inclut la lecture.
    let gestion = ent
        .creer_role_for_actor(
            etab,
            dir.0,
            dir.1,
            saisie(
                "Facturation",
                vec![droit(Action::FacturationGerer, Portee::Etablissement)],
            ),
        )
        .await
        .unwrap();
    ent.attribuer_role_for_actor(etab, dir.0, dir.1, gestion.id, user, None)
        .await
        .unwrap();
    ent.avec_acteur(etab, user, base, async {
        ent.list_rappels_for_actor(etab, base).await.unwrap();
        ent.creer_taux_tva_for_actor(base, tva("B")).await.unwrap();
    })
    .await
    .unwrap();
    ent.supprimer_role_for_actor(etab, dir.0, dir.1, gestion.id)
        .await
        .unwrap();
}

#[tokio::test]
async fn r2_garde_fous_portee_et_escalade() {
    let Some((ent, cast)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = cast.etablissement_id;
    let dir = (cast.direction.user_id, cast.direction.role.as_str());
    let cpe = (cast.cpe.user_id, cast.cpe.role.as_str());

    // Les actions de gestion n'acceptent que l'établissement entier.
    for a in [
        Action::FacturationGerer,
        Action::EdtGerer,
        Action::ElevesGerer,
    ] {
        let r = ent
            .creer_role_for_actor(
                etab,
                dir.0,
                dir.1,
                saisie("x", vec![droit(a, Portee::MesClasses)]),
            )
            .await;
        assert!(
            matches!(r, Err(EntDbError::Domain(DomainError::ValeurInvalide))),
            "{a:?} : {r:?}"
        );
    }
    // La CPE reçoit la gestion des rôles, mais ne peut donner que ce qu'elle a.
    let gestion = ent
        .creer_role_for_actor(
            etab,
            dir.0,
            dir.1,
            saisie(
                "Gestion VS",
                vec![droit(Action::RolesGerer, Portee::Etablissement)],
            ),
        )
        .await
        .unwrap();
    ent.attribuer_role_for_actor(etab, dir.0, dir.1, gestion.id, cpe.0, None)
        .await
        .unwrap();
    let ok = ent
        .creer_role_for_actor(
            etab,
            cpe.0,
            cpe.1,
            saisie(
                "Sorties",
                vec![droit(Action::SortiesGerer, Portee::Etablissement)],
            ),
        )
        .await
        .unwrap();
    for a in [
        Action::FacturationGerer,
        Action::FacturationLire,
        Action::BoursesGerer,
        Action::ElevesGerer,
    ] {
        let r = ent
            .creer_role_for_actor(
                etab,
                cpe.0,
                cpe.1,
                saisie("Escalade", vec![droit(a, Portee::Etablissement)]),
            )
            .await;
        assert!(matches!(r, Err(EntDbError::Forbidden)), "{a:?} : {r:?}");
    }
    for id in [ok.id, gestion.id] {
        ent.supprimer_role_for_actor(etab, dir.0, dir.1, id)
            .await
            .unwrap();
    }
}

/// Rôle paramétré écrit directement en base (même forme que `creer_role_for_actor`), pour un droit qu'aucun profil
/// de gestion ne détient plus (santé, psy : socle 34 S0) et ne peut donc déléguer.
struct RoleEnBase {
    id: Uuid,
}

async fn role_en_base(ent: &PgEnt, etab: Uuid, nom: &str, droits: &[Droit]) -> RoleEnBase {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_role (id, etablissement_id, nom, description, modele) VALUES ($1, $2, $3, '', NULL)")
        .bind(id)
        .bind(etab)
        .bind(nom)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    for d in droits {
        sqlx::query("INSERT INTO ent_role_droit (role_id, etablissement_id, action, portee, cibles) VALUES ($1, $2, $3, $4, $5)")
            .bind(id)
            .bind(etab)
            .bind(d.action.code())
            .bind(d.portee.code())
            .bind(&d.cibles)
            .execute(ent.pool_verif())
            .await
            .unwrap();
    }
    RoleEnBase { id }
}

/// Attribution écrite en base : la direction ne peut pas non plus attribuer un rôle qui porte un droit qu'elle ne détient
/// pas (pas d'escalade).
async fn attribuer_en_base(ent: &PgEnt, etab: Uuid, role_id: Uuid, user_id: Uuid) {
    sqlx::query("INSERT INTO ent_role_attribution (role_id, etablissement_id, user_id, debut) VALUES ($1, $2, $3, ent_aujourdhui_etab($2))")
        .bind(role_id)
        .bind(etab)
        .bind(user_id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
}

/// Retrait écrit en base (même raison que `attribuer_en_base`).
async fn retirer_en_base(ent: &PgEnt, etab: Uuid, role_id: Uuid, user_id: Uuid) {
    sqlx::query("UPDATE ent_role_attribution SET clos_le = now() WHERE etablissement_id = $1 AND role_id = $2 AND user_id = $3 AND clos_le IS NULL")
        .bind(etab)
        .bind(role_id)
        .bind(user_id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
}

/// Un droit reçu pour quelques jours ne se transmet ni au-delà de sa fin, ni dans un rôle sans date.
#[tokio::test]
async fn droit_temporaire_non_transmis_au_dela_de_sa_duree() {
    let Some((ent, cast)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = cast.etablissement_id;
    let dir = (cast.direction.user_id, cast.direction.role.as_str());
    let cpe = (cast.cpe.user_id, cast.cpe.role.as_str());
    let prof = cast.profs[0].user_id;
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let fin = jour + chrono::Duration::days(5);

    // Le CPE gère les rôles sans limite, mais n'a la gestion des repas que cinq jours.
    let gestion = ent
        .creer_role_for_actor(
            etab,
            dir.0,
            dir.1,
            saisie(
                "Gestion",
                vec![droit(Action::RolesGerer, Portee::Etablissement)],
            ),
        )
        .await
        .unwrap();
    ent.attribuer_role_for_actor(etab, dir.0, dir.1, gestion.id, cpe.0, None)
        .await
        .unwrap();
    let repas = ent
        .creer_role_for_actor(
            etab,
            dir.0,
            dir.1,
            saisie(
                "Repas",
                vec![droit(Action::RepasGerer, Portee::Etablissement)],
            ),
        )
        .await
        .unwrap();
    ent.attribuer_role_for_actor(etab, dir.0, dir.1, repas.id, cpe.0, Some(fin))
        .await
        .unwrap();

    let donner = |jusqu_au: Option<chrono::NaiveDate>| {
        ent.attribuer_role_for_actor(etab, cpe.0, cpe.1, repas.id, prof, jusqu_au)
    };
    for trop in [None, Some(fin + chrono::Duration::days(1))] {
        assert!(
            matches!(
                donner(trop).await,
                Err(EntDbError::Refus(crate::service::RefusMetier::Interdit, _))
            ),
            "{trop:?}"
        );
    }
    donner(Some(fin)).await.expect("dans sa propre durée");

    // Ajouter ce droit à un rôle le donnerait sans date à tous ses porteurs.
    let mut avec_repas = saisie(
        "Vie scolaire",
        vec![droit(Action::AppelFaire, Portee::Etablissement)],
    );
    let role = ent
        .creer_role_for_actor(etab, cpe.0, cpe.1, avec_repas.clone())
        .await
        .unwrap();
    avec_repas
        .droits
        .push(droit(Action::RepasGerer, Portee::Etablissement));
    assert!(ent
        .modifier_role_for_actor(etab, cpe.0, cpe.1, role.id, avec_repas.clone())
        .await
        .is_err());
    ent.modifier_role_for_actor(etab, dir.0, dir.1, role.id, avec_repas)
        .await
        .expect("la direction détient ce droit sans limite");
}
