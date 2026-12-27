//! Socle 49 (paie), lot RH7 : santé et sécurité au travail, sans donnée médicale (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | `rh.sst.gerer` pour écrire ; jamais sur son propre dossier | `droits_et_dossier_propre` |
//! | visite : états, avis en code, définitif, jamais dans le futur | `visites_et_avis` |
//! | aménagement fonctionnel ; un responsable ne voit ni visite ni avis ; mot médical refusé | `amenagements_fonctionnels` |
//! | accident : échéances, bénin au registre, signalement DSN avec arrêt | `accidents_et_signalement` |
//! | DUERP en ajout seul, 40 ans, consultation du CSE, plan d'actions | `duerp_et_prevention` |
//! | équipements remis et restitués, affichages obligatoires | `epi_et_affichages` |
//! | schéma : aucune colonne médicale (R-RH6) | `schema_sans_colonne_medicale` |

use super::*;
use crate::tests_agenda_ag0::labo;
use crate::tests_paie_rh1::*;
use chrono::NaiveDate;
use ent_types::paie_rh7::*;
use uuid::Uuid;

fn jour(m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, m, d).unwrap()
}

const J: (u32, u32) = (12, 9);

async fn preparer(ent: &PgEnt, c: &Cadre) {
    donner(ent, c.etab, c.gest, &["rh.sst.gerer"]).await;
}

fn visite(salarie: Uuid, motif: &str) -> DemanderVisiteBody {
    DemanderVisiteBody {
        salarie_id: salarie,
        motif: motif.into(),
        prevue_le: Some(jour(12, 20)),
    }
}

async fn document(ent: &PgEnt, etab: Uuid, agent: Uuid) -> Uuid {
    let pool = ent.pool_verif();
    let entite = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_doc_entite (id, etablissement_id, type, raison_sociale) VALUES ($1, $2, 'ensemble', 'Entité SST')")
        .bind(entite)
        .bind(etab)
        .execute(pool)
        .await
        .unwrap();
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_doc_document (id, etablissement_id, nature_code, entite_id, sujet_type, sujet_id, agent_id, origine, sensibilite, domaine,
                                       titre, titre_neutre, etat, verification_publique, categorie_conservation)
         VALUES ($1, $2, 'rh.piece', $3, 'agent', $4, $4, 'depose', 'C3', 'rh', 'DUERP', 'Document unique', 'depose', 'aucune', 'dossier_rh')",
    )
    .bind(id)
    .bind(etab)
    .bind(entite)
    .bind(agent)
    .execute(pool)
    .await
    .unwrap();
    id
}

#[tokio::test]
async fn droits_et_dossier_propre() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    preparer(&ent, &c).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let s = salarie(&ent, &c, agent).await;
    let j = jour(J.0, J.1);
    // Aucun droit RH par défaut : un enseignant ne lit ni n'écrit rien.
    interdit(
        ent.rh_demander_visite_a(
            c.etab,
            cast.prof.user_id,
            "enseignant",
            &visite(s.id, "embauche"),
            t(9, 9),
        )
        .await,
    );
    interdit(
        ent.rh_visites_a(c.etab, cast.prof.user_id, "enseignant", None)
            .await,
    );
    interdit(
        ent.rh_accidents_a(c.etab, cast.prof.user_id, "enseignant", false)
            .await,
    );
    interdit(
        ent.rh_versions_duerp_a(c.etab, cast.prof.user_id, "enseignant")
            .await,
    );
    interdit(
        ent.rh_affichages_a(c.etab, cast.prof.user_id, "enseignant")
            .await,
    );
    interdit(
        ent.rh_epi_a(c.etab, cast.prof.user_id, "enseignant", s.id)
            .await,
    );
    interdit(
        ent.rh_amenagements_a(c.etab, cast.prof.user_id, "enseignant", s.id, j)
            .await,
    );
    // Même avec le droit, jamais sur son propre dossier.
    donner(&ent, c.etab, cast.prof.user_id, &["rh.sst.gerer"]).await;
    interdit(
        ent.rh_demander_visite_a(
            c.etab,
            cast.prof.user_id,
            "enseignant",
            &visite(s.id, "embauche"),
            t(9, 9),
        )
        .await,
    );
    interdit(
        ent.rh_declarer_accident_a(
            c.etab,
            cast.prof.user_id,
            "enseignant",
            &DeclarerAccidentBody {
                salarie_id: s.id,
                survenu_le: jour(12, 8),
                lieu: "etablissement".into(),
                benin: true,
                arret_travail: false,
            },
            j,
            t(9, 9),
        )
        .await,
    );
    interdit(
        ent.rh_remettre_epi_a(
            c.etab,
            cast.prof.user_id,
            "enseignant",
            &RemettreEpiBody {
                salarie_id: s.id,
                designation: "Gants".into(),
                remis_le: jour(12, 8),
            },
            j,
            t(9, 9),
        )
        .await,
    );
    // Salarié inconnu : introuvable.
    assert!(ent
        .rh_demander_visite_a(
            c.etab,
            c.gest,
            SEC,
            &visite(Uuid::new_v4(), "embauche"),
            t(9, 9)
        )
        .await
        .is_err());
}

