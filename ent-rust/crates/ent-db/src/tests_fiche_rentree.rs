//! Socle 4, lot A8 « fiche de rentrée » contre la base locale (feature `labo`) ; sans `ENT_DATABASE_URL`, scénarios ignorés.
//!
//! | Règle | Test |
//! |---|---|
//! | ADM-63 une campagne ouverte par année ; une fiche par titulaire, tous ses enfants | `campagne_unique_et_fiches_par_titulaire` |
//! | ADM-64 réponse par section, envoi seulement une fois toutes les sections répondues | `parcours_de_la_famille` |
//! | ADM-65 traitement par le secrétariat, file, dispense | `traitement_par_le_secretariat` |
//! | Cloisonnement : la fiche d'un autre est introuvable ; un parent ne gère pas de campagne | `cloisonnement_et_droits` |
//! | D-342 un parent visé ensuite par une interdiction ne voit plus l'enfant, ne répond plus, ne reçoit plus de fiche | `parent_interdit_sans_fiche` |
//! | INS-38 un élève validé rejoint la campagne ouverte (fiche rouverte si un enfant s'ajoute) | `un_nouvel_enfant_rejoint_la_campagne` |
//! | INS-38 l'ajout d'un enfant garde les corrections non prises en compte et lève la dispense | `un_nouvel_enfant_garde_les_corrections`, `un_nouvel_enfant_leve_la_dispense` |
//! | La fiche suit la fusion de deux fiches personne, et la défusion | `la_fiche_suit_la_fusion_de_personnes` |
//! | À-faire de la famille : une tâche ouverte, fermée à l'envoi | `tache_de_l_a_faire_ouverte_puis_fermee` |

use super::*;
use crate::tests_agenda_ag0::labo;
use chrono::{TimeZone, Utc};
use ent_types::fiche_rentree::*;
use uuid::Uuid;

const ADM: &str = "administratif";
const PAR: &str = "parent";

fn t() -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 8, 20, 9, 0, 0).unwrap()
}

/// Année lointaine propre à chaque test (une plage de 600 ans par `rang`, tirage dans la plage pour les rejeux) : le
/// labo est partagé, une seule campagne ouverte par année.
fn annee(rang: u32) -> String {
    let debut = 3000 + rang * 600 + Uuid::new_v4().as_fields().0 % 600;
    format!("{debut}-{}", debut + 1)
}

fn saisie(annee: &str, sections: &[&str]) -> CampagneFicheSaisieDto {
    CampagneFicheSaisieDto {
        annee_scolaire: annee.into(),
        sections: sections.iter().map(|s| s.to_string()).collect(),
        message: Some("Merci de vérifier vos informations.".into()),
        cloture_prevue_le: None,
    }
}

fn reponse(etat: &str, remarque: Option<&str>) -> ReponseSectionDto {
    ReponseSectionDto {
        etat: etat.into(),
        remarque: remarque.map(str::to_string),
    }
}

/// Les parents du cast ont un lien ; on leur donne explicitement l'autorité parentale (le seed ne la fixe pas partout).
async fn titulaires(ent: &PgEnt, cast: &crate::seed::LaboCast) {
    for (eleve, user) in [
        (cast.eleve_lea_id, cast.parent_lea.user_id),
        (cast.eleve_tom_id, cast.parent_tom.user_id),
    ] {
        sqlx::query(
            "UPDATE ent_eleve_lien SET autorite_parentale = true
              WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3",
        )
        .bind(cast.etablissement_id)
        .bind(eleve)
        .bind(user)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    }
}

async fn fiche_de(ent: &PgEnt, etab: Uuid, user: Uuid, annee: &str) -> FicheRentreeDto {
    ent.mes_fiches_rentree_a(etab, user, PAR)
        .await
        .unwrap()
        .into_iter()
        .find(|f| f.annee_scolaire == annee)
        .expect("fiche du titulaire pour cette campagne")
}

