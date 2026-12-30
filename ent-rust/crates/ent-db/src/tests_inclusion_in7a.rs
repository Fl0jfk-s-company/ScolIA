//! Socle 35 inclusion, lot IN7a : PPRE (ouverture par le professeur principal, objectifs, bilan, lecture par la famille),
//! éprouvé contre PostgreSQL (feature `labo`). Sans `ENT_DATABASE_URL`, ignoré.

use super::tests_sante_s3::{interdit, labo, refus};
use crate::inclusion_in7a::{BilanObjectif, NouvelObjectif, OuvrirPpre};
use crate::service::EntDbError;
use chrono::Duration;
use uuid::Uuid;

fn introuvable<T>(r: Result<T, EntDbError>) -> bool {
    matches!(
        r,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    )
}

fn obj(texte: &str, jours: i64, aujourdhui: chrono::NaiveDate) -> NouvelObjectif {
    NouvelObjectif {
        competence: Some("D1".into()),
        texte: texte.into(),
        action: Some("Séance de soutien hebdomadaire".into()),
        echeance: aujourdhui + Duration::days(jours),
    }
}

#[tokio::test]
async fn in7a_ppre_ouverture_objectifs_bilan_et_famille() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, compta, par) = (
        cast.direction.user_id,
        cast.compta.user_id,
        cast.parent_lea.user_id,
    );
    let (pp, autre) = (cast.profs[0].user_id, cast.profs.get(1).map(|p| p.user_id));
    let lea = cast.eleve_lea_id;
    let pool = ent.pool_verif();
    let aujourdhui = ent.aujourdhui_etablissement(etab).await.unwrap();

    // Un élève de plus, dans une classe dont `pp` est le professeur principal.
    let (eleve, annee, classe) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    sqlx::query("INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status) VALUES ($1, $2, 'Fictif7', 'Ppre', 'actif')")
        .bind(eleve).bind(etab).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_annee_scolaire (id, etablissement_id, libelle, date_debut, date_fin, courante) VALUES ($1, $2, $3, $4, $5, false)")
        .bind(annee).bind(etab).bind(format!("S7-{annee}")).bind(aujourdhui).bind(aujourdhui + Duration::days(400)).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_classe (id, etablissement_id, annee_id, code, libelle) VALUES ($1, $2, $3, $4, 'S7')")
        .bind(classe).bind(etab).bind(annee).bind(format!("S7-{classe}")).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_affectation (id, etablissement_id, annee_id, eleve_id, classe_id, date_debut) VALUES ($1, $2, $3, $4, $5, $6)")
        .bind(Uuid::new_v4()).bind(etab).bind(annee).bind(eleve).bind(classe).bind(aujourdhui).execute(pool).await.unwrap();

    // Ouverture : ni la famille, ni la comptabilité, ni un professeur qui n'est pas principal de l'élève.
    let ouvrir = |e| OuvrirPpre {
        eleve_id: e,
        echeance: Some(aujourdhui + Duration::days(60)),
    };
    assert!(interdit(
        ent.inclusion_ppre_ouvrir_for_actor(etab, par, "parent", ouvrir(eleve))
            .await
    ));
    assert!(introuvable(
        ent.inclusion_ppre_ouvrir_for_actor(etab, compta, "compta", ouvrir(eleve))
            .await
    ));
    assert!(
        introuvable(
            ent.inclusion_ppre_ouvrir_for_actor(etab, pp, "prof", ouvrir(eleve))
                .await
        ),
        "pas encore principal"
    );
    sqlx::query("INSERT INTO ent_service_enseignement (id, etablissement_id, annee_id, prof_user_id, matiere_libelle, classe_id, professeur_principal)
                 VALUES ($1, $2, $3, $4, 'Français', $5, true)")
        .bind(Uuid::new_v4()).bind(etab).bind(annee).bind(pp).bind(classe).execute(pool).await.unwrap();
    if let Some(a) = autre {
        assert!(introuvable(
            ent.inclusion_ppre_ouvrir_for_actor(etab, a, "prof", ouvrir(eleve))
                .await
        ));
    }
    assert!(introuvable(
        ent.inclusion_ppre_ouvrir_for_actor(etab, dir, "direction", ouvrir(Uuid::new_v4()))
            .await
    ));
    assert!(refus(
        ent.inclusion_ppre_ouvrir_for_actor(
            etab,
            pp,
            "prof",
            OuvrirPpre {
                eleve_id: eleve,
                echeance: Some(aujourdhui - Duration::days(1))
            }
        )
        .await
    ));
    let d = ent
        .inclusion_ppre_ouvrir_for_actor(etab, pp, "prof", ouvrir(eleve))
        .await
        .unwrap();
    assert!(
        refus(
            ent.inclusion_ppre_ouvrir_for_actor(etab, dir, "direction", ouvrir(eleve))
                .await
        ),
        "un seul PPRE ouvert"
    );

    // Objectifs : droits, contenu sans diagnostic, bornes, plafond de huit.
    assert!(interdit(
        ent.inclusion_ppre_objectif_ajouter_for_actor(
            etab,
            par,
            "parent",
            d,
            obj("Lire un texte court", 30, aujourdhui)
        )
        .await
    ));
    assert!(introuvable(
        ent.inclusion_ppre_objectif_ajouter_for_actor(
            etab,
            compta,
            "compta",
            d,
            obj("Lire un texte court", 30, aujourdhui)
        )
        .await
    ));
    assert!(introuvable(
        ent.inclusion_ppre_objectif_ajouter_for_actor(
            etab,
            pp,
            "prof",
            Uuid::new_v4(),
            obj("Lire un texte court", 30, aujourdhui)
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_ppre_objectif_ajouter_for_actor(
            etab,
            pp,
            "prof",
            d,
            obj("  ", 30, aujourdhui)
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_ppre_objectif_ajouter_for_actor(
            etab,
            pp,
            "prof",
            d,
            obj(&"x".repeat(301), 30, aujourdhui)
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_ppre_objectif_ajouter_for_actor(
            etab,
            pp,
            "prof",
            d,
            obj("Compenser sa dyslexie", 30, aujourdhui)
        )
        .await
    ));
    assert!(
        refus(
            ent.inclusion_ppre_objectif_ajouter_for_actor(
                etab,
                pp,
                "prof",
                d,
                NouvelObjectif {
                    competence: Some("TDAH".into()),
                    ..obj("Lire un texte court", 30, aujourdhui)
                }
            )
            .await
        ),
        "compétence diagnostiquée"
    );
    assert!(refus(
        ent.inclusion_ppre_objectif_ajouter_for_actor(
            etab,
            pp,
            "prof",
            d,
            obj("Lire un texte court", -1, aujourdhui)
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_ppre_objectif_ajouter_for_actor(
            etab,
            pp,
            "prof",
            d,
            obj("Lire un texte court", 400, aujourdhui)
        )
        .await
    ));
    let o1 = ent
        .inclusion_ppre_objectif_ajouter_for_actor(
            etab,
            pp,
            "prof",
            d,
            obj("Lire un texte court", 30, aujourdhui),
        )
        .await
        .unwrap();
    let o2 = ent
        .inclusion_ppre_objectif_ajouter_for_actor(
            etab,
            dir,
            "direction",
            d,
            obj("Écrire trois phrases", 30, aujourdhui),
        )
        .await
        .unwrap();
    for i in 0..6 {
        ent.inclusion_ppre_objectif_ajouter_for_actor(
            etab,
            pp,
            "prof",
            d,
            obj(&format!("Objectif {i}"), 30, aujourdhui),
        )
        .await
        .unwrap();
    }
    assert!(
        refus(
            ent.inclusion_ppre_objectif_ajouter_for_actor(
                etab,
                pp,
                "prof",
                d,
                obj("Un de trop", 30, aujourdhui)
            )
            .await
        ),
        "huit actifs au plus"
    );

    // Retrait avant bilan (libère une place) ; bilan une fois ; plus de retrait après bilan.
    assert!(interdit(
        ent.inclusion_ppre_objectif_retirer_for_actor(etab, par, "parent", o2)
            .await
    ));
    ent.inclusion_ppre_objectif_retirer_for_actor(etab, pp, "prof", o2)
        .await
        .unwrap();
    assert!(refus(
        ent.inclusion_ppre_objectif_retirer_for_actor(etab, pp, "prof", o2)
            .await
    ));
    assert!(
        refus(
            ent.inclusion_ppre_bilan_for_actor(
                etab,
                pp,
                "prof",
                o2,
                BilanObjectif {
                    bilan: "atteint".into()
                }
            )
            .await
        ),
        "objectif retiré"
    );
    ent.inclusion_ppre_objectif_ajouter_for_actor(
        etab,
        pp,
        "prof",
        d,
        obj("Remplaçant", 30, aujourdhui),
    )
    .await
    .unwrap();
    assert!(refus(
        ent.inclusion_ppre_bilan_for_actor(
            etab,
            pp,
            "prof",
            o1,
            BilanObjectif {
                bilan: "parfait".into()
            }
        )
        .await
    ));
    assert!(interdit(
        ent.inclusion_ppre_bilan_for_actor(
            etab,
            par,
            "parent",
            o1,
            BilanObjectif {
                bilan: "atteint".into()
            }
        )
        .await
    ));
    assert!(introuvable(
        ent.inclusion_ppre_bilan_for_actor(
            etab,
            compta,
            "compta",
            o1,
            BilanObjectif {
                bilan: "atteint".into()
            }
        )
        .await
    ));
    ent.inclusion_ppre_bilan_for_actor(
        etab,
        pp,
        "prof",
        o1,
        BilanObjectif {
            bilan: "en_progres".into(),
        },
    )
    .await
    .unwrap();
    assert!(
        refus(
            ent.inclusion_ppre_bilan_for_actor(
                etab,
                pp,
                "prof",
                o1,
                BilanObjectif {
                    bilan: "atteint".into()
                }
            )
            .await
        ),
        "une seule fois"
    );
    assert!(refus(
        ent.inclusion_ppre_objectif_retirer_for_actor(etab, pp, "prof", o1)
            .await
    ));
    assert!(
        sqlx::query("UPDATE ent_inc_ppre_objectif SET texte = 'autre' WHERE id = $1")
            .bind(o1)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM ent_inc_ppre_objectif WHERE id = $1")
            .bind(o1)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(introuvable(
        ent.inclusion_ppre_bilan_for_actor(
            etab,
            pp,
            "prof",
            Uuid::new_v4(),
            BilanObjectif {
                bilan: "atteint".into()
            }
        )
        .await
    ));

    // Lecture côté équipe : objectifs, retirés marqués, bilan ; pas pour la famille ni la comptabilité par cette voie.
    let v = ent
        .inclusion_ppre_objectifs_for_actor(etab, pp, "prof", d)
        .await
        .unwrap();
    assert_eq!(
        (
            v.objectifs.len(),
            v.objectifs.iter().filter(|o| o.retire).count(),
            v.clos
        ),
        (9, 1, false)
    );
    assert_eq!(
        v.objectifs
            .iter()
            .find(|o| o.id == o1)
            .unwrap()
            .bilan
            .as_deref(),
        Some("en_progres")
    );
    assert!(interdit(
        ent.inclusion_ppre_objectifs_for_actor(etab, par, "parent", d)
            .await
    ));
    assert!(introuvable(
        ent.inclusion_ppre_objectifs_for_actor(etab, compta, "compta", d)
            .await
    ));

    // Famille : un PPRE sur Léa, lu par son titulaire seulement, sans les objectifs retirés.
    let _ = ent
        .inclusion_ppre_ouvrir_for_actor(etab, dir, "direction", ouvrir(lea))
        .await;
    let dl: Uuid = sqlx::query_scalar("SELECT id FROM ent_inc_dossier WHERE etablissement_id = $1 AND eleve_id = $2 AND piste = 'ppre' AND etape <> 'clos'")
        .bind(etab).bind(lea).fetch_one(pool).await.unwrap();
    let ol = ent
        .inclusion_ppre_objectif_ajouter_for_actor(
            etab,
            dir,
            "direction",
            dl,
            obj("Prendre la parole en classe", 40, aujourdhui),
        )
        .await
        .unwrap();
    let retire = ent
        .inclusion_ppre_objectif_ajouter_for_actor(
            etab,
            dir,
            "direction",
            dl,
            obj("Saisie erronée", 40, aujourdhui),
        )
        .await
        .unwrap();
    ent.inclusion_ppre_objectif_retirer_for_actor(etab, dir, "direction", retire)
        .await
        .unwrap();
    ent.inclusion_ppre_bilan_for_actor(
        etab,
        dir,
        "direction",
        ol,
        BilanObjectif {
            bilan: "atteint".into(),
        },
    )
    .await
    .unwrap();
    let m = ent
        .inclusion_mon_ppre_for_actor(etab, par, "parent", lea)
        .await
        .unwrap();
    assert!(m.iter().any(|p| p.dossier_id == dl
        && p.objectifs
            .iter()
            .any(|o| o.id == ol && o.bilan.as_deref() == Some("atteint"))
        && p.objectifs.iter().all(|o| !o.retire)));
    assert!(
        interdit(
            ent.inclusion_mon_ppre_for_actor(etab, cast.parent_tom.user_id, "parent", lea)
                .await
        ),
        "pas titulaire de Léa"
    );
    assert!(interdit(
        ent.inclusion_mon_ppre_for_actor(etab, pp, "prof", lea)
            .await
    ));
    let traces: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_inc_acces WHERE etablissement_id = $1 AND eleve_id = $2 AND acteur_user_id = $3 AND objet = 'dossier' AND action = 'lire'")
        .bind(etab).bind(lea).bind(par).fetch_one(pool).await.unwrap();
    assert_eq!(traces, 1);

    // PPRE clos : plus d'ajout, de retrait ni de bilan.
    let ferme = ent
        .inclusion_dossier_clore_for_actor(
            etab,
            dir,
            "direction",
            d,
            crate::inclusion_in2::ClorePayload {
                motif: "sans_suite".into(),
            },
        )
        .await;
    assert!(ferme.is_ok());
    assert!(refus(
        ent.inclusion_ppre_objectif_ajouter_for_actor(
            etab,
            pp,
            "prof",
            d,
            obj("Après clôture", 30, aujourdhui)
        )
        .await
    ));
    let restant = v
        .objectifs
        .iter()
        .find(|o| !o.retire && o.bilan.is_none())
        .unwrap()
        .id;
    assert!(refus(
        ent.inclusion_ppre_bilan_for_actor(
            etab,
            pp,
            "prof",
            restant,
            BilanObjectif {
                bilan: "atteint".into()
            }
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_ppre_objectif_retirer_for_actor(etab, pp, "prof", restant)
            .await
    ));
}
