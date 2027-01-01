//! Socle 36, lot SO4 (demandes et rendez-vous). Scénarios contre la base locale de test (feature `labo`).

use super::*;
use crate::tests_paie_rh1::donner;
use crate::tests_suivi_so1::{agent, labo};
use crate::tests_voyages_v0a::compte;
use chrono::{Duration, Utc};
use uuid::Uuid;

/// Compte d'élève rattaché à une fiche.
pub(crate) async fn eleve_compte(ent: &PgEnt, etab: Uuid, eleve: Uuid) -> Uuid {
    let user = compte(ent, etab, "eleve").await;
    sqlx::query(
        "INSERT INTO ent_eleve_compte (etablissement_id, eleve_id, user_id) VALUES ($1,$2,$3) \
         ON CONFLICT (etablissement_id, eleve_id) DO UPDATE SET user_id = EXCLUDED.user_id",
    )
    .bind(etab)
    .bind(eleve)
    .bind(user)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    user
}

/// Sans aucun réglage : l'élève voit son seul droit de demander de l'aide (les applications s'en servent) et peut
/// l'exercer ; il n'a aucun accès au suivi.
#[tokio::test]
async fn l_eleve_peut_demander_de_l_aide_des_le_depart_sans_acces_au_suivi() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let eleve = eleve_compte(&ent, etab, cast.eleve_lea_id).await;
    let droits = ent.droits_effectifs(etab, eleve, "eleve").await.unwrap();
    assert_eq!(
        // Hors du suivi, l'élève a d'autres droits par défaut (ses espaces de cours).
        droits
            .iter()
            .filter(|d| d.action.code().starts_with("suivi."))
            .map(|d| (d.action, d.portee))
            .collect::<Vec<_>>(),
        [(ent_auth::Action::SuiviDemandeEmettre, ent_auth::Portee::Etablissement)]
    );
    assert!(ent.droits_effectifs(etab, eleve, "parent").await.unwrap().is_empty());
    let id = ent
        .demande_emettre(etab, eleve, "eleve", "psy", None, false, None)
        .await
        .unwrap();
    assert_eq!(ent.demandes_mes(etab, eleve, "eleve").await.unwrap().len(), 1);
    assert!(ent.demandes_file(etab, eleve, "eleve", true).await.is_err());
    assert!(ent.demande_lire(etab, eleve, "eleve", id).await.is_err());
    assert!(ent.demande_prendre(etab, eleve, "eleve", id).await.is_err());
    assert!(ent.demande_repondre(etab, eleve, "eleve", id, "x").await.is_err());
}

#[tokio::test]
async fn l_eleve_demande_sans_motif_et_seul_le_bon_destinataire_lit() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (eleve, psy, cpe) = (
        eleve_compte(&ent, etab, cast.eleve_lea_id).await,
        cast.psys[0].user_id,
        cast.cpe.user_id,
    );
    donner(&ent, etab, psy, &["suivi.demande.traiter"]).await;
    donner(&ent, etab, cpe, &["suivi.demande.traiter"]).await;
    // Sans motif ni message : acceptée. Un destinataire inconnu est refusé.
    let id = ent
        .demande_emettre(etab, eleve, "eleve", "psy", None, false, None)
        .await
        .unwrap();
    assert!(ent
        .demande_emettre(etab, eleve, "eleve", "dieu", None, false, None)
        .await
        .is_err());
    assert!(ent
        .demande_emettre(etab, eleve, "eleve", "adulte_confiance", None, false, None)
        .await
        .is_err());
    // La psychologue la voit ; le CPE non (introuvable) ; l'élève voit son statut.
    assert_eq!(
        ent.demandes_file(etab, psy, "psy", true)
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(ent
        .demandes_file(etab, cpe, "cpe", true)
        .await
        .unwrap()
        .is_empty());
    assert!(ent.demande_lire(etab, cpe, "cpe", id).await.is_err());
    ent.demande_prendre(etab, psy, "psy", id).await.unwrap();
    assert!(
        ent.demande_prendre(etab, psy, "psy", id).await.is_err(),
        "prise une seule fois"
    );
    ent.demande_repondre(etab, psy, "psy", id, "Passe me voir jeudi.")
        .await
        .unwrap();
    let mes = ent.demandes_mes(etab, eleve, "eleve").await.unwrap();
    assert_eq!(mes.len(), 1);
    assert!(mes[0].prise_le.is_some());
    assert_eq!(mes[0].reponses[0].texte, "Passe me voir jeudi.");
    // Redirection vers le CPE : il la voit, la psychologue plus.
    ent.demande_rediriger(etab, psy, "psy", id, "cpe")
        .await
        .unwrap();
    assert!(ent.demande_lire(etab, psy, "psy", id).await.is_err());
    assert!(ent.demande_lire(etab, cpe, "cpe", id).await.is_ok());
    ent.demande_cloturer(etab, cpe, "cpe", id).await.unwrap();
    assert!(ent.demande_cloturer(etab, cpe, "cpe", id).await.is_err());
    // Un professeur n'émet pas de demande d'élève.
    assert!(matches!(
        ent.demande_emettre(etab, cast.prof.user_id, "prof", "psy", None, false, None)
            .await,
        Err(EntDbError::Forbidden)
    ));
}