#[tokio::test]
async fn visites_et_avis() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    preparer(&ent, &c).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let s = salarie(&ent, &c, agent).await;
    let j = jour(J.0, J.1);
    invalide(
        ent.rh_demander_visite_a(c.etab, c.gest, SEC, &visite(s.id, "dentiste"), t(9, 9))
            .await,
    );
    let v = ent
        .rh_demander_visite_a(c.etab, c.gest, SEC, &visite(s.id, "embauche"), t(9, 9))
        .await
        .unwrap();
    assert_eq!(
        (v.etat.as_str(), v.avis.as_str()),
        ("a_demander", "sans_avis")
    );
    let avis = |a: &str, le: NaiveDate| EnregistrerAvisBody {
        realisee_le: le,
        avis: a.into(),
    };
    // L'avis ne se saisit qu'après la demande, avec un code d'avis, jamais « sans avis », jamais dans le futur.
    en_conflit(
        ent.rh_enregistrer_avis_a(
            c.etab,
            c.gest,
            SEC,
            v.id,
            &avis("apte", jour(12, 5)),
            j,
            t(9, 10),
        )
        .await,
    );
    ent.rh_visite_demandee_a(
        c.etab,
        c.gest,
        SEC,
        v.id,
        &VisiteDemandeeBody {
            demandee_le: jour(12, 1),
            prevue_le: Some(jour(12, 8)),
        },
    )
    .await
    .unwrap();
    en_conflit(
        ent.rh_visite_demandee_a(
            c.etab,
            c.gest,
            SEC,
            v.id,
            &VisiteDemandeeBody {
                demandee_le: jour(12, 2),
                prevue_le: None,
            },
        )
        .await,
    );
    invalide(
        ent.rh_enregistrer_avis_a(
            c.etab,
            c.gest,
            SEC,
            v.id,
            &avis("sans_avis", jour(12, 8)),
            j,
            t(9, 10),
        )
        .await,
    );
    invalide(
        ent.rh_enregistrer_avis_a(
            c.etab,
            c.gest,
            SEC,
            v.id,
            &avis("depressif", jour(12, 8)),
            j,
            t(9, 10),
        )
        .await,
    );
    invalide(
        ent.rh_enregistrer_avis_a(
            c.etab,
            c.gest,
            SEC,
            v.id,
            &avis("apte", jour(12, 20)),
            j,
            t(9, 10),
        )
        .await,
    );
    interdit(
        ent.rh_enregistrer_avis_a(
            c.etab,
            cast.prof.user_id,
            "enseignant",
            v.id,
            &avis("apte", jour(12, 8)),
            j,
            t(9, 10),
        )
        .await,
    );
    ent.rh_enregistrer_avis_a(
        c.etab,
        c.gest,
        SEC,
        v.id,
        &avis("apte_amenagements", jour(12, 8)),
        j,
        t(9, 10),
    )
    .await
    .unwrap();
    // Définitif.
    en_conflit(
        ent.rh_enregistrer_avis_a(
            c.etab,
            c.gest,
            SEC,
            v.id,
            &avis("inapte", jour(12, 8)),
            j,
            t(9, 11),
        )
        .await,
    );
    let l = ent
        .rh_visites_a(c.etab, c.gest, SEC, Some("realisee"))
        .await
        .unwrap();
    let la = l.iter().find(|x| x.id == v.id).unwrap();
    assert_eq!(
        (la.avis.as_str(), la.realisee_le),
        ("apte_amenagements", Some(jour(12, 8)))
    );
    assert!(ent
        .rh_visites_a(c.etab, c.gest, SEC, Some("a_demander"))
        .await
        .unwrap()
        .iter()
        .all(|x| x.id != v.id));
}

