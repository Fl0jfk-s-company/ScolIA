//! L26, dernières gardes avant d'effacer : l'élève revenu, la durée allongée, deux personnes par défaut, l'élève protégé masqué.
//!
//! Élèves tous inventés, sortis il y a vingt ans. Les lots sont posés déjà validés : c'est l'instant de l'exécution qu'on éprouve.

use super::*;
use crate::conservation_socles::ExecuteurSocles;
use crate::tests_rgpd_g7::regles_validees;
use chrono::NaiveDate;
use uuid::Uuid;

const DIR: &str = "direction";

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    Some(crate::tests_rls_stricte::labo_selon_mode(&url, |e| e.install_mail_dry_run()).await)
}

async fn exec(ent: &PgEnt, sql: &str, ids: &[Uuid]) {
    let mut q = sqlx::query(sql);
    for i in ids {
        q = q.bind(i);
    }
    q.execute(ent.pool_verif())
        .await
        .unwrap_or_else(|e| panic!("{e} : {sql}"));
}

/// Ancien élève, sorti en 2006.
async fn ancien(ent: &PgEnt, etab: Uuid, nom: &str) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status) VALUES ($1, $2, $3, 'Ancien', 'inscrit')")
        .bind(id)
        .bind(etab)
        .bind(nom)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    // La base refuse de réécrire une scolarité : l'essai suspend ses gardes le temps de poser ce passé.
    let mut tx = ent.pool_verif().begin().await.unwrap();
    for sql in [
        "SET LOCAL session_replication_role = replica",
        "DELETE FROM ent_eleve_scolarisation WHERE eleve_id = $1",
        "INSERT INTO ent_eleve_scolarisation (id, etablissement_id, eleve_id, date_entree, motif_entree, date_sortie, motif_sortie, source, cloture_le)
         SELECT gen_random_uuid(), etablissement_id, id, '2002-09-01', 'premiere_inscription', '2006-07-04', 'fin_de_cycle', 'reprise', now()
           FROM ent_eleve WHERE id = $1",
        "UPDATE ent_eleve SET statut = 'sorti' WHERE id = $1",
    ] {
        let q = sqlx::query(sql);
        let q = if sql.contains("$1") { q.bind(id) } else { q };
        q.execute(&mut *tx).await.unwrap_or_else(|e| panic!("{e} : {sql}"));
    }
    tx.commit().await.unwrap();
    id
}

/// Règle courte et validée pour les dossiers : un an d'utilité, dix ans de conservation.
async fn regle(ent: &PgEnt, etab: Uuid, par: Uuid) {
    exec(ent, "UPDATE cons_regle SET etat = 'remplacee' WHERE etablissement_id = $1 AND categorie_code = 'scol.dossier' AND etat = 'validee'", &[etab]).await;
    exec(
        ent,
        "INSERT INTO cons_regle (id, etablissement_id, categorie_code, version, utilite_mois, intermediaire_mois, sort_final, visa_exige,
                                 version_catalogue, etat, valide_par_compte_id, valide_le)
         VALUES (gen_random_uuid(), $1, 'scol.dossier', 900, 12, 120, 'tri', false, 'essai', 'validee', $2, now())",
        &[etab, par],
    )
    .await;
}

/// Lot déjà validé par deux personnes, avec tout ce qui est arrivé à échéance.
async fn lot_valide(ent: &PgEnt, cast: &LaboCast, jour: NaiveDate) -> Uuid {
    let etab = cast.etablissement_id;
    ent.conservation_recenser(etab, jour).await.unwrap();
    ent.conservation_realigner(etab, jour).await.unwrap();
    ent.conservation_passer_en_intermediaire(etab, jour)
        .await
        .unwrap();
    let lot = ent
        .conservation_proposer_lot_systeme(etab, "scol.dossier", jour)
        .await
        .unwrap()
        .expect("lot")
        .id;
    for c in [cast.admin.user_id, cast.direction.user_id] {
        exec(
            ent,
            "INSERT INTO cons_lot_validation (id, etablissement_id, lot_id, par_compte_id, par_personne_id)
             VALUES (gen_random_uuid(), $1, $2, $3, gen_random_uuid())",
            &[etab, lot, c],
        )
        .await;
    }
    exec(
        ent,
        "UPDATE cons_lot SET etat = 'valide' WHERE etablissement_id = $1 AND id = $2",
        &[etab, lot],
    )
    .await;
    lot
}

