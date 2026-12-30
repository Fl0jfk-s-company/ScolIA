//! Socle 34 santé, lot S7-min : volet santé d'une sortie (récapitulatif, trousses emportées et rendues, fiches hors
//! ligne, clôture ; R-S40), éprouvé contre PostgreSQL (feature `labo`). Sans `ENT_DATABASE_URL`, ignoré.

use super::tests_sante_s3::{cercle, cv, evenements, interdit, labo, refus, signer, INF};
use crate::sante_s2c::{AudienceConsigne as A, EnregistrerTrousse};
use crate::sante_s3::{CreerPai, NouvelleVersion, SerieItem};
use crate::sante_s7::RendreTrousse;
use crate::seed::LaboCast;
use crate::service::PgEnt;
use chrono::Duration;
use uuid::Uuid;

/// Une sortie à l'étranger (voyage), prête, deux participants dont un avec PAI « sans nuitée », consigne de sortie et
/// trousse qui périme avant la fin du voyage ; porteur = un professeur, un intervenant sans rôle d'encadrement.
struct Fx {
    ent: PgEnt,
    cast: LaboCast,
    etab: Uuid,
    dir: Uuid,
    prof: Uuid,
    inf: Uuid,
    parent: Uuid,
    el: Uuid,
    sortie: Uuid,
    trousse: Uuid,
}

async fn prepare(rang: usize) -> Option<Fx> {
    let (ent, cast) = labo().await?;
    let etab = cast.etablissement_id;
    let (dir, prof) = (cast.direction.user_id, cast.profs[0].user_id);
    let mut libres = cast
        .eleves
        .iter()
        .rev()
        .filter(|e| e.id != cast.eleve_lea_id && e.id != cast.eleve_tom_id)
        .skip(rang);
    let el = libres.next().unwrap().clone();
    let autre = libres.next().unwrap().id;
    let (inf, med) = cercle(&ent, &cast).await;
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let pool = ent.pool_verif();
    sqlx::query("UPDATE ent_pai SET actif = false WHERE etablissement_id = $1 AND eleve_id = $2")
        .bind(etab)
        .bind(el.id)
        .execute(pool)
        .await
        .unwrap();
    let p = ent
        .sante_pai_creer_for_actor(
            etab,
            inf,
            INF,
            CreerPai {
                eleve_id: el.id,
                origine: "autre_etablissement".into(),
                echeance: None,
            },
        )
        .await
        .unwrap();
    let p = ent
        .sante_pai_version_for_actor(
            etab,
            inf,
            INF,
            p.id,
            NouvelleVersion {
                sorties: "sans_nuitee".into(),
                ordonnance_requise: false,
                medecin_externe: false,
                consignes: vec![cv("sortie_avec_trousse", vec![A::Sorties])],
            },
        )
        .await
        .unwrap();
    ent.sante_pai_signer_for_actor(etab, med, INF, p.id, signer(&p, 1, "medecin"))
        .await
        .unwrap();
    ent.sante_pai_signer_for_actor(
        etab,
        el.parent.user_id,
        "parent",
        p.id,
        signer(&p, 1, "titulaire"),
    )
    .await
    .unwrap();
    let emp = p.versions[0].empreinte.clone();
    let res = ent
        .sante_pai_signer_chef_serie_for_actor(
            etab,
            dir,
            "direction",
            vec![SerieItem {
                pai_id: p.id,
                version: 1,
                empreinte: emp,
            }],
        )
        .await
        .unwrap();
    assert!(res[0].ok, "{:?}", res[0].erreur);
    let tr = ent
        .sante_trousse_enregistrer_for_actor(
            etab,
            inf,
            INF,
            EnregistrerTrousse {
                nature: "eleve".into(),
                eleve_id: Some(el.id),
                lieu: "Infirmerie, armoire rouge".into(),
                portee_par_eleve: false,
                conservation: None,
                peremption: Some(jour + Duration::days(3)),
            },
        )
        .await
        .unwrap();

    let (annee, sortie) = (
        ent.referentiel_annee_courante_assuree(etab)
            .await
            .unwrap()
            .id,
        Uuid::new_v4(),
    );
    let mut personnes = Vec::new();
    for (nom, user) in [("Porteur", prof), ("Intervenant", cast.cpe.user_id)] {
        let existante: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_personne WHERE etablissement_id = $1 AND user_id = $2",
        )
        .bind(etab)
        .bind(user)
        .fetch_optional(pool)
        .await
        .unwrap();
        let id = match existante {
            Some(id) => id,
            None => {
                let id = Uuid::new_v4();
                sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, user_id) VALUES ($1, $2, $3, $4)")
                    .bind(id).bind(etab).bind(format!("{nom} S7 {id}")).bind(user).execute(pool).await.unwrap();
                id
            }
        };
        personnes.push(id);
    }
    sqlx::query("INSERT INTO ent_sortie (id, etablissement_id, annee_id, reference, titre, nature, forme, destination, pays,
                                         debut, fin, etat, porteur_personne_id)
                 VALUES ($1, $2, $3, $4, 'Séjour S7', 'facultative', 'voyage', 'etranger', 'Espagne',
                         $5::date::timestamptz, $6::date::timestamptz, 'prete', $7)")
        .bind(sortie).bind(etab).bind(annee).bind(format!("S7-{}", &sortie.to_string()[..12]))
        .bind(jour + Duration::days(1)).bind(jour + Duration::days(5)).bind(personnes[0]).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_sortie_encadrant (id, etablissement_id, sortie_id, personne_id, role) VALUES ($1, $2, $3, $4, 'intervenant')")
        .bind(Uuid::new_v4()).bind(etab).bind(sortie).bind(personnes[1]).execute(pool).await.unwrap();
    for e in [el.id, autre] {
        sqlx::query("INSERT INTO ent_sortie_participant (id, etablissement_id, sortie_id, eleve_id, etat, valide_direction) VALUES ($1, $2, $3, $4, 'inscrit', true)")
            .bind(Uuid::new_v4()).bind(etab).bind(sortie).bind(e).execute(pool).await.unwrap();
    }
    Some(Fx {
        parent: el.parent.user_id,
        el: el.id,
        ent,
        cast,
        etab,
        dir,
        prof,
        inf,
        sortie,
        trousse: tr.id,
    })
}