#[tokio::test]
async fn campagne_unique_et_fiches_par_titulaire() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, adm) = (cast.etablissement_id, cast.administratif.user_id);
    titulaires(&ent, &cast).await;
    let an = annee(0);
    let c = ent
        .ouvrir_campagne_fiche_a(
            etab,
            adm,
            ADM,
            &saisie(&an, &["coordonnees", "urgence"]),
            t(),
        )
        .await
        .unwrap();
    assert_eq!(c.statut, "ouverte");
    assert_eq!(
        c.sections,
        vec!["coordonnees".to_string(), "urgence".to_string()]
    );
    assert!(
        c.nb_a_faire >= 2,
        "au moins les titulaires de Harry et de Draco"
    );
    let deux = ent
        .ouvrir_campagne_fiche_a(etab, adm, ADM, &saisie(&an, &["adresse"]), t())
        .await;
    assert!(
        matches!(deux, Err(EntDbError::Refus(RefusMetier::Conflit, _))),
        "une seule campagne ouverte par année"
    );
    let f = fiche_de(&ent, etab, cast.parent_lea.user_id, &an).await;
    assert_eq!(f.etat, "a_faire");
    assert!(f.enfants.iter().any(|e| e.eleve_id == cast.eleve_lea_id));
    assert_eq!(f.sections.len(), 2);
    assert!(f.sections.iter().all(|s| s.etat == "a_faire"));
    let close = ent
        .clore_campagne_fiche_a(etab, adm, ADM, c.id, t())
        .await
        .unwrap();
    assert_eq!(close.statut, "close");
    let encore = ent.clore_campagne_fiche_a(etab, adm, ADM, c.id, t()).await;
    assert!(matches!(
        encore,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
}

#[tokio::test]
async fn parcours_de_la_famille() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, adm, par) = (
        cast.etablissement_id,
        cast.administratif.user_id,
        cast.parent_lea.user_id,
    );
    titulaires(&ent, &cast).await;
    let an = annee(1);
    let c = ent
        .ouvrir_campagne_fiche_a(
            etab,
            adm,
            ADM,
            &saisie(&an, &["coordonnees", "urgence"]),
            t(),
        )
        .await
        .unwrap();
    let f = fiche_de(&ent, etab, par, &an).await;
    // Envoi refusé tant qu'une section n'a pas de réponse.
    let r = ent.envoyer_fiche_rentree_a(etab, par, PAR, f.id, t()).await;
    assert!(matches!(r, Err(EntDbError::Refus(RefusMetier::Conflit, _))));
    // « Rien n'a changé » ne porte pas de remarque ; une correction en exige une.
    let r = ent
        .repondre_section_fiche_a(
            etab,
            par,
            PAR,
            f.id,
            "coordonnees",
            &reponse("inchange", Some("x")),
            t(),
        )
        .await;
    assert!(matches!(
        r,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    let r = ent
        .repondre_section_fiche_a(
            etab,
            par,
            PAR,
            f.id,
            "urgence",
            &reponse("modifie", None),
            t(),
        )
        .await;
    assert!(matches!(
        r,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    let r = ent
        .repondre_section_fiche_a(
            etab,
            par,
            PAR,
            f.id,
            "urgence",
            &reponse("peut-etre", None),
            t(),
        )
        .await;
    assert!(matches!(
        r,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    // Une section qui n'est pas dans la campagne est introuvable.
    assert!(ent
        .repondre_section_fiche_a(
            etab,
            par,
            PAR,
            f.id,
            "assurance",
            &reponse("inchange", None),
            t()
        )
        .await
        .is_err());
    let apres = ent
        .repondre_section_fiche_a(
            etab,
            par,
            PAR,
            f.id,
            "coordonnees",
            &reponse("inchange", None),
            t(),
        )
        .await
        .unwrap();
    assert_eq!(apres.etat, "en_cours");
    ent.repondre_section_fiche_a(
        etab,
        par,
        PAR,
        f.id,
        "urgence",
        &reponse("modifie", Some("Nouveau numéro de ma sœur")),
        t(),
    )
    .await
    .unwrap();
    let envoyee = ent
        .envoyer_fiche_rentree_a(etab, par, PAR, f.id, t())
        .await
        .unwrap();
    assert_eq!(envoyee.etat, "envoyee");
    assert!(envoyee.envoyee_le.is_some());
    // Une fiche envoyée ne se modifie plus et ne s'envoie pas deux fois.
    let r = ent
        .repondre_section_fiche_a(
            etab,
            par,
            PAR,
            f.id,
            "coordonnees",
            &reponse("inchange", None),
            t(),
        )
        .await;
    assert!(matches!(r, Err(EntDbError::Refus(RefusMetier::Conflit, _))));
    let r = ent.envoyer_fiche_rentree_a(etab, par, PAR, f.id, t()).await;
    assert!(matches!(r, Err(EntDbError::Refus(RefusMetier::Conflit, _))));
    ent.clore_campagne_fiche_a(etab, adm, ADM, c.id, t())
        .await
        .unwrap();
}

#[tokio::test]
async fn traitement_par_le_secretariat() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, adm, par) = (
        cast.etablissement_id,
        cast.administratif.user_id,
        cast.parent_lea.user_id,
    );
    titulaires(&ent, &cast).await;
    let an = annee(2);
    let c = ent
        .ouvrir_campagne_fiche_a(etab, adm, ADM, &saisie(&an, &["coordonnees"]), t())
        .await
        .unwrap();
    let f = fiche_de(&ent, etab, par, &an).await;
    // Une fiche non envoyée ne se traite pas.
    let r = ent.traiter_fiche_rentree_a(etab, adm, ADM, f.id, t()).await;
    assert!(matches!(r, Err(EntDbError::Refus(RefusMetier::Conflit, _))));
    ent.repondre_section_fiche_a(
        etab,
        par,
        PAR,
        f.id,
        "coordonnees",
        &reponse("modifie", Some("Nouvelle adresse e-mail")),
        t(),
    )
    .await
    .unwrap();
    ent.envoyer_fiche_rentree_a(etab, par, PAR, f.id, t())
        .await
        .unwrap();
    let file = ent
        .file_fiches_rentree_a(etab, adm, ADM, c.id, Some("envoyee"))
        .await
        .unwrap();
    let ligne = file
        .iter()
        .find(|l| l.fiche_id == f.id)
        .expect("la fiche envoyée est dans la file");
    assert_eq!(ligne.nb_sections_modifiees, 1);
    assert!(ligne.nb_enfants >= 1);
    let d = ent
        .fiche_rentree_secretariat_a(etab, adm, ADM, f.id)
        .await
        .unwrap();
    assert_eq!(
        d.fiche.sections[0].remarque.as_deref(),
        Some("Nouvelle adresse e-mail")
    );
    ent.traiter_fiche_rentree_a(etab, adm, ADM, f.id, t())
        .await
        .unwrap();
    let encore = ent.traiter_fiche_rentree_a(etab, adm, ADM, f.id, t()).await;
    assert!(
        matches!(encore, Err(EntDbError::Refus(RefusMetier::Conflit, _))),
        "traitée une seule fois"
    );
    // Une fiche traitée ne se dispense pas ; une autre se dispense.
    let r = ent
        .dispenser_fiche_rentree_a(etab, adm, ADM, f.id, t())
        .await;
    assert!(matches!(r, Err(EntDbError::Refus(RefusMetier::Conflit, _))));
    let autre = ent
        .file_fiches_rentree_a(etab, adm, ADM, c.id, Some("a_faire"))
        .await
        .unwrap();
    let a_dispenser = autre.first().expect("une autre fiche est à faire").fiche_id;
    ent.dispenser_fiche_rentree_a(etab, adm, ADM, a_dispenser, t())
        .await
        .unwrap();
    let encore = ent
        .file_fiches_rentree_a(etab, adm, ADM, c.id, Some("dispensee"))
        .await
        .unwrap();
    assert!(encore.iter().any(|l| l.fiche_id == a_dispenser));
    ent.clore_campagne_fiche_a(etab, adm, ADM, c.id, t())
        .await
        .unwrap();
}

#[tokio::test]
async fn cloisonnement_et_droits() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, adm) = (cast.etablissement_id, cast.administratif.user_id);
    titulaires(&ent, &cast).await;
    let an = annee(3);
    // Un parent ne gère ni ne traite : refus avant tout effet.
    let r = ent
        .ouvrir_campagne_fiche_a(
            etab,
            cast.parent_lea.user_id,
            PAR,
            &saisie(&an, &["coordonnees"]),
            t(),
        )
        .await;
    assert!(matches!(r, Err(EntDbError::Forbidden)));
    let r = ent
        .campagnes_fiche_a(etab, cast.parent_lea.user_id, PAR)
        .await;
    assert!(matches!(r, Err(EntDbError::Forbidden)));
    // Formes refusées.
    for mauvaise in [
        saisie(&an, &[]),
        saisie(&an, &["inconnue"]),
        saisie(&an, &["adresse", "adresse"]),
        saisie("x", &["adresse"]),
        saisie("2026", &["adresse"]),
        saisie("2026/2027", &["adresse"]),
        saisie("2026-2028", &["adresse"]),
        saisie("02026-2027", &["adresse"]),
    ] {
        let r = ent
            .ouvrir_campagne_fiche_a(etab, adm, ADM, &mauvaise, t())
            .await;
        assert!(matches!(
            r,
            Err(EntDbError::Refus(RefusMetier::Invalide, _))
        ));
    }
    let c = ent
        .ouvrir_campagne_fiche_a(etab, adm, ADM, &saisie(&an, &["coordonnees"]), t())
        .await
        .unwrap();
    let f = fiche_de(&ent, etab, cast.parent_lea.user_id, &an).await;
    // Le parent d'un autre enfant ne voit ni ne touche cette fiche : introuvable, jamais « interdit ».
    let tom = cast.parent_tom.user_id;
    assert!(ent
        .mes_fiches_rentree_a(etab, tom, PAR)
        .await
        .unwrap()
        .iter()
        .all(|x| x.id != f.id));
    assert!(ent
        .repondre_section_fiche_a(
            etab,
            tom,
            PAR,
            f.id,
            "coordonnees",
            &reponse("inchange", None),
            t()
        )
        .await
        .is_err());
    assert!(ent
        .envoyer_fiche_rentree_a(etab, tom, PAR, f.id, t())
        .await
        .is_err());
    // Un compte qui n'est pas un parent n'a pas de fiche.
    assert!(matches!(
        ent.mes_fiches_rentree_a(etab, adm, ADM).await,
        Err(EntDbError::Forbidden)
    ));
    // Campagne close : plus de réponse.
    ent.clore_campagne_fiche_a(etab, adm, ADM, c.id, t())
        .await
        .unwrap();
    let r = ent
        .repondre_section_fiche_a(
            etab,
            cast.parent_lea.user_id,
            PAR,
            f.id,
            "coordonnees",
            &reponse("inchange", None),
            t(),
        )
        .await;
    assert!(matches!(r, Err(EntDbError::Refus(RefusMetier::Conflit, _))));
    // Une fiche ne se supprime pas.
    assert!(sqlx::query("DELETE FROM ent_fiche_rentree WHERE id = $1")
        .bind(f.id)
        .execute(ent.pool_verif())
        .await
        .is_err());
}

#[tokio::test]
async fn un_nouvel_enfant_rejoint_la_campagne() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, adm, par) = (
        cast.etablissement_id,
        cast.administratif.user_id,
        cast.parent_lea.user_id,
    );
    titulaires(&ent, &cast).await;
    let an = annee(4);
    let c = ent
        .ouvrir_campagne_fiche_a(etab, adm, ADM, &saisie(&an, &["coordonnees"]), t())
        .await
        .unwrap();
    let f = fiche_de(&ent, etab, par, &an).await;
    ent.repondre_section_fiche_a(
        etab,
        par,
        PAR,
        f.id,
        "coordonnees",
        &reponse("inchange", None),
        t(),
    )
    .await
    .unwrap();
    ent.envoyer_fiche_rentree_a(etab, par, PAR, f.id, t())
        .await
        .unwrap();
    // Un nouvel enfant du même titulaire (frère de Harry) est validé : la fiche s'étend et repart à faire.
    let frere = crate::tests_administratif_a0::eleve_neuf(&ent, etab, "Frere").await;
    sqlx::query(
        "INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, user_id, foyer_id, lien, autorite_parentale)
         VALUES ($1, $2, $3, $4, $5, 'mere', true)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(frere)
    .bind(par)
    .bind(cast.foyer_lea_id)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), etab)
        .await
        .unwrap();
    let n = crate::fiche_rentree::rejoindre_campagne_ouverte_tx(&mut tx, etab, frere, &an, t())
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert!(n >= 1, "au moins la fiche du titulaire commun");
    let apres = fiche_de(&ent, etab, par, &an).await;
    assert_eq!(apres.id, f.id, "la même fiche, pas une seconde");
    assert!(apres.enfants.iter().any(|e| e.eleve_id == frere));
    assert_eq!(
        apres.etat, "a_faire",
        "un enfant de plus : la famille reconfirme"
    );
    assert!(apres.sections.iter().all(|s| s.etat == "a_faire"));
    // Rejouer l'événement ne change rien.
    let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), etab)
        .await
        .unwrap();
    let rejeu = crate::fiche_rentree::rejoindre_campagne_ouverte_tx(&mut tx, etab, frere, &an, t())
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(rejeu, 0);
    // Aucune campagne ouverte pour une autre année : rien à faire.
    let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), etab)
        .await
        .unwrap();
    let autre = crate::fiche_rentree::rejoindre_campagne_ouverte_tx(
        &mut tx,
        etab,
        frere,
        "Z0000000000",
        t(),
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(autre, 0);
    ent.clore_campagne_fiche_a(etab, adm, ADM, c.id, t())
        .await
        .unwrap();
}

