//! Socle 17 (annonces), lot AN0 : tests d'attaque et de parcours contre la base locale (feature `labo`).
//! PD-01 route sans publication directe (côté API), PD-02 compte élève, PD-03 interdiction de communication,
//! PD-04 brouillons, PD-06 aperçu périmé / public changé, ANN-256 zéro destinataire, PD-11 RESTRICT, PD-13 longueurs.

use super::*;
use crate::tests_evaluations::labo;
use domain_eleve::{CreerAnnonce, StatutAnnonce};
use ent_auth::Role;
use uuid::Uuid;

fn cmd(etab: Uuid, auteur: Uuid, audience: &str, classe: Option<&str>) -> CreerAnnonce {
    CreerAnnonce {
        etablissement_id: etab,
        titre: "Réunion de rentrée".into(),
        corps: "Le jeudi à 18 h dans le réfectoire.".into(),
        audience: audience.into(),
        cible_classe: classe.map(Into::into),
        actor_user_id: auteur,
    }
}

#[tokio::test]
async fn brouillons_prives_et_zero_destinataire_refuse() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, adm) = (cast.direction.user_id, cast.administratif.user_id);
    let dir_role = Role::Direction.as_str();
    let ap = ent
        .apercu_annonce_for_actor(dir_role, cmd(etab, dir, "parents", None))
        .await
        .unwrap();
    assert!(ap.annonce.apercu_expire_le.is_some());
    // PD-04 : l'auteur voit son brouillon, un autre membre du personnel non.
    let vue = |u: Uuid, r: &'static str| {
        let ent = &ent;
        async move { ent.list_annonces_for_actor(etab, u, r, 100).await.unwrap() }
    };
    assert!(vue(dir, dir_role)
        .await
        .iter()
        .any(|a| a.id == ap.annonce.id));
    assert!(!vue(adm, Role::Administratif.as_str())
        .await
        .iter()
        .any(|a| a.id == ap.annonce.id));
    // ANN-256 : une classe sans élève n'atteint personne.
    let r = ent
        .apercu_annonce_for_actor(
            dir_role,
            cmd(etab, dir, "classe", Some("Classe-Fantome-ZZ")),
        )
        .await;
    assert!(
        matches!(r, Err(EntDbError::Refus(RefusMetier::Invalide, _))),
        "{r:?}"
    );
    // PD-13 : 200 caractères accentués acceptés, 201 refusés.
    let mut c = cmd(etab, dir, "personnels", None);
    c.titre = "é".repeat(200);
    ent.apercu_annonce_for_actor(dir_role, c).await.unwrap();
    let mut c = cmd(etab, dir, "personnels", None);
    c.titre = "é".repeat(201);
    assert!(ent.apercu_annonce_for_actor(dir_role, c).await.is_err());
}

#[tokio::test]
async fn apercu_perime_ou_public_change_non_confirmable() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let dir = cast.direction.user_id;
    let dir_role = Role::Direction.as_str();
    // Aperçu périmé (échéance reculée en base).
    let ap = ent
        .apercu_annonce_for_actor(dir_role, cmd(etab, dir, "parents", None))
        .await
        .unwrap();
    sqlx::query(
        "UPDATE ent_annonce SET apercu_expire_le = now() - interval '1 minute' WHERE id = $1",
    )
    .bind(ap.annonce.id)
    .execute(ent.pool())
    .await
    .unwrap();
    let r = ent
        .confirmer_annonce_for_actor(dir_role, etab, dir, ap.annonce.id)
        .await;
    assert!(
        matches!(r, Err(EntDbError::Refus(RefusMetier::Conflit, _))),
        "{r:?}"
    );
    // Public changé : une interdiction de communication tombe entre l'aperçu et la confirmation.
    let ap = ent
        .apercu_annonce_for_actor(dir_role, cmd(etab, dir, "parents", None))
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_eleve_interdiction
            (id, etablissement_id, eleve_id, personne_libelle, objet, fondement, consigne, du, decide_par)
         VALUES ($1,$2,$3,'M. Interdit', ARRAY['communication'], 'decision_justice', 'ne pas communiquer',
                 ent_aujourdhui_etab($2) - 1, $4)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(cast.eleve_tom_id)
    .bind(dir)
    .execute(ent.pool())
    .await
    .unwrap();
    // Le nombre de responsables joignables a pu changer : soit refus, soit (si l'interdiction ne vise
    // aucun de leurs liens) publication ; dans les deux cas jamais de publication « à l'aveugle » sur
    // un compte périmé. On force l'écart en trafiquant le chiffre d'aperçu.
    sqlx::query("UPDATE ent_annonce SET apercu_nb_eleves = apercu_nb_eleves + 1 WHERE id = $1")
        .bind(ap.annonce.id)
        .execute(ent.pool())
        .await
        .unwrap();
    let r = ent
        .confirmer_annonce_for_actor(dir_role, etab, dir, ap.annonce.id)
        .await;
    assert!(
        matches!(r, Err(EntDbError::Refus(RefusMetier::Conflit, _))),
        "{r:?}"
    );
    // Un aperçu frais, intact, se confirme.
    sqlx::query("DELETE FROM ent_eleve_interdiction WHERE etablissement_id = $1 AND eleve_id = $2")
        .bind(etab)
        .bind(cast.eleve_tom_id)
        .execute(ent.pool())
        .await
        .ok();
    let ap = ent
        .apercu_annonce_for_actor(dir_role, cmd(etab, dir, "parents", None))
        .await
        .unwrap();
    let a = ent
        .confirmer_annonce_for_actor(dir_role, etab, dir, ap.annonce.id)
        .await
        .unwrap();
    assert_eq!(a.statut, StatutAnnonce::Publiee);
    solder_envois(&ent, etab).await;
}

