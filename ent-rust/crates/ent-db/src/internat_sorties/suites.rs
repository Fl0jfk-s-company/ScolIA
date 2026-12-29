//! **Suites de l'internat** (socle 41) : ce que l'internat constate arrive à ceux qui doivent agir.
//!
//! Consommateur `i2.internat_suites`, rejouable (un avis par événement, destinataire et nature) :
//!
//! | Fait | Destinataires |
//! |---|---|
//! | appel validé (INT-137) | ceux qui valident les appels (CPE, direction), sauf l'auteur |
//! | absence annoncée (INT-255, R-IT44) | **tous** les titulaires, sauf l'auteur ; le CPE si une décision est attendue |
//! | absence ou sortie bloquée | ceux qui décident les sorties |
//! | absence constatée la nuit, transmise au matin (INT-205) | les titulaires (réglable), et leur correction si elle est annulée |
//! | événement transmis à la discipline (INT-187) | ceux qui traitent les incidents |
//! | malaise signalé | l'infirmerie |
//! | cas de nuit ou alerte critique (R-IT43) | le premier niveau de la chaîne d'astreinte (suite : [`crate::internat_astreinte`]) |
//!
//! Aucun nom d'élève, aucune cause ni donnée de santé dans un avis.

use super::avis::{comptes_avec_action_tx, comptes_famille_tx};
use super::*;
use crate::notifications::{notifier_personne, EnvoiAPlanifier};
use crate::outbox::{Consommateur, EvenementDistribue, FutureTraitement};
use std::sync::Arc;

pub const CONSOMMATEUR_SUITES: &str = "i2.internat_suites";

const TYPES: &[&str] = &[
    types::INTERNAT_APPEL_VALIDE,
    types::INTERNAT_ABSENCE_ANNONCEE,
    types::INTERNAT_ABSENCE_BLOQUEE,
    types::INTERNAT_ABSENCE_NUIT,
    types::INTERNAT_EVENEMENT_TRANSMIS,
    types::INTERNAT_MALAISE_SIGNALE,
    types::INTERNAT_CAS_OUVERT,
    types::INTERNAT_ALERTE,
];

/// Au-delà, un fait n'est plus signalé (rattrapage d'un historique resté en attente). Les alertes critiques passent.
const AGE_MAX_HEURES: i64 = 24;

struct Message<'a> {
    nature: &'static str,
    titre: &'static str,
    corps: &'a str,
    eleve: Option<Uuid>,
}

async fn prevenir_tous_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    destinataires: &[Uuid],
    m: &Message<'_>,
    source: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<(), EntDbError> {
    for u in destinataires {
        notifier_personne(
            &mut *conn,
            EnvoiAPlanifier {
                etablissement_id: etab,
                user_id: *u,
                kind: m.nature,
                titre: m.titre,
                corps: m.corps,
                eleve_id: m.eleve,
                notification_id: None,
                source_type: "evenement",
                source_id: source,
                cle_dedup: format!("internat_suites:{source}:{}", m.nature),
                droit_requis: None,
                regroupable: false,
                canaux_voulus: &["email", "push"],
            },
            source,
            maintenant,
        )
        .await?;
    }
    Ok(())
}

/// « 12/04 » à partir d'une date ISO de la charge utile (texte d'origine si illisible).
fn jour_court(iso: Option<&str>) -> String {
    match iso.and_then(|v| v.parse::<NaiveDate>().ok()) {
        Some(d) => d.format("%d/%m").to_string(),
        None => iso.unwrap_or("").to_string(),
    }
}

