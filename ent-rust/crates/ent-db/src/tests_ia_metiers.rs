//! L'IA des métiers (feature `labo`) : chaque lecture et chaque liste de choix s'exécute sur la base réelle, avec les droits de la
//! personne ; une famille n'obtient rien.

use super::*;
use ent_ia::{CibleMetier, METIERS};
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    Some((ent, cast))
}

#[tokio::test]
async fn chaque_lecture_s_execute_pour_la_direction() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let dir = cast.direction.user_id;
    let eleve: Uuid = sqlx::query_scalar(
        "SELECT id FROM ent_eleve WHERE etablissement_id = $1 AND fusionne_dans IS NULL ORDER BY nom, prenom LIMIT 1",
    )
    .bind(etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let mut erreurs = Vec::new();
    for m in METIERS.iter().filter(|m| m.consigne.is_none()) {
        let choix = ent.ia_metier_choix(etab, dir, "direction", m, "le").await;
        if let Err(e) = &choix {
            if !matches!(e, EntDbError::Forbidden) {
                erreurs.push(format!("{} (choix) : {e:?}", m.code));
            }
        }
        let cible = match m.cible {
            CibleMetier::Aucune => None,
            CibleMetier::Eleve => Some(eleve),
            CibleMetier::Boite => choix.ok().and_then(|c| c.first().map(|c| c.id)),
        };
        if m.cible != CibleMetier::Aucune && cible.is_none() {
            continue;
        }
        // Un refus de droit est une réponse normale ; une erreur technique (SQL, décodage) ne l'est pas.
        match ent
            .ia_metier_vue(etab, dir, "direction", m, cible, "Texte d'essai")
            .await
        {
            Ok(v) => assert!(!v.texte.is_empty(), "{}", m.code),
            Err(EntDbError::Forbidden) => {}
            Err(e) => erreurs.push(format!("{} : {e:?}", m.code)),
        }
    }
    assert!(erreurs.is_empty(), "{erreurs:#?}");
}

#[tokio::test]
async fn un_parent_ne_passe_pas_la_porte() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let parent = cast.parent_lea.user_id;
    for m in METIERS {
        let r = ent
            .ia_decider(etab, parent, "parent", ent_ia::Profil::Personnel, m.code)
            .await;
        assert!(!matches!(r, Ok(Ok(_))), "{}", m.code);
    }
}

#[tokio::test]
async fn les_fonctions_a_modele_sont_fermees_par_defaut() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etats = ent
        .ia_taches_etat(
            cast.etablissement_id,
            cast.direction.user_id,
            "direction",
            ent_ia::Profil::Personnel,
        )
        .await
        .unwrap();
    for m in METIERS {
        let (_, avec_modele, _) = etats.iter().find(|(c, _, _)| *c == m.code).expect(m.code);
        assert_eq!(*avec_modele, m.consigne.is_some(), "{}", m.code);
    }
}
