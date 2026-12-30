//! Bascule d'année contre la base locale de test (feature `labo`) : montée par situation, contrôle
//! avant ouverture, reprise des réglages, régime programmé. Sans `ENT_DATABASE_URL`, ignorés.

use super::*;
use chrono::Duration;
use ent_auth::Role;
use ent_types::referentiel_admin::{ChoixMonteeDto, SituationMontee};
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    assert_local_postgres_url(&url).expect("ENT_DATABASE_URL doit être locale");
    let ent = PgEnt::connect(&url).await.expect("connect");
    ent.migrate().await.expect("migrate");
    let cast = ent.seed_labo_cast().await.expect("seed cast");
    Some((ent, cast))
}

fn direction(cast: &LaboCast) -> Acteur<'static> {
    Acteur {
        etablissement_id: cast.etablissement_id,
        user_id: cast.direction.user_id,
        role: Role::Direction.as_str(),
    }
}

async fn classe_de(ent: &PgEnt, etab: Uuid, annee: Uuid, code: &str) -> Uuid {
    sqlx::query_scalar(
        "SELECT id FROM ent_classe WHERE etablissement_id = $1 AND annee_id = $2 AND code = $3",
    )
    .bind(etab)
    .bind(annee)
    .bind(code)
    .fetch_one(ent.pool())
    .await
    .unwrap()
}