async fn nom(ent: &PgEnt, eleve: Uuid) -> String {
    sqlx::query_scalar("SELECT nom FROM ent_eleve WHERE id = $1")
        .bind(eleve)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
}

/// `(état de l'échéance, a encore des dates)`
async fn echeance(ent: &PgEnt, eleve: Uuid) -> (String, bool) {
    sqlx::query_as("SELECT etat, sort_le IS NOT NULL FROM cons_echeance WHERE objet_id = $1 AND categorie_code = 'scol.dossier'")
        .bind(eleve)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
}

async fn raison(ent: &PgEnt, lot: Uuid, eleve: Uuid) -> (String, Option<String>) {
    sqlx::query_as(
        "SELECT resultat, resultat_raison FROM cons_lot_objet WHERE lot_id = $1 AND objet_id = $2",
    )
    .bind(lot)
    .bind(eleve)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap()
}

/// Revenus **après** la validation du lot, chacun d'une façon différente et sans que personne n'ait déclaré de retour.
#[tokio::test]
async fn l26_eleve_revenu_n_est_jamais_efface() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    regle(&ent, etab, cast.direction.user_id).await;
    let parti = ancien(&ent, etab, "Parti").await;
    let scolarise = ancien(&ent, etab, "Scolarise").await;
    let futur = ancien(&ent, etab, "Futur").await;
    let candidat = ancien(&ent, etab, "Candidat").await;
    let homonyme = ancien(&ent, etab, "Homonyme").await;
    let lot = lot_valide(&ent, &cast, jour).await;

    // De nouveau scolarisé aujourd'hui.
    exec(&ent, "INSERT INTO ent_eleve_scolarisation (id, etablissement_id, eleve_id, date_entree, motif_entree)
                VALUES (gen_random_uuid(), $1, $2, ent_aujourdhui_etab($1), 'retour')", &[etab, scolarise]).await;
    // Réinscrit pour une année qui n'a pas commencé.
    let annee = Uuid::new_v4();
    exec(
        &ent,
        "INSERT INTO ent_annee_scolaire (id, etablissement_id, libelle, date_debut, date_fin)
                VALUES ($1, $2, '2090-2091', '2090-09-01', '2091-07-05')",
        &[annee, etab],
    )
    .await;
    exec(&ent, "INSERT INTO ent_eleve_inscription (id, etablissement_id, eleve_id, scolarisation_id, annee_id, etat)
                SELECT gen_random_uuid(), $1, $2, s.id, $3, 'prevue' FROM ent_eleve_scolarisation s WHERE s.eleve_id = $2",
         &[etab, futur, annee]).await;
    // Un dossier d'inscription rattaché, un autre à son seul nom et à sa naissance.
    let campagne = Uuid::new_v4();
    exec(&ent, "INSERT INTO ent_inscription_campagne (id, etablissement_id, annee_id, nature, libelle, annee_cible)
                VALUES ($1, $2, $3, 'reinscription', 'Essai', '2090-2091')", &[campagne, etab, annee]).await;
    exec(&ent, "INSERT INTO ent_inscription_dossier (id, etablissement_id, campagne_id, nature, statut, eleve_id, eleve_nom, eleve_prenom)
                VALUES (gen_random_uuid(), $1, $3, 'reinscription', 'deposee', $2, 'Candidat', 'Ancien')", &[etab, candidat, campagne]).await;
    let mut tx = ent.pool_verif().begin().await.unwrap();
    sqlx::query("SET LOCAL session_replication_role = replica")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("UPDATE ent_eleve SET date_naissance = '1990-05-06' WHERE id = $1")
        .bind(homonyme)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    exec(&ent, "INSERT INTO ent_inscription_dossier (id, etablissement_id, campagne_id, nature, statut, eleve_nom, eleve_prenom, eleve_date_naissance)
                VALUES (gen_random_uuid(), $1, $2, 'admission', 'deposee', 'HOMONYME', 'ancien', '1990-05-06')", &[etab, campagne]).await;

    let ex = ExecuteurSocles::new(ent.pool().clone());
    let cr = ent.conservation_executer_lot(etab, lot, &ex).await.unwrap();
    assert_eq!((cr.anonymises, cr.refuses), (1, 4), "{cr:?}");
    assert_eq!(nom(&ent, parti).await, "Ancien élève");
    for (e, n) in [
        (scolarise, "Scolarise"),
        (futur, "Futur"),
        (candidat, "Candidat"),
        (homonyme, "Homonyme"),
    ] {
        assert_eq!(nom(&ent, e).await, n);
        assert_eq!(
            raison(&ent, lot, e).await,
            ("refuse".into(), Some("eleve_revenu".into())),
            "{n}"
        );
    }
    // Ils sortent de la conservation : ni date, ni lot suivant.
    ent.conservation_realigner(etab, jour).await.unwrap();
    for e in [scolarise, futur, candidat, homonyme] {
        assert_eq!(echeance(&ent, e).await, ("actif".into(), false));
    }
    assert!(ent
        .conservation_proposer_lot_systeme(etab, "scol.dossier", jour)
        .await
        .unwrap()
        .is_none());
}

/// Une durée allongée vaut pour ce qui attend déjà, lot validé compris ; une durée raccourcie ne fait rien toute seule.
#[tokio::test]
async fn l26_duree_allongee_repousse_echeances_et_lots() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    regle(&ent, etab, cast.direction.user_id).await;
    let eleve = ancien(&ent, etab, "Attend").await;
    let lot = lot_valide(&ent, &cast, jour).await;
    let passe = |mois: i32| {
        let ent = &ent;
        async move {
            exec(ent, &format!("UPDATE cons_regle SET intermediaire_mois = {mois}, version = version + 1 WHERE etablissement_id = $1 AND categorie_code = 'scol.dossier' AND etat = 'validee'"), &[etab]).await;
        }
    };
    // La règle change alors que le lot est prêt, sans que rien d'autre ne soit passé : l'exécution le voit seule.
    passe(600).await;
    let ex = ExecuteurSocles::new(ent.pool().clone());
    let cr = ent.conservation_executer_lot(etab, lot, &ex).await.unwrap();
    assert_eq!((cr.anonymises, cr.refuses), (0, 1));
    assert_eq!(nom(&ent, eleve).await, "Attend");
    assert_eq!(
        raison(&ent, lot, eleve).await.1.as_deref(),
        Some("duree_non_atteinte")
    );
    let sort = || async {
        sqlx::query_scalar::<_, Option<NaiveDate>>(
            "SELECT sort_le FROM cons_echeance WHERE objet_id = $1",
        )
        .bind(eleve)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
    };
    ent.conservation_realigner(etab, jour).await.unwrap();
    assert_eq!(sort().await, NaiveDate::from_ymd_opt(2057, 7, 4));
    // Raccourcie : la date déjà donnée tient (R-RG39).
    passe(1).await;
    ent.conservation_realigner(etab, jour).await.unwrap();
    assert_eq!(sort().await, NaiveDate::from_ymd_opt(2057, 7, 4));

    // Lot encore ouvert : l'objet le quitte dès que la durée s'allonge.
    let autre = ancien(&ent, etab, "Ouvert").await;
    let lot = lot_valide(&ent, &cast, jour).await;
    passe(600).await;
    assert_eq!(ent.conservation_realigner(etab, jour).await.unwrap(), 1);
    let (retire, etat): (bool, String) = sqlx::query_as(
        "SELECT o.retire_le IS NOT NULL, e.etat FROM cons_lot_objet o JOIN cons_echeance e ON e.objet_id = o.objet_id
          WHERE o.lot_id = $1 AND o.objet_id = $2",
    )
    .bind(lot)
    .bind(autre)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!((retire, etat.as_str()), (true, "intermediaire"));

    // Une règle « conservation définitive » arrête aussi ce qui était prévu pour disparaître.
    let dernier = ancien(&ent, etab, "Definitif").await;
    passe(120).await;
    exec(&ent, "UPDATE cons_lot SET etat = 'annule', annule_le = now(), annule_par_compte_id = $2, annule_motif = 'essai' WHERE etablissement_id = $1 AND etat = 'valide'",
         &[etab, cast.admin.user_id]).await;
    let lot = lot_valide(&ent, &cast, jour).await;
    exec(&ent, "UPDATE cons_regle SET sort_final = 'conservation_definitive' WHERE etablissement_id = $1 AND categorie_code = 'scol.dossier' AND etat = 'validee'", &[etab]).await;
    let cr = ent.conservation_executer_lot(etab, lot, &ex).await.unwrap();
    assert_eq!((cr.anonymises, cr.refuses), (0, 1));
    assert_eq!(
        raison(&ent, lot, dernier).await.1.as_deref(),
        Some("regle_changee")
    );
}

/// Notes, justificatifs, stages : deux personnes par défaut ; une seule si l'établissement le décide. Jamais pour un dossier d'élève.
#[tokio::test]
async fn l26_deux_personnes_par_defaut() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    regles_validees(&ent, &cast, &["eva.note", "vs.justificatif"]).await;
    regle(&ent, etab, dir).await;
    ancien(&ent, etab, "Dossier").await;
    let poser = |cat: &'static str, objet: &'static str| {
        let ent = &ent;
        async move {
            exec(ent, &format!(
                "INSERT INTO cons_echeance (id, etablissement_id, categorie_code, objet_type, objet_id, fait_generateur_le, intermediaire_le, sort_le, regle_version, etat)
                 VALUES (gen_random_uuid(), $1, '{cat}', '{objet}', gen_random_uuid(), '2000-01-01', '2001-01-01', '2002-01-01', 1, 'intermediaire')"), &[etab]).await;
        }
    };
    poser("eva.note", "annee_eleve").await;
    poser("vs.justificatif", "annee_eleve").await;
    let requises = |cat: &'static str| {
        let ent = &ent;
        async move {
            ent.conservation_proposer_lot_systeme(etab, cat, jour)
                .await
                .unwrap()
                .expect("lot")
                .validations_requises
        }
    };
    assert_eq!(requises("eva.note").await, 2);
    ent.acces_reglage_modifier(etab, dir, DIR, "suppression_deux_personnes", 0)
        .await
        .unwrap();
    assert_eq!(requises("vs.justificatif").await, 1);
    ent.conservation_recenser(etab, jour).await.unwrap();
    ent.conservation_passer_en_intermediaire(etab, jour)
        .await
        .unwrap();
    assert_eq!(requises("scol.dossier").await, 2);
}

/// Le nom d'un élève à confidentialité renforcée reste masqué à qui ne peut pas ouvrir sa fiche ; la relecture laisse une trace à
/// son nom. Un paquet d'archives qui le contient ne se constitue pas sans ce droit.
#[tokio::test]
async fn l26_eleve_protege_masque_et_trace() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    regle(&ent, etab, cast.direction.user_id).await;
    let visible = ancien(&ent, etab, "Visible").await;
    let cache = ancien(&ent, etab, "Cache").await;
    exec(&ent, "INSERT INTO ent_eleve_confidentialite (id, etablissement_id, eleve_id, motif_scelle, du, decide_par)
                VALUES (gen_random_uuid(), $1, $2, 'enc:v1:essai', '2020-01-01', $3)",
         &[etab, cache, cast.admin.user_id]).await;
    ent.conservation_recenser(etab, jour).await.unwrap();
    ent.conservation_passer_en_intermediaire(etab, jour)
        .await
        .unwrap();
    let lot = ent
        .conservation_proposer_lot_systeme(etab, "scol.dossier", jour)
        .await
        .unwrap()
        .expect("lot")
        .id;
    // Un personnel qui relit et verse, sans le droit d'ouvrir la fiche des élèves protégés.
    let compte = cast.administratifs[0].user_id;
    let droit = |action| crate::droits_repo::Droit {
        action,
        portee: ent_auth::Portee::Etablissement,
        cibles: vec![],
    };
    let role = ent
        .creer_role_for_actor(
            etab,
            cast.admin.user_id,
            "admin",
            crate::droits_repo::RoleSaisie {
                nom: format!("Archiviste {}", &Uuid::new_v4().simple().to_string()[..6]),
                description: None,
                modele: None,
                droits: vec![
                    droit(ent_auth::Action::ConservationLotsValider),
                    droit(ent_auth::Action::ConservationVisaSaisir),
                ],
            },
        )
        .await
        .expect("rôle");
    ent.attribuer_role_for_actor(etab, cast.admin.user_id, "admin", role.id, compte, None)
        .await
        .expect("attribution");
    let e = ent
        .conservation_echantillon_page(etab, compte, "personnel", lot)
        .await
        .unwrap();
    let nom_de = |id| {
        e.objets
            .iter()
            .find(|o| o.objet_id == id)
            .unwrap()
            .libelle
            .clone()
    };
    assert_eq!(nom_de(visible), "Visible Ancien");
    assert_eq!(nom_de(cache), "Élève protégé");
    for eleve in [visible, cache] {
        let traces: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM acc_trace WHERE sujet_eleve_id = $1 AND acteur_compte_id = $2",
        )
        .bind(eleve)
        .bind(compte)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
        assert_eq!(traces, 1);
    }

    for c in [cast.admin.user_id, cast.direction.user_id] {
        exec(&ent, "INSERT INTO cons_lot_validation (id, etablissement_id, lot_id, par_compte_id, par_personne_id)
                    VALUES (gen_random_uuid(), $1, $2, $3, gen_random_uuid())", &[etab, lot, c]).await;
    }
    exec(
        &ent,
        "UPDATE cons_lot_objet SET a_verser = true WHERE lot_id = $1",
        &[lot],
    )
    .await;
    exec(
        &ent,
        "UPDATE cons_lot SET etat = 'valide' WHERE id = $1",
        &[lot],
    )
    .await;
    let demande = ent_types::conservation::PreparerVersementReq {
        lot_id: Some(lot),
        annee_id: None,
        service: "Archives".into(),
    };
    let refus = ent
        .archives_preparer(etab, compte, "personnel", &demande)
        .await
        .unwrap_err()
        .to_string();
    assert!(
        refus.contains("direction") && !refus.contains("Cache"),
        "{refus}"
    );
    let v = ent
        .archives_preparer(etab, cast.direction.user_id, DIR, &demande)
        .await
        .unwrap();
    assert_eq!(v.objets, 2);

    // Un des deux revient avant l'envoi : ce paquet ne part plus.
    exec(&ent, "INSERT INTO ent_eleve_scolarisation (id, etablissement_id, eleve_id, date_entree, motif_entree)
                VALUES (gen_random_uuid(), $1, $2, ent_aujourdhui_etab($1), 'retour')", &[etab, visible]).await;
    ent.conservation_realigner(etab, jour).await.unwrap();
    assert!(ent
        .archives_paquet(etab, cast.direction.user_id, DIR, v.id)
        .await
        .is_err());
}