/// Titulaire neuf (compte parent) avec un premier enfant : rien n'est partagé avec les autres tests. (personne, compte)
async fn titulaire_neuf(ent: &PgEnt, etab: Uuid) -> (Uuid, Uuid) {
    let email = format!("fiche-{}@test.invalid", Uuid::new_v4().simple());
    let (personne, user) =
        crate::tests_administratif_a0::personne_avec_compte(ent, etab, "Fiche", &email).await;
    enfant_de(ent, etab, personne, "Aine").await;
    (personne, user)
}

async fn enfant_de(ent: &PgEnt, etab: Uuid, personne: Uuid, nom: &str) -> Uuid {
    let eleve = crate::tests_administratif_a0::eleve_neuf(ent, etab, nom).await;
    sqlx::query(
        "INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, personne_id, lien, autorite_parentale)
         VALUES ($1, $2, $3, $4, 'mere', true)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(eleve)
    .bind(personne)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    eleve
}

async fn rejoindre(ent: &PgEnt, etab: Uuid, eleve: Uuid, annee: &str) -> usize {
    let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), etab)
        .await
        .unwrap();
    let n = crate::fiche_rentree::rejoindre_campagne_ouverte_tx(&mut tx, etab, eleve, annee, t())
        .await
        .unwrap();
    tx.commit().await.unwrap();
    n
}

