//! Socle 48, compléments (feature `labo`, base locale ; sans `ENT_DATABASE_URL`, scénarios ignorés).
//!
//! | Règle | Test |
//! |---|---|
//! | CGA-314, 315 : demande partagée, lignes d'un contributeur, import d'un devis tout ou rien | `cg3a_demande_partagee_et_import` |
//! | CGA-304, 323 : déclaration d'intérêts et chaîne de suppléance, droits et bornes | `cg5_interets_et_suppleance` |
//! | CGA-305, 324 : réglages des paiements, revue d'un mois vide | `cg7a_reglage_et_revue` |
//! | CG11 : règle de répartition bornée, retirable | `cg11_regles_analytiques` |
//! | R-CG65 : dossier des procédures versionné, jamais deux fois le même | `cg16b_dossier_des_procedures` |

use crate::tests_agenda_ag0::labo;
use crate::tests_comptabilite_achats::*;
use crate::tests_paie_rh1::*;
use ent_types::comptabilite::*;
use ent_types::comptabilite_complements::*;
use uuid::Uuid;

#[tokio::test(flavor = "multi_thread")]
async fn cg3a_demande_partagee_et_import() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (c, prof) = cadre_demandes(&ent, &cast).await;
    donner(&ent, c.etab, c.sec, &["achats.demander"]).await;
    let d0 = ent
        .cg_creer_demande_a(
            c.etab,
            prof,
            PROF,
            &demande(
                "Matériel de sciences",
                vec![ligne("Béchers", 10, 300, "606300")],
            ),
            t(10, 9),
        )
        .await
        .unwrap();
    let id = d0.demande.id;
    let devis = ImporterLignesBody {
        texte: "Éprouvettes ; 20 ; 1,50\nPipettes ; 5 ; 2,00".into(),
        compte_numero: Some("606300".into()),
        categorie_code: None,
        tva_bp: None,
        prix_ttc: false,
        apercu: false,
    };
    // Avant le partage, un collègue ne peut rien ajouter.
    interdit(
        ent.cg_importer_lignes_a(c.etab, c.sec, SEC, id, &devis, t(10, 10))
            .await,
    );
    interdit(
        ent.cg_ajouter_contributeur_a(
            c.etab,
            c.sec,
            SEC,
            id,
            &AjouterContributeurBody { user_id: prof },
            t(10, 10),
        )
        .await,
    );
    let p = ent
        .cg_ajouter_contributeur_a(
            c.etab,
            prof,
            PROF,
            id,
            &AjouterContributeurBody { user_id: c.sec },
            t(10, 10),
        )
        .await
        .unwrap();
    assert_eq!(p.contributeurs.len(), 1);
    // L'aperçu ne change rien ; l'import signe les lignes du contributeur.
    let apercu = ent
        .cg_importer_lignes_a(
            c.etab,
            c.sec,
            SEC,
            id,
            &ImporterLignesBody {
                apercu: true,
                ..devis.clone()
            },
            t(10, 11),
        )
        .await
        .unwrap();
    assert_eq!((apercu.lignes.len(), apercu.importe), (2, false));
    assert!(
        ent.cg_importer_lignes_a(c.etab, c.sec, SEC, id, &devis, t(10, 11))
            .await
            .unwrap()
            .importe
    );
    let p = ent
        .cg_partage_demande_a(c.etab, prof, PROF, id)
        .await
        .unwrap();
    assert_eq!(p.lignes.len(), 3);
    assert_eq!(p.lignes.iter().filter(|l| l.user_id == c.sec).count(), 2);
    assert!(p.je_coordonne);
}

