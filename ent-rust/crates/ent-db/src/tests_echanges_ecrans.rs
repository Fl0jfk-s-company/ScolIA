//! Imports et exports à l'écran : historique, contrôle avant export, registre, annuaire OneRoster, droits.

use crate::tests_inscriptions::labo;
use crate::EntDbError;
use ent_auth::Role;
use ent_types::inscriptions::ImportBody;
use uuid::Uuid;

#[tokio::test]
async fn historique_controle_registre_et_annuaire() {
    let Some((ent, c)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = c.etablissement_id;
    let (a, ar) = (c.administratif.user_id, Role::Administratif.as_str());
    let prof = (c.prof.user_id, Role::Prof.as_str());

    // Aucun de ces écrans n'est ouvert à un professeur.
    assert!(matches!(ent.imports_historique_a(etab, prof.0, prof.1).await, Err(EntDbError::Forbidden)));
    assert!(matches!(ent.exports_precontrole_a(etab, prof.0, prof.1, None).await, Err(EntDbError::Forbidden)));
    assert!(matches!(ent.exports_registre_a(etab, prof.0, prof.1).await, Err(EntDbError::Forbidden)));
    assert!(matches!(ent.exports_oneroster_a(etab, prof.0, prof.1).await, Err(EntDbError::Forbidden)));

    let s = Uuid::new_v4().simple().to_string()[..6].to_string();
    let lot = ent
        .previsualiser_import_for_actor(
            etab,
            a,
            ar,
            &ImportBody {
                tous_responsables_legaux: false,
                nom_fichier: format!("histo{s}.csv"),
                contenu: format!("nom;prenom;date_naissance;sexe\nHisto{s};Ana;01/04/2014;F\n;;;\nSansNom;;02/02/2014;F\n"),
            },
        )
        .await
        .unwrap();
    let histo = ent.imports_historique_a(etab, a, ar).await.unwrap();
    let h = histo.iter().find(|h| h.id == lot.id).unwrap();
    assert_eq!((h.statut.as_str(), h.nb_lignes, h.nb_creees), ("previsualise", i64::from(lot.nb_lignes), 0));
    assert_eq!(h.nb_rejets, i64::from(lot.nb_rejets));
    ent.appliquer_import_for_actor(etab, a, ar, lot.id).await.unwrap();

    // L'élève importé n'a pas d'INE : le contrôle le signale.
    let pc = ent.exports_precontrole_a(etab, a, ar, None).await.unwrap();
    assert!(pc.sans_ine >= 1);
    assert!(pc.nb_eleves >= pc.sans_ine);
    assert!(pc.incomplets.iter().any(|e| e.nom == format!("Histo{s}") && e.manques.contains(&"INE".to_string())) || pc.sans_ine > 50);

    let zip = ent.exports_oneroster_a(etab, a, ar).await.unwrap();
    assert!(zip.starts_with(b"PK\x03\x04"));
    let texte = String::from_utf8_lossy(&zip);
    assert!(texte.contains("manifest.csv") && texte.contains(&format!("Histo{s}")));
    let registre = ent.exports_registre_a(etab, a, ar).await.unwrap();
    assert!(registre.iter().any(|x| x.type_export == "oneroster" && x.nb_personnes.is_some_and(|n| n >= 1)));
}
