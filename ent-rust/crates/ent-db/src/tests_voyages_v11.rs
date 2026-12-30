//! Socle 42, lot V11a (migration 737) : bilan et clôture d'une sortie.
//! Contre la base locale de test (feature `labo`). Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use crate::tests_voyages_v2a::{suivi, Suivi};
use crate::voyages_bilan::{BilanPedagogiqueSaisie, CoutReelSaisie, DecisionSaisie};

async fn rentree_avec_versement(x: &Suivi) {
    x.sync().await;
    x.verser(x.p0, x.compte_a, "especes", "250")
        .await
        .expect("versement");
    sqlx::query("UPDATE ent_sortie SET etat = 'rentree' WHERE etablissement_id = $1 AND id = $2")
        .bind(x.c.etab)
        .bind(x.s.id)
        .execute(x.c.ent.pool_verif())
        .await
        .unwrap();
}

fn decision(type_: &str, motif: Option<&str>) -> DecisionSaisie {
    DecisionSaisie {
        type_: type_.into(),
        motif: motif.map(Into::into),
    }
}

async fn bilan_pedagogique_termine(x: &Suivi) {
    let v =
        x.c.ent
            .voyage_bilan_pedagogique(
                &x.porteur(),
                x.s.id,
                BilanPedagogiqueSaisie {
                    pedagogique: "Les élèves ont adoré la visite.".into(),
                    incidents: None,
                    termine: true,
                },
            )
            .await
            .unwrap();
    assert!(v.pedagogique_termine);
}

/// Déficit : seule la comptabilité saisit le coût réel, seule la direction prend le déficit en charge ; le porteur ne voit aucun
/// chiffre ; la clôture exige tout ; ajout seul ; plus rien après.
#[tokio::test]
async fn bilan_en_deficit_puis_cloture() {
    let Some(x) = suivi().await else { return };
    // Pas encore rentrée : rien ne s'écrit.
    assert!(x
        .c
        .ent
        .voyage_bilan_pedagogique(
            &x.porteur(),
            x.s.id,
            BilanPedagogiqueSaisie {
                pedagogique: "x".into(),
                incidents: None,
                termine: true
            }
        )
        .await
        .is_err());
    rentree_avec_versement(&x).await;
    assert!(x
        .c
        .ent
        .voyage_bilan(&x.parent(x.c.parent), x.s.id)
        .await
        .is_err());
    // Bilan pédagogique : texte obligatoire ; brouillon puis terminé.
    assert!(x
        .c
        .ent
        .voyage_bilan_pedagogique(
            &x.porteur(),
            x.s.id,
            BilanPedagogiqueSaisie {
                pedagogique: "  ".into(),
                incidents: None,
                termine: true
            }
        )
        .await
        .is_err());
    let v =
        x.c.ent
            .voyage_bilan_pedagogique(
                &x.porteur(),
                x.s.id,
                BilanPedagogiqueSaisie {
                    pedagogique: "Brouillon".into(),
                    incidents: None,
                    termine: false,
                },
            )
            .await
            .unwrap();
    assert!(!v.pedagogique_termine && !v.pret_a_clore);
    bilan_pedagogique_termine(&x).await;
    // Le coût réel : comptabilité seule ; montant valide.
    assert!(x
        .c
        .ent
        .voyage_bilan_cout_reel(
            &x.porteur(),
            x.s.id,
            CoutReelSaisie {
                cout_reel: "400".into()
            }
        )
        .await
        .is_err());
    assert!(x
        .c
        .ent
        .voyage_bilan_cout_reel(
            &x.compta(),
            x.s.id,
            CoutReelSaisie {
                cout_reel: "n'importe quoi".into()
            }
        )
        .await
        .is_err());
    // Clôture impossible tant que le solde n'est pas traité.
    assert!(
        x.c.ent.voyage_cloturer(&x.porteur(), x.s.id).await.is_err(),
        "sans coût réel"
    );
    let v =
        x.c.ent
            .voyage_bilan_cout_reel(
                &x.compta(),
                x.s.id,
                CoutReelSaisie {
                    cout_reel: "400".into(),
                },
            )
            .await
            .unwrap();
    let solde = v.solde_centimes.expect("la comptabilité voit le solde");
    assert!(solde < 0, "recettes inférieures au coût réel : déficit");
    assert_eq!(v.recettes_centimes.unwrap() - 40_000, solde);
    // Le porteur ne voit aucun chiffre.
    let p = x.c.ent.voyage_bilan(&x.porteur(), x.s.id).await.unwrap();
    assert!(
        p.cout_reel_centimes.is_none()
            && p.recettes_centimes.is_none()
            && p.solde_centimes.is_none()
    );
    assert!(!v.pret_a_clore);
    assert!(
        x.c.ent.voyage_cloturer(&x.porteur(), x.s.id).await.is_err(),
        "déficit non traité"
    );
    // Décisions : incohérente (excédent), mauvais acteur (déficit par la comptabilité), inconnue ; puis valide par la direction.
    assert!(x
        .c
        .ent
        .voyage_bilan_decider(&x.compta(), x.s.id, decision("excedent_rembourse", None))
        .await
        .is_err());
    assert!(x
        .c
        .ent
        .voyage_bilan_decider(&x.compta(), x.s.id, decision("deficit_etablissement", None))
        .await
        .is_err());
    assert!(x
        .c
        .ent
        .voyage_bilan_decider(&x.dir(), x.s.id, decision("autre", None))
        .await
        .is_err());
    let d =
        x.c.ent
            .voyage_bilan_decider(
                &x.dir(),
                x.s.id,
                decision(
                    "deficit_etablissement",
                    Some("Pris en charge par l'établissement"),
                ),
            )
            .await
            .unwrap();
    assert_eq!(d.decision.as_ref().unwrap().montant_centimes, -solde);
    assert!(d.pret_a_clore);
    assert!(
        x.c.ent
            .voyage_bilan_decider(&x.dir(), x.s.id, decision("deficit_etablissement", None))
            .await
            .is_err(),
        "une seule décision"
    );
    assert!(
        x.c.ent
            .voyage_bilan_cout_reel(
                &x.compta(),
                x.s.id,
                CoutReelSaisie {
                    cout_reel: "10".into()
                }
            )
            .await
            .is_err(),
        "le coût ne change plus après décision"
    );
    let r = sqlx::query("DELETE FROM ent_sortie_bilan_decision WHERE etablissement_id = $1")
        .bind(x.c.etab)
        .execute(x.c.ent.pool_verif())
        .await;
    assert!(r.is_err(), "ajout seul");
    // Clôture.
    let c = x.c.ent.voyage_cloturer(&x.porteur(), x.s.id).await.unwrap();
    assert_eq!(c.etat_sortie, "close");
    assert!(
        x.c.ent.voyage_cloturer(&x.porteur(), x.s.id).await.is_err(),
        "déjà close"
    );
    assert!(x
        .c
        .ent
        .voyage_bilan_pedagogique(
            &x.porteur(),
            x.s.id,
            BilanPedagogiqueSaisie {
                pedagogique: "Modif".into(),
                incidents: None,
                termine: true
            }
        )
        .await
        .is_err());
}

