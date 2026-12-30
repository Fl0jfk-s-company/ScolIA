//! Socle 38 examens, lot EX3 : salles d'épreuve, placement, voisins séparés, contrôle, éprouvés contre PostgreSQL.

use super::tests_sante_s3::{interdit, labo, refus};
use crate::examens_ex2::{CiblePublic, NouvelleEpreuve, NouvelleSession};
use crate::examens_ex3::{DeplacerPlace, ModifSalle, NouvelleSalle, PaireVoisins};
use crate::service::EntDbError;
use chrono::{DateTime, NaiveDate, Utc};
use uuid::Uuid;

fn introuvable<T>(r: Result<T, EntDbError>) -> bool {
    matches!(
        r,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    )
}

fn conflit<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(
        r,
        Err(EntDbError::Refus(crate::service::RefusMetier::Conflit, _))
    )
}

#[tokio::test]
async fn ex3_salles_placement_controle() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, adm, cpe, par) = (
        cast.direction.user_id,
        cast.administratif.user_id,
        cast.cpe.user_id,
        cast.parent_lea.user_id,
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
    let t = format!("PL-{}", &Uuid::new_v4().simple().to_string()[..8]);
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
                libelle: "Maths".into(),
                nature: "ecrit".into(),
                debut: midi,
                duree_minutes: 120,
                materiel: None,
                anonymat: None,
            },
        )
        .await
        .unwrap();

    // Public : la classe de Léa (ou, à défaut, Léa et Tom).
    let classe: Option<Uuid> = sqlx::query_scalar("SELECT classe_id FROM ent_affectation WHERE etablissement_id = $1 AND eleve_id = $2 AND classe_id IS NOT NULL
                                                    AND date_debut <= $3 AND (date_fin IS NULL OR date_fin >= $3) LIMIT 1").bind(etab).bind(cast.eleve_lea_id).bind(jour).fetch_optional(pool).await.unwrap();
    let nb = match classe {
        Some(c) => ent
            .examens_public_ajouter_for_actor(
                etab,
                adm,
                "administratif",
                ep,
                CiblePublic {
                    niveau_id: None,
                    classe_id: Some(c),
                    groupe_id: None,
                    eleve_id: None,
                },
            )
            .await
            .unwrap(),
        None => 0,
    };
    ent.examens_public_ajouter_for_actor(
        etab,
        adm,
        "administratif",
        ep,
        CiblePublic {
            niveau_id: None,
            classe_id: None,
            groupe_id: None,
            eleve_id: Some(cast.eleve_lea_id),
        },
    )
    .await
    .ok();
    ent.examens_public_ajouter_for_actor(
        etab,
        adm,
        "administratif",
        ep,
        CiblePublic {
            niveau_id: None,
            classe_id: None,
            groupe_id: None,
            eleve_id: Some(cast.eleve_tom_id),
        },
    )
    .await
    .ok();
    let cands = ent
        .examens_candidats_for_actor(etab, dir, "direction", ep)
        .await
        .unwrap();
    assert!(cands.len() >= 2 && cands.len() as i64 >= nb);
    let n = cands.len() as i16;

    // Sans salle : le contrôle le dit ; droits.
    let c0 = ent
        .examens_controle_for_actor(etab, adm, "administratif", ep)
        .await
        .unwrap();
    assert!(
        !c0.pret
            && c0.problemes.iter().any(|p| p.code == "aucune_salle")
            && c0
                .problemes
                .iter()
                .filter(|p| p.code == "candidat_sans_place")
                .count()
                == cands.len()
    );
    for (u, r) in [(cpe, "cpe"), (par, "parent")] {
        assert!(
            interdit(ent.examens_controle_for_actor(etab, u, r, ep).await),
            "{r}"
        );
        assert!(
            interdit(
                ent.examens_placement_appliquer_for_actor(etab, u, r, ep)
                    .await
            ),
            "{r}"
        );
    }

    // Salles : capacité par défaut = moitié ; capacité inconnue exige une valeur ; salle inconnue ; doublon.
    let site = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_site (id, etablissement_id, code, libelle) VALUES ($1, $2, $3, 'Site EX3')")
        .bind(site).bind(etab).bind(format!("EX3-{}", &site.simple().to_string()[..8])).execute(pool).await.unwrap();
    let mut salles: Vec<(Uuid, Option<i32>)> = Vec::new();
    for i in 0..2 {
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_salle (id, etablissement_id, code, libelle, capacite, actif, site_id, created_by_user_id) VALUES ($1, $2, $3, $4, $5, true, $6, $7)")
            .bind(id).bind(etab).bind(format!("EX3-{}-{i}", &id.simple().to_string()[..8])).bind(format!("Salle EX3 {i}")).bind(if i == 0 { Some(40) } else { None::<i32> }).bind(site).bind(adm)
            .execute(pool).await.unwrap();
        salles.push((id, if i == 0 { Some(40) } else { None }));
    }
    // Capacité par défaut : la moitié de la capacité ordinaire ; salle sans capacité connue : une valeur est exigée.
    assert!(refus(
        ent.examens_salle_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            ep,
            NouvelleSalle {
                salle_id: salles[1].0,
                capacite_utile: None,
                a_part: false,
                responsable_user_id: None
            }
        )
        .await
    ));
    assert!(introuvable(
        ent.examens_salle_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            ep,
            NouvelleSalle {
                salle_id: Uuid::new_v4(),
                capacite_utile: Some(5),
                a_part: false,
                responsable_user_id: None
            }
        )
        .await
    ));
    assert!(refus(
        ent.examens_salle_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            ep,
            NouvelleSalle {
                salle_id: salles[0].0,
                capacite_utile: Some(0),
                a_part: false,
                responsable_user_id: None
            }
        )
        .await
    ));
    assert!(
        refus(
            ent.examens_salle_ajouter_for_actor(
                etab,
                adm,
                "administratif",
                ep,
                NouvelleSalle {
                    salle_id: salles[0].0,
                    capacite_utile: Some(5),
                    a_part: false,
                    responsable_user_id: Some(cast.parent_lea.user_id)
                }
            )
            .await
        ),
        "un parent n'est pas responsable de salle"
    );
    // Deux salles de la moitié des candidats (arrondie au-dessus) : tout le monde est placé, aucune salle n'est pleine à craquer.
    let moitie = (n + 1) / 2;
    let s1 = ent
        .examens_salle_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            ep,
            NouvelleSalle {
                salle_id: salles[0].0,
                capacite_utile: Some(moitie),
                a_part: false,
                responsable_user_id: Some(cast.prof.user_id),
            },
        )
        .await
        .unwrap();
    let s2 = ent
        .examens_salle_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            ep,
            NouvelleSalle {
                salle_id: salles[1].0,
                capacite_utile: Some(moitie),
                a_part: false,
                responsable_user_id: None,
            },
        )
        .await
        .unwrap();
    assert!(
        conflit(
            ent.examens_salle_ajouter_for_actor(
                etab,
                adm,
                "administratif",
                ep,
                NouvelleSalle {
                    salle_id: salles[1].0,
                    capacite_utile: Some(3),
                    a_part: false,
                    responsable_user_id: None
                }
            )
            .await
        ),
        "salle déjà mobilisée"
    );

    // Proposition (lecture seule) puis application ; déterministe ; chaque candidat une fois.
    let p1 = ent
        .examens_placement_proposer_for_actor(etab, adm, "administratif", ep)
        .await
        .unwrap();
    assert_eq!(p1.places.len(), cands.len());
    assert!(p1.sans_place.is_empty());
    assert!(
        ent.examens_places_for_actor(etab, dir, "direction", ep)
            .await
            .unwrap()
            .is_empty(),
        "la proposition n'écrit rien"
    );
    let a1 = ent
        .examens_placement_appliquer_for_actor(etab, adm, "administratif", ep)
        .await
        .unwrap();
    assert_eq!(a1.places.len(), p1.places.len());
    let places = ent
        .examens_places_for_actor(etab, dir, "direction", ep)
        .await
        .unwrap();
    assert_eq!(places.len(), cands.len());
    assert!(places.iter().all(|p| !p.verrouillee));
    let a2 = ent
        .examens_placement_appliquer_for_actor(etab, adm, "administratif", ep)
        .await
        .unwrap();
    assert_eq!(a2.places.len(), a1.places.len(), "rejouable");

    // EQ011 : appliquer un plan ne prévient personne ; l'envoi est un geste, puis rien ne part en double.
    let envois = || async {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND kind = 'examens.convocation'")
            .bind(etab).fetch_one(pool).await.unwrap()
    };
    assert_eq!(envois().await, 0);
    assert!(interdit(
        ent.examens_convocations_envoyer_for_actor(etab, dir, "parent", ep)
            .await
    ));
    assert_eq!(
        ent.examens_convocations_envoyer_for_actor(etab, adm, "administratif", ep)
            .await
            .unwrap(),
        cands.len()
    );
    let partis = envois().await;
    assert!(partis > 0);
    ent.examens_convocations_envoyer_for_actor(etab, adm, "administratif", ep)
        .await
        .unwrap();
    assert_eq!(envois().await, partis);

    // Contrôle : la salle 2 n'a pas de responsable.
    let c1 = ent
        .examens_controle_for_actor(etab, dir, "direction", ep)
        .await
        .unwrap();
    assert!(!c1.pret);
    assert!(c1
        .problemes
        .iter()
        .any(|p| p.code == "salle_sans_responsable" && p.salle_epreuve_id == Some(s2)));
    assert!(!c1
        .problemes
        .iter()
        .any(|p| p.code == "candidat_sans_place" || p.code == "capacite_depassee"));
    let fin = places.len();
    ent.examens_salle_modifier_for_actor(
        etab,
        adm,
        "administratif",
        s2,
        ModifSalle {
            capacite_utile: moitie,
            responsable_user_id: Some(cast.cpe.user_id),
            fin_prevue: None,
        },
    )
    .await
    .unwrap();
    let c2 = ent
        .examens_controle_for_actor(etab, dir, "direction", ep)
        .await
        .unwrap();
    assert!(
        c2.problemes
            .iter()
            .all(|p| p.code == "salle_sans_surveillant"),
        "seules les surveillances manquent (lot EX4)"
    );
    assert!(
        refus(
            ent.examens_salle_modifier_for_actor(
                etab,
                adm,
                "administratif",
                s2,
                ModifSalle {
                    capacite_utile: moitie,
                    responsable_user_id: Some(cast.parent_lea.user_id),
                    fin_prevue: None
                }
            )
            .await
        ),
        "un parent n'est pas responsable de salle"
    );
    // La salle ne ferme pas avant la fin de l'épreuve ; la capacité ne passe pas sous les places occupées.
    assert!(refus(
        ent.examens_salle_modifier_for_actor(
            etab,
            adm,
            "administratif",
            s1,
            ModifSalle {
                capacite_utile: moitie,
                responsable_user_id: None,
                fin_prevue: Some(midi)
            }
        )
        .await
    ));
    let occupees_s1 = places.iter().filter(|p| p.salle_epreuve_id == s1).count() as i16;
    if occupees_s1 > 1 {
        assert!(conflit(
            ent.examens_salle_modifier_for_actor(
                etab,
                adm,
                "administratif",
                s1,
                ModifSalle {
                    capacite_utile: occupees_s1 - 1,
                    responsable_user_id: None,
                    fin_prevue: None
                }
            )
            .await
        ));
    }
    assert!(
        conflit(
            ent.examens_salle_retirer_for_actor(etab, adm, "administratif", s1)
                .await
        ),
        "une salle qui porte des places ne se retire pas"
    );

    // Placement à la main : verrouille, remplace la place précédente, refuse une table prise et une salle d'une autre épreuve.
    let cible = &places[0];
    let (autre_salle, autre) = if cible.salle_epreuve_id == s1 {
        (
            s2,
            &places
                .iter()
                .find(|p| p.salle_epreuve_id == s2)
                .unwrap()
                .candidat_id,
        )
    } else {
        (
            s1,
            &places
                .iter()
                .find(|p| p.salle_epreuve_id == s1)
                .unwrap()
                .candidat_id,
        )
    };
    let table_prise = places
        .iter()
        .find(|p| p.candidat_id == *autre)
        .unwrap()
        .numero_table;
    assert!(
        conflit(
            ent.examens_place_deplacer_for_actor(
                etab,
                adm,
                "administratif",
                cible.candidat_id,
                DeplacerPlace {
                    salle_epreuve_id: autre_salle,
                    numero_table: table_prise
                }
            )
            .await
        ),
        "table prise"
    );
    assert!(introuvable(
        ent.examens_place_deplacer_for_actor(
            etab,
            adm,
            "administratif",
            cible.candidat_id,
            DeplacerPlace {
                salle_epreuve_id: Uuid::new_v4(),
                numero_table: 40
            }
        )
        .await
    ));
    ent.examens_place_deplacer_for_actor(
        etab,
        adm,
        "administratif",
        cible.candidat_id,
        DeplacerPlace {
            salle_epreuve_id: cible.salle_epreuve_id,
            numero_table: 99,
        },
    )
    .await
    .unwrap();
    let p_v: Vec<_> = ent
        .examens_places_for_actor(etab, dir, "direction", ep)
        .await
        .unwrap();
    assert!(p_v
        .iter()
        .any(|p| p.candidat_id == cible.candidat_id && p.verrouillee && p.numero_table == 99));
    // Un nouveau calcul garde la place verrouillée et ne place pas deux fois le candidat.
    ent.examens_placement_appliquer_for_actor(etab, adm, "administratif", ep)
        .await
        .unwrap();
    let p_v2: Vec<_> = ent
        .examens_places_for_actor(etab, dir, "direction", ep)
        .await
        .unwrap();
    assert_eq!(p_v2.len(), fin);
    assert_eq!(
        p_v2.iter()
            .filter(|p| p.candidat_id == cible.candidat_id)
            .count(),
        1
    );
    assert!(p_v2
        .iter()
        .any(|p| p.candidat_id == cible.candidat_id && p.verrouillee && p.numero_table == 99));
    // Libération : une fois ; le candidat sans place apparaît au contrôle.
    ent.examens_place_liberer_for_actor(etab, adm, "administratif", cible.candidat_id)
        .await
        .unwrap();
    assert!(introuvable(
        ent.examens_place_liberer_for_actor(etab, adm, "administratif", cible.candidat_id)
            .await
    ));
    assert!(ent
        .examens_controle_for_actor(etab, dir, "direction", ep)
        .await
        .unwrap()
        .problemes
        .iter()
        .any(|p| p.code == "candidat_sans_place" && p.candidat_id == Some(cible.candidat_id)));

    // Voisins séparés : paire d'élèves, ordre indifférent, doublon refusé, soi-même refusé.
    let (a, b) = (cast.eleve_lea_id, cast.eleve_tom_id);
    assert!(refus(
        ent.examens_voisin_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            sid,
            PaireVoisins {
                eleve_a_id: a,
                eleve_b_id: a
            }
        )
        .await
    ));
    ent.examens_voisin_ajouter_for_actor(
        etab,
        adm,
        "administratif",
        sid,
        PaireVoisins {
            eleve_a_id: a,
            eleve_b_id: b,
        },
    )
    .await
    .unwrap();
    assert!(conflit(
        ent.examens_voisin_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            sid,
            PaireVoisins {
                eleve_a_id: b,
                eleve_b_id: a
            }
        )
        .await
    ));
    ent.examens_placement_appliquer_for_actor(etab, adm, "administratif", ep)
        .await
        .unwrap();
    let pl = ent
        .examens_places_for_actor(etab, dir, "direction", ep)
        .await
        .unwrap();
    let (pa, pb) = (
        pl.iter().find(|p| p.eleve_id == a).unwrap(),
        pl.iter().find(|p| p.eleve_id == b).unwrap(),
    );
    if pa.salle_epreuve_id == pb.salle_epreuve_id {
        assert!(
            pa.numero_table.abs_diff(pb.numero_table) >= 2,
            "voisins séparés"
        );
    }
    ent.examens_voisin_retirer_for_actor(
        etab,
        adm,
        "administratif",
        sid,
        PaireVoisins {
            eleve_a_id: b,
            eleve_b_id: a,
        },
    )
    .await
    .unwrap();
    assert!(introuvable(
        ent.examens_voisin_retirer_for_actor(
            etab,
            adm,
            "administratif",
            sid,
            PaireVoisins {
                eleve_a_id: a,
                eleve_b_id: b
            }
        )
        .await
    ));

    // Un candidat exempté perd sa place ; une épreuve annulée n'accepte plus de placement.
    let ex = pl
        .iter()
        .find(|p| p.eleve_id != a && p.eleve_id != b)
        .unwrap_or(&pl[0]);
    ent.examens_candidat_exempter_for_actor(
        etab,
        dir,
        "direction",
        ex.candidat_id,
        crate::examens_ex2::Motif {
            motif: "Dispense".into(),
        },
    )
    .await
    .unwrap();
    assert!(!ent
        .examens_places_for_actor(etab, dir, "direction", ep)
        .await
        .unwrap()
        .iter()
        .any(|p| p.candidat_id == ex.candidat_id));
    ent.examens_epreuve_annuler_for_actor(
        etab,
        dir,
        "direction",
        ep,
        crate::examens_ex2::Motif {
            motif: "Salle indisponible".into(),
        },
    )
    .await
    .unwrap();
    assert!(conflit(
        ent.examens_placement_appliquer_for_actor(etab, adm, "administratif", ep)
            .await
    ));
    assert!(sqlx::query("INSERT INTO ent_exa_place (id, etablissement_id, candidat_id, salle_epreuve_id, numero_table, place_par) SELECT gen_random_uuid(), etablissement_id, id, $2, 7, $3 FROM ent_exa_candidat WHERE id = $1")
        .bind(cible.candidat_id).bind(s1).bind(adm).execute(pool).await.is_err(), "épreuve annulée : plus de place en base");
}
