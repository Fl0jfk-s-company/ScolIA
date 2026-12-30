//! Socle 49 (paie) : confidentialité et droits du calcul et du bulletin (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | R-RH58 : sans `paie.calculer`, ni taux ni montant d'impôt, à la lecture comme à la validation ; lecture journalisée | `la_direction_ne_voit_pas_l_impot` |
//! | personne ne fixe son propre profil de cotisation ; l'affectation est journalisée | `pas_son_propre_profil` |
//! | deux contrats sur le mois : ce salarié seul est écarté et nommé, les autres sont calculés | `deux_contrats_dans_le_mois` |
//! | la direction transmet l'écriture entière à la comptabilité sans voir ni net ni impôt | `ecriture_transmise_par_la_direction` |
//! | le bulletin au coffre n'est lu que par son titulaire, même avec `documents.personnels.lire` | `bulletin_au_coffre_pour_son_seul_titulaire` |

use super::*;
use crate::tests_agenda_ag0::labo;
use crate::tests_paie_rh1::*;
use crate::tests_paie_rh12::{
    contrat_signe, jour, profil, referentiel_employeur, referentiel_national, EMP,
};
use crate::tests_paie_rh2::{cdi, droits_contrat, signature};
use ent_types::paie_rh::*;
use uuid::Uuid;

struct Banc {
    c: Cadre,
    salarie: Uuid,
    contrat: Uuid,
}

/// Un salarié (le professeur) sous CDI, avec son profil ; `gest` calcule, `valid` valide seulement.
async fn banc(ent: &PgEnt, cast: &crate::seed::LaboCast) -> Banc {
    referentiel_national(ent).await;
    let c = cadre(ent, cast).await;
    droits_contrat(ent, cast).await;
    donner(ent, c.etab, c.valid, &["rh.parametrer", "paie.valider"]).await;
    donner(ent, c.etab, c.gest, &["paie.calculer"]).await;
    let agent = agent_de(ent, c.etab, cast.prof.user_id).await;
    let s = salarie(ent, &c, agent).await;
    let contrat = contrat_signe(ent, &c, s.id, jour(9, 1), 250_000).await;
    ent.paie_profil_affecter_a(
        c.etab,
        c.gest,
        SEC,
        contrat,
        &profil("non_cadre", Some("a1"), jour(9, 1)),
        t(7, 12),
    )
    .await
    .unwrap();
    referentiel_employeur(ent, &c, EMP).await;
    Banc {
        c,
        salarie: s.id,
        contrat,
    }
}

fn octobre(c: &Cadre) -> CalculerPaieBody {
    CalculerPaieBody {
        employeur_id: c.employeur,
        annee: 2026,
        mois: 10,
        variables: vec![],
    }
}

fn rien_sur_l_impot(d: &CalculPaieDto) {
    for b in &d.bulletins {
        assert_eq!(
            (
                b.pas_centimes,
                b.net_imposable_centimes,
                b.net_a_payer_centimes
            ),
            (0, 0, 0)
        );
        assert!(
            b.empreinte.is_empty(),
            "l'empreinte est calculée sur le taux"
        );
        assert!(!b.lignes.iter().any(|l| l.rubrique == "prelevement_source"));
        assert!(b.brut_centimes > 0 && !b.lignes.is_empty());
    }
    let json = serde_json::to_string(d).unwrap();
    assert!(!json.contains("prelevement_source"), "{json}");
}

