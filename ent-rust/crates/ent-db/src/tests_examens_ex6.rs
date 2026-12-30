//! Socle 38 examens, lot EX6 : appel de salle, émargement, sortie, incidents, convocations, éprouvés contre PostgreSQL.

use super::tests_sante_s3::{interdit, labo, refus};
use crate::examens_ex2::{CiblePublic, ModifEpreuve, NouvelleEpreuve, NouvelleSession};
use crate::examens_ex3::NouvelleSalle;
use crate::examens_ex4::NouvelleSurveillance;
use crate::examens_ex6::{Emargement, NouvelIncident, Sortie};
use crate::service::{EntDbError, RefusMetier};
use chrono::{DateTime, Duration, NaiveDate, Utc};
use uuid::Uuid;

fn conflit<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Refus(RefusMetier::Conflit, _)))
}

fn em(statut: &str, heure: Option<DateTime<Utc>>) -> Emargement {
    Emargement {
        statut: statut.into(),
        heure,
    }
}

#[tokio::test]
async fn ex6_emargement_absents_incidents_convocations() {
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
    let t = format!("J-{}", &Uuid::new_v4().simple().to_string()[..8]);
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
                libelle: "Sciences".into(),
                nature: "ecrit".into(),
                debut: midi,
                duree_minutes: 60,
                materiel: Some("calculatrice".into()),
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
    sqlx::query("INSERT INTO ent_site (id, etablissement_id, code, libelle) VALUES ($1, $2, $3, 'Site EX6')")
        .bind(site).bind(etab).bind(format!("EX6-{}", &site.simple().to_string()[..8])).execute(pool).await.unwrap();
    let salle_id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_salle (id, etablissement_id, code, libelle, capacite, actif, site_id, created_by_user_id) VALUES ($1, $2, $3, 'Salle EX6', 30, true, $4, $5)")
        .bind(salle_id).bind(etab).bind(format!("EX6-{}", &salle_id.simple().to_string()[..8])).bind(site).bind(adm).execute(pool).await.unwrap();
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
    ent.examens_placement_appliquer_for_actor(etab, adm, "administratif", ep)
        .await
        .unwrap();
    let cand = ent
        .examens_candidats_for_actor(etab, adm, "administratif", ep)
        .await
        .unwrap()
        .into_iter()
        .find(|c| c.eleve_id == lea)
        .expect("Léa candidate")
        .id;

    // Droits : le CPE et le parent ne pointent pas ; le professeur non affecté non plus ; affecté, il peut.
    for (u, r) in [(cpe, "cpe"), (par, "parent"), (prof, "prof")] {
        assert!(
            interdit(ent.examens_appel_salle_for_actor(etab, u, r, salle).await),
            "{r}"
        );
        assert!(
            interdit(
                ent.examens_emarger_for_actor(etab, u, r, cand, em("present", None))
                    .await
            ),
            "{r}"
        );
    }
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
    let appel = ent
        .examens_appel_salle_for_actor(etab, prof, "prof", salle)
        .await
        .unwrap();
    assert!(
        appel
            .iter()
            .any(|l| l.candidat_id == cand && l.statut.is_none()),
        "non pointé au départ"
    );

    // Gardes de saisie.
    assert!(refus(
        ent.examens_emarger_for_actor(etab, prof, "prof", cand, em("dormeur", None))
            .await
    ));
    assert!(
        refus(
            ent.examens_emarger_for_actor(etab, prof, "prof", cand, em("retard", None))
                .await
        ),
        "un retard porte une heure"
    );
    assert!(
        refus(
            ent.examens_emarger_for_actor(
                etab,
                prof,
                "prof",
                cand,
                em("present", Some(Utc::now() + Duration::hours(2)))
            )
            .await
        ),
        "pas dans le futur"
    );
    assert!(
        conflit(
            ent.examens_sortie_for_actor(
                etab,
                prof,
                "prof",
                cand,
                Sortie {
                    heure: None,
                    copie_rendue: true,
                    abandon: false
                }
            )
            .await
        ),
        "sortie sans pointage"
    );

    // Absent, signalé ; puis corrigé en retard ; sortie avec copie rendue.
    ent.examens_emarger_for_actor(etab, prof, "prof", cand, em("absent", None))
        .await
        .unwrap();
    let evt: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_metier_event WHERE etablissement_id = $1 AND type = 'examens.absent_epreuve' AND eleve_id = $2").bind(etab).bind(lea).fetch_one(pool).await.unwrap();
    assert_eq!(evt, 1, "l'absent est signalé à la vie scolaire");
    // Pointé absent deux fois : la vie scolaire n'est prévenue qu'une fois, la famille ne l'est pas par l'ENT.
    ent.examens_emarger_for_actor(etab, prof, "prof", cand, em("absent", None))
        .await
        .unwrap();
    ent.distributeur(crate::outbox::ConfigDistribution {
        etablissement: Some(etab),
        ..Default::default()
    })
    .distribuer_tout()
    .await
    .unwrap();
    let doublons: i64 = sqlx::query_scalar("SELECT count(*) FROM (SELECT destinataire_user_id FROM ent_notification WHERE etablissement_id = $1 AND kind = 'absence_epreuve_equipe' GROUP BY destinataire_user_id HAVING count(*) > 1) d")
        .bind(etab).fetch_one(pool).await.unwrap();
    assert_eq!(doublons, 0, "un seul avis par personne");
    let avis: Vec<String> = sqlx::query_scalar("SELECT DISTINCT kind FROM ent_notification WHERE etablissement_id = $1 AND kind IN ('absence_epreuve', 'absence_epreuve_equipe') AND created_at > now() - interval '5 minutes'")
        .bind(etab).fetch_all(pool).await.unwrap();
    assert_eq!(
        avis,
        ["absence_epreuve_equipe"],
        "vie scolaire seule prévenue"
    );
    assert!(
        conflit(
            ent.examens_sortie_for_actor(
                etab,
                prof,
                "prof",
                cand,
                Sortie {
                    heure: None,
                    copie_rendue: true,
                    abandon: false
                }
            )
            .await
        ),
        "un absent ne sort pas"
    );
    ent.examens_emarger_for_actor(
        etab,
        adm,
        "administratif",
        cand,
        em("retard", Some(Utc::now() - Duration::minutes(10))),
    )
    .await
    .unwrap();
    ent.examens_sortie_for_actor(
        etab,
        prof,
        "prof",
        cand,
        Sortie {
            heure: None,
            copie_rendue: true,
            abandon: false,
        },
    )
    .await
    .unwrap();
    let l = ent
        .examens_appel_salle_for_actor(etab, adm, "administratif", salle)
        .await
        .unwrap()
        .into_iter()
        .find(|l| l.candidat_id == cand)
        .unwrap();
    assert_eq!(l.statut.as_deref(), Some("retard"));
    assert!(l.copie_rendue && l.sortie_le.is_some() && l.arrive_le.is_some());
    // Le retard admis réglé (60 minutes par défaut) signale une arrivée trop tardive.
    let debuter = |m: i32| {
        sqlx::query("UPDATE ent_exa_epreuve SET debut = now() - make_interval(mins => $2) WHERE id = (SELECT epreuve_id FROM ent_exa_salle WHERE id = $1)").bind(salle).bind(m).execute(pool)
    };
    for (minutes, attendu) in [(30, false), (180, true)] {
        debuter(minutes).await.unwrap();
        let l = ent
            .examens_appel_salle_for_actor(etab, adm, "administratif", salle)
            .await
            .unwrap()
            .into_iter()
            .find(|l| l.candidat_id == cand)
            .unwrap();
        assert_eq!(l.retard_hors_delai, attendu, "{minutes}");
    }
    // Revenir à absent efface la sortie.
    ent.examens_emarger_for_actor(etab, adm, "administratif", cand, em("absent", None))
        .await
        .unwrap();
    let l = ent
        .examens_appel_salle_for_actor(etab, adm, "administratif", salle)
        .await
        .unwrap()
        .into_iter()
        .find(|l| l.candidat_id == cand)
        .unwrap();
    assert!(l.sortie_le.is_none() && !l.copie_rendue && l.arrive_le.is_none());
    // Abandon.
    ent.examens_emarger_for_actor(etab, adm, "administratif", cand, em("present", None))
        .await
        .unwrap();
    ent.examens_sortie_for_actor(
        etab,
        prof,
        "prof",
        cand,
        Sortie {
            heure: None,
            copie_rendue: false,
            abandon: true,
        },
    )
    .await
    .unwrap();
    let l = ent
        .examens_appel_salle_for_actor(etab, adm, "administratif", salle)
        .await
        .unwrap()
        .into_iter()
        .find(|l| l.candidat_id == cand)
        .unwrap();
    assert_eq!(l.statut.as_deref(), Some("abandon"));
    // Le pointage ne se supprime pas en base.
    assert!(
        sqlx::query("DELETE FROM ent_exa_emargement WHERE candidat_id = $1")
            .bind(cand)
            .execute(pool)
            .await
            .is_err()
    );

    // Incidents : la personne de la salle signale, la gestion lit et clôt une fois.
    let n = |salle: Option<Uuid>, nature: &str, d: &str| NouvelIncident {
        salle_epreuve_id: salle,
        nature: nature.into(),
        description: d.into(),
    };
    assert!(refus(
        ent.examens_incident_signaler_for_actor(
            etab,
            prof,
            "prof",
            ep,
            n(Some(salle), "foudre", "x")
        )
        .await
    ));
    assert!(refus(
        ent.examens_incident_signaler_for_actor(
            etab,
            prof,
            "prof",
            ep,
            n(Some(salle), "materiel", "  ")
        )
        .await
    ));
    assert!(
        interdit(
            ent.examens_incident_signaler_for_actor(
                etab,
                prof,
                "prof",
                ep,
                n(None, "autre", "hors salle")
            )
            .await
        ),
        "sans salle, la gestion seule"
    );
    assert!(interdit(
        ent.examens_incident_signaler_for_actor(etab, cpe, "cpe", ep, n(Some(salle), "autre", "x"))
            .await
    ));
    let inc = ent
        .examens_incident_signaler_for_actor(
            etab,
            prof,
            "prof",
            ep,
            n(Some(salle), "sujet_errone", "Question 3 : erreur d'énoncé"),
        )
        .await
        .unwrap();
    assert!(interdit(
        ent.examens_incidents_for_actor(etab, prof, "prof", ep)
            .await
    ));
    assert!(ent
        .examens_incidents_for_actor(etab, adm, "administratif", ep)
        .await
        .unwrap()
        .iter()
        .any(|i| i.id == inc && i.clos_le.is_none()));
    assert!(interdit(
        ent.examens_incident_clore_for_actor(etab, prof, "prof", inc)
            .await
    ));
    ent.examens_incident_clore_for_actor(etab, adm, "administratif", inc)
        .await
        .unwrap();
    assert!(conflit(
        ent.examens_incident_clore_for_actor(etab, adm, "administratif", inc)
            .await
    ));
    assert!(
        sqlx::query("UPDATE ent_exa_incident SET description = 'autre' WHERE id = $1")
            .bind(inc)
            .execute(pool)
            .await
            .is_err(),
        "les faits ne se modifient pas"
    );

    // Convocations : le titulaire voit l'épreuve de son enfant (salle, table, matériel), pas modifiée ; puis modifiée (R-EX17).
    assert!(interdit(
        ent.examens_mes_convocations_for_actor(etab, cpe, "cpe")
            .await
    ));
    let c = ent
        .examens_mes_convocations_for_actor(etab, par, "parent")
        .await
        .unwrap();
    let c1 = c
        .iter()
        .find(|c| c.candidat_id == cand)
        .expect("convocation de Léa");
    assert_eq!(
        (c1.salle.as_str(), c1.materiel.as_deref(), c1.modifiee),
        ("Salle EX6", Some("calculatrice"), false)
    );
    ent.examens_epreuve_modifier_for_actor(
        etab,
        adm,
        "administratif",
        ep,
        ModifEpreuve {
            version: 1,
            matiere_id: None,
            libelle: "Sciences".into(),
            nature: "ecrit".into(),
            debut: midi + Duration::minutes(15),
            duree_minutes: 60,
            materiel: Some("calculatrice".into()),
            anonymat: false,
        },
    )
    .await
    .unwrap();
    let c = ent
        .examens_mes_convocations_for_actor(etab, par, "parent")
        .await
        .unwrap();
    assert!(
        c.iter().find(|c| c.candidat_id == cand).unwrap().modifiee,
        "épreuve modifiée depuis sa publication"
    );
}

