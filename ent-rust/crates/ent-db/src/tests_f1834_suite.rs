//! Fiches 18 à 34, seconde série : à-faire des formulaires et accords (29/P3), inaptitude EPS vers les notes (34/S4).

use crate::tests_afaire_p3::sans_plage;
use crate::tests_accords_fo1::{objet_publie, objet_propre, saisie, vider_accords};
use crate::tests_formulaires_fo0::labo;
use crate::tests_formulaires_fo2::{publie_oui_non, vider_fo23};
use chrono::Utc;
use uuid::Uuid;

const DIR: &str = "direction";

async fn taches(ent: &crate::PgEnt, etab: Uuid, user: Uuid, nature: &str, eleve: Uuid) -> usize {
    ent.rapprocher_afaire(etab, Utc::now()).await.unwrap();
    sans_plage(ent, etab).await;
    ent.a_faire_de(etab, user, "parent", Utc::now())
        .await
        .unwrap()
        .taches
        .iter()
        .filter(|t| t.nature == nature && t.eleve_id == Some(eleve))
        .count()
}

#[tokio::test]
async fn formulaire_et_accord_en_attente_sont_des_taches_de_la_famille() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let (parent, eleve) = (cast.parent_lea.user_id, cast.eleve_lea_id);
    vider_fo23(&ent, etab).await;
    vider_accords(&ent, etab).await;
    publie_oui_non(&ent, etab, dir, "eleve_un_titulaire", "Sortie au musée").await;
    let code = format!("f1834_{}", &Uuid::new_v4().simple().to_string()[..8]);
    objet_publie(
        &ent,
        etab,
        dir,
        objet_propre(&code, "autorisation", "un", Some("signer_documents"), &["sortie"]),
    )
    .await;
    assert_eq!(taches(&ent, etab, parent, "frm.repondre", eleve).await, 1);
    assert_eq!(taches(&ent, etab, parent, "accord.decider", eleve).await, 1);
    ent.accords_decider(etab, parent, saisie(&code, eleve, &["sortie"], false))
        .await
        .unwrap();
    // Un refus est une réponse : la tâche se ferme.
    assert_eq!(taches(&ent, etab, parent, "accord.decider", eleve).await, 0);

    // Un accord annuel de l'an dernier n'est plus une réponse : la tâche revient. Un accord récent la ferme.
    let code2 = format!("f1834_{}", &Uuid::new_v4().simple().to_string()[..8]);
    let o = objet_publie(&ent, etab, dir, objet_propre(&code2, "autorisation", "un", Some("signer_documents"), &["sortie"])).await;
    ent.accords_decider(etab, parent, saisie(&code2, eleve, &["sortie"], true)).await.unwrap();
    assert_eq!(taches(&ent, etab, parent, "accord.decider", eleve).await, 0);
    sqlx::raw_sql(&format!(
        "BEGIN; SET LOCAL session_replication_role = 'replica';
         UPDATE ent_acc_decision SET decide_le = decide_le - interval '13 months' WHERE objet_id = '{}'; COMMIT",
        o.id
    ))
    .execute(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(taches(&ent, etab, parent, "accord.decider", eleve).await, 1);
}

