//! Courriers et convocations : droits, pré-remplissage et réglage, contre la base locale de test.

use super::*;
use crate::courriers::CibleCourrier;
use chrono::NaiveDate;
use ent_courriers::{composer, modele, Reglage};
use uuid::Uuid;

async fn connecter() -> Option<PgEnt> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    assert_local_postgres_url(&url).expect("ENT_DATABASE_URL doit être locale");
    let ent = PgEnt::connect(&url).await.expect("connect");
    ent.migrate().await.expect("migrate");
    Some(ent)
}

async fn compte(ent: &PgEnt, etab: Uuid, role: &str) -> Uuid {
    let email = format!("courriers-{role}-{}@ent.local", Uuid::new_v4().simple());
    ent.register_user(
        &email,
        "MotDePasse-C0-Aa9!",
        Some("Direction Test"),
        etab,
        role,
    )
    .await
    .expect("compte")
    .id
}

async fn eleve(ent: &PgEnt, etab: Uuid, nom: &str, classe: &str) -> Uuid {
    eleve_ne_le(ent, etab, nom, classe, "2013-05-02").await
}

async fn eleve_ne_le(ent: &PgEnt, etab: Uuid, nom: &str, classe: &str, naissance: &str) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, classe, date_naissance)
         VALUES ($1, $2, $3, 'Lou', 'actif', $4, $5::text::date)",
    )
    .bind(id)
    .bind(etab)
    .bind(nom)
    .bind(classe)
    .bind(naissance)
    .execute(ent.pool())
    .await
    .unwrap();
    id
}

async fn parent(ent: &PgEnt, etab: Uuid, eleve: Uuid, nom: &str, adresse: &str) -> Uuid {
    let user = compte(ent, etab, "parent").await;
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, prenom, civilite, adresse, user_id) VALUES ($1, $2, $3, 'Camille', 'mme', $4, $5)")
        .bind(id)
        .bind(etab)
        .bind(nom)
        .bind(adresse)
        .bind(user)
        .execute(ent.pool())
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, user_id, personne_id, lien) VALUES ($1, $2, $3, $4, $5, 'mere')")
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(eleve)
        .bind(user)
        .bind(id)
        .execute(ent.pool())
        .await
        .unwrap();
    id
}

fn cible(eleve: Uuid) -> CibleCourrier {
    CibleCourrier {
        eleve_id: Some(eleve),
        ..CibleCourrier::default()
    }
}

#[tokio::test]
async fn prepare_adresse_le_courrier_au_responsable_et_cloisonne() {
    let Some(ent) = connecter().await else { return };
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    let dir = compte(&ent, a, "direction").await;
    let e = eleve(&ent, a, "Martin", "5B").await;
    parent(&ent, a, e, "Martin", "3 rue des Lilas\n75012 Paris").await;
    let m = modele("convocation_entretien_famille").unwrap();

    let p = ent
        .courrier_preparer_for_actor(a, dir, "direction", m, &cible(e))
        .await
        .unwrap();
    assert_eq!(p.champs["eleve"], "Lou MARTIN");
    assert_eq!(p.champs["classe"], "5B");
    assert_eq!(
        p.destinataire,
        vec!["Madame Camille MARTIN", "3 rue des Lilas", "75012 Paris"]
    );
    // Seuls les champs du document sortent.
    assert!(!p.champs.contains_key("naissance") && !p.champs.contains_key("responsables"));

    // Ni un autre établissement ni une famille.
    let dir_b = compte(&ent, b, "direction").await;
    assert!(ent
        .courrier_preparer_for_actor(b, dir_b, "direction", m, &cible(e))
        .await
        .is_err());
    let famille = compte(&ent, a, "parent").await;
    assert!(matches!(
        ent.courrier_preparer_for_actor(a, famille, "parent", m, &cible(e))
            .await,
        Err(EntDbError::Forbidden)
    ));
}

