//! Socle 27, palier G12 : fermeture réelle des accès après la sortie, retour de l'élève, effacement validé par deux
//! personnes et relu au dernier moment.

use super::*;
use crate::conservation_moteur::{GelSaisie, MotifGel};
use crate::conservation_ports_ent::PortsSortieEnt;
use crate::conservation_sortie::DatesFermeture;
use crate::seed::LaboEleve;
use chrono::{Days, Months, NaiveDate};
use domain_eleve::{ChangeStatus, EleveStatus, SortirEleve};
use uuid::Uuid;

const DIR: &str = "direction";
const ADM: &str = "administratif";

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    Some(crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await)
}

async fn n(ent: &PgEnt, sql: &str, etab: Uuid, a: Uuid, b: Uuid) -> i64 {
    sqlx::query_scalar(sql)
        .bind(etab)
        .bind(a)
        .bind(b)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap_or_else(|e| panic!("{sql} : {e}"))
}

fn neville(cast: &LaboCast) -> LaboEleve {
    cast.eleves
        .iter()
        .find(|e| e.prenom == "Neville" && e.compte.is_some())
        .expect("Neville a un compte")
        .clone()
}

async fn sortir(ent: &PgEnt, cast: &LaboCast, eleve: Uuid, le: NaiveDate) {
    ent.sortir(SortirEleve {
        etablissement_id: cast.etablissement_id,
        eleve_id: eleve,
        date_sortie: le,
        motif_sortie: Some("demenagement".into()),
        actor_user_id: Some(cast.administratif.user_id.to_string()),
    })
    .await
    .expect("sortie");
}

/// Écrit une notification sans passer par la brique, comme un émetteur ancien ; vrai si elle a été créée.
async fn notifier_brut(ent: &PgEnt, etab: Uuid, eleve: Uuid, user: Uuid, kind: &str) -> bool {
    sqlx::query(
        "INSERT INTO ent_notification (id, etablissement_id, destinataire_user_id, eleve_id, kind, titre, corps, source_event_id)
         VALUES ($1, $2, $3, $4, $5, 't', 'c', $1)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(user)
    .bind(eleve)
    .bind(kind)
    .execute(ent.pool_verif())
    .await
    .unwrap()
    .rows_affected()
        == 1
}

const COMPTE: &str = "SELECT count(*) FROM ent_eleve_compte WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3";
const ADHESION: &str =
    "SELECT count(*) FROM ent_membership WHERE etablissement_id = $1 AND user_id = $3 AND etat = 'ouvert' AND $2::uuid IS NOT NULL";
const ESPACE: &str = "SELECT count(*) FROM ent_eleve_lien_famille WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3";
const LIEN: &str = "SELECT count(*) FROM ent_eleve_lien WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3";
const AVIS: &str = "SELECT count(*) FROM ent_notification
     WHERE etablissement_id = $1 AND eleve_id = $2 AND destinataire_user_id = $3 AND kind = 'sortie_acces'";

#[tokio::test]
async fn g12_fermeture_apres_delai_puis_retour() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let e = neville(&cast);
    let (compte, parent) = (e.compte.as_ref().unwrap().user_id, e.parent.user_id);
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let ports = PortsSortieEnt::new(ent.pool().clone());
    sortir(&ent, &cast, e.id, jour).await;

    // Réglage par défaut (trois mois) : tout reste ouvert, la famille et l'élève sont prévenus.
    assert_eq!(n(&ent, COMPTE, etab, e.id, compte).await, 1);
    assert_eq!(n(&ent, ESPACE, etab, e.id, parent).await, 1);
    assert_eq!(
        n(&ent, AVIS, etab, e.id, compte).await,
        1,
        "l'élève est prévenu"
    );
    assert_eq!(
        n(&ent, AVIS, etab, e.id, parent).await,
        1,
        "la famille est prévenue"
    );
    let vue = ent
        .sorties_acces(etab, cast.direction.user_id, DIR)
        .await
        .unwrap();
    let s = &vue
        .iter()
        .find(|s| s.sortie.eleve_id == e.id)
        .unwrap()
        .sortie;
    let ferme = jour.checked_add_months(Months::new(3)).unwrap();
    assert_eq!((s.acces_ferme_le, s.famille_ferme_le), (ferme, Some(ferme)));

    // Dès la sortie : plus d'avis du quotidien aux proches, même par un émetteur direct. L'argent et le personnel, si.
    assert!(!notifier_brut(&ent, etab, e.id, parent, "cahier.devoir").await);
    assert!(!notifier_brut(&ent, etab, e.id, compte, "cahier.devoir").await);
    assert!(notifier_brut(&ent, etab, e.id, parent, "facture.emise").await);
    assert!(notifier_brut(&ent, etab, e.id, cast.cpe.user_id, "cahier.devoir").await);

    // La veille de l'échéance : rien. Le jour dit : tout se ferme, sans toucher au lien ni aux factures.
    ent.conservation_executer_sorties(etab, ferme - Days::new(1), &ports)
        .await
        .unwrap();
    assert_eq!(n(&ent, COMPTE, etab, e.id, compte).await, 1);
    for _ in 0..2 {
        ent.conservation_executer_sorties(etab, ferme, &ports)
            .await
            .unwrap();
    }
    assert_eq!(n(&ent, COMPTE, etab, e.id, compte).await, 0);
    assert_eq!(n(&ent, ADHESION, etab, e.id, compte).await, 0);
    assert_eq!(
        n(&ent, ESPACE, etab, e.id, parent).await,
        0,
        "espace famille fermé"
    );
    assert_eq!(
        n(&ent, LIEN, etab, e.id, parent).await,
        1,
        "le lien de responsabilité demeure"
    );
    assert_eq!(
        n(&ent, ADHESION, etab, e.id, parent).await,
        1,
        "le compte du parent demeure (factures, autres enfants)"
    );

    // Retour de l'élève par un chemin ordinaire : tout se rouvre sans geste supplémentaire.
    ent.change_status(ChangeStatus {
        etablissement_id: etab,
        eleve_id: e.id,
        nouveau_status: EleveStatus::Actif,
        actor_user_id: Some(cast.administratif.user_id.to_string()),
    })
    .await
    .expect("retour");
    ent.tache_conformite_etablissement(etab).await.unwrap();
    assert_eq!(n(&ent, COMPTE, etab, e.id, compte).await, 1);
    assert_eq!(n(&ent, ADHESION, etab, e.id, compte).await, 1);
    assert_eq!(n(&ent, ESPACE, etab, e.id, parent).await, 1);
    assert!(notifier_brut(&ent, etab, e.id, parent, "cahier.devoir").await);
    assert_eq!(
        n(&ent, AVIS, etab, e.id, parent).await,
        2,
        "le maintien de l'accès est annoncé"
    );
}

