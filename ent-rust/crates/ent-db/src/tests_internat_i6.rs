//! Socle 41, lot I6 « encadrement de nuit » : besoins, astreinte, planning, trous, prise et fin de service, contre la base locale
//! (feature `labo`). Sans `ENT_DATABASE_URL`, scénario ignoré.

use super::*;
use crate::internat_encadrement::{AstreinteSaisie, BesoinSaisie, ServiceSaisie};
use crate::tests_evaluations::labo;
use chrono::{Datelike, Duration, NaiveDate, Utc};
use uuid::Uuid;

fn refuse<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Refus(..)))
}

#[tokio::test]
async fn i6_besoins_astreinte_planning_trous_service() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, cpe, prof) = (cast.direction.user_id, cast.cpe.user_id, cast.prof.user_id);
    let (rd, rc, rp, rpar) = ("direction", "cpe", "prof", "parent");
    let pool = ent.pool_verif();
    let site = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_site (id, etablissement_id, code, libelle) VALUES ($1,$2,$3,'Site I6')",
    )
    .bind(site)
    .bind(etab)
    .bind(format!("S{}", &Uuid::new_v4().simple().to_string()[..8]))
    .execute(pool)
    .await
    .unwrap();
    let bat = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_batiment (id, etablissement_id, site_id, code, libelle) VALUES ($1,$2,$3,$4,'Bâtiment I6')").bind(bat).bind(etab).bind(site).bind(format!("B{}", &Uuid::new_v4().simple().to_string()[..8])).execute(pool).await.unwrap();
    let maintenant = Utc::now();
    let nuit: NaiveDate = sqlx::query_scalar("SELECT ent_nuit_etab($1, $2)")
        .bind(etab)
        .bind(maintenant)
        .fetch_one(pool)
        .await
        .unwrap();
    let jour = nuit.weekday().number_from_monday() as i16;

    // ── Besoins : responsable seul ; valeurs contrôlées ; un nouveau besoin ferme l'ancien.
    let besoin = |eff: i16, du: NaiveDate| BesoinSaisie {
        batiment_id: bat,
        jour_semaine: jour,
        effectif_min: eff,
        du,
        au: None,
    };
    assert!(matches!(
        ent.besoin_encadrement_declarer_a(etab, prof, rp, &besoin(2, nuit))
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(refuse(
        ent.besoin_encadrement_declarer_a(
            etab,
            dir,
            rd,
            &BesoinSaisie {
                jour_semaine: 9,
                ..besoin(2, nuit)
            }
        )
        .await
    ));
    assert!(refuse(
        ent.besoin_encadrement_declarer_a(etab, dir, rd, &besoin(99, nuit))
            .await
    ));
    assert!(
        refuse(
            ent.besoin_encadrement_declarer_a(
                etab,
                dir,
                rd,
                &BesoinSaisie {
                    batiment_id: Uuid::new_v4(),
                    ..besoin(2, nuit)
                }
            )
            .await
        ),
        "bâtiment inconnu"
    );
    ent.besoin_encadrement_declarer_a(etab, dir, rd, &besoin(1, nuit - Duration::days(60)))
        .await
        .unwrap();
    ent.besoin_encadrement_declarer_a(etab, dir, rd, &besoin(2, nuit))
        .await
        .unwrap();
    let l = ent.besoins_encadrement_a(etab, cpe, rc).await.unwrap();
    assert!(
        l.iter().any(|b| b.batiment_id == bat
            && b.effectif_min == 1
            && b.au == Some(nuit - Duration::days(1))),
        "l'ancien besoin est fermé la veille"
    );
    assert!(matches!(
        ent.besoins_encadrement_a(etab, prof, rp).await,
        Err(EntDbError::Forbidden)
    ));

    // ── Sans planning : un trou (2 attendus, 0 planifié) ; sans chaîne d'astreinte : incomplète (R-IT43).
    let e = ent.etat_nuit_a(etab, cpe, rc, nuit).await.unwrap();
    assert!(e
        .trous
        .iter()
        .any(|t| t.batiment_id == bat && t.besoin == 2 && t.planifies == 0));
    assert!(!e.astreinte_complete);

    // ── Astreinte : deux personnes distinctes du personnel, jamais une famille ni une seule.
    let chaine = |c: Vec<Uuid>| AstreinteSaisie {
        du: nuit,
        au: nuit + Duration::days(6),
        chaine: c,
    };
    assert!(
        refuse(
            ent.astreinte_declarer_a(etab, dir, rd, &chaine(vec![cpe]))
                .await
        ),
        "deux niveaux au moins"
    );
    assert!(refuse(
        ent.astreinte_declarer_a(etab, dir, rd, &chaine(vec![cpe, cpe]))
            .await
    ));
    assert!(
        refuse(
            ent.astreinte_declarer_a(etab, dir, rd, &chaine(vec![cpe, cast.parent_lea.user_id]))
                .await
        ),
        "un parent n'est pas d'astreinte"
    );
    assert!(matches!(
        ent.astreinte_declarer_a(etab, prof, rp, &chaine(vec![cpe, dir]))
            .await,
        Err(EntDbError::Forbidden)
    ));
    ent.astreinte_declarer_a(etab, dir, rd, &chaine(vec![cpe, dir]))
        .await
        .unwrap();
    ent.astreinte_declarer_a(etab, dir, rd, &chaine(vec![dir, cpe]))
        .await
        .unwrap();
    let a = ent.astreinte_a(etab, cpe, rc, maintenant).await.unwrap();
    assert_eq!(
        a.iter().map(|x| (x.niveau, x.user_id)).collect::<Vec<_>>(),
        vec![(1, dir), (2, cpe)],
        "la dernière chaîne remplace la précédente"
    );
    assert!(
        ent.etat_nuit_a(etab, cpe, rc, nuit)
            .await
            .unwrap()
            .astreinte_complete
    );

    // ── Planning : le trou se comble ; pas de doublon ; un parent n'est pas planifiable.
    let s = |u: Uuid| ServiceSaisie {
        batiment_id: bat,
        nuit,
        user_id: u,
        fonction: "aed".into(),
    };
    assert!(refuse(
        ent.service_nuit_planifier_a(
            etab,
            dir,
            rd,
            &ServiceSaisie {
                fonction: "pion".into(),
                ..s(cpe)
            }
        )
        .await
    ));
    assert!(refuse(
        ent.service_nuit_planifier_a(etab, dir, rd, &s(cast.parent_lea.user_id))
            .await
    ));
    let svc = ent
        .service_nuit_planifier_a(etab, dir, rd, &s(cpe))
        .await
        .unwrap();
    assert!(
        matches!(
            ent.service_nuit_planifier_a(etab, dir, rd, &s(cpe)).await,
            Err(EntDbError::Refus(..))
        ),
        "déjà planifié"
    );
    assert_eq!(
        ent.etat_nuit_a(etab, dir, rd, nuit)
            .await
            .unwrap()
            .trous
            .iter()
            .find(|t| t.batiment_id == bat)
            .map(|t| t.planifies),
        Some(1)
    );
    ent.service_nuit_planifier_a(etab, dir, rd, &s(dir))
        .await
        .unwrap();
    assert!(
        !ent.etat_nuit_a(etab, dir, rd, nuit)
            .await
            .unwrap()
            .trous
            .iter()
            .any(|t| t.batiment_id == bat),
        "plus de trou"
    );
    assert_eq!(
        ent.planning_nuit_a(etab, cpe, rc, nuit)
            .await
            .unwrap()
            .iter()
            .filter(|x| x.batiment_id == bat)
            .count(),
        2
    );

    // ── Prise, fin, transmission : la personne planifiée seule, dans l'ordre.
    assert!(
        refuse(
            ent.service_nuit_finir_a(etab, cpe, rc, bat, maintenant)
                .await
        ),
        "pas de fin avant la prise"
    );
    assert!(
        refuse(
            ent.service_nuit_prendre_a(etab, cpe, rc, Uuid::new_v4(), maintenant)
                .await
        ),
        "pas planifié ailleurs"
    );
    ent.service_nuit_prendre_a(etab, cpe, rc, bat, maintenant)
        .await
        .unwrap();
    ent.service_nuit_prendre_a(etab, cpe, rc, bat, maintenant)
        .await
        .unwrap();
    assert!(
        refuse(
            ent.service_nuit_transmettre_a(etab, cpe, rc, bat, maintenant)
                .await
        ),
        "pas de transmission avant la fin"
    );
    ent.service_nuit_finir_a(etab, cpe, rc, bat, maintenant)
        .await
        .unwrap();
    ent.service_nuit_transmettre_a(etab, cpe, rc, bat, maintenant)
        .await
        .unwrap();
    let v = ent.planning_nuit_a(etab, dir, rd, nuit).await.unwrap();
    let v = v.iter().find(|x| x.id == svc).unwrap();
    assert!(v.pris_le.is_some() && v.fin_le.is_some() && v.transmission_le.is_some());
    assert!(
        refuse(ent.service_nuit_retirer_a(etab, dir, rd, svc).await),
        "un service commencé ne se retire pas"
    );
    assert!(matches!(
        ent.service_nuit_prendre_a(etab, cast.parent_lea.user_id, rpar, bat, maintenant)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(
        sqlx::query("DELETE FROM ent_internat_service_nuit")
            .execute(pool)
            .await
            .is_err(),
        "un service ne se supprime pas"
    );
}
