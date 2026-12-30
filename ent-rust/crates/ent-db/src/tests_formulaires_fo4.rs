//! Socle 18, lots FO4 (sondages anonymes) et FO6 (résultats, suivi, export, publication), contre la base locale de test
//! (`docs/socles/18_FORMULAIRES.md` §12, §15, §21.5, §21.7). Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.
//!
//! | Exigence | Test(s) |
//! |---|---|
//! | sondage anonyme : contrôles de création et de publication, participation sans lien, file mélangée, seuil, texte libre | `fo4_sondage_anonyme_sans_lien_et_sous_le_seuil` |
//! | résultats nominatifs, ventilation, suivi, export journalisé, publication aux répondants | `fo6_resultats_suivi_export_et_publication` |

use super::*;
use crate::frm_moteur::*;
use crate::tests_formulaires_fo0::{labo, parent_en_plus};
use crate::tests_formulaires_fo2::{classe_par_code, crit, nf, nq, publie_oui_non, vider_fo23};
use uuid::Uuid;

const DIR: &str = "direction";

fn choix(q: &QuestionVue, rang: usize) -> ValeurSaisie {
    ValeurSaisie {
        question_id: q.id,
        option_ids: vec![q.options[rang].id],
        ..Default::default()
    }
}

fn pas_trouve<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(
        r,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    )
}

async fn sondage(
    ent: &PgEnt,
    etab: Uuid,
    dir: Uuid,
    libelle: &str,
    type_q: &str,
    libre: bool,
) -> Result<(Uuid, StructureVue), EntDbError> {
    let mut n = nf("Climat scolaire", "collecte", "personne");
    n.confidentialite = Some("anonyme".into());
    let f = ent.frm_creer(etab, dir, DIR, n).await?;
    if libre {
        ent.frm_texte_libre(etab, dir, DIR, f.id, true).await?;
    }
    let s = ent
        .frm_ajouter_section(
            etab,
            dir,
            DIR,
            f.id,
            NouvelleSection {
                titre: "Ressenti".into(),
                aide: None,
            },
        )
        .await?;
    ent.frm_ajouter_question(etab, dir, DIR, f.id, nq(s, type_q, libelle, true))
        .await?;
    let c4b = classe_par_code(ent, etab, "4B").await;
    ent.frm_definir_audience(
        etab,
        dir,
        DIR,
        f.id,
        vec![crit("inclure", "classe", Some(c4b))],
    )
    .await?;
    ent.frm_publier(etab, dir, DIR, f.id, None).await?;
    let st = ent.frm_structure(etab, dir, DIR, f.id, None).await?;
    Ok((f.id, st))
}

