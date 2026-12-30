//! Socle 21, lot V8 « fin de période » : tests sur base (feature `labo`). Aucune horloge réelle : jours fixes de l'année
//! fictive du monde V1 (2031-2032 ; T1 du 2031-09-01 au 2031-12-20, arrêt des notes le 2031-12-05), instants fixes.

use super::*;
use crate::outbox::ConfigDistribution;
use crate::tests_evaluations::labo;
use crate::tests_evaluations_v1::{d, monde_v1, DIR, PROF, W};
use chrono::{DateTime, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_types::evaluations_v3::*;
use ent_types::evaluations_v8::*;
use uuid::Uuid;

fn jour() -> NaiveDate {
    d(2031, 11, 20)
}

fn a_midi(j: NaiveDate) -> DateTime<Utc> {
    j.and_hms_opt(12, 0, 0).unwrap().and_utc()
}

#[track_caller]
fn est_interdit<T: std::fmt::Debug>(r: Result<T, EntDbError>) {
    assert!(matches!(r, Err(EntDbError::Forbidden)), "{r:?}");
}

#[track_caller]
fn est_conflit<T: std::fmt::Debug>(r: Result<T, EntDbError>) {
    assert!(matches!(r, Err(EntDbError::ConflitDossier(_))), "{r:?}");
}

#[track_caller]
fn est_refus<T: std::fmt::Debug>(r: Result<T, EntDbError>) {
    assert!(matches!(r, Err(EntDbError::SaisieInvalide(_))), "{r:?}");
}

#[track_caller]
fn est_introuvable<T: std::fmt::Debug>(r: Result<T, EntDbError>) {
    assert!(
        matches!(r, Err(EntDbError::Domain(DomainError::NotFound))),
        "{r:?}"
    );
}

async fn creer(ent: &PgEnt, w: &W, prof: Uuid, cours: Uuid, titre: &str, date: NaiveDate) -> Uuid {
    ent.eva_v3_creer_evaluation_for_actor(
        w.etab,
        prof,
        PROF,
        jour(),
        a_midi(jour()),
        &CreerEvaluationV3Body {
            cours_id: cours,
            titre: titre.into(),
            date_eval: date,
            bareme_m: 20_000,
            coef_m: 1_000,
            comptage: None,
            hors_bareme_autorise: false,
            sous_matiere_id: None,
            restreinte_a: vec![],
            publication: None,
            publication_prevue_le: None,
            annoncee: false,
        },
    )
    .await
    .unwrap()
    .id
}

async fn saisir(ent: &PgEnt, w: &W, j: NaiveDate, ev: Uuid, eleve: Uuid, texte: &str) {
    let r = ent
        .eva_v3_saisir_lot_for_actor(
            w.etab,
            w.prof,
            PROF,
            j,
            &SaisieLotBody {
                cours_id: w.cours_maths,
                cellules: vec![CelluleSaisieDto {
                    evaluation_id: ev,
                    eleve_id: eleve,
                    texte: texte.into(),
                    version_attendue: None,
                    motif: None,
                }],
                origine: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(r.cellules[0].issue, "ecrit", "{:?}", r.cellules[0]);
}

async fn version_case(ent: &PgEnt, w: &W, ev: Uuid, eleve: Uuid) -> (i32, Option<i64>) {
    sqlx::query_as(
        "SELECT version, (valeur * 1000)::bigint FROM eva_resultat WHERE etablissement_id = $1 AND evaluation_id = $2 AND eleve_id = $3",
    )
    .bind(w.etab)
    .bind(ev)
    .bind(eleve)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap()
}

async fn etat_classe(ent: &PgEnt, w: &W, periode: Uuid) -> String {
    sqlx::query_scalar("SELECT etat FROM eva_periode_etat WHERE etablissement_id = $1 AND periode_id = $2 AND classe_id = $3")
        .bind(w.etab)
        .bind(periode)
        .bind(w.classe_a)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
}

async fn autre_prof(ent: &PgEnt, w: &W) -> Uuid {
    sqlx::query_scalar("SELECT prof_user_id FROM ent_service_enseignement WHERE etablissement_id = $1 AND cours_id = $2")
        .bind(w.etab)
        .bind(w.cours_fr)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
}

async fn arreter(ent: &PgEnt, w: &W, j: NaiveDate) -> Vec<GesteClasseDto> {
    ent.eva_v8_arreter_for_actor(
        w.etab,
        w.direction,
        DIR,
        a_midi(j),
        w.t1,
        &ArreterBody {
            classes: vec![w.classe_a],
        },
    )
    .await
    .unwrap()
}

async fn distribuer(ent: &PgEnt, etab: Uuid) {
    ent.distributeur(ConfigDistribution {
        taille_lot: 200,
        max_tentatives: 3,
        delai_base: std::time::Duration::ZERO,
        delai_max: std::time::Duration::ZERO,
        intervalle: std::time::Duration::from_millis(20),
        etablissement: Some(etab),
    })
    .distribuer_tout()
    .await
    .unwrap();
}

async fn notifs(ent: &PgEnt, etab: Uuid, user: Uuid, kind: &str) -> usize {
    ent.mes_notifications(etab, user, 200)
        .await
        .unwrap()
        .into_iter()
        .filter(|n| n.kind == kind)
        .count()
}

/// Arrêt (aperçu, publication de tout, instantané), correction directe et son effet, versions et écarts, réouverture
/// bornée puis refermée par le passage quotidien.
#[tokio::test]
async fn arret_publication_instantane_correction_et_reouverture() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let w = monde_v1(&ent, &cast).await;
    let [a, b, c] = [w.eleves_a[0], w.eleves_a[1], w.eleves_a[2]];
    let ev = creer(
        &ent,
        &w,
        w.prof,
        w.cours_maths,
        "Contrôle 1",
        d(2031, 10, 10),
    )
    .await;
    saisir(&ent, &w, jour(), ev, a, "12").await;
    saisir(&ent, &w, jour(), ev, b, "8").await;

    // Aperçu : une évaluation à publier, une case vide ; le professeur (non principal) ne le lit pas.
    let ap = ent
        .eva_v8_apercu_arret_for_actor(w.etab, w.direction, DIR, jour(), w.t1, w.classe_a)
        .await
        .unwrap();
    assert_eq!(
        (ap.etat.as_str(), ap.eleves, ap.a_publier, ap.cases_vides),
        ("ouverte", 3, 1, 1),
        "{ap:?}"
    );
    est_interdit(
        ent.eva_v8_apercu_arret_for_actor(w.etab, w.prof, PROF, jour(), w.t1, w.classe_a)
            .await,
    );
    // Classe d'une autre périodisation ou période inconnue.
    est_introuvable(
        ent.eva_v8_apercu_arret_for_actor(
            w.etab,
            w.direction,
            DIR,
            jour(),
            Uuid::new_v4(),
            w.classe_a,
        )
        .await,
    );

    // Arrêt : le professeur ne peut pas ; la direction arrête, tout est publié, version 1 de l'instantané.
    est_interdit(
        ent.eva_v8_arreter_for_actor(
            w.etab,
            w.prof,
            PROF,
            a_midi(jour()),
            w.t1,
            &ArreterBody {
                classes: vec![w.classe_a],
            },
        )
        .await,
    );
    est_refus(
        ent.eva_v8_arreter_for_actor(
            w.etab,
            w.direction,
            DIR,
            a_midi(jour()),
            w.t1,
            &ArreterBody { classes: vec![] },
        )
        .await,
    );
    let g = arreter(&ent, &w, jour()).await;
    assert_eq!(
        (g[0].publiees, g[0].instantane_version),
        (1, Some(1)),
        "{g:?}"
    );
    let (publiee, journal): (bool, i64) = sqlx::query_as(
        "SELECT e.publiee_le IS NOT NULL, (SELECT count(*) FROM eva_evaluation_publication_journal j
                                             WHERE j.evaluation_id = e.id AND j.action = 'publiee_auto_arret')
           FROM eva_evaluation e WHERE e.id = $1",
    )
    .bind(ev)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!(publiee && journal == 1, "publication à l'arrêt (R-V9)");
    assert_eq!(etat_classe(&ent, &w, w.t1).await, "notes_arretees");
    est_conflit(
        ent.eva_v8_arreter_for_actor(
            w.etab,
            w.direction,
            DIR,
            a_midi(jour()),
            w.t1,
            &ArreterBody {
                classes: vec![w.classe_a],
            },
        )
        .await,
    );

    // Instantané : 3 élèves ; celui sans note n'a qu'une ligne de moyenne générale (vide).
    let iv = ent
        .eva_v8_instantanes_for_actor(w.etab, w.direction, DIR, jour(), w.t1, w.classe_a)
        .await
        .unwrap();
    assert_eq!(iv.versions.len(), 1);
    assert!(iv.a_jour, "{iv:?}");
    assert_eq!(iv.versions[0].lignes, 5);
    let v1 = ent
        .eva_v8_instantane_for_actor(w.etab, w.direction, DIR, jour(), w.t1, w.classe_a, 1, None)
        .await
        .unwrap();
    let gen_b = v1
        .lignes
        .iter()
        .find(|l| l.eleve_id == b && l.nature == "moyenne_generale")
        .unwrap();
    assert_eq!(gen_b.valeur_m, Some(8_000));
    est_introuvable(
        ent.eva_v8_instantane_for_actor(
            w.etab,
            w.direction,
            DIR,
            jour(),
            w.t1,
            w.classe_a,
            9,
            None,
        )
        .await,
    );

    // Correction directe : effet affiché, seuil de 10 franchi, nouvelle version de l'instantané.
    let (vb, _) = version_case(&ent, &w, ev, b).await;
    est_refus(
        ent.eva_v8_corriger_for_actor(
            w.etab,
            w.direction,
            DIR,
            jour(),
            &CorrigerBody {
                evaluation_id: ev,
                eleve_id: b,
                version_attendue: Some(vb),
                statut: "note".into(),
                valeur_m: None,
                motif: "erreur de report".into(),
            },
        )
        .await,
    );
    est_interdit(
        ent.eva_v8_corriger_for_actor(
            w.etab,
            w.prof,
            PROF,
            jour(),
            &CorrigerBody {
                evaluation_id: ev,
                eleve_id: b,
                version_attendue: Some(vb),
                statut: "note".into(),
                valeur_m: Some(10_000),
                motif: "erreur de report".into(),
            },
        )
        .await,
    );
    let f = ent
        .eva_v8_corriger_for_actor(
            w.etab,
            w.direction,
            DIR,
            jour(),
            &CorrigerBody {
                evaluation_id: ev,
                eleve_id: b,
                version_attendue: Some(vb),
                statut: "note".into(),
                valeur_m: Some(10_000),
                motif: "erreur de report".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        (f.effet.matiere_avant_m, f.effet.matiere_apres_m),
        (Some(8_000), Some(10_000)),
        "{f:?}"
    );
    assert_eq!(f.effet.seuils_franchis_m, vec![10_000]);
    assert_eq!(f.instantane_version, Some(2));
    // Version périmée : conflit, rien n'est écrit.
    est_conflit(
        ent.eva_v8_corriger_for_actor(
            w.etab,
            w.direction,
            DIR,
            jour(),
            &CorrigerBody {
                evaluation_id: ev,
                eleve_id: b,
                version_attendue: Some(vb),
                statut: "note".into(),
                valeur_m: Some(11_000),
                motif: "erreur de report".into(),
            },
        )
        .await,
    );
    let v2 = ent
        .eva_v8_instantane_for_actor(
            w.etab,
            w.direction,
            DIR,
            jour(),
            w.t1,
            w.classe_a,
            2,
            Some(1),
        )
        .await
        .unwrap();
    assert_eq!(
        v2.ecarts.len(),
        2,
        "matière et générale de l'élève corrigé : {:?}",
        v2.ecarts
    );
    assert!(v2
        .ecarts
        .iter()
        .all(|e| e.eleve_id == b && e.avant_m == Some(8_000) && e.apres_m == Some(10_000)));
    // Reprise sans changement : aucune nouvelle version.
    let r = ent
        .eva_v8_reprendre_instantane_for_actor(
            w.etab,
            w.direction,
            DIR,
            w.t1,
            w.classe_a,
            &ReprendreInstantaneBody {
                motif: "vérification".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!((r.version, r.nouvelle), (2, false));
    // Journal des corrections : la correction directe, avec son motif ; réservé à la direction.
    let j = ent
        .eva_v8_journal_corrections_for_actor(w.etab, w.direction, DIR, w.t1, w.classe_a)
        .await
        .unwrap();
    assert_eq!(j.len(), 1, "{j:?}");
    assert_eq!(
        (
            j[0].valeur_avant_m,
            j[0].valeur_apres_m,
            j[0].motif.as_deref()
        ),
        (Some(8_000), Some(10_000), Some("erreur de report"))
    );
    est_interdit(
        ent.eva_v8_journal_corrections_for_actor(w.etab, w.prof, PROF, w.t1, w.classe_a)
            .await,
    );

    // Réouverture : motif et durée contrôlés ; la classe rouverte se saisit de nouveau.
    let corps = |motif: &str, jusqu_au: NaiveDate| RouvrirBody {
        classes: vec![w.classe_a],
        motif: motif.into(),
        jusqu_au,
        vers: None,
    };
    est_refus(
        ent.eva_v8_rouvrir_for_actor(
            w.etab,
            w.direction,
            DIR,
            jour(),
            w.t1,
            &corps("trop bref", jour() + chrono::Duration::days(3)),
        )
        .await,
    );
    est_refus(
        ent.eva_v8_rouvrir_for_actor(
            w.etab,
            w.direction,
            DIR,
            jour(),
            w.t1,
            &corps(
                "copies retrouvées au CDI",
                jour() + chrono::Duration::days(31),
            ),
        )
        .await,
    );
    est_interdit(
        ent.eva_v8_rouvrir_for_actor(
            w.etab,
            w.prof,
            PROF,
            jour(),
            w.t1,
            &corps(
                "copies retrouvées au CDI",
                jour() + chrono::Duration::days(3),
            ),
        )
        .await,
    );
    let ro = ent
        .eva_v8_rouvrir_for_actor(
            w.etab,
            w.direction,
            DIR,
            jour(),
            w.t1,
            &corps(
                "copies retrouvées au CDI",
                jour() + chrono::Duration::days(3),
            ),
        )
        .await
        .unwrap();
    assert_eq!(
        (ro[0].etat_avant.as_str(), ro[0].etat_apres.as_str()),
        ("notes_arretees", "ouverte")
    );
    assert_eq!(etat_classe(&ent, &w, w.t1).await, "ouverte");
    est_conflit(
        ent.eva_v8_rouvrir_for_actor(
            w.etab,
            w.direction,
            DIR,
            jour(),
            w.t1,
            &corps(
                "copies retrouvées au CDI",
                jour() + chrono::Duration::days(3),
            ),
        )
        .await,
    );
    saisir(&ent, &w, jour(), ev, c, "15").await;
    // Le passage avant le terme ne referme rien ; au lendemain du terme, la classe est de nouveau arrêtée et l'instantané
    // reprend une version (avec la note saisie pendant la réouverture).
    let b0 = ent
        .eva_v8_passage_au(
            w.etab,
            Some(jour() + chrono::Duration::days(3)),
            a_midi(jour()),
        )
        .await
        .unwrap();
    assert_eq!(b0.reouvertures_refermees, 0, "{b0:?}");
    let b1 = ent
        .eva_v8_passage_au(
            w.etab,
            Some(jour() + chrono::Duration::days(4)),
            a_midi(jour()),
        )
        .await
        .unwrap();
    assert_eq!(
        (b1.reouvertures_refermees, b1.instantanes),
        (1, 1),
        "{b1:?}"
    );
    assert_eq!(etat_classe(&ent, &w, w.t1).await, "notes_arretees");
    let b2 = ent
        .eva_v8_passage_au(
            w.etab,
            Some(jour() + chrono::Duration::days(4)),
            a_midi(jour()),
        )
        .await
        .unwrap();
    assert_eq!(b2.total(), 0, "idempotent : {b2:?}");
    let iv = ent
        .eva_v8_instantanes_for_actor(w.etab, w.direction, DIR, jour(), w.t1, w.classe_a)
        .await
        .unwrap();
    assert_eq!(iv.versions.len(), 3);
    assert_eq!(
        iv.versions[2].motif.as_deref(),
        Some("nouvel arrêt des notes")
    );
    let journal = ent
        .eva_v8_reouvertures_for_actor(w.etab, w.direction, DIR, jour(), w.t1, w.classe_a)
        .await
        .unwrap();
    assert_eq!(
        (journal.len(), journal[0].refermee_origine.as_deref()),
        (1, Some("auto"))
    );

    // Gardes de la base : instantané et journal en ajout seul.
    assert!(
        sqlx::query("DELETE FROM eva_reouverture WHERE etablissement_id = $1")
            .bind(w.etab)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    // Une réouverture refermée ne se rouvre pas et son motif ne se réécrit pas (la ligne existe : la garde agit vraiment).
    assert!(sqlx::query("UPDATE eva_reouverture SET refermee_le = NULL, refermee_origine = NULL WHERE etablissement_id = $1")
        .bind(w.etab)
        .execute(ent.pool_verif())
        .await
        .is_err());
    assert!(sqlx::query(
        "UPDATE eva_reouverture SET motif = 'motif réécrit après coup' WHERE etablissement_id = $1"
    )
    .bind(w.etab)
    .execute(ent.pool_verif())
    .await
    .is_err());
}

/// Demandes de correction du professeur, effet vu par la direction sans écrire, refus motivé, acceptation, retrait,
/// gardes de la base.
#[tokio::test]
async fn demandes_de_correction_effet_et_decision() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let w = monde_v1(&ent, &cast).await;
    let [a, _, c] = [w.eleves_a[0], w.eleves_a[1], w.eleves_a[2]];
    let ev = creer(
        &ent,
        &w,
        w.prof,
        w.cours_maths,
        "Contrôle 1",
        d(2031, 10, 10),
    )
    .await;
    saisir(&ent, &w, jour(), ev, a, "12").await;
    let (va, _) = version_case(&ent, &w, ev, a).await;
    let demande = |version_vue: i32, eleve: Uuid| DemanderCorrectionBody {
        evaluation_id: ev,
        eleve_id: eleve,
        version_vue,
        statut: "note".into(),
        valeur_m: Some(14_000),
        motif: "exercice 3 oublié au barème".into(),
    };
    // Période ouverte : la note se corrige dans la grille.
    est_conflit(
        ent.eva_v8_demander_correction_for_actor(w.etab, w.prof, PROF, jour(), &demande(va, a))
            .await,
    );
    arreter(&ent, &w, jour()).await;
    est_conflit(
        ent.eva_v8_demander_correction_for_actor(w.etab, w.prof, PROF, jour(), &demande(va + 1, a))
            .await,
    );
    est_refus(
        ent.eva_v8_demander_correction_for_actor(w.etab, w.prof, PROF, jour(), &demande(1, c))
            .await,
    );
    let autre = autre_prof(&ent, &w).await;
    est_interdit(
        ent.eva_v8_demander_correction_for_actor(w.etab, autre, PROF, jour(), &demande(va, a))
            .await,
    );
    est_refus(
        ent.eva_v8_demander_correction_for_actor(
            w.etab,
            w.prof,
            PROF,
            jour(),
            &DemanderCorrectionBody {
                valeur_m: Some(21_000),
                ..demande(va, a)
            },
        )
        .await,
    );
    let dm = ent
        .eva_v8_demander_correction_for_actor(w.etab, w.prof, PROF, jour(), &demande(va, a))
        .await
        .unwrap();
    assert_eq!(
        (dm.etat.as_str(), dm.valeur_proposee_m, dm.de_moi),
        ("en_attente", Some(14_000), true)
    );
    est_conflit(
        ent.eva_v8_demander_correction_for_actor(w.etab, w.prof, PROF, jour(), &demande(va, a))
            .await,
    );
    assert_eq!(
        ent.eva_v8_demandes_for_actor(w.etab, w.prof, PROF, false)
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(ent
        .eva_v8_demandes_for_actor(w.etab, autre, PROF, false)
        .await
        .unwrap()
        .is_empty());
    assert_eq!(
        ent.eva_v8_demandes_for_actor(w.etab, w.direction, DIR, false)
            .await
            .unwrap()
            .len(),
        1
    );

    // Effet : la direction voit 12 → 14, rien n'est écrit.
    est_interdit(
        ent.eva_v8_effet_demande_for_actor(w.etab, w.prof, PROF, jour(), dm.id)
            .await,
    );
    let e = ent
        .eva_v8_effet_demande_for_actor(w.etab, w.direction, DIR, jour(), dm.id)
        .await
        .unwrap();
    assert_eq!(
        (
            e.matiere_avant_m,
            e.matiere_apres_m,
            e.seuils_franchis_m.clone()
        ),
        (Some(12_000), Some(14_000), vec![14_000]),
        "{e:?}"
    );
    assert_eq!(
        version_case(&ent, &w, ev, a).await,
        (va, Some(12_000)),
        "simulation sans écriture"
    );

    // Décision : un refus est motivé ; l'acceptation écrit, garde l'effet, reversionne l'instantané.
    est_refus(
        ent.eva_v8_decider_for_actor(
            w.etab,
            w.direction,
            DIR,
            jour(),
            dm.id,
            &DeciderCorrectionBody {
                accepter: false,
                motif: None,
            },
        )
        .await,
    );
    est_interdit(
        ent.eva_v8_decider_for_actor(
            w.etab,
            w.prof,
            PROF,
            jour(),
            dm.id,
            &DeciderCorrectionBody {
                accepter: true,
                motif: None,
            },
        )
        .await,
    );
    let ok = ent
        .eva_v8_decider_for_actor(
            w.etab,
            w.direction,
            DIR,
            jour(),
            dm.id,
            &DeciderCorrectionBody {
                accepter: true,
                motif: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(
        (ok.etat.as_str(), ok.generale_apres_m),
        ("acceptee", Some(14_000)),
        "{ok:?}"
    );
    assert_eq!(version_case(&ent, &w, ev, a).await, (va + 1, Some(14_000)));
    est_conflit(
        ent.eva_v8_decider_for_actor(
            w.etab,
            w.direction,
            DIR,
            jour(),
            dm.id,
            &DeciderCorrectionBody {
                accepter: true,
                motif: None,
            },
        )
        .await,
    );
    let iv = ent
        .eva_v8_instantanes_for_actor(w.etab, w.direction, DIR, jour(), w.t1, w.classe_a)
        .await
        .unwrap();
    assert_eq!((iv.versions.len(), iv.a_jour), (2, true));
    assert_eq!(iv.versions[1].motif.as_deref(), Some("correction acceptée"));
    let j = ent
        .eva_v8_journal_corrections_for_actor(w.etab, w.direction, DIR, w.t1, w.classe_a)
        .await
        .unwrap();
    assert!(
        j[0].motif.as_deref().unwrap_or("").contains("acceptée"),
        "{j:?}"
    );

    // Une seconde demande, refusée ; une troisième, retirée par son auteur seulement.
    let d2 = ent
        .eva_v8_demander_correction_for_actor(
            w.etab,
            w.prof,
            PROF,
            jour(),
            &DemanderCorrectionBody {
                valeur_m: Some(15_000),
                ..demande(va + 1, a)
            },
        )
        .await
        .unwrap();
    let refusee = ent
        .eva_v8_decider_for_actor(
            w.etab,
            w.direction,
            DIR,
            jour(),
            d2.id,
            &DeciderCorrectionBody {
                accepter: false,
                motif: Some("barème déjà appliqué".into()),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        (refusee.etat.as_str(), refusee.decision_motif.as_deref()),
        ("refusee", Some("barème déjà appliqué"))
    );
    let d3 = ent
        .eva_v8_demander_correction_for_actor(w.etab, w.prof, PROF, jour(), &demande(va + 1, a))
        .await
        .unwrap();
    est_introuvable(
        ent.eva_v8_retirer_demande_for_actor(w.etab, w.direction, DIR, d3.id)
            .await,
    );
    ent.eva_v8_retirer_demande_for_actor(w.etab, w.prof, PROF, d3.id)
        .await
        .unwrap();
    est_conflit(
        ent.eva_v8_retirer_demande_for_actor(w.etab, w.prof, PROF, d3.id)
            .await,
    );
    assert_eq!(
        ent.eva_v8_demandes_for_actor(w.etab, w.prof, PROF, true)
            .await
            .unwrap()
            .len(),
        3
    );
    assert!(ent
        .eva_v8_demandes_for_actor(w.etab, w.prof, PROF, false)
        .await
        .unwrap()
        .is_empty());

    // L'avis de décision va au demandeur.
    distribuer(&ent, w.etab).await;
    assert_eq!(
        notifs(&ent, w.etab, w.prof, "evaluations_correction_decidee").await,
        2
    );

    // Gardes de la base : la demande ne se réécrit pas, une décision ne se reprend pas.
    assert!(
        sqlx::query("UPDATE eva_correction_demande SET motif = 'autre motif' WHERE id = $1")
            .bind(dm.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(sqlx::query(
        "UPDATE eva_correction_demande SET etat = 'refusee', decision_motif = 'non' WHERE id = $1"
    )
    .bind(dm.id)
    .execute(ent.pool_verif())
    .await
    .is_err());
    assert!(
        sqlx::query("DELETE FROM eva_correction_demande WHERE id = $1")
            .bind(dm.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
}

async fn regler(ent: &PgEnt, etab: Uuid, cle: &str, entier: Option<i64>, booleen: Option<bool>) {
    let kind = if entier.is_some() {
        "entier"
    } else {
        "booleen"
    };
    sqlx::query(
        "INSERT INTO ent_parametre (etablissement_id, cle, type_param, valeur_entier, valeur_booleen, version, socle_proprietaire)
         VALUES ($1, $2, $3, $4, $5, 1, 15)
         ON CONFLICT (etablissement_id, cle) DO UPDATE SET valeur_entier = $4, valeur_booleen = $5",
    )
    .bind(etab)
    .bind(cle)
    .bind(kind)
    .bind(entier)
    .bind(booleen)
    .execute(ent.pool_verif())
    .await
    .unwrap();
}
/// État de saisie, relances, rappels J-7 / J-2 (avis aux professeurs), arrêt automatique finalisé, rattrapage borné à la
/// veille du conseil, clôture automatique des appréciations.
#[tokio::test]
async fn pilotage_relances_rappels_rattrapage_et_cloture_auto() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let w = monde_v1(&ent, &cast).await;
    let [a, b, c] = [w.eleves_a[0], w.eleves_a[1], w.eleves_a[2]];
    let autre = autre_prof(&ent, &w).await;
    // Le professeur de maths est professeur principal de la classe A ; conseil le 2031-12-10.
    sqlx::query("UPDATE ent_service_enseignement SET professeur_principal = true WHERE etablissement_id = $1 AND cours_id = $2")
        .bind(w.etab)
        .bind(w.cours_maths)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query("UPDATE ent_periode SET date_conseil = '2031-12-10' WHERE id = $1")
        .bind(w.t1)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let ev = creer(
        &ent,
        &w,
        w.prof,
        w.cours_maths,
        "Contrôle 1",
        d(2031, 10, 10),
    )
    .await;
    saisir(&ent, &w, jour(), ev, a, "12").await;
    saisir(&ent, &w, jour(), ev, b, "9").await;

    // État de saisie : le PP le lit, l'autre professeur non.
    est_interdit(
        ent.eva_v8_etat_saisie_for_actor(w.etab, autre, PROF, jour(), w.t1, w.classe_a)
            .await,
    );
    let es = ent
        .eva_v8_etat_saisie_for_actor(w.etab, w.prof, PROF, jour(), w.t1, w.classe_a)
        .await
        .unwrap();
    assert_eq!(
        (
            es.eleves,
            es.cours.len(),
            es.cours_sans_evaluation,
            es.jours_avant_arret
        ),
        (3, 2, 1, Some(15)),
        "{es:?}"
    );
    let pm = es
        .professeurs
        .iter()
        .find(|p| p.prof_user_id == w.prof)
        .unwrap();
    assert_eq!(
        (pm.non_publiees, pm.cases_vides, pm.cours_sans_evaluation),
        (1, 1, 0),
        "{pm:?}"
    );
    let pf = es
        .professeurs
        .iter()
        .find(|p| p.prof_user_id == autre)
        .unwrap();
    assert_eq!(pf.cours_sans_evaluation, 1);
    assert!(
        pf.message.contains("1 cours sans évaluation"),
        "{}",
        pf.message
    );

    // Relances : une par professeur et par jour ; un professeur hors de la classe est refusé.
    est_refus(
        ent.eva_v8_relancer_for_actor(
            w.etab,
            w.direction,
            DIR,
            jour(),
            w.t1,
            w.classe_a,
            &RelancerBody {
                professeurs: vec![Uuid::new_v4()],
                message: None,
            },
        )
        .await,
    );
    let r = ent
        .eva_v8_relancer_for_actor(
            w.etab,
            w.direction,
            DIR,
            jour(),
            w.t1,
            w.classe_a,
            &relance_a_tous(),
        )
        .await
        .unwrap();
    assert_eq!(r.len(), 2, "{r:?}");
    assert!(ent
        .eva_v8_relancer_for_actor(
            w.etab,
            w.direction,
            DIR,
            jour(),
            w.t1,
            w.classe_a,
            &relance_a_tous()
        )
        .await
        .unwrap()
        .is_empty());
    let es = ent
        .eva_v8_etat_saisie_for_actor(w.etab, w.direction, DIR, jour(), w.t1, w.classe_a)
        .await
        .unwrap();
    assert!(es.professeurs.iter().all(|p| p.relance_aujourdhui));

    // Rappels coupés par l'établissement : rien à J-7.
    regler(
        &ent,
        w.etab,
        "evaluations.rappels_professeurs",
        None,
        Some(false),
    )
    .await;
    assert_eq!(
        ent.eva_v8_passage_au(w.etab, Some(d(2031, 11, 28)), a_midi(d(2031, 11, 28)))
            .await
            .unwrap()
            .rappels,
        0
    );
    regler(
        &ent,
        w.etab,
        "evaluations.rappels_professeurs",
        None,
        Some(true),
    )
    .await;
    // Rappels J-7 puis J-2, une fois par échéance.
    let j7 = ent
        .eva_v8_passage_au(w.etab, Some(d(2031, 11, 28)), a_midi(d(2031, 11, 28)))
        .await
        .unwrap();
    assert_eq!(j7.rappels, 2, "{j7:?}");
    assert_eq!(
        ent.eva_v8_passage_au(w.etab, Some(d(2031, 11, 29)), a_midi(d(2031, 11, 29)))
            .await
            .unwrap()
            .rappels,
        0
    );
    assert_eq!(
        ent.eva_v8_passage_au(w.etab, Some(d(2031, 12, 3)), a_midi(d(2031, 12, 3)))
            .await
            .unwrap()
            .rappels,
        2
    );
    let journal = ent
        .eva_v8_relances_for_actor(w.etab, w.direction, DIR, jour(), w.t1, w.classe_a)
        .await
        .unwrap();
    assert_eq!(
        journal
            .iter()
            .map(|r| r.nature.as_str())
            .collect::<Vec<_>>(),
        vec!["manuelle", "manuelle", "j7", "j7", "j2", "j2"]
    );
    distribuer(&ent, w.etab).await;
    assert_eq!(notifs(&ent, w.etab, w.prof, "evaluations_relance").await, 1);
    assert_eq!(
        notifs(&ent, w.etab, autre, "evaluations_rappel_saisie").await,
        2
    );

    // Arrêt automatique (V1) puis finalisation par le passage V8 : publication et instantané.
    assert_eq!(
        ent.eva_v1_arret_auto_au(w.etab, Some(d(2031, 12, 6)))
            .await
            .unwrap(),
        2,
        "classes A et D"
    );
    let fin = ent
        .eva_v8_passage_au(w.etab, Some(d(2031, 12, 6)), a_midi(d(2031, 12, 6)))
        .await
        .unwrap();
    assert_eq!((fin.publiees, fin.instantanes), (1, 2), "{fin:?}");

    // Rattrapage : au plus la veille du conseil, élève visible, droit de correction.
    let rat = |jusqu_au: NaiveDate| AutoriserRattrapageBody {
        evaluation_id: ev,
        eleve_id: c,
        jusqu_au,
        motif: "absent justifié".into(),
    };
    est_refus(
        ent.eva_v8_autoriser_rattrapage_for_actor(
            w.etab,
            w.direction,
            DIR,
            d(2031, 12, 6),
            &rat(d(2031, 12, 10)),
        )
        .await,
    );
    est_refus(
        ent.eva_v8_autoriser_rattrapage_for_actor(
            w.etab,
            w.direction,
            DIR,
            d(2031, 12, 6),
            &rat(d(2031, 12, 5)),
        )
        .await,
    );
    est_interdit(
        ent.eva_v8_autoriser_rattrapage_for_actor(
            w.etab,
            w.prof,
            PROF,
            d(2031, 12, 6),
            &rat(d(2031, 12, 9)),
        )
        .await,
    );
    ent.eva_v8_autoriser_rattrapage_for_actor(
        w.etab,
        w.direction,
        DIR,
        d(2031, 12, 6),
        &rat(d(2031, 12, 9)),
    )
    .await
    .unwrap();

    // Fermeture à la main (0) : rien ne se ferme, même la veille du conseil.
    regler(
        &ent,
        w.etab,
        "evaluations.cloture_appreciations_jours",
        Some(0),
        None,
    )
    .await;
    assert_eq!(
        ent.eva_v8_passage_au(w.etab, Some(d(2031, 12, 9)), a_midi(d(2031, 12, 9)))
            .await
            .unwrap()
            .appreciations_closes,
        0
    );
    regler(
        &ent,
        w.etab,
        "evaluations.cloture_appreciations_jours",
        Some(1),
        None,
    )
    .await;
    // Clôture automatique des appréciations la veille du conseil.
    assert_eq!(
        ent.eva_v8_passage_au(w.etab, Some(d(2031, 12, 8)), a_midi(d(2031, 12, 8)))
            .await
            .unwrap()
            .appreciations_closes,
        0
    );
    let veille = ent
        .eva_v8_passage_au(w.etab, Some(d(2031, 12, 9)), a_midi(d(2031, 12, 9)))
        .await
        .unwrap();
    assert_eq!(veille.appreciations_closes, 2, "{veille:?}");
    assert_eq!(etat_classe(&ent, &w, w.t1).await, "appreciations_closes");
    // Après le conseil, plus de rattrapage.
    ent.eva_v1_changer_etat_periode_for_actor(
        w.etab,
        w.direction,
        DIR,
        w.t1,
        w.classe_a,
        "conseil_tenu",
        None,
        None,
    )
    .await
    .unwrap();
    est_conflit(
        ent.eva_v8_autoriser_rattrapage_for_actor(
            w.etab,
            w.direction,
            DIR,
            d(2031, 12, 9),
            &rat(d(2031, 12, 9)),
        )
        .await,
    );
}

/// Contrôle de 3ᵉ : la dernière période d'une classe de 3ᵉ ne se clôt pas tant qu'un enseignement obligatoire n'a pas
/// de moyenne annuelle ; une dispense l'excuse ; hors 3ᵉ, rien ne bloque.
#[tokio::test]
async fn controle_3e_bloque_la_cloture_de_la_derniere_periode() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let w = monde_v1(&ent, &cast).await;
    let niveau = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_niveau (id, etablissement_id, code, libelle) VALUES ($1, $2, $3, '3e')",
    )
    .bind(niveau)
    .bind(w.etab)
    .bind("3E")
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query("UPDATE ent_classe SET niveau_id = $2 WHERE id = $1")
        .bind(w.classe_a)
        .bind(niveau)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let ev = creer(
        &ent,
        &w,
        w.prof,
        w.cours_maths,
        "Contrôle 1",
        d(2031, 10, 10),
    )
    .await;
    for e in &w.eleves_a {
        saisir(&ent, &w, jour(), ev, *e, "12").await;
    }
    // T1 n'est pas la dernière période : contrôle non applicable.
    let t1 = ent
        .eva_v8_controle_3e_for_actor(w.etab, w.direction, DIR, jour(), w.t1, w.classe_a)
        .await
        .unwrap();
    assert!(!t1.applicable && t1.cloture_permise);
    // T2 : les maths ont une moyenne annuelle (T1), pas le français.
    let t2 = ent
        .eva_v8_controle_3e_for_actor(w.etab, w.direction, DIR, jour(), w.t2, w.classe_a)
        .await
        .unwrap();
    assert!(t2.applicable && !t2.cloture_permise, "{t2:?}");
    assert_eq!(t2.manques.len(), 3, "{t2:?}");
    assert!(t2.manques.iter().all(|m| m.matiere_id == w.francais));
    for cible in ["notes_arretees", "appreciations_closes", "conseil_tenu"] {
        ent.eva_v1_changer_etat_periode_for_actor(
            w.etab,
            w.direction,
            DIR,
            w.t2,
            w.classe_a,
            cible,
            None,
            None,
        )
        .await
        .unwrap();
    }
    est_interdit(
        ent.eva_v8_clore_periode_for_actor(w.etab, w.prof, PROF, w.t2, w.classe_a)
            .await,
    );
    est_conflit(
        ent.eva_v8_clore_periode_for_actor(w.etab, w.direction, DIR, w.t2, w.classe_a)
            .await,
    );
    // Une dispense de français pour chacun l'excuse (R-03 : dispense réglementaire, aucune moyenne attendue).
    for e in &w.eleves_a {
        sqlx::query(
            "INSERT INTO eva_dispense_port (id, etablissement_id, eleve_id, matiere_id, nature, du, saisi_par)
             VALUES ($1, $2, $3, $4, 'dispense', '2031-09-01', $5)",
        )
        .bind(Uuid::new_v4())
        .bind(w.etab)
        .bind(e)
        .bind(w.francais)
        .bind(w.direction)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    }
    let g = ent
        .eva_v8_clore_periode_for_actor(w.etab, w.direction, DIR, w.t2, w.classe_a)
        .await
        .unwrap();
    assert_eq!(g.etat, "close");
    est_conflit(
        ent.eva_v8_clore_periode_for_actor(w.etab, w.direction, DIR, w.t2, w.classe_a)
            .await,
    );
    // La classe D (sans niveau) n'est pas concernée.
    let dd = ent
        .eva_v8_controle_3e_for_actor(w.etab, w.direction, DIR, jour(), w.t2, w.classe_d)
        .await
        .unwrap();
    assert!(!dd.applicable);
}

/// Attente CONDITIONNELLE (jamais un délai pris pour une preuve) : une autre session est bloquée par la session `pid`.
/// Échoue après 30 s.
async fn attendre_bloquee_par(pool: &sqlx::PgPool, pid: i32) {
    let debut = std::time::Instant::now();
    loop {
        let bloquee: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE $1 = ANY (pg_blocking_pids(pid)))",
        )
        .bind(pid)
        .fetch_one(pool)
        .await
        .unwrap();
        if bloquee {
            return;
        }
        assert!(
            debut.elapsed() < std::time::Duration::from_secs(30),
            "aucune session bloquée par {pid}"
        );
        // Cadence de la sonde seulement (la condition observée fait foi, pas ce délai).
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
}

/// Session qui tient le verrou exclusif de l'état de la classe A pour T1 (comme un geste de période concurrent).
async fn tenir_etat_classe(
    ent: &PgEnt,
    w: &W,
) -> (sqlx::Transaction<'static, sqlx::Postgres>, i32) {
    let mut h = ent.pool_verif().begin().await.unwrap();
    let pid: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
        .fetch_one(&mut *h)
        .await
        .unwrap();
    sqlx::query("SELECT 1 FROM eva_periode_etat WHERE etablissement_id = $1 AND periode_id = $2 AND classe_id = $3 FOR UPDATE")
        .bind(w.etab)
        .bind(w.t1)
        .bind(w.classe_a)
        .execute(&mut *h)
        .await
        .unwrap();
    (h, pid)
}

/// M1 : deux corrections simultanées dans la même classe passent toutes deux (verrou exclusif pris d'emblée, sans
/// passage d'un verrou partagé à un verrou exclusif) ; une correction qui croise la clôture de la période est refusée,
/// la fenêtre étant décidée sur l'état lu sous verrou.
#[tokio::test]
async fn correction_decidee_sous_verrou_de_la_classe() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let w = monde_v1(&ent, &cast).await;
    let [a, b] = [w.eleves_a[0], w.eleves_a[1]];
    let ev = creer(
        &ent,
        &w,
        w.prof,
        w.cours_maths,
        "Contrôle 1",
        d(2031, 10, 10),
    )
    .await;
    saisir(&ent, &w, jour(), ev, a, "12").await;
    saisir(&ent, &w, jour(), ev, b, "8").await;
    arreter(&ent, &w, jour()).await;
    let corps = |eleve: Uuid, version: i32, valeur_m: i64| CorrigerBody {
        evaluation_id: ev,
        eleve_id: eleve,
        version_attendue: Some(version),
        statut: "note".into(),
        valeur_m: Some(valeur_m),
        motif: "erreur de report".into(),
    };

    // Deux corrections concurrentes (deux élèves, même classe) : aucune ne tombe en interblocage.
    let (va, _) = version_case(&ent, &w, ev, a).await;
    let (vb, _) = version_case(&ent, &w, ev, b).await;
    let (ca, cb) = (corps(a, va, 13_000), corps(b, vb, 9_000));
    let (ra, rb) = tokio::join!(
        ent.eva_v8_corriger_for_actor(w.etab, w.direction, DIR, jour(), &ca),
        ent.eva_v8_corriger_for_actor(w.etab, w.direction, DIR, jour(), &cb),
    );
    let (ra, rb) = (ra.unwrap(), rb.unwrap());
    let mut versions = vec![ra.instantane_version, rb.instantane_version];
    versions.sort();
    assert_eq!(
        versions,
        vec![Some(2), Some(3)],
        "chaque correction reversionne, numérotation sérialisée"
    );

    // Clôture concurrente : la session tient l'état, passe la classe en « close » et ne valide qu'une fois la
    // correction bloquée sur ce verrou ; la correction relit l'état sous verrou et est refusée.
    for cible in ["appreciations_closes", "conseil_tenu"] {
        ent.eva_v1_changer_etat_periode_for_actor(
            w.etab,
            w.direction,
            DIR,
            w.t1,
            w.classe_a,
            cible,
            None,
            None,
        )
        .await
        .unwrap();
    }
    let (va, _) = version_case(&ent, &w, ev, a).await;
    let (mut h, pid) = tenir_etat_classe(&ent, &w).await;
    sqlx::query(
        "UPDATE eva_periode_etat SET etat = 'close', origine = 'geste', modifie_par = $4, motif = 'clôture concurrente'
          WHERE etablissement_id = $1 AND periode_id = $2 AND classe_id = $3",
    )
    .bind(w.etab)
    .bind(w.t1)
    .bind(w.classe_a)
    .bind(w.direction)
    .execute(&mut *h)
    .await
    .unwrap();
    let cc = corps(a, va, 15_000);
    let (r, ()) = tokio::join!(
        ent.eva_v8_corriger_for_actor(w.etab, w.direction, DIR, jour(), &cc),
        async {
            attendre_bloquee_par(ent.pool_verif(), pid).await;
            h.commit().await.unwrap();
        }
    );
    est_conflit(r);
    assert_eq!(
        version_case(&ent, &w, ev, a).await,
        (va, Some(13_000)),
        "rien n'est écrit dans la période close"
    );
    let iv = ent
        .eva_v8_instantanes_for_actor(w.etab, w.direction, DIR, jour(), w.t1, w.classe_a)
        .await
        .unwrap();
    assert_eq!(iv.versions.len(), 3);
}

/// M2 : le passage quotidien revérifie sous le verrou la condition qui a fait choisir une classe. Une classe arrêtée
/// sans instantané, rouverte entre la lecture de la liste et le verrou, n'est ni publiée ni figée ; l'autre classe est
/// finalisée normalement.
#[tokio::test]
async fn passage_reverifie_sous_verrou() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let w = monde_v1(&ent, &cast).await;
    let ev = creer(
        &ent,
        &w,
        w.prof,
        w.cours_maths,
        "Contrôle 1",
        d(2031, 10, 10),
    )
    .await;
    saisir(&ent, &w, jour(), ev, w.eleves_a[0], "12").await;
    assert_eq!(
        ent.eva_v1_arret_auto_au(w.etab, Some(d(2031, 12, 6)))
            .await
            .unwrap(),
        2,
        "classes A et D"
    );

    // La session tient l'état de la classe A et la rouvre ; elle ne valide qu'une fois le passage bloqué sur ce verrou
    // (le passage a donc lu sa liste avant la réouverture).
    let (mut h, pid) = tenir_etat_classe(&ent, &w).await;
    sqlx::query(
        "UPDATE eva_periode_etat SET etat = 'ouverte', origine = 'geste', modifie_par = $4, motif = 'réouverture concurrente'
          WHERE etablissement_id = $1 AND periode_id = $2 AND classe_id = $3",
    )
    .bind(w.etab)
    .bind(w.t1)
    .bind(w.classe_a)
    .bind(w.direction)
    .execute(&mut *h)
    .await
    .unwrap();
    let (bilan, ()) = tokio::join!(
        ent.eva_v8_passage_au(w.etab, Some(d(2031, 12, 6)), a_midi(d(2031, 12, 6))),
        async {
            attendre_bloquee_par(ent.pool_verif(), pid).await;
            h.commit().await.unwrap();
        }
    );
    let bilan = bilan.unwrap();
    assert_eq!(
        (bilan.instantanes, bilan.publiees, bilan.classes_en_echec),
        (1, 0, 0),
        "classe D seule : {bilan:?}"
    );
    assert_eq!(etat_classe(&ent, &w, w.t1).await, "ouverte");
    let (publiee, instantanes): (bool, i64) = sqlx::query_as(
        "SELECT (SELECT publiee_le IS NOT NULL FROM eva_evaluation WHERE id = $1),
                (SELECT count(*) FROM eva_instantane WHERE etablissement_id = $2 AND periode_id = $3 AND classe_id = $4)",
    )
    .bind(ev)
    .bind(w.etab)
    .bind(w.t1)
    .bind(w.classe_a)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!(
        !publiee && instantanes == 0,
        "classe rouverte : ni publication ni instantané pendant la réouverture"
    );
}

/// Moyenne générale du dernier instantané d'une classe.
async fn moyenne_arretee(ent: &PgEnt, w: &W, classe: Uuid, eleve: Uuid) -> Option<i64> {
    sqlx::query_scalar(
        "SELECT (l.valeur_affichee * 1000)::bigint FROM eva_instantane_ligne l
           JOIN eva_instantane i ON i.id = l.instantane_id
          WHERE l.etablissement_id = $1 AND i.classe_id = $2 AND l.eleve_id = $3 AND l.nature = 'moyenne_generale'
          ORDER BY i.version DESC LIMIT 1",
    )
    .bind(w.etab)
    .bind(classe)
    .bind(eleve)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap()
}

/// Moyenne générale que voit la famille, et qu'imprime le bulletin : évaluations publiées seulement.
async fn moyenne_publiee(ent: &PgEnt, w: &W, eleve: Uuid) -> Option<i64> {
    let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), w.etab)
        .await
        .unwrap();
    crate::evaluations_v1::moyennes_tx(&mut tx, w.etab, eleve, w.t1, true)
        .await
        .unwrap()
        .generale
        .affichee_m
}

fn relance_a_tous() -> RelancerBody {
    RelancerBody {
        professeurs: vec![],
        message: None,
    }
}

async fn publiee(ent: &PgEnt, ev: Uuid) -> bool {
    sqlx::query_scalar("SELECT publiee_le IS NOT NULL FROM eva_evaluation WHERE id = $1")
        .bind(ev)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
}

/// Contre-revue V8, E1 : une évaluation dont le public réunit deux classes (élève de D inclus dans le cours de A) n'est
/// pas publiée par l'arrêt de A, D étant encore ouverte ; l'aperçu le dit ; l'arrêt de D, dernière classe, la publie.
#[tokio::test]
async fn e1_evaluation_partagee_publiee_a_l_arret_de_la_derniere_classe() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let w = monde_v1(&ent, &cast).await;
    let inclus = w.eleves_d[0];
    sqlx::query(
        "INSERT INTO ent_cours_membre (id, etablissement_id, cours_id, eleve_id, nature, motif_code, du)
         VALUES ($1, $2, $3, $4, 'inclusion', 'ulis', '2031-09-01')",
    )
    .bind(Uuid::new_v4())
    .bind(w.etab)
    .bind(w.cours_maths)
    .bind(inclus)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let partagee = creer(
        &ent,
        &w,
        w.prof,
        w.cours_maths,
        "Contrôle partagé",
        d(2031, 10, 10),
    )
    .await;
    saisir(&ent, &w, jour(), partagee, w.eleves_a[0], "12").await;
    saisir(&ent, &w, jour(), partagee, inclus, "9").await;
    // (Une évaluation propre à une classe reste publiée par l'arrêt de sa classe : premier scénario du fichier.)

    let ap = ent
        .eva_v8_apercu_arret_for_actor(w.etab, w.direction, DIR, jour(), w.t1, w.classe_a)
        .await
        .unwrap();
    let ligne = ap
        .evaluations
        .iter()
        .find(|e| e.evaluation_id == partagee)
        .unwrap();
    assert!(ligne.a_publier && ligne.attend_autres_classes, "{ap:?}");
    assert!(
        ap.avertissements.iter().any(|a| a.contains("partagée")),
        "{ap:?}"
    );

    let g = arreter(&ent, &w, jour()).await;
    assert!(
        !publiee(&ent, partagee).await,
        "les familles de D ne voient pas la note avant l'arrêt de D : {g:?}"
    );
    assert_eq!(
        moyenne_arretee(&ent, &w, w.classe_a, w.eleves_a[0]).await,
        moyenne_publiee(&ent, &w, w.eleves_a[0]).await
    );
    let g = ent
        .eva_v8_arreter_for_actor(
            w.etab,
            w.direction,
            DIR,
            a_midi(jour()),
            w.t1,
            &ArreterBody {
                classes: vec![w.classe_d],
            },
        )
        .await
        .unwrap();
    assert!(
        publiee(&ent, partagee).await,
        "dernière classe arrêtée : publication (R-V9) : {g:?}"
    );
    // La classe A, arrêtée la première, a son instantané repris : sa moyenne arrêtée est de nouveau celle des familles.
    assert_eq!(
        moyenne_arretee(&ent, &w, w.classe_a, w.eleves_a[0]).await,
        moyenne_publiee(&ent, &w, w.eleves_a[0]).await
    );
    assert_eq!(g[0].publiees, 1, "{g:?}");
}

/// Contre-revue V8, M3 : une classe au « conseil tenu » ne se rouvre pas par V8 (l'échéance ne saurait y revenir) ;
/// depuis « appréciations closes », oui.
#[tokio::test]
async fn m3_pas_de_reouverture_depuis_le_conseil_tenu() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let w = monde_v1(&ent, &cast).await;
    for classe in [w.classe_a, w.classe_d] {
        for cible in ["notes_arretees", "appreciations_closes"] {
            ent.eva_v1_changer_etat_periode_for_actor(
                w.etab,
                w.direction,
                DIR,
                w.t1,
                classe,
                cible,
                None,
                None,
            )
            .await
            .unwrap();
        }
    }
    ent.eva_v1_changer_etat_periode_for_actor(
        w.etab,
        w.direction,
        DIR,
        w.t1,
        w.classe_a,
        "conseil_tenu",
        None,
        None,
    )
    .await
    .unwrap();
    let corps = |classe: Uuid| RouvrirBody {
        classes: vec![classe],
        motif: "copies retrouvées au CDI".into(),
        jusqu_au: jour() + chrono::Duration::days(3),
        vers: None,
    };
    est_conflit(
        ent.eva_v8_rouvrir_for_actor(w.etab, w.direction, DIR, jour(), w.t1, &corps(w.classe_a))
            .await,
    );
    assert_eq!(etat_classe(&ent, &w, w.t1).await, "conseil_tenu");
    let ro = ent
        .eva_v8_rouvrir_for_actor(w.etab, w.direction, DIR, jour(), w.t1, &corps(w.classe_d))
        .await
        .unwrap();
    assert_eq!(ro[0].etat_avant, "appreciations_closes");
}

/// PE01 : à l'arrêt automatique (ici le terme d'une réouverture), une évaluation « en cours de correction » reste
/// cachée aux familles.
#[tokio::test]
async fn l_arret_automatique_ne_publie_pas_une_evaluation_en_correction() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let w = monde_v1(&ent, &cast).await;
    arreter(&ent, &w, jour()).await;
    let corps = RouvrirBody {
        classes: vec![w.classe_a],
        motif: "copies retrouvées au CDI".into(),
        jusqu_au: jour() + chrono::Duration::days(3),
        vers: None,
    };
    ent.eva_v8_rouvrir_for_actor(w.etab, w.direction, DIR, jour(), w.t1, &corps)
        .await
        .unwrap();
    let ev = creer(
        &ent,
        &w,
        w.prof,
        w.cours_maths,
        "Contrôle à revoir",
        d(2031, 10, 10),
    )
    .await;
    saisir(&ent, &w, jour(), ev, w.eleves_a[0], "12").await;
    sqlx::query("UPDATE eva_evaluation SET en_cours_de_correction = true WHERE id = $1")
        .bind(ev)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let b = ent
        .eva_v8_passage_au(
            w.etab,
            Some(jour() + chrono::Duration::days(4)),
            a_midi(jour()),
        )
        .await
        .unwrap();
    assert_eq!((b.reouvertures_refermees, b.publiees), (1, 0), "{b:?}");
    let cachee: bool =
        sqlx::query_scalar("SELECT publiee_le IS NULL FROM eva_evaluation WHERE id = $1")
            .bind(ev)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert!(cachee);
}

/// Une évaluation retirée ou « en cours de correction » n'est pas publiée par l'arrêt et ne compte pas : la moyenne
/// arrêtée est celle que la famille voit et que le bulletin imprime.
#[tokio::test]
async fn la_moyenne_arretee_est_celle_du_bulletin_sans_les_evaluations_cachees() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let w = monde_v1(&ent, &cast).await;
    let eleve = w.eleves_a[0];
    let mut ids = Vec::new();
    for (titre, jour_eval, note) in [
        ("Contrôle montré", d(2031, 10, 10), "12"),
        ("Contrôle retiré", d(2031, 10, 11), "2"),
        ("Copies à finir", d(2031, 10, 12), "4"),
    ] {
        let ev = creer(&ent, &w, w.prof, w.cours_maths, titre, jour_eval).await;
        saisir(&ent, &w, jour(), ev, eleve, note).await;
        ids.push(ev);
    }
    sqlx::query(
        "UPDATE eva_evaluation SET retiree_le = now(), retiree_par = cree_par WHERE id = $1",
    )
    .bind(ids[1])
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query("UPDATE eva_evaluation SET en_cours_de_correction = true WHERE id = $1")
        .bind(ids[2])
        .execute(ent.pool_verif())
        .await
        .unwrap();

    let apercu = ent
        .eva_v8_apercu_arret_for_actor(w.etab, w.direction, DIR, jour(), w.t1, w.classe_a)
        .await
        .unwrap();
    assert_eq!(apercu.a_publier, 1, "{apercu:?}");
    for titre in ["Contrôle retiré", "Copies à finir"] {
        assert!(
            apercu.avertissements.iter().any(|a| a.contains(titre)),
            "{:?}",
            apercu.avertissements
        );
    }
    arreter(&ent, &w, jour()).await;

    let cachees: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM eva_evaluation WHERE id = ANY($1) AND publiee_le IS NULL",
    )
    .bind(&ids[1..])
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(cachees, 2);
    assert_eq!(
        moyenne_arretee(&ent, &w, w.classe_a, eleve).await,
        Some(12_000)
    );
    // Le calcul du bulletin : le même moteur, sur les seules évaluations publiées.
    assert_eq!(moyenne_publiee(&ent, &w, eleve).await, Some(12_000));

    // Publier après l'arrêt est une correction : refusé au professeur, motif obligatoire pour la direction, puis
    // l'instantané est repris.
    let publier = |acteur: Uuid, role: &'static str, motif: Option<&'static str>| {
        let ent = &ent;
        let (etab, ev) = (w.etab, ids[2]);
        async move {
            let body = PublierV3Body {
                action: "maintenant".into(),
                prevue_le: None,
                prevue_locale: None,
                motif: motif.map(str::to_string),
            };
            ent.eva_v3_publier_for_actor(etab, acteur, role, jour(), a_midi(jour()), ev, &body)
                .await
        }
    };
    assert!(publier(w.prof, PROF, Some("copies rendues")).await.is_err());
    assert!(publier(w.direction, DIR, None).await.is_err());
    assert_eq!(
        moyenne_publiee(&ent, &w, eleve).await,
        Some(12_000),
        "refusé : la famille voit la moyenne arrêtée"
    );
    publier(w.direction, DIR, Some("copies rendues"))
        .await
        .unwrap();
    assert_eq!(moyenne_publiee(&ent, &w, eleve).await, Some(8_000));
    assert_eq!(
        moyenne_arretee(&ent, &w, w.classe_a, eleve).await,
        Some(8_000)
    );
}

