//! Socle 5, lot S8, contre la base locale de test : ouverture programmée (STR-16, 17), annulation
//! d'ouverture (STR-95), réouverture temporaire (STR-20), informations de rentrée (STR-96).

use super::*;
use chrono::{Duration, Utc};
use ent_auth::Role;
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    assert_local_postgres_url(&url).expect("ENT_DATABASE_URL doit être locale");
    let ent = PgEnt::connect(&url).await.expect("connect");
    ent.migrate().await.expect("migrate");
    let cast = ent.seed_labo_cast().await.expect("seed cast");
    Some((ent, cast))
}

fn acteur_de(cast: &LaboCast, user_id: Uuid, role: Role) -> Acteur<'static> {
    Acteur {
        etablissement_id: cast.etablissement_id,
        user_id,
        role: role.as_str(),
    }
}

/// Année en cours, année suivante préparée (périodes, classes) et élèves de 4B montés dedans.
async fn preparer(ent: &PgEnt, cast: &LaboCast) -> (Uuid, Uuid, Uuid) {
    let e = cast.etablissement_id;
    let dir = acteur_de(cast, cast.direction.user_id, Role::Direction);
    let n = ent.referentiel_annee_courante_assuree(e).await.unwrap();
    let p = PeriodeSaisie {
        code: "T1".into(),
        libelle: "T1".into(),
        kind: "trimestre".into(),
        date_debut: n.date_debut,
        date_fin: n.date_fin,
    };
    ent.ref_definir_periodes(&dir, n.id, None, std::slice::from_ref(&p))
        .await
        .unwrap();
    let (s, _) = ent
        .ref_preparer_annee_suivante(&dir, n.id, false)
        .await
        .unwrap();
    let c4b: Uuid = sqlx::query_scalar(
        "SELECT id FROM ent_classe WHERE etablissement_id = $1 AND annee_id = $2 AND code = '4B'",
    )
    .bind(e)
    .bind(n.id)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    let c4b_s: Uuid = sqlx::query_scalar(
        "SELECT id FROM ent_classe WHERE etablissement_id = $1 AND annee_id = $2 AND code = '5A'",
    )
    .bind(e)
    .bind(s.id)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    ent.ref_monter(&dir, n.id, s.id, &[(c4b, c4b_s)], false)
        .await
        .unwrap();
    (n.id, s.id, c4b_s)
}

async fn statut(ent: &PgEnt, annee: Uuid) -> String {
    sqlx::query_scalar("SELECT statut FROM ent_annee_scolaire WHERE id = $1")
        .bind(annee)
        .fetch_one(ent.pool())
        .await
        .unwrap()
}

async fn classe_de(ent: &PgEnt, eleve: Uuid) -> Option<String> {
    sqlx::query_scalar("SELECT classe FROM ent_eleve WHERE id = $1")
        .bind(eleve)
        .fetch_one(ent.pool())
        .await
        .unwrap()
}

