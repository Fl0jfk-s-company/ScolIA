//! Socle 42, lot VE-A4 : **clôture des inscriptions**, **liste officielle** (PDF) et « tout marquer comme lu » des messages de séjour.
//!
//! * Les inscriptions sont closes quand la **date limite** (`inscription_limite`, jour de l'établissement) est dépassée, ou dès que
//!   l'organisateur les **clôture par anticipation** (`inscriptions_closes_le`). Une clôture anticipée se rouvre tant que la date
//!   limite n'est pas dépassée ; sinon il faut d'abord modifier la date.
//! * Clos, un responsable ne peut plus **accepter** depuis son espace (le refus et l'opposition restent possibles) ; le guichet papier
//!   du secrétariat reste ouvert (un coupon reçu en retard se traite). Le désistement n'est jamais fermé.
//! * À la clôture, le passage quotidien des rappels prévient l'organisateur **une fois** s'il reste des signatures qui bloquent
//!   des élèves (`signatures_en_attente`, `voyages_rappels.rs`).
//! * La **liste officielle** (participants qui partent, accompagnateurs) est rendue côté serveur en PDF, avec le même droit que
//!   l'export tableur, journalisée ; colonnes minimales (nom, prénom, classe), aucune coordonnée ni donnée de santé.
//! * « Tout marquer comme lu » ne touche que les messages de séjour **de la personne** (`kind` `voyages…`).

use chrono::{NaiveDate, Utc};
use ent_auth::Action;
use serde::Serialize;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::notifications::{notifier_personne, EnvoiAPlanifier};
use crate::paiements_creancier::comptes_avec_action;
use crate::ref_commun::{db, Acteur};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::voyages_budget_repo::{emettre_document, DocumentVue};
use crate::voyages_pdf::{rendre, Bloc};
use crate::voyages_repo::{
    charger_avec_acces, interdit, journaliser, liste_participants, refus, tx, Fait,
};

/// État de clôture d'une sortie.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct EtatInscriptions {
    pub closes: bool,
    /// Date limite enregistrée.
    pub limite: Option<NaiveDate>,
    /// Vrai si l'organisateur a clôturé par anticipation.
    pub anticipee: bool,
}

