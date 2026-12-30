//! Socle 8, lot N10 : urgence et crise (alerte, exercice, deux gestes, accusés, suites, fin d'alerte, correction).
//! Sans `ENT_DATABASE_URL`, les scénarios sont ignorés. Remise simulée : aucun envoi externe.

use crate::ntf::urgence_db::DemandeUrgence;
use crate::tests_notifications_n1::labo;
use uuid::Uuid;

fn demande(modele: &str, exercice: bool) -> DemandeUrgence {
    DemandeUrgence {
        modele: modele.to_string(),
        exercice,
        avec_familles: false,
        phrase: None,
        perimetre_type: None,
        perimetre_ref: None,
        suite_de: None,
    }
}

#[tokio::test]
async fn l6c1_exercice_deux_gestes_accuses_et_suivi() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let role = cast.direction.role.as_str();
    let (prof, prof_role) = (cast.prof.user_id, cast.prof.role.as_str());

    // Seule la direction (ou l'administration) déclenche et règle les modèles.
    assert!(ent
        .ntf_urgence_preparer_for_actor(etab, prof, prof_role, demande("confinement", true))
        .await
        .is_err());
    assert!(ent
        .ntf_urgence_modeles_for_actor(etab, cast.parent_lea.user_id, cast.parent_lea.role.as_str())
        .await
        .is_err());
    assert!(ent
        .ntf_urgence_regler_modele_for_actor(
            etab,
            prof,
            prof_role,
            "confinement",
            "Texte de modèle suffisamment long.",
            true
        )
        .await
        .is_err());

    // Modèles livrés : 6 se déclenchent seuls, les autres sont des suites.
    let modeles = ent
        .ntf_urgence_modeles_for_actor(etab, dir, role)
        .await
        .unwrap();
    assert_eq!(modeles.iter().filter(|m| m.declenchable).count(), 6);
    assert!(modeles
        .iter()
        .all(|m| !m.personnalise || m.revu_le.is_some()));

    // Phrase interdite et périmètre indisponible refusés dès le premier geste.
    let mut d = demande("confinement", true);
    d.phrase = Some("Un élève est blessé".into());
    assert!(ent
        .ntf_urgence_preparer_for_actor(etab, dir, role, d)
        .await
        .is_err());
    let mut d = demande("confinement", true);
    d.perimetre_type = Some("site".into());
    assert!(ent
        .ntf_urgence_preparer_for_actor(etab, dir, role, d)
        .await
        .is_err());
    // Une suite sans alerte d'origine, un point sans phrase : refusés.
    assert!(ent
        .ntf_urgence_preparer_for_actor(etab, dir, role, demande("fin_alerte", false))
        .await
        .is_err());

    // Premier geste : exercice, personnels seuls.
    let apercu = ent
        .ntf_urgence_preparer_for_actor(etab, dir, role, demande("confinement", true))
        .await
        .unwrap();
    assert!(apercu.exercice && apercu.texte.starts_with("EXERCICE — "));
    assert!(apercu.audience.personnels >= 1);
    assert_eq!(apercu.audience.familles, 0);

    // Le deuxième geste est réservé à son auteur et ne se rejoue pas.
    assert!(ent
        .ntf_urgence_declencher_for_actor(
            etab,
            cast.admin.user_id,
            cast.admin.role.as_str(),
            apercu.preparation_id
        )
        .await
        .is_err());
    let u = ent
        .ntf_urgence_declencher_for_actor(etab, dir, role, apercu.preparation_id)
        .await
        .unwrap();
    // Sans clé ni mot de passe, l'alerte est partie quand même ; le journal dit qu'elle est passée par le repli.
    ent.ntf_urgence_journaliser(etab, dir, role, &u, None).await;
    let c: Option<String> = sqlx::query_scalar(
        "SELECT payload->>'confirmation' FROM ent_journal_modif WHERE etablissement_id = $1 AND action = 'urgence_declenchee'",
    )
    .bind(etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(c.as_deref(), Some("repli"));
    assert!(u.exercice && u.statut == "en_cours" && u.audience.familles == 0);
    assert!(ent
        .ntf_urgence_declencher_for_actor(etab, dir, role, apercu.preparation_id)
        .await
        .is_err());

    // Le professeur voit l'exercice, accuse réception une fois ; une alerte inconnue répond « introuvable ».
    let mes = ent.ntf_urgence_mes_alertes(etab, prof).await.unwrap();
    let a = mes
        .iter()
        .find(|a| a.urgence_id == u.id)
        .expect("alerte reçue");
    assert!(a.exercice && a.accuse_le.is_none() && a.texte.starts_with("EXERCICE — "));
    assert_eq!(
        ent.ntf_urgence_accuser(etab, prof, u.id, "push")
            .await
            .unwrap(),
        Some(true)
    );
    assert_eq!(
        ent.ntf_urgence_accuser(etab, prof, u.id, "push")
            .await
            .unwrap(),
        Some(false)
    );
    assert_eq!(
        ent.ntf_urgence_accuser(etab, prof, Uuid::new_v4(), "push")
            .await
            .unwrap(),
        None
    );
    // Une famille n'a rien reçu d'un exercice des personnels.
    assert_eq!(
        ent.ntf_urgence_accuser(etab, cast.parent_lea.user_id, u.id, "inapp")
            .await
            .unwrap(),
        None
    );

    // Tableau de suivi : un accusé de plus, personne en retard de plus de deux minutes, pas de famille.
    let suivi = ent
        .ntf_urgence_suivi_for_actor(etab, dir, role, u.id)
        .await
        .unwrap()
        .unwrap();
    assert!(suivi.personnels.accuses >= 1 && suivi.personnels.total >= suivi.personnels.accuses);
    assert!(suivi.sans_accuse.is_empty());
    assert_eq!(suivi.familles.total, 0);
    assert!(ent
        .ntf_urgence_suivi_for_actor(etab, dir, role, Uuid::new_v4())
        .await
        .unwrap()
        .is_none());
    assert!(ent
        .ntf_urgence_suivi_for_actor(etab, prof, prof_role, u.id)
        .await
        .is_err());
}