/// Les notes d'un cours sans matière ne disparaissent pas : le cours a sa propre ligne, sous son nom, et la moyenne
/// générale se recalcule à partir des lignes affichées.
#[tokio::test]
async fn un_cours_sans_matiere_a_sa_ligne_et_la_moyenne_se_recalcule() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let w = monde_v1(&ent, &cast).await;
    let eleve = w.eleves_a[0];
    // Un service sans matière (atelier) : son cours n'a pas de matière.
    let autre_prof: Uuid = sqlx::query_scalar(
        "SELECT prof_user_id FROM ent_service_enseignement WHERE cours_id = $1 LIMIT 1",
    )
    .bind(w.cours_fr)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_service_enseignement (id, etablissement_id, annee_id, prof_user_id, matiere_id, matiere_libelle, classe_id)
         VALUES ($1, $2, $3, $4, NULL, 'Potions', $5)",
    )
    .bind(Uuid::new_v4())
    .bind(w.etab)
    .bind(w.annee)
    .bind(autre_prof)
    .bind(w.classe_a)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let potions_cours: Uuid = sqlx::query_scalar(
        "SELECT cours_id FROM ent_service_enseignement WHERE etablissement_id = $1 AND prof_user_id = $2 AND matiere_id IS NULL AND annee_id = $3",
    )
    .bind(w.etab)
    .bind(autre_prof)
    .bind(w.annee)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let maths = creer(
        &ent,
        &w,
        w.prof,
        w.cours_maths,
        "Contrôle de maths",
        d(2031, 10, 10),
    )
    .await;
    saisir(&ent, &w, jour(), maths, eleve, "12").await;
    let atelier = creer(
        &ent,
        &w,
        autre_prof,
        potions_cours,
        "Exposé",
        d(2031, 10, 11),
    )
    .await;
    ent.eva_v1_ecrire_resultat_for_actor(
        w.etab,
        autre_prof,
        PROF,
        &crate::evaluations_v1::EcrireResultat {
            evaluation_id: atelier,
            eleve_id: eleve,
            statut: domain_eleve::evaluation_moteur::StatutCalcul::Note,
            valeur_m: Some(16_000),
            motif: None,
            commentaire_eleve: None,
            source: crate::evaluations_v1::SourceResultat::Saisie,
        },
    )
    .await
    .unwrap();
    let apercu = ent
        .eva_v8_apercu_arret_for_actor(w.etab, w.direction, DIR, jour(), w.t1, w.classe_a)
        .await
        .unwrap();
    arreter(&ent, &w, jour()).await;

    let periode_note = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_note_periode (id, etablissement_id, code, libelle, date_debut, date_fin, statut, periode_id)
         VALUES ($1, $2, $3, 'Trimestre 1', '2031-09-01', '2031-12-20', 'ouverte', $4)",
    )
    .bind(periode_note)
    .bind(w.etab)
    .bind(format!("T1-{}", &periode_note.simple().to_string()[..6]))
    .bind(w.t1)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    // Bulletin (même calcul) : deux lignes nommées, dont la moyenne recompose la générale.
    let calc = ent
        .eva_calculer_classe(w.etab, w.classe_a, periode_note, true)
        .await
        .unwrap();
    let lignes: Vec<(&str, f64)> = calc
        .matieres
        .iter()
        .filter_map(|(m, lib, _, coef)| {
            calc.moyennes
                .get(&(eleve, *m))
                .map(|x| (lib.as_str(), x.valeur() * coef))
        })
        .collect();
    assert!(lignes.iter().any(|(l, _)| *l == "Potions"), "{lignes:?}");
    let coefs: f64 = calc
        .matieres
        .iter()
        .filter(|(m, ..)| calc.moyennes.contains_key(&(eleve, *m)))
        .map(|x| x.3)
        .sum();
    let recomposee = lignes.iter().map(|x| x.1).sum::<f64>() / coefs;
    let generale = calc.generales[&eleve].valeur();
    assert!(
        (recomposee - generale).abs() < 1e-9 && (generale - 14.0).abs() < 1e-9,
        "{recomposee} / {generale} {lignes:?}"
    );
    // Relevé : la même ligne, sous le nom du cours.
    let releve = ent
        .releve_eleve_for_actor(w.etab, w.direction, DIR, eleve, periode_note)
        .await
        .unwrap();
    let potions = releve
        .matieres
        .iter()
        .find(|m| m.matiere_libelle == "Potions")
        .expect("ligne du cours au relevé");
    assert_eq!(
        (potions.moyenne, potions.evaluations.len()),
        (Some(16.0), 1)
    );
    assert_eq!(releve.moyenne_generale, Some(14.0));
    // Évolution depuis le dernier conseil : nommée comme le cours, sans identifiant de matière inventé.
    let evolution = ent
        .eva_v11_changements_for_actor(w.etab, w.direction, DIR, jour(), eleve, w.t1)
        .await
        .unwrap();
    let ligne = evolution
        .matieres
        .iter()
        .find(|m| m.libelle == "Potions")
        .expect("ligne du cours dans l'évolution");
    assert_eq!(ligne.matiere_id, None);
    // Instantané : la ligne porte le cours, faute de matière.
    let du_cours: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM eva_instantane_ligne WHERE cours_id = $1 AND eleve_id = $2",
    )
    .bind(potions_cours)
    .bind(eleve)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(du_cours, 1);
    assert!(
        apercu
            .avertissements
            .iter()
            .any(|a| a.contains("Potions") && a.contains("sans matière")),
        "{:?}",
        apercu.avertissements
    );
}