async fn traiter(conn: &mut PgConnection, evt: &EvenementDistribue) -> Result<(), EntDbError> {
    let etab = evt.etablissement_id();
    let e = evt.event();
    let maintenant = Utc::now();
    let ancien = e.created_at < maintenant - Duration::hours(AGE_MAX_HEURES);
    if ancien && e.type_name != types::INTERNAT_ALERTE {
        return Ok(());
    }
    sqlx::query("SELECT set_config('app.etablissement_id', $1, true)")
        .bind(etab.to_string())
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    let auteur: Option<Uuid> = e.actor_user_id.as_deref().and_then(|a| a.parse().ok());
    let champ = |c: &str| {
        e.payload
            .get(c)
            .and_then(|v| v.as_str())
            .map(str::to_string)
    };
    let sans_auteur = |mut l: Vec<Uuid>| {
        l.retain(|u| Some(*u) != auteur);
        l
    };
    let t = e.type_name.as_str();
    if t == types::INTERNAT_APPEL_VALIDE {
        let nb = |c: &str| e.payload.get(c).and_then(|v| v.as_i64()).unwrap_or(0);
        let (ecarts, cas) = (nb("nb_ecarts"), nb("cas_ouverts"));
        let corps = if ecarts == 0 && cas == 0 {
            "L'appel de l'internat est validé, sans écart.".to_string()
        } else {
            format!("L'appel de l'internat est validé : {ecarts} écart(s), {cas} cas ouvert(s). Ouvrez l'appel.")
        };
        let d =
            sans_auteur(comptes_avec_action_tx(conn, etab, Action::InternatAppelValider).await?);
        let m = Message {
            nature: "internat_appel_valide",
            titre: "Appel de l'internat validé",
            corps: &corps,
            eleve: None,
        };
        prevenir_tous_tx(conn, etab, &d, &m, e.id, maintenant).await?;
    } else if t == types::INTERNAT_ABSENCE_ANNONCEE {
        let Some(eleve) = e.eleve_id else {
            return Ok(());
        };
        let (du, au) = (
            jour_court(champ("du").as_deref()),
            jour_court(champ("au").as_deref()),
        );
        let jour = jour_local_tx(conn, etab, maintenant).await?;
        let familles = sans_auteur(comptes_famille_tx(conn, etab, eleve, jour).await?);
        let corps = format!(
            "Une absence à l'internat a été annoncée pour votre enfant, du {du} au {au}. Si vous n'en êtes pas informé, contactez la vie scolaire."
        );
        let m = Message {
            nature: "internat_absence_annoncee",
            titre: "Absence à l'internat annoncée",
            corps: &corps,
            eleve: Some(eleve),
        };
        prevenir_tous_tx(conn, etab, &familles, &m, e.id, maintenant).await?;
        if champ("statut").as_deref() == Some("demandee") {
            let cpe = sans_auteur(
                comptes_avec_action_tx(conn, etab, Action::InternatSortiesDecider).await?,
            );
            let corps = format!("Une absence à l'internat du {du} au {au} attend votre décision.");
            let m = Message {
                nature: "internat_absence_a_decider",
                titre: "Absence à décider",
                corps: &corps,
                eleve: None,
            };
            prevenir_tous_tx(conn, etab, &cpe, &m, e.id, maintenant).await?;
        }
    } else if t == types::INTERNAT_ABSENCE_BLOQUEE {
        let cpe =
            sans_auteur(comptes_avec_action_tx(conn, etab, Action::InternatSortiesDecider).await?);
        let m = Message {
            nature: "internat_bloquee",
            titre: "Absence ou sortie bloquée",
            corps: "Une absence ou une sortie d'internat est bloquée et attend une décision : ouvrez la liste à traiter.",
            eleve: None,
        };
        prevenir_tous_tx(conn, etab, &cpe, &m, e.id, maintenant).await?;
    } else if t == types::INTERNAT_ABSENCE_NUIT {
        let Some(eleve) = e.eleve_id else {
            return Ok(());
        };
        if !parametres_tx(conn, etab)
            .await?
            .informer_familles_absence_nuit
        {
            return Ok(());
        }
        let nuit = jour_court(champ("nuit").as_deref());
        let annulee = e
            .payload
            .get("annulee")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let jour = jour_local_tx(conn, etab, maintenant).await?;
        let familles = comptes_famille_tx(conn, etab, eleve, jour).await?;
        let (titre, corps) = if annulee {
            ("Absence à l'internat annulée", format!("Correction : votre enfant n'est plus noté absent à l'internat pour la nuit du {nuit}."))
        } else {
            (
                "Absence constatée à l'internat",
                format!("Votre enfant n'a pas été pointé présent à l'internat la nuit du {nuit}. Contactez la vie scolaire."),
            )
        };
        let nature = if annulee {
            "internat_absence_nuit_annulee"
        } else {
            "internat_absence_nuit"
        };
        let m = Message {
            nature,
            titre,
            corps: &corps,
            eleve: Some(eleve),
        };
        prevenir_tous_tx(conn, etab, &familles, &m, e.id, maintenant).await?;
    } else if t == types::INTERNAT_EVENEMENT_TRANSMIS {
        let d = sans_auteur(
            comptes_avec_action_tx(conn, etab, Action::DisciplineIncidentsTraiter).await?,
        );
        let m = Message {
            nature: "internat_evenement_transmis",
            titre: "Fait de l'internat à qualifier",
            corps: "Un fait survenu à l'internat vous est transmis pour qualification : ouvrez la liaison de l'internat.",
            eleve: None,
        };
        prevenir_tous_tx(conn, etab, &d, &m, e.id, maintenant).await?;
    } else if t == types::INTERNAT_MALAISE_SIGNALE {
        let d = sans_auteur(comptes_avec_action_tx(conn, etab, Action::SanteSaisir).await?);
        let m = Message {
            nature: "internat_malaise",
            titre: "Malaise signalé à l'internat",
            corps: "Un malaise a été signalé à l'internat : ouvrez la liaison de l'internat et voyez l'élève.",
            eleve: None,
        };
        prevenir_tous_tx(conn, etab, &d, &m, e.id, maintenant).await?;
    } else if t == types::INTERNAT_CAS_OUVERT || t == types::INTERNAT_ALERTE {
        // La cause d'un blocage (protection) ne part jamais, même à l'astreinte (§22).
        if champ("nature").as_deref() == Some("interdiction_auteur") {
            return Ok(());
        }
        let genre = if t == types::INTERNAT_ALERTE {
            "alerte"
        } else {
            "cas"
        };
        crate::internat_astreinte::declencher_tx(conn, etab, e.id, genre, maintenant).await?;
    }
    Ok(())
}

struct Suites;

impl Consommateur for Suites {
    fn nom(&self) -> &'static str {
        CONSOMMATEUR_SUITES
    }

    fn types(&self) -> &'static [&'static str] {
        TYPES
    }

    fn traiter<'a>(
        &'a self,
        tx: &'a mut PgConnection,
        evt: &'a EvenementDistribue,
    ) -> FutureTraitement<'a> {
        Box::pin(async move { traiter(tx, evt).await.map_err(|e| e.to_string()) })
    }
}

pub(crate) fn consommateur_suites() -> Arc<dyn Consommateur> {
    Arc::new(Suites)
}
