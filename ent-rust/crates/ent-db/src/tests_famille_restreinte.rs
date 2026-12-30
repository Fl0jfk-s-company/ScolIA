//! Audit de sécurité du 2026-12-22 : garde unique « responsable interdit ou sans autorité », réinscription (02-01, 02-02,
//! 02-03) et santé par les sorties (03-02). Éprouvé contre PostgreSQL (feature `labo`). Sans `ENT_DATABASE_URL`, ignoré.

use super::tests_accords_fo1::{objet_propre, objet_publie, saisie, verdict};
use super::tests_formulaires_fo0::{classe_4b, etat_de, nouveau, objet_aleatoire, rep};
use super::tests_inscriptions::{campagne, labo};
use super::tests_voyages_v0a::{est_conflit_detail, est_refus, Cadre};
use crate::accords::Verdict;
use crate::dossier_personnes::InterdictionSaisie;
use crate::ntf::contrat::DroitRequis;
use crate::seed::{LaboCast, LaboEleve};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use crate::voyages::Commande;
use chrono::Duration;
use domain_eleve::UpsertAutorisationSortie;
use ent_auth::Role;
use uuid::Uuid;

/// Un élève de l'effectif du labo dont le responsable a tous les droits (l'indice évite que deux tests se croisent).
async fn eleve_et_parent(ent: &PgEnt, c: &LaboCast, rang: usize) -> LaboEleve {
    let e = c
        .eleves
        .iter()
        .rev()
        .filter(|e| e.id != c.eleve_lea_id && e.id != c.eleve_tom_id)
        .nth(rang)
        .unwrap()
        .clone();
    sqlx::query(
        "UPDATE ent_eleve_lien SET autorite_parentale = true, peut_voir_notes = true, peut_voir_vs = true,
                peut_justifier_absence = true, peut_autoriser_sorties = true
          WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3",
    )
    .bind(c.etablissement_id)
    .bind(e.id)
    .bind(e.parent.user_id)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    e
}

