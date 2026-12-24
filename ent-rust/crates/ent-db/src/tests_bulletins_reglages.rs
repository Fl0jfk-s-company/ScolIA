//! Contenu réglable des bulletins : droits, type de classe, génération selon les cases, figement.

use super::*;
use crate::tests_evaluations::{devoir, labo, monde, r, statut, GrilleHistorique};
use ent_types::bulletin_reglages::*;
use ent_types::evaluations::*;

#[tokio::test]
async fn les_cases_reglees_decident_du_contenu_fige_du_bulletin() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, prof, dir) = (m.etab, cast.prof.user_id, cast.direction.user_id);
    let (a, b) = (m.eleves[0], m.eleves[1]);
    let d = ent
        .creer_devoir_grille_for_actor(
            etab,
            prof,
            "prof",
            &devoir(m.s_maths, m.periode, "Contrôle", 1.0, 20.0),
        )
        .await
        .unwrap();
    ent.saisir_grille_for_actor(
        etab,
        prof,
        "prof",
        d.id,
        &SaisieGrilleBody {
            resultats: vec![r(a, "note", Some(14.0)), r(b, "note", Some(11.0))],
        },
    )
    .await
    .unwrap();
    ent.publier_devoir_for_actor(etab, prof, "prof", d.id)
        .await
        .unwrap();
    statut(&ent, &cast, &m, "fermee").await;

    // Droits : un professeur ne lit ni ne change les réglages.
    assert!(matches!(
        ent.ecran_reglages_bulletin_for_actor(etab, prof, "prof", "college")
            .await,
        Err(EntDbError::Forbidden)
    ));
    let ecran = ent
        .ecran_reglages_bulletin_for_actor(etab, dir, "direction", "college")
        .await
        .unwrap();
    assert_eq!(ecran.reglage, ReglageBulletinDto::defaut("college"));
    assert!(ecran.alertes.is_empty());
    // Type déduit puis corrigé à la main.
    let choix = TypeClasseBulletinBody {
        classe_id: m.classe,
        type_classe: Some("lycee_gt".into()),
    };
    ent.choisir_type_classe_bulletin_for_actor(etab, dir, "direction", &choix)
        .await
        .unwrap();
    assert_eq!(
        ent.bul_type_classe(etab, m.classe).await.unwrap(),
        "lycee_gt"
    );

    let gen = GenererBulletinsBody {
        classe_id: m.classe,
        periode_id: m.periode,
        motif: None,
    };
    let rapport = ent
        .generer_bulletins_for_actor(etab, dir, "direction", &gen)
        .await
        .unwrap();
    let id = rapport
        .bulletins
        .iter()
        .find(|x| x.eleve_id == a)
        .unwrap()
        .id;
    let avant = ent
        .bulletin_detail_for_actor(etab, dir, "direction", id)
        .await
        .unwrap()
        .contenu;
    let p = avant.presentation.clone().expect("présentation figée");
    assert_eq!(p.type_classe, "lycee_gt");
    assert!(p.coefficients && p.moyenne_generale && p.rang.is_none());
    assert!(avant.moyenne_generale.is_some());

    // Matière masquée, rang coché : nouvelle version ; l'ancienne ne change pas.
    let maths = ecran
        .matieres
        .iter()
        .find(|x| x.libelle.to_lowercase().starts_with("math"))
        .unwrap();
    let mut reglage = ReglageBulletinDto::defaut("lycee_gt");
    reglage.rang = true;
    reglage.moyenne_classe = false;
    reglage.absences = false;
    let mut matieres = ecran.matieres.clone();
    let autre = matieres
        .iter()
        .find(|x| x.matiere_id != maths.matiere_id)
        .map(|x| x.matiere_id);
    for x in &mut matieres {
        if Some(x.matiere_id) == autre {
            x.affichage = "masquee".into();
        }
    }
    let corps = EnregistrerReglagesBulletinBody { reglage, matieres };
    assert!(matches!(
        ent.enregistrer_reglages_bulletin_for_actor(etab, prof, "prof", &corps)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let enregistre = ent
        .enregistrer_reglages_bulletin_for_actor(etab, dir, "direction", &corps)
        .await
        .unwrap();
    assert!(enregistre.reglage.rang);
    assert_eq!(enregistre.alertes.len(), usize::from(autre.is_some()));
    // Aperçu : un PDF, sans rien écrire.
    let apercu = ent
        .apercu_bulletin_for_actor(etab, dir, "direction", &corps)
        .await
        .unwrap();
    assert!(apercu.starts_with(b"%PDF"));

    let gen = GenererBulletinsBody {
        motif: Some("Présentation revue".into()),
        ..gen
    };
    let rapport = ent
        .generer_bulletins_for_actor(etab, dir, "direction", &gen)
        .await
        .unwrap();
    let id2 = rapport
        .bulletins
        .iter()
        .find(|x| x.eleve_id == a)
        .unwrap()
        .id;
    let apres = ent
        .bulletin_detail_for_actor(etab, dir, "direction", id2)
        .await
        .unwrap()
        .contenu;
    let p = apres.presentation.clone().unwrap();
    assert_eq!(p.rang, Some(1), "14 devant 11");
    assert!(!p.moyenne_classe && !p.absences);
    assert!(apres.lignes.iter().all(|l| l.moyenne_classe.is_none()));
    assert_eq!(apres.moyenne_generale_classe, None);
    assert_eq!(
        ent.bulletin_detail_for_actor(etab, dir, "direction", id)
            .await
            .unwrap()
            .contenu,
        avant
    );
    let (_, pdf) = ent
        .bulletin_pdf_for_actor(etab, dir, "direction", id2)
        .await
        .unwrap();
    assert!(pdf.starts_with(b"%PDF"));
}