fn section<'a>(f: &'a FicheRentreeDto, code: &str) -> &'a SectionFicheDto {
    f.sections
        .iter()
        .find(|s| s.section == code)
        .expect("section demandée")
}

#[tokio::test]
async fn un_nouvel_enfant_garde_les_corrections() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, adm) = (cast.etablissement_id, cast.administratif.user_id);
    let (personne, user) = titulaire_neuf(&ent, etab).await;
    let an = annee(6);
    let c = ent
        .ouvrir_campagne_fiche_a(
            etab,
            adm,
            ADM,
            &saisie(&an, &["coordonnees", "urgence"]),
            t(),
        )
        .await
        .unwrap();
    let f = fiche_de(&ent, etab, user, &an).await;
    ent.repondre_section_fiche_a(
        etab,
        user,
        PAR,
        f.id,
        "coordonnees",
        &reponse("modifie", Some("Nouveau numéro")),
        t(),
    )
    .await
    .unwrap();
    ent.repondre_section_fiche_a(
        etab,
        user,
        PAR,
        f.id,
        "urgence",
        &reponse("inchange", None),
        t(),
    )
    .await
    .unwrap();
    ent.envoyer_fiche_rentree_a(etab, user, PAR, f.id, t())
        .await
        .unwrap();
    // Fiche envoyée, pas encore lue : la correction survit, seul « rien n'a changé » est à reconfirmer.
    let cadet = enfant_de(&ent, etab, personne, "Cadet").await;
    assert_eq!(rejoindre(&ent, etab, cadet, &an).await, 1);
    let apres = fiche_de(&ent, etab, user, &an).await;
    assert_eq!((apres.id, apres.etat.as_str()), (f.id, "a_faire"));
    assert_eq!(section(&apres, "coordonnees").etat, "modifie");
    assert_eq!(
        section(&apres, "coordonnees").remarque.as_deref(),
        Some("Nouveau numéro")
    );
    assert_eq!(section(&apres, "urgence").etat, "a_faire");
    // Fiche traitée : la correction est déjà saisie, tout est à reconfirmer.
    ent.repondre_section_fiche_a(
        etab,
        user,
        PAR,
        f.id,
        "urgence",
        &reponse("inchange", None),
        t(),
    )
    .await
    .unwrap();
    ent.envoyer_fiche_rentree_a(etab, user, PAR, f.id, t())
        .await
        .unwrap();
    ent.traiter_fiche_rentree_a(etab, adm, ADM, f.id, t())
        .await
        .unwrap();
    let benjamin = enfant_de(&ent, etab, personne, "Benjamin").await;
    assert_eq!(rejoindre(&ent, etab, benjamin, &an).await, 1);
    let apres = fiche_de(&ent, etab, user, &an).await;
    assert_eq!(apres.etat, "a_faire");
    assert!(apres
        .sections
        .iter()
        .all(|s| s.etat == "a_faire" && s.remarque.is_none()));
    ent.clore_campagne_fiche_a(etab, adm, ADM, c.id, t())
        .await
        .unwrap();
}