#[tokio::test]
async fn g12_un_autre_role_garde_son_compte() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let e = neville(&cast);
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let compte = e.compte.as_ref().unwrap().user_id;
    // Ancien élève devenu surveillant : le même compte sert aux deux.
    sqlx::query(
        "UPDATE ent_membership SET role = 'personnel' WHERE etablissement_id = $1 AND user_id = $2",
    )
    .bind(etab)
    .bind(compte)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sortir(&ent, &cast, e.id, jour).await;
    let ports = PortsSortieEnt::new(ent.pool().clone());
    ent.conservation_executer_sorties(etab, jour + Months::new(3), &ports)
        .await
        .unwrap();
    assert_eq!(
        n(&ent, COMPTE, etab, e.id, compte).await,
        0,
        "plus d'accès au dossier d'élève"
    );
    assert_eq!(
        n(&ent, ADHESION, etab, e.id, compte).await,
        1,
        "le rôle de surveillant demeure"
    );
}

#[tokio::test]
async fn g12_dates_choisies_a_la_main() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let e = neville(&cast);
    let (compte, parent) = (e.compte.as_ref().unwrap().user_id, e.parent.user_id);
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    sortir(&ent, &cast, e.id, jour).await;

    let maintenant = DatesFermeture {
        eleve: jour,
        famille: Some(jour),
    };
    assert!(ent
        .sortie_choisir_dates(etab, cast.prof.user_id, "prof", e.id, maintenant, "motif")
        .await
        .is_err());
    assert!(ent
        .sorties_acces(etab, cast.prof.user_id, "prof")
        .await
        .is_err());
    assert!(
        ent.sortie_choisir_dates(etab, dir, DIR, e.id, maintenant, " ")
            .await
            .is_err(),
        "motif exigé"
    );
    let hier = DatesFermeture {
        eleve: jour - Days::new(1),
        famille: None,
    };
    assert!(ent
        .sortie_choisir_dates(etab, dir, DIR, e.id, hier, "avant la sortie")
        .await
        .is_err());

    let s = ent
        .sortie_choisir_dates(etab, dir, DIR, e.id, maintenant, "demande de la famille")
        .await
        .unwrap();
    assert!(s.compte_desactive && s.famille_fermee && s.dates_manuelles);
    assert_eq!(n(&ent, COMPTE, etab, e.id, compte).await, 0);
    assert_eq!(n(&ent, ESPACE, etab, e.id, parent).await, 0);

    // Prolonger rouvre ; sans date, la famille garde son accès.
    let plus_tard = DatesFermeture {
        eleve: jour + Days::new(30),
        famille: None,
    };
    let s = ent
        .sortie_choisir_dates(etab, dir, DIR, e.id, plus_tard, "dossier à récupérer")
        .await
        .unwrap();
    assert!(!s.compte_desactive && !s.famille_fermee);
    assert_eq!(n(&ent, COMPTE, etab, e.id, compte).await, 1);
    assert_eq!(n(&ent, ESPACE, etab, e.id, parent).await, 1);
    assert!(
        !notifier_brut(&ent, etab, e.id, parent, "cahier.devoir").await,
        "les avis quotidiens restent arrêtés"
    );
}

