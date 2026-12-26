//! Socle 30, lot CH6b : plans à étapes et file des tâches longues (migration 2603), contre la base locale de test (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | 2 à 5 commandes ; l'étape suivante ne se prépare qu'après l'exécution de la précédente ; propriétaire seul | `plan_etapes_dans_l_ordre` |
//! | Droits relus à l'exécution d'une tâche longue : retirés, la tâche est interrompue | `file_droits_relus_a_l_execution` |

use super::*;
use crate::ia_repo::IaReglageModif;
use crate::tests_paie_rh1::donner;
use ent_ia::vocab::Genre;
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    Some((ent, cast))
}

async fn preparer(ent: &PgEnt, etab: Uuid, adm: Uuid, prof: Uuid) {
    donner(ent, etab, adm, &["ia.parametrer", "ia.utiliser"]).await;
    donner(ent, etab, prof, &["ia.utiliser"]).await;
    ent.ia_parametrer(
        etab,
        adm,
        "admin",
        &IaReglageModif {
            actif: Some(true),
            ..Default::default()
        },
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn plan_etapes_dans_l_ordre() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (adm, prof) = (cast.admin.user_id, cast.prof.user_id);
    preparer(&ent, etab, adm, prof).await;
    let Some(cmd) = ent_ia::REGISTRE.iter().find(|c| c.genre == Genre::Commande) else {
        // Aucune commande déclarée au registre : rien à planifier, et un plan est refusé.
        assert!(ent
            .ia_plan_creer(etab, prof, "prof", &["x.y", "x.z"])
            .await
            .is_err());
        return;
    };
    assert!(ent
        .ia_plan_creer(etab, prof, "prof", &[cmd.id])
        .await
        .is_err());
    assert!(ent
        .ia_plan_creer(etab, prof, "prof", &[cmd.id; 6])
        .await
        .is_err());
    let id = ent
        .ia_plan_creer(etab, prof, "prof", &[cmd.id, cmd.id, cmd.id])
        .await
        .unwrap();
    let p = ent.ia_plan_lire(etab, prof, "prof", id).await.unwrap();
    assert_eq!(
        (p.etapes.len(), p.prochaine, p.termine),
        (3, Some(1), false)
    );
    // Préparer la 2e avant d'avoir exécuté la 1re : refusé.
    assert!(ent
        .ia_plan_etape(etab, prof, "prof", id, 2, "preparee")
        .await
        .is_err());
    ent.ia_plan_etape(etab, prof, "prof", id, 1, "preparee")
        .await
        .unwrap();
    ent.ia_plan_etape(etab, prof, "prof", id, 1, "executee")
        .await
        .unwrap();
    let p = ent
        .ia_plan_etape(etab, prof, "prof", id, 2, "preparee")
        .await
        .unwrap();
    assert_eq!(p.etapes[1].etat, "preparee");
    // Échec de la 2e : la 3e est abandonnée et le plan est terminé.
    let p = ent
        .ia_plan_etape(etab, prof, "prof", id, 2, "echec")
        .await
        .unwrap();
    assert_eq!((p.etapes[2].etat.as_str(), p.termine), ("abandonnee", true));
    // Autrui : introuvable.
    assert!(ent.ia_plan_lire(etab, adm, "admin", id).await.is_err());
    assert!(ent
        .ia_plan_etape(etab, adm, "admin", id, 1, "abandonnee")
        .await
        .is_err());
}

#[tokio::test]
async fn file_droits_relus_a_l_execution() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (adm, prof) = (cast.admin.user_id, cast.prof.user_id);
    preparer(&ent, etab, adm, prof).await;
    let t1 = ent
        .ia_file_enfiler(etab, prof, "prof", "assistant.etat")
        .await
        .unwrap();
    assert!(ent.ia_file_demarrer(etab, prof, "prof", t1).await.unwrap());
    ent.ia_file_terminer(etab, prof, t1, true).await.unwrap();
    assert!(ent
        .ia_file_enfiler(etab, prof, "prof", "tache.inconnue")
        .await
        .is_err());
    // Coupe-circuit entre la mise en file et l'exécution : la tâche est interrompue, pas exécutée.
    let t2 = ent
        .ia_file_enfiler(etab, prof, "prof", "assistant.etat")
        .await
        .unwrap();
    ent.ia_desactiver(etab, adm, "admin").await.unwrap();
    assert!(!ent.ia_file_demarrer(etab, prof, "prof", t2).await.unwrap());
    // Elle ne repart pas et ne peut pas être terminée.
    assert!(ent.ia_file_demarrer(etab, prof, "prof", t2).await.is_err());
    assert!(ent.ia_file_terminer(etab, prof, t2, true).await.is_err());
    // Celle d'autrui : introuvable.
    assert!(ent.ia_file_demarrer(etab, adm, "admin", t1).await.is_err());
}
