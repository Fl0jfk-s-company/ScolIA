//! Socle 22, lot C1 (suite) : correspondance entre versions. Contre la base locale de test (feature `labo`).

use uuid::Uuid;

use crate::competences_c1::{AjouterElement, CreerReferentiel};
use crate::competences_c1b::{Paire, PoserCorrespondance};
use crate::tests_evaluations::{labo, monde};

#[tokio::test]
async fn la_correspondance_se_propose_puis_se_valide() {
    let Some((ent, cast)) = labo().await else { return eprintln!("skip: ENT_DATABASE_URL") };
    let m = monde(&ent, &cast).await;
    let (etab, dir, prof) = (m.etab, cast.direction.user_id, cast.prof.user_id);
    assert!(ent.competences_correspondance_for_actor(etab, prof, "prof", Uuid::new_v4()).await.is_err());
    let code = format!("I{}", &Uuid::new_v4().simple().to_string()[..6]);
    let r = ent
        .competences_referentiel_creer_for_actor(etab, dir, "direction", CreerReferentiel { code, libelle: "Importé".into(), matiere_id: None, diplome_code: None })
        .await
        .unwrap();
    let v1 = r.versions[0].id;
    for code in ["B1", "B2"] {
        let e = AjouterElement { parent_id: None, nature: "competence".into(), code: code.into(), libelle_officiel: format!("Lire {code}"), libelle_famille: None, composante: None, ordre: None, niveaux: vec![] };
        ent.competences_element_ajouter_for_actor(etab, dir, "direction", v1, e).await.unwrap();
    }
    // Pas de version précédente : pas de correspondance.
    assert!(ent.competences_correspondance_for_actor(etab, dir, "direction", v1).await.is_err());
    ent.competences_version_publier_for_actor(etab, dir, "direction", v1).await.unwrap();
    let v2 = ent.competences_brouillon_ouvrir_for_actor(etab, dir, "direction", r.id).await.unwrap().version.id;
    let c = ent.competences_correspondance_for_actor(etab, dir, "direction", v2).await.unwrap();
    assert_eq!(c.lignes.len(), 2);
    assert!(c.lignes.iter().all(|l| l.propose.is_some() && l.retenu.is_none()));
    let paires: Vec<Paire> = c.lignes.iter().map(|l| Paire { ancien: l.ancien.id, nouveau: l.propose.unwrap() }).collect();
    let n = ent.competences_correspondance_poser_for_actor(etab, dir, "direction", v2, PoserCorrespondance { paires }).await.unwrap();
    assert_eq!(n, 2);
    let relu = ent.competences_correspondance_for_actor(etab, dir, "direction", v2).await.unwrap();
    assert!(relu.lignes.iter().all(|l| l.retenu == l.propose));
    let etrangere = vec![Paire { ancien: Uuid::new_v4(), nouveau: relu.nouveaux[0].id }];
    assert!(ent.competences_correspondance_poser_for_actor(etab, dir, "direction", v2, PoserCorrespondance { paires: etrangere }).await.is_err());
}