/// Personnes à qui la tâche ouverte de la fiche est adressée.
async fn destinataires(ent: &PgEnt, etab: Uuid, fiche: Uuid) -> Vec<Uuid> {
    sqlx::query_scalar(
        "SELECT d.personne_id FROM ent_afaire a
           JOIN ent_afaire_destinataire d ON d.etablissement_id = a.etablissement_id AND d.afaire_id = a.id
          WHERE a.etablissement_id = $1 AND a.nature_code = $2 AND a.objet_id = $3 AND a.etat = 'ouverte'
            AND d.retire_le IS NULL AND d.personne_id IS NOT NULL",
    )
    .bind(etab)
    .bind(crate::fiche_rentree::NATURE_FICHE_RENTREE)
    .bind(fiche)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap()
}

#[tokio::test]
async fn un_nouvel_enfant_leve_la_dispense() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, adm) = (cast.etablissement_id, cast.administratif.user_id);
    let (personne, user) = titulaire_neuf(&ent, etab).await;
    let an = annee(7);
    let c = ent
        .ouvrir_campagne_fiche_a(etab, adm, ADM, &saisie(&an, &["coordonnees"]), t())
        .await
        .unwrap();
    let f = fiche_de(&ent, etab, user, &an).await;
    ent.dispenser_fiche_rentree_a(etab, adm, ADM, f.id, t())
        .await
        .unwrap();
    assert!(
        destinataires(&ent, etab, f.id).await.is_empty(),
        "la dispense ferme la tâche"
    );
    let cadet = enfant_de(&ent, etab, personne, "Cadet").await;
    assert_eq!(rejoindre(&ent, etab, cadet, &an).await, 1);
    let apres = fiche_de(&ent, etab, user, &an).await;
    assert_eq!((apres.id, apres.etat.as_str()), (f.id, "a_faire"));
    assert_eq!(
        destinataires(&ent, etab, f.id).await,
        vec![personne],
        "la tâche est rouverte"
    );
    ent.clore_campagne_fiche_a(etab, adm, ADM, c.id, t())
        .await
        .unwrap();
}

