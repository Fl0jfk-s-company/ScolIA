//! Passe de sécurité du 25 décembre 2026, argent : crédit d'un règlement annulé, repas au réel, seuil des gestes.
//! Contre PostgreSQL (feature `labo`).

use super::*;
use crate::tests_finances_f2::{
    compte_du_foyer, document_de, foyer, lien_non_payeur, piece_accord,
};
use chrono::NaiveDate;
use ent_auth::Role;
use ent_types::finances::*;
use ent_types::finances_auto::*;
use ent_types::finances_comptes::*;
use ent_types::paiements_reglement::{AnnulerReglementBody, EncaisserBody};
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    Some(
        crate::tests_rls_stricte::labo_selon_mode(&url, |e| {
            e.install_mail_dry_run();
        })
        .await,
    )
}

fn d(a: i32, m: u32, j: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(a, m, j).unwrap()
}

async fn eleve(ent: &PgEnt, etab: Uuid, prenom: &str) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, regime, date_naissance)
         VALUES ($1, $2, 'Passe', $3, 'actif', 'externe', '2015-01-01')",
    )
    .bind(id)
    .bind(etab)
    .bind(prenom)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    id
}

async fn article(ent: &PgEnt, c: &LaboCast, code: &str, categorie: &str) -> Uuid {
    ent.enregistrer_article_for_actor(
        c.etablissement_id,
        c.compta.user_id,
        Role::Compta.as_str(),
        None,
        &ArticleBody {
            code: code.into(),
            libelle: format!("Article {code}"),
            categorie: categorie.into(),
            compte_produit: Some("706200".into()),
            actif: None,
        },
    )
    .await
    .unwrap()
    .id
}

#[tokio::test]
async fn le_trop_percu_d_un_reglement_annule_n_est_plus_deductible() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, u, r) = (c.etablissement_id, c.compta.user_id, Role::Compta.as_str());
    let f = foyer(&ent, etab, "Foyer annulé").await;
    let reglement = ent
        .encaisser_for_actor(
            etab,
            u,
            r,
            &EncaisserBody {
                foyer_id: f,
                moyen: "cheque".into(),
                montant_centimes: 5_000,
                recu_le: None,
                reference: None,
                payeur_libelle: None,
                imputations: None,
                cle_idempotence: None,
            },
        )
        .await
        .unwrap()
        .reglement_id;
    let facture = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_fac_facture (id, etablissement_id, foyer_id, numero, libelle, statut, total_centimes, emise_at)
         VALUES ($1, $2, $3, $4, 'Pièce de test', 'emise', 7000, now())",
    )
    .bind(facture)
    .bind(etab)
    .bind(f)
    .bind(format!("T{}", &facture.simple().to_string()[..10]))
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let propose = ent.credits_deductibles_for_actor(etab, u, r).await.unwrap();
    assert!(
        propose.iter().any(|x| x.piece_id == reglement),
        "{propose:?}"
    );
    ent.annuler_reglement_for_actor(
        etab,
        u,
        r,
        reglement,
        &AnnulerReglementBody {
            nature: "erreur_saisie".into(),
            motif: "saisi deux fois".into(),
        },
    )
    .await
    .unwrap();
    let apres = ent.credits_deductibles_for_actor(etab, u, r).await.unwrap();
    assert!(!apres.iter().any(|x| x.piece_id == reglement), "{apres:?}");
    let mut tx = ent.fin_tx(etab).await.unwrap();
    let direct = crate::finances_sepa::imputer_credit_tx(
        &mut tx,
        etab,
        facture,
        "reglement",
        reglement,
        1_000,
        u,
    )
    .await;
    assert!(direct.is_err(), "{direct:?}");
}