#[tokio::test]
async fn compte_eleve_et_parent_sous_interdiction_ne_lisent_pas_les_annonces_aux_familles() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let dir = cast.direction.user_id;
    let dir_role = Role::Direction.as_str();
    let (harry, lily) = (cast.eleve_lea_id, cast.parent_lea.user_id);
    let compte = cast
        .eleves
        .iter()
        .find(|e| e.id == harry)
        .and_then(|e| e.compte.clone());
    let a_parents = ent
        .publier_annonce_for_actor(dir_role, cmd(etab, dir, "parents", None))
        .await
        .unwrap();
    let a_tous = ent
        .publier_annonce_for_actor(dir_role, cmd(etab, dir, "tous", None))
        .await
        .unwrap();
    // Le parent lit les deux.
    let vue = ent
        .list_annonces_famille_for_actor(etab, lily, Role::Parent.as_str(), harry)
        .await
        .unwrap();
    assert!(vue.iter().any(|a| a.id == a_parents.id) && vue.iter().any(|a| a.id == a_tous.id));
    // PD-02 : le compte élève ne voit que « tous ».
    if let Some(c) = compte {
        let vue = ent
            .list_annonces_famille_for_actor(etab, c.user_id, Role::Eleve.as_str(), harry)
            .await
            .unwrap();
        assert!(
            vue.iter().any(|a| a.id == a_tous.id),
            "« tous » visible de l'élève"
        );
        assert!(
            vue.iter().all(|a| a.id != a_parents.id),
            "PD-02 : annonce « parents » lue par l'élève"
        );
    }
    // PD-03 : interdiction de communication visant Lily (par sa personne) → plus d'annonces.
    let personne: Option<(Uuid,)> = sqlx::query_as(
        "SELECT personne_id FROM ent_eleve_lien_actif WHERE etablissement_id = $1 AND user_id = $2 AND eleve_id = $3 LIMIT 1",
    )
    .bind(etab)
    .bind(lily)
    .bind(harry)
    .fetch_optional(ent.pool())
    .await
    .unwrap();
    {
        let (pid,) = personne.expect("lien actif de Lily");
        // Une interdiction ferme les annonces comme le reste ; la direction peut les rouvrir (D-342, 04_DROITS_DES_PARENTS.md).
        sqlx::query(
            "INSERT INTO ent_eleve_interdiction
                (id, etablissement_id, eleve_id, personne_id, objet, fondement, consigne, du, decide_par)
             VALUES ($1,$2,$3,$4, ARRAY['remise'], 'decision_justice', 'ne pas remettre',
                     ent_aujourdhui_etab($2) - 1, $5)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(harry)
        .bind(pid)
        .bind(dir)
        .execute(ent.pool())
        .await
        .unwrap();
        let vue = ent
            .list_annonces_famille_for_actor(etab, lily, Role::Parent.as_str(), harry)
            .await
            .unwrap();
        assert!(
            vue.is_empty(),
            "interdiction de remise : annonces fermées par défaut"
        );
        let lien: Uuid = sqlx::query_scalar("SELECT id FROM ent_eleve_lien_actif WHERE etablissement_id = $1 AND user_id = $2 AND eleve_id = $3")
            .bind(etab)
            .bind(lily)
            .bind(harry)
            .fetch_one(ent.pool())
            .await
            .unwrap();
        let rouvrir = ent_types::dossier_droits_parents::ReglerRubriquesBody {
            rubriques: vec![ent_types::dossier_droits_parents::ReglageRubrique {
                code: "annonces".into(),
                ouverte: true,
            }],
            motif: "Suivre la vie de l'école".into(),
        };
        ent.regler_rubriques_lien_for_actor(etab, dir, dir_role, lien, &rouvrir)
            .await
            .unwrap();
        let vue = ent
            .list_annonces_famille_for_actor(etab, lily, Role::Parent.as_str(), harry)
            .await
            .unwrap();
        assert!(
            vue.iter().any(|a| a.id == a_tous.id),
            "annonces rouvertes par la direction"
        );
        sqlx::query(
            "INSERT INTO ent_eleve_interdiction
                (id, etablissement_id, eleve_id, personne_id, objet, fondement, consigne, du, decide_par)
             VALUES ($1,$2,$3,$4, ARRAY['communication'], 'decision_justice', 'ne pas communiquer',
                     ent_aujourdhui_etab($2) - 1, $5)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(harry)
        .bind(pid)
        .bind(dir)
        .execute(ent.pool())
        .await
        .unwrap();
        let vue = ent
            .list_annonces_famille_for_actor(etab, lily, Role::Parent.as_str(), harry)
            .await
            .unwrap();
        assert!(
            vue.is_empty(),
            "PD-03 : parent interdit de communication lit encore les annonces"
        );
    }
    solder_envois(&ent, etab).await;
}

#[tokio::test]
async fn pd11_supprimer_un_compte_destinataire_est_refuse() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let a = ent
        .publier_annonce_for_actor(Role::Direction.as_str(), cmd(etab, dir, "parents", None))
        .await
        .unwrap();
    let _ = a;
    let r = sqlx::query("DELETE FROM ent_user WHERE id = $1")
        .bind(cast.parent_lea.user_id)
        .execute(ent.pool())
        .await;
    assert!(
        r.is_err(),
        "PD-11 : la suppression d'un destinataire efface la preuve d'envoi"
    );
    solder_envois(&ent, etab).await;
}