#[tokio::test]
async fn la_direction_ne_voit_pas_l_impot() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let b = banc(&ent, &cast).await;
    let k = ent
        .paie_calculer_a(b.c.etab, b.c.gest, SEC, &octobre(&b.c), t(10, 9))
        .await
        .unwrap();
    assert!(k.bulletins[0].pas_centimes > 0);
    let vu = ent
        .paie_calcul_a(b.c.etab, b.c.valid, COMPTA, k.id)
        .await
        .unwrap();
    rien_sur_l_impot(&vu);
    let gest = ent
        .paie_calcul_a(b.c.etab, b.c.gest, SEC, k.id)
        .await
        .unwrap();
    assert_eq!(gest.bulletins[0].pas_centimes, k.bulletins[0].pas_centimes);
    assert_eq!(
        gest.bulletins[0].net_a_payer_centimes,
        k.bulletins[0].net_a_payer_centimes
    );
    let lectures: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_rh_journal WHERE etablissement_id = $1 AND action = 'calcul_lu' AND objet_id = $2",
    )
    .bind(b.c.etab)
    .bind(k.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(lectures, 2);
    let v = ent
        .paie_valider_a(b.c.etab, b.c.valid, COMPTA, k.id, t(10, 12))
        .await
        .unwrap();
    rien_sur_l_impot(&v);
}

#[tokio::test]
async fn pas_son_propre_profil() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let b = banc(&ent, &cast).await;
    // Le professeur, salarié, reçoit le droit de calculer : pas pour son propre contrat.
    donner(&ent, b.c.etab, cast.prof.user_id, &["paie.calculer"]).await;
    let corps = profil("cadre", Some("b2"), jour(11, 1));
    interdit(
        ent.paie_profil_affecter_a(
            b.c.etab,
            cast.prof.user_id,
            "prof",
            b.contrat,
            &corps,
            t(7, 13),
        )
        .await,
    );
    let p = ent
        .paie_profil_affecter_a(b.c.etab, b.c.gest, SEC, b.contrat, &corps, t(7, 13))
        .await
        .unwrap();
    let (qui, salarie): (Uuid, Uuid) = sqlx::query_as(
        "SELECT acteur_user_id, salarie_id FROM ent_rh_journal \
          WHERE etablissement_id = $1 AND action = 'profil_affecte' AND objet_id = $2",
    )
    .bind(b.c.etab)
    .bind(p.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!((qui, salarie), (b.c.gest, b.salarie));
}

#[tokio::test]
async fn deux_contrats_dans_le_mois() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    referentiel_national(&ent).await;
    let c = cadre(&ent, &cast).await;
    droits_contrat(&ent, &cast).await;
    donner(&ent, c.etab, c.valid, &["rh.parametrer"]).await;
    donner(&ent, c.etab, c.gest, &["paie.calculer"]).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let s = salarie(&ent, &c, agent).await;
    let cdd = PreparerContratBody {
        type_contrat: "cdd".into(),
        motif_cdd: Some("accroissement_temporaire".into()),
        au: Some(jour(10, 15)),
        ..cdi(jour(9, 1))
    };
    for (corps, du) in [(cdd, jour(9, 1)), (cdi(jour(10, 16)), jour(10, 16))] {
        let k = ent
            .rh_preparer_contrat_a(c.etab, c.gest, SEC, s.id, &corps, t(7, 9))
            .await
            .unwrap();
        ent.rh_signer_contrat_a(
            c.etab,
            c.valid,
            COMPTA,
            k.id,
            &signature(),
            t(7, 10),
            jour(12, 7),
        )
        .await
        .unwrap();
        ent.rh_fixer_remuneration_a(
            c.etab,
            c.valid,
            COMPTA,
            k.id,
            &FixerRemunerationBody {
                du,
                salaire_base_mensuel_centimes: 250_000,
                taux_horaire_centimes: None,
            },
            t(7, 11),
        )
        .await
        .unwrap();
        ent.paie_profil_affecter_a(
            c.etab,
            c.gest,
            SEC,
            k.id,
            &profil("non_cadre", Some("a1"), du),
            t(7, 12),
        )
        .await
        .unwrap();
    }
    // Un second salarié, sous un seul contrat : lui doit être payé.
    let autre = agent_de(&ent, c.etab, cast.cpe.user_id).await;
    let s2 = salarie(&ent, &c, autre).await;
    let k2 = contrat_signe(&ent, &c, s2.id, jour(9, 1), 250_000).await;
    ent.paie_profil_affecter_a(
        c.etab,
        c.gest,
        SEC,
        k2,
        &profil("non_cadre", Some("a1"), jour(9, 1)),
        t(7, 12),
    )
    .await
    .unwrap();
    referentiel_employeur(&ent, &c, EMP).await;
    let p = ent
        .paie_precontrole_a(c.etab, c.gest, SEC, c.employeur, 2026, 10)
        .await
        .unwrap();
    assert!(
        p.manques.iter().any(|m| m.contains("deux contrats")),
        "{p:?}"
    );
    let o = ent
        .paie_calculer_a(c.etab, c.gest, SEC, &octobre(&c), t(10, 9))
        .await
        .unwrap();
    assert_eq!(
        o.bulletins.len(),
        1,
        "seul le salarié à un contrat a un bulletin"
    );
    assert_eq!(o.bulletins[0].salarie_id, s2.id);
    assert_eq!(o.sans_bulletin.len(), 1, "{:?}", o.sans_bulletin);
    assert!(o.sans_bulletin[0].contains("hors de ScolIA"));
    let relu = ent.paie_calcul_a(c.etab, c.gest, SEC, o.id).await.unwrap();
    assert_eq!(relu.sans_bulletin, o.sans_bulletin);
    // Le mois d'octobre validé ou non, novembre n'a qu'un contrat par salarié.
    ent.paie_annuler_a(c.etab, c.gest, SEC, o.id, "essai terminé", t(10, 10))
        .await
        .unwrap();
    let nov = CalculerPaieBody {
        mois: 11,
        ..octobre(&c)
    };
    let k = ent
        .paie_calculer_a(c.etab, c.gest, SEC, &nov, t(11, 9))
        .await
        .unwrap();
    assert_eq!(k.bulletins.len(), 2);
    assert!(k.sans_bulletin.is_empty());
}