#[tokio::test]
async fn les_repas_vont_au_seul_payeur_de_rang_1_et_une_seule_fois() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, u, r) = (c.etablissement_id, c.compta.user_id, Role::Compta.as_str());
    let (su, sr) = (c.administratif.user_id, Role::Administratif.as_str());
    crate::tests_finances_f3::etablissement_anterieur(&ent, etab).await;
    // Les repas sont forcément passés : l'année en cours.
    const AN: &str = "2026-2027";
    let repas = article(&ent, &c, "REPAS", "restauration").await;
    let autre = article(&ent, &c, "REPAS2", "restauration").await;
    let forfait = article(&ent, &c, "DP", "restauration").await;
    for (a, montant) in [(repas, 450), (autre, 500), (forfait, 90_000)] {
        if a != forfait {
            sqlx::query("UPDATE ent_fin_article SET unite = 'repas' WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(a)
                .execute(ent.pool_verif())
                .await
                .unwrap();
        }
        ent.creer_tarif_for_actor(
            etab,
            u,
            r,
            &TarifBody {
                annee_scolaire: AN.into(),
                article_id: a,
                niveau: None,
                regime: None,
                qf_min_centimes: None,
                qf_max_centimes: None,
                montant_annuel_centimes: montant,
            },
        )
        .await
        .unwrap();
    }
    let (fa, fb) = (
        foyer(&ent, etab, "Foyer A").await,
        foyer(&ent, etab, "Foyer B").await,
    );
    let (ca, cb) = (
        compte_du_foyer(&ent, etab, fa).await,
        compte_du_foyer(&ent, etab, fb).await,
    );
    let organisme = ent
        .creer_compte_organisme_for_actor(
            etab,
            u,
            r,
            &CreerCompteOrganismeBody {
                libelle: "Employeur SA".into(),
                siret: None,
                reference_client: None,
                organisme_public: false,
                chorus_pro: false,
            },
        )
        .await
        .unwrap()
        .id;
    let (suivi, pris_en_charge, change) = (
        eleve(&ent, etab, "Suivant").await,
        eleve(&ent, etab, "Organisme").await,
        eleve(&ent, etab, "Change").await,
    );
    for e in [suivi, pris_en_charge, change] {
        lien_non_payeur(&ent, etab, e, fa).await;
        lien_non_payeur(&ent, etab, e, fb).await;
    }
    let doc = document_de(&ent, etab, suivi).await;
    ent.designer_payeurs_for_actor(
        etab,
        su,
        sr,
        suivi,
        &DesignerPayeursBody {
            categorie: "restauration".into(),
            parts: vec![
                PartBody {
                    compte_id: ca,
                    part_bps: 10_000,
                    rang: Some(1),
                },
                PartBody {
                    compte_id: cb,
                    part_bps: 10_000,
                    rang: Some(2),
                },
            ],
            date_effet: d(2026, 9, 1),
            piece: Some(PieceBody {
                nature: "convention_homologuee".into(),
                reference: "Convention".into(),
                document_id: Some(doc),
            }),
            motif: None,
        },
    )
    .await
    .unwrap();
    // Un organisme ne se désigne que pour un élève qu'il prend en charge.
    ent.creer_prise_en_charge_for_actor(
        etab,
        u,
        r,
        &PriseEnChargeBody {
            compte_id: organisme,
            eleve_id: pris_en_charge,
            reference: "PEC".into(),
            du: d(2026, 9, 1),
            au: d(2027, 6, 30),
            categories: vec!["restauration".into()],
            plafond_centimes: Some(90_000),
        },
    )
    .await
    .unwrap();
    piece_accord(
        &ent,
        &c,
        pris_en_charge,
        "restauration",
        vec![(organisme, 10_000)],
        d(2026, 9, 1),
    )
    .await;
    piece_accord(
        &ent,
        &c,
        change,
        "restauration",
        vec![(ca, 10_000)],
        d(2026, 9, 1),
    )
    .await;
    piece_accord(
        &ent,
        &c,
        change,
        "restauration",
        vec![(cb, 10_000)],
        d(2026, 10, 6),
    )
    .await;
    let midi = ent
        .list_repas_activites(etab)
        .await
        .unwrap()
        .into_iter()
        .next()
        .expect("un service")
        .id;
    for e in [suivi, pris_en_charge, change] {
        sqlx::query(
            "INSERT INTO ent_repas_passage (id, etablissement_id, eleve_id, activite_id, jour, badge_empreinte, source)
             VALUES (gen_random_uuid(), $1, $2, $3, '2026-10-05', 'h1:' || encode(sha256($4::text::bytea), 'hex'), 'manuel')",
        )
        .bind(etab)
        .bind(e)
        .bind(midi)
        .bind(e)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    }
    let mut b = RepasPeriodeBody {
        annee_scolaire: AN.into(),
        article_id: repas,
        du: d(2026, 10, 1),
        au: d(2026, 10, 31),
        exclus: Vec::new(),
        apercu: false,
    };
    let fait = ent.repas_periode_for_actor(etab, u, r, &b).await.unwrap();
    assert_eq!(
        (fait.total_centimes, fait.posees),
        (450, 1),
        "rang 1 seul : {fait:?}"
    );
    let motif = |e: Uuid| {
        fait.lignes
            .iter()
            .find(|l| l.eleve_id == e)
            .unwrap()
            .ecarte
            .clone()
            .unwrap_or_default()
    };
    assert!(
        motif(pris_en_charge).starts_with("Payeur organisme"),
        "{fait:?}"
    );
    assert!(motif(change).starts_with("Le payeur change"), "{fait:?}");
    // Un second article « repas » ne refacture pas le même passage.
    b.article_id = autre;
    b.apercu = true;
    let second = ent.repas_periode_for_actor(etab, u, r, &b).await.unwrap();
    let ligne = second.lignes.iter().find(|l| l.eleve_id == suivi).unwrap();
    assert!(
        ligne
            .ecarte
            .as_deref()
            .is_some_and(|m| m.starts_with("Repas déjà facturés")),
        "{second:?}"
    );
}