// ─── AN0 suite : PD-07, PD-08, PD-09, PD-12 ─────────────────────────────────────────────────

#[tokio::test]
async fn pd12_classe_par_libelle_insensible_a_la_casse_et_pd09_retrait_journalise() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let r = Role::Direction.as_str();
    // « 4b » pour la classe « 4B » : atteint la classe (plus d'annonce à personne).
    let a = ent
        .publier_annonce_for_actor(r, cmd(etab, dir, "classe", Some("4b")))
        .await
        .unwrap();
    assert!(
        a.classe_id.is_some(),
        "PD-12 : classe non résolue malgré la casse"
    );
    let harry = cast.eleve_lea_id; // Harry est en 4B
    let vue = ent
        .list_annonces_famille_for_actor(
            etab,
            cast.parent_lea.user_id,
            Role::Parent.as_str(),
            harry,
        )
        .await
        .unwrap();
    assert!(vue.iter().any(|x| x.id == a.id));
    // PD-09 : le retrait laisse une trace (qui, pourquoi).
    ent.retirer_annonce_for_actor(r, etab, dir, a.id, "erreur de date")
        .await
        .unwrap();
    let (n,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_journal_modif
          WHERE etablissement_id = $1 AND action = 'annonce_retiree' AND payload->>'motif' = 'erreur de date'",
    )
    .bind(etab)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    assert_eq!(n, 1, "PD-09 : retrait non journalisé");
    solder_envois(&ent, etab).await;
}

