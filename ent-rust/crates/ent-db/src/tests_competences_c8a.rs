//! Socle 22, lot C8a : pré-contrôle LSU. Contre la base locale de test (feature `labo`).

use crate::competences_c3b::RenseignerElements;
use crate::service::EntDbError;
use crate::tests_evaluations::{labo, monde};

#[tokio::test]
async fn le_pre_controle_designe_les_manques_et_reste_reserve_aux_exports() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, dir, prof) = (m.etab, cast.direction.user_id, cast.prof.user_id);

    let avant = ent
        .competences_pre_controle_for_actor(etab, dir, "direction", m.classe, m.periode)
        .await
        .unwrap();
    assert!(avant.effectif > 0 && avant.peut_completer);
    let maths = avant
        .matieres
        .iter()
        .find(|x| x.matiere_id == m.maths)
        .expect("mathématiques");
    assert!(maths.elements_travailles_absents);

    let cmd = RenseignerElements {
        classe_id: m.classe,
        matiere_id: m.maths,
        periode_id: m.periode,
        texte: "Fractions".into(),
        version_attendue: None,
    };
    ent.competences_elements_travailles_renseigner_for_actor(etab, prof, "prof", cmd)
        .await
        .unwrap();
    let apres = ent
        .competences_pre_controle_for_actor(etab, dir, "direction", m.classe, m.periode)
        .await
        .unwrap();
    assert!(
        !apres
            .matieres
            .iter()
            .find(|x| x.matiere_id == m.maths)
            .unwrap()
            .elements_travailles_absents
    );

    // CMP-223 : une ligne par élève et par matière, réservée aux exports officiels.
    let csv = ent
        .competences_aide_lsu_for_actor(etab, dir, "direction", m.classe, m.periode)
        .await
        .unwrap();
    assert!(csv.contains("Fractions") && csv.lines().count() > 1);
    assert!(matches!(
        ent.competences_aide_lsu_for_actor(etab, prof, "prof", m.classe, m.periode)
            .await,
        Err(EntDbError::Forbidden)
    ));
    // CMP-147 : la relance est réservée à la direction et ne fait rien pour une classe évaluée par les seules notes.
    assert!(matches!(
        ent.competences_relancer_for_actor(etab, prof, "prof", m.classe, m.periode)
            .await,
        Err(EntDbError::Forbidden)
    ));
    ent.competences_relancer_for_actor(etab, dir, "direction", m.classe, m.periode)
        .await
        .unwrap();
    for (acteur, role) in [(prof, "prof"), (cast.parent_lea.user_id, "parent")] {
        let r = ent
            .competences_pre_controle_for_actor(etab, acteur, role, m.classe, m.periode)
            .await;
        assert!(matches!(r, Err(EntDbError::Forbidden)), "{role}");
    }
}