#[tokio::test]
async fn annulation_d_ouverture_rend_l_annee_et_les_classes() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let dir = acteur_de(&cast, cast.direction.user_id, Role::Direction);
    let (n, s, _) = preparer(&ent, &cast).await;
    let avant = classe_de(&ent, cast.eleve_tom_id).await;
    ent.ref_ouvrir_annee_forcee(&dir, s, true).await.unwrap();
    assert_eq!(
        (
            statut(&ent, n).await.as_str(),
            statut(&ent, s).await.as_str()
        ),
        ("cloturee", "courante")
    );

    let apercu = ent.ref_apercu_annulation_ouverture(&dir, s).await.unwrap();
    assert!(apercu.possible, "{apercu:?}");
    // Un appel saisi dans la nouvelle année interdit l'annulation.
    let debut: chrono::NaiveDate =
        sqlx::query_scalar("SELECT date_debut FROM ent_annee_scolaire WHERE id = $1")
            .bind(s)
            .fetch_one(ent.pool())
            .await
            .unwrap();
    let appel = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_appel (id, etablissement_id, classe, jour, auteur_user_id) VALUES ($1,$2,'5A',$3,$4)")
        .bind(appel).bind(cast.etablissement_id).bind(debut).bind(cast.prof.user_id).execute(ent.pool()).await.unwrap();
    let err = ent.ref_annuler_ouverture(&dir, s).await.unwrap_err();
    assert!(
        matches!(err, EntDbError::ConflitDossier(m) if m.contains("appel")),
        "{err:?}"
    );
    sqlx::query("DELETE FROM ent_appel WHERE id = $1")
        .bind(appel)
        .execute(ent.pool())
        .await
        .unwrap();

    ent.ref_annuler_ouverture(&dir, s).await.unwrap();
    assert_eq!(
        (
            statut(&ent, n).await.as_str(),
            statut(&ent, s).await.as_str()
        ),
        ("courante", "preparation")
    );
    assert_eq!(classe_de(&ent, cast.eleve_tom_id).await, avant);
    // Rien à annuler une seconde fois ; la nouvelle année peut être rouverte plus tard.
    assert!(ent.ref_annuler_ouverture(&dir, s).await.is_err());
    ent.ref_ouvrir_annee_forcee(&dir, s, true).await.unwrap();
}

#[tokio::test]
async fn reouverture_bornee_reservee_a_la_direction() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let dir = acteur_de(&cast, cast.direction.user_id, Role::Direction);
    let adm = acteur_de(&cast, cast.administratif.user_id, Role::Administratif);
    let (n, s, _) = preparer(&ent, &cast).await;
    ent.ref_ouvrir_annee_forcee(&dir, s, true).await.unwrap();

    // La base refuse une réouverture hors commande.
    let direct = sqlx::query("UPDATE ent_annee_scolaire SET cloturee_le = NULL WHERE id = $1")
        .bind(n)
        .execute(ent.pool())
        .await;
    assert!(direct.is_err());
    assert!(matches!(
        ent.ref_rouvrir_annee(&adm, n, 3, "correction").await,
        Err(EntDbError::Forbidden)
    ));
    assert!(ent
        .ref_rouvrir_annee(&dir, n, 31, "correction")
        .await
        .is_err());
    assert!(
        ent.ref_rouvrir_annee(&dir, s, 3, "correction")
            .await
            .is_err(),
        "année non clôturée"
    );

    ent.ref_rouvrir_annee(&dir, n, 3, "correction d'une note")
        .await
        .unwrap();
    assert_eq!(statut(&ent, n).await, "cloturee");
    ent.exiger_annee_modifiable(cast.etablissement_id, n)
        .await
        .expect("écriture admise");
    assert!(
        ent.ref_ouvrir_annee(&dir, n).await.is_err(),
        "une année rouverte ne s'ouvre pas"
    );
    assert!(ent.ref_rouvrir_annee(&dir, n, 3, "encore").await.is_err());

    assert_eq!(
        ent.ref_reouvertures_refermer(cast.etablissement_id, Utc::now())
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        ent.ref_reouvertures_refermer(cast.etablissement_id, Utc::now() + Duration::days(4))
            .await
            .unwrap(),
        1
    );
    assert!(ent
        .exiger_annee_modifiable(cast.etablissement_id, n)
        .await
        .is_err());
    assert_eq!(statut(&ent, n).await, "cloturee");
}

