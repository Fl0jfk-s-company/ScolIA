//! Socle 27 : ce que les écrans du registre, des durées et de l'analyse d'impact ajoutent aux services de G1, G2 et G9.
//! Base exigée sous `CI` ou `ENT_EXIGER_BASE` (RG-D03).

use super::*;
use crate::conservation::CATALOGUE;
use crate::registre_rgpd::{SaisieFiche, TRAITEMENTS_BASE};
use uuid::Uuid;

const DIR: &str = "direction";

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    Some(crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await)
}

fn fiche<'a>(finalite: Option<&'a str>, base: &'a str) -> SaisieFiche<'a> {
    SaisieFiche {
        finalite,
        base_legale: base,
        motif: None,
        responsable: "etablissement",
        responsable_libelle: None,
    }
}

#[tokio::test]
async fn registre_prerempli_modifiable_et_valide_en_trois_gestes() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    // Avant tout geste, le registre propose déjà ses textes et ses bases légales.
    let r = ent.registre_genere(etab, dir, DIR).await.unwrap();
    let base = |r: &crate::registre_rgpd::Registre, c: &str| {
        let f = r.fiches.iter().find(|f| f.fiche.code == c).unwrap();
        (f.base_legale.clone(), f.etat.clone())
    };
    assert_eq!(
        base(&r, "comptabilite_etablissement").0,
        "obligation_legale"
    );
    assert_eq!(base(&r, "finances_familles").0, "contrat");

    // Une fiche s'enregistre sans initialisation préalable ; la base proposée n'exige aucun motif, une autre si.
    ent.enregistrer_fiche(etab, dir, DIR, "finances_familles", fiche(None, "contrat"))
        .await
        .unwrap();
    assert!(ent
        .enregistrer_fiche(etab, dir, DIR, "documents", fiche(None, "contrat"))
        .await
        .is_err());
    ent.enregistrer_fiche(
        etab,
        dir,
        DIR,
        "documents",
        fiche(Some("  Nos certificats.  "), "mission_interet_public"),
    )
    .await
    .unwrap();
    assert!(ent
        .enregistrer_fiche(
            etab,
            dir,
            DIR,
            "documents",
            fiche(Some(" "), "mission_interet_public")
        )
        .await
        .is_err());
    let r = ent.registre_genere(etab, dir, DIR).await.unwrap();
    let f = r
        .fiches
        .iter()
        .find(|f| f.fiche.code == "documents")
        .unwrap();
    assert_eq!(f.fiche.finalite, "Nos certificats.");
    assert!(f
        .finalite_proposee
        .as_deref()
        .unwrap()
        .starts_with("Émettre"));

    // Le reste d'un coup : les fiches déjà enregistrées ne bougent pas, un module éteint reste à compléter.
    let n = ent
        .accepter_propositions_registre(etab, dir, DIR)
        .await
        .unwrap();
    assert!(n > 0 && n < TRAITEMENTS_BASE.len());
    assert_eq!(
        ent.accepter_propositions_registre(etab, dir, DIR)
            .await
            .unwrap(),
        0
    );
    let r = ent.registre_genere(etab, dir, DIR).await.unwrap();
    assert!(r
        .fiches
        .iter()
        .filter(|f| f.fiche.actif)
        .all(|f| f.etat == "complete"));
    let f = r
        .fiches
        .iter()
        .find(|f| f.fiche.code == "documents")
        .unwrap();
    assert_eq!(f.fiche.finalite, "Nos certificats.");
    ent.valider_registre(etab, dir, DIR).await.unwrap();
    let docs = ent.documents_conformite(etab, dir, DIR).await.unwrap();
    assert!(docs.iter().any(|d| d.0 == "registre" && d.2 == "valide"));

    // Destinataire ajouté puis retiré : la fiche validée passe « à revoir », et « tout garder » ne la rouvre pas seul.
    ent.declarer_destinataire_externe(etab, dir, DIR, "documents", "Rectorat", "administration")
        .await
        .unwrap();
    assert_eq!(ent.detecter_ecarts(etab, dir, DIR).await.unwrap().len(), 1);
    assert_eq!(
        ent.accepter_propositions_registre(etab, dir, DIR)
            .await
            .unwrap(),
        0
    );
    let r = ent.registre_genere(etab, dir, DIR).await.unwrap();
    assert_eq!(base(&r, "documents").1, "a_revoir");
    ent.retirer_destinataire_externe(etab, dir, DIR, "documents", "Rectorat")
        .await
        .unwrap();
    assert!(ent
        .retirer_destinataire_externe(etab, dir, DIR, "documents", "Rectorat")
        .await
        .is_err());
}

