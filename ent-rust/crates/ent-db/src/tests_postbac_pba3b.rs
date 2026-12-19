//! Socle 51, lot PBA3-b (BTS : crédits, attestation descriptive). Scénarios contre la base locale de test (feature `labo`).

use super::*;
use crate::postbac_bts::*;
use crate::postbac_bts_credits::*;
use crate::tests_paie_rh1::donner;
use crate::tests_postbac_pba3::{aujourdhui, epreuve, etudiant, labo, referentiel, unite_bts};
use crate::tests_suivi_so1::objet;
use chrono::Duration;
use uuid::Uuid;

/// Une spécialité publiée (E1 70 crédits, E2 50, EF1 facultative) et un étudiant candidat scolaire.
async fn decor(ent: &PgEnt, etab: Uuid, dir: Uuid) -> (Uuid, String, Uuid, Uuid, Uuid) {
    let unite = unite_bts(ent, etab, dir).await;
    let spec = format!("S{}", Uuid::new_v4().simple().to_string()[..6].to_uppercase());
    let r = referentiel(ent, etab, dir, unite, &spec).await;
    ent.bts_epreuve_ajouter(etab, dir, "direction", r, &epreuve("E1", "U1", 70, false, "ccf")).await.unwrap();
    ent.bts_epreuve_ajouter(etab, dir, "direction", r, &epreuve("E2", "U2", 50, false, "ponctuel")).await.unwrap();
    ent.bts_epreuve_ajouter(etab, dir, "direction", r, &epreuve("EF1", "UF1", 0, true, "ponctuel")).await.unwrap();
    ent.bts_referentiel_publier(etab, dir, "direction", r).await.unwrap();
    let eleve = etudiant(ent, etab).await;
    ent.bts_candidat_creer(
        etab,
        dir,
        "direction",
        &NouveauCandidatBts { eleve_id: eleve, referentiel_id: r, session: 2027, voie: "scolaire".into(), forme: None, derogation_forme_objet_id: None },
    )
    .await
    .unwrap();
    let epreuves = ent.bts_referentiel_lire(etab, dir, "direction", r).await.unwrap().epreuves;
    let e1 = epreuves.iter().find(|e| e.code == "E1").unwrap().id;
    let e2 = epreuves.iter().find(|e| e.code == "E2").unwrap().id;
    (r, spec, eleve, e1, e2)
}

fn dec(epreuve: Uuid, fondement: &str, preuve: Option<Uuid>) -> DecisionCredit {
    DecisionCredit { epreuve_id: epreuve, acquis: true, fondement: fondement.into(), preuve_objet_id: preuve, motif: None }
}

#[tokio::test]
async fn bts_credits_sont_ceux_du_referentiel_et_jamais_proposes_par_une_note() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let dir = cast.direction.user_id;
    donner(&ent, etab, dir, &["postbac.unites", "postbac.bts", "postbac.credits"]).await;
    let (r, spec, eleve, e1, e2) = decor(&ent, etab, dir).await;
    let releve = objet(&ent, etab).await;
    // Aucune décision, aucune proposition : une note de CCF n'en produit jamais.
    let v = ent.bts_credits(etab, dir, "direction", eleve, r).await.unwrap();
    assert!(v.lignes.iter().all(|l| l.acquis.is_none() && !l.propose));
    assert_eq!((v.total_acquis, v.total_possible), (0, 120));
    // Un bénéfice valide propose le crédit de son épreuve (sans l'appliquer).
    ent.bts_benefice_saisir(
        etab,
        dir,
        "direction",
        &NouveauBenefice { eleve_id: eleve, specialite_code: spec, epreuve_code: "E1".into(), note_centiemes: 1250, session_obtention: 2025, forme_origine: "globale".into(), releve_objet_id: releve },
    )
    .await
    .unwrap();
    let v = ent.bts_credits(etab, dir, "direction", eleve, r).await.unwrap();
    assert!(v.lignes.iter().find(|l| l.code == "E1").unwrap().propose);
    assert_eq!(v.total_acquis, 0);
    // Une unité validée exige la pièce ; un bénéfice absent est refusé ; une épreuve facultative ne porte rien.
    assert!(ent.bts_credits_decider(etab, dir, "direction", eleve, r, &[dec(e2, "unite_validee", None)]).await.is_err());
    assert!(ent.bts_credits_decider(etab, dir, "direction", eleve, r, &[dec(e2, "benefice", None)]).await.is_err());
    let facultative = v.lignes.iter().find(|l| l.facultative).unwrap().epreuve_id;
    assert!(ent.bts_credits_decider(etab, dir, "direction", eleve, r, &[dec(facultative, "unite_validee", Some(releve))]).await.is_err());
    // Décisions humaines : crédits copiés du référentiel, idempotent à la répétition.
    assert_eq!(ent.bts_credits_decider(etab, dir, "direction", eleve, r, &[dec(e1, "benefice", None), dec(e2, "unite_validee", Some(releve))]).await.unwrap(), 2);
    assert_eq!(ent.bts_credits_decider(etab, dir, "direction", eleve, r, &[dec(e1, "benefice", None)]).await.unwrap(), 0);
    let v = ent.bts_credits(etab, dir, "direction", eleve, r).await.unwrap();
    assert_eq!(v.total_acquis, 120);
    // Retrait : motif obligatoire ; la version monte, l'ancienne reste.
    let retrait = DecisionCredit { epreuve_id: e2, acquis: false, fondement: "retrait".into(), preuve_objet_id: None, motif: None };
    assert!(ent.bts_credits_decider(etab, dir, "direction", eleve, r, &[retrait.clone()]).await.is_err());
    let retrait = DecisionCredit { motif: Some("unité annulée après fraude".into()), ..retrait };
    assert_eq!(ent.bts_credits_decider(etab, dir, "direction", eleve, r, &[retrait]).await.unwrap(), 1);
    let v = ent.bts_credits(etab, dir, "direction", eleve, r).await.unwrap();
    assert_eq!(v.total_acquis, 70);
    assert_eq!(v.lignes.iter().find(|l| l.code == "E2").unwrap().version, Some(2));
    // Même en SQL direct, des crédits autres que ceux du référentiel sont refusés (garde de la base).
    let err = sqlx::query(
        "INSERT INTO ent_bts_credit (id, etablissement_id, eleve_id, referentiel_id, epreuve_id, version, acquis, credits, fondement, preuve_objet_id, decide_par)
         VALUES ($1,$2,$3,$4,$5,3,true,99,'unite_validee',$6,$7)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(eleve)
    .bind(r)
    .bind(e2)
    .bind(releve)
    .bind(dir)
    .execute(ent.pool_verif())
    .await;
    assert!(err.is_err());
}

