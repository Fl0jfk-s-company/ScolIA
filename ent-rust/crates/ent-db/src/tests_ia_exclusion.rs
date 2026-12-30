//! Socle 30, lot CH4b : marque « hors IA » (migration 2605), contre la base locale de test (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | Poser, lever, historique ; une seule marque ouverte ; trace au journal sans contenu | `poser_lever_et_historique` |
//! | Droit `ia.parametrer` exigé ; élève d'un autre établissement introuvable ; isolation RLS | `droits_et_isolation` |

use super::*;
use crate::ia_exclusion::DemandePar;
use crate::tests_paie_rh1::donner;
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    Some((ent, cast))
}

#[tokio::test]
async fn poser_lever_et_historique() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (adm, eleve, autre) = (cast.admin.user_id, cast.eleve_lea_id, cast.eleve_tom_id);
    donner(&ent, etab, adm, &["ia.parametrer"]).await;
    sqlx::query("DELETE FROM ent_ia_exclusion WHERE etablissement_id = $1")
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();

    assert!(ent
        .ia_exclusion_poser(etab, adm, "admin", eleve, DemandePar::Responsable)
        .await
        .unwrap());
    // Redemander est sans effet : une seule marque ouverte, une seule trace.
    assert!(!ent
        .ia_exclusion_poser(etab, adm, "admin", eleve, DemandePar::Responsable)
        .await
        .unwrap());
    let exclus = ent.ia_exclus_parmi(etab, &[eleve, autre]).await.unwrap();
    assert!(exclus.contains(&eleve) && !exclus.contains(&autre));
    assert!(ent.ia_exclus_parmi(etab, &[]).await.unwrap().is_empty());

    assert!(ent
        .ia_exclusion_lever(etab, adm, "admin", eleve)
        .await
        .unwrap());
    assert!(!ent
        .ia_exclusion_lever(etab, adm, "admin", eleve)
        .await
        .unwrap());
    assert!(ent
        .ia_exclus_parmi(etab, &[eleve])
        .await
        .unwrap()
        .is_empty());
    // Re-poser après une levée : nouvelle marque, l'historique reste.
    assert!(ent
        .ia_exclusion_poser(etab, adm, "admin", eleve, DemandePar::EleveMajeur)
        .await
        .unwrap());
    let (n,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_ia_exclusion WHERE etablissement_id = $1 AND eleve_id = $2",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(n, 2);
    let traces: Vec<(String, String)> = sqlx::query_as(
        "SELECT action, payload::text FROM ent_journal_modif WHERE etablissement_id = $1 AND eleve_id = $2 \
         AND action LIKE 'ia.exclusion_%' ORDER BY created_at",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    let actions: Vec<&str> = traces.iter().map(|(a, _)| a.as_str()).collect();
    assert_eq!(
        actions,
        [
            "ia.exclusion_posee",
            "ia.exclusion_levee",
            "ia.exclusion_posee"
        ]
    );
    assert!(
        traces.iter().all(|(_, p)| p == "{}"),
        "aucun contenu au journal"
    );

    // Un fil de messagerie : jamais pour un élève marqué, jamais pour une boîte confidentielle (C3).
    for (de, sensibilite, attendu) in [
        (eleve, "C2", true),
        (autre, "C2", false),
        (autre, "C3", true),
    ] {
        let fil = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_msg_fil (id, etablissement_id, eleve_id, sujet, created_by_user_id, audience, sensibilite) \
             VALUES ($1, $2, $3, 'Essai hors IA', $4, 'responsables', $5)",
        )
        .bind(fil)
        .bind(etab)
        .bind(de)
        .bind(adm)
        .bind(sensibilite)
        .execute(ent.pool_verif())
        .await
        .unwrap();
        assert_eq!(
            ent.ia_fil_hors_ia(etab, fil).await.unwrap(),
            attendu,
            "{sensibilite}"
        );
        assert!(
            ent.ia_fil_hors_ia(Uuid::new_v4(), fil).await.unwrap(),
            "autre établissement : refusé"
        );
    }
}

#[tokio::test]
async fn droits_et_isolation() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (prof, eleve) = (cast.prof.user_id, cast.eleve_lea_id);
    donner(&ent, etab, prof, &["ia.utiliser"]).await;
    // Utiliser l'assistant ne donne pas le droit de marquer un élève.
    assert!(ent
        .ia_exclusion_poser(etab, prof, "prof", eleve, DemandePar::Etablissement)
        .await
        .is_err());
    assert!(ent
        .ia_exclusion_lever(etab, prof, "prof", eleve)
        .await
        .is_err());
    // Un élève qui n'existe pas dans l'établissement est introuvable.
    let adm = cast.admin.user_id;
    donner(&ent, etab, adm, &["ia.parametrer"]).await;
    assert!(ent
        .ia_exclusion_poser(
            etab,
            adm,
            "admin",
            Uuid::new_v4(),
            DemandePar::Etablissement
        )
        .await
        .is_err());
    // Marque d'un établissement invisible depuis un autre (RLS : le filtre ne voit que le sien).
    let autre_etab = Uuid::new_v4();
    assert!(ent
        .ia_exclus_parmi(autre_etab, &[eleve])
        .await
        .unwrap()
        .is_empty());
}

/// Une fiche protégée cachée à ce compte n'est ni nommée, ni marquable, ni démarquable par lui ; la marque, elle, reste appliquée.
#[tokio::test]
async fn fiche_protegee_comptee_sans_etre_nommee() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    // Élève propre à ce test : une mesure de confidentialité ne se supprime pas, elle resterait sur un élève partagé.
    let (adm, tiers, eleve) = (
        cast.admin.user_id,
        cast.administratif.user_id,
        Uuid::new_v4(),
    );
    sqlx::query(
        "INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, created_at, updated_at) \
         VALUES ($1, $2, 'Protege', 'Test', 'actif', now(), now())",
    )
    .bind(eleve)
    .bind(etab)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    donner(&ent, etab, adm, &["ia.parametrer"]).await;
    donner(&ent, etab, tiers, &["ia.parametrer"]).await;
    sqlx::query("DELETE FROM ent_ia_exclusion WHERE etablissement_id = $1")
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    ent.ia_exclusion_poser(etab, adm, "admin", eleve, DemandePar::Responsable)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_eleve_confidentialite (id, etablissement_id, eleve_id, niveau, motif_scelle, du, decide_par) \
         VALUES ($1, $2, $3, 'renforcee', 'enc:v1:mesure', '2020-01-01', $4)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(eleve)
    .bind(adm)
    .execute(ent.pool_verif())
    .await
    .unwrap();

    let l = ent
        .ia_exclusions_lister(etab, tiers, "administratif")
        .await
        .unwrap();
    assert!(l.eleves.iter().all(|e| e.eleve_id != eleve));
    assert_eq!(l.proteges, 1);
    assert!(ent
        .ia_exclusion_lever(etab, tiers, "administratif", eleve)
        .await
        .is_err());
    assert!(ent
        .ia_exclusion_poser(
            etab,
            tiers,
            "administratif",
            eleve,
            DemandePar::Etablissement
        )
        .await
        .is_err());
    // Le filtre appliqué au modèle couvre toujours l'élève.
    assert!(ent
        .ia_exclus_parmi(etab, &[eleve])
        .await
        .unwrap()
        .contains(&eleve));
}