async fn personne_du_parent(ent: &PgEnt, c: &LaboCast, e: &LaboEleve) -> Uuid {
    sqlx::query_scalar("SELECT personne_id FROM ent_eleve_lien WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3")
        .bind(c.etablissement_id)
        .bind(e.id)
        .bind(e.parent.user_id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
}

async fn interdire(ent: &PgEnt, c: &LaboCast, e: &LaboEleve, objet: &str, fondement: &str) -> Uuid {
    let personne_id = Some(personne_du_parent(ent, c, e).await);
    ent.poser_interdiction_for_actor(
        c.etablissement_id,
        c.direction.user_id,
        "direction",
        e.id,
        &InterdictionSaisie {
            personne_id,
            objet: vec![objet.into()],
            fondement: fondement.into(),
            consigne: "Prévenir la direction".into(),
            ..Default::default()
        },
    )
    .await
    .unwrap()
}

async fn sans_autorite(ent: &PgEnt, c: &LaboCast, e: &LaboEleve) {
    sqlx::query("UPDATE ent_eleve_lien SET autorite_parentale = false WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3")
        .bind(c.etablissement_id)
        .bind(e.id)
        .bind(e.parent.user_id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
}

/// Ce qu'un responsable obtient dans son espace. L'ordre est celui des libellés rendus par `acces_ouverts`.
async fn acces_ouverts(ent: &PgEnt, c: &LaboCast, e: &LaboEleve) -> Vec<&'static str> {
    let (etab, u, r) = (c.etablissement_id, e.parent.user_id, "parent");
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let mut v = Vec::new();
    if ent
        .mes_enfants_for_parent(etab, u, r)
        .await
        .unwrap()
        .iter()
        .any(|x| x.eleve.id == e.id)
    {
        v.push("enfant");
    }
    if ent
        .get_eleve_for_actor(etab, u, r, e.id)
        .await
        .unwrap()
        .is_some()
    {
        v.push("fiche");
    }
    if ent.actor_can_read_notes(etab, u, r, e.id).await.unwrap() {
        v.push("notes");
    }
    if ent.actor_can_read_absences(etab, u, r, e.id).await.unwrap() {
        v.push("absences");
    }
    if ent
        .list_edt_eleve_jour_for_actor(etab, r, u, e.id, jour)
        .await
        .is_ok()
    {
        v.push("emploi du temps");
    }
    if ent
        .get_recap_internat_for_actor(etab, u, r, e.id, jour)
        .await
        .is_ok()
    {
        v.push("internat");
    }
    let sortie = UpsertAutorisationSortie {
        etablissement_id: etab,
        eleve_id: e.id,
        matin: false,
        midi: true,
        soir: true,
        interdit_etablissement: false,
        actor_user_id: u,
    };
    if !matches!(
        ent.upsert_autorisation_sortie_for_actor(r, sortie).await,
        Err(EntDbError::Forbidden)
    ) {
        v.push("autorisation de sortie");
    }
    let acteur = crate::ref_commun::Acteur {
        etablissement_id: etab,
        user_id: u,
        role: r,
    };
    if ent
        .cdt_agenda(&acteur, Some(e.id), jour, jour + Duration::days(7))
        .await
        .is_ok()
    {
        v.push("cahier de textes");
    }
    if ent
        .accords_mes_accords(etab, u)
        .await
        .unwrap()
        .iter()
        .any(|s| s.eleve_id == Some(e.id))
    {
        v.push("accords");
    }
    if ent
        .parent_titulaire_eleve_mineur(etab, u, e.id)
        .await
        .unwrap()
    {
        v.push("aménagements");
    }
    let traces = ent
        .acces_consultations_a(etab, u, r, chrono::Utc::now())
        .await;
    if traces.is_ok_and(|t| t.dossiers.iter().any(|d| d.sujet_id == e.id)) {
        v.push("consultations du dossier");
    }
    if ent.parent_peut_lire_stages(etab, u, e.id).await.unwrap() {
        v.push("stages");
    }
    if ent
        .foyers
        .comptes_famille_a_prevenir(etab, e.id, None)
        .await
        .unwrap()
        .contains(&u)
    {
        v.push("notifications");
    }
    let personne = personne_du_parent(ent, c, e).await;
    let mut conn = ent.pool_verif().acquire().await.unwrap();
    if crate::documents_coffre::liens_autorite(&mut conn, etab, &[personne], jour)
        .await
        .unwrap()
        .contains(&(personne, e.id))
    {
        v.push("documents");
    }
    if crate::documents_signature_repo::titulaire_en_droit(
        &mut conn,
        etab,
        personne,
        e.id,
        jour,
        "scolarite.essai",
    )
    .await
    .unwrap()
    {
        v.push("signature");
    }
    v
}

const TOUT: [&str; 15] = [
    "enfant",
    "fiche",
    "notes",
    "absences",
    "emploi du temps",
    "internat",
    "autorisation de sortie",
    "cahier de textes",
    "accords",
    "aménagements",
    "consultations du dossier",
    "stages",
    "notifications",
    "documents",
    "signature",
];

/// 04-01, 04-06, 11-02, 12-03, 13-01 : quel que soit l'objet de l'interdiction, le parent visé n'est ni acteur ni lecteur ;
/// la levée rend l'accès, une interdiction échue ou à venir ne compte pas.
#[tokio::test]
async fn parent_interdit_ni_acteur_ni_lecteur() {
    let Some((ent, c)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = c.etablissement_id;
    let e = eleve_et_parent(&ent, &c, 0).await;
    let objet = objet_propre(
        &objet_aleatoire(),
        "consentement",
        "tous",
        Some("signer_documents"),
        &["fil_classe"],
    );
    objet_publie(&ent, etab, c.direction.user_id, objet).await;
    assert_eq!(
        acces_ouverts(&ent, &c, &e).await,
        TOUT,
        "témoin : sans interdiction, tout est ouvert"
    );
    for objet in ["remise", "visite", "contact_eleve", "communication"] {
        let id = interdire(&ent, &c, &e, objet, "decision_justice").await;
        assert_eq!(
            acces_ouverts(&ent, &c, &e).await,
            Vec::<&str>::new(),
            "interdiction {objet}"
        );
        sqlx::query("UPDATE ent_eleve_interdiction SET du = ent_aujourdhui_etab($1) + 5 WHERE id = $2 AND etablissement_id = $1")
            .bind(etab)
            .bind(id)
            .execute(ent.pool_verif())
            .await
            .unwrap();
        assert_eq!(
            acces_ouverts(&ent, &c, &e).await,
            TOUT,
            "interdiction {objet} à venir"
        );
        sqlx::query(
            "UPDATE ent_eleve_interdiction SET du = ent_aujourdhui_etab($1) - 9, au = ent_aujourdhui_etab($1) - 1
              WHERE id = $2 AND etablissement_id = $1",
        )
        .bind(etab)
        .bind(id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
        assert_eq!(
            acces_ouverts(&ent, &c, &e).await,
            TOUT,
            "interdiction {objet} échue"
        );
    }
}

/// Une interdiction pour un enfant ne ferme que cet enfant : l'emploi du temps de la fratrie reste lisible.
#[tokio::test]
async fn agenda_de_la_fratrie_ouvert() {
    let Some((ent, c)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = c.etablissement_id;
    let (a, b) = (
        eleve_et_parent(&ent, &c, 5).await,
        eleve_et_parent(&ent, &c, 6).await,
    );
    let parent = super::tests_voyages_v0a::compte(&ent, etab, "parent").await;
    for e in [&a, &b] {
        lier(&ent, etab, e.id, parent).await;
    }
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let agenda = || {
        ent.agenda_vue(
            etab,
            parent,
            "parent",
            jour,
            jour + Duration::days(6),
            &[],
            None,
        )
    };
    agenda().await.expect("témoin");
    sqlx::query(
        "INSERT INTO ent_eleve_interdiction (id, etablissement_id, eleve_id, personne_id, objet, fondement, consigne, du, decide_par)
         SELECT gen_random_uuid(), $1, $2, personne_id, ARRAY['remise'], 'decision_justice', 'Prévenir', ent_aujourdhui_etab($1), $4
           FROM ent_eleve_lien WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3",
    )
    .bind(etab)
    .bind(a.id)
    .bind(parent)
    .bind(c.direction.user_id)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    agenda().await.expect("l'autre enfant reste lisible");
}

async fn lier(ent: &PgEnt, etab: Uuid, eleve: Uuid, user: Uuid) -> Uuid {
    ent.link_parent(crate::foyer_repo::CreateLien {
        etablissement_id: etab,
        eleve_id: eleve,
        user_id: user,
        foyer_id: None,
        lien: "mere".into(),
        peut_voir_notes: true,
        peut_voir_vs: true,
        peut_justifier_absence: true,
        peut_autoriser_sorties: true,
        est_payeur: false,
        part_paiement: None,
    })
    .await
    .unwrap();
    sqlx::query_scalar(
        "UPDATE ent_eleve_lien SET autorite_parentale = true WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3
         RETURNING id",
    )
    .bind(etab)
    .bind(eleve)
    .bind(user)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap()
}

/// Interdiction posée sur un simple nom, puis rattachement de la mère : l'accès attend la décision de la direction, qui
/// voit le lien dans sa file quel que soit l'objet, et le rouvre.
#[tokio::test]
async fn lien_cree_apres_une_interdiction_par_nom_est_a_verifier() {
    let Some((ent, c)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let (etab, dir) = (c.etablissement_id, c.direction.user_id);
    let e = eleve_et_parent(&ent, &c, 7).await;
    let interdiction = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_eleve_interdiction (id, etablissement_id, eleve_id, personne_libelle, objet, fondement, consigne, du, decide_par)
         VALUES ($1, $2, $3, 'Oncle Bob', ARRAY['remise'], 'decision_justice', 'Ne pas remettre', ent_aujourdhui_etab($2), $4)",
    )
    .bind(interdiction)
    .bind(etab)
    .bind(e.id)
    .bind(dir)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let mere = super::tests_voyages_v0a::compte(&ent, etab, "parent").await;
    let lien = lier(&ent, etab, e.id, mere).await;
    let ouvert = || ent.lien_parent_eleve(etab, mere, e.id);
    assert!(
        ouvert().await.unwrap().is_none(),
        "fermé en attendant la décision"
    );
    assert_eq!(
        sante_suivi_avis(&ent, etab, mere, e.id).await,
        [false; 3],
        "santé, suivi psychologique, avis de santé"
    );
    let debut = |jours: i32| {
        sqlx::query("UPDATE ent_eleve_interdiction SET du = ent_aujourdhui_etab($1) + $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(interdiction)
            .bind(jours)
            .execute(ent.pool_verif())
    };
    debut(5).await.unwrap();
    let file = ent
        .liens_a_verifier_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    assert!(
        file.iter().any(|l| l.lien_id == lien),
        "visible dès la pose, avant le premier jour"
    );
    debut(0).await.unwrap();
    let file = ent
        .liens_a_verifier_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    assert!(
        file.iter()
            .any(|l| l.lien_id == lien && l.interdiction_id == interdiction),
        "la direction voit le lien à vérifier"
    );
    ent.verifier_lien_for_actor(
        etab,
        dir,
        "direction",
        lien,
        interdiction,
        true,
        Some("C'est la mère"),
    )
    .await
    .unwrap();
    assert!(ouvert().await.unwrap().is_some(), "accès rendu");
    assert_eq!(
        sante_suivi_avis(&ent, etab, mere, e.id).await,
        [true; 3],
        "accès rendu"
    );
}

/// Interdiction de communication sur un simple nom alors que le responsable qui le porte est déjà rattaché et paie :
/// la facture ne part pas, la direction voit le lien à vérifier et peut le rouvrir. Un autre prénom ne bloque rien.
#[tokio::test]
async fn interdiction_par_nom_coupe_les_factures_du_payeur_deja_rattache() {
    let Some((ent, c)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let (etab, dir) = (c.etablissement_id, c.direction.user_id);
    let e = eleve_et_parent(&ent, &c, 3).await;
    let personne = personne_du_parent(&ent, &c, &e).await;
    sqlx::query("UPDATE ent_personne SET nom = 'Lefèvre', prenom = 'Jean-Paul' WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(personne)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let (lien, foyer): (Uuid, Uuid) = sqlx::query_as(
        "UPDATE ent_eleve_lien SET est_payeur = true WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3
         RETURNING id, foyer_id",
    )
    .bind(etab)
    .bind(e.id)
    .bind(e.parent.user_id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let foyers = crate::foyer_repo::PgFoyerRepo::new(ent.pool_verif().clone());
    let envois = || async { foyers.emails_payeurs_foyer(etab, foyer).await.unwrap() };
    let avant = envois().await;
    assert!(!avant.is_empty(), "le payeur reçoit ses factures");
    let poser = |libelle: &'static str| {
        let (pool, id) = (ent.pool_verif(), Uuid::new_v4());
        async move {
            sqlx::query(
                "INSERT INTO ent_eleve_interdiction (id, etablissement_id, eleve_id, personne_libelle, objet, fondement, consigne, du, decide_par)
                 VALUES ($1, $2, $3, $4, ARRAY['communication'], 'decision_justice', 'Ne rien envoyer', ent_aujourdhui_etab($2), $5)",
            )
            .bind(id)
            .bind(etab)
            .bind(e.id)
            .bind(libelle)
            .bind(dir)
            .execute(pool)
            .await
            .unwrap();
            id
        }
    };
    poser("Marie Lefevre").await;
    assert_eq!(
        envois().await,
        avant,
        "un autre prénom ne désigne pas ce responsable"
    );
    let interdiction = poser("M. Jean-Paul LEFEVRE").await;
    assert!(
        envois().await.len() < avant.len(),
        "facture bloquée en cas de doute"
    );
    assert!(foyers
        .lien_communicant(etab, e.parent.user_id, e.id)
        .await
        .unwrap()
        .is_none());
    let file = ent
        .liens_a_verifier_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    assert!(
        file.iter()
            .any(|l| l.lien_id == lien && l.interdiction_id == interdiction),
        "signalé à la direction"
    );
    ent.verifier_lien_for_actor(
        etab,
        dir,
        "direction",
        lien,
        interdiction,
        true,
        Some("Homonyme vérifié"),
    )
    .await
    .unwrap();
    assert_eq!(envois().await, avant, "rouvert après décision");
}

/// Les façons d'écrire un nom sans fiche : en cas de doute, la personne est désignée ; l'autre parent du même nom ne l'est pas.
#[tokio::test]
async fn libelle_d_interdiction_designe_la_personne() {
    let Some((ent, c)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = c.etablissement_id;
    let mut ids = Vec::new();
    for (civilite, prenom, nom) in [
        (Some("m"), "Jean", "de la Tour"),
        (Some("mme"), "Marie", "Dupont"),
        (None, "Paul Henri", "Dupont-Martin"),
        (None, "Anh", "Le"),
    ] {
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_personne (id, etablissement_id, civilite, nom, prenom, source) VALUES ($1,$2,$3,$4,$5,'saisie')")
            .bind(id)
            .bind(etab)
            .bind(civilite)
            .bind(nom)
            .bind(prenom)
            .execute(ent.pool_verif())
            .await
            .unwrap();
        ids.push(id);
    }
    for (libelle, rang, attendu) in [
        ("M. Jean de La Tour (père)", 0, true),
        ("de la Tour, père biologique", 0, true),
        ("Mme de la Tour", 0, false),
        ("M. Dupont", 1, false),
        ("Dupont", 1, true),
        ("Paul Dupont, né le 12/03/1980", 2, true),
        ("P. Dupont", 2, true),
        ("Marie Dupont", 2, false),
        ("M. Lê", 3, true),
        ("le père", 3, false),
        ("", 0, false),
    ] {
        let vu: bool = sqlx::query_scalar("SELECT ent_libelle_designe($1, $2, $3)")
            .bind(libelle)
            .bind(etab)
            .bind(ids[rang])
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
        assert_eq!(vu, attendu, "« {libelle} » et la personne {rang}");
    }
}

async fn sante_suivi_avis(ent: &PgEnt, etab: Uuid, user: Uuid, eleve: Uuid) -> [bool; 3] {
    let mut conn = ent.pool_verif().acquire().await.unwrap();
    let (sante, suivi): (bool, bool) = sqlx::query_as(
        "SELECT ent_san_famille_autorisee($1, $2, $3), ent_sui_famille_autorisee($1, $2, $3)",
    )
    .bind(etab)
    .bind(user)
    .bind(eleve)
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    let avis = exclusion_avis(ent, etab, user, eleve, DroitRequis::Sante)
        .await
        .is_none();
    [sante, suivi, avis]
}

/// Pourquoi cette personne ne reçoit pas un avis (`None` : elle le reçoit).
async fn exclusion_avis(
    ent: &PgEnt,
    etab: Uuid,
    user: Uuid,
    eleve: Uuid,
    droit: DroitRequis,
) -> Option<&'static str> {
    let mut conn = ent.pool_verif().acquire().await.unwrap();
    crate::ntf::destinataires::personnes_de_l_eleve(
        &mut conn,
        etab,
        eleve,
        droit,
        chrono::Utc::now(),
    )
    .await
    .unwrap()
    .into_iter()
    .find(|r| r.ligne.compte_id == Some(user))
    .expect("personne liée")
    .exclusion
}

/// Règle « tous » : le parent interdit compte toujours. Il retire l'accord donné avant l'interdiction et refuse, il ne
/// donne plus d'accord ; son refus l'emporte.
#[tokio::test]
async fn parent_interdit_retire_ou_refuse_un_accord() {
    let Some((ent, c)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let (etab, dir) = (c.etablissement_id, c.direction.user_id);
    let e = eleve_et_parent(&ent, &c, 1).await;
    let u = e.parent.user_id;
    let (donne, jamais) = (objet_aleatoire(), objet_aleatoire());
    for code in [&donne, &jamais] {
        objet_publie(
            &ent,
            etab,
            dir,
            objet_propre(code, "consentement", "tous", None, &["photo"]),
        )
        .await;
    }
    ent.accords_decider(etab, u, saisie(&donne, e.id, &["photo"], true))
        .await
        .unwrap();
    assert_eq!(
        verdict(&ent, etab, &donne, "photo", e.id).await,
        Verdict::Autorise,
        "témoin"
    );
    interdire(&ent, &c, &e, "remise", "decision_justice").await;
    let miens = || async {
        let l = ent.accords_mes_accords(etab, u).await.unwrap();
        l.into_iter()
            .filter(|s| s.eleve_id == Some(e.id))
            .flat_map(|s| s.accords)
            .map(|a| a.objet_code)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        miens().await,
        std::slice::from_ref(&donne),
        "seul l'accord donné reste visible, pour être retiré"
    );
    assert!(
        ent.accords_decider(etab, u, saisie(&jamais, e.id, &["photo"], true))
            .await
            .is_err(),
        "plus d'accord nouveau"
    );
    ent.accords_retirer(etab, u, &donne, Some(e.id), None)
        .await
        .expect("retrait");
    assert_eq!(
        verdict(&ent, etab, &donne, "photo", e.id).await,
        Verdict::Refuse
    );
    assert!(miens().await.is_empty());
    assert!(
        ent.accords_decider(etab, u, saisie(&donne, e.id, &["photo"], true))
            .await
            .is_err(),
        "le retrait est définitif"
    );
    ent.accords_decider(etab, u, saisie(&jamais, e.id, &["photo"], false))
        .await
        .expect("refus");
    assert_eq!(
        verdict(&ent, etab, &jamais, "photo", e.id).await,
        Verdict::Refuse
    );
}

/// La même règle dans les formulaires de consentement.
#[tokio::test]
async fn parent_interdit_retire_un_consentement_de_formulaire() {
    let Some((ent, c)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let (etab, dir) = (c.etablissement_id, c.direction.user_id);
    let classe = classe_4b(&ent, etab).await;
    let eleve = c.eleve_lea_id;
    let (parent, second) = (
        super::tests_voyages_v0a::compte(&ent, etab, "parent").await,
        super::tests_voyages_v0a::compte(&ent, etab, "parent").await,
    );
    for p in [parent, second] {
        lier(&ent, etab, eleve, p).await;
    }
    let mut publies = Vec::new();
    for _ in 0..2 {
        let objet = objet_aleatoire();
        let f = ent
            .creer_formulaire(
                etab,
                dir,
                "direction",
                nouveau("consentement", &objet, classe, "Texte"),
            )
            .await
            .unwrap();
        ent.publier_formulaire(etab, dir, "direction", f.id)
            .await
            .unwrap();
        publies.push((f.id, objet));
    }
    let ((donne, objet), (jamais, _)) = (publies[0].clone(), publies[1].clone());
    ent.repondre_formulaire(etab, parent, donne, rep(eleve, "accepte"))
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_eleve_interdiction (id, etablissement_id, eleve_id, personne_id, objet, fondement, consigne, du, decide_par)
         SELECT gen_random_uuid(), $1, $2, personne_id, ARRAY['remise'], 'decision_justice', 'Prévenir', ent_aujourdhui_etab($1), $4
           FROM ent_eleve_lien WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3",
    )
    .bind(etab)
    .bind(eleve)
    .bind(parent)
    .bind(dir)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let vus = || async {
        let l = ent.formulaires_famille(etab, parent).await.unwrap();
        l.into_iter()
            .map(|f| (f.formulaire_id, f.a_repondre))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        vus().await,
        [(donne, false)],
        "seul le consentement donné reste visible"
    );
    assert!(ent
        .repondre_formulaire(etab, parent, jamais, rep(eleve, "accepte"))
        .await
        .is_err());
    ent.repondre_formulaire(etab, parent, donne, rep(eleve, "retire"))
        .await
        .expect("retrait");
    assert_ne!(etat_de(&ent, &c, &objet, classe, eleve).await, "accepte");
    assert!(vus().await.is_empty());
    ent.repondre_formulaire(etab, parent, jamais, rep(eleve, "refuse"))
        .await
        .expect("refus");
}

/// Une interdiction ferme aussi la messagerie ; la direction la rouvre, sauf interdiction de communication ou ordonnance de
/// protection. Liste des fils, choix de l'enfant, avis.
#[tokio::test]
async fn messagerie_du_parent_interdit() {
    let Some((ent, c)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = c.etablissement_id;
    let e = eleve_et_parent(&ent, &c, 2).await;
    let u = e.parent.user_id;
    let fil = ent
        .ouvrir_fil_for_actor(
            "parent",
            domain_eleve::OuvrirFil {
                etablissement_id: etab,
                eleve_id: e.id,
                sujet: "Rendez-vous".into(),
                premier_message: "Bonjour".into(),
                actor_user_id: u,
            },
        )
        .await
        .unwrap()
        .0
        .id;
    let lien = lien_du_parent(&ent, &c, &e).await;
    let id = interdire(&ent, &c, &e, "remise", "decision_justice").await;
    for (etape, ouvert) in [
        ("interdit", false),
        ("rouvert", true),
        ("ordonnance", false),
        ("communication", false),
    ] {
        let maj = match etape {
            "rouvert" => {
                let b = ent_types::dossier_droits_parents::ReglerRubriquesBody {
                    rubriques: vec![ent_types::dossier_droits_parents::ReglageRubrique {
                        code: "messagerie".into(),
                        ouverte: true,
                    }],
                    motif: "Échanges avec l'équipe".into(),
                };
                ent.regler_rubriques_lien_for_actor(
                    etab,
                    c.direction.user_id,
                    "direction",
                    lien,
                    &b,
                )
                .await
                .unwrap();
                None
            }
            "ordonnance" => Some("fondement = 'ordonnance_protection'"),
            "communication" => {
                Some("fondement = 'decision_justice', objet = ARRAY['communication']")
            }
            _ => None,
        };
        if let Some(maj) = maj {
            sqlx::query(&format!(
                "UPDATE ent_eleve_interdiction SET {maj} WHERE etablissement_id = $1 AND id = $2"
            ))
            .bind(etab)
            .bind(id)
            .execute(ent.pool_verif())
            .await
            .unwrap();
        }
        for filtre in [None, Some(e.id)] {
            let fils = ent
                .list_fils_for_actor(etab, u, "parent", filtre, false, None)
                .await
                .unwrap_or_default();
            assert_eq!(
                fils.iter().any(|f| f.id == fil),
                ouvert,
                "{etape} {filtre:?}"
            );
        }
        let enfants = ent
            .mes_enfants_pour(etab, u, "parent", crate::UsageEnfants::Messagerie)
            .await
            .unwrap();
        assert_eq!(
            enfants.iter().any(|x| x.eleve.id == e.id),
            ouvert,
            "{etape}"
        );
        assert_eq!(
            exclusion_avis(&ent, etab, u, e.id, DroitRequis::Messagerie)
                .await
                .is_none(),
            ouvert,
            "{etape}"
        );
        assert_eq!(
            exclusion_avis(&ent, etab, u, e.id, DroitRequis::Lien).await,
            Some("interdiction"),
            "{etape}"
        );
    }
}

/// La convocation disciplinaire se signe encore sous interdiction de remise ; un autre document, non.
#[tokio::test]
async fn signature_de_la_convocation_disciplinaire() {
    let Some((ent, c)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = c.etablissement_id;
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let e = eleve_et_parent(&ent, &c, 3).await;
    let personne = personne_du_parent(&ent, &c, &e).await;
    let id = interdire(&ent, &c, &e, "remise", "decision_justice").await;
    let mut conn = ent.pool_verif().acquire().await.unwrap();
    for (nature, sous_remise) in [("discipline.convocation", true), ("scolarite.essai", false)] {
        let vue = crate::documents_natures::vue_titulaires(nature, None);
        let titulaires =
            crate::documents_natures::titulaires_destinataires(&mut conn, etab, e.id, jour, vue)
                .await
                .unwrap();
        assert_eq!(
            titulaires.iter().any(|t| t.personne_id == Some(personne)),
            sous_remise,
            "{nature}"
        );
        let droit = crate::documents_signature_repo::titulaire_en_droit(
            &mut conn, etab, personne, e.id, jour, nature,
        )
        .await
        .unwrap();
        assert_eq!(droit, sous_remise, "{nature}");
    }
    sqlx::query("UPDATE ent_eleve_interdiction SET objet = ARRAY['communication'] WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(id)
        .execute(&mut *conn)
        .await
        .unwrap();
    let droit = crate::documents_signature_repo::titulaire_en_droit(
        &mut conn,
        etab,
        personne,
        e.id,
        jour,
        "discipline.convocation",
    );
    assert!(!droit.await.unwrap(), "communication interdite");
}

/// Discipline : le représentant légal reste partie à la procédure sous une interdiction de remise ; plus rien sous
/// interdiction de communication ou ordonnance de protection.
#[tokio::test]
async fn droits_de_la_defense() {
    let Some((ent, c)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = c.etablissement_id;
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let e = eleve_et_parent(&ent, &c, 4).await;
    for (objet, fondement, convoque) in [
        ("remise", "decision_justice", true),
        ("communication", "decision_justice", false),
        ("contact_eleve", "ordonnance_protection", false),
    ] {
        let id = interdire(&ent, &c, &e, objet, fondement).await;
        let mut conn = ent.pool_verif().acquire().await.unwrap();
        let dus = crate::discipline_d3::destinataires_dus(&mut conn, etab, e.id, jour)
            .await
            .unwrap();
        assert_eq!(
            dus.iter().any(|(_, u, _)| *u == Some(e.parent.user_id)),
            convoque,
            "{objet} / {fondement}"
        );
        sqlx::query("UPDATE ent_eleve_interdiction SET levee_le = now(), levee_par = decide_par, levee_motif = 'essai' WHERE id = $1 AND etablissement_id = $2")
            .bind(id)
            .bind(etab)
            .execute(ent.pool_verif())
            .await
            .unwrap();
    }
}

/// L'argent n'est pas concerné : un payeur interdit garde ses factures (`foyer_ids_parent`).
#[tokio::test]
async fn parent_interdit_garde_ses_factures() {
    let Some((ent, c)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let e = eleve_et_parent(&ent, &c, 1).await;
    let avant = ent
        .foyer_ids_parent(c.etablissement_id, e.parent.user_id)
        .await
        .unwrap();
    interdire(&ent, &c, &e, "contact_eleve", "ordonnance_protection").await;
    assert_eq!(
        ent.foyer_ids_parent(c.etablissement_id, e.parent.user_id)
            .await
            .unwrap(),
        avant
    );
}

/// 11-02, 12-02 : sans autorité parentale, on ne sait pas où dort l'enfant et on ne signe pas ses examens ; ce que la
/// direction a ouvert sur le lien (notes, vie scolaire) reste lisible.
#[tokio::test]
async fn parent_sans_autorite() {
    let Some((ent, c)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let e = eleve_et_parent(&ent, &c, 2).await;
    let mut conn = ent.pool_verif().acquire().await.unwrap();
    let examen = crate::examens_ex12::lien_avec_eleve(
        &mut conn,
        c.etablissement_id,
        e.parent.user_id,
        "parent",
        e.id,
    )
    .await;
    assert!(examen.is_ok(), "témoin : le titulaire signe");
    sans_autorite(&ent, &c, &e).await;
    let v = acces_ouverts(&ent, &c, &e).await;
    assert!(!v.contains(&"internat"), "{v:?}");
    assert!(v.contains(&"notes") && v.contains(&"absences"), "{v:?}");
    let examen = crate::examens_ex12::lien_avec_eleve(
        &mut conn,
        c.etablissement_id,
        e.parent.user_id,
        "parent",
        e.id,
    )
    .await;
    assert!(
        examen.is_err(),
        "sans autorité parentale, ni confirmation d'examen ni accord"
    );
}

/// Second titulaire pour un élève du labo : compte, fiche (avec adresse), lien.
async fn second_titulaire(ent: &PgEnt, c: &LaboCast, e: &LaboEleve) -> (Uuid, Uuid) {
    let etab = c.etablissement_id;
    let user = super::tests_voyages_v0a::compte(ent, etab, "parent").await;
    ent.link_parent(crate::foyer_repo::CreateLien {
        etablissement_id: etab,
        eleve_id: e.id,
        user_id: user,
        foyer_id: None,
        lien: "mere".into(),
        peut_voir_notes: true,
        peut_voir_vs: true,
        peut_justifier_absence: true,
        peut_autoriser_sorties: true,
        est_payeur: false,
        part_paiement: None,
    })
    .await
    .unwrap();
    let personne: Uuid = sqlx::query_scalar(
        "UPDATE ent_eleve_lien SET autorite_parentale = true WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3
         RETURNING personne_id",
    )
    .bind(etab)
    .bind(e.id)
    .bind(user)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    (user, personne)
}

/// 02-01, 02-02 : chaque parent retrouve ses coordonnées dans le dossier de réinscription, jamais celles de l'autre ;
/// l'adresse n'est pas recopiée ; sans autorité ou interdit, il ne confirme rien et n'annonce aucun départ.
#[tokio::test]
async fn reinscription_sans_les_coordonnees_de_l_autre_parent() {
    let Some((ent, c)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let (etab, d, r) = (c.etablissement_id, c.direction.user_id, "direction");
    let e = eleve_et_parent(&ent, &c, 3).await;
    let pere = personne_du_parent(&ent, &c, &e).await;
    let (mere_user, mere) = second_titulaire(&ent, &c, &e).await;
    for (p, nom) in [(pere, "Perelle"), (mere, "Merelle")] {
        sqlx::query("UPDATE ent_personne SET nom = $3, adresse = $4, telephone = $5, email = $6 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(p)
            .bind(nom)
            .bind(format!("1 rue {nom}"))
            .bind(format!("06{:08}", p.as_u128() % 100_000_000))
            .bind(format!("{nom}-{p}@exemple.test"))
            .execute(ent.pool_verif())
            .await
            .unwrap();
    }
    let camp = ent
        .creer_campagne_for_actor(etab, d, r, &campagne("reinscription", None))
        .await
        .unwrap();
    ent.ouvrir_campagne_for_actor(etab, d, r, camp.id)
        .await
        .unwrap();
    let copies: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_inscription_responsable WHERE etablissement_id = $1 AND personne_id = ANY($2) AND adresse IS NOT NULL",
    )
    .bind(etab)
    .bind([pere, mere])
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(copies, 0, "l'adresse n'est pas recopiée dans le dossier");

    let mut dossier = None;
    for (user, moi, autre) in [
        (e.parent.user_id, "Perelle", "Merelle"),
        (mere_user, "Merelle", "Perelle"),
    ] {
        let l = ent
            .reinscriptions_famille(etab, user, "parent")
            .await
            .unwrap();
        let dos = l
            .iter()
            .find(|x| x.eleve_id == Some(e.id))
            .expect("dossier de l'enfant");
        dossier = Some(dos.id);
        let f = |nom: &str| {
            &dos.responsables
                .iter()
                .find(|x| x.formulaire.nom == nom)
                .expect("responsable")
                .formulaire
        };
        assert_eq!(
            f(moi).adresse.as_deref(),
            Some(format!("1 rue {moi}").as_str()),
            "ses propres coordonnées"
        );
        assert!(f(moi).email.is_some() && f(moi).telephone.is_some());
        let a = f(autre);
        assert_eq!(
            (&a.adresse, &a.telephone, &a.email),
            (&None, &None, &None),
            "rien de l'autre parent"
        );
        let brut = serde_json::to_string(&dos.responsables).unwrap();
        assert!(!brut.contains(&format!("1 rue {autre}")), "{brut}");
    }
    let dossier = dossier.unwrap();
    // Le personnel garde les deux adresses, lues sur les fiches.
    let s = ent.dossier_for_actor(etab, d, r, dossier).await.unwrap();
    let brut = serde_json::to_string(&s).unwrap();
    assert!(
        brut.contains("1 rue Perelle") && brut.contains("1 rue Merelle"),
        "{brut}"
    );

    // 02-02 : le lien reste actif mais sans autorité, puis interdit : aucun acte.
    let depart = || serde_json::from_value(serde_json::json!({ "motif": "déménagement" })).unwrap();
    sans_autorite(&ent, &c, &e).await;
    assert!(
        ent.annoncer_depart_famille(etab, e.parent.user_id, "parent", dossier, &depart())
            .await
            .is_err(),
        "sans autorité"
    );
    sqlx::query("UPDATE ent_eleve_lien SET autorite_parentale = true WHERE etablissement_id = $1 AND eleve_id = $2")
        .bind(etab)
        .bind(e.id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    interdire(&ent, &c, &e, "remise", "decision_justice").await;
    assert!(
        ent.annoncer_depart_famille(etab, e.parent.user_id, "parent", dossier, &depart())
            .await
            .is_err(),
        "interdit"
    );
    assert!(ent
        .reinscriptions_famille(etab, e.parent.user_id, "parent")
        .await
        .unwrap()
        .iter()
        .all(|x| x.eleve_id != Some(e.id)));
}

/// 11-03 : un voyage n'est visible que du titulaire de l'autorité parentale sans interdiction.
#[tokio::test]
async fn voyage_invisible_du_parent_interdit_ou_sans_autorite() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let s = c.creer("Sortie au musée", "sans_nuitee").await;
    c.jusqu_a_ouverte(s.id).await;
    c.ent
        .voyage_participants_ajouter(&c.a(c.prof, Role::Prof), s.id, vec![c.eleves[0]])
        .await
        .unwrap();
    let parent = c.a(c.parent, Role::Parent);
    let lien = |sql: &'static str| {
        sqlx::query(sql)
            .bind(c.etab)
            .bind(c.eleves[0])
            .bind(c.parent)
            .execute(c.ent.pool())
    };
    lien("UPDATE ent_eleve_lien SET autorite_parentale = true WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3").await.unwrap();
    assert!(
        c.ent.voyage_famille_detail(&parent, s.id).await.is_ok(),
        "témoin"
    );
    lien("UPDATE ent_eleve_lien SET autorite_parentale = false WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3").await.unwrap();
    assert!(
        c.ent.voyage_famille_detail(&parent, s.id).await.is_err(),
        "sans autorité"
    );
    assert!(c.ent.voyages_famille(&parent).await.unwrap().is_empty());
    lien("UPDATE ent_eleve_lien SET autorite_parentale = true WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3").await.unwrap();
    lien(
        "INSERT INTO ent_eleve_interdiction (id, etablissement_id, eleve_id, personne_id, objet, fondement, consigne, du, decide_par)
         SELECT gen_random_uuid(), $1, $2, personne_id, ARRAY['remise'], 'decision_justice', 'Prévenir', ent_aujourdhui_etab($1), $3
           FROM ent_eleve_lien WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3",
    )
    .await
    .unwrap();
    assert!(
        c.ent.voyage_famille_detail(&parent, s.id).await.is_err(),
        "interdit"
    );
    assert!(c.ent.voyages_famille(&parent).await.unwrap().is_empty());
}

/// Ouvre le niveau 1 de la santé et pose une trousse nominative à l'élève.
async fn sante_ouverte_avec_trousse(c: &Cadre, eleve: Uuid) {
    c.ent.sante_niveau_labo(c.etab, true).await.unwrap();
    sqlx::query("INSERT INTO ent_san_trousse (id, etablissement_id, nature, eleve_id, lieu, cree_par) VALUES ($1, $2, 'eleve', $3, 'Infirmerie', $4)")
        .bind(Uuid::new_v4())
        .bind(c.etab)
        .bind(eleve)
        .bind(c.dir)
        .execute(c.ent.pool())
        .await
        .unwrap();
}

/// 03-02 : le porteur ne lit aucune santé avant l'accord de la direction.
#[tokio::test]
async fn sante_fermee_au_porteur_avant_validation() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    sante_ouverte_avec_trousse(&c, c.eleves[0]).await;
    let s = c.creer("Sortie santé", "sans_nuitee").await;
    let prof = c.a(c.prof, Role::Prof);
    c.ent
        .voyage_participants_ajouter(&prof, s.id, vec![c.eleves[0]])
        .await
        .unwrap();
    c.preparer_jusqu_a_soumise(s.id).await;
    let e = c
        .ent
        .sante_sortie_recapitulatif_for_actor(c.etab, c.prof, "prof", s.id)
        .await
        .unwrap_err();
    assert!(est_refus(&e) || est_conflit_detail(&e), "{e:?}");
    // Renvoyée au porteur avant toute validation : toujours fermée, même pour un élève repris d'avant la règle.
    sqlx::query("UPDATE ent_sortie_participant SET valide_direction = true WHERE etablissement_id = $1 AND sortie_id = $2")
        .bind(c.etab)
        .bind(s.id)
        .execute(c.ent.pool_verif())
        .await
        .unwrap();
    c.cmd_motif(
        c.dir,
        Role::Direction,
        s.id,
        Commande::DemanderModifications,
        "Préciser le transport",
        None,
    )
    .await
    .unwrap();
    let e = c
        .ent
        .sante_sortie_recapitulatif_for_actor(c.etab, c.prof, "prof", s.id)
        .await;
    assert!(e.is_err(), "renvoyée au porteur");
    c.cmd(c.prof, Role::Prof, s.id, Commande::Renvoyer)
        .await
        .unwrap();
    c.cmd(c.dir, Role::Direction, s.id, Commande::ValiderPedagogie)
        .await
        .unwrap();
    let r = c
        .ent
        .sante_sortie_recapitulatif_for_actor(c.etab, c.prof, "prof", s.id)
        .await
        .unwrap();
    assert_eq!(
        (r.participants, r.trousses.len()),
        (1, 1),
        "validée par la direction"
    );
}

/// Réglage de la direction : fermé par défaut ; ouvert, le titulaire interdit lit les notes et rien d'autre ; jamais sous
/// interdiction de communication, ordonnance de protection ou sans autorité parentale.
#[tokio::test]
async fn reglage_lecture_scolarite() {
    let Some((ent, c)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let (etab, d) = (c.etablissement_id, c.direction.user_id);
    let e = eleve_et_parent(&ent, &c, 4).await;
    let regler = |u: Uuid, role: &'static str, oui: bool, motif: Option<&'static str>| {
        let ent = &ent;
        async move {
            ent.definir_reglage_responsable_interdit_for_actor(etab, u, role, oui, motif)
                .await
        }
    };
    assert!(matches!(
        regler(c.administratif.user_id, "administratif", true, Some("x")).await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        regler(e.parent.user_id, "parent", true, Some("x")).await,
        Err(EntDbError::Forbidden)
    ));
    assert!(
        regler(d, "direction", true, None).await.is_err(),
        "motif obligatoire"
    );
    let id = interdire(&ent, &c, &e, "remise", "decision_justice").await;
    assert!(
        !ent.reglage_responsable_interdit_for_actor(etab, d, "direction")
            .await
            .unwrap()
            .lit_scolarite
    );
    assert_eq!(
        acces_ouverts(&ent, &c, &e).await,
        Vec::<&str>::new(),
        "fermé par défaut"
    );

    let r = regler(
        d,
        "direction",
        true,
        Some("Droit d'être informé de la scolarité"),
    )
    .await
    .unwrap();
    assert!(r.lit_scolarite && r.modifie_le.is_some());
    assert_eq!(acces_ouverts(&ent, &c, &e).await, ["enfant", "notes"]);
    let enfant = ent
        .mes_enfants_for_parent(etab, e.parent.user_id, "parent")
        .await
        .unwrap()
        .remove(0);
    assert!(
        !enfant.peut_voir_vs && !enfant.peut_justifier_absence && !enfant.peut_autoriser_sorties
    );

    for (objet, fondement) in [
        ("{communication}", "decision_justice"),
        ("{remise}", "ordonnance_protection"),
    ] {
        sqlx::query("UPDATE ent_eleve_interdiction SET objet = $3::text[], fondement = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(objet)
            .bind(fondement)
            .execute(ent.pool_verif())
            .await
            .unwrap();
        assert_eq!(
            acces_ouverts(&ent, &c, &e).await,
            Vec::<&str>::new(),
            "{objet} {fondement}"
        );
    }
    sqlx::query("UPDATE ent_eleve_interdiction SET fondement = 'decision_justice' WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sans_autorite(&ent, &c, &e).await;
    assert_eq!(
        acces_ouverts(&ent, &c, &e).await,
        Vec::<&str>::new(),
        "sans autorité parentale"
    );
    let traces: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_journal_modif WHERE etablissement_id = $1 AND action = 'reglage_responsable_interdit'",
    )
    .bind(etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(traces, 1);
}

/// 03-02 : après la validation, le porteur ajoute un élève d'une autre classe, puis élargit les classes : la santé de ces
/// élèves reste fermée, l'attente est annoncée, seule la direction ouvre.
#[tokio::test]
async fn sante_des_eleves_ajoutes_apres_validation() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    // Bravo change de classe : il n'est plus du public de la sortie.
    let annee = c
        .ent
        .referentiel_annee_courante_assuree(c.etab)
        .await
        .unwrap();
    let sfx = Uuid::new_v4().simple().to_string()[..6].to_string();
    let autre = c
        .ent
        .referentiel_creer_classe(
            "administratif",
            c.etab,
            Some(annee.id),
            &format!("X{sfx}"),
            Some("3e"),
            Some("3EME"),
        )
        .await
        .unwrap();
    sqlx::query(
        "UPDATE ent_affectation SET classe_id = $3 WHERE etablissement_id = $1 AND eleve_id = $2",
    )
    .bind(c.etab)
    .bind(c.eleves[1])
    .bind(autre.id)
    .execute(c.ent.pool())
    .await
    .unwrap();
    sante_ouverte_avec_trousse(&c, c.eleves[1]).await;
    let prof = c.a(c.prof, Role::Prof);
    let s = c.creer("Sortie élargie", "sans_nuitee").await;
    c.preparer_jusqu_a_soumise(s.id).await;
    c.cmd(c.dir, Role::Direction, s.id, Commande::ValiderPedagogie)
        .await
        .unwrap();
    c.ent
        .voyage_participants_ajouter(&prof, s.id, vec![c.eleves[0], c.eleves[1]])
        .await
        .unwrap();
    let recap = || {
        c.ent
            .sante_sortie_recapitulatif_for_actor(c.etab, c.prof, "prof", s.id)
    };
    let etat = |r: &crate::sante_s7::RecapSortie| {
        (r.participants, r.en_attente_direction, r.trousses.len())
    };
    assert_eq!(
        etat(&recap().await.unwrap()),
        (1, 1, 0),
        "élève hors des classes validées"
    );
    // Le porteur vise maintenant l'autre classe : cela ne vaut pas accord.
    let mut sa = c.saisie("Sortie élargie", "sans_nuitee");
    sa.classes.push(autre.id);
    let v = c
        .ent
        .voyage_detail(&prof, s.id)
        .await
        .unwrap()
        .sortie
        .version;
    c.ent.voyage_modifier(&prof, s.id, v, sa).await.unwrap();
    assert_eq!(
        etat(&recap().await.unwrap()),
        (1, 1, 0),
        "classe ajoutée par le porteur"
    );
    assert!(
        c.ent
            .voyage_participants_accepter(&prof, s.id)
            .await
            .is_err(),
        "le porteur n'accepte pas lui-même"
    );
    assert_eq!(
        c.ent
            .voyage_participants_accepter(&c.a(c.dir, Role::Direction), s.id)
            .await
            .unwrap(),
        2
    );
    assert_eq!(
        etat(&recap().await.unwrap()),
        (2, 0, 1),
        "accepté par la direction"
    );
}

/// 03-02 : un élève sous confidentialité renforcée est refusé au porteur qui ne le suit pas, et absent du registre proposé.
#[tokio::test]
async fn eleve_protege_introuvable_pour_le_porteur() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let e = c.eleves[2];
    c.ent
        .poser_confidentialite_a(
            "direction",
            crate::eleve_confidentialite::PoserConfidentialite {
                etablissement_id: c.etab,
                eleve_id: e,
                motif: "décision de justice".into(),
                mesures: vec![],
                du: None,
                au: None,
                acteur: c.dir,
            },
            chrono::Utc::now(),
        )
        .await
        .unwrap();
    let prof = c.a(c.prof, Role::Prof);
    let s = c.creer("Sortie", "sans_nuitee").await;
    let r = c
        .ent
        .voyage_participants_ajouter(&prof, s.id, vec![c.eleves[0], e])
        .await
        .unwrap();
    assert_eq!((r.ajoutes, r.refuses), (vec![c.eleves[0]], vec![e]));
    let l = c.ent.voyage_candidats(&prof, s.id, None).await.unwrap();
    assert!(l.iter().flat_map(|x| &x.eleves).all(|x| x.eleve_id != e));
}

/// Convocation d'examen : elle dit où sera l'enfant et à quelle heure. Un parent visé par une interdiction ne la lit pas, il n'est
/// donc pas prévenu non plus ; l'élève, lui, l'est toujours.
#[tokio::test]
async fn convocation_d_examen_sans_avis_au_parent_interdit() {
    let Some((ent, c)) = labo().await else { return };
    let e = eleve_et_parent(&ent, &c, 2).await;
    let etab = c.etablissement_id;
    let mut tx = TenantTx::begin(ent.pool(), etab).await.unwrap();
    let avant = crate::notif_modules::comptes_convoques(&mut tx, etab, e.id)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert!(
        avant.contains(&e.parent.user_id),
        "témoin : le parent est prévenu avant l'interdiction"
    );
    interdire(&ent, &c, &e, "remise", "decision_justice").await;
    let mut tx = TenantTx::begin(ent.pool(), etab).await.unwrap();
    let apres = crate::notif_modules::comptes_convoques(&mut tx, etab, e.id)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert!(!apres.contains(&e.parent.user_id));
    assert_eq!(
        apres.len(),
        avant.len() - 1,
        "les autres comptes restent prévenus"
    );
}

async fn lien_du_parent(ent: &PgEnt, c: &LaboCast, e: &LaboEleve) -> Uuid {
    sqlx::query_scalar("SELECT id FROM ent_eleve_lien WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3")
        .bind(c.etablissement_id)
        .bind(e.id)
        .bind(e.parent.user_id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
}

/// Rubriques ouvertes selon la vue lue par les modules, dans l'ordre alphabétique.
async fn rubriques_ouvertes(ent: &PgEnt, c: &LaboCast, lien: Uuid) -> Vec<String> {
    sqlx::query_scalar("SELECT rubrique FROM ent_eleve_lien_rubrique WHERE etablissement_id = $1 AND id = $2 ORDER BY rubrique")
        .bind(c.etablissement_id)
        .bind(lien)
        .fetch_all(ent.pool_verif())
        .await
        .unwrap()
}

/// Droits des parents : tout ouvert par défaut, réglable rubrique par rubrique pour **un** parent. Une interdiction ferme
/// tout, la direction rouvre, une nouvelle interdiction referme, et la levée rend le réglage d'avant.
#[tokio::test]
async fn droits_regles_parent_par_parent() {
    use ent_types::dossier_droits_parents::{ReglageRubrique, ReglerRubriquesBody};
    let Some((ent, c)) = labo().await else { return };
    let (etab, d) = (c.etablissement_id, c.direction.user_id);
    let (e, autre) = (
        eleve_et_parent(&ent, &c, 5).await,
        eleve_et_parent(&ent, &c, 6).await,
    );
    let (lien, lien_autre) = (
        lien_du_parent(&ent, &c, &e).await,
        lien_du_parent(&ent, &c, &autre).await,
    );
    let corps = |l: &[(&str, bool)], motif: &str| ReglerRubriquesBody {
        rubriques: l
            .iter()
            .map(|(code, ouverte)| ReglageRubrique {
                code: code.to_string(),
                ouverte: *ouverte,
            })
            .collect(),
        motif: motif.into(),
    };
    let regler = |u: Uuid, role: &'static str, l: Uuid, b: ReglerRubriquesBody| {
        let ent = &ent;
        async move {
            ent.regler_rubriques_lien_for_actor(etab, u, role, l, &b)
                .await
        }
    };
    let tout: Vec<String> = {
        let mut v: Vec<String> = crate::dossier_personnes::RUBRIQUES_PARENT
            .iter()
            .map(|(c, _)| c.to_string())
            .collect();
        v.sort();
        v
    };
    assert_eq!(
        rubriques_ouvertes(&ent, &c, lien).await,
        tout,
        "ouvert par défaut"
    );

    for (u, role) in [(e.parent.user_id, "parent"), (c.prof.user_id, "prof")] {
        assert!(
            matches!(
                regler(u, role, lien, corps(&[("cahier", false)], "x")).await,
                Err(EntDbError::Forbidden)
            ),
            "{role}"
        );
        assert!(
            matches!(
                ent.rubriques_lien_for_actor(etab, u, role, lien).await,
                Err(EntDbError::Forbidden)
            ),
            "{role}"
        );
    }
    for mauvais in [
        corps(&[("cahier", false)], "  "),
        corps(&[], "x"),
        corps(&[("argent", true)], "x"),
        corps(&[("cahier", true), ("cahier", false)], "x"),
    ] {
        assert!(regler(d, "direction", lien, mauvais).await.is_err());
    }
    assert!(
        regler(
            d,
            "direction",
            Uuid::new_v4(),
            corps(&[("cahier", false)], "x")
        )
        .await
        .is_err(),
        "lien inconnu"
    );

    let dto = regler(
        d,
        "direction",
        lien,
        corps(&[("cahier", false), ("notes", false)], "Demande écrite"),
    )
    .await
    .unwrap();
    assert!(!dto.interdit && !dto.verrouille);
    let sans: Vec<String> = tout
        .iter()
        .filter(|r| *r != "cahier" && *r != "notes")
        .cloned()
        .collect();
    assert_eq!(rubriques_ouvertes(&ent, &c, lien).await, sans);
    assert_eq!(
        dto.rubriques.iter().filter(|r| r.ouverte).count(),
        sans.len(),
        "l'écran dit la même chose que la vue"
    );
    assert!(
        !ent.actor_can_read_notes(etab, e.parent.user_id, "parent", e.id)
            .await
            .unwrap(),
        "notes fermées"
    );
    assert_eq!(
        rubriques_ouvertes(&ent, &c, lien_autre).await,
        tout,
        "l'autre parent n'est pas touché"
    );

    let premiere = interdire(&ent, &c, &e, "remise", "decision_justice").await;
    assert!(
        rubriques_ouvertes(&ent, &c, lien).await.is_empty(),
        "une interdiction ferme tout"
    );
    regler(
        d,
        "direction",
        lien,
        corps(&[("notes", true), ("cahier", true)], "Droit d'être informé"),
    )
    .await
    .unwrap();
    assert_eq!(
        rubriques_ouvertes(&ent, &c, lien).await,
        ["cahier", "notes"]
    );
    regler(d, "direction", lien, corps(&[("cahier", false)], "Erreur"))
        .await
        .unwrap();
    assert_eq!(rubriques_ouvertes(&ent, &c, lien).await, ["notes"]);
    let seconde = interdire(&ent, &c, &e, "visite", "decision_justice").await;
    assert!(
        rubriques_ouvertes(&ent, &c, lien).await.is_empty(),
        "une nouvelle interdiction referme"
    );
    regler(
        d,
        "direction",
        lien,
        corps(&[("notes", true)], "Droit d'être informé"),
    )
    .await
    .unwrap();
    assert_eq!(rubriques_ouvertes(&ent, &c, lien).await, ["notes"]);
    sqlx::query("UPDATE ent_eleve_interdiction SET levee_le = now(), levee_par = $3, levee_motif = 'essai' WHERE etablissement_id = $1 AND id = ANY($2)")
        .bind(etab)
        .bind(vec![premiere, seconde])
        .bind(d)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(
        rubriques_ouvertes(&ent, &c, lien).await,
        sans,
        "la levée rend le réglage d'avant"
    );

    interdire(&ent, &c, &autre, "remise", "ordonnance_protection").await;
    assert!(matches!(
        regler(d, "direction", lien_autre, corps(&[("notes", true)], "x")).await,
        Err(EntDbError::ConflitDossier(_))
    ));
    interdire(&ent, &c, &e, "remise", "decision_justice").await;
    sans_autorite(&ent, &c, &e).await;
    assert!(
        matches!(
            regler(d, "direction", lien, corps(&[("notes", true)], "x")).await,
            Err(EntDbError::ConflitDossier(_))
        ),
        "sans autorité"
    );
}

/// Une rubrique rouverte sous interdiction donne la lecture, jamais un acte. Une interdiction qui prend effet plus tard ferme une
/// réouverture faite entre sa pose et son premier jour.
#[tokio::test]
async fn rouvrir_donne_la_lecture_jusqu_a_la_prochaine_interdiction() {
    use ent_types::dossier_droits_parents::{ReglageRubrique, ReglerRubriquesBody};
    let Some((ent, c)) = labo().await else { return };
    let e = eleve_et_parent(&ent, &c, 0).await;
    let (etab, d, u) = (c.etablissement_id, c.direction.user_id, e.parent.user_id);
    let lien = lien_du_parent(&ent, &c, &e).await;
    let carnet = || {
        let ent = &ent;
        async move {
            let x = domain_eleve::CreerCarnetEntree {
                etablissement_id: etab,
                eleve_id: e.id,
                date_entree: ent.aujourdhui_etablissement(etab).await.unwrap(),
                categorie: domain_eleve::CarnetCategorie::Information,
                titre: "À signer".into(),
                corps: "Texte".into(),
                visible_famille: true,
                actor_user_id: d,
            };
            ent.creer_carnet_entree_for_actor("direction", x)
                .await
                .unwrap()
                .id
        }
    };
    ent.signer_carnet_for_actor(etab, u, "parent", carnet().await)
        .await
        .expect("sans interdiction, il signe");
    interdire(&ent, &c, &e, "remise", "decision_justice").await;
    let ouvrir = || ReglerRubriquesBody {
        rubriques: ["notes", "vie_scolaire", "messagerie"]
            .iter()
            .map(|x| ReglageRubrique {
                code: x.to_string(),
                ouverte: true,
            })
            .collect(),
        motif: "Droit d'être informé".into(),
    };
    ent.regler_rubriques_lien_for_actor(etab, d, "direction", lien, &ouvrir())
        .await
        .unwrap();
    ent.list_carnet_for_actor(etab, u, "parent", e.id)
        .await
        .expect("il lit le carnet");
    let acte = ent
        .signer_carnet_for_actor(etab, u, "parent", carnet().await)
        .await;
    assert!(
        matches!(acte, Err(EntDbError::Forbidden)),
        "il ne signe pas : {acte:?}"
    );
    let demande = ent.eva_v7_acces_echange(etab, u, "parent", e.id).await;
    assert!(
        matches!(demande, Err(EntDbError::Forbidden)),
        "il ne demande pas de révision : {demande:?}"
    );

    // Interdiction posée hier pour aujourd'hui, réouverture faite hier après la pose : elle ferme quand même ce matin.
    let seconde = interdire(&ent, &c, &e, "visite", "decision_justice").await;
    sqlx::query("UPDATE ent_eleve_interdiction SET created_at = now() - interval '3 days' WHERE etablissement_id = $1 AND eleve_id = $2")
        .bind(etab)
        .bind(e.id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query("UPDATE ent_eleve_interdiction SET du = ent_aujourdhui_etab($1) - 3 WHERE etablissement_id = $1 AND eleve_id = $2 AND id <> $3")
        .bind(etab)
        .bind(e.id)
        .bind(seconde)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query("UPDATE ent_eleve_lien_droit SET sous_interdiction_le = now() - interval '2 days' WHERE etablissement_id = $1 AND lien_id = $2")
        .bind(etab)
        .bind(lien)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(
        rubriques_ouvertes(&ent, &c, lien).await.is_empty(),
        "le premier jour de la seconde referme"
    );
    ent.regler_rubriques_lien_for_actor(etab, d, "direction", lien, &ouvrir())
        .await
        .unwrap();
    assert_eq!(
        rubriques_ouvertes(&ent, &c, lien).await,
        ["messagerie", "notes", "vie_scolaire"]
    );
}

/// Un fil déjà commencé suit la rubrique « messagerie ». Le fil de facturation suit le payeur, même visé par une interdiction de
/// remise. Un lien qui porte un réglage ne s'efface pas : le recréer rouvrirait tout.
#[tokio::test]
async fn fils_en_cours_et_suppression_d_un_lien_regle() {
    use ent_types::dossier_droits_parents::{ReglageRubrique, ReglerRubriquesBody};
    let Some((ent, c)) = labo().await else { return };
    let e = eleve_et_parent(&ent, &c, 0).await;
    let (etab, d, u) = (c.etablissement_id, c.direction.user_id, e.parent.user_id);
    let lien = lien_du_parent(&ent, &c, &e).await;
    let compte: Uuid = sqlx::query_scalar(
        "UPDATE ent_eleve_lien SET est_payeur = true, part_paiement = 100 WHERE etablissement_id = $1 AND id = $2 RETURNING foyer_id",
    )
    .bind(etab)
    .bind(lien)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let mut fils = Vec::new();
    for foyer in [None, Some(compte)] {
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_msg_fil (id, etablissement_id, eleve_id, sujet, created_by_user_id, audience, foyer_id)
             VALUES ($1, $2, $3, 'Essai', $4, 'responsables', $5)",
        )
        .bind(id)
        .bind(etab)
        .bind(e.id)
        .bind(d)
        .bind(foyer)
        .execute(ent.pool_verif())
        .await
        .unwrap();
        if foyer.is_none() {
            sqlx::query(
                "INSERT INTO ent_msg_participant (id, etablissement_id, fil_id, personne_id, cote, qualite, raison)
                 SELECT gen_random_uuid(), $1, $2, l.personne_id, 'famille', 'destinataire', 'titulaire_foyer'
                   FROM ent_eleve_lien l WHERE l.etablissement_id = $1 AND l.id = $3 ON CONFLICT DO NOTHING",
            )
            .bind(etab)
            .bind(id)
            .bind(lien)
            .execute(ent.pool_verif())
            .await
            .unwrap();
        } else {
            sqlx::query("SELECT ent_msg_peupler_famille($1)")
                .bind(id)
                .execute(ent.pool_verif())
                .await
                .unwrap();
        }
        sqlx::query("INSERT INTO ent_msg (id, etablissement_id, fil_id, auteur_user_id, corps) VALUES ($1, $2, $3, $4, 'Bonjour')")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(d)
            .execute(ent.pool_verif())
            .await
            .unwrap();
        fils.push(id);
    }
    let lus = || {
        let (ent, fils) = (&ent, fils.clone());
        async move {
            let v: Vec<Uuid> = sqlx::query_scalar(
                "SELECT fil_id FROM ent_msg_fil_lisible($1, $2) WHERE fil_id = ANY ($3)",
            )
            .bind(etab)
            .bind(u)
            .bind(&fils)
            .fetch_all(ent.pool_verif())
            .await
            .unwrap();
            [v.contains(&fils[0]), v.contains(&fils[1])]
        }
    };
    assert_eq!(lus().await, [true, true]);
    let regler = |ouverte: bool| {
        let ent = &ent;
        async move {
            let b = ReglerRubriquesBody {
                rubriques: vec![ReglageRubrique {
                    code: "messagerie".into(),
                    ouverte,
                }],
                motif: "Essai".into(),
            };
            ent.regler_rubriques_lien_for_actor(etab, d, "direction", lien, &b)
                .await
                .unwrap();
        }
    };
    regler(false).await;
    assert_eq!(lus().await, [false, true], "messagerie fermée");
    let efface = ent
        .delete_lien_eleve_for_actor("direction", etab, Some(e.id), lien, d)
        .await;
    assert!(
        matches!(efface, Err(EntDbError::ConflitDossier(_))),
        "rubrique fermée : {efface:?}"
    );
    regler(true).await;
    interdire(&ent, &c, &e, "remise", "decision_justice").await;
    assert_eq!(
        lus().await,
        [false, true],
        "interdiction de remise : la facturation reste"
    );
}