#[tokio::test]
async fn ouverture_programmee_executee_une_fois_ou_en_echec_sans_effet() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let e = cast.etablissement_id;
    let dir = acteur_de(&cast, cast.direction.user_id, Role::Direction);
    let (n, s, _) = preparer(&ent, &cast).await;
    // Les périodes de notes de l'année en cours doivent être fermées à l'exécution.
    let periodes: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM ent_note_periode_v WHERE etablissement_id = $1 AND statut <> 'fermee'",
    )
    .bind(e)
    .fetch_all(ent.pool())
    .await
    .unwrap();
    for p in periodes {
        for statut in ["partielle_appreciations", "fermee"] {
            // Une période déjà au cran visé refuse le changement : c'est sans conséquence ici.
            let _ = ent
                .changer_statut_periode_for_actor(
                    e,
                    cast.direction.user_id,
                    Role::Direction.as_str(),
                    p,
                    statut,
                    None,
                )
                .await;
        }
    }
    let quand = Utc::now() + Duration::days(2);
    assert!(ent
        .ref_programmer_ouverture(&dir, s, Utc::now() - Duration::hours(1))
        .await
        .is_err());
    ent.ref_programmer_ouverture(&dir, s, quand).await.unwrap();
    assert!(
        ent.ref_programmer_ouverture(&dir, s, quand).await.is_err(),
        "une seule programmation"
    );
    ent.ref_annuler_ouverture_programmee(&dir, s).await.unwrap();
    assert_eq!(
        ent.ref_ouvertures_executer(e, quand + Duration::hours(1))
            .await
            .unwrap(),
        0
    );

    ent.ref_programmer_ouverture(&dir, s, quand).await.unwrap();
    assert_eq!(
        ent.ref_ouvertures_executer(e, quand - Duration::hours(1))
            .await
            .unwrap(),
        0
    );
    // Les classes disparaissent entre-temps : échec signalé, rien ne change.
    sqlx::query(
        "UPDATE ent_classe SET archivee_le = now() WHERE etablissement_id = $1 AND annee_id = $2",
    )
    .bind(e)
    .bind(s)
    .execute(ent.pool())
    .await
    .unwrap();
    assert_eq!(
        ent.ref_ouvertures_executer(e, quand + Duration::hours(1))
            .await
            .unwrap(),
        0
    );
    assert_eq!(statut(&ent, n).await, "courante");
    let l = ent.ref_ouvertures_programmees(&dir).await.unwrap();
    assert!(
        l.len() == 1 && l[0].etat == "echec" && l[0].motif_echec.is_some(),
        "{l:?}"
    );

    sqlx::query(
        "UPDATE ent_classe SET archivee_le = NULL WHERE etablissement_id = $1 AND annee_id = $2",
    )
    .bind(e)
    .bind(s)
    .execute(ent.pool())
    .await
    .unwrap();
    ent.ref_programmer_ouverture(&dir, s, quand).await.unwrap();
    assert_eq!(
        ent.ref_ouvertures_executer(e, quand + Duration::hours(1))
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        ent.ref_ouvertures_executer(e, quand + Duration::hours(1))
            .await
            .unwrap(),
        0
    );
    assert_eq!(statut(&ent, s).await, "courante");
}