#[tokio::test]
async fn le_seuil_des_gestes_ne_se_contourne_pas() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, u, r) = (c.etablissement_id, c.compta.user_id, Role::Compta.as_str());
    crate::tests_finances_f3::etablissement_anterieur(&ent, etab).await;
    // Relever le seuil est réservé à qui valide ; le reste des réglages ne change pas de main.
    let mut reglages = ent
        .reglages_facturation_auto_for_actor(etab, u, r)
        .await
        .unwrap();
    ent.modifier_reglages_facturation_auto_for_actor(etab, u, r, &reglages)
        .await
        .unwrap();
    reglages.exception_seuil_direction_centimes = 9_000_000;
    let refus = ent
        .modifier_reglages_facturation_auto_for_actor(etab, u, r, &reglages)
        .await;
    assert!(matches!(refus, Err(EntDbError::Forbidden)), "{refus:?}");
    ent.modifier_reglages_facturation_auto_for_actor(
        etab,
        c.direction.user_id,
        Role::Direction.as_str(),
        &reglages,
    )
    .await
    .unwrap();
    reglages.exception_seuil_direction_centimes = 15_000;
    ent.modifier_reglages_facturation_auto_for_actor(
        etab,
        c.direction.user_id,
        Role::Direction.as_str(),
        &reglages,
    )
    .await
    .unwrap();

    // Début d'année : seuls 10 € sont facturés ; 100 % sur la scolarité ne pèse pas 10 €.
    let article = article(&ent, &c, "SCOL", "scolarite").await;
    let f = foyer(&ent, etab, "Foyer taux").await;
    let compte = compte_du_foyer(&ent, etab, f).await;
    let e = eleve(&ent, etab, "Taux").await;
    lien_non_payeur(&ent, etab, e, f).await;
    piece_accord(
        &ent,
        &c,
        e,
        "scolarite",
        vec![(compte, 10_000)],
        d(2030, 9, 1),
    )
    .await;
    ent.facturer_consommation_for_actor(
        etab,
        u,
        r,
        &ConsommationBody {
            source: "passe-taux".into(),
            eleve_id: e,
            article_id: article,
            libelle: "Frais".into(),
            quantite: 1,
            montant_unitaire_centimes: 1_000,
            periode_debut: Some(d(2030, 10, 1)),
            periode_fin: Some(d(2030, 10, 1)),
        },
    )
    .await
    .unwrap();
    let geste = ent
        .creer_exception_for_actor(
            etab,
            u,
            r,
            &ExceptionBody {
                annee_scolaire: "2030-2031".into(),
                eleve_id: Some(e),
                foyer_id: None,
                categorie: "scolarite".into(),
                montant_centimes: None,
                taux_bps: Some(10_000),
                du: None,
                au: None,
                motif: "Geste commercial".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(geste.statut, "a_valider");
}

/// Une réduction du catalogue suit le même seuil qu'un geste : au-delà, ou si elle ne se mesure pas, la direction accorde.
#[tokio::test]
async fn une_reduction_du_catalogue_au_dela_du_seuil_demande_la_direction() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, u, r) = (c.etablissement_id, c.compta.user_id, Role::Compta.as_str());
    let (du, dr) = (c.direction.user_id, Role::Direction.as_str());
    const AN30: &str = "2030-2031";
    crate::tests_finances_f3::etablissement_anterieur(&ent, etab).await;
    let corps = |code: &str, nature: &str, taux: i32| ReductionBody {
        montant_centimes: None,
        annee_scolaire: AN30.into(),
        code: code.into(),
        libelle: format!("Réduction {code}"),
        nature: nature.into(),
        rang_min: (nature == "fratrie").then_some(2),
        taux_bps: taux,
        categories: vec!["scolarite".into()],
    };
    let fratrie = corps("FRAT", "fratrie", 1_000);
    assert!(matches!(
        ent.creer_reduction_for_actor(etab, u, r, &fratrie).await,
        Err(EntDbError::Forbidden)
    ));
    ent.creer_reduction_for_actor(etab, du, dr, &fratrie)
        .await
        .unwrap();
    let totale = ent
        .creer_reduction_for_actor(etab, u, r, &corps("TOUT", "autre", 10_000))
        .await
        .unwrap()
        .id;
    let petite = ent
        .creer_reduction_for_actor(etab, u, r, &corps("PEU", "autre", 100))
        .await
        .unwrap()
        .id;

    let e = eleve(&ent, etab, "Reduit").await;
    let f = foyer(&ent, etab, "Foyer réduit").await;
    let compte = compte_du_foyer(&ent, etab, f).await;
    lien_non_payeur(&ent, etab, e, f).await;
    piece_accord(
        &ent,
        &c,
        e,
        "scolarite",
        vec![(compte, 10_000)],
        d(2030, 9, 1),
    )
    .await;
    let scol = article(&ent, &c, "SCOLR", "scolarite").await;
    ent.creer_tarif_for_actor(
        etab,
        u,
        r,
        &TarifBody {
            annee_scolaire: AN30.into(),
            article_id: scol,
            niveau: None,
            regime: None,
            qf_min_centimes: None,
            qf_max_centimes: None,
            montant_annuel_centimes: 100_000,
        },
    )
    .await
    .unwrap();
    // 100 % de 1 000 € : refusé et rien n'est posé ; 1 % : sous les 150 € du seuil de départ.
    let refus = ent
        .accorder_reduction_for_actor(etab, u, r, totale, e, None, None)
        .await;
    assert!(
        matches!(refus, Err(EntDbError::ConflitDossier(_))),
        "{refus:?}"
    );
    ent.accorder_reduction_for_actor(etab, u, r, petite, e, None, None)
        .await
        .unwrap();
    let posees = |l: Vec<ReductionDto>| {
        l.into_iter()
            .filter(|x| x.eleves.contains(&e))
            .map(|x| x.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        posees(
            ent.reductions_for_actor(etab, u, r, Some(AN30.into()))
                .await
                .unwrap()
        ),
        vec![petite]
    );
    ent.accorder_reduction_for_actor(etab, du, dr, totale, e, None, None)
        .await
        .unwrap();
    assert_eq!(
        posees(
            ent.reductions_for_actor(etab, u, r, Some(AN30.into()))
                .await
                .unwrap()
        )
        .len(),
        2
    );
}