#[tokio::test]
async fn amenagements_fonctionnels() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    preparer(&ent, &c).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let s = salarie(&ent, &c, agent).await;
    let j = jour(J.0, J.1);
    let amenagement = |texte: &str, visite: Option<Uuid>| DecrireAmenagementBody {
        salarie_id: s.id,
        visite_id: visite,
        description_fonctionnelle: texte.into(),
        du: jour(12, 1),
        au: Some(jour(12, 31)),
    };
    // Une cause ou un diagnostic médical est refusé (R-RH6) ; un texte trop court aussi.
    invalide(
        ent.rh_decrire_amenagement_a(
            c.etab,
            c.gest,
            SEC,
            &amenagement("Suite à sa dépression", None),
            t(9, 9),
        )
        .await,
    );
    invalide(
        ent.rh_decrire_amenagement_a(c.etab, c.gest, SEC, &amenagement("ab", None), t(9, 9))
            .await,
    );
    // Une visite qui n'a pas conclu à « apte avec aménagements » ne justifie pas un aménagement rattaché.
    let v = ent
        .rh_demander_visite_a(c.etab, c.gest, SEC, &visite(s.id, "reprise"), t(9, 9))
        .await
        .unwrap();
    ent.rh_visite_demandee_a(
        c.etab,
        c.gest,
        SEC,
        v.id,
        &VisiteDemandeeBody {
            demandee_le: jour(12, 1),
            prevue_le: None,
        },
    )
    .await
    .unwrap();
    ent.rh_enregistrer_avis_a(
        c.etab,
        c.gest,
        SEC,
        v.id,
        &EnregistrerAvisBody {
            realisee_le: jour(12, 2),
            avis: "apte".into(),
        },
        j,
        t(9, 10),
    )
    .await
    .unwrap();
    invalide(
        ent.rh_decrire_amenagement_a(
            c.etab,
            c.gest,
            SEC,
            &amenagement("Poste assis", Some(v.id)),
            t(9, 11),
        )
        .await,
    );
    // Sans visite rattachée, ou avec une visite « apte avec aménagements » : accepté.
    let a = ent
        .rh_decrire_amenagement_a(
            c.etab,
            c.gest,
            SEC,
            &amenagement("Pas de port de charges de plus de 5 kg", None),
            t(9, 11),
        )
        .await
        .unwrap();
    // Lecture : `rh.dossier.lire` suffit pour la description et les dates ; l'enseignant sans droit est refusé.
    interdit(
        ent.rh_amenagements_a(c.etab, cast.prof.user_id, "enseignant", s.id, j)
            .await,
    );
    donner(&ent, c.etab, c.valid, &["rh.dossier.lire"]).await;
    let l = ent
        .rh_amenagements_a(c.etab, c.valid, COMPTA, s.id, j)
        .await
        .unwrap();
    assert_eq!(l, vec![a.clone()]);
    // Hors période : rien.
    assert!(ent
        .rh_amenagements_a(
            c.etab,
            c.valid,
            COMPTA,
            s.id,
            jour(12, 31) + chrono::Duration::days(5)
        )
        .await
        .unwrap()
        .is_empty());
    // « Mes aménagements » du salarié : sans identifiant, mêmes champs.
    assert_eq!(
        ent.rh_mes_amenagements_a(c.etab, cast.prof.user_id, j)
            .await
            .unwrap(),
        vec![a]
    );
    // Quelqu'un qui n'est pas salarié n'a pas de dossier.
    assert!(ent.rh_mes_amenagements_a(c.etab, c.valid, j).await.is_err());
}