#[tokio::test]
async fn informations_de_rentree_visibles_des_seules_familles_concernees() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let e = cast.etablissement_id;
    let dir = acteur_de(&cast, cast.direction.user_id, Role::Direction);
    let (n, s, _) = preparer(&ent, &cast).await;
    let debut: chrono::NaiveDate =
        sqlx::query_scalar("SELECT date_debut FROM ent_annee_scolaire WHERE id = $1")
            .bind(s)
            .fetch_one(ent.pool())
            .await
            .unwrap();
    assert!(
        ent.ref_publier_rentree(&dir, n, None, debut, None, None)
            .await
            .is_err(),
        "année en cours"
    );
    ent.ref_publier_rentree(
        &dir,
        s,
        None,
        debut,
        chrono::NaiveTime::from_hms_opt(8, 30, 0),
        Some("Portail principal"),
    )
    .await
    .unwrap();
    // Republier remplace.
    ent.ref_publier_rentree(
        &dir,
        s,
        None,
        debut,
        chrono::NaiveTime::from_hms_opt(9, 0, 0),
        None,
    )
    .await
    .unwrap();
    assert_eq!(
        ent.ref_rentree_informations(&dir, s).await.unwrap().len(),
        1
    );

    let vues = ent
        .ref_rentree_des_miens(e, cast.parent_tom.user_id, Role::Parent.as_str())
        .await
        .unwrap();
    assert!(
        !vues.is_empty() && vues.iter().all(|v| v.eleve_id != cast.eleve_lea_id),
        "{vues:?}"
    );
    assert_eq!(vues[0].heure, chrono::NaiveTime::from_hms_opt(9, 0, 0));
    let prof = ent
        .ref_rentree_des_miens(e, cast.prof.user_id, Role::Prof.as_str())
        .await;
    assert!(matches!(prof, Err(EntDbError::Forbidden)));
    ent.ref_ouvrir_annee_forcee(&dir, s, true).await.unwrap();
    assert!(ent
        .ref_rentree_des_miens(e, cast.parent_tom.user_id, Role::Parent.as_str())
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn cours_generes_depuis_l_offre_barrettes_et_listes() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let e = cast.etablissement_id;
    let dir = acteur_de(&cast, cast.direction.user_id, Role::Direction);
    let prof = acteur_de(&cast, cast.prof.user_id, Role::Prof);
    let annee = ent.referentiel_annee_courante_assuree(e).await.unwrap().id;
    let offre = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_offre_enseignement (id, etablissement_id, annee_id, code, libelle, modalite, public_type)
         VALUES ($1,$2,$3,'VDC','Vie de classe','commun','classe')",
    )
    .bind(offre).bind(e).bind(annee).execute(ent.pool()).await.unwrap();
    sqlx::query(
        "INSERT INTO ent_maquette_horaire (id, etablissement_id, annee_id, offre_id, heures_eleve) VALUES ($1,$2,$3,$4,1.5)",
    )
    .bind(Uuid::new_v4()).bind(e).bind(annee).bind(offre).execute(ent.pool()).await.unwrap();
    let classes: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_classe WHERE etablissement_id = $1 AND annee_id = $2 AND archivee_le IS NULL")
        .bind(e).bind(annee).fetch_one(ent.pool()).await.unwrap();

    assert!(matches!(
        ent.structure_cours_generer(&prof, annee, true).await,
        Err(EntDbError::Forbidden)
    ));
    let apercu = ent
        .structure_cours_generer(&dir, annee, true)
        .await
        .unwrap();
    let de_l_offre: Vec<_> = apercu
        .cours
        .iter()
        .filter(|c| c.offre_id == offre)
        .collect();
    assert_eq!((apercu.crees, de_l_offre.len() as i64), (0, classes));
    assert!(
        de_l_offre
            .iter()
            .all(|c| !c.existe && c.heures_hebdo == Some(1.5)),
        "{de_l_offre:?}"
    );
    assert!(
        ent.structure_cours_generer(&dir, annee, false)
            .await
            .unwrap()
            .crees
            >= classes
    );
    let encore = ent
        .structure_cours_generer(&dir, annee, false)
        .await
        .unwrap();
    assert_eq!(encore.crees, 0);
    assert!(encore.cours.iter().all(|c| c.existe), "{encore:?}");

    let cours: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM ent_cours WHERE etablissement_id = $1 AND offre_id = $2 ORDER BY id",
    )
    .bind(e)
    .bind(offre)
    .fetch_all(ent.pool())
    .await
    .unwrap();
    let saisie =
        |libelle: &str, c: Vec<Uuid>| crate::structure_cours_generation::AlignementSaisie {
            annee_id: annee,
            libelle: libelle.into(),
            cours: c,
        };
    assert!(ent
        .structure_alignement_creer(&dir, saisie("Seul", vec![cours[0]]))
        .await
        .is_err());
    let al = ent
        .structure_alignement_creer(&dir, saisie("VDC", cours[..2].to_vec()))
        .await
        .unwrap();
    assert!(
        ent.structure_alignement_creer(&dir, saisie("Autre", cours[..2].to_vec()))
            .await
            .is_err(),
        "un cours, une barrette"
    );
    assert_eq!(
        ent.structure_alignements(&dir, annee).await.unwrap().len(),
        2
    );
    ent.structure_alignement_supprimer(&dir, al).await.unwrap();

    let c4b: Uuid = sqlx::query_scalar(
        "SELECT id FROM ent_classe WHERE etablissement_id = $1 AND annee_id = $2 AND code = '4B'",
    )
    .bind(e)
    .bind(annee)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    let mut f = crate::structure_listes::ListeFiltre {
        annee_id: annee,
        classe_id: Some(c4b),
        ..Default::default()
    };
    assert!(matches!(
        ent.structure_liste_eleves(&prof, &f).await,
        Err(EntDbError::Forbidden)
    ));
    let liste = ent.structure_liste_eleves(&dir, &f).await.unwrap();
    assert!(
        !liste.is_empty() && liste.iter().all(|l| l.classe.as_deref() == Some("4B")),
        "{liste:?}"
    );
    f.affichage = true;
    let affichage = ent.structure_liste_eleves(&dir, &f).await.unwrap();
    assert!(
        affichage
            .iter()
            .all(|l| l.nom.chars().count() == 2 && l.regime.is_none() && l.enseignements.is_none()),
        "{affichage:?}"
    );
    f.classe_id = None;
    assert!(
        ent.structure_liste_eleves(&dir, &f).await.is_err(),
        "aucun critère"
    );
}

