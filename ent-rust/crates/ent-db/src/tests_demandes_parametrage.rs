//! Réglage des démarches ouvertes et de leurs destinataires (écran). Exige la base de test.

use crate::demandes_routage::ReglageNature;
use crate::tests_demandes::{labo, monde};

#[tokio::test]
async fn ouvrir_les_demarches_conseillees_puis_fermer_une() {
    let Some((ent, cast)) = labo().await else { return };
    let m = monde(&ent, &cast).await;
    let (etab, dir) = (m.etab, cast.direction.user_id);
    assert!(ent.parametrage_demandes_for_actor(etab, cast.prof.user_id, "prof").await.is_err());
    let p = ent.ouvrir_demarches_conseillees_for_actor(etab, dir, "direction").await.unwrap();
    assert!(!p.natures.is_empty() && p.natures.iter().all(|n| n.actif && !n.publics.is_empty()), "{:?}", p.natures);
    assert!(!p.files.is_empty());
    assert!(p.files.iter().any(|f| !f.destinataires.is_empty()));
    // Le personnel voit maintenant ses démarches RH.
    let c = ent.catalogue_for_actor(etab, cast.prof.user_id, "prof").await.unwrap();
    assert!(c.natures.iter().any(|n| n.code.starts_with("rh.")), "{:?}", c.natures.len());
    // Une démarche fermée à la main le reste quand on relance le geste.
    let code = p.natures.iter().find(|n| n.code.starts_with("rh.")).unwrap().code.clone();
    ent.regler_nature_for_actor(etab, dir, "direction", &code, ReglageNature::default()).await.unwrap();
    let p = ent.ouvrir_demarches_conseillees_for_actor(etab, dir, "direction").await.unwrap();
    assert!(!p.natures.iter().find(|n| n.code == code).unwrap().actif);
}
