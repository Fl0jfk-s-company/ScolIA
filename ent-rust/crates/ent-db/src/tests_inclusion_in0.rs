//! Socle 35 (besoins éducatifs particuliers), lot IN0 « correctifs urgents » contre la base locale de test (feature
//! `labo`). Sans `ENT_DATABASE_URL`, les scénarios sont ignorés (sauf sous `CI` / `ENT_EXIGER_BASE`).
//!
//! Matrice « qui voit quoi » du §15 (pièges 1 à 6 et 8) : administrateur, secrétariat, CPE, infirmerie, psychologue,
//! comptabilité, professeur hors de ses classes, parent sans autorité, parent visé par une interdiction, parents d'un
//! élève majeur ; fiche de l'élève sans libellé libre ni nature hors cercle ; traces bloquantes ; gel de `pai` et
//! `gevasco` ; clés composées et RESTRICT (722) ; copilote qui refuse sans lire.

use super::*;
use crate::accompagnement::{DefinirAmenagement, OuvrirDispositif};
use crate::tests_formulaires_fo0::parent_en_plus;
use chrono::Duration;
use domain_eleve::today_utc;
use ent_auth::Role;
use uuid::Uuid;

/// Libellé libre « sentinelle » : il nomme un trouble et ne doit jamais sortir du cercle de gestion.
const SENT_LIBELLE: &str = "SENT-PPS-troubles-autistiques";

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |e| {
        e.install_brain_p0();
    })
    .await;
    ent.activer_module_sante_test(cast.etablissement_id).await;
    Some((ent, cast))
}

fn interdit<T: std::fmt::Debug>(r: &Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Forbidden))
}

/// La direction ouvre un PPS (libellé sentinelle) pour Léa avec un tiers-temps, et un aménagement pour Tom (Draco).
async fn preparer(ent: &PgEnt, cast: &LaboCast) -> Uuid {
    let etab = cast.etablissement_id;
    let d = cast.direction.user_id;
    let pps = ent
        .ouvrir_dispositif_for_actor(
            d,
            "direction",
            OuvrirDispositif {
                etablissement_id: etab,
                eleve_id: cast.eleve_lea_id,
                kind: "pps".into(),
                libelle: Some(SENT_LIBELLE.into()),
                document_id: None,
                date_debut: None,
                date_revision: Some(today_utc() + Duration::days(200)),
            },
        )
        .await
        .unwrap();
    // La gestion relit son libellé en clair.
    assert_eq!(pps.dispositif.libelle.as_deref(), Some(SENT_LIBELLE));
    for (eleve, code, disp) in [
        (cast.eleve_lea_id, "tiers_temps", Some(pps.dispositif.id)),
        (cast.eleve_tom_id, "salle_separee", None),
    ] {
        ent.definir_amenagement_for_actor(
            d,
            "direction",
            DefinirAmenagement {
                etablissement_id: etab,
                eleve_id: eleve,
                dispositif_id: disp,
                code: code.into(),
                portee: "les_deux".into(),
                date_fin: None,
            },
        )
        .await
        .unwrap();
    }
    pps.dispositif.id
}

