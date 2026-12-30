//! ADM-38 : l'élève majeur règle ce que ses parents voient, sans jamais lever une décision de
//! l'établissement (base locale, feature `labo`).

use super::*;
use crate::tests_evaluations::labo;
use ent_auth::Role;
use ent_types::dossier_droits_parents::{
    MonParentDto, ReglageRubrique, ReglerMonParentBody, ReglerRubriquesBody,
};

fn regle(code: &str, ouverte: bool) -> ReglerMonParentBody {
    ReglerMonParentBody {
        rubriques: vec![ReglageRubrique {
            code: code.into(),
            ouverte,
        }],
    }
}

fn rubrique<'a>(
    parents: &'a [MonParentDto],
    lien: uuid::Uuid,
    code: &str,
) -> &'a ent_types::dossier_droits_parents::MaRubriqueDto {
    parents
        .iter()
        .find(|p| p.lien_id == lien)
        .and_then(|p| p.rubriques.iter().find(|r| r.code == code))
        .expect("rubrique")
}

async fn naissance(ent: &PgEnt, etab: uuid::Uuid, eleve: uuid::Uuid, annees: i32) {
    let mut tx = ent.pool().begin().await.unwrap();
    sqlx::query("SELECT set_config('ent.identite_projection', 'on', true)")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE ent_eleve SET date_naissance = (ent_aujourdhui_etab($1) - make_interval(years => $3))::date
          WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(eleve)
    .bind(annees)
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
}

#[tokio::test]
async fn eleve_majeur_ferme_et_rouvre_ses_choix_seulement() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let eleve = cast.eleve_lea_id;
    let user = cast
        .eleves
        .iter()
        .find(|e| e.id == eleve)
        .and_then(|e| e.compte.clone())
        .expect("compte élève")
        .user_id;
    naissance(&ent, etab, eleve, 12).await;
    assert!(matches!(
        ent.mes_parents_for_user(etab, user).await,
        Err(EntDbError::Forbidden)
    ));
    naissance(&ent, etab, eleve, 19).await;
    // Un parent n'est pas l'élève.
    assert!(matches!(
        ent.mes_parents_for_user(etab, cast.parent_lea.user_id)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let parents = ent.mes_parents_for_user(etab, user).await.unwrap();
    let lien = parents
        .iter()
        .find(|p| rubrique(&parents, p.lien_id, "notes").ouverte)
        .expect("un parent qui voit les notes")
        .lien_id;

    let p = ent
        .regler_mon_parent_for_user(etab, user, lien, &regle("notes", false))
        .await
        .unwrap();
    assert!(!rubrique(&p, lien, "notes").ouverte && rubrique(&p, lien, "notes").modifiable);
    let p = ent
        .regler_mon_parent_for_user(etab, user, lien, &regle("notes", true))
        .await
        .unwrap();
    assert!(rubrique(&p, lien, "notes").ouverte);

    // Fermeture décidée par l'établissement : l'élève ne la lève pas.
    for code in ["cahier", "notes"] {
        ent.regler_rubriques_lien_for_actor(
            etab,
            cast.direction.user_id,
            Role::Direction.as_str(),
            lien,
            &ReglerRubriquesBody {
                rubriques: vec![ReglageRubrique {
                    code: code.into(),
                    ouverte: false,
                }],
                motif: "décision de la direction".into(),
            },
        )
        .await
        .unwrap();
        let p = ent.mes_parents_for_user(etab, user).await.unwrap();
        assert!(!rubrique(&p, lien, code).modifiable, "{code}");
        assert!(matches!(
            ent.regler_mon_parent_for_user(etab, user, lien, &regle(code, true))
                .await,
            Err(EntDbError::ConflitDossier(_))
        ));
    }
}
