//! Socle 25, lot P13 (seconde partie) : recours contre un co-signataire solidaire (PAY-212, CF-73) et décès d'un co-signataire
//! (CF-98). Migration 8588. Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use super::*;
use crate::finances::{aujourd_hui, comptes_payeurs};
use crate::ref_commun::Acteur;
use crate::tests_paiements_p3::{compta, direction, famille, labo, Famille, PARENT};
use chrono::Duration;
use ent_types::paiements_plans::*;
use ent_types::paiements_recours::*;
use uuid::Uuid;

const ANNEE: &str = "2026-2027";

struct Scene {
    f: Famille,
    facture: Uuid,
    eleve: Uuid,
    pere: Uuid,
    mere: Uuid,
}

async fn regler(ent: &PgEnt, c: &LaboCast, v: bool) {
    let a = Acteur {
        etablissement_id: c.etablissement_id,
        user_id: c.direction.user_id,
        role: "direction",
    };
    ent.structure_parametre_definir(
        &a,
        "paiements.recours_cosignataire",
        serde_json::json!(v),
        None,
    )
    .await
    .unwrap();
}

async fn personne(ent: &PgEnt, etab: Uuid, prenom: &str) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, prenom) VALUES ($1, $2, 'Recours', $3)")
        .bind(id)
        .bind(etab)
        .bind(prenom)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    id
}

/// Foyer payeur (la mère) devant 300 € depuis 40 jours, contrat signé par les deux avec la clause donnée.
async fn scene(ent: &PgEnt, c: &LaboCast, clause: &str) -> Scene {
    let etab = c.etablissement_id;
    let jour = aujourd_hui();
    let f = famille(
        ent,
        c,
        c.parent_lea.user_id,
        &[(1, 100, jour + Duration::days(200))],
    )
    .await;
    let pool = ent.pool_verif();
    let (eleve, mere): (Uuid, Uuid) = sqlx::query_as(
        "SELECT eleve_id, personne_id FROM ent_eleve_lien WHERE etablissement_id = $1 AND foyer_id = $2",
    )
    .bind(etab)
    .bind(f.foyer)
    .fetch_one(pool)
    .await
    .unwrap();
    // La facture de l'année du contrat : 300 € échus il y a 40 jours, 100 € à venir (écrite en brouillon puis émise).
    let facture = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_fac_facture (id, etablissement_id, foyer_id, numero, libelle, statut, total_centimes, annee_scolaire) VALUES ($1,$2,$3,$4,'Scolarité','brouillon',40000,$5)")
        .bind(facture)
        .bind(etab)
        .bind(f.foyer)
        .bind(format!("R13-{}", &facture.simple().to_string()[..10]))
        .bind(ANNEE)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_fac_ligne (id, etablissement_id, facture_id, eleve_id, libelle, quantite, montant_unitaire_centimes) VALUES ($1, $2, $3, $4, 'Scolarité', 1, 40000)")
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(facture)
        .bind(eleve)
        .execute(pool)
        .await
        .unwrap();
    for (rang, montant, date) in [
        (1, 30_000i64, jour - Duration::days(40)),
        (2, 10_000, jour + Duration::days(60)),
    ] {
        sqlx::query("INSERT INTO ent_fac_echeance (id, etablissement_id, facture_id, rang, libelle, montant_centimes, date_echeance) VALUES ($1,$2,$3,$4,'Échéance',$5,$6)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(facture)
            .bind(rang)
            .bind(montant)
            .bind(date)
            .execute(pool)
            .await
            .unwrap();
    }
    sqlx::query("UPDATE ent_fac_facture SET statut = 'emise', emise_at = now() WHERE id = $1")
        .bind(facture)
        .execute(pool)
        .await
        .unwrap();
    let pere = personne(ent, etab, "Pere").await;
    let engagement = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_fin_engagement (id, etablissement_id, eleve_id, annee_scolaire, clause, maj_par) VALUES ($1, $2, $3, $4, $5, $6)")
        .bind(engagement)
        .bind(etab)
        .bind(eleve)
        .bind(ANNEE)
        .bind(clause)
        .bind(c.direction.user_id)
        .execute(pool)
        .await
        .unwrap();
    for p in [mere, pere] {
        sqlx::query("INSERT INTO ent_fin_engagement_signataire (etablissement_id, engagement_id, personne_id) VALUES ($1, $2, $3)")
            .bind(etab)
            .bind(engagement)
            .bind(p)
            .execute(pool)
            .await
            .unwrap();
    }
    Scene {
        f,
        facture,
        eleve,
        pere,
        mere,
    }
}

async fn mettre_en_demeure(ent: &PgEnt, c: &LaboCast, foyer: Uuid) {
    let etab = c.etablissement_id;
    let (gu, gr) = compta(c);
    let (vu, vr) = direction(c);
    let dos = ent
        .preparer_dossier_for_actor(
            etab,
            gu,
            gr,
            &PreparerDossierBody {
                foyer_id: foyer,
                nature: "mise_en_demeure".into(),
                pieces: None,
                note: None,
            },
        )
        .await
        .unwrap();
    ent.decider_dossier_for_actor(
        etab,
        vu,
        vr,
        dos.id,
        &MotifBody {
            motif: "Impayé persistant".into(),
        },
    )
    .await
    .unwrap();
    ent.envoyer_dossier_for_actor(
        etab,
        vu,
        vr,
        dos.id,
        &EnvoyerDossierBody {
            mode: "lrar".into(),
            reference: "LRAR 1A".into(),
        },
    )
    .await
    .unwrap();
}

fn demande(s: &Scene, personne: Uuid) -> ProposerRecoursBody {
    ProposerRecoursBody {
        foyer_id: s.f.foyer,
        eleve_id: s.eleve,
        annee_scolaire: ANNEE.into(),
        personne_id: personne,
    }
}

fn refus(r: Result<RecoursDto, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::ConflitDossier(_)))
}