#[tokio::test]
async fn traitement_hors_scolia_retire_seulement_avant_validation() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let erreur = ent
        .ajouter_traitement_local(etab, dir, DIR, "Saisie en double", "Erreur de saisie")
        .await
        .unwrap();
    ent.retirer_traitement_local(etab, dir, DIR, &erreur)
        .await
        .unwrap();
    // Un traitement de ScolIA ne se retire jamais.
    ent.accepter_propositions_registre(etab, dir, DIR)
        .await
        .unwrap();
    assert!(ent
        .retirer_traitement_local(etab, dir, DIR, "documents")
        .await
        .is_err());
    let garde = ent
        .ajouter_traitement_local(etab, dir, DIR, "Registre papier", "Accueil des visiteurs")
        .await
        .unwrap();
    // « Garder les textes proposés » ne choisit pas la base légale d'un traitement que ScolIA ne connaît pas.
    assert_eq!(
        ent.accepter_propositions_registre(etab, dir, DIR)
            .await
            .unwrap(),
        0
    );
    assert!(ent.valider_registre(etab, dir, DIR).await.is_err());
    let r = ent.registre_genere(etab, dir, DIR).await.unwrap();
    assert_eq!(r.traitements_hors_scolia[0].etat, "a_completer");
    ent.enregistrer_fiche(
        etab,
        dir,
        DIR,
        &garde,
        fiche(None, "mission_interet_public"),
    )
    .await
    .unwrap();
    ent.valider_registre(etab, dir, DIR).await.unwrap();
    assert!(matches!(
        ent.retirer_traitement_local(etab, dir, DIR, &garde).await,
        Err(EntDbError::ConflitDossier(_))
    ));
    let pdf = ent.registre_pdf(etab, dir, DIR).await.unwrap();
    assert!(pdf.starts_with(b"%PDF"));
}

#[tokio::test]
async fn durees_ajustables_sans_chargement_et_proposition_visible_avant_validation() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    // Ajuster reprend le catalogue tout seul.
    let v = ent
        .ajuster_regle_conservation(
            etab,
            dir,
            DIR,
            "acc.trace",
            Some(12),
            None,
            None,
            "Choix local",
        )
        .await
        .unwrap();
    assert_eq!(
        (v.utilite_mois, v.bornes.utilite_min, v.bornes.utilite_max),
        (Some(12), Some(12), Some(36))
    );
    let p = ent.politique_conservation(etab, dir, DIR).await.unwrap();
    assert!(p.non_chargees.is_empty());
    assert_eq!(p.regles.len(), CATALOGUE.len());

    // Une règle validée puis ajustée : la durée en vigueur ne bouge pas, la nouvelle se lit à côté.
    let regle = |p: &crate::conservation_regles::Politique| {
        p.regles
            .iter()
            .find(|r| r.categorie == "acc.trace")
            .unwrap()
            .clone()
    };
    assert!(regle(&p).proposition.is_none());
    let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), etab)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE cons_regle SET etat = 'validee', valide_par_compte_id = $2, valide_par_role = 'dpo', valide_le = now()
          WHERE etablissement_id = $1 AND categorie_code = 'acc.trace' AND etat = 'proposee'",
    )
    .bind(etab)
    .bind(dir)
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    ent.ajuster_regle_conservation(
        etab,
        dir,
        DIR,
        "acc.trace",
        Some(24),
        None,
        None,
        "Demande du DPO",
    )
    .await
    .unwrap();
    let r = regle(&ent.politique_conservation(etab, dir, DIR).await.unwrap());
    let nouvelle = r.proposition.expect("proposition visible");
    assert_eq!(
        (r.utilite_mois, nouvelle.utilite_mois),
        (Some(12), Some(24))
    );
    assert_eq!(nouvelle.motif.as_deref(), Some("Demande du DPO"));

    // Le statut hors contrat lève le visa des archives, y compris sur les règles déjà reprises ; un autre le rétablit.
    let visas = |p: &crate::conservation_regles::Politique| {
        p.regles.iter().filter(|r| r.visa_exige).count()
    };
    let avant = visas(&ent.politique_conservation(etab, dir, DIR).await.unwrap());
    assert!(avant > 0);
    ent.definir_statut_etablissement(etab, dir, DIR, "prive_hors_contrat")
        .await
        .unwrap();
    assert_eq!(
        visas(&ent.politique_conservation(etab, dir, DIR).await.unwrap()),
        0
    );
    ent.definir_statut_etablissement(etab, dir, DIR, "public")
        .await
        .unwrap();
    assert_eq!(
        visas(&ent.politique_conservation(etab, dir, DIR).await.unwrap()),
        avant
    );
    assert!(ent
        .definir_statut_etablissement(etab, dir, DIR, "autre")
        .await
        .is_err());
}

