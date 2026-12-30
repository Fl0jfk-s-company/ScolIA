//! Socle 22, lot C5 : attestations. Tests d'attaque et de parcours contre la base locale de test (feature `labo`).
//! Sans `ENT_DATABASE_URL`, scénarios ignorés.

use super::*;
use crate::competences_c5::{
    AnnulerAttestation, CorrigerAttestation, CreerTypeAttestation, LigneAttestation,
    SaisirAttestations,
};
use crate::tests_evaluations::{labo, monde};
use chrono::{Duration, NaiveDate};
use uuid::Uuid;

fn ligne(eleve: Uuid, statut: &str, le: Option<NaiveDate>) -> LigneAttestation {
    LigneAttestation {
        eleve_id: eleve,
        statut: statut.into(),
        obtenue_le: le,
        reference_externe: None,
    }
}

async fn type_national(ent: &PgEnt, etab: Uuid, dir: Uuid, code: &str) -> Uuid {
    ent.competences_attestation_types_for_actor(etab, dir, "direction")
        .await
        .unwrap()
        .into_iter()
        .find(|t| t.national.as_deref() == Some(code))
        .unwrap_or_else(|| panic!("type national {code}"))
        .id
}

#[tokio::test]
async fn les_types_nationaux_sont_repris_et_l_etablissement_ajoute_les_siens() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir, prof) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.prof.user_id,
    );
    let types = ent
        .competences_attestation_types_for_actor(etab, prof, "prof")
        .await
        .unwrap();
    for code in ["assn", "assr1", "assr2", "aer", "psc", "pix"] {
        assert!(
            types.iter().any(|t| t.national.as_deref() == Some(code)),
            "{code} manque"
        );
    }
    // Reprise idempotente : une seconde lecture ne double rien.
    let n = ent
        .competences_attestation_types_for_actor(etab, dir, "direction")
        .await
        .unwrap()
        .len();
    assert_eq!(n, types.len());
    // Ni la famille ni l'élève.
    for role in ["parent", "eleve"] {
        let r = ent
            .competences_attestation_types_for_actor(etab, cast.parent_lea.user_id, role)
            .await;
        assert!(matches!(r, Err(EntDbError::Forbidden)), "{role} : {r:?}");
    }
    // Un professeur ne crée pas de type ; la direction oui (durée de validité, SST).
    let code = format!("SST{}", &Uuid::new_v4().simple().to_string()[..5]);
    let cmd = || CreerTypeAttestation {
        code: code.clone(),
        libelle: "Sauveteur secouriste du travail".into(),
        duree_validite_mois: Some(24),
    };
    assert!(matches!(
        ent.competences_attestation_type_creer_for_actor(etab, prof, "prof", cmd())
            .await,
        Err(EntDbError::Forbidden)
    ));
    let sst = ent
        .competences_attestation_type_creer_for_actor(etab, dir, "direction", cmd())
        .await
        .unwrap();
    assert_eq!(sst.duree_validite_mois, Some(24));
    assert!(sst.national.is_none());
    // Code déjà pris (y compris un code national) ; durée hors bornes.
    assert!(matches!(
        ent.competences_attestation_type_creer_for_actor(etab, dir, "direction", cmd())
            .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    let pris = CreerTypeAttestation {
        code: "assn".into(),
        libelle: "Autre".into(),
        duree_validite_mois: None,
    };
    assert!(matches!(
        ent.competences_attestation_type_creer_for_actor(etab, dir, "direction", pris)
            .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    let hors = CreerTypeAttestation {
        code: format!("X{}", &Uuid::new_v4().simple().to_string()[..5]),
        libelle: "x".into(),
        duree_validite_mois: Some(0),
    };
    assert!(matches!(
        ent.competences_attestation_type_creer_for_actor(etab, dir, "direction", hors)
            .await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    // Un type archivé ne reçoit plus de saisie ; il ne se rouvre pas (base).
    let arch = ent
        .competences_attestation_type_archiver_for_actor(etab, dir, "direction", sst.id)
        .await
        .unwrap();
    assert!(arch.archive);
    assert!(
        sqlx::query("UPDATE cmp_attestation_type SET archive_le = NULL WHERE id = $1")
            .bind(sst.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM cmp_attestation_type WHERE id = $1")
            .bind(sst.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn la_saisie_en_liste_est_atomique_et_suit_la_portee() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, dir, prof) = (m.etab, cast.direction.user_id, cast.prof.user_id);
    let assn = type_national(&ent, etab, dir, "assn").await;
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let hier = jour - Duration::days(1);

    // Le professeur de la classe saisit pour deux de ses élèves.
    let faites = ent
        .competences_attestations_saisir_for_actor(
            etab,
            prof,
            "prof",
            SaisirAttestations {
                type_id: assn,
                origine: None,
                lignes: vec![
                    ligne(m.eleves[0], "obtenue", Some(hier)),
                    ligne(m.eleves[1], "dispense", None),
                ],
            },
        )
        .await
        .unwrap();
    assert_eq!(faites.len(), 2);
    // CMP-182 : le document existe pour une attestation obtenue, pas pour un « dispensé ».
    let (nom, pdf) = ent
        .competences_attestation_document_for_actor(etab, prof, "prof", faites[0].id)
        .await
        .unwrap();
    assert!(nom.ends_with(".pdf") && pdf.starts_with(b"%PDF"));
    assert!(ent
        .competences_attestation_document_for_actor(etab, prof, "prof", faites[1].id)
        .await
        .is_err());
    assert_eq!(faites[0].version, 1);
    assert_eq!(faites[0].origine, "saisie");
    assert!(
        faites[0].valable_au.is_none(),
        "l'ASSN n'a pas de durée de validité"
    );

    // Un élève hors de ses classes : refus, rien n'est écrit (tout ou rien).
    let hors = ent
        .create_eleve(domain_eleve::CreateEleve {
            etablissement_id: etab,
            nom: "Hors".into(),
            prenom: "Classe".into(),
            ine: None,
            sexe: None,
            date_naissance: None,
            numero_badge: None,
            redoublant: false,
            classe: None,
            regime: None,
            mef: None,
            site: None,
            date_entree: None,
            date_sortie: None,
            motif_sortie: None,
            actor_user_id: None,
        })
        .await
        .unwrap()
        .id;
    // Comme tout élève du labo, il est affecté à une classe (le test de cohérence des statuts les relit tous) : une classe que
    // le professeur n'enseigne pas.
    let annee = ent.referentiel_annee_courante_assuree(etab).await.unwrap();
    let autre_classe = ent
        .referentiel_creer_classe(
            "admin",
            etab,
            Some(annee.id),
            &format!("H-{}", &Uuid::new_v4().simple().to_string()[..6]),
            Some("Hors"),
            Some("4EME"),
        )
        .await
        .unwrap();
    ent.referentiel_affecter_eleve_classe("admin", etab, autre_classe.id, hors, None)
        .await
        .unwrap();
    let r = ent
        .competences_attestations_saisir_for_actor(
            etab,
            prof,
            "prof",
            SaisirAttestations {
                type_id: assn,
                origine: None,
                lignes: vec![
                    ligne(m.eleves[2], "obtenue", Some(hier)),
                    ligne(hors, "obtenue", Some(hier)),
                ],
            },
        )
        .await;
    assert!(matches!(r, Err(EntDbError::Forbidden)), "{r:?}");
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM cmp_attestation WHERE eleve_id = $1")
        .bind(m.eleves[2])
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(n, 0);
    // Le secrétariat saisit pour tous, et l'attestation venue de l'école garde son origine (CC-38).
    let ok = ent
        .competences_attestations_saisir_for_actor(
            etab,
            cast.administratif.user_id,
            "administratif",
            SaisirAttestations {
                type_id: assn,
                origine: Some("ecole".into()),
                lignes: vec![ligne(hors, "obtenue", Some(hier))],
            },
        )
        .await
        .unwrap();
    assert_eq!(ok[0].origine, "ecole");

    // Une attestation déjà active se corrige, elle ne se ressaisit pas ; la liste entière est refusée.
    let r = ent
        .competences_attestations_saisir_for_actor(
            etab,
            prof,
            "prof",
            SaisirAttestations {
                type_id: assn,
                origine: None,
                lignes: vec![
                    ligne(m.eleves[2], "obtenue", Some(hier)),
                    ligne(m.eleves[0], "obtenue", Some(hier)),
                ],
            },
        )
        .await;
    assert!(
        matches!(r, Err(EntDbError::Refus(RefusMetier::Conflit, _))),
        "{r:?}"
    );
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM cmp_attestation WHERE eleve_id = $1")
        .bind(m.eleves[2])
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(n, 0, "la liste refusée n'a rien écrit");

    // Données invalides : date dans l'avenir, obtenue sans date, date sur une dispense, élève deux fois, liste vide.
    for lignes in [
        vec![ligne(
            m.eleves[2],
            "obtenue",
            Some(jour + Duration::days(1)),
        )],
        vec![ligne(m.eleves[2], "obtenue", None)],
        vec![ligne(m.eleves[2], "dispense", Some(hier))],
        vec![
            ligne(m.eleves[2], "obtenue", Some(hier)),
            ligne(m.eleves[2], "obtenue", Some(hier)),
        ],
        vec![],
        vec![ligne(m.eleves[2], "annulee", None)],
    ] {
        let r = ent
            .competences_attestations_saisir_for_actor(
                etab,
                prof,
                "prof",
                SaisirAttestations {
                    type_id: assn,
                    origine: None,
                    lignes,
                },
            )
            .await;
        assert!(
            matches!(r, Err(EntDbError::Refus(RefusMetier::Invalide, _))),
            "{r:?}"
        );
    }
    // Ni la famille ni l'élève ne saisissent.
    let r = ent
        .competences_attestations_saisir_for_actor(
            etab,
            cast.parent_lea.user_id,
            "parent",
            SaisirAttestations {
                type_id: assn,
                origine: None,
                lignes: vec![ligne(m.eleves[0], "obtenue", Some(hier))],
            },
        )
        .await;
    assert!(matches!(r, Err(EntDbError::Forbidden)), "{r:?}");
}

#[tokio::test]
async fn la_famille_ne_voit_que_les_attestations_obtenues() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, dir, prof, sec) = (
        m.etab,
        cast.direction.user_id,
        cast.prof.user_id,
        cast.administratif.user_id,
    );
    let (assn, psc) = (
        type_national(&ent, etab, dir, "assn").await,
        type_national(&ent, etab, dir, "psc").await,
    );
    let hier = ent.aujourdhui_etablissement(etab).await.unwrap() - Duration::days(1);
    let eleve = m.eleves[0];
    ent.competences_attestations_saisir_for_actor(
        etab,
        prof,
        "prof",
        SaisirAttestations {
            type_id: assn,
            origine: None,
            lignes: vec![ligne(eleve, "obtenue", Some(hier))],
        },
    )
    .await
    .unwrap();
    let psc_att = ent
        .competences_attestations_saisir_for_actor(
            etab,
            prof,
            "prof",
            SaisirAttestations {
                type_id: psc,
                origine: None,
                lignes: vec![ligne(eleve, "non_obtenue", None)],
            },
        )
        .await
        .unwrap();

    // R-C15 : « non obtenue » n'est jamais montrée à la famille.
    let famille = ent
        .competences_attestations_eleve_for_actor(etab, cast.parent_lea.user_id, "parent", eleve)
        .await
        .unwrap();
    assert_eq!(famille.len(), 1);
    assert_eq!(famille[0].type_code, "assn");
    // Le personnel de saisie voit tout (sauf les annulées).
    assert_eq!(
        ent.competences_attestations_eleve_for_actor(etab, prof, "prof", eleve)
            .await
            .unwrap()
            .len(),
        2
    );
    // Le parent sans droit sur les notes ne lit rien ; un autre élève non plus.
    let r = ent
        .competences_attestations_eleve_for_actor(etab, cast.parent_tom.user_id, "parent", eleve)
        .await;
    assert!(matches!(r, Err(EntDbError::Forbidden)), "{r:?}");
    let r = ent
        .competences_attestations_eleve_for_actor(
            etab,
            cast.parent_lea.user_id,
            "parent",
            m.eleves[1],
        )
        .await;
    assert!(matches!(r, Err(EntDbError::Forbidden)), "{r:?}");

    // Un essai non obtenu reste parmi les manquants : la nouvelle saisie le remplace, sans doublon et avec son historique.
    let autre = m.eleves[1];
    let essai = ent
        .competences_attestations_saisir_for_actor(
            etab,
            sec,
            "administratif",
            SaisirAttestations {
                type_id: psc,
                origine: None,
                lignes: vec![ligne(autre, "non_obtenue", None)],
            },
        )
        .await
        .unwrap();
    let reussi = ent
        .competences_attestations_saisir_for_actor(
            etab,
            sec,
            "administratif",
            SaisirAttestations {
                type_id: psc,
                origine: None,
                lignes: vec![ligne(autre, "obtenue", Some(hier))],
            },
        )
        .await
        .unwrap();
    assert_eq!(
        (reussi[0].id, reussi[0].statut.as_str(), reussi[0].version),
        (essai[0].id, "obtenue", 2)
    );
    let h = ent
        .competences_attestation_historique_for_actor(etab, dir, "direction", essai[0].id)
        .await
        .unwrap();
    assert_eq!(
        h.iter()
            .map(|x| (x.geste.as_str(), x.statut.as_str()))
            .collect::<Vec<_>>(),
        vec![("saisie", "non_obtenue"), ("correction", "obtenue")]
    );

    // Annulée : disparue pour la famille et le professeur, visible de la direction avec son historique.
    let annulee = ent
        .competences_attestation_annuler_for_actor(
            etab,
            sec,
            "administratif",
            psc_att[0].id,
            AnnulerAttestation {
                version: 1,
                motif: "Saisie sur le mauvais élève".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(annulee.statut, "annulee");
    assert_eq!(
        ent.competences_attestations_eleve_for_actor(etab, prof, "prof", eleve)
            .await
            .unwrap()
            .len(),
        1
    );
    let tout = ent
        .competences_attestations_eleve_for_actor(etab, dir, "direction", eleve)
        .await
        .unwrap();
    assert_eq!(tout.len(), 2);
    // Une nouvelle saisie après annulation est permise ; l'annulée ne change plus.
    ent.competences_attestations_saisir_for_actor(
        etab,
        prof,
        "prof",
        SaisirAttestations {
            type_id: psc,
            origine: None,
            lignes: vec![ligne(eleve, "obtenue", Some(hier))],
        },
    )
    .await
    .unwrap();
    let r = ent
        .competences_attestation_corriger_for_actor(
            etab,
            sec,
            "administratif",
            psc_att[0].id,
            CorrigerAttestation {
                version: 2,
                statut: "obtenue".into(),
                obtenue_le: Some(hier),
                reference_externe: None,
                motif: "x".into(),
                renouvellement: false,
            },
        )
        .await;
    assert!(
        matches!(r, Err(EntDbError::Refus(RefusMetier::Conflit, _))),
        "{r:?}"
    );
    let ancien = ent
        .competences_attestation_historique_for_actor(etab, dir, "direction", psc_att[0].id)
        .await
        .unwrap();
    assert_eq!(
        ancien
            .iter()
            .map(|h| (h.version, h.geste.as_str()))
            .collect::<Vec<_>>(),
        vec![(1, "saisie"), (2, "annulation")]
    );
    assert_eq!(
        ancien[1].motif.as_deref(),
        Some("Saisie sur le mauvais élève")
    );
}

#[tokio::test]
async fn corriger_exige_le_droit_un_motif_et_la_bonne_version() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, dir, prof, sec) = (
        m.etab,
        cast.direction.user_id,
        cast.prof.user_id,
        cast.administratif.user_id,
    );
    let assr1 = type_national(&ent, etab, dir, "assr1").await;
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let (avant, hier) = (jour - Duration::days(30), jour - Duration::days(1));
    let a = ent
        .competences_attestations_saisir_for_actor(
            etab,
            sec,
            "administratif",
            SaisirAttestations {
                type_id: assr1,
                origine: None,
                lignes: vec![ligne(m.eleves[1], "obtenue", Some(avant))],
            },
        )
        .await
        .unwrap()
        .remove(0);
    let cmd = |version: i32, motif: &str| CorrigerAttestation {
        version,
        statut: "obtenue".into(),
        obtenue_le: Some(hier),
        reference_externe: Some("ASSR-42".into()),
        motif: motif.into(),
        renouvellement: false,
    };
    // Le professeur ne corrige pas.
    assert!(matches!(
        ent.competences_attestation_corriger_for_actor(
            etab,
            prof,
            "prof",
            a.id,
            cmd(1, "Date erronée")
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    // Motif obligatoire.
    for motif in ["", "   ", "ligne\nbrisée"] {
        let r = ent
            .competences_attestation_corriger_for_actor(
                etab,
                sec,
                "administratif",
                a.id,
                cmd(1, motif),
            )
            .await;
        assert!(
            matches!(r, Err(EntDbError::Refus(RefusMetier::Invalide, _))),
            "{motif:?} : {r:?}"
        );
    }
    // Correction, puis lecture périmée refusée (modification concurrente).
    let b = ent
        .competences_attestation_corriger_for_actor(
            etab,
            sec,
            "administratif",
            a.id,
            cmd(1, "Date erronée"),
        )
        .await
        .unwrap();
    assert_eq!(
        (b.version, b.obtenue_le, b.reference_externe.as_deref()),
        (2, Some(hier), Some("ASSR-42"))
    );
    let r = ent
        .competences_attestation_corriger_for_actor(etab, dir, "direction", a.id, cmd(1, "Autre"))
        .await;
    assert!(
        matches!(r, Err(EntDbError::Refus(RefusMetier::Conflit, _))),
        "{r:?}"
    );
    // Un élève, un type : l'historique garde l'ancienne date (CC-40).
    let h = ent
        .competences_attestation_historique_for_actor(etab, dir, "direction", a.id)
        .await
        .unwrap();
    assert_eq!(h.len(), 2);
    assert_eq!(h[0].obtenue_le, Some(avant));
    assert_eq!(h[1].obtenue_le, Some(hier));
    let r = ent
        .competences_attestation_historique_for_actor(etab, prof, "prof", a.id)
        .await;
    assert!(matches!(r, Err(EntDbError::Forbidden)));

    // Gardes de la base, même pour le propriétaire des tables.
    for sql in [
        "DELETE FROM cmp_attestation",
        "UPDATE cmp_attestation SET statut = 'dispense', obtenue_le = NULL WHERE id = $1",
        "UPDATE cmp_attestation SET eleve_id = gen_random_uuid() WHERE id = $1",
        "UPDATE cmp_attestation_historique SET motif = 'x'",
        "DELETE FROM cmp_attestation_historique",
    ] {
        let q = sqlx::query(sql);
        let q = if sql.contains("$1") { q.bind(a.id) } else { q };
        assert!(
            q.execute(ent.pool_verif()).await.is_err(),
            "{sql} doit être refusé"
        );
    }
}

#[tokio::test]
async fn les_attestations_a_renouveler_et_manquantes_se_listent() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, dir, prof, sec) = (
        m.etab,
        cast.direction.user_id,
        cast.prof.user_id,
        cast.administratif.user_id,
    );
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    // SST : validité 12 mois. Obtenue il y a 400 jours (expirée), puis un renouvellement la repousse (CC-41).
    let code = format!("SST{}", &Uuid::new_v4().simple().to_string()[..5]);
    let sst = ent
        .competences_attestation_type_creer_for_actor(
            etab,
            dir,
            "direction",
            CreerTypeAttestation {
                code,
                libelle: "SST".into(),
                duree_validite_mois: Some(12),
            },
        )
        .await
        .unwrap();
    let a = ent
        .competences_attestations_saisir_for_actor(
            etab,
            prof,
            "prof",
            SaisirAttestations {
                type_id: sst.id,
                origine: None,
                lignes: vec![ligne(
                    m.eleves[0],
                    "obtenue",
                    Some(jour - Duration::days(400)),
                )],
            },
        )
        .await
        .unwrap()
        .remove(0);
    assert!(a.valable_au.unwrap() < jour);
    let liste = ent
        .competences_attestations_a_renouveler_for_actor(etab, sec, "administratif", Some(30))
        .await
        .unwrap();
    let la = liste
        .iter()
        .find(|x| x.attestation_id == a.id)
        .expect("l'expirée est listée");
    assert!(la.expiree);
    assert!(matches!(
        ent.competences_attestations_a_renouveler_for_actor(etab, prof, "prof", None)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let b = ent
        .competences_attestation_corriger_for_actor(
            etab,
            sec,
            "administratif",
            a.id,
            CorrigerAttestation {
                version: 1,
                statut: "obtenue".into(),
                obtenue_le: Some(jour),
                reference_externe: None,
                motif: "Recyclage suivi".into(),
                renouvellement: true,
            },
        )
        .await
        .unwrap();
    assert!(b.valable_au.unwrap() > jour + Duration::days(300));
    let liste = ent
        .competences_attestations_a_renouveler_for_actor(etab, sec, "administratif", Some(30))
        .await
        .unwrap();
    assert!(
        liste.iter().all(|x| x.attestation_id != a.id),
        "renouvelée : elle sort de la liste"
    );
    let h = ent
        .competences_attestation_historique_for_actor(etab, dir, "direction", a.id)
        .await
        .unwrap();
    assert_eq!(h[1].geste, "renouvellement");

    // Manquantes : l'élève dispensé n'est pas un manque ; les deux autres de la classe le sont.
    let assn = type_national(&ent, etab, dir, "assn").await;
    let hier = jour - Duration::days(1);
    ent.competences_attestations_saisir_for_actor(
        etab,
        sec,
        "administratif",
        SaisirAttestations {
            type_id: assn,
            origine: None,
            lignes: vec![
                ligne(m.eleves[0], "obtenue", Some(hier)),
                ligne(m.eleves[1], "dispense", None),
            ],
        },
    )
    .await
    .unwrap();
    let manquantes = ent
        .competences_attestations_manquantes_for_actor(etab, dir, "direction", assn, m.classe)
        .await
        .unwrap();
    let ids: Vec<Uuid> = manquantes.iter().map(|x| x.eleve_id).collect();
    assert!(ids.contains(&m.eleves[2]));
    assert!(!ids.contains(&m.eleves[0]) && !ids.contains(&m.eleves[1]));
    assert!(matches!(
        ent.competences_attestations_manquantes_for_actor(etab, prof, "prof", assn, m.classe)
            .await,
        Err(EntDbError::Forbidden)
    ));
}
