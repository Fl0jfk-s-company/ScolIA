//! I12 : la requête des prévisions s'exécute, l'instantané se prend, un parent est refusé.

use super::*;
use crate::tests_evaluations::labo;
use ent_auth::Role;
use ent_types::inscriptions_effectifs::EffectifsDemande;

#[tokio::test]
async fn previsions_et_instantane_reserves_au_personnel() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let demande = EffectifsDemande {
        annee_cible: "2027-2028".into(),
        taux_reinscription: Some(90),
        taux_desistement: None,
    };
    let dir = cast.direction.user_id;
    let d = ent
        .prendre_instantane_effectifs_for_actor(etab, dir, Role::Direction.as_str(), &demande)
        .await
        .unwrap();
    assert!(d
        .lignes
        .iter()
        .all(|l| l.prevision <= l.attendus + l.admis_a_confirmer + l.admis_confirmes));
    assert!(matches!(
        ent.effectifs_previsionnels_for_actor(
            etab,
            cast.parent_lea.user_id,
            Role::Parent.as_str(),
            &demande
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
}

/// I8 : l'échéance passée, la campagne tacite confirme, l'explicite classe « sans réponse ».
#[tokio::test]
async fn echeance_de_reinscription_passee() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let mut ids = Vec::new();
    for (mode, annee) in [("tacite", "2061-2062"), ("explicite", "2063-2064")] {
        let (camp, id) = (uuid::Uuid::new_v4(), uuid::Uuid::new_v4());
        sqlx::query(
            "INSERT INTO ent_inscription_campagne (id, etablissement_id, nature, libelle, annee_cible, statut,
                                                   mode_reinscription, date_limite_famille)
             VALUES ($1,$2,'reinscription','Échéance',$3,'fermee',$4, current_date - 3)",
        )
        .bind(camp)
        .bind(etab)
        .bind(annee)
        .bind(mode)
        .execute(ent.pool_verif())
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO ent_inscription_dossier
                (id, etablissement_id, campagne_id, nature, etat, eleve_nom, eleve_prenom, eleve_id)
             VALUES ($1,$2,$3,'reinscription','a_confirmer','Test','Echeance',$4)",
        )
        .bind(id)
        .bind(etab)
        .bind(camp)
        .bind(cast.eleve_lea_id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
        ids.push(id);
    }
    assert!(ent.clore_reinscriptions_echues_tache().await.unwrap() >= 2);
    for (id, attendu) in ids.into_iter().zip(["confirmee", "sans_reponse"]) {
        let etat: String =
            sqlx::query_scalar("SELECT etat FROM ent_inscription_dossier WHERE id = $1")
                .bind(id)
                .fetch_one(ent.pool_verif())
                .await
                .unwrap();
        assert_eq!(etat, attendu);
    }
}

/// I9 : pas de certificat de radiation tant qu'aucun départ n'est enregistré.
#[tokio::test]
async fn radiation_refusee_sans_depart() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let mut tx = ent.pool().begin().await.unwrap();
    let r = ent
        .donnees_attestation(
            &mut tx,
            cast.etablissement_id,
            cast.eleve_lea_id,
            domain_eleve::today_utc(),
            &crate::documents::CERTIFICAT_RADIATION,
        )
        .await;
    assert!(matches!(r, Err(EntDbError::Refus(..))));
}

/// INS-66 : un recours se saisit et reçoit une seule réponse, par qui décide.
#[tokio::test]
async fn recours_enregistre_puis_repondu_une_seule_fois() {
    use ent_types::inscriptions_recours::{RecoursBody, ReponseRecoursBody};
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (camp, doss) = (uuid::Uuid::new_v4(), uuid::Uuid::new_v4());
    sqlx::query(
        "INSERT INTO ent_inscription_campagne (id, etablissement_id, nature, libelle, annee_cible)
         VALUES ($1,$2,'admission','Recours','2065-2066')",
    )
    .bind(camp)
    .bind(etab)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_inscription_dossier (id, etablissement_id, campagne_id, nature, etat, eleve_nom, eleve_prenom)
         VALUES ($1,$2,$3,'admission','refuse','Test','Recours')",
    )
    .bind(doss)
    .bind(etab)
    .bind(camp)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let dir = cast.direction.user_id;
    let role = Role::Direction.as_str();
    let l = ent
        .enregistrer_recours_for_actor(
            etab,
            dir,
            role,
            doss,
            &RecoursBody {
                recu_le: domain_eleve::today_utc(),
                auteur: "Mme Test".into(),
                objet: "Réexamen du refus".into(),
                reponse_avant: None,
            },
        )
        .await
        .unwrap();
    let r = ReponseRecoursBody {
        reponse: "Refus maintenu, classe complète.".into(),
    };
    ent.repondre_recours_for_actor(etab, dir, role, l[0].id, &r)
        .await
        .unwrap();
    assert!(ent
        .repondre_recours_for_actor(etab, dir, role, l[0].id, &r)
        .await
        .is_err());
}

/// INS-64 et INS-67 : une fratrie ne se sépare pas sans le dire ; la justification rassemble tout.
#[tokio::test]
async fn fratrie_separee_confirmee_puis_justifiee() {
    use crate::tests_inscriptions_i5::corps;
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (camp, demarche) = (uuid::Uuid::new_v4(), uuid::Uuid::new_v4());
    sqlx::query(
        "INSERT INTO ent_inscription_campagne (id, etablissement_id, nature, libelle, annee_cible)
         VALUES ($1,$2,'admission','Fratrie','2067-2068')",
    )
    .bind(camp)
    .bind(etab)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_inscription_demarche (id, etablissement_id, canal) VALUES ($1,$2,'guichet')",
    )
    .bind(demarche)
    .bind(etab)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let mut ids = Vec::new();
    for prenom in ["Jules", "Jade"] {
        let id = uuid::Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_inscription_dossier
                (id, etablissement_id, campagne_id, nature, etat, eleve_nom, eleve_prenom, demarche_id)
             VALUES ($1,$2,$3,'admission','en_instruction','Test',$4,$5)",
        )
        .bind(id)
        .bind(etab)
        .bind(camp)
        .bind(prenom)
        .bind(demarche)
        .execute(ent.pool_verif())
        .await
        .unwrap();
        ids.push(id);
    }
    let dir = cast.direction.user_id;
    let role = Role::Direction.as_str();
    let maintenant = chrono::Utc::now();
    ent.decider_complete_for_actor(etab, dir, role, ids[0], &corps("refuse", None, "complet"), false, maintenant)
        .await
        .unwrap();
    let autre = corps("liste_attente", None, "attente");
    // Admettre le second alors que le premier est refusé se confirme.
    let ecart = ent
        .decider_complete_for_actor(etab, dir, role, ids[1], &corps("admis", None, "place"), false, maintenant)
        .await;
    assert!(
        matches!(&ecart, Err(EntDbError::ConflitDossierDetail(m)) if m.contains("Jules")),
        "{ecart:?}"
    );
    // Liste d'attente comme refus : aucun des deux n'est pris, pas d'écart à confirmer.
    ent.decider_complete_for_actor(etab, dir, role, ids[1], &autre, false, maintenant)
        .await
        .unwrap();
    let j = ent
        .justification_dossier_for_actor(etab, dir, role, ids[0])
        .await
        .unwrap();
    assert!(j.sections.iter().any(|s| s.titre == "Décisions" && !s.lignes.is_empty()));
}
