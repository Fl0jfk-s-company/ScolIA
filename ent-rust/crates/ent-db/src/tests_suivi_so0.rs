//! Socle 36, lot SO0 « correctifs urgents » (`36_SUIVI_SOCIAL.md` §2.2, §16, §24) contre la base locale de test
//! (feature `labo`). Sans `ENT_DATABASE_URL`, les scénarios sont ignorés. Données fictives seulement (R-SOC31).
//!
//! Matrice : direction, administrateur, secrétariat, CPE, professeur ne touchent à aucune route du suivi
//! psychologique ; le psychologue n'a ni le dossier de tous les élèves ni le journal ; une famille sans autorité, visée
//! par une interdiction ou parente d'un élève majeur ne lit rien ; les événements sont muets ; chaque écriture du
//! dossier est figée ; plus aucune note clinique n'entre dans la base principale.

use super::*;
use crate::tests_formulaires_fo0::{parent_en_plus, retirer_parent};
use chrono::Duration;
use domain_eleve::{today_utc, CreerEntretienPsy, CreerRdvPsy, EntretienPsyKind, UpsertDossierPsy};
use ent_auth::{modele_par_defaut, Action, Role};
use uuid::Uuid;

const SO0_AXES: &str = "SO0-axes-anxiete-scolaire";

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    ent.activer_module_sante_test(cast.etablissement_id).await;
    Some((ent, cast))
}

fn dossier(cast: &LaboCast, eleve: Uuid, axes: &str, signale: bool) -> UpsertDossierPsy {
    UpsertDossierPsy {
        etablissement_id: cast.etablissement_id,
        eleve_id: eleve,
        axes_suivi: axes.into(),
        contacts_externes: String::new(),
        note_confidentielle: String::new(),
        suivi_actif: true,
        signale_famille: signale,
        actor_user_id: cast.psys[0].user_id,
    }
}

fn entretien(cast: &LaboCast, eleve: Uuid) -> CreerEntretienPsy {
    CreerEntretienPsy {
        etablissement_id: cast.etablissement_id,
        eleve_id: eleve,
        jour: today_utc(),
        kind: EntretienPsyKind::Crise,
        duree_minutes: 45,
        note_confidentielle: String::new(),
        signale_famille: true,
        actor_user_id: cast.psys[0].user_id,
    }
}

fn rdv(cast: &LaboCast, eleve: Uuid) -> CreerRdvPsy {
    CreerRdvPsy {
        etablissement_id: cast.etablissement_id,
        eleve_id: eleve,
        jour: today_utc() + Duration::days(2),
        heure_debut: chrono::NaiveTime::from_hms_opt(14, 0, 0).unwrap(),
        heure_fin: chrono::NaiveTime::from_hms_opt(14, 45, 0).unwrap(),
        kind: EntretienPsyKind::Orientation,
        motif: "point orientation".into(),
        note_interne: String::new(),
        signale_famille: true,
        actor_user_id: cast.psys[0].user_id,
    }
}

/// Tout ce que la famille peut tenter de lire du suivi psychologique : `true` si au moins une lecture passe.
async fn famille_lit_quelque_chose(ent: &PgEnt, etab: Uuid, user: Uuid, eleve: Uuid) -> bool {
    let p = Role::Parent.as_str();
    ent.get_dossier_psy_for_actor(etab, user, p, eleve)
        .await
        .map(|d| d.is_some())
        .unwrap_or(false)
        || ent
            .list_entretiens_psy_for_actor(etab, user, p, Some(eleve), None)
            .await
            .is_ok()
        || ent
            .list_rdvs_psy_for_actor(etab, user, p, Some(eleve), None)
            .await
            .is_ok()
        || ent
            .courrier_orientation_psy_pdf_for_actor(etab, user, p, eleve)
            .await
            .is_ok()
}

