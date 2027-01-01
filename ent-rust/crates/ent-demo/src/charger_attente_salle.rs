//! Deux situations à montrer à l'écran : une **place de périscolaire proposée** à une famille (activité pleine, liste
//! d'attente, un désistement) et une **salle sur validation** qu'un professeur valide. Rien n'est refait si l'activité
//! existe déjà. Les salles du jeu sont créées et dimensionnées par `charger.rs` ; ici on ne pose qu'une règle.

use chrono::{Duration, NaiveTime, Utc};
use ent_db::{Acteur, PgEnt};
use ent_types::agenda::RegleLieu;
use ent_types::periscolaire::{CreerActiviteBody, InscrireBody, RetirerBody};
use ent_types::periscolaire_services::AnnonceCovoitBody;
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

/// Un compte de famille qui a republié trois annonces de covoiturage en un mois : la direction le voit dans
/// « Covoiturages à regarder ». Essaie les comptes dans l'ordre (tous n'ont pas le droit de covoiturer) et ne refait
/// rien si la liste n'est plus vide.
pub async fn charger_covoiturage(
    ent: &PgEnt,
    etab: Uuid,
    direction: Uuid,
    familles: &[Uuid],
) -> Result<(), ErreurDemo> {
    let deja = ent
        .covoiturage_a_regarder_for_actor(etab, direction, "direction")
        .await
        .map_err(etape("covoiturages à regarder"))?;
    if !deja.is_empty() {
        return Ok(());
    }
    let annonce = AnnonceCovoitBody {
        role: "propose".into(),
        sens: "aller_retour".into(),
        jours: vec![1, 2, 4],
        zone: "Quartier de la gare".into(),
        places: 2,
        consentement: true,
    };
    for parent in familles {
        if ent.publier_annonce_covoit_for_actor(etab, *parent, &annonce).await.is_err() {
            continue;
        }
        for _ in 0..2 {
            ent.retirer_annonce_covoit_for_actor(etab, *parent)
                .await
                .map_err(etape("retrait d'annonce"))?;
            ent.publier_annonce_covoit_for_actor(etab, *parent, &annonce)
                .await
                .map_err(etape("annonce de covoiturage"))?;
        }
        return Ok(());
    }
    Err(ErreurDemo::Ecriture("aucun compte de famille ne peut publier un covoiturage".into()))
}
