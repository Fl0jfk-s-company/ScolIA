//! Socle 38 examens, EXA-422 : errata reçus en salle, éprouvés contre PostgreSQL.

use super::tests_sante_s3::{interdit, labo, refus};
use crate::examens_ex2::{CiblePublic, NouvelleEpreuve, NouvelleSession};
use crate::examens_ex3::NouvelleSalle;
use crate::examens_ex4::NouvelleSurveillance;
use crate::service::EntDbError;
use chrono::{DateTime, NaiveDate, Utc};
use uuid::Uuid;

fn absent<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(
        r,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    )
}

#[tokio::test]
async fn errata_publication_reception_accuse_et_suivi() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (adm, cpe, par, prof) = (
        cast.administratif.user_id,
        cast.cpe.user_id,
        cast.parent_lea.user_id,
        cast.prof.user_id,
    );
    let lea = cast.eleve_lea_id;
    ent.referentiel_annee_courante_assuree(etab).await.unwrap();
    let pool = ent.pool_verif();
    let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(pool)
        .await
        .unwrap();
    let (debut_an, fin_an): (NaiveDate, NaiveDate) = sqlx::query_as("SELECT date_debut, date_fin FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante").bind(etab).fetch_one(pool).await.unwrap();
    let midi = DateTime::<Utc>::from_naive_utc_and_offset(jour.and_hms_opt(11, 0, 0).unwrap(), Utc);
    let t = format!("ERR-{}", &Uuid::new_v4().simple().to_string()[..8]);
    let sid = ent
        .examens_session_creer_for_actor(
            etab,
            adm,
            "administratif",
            NouvelleSession {
                annee_id: None,
                nature: "interne".into(),
                gabarit_code: None,
                titre: t,
                du: jour.max(debut_an),
                au: jour.min(fin_an).max(jour.max(debut_an)),
                responsable_user_id: None,
                regle_notes: None,
            },
        )
        .await
        .unwrap();
    let ep = ent
        .examens_epreuve_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            sid,
            NouvelleEpreuve {
                matiere_id: None,
                libelle: "Mathématiques".into(),
                nature: "ecrit".into(),
                debut: midi,
                duree_minutes: 90,
                materiel: None,
                anonymat: None,
            },
        )
        .await
        .unwrap();
    ent.examens_public_ajouter_for_actor(
        etab,
        adm,
        "administratif",
        ep,
        CiblePublic {
            niveau_id: None,
            classe_id: None,
            groupe_id: None,
            eleve_id: Some(lea),
        },
    )
    .await
    .unwrap();
    let site = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_site (id, etablissement_id, code, libelle) VALUES ($1, $2, $3, 'Site errata')")
        .bind(site).bind(etab).bind(format!("ERR-{}", &site.simple().to_string()[..8])).execute(pool).await.unwrap();
    let salle_id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_salle (id, etablissement_id, code, libelle, capacite, actif, site_id, created_by_user_id) VALUES ($1, $2, $3, 'Salle errata', 30, true, $4, $5)")
        .bind(salle_id).bind(etab).bind(format!("ERR-{}", &salle_id.simple().to_string()[..8])).bind(site).bind(adm).execute(pool).await.unwrap();
    let salle = ent
        .examens_salle_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            ep,
            NouvelleSalle {
                salle_id,
                capacite_utile: Some(10),
                a_part: false,
                responsable_user_id: None,
            },
        )
        .await
        .unwrap();

    // Publier : la gestion seule, texte borné.
    for (u, r) in [(cpe, "cpe"), (par, "parent"), (prof, "prof")] {
        assert!(
            interdit(
                ent.examens_erratum_publier_for_actor(etab, u, r, ep, "Question 3 : lire 12.")
                    .await
            ),
            "{r}"
        );
    }
    assert!(
        refus(
            ent.examens_erratum_publier_for_actor(etab, adm, "administratif", ep, "   ")
                .await
        ),
        "texte vide"
    );
    assert!(
        refus(
            ent.examens_erratum_publier_for_actor(etab, adm, "administratif", ep, &"x".repeat(601))
                .await
        ),
        "texte trop long"
    );
    assert!(
        absent(
            ent.examens_erratum_publier_for_actor(etab, adm, "administratif", Uuid::new_v4(), "Q3")
                .await
        ),
        "épreuve inconnue"
    );

    // Le professeur n'est pas encore affecté : il ne reçoit rien et ne peut pas accuser réception.
    let e1 = ent
        .examens_erratum_publier_for_actor(
            etab,
            adm,
            "administratif",
            ep,
            "Question 3 : lire 12 et non 21.",
        )
        .await
        .unwrap();
    let e2 = ent
        .examens_erratum_publier_for_actor(
            etab,
            adm,
            "administratif",
            ep,
            "  Question 5 : la figure est jointe.  ",
        )
        .await
        .unwrap();
    let evt: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_metier_event WHERE etablissement_id = $1 AND type = 'examens.erratum' AND aggregate_id = $2").bind(etab).bind(ep).fetch_one(pool).await.unwrap();
    assert_eq!(evt, 2, "chaque erratum est annoncé");
    assert!(interdit(
        ent.examens_errata_for_actor(etab, prof, "prof", ep).await
    ));
    assert!(interdit(
        ent.examens_erratum_lu_for_actor(etab, prof, e1).await
    ));
    assert!(ent
        .examens_mes_errata_for_actor(etab, prof)
        .await
        .unwrap()
        .is_empty());

    // Affecté à la salle : il reçoit les errata de son épreuve, les non lus d'abord, sans le suivi de la gestion.
    ent.examens_surveillance_ajouter_for_actor(
        etab,
        adm,
        "administratif",
        salle,
        NouvelleSurveillance {
            user_id: prof,
            role: "surveillant".into(),
        },
    )
    .await
    .unwrap();
    let liste = ent
        .examens_errata_for_actor(etab, prof, "prof", ep)
        .await
        .unwrap();
    assert_eq!(
        liste.iter().map(|e| e.numero).collect::<Vec<_>>(),
        vec![2, 1],
        "du plus récent au plus ancien"
    );
    assert_eq!(liste[1].texte, "Question 3 : lire 12 et non 21.");
    assert_eq!(
        liste[0].texte, "Question 5 : la figure est jointe.",
        "le texte est rogné"
    );
    assert!(
        liste
            .iter()
            .all(|e| !e.lu && e.nb_lus.is_none() && e.nb_attendus.is_none()),
        "pas de suivi pour le surveillant"
    );
    assert!(interdit(
        ent.examens_errata_for_actor(etab, cpe, "cpe", ep).await
    ));
    assert!(interdit(
        ent.examens_erratum_lu_for_actor(etab, cpe, e1).await
    ));
    assert!(absent(
        ent.examens_erratum_lu_for_actor(etab, prof, Uuid::new_v4())
            .await
    ));

    // Accusé de lecture : rejouable sans effet ; le suivi de la gestion compte une lecture sur une personne attendue.
    ent.examens_erratum_lu_for_actor(etab, prof, e1)
        .await
        .unwrap();
    ent.examens_erratum_lu_for_actor(etab, prof, e1)
        .await
        .unwrap();
    let n: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_exa_erratum_lu WHERE erratum_id = $1")
            .bind(e1)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(n, 1);
    let mes = ent.examens_mes_errata_for_actor(etab, prof).await.unwrap();
    assert_eq!(
        mes.iter().map(|e| (e.id, e.lu)).collect::<Vec<_>>(),
        vec![(e2, false), (e1, true)],
        "le non lu d'abord"
    );
    let g = ent
        .examens_errata_for_actor(etab, adm, "administratif", ep)
        .await
        .unwrap();
    let (g1, g2) = (
        g.iter().find(|e| e.id == e1).unwrap(),
        g.iter().find(|e| e.id == e2).unwrap(),
    );
    assert_eq!((g1.nb_lus, g1.nb_attendus), (Some(1), Some(1)));
    assert_eq!((g2.nb_lus, g2.nb_attendus), (Some(0), Some(1)));

    // Un erratum ne se modifie ni ne se supprime ; l'accusé non plus.
    assert!(
        sqlx::query("UPDATE ent_exa_erratum SET texte = 'autre' WHERE id = $1")
            .bind(e1)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(sqlx::query("DELETE FROM ent_exa_erratum WHERE id = $1")
        .bind(e1)
        .execute(pool)
        .await
        .is_err());
    assert!(
        sqlx::query("DELETE FROM ent_exa_erratum_lu WHERE erratum_id = $1")
            .bind(e1)
            .execute(pool)
            .await
            .is_err()
    );
}