#[tokio::test]
async fn l6c1_alerte_reelle_suites_fin_et_correction() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let role = cast.direction.role.as_str();

    // Alerte réelle : personnels puis familles (protections respectées, exclus comptés).
    let apercu = ent
        .ntf_urgence_preparer_for_actor(etab, dir, role, demande("evacuation", false))
        .await
        .unwrap();
    assert!(!apercu.exercice && apercu.texte.starts_with("ALERTE — "));
    assert!(apercu.texte.contains("Ne venez pas chercher vos enfants"));
    assert!(apercu.audience.personnels >= 1);
    assert!(
        apercu.audience.familles + apercu.audience.exclus + apercu.audience.non_joignables >= 1
    );
    let u = ent
        .ntf_urgence_declencher_for_actor(etab, dir, role, apercu.preparation_id)
        .await
        .unwrap();
    assert_eq!(u.audience, apercu.audience);

    // Chaque famille jointe figure dans le suivi ; un parent retenu voit l'alerte et peut accuser.
    let suivi = ent
        .ntf_urgence_suivi_for_actor(etab, dir, role, u.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(suivi.familles.total, u.audience.familles);
    assert_eq!(suivi.exclus, u.audience.exclus);
    for parent in [&cast.parent_lea, &cast.parent_tom] {
        let vue = ent
            .ntf_urgence_mes_alertes(etab, parent.user_id)
            .await
            .unwrap();
        if vue.iter().any(|a| a.urgence_id == u.id) {
            assert_eq!(
                ent.ntf_urgence_accuser(etab, parent.user_id, u.id, "inapp")
                    .await
                    .unwrap(),
                Some(true)
            );
        }
    }

    // Point de situation : une phrase est obligatoire ; même audience, jamais élargie.
    let mut point = demande("point_de_situation", false);
    point.suite_de = Some(u.id);
    assert!(ent
        .ntf_urgence_preparer_for_actor(etab, dir, role, point.clone())
        .await
        .is_err());
    point.phrase = Some("Les élèves sont rassemblés dans le gymnase.".into());
    let ap = ent
        .ntf_urgence_preparer_for_actor(etab, dir, role, point)
        .await
        .unwrap();
    assert_eq!(ap.audience.personnels, u.audience.personnels);
    assert_eq!(ap.audience.familles, u.audience.familles);
    let p = ent
        .ntf_urgence_declencher_for_actor(etab, dir, role, ap.preparation_id)
        .await
        .unwrap();
    assert_eq!(p.suite_de, Some(u.id));
    // Le point ne clôt pas l'alerte.
    let suivi = ent
        .ntf_urgence_suivi_for_actor(etab, dir, role, u.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(suivi.urgence.statut, "en_cours");
    assert_eq!(suivi.suites.len(), 1);

    // Fin d'alerte : l'alerte est levée, tracée, jamais supprimée ; plus de suite possible ensuite.
    let mut fin = demande("fin_alerte", false);
    fin.suite_de = Some(u.id);
    let ap = ent
        .ntf_urgence_preparer_for_actor(etab, dir, role, fin.clone())
        .await
        .unwrap();
    ent.ntf_urgence_declencher_for_actor(etab, dir, role, ap.preparation_id)
        .await
        .unwrap();
    let suivi = ent
        .ntf_urgence_suivi_for_actor(etab, dir, role, u.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(suivi.urgence.statut, "levee");
    assert!(suivi.urgence.clos_le.is_some());
    assert_eq!(suivi.suites.len(), 2);
    assert!(ent
        .ntf_urgence_preparer_for_actor(etab, dir, role, fin)
        .await
        .is_err());

    // Les suites suivent l'état de l'alerte d'origine et ne servent pas elles-mêmes d'origine.
    assert!(suivi.suites.iter().all(|s| s.statut == "levee"));
    let mut sur_suite = demande("fin_alerte", false);
    sur_suite.suite_de = Some(p.id);
    assert!(ent
        .ntf_urgence_preparer_for_actor(etab, dir, role, sur_suite)
        .await
        .is_err());
    // Deux jours plus tard, plus rien de cette alerte ne reste affiché, message de fin compris.
    sqlx::query("UPDATE ent_ntf_urgence SET declenche_le = declenche_le - interval '2 days' WHERE etablissement_id = $1 AND (id = $2 OR suite_de = $2)")
        .bind(etab)
        .bind(u.id)
        .execute(ent.pool())
        .await
        .unwrap();
    let vues = ent
        .ntf_urgence_mes_alertes(etab, cast.prof.user_id)
        .await
        .unwrap();
    assert!(vues
        .iter()
        .all(|a| a.urgence_id != u.id && suivi.suites.iter().all(|s| s.id != a.urgence_id)));

    // « Envoyée par erreur » : le correctif part tout de suite, l'alerte est annulée.
    let ap = ent
        .ntf_urgence_preparer_for_actor(etab, dir, role, demande("sortie_retardee", false))
        .await
        .unwrap();
    let v = ent
        .ntf_urgence_declencher_for_actor(etab, dir, role, ap.preparation_id)
        .await
        .unwrap();
    let mut erreur = demande("envoye_par_erreur", false);
    erreur.suite_de = Some(v.id);
    let ap = ent
        .ntf_urgence_preparer_for_actor(etab, dir, role, erreur)
        .await
        .unwrap();
    let c = ent
        .ntf_urgence_declencher_for_actor(etab, dir, role, ap.preparation_id)
        .await
        .unwrap();
    assert!(c.texte.starts_with("CORRECTION — "));
    let liste = ent
        .ntf_urgence_liste_for_actor(etab, dir, role)
        .await
        .unwrap();
    assert!(liste.iter().any(|a| a.id == v.id && a.statut == "annulee"));
    assert!(liste.iter().any(|a| a.id == u.id && a.statut == "levee"));

    // Modèle adapté par l'établissement : le texte validé à froid est celui qui part ; désactivé, il est refusé.
    let texte = "VIGILANCE — Intempéries. Restez chez vous, nous vous tiendrons informés. N'appelez pas l'établissement.";
    let m = ent
        .ntf_urgence_regler_modele_for_actor(etab, dir, role, "intemperies", texte, true)
        .await
        .unwrap();
    assert!(m.personnalise && !m.revision_due);
    let ap = ent
        .ntf_urgence_preparer_for_actor(etab, dir, role, demande("intemperies", true))
        .await
        .unwrap();
    assert!(ap.texte.contains("Restez chez vous"));
    // Le modèle change entre les deux gestes : c'est le texte de l'aperçu qui part.
    let autre = "VIGILANCE — Intempéries. Un autre texte, écrit entre les deux gestes.";
    ent.ntf_urgence_regler_modele_for_actor(etab, dir, role, "intemperies", autre, true)
        .await
        .unwrap();
    let envoyee = ent
        .ntf_urgence_declencher_for_actor(etab, dir, role, ap.preparation_id)
        .await
        .unwrap();
    assert_eq!(envoyee.texte, ap.texte);
    assert!(envoyee.remise_simulee);
    // Ni mention d'exercice dans un modèle, ni fin d'alerte désactivable.
    assert!(ent
        .ntf_urgence_regler_modele_for_actor(
            etab,
            dir,
            role,
            "confinement",
            "Ceci est un exercice de confinement.",
            true
        )
        .await
        .is_err());
    assert!(ent
        .ntf_urgence_regler_modele_for_actor(
            etab,
            dir,
            role,
            "fin_alerte",
            "L'alerte est levée, merci.",
            false
        )
        .await
        .is_err());
    ent.ntf_urgence_regler_modele_for_actor(etab, dir, role, "intemperies", texte, false)
        .await
        .unwrap();
    assert!(ent
        .ntf_urgence_preparer_for_actor(etab, dir, role, demande("intemperies", true))
        .await
        .is_err());
    ent.ntf_urgence_regler_modele_for_actor(etab, dir, role, "intemperies", texte, true)
        .await
        .unwrap();
}

/// Protections : un parent interdit et un agent dont l'accès est fermé ne reçoivent rien ; une interdiction posée pendant
/// l'alerte vaut pour les suites.
#[tokio::test]
async fn l6c1_personnes_exclues() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir, role) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.direction.role.as_str(),
    );
    let (prof, lea, tom) = (
        cast.prof.user_id,
        cast.parent_lea.user_id,
        cast.parent_tom.user_id,
    );
    let interdire = |compte: Uuid, oui: bool| {
        sqlx::query(
            "INSERT INTO ent_personne_reserve (id, etablissement_id, personne_id, ne_pas_solliciter)
             SELECT gen_random_uuid(), x.etablissement_id, x.personne_id, $3
               FROM (SELECT DISTINCT l.etablissement_id, l.personne_id FROM ent_eleve_lien l
              WHERE l.etablissement_id = $1 AND l.user_id = $2) x
             ON CONFLICT (etablissement_id, personne_id) DO UPDATE SET ne_pas_solliciter = EXCLUDED.ne_pas_solliciter",
        )
        .bind(etab)
        .bind(compte)
        .bind(oui)
    };
    let acces = |etat: &'static str| {
        sqlx::query(
            "UPDATE ent_membership SET etat = $3 WHERE etablissement_id = $1 AND user_id = $2",
        )
        .bind(etab)
        .bind(prof)
        .bind(etat)
    };
    let recue = |alertes: Vec<crate::ntf::urgence_db::MonAlerte>, id: Uuid| {
        alertes.iter().any(|a| a.urgence_id == id)
    };
    interdire(lea, true).execute(ent.pool()).await.unwrap();
    interdire(tom, false).execute(ent.pool()).await.unwrap();
    acces("ferme").execute(ent.pool()).await.unwrap();

    let ap = ent
        .ntf_urgence_preparer_for_actor(etab, dir, role, demande("confinement", false))
        .await
        .unwrap();
    assert!(ap.audience.exclus >= 1);
    let u = ent
        .ntf_urgence_declencher_for_actor(etab, dir, role, ap.preparation_id)
        .await
        .unwrap();
    assert!(
        !recue(ent.ntf_urgence_mes_alertes(etab, lea).await.unwrap(), u.id),
        "parent protégé"
    );
    assert!(
        !recue(ent.ntf_urgence_mes_alertes(etab, prof).await.unwrap(), u.id),
        "agent parti"
    );
    assert!(
        recue(ent.ntf_urgence_mes_alertes(etab, tom).await.unwrap(), u.id),
        "parent ordinaire"
    );
    assert_eq!(
        ent.ntf_urgence_accuser(etab, lea, u.id, "inapp")
            .await
            .unwrap(),
        None
    );

    // Mesure posée pendant l'alerte : la suite ne part plus vers cette personne, qui est comptée parmi les exclus.
    interdire(tom, true).execute(ent.pool()).await.unwrap();
    let mut fin = demande("fin_alerte", false);
    fin.suite_de = Some(u.id);
    let ap = ent
        .ntf_urgence_preparer_for_actor(etab, dir, role, fin)
        .await
        .unwrap();
    assert!(ap.audience.exclus >= 1);
    let f = ent
        .ntf_urgence_declencher_for_actor(etab, dir, role, ap.preparation_id)
        .await
        .unwrap();
    assert!(!recue(
        ent.ntf_urgence_mes_alertes(etab, tom).await.unwrap(),
        f.id
    ));

    acces("ouvert").execute(ent.pool()).await.unwrap();
    for c in [lea, tom] {
        interdire(c, false).execute(ent.pool()).await.unwrap();
    }
}