/// DSOC-01 et DSOC-08 : aucun profil non psychologue ne détient `psy.*` ; le psychologue n'a ni le dossier de tous
/// les élèves ni leur journal ; aucun des deux ne lit le suivi par le service.
#[tokio::test]
async fn so0_aucun_profil_hors_psychologue_ne_lit_le_suivi_et_le_psy_n_a_ni_dossier_ni_journal() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, lea) = (cast.etablissement_id, cast.eleve_lea_id);
    for r in [
        Role::Admin,
        Role::Direction,
        Role::Administratif,
        Role::Cpe,
        Role::Compta,
        Role::Prof,
        Role::Infirmerie,
        Role::Accueil,
        Role::Personnel,
    ] {
        let m = modele_par_defaut(r);
        assert!(
            !m.iter()
                .any(|(a, _)| matches!(a, Action::PsyLire | Action::PsySaisir)),
            "{r:?} détient psy.*"
        );
    }
    let m = modele_par_defaut(Role::Psy);
    assert!(
        m.iter().any(|(a, _)| *a == Action::PsySaisir)
            && m.iter().any(|(a, _)| *a == Action::PsyLire)
    );
    assert!(
        !m.iter()
            .any(|(a, _)| matches!(a, Action::DossierLire | Action::JournalLire)),
        "psy : dossier.lire / journal.lire"
    );

    let (psy, rpsy) = (cast.psys[0].user_id, Role::Psy.as_str());
    ent.upsert_dossier_psy_for_actor(rpsy, dossier(&cast, lea, SO0_AXES, false))
        .await
        .unwrap();
    ent.creer_entretien_psy_for_actor(rpsy, entretien(&cast, lea))
        .await
        .unwrap();
    assert!(
        ent.get_dossier_psy_for_actor(etab, psy, rpsy, lea)
            .await
            .unwrap()
            .is_some(),
        "le psychologue lit"
    );

    for (u, r) in [
        (cast.admin.user_id, "admin"),
        (cast.direction.user_id, "direction"),
        (cast.administratif.user_id, "administratif"),
        (cast.cpe.user_id, "cpe"),
        (cast.prof.user_id, "prof"),
    ] {
        assert!(
            ent.get_dossier_psy_for_actor(etab, u, r, lea)
                .await
                .is_err(),
            "{r} lit le dossier psy"
        );
        assert!(
            ent.list_entretiens_psy_for_actor(etab, u, r, Some(lea), None)
                .await
                .is_err(),
            "{r} lit les entretiens"
        );
        assert!(
            ent.list_entretiens_psy_for_actor(etab, u, r, None, None)
                .await
                .is_err(),
            "{r} lit les entretiens du jour"
        );
        assert!(
            ent.list_rdvs_psy_for_actor(etab, u, r, Some(lea), None)
                .await
                .is_err(),
            "{r} lit les rendez-vous"
        );
        assert!(
            ent.courrier_orientation_psy_pdf_for_actor(etab, u, r, lea)
                .await
                .is_err(),
            "{r} télécharge le courrier"
        );
        assert!(
            ent.upsert_dossier_psy_for_actor(
                r,
                UpsertDossierPsy {
                    actor_user_id: u,
                    ..dossier(&cast, lea, "x", true)
                }
            )
            .await
            .is_err(),
            "{r} écrit le dossier"
        );
        assert!(
            ent.creer_entretien_psy_for_actor(
                r,
                CreerEntretienPsy {
                    actor_user_id: u,
                    ..entretien(&cast, lea)
                }
            )
            .await
            .is_err(),
            "{r} écrit un entretien"
        );
    }
}