#[tokio::test]
async fn fo4_sondage_anonyme_sans_lien_et_sous_le_seuil() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let (lea, harry) = (cast.parent_lea.user_id, cast.eleve_lea_id);
    vider_fo23(&ent, etab).await;

    // Création : l'anonymat exige une collecte, par personne ou par l'élève ; jamais un destinataire confidentiel.
    let mut mauvais = nf("X", "collecte", "foyer");
    mauvais.confidentialite = Some("anonyme".into());
    assert!(matches!(
        ent.frm_creer(etab, dir, DIR, mauvais).await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    let mut mauvais = nf("X", "mixte", "personne");
    mauvais.confidentialite = Some("anonyme".into());
    assert!(matches!(
        ent.frm_creer(etab, dir, DIR, mauvais).await,
        Err(EntDbError::SaisieInvalide(_))
    ));

    // Publication : une question d'identification, un texte libre non activé, une date sont refusés.
    for (libelle, t) in [
        ("Dans quelle classe es-tu ? (ta classe)", "choix_unique"),
        ("Un commentaire ?", "texte_long"),
        ("Votre date", "date"),
    ] {
        let e = sondage(&ent, etab, dir, libelle, t, false).await;
        assert!(
            matches!(e, Err(EntDbError::SaisieInvalide(_))),
            "{libelle} : {e:?}"
        );
        vider_fo23(&ent, etab).await;
    }

    // Un sondage valable : une échelle « oui / non » obligatoire ; le texte libre ne se règle plus après la publication.
    let (id, st) = sondage(
        &ent,
        etab,
        dir,
        "Je me sens bien au collège",
        "oui_non",
        false,
    )
    .await
    .unwrap();
    assert!(matches!(
        ent.frm_texte_libre(etab, dir, DIR, id, true).await,
        Err(EntDbError::ConflitDossier(_))
    ));
    let q = &st.sections[0].questions[0];

    // Un parent visé par une interdiction (D-342) ne participe pas, comme pour les autres formulaires.
    let ecarte = parent_en_plus(&ent, etab, harry, true, false).await;
    let personne: Uuid = sqlx::query_scalar("SELECT personne_id FROM ent_eleve_lien WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3")
        .bind(etab)
        .bind(harry)
        .bind(ecarte)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    ent.poser_interdiction_for_actor(
        etab,
        dir,
        DIR,
        harry,
        &crate::dossier_personnes::InterdictionSaisie {
            personne_id: Some(personne),
            objet: vec!["contact_eleve".into()],
            fondement: "decision_justice".into(),
            consigne: "Prévenir la direction".into(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(pas_trouve(
        ent.frm_repondre_anonyme(etab, ecarte, id, vec![choix(q, 0)])
            .await
    ));

    // Six parents ayant l'autorité sur Harry : Léa et cinq autres. Un parent d'un autre élève ne peut pas participer.
    let mut parents = vec![lea];
    for _ in 0..5 {
        parents.push(parent_en_plus(&ent, etab, harry, true, false).await);
    }
    assert!(pas_trouve(
        ent.frm_repondre_anonyme(etab, cast.parent_tom.user_id, id, vec![choix(q, 0)])
            .await
    ));
    // La route nominative refuse un sondage anonyme ; la liste « à traiter » le montre une seule fois.
    let nominal = ent
        .frm_repondre(
            etab,
            lea,
            id,
            crate::frm_reponse::ReponseSaisie {
                eleve_id: harry,
                valeurs: vec![choix(q, 0)],
                accords: vec![],
            },
        )
        .await;
    assert!(
        matches!(nominal, Err(EntDbError::ConflitDossier(_))),
        "{nominal:?}"
    );
    let a = ent.frm_a_repondre(etab, lea).await.unwrap();
    assert_eq!(a.iter().filter(|x| x.formulaire_id == id).count(), 1);
    assert!(a
        .iter()
        .any(|x| x.formulaire_id == id && x.anonyme && !x.deja_repondu));
    // Réponse obligatoire absente : rien n'est enregistré, pas même la participation.
    assert!(matches!(
        ent.frm_repondre_anonyme(etab, lea, id, vec![]).await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    let (nb,): (i64,) =
        sqlx::query_as("SELECT count(*) FROM ent_frm_participation WHERE formulaire_id = $1")
            .bind(id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(nb, 0);

    for p in &parents {
        let r = ent
            .frm_repondre_anonyme(etab, *p, id, vec![choix(q, 0)])
            .await
            .unwrap();
        assert!(r.enregistre && r.notice.contains("anonyme"));
    }
    // Une seule participation par personne : aucune correction (elle permettrait de retrouver la réponse).
    assert!(matches!(
        ent.frm_repondre_anonyme(etab, lea, id, vec![choix(q, 1)])
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    assert!(ent
        .frm_a_repondre(etab, lea)
        .await
        .unwrap()
        .iter()
        .any(|x| x.formulaire_id == id && x.deja_repondu));

    // Aucun lien : la participation compte six personnes, aucune soumission nominative n'existe, les réponses attendent en file.
    let (part,): (i64,) =
        sqlx::query_as("SELECT count(*) FROM ent_frm_participation WHERE formulaire_id = $1")
            .bind(id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    let (nom,): (i64,) =
        sqlx::query_as("SELECT count(*) FROM ent_frm_soumission WHERE formulaire_id = $1")
            .bind(id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    let (ecrites,): (i64,) =
        sqlx::query_as("SELECT count(*) FROM ent_frm_soumission_anonyme WHERE formulaire_id = $1")
            .bind(id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!((part, nom, ecrites), (6, 0, 0));
    assert_eq!(crate::frm_anonyme::en_file(etab, id), 6);
    // Ni journal de réponse, ni colonne d'identité dans les tables de réponses, ni clé étrangère vers la participation.
    let (journal,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_frm_journal WHERE formulaire_id = $1 AND acte = 'reponse'",
    )
    .bind(id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(journal, 0);
    let colonnes: Vec<(String,)> = sqlx::query_as(
        "SELECT column_name FROM information_schema.columns
          WHERE table_name IN ('ent_frm_soumission_anonyme', 'ent_frm_valeur_anonyme')
            AND (column_name LIKE '%user%' OR column_name LIKE '%eleve%' OR column_name LIKE '%personne%' OR column_name LIKE '%ip%' OR column_name LIKE '%appareil%')
            AND column_name NOT IN ('option_id', 'description')",
    )
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    assert!(colonnes.is_empty(), "{colonnes:?}");
    let (cles,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM pg_constraint c
          WHERE c.contype = 'f' AND (c.conrelid = 'ent_frm_participation'::regclass AND c.confrelid::regclass::text LIKE 'ent_frm_%anonyme'
             OR c.confrelid = 'ent_frm_participation'::regclass)",
    )
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(cles, 0);

    // Avant la clôture : aucun résultat ni export (avant/après isolerait les dernières réponses), ni suivi ni ventilation.
    assert!(matches!(
        ent.frm_resultats(etab, dir, DIR, id, None).await,
        Err(EntDbError::ConflitDossier(_))
    ));
    assert!(matches!(
        ent.frm_suivi(etab, dir, DIR, id).await,
        Err(EntDbError::ConflitDossier(_))
    ));
    assert!(matches!(
        ent.frm_ventilation(etab, dir, DIR, id, q.id, "classe")
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    assert!(matches!(
        ent.frm_exporter(etab, dir, DIR, id).await,
        Err(EntDbError::ConflitDossier(_))
    ));
    let etat = ent.frm_anonymat(etab, dir, DIR, id).await.unwrap();
    assert_eq!((etat.participants, etat.seuil), (6, 5));

    // À la clôture, le dernier lot s'écrit (ordre mélangé, un seul lot) ; plus aucune participation ensuite.
    ent.frm_clore(etab, dir, DIR, id).await.unwrap();
    assert_eq!(crate::frm_anonyme::en_file(etab, id), 0);
    let lots: Vec<(i32, i64)> = sqlx::query_as("SELECT lot_numero, count(*) FROM ent_frm_soumission_anonyme WHERE formulaire_id = $1 GROUP BY 1").bind(id).fetch_all(ent.pool_verif()).await.unwrap();
    assert_eq!(lots, vec![(1, 6)]);
    let (acteurs,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_frm_journal WHERE formulaire_id = $1 AND acte = 'lot_anonyme' AND nb = 6").bind(id).fetch_one(ent.pool_verif()).await.unwrap();
    assert_eq!(acteurs, 1);
    let nouveau = parent_en_plus(&ent, etab, harry, true, false).await;
    assert!(matches!(
        ent.frm_repondre_anonyme(etab, nouveau, id, vec![choix(q, 0)])
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    // Résultats : six répondants, tous « oui », cellules exactes (au-dessus du seuil) ; l'export est journalisé, sans identité.
    let r = ent.frm_resultats(etab, dir, DIR, id, None).await.unwrap();
    assert_eq!(r.repondants, Some(6));
    let oui = r.questions[0]
        .options
        .iter()
        .find(|o| o.libelle == q.options[0].libelle)
        .unwrap();
    assert_eq!(oui.nombre, Some(6));
    let csv = ent.frm_exporter(etab, dir, DIR, id).await.unwrap();
    assert!(
        csv.contenu.starts_with("question,reponse,nombre"),
        "{}",
        csv.contenu
    );
    assert!(!csv.contenu.contains('@'));
    let (exports,): (i64,) =
        sqlx::query_as("SELECT count(*) FROM ent_frm_export WHERE formulaire_id = $1")
            .bind(id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(exports, 1);
    // Les résultats se publient aux répondants, sans texte libre, au-dessus du seuil.
    ent.frm_publier_resultats(etab, dir, DIR, id, true)
        .await
        .unwrap();
    let vu = ent.frm_resultats_publies(etab, lea, id).await.unwrap();
    assert_eq!(vu.repondants, Some(6));
    assert!(pas_trouve(
        ent.frm_resultats_publies(etab, cast.parent_tom.user_id, id)
            .await
    ));
    vider_fo23(&ent, etab).await;
}

#[tokio::test]
async fn fo6_resultats_suivi_export_et_publication() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let (lea, harry) = (cast.parent_lea.user_id, cast.eleve_lea_id);
    vider_fo23(&ent, etab).await;
    let (id, st) = publie_oui_non(&ent, etab, dir, "eleve_un_titulaire", "Coupon").await;
    let q = &st.sections[0].questions[0];

    // Rien à lire avant la première réponse ; un tiers ne lit rien (introuvable, pas « interdit »).
    let r0 = ent.frm_resultats(etab, dir, DIR, id, None).await.unwrap();
    assert_eq!(r0.repondants, Some(0));
    assert!(pas_trouve(
        ent.frm_resultats(etab, cast.prof.user_id, "prof", id, None)
            .await
    ));

    ent.frm_repondre(
        etab,
        lea,
        id,
        crate::frm_reponse::ReponseSaisie {
            eleve_id: harry,
            valeurs: vec![choix(q, 0)],
            accords: vec![],
        },
    )
    .await
    .unwrap();
    let r = ent.frm_resultats(etab, dir, DIR, id, None).await.unwrap();
    assert_eq!(r.repondants, Some(1));
    assert!(r.cibles >= 1);
    let oui = r.questions[0]
        .options
        .iter()
        .find(|o| o.libelle == q.options[0].libelle)
        .unwrap();
    assert_eq!(oui.nombre, Some(1));
    // Nominatif : pas de masquage, mais jamais de cellule sans réponse inventée.
    assert!(r.seuil.is_none());

    // Suivi : Harry a répondu, un autre élève de la classe non ; le contenu n'y figure pas.
    let s = ent.frm_suivi(etab, dir, DIR, id).await.unwrap();
    assert_eq!(s.repondus, 1);
    assert!(s.cibles > 1);
    let l = s.lignes.iter().find(|l| l.eleve_id == harry).unwrap();
    assert!(l.a_repondu && l.repondu_le.is_some() && l.canal.as_deref() == Some("en_ligne"));
    assert!(s.lignes.iter().any(|l| !l.a_repondu));

    // Ventilation par classe : une cellule pour la classe de Harry ; « niveau » accepté ; autre critère refusé.
    let v = ent
        .frm_ventilation(etab, dir, DIR, id, q.id, "classe")
        .await
        .unwrap();
    assert_eq!(v.cellules.iter().map(|c| c.repondants).sum::<i64>(), 1);
    assert!(ent
        .frm_ventilation(etab, dir, DIR, id, q.id, "niveau")
        .await
        .is_ok());
    assert!(matches!(
        ent.frm_ventilation(etab, dir, DIR, id, q.id, "famille")
            .await,
        Err(EntDbError::SaisieInvalide(_))
    ));

    // Un co-auteur sans droit sur tout l'établissement ne lit que les lignes de ses propres élèves ; les totaux restent entiers.
    let prof = cast.prof.user_id;
    sqlx::query("INSERT INTO ent_frm_auteur (etablissement_id, formulaire_id, user_id, ajoute_par) VALUES ($1, $2, $3, $4)")
        .bind(etab).bind(id).bind(prof).bind(dir).execute(ent.pool_verif()).await.unwrap();
    let siens = ent
        .eleves_autorises(etab, prof, "prof", ent_auth::Action::FormulairesCreer)
        .await
        .unwrap()
        .expect("portée limitée");
    let sp = ent.frm_suivi(etab, prof, "prof", id).await.unwrap();
    assert_eq!((sp.cibles, sp.repondus), (s.cibles, 1));
    assert!(sp.lignes.iter().all(|l| siens.contains(&l.eleve_id)));
    assert_eq!(
        sp.lignes.len(),
        s.lignes
            .iter()
            .filter(|l| siens.contains(&l.eleve_id))
            .count()
    );
    // Une cible hors de sa portée : elle disparaît de ses lignes, pas de celles de l'auteur.
    let hors = cast
        .eleves
        .iter()
        .map(|e| e.id)
        .find(|e| !siens.contains(e))
        .expect("un élève d'une autre classe");
    sqlx::query("INSERT INTO ent_frm_cible SELECT (jsonb_populate_record(c, jsonb_build_object('id', gen_random_uuid(), 'eleve_id', $3::uuid))).*
                   FROM ent_frm_cible c WHERE etablissement_id = $1 AND formulaire_id = $2 AND eleve_id = $4 LIMIT 1")
        .bind(etab).bind(id).bind(hors).bind(harry).execute(ent.pool_verif()).await.unwrap();
    assert!(ent
        .frm_suivi(etab, dir, DIR, id)
        .await
        .unwrap()
        .lignes
        .iter()
        .any(|l| l.eleve_id == hors));
    assert!(ent
        .frm_suivi(etab, prof, "prof", id)
        .await
        .unwrap()
        .lignes
        .iter()
        .all(|l| l.eleve_id != hors));
    // Cible ajoutée pour cet essai seulement : retirée avant la suite.
    sqlx::query("UPDATE ent_frm_cible SET retire_le = now() WHERE etablissement_id = $1 AND formulaire_id = $2 AND eleve_id = $3")
        .bind(etab).bind(id).bind(hors).execute(ent.pool_verif()).await.unwrap();

    // Export : une ligne par réponse, journalisé, aucune valeur dans le journal.
    let csv = ent.frm_exporter(etab, dir, DIR, id).await.unwrap();
    assert_eq!(csv.lignes, 1);
    assert!(
        csv.contenu.starts_with("nom,prenom,classe,date,canal,"),
        "{}",
        csv.contenu
    );
    let (journal,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_frm_export WHERE formulaire_id = $1 AND lignes = 1 AND colonnes NOT LIKE '%Oui%'").bind(id).fetch_one(ent.pool_verif()).await.unwrap();
    assert_eq!(journal, 1);

    // Publication : seulement une fois le formulaire clos ; lue par la famille destinataire, jamais par un tiers.
    assert!(matches!(
        ent.frm_publier_resultats(etab, dir, DIR, id, true).await,
        Err(EntDbError::ConflitDossier(_))
    ));
    ent.frm_clore(etab, dir, DIR, id).await.unwrap();
    assert!(pas_trouve(ent.frm_resultats_publies(etab, lea, id).await));
    ent.frm_publier_resultats(etab, dir, DIR, id, true)
        .await
        .unwrap();
    // Un seul répondant : sous le seuil de publication, les agrégats sont masqués pour les familles.
    let vu = ent.frm_resultats_publies(etab, lea, id).await.unwrap();
    assert!(vu.repondants.is_none() && vu.questions[0].masque);
    assert!(ent
        .frm_resultats_a_lire(etab, lea)
        .await
        .unwrap()
        .iter()
        .any(|(i, _, _)| *i == id));
    assert!(pas_trouve(
        ent.frm_resultats_publies(etab, cast.parent_tom.user_id, id)
            .await
    ));
    ent.frm_publier_resultats(etab, dir, DIR, id, false)
        .await
        .unwrap();
    assert!(pas_trouve(ent.frm_resultats_publies(etab, lea, id).await));
    vider_fo23(&ent, etab).await;
}

#[tokio::test]
async fn fo6_formulaire_confidentiel_reserve_au_destinataire_et_c2() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let prof = cast.prof.user_id;
    vider_fo23(&ent, etab).await;
    let mut n = nf("Confidence", "collecte", "personne");
    n.confidentialite = Some("confidentiel".into());
    n.destinataire_confidentiel_user_id = Some(prof);
    let f = ent.frm_creer(etab, dir, DIR, n).await.unwrap();
    let s = ent
        .frm_ajouter_section(
            etab,
            dir,
            DIR,
            f.id,
            NouvelleSection {
                titre: "Ressenti".into(),
                aide: None,
            },
        )
        .await
        .unwrap();
    ent.frm_ajouter_question(etab, dir, DIR, f.id, nq(s, "oui_non", "Ça va ?", true))
        .await
        .unwrap();
    let mut sensible = nq(s, "oui_non", "Suivi particulier ?", false);
    sensible.sensibilite = Some("C2".into());
    ent.frm_ajouter_question(etab, dir, DIR, f.id, sensible)
        .await
        .unwrap();
    let c4b = classe_par_code(&ent, etab, "4B").await;
    ent.frm_definir_audience(
        etab,
        dir,
        DIR,
        f.id,
        vec![crit("inclure", "classe", Some(c4b))],
    )
    .await
    .unwrap();
    ent.frm_publier(etab, dir, DIR, f.id, None).await.unwrap();

    // L'auteur, même habilité `formulaires.gerer`, ne lit rien.
    assert!(pas_trouve(
        ent.frm_resultats(etab, dir, DIR, f.id, None).await
    ));
    assert!(pas_trouve(ent.frm_suivi(etab, dir, DIR, f.id).await));
    assert!(pas_trouve(ent.frm_exporter(etab, dir, DIR, f.id).await));

    // Le destinataire lit, sans la question C2 faute de `formulaires.valider`.
    let r = ent
        .frm_resultats(etab, prof, "prof", f.id, None)
        .await
        .unwrap();
    assert_eq!(r.questions.len(), 1);
    assert!(ent.frm_suivi(etab, prof, "prof", f.id).await.is_ok());
    let csv = ent.frm_exporter(etab, prof, "prof", f.id).await.unwrap();
    assert!(
        !csv.contenu.contains("Suivi particulier"),
        "{}",
        csv.contenu
    );
    vider_fo23(&ent, etab).await;
}
