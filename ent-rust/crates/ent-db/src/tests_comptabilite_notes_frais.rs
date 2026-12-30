//! Socle 48 (comptabilité), lot CG6b : notes de frais (feature `labo`, base locale ; sans `ENT_DATABASE_URL`, scénarios ignorés).
//!
//! | Règle | Test |
//! |---|---|
//! | circuit agent → responsable → comptable → règlement, écritures équilibrées, tiers « personnel » | `cg6b_circuit_complet` |
//! | R-CG54 : notes visibles de l'agent, du valideur, du comptable seulement ; consultation journalisée ; totaux par personne | `cg6b_visibilite_et_totaux` |
//! | R-CG23 : personne ne valide, ne comptabilise ni ne règle sa propre note | `cg6b_separation_des_taches` |
//! | barème kilométrique : tranches, cumul annuel, recalcul à la soumission, barème paramétré | `cg6b_bareme_kilometrique` |
//! | plafonds : dérogation de ligne, direction au-delà du plafond de note, note de la direction, ancienneté | `cg6b_plafonds_et_direction` |
//! | refus, renvoi, annulation motivés ; états définitifs | `cg6b_decisions_motivees` |
//! | gardes de base (transitions, suppression, lignes figées, valideur ≠ agent) | `cg6b_gardes_de_base` |

use super::*;
use crate::tests_agenda_ag0::labo;
use crate::tests_comptabilite_achats::*;
use crate::tests_paie_rh1::*;
use ent_types::comptabilite_notes_frais::*;
use uuid::Uuid;

const PROF: &str = "prof";
const CPE: &str = "cpe";

struct Notes {
    c: Ach,
    /// Agent qui avance les frais.
    prof: Uuid,
    /// Second agent (visibilité).
    cpe: Uuid,
}

/// Le professeur et le CPE déposent (`achats.demander`) ; la comptabilité valide (responsable) ; la direction décide ; le secrétariat
/// comptabilise et paramètre ; la direction constate aussi le remboursement.
async fn cadre_notes(ent: &PgEnt, cast: &crate::seed::LaboCast) -> Notes {
    let c = cadre_achats(
        ent,
        cast,
        &["fournisseurs.gerer"],
        &[
            "budget.voter",
            "paiements_fournisseurs.valider",
            "fournisseurs.iban.valider",
        ],
        &["achats.valider"],
    )
    .await;
    let (prof, cpe) = (cast.prof.user_id, cast.cpe.user_id);
    donner(ent, c.etab, prof, &["achats.demander"]).await;
    donner(ent, c.etab, cpe, &["achats.demander"]).await;
    Notes { c, prof, cpe }
}

/// Fichier déposé par `agent` : objet du registre du socle 7 et geste de dépôt, comme le fait la route de dépôt.
async fn justificatif(ent: &PgEnt, etab: Uuid, agent: Uuid) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_objet (id, etablissement_id, cle_objet, taille, sha256, mime) VALUES ($1, $2, $3, 10, $4, 'image/jpeg')")
        .bind(id)
        .bind(etab)
        .bind(format!("{etab}/notes-frais/{id}.jpg"))
        .bind(id.simple().to_string().repeat(2))
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_cg_geste (id, etablissement_id, acteur_user_id, action, objet_id, detail) \
         VALUES (gen_random_uuid(), $1, $2, 'note_frais_modifiee', $3, 'justificatif_depose')",
    )
    .bind(etab)
    .bind(agent)
    .bind(id)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    id
}

fn depense(
    nature: &str,
    libelle: &str,
    ttc: i64,
    tva_bp: i32,
    objet: Option<Uuid>,
) -> LigneNoteFraisBody {
    LigneNoteFraisBody {
        date_depense: Some(d(2026, 12, 5)),
        nature: nature.into(),
        libelle: libelle.into(),
        montant_ttc_centimes: Some(ttc),
        tva_bp: Some(tva_bp),
        justificatif_objet_id: objet,
        ..Default::default()
    }
}

fn trajet(km: i32, cv: i16) -> LigneNoteFraisBody {
    LigneNoteFraisBody {
        date_depense: Some(d(2026, 12, 8)),
        nature: "kilometrique".into(),
        libelle: "Visite d'un stage".into(),
        trajet: Some("Rouen - Caen".into()),
        distance_km: Some(km),
        cv_fiscaux: Some(cv),
        ..Default::default()
    }
}

fn note(objet: &str, lignes: Vec<LigneNoteFraisBody>) -> CreerNoteFraisBody {
    CreerNoteFraisBody {
        objet: objet.into(),
        lignes,
    }
}

fn introuvable<T: std::fmt::Debug>(r: Result<T, EntDbError>) {
    assert!(
        matches!(
            r,
            Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
        ),
        "{r:?}"
    );
}

/// Somme (débit, crédit) des lignes d'une écriture, pour un compte (ou tous).
async fn mouvement(ent: &PgEnt, etab: Uuid, ecriture: Uuid, compte: Option<&str>) -> (i64, i64) {
    sqlx::query_as(
        "SELECT COALESCE(sum(l.debit_centimes), 0)::BIGINT, COALESCE(sum(l.credit_centimes), 0)::BIGINT FROM ent_cg_ecriture_ligne l \
           JOIN ent_cg_compte k ON k.etablissement_id = l.etablissement_id AND k.id = l.compte_id \
          WHERE l.etablissement_id = $1 AND l.ecriture_id = $2 AND ($3::TEXT IS NULL OR k.numero = $3)",
    )
    .bind(etab)
    .bind(ecriture)
    .bind(compte)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap()
}