#[tokio::test]
async fn recours_propose_decide_par_la_direction_et_avis_au_seul_montant() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (gu, gr) = compta(&c);
    let (vu, vr) = direction(&c);
    let parent = c.parent_lea.user_id;
    let s = scene(&ent, &c, "solidaire").await;

    // Désactivé par défaut.
    regler(&ent, &c, false).await;
    assert!(!ent.recours_for_actor(etab, gu, gr).await.unwrap().actif);
    assert!(refus(
        ent.proposer_recours_for_actor(etab, gu, gr, &demande(&s, s.pere))
            .await
    ));
    regler(&ent, &c, true).await;

    // Famille et professeur : rien.
    assert!(matches!(
        ent.recours_for_actor(etab, parent, PARENT).await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.proposer_recours_for_actor(etab, parent, PARENT, &demande(&s, s.pere))
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.proposer_recours_for_actor(etab, c.prof.user_id, "prof", &demande(&s, s.pere))
            .await,
        Err(EntDbError::Forbidden)
    ));

    // Jamais avant la mise en demeure.
    assert!(refus(
        ent.proposer_recours_for_actor(etab, gu, gr, &demande(&s, s.pere))
            .await
    ));
    mettre_en_demeure(&ent, &c, s.f.foyer).await;

    // Jamais contre le payeur lui-même.
    assert!(refus(
        ent.proposer_recours_for_actor(etab, gu, gr, &demande(&s, s.mere))
            .await
    ));

    let etat = ent.recours_for_actor(etab, gu, gr).await.unwrap();
    let cand = etat
        .candidats
        .iter()
        .find(|x| x.foyer_id == s.f.foyer)
        .expect("candidat proposé");
    assert_eq!(cand.personne_id, s.pere);
    assert_eq!(
        cand.montant_centimes, 30_000,
        "seule la part échue avant la mise en demeure"
    );

    let r = ent
        .proposer_recours_for_actor(etab, gu, gr, &demande(&s, s.pere))
        .await
        .unwrap();
    assert_eq!(r.statut, "propose");
    assert_eq!(r.montant_centimes, 30_000);
    assert!(
        r.avis.is_none(),
        "pas d'avis tant que la direction n'a pas décidé"
    );
    assert!(
        refus(
            ent.proposer_recours_for_actor(etab, gu, gr, &demande(&s, s.pere))
                .await
        ),
        "un seul recours vivant"
    );

    // La comptabilité ne décide pas ; la direction si, sur motif.
    let decision = DeciderRecoursBody {
        accepter: true,
        motif: "Contrat solidaire".into(),
    };
    assert!(matches!(
        ent.decider_recours_for_actor(etab, gu, gr, r.id, &decision)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(ent
        .decider_recours_for_actor(
            etab,
            vu,
            vr,
            r.id,
            &DeciderRecoursBody {
                accepter: true,
                motif: " ".into()
            }
        )
        .await
        .is_err());
    // Jamais d'avis sans décision.
    let avis = AviserRecoursBody {
        mode: "lrar".into(),
        reference: "LRAR 2B".into(),
    };
    assert!(refus(
        ent.aviser_recours_for_actor(etab, vu, vr, r.id, &avis)
            .await
    ));
    let d = ent
        .decider_recours_for_actor(etab, vu, vr, r.id, &decision)
        .await
        .unwrap();
    assert_eq!(d.statut, "decide");
    let texte = d.avis.clone().expect("texte de l'avis");
    assert!(texte.starts_with("Montant de la part impayée : 300,00 €. Période concernée : du "));
    assert!(
        !texte.contains("Testp") && !texte.contains("Foyer"),
        "ni élève ni foyer : {texte}"
    );

    // Surendettement du foyer payeur : gel.
    sqlx::query("INSERT INTO ent_pay_surendettement (id, etablissement_id, numero, foyer_id, commission, date_recevabilite, creance_centimes, nb_pieces, ouvert_par) VALUES ($1, $2, 900000 + floor(random()*90000)::bigint, $3, 'BdF', ent_aujourdhui_etab($2), 0, 0, $4)")
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(s.f.foyer)
        .bind(gu)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(refus(
        ent.aviser_recours_for_actor(etab, vu, vr, r.id, &avis)
            .await
    ));
    assert!(!ent
        .recours_for_actor(etab, gu, gr)
        .await
        .unwrap()
        .candidats
        .iter()
        .any(|x| x.foyer_id == s.f.foyer));
}

#[tokio::test]
async fn clause_non_solidaire_deuil_et_deces_ferment_le_recours() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (gu, gr) = compta(&c);
    let (vu, vr) = direction(&c);
    regler(&ent, &c, true).await;

    let n = scene(&ent, &c, "a_verifier").await;
    mettre_en_demeure(&ent, &c, n.f.foyer).await;
    assert!(
        refus(
            ent.proposer_recours_for_actor(etab, gu, gr, &demande(&n, n.pere))
                .await
        ),
        "aucune solidarité présumée"
    );

    // Une pièce passée en perte : aucun recours.
    let p = scene(&ent, &c, "solidaire").await;
    mettre_en_demeure(&ent, &c, p.f.foyer).await;
    sqlx::query("INSERT INTO ent_pay_creance_perte (id, etablissement_id, facture_id, montant_centimes, motif, decide_par) VALUES ($1, $2, $3, 30000, 'Perte', $4)")
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(p.facture)
        .bind(vu)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(refus(
        ent.proposer_recours_for_actor(etab, gu, gr, &demande(&p, p.pere))
            .await
    ));

    // Décès : le recours vivant s'annule, plus rien vers lui.
    let s = scene(&ent, &c, "solidaire").await;
    mettre_en_demeure(&ent, &c, s.f.foyer).await;
    let r = ent
        .proposer_recours_for_actor(etab, gu, gr, &demande(&s, s.pere))
        .await
        .unwrap();
    let deces = DecesCosignataireBody {
        personne_id: s.pere,
        date_deces: aujourd_hui(),
    };
    assert!(matches!(
        ent.constater_deces_cosignataire_for_actor(etab, c.parent_lea.user_id, PARENT, &deces)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(ent
        .constater_deces_cosignataire_for_actor(
            etab,
            gu,
            gr,
            &DecesCosignataireBody {
                personne_id: s.pere,
                date_deces: aujourd_hui() + Duration::days(1)
            }
        )
        .await
        .is_err());
    ent.constater_deces_cosignataire_for_actor(etab, gu, gr, &deces)
        .await
        .unwrap();
    assert!(ent
        .constater_deces_cosignataire_for_actor(etab, gu, gr, &deces)
        .await
        .is_err());
    let etat = ent.recours_for_actor(etab, gu, gr).await.unwrap();
    let apres = etat.recours.iter().find(|x| x.id == r.id).unwrap();
    assert_eq!(apres.statut, "annule");
    assert!(!etat.candidats.iter().any(|x| x.personne_id == s.pere));
    assert!(etat
        .cosignataires
        .iter()
        .any(|x| x.personne_id == s.pere && x.deces_le.is_some()));
    assert!(refus(
        ent.proposer_recours_for_actor(etab, gu, gr, &demande(&s, s.pere))
            .await
    ));
    assert!(ent
        .decider_recours_for_actor(
            etab,
            vu,
            vr,
            r.id,
            &DeciderRecoursBody {
                accepter: true,
                motif: "x".into()
            }
        )
        .await
        .is_err());

    // Un payeur décédé ne reçoit plus aucune notification de relance.
    let mut tx = ent.fin_tx(etab).await.unwrap();
    assert!(comptes_payeurs(&mut tx, etab, s.f.foyer)
        .await
        .unwrap()
        .contains(&c.parent_lea.user_id));
    drop(tx);
    sqlx::query("INSERT INTO ent_pay_cosignataire_deces (etablissement_id, personne_id, date_deces, constate_par) VALUES ($1, $2, ent_aujourdhui_etab($1), $3)")
        .bind(etab)
        .bind(s.mere)
        .bind(gu)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let mut tx = ent.fin_tx(etab).await.unwrap();
    assert!(comptes_payeurs(&mut tx, etab, s.f.foyer)
        .await
        .unwrap()
        .is_empty());
    drop(tx);
    // Le compte de labo sert à d'autres tests : on retire le constat posé sur lui.
    sqlx::query(
        "DELETE FROM ent_pay_cosignataire_deces WHERE etablissement_id = $1 AND personne_id = $2",
    )
    .bind(etab)
    .bind(s.mere)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    regler(&ent, &c, false).await;
}
