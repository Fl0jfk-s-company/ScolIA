//! Socle 37 orientation, lot OR9 : devenir des anciens élèves, consentements, indicateurs, éprouvé contre PostgreSQL.

use super::tests_sante_s3::{interdit, labo, refus};
use crate::orientation_or9::DeclarationDevenir;
use crate::service::{EntDbError, RefusMetier};
use uuid::Uuid;

fn conflit<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Refus(RefusMetier::Conflit, _)))
}

fn decl(eleve: Option<Uuid>, s: &str) -> DeclarationDevenir {
    DeclarationDevenir {
        eleve_id: eleve,
        situation: s.into(),
        formation: Some("BTS Comptabilité".into()),
        uai: Some("0141234A".into()),
    }
}

#[tokio::test]
async fn or9_devenir_consentements_indicateurs() {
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
    let pool = ent.pool_verif();
    ent.referentiel_annee_courante_assuree(etab).await.unwrap();
    const ELV: &str = "eleve";

    // ── Un élève neuf, mineur, rattaché à la famille de Léa : saisie du secrétariat.
    let nv = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, date_naissance, created_at, updated_at) VALUES ($1, $2, 'Devenir', 'Or9', 'actif', (now() - interval '16 years')::date, now(), now())")
        .bind(nv).bind(etab).execute(pool).await.unwrap();
    ent.link_parent(crate::foyer_repo::CreateLien {
        etablissement_id: etab,
        eleve_id: nv,
        user_id: par,
        foyer_id: None,
        lien: "mere".into(),
        peut_voir_notes: true,
        peut_voir_vs: true,
        peut_justifier_absence: true,
        peut_autoriser_sorties: true,
        est_payeur: false,
        part_paiement: None,
    })
    .await
    .unwrap();
    assert!(interdit(
        ent.orientation_devenir_declarer_for_actor(etab, cpe, "cpe", decl(Some(nv), "lycee"))
            .await
    ));
    assert!(interdit(
        ent.orientation_devenir_declarer_for_actor(etab, par, "parent", decl(Some(nv), "lycee"))
            .await
    ));
    assert!(refus(
        ent.orientation_devenir_declarer_for_actor(
            etab,
            adm,
            "administratif",
            decl(Some(nv), "astronaute")
        )
        .await
    ));
    assert!(refus(
        ent.orientation_devenir_declarer_for_actor(
            etab,
            adm,
            "administratif",
            DeclarationDevenir {
                uai: Some("123".into()),
                ..decl(Some(nv), "lycee")
            }
        )
        .await
    ));
    assert!(ent
        .orientation_devenir_declarer_for_actor(
            etab,
            adm,
            "administratif",
            decl(Some(Uuid::new_v4()), "lycee")
        )
        .await
        .is_err());
    ent.orientation_devenir_declarer_for_actor(
        etab,
        adm,
        "administratif",
        decl(Some(nv), "apprentissage"),
    )
    .await
    .unwrap();
    ent.orientation_devenir_declarer_for_actor(etab, adm, "administratif", decl(Some(nv), "lycee"))
        .await
        .unwrap();
    let v = ent
        .orientation_devenir_for_actor(etab, par, "parent", Some(nv))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (v.situation.as_str(), v.source.as_str(), v.efface),
        ("lycee", "secretariat", false)
    );
    assert!(ent
        .orientation_devenir_for_actor(etab, adm, "administratif", Some(nv))
        .await
        .unwrap()
        .is_some());

    // ── Déduction automatique : rejouable, sans toucher une situation connue.
    assert!(interdit(
        ent.orientation_devenir_deduire_for_actor(etab, cpe, "cpe")
            .await
    ));
    ent.orientation_devenir_deduire_for_actor(etab, adm, "administratif")
        .await
        .unwrap();
    let encore = ent
        .orientation_devenir_deduire_for_actor(etab, adm, "administratif")
        .await
        .unwrap();
    assert_eq!(
        (encore.depuis_affectation, encore.depuis_admission),
        (0, 0),
        "rejouable sans doublon"
    );
    assert_eq!(
        ent.orientation_devenir_for_actor(etab, adm, "administratif", Some(nv))
            .await
            .unwrap()
            .unwrap()
            .source,
        "secretariat"
    );

    // ── L'ancien élève : déclaration, consentements, effacement.
    if let Some(el) = cast.eleves.iter().find(|e| e.compte.is_some()) {
        let compte = el.compte.as_ref().unwrap().user_id;
        assert!(interdit(
            ent.orientation_consentement_donner_for_actor(
                etab,
                adm,
                "administratif",
                "recontact_intervention".into()
            )
            .await
        ));
        assert!(refus(
            ent.orientation_consentement_donner_for_actor(etab, compte, ELV, "newsletter".into())
                .await
        ));
        ent.orientation_consentement_donner_for_actor(
            etab,
            compte,
            ELV,
            "recontact_intervention".into(),
        )
        .await
        .unwrap();
        ent.orientation_consentement_donner_for_actor(
            etab,
            compte,
            ELV,
            "recontact_intervention".into(),
        )
        .await
        .unwrap();
        assert_eq!(
            ent.orientation_consentements_for_actor(etab, compte, ELV)
                .await
                .unwrap()
                .iter()
                .filter(|c| c.nature == "recontact_intervention")
                .count(),
            1
        );
        assert!(interdit(
            ent.orientation_anciens_consentants_for_actor(
                etab,
                cpe,
                "cpe",
                "recontact_intervention".into()
            )
            .await
        ));
        assert!(ent
            .orientation_anciens_consentants_for_actor(
                etab,
                adm,
                "administratif",
                "recontact_intervention".into()
            )
            .await
            .unwrap()
            .iter()
            .any(|a| a.eleve_id == el.id));
        ent.orientation_consentement_retirer_for_actor(
            etab,
            compte,
            ELV,
            "recontact_intervention".into(),
        )
        .await
        .unwrap();
        assert!(!ent
            .orientation_anciens_consentants_for_actor(
                etab,
                adm,
                "administratif",
                "recontact_intervention".into()
            )
            .await
            .unwrap()
            .iter()
            .any(|a| a.eleve_id == el.id));
        assert!(ent
            .orientation_consentement_retirer_for_actor(
                etab,
                compte,
                ELV,
                "recontact_intervention".into()
            )
            .await
            .is_err());

        let efface = ent
            .orientation_devenir_for_actor(etab, compte, ELV, None)
            .await
            .unwrap()
            .is_some_and(|v| v.efface);
        if !efface {
            assert!(interdit(
                ent.orientation_devenir_effacer_for_actor(etab, adm, "administratif")
                    .await
            ));
            ent.orientation_devenir_declarer_for_actor(etab, compte, ELV, decl(None, "emploi"))
                .await
                .unwrap();
            let v = ent
                .orientation_devenir_for_actor(etab, compte, ELV, None)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(
                (v.situation.as_str(), v.source.as_str()),
                ("emploi", "declaration")
            );
            ent.orientation_devenir_effacer_for_actor(etab, compte, ELV)
                .await
                .unwrap();
            let v = ent
                .orientation_devenir_for_actor(etab, compte, ELV, None)
                .await
                .unwrap()
                .unwrap();
            assert!(
                v.efface && v.situation == "inconnue" && v.formation.is_none() && v.uai.is_none()
            );
            assert!(
                conflit(
                    ent.orientation_devenir_declarer_for_actor(
                        etab,
                        compte,
                        ELV,
                        decl(None, "emploi")
                    )
                    .await
                ),
                "un effacement est définitif"
            );
            assert!(conflit(
                ent.orientation_devenir_declarer_for_actor(
                    etab,
                    adm,
                    "administratif",
                    decl(Some(el.id), "emploi")
                )
                .await
            ));
        }
    }

    // ── Indicateurs : direction seule ; petits effectifs masqués.
    assert!(interdit(
        ent.orientation_devenir_indicateurs_for_actor(etab, adm, "administratif")
            .await
    ));
    for i in ent
        .orientation_devenir_indicateurs_for_actor(etab, dir, "direction")
        .await
        .unwrap()
    {
        assert!(
            i.effectif.is_none_or(|n| n >= 5),
            "effectif inférieur à 5 jamais rendu : {}",
            i.situation
        );
    }
}
