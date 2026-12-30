//! Socle 44, lot RM6 (migration 7487). Contre la base locale de test (feature `labo`).

use crate::materiel_m1::{BienSaisie, PretSaisie};
use crate::materiel_pertes::regles::annee_scolaire;
use crate::tests_voyages_v0a::{compte, Cadre};
use crate::tests_voyages_v0d::cadre;
use ent_auth::Role;
use ent_types::materiel_pertes::*;
use uuid::Uuid;

#[tokio::test]
async fn perte_bareme_decision_contestation_transmission() {
    let Some(c) = cadre().await else { return };
    let dir = c.a(c.dir, Role::Direction);
    let parent = c.a(c.parent, Role::Parent);
    let bien = c
        .ent
        .materiel_bien_creer(
            &dir,
            BienSaisie {
                etiquette: "MAN-1".into(),
                categorie: "manuel".into(),
                libelle: "Histoire 4e".into(),
                numero_serie: None,
                acquis_le: None,
                lieu_libelle: None,
            },
        )
        .await
        .unwrap();
    let pret = c
        .ent
        .materiel_preter(
            &dir,
            PretSaisie {
                bien_id: bien.id,
                eleve_id: Some(c.eleves[0]),
                user_id: None,
                classe_id: None,
                responsable_user_id: None,
                retour_prevu: c.jour,
                etat_depart: Some("bon".into()),
            },
        )
        .await
        .unwrap();
    let decl = |nature: &str| DeclarationPerteDto {
        pret_id: pret.id,
        nature: nature.into(),
        gravite: None,
        description: None,
    };
    // La famille déclare une perte, pas une dégradation ; un seul dossier par prêt.
    assert!(c
        .ent
        .pertes_declarer(&parent, decl("degradation"))
        .await
        .is_err());
    let id = c.ent.pertes_declarer(&parent, decl("perte")).await.unwrap();
    assert!(c.ent.pertes_declarer(&dir, decl("perte")).await.is_err());

    let jour = domain_eleve::horloge::jour_paris();
    let annee = i16::try_from(annee_scolaire(jour)).unwrap();
    let decider = |montant: i64| DecisionPerteDto {
        decision: "facturer".into(),
        valeur_neuf_centimes: Some(2_000),
        annee_service: Some(annee),
        montant_centimes: Some(montant),
        version: 1,
        ..Default::default()
    };
    // Sans barème enregistré : aucun montant. La famille ne décide jamais.
    assert!(c
        .ent
        .pertes_decider(&dir, id, decider(2_000))
        .await
        .is_err());
    c.ent
        .pertes_bareme(
            &dir,
            BaremeSaisieDto {
                categorie: "manuel".into(),
                decision_type: "deliberation_ca".into(),
                reference: "CA 2026-12".into(),
                decision_le: jour,
                applicable_du: jour - chrono::Duration::days(1),
                pct_annee1: 100,
                pct_annee2: 50,
                pct_annee3: 30,
                pct_annee4: 20,
                pct_leger: 25,
                pct_moyen: 50,
                pct_fort: 75,
            },
        )
        .await
        .unwrap();
    assert!(c
        .ent
        .pertes_decider(&parent, id, decider(2_000))
        .await
        .is_err());
    assert!(c
        .ent
        .pertes_decider(&dir, id, decider(2_001))
        .await
        .is_err());
    c.ent
        .pertes_decider(&dir, id, decider(2_000))
        .await
        .unwrap();

    // Sans autorité parentale (simple contact), le dossier de l'élève n'apparaît pas.
    let autorite = |v: bool| {
        sqlx::query("UPDATE ent_eleve_lien SET autorite_parentale = $3 WHERE etablissement_id = $1 AND user_id = $2")
            .bind(c.etab)
            .bind(c.parent)
            .bind(v)
            .execute(c.ent.pool_verif())
    };
    autorite(false).await.unwrap();
    assert!(c
        .ent
        .pertes_tableau(&parent)
        .await
        .unwrap()
        .dossiers
        .is_empty());
    autorite(true).await.unwrap();
    let vue = c.ent.pertes_tableau(&parent).await.unwrap();
    assert!(!vue.gerer && vue.baremes.is_empty());
    assert!(vue.dossiers[0].contestable);
    c.ent
        .pertes_contester(
            &parent,
            id,
            ContestationPerteDto {
                texte: "Rendu au professeur.".into(),
                version: 2,
            },
        )
        .await
        .unwrap();
    let envoi = || TransmissionPerteDto {
        dossier_ids: vec![id],
        reference: "Lot 1".into(),
    };
    // Contesté sans réponse : rien ne part.
    assert!(c.ent.pertes_transmettre(&dir, envoi()).await.is_err());
    let revue = || RevuePerteDto {
        issue: "reduite".into(),
        reponse: "Moitié.".into(),
        montant_centimes: Some(1_000),
        version: 3,
    };
    // Par défaut, qui a facturé ne juge pas la contestation ; une autre personne le peut.
    let e = c.ent.pertes_revoir(&dir, id, revue()).await.unwrap_err();
    assert!(e.to_string().contains("une autre personne"), "{e}");
    assert!(avis(&c).await.is_empty());
    let autre = compte(&c.ent, c.etab, "direction").await;
    c.ent
        .pertes_revoir(&c.a(autre, Role::Direction), id, revue())
        .await
        .unwrap();
    // Seul le responsable ayant l'autorité parentale est prévenu (élève mineur), sans somme ni bien dans le texte.
    let recus = avis(&c).await;
    assert_eq!(recus.len(), 1);
    assert_eq!(recus[0].0, c.parent);
    assert!(!recus[0].1.contains("Histoire") && !recus[0].1.contains("10"));
    assert_eq!(journal_meme_personne(&c).await, 0);
    let export = c.ent.pertes_transmettre(&dir, envoi()).await.unwrap();
    assert!(export.lignes == 1 && export.csv.contains("10,00"));
    assert!(c.ent.pertes_transmettre(&dir, envoi()).await.is_err());
}