/// Saisie à l'écran : une consommation identique déjà facturée (autre clé de source) demande confirmation ; la liste dit ce qui
/// existe ; la même clé rejouée ne double rien ; les sources automatiques (voie sans contrôle) ne sont pas arrêtées.
#[tokio::test]
async fn une_consommation_saisie_deux_fois_demande_confirmation() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, u, r) = (c.etablissement_id, c.compta.user_id, Role::Compta.as_str());
    crate::tests_finances_f3::etablissement_anterieur(&ent, etab).await;
    let article = article(&ent, &c, "DBL", "scolarite").await;
    let f = foyer(&ent, etab, "Foyer doublon").await;
    let compte = compte_du_foyer(&ent, etab, f).await;
    let e = eleve(&ent, etab, "Doublon").await;
    lien_non_payeur(&ent, etab, e, f).await;
    piece_accord(
        &ent,
        &c,
        e,
        "scolarite",
        vec![(compte, 10_000)],
        d(2030, 9, 1),
    )
    .await;
    let corps = |source: &str| ConsommationBody {
        source: source.into(),
        eleve_id: e,
        article_id: article,
        libelle: "Sortie piscine".into(),
        quantite: 1,
        montant_unitaire_centimes: 900,
        periode_debut: Some(d(2030, 10, 1)),
        periode_fin: Some(d(2030, 10, 1)),
    };
    // Rien avant ; première saisie acceptée.
    assert!(ent
        .consommations_eleve_for_actor(etab, u, r, e)
        .await
        .unwrap()
        .is_empty());
    let premiere = ent
        .facturer_consommation_controlee_for_actor(etab, u, r, &corps("manuel:a"), false)
        .await
        .unwrap();
    assert_eq!(premiere.lignes_creees, 1);
    // Même clé rejouée (double envoi du même formulaire) : rien de plus, sans demander confirmation.
    let rejeu = ent
        .facturer_consommation_controlee_for_actor(etab, u, r, &corps("manuel:a"), false)
        .await
        .unwrap();
    assert_eq!((rejeu.lignes_creees, rejeu.lignes_deja_presentes), (0, 1));
    // Autre clé, même consommation : doublon probable, refusé tant qu'on ne confirme pas.
    let doublon = ent
        .facturer_consommation_controlee_for_actor(etab, u, r, &corps("manuel:b"), false)
        .await;
    assert!(
        matches!(&doublon, Err(EntDbError::ConflitDossier(m)) if m.contains("doublon probable")),
        "{doublon:?}"
    );
    let liste = ent
        .consommations_eleve_for_actor(etab, u, r, e)
        .await
        .unwrap();
    assert_eq!(liste.len(), 1, "le doublon refusé n'a rien écrit");
    assert_eq!(
        (liste[0].libelle.as_str(), liste[0].total_centimes),
        ("Sortie piscine", 900)
    );
    // Confirmée : facturée de nouveau.
    assert_eq!(
        ent.facturer_consommation_controlee_for_actor(etab, u, r, &corps("manuel:b"), true)
            .await
            .unwrap()
            .lignes_creees,
        1
    );
    assert_eq!(
        ent.consommations_eleve_for_actor(etab, u, r, e)
            .await
            .unwrap()
            .len(),
        2
    );
    // Une autre consommation (montant différent) n'est pas un doublon ; la source automatique n'est jamais arrêtée.
    let mut autre = corps("manuel:c");
    autre.montant_unitaire_centimes = 450;
    assert_eq!(
        ent.facturer_consommation_controlee_for_actor(etab, u, r, &autre, false)
            .await
            .unwrap()
            .lignes_creees,
        1
    );
    assert_eq!(
        ent.facturer_consommation_for_actor(etab, u, r, &corps("auto:d"))
            .await
            .unwrap()
            .lignes_creees,
        1
    );
    // Droits : la liste suit la saisie.
    assert!(matches!(
        ent.consommations_eleve_for_actor(
            etab,
            c.administratif.user_id,
            Role::Administratif.as_str(),
            e
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
}

/// F16 : l'aperçu d'une sortie ne touche à rien, propose un avoir pour les mois postérieurs et suit les droits.
#[tokio::test]
async fn l_apercu_de_sortie_ne_change_rien_et_suit_les_droits() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, u, r) = (c.etablissement_id, c.compta.user_id, Role::Compta.as_str());
    crate::tests_finances_f3::etablissement_anterieur(&ent, etab).await;
    let article = article(&ent, &c, "SRT", "scolarite").await;
    let f = foyer(&ent, etab, "Foyer sortie").await;
    let compte = compte_du_foyer(&ent, etab, f).await;
    let e = eleve(&ent, etab, "Sortie").await;
    lien_non_payeur(&ent, etab, e, f).await;
    piece_accord(
        &ent,
        &c,
        e,
        "scolarite",
        vec![(compte, 10_000)],
        d(2030, 9, 1),
    )
    .await;
    ent.facturer_consommation_for_actor(
        etab,
        u,
        r,
        &ConsommationBody {
            source: "sortie-apercu".into(),
            eleve_id: e,
            article_id: article,
            libelle: "Demi-pension annuelle".into(),
            quantite: 1,
            montant_unitaire_centimes: 100_000,
            periode_debut: Some(d(2030, 9, 1)),
            periode_fin: Some(d(2031, 6, 30)),
        },
    )
    .await
    .unwrap();
    let apercu = ent
        .apercu_sortie_for_actor(etab, u, r, e, d(2031, 1, 15))
        .await
        .unwrap();
    assert_eq!(apercu.avoirs.len(), 1, "{apercu:?}");
    assert!(
        apercu.total_credit_centimes > 0 && apercu.total_credit_centimes < 100_000,
        "{apercu:?}"
    );
    // Rien d'écrit : l'aperçu se répète à l'identique, et la sortie n'est pas enregistrée.
    assert_eq!(
        ent.apercu_sortie_for_actor(etab, u, r, e, d(2031, 1, 15))
            .await
            .unwrap(),
        apercu
    );
    // Partir en fin d'année ne rend rien.
    assert!(ent
        .apercu_sortie_for_actor(etab, u, r, e, d(2031, 6, 30))
        .await
        .unwrap()
        .avoirs
        .is_empty());
    // Droits : un professeur ne lit ni la facturation ni ne gère les élèves ; un élève inconnu est introuvable.
    let refus = ent
        .apercu_sortie_for_actor(etab, c.prof.user_id, "prof", e, d(2031, 1, 15))
        .await;
    assert!(matches!(refus, Err(EntDbError::Forbidden)), "{refus:?}");
    let inconnu = ent
        .apercu_sortie_for_actor(etab, u, r, Uuid::new_v4(), d(2031, 1, 15))
        .await;
    assert!(inconnu.is_err());
}