#[tokio::test]
async fn g12_un_depart_a_venir_annule_ne_ferme_rien() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let e = neville(&cast);
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    sortir(&ent, &cast, e.id, jour + Days::new(20)).await;
    ent.change_status(ChangeStatus {
        etablissement_id: etab,
        eleve_id: e.id,
        nouveau_status: EleveStatus::Actif,
        actor_user_id: Some(cast.administratif.user_id.to_string()),
    })
    .await
    .expect("départ annulé");
    ent.tache_conformite_etablissement(etab).await.unwrap();
    let ports = PortsSortieEnt::new(ent.pool().clone());
    ent.conservation_executer_sorties(etab, jour + Months::new(12), &ports)
        .await
        .unwrap();
    let compte = e.compte.as_ref().unwrap().user_id;
    assert_eq!(n(&ent, COMPTE, etab, e.id, compte).await, 1);
    assert_eq!(n(&ent, ESPACE, etab, e.id, e.parent.user_id).await, 1);
}

// ───────────────────────── Effacement ─────────────────────────

async fn demande(ent: &PgEnt, cast: &LaboCast, eleve: Uuid, droit: &'static str) -> Uuid {
    let etab = cast.etablissement_id;
    let j = ent.aujourdhui_etablissement(etab).await.unwrap();
    ent.droits_saisir_au_guichet(
        etab,
        cast.direction.user_id,
        DIR,
        crate::droits_demandes::SaisieDemande {
            canal: "courrier",
            recue_le: j,
            demandeur_compte_id: None,
            demandeur_personne_id: None,
            demandeur_nom_saisi: Some("Famille Londubat"),
            demandeur_contact: Some("courrier postal"),
            qualite: "soi_meme",
            sujet_type: "eleve",
            sujet_id: Some(eleve),
            sujet_nom_saisi: None,
            droits: &[droit],
            perimetre_texte: Some("photos de l'élève"),
            perimetre_du: None,
            perimetre_au: None,
        },
    )
    .await
    .expect("saisie")
    .id
}

