//! Socle 44, lot M4 (migration 4402) : import du tableur, inventaire par pointage, étiquettes.
//! Contre la base locale de test (feature `labo`). Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use crate::materiel_m1::EtatSaisie;
use crate::materiel_m4::{ImportSaisie, InventaireSaisie, PointageSaisie};
use crate::tests_voyages_v0d::cadre;
use ent_auth::Role;

const TABLEUR: &str = "Étiquette;Catégorie;Libellé;Numéro de série;Lieu\n\
    TAB-1;Informatique;Tablette;SN1;Salle info\n\
    TAB-2;Informatique;Tablette;SN2;Salle info\n\
    LIV-1;Manuels;Maths 4e;;CDI\n";

#[tokio::test]
async fn import_tout_ou_rien_puis_etiquettes() {
    let Some(c) = cadre().await else { return };
    let dir = c.a(c.dir, Role::Direction);
    let prof = c.a(c.prof, Role::Prof);
    let saisie = |contenu: &str, appliquer| ImportSaisie {
        contenu: contenu.into(),
        appliquer,
    };

    // Seul un gestionnaire importe.
    assert!(c
        .ent
        .materiel_import(&prof, saisie(TABLEUR, false))
        .await
        .is_err());
    // Simulation : rapport sans rien écrire.
    let r = c
        .ent
        .materiel_import(&dir, saisie(TABLEUR, false))
        .await
        .unwrap();
    assert_eq!((r.lignes_lues, r.a_creer, r.crees), (3, 3, 0));
    assert!(c
        .ent
        .materiel_biens(&dir, None, None)
        .await
        .unwrap()
        .is_empty());
    // Une ligne en erreur : rien n'est créé, même en application.
    let mauvais = format!("{TABLEUR}VID-1;Hologramme;Projecteur;;\n");
    let r = c
        .ent
        .materiel_import(&dir, saisie(&mauvais, true))
        .await
        .unwrap();
    assert_eq!((r.erreurs.len(), r.crees), (1, 0));
    assert_eq!(r.erreurs[0].ligne, 5);
    assert!(c
        .ent
        .materiel_biens(&dir, None, None)
        .await
        .unwrap()
        .is_empty());
    // Application.
    let r = c
        .ent
        .materiel_import(&dir, saisie(TABLEUR, true))
        .await
        .unwrap();
    assert_eq!(r.crees, 3);
    assert_eq!(
        c.ent
            .materiel_biens(&dir, Some("manuel"), None)
            .await
            .unwrap()
            .len(),
        1
    );
    // Rejeu : les étiquettes présentes sont signalées, jamais écrasées ni doublées.
    let r = c
        .ent
        .materiel_import(&dir, saisie(TABLEUR, true))
        .await
        .unwrap();
    assert_eq!((r.a_creer, r.crees, r.deja_presents.len()), (0, 0, 3));
    assert_eq!(
        c.ent.materiel_biens(&dir, None, None).await.unwrap().len(),
        3
    );

    // Étiquettes : trois, filtrables ; une catégorie inconnue est refusée.
    let e = c.ent.materiel_etiquettes(&dir, None).await.unwrap();
    assert_eq!(e.len(), 3);
    assert_eq!(e[0].code, format!("MAT:{}", e[0].etiquette));
    assert_eq!(
        c.ent
            .materiel_etiquettes(&dir, Some("informatique"))
            .await
            .unwrap()
            .len(),
        2
    );
    assert!(c
        .ent
        .materiel_etiquettes(&dir, Some("voiture"))
        .await
        .is_err());
    assert!(c.ent.materiel_etiquettes(&prof, None).await.is_err());
}

#[tokio::test]
async fn inventaire_par_pointage_sans_disparition_silencieuse() {
    let Some(c) = cadre().await else { return };
    let dir = c.a(c.dir, Role::Direction);
    let prof = c.a(c.prof, Role::Prof);
    c.ent
        .materiel_import(
            &dir,
            ImportSaisie {
                contenu: TABLEUR.into(),
                appliquer: true,
            },
        )
        .await
        .unwrap();

    assert!(c
        .ent
        .materiel_inventaire_ouvrir(
            &prof,
            InventaireSaisie {
                libelle: "Fin 2026".into()
            }
        )
        .await
        .is_err());
    let inv = c
        .ent
        .materiel_inventaire_ouvrir(
            &dir,
            InventaireSaisie {
                libelle: "Fin 2026".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        (inv.statut.as_str(), inv.attendus, inv.pointes),
        ("ouvert", 3, 0)
    );
    // Un seul inventaire ouvert à la fois.
    assert!(c
        .ent
        .materiel_inventaire_ouvrir(
            &dir,
            InventaireSaisie {
                libelle: "Autre".into()
            }
        )
        .await
        .is_err());

    // Pointage par étiquette : inconnue = introuvable ; répété = sans effet.
    let p = |e: &str| PointageSaisie {
        etiquette: e.into(),
    };
    assert!(c
        .ent
        .materiel_pointer(&dir, inv.id, p("ZZZ"))
        .await
        .is_err());
    assert!(
        !c.ent
            .materiel_pointer(&dir, inv.id, p("TAB-1"))
            .await
            .unwrap()
            .deja
    );
    assert!(
        c.ent
            .materiel_pointer(&dir, inv.id, p("TAB-1"))
            .await
            .unwrap()
            .deja
    );
    c.ent
        .materiel_pointer(&dir, inv.id, p("LIV-1"))
        .await
        .unwrap();
    assert!(c
        .ent
        .materiel_pointer(&prof, inv.id, p("TAB-2"))
        .await
        .is_err());

    // Écarts : TAB-2 n'est pas retrouvée ; rien n'a changé d'état pour autant.
    let ecarts = c
        .ent
        .materiel_inventaire_ecarts(&dir, inv.id)
        .await
        .unwrap();
    assert_eq!(
        ecarts
            .iter()
            .map(|b| b.etiquette.as_str())
            .collect::<Vec<_>>(),
        ["TAB-2"]
    );
    let clos = c.ent.materiel_inventaire_clore(&dir, inv.id).await.unwrap();
    assert_eq!((clos.statut.as_str(), clos.pointes), ("clos", 2));
    assert_eq!(ecarts[0].etat, "en_service");
    // Clos : on ne pointe plus, on ne clôt pas deux fois.
    assert!(c
        .ent
        .materiel_pointer(&dir, inv.id, p("TAB-2"))
        .await
        .is_err());
    assert!(c.ent.materiel_inventaire_clore(&dir, inv.id).await.is_err());
    // Geste explicite : la perte est déclarée par le gestionnaire.
    let perdu = c
        .ent
        .materiel_bien_etat(
            &dir,
            ecarts[0].id,
            EtatSaisie {
                etat: "perdu".into(),
                version: ecarts[0].version,
            },
        )
        .await
        .unwrap();
    assert_eq!(perdu.etat, "perdu");
    // Un nouvel inventaire s'ouvre, et ne compte plus le bien perdu parmi les attendus.
    let inv2 = c
        .ent
        .materiel_inventaire_ouvrir(
            &dir,
            InventaireSaisie {
                libelle: "Rentrée 2027".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(inv2.attendus, 2);
    // Retrouvé : le pointer le signale à examiner.
    let r = c
        .ent
        .materiel_pointer(&dir, inv2.id, p("TAB-2"))
        .await
        .unwrap();
    assert!(r.a_examiner);
}
