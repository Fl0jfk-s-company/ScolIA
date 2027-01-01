//! STR-100 : demandes de changement d'enseignement ou de classe (dépôt, avis, décision, droits).

use super::*;
use ent_types::structure_demandes::*;
use crate::structure_composition::ChangementClasseSaisie;

fn changement(eleve_id: Uuid, classe_id: Uuid, apercu: bool) -> ChangementClasseSaisie {
    ChangementClasseSaisie { eleve_id, classe_id, date_effet: None, apercu, entrer_dans: Vec::new() }
}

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
        classe_id: None,
        apercu: false,
        entrer_dans: Vec::new(),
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

    // Changement de classe accepté : la classe est obligatoire, l'aperçu n'écrit rien, la confirmation applique.
    let classes = [Uuid::new_v4(), Uuid::new_v4()];
    for (c, code) in classes.iter().zip(["5A", "5B"]) {
        sqlx::query("INSERT INTO ent_classe (id, etablissement_id, annee_id, code, libelle) VALUES ($1,$2,$3,$4,$4)")
            .bind(c)
            .bind(m.etab)
            .bind(m.annee)
            .bind(code)
            .execute(ent.pool())
            .await
            .unwrap();
    }
    let bob = ent
        .create_eleve(CreateEleve {
            etablissement_id: m.etab,
            nom: "Bob".into(),
            prenom: "S5".into(),
            ine: None,
            sexe: None,
            date_naissance: None,
            numero_badge: None,
            redoublant: false,
            classe: None,
            regime: None,
            mef: None,
            site: None,
            date_entree: Some(aujourdhui() - Duration::days(55)),
            date_sortie: None,
            motif_sortie: None,
            actor_user_id: None,
        })
        .await
        .unwrap()
        .id;
    ent.structure_eleve_classe_changer(&gest, changement(bob, classes[0], false))
        .await
        .unwrap();
    lier_parent(&ent, m.etab, bob, parent.user_id).await;
    let mut demande = saisie(bob, None, None);
    demande.nature = "classe".into();
    let id = ent.demande_structure_deposer(&parent, demande).await.unwrap();
    assert!(
        ent.demande_structure_decider(&gest, id, accepter()).await.is_err(),
        "classe d'arrivée exigée"
    );
    let mut oui = accepter();
    oui.classe_id = Some(classes[1]);
    oui.apercu = true;
    let vu = ent.demande_structure_decider(&gest, id, oui.clone()).await.unwrap();
    let apercu = vu.apercu.expect("aperçu");
    assert!(!vu.decidee);
    assert_eq!((apercu.classe_avant.as_deref(), apercu.classe_apres.as_str()), (Some("5A"), "5B"));
    assert_eq!(ent.demandes_structure(&parent, Some(bob)).await.unwrap()[0].etat, "deposee");
    oui.apercu = false;
    assert!(ent.demande_structure_decider(&gest, id, oui).await.unwrap().decidee);
    assert!(
        ent.structure_eleve_classe_changer(&gest, changement(bob, classes[1], true)).await.is_err(),
        "déjà dans la classe"
    );

    // Une offre réservée à un autre niveau n'est pas proposée à l'élève.
    let niveaux = [Uuid::new_v4(), Uuid::new_v4()];
    for (n, code) in niveaux.iter().zip(["NIV5", "NIV1"]) {
        sqlx::query("INSERT INTO ent_niveau (id, etablissement_id, code, libelle) VALUES ($1,$2,$3,$3)")
            .bind(n)
            .bind(m.etab)
            .bind(code)
            .execute(ent.pool())
            .await
            .unwrap();
    }
    sqlx::query("UPDATE ent_classe SET niveau_id = $2 WHERE id = $1")
        .bind(classes[1])
        .bind(niveaux[0])
        .execute(ent.pool())
        .await
        .unwrap();
    let mut ids = Vec::new();
    for (code, niveau) in [("LCA5", niveaux[0]), ("NSI1", niveaux[1])] {
        let mut o = saisie_offre(m.annee, code, "option_facultative");
        o.niveau_ids = vec![niveau];
        ids.push(offre_creer(&ent, &gest, o).await);
    }
    let offres = ent.demande_structure_contexte(&parent, bob).await.unwrap().offres;
    assert!(offres.iter().any(|o| o.id == ids[0]));
    assert!(!offres.iter().any(|o| o.id == ids[1]), "niveau de première");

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