#[tokio::test]
async fn sous_traitant_retire_et_ecritures_reservees() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, prof) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.prof.user_id,
    );
    ent.declarer_soustraitant_local(
        etab,
        dir,
        DIR,
        "Photographe",
        "Photos de classe",
        None,
        false,
    )
    .await
    .unwrap();
    assert!(matches!(
        ent.retirer_soustraitant_local(etab, prof, "prof", "Photographe", "Photos de classe")
            .await,
        Err(EntDbError::Forbidden)
    ));
    ent.retirer_soustraitant_local(etab, dir, DIR, "Photographe", "Photos de classe")
        .await
        .unwrap();
    assert!(ent
        .sous_traitants(etab, dir, DIR)
        .await
        .unwrap()
        .locaux
        .is_empty());
    let f = fiche(None, "mission_interet_public");
    assert!(ent
        .enregistrer_fiche(etab, prof, "prof", "documents", f)
        .await
        .is_err());
    assert!(ent
        .accepter_propositions_registre(etab, prof, "prof")
        .await
        .is_err());
    assert!(ent
        .retirer_traitement_local(etab, prof, "prof", "local_x")
        .await
        .is_err());
    assert!(ent
        .retirer_destinataire_externe(etab, prof, "prof", "documents", "x")
        .await
        .is_err());
    assert!(ent
        .definir_statut_etablissement(etab, prof, "prof", "public")
        .await
        .is_err());
    assert!(ent.registre_pdf(etab, prof, "prof").await.is_err());
    assert!(ent.mentions_generees(etab, prof, "prof").await.is_err());
    assert_eq!(
        ent.mentions_generees(etab, dir, DIR).await.unwrap().len(),
        6
    );
}

#[test]
fn le_total_utilite_et_archive_respecte_la_loi() {
    use crate::conservation::{controler_durees, Profil};
    let prive = Profil::PriveSousContrat;
    assert!(controler_durees("acc.trace", prive, Some(36), Some(1200)).is_err());
    assert!(controler_durees("acc.trace", prive, Some(12), None).is_ok());
    assert!(controler_durees("fin.piece", prive, Some(0), Some(108)).is_err());
    assert!(controler_durees("fin.piece", prive, Some(12), Some(120)).is_ok());
}