#[tokio::test]
async fn piece_demandee_devient_une_tache_de_la_famille() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, parent, eleve) = (cast.etablissement_id, cast.parent_lea.user_id, cast.eleve_lea_id);
    let demande = Uuid::new_v4();
    sqlx::raw_sql(&format!(
        "UPDATE ent_doc_piece_demande SET etat = 'annulee', cloturee_le = now()
          WHERE etablissement_id = '{etab}' AND eleve_id = '{eleve}' AND etat = 'ouverte';
         INSERT INTO ent_doc_piece_demande (id, etablissement_id, type_code, eleve_id, portee, motif_affiche, brique_demandeuse)
         VALUES ('{demande}', '{etab}', 'autre', '{eleve}', 'eleve', 'Attestation d''assurance', 'documents')"
    ))
    .execute(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(taches(&ent, etab, parent, "doc.deposer", eleve).await, 1);
    // Le lien mène à la page de la famille, pas au contrôle des pièces réservé au personnel.
    assert!(matches!(
        crate::afaire::NATURES.iter().find(|n| n.code == "doc.deposer").and_then(|n| n.action.as_ref()),
        Some(crate::afaire::ActionDeclaree::Lien { lien: "/web/mes-documents", .. })
    ));
    // La demande close, il n'y a plus rien à faire.
    sqlx::raw_sql(&format!(
        "UPDATE ent_doc_piece_demande SET etat = 'sans_objet', cloturee_le = now() WHERE id = '{demande}'"
    ))
    .execute(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(taches(&ent, etab, parent, "doc.deposer", eleve).await, 0);
}

#[tokio::test]
async fn inaptitude_eps_lue_par_les_notes() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, eleve) = (cast.etablissement_id, cast.eleve_lea_id);
    let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), etab).await.unwrap();
    let eps = Uuid::new_v4();
    let maths = Uuid::new_v4();
    for (id, code, libelle) in [(eps, "EPS", "Éducation physique et sportive"), (maths, "MATHX", "Calcul")] {
        sqlx::query("INSERT INTO ent_matiere (id, etablissement_id, code, libelle) VALUES ($1,$2,$3,$4) ON CONFLICT DO NOTHING")
            .bind(id)
            .bind(etab)
            .bind(format!("{code}{}", &id.simple().to_string()[..6]))
            .bind(libelle)
            .execute(&mut *tx)
            .await
            .unwrap();
    }
    sqlx::query(
        "INSERT INTO ent_san_inaptitude (id, etablissement_id, eleve_id, matiere, nature, incapacites, du, au,
                                         remise_le, origine, saisie_par)
         VALUES ($1,$2,$3,'eps','totale','{}', DATE '2033-01-10', DATE '2033-02-10', DATE '2033-01-10', 'certificat', $4)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(eleve)
    .bind(cast.direction.user_id)
    .execute(&mut *tx)
    .await
    .unwrap();
    for (matiere, jour, attendu) in [
        (eps, "2033-01-15", Some("inaptitude_totale")),
        (eps, "2033-03-01", None),
        (maths, "2033-01-15", None),
    ] {
        let n: Option<String> = sqlx::query_scalar("SELECT eva_dispense_a_la_date($1,$2,$3,$4::date)")
            .bind(etab)
            .bind(eleve)
            .bind(matiere)
            .bind(jour)
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        assert_eq!(n.as_deref(), attendu, "{jour}");
    }
    // Rien n'est gardé : la transaction est abandonnée.
}

#[tokio::test]
async fn le_tiers_temps_reel_atteint_le_cahier_de_textes() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, eleve, dir) = (cast.etablissement_id, cast.eleve_lea_id, cast.direction.user_id);
    let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), etab).await.unwrap();
    for code in ["tiers_temps", "place_premier_rang"] {
        sqlx::query(
            "INSERT INTO ent_amenagement (id, etablissement_id, eleve_id, code, portee, date_debut, defini_par_user_id)
             VALUES ($1,$2,$3,$4,'les_deux', DATE '2033-01-01', $5)
             ON CONFLICT (etablissement_id, eleve_id, code) WHERE actif DO UPDATE SET date_debut = DATE '2033-01-01'",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(eleve)
        .bind(code)
        .bind(dir)
        .execute(&mut *tx)
        .await
        .unwrap();
    }
    tx.commit().await.unwrap();
    let lu = ent
        .cdt_amenagements_utiles(etab, &[eleve], chrono::NaiveDate::from_ymd_opt(2033, 2, 1).unwrap())
        .await
        .unwrap();
    let l = lu.get(&eleve).expect("aménagement lu");
    let temps = l.iter().find(|a| a.code == "temps_majore").expect("temps majoré");
    assert_eq!(temps.valeur_pct, Some(33));
    assert!(l.iter().all(|a| a.code != "place_premier_rang"), "seuls les faits utiles au cahier sortent");
}