#[tokio::test]
async fn la_fiche_suit_la_fusion_de_personnes() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, adm) = (cast.etablissement_id, cast.administratif.user_id);
    let (dir, role_dir) = (cast.direction.user_id, "direction");
    let (personne, user) = titulaire_neuf(&ent, etab).await;
    let an = annee(8);
    let c = ent
        .ouvrir_campagne_fiche_a(etab, adm, ADM, &saisie(&an, &["coordonnees"]), t())
        .await
        .unwrap();
    let f = fiche_de(&ent, etab, user, &an).await;
    // Doublon sans compte ni enfant : c'est lui que l'on garde, le compte et les liens le suivent.
    let gardee = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, prenom, source) VALUES ($1, $2, 'Gardee', 'Fiche', 'saisie')")
        .bind(gardee)
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let fusion = ent
        .fusionner_personnes_for_actor(etab, dir, role_dir, personne, gardee, "Doublon")
        .await
        .unwrap();
    // La famille retrouve sa fiche et peut répondre ; la tâche et la file du secrétariat visent la personne gardée.
    assert_eq!(fiche_de(&ent, etab, user, &an).await.id, f.id);
    assert_eq!(destinataires(&ent, etab, f.id).await, vec![gardee]);
    ent.repondre_section_fiche_a(
        etab,
        user,
        PAR,
        f.id,
        "coordonnees",
        &reponse("inchange", None),
        t(),
    )
    .await
    .unwrap();
    let file = ent
        .file_fiches_rentree_a(etab, adm, ADM, c.id, None)
        .await
        .unwrap();
    let lignes: Vec<_> = file.iter().filter(|l| l.fiche_id == f.id).collect();
    assert_eq!(lignes.len(), 1);
    assert_eq!(
        (lignes[0].personne_id, lignes[0].nom.as_str()),
        (gardee, "Gardee")
    );
    assert_eq!(
        ent.fiche_rentree_secretariat_a(etab, adm, ADM, f.id)
            .await
            .unwrap()
            .personne_id,
        gardee
    );
    // Un cadet rejoint la même fiche, pas une seconde.
    let cadet = enfant_de(&ent, etab, gardee, "Cadet").await;
    assert_eq!(rejoindre(&ent, etab, cadet, &an).await, 1);
    let mut miennes = ent.mes_fiches_rentree_a(etab, user, PAR).await.unwrap();
    // Les campagnes des autres tests du labo couvrent aussi cette famille.
    miennes.retain(|x| x.annee_scolaire == an);
    assert_eq!(miennes.iter().map(|x| x.id).collect::<Vec<_>>(), vec![f.id]);
    assert_eq!(miennes[0].enfants.len(), 2);
    assert_eq!(
        rejoindre(&ent, etab, cadet, &an).await,
        0,
        "rejeu sans effet"
    );
    // Défusion : la fiche et sa tâche reviennent à la personne d'origine.
    ent.defusionner_personnes_for_actor(etab, dir, role_dir, fusion.id)
        .await
        .unwrap();
    assert_eq!(fiche_de(&ent, etab, user, &an).await.id, f.id);
    assert_eq!(destinataires(&ent, etab, f.id).await, vec![personne]);
    ent.clore_campagne_fiche_a(etab, adm, ADM, c.id, t())
        .await
        .unwrap();
}