/// Pièges 1 à 4 du §15 : personne hors de la direction ne liste « tous les élèves aménagés » ; l'administrateur
/// technique ne gère plus rien ; le professeur reste borné à ses classes.
#[tokio::test]
async fn in0_matrice_personnel_qui_voit_quoi() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (lea, tom) = (cast.eleve_lea_id, cast.eleve_tom_id);
    let pps = preparer(&ent, &cast).await;

    // Administrateur technique : aucune route du 35 (DINC-01).
    let admin = cast.admin.user_id;
    assert!(interdit(
        &ent.dossier_accompagnement_for_actor(etab, admin, "admin", lea)
            .await
    ));
    assert!(interdit(
        &ent.mes_amenagements_for_actor(etab, admin, "admin").await
    ));
    assert!(interdit(
        &ent.amenagements_eleve_for_actor(etab, admin, "admin", lea)
            .await
    ));
    assert!(interdit(
        &ent.dispositifs_a_reviser_for_actor(etab, admin, "admin", 365)
            .await
    ));
    assert!(interdit(
        &ent.reviser_dispositif_for_actor(etab, admin, "admin", pps, None, true)
            .await
    ));
    assert!(interdit(
        &ent.ouvrir_dispositif_for_actor(
            admin,
            "admin",
            OuvrirDispositif {
                etablissement_id: etab,
                eleve_id: tom,
                kind: "pap".into(),
                libelle: None,
                document_id: None,
                date_debut: None,
                date_revision: None,
            },
        )
        .await
    ));

    // Secrétariat, CPE, psychologue, comptabilité : plus de liste d'établissement ni de lecture par élève (DINC-02).
    let autres = [
        (cast.administratif.user_id, Role::Administratif),
        (cast.cpe.user_id, Role::Cpe),
        (cast.psys[0].user_id, Role::Psy),
        (cast.compta.user_id, Role::Compta),
    ];
    for (u, r) in autres {
        let r = r.as_str();
        assert!(
            interdit(&ent.mes_amenagements_for_actor(etab, u, r).await),
            "{r} : liste d'établissement"
        );
        assert!(
            interdit(&ent.amenagements_eleve_for_actor(etab, u, r, lea).await),
            "{r} : aménagements de Léa"
        );
        assert!(
            interdit(&ent.dossier_accompagnement_for_actor(etab, u, r, lea).await),
            "{r} : dossier"
        );
    }

    // Infirmerie : plus de liste ; le suivi (santé) reste lisible, sans libellé libre ni compte rendu.
    let inf = cast.infirmieres[0].user_id;
    assert!(interdit(
        &ent.mes_amenagements_for_actor(etab, inf, "infirmerie")
            .await
    ));
    let vue = ent
        .dossier_accompagnement_for_actor(etab, inf, "infirmerie", lea)
        .await
        .unwrap();
    assert!(vue
        .dispositifs
        .iter()
        .all(|d| d.dispositif.libelle.is_none()));
    assert!(!serde_json::to_string(&vue).unwrap().contains(SENT_LIBELLE));

    // Direction : la liste complète et le libellé en clair.
    let d = cast.direction.user_id;
    let liste = ent
        .mes_amenagements_for_actor(etab, d, "direction")
        .await
        .unwrap();
    assert!(liste.iter().any(|e| e.eleve_id == lea) && liste.iter().any(|e| e.eleve_id == tom));
    let dossier = ent
        .dossier_accompagnement_for_actor(etab, d, "direction", lea)
        .await
        .unwrap();
    assert_eq!(
        dossier.dispositifs[0].dispositif.libelle.as_deref(),
        Some(SENT_LIBELLE)
    );

    // Professeur : ses élèves seulement, ni nature ni libellé.
    let pr = cast.prof.user_id;
    let mes = ent
        .mes_amenagements_for_actor(etab, pr, "prof")
        .await
        .unwrap();
    assert!(
        mes.iter().all(|e| e.eleve_id != tom),
        "le professeur ne lit pas un élève hors de ses classes"
    );
    assert!(mes.iter().any(|e| e.eleve_id == lea));
    let texte = serde_json::to_string(&mes).unwrap();
    for interdit_txt in [SENT_LIBELLE, "pps", "\"kind\""] {
        assert!(
            !texte.contains(interdit_txt),
            "« {interdit_txt} » servi au professeur"
        );
    }
    assert!(interdit(
        &ent.amenagements_eleve_for_actor(etab, pr, "prof", tom)
            .await
    ));
    assert!(interdit(
        &ent.dossier_accompagnement_for_actor(etab, pr, "prof", lea)
            .await
    ));
}