#[tokio::test]
async fn accidents_et_signalement() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    preparer(&ent, &c).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let s = salarie(&ent, &c, agent).await;
    let j = jour(J.0, J.1);
    let acc = |le: NaiveDate, lieu: &str, benin: bool, arret: bool| DeclarerAccidentBody {
        salarie_id: s.id,
        survenu_le: le,
        lieu: lieu.into(),
        benin,
        arret_travail: arret,
    };
    invalide(
        ent.rh_declarer_accident_a(
            c.etab,
            c.gest,
            SEC,
            &acc(jour(12, 8), "lune", false, false),
            j,
            t(9, 9),
        )
        .await,
    );
    invalide(
        ent.rh_declarer_accident_a(
            c.etab,
            c.gest,
            SEC,
            &acc(jour(12, 20), "trajet", false, false),
            j,
            t(9, 9),
        )
        .await,
    );
    invalide(
        ent.rh_declarer_accident_a(
            c.etab,
            c.gest,
            SEC,
            &acc(jour(12, 8), "trajet", true, true),
            j,
            t(9, 9),
        )
        .await,
    );
    // Avec arrêt : déclaration sous 2 jours ouvrés (mercredi 9 → vendredi 11), signalement DSN à 5 jours ouvrés.
    let a = ent
        .rh_declarer_accident_a(
            c.etab,
            c.gest,
            SEC,
            &acc(jour(12, 9), "etablissement", false, true),
            j,
            t(9, 9),
        )
        .await
        .unwrap();
    assert_eq!(a.declaration_due_le, jour(12, 11));
    assert_eq!(a.signalement_dsn_du_le, Some(jour(12, 16)));
    // Bénin : au registre, sans signalement DSN.
    let b = ent
        .rh_declarer_accident_a(
            c.etab,
            c.gest,
            SEC,
            &acc(jour(12, 8), "etablissement", true, false),
            j,
            t(9, 9),
        )
        .await
        .unwrap();
    assert_eq!(b.signalement_dsn_du_le, None);
    let ids = |l: &[AccidentDto]| l.iter().map(|x| x.id).collect::<Vec<_>>();
    let a_traiter = ent.rh_accidents_a(c.etab, c.gest, SEC, true).await.unwrap();
    assert!(ids(&a_traiter).contains(&a.id) && !ids(&a_traiter).contains(&b.id));
    assert!(ids(&ent
        .rh_accidents_a(c.etab, c.gest, SEC, false)
        .await
        .unwrap())
    .contains(&b.id));
    // Déclaration puis signalement : une seule fois chacun, jamais avant l'accident ni dans le futur ; pas de signalement pour un bénin.
    let le = |d: NaiveDate| DateActeBody { le: d };
    invalide(
        ent.rh_accident_declare_a(c.etab, c.gest, SEC, a.id, &le(jour(12, 8)), j)
            .await,
    );
    invalide(
        ent.rh_accident_declare_a(c.etab, c.gest, SEC, a.id, &le(jour(12, 30)), j)
            .await,
    );
    invalide(
        ent.rh_accident_signale_dsn_a(c.etab, c.gest, SEC, b.id, &le(jour(12, 9)), j)
            .await,
    );
    ent.rh_accident_declare_a(c.etab, c.gest, SEC, a.id, &le(jour(12, 9)), j)
        .await
        .unwrap();
    en_conflit(
        ent.rh_accident_declare_a(c.etab, c.gest, SEC, a.id, &le(jour(12, 9)), j)
            .await,
    );
    assert!(
        ids(&ent.rh_accidents_a(c.etab, c.gest, SEC, true).await.unwrap()).contains(&a.id),
        "le signalement DSN reste à faire"
    );
    ent.rh_accident_signale_dsn_a(c.etab, c.gest, SEC, a.id, &le(jour(12, 9)), j)
        .await
        .unwrap();
    en_conflit(
        ent.rh_accident_signale_dsn_a(c.etab, c.gest, SEC, a.id, &le(jour(12, 9)), j)
            .await,
    );
    assert!(!ids(&ent.rh_accidents_a(c.etab, c.gest, SEC, true).await.unwrap()).contains(&a.id));
}