#[tokio::test]
async fn urgence_en_classe_previent_la_vie_scolaire_sans_motif() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, eleve) = (cast.etablissement_id, cast.eleve_lea_id);
    let corps = |lieu: &str| crate::sante_urgence::UrgenceClasse {
        eleve_id: Some(eleve),
        lieu: lieu.into(),
    };
    // Une famille ne déclenche rien ; un lieu vide est refusé.
    assert!(ent
        .sante_urgence_classe_for_actor(etab, cast.parent_lea.user_id, "parent", corps("Salle 12"))
        .await
        .is_err());
    assert!(ent
        .sante_urgence_classe_for_actor(etab, cast.direction.user_id, DIR, corps("  "))
        .await
        .is_err());
    let r = ent
        .sante_urgence_classe_for_actor(etab, cast.direction.user_id, DIR, corps("Salle 12"))
        .await
        .unwrap();
    assert!(r.prevenus >= 1);
    assert!(r.numeros.iter().any(|(_, n)| n == "112"));
    let avis: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_notification
          WHERE etablissement_id = $1 AND destinataire_user_id = $2 AND kind = 'sante.urgence_classe'",
    )
    .bind(etab)
    .bind(cast.cpe.user_id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(avis, 1);
    // Un compte fermé n'est plus prévenu, et ne compte pas parmi les personnes prévenues.
    sqlx::query("UPDATE ent_membership SET etat = 'ferme' WHERE etablissement_id = $1 AND user_id = $2")
        .bind(etab)
        .bind(cast.cpe.user_id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let apres = ent
        .sante_urgence_classe_for_actor(etab, cast.direction.user_id, DIR, corps("Salle 12"))
        .await
        .unwrap();
    assert_eq!(apres.prevenus + 1, r.prevenus);
}

/// R-PO37 : la direction laisse une démarche visible pendant la plage calme ; la famille ne peut pas régler.
#[tokio::test]
async fn plage_calme_ajustee_par_la_direction() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, parent) = (cast.etablissement_id, cast.parent_lea.user_id);
    let dir = cast.direction.user_id;
    let nature = "doc.deposer";
    assert!(ent
        .definir_afaire_visible_pendant_calme(etab, parent, "parent", nature, true, Utc::now())
        .await
        .is_err());
    ent.definir_afaire_visible_pendant_calme(etab, dir, DIR, nature, true, Utc::now())
        .await
        .unwrap();
    let publiee = ent.afaire_reglages(etab, parent, "parent").await.unwrap();
    assert!(!publiee.peut_modifier);
    assert!(publiee.natures.iter().any(|n| n.code == nature && n.visible_pendant_calme));

    // Ouverte un samedi : visible tout de suite, sans « sans_plage ».
    let eleve = cast.eleve_lea_id;
    let demande = Uuid::new_v4();
    sqlx::raw_sql(&format!(
        "UPDATE ent_doc_piece_demande SET etat = 'annulee', cloturee_le = now()
          WHERE etablissement_id = '{etab}' AND eleve_id = '{eleve}' AND etat = 'ouverte';
         INSERT INTO ent_doc_piece_demande (id, etablissement_id, type_code, eleve_id, portee, motif_affiche, brique_demandeuse)
         VALUES ('{demande}', '{etab}', 'autre', '{eleve}', 'eleve', 'Attestation d''assurance', 'documents')"
    ))
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let samedi = "2027-01-09T10:00:00Z".parse::<chrono::DateTime<Utc>>().unwrap();
    ent.rapprocher_afaire(etab, samedi).await.unwrap();
    let vues = ent.a_faire_de(etab, parent, "parent", samedi).await.unwrap();
    assert!(vues.taches.iter().any(|t| t.nature == nature && t.eleve_id == Some(eleve)));

    ent.definir_afaire_visible_pendant_calme(etab, dir, DIR, nature, false, Utc::now())
        .await
        .unwrap();
}