struct CachetDepot;

impl crate::documents::CachetEtablissement for CachetDepot {
    fn sceller(
        &self,
        _: Uuid,
        pdf: &[u8],
    ) -> Result<crate::documents::Scelle, crate::documents::ErreurCachet> {
        Ok(crate::documents::Scelle {
            octets: pdf.to_vec(),
            cle_ref: "cle-test".into(),
        })
    }
}

#[tokio::test]
async fn bulletin_au_coffre_pour_son_seul_titulaire() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let b = banc(&ent, &cast).await;
    donner(
        &ent,
        b.c.etab,
        b.c.valid,
        &[
            "documents.emettre",
            "documents.personnels.lire",
            "documents.registre.lire",
        ],
    )
    .await;
    let k = ent
        .paie_calculer_a(b.c.etab, b.c.gest, SEC, &octobre(&b.c), t(10, 9))
        .await
        .unwrap();
    let rendu = crate::documents_pdf::RenduPdfDocuments;
    let cachet = CachetDepot;
    let moteur = crate::documents_repo::Moteur {
        rendu: &rendu,
        cachet: &cachet,
        url_verification: "https://test.scolia.fr/verifier",
    };
    let direction = crate::Acteur {
        etablissement_id: b.c.etab,
        user_id: b.c.valid,
        role: COMPTA,
    };
    let (_, depot) = ent
        .paie_valider_et_deposer_a(&direction, k.id, t(10, 12), &moteur)
        .await
        .unwrap();
    assert_eq!(depot.unwrap().deposes, 1);
    let document: Uuid = sqlx::query_scalar(
        "SELECT id FROM ent_doc_document WHERE etablissement_id = $1 AND source_brique = 'paie' AND source_id = $2",
    )
    .bind(b.c.etab)
    .bind(k.bulletins[0].id.unwrap())
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!(matches!(
        ent.lire_document_for_actor(&direction, document, None)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let registre = ent
        .registre_for_actor(
            &direction,
            crate::documents_repo::FiltreRegistre {
                nature_code: Some("paie.bulletin".into()),
                limite: Some(500),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    let ligne = registre
        .iter()
        .find(|l| l.document_id == document)
        .expect("au registre");
    assert!(ligne.titre_neutre_servi);
    let titulaire = crate::Acteur {
        etablissement_id: b.c.etab,
        user_id: cast.prof.user_id,
        role: "prof",
    };
    assert!(ent
        .lire_document_for_actor(&titulaire, document, None)
        .await
        .is_ok());
}

#[tokio::test]
async fn ecriture_transmise_par_la_direction() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let b = banc(&ent, &cast).await;
    donner(&ent, b.c.etab, b.c.gest, &["comptabilite.parametrer"]).await;
    let entite = ent_types::comptabilite::CreerEntiteBody {
        raison_sociale: "OGEC".into(),
        siren: None,
        regime: None,
        seuil_double_validation_centimes: None,
    };
    ent.cg_creer_entite_a(b.c.etab, b.c.gest, SEC, &entite, t(7, 9))
        .await
        .unwrap();
    ent.cg_ouvrir_exercice_a(
        b.c.etab,
        b.c.gest,
        SEC,
        &ent_types::comptabilite::OuvrirExerciceBody {
            du: chrono::NaiveDate::from_ymd_opt(2026, 9, 1).unwrap(),
            au: chrono::NaiveDate::from_ymd_opt(2027, 8, 31).unwrap(),
        },
        t(7, 9),
    )
    .await
    .unwrap();
    let k = ent
        .paie_calculer_a(b.c.etab, b.c.gest, SEC, &octobre(&b.c), t(10, 9))
        .await
        .unwrap();
    ent.paie_valider_a(b.c.etab, b.c.valid, COMPTA, k.id, t(10, 10))
        .await
        .unwrap();
    let dir = cast.direction.user_id;
    donner(
        &ent,
        b.c.etab,
        dir,
        &["paie.valider", "comptabilite.saisir"],
    )
    .await;

    let sans_impot = |d: &ent_types::paie_rh19c::EcriturePaieDto| {
        assert!(!d.lignes.is_empty() && d.ecart_centimes == 0);
        assert!(!d.lignes.iter().any(|l| {
            l.libelle == ent_paie::ecritures::LIBELLE_NET
                || l.libelle == ent_paie::ecritures::LIBELLE_PAS
        }));
    };
    let apercu = ent
        .paie_ecriture_journal_apercu_a(b.c.etab, dir, "direction", k.id)
        .await
        .unwrap();
    sans_impot(&apercu);
    let transmise = ent
        .paie_ecriture_journal_transmettre_a(b.c.etab, dir, "direction", k.id, t(10, 11))
        .await
        .expect("l'écriture entière est équilibrée");
    sans_impot(&transmise);
    assert!(transmise.ecriture_id.is_some());
    // Qui établit la paie voit les deux lignes.
    let entiere = ent
        .paie_ecriture_journal_apercu_a(b.c.etab, b.c.gest, SEC, k.id)
        .await
        .unwrap();
    // La part retraite de la réduction générale n'est reportée qu'une fois : la dette aux autres organismes est exactement la
    // somme de leurs lignes de bulletin.
    let autres = [
        "retraite_complementaire_t1",
        "retraite_complementaire_t2",
        "ceg_t1",
        "ceg_t2",
        "cet",
        "apec",
        "prevoyance",
        "mutuelle",
        "reduction_generale_retraite",
    ];
    let lignes = || k.bulletins.iter().flat_map(|x| &x.lignes);
    assert!(lignes().any(|l| l.rubrique == "reduction_generale_retraite"));
    let attendu: i64 = lignes()
        .filter(|l| autres.contains(&l.rubrique.as_str()))
        .map(|l| l.montant_sal_centimes + l.montant_pat_centimes)
        .sum();
    let du = entiere
        .lignes
        .iter()
        .find(|l| l.compte_numero == "437000")
        .expect("compte des autres organismes");
    assert_eq!(du.credit_centimes, attendu);
    assert!(entiere
        .lignes
        .iter()
        .any(|l| l.libelle == ent_paie::ecritures::LIBELLE_NET));
}
