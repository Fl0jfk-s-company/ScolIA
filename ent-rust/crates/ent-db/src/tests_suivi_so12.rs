//! Socle 36, lot SO12 (reprise des anciens signalements). Scénarios contre la base locale de test (feature `labo`).

use super::*;
use crate::tests_paie_rh1::donner;
use crate::tests_suivi_so1::{agent, labo};
use ent_types::reprise_suivi::{Choix, DecisionBody, DestructionBody};

fn transmettre(origine: &str, eleve_id: uuid::Uuid) -> DecisionBody {
    DecisionBody {
        origine_id: origine.into(),
        choix: Choix::Preoccupation {
            eleve_id,
            destinataire_cercle: "psy".into(),
            danger_immediat: false,
            texte: "Texte rédigé par le psychologue (inventé).".into(),
        },
    }
}

#[tokio::test]
async fn seul_le_psychologue_du_cercle_reprend_et_tout_est_trace() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (dir, psy) = (cast.direction.user_id, cast.psys[0].user_id);
    let origines = vec!["be-1-aa".to_string(), "be-2-bb".to_string()];

    // Le droit seul ne suffit pas : il faut être membre du cercle psy.
    assert!(ent
        .reprise_suivi_ouvrir(etab, psy, "psy", &origines)
        .await
        .is_err());
    donner(&ent, etab, dir, &["suivi.cercles.gerer"]).await;
    let a_psy = agent(&ent, etab, psy).await;
    ent.suivi_cercle_ajouter(etab, dir, "direction", "psy", a_psy, "titulaire")
        .await
        .unwrap();
    // Ni la direction ni un professeur n'y accèdent.
    for (u, role) in [(dir, "direction"), (cast.prof.user_id, "prof")] {
        assert!(ent
            .reprise_suivi_ouvrir(etab, u, role, &origines)
            .await
            .is_err());
        assert!(ent.reprise_suivi_bilan(etab, u, role).await.is_err());
    }

    assert!(ent
        .reprise_suivi_ouvrir(etab, psy, "psy", &origines)
        .await
        .unwrap()
        .is_empty());
    ent.reprise_suivi_decider(etab, psy, "psy", &transmettre("be-1-aa", cast.eleve_lea_id))
        .await
        .unwrap();
    // Sans personne dans la cellule protection, l'adresser à elle ne prévient personne : le psychologue l'apprend.
    let mut vers_cellule = transmettre("be-3-cc", cast.eleve_lea_id);
    if let Choix::Preoccupation {
        destinataire_cercle,
        danger_immediat,
        ..
    } = &mut vers_cellule.choix
    {
        *destinataire_cercle = "protection".into();
        *danger_immediat = true;
    }
    assert_eq!(
        ent.reprise_suivi_decider(etab, psy, "psy", &vers_cellule)
            .await
            .unwrap(),
        Some(false)
    );
    // Une seule décision par signalement, et le refus n'écrit pas de seconde préoccupation.
    assert!(ent
        .reprise_suivi_decider(etab, psy, "psy", &transmettre("be-1-aa", cast.eleve_lea_id))
        .await
        .is_err());
    ent.reprise_suivi_decider(
        etab,
        psy,
        "psy",
        &DecisionBody {
            origine_id: "be-2-bb".into(),
            choix: Choix::SansSuite {
                motif_code: "doublon".into(),
            },
        },
    )
    .await
    .unwrap();
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_sui_preoccupation WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(n, 2);

    let deja = ent
        .reprise_suivi_ouvrir(etab, psy, "psy", &origines)
        .await
        .unwrap();
    assert_eq!(deja.len(), 2);

    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    ent.reprise_suivi_destruction(
        etab,
        psy,
        "psy",
        &DestructionBody {
            nombre: 2,
            detruit_le: jour,
            decide_par: "Chef d'établissement (inventé)".into(),
        },
    )
    .await
    .unwrap();
    let bilan = ent.reprise_suivi_bilan(etab, psy, "psy").await.unwrap();
    assert_eq!((bilan.transmis, bilan.sans_suite), (2, 1));
    assert_eq!(bilan.destructions.len(), 1);

    // L'identifiant d'origine n'est pas gardé en clair, et chaque geste laisse une trace.
    let claires: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_sui_reprise_nextjs WHERE etablissement_id = $1 AND origine_empreinte LIKE 'be-%'",
    )
    .bind(etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(claires, 0);
    let traces: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_sui_acces WHERE etablissement_id = $1 AND categorie LIKE 'reprise_nextjs_%'",
    )
    .bind(etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(traces, 7);
}