/// DSOC-03 : parent sans autorité, parent visé par une interdiction, parents d'un élève majeur : rien ; le titulaire
/// lit la vue réduite (axes signalés, jamais note ni contacts) ; levée, l'accès revient.
#[tokio::test]
async fn so0_familles_sans_autorite_interdites_ou_d_un_majeur_ne_lisent_rien() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, lea) = (cast.etablissement_id, cast.eleve_lea_id);
    let d = cast.direction.user_id;
    let rpsy = Role::Psy.as_str();
    ent.upsert_dossier_psy_for_actor(
        rpsy,
        UpsertDossierPsy {
            contacts_externes: "SO0-contact-cmp".into(),
            ..dossier(&cast, lea, SO0_AXES, true)
        },
    )
    .await
    .unwrap();
    ent.creer_entretien_psy_for_actor(rpsy, entretien(&cast, lea))
        .await
        .unwrap();
    ent.creer_rdv_psy_for_actor(rpsy, rdv(&cast, lea))
        .await
        .unwrap();

    let titulaire = cast.parent_lea.user_id;
    let vu = ent
        .get_dossier_psy_for_actor(etab, titulaire, "parent", lea)
        .await
        .unwrap()
        .expect("dossier signalé");
    assert_eq!(vu.axes_suivi, SO0_AXES);
    assert!(
        vu.contacts_externes.is_empty() && vu.note_confidentielle.is_empty(),
        "la famille ne voit ni contacts ni note"
    );

    // 1. Parent sans autorité parentale : rien.
    let sans = parent_en_plus(&ent, etab, lea, false, false).await;
    assert!(
        !famille_lit_quelque_chose(&ent, etab, sans, lea).await,
        "parent sans autorité"
    );

    // 2. Titulaire visé par une interdiction : rien ; interdiction levée : l'accès revient.
    let avec = parent_en_plus(&ent, etab, lea, true, false).await;
    assert!(
        famille_lit_quelque_chose(&ent, etab, avec, lea).await,
        "un second titulaire lit"
    );
    let (personne,): (Uuid,) = sqlx::query_as(
        "SELECT personne_id FROM ent_eleve_lien WHERE etablissement_id = $1 AND user_id = $2 AND eleve_id = $3",
    )
    .bind(etab)
    .bind(avec)
    .bind(lea)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let interdiction = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_eleve_interdiction (id, etablissement_id, eleve_id, personne_id, objet, fondement, consigne, du, decide_par)
         VALUES ($1,$2,$3,$4, ARRAY['communication'], 'ordonnance_protection', 'so0-test', ent_aujourdhui_etab($2) - 1, $5)",
    )
    .bind(interdiction)
    .bind(etab)
    .bind(lea)
    .bind(personne)
    .bind(d)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    assert!(
        !famille_lit_quelque_chose(&ent, etab, avec, lea).await,
        "parent visé par une interdiction"
    );
    sqlx::query("UPDATE ent_eleve_interdiction SET levee_le = now(), levee_par = $2 WHERE id = $1")
        .bind(interdiction)
        .bind(d)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(
        famille_lit_quelque_chose(&ent, etab, avec, lea).await,
        "interdiction levée : l'accès revient"
    );

    // 3. Élève traité en majeur (émancipé, même règle que la majorité) : ses parents ne lisent plus rien.
    let capacite = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_eleve_capacite (id, etablissement_id, eleve_id, nature, du, piece_document_id)
         VALUES ($1, $2, $3, 'emancipation', ent_aujourdhui_etab($2) - 1, $4)",
    )
    .bind(capacite)
    .bind(etab)
    .bind(lea)
    .bind(Uuid::new_v4())
    .execute(ent.pool_verif())
    .await
    .unwrap();
    assert!(
        !famille_lit_quelque_chose(&ent, etab, titulaire, lea).await,
        "parents d'un élève majeur"
    );
    sqlx::query("UPDATE ent_eleve_capacite SET levee_le = now(), levee_par = $2 WHERE id = $1")
        .bind(capacite)
        .bind(d)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(
        famille_lit_quelque_chose(&ent, etab, titulaire, lea).await,
        "mesure levée : l'accès revient"
    );
    retirer_parent(&ent, etab, sans).await;
    retirer_parent(&ent, etab, avec).await;
}

/// DSOC-04 : les événements du suivi psychologique ne portent ni nature, ni jour, ni durée, ni drapeau.
#[tokio::test]
async fn so0_evenements_muets() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, lea) = (cast.etablissement_id, cast.eleve_lea_id);
    let rpsy = Role::Psy.as_str();
    ent.upsert_dossier_psy_for_actor(rpsy, dossier(&cast, lea, SO0_AXES, true))
        .await
        .unwrap();
    let e = ent
        .creer_entretien_psy_for_actor(rpsy, entretien(&cast, lea))
        .await
        .unwrap();
    let r = ent
        .creer_rdv_psy_for_actor(rpsy, rdv(&cast, lea))
        .await
        .unwrap();
    ent.changer_statut_rdv_psy_for_actor(
        rpsy,
        domain_eleve::ChangerStatutRdvPsy {
            etablissement_id: etab,
            rdv_id: r.id,
            statut: domain_eleve::RdvPsyStatut::Honore,
            actor_user_id: cast.psys[0].user_id,
        },
    )
    .await
    .unwrap();
    let charges: Vec<(String, String)> = sqlx::query_as(
        "SELECT type, payload::text FROM ent_metier_event WHERE etablissement_id = $1 AND type LIKE 'psy.%'",
    )
    .bind(etab)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    assert!(charges.len() >= 4, "événements émis : {charges:?}");
    for (t, p) in &charges {
        for mot in [
            "crise",
            "orientation",
            "duree",
            "jour",
            "signale",
            "heure",
            "statut",
            "kind",
            "honore",
        ] {
            assert!(!p.contains(mot), "{t} : « {mot} » dans la charge {p}");
        }
    }
    // L'élève d'un entretien de « crise » n'est jamais nommé par sa nature dans l'activité de la personne.
    let _ = e;
}