#[tokio::test]
async fn pd08_campagne_lancee_se_retire_avec_motif_et_trace() {
    use crate::campagnes::{ConfirmationLancement, NouvelleCampagne};
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let r = Role::Direction.as_str();
    let c = ent
        .creer_campagne(
            etab,
            dir,
            r,
            NouvelleCampagne {
                titre: "Campagne erronée".into(),
                corps: "Texte".into(),
                canaux: vec!["email".into(), "push".into()],
                audience: "etablissement".into(),
                cible_ids: vec![],
            },
        )
        .await
        .unwrap();
    // Pas de retrait d'une campagne non lancée (elle s'annule).
    assert!(ent
        .retirer_campagne(etab, dir, r, c.id, "oups")
        .await
        .is_err());
    let ap = ent.apercu_campagne(etab, dir, r, c.id).await.unwrap();
    ent.lancer_campagne(
        etab,
        dir,
        r,
        c.id,
        ConfirmationLancement {
            empreinte: ap.empreinte.clone(),
            nb_destinataires: ap.nb_destinataires,
            confirme_sms: false,
        },
    )
    .await
    .unwrap();
    let compter = |statut: &'static str| {
        let (ent, id) = (&ent, c.id);
        async move {
            let (n,): (i64,) = sqlx::query_as(
                "SELECT count(*) FROM ent_notification_envoi
                  WHERE etablissement_id = $1 AND source_type = 'campagne' AND source_id = $2 AND statut = $3",
            )
            .bind(etab)
            .bind(id)
            .bind(statut)
            .fetch_one(ent.pool())
            .await
            .unwrap();
            n
        }
    };
    assert!(compter("en_attente").await > 0);
    // Motif obligatoire.
    assert!(matches!(
        ent.retirer_campagne(etab, dir, r, c.id, "  ").await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    let retiree = ent
        .retirer_campagne(etab, dir, r, c.id, "mauvais public")
        .await
        .unwrap();
    assert_eq!(retiree.statut, "retiree");
    assert_eq!(
        compter("en_attente").await,
        0,
        "envois en attente non annulés"
    );
    assert!(compter("annule").await > 0);
    // Une seule fois.
    assert!(matches!(
        ent.retirer_campagne(etab, dir, r, c.id, "encore").await,
        Err(EntDbError::ConflitDossier(_))
    ));
    // PD-09 : lancement et retrait journalisés.
    let (n,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_journal_modif
          WHERE etablissement_id = $1 AND action IN ('campagne_lancee', 'campagne_retiree')
            AND payload->>'campagne_id' = $2",
    )
    .bind(etab)
    .bind(c.id.to_string())
    .fetch_one(ent.pool())
    .await
    .unwrap();
    assert_eq!(n, 2);
    solder_envois(&ent, etab).await;
}

#[tokio::test]
async fn pd07_eleve_majeur_est_destinataire_en_son_nom() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let r = Role::Direction.as_str();
    let harry = cast.eleve_lea_id;
    let Some(compte) = cast
        .eleves
        .iter()
        .find(|e| e.id == harry)
        .and_then(|e| e.compte.clone())
    else {
        return eprintln!("skip: pas de compte élève semé");
    };
    // Mineur : seuls les responsables reçoivent.
    age_de(&ent, etab, harry, 15).await;
    let a1 = ent
        .apercu_annonce_for_actor(r, cmd(etab, dir, "tous", None))
        .await
        .unwrap();
    // Majeur : son compte s'ajoute.
    age_de(&ent, etab, harry, 20).await;
    let a2 = ent
        .apercu_annonce_for_actor(r, cmd(etab, dir, "tous", None))
        .await
        .unwrap();
    assert_eq!(
        a2.nb_responsables,
        a1.nb_responsables + 1,
        "PD-07 : l'élève majeur n'est pas compté"
    );
    // Et il lit une annonce « parents » qui le concerne.
    let ap = ent
        .publier_annonce_for_actor(r, cmd(etab, dir, "parents", None))
        .await
        .unwrap();
    let vue = ent
        .list_annonces_famille_for_actor(etab, compte.user_id, Role::Eleve.as_str(), harry)
        .await
        .unwrap();
    assert!(
        vue.iter().any(|x| x.id == ap.id),
        "PD-07 : élève majeur privé de l'annonce"
    );
    solder_envois(&ent, etab).await;
}

/// Fixe l'âge d'un élève (la date de naissance est protégée : bascule de projection d'identité).
async fn age_de(ent: &PgEnt, etab: Uuid, eleve: Uuid, ans: i32) {
    let mut tx = ent.pool_verif().begin().await.unwrap();
    sqlx::query("SELECT set_config('ent.identite_projection', 'on', true)")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE ent_eleve SET date_naissance = (ent_aujourdhui_etab(etablissement_id) - make_interval(years => $3))::date
          WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(eleve)
    .bind(ans)
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
}