/// Piège 5 du §15 (DINC-03) : parent sans autorité, parent visé par une interdiction, parents d'un élève majeur : rien.
#[tokio::test]
async fn in0_familles_titulaires_d_un_mineur_seulement() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let lea = cast.eleve_lea_id;
    preparer(&ent, &cast).await;
    let pool = ent.pool_verif().clone();

    // Titulaire de l'autorité parentale, lien actif : il lit.
    let p = cast.parent_lea.user_id;
    assert_eq!(
        ent.amenagements_eleve_for_actor(etab, p, "parent", lea)
            .await
            .unwrap()
            .len(),
        1
    );
    // Parent d'un autre enfant : rien.
    assert!(interdit(
        &ent.amenagements_eleve_for_actor(etab, cast.parent_tom.user_id, "parent", lea)
            .await
    ));

    // Parent lié sans autorité parentale : rien.
    let sans_autorite = parent_en_plus(&ent, etab, lea, false, false).await;
    assert!(interdit(
        &ent.amenagements_eleve_for_actor(etab, sans_autorite, "parent", lea)
            .await
    ));
    // Second titulaire (autre foyer) : il lit aussi.
    let second = parent_en_plus(&ent, etab, lea, true, false).await;
    assert!(ent
        .amenagements_eleve_for_actor(etab, second, "parent", lea)
        .await
        .is_ok());

    // Interdiction de communication active visant le second titulaire : rien ; levée : l'accès revient.
    let (personne,): (Uuid,) = sqlx::query_as(
        "SELECT personne_id FROM ent_eleve_lien_actif WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3",
    )
    .bind(etab)
    .bind(lea)
    .bind(second)
    .fetch_one(&pool)
    .await
    .unwrap();
    let interdiction = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_eleve_interdiction (id, etablissement_id, eleve_id, personne_id, objet, fondement, consigne, du, decide_par)
         VALUES ($1,$2,$3,$4, ARRAY['communication'], 'decision_justice', 'Ne rien communiquer', ent_aujourdhui() - 1, $5)",
    )
    .bind(interdiction)
    .bind(etab)
    .bind(lea)
    .bind(personne)
    .bind(cast.direction.user_id)
    .execute(&pool)
    .await
    .unwrap();
    assert!(
        interdit(
            &ent.amenagements_eleve_for_actor(etab, second, "parent", lea)
                .await
        ),
        "parent interdit"
    );
    assert!(
        ent.amenagements_eleve_for_actor(etab, p, "parent", lea)
            .await
            .is_ok(),
        "l'autre titulaire n'est pas visé"
    );
    sqlx::query("UPDATE ent_eleve_interdiction SET levee_le = now(), levee_par = $2 WHERE id = $1")
        .bind(interdiction)
        .bind(cast.direction.user_id)
        .execute(&pool)
        .await
        .unwrap();
    assert!(ent
        .amenagements_eleve_for_actor(etab, second, "parent", lea)
        .await
        .is_ok());

    // Élève majeur : ses parents ne lisent plus rien ; l'élève lit les siens.
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('ent.identite_projection', 'on', true)")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("UPDATE ent_eleve SET date_naissance = DATE '2000-01-01' WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(lea)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert!(
        interdit(
            &ent.amenagements_eleve_for_actor(etab, p, "parent", lea)
                .await
        ),
        "parents d'un majeur"
    );
    assert!(interdit(
        &ent.amenagements_eleve_for_actor(etab, second, "parent", lea)
            .await
    ));
    let compte_lea = cast
        .eleves
        .iter()
        .find(|e| e.id == lea)
        .and_then(|e| e.compte.as_ref())
        .map(|c| c.user_id);
    if let Some(c) = compte_lea {
        assert_eq!(
            ent.amenagements_eleve_for_actor(etab, c, "eleve", lea)
                .await
                .unwrap()
                .len(),
            1
        );
    }
}

