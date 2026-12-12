//! Socle 34 santé, lot S2c : consignes v2 (audiences, lecteurs, retrait, export), fiche d'urgence v2, trousses,
//! protocoles, éprouvés contre PostgreSQL (feature `labo`). Sans `ENT_DATABASE_URL`, les scénarios sont ignorés.

use super::*;
use crate::dossier_personnes::InterdictionSaisie;
use crate::sante_s1::AjoutMembre;
use crate::sante_s2c::{
    AudienceConsigne as A, EcrireProtocole, EnregistrerTrousse, Inventaire, ModifierTrousse,
    PublierConsigne, CONDUITE_DANS_LA_TROUSSE,
};
use chrono::Duration;
use ent_auth::Action;
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |e| {
        e.install_brain_p0();
    })
    .await;
    Some((ent, cast))
}

fn refus<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Refus(..)))
}

fn interdit<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Forbidden))
}

const INF: &str = "infirmerie";

async fn n1_avec_infirmiere(ent: &PgEnt, cast: &LaboCast) -> Uuid {
    let etab = cast.etablissement_id;
    ent.sante_niveau_labo(etab, true).await.unwrap();
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let inf = cast.infirmieres[0].user_id;
    ent.sante_cercle_ajouter_for_actor(
        etab,
        cast.direction.user_id,
        "direction",
        AjoutMembre {
            user_id: inf,
            fonction: "infirmier".into(),
            du: jour,
            au: None,
        },
    )
    .await
    .unwrap();
    inf
}

fn manuelle(
    eleve_id: Uuid,
    code: &str,
    audiences: Vec<A>,
    au: chrono::NaiveDate,
) -> PublierConsigne {
    PublierConsigne {
        eleve_id,
        code: code.into(),
        audiences,
        source: "manuelle".into(),
        source_ref: None,
        motif_manuelle: Some("arrivee_recente".into()),
        du: None,
        au: Some(au),
    }
}

async fn acces(ent: &PgEnt, etab: Uuid, categorie: &str) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM ent_san_acces WHERE etablissement_id = $1 AND categorie = $2",
    )
    .bind(etab)
    .bind(categorie)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap()
}

