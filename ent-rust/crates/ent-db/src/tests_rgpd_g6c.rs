//! Socle 27, palier G6c : effacements accordés, registre des effacements, rejeu après restauration.

use super::*;
use crate::conservation_effacement::{ExecuteurEffacement, ObjetAEffacer, PortFuture};
use crate::conservation_moteur::{GelSaisie, GelSysteme, MotifGel};
use chrono::{Days, Utc};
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
    appels: Mutex<Vec<Uuid>>,
    en_panne: AtomicBool,
}

impl ExecuteurEffacement for Double {
    fn effacer<'a>(
        &'a self,
        _: &'a mut sqlx::PgConnection,
        _: Uuid,
        _: &'a str,
        _: &'a str,
        objet: Uuid,
    ) -> PortFuture<'a> {
        self.appels.lock().unwrap().push(objet);
        let panne = self.en_panne.load(Ordering::SeqCst);
        Box::pin(async move {
            if panne {
                Err("socle indisponible".into())
            } else {
                Ok(())
            }
        })
    }
}

impl Double {
    fn nb(&self, o: Uuid) -> usize {
        self.appels
            .lock()
            .unwrap()
            .iter()
            .filter(|x| **x == o)
            .count()
    }
}

async fn demande_effacement(ent: &PgEnt, cast: &LaboCast) -> Uuid {
    let etab = cast.etablissement_id;
    let j = ent.aujourdhui_etablissement(etab).await.unwrap();
    ent.droits_saisir_au_guichet(
        etab,
        cast.direction.user_id,
        DIR,
        crate::droits_demandes::SaisieDemande {
            canal: "courrier",
            recue_le: j,
            demandeur_compte_id: None,
            demandeur_personne_id: None,
            demandeur_nom_saisi: Some("Famille Granger"),
            demandeur_contact: Some("courrier postal"),
            qualite: "soi_meme",
            sujet_type: "eleve",
            sujet_id: Some(cast.eleve_lea_id),
            sujet_nom_saisi: None,
            droits: &["effacement"],
            perimetre_texte: Some("photos de l'élève"),
            perimetre_du: None,
            perimetre_au: None,
        },
    )
    .await
    .expect("saisie")
    .id
}

async fn accorder(ent: &PgEnt, cast: &LaboCast, demande: Uuid, decision: &str) {
    sqlx::query(
        "UPDATE rgp_demande_droit SET decision = $2, decide_le = now(), decide_par_compte_id = $3,
                motif_code = 'art17', motif_texte = 'décision de la direction'
          WHERE demande_id = $1 AND droit = 'effacement'",
    )
    .bind(demande)
    .bind(decision)
    .bind(cast.direction.user_id)
    .execute(ent.pool())
    .await
    .expect("décision");
}

/// G12 : aucune exécution sans la validation d'une personne habilitée (fiche de personne exigée).
async fn valider(ent: &PgEnt, cast: &LaboCast, demande: Uuid) -> usize {
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    sqlx::query(
        "INSERT INTO ent_personne (etablissement_id, nom, prenom, user_id)
         SELECT $1, 'Direction', 'Labo', $2
          WHERE NOT EXISTS (SELECT 1 FROM ent_personne WHERE etablissement_id = $1 AND user_id = $2)",
    )
    .bind(etab)
    .bind(dir)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    ent.conservation_valider_effacements(etab, dir, DIR, demande)
        .await
        .expect("validation")
}

fn objet(id: Uuid) -> ObjetAEffacer {
    ObjetAEffacer {
        categorie: "vie.pratique".into(),
        objet_type: "photo".into(),
        objet_id: id,
    }
}