#[tokio::test]
async fn une_adresse_protegee_n_est_jamais_ecrite() {
    let Some(ent) = connecter().await else { return };
    let a = Uuid::new_v4();
    let dir = compte(&ent, a, "direction").await;
    let e = eleve(&ent, a, "Durand", "4A").await;
    let p1 = parent(&ent, a, e, "Durand", "1 impasse Secrète\n69000 Lyon").await;
    sqlx::query("INSERT INTO ent_adresse_protegee (id, etablissement_id, personne_id, adresse, origine) VALUES ($1, $2, $3, 'enc:v1:x', 'saisie')")
        .bind(Uuid::new_v4())
        .bind(a)
        .bind(p1)
        .execute(ent.pool())
        .await
        .unwrap();
    for code in ["avis_absence", "fiche_signalement_absenteisme"] {
        let p = ent
            .courrier_preparer_for_actor(a, dir, "direction", modele(code).unwrap(), &cible(e))
            .await
            .unwrap();
        let tout = format!("{p:?}");
        assert!(!tout.contains("Secrète"), "{code} : {tout}");
        assert!(p.destinataires[0].adresse_protegee);
    }
}

#[tokio::test]
async fn absences_et_retards_de_la_periode_remplissent_les_tableaux() {
    let Some(ent) = connecter().await else { return };
    let a = Uuid::new_v4();
    let dir = compte(&ent, a, "direction").await;
    let e = eleve(&ent, a, "Petit", "3C").await;
    sqlx::query("INSERT INTO ent_absence_motif (code, libelle) VALUES ('non_justifiee', 'Non justifiée') ON CONFLICT DO NOTHING")
        .execute(ent.pool())
        .await
        .ok();
    let motif: String =
        sqlx::query_scalar("SELECT code FROM ent_absence_motif ORDER BY code LIMIT 1")
            .fetch_one(ent.pool())
            .await
            .unwrap();
    for (jour, statut) in [
        ("2026-11-03", "a_traiter"),
        ("2026-11-05", "justifiee"),
        ("2026-11-06", "annulee_present"),
    ] {
        sqlx::query("INSERT INTO ent_absence (id, etablissement_id, eleve_id, debut, fin, motif, statut) VALUES ($1, $2, $3, $4::date, $4::date, $5, $6)")
            .bind(Uuid::new_v4())
            .bind(a)
            .bind(e)
            .bind(jour)
            .bind(&motif)
            .bind(statut)
            .execute(ent.pool())
            .await
            .unwrap();
    }
    let mut c = cible(e);
    c.du = NaiveDate::from_ymd_opt(2026, 11, 1);
    c.au = NaiveDate::from_ymd_opt(2026, 11, 30);
    let avis = ent
        .courrier_preparer_for_actor(a, dir, "direction", modele("avis_absence").unwrap(), &c)
        .await
        .unwrap();
    assert_eq!(
        avis.tables["absences"],
        vec![vec!["03/11/2026".to_string(), String::new(), String::new()]]
    );
    let releve = ent
        .courrier_preparer_for_actor(a, dir, "direction", modele("releve_absences").unwrap(), &c)
        .await
        .unwrap();
    assert_eq!(
        releve.tables["absences"].len(),
        2,
        "le « présent finalement » n'apparaît nulle part"
    );
    assert_eq!(releve.champs["periode"], "du 01/11/2026 au 30/11/2026");
}

#[tokio::test]
async fn liste_de_classe_complete_et_composable() {
    let Some(ent) = connecter().await else { return };
    let a = Uuid::new_v4();
    let dir = compte(&ent, a, "direction").await;
    for n in ["Zola", "Aubert"] {
        eleve(&ent, a, n, "6A").await;
    }
    let m = modele("liste_classe").unwrap();
    let c = CibleCourrier {
        classe: Some("6A".into()),
        ..CibleCourrier::default()
    };
    let p = ent
        .courrier_preparer_for_actor(a, dir, "direction", m, &c)
        .await
        .unwrap();
    assert_eq!(p.champs["effectif"], "2");
    assert_eq!(p.tables["eleves"][0][1], "AUBERT");
    assert_eq!(p.tables["eleves"][0].len(), m.tables[0].colonnes.len());
    let v = ent_courriers::Valeurs {
        champs: p.champs,
        tables: p.tables,
    };
    composer(m, &v, &Reglage::default()).expect("composition");
}

