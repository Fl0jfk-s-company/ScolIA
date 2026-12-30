//! Contenu réglable des bulletins : droits, type de classe, génération selon les cases, figement.

use super::*;
use crate::tests_evaluations::{devoir, labo, monde, r, statut, GrilleHistorique};
use ent_types::bulletin_reglages::*;
use ent_types::evaluations::*;

#[tokio::test]
async fn les_cases_reglees_decident_du_contenu_fige_du_bulletin() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, prof, dir) = (m.etab, cast.prof.user_id, cast.direction.user_id);
    let (a, b) = (m.eleves[0], m.eleves[1]);
    let d = ent
        .creer_devoir_grille_for_actor(
            etab,
            prof,
            "prof",
            &devoir(m.s_maths, m.periode, "Contrôle", 1.0, 20.0),
        )
        .await
        .unwrap();
    ent.saisir_grille_for_actor(
        etab,
        prof,
        "prof",
        d.id,
        &SaisieGrilleBody {
            resultats: vec![r(a, "note", Some(14.0)), r(b, "note", Some(11.0))],
        },
    )
    .await
    .unwrap();
    ent.publier_devoir_for_actor(etab, prof, "prof", d.id)
        .await
        .unwrap();
    statut(&ent, &cast, &m, "fermee").await;

    // Droits : un professeur ne lit ni ne change les réglages.
    assert!(matches!(
        ent.ecran_reglages_bulletin_for_actor(etab, prof, "prof", "college")
            .await,
        Err(EntDbError::Forbidden)
    ));
    let ecran = ent
        .ecran_reglages_bulletin_for_actor(etab, dir, "direction", "college")
        .await
        .unwrap();
    assert_eq!(ecran.reglage, ReglageBulletinDto::defaut("college"));
    assert!(ecran.alertes.is_empty());
    // Type déduit puis corrigé à la main.
    let choix = TypeClasseBulletinBody {
        classe_id: m.classe,
        type_classe: Some("lycee_gt".into()),
    };
    ent.choisir_type_classe_bulletin_for_actor(etab, dir, "direction", &choix)
        .await
        .unwrap();
    assert_eq!(
        ent.bul_type_classe(etab, m.classe).await.unwrap(),
        "lycee_gt"
    );

    // De quoi remplir les rubriques hors notes du premier élève.
    let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), etab)
        .await
        .unwrap();
    for sql in [
        "INSERT INTO cmp_elements_travailles (id, etablissement_id, classe_id, matiere_id, periode_id, texte, auteur_user_id)
         VALUES (gen_random_uuid(), $1, $3, $4, $5, E'Les fractions\nLa proportionnalité', $2)",
        "WITH p AS (INSERT INTO cmp_projet (id, etablissement_id, annee_id, nature, intitule, du, cree_par)
             SELECT gen_random_uuid(), $1, $6, 'epi', 'Jardin du collège', date_debut, $2 FROM ent_note_periode WHERE id = $5 RETURNING id, du)
         INSERT INTO cmp_projet_eleve (etablissement_id, projet_id, eleve_id, du, cree_par) SELECT $1, id, $7, du, $2 FROM p",
        "WITH e AS (INSERT INTO ent_entreprise (id, etablissement_id, raison_sociale, created_by_user_id)
             VALUES (gen_random_uuid(), $1, 'Atelier du bois', $2) RETURNING id)
         INSERT INTO ent_convention_stage (id, etablissement_id, eleve_id, entreprise_id, debut, fin, tuteur_nom, created_by_user_id)
         SELECT gen_random_uuid(), $1, $7, e.id, p.date_debut, p.date_debut + 4, 'M. Tuteur', $2 FROM e, ent_note_periode p WHERE p.id = $5",
        "INSERT INTO cmp_synthese (id, etablissement_id, eleve_id, matiere_id, periode_id, statut, niveau_id, auteur_user_id)
         SELECT gen_random_uuid(), $1, $7, $4, $5, 'valide', n.id, $2
           FROM ref_cmp_echelle_niveau n JOIN ref_cmp_echelle e ON e.id = n.echelle_id WHERE e.code = 'maitrise' AND n.code = 'satisfaisante'",
        "INSERT INTO ent_eleve_dispositif (id, etablissement_id, eleve_id, kind, date_debut)
         SELECT gen_random_uuid(), $1, $7, k, date_debut FROM ent_note_periode, unnest(ARRAY['pap', 'autre']) k WHERE id = $5",
        // Appréciations saisies à l'écran actuel : celle du cours de maths et la générale.
        "INSERT INTO eva_appreciation (id, etablissement_id, periode_id, eleve_id, type, cours_id, texte, etat, auteur)
         SELECT gen_random_uuid(), $1, ent_periode_de_note_pour_classe($1, $5, $3), $7, 'cours', c.id,
                'Des progrès nets en calcul.', 'validee', $2
           FROM ent_cours c WHERE c.etablissement_id = $1 AND c.classe_id = $3 AND c.matiere_id = $4 LIMIT 1",
        "INSERT INTO eva_appreciation (id, etablissement_id, periode_id, eleve_id, type, texte, etat, auteur)
         VALUES (gen_random_uuid(), $1, ent_periode_de_note_pour_classe($1, $5, $3), $7, 'generale',
                 'Trimestre sérieux.', 'validee', $2)",
    ] {
        // Identifiants écrits dans le texte : chaque requête n'en utilise qu'une partie.
        let mut q = sql.to_string();
        for (n, v) in [etab, dir, m.classe, m.maths, m.periode, m.annee_eva, a].iter().enumerate().rev() {
            q = q.replace(&format!("${}", n + 1), &format!("'{v}'::uuid"));
        }
        sqlx::query(&q).execute(&mut *tx).await.unwrap();
    }
    tx.commit().await.unwrap();

    let gen = GenererBulletinsBody {
        classe_id: m.classe,
        periode_id: m.periode,
        motif: None,
        sans_conseil: false,
    };
    let rapport = ent
        .generer_bulletins_for_actor(etab, dir, "direction", &gen)
        .await
        .unwrap();
    let id = rapport
        .bulletins
        .iter()
        .find(|x| x.eleve_id == a)
        .unwrap()
        .id;
    let avant = ent
        .bulletin_detail_for_actor(etab, dir, "direction", id)
        .await
        .unwrap()
        .contenu;
    assert!(
        avant
            .lignes
            .iter()
            .any(|l| l.appreciation.as_deref() == Some("Des progrès nets en calcul.")),
        "l'appréciation validée du professeur est sur le bulletin : {:?}",
        avant.lignes
    );
    assert_eq!(
        avant.appreciation_generale.as_deref(),
        Some("Trimestre sérieux.")
    );
    let p = avant.presentation.clone().expect("présentation figée");
    assert_eq!(p.type_classe, "lycee_gt");
    assert_eq!(avant.rubriques.projets[0].intitule, "Jardin du collège");
    assert_eq!(avant.rubriques.stages[0].lieu, "Atelier du bois");
    assert!(
        avant.rubriques.accompagnements.is_empty(),
        "décoché par défaut"
    );
    assert!(avant
        .lignes
        .iter()
        .any(|l| l.elements == ["Les fractions ; La proportionnalité"]));
    assert!(
        avant
            .lignes
            .iter()
            .any(|l| l.synthese.as_deref() == Some("Maîtrise satisfaisante")),
        "la synthèse validée du professeur est sur le bulletin : {:?}",
        avant.lignes
    );
    assert!(p.coefficients && p.moyenne_generale && p.rang.is_none());
    assert!(avant.moyenne_generale.is_some());

    // Matière masquée, rang coché : nouvelle version ; l'ancienne ne change pas.
    let maths = ecran
        .matieres
        .iter()
        .find(|x| x.libelle.to_lowercase().starts_with("math"))
        .unwrap();
    let mut reglage = ReglageBulletinDto::defaut("lycee_gt");
    reglage.rang = true;
    reglage.moyenne_classe = false;
    reglage.absences = false;
    reglage.stages = false;
    reglage.accompagnements = true;
    let mut matieres = ecran.matieres.clone();
    let autre = matieres
        .iter()
        .find(|x| x.matiere_id != maths.matiere_id)
        .map(|x| x.matiere_id);
    for x in &mut matieres {
        if Some(x.matiere_id) == autre {
            x.affichage = "masquee".into();
        }
    }
    let corps = EnregistrerReglagesBulletinBody { reglage, matieres };
    assert!(matches!(
        ent.enregistrer_reglages_bulletin_for_actor(etab, prof, "prof", &corps)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let enregistre = ent
        .enregistrer_reglages_bulletin_for_actor(etab, dir, "direction", &corps)
        .await
        .unwrap();
    assert!(enregistre.reglage.rang);
    assert_eq!(enregistre.alertes.len(), usize::from(autre.is_some()));
    // Aperçu : un PDF, sans rien écrire.
    let apercu = ent
        .apercu_bulletin_for_actor(etab, dir, "direction", &corps)
        .await
        .unwrap();
    assert!(apercu.starts_with(b"%PDF"));

    let gen = GenererBulletinsBody {
        motif: Some("Présentation revue".into()),
        ..gen
    };
    let rapport = ent
        .generer_bulletins_for_actor(etab, dir, "direction", &gen)
        .await
        .unwrap();
    let id2 = rapport
        .bulletins
        .iter()
        .find(|x| x.eleve_id == a)
        .unwrap()
        .id;
    let apres = ent
        .bulletin_detail_for_actor(etab, dir, "direction", id2)
        .await
        .unwrap()
        .contenu;
    let p = apres.presentation.clone().unwrap();
    assert_eq!(p.rang, Some(1), "14 devant 11");
    assert!(!p.moyenne_classe && !p.absences);
    assert!(apres.rubriques.stages.is_empty(), "case décochée");
    assert_eq!(
        apres.rubriques.accompagnements,
        ["Plan d'accompagnement personnalisé (PAP)"],
        "seuls les plans pédagogiques s'impriment, pas les autres déclarations"
    );
    assert!(apres.lignes.iter().all(|l| l.moyenne_classe.is_none()));
    assert_eq!(apres.moyenne_generale_classe, None);
    assert_eq!(
        ent.bulletin_detail_for_actor(etab, dir, "direction", id)
            .await
            .unwrap()
            .contenu,
        avant
    );
    let (_, pdf) = ent
        .bulletin_pdf_for_actor(etab, dir, "direction", id2)
        .await
        .unwrap();
    assert!(pdf.starts_with(b"%PDF"));
}