#[tokio::test]
async fn s7_qui_voit_le_volet_et_le_recapitulatif() {
    let Some(f) = prepare(2).await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (ent, etab, sortie, prof) = (&f.ent, f.etab, f.sortie, f.prof);
    // L'encadrant et le cercle ; ni l'intervenant (R-S40), ni la direction, ni un autre professeur, ni un parent.
    for (u, role) in [
        (f.cast.cpe.user_id, "cpe"),
        (f.dir, "direction"),
        (f.parent, "parent"),
    ] {
        assert!(
            interdit(
                ent.sante_sortie_recapitulatif_for_actor(etab, u, role, sortie)
                    .await
            ),
            "{role}"
        );
    }
    if let Some(autre_prof) = f.cast.profs.get(1) {
        assert!(interdit(
            ent.sante_sortie_recapitulatif_for_actor(etab, autre_prof.user_id, "prof", sortie)
                .await
        ));
    }
    assert!(interdit(
        ent.sante_sortie_recapitulatif_for_actor(etab, prof, "prof", Uuid::new_v4())
            .await
    ));

    // Récapitulatif : trousse à emporter (périmée à la fin du voyage), consigne « sorties », alerte sans diagnostic.
    let r = ent
        .sante_sortie_recapitulatif_for_actor(etab, prof, "prof", sortie)
        .await
        .unwrap();
    assert_eq!((r.participants, r.trousses.len()), (2, 1));
    assert!(
        r.trousses[0].perimee_a_la_sortie
            && !r.trousses[0].emportee
            && r.trousses[0].trousse_id == f.trousse
    );
    assert!(r
        .consignes
        .iter()
        .any(|c| c.eleve_id == f.el && c.code == "sortie_avec_trousse" && !c.libelle.is_empty()));
    let a = r
        .alertes
        .iter()
        .find(|a| a.eleve_id == f.el)
        .expect("alerte : nuitée non prévue");
    assert_eq!(a.nature, "nuitee_non_prevue");
    assert!(
        ent.sante_sortie_recapitulatif_for_actor(etab, f.inf, INF, sortie)
            .await
            .is_ok(),
        "le cercle lit"
    );
}