#[tokio::test]
async fn s2c_consignes_audiences_lecteurs_et_export() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (lea, tom) = (cast.eleve_lea_id, cast.eleve_tom_id);
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();

    // N-0 : rien ne se publie (pas de cercle, pas de niveau).
    assert!(ent
        .sante_consigne_publier_for_actor(
            etab,
            cast.infirmieres[0].user_id,
            INF,
            manuelle(
                lea,
                "repas_sans_arachide",
                vec![A::Restauration],
                jour + Duration::days(30)
            )
        )
        .await
        .is_err());
    let inf = n1_avec_infirmiere(&ent, &cast).await;

    // Hors cercle : refus ; saisies incohérentes : refus (motif, 3 mois, audience, catalogue).
    assert!(interdit(
        ent.sante_consigne_publier_for_actor(
            etab,
            cast.cpe.user_id,
            "cpe",
            manuelle(
                lea,
                "repas_sans_arachide",
                vec![A::Restauration],
                jour + Duration::days(30)
            )
        )
        .await
    ));
    assert!(refus(
        ent.sante_consigne_publier_for_actor(
            etab,
            inf,
            INF,
            PublierConsigne {
                motif_manuelle: None,
                ..manuelle(
                    lea,
                    "repas_sans_arachide",
                    vec![A::Restauration],
                    jour + Duration::days(30)
                )
            }
        )
        .await
    ));
    assert!(refus(
        ent.sante_consigne_publier_for_actor(
            etab,
            inf,
            INF,
            manuelle(
                lea,
                "repas_sans_arachide",
                vec![A::Restauration],
                jour + Duration::days(120)
            )
        )
        .await
    ));
    assert!(refus(
        ent.sante_consigne_publier_for_actor(
            etab,
            inf,
            INF,
            manuelle(
                lea,
                "place_proche_sortie",
                vec![A::Restauration],
                jour + Duration::days(30)
            )
        )
        .await
    ));
    assert!(refus(
        ent.sante_consigne_publier_for_actor(
            etab,
            inf,
            INF,
            manuelle(
                lea,
                "allergie_arachide",
                vec![A::Restauration],
                jour + Duration::days(30)
            )
        )
        .await
    ));
    // PAI : la référence doit être un PAI actif de l'élève.
    assert!(refus(
        ent.sante_consigne_publier_for_actor(
            etab,
            inf,
            INF,
            PublierConsigne {
                source: "pai".into(),
                source_ref: Some(Uuid::new_v4()),
                motif_manuelle: None,
                ..manuelle(
                    lea,
                    "trousse_urgence",
                    vec![A::Professeurs],
                    jour + Duration::days(30)
                )
            }
        )
        .await
    ));

    // CS-34 : nouvel élève attendu au self le matin même, consigne manuelle avant la signature du PAI.
    let arachide = ent
        .sante_consigne_publier_for_actor(
            etab,
            inf,
            INF,
            manuelle(
                lea,
                "repas_sans_arachide",
                vec![A::Restauration, A::Sorties],
                jour + Duration::days(30),
            ),
        )
        .await
        .unwrap();
    assert_eq!(arachide.source.as_deref(), Some("manuelle"));
    assert!(
        refus(
            ent.sante_consigne_publier_for_actor(
                etab,
                inf,
                INF,
                manuelle(
                    lea,
                    "repas_sans_arachide",
                    vec![A::Restauration],
                    jour + Duration::days(10)
                )
            )
            .await
        ),
        "une en vigueur"
    );
    let effort = ent
        .sante_consigne_publier_for_actor(
            etab,
            inf,
            INF,
            manuelle(
                lea,
                "pas_effort_intense",
                vec![A::Professeurs],
                jour + Duration::days(30),
            ),
        )
        .await
        .unwrap();
    ent.sante_consigne_publier_for_actor(
        etab,
        inf,
        INF,
        manuelle(
            tom,
            "acces_eau_libre",
            vec![A::Professeurs],
            jour + Duration::days(30),
        ),
    )
    .await
    .unwrap();

    // Restauration (gestion des repas) : la consigne alimentaire seulement, sans source ; jamais la liste des
    // professeurs.
    let compta = cast.compta.user_id;
    let c = ent
        .sante_consignes_eleve_for_actor(etab, compta, "compta", lea)
        .await
        .unwrap();
    assert!(!c.cercle);
    assert_eq!(
        c.consignes
            .iter()
            .map(|x| x.code.as_str())
            .collect::<Vec<_>>(),
        vec!["repas_sans_arachide"]
    );
    assert!(c
        .consignes
        .iter()
        .all(|x| x.source.is_none() && x.motif_manuelle.is_none()));
    let l = ent
        .sante_consignes_du_jour_for_actor(etab, compta, "compta", "restauration")
        .await
        .unwrap();
    assert_eq!(l.eleves.len(), 1);
    assert_eq!(
        l.eleves[0].consignes[0].libelle,
        "Repas : servir sans arachide"
    );
    assert!(interdit(
        ent.sante_consignes_du_jour_for_actor(etab, compta, "compta", "professeurs")
            .await
    ));

    // Professeur : ses élèves seulement, l'audience « professeurs » seulement.
    let prof = cast.prof.user_id;
    let prof_lea = ent
        .autoriser_eleve(etab, prof, "prof", Action::ContraintesLire, lea)
        .await
        .unwrap();
    match ent
        .sante_consignes_eleve_for_actor(etab, prof, "prof", lea)
        .await
    {
        Ok(c) => {
            assert!(prof_lea);
            assert_eq!(
                c.consignes.iter().map(|x| x.id).collect::<Vec<_>>(),
                vec![effort.id]
            );
        }
        Err(e) => assert!(!prof_lea && matches!(e, EntDbError::Forbidden), "{e:?}"),
    }
    let lp = ent
        .sante_consignes_du_jour_for_actor(etab, prof, "prof", "professeurs")
        .await
        .unwrap();
    for e in &lp.eleves {
        assert!(ent
            .autoriser_eleve(etab, prof, "prof", Action::ContraintesLire, e.eleve_id)
            .await
            .unwrap());
        assert!(e
            .consignes
            .iter()
            .all(|x| x.audiences.contains(&"professeurs".to_string())));
    }
    assert!(interdit(
        ent.sante_consignes_du_jour_for_actor(etab, prof, "prof", "restauration")
            .await
    ));
    // Parent et élève : jamais.
    assert!(interdit(
        ent.sante_consignes_eleve_for_actor(etab, cast.parent_lea.user_id, "parent", lea)
            .await
    ));

    // CS-37 : l'AESH lit toutes les consignes des seuls élèves qu'il accompagne ce jour.
    let aesh = cast.psys[0].user_id;
    assert!(interdit(
        ent.sante_consignes_eleve_for_actor(etab, aesh, "psy", lea)
            .await
    ));
    sqlx::query("INSERT INTO ent_aesh_affectation (id, etablissement_id, eleve_id, aesh_nom, aesh_user_id, date_debut,
                                                    affecte_par_user_id) VALUES ($1, $2, $3, 'AESH', $4, $5, $6)")
        .bind(Uuid::new_v4()).bind(etab).bind(lea).bind(aesh).bind(jour).bind(cast.direction.user_id)
        .execute(ent.pool_verif()).await.unwrap();
    let c = ent
        .sante_consignes_eleve_for_actor(etab, aesh, "psy", lea)
        .await
        .unwrap();
    assert_eq!(c.consignes.len(), 2);
    assert!(interdit(
        ent.sante_consignes_eleve_for_actor(etab, aesh, "psy", tom)
            .await
    ));
    let la = ent
        .sante_consignes_du_jour_for_actor(etab, aesh, "psy", "aesh")
        .await
        .unwrap();
    assert_eq!(
        la.eleves.iter().map(|e| e.eleve_id).collect::<Vec<_>>(),
        vec![lea]
    );

    // Export pour le prestataire (CS-56) : validité imprimée, aucune source, tracé.
    assert!(interdit(
        ent.sante_consignes_export_for_actor(etab, prof, "prof")
            .await
    ));
    let avant = acces(&ent, etab, "consignes_export").await;
    let x = ent
        .sante_consignes_export_for_actor(etab, compta, "compta")
        .await
        .unwrap();
    assert!(
        x.contenu.contains("valable ce jour seulement")
            && x.contenu.contains("Repas : servir sans arachide")
    );
    assert!(!x.contenu.contains("manuelle") && !x.contenu.contains("arrivee_recente"));
    assert_eq!(x.lignes, 1);
    assert_eq!(acces(&ent, etab, "consignes_export").await, avant + 1);

    // Retrait daté, une fois ; le cercle garde l'historique ; les autres ne voient plus la consigne.
    ent.sante_consigne_retirer_for_actor(etab, inf, INF, arachide.id)
        .await
        .unwrap();
    assert!(refus(
        ent.sante_consigne_retirer_for_actor(etab, inf, INF, arachide.id)
            .await
    ));
    assert!(ent
        .sante_consignes_eleve_for_actor(etab, compta, "compta", lea)
        .await
        .unwrap()
        .consignes
        .is_empty());
    let h = ent
        .sante_consignes_eleve_for_actor(etab, inf, INF, lea)
        .await
        .unwrap();
    assert!(
        h.cercle
            && h.consignes
                .iter()
                .any(|x| x.id == arachide.id && x.retire_le.is_some())
    );
    // Une nouvelle consigne du même code peut être publiée après le retrait.
    ent.sante_consigne_publier_for_actor(
        etab,
        inf,
        INF,
        manuelle(
            lea,
            "repas_sans_arachide",
            vec![A::Restauration],
            jour + Duration::days(60),
        ),
    )
    .await
    .unwrap();

    // Port R-S51 (discipline) ; en base : aucune réécriture, aucune suppression, aucun code hors catalogue.
    assert!(ent
        .sante_consigne_active(etab, tom, "acces_eau_libre")
        .await
        .unwrap());
    assert!(!ent
        .sante_consigne_active(etab, tom, "telephone_suivi_medical_autorise")
        .await
        .unwrap());
    assert!(
        sqlx::query("UPDATE ent_san_consigne SET au = au + 1 WHERE id = $1")
            .bind(effort.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(sqlx::query("DELETE FROM ent_san_consigne WHERE id = $1")
        .bind(effort.id)
        .execute(ent.pool_verif())
        .await
        .is_err());
    assert!(
        sqlx::query("DELETE FROM ent_san_consigne_audience WHERE consigne_id = $1")
            .bind(effort.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(sqlx::query("INSERT INTO ent_san_consigne (id, etablissement_id, eleve_id, code, source, motif_manuelle, du,
                                                       au, publie_par)
                         VALUES ($1, $2, $3, 'allergie_arachide', 'manuelle', 'arrivee_recente', $4, $4, $5)")
        .bind(Uuid::new_v4()).bind(etab).bind(tom).bind(jour).bind(inf)
        .execute(ent.pool_verif()).await.is_err());
    // Événements sans code ni libellé.
    let fuite: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_metier_event WHERE etablissement_id = $1
                                           AND type LIKE 'sante.consigne%' AND payload::text ~ 'arachide|effort'")
        .bind(etab).fetch_one(ent.pool_verif()).await.unwrap();
    assert_eq!(fuite, 0);
    let publies: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_metier_event WHERE etablissement_id = $1
                                             AND type = 'sante.consigne_publiee'",
    )
    .bind(etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(publies, 4);
}

#[tokio::test]
async fn s2c_fiche_urgence_trousses_et_protocoles() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let lea = cast.eleve_lea_id;
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let inf = n1_avec_infirmiere(&ent, &cast).await;
    ent.sante_consigne_publier_for_actor(
        etab,
        inf,
        INF,
        manuelle(
            lea,
            "trousse_urgence",
            vec![A::Professeurs, A::Sorties],
            jour + Duration::days(30),
        ),
    )
    .await
    .unwrap();
    ent.sante_consigne_publier_for_actor(
        etab,
        inf,
        INF,
        manuelle(
            lea,
            "repas_sans_lait",
            vec![A::Restauration],
            jour + Duration::days(30),
        ),
    )
    .await
    .unwrap();

    // Trousses : lieu sans mot médical, nature cohérente, date non passée ; réservé à l'infirmerie du cercle.
    let t = |lieu: &str| EnregistrerTrousse {
        nature: "eleve".into(),
        eleve_id: Some(lea),
        lieu: lieu.into(),
        portee_par_eleve: false,
        conservation: None,
        peremption: Some(jour + Duration::days(20)),
    };
    assert!(interdit(
        ent.sante_trousse_enregistrer_for_actor(etab, cast.cpe.user_id, "cpe", t("Vie scolaire"))
            .await
    ));
    assert!(refus(
        ent.sante_trousse_enregistrer_for_actor(etab, inf, INF, t("Frigo, insuline de Léa"))
            .await
    ));
    assert!(refus(
        ent.sante_trousse_enregistrer_for_actor(
            etab,
            inf,
            INF,
            EnregistrerTrousse {
                eleve_id: None,
                ..t("Salle des professeurs")
            }
        )
        .await
    ));
    assert!(refus(
        ent.sante_trousse_enregistrer_for_actor(
            etab,
            inf,
            INF,
            EnregistrerTrousse {
                peremption: Some(jour - Duration::days(1)),
                ..t("Salle des professeurs")
            }
        )
        .await
    ));
    let tr = ent
        .sante_trousse_enregistrer_for_actor(etab, inf, INF, t("Salle des professeurs, sac rouge"))
        .await
        .unwrap();
    assert_eq!(tr.echeance, "a_renouveler");
    // Double envoi : refusé (même nature, même élève, même lieu).
    assert!(refus(
        ent.sante_trousse_enregistrer_for_actor(
            etab,
            inf,
            INF,
            t("salle des professeurs, sac rouge ")
        )
        .await
    ));
    assert!(tr.libelle.starts_with("Trousse, "), "{}", tr.libelle);

    // Fiche d'urgence v2 : la direction (sante.urgence_lire) en sortie lit l'audience « sorties » seulement ; pas de
    // consigne alimentaire réservée à la restauration ; conduite « dans la trousse » ; numéros ; filigrane ; tracée.
    let dir = cast.direction.user_id;
    let avant = acces(&ent, etab, "fiche_urgence").await;
    let f = ent
        .sante_fiche_urgence_v2_for_actor(etab, dir, "direction", lea, "sortie")
        .await
        .unwrap();
    assert_eq!(f.niveau, "minimale");
    assert_eq!(
        f.consignes
            .iter()
            .map(|c| c.code.as_str())
            .collect::<Vec<_>>(),
        vec!["trousse_urgence"]
    );
    assert_eq!(f.conduite_a_tenir, Some(CONDUITE_DANS_LA_TROUSSE));
    assert_eq!(f.trousses.len(), 1);
    assert!(
        f.trousses[0].peremption.is_none(),
        "la péremption reste à l'infirmerie"
    );
    assert!(
        f.numeros.iter().any(|n| n.numero == "15") && f.numeros.iter().any(|n| n.numero == "114")
    );
    assert!(f.filigrane.starts_with("Fiche confidentielle, "));
    assert_eq!(acces(&ent, etab, "fiche_urgence").await, avant + 1);
    assert!(f.consigne_direction.is_none());
    assert!(refus(
        ent.sante_fiche_urgence_v2_for_actor(etab, dir, "direction", lea, "accompagnement")
            .await
    ));
    // Contre-revue (constat 1) : le contexte n'ouvre jamais une audience que le lecteur n'a pas (le professeur n'est
    // pas de l'internat : « nuit » ne lui donne pas les consignes de nuit).
    assert!(interdit(
        ent.sante_fiche_urgence_v2_for_actor(etab, cast.prof.user_id, "prof", lea, "nuit")
            .await
    ));
    assert!(refus(
        ent.sante_fiche_urgence_v2_for_actor(etab, dir, "direction", lea, "partout")
            .await
    ));
    assert!(interdit(
        ent.sante_fiche_urgence_v2_for_actor(
            etab,
            cast.parent_lea.user_id,
            "parent",
            lea,
            "sortie"
        )
        .await
    ));
    // Le cercle voit toutes les consignes.
    let fc = ent
        .sante_fiche_urgence_v2_for_actor(etab, inf, INF, lea, "sortie")
        .await
        .unwrap();
    assert_eq!(fc.niveau, "cercle");
    assert_eq!(fc.consignes.len(), 2);

    // Joignables autorisés seulement : une personne interdite de remise disparaît de la fiche.
    let titulaire = ent
        .responsables_bruts(etab, lea)
        .await
        .unwrap()
        .into_iter()
        .find(|r| r.actif && r.autorite_parentale)
        .expect("titulaire")
        .personne
        .id;
    assert!(f.joignables.iter().any(|j| j.personne_id == titulaire));
    ent.poser_interdiction_for_actor(
        etab,
        dir,
        "direction",
        lea,
        &InterdictionSaisie {
            personne_id: Some(titulaire),
            objet: vec!["remise".into()],
            fondement: "decision_justice".into(),
            motif: Some("motif sensible".into()),
            consigne: "Ne pas remettre ; prévenir la direction".into(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let f = ent
        .sante_fiche_urgence_v2_for_actor(etab, dir, "direction", lea, "sortie")
        .await
        .unwrap();
    assert!(
        !f.joignables.iter().any(|j| j.personne_id == titulaire),
        "personne interdite jamais sur la fiche"
    );

    // Modification journalisée : lieu, péremption renouvelée, état ; « retirée » est définitif.
    let tr = ent
        .sante_trousse_modifier_for_actor(
            etab,
            inf,
            INF,
            tr.id,
            ModifierTrousse {
                lieu: Some("Cantine, bureau du chef".into()),
                peremption: Some(jour + Duration::days(200)),
                etat: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(tr.echeance, "ok");
    assert!(refus(
        ent.sante_trousse_modifier_for_actor(
            etab,
            inf,
            INF,
            tr.id,
            ModifierTrousse {
                lieu: Some("Armoire à cortico\u{ef}des".into()),
                ..Default::default()
            }
        )
        .await
    ));
    let journal: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_san_trousse_evenement WHERE trousse_id = $1")
            .bind(tr.id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(journal, 3);

    // Péremption à J-30 : un avis à la famille, une seule fois par date (passage quotidien idempotent).
    let tr2 = ent
        .sante_trousse_enregistrer_for_actor(etab, inf, INF, t("Infirmerie"))
        .await
        .unwrap();
    assert_eq!(
        ent.sante_trousses_peremptions_au(etab, jour).await.unwrap(),
        1
    );
    assert_eq!(
        ent.sante_trousses_peremptions_au(etab, jour).await.unwrap(),
        0
    );
    let a: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_ntf_avis WHERE etablissement_id = $1
                                      AND nature = 'sante.trousse_a_renouveler'",
    )
    .bind(etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(a, 1);
    let l = ent
        .sante_trousses_for_actor(etab, inf, INF, true)
        .await
        .unwrap();
    assert_eq!(l.iter().map(|x| x.id).collect::<Vec<_>>(), vec![tr2.id]);
    ent.sante_trousse_modifier_for_actor(
        etab,
        inf,
        INF,
        tr2.id,
        ModifierTrousse {
            etat: Some("retiree".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(refus(
        ent.sante_trousse_modifier_for_actor(
            etab,
            inf,
            INF,
            tr2.id,
            ModifierTrousse {
                etat: Some("presente".into()),
                ..Default::default()
            }
        )
        .await
    ));

    // Trousse collective : inventaire codé.
    let col = ent
        .sante_trousse_enregistrer_for_actor(
            etab,
            inf,
            INF,
            EnregistrerTrousse {
                nature: "collective".into(),
                eleve_id: None,
                lieu: "Loge".into(),
                portee_par_eleve: false,
                conservation: None,
                peremption: None,
            },
        )
        .await
        .unwrap();
    assert!(refus(
        ent.sante_trousse_inventaire_for_actor(
            etab,
            inf,
            INF,
            col.id,
            Inventaire {
                manquants: vec!["seringue".into()]
            }
        )
        .await
    ));
    assert!(refus(
        ent.sante_trousse_inventaire_for_actor(etab, inf, INF, tr.id, Inventaire::default())
            .await
    ));
    let v = ent
        .sante_trousse_inventaire_for_actor(
            etab,
            inf,
            INF,
            col.id,
            Inventaire {
                manquants: vec!["gants".into(), "compresses".into(), "gants".into()],
            },
        )
        .await
        .unwrap();
    let i = v.dernier_inventaire.expect("inventaire");
    assert!(!i.conforme);
    assert_eq!(
        i.manquants,
        vec!["compresses".to_string(), "gants".to_string()]
    );

    // Protocoles : écrits par le cercle, sans nom d'élève, validés par le médecin seulement ; le personnel ne lit que
    // la version validée.
    let (nom, prenom): (String, String) =
        sqlx::query_as("SELECT nom, prenom FROM ent_eleve WHERE id = $1")
            .bind(lea)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    let ecrire = |contenu: String| EcrireProtocole {
        protocole_id: None,
        theme: Some("malaise".into()),
        titre: Some("Malaise en classe".into()),
        contenu,
    };
    assert!(interdit(
        ent.sante_protocole_ecrire_for_actor(
            etab,
            dir,
            "direction",
            ecrire("Allonger l'élève, appeler le 15.".into())
        )
        .await
    ));
    assert!(refus(
        ent.sante_protocole_ecrire_for_actor(
            etab,
            inf,
            INF,
            ecrire(format!(
                "Comme pour {prenom} {nom} : allonger, appeler le 15."
            ))
        )
        .await
    ));
    let p = ent
        .sante_protocole_ecrire_for_actor(
            etab,
            inf,
            INF,
            ecrire("Allonger l'élève, rester auprès de lui, appeler le 15.".into()),
        )
        .await
        .unwrap();
    let v1 = p.a_valider.clone().expect("version à valider");
    assert!(p.en_vigueur.is_none());
    assert!(
        ent.sante_protocoles_for_actor(etab, cast.prof.user_id, "prof")
            .await
            .unwrap()
            .is_empty(),
        "rien d'affiché avant la validation du médecin"
    );
    assert!(
        interdit(
            ent.sante_protocole_valider_for_actor(etab, inf, INF, p.id, 1)
                .await
        ),
        "l'infirmière ne valide pas"
    );
    // Le médecin de secteur (profil infirmerie, fonction « médecin » au cercle).
    let med = cast.infirmieres[1].user_id;
    let role_med = INF;
    ent.sante_cercle_ajouter_for_actor(
        etab,
        dir,
        "direction",
        AjoutMembre {
            user_id: med,
            fonction: "medecin".into(),
            du: jour,
            au: None,
        },
    )
    .await
    .unwrap();
    {
        let p = ent
            .sante_protocole_valider_for_actor(etab, med, role_med, p.id, 1)
            .await
            .unwrap();
        assert_eq!(p.en_vigueur.as_ref().map(|v| v.id), Some(v1.id));
        assert!(
            refus(
                ent.sante_protocole_valider_for_actor(etab, med, role_med, p.id, 1)
                    .await
            ),
            "une fois"
        );
        let vus = ent
            .sante_protocoles_for_actor(etab, cast.prof.user_id, "prof")
            .await
            .unwrap();
        assert_eq!(vus.len(), 1);
        assert!(vus[0].a_valider.is_none());
        // Nouvelle version : la précédente reste en vigueur jusqu'à sa validation.
        let p2 = ent
            .sante_protocole_ecrire_for_actor(
                etab,
                inf,
                INF,
                EcrireProtocole {
                    protocole_id: Some(p.id),
                    theme: None,
                    titre: None,
                    contenu: "Allonger, couvrir, appeler le 15.".into(),
                },
            )
            .await
            .unwrap();
        assert_eq!(p2.en_vigueur.as_ref().map(|v| v.version), Some(1));
        assert_eq!(p2.a_valider.as_ref().map(|v| v.version), Some(2));
        assert!(refus(
            ent.sante_protocole_valider_for_actor(etab, med, role_med, p.id, 1)
                .await
        ));
        // Double envoi d'une version identique : refusé.
        assert!(refus(
            ent.sante_protocole_ecrire_for_actor(
                etab,
                inf,
                INF,
                EcrireProtocole {
                    protocole_id: Some(p.id),
                    theme: None,
                    titre: None,
                    contenu: "Allonger, couvrir, appeler le 15.".into(),
                }
            )
            .await
        ));
    }
    // En base : une version ne se réécrit pas.
    assert!(sqlx::query(
        "UPDATE ent_san_protocole_version SET contenu = 'autre texte, plus long' WHERE id = $1"
    )
    .bind(v1.id)
    .execute(ent.pool_verif())
    .await
    .is_err());
    ent.sante_protocole_archiver_for_actor(etab, inf, INF, p.id)
        .await
        .unwrap();
    assert!(ent
        .sante_protocoles_for_actor(etab, inf, INF)
        .await
        .unwrap()
        .is_empty());
}

/// Fusion d'élèves (SD-16) : les consignes restent sur l'ancienne fiche, se lisent depuis la fiche conservée, et
/// l'infirmerie est alertée tant qu'elle ne les a pas reprises.
#[tokio::test]
async fn s2c_fusion_alerte_et_lecture_depuis_la_fiche_conservee() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (lea, tom) = (cast.eleve_lea_id, cast.eleve_tom_id);
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let inf = n1_avec_infirmiere(&ent, &cast).await;
    let c = ent
        .sante_consigne_publier_for_actor(
            etab,
            inf,
            INF,
            manuelle(
                lea,
                "repas_sans_arachide",
                vec![A::Restauration],
                jour + Duration::days(30),
            ),
        )
        .await
        .unwrap();
    assert!(ent
        .sante_fusions_a_reprendre_for_actor(etab, inf, INF)
        .await
        .unwrap()
        .is_empty());

    // Léa est fusionnée dans Tom (fiche conservée).
    sqlx::query("UPDATE ent_eleve SET fusionne_dans = $2 WHERE id = $1")
        .bind(lea)
        .bind(tom)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let a = ent
        .sante_fusions_a_reprendre_for_actor(etab, inf, INF)
        .await
        .unwrap();
    assert_eq!(a.len(), 1);
    assert_eq!(
        (
            a[0].ancien_eleve_id,
            a[0].conserve_id,
            a[0].consignes,
            a[0].trousses
        ),
        (lea, tom, 1, 0)
    );
    assert!(interdit(
        ent.sante_fusions_a_reprendre_for_actor(etab, cast.cpe.user_id, "cpe")
            .await
    ));
    // La consigne reste lue depuis la fiche conservée (restauration, port de la discipline).
    let vue = ent
        .sante_consignes_eleve_for_actor(etab, cast.compta.user_id, "compta", tom)
        .await
        .unwrap();
    assert!(vue
        .consignes
        .iter()
        .any(|x| x.id == c.id && x.eleve_id == lea));
    assert!(ent
        .sante_consigne_active(etab, tom, "repas_sans_arachide")
        .await
        .unwrap());

    // Reprise : publiée sur la fiche conservée, retirée de l'ancienne ; l'alerte s'éteint.
    ent.sante_consigne_publier_for_actor(
        etab,
        inf,
        INF,
        manuelle(
            tom,
            "repas_sans_arachide",
            vec![A::Restauration],
            jour + Duration::days(30),
        ),
    )
    .await
    .unwrap();
    ent.sante_consigne_retirer_for_actor(etab, inf, INF, c.id)
        .await
        .unwrap();
    assert!(ent
        .sante_fusions_a_reprendre_for_actor(etab, inf, INF)
        .await
        .unwrap()
        .is_empty());
}