#[tokio::test]
async fn tache_de_l_a_faire_ouverte_puis_fermee() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, adm, par) = (
        cast.etablissement_id,
        cast.administratif.user_id,
        cast.parent_lea.user_id,
    );
    titulaires(&ent, &cast).await;
    let an = annee(5);
    let c = ent
        .ouvrir_campagne_fiche_a(etab, adm, ADM, &saisie(&an, &["coordonnees"]), t())
        .await
        .unwrap();
    let f = fiche_de(&ent, etab, par, &an).await;
    let ouvertes = |nature: &'static str, objet: Uuid| {
        let pool = ent.pool_verif();
        async move {
            let n: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM ent_afaire WHERE etablissement_id = $1 AND nature_code = $2 AND objet_id = $3 AND etat = 'ouverte'",
            )
            .bind(etab)
            .bind(nature)
            .bind(objet)
            .fetch_one(pool)
            .await
            .unwrap();
            n
        }
    };
    assert_eq!(
        ouvertes(crate::fiche_rentree::NATURE_FICHE_RENTREE, f.id).await,
        1,
        "une tâche pour le titulaire"
    );
    ent.repondre_section_fiche_a(
        etab,
        par,
        PAR,
        f.id,
        "coordonnees",
        &reponse("inchange", None),
        t(),
    )
    .await
    .unwrap();
    ent.envoyer_fiche_rentree_a(etab, par, PAR, f.id, t())
        .await
        .unwrap();
    assert_eq!(
        ouvertes(crate::fiche_rentree::NATURE_FICHE_RENTREE, f.id).await,
        0,
        "fermée à l'envoi"
    );
    ent.clore_campagne_fiche_a(etab, adm, ADM, c.id, t())
        .await
        .unwrap();
}