/// La durée affichée des traces d'accès est celle que la purge applique, à chaque étape de la vie du réglage.
#[tokio::test]
async fn duree_affichee_des_traces_egale_celle_de_la_purge() {
    use crate::tests_acces_g4b::inserer_trace;
    use chrono::{Datelike, Months, NaiveDate, Utc};
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    // Une trace de 20 mois : échue à 12 mois, gardée à 36.
    let quand = Utc::now().checked_sub_months(Months::new(20)).unwrap();
    let mois = NaiveDate::from_ymd_opt(quand.year(), quand.month(), 1).unwrap();
    let trace = |e: Uuid| {
        let ent = &ent;
        async move {
            let cible = Some(Uuid::new_v4());
            inserer_trace(
                ent, e, quand, dir, DIR, cible, "dossier", false, false, true,
            )
            .await;
        }
    };
    let gardees = |e: Uuid| {
        let ent = &ent;
        async move {
            ent.acces_purger_filtre_a(Utc::now(), Some(&[mois]))
                .await
                .unwrap();
            sqlx::query_scalar::<_, i64>(
                "SELECT count(*) FROM acc_trace WHERE etablissement_id = $1 AND le < now() - interval '19 months'",
            )
            .bind(e)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap()
        }
    };
    let vue = || async {
        let p = ent.politique_conservation(etab, dir, DIR).await.unwrap();
        let r = p
            .regles
            .into_iter()
            .find(|r| r.categorie == "acc.trace")
            .unwrap();
        let purge: i32 = sqlx::query_scalar("SELECT public.acc_trace_mois_retenus($1)")
            .bind(etab)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
        assert_eq!(r.utilite_mois, Some(purge), "affichée ≠ appliquée");
        assert!(!r.nettoyages.is_empty());
        r
    };
    // Sans réglage ni règle reprise, puis catalogue repris.
    assert_eq!(vue().await.utilite_mois, Some(12));
    ent.charger_catalogue_conservation(etab, dir, DIR)
        .await
        .unwrap();
    assert_eq!(vue().await.utilite_mois, Some(12));

    // Le délégué valide 36 mois : la purge suit la validation, la trace de 20 mois reste.
    let v = ent
        .ajuster_regle_conservation(
            etab,
            dir,
            DIR,
            "acc.trace",
            Some(36),
            None,
            None,
            "Contrôles",
        )
        .await
        .unwrap();
    assert_eq!(
        v.utilite_mois,
        Some(12),
        "une proposition ne s'applique pas"
    );
    let (dpo, role) = crate::tests_rgpd_g1::donner_role_dpo(&ent, &cast).await;
    ent.valider_regle_conservation(etab, dpo, role, "acc.trace")
        .await
        .unwrap();
    let v = vue().await;
    assert_eq!((v.utilite_mois, v.a_venir.is_none()), (Some(36), true));
    trace(etab).await;
    assert_eq!(gardees(etab).await, 1);

    // Raccourcie par le réglage : 36 mois restent affichés et appliqués 30 jours, et le délégué doit revalider.
    ent.acces_reglage_modifier(etab, dir, DIR, "acces_trace_mois", 12)
        .await
        .unwrap();
    let v = vue().await;
    assert_eq!(v.utilite_mois, Some(36));
    assert_eq!(v.a_venir.as_ref().unwrap().utilite_mois, 12);
    let jours = (v.a_venir.unwrap().le.unwrap() - Utc::now()).num_days();
    assert!((29..=30).contains(&jours), "{jours}");
    assert_ne!(v.etat, crate::conservation_regles::EtatAffichage::Validee);
    assert_eq!(gardees(etab).await, 1);

    // Réglage ancien de plus de 30 jours : 12 mois affichés, et la purge efface bien la trace de 20 mois.
    let autre = ent.seed_labo_cast().await.unwrap();
    let e2 = autre.etablissement_id;
    sqlx::query(
        "INSERT INTO rgp_reglage_journal (id, etablissement_id, reglage, ancienne_valeur, nouvelle_valeur, le)
         VALUES (gen_random_uuid(), $1, 'acces_trace_mois', '36', '12', now() - interval '31 days')",
    )
    .bind(e2)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let p = ent
        .politique_conservation(e2, autre.direction.user_id, DIR)
        .await
        .unwrap();
    let r = p
        .regles
        .iter()
        .find(|r| r.categorie == "acc.trace")
        .unwrap();
    assert_eq!((r.utilite_mois, r.a_venir.is_none()), (Some(12), true));
    trace(e2).await;
    assert_eq!(gardees(e2).await, 0);
}