async fn accorder(ent: &PgEnt, cast: &LaboCast, demande: Uuid) {
    sqlx::query(
        "UPDATE rgp_demande_droit SET decision = 'accorde', decide_le = now(), decide_par_compte_id = $2,
                motif_code = 'art17', motif_texte = 'décision de la direction'
          WHERE demande_id = $1 AND droit = 'effacement'",
    )
    .bind(demande)
    .bind(cast.direction.user_id)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    for u in [&cast.direction, &cast.administratif] {
        sqlx::query(
            "INSERT INTO ent_personne (etablissement_id, nom, prenom, user_id)
             SELECT $1, 'Labo', 'Agent', $2
              WHERE NOT EXISTS (SELECT 1 FROM ent_personne WHERE etablissement_id = $1 AND user_id = $2)",
        )
        .bind(cast.etablissement_id)
        .bind(u.user_id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    }
}

async fn photo(ent: &PgEnt, etab: Uuid, eleve: Uuid) {
    sqlx::query(
        "INSERT INTO ent_eleve_photo (id, etablissement_id, eleve_id, object_key, mime, taille_octets, source, statut)
         VALUES ($1, $2, $3, $2::text || '/trombi/' || $3::text || '/' || $1::text, 'image/jpeg', 7, 'etablissement', 'proposee')",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(eleve)
    .execute(ent.pool_verif())
    .await
    .unwrap();
}

const PHOTOS: &str =
    "SELECT count(*) FROM ent_eleve_photo WHERE etablissement_id = $1 AND eleve_id = $2 AND $3::uuid IS NOT NULL";

#[tokio::test]
async fn g12_effacement_prepare_puis_valide_par_une_autre_personne() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, adm) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.administratif.user_id,
    );
    let (vise, autre) = (cast.eleve_tom_id, cast.eleve_lea_id);
    photo(&ent, etab, vise).await;
    photo(&ent, etab, autre).await;
    let d = demande(&ent, &cast, vise, "effacement").await;
    let codes = vec!["eleve_photo".to_string()];
    assert!(
        ent.effacement_preparer(etab, adm, ADM, d, &codes)
            .await
            .is_err(),
        "droit pas encore accordé"
    );
    accorder(&ent, &cast, d).await;

    let v = ent.effacement_dossier(etab, adm, ADM, d).await.unwrap();
    assert!(
        v.blocage.is_none()
            && v.propositions
                .iter()
                .any(|p| p.code == "eleve_photo" && p.nombre == 1)
    );
    assert!(ent
        .effacement_dossier(etab, cast.prof.user_id, "prof", d)
        .await
        .is_err());
    assert!(ent
        .effacement_preparer(etab, adm, ADM, d, &["bulletins".to_string()])
        .await
        .is_err());

    // Une préparation annulée n'efface rien.
    ent.effacement_preparer(etab, adm, ADM, d, &codes)
        .await
        .unwrap();
    ent.effacement_annuler(etab, adm, ADM, d, "erreur de saisie")
        .await
        .unwrap();
    assert!(
        ent.effacement_valider(etab, dir, DIR, d).await.is_err(),
        "rien à valider"
    );

    // Celui qui prépare ne valide pas, quel que soit son droit.
    ent.effacement_preparer(etab, dir, DIR, d, &codes)
        .await
        .unwrap();
    assert!(
        !ent.effacement_dossier(etab, dir, DIR, d)
            .await
            .unwrap()
            .peut_valider
    );
    assert!(ent.effacement_valider(etab, dir, DIR, d).await.is_err());
    ent.effacement_annuler(etab, dir, DIR, d, "reprise par le secrétariat")
        .await
        .unwrap();

    let v = ent
        .effacement_preparer(etab, adm, ADM, d, &codes)
        .await
        .unwrap();
    assert!(!v.peut_valider && v.peut_annuler);
    assert!(
        ent.effacement_valider(etab, adm, ADM, d).await.is_err(),
        "le secrétariat n'arbitre pas"
    );
    ent.tache_conformite_etablissement(etab).await.unwrap();
    assert_eq!(
        n(&ent, PHOTOS, etab, vise, vise).await,
        1,
        "la tâche n'exécute rien sans validation"
    );

    let v = ent.effacement_valider(etab, dir, DIR, d).await.unwrap();
    assert!(v
        .lignes
        .iter()
        .any(|l| l.etat == "execute" && l.valide_par.is_some()));
    assert_eq!(n(&ent, PHOTOS, etab, vise, vise).await, 0);
    assert_eq!(
        n(&ent, PHOTOS, etab, autre, autre).await,
        1,
        "l'autre élève n'est pas touché"
    );
    // Hors de cet effacement, une photo ne se supprime toujours pas.
    assert!(
        sqlx::query("DELETE FROM ent_eleve_photo WHERE eleve_id = $1")
            .bind(autre)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn g12_un_gel_ou_une_autre_demande_arrete_l_effacement_apres_la_preparation() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, adm) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.administratif.user_id,
    );
    let vise = cast.eleve_tom_id;
    let codes = vec!["eleve_photo".to_string()];
    photo(&ent, etab, vise).await;
    let d = demande(&ent, &cast, vise, "effacement").await;
    accorder(&ent, &cast, d).await;
    ent.effacement_preparer(etab, adm, ADM, d, &codes)
        .await
        .unwrap();

    // Le gel de l'élève, posé après la préparation, protège ses photos.
    let j = ent.aujourdhui_etablissement(etab).await.unwrap();
    let gel = ent
        .conservation_geler(
            etab,
            dir,
            DIR,
            GelSaisie {
                objet_type: "eleve".into(),
                objet_id: vise,
                motif: MotifGel::Contentieux,
                reference_id: None,
                note: Some("litige en cours".into()),
                revue_le: j + Days::new(30),
            },
        )
        .await
        .unwrap();
    let v = ent.effacement_valider(etab, dir, DIR, d).await.unwrap();
    assert!(v.blocage.is_some() && v.lignes.iter().all(|l| l.etat == "refuse"));
    assert_eq!(n(&ent, PHOTOS, etab, vise, vise).await, 1);
    ent.conservation_lever_gel(etab, dir, DIR, gel.id, "litige clos")
        .await
        .unwrap();

    // Une demande d'accès ouverte entre-temps : on ne détruit pas ce qu'elle réclame.
    ent.effacement_preparer(etab, adm, ADM, d, &codes)
        .await
        .unwrap();
    let acces = demande(&ent, &cast, vise, "acces").await;
    let v = ent.effacement_valider(etab, dir, DIR, d).await.unwrap();
    assert!(v.blocage.is_some());
    assert_eq!(n(&ent, PHOTOS, etab, vise, vise).await, 1);
    assert_ne!(acces, d);
}

