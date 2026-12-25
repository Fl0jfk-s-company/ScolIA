//! Passe de sécurité du 25 décembre 2026, inscriptions : motif de départ, parent protégé à l'import,
//! interdiction de communiquer par simple nom, élèves protégés dans les listes (feature `labo`).

use super::*;
use crate::tests_eleve_revue_securite::proteger;
use crate::tests_inscriptions::{adm, campagne, dir, labo};
use ent_auth::Role;
use ent_types::inscriptions::{DepartBody, ImportBody};
use uuid::Uuid;

#[tokio::test]
async fn le_motif_d_un_depart_n_est_pas_lu_par_les_familles() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (d, dr) = dir(&c);
    let camp = ent.creer_campagne_for_actor(etab, d, dr, &campagne("reinscription", None)).await.unwrap();
    ent.ouvrir_campagne_for_actor(etab, d, dr, camp.id).await.unwrap();
    let tom = (c.parent_tom.user_id, Role::Parent.as_str());
    let draco = ent
        .reinscriptions_famille(etab, tom.0, tom.1)
        .await
        .unwrap()
        .into_iter()
        .find(|x| x.eleve_id == Some(c.eleve_tom_id))
        .unwrap();
    let annonce = DepartBody { motif: "motif très personnel".into(), date_depart: None };
    let famille = ent.annoncer_depart_famille(etab, tom.0, tom.1, draco.id, &annonce).await.unwrap();
    let porte_le_motif = |t: &Option<String>| t.as_deref().is_some_and(|t| t.contains("motif très personnel"));
    assert!(!famille.suivi.iter().any(|s| porte_le_motif(&s.texte)), "{:?}", famille.suivi);
    let etablissement = ent.dossier_for_actor(etab, d, dr, draco.id).await.unwrap();
    assert!(etablissement.suivi.iter().any(|s| porte_le_motif(&s.texte) && !s.visible_famille));
}

#[tokio::test]
async fn un_parent_protege_recree_par_l_import_est_signale() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (a, ar) = adm(&c);
    let suffixe = Uuid::new_v4().simple().to_string();
    let email = format!("protege-{suffixe}@exemple.test");
    let personne = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_personne (id, etablissement_id, nom, prenom, email, source)
         VALUES ($1, $2, 'Abrite', 'Claire', $3, 'saisie')",
    )
    .bind(personne)
    .bind(etab)
    .bind(&email)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query("INSERT INTO ent_personne_reserve (id, etablissement_id, personne_id, ne_pas_solliciter) VALUES ($1, $2, $3, true)")
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(personne)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let body = ImportBody {
        tous_responsables_legaux: false,
        nom_fichier: "protege.csv".into(),
        contenu: format!(
            "nom;prenom;date_naissance;resp1_nom;resp1_prenom;resp1_email\n\
             Z{suffixe};Lou;02/05/2014;Abrite;Claire;{email}\n"
        ),
    };
    let lot = ent.previsualiser_import_for_actor(etab, a, ar, &body).await.unwrap();
    assert_eq!(lot.lignes[0].statut, "a_creer", "{:?}", lot.lignes[0].motifs);
    assert!(
        lot.lignes[0].motifs.iter().any(|m| m.starts_with("à vérifier avec la direction")),
        "{:?}",
        lot.lignes[0].motifs
    );
}

/// Interdiction saisie par un simple nom, puis lien créé ensuite : le rappel d'une place ne part pas.
#[tokio::test]
async fn le_rappel_d_une_place_respecte_une_interdiction_par_simple_nom() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (d, dr) = dir(&c);
    let camp = ent.creer_campagne_for_actor(etab, d, dr, &campagne("reinscription", None)).await.unwrap();
    ent.ouvrir_campagne_for_actor(etab, d, dr, camp.id).await.unwrap();
    let lea = (c.parent_lea.user_id, Role::Parent.as_str());
    let dossier = ent
        .reinscriptions_famille(etab, lea.0, lea.1)
        .await
        .unwrap()
        .into_iter()
        .find(|x| x.eleve_id == Some(c.eleve_lea_id))
        .unwrap();
    sqlx::query(
        "UPDATE ent_inscription_dossier SET deposant_email = (SELECT lower(email) FROM ent_user WHERE id = $2)
          WHERE id = $1",
    )
    .bind(dossier.id)
    .bind(c.parent_lea.user_id)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let limite = domain_eleve::horloge::jour_paris() + chrono::Duration::days(2);
    ent.envoyer_rappel_place(etab, dossier.id, limite).await.unwrap();
    // Antérieure à tous les liens : elle vise la personne nommée sans désigner sa fiche.
    sqlx::query(
        "INSERT INTO ent_eleve_interdiction (id, etablissement_id, eleve_id, personne_libelle, objet, fondement,
                consigne, du, decide_par, created_at)
         VALUES ($1, $2, $3, 'Personne nommée', ARRAY['communication'], 'decision_justice', 'essai',
                 ent_aujourdhui_etab($2) - 1, $4, '2000-01-01T00:00:00Z')",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(c.eleve_lea_id)
    .bind(d)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    assert!(ent.envoyer_rappel_place(etab, dossier.id, limite).await.is_err());
}

#[tokio::test]
async fn un_eleve_protege_n_est_pas_nomme_par_la_montee_ni_le_controle() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (d, dr) = dir(&c);
    let (a, ar) = adm(&c);
    let direction = Acteur { etablissement_id: etab, user_id: d, role: dr };
    let secretariat = Acteur { etablissement_id: etab, user_id: a, role: ar };
    let annee = ent.ref_annees(&direction).await.unwrap().into_iter().find(|x| x.courante).unwrap();
    let (suivante, _) = ent.ref_preparer_annee_suivante(&direction, annee.id, false).await.unwrap();
    let lignes = ent.ref_apercu_montee(&secretariat, annee.id, suivante.id, &[]).await.unwrap();
    assert!(lignes.iter().any(|l| l.eleve_id == c.eleve_lea_id), "contrôle positif");
    proteger(&ent, &c, c.eleve_lea_id, &[]).await;
    let lignes = ent.ref_apercu_montee(&secretariat, annee.id, suivante.id, &[]).await.unwrap();
    assert!(lignes.iter().all(|l| l.eleve_id != c.eleve_lea_id));
    let lignes = ent.ref_apercu_montee(&direction, annee.id, suivante.id, &[]).await.unwrap();
    assert!(lignes.iter().any(|l| l.eleve_id == c.eleve_lea_id));
    let nom: String = sqlx::query_scalar("SELECT btrim(nom || ' ' || prenom) FROM ent_eleve WHERE id = $1")
        .bind(c.eleve_lea_id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let controle = ent.ref_controle_ouverture(&secretariat, suivante.id).await.unwrap();
    assert!(controle.points.iter().all(|p| !p.exemples.contains(&nom)), "{controle:?}");
}