#[tokio::test]
async fn le_reglage_reste_dans_son_etablissement_et_exige_le_droit() {
    let Some(ent) = connecter().await else { return };
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    let admin = compte(&ent, a, "admin").await;
    let admin_b = compte(&ent, b, "admin").await;
    let prof = compte(&ent, a, "prof").await;
    let m = modele("convocation_entretien_famille").unwrap();
    let r = Reglage {
        corps: None,
        ajout: Some("Parking rue des Écoles.".into()),
    };
    assert!(matches!(
        ent.courrier_regler_for_actor(a, prof, "prof", m, &r).await,
        Err(EntDbError::Forbidden)
    ));
    ent.courrier_regler_for_actor(a, admin, "admin", m, &r)
        .await
        .unwrap();
    let lu = ent
        .courrier_reglage_for_actor(a, admin, "admin", m)
        .await
        .unwrap();
    assert_eq!(lu.ajout.as_deref(), Some("Parking rue des Écoles."));
    let autre = ent
        .courrier_reglage_for_actor(b, admin_b, "admin", m)
        .await
        .unwrap();
    assert!(autre.ajout.is_none());
    // Un texte qui retire une mention obligatoire est refusé.
    let sans = Reglage {
        corps: Some("Venez.".into()),
        ajout: None,
    };
    assert!(ent
        .courrier_regler_for_actor(a, admin, "admin", m, &sans)
        .await
        .is_err());
    // Effacer les deux textes revient au texte fourni.
    ent.courrier_regler_for_actor(a, admin, "admin", m, &Reglage::default())
        .await
        .unwrap();
    assert!(ent
        .courrier_reglage_for_actor(a, admin, "admin", m)
        .await
        .unwrap()
        .ajout
        .is_none());
}

#[tokio::test]
async fn radiation_reprend_les_dates_de_la_fiche() {
    let Some(ent) = connecter().await else { return };
    let a = Uuid::new_v4();
    let dir = compte(&ent, a, "direction").await;
    let e = eleve(&ent, a, "Durand", "4A").await;
    sqlx::query("UPDATE ent_eleve SET date_entree = '2024-09-02', date_sortie = '2027-03-15', motif_sortie = 'demenagement' WHERE id = $1")
        .bind(e)
        .execute(ent.pool())
        .await
        .unwrap();
    let m = modele("certificat_radiation").unwrap();

    let p = ent
        .courrier_preparer_for_actor(a, dir, "direction", m, &cible(e))
        .await
        .unwrap();
    assert_eq!(p.champs["date_radiation"], "15/03/2027");
    assert_eq!(p.champs["entree"], "02/09/2024");
    assert_eq!(p.champs["motif"], "Déménagement");
}

/// Facture émise d'un foyer, avec une ligne pour l'élève, une échéance et un règlement ; `payeur` : compte d'une personne.
async fn facture(
    ent: &PgEnt,
    etab: Uuid,
    eleve: Uuid,
    numero: &str,
    centimes: i64,
    payeur: Option<Uuid>,
) {
    let foyer = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_foyer (id, etablissement_id) VALUES ($1, $2)")
        .bind(foyer)
        .bind(etab)
        .execute(ent.pool())
        .await
        .unwrap();
    let entite: Uuid = sqlx::query_scalar(
        "INSERT INTO ent_fin_entite_facturation (id, etablissement_id, libelle) VALUES ($1, $2, 'OGEC')
         ON CONFLICT (etablissement_id) DO UPDATE SET libelle = EXCLUDED.libelle RETURNING id",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    let compte = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_fin_compte (id, etablissement_id, entite_facturation_id, type_debiteur, personne_id, foyer_id, libelle_facturation, origine)
         VALUES ($1, $2, $3, CASE WHEN $4::uuid IS NULL THEN 'foyer' ELSE 'personne' END, $4, $5, 'Compte', 'manuel')",
    )
    .bind(compte)
    .bind(etab)
    .bind(entite)
    .bind(payeur)
    .bind(foyer)
    .execute(ent.pool())
    .await
    .unwrap();
    let f = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_fac_facture (id, etablissement_id, foyer_id, compte_id, numero, libelle, statut, total_centimes, emise_at)
         VALUES ($1, $2, $3, $4, $5, 'Scolarité', 'brouillon', $6, NULL)",
    )
    .bind(f)
    .bind(etab)
    .bind(foyer)
    .bind(compte)
    .bind(numero)
    .bind(centimes)
    .execute(ent.pool())
    .await
    .unwrap();
    sqlx::query("INSERT INTO ent_fac_ligne (id, etablissement_id, facture_id, eleve_id, libelle, montant_unitaire_centimes) VALUES ($1, $2, $3, $4, 'Scolarité', $5)")
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(f)
        .bind(eleve)
        .bind(centimes)
        .execute(ent.pool())
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_fac_echeance (id, etablissement_id, facture_id, rang, libelle, montant_centimes, date_echeance) VALUES ($1, $2, $3, 1, 'Octobre', $4, '2026-10-05')")
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(f)
        .bind(centimes)
        .execute(ent.pool())
        .await
        .unwrap();
    sqlx::query("UPDATE ent_fac_facture SET statut = 'emise', emise_at = now() WHERE id = $1")
        .bind(f)
        .execute(ent.pool())
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_fac_encaissement (id, etablissement_id, facture_id, montant_centimes, moyen, encaisse_at) VALUES ($1, $2, $3, $4, 'cheque', '2026-10-07T10:00:00Z')")
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(f)
        .bind(centimes)
        .execute(ent.pool())
        .await
        .unwrap();
}

