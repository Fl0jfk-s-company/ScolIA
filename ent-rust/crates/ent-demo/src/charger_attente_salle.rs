//! Deux situations à montrer à l'écran : une **place de périscolaire proposée** à une famille (activité pleine, liste
//! d'attente, un désistement) et une **salle sur validation** qu'un professeur valide. Rien n'est refait si l'activité
//! existe déjà. Les salles du jeu sont créées et dimensionnées par `charger.rs` ; ici on ne pose qu'une règle.

use chrono::{Duration, NaiveTime, Utc};
use ent_db::{Acteur, PgEnt};
use ent_types::agenda::RegleLieu;
use ent_types::periscolaire::{CreerActiviteBody, InscrireBody, RetirerBody};
use uuid::Uuid;

use crate::{ErreurDemo, Jeu};

const CODE: &str = "robotique";
/// Salle du jeu dont les réservations passent par un valideur.
const SALLE: &str = "L1";

fn etape<E: std::fmt::Display>(nom: &'static str) -> impl FnOnce(E) -> ErreurDemo {
    move |e| ErreurDemo::Ecriture(format!("{nom} : {e}"))
}

/// `valideur` : un compte du personnel (jamais un parent ni un élève).
pub async fn charger_attente_salle(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    direction: Uuid,
    valideur: Uuid,
) -> Result<(), ErreurDemo> {
    let reels = crate::charger_modules::eleves_reels(ent, jeu, etab).await?;
    let eleves: Vec<Uuid> = jeu
        .tables
        .get("11_eleves")
        .ok_or(ErreurDemo::Lecture("11_eleves".into()))?
        .colonne("id")
        .into_iter()
        .filter_map(|i| reels.get(i).copied())
        .take(4)
        .collect();
    let acteur = Acteur {
        etablissement_id: etab,
        user_id: direction,
        role: "direction",
    };
    let salle = ent
        .list_salles_for_actor(etab, "direction")
        .await
        .map_err(etape("salles"))?
        .into_iter()
        .find(|s| s.code.eq_ignore_ascii_case(SALLE));
    if let Some(s) = salle {
        ent.agenda_parametrer_lieu(
            &acteur,
            s.id,
            RegleLieu {
                mode: "sur_validation".into(),
                valideur_user_id: Some(valideur),
                ..RegleLieu::default()
            },
        )
        .await
        .map_err(etape("salle sur validation"))?;
    }

    let deja = ent
        .activites_for_actor(etab, direction, "direction")
        .await
        .map_err(etape("activités"))?
        .iter()
        .any(|a| a.code == CODE);
    if deja || eleves.len() < 4 {
        return Ok(());
    }
    // La famille a cinq jours pour prendre la place : sans ce délai, elle serait attribuée d'office.
    ent.delai_attente_for_actor(etab, direction, "direction", Some(5))
        .await
        .map_err(etape("délai de la place proposée"))?;
    let jour = Utc::now().date_naive();
    let heure = |h| NaiveTime::from_hms_opt(h, 0, 0).expect("heure");
    let a = ent
        .creer_activite_for_actor(
            etab,
            direction,
            "direction",
            &CreerActiviteBody {
                code: CODE.into(),
                libelle: "Club robotique".into(),
                nature: "club".into(),
                site_id: None,
                responsable_agent_id: None,
                places: Some(2),
                jours: vec![3],
                heure_debut: heure(13),
                heure_fin: heure(15),
                du: jour - Duration::days(30),
                au: jour + Duration::days(190),
                tarif_centimes: None,
            },
        )
        .await
        .map_err(etape("club robotique"))?;
    ent.changer_etat_activite_for_actor(etab, direction, "direction", a.id, "ouverte")
        .await
        .map_err(etape("ouverture du club"))?;
    let mut premiere = None;
    for eleve in eleves.iter().take(4) {
        let i = ent
            .inscrire_for_actor(
                etab,
                direction,
                "direction",
                a.id,
                &InscrireBody {
                    eleve_id: *eleve,
                    autorisee_le: Some(jour - Duration::days(20)),
                    autorisation_source: Some("secretariat".into()),
                },
            )
            .await
            .map_err(etape("inscription au club"))?;
        premiere.get_or_insert(i.id);
    }
    if let Some(id) = premiere {
        ent.retirer_inscription_for_actor(
            etab,
            direction,
            "direction",
            id,
            &RetirerBody {
                motif: "famille".into(),
                decision: None,
            },
        )
        .await
        .map_err(etape("désistement"))?;
    }
    Ok(())
}