#[tokio::test]
async fn montee_triee_controle_et_reglages_repris() {
    let Some((ent, cast)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let e = cast.etablissement_id;
    let dir = direction(&cast);
    let annee = ent
        .ref_annees(&dir)
        .await
        .unwrap()
        .into_iter()
        .find(|a| a.courante)
        .unwrap();
    for sql in [
        "INSERT INTO eva_reglage (id, etablissement_id, annee_id, echelle) VALUES (gen_random_uuid(), $1, $2, 10)",
        "INSERT INTO ent_cdt_reglage (id, etablissement_id, annee_id, repere_charge) VALUES (gen_random_uuid(), $1, $2, 'strict')",
    ] {
        sqlx::query(sql).bind(e).bind(annee.id).execute(ent.pool()).await.unwrap();
    }
    // Une réduction du personnel et une remise exceptionnelle, avec un bénéficiaire chacune.
    for (code, nature) in [("PERS", "personnel"), ("EXC", "autre")] {
        let reduction: Uuid = sqlx::query_scalar(
            "INSERT INTO ent_fin_reduction (id, etablissement_id, annee_scolaire, code, libelle, nature, taux_bps)
             VALUES (gen_random_uuid(), $1, $2, $3, $3, $4, 1000) RETURNING id",
        )
        .bind(e)
        .bind(&annee.libelle)
        .bind(code)
        .bind(nature)
        .fetch_one(ent.pool())
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO ent_fin_reduction_eleve (id, etablissement_id, reduction_id, eleve_id)
             VALUES (gen_random_uuid(), $1, $2, $3)",
        )
        .bind(e)
        .bind(reduction)
        .bind(cast.eleve_lea_id)
        .execute(ent.pool())
        .await
        .unwrap();
    }
    let (suivante, r) = ent
        .ref_preparer_annee_suivante(&dir, annee.id, false)
        .await
        .unwrap();
    assert_eq!(r.reglages_crees, 4, "{r:?}");
    let reprises: Vec<(String, i64)> = sqlx::query_as(
        "SELECT r.code, count(b.id) FROM ent_fin_reduction r
           LEFT JOIN ent_fin_reduction_eleve b ON b.reduction_id = r.id
          WHERE r.etablissement_id = $1 AND r.annee_scolaire = $2 GROUP BY r.code ORDER BY r.code",
    )
    .bind(e)
    .bind(&suivante.libelle)
    .fetch_all(ent.pool())
    .await
    .unwrap();
    assert_eq!(
        reprises,
        vec![("EXC".to_string(), 0), ("PERS".to_string(), 1)]
    );
    let (_, encore) = ent
        .ref_preparer_annee_suivante(&dir, annee.id, false)
        .await
        .unwrap();
    assert_eq!(encore.reglages_crees, 0);
    let echelle: i32 = sqlx::query_scalar(
        "SELECT echelle::int FROM eva_reglage WHERE etablissement_id = $1 AND annee_id = $2",
    )
    .bind(e)
    .bind(suivante.id)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    assert_eq!(echelle, 10);

    let classe = |annee: Uuid, code: &'static str| classe_de(&ent, e, annee, code);
    let c4b = classe(annee.id, "4B").await;
    let s4b = classe(suivante.id, "4B").await;
    let s5a = classe(suivante.id, "5A").await;
    let corr = [(c4b, s5a)];

    let avant = ent.ref_controle_ouverture(&dir, suivante.id).await.unwrap();
    let sans_classe = |c: &ent_types::referentiel_admin::ControleOuvertureDto| {
        c.points
            .iter()
            .find(|p| p.code == "sans_classe")
            .map(|p| p.nombre)
            .unwrap_or(0)
    };
    assert!(sans_classe(&avant) > 0, "{avant:?}");

    let lignes = ent
        .ref_apercu_montee(&dir, annee.id, suivante.id, &corr)
        .await
        .unwrap();
    let lea = lignes
        .iter()
        .find(|l| l.eleve_id == cast.eleve_lea_id)
        .unwrap();
    assert_eq!(
        (lea.situation, lea.classe_proposee_id),
        (SituationMontee::Monte, Some(s5a))
    );
    // Sans classe d'arrivée choisie pour les autres classes : pas déplacés.
    assert!(lignes
        .iter()
        .any(|l| l.situation == SituationMontee::SansClasseArrivee));

    // Le conseil décide un redoublement : l'élève reste en 4B.
    let periode = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_note_periode (id, etablissement_id, code, libelle, date_debut, date_fin)
         VALUES ($1,$2,'T-bascule','Trimestre',$3,$3 + 60)",
    )
    .bind(periode)
    .bind(e)
    .bind(annee.date_debut)
    .execute(ent.pool())
    .await
    .unwrap();
    let conseil = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_conseil_classe (id, etablissement_id, classe, classe_id, periode_id, periode_libelle, jour, heure, created_by_user_id)
         VALUES ($1,$2,'4B',$3,$4,'T1',ent_aujourdhui_etab($2),'18:00',$5)",
    )
    .bind(conseil)
    .bind(e)
    .bind(c4b)
    .bind(periode)
    .bind(cast.direction.user_id)
    .execute(ent.pool())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_conseil_classe_dossier (id, etablissement_id, conseil_id, eleve_id, decision_code, decided_at, decided_by_user_id)
         VALUES (gen_random_uuid(),$1,$2,$3,'redoublement',now(),$4)",
    )
    .bind(e)
    .bind(conseil)
    .bind(cast.eleve_lea_id)
    .bind(cast.direction.user_id)
    .execute(ent.pool())
    .await
    .unwrap();
    let lignes = ent
        .ref_apercu_montee(&dir, annee.id, suivante.id, &corr)
        .await
        .unwrap();
    let lea = lignes
        .iter()
        .find(|l| l.eleve_id == cast.eleve_lea_id)
        .unwrap();
    assert_eq!(
        (lea.situation, lea.classe_proposee_id),
        (SituationMontee::Redouble, Some(s4b))
    );
    // Les camarades sans décision, dans une classe où le conseil a tranché, sont mis de côté.
    let de_4b: Vec<_> = lignes
        .iter()
        .filter(|l| l.classe_source_id == c4b)
        .collect();
    assert!(
        de_4b
            .iter()
            .any(|l| l.situation == SituationMontee::ADecider),
        "{de_4b:?}"
    );

    // Un choix fait à la main l'emporte.
    let camarade = de_4b
        .iter()
        .find(|l| l.situation == SituationMontee::ADecider)
        .unwrap()
        .eleve_id;
    let choix = [ChoixMonteeDto {
        eleve_id: camarade,
        classe_id: Some(s5a),
    }];
    let rapport = ent
        .ref_monter_avec_choix(&dir, annee.id, suivante.id, &corr, &choix, false)
        .await
        .unwrap();
    assert_eq!(rapport.a_creer, 2, "{rapport:?}");
    // Seule la classe choisie à la main est marquée (un réimport la gardera).
    let marques: Vec<Uuid> = sqlx::query_scalar(
        "SELECT eleve_id FROM ent_affectation WHERE annee_id = $1 AND choisie_a_la_main",
    )
    .bind(suivante.id)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(marques, vec![camarade]);
    let apres = ent.ref_controle_ouverture(&dir, suivante.id).await.unwrap();
    assert_eq!(sans_classe(&apres), sans_classe(&avant) - 2);

    assert_eq!(ent.ref_annuler_montee(&dir, suivante.id).await.unwrap(), 2);
    assert!(
        ent.ref_annuler_montee(&dir, annee.id).await.is_err(),
        "année ouverte : refusé"
    );
}