/// Le délégué valide ce qu'il a lu : une proposition remplacée entre l'affichage et le clic est refusée.
#[tokio::test]
async fn proposition_remplacee_avant_le_clic_refusee() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let ajuster = |m: u16| {
        ent.ajuster_regle_conservation(etab, dir, DIR, "vs.appel", Some(m), None, None, "Choix")
    };
    let lue = ajuster(6).await.unwrap().version;
    let nouvelle = ajuster(8).await.unwrap().version;
    assert!(nouvelle > lue);
    let (dpo, role) = crate::tests_rgpd_g1::donner_role_dpo(&ent, &cast).await;
    // Deux durées demandées, une seule périmée : rien n'est validé.
    assert!(ent
        .valider_regles_vues(
            etab,
            dpo,
            role,
            &[("acc.trace", Some(1)), ("vs.appel", Some(lue))]
        )
        .await
        .is_err());
    let p = ent.politique_conservation(etab, dir, DIR).await.unwrap();
    assert!(p.regles.iter().all(|r| r.valide_le.is_none()));
    ent.valider_regles_vues(etab, dpo, role, &[("vs.appel", Some(nouvelle))])
        .await
        .unwrap();
    let p = ent.politique_conservation(etab, dir, DIR).await.unwrap();
    let r = p.regles.iter().find(|r| r.categorie == "vs.appel").unwrap();
    assert_eq!((r.utilite_mois, r.version), (Some(8), nouvelle));
}

/// Le statut change le visa des archives : gagné tout de suite et journalisé, perdu seulement après le délégué.
#[tokio::test]
async fn changement_de_statut_journalise_et_visa_valide_protege() {
    const AUTRE: &str = "disc.registre";
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    ent.definir_statut_etablissement(etab, dir, DIR, "public")
        .await
        .unwrap();
    ent.charger_catalogue_conservation(etab, dir, DIR)
        .await
        .unwrap();
    let (dpo, role) = crate::tests_rgpd_g1::donner_role_dpo(&ent, &cast).await;
    let p = ent.politique_conservation(etab, dir, DIR).await.unwrap();
    let code = p
        .regles
        .iter()
        .find(|r| r.visa_exige && r.categorie != AUTRE)
        .unwrap()
        .categorie
        .clone();
    ent.valider_regle_conservation(etab, dpo, role, &code)
        .await
        .unwrap();
    let regle = || async {
        let p = ent.politique_conservation(etab, dir, DIR).await.unwrap();
        p.regles.into_iter().find(|r| r.categorie == code).unwrap()
    };
    // Une proposition dont le visa change prend un nouveau numéro : l'ancienne lecture ne se valide plus.
    let ouverte = |p: &crate::conservation_regles::Politique| {
        let r = p.regles.iter().find(|r| r.categorie == AUTRE).unwrap();
        (r.visa_exige, r.version)
    };
    let (visa, version) = ouverte(&p);
    // Hors contrat : la règle validée garde son visa, une proposition sans visa attend le délégué.
    for _ in 0..2 {
        ent.definir_statut_etablissement(etab, dir, DIR, "prive_hors_contrat")
            .await
            .unwrap();
    }
    let p = ent.politique_conservation(etab, dir, DIR).await.unwrap();
    let apres = ouverte(&p);
    assert!(visa && !apres.0 && apres.1 > version, "{apres:?}");
    assert!(ent
        .valider_regles_vues(etab, dpo, role, &[(AUTRE, Some(version))])
        .await
        .is_err());
    let r = regle().await;
    assert!(r.visa_exige && r.proposition_en_cours);
    ent.valider_regle_conservation(etab, dpo, role, &code)
        .await
        .unwrap();
    assert!(!regle().await.visa_exige);
    // Retour au public : la loi impose le visa tout de suite, avec une ligne au journal de la règle.
    ent.definir_statut_etablissement(etab, dir, DIR, "public")
        .await
        .unwrap();
    assert!(regle().await.visa_exige);
    let traces: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM cons_regle_journal WHERE etablissement_id = $1 AND categorie_code = $2 AND evenement = 'visa_exige'",
    )
    .bind(etab)
    .bind(&code)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(traces, 1);
    let statuts: Vec<_> = ent
        .journal_registre(etab, dir, DIR)
        .await
        .unwrap()
        .into_iter()
        .filter(|l| l.evenement == "statut_modifie")
        .map(|l| (l.ancienne.unwrap(), l.nouvelle.unwrap()))
        .collect();
    assert_eq!(
        statuts[..2],
        [
            ("prive_hors_contrat".to_string(), "public".to_string()),
            ("public".to_string(), "prive_hors_contrat".to_string())
        ],
        "le même statut enregistré deux fois ne laisse qu'une ligne"
    );
}