#[tokio::test]
async fn frais_d_un_eleve_sans_les_pieces_de_l_autre_parent() {
    let Some(ent) = connecter().await else { return };
    let a = Uuid::new_v4();
    let dir = compte(&ent, a, "direction").await;
    let e = eleve(&ent, a, "Petit", "6C").await;
    let mere = parent(&ent, a, e, "Petit", "1 rue A\n75001 Paris").await;
    let pere = parent(&ent, a, e, "Grand", "2 rue B\n75002 Paris").await;
    facture(&ent, a, e, "F-MERE", 123_450, Some(mere)).await;
    facture(&ent, a, e, "F-PERE", 50_000, Some(pere)).await;
    let cible = CibleCourrier {
        eleve_id: Some(e),
        destinataire_id: Some(mere),
        au: NaiveDate::from_ymd_opt(2026, 12, 31),
        ..CibleCourrier::default()
    };

    let m = modele("echeancier_paiement").unwrap();
    let p = ent
        .courrier_preparer_for_actor(a, dir, "direction", m, &cible)
        .await
        .unwrap();
    assert_eq!(
        p.tables["echeances"],
        vec![vec!["05/10/2026", "Octobre", "F-MERE", "1 234,50 €"]]
    );
    assert_eq!(p.champs["total_du"], "1 234,50 €");

    let m = modele("attestation_frais_payes").unwrap();
    let p = ent
        .courrier_preparer_for_actor(a, dir, "direction", m, &cible)
        .await
        .unwrap();
    assert_eq!(
        p.tables["reglements"],
        vec![vec!["07/10/2026", "Chèque", "F-MERE", "1 234,50 €"]]
    );
    assert_eq!(p.champs["total_regle"], "1 234,50 €");
    assert_eq!(p.champs["annee_civile"], "2026");

    let m = modele("situation_compte").unwrap();
    let p = ent
        .courrier_preparer_for_actor(a, dir, "direction", m, &cible)
        .await
        .unwrap();
    assert_eq!(
        p.tables["factures"],
        vec![vec!["F-MERE", "1 234,50 €", "1 234,50 €", "0,00 €"]]
    );
    assert_eq!(p.champs["total_regle"], "1 234,50 €");
    assert_eq!(p.champs["reste"], "0,00 €");

    // L'accord d'étalement laisse son calendrier vide ; le mandat désigne le payeur retenu, jamais son IBAN.
    let m = modele("accord_etalement").unwrap();
    let p = ent
        .courrier_preparer_for_actor(a, dir, "direction", m, &cible)
        .await
        .unwrap();
    assert!(!p.tables.contains_key("echeances"));
    let m = modele("mandat_prelevement").unwrap();
    let p = ent
        .courrier_preparer_for_actor(a, dir, "direction", m, &cible)
        .await
        .unwrap();
    assert!(p.champs["debiteur"].contains("PETIT"));
    assert!(p.champs["adresse_debiteur"].contains("1 rue A"));

    // Sans droit sur la facturation, rien ne sort.
    let prof = compte(&ent, a, "prof").await;
    assert!(ent
        .courrier_preparer_for_actor(a, prof, "prof", m, &cible)
        .await
        .is_err());
}