#[tokio::test]
async fn s7_trousses_fiches_hors_ligne_et_cloture() {
    let Some(f) = prepare(4).await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (ent, etab, sortie, prof, inf, tr) = (&f.ent, f.etab, f.sortie, f.prof, f.inf, f.trousse);
    let pool = ent.pool_verif();
    // Trousse emportée : l'encadrant seulement ; une fois ; sortie « prête ».
    assert!(interdit(
        ent.sante_sortie_trousse_emporter_for_actor(etab, inf, INF, sortie, tr)
            .await
    ));
    assert!(interdit(
        ent.sante_sortie_trousse_emporter_for_actor(etab, f.cast.cpe.user_id, "cpe", sortie, tr)
            .await
    ));
    assert!(
        refus(
            ent.sante_sortie_cloturer_for_actor(etab, prof, "prof", sortie)
                .await
        ),
        "sortie pas encore en cours"
    );
    let t = ent
        .sante_sortie_trousse_emporter_for_actor(etab, prof, "prof", sortie, tr)
        .await
        .unwrap();
    assert_eq!((t.etat.as_str(), t.perimee_a_la_sortie), ("sortie", true));
    assert!(refus(
        ent.sante_sortie_trousse_emporter_for_actor(etab, prof, "prof", sortie, tr)
            .await
    ));
    assert!(evenements(ent, etab, "sante.trousse_sortie").await >= 1);

    // Fiches hors ligne : celles des participants seulement, effacement à la fin + 24 h, note pour l'étranger.
    let fh = ent
        .sante_sortie_fiches_hors_ligne_for_actor(etab, prof, "prof", sortie)
        .await
        .unwrap();
    assert_eq!(fh.fiches.len(), 2);
    assert!(fh
        .fiches
        .iter()
        .all(|x| x.niveau == "minimale" && x.contexte == "sortie"));
    assert!(fh.note_pays.is_some() && fh.efface_apres > chrono::Utc::now());
    assert!(interdit(
        ent.sante_sortie_fiches_hors_ligne_for_actor(etab, inf, INF, sortie)
            .await
    ));
    // Contacts seuls : mêmes élèves, mêmes droits, aucune donnée de santé dans la réponse.
    let c = ent
        .sante_sortie_contacts_for_actor(etab, prof, "prof", sortie)
        .await
        .unwrap();
    assert_eq!(c.fiches.len(), 2);
    let brut = serde_json::to_string(&c).unwrap();
    assert!(
        !brut.contains("consignes") && !brut.contains("trousse"),
        "{brut}"
    );
    assert!(interdit(
        ent.sante_sortie_contacts_for_actor(etab, inf, INF, sortie)
            .await
    ));

    // Le participant rentre : sa trousse emportée reste visible au récapitulatif tant qu'elle n'est pas rendue.
    sqlx::query("UPDATE ent_sortie_participant SET etat = 'rentre' WHERE etablissement_id = $1 AND sortie_id = $2 AND eleve_id = $3")
        .bind(etab).bind(sortie).bind(f.el).execute(pool).await.unwrap();
    let r = ent
        .sante_sortie_recapitulatif_for_actor(etab, prof, "prof", sortie)
        .await
        .unwrap();
    assert!(r
        .trousses
        .iter()
        .any(|t| t.trousse_id == tr && t.emportee && !t.rendue));
    // Retour : trousse rendue (cercle ou encadrant), volet clos seulement quand tout est rendu.
    sqlx::query("UPDATE ent_sortie SET etat = 'en_cours' WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(sortie)
        .execute(pool)
        .await
        .unwrap();
    assert!(
        refus(
            ent.sante_sortie_cloturer_for_actor(etab, prof, "prof", sortie)
                .await
        ),
        "pas encore rentrée"
    );
    sqlx::query("UPDATE ent_sortie SET etat = 'rentree' WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(sortie)
        .execute(pool)
        .await
        .unwrap();
    assert!(
        refus(
            ent.sante_sortie_cloturer_for_actor(etab, prof, "prof", sortie)
                .await
        ),
        "trousse pas rendue"
    );
    // Sortie annulée entre-temps : la trousse se rend quand même.
    sqlx::query("UPDATE ent_sortie SET etat = 'annulee' WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(sortie)
        .execute(pool)
        .await
        .unwrap();
    assert!(refus(
        ent.sante_sortie_trousse_rendre_for_actor(
            etab,
            prof,
            "prof",
            sortie,
            tr,
            RendreTrousse {
                etat: "perdue".into()
            }
        )
        .await
    ));
    assert!(interdit(
        ent.sante_sortie_trousse_rendre_for_actor(
            etab,
            f.dir,
            "direction",
            sortie,
            tr,
            RendreTrousse {
                etat: "presente".into()
            }
        )
        .await
    ));
    let rr = ent
        .sante_sortie_trousse_rendre_for_actor(
            etab,
            inf,
            INF,
            sortie,
            tr,
            RendreTrousse {
                etat: "presente".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(rr.etat, "presente");
    assert!(
        refus(
            ent.sante_sortie_trousse_rendre_for_actor(
                etab,
                inf,
                INF,
                sortie,
                tr,
                RendreTrousse {
                    etat: "presente".into()
                }
            )
            .await
        ),
        "une fois"
    );
    let etat: String = sqlx::query_scalar("SELECT etat FROM ent_san_trousse WHERE id = $1")
        .bind(tr)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(etat, "presente");
    sqlx::query("UPDATE ent_sortie SET etat = 'rentree' WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(sortie)
        .execute(pool)
        .await
        .unwrap();
    assert!(
        ent.sante_sortie_cloturer_for_actor(etab, prof, "prof", sortie)
            .await
            .unwrap()
            .volet_clos
    );
    assert!(refus(
        ent.sante_sortie_cloturer_for_actor(etab, prof, "prof", sortie)
            .await
    ));
    assert!(
        refus(
            ent.sante_sortie_fiches_hors_ligne_for_actor(etab, prof, "prof", sortie)
                .await
        ),
        "fiches effacées"
    );

    // Base : retour daté une fois, aucune suppression.
    assert!(
        sqlx::query("DELETE FROM ent_san_sortie_trousse WHERE sortie_id = $1")
            .bind(sortie)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(sqlx::query(
        "UPDATE ent_san_sortie_trousse SET rendue_etat = 'manquante' WHERE sortie_id = $1"
    )
    .bind(sortie)
    .execute(pool)
    .await
    .is_err());
    assert!(
        sqlx::query("DELETE FROM ent_san_sortie_volet WHERE sortie_id = $1")
            .bind(sortie)
            .execute(pool)
            .await
            .is_err()
    );
}

/// L'autre participant de la sortie (sans PAI).
async fn autre_participant(f: &Fx) -> Uuid {
    sqlx::query_scalar("SELECT eleve_id FROM ent_sortie_participant WHERE etablissement_id = $1 AND sortie_id = $2 AND eleve_id <> $3")
        .bind(f.etab).bind(f.sortie).bind(f.el).fetch_one(f.ent.pool_verif()).await.unwrap()
}

async fn etat_sortie(f: &Fx, etat: &str) {
    // Une sortie en cours a commencé : début dans le passé, fin dans l'avenir.
    sqlx::query("UPDATE ent_sortie SET etat = $3, debut = CASE WHEN $3 = 'en_cours' THEN now() - interval '3 hours' ELSE debut END,
                        fin = CASE WHEN $3 = 'en_cours' THEN now() + interval '3 hours' ELSE fin END
                  WHERE etablissement_id = $1 AND id = $2")
        .bind(f.etab).bind(f.sortie).bind(etat).execute(f.ent.pool_verif()).await.unwrap();
}

/// Le seul couple d'élèves libre de la distribution du labo (les autres tests de santé prennent les rangs 0 à 5) :
/// les trois volets de V4b s'enchaînent donc sur une même sortie, dans l'ordre de ses états.
#[tokio::test]
async fn s7b_suite_du_volet_sante() {
    let Some(f) = prepare(6).await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    numeros_du_pays_et_trousses_a_emporter(&f).await;
    decision_de_participation_sous_pai(&f).await;
    premiers_secours_pendant_la_sortie(&f).await;
}

async fn decision_de_participation_sous_pai(f: &Fx) {
    use crate::sante_s7::DecisionPai;
    let (ent, etab, sortie) = (&f.ent, f.etab, f.sortie);
    let d = |eleve_id: Uuid, decision: &str| DecisionPai {
        eleve_id,
        decision: decision.into(),
    };
    // Qui décide : l'infirmerie (cercle) et la direction ; ni l'encadrant, ni la vie scolaire, ni un parent.
    for (u, role) in [
        (f.prof, "prof"),
        (f.cast.cpe.user_id, "cpe"),
        (f.parent, "parent"),
    ] {
        assert!(
            interdit(
                ent.sante_sortie_pai_decider_for_actor(etab, u, role, sortie, d(f.el, "participe"))
                    .await
            ),
            "{role}"
        );
    }
    assert!(interdit(
        ent.sante_sortie_pai_decider_for_actor(
            etab,
            f.dir,
            "direction",
            Uuid::new_v4(),
            d(f.el, "participe")
        )
        .await
    ));
    // Décision inconnue, élève hors sortie, élève sans PAI qui conditionne : refusés.
    assert!(refus(
        ent.sante_sortie_pai_decider_for_actor(
            etab,
            f.dir,
            "direction",
            sortie,
            d(f.el, "peut-etre")
        )
        .await
    ));
    assert!(refus(
        ent.sante_sortie_pai_decider_for_actor(
            etab,
            f.dir,
            "direction",
            sortie,
            d(Uuid::new_v4(), "participe")
        )
        .await
    ));
    let autre = autre_participant(f).await;
    assert!(
        refus(
            ent.sante_sortie_pai_decider_for_actor(
                etab,
                f.dir,
                "direction",
                sortie,
                d(autre, "participe")
            )
            .await
        ),
        "pas de PAI qui conditionne la sortie"
    );
    // Avant toute décision : l'alerte est à décider.
    let r = ent
        .sante_sortie_recapitulatif_for_actor(etab, f.prof, "prof", sortie)
        .await
        .unwrap();
    assert_eq!(
        r.alertes
            .iter()
            .find(|a| a.eleve_id == f.el)
            .unwrap()
            .decision,
        None
    );

    let avant = evenements(ent, etab, "sorties.pai_decision").await;
    let v = ent
        .sante_sortie_pai_decider_for_actor(
            etab,
            f.dir,
            "direction",
            sortie,
            d(f.el, "ne_participe_pas"),
        )
        .await
        .unwrap();
    assert_eq!(
        (v.eleve_id, v.decision.as_str()),
        (f.el, "ne_participe_pas")
    );
    // Le porteur lit la décision, sans cause ; la dernière décision fait foi.
    let r = ent
        .sante_sortie_recapitulatif_for_actor(etab, f.prof, "prof", sortie)
        .await
        .unwrap();
    assert_eq!(
        r.alertes
            .iter()
            .find(|a| a.eleve_id == f.el)
            .unwrap()
            .decision
            .as_deref(),
        Some("ne_participe_pas")
    );
    ent.sante_sortie_pai_decider_for_actor(
        etab,
        f.inf,
        INF,
        sortie,
        d(f.el, "participe_sous_conditions"),
    )
    .await
    .unwrap();
    let r = ent
        .sante_sortie_recapitulatif_for_actor(etab, f.prof, "prof", sortie)
        .await
        .unwrap();
    assert_eq!(
        r.alertes
            .iter()
            .find(|a| a.eleve_id == f.el)
            .unwrap()
            .decision
            .as_deref(),
        Some("participe_sous_conditions")
    );
    assert!(evenements(ent, etab, "sorties.pai_decision").await >= avant + 2);
    // Base : historique en ajout seul, aucune suppression, aucune cause stockée.
    let pool = ent.pool_verif();
    assert!(
        sqlx::query("DELETE FROM ent_san_sortie_pai_decision WHERE sortie_id = $1")
            .bind(sortie)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(sqlx::query(
        "UPDATE ent_san_sortie_pai_decision SET decision = 'participe' WHERE sortie_id = $1"
    )
    .bind(sortie)
    .execute(pool)
    .await
    .is_err());
    assert!(sqlx::query("INSERT INTO ent_san_sortie_pai_decision (id, etablissement_id, sortie_id, eleve_id, decision, decide_par)
                         VALUES ($1, $2, $3, $4, 'autre', $5)")
        .bind(Uuid::new_v4()).bind(etab).bind(sortie).bind(f.el).bind(f.dir).execute(pool).await.is_err());
    // Sortie terminée : plus de décision ; volet clos : idem.
    etat_sortie(f, "rentree").await;
    assert!(refus(
        ent.sante_sortie_pai_decider_for_actor(
            etab,
            f.dir,
            "direction",
            sortie,
            d(f.el, "participe")
        )
        .await
    ));
}

async fn premiers_secours_pendant_la_sortie(f: &Fx) {
    use crate::sante_s7::SaisirSecours;
    let (ent, etab, sortie, prof) = (&f.ent, f.etab, f.sortie, f.prof);
    let n = |eleve_id: Uuid, mesures: &[&str]| SaisirSecours {
        eleve_id,
        mesures: mesures.iter().map(|m| m.to_string()).collect(),
        survenu_le: None,
        famille_prevenue: true,
    };
    // Sortie « prête » : pas encore de premiers secours (ils se saisissent pendant la sortie).
    assert!(refus(
        ent.sante_sortie_secours_saisir_for_actor(etab, prof, "prof", sortie, n(f.el, &["froid"]))
            .await
    ));
    etat_sortie(f, "en_cours").await;
    // Qui : l'encadrant seulement (ni le cercle, ni la vie scolaire, ni un parent).
    for (u, role) in [
        (f.inf, INF),
        (f.cast.cpe.user_id, "cpe"),
        (f.parent, "parent"),
        (f.dir, "direction"),
    ] {
        assert!(
            interdit(
                ent.sante_sortie_secours_saisir_for_actor(
                    etab,
                    u,
                    role,
                    sortie,
                    n(f.el, &["froid"])
                )
                .await
            ),
            "{role}"
        );
    }
    // Codes seulement, au moins une mesure, aucun texte libre ; participant de la sortie ; heure plausible.
    assert!(refus(
        ent.sante_sortie_secours_saisir_for_actor(
            etab,
            prof,
            "prof",
            sortie,
            n(f.el, &["il a mal au ventre"])
        )
        .await
    ));
    assert!(refus(
        ent.sante_sortie_secours_saisir_for_actor(etab, prof, "prof", sortie, n(f.el, &[]))
            .await
    ));
    assert!(refus(
        ent.sante_sortie_secours_saisir_for_actor(
            etab,
            prof,
            "prof",
            sortie,
            n(Uuid::new_v4(), &["froid"])
        )
        .await
    ));
    let mut futur = n(f.el, &["froid"]);
    futur.survenu_le = Some(chrono::Utc::now() + Duration::hours(3));
    assert!(refus(
        ent.sante_sortie_secours_saisir_for_actor(etab, prof, "prof", sortie, futur)
            .await
    ));

    let avant = evenements(ent, etab, "sante.premiers_secours").await;
    let s = ent
        .sante_sortie_secours_saisir_for_actor(
            etab,
            prof,
            "prof",
            sortie,
            n(f.el, &["pansement", "froid", "froid"]),
        )
        .await
        .unwrap();
    assert_eq!(
        (s.eleve_id, s.mesures.as_slice(), s.famille_prevenue),
        (
            f.el,
            ["froid".to_string(), "pansement".to_string()].as_slice(),
            true
        )
    );
    assert!(evenements(ent, etab, "sante.premiers_secours").await > avant);
    // L'encadrant et l'infirmerie les lisent au récapitulatif ; la direction n'a pas accès au volet.
    for (u, role) in [(prof, "prof"), (f.inf, INF)] {
        let r = ent
            .sante_sortie_recapitulatif_for_actor(etab, u, role, sortie)
            .await
            .unwrap();
        assert_eq!(r.premiers_secours.len(), 1, "{role}");
        assert_eq!(r.premiers_secours[0].id, s.id);
    }
    assert!(interdit(
        ent.sante_sortie_recapitulatif_for_actor(etab, f.dir, "direction", sortie)
            .await
    ));
    // Base : ajout seul.
    let pool = ent.pool_verif();
    assert!(
        sqlx::query("DELETE FROM ent_san_sortie_secours WHERE sortie_id = $1")
            .bind(sortie)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(sqlx::query(
        "UPDATE ent_san_sortie_secours SET famille_prevenue = false WHERE sortie_id = $1"
    )
    .bind(sortie)
    .execute(pool)
    .await
    .is_err());
}

async fn numeros_du_pays_et_trousses_a_emporter(f: &Fx) {
    let (ent, etab, sortie, prof) = (&f.ent, f.etab, f.sortie, f.prof);
    // Espagne : numéros du référentiel au récapitulatif et avec les fiches hors ligne.
    let r = ent
        .sante_sortie_recapitulatif_for_actor(etab, prof, "prof", sortie)
        .await
        .unwrap();
    assert_eq!(
        r.numeros_pays.as_ref().map(|n| (n.pays, n.general)),
        Some(("Espagne", "112"))
    );
    let fh = ent
        .sante_sortie_fiches_hors_ligne_for_actor(etab, prof, "prof", sortie)
        .await
        .unwrap();
    assert_eq!(fh.numeros_pays.as_ref().map(|n| n.general), Some("112"));
    assert_eq!(fh.note_pays, Some(crate::sante_s7::NOTE_PAYS_VERIFIER));
    // Pays absent du référentiel : aucun numéro inventé, la note « complétez » reste.
    sqlx::query("UPDATE ent_sortie SET pays = 'Atlantide' WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(sortie)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let r = ent
        .sante_sortie_recapitulatif_for_actor(etab, prof, "prof", sortie)
        .await
        .unwrap();
    assert!(r.numeros_pays.is_none());
    let fh = ent
        .sante_sortie_fiches_hors_ligne_for_actor(etab, prof, "prof", sortie)
        .await
        .unwrap();
    assert!(fh.numeros_pays.is_none() && fh.note_pays == Some(crate::sante_s7::NOTE_PAYS));

    // Trousses à emporter (VOY-191) : un nombre, pour l'encadrant et le cercle seulement.
    assert_eq!(
        ent.sante_sortie_trousses_a_emporter_for_actor(etab, prof, "prof", sortie)
            .await
            .unwrap()
            .a_emporter,
        1
    );
    assert_eq!(
        ent.sante_sortie_trousses_a_emporter_for_actor(etab, f.inf, INF, sortie)
            .await
            .unwrap()
            .a_emporter,
        1
    );
    for (u, role) in [
        (f.dir, "direction"),
        (f.cast.cpe.user_id, "cpe"),
        (f.parent, "parent"),
    ] {
        assert!(
            interdit(
                ent.sante_sortie_trousses_a_emporter_for_actor(etab, u, role, sortie)
                    .await
            ),
            "{role}"
        );
    }
    ent.sante_sortie_trousse_emporter_for_actor(etab, prof, "prof", sortie, f.trousse)
        .await
        .unwrap();
    assert_eq!(
        ent.sante_sortie_trousses_a_emporter_for_actor(etab, prof, "prof", sortie)
            .await
            .unwrap()
            .a_emporter,
        0
    );
}
