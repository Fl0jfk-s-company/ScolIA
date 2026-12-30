//! L'IA des métiers (feature `labo`) : chaque lecture et chaque liste de choix s'exécute sur la base réelle, avec les droits de la
//! personne ; une famille n'obtient rien.

use super::*;
use ent_ia::{CibleMetier, METIERS};
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    Some((ent, cast))
}

#[tokio::test]
async fn chaque_lecture_s_execute_pour_la_direction() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let dir = cast.direction.user_id;
    let eleve: Uuid = sqlx::query_scalar(
        "SELECT id FROM ent_eleve WHERE etablissement_id = $1 AND fusionne_dans IS NULL ORDER BY nom, prenom LIMIT 1",
    )
    .bind(etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let mut erreurs = Vec::new();
    for m in METIERS.iter().filter(|m| m.consigne.is_none()) {
        let choix = ent.ia_metier_choix(etab, dir, "direction", m, "le").await;
        if let Err(e) = &choix {
            if !matches!(e, EntDbError::Forbidden) {
                erreurs.push(format!("{} (choix) : {e:?}", m.code));
            }
        }
        let cible = match m.cible {
            CibleMetier::Aucune => None,
            CibleMetier::Eleve => Some(eleve),
            CibleMetier::Boite => choix.ok().and_then(|c| c.first().map(|c| c.id)),
        };
        if m.cible != CibleMetier::Aucune && cible.is_none() {
            continue;
        }
        // La direction a tous ces droits : ni refus ni erreur technique.
        match ent
            .ia_metier_vue(etab, dir, "direction", m, cible, "Texte d'essai")
            .await
        {
            Ok(v) => assert!(!v.texte.is_empty(), "{}", m.code),
            // Le CDI n'est pas ouvert dans l'établissement du labo : refus métier attendu, pour lui seul.
            Err(EntDbError::Refus(..)) if m.code == "cdi.mes_listes" => {}
            Err(e) => erreurs.push(format!("{} : {e:?}", m.code)),
        }
    }
    assert!(erreurs.is_empty(), "{erreurs:#?}");
}

#[tokio::test]
async fn un_parent_ne_passe_pas_la_porte() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let parent = cast.parent_lea.user_id;
    for m in METIERS {
        let r = ent
            .ia_decider(etab, parent, "parent", ent_ia::Profil::Personnel, m.code)
            .await;
        assert!(!matches!(r, Ok(Ok(_))), "{}", m.code);
    }
}

#[tokio::test]
async fn les_fonctions_a_modele_sont_fermees_par_defaut() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etats = ent
        .ia_taches_etat(
            cast.etablissement_id,
            cast.direction.user_id,
            "direction",
            ent_ia::Profil::Personnel,
        )
        .await
        .unwrap();
    for m in METIERS {
        let (_, avec_modele, _) = etats.iter().find(|(c, _, _)| *c == m.code).expect(m.code);
        assert_eq!(*avec_modele, m.consigne.is_some(), "{}", m.code);
    }
}