#[tokio::test]
async fn un_compte_sans_nom_affiche_prepare_quand_meme() {
    let Some(ent) = connecter().await else {
        return;
    };
    let etab = Uuid::new_v4();
    let email = format!("courriers-sans-nom-{}@ent.local", Uuid::new_v4().simple());
    let dir = ent
        .register_user(&email, "MotDePasse-C0-Aa9!", None, etab, "direction")
        .await
        .expect("compte")
        .id;
    let m = modele("liste_classe").expect("modèle");
    let cible = CibleCourrier {
        classe: Some("3C".into()),
        ..CibleCourrier::default()
    };
    ent.courrier_preparer_for_actor(etab, dir, "direction", m, &cible)
        .await
        .expect("préparation sans nom affiché");
}

#[tokio::test]
async fn sans_profil_l_en_tete_porte_le_nom_de_l_etablissement() {
    let Some(ent) = connecter().await else { return };
    let a = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_etablissement (id, slug, nom) VALUES ($1, $2, 'Collège Sainte-Marie')",
    )
    .bind(a)
    .bind(format!("e-{}", a.simple()))
    .execute(ent.pool())
    .await
    .unwrap();
    let h = ent.habillage_documents(a).await.unwrap();
    assert_eq!(h.etablissement, "Collège Sainte-Marie");
}

#[tokio::test]
async fn un_eleve_majeur_ne_recoit_pas_les_pieces_adressees_a_un_parent() {
    let Some(ent) = connecter().await else { return };
    let a = Uuid::new_v4();
    let dir = compte(&ent, a, "direction").await;
    let e = eleve_ne_le(&ent, a, "Petit", "TG1", "2005-01-10").await;
    let mere = parent(&ent, a, e, "Petit", "1 rue A\n75001 Paris").await;
    let lui = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, prenom, eleve_id) VALUES ($1, $2, 'Petit', 'Lou', $3)")
        .bind(lui)
        .bind(a)
        .bind(e)
        .execute(ent.pool())
        .await
        .unwrap();
    facture(&ent, a, e, "F-MERE", 123_450, Some(mere)).await;
    facture(&ent, a, e, "F-LUI", 50_000, Some(lui)).await;
    facture(&ent, a, e, "F-FOYER", 70_000, None).await;
    let mut cible = CibleCourrier {
        eleve_id: Some(e),
        au: NaiveDate::from_ymd_opt(2026, 12, 31),
        ..CibleCourrier::default()
    };
    let m = modele("echeancier_paiement").unwrap();
    let p = ent
        .courrier_preparer_for_actor(a, dir, "direction", m, &cible)
        .await
        .unwrap();
    assert_eq!(
        p.tables["echeances"],
        vec![vec!["05/10/2026", "Octobre", "F-LUI", "500,00 €"]]
    );
    assert_eq!(p.destinataire[0], "Lou PETIT");
    // Les pièces de la mère, quand on les demande, partent à la mère.
    cible.destinataire_id = Some(mere);
    let p = ent
        .courrier_preparer_for_actor(a, dir, "direction", m, &cible)
        .await
        .unwrap();
    assert_eq!(
        p.tables["echeances"],
        vec![vec!["05/10/2026", "Octobre", "F-MERE", "1 234,50 €"]]
    );
    assert_eq!(p.destinataire[0], "Madame Camille PETIT");
}