#[tokio::test]
async fn duerp_et_prevention() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    preparer(&ent, &c).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let doc = document(&ent, c.etab, agent).await;
    let j = jour(J.0, J.1);
    invalide(
        ent.rh_nouvelle_version_duerp_a(
            c.etab,
            c.gest,
            SEC,
            &NouvelleVersionDuerpBody {
                date_effet: jour(12, 1),
                document_id: Uuid::new_v4(),
            },
            t(9, 9),
        )
        .await,
    );
    let v1 = ent
        .rh_nouvelle_version_duerp_a(
            c.etab,
            c.gest,
            SEC,
            &NouvelleVersionDuerpBody {
                date_effet: jour(12, 1),
                document_id: doc,
            },
            t(9, 9),
        )
        .await
        .unwrap();
    // Conservation 40 ans (RR-13) ; version suivante numérotée, jamais antérieure à la précédente.
    assert_eq!(
        v1.conserve_jusqu_au,
        NaiveDate::from_ymd_opt(2066, 12, 1).unwrap()
    );
    invalide(
        ent.rh_nouvelle_version_duerp_a(
            c.etab,
            c.gest,
            SEC,
            &NouvelleVersionDuerpBody {
                date_effet: jour(11, 1),
                document_id: doc,
            },
            t(9, 9),
        )
        .await,
    );
    let v2 = ent
        .rh_nouvelle_version_duerp_a(
            c.etab,
            c.gest,
            SEC,
            &NouvelleVersionDuerpBody {
                date_effet: jour(12, 8),
                document_id: doc,
            },
            t(9, 10),
        )
        .await
        .unwrap();
    assert!(v2.numero > v1.numero);
    let versions = ent.rh_versions_duerp_a(c.etab, c.gest, SEC).await.unwrap();
    assert_eq!(versions[0].id, v2.id);
    // Consultation du CSE : une fois, pas dans le futur.
    let le = |d: NaiveDate| DateActeBody { le: d };
    invalide(
        ent.rh_duerp_consulte_cse_a(c.etab, c.gest, SEC, v2.id, &le(jour(12, 30)), j)
            .await,
    );
    ent.rh_duerp_consulte_cse_a(c.etab, c.gest, SEC, v2.id, &le(jour(12, 8)), j)
        .await
        .unwrap();
    en_conflit(
        ent.rh_duerp_consulte_cse_a(c.etab, c.gest, SEC, v2.id, &le(jour(12, 8)), j)
            .await,
    );
    assert!(ent
        .rh_duerp_consulte_cse_a(c.etab, c.gest, SEC, Uuid::new_v4(), &le(jour(12, 8)), j)
        .await
        .is_err());
    // Ajout seul : pas de suppression, pas de réécriture d'une version.
    for sql in [
        "DELETE FROM ent_rh_duerp_version WHERE id = $1",
        "UPDATE ent_rh_duerp_version SET date_effet = date_effet + 1 WHERE id = $1",
        "UPDATE ent_rh_duerp_version SET cse_consulte_le = NULL WHERE id = $1",
    ] {
        assert!(
            sqlx::query(sql)
                .bind(v2.id)
                .execute(ent.pool_verif())
                .await
                .is_err(),
            "{sql}"
        );
    }
    // Plan d'actions.
    let action = |l: &str| AjouterActionBody {
        libelle: l.into(),
        echeance_le: Some(jour(12, 31)),
    };
    invalide(
        ent.rh_ajouter_action_prevention_a(c.etab, c.gest, SEC, v2.id, &action("x"), t(9, 11))
            .await,
    );
    assert!(ent
        .rh_ajouter_action_prevention_a(
            c.etab,
            c.gest,
            SEC,
            Uuid::new_v4(),
            &action("Vérifier les extincteurs"),
            t(9, 11)
        )
        .await
        .is_err());
    let a = ent
        .rh_ajouter_action_prevention_a(
            c.etab,
            c.gest,
            SEC,
            v2.id,
            &action("Vérifier les extincteurs"),
            t(9, 11),
        )
        .await
        .unwrap();
    let b = ent
        .rh_ajouter_action_prevention_a(
            c.etab,
            c.gest,
            SEC,
            v2.id,
            &action("Former deux sauveteurs"),
            t(9, 12),
        )
        .await
        .unwrap();
    invalide(
        ent.rh_etat_action_prevention_a(
            c.etab,
            c.gest,
            SEC,
            a.id,
            &EtatActionBody {
                etat: "terminee".into(),
            },
            j,
            t(9, 13),
        )
        .await,
    );
    ent.rh_etat_action_prevention_a(
        c.etab,
        c.gest,
        SEC,
        a.id,
        &EtatActionBody {
            etat: "faite".into(),
        },
        j,
        t(9, 13),
    )
    .await
    .unwrap();
    en_conflit(
        ent.rh_etat_action_prevention_a(
            c.etab,
            c.gest,
            SEC,
            a.id,
            &EtatActionBody {
                etat: "en_cours".into(),
            },
            j,
            t(9, 14),
        )
        .await,
    );
    let l = ent
        .rh_actions_prevention_a(c.etab, c.gest, SEC, v2.id)
        .await
        .unwrap();
    assert_eq!(l.len(), 2);
    assert_eq!(
        l[0].id, b.id,
        "les actions ouvertes passent avant les actions closes"
    );
    assert_eq!((l[1].etat.as_str(), l[1].faite_le), ("faite", Some(j)));
}