/// DSOC-07 : chaque écriture du dossier est figée en ajout seul ; l'instantané ne se réécrit ni ne se supprime.
#[tokio::test]
async fn so0_instantanes_du_dossier_en_ajout_seul() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, lea) = (cast.etablissement_id, cast.eleve_lea_id);
    let rpsy = Role::Psy.as_str();
    let d1 = ent
        .upsert_dossier_psy_for_actor(rpsy, dossier(&cast, lea, "axes v1", false))
        .await
        .unwrap();
    ent.upsert_dossier_psy_for_actor(rpsy, dossier(&cast, lea, "axes v2", false))
        .await
        .unwrap();
    let n: Vec<(i32, bool)> = sqlx::query_as(
        "SELECT numero, axes_suivi <> '' FROM ent_psy_dossier_instantane WHERE dossier_id = $1 ORDER BY numero",
    )
    .bind(d1.id)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    assert!(
        n.len() >= 2 && n.windows(2).all(|w| w[1].0 == w[0].0 + 1),
        "versions consécutives : {n:?}"
    );
    for (sql, quoi) in [
        (
            "UPDATE ent_psy_dossier_instantane SET suivi_actif = false WHERE dossier_id = $1",
            "réécrit",
        ),
        (
            "DELETE FROM ent_psy_dossier_instantane WHERE dossier_id = $1",
            "supprimé",
        ),
    ] {
        assert!(
            sqlx::query(sql)
                .bind(d1.id)
                .execute(ent.pool_verif())
                .await
                .is_err(),
            "instantané {quoi}"
        );
    }
    assert!(
        sqlx::query("TRUNCATE ent_psy_dossier_instantane")
            .execute(ent.pool_verif())
            .await
            .is_err(),
        "instantanés tronqués"
    );
    let _ = etab;
}

/// DSOC-06, DSOC-09, DSOC-10 : gel des notes (service ET base), rien dans l'export de portabilité, clés composites.
#[tokio::test]
async fn so0_notes_gelees_registre_sans_export_et_cles_composites() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, lea) = (cast.etablissement_id, cast.eleve_lea_id);
    let rpsy = Role::Psy.as_str();
    // Par le service : une note est refusée, jamais écartée en silence.
    assert!(ent
        .creer_entretien_psy_for_actor(
            rpsy,
            CreerEntretienPsy {
                note_confidentielle: "SO0-note".into(),
                ..entretien(&cast, lea)
            }
        )
        .await
        .is_err());
    assert!(ent
        .creer_rdv_psy_for_actor(
            rpsy,
            CreerRdvPsy {
                note_interne: "SO0-note".into(),
                ..rdv(&cast, lea)
            }
        )
        .await
        .is_err());
    assert!(ent
        .upsert_dossier_psy_for_actor(
            rpsy,
            UpsertDossierPsy {
                note_confidentielle: "SO0-note".into(),
                ..dossier(&cast, lea, "x", false)
            }
        )
        .await
        .is_err());
    // Par la base : le déclencheur tient même si le service est contourné.
    let ecrit = sqlx::query(
        "INSERT INTO ent_psy_entretien (id, etablissement_id, eleve_id, jour, kind, duree_minutes, note_confidentielle, created_by_user_id)
         VALUES ($1, $2, $3, ent_aujourdhui_etab($2), 'individuel', 30, 'enc:v1:contournement', $4)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(lea)
    .bind(cast.psys[0].user_id)
    .execute(ent.pool_verif())
    .await;
    assert!(
        ecrit.is_err(),
        "note clinique insérée en contournant le service"
    );
    // Clé composite : un élève d'un autre établissement ne se référence pas.
    let autre = sqlx::query(
        "INSERT INTO ent_psy_entretien (id, etablissement_id, eleve_id, jour, kind, duree_minutes, note_confidentielle, created_by_user_id)
         VALUES ($1, $2, $3, ent_aujourdhui_etab($2), 'individuel', 30, '', $4)",
    )
    .bind(Uuid::new_v4())
    .bind(Uuid::new_v4())
    .bind(lea)
    .bind(cast.psys[0].user_id)
    .execute(ent.pool_verif())
    .await;
    assert!(
        autre.is_err(),
        "élève référencé depuis un autre établissement"
    );
    // Registre : ni le dossier, ni ses instantanés, ni les entretiens, ni les rendez-vous ne sont exportés.
    for t in [
        "ent_psy_dossier",
        "ent_psy_dossier_instantane",
        "ent_psy_entretien",
        "ent_psy_rdv",
    ] {
        let c = crate::registre_donnees::REGISTRE
            .iter()
            .find(|c| c.nom == t)
            .unwrap_or_else(|| panic!("{t} absente du registre"));
        assert!(
            !c.export_portabilite && c.sante,
            "{t} : export de portabilité ou santé non déclarée"
        );
    }
}