/// Un gel posé pendant une destruction attend sa fin : il n'est jamais accepté sur une donnée en cours d'effacement.
#[tokio::test]
async fn g12_le_gel_et_la_destruction_ne_se_croisent_pas() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let mut destruction = ent.pool_verif().begin().await.unwrap();
    sqlx::query("SELECT cons_verrou_destruction($1)")
        .bind(etab)
        .execute(&mut *destruction)
        .await
        .unwrap();
    let gel = |id: Uuid| {
        sqlx::query(
            "INSERT INTO cons_gel (id, etablissement_id, objet_type, objet_id, motif, pose_origine, reference_id, revue_le)
             VALUES ($1, $2, 'eleve', $3, 'demande_droit', 'systeme', $1, ent_aujourdhui_etab($2) + 30)",
        )
        .bind(id)
        .bind(etab)
        .bind(Uuid::new_v4())
    };
    let mut pose = ent.pool_verif().begin().await.unwrap();
    sqlx::query("SET LOCAL lock_timeout = '300ms'")
        .execute(&mut *pose)
        .await
        .unwrap();
    let e = gel(Uuid::new_v4())
        .execute(&mut *pose)
        .await
        .expect_err("le gel attend");
    assert_eq!(
        e.as_database_error().and_then(|d| d.code()).as_deref(),
        Some("55P03"),
        "{e}"
    );
    pose.rollback().await.unwrap();
    destruction.commit().await.unwrap();
    gel(Uuid::new_v4())
        .execute(ent.pool_verif())
        .await
        .expect("le gel passe ensuite");
}

/// Effacer les avis de la vie quotidienne ne détruit jamais la preuve que la famille a été avertie d'une absence ou d'un
/// passage à l'infirmerie, ni un avis d'argent, ni une nature que personne n'a déclarée effaçable.
#[tokio::test]
async fn g12_l_effacement_des_avis_garde_absences_sante_et_argent() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, adm) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.administratif.user_id,
    );
    let (vise, parent) = (cast.eleve_tom_id, cast.parent_tom.user_id);
    const UN: &str = "SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND eleve_id = $2 AND destinataire_user_id = $3 AND kind = ";
    let gardes = [
        "absence_constatee",
        "vie_scolaire.absence_inquietante",
        "retard",
        "sante.passage_infirmerie",
        "infirmerie_passage",
        "accueil_sortie",
        "regie",
        "postbac_bts",
        "facture.emise",
        "nature_inconnue",
    ];
    for k in gardes
        .iter()
        .chain(&["annonce", "rdv_pris", "travail_retire"])
    {
        assert!(notifier_brut(&ent, etab, vise, parent, k).await, "{k}");
    }
    let mut avant = Vec::new();
    for k in gardes {
        avant.push(n(&ent, &format!("{UN}'{k}'"), etab, vise, parent).await);
    }
    let d = demande(&ent, &cast, vise, "effacement").await;
    accorder(&ent, &cast, d).await;
    ent.effacement_preparer(etab, adm, ADM, d, &["eleve_notifications".to_string()])
        .await
        .unwrap();
    let v = ent.effacement_valider(etab, dir, DIR, d).await.unwrap();
    assert!(v.lignes.iter().all(|l| l.etat == "execute"));
    for (k, nb) in gardes.into_iter().zip(avant) {
        assert_eq!(
            n(&ent, &format!("{UN}'{k}'"), etab, vise, parent).await,
            nb,
            "{k} se conserve"
        );
    }
    for k in ["annonce", "rdv_pris", "travail_retire"] {
        assert_eq!(
            n(&ent, &format!("{UN}'{k}'"), etab, vise, parent).await,
            0,
            "{k} est effacé"
        );
    }
}

#[tokio::test]
async fn b5_un_role_inconnu_est_refuse_par_la_base() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let r =
        sqlx::query("UPDATE ent_membership SET role = 'surveillant' WHERE etablissement_id = $1")
            .bind(cast.etablissement_id)
            .execute(ent.pool_verif())
            .await;
    assert!(r.is_err(), "rôle hors liste refusé");
}
