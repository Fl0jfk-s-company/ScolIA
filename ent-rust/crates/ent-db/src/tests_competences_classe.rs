//! Socle 22 : saisie par cours (observation rapide et synthèses en lot). Tests contre la base locale (feature `labo`).

use super::*;
use crate::tests_evaluations::{labo, monde};
use ent_types::competences_suivi::{SyntheseLigneSaisieDto, SynthesesLotDto};
use uuid::Uuid;

fn ligne(eleve: Uuid, niveau: &str) -> SyntheseLigneSaisieDto {
    SyntheseLigneSaisieDto {
        eleve_id: eleve,
        statut: "valide".into(),
        niveau: Some(niveau.into()),
    }
}

#[tokio::test]
async fn le_professeur_saisit_les_syntheses_de_son_cours_en_une_fois() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, prof, autre) = (m.etab, cast.prof.user_id, m.eleves[1]);
    let cours = ent
        .competences_mes_cours_for_actor(etab, prof, "prof")
        .await
        .unwrap();
    let maths = cours
        .iter()
        .find(|c| c.matiere_id == Some(m.maths))
        .expect("le cours de maths du professeur")
        .id;

    let eleves = ent
        .competences_cours_eleves_for_actor(etab, prof, "prof", maths)
        .await
        .unwrap();
    assert!(
        eleves.iter().any(|e| e.eleve_id == m.eleves[0])
            && eleves.iter().any(|e| e.eleve_id == autre)
    );

    // Un élève étranger au cours est refusé seul : les autres sont enregistrés.
    let lot = SynthesesLotDto {
        periode_id: m.periode,
        lignes: vec![
            ligne(m.eleves[0], "fragile"),
            ligne(autre, "tres_bonne"),
            ligne(Uuid::new_v4(), "fragile"),
        ],
    };
    let bilan = ent
        .competences_syntheses_lot_for_actor(etab, prof, "prof", maths, lot)
        .await
        .unwrap();
    assert_eq!(
        (bilan.enregistrees, bilan.refus.len()),
        (2, 1),
        "{:?}",
        bilan.refus
    );

    let lignes = ent
        .competences_syntheses_cours_for_actor(etab, prof, "prof", maths, m.periode)
        .await
        .unwrap();
    let l = lignes.iter().find(|l| l.eleve_id == autre).unwrap();
    assert_eq!(
        (l.statut.as_deref(), l.niveau_code.as_deref()),
        (Some("valide"), Some("tres_bonne"))
    );
    assert_eq!(l.propose, None, "aucun positionnement : rien n'est proposé");

    // Le cours d'un collègue est introuvable ; la famille n'a pas accès à la liste.
    let autre_prof = cast
        .profs
        .iter()
        .map(|p| p.user_id)
        .find(|u| *u != prof)
        .unwrap();
    assert!(ent
        .competences_cours_eleves_for_actor(etab, autre_prof, "prof", maths)
        .await
        .is_err());
    assert!(matches!(
        ent.competences_mes_cours_for_actor(etab, prof, "parent")
            .await,
        Err(EntDbError::Forbidden)
    ));
}