/// Piège 6 du §15 (DINC-04) : la fiche de l'élève ne sert jamais le libellé libre ; la nature n'est servie qu'à la
/// direction et à l'infirmerie.
#[tokio::test]
async fn in0_fiche_eleve_sans_libelle_ni_nature_hors_cercle() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let lea = cast.eleve_lea_id;
    preparer(&ent, &cast).await;
    let jour = today_utc();

    for (u, r, voit) in [
        (cast.direction.user_id, Role::Direction, true),
        (cast.infirmieres[0].user_id, Role::Infirmerie, true),
        (cast.admin.user_id, Role::Admin, false),
        (cast.administratif.user_id, Role::Administratif, false),
        (cast.cpe.user_id, Role::Cpe, false),
        (cast.psys[0].user_id, Role::Psy, false),
        (cast.prof.user_id, Role::Prof, false),
        (cast.compta.user_id, Role::Compta, false),
        (cast.parent_lea.user_id, Role::Parent, false),
    ] {
        let r = r.as_str();
        let Some(f) = ent
            .get_dossier_for_actor(etab, u, r, lea, jour)
            .await
            .unwrap()
        else {
            assert!(!voit, "{r} : fiche attendue");
            continue;
        };
        assert_eq!(
            !f.dispositifs.is_empty(),
            voit,
            "{r} : nature du dispositif"
        );
        assert!(
            f.dispositifs.iter().all(|d| d.libelle.is_none()),
            "{r} : libellé libre servi"
        );
        let texte = serde_json::to_string(&f).unwrap();
        assert!(
            !texte.contains(SENT_LIBELLE),
            "{r} : libellé libre dans la fiche"
        );
    }
}

/// DINC-09 : lectures tracées avant d'être servies ; MIG-2 : libellé scellé au repos.
#[tokio::test]
async fn in0_traces_de_lecture_et_libelle_scelle() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let lea = cast.eleve_lea_id;
    let pps = preparer(&ent, &cast).await;
    let pool = ent.pool_verif().clone();
    let compter = |action: &'static str, acteur: Uuid| {
        let pool = pool.clone();
        async move {
            let (n,): (i64,) = sqlx::query_as(
                "SELECT count(*) FROM ent_journal_modif
                  WHERE etablissement_id = $1 AND domaine = 'consultation' AND action = $2 AND actor_user_id = $3",
            )
            .bind(etab)
            .bind(action)
            .bind(acteur)
            .fetch_one(&pool)
            .await
            .unwrap();
            n
        }
    };
    let pr = cast.prof.user_id;
    ent.amenagements_eleve_for_actor(etab, pr, "prof", lea)
        .await
        .unwrap();
    assert_eq!(compter("amenagements_eleve", pr).await, 1);
    ent.mes_amenagements_for_actor(etab, pr, "prof")
        .await
        .unwrap();
    assert_eq!(compter("mes_amenagements", pr).await, 1);
    ent.amenagements_eleve_for_actor(etab, cast.parent_lea.user_id, "parent", lea)
        .await
        .unwrap();
    assert_eq!(
        compter("amenagements_eleve", cast.parent_lea.user_id).await,
        1
    );
    // Un refus ne laisse pas de trace de lecture.
    let _ = ent
        .amenagements_eleve_for_actor(etab, pr, "prof", cast.eleve_tom_id)
        .await;
    assert_eq!(compter("amenagements_eleve", pr).await, 1);
    let d = cast.direction.user_id;
    ent.dossier_accompagnement_for_actor(etab, d, "direction", lea)
        .await
        .unwrap();
    assert_eq!(compter("dossier_accompagnement", d).await, 1);

    // Le libellé n'est jamais stocké en clair ; la trace ne le porte pas non plus.
    let (brut,): (Option<String>,) =
        sqlx::query_as("SELECT libelle FROM ent_eleve_dispositif WHERE id = $1")
            .bind(pps)
            .fetch_one(&pool)
            .await
            .unwrap();
    let brut = brut.unwrap();
    assert!(
        brut.starts_with(ent_auth::SEALED_PREFIX) && !brut.contains(SENT_LIBELLE),
        "{brut}"
    );
    let journal: Vec<(String,)> =
        sqlx::query_as("SELECT coalesce(libelle,'') || payload::text FROM ent_journal_modif WHERE etablissement_id = $1")
            .bind(etab)
            .fetch_all(&pool)
            .await
            .unwrap();
    assert!(journal.iter().all(|(l,)| !l.contains(SENT_LIBELLE)));
    let evts: Vec<(String,)> =
        sqlx::query_as("SELECT payload::text FROM ent_metier_event WHERE etablissement_id = $1")
            .bind(etab)
            .fetch_all(&pool)
            .await
            .unwrap();
    assert!(evts
        .iter()
        .all(|(l,)| !l.contains(SENT_LIBELLE) && !l.contains("\"pps\"")));
}