#[tokio::test]
async fn regime_demande_programme_a_la_rentree() {
    let Some((ent, cast)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let e = cast.etablissement_id;
    let eleve = cast.eleve_lea_id;
    sqlx::query("DELETE FROM ent_eleve_periode WHERE etablissement_id = $1 AND eleve_id = $2 AND kind = 'regime'")
        .bind(e).bind(eleve).execute(ent.pool()).await.unwrap();
    sqlx::query(
        "UPDATE ent_eleve SET regime = 'demi_pension' WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(e)
    .bind(eleve)
    .execute(ent.pool())
    .await
    .unwrap();
    let dossier = Uuid::new_v4();
    let periodes = || async {
        sqlx::query_as::<_, (String, chrono::NaiveDate, Option<chrono::NaiveDate>)>(
            "SELECT valeur, date_debut, date_fin FROM ent_eleve_periode
              WHERE etablissement_id = $1 AND eleve_id = $2 AND kind = 'regime' ORDER BY date_debut",
        )
        .bind(e).bind(eleve).fetch_all(ent.pool()).await.unwrap()
    };
    let fiche = || async {
        sqlx::query_scalar::<_, String>(
            "SELECT regime FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(e)
        .bind(eleve)
        .fetch_one(ent.pool())
        .await
        .unwrap()
    };
    let programmer = || async {
        let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), e)
            .await
            .unwrap();
        let r = crate::bascule_regime::programmer_tx(
            &mut tx,
            e,
            eleve,
            "2090-2091",
            Some("interne"),
            dossier,
            None,
        )
        .await
        .unwrap();
        tx.commit().await.unwrap();
        r
    };
    let debut = chrono::NaiveDate::from_ymd_opt(2090, 9, 1).unwrap();
    assert_eq!(programmer().await, Some(debut));
    assert_eq!(programmer().await, None, "rejouée : rien de plus");
    let p = periodes().await;
    assert_eq!(p.len(), 2, "{p:?}");
    assert_eq!(
        (p[0].0.as_str(), p[0].2),
        ("demi_pension", Some(debut - Duration::days(1)))
    );
    assert_eq!((p[1].0.as_str(), p[1].1, p[1].2), ("interne", debut, None));
    assert_eq!(fiche().await, "demi_pension", "la fiche attend l'ouverture");

    // Désistement : le changement programmé est retiré.
    let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), e)
        .await
        .unwrap();
    assert!(
        crate::bascule_regime::retirer_tx(&mut tx, e, eleve, dossier, None)
            .await
            .unwrap()
    );
    tx.commit().await.unwrap();
    let p = periodes().await;
    assert_eq!(p.len(), 1, "{p:?}");
    assert_eq!((p[0].0.as_str(), p[0].2), ("demi_pension", None));

    // Un changement saisi à la main avant la rentrée l'emporte sur la programmation.
    programmer().await;
    let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), e)
        .await
        .unwrap();
    let aujourdhui = domain_eleve::horloge::jour_paris();
    assert!(
        crate::bascule_regime::abandonner_apres_tx(&mut tx, e, eleve, aujourdhui)
            .await
            .unwrap()
    );
    tx.commit().await.unwrap();
    let p = periodes().await;
    assert_eq!((p.len(), p[0].2), (1, None), "{p:?}");

    // Reprogrammé puis année ouverte : la fiche suit.
    programmer().await;
    let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), e)
        .await
        .unwrap();
    crate::bascule_regime::appliquer_a_l_ouverture_tx(&mut tx, e, debut)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(fiche().await, "interne");
}