/// Parents séparés : ni l'adresse de l'autre sur le contrat, ni les pièces du compte de son foyer.
#[tokio::test]
async fn rien_de_l_autre_parent_sur_un_contrat_ni_un_echeancier() {
    let Some(ent) = connecter().await else { return };
    let a = Uuid::new_v4();
    let dir = compte(&ent, a, "direction").await;
    let e = eleve(&ent, a, "Petit", "6C").await;
    let mere = parent(&ent, a, e, "Petit", "1 rue A\n75001 Paris").await;
    let pere = parent(&ent, a, e, "Grand", "2 rue B\n75002 Paris").await;
    facture(&ent, a, e, "F-FOYER-MERE", 70_000, None).await;
    sqlx::query(
        "UPDATE ent_eleve_lien SET est_payeur = true,
                foyer_id = (SELECT foyer_id FROM ent_fac_facture WHERE etablissement_id = $1 LIMIT 1)
          WHERE etablissement_id = $1 AND personne_id = $2",
    )
    .bind(a)
    .bind(mere)
    .execute(ent.pool())
    .await
    .unwrap();
    let pour = |d: Option<Uuid>| CibleCourrier {
        eleve_id: Some(e),
        destinataire_id: d,
        au: NaiveDate::from_ymd_opt(2026, 12, 31),
        ..CibleCourrier::default()
    };
    let m = modele("echeancier_paiement").unwrap();
    let p = ent
        .courrier_preparer_for_actor(a, dir, "direction", m, &pour(Some(pere)))
        .await
        .unwrap();
    assert!(p.tables["echeances"].is_empty(), "{:?}", p.tables);
    let p = ent
        .courrier_preparer_for_actor(a, dir, "direction", m, &pour(Some(mere)))
        .await
        .unwrap();
    assert_eq!(p.tables["echeances"].len(), 1);

    // Être du même foyer ne suffit pas : sans payer ni avoir le partage, aucun détail.
    let proche = parent(&ent, a, e, "Proche", "1 rue A\n75001 Paris").await;
    sqlx::query(
        "UPDATE ent_eleve_lien SET foyer_id = (SELECT foyer_id FROM ent_fac_facture WHERE etablissement_id = $1 LIMIT 1)
          WHERE etablissement_id = $1 AND personne_id = $2",
    )
    .bind(a)
    .bind(proche)
    .execute(ent.pool())
    .await
    .unwrap();
    let p = ent
        .courrier_preparer_for_actor(a, dir, "direction", m, &pour(Some(proche)))
        .await
        .unwrap();
    assert!(p.tables["echeances"].is_empty(), "{:?}", p.tables);
    sqlx::query(
        "INSERT INTO ent_eleve_lien_finance (lien_id, etablissement_id, partage_finances)
         SELECT id, etablissement_id, true FROM ent_eleve_lien WHERE etablissement_id = $1 AND personne_id = $2",
    )
    .bind(a)
    .bind(proche)
    .execute(ent.pool())
    .await
    .unwrap();
    let p = ent
        .courrier_preparer_for_actor(a, dir, "direction", m, &pour(Some(proche)))
        .await
        .unwrap();
    assert_eq!(p.tables["echeances"].len(), 1, "partage ouvert");
    // La suite ne concerne que les deux parents.
    sqlx::query("DELETE FROM ent_eleve_lien WHERE etablissement_id = $1 AND personne_id = $2")
        .bind(a)
        .bind(proche)
        .execute(ent.pool())
        .await
        .unwrap();

    let m = modele("contrat_scolarisation").unwrap();
    let r = ent
        .courrier_preparer_for_actor(a, dir, "direction", m, &pour(Some(pere)))
        .await
        .unwrap()
        .champs["responsables"]
        .clone();
    assert!(
        r.contains("PETIT") && r.contains("2 rue B") && !r.contains("1 rue A"),
        "{r}"
    );
    let r = ent
        .courrier_preparer_for_actor(a, dir, "direction", m, &pour(None))
        .await
        .unwrap()
        .champs["responsables"]
        .clone();
    assert!(!r.contains("rue"), "{r}");
    // Même adresse : elle figure pour les deux.
    sqlx::query("UPDATE ent_personne SET adresse = E'1 rue A\\n75001 Paris' WHERE id = $1")
        .bind(pere)
        .execute(ent.pool())
        .await
        .unwrap();
    let r = ent
        .courrier_preparer_for_actor(a, dir, "direction", m, &pour(None))
        .await
        .unwrap()
        .champs["responsables"]
        .clone();
    assert_eq!(r.matches("1 rue A").count(), 2, "{r}");
}