/// DINC-05 et DINC-08 (722) : `pai` et `gevasco` gelés ; dispositif en RESTRICT ; clés composées vers l'élève.
#[tokio::test]
async fn in0_migration_gel_restrict_et_cles_composees() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let lea = cast.eleve_lea_id;
    let pps = preparer(&ent, &cast).await;
    let pool = ent.pool_verif().clone();

    // L'application refuse d'ouvrir un GEVA-Sco ; la base refuse toute nouvelle ligne `pai` / `gevasco`.
    let r = ent
        .ouvrir_dispositif_for_actor(
            cast.direction.user_id,
            "direction",
            OuvrirDispositif {
                etablissement_id: etab,
                eleve_id: lea,
                kind: "gevasco".into(),
                libelle: None,
                document_id: None,
                date_debut: None,
                date_revision: None,
            },
        )
        .await;
    assert!(r.is_err(), "{r:?}");
    for kind in ["pai", "gevasco"] {
        let r = sqlx::query(
            "INSERT INTO ent_eleve_dispositif (id, etablissement_id, eleve_id, kind, date_debut)
             VALUES ($1, $2, $3, $4, ent_aujourdhui())",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(lea)
        .bind(kind)
        .execute(&pool)
        .await;
        assert!(r.is_err(), "{kind} inséré");
        let r = sqlx::query("UPDATE ent_eleve_dispositif SET kind = $2 WHERE id = $1")
            .bind(pps)
            .bind(kind)
            .execute(&pool)
            .await;
        assert!(r.is_err(), "passage vers {kind}");
    }

    // Un dispositif qui porte un aménagement ne se supprime pas (RESTRICT, plus de SET NULL).
    let r = sqlx::query("DELETE FROM ent_eleve_dispositif WHERE id = $1")
        .bind(pps)
        .execute(&pool)
        .await;
    assert!(r.is_err(), "dispositif supprimé sous ses aménagements");

    // Aménagement rattaché à l'élève d'un autre établissement, ou à un dispositif d'un autre établissement : refusé.
    let autre_etab = Uuid::new_v4();
    let r = sqlx::query(
        "INSERT INTO ent_amenagement (id, etablissement_id, eleve_id, code, portee, date_debut, defini_par_user_id)
         VALUES ($1, $2, $3, 'tiers_temps', 'cours', ent_aujourdhui(), $4)",
    )
    .bind(Uuid::new_v4())
    .bind(autre_etab)
    .bind(lea)
    .bind(cast.direction.user_id)
    .execute(&pool)
    .await;
    assert!(r.is_err(), "élève d'un autre établissement");
    let r = sqlx::query(
        "INSERT INTO ent_equipe_reunion (id, etablissement_id, eleve_id, dispositif_id, kind, date_reunion, cree_par_user_id)
         VALUES ($1, $2, $3, $4, 'equipe_suivi', ent_aujourdhui(), $5)",
    )
    .bind(Uuid::new_v4())
    .bind(autre_etab)
    .bind(lea)
    .bind(pps)
    .bind(cast.direction.user_id)
    .execute(&pool)
    .await;
    assert!(r.is_err(), "dispositif d'un autre établissement");

    // Les six clés sont validées sur la base de test.
    let (n,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM pg_constraint WHERE convalidated AND conname = ANY($1)",
    )
    .bind(
        &[
            "ent_amenagement_eleve_etab_fkey",
            "ent_aesh_affectation_eleve_etab_fkey",
            "ent_equipe_reunion_eleve_etab_fkey",
            "ent_amenagement_dispositif_etab_fkey",
            "ent_aesh_affectation_dispositif_etab_fkey",
            "ent_equipe_reunion_dispositif_etab_fkey",
        ][..],
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(n, 6);
}

/// Piège 8 du §15 (« IA sans 35 ») : le copilote refuse sans rien lire, même pour la direction.
#[tokio::test]
async fn in0_copilote_refuse_les_besoins_particuliers() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    preparer(&ent, &cast).await;
    for (u, r) in [
        (cast.direction.user_id, "direction"),
        (cast.prof.user_id, "prof"),
        (cast.cpe.user_id, "cpe"),
    ] {
        for q in [
            "Combien d'élèves ont un PAP ?",
            "Quels élèves ont un tiers-temps en 4B ?",
            "Qui a une AESH ?",
        ] {
            let rep = ent.copilote_repondre(etab, u, r, q).await.unwrap();
            assert!(rep.refusee, "{r} / {q}");
            assert_eq!(rep.intention, "besoins_particuliers");
            assert!(rep.donnees.is_null(), "{r} / {q} : {:?}", rep.donnees);
        }
    }
}