#[tokio::test]
async fn g6c_effacement_seulement_si_accorde_puis_execution_idempotente() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let d = demande_effacement(&ent, &cast).await;
    let (o1, o2) = (Uuid::new_v4(), Uuid::new_v4());

    // Décision « en examen » ou « refusé » : rien n'est planifié.
    assert!(ent
        .conservation_planifier_effacements(etab, d, vec![objet(o1)])
        .await
        .is_err());
    accorder(&ent, &cast, d, "refuse").await;
    assert!(ent
        .conservation_planifier_effacements(etab, d, vec![objet(o1)])
        .await
        .is_err());
    // Demande inconnue, catégorie inconnue, liste vide : refus.
    assert!(ent
        .conservation_planifier_effacements(etab, Uuid::new_v4(), vec![objet(o1)])
        .await
        .is_err());
    accorder(&ent, &cast, d, "partiel").await;
    assert!(ent
        .conservation_planifier_effacements(etab, d, vec![])
        .await
        .is_err());
    let mut mauvais = objet(o1);
    mauvais.categorie = "inconnue.x".into();
    assert!(ent
        .conservation_planifier_effacements(etab, d, vec![mauvais])
        .await
        .is_err());

    assert_eq!(
        ent.conservation_planifier_effacements(etab, d, vec![objet(o1), objet(o2)])
            .await
            .unwrap(),
        2
    );
    assert_eq!(
        ent.conservation_planifier_effacements(etab, d, vec![objet(o1)])
            .await
            .unwrap(),
        0,
        "idempotent"
    );

    // Le gel de la demande elle-même (R-RG19) ne bloque pas l'effacement qu'elle a obtenu.
    let j = ent.aujourdhui_etablissement(etab).await.unwrap();
    ent.conservation_geler_systeme(
        etab,
        GelSysteme {
            objet_type: "photo".into(),
            objet_id: o1,
            motif: MotifGel::DemandeDroit,
            reference_id: Some(d),
            revue_le: j + Days::new(30),
        },
    )
    .await
    .unwrap();

    let p = Double::default();
    // G12 : préparé mais pas validé, rien ne s'exécute.
    let cr = ent
        .conservation_executer_effacements(etab, &p)
        .await
        .unwrap();
    assert_eq!((cr.executes, cr.echecs, cr.refuses_geles), (0, 0, 0));
    assert_eq!(valider(&ent, &cast, d).await, 2);
    p.en_panne.store(true, Ordering::SeqCst);
    let cr = ent
        .conservation_executer_effacements(etab, &p)
        .await
        .unwrap();
    assert_eq!((cr.executes, cr.echecs), (0, 2));
    p.en_panne.store(false, Ordering::SeqCst);
    let cr = ent
        .conservation_executer_effacements(etab, &p)
        .await
        .unwrap();
    assert_eq!(cr.executes, 2);
    // Rejouée : rien de plus.
    let cr = ent
        .conservation_executer_effacements(etab, &p)
        .await
        .unwrap();
    assert_eq!((cr.executes, cr.echecs, cr.refuses_geles), (0, 0, 0));
    assert_eq!(
        (p.nb(o1), p.nb(o2)),
        (2, 2),
        "un appel en panne, un appel réussi par objet"
    );

    let c = ent
        .conservation_compteurs_effacements(etab, cast.direction.user_id, DIR)
        .await
        .unwrap();
    assert!(c.executes >= 2);
    assert!(ent
        .conservation_compteurs_effacements(etab, cast.prof.user_id, "prof")
        .await
        .is_err());

    // La preuve ne se défait ni ne se supprime.
    assert!(sqlx::query(
        "UPDATE cons_effacement SET etat = 'a_executer', execute_le = NULL WHERE objet_id = $1"
    )
    .bind(o1)
    .execute(ent.pool())
    .await
    .is_err());
    assert!(
        sqlx::query("DELETE FROM cons_effacement WHERE objet_id = $1")
            .bind(o1)
            .execute(ent.pool())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn g6c_un_autre_gel_bloque_l_effacement_jusqu_a_sa_levee() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let d = demande_effacement(&ent, &cast).await;
    accorder(&ent, &cast, d, "accorde").await;
    let o = Uuid::new_v4();
    let j = ent.aujourdhui_etablissement(etab).await.unwrap();
    let gel = ent
        .conservation_geler(
            etab,
            dir,
            DIR,
            GelSaisie {
                objet_type: "photo".into(),
                objet_id: o,
                motif: MotifGel::Contentieux,
                reference_id: None,
                note: Some("litige en cours".into()),
                revue_le: j + Days::new(30),
            },
        )
        .await
        .unwrap();
    ent.conservation_planifier_effacements(etab, d, vec![objet(o)])
        .await
        .unwrap();
    valider(&ent, &cast, d).await;
    let p = Double::default();
    let cr = ent
        .conservation_executer_effacements(etab, &p)
        .await
        .unwrap();
    assert_eq!((cr.executes, cr.refuses_geles), (0, 1));
    assert_eq!(
        p.nb(o),
        0,
        "l'exécuteur n'est jamais appelé sur un objet gelé"
    );

    // Gel levé, effacement replanifié : exécuté.
    ent.conservation_lever_gel(etab, dir, DIR, gel.id, "litige clos")
        .await
        .unwrap();
    assert_eq!(
        ent.conservation_planifier_effacements(etab, d, vec![objet(o)])
            .await
            .unwrap(),
        1
    );
    valider(&ent, &cast, d).await;
    assert_eq!(
        ent.conservation_executer_effacements(etab, &p)
            .await
            .unwrap()
            .executes,
        1
    );
    assert_eq!(p.nb(o), 1);
}