/// Le motif d'une punition ne se lit que dans un document de discipline : jamais par la case « Motif » d'un billet.
#[tokio::test]
async fn une_punition_ne_se_lit_pas_dans_un_document_d_assiduite() {
    let Some(ent) = connecter().await else { return };
    let a = Uuid::new_v4();
    let dir = compte(&ent, a, "direction").await;
    let e = eleve(&ent, a, "Petit", "6C").await;
    let (type_id, punition) = (Uuid::new_v4(), Uuid::new_v4());
    sqlx::query("INSERT INTO ent_dis_punition_type (id, etablissement_id, nature, libelle) VALUES ($1, $2, 'devoir_supplementaire', 'Devoir')")
        .bind(type_id)
        .bind(a)
        .execute(ent.pool())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_dis_punition (id, etablissement_id, numero, eleve_id, type_id, nature, motif_famille, motif_interne, echeance, donnee_par)
         VALUES ($1, $2, 'PUN-2026-0001', $3, $4, 'devoir_supplementaire', 'Insolence', 'Note interne', '2026-10-05', $5)",
    )
    .bind(punition)
    .bind(a)
    .bind(e)
    .bind(type_id)
    .bind(dir)
    .execute(ent.pool())
    .await
    .unwrap();
    let cible = CibleCourrier {
        eleve_id: Some(e),
        punition_id: Some(punition),
        ..CibleCourrier::default()
    };
    let billet = ent
        .courrier_preparer_for_actor(a, dir, "direction", modele("billet").unwrap(), &cible)
        .await
        .unwrap();
    assert!(!billet.champs.contains_key("motif"), "{:?}", billet.champs);
    let avis = modele("avis_punition").unwrap();
    let p = ent
        .courrier_preparer_for_actor(a, dir, "direction", avis, &cible)
        .await
        .unwrap();
    assert_eq!(
        (p.champs["punition"].as_str(), p.champs["motif"].as_str()),
        ("Devoir", "Insolence")
    );
    // Pas de retenue : aucune date de retenue, l'échéance accompagne le travail.
    assert_eq!(p.champs["travail"], "à rendre le 05/10/2026");
    assert!(!p.champs.contains_key("date"), "{:?}", p.champs);
}

#[tokio::test]
async fn un_eleve_protege_n_apparait_qu_a_qui_est_habilite() {
    let Some(ent) = connecter().await else { return };
    let a = Uuid::new_v4();
    let dir = compte(&ent, a, "direction").await;
    let secretariat = compte(&ent, a, "administratif").await;
    let e = eleve(&ent, a, "Cache", "4B").await;
    eleve(&ent, a, "Visible", "4B").await;
    parent(&ent, a, e, "Cache", "9 rue Discrète\n75009 Paris").await;
    sqlx::query(
        "INSERT INTO ent_eleve_confidentialite (id, etablissement_id, eleve_id, motif_scelle, mesures, du)
         VALUES (gen_random_uuid(), $1, $2, 'enc:v1:test', ARRAY['hors_annuaire'], ent_aujourdhui() - 1)",
    )
    .bind(a)
    .bind(e)
    .execute(ent.pool())
    .await
    .unwrap();
    let classe = CibleCourrier {
        classe: Some("4B".into()),
        ..CibleCourrier::default()
    };

    let certificat = modele("certificat_radiation").unwrap();
    assert!(ent
        .courrier_preparer_for_actor(a, secretariat, "administratif", certificat, &cible(e))
        .await
        .is_err());
    assert!(ent
        .courrier_preparer_for_actor(a, dir, "direction", certificat, &cible(e))
        .await
        .is_ok());

    let appel = modele("appel_secours").unwrap();
    let p = ent
        .courrier_preparer_for_actor(a, secretariat, "administratif", appel, &classe)
        .await
        .unwrap();
    let texte = format!("{:?}", p.tables["eleves"]);
    assert!(
        !texte.contains("CACHE") && texte.contains("VISIBLE"),
        "{texte}"
    );
    assert!(texte.contains("1 élève(s) non affiché(s)"), "{texte}");
    assert_eq!(p.champs["effectif"], "2");
    let p = ent
        .courrier_preparer_for_actor(a, dir, "direction", appel, &classe)
        .await
        .unwrap();
    assert!(format!("{:?}", p.tables["eleves"]).contains("CACHE"));

    let etiquettes = modele("etiquettes_adresses").unwrap();
    let p = ent
        .courrier_preparer_for_actor(a, secretariat, "administratif", etiquettes, &classe)
        .await
        .unwrap();
    assert!(p.tables["adresses"].is_empty(), "{:?}", p.tables);
}

/// « Période » d'une aide n'est pas la période des absences : elle reste à saisir.
#[tokio::test]
async fn la_periode_des_absences_ne_remplit_que_les_documents_d_assiduite() {
    let Some(ent) = connecter().await else { return };
    let a = Uuid::new_v4();
    let dir = compte(&ent, a, "direction").await;
    let e = eleve(&ent, a, "Petit", "6C").await;
    let m = modele("reponse_aide").unwrap();
    let p = ent
        .courrier_preparer_for_actor(a, dir, "direction", m, &cible(e))
        .await
        .unwrap();
    assert!(!p.champs.contains_key("periode"), "{:?}", p.champs);
}
