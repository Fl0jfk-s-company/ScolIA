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
    assert!(matches!(
        ent.imports_historique_a(etab, prof.0, prof.1).await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.exports_precontrole_a(etab, prof.0, prof.1, None).await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.exports_registre_a(etab, prof.0, prof.1).await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.exports_oneroster_a(etab, prof.0, prof.1).await,
        Err(EntDbError::Forbidden)
    ));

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
    assert_eq!(
        (h.statut.as_str(), h.nb_lignes, h.nb_creees),
        ("previsualise", i64::from(lot.nb_lignes), 0)
    );
    assert_eq!(h.nb_rejets, i64::from(lot.nb_rejets));
    ent.appliquer_import_for_actor(etab, a, ar, lot.id)
        .await
        .unwrap();

    // L'élève importé n'a pas d'INE : le contrôle le signale.
    let pc = ent.exports_precontrole_a(etab, a, ar, None).await.unwrap();
    assert!(pc.sans_ine >= 1);
    assert!(pc.nb_eleves >= pc.sans_ine);
    assert!(
        pc.incomplets
            .iter()
            .any(|e| e.nom == format!("Histo{s}") && e.manques.contains(&"INE".to_string()))
            || pc.sans_ine > 50
    );

    let zip = ent.exports_oneroster_a(etab, a, ar).await.unwrap();
    assert!(zip.starts_with(b"PK\x03\x04"));
    let texte = String::from_utf8_lossy(&zip);
    assert!(texte.contains("manifest.csv") && texte.contains(&format!("Histo{s}")));
    let registre = ent.exports_registre_a(etab, a, ar).await.unwrap();
    assert!(registre
        .iter()
        .any(|x| x.type_export == "oneroster" && x.nb_personnes.is_some_and(|n| n >= 1)));
}