#[tokio::test]
async fn bts_diplome_attribue_120_credits_et_l_attestation_est_figee_et_remplacable() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (dir, parent) = (cast.direction.user_id, cast.parent_lea.user_id);
    donner(&ent, etab, dir, &["postbac.unites", "postbac.bts", "postbac.credits"]).await;
    let (r, _spec, eleve, e1, _e2) = decor(&ent, etab, dir).await;
    let releve = objet(&ent, etab).await;
    let jour = aujourdhui();
    // Sans unité validée : rien à attester.
    assert!(ent.bts_attestation_delivrer(etab, dir, "direction", eleve, r, jour, None, jour).await.is_err());
    // Attestation partielle (l'étudiant quitte en cours de cycle) : seules les unités validées figurent.
    ent.bts_credits_decider(etab, dir, "direction", eleve, r, &[dec(e1, "unite_validee", Some(releve))]).await.unwrap();
    // La date de consultation du conseil ne peut pas être dans le futur.
    assert!(ent.bts_attestation_delivrer(etab, dir, "direction", eleve, r, jour + Duration::days(1), None, jour).await.is_err());
    let a1 = ent.bts_attestation_delivrer(etab, dir, "direction", eleve, r, jour, None, jour).await.unwrap();
    assert_eq!(a1.total_credits, 70);
    // Une attestation délivrée ne se modifie ni ne se supprime, même en SQL direct.
    assert!(sqlx::query("UPDATE ent_bts_attestation SET total_credits = 120 WHERE id = $1").bind(a1.id).execute(ent.pool_verif()).await.is_err());
    // Diplôme : les 120 crédits d'un coup, avec sa pièce ; la nouvelle attestation remplace l'ancienne, qui reste.
    assert_eq!(ent.bts_credits_diplome(etab, dir, "direction", eleve, r, releve).await.unwrap(), 120);
    let a2 = ent.bts_attestation_delivrer(etab, dir, "direction", eleve, r, jour, None, jour).await.unwrap();
    assert_eq!((a2.total_credits, a2.remplace_id), (120, Some(a1.id)));
    let toutes = ent.bts_attestations(etab, dir, "direction", eleve, jour).await.unwrap();
    assert_eq!(toutes.len(), 2);
    assert!(toutes.iter().find(|a| a.id == a1.id).unwrap().remplacee);
    // Le PDF se relit avec son empreinte ; un tiers sans lien reçoit « introuvable ».
    let (nom, octets) = ent.bts_attestation_pdf(etab, dir, "direction", a2.id, jour).await.unwrap();
    assert!(nom.ends_with(".pdf") && octets.starts_with(b"%PDF"));
    assert!(matches!(ent.bts_attestation_pdf(etab, parent, "parent", a2.id, jour).await, Err(EntDbError::Domain(_))));
    // Sans le droit `postbac.credits`, rien ne se décide ni ne se délivre.
    assert!(matches!(ent.bts_credits_decider(etab, parent, "parent", eleve, r, &[dec(e1, "unite_validee", Some(releve))]).await, Err(EntDbError::Forbidden)));
    assert!(matches!(ent.bts_attestation_delivrer(etab, parent, "parent", eleve, r, jour, None, jour).await, Err(EntDbError::Forbidden)));
}
