//! Socle 27, palier G6b : sortie d'un élève, ports des socles propriétaires (doubles de test).

use super::*;
use crate::conservation_sortie::{DatesFermeture, PortFuture, PortsSortie};
use chrono::{Days, NaiveDate};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    Some(
        crate::tests_rls_stricte::labo_selon_mode(&url, |e| {
            e.install_brain_p0();
        })
        .await,
    )
}

const DIR: &str = "direction";

#[derive(Default)]
struct Double {
    appels: Mutex<Vec<&'static str>>,
    desactiver_en_panne: AtomicBool,
    reactiver_en_panne: AtomicBool,
}

impl Double {
    fn note(&self, n: &'static str, panne: bool) -> PortFuture<'_> {
        self.appels.lock().unwrap().push(n);
        Box::pin(async move {
            if panne {
                Err("socle indisponible".into())
            } else {
                Ok(())
            }
        })
    }
    fn nb(&self, n: &str) -> usize {
        self.appels
            .lock()
            .unwrap()
            .iter()
            .filter(|x| **x == n)
            .count()
    }
}

impl PortsSortie for Double {
    fn prevenir_famille(&self, _: Uuid, _: Uuid, _: DatesFermeture) -> PortFuture<'_> {
        self.note("famille", false)
    }
    fn couper_diffusions(&self, _: Uuid, _: Uuid) -> PortFuture<'_> {
        self.note("diffusions", false)
    }
    fn desactiver_compte(&self, _: Uuid, _: Uuid) -> PortFuture<'_> {
        self.note(
            "desactiver",
            self.desactiver_en_panne.load(Ordering::SeqCst),
        )
    }
    fn fermer_famille(&self, _: Uuid, _: Uuid) -> PortFuture<'_> {
        self.note("fermer_famille", false)
    }
    fn reactiver_compte(&self, _: Uuid, _: Uuid) -> PortFuture<'_> {
        self.note("reactiver", self.reactiver_en_panne.load(Ordering::SeqCst))
    }
}

#[tokio::test]
async fn g6b_sortie_par_etapes_idempotente_et_reprenable() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let j = ent.aujourdhui_etablissement(etab).await.unwrap();
    let eleve = Uuid::new_v4();
    let (sortie, ferme) = (j + Days::new(5), j + Days::new(40));

    assert!(ent
        .conservation_declarer_sortie(etab, eleve, ferme, sortie)
        .await
        .is_err());
    let s = ent
        .conservation_declarer_sortie(etab, eleve, sortie, ferme)
        .await
        .unwrap();
    let s2 = ent
        .conservation_declarer_sortie(etab, eleve, sortie, ferme)
        .await
        .unwrap();
    assert_eq!(s.id, s2.id, "déclaration idempotente");

    let p = Double::default();
    // Avant la sortie : seule la famille est prévenue.
    let cr = ent
        .conservation_executer_sorties(etab, j, &p)
        .await
        .unwrap();
    assert_eq!(
        (p.nb("famille"), p.nb("diffusions"), p.nb("desactiver")),
        (1, 0, 0)
    );
    assert_eq!(cr.sorties_appliquees, 0);
    // Rejouée le même jour : rien de nouveau.
    ent.conservation_executer_sorties(etab, j, &p)
        .await
        .unwrap();
    assert_eq!(p.nb("famille"), 1, "la famille n'est prévenue qu'une fois");
    // Jour de sortie : diffusions coupées, compte encore actif.
    ent.conservation_executer_sorties(etab, sortie, &p)
        .await
        .unwrap();
    assert_eq!((p.nb("diffusions"), p.nb("desactiver")), (1, 0));
    // Fermeture : le socle 2 est en panne, l'étape est retentée sans rejouer les autres.
    p.desactiver_en_panne.store(true, Ordering::SeqCst);
    let cr = ent
        .conservation_executer_sorties(etab, ferme, &p)
        .await
        .unwrap();
    assert_eq!((cr.etapes_en_echec, cr.sorties_appliquees), (1, 0));
    p.desactiver_en_panne.store(false, Ordering::SeqCst);
    let cr = ent
        .conservation_executer_sorties(etab, ferme, &p)
        .await
        .unwrap();
    assert_eq!((cr.etapes_faites, cr.sorties_appliquees), (1, 1));
    assert_eq!(
        (p.nb("famille"), p.nb("diffusions"), p.nb("desactiver")),
        (1, 1, 2)
    );
    // Terminée : plus rien à faire.
    let cr = ent
        .conservation_executer_sorties(etab, ferme, &p)
        .await
        .unwrap();
    assert_eq!(cr, Default::default());
}

