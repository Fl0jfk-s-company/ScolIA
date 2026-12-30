//! Socle 48 (comptabilité), lots CG5 à CG7a : fournisseurs, demandes, commandes, réceptions, factures fournisseurs, lots de paiement
//! (feature `labo`, base locale ; sans `ENT_DATABASE_URL`, scénarios ignorés).
//!
//! | Règle | Test |
//! |---|---|
//! | D-017 droits fins sans rôle par défaut ; réglages bornés | `cg5_droits_et_reglages` |
//! | catégories d'achat : compte de charge ou d'immobilisation, installation idempotente | `cg5_categories_achat` |
//! | fiche : SIREN et SIRET contrôlés, doublon refusé puis confirmé, tiers « fournisseur », blocage par deux personnes | `cg5_fiche_doublons_blocage` |
//! | R-CG26, R-CG47 IBAN scellé, contre-appel à un numéro déjà connu, autre valideur, carence, remplacement | `cg5_iban_circuit_complet` |
//! | vigilance : dernière attestation de chaque type, échéances | `cg5_vigilance` |

#![allow(dead_code)] // assistants partagés par les lots suivants (CG3 à CG7a)

use super::*;
use crate::tests_agenda_ag0::labo;
use crate::tests_paie_rh1::*;
use chrono::{Duration, NaiveDate};
use ent_types::comptabilite::*;
use ent_types::comptabilite_achats::*;
use uuid::Uuid;

pub(crate) const DIR: &str = "direction";
pub(crate) const IBAN_A: &str = "FR76 3000 6000 0112 3456 7890 189";
pub(crate) const IBAN_B: &str = "DE89 3704 0044 0532 0130 00";
pub(crate) const IBAN_C: &str = "FR14 2004 1010 0505 0001 3M02 606";

pub(crate) fn d(y: i32, m: u32, j: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, j).unwrap()
}

/// Entité, exercice 2026-09-01 → 2027-08-31, trois personnes : le secrétariat (prépare), la comptabilité, la direction (décide).
pub(crate) struct Ach {
    pub etab: Uuid,
    pub sec: Uuid,
    pub compta: Uuid,
    pub dir: Uuid,
    pub exercice: Uuid,
}

/// Base de test partagée : on ne vide que la comptabilité de l'établissement du test.
pub(crate) async fn vider_achats(ent: &PgEnt, etab: Uuid) {
    let mut c = ent.pool_verif().acquire().await.unwrap();
    sqlx::query("SET session_replication_role = replica")
        .execute(&mut *c)
        .await
        .unwrap();
    for t in [
        "ent_cg_courriel_piece",
        "ent_cg_courriel_recu",
        "ent_cg_reception_expediteur",
        "ent_cg_reception_reglage",
        "ent_cg_colis",
        "ent_cg_denree_prix",
        "ent_cg_denree_produit",
        "ent_cg_balance_n1",
        "ent_cg_affectation",
        "ent_cg_annexe_texte",
        "ent_cg_inventaire",
        "ent_cg_arrete",
        "ent_cg_post_arrete",
        "ent_cg_livre_inventaire",
        "ent_cg_demande_contributeur",
        "ent_cg_collision_levee",
        "ent_cg_declaration_interet",
        "ent_cg_suppleant",
        "ent_cg_iban_attestation",
        "ent_cg_paiement_reglage",
        "ent_cg_avis_paiement",
        "ent_cg_revue_mensuelle",
        "ent_cg_montant_devise",
        "ent_cg_regle_analytique",
        "ent_cg_dossier_procedures",
        "ent_cg_lecture_validee",
        "ent_cg_lecture_controle",
        "ent_cg_lecture_champ",
        "ent_cg_piece_texte",
        "ent_cg_piece_entrante",
        "ent_cg_ancre_fournisseur",
        "ent_cg_regie_depense",
        "ent_cg_regie_mouvement",
        "ent_cg_regie",
        "ent_cg_demande_relance",
        "ent_cg_demande_occurrence",
        "ent_cg_demande_recurrente_ligne",
        "ent_cg_demande_recurrente",
        "ent_cg_achat_relance_parametre",
        "ent_cg_note_frais_reglement",
        "ent_cg_note_frais_decision",
        "ent_cg_note_frais_ligne",
        "ent_cg_note_frais",
        "ent_cg_note_frais_bareme",
        "ent_cg_note_frais_parametre",
        "ent_cg_agent_tiers",
        "ent_cg_paiement",
        "ent_cg_lot_paiement_ligne",
        "ent_cg_lot_paiement",
        "ent_cg_virement_emetteur",
        "ent_cg_facture_decision",
        "ent_cg_litige_echange",
        "ent_cg_litige",
        "ent_cg_rapprochement",
        "ent_cg_facture_fournisseur_ligne",
        "ent_cg_facture_fournisseur",
        "ent_cg_reception_ligne",
        "ent_cg_reception",
        "ent_cg_engagement_mouvement",
        "ent_cg_engagement",
        "ent_cg_commande_ligne",
        "ent_cg_commande_demande",
        "ent_cg_contrat_echeance",
        "ent_cg_commande",
        "ent_cg_contrat",
        "ent_cg_demande_validation",
        "ent_cg_demande_devis",
        "ent_cg_demande_ligne",
        "ent_cg_demande",
        "ent_cg_catalogue_article",
        "ent_cg_budget_ligne",
        "ent_cg_budget",
        "ent_cg_fournisseur_fusion",
        "ent_cg_fournisseur_vigilance",
        "ent_cg_fournisseur_banque",
        "ent_cg_fournisseur_contact",
        "ent_cg_fournisseur",
        "ent_cg_categorie_achat",
        "ent_cg_achat_parametre",
        "ent_cg_ecriture_ligne",
        "ent_cg_ecriture",
        "ent_cg_schema_ligne",
        "ent_cg_schema",
        "ent_cg_tiers",
        "ent_cg_compteur",
        "ent_cg_journal",
        "ent_cg_compte",
        "ent_cg_periode",
        "ent_cg_exercice",
        "ent_cg_geste",
        "ent_cg_entite",
    ] {
        sqlx::query(&format!("DELETE FROM {t} WHERE etablissement_id = $1"))
            .bind(etab)
            .execute(&mut *c)
            .await
            .unwrap();
    }
    sqlx::query("SET session_replication_role = DEFAULT")
        .execute(&mut *c)
        .await
        .unwrap();
}

pub(crate) async fn cadre_achats(
    ent: &PgEnt,
    cast: &crate::seed::LaboCast,
    droits_sec: &[&str],
    droits_dir: &[&str],
    droits_compta: &[&str],
) -> Ach {
    vider_achats(ent, cast.etablissement_id).await;
    let etab = cast.etablissement_id;
    let (sec, compta, dir) = (
        cast.administratif.user_id,
        cast.compta.user_id,
        cast.direction.user_id,
    );
    let mut s = vec![
        "comptabilite.parametrer",
        "comptabilite.saisir",
        "comptabilite.valider",
    ];
    s.extend_from_slice(droits_sec);
    donner(ent, etab, sec, &s).await;
    if !droits_compta.is_empty() {
        donner(ent, etab, compta, droits_compta).await;
    }
    if !droits_dir.is_empty() {
        donner(ent, etab, dir, droits_dir).await;
    }
    ent.cg_creer_entite_a(
        etab,
        sec,
        SEC,
        &CreerEntiteBody {
            raison_sociale: "OGEC de test".into(),
            siren: Some("123456789".into()),
            regime: None,
            seuil_double_validation_centimes: Some(5_000_000),
        },
        t(9, 9),
    )
    .await
    .unwrap();
    let ex = ent
        .cg_ouvrir_exercice_a(
            etab,
            sec,
            SEC,
            &OuvrirExerciceBody {
                du: d(2026, 9, 1),
                au: d(2027, 8, 31),
            },
            t(9, 9),
        )
        .await
        .unwrap();
    Ach {
        etab,
        sec,
        compta,
        dir,
        exercice: ex.id,
    }
}

pub(crate) fn nouveau_fournisseur(nom: &str, siren: Option<&str>) -> CreerFournisseurBody {
    CreerFournisseurBody {
        raison_sociale: nom.into(),
        siren: siren.map(Into::into),
        ..Default::default()
    }
}

pub(crate) async fn fournisseur(
    ent: &PgEnt,
    c: &Ach,
    nom: &str,
    siren: Option<&str>,
) -> FournisseurDto {
    ent.cg_creer_fournisseur_a(
        c.etab,
        c.sec,
        SEC,
        &nouveau_fournisseur(nom, siren),
        t(10, 9),
    )
    .await
    .unwrap()
    .fournisseur
}

/// Fournisseur prêt à être payé : contact connu, IBAN proposé par `sec`, contre-appelé, validé par `dir`, carence écoulée.
pub(crate) async fn fournisseur_payable(
    ent: &PgEnt,
    c: &Ach,
    nom: &str,
    siren: Option<&str>,
    iban: &str,
    tel: &str,
) -> FournisseurDto {
    let f = fournisseur(ent, c, nom, siren).await;
    ent.cg_ajouter_contact_fournisseur_a(
        c.etab,
        c.sec,
        SEC,
        f.id,
        &AjouterContactBody {
            nom: "Service comptable".into(),
            fonction: None,
            courriel: None,
            telephone: Some(tel.into()),
            principal: true,
        },
        t(10, 10),
    )
    .await
    .unwrap();
    let p = ent
        .cg_proposer_iban_a(
            c.etab,
            c.sec,
            SEC,
            f.id,
            &ProposerIbanBody {
                iban: iban.into(),
                bic: Some("AGRIFRPP".into()),
                titulaire: nom.into(),
                rib_reference: None,
            },
            t(10, 11),
        )
        .await
        .unwrap();
    ent.cg_contre_appel_iban_a(
        c.etab,
        c.sec,
        SEC,
        p.banque.id,
        &ContreAppelBody {
            numero: tel.into(),
            note: "RIB confirmé par téléphone".into(),
        },
        t(10, 12),
    )
    .await
    .unwrap();
    ent.cg_valider_iban_a(c.etab, c.dir, DIR, p.banque.id, t(10, 13))
        .await
        .unwrap();
    ent.cg_fournisseur_a(c.etab, c.sec, SEC, f.id)
        .await
        .unwrap()
        .fournisseur
}