async fn ecriture_de(ent: &PgEnt, etab: Uuid, note: Uuid) -> Uuid {
    sqlx::query_scalar(
        "SELECT ecriture_id FROM ent_cg_note_frais WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(note)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap()
}

/// Note soumise à validation du responsable, prête à l'emploi.
async fn note_soumise(
    ent: &PgEnt,
    n: &Notes,
    agent: Uuid,
    role: &str,
    lignes: Vec<LigneNoteFraisBody>,
) -> NoteFraisDetailDto {
    let b = ent
        .cg_creer_note_frais_a(
            n.c.etab,
            agent,
            role,
            &note("Colloque à Rouen", lignes),
            t(11, 9),
        )
        .await
        .unwrap();
    ent.cg_soumettre_note_frais_a(
        n.c.etab,
        agent,
        role,
        b.note.id,
        &SoumettreNoteFraisBody::default(),
        t(11, 10),
    )
    .await
    .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn cg6b_circuit_complet() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let n = cadre_notes(&ent, &cast).await;
    let etab = n.c.etab;
    let ticket = justificatif(&ent, etab, n.prof).await;
    // Sans droit de dépôt : ni la comptabilité (valideur) ni la direction ne créent une note.
    interdit(
        ent.cg_creer_note_frais_a(
            etab,
            n.c.compta,
            COMPTA,
            &note("x", vec![depense("repas", "x", 100, 0, None)]),
            t(11, 9),
        )
        .await,
    );
    interdit(
        ent.cg_creer_note_frais_a(etab, n.c.dir, DIR, &note("x", vec![]), t(11, 9))
            .await,
    );
    // Brouillon : un repas à 10 % de TVA, un transport sans TVA.
    let b = ent
        .cg_creer_note_frais_a(
            etab,
            n.prof,
            PROF,
            &note(
                "Colloque à Rouen",
                vec![
                    depense("repas", "Déjeuner", 2_400, 1_000, Some(ticket)),
                    depense("transport", "Billet de train", 1_200, 0, Some(ticket)),
                ],
            ),
            t(11, 9),
        )
        .await
        .unwrap();
    assert!(b.note.numero.starts_with("NF-2026-") && b.note.etat == "brouillon");
    assert_eq!(
        (
            b.note.total_ht_centimes,
            b.note.total_tva_centimes,
            b.note.total_ttc_centimes
        ),
        (3_382, 218, 3_600)
    );
    assert_eq!(b.lignes.len(), 2);
    assert_eq!(
        (
            b.lignes[0].compte_numero.as_str(),
            b.lignes[1].compte_numero.as_str()
        ),
        ("625600", "625100")
    );
    // Ni comptabiliser ni régler un brouillon.
    en_conflit(
        ent.cg_comptabiliser_note_frais_a(etab, n.c.sec, SEC, b.note.id, t(11, 9))
            .await,
    );
    // Soumission : responsable attendu, plafond non atteint.
    let s = ent
        .cg_soumettre_note_frais_a(
            etab,
            n.prof,
            PROF,
            b.note.id,
            &SoumettreNoteFraisBody::default(),
            t(11, 10),
        )
        .await
        .unwrap();
    assert_eq!(
        (
            s.note.etat.as_str(),
            s.note.etape_attendue.as_deref(),
            s.note.niveau_requis.as_deref()
        ),
        ("soumise", Some("responsable"), Some("responsable"))
    );
    en_conflit(
        ent.cg_soumettre_note_frais_a(
            etab,
            n.prof,
            PROF,
            b.note.id,
            &SoumettreNoteFraisBody::default(),
            t(11, 10),
        )
        .await,
    );
    // Le responsable (comptabilité, `achats.valider`) valide ; la note n'est pas encore comptabilisée.
    let v = ent
        .cg_valider_note_frais_a(etab, n.c.compta, COMPTA, b.note.id, t(11, 11))
        .await
        .unwrap();
    assert_eq!(
        (v.note.etat.as_str(), v.note.valide_1_par_user_id),
        ("validee", Some(n.c.compta))
    );
    // Comptabilisation par le secrétariat (`comptabilite.saisir`) : tiers « personnel », écriture validée, équilibrée.
    interdit(
        ent.cg_comptabiliser_note_frais_a(etab, n.prof, PROF, b.note.id, t(11, 12))
            .await,
    );
    let c = ent
        .cg_comptabiliser_note_frais_a(etab, n.c.sec, SEC, b.note.id, t(11, 12))
        .await
        .unwrap();
    assert_eq!(c.note.etat, "comptabilisee");
    assert!(c
        .note
        .tiers_numero
        .as_deref()
        .is_some_and(|t| t.starts_with('S') && t.len() == 7));
    let e = ecriture_de(&ent, etab, b.note.id).await;
    // TVA non récupérable par défaut (D-048) : la charge est portée TTC.
    assert_eq!(mouvement(&ent, etab, e, Some("625600")).await, (2_400, 0));
    assert_eq!(mouvement(&ent, etab, e, Some("625100")).await, (1_200, 0));
    assert_eq!(mouvement(&ent, etab, e, Some("421000")).await, (0, 3_600));
    let (d_tot, c_tot) = mouvement(&ent, etab, e, None).await;
    assert_eq!((d_tot, c_tot), (3_600, 3_600));
    en_conflit(
        ent.cg_comptabiliser_note_frais_a(etab, n.c.sec, SEC, b.note.id, t(11, 13))
            .await,
    );
    // Remboursement : droit `paiements_fournisseurs.valider`, moyen contrôlé, une seule fois.
    interdit(
        ent.cg_regler_note_frais_a(
            etab,
            n.prof,
            PROF,
            b.note.id,
            &ReglerNoteFraisBody {
                moyen: "virement".into(),
                reference: None,
            },
            t(12, 9),
        )
        .await,
    );
    invalide(
        ent.cg_regler_note_frais_a(
            etab,
            n.c.dir,
            DIR,
            b.note.id,
            &ReglerNoteFraisBody {
                moyen: "especes".into(),
                reference: None,
            },
            t(12, 9),
        )
        .await,
    );
    let p = ent
        .cg_regler_note_frais_a(
            etab,
            n.c.dir,
            DIR,
            b.note.id,
            &ReglerNoteFraisBody {
                moyen: "virement".into(),
                reference: Some("VIR-0042".into()),
            },
            t(12, 9),
        )
        .await
        .unwrap();
    assert_eq!(p.note.etat, "payee");
    let r = p.reglement.expect("règlement consigné");
    assert_eq!(
        (r.moyen.as_str(), r.montant_centimes, r.reference.as_deref()),
        ("virement", 3_600, Some("VIR-0042"))
    );
    en_conflit(
        ent.cg_regler_note_frais_a(
            etab,
            n.c.dir,
            DIR,
            b.note.id,
            &ReglerNoteFraisBody {
                moyen: "virement".into(),
                reference: None,
            },
            t(12, 10),
        )
        .await,
    );
    // L'écriture de banque solde le tiers : débit du 421, crédit du 512.
    let banque: (i64, i64) = sqlx::query_as(
        "SELECT COALESCE(sum(l.debit_centimes), 0)::BIGINT, COALESCE(sum(l.credit_centimes), 0)::BIGINT FROM ent_cg_ecriture_ligne l \
           JOIN ent_cg_compte k ON k.etablissement_id = l.etablissement_id AND k.id = l.compte_id \
           JOIN ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id \
          WHERE l.etablissement_id = $1 AND e.origine_type = 'reglement_note_frais' AND k.numero IN ('421000', '512000')",
    )
    .bind(etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(banque, (3_600, 3_600));
    // Historique complet, dans l'ordre.
    let h: Vec<&str> = p.decisions.iter().map(|x| x.etape.as_str()).collect();
    assert_eq!(
        h,
        vec!["soumission", "responsable", "comptabilisation", "reglement"]
    );
    // Le tiers de l'agent est réutilisé pour une seconde note.
    let ticket = justificatif(&ent, etab, n.prof).await;
    let n2 = note_soumise(
        &ent,
        &n,
        n.prof,
        PROF,
        vec![depense(
            "fournitures",
            "Cartouches",
            1_000,
            2_000,
            Some(ticket),
        )],
    )
    .await;
    ent.cg_valider_note_frais_a(etab, n.c.compta, COMPTA, n2.note.id, t(11, 11))
        .await
        .unwrap();
    let c2 = ent
        .cg_comptabiliser_note_frais_a(etab, n.c.sec, SEC, n2.note.id, t(11, 12))
        .await
        .unwrap();
    assert_eq!(c2.note.tiers_numero, c.note.tiers_numero);
}

#[tokio::test(flavor = "multi_thread")]
async fn cg6b_visibilite_et_totaux() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let n = cadre_notes(&ent, &cast).await;
    let etab = n.c.etab;
    let ticket = justificatif(&ent, etab, n.prof).await;
    let s = note_soumise(
        &ent,
        &n,
        n.prof,
        PROF,
        vec![depense("repas", "Déjeuner", 2_000, 1_000, Some(ticket))],
    )
    .await;
    let id = s.note.id;
    // L'agent voit la sienne ; un autre agent ne la voit pas, et ne sait même pas qu'elle existe ; la direction non plus (hors son étape).
    assert_eq!(
        ent.cg_note_frais_a(etab, n.prof, PROF, id, t(11, 11))
            .await
            .unwrap()
            .note
            .id,
        id
    );
    introuvable(ent.cg_note_frais_a(etab, n.cpe, CPE, id, t(11, 11)).await);
    introuvable(ent.cg_note_frais_a(etab, n.c.dir, DIR, id, t(11, 11)).await);
    // Listes : « mes », « à valider » (étape du valideur), « toutes » réservée au valideur et au comptable.
    let mes = |portee: &str| FiltreNotesFrais {
        portee: Some(portee.into()),
        etat: None,
    };
    assert_eq!(
        ent.cg_notes_frais_a(etab, n.prof, PROF, &mes("mes"))
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(ent
        .cg_notes_frais_a(etab, n.cpe, CPE, &mes("mes"))
        .await
        .unwrap()
        .is_empty());
    assert_eq!(
        ent.cg_notes_frais_a(etab, n.c.compta, COMPTA, &mes("a_valider"))
            .await
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        ent.cg_notes_frais_a(etab, n.c.compta, COMPTA, &mes("toutes"))
            .await
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        ent.cg_notes_frais_a(etab, n.c.sec, SEC, &mes("toutes"))
            .await
            .unwrap()
            .len(),
        1
    );
    interdit(ent.cg_notes_frais_a(etab, n.cpe, CPE, &mes("toutes")).await);
    interdit(
        ent.cg_notes_frais_a(etab, n.c.dir, DIR, &mes("toutes"))
            .await,
    );
    interdit(
        ent.cg_notes_frais_a(etab, n.cpe, CPE, &mes("a_valider"))
            .await,
    );
    invalide(
        ent.cg_notes_frais_a(etab, n.prof, PROF, &mes("autre"))
            .await,
    );
    // Le comptable et le valideur consultent : chaque consultation est journalisée (CGA-281) ; celle de l'agent ne l'est pas.
    ent.cg_note_frais_a(etab, n.c.compta, COMPTA, id, t(11, 12))
        .await
        .unwrap();
    ent.cg_note_frais_a(etab, n.c.sec, SEC, id, t(11, 13))
        .await
        .unwrap();
    let nb: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_cg_geste WHERE etablissement_id = $1 AND action = 'note_frais_consultee' AND objet_id = $2")
        .bind(etab)
        .bind(id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(nb, 2);
    // Totaux par personne : la direction les voit, sans aucun détail ; l'agent simple n'y a pas droit.
    let totaux = ent
        .cg_notes_frais_totaux_a(etab, n.c.dir, DIR)
        .await
        .unwrap();
    assert_eq!(
        totaux,
        vec![TotalNotesFraisAgentDto {
            agent_user_id: n.prof,
            nb_notes: 1,
            total_ttc_centimes: 2_000
        }]
    );
    interdit(ent.cg_notes_frais_totaux_a(etab, n.cpe, CPE).await);
    // Un brouillon n'entre pas dans les totaux.
    ent.cg_creer_note_frais_a(
        etab,
        n.cpe,
        CPE,
        &note("Brouillon", vec![depense("repas", "x", 500, 0, None)]),
        t(11, 9),
    )
    .await
    .unwrap();
    assert_eq!(
        ent.cg_notes_frais_totaux_a(etab, n.c.dir, DIR)
            .await
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn cg6b_separation_des_taches() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let n = cadre_notes(&ent, &cast).await;
    let etab = n.c.etab;
    let ticket = justificatif(&ent, etab, n.c.compta).await;
    // La comptabilité peut aussi avancer des frais : elle ne valide pas sa propre note (R-CG23).
    donner(&ent, etab, n.c.compta, &["achats.demander"]).await;
    let s = note_soumise(
        &ent,
        &n,
        n.c.compta,
        COMPTA,
        vec![depense("repas", "Déjeuner", 2_000, 0, Some(ticket))],
    )
    .await;
    en_conflit(
        ent.cg_valider_note_frais_a(etab, n.c.compta, COMPTA, s.note.id, t(11, 11))
            .await,
    );
    en_conflit(
        ent.cg_decider_note_frais_a(
            etab,
            n.c.compta,
            COMPTA,
            s.note.id,
            false,
            &DecisionNoteFraisBody {
                motif: Some("non".into()),
            },
            t(11, 11),
        )
        .await,
    );
    // Ni le secrétariat qui n'a pas le droit de valider, ni l'agent d'à côté.
    interdit(
        ent.cg_valider_note_frais_a(etab, n.cpe, CPE, s.note.id, t(11, 11))
            .await,
    );
    interdit(
        ent.cg_valider_note_frais_a(etab, n.c.sec, SEC, s.note.id, t(11, 11))
            .await,
    );
    // Un autre responsable valide.
    donner(&ent, etab, n.c.sec, &["achats.valider"]).await;
    ent.cg_valider_note_frais_a(etab, n.c.sec, SEC, s.note.id, t(11, 11))
        .await
        .unwrap();
    // Le comptable ne comptabilise pas sa propre note : la comptabilité (agent) a aussi le droit de saisir.
    donner(
        &ent,
        etab,
        n.c.compta,
        &["comptabilite.saisir", "comptabilite.valider"],
    )
    .await;
    en_conflit(
        ent.cg_comptabiliser_note_frais_a(etab, n.c.compta, COMPTA, s.note.id, t(11, 12))
            .await,
    );
    ent.cg_comptabiliser_note_frais_a(etab, n.c.sec, SEC, s.note.id, t(11, 12))
        .await
        .unwrap();
    // Ni ne rembourse la sienne.
    donner(&ent, etab, n.c.compta, &["paiements_fournisseurs.valider"]).await;
    en_conflit(
        ent.cg_regler_note_frais_a(
            etab,
            n.c.compta,
            COMPTA,
            s.note.id,
            &ReglerNoteFraisBody {
                moyen: "cheque".into(),
                reference: None,
            },
            t(12, 9),
        )
        .await,
    );
    let r = ent
        .cg_regler_note_frais_a(
            etab,
            n.c.dir,
            DIR,
            s.note.id,
            &ReglerNoteFraisBody {
                moyen: "cheque".into(),
                reference: None,
            },
            t(12, 9),
        )
        .await
        .unwrap();
    assert_eq!(r.note.etat, "payee");
}

#[tokio::test(flavor = "multi_thread")]
async fn cg6b_bareme_kilometrique() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let n = cadre_notes(&ent, &cast).await;
    let etab = n.c.etab;
    // Barème de l'année : créé au premier usage, à confirmer, cinq tranches de puissance.
    let b = ent
        .cg_note_frais_bareme_a(etab, n.prof, PROF, 2026, t(11, 9))
        .await
        .unwrap();
    assert_eq!(b.len(), 5);
    assert!(b.iter().all(|x| x.a_confirmer));
    interdit(
        ent.cg_note_frais_bareme_a(etab, n.c.dir, DIR, 2026, t(11, 9))
            .await,
    );
    // Estimation d'un trajet de 5 CV : 100 km à 0,636 €.
    let e = ent
        .cg_note_frais_estimer_km_a(
            etab,
            n.prof,
            PROF,
            &EstimerKmQuery {
                date: Some(d(2026, 12, 8)),
                distance_km: 100,
                cv_fiscaux: 5,
            },
            t(11, 9),
        )
        .await
        .unwrap();
    assert_eq!((e.cumul_avant_km, e.indemnite_centimes), (0, 6_360));
    invalide(
        ent.cg_note_frais_estimer_km_a(
            etab,
            n.prof,
            PROF,
            &EstimerKmQuery {
                date: None,
                distance_km: 0,
                cv_fiscaux: 5,
            },
            t(11, 9),
        )
        .await,
    );
    // Une note : 4 000 km puis 2 000 km (5 CV) ; la seconde ligne franchit 5 000 km et passe à la tranche suivante.
    let b = ent
        .cg_creer_note_frais_a(
            etab,
            n.prof,
            PROF,
            &note(
                "Tournée des stages",
                vec![trajet(4_000, 5), trajet(2_000, 5)],
            ),
            t(11, 9),
        )
        .await
        .unwrap();
    assert_eq!(b.lignes[0].montant_ttc_centimes, 254_400);
    assert_eq!(
        (b.lignes[1].cumul_avant_km, b.lignes[1].montant_ttc_centimes),
        (Some(4_000), 99_300)
    );
    assert_eq!(b.note.total_ttc_centimes, 353_700);
    assert!(b
        .lignes
        .iter()
        .all(|l| l.montant_tva_centimes == 0 && l.justificatif_objet_id.is_none()));
    // Une indemnité kilométrique ne demande pas de justificatif : la note se soumet (plafond de note dépassé → direction).
    let a = ent
        .cg_soumettre_note_frais_a(
            etab,
            n.prof,
            PROF,
            b.note.id,
            &SoumettreNoteFraisBody {
                derogation_plafond_motif: Some("tournée annuelle".into()),
            },
            t(11, 10),
        )
        .await
        .unwrap();
    assert_eq!(
        (
            a.note.niveau_requis.as_deref(),
            a.note.etape_attendue.as_deref()
        ),
        (Some("direction"), Some("responsable"))
    );
    // Le cumul suit les notes soumises : 6 000 km déjà indemnisés.
    let e = ent
        .cg_note_frais_estimer_km_a(
            etab,
            n.prof,
            PROF,
            &EstimerKmQuery {
                date: Some(d(2026, 12, 8)),
                distance_km: 1_000,
                cv_fiscaux: 5,
            },
            t(11, 11),
        )
        .await
        .unwrap();
    assert_eq!((e.cumul_avant_km, e.indemnite_centimes), (6_000, 35_700));
    // Un autre agent a son propre cumul.
    let e = ent
        .cg_note_frais_estimer_km_a(
            etab,
            n.cpe,
            CPE,
            &EstimerKmQuery {
                date: Some(d(2026, 12, 8)),
                distance_km: 1_000,
                cv_fiscaux: 5,
            },
            t(11, 11),
        )
        .await
        .unwrap();
    assert_eq!(e.cumul_avant_km, 0);
    // Deux brouillons de 4 000 km créés avant toute soumission : le second soumis est rechiffré sur le cumul du moment.
    let x = ent
        .cg_creer_note_frais_a(
            etab,
            n.cpe,
            CPE,
            &note("Tournée A", vec![trajet(4_000, 5)]),
            t(11, 9),
        )
        .await
        .unwrap();
    let y = ent
        .cg_creer_note_frais_a(
            etab,
            n.cpe,
            CPE,
            &note("Tournée B", vec![trajet(4_000, 5)]),
            t(11, 9),
        )
        .await
        .unwrap();
    assert_eq!(
        (x.note.total_ttc_centimes, y.note.total_ttc_centimes),
        (254_400, 254_400)
    );
    let y = ent
        .cg_soumettre_note_frais_a(
            etab,
            n.cpe,
            CPE,
            y.note.id,
            &SoumettreNoteFraisBody {
                derogation_plafond_motif: Some("tournée".into()),
            },
            t(11, 10),
        )
        .await
        .unwrap();
    assert_eq!(y.note.total_ttc_centimes, 254_400);
    let x = ent
        .cg_soumettre_note_frais_a(
            etab,
            n.cpe,
            CPE,
            x.note.id,
            &SoumettreNoteFraisBody {
                derogation_plafond_motif: Some("tournée".into()),
            },
            t(11, 11),
        )
        .await
        .unwrap();
    // f(8000) - f(4000) = (8000 × 0,357 + 1 395) - 2 544 = 1 707 €.
    assert_eq!(
        (x.lignes[0].cumul_avant_km, x.note.total_ttc_centimes),
        (Some(4_000), 170_700)
    );
    // Contrôles de forme.
    invalide(
        ent.cg_creer_note_frais_a(etab, n.prof, PROF, &note("x", vec![trajet(0, 5)]), t(11, 9))
            .await,
    );
    invalide(
        ent.cg_creer_note_frais_a(
            etab,
            n.prof,
            PROF,
            &note("x", vec![trajet(10, 0)]),
            t(11, 9),
        )
        .await,
    );
    invalide(
        ent.cg_creer_note_frais_a(
            etab,
            n.prof,
            PROF,
            &note(
                "x",
                vec![LigneNoteFraisBody {
                    trajet: None,
                    ..trajet(10, 5)
                }],
            ),
            t(11, 9),
        )
        .await,
    );
    // Paramétrage du barème : réservé à `comptabilite.parametrer`, bornes contrôlées, la ligne devient « confirmée ».
    let cible = ent
        .cg_note_frais_bareme_a(etab, n.c.sec, SEC, 2026, t(11, 9))
        .await
        .unwrap()
        .into_iter()
        .find(|x| x.cv_min == 5)
        .unwrap();
    interdit(
        ent.cg_note_frais_bareme_modifier_a(
            etab,
            n.prof,
            PROF,
            cible.id,
            &ModifierBaremeKmBody::default(),
            t(11, 9),
        )
        .await,
    );
    invalide(
        ent.cg_note_frais_bareme_modifier_a(
            etab,
            n.c.sec,
            SEC,
            cible.id,
            &ModifierBaremeKmBody {
                tranche1_milli: Some(0),
                ..Default::default()
            },
            t(11, 9),
        )
        .await,
    );
    invalide(
        ent.cg_note_frais_bareme_modifier_a(
            etab,
            n.c.sec,
            SEC,
            cible.id,
            &ModifierBaremeKmBody {
                d1_max_km: Some(30_000),
                ..Default::default()
            },
            t(11, 9),
        )
        .await,
    );
    let m = ent
        .cg_note_frais_bareme_modifier_a(
            etab,
            n.c.sec,
            SEC,
            cible.id,
            &ModifierBaremeKmBody {
                tranche1_milli: Some(650),
                ..Default::default()
            },
            t(11, 9),
        )
        .await
        .unwrap();
    assert!(!m.a_confirmer && m.tranche1_milli == 650);
    introuvable(
        ent.cg_note_frais_bareme_modifier_a(
            etab,
            n.c.sec,
            SEC,
            Uuid::new_v4(),
            &ModifierBaremeKmBody::default(),
            t(11, 9),
        )
        .await,
    );
    // L'année suivante reprend le barème de l'année précédente (à confirmer de nouveau).
    let suivant = ent
        .cg_note_frais_bareme_a(etab, n.prof, PROF, 2027, t(11, 9))
        .await
        .unwrap();
    assert!(
        suivant.iter().all(|x| x.a_confirmer)
            && suivant
                .iter()
                .any(|x| x.cv_min == 5 && x.tranche1_milli == 650)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn cg6b_plafonds_et_direction() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let n = cadre_notes(&ent, &cast).await;
    let etab = n.c.etab;
    let ticket = justificatif(&ent, etab, n.prof).await;
    // Réglages : valeurs par défaut, bornes, droit.
    let p = ent
        .cg_note_frais_parametres_a(etab, n.prof, PROF)
        .await
        .unwrap();
    assert_eq!(
        (
            p.plafond_note_centimes,
            p.plafond_ligne_centimes,
            p.anciennete_max_jours
        ),
        (50_000, 30_000, 365)
    );
    interdit(ent.cg_note_frais_parametres_a(etab, n.c.dir, DIR).await);
    interdit(
        ent.cg_note_frais_parametres_modifier_a(
            etab,
            n.prof,
            PROF,
            &ModifierNoteFraisParametreBody::default(),
            t(11, 9),
        )
        .await,
    );
    invalide(
        ent.cg_note_frais_parametres_modifier_a(
            etab,
            n.c.sec,
            SEC,
            &ModifierNoteFraisParametreBody {
                anciennete_max_jours: Some(0),
                ..Default::default()
            },
            t(11, 9),
        )
        .await,
    );
    let p = ent
        .cg_note_frais_parametres_modifier_a(
            etab,
            n.c.sec,
            SEC,
            &ModifierNoteFraisParametreBody {
                plafond_note_centimes: Some(10_000),
                plafond_ligne_centimes: Some(5_000),
                ..Default::default()
            },
            t(11, 9),
        )
        .await
        .unwrap();
    assert_eq!(
        (
            p.plafond_note_centimes,
            p.plafond_ligne_centimes,
            p.anciennete_max_jours
        ),
        (10_000, 5_000, 365)
    );
    // Une ligne au-dessus du plafond de ligne exige un motif de dérogation.
    let b = ent
        .cg_creer_note_frais_a(
            etab,
            n.prof,
            PROF,
            &note(
                "Matériel",
                vec![depense(
                    "fournitures",
                    "Imprimante",
                    6_000,
                    2_000,
                    Some(ticket),
                )],
            ),
            t(11, 9),
        )
        .await
        .unwrap();
    assert!(b.alertes.iter().any(|a| a.contains("plafond de ligne")));
    en_conflit(
        ent.cg_soumettre_note_frais_a(
            etab,
            n.prof,
            PROF,
            b.note.id,
            &SoumettreNoteFraisBody::default(),
            t(11, 10),
        )
        .await,
    );
    let s = ent
        .cg_soumettre_note_frais_a(
            etab,
            n.prof,
            PROF,
            b.note.id,
            &SoumettreNoteFraisBody {
                derogation_plafond_motif: Some("urgence pédagogique".into()),
            },
            t(11, 10),
        )
        .await
        .unwrap();
    assert_eq!(
        (
            s.note.niveau_requis.as_deref(),
            s.note.derogation_plafond_motif.as_deref()
        ),
        (Some("responsable"), Some("urgence pédagogique"))
    );
    // Trois lignes de 40 € (120 €) : sous le plafond de ligne, au-dessus du plafond de note → responsable puis direction.
    let ticket = justificatif(&ent, etab, n.cpe).await;
    let l = |x: &str| depense("repas", x, 4_000, 0, Some(ticket));
    let s = note_soumise(&ent, &n, n.cpe, CPE, vec![l("a"), l("b"), l("c")]).await;
    assert_eq!(
        (
            s.note.niveau_requis.as_deref(),
            s.note.etape_attendue.as_deref()
        ),
        (Some("direction"), Some("responsable"))
    );
    // La direction n'a pas la main à l'étape du responsable, et ne voit pas la note.
    interdit(
        ent.cg_valider_note_frais_a(etab, n.c.dir, DIR, s.note.id, t(11, 11))
            .await,
    );
    introuvable(
        ent.cg_note_frais_a(etab, n.c.dir, DIR, s.note.id, t(11, 11))
            .await,
    );
    let v = ent
        .cg_valider_note_frais_a(etab, n.c.compta, COMPTA, s.note.id, t(11, 11))
        .await
        .unwrap();
    assert_eq!(
        (v.note.etat.as_str(), v.note.etape_attendue.as_deref()),
        ("soumise", Some("direction"))
    );
    // Le responsable n'est pas la direction : il ne valide pas deux fois, même avec le droit de la direction.
    donner(&ent, etab, n.c.compta, &["budget.voter"]).await;
    en_conflit(
        ent.cg_valider_note_frais_a(etab, n.c.compta, COMPTA, s.note.id, t(11, 12))
            .await,
    );
    // La direction voit désormais la note qui l'attend, puis la valide.
    assert_eq!(
        ent.cg_notes_frais_a(
            etab,
            n.c.dir,
            DIR,
            &FiltreNotesFrais {
                portee: Some("a_valider".into()),
                etat: None
            }
        )
        .await
        .unwrap()
        .len(),
        1
    );
    let v = ent
        .cg_valider_note_frais_a(etab, n.c.dir, DIR, s.note.id, t(11, 13))
        .await
        .unwrap();
    assert_eq!(
        (
            v.note.etat.as_str(),
            v.note.valide_2_par_user_id,
            v.note.valide_1_par_user_id
        ),
        ("validee", Some(n.c.dir), Some(n.c.compta))
    );
    // Note d'un détenteur de `budget.voter` : une seule validation, celle d'une autre personne de la direction.
    donner(&ent, etab, n.c.dir, &["achats.demander"]).await;
    donner(&ent, etab, n.c.sec, &["budget.voter"]).await;
    let ticket = justificatif(&ent, etab, n.c.dir).await;
    let sd = note_soumise(
        &ent,
        &n,
        n.c.dir,
        DIR,
        vec![depense("repas", "Repas d'accueil", 2_000, 0, Some(ticket))],
    )
    .await;
    assert_eq!(
        (
            sd.note.niveau_requis.as_deref(),
            sd.note.etape_attendue.as_deref()
        ),
        (Some("direction"), Some("direction"))
    );
    en_conflit(
        ent.cg_valider_note_frais_a(etab, n.c.dir, DIR, sd.note.id, t(11, 11))
            .await,
    );
    interdit(
        ent.cg_valider_note_frais_a(etab, n.cpe, CPE, sd.note.id, t(11, 11))
            .await,
    );
    let vd = ent
        .cg_valider_note_frais_a(etab, n.c.sec, SEC, sd.note.id, t(11, 11))
        .await
        .unwrap();
    assert_eq!(
        (
            vd.note.etat.as_str(),
            vd.note.valide_1_par_user_id,
            vd.note.valide_2_par_user_id
        ),
        ("validee", Some(n.c.sec), None)
    );
    // Dépense trop ancienne : refusée à la soumission ; dépense datée du futur : refusée à la saisie.
    let ticket = justificatif(&ent, etab, n.prof).await;
    let mut vieille = depense("repas", "Ancien repas", 1_000, 0, Some(ticket));
    vieille.date_depense = Some(d(2024, 1, 10));
    let o = ent
        .cg_creer_note_frais_a(etab, n.prof, PROF, &note("Ancien", vec![vieille]), t(11, 9))
        .await
        .unwrap();
    en_conflit(
        ent.cg_soumettre_note_frais_a(
            etab,
            n.prof,
            PROF,
            o.note.id,
            &SoumettreNoteFraisBody::default(),
            t(11, 10),
        )
        .await,
    );
    assert!(o.alertes.iter().any(|a| a.contains("plus de 365 jours")));
    let mut futur = depense("repas", "Demain", 1_000, 0, Some(ticket));
    futur.date_depense = Some(d(2026, 12, 25));
    invalide(
        ent.cg_creer_note_frais_a(etab, n.prof, PROF, &note("Futur", vec![futur]), t(11, 9))
            .await,
    );
    // Contrôles de forme des lignes.
    invalide(
        ent.cg_creer_note_frais_a(
            etab,
            n.prof,
            PROF,
            &note("", vec![depense("repas", "x", 100, 0, None)]),
            t(11, 9),
        )
        .await,
    );
    invalide(
        ent.cg_creer_note_frais_a(
            etab,
            n.prof,
            PROF,
            &note("x", vec![depense("cadeau", "x", 100, 0, None)]),
            t(11, 9),
        )
        .await,
    );
    invalide(
        ent.cg_creer_note_frais_a(
            etab,
            n.prof,
            PROF,
            &note("x", vec![depense("repas", "x", 0, 0, None)]),
            t(11, 9),
        )
        .await,
    );
    invalide(
        ent.cg_creer_note_frais_a(
            etab,
            n.prof,
            PROF,
            &note("x", vec![depense("repas", "x", 100, 4_000, None)]),
            t(11, 9),
        )
        .await,
    );
    invalide(
        ent.cg_creer_note_frais_a(
            etab,
            n.prof,
            PROF,
            &note(
                "x",
                vec![depense("repas", "x", 100, 0, Some(Uuid::new_v4()))],
            ),
            t(11, 9),
        )
        .await,
    );
    let mut hors_charge = depense("repas", "x", 100, 0, None);
    hors_charge.compte_numero = Some("512000".into());
    invalide(
        ent.cg_creer_note_frais_a(etab, n.prof, PROF, &note("x", vec![hors_charge]), t(11, 9))
            .await,
    );
    // Justificatif d'un autre établissement : introuvable, sans révéler son existence.
    let autre = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_objet (id, etablissement_id, cle_objet, taille, sha256) VALUES ($1, $2, $3, 1, $4)")
        .bind(autre)
        .bind(Uuid::new_v4())
        .bind("x")
        .bind("0".repeat(64))
        .execute(ent.pool_verif())
        .await
        .ok();
    invalide(
        ent.cg_creer_note_frais_a(
            etab,
            n.prof,
            PROF,
            &note("x", vec![depense("repas", "x", 100, 0, Some(autre))]),
            t(11, 9),
        )
        .await,
    );
    // Dépense sans justificatif : acceptée en brouillon, refusée à la soumission.
    let sans = ent
        .cg_creer_note_frais_a(
            etab,
            n.prof,
            PROF,
            &note("Sans ticket", vec![depense("repas", "x", 100, 0, None)]),
            t(11, 9),
        )
        .await
        .unwrap();
    assert!(sans
        .alertes
        .iter()
        .any(|a| a.contains("justificatif manquant")));
    en_conflit(
        ent.cg_soumettre_note_frais_a(
            etab,
            n.prof,
            PROF,
            sans.note.id,
            &SoumettreNoteFraisBody::default(),
            t(11, 10),
        )
        .await,
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn cg6b_decisions_motivees() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let n = cadre_notes(&ent, &cast).await;
    let etab = n.c.etab;
    let ticket = justificatif(&ent, etab, n.prof).await;
    let motif = |m: &str| DecisionNoteFraisBody {
        motif: Some(m.into()),
    };
    let sans_motif = DecisionNoteFraisBody::default();
    // Renvoi : motif obligatoire ; l'agent corrige (lignes remplacées), puis soumet de nouveau.
    let s = note_soumise(
        &ent,
        &n,
        n.prof,
        PROF,
        vec![depense("repas", "Déjeuner", 2_000, 0, Some(ticket))],
    )
    .await;
    invalide(
        ent.cg_decider_note_frais_a(
            etab,
            n.c.compta,
            COMPTA,
            s.note.id,
            true,
            &sans_motif,
            t(11, 11),
        )
        .await,
    );
    interdit(
        ent.cg_decider_note_frais_a(etab, n.cpe, CPE, s.note.id, true, &motif("x"), t(11, 11))
            .await,
    );
    let r = ent
        .cg_decider_note_frais_a(
            etab,
            n.c.compta,
            COMPTA,
            s.note.id,
            true,
            &motif("Ticket illisible"),
            t(11, 11),
        )
        .await
        .unwrap();
    assert_eq!(
        (r.note.etat.as_str(), r.note.motif_decision.as_deref()),
        ("a_completer", Some("Ticket illisible"))
    );
    // Un autre agent ne modifie pas la note d'autrui ; l'agent oui, sans toucher aux montants figés ailleurs.
    interdit(
        ent.cg_modifier_note_frais_a(
            etab,
            n.cpe,
            CPE,
            s.note.id,
            &ModifierNoteFraisBody {
                objet: Some("x".into()),
                lignes: None,
            },
            t(11, 12),
        )
        .await,
    );
    let m = ent
        .cg_modifier_note_frais_a(
            etab,
            n.prof,
            PROF,
            s.note.id,
            &ModifierNoteFraisBody {
                objet: Some("Colloque corrigé".into()),
                lignes: Some(vec![depense("repas", "Déjeuner", 2_200, 0, Some(ticket))]),
            },
            t(11, 12),
        )
        .await
        .unwrap();
    assert_eq!(
        (
            m.note.objet.as_str(),
            m.note.total_ttc_centimes,
            m.lignes.len()
        ),
        ("Colloque corrigé", 2_200, 1)
    );
    let s2 = ent
        .cg_soumettre_note_frais_a(
            etab,
            n.prof,
            PROF,
            s.note.id,
            &SoumettreNoteFraisBody::default(),
            t(11, 13),
        )
        .await
        .unwrap();
    assert_eq!(s2.note.etat, "soumise");
    // Une note soumise ne se modifie plus.
    en_conflit(
        ent.cg_modifier_note_frais_a(
            etab,
            n.prof,
            PROF,
            s.note.id,
            &ModifierNoteFraisBody {
                objet: Some("y".into()),
                lignes: None,
            },
            t(11, 14),
        )
        .await,
    );
    // Refus : motif obligatoire, état définitif.
    invalide(
        ent.cg_decider_note_frais_a(
            etab,
            n.c.compta,
            COMPTA,
            s.note.id,
            false,
            &sans_motif,
            t(11, 15),
        )
        .await,
    );
    let f = ent
        .cg_decider_note_frais_a(
            etab,
            n.c.compta,
            COMPTA,
            s.note.id,
            false,
            &motif("Dépense personnelle"),
            t(11, 15),
        )
        .await
        .unwrap();
    assert_eq!(f.note.etat, "refusee");
    en_conflit(
        ent.cg_modifier_note_frais_a(
            etab,
            n.prof,
            PROF,
            s.note.id,
            &ModifierNoteFraisBody {
                objet: Some("z".into()),
                lignes: None,
            },
            t(11, 16),
        )
        .await,
    );
    en_conflit(
        ent.cg_soumettre_note_frais_a(
            etab,
            n.prof,
            PROF,
            s.note.id,
            &SoumettreNoteFraisBody::default(),
            t(11, 16),
        )
        .await,
    );
    en_conflit(
        ent.cg_valider_note_frais_a(etab, n.c.compta, COMPTA, s.note.id, t(11, 16))
            .await,
    );
    en_conflit(
        ent.cg_annuler_note_frais_a(etab, n.prof, PROF, s.note.id, &motif("x"), t(11, 16))
            .await,
    );
    // Annulation : l'agent tant que la note n'est pas validée, avec motif ; un valideur ou le comptable avant la comptabilisation.
    let a = note_soumise(
        &ent,
        &n,
        n.prof,
        PROF,
        vec![depense("repas", "Déjeuner", 2_000, 0, Some(ticket))],
    )
    .await;
    invalide(
        ent.cg_annuler_note_frais_a(etab, n.prof, PROF, a.note.id, &sans_motif, t(11, 11))
            .await,
    );
    interdit(
        ent.cg_annuler_note_frais_a(etab, n.cpe, CPE, a.note.id, &motif("x"), t(11, 11))
            .await,
    );
    let an = ent
        .cg_annuler_note_frais_a(etab, n.prof, PROF, a.note.id, &motif("Doublon"), t(11, 11))
        .await
        .unwrap();
    assert_eq!(
        (an.note.etat.as_str(), an.note.annulee_motif.as_deref()),
        ("annulee", Some("Doublon"))
    );
    let v = note_soumise(
        &ent,
        &n,
        n.prof,
        PROF,
        vec![depense("repas", "Déjeuner", 2_000, 0, Some(ticket))],
    )
    .await;
    ent.cg_valider_note_frais_a(etab, n.c.compta, COMPTA, v.note.id, t(11, 11))
        .await
        .unwrap();
    // Validée : l'agent ne l'annule plus ; le comptable le peut.
    en_conflit(
        ent.cg_annuler_note_frais_a(etab, n.prof, PROF, v.note.id, &motif("x"), t(11, 12))
            .await,
    );
    let an = ent
        .cg_annuler_note_frais_a(
            etab,
            n.c.sec,
            SEC,
            v.note.id,
            &motif("Pièce non conforme"),
            t(11, 12),
        )
        .await
        .unwrap();
    assert_eq!(an.note.etat, "annulee");
    // Comptabilisée : plus d'annulation (il faudrait contrepasser l'écriture).
    let k = note_soumise(
        &ent,
        &n,
        n.prof,
        PROF,
        vec![depense("repas", "Déjeuner", 2_000, 0, Some(ticket))],
    )
    .await;
    ent.cg_valider_note_frais_a(etab, n.c.compta, COMPTA, k.note.id, t(11, 11))
        .await
        .unwrap();
    ent.cg_comptabiliser_note_frais_a(etab, n.c.sec, SEC, k.note.id, t(11, 12))
        .await
        .unwrap();
    en_conflit(
        ent.cg_annuler_note_frais_a(etab, n.c.sec, SEC, k.note.id, &motif("x"), t(11, 13))
            .await,
    );
    // Une note qui n'existe pas (ou d'un autre établissement) : introuvable.
    introuvable(
        ent.cg_valider_note_frais_a(etab, n.c.compta, COMPTA, Uuid::new_v4(), t(11, 13))
            .await,
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn cg6b_gardes_de_base() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let n = cadre_notes(&ent, &cast).await;
    let etab = n.c.etab;
    let ticket = justificatif(&ent, etab, n.prof).await;
    let b = ent
        .cg_creer_note_frais_a(
            etab,
            n.prof,
            PROF,
            &note("Garde", vec![depense("repas", "x", 1_000, 0, Some(ticket))]),
            t(11, 9),
        )
        .await
        .unwrap();
    let pool = ent.pool_verif();
    let refuse = |r: Result<sqlx::postgres::PgQueryResult, sqlx::Error>| {
        assert!(r.is_err(), "la base aurait dû refuser")
    };
    // Jamais de suppression ; pas de saut d'état ; l'agent ne change pas.
    refuse(
        sqlx::query("DELETE FROM ent_cg_note_frais WHERE id = $1")
            .bind(b.note.id)
            .execute(pool)
            .await,
    );
    refuse(
        sqlx::query("UPDATE ent_cg_note_frais SET etat = 'validee' WHERE id = $1")
            .bind(b.note.id)
            .execute(pool)
            .await,
    );
    refuse(
        sqlx::query("UPDATE ent_cg_note_frais SET etat = 'payee' WHERE id = $1")
            .bind(b.note.id)
            .execute(pool)
            .await,
    );
    refuse(
        sqlx::query("UPDATE ent_cg_note_frais SET agent_user_id = $2 WHERE id = $1")
            .bind(b.note.id)
            .bind(n.cpe)
            .execute(pool)
            .await,
    );
    // L'agent ne peut pas être son propre valideur, même par SQL.
    refuse(
        sqlx::query(
            "UPDATE ent_cg_note_frais SET valide_1_par_user_id = agent_user_id WHERE id = $1",
        )
        .bind(b.note.id)
        .execute(pool)
        .await,
    );
    // Total incohérent.
    refuse(
        sqlx::query("UPDATE ent_cg_note_frais SET total_ttc_centimes = 1 WHERE id = $1")
            .bind(b.note.id)
            .execute(pool)
            .await,
    );
    // Après soumission, les lignes sont figées ; les décisions ne se modifient ni ne s'effacent.
    let s = ent
        .cg_soumettre_note_frais_a(
            etab,
            n.prof,
            PROF,
            b.note.id,
            &SoumettreNoteFraisBody::default(),
            t(11, 10),
        )
        .await
        .unwrap();
    refuse(sqlx::query("UPDATE ent_cg_note_frais_ligne SET montant_ttc_centimes = 5, montant_ht_centimes = 5, montant_tva_centimes = 0 WHERE note_id = $1").bind(s.note.id).execute(pool).await);
    refuse(
        sqlx::query("DELETE FROM ent_cg_note_frais_ligne WHERE note_id = $1")
            .bind(s.note.id)
            .execute(pool)
            .await,
    );
    refuse(
        sqlx::query("DELETE FROM ent_cg_note_frais_decision WHERE note_id = $1")
            .bind(s.note.id)
            .execute(pool)
            .await,
    );
    refuse(
        sqlx::query("UPDATE ent_cg_note_frais_decision SET motif = 'x' WHERE note_id = $1")
            .bind(s.note.id)
            .execute(pool)
            .await,
    );
    // Une ligne kilométrique incomplète, ou avec TVA, est refusée par contrainte.
    refuse(
        sqlx::query(
            "INSERT INTO ent_cg_note_frais_ligne (id, etablissement_id, note_id, ordre, date_depense, nature, libelle, montant_ht_centimes, tva_bp, \
                montant_tva_centimes, montant_ttc_centimes, compte_id) \
             SELECT gen_random_uuid(), etablissement_id, $1, 9, DATE '2026-09-10', 'kilometrique', 'x', 100, 0, 0, 100, compte_id FROM ent_cg_note_frais_ligne WHERE note_id = $1 LIMIT 1",
        )
        .bind(s.note.id)
        .execute(pool)
        .await,
    );
}

/// PNG de 1 × 1 pixel (signature, IHDR, IDAT, IEND valides).
const PNG_1X1: [u8; 70] = [
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0xf0,
    0x1f, 0x00, 0x05, 0x00, 0x01, 0xff, 0x89, 0x99, 0x3d, 0x1d, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

#[tokio::test(flavor = "multi_thread")]
async fn cg6b_depot_du_justificatif() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let n = cadre_notes(&ent, &cast).await;
    let etab = n.c.etab;
    // Le dépôt demande le droit de déposer une note : le valideur (comptabilité) et la direction ne l'ont pas.
    interdit(
        ent.cg_deposer_justificatif_a(
            etab,
            n.c.compta,
            COMPTA,
            "ticket.png",
            PNG_1X1.to_vec(),
            t(11, 9),
        )
        .await,
    );
    interdit(
        ent.cg_deposer_justificatif_a(etab, n.c.dir, DIR, "ticket.png", PNG_1X1.to_vec(), t(11, 9))
            .await,
    );
    // Un type qui n'est pas une pièce (ici du texte) est refusé, quel que soit le nom annoncé.
    assert!(ent
        .cg_deposer_justificatif_a(
            etab,
            n.prof,
            PROF,
            "ticket.png",
            b"pas une image".to_vec(),
            t(11, 9)
        )
        .await
        .is_err());
    // Dépôt par l'agent : l'objet existe au registre et sert tel quel de justificatif d'une ligne.
    let j = ent
        .cg_deposer_justificatif_a(
            etab,
            n.prof,
            PROF,
            "dossier/ticket midi.png",
            PNG_1X1.to_vec(),
            t(11, 9),
        )
        .await
        .unwrap();
    assert_eq!(
        (j.nom.as_str(), j.mime.as_str()),
        ("ticket midi.png", "image/png")
    );
    let present: Option<bool> =
        sqlx::query_scalar("SELECT true FROM ent_objet WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(j.objet_id)
            .fetch_optional(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(present, Some(true));
    let b = ent
        .cg_creer_note_frais_a(
            etab,
            n.prof,
            PROF,
            &note(
                "Déjeuner",
                vec![depense("repas", "Déjeuner", 1_500, 1_000, Some(j.objet_id))],
            ),
            t(11, 9),
        )
        .await
        .unwrap();
    assert_eq!(b.lignes[0].justificatif_objet_id, Some(j.objet_id));
}

#[tokio::test(flavor = "multi_thread")]
async fn cg6b_justificatif_propre_et_unique() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let n = cadre_notes(&ent, &cast).await;
    let etab = n.c.etab;
    let mien = justificatif(&ent, etab, n.prof).await;
    let collegue = justificatif(&ent, etab, n.cpe).await;
    let avec = |o: Uuid| note("x", vec![depense("repas", "x", 1_000, 0, Some(o))]);
    // La pièce d'un collègue est introuvable.
    invalide(
        ent.cg_creer_note_frais_a(etab, n.prof, PROF, &avec(collegue), t(11, 9))
            .await,
    );
    let b = ent
        .cg_creer_note_frais_a(etab, n.prof, PROF, &avec(mien), t(11, 9))
        .await
        .unwrap();
    // La même pièce ne part pas sur une seconde note ; la note qui la porte se soumet toujours.
    en_conflit(
        ent.cg_creer_note_frais_a(etab, n.prof, PROF, &avec(mien), t(11, 9))
            .await,
    );
    ent.cg_soumettre_note_frais_a(
        etab,
        n.prof,
        PROF,
        b.note.id,
        &SoumettreNoteFraisBody::default(),
        t(11, 10),
    )
    .await
    .unwrap();
    // Une fois la note refusée, la pièce redevient disponible.
    ent.cg_decider_note_frais_a(
        etab,
        n.c.compta,
        COMPTA,
        b.note.id,
        false,
        &DecisionNoteFraisBody {
            motif: Some("non".into()),
        },
        t(11, 11),
    )
    .await
    .unwrap();
    ent.cg_creer_note_frais_a(etab, n.prof, PROF, &avec(mien), t(11, 12))
        .await
        .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn cg6b_depense_hors_exercice_comptabilisee_au_jour() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let n = cadre_notes(&ent, &cast).await;
    let etab = n.c.etab;
    let ticket = justificatif(&ent, etab, n.prof).await;
    let mut ancienne = depense("repas", "Repas de l'an dernier", 1_000, 0, Some(ticket));
    ancienne.date_depense = Some(d(2025, 12, 20));
    let s = note_soumise(&ent, &n, n.prof, PROF, vec![ancienne]).await;
    ent.cg_valider_note_frais_a(etab, n.c.compta, COMPTA, s.note.id, t(11, 11))
        .await
        .unwrap();
    ent.cg_comptabiliser_note_frais_a(etab, n.c.sec, SEC, s.note.id, t(11, 12))
        .await
        .unwrap();
    let (ecriture, piece): (chrono::NaiveDate, chrono::NaiveDate) =
        sqlx::query_as("SELECT date_ecriture, date_piece FROM ent_cg_ecriture WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(ecriture_de(&ent, etab, s.note.id).await)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(piece, d(2025, 12, 20));
    assert!(ecriture > piece);
}