/// Les inscriptions de la sortie sont-elles closes (date limite dépassée ou clôture anticipée) ?
pub(crate) async fn etat_inscriptions(
    conn: &mut PgConnection,
    etab: Uuid,
    sortie: Uuid,
) -> Result<EtatInscriptions, EntDbError> {
    let (limite, anticipee, passee): (Option<NaiveDate>, bool, bool) = sqlx::query_as(
        "SELECT inscription_limite, inscriptions_closes_le IS NOT NULL,
                coalesce(inscription_limite < ent_aujourdhui_etab($1), false)
           FROM ent_sortie WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(sortie)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    Ok(EtatInscriptions {
        closes: anticipee || passee,
        limite,
        anticipee,
    })
}

impl PgEnt {
    /// État des inscriptions, pour l'organisateur (gestion des participants).
    pub async fn voyage_inscriptions_etat(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<EtatInscriptions, EntDbError> {
        let mut t = tx(self, a).await?;
        let (_, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        crate::voyages_engagement::garde_gestion(&acces)?;
        let e = etat_inscriptions(&mut t, a.etablissement_id, id).await?;
        t.commit().await.map_err(db)?;
        Ok(e)
    }

    /// Clôture anticipée des inscriptions (organisateur). Idempotente.
    pub async fn voyage_inscriptions_cloturer(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<EtatInscriptions, EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        crate::voyages_engagement::garde_gestion(&acces)?;
        if s.nature != "facultative" {
            return Err(refus(
                RefusMetier::Conflit,
                "Seule une sortie facultative a des inscriptions à clore.",
            ));
        }
        let change = sqlx::query(
            "UPDATE ent_sortie SET inscriptions_closes_le = now(), inscriptions_closes_par_user_id = $3
              WHERE etablissement_id = $1 AND id = $2 AND inscriptions_closes_le IS NULL",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?
        .rows_affected();
        if change > 0 {
            journaliser(&mut t, a, id, Fait::simple("inscriptions_cloturees")).await?;
        }
        let e = etat_inscriptions(&mut t, a.etablissement_id, id).await?;
        t.commit().await.map_err(db)?;
        Ok(e)
    }

    /// Rouvre une clôture anticipée. Refusé si la date limite est dépassée (il faut d'abord la modifier).
    pub async fn voyage_inscriptions_rouvrir(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<EtatInscriptions, EntDbError> {
        let mut t = tx(self, a).await?;
        let (_, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        crate::voyages_engagement::garde_gestion(&acces)?;
        let avant = etat_inscriptions(&mut t, a.etablissement_id, id).await?;
        let aujourdhui = jour_de_l_etab(&mut t, a.etablissement_id).await?;
        if !avant.anticipee || avant.limite.is_some_and(|l| l < aujourdhui) {
            return Err(refus(
                RefusMetier::Conflit,
                "La date limite est dépassée : modifiez-la avant de rouvrir les inscriptions.",
            ));
        }
        sqlx::query(
            "UPDATE ent_sortie SET inscriptions_closes_le = NULL, inscriptions_closes_par_user_id = NULL
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        journaliser(&mut t, a, id, Fait::simple("inscriptions_rouvertes")).await?;
        let e = etat_inscriptions(&mut t, a.etablissement_id, id).await?;
        t.commit().await.map_err(db)?;
        Ok(e)
    }

    /// « Confirmer et envoyer » à la clôture : la comptabilité (`voyages.argent`) est prévenue, au plus une fois par
    /// jour. Texte sans nom d'élève ; les engagements se consultent dans l'application.
    pub async fn voyage_cloture_prevenir_compta(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<usize, EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !acces.a(Action::VoyagesAutoriser) {
            crate::voyages_engagement::garde_gestion(&acces)?;
        }
        if !etat_inscriptions(&mut t, a.etablissement_id, id)
            .await?
            .closes
        {
            return Err(refus(
                RefusMetier::Conflit,
                "Clôturez d'abord les inscriptions.",
            ));
        }
        let (inscrits, signees): (i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM ent_sortie_participant WHERE etablissement_id = $1 AND sortie_id = $2
                       AND etat IN ('inscrit', 'bloque', 'pret', 'parti')),
                    (SELECT count(*) FROM ent_sortie_exigence x
                       JOIN ent_sortie_participant p ON p.etablissement_id = x.etablissement_id AND p.id = x.participant_id
                      WHERE x.etablissement_id = $1 AND x.sortie_id = $2 AND p.etat IN ('inscrit', 'bloque', 'pret', 'parti')
                       AND x.code = 'autorisation_participation' AND x.etat = 'remplie')",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
            .bind(a.etablissement_id)
            .fetch_one(&mut *t)
            .await
            .map_err(db)?;
        let comptes =
            comptes_avec_action(self, &mut t, a.etablissement_id, Action::VoyagesArgent).await?;
        if comptes.is_empty() {
            return Err(refus(
                RefusMetier::Conflit,
                "Aucun compte de comptabilité n'est habilité à l'argent des sorties.",
            ));
        }
        let corps = format!(
            "Inscriptions closes pour la sortie « {} » ({}) : {inscrits} inscrit(s), {signees} autorisation(s) reçue(s).",
            s.titre, s.reference
        );
        for u in &comptes {
            notifier_personne(
                &mut t,
                EnvoiAPlanifier {
                    etablissement_id: a.etablissement_id,
                    user_id: *u,
                    kind: "voyages_compta_cloture",
                    titre: "Sortie : inscriptions closes",
                    corps: &corps,
                    eleve_id: None,
                    notification_id: None,
                    source_type: "systeme",
                    source_id: id,
                    cle_dedup: format!("cloture-compta:{id}:{jour}:{u}"),
                    droit_requis: None,
                    regroupable: false,
                    canaux_voulus: &["email", "push"],
                },
                id,
                Utc::now(),
            )
            .await?;
        }
        journaliser(
            &mut t,
            a,
            id,
            Fait {
                apres: Some(comptes.len().to_string()),
                ..Fait::simple("compta_prevenue")
            },
        )
        .await?;
        t.commit().await.map_err(db)?;
        Ok(comptes.len())
    }

    /// Liste officielle en PDF : participants qui partent et accompagnateurs. Même droit que l'export tableur (porteur, lecture de
    /// toutes les sorties, gestion des participants). Une nouvelle liste remplace l'ancienne sans l'effacer.
    pub async fn voyage_liste_officielle_pdf(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<DocumentVue, EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        if !(acces.porteur || acces.a(Action::VoyagesLire) || acces.a(Action::VoyagesParticipants))
        {
            return Err(interdit());
        }
        if !matches!(
            s.etat.as_str(),
            "ouverte" | "prete" | "en_cours" | "rentree" | "close"
        ) {
            return Err(refus(
                RefusMetier::Conflit,
                "La liste officielle se rend une fois la sortie autorisée.",
            ));
        }
        // Un élève « inscrit » ou « bloqué » dont une autorisation bloquante manque (ou est refusée) ne figure PAS parmi ceux qui
        // partent : il a sa propre section, sous une marque explicite.
        let tous = liste_participants(
            &mut t,
            a,
            &s,
            &[
                "inscrit",
                "bloque",
                "pret",
                "parti",
                "rentre",
                "remis",
                "parti_seul_autorise",
                "absent_depart",
            ],
        )
        .await?;
        let en_attente: std::collections::HashSet<Uuid> = sqlx::query_scalar(
            "SELECT DISTINCT x.participant_id FROM ent_sortie_exigence x
              WHERE x.etablissement_id = $1 AND x.sortie_id = $2 AND x.bloquante
                AND x.etat IN ('attendue', 'a_revoir', 'refusee')",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?
        .into_iter()
        .collect();
        let (manquants, participants): (Vec<_>, Vec<_>) = tous.into_iter().partition(|p| {
            matches!(p.etat.as_str(), "inscrit" | "bloque")
                && (p.etat == "bloque" || en_attente.contains(&p.id))
        });
        let adultes: Vec<(String, Option<String>, String)> = sqlx::query_as(
            "SELECT p.nom, p.prenom, se.role
               FROM ent_sortie_encadrant se
               JOIN ent_personne p ON p.etablissement_id = se.etablissement_id AND p.id = se.personne_id
              WHERE se.etablissement_id = $1 AND se.sortie_id = $2
              ORDER BY CASE se.role WHEN 'responsable' THEN 0 WHEN 'encadrant' THEN 1 ELSE 2 END, p.nom, p.prenom",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let (debut, fin): (String, String) = sqlx::query_as(
            "SELECT to_char($1::timestamptz AT TIME ZONE 'Europe/Paris', 'DD/MM/YYYY'),
                    to_char($2::timestamptz AT TIME ZONE 'Europe/Paris', 'DD/MM/YYYY')",
        )
        .bind(s.debut)
        .bind(s.fin)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        let mut blocs = vec![
            Bloc::Titre(format!("Liste officielle — {}", s.titre)),
            Bloc::Paragraphe(format!(
                "Référence {} · du {} au {} · {}",
                s.reference, debut, fin, s.destination
            )),
            Bloc::Espace,
            Bloc::SousTitre(format!("Élèves ({})", participants.len())),
        ];
        for (i, p) in participants.iter().enumerate() {
            blocs.push(Bloc::Ligne {
                gauche: format!("{}. {} {}", i + 1, p.nom.to_uppercase(), p.prenom),
                droite: p.classe.clone().unwrap_or_default(),
                gras: false,
            });
        }
        if !manquants.is_empty() {
            blocs.push(Bloc::Espace);
            blocs.push(Bloc::SousTitre(format!(
                "Autorisation manquante ou bloquée : ne partent pas en l'état ({})",
                manquants.len()
            )));
            for p in &manquants {
                blocs.push(Bloc::Ligne {
                    gauche: format!("{} {}", p.nom.to_uppercase(), p.prenom),
                    droite: p.classe.clone().unwrap_or_default(),
                    gras: false,
                });
            }
        }
        blocs.push(Bloc::Espace);
        blocs.push(Bloc::SousTitre(format!(
            "Accompagnateurs ({})",
            adultes.len()
        )));
        for (nom, prenom, role) in &adultes {
            blocs.push(Bloc::Ligne {
                gauche: format!(
                    "{} {}",
                    nom.to_uppercase(),
                    prenom.clone().unwrap_or_default()
                )
                .trim()
                .to_string(),
                droite: libelle_role(role).to_string(),
                gras: false,
            });
        }
        let pdf = rendre(
            &format!("ScolIA — liste officielle — {}", s.reference),
            &blocs,
        );
        let (doc, ev) = emettre_document(
            self,
            &mut t,
            a,
            &s,
            "liste_officielle",
            None,
            &format!("liste-officielle-{}.pdf", s.reference),
            &pdf,
        )
        .await?;
        t.commit().await.map_err(db)?;
        self.diffuser_apres_commit(&[ev]);
        Ok(doc)
    }

    /// « Tout marquer comme lu » : les messages de séjour de la personne (ENT). Rend le nombre de messages marqués.
    pub async fn voyages_messages_marquer_lus(&self, a: &Acteur<'_>) -> Result<u64, EntDbError> {
        let mut t = tx(self, a).await?;
        let n = sqlx::query(
            "UPDATE ent_notification SET lu_le = now()
              WHERE etablissement_id = $1 AND destinataire_user_id = $2 AND lu_le IS NULL
                AND kind LIKE 'voyages%'",
        )
        .bind(a.etablissement_id)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?
        .rows_affected();
        t.commit().await.map_err(db)?;
        Ok(n)
    }
}

fn libelle_role(role: &str) -> &'static str {
    match role {
        "responsable" => "Responsable",
        "encadrant" => "Accompagnateur",
        "intervenant" => "Intervenant",
        _ => "Adulte",
    }
}

async fn jour_de_l_etab(conn: &mut PgConnection, etab: Uuid) -> Result<NaiveDate, EntDbError> {
    sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(conn)
        .await
        .map_err(db)
}