/// Excédent : remboursé ou affecté (motif obligatoire), par la comptabilité ; solde nul : aucune décision requise.
#[tokio::test]
async fn bilan_en_excedent_et_solde_nul() {
    let Some(x) = suivi().await else { return };
    rentree_avec_versement(&x).await;
    bilan_pedagogique_termine(&x).await;
    let v =
        x.c.ent
            .voyage_bilan_cout_reel(
                &x.compta(),
                x.s.id,
                CoutReelSaisie {
                    cout_reel: "100".into(),
                },
            )
            .await
            .unwrap();
    let solde = v.solde_centimes.unwrap();
    assert!(solde > 0, "recettes supérieures au coût réel : excédent");
    assert!(
        x.c.ent
            .voyage_bilan_decider(&x.dir(), x.s.id, decision("deficit_etablissement", None))
            .await
            .is_err(),
        "pas de déficit"
    );
    assert!(
        x.c.ent
            .voyage_bilan_decider(&x.compta(), x.s.id, decision("excedent_affecte", None))
            .await
            .is_err(),
        "affectation sans motif"
    );
    let d =
        x.c.ent
            .voyage_bilan_decider(&x.compta(), x.s.id, decision("excedent_rembourse", None))
            .await
            .unwrap();
    assert_eq!(d.decision.unwrap().montant_centimes, solde);
    assert!(x.c.ent.voyage_cloturer(&x.compta(), x.s.id).await.is_ok());
    // Solde nul : la clôture n'exige aucune décision.
    let y = suivi().await.unwrap();
    rentree_avec_versement(&y).await;
    bilan_pedagogique_termine(&y).await;
    let recettes =
        y.c.ent
            .voyage_bilan_cout_reel(
                &y.compta(),
                y.s.id,
                CoutReelSaisie {
                    cout_reel: "0".into(),
                },
            )
            .await
            .unwrap()
            .recettes_centimes
            .unwrap();
    let nul =
        y.c.ent
            .voyage_bilan_cout_reel(
                &y.compta(),
                y.s.id,
                CoutReelSaisie {
                    cout_reel: crate::voyages_argent::euros(recettes),
                },
            )
            .await
            .unwrap();
    assert_eq!(nul.solde_centimes, Some(0));
    assert!(nul.pret_a_clore);
    assert!(y.c.ent.voyage_cloturer(&y.dir(), y.s.id).await.is_ok());
}