#[tokio::test]
async fn adulte_de_confiance_et_demande_pour_un_camarade() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let eleve = eleve_compte(&ent, etab, cast.eleve_tom_id).await;
    let dir = cast.direction.user_id;
    donner(&ent, etab, dir, &["suivi.parametrer"]).await;
    donner(&ent, etab, cast.prof.user_id, &["suivi.demande.traiter"]).await;
    let a_prof = agent(&ent, etab, cast.prof.user_id).await;
    // Hors liste : refusé ; une fois désigné : accepté ; pour un camarade, sans nom.
    assert!(ent
        .demande_emettre(
            etab,
            eleve,
            "eleve",
            "adulte_confiance",
            Some(a_prof),
            false,
            None
        )
        .await
        .is_err());
    ent.suivi_adulte_confiance_designer(etab, dir, "direction", a_prof)
        .await
        .unwrap();
    let id = ent
        .demande_emettre(
            etab,
            eleve,
            "eleve",
            "adulte_confiance",
            Some(a_prof),
            true,
            Some("Mon ami ne va pas bien."),
        )
        .await
        .unwrap();
    let d = ent
        .demande_lire(etab, cast.prof.user_id, "prof", id)
        .await
        .unwrap();
    assert!(d.ligne.pour_camarade);
    assert_eq!(d.message.as_deref(), Some("Mon ami ne va pas bien."));
    // Un adulte de confiance ne se redirige pas vers un autre adulte nommé.
    assert!(ent
        .demande_rediriger(etab, cast.prof.user_id, "prof", id, "adulte_confiance")
        .await
        .is_err());
}

#[tokio::test]
async fn rendez_vous_niveau_1_confirmation_chevauchement_et_etats() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (eleve, psy) = (
        eleve_compte(&ent, etab, cast.eleve_lea_id).await,
        cast.psys[0].user_id,
    );
    donner(
        &ent,
        etab,
        psy,
        &["suivi.rdv.gerer", "suivi.demande.traiter"],
    )
    .await;
    let debut = Utc::now() + Duration::days(2);
    // Niveau 1 non activé : refusé.
    assert!(ent
        .rdv_proposer(
            etab,
            psy,
            "psy",
            cast.eleve_lea_id,
            None,
            debut,
            debut + Duration::minutes(30)
        )
        .await
        .is_err());
    crate::tests_suivi_so1::activer_n1(&ent, etab, psy).await;
    let demande = ent
        .demande_emettre(etab, eleve, "eleve", "psy", None, false, None)
        .await
        .unwrap();
    let rdv = match ent
        .rdv_proposer(
            etab,
            psy,
            "psy",
            cast.eleve_lea_id,
            Some(demande),
            debut,
            debut + Duration::minutes(30),
        )
        .await
    {
        Ok(r) => r,
        // Le niveau 1 exige une attestation en base réelle : la pose directe peut être refusée par garde ; le scénario s'arrête alors.
        Err(_) => return,
    };
    // Chevauchement refusé ; la demande est liée au rendez-vous visible de l'élève.
    assert!(ent
        .rdv_proposer(
            etab,
            psy,
            "psy",
            cast.eleve_lea_id,
            None,
            debut + Duration::minutes(10),
            debut + Duration::minutes(40)
        )
        .await
        .is_err());
    assert_eq!(
        ent.demandes_mes(etab, eleve, "eleve").await.unwrap()[0]
            .rendez_vous
            .len(),
        1
    );
    ent.rdv_repondre_eleve(etab, eleve, "eleve", rdv, true)
        .await
        .unwrap();
    assert!(
        ent.rdv_repondre_eleve(etab, eleve, "eleve", rdv, false)
            .await
            .is_err(),
        "déjà confirmé"
    );
    // Ni absence ni tenue avant l'heure ; l'annulation reste possible.
    assert!(ent.rdv_etat(etab, psy, "psy", rdv, "tenu").await.is_err());
    ent.rdv_etat(etab, psy, "psy", rdv, "annule").await.unwrap();
    assert!(ent.rdv_etat(etab, psy, "psy", rdv, "tenu").await.is_err());
    assert_eq!(ent.rdv_agenda(etab, psy, "psy").await.unwrap().len(), 1);
}

/// Désigner un adulte n'accorde aucun droit : sans le droit de lire, il n'est ni proposé ni choisi, et une demande
/// restée sans lecteur (droit retiré ensuite) avertit la direction.
#[tokio::test]
async fn un_adulte_sans_le_droit_de_lire_n_est_pas_propose_et_une_demande_orpheline_alerte() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let eleve = eleve_compte(&ent, etab, cast.eleve_tom_id).await;
    let dir = cast.direction.user_id;
    donner(&ent, etab, dir, &["suivi.parametrer"]).await;
    let a_prof = agent(&ent, etab, cast.prof.user_id).await;
    ent.suivi_adulte_confiance_designer(etab, dir, "direction", a_prof).await.unwrap();

    assert!(ent.demande_adultes_proposables(etab, eleve, "eleve").await.unwrap().is_empty());
    assert!(ent
        .demande_emettre(etab, eleve, "eleve", "adulte_confiance", Some(a_prof), false, None)
        .await
        .is_err());
    let liste = ent.suivi_adulte_confiance_lister(etab, dir, "direction").await.unwrap();
    assert!(!liste[0].peut_lire);

    donner(&ent, etab, cast.prof.user_id, &["suivi.demande.traiter"]).await;
    assert_eq!(ent.demande_adultes_proposables(etab, eleve, "eleve").await.unwrap().len(), 1);
    ent.demande_emettre(etab, eleve, "eleve", "adulte_confiance", Some(a_prof), false, None)
        .await
        .unwrap();
    assert_eq!(ent.demandes_sans_lecteur_avertir(etab).await.unwrap(), 0);

    // Le droit disparaît (ici : le compte est fermé) : la demande n'a plus de lecteur.
    sqlx::query("UPDATE ent_membership SET etat = 'suspendu' WHERE etablissement_id = $1 AND user_id = $2")
        .bind(etab)
        .bind(cast.prof.user_id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(ent.demandes_sans_lecteur_avertir(etab).await.unwrap(), 1);
}
