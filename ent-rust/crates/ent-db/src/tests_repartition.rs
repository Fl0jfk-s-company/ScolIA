//! Répartition : droits de chacun, calcul avec séparation, placement à la main, publication au registre.

use crate::tests_evaluations::{labo, monde};
use crate::EntDbError;
use ent_types::repartition::*;

const ADMIN: &str = "admin";

#[tokio::test]
async fn avis_calcul_placement_et_publication() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, prof, dir) = (m.etab, cast.prof.user_id, cast.direction.user_id);
    let annee = ent.referentiel_annee_courante_assuree(etab).await.unwrap();
    let mut arrivees = Vec::new();
    for x in ["A", "B"] {
        let code = format!("R{x}-{}", &uuid::Uuid::new_v4().simple().to_string()[..6]);
        let c = ent
            .referentiel_creer_classe(ADMIN, etab, Some(annee.id), &code, Some("3e"), Some("3EME"))
            .await
            .unwrap();
        arrivees.push(c.id);
    }
    let body = CampagneRepBody {
        libelle: "4e vers 3e".into(),
        etat: "saisie".into(),
        ouverte_familles: false,
        origines: vec![m.classe],
        arrivees: arrivees.clone(),
        capacite: 30,
    };
    assert!(matches!(
        ent.enregistrer_repartition_for_actor(etab, prof, "prof", None, &body)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let id = ent
        .enregistrer_repartition_for_actor(etab, dir, "direction", None, &body)
        .await
        .unwrap();
    let (a, b) = (m.eleves[0], m.eleves[1]);
    let jour = Some(domain_eleve::horloge::jour_paris());
    let avis = AvisRepBody {
        niveau: Some(4),
        separer: vec![b],
    };
    // Le professeur principal renseigne sa classe ; un autre professeur non.
    ent.avis_repartition_for_actor(etab, prof, "prof", id, a, &avis)
        .await
        .unwrap();
    assert!(matches!(
        ent.avis_repartition_for_actor(etab, m.autre_prof, "prof", id, a, &avis)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let vue = ent
        .repartitions_for_actor(etab, prof, "prof")
        .await
        .unwrap();
    assert_eq!(vue.campagnes[0].eleves.len(), 3);
    assert!(vue.campagnes[0].bilan.is_empty() && vue.classes.is_empty());
    assert!(
        ent.publier_repartition_for_actor(etab, dir, "direction", id, true, jour)
            .await
            .is_err(),
        "pas de classe"
    );
    ent.calculer_repartition_for_actor(etab, dir, "direction", id)
        .await
        .unwrap();
    let classe_de = |ecran: &EcranRepDto, e| {
        ecran.campagnes[0]
            .eleves
            .iter()
            .find(|x| x.eleve_id == e)
            .and_then(|x| x.classe_id)
    };
    let apres = ent
        .repartitions_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    assert_ne!(classe_de(&apres, a), classe_de(&apres, b));
    assert!(apres.campagnes[0].alertes.is_empty());
    // Placé à la main : le calcul le laisse, et signale ce qui n'est plus respecté.
    let force = classe_de(&apres, b);
    ent.placer_repartition_for_actor(etab, dir, "direction", id, a, force)
        .await
        .unwrap();
    ent.placer_repartition_for_actor(etab, dir, "direction", id, b, force)
        .await
        .unwrap();
    ent.calculer_repartition_for_actor(etab, dir, "direction", id)
        .await
        .unwrap();
    let fige = ent
        .repartitions_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    assert_eq!(classe_de(&fige, a), force);
    assert_eq!(fige.campagnes[0].alertes.len(), 1);
    // Une classe d'arrivée retirée emporte ses placements, même faits à la main ; on la remet et on recalcule.
    let mut reduit = body.clone();
    reduit.arrivees = arrivees
        .iter()
        .copied()
        .filter(|c| Some(*c) != force)
        .collect();
    ent.enregistrer_repartition_for_actor(etab, dir, "direction", Some(id), &reduit)
        .await
        .unwrap();
    let sans = ent
        .repartitions_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    assert_eq!(classe_de(&sans, a), None);
    assert!(ent
        .publier_repartition_for_actor(etab, dir, "direction", id, true, jour)
        .await
        .is_err());
    ent.enregistrer_repartition_for_actor(etab, dir, "direction", Some(id), &body)
        .await
        .unwrap();
    ent.placer_repartition_for_actor(etab, dir, "direction", id, a, force)
        .await
        .unwrap();
    ent.placer_repartition_for_actor(etab, dir, "direction", id, b, force)
        .await
        .unwrap();
    ent.calculer_repartition_for_actor(etab, dir, "direction", id)
        .await
        .unwrap();
    assert!(ent
        .publier_repartition_for_actor(etab, dir, "direction", id, false, jour)
        .await
        .is_err());
    // Année d'arrivée commencée : le jour du changement est exigé.
    assert!(ent
        .publier_repartition_for_actor(etab, dir, "direction", id, true, None)
        .await
        .is_err());
    assert!(fige.campagnes[0].date_requise);
    // Avant publication, l'extrait d'un élève ne dit pas la classe proposée ; après, si (condition `export_si`).
    let exportables = || async {
        let cond = crate::registre_donnees::classer("ent_rep_eleve")
            .unwrap()
            .export_si
            .unwrap();
        let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), etab)
            .await
            .unwrap();
        let n: i64 = sqlx::query_scalar(&format!(
            "SELECT count(*) FROM ent_rep_eleve x WHERE x.eleve_id = $1 AND ({cond})"
        ))
        .bind(a)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
        tx.commit().await.unwrap();
        n
    };
    assert_eq!(exportables().await, 0);
    // Publication interrompue : on ne peut que la relancer ou revenir en « close ».
    let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), etab)
        .await
        .unwrap();
    sqlx::query("UPDATE ent_rep_campagne SET etat = 'publication' WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert!(ent
        .enregistrer_repartition_for_actor(etab, dir, "direction", Some(id), &body)
        .await
        .is_err());
    let close = CampagneRepBody {
        etat: "close".into(),
        ..body.clone()
    };
    ent.enregistrer_repartition_for_actor(etab, dir, "direction", Some(id), &close)
        .await
        .unwrap();
    // Deux publications en même temps : une seule passe.
    let (un, deux) = tokio::join!(
        ent.publier_repartition_for_actor(etab, dir, "direction", id, true, jour),
        ent.publier_repartition_for_actor(etab, dir, "direction", id, true, jour),
    );
    assert_eq!(usize::from(un.is_ok()) + usize::from(deux.is_ok()), 1);
    let publie = ent
        .repartitions_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    assert_eq!(publie.campagnes[0].etat, "publiee");
    assert_eq!(exportables().await, 1);
    // Le journal ne se réécrit pas.
    for sql in [
        "UPDATE ent_rep_journal SET detail = 'x' WHERE campagne_id = $1",
        "DELETE FROM ent_rep_journal WHERE campagne_id = $1",
    ] {
        let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), etab)
            .await
            .unwrap();
        assert!(sqlx::query(sql).bind(id).execute(&mut *tx).await.is_err());
    }
    assert!(ent
        .calculer_repartition_for_actor(etab, dir, "direction", id)
        .await
        .is_err());
}