#[tokio::test]
async fn ex6_convocations_du_parent_d_un_majeur_suivent_la_regle() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let par = cast.parent_lea.user_id;
    let lea = cast.eleve_lea_id;
    let pool = ent.pool_verif();
    let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(pool)
        .await
        .unwrap();
    let lus = || {
        let ent = &ent;
        async move {
            let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), etab)
                .await
                .unwrap();
            let l = crate::examens_ex6::eleves_convoques_du_titulaire(&mut tx, etab, par)
                .await
                .unwrap();
            tx.commit().await.unwrap();
            l.contains(&lea)
        }
    };
    assert!(lus().await, "mineure : le titulaire lit");
    {
        // Élève devenu majeur (déclencheurs suspendus : seule la date change).
        let mut tx = pool.begin().await.unwrap();
        sqlx::query("SET LOCAL session_replication_role = replica")
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query("UPDATE ent_eleve SET date_naissance = $3, date_naissance_precision = 'jour' WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(lea).bind(jour - Duration::days(19 * 366)).execute(&mut *tx).await.unwrap();
        tx.commit().await.unwrap();
    }
    assert!(lus().await, "majeure : copie par défaut");
    sqlx::query("INSERT INTO ent_exa_regle (etablissement_id, copie_convocation_majeur) VALUES ($1, false) ON CONFLICT (etablissement_id) DO UPDATE SET copie_convocation_majeur = false")
        .bind(etab).execute(pool).await.unwrap();
    assert!(!lus().await, "majeure : copie désactivée");
    assert!(ent
        .examens_mes_convocations_for_actor(etab, par, "parent")
        .await
        .unwrap()
        .iter()
        .all(|c| c.eleve_id != lea));
    assert!(ent
        .examens_oral_mes_passages_for_actor(etab, par, "parent")
        .await
        .is_ok());
}
