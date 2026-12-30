//! Socle 34 santé, lot S10 : messagerie de l'infirmerie (membres = cercle, avertissement, lint doux), éprouvé contre
//! PostgreSQL (feature `labo`). Sans `ENT_DATABASE_URL`, ignoré.

use super::tests_sante_s3::{cercle, interdit, labo, refus, INF};
use crate::sante_s10::TexteAVerifier;

#[tokio::test]
async fn s10_boite_alignee_sur_le_cercle_avertissement_et_lint_doux() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (inf, _med) = cercle(&ent, &cast).await;
    let (dir, prof) = (cast.direction.user_id, cast.profs[0].user_id);
    let parent = cast.eleves[0].parent.user_id;

    // Lecture : la direction (gestion du cercle) et le cercle ; ni professeur ni parent.
    assert!(interdit(
        ent.sante_messagerie_etat_for_actor(etab, prof, "prof")
            .await
    ));
    assert!(interdit(
        ent.sante_messagerie_etat_for_actor(etab, parent, "parent")
            .await
    ));
    assert!(
        interdit(ent.sante_messagerie_aligner_for_actor(etab, inf, INF).await),
        "alignement : la direction"
    );
    assert!(ent
        .sante_messagerie_etat_for_actor(etab, inf, INF)
        .await
        .is_ok());

    // Alignement : la boîte existe, ses membres sont ceux du cercle ; rejouable.
    let e = ent
        .sante_messagerie_aligner_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    assert!(e.boite_id.is_some() && e.boite_active);
    assert!(!e.cercle.is_empty());
    assert!(
        e.manquants.is_empty(),
        "tout le cercle est dans la boîte : {:?}",
        e.manquants
    );
    let e2 = ent
        .sante_messagerie_aligner_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    assert_eq!(e2.boite_id, e.boite_id);
    assert!(e2.manquants.is_empty());
    // La boîte est C3 et le cercle la lit ; le professeur n'en est pas membre.
    let sens: String = sqlx::query_scalar(
        "SELECT sensibilite FROM ent_msg_boite WHERE etablissement_id = $1 AND code = 'infirmerie'",
    )
    .bind(etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(sens, "C3");
    assert!(ent
        .est_membre_boite(etab, e.boite_id.unwrap(), inf)
        .await
        .unwrap());
    assert!(!ent
        .est_membre_boite(etab, e.boite_id.unwrap(), prof)
        .await
        .unwrap());

    // Avertissement permanent et lint doux : un rappel, jamais un refus ; texte trop long refusé.
    assert!(ent
        .sante_messagerie_avertissement()
        .avertissement
        .contains("Pas de détail médical"));
    let ok = ent
        .sante_messagerie_verifier(&TexteAVerifier {
            texte: "Rendez-vous mardi à 10 h ?".into(),
        })
        .unwrap();
    assert!(ok.rappel.is_none());
    let rappel = ent
        .sante_messagerie_verifier(&TexteAVerifier {
            texte: "Il a de l'asthme depuis hier".into(),
        })
        .unwrap();
    assert!(rappel.rappel.is_some());
    assert!(refus(ent.sante_messagerie_verifier(&TexteAVerifier {
        texte: "a".repeat(10_001)
    })));
}