/// Destinataires et textes des avis de réponse à une contestation.
async fn avis(c: &Cadre) -> Vec<(Uuid, String)> {
    sqlx::query_as(
        "SELECT destinataire_user_id, titre || ' ' || corps FROM ent_notification
          WHERE etablissement_id = $1 AND kind = 'materiel.contestation'",
    )
    .bind(c.etab)
    .fetch_all(c.ent.pool_verif())
    .await
    .unwrap()
}

async fn journal_meme_personne(c: &Cadre) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM ent_materiel_journal WHERE etablissement_id = $1 AND action = 'contestation_meme_personne'",
    )
    .bind(c.etab)
    .fetch_one(c.ent.pool_verif())
    .await
    .unwrap()
}

/// Réglage décoché : la même personne juge, c'est noté au journal. Le contact sans autorité parentale et l'élève mineur
/// ne sont pas prévenus ; l'élève majeur l'est.
#[tokio::test]
async fn contestation_meme_personne_et_avis_a_la_famille() {
    let Some(c) = cadre().await else { return };
    let dir = c.a(c.dir, Role::Direction);
    let parent = c.a(c.parent, Role::Parent);
    let jour = c.ent.jour_etablissement(c.etab).await.unwrap();
    assert!(
        c.ent
            .pertes_tableau(&dir)
            .await
            .unwrap()
            .reglage
            .autre_personne_decide
    );
    c.ent
        .pertes_reglage(
            &dir,
            ReglagePertesDto {
                contestation_jours: 30,
                autre_personne_decide: false,
            },
        )
        .await
        .unwrap();
    assert!(
        !c.ent
            .pertes_tableau(&dir)
            .await
            .unwrap()
            .reglage
            .autre_personne_decide
    );

    // Un contact sans autorité parentale et le compte de l'élève, d'abord mineur.
    let contact = compte(&c.ent, c.etab, "parent").await;
    let eleve_compte = compte(&c.ent, c.etab, "eleve").await;
    sqlx::query("INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, user_id, autorite_parentale) VALUES ($1,$2,$3,$4,false)")
        .bind(Uuid::new_v4())
        .bind(c.etab)
        .bind(c.eleves[0])
        .bind(contact)
        .execute(c.ent.pool_verif())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_eleve_compte (etablissement_id, eleve_id, user_id) VALUES ($1,$2,$3)",
    )
    .bind(c.etab)
    .bind(c.eleves[0])
    .bind(eleve_compte)
    .execute(c.ent.pool_verif())
    .await
    .unwrap();

    c.ent
        .pertes_bareme(
            &dir,
            BaremeSaisieDto {
                categorie: "manuel".into(),
                decision_type: "deliberation_ca".into(),
                reference: "CA-2".into(),
                decision_le: jour,
                applicable_du: jour,
                pct_annee1: 100,
                pct_annee2: 50,
                pct_annee3: 30,
                pct_annee4: 20,
                pct_leger: 25,
                pct_moyen: 50,
                pct_fort: 75,
            },
        )
        .await
        .unwrap();
    let dossier = |etiquette: &'static str| {
        let (c, dir, parent) = (&c, &dir, &parent);
        async move {
            let bien = c
                .ent
                .materiel_bien_creer(
                    dir,
                    BienSaisie {
                        etiquette: etiquette.into(),
                        categorie: "manuel".into(),
                        libelle: "Atlas".into(),
                        numero_serie: None,
                        acquis_le: None,
                        lieu_libelle: None,
                    },
                )
                .await
                .unwrap();
            let pret = c
                .ent
                .materiel_preter(
                    dir,
                    PretSaisie {
                        bien_id: bien.id,
                        eleve_id: Some(c.eleves[0]),
                        user_id: None,
                        classe_id: None,
                        responsable_user_id: None,
                        retour_prevu: jour,
                        etat_depart: Some("bon".into()),
                    },
                )
                .await
                .unwrap();
            let id = c
                .ent
                .pertes_declarer(
                    dir,
                    DeclarationPerteDto {
                        pret_id: pret.id,
                        nature: "perte".into(),
                        gravite: None,
                        description: None,
                    },
                )
                .await
                .unwrap();
            c.ent
                .pertes_decider(
                    dir,
                    id,
                    DecisionPerteDto {
                        decision: "facturer".into(),
                        valeur_neuf_centimes: Some(2_000),
                        montant_centimes: Some(100),
                        version: 1,
                        ..Default::default()
                    },
                )
                .await
                .unwrap();
            c.ent
                .pertes_contester(
                    parent,
                    id,
                    ContestationPerteDto {
                        texte: "Non.".into(),
                        version: 2,
                    },
                )
                .await
                .unwrap();
            id
        }
    };
    let revue = || RevuePerteDto {
        issue: "maintenue".into(),
        reponse: "Maintenu.".into(),
        montant_centimes: None,
        version: 3,
    };
    let id = dossier("AT-1").await;
    c.ent.pertes_revoir(&dir, id, revue()).await.unwrap();
    assert_eq!(journal_meme_personne(&c).await, 1);
    let recus: Vec<Uuid> = avis(&c).await.into_iter().map(|a| a.0).collect();
    assert_eq!(recus, vec![c.parent]);

    // Élève majeur : c'est lui qui est prévenu ; un parent ne l'est que s'il est le payeur.
    let payeur = |v: bool| {
        sqlx::query("UPDATE ent_eleve_lien SET est_payeur = $3 WHERE etablissement_id = $1 AND user_id = $2")
            .bind(c.etab)
            .bind(c.parent)
            .bind(v)
            .execute(c.ent.pool_verif())
    };
    payeur(false).await.unwrap();
    let mut tx = c.ent.pool_verif().begin().await.unwrap();
    sqlx::query("SELECT set_config('ent.identite_projection', 'on', true)")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("UPDATE ent_eleve SET date_naissance = (ent_aujourdhui_etab(etablissement_id) - interval '19 years')::date WHERE etablissement_id = $1 AND id = $2")
        .bind(c.etab)
        .bind(c.eleves[0])
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let id = dossier("AT-2").await;
    c.ent.pertes_revoir(&dir, id, revue()).await.unwrap();
    let recus: Vec<Uuid> = avis(&c).await.into_iter().map(|a| a.0).collect();
    assert_eq!(recus.len(), 2);
    assert!(recus.contains(&eleve_compte) && !recus.contains(&contact));
    payeur(true).await.unwrap();
    let id = dossier("AT-3").await;
    c.ent.pertes_revoir(&dir, id, revue()).await.unwrap();
    let recus: Vec<Uuid> = avis(&c).await.into_iter().map(|a| a.0).collect();
    assert_eq!(recus.len(), 4);
    assert_eq!(recus.iter().filter(|u| **u == c.parent).count(), 2);
}

