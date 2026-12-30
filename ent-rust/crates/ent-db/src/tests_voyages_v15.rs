//! Socle 42, lot V15a (migration 739) : règles de conservation et purges.
//! Contre la base locale de test (feature `labo`). Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use crate::tests_voyages_v0a::Cadre;
use crate::voyages_conservation::RegleSaisie;
use ent_auth::Role;
use uuid::Uuid;

async fn courrier(c: &Cadre, jours: i32, rattache: bool, sortie: Option<Uuid>) -> Uuid {
    let id = Uuid::new_v4();
    if rattache {
        sqlx::query(
            "INSERT INTO ent_courrier_entrant (id, etablissement_id, message_externe_id, recu_le, expediteur_email, expediteur_domaine, objet, statut, sortie_id, mode, raison, trie_par_user_id, trie_le)
             VALUES ($1,$2,$3, now() - make_interval(days => $4),'x@exemple.fr','exemple.fr','Objet','rattache',$5,'humain','tri_humain',$6,now())",
        )
        .bind(id).bind(c.etab).bind(id.to_string()).bind(jours).bind(sortie).bind(c.dir)
        .execute(c.ent.pool_verif()).await.unwrap();
    } else {
        sqlx::query(
            "INSERT INTO ent_courrier_entrant (id, etablissement_id, message_externe_id, recu_le, expediteur_email, expediteur_domaine, objet)
             VALUES ($1,$2,$3, now() - make_interval(days => $4),'x@exemple.fr','exemple.fr','Objet')",
        )
        .bind(id).bind(c.etab).bind(id.to_string()).bind(jours)
        .execute(c.ent.pool_verif()).await.unwrap();
    }
    sqlx::query("INSERT INTO ent_courrier_piece (id, etablissement_id, courrier_id, nom, mime, taille, sha256, cle_objet) VALUES ($1,$2,$3,'p.pdf','application/pdf',10,$4,$5)")
        .bind(Uuid::new_v4()).bind(c.etab).bind(id).bind("a".repeat(64)).bind(format!("cle/{id}"))
        .execute(c.ent.pool_verif()).await.unwrap();
    id
}

async fn existe(c: &Cadre, id: Uuid) -> bool {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_courrier_entrant WHERE id = $1)")
        .bind(id)
        .fetch_one(c.ent.pool_verif())
        .await
        .unwrap()
}

/// Règles : défaut, raccourcissement permis, allongement et catégorie fixe refusés, réservé à la direction.
#[tokio::test]
async fn regles_de_conservation() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let dir = c.a(c.dir, Role::Direction);
    let r = c.ent.voyage_conservation_regles(&dir).await.unwrap();
    assert_eq!(r.len(), 8);
    assert!(r
        .iter()
        .all(|x| !x.personnalisee && x.duree_jours == x.duree_defaut_jours));
    assert!(c
        .ent
        .voyage_conservation_regles(&c.a(c.prof, Role::Prof))
        .await
        .is_err());
    assert!(c
        .ent
        .voyage_conservation_regler(
            &c.a(c.prof, Role::Prof),
            "journal_photos",
            RegleSaisie { duree_jours: 5 }
        )
        .await
        .is_err());
    c.ent
        .voyage_conservation_regler(&dir, "journal_photos", RegleSaisie { duree_jours: 5 })
        .await
        .unwrap();
    assert!(c
        .ent
        .voyage_conservation_regler(&dir, "journal_photos", RegleSaisie { duree_jours: 16 })
        .await
        .is_err());
    assert!(c
        .ent
        .voyage_conservation_regler(&dir, "journal_photos", RegleSaisie { duree_jours: -1 })
        .await
        .is_err());
    assert!(c
        .ent
        .voyage_conservation_regler(&dir, "pieces_comptables", RegleSaisie { duree_jours: 100 })
        .await
        .is_err());
    assert!(c
        .ent
        .voyage_conservation_regler(&dir, "inconnue", RegleSaisie { duree_jours: 1 })
        .await
        .is_err());
    let r = c.ent.voyage_conservation_regles(&dir).await.unwrap();
    let j = r.iter().find(|x| x.categorie == "journal_photos").unwrap();
    assert!(j.personnalisee && j.duree_jours == 5);
}

/// Purge des courriers non rattachés : seuls les échus et non rattachés partent, avec leurs pièces ; trace sans contenu.
#[tokio::test]
async fn purge_du_courrier_non_rattache() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let dir = c.a(c.dir, Role::Direction);
    let s = c.creer("Voyage purge", "voyage").await;
    let vieux = courrier(&c, 120, false, None).await;
    let recent = courrier(&c, 10, false, None).await;
    let rattache = courrier(&c, 120, true, Some(s.id)).await;
    let ech = c.ent.voyage_conservation_echeances(&dir).await.unwrap();
    assert_eq!(
        ech.iter()
            .find(|e| e.categorie == "courrier_non_rattache")
            .unwrap()
            .a_purger,
        1
    );
    assert!(c
        .ent
        .voyage_conservation_purger(&c.a(c.prof, Role::Prof), "courrier_non_rattache")
        .await
        .is_err());
    assert!(c
        .ent
        .voyage_conservation_purger(&dir, "journal_photos")
        .await
        .is_err());
    let p = c
        .ent
        .voyage_conservation_purger(&dir, "courrier_non_rattache")
        .await
        .unwrap();
    assert_eq!(p.nb_lignes, 1);
    assert_eq!(p.objets, vec![format!("cle/{vieux}")]);
    assert!(!existe(&c, vieux).await);
    assert!(existe(&c, recent).await);
    // Le courrier rattaché n'est jamais touché.
    assert!(existe(&c, rattache).await);
    // Une règle plus courte rend le récent échu.
    c.ent
        .voyage_conservation_regler(
            &dir,
            "courrier_non_rattache",
            RegleSaisie { duree_jours: 5 },
        )
        .await
        .unwrap();
    let p = c
        .ent
        .voyage_conservation_purger(&dir, "courrier_non_rattache")
        .await
        .unwrap();
    assert_eq!(p.nb_lignes, 1);
    assert!(!existe(&c, recent).await);
    // Rien d'échu : purge à zéro, mais tracée.
    let p = c
        .ent
        .voyage_conservation_purger(&dir, "contacts_chauffeur")
        .await
        .unwrap();
    assert_eq!(p.nb_lignes, 0);
    let traces = c.ent.voyage_conservation_purges(&dir).await.unwrap();
    assert_eq!(traces.len(), 3);
    // La trace est en ajout seul.
    assert!(
        sqlx::query("DELETE FROM ent_sortie_purge WHERE etablissement_id = $1")
            .bind(c.etab)
            .execute(c.ent.pool_verif())
            .await
            .is_err()
    );
}

