//! Socle 4, lots A11 (« qui recevra », `joignables`) et A10 (import d'identifiants). Base locale de test (`labo`).

use super::tests_administratif_a0::{dir, eleve_neuf, foyers, labo, lien_saisie, saisie};
use super::*;
use ent_auth::Role;
use uuid::Uuid;

#[tokio::test]
async fn ordre_d_appel_apercu_et_interdiction() {
    let Some((ent, cast)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = cast.etablissement_id;
    let (d, r) = dir(&cast);
    let eleve = eleve_neuf(&ent, etab, "Joignables").await;
    let u = Uuid::new_v4().simple().to_string();
    let mut responsables = Vec::new();
    for nom in ["Pere", "Mere"] {
        let res = ent
            .ajouter_responsable_for_actor(
                etab,
                d,
                r,
                eleve,
                &AjoutResponsable {
                    nouvelle_personne: Some(saisie(
                        nom,
                        Some(&format!("{nom}-{u}@exemple.fr")),
                        Some("06 12 34 56 78"),
                    )),
                    lien: lien_saisie(None, None),
                },
            )
            .await
            .unwrap()
            .actif();
        responsables.push(res.personne.id);
    }
    let contact = ent
        .ajouter_contact_for_actor(
            etab,
            d,
            r,
            eleve,
            &ContactSaisie {
                personne_id: None,
                nouvelle_personne: Some(saisie("Voisin", None, Some("06 99 99 99 99"))),
                relation: "voisin".into(),
                ordre: 1,
                peut_recuperer: false,
                commentaire: None,
            },
        )
        .await
        .unwrap()
        .personne
        .id;

    let j = ent
        .joignables_for_actor(etab, d, r, eleve, "urgence")
        .await
        .unwrap();
    let ids: Vec<Uuid> = j.contacts.iter().map(|c| c.personne_id).collect();
    assert_eq!(ids.len(), 3);
    assert!(
        responsables.iter().all(|p| ids[..2].contains(p)),
        "les titulaires d'abord"
    );
    assert_eq!(ids[2], contact);
    assert_eq!(j.contacts[2].groupe, "contact_urgence");
    let absence = ent
        .joignables_for_actor(etab, d, r, eleve, "absence")
        .await
        .unwrap();
    assert_eq!(
        absence.contacts.len(),
        2,
        "pas de contact d'urgence pour une absence"
    );

    // Les retenus de l'aperçu sont exactement ceux des envois.
    let a = ent
        .apercu_responsables_for_actor(etab, d, r, eleve, "information")
        .await
        .unwrap();
    let mut vus: Vec<String> = a
        .destinataires
        .iter()
        .filter(|x| x.retenu)
        .filter_map(|x| x.email.clone())
        .collect();
    vus.sort();
    assert_eq!(
        vus,
        foyers(&ent)
            .emails_parents_eleve(etab, eleve)
            .await
            .unwrap()
    );

    ent.poser_interdiction_for_actor(
        etab,
        d,
        r,
        eleve,
        &InterdictionSaisie {
            personne_id: Some(responsables[1]),
            objet: vec!["communication".into()],
            fondement: "decision_justice".into(),
            motif: Some("essai".into()),
            consigne: "Ne pas contacter".into(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let j = ent
        .joignables_for_actor(etab, d, r, eleve, "urgence")
        .await
        .unwrap();
    assert!(
        j.contacts.iter().all(|c| c.personne_id != responsables[1]),
        "interdiction même en urgence"
    );
    assert_eq!(j.a_ne_pas_appeler.len(), 1);
    let a = ent
        .apercu_responsables_for_actor(etab, d, r, eleve, "information")
        .await
        .unwrap();
    assert!(a
        .destinataires
        .iter()
        .any(|x| x.personne_id == responsables[1] && !x.retenu && x.email.is_none()));

    // Un responsable dont le lien est terminé ne revient pas par la porte du contact d'urgence.
    sqlx::query("UPDATE ent_eleve_lien SET date_fin = DATE '2020-01-01' WHERE etablissement_id = $1 AND eleve_id = $2 AND personne_id = $3")
        .bind(etab)
        .bind(eleve)
        .bind(responsables[0])
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_eleve_contact_urgence (id, etablissement_id, eleve_id, personne_id, relation, ordre, statut) \
         VALUES ($1,$2,$3,$4,'père',2,'valide')",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(eleve)
    .bind(responsables[0])
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let j = ent
        .joignables_for_actor(etab, d, r, eleve, "urgence")
        .await
        .unwrap();
    assert_eq!(
        j.contacts.iter().map(|c| c.personne_id).collect::<Vec<_>>(),
        [contact]
    );

    let parent = (cast.parent_lea.user_id, Role::Parent.as_str());
    assert!(ent
        .joignables_for_actor(etab, parent.0, parent.1, eleve, "urgence")
        .await
        .is_err());
    assert!(ent
        .apercu_responsables_for_actor(etab, parent.0, parent.1, eleve, "information")
        .await
        .is_err());
}

#[tokio::test]
async fn import_d_identifiants_sans_ecraser() {
    let Some((ent, cast)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = cast.etablissement_id;
    let (d, r) = dir(&cast);
    let eleve = eleve_neuf(&ent, etab, "Imports").await;
    let personne = ent
        .creer_personne_for_actor(etab, d, r, &saisie("Importee", None, None))
        .await
        .unwrap()
        .id;
    let marque = Uuid::new_v4().simple().to_string();
    let csv = format!(
        "type;id;systeme;valeur\nresponsable;{personne};siecle_personne;P-{marque}\n\
         eleve;{eleve};SIECLE_ELEVE;E-{marque}\neleve;{};SIECLE_ELEVE;X-{marque}\n",
        Uuid::new_v4()
    );
    let a = ent
        .apercu_import_identifiants_for_actor(etab, d, r, &csv)
        .await
        .unwrap();
    assert_eq!((a.a_ajouter, a.erreurs), (2, 1));
    assert!(ent
        .appliquer_import_identifiants_for_actor(etab, d, r, &csv, "perimee")
        .await
        .is_err());
    let res = ent
        .appliquer_import_identifiants_for_actor(etab, d, r, &csv, &a.empreinte)
        .await
        .unwrap();
    assert_eq!((res.ajoutes, res.ignorees), (2, 1));
    let a = ent
        .apercu_import_identifiants_for_actor(etab, d, r, &csv)
        .await
        .unwrap();
    assert_eq!((a.deja, a.a_ajouter), (2, 0));

    // Valeur confirmée d'un élève, identifiant d'une personne : jamais remplacés.
    sqlx::query("UPDATE ent_eleve_identifiant SET statut = 'confirme', confirme_le = now() WHERE eleve_id = $1")
        .bind(eleve)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let autre = format!(
        "type;id;systeme;valeur\nresponsable;{personne};siecle_personne;Q-{marque}\neleve;{eleve};SIECLE_ELEVE;F-{marque}\n"
    );
    let a = ent
        .apercu_import_identifiants_for_actor(etab, d, r, &autre)
        .await
        .unwrap();
    assert_eq!((a.erreurs, a.a_ajouter, a.a_remplacer), (2, 0, 0));
    assert!(ent
        .apercu_import_identifiants_for_actor(
            etab,
            cast.parent_lea.user_id,
            Role::Parent.as_str(),
            &autre
        )
        .await
        .is_err());
}
