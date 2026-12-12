//! Socle 47, lot PI3 : calcul, valeurs, porte unique et instantanés figés. Scénarios contre la base locale de test (feature `labo`).

use super::*;
use crate::pilotage_pi3::*;
use crate::tests_paie_rh1::donner;
use chrono::{Duration, NaiveDate};
use domain_eleve::pilotage::Diffusion;
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    Some((ent, cast))
}

fn cel(m1: Option<Uuid>, m2: Option<Uuid>, base: i64) -> CelluleCalculee {
    CelluleCalculee {
        modalite_1: m1,
        modalite_2: m2,
        numerateur: base as f64,
        denominateur: None,
        effectif_base: base,
        effectif_complement: None,
        incomplet: false,
        fiabilite_pct: Some(100),
    }
}

async fn modalite(ent: &PgEnt, etab: Uuid, axe: &str, code: &str) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO pil_modalite (id, etablissement_id, axe_code, code, libelle, valide_du) VALUES ($1,$2,$3,$4,$4,'2020-01-01')")
        .bind(id).bind(etab).bind(axe).bind(code).execute(ent.pool_verif()).await.unwrap();
    id
}

#[tokio::test]
async fn calcul_diffusion_porte_unique_et_instantane() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let dir = cast.direction.user_id;
    donner(&ent, etab, dir, &["pilotage.lire", "pilotage.parametrer"]).await;
    let (annee,): (Uuid,) = sqlx::query_as("SELECT ent_assurer_annee($1, ent_aujourdhui())")
        .bind(etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let (debut_annee,): (NaiveDate,) =
        sqlx::query_as("SELECT date_debut FROM ent_annee_scolaire WHERE id = $1")
            .bind(annee)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    let mut lundi = debut_annee + Duration::days(10);
    while lundi.format("%u").to_string() != "1" {
        lundi += Duration::days(1);
    }
    let p1 = ent
        .pilotage_periode_assurer(
            etab,
            dir,
            "direction",
            annee,
            "semaine",
            lundi,
            lundi + Duration::days(6),
        )
        .await
        .unwrap();
    let p2 = ent
        .pilotage_periode_assurer(
            etab,
            dir,
            "direction",
            annee,
            "semaine",
            lundi + Duration::days(7),
            lundi + Duration::days(13),
        )
        .await
        .unwrap();
    let (n6, n5, n4) = (
        modalite(&ent, etab, "niv", "6e").await,
        modalite(&ent, etab, "niv", "5e").await,
        modalite(&ent, etab, "niv", "4e").await,
    );
    let (da, db_) = (
        modalite(&ent, etab, "div", "A").await,
        modalite(&ent, etab, "div", "B").await,
    );
    let code = "effectifs.au_jour";

    // Un seul axe : la petite case est masquée, les autres publiées ; une cellule masquée ne rend aucun nombre.
    let calcul = ent
        .pilotage_ecrire_calcul(
            etab,
            code,
            p1,
            "demande",
            &[
                cel(Some(n6), None, 4),
                cel(Some(n5), None, 40),
                cel(Some(n4), None, 35),
                cel(None, None, 79),
            ],
        )
        .await
        .unwrap();
    let v = ent
        .pilotage_valeur(etab, dir, "direction", code, p1)
        .await
        .unwrap();
    assert_eq!(v.len(), 4);
    let par = |m: Option<Uuid>| {
        v.iter()
            .find(|x| x.modalite_1 == m && x.modalite_2.is_none())
            .unwrap()
    };
    assert_eq!(par(Some(n6)).diffusion, Diffusion::MasquePrimaire);
    assert!(par(Some(n6)).numerateur.is_none() && par(Some(n6)).effectif_base.is_none());
    assert_eq!(
        (par(Some(n5)).diffusion, par(Some(n5)).effectif_base),
        (Diffusion::Publiable, Some(40))
    );
    assert_eq!(par(None).numerateur, Some(79.0));
    // Idempotent : recalculer remplace les cellules sans en ajouter.
    let calcul2 = ent
        .pilotage_ecrire_calcul(
            etab,
            code,
            p1,
            "nuit",
            &[
                cel(Some(n6), None, 4),
                cel(Some(n5), None, 41),
                cel(Some(n4), None, 35),
                cel(None, None, 80),
            ],
        )
        .await
        .unwrap();
    assert_ne!(calcul, calcul2);
    let v = ent
        .pilotage_valeur(etab, dir, "direction", code, p1)
        .await
        .unwrap();
    assert_eq!(v.len(), 4);
    assert_eq!(
        v.iter()
            .find(|x| x.modalite_1 == Some(n5))
            .unwrap()
            .effectif_base,
        Some(41)
    );
    assert!(
        ent.pilotage_ecrire_calcul(
            etab,
            code,
            p1,
            "nuit",
            &[cel(None, None, 1), cel(None, None, 2)]
        )
        .await
        .is_err(),
        "cellule en double"
    );
    assert!(ent
        .pilotage_ecrire_calcul(etab, code, p1, "magie", &[cel(None, None, 1)])
        .await
        .is_err());

    // Un seuil relevé depuis le calcul joue aussitôt à la lecture (sans recalcul).
    ent.pilotage_parametrer(etab, dir, "direction", code, false, Some(50))
        .await
        .unwrap();
    let v = ent
        .pilotage_valeur(etab, dir, "direction", code, p1)
        .await
        .unwrap();
    assert_eq!(
        v.iter()
            .find(|x| x.modalite_1 == Some(n5))
            .unwrap()
            .diffusion,
        Diffusion::MasquePrimaire
    );
    assert_eq!(
        v.iter().find(|x| x.modalite_1.is_none()).unwrap().diffusion,
        Diffusion::Publiable,
        "80 ≥ 50"
    );
    ent.pilotage_parametrer(etab, dir, "direction", code, false, Some(5))
        .await
        .unwrap();

    // Deux axes : masquage secondaire, aucune ligne ni colonne n'a une seule case masquée.
    ent.pilotage_ecrire_calcul(
        etab,
        code,
        p2,
        "nuit",
        &[
            cel(Some(n6), Some(da), 4),
            cel(Some(n6), Some(db_), 30),
            cel(Some(n5), Some(da), 25),
            cel(Some(n5), Some(db_), 40),
        ],
    )
    .await
    .unwrap();
    let g = ent
        .pilotage_valeur(etab, dir, "direction", code, p2)
        .await
        .unwrap();
    let etat = |a: Uuid, b: Uuid| {
        g.iter()
            .find(|x| x.modalite_1 == Some(a) && x.modalite_2 == Some(b))
            .unwrap()
            .diffusion
    };
    assert_eq!(etat(n6, da), Diffusion::MasquePrimaire);
    for ligne in [n6, n5] {
        let n = [da, db_]
            .iter()
            .filter(|c| etat(ligne, **c).masquee())
            .count();
        assert_ne!(n, 1, "ligne");
    }
    for col in [da, db_] {
        let n = [n6, n5].iter().filter(|l| etat(**l, col).masquee()).count();
        assert_ne!(n, 1, "colonne");
    }
    assert!(g
        .iter()
        .filter(|x| x.diffusion.masquee())
        .all(|x| x.numerateur.is_none() && x.effectif_base.is_none()));

    // Source incomplète : « incomplet », jamais une valeur lissée (R-PI8).
    let p3 = ent
        .pilotage_periode_assurer(
            etab,
            dir,
            "direction",
            annee,
            "semaine",
            lundi + Duration::days(14),
            lundi + Duration::days(20),
        )
        .await
        .unwrap();
    let mut inc = cel(None, None, 90);
    inc.incomplet = true;
    ent.pilotage_ecrire_calcul(etab, code, p3, "nuit", &[inc])
        .await
        .unwrap();
    let v = ent
        .pilotage_valeur(etab, dir, "direction", code, p3)
        .await
        .unwrap();
    assert_eq!(
        (v[0].diffusion, v[0].numerateur),
        (Diffusion::Incomplet, None)
    );
    // Effectif nul : sans objet.
    ent.pilotage_ecrire_calcul(etab, code, p3, "nuit", &[cel(None, None, 0)])
        .await
        .unwrap();
    assert_eq!(
        ent.pilotage_valeur(etab, dir, "direction", code, p3)
            .await
            .unwrap()[0]
            .diffusion,
        Diffusion::SansObjet
    );

    // Période plus fine que la période minimale de l'indicateur : refusée (entrées : mois minimum).
    assert!(ent
        .pilotage_ecrire_calcul(
            etab,
            "effectifs.entrees",
            p1,
            "nuit",
            &[cel(None, None, 20)]
        )
        .await
        .is_err());
    // Indicateur inconnu ; droit de lecture ; indicateur masqué par l'établissement.
    assert!(ent
        .pilotage_ecrire_calcul(etab, "inconnu.x", p1, "nuit", &[cel(None, None, 20)])
        .await
        .is_err());
    assert!(matches!(
        ent.pilotage_valeur(etab, cast.parent_lea.user_id, "parent", code, p1)
            .await,
        Err(EntDbError::Forbidden)
    ));
    ent.pilotage_parametrer(etab, dir, "direction", "effectifs.moyen", true, None)
        .await
        .unwrap();
    assert!(ent
        .pilotage_valeur(etab, dir, "direction", "effectifs.moyen", p1)
        .await
        .is_err());

    // File « à recalculer » : marquée, listée, vidée par le calcul.
    ent.pilotage_marquer_a_recalculer(etab, code, p2)
        .await
        .unwrap();
    ent.pilotage_marquer_a_recalculer(etab, code, p2)
        .await
        .unwrap();
    assert_eq!(
        ent.pilotage_a_recalculer(etab, 10).await.unwrap(),
        vec![(code.to_string(), p2)]
    );
    ent.pilotage_ecrire_calcul(
        etab,
        code,
        p2,
        "evenement",
        &[
            cel(Some(n6), Some(da), 4),
            cel(Some(n6), Some(db_), 30),
            cel(Some(n5), Some(da), 25),
            cel(Some(n5), Some(db_), 40),
        ],
    )
    .await
    .unwrap();
    assert!(ent
        .pilotage_a_recalculer(etab, 10)
        .await
        .unwrap()
        .is_empty());

    // Instantané : copie figée, aucune valeur pour une cellule masquée, ni modification ni suppression.
    assert!(matches!(
        ent.pilotage_instantane_figer(etab, cast.cpe.user_id, "cpe", "mois_arrete", p1, "x")
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(ent
        .pilotage_instantane_figer(etab, dir, "direction", "inconnue", p1, "x")
        .await
        .is_err());
    assert!(ent
        .pilotage_instantane_figer(etab, dir, "direction", "constat", p1, "  ")
        .await
        .is_err());
    let vide = ent
        .pilotage_periode_assurer(
            etab,
            dir,
            "direction",
            annee,
            "semaine",
            lundi + Duration::days(21),
            lundi + Duration::days(27),
        )
        .await
        .unwrap();
    assert!(
        ent.pilotage_instantane_figer(etab, dir, "direction", "constat", vide, "rien")
            .await
            .is_err(),
        "aucune valeur"
    );
    let inst = ent
        .pilotage_instantane_figer(
            etab,
            dir,
            "direction",
            "constat",
            p1,
            "Constat de la semaine",
        )
        .await
        .unwrap();
    let lignes: Vec<(String, Option<f64>)> = sqlx::query_as(
        "SELECT diffusion, numerateur::float8 FROM pil_instantane_valeur WHERE etablissement_id = $1 AND instantane_id = $2 ORDER BY diffusion",
    ).bind(etab).bind(inst).fetch_all(ent.pool_verif()).await.unwrap();
    assert_eq!(lignes.len(), 4);
    assert!(
        lignes
            .iter()
            .all(|(d, n)| (d == "publiable") == n.is_some()),
        "pas de valeur pour une cellule masquée"
    );
    assert!(
        sqlx::query("UPDATE pil_instantane SET libelle = 'x' WHERE id = $1")
            .bind(inst)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM pil_instantane_valeur WHERE instantane_id = $1")
            .bind(inst)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(sqlx::query(
        "UPDATE pil_instantane_valeur SET numerateur = 1 WHERE instantane_id = $1"
    )
    .bind(inst)
    .execute(ent.pool_verif())
    .await
    .is_err());
    // Un nouveau calcul ne touche pas l'instantané figé.
    ent.pilotage_ecrire_calcul(etab, code, p1, "nuit", &[cel(None, None, 999)])
        .await
        .unwrap();
    let (n,): (i64,) =
        sqlx::query_as("SELECT count(*) FROM pil_instantane_valeur WHERE instantane_id = $1")
            .bind(inst)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(n, 4);
}