/// Chaque changement du registre laisse l'ancien texte et le nouveau ; le journal ne se réécrit pas.
#[tokio::test]
async fn journal_du_registre_garde_les_textes_remplaces() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    for texte in ["Premier texte", "Second texte", "Second texte"] {
        let f = fiche(Some(texte), "mission_interet_public");
        ent.enregistrer_fiche(etab, dir, DIR, "documents", f)
            .await
            .unwrap();
    }
    let local = ent
        .ajouter_traitement_local(etab, dir, DIR, "Cahier", "Accueil")
        .await
        .unwrap();
    ent.retirer_traitement_local(etab, dir, DIR, &local)
        .await
        .unwrap();
    for _ in 0..2 {
        ent.declarer_destinataire_externe(
            etab,
            dir,
            DIR,
            "documents",
            "Rectorat",
            "administration",
        )
        .await
        .unwrap();
    }
    ent.retirer_destinataire_externe(etab, dir, DIR, "documents", "Rectorat")
        .await
        .unwrap();
    ent.declarer_soustraitant_local(etab, dir, DIR, "Photographe", "Photos", None, false)
        .await
        .unwrap();
    ent.retirer_soustraitant_local(etab, dir, DIR, "Photographe", "Photos")
        .await
        .unwrap();
    let j = ent.journal_registre(etab, dir, DIR).await.unwrap();
    let evenements: Vec<&str> = j.iter().rev().map(|l| l.evenement.as_str()).collect();
    assert_eq!(
        evenements,
        [
            "fiche_modifiee",
            "fiche_modifiee",
            "traitement_ajoute",
            "traitement_retire",
            "destinataire_ajoute",
            "destinataire_retire",
            "soustraitant_ajoute",
            "soustraitant_retire"
        ]
    );
    let remplace = &j[j.len() - 2];
    assert_eq!(remplace.ancienne.as_deref(), Some("Premier texte"));
    assert_eq!(remplace.nouvelle.as_deref(), Some("Second texte"));
    assert!(remplace.par.is_some());
    for sql in [
        "UPDATE rgp_registre_journal SET objet = 'x'",
        "DELETE FROM rgp_registre_journal",
        "TRUNCATE rgp_registre_journal",
    ] {
        assert!(sqlx::query(sql).execute(ent.pool()).await.is_err(), "{sql}");
    }
    assert!(matches!(
        ent.journal_registre(etab, cast.prof.user_id, "prof").await,
        Err(EntDbError::Forbidden)
    ));
    let autre = ent.seed_labo_cast().await.unwrap();
    assert!(ent
        .journal_registre(autre.etablissement_id, autre.direction.user_id, DIR)
        .await
        .unwrap()
        .is_empty());
}

/// Contre-revue : reprendre le catalogue après un réglage à 36 mois ne propose pas de raccourcir.
#[tokio::test]
async fn le_catalogue_repris_garde_la_duree_de_traces_reglee() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    ent.acces_reglage_modifier(etab, dir, DIR, "acces_trace_mois", 36)
        .await
        .unwrap();
    ent.charger_catalogue_conservation(etab, dir, DIR)
        .await
        .unwrap();
    let mois: Vec<(Option<i32>,)> = sqlx::query_as(
        "SELECT utilite_mois FROM cons_regle WHERE etablissement_id = $1 AND categorie_code = 'acc.trace' AND etat = 'proposee'",
    )
    .bind(etab)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    assert!(mois.iter().all(|(m,)| *m == Some(36)), "{mois:?}");
}