#[tokio::test]
async fn epi_et_affichages() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    preparer(&ent, &c).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let s = salarie(&ent, &c, agent).await;
    let j = jour(J.0, J.1);
    let remise = |d: &str, le: NaiveDate| RemettreEpiBody {
        salarie_id: s.id,
        designation: d.into(),
        remis_le: le,
    };
    invalide(
        ent.rh_remettre_epi_a(c.etab, c.gest, SEC, &remise("", jour(12, 1)), j, t(9, 9))
            .await,
    );
    invalide(
        ent.rh_remettre_epi_a(
            c.etab,
            c.gest,
            SEC,
            &remise("Gants", jour(12, 20)),
            j,
            t(9, 9),
        )
        .await,
    );
    let e = ent
        .rh_remettre_epi_a(
            c.etab,
            c.gest,
            SEC,
            &remise("Gants de manutention", jour(12, 1)),
            j,
            t(9, 9),
        )
        .await
        .unwrap();
    invalide(
        ent.rh_restituer_epi_a(
            c.etab,
            c.gest,
            SEC,
            e.id,
            &DateActeBody { le: jour(11, 30) },
            j,
        )
        .await,
    );
    ent.rh_restituer_epi_a(
        c.etab,
        c.gest,
        SEC,
        e.id,
        &DateActeBody { le: jour(12, 5) },
        j,
    )
    .await
    .unwrap();
    en_conflit(
        ent.rh_restituer_epi_a(
            c.etab,
            c.gest,
            SEC,
            e.id,
            &DateActeBody { le: jour(12, 6) },
            j,
        )
        .await,
    );
    let l = ent.rh_epi_a(c.etab, c.gest, SEC, s.id).await.unwrap();
    assert_eq!(l.len(), 1);
    assert_eq!(l[0].restitue_le, Some(jour(12, 5)));
    // Affichages : les neuf, jamais contrôlés au départ ; un contrôle non conforme exige une note.
    let ctl = |code: &str, conforme: bool, note: Option<&str>| ControlerAffichageBody {
        code: code.into(),
        verifie_le: jour(12, 8),
        conforme,
        note: note.map(Into::into),
    };
    invalide(
        ent.rh_controler_affichage_a(c.etab, c.gest, SEC, &ctl("horloge", true, None), j, t(9, 9))
            .await,
    );
    invalide(
        ent.rh_controler_affichage_a(
            c.etab,
            c.gest,
            SEC,
            &ctl("horaires", false, None),
            j,
            t(9, 9),
        )
        .await,
    );
    ent.rh_controler_affichage_a(
        c.etab,
        c.gest,
        SEC,
        &ctl("horaires", false, Some("Affiche absente du hall")),
        j,
        t(9, 9),
    )
    .await
    .unwrap();
    ent.rh_controler_affichage_a(
        c.etab,
        c.gest,
        SEC,
        &ControlerAffichageBody {
            verifie_le: jour(12, 9),
            ..ctl("horaires", true, None)
        },
        j,
        t(9, 10),
    )
    .await
    .unwrap();
    let l = ent.rh_affichages_a(c.etab, c.gest, SEC).await.unwrap();
    assert_eq!(l.len(), 9);
    let h = l.iter().find(|x| x.code == "horaires").unwrap();
    assert_eq!(
        (h.conforme, h.verifie_le),
        (Some(true), Some(jour(12, 9))),
        "le dernier contrôle l'emporte"
    );
    assert!(l
        .iter()
        .filter(|x| x.code != "horaires")
        .all(|x| x.conforme.is_none() || x.verifie_le.is_some()));
    // Ajout seul : un contrôle ne se réécrit pas.
    assert!(sqlx::query(
        "UPDATE ent_rh_affichage_controle SET conforme = true WHERE etablissement_id = $1"
    )
    .bind(c.etab)
    .execute(ent.pool_verif())
    .await
    .is_err());
}

