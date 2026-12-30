//! Socle 9, suite : tableau de bord, comparaison de lots, disparus, effectifs et registre, dossier de transfert,
//! acceptation en bloc, révocation des abonnements de calendrier.

use crate::ref_commun::Acteur;
use crate::tests_inscriptions::labo;
use crate::EntDbError;
use ent_auth::Role;
use ent_types::echanges_suivi::*;
use ent_types::inscriptions::ImportBody;
use uuid::Uuid;

fn fichier(nom: &str, lignes: &[String]) -> ImportBody {
    ImportBody {
        nom_fichier: nom.into(),
        contenu: format!("nom;prenom;date_naissance;sexe\n{}\n", lignes.join("\n")),
        tous_responsables_legaux: false,
    }
}

#[tokio::test]
async fn comparer_deux_lots_disparus_et_tableau_de_bord() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (a, ar) = (c.administratif.user_id, Role::Administratif.as_str());
    let (prof, pr) = (c.prof.user_id, Role::Prof.as_str());
    let s = Uuid::new_v4().simple().to_string()[..8].to_string();
    let l = |p: &str, sexe: &str| format!("Aaa{s};{p};12/03/2015;{sexe}");

    let premier = ent
        .previsualiser_import_for_actor(
            etab,
            a,
            ar,
            &fichier("un.csv", &[l("Ana", "F"), l("Bob", "M")]),
        )
        .await
        .unwrap();
    ent.appliquer_import_for_actor(etab, a, ar, premier.id)
        .await
        .unwrap();
    let second = ent
        .previsualiser_import_for_actor(
            etab,
            a,
            ar,
            &fichier(
                "deux.xml",
                &[
                    l("Ana", "M"),
                    l("Cid", "M"),
                    format!("Aaa{s};;02/02/2014;F"),
                ],
            ),
        )
        .await
        .unwrap();

    assert!(matches!(
        ent.imports_comparer_a(etab, prof, pr, premier.id, second.id)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(ent
        .imports_comparer_a(etab, a, ar, second.id, second.id)
        .await
        .is_err());
    let cmp = ent
        .imports_comparer_a(etab, a, ar, second.id, premier.id)
        .await
        .unwrap();
    assert_eq!(
        (cmp.ancien.as_str(), cmp.recent.as_str()),
        ("un.csv", "deux.xml")
    );
    assert!(cmp.ajoutes.iter().any(|x| x.ends_with("Cid")));
    assert!(cmp.retires.iter().any(|x| x.ends_with("Bob")));
    assert!(cmp
        .modifies
        .iter()
        .any(|m| m.champ == "sexe" && m.avant == "F" && m.apres == "M"));

    // Disparu : Bob n'est plus cité par le fichier complet. Un tableur ordinaire ne le dit pas.
    assert!(ent
        .imports_disparus_a(etab, a, ar, premier.id)
        .await
        .is_err());
    let disparus = ent
        .imports_disparus_a(etab, a, ar, second.id)
        .await
        .unwrap();
    let bob = disparus
        .iter()
        .find(|d| d.eleve == format!("Aaa{s} Bob"))
        .expect("Bob disparu");
    assert!(!disparus.iter().any(|d| d.eleve == format!("Aaa{s} Ana")));
    let decision = |d: &str, m: &str| DeciderDisparuBody {
        eleve_id: bob.eleve_id,
        decision: d.into(),
        motif: m.into(),
    };
    assert!(ent
        .imports_disparu_decider_a(etab, a, ar, second.id, &decision("parti", "motif"))
        .await
        .is_err());
    assert!(ent
        .imports_disparu_decider_a(etab, a, ar, second.id, &decision("maintenu", " "))
        .await
        .is_err());
    assert!(ent
        .imports_disparu_decider_a(
            etab,
            prof,
            pr,
            second.id,
            &decision("maintenu", "toujours là")
        )
        .await
        .is_err());
    ent.imports_disparu_decider_a(etab, a, ar, second.id, &decision("maintenu", "toujours là"))
        .await
        .unwrap();
    let troisieme = ent
        .previsualiser_import_for_actor(etab, a, ar, &fichier("trois.xml", &[l("Ana", "F")]))
        .await
        .unwrap();
    assert!(!ent
        .imports_disparus_a(etab, a, ar, troisieme.id)
        .await
        .unwrap()
        .iter()
        .any(|d| d.eleve_id == bob.eleve_id));

    // Tableau de bord : la ligne rejetée remonte en alerte ; un professeur n'y a pas accès.
    assert!(matches!(
        ent.echanges_tableau_a(etab, prof, pr).await,
        Err(EntDbError::Forbidden)
    ));
    let t = ent.echanges_tableau_a(etab, a, ar).await.unwrap();
    assert!((5..=50).contains(&t.seuil_volume_pct));
    assert!(t.alertes.iter().any(|x| x.message.contains("rejetée")));
    assert!(t.flux.iter().any(|f| f.sens == "entrant" && f.rejets >= 1));

    // Le bloc refuse conflits et corrections locales.
    let bloc = DeciderBlocBody {
        champ: "sexe".into(),
        classe: "conflit".into(),
        reprendre: true,
    };
    assert!(ent
        .imports_ecarts_decider_bloc_a(etab, a, ar, second.id, &bloc)
        .await
        .is_err());
    let ecarts = ent.imports_ecarts_a(etab, a, ar, second.id).await.unwrap();
    if let Some(e) = ecarts
        .iter()
        .find(|e| e.champ == "sexe" && e.classe != "conflit" && e.classe != "correction_locale")
    {
        let bloc = DeciderBlocBody {
            champ: "sexe".into(),
            classe: e.classe.clone(),
            reprendre: false,
        };
        let r = ent
            .imports_ecarts_decider_bloc_a(etab, a, ar, second.id, &bloc)
            .await
            .unwrap();
        assert!(r.traites >= 1 && r.refus.is_empty(), "{r:?}");
    }
    for lot in [second.id, troisieme.id] {
        ent.annuler_import_for_actor(etab, a, ar, lot)
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn effectifs_registre_transfert_et_abonnements() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (a, ar) = (c.administratif.user_id, Role::Administratif.as_str());
    let (dir, dr) = (c.direction.user_id, Role::Direction.as_str());
    let (prof, pr) = (c.prof.user_id, Role::Prof.as_str());
    let parent = c.parent_lea.user_id;
    let jour = domain_eleve::horloge::jour_paris();

    assert!(matches!(
        ent.exports_effectifs_a(etab, prof, pr, jour).await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.exports_registre_eleves_a(etab, prof, pr).await,
        Err(EntDbError::Forbidden)
    ));
    assert!(ent
        .exports_effectifs_a(etab, a, ar, jour + chrono::Duration::days(30))
        .await
        .is_err());
    let e = String::from_utf8(ent.exports_effectifs_a(etab, a, ar, jour).await.unwrap()).unwrap();
    assert!(e.contains("niveau;classe;sexe;regime;effectif"));
    let r = String::from_utf8(ent.exports_registre_eleves_a(etab, a, ar).await.unwrap()).unwrap();
    assert!(r.contains("nom;prenom;date_naissance;date_entree"));
    assert!(!r.contains("\"deces\""));

    assert!(ent
        .exports_dossier_transfert_a(dr, etab, dir, c.eleve_lea_id, " ")
        .await
        .is_err());
    assert!(ent
        .exports_dossier_transfert_a(pr, etab, prof, c.eleve_lea_id, "Collège B")
        .await
        .is_err());
    let doc = ent
        .exports_dossier_transfert_a(dr, etab, dir, c.eleve_lea_id, "Collège Sainte-Anne")
        .await
        .unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&doc).unwrap();
    assert_eq!(doc["format"], "scolia.transfert.eleve");
    assert_eq!(doc["destination"], "Collège Sainte-Anne");
    assert!(doc.get("coordonnees").is_none() && doc.get("sante").is_none());
    let registre = ent.exports_registre_a(etab, a, ar).await.unwrap();
    for t in ["effectifs", "registre_eleves", "transfert"] {
        assert!(
            registre.iter().any(|x| x.type_export == t),
            "{t} au registre"
        );
    }

    // Abonnements : la direction coupe tous les flux d'une personne.
    let moi = Acteur {
        etablissement_id: etab,
        user_id: parent,
        role: "parent",
    };
    ent.agenda_abonnement_creer(&moi).await.unwrap();
    assert!(matches!(
        ent.abonnements_personnes_a(etab, ar).await,
        Err(EntDbError::Forbidden)
    ));
    assert!(ent
        .abonnements_personnes_a(etab, dr)
        .await
        .unwrap()
        .iter()
        .any(|p| p.user_id == parent && p.agenda >= 1));
    assert!(matches!(
        ent.abonnements_revoquer_personne_a(etab, prof, pr, parent)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(
        ent.abonnements_revoquer_personne_a(etab, dir, dr, parent)
            .await
            .unwrap()
            >= 1
    );
    assert!(ent.agenda_abonnements(&moi).await.unwrap().is_empty());
    assert!(ent
        .abonnements_revoquer_personne_a(etab, dir, dr, parent)
        .await
        .is_err());
}
