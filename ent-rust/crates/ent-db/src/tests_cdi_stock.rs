//! Socle 45, lot BIB5 (première tranche) : import, récolement, désherbage, inventaire. Tests contre la base locale
//! (feature `labo`). Sans `ENT_DATABASE_URL`, scénario ignoré.

use super::*;
use crate::cdi::*;
use crate::tests_cdi_lieu::est_refus;
use crate::tests_evaluations::labo;
use ent_types::cdi_stock::*;
use uuid::Uuid;

/// Import en aperçu puis réel, récolement (manquant, inconnu, clôture avec décision), droits, inventaire.
#[tokio::test]
async fn importer_recoler_et_inventorier() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, adm, dir, parent) = (cast.etablissement_id, cast.admin.user_id, cast.direction.user_id, cast.parent_lea.user_id);
    let loc = ent
        .cdi_localisation_poser_for_actor(
            etab,
            dir,
            "direction",
            PoserLocalisationCdi { id: None, libelle: format!("Rayon {}", Uuid::new_v4().simple()), site_id: None, salle_id: None, actif: true },
        )
        .await
        .unwrap()
        .id;
    let marque = Uuid::new_v4().simple().to_string();
    let csv = format!("titre;auteur;isbn;nature;nombre;cote\nAlpha {marque};Hugo {marque};;livre;2;R HUG\n;sans titre;;livre;1;\n");
    let demande = |apercu| ImportCatalogueCdi { csv: csv.clone(), localisation_id: loc, apercu };
    assert!(matches!(ent.cdi_importer_for_actor(etab, parent, "parent", demande(true)).await, Err(EntDbError::Forbidden)));
    let apercu = ent.cdi_importer_for_actor(etab, adm, "admin", demande(true)).await.unwrap();
    assert_eq!((apercu.notices, apercu.exemplaires, apercu.erreurs.len()), (1, 2, 1));
    let fait = ent.cdi_importer_for_actor(etab, adm, "admin", demande(false)).await.unwrap();
    assert_eq!((fait.notices, fait.exemplaires, fait.erreurs.len()), (1, 2, 1), "{:?}", fait.erreurs);
    let redite = ent.cdi_importer_for_actor(etab, adm, "admin", demande(true)).await.unwrap();
    assert_eq!((redite.notices, redite.erreurs.len()), (0, 2), "l'aperçu annonce le doublon");
    let sans_entete = ImportCatalogueCdi { csv: format!("Gamma {marque};;;livre;1;\nDelta {marque};;;livre;1;"), localisation_id: loc, apercu: true };
    assert!(ent.cdi_importer_for_actor(etab, adm, "admin", sans_entete).await.is_err(), "sans en-tête, la première ligne serait perdue");
    let encore = ent.cdi_importer_for_actor(etab, adm, "admin", demande(false)).await.unwrap();
    assert_eq!(encore.notices, 0, "un doublon n'est jamais forcé");

    let codes: Vec<String> = sqlx::query_scalar("SELECT code_barres FROM ent_exemplaire WHERE etablissement_id = $1 AND localisation_id = $2 ORDER BY code_barres")
        .bind(etab)
        .bind(loc)
        .fetch_all(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(codes.len(), 2);
    let r = ent
        .cdi_recolement_ouvrir_for_actor(etab, adm, "admin", NouveauRecolementCdi { libelle: "Rayon".into(), localisation_id: Some(loc) })
        .await
        .unwrap();
    ent.cdi_recolement_scanner_for_actor(etab, adm, "admin", r.id, &codes[0]).await.unwrap();
    ent.cdi_recolement_scanner_for_actor(etab, adm, "admin", r.id, &codes[0]).await.unwrap();
    let apres = ent.cdi_recolement_scanner_for_actor(etab, adm, "admin", r.id, "INCONNU-1").await.unwrap();
    assert_eq!(apres.scannes, 2);
    let b = ent.cdi_recolement_bilan_for_actor(etab, adm, "admin", r.id).await.unwrap();
    assert_eq!((b.attendus, b.manquants.len(), b.inconnus.len(), b.mal_ranges.len()), (2, 1, 1, 0));
    assert_eq!(b.manquants[0].code_barres, codes[1]);
    assert_eq!(b.manquants_total, 1);
    // Réservé entre-temps : le récolement ne le déclare pas perdu.
    let poser = |statut: &'static str| sqlx::query("UPDATE ent_exemplaire SET statut = $3 WHERE etablissement_id = $1 AND id = $2").bind(etab).bind(b.manquants[0].exemplaire_id).bind(statut);
    poser("reserve").execute(ent.pool_verif()).await.unwrap();
    let perdus = || CloreRecolementCdi { perdus: vec![b.manquants[0].exemplaire_id] };
    assert!(est_refus(&ent.cdi_recolement_clore_for_actor(etab, adm, "admin", r.id, perdus()).await, RefusMetier::Conflit));
    poser("disponible").execute(ent.pool_verif()).await.unwrap();
    ent.cdi_recolement_clore_for_actor(etab, adm, "admin", r.id, CloreRecolementCdi { perdus: vec![b.manquants[0].exemplaire_id] })
        .await
        .unwrap();
    assert!(ent.cdi_recolement_scanner_for_actor(etab, adm, "admin", r.id, &codes[1]).await.is_err(), "campagne close");
    let statut: String = sqlx::query_scalar("SELECT statut FROM ent_exemplaire WHERE etablissement_id = $1 AND code_barres = $2")
        .bind(etab)
        .bind(&codes[1])
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(statut, "perdu");

    // Une campagne close ne bouge plus quand le fonds s'agrandit.
    let ajout = format!("titre;auteur;isbn;nature;nombre;cote\nBeta {marque};;;livre;1;\n");
    ent.cdi_importer_for_actor(etab, adm, "admin", ImportCatalogueCdi { csv: ajout, localisation_id: loc, apercu: false }).await.unwrap();
    let relu = ent.cdi_recolement_bilan_for_actor(etab, adm, "admin", r.id).await.unwrap();
    assert!(relu.manquants.is_empty(), "le manquant a été tranché, le nouveau n'en est pas un");
    assert!(ent.cdi_desherbage_for_actor(etab, adm, "admin", 5).await.unwrap().iter().all(|p| !codes.contains(&p.code_barres)), "acquis aujourd'hui");
    let annee = chrono::Datelike::year(&domain_eleve::horloge::jour_paris());
    let registre = ent.cdi_inventaire_csv_for_actor(etab, adm, "admin", annee).await.unwrap();
    assert!(registre.contains(&codes[0]) && registre.contains("entree"));
    assert!(matches!(ent.cdi_inventaire_csv_for_actor(etab, parent, "parent", annee).await, Err(EntDbError::Forbidden)));
}