#[tokio::test]
async fn depart_validation_groupee_et_relances() {
    use crate::tests_inscriptions::{campagne, dir, labo};
    use ent_types::inscriptions::*;
    let Some((ent, c)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = c.etablissement_id;
    let (d, dr) = dir(&c);
    let camp = ent
        .creer_campagne_for_actor(
            etab,
            d,
            dr,
            &CampagneBody {
                pieces: vec![],
                ..campagne("reinscription", None)
            },
        )
        .await
        .unwrap();
    ent.ouvrir_campagne_for_actor(etab, d, dr, camp.id)
        .await
        .unwrap();
    // Reprise : un brouillon pour l'année suivante, une seule fois.
    let copie = ent
        .reprendre_campagne_for_actor(etab, d, dr, camp.id)
        .await
        .unwrap();
    assert_eq!(copie.statut, "brouillon");
    assert_ne!(copie.annee_cible, camp.annee_cible);
    assert_eq!(
        copie.regles.accord_responsables,
        camp.regles.accord_responsables
    );
    assert!(ent
        .reprendre_campagne_for_actor(etab, d, dr, camp.id)
        .await
        .is_err());
    // Ouverture programmée de la copie : rien avant la date, puis ouverte et refermée à ses dates.
    let jour = domain_eleve::horloge::jour_paris();
    sqlx::query("UPDATE ent_inscription_campagne SET date_ouverture = $2, date_cloture = $2 + 10 WHERE id = $1")
        .bind(copie.id)
        .bind(jour + chrono::Duration::days(1))
        .execute(ent.pool())
        .await
        .unwrap();
    ent.changer_statut_campagne_for_actor(etab, d, dr, copie.id, "planifiee")
        .await
        .unwrap();
    let statut = |id: Uuid| {
        let pool = ent.pool().clone();
        async move {
            sqlx::query_scalar::<_, String>(
                "SELECT statut FROM ent_inscription_campagne WHERE id = $1",
            )
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };
    ent.campagnes_programmees_tache(jour).await.unwrap();
    assert_eq!(statut(copie.id).await, "planifiee");
    ent.campagnes_programmees_tache(jour + chrono::Duration::days(1))
        .await
        .unwrap();
    assert_eq!(statut(copie.id).await, "ouverte");
    ent.campagnes_programmees_tache(jour + chrono::Duration::days(12))
        .await
        .unwrap();
    assert_eq!(statut(copie.id).await, "fermee");
    let tom = (c.parent_tom.user_id, Role::Parent.as_str());
    let lea = (c.parent_lea.user_id, Role::Parent.as_str());
    let de = |v: Vec<DossierDto>, eleve: Uuid| {
        v.into_iter().find(|x| x.eleve_id == Some(eleve)).unwrap()
    };

    // Départ annoncé, puis la famille revient dessus, puis l'annonce de nouveau.
    let draco = de(
        ent.reinscriptions_famille(etab, tom.0, tom.1)
            .await
            .unwrap(),
        c.eleve_tom_id,
    );
    let annonce = DepartBody {
        motif: "déménagement".into(),
        date_depart: None,
    };
    ent.annoncer_depart_famille(etab, tom.0, tom.1, draco.id, &annonce)
        .await
        .unwrap();
    assert_eq!(ent.departs_for_actor(etab, d, dr).await.unwrap().len(), 1);
    ent.annuler_depart_famille(etab, tom.0, tom.1, draco.id)
        .await
        .unwrap();
    assert!(ent.departs_for_actor(etab, d, dr).await.unwrap().is_empty());
    ent.annoncer_depart_famille(etab, tom.0, tom.1, draco.id, &annonce)
        .await
        .unwrap();
    let fiche = ent.departs_for_actor(etab, d, dr).await.unwrap().remove(0);
    assert_eq!(fiche.statut, "prepare");
    ent.confirmer_depart_for_actor(
        etab,
        d,
        dr,
        fiche.id,
        &DepartConfirmationBody {
            date_depart: domain_eleve::horloge::jour_paris(),
            motif_code: "demenagement".into(),
            accord_autre_titulaire: true,
            motif_sans_accord: None,
            etablissement_accueil: Some("Collège voisin".into()),
        },
    )
    .await
    .unwrap();
    ent.cocher_depart_for_actor(
        etab,
        d,
        dr,
        fiche.id,
        "certificat",
        &DepartLigneBody {
            statut: "fait".into(),
            motif: None,
        },
    )
    .await
    .unwrap();
    let fiche = ent.departs_for_actor(etab, d, dr).await.unwrap().remove(0);
    assert_eq!(fiche.statut, "confirme");
    assert!(
        fiche
            .lignes
            .iter()
            .any(|l| l.code == "certificat" && l.statut == "fait"),
        "{fiche:?}"
    );

    // Sortie saisie sur la fiche de l'élève (sans annonce) : la liste s'ouvre aussi, une seule fois.
    ent.sortir(domain_eleve::SortirEleve {
        etablissement_id: etab,
        eleve_id: c.eleve_lea_id,
        date_sortie: domain_eleve::horloge::jour_paris(),
        motif_sortie: Some("demenagement".into()),
        actor_user_id: Some(d.to_string()),
    })
    .await
    .unwrap();
    for _ in 0..2 {
        let fiches = ent.departs_for_actor(etab, d, dr).await.unwrap();
        let lea_fiches: Vec<_> = fiches
            .iter()
            .filter(|f| f.eleve_id == c.eleve_lea_id)
            .collect();
        assert_eq!(lea_fiches.len(), 1, "{fiches:?}");
        assert_eq!(lea_fiches[0].statut, "confirme");
        assert!(!lea_fiches[0].lignes.is_empty());
    }
    sqlx::query("UPDATE ent_eleve SET date_sortie = NULL, status = 'actif' WHERE id = $1")
        .bind(c.eleve_lea_id)
        .execute(ent.pool())
        .await
        .unwrap();
    assert!(ent
        .departs_for_actor(etab, d, dr)
        .await
        .unwrap()
        .iter()
        .all(|f| f.eleve_id != c.eleve_lea_id));

    // Validation groupée de la réinscription confirmée par l'autre famille.
    let harry = de(
        ent.reinscriptions_famille(etab, lea.0, lea.1)
            .await
            .unwrap(),
        c.eleve_lea_id,
    );
    ent.confirmer_reinscription_famille(
        etab,
        lea.0,
        lea.1,
        harry.id,
        &ConfirmationReinscriptionBody::default(),
    )
    .await
    .unwrap();
    let prets = ent
        .dossiers_prets_for_actor(etab, d, dr, camp.id)
        .await
        .unwrap();
    assert!(prets.iter().any(|p| p.dossier_id == harry.id), "{prets:?}");
    let lot = ent
        .valider_lot_dossiers_for_actor(
            etab,
            d,
            dr,
            camp.id,
            &LotValidationBody {
                dossiers: vec![harry.id],
            },
        )
        .await
        .unwrap();
    assert_eq!(lot.valides, 1, "{lot:?}");

    ent.relances_familles_for_actor(etab, d, dr).await.unwrap();
    ent.relancer_familles_for_actor(etab, d, dr, &RelanceFamillesBody { emails: vec![] })
        .await
        .unwrap();
}

/// Revue de sécurité : ni un payeur sans autorité ni un parent interdit ne sont écrits ; l'interdit
/// ne bloque pas la confirmation et ne reçoit plus de relance.
#[tokio::test]
async fn depart_et_relances_respectent_autorite_et_interdictions() {
    use crate::tests_inscriptions::{campagne, dir, labo};
    use ent_types::inscriptions::*;
    let Some((ent, c)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = c.etablissement_id;
    let (d, dr) = dir(&c);
    let camp = ent
        .creer_campagne_for_actor(etab, d, dr, &campagne("reinscription", None))
        .await
        .unwrap();
    ent.ouvrir_campagne_for_actor(etab, d, dr, camp.id)
        .await
        .unwrap();
    let tom = (c.parent_tom.user_id, Role::Parent.as_str());
    let email = |u: Uuid| {
        let pool = ent.pool_verif().clone();
        async move {
            sqlx::query_scalar::<_, String>("SELECT lower(email) FROM ent_user WHERE id = $1")
                .bind(u)
                .fetch_one(&pool)
                .await
                .unwrap()
        }
    };
    let mail_lea = email(c.parent_lea.user_id).await;
    // La mère de Léa paie aussi pour Draco, sans autorité parentale.
    let lien = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, user_id, lien, autorite_parentale)
         VALUES ($1, $2, $3, $4, 'autre', false)",
    )
    .bind(lien)
    .bind(etab)
    .bind(c.eleve_tom_id)
    .bind(c.parent_lea.user_id)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let recus = || {
        ent.mailer()
            .dry_run_corps()
            .iter()
            .filter(|m| {
                m.0.eq_ignore_ascii_case(&mail_lea) && m.1 == "Réinscription de votre enfant"
            })
            .count()
    };
    let draco = ent
        .reinscriptions_famille(etab, tom.0, tom.1)
        .await
        .unwrap()
        .into_iter()
        .find(|x| x.eleve_id == Some(c.eleve_tom_id))
        .unwrap();
    let annonce = DepartBody {
        motif: "déménagement".into(),
        date_depart: None,
    };
    ent.annoncer_depart_famille(etab, tom.0, tom.1, draco.id, &annonce)
        .await
        .unwrap();
    assert_eq!(recus(), 0, "payeur sans autorité");
    ent.annuler_depart_famille(etab, tom.0, tom.1, draco.id)
        .await
        .unwrap();

    // Titulaire : prévenue.
    sqlx::query("UPDATE ent_eleve_lien SET autorite_parentale = true WHERE id = $1")
        .bind(lien)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    ent.annoncer_depart_famille(etab, tom.0, tom.1, draco.id, &annonce)
        .await
        .unwrap();
    assert_eq!(recus(), 1);
    ent.annuler_depart_famille(etab, tom.0, tom.1, draco.id)
        .await
        .unwrap();
    let avant = recus();

    // Visée par une interdiction : plus rien, et la confirmation ne demande pas son accord.
    sqlx::query(
        "INSERT INTO ent_eleve_interdiction (id, etablissement_id, eleve_id, personne_id, objet, fondement, consigne, du, decide_par)
         SELECT $1, $2, $3, personne_id, ARRAY['communication'], 'decision_justice', 'essai', ent_aujourdhui_etab($2) - 1, $4
           FROM ent_eleve_lien WHERE id = $5",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(c.eleve_tom_id)
    .bind(d)
    .bind(lien)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    ent.annoncer_depart_famille(etab, tom.0, tom.1, draco.id, &annonce)
        .await
        .unwrap();
    assert_eq!(recus(), avant, "parent interdit");
    let fiche = ent.departs_for_actor(etab, d, dr).await.unwrap().remove(0);
    assert!(
        fiche.responsable_ecarte && !fiche.autorite_partagee,
        "{fiche:?}"
    );
    ent.confirmer_depart_for_actor(
        etab,
        d,
        dr,
        fiche.id,
        &DepartConfirmationBody {
            date_depart: domain_eleve::horloge::jour_paris(),
            motif_code: "demenagement".into(),
            accord_autre_titulaire: false,
            motif_sans_accord: None,
            etablissement_accueil: None,
        },
    )
    .await
    .unwrap();

    // Relance : un déposant interdit n'est plus relancé.
    let relance = || async {
        ent.relances_familles_for_actor(etab, d, dr)
            .await
            .unwrap()
            .iter()
            .map(|f| f.email.to_lowercase())
            .collect::<Vec<_>>()
    };
    let lea = (c.parent_lea.user_id, Role::Parent.as_str());
    let harry = ent
        .reinscriptions_famille(etab, lea.0, lea.1)
        .await
        .unwrap()
        .into_iter()
        .find(|x| x.eleve_id == Some(c.eleve_lea_id))
        .unwrap();
    // Un dossier à relancer : déposé par la mère de Léa, une pièce obligatoire manquante.
    sqlx::query("UPDATE ent_inscription_dossier SET deposant_email = $2, statut = 'incomplet' WHERE id = $1")
        .bind(harry.id)
        .bind(&mail_lea)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_inscription_piece (id, etablissement_id, dossier_id, code, libelle, statut, applicable, bloquante)
         VALUES ($1, $2, $3, 'assurance', 'Assurance', 'attendue', true, true)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(harry.id)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let avant = relance().await;
    assert!(avant.contains(&mail_lea), "{avant:?}");
    sqlx::query(
        "INSERT INTO ent_eleve_interdiction (id, etablissement_id, eleve_id, personne_id, objet, fondement, consigne, du, decide_par)
         SELECT DISTINCT ON (personne_id) gen_random_uuid(), $1, $2, personne_id, ARRAY['communication'], 'decision_justice', 'essai', ent_aujourdhui_etab($1) - 1, $3
           FROM ent_eleve_lien WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $4",
    )
    .bind(etab)
    .bind(c.eleve_lea_id)
    .bind(d)
    .bind(lea.0)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    assert!(!relance().await.contains(&mail_lea));
    // Le rappel d'une place ne part pas non plus vers un parent écarté ; levée, il part.
    let limite = domain_eleve::horloge::jour_paris() + Duration::days(2);
    let envois = || {
        ent.mailer()
            .dry_run_corps()
            .iter()
            .filter(|m| m.0.eq_ignore_ascii_case(&mail_lea) && m.1.starts_with("Place proposée"))
            .count()
    };
    assert!(ent
        .envoyer_rappel_place(etab, harry.id, limite)
        .await
        .is_err());
    assert_eq!(envois(), 0, "interdiction de communiquer");
    sqlx::query(
        "UPDATE ent_eleve_interdiction SET levee_le = now(), levee_par = $2 WHERE eleve_id = $1",
    )
    .bind(c.eleve_lea_id)
    .bind(d)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query("UPDATE ent_eleve_lien SET suspendu_le = now(), suspension_motif = 'essai' WHERE eleve_id = $1 AND user_id = $2")
        .bind(c.eleve_lea_id)
        .bind(lea.0)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(ent
        .envoyer_rappel_place(etab, harry.id, limite)
        .await
        .is_err());
    assert_eq!(envois(), 0, "lien suspendu");
    sqlx::query("UPDATE ent_eleve_lien SET suspendu_le = NULL WHERE eleve_id = $1")
        .bind(c.eleve_lea_id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    ent.envoyer_rappel_place(etab, harry.id, limite)
        .await
        .unwrap();
    assert_eq!(envois(), 1);
}

/// EQ065 et EQ071 : le déménagement suit les fiches sans écraser une adresse à soi ; les options de
/// l'année sont proposées pour la suivante sans toucher un choix déjà fait.
#[tokio::test]
async fn demenagement_et_options_reconduites() {
    use crate::tests_inscriptions::{dir, labo};
    use ent_types::dossier_foyers::{AdresseFoyerBody, AdresseSaisie};
    let Some((ent, c)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = c.etablissement_id;
    let (d, dr) = dir(&c);
    let pool = ent.pool_verif().clone();
    let foyer = c.foyer_lea_id;
    let demenager = |voie: &'static str, effet: chrono::NaiveDate| {
        let ent = &ent;
        async move {
            ent.foyer_demenager_for_actor(
                etab,
                d,
                dr,
                foyer,
                &AdresseFoyerBody {
                    adresse: AdresseSaisie {
                        voie: Some(voie.into()),
                        code_postal: Some("75001".into()),
                        commune_libelle: Some("Paris".into()),
                        ..Default::default()
                    },
                    usage: None,
                    date_effet: Some(effet),
                    personnes: None,
                },
            )
            .await
            .unwrap()
        }
    };
    let jour = domain_eleve::horloge::jour_paris();
    // Trois membres : les responsables de Tom et de Léa et l'élève.
    let ajoutes = sqlx::query(
        "INSERT INTO ent_foyer_membre (id, etablissement_id, foyer_id, personne_id, du)
         SELECT gen_random_uuid(), $1, $2, p.id, ent_aujourdhui() - 400 FROM (
             SELECT id FROM ent_personne
              WHERE etablissement_id = $1 AND fusionnee_dans IS NULL
                AND NOT EXISTS (SELECT 1 FROM ent_foyer_membre m WHERE m.personne_id = ent_personne.id)
              ORDER BY id LIMIT 3) p",
    )
    .bind(etab)
    .bind(foyer)
    .execute(&pool)
    .await
    .unwrap();
    assert!(ajoutes.rows_affected() > 1);
    let membres: Vec<Uuid> = sqlx::query_scalar(
        "SELECT personne_id FROM ent_foyer_membre WHERE foyer_id = $1 AND au IS NULL ORDER BY personne_id",
    )
    .bind(foyer)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert!(!membres.is_empty());
    sqlx::query("UPDATE ent_personne SET adresse = NULL WHERE id = ANY($1)")
        .bind(&membres)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM ent_foyer_adresse WHERE foyer_id = $1")
        .bind(foyer)
        .execute(&pool)
        .await
        .unwrap();
    let e = demenager("1 rue Ancienne", jour - Duration::days(30)).await;
    assert_eq!(e.fiches_mises_a_jour, membres.len() as i64);
    sqlx::query("UPDATE ent_personne SET adresse = 'Boîte postale 7' WHERE id = $1")
        .bind(membres[0])
        .execute(&pool)
        .await
        .unwrap();
    let e = demenager("2 rue Neuve", jour).await;
    assert_eq!(e.fiches_mises_a_jour, membres.len() as i64 - 1);
    let adresses: Vec<String> =
        sqlx::query_scalar("SELECT adresse FROM ent_personne WHERE id = ANY($1) ORDER BY id")
            .bind(&membres)
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(adresses[0], "Boîte postale 7");
    assert!(
        adresses[1..]
            .iter()
            .all(|a| a == "2 rue Neuve, 75001 Paris"),
        "{adresses:?}"
    );

    // Options : une offre reconduite sous le même code, une disparue, une du tronc commun.
    let source: Uuid = sqlx::query_scalar(
        "SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante",
    )
    .bind(etab)
    .fetch_one(&pool)
    .await
    .unwrap();
    let cible = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_annee_scolaire (id, etablissement_id, libelle, date_debut, date_fin, courante)
         VALUES ($1, $2, '2091-2092', '2091-09-01', '2092-07-05', false)",
    )
    .bind(cible)
    .bind(etab)
    .execute(&pool)
    .await
    .unwrap();
    let eleve = c.eleve_lea_id;
    for (code, modalite, suivie) in [
        ("LATIN", "option_facultative", true),
        ("GREC", "option_facultative", false),
        ("MATHS", "commun", true),
    ] {
        for (annee, existe) in [(source, true), (cible, suivie)] {
            if !existe {
                continue;
            }
            sqlx::query(
                "INSERT INTO ent_offre_enseignement (id, etablissement_id, annee_id, code, libelle, modalite)
                 VALUES ($1, $2, $3, $4, $4, $5)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(annee)
            .bind(code)
            .bind(modalite)
            .execute(&pool)
            .await
            .unwrap();
        }
        sqlx::query(
            "INSERT INTO ent_eleve_enseignement (id, etablissement_id, annee_id, eleve_id, offre_id, etat, debut_le)
             SELECT gen_random_uuid(), $1, $2, $3, id, 'accepte', ent_aujourdhui() FROM ent_offre_enseignement
              WHERE etablissement_id = $1 AND annee_id = $2 AND code = $4",
        )
        .bind(etab)
        .bind(source)
        .bind(eleve)
        .bind(code)
        .execute(&pool)
        .await
        .unwrap();
    }
    for attendu in [1, 0] {
        let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), etab)
            .await
            .unwrap();
        let n = crate::options_reconduites::reconduire_enseignements_tx(
            &mut tx,
            etab,
            eleve,
            cible,
            None,
            Some(d),
        )
        .await
        .unwrap();
        tx.commit().await.unwrap();
        assert_eq!(n, attendu);
    }
    let choisis: Vec<String> = sqlx::query_scalar(
        "SELECT o.code FROM ent_eleve_enseignement e JOIN ent_offre_enseignement o ON o.id = e.offre_id
          WHERE e.eleve_id = $1 AND e.annee_id = $2 AND e.etat = 'choisi'",
    )
    .bind(eleve)
    .bind(cible)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(choisis, ["LATIN"]);
}