#[tokio::test]
async fn un_eleve_protege_ou_hors_portee_ne_se_devine_pas() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, eleve) = (cast.etablissement_id, cast.eleve_lea_id);
    let sec = cast.administratif.user_id;
    let pieces = ent_ia::metier("documents.pieces_manquantes").unwrap();
    let relire = ent_ia::metier("annonces.relire").unwrap();
    let texte = "Bravo à Harry Potter et à Draco Malefoy !";
    let cherche = || ent.ia_metier_choix(etab, sec, "administratif", pieces, "potter");
    assert!(cherche().await.unwrap().iter().any(|c| c.id == eleve));
    let avant = ent
        .ia_metier_vue(etab, sec, "administratif", relire, None, texte)
        .await
        .unwrap();
    assert!(avant.texte.contains("Harry Potter"), "{}", avant.texte);

    sqlx::query(
        "INSERT INTO ent_eleve_confidentialite (id, etablissement_id, eleve_id, motif_scelle, mesures, du)
         VALUES (gen_random_uuid(), $1, $2, 'enc:v1:test', ARRAY['hors_annuaire'], ent_aujourdhui() - 1)",
    )
    .bind(etab)
    .bind(eleve)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_ia_exclusion (etablissement_id, eleve_id, posee_par_user_id, demandee_par) VALUES ($1, $2, $3, 'responsable')",
    )
    .bind(etab)
    .bind(eleve)
    .bind(cast.direction.user_id)
    .execute(ent.pool_verif())
    .await
    .unwrap();

    // Le secrétariat n'est pas habilité : l'élève sort de la recherche, de la vérification d'un texte, et la marque « hors IA » reste tue.
    assert!(!cherche().await.unwrap().iter().any(|c| c.id == eleve));
    let v = ent
        .ia_metier_vue(etab, sec, "administratif", relire, None, texte)
        .await
        .unwrap();
    assert!(
        !v.texte.contains("Potter") && v.texte.contains("Draco Malefoy"),
        "{}",
        v.texte
    );
    assert!(matches!(
        ent.ia_metier_vue(etab, sec, "administratif", pieces, Some(eleve), "")
            .await,
        Err(EntDbError::Forbidden)
    ));
    // La direction, habilitée, apprend que l'élève est « hors IA » et ne reçoit rien d'autre.
    let d = ent
        .ia_metier_vue(
            etab,
            cast.direction.user_id,
            "direction",
            pieces,
            Some(eleve),
            "",
        )
        .await
        .unwrap();
    assert!(d.hors_ia && d.lignes == 0, "{}", d.texte);
    // Sans choix : la personne est invitée à choisir, ce n'est pas un refus de droit.
    assert!(matches!(
        ent.ia_metier_vue(etab, sec, "administratif", pieces, None, "")
            .await,
        Err(EntDbError::Refus(..))
    ));
}

#[tokio::test]
async fn les_boites_proposees_sont_celles_qu_on_peut_lire() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let m = ent_ia::metier("messagerie.boite_a_traiter").unwrap();
    for (u, role) in [
        (cast.direction.user_id, "direction"),
        (cast.administratif.user_id, "administratif"),
        (cast.cpe.user_id, "cpe"),
    ] {
        for b in ent.ia_metier_choix(etab, u, role, m, "").await.unwrap() {
            let r = ent.ia_metier_vue(etab, u, role, m, Some(b.id), "").await;
            assert!(r.is_ok(), "{role}, {} : {r:?}", b.libelle);
        }
    }
}

#[tokio::test]
async fn le_point_du_matin_compte_les_absents_de_l_appel() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (cpe, m) = (
        cast.cpe.user_id,
        ent_ia::metier("assiduite.ce_matin").unwrap(),
    );
    let lire = || ent.ia_metier_vue(etab, cpe, "cpe", m, None, "");
    // Un élève que le semis n'a pas déjà mis absent aujourd'hui.
    let (eleve, nom): (Uuid, String) = sqlx::query_as(
        "SELECT e.id, 'Absent sans nouvelle : ' || e.prenom || ' ' || e.nom FROM ent_eleve e
          WHERE e.etablissement_id = $1 AND e.fusionne_dans IS NULL
            AND NOT EXISTS (SELECT 1 FROM ent_absence a WHERE a.etablissement_id = $1 AND a.eleve_id = e.id
                             AND ent_aujourdhui_etab($1) BETWEEN a.debut AND a.fin)
          ORDER BY e.nom, e.prenom LIMIT 1",
    )
    .bind(etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!(!lire().await.unwrap().texte.contains(&nom));
    sqlx::query(
        "INSERT INTO ent_absence (id, etablissement_id, eleve_id, debut, fin, motif, statut)
         VALUES (gen_random_uuid(), $1, $2, ent_aujourdhui_etab($1), ent_aujourdhui_etab($1), '', 'a_traiter')",
    )
    .bind(etab)
    .bind(eleve)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let v = lire().await.unwrap();
    assert!(v.texte.contains(&nom), "{}", v.texte);
}