#[tokio::test]
async fn g6c_rejeu_apres_restauration() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let d = demande_effacement(&ent, &cast).await;
    accorder(&ent, &cast, d, "accorde").await;
    let (ancien, recent) = (Uuid::new_v4(), Uuid::new_v4());
    let p = Double::default();
    ent.conservation_planifier_effacements(etab, d, vec![objet(ancien)])
        .await
        .unwrap();
    valider(&ent, &cast, d).await;
    ent.conservation_executer_effacements(etab, &p)
        .await
        .unwrap();
    let instant_restaure = Utc::now();
    tokio::time::sleep(std::time::Duration::from_millis(30)).await;
    ent.conservation_planifier_effacements(etab, d, vec![objet(recent)])
        .await
        .unwrap();
    valider(&ent, &cast, d).await;
    ent.conservation_executer_effacements(etab, &p)
        .await
        .unwrap();

    // Seul l'effacement postérieur à l'instant restauré est rejoué.
    let q = Double::default();
    assert_eq!(
        ent.conservation_rejouer_effacements(etab, instant_restaure, &q)
            .await
            .unwrap(),
        1
    );
    assert_eq!((q.nb(ancien), q.nb(recent)), (0, 1));
    // Échec du rejeu : erreur, la base ne doit pas être rouverte.
    q.en_panne.store(true, Ordering::SeqCst);
    assert!(ent
        .conservation_rejouer_effacements(etab, instant_restaure, &q)
        .await
        .is_err());
}

/// G6d : la garde du socle 13 voit les gels du 27, et le 27 voit les gels du 13.
#[tokio::test]
async fn g6d_gardes_gel_discipline_et_conservation_se_voient() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let eleve = cast.eleve_tom_id;
    let gele = || async {
        sqlx::query_scalar::<_, bool>("SELECT public.ent_dis_eleve_gele($1, $2)")
            .bind(etab)
            .bind(eleve)
            .fetch_one(ent.pool())
            .await
            .unwrap()
    };
    assert!(!gele().await);
    assert!(!ent.objet_gele(etab, "eleve", eleve).await.unwrap());
    let j = ent.aujourdhui_etablissement(etab).await.unwrap();
    let g = ent
        .conservation_geler(
            etab,
            dir,
            DIR,
            GelSaisie {
                objet_type: "eleve".into(),
                objet_id: eleve,
                motif: MotifGel::Signalement,
                reference_id: None,
                note: Some("signalement en cours".into()),
                revue_le: j + Days::new(30),
            },
        )
        .await
        .unwrap();
    assert!(
        gele().await,
        "la discipline n'efface rien pendant un gel du 27"
    );
    ent.conservation_lever_gel(etab, dir, DIR, g.id, "signalement clos")
        .await
        .unwrap();
    assert!(!gele().await);

    // Sens inverse : un gel de la discipline est vu par le moteur de conservation.
    ent.discipline_geler_for_actor(
        etab,
        dir,
        DIR,
        crate::discipline_d7::GelerDossier {
            eleve_id: eleve,
            motif: ent_discipline::MotifGel::Recours,
            reference: None,
            motivation: "recours contentieux de la famille".into(),
            debut: None,
            revue_le: None,
        },
    )
    .await
    .expect("gel discipline");
    assert!(
        ent.objet_gele(etab, "eleve", eleve).await.unwrap(),
        "un lot ne prendra pas cet élève"
    );
}

#[tokio::test]
async fn g6c_un_gel_disciplinaire_bloque_l_effacement() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let eleve = cast.eleve_tom_id;
    let d = demande_effacement(&ent, &cast).await;
    accorder(&ent, &cast, d, "accorde").await;
    ent.discipline_geler_for_actor(
        etab,
        dir,
        DIR,
        crate::discipline_d7::GelerDossier {
            eleve_id: eleve,
            motif: ent_discipline::MotifGel::Recours,
            reference: None,
            motivation: "recours contentieux de la famille".into(),
            debut: None,
            revue_le: None,
        },
    )
    .await
    .expect("gel discipline");
    let mut cible = objet(eleve);
    cible.objet_type = "eleve".into();
    ent.conservation_planifier_effacements(etab, d, vec![cible])
        .await
        .unwrap();
    valider(&ent, &cast, d).await;
    let p = Double::default();
    let cr = ent
        .conservation_executer_effacements(etab, &p)
        .await
        .unwrap();
    assert_eq!((cr.executes, cr.refuses_geles), (0, 1));
    assert_eq!(p.nb(eleve), 0);
}
