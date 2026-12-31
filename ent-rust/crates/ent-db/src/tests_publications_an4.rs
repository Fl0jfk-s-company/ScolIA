//! Socle 17, lot AN4 : campagnes à attentes, contre la base locale (feature `labo`).

use super::*;
use crate::publications::ConfirmationPublication;
use crate::publications_an4::{Attente, AttentesSaisie};
use crate::tests_evaluations::labo;
use domain_eleve::publication::{CreerPublication, CritereAudience, SensCritere, TypeCritere};
use ent_auth::Role;
use uuid::Uuid;

fn attente(type_attente: &str, libelle: &str, echeance: chrono::NaiveDate) -> Attente {
    Attente {
        id: Uuid::nil(),
        type_attente: type_attente.into(),
        libelle: libelle.into(),
        echeance,
        relances_auto: true,
        formulaire_id: None,
        type_piece: None,
        rencontre_id: None,
        facture_libelle: None,
        close: false,
    }
}

async fn classe_4b(ent: &PgEnt, etab: Uuid) -> Uuid {
    let (id,): (Uuid,) = sqlx::query_as(
        "SELECT c.id FROM ent_classe c
          WHERE c.etablissement_id = $1 AND lower(btrim(c.libelle)) = '4b'
            AND EXISTS (SELECT 1 FROM ent_affectation a WHERE a.etablissement_id = c.etablissement_id AND a.classe_id = c.id)
          ORDER BY c.id LIMIT 1",
    )
    .bind(etab)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    id
}

#[tokio::test]
async fn campagne_attentes_suivi_papier_relance_et_a_faire() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, rd) = (cast.direction.user_id, Role::Direction.as_str());
    let (lea, rp) = (cast.parent_lea.user_id, Role::Parent.as_str());
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let c4b = classe_4b(&ent, etab).await;
    let v = ent
        .pub_creer_for_actor(
            etab,
            dir,
            rd,
            CreerPublication {
                etablissement_id: Uuid::nil(),
                auteur_user_id: Uuid::nil(),
                nature: "campagne".into(),
                rubrique_code: None,
                titre: "Sortie au musée".into(),
                chapeau: None,
                corps: "Merci de répondre.".into(),
                public_vise: "responsables".into(),
                importance: "normale".into(),
                justification_importance: None,
                criteres: vec![CritereAudience {
                    sens: SensCritere::Inclure,
                    type_: TypeCritere::Classe,
                    cible_id: Some(c4b),
                }],
            },
        )
        .await
        .unwrap();

    // Une échéance passée est refusée.
    let passee = attente(
        "prise_connaissance",
        "Lire le règlement",
        jour - chrono::Duration::days(1),
    );
    assert!(ent
        .pub_attentes_definir_for_actor(
            etab,
            dir,
            rd,
            v.id,
            AttentesSaisie {
                attentes: vec![passee]
            }
        )
        .await
        .is_err());
    let mut paiement = attente(
        "paiement",
        "Participation",
        jour + chrono::Duration::days(3),
    );
    paiement.facture_libelle = Some("Sortie musée AN4".into());
    let attentes = ent
        .pub_attentes_definir_for_actor(
            etab,
            dir,
            rd,
            v.id,
            AttentesSaisie {
                attentes: vec![
                    attente(
                        "prise_connaissance",
                        "Lire les consignes",
                        jour + chrono::Duration::days(3),
                    ),
                    paiement,
                ],
            },
        )
        .await
        .unwrap();
    assert_eq!(attentes.len(), 2);
    // Un parent ne lit ni ne règle les attentes d'une campagne.
    assert!(ent
        .pub_attentes_suivi_for_actor(etab, lea, rp, v.id)
        .await
        .is_err());

    let ap = ent.pub_apercu_for_actor(etab, dir, rd, v.id).await.unwrap();
    ent.pub_publier_for_actor(
        etab,
        dir,
        rd,
        v.id,
        ConfirmationPublication {
            empreinte: ap.empreinte,
            nb_destinataires: ap.nb_destinataires,
        },
    )
    .await
    .unwrap();

    let miennes = ent.pub_mes_attentes_for_actor(etab, lea, rp).await.unwrap();
    let prise = miennes
        .iter()
        .find(|a| a.publication_id == v.id && a.type_attente == "prise_connaissance")
        .expect("attente visible de la famille");
    assert_eq!(prise.etat, "a_faire");
    // Rien n'est facturé : l'attente n'appelle pas de relance.
    assert!(miennes
        .iter()
        .any(|a| a.publication_id == v.id && a.etat == "non_facture"));

    let taches = ent
        .taches_source(etab, "pub.attente", None, chrono::Utc::now())
        .await
        .unwrap();
    assert!(taches.iter().any(|t| t.eleve_id == Some(prise.eleve_id)));

    // Relance à J-3 : une fois par jour, pas deux.
    let premier = ent.pub_an4_passage(etab).await.unwrap();
    assert!(premier.relances >= 1);
    assert_eq!(ent.pub_an4_passage(etab).await.unwrap().relances, 0);

    // Coupon rendu sur papier.
    let coupons = ent
        .pub_attentes_coupons_for_actor(etab, dir, rd, v.id)
        .await
        .unwrap();
    assert!(coupons.iter().any(|c| c.eleve_id == prise.eleve_id));
    ent.pub_attente_papier_for_actor(etab, dir, rd, v.id, prise.attente_id, prise.eleve_id)
        .await
        .unwrap();
    let s = ent
        .pub_attentes_suivi_for_actor(etab, dir, rd, v.id)
        .await
        .unwrap();
    let ligne = s
        .lignes
        .iter()
        .find(|l| l.eleve_id == prise.eleve_id)
        .unwrap();
    assert_eq!(ligne.etats[0], "fait");
    let csv = ent
        .pub_attentes_csv_for_actor(etab, dir, rd, v.id)
        .await
        .unwrap();
    assert!(csv.contains("Lire les consignes") && csv.contains("pas encore facturé"));
}
