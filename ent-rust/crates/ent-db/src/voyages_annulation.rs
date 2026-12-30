//! Socle 42 : prévenir de l'annulation d'une sortie (familles, encadrants, cuisine, transporteurs).
//!
//! Rien ne part à l'annulation elle-même : la personne qui gère le dossier lit l'aperçu (destinataires
//! **calculés par le serveur**) puis confirme, une seule fois. Textes fixes, sans motif ni nom d'élève.

use chrono::Utc;
use ent_auth::Action;
use serde::Serialize;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::notifications::{notifier_personne, EnvoiAPlanifier};
use crate::ref_commun::{db, introuvable, Acteur};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::voyages_prestataires_repo::{mettre_en_file, nom_etablissement, NouvelEnvoi};
use crate::voyages_repo::{
    charger_avec_acces, interdit, journaliser, liste_participants, refus, tx, Fait, SortieLigne,
};
use crate::voyages_restauration_repo::{annuler_commande, avis_annulation_prevu};

const ACTION_JOURNAL: &str = "annulation_prevenue";

#[derive(Debug, Clone, Serialize)]
pub struct AnnulationApercu {
    /// Date (JJ/MM/AAAA) de l'envoi déjà confirmé.
    pub prevenus_le: Option<String>,
    pub familles_comptes: usize,
    /// Responsables sans compte : à prévenir par téléphone ou courrier.
    pub familles_sans_compte: usize,
    pub encadrants_comptes: usize,
    pub encadrants_sans_compte: usize,
    /// La commande de repas passée sera annulée auprès de la cuisine.
    pub cuisine: bool,
    pub transporteurs: Vec<String>,
    pub message_familles: String,
}

struct Destinataires {
    familles: Vec<Uuid>,
    familles_sans_compte: usize,
    encadrants: Vec<Uuid>,
    encadrants_sans_compte: usize,
    /// (prestataire, adresse, référence de correspondance, raison sociale)
    transporteurs: Vec<(Uuid, Uuid, String, String)>,
}