/// Un enseignant à identité restreinte ou au compte fermé n'apparaît pas dans l'annuaire.
#[tokio::test]
async fn annuaire_sans_enseignant_protege_ni_parti() {
    let Some((ent, c)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = c.etablissement_id;
    let (a, ar) = (c.administratif.user_id, Role::Administratif.as_str());
    let s = Uuid::new_v4().simple().to_string();
    let (prof, mail) = (Uuid::new_v4(), format!("annu{s}@ex.fr"));
    let sql = |q: &'static str| sqlx::query(q);
    sql("INSERT INTO ent_user (id, email, password_hash, display_name) VALUES ($1, $2, 'x', 'Lou Annuaire')")
        .bind(prof).bind(&mail).execute(ent.pool_verif()).await.unwrap();
    sql("INSERT INTO ent_membership (user_id, etablissement_id, role) VALUES ($1, $2, 'prof')")
        .bind(prof)
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let classe = crate::tests_agenda_ag0::classe_4b(&ent, etab).await;
    crate::tests_agenda_ag0::donner_service(&ent, etab, prof, classe).await;
    let present = |zip: Vec<u8>| String::from_utf8_lossy(&zip).contains(&mail);
    assert!(present(ent.exports_oneroster_a(etab, a, ar).await.unwrap()));

    sql("UPDATE ent_membership SET etat = 'ferme', etat_depuis = now() WHERE user_id = $1")
        .bind(prof)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(!present(
        ent.exports_oneroster_a(etab, a, ar).await.unwrap()
    ));
    sql("UPDATE ent_membership SET etat = 'ouvert' WHERE user_id = $1")
        .bind(prof)
        .execute(ent.pool_verif())
        .await
        .unwrap();

    // Le rattachement au compte a déjà créé la fiche de personne et la fiche d'agent.
    let n = sql(
        "UPDATE ent_agent a SET identite_restreinte = true FROM ent_personne p \
                  WHERE p.etablissement_id = a.etablissement_id AND p.id = a.personne_id \
                    AND p.etablissement_id = $1 AND p.user_id = $2",
    )
    .bind(etab)
    .bind(prof)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(n.rows_affected(), 1);
    assert!(!present(
        ent.exports_oneroster_a(etab, a, ar).await.unwrap()
    ));
}

#[tokio::test]
async fn annuler_un_lot_applique_garde_ceux_qui_ont_servi() {
    let Some((ent, c)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = c.etablissement_id;
    let (a, ar) = (c.administratif.user_id, Role::Administratif.as_str());
    let s = Uuid::new_v4().simple().to_string()[..6].to_string();
    let corps = ImportBody {
        tous_responsables_legaux: true,
        nom_fichier: format!("annul{s}.csv"),
        contenu: format!(
            "nom;prenom;date_naissance;sexe;ine;resp1_nom;resp1_prenom;resp1_email\n\
             Intact{s};Lia;01/04/2014;F;INE{s}A;Parent{s};Sam;sam{s}@ex.fr\n\
             Servi{s};Noa;02/05/2014;M;;;;\n\
             Protege{s};Max;03/06/2014;M;;Tuteur{s};Ana;ana{s}@ex.fr\n"
        ),
    };
    let lot = ent
        .previsualiser_import_for_actor(etab, a, ar, &corps)
        .await
        .unwrap();
    // Un lot non appliqué ne se défait pas.
    assert!(ent
        .annuler_import_applique_a(etab, a, ar, lot.id)
        .await
        .is_err());
    let lot = ent
        .appliquer_import_for_actor(etab, a, ar, lot.id)
        .await
        .unwrap();
    assert_eq!(lot.nb_creees, 3);
    // Un lien suspendu depuis l'import (mesure de protection) : la fiche a vécu, sans ligne au journal.
    let protege = lot
        .lignes
        .iter()
        .find(|l| l.eleve_nom.starts_with("Protege"))
        .unwrap()
        .eleve_id
        .unwrap();
    let liens = sqlx::query(
        "UPDATE ent_eleve_lien SET suspendu_le = now() + interval '1 minute', suspension_motif = 'ordonnance' \
          WHERE etablissement_id = $1 AND eleve_id = $2",
    )
    .bind(etab)
    .bind(protege)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(liens.rows_affected(), 1);
    let servi = lot
        .lignes
        .iter()
        .find(|l| l.eleve_nom.starts_with("Servi"))
        .unwrap()
        .eleve_id
        .unwrap();
    // La fiche a servi depuis : une entrée de journal postérieure.
    sqlx::query(
        "INSERT INTO ent_journal_modif (id, etablissement_id, eleve_id, domaine, action, libelle, payload, \
            visible_famille, actor_user_id, created_at) \
         VALUES ($1,$2,$3,'administratif','modification','Modifiée','{}',false,$4, now() + interval '1 minute')",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(servi)
    .bind(a)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    assert!(matches!(
        ent.annuler_import_applique_a(etab, c.prof.user_id, Role::Prof.as_str(), lot.id)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let bilan = ent
        .annuler_import_applique_a(etab, a, ar, lot.id)
        .await
        .unwrap();
    assert_eq!(bilan.annules, 1);
    assert_eq!(
        bilan.gardes,
        vec![format!("Servi{s} Noa"), format!("Protege{s} Max")]
    );
    let fermees: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM eleve_acces_famille_ferme f JOIN ent_eleve e ON e.id = f.eleve_id \
          WHERE f.etablissement_id = $1 AND e.nom = $2",
    )
    .bind(etab)
    .bind(format!("Intact{s}"))
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(fermees, 1, "l'espace famille de la fiche annulée est fermé");
    // Le même fichier redéposé recrée l'élève retiré et reconnaît l'élève gardé.
    let relu = ent
        .previsualiser_import_for_actor(etab, a, ar, &corps)
        .await
        .unwrap();
    assert_eq!(
        (relu.nb_a_creer, relu.nb_existantes, relu.nb_rejets),
        (1, 2, 0)
    );
    let relu = ent
        .appliquer_import_for_actor(etab, a, ar, relu.id)
        .await
        .unwrap();
    assert_eq!(relu.nb_creees, 1);
    // Un lot entièrement défait passe à « annulé » et ne se rejoue pas.
    let bilan = ent
        .annuler_import_applique_a(etab, a, ar, relu.id)
        .await
        .unwrap();
    assert_eq!((bilan.annules, bilan.gardes.len()), (1, 0));
    assert!(ent
        .annuler_import_applique_a(etab, a, ar, relu.id)
        .await
        .is_err());
}

#[tokio::test]
async fn les_ecarts_suivent_la_memoire_de_la_source() {
    let Some((ent, c)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = c.etablissement_id;
    let (a, ar) = (c.administratif.user_id, Role::Administratif.as_str());
    let s = Uuid::new_v4().simple().to_string();
    let corps = |sexe: &str| ImportBody {
        nom_fichier: "e.csv".into(),
        contenu: format!("nom;prenom;date_naissance;sexe\nMem{s};Noa;12/03/2015;{sexe}\n"),
        tous_responsables_legaux: false,
    };
    let lot = ent
        .previsualiser_import_for_actor(etab, a, ar, &corps("F"))
        .await
        .unwrap();
    ent.appliquer_import_for_actor(etab, a, ar, lot.id)
        .await
        .unwrap();
    // Même fichier : rien à signaler.
    let lot = ent
        .previsualiser_import_for_actor(etab, a, ar, &corps("F"))
        .await
        .unwrap();
    assert!(ent
        .imports_ecarts_a(etab, a, ar, lot.id)
        .await
        .unwrap()
        .is_empty());
    // Le tableur change : la fiche n'a pas bougé, c'est la source qui a changé.
    let lot = ent
        .previsualiser_import_for_actor(etab, a, ar, &corps("M"))
        .await
        .unwrap();
    let e = ent.imports_ecarts_a(etab, a, ar, lot.id).await.unwrap();
    assert_eq!((e.len(), e[0].classe.as_str()), (1, "source_modifiee"));
    assert!(matches!(
        ent.imports_ecarts_a(etab, c.prof.user_id, Role::Prof.as_str(), lot.id)
            .await,
        Err(EntDbError::Forbidden)
    ));
    // Une fois noté, le même fichier n'est plus « changé » : la fiche seule diffère encore.
    assert_eq!(
        ent.imports_ecarts_noter_a(etab, a, ar, lot.id)
            .await
            .unwrap(),
        1
    );
    let e = ent.imports_ecarts_a(etab, a, ar, lot.id).await.unwrap();
    assert_eq!((e.len(), e[0].classe.as_str()), (1, "correction_locale"));
}

/// X1, X2a, X2b, X2c : réception tracée, rapprochement mémorisé et défait, écart repris ou refusé, garde-fou de volume.
#[tokio::test]
async fn le_moteur_d_echanges_branche() {
    let Some((ent, c)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = c.etablissement_id;
    let (a, ar) = (c.administratif.user_id, Role::Administratif.as_str());
    let (dir, dr) = (c.direction.user_id, Role::Direction.as_str());
    let s = Uuid::new_v4().simple().to_string()[..10].to_string();
    let fichier = |lignes: Vec<String>| ImportBody {
        nom_fichier: "m.csv".into(),
        contenu: format!("nom;prenom;date_naissance;sexe\n{}\n", lignes.join("\n")),
        tous_responsables_legaux: false,
    };
    let lignes = |sexe: &str| {
        (0..30)
            .map(|i| format!("Vol{s};Eleve{i};12/03/2015;{sexe}"))
            .collect::<Vec<_>>()
    };
    let lot = ent
        .previsualiser_import_for_actor(etab, a, ar, &fichier(lignes("F")))
        .await
        .unwrap();
    let statut: String = sqlx::query_scalar("SELECT statut FROM ent_ech_lot WHERE id = $1")
        .bind(lot.id)
        .fetch_one(ent.pool())
        .await
        .unwrap();
    assert_eq!(statut, "previsualise");
    ent.appliquer_import_for_actor(etab, a, ar, lot.id)
        .await
        .unwrap();

    // Le même fichier est signalé ; chaque ligne est à confirmer par identité.
    let lot = ent
        .previsualiser_import_for_actor(etab, a, ar, &fichier(lignes("F")))
        .await
        .unwrap();
    assert!(lot
        .avertissements
        .iter()
        .any(|x| x.contains("déjà été déposé")));
    let r = ent
        .imports_rapprochements_a(etab, a, ar, lot.id)
        .await
        .unwrap();
    assert_eq!(r.len(), 30);
    assert!(ent
        .imports_rapprochements_a(etab, c.prof.user_id, "prof", lot.id)
        .await
        .is_err());
    ent.imports_rapprocher_a(etab, a, ar, r[0].ligne_id, true)
        .await
        .unwrap();
    ent.imports_rapprocher_a(etab, a, ar, r[1].ligne_id, false)
        .await
        .unwrap();
    assert_eq!(
        ent.imports_rapprochements_a(etab, a, ar, lot.id)
            .await
            .unwrap()
            .len(),
        28
    );
    assert_eq!(
        ent.lot_import_for_actor(etab, a, ar, lot.id)
            .await
            .unwrap()
            .nb_a_creer,
        1
    );
    let corr = ent.imports_correspondances_a(etab, a, ar).await.unwrap();
    let meme = corr
        .iter()
        .find(|k| k.eleve_id == r[0].eleve_id && k.meme)
        .expect("mémorisé");
    assert!(corr.iter().any(|k| k.eleve_id == r[1].eleve_id && !k.meme));
    ent.imports_oublier_correspondance_a(etab, a, ar, meme.id)
        .await
        .unwrap();
    assert_eq!(
        ent.imports_rapprochements_a(etab, a, ar, lot.id)
            .await
            .unwrap()
            .len(),
        29
    );
    ent.annuler_import_for_actor(etab, a, ar, lot.id)
        .await
        .unwrap();
    for k in ent.imports_correspondances_a(etab, a, ar).await.unwrap() {
        ent.imports_oublier_correspondance_a(etab, a, ar, k.id)
            .await
            .unwrap();
    }

    // Tout le sexe change : écarts repris ou refusés un à un, et le lot est bloqué au-delà d'un sur cinq.
    let lot = ent
        .previsualiser_import_for_actor(etab, a, ar, &fichier(lignes("M")))
        .await
        .unwrap();
    let ecarts = ent.imports_ecarts_a(etab, a, ar, lot.id).await.unwrap();
    assert!(ecarts.len() >= 30);
    let bloque = ent.appliquer_import_for_actor(etab, a, ar, lot.id).await;
    assert!(
        matches!(bloque, Err(EntDbError::Refus(_, m)) if m.contains("Garde-fou")),
        "bloqué"
    );
    assert!(
        ent.imports_lever_garde_fou_a(etab, a, ar, lot.id, "fichier vérifié")
            .await
            .is_err(),
        "direction seule"
    );
    let (x, y) = (ecarts[0].eleve_id, ecarts[1].eleve_id);
    ent.imports_ecart_decider_a(etab, dir, dr, lot.id, x, "sexe", true)
        .await
        .unwrap();
    ent.imports_ecart_decider_a(etab, dir, dr, lot.id, y, "sexe", false)
        .await
        .unwrap();
    let sexe = |id: Uuid| {
        sqlx::query_scalar::<_, String>("SELECT sexe FROM ent_eleve WHERE id = $1")
            .bind(id)
            .fetch_one(ent.pool())
    };
    assert_eq!(
        (
            sexe(x).await.unwrap().as_str(),
            sexe(y).await.unwrap().as_str()
        ),
        ("M", "F")
    );
    let apres = ent.imports_ecarts_a(etab, a, ar, lot.id).await.unwrap();
    assert!(!apres.iter().any(|e| e.eleve_id == x));
    assert!(
        apres
            .iter()
            .any(|e| e.eleve_id == y && e.classe == "correction_locale"),
        "plus reproposé comme changement"
    );
    ent.imports_lever_garde_fou_a(etab, dir, dr, lot.id, "fichier vérifié avec la direction")
        .await
        .unwrap();
    ent.appliquer_import_for_actor(etab, a, ar, lot.id)
        .await
        .unwrap();
    let statut: String = sqlx::query_scalar("SELECT statut FROM ent_ech_lot WHERE id = $1")
        .bind(lot.id)
        .fetch_one(ent.pool())
        .await
        .unwrap();
    assert_eq!(statut, "applique");
}