/// F16 : l'arrêt des prélèvements au départ n'annule que les « prévus » à partir de la date, jamais un prélèvement déjà remis.
#[tokio::test]
async fn l_arret_des_prelevements_au_depart_ne_touche_pas_ce_qui_est_remis() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, u, r) = (c.etablissement_id, c.compta.user_id, Role::Compta.as_str());
    crate::tests_finances_f3::etablissement_anterieur(&ent, etab).await;
    let article = article(&ent, &c, "ARR", "scolarite").await;
    let f = foyer(&ent, etab, "Foyer arret").await;
    let compte = compte_du_foyer(&ent, etab, f).await;
    let e = eleve(&ent, etab, "Arret").await;
    lien_non_payeur(&ent, etab, e, f).await;
    piece_accord(
        &ent,
        &c,
        e,
        "scolarite",
        vec![(compte, 10_000)],
        d(2030, 9, 1),
    )
    .await;
    ent.facturer_consommation_for_actor(
        etab,
        u,
        r,
        &ConsommationBody {
            source: "sortie-arret".into(),
            eleve_id: e,
            article_id: article,
            libelle: "Demi-pension".into(),
            quantite: 1,
            montant_unitaire_centimes: 30_000,
            periode_debut: Some(d(2030, 9, 1)),
            periode_fin: Some(d(2031, 6, 30)),
        },
    )
    .await
    .unwrap();
    let (facture,): (Uuid,) = sqlx::query_as("SELECT facture_id FROM ent_fac_ligne WHERE etablissement_id = $1 AND eleve_id = $2 LIMIT 1")
        .bind(etab)
        .bind(e)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let mandat = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_fac_sepa_mandat (id, etablissement_id, foyer_id, rum, iban, titulaire, statut, signe_at)
         VALUES ($1, $2, $3, $4, 'FR7630006000011234567890189', 'Titulaire', 'actif', now())",
    )
    .bind(mandat)
    .bind(etab)
    .bind(f)
    .bind(format!("ARRET-{}", mandat.simple()))
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let mut ids = Vec::new();
    for (statut, jour) in [
        ("prevu", d(2031, 2, 5)),
        ("prevu", d(2031, 3, 5)),
        ("exporte", d(2031, 2, 5)),
        ("prevu", d(2030, 12, 5)),
    ] {
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_fac_sepa_prelevement (id, etablissement_id, mandat_id, facture_id, foyer_id, montant_centimes, date_execution, end_to_end_id, statut) VALUES ($1,$2,$3,$4,$5,3000,$6,$7,$8)")
            .bind(id)
            .bind(etab)
            .bind(mandat)
            .bind(facture)
            .bind(f)
            .bind(jour)
            .bind(format!("AR-{}", &id.simple().to_string()[..16]))
            .bind(statut)
            .execute(ent.pool_verif())
            .await
            .unwrap();
        ids.push(id);
    }
    let depart = d(2031, 1, 15);
    let apercu = ent
        .apercu_sortie_for_actor(etab, u, r, e, depart)
        .await
        .unwrap();
    assert_eq!(
        (
            apercu.prelevements_a_venir,
            apercu.prelevements_a_venir_centimes,
            apercu.prelevements_remis
        ),
        (2, 6_000, 1),
        "{apercu:?}"
    );
    // Un professeur ne confirme rien.
    assert!(matches!(
        ent.arreter_prelevements_depart_for_actor(etab, c.prof.user_id, "prof", e, depart)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let arret = ent
        .arreter_prelevements_depart_for_actor(etab, u, r, e, depart)
        .await
        .unwrap();
    assert_eq!(
        (arret.annules, arret.montant_centimes, arret.remis),
        (2, 6_000, 1),
        "{arret:?}"
    );
    let statuts: Vec<String> = sqlx::query_scalar("SELECT statut FROM ent_fac_sepa_prelevement WHERE id = ANY($1) ORDER BY array_position($1, id)")
        .bind(&ids)
        .fetch_all(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(
        statuts,
        ["annule", "annule", "exporte", "prevu"],
        "avant la date et déjà remis : inchangés"
    );
    // L'arrêt tient sur les échéances postérieures au départ, pas sur les précédentes, jusqu'à ce qu'il soit levé.
    let arretee = |jour| {
        let ent = &ent;
        async move {
            sqlx::query_scalar::<_, bool>("SELECT public.ent_fin_echeance_arretee($1, $2, $3)")
                .bind(etab)
                .bind(facture)
                .bind(jour)
                .fetch_one(ent.pool_verif())
                .await
                .unwrap()
        }
    };
    let (emise, posterieure): (bool, bool) = sqlx::query_as(
        "SELECT f.statut = 'emise', EXISTS (SELECT 1 FROM ent_fac_echeance e WHERE e.facture_id = f.id AND e.date_echeance >= $2)
           FROM ent_fac_facture f WHERE f.id = $1",
    )
    .bind(facture)
    .bind(depart)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(arretee(d(2031, 2, 5)).await, emise && posterieure);
    assert!(!arretee(d(2030, 12, 5)).await);
    // Rejouer ne change plus rien.
    assert_eq!(
        ent.arreter_prelevements_depart_for_actor(etab, u, r, e, depart)
            .await
            .unwrap()
            .annules,
        0
    );
}