#[tokio::test(flavor = "multi_thread")]
async fn cg5_interets_et_suppleance() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (c, prof) = cadre_demandes(&ent, &cast).await;
    let b = DeclarerInteretBody {
        declarant_nom: "Administrateur A".into(),
        qualite: "administrateur".into(),
        fournisseur_id: None,
        nature: "parent du gérant".into(),
        debut: d(2026, 9, 1),
    };
    interdit(
        ent.cg_declarer_interet_a(c.etab, prof, PROF, &b, t(10, 9))
            .await,
    );
    let l = ent
        .cg_declarer_interet_a(c.etab, c.dir, DIR, &b, t(10, 9))
        .await
        .unwrap();
    assert_eq!(l.len(), 1);
    assert!(ent
        .cg_commandes_signalees_a(c.etab, c.dir, DIR)
        .await
        .unwrap()
        .is_empty());
    let vide = DefinirSuppleanceBody {
        user_ids: Vec::new(),
    };
    interdit(
        ent.cg_definir_suppleance_a(c.etab, prof, PROF, &vide, t(10, 9))
            .await,
    );
    let doublon = DefinirSuppleanceBody {
        user_ids: vec![c.dir, c.dir],
    };
    invalide(
        ent.cg_definir_suppleance_a(c.etab, c.sec, SEC, &doublon, t(10, 9))
            .await,
    );
    assert!(ent
        .cg_definir_suppleance_a(c.etab, c.sec, SEC, &vide, t(10, 9))
        .await
        .unwrap()
        .chaine
        .is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn cg7a_reglage_et_revue() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (c, prof) = cadre_demandes(&ent, &cast).await;
    let b = ModifierPaiementReglageBody {
        structure_reduite: Some(true),
        ..Default::default()
    };
    interdit(
        ent.cg_modifier_paiement_reglage_a(c.etab, prof, PROF, &b, t(10, 9))
            .await,
    );
    let r = ent
        .cg_modifier_paiement_reglage_a(c.etab, c.sec, SEC, &b, t(10, 9))
        .await
        .unwrap();
    assert_eq!(
        (
            r.structure_reduite,
            r.avis_paiement,
            r.delai_suppleance_heures
        ),
        (true, true, 24)
    );
    let trop = ModifierPaiementReglageBody {
        delai_suppleance_heures: Some(10_000),
        ..Default::default()
    };
    invalide(
        ent.cg_modifier_paiement_reglage_a(c.etab, c.sec, SEC, &trop, t(10, 9))
            .await,
    );
    interdit(
        ent.cg_revue_mensuelle_a(c.etab, prof, PROF, d(2026, 9, 1))
            .await,
    );
    let revue = ent
        .cg_revue_mensuelle_a(c.etab, c.dir, DIR, d(2026, 9, 1))
        .await
        .unwrap();
    assert!(revue.lots.is_empty() && revue.signee_le.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn cg11_regles_analytiques() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (c, _) = cadre_demandes(&ent, &cast).await;
    donner(&ent, c.etab, c.sec, &["comptabilite.lire"]).await;
    ent.cg_analytique_initialiser_a(c.etab, c.sec, SEC, t(10, 9))
        .await
        .unwrap();
    let section = ent
        .cg_creer_section_a(
            c.etab,
            c.sec,
            SEC,
            &CreerSectionBody {
                axe_code: "activite".into(),
                code: "cantine".into(),
                libelle: "Restauration".into(),
            },
            t(10, 9),
        )
        .await
        .unwrap();
    let mauvaise = CreerRegleAnalytiqueBody {
        compte_prefixe: Some("401".into()),
        categorie_article: None,
        section_id: section.id,
    };
    invalide(
        ent.cg_creer_regle_analytique_a(c.etab, c.sec, SEC, &mauvaise, t(10, 10))
            .await,
    );
    let bonne = CreerRegleAnalytiqueBody {
        compte_prefixe: Some("601".into()),
        categorie_article: None,
        section_id: section.id,
    };
    let l = ent
        .cg_creer_regle_analytique_a(c.etab, c.sec, SEC, &bonne, t(10, 10))
        .await
        .unwrap();
    let id: Uuid = l
        .iter()
        .find(|r| r.compte_prefixe.as_deref() == Some("601") && r.actif)
        .unwrap()
        .id;
    let l = ent
        .cg_desactiver_regle_analytique_a(c.etab, c.sec, SEC, id, t(10, 11))
        .await
        .unwrap();
    assert!(l.iter().all(|r| !r.actif));
}

#[tokio::test(flavor = "multi_thread")]
async fn cg16b_dossier_des_procedures() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (c, prof) = cadre_demandes(&ent, &cast).await;
    donner(&ent, c.etab, c.sec, &["comptabilite.lire"]).await;
    interdit(
        ent.cg_generer_dossier_a(c.etab, prof, PROF, c.exercice, t(10, 9))
            .await,
    );
    let v1 = ent
        .cg_generer_dossier_a(c.etab, c.sec, SEC, c.exercice, t(10, 9))
        .await
        .unwrap();
    assert_eq!(v1.version, 1);
    en_conflit(
        ent.cg_generer_dossier_a(c.etab, c.sec, SEC, c.exercice, t(10, 10))
            .await,
    );
    let lu = ent
        .cg_dossier_procedures_a(c.etab, c.sec, SEC, v1.id)
        .await
        .unwrap();
    assert!(lu.contenu.contains("## Plan de comptes"));
    assert_eq!(
        ent.cg_dossiers_procedures_a(c.etab, c.sec, SEC)
            .await
            .unwrap()
            .len(),
        1
    );
}