/// V15 (suite) : le passage quotidien purge seul les pièces déposées par les familles, 31 jours après la fin du séjour ; la
/// trace n'a pas d'auteur ; un second passage ne fait rien et ne trace rien.
#[tokio::test]
async fn passage_quotidien_purge_les_pieces_des_familles_apres_le_sejour() {
    let Some(x) = crate::tests_voyages_v2a::suivi().await else {
        return;
    };
    let (etab, sortie) = (x.c.etab, x.s.id);
    let cle = format!("{etab}/sortie_piece_famille/copie-identite");
    let piece = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_sortie_piece_demandee (id, etablissement_id, sortie_id, libelle) VALUES ($1,$2,$3,'Carte d''identité')")
        .bind(piece).bind(etab).bind(sortie)
        .execute(x.c.ent.pool_verif()).await.unwrap();
    sqlx::query(
        "INSERT INTO ent_sortie_piece_depot (id, etablissement_id, piece_id, participant_id, cle_objet, nom, mime, taille, sha256, depose_par_user_id)
         VALUES ($1,$2,$3,$4,$7,'cni.pdf','application/pdf',10,$5,$6)",
    )
    .bind(Uuid::new_v4()).bind(etab).bind(piece).bind(x.p0).bind("b".repeat(64)).bind(x.parent_a).bind(&cle)
    .execute(x.c.ent.pool_verif()).await.unwrap();
    sqlx::query("INSERT INTO ent_objet (id, etablissement_id, cle_objet, taille, sha256) VALUES ($1,$2,$4,10,$3)")
        .bind(Uuid::new_v4()).bind(etab).bind("b".repeat(64)).bind(&cle).execute(x.c.ent.pool_verif()).await.unwrap();
    let depots = || async {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM ent_sortie_piece_depot WHERE etablissement_id = $1 AND piece_id = $2")
            .bind(etab).bind(piece).fetch_one(x.c.ent.pool_verif()).await.unwrap()
    };
    // Le séjour n'a pas eu lieu : rien n'est échu.
    assert_eq!(x.c.ent.voyages_conservation_passage(etab).await.unwrap(), 0);
    assert_eq!(depots().await, 1);
    // Séjour terminé depuis 20 jours (retour jamais saisi) : la durée de 31 jours n'est pas atteinte.
    sqlx::query("UPDATE ent_sortie SET debut = now() - interval '21 days', fin = now() - interval '20 days', etat = 'en_cours' WHERE etablissement_id = $1 AND id = $2")
        .bind(etab).bind(sortie).execute(x.c.ent.pool_verif()).await.unwrap();
    assert_eq!(x.c.ent.voyages_conservation_passage(etab).await.unwrap(), 0);
    assert_eq!(depots().await, 1);
    // Terminé depuis 40 jours : la pièce part, le registre des objets la marque supprimée, la trace est sans auteur.
    sqlx::query("UPDATE ent_sortie SET debut = now() - interval '41 days', fin = now() - interval '40 days' WHERE etablissement_id = $1 AND id = $2")
        .bind(etab).bind(sortie).execute(x.c.ent.pool_verif()).await.unwrap();
    assert_eq!(x.c.ent.voyages_conservation_passage(etab).await.unwrap(), 1);
    assert_eq!(depots().await, 0);
    let marque: bool = sqlx::query_scalar("SELECT supprime_le IS NOT NULL FROM ent_objet WHERE etablissement_id = $1 AND cle_objet = $2")
        .bind(etab).bind(&cle).fetch_one(x.c.ent.pool_verif()).await.unwrap();
    assert!(marque, "le registre garde la date de destruction");
    let (nb, objets, auteur): (i32, i32, Option<Uuid>) = sqlx::query_as(
        "SELECT nb_lignes, nb_objets, fait_par_user_id FROM ent_sortie_purge WHERE etablissement_id = $1 AND categorie = 'copies_identite'",
    )
    .bind(etab).fetch_one(x.c.ent.pool_verif()).await.unwrap();
    assert_eq!((nb, objets, auteur), (1, 1, None));
    // Second passage : rien à purger, aucune nouvelle trace.
    assert_eq!(x.c.ent.voyages_conservation_passage(etab).await.unwrap(), 0);
    let traces: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_sortie_purge WHERE etablissement_id = $1 AND categorie = 'copies_identite'")
        .bind(etab).fetch_one(x.c.ent.pool_verif()).await.unwrap();
    assert_eq!(traces, 1);
}
