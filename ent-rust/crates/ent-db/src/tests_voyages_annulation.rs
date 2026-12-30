//! Paniers calculés depuis les participants, avis d'annulation (confirmés à la main) et passage planifié des
//! rappels et relances.

use crate::tests_voyages_v0a::{est_refus, Cadre};
use crate::tests_voyages_v0d::{cadre, recus_vers};
use crate::voyages::Commande;
use crate::voyages_repo::ParamsCommande;
use crate::voyages_restauration_repo::{CalculSaisie, PanierVoulu};
use chrono::Utc;
use uuid::Uuid;

fn calcul(rev: Option<i32>, personnes: Vec<PanierVoulu>) -> CalculSaisie {
    CalculSaisie {
        rev,
        livraison_heure: None,
        livraison_lieu: None,
        personnes,
    }
}

async fn annuler(c: &Cadre, id: Uuid) {
    let params = ParamsCommande {
        motif: Some("Grève des transports".into()),
        ..Default::default()
    };
    c.ent
        .voyage_commande(&c.dir_a(), id, Commande::Annuler, params)
        .await
        .expect("annulation");
}

#[tokio::test]
async fn paniers_calcules_depuis_les_participants() {
    let Some(c) = cadre().await else { return };
    let s = c.ouverte_avec_eleves("Sortie forêt").await;
    let prof = c.prof_a();
    // Trois élèves et le responsable : quatre paniers standard, exactement attribués.
    let v = c
        .ent
        .voyage_repas_calculer(&prof, s.id, calcul(None, vec![]))
        .await
        .unwrap();
    assert!(v.ecarts.is_empty());
    assert_eq!(v.attributions.len(), 4);
    assert_eq!(v.lignes.iter().map(|l| l.quantite).sum::<i32>(), 4);
    // Une variante et un refus de panier ; le recalcul suivant conserve la variante.
    let p0 = c.participant(s.id, c.eleves[0]).await;
    let p1 = c.participant(s.id, c.eleves[1]).await;
    let choix = vec![
        PanierVoulu {
            participant_id: Some(p0),
            encadrant_id: None,
            variante: Some("vegetarien".into()),
            etiquette_nominative: false,
        },
        PanierVoulu {
            participant_id: Some(p1),
            encadrant_id: None,
            variante: None,
            etiquette_nominative: false,
        },
    ];
    let rev = v.commande.unwrap().rev;
    let v = c
        .ent
        .voyage_repas_calculer(&prof, s.id, calcul(Some(rev), choix))
        .await
        .unwrap();
    assert!(v.ecarts.is_empty());
    assert_eq!(v.attributions.len(), 3);
    assert_eq!(
        v.attributions
            .iter()
            .filter(|a| a.variante == "vegetarien")
            .count(),
        1
    );
    // Le refus est mémorisé : un recalcul qui ne cite personne ne redonne pas de panier.
    assert_eq!(
        v.sans_panier
            .iter()
            .map(|x| x.participant_id)
            .collect::<Vec<_>>(),
        [Some(p1)]
    );
    let rev2 = v.commande.unwrap().rev;
    let v = c
        .ent
        .voyage_repas_calculer(&prof, s.id, calcul(Some(rev2), vec![]))
        .await
        .unwrap();
    assert_eq!(v.attributions.len(), 3);
    assert!(v.attributions.iter().all(|a| a.participant_id != Some(p1)));
    // Retirer le dernier panier d'une personne est aussi un refus ; lui en redonner un l'efface.
    let retire = v
        .attributions
        .iter()
        .find(|a| a.participant_id == Some(p0))
        .unwrap()
        .clone();
    let v = c
        .ent
        .voyage_repas_attribution_retirer(&prof, s.id, retire.id, v.commande.unwrap().rev)
        .await
        .unwrap();
    assert_eq!(v.sans_panier.len(), 2);
    let choix = vec![PanierVoulu {
        participant_id: Some(p0),
        encadrant_id: None,
        variante: Some("vegetarien".into()),
        etiquette_nominative: false,
    }];
    let v = c
        .ent
        .voyage_repas_calculer(&prof, s.id, calcul(Some(v.commande.unwrap().rev), choix))
        .await
        .unwrap();
    assert_eq!(
        v.sans_panier
            .iter()
            .map(|x| x.participant_id)
            .collect::<Vec<_>>(),
        [Some(p1)]
    );
    // Révision périmée : refus.
    assert!(c
        .ent
        .voyage_repas_calculer(&prof, s.id, calcul(Some(rev), vec![]))
        .await
        .is_err());
}