#[tokio::test]
async fn g6b_reintegration_et_nouveau_depart() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let j = ent.aujourdhui_etablissement(etab).await.unwrap();
    let eleve = Uuid::new_v4();
    let p = Double::default();

    // Règle validée sur le dossier scolaire : la sortie fait naître une échéance.
    ent.charger_catalogue_conservation(etab, dir, DIR)
        .await
        .unwrap();
    let (dpo, role) = crate::tests_rgpd_g1::donner_role_dpo(&ent, &cast).await;
    ent.valider_regle_conservation(etab, dpo, role, "scol.dossier")
        .await
        .unwrap();

    ent.conservation_declarer_sortie(etab, eleve, j, j)
        .await
        .unwrap();
    ent.conservation_executer_sorties(etab, j, &p)
        .await
        .unwrap();
    assert_eq!(p.nb("desactiver"), 1);
    let t = ent.conservation_tableau(etab, dir, DIR, j).await.unwrap();
    assert!(t
        .volumes
        .iter()
        .any(|v| v.categorie == "scol.dossier" && v.actifs >= 1));

    // Droit exigé, motif exigé, réintégration impossible sans sortie ouverte.
    assert!(ent
        .conservation_reintegrer(
            etab,
            cast.prof.user_id,
            "prof",
            eleve,
            "retour de l'élève",
            &p
        )
        .await
        .is_err());
    assert!(ent
        .conservation_reintegrer(etab, dir, DIR, eleve, "x", &p)
        .await
        .is_err());
    assert!(ent
        .conservation_reintegrer(etab, dir, DIR, Uuid::new_v4(), "retour de l'élève", &p)
        .await
        .is_err());

    // Le socle 2 est en panne : rien n'est changé.
    p.reactiver_en_panne.store(true, Ordering::SeqCst);
    assert!(ent
        .conservation_reintegrer(etab, dir, DIR, eleve, "retour de l'élève", &p)
        .await
        .is_err());
    p.reactiver_en_panne.store(false, Ordering::SeqCst);
    let ouverte: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM cons_sortie WHERE eleve_id = $1 AND etat = 'appliquee'",
    )
    .bind(eleve)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    assert_eq!(ouverte, 1);

    let v = ent
        .conservation_reintegrer(etab, dir, DIR, eleve, "retour de l'élève", &p)
        .await
        .unwrap();
    assert_eq!(v.etat, "reintegre");
    assert_eq!(p.nb("reactiver"), 2);
    let e: String = sqlx::query_scalar("SELECT etat FROM cons_echeance WHERE objet_id = $1")
        .bind(eleve)
        .fetch_one(ent.pool())
        .await
        .unwrap();
    assert_eq!(e, "exclu", "l'échéance est remise à zéro");
    assert!(ent
        .conservation_reintegrer(etab, dir, DIR, eleve, "encore", &p)
        .await
        .is_err());

    // Nouveau départ : nouvelle sortie, l'échéance repart à « actif » depuis le nouveau fait.
    let plus_tard = j + Days::new(200);
    let s = ent
        .conservation_declarer_sortie(etab, eleve, plus_tard, plus_tard)
        .await
        .unwrap();
    assert_eq!(s.etat, "prevue");
    let (etat, fait): (String, NaiveDate) =
        sqlx::query_as("SELECT etat, fait_generateur_le FROM cons_echeance WHERE objet_id = $1")
            .bind(eleve)
            .fetch_one(ent.pool())
            .await
            .map(|r: (String, NaiveDate)| r)
            .unwrap();
    assert_eq!((etat.as_str(), fait), ("actif", plus_tard));
}

#[tokio::test]
async fn g6b_reintegration_retablit_les_diffusions_sans_compte_suspendu() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let j = ent.aujourdhui_etablissement(etab).await.unwrap();
    let eleve = Uuid::new_v4();
    let p = Double::default();
    ent.conservation_declarer_sortie(etab, eleve, j, j + Days::new(40))
        .await
        .unwrap();
    ent.conservation_executer_sorties(etab, j, &p)
        .await
        .unwrap();
    assert_eq!((p.nb("diffusions"), p.nb("desactiver")), (1, 0));
    ent.conservation_reintegrer(etab, dir, DIR, eleve, "retour de l'élève", &p)
        .await
        .unwrap();
    assert_eq!(p.nb("reactiver"), 1);
}
