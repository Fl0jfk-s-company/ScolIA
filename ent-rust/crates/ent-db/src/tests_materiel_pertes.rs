//! Socle 44, lot RM6 (migration 7487). Contre la base locale de test (feature `labo`).

use crate::materiel_m1::{BienSaisie, PretSaisie};
use crate::materiel_pertes::regles::annee_scolaire;
use crate::tests_voyages_v0d::cadre;
use ent_auth::Role;
use ent_types::materiel_pertes::*;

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
    assert!(c.ent.pertes_tableau(&parent).await.unwrap().dossiers.is_empty());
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
    c.ent
        .pertes_revoir(
            &dir,
            id,
            RevuePerteDto {
                issue: "reduite".into(),
                reponse: "Moitié.".into(),
                montant_centimes: Some(1_000),
                version: 3,
            },
        )
        .await
        .unwrap();
    let export = c.ent.pertes_transmettre(&dir, envoi()).await.unwrap();
    assert!(export.lignes == 1 && export.csv.contains("10,00"));
    assert!(c.ent.pertes_transmettre(&dir, envoi()).await.is_err());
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