#[tokio::test]
async fn annulation_rien_ne_part_sans_confirmation_puis_une_seule_fois() {
    let Some(c) = cadre().await else { return };
    let s = c.ouverte_avec_eleves("Sortie annulée").await;
    let prof = c.prof_a();
    let boite = format!("cuisine-{}@lycee.fr", Uuid::new_v4().simple());
    c.ent
        .voyages_reglage_restauration_ecrire(&c.dir_a(), Some(&boite))
        .await
        .unwrap();
    let rev = c
        .ent
        .voyage_repas_calculer(&prof, s.id, calcul(None, vec![]))
        .await
        .unwrap()
        .commande
        .unwrap()
        .rev;
    c.ent
        .voyage_repas_passer(&prof, s.id, rev, true)
        .await
        .unwrap();
    // Avant l'annulation : rien à prévenir.
    assert!(est_refus(
        &c.ent
            .voyage_annulation_apercu(&c.dir_a(), s.id)
            .await
            .unwrap_err()
    ));
    annuler(&c, s.id).await;
    assert_eq!(
        recus_vers(&c, &boite),
        1,
        "l'annulation seule n'envoie rien"
    );
    let ap = c
        .ent
        .voyage_annulation_apercu(&c.dir_a(), s.id)
        .await
        .unwrap();
    assert!(ap.cuisine && ap.prevenus_le.is_none());
    assert!(ap.familles_comptes + ap.familles_sans_compte > 0);
    assert!(ap.message_familles.contains("annulée"));
    assert!(est_refus(
        &c.ent
            .voyage_annulation_prevenir(&c.dir_a(), s.id, false)
            .await
            .unwrap_err()
    ));
    c.ent
        .voyage_annulation_prevenir(&c.dir_a(), s.id, true)
        .await
        .unwrap();
    assert_eq!(recus_vers(&c, &boite), 2);
    let repas = c.ent.voyage_repas_lire(&prof, s.id).await.unwrap();
    assert_eq!(repas.commande.unwrap().statut, "annulee");
    assert_eq!(repas.avis.last().unwrap().type_, "annulation");
    assert!(c
        .ent
        .voyage_annulation_apercu(&c.dir_a(), s.id)
        .await
        .unwrap()
        .prevenus_le
        .is_some());
    assert!(est_refus(
        &c.ent
            .voyage_annulation_prevenir(&c.dir_a(), s.id, true)
            .await
            .unwrap_err()
    ));
    assert_eq!(recus_vers(&c, &boite), 2);
}

#[tokio::test]
async fn annulation_previent_le_transporteur_sollicite() {
    let Some(mut c) = crate::tests_voyages_v0c::cadre().await else {
        return;
    };
    c.ent.install_mail_dry_run();
    let s = c.voyage_car("Sortie en car annulée").await;
    let p = c.presta("Midi").await;
    c.demander(s.id, &[p.id]).await.unwrap();
    let adresse = p.adresses[0].email.clone();
    assert_eq!(recus_vers(&c, &adresse), 1);
    annuler(&c, s.id).await;
    let ap = c
        .ent
        .voyage_annulation_apercu(&c.dir_a(), s.id)
        .await
        .unwrap();
    assert_eq!(ap.transporteurs.len(), 1);
    c.ent
        .voyage_annulation_prevenir(&c.dir_a(), s.id, true)
        .await
        .unwrap();
    assert_eq!(recus_vers(&c, &adresse), 2);
}

#[tokio::test]
async fn passage_planifie_sans_rattrapage_en_masse() {
    let Some(c) = cadre().await else { return };
    let s = c.ouverte_avec_eleves("Sortie proche").await;
    // Départ dans deux jours : toutes les échéances (14, 7, 4 jours) sont dépassées de plus de deux jours.
    sqlx::query("UPDATE ent_sortie SET debut = now() + interval '2 days', fin = now() + interval '2 days 6 hours' WHERE id = $1")
        .bind(s.id)
        .execute(c.ent.pool())
        .await
        .unwrap();
    assert_eq!(
        c.ent
            .voyages_rappels_et_relances_planifies(c.etab, Utc::now())
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        c.ent
            .voyages_rappels_et_relances_planifies(c.etab, Utc::now())
            .await
            .unwrap(),
        0
    );
    // Échéance fraîche (liste au car ou effectif à J-7) : le rappel est publié une fois.
    let s2 = c.ouverte_avec_eleves("Sortie à sept jours").await;
    sqlx::query("UPDATE ent_sortie SET debut = now() + interval '7 days', fin = now() + interval '7 days 6 hours' WHERE id = $1")
        .bind(s2.id)
        .execute(c.ent.pool())
        .await
        .unwrap();
    // Coupé par l'établissement : rien ne part seul ; rétabli, le rappel encore frais part.
    let couper = |valeur: bool| {
        sqlx::query(
            "INSERT INTO ent_parametre (etablissement_id, cle, type_param, valeur_booleen, version, socle_proprietaire)
             VALUES ($1, 'voyages.rappels_organisateur_auto', 'booleen', $2, 1, 42)
             ON CONFLICT (etablissement_id, cle) DO UPDATE SET valeur_booleen = EXCLUDED.valeur_booleen",
        )
        .bind(c.etab)
        .bind(valeur)
        .execute(c.ent.pool())
    };
    couper(false).await.unwrap();
    assert_eq!(
        c.ent
            .voyages_rappels_et_relances_planifies(c.etab, Utc::now())
            .await
            .unwrap(),
        0
    );
    couper(true).await.unwrap();
    assert!(
        c.ent
            .voyages_rappels_et_relances_planifies(c.etab, Utc::now())
            .await
            .unwrap()
            >= 1
    );
    assert_eq!(
        c.ent
            .voyages_rappels_et_relances_planifies(c.etab, Utc::now())
            .await
            .unwrap(),
        0
    );
}
