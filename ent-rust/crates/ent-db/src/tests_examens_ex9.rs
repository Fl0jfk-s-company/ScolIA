//! Socle 38 examens, lot EX9 : fraude présumée, rapport, contresignature, suites décidées par la direction, éprouvés contre PostgreSQL.

use super::tests_sante_s3::{interdit, labo, refus};
use crate::examens_ex2::{CiblePublic, NouvelleEpreuve, NouvelleSession};
use crate::examens_ex3::NouvelleSalle;
use crate::examens_ex4::NouvelleSurveillance;
use crate::examens_ex9::{DecisionFraude, NouvelleFraude, RapportFraude, SignaturePv};
use crate::service::{EntDbError, RefusMetier};
use chrono::{DateTime, NaiveDate, Utc};
use uuid::Uuid;

fn conflit<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Refus(RefusMetier::Conflit, _)))
}

#[tokio::test]
async fn ex9_fraude_rapport_signatures_suites() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (adm, cpe, par, prof, dir) = (
        cast.administratif.user_id,
        cast.cpe.user_id,
        cast.parent_lea.user_id,
        cast.prof.user_id,
        cast.direction.user_id,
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
    let sid = ent
        .examens_session_creer_for_actor(
            etab,
            adm,
            "administratif",
            NouvelleSession {
                annee_id: None,
                nature: "interne".into(),
                gabarit_code: None,
                titre: format!("FR-{}", &Uuid::new_v4().simple().to_string()[..8]),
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
                libelle: "Histoire".into(),
                nature: "ecrit".into(),
                debut: midi,
                duree_minutes: 60,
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
    sqlx::query("INSERT INTO ent_site (id, etablissement_id, code, libelle) VALUES ($1, $2, $3, 'Site EX9')").bind(site).bind(etab).bind(format!("EX9-{}", &site.simple().to_string()[..8])).execute(pool).await.unwrap();
    let salle_id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_salle (id, etablissement_id, code, libelle, capacite, actif, site_id, created_by_user_id) VALUES ($1, $2, $3, 'Salle EX9', 30, true, $4, $5)")
        .bind(salle_id).bind(etab).bind(format!("EX9-{}", &salle_id.simple().to_string()[..8])).bind(site).bind(adm).execute(pool).await.unwrap();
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
    let fraude = |c: &str| NouvelleFraude {
        salle_epreuve_id: salle,
        candidat_id: cand,
        incident_id: None,
        constat: c.into(),
        pieces_saisies: Some("antisèche".into()),
        temoins: vec![],
    };

    // Un surveillant non affecté ne peut pas déclarer ; ni la famille.
    for (u, r) in [(prof, "prof"), (cpe, "cpe"), (par, "parent")] {
        assert!(
            interdit(
                ent.examens_fraude_declarer_for_actor(etab, u, r, fraude("note cachée"))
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
    assert!(refus(
        ent.examens_fraude_declarer_for_actor(etab, prof, "prof", fraude("  "))
            .await
    ));
    assert!(
        refus(
            ent.examens_fraude_declarer_for_actor(
                etab,
                prof,
                "prof",
                NouvelleFraude {
                    temoins: vec![par],
                    ..fraude("x")
                }
            )
            .await
        ),
        "un parent n'est pas témoin"
    );
    // Un candidat non placé dans la salle est refusé.
    assert!(conflit(
        ent.examens_fraude_declarer_for_actor(
            etab,
            prof,
            "prof",
            NouvelleFraude {
                candidat_id: Uuid::new_v4(),
                ..fraude("x")
            }
        )
        .await
    ));
    let id = ent
        .examens_fraude_declarer_for_actor(
            etab,
            prof,
            "prof",
            NouvelleFraude {
                temoins: vec![cpe],
                ..fraude("Note trouvée sous la table")
            },
        )
        .await
        .unwrap();
    let evt: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_metier_event WHERE etablissement_id = $1 AND type = 'examens.fraude_presumee'").bind(etab).fetch_one(pool).await.unwrap();
    assert!(evt >= 1);

    // Dossier : gestion seule (les témoins ne se voient pas) ; épreuve interne : note suspendue.
    assert!(interdit(
        ent.examens_fraude_for_actor(etab, prof, "prof", id).await
    ));
    assert!(interdit(
        ent.examens_fraudes_for_actor(etab, par, "parent", ep).await
    ));
    let d = ent
        .examens_fraude_for_actor(etab, adm, "administratif", id)
        .await
        .unwrap();
    assert!(d.fraude.note_suspendue && d.fraude.etat == "constate" && d.temoins == vec![cpe]);

    // Pas de clôture sans rapport, pas de contresignature avant rapport, pas de décision hors direction.
    let dec = |x: &str| DecisionFraude {
        decision: x.into(),
        motif: "après audition".into(),
    };
    assert!(
        conflit(
            ent.examens_fraude_decider_for_actor(etab, dir, "direction", id, dec("maintien"))
                .await
        ),
        "pas de clôture sans rapport"
    );
    assert!(conflit(
        ent.examens_fraude_signer_for_actor(
            etab,
            adm,
            "administratif",
            id,
            SignaturePv {
                refus: false,
                observation: None
            }
        )
        .await
    ));
    assert!(refus(
        ent.examens_fraude_rapporter_for_actor(
            etab,
            prof,
            "prof",
            id,
            RapportFraude {
                rapport_ref: "pv/1".into(),
                empreinte: "zz".into()
            }
        )
        .await
    ));
    ent.examens_fraude_rapporter_for_actor(
        etab,
        prof,
        "prof",
        id,
        RapportFraude {
            rapport_ref: "pv/1".into(),
            empreinte: "b".repeat(64),
        },
    )
    .await
    .unwrap();
    assert!(conflit(
        ent.examens_fraude_rapporter_for_actor(
            etab,
            prof,
            "prof",
            id,
            RapportFraude {
                rapport_ref: "pv/2".into(),
                empreinte: "c".repeat(64)
            }
        )
        .await
    ));

    // Contresignature : pas le déclarant ; une fois par personne ; le refus est mentionné.
    assert!(conflit(
        ent.examens_fraude_signer_for_actor(
            etab,
            prof,
            "prof",
            id,
            SignaturePv {
                refus: false,
                observation: None
            }
        )
        .await
    ));
    ent.examens_fraude_signer_for_actor(
        etab,
        adm,
        "administratif",
        id,
        SignaturePv {
            refus: true,
            observation: Some("Je n'ai pas vu la scène".into()),
        },
    )
    .await
    .unwrap();
    assert!(conflit(
        ent.examens_fraude_signer_for_actor(
            etab,
            adm,
            "administratif",
            id,
            SignaturePv {
                refus: false,
                observation: None
            }
        )
        .await
    ));
    let d = ent
        .examens_fraude_for_actor(etab, adm, "administratif", id)
        .await
        .unwrap();
    assert!(d.signatures.len() == 1 && d.signatures[0].refus);

    // Suites : direction seule, décision connue (aucune « sanction » n'existe), motif obligatoire.
    assert!(interdit(
        ent.examens_fraude_decider_for_actor(etab, adm, "administratif", id, dec("maintien"))
            .await
    ));
    assert!(
        refus(
            ent.examens_fraude_decider_for_actor(etab, dir, "direction", id, dec("sanction"))
                .await
        ),
        "aucune sanction proposable"
    );
    assert!(refus(
        ent.examens_fraude_decider_for_actor(
            etab,
            dir,
            "direction",
            id,
            DecisionFraude {
                decision: "maintien".into(),
                motif: " ".into()
            }
        )
        .await
    ));
    assert!(interdit(
        ent.examens_fraude_transmission_declarer_for_actor(etab, adm, "administratif", id)
            .await
    ));
    ent.examens_fraude_transmission_declarer_for_actor(etab, dir, "direction", id)
        .await
        .unwrap();
    assert!(conflit(
        ent.examens_fraude_transmission_declarer_for_actor(etab, dir, "direction", id)
            .await
    ));
    ent.examens_fraude_decider_for_actor(
        etab,
        dir,
        "direction",
        id,
        dec("procedure_disciplinaire"),
    )
    .await
    .unwrap();
    assert!(
        conflit(
            ent.examens_fraude_decider_for_actor(etab, dir, "direction", id, dec("maintien"))
                .await
        ),
        "dossier clos définitif"
    );
    assert!(
        conflit(
            ent.examens_fraude_signer_for_actor(
                etab,
                cpe,
                "cpe",
                id,
                SignaturePv {
                    refus: false,
                    observation: None
                }
            )
            .await
        ) || interdit(
            ent.examens_fraude_signer_for_actor(
                etab,
                cpe,
                "cpe",
                id,
                SignaturePv {
                    refus: false,
                    observation: None
                }
            )
            .await
        )
    );
    let d = ent
        .examens_fraude_for_actor(etab, adm, "administratif", id)
        .await
        .unwrap();
    assert!(
        d.fraude.etat == "clos"
            && !d.fraude.note_suspendue
            && d.fraude.decision.as_deref() == Some("procedure_disciplinaire")
    );
    // Garde SQL : les faits ne se réécrivent pas, rien ne se supprime.
    assert!(
        sqlx::query("UPDATE ent_exa_fraude SET constat = 'autre' WHERE id = $1")
            .bind(id)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(sqlx::query("DELETE FROM ent_exa_fraude WHERE id = $1")
        .bind(id)
        .execute(pool)
        .await
        .is_err());
    assert!(sqlx::query("UPDATE ent_exa_fraude SET etat = 'rapporte', clos_le = NULL, decision = NULL, decision_motif = NULL, clos_par = NULL WHERE id = $1").bind(id).execute(pool).await.is_err());
}