/// CRM-04 (R-RM14) : sans constat de remise, aucune dégradation n'est facturée ; la perte reste facturable.
#[tokio::test]
async fn degradation_sans_constat_de_remise_non_facturee() {
    let Some(c) = cadre().await else { return };
    let dir = c.a(c.dir, Role::Direction);
    let jour = c.ent.jour_etablissement(c.etab).await.unwrap();
    let b = c
        .ent
        .materiel_bien_creer(
            &dir,
            BienSaisie {
                etiquette: "SC-1".into(),
                categorie: "informatique".into(),
                libelle: "Portable".into(),
                numero_serie: None,
                acquis_le: None,
                lieu_libelle: None,
            },
        )
        .await
        .unwrap();
    let pret = c
        .ent
        .materiel_preter(
            &dir,
            PretSaisie {
                bien_id: b.id,
                eleve_id: None,
                user_id: Some(c.prof),
                classe_id: None,
                responsable_user_id: None,
                retour_prevu: jour + chrono::Duration::days(30),
                etat_depart: None,
            },
        )
        .await
        .unwrap();
    let id = c
        .ent
        .pertes_declarer(
            &dir,
            DeclarationPerteDto {
                pret_id: pret.id,
                nature: "degradation".into(),
                gravite: Some("moyen".into()),
                description: None,
            },
        )
        .await
        .unwrap();
    c.ent
        .pertes_bareme(
            &dir,
            BaremeSaisieDto {
                categorie: "informatique".into(),
                decision_type: "deliberation_ca".into(),
                reference: "CA-1".into(),
                decision_le: jour,
                applicable_du: jour,
                pct_annee1: 100,
                pct_annee2: 50,
                pct_annee3: 30,
                pct_annee4: 20,
                pct_leger: 25,
                pct_moyen: 50,
                pct_fort: 75,
            },
        )
        .await
        .unwrap();
    let e = c
        .ent
        .pertes_calculer(
            &dir,
            id,
            CalculPerteDto {
                valeur_neuf_centimes: 10_000,
                annee_service: None,
                gravite: Some("moyen".into()),
            },
        )
        .await
        .unwrap_err();
    assert!(e.to_string().contains("constat de remise"), "{e}");
}
