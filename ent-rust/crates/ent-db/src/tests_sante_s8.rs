//! Socle 34 santé, lot S8 : crises sanitaires et évictions (décompte agrégé, contacts pour l'ARS, éviction à l'appel,
//! clôture ; CS-40 à CS-42), éprouvé contre PostgreSQL (feature `labo`). Sans `ENT_DATABASE_URL`, ignoré.

use super::tests_sante_s3::{cercle, evenements, interdit, labo, refus, INF};
use crate::sante_s8::{
    AjouterCas, DemandeContacts, EnregistrerEviction, OuvrirCrise, RetourEviction,
};
use chrono::Duration;
use uuid::Uuid;

fn ouvrir(nature: &str) -> OuvrirCrise {
    OuvrirCrise {
        nature: nature.into(),
        debut: None,
    }
}

fn cas(eleve: Uuid, niveau: &str, index: bool) -> AjouterCas {
    AjouterCas {
        eleve_id: eleve,
        niveau: niveau.into(),
        debut: None,
        cas_index: index,
    }
}

#[tokio::test]
async fn s8_decompte_agrege_liste_au_cercle_cloture_et_defense_en_base() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (inf, _med) = cercle(&ent, &cast).await;
    let (dir, prof, parent) = (
        cast.direction.user_id,
        cast.profs[0].user_id,
        cast.eleves[0].parent.user_id,
    );
    let pool = ent.pool_verif();

    // Qui ouvre : l'infirmerie du cercle et la direction ; ni un professeur, ni un parent, ni un nom inconnu.
    assert!(interdit(
        ent.sante_crise_ouvrir_for_actor(etab, prof, "prof", ouvrir("epidemie"))
            .await
    ));
    assert!(interdit(
        ent.sante_crise_ouvrir_for_actor(etab, parent, "parent", ouvrir("epidemie"))
            .await
    ));
    assert!(refus(
        ent.sante_crise_ouvrir_for_actor(etab, inf, INF, ouvrir("zombie"))
            .await
    ));
    let c = ent
        .sante_crise_ouvrir_for_actor(etab, dir, "direction", ouvrir("epidemie"))
        .await
        .unwrap();
    assert!(c.close_le.is_none());
    assert!(
        refus(
            ent.sante_crise_ouvrir_for_actor(etab, inf, INF, ouvrir("epidemie"))
                .await
        ),
        "une seule ouverte par nature"
    );
    assert!(evenements(&ent, etab, "sante.crise_ouverte").await >= 1);

    // Cas : le cercle seul ; un cas index ; un élève une seule fois.
    let (e1, e2, e3) = (cast.eleves[3].id, cast.eleves[4].id, cast.eleves[5].id);
    assert!(interdit(
        ent.sante_crise_cas_ajouter_for_actor(
            etab,
            dir,
            "direction",
            c.id,
            cas(e1, "leger", false)
        )
        .await
    ));
    assert!(refus(
        ent.sante_crise_cas_ajouter_for_actor(etab, inf, INF, c.id, cas(e1, "enorme", false))
            .await
    ));
    let c1 = ent
        .sante_crise_cas_ajouter_for_actor(etab, inf, INF, c.id, cas(e1, "modere", true))
        .await
        .unwrap();
    assert!(c1.cas_index);
    assert!(refus(
        ent.sante_crise_cas_ajouter_for_actor(etab, inf, INF, c.id, cas(e1, "leger", false))
            .await
    ));
    assert!(
        refus(
            ent.sante_crise_cas_ajouter_for_actor(etab, inf, INF, c.id, cas(e2, "leger", true))
                .await
        ),
        "un seul index"
    );
    ent.sante_crise_cas_ajouter_for_actor(etab, inf, INF, c.id, cas(e2, "leger", false))
        .await
        .unwrap();
    ent.sante_crise_cas_ajouter_for_actor(etab, inf, INF, c.id, cas(e3, "grave", false))
        .await
        .unwrap();

    // Décompte : la direction voit des nombres et aucune liste (CS-40) ; le cercle voit la liste.
    let d = ent
        .sante_crise_decompte_for_actor(etab, dir, "direction", c.id)
        .await
        .unwrap();
    assert_eq!(
        (d.cas, d.legers, d.moderes, d.graves, d.gueris),
        (3, 1, 1, 1, 0)
    );
    assert!(d.liste.is_none());
    let json = serde_json::to_string(&d).unwrap();
    assert!(
        !json.contains(&e1.to_string()) && !json.contains("nom"),
        "aucun nom dans le décompte de la direction"
    );
    let d = ent
        .sante_crise_decompte_for_actor(etab, inf, INF, c.id)
        .await
        .unwrap();
    assert_eq!(d.liste.as_ref().map(|l| l.len()), Some(3));
    assert!(interdit(
        ent.sante_crise_decompte_for_actor(etab, prof, "prof", c.id)
            .await
    ));

    // Guérison : une fois, jamais avant le début.
    let g = ent
        .sante_crise_cas_guerir_for_actor(etab, inf, INF, c.id, c1.id, None)
        .await
        .unwrap();
    assert!(g.gueri_le.is_some());
    assert!(refus(
        ent.sante_crise_cas_guerir_for_actor(etab, inf, INF, c.id, c1.id, None)
            .await
    ));
    assert!(interdit(
        ent.sante_crise_cas_guerir_for_actor(etab, dir, "direction", c.id, c1.id, None)
            .await
    ));

    // Défense en base : un cas ne se supprime pas ni ne se réécrit.
    assert!(sqlx::query("DELETE FROM ent_san_crise_cas WHERE id = $1")
        .bind(c1.id)
        .execute(pool)
        .await
        .is_err());
    assert!(
        sqlx::query("UPDATE ent_san_crise_cas SET niveau = 'grave' WHERE id = $1")
            .bind(c1.id)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(sqlx::query("DELETE FROM ent_san_crise WHERE id = $1")
        .bind(c.id)
        .execute(pool)
        .await
        .is_err());

    // Clôture : bilan agrégé figé, plus de cas ensuite, jamais rouverte.
    let close = ent
        .sante_crise_cloturer_for_actor(etab, dir, "direction", c.id)
        .await
        .unwrap();
    assert_eq!((close.bilan_cas, close.bilan_graves), (Some(3), Some(1)));
    assert!(refus(
        ent.sante_crise_cloturer_for_actor(etab, inf, INF, c.id)
            .await
    ));
    assert!(refus(
        ent.sante_crise_cas_ajouter_for_actor(
            etab,
            inf,
            INF,
            c.id,
            cas(cast.eleves[6].id, "leger", false)
        )
        .await
    ));
    assert!(sqlx::query("UPDATE ent_san_crise SET close_le = NULL, close_par = NULL, bilan_cas = NULL, bilan_graves = NULL,
                         bilan_evictions = NULL, bilan_exports = NULL WHERE id = $1").bind(c.id).execute(pool).await.is_err());
    assert!(evenements(&ent, etab, "sante.crise_close").await >= 1);
    // Chaque lecture nominative est tracée.
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_san_acces WHERE etablissement_id = $1 AND categorie = 'crise'",
    )
    .bind(etab)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(n >= 4, "traces : {n}");
}

#[tokio::test]
async fn s8_contacts_pour_l_ars_sans_nommer_le_cas_et_trace_sans_liste() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (inf, _) = cercle(&ent, &cast).await;
    let dir = cast.direction.user_id;
    let pool = ent.pool_verif();
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();

    // Une classe du labo avec au moins trois élèves affectés aujourd'hui : le cas, ses camarades, et un élève d'ailleurs.
    let classe: Option<(Uuid, Vec<Uuid>)> = sqlx::query_as(
        "SELECT classe_id, array_agg(DISTINCT eleve_id) FROM ent_affectation
          WHERE etablissement_id = $1 AND classe_id IS NOT NULL AND date_debut <= $2
            AND (date_fin IS NULL OR date_fin >= $2)
          GROUP BY classe_id HAVING count(DISTINCT eleve_id) >= 3 ORDER BY count(DISTINCT eleve_id) DESC LIMIT 1")
        .bind(etab).bind(jour).fetch_optional(pool).await.unwrap();
    let Some((_classe, membres)) = classe else {
        return eprintln!("skip: aucune classe de 3 élèves dans le labo");
    };
    let (cas_e, voisin, voisin2) = (membres[0], membres[1], membres[2]);
    // Le labo est partagé par les tests : un voisin peut avoir inscrit le cas dans un groupe ou une chambre. Ces liens-là sont
    // de vrais contacts ; ils sont relevés ici pour juger chaque contact qui n'est pas « classe ».
    let lies: Vec<Uuid> = sqlx::query_scalar(
        "SELECT b.eleve_id FROM ent_affectation a
           JOIN ent_affectation b ON b.etablissement_id = a.etablissement_id AND b.groupe_id = a.groupe_id
          WHERE a.etablissement_id = $1 AND a.eleve_id = $2
         UNION SELECT j.eleve_id FROM ent_internat_affectation i
           JOIN ent_internat_affectation j ON j.etablissement_id = i.etablissement_id AND j.chambre_id = i.chambre_id
          WHERE i.etablissement_id = $1 AND i.eleve_id = $2")
        .bind(etab).bind(cas_e).fetch_all(pool).await.unwrap();
    let loin: Uuid = sqlx::query_scalar(
        "SELECT e.id FROM ent_eleve e WHERE e.etablissement_id = $1 AND e.fusionne_dans IS NULL
            AND NOT (e.id = ANY ($3))
            AND NOT EXISTS (SELECT 1 FROM ent_affectation a WHERE a.etablissement_id = e.etablissement_id AND a.eleve_id = e.id
                              AND a.classe_id IN (SELECT classe_id FROM ent_affectation WHERE eleve_id = $2))
          LIMIT 1").bind(etab).bind(cas_e).bind(&lies).fetch_optional(pool).await.unwrap().unwrap_or_else(Uuid::new_v4);
    let c = ent
        .sante_crise_ouvrir_for_actor(etab, inf, INF, ouvrir("cas_grave"))
        .await
        .unwrap();
    let index = ent
        .sante_crise_cas_ajouter_for_actor(etab, inf, INF, c.id, cas(cas_e, "grave", true))
        .await
        .unwrap();
    let demande = |r: &str| DemandeContacts {
        reference: r.into(),
        fenetre_jours: None,
    };

    // Cercle seul ; référence obligatoire ; fenêtre bornée.
    assert!(interdit(
        ent.sante_crise_contacts_for_actor(
            etab,
            dir,
            "direction",
            c.id,
            index.id,
            demande("ARS-2026-114")
        )
        .await
    ));
    assert!(refus(
        ent.sante_crise_contacts_for_actor(etab, inf, INF, c.id, index.id, demande("x"))
            .await
    ));
    assert!(refus(
        ent.sante_crise_contacts_for_actor(
            etab,
            inf,
            INF,
            c.id,
            index.id,
            DemandeContacts {
                reference: "ARS-2026-114".into(),
                fenetre_jours: Some(90)
            }
        )
        .await
    ));
    assert!(
        ent.sante_crise_contacts_for_actor(
            etab,
            inf,
            INF,
            c.id,
            Uuid::new_v4(),
            demande("ARS-2026-114")
        )
        .await
        .is_err(),
        "cas inconnu"
    );

    let r = ent
        .sante_crise_contacts_for_actor(etab, inf, INF, c.id, index.id, demande("ARS-2026-114"))
        .await
        .unwrap();
    let ids: Vec<Uuid> = r.contacts.iter().map(|x| x.eleve_id).collect();
    assert!(
        ids.contains(&voisin) && ids.contains(&voisin2),
        "les camarades de classe"
    );
    assert!(!ids.contains(&cas_e), "le cas n'est jamais nommé (§10.13)");
    assert!(
        !ids.contains(&loin),
        "un élève d'une autre classe n'est pas un contact"
    );
    assert!(r
        .contacts
        .iter()
        .filter(|x| membres.contains(&x.eleve_id))
        .all(|x| x.lien == "classe"));
    assert!(r
        .contacts
        .iter()
        .all(|x| x.lien == "classe" || lies.contains(&x.eleve_id)));
    // La trace garde la référence et le nombre, jamais la liste.
    let (nb, reference): (i32, String) = sqlx::query_as(
        "SELECT nb_contacts, reference FROM ent_san_crise_contacts WHERE etablissement_id = $1 AND crise_id = $2")
        .bind(etab).bind(c.id).fetch_one(pool).await.unwrap();
    assert_eq!(
        (nb as usize, reference.as_str()),
        (r.contacts.len(), "ARS-2026-114")
    );
    assert!(
        sqlx::query("UPDATE ent_san_crise_contacts SET nb_contacts = 0 WHERE crise_id = $1")
            .bind(c.id)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(evenements(&ent, etab, "sante.contacts_exportes").await >= 1);
    ent.sante_crise_cloturer_for_actor(etab, inf, INF, c.id)
        .await
        .unwrap();
}

#[tokio::test]
async fn s8_eviction_dispense_sans_cause_retour_avec_certificat_et_canicule() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (inf, _) = cercle(&ent, &cast).await;
    let (dir, prof) = (cast.direction.user_id, cast.profs[0].user_id);
    let pool = ent.pool_verif();
    let eleve = cast.eleves[1].id;
    let ev = |cause: &str, requis: bool, crise: Option<Uuid>| EnregistrerEviction {
        eleve_id: eleve,
        cause: cause.into(),
        debut: None,
        fin_prevue: None,
        certificat_requis: requis,
        crise_id: crise,
    };

    // Cercle seul ; cause de la liste fermée ; dates bornées.
    assert!(interdit(
        ent.sante_eviction_enregistrer_for_actor(etab, dir, "direction", ev("gale", true, None))
            .await
    ));
    assert!(interdit(
        ent.sante_eviction_enregistrer_for_actor(etab, prof, "prof", ev("gale", true, None))
            .await
    ));
    assert!(refus(
        ent.sante_eviction_enregistrer_for_actor(etab, inf, INF, ev("peste", true, None))
            .await
    ));
    let mut lointaine = ev("gale", true, None);
    lointaine.fin_prevue =
        Some(ent.aujourdhui_etablissement(etab).await.unwrap() + Duration::days(200));
    assert!(refus(
        ent.sante_eviction_enregistrer_for_actor(etab, inf, INF, lointaine)
            .await
    ));

    let crise = ent
        .sante_crise_ouvrir_for_actor(etab, inf, INF, ouvrir("canicule"))
        .await
        .unwrap();
    let e = ent
        .sante_eviction_enregistrer_for_actor(etab, inf, INF, ev("gale", true, Some(crise.id)))
        .await
        .unwrap();
    assert!(
        refus(
            ent.sante_eviction_enregistrer_for_actor(etab, inf, INF, ev("pediculose", false, None))
                .await
        ),
        "une seule ouverte"
    );
    assert!(evenements(&ent, etab, "sante.eviction").await >= 1);

    // L'appel reçoit une dispense de présence sans cause, sans lien vers la santé (CS-42).
    let (nature, source, ref_type, ref_id): (String, String, Option<String>, Option<Uuid>) = sqlx::query_as(
        "SELECT nature, source, origine_ref_type, origine_ref_id FROM ent_asd_situation
          WHERE etablissement_id = $1 AND eleve_id = $2 AND nature = 'dispense_presence' AND etat = 'active'
          ORDER BY cree_le DESC LIMIT 1").bind(etab).bind(eleve).fetch_one(pool).await.unwrap();
    assert_eq!(
        (nature.as_str(), source.as_str(), ref_type, ref_id),
        ("dispense_presence", "socle", None, None)
    );

    // Liste des évictions : le cercle seul (la cause est un secret).
    assert!(ent
        .sante_evictions_for_actor(etab, inf, INF)
        .await
        .unwrap()
        .iter()
        .any(|x| x.id == e.id));
    assert!(interdit(
        ent.sante_evictions_for_actor(etab, dir, "direction").await
    ));

    // Clôture refusée tant que l'éviction de la situation n'a pas de retour.
    assert!(refus(
        ent.sante_crise_cloturer_for_actor(etab, dir, "direction", crise.id)
            .await
    ));
    // Retour : sans certificat refusé, avec certificat accepté, une seule fois.
    assert!(refus(
        ent.sante_eviction_retour_for_actor(
            etab,
            inf,
            INF,
            e.id,
            RetourEviction {
                date: None,
                certificat_depose: false
            }
        )
        .await
    ));
    assert!(interdit(
        ent.sante_eviction_retour_for_actor(
            etab,
            dir,
            "direction",
            e.id,
            RetourEviction {
                date: None,
                certificat_depose: true
            }
        )
        .await
    ));
    let r = ent
        .sante_eviction_retour_for_actor(
            etab,
            inf,
            INF,
            e.id,
            RetourEviction {
                date: None,
                certificat_depose: true,
            },
        )
        .await
        .unwrap();
    assert!(r.retour_le.is_some());
    assert!(refus(
        ent.sante_eviction_retour_for_actor(
            etab,
            inf,
            INF,
            e.id,
            RetourEviction {
                date: None,
                certificat_depose: true
            }
        )
        .await
    ));
    let ouverte: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_asd_situation WHERE etablissement_id = $1 AND eleve_id = $2
                                          AND nature = 'dispense_presence' AND etat = 'active'",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(ouverte, 0, "la dispense à l'appel est close avec le retour");
    assert!(sqlx::query("DELETE FROM ent_san_eviction WHERE id = $1")
        .bind(e.id)
        .execute(pool)
        .await
        .is_err());
    assert!(
        sqlx::query("UPDATE ent_san_eviction SET cause = 'grippe' WHERE id = $1")
            .bind(e.id)
            .execute(pool)
            .await
            .is_err()
    );

    // Canicule : les élèves à consigne de chaleur, pour la direction comme pour l'infirmerie.
    sqlx::query(
        "INSERT INTO ent_san_consigne (id, etablissement_id, eleve_id, code, source, du, cree_par)
                 VALUES ($1, $2, $3, 'eviter_chaleur', 'manuelle', ent_aujourdhui() - 1, $4)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(eleve)
    .bind(inf)
    .execute(pool)
    .await
    .ok();
    let l = ent
        .sante_crise_a_risque_for_actor(etab, dir, "direction", crise.id)
        .await
        .unwrap();
    assert!(l.iter().all(|x| !x.libelle.is_empty()));
    assert!(interdit(
        ent.sante_crise_a_risque_for_actor(etab, prof, "prof", crise.id)
            .await
    ));

    let close = ent
        .sante_crise_cloturer_for_actor(etab, dir, "direction", crise.id)
        .await
        .unwrap();
    assert_eq!(close.bilan_evictions, Some(1));
}
