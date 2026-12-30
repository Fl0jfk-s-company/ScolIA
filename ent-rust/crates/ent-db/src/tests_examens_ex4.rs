//! Socle 38 examens, lot EX4 : surveillances, indisponibilités, proposition équitable, éprouvés contre PostgreSQL.

use super::tests_sante_s3::{interdit, labo, refus};
use crate::examens_ex2::{NouvelleEpreuve, NouvelleSession};
use crate::examens_ex3::NouvelleSalle;
use crate::examens_ex4::{DemandeProposition, NouvelleIndisponibilite, NouvelleSurveillance};
use crate::service::{EntDbError, RefusMetier};
use chrono::{DateTime, Duration, NaiveDate, Utc};
use uuid::Uuid;

fn conflit<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Refus(RefusMetier::Conflit, _)))
}

#[tokio::test]
async fn ex4_surveillances_indisponibilites_proposition() {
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
    ent.referentiel_annee_courante_assuree(etab).await.unwrap();
    let pool = ent.pool_verif();
    let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(pool)
        .await
        .unwrap();
    let (debut_an, fin_an): (NaiveDate, NaiveDate) = sqlx::query_as("SELECT date_debut, date_fin FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante").bind(etab).fetch_one(pool).await.unwrap();
    let midi = DateTime::<Utc>::from_naive_utc_and_offset(jour.and_hms_opt(11, 0, 0).unwrap(), Utc);
    let t = format!("SV-{}", &Uuid::new_v4().simple().to_string()[..8]);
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
    let mut eps = Vec::new();
    for (lib, h) in [("Maths", 0), ("Histoire", 1)] {
        // Deux épreuves qui se recouvrent (11 h, 11 h 30) : une même personne ne surveille pas les deux.
        eps.push(
            ent.examens_epreuve_ajouter_for_actor(
                etab,
                adm,
                "administratif",
                sid,
                NouvelleEpreuve {
                    matiere_id: None,
                    libelle: lib.into(),
                    nature: "ecrit".into(),
                    debut: midi + Duration::minutes(30 * h),
                    duree_minutes: 120,
                    materiel: None,
                    anonymat: None,
                },
            )
            .await
            .unwrap(),
        );
    }
    let site = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_site (id, etablissement_id, code, libelle) VALUES ($1, $2, $3, 'Site EX4')")
        .bind(site).bind(etab).bind(format!("EX4-{}", &site.simple().to_string()[..8])).execute(pool).await.unwrap();
    let mut salles = Vec::new();
    for (i, ep) in eps.iter().enumerate() {
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_salle (id, etablissement_id, code, libelle, capacite, actif, site_id, created_by_user_id) VALUES ($1, $2, $3, $4, 30, true, $5, $6)")
            .bind(id).bind(etab).bind(format!("EX4-{}-{i}", &id.simple().to_string()[..8])).bind(format!("Salle EX4 {i}")).bind(site).bind(adm).execute(pool).await.unwrap();
        salles.push(
            ent.examens_salle_ajouter_for_actor(
                etab,
                adm,
                "administratif",
                *ep,
                NouvelleSalle {
                    salle_id: id,
                    capacite_utile: Some(10),
                    a_part: false,
                    responsable_user_id: None,
                },
            )
            .await
            .unwrap(),
        );
    }

    // Droits et gardes.
    for (u, r) in [(cpe, "cpe"), (par, "parent")] {
        assert!(
            interdit(
                ent.examens_surveillance_ajouter_for_actor(
                    etab,
                    u,
                    r,
                    salles[0],
                    NouvelleSurveillance {
                        user_id: prof,
                        role: "surveillant".into()
                    }
                )
                .await
            ),
            "{r}"
        );
        assert!(
            interdit(
                ent.examens_surveillances_for_actor(etab, u, r, eps[0])
                    .await
            ),
            "{r}"
        );
    }
    assert!(refus(
        ent.examens_surveillance_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            salles[0],
            NouvelleSurveillance {
                user_id: prof,
                role: "chef".into()
            }
        )
        .await
    ));
    assert!(
        refus(
            ent.examens_surveillance_ajouter_for_actor(
                etab,
                adm,
                "administratif",
                salles[0],
                NouvelleSurveillance {
                    user_id: par,
                    role: "surveillant".into()
                }
            )
            .await
        ),
        "un parent ne surveille pas"
    );
    let s1 = ent
        .examens_surveillance_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            salles[0],
            NouvelleSurveillance {
                user_id: prof,
                role: "surveillant".into(),
            },
        )
        .await
        .unwrap();
    assert!(
        conflit(
            ent.examens_surveillance_ajouter_for_actor(
                etab,
                adm,
                "administratif",
                salles[0],
                NouvelleSurveillance {
                    user_id: prof,
                    role: "lecteur".into()
                }
            )
            .await
        ),
        "déjà dans la salle"
    );
    assert!(
        conflit(
            ent.examens_surveillance_ajouter_for_actor(
                etab,
                adm,
                "administratif",
                salles[1],
                NouvelleSurveillance {
                    user_id: prof,
                    role: "surveillant".into()
                }
            )
            .await
        ),
        "créneaux qui se recouvrent"
    );

    // Mes surveillances : la personne voit les siennes seulement.
    let mes = ent
        .examens_mes_surveillances_for_actor(etab, prof)
        .await
        .unwrap();
    assert!(mes.iter().any(|m| m.id == s1 && m.role == "surveillant"));
    assert!(!ent
        .examens_mes_surveillances_for_actor(etab, cpe)
        .await
        .unwrap()
        .iter()
        .any(|m| m.id == s1));

    // Indisponibilité : soi-même sans droit de gestion, pour un autre il faut le droit ; créneau valide.
    assert!(refus(
        ent.examens_indisponibilite_declarer_for_actor(
            etab,
            cpe,
            "cpe",
            NouvelleIndisponibilite {
                user_id: None,
                du: midi,
                au: midi
            }
        )
        .await
    ));
    assert!(interdit(
        ent.examens_indisponibilite_declarer_for_actor(
            etab,
            cpe,
            "cpe",
            NouvelleIndisponibilite {
                user_id: Some(prof),
                du: midi,
                au: midi + Duration::hours(4)
            }
        )
        .await
    ));
    ent.examens_indisponibilite_declarer_for_actor(
        etab,
        cpe,
        "cpe",
        NouvelleIndisponibilite {
            user_id: None,
            du: midi,
            au: midi + Duration::hours(4),
        },
    )
    .await
    .unwrap();

    // Proposition : le professeur est déjà pris sur le créneau, le CPE est indisponible : seule la direction reste (si membre du personnel).
    let demande = |p: Vec<Uuid>| DemandeProposition {
        pool: p,
        par_salle: 1,
    };
    let p0 = ent
        .examens_surveillances_proposer_for_actor(
            etab,
            adm,
            "administratif",
            eps[1],
            demande(vec![prof, cpe]),
            false,
        )
        .await
        .unwrap();
    assert!(
        p0.affectations.is_empty() && p0.manques == vec![salles[1]],
        "personne de disponible"
    );
    let p1 = ent
        .examens_surveillances_proposer_for_actor(
            etab,
            adm,
            "administratif",
            eps[1],
            demande(vec![prof, cpe, dir]),
            false,
        )
        .await
        .unwrap();
    assert_eq!(p1.affectations.len(), 1);
    assert_eq!(p1.affectations[0].user_id, dir);
    assert!(
        ent.examens_surveillances_for_actor(etab, adm, "administratif", eps[1])
            .await
            .unwrap()
            .is_empty(),
        "la proposition n'écrit rien"
    );
    ent.examens_surveillances_proposer_for_actor(
        etab,
        adm,
        "administratif",
        eps[1],
        demande(vec![prof, cpe, dir]),
        true,
    )
    .await
    .unwrap();
    assert_eq!(
        ent.examens_surveillances_for_actor(etab, adm, "administratif", eps[1])
            .await
            .unwrap()
            .len(),
        1
    );
    // Rejouable : la salle est complète, rien de plus.
    let p2 = ent
        .examens_surveillances_proposer_for_actor(
            etab,
            adm,
            "administratif",
            eps[1],
            demande(vec![prof, cpe, dir]),
            true,
        )
        .await
        .unwrap();
    assert!(p2.affectations.is_empty() && p2.manques.is_empty());
    assert!(refus(
        ent.examens_surveillances_proposer_for_actor(
            etab,
            adm,
            "administratif",
            eps[1],
            DemandeProposition {
                pool: vec![],
                par_salle: 1
            },
            false
        )
        .await
    ));

    // Le contrôle du plan signale les salles sans surveillant ; un retrait la fait réapparaître.
    let c = ent
        .examens_controle_for_actor(etab, adm, "administratif", eps[0])
        .await
        .unwrap();
    assert!(!c
        .problemes
        .iter()
        .any(|p| p.code == "salle_sans_surveillant"));
    ent.examens_surveillance_retirer_for_actor(etab, adm, "administratif", s1)
        .await
        .unwrap();
    let c = ent
        .examens_controle_for_actor(etab, adm, "administratif", eps[0])
        .await
        .unwrap();
    assert!(c
        .problemes
        .iter()
        .any(|p| p.code == "salle_sans_surveillant" && p.salle_epreuve_id == Some(salles[0])));
    assert!(matches!(
        ent.examens_surveillance_retirer_for_actor(etab, adm, "administratif", s1)
            .await,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    ));

    // Reprise entre collègues (EXA-152) et bilan des heures (EXA-158).
    sqlx::query("UPDATE ent_exa_epreuve SET debut = now() + interval '30 days' WHERE etablissement_id = $1 AND id = $2").bind(etab).bind(eps[0]).execute(pool).await.unwrap();
    sqlx::query("UPDATE ent_exa_salle SET fin_prevue = now() + interval '30 days 2 hours' WHERE etablissement_id = $1 AND id = $2").bind(etab).bind(salles[0]).execute(pool).await.unwrap();
    let s2 = ent
        .examens_surveillance_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            salles[0],
            NouvelleSurveillance {
                user_id: prof,
                role: "surveillant".into(),
            },
        )
        .await
        .unwrap();
    assert!(
        ent.examens_echange_demander_for_actor(etab, cpe, s2, true)
            .await
            .is_err(),
        "seule la personne affectée propose sa surveillance"
    );
    ent.examens_echange_demander_for_actor(etab, prof, s2, true)
        .await
        .unwrap();
    assert!(
        ent.examens_echanges_ouverts_for_actor(etab, par)
            .await
            .is_err(),
        "réservé au personnel"
    );
    assert!(ent
        .examens_echanges_ouverts_for_actor(etab, cpe)
        .await
        .unwrap()
        .iter()
        .any(|e| e.surveillance_id == s2));
    ent.examens_echange_reprendre_for_actor(etab, cpe, s2)
        .await
        .unwrap();
    assert!(ent
        .examens_mes_surveillances_for_actor(etab, cpe)
        .await
        .unwrap()
        .iter()
        .any(|m| m.salle_epreuve_id == salles[0] && !m.echange_demande));
    assert!(ent
        .examens_echanges_ouverts_for_actor(etab, prof)
        .await
        .unwrap()
        .is_empty());
    // EXA-222 : rappel la veille après midi, une seule fois ; rien le matin ni plus tôt.
    let debut: DateTime<Utc> = sqlx::query_scalar(
        "SELECT debut FROM ent_exa_epreuve WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(eps[0])
    .fetch_one(pool)
    .await
    .unwrap();
    let veille = domain_eleve::horloge::date_paris(debut) - Duration::days(1);
    let a = |h: u32| {
        DateTime::<Utc>::from_naive_utc_and_offset(veille.and_hms_opt(h, 0, 0).unwrap(), Utc)
    };
    assert_eq!(
        ent.examens_rappels_veille(etab, a(8)).await.unwrap(),
        0,
        "pas le matin"
    );
    assert_eq!(
        ent.examens_rappels_veille(etab, a(16) - Duration::days(1))
            .await
            .unwrap(),
        0,
        "pas l'avant-veille"
    );
    ent.examens_rappels_veille(etab, a(16)).await.unwrap();
    ent.examens_rappels_veille(etab, a(17)).await.unwrap();
    let recus: i64 = sqlx::query_scalar("SELECT count(DISTINCT cle_dedup) FROM ent_notification_envoi WHERE etablissement_id = $1 AND destinataire_user_id = $2 AND cle_dedup LIKE 'exa:rappel-surv:%'").bind(etab).bind(cpe).fetch_one(pool).await.unwrap();
    assert_eq!(recus, 1, "le remplaçant est prévenu, une fois");
    let bilan = ent
        .examens_surveillances_bilan_for_actor(etab, adm, "administratif", eps[0])
        .await
        .unwrap();
    assert!(bilan
        .iter()
        .any(|h| h.user_id == cpe && h.surveillances == 1 && h.minutes > 0));
    assert!(interdit(
        ent.examens_surveillances_bilan_for_actor(etab, cpe, "cpe", eps[0])
            .await
    ));

    // Temps compensé après une interruption (EXA-229).
    let fin = |s: Uuid| {
        sqlx::query_scalar::<_, DateTime<Utc>>("SELECT fin_prevue FROM ent_exa_salle WHERE id = $1")
            .bind(s)
            .fetch_one(pool)
    };
    let avant = fin(salles[0]).await.unwrap();
    assert!(interdit(
        ent.examens_temps_compenser_for_actor(etab, par, "parent", salles[0], 10, "Alarme")
            .await
    ));
    assert!(refus(
        ent.examens_temps_compenser_for_actor(etab, cpe, "cpe", salles[0], 500, "Alarme")
            .await
    ));
    ent.examens_temps_compenser_for_actor(etab, cpe, "cpe", salles[0], 10, "Alarme incendie")
        .await
        .unwrap();
    assert_eq!(fin(salles[0]).await.unwrap(), avant + Duration::minutes(10));

    // Campagne de demandes d'aménagement (EXA-200 à 205).
    let camp = ent
        .examens_campagne_ouvrir_for_actor(
            etab,
            adm,
            "administratif",
            crate::examens_ex5b::NouvelleCampagne {
                examen_code: "dnb".into(),
                libelle: "DNB".into(),
                date_limite: jour + Duration::days(10),
                consignes: None,
            },
        )
        .await
        .unwrap();
    assert!(refus(
        ent.examens_campagne_ouvrir_for_actor(
            etab,
            adm,
            "administratif",
            crate::examens_ex5b::NouvelleCampagne {
                examen_code: "dnb".into(),
                libelle: "DNB".into(),
                date_limite: jour - Duration::days(1),
                consignes: None
            }
        )
        .await
    ));
    assert!(interdit(
        ent.examens_campagnes_for_actor(etab, par, "parent").await
    ));
    let lea = cast.eleve_lea_id;
    assert!(
        ent.examens_campagne_ajouter_for_actor(etab, adm, "administratif", Uuid::new_v4(), lea)
            .await
            .is_err(),
        "campagne inconnue"
    );
    let tom = cast.eleve_tom_id;
    ent.examens_campagne_ajouter_for_actor(etab, adm, "administratif", camp, tom)
        .await
        .unwrap();
    ent.examens_campagne_retirer_for_actor(etab, adm, "administratif", camp, tom)
        .await
        .unwrap();
    assert!(ent
        .examens_campagne_retirer_for_actor(etab, adm, "administratif", camp, tom)
        .await
        .is_err());
    ent.examens_campagne_ajouter_for_actor(etab, adm, "administratif", camp, lea)
        .await
        .unwrap();
    assert!(
        ent.examens_mes_demandes_for_actor(etab, par, "parent", lea)
            .await
            .unwrap()
            .is_empty(),
        "rien avant l'information"
    );
    assert!(
        ent.examens_campagne_informer_for_actor(etab, adm, "administratif", camp)
            .await
            .unwrap()
            >= 1
    );
    assert_eq!(
        ent.examens_campagne_informer_for_actor(etab, adm, "administratif", camp)
            .await
            .unwrap(),
        0
    );
    assert!(
        ent.examens_campagne_retirer_for_actor(etab, adm, "administratif", camp, lea)
            .await
            .is_err(),
        "déjà informé"
    );
    assert_eq!(
        ent.examens_campagnes_relancer(etab).await.unwrap(),
        0,
        "pas de relance dans la foulée de l'information"
    );
    sqlx::query("UPDATE ent_exa_campagne_eleve SET informe_le = now() - interval '20 days' WHERE campagne_id = $1")
        .bind(camp).execute(ent.pool_verif()).await.unwrap();
    assert!(ent.examens_campagnes_relancer(etab).await.unwrap() > 0);
    assert_eq!(
        ent.examens_campagnes_relancer(etab).await.unwrap(),
        0,
        "une relance par palier"
    );
    ent.examens_campagne_ajouter_for_actor(etab, adm, "administratif", camp, tom)
        .await
        .unwrap();
    assert!(
        ent.examens_campagne_deposer_for_actor(etab, par, "parent", camp, tom)
            .await
            .is_err(),
        "parent d'un autre élève"
    );
    ent.examens_campagne_deposer_for_actor(etab, par, "parent", camp, lea)
        .await
        .unwrap();
    let mes = ent
        .examens_mes_demandes_for_actor(etab, par, "parent", lea)
        .await
        .unwrap();
    assert!(mes
        .iter()
        .any(|d| d.campagne_id == camp && d.depose_le.is_some()));
    assert!(ent
        .examens_campagne_eleves_for_actor(etab, adm, "administratif", camp)
        .await
        .unwrap()
        .iter()
        .any(|e| e.eleve_id == lea && e.depose_le.is_some()));
}