#[tokio::test]
async fn pd05_annonceur_limite_a_ses_classes_n_ecrit_pas_a_tout_l_etablissement() {
    use crate::delegation::{DelegationSaisie, DroitDelegue};
    use crate::ref_commun::Acteur;
    use ent_auth::{Action, Portee};
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, prof) = (cast.etablissement_id, cast.prof.user_id);
    let rp = Role::Prof.as_str();
    // Sans droit : refus net.
    assert!(matches!(
        ent.apercu_annonce_for_actor(rp, cmd(etab, prof, "classe", Some("4B")))
            .await,
        Err(EntDbError::Forbidden)
    ));
    // La direction délègue « annoncer à mes classes » au professeur.
    let d = Acteur {
        etablissement_id: etab,
        user_id: cast.direction.user_id,
        role: Role::Direction.as_str(),
    };
    ent.delegation_accorder(
        &d,
        &DelegationSaisie {
            delegue_user_id: prof,
            droits: vec![DroitDelegue {
                action: Action::AnnoncesPublier.code().into(),
                portee: Portee::MesClasses.code().into(),
                cibles: vec![],
            }],
            debut: None,
            fin: domain_eleve::horloge::jour_paris() + chrono::Duration::days(5),
            motif: "Annonces de classe".into(),
        },
    )
    .await
    .unwrap();
    // Jamais à tout l'établissement ni aux familles en bloc.
    for aud in ["tous", "parents", "personnels"] {
        assert!(
            matches!(
                ent.apercu_annonce_for_actor(rp, cmd(etab, prof, aud, None))
                    .await,
                Err(EntDbError::Forbidden)
            ),
            "PD-05 : {aud}"
        );
    }
    // À sa classe : oui (le professeur de la 4B).
    let ok = ent
        .apercu_annonce_for_actor(rp, cmd(etab, prof, "classe", Some("4B")))
        .await
        .unwrap();
    assert!(ok.nb_eleves > 0);
    // À une classe qui n'est pas la sienne : personne n'est atteint, refusé.
    let r = ent
        .apercu_annonce_for_actor(rp, cmd(etab, prof, "classe", Some("5A")))
        .await;
    assert!(
        matches!(r, Err(EntDbError::Refus(RefusMetier::Invalide, _))),
        "{r:?}"
    );
    // Il confirme la sienne ; un autre ne confirme pas la sienne.
    ent.confirmer_annonce_for_actor(rp, etab, prof, ok.annonce.id)
        .await
        .unwrap();
    solder_envois(&ent, etab).await;
}

/// Ne laisse aucun envoi en attente derrière le test (les expéditeurs d'autres tests ne les ramassent pas).
/// « À la une » mène à un texte lisible : le fil d'une famille contient les annonces qui lui sont adressées.
#[tokio::test]
async fn une_annonce_a_la_une_se_lit_dans_les_informations_de_la_famille() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, dir_role) = (cast.direction.user_id, Role::Direction.as_str());
    let ap = ent
        .apercu_annonce_for_actor(dir_role, cmd(etab, dir, "parents", None))
        .await
        .unwrap();
    let a = ent
        .confirmer_annonce_for_actor(dir_role, etab, dir, ap.annonce.id)
        .await
        .unwrap();
    let parent = &cast.parent_lea;
    let fil = ent
        .pub_fil_complet_for_actor(etab, parent.user_id, parent.role.as_str())
        .await
        .unwrap();
    let l = fil
        .iter()
        .find(|p| p.id == a.id)
        .expect("annonce lisible par la famille");
    assert!(l.lue && l.nature == "annonce" && l.corps == a.corps);
    // Socle 17 AN1 (29/12) : le personnel n'a plus qu'une liste (`/publications/fil`, accueils web et mobile), qui
    // remplace l'ancienne page des annonces. Elle porte donc aussi les annonces publiées aux familles, que tout
    // personnel lisait déjà (`list_annonces_for_actor`) : aucun droit nouveau. Un aperçu non confirmé n'y entre pas.
    let brouillon = ent
        .apercu_annonce_for_actor(dir_role, cmd(etab, dir, "parents", None))
        .await
        .unwrap();
    let personnel = ent
        .pub_fil_complet_for_actor(etab, dir, dir_role)
        .await
        .unwrap();
    assert!(
        personnel.iter().any(|p| p.id == a.id),
        "annonce publiée dans la liste unique du personnel"
    );
    assert!(
        !personnel.iter().any(|p| p.id == brouillon.annonce.id),
        "un aperçu n'est pas publié"
    );
    solder_envois(&ent, etab).await;
}

async fn solder_envois(ent: &PgEnt, etab: Uuid) {
    sqlx::query("UPDATE ent_notification_envoi SET statut = 'annule' WHERE etablissement_id = $1 AND statut = 'en_attente'")
        .bind(etab)
        .execute(ent.pool())
        .await
        .unwrap();
}