/// Les stages ne donnent pas la fiche de l'élève : la vue la retrouve pour taire un élève protégé.
#[tokio::test]
async fn les_visites_de_stage_taisent_un_eleve_protege() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, eleve) = (cast.etablissement_id, cast.eleve_lea_id);
    let visites = ent_ia::metier("stages.visites_a_faire").unwrap();
    for sql in [
        "INSERT INTO ent_stage (id, etablissement_id, eleve_id, dispositif_code, du, au, etat)
         SELECT gen_random_uuid(), $1, $2, code, ent_aujourdhui() - 30, ent_aujourdhui() + 10, 'a_signer'
           FROM ref_stage_dispositif ORDER BY code LIMIT 1",
        "UPDATE ent_stage SET etat = 'signe' WHERE etablissement_id = $1 AND eleve_id = $2",
    ] {
        sqlx::query(sql)
            .bind(etab)
            .bind(eleve)
            .execute(ent.pool_verif())
            .await
            .unwrap();
    }
    let voir = |qui: Uuid, role: &'static str| {
        let ent = &ent;
        async move {
            ent.ia_metier_vue(etab, qui, role, visites, None, "")
                .await
                .unwrap()
                .texte
        }
    };
    let sec = cast.administratif.user_id;
    assert!(voir(sec, "administratif").await.contains("Potter"));
    sqlx::query(
        "INSERT INTO ent_eleve_confidentialite (id, etablissement_id, eleve_id, motif_scelle, mesures, du)
         VALUES (gen_random_uuid(), $1, $2, 'enc:v1:test', ARRAY['hors_annuaire'], ent_aujourdhui() - 1)",
    )
    .bind(etab)
    .bind(eleve)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    assert!(!voir(sec, "administratif").await.contains("Potter"));
}

#[tokio::test]
async fn le_tri_d_une_boite_propose_des_reperes_sans_marquer_lu() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (dir, cpe) = (cast.direction.user_id, cast.cpe.user_id);
    let famille = cast.parent_lea.user_id;
    let (b, _) = crate::tests_messagerie_m3::boite(&ent, etab, dir, "vie_scolaire", &[cpe]).await;
    let o = ent
        .ouvrir_fil_boite_for_actor(
            etab,
            famille,
            "parent",
            b,
            cast.eleve_lea_id,
            "Demain",
            "Bonjour, Harry sera absent demain matin pour un rendez-vous.",
        )
        .await
        .unwrap();
    let m = ent_ia::metier("messagerie.tri_boite").unwrap();
    let v = ent
        .ia_metier_vue(etab, cpe, "cpe", m, Some(b), "")
        .await
        .unwrap();
    assert!(v.texte.contains("Demain : absence annoncée"), "{}", v.texte);
    assert!(!v.texte.contains("rendez-vous"), "{}", v.texte);
    let lus: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_msg_accuse a JOIN ent_msg m ON m.id = a.message_id WHERE m.fil_id = $1 AND a.lecteur_user_id = $2",
    )
    .bind(o.fil_id)
    .bind(cpe)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(lus, 0);
    // Un non-membre n'a pas la lecture.
    assert!(ent
        .ia_metier_vue(etab, dir, "direction", m, Some(b), "")
        .await
        .is_err());
}

#[tokio::test]
async fn les_lectures_d_assiduite_ne_nomment_personne_en_statistiques_et_gardent_le_droit() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, eleve) = (cast.etablissement_id, cast.eleve_lea_id);
    let stats = ent_ia::metier("assiduite.statistiques").unwrap();
    let explication = ent_ia::metier("assiduite.expliquer_decompte").unwrap();
    let cpe = cast.cpe.user_id;
    let v = ent
        .ia_metier_vue(etab, cpe, "cpe", stats, None, "")
        .await
        .unwrap();
    assert!(
        !v.texte.contains("Harry") && !v.texte.contains("Potter"),
        "{}",
        v.texte
    );
    ent.ia_metier_vue(etab, cpe, "cpe", explication, Some(eleve), "")
        .await
        .unwrap();
    assert!(ent
        .ia_metier_vue(etab, cast.parent_lea.user_id, "parent", stats, None, "")
        .await
        .is_err());
}