/// DINC-07 : les réunions d'équipe sont classées « santé » au registre ; MIG-2 : le libellé figure parmi les champs
/// chiffrés.
#[test]
fn in0_registre_et_champs_chiffres() {
    let c = crate::registre_donnees::classer("ent_equipe_reunion").expect("classée");
    assert!(c.sante && c.domaine == "sante");
    assert!(crate::champs_chiffres::CHAMPS_CHIFFRES
        .iter()
        .any(|(t, cols)| *t == "ent_eleve_dispositif" && cols.contains(&"libelle")));
    assert!(!crate::accompagnement::KINDS_DISPOSITIF.contains(&"gevasco"));
    assert!(!crate::accompagnement::KINDS_DISPOSITIF.contains(&"pai"));
}

/// Contre-revue IN0 (M2) : un élève **émancipé** n'est plus sous l'autorité de ses parents (C. civ. art. 413-6) ; ses
/// parents ne lisent plus ses aménagements, comme pour un majeur. Levée de la mesure : l'accès revient.
#[tokio::test]
async fn in0_contre_revue_emancipation_ferme_l_acces_des_parents() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let lea = cast.eleve_lea_id;
    preparer(&ent, &cast).await;
    let p = cast.parent_lea.user_id;
    assert!(
        ent.amenagements_eleve_for_actor(etab, p, "parent", lea)
            .await
            .is_ok(),
        "titulaire d'un mineur"
    );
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
        interdit(
            &ent.amenagements_eleve_for_actor(etab, p, "parent", lea)
                .await
        ),
        "parents d'un émancipé"
    );
    sqlx::query("UPDATE ent_eleve_capacite SET levee_le = now(), levee_par = $2 WHERE id = $1")
        .bind(capacite)
        .bind(cast.direction.user_id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(
        ent.amenagements_eleve_for_actor(etab, p, "parent", lea)
            .await
            .is_ok(),
        "mesure levée : l'accès revient"
    );
}

/// F3 de la contre-revue IN0 : la fiche d'un élève sous confidentialité renforcée n'existe pas pour un tiers, y compris
/// par le suivi d'accompagnement et la liste des aménagements (« introuvable », avant tout refus de droit).
#[tokio::test]
async fn in0_f3_eleve_protege_introuvable_pour_un_tiers() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, compta) = (cast.direction.user_id, cast.compta.user_id);
    let (lea, tom) = (cast.eleve_lea_id, cast.eleve_tom_id);
    sqlx::query(
        "INSERT INTO ent_eleve_confidentialite (id, etablissement_id, eleve_id, niveau, motif_scelle, du, decide_par)
         VALUES ($1, $2, $3, 'renforcee', 'enc:v1:mesure', '2020-01-01', $4)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(lea)
    .bind(dir)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    fn introuvable<T>(r: &Result<T, EntDbError>) -> bool {
        matches!(
            r,
            Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
        )
    }
    let r = ent
        .amenagements_eleve_for_actor(etab, compta, "compta", lea)
        .await;
    assert!(introuvable(&r), "{:?}", r.as_ref().err());
    let r = ent
        .dossier_accompagnement_for_actor(etab, compta, "compta", lea)
        .await;
    assert!(introuvable(&r), "{:?}", r.as_ref().err());
    // Un élève non protégé reste un simple refus de droit ; la direction (accès aux protégés) lit l'élève protégé.
    assert!(interdit(
        &ent.amenagements_eleve_for_actor(etab, compta, "compta", tom)
            .await
    ));
    assert!(ent
        .amenagements_eleve_for_actor(etab, dir, "direction", lea)
        .await
        .is_ok());
}