/// R-RH6 : aucun mot médical dans les colonnes des tables du lot.
#[tokio::test]
async fn schema_sans_colonne_medicale() {
    let Some((ent, _cast)) = labo().await else {
        return;
    };
    let colonnes: Vec<(String, String)> = sqlx::query_as(
        "SELECT table_name::text, column_name::text FROM information_schema.columns WHERE table_schema = 'public' \
           AND table_name IN ('ent_rh_visite', 'ent_rh_amenagement', 'ent_rh_accident', 'ent_rh_duerp_version', \
                              'ent_rh_prevention_action', 'ent_rh_epi_remise', 'ent_rh_affichage_controle')",
    )
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    assert!(colonnes.len() > 40);
    for (t, c) in colonnes {
        for mot in [
            "diagnostic",
            "pathologie",
            "maladie",
            "medic",
            "symptome",
            "blessure",
            "lesion",
            "motif_medical",
            "description_medicale",
        ] {
            assert!(!c.contains(mot), "{t}.{c} : colonne à connotation médicale");
        }
    }
}

#[tokio::test]
async fn annulation_choix_journal_et_fichier_du_duerp() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    preparer(&ent, &c).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let s = salarie(&ent, &c, agent).await;
    interdit(
        ent.rh_sst_salaries_a(c.etab, cast.prof.user_id, "enseignant")
            .await,
    );
    let l = ent.rh_sst_salaries_a(c.etab, c.gest, SEC).await.unwrap();
    assert!(l.iter().any(|x| x.id == s.id));
    let v = ent
        .rh_demander_visite_a(c.etab, c.gest, SEC, &visite(s.id, "embauche"), t(9, 9))
        .await
        .unwrap();
    interdit(
        ent.rh_annuler_visite_a(c.etab, cast.prof.user_id, "enseignant", v.id, t(9, 10))
            .await,
    );
    ent.rh_annuler_visite_a(c.etab, c.gest, SEC, v.id, t(9, 10))
        .await
        .unwrap();
    en_conflit(
        ent.rh_annuler_visite_a(c.etab, c.gest, SEC, v.id, t(9, 11))
            .await,
    );
    // Le journal ne porte que des codes : une ligne pour la création, une pour l'annulation.
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_rh_journal WHERE etablissement_id = $1 AND objet_id = $2 AND detail IS NULL",
    )
    .bind(c.etab)
    .bind(v.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(n, 2);
    let fichier = crate::cahier::FichierDepot {
        nom: "duerp.pdf".into(),
        mime_type: "application/pdf".into(),
        contenu: b"%PDF-1.4\n1 0 obj<<>>endobj\ntrailer<<>>\n%%EOF\n".to_vec(),
    };
    let d = ent
        .rh_televerser_duerp_a(c.etab, c.gest, SEC, jour(12, 1), fichier.clone(), t(9, 12))
        .await
        .unwrap();
    assert_eq!(d.numero, 1);
    let (ext, octets) = ent
        .rh_fichier_duerp_a(c.etab, c.gest, SEC, d.id)
        .await
        .unwrap();
    assert_eq!((ext.as_str(), octets), ("pdf", fichier.contenu));
    interdit(
        ent.rh_fichier_duerp_a(c.etab, cast.cpe.user_id, "cpe", d.id)
            .await,
    );
}