#[tokio::test]
async fn eleve_protege_invisible_et_souhaits_propres_a_chaque_parent() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, dir, prof) = (m.etab, cast.direction.user_id, cast.prof.user_id);
    let (lea, tom) = (cast.parent_lea.user_id, cast.parent_tom.user_id);
    let (hannah, susan, michael) = (m.eleves[0], m.eleves[1], m.eleves[2]);
    let body = CampagneRepBody {
        libelle: "protégés".into(),
        etat: "saisie".into(),
        ouverte_familles: true,
        origines: vec![m.classe],
        arrivees: vec![],
        capacite: 30,
    };
    let id = ent
        .enregistrer_repartition_for_actor(etab, dir, "direction", None, &body)
        .await
        .unwrap();
    // Les deux parents liés à Hannah ont chacun leurs souhaits, sans voir ni effacer ceux de l'autre.
    let avec = |v: Vec<uuid::Uuid>| SouhaitsRepBody {
        avec: v,
        eviter: vec![],
    };
    ent.souhaits_repartition_for_actor(etab, lea, "parent", id, hannah, &avec(vec![susan]))
        .await
        .unwrap();
    ent.souhaits_repartition_for_actor(etab, tom, "parent", id, hannah, &avec(vec![michael]))
        .await
        .unwrap();
    let vu = |e: EcranRepDto| {
        e.campagnes[0]
            .eleves
            .iter()
            .find(|x| x.eleve_id == hannah)
            .unwrap()
            .clone()
    };
    assert_eq!(
        vu(ent
            .repartitions_for_actor(etab, lea, "parent")
            .await
            .unwrap())
        .avec,
        vec![susan]
    );
    assert_eq!(
        vu(ent
            .repartitions_for_actor(etab, tom, "parent")
            .await
            .unwrap())
        .avec,
        vec![michael]
    );
    assert_eq!(
        vu(ent
            .repartitions_for_actor(etab, dir, "direction")
            .await
            .unwrap())
        .souhaits_familles
        .len(),
        2
    );
    // Michael devient protégé : ni les familles ni le professeur principal ne le voient ni ne le désignent.
    ent.poser_confidentialite(
        "direction",
        crate::eleve_confidentialite::PoserConfidentialite {
            etablissement_id: etab,
            eleve_id: michael,
            motif: "Mesure de protection".into(),
            mesures: vec![],
            du: None,
            au: None,
            acteur: dir,
        },
    )
    .await
    .unwrap();
    let famille = vu(ent
        .repartitions_for_actor(etab, lea, "parent")
        .await
        .unwrap());
    assert!(famille.camarades.iter().all(|c| c.eleve_id != michael));
    assert!(ent
        .souhaits_repartition_for_actor(etab, lea, "parent", id, hannah, &avec(vec![michael]))
        .await
        .is_err());
    let pp = ent
        .repartitions_for_actor(etab, prof, "prof")
        .await
        .unwrap();
    // Son professeur principal, qui le suit, continue de le voir.
    assert!(pp.campagnes[0].eleves.iter().any(|x| x.eleve_id == michael));
    assert!(
        ent.repartitions_for_actor(etab, dir, "direction")
            .await
            .unwrap()
            .campagnes[0]
            .annuaire
            .len()
            > 1
    );
}

#[tokio::test]
async fn donnees_de_demo_matiere_et_professeur_principal() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), cast.etablissement_id)
        .await
        .unwrap();
    for (prof, classe) in [(cast.profs[0].user_id, "4B"), (cast.profs[1].user_id, "5A")] {
        let (matiere, pp): (bool, bool) = sqlx::query_as(
            "SELECT s.matiere_id IS NOT NULL, s.professeur_principal FROM ent_service_enseignement s
               JOIN ent_classe c ON c.id = s.classe_id AND c.etablissement_id = s.etablissement_id
              WHERE s.etablissement_id = $1 AND s.prof_user_id = $2 AND c.code = $3 LIMIT 1",
        )
        .bind(cast.etablissement_id)
        .bind(prof)
        .bind(classe)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
        assert!(matiere && pp, "{classe}");
    }
    // Aucun cours de démo sans matière.
    let sans: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_cours WHERE etablissement_id = $1 AND matiere_id IS NULL",
    )
    .bind(cast.etablissement_id)
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    assert_eq!(sans, 0);
}