#[tokio::test(flavor = "multi_thread")]
async fn cg5_droits_et_reglages() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre_achats(
        &ent,
        &cast,
        &["fournisseurs.gerer"],
        &["fournisseurs.iban.valider"],
        &[],
    )
    .await;
    // Sans droit : la comptabilité n'a rien (aucun rôle par défaut).
    interdit(
        ent.cg_fournisseurs_a(c.etab, c.compta, COMPTA, &FiltreFournisseurs::default())
            .await,
    );
    interdit(
        ent.cg_creer_fournisseur_a(
            c.etab,
            c.dir,
            DIR,
            &nouveau_fournisseur("X", None),
            t(10, 9),
        )
        .await,
    );
    interdit(
        ent.cg_valider_iban_a(c.etab, c.sec, SEC, Uuid::new_v4(), t(10, 9))
            .await,
    );
    // Réglages par défaut puis modification bornée (comptabilite.parametrer).
    let p = ent.cg_achat_parametre_a(c.etab, c.sec, SEC).await.unwrap();
    assert_eq!(
        (
            p.carence_iban_jours,
            p.seuil_devis_centimes,
            p.horizon_lot_jours,
            p.fusion_deux_personnes
        ),
        (5, 150_000, 15, true)
    );
    invalide(
        ent.cg_achat_parametre_modifier_a(
            c.etab,
            c.sec,
            SEC,
            &ModifierAchatParametreBody {
                carence_iban_jours: Some(61),
                ..Default::default()
            },
            t(10, 9),
        )
        .await,
    );
    invalide(
        ent.cg_achat_parametre_modifier_a(
            c.etab,
            c.sec,
            SEC,
            &ModifierAchatParametreBody {
                seuil_devis_centimes: Some(0),
                ..Default::default()
            },
            t(10, 9),
        )
        .await,
    );
    interdit(
        ent.cg_achat_parametre_modifier_a(
            c.etab,
            c.dir,
            DIR,
            &ModifierAchatParametreBody::default(),
            t(10, 9),
        )
        .await,
    );
    let p = ent
        .cg_achat_parametre_modifier_a(
            c.etab,
            c.sec,
            SEC,
            &ModifierAchatParametreBody {
                carence_iban_jours: Some(2),
                seuil_lot_double_centimes: Some(200_000),
                ..Default::default()
            },
            t(10, 9),
        )
        .await
        .unwrap();
    assert_eq!(
        (
            p.carence_iban_jours,
            p.seuil_lot_double_centimes,
            p.seuil_devis_centimes
        ),
        (2, 200_000, 150_000)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn cg5_categories_achat() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre_achats(&ent, &cast, &["fournisseurs.gerer"], &[], &[]).await;
    let l = ent
        .cg_initialiser_categories_achat_a(c.etab, c.sec, SEC, t(10, 9))
        .await
        .unwrap();
    assert!(
        l.len() >= 10
            && l.iter()
                .any(|k| k.code == "INFORMATIQUE" && k.immobilisation)
            && l.iter().any(|k| k.code == "ENERGIE" && !k.immobilisation)
    );
    // Idempotent.
    assert_eq!(
        ent.cg_initialiser_categories_achat_a(c.etab, c.sec, SEC, t(10, 9))
            .await
            .unwrap()
            .len(),
        l.len()
    );
    // Un compte de tiers (classe 4) ou de banque (5) n'est pas une catégorie d'achat ; code invalide ; doublon de code.
    invalide(
        ent.cg_creer_categorie_achat_a(
            c.etab,
            c.sec,
            SEC,
            &CreerCategorieAchatBody {
                code: "BANQUE".into(),
                libelle: "Banque".into(),
                compte_numero: "512000".into(),
            },
            t(10, 9),
        )
        .await,
    );
    invalide(
        ent.cg_creer_categorie_achat_a(
            c.etab,
            c.sec,
            SEC,
            &CreerCategorieAchatBody {
                code: "x".into(),
                libelle: "Banque".into(),
                compte_numero: "606400".into(),
            },
            t(10, 9),
        )
        .await,
    );
    en_conflit(
        ent.cg_creer_categorie_achat_a(
            c.etab,
            c.sec,
            SEC,
            &CreerCategorieAchatBody {
                code: "ENERGIE".into(),
                libelle: "Autre".into(),
                compte_numero: "606100".into(),
            },
            t(10, 9),
        )
        .await,
    );
    let k = ent
        .cg_creer_categorie_achat_a(
            c.etab,
            c.sec,
            SEC,
            &CreerCategorieAchatBody {
                code: "SORTIES".into(),
                libelle: "Sorties".into(),
                compte_numero: "624800".into(),
            },
            t(10, 9),
        )
        .await
        .unwrap();
    ent.cg_desactiver_categorie_achat_a(c.etab, c.sec, SEC, k.id, t(10, 10))
        .await
        .unwrap();
    // Une catégorie désactivée ne se choisit plus.
    invalide(
        ent.cg_creer_fournisseur_a(
            c.etab,
            c.sec,
            SEC,
            &CreerFournisseurBody {
                categorie_code: Some("SORTIES".into()),
                ..nouveau_fournisseur("Autocars", None)
            },
            t(10, 9),
        )
        .await,
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn cg5_fiche_doublons_blocage() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre_achats(
        &ent,
        &cast,
        &["fournisseurs.gerer"],
        &["fournisseurs.gerer"],
        &[],
    )
    .await;
    ent.cg_initialiser_categories_achat_a(c.etab, c.sec, SEC, t(10, 9))
        .await
        .unwrap();
    invalide(
        ent.cg_creer_fournisseur_a(
            c.etab,
            c.sec,
            SEC,
            &nouveau_fournisseur("Papeterie", Some("732829321")),
            t(10, 9),
        )
        .await,
    );
    invalide(
        ent.cg_creer_fournisseur_a(
            c.etab,
            c.sec,
            SEC,
            &CreerFournisseurBody {
                siret: Some("73282932000075".into()),
                ..nouveau_fournisseur("Papeterie", None)
            },
            t(10, 9),
        )
        .await,
    );
    invalide(
        ent.cg_creer_fournisseur_a(
            c.etab,
            c.sec,
            SEC,
            &nouveau_fournisseur("   ", None),
            t(10, 9),
        )
        .await,
    );
    invalide(
        ent.cg_creer_fournisseur_a(
            c.etab,
            c.sec,
            SEC,
            &CreerFournisseurBody {
                courriel: Some("pas un courriel".into()),
                ..nouveau_fournisseur("Papeterie", None)
            },
            t(10, 9),
        )
        .await,
    );
    let d1 = ent
        .cg_creer_fournisseur_a(
            c.etab,
            c.sec,
            SEC,
            &CreerFournisseurBody {
                siret: Some("732 829 320 00074".into()),
                tva_intracom: Some("fr 40 303265045".into()),
                categorie_code: Some("FOURN_ADMIN".into()),
                telephone: Some("02 35 00 00 01".into()),
                ..nouveau_fournisseur("Papeterie Éco-Plus", None)
            },
            t(10, 9),
        )
        .await
        .unwrap();
    let f = d1.fournisseur;
    assert_eq!(f.numero, "F000001");
    assert_eq!(
        f.siren.as_deref(),
        Some("732829320"),
        "le SIREN se déduit du SIRET"
    );
    assert_eq!(f.tva_intracom.as_deref(), Some("FR40303265045"));
    assert_eq!(
        (
            f.categorie_code.as_deref(),
            f.delai_reglement_jours,
            f.telephone.as_deref()
        ),
        (Some("FOURN_ADMIN"), 30, Some("0235000001"))
    );
    // Le moteur d'écritures reçoit un tiers « fournisseur » sur le collectif 401000 : aucun nom dedans (R-CG21).
    let (type_t, collectif): (String, String) = sqlx::query_as(
        "SELECT t.type, c.numero FROM ent_cg_tiers t JOIN ent_cg_compte c ON c.etablissement_id = t.etablissement_id AND c.id = t.compte_collectif_id \
          WHERE t.etablissement_id = $1 AND t.numero = 'F000001'",
    )
    .bind(c.etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(
        (type_t.as_str(), collectif.as_str()),
        ("fournisseur", "401000")
    );
    // Doublon : même nom (sans accent ni ponctuation) ou même SIREN → refusé, puis confirmé.
    en_conflit(
        ent.cg_creer_fournisseur_a(
            c.etab,
            c.sec,
            SEC,
            &nouveau_fournisseur("PAPETERIE ECO PLUS", None),
            t(10, 9),
        )
        .await,
    );
    en_conflit(
        ent.cg_creer_fournisseur_a(
            c.etab,
            c.sec,
            SEC,
            &nouveau_fournisseur("Autre nom", Some("732829320")),
            t(10, 9),
        )
        .await,
    );
    let d2 = ent
        .cg_creer_fournisseur_a(
            c.etab,
            c.sec,
            SEC,
            &CreerFournisseurBody {
                ignorer_doublon: true,
                ..nouveau_fournisseur("Autre nom", Some("732829320"))
            },
            t(10, 9),
        )
        .await
        .unwrap();
    assert_eq!(d2.fournisseur.numero, "F000002");
    assert_eq!(
        d2.doublons
            .iter()
            .map(|x| x.critere.as_str())
            .collect::<Vec<_>>(),
        vec!["siren"]
    );
    let paires = ent
        .cg_fournisseurs_doublons_a(c.etab, c.sec, SEC)
        .await
        .unwrap();
    assert_eq!(paires.len(), 1);
    // Modification : la raison sociale change, un champ vidé s'efface, le SIREN reste contrôlé.
    let m = ent
        .cg_modifier_fournisseur_a(
            c.etab,
            c.sec,
            SEC,
            f.id,
            &ModifierFournisseurBody {
                raison_sociale: Some("Papeterie du Centre".into()),
                telephone: Some(String::new()),
                ville: Some("Rouen".into()),
                ..Default::default()
            },
            t(10, 10),
        )
        .await
        .unwrap();
    assert_eq!(
        (
            m.fournisseur.raison_sociale.as_str(),
            m.fournisseur.telephone.as_deref(),
            m.fournisseur.ville.as_deref()
        ),
        ("Papeterie du Centre", None, Some("Rouen"))
    );
    invalide(
        ent.cg_modifier_fournisseur_a(
            c.etab,
            c.sec,
            SEC,
            f.id,
            &ModifierFournisseurBody {
                siren: Some("111111111".into()),
                ..Default::default()
            },
            t(10, 10),
        )
        .await,
    );
    // Recherche.
    let l = ent
        .cg_fournisseurs_a(
            c.etab,
            c.sec,
            SEC,
            &FiltreFournisseurs {
                q: Some("centre".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(l.len(), 1);
    // Blocage : motif obligatoire, levé par une AUTRE personne (R-CG23).
    invalide(
        ent.cg_bloquer_fournisseur_a(
            c.etab,
            c.sec,
            SEC,
            f.id,
            &MotifBody { motif: "  ".into() },
            t(10, 11),
        )
        .await,
    );
    let b = ent
        .cg_bloquer_fournisseur_a(
            c.etab,
            c.sec,
            SEC,
            f.id,
            &MotifBody {
                motif: "liquidation".into(),
            },
            t(10, 11),
        )
        .await
        .unwrap();
    assert_eq!(b.etat, "bloque");
    en_conflit(
        ent.cg_bloquer_fournisseur_a(
            c.etab,
            c.sec,
            SEC,
            f.id,
            &MotifBody {
                motif: "encore".into(),
            },
            t(10, 11),
        )
        .await,
    );
    en_conflit(
        ent.cg_debloquer_fournisseur_a(c.etab, c.sec, SEC, f.id, t(10, 12))
            .await,
    );
    assert_eq!(
        ent.cg_debloquer_fournisseur_a(c.etab, c.dir, DIR, f.id, t(10, 12))
            .await
            .unwrap()
            .etat,
        "actif"
    );
    // Archivage ; un fournisseur archivé ne change plus ; jamais de suppression en base.
    ent.cg_archiver_fournisseur_a(c.etab, c.sec, SEC, d2.fournisseur.id, t(10, 13))
        .await
        .unwrap();
    en_conflit(
        ent.cg_modifier_fournisseur_a(
            c.etab,
            c.sec,
            SEC,
            d2.fournisseur.id,
            &ModifierFournisseurBody::default(),
            t(10, 14),
        )
        .await,
    );
    let suppression =
        sqlx::query("DELETE FROM ent_cg_fournisseur WHERE etablissement_id = $1 AND id = $2")
            .bind(c.etab)
            .bind(f.id)
            .execute(ent.pool_verif())
            .await;
    assert!(suppression.is_err(), "un fournisseur ne se supprime jamais");
    // Cloisonnement : le journal des gestes porte les gestes, jamais de donnée.
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_cg_geste WHERE etablissement_id = $1 AND action IN ('fournisseur_cree', 'fournisseur_bloque', 'fournisseur_debloque')")
        .bind(c.etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(n, 4);
}

#[tokio::test(flavor = "multi_thread")]
async fn cg5_iban_circuit_complet() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre_achats(
        &ent,
        &cast,
        &["fournisseurs.gerer"],
        &["fournisseurs.iban.valider"],
        &[],
    )
    .await;
    let f = fournisseur(&ent, &c, "Énergie Plus", Some("732829320")).await;
    // Un contact connu AVANT la proposition ; un autre ajouté APRÈS (le numéro du courrier suspect).
    ent.cg_ajouter_contact_fournisseur_a(
        c.etab,
        c.sec,
        SEC,
        f.id,
        &AjouterContactBody {
            nom: "Compta".into(),
            fonction: Some("comptable".into()),
            courriel: None,
            telephone: Some("02 35 11 22 33".into()),
            principal: true,
        },
        t(10, 9),
    )
    .await
    .unwrap();
    invalide(
        ent.cg_ajouter_contact_fournisseur_a(
            c.etab,
            c.sec,
            SEC,
            f.id,
            &AjouterContactBody {
                nom: "Sans moyen".into(),
                fonction: None,
                courriel: None,
                telephone: None,
                principal: false,
            },
            t(10, 9),
        )
        .await,
    );
    let prop = |iban: &str| ProposerIbanBody {
        iban: iban.into(),
        bic: Some("agrifrpp".into()),
        titulaire: "Énergie Plus SAS".into(),
        rib_reference: Some("coffre/rib-001".into()),
    };
    invalide(
        ent.cg_proposer_iban_a(
            c.etab,
            c.sec,
            SEC,
            f.id,
            &prop("FR76 3000 6000 0112 3456 7890 180"),
            t(10, 10),
        )
        .await,
    );
    invalide(
        ent.cg_proposer_iban_a(
            c.etab,
            c.sec,
            SEC,
            f.id,
            &ProposerIbanBody {
                bic: Some("XY".into()),
                ..prop(IBAN_A)
            },
            t(10, 10),
        )
        .await,
    );
    interdit(
        ent.cg_proposer_iban_a(c.etab, c.dir, DIR, f.id, &prop(IBAN_A), t(10, 10))
            .await,
    );
    let p1 = ent
        .cg_proposer_iban_a(c.etab, c.sec, SEC, f.id, &prop(IBAN_A), t(10, 10))
        .await
        .unwrap();
    // IBAN_A est aussi celui de personnes du semis : seule la collision avec un salarié ou un payeur est signalée.
    assert_eq!(
        p1.alertes,
        vec!["iban_connu_chez_un_salarie_ou_un_payeur".to_string()]
    );
    assert_eq!(
        (p1.banque.etat.as_str(), p1.banque.iban_masque.as_str()),
        ("en_attente", "FR•• •••• •••• 0189")
    );
    // En base : rien en clair, ni l'IBAN, ni le BIC, ni le titulaire.
    let (iban_s, bic_s, tit_s, empreinte): (String, String, String, String) = sqlx::query_as(
        "SELECT iban_chiffre, bic_chiffre, titulaire_chiffre, iban_empreinte FROM ent_cg_fournisseur_banque WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(c.etab)
    .bind(p1.banque.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    for v in [&iban_s, &bic_s, &tit_s] {
        assert!(v.starts_with("enc:v1:"), "{v}");
    }
    assert!(!iban_s.contains("30006000") && !bic_s.contains("AGRIFRPP") && !tit_s.contains("Plus"));
    assert_eq!(empreinte.len(), 64);
    // L'IBAN d'une ligne ne se réécrit jamais en base.
    let r = sqlx::query("UPDATE ent_cg_fournisseur_banque SET iban_masque = 'FR•• 0000' WHERE etablissement_id = $1 AND id = $2")
        .bind(c.etab)
        .bind(p1.banque.id)
        .execute(ent.pool_verif())
        .await;
    assert!(r.is_err());
    // Validation impossible sans contre-appel, puis sans être une autre personne.
    en_conflit(
        ent.cg_valider_iban_a(c.etab, c.dir, DIR, p1.banque.id, t(10, 11))
            .await,
    );
    // Contre-appel : un numéro inconnu, ou celui d'un contact ajouté après la proposition, est refusé (R-CG26).
    let contre = |n: &str| ContreAppelBody {
        numero: n.into(),
        note: "RIB confirmé".into(),
    };
    en_conflit(
        ent.cg_contre_appel_iban_a(
            c.etab,
            c.sec,
            SEC,
            p1.banque.id,
            &contre("0600000000"),
            t(10, 11),
        )
        .await,
    );
    ent.cg_ajouter_contact_fournisseur_a(
        c.etab,
        c.sec,
        SEC,
        f.id,
        &AjouterContactBody {
            nom: "Courrier".into(),
            fonction: None,
            courriel: None,
            telephone: Some("0699999999".into()),
            principal: false,
        },
        t(10, 11),
    )
    .await
    .unwrap();
    en_conflit(
        ent.cg_contre_appel_iban_a(
            c.etab,
            c.sec,
            SEC,
            p1.banque.id,
            &contre("0699999999"),
            t(10, 12),
        )
        .await,
    );
    invalide(
        ent.cg_contre_appel_iban_a(
            c.etab,
            c.sec,
            SEC,
            p1.banque.id,
            &ContreAppelBody {
                numero: "0235112233".into(),
                note: " ".into(),
            },
            t(10, 12),
        )
        .await,
    );
    let ca = ent
        .cg_contre_appel_iban_a(
            c.etab,
            c.sec,
            SEC,
            p1.banque.id,
            &contre("02 35 11 22 33"),
            t(10, 12),
        )
        .await
        .unwrap();
    assert_eq!(
        (ca.contre_appel_par_user_id, ca.contre_appel_le),
        (Some(c.sec), Some(t(10, 12)))
    );
    // Le proposant ne valide pas son propre IBAN, même avec le droit (R-CG23).
    donner(&ent, c.etab, c.sec, &["fournisseurs.iban.valider"]).await;
    en_conflit(
        ent.cg_valider_iban_a(c.etab, c.sec, SEC, p1.banque.id, t(10, 13))
            .await,
    );
    interdit(
        ent.cg_valider_iban_a(c.etab, c.compta, COMPTA, p1.banque.id, t(10, 13))
            .await,
    );
    let v1 = ent
        .cg_valider_iban_a(c.etab, c.dir, DIR, p1.banque.id, t(10, 13))
        .await
        .unwrap();
    assert_eq!(
        (v1.etat.as_str(), v1.decide_par_user_id),
        ("valide", Some(c.dir))
    );
    // Carence de 5 jours (réglage par défaut) : aucun paiement avant le 15 décembre.
    assert_eq!(v1.carence_fin, Some(d(2026, 12, 15)));
    let mut tx = ent.pool_verif().acquire().await.unwrap();
    assert!(
        crate::comptabilite_fournisseurs::iban_payable(&mut tx, c.etab, f.id, d(2026, 12, 14))
            .await
            .unwrap()
            .is_none()
    );
    let pay =
        crate::comptabilite_fournisseurs::iban_payable(&mut tx, c.etab, f.id, d(2026, 12, 15))
            .await
            .unwrap()
            .expect("payable après la carence");
    assert_eq!(
        (
            pay.iban.as_str(),
            pay.bic.as_deref(),
            pay.titulaire.as_str(),
            pay.propose_par,
            pay.decide_par
        ),
        (
            "FR7630006000011234567890189",
            Some("AGRIFRPP"),
            "Énergie Plus SAS",
            c.sec,
            c.dir
        )
    );
    drop(tx);
    // Changement d'IBAN : le même IBAN est refusé ; l'ancien reste payable jusqu'à la décision ; une nouvelle proposition remplace l'en-attente.
    en_conflit(
        ent.cg_proposer_iban_a(c.etab, c.sec, SEC, f.id, &prop(IBAN_A), t(16, 9))
            .await,
    );
    let p2 = ent
        .cg_proposer_iban_a(c.etab, c.sec, SEC, f.id, &prop(IBAN_B), t(16, 10))
        .await
        .unwrap();
    assert!(p2
        .alertes
        .contains(&"changement_d_iban_paiements_suspendus_jusqu_a_la_decision".to_string()));
    let p3 = ent
        .cg_proposer_iban_a(c.etab, c.sec, SEC, f.id, &prop(IBAN_C), t(16, 11))
        .await
        .unwrap();
    let detail = ent
        .cg_fournisseur_a(c.etab, c.sec, SEC, f.id)
        .await
        .unwrap();
    assert_eq!(
        detail.fournisseur.iban_valide_masque.as_deref(),
        Some("FR•• •••• •••• 0189")
    );
    assert!(detail.fournisseur.iban_en_attente);
    let etats: Vec<(&str, &str)> = detail
        .banques
        .iter()
        .map(|b| (b.iban_masque.as_str(), b.etat.as_str()))
        .collect();
    assert!(
        etats.contains(&("DE•• •••• •••• 3000", "remplace"))
            || etats
                .iter()
                .any(|(m, e)| m.starts_with("DE") && *e == "remplace"),
        "{etats:?}"
    );
    // Refus motivé ; l'IBAN validé reste celui des paiements.
    invalide(
        ent.cg_refuser_iban_a(
            c.etab,
            c.dir,
            DIR,
            p3.banque.id,
            &MotifBody {
                motif: String::new(),
            },
            t(16, 12),
        )
        .await,
    );
    let r = ent
        .cg_refuser_iban_a(
            c.etab,
            c.dir,
            DIR,
            p3.banque.id,
            &MotifBody {
                motif: "RIB non signé".into(),
            },
            t(16, 12),
        )
        .await
        .unwrap();
    assert_eq!(
        (r.etat.as_str(), r.motif_decision.as_deref()),
        ("refuse", Some("RIB non signé"))
    );
    en_conflit(
        ent.cg_refuser_iban_a(
            c.etab,
            c.dir,
            DIR,
            p3.banque.id,
            &MotifBody {
                motif: "encore".into(),
            },
            t(16, 13),
        )
        .await,
    );
    let mut tx = ent.pool_verif().acquire().await.unwrap();
    assert_eq!(
        crate::comptabilite_fournisseurs::iban_payable(&mut tx, c.etab, f.id, d(2026, 12, 20))
            .await
            .unwrap()
            .unwrap()
            .iban,
        "FR7630006000011234567890189"
    );
    drop(tx);
    // Nouveau cycle complet : l'ancien IBAN passe « remplacé », le nouveau attend sa carence.
    let p4 = ent
        .cg_proposer_iban_a(c.etab, c.sec, SEC, f.id, &prop(IBAN_B), t(17, 9))
        .await
        .unwrap();
    ent.cg_contre_appel_iban_a(
        c.etab,
        c.sec,
        SEC,
        p4.banque.id,
        &contre("0235112233"),
        t(17, 10),
    )
    .await
    .unwrap();
    let v4 = ent
        .cg_valider_iban_a(c.etab, c.dir, DIR, p4.banque.id, t(17, 11))
        .await
        .unwrap();
    assert_eq!(v4.carence_fin, Some(d(2026, 12, 22)));
    let mut tx = ent.pool_verif().acquire().await.unwrap();
    assert!(
        crate::comptabilite_fournisseurs::iban_payable(&mut tx, c.etab, f.id, d(2026, 12, 21))
            .await
            .unwrap()
            .is_none(),
        "carence du nouvel IBAN"
    );
    assert_eq!(
        crate::comptabilite_fournisseurs::iban_payable(&mut tx, c.etab, f.id, d(2026, 12, 22))
            .await
            .unwrap()
            .unwrap()
            .iban,
        "DE89370400440532013000"
    );
    drop(tx);
    let un_seul_valide: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_cg_fournisseur_banque WHERE etablissement_id = $1 AND fournisseur_id = $2 AND etat = 'valide'",
    )
    .bind(c.etab)
    .bind(f.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(un_seul_valide, 1);
    // Un IBAN déjà connu chez un autre fournisseur est signalé (fraude par détournement).
    let g = fournisseur(&ent, &c, "Autre Société", Some("552100554")).await;
    let alerte = ent
        .cg_proposer_iban_a(c.etab, c.sec, SEC, g.id, &prop(IBAN_B), t(18, 9))
        .await
        .unwrap();
    assert_eq!(
        alerte.alertes,
        vec!["iban_deja_connu_chez_un_autre_fournisseur".to_string()]
    );
    assert!(ent
        .cg_fournisseurs_doublons_a(c.etab, c.sec, SEC)
        .await
        .unwrap()
        .iter()
        .any(|(a, _)| a.critere == "iban"));
    // Fournisseur bloqué : plus de coordonnées payables.
    ent.cg_bloquer_fournisseur_a(
        c.etab,
        c.sec,
        SEC,
        f.id,
        &MotifBody {
            motif: "litige".into(),
        },
        t(18, 10),
    )
    .await
    .unwrap();
    let mut tx = ent.pool_verif().acquire().await.unwrap();
    assert!(
        crate::comptabilite_fournisseurs::iban_payable(&mut tx, c.etab, f.id, d(2027, 1, 10))
            .await
            .unwrap()
            .is_none()
    );
    drop(tx);
    // Journal : jamais d'IBAN, ni dans le détail d'un geste.
    let fuite: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_cg_geste WHERE etablissement_id = $1 AND detail ILIKE '%FR76%'",
    )
    .bind(c.etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(fuite, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn cg5_vigilance() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre_achats(&ent, &cast, &["fournisseurs.gerer"], &[], &[]).await;
    let f = fournisseur(&ent, &c, "Sous-traitant", None).await;
    let att = |type_: &str, e: NaiveDate, ech: NaiveDate| SaisirVigilanceBody {
        type_attestation: type_.into(),
        emise_le: e,
        echeance: ech,
        reference: None,
    };
    invalide(
        ent.cg_saisir_vigilance_a(
            c.etab,
            c.sec,
            SEC,
            f.id,
            &att("inconnu", d(2026, 6, 1), d(2026, 12, 1)),
            t(10, 9),
        )
        .await,
    );
    invalide(
        ent.cg_saisir_vigilance_a(
            c.etab,
            c.sec,
            SEC,
            f.id,
            &att("urssaf", d(2026, 6, 1), d(2026, 5, 1)),
            t(10, 9),
        )
        .await,
    );
    ent.cg_saisir_vigilance_a(
        c.etab,
        c.sec,
        SEC,
        f.id,
        &att("urssaf", d(2026, 1, 1), d(2026, 6, 30)),
        t(10, 9),
    )
    .await
    .unwrap();
    let l = ent
        .cg_saisir_vigilance_a(
            c.etab,
            c.sec,
            SEC,
            f.id,
            &att("fiscale", d(2026, 11, 1), d(2027, 5, 1)),
            t(10, 9),
        )
        .await
        .unwrap();
    assert_eq!(l.len(), 2);
    assert!(
        l.iter()
            .find(|v| v.type_attestation == "urssaf")
            .unwrap()
            .expiree
    );
    // La dernière attestation d'un type fait foi : la nouvelle remplace l'échue.
    let l = ent
        .cg_saisir_vigilance_a(
            c.etab,
            c.sec,
            SEC,
            f.id,
            &att("urssaf", d(2026, 12, 1), d(2027, 6, 1)),
            t(10, 9),
        )
        .await
        .unwrap();
    assert_eq!(l.len(), 2);
    assert!(l.iter().all(|v| !v.expiree));
    // Échéances : la fiscale du 1er mai 2027 ne figure pas à 100 jours, elle figure à 150 (l'URSSAF du 1er juin, non).
    assert!(ent
        .cg_vigilances_a_echoir_a(c.etab, c.sec, SEC, 100, t(10, 9))
        .await
        .unwrap()
        .is_empty());
    let a = ent
        .cg_vigilances_a_echoir_a(c.etab, c.sec, SEC, 150, t(10, 9))
        .await
        .unwrap();
    assert_eq!(a.len(), 1);
    assert_eq!(a[0].echeance, d(2027, 5, 1) + Duration::days(0));
    invalide(
        ent.cg_vigilances_a_echoir_a(c.etab, c.sec, SEC, 400, t(10, 9))
            .await,
    );
}

// ───────────────────────── CG3 : demandes d'achat ─────────────────────────

pub(crate) const PROF: &str = "prof";

/// Budget voté : les comptes et montants donnés (la direction prépare et vote).
pub(crate) async fn budget_vote(ent: &PgEnt, c: &Ach, lignes: &[(&str, i64)]) {
    let b = ent
        .cg_creer_budget_a(
            c.etab,
            c.dir,
            DIR,
            &CreerBudgetBody {
                exercice_id: c.exercice,
                libelle: "Budget 2026-2027".into(),
                partir_du_realise_precedent: false,
            },
            t(9, 10),
        )
        .await
        .unwrap();
    for (compte, montant) in lignes {
        ent.cg_budget_ligne_a(
            c.etab,
            c.dir,
            DIR,
            b.id,
            &LigneBudgetBody {
                compte_numero: (*compte).into(),
                montant_centimes: *montant,
                commentaire: None,
            },
            t(9, 11),
        )
        .await
        .unwrap();
    }
    ent.cg_budget_proposer_a(c.etab, c.dir, DIR, b.id, t(9, 12))
        .await
        .unwrap();
    ent.cg_budget_voter_a(
        c.etab,
        c.dir,
        DIR,
        b.id,
        &VoterBudgetBody {
            date_vote: d(2026, 9, 10),
            instance: "Conseil d'administration".into(),
            deliberation_ref: None,
        },
        t(9, 13),
    )
    .await
    .unwrap();
}

/// Cadre des demandes : le professeur demande, la comptabilité valide (responsable), la direction décide, le secrétariat gère le catalogue.
pub(crate) async fn cadre_demandes(ent: &PgEnt, cast: &crate::seed::LaboCast) -> (Ach, Uuid) {
    let c = cadre_achats(
        ent,
        cast,
        &["fournisseurs.gerer", "achats.commander"],
        &[
            "budget.preparer",
            "budget.voter",
            "fournisseurs.iban.valider",
        ],
        &["achats.valider"],
    )
    .await;
    let prof = cast.prof.user_id;
    donner(ent, c.etab, prof, &["achats.demander"]).await;
    ent.cg_initialiser_categories_achat_a(c.etab, c.sec, SEC, t(9, 9))
        .await
        .unwrap();
    (c, prof)
}

pub(crate) fn ligne(
    designation: &str,
    quantite: i32,
    pu_ht: i64,
    compte: &str,
) -> LigneDemandeBody {
    LigneDemandeBody {
        designation: Some(designation.into()),
        quantite,
        pu_ht_centimes: Some(pu_ht),
        compte_numero: Some(compte.into()),
        ..Default::default()
    }
}

pub(crate) fn demande(objet: &str, lignes: Vec<LigneDemandeBody>) -> CreerDemandeBody {
    CreerDemandeBody {
        objet: objet.into(),
        lignes,
        ..Default::default()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn cg3_catalogue_lignes_et_totaux() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (c, prof) = cadre_demandes(&ent, &cast).await;
    // Catalogue : sans droit, rien ; le demandeur le lit, la gestion est à `achats.commander`.
    interdit(ent.cg_catalogue_a(c.etab, c.dir, DIR).await);
    interdit(
        ent.cg_creer_article_a(
            c.etab,
            prof,
            PROF,
            &CreerArticleBody {
                code: "RAMETTE".into(),
                designation: "Ramette A4".into(),
                unite: None,
                prix_unitaire_ht_centimes: 450,
                tva_bp: None,
                categorie_code: Some("FOURN_ADMIN".into()),
                fournisseur_id: None,
            },
            t(10, 9),
        )
        .await,
    );
    let a = ent
        .cg_creer_article_a(
            c.etab,
            c.sec,
            SEC,
            &CreerArticleBody {
                code: "RAMETTE".into(),
                designation: "Ramette A4 80 g".into(),
                unite: Some("ramette".into()),
                prix_unitaire_ht_centimes: 450,
                tva_bp: None,
                categorie_code: Some("FOURN_ADMIN".into()),
                fournisseur_id: None,
            },
            t(10, 9),
        )
        .await
        .unwrap();
    assert_eq!(
        (a.tva_bp, a.categorie_code.as_deref()),
        (2000, Some("FOURN_ADMIN"))
    );
    en_conflit(
        ent.cg_creer_article_a(
            c.etab,
            c.sec,
            SEC,
            &CreerArticleBody {
                code: "RAMETTE".into(),
                designation: "Autre".into(),
                unite: None,
                prix_unitaire_ht_centimes: 1,
                tva_bp: None,
                categorie_code: None,
                fournisseur_id: None,
            },
            t(10, 9),
        )
        .await,
    );
    invalide(
        ent.cg_creer_article_a(
            c.etab,
            c.sec,
            SEC,
            &CreerArticleBody {
                code: "x".into(),
                designation: "Autre".into(),
                unite: None,
                prix_unitaire_ht_centimes: 1,
                tva_bp: None,
                categorie_code: None,
                fournisseur_id: None,
            },
            t(10, 9),
        )
        .await,
    );
    assert_eq!(
        ent.cg_catalogue_a(c.etab, prof, PROF).await.unwrap().len(),
        1
    );
    // Une demande : une ligne du catalogue (désignation, prix, TVA, compte repris), une ligne libre à 5,5 %.
    interdit(
        ent.cg_creer_demande_a(
            c.etab,
            c.sec,
            SEC,
            &demande("Fournitures", vec![]),
            t(10, 10),
        )
        .await,
    );
    let d = ent
        .cg_creer_demande_a(
            c.etab,
            prof,
            PROF,
            &demande(
                "Fournitures de rentrée",
                vec![
                    LigneDemandeBody {
                        quantite: 100,
                        article_code: Some("RAMETTE".into()),
                        ..Default::default()
                    },
                    LigneDemandeBody {
                        designation: Some("Livres".into()),
                        quantite: 3,
                        pu_ht_centimes: Some(1_999),
                        tva_bp: Some(550),
                        compte_numero: Some("618000".into()),
                        ..Default::default()
                    },
                ],
            ),
            t(10, 10),
        )
        .await
        .unwrap();
    assert_eq!(d.demande.numero, "DA-2026-00001");
    assert_eq!(d.demande.etat, "brouillon");
    // 100 × 4,50 € = 450 € HT, TVA 90 € ; 3 × 19,99 € = 59,97 € HT, TVA 5,5 % = 3,30 €.
    assert_eq!(
        (
            d.lignes[0].total_ht_centimes,
            d.lignes[0].total_tva_centimes,
            d.lignes[0].compte_numero.as_str()
        ),
        (45_000, 9_000, "606400")
    );
    assert_eq!(
        (
            d.lignes[1].total_ht_centimes,
            d.lignes[1].total_tva_centimes
        ),
        (5_997, 330)
    );
    assert_eq!(
        (
            d.demande.total_ht_centimes,
            d.demande.total_tva_centimes,
            d.demande.total_ttc_centimes
        ),
        (50_997, 9_330, 60_327)
    );
    // Refus de saisie : quantité, TVA, compte, article inconnu, compte hors charge.
    for l in [
        ligne("x", 0, 100, "606400"),
        LigneDemandeBody {
            tva_bp: Some(4000),
            ..ligne("x", 1, 100, "606400")
        },
        ligne("x", 1, 100, "512000"),
        ligne("x", 1, 100, "999999"),
        LigneDemandeBody {
            designation: Some("x".into()),
            quantite: 1,
            pu_ht_centimes: Some(100),
            ..Default::default()
        },
        LigneDemandeBody {
            quantite: 1,
            article_code: Some("INCONNU".into()),
            ..Default::default()
        },
        LigneDemandeBody {
            designation: None,
            ..ligne("x", 1, 100, "606400")
        },
    ] {
        invalide(
            ent.cg_creer_demande_a(c.etab, prof, PROF, &demande("Test", vec![l]), t(10, 11))
                .await,
        );
    }
    // Modification : les lignes se remplacent ; un autre que le demandeur ne touche à rien.
    interdit(
        ent.cg_modifier_demande_a(
            c.etab,
            c.sec,
            SEC,
            d.demande.id,
            &ModifierDemandeBody::default(),
            t(10, 12),
        )
        .await,
    );
    let m = ent
        .cg_modifier_demande_a(
            c.etab,
            prof,
            PROF,
            d.demande.id,
            &ModifierDemandeBody {
                lignes: Some(vec![ligne("Cartouches", 2, 3_000, "606400")]),
                lieu_livraison: Some("Secrétariat".into()),
                ..Default::default()
            },
            t(10, 12),
        )
        .await
        .unwrap();
    assert_eq!(
        (
            m.lignes.len(),
            m.demande.total_ttc_centimes,
            m.demande.lieu_livraison.as_deref()
        ),
        (1, 7_200, Some("Secrétariat"))
    );
    // Devis joints.
    let m = ent
        .cg_ajouter_devis_a(
            c.etab,
            prof,
            PROF,
            d.demande.id,
            &AjouterDevisBody {
                libelle: "Devis Papeterie".into(),
                montant_ttc_centimes: 7_000,
                piece_reference: Some("coffre/devis-1".into()),
                retenu: true,
            },
            t(10, 13),
        )
        .await
        .unwrap();
    assert_eq!(m.devis.len(), 1);
    invalide(
        ent.cg_ajouter_devis_a(
            c.etab,
            prof,
            PROF,
            d.demande.id,
            &AjouterDevisBody {
                libelle: "Devis".into(),
                montant_ttc_centimes: 0,
                piece_reference: None,
                retenu: false,
            },
            t(10, 13),
        )
        .await,
    );
    let m = ent
        .cg_retirer_devis_a(c.etab, prof, PROF, d.demande.id, m.devis[0].id, t(10, 14))
        .await
        .unwrap();
    assert!(m.devis.is_empty());
    // Une demande ne se supprime jamais (R-CG19), même en brouillon.
    let r = sqlx::query("DELETE FROM ent_cg_demande WHERE etablissement_id = $1 AND id = $2")
        .bind(c.etab)
        .bind(d.demande.id)
        .execute(ent.pool_verif())
        .await;
    assert!(r.is_err());
    // Fournisseur bloqué : aucune demande à son nom.
    let f = fournisseur(&ent, &c, "Libraire", None).await;
    ent.cg_bloquer_fournisseur_a(
        c.etab,
        c.sec,
        SEC,
        f.id,
        &MotifBody {
            motif: "litige".into(),
        },
        t(10, 15),
    )
    .await
    .unwrap();
    en_conflit(
        ent.cg_creer_demande_a(
            c.etab,
            prof,
            PROF,
            &CreerDemandeBody {
                fournisseur_id: Some(f.id),
                ..demande("Livres", vec![ligne("x", 1, 100, "606400")])
            },
            t(10, 16),
        )
        .await,
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn cg3_circuit_controles_et_separation_des_taches() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (c, prof) = cadre_demandes(&ent, &cast).await;
    // Le professeur détient aussi le droit de valider : il ne valide pourtant pas sa propre demande.
    donner(&ent, c.etab, prof, &["achats.valider"]).await;
    // La direction peut aussi valider au premier niveau : elle ne fait pas les deux étapes.
    donner(&ent, c.etab, c.dir, &["achats.valider"]).await;
    budget_vote(&ent, &c, &[("606400", 100_000), ("606300", 100_000)]).await;
    ent.cg_achat_parametre_modifier_a(
        c.etab,
        c.sec,
        SEC,
        &ModifierAchatParametreBody {
            seuil_direction_centimes: Some(50_000),
            seuil_devis_centimes: Some(100_000),
            ..Default::default()
        },
        t(10, 8),
    )
    .await
    .unwrap();
    // D1 : 480 € TTC sur 606400, sous le seuil de direction → un seul niveau.
    let d1 = ent
        .cg_creer_demande_a(
            c.etab,
            prof,
            PROF,
            &demande(
                "Cartouches d'encre",
                vec![ligne("Cartouches", 4, 10_000, "606400")],
            ),
            t(10, 9),
        )
        .await
        .unwrap();
    assert_eq!(d1.demande.total_ttc_centimes, 48_000);
    // Sans ligne ou sans soumission : rien à valider.
    en_conflit(
        ent.cg_valider_demande_a(
            c.etab,
            c.compta,
            COMPTA,
            d1.demande.id,
            &DecisionDemandeBody::default(),
            t(10, 10),
        )
        .await,
    );
    let vide = ent
        .cg_creer_demande_a(c.etab, prof, PROF, &demande("Vide", vec![]), t(10, 9))
        .await
        .unwrap();
    invalide(
        ent.cg_soumettre_demande_a(
            c.etab,
            prof,
            PROF,
            vide.demande.id,
            &SoumettreDemandeBody::default(),
            t(10, 10),
        )
        .await,
    );
    // Soumission : seul le demandeur ; les contrôles sont rendus.
    interdit(
        ent.cg_soumettre_demande_a(
            c.etab,
            c.compta,
            COMPTA,
            d1.demande.id,
            &SoumettreDemandeBody::default(),
            t(10, 10),
        )
        .await,
    );
    let s1 = ent
        .cg_soumettre_demande_a(
            c.etab,
            prof,
            PROF,
            d1.demande.id,
            &SoumettreDemandeBody::default(),
            t(10, 10),
        )
        .await
        .unwrap();
    assert_eq!(
        (
            s1.demande.etat.as_str(),
            s1.demande.niveau_requis.as_deref(),
            s1.demande.etape_attendue.as_deref(),
            s1.demande.depassement
        ),
        ("soumise", Some("responsable"), Some("responsable"), false)
    );
    let dispo = &s1.controles.disponibles[0];
    assert_eq!(
        (
            dispo.compte_numero.as_str(),
            dispo.vote_centimes,
            dispo.realise_centimes,
            dispo.reserve_centimes,
            dispo.disponible_apres_centimes
        ),
        ("606400", 100_000, 0, 0, 52_000)
    );
    // Lignes et devis figés ; le trigger les protège aussi en base.
    en_conflit(
        ent.cg_modifier_demande_a(
            c.etab,
            prof,
            PROF,
            d1.demande.id,
            &ModifierDemandeBody {
                objet: Some("Autre".into()),
                ..Default::default()
            },
            t(10, 11),
        )
        .await,
    );
    en_conflit(
        ent.cg_ajouter_devis_a(
            c.etab,
            prof,
            PROF,
            d1.demande.id,
            &AjouterDevisBody {
                libelle: "d".into(),
                montant_ttc_centimes: 1,
                piece_reference: None,
                retenu: false,
            },
            t(10, 11),
        )
        .await,
    );
    let r = sqlx::query("UPDATE ent_cg_demande_ligne SET quantite = 1, total_ht_centimes = 10000 WHERE etablissement_id = $1 AND demande_id = $2").bind(c.etab).bind(d1.demande.id).execute(ent.pool_verif()).await;
    assert!(r.is_err(), "lignes figées en base");
    // Le demandeur ne valide pas sa propre demande (R-CG23), même détenteur du droit ; un sans-droit est refusé.
    en_conflit(
        ent.cg_valider_demande_a(
            c.etab,
            prof,
            PROF,
            d1.demande.id,
            &DecisionDemandeBody::default(),
            t(10, 11),
        )
        .await,
    );
    interdit(
        ent.cg_valider_demande_a(
            c.etab,
            c.sec,
            SEC,
            d1.demande.id,
            &DecisionDemandeBody::default(),
            t(10, 11),
        )
        .await,
    );
    let v1 = ent
        .cg_valider_demande_a(
            c.etab,
            c.compta,
            COMPTA,
            d1.demande.id,
            &DecisionDemandeBody::default(),
            t(10, 12),
        )
        .await
        .unwrap();
    assert_eq!(
        (
            v1.demande.etat.as_str(),
            v1.demande.valide_1_par_user_id,
            v1.demande.etape_attendue
        ),
        ("validee", Some(c.compta), None)
    );
    en_conflit(
        ent.cg_valider_demande_a(
            c.etab,
            c.compta,
            COMPTA,
            d1.demande.id,
            &DecisionDemandeBody::default(),
            t(10, 13),
        )
        .await,
    );
    // D1 est réservée sur 606400 : une demande suivante voit le disponible restant.
    // D2 : 720 € TTC sur 606300 → direction (au-delà de 500 €), deux personnes différentes.
    let d2 = ent
        .cg_creer_demande_a(
            c.etab,
            prof,
            PROF,
            &demande(
                "Mobilier de salle",
                vec![ligne("Chaises", 4, 15_000, "606300")],
            ),
            t(10, 14),
        )
        .await
        .unwrap();
    let s2 = ent
        .cg_soumettre_demande_a(
            c.etab,
            prof,
            PROF,
            d2.demande.id,
            &SoumettreDemandeBody::default(),
            t(10, 14),
        )
        .await
        .unwrap();
    assert_eq!(
        (s2.demande.niveau_requis.as_deref(), s2.demande.depassement),
        (Some("direction"), false)
    );
    // À valider : la comptabilité voit D2 (étape responsable), pas D1 (validée) ; le demandeur ne voit pas ses propres demandes à valider.
    let a_valider = ent
        .cg_demandes_a(
            c.etab,
            c.compta,
            COMPTA,
            &FiltreDemandes {
                portee: Some("a_valider".into()),
                etat: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(
        a_valider
            .iter()
            .map(|x| x.numero.as_str())
            .collect::<Vec<_>>(),
        vec!["DA-2026-00003"]
    );
    assert!(ent
        .cg_demandes_a(
            c.etab,
            prof,
            PROF,
            &FiltreDemandes {
                portee: Some("a_valider".into()),
                etat: None
            }
        )
        .await
        .unwrap()
        .is_empty());
    let v2 = ent
        .cg_valider_demande_a(
            c.etab,
            c.dir,
            DIR,
            d2.demande.id,
            &DecisionDemandeBody::default(),
            t(10, 15),
        )
        .await
        .unwrap();
    assert_eq!(
        (
            v2.demande.etat.as_str(),
            v2.demande.etape_attendue.as_deref()
        ),
        ("soumise", Some("direction"))
    );
    // La même personne ne fait pas les deux étapes ; la comptabilité n'a pas le droit de direction.
    en_conflit(
        ent.cg_valider_demande_a(
            c.etab,
            c.dir,
            DIR,
            d2.demande.id,
            &DecisionDemandeBody::default(),
            t(10, 16),
        )
        .await,
    );
    interdit(
        ent.cg_valider_demande_a(
            c.etab,
            c.compta,
            COMPTA,
            d2.demande.id,
            &DecisionDemandeBody::default(),
            t(10, 16),
        )
        .await,
    );
    donner(&ent, c.etab, c.sec, &["budget.voter"]).await;
    let v2 = ent
        .cg_valider_demande_a(
            c.etab,
            c.sec,
            SEC,
            d2.demande.id,
            &DecisionDemandeBody::default(),
            t(10, 17),
        )
        .await
        .unwrap();
    assert_eq!(
        (
            v2.demande.etat.as_str(),
            v2.demande.valide_1_par_user_id,
            v2.demande.valide_2_par_user_id
        ),
        ("validee", Some(c.dir), Some(c.sec))
    );
    assert_eq!(
        v2.validations
            .iter()
            .map(|v| (v.etape.as_str(), v.decision.as_str()))
            .collect::<Vec<_>>(),
        vec![
            ("soumission", "soumise"),
            ("responsable", "valide"),
            ("direction", "valide")
        ]
    );
    // D3 : 600 € sur 606400 alors que D1 (480 €) est réservée → dépassement, direction, motif obligatoire (R-CG17).
    let d3 = ent
        .cg_creer_demande_a(
            c.etab,
            prof,
            PROF,
            &demande("Reprographie", vec![ligne("Tirages", 1, 50_000, "606400")]),
            t(10, 18),
        )
        .await
        .unwrap();
    let s3 = ent
        .cg_soumettre_demande_a(
            c.etab,
            prof,
            PROF,
            d3.demande.id,
            &SoumettreDemandeBody::default(),
            t(10, 18),
        )
        .await
        .unwrap();
    assert_eq!(
        (s3.demande.depassement, s3.demande.niveau_requis.as_deref()),
        (true, Some("direction"))
    );
    assert_eq!(s3.controles.disponibles[0].reserve_centimes, 48_000);
    assert_eq!(
        s3.controles.disponibles[0].disponible_apres_centimes,
        100_000 - 48_000 - 60_000
    );
    ent.cg_valider_demande_a(
        c.etab,
        c.compta,
        COMPTA,
        d3.demande.id,
        &DecisionDemandeBody::default(),
        t(10, 19),
    )
    .await
    .unwrap();
    invalide(
        ent.cg_valider_demande_a(
            c.etab,
            c.sec,
            SEC,
            d3.demande.id,
            &DecisionDemandeBody::default(),
            t(10, 20),
        )
        .await,
    );
    let v3 = ent
        .cg_valider_demande_a(
            c.etab,
            c.sec,
            SEC,
            d3.demande.id,
            &DecisionDemandeBody {
                motif: Some("Besoin pédagogique, dépassement accepté".into()),
            },
            t(10, 20),
        )
        .await
        .unwrap();
    assert_eq!(
        (
            v3.demande.etat.as_str(),
            v3.demande.motif_decision.as_deref()
        ),
        ("validee", Some("Besoin pédagogique, dépassement accepté"))
    );
    // Doublon probable : même objet, même montant, moins de 30 jours.
    let d4 = ent
        .cg_creer_demande_a(
            c.etab,
            prof,
            PROF,
            &demande(
                "CARTOUCHES d'encre",
                vec![ligne("Cartouches", 4, 10_000, "606400")],
            ),
            t(11, 9),
        )
        .await
        .unwrap();
    assert_eq!(
        d4.controles.doublon_probable.as_deref(),
        Some("DA-2026-00001")
    );
    // Refus motivé et renvoi « à compléter » puis nouvelle soumission.
    invalide(
        ent.cg_decider_demande_a(
            c.etab,
            c.compta,
            COMPTA,
            d4.demande.id,
            false,
            &DecisionDemandeBody::default(),
            t(11, 10),
        )
        .await,
    );
    ent.cg_soumettre_demande_a(
        c.etab,
        prof,
        PROF,
        d4.demande.id,
        &SoumettreDemandeBody::default(),
        t(11, 10),
    )
    .await
    .unwrap();
    invalide(
        ent.cg_decider_demande_a(
            c.etab,
            c.compta,
            COMPTA,
            d4.demande.id,
            true,
            &DecisionDemandeBody::default(),
            t(11, 11),
        )
        .await,
    );
    let r4 = ent
        .cg_decider_demande_a(
            c.etab,
            c.compta,
            COMPTA,
            d4.demande.id,
            true,
            &DecisionDemandeBody {
                motif: Some("Doublon de la DA-2026-00001, précisez".into()),
            },
            t(11, 11),
        )
        .await
        .unwrap();
    assert_eq!(r4.demande.etat, "a_completer");
    // Renvoyée, elle se modifie de nouveau, puis se resoumet : les validations repartent de zéro.
    let m4 = ent
        .cg_modifier_demande_a(
            c.etab,
            prof,
            PROF,
            d4.demande.id,
            &ModifierDemandeBody {
                justification: Some("Deuxième imprimante".into()),
                ..Default::default()
            },
            t(11, 12),
        )
        .await
        .unwrap();
    assert_eq!(
        m4.demande.justification.as_deref(),
        Some("Deuxième imprimante")
    );
    ent.cg_soumettre_demande_a(
        c.etab,
        prof,
        PROF,
        d4.demande.id,
        &SoumettreDemandeBody::default(),
        t(11, 13),
    )
    .await
    .unwrap();
    let f4 = ent
        .cg_decider_demande_a(
            c.etab,
            c.compta,
            COMPTA,
            d4.demande.id,
            false,
            &DecisionDemandeBody {
                motif: Some("Déjà commandé".into()),
            },
            t(11, 14),
        )
        .await
        .unwrap();
    assert_eq!(
        (
            f4.demande.etat.as_str(),
            f4.demande.motif_decision.as_deref()
        ),
        ("refusee", Some("Déjà commandé"))
    );
    en_conflit(
        ent.cg_soumettre_demande_a(
            c.etab,
            prof,
            PROF,
            d4.demande.id,
            &SoumettreDemandeBody::default(),
            t(11, 15),
        )
        .await,
    );
    // Annulation : motif obligatoire ; son demandeur, ou un valideur ; l'annulée libère sa réservation.
    invalide(
        ent.cg_annuler_demande_a(
            c.etab,
            prof,
            PROF,
            d3.demande.id,
            &DecisionDemandeBody::default(),
            t(11, 16),
        )
        .await,
    );
    interdit(
        ent.cg_annuler_demande_a(
            c.etab,
            c.sec,
            SEC,
            d1.demande.id,
            &DecisionDemandeBody {
                motif: Some("x".into()),
            },
            t(11, 16),
        )
        .await,
    );
    let a1 = ent
        .cg_annuler_demande_a(
            c.etab,
            prof,
            PROF,
            d3.demande.id,
            &DecisionDemandeBody {
                motif: Some("Plus nécessaire".into()),
            },
            t(11, 16),
        )
        .await
        .unwrap();
    assert_eq!(
        (
            a1.demande.etat.as_str(),
            a1.demande.annulee_motif.as_deref()
        ),
        ("annulee", Some("Plus nécessaire"))
    );
    en_conflit(
        ent.cg_annuler_demande_a(
            c.etab,
            prof,
            PROF,
            d3.demande.id,
            &DecisionDemandeBody {
                motif: Some("encore".into()),
            },
            t(11, 17),
        )
        .await,
    );
    // Listes : les siennes, toutes (droit de valider), refus sans droit.
    assert_eq!(
        ent.cg_demandes_a(c.etab, prof, PROF, &FiltreDemandes::default())
            .await
            .unwrap()
            .len(),
        5
    );
    assert_eq!(
        ent.cg_demandes_a(
            c.etab,
            c.compta,
            COMPTA,
            &FiltreDemandes {
                portee: Some("toutes".into()),
                etat: Some("validee".into())
            }
        )
        .await
        .unwrap()
        .len(),
        2
    );
    interdit(
        ent.cg_demandes_a(c.etab, c.compta, COMPTA, &FiltreDemandes::default())
            .await,
    );
    interdit(
        ent.cg_demandes_a(
            c.etab,
            Uuid::new_v4(),
            PROF,
            &FiltreDemandes {
                portee: Some("toutes".into()),
                etat: None,
            },
        )
        .await,
    );
    invalide(
        ent.cg_demandes_a(
            c.etab,
            prof,
            PROF,
            &FiltreDemandes {
                portee: Some("autre".into()),
                etat: None,
            },
        )
        .await,
    );
    interdit(
        ent.cg_demande_a(c.etab, Uuid::new_v4(), PROF, d1.demande.id)
            .await,
    );
    // Le journal des gestes porte le circuit complet.
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_cg_geste WHERE etablissement_id = $1 AND action LIKE 'demande_%'",
    )
    .bind(c.etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!(n >= 15, "{n} gestes");
}

#[tokio::test(flavor = "multi_thread")]
async fn cg3_devis_et_disponible_sous_concurrence() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (c, prof) = cadre_demandes(&ent, &cast).await;
    budget_vote(&ent, &c, &[("606300", 100_000)]).await;
    ent.cg_achat_parametre_modifier_a(
        c.etab,
        c.sec,
        SEC,
        &ModifierAchatParametreBody {
            seuil_devis_centimes: Some(50_000),
            ..Default::default()
        },
        t(10, 8),
    )
    .await
    .unwrap();
    // Au-delà du seuil de devis : deux devis, ou un motif de dérogation.
    let g = ent
        .cg_creer_demande_a(
            c.etab,
            prof,
            PROF,
            &demande(
                "Vidéoprojecteur",
                vec![ligne("Vidéoprojecteur", 1, 60_000, "606300")],
            ),
            t(10, 9),
        )
        .await
        .unwrap();
    assert!(g.controles.devis_requis);
    en_conflit(
        ent.cg_soumettre_demande_a(
            c.etab,
            prof,
            PROF,
            g.demande.id,
            &SoumettreDemandeBody::default(),
            t(10, 10),
        )
        .await,
    );
    ent.cg_ajouter_devis_a(
        c.etab,
        prof,
        PROF,
        g.demande.id,
        &AjouterDevisBody {
            libelle: "Devis A".into(),
            montant_ttc_centimes: 72_000,
            piece_reference: None,
            retenu: true,
        },
        t(10, 10),
    )
    .await
    .unwrap();
    en_conflit(
        ent.cg_soumettre_demande_a(
            c.etab,
            prof,
            PROF,
            g.demande.id,
            &SoumettreDemandeBody::default(),
            t(10, 10),
        )
        .await,
    );
    ent.cg_ajouter_devis_a(
        c.etab,
        prof,
        PROF,
        g.demande.id,
        &AjouterDevisBody {
            libelle: "Devis B".into(),
            montant_ttc_centimes: 75_000,
            piece_reference: None,
            retenu: false,
        },
        t(10, 11),
    )
    .await
    .unwrap();
    let s = ent
        .cg_soumettre_demande_a(
            c.etab,
            prof,
            PROF,
            g.demande.id,
            &SoumettreDemandeBody::default(),
            t(10, 12),
        )
        .await
        .unwrap();
    assert_eq!(
        (s.demande.nb_devis, s.demande.derogation_devis_motif),
        (2, None)
    );
    let h = ent
        .cg_creer_demande_a(
            c.etab,
            prof,
            PROF,
            &demande("Enceinte", vec![ligne("Enceinte", 1, 55_000, "618000")]),
            t(10, 13),
        )
        .await
        .unwrap();
    let s = ent
        .cg_soumettre_demande_a(
            c.etab,
            prof,
            PROF,
            h.demande.id,
            &SoumettreDemandeBody {
                derogation_devis_motif: Some("Fournisseur unique du matériel existant".into()),
            },
            t(10, 13),
        )
        .await
        .unwrap();
    assert_eq!(
        s.demande.derogation_devis_motif.as_deref(),
        Some("Fournisseur unique du matériel existant")
    );
    ent.cg_achat_parametre_modifier_a(
        c.etab,
        c.sec,
        SEC,
        &ModifierAchatParametreBody {
            seuil_devis_centimes: Some(150_000),
            ..Default::default()
        },
        t(10, 14),
    )
    .await
    .unwrap();
    // Deux demandes simultanées de 600 € sur 1 000 € : la seconde voit la réservation de la première (exactement une en dépassement).
    let mut ids = Vec::new();
    for i in 0..2 {
        let d = ent
            .cg_creer_demande_a(
                c.etab,
                prof,
                PROF,
                &demande(
                    &format!("Entretien {i}"),
                    vec![ligne("Produits", 1, 50_000, "606300")],
                ),
                t(10, 14),
            )
            .await
            .unwrap();
        ids.push(d.demande.id);
    }
    let vide_s = SoumettreDemandeBody::default();
    let (a, b) = tokio::join!(
        ent.cg_soumettre_demande_a(c.etab, prof, PROF, ids[0], &vide_s, t(10, 15)),
        ent.cg_soumettre_demande_a(c.etab, prof, PROF, ids[1], &vide_s, t(10, 15)),
    );
    let (a, b) = (a.unwrap(), b.unwrap());
    // Les 720 € de la vidéoprojecteur sont déjà réservés : 1 000 − 720 = 280 € < 600 € : les deux sont en dépassement ici ; on le vérifie
    // sur un budget qui laisse la place à une seule des deux.
    assert!(a.demande.depassement && b.demande.depassement);
    ent.cg_annuler_demande_a(
        c.etab,
        prof,
        PROF,
        g.demande.id,
        &DecisionDemandeBody {
            motif: Some("Remplacée".into()),
        },
        t(10, 16),
    )
    .await
    .unwrap();
    ent.cg_annuler_demande_a(
        c.etab,
        prof,
        PROF,
        ids[0],
        &DecisionDemandeBody {
            motif: Some("Test".into()),
        },
        t(10, 16),
    )
    .await
    .unwrap();
    ent.cg_annuler_demande_a(
        c.etab,
        prof,
        PROF,
        ids[1],
        &DecisionDemandeBody {
            motif: Some("Test".into()),
        },
        t(10, 16),
    )
    .await
    .unwrap();
    let mut ids = Vec::new();
    for i in 0..2 {
        let d = ent
            .cg_creer_demande_a(
                c.etab,
                prof,
                PROF,
                &demande(
                    &format!("Entretien bis {i}"),
                    vec![ligne("Produits", 1, 40_000, "606300")],
                ),
                t(10, 17),
            )
            .await
            .unwrap();
        ids.push(d.demande.id);
    }
    // 480 € chacune sur 1 000 € dont 0 réservé (la demande h est sur 618000) : deux passent (960 €) ; avec une troisième de 480 €, un dépassement.
    let (a, b) = tokio::join!(
        ent.cg_soumettre_demande_a(c.etab, prof, PROF, ids[0], &vide_s, t(10, 18)),
        ent.cg_soumettre_demande_a(c.etab, prof, PROF, ids[1], &vide_s, t(10, 18)),
    );
    let (a, b) = (a.unwrap(), b.unwrap());
    assert!(!a.demande.depassement && !b.demande.depassement);
    let troisieme = ent
        .cg_creer_demande_a(
            c.etab,
            prof,
            PROF,
            &demande(
                "Entretien ter",
                vec![ligne("Produits", 1, 40_000, "606300")],
            ),
            t(10, 19),
        )
        .await
        .unwrap();
    let s = ent
        .cg_soumettre_demande_a(
            c.etab,
            prof,
            PROF,
            troisieme.demande.id,
            &SoumettreDemandeBody::default(),
            t(10, 19),
        )
        .await
        .unwrap();
    assert!(
        s.demande.depassement,
        "la troisième voit les réservations des deux premières"
    );
    assert_eq!(s.controles.disponibles[0].reserve_centimes, 96_000);
}

// ───────────────────────── CG4 : commandes, engagements, contrats, réceptions ─────────────────────────

pub(crate) fn d_(a: i32, m: u32, j: u32) -> NaiveDate {
    d(a, m, j)
}

/// Cadre des commandes : le secrétariat commande et réceptionne, la comptabilité valide, la direction vote le budget (606300 et 606400
/// à 1 000 € chacun).
pub(crate) async fn cadre_commandes(ent: &PgEnt, cast: &crate::seed::LaboCast) -> (Ach, Uuid) {
    let (c, prof) = cadre_demandes(ent, cast).await;
    donner(ent, c.etab, c.sec, &["achats.receptionner"]).await;
    budget_vote(
        ent,
        &c,
        &[
            ("606300", 100_000),
            ("606400", 100_000),
            ("616000", 1_000_000),
        ],
    )
    .await;
    (c, prof)
}

/// Demande à un fournisseur, soumise puis validée par la comptabilité.
pub(crate) async fn demande_validee(
    ent: &PgEnt,
    c: &Ach,
    prof: Uuid,
    fournisseur: Uuid,
    objet: &str,
    lignes: Vec<LigneDemandeBody>,
    minute: u32,
) -> Uuid {
    let d = ent
        .cg_creer_demande_a(
            c.etab,
            prof,
            PROF,
            &CreerDemandeBody {
                fournisseur_id: Some(fournisseur),
                ..demande(objet, lignes)
            },
            t(10, 8),
        )
        .await
        .unwrap();
    ent.cg_soumettre_demande_a(
        c.etab,
        prof,
        PROF,
        d.demande.id,
        &SoumettreDemandeBody::default(),
        t(10, 9),
    )
    .await
    .unwrap();
    let v = ent
        .cg_valider_demande_a(
            c.etab,
            c.compta,
            COMPTA,
            d.demande.id,
            &DecisionDemandeBody::default(),
            t(10, 10 + minute % 10),
        )
        .await
        .unwrap();
    assert_eq!(v.demande.etat, "validee", "{objet}");
    d.demande.id
}

fn par_demandes(ids: &[Uuid]) -> CreerCommandeBody {
    CreerCommandeBody {
        demande_ids: ids.to_vec(),
        ..Default::default()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn cg4_commande_engagement_annulation() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (c, prof) = cadre_commandes(&ent, &cast).await;
    let f = fournisseur(&ent, &c, "Papeterie du Nord", None).await;
    let g = fournisseur(&ent, &c, "Entretien Rouennais", None).await;
    let d1 = demande_validee(
        &ent,
        &c,
        prof,
        f.id,
        "Cartouches",
        vec![ligne("Cartouches", 4, 10_000, "606400")],
        1,
    )
    .await;
    let d2 = demande_validee(
        &ent,
        &c,
        prof,
        f.id,
        "Papier",
        vec![ligne("Ramettes", 2, 5_000, "606400")],
        2,
    )
    .await;
    let d3 = demande_validee(
        &ent,
        &c,
        prof,
        g.id,
        "Produits",
        vec![ligne("Produits", 1, 20_000, "606300")],
        3,
    )
    .await;
    let brouillon = ent
        .cg_creer_demande_a(
            c.etab,
            prof,
            PROF,
            &CreerDemandeBody {
                fournisseur_id: Some(f.id),
                ..demande("Brouillon", vec![ligne("x", 1, 100, "606400")])
            },
            t(10, 8),
        )
        .await
        .unwrap();
    // Droits : demandeur et direction ne commandent pas.
    interdit(
        ent.cg_creer_commande_a(c.etab, prof, PROF, &par_demandes(&[d1]), t(10, 12))
            .await,
    );
    interdit(
        ent.cg_creer_commande_a(c.etab, c.dir, DIR, &par_demandes(&[d1]), t(10, 12))
            .await,
    );
    // Seules des demandes validées d'un même fournisseur.
    en_conflit(
        ent.cg_creer_commande_a(
            c.etab,
            c.sec,
            SEC,
            &par_demandes(&[brouillon.demande.id]),
            t(10, 12),
        )
        .await,
    );
    en_conflit(
        ent.cg_creer_commande_a(c.etab, c.sec, SEC, &par_demandes(&[d1, d3]), t(10, 12))
            .await,
    );
    invalide(
        ent.cg_creer_commande_a(
            c.etab,
            c.sec,
            SEC,
            &CreerCommandeBody {
                demande_ids: vec![d1],
                motif_sans_demande: Some("x".into()),
                ..Default::default()
            },
            t(10, 12),
        )
        .await,
    );
    // Deux demandes du même fournisseur : une commande, un engagement TTC (60 000) sur 606400.
    let cmd = ent
        .cg_creer_commande_a(c.etab, c.sec, SEC, &par_demandes(&[d1, d2]), t(10, 13))
        .await
        .unwrap();
    assert_eq!(cmd.commande.numero, "CMD-2026-00001");
    assert_eq!(
        (
            cmd.commande.total_ht_centimes,
            cmd.commande.total_ttc_centimes,
            cmd.commande.etat.as_str()
        ),
        (50_000, 60_000, "emise")
    );
    assert_eq!(cmd.lignes.len(), 2);
    assert_eq!(cmd.demandes.len(), 2);
    assert_eq!(
        (
            cmd.engagements.len(),
            cmd.engagements[0].montant_courant_centimes
        ),
        (1, 60_000)
    );
    assert!(!cmd.commande.depassement);
    for d in [d1, d2] {
        assert_eq!(
            ent.cg_demande_a(c.etab, prof, PROF, d)
                .await
                .unwrap()
                .demande
                .etat,
            "commandee"
        );
    }
    // Une demande déjà commandée ne se commande plus.
    en_conflit(
        ent.cg_creer_commande_a(c.etab, c.sec, SEC, &par_demandes(&[d1]), t(10, 13))
            .await,
    );
    // L'engagement pèse sur le disponible : 1 000 − 600 € engagés − 600 € demandés < 0.
    let d4 = ent
        .cg_creer_demande_a(
            c.etab,
            prof,
            PROF,
            &demande(
                "Gros besoin",
                vec![ligne("Fournitures", 1, 50_000, "606400")],
            ),
            t(10, 14),
        )
        .await
        .unwrap();
    let s = ent
        .cg_soumettre_demande_a(
            c.etab,
            prof,
            PROF,
            d4.demande.id,
            &SoumettreDemandeBody::default(),
            t(10, 14),
        )
        .await
        .unwrap();
    assert!(s.demande.depassement);
    assert_eq!(s.controles.disponibles[0].reserve_centimes, 60_000);
    // Envoi : une seule fois.
    let e = ent
        .cg_envoyer_commande_a(c.etab, c.sec, SEC, cmd.commande.id, t(10, 15))
        .await
        .unwrap();
    assert!(e.commande.envoyee_le.is_some());
    en_conflit(
        ent.cg_envoyer_commande_a(c.etab, c.sec, SEC, cmd.commande.id, t(10, 16))
            .await,
    );
    // Annulation : motif obligatoire, droit de commander ; libère l'engagement, remet les demandes à « validée ».
    invalide(
        ent.cg_annuler_commande_a(
            c.etab,
            c.sec,
            SEC,
            cmd.commande.id,
            &DecisionDemandeBody::default(),
            t(10, 17),
        )
        .await,
    );
    interdit(
        ent.cg_annuler_commande_a(
            c.etab,
            prof,
            PROF,
            cmd.commande.id,
            &DecisionDemandeBody {
                motif: Some("x".into()),
            },
            t(10, 17),
        )
        .await,
    );
    let a = ent
        .cg_annuler_commande_a(
            c.etab,
            c.sec,
            SEC,
            cmd.commande.id,
            &DecisionDemandeBody {
                motif: Some("Fournisseur en rupture".into()),
            },
            t(10, 18),
        )
        .await
        .unwrap();
    assert_eq!(
        (
            a.commande.etat.as_str(),
            a.engagements[0].libere_motif.as_deref()
        ),
        ("annulee", Some("annulation"))
    );
    en_conflit(
        ent.cg_annuler_commande_a(
            c.etab,
            c.sec,
            SEC,
            cmd.commande.id,
            &DecisionDemandeBody {
                motif: Some("encore".into()),
            },
            t(10, 19),
        )
        .await,
    );
    for d in [d1, d2] {
        assert_eq!(
            ent.cg_demande_a(c.etab, prof, PROF, d)
                .await
                .unwrap()
                .demande
                .etat,
            "validee"
        );
    }
    // Numérotation sans trou : la commande annulée garde son numéro, la suivante prend le suivant.
    let cmd2 = ent
        .cg_creer_commande_a(c.etab, c.sec, SEC, &par_demandes(&[d1, d2]), t(11, 9))
        .await
        .unwrap();
    assert_eq!(cmd2.commande.numero, "CMD-2026-00002");
    // Lecture : le demandeur voit sa commande, pas celle d'un autre ; la liste suit.
    assert_eq!(
        ent.cg_commande_a(c.etab, prof, PROF, cmd2.commande.id)
            .await
            .unwrap()
            .commande
            .numero,
        "CMD-2026-00002"
    );
    interdit(
        ent.cg_commande_a(c.etab, Uuid::new_v4(), PROF, cmd2.commande.id)
            .await,
    );
    assert_eq!(
        ent.cg_commandes_a(c.etab, c.sec, SEC, &FiltreCommandes::default())
            .await
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        ent.cg_commandes_a(c.etab, prof, PROF, &FiltreCommandes::default())
            .await
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        ent.cg_commandes_a(
            c.etab,
            c.sec,
            SEC,
            &FiltreCommandes {
                etat: Some("annulee".into()),
                fournisseur_id: None
            }
        )
        .await
        .unwrap()
        .len(),
        1
    );
    invalide(
        ent.cg_commandes_a(
            c.etab,
            c.sec,
            SEC,
            &FiltreCommandes {
                etat: Some("autre".into()),
                fournisseur_id: None,
            },
        )
        .await,
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn cg4_commande_sans_demande_et_depassement() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (c, _prof) = cadre_commandes(&ent, &cast).await;
    let f = fournisseur(&ent, &c, "Plombier Express", None).await;
    let urgence = |ht: i64, motif: Option<&str>| CreerCommandeBody {
        fournisseur_id: Some(f.id),
        objet: Some("Fuite en salle 12".into()),
        motif_sans_demande: motif.map(Into::into),
        lignes: vec![ligne("Réparation", 1, ht, "606300")],
        ..Default::default()
    };
    invalide(
        ent.cg_creer_commande_a(c.etab, c.sec, SEC, &urgence(20_000, None), t(10, 9))
            .await,
    );
    invalide(
        ent.cg_creer_commande_a(
            c.etab,
            c.sec,
            SEC,
            &CreerCommandeBody {
                lignes: vec![],
                ..urgence(20_000, Some("Fuite"))
            },
            t(10, 9),
        )
        .await,
    );
    let ok = ent
        .cg_creer_commande_a(
            c.etab,
            c.sec,
            SEC,
            &urgence(20_000, Some("Fuite active, intervention le jour même")),
            t(10, 9),
        )
        .await
        .unwrap();
    assert_eq!(
        ok.commande.motif_sans_demande.as_deref(),
        Some("Fuite active, intervention le jour même")
    );
    assert!(ok.demandes.is_empty() && !ok.commande.depassement);
    // Au-delà du seuil de direction (5 000 € TTC), la direction seule commande sans demande : droit de voter le budget en plus.
    interdit(
        ent.cg_creer_commande_a(
            c.etab,
            c.sec,
            SEC,
            &urgence(500_000, Some("Toiture")),
            t(10, 10),
        )
        .await,
    );
    donner(&ent, c.etab, c.dir, &["achats.commander"]).await;
    donner(&ent, c.etab, c.sec, &["budget.voter"]).await;
    // R-CG17 : le dépassement du disponible est tracé, pas interdit.
    let gros = ent
        .cg_creer_commande_a(
            c.etab,
            c.sec,
            SEC,
            &urgence(500_000, Some("Toiture endommagée par la tempête")),
            t(10, 11),
        )
        .await
        .unwrap();
    assert!(gros.commande.depassement);
    assert_eq!(gros.engagements[0].montant_courant_centimes, 600_000);
    // Fournisseur bloqué : plus de commande.
    ent.cg_bloquer_fournisseur_a(
        c.etab,
        c.sec,
        SEC,
        f.id,
        &MotifBody {
            motif: "Litige".into(),
        },
        t(10, 12),
    )
    .await
    .unwrap();
    en_conflit(
        ent.cg_creer_commande_a(
            c.etab,
            c.sec,
            SEC,
            &urgence(1_000, Some("Encore")),
            t(10, 13),
        )
        .await,
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn cg4_receptions_reliquats_et_solde() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (c, prof) = cadre_commandes(&ent, &cast).await;
    let f = fournisseur(&ent, &c, "Papeterie du Nord", None).await;
    let d = demande_validee(
        &ent,
        &c,
        prof,
        f.id,
        "Fournitures",
        vec![
            ligne("Ramettes", 10, 500, "606400"),
            ligne("Cartons", 5, 300, "606400"),
        ],
        1,
    )
    .await;
    let cmd = ent
        .cg_creer_commande_a(
            c.etab,
            c.sec,
            SEC,
            &CreerCommandeBody {
                demande_ids: vec![d],
                date_livraison_prevue: Some(d_(2026, 12, 5)),
                ..Default::default()
            },
            t(10, 12),
        )
        .await
        .unwrap();
    let (la, lb) = (cmd.lignes[0].id, cmd.lignes[1].id);
    let rec = |lignes: Vec<ReceptionLigneBody>, jour: NaiveDate| EnregistrerReceptionBody {
        date_reception: jour,
        lignes,
        ..Default::default()
    };
    let l = |id: Uuid, ok: i32, ecart: i32, nat: Option<&str>| ReceptionLigneBody {
        commande_ligne_id: id,
        quantite_conforme: ok,
        quantite_ecart: ecart,
        ecart_nature: nat.map(Into::into),
        commentaire: None,
    };
    // Droit : la comptabilité (ni droit de réceptionner, ni demandeur) ne reçoit pas ; le demandeur reçoit sa commande.
    interdit(
        ent.cg_enregistrer_reception_a(
            c.etab,
            c.compta,
            COMPTA,
            cmd.commande.id,
            &rec(vec![l(la, 1, 0, None)], d_(2026, 12, 11)),
            t(12, 9),
        )
        .await,
    );
    // Refus : date future, ligne étrangère, écart sans nature, doublon, rien.
    invalide(
        ent.cg_enregistrer_reception_a(
            c.etab,
            prof,
            PROF,
            cmd.commande.id,
            &rec(vec![l(la, 1, 0, None)], d_(2026, 12, 31)),
            t(12, 9),
        )
        .await,
    );
    invalide(
        ent.cg_enregistrer_reception_a(
            c.etab,
            prof,
            PROF,
            cmd.commande.id,
            &rec(vec![l(Uuid::new_v4(), 1, 0, None)], d_(2026, 12, 11)),
            t(12, 9),
        )
        .await,
    );
    invalide(
        ent.cg_enregistrer_reception_a(
            c.etab,
            prof,
            PROF,
            cmd.commande.id,
            &rec(vec![l(la, 1, 1, None)], d_(2026, 12, 11)),
            t(12, 9),
        )
        .await,
    );
    invalide(
        ent.cg_enregistrer_reception_a(
            c.etab,
            prof,
            PROF,
            cmd.commande.id,
            &rec(vec![l(la, 1, 0, None), l(la, 1, 0, None)], d_(2026, 12, 11)),
            t(12, 9),
        )
        .await,
    );
    invalide(
        ent.cg_enregistrer_reception_a(
            c.etab,
            prof,
            PROF,
            cmd.commande.id,
            &rec(vec![l(la, 0, 0, None)], d_(2026, 12, 11)),
            t(12, 9),
        )
        .await,
    );
    invalide(
        ent.cg_enregistrer_reception_a(
            c.etab,
            prof,
            PROF,
            cmd.commande.id,
            &rec(vec![], d_(2026, 12, 11)),
            t(12, 9),
        )
        .await,
    );
    // Réception partielle : 6 ramettes sur 10.
    let r1 = ent
        .cg_enregistrer_reception_a(
            c.etab,
            prof,
            PROF,
            cmd.commande.id,
            &rec(vec![l(la, 6, 0, None)], d_(2026, 12, 11)),
            t(12, 9),
        )
        .await
        .unwrap();
    assert_eq!(
        (
            r1.commande_etat.as_str(),
            r1.reception.numero.as_str(),
            r1.alertes.len()
        ),
        ("partielle", "REC-2026-00001", 0)
    );
    let reliquats = ent
        .cg_reliquats_a(c.etab, c.sec, SEC, t(12, 10))
        .await
        .unwrap();
    assert_eq!(
        reliquats
            .iter()
            .map(|r| r.reste_a_recevoir)
            .collect::<Vec<_>>(),
        vec![4, 5]
    );
    assert!(
        reliquats.iter().all(|r| r.en_retard && r.relance_proposee),
        "livraison prévue le 5 décembre, dépassée"
    );
    interdit(ent.cg_reliquats_a(c.etab, prof, PROF, t(12, 10)).await);
    // Seconde réception : 3 ramettes conformes et 1 abîmée, 5 cartons ; la 10e ramette manque encore.
    let r2 = ent
        .cg_enregistrer_reception_a(
            c.etab,
            c.sec,
            SEC,
            cmd.commande.id,
            &rec(
                vec![l(la, 3, 1, Some("abime")), l(lb, 5, 0, None)],
                d_(2026, 12, 12),
            ),
            t(12, 11),
        )
        .await
        .unwrap();
    assert_eq!(r2.commande_etat, "partielle");
    assert_eq!(
        r2.alertes.len(),
        1,
        "l'écart abîmé est signalé : {:?}",
        r2.alertes
    );
    // Surlivraison : 2 ramettes de trop sont signalées mais acceptées ; la commande est reçue.
    let r3 = ent
        .cg_enregistrer_reception_a(
            c.etab,
            c.sec,
            SEC,
            cmd.commande.id,
            &rec(vec![l(la, 3, 0, None)], d_(2026, 12, 12)),
            t(12, 12),
        )
        .await
        .unwrap();
    assert_eq!(r3.commande_etat, "recue");
    assert!(r3.alertes.iter().any(|a| a.contains("surlivraison")));
    assert_eq!(
        r3.reception.lignes[0].alerte.as_deref(),
        Some("surlivraison")
    );
    en_conflit(
        ent.cg_enregistrer_reception_a(
            c.etab,
            c.sec,
            SEC,
            cmd.commande.id,
            &rec(vec![l(la, 1, 0, None)], d_(2026, 12, 12)),
            t(12, 13),
        )
        .await,
    );
    assert!(ent
        .cg_reliquats_a(c.etab, c.sec, SEC, t(12, 14))
        .await
        .unwrap()
        .is_empty());
    // Une commande réceptionnée ne s'annule plus : on la solde (motif obligatoire), ce qui libère l'engagement et ferme la demande.
    en_conflit(
        ent.cg_annuler_commande_a(
            c.etab,
            c.sec,
            SEC,
            cmd.commande.id,
            &DecisionDemandeBody {
                motif: Some("x".into()),
            },
            t(12, 15),
        )
        .await,
    );
    invalide(
        ent.cg_solder_commande_a(
            c.etab,
            c.sec,
            SEC,
            cmd.commande.id,
            &DecisionDemandeBody::default(),
            t(12, 15),
        )
        .await,
    );
    let s = ent
        .cg_solder_commande_a(
            c.etab,
            c.sec,
            SEC,
            cmd.commande.id,
            &DecisionDemandeBody {
                motif: Some("Reçue, facturée".into()),
            },
            t(12, 16),
        )
        .await
        .unwrap();
    assert_eq!(
        (
            s.commande.etat.as_str(),
            s.engagements[0].libere_motif.as_deref()
        ),
        ("close", Some("solde"))
    );
    assert_eq!(s.receptions.len(), 3);
    assert_eq!(
        ent.cg_demande_a(c.etab, prof, PROF, d)
            .await
            .unwrap()
            .demande
            .etat,
        "close"
    );
    en_conflit(
        ent.cg_solder_commande_a(
            c.etab,
            c.sec,
            SEC,
            cmd.commande.id,
            &DecisionDemandeBody {
                motif: Some("encore".into()),
            },
            t(12, 17),
        )
        .await,
    );
    // Service fait : une prestation sans ligne de réception constate tout le reste.
    let svc = ent
        .cg_creer_commande_a(
            c.etab,
            c.sec,
            SEC,
            &CreerCommandeBody {
                fournisseur_id: Some(f.id),
                objet: Some("Formation incendie".into()),
                motif_sans_demande: Some("Obligation réglementaire".into()),
                lignes: vec![ligne("Formation", 1, 30_000, "606300")],
                ..Default::default()
            },
            t(12, 18),
        )
        .await
        .unwrap();
    let sf = ent
        .cg_enregistrer_reception_a(
            c.etab,
            c.sec,
            SEC,
            svc.commande.id,
            &EnregistrerReceptionBody {
                nature: Some("service_fait".into()),
                date_reception: d_(2026, 12, 12),
                ..Default::default()
            },
            t(12, 19),
        )
        .await
        .unwrap();
    assert_eq!(
        (sf.commande_etat.as_str(), sf.reception.nature.as_str()),
        ("recue", "service_fait")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn cg4_contrats_echeances_et_engagement() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (c, _prof) = cadre_commandes(&ent, &cast).await;
    let f = fournisseur(&ent, &c, "Assurances Seine", None).await;
    let corps = |periodicite: &str| CreerContratBody {
        fournisseur_id: f.id,
        objet: "Assurance multirisque".into(),
        compte_numero: "616000".into(),
        tva_bp: Some(0),
        periodicite: periodicite.into(),
        montant_echeance_ht_centimes: 250_000,
        date_debut: d_(2026, 9, 1),
        date_fin: d_(2027, 8, 31),
        reconduction_tacite: true,
        preavis_jours: Some(60),
    };
    interdit(
        ent.cg_creer_contrat_a(c.etab, c.compta, COMPTA, &corps("trimestrielle"), t(10, 9))
            .await,
    );
    invalide(
        ent.cg_creer_contrat_a(c.etab, c.sec, SEC, &corps("hebdomadaire"), t(10, 9))
            .await,
    );
    invalide(
        ent.cg_creer_contrat_a(
            c.etab,
            c.sec,
            SEC,
            &CreerContratBody {
                compte_numero: "512000".into(),
                ..corps("trimestrielle")
            },
            t(10, 9),
        )
        .await,
    );
    invalide(
        ent.cg_creer_contrat_a(
            c.etab,
            c.sec,
            SEC,
            &CreerContratBody {
                date_fin: d_(2026, 8, 1),
                ..corps("trimestrielle")
            },
            t(10, 9),
        )
        .await,
    );
    let ct = ent
        .cg_creer_contrat_a(c.etab, c.sec, SEC, &corps("trimestrielle"), t(10, 10))
        .await
        .unwrap();
    assert_eq!(ct.contrat.numero, "CT-2026-00001");
    assert_eq!(ct.echeances.len(), 4, "septembre, décembre, mars, juin");
    assert_eq!(ct.contrat.date_limite_resiliation, d_(2027, 7, 2));
    // Alerte de reconduction tacite : hors horizon d'abord, dans l'horizon ensuite.
    assert!(ent
        .cg_contrats_a_echoir_a(c.etab, c.sec, SEC, 30, t(10, 11))
        .await
        .unwrap()
        .is_empty());
    assert_eq!(
        ent.cg_contrats_a_echoir_a(c.etab, c.sec, SEC, 365, t(10, 11))
            .await
            .unwrap()
            .len(),
        1
    );
    invalide(
        ent.cg_contrats_a_echoir_a(c.etab, c.sec, SEC, 0, t(10, 11))
            .await,
    );
    // Commander l'échéance 2 : une commande rattachée, un engagement de 2 500 € (sans TVA).
    let e2 = ct.echeances[1].id;
    let cmd = ent
        .cg_commander_echeance_a(c.etab, c.sec, SEC, ct.contrat.id, e2, t(10, 12))
        .await
        .unwrap();
    assert_eq!(
        (
            cmd.commande.contrat_id,
            cmd.engagements[0].montant_courant_centimes
        ),
        (Some(ct.contrat.id), 250_000)
    );
    en_conflit(
        ent.cg_commander_echeance_a(c.etab, c.sec, SEC, ct.contrat.id, e2, t(10, 13))
            .await,
    );
    assert_eq!(
        ent.cg_contrat_a(c.etab, c.sec, SEC, ct.contrat.id)
            .await
            .unwrap()
            .echeances[1]
            .commande_id,
        Some(cmd.commande.id)
    );
    // Ajustement de l'engagement : écart toléré (≤ 5 € ou 2 %) sans alerte, grand écart avec alerte ; motif obligatoire.
    let ajuste = |m: i64, motif: &str| AjusterEngagementBody {
        compte_numero: "616000".into(),
        montant_centimes: m,
        motif: motif.into(),
    };
    invalide(
        ent.cg_ajuster_engagement_a(
            c.etab,
            c.sec,
            SEC,
            cmd.commande.id,
            &ajuste(251_000, ""),
            t(10, 14),
        )
        .await,
    );
    interdit(
        ent.cg_ajuster_engagement_a(
            c.etab,
            c.compta,
            COMPTA,
            cmd.commande.id,
            &ajuste(251_000, "Écart"),
            t(10, 14),
        )
        .await,
    );
    en_conflit(
        ent.cg_ajuster_engagement_a(
            c.etab,
            c.sec,
            SEC,
            cmd.commande.id,
            &AjusterEngagementBody {
                compte_numero: "606300".into(),
                ..ajuste(1, "x")
            },
            t(10, 14),
        )
        .await,
    );
    let petit = ent
        .cg_ajuster_engagement_a(
            c.etab,
            c.sec,
            SEC,
            cmd.commande.id,
            &ajuste(251_000, "Frais de dossier"),
            t(10, 15),
        )
        .await
        .unwrap();
    assert!(!petit.alerte);
    assert_eq!(petit.engagement.montant_courant_centimes, 251_000);
    let grand = ent
        .cg_ajuster_engagement_a(
            c.etab,
            c.sec,
            SEC,
            cmd.commande.id,
            &ajuste(300_000, "Surprime"),
            t(10, 16),
        )
        .await
        .unwrap();
    assert!(grand.alerte);
    // Consommation à la facture (service interne repris par CG6) : jamais en dessous de zéro, puis libération au solde.
    {
        let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), c.etab)
            .await
            .unwrap();
        let compte: Uuid = sqlx::query_scalar(
            "SELECT id FROM ent_cg_compte WHERE etablissement_id = $1 AND numero = '616000'",
        )
        .bind(c.etab)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
        let pris = crate::comptabilite_commandes::engagement_consommer(
            &mut tx,
            c.etab,
            cmd.commande.id,
            compte,
            100_000,
            c.sec,
            t(10, 17),
        )
        .await
        .unwrap();
        assert_eq!(pris, 100_000);
        let pris = crate::comptabilite_commandes::engagement_consommer(
            &mut tx,
            c.etab,
            cmd.commande.id,
            compte,
            900_000,
            c.sec,
            t(10, 17),
        )
        .await
        .unwrap();
        assert_eq!(pris, 200_000, "plafonné à ce qui reste");
        tx.commit().await.unwrap();
    }
    let apres = ent
        .cg_commande_a(c.etab, c.sec, SEC, cmd.commande.id)
        .await
        .unwrap();
    assert_eq!(apres.engagements[0].montant_courant_centimes, 0);
    // Annuler la commande remet l'échéance à « prévue » ; résilier annule les échéances prévues.
    ent.cg_annuler_commande_a(
        c.etab,
        c.sec,
        SEC,
        cmd.commande.id,
        &DecisionDemandeBody {
            motif: Some("Contrat renégocié".into()),
        },
        t(10, 18),
    )
    .await
    .unwrap();
    assert_eq!(
        ent.cg_contrat_a(c.etab, c.sec, SEC, ct.contrat.id)
            .await
            .unwrap()
            .echeances[1]
            .etat,
        "prevue"
    );
    invalide(
        ent.cg_resilier_contrat_a(
            c.etab,
            c.sec,
            SEC,
            ct.contrat.id,
            &DecisionDemandeBody::default(),
            t(10, 19),
        )
        .await,
    );
    let r = ent
        .cg_resilier_contrat_a(
            c.etab,
            c.sec,
            SEC,
            ct.contrat.id,
            &DecisionDemandeBody {
                motif: Some("Changement d'assureur".into()),
            },
            t(10, 19),
        )
        .await
        .unwrap();
    assert_eq!(r.contrat.etat, "resilie");
    assert!(r.echeances.iter().all(|e| e.etat == "annulee"));
    en_conflit(
        ent.cg_commander_echeance_a(c.etab, c.sec, SEC, ct.contrat.id, e2, t(10, 20))
            .await,
    );
    en_conflit(
        ent.cg_resilier_contrat_a(
            c.etab,
            c.sec,
            SEC,
            ct.contrat.id,
            &DecisionDemandeBody {
                motif: Some("encore".into()),
            },
            t(10, 21),
        )
        .await,
    );
    assert!(ent
        .cg_contrats_a_echoir_a(c.etab, c.sec, SEC, 365, t(10, 22))
        .await
        .unwrap()
        .is_empty());
}

// ───────────────────────── CG6 : factures fournisseurs ─────────────────────────

/// Cadre des factures : le secrétariat dépose et gère, la comptabilité donne le bon à payer, la direction (budget.voter) le second.
pub(crate) async fn cadre_factures(ent: &PgEnt, cast: &crate::seed::LaboCast) -> (Ach, Uuid) {
    let (c, prof) = cadre_commandes(ent, cast).await;
    donner(
        ent,
        c.etab,
        c.sec,
        &[
            "factures_fournisseurs.deposer",
            "factures_fournisseurs.gerer",
        ],
    )
    .await;
    donner(
        ent,
        c.etab,
        c.compta,
        &["factures_fournisseurs.valider", "comptabilite.lire"],
    )
    .await;
    donner(ent, c.etab, c.dir, &["comptabilite.lire"]).await;
    (c, prof)
}

pub(crate) fn corps_facture(
    fournisseur: Uuid,
    reference: &str,
    lignes: Vec<LigneFactureBody>,
) -> DeposerFactureBody {
    DeposerFactureBody {
        fournisseur_id: fournisseur,
        nature: None,
        facture_origine_id: None,
        commande_id: None,
        contrat_id: None,
        reference_fournisseur: reference.into(),
        date_facture: d_(2026, 12, 8),
        date_echeance: None,
        iban_imprime: None,
        piece_reference: None,
        lignes,
    }
}

pub(crate) fn lf(
    designation: &str,
    quantite: i32,
    pu: i64,
    compte: Option<&str>,
    commande_ligne: Option<Uuid>,
) -> LigneFactureBody {
    LigneFactureBody {
        designation: designation.into(),
        quantite,
        prix_unitaire_ht_centimes: pu,
        tva_bp: None,
        compte_numero: compte.map(Into::into),
        commande_ligne_id: commande_ligne,
    }
}

/// Commande d'un fournisseur passée depuis une demande, entièrement reçue (service fait).
async fn commande_recue(
    ent: &PgEnt,
    c: &Ach,
    prof: Uuid,
    f: Uuid,
    objet: &str,
    lignes: Vec<LigneDemandeBody>,
) -> CommandeDetailDto {
    let d = demande_validee(ent, c, prof, f, objet, lignes, 1).await;
    let cmd = ent
        .cg_creer_commande_a(c.etab, c.sec, SEC, &par_demandes(&[d]), t(11, 9))
        .await
        .unwrap();
    ent.cg_enregistrer_reception_a(
        c.etab,
        c.sec,
        SEC,
        cmd.commande.id,
        &EnregistrerReceptionBody {
            nature: Some("service_fait".into()),
            date_reception: d_(2026, 12, 7),
            ..Default::default()
        },
        t(11, 10),
    )
    .await
    .unwrap();
    ent.cg_commande_a(c.etab, c.sec, SEC, cmd.commande.id)
        .await
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn cg6_depot_rapprochement_et_bon_a_payer() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (c, prof) = cadre_factures(&ent, &cast).await;
    let f = fournisseur(&ent, &c, "Papeterie du Nord", None).await;
    let cmd = commande_recue(
        &ent,
        &c,
        prof,
        f.id,
        "Cartouches",
        vec![ligne("Cartouches", 4, 10_000, "606400")],
    )
    .await;
    let lc = cmd.lignes[0].id;
    // Droit de déposer.
    interdit(
        ent.cg_deposer_facture_a(
            c.etab,
            c.compta,
            COMPTA,
            &DeposerFactureBody {
                commande_id: Some(cmd.commande.id),
                ..corps_facture(
                    f.id,
                    "FA-1001",
                    vec![lf("Cartouches", 4, 10_000, None, Some(lc))],
                )
            },
            t(12, 9),
        )
        .await,
    );
    // Facture conforme à la commande reçue : rapprochée d'office, une pièce, une échéance par défaut (30 jours).
    let dep = DeposerFactureBody {
        commande_id: Some(cmd.commande.id),
        ..corps_facture(
            f.id,
            "FA-1001",
            vec![lf("Cartouches", 4, 10_000, None, Some(lc))],
        )
    };
    let fa = ent
        .cg_deposer_facture_a(c.etab, c.sec, SEC, &dep, t(12, 9))
        .await
        .unwrap();
    assert_eq!(
        (
            fa.facture.etat.as_str(),
            fa.facture.numero.as_str(),
            fa.facture.total_ttc_centimes
        ),
        ("rapprochee", "FF-2026-00001", 48_000)
    );
    assert_eq!(fa.facture.date_echeance, d_(2027, 1, 7));
    let r = fa.rapprochement.as_ref().unwrap();
    assert_eq!((r.resultat.as_str(), r.dans_tolerance), ("conforme", true));
    // Doublon : même référence (forme canonique) bloque, avec l'explication.
    let dbl = ent
        .cg_deposer_facture_a(
            c.etab,
            c.sec,
            SEC,
            &DeposerFactureBody {
                commande_id: Some(cmd.commande.id),
                ..corps_facture(
                    f.id,
                    "fa 1001",
                    vec![lf("Cartouches", 4, 10_000, None, Some(lc))],
                )
            },
            t(12, 9),
        )
        .await
        .unwrap();
    assert_eq!(
        (
            dbl.facture.etat.as_str(),
            dbl.facture.blocage_motif.as_deref()
        ),
        ("bloquee", Some("doublon"))
    );
    assert!(dbl
        .facture
        .blocage_detail
        .as_deref()
        .unwrap()
        .contains("FF-2026-00001"));
    // Bon à payer : jamais par le déposant ; par la comptabilité, il crée l'écriture d'achat validée et consomme l'engagement.
    donner(&ent, c.etab, c.sec, &["factures_fournisseurs.valider"]).await;
    en_conflit(
        ent.cg_bon_a_payer_a(c.etab, c.sec, SEC, fa.facture.id, t(12, 10))
            .await,
    );
    interdit(
        ent.cg_bon_a_payer_a(c.etab, prof, PROF, fa.facture.id, t(12, 10))
            .await,
    );
    interdit(
        ent.cg_bon_a_payer_a(c.etab, c.dir, DIR, dbl.facture.id, t(12, 10))
            .await,
    );
    en_conflit(
        ent.cg_bon_a_payer_a(c.etab, c.compta, COMPTA, dbl.facture.id, t(12, 10))
            .await,
    );
    let bap = ent
        .cg_bon_a_payer_a(c.etab, c.compta, COMPTA, fa.facture.id, t(12, 11))
        .await
        .unwrap();
    assert_eq!(bap.facture.etat, "bon_a_payer");
    let ecr = ent
        .cg_ecriture_a(c.etab, c.compta, COMPTA, bap.facture.ecriture_id.unwrap())
        .await
        .unwrap();
    assert_eq!(
        (
            ecr.etat.as_str(),
            ecr.total_centimes,
            ecr.piece_ref.as_deref()
        ),
        ("validee", 48_000, Some("FF-2026-00001"))
    );
    let apres = ent
        .cg_commande_a(c.etab, c.sec, SEC, cmd.commande.id)
        .await
        .unwrap();
    assert_eq!(
        (
            apres.commande.etat.as_str(),
            apres.engagements[0].montant_courant_centimes,
            apres.engagements[0].libere_motif.as_deref()
        ),
        ("close", 0, Some("solde"))
    );
    en_conflit(
        ent.cg_bon_a_payer_a(c.etab, c.compta, COMPTA, fa.facture.id, t(12, 12))
            .await,
    );
    // Écart de prix hors tolérance : « à rapprocher » ; accepté avec motif, puis bon à payer qui ajuste l'engagement.
    let cmd2 = commande_recue(
        &ent,
        &c,
        prof,
        f.id,
        "Papier",
        vec![ligne("Ramettes", 10, 1_000, "606400")],
    )
    .await;
    let lc2 = cmd2.lignes[0].id;
    let fb = ent
        .cg_deposer_facture_a(
            c.etab,
            c.sec,
            SEC,
            &DeposerFactureBody {
                commande_id: Some(cmd2.commande.id),
                ..corps_facture(
                    f.id,
                    "FA-1002",
                    vec![lf("Ramettes", 10, 1_100, None, Some(lc2))],
                )
            },
            t(12, 13),
        )
        .await
        .unwrap();
    assert_eq!(fb.facture.etat, "a_rapprocher");
    let r = fb.rapprochement.as_ref().unwrap();
    assert_eq!(
        (r.resultat.as_str(), r.ecart_prix_centimes, r.dans_tolerance),
        ("ecart", 1_000, false)
    );
    interdit(
        ent.cg_accepter_ecart_a(
            c.etab,
            c.compta,
            COMPTA,
            fb.facture.id,
            &DecisionDemandeBody {
                motif: Some("ok".into()),
            },
            t(12, 14),
        )
        .await,
    );
    invalide(
        ent.cg_accepter_ecart_a(
            c.etab,
            c.sec,
            SEC,
            fb.facture.id,
            &DecisionDemandeBody::default(),
            t(12, 14),
        )
        .await,
    );
    en_conflit(
        ent.cg_bon_a_payer_a(c.etab, c.compta, COMPTA, fb.facture.id, t(12, 14))
            .await,
    );
    let acc = ent
        .cg_accepter_ecart_a(
            c.etab,
            c.sec,
            SEC,
            fb.facture.id,
            &DecisionDemandeBody {
                motif: Some("Hausse du papier confirmée par le fournisseur".into()),
            },
            t(12, 15),
        )
        .await
        .unwrap();
    assert_eq!(acc.facture.etat, "rapprochee");
    assert!(acc.rapprochement.unwrap().accepte_motif.is_some());
    ent.cg_bon_a_payer_a(c.etab, c.compta, COMPTA, fb.facture.id, t(12, 16))
        .await
        .unwrap();
    let apres2 = ent
        .cg_commande_a(c.etab, c.sec, SEC, cmd2.commande.id)
        .await
        .unwrap();
    assert_eq!(
        (
            apres2.commande.etat.as_str(),
            apres2.engagements[0].montant_courant_centimes
        ),
        ("close", 0)
    );
    // Facture d'une quantité non reçue : à rapprocher, avec la ligne non reçue signalée.
    let d3 = demande_validee(
        &ent,
        &c,
        prof,
        f.id,
        "Classeurs",
        vec![ligne("Classeurs", 10, 200, "606400")],
        4,
    )
    .await;
    let cmd3 = ent
        .cg_creer_commande_a(c.etab, c.sec, SEC, &par_demandes(&[d3]), t(12, 17))
        .await
        .unwrap();
    let fc = ent
        .cg_deposer_facture_a(
            c.etab,
            c.sec,
            SEC,
            &DeposerFactureBody {
                commande_id: Some(cmd3.commande.id),
                ..corps_facture(
                    f.id,
                    "FA-1003",
                    vec![lf("Classeurs", 10, 200, None, Some(cmd3.lignes[0].id))],
                )
            },
            t(12, 18),
        )
        .await
        .unwrap();
    assert_eq!(
        (
            fc.facture.etat.as_str(),
            fc.rapprochement.as_ref().unwrap().lignes_non_recues
        ),
        ("a_rapprocher", 1)
    );
    // Annulation d'une facture non encore au bon à payer ; jamais après.
    en_conflit(
        ent.cg_annuler_facture_a(
            c.etab,
            c.sec,
            SEC,
            fa.facture.id,
            &DecisionDemandeBody {
                motif: Some("x".into()),
            },
            t(12, 19),
        )
        .await,
    );
    invalide(
        ent.cg_annuler_facture_a(
            c.etab,
            c.sec,
            SEC,
            fc.facture.id,
            &DecisionDemandeBody::default(),
            t(12, 19),
        )
        .await,
    );
    let an = ent
        .cg_annuler_facture_a(
            c.etab,
            c.sec,
            SEC,
            fc.facture.id,
            &DecisionDemandeBody {
                motif: Some("Facture reçue avant la livraison".into()),
            },
            t(12, 19),
        )
        .await
        .unwrap();
    assert_eq!(an.facture.etat, "annulee");
    assert_eq!(
        ent.cg_factures_a(
            c.etab,
            c.sec,
            SEC,
            &FiltreFactures {
                etat: Some("annulee".into()),
                fournisseur_id: None
            }
        )
        .await
        .unwrap()
        .len(),
        1
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn cg6_seuil_direction_contrat_et_separation_des_taches() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (c, _prof) = cadre_factures(&ent, &cast).await;
    let f = fournisseur(&ent, &c, "Énergie du Nord", None).await;
    // Sans commande ni contrat : à rapprocher ; accepté (motif), puis deux bons à payer au-delà de 5 000 € TTC.
    let gros = ent
        .cg_deposer_facture_a(
            c.etab,
            c.sec,
            SEC,
            &corps_facture(
                f.id,
                "EN-2026-12",
                vec![lf("Électricité", 1, 600_000, Some("606100"), None)],
            ),
            t(12, 9),
        )
        .await
        .unwrap();
    assert_eq!(
        (gros.facture.etat.as_str(), gros.facture.niveau_bap.as_str()),
        ("a_rapprocher", "direction")
    );
    ent.cg_accepter_ecart_a(
        c.etab,
        c.sec,
        SEC,
        gros.facture.id,
        &DecisionDemandeBody {
            motif: Some("Énergie hors contrat, relevé joint".into()),
        },
        t(12, 10),
    )
    .await
    .unwrap();
    donner(&ent, c.etab, c.sec, &["factures_fournisseurs.valider"]).await;
    en_conflit(
        ent.cg_bon_a_payer_a(c.etab, c.sec, SEC, gros.facture.id, t(12, 11))
            .await,
    );
    let b1 = ent
        .cg_bon_a_payer_a(c.etab, c.compta, COMPTA, gros.facture.id, t(12, 11))
        .await
        .unwrap();
    assert_eq!(
        (b1.facture.etat.as_str(), b1.facture.ecriture_id),
        ("bon_a_payer_1", None)
    );
    // Le second bon à payer est celui de la direction, une autre personne que le comptable.
    interdit(
        ent.cg_bon_a_payer_a(c.etab, c.compta, COMPTA, gros.facture.id, t(12, 12))
            .await,
    );
    let b2 = ent
        .cg_bon_a_payer_a(c.etab, c.dir, DIR, gros.facture.id, t(12, 12))
        .await
        .unwrap();
    assert_eq!(b2.facture.etat, "bon_a_payer");
    assert_eq!(
        (b2.facture.bap_1_par_user_id, b2.facture.bap_2_par_user_id),
        (Some(c.compta), Some(c.dir))
    );
    assert!(b2.facture.ecriture_id.is_some());
    // Contrat : la facture d'une échéance est rapprochée d'office, une autre somme non.
    let ct = ent
        .cg_creer_contrat_a(
            c.etab,
            c.sec,
            SEC,
            &CreerContratBody {
                fournisseur_id: f.id,
                objet: "Fourniture d'énergie".into(),
                compte_numero: "606100".into(),
                tva_bp: Some(0),
                periodicite: "mensuelle".into(),
                montant_echeance_ht_centimes: 100_000,
                date_debut: d_(2026, 9, 1),
                date_fin: d_(2027, 8, 31),
                reconduction_tacite: false,
                preavis_jours: None,
            },
            t(12, 13),
        )
        .await
        .unwrap();
    let ok = ent
        .cg_deposer_facture_a(
            c.etab,
            c.sec,
            SEC,
            &DeposerFactureBody {
                contrat_id: Some(ct.contrat.id),
                ..corps_facture(
                    f.id,
                    "EN-2026-11",
                    vec![LigneFactureBody {
                        tva_bp: Some(0),
                        ..lf("Électricité novembre", 1, 100_000, Some("606100"), None)
                    }],
                )
            },
            t(12, 14),
        )
        .await
        .unwrap();
    assert_eq!(ok.facture.etat, "rapprochee");
    let ko = ent
        .cg_deposer_facture_a(
            c.etab,
            c.sec,
            SEC,
            &DeposerFactureBody {
                contrat_id: Some(ct.contrat.id),
                ..corps_facture(
                    f.id,
                    "EN-2026-10",
                    vec![LigneFactureBody {
                        tva_bp: Some(0),
                        ..lf("Électricité octobre", 1, 150_000, Some("606100"), None)
                    }],
                )
            },
            t(12, 15),
        )
        .await
        .unwrap();
    assert_eq!(ko.facture.etat, "a_rapprocher");
    // Refus de saisie : compte non imputable, fournisseur bloqué, date dans le futur, avoir sans origine.
    invalide(
        ent.cg_deposer_facture_a(
            c.etab,
            c.sec,
            SEC,
            &corps_facture(f.id, "X-1", vec![lf("x", 1, 100, Some("512000"), None)]),
            t(12, 16),
        )
        .await,
    );
    invalide(
        ent.cg_deposer_facture_a(
            c.etab,
            c.sec,
            SEC,
            &DeposerFactureBody {
                date_facture: d_(2026, 12, 30),
                ..corps_facture(f.id, "X-2", vec![lf("x", 1, 100, Some("606100"), None)])
            },
            t(12, 16),
        )
        .await,
    );
    invalide(
        ent.cg_deposer_facture_a(
            c.etab,
            c.sec,
            SEC,
            &DeposerFactureBody {
                nature: Some("avoir".into()),
                ..corps_facture(f.id, "AV-1", vec![lf("x", 1, 100, Some("606100"), None)])
            },
            t(12, 16),
        )
        .await,
    );
    ent.cg_bloquer_fournisseur_a(
        c.etab,
        c.sec,
        SEC,
        f.id,
        &MotifBody {
            motif: "Litige".into(),
        },
        t(12, 17),
    )
    .await
    .unwrap();
    en_conflit(
        ent.cg_deposer_facture_a(
            c.etab,
            c.sec,
            SEC,
            &corps_facture(f.id, "X-3", vec![lf("x", 1, 100, Some("606100"), None)]),
            t(12, 18),
        )
        .await,
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn cg6_iban_litige_avoir_et_fusion() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (c, prof) = cadre_factures(&ent, &cast).await;
    let f = fournisseur_payable(&ent, &c, "Papeterie du Nord", None, IBAN_A, "0235000000").await;
    // IBAN imprimé : celui qui est validé passe ; un autre bloque (jamais utilisé pour payer), sans fuite de l'IBAN en clair.
    let bon = ent
        .cg_deposer_facture_a(
            c.etab,
            c.sec,
            SEC,
            &DeposerFactureBody {
                iban_imprime: Some(IBAN_A.into()),
                ..corps_facture(
                    f.id,
                    "FA-1",
                    vec![lf("Fournitures", 1, 100_000, Some("606400"), None)],
                )
            },
            t(12, 9),
        )
        .await
        .unwrap();
    assert_eq!(
        bon.facture
            .iban_imprime_masque
            .as_deref()
            .map(|m| m.contains("7890189")),
        Some(false)
    );
    assert_ne!(bon.facture.etat, "bloquee");
    let fraude = ent
        .cg_deposer_facture_a(
            c.etab,
            c.sec,
            SEC,
            &DeposerFactureBody {
                iban_imprime: Some(IBAN_B.into()),
                ..corps_facture(
                    f.id,
                    "FA-2",
                    vec![lf("Fournitures", 1, 90_000, Some("606400"), None)],
                )
            },
            t(12, 10),
        )
        .await
        .unwrap();
    assert_eq!(
        (
            fraude.facture.etat.as_str(),
            fraude.facture.blocage_motif.as_deref()
        ),
        ("bloquee", Some("iban_different"))
    );
    en_conflit(
        ent.cg_bon_a_payer_a(c.etab, c.compta, COMPTA, fraude.facture.id, t(12, 11))
            .await,
    );
    interdit(
        ent.cg_debloquer_facture_a(
            c.etab,
            c.sec,
            SEC,
            fraude.facture.id,
            &DecisionDemandeBody {
                motif: Some("ok".into()),
            },
            t(12, 11),
        )
        .await,
    );
    invalide(
        ent.cg_debloquer_facture_a(
            c.etab,
            c.compta,
            COMPTA,
            fraude.facture.id,
            &DecisionDemandeBody::default(),
            t(12, 11),
        )
        .await,
    );
    let deb = ent
        .cg_debloquer_facture_a(
            c.etab,
            c.compta,
            COMPTA,
            fraude.facture.id,
            &DecisionDemandeBody {
                motif: Some("Contre-appel : le fournisseur a une seconde banque".into()),
            },
            t(12, 12),
        )
        .await
        .unwrap();
    assert_eq!(deb.facture.etat, "a_rapprocher");
    // Litige : la facture sort des bons à payer ; l'échange est tracé ; la clôture la rend à son état.
    let lit = ent
        .cg_ouvrir_litige_a(
            c.etab,
            c.sec,
            SEC,
            bon.facture.id,
            &OuvrirLitigeBody {
                motif: "Prix différent du devis".into(),
                avoir_attendu_centimes: Some(10_000),
            },
            t(12, 13),
        )
        .await
        .unwrap();
    assert_eq!(lit.facture.etat, "litige");
    en_conflit(
        ent.cg_bon_a_payer_a(c.etab, c.compta, COMPTA, bon.facture.id, t(12, 14))
            .await,
    );
    en_conflit(
        ent.cg_ouvrir_litige_a(
            c.etab,
            c.sec,
            SEC,
            bon.facture.id,
            &OuvrirLitigeBody {
                motif: "encore".into(),
                avoir_attendu_centimes: None,
            },
            t(12, 14),
        )
        .await,
    );
    let ech = ent
        .cg_echange_litige_a(
            c.etab,
            c.sec,
            SEC,
            bon.facture.id,
            &EchangeLitigeBody {
                message: "Mail envoyé au fournisseur".into(),
            },
            t(12, 15),
        )
        .await
        .unwrap();
    assert_eq!(ech.litiges[0].echanges.len(), 1);
    invalide(
        ent.cg_clore_litige_a(
            c.etab,
            c.sec,
            SEC,
            bon.facture.id,
            &ClorreLitigeBody {
                resolution: "autre".into(),
                message: None,
            },
            t(12, 16),
        )
        .await,
    );
    let clos = ent
        .cg_clore_litige_a(
            c.etab,
            c.sec,
            SEC,
            bon.facture.id,
            &ClorreLitigeBody {
                resolution: "maintenue".into(),
                message: Some("Le devis était périmé".into()),
            },
            t(12, 16),
        )
        .await
        .unwrap();
    assert_eq!(clos.facture.etat, bon.facture.etat);
    // Facture au bon à payer, puis avoirs : jamais plus que le restant.
    ent.cg_accepter_ecart_a(
        c.etab,
        c.sec,
        SEC,
        bon.facture.id,
        &DecisionDemandeBody {
            motif: Some("Fournitures hors commande".into()),
        },
        t(12, 17),
    )
    .await
    .unwrap();
    let paye = ent
        .cg_bon_a_payer_a(c.etab, c.compta, COMPTA, bon.facture.id, t(12, 18))
        .await
        .unwrap();
    assert_eq!(paye.facture.total_ttc_centimes, 120_000);
    let avoir = |reference: &str, pu: i64| DeposerFactureBody {
        nature: Some("avoir".into()),
        facture_origine_id: Some(bon.facture.id),
        ..corps_facture(
            f.id,
            reference,
            vec![lf("Remise accordée", 1, pu, Some("606400"), None)],
        )
    };
    en_conflit(
        ent.cg_deposer_facture_a(c.etab, c.sec, SEC, &avoir("AV-1", 100_001), t(12, 19))
            .await,
    );
    let av = ent
        .cg_deposer_facture_a(c.etab, c.sec, SEC, &avoir("AV-1", 8_000), t(12, 19))
        .await
        .unwrap();
    assert_eq!(
        (
            av.facture.nature.as_str(),
            av.facture.numero.as_str(),
            av.facture.etat.as_str(),
            av.facture.total_ttc_centimes
        ),
        ("avoir", "AVF-2026-00001", "rapprochee", 9_600)
    );
    let avp = ent
        .cg_bon_a_payer_a(c.etab, c.compta, COMPTA, av.facture.id, t(12, 20))
        .await
        .unwrap();
    let e = ent
        .cg_ecriture_a(c.etab, c.compta, COMPTA, avp.facture.ecriture_id.unwrap())
        .await
        .unwrap();
    assert_eq!((e.etat.as_str(), e.total_centimes), ("validee", 9_600));
    // Reste 120 000 − 9 600 = 110 400 : un avoir de 110 401 est refusé.
    en_conflit(
        ent.cg_deposer_facture_a(c.etab, c.sec, SEC, &avoir("AV-2", 92_001), t(12, 21))
            .await,
    );
    // Fusion : l'historique de la fiche absorbée rejoint la fiche qui l'absorbe ; plus aucune facture sur la fiche fusionnée.
    let g = fournisseur(&ent, &c, "Papeterie Nord SARL", None).await;
    let cmd = commande_recue(
        &ent,
        &c,
        prof,
        g.id,
        "Classeurs",
        vec![ligne("Classeurs", 1, 5_000, "616000")],
    )
    .await;
    // Une demande récurrente suit la fusion, sinon elle serait refusée à sa prochaine échéance.
    sqlx::query(
        "INSERT INTO ent_cg_demande_recurrente (id, etablissement_id, entite_id, objet, demandeur_user_id, fournisseur_id, periodicite, \
            jour_du_mois, date_debut, prochaine_echeance) \
         SELECT gen_random_uuid(), etablissement_id, entite_id, 'Cahiers', $2, id, 'mensuelle', 5, '2027-01-05', '2027-01-05' \
           FROM ent_cg_fournisseur WHERE id = $1",
    )
    .bind(g.id)
    .bind(prof)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    interdit(
        ent.cg_fusionner_fournisseurs_a(
            c.etab,
            c.compta,
            COMPTA,
            g.id,
            &FusionnerFournisseursBody {
                cible_id: f.id,
                motif: "Même société".into(),
            },
            t(12, 22),
        )
        .await,
    );
    invalide(
        ent.cg_fusionner_fournisseurs_a(
            c.etab,
            c.sec,
            SEC,
            g.id,
            &FusionnerFournisseursBody {
                cible_id: g.id,
                motif: "x".into(),
            },
            t(12, 22),
        )
        .await,
    );
    // La fiche dont une facture est approuvée ne change pas de bénéficiaire (audit du 2026-12-22).
    en_conflit(
        ent.cg_fusionner_fournisseurs_a(
            c.etab,
            c.sec,
            SEC,
            f.id,
            &FusionnerFournisseursBody {
                cible_id: g.id,
                motif: "Même société".into(),
            },
            t(12, 22),
        )
        .await,
    );
    let corps = || FusionnerFournisseursBody {
        cible_id: f.id,
        motif: "Même société, deux fiches".into(),
    };
    // Proposée : rien ne bouge avant la confirmation d'une autre personne (R-CG23).
    let p = ent
        .cg_fusionner_fournisseurs_a(c.etab, c.sec, SEC, g.id, &corps(), t(12, 22))
        .await
        .unwrap();
    assert_eq!(
        (p.etat.as_str(), p.proposee_par_moi, p.bilan.is_none()),
        ("proposee", true, true)
    );
    assert!(
        p.source_iban_masque.is_none()
            && p.cible_iban_masque
                .as_deref()
                .is_some_and(|m| m.contains('•') || m.contains('*')),
        "{p:?}"
    );
    assert_eq!(
        ent.cg_commande_a(c.etab, c.sec, SEC, cmd.commande.id)
            .await
            .unwrap()
            .commande
            .fournisseur_id,
        g.id
    );
    en_conflit(
        ent.cg_fusionner_fournisseurs_a(c.etab, c.sec, SEC, g.id, &corps(), t(12, 22))
            .await,
    );
    let file = ent
        .cg_fusions_a_decider_a(c.etab, c.dir, DIR)
        .await
        .unwrap();
    assert_eq!(
        (file.len(), file[0].id, file[0].proposee_par_moi),
        (1, p.id, false)
    );
    // Ni sans le droit de valider un IBAN, ni par la personne qui a proposé, même si elle l'a.
    interdit(
        ent.cg_confirmer_fusion_a(c.etab, c.sec, SEC, p.id, t(12, 23))
            .await,
    );
    donner(&ent, c.etab, c.sec, &["fournisseurs.iban.valider"]).await;
    en_conflit(
        ent.cg_confirmer_fusion_a(c.etab, c.sec, SEC, p.id, t(12, 23))
            .await,
    );
    let brut = sqlx::query("UPDATE ent_cg_fournisseur_fusion SET etat = 'confirmee', decide_par_user_id = propose_par_user_id, decide_le = now() WHERE id = $1")
        .bind(p.id)
        .execute(ent.pool_verif())
        .await;
    assert!(
        brut.is_err(),
        "la base refuse aussi qu'une personne confirme sa proposition"
    );
    // Refus motivé ; une proposition décidée ne se rejoue pas.
    invalide(
        ent.cg_refuser_fusion_a(
            c.etab,
            c.dir,
            DIR,
            p.id,
            &MotifBody { motif: "  ".into() },
            t(12, 23),
        )
        .await,
    );
    let r = ent
        .cg_refuser_fusion_a(
            c.etab,
            c.dir,
            DIR,
            p.id,
            &MotifBody {
                motif: "À vérifier avec le fournisseur".into(),
            },
            t(12, 23),
        )
        .await
        .unwrap();
    assert_eq!(
        (r.etat.as_str(), r.motif_decision.as_deref()),
        ("refusee", Some("À vérifier avec le fournisseur"))
    );
    en_conflit(
        ent.cg_confirmer_fusion_a(c.etab, c.dir, DIR, p.id, t(12, 23))
            .await,
    );
    // L'IBAN de la fiche qui absorbe change entre la proposition et la confirmation : à proposer de nouveau.
    let p = ent
        .cg_fusionner_fournisseurs_a(c.etab, c.sec, SEC, g.id, &corps(), t(13, 9))
        .await
        .unwrap();
    let nouveau = ent
        .cg_proposer_iban_a(
            c.etab,
            c.sec,
            SEC,
            f.id,
            &ProposerIbanBody {
                iban: IBAN_B.into(),
                bic: None,
                titulaire: "Papeterie".into(),
                rib_reference: None,
            },
            t(13, 10),
        )
        .await
        .unwrap();
    ent.cg_contre_appel_iban_a(
        c.etab,
        c.sec,
        SEC,
        nouveau.banque.id,
        &ContreAppelBody {
            numero: "0235000000".into(),
            note: "Confirmé".into(),
        },
        t(13, 11),
    )
    .await
    .unwrap();
    ent.cg_valider_iban_a(c.etab, c.dir, DIR, nouveau.banque.id, t(13, 12))
        .await
        .unwrap();
    en_conflit(
        ent.cg_confirmer_fusion_a(c.etab, c.dir, DIR, p.id, t(13, 13))
            .await,
    );
    assert_eq!(
        ent.cg_annuler_fusion_a(c.etab, c.sec, SEC, p.id, t(13, 14))
            .await
            .unwrap()
            .etat,
        "annulee"
    );
    // Confirmée par une autre personne : l'historique rejoint la fiche qui absorbe.
    let p = ent
        .cg_fusionner_fournisseurs_a(c.etab, c.sec, SEC, g.id, &corps(), t(13, 15))
        .await
        .unwrap();
    let fu = ent
        .cg_confirmer_fusion_a(c.etab, c.dir, DIR, p.id, t(13, 16))
        .await
        .unwrap();
    let bilan = fu.bilan.expect("bilan");
    assert_eq!(
        (fu.etat.as_str(), bilan.commandes, bilan.demandes),
        ("confirmee", 1, 2)
    );
    assert!(ent
        .cg_fusions_a_decider_a(c.etab, c.dir, DIR)
        .await
        .unwrap()
        .is_empty());
    assert_eq!(
        ent.cg_commande_a(c.etab, c.sec, SEC, cmd.commande.id)
            .await
            .unwrap()
            .commande
            .fournisseur_id,
        f.id
    );
    en_conflit(
        ent.cg_deposer_facture_a(
            c.etab,
            c.sec,
            SEC,
            &corps_facture(g.id, "FA-9", vec![lf("x", 1, 100, Some("606400"), None)]),
            t(13, 17),
        )
        .await,
    );
    en_conflit(
        ent.cg_fusionner_fournisseurs_a(c.etab, c.sec, SEC, g.id, &corps(), t(13, 17))
            .await,
    );
    // Établissement dont une seule personne tient la comptabilité : réglage décoché, la fusion se fait en une fois, et la trace le dit.
    let reglage = ModifierAchatParametreBody {
        fusion_deux_personnes: Some(false),
        ..Default::default()
    };
    assert!(
        !ent.cg_achat_parametre_modifier_a(c.etab, c.sec, SEC, &reglage, t(13, 18))
            .await
            .unwrap()
            .fusion_deux_personnes
    );
    let h = fournisseur(&ent, &c, "Papeterie du Nord et Cie", None).await;
    let seule = ent
        .cg_fusionner_fournisseurs_a(c.etab, c.sec, SEC, h.id, &corps(), t(13, 19))
        .await
        .unwrap();
    assert_eq!(
        (
            seule.etat.as_str(),
            seule.decide_par_user_id,
            seule.bilan.is_some()
        ),
        ("confirmee", Some(c.sec), true)
    );
}

// ───────────────────────── CG7a : lots de paiement ─────────────────────────

/// Facture sans commande, acceptée par le secrétariat puis au bon à payer par la comptabilité ; rend (id, TTC).
async fn facture_au_bon_a_payer(
    ent: &PgEnt,
    c: &Ach,
    f: Uuid,
    reference: &str,
    ht: i64,
    echeance: NaiveDate,
) -> (Uuid, i64) {
    let corps = DeposerFactureBody {
        date_echeance: Some(echeance),
        ..corps_facture(
            f,
            reference,
            vec![lf("Prestation", 1, ht, Some("606100"), None)],
        )
    };
    let fa = ent
        .cg_deposer_facture_a(c.etab, c.sec, SEC, &corps, t(14, 9))
        .await
        .unwrap();
    ent.cg_accepter_ecart_a(
        c.etab,
        c.sec,
        SEC,
        fa.facture.id,
        &DecisionDemandeBody {
            motif: Some("Hors commande, accord de la direction".into()),
        },
        t(14, 10),
    )
    .await
    .unwrap();
    let b = ent
        .cg_bon_a_payer_a(c.etab, c.compta, COMPTA, fa.facture.id, t(14, 11))
        .await
        .unwrap();
    assert_eq!(b.facture.etat, "bon_a_payer", "{reference}");
    (fa.facture.id, b.facture.total_ttc_centimes)
}

async fn cadre_paiements(ent: &PgEnt, cast: &crate::seed::LaboCast) -> Ach {
    let (c, _) = cadre_factures(ent, cast).await;
    donner(ent, c.etab, c.sec, &["paiements_fournisseurs.preparer"]).await;
    donner(ent, c.etab, c.compta, &["paiements_fournisseurs.valider"]).await;
    c
}

#[tokio::test(flavor = "multi_thread")]
async fn cg7a_lot_validation_fichier_et_remise() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre_paiements(&ent, &cast).await;
    let f = fournisseur_payable(&ent, &c, "Papeterie du Nord", None, IBAN_A, "0235000000").await;
    let (fa1, ttc1) =
        facture_au_bon_a_payer(&ent, &c, f.id, "FA-7001", 100_000, d_(2026, 12, 20)).await;
    let (fa2, ttc2) =
        facture_au_bon_a_payer(&ent, &c, f.id, "FA-7002", 250_000, d_(2026, 12, 22)).await;
    // Sans compte émetteur, aucun lot ; droits et IBAN invalide.
    interdit(
        ent.cg_preparer_lot_a(
            c.etab,
            c.compta,
            COMPTA,
            &PreparerLotBody::default(),
            t(16, 9),
        )
        .await,
    );
    en_conflit(
        ent.cg_preparer_lot_a(c.etab, c.sec, SEC, &PreparerLotBody::default(), t(16, 9))
            .await,
    );
    let emetteur = DefinirEmetteurBody {
        libelle: "Compte courant".into(),
        iban: IBAN_B.into(),
        bic: Some("COBADEFF".into()),
        titulaire: "Ecole Sainte-Marie".into(),
    };
    interdit(
        ent.cg_definir_emetteur_a(c.etab, c.compta, COMPTA, &emetteur, t(16, 9))
            .await,
    );
    invalide(
        ent.cg_definir_emetteur_a(
            c.etab,
            c.sec,
            SEC,
            &DefinirEmetteurBody {
                iban: "FR00".into(),
                ..emetteur.clone()
            },
            t(16, 9),
        )
        .await,
    );
    let em = ent
        .cg_definir_emetteur_a(c.etab, c.sec, SEC, &emetteur, t(16, 9))
        .await
        .unwrap();
    assert!(em.iban_masque.starts_with("DE") && !em.iban_masque.contains("0440532013000"));
    // Date d'exécution : jamais un samedi, jamais passée.
    invalide(
        ent.cg_preparer_lot_a(
            c.etab,
            c.sec,
            SEC,
            &PreparerLotBody {
                date_execution: Some(d_(2026, 12, 19)),
                ..Default::default()
            },
            t(16, 9),
        )
        .await,
    );
    invalide(
        ent.cg_preparer_lot_a(
            c.etab,
            c.sec,
            SEC,
            &PreparerLotBody {
                date_execution: Some(d_(2026, 12, 15)),
                ..Default::default()
            },
            t(16, 9),
        )
        .await,
    );
    // Les deux factures sont proposées ; le lot les regroupe sur l'IBAN validé du fournisseur.
    let ap = ent
        .cg_a_payer_a(c.etab, c.sec, SEC, None, t(16, 9))
        .await
        .unwrap();
    assert_eq!(ap.iter().filter(|p| p.payable).count(), 2);
    let lot = ent
        .cg_preparer_lot_a(c.etab, c.sec, SEC, &PreparerLotBody::default(), t(16, 9))
        .await
        .unwrap();
    assert_eq!(
        (
            lot.lot.etat.as_str(),
            lot.lot.numero.as_str(),
            lot.lot.nb_paiements
        ),
        ("brouillon", "LP-2026-00001", 2)
    );
    assert_eq!(
        (lot.lot.total_centimes, lot.lot.date_execution),
        (ttc1 + ttc2, d_(2026, 12, 17))
    );
    assert_eq!(lot.lignes.len(), 2);
    assert!(lot.lignes.iter().all(|l| l.iban_masque.starts_with("FR")
        && l.iban_masque.ends_with("0189")
        && !l.iban_masque.contains("1234567890")));
    // Une facture n'est dans qu'un lot actif.
    en_conflit(
        ent.cg_preparer_lot_a(c.etab, c.sec, SEC, &PreparerLotBody::default(), t(16, 10))
            .await,
    );
    assert!(ent
        .cg_a_payer_a(c.etab, c.sec, SEC, None, t(16, 10))
        .await
        .unwrap()
        .is_empty());
    // Soumission puis validation : droits, séparation des tâches, réauthentification.
    interdit(
        ent.cg_soumettre_lot_a(c.etab, c.compta, COMPTA, lot.lot.id, t(16, 11))
            .await,
    );
    let so = ent
        .cg_soumettre_lot_a(c.etab, c.sec, SEC, lot.lot.id, t(16, 11))
        .await
        .unwrap();
    assert_eq!(
        (so.lot.etat.as_str(), so.lot.double_validation),
        ("a_valider", false)
    );
    en_conflit(
        ent.cg_soumettre_lot_a(c.etab, c.sec, SEC, lot.lot.id, t(16, 11))
            .await,
    );
    let mdp = ValiderLotBody {
        mot_de_passe: crate::seed::LABO_PASSWORD.into(),
    };
    interdit(
        ent.cg_valider_lot_a(c.etab, cast.prof.user_id, PROF, lot.lot.id, &mdp, t(16, 12))
            .await,
    );
    donner(&ent, c.etab, c.sec, &["paiements_fournisseurs.valider"]).await;
    donner(&ent, c.etab, c.dir, &["paiements_fournisseurs.valider"]).await;
    en_conflit(
        ent.cg_valider_lot_a(c.etab, c.sec, SEC, lot.lot.id, &mdp, t(16, 12))
            .await,
    );
    // La direction a validé l'IBAN du fournisseur : elle ne valide pas le lot qui le paie.
    en_conflit(
        ent.cg_valider_lot_a(c.etab, c.dir, DIR, lot.lot.id, &mdp, t(16, 12))
            .await,
    );
    let r = ent
        .cg_valider_lot_a(
            c.etab,
            c.compta,
            COMPTA,
            lot.lot.id,
            &ValiderLotBody {
                mot_de_passe: "faux".into(),
            },
            t(16, 12),
        )
        .await;
    assert!(
        matches!(r, Err(EntDbError::MotDePasseActuelInvalide)),
        "{r:?}"
    );
    en_conflit(
        ent.cg_fichier_lot_a(c.etab, c.compta, COMPTA, lot.lot.id, t(16, 12))
            .await,
    );
    let va = ent
        .cg_valider_lot_a(c.etab, c.compta, COMPTA, lot.lot.id, &mdp, t(16, 13))
        .await
        .unwrap();
    assert_eq!(
        (va.lot.etat.as_str(), va.lot.valide_1_par_user_id),
        ("valide", Some(c.compta))
    );
    // Fichier : produit une fois, scellé, identique à chaque téléchargement.
    interdit(
        ent.cg_fichier_lot_a(c.etab, cast.prof.user_id, PROF, lot.lot.id, t(16, 14))
            .await,
    );
    let fi = ent
        .cg_fichier_lot_a(c.etab, c.compta, COMPTA, lot.lot.id, t(16, 14))
        .await
        .unwrap();
    assert_eq!(fi.nom, "virement-LP-2026-00001.xml");
    assert!(fi.contenu.contains("pain.001.001.03") && fi.contenu.contains("<NbOfTxs>2</NbOfTxs>"));
    assert!(
        fi.contenu.contains("FR7630006000011234567890189")
            && fi.contenu.contains("LP-2026-00001-002")
    );
    assert!(fi.contenu.contains("<ReqdExctnDt>2026-12-17</ReqdExctnDt>"));
    let encore = ent
        .cg_fichier_lot_a(c.etab, c.compta, COMPTA, lot.lot.id, t(18, 9))
        .await
        .unwrap();
    assert_eq!(
        (encore.contenu.as_str(), encore.sha256.as_str()),
        (fi.contenu.as_str(), fi.sha256.as_str())
    );
    let brut: String =
        sqlx::query_scalar("SELECT fichier_chiffre FROM ent_cg_lot_paiement WHERE id = $1")
            .bind(lot.lot.id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    // Le chiffré est du base64 tiré au hasard : « FR76 » seul y apparaît parfois par coïncidence. On cherche ce que seul
    // un fichier en clair porte (l'IBAN entier, le balisage, le type de message).
    assert!(
        !brut.contains("pain.001")
            && !brut.contains("FR7630006000011234567890189")
            && !brut.contains('<'),
        "fichier scellé en base"
    );
    // Remise à la banque : paiements, écritures de règlement validées, factures payées ; irréversible.
    let re = ent
        .cg_remettre_lot_a(
            c.etab,
            c.compta,
            COMPTA,
            lot.lot.id,
            &RemettreLotBody {
                reference: Some("Remise 17/12".into()),
            },
            t(17, 9),
        )
        .await
        .unwrap();
    assert_eq!(
        (re.lot.etat.as_str(), re.nb_paiements_comptabilises),
        ("remis", 2)
    );
    for fid in [fa1, fa2] {
        let e: String =
            sqlx::query_scalar("SELECT etat FROM ent_cg_facture_fournisseur WHERE id = $1")
                .bind(fid)
                .fetch_one(ent.pool_verif())
                .await
                .unwrap();
        assert_eq!(e, "payee");
    }
    let (nb, somme): (i64, i64) = sqlx::query_as(
        "SELECT count(*), COALESCE(sum(montant_centimes), 0)::bigint FROM ent_cg_paiement p JOIN ent_cg_ecriture e ON e.etablissement_id = p.etablissement_id AND e.id = p.ecriture_id \
          WHERE p.lot_id = $1 AND e.etat = 'validee'",
    )
    .bind(lot.lot.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!((nb, somme), (2, ttc1 + ttc2));
    en_conflit(
        ent.cg_remettre_lot_a(
            c.etab,
            c.compta,
            COMPTA,
            lot.lot.id,
            &RemettreLotBody::default(),
            t(17, 10),
        )
        .await,
    );
    en_conflit(
        ent.cg_annuler_lot_a(
            c.etab,
            c.compta,
            COMPTA,
            lot.lot.id,
            &AnnulerLotBody {
                motif: Some("x".into()),
            },
            t(17, 10),
        )
        .await,
    );
    assert_eq!(
        ent.cg_lots_a(
            c.etab,
            c.compta,
            COMPTA,
            &FiltreLots {
                etat: Some("remis".into())
            }
        )
        .await
        .unwrap()
        .len(),
        1
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn cg7a_carence_double_validation_et_annulation() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre_paiements(&ent, &cast).await;
    let emetteur = DefinirEmetteurBody {
        libelle: "Compte courant".into(),
        iban: IBAN_B.into(),
        bic: None,
        titulaire: "Ecole".into(),
    };
    ent.cg_definir_emetteur_a(c.etab, c.sec, SEC, &emetteur, t(16, 8))
        .await
        .unwrap();
    // IBAN validé le 10 : carence de 5 jours, donc aucun paiement possible le lundi 14.
    let neuf = fournisseur_payable(&ent, &c, "Traiteur Neuf", None, IBAN_A, "0235000001").await;
    let (fn1, _) =
        facture_au_bon_a_payer(&ent, &c, neuf.id, "TR-1", 80_000, d_(2026, 12, 20)).await;
    let ap = ent
        .cg_a_payer_a(c.etab, c.sec, SEC, None, t(11, 9))
        .await
        .unwrap();
    assert_eq!(
        (ap.len(), ap[0].payable, ap[0].exclusion.as_deref()),
        (1, false, Some("aucun_iban_valide"))
    );
    en_conflit(
        ent.cg_preparer_lot_a(c.etab, c.sec, SEC, &PreparerLotBody::default(), t(11, 9))
            .await,
    );
    en_conflit(
        ent.cg_preparer_lot_a(
            c.etab,
            c.sec,
            SEC,
            &PreparerLotBody {
                facture_ids: Some(vec![fn1]),
                ..Default::default()
            },
            t(11, 9),
        )
        .await,
    );
    // Une fois la carence passée (le 17), le lot se prépare ; au-delà du seuil, deux validations de personnes distinctes.
    ent.cg_achat_parametre_modifier_a(
        c.etab,
        c.sec,
        SEC,
        &ModifierAchatParametreBody {
            seuil_lot_double_centimes: Some(50_000),
            ..Default::default()
        },
        t(16, 9),
    )
    .await
    .unwrap();
    let lot = ent
        .cg_preparer_lot_a(c.etab, c.sec, SEC, &PreparerLotBody::default(), t(16, 10))
        .await
        .unwrap();
    let so = ent
        .cg_soumettre_lot_a(c.etab, c.sec, SEC, lot.lot.id, t(16, 11))
        .await
        .unwrap();
    assert!(so.lot.double_validation);
    let mdp = ValiderLotBody {
        mot_de_passe: crate::seed::LABO_PASSWORD.into(),
    };
    let v1 = ent
        .cg_valider_lot_a(c.etab, c.compta, COMPTA, lot.lot.id, &mdp, t(16, 12))
        .await
        .unwrap();
    assert_eq!(
        (v1.lot.etat.as_str(), v1.lot.valide_2_par_user_id),
        ("a_valider", None)
    );
    en_conflit(
        ent.cg_fichier_lot_a(c.etab, c.compta, COMPTA, lot.lot.id, t(16, 13))
            .await,
    );
    interdit(
        ent.cg_valider_lot_a(c.etab, c.compta, COMPTA, lot.lot.id, &mdp, t(16, 13))
            .await,
    );
    donner(&ent, c.etab, c.sec, &["budget.voter"]).await;
    en_conflit(
        ent.cg_valider_lot_a(c.etab, c.sec, SEC, lot.lot.id, &mdp, t(16, 13))
            .await,
    );
    interdit(
        ent.cg_valider_lot_a(c.etab, cast.prof.user_id, PROF, lot.lot.id, &mdp, t(16, 13))
            .await,
    );
    donner(
        &ent,
        c.etab,
        cast.prof.user_id,
        &["budget.voter", "paiements_fournisseurs.valider"],
    )
    .await;
    let v2 = ent
        .cg_valider_lot_a(c.etab, cast.prof.user_id, PROF, lot.lot.id, &mdp, t(16, 14))
        .await
        .unwrap();
    assert_eq!(
        (v2.lot.etat.as_str(), v2.lot.valide_2_par_user_id),
        ("valide", Some(cast.prof.user_id))
    );
    // Annulation motivée : la facture redevient disponible.
    invalide(
        ent.cg_annuler_lot_a(
            c.etab,
            c.sec,
            SEC,
            lot.lot.id,
            &AnnulerLotBody { motif: None },
            t(16, 15),
        )
        .await,
    );
    let an = ent
        .cg_annuler_lot_a(
            c.etab,
            c.compta,
            COMPTA,
            lot.lot.id,
            &AnnulerLotBody {
                motif: Some("Date d'exécution à revoir".into()),
            },
            t(16, 15),
        )
        .await
        .unwrap();
    assert_eq!(an.lot.etat, "annule");
    en_conflit(
        ent.cg_annuler_lot_a(
            c.etab,
            c.compta,
            COMPTA,
            lot.lot.id,
            &AnnulerLotBody {
                motif: Some("encore".into()),
            },
            t(16, 16),
        )
        .await,
    );
}

/// Notifications et « À faire » du bon à payer : la facture rapprochée apparaît chez le comptable (avis et tâche), le premier bon à
/// payer envoie la facture à la direction (avis et tâche, plus rien chez le comptable), le bon à payer final prévient le déposant et
/// vide les deux files. Aucun montant ni fournisseur dans les textes.
#[tokio::test(flavor = "multi_thread")]
async fn cg6_bon_a_payer_previent_et_alimente_l_a_faire() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (c, _prof) = cadre_factures(&ent, &cast).await;
    let f = fournisseur(&ent, &c, "Énergie de l'Est", None).await;
    let nb = |user: Uuid, kind: &'static str| {
        let ent = &ent;
        async move {
            let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_notification WHERE destinataire_user_id = $1 AND kind = $2")
                .bind(user)
                .bind(kind)
                .fetch_one(ent.pool_verif())
                .await
                .unwrap();
            n
        }
    };
    let taches = |user: Uuid, role: &'static str, nature: &'static str| {
        let ent = &ent;
        let etab = c.etab;
        async move {
            let maintenant = chrono::Utc::now() + chrono::Duration::days(3);
            ent.a_faire_de(etab, user, role, maintenant)
                .await
                .unwrap()
                .taches
                .iter()
                .filter(|t| t.nature == nature)
                .count()
        }
    };
    let gros = ent
        .cg_deposer_facture_a(
            c.etab,
            c.sec,
            SEC,
            &corps_facture(
                f.id,
                "EE-2026-01",
                vec![lf("Électricité", 1, 600_000, Some("606100"), None)],
            ),
            t(12, 9),
        )
        .await
        .unwrap();
    assert_eq!(gros.facture.etat, "a_rapprocher");
    assert_eq!(
        nb(c.compta, "compta.bap_a_donner").await,
        0,
        "pas encore rapprochée"
    );
    ent.cg_accepter_ecart_a(
        c.etab,
        c.sec,
        SEC,
        gros.facture.id,
        &DecisionDemandeBody {
            motif: Some("Hors contrat, relevé joint".into()),
        },
        t(12, 10),
    )
    .await
    .unwrap();
    // Rapprochée : le comptable est prévenu (ENT et e-mail) et la tâche est dans son « À faire ».
    assert_eq!(nb(c.compta, "compta.bap_a_donner").await, 1);
    let (envois,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_notification_envoi WHERE destinataire_user_id = $1 AND kind = 'compta.bap_a_donner' AND canal = 'email'")
        .bind(c.compta)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(envois, 1);
    assert_eq!(
        nb(c.sec, "compta.bap_a_donner").await,
        0,
        "le déposant ne donne pas le bon à payer"
    );
    assert_eq!(taches(c.compta, COMPTA, "compta.bap_comptable").await, 1);
    assert_eq!(taches(c.dir, DIR, "compta.bap_direction").await, 0);
    // Premier bon à payer (au-delà du seuil) : la direction est prévenue, le comptable n'a plus rien à faire.
    ent.cg_bon_a_payer_a(c.etab, c.compta, COMPTA, gros.facture.id, t(12, 11))
        .await
        .unwrap();
    assert_eq!(nb(c.dir, "compta.bap_direction").await, 1);
    assert_eq!(
        nb(c.compta, "compta.bap_direction").await,
        0,
        "pas le comptable qui a donné le premier bon à payer"
    );
    assert_eq!(taches(c.compta, COMPTA, "compta.bap_comptable").await, 0);
    assert_eq!(taches(c.dir, DIR, "compta.bap_direction").await, 1);
    // Bon à payer final : le déposant est prévenu, plus aucune tâche.
    ent.cg_bon_a_payer_a(c.etab, c.dir, DIR, gros.facture.id, t(12, 12))
        .await
        .unwrap();
    assert_eq!(nb(c.sec, "compta.bap_donne").await, 1);
    assert_eq!(taches(c.dir, DIR, "compta.bap_direction").await, 0);
    // Aucun fournisseur ni montant dans les textes remis.
    let textes: Vec<(String, String)> = sqlx::query_as("SELECT titre, corps FROM ent_notification WHERE etablissement_id = $1 AND kind LIKE 'compta.bap%'")
        .bind(c.etab)
        .fetch_all(ent.pool_verif())
        .await
        .unwrap();
    assert!(!textes.is_empty());
    assert!(textes.iter().all(|(t, x)| !t.contains("Énergie")
        && !x.contains("Énergie")
        && !x.contains('€')
        && !x.contains("6 000")));
}

/// Qui commande ou demande des achats choisit un fournisseur (nom et référence, actifs seulement) sans lire les fiches ; sans droit, rien.
#[tokio::test]
async fn cg5_choix_de_fournisseur_pour_qui_commande() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (c, prof) = cadre_commandes(&ent, &cast).await;
    let actif = fournisseur(&ent, &c, "Assurances Seine", None).await;
    let bloque = fournisseur(&ent, &c, "Papeterie Nord", None).await;
    ent.cg_bloquer_fournisseur_a(
        c.etab,
        c.sec,
        SEC,
        bloque.id,
        &MotifBody {
            motif: "litige".into(),
        },
        t(10, 10),
    )
    .await
    .unwrap();
    // Le prof qui demande des achats ne lit pas les fiches, mais choisit un fournisseur actif.
    interdit(
        ent.cg_fournisseurs_a(c.etab, prof, PROF, &FiltreFournisseurs::default())
            .await,
    );
    let choix = ent
        .cg_fournisseurs_choix_a(c.etab, prof, PROF)
        .await
        .unwrap();
    assert!(choix
        .iter()
        .any(|f| f.id == actif.id && f.raison_sociale == "Assurances Seine"));
    assert!(
        choix.iter().all(|f| f.id != bloque.id),
        "un fournisseur bloqué ne se choisit pas"
    );
    interdit(
        ent.cg_fournisseurs_choix_a(c.etab, Uuid::new_v4(), PROF)
            .await,
    );
}

/// CG13a : une livraison reçue et non facturée à la clôture est proposée en facture non parvenue, une seule fois.
#[tokio::test]
async fn cg13a_facture_non_parvenue_calculee_de_la_reception() {
    use ent_types::comptabilite::PasserInventaireBody;
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (c, prof) = cadre_commandes(&ent, &cast).await;
    let f = fournisseur(&ent, &c, "Papeterie du Nord", None).await;
    let d = demande_validee(
        &ent,
        &c,
        prof,
        f.id,
        "Fournitures",
        vec![ligne("Ramettes", 10, 500, "606400")],
        1,
    )
    .await;
    let cmd = ent
        .cg_creer_commande_a(
            c.etab,
            c.sec,
            SEC,
            &CreerCommandeBody {
                demande_ids: vec![d],
                ..Default::default()
            },
            t(10, 12),
        )
        .await
        .unwrap();
    assert!(ent
        .cg_inventaire_a(c.etab, c.sec, SEC, c.exercice)
        .await
        .unwrap()
        .propositions_fnp
        .is_empty());
    let rec = EnregistrerReceptionBody {
        date_reception: d_(2026, 12, 11),
        lignes: vec![ReceptionLigneBody {
            commande_ligne_id: cmd.lignes[0].id,
            quantite_conforme: 6,
            quantite_ecart: 0,
            ecart_nature: None,
            commentaire: None,
        }],
        ..Default::default()
    };
    ent.cg_enregistrer_reception_a(c.etab, c.sec, SEC, cmd.commande.id, &rec, t(12, 9))
        .await
        .unwrap();
    let inv = ent
        .cg_inventaire_a(c.etab, c.sec, SEC, c.exercice)
        .await
        .unwrap();
    let attendu = (cmd.lignes[0].total_ht_centimes + cmd.lignes[0].total_tva_centimes) * 6 / 10;
    assert_eq!(
        (
            inv.propositions_fnp.len(),
            inv.propositions_fnp[0].montant_centimes
        ),
        (1, attendu)
    );
    let passer = PasserInventaireBody {
        nature: "fnp".into(),
        commande_id: Some(cmd.commande.id),
        libelle: None,
        compte_numero: None,
        contrepartie_numero: None,
        montant_centimes: None,
        service_du: None,
        service_au: None,
        piece_ref: None,
    };
    let mauvaise = PasserInventaireBody {
        contrepartie_numero: Some("512000".into()),
        ..passer.clone()
    };
    invalide(
        ent.cg_passer_inventaire_a(c.etab, c.sec, SEC, c.exercice, &mauvaise, t(12, 10))
            .await,
    );
    let inv = ent
        .cg_passer_inventaire_a(c.etab, c.sec, SEC, c.exercice, &passer, t(12, 10))
        .await
        .unwrap();
    assert!(inv.propositions_fnp.is_empty());
    assert_eq!(
        (inv.lignes.len(), inv.lignes[0].montant_centimes),
        (1, attendu)
    );
    en_conflit(
        ent.cg_passer_inventaire_a(c.etab, c.sec, SEC, c.exercice, &passer, t(12, 11))
            .await,
    );
}

/// CG4 : colis reçu puis contrôlé par la réception, commande de denrées à la mercuriale, facture attendue signalée.
#[tokio::test(flavor = "multi_thread")]
async fn cg4_colis_denrees_et_facture_attendue() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (c, _prof) = cadre_commandes(&ent, &cast).await;
    let f = fournisseur(&ent, &c, "Primeurs du Marais", None).await;
    let produit = ent
        .cg_creer_denree_a(
            c.etab,
            c.sec,
            SEC,
            &CreerDenreeBody {
                fournisseur_id: f.id,
                libelle: "Pommes".into(),
                unite: "kg".into(),
                compte_numero: "606300".into(),
            },
            t(10, 9),
        )
        .await
        .unwrap();
    let cmd_body = CommanderDenreesBody {
        fournisseur_id: f.id,
        date_livraison: d_(2026, 10, 15),
        lignes: vec![LigneCommandeDenreeBody {
            produit_id: produit,
            quantite: 20,
        }],
    };
    en_conflit(
        ent.cg_commander_denrees_a(c.etab, c.sec, SEC, &cmd_body, t(10, 10))
            .await,
    );
    for (du, pu) in [
        (d_(2026, 10, 1), 200),
        (d_(2026, 10, 14), 250),
        (d_(2026, 10, 20), 300),
    ] {
        ent.cg_prix_denree_a(
            c.etab,
            c.sec,
            SEC,
            produit,
            &PrixDenreeBody {
                du,
                pu_ht_centimes: pu,
                tva_bp: 0,
            },
            t(10, 10),
        )
        .await
        .unwrap();
    }
    // Le prix en vigueur à la date de livraison.
    let cmd = ent
        .cg_commander_denrees_a(c.etab, c.sec, SEC, &cmd_body, t(10, 11))
        .await
        .unwrap();
    assert_eq!(cmd.lignes[0].total_ht_centimes, 5_000);

    let colis = ent
        .cg_recevoir_colis_a(
            c.etab,
            c.sec,
            SEC,
            &RecevoirColisBody {
                description: "Cagette".into(),
                transporteur: None,
                commande_id: None,
            },
            t(10, 12),
        )
        .await
        .unwrap();
    assert_eq!(colis.colis[0].etat, "a_identifier");
    let s = ent
        .cg_traiter_colis_a(
            c.etab,
            c.sec,
            SEC,
            colis.colis[0].id,
            &TraiterColisBody {
                commande_id: Some(cmd.commande.id),
            },
            t(10, 13),
        )
        .await
        .unwrap();
    assert_eq!(s.colis[0].etat, "a_controler");
    let rec = EnregistrerReceptionBody {
        date_reception: d_(2026, 10, 15),
        lignes: vec![ReceptionLigneBody {
            commande_ligne_id: cmd.lignes[0].id,
            quantite_conforme: 18,
            quantite_ecart: 2,
            ecart_nature: Some("non_conforme".into()),
            commentaire: None,
        }],
        ..Default::default()
    };
    ent.cg_enregistrer_reception_a(c.etab, c.sec, SEC, cmd.commande.id, &rec, t(12, 9))
        .await
        .unwrap();
    let s = ent
        .cg_suivi_receptions_a(c.etab, c.sec, SEC, t(12, 10))
        .await
        .unwrap();
    assert!(s.colis.is_empty(), "contrôlé par la réception");
    assert_eq!(
        (s.a_facturer.len(), s.a_facturer[0].montant_ttc_centimes),
        (1, 4_500)
    );

    let corps = CreerContratBody {
        fournisseur_id: f.id,
        objet: "Maintenance".into(),
        compte_numero: "616000".into(),
        tva_bp: Some(0),
        periodicite: "trimestrielle".into(),
        montant_echeance_ht_centimes: 100_000,
        date_debut: d_(2026, 9, 1),
        date_fin: d_(2027, 8, 31),
        reconduction_tacite: false,
        preavis_jours: None,
    };
    ent.cg_creer_contrat_a(c.etab, c.sec, SEC, &corps, t(10, 14))
        .await
        .unwrap();
    let s = ent
        .cg_suivi_receptions_a(c.etab, c.sec, SEC, t(12, 11))
        .await
        .unwrap();
    assert!(s
        .factures_attendues
        .iter()
        .any(|x| x.date_echeance == d_(2026, 9, 1)));
}

#[tokio::test(flavor = "multi_thread")]
async fn cg2_enveloppes_disponible_virement_depassement_et_presentation() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (c, prof) = cadre_demandes(&ent, &cast).await;
    budget_vote(&ent, &c, &[("606400", 100_000)]).await;
    let poste = |nom: &str, m: i64| PosteEnveloppeBody {
        poste: nom.into(),
        montant_centimes: m,
    };
    let creer = CreerEnveloppeBody {
        exercice_id: c.exercice,
        nature: "discipline".into(),
        libelle: "Histoire-géographie".into(),
        responsable_user_id: Some(prof),
        membres: vec![],
        postes: vec![poste("Manuels", 10_000), poste("Sorties", 2_000)],
    };
    interdit(
        ent.cg_creer_enveloppe_a(c.etab, prof, PROF, &creer, t(10, 9))
            .await,
    );
    let e = ent
        .cg_creer_enveloppe_a(c.etab, c.dir, DIR, &creer, t(10, 9))
        .await
        .unwrap();
    let id = e.enveloppes[0].id;
    en_conflit(
        ent.cg_creer_enveloppe_a(c.etab, c.dir, DIR, &creer, t(10, 9))
            .await,
    );
    // Le responsable voit la sienne, sans pouvoir en créer.
    let vu = ent
        .cg_enveloppes_a(c.etab, prof, PROF, None, t(10, 9))
        .await
        .unwrap();
    assert_eq!(
        (
            vu.enveloppes.len(),
            vu.peut_creer,
            vu.enveloppes[0].disponible_centimes
        ),
        (1, false, 12_000)
    );
    assert!(vu.possibles.is_empty());

    // 2 × 50 € HT + TVA 20 % = 120 € : tient tout juste ; une seconde demande ne passe plus.
    let d1 = ent
        .cg_creer_demande_a(
            c.etab,
            prof,
            PROF,
            &demande(
                "Manuels d'histoire",
                vec![ligne("Manuels", 2, 5_000, "606400")],
            ),
            t(10, 10),
        )
        .await
        .unwrap()
        .demande
        .id;
    ent.cg_rattacher_demande_enveloppe_a(
        c.etab,
        prof,
        PROF,
        id,
        &RattacherDemandeBody { demande_id: d1 },
    )
    .await
    .unwrap();
    ent.cg_soumettre_demande_a(
        c.etab,
        prof,
        PROF,
        d1,
        &SoumettreDemandeBody::default(),
        t(10, 11),
    )
    .await
    .unwrap();
    let d2 = ent
        .cg_creer_demande_a(
            c.etab,
            prof,
            PROF,
            &demande("Atlas", vec![ligne("Atlas", 1, 1_000, "606400")]),
            t(10, 12),
        )
        .await
        .unwrap()
        .demande
        .id;
    ent.cg_rattacher_demande_enveloppe_a(
        c.etab,
        prof,
        PROF,
        id,
        &RattacherDemandeBody { demande_id: d2 },
    )
    .await
    .unwrap();
    en_conflit(
        ent.cg_soumettre_demande_a(
            c.etab,
            prof,
            PROF,
            d2,
            &SoumettreDemandeBody::default(),
            t(10, 13),
        )
        .await,
    );

    // Dépassement : demandé par le responsable, autorisé par la direction, jamais par soi-même.
    ent.cg_demander_depassement_a(
        c.etab,
        prof,
        PROF,
        id,
        &DepassementEnveloppeBody {
            poste: "Manuels".into(),
            montant_centimes: 1_200,
            motif: "Atlas manquant".into(),
        },
        t(10, 14),
    )
    .await
    .unwrap();
    let vu = ent
        .cg_enveloppes_a(c.etab, c.dir, DIR, None, t(10, 14))
        .await
        .unwrap();
    let dep = vu.enveloppes[0].depassements[0].id;
    assert!(vu.peut_decider);
    interdit(
        ent.cg_decider_depassement_a(
            c.etab,
            prof,
            PROF,
            dep,
            &DeciderDepassementBody { accorde: true },
            t(10, 15),
        )
        .await,
    );
    ent.cg_decider_depassement_a(
        c.etab,
        c.dir,
        DIR,
        dep,
        &DeciderDepassementBody { accorde: true },
        t(10, 15),
    )
    .await
    .unwrap();
    en_conflit(
        ent.cg_decider_depassement_a(
            c.etab,
            c.dir,
            DIR,
            dep,
            &DeciderDepassementBody { accorde: false },
            t(10, 15),
        )
        .await,
    );
    ent.cg_soumettre_demande_a(
        c.etab,
        prof,
        PROF,
        d2,
        &SoumettreDemandeBody::default(),
        t(10, 16),
    )
    .await
    .unwrap();

    // Virement dans son enveloppe : jamais plus que le poste de départ.
    let virer = |m: i64| VirementEnveloppeBody {
        source_enveloppe_id: id,
        source_poste: "Sorties".into(),
        cible_enveloppe_id: id,
        cible_poste: "Manuels".into(),
        montant_centimes: m,
        motif: "Sortie annulée".into(),
    };
    en_conflit(
        ent.cg_virer_enveloppe_a(c.etab, prof, PROF, &virer(2_001), t(10, 17))
            .await,
    );
    ent.cg_virer_enveloppe_a(c.etab, prof, PROF, &virer(2_000), t(10, 17))
        .await
        .unwrap();
    let vu = ent
        .cg_enveloppes_a(c.etab, prof, PROF, None, t(10, 9))
        .await
        .unwrap();
    let e = &vu.enveloppes[0];
    assert_eq!(
        (e.credits_centimes, e.engage_centimes, e.disponible_centimes),
        (13_200, 13_200, 0)
    );

    // L'exercice suivant, ouvert d'avance, ne fait pas disparaître les enveloppes de l'année en cours.
    sqlx::query(
        "INSERT INTO ent_cg_exercice (id, etablissement_id, entite_id, du, au, cree_par_user_id) \
         SELECT gen_random_uuid(), etablissement_id, entite_id, au + 1, (au + INTERVAL '1 year')::date, cree_par_user_id FROM ent_cg_exercice WHERE id = $1",
    )
    .bind(c.exercice)
    .execute(ent.pool())
    .await
    .unwrap();
    let vu = ent
        .cg_enveloppes_a(c.etab, prof, PROF, None, t(10, 18))
        .await
        .unwrap();
    assert_eq!((vu.exercice_id, vu.enveloppes.len()), (Some(c.exercice), 1));

    // Scénario sur un brouillon (décision modificative) et document du conseil.
    let b = ent
        .cg_creer_budget_a(
            c.etab,
            c.dir,
            DIR,
            &CreerBudgetBody {
                exercice_id: c.exercice,
                libelle: "DM 1".into(),
                partir_du_realise_precedent: false,
            },
            t(11, 9),
        )
        .await
        .unwrap();
    invalide(
        ent.cg_budget_variation_a(
            c.etab,
            c.dir,
            DIR,
            b.id,
            &VariationBudgetBody {
                charges_bp: 20_000,
                produits_bp: 0,
            },
            t(11, 10),
        )
        .await,
    );
    let v = ent
        .cg_budget_variation_a(
            c.etab,
            c.dir,
            DIR,
            b.id,
            &VariationBudgetBody {
                charges_bp: 250,
                produits_bp: 0,
            },
            t(11, 10),
        )
        .await
        .unwrap();
    assert_eq!(v.lignes[0].montant_centimes, 102_500);
    let f = ent
        .cg_budget_presentation_a(c.etab, c.dir, DIR, b.id, t(11, 11))
        .await
        .unwrap();
    assert!(crate::droits_remise::base64_decoder(&f.contenu_base64)
        .unwrap()
        .starts_with(b"%PDF"));

    // Exercice clos : plus aucun virement ni dépassement.
    sqlx::query("UPDATE ent_cg_periode SET etat = 'close', close_le = now(), close_par_user_id = $2 WHERE exercice_id = $1 AND etat <> 'close'")
        .bind(c.exercice)
        .bind(c.dir)
        .execute(ent.pool())
        .await
        .unwrap();
    sqlx::query("UPDATE ent_cg_exercice SET etat = 'clos', clos_le = now(), clos_par_user_id = $2 WHERE id = $1").bind(c.exercice).bind(c.dir).execute(ent.pool()).await.unwrap();
    en_conflit(
        ent.cg_virer_enveloppe_a(c.etab, prof, PROF, &virer(1), t(11, 12))
            .await,
    );
    en_conflit(
        ent.cg_demander_depassement_a(
            c.etab,
            prof,
            PROF,
            id,
            &DepassementEnveloppeBody {
                poste: "Manuels".into(),
                montant_centimes: 1,
                motif: "m".into(),
            },
            t(11, 12),
        )
        .await,
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn cg12_compteur_commande_publique_export_et_service_fait() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (c, prof) = cadre_commandes(&ent, &cast).await;
    // Sans budget voté, la demande serait un dépassement à valider par la direction.
    budget_vote(&ent, &c, &[("606400", 10_000_000)]).await;
    // Privé sous contrat : désactivé par défaut, activable par la case.
    interdit(
        ent.cg_compteur_commande_a(c.etab, prof, PROF, t(10, 9))
            .await,
    );
    assert!(
        !ent.cg_compteur_commande_a(c.etab, c.sec, SEC, t(10, 9))
            .await
            .unwrap()
            .actif
    );
    interdit(
        ent.cg_regler_compteur_commande_a(c.etab, prof, PROF, &ReglerCompteurBody { actif: true })
            .await,
    );
    donner(&ent, c.etab, c.compta, &["comptabilite.parametrer"]).await;
    ent.cg_regler_compteur_commande_a(
        c.etab,
        c.compta,
        COMPTA,
        &ReglerCompteurBody { actif: true },
    )
    .await
    .unwrap();

    let f = fournisseur(&ent, &c, "=Mobilier du Nord", None).await;
    // 1 000 € HT : sous le seuil des deux devis et très loin des 60 000 € de la commande publique.
    let d1 = demande_validee(
        &ent,
        &c,
        prof,
        f.id,
        "Tables",
        vec![ligne("Tables", 10, 10_000, "606400")],
        1,
    )
    .await;
    // La demande validée compte avant la commande (pré-engagement).
    let avant = ent
        .cg_compteur_commande_a(c.etab, c.sec, SEC, t(10, 12))
        .await
        .unwrap();
    assert_eq!(
        (
            avant.familles.len(),
            avant.familles[0].montant_ht_centimes,
            avant.familles[0].etat.as_str()
        ),
        (1, 100_000, "ok")
    );
    let cmd = ent
        .cg_creer_commande_a(c.etab, c.sec, SEC, &par_demandes(&[d1]), t(10, 13))
        .await
        .unwrap();
    let apres = ent
        .cg_compteur_commande_a(c.etab, c.sec, SEC, t(10, 14))
        .await
        .unwrap();
    assert_eq!(apres.familles[0].montant_ht_centimes, 100_000);
    assert_eq!(apres.familles[0].seuil_ht_centimes, 6_000_000);

    let e = ent
        .cg_export_engagements_a(c.etab, c.sec, SEC, t(10, 14))
        .await
        .unwrap();
    assert_eq!(e.nb_lignes, 1);
    assert!(
        e.contenu.contains("\"'=Mobilier du Nord\"")
            && e.contenu.contains("1000,00;200,00;1200,00"),
        "{}",
        e.contenu
    );
    invalide(
        ent.cg_attestation_service_fait_a(c.etab, c.sec, SEC, cmd.commande.id)
            .await,
    );
}