async fn destinataires(
    conn: &mut PgConnection,
    a: &Acteur<'_>,
    s: &SortieLigne,
) -> Result<Destinataires, EntDbError> {
    let etab = a.etablissement_id;
    let mut familles = std::collections::BTreeSet::new();
    let mut sans = std::collections::BTreeSet::new();
    let participants = liste_participants(conn, a, s, &[]).await?;
    for p in participants.iter().filter(|p| {
        !matches!(
            p.etat.as_str(),
            "desiste" | "retire" | "exclu_disciplinaire"
        )
    }) {
        let majeur: bool = sqlx::query_scalar(
            "SELECT COALESCE(ent_eleve_est_majeur(date_naissance, date_naissance_precision, date_naissance_statut, ent_aujourdhui_etab($1)), false)
               FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(p.eleve_id)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        if majeur {
            let u: Option<Uuid> = sqlx::query_scalar("SELECT user_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND eleve_id = $2")
                .bind(etab)
                .bind(p.eleve_id)
                .fetch_optional(&mut *conn)
                .await
                .map_err(db)?;
            familles.extend(u);
            continue;
        }
        let titulaires: Vec<(Uuid, Option<Uuid>)> = sqlx::query_as(
            "SELECT personne_id, user_id FROM ent_eleve_lien_activites_sollicitable
              WHERE etablissement_id = $1 AND eleve_id = $2 AND autorite_parentale",
        )
        .bind(etab)
        .bind(p.eleve_id)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        for (personne, user) in titulaires {
            match user {
                Some(u) => familles.insert(u),
                None => sans.insert(personne),
            };
        }
    }
    let adultes: Vec<(Uuid, Option<Uuid>)> = sqlx::query_as(
        "SELECT p.id, p.user_id FROM ent_personne p
          WHERE p.etablissement_id = $1
            AND (p.id IN (SELECT personne_id FROM ent_sortie_encadrant WHERE etablissement_id = $1 AND sortie_id = $2)
                 OR p.id = $3)",
    )
    .bind(etab)
    .bind(s.id)
    .bind(s.porteur_personne_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let transporteurs: Vec<(Uuid, Uuid, String, String)> = sqlx::query_as(
        "SELECT DISTINCT ON (e.prestataire_id) e.prestataire_id, e.adresse_id, e.reference_courrier, p.raison_sociale
           FROM ent_sortie_envoi e
           JOIN ent_prestataire p ON p.etablissement_id = e.etablissement_id AND p.id = e.prestataire_id
          WHERE e.etablissement_id = $1 AND e.sortie_id = $2 AND e.statut = 'envoye'
            AND e.type IN ('demande_devis', 'bon_commande')
          ORDER BY e.prestataire_id, (e.type = 'bon_commande') DESC, e.cree_le DESC",
    )
    .bind(etab)
    .bind(s.id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(Destinataires {
        familles: familles.into_iter().collect(),
        familles_sans_compte: sans.len(),
        encadrants: adultes.iter().filter_map(|a| a.1).collect(),
        encadrants_sans_compte: adultes.iter().filter(|a| a.1.is_none()).count(),
        transporteurs,
    })
}

async fn jour_depart(conn: &mut PgConnection, s: &SortieLigne) -> Result<String, EntDbError> {
    sqlx::query_scalar("SELECT to_char($1::timestamptz AT TIME ZONE 'Europe/Paris', 'DD/MM/YYYY')")
        .bind(s.debut)
        .fetch_one(conn)
        .await
        .map_err(db)
}

async fn apercu_de(
    conn: &mut PgConnection,
    a: &Acteur<'_>,
    s: &SortieLigne,
) -> Result<(AnnulationApercu, Destinataires), EntDbError> {
    let d = destinataires(conn, a, s).await?;
    let prevenus_le: Option<String> = sqlx::query_scalar(
        "SELECT to_char(a AT TIME ZONE 'Europe/Paris', 'DD/MM/YYYY') FROM ent_sortie_journal
          WHERE etablissement_id = $1 AND sortie_id = $2 AND action = $3 ORDER BY a LIMIT 1",
    )
    .bind(a.etablissement_id)
    .bind(s.id)
    .bind(ACTION_JOURNAL)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let cuisine = avis_annulation_prevu(conn, a.etablissement_id, s)
        .await?
        .is_some();
    let message_familles = format!(
        "La sortie « {} » prévue le {} est annulée.",
        s.titre,
        jour_depart(conn, s).await?
    );
    Ok((
        AnnulationApercu {
            prevenus_le,
            familles_comptes: d.familles.len(),
            familles_sans_compte: d.familles_sans_compte,
            encadrants_comptes: d.encadrants.len(),
            encadrants_sans_compte: d.encadrants_sans_compte,
            cuisine,
            transporteurs: d.transporteurs.iter().map(|t| t.3.clone()).collect(),
            message_familles,
        },
        d,
    ))
}

impl PgEnt {
    async fn annulation_charger(
        &self,
        t: &mut PgConnection,
        a: &Acteur<'_>,
        id: Uuid,
        verrou: bool,
    ) -> Result<SortieLigne, EntDbError> {
        let (s, acces) = charger_avec_acces(self, t, a, id, verrou).await?;
        if !(acces.a(Action::VoyagesValider) || acces.gere(Action::VoyagesModifier)) {
            return Err(if acces.detail() {
                interdit()
            } else {
                introuvable()
            });
        }
        if s.etat != "annulee" {
            return Err(refus(
                RefusMetier::Conflit,
                "Cette sortie n'est pas annulée.",
            ));
        }
        Ok(s)
    }

    /// Qui serait prévenu de l'annulation, et avec quel texte.
    pub async fn voyage_annulation_apercu(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<AnnulationApercu, EntDbError> {
        let mut t = tx(self, a).await?;
        let s = self.annulation_charger(&mut t, a, id, false).await?;
        let (v, _) = apercu_de(&mut t, a, &s).await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Envoie les avis d'annulation, après confirmation expresse, une seule fois par sortie.
    pub async fn voyage_annulation_prevenir(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        confirme: bool,
    ) -> Result<AnnulationApercu, EntDbError> {
        if !confirme {
            return Err(refus(
                RefusMetier::Invalide,
                "Confirmez l'envoi après avoir lu l'aperçu.",
            ));
        }
        let mut t = tx(self, a).await?;
        // Le verrou de la sortie sérialise deux confirmations simultanées.
        let s = self.annulation_charger(&mut t, a, id, true).await?;
        let (mut v, d) = apercu_de(&mut t, a, &s).await?;
        if v.prevenus_le.is_some() {
            return Err(refus(
                RefusMetier::Conflit,
                "Les personnes concernées ont déjà été prévenues.",
            ));
        }
        let jour = jour_depart(&mut t, &s).await?;
        let envoi = Uuid::new_v4();
        let encadrants = format!(
            "La sortie « {} » que vous encadrez, prévue le {jour}, est annulée.",
            s.titre
        );
        let avis = d
            .familles
            .iter()
            .map(|u| (*u, "voyages_annulation", v.message_familles.as_str()))
            .chain(
                d.encadrants
                    .iter()
                    .map(|u| (*u, "voyages_annulation_encadrant", encadrants.as_str())),
            );
        for (user_id, kind, corps) in avis {
            notifier_personne(
                &mut t,
                EnvoiAPlanifier {
                    etablissement_id: a.etablissement_id,
                    user_id,
                    kind,
                    titre: "Sortie annulée",
                    corps,
                    eleve_id: None,
                    notification_id: None,
                    source_type: "systeme",
                    source_id: envoi,
                    cle_dedup: format!("annulation:{}:{kind}:{user_id}", s.id),
                    droit_requis: None,
                    regroupable: false,
                    canaux_voulus: &["email", "push"],
                },
                envoi,
                Utc::now(),
            )
            .await?;
        }
        annuler_commande(&mut t, a, &s).await?;
        // Les messages encore en file et la commande de transport ne valent plus.
        sqlx::query(
            "UPDATE ent_sortie_envoi SET statut = 'annule', modifie_le = now()
              WHERE etablissement_id = $1 AND sortie_id = $2 AND statut = 'a_envoyer'",
        )
        .bind(a.etablissement_id)
        .bind(s.id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        sqlx::query(
            "UPDATE ent_sortie_commande SET statut = 'annulee', modifie_le = now()
              WHERE etablissement_id = $1 AND sortie_id = $2 AND statut <> 'annulee'",
        )
        .bind(a.etablissement_id)
        .bind(s.id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        let etablissement = nom_etablissement(&mut t, a.etablissement_id).await?;
        for (prestataire, adresse, reference, _) in &d.transporteurs {
            mettre_en_file(
                &mut t,
                a,
                s.id,
                NouvelEnvoi {
                    prestataire: *prestataire,
                    adresse: *adresse,
                    type_: "annulation",
                    reference,
                    objet: format!("[{reference}] ANNULATION — sortie du {jour}"),
                    corps: format!(
                        "Bonjour,\n\nLa sortie prévue le {jour} (dossier {}) est annulée. Merci d'annuler la demande ou la commande de transport correspondante et de nous indiquer les conditions applicables.\n\n{etablissement}\n",
                        s.reference
                    ),
                    document: None,
                    document_joint: None,
                    commande: None,
                    copie: None,
                },
            )
            .await?;
        }
        journaliser(&mut t, a, id, Fait::simple(ACTION_JOURNAL)).await?;
        v.prevenus_le = Some(aujourdhui_fr(&mut t, a.etablissement_id).await?);
        t.commit().await.map_err(db)?;
        if let Err(e) = self
            .voyages_repas_avis_traiter(a.etablissement_id, 20)
            .await
        {
            tracing::warn!(erreur = %e, "voyages : envoi de l'annulation à la cuisine reporté");
        }
        if let Err(e) = self.voyages_envois_traiter(a.etablissement_id, 20).await {
            tracing::warn!(erreur = %e, "voyages : envoi de l'annulation aux transporteurs reporté");
        }
        Ok(v)
    }
}

async fn aujourdhui_fr(conn: &mut PgConnection, etab: Uuid) -> Result<String, EntDbError> {
    sqlx::query_scalar("SELECT to_char(ent_aujourdhui_etab($1), 'DD/MM/YYYY')")
        .bind(etab)
        .fetch_one(conn)
        .await
        .map_err(db)
}
