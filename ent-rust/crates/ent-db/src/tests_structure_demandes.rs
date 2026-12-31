//! STR-100 : demandes de changement d'enseignement ou de classe (dépôt, avis, décision, droits).

use super::*;
use ent_types::structure_demandes::*;

async fn lier_parent(ent: &PgEnt, etab: Uuid, eleve: Uuid, parent: Uuid) {
    sqlx::query(
        "INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, user_id, lien, autorite_parentale)
         VALUES ($1,$2,$3,$4,'mere',true)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(eleve)
    .bind(parent)
    .execute(ent.pool())
    .await
    .unwrap();
}

fn saisie(eleve: Uuid, ajout: Option<Uuid>, retrait: Option<Uuid>) -> DemandeStructureSaisie {
    DemandeStructureSaisie {
        eleve_id: eleve,
        nature: "enseignement".into(),
        offre_ajout_id: ajout,
        offre_retrait_id: retrait,
        motif: "Changement de projet".into(),
    }
}

fn accepter() -> DemandeStructureDecisionSaisie {
    DemandeStructureDecisionSaisie {
        decision: "accepter".into(),
        motif: None,
        effet: None,
    }
}

#[tokio::test]
async fn demande_de_changement_deposee_par_la_famille_puis_appliquee_par_la_direction() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = etab_neuf(&ent).await;
    let gest = acteur_de(m.etab, &cast.administratif);
    let parent = acteur_de(m.etab, &cast.parent_lea);
    let ancienne = offre_creer(
        &ent,
        &gest,
        saisie_offre(m.annee, "LATIN", "option_facultative"),
    )
    .await;
    let nouvelle = offre_creer(
        &ent,
        &gest,
        saisie_offre(m.annee, "THEATRE", "option_facultative"),
    )
    .await;
    let ada = eleve(&ent, m.etab, "Ada").await;
    ent.structure_enseignements_modifier(&gest, ada, m.annee, ajouts(&[ancienne]))
        .await
        .unwrap();
    // Sans autorité parentale sur l'élève : introuvable.
    let refus = ent
        .demande_structure_deposer(&parent, saisie(ada, Some(nouvelle), Some(ancienne)))
        .await;
    assert!(est_domaine(&refus, DomainError::NotFound), "{refus:?}");
    lier_parent(&ent, m.etab, ada, parent.user_id).await;

    let ctx = ent.demande_structure_contexte(&parent, ada).await.unwrap();
    assert_eq!(ctx.suivis.len(), 1);
    assert!(
        ctx.offres.iter().any(|o| o.id == nouvelle) && !ctx.offres.iter().any(|o| o.id == ancienne)
    );

    let id = ent
        .demande_structure_deposer(&parent, saisie(ada, Some(nouvelle), Some(ancienne)))
        .await
        .unwrap();
    assert!(
        ent.demande_structure_deposer(&parent, saisie(ada, Some(nouvelle), None))
            .await
            .is_err(),
        "une seule en attente"
    );
    let vues = ent.demandes_structure(&parent, Some(ada)).await.unwrap();
    assert_eq!((vues.len(), vues[0].etat.as_str()), (1, "deposee"));
    // La famille ne décide pas ; un professeur étranger à l'élève ne voit rien.
    assert!(ent
        .demande_structure_decider(&parent, id, accepter())
        .await
        .is_err());
    let prof = acteur_de(m.etab, &cast.prof);
    assert!(ent
        .demandes_structure(&prof, None)
        .await
        .unwrap()
        .is_empty());
    let avis = DemandeStructureAvisSaisie {
        avis: "favorable".into(),
        texte: None,
    };
    assert!(ent
        .demande_structure_avis(&prof, id, avis.clone())
        .await
        .is_err());
    ent.demande_structure_avis(&gest, id, avis).await.unwrap();

    let r = ent
        .demande_structure_decider(&gest, id, accepter())
        .await
        .unwrap();
    assert!(r.decidee, "{r:?}");
    let vues = ent.demandes_structure(&gest, None).await.unwrap();
    assert_eq!(
        (vues[0].etat.as_str(), vues[0].avis.as_deref()),
        ("acceptee", Some("favorable"))
    );
    let suivis = ent
        .demande_structure_contexte(&gest, ada)
        .await
        .unwrap()
        .suivis;
    assert_eq!(
        suivis.iter().map(|o| o.id).collect::<Vec<_>>(),
        vec![nouvelle]
    );
    assert!(
        ent.demande_structure_decider(&gest, id, accepter())
            .await
            .is_err(),
        "déjà décidée"
    );

    // Changement de classe : refus motivé obligatoire, puis retrait impossible.
    let mut classe = saisie(ada, None, None);
    classe.nature = "classe".into();
    let id = ent
        .demande_structure_deposer(&parent, classe)
        .await
        .unwrap();
    let mut refuser = accepter();
    refuser.decision = "refuser".into();
    assert!(
        ent.demande_structure_decider(&gest, id, refuser.clone())
            .await
            .is_err(),
        "motif exigé"
    );
    refuser.motif = Some("Classe complète".into());
    ent.demande_structure_decider(&gest, id, refuser)
        .await
        .unwrap();
    assert!(ent.demande_structure_retirer(&parent, id).await.is_err());

    // Un élève mineur ne dépose pas lui-même.
    let eleve_compte = Acteur {
        etablissement_id: m.etab,
        user_id: Uuid::new_v4(),
        role: "eleve",
    };
    assert!(ent
        .demande_structure_contexte(&eleve_compte, ada)
        .await
        .is_err());
}