#[tokio::test]
async fn reprise_datee_rejette_sans_inventer_et_reste_rejouable() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let e = cast.etablissement_id;
    let dir = acteur_de(&cast, cast.direction.user_id, Role::Direction);
    let n = ent.referentiel_annee_courante_assuree(e).await.unwrap();
    sqlx::query("UPDATE ent_eleve SET ine = 'REPRISE0001' WHERE id = $1")
        .bind(cast.eleve_lea_id)
        .execute(ent.pool())
        .await
        .unwrap();
    let groupe = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_groupe (id, etablissement_id, annee_id, code, libelle) VALUES ($1,$2,$3,'REP-ESP','Espagnol')")
        .bind(groupe).bind(e).bind(n.id).execute(ent.pool()).await.unwrap();
    let ligne = |genre: &str, code: &str, debut: chrono::NaiveDate, ine: &str| {
        crate::structure_reprise::LigneReprise {
            ine: Some(ine.into()),
            genre: genre.into(),
            code: code.into(),
            debut,
            ..Default::default()
        }
    };
    let lignes = vec![
        ligne("groupe", "REP-ESP", n.date_debut, "REPRISE0001"),
        ligne("groupe", "INCONNU", n.date_debut, "REPRISE0001"),
        ligne(
            "groupe",
            "REP-ESP",
            n.date_debut - Duration::days(1),
            "REPRISE0001",
        ),
        ligne("groupe", "REP-ESP", n.date_debut, "ABSENT"),
    ];
    let compte = || async {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM ent_affectation WHERE groupe_id = $1")
            .bind(groupe)
            .fetch_one(ent.pool())
            .await
            .unwrap()
    };
    let apercu = ent
        .structure_reprise_datee(&dir, n.id, &lignes, true)
        .await
        .unwrap();
    assert_eq!((apercu.a_creer, apercu.rejets.len()), (1, 3), "{apercu:?}");
    assert_eq!(compte().await, 0, "l'aperçu n'écrit rien");
    assert_eq!(
        ent.structure_reprise_datee(&dir, n.id, &lignes, false)
            .await
            .unwrap()
            .a_creer,
        1
    );
    let encore = ent
        .structure_reprise_datee(&dir, n.id, &lignes, false)
        .await
        .unwrap();
    assert_eq!((encore.a_creer, encore.deja_presentes), (0, 1));
    assert_eq!(compte().await, 1);
}