#[tokio::test]
async fn parent_interdit_sans_fiche() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, adm) = (cast.etablissement_id, cast.administratif.user_id);
    // Un élève hors des personas des autres tests, dont le parent n'a que cet enfant.
    let e = cast
        .eleves
        .iter()
        .rev()
        .find(|e| e.id != cast.eleve_lea_id && e.id != cast.eleve_tom_id)
        .unwrap();
    let par = e.parent.user_id;
    sqlx::query("UPDATE ent_eleve_lien SET autorite_parentale = true WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3")
        .bind(etab)
        .bind(e.id)
        .bind(par)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let an = annee(8);
    let c = ent
        .ouvrir_campagne_fiche_a(etab, adm, ADM, &saisie(&an, &["coordonnees"]), t())
        .await
        .unwrap();
    let f = fiche_de(&ent, etab, par, &an).await;
    assert!(f.enfants.iter().any(|x| x.eleve_id == e.id));

    let personne: Uuid = sqlx::query_scalar("SELECT personne_id FROM ent_eleve_lien WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3")
        .bind(etab)
        .bind(e.id)
        .bind(par)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let saisie_interdiction = crate::dossier_personnes::InterdictionSaisie {
        personne_id: Some(personne),
        objet: vec!["contact_eleve".into()],
        fondement: "decision_justice".into(),
        consigne: "Prévenir la direction".into(),
        ..Default::default()
    };
    let interdiction = ent
        .poser_interdiction_for_actor(
            etab,
            cast.direction.user_id,
            "direction",
            e.id,
            &saisie_interdiction,
        )
        .await
        .unwrap();
    let vues = ent.mes_fiches_rentree_a(etab, par, PAR).await.unwrap();
    assert!(
        vues.iter()
            .all(|x| x.enfants.iter().all(|y| y.eleve_id != e.id)),
        "l'enfant n'est plus visible"
    );
    assert!(
        vues.iter().all(|x| x.id != f.id),
        "fiche sans autre enfant : invisible"
    );
    assert!(ent
        .repondre_section_fiche_a(
            etab,
            par,
            PAR,
            f.id,
            "coordonnees",
            &reponse("inchange", None),
            t()
        )
        .await
        .is_err());
    assert!(ent
        .envoyer_fiche_rentree_a(etab, par, PAR, f.id, t())
        .await
        .is_err());
    // Sa tâche se ferme à la relecture suivante : pas de relance pour une fiche qu'il ne voit plus.
    let mut cx = ent.pool_verif().acquire().await.unwrap();
    crate::fiche_rentree::synchroniser_taches_tx(
        &mut cx,
        etab,
        &[f.id],
        None,
        crate::afaire::MotifClotureAfaire::DroitPerdu,
        t(),
    )
    .await
    .unwrap();
    drop(cx);
    let taches: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_afaire WHERE etablissement_id = $1 AND nature_code = $2 AND objet_id = $3 AND etat = 'ouverte'")
        .bind(etab)
        .bind(crate::fiche_rentree::NATURE_FICHE_RENTREE)
        .bind(f.id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(taches, 0);
    // Le secrétariat, lui, lit toujours la fiche entière.
    let sec = ent
        .fiche_rentree_secretariat_a(etab, adm, ADM, f.id)
        .await
        .unwrap();
    assert!(format!("{sec:?}").contains(&e.id.to_string()));
    ent.clore_campagne_fiche_a(etab, adm, ADM, c.id, t())
        .await
        .unwrap();

    // Nouvelle campagne pendant l'interdiction : aucune fiche pour ce parent.
    let an2 = annee(8);
    let c2 = ent
        .ouvrir_campagne_fiche_a(etab, adm, ADM, &saisie(&an2, &["coordonnees"]), t())
        .await
        .unwrap();
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_fiche_rentree f
           JOIN ent_fiche_rentree_enfant x ON x.etablissement_id = f.etablissement_id AND x.fiche_id = f.id
          WHERE f.etablissement_id = $1 AND f.campagne_id = $2 AND f.personne_id = $3 AND x.eleve_id = $4",
    )
    .bind(etab)
    .bind(c2.id)
    .bind(personne)
    .bind(e.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(n, 0);
    ent.clore_campagne_fiche_a(etab, adm, ADM, c2.id, t())
        .await
        .unwrap();
    ent.lever_interdiction_for_actor(
        etab,
        cast.direction.user_id,
        "direction",
        interdiction,
        "fin du test",
    )
    .await
    .unwrap();
    assert!(ent
        .mes_fiches_rentree_a(etab, par, PAR)
        .await
        .unwrap()
        .iter()
        .any(|x| x.id == f.id));
}