#[tokio::test]
async fn toute_colonne_de_matiere_est_deplacee_ou_declaree_figee() {
    use crate::structure_matiere_fusion::{DEPLACEES, FIGEES};
    let Some((ent, _)) = labo().await else { return };
    let colonnes: Vec<(String, String)> = sqlx::query_as(
        "SELECT c.table_name::text, c.column_name::text FROM information_schema.columns c
           JOIN information_schema.tables t ON t.table_schema = c.table_schema AND t.table_name = c.table_name
          WHERE c.table_schema = 'public' AND t.table_type = 'BASE TABLE' AND c.column_name LIKE '%matiere_id'",
    )
    .fetch_all(ent.pool())
    .await
    .unwrap();
    let oubliees: Vec<_> = colonnes
        .iter()
        .filter(|(t, c)| {
            !DEPLACEES.contains(&(t.as_str(), c.as_str())) && !FIGEES.contains(&t.as_str())
        })
        .collect();
    assert!(
        oubliees.is_empty(),
        "la fusion de matières oublie : {oubliees:?}"
    );
}

#[tokio::test]
async fn fusion_de_matieres_deplace_les_cours_puis_se_defait() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let e = cast.etablissement_id;
    let dir = acteur_de(&cast, cast.direction.user_id, Role::Direction);
    let adm = acteur_de(&cast, cast.administratif.user_id, Role::Administratif);
    let annee = ent.referentiel_annee_courante_assuree(e).await.unwrap().id;
    let (source, cible) = (Uuid::new_v4(), Uuid::new_v4());
    for (id, code) in [(source, "HG1"), (cible, "HG2")] {
        sqlx::query(
            "INSERT INTO ent_matiere (id, etablissement_id, code, libelle) VALUES ($1,$2,$3,$3)",
        )
        .bind(id)
        .bind(e)
        .bind(code)
        .execute(ent.pool())
        .await
        .unwrap();
    }
    let offre = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_offre_enseignement (id, etablissement_id, annee_id, code, libelle, matiere_id, modalite, public_type)
         VALUES ($1,$2,$3,'HGO','Histoire',$4,'commun','classe')",
    )
    .bind(offre).bind(e).bind(annee).bind(source).execute(ent.pool()).await.unwrap();
    let matiere_de_l_offre = || async {
        sqlx::query_scalar::<_, Uuid>("SELECT matiere_id FROM ent_offre_enseignement WHERE id = $1")
            .bind(offre)
            .fetch_one(ent.pool())
            .await
            .unwrap()
    };

    assert!(matches!(
        ent.structure_matiere_fusionner(&adm, source, cible, true)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(ent
        .structure_matiere_fusionner(&dir, source, source, true)
        .await
        .is_err());
    let apercu = ent
        .structure_matiere_fusionner(&dir, source, cible, true)
        .await
        .unwrap();
    assert!(
        apercu
            .deplacees
            .iter()
            .any(|l| l.domaine == "ent_offre_enseignement" && l.nombre == 1),
        "{apercu:?}"
    );
    assert_eq!(matiere_de_l_offre().await, source, "l'aperçu n'écrit rien");

    let fait = ent
        .structure_matiere_fusionner(&dir, source, cible, false)
        .await
        .unwrap();
    assert_eq!(matiere_de_l_offre().await, cible);
    assert!(
        ent.structure_matiere_fusionner(&dir, source, cible, false)
            .await
            .is_err(),
        "déjà fusionnée"
    );
    let id = fait.fusion_id.expect("identifiant");
    assert!(ent
        .structure_matiere_fusions(&dir)
        .await
        .unwrap()
        .iter()
        .any(|f| f.id == id && f.defaisable));
    let (rendues, changees) = ent.structure_matiere_defusionner(&dir, id).await.unwrap();
    assert!(rendues >= 1 && changees == 0, "{rendues} {changees}");
    assert_eq!(matiere_de_l_offre().await, source);
    assert!(
        ent.structure_matiere_defusionner(&dir, id).await.is_err(),
        "déjà défaite"
    );
}
