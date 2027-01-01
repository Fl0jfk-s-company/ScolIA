//! Socle 42, lot VE-A (migration 746) : **engagement des familles dans leur espace famille** — le cheminement de la
//! branche `main` (circuit « voyages v2 ») reporté dans ENT. Pas de lien public : chaque titulaire de l'autorité
//! parentale agit depuis **son compte**. Aucune règle d'autorisation n'est dupliquée : la décision signée est
//! écrite par le moteur d'exigences du lot V1 (`voyages_autorisation_decision_recue`), qui revérifie la sortie, la
//! campagne et la qualité du signataire. Ce module ne porte que l'invitation et la preuve :
//!
//! * **une invitation par (participant, titulaire avec compte)**, notifiée dans l'ENT (e-mail ou push selon les
//!   préférences, texte fixe sans nom d'élève) ; un titulaire **sans compte** n'est pas invité ici : il est
//!   compté à l'aperçu et signe au guichet (coupon papier, V1) ;
//! * **page des familles en trame fixe** : titre, dates, point de rendez-vous, prénom de **l'enfant du titulaire**,
//!   jamais de texte libre, jamais un autre élève ; l'ouverture est tracée ;
//! * **instantané** de ce qui a été montré (empreinte) conservé avec la décision ; **calendrier ICS** de la sortie ;
//! * un titulaire ne voit que ses propres invitations : « introuvable » pour tout le reste.
//! * un parent visé par une interdiction en cours, quel qu'en soit l'objet (D-342), n'est pas invité et ne lit plus rien,
//!   même invité avant : la sortie dit où sera l'enfant et à quelle heure.

use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Action;
use serde::Serialize;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::notifications::{notifier_personne, EnvoiAPlanifier};
use crate::ref_commun::{db, introuvable, invalide, Acteur};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::voyages_exigences::AUTORISATION;
use crate::voyages_exigences_repo::DecisionRecue;
use crate::voyages_pdf::{rendre, Bloc};
use crate::voyages_repo::{charger_avec_acces, interdit, journaliser, personne_de, refus, tx, Fait};

const ETATS_ABSENTS: &str = "('propose', 'liste_attente', 'desiste', 'retire', 'exclu_disciplinaire')";

// ───────────────────────── Règles pures ─────────────────────────

fn empreinte(texte: &str) -> String {
    ent_object::sha256_hex(texte.as_bytes())
}

fn ics_texte(s: &str) -> String {
    s.replace('\\', "\\\\").replace(';', "\\;").replace(',', "\\,").replace(['\r', '\n'], " ")
}

fn ics_date(d: DateTime<Utc>) -> String {
    d.format("%Y%m%dT%H%M%SZ").to_string()
}

/// Calendrier ICS d'une sortie : un seul événement, texte fixe, aucune donnée d'élève.
pub(crate) fn construire_ics(uid: Uuid, titre: &str, debut: DateTime<Utc>, fin: DateTime<Utc>, lieu: Option<&str>) -> String {
    let mut v = vec![
        "BEGIN:VCALENDAR".to_string(),
        "VERSION:2.0".to_string(),
        "PRODID:-//ScolIA//Sorties et voyages//FR".to_string(),
        "CALSCALE:GREGORIAN".to_string(),
        "BEGIN:VEVENT".to_string(),
        format!("UID:{uid}@scolia"),
        format!("DTSTAMP:{}", ics_date(Utc::now())),
        format!("DTSTART:{}", ics_date(debut)),
        format!("DTEND:{}", ics_date(fin)),
        format!("SUMMARY:{}", ics_texte(titre)),
    ];
    if let Some(l) = lieu.filter(|l| !l.trim().is_empty()) {
        v.push(format!("LOCATION:{}", ics_texte(l)));
    }
    v.push("END:VEVENT".into());
    v.push("END:VCALENDAR".into());
    v.join("\r\n") + "\r\n"
}

/// Empreinte de ce qui est montré à la famille au moment de la décision.
pub(crate) fn empreinte_vue(titre: &str, debut: DateTime<Utc>, fin: DateTime<Utc>, rdv: Option<&str>, enfant: &str, prix: Option<i64>) -> String {
    // Le prix annoncé fait partie de ce que la famille accepte ; sans prix, l'empreinte reste celle d'avant.
    let prix = prix.map(|p| format!("|{p}")).unwrap_or_default();
    empreinte(&format!("{titre}|{}|{}|{}|{enfant}{prix}", debut.timestamp(), fin.timestamp(), rdv.unwrap_or("")))
}

// ───────────────────────── Vues ─────────────────────────

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ApercuEngagement {
    /// Participants qui partent (état hors proposé, liste d'attente, désisté, retiré, exclu).
    pub participants: i64,
    /// Invitations qui seraient émises (titulaire avec compte, sans invitation active).
    pub a_emettre: i64,
    pub deja_actives: i64,
    /// Titulaires **sans compte** : non invités ici, à faire signer au guichet.
    pub sans_compte: i64,
    /// Participants sans aucun titulaire de l'autorité parentale : à régler avant l'ouverture.
    pub sans_titulaire: i64,
    /// Inscriptions closes (date limite dépassée ou clôture anticipée) : plus d'acceptation depuis l'espace famille.
    pub inscriptions_closes: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct LigneSuiviEngagement {
    pub participant_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub invitations: i64,
    pub ouvertes: i64,
    pub acceptees: i64,
    pub refusees: i64,
}

/// Ce qu'un titulaire voit pour un de ses enfants : trame fixe, rien d'autre.
#[derive(Debug, Clone, Serialize)]
pub struct EngagementFamille {
    pub sortie_id: Uuid,
    pub participant_id: Uuid,
    pub titre: String,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub point_rendez_vous: Option<String>,
    pub enfant_prenom: String,
    /// `accepte`, `refuse` ou absent tant que rien n'est signé.
    pub decision: Option<String>,
    /// Une décision est possible (campagne ouverte, rien de signé par ce titulaire).
    pub signable: bool,
    pub destination_libelle: Option<String>,
    pub paiement_modalites: Option<String>,
    /// Dernier prix annoncé aux familles ; absent tant qu'aucun prix n'est figé.
    pub prix_centimes: Option<i64>,
    /// Inscriptions closes : plus d'acceptation depuis l'espace (le refus reste possible).
    pub inscriptions_closes: bool,
}

#[allow(clippy::type_complexity)]
type LigneFamille = (Uuid, Uuid, String, DateTime<Utc>, DateTime<Utc>, Option<String>, String, Option<String>, Option<String>, Option<String>, Option<String>, Option<i64>, bool);

fn vue_famille(r: LigneFamille) -> EngagementFamille {
    let (sortie_id, participant_id, titre, debut, fin, point_rendez_vous, enfant_prenom, decision, campagne, destination_libelle, paiement_modalites, prix_centimes, inscriptions_closes) = r;
    EngagementFamille {
        sortie_id,
        participant_id,
        titre,
        debut,
        fin,
        point_rendez_vous,
        enfant_prenom,
        signable: campagne.as_deref() == Some("ouverte") && decision.is_none(),
        decision,
        destination_libelle,
        paiement_modalites,
        prix_centimes,
        inscriptions_closes,
    }
}

/// Invitations actives d'une personne (titulaire) pour des participants qui partent encore, si la rubrique « activités » lui est
/// ouverte (6455). Rouverte sous interdiction, elle se lit sans se signer : l'état de la campagne n'est pas rendu.
fn requete_famille(filtre: &str) -> String {
    format!(
        "SELECT s.id, sp.id, s.titre, s.debut, s.fin, s.point_rendez_vous, e.prenom, i.decision,
                CASE WHEN l.agit OR COALESCE(ent_eleve_est_majeur(e.date_naissance, e.date_naissance_precision, e.date_naissance_statut, ent_aujourdhui_etab($1)), false)
                     THEN (SELECT c.statut FROM ent_sortie_campagne c WHERE c.etablissement_id = s.etablissement_id AND c.sortie_id = s.id) END,
                s.destination_libelle, s.paiement_modalites,
                (SELECT x.montant_centimes FROM ent_sortie_prix_fige x
                  WHERE x.etablissement_id = s.etablissement_id AND x.sortie_id = s.id ORDER BY x.rang DESC LIMIT 1),
                (s.inscriptions_closes_le IS NOT NULL OR COALESCE(s.inscription_limite < ent_aujourdhui_etab($1), false))
           FROM ent_sortie_invitation i
           JOIN ent_sortie s ON s.etablissement_id = i.etablissement_id AND s.id = i.sortie_id
           JOIN ent_sortie_participant sp ON sp.etablissement_id = i.etablissement_id AND sp.id = i.participant_id
           JOIN ent_eleve e ON e.etablissement_id = sp.etablissement_id AND e.id = sp.eleve_id
          CROSS JOIN LATERAL (SELECT bool_or(NOT k.restreint) AS agit FROM ent_eleve_lien_activites k
                               WHERE k.etablissement_id = i.etablissement_id AND k.eleve_id = sp.eleve_id
                                 AND k.personne_id = i.personne_id AND k.autorite_parentale) l
          WHERE i.etablissement_id = $1 AND i.personne_id = $2 AND i.revoque_le IS NULL
            AND sp.etat NOT IN {ETATS_ABSENTS}
            AND s.etat IN ('ouverte', 'prete') AND s.debut > now()
            AND CASE WHEN COALESCE(ent_eleve_est_majeur(e.date_naissance, e.date_naissance_precision, e.date_naissance_statut, ent_aujourdhui_etab($1)), false)
                     -- élève majeur : lui seul signe (comme le moteur d'exigences)
                     THEN EXISTS (SELECT 1 FROM ent_personne pe
                                   WHERE pe.etablissement_id = i.etablissement_id AND pe.id = i.personne_id
                                     AND pe.eleve_id = sp.eleve_id AND pe.fusionnee_dans IS NULL)
                     ELSE l.agit IS NOT NULL
                END
            {filtre}
          ORDER BY s.debut, e.prenom"
    )
}

impl PgEnt {
    // ───────────────────────── Famille (compte du titulaire) ─────────────────────────

    /// Mes engagements : une ligne par (sortie, enfant) pour lesquels j'ai une invitation active.
    pub async fn voyages_engagements_famille(&self, a: &Acteur<'_>) -> Result<Vec<EngagementFamille>, EntDbError> {
        let mut t = tx(self, a).await?;
        let Some(personne) = signataire_de(&mut t, a).await? else {
            return Ok(vec![]);
        };
        let rows: Vec<LigneFamille> = sqlx::query_as(&requete_famille(""))
            .bind(a.etablissement_id)
            .bind(personne)
            .fetch_all(&mut *t)
            .await
            .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(rows.into_iter().map(vue_famille).collect())
    }

    /// Ouvre l'engagement d'un de mes enfants (trace l'ouverture). « Introuvable » si ce n'est pas le mien.
    pub async fn voyage_engagement_lire(&self, a: &Acteur<'_>, sortie: Uuid, participant: Uuid) -> Result<EngagementFamille, EntDbError> {
        let mut t = tx(self, a).await?;
        let v = engagement_de(&mut t, a, sortie, participant).await?;
        let personne = signataire_de(&mut t, a).await?.ok_or_else(introuvable)?;
        sqlx::query(
            "UPDATE ent_sortie_invitation SET ouverte_le = COALESCE(ouverte_le, now())
              WHERE etablissement_id = $1 AND participant_id = $2 AND personne_id = $3 AND revoque_le IS NULL",
        )
        .bind(a.etablissement_id)
        .bind(participant)
        .bind(personne)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Calendrier ICS de la sortie d'un de mes enfants.
    pub async fn voyage_engagement_ics(&self, a: &Acteur<'_>, sortie: Uuid, participant: Uuid) -> Result<String, EntDbError> {
        let mut t = tx(self, a).await?;
        let v = engagement_de(&mut t, a, sortie, participant).await?;
        t.commit().await.map_err(db)?;
        Ok(construire_ics(v.sortie_id, &v.titre, v.debut, v.fin, v.point_rendez_vous.as_deref()))
    }

    /// Ma réponse signée, en PDF : ce que le serveur a enregistré (décision, date, empreinte de ce qui était affiché). Ce n'est pas
    /// une signature électronique qualifiée. Si le dossier a changé depuis, le document le dit.
    pub async fn voyage_engagement_pdf(&self, a: &Acteur<'_>, sortie: Uuid, participant: Uuid) -> Result<Vec<u8>, EntDbError> {
        let mut t = tx(self, a).await?;
        let v = engagement_de(&mut t, a, sortie, participant).await?;
        let personne = signataire_de(&mut t, a).await?.ok_or_else(introuvable)?;
        let ligne: Option<(Option<String>, Option<String>, Option<String>, Option<i64>)> = sqlx::query_as(
            "SELECT to_char(i.signee_le AT TIME ZONE 'Europe/Paris', 'DD/MM/YYYY à HH24:MI'), i.vue_sha256,
                    (SELECT btrim(coalesce(p.prenom, '') || ' ' || p.nom) FROM ent_personne p WHERE p.etablissement_id = i.etablissement_id AND p.id = i.personne_id),
                    (SELECT x.montant_centimes FROM ent_sortie_prix_fige x
                      WHERE x.etablissement_id = i.etablissement_id AND x.sortie_id = i.sortie_id AND x.fige_le <= i.signee_le ORDER BY x.rang DESC LIMIT 1)
               FROM ent_sortie_invitation i
              WHERE i.etablissement_id = $1 AND i.participant_id = $2 AND i.personne_id = $3 AND i.revoque_le IS NULL AND i.decision IS NOT NULL",
        )
        .bind(a.etablissement_id)
        .bind(participant)
        .bind(personne)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?;
        let Some((Some(signee), Some(sha), signataire, prix)) = ligne else {
            return Err(refus(RefusMetier::Conflit, "Vous n'avez pas encore répondu pour cette sortie."));
        };
        let dates: (String, String) = sqlx::query_as(
            "SELECT to_char($1::timestamptz AT TIME ZONE 'Europe/Paris', 'DD/MM/YYYY à HH24:MI'),
                    to_char($2::timestamptz AT TIME ZONE 'Europe/Paris', 'DD/MM/YYYY à HH24:MI')",
        )
        .bind(v.debut)
        .bind(v.fin)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        let inchange = empreinte_vue(&v.titre, v.debut, v.fin, v.point_rendez_vous.as_deref(), &v.enfant_prenom, prix) == sha;
        let reponse = if v.decision.as_deref() == Some("accepte") { "J'accepte" } else { "Je refuse" };
        let mut blocs = vec![
            Bloc::Titre(format!("Engagement de la famille — {}", v.titre)),
            Bloc::Paragraphe(format!("Élève : {}", v.enfant_prenom)),
            Bloc::Paragraphe(format!("Du {} au {}", dates.0, dates.1)),
        ];
        if let Some(d) = &v.destination_libelle {
            blocs.push(Bloc::Paragraphe(format!("Destination : {d}")));
        }
        if let Some(r) = &v.point_rendez_vous {
            blocs.push(Bloc::Paragraphe(format!("Rendez-vous : {r}")));
        }
        if let Some(p) = prix {
            blocs.push(Bloc::Paragraphe(format!("Prix affiché : {} €", crate::voyages_argent::euros(p))));
        }
        if let Some(m) = &v.paiement_modalites {
            blocs.push(Bloc::Paragraphe(format!("Paiement : {m}")));
        }
        blocs.push(Bloc::Espace);
        blocs.push(Bloc::SousTitre(format!("Réponse : {reponse}")));
        blocs.push(Bloc::Paragraphe(format!(
            "Donnée par {} depuis son espace personnel le {signee}.",
            signataire.unwrap_or_else(|| "le titulaire du compte".into())
        )));
        blocs.push(Bloc::Paragraphe(format!("Empreinte de ce qui était affiché à la réponse (SHA-256) : {sha}")));
        if !inchange {
            blocs.push(Bloc::Paragraphe("Attention : le dossier de la sortie a changé depuis cette réponse. Les informations ci-dessus sont celles d'aujourd'hui.".into()));
        }
        Ok(rendre(&format!("ScolIA — engagement de la famille — {}", v.titre), &blocs))
    }

    /// Signe (`accepte` ou `refuse`) pour mon enfant. La décision est écrite par le moteur d'exigences, qui
    /// revérifie la sortie, la campagne et mon autorité parentale ; la preuve est posée sur l'invitation.
    /// `prix_vu` : le prix affiché à la famille ; s'il a changé depuis, l'accord est refusé et la carte se relit.
    /// Retourne seulement ce que ce titulaire a fait : `refusee`, `remplie` (autorisation complète) ou `attendue`
    /// (en attente) ; jamais la position de l'autre.
    pub async fn voyage_engagement_signer(&self, a: &Acteur<'_>, sortie: Uuid, participant: Uuid, decision: &str, prix_vu: Option<i64>) -> Result<String, EntDbError> {
        if !matches!(decision, "accepte" | "refuse") {
            return Err(invalide());
        }
        let (personne, sha, jour) = {
            let mut t = tx(self, a).await?;
            let personne = signataire_de(&mut t, a).await?.ok_or_else(introuvable)?;
            let v = engagement_de(&mut t, a, sortie, participant).await?;
            if v.decision.is_some() {
                return Err(refus(RefusMetier::Conflit, "Vous avez déjà répondu pour cette sortie."));
            }
            if !v.signable {
                return Err(refus(RefusMetier::Conflit, "Les signatures ne sont pas ouvertes pour cette sortie."));
            }
            // Inscriptions closes : le refus reste possible, l'acceptation non (le guichet du secrétariat reste ouvert).
            if decision == "accepte" && crate::voyages_cloture::etat_inscriptions(&mut t, a.etablissement_id, sortie).await?.closes {
                return Err(refus(RefusMetier::Conflit, "Les inscriptions sont closes : adressez-vous au secrétariat."));
            }
            if decision == "accepte" && prix_vu != v.prix_centimes {
                return Err(refus(RefusMetier::Conflit, "Le prix de la sortie a changé : relisez-le avant de donner votre accord."));
            }
            let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)").bind(a.etablissement_id).fetch_one(&mut *t).await.map_err(db)?;
            let sha = empreinte_vue(&v.titre, v.debut, v.fin, v.point_rendez_vous.as_deref(), &v.enfant_prenom, v.prix_centimes);
            t.commit().await.map_err(db)?;
            (personne, sha, jour)
        };
        let etat = self
            .voyages_autorisation_decision_recue(
                a.etablissement_id,
                DecisionRecue {
                    sortie_id: sortie,
                    participant_id: participant,
                    code: AUTORISATION.to_string(),
                    decision: decision.to_string(),
                    signataire_personne_id: personne,
                    signee_le: jour,
                    reference_externe: None,
                },
            )
            .await?;
        let mut t = tx(self, a).await?;
        sqlx::query(
            "UPDATE ent_sortie_invitation SET decision = $4, signee_le = now(), vue_sha256 = $5
              WHERE etablissement_id = $1 AND participant_id = $2 AND personne_id = $3 AND revoque_le IS NULL AND decision IS NULL",
        )
        .bind(a.etablissement_id)
        .bind(participant)
        .bind(personne)
        .bind(decision)
        .bind(sha)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        // Un refus ou une autre réserve venus de l'autre titulaire ne se distinguent pas d'une simple attente.
        Ok(match decision {
            "accepte" if etat != "remplie" => "attendue".to_string(),
            _ => etat,
        })
    }

    // ───────────────────────── Gestion (organisateur) ─────────────────────────

    /// Aperçu des invitations : calculé par le serveur, rien n'est émis.
    pub async fn voyage_engagement_apercu(&self, a: &Acteur<'_>, id: Uuid) -> Result<ApercuEngagement, EntDbError> {
        let mut t = tx(self, a).await?;
        let (_, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        garde_gestion(&acces)?;
        let ap = apercu_de(&mut t, a.etablissement_id, id).await?;
        t.commit().await.map_err(db)?;
        Ok(ap)
    }

    /// Émet une invitation par (participant, titulaire avec compte) sans invitation active et notifie le compte
    /// (texte fixe). Exige la confirmation de l'organisateur après l'aperçu et une campagne d'autorisations
    /// ouverte. Retourne l'aperçu après émission.
    pub async fn voyage_engagement_envoyer(&self, a: &Acteur<'_>, id: Uuid, confirme: bool) -> Result<ApercuEngagement, EntDbError> {
        if !confirme {
            return Err(refus(RefusMetier::Invalide, "Confirmez l'envoi après avoir lu l'aperçu."));
        }
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        garde_gestion(&acces)?;
        let statut: Option<String> = sqlx::query_scalar("SELECT statut FROM ent_sortie_campagne WHERE etablissement_id = $1 AND sortie_id = $2")
            .bind(a.etablissement_id)
            .bind(id)
            .fetch_optional(&mut *t)
            .await
            .map_err(db)?;
        if s.nature != "facultative" || statut.as_deref() != Some("ouverte") {
            return Err(refus(RefusMetier::Conflit, "La campagne d'autorisations n'est pas ouverte pour cette sortie."));
        }
        let cibles = cibles_a_inviter(&mut t, a.etablissement_id, id).await?;
        for (participant, fiche, user, eleve) in &cibles {
            let personne = match fiche {
                Some(p) => *p,
                None => fiche_de_l_eleve(&mut t, a.etablissement_id, *eleve).await?,
            };
            let invitation = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_sortie_invitation (id, etablissement_id, sortie_id, participant_id, personne_id, cree_par_user_id)
                 VALUES ($1,$2,$3,$4,$5,$6)",
            )
            .bind(invitation)
            .bind(a.etablissement_id)
            .bind(id)
            .bind(participant)
            .bind(personne)
            .bind(a.user_id)
            .execute(&mut *t)
            .await
            .map_err(db)?;
            // Texte FIXE : ni nom d'élève ni coordonnée ; la plage calme et les canaux suivent les préférences.
            let corps = format!("Une sortie est ouverte aux inscriptions : « {} ». Ouvrez-la dans votre espace pour répondre.", s.titre);
            notifier_personne(
                &mut t,
                EnvoiAPlanifier {
                    etablissement_id: a.etablissement_id,
                    user_id: *user,
                    kind: "voyages_engagement_invitation",
                    titre: "Sortie à autoriser",
                    corps: &corps,
                    eleve_id: None,
                    notification_id: None,
                    source_type: "systeme",
                    source_id: invitation,
                    cle_dedup: format!("engagement:{invitation}"),
                    droit_requis: None,
                    regroupable: false,
                    canaux_voulus: &["email", "push"],
                },
                invitation,
                Utc::now(),
            )
            .await?;
        }
        journaliser(&mut t, a, id, Fait { champ: Some("invitations"), apres: Some(cibles.len().to_string()), ..Fait::simple("engagement_invitations_emises") })
            .await?;
        let ap = apercu_de(&mut t, a.etablissement_id, id).await?;
        t.commit().await.map_err(db)?;
        Ok(ap)
    }

    /// Suivi par participant : nombres seulement (invitations, ouvertes, acceptées, refusées). Aucune coordonnée.
    pub async fn voyage_engagement_suivi(&self, a: &Acteur<'_>, id: Uuid) -> Result<Vec<LigneSuiviEngagement>, EntDbError> {
        let mut t = tx(self, a).await?;
        let (_, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        garde_gestion(&acces)?;
        let rows: Vec<(Uuid, String, String, i64, i64, i64, i64)> = sqlx::query_as(&format!(
            "SELECT sp.id, e.nom, e.prenom,
                    COUNT(i.id) FILTER (WHERE i.revoque_le IS NULL),
                    COUNT(i.id) FILTER (WHERE i.revoque_le IS NULL AND i.ouverte_le IS NOT NULL),
                    COUNT(i.id) FILTER (WHERE i.revoque_le IS NULL AND i.decision = 'accepte'),
                    COUNT(i.id) FILTER (WHERE i.revoque_le IS NULL AND i.decision = 'refuse')
               FROM ent_sortie_participant sp
               JOIN ent_eleve e ON e.etablissement_id = sp.etablissement_id AND e.id = sp.eleve_id
               LEFT JOIN ent_sortie_invitation i ON i.etablissement_id = sp.etablissement_id AND i.participant_id = sp.id
              WHERE sp.etablissement_id = $1 AND sp.sortie_id = $2 AND sp.etat NOT IN {ETATS_ABSENTS}
              GROUP BY sp.id, e.nom, e.prenom
              ORDER BY e.nom, e.prenom"
        ))
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|(participant_id, nom, prenom, invitations, ouvertes, acceptees, refusees)| LigneSuiviEngagement {
                participant_id,
                nom,
                prenom,
                invitations,
                ouvertes,
                acceptees,
                refusees,
            })
            .collect())
    }

    /// Révoque les invitations non signées de la sortie (ou celles d'un participant). Une invitation signée reste.
    pub async fn voyage_engagement_revoquer(&self, a: &Acteur<'_>, id: Uuid, participant: Option<Uuid>) -> Result<u64, EntDbError> {
        let mut t = tx(self, a).await?;
        let (_, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        garde_gestion(&acces)?;
        let n = sqlx::query(
            "UPDATE ent_sortie_invitation SET revoque_le = now()
              WHERE etablissement_id = $1 AND sortie_id = $2 AND revoque_le IS NULL AND decision IS NULL
                AND ($3::uuid IS NULL OR participant_id = $3)",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(participant)
        .execute(&mut *t)
        .await
        .map_err(db)?
        .rows_affected();
        journaliser(&mut t, a, id, Fait { apres: Some(n.to_string()), ..Fait::simple("engagement_invitations_revoquees") }).await?;
        t.commit().await.map_err(db)?;
        Ok(n)
    }
}

pub(crate) async fn engagement_de(conn: &mut PgConnection, a: &Acteur<'_>, sortie: Uuid, participant: Uuid) -> Result<EngagementFamille, EntDbError> {
    let personne = signataire_de(conn, a).await?.ok_or_else(introuvable)?;
    let rows: Vec<LigneFamille> = sqlx::query_as(&requete_famille("AND s.id = $3 AND sp.id = $4"))
        .bind(a.etablissement_id)
        .bind(personne)
        .bind(sortie)
        .bind(participant)
        .fetch_all(conn)
        .await
        .map_err(db)?;
    rows.into_iter().next().map(vue_famille).ok_or_else(introuvable)
}

pub(crate) fn garde_gestion(acces: &crate::voyages_repo::Acces) -> Result<(), EntDbError> {
    if acces.gere(Action::VoyagesParticipants) {
        Ok(())
    } else if acces.detail() {
        Err(interdit())
    } else {
        Err(introuvable())
    }
}

/// (participant, personne, compte) pour les titulaires **avec compte** sans invitation active.
/// Personne à inviter : participant, fiche (absente pour un élève majeur qui n'en a pas encore), compte, élève.
type Cible = (Uuid, Option<Uuid>, Uuid, Uuid);

/// Élève mineur : ses titulaires avec compte. Élève majeur : lui-même, par **son compte élève** (`ent_eleve_compte` ; sa fiche de
/// personne ne porte aucun compte), comme le moteur d'exigences qui n'accepte que sa signature.
async fn cibles_a_inviter(conn: &mut PgConnection, etab: Uuid, sortie: Uuid) -> Result<Vec<Cible>, EntDbError> {
    sqlx::query_as(&format!(
        "SELECT DISTINCT sp.id, k.personne_id, k.user_id, sp.eleve_id
           FROM ent_sortie_participant sp
           JOIN ent_eleve e ON e.etablissement_id = sp.etablissement_id AND e.id = sp.eleve_id
           JOIN ent_eleve_lien_activites_sollicitable k ON k.etablissement_id = sp.etablissement_id AND k.eleve_id = sp.eleve_id
          WHERE sp.etablissement_id = $1 AND sp.sortie_id = $2 AND sp.etat NOT IN {ETATS_ABSENTS}
            AND NOT COALESCE(ent_eleve_est_majeur(e.date_naissance, e.date_naissance_precision, e.date_naissance_statut, ent_aujourdhui_etab($1)), false)
            AND k.autorite_parentale AND NOT k.restreint AND k.user_id IS NOT NULL
            AND NOT EXISTS (SELECT 1 FROM ent_sortie_invitation x
                             WHERE x.etablissement_id = sp.etablissement_id AND x.participant_id = sp.id
                               AND x.personne_id = k.personne_id AND x.revoque_le IS NULL)
         UNION
         SELECT sp.id, pe.id, ec.user_id, sp.eleve_id
           FROM ent_sortie_participant sp
           JOIN ent_eleve e ON e.etablissement_id = sp.etablissement_id AND e.id = sp.eleve_id
           JOIN ent_eleve_compte ec ON ec.etablissement_id = sp.etablissement_id AND ec.eleve_id = sp.eleve_id
           LEFT JOIN ent_personne pe ON pe.etablissement_id = sp.etablissement_id AND pe.eleve_id = sp.eleve_id
                AND pe.fusionnee_dans IS NULL
          WHERE sp.etablissement_id = $1 AND sp.sortie_id = $2 AND sp.etat NOT IN {ETATS_ABSENTS}
            AND COALESCE(ent_eleve_est_majeur(e.date_naissance, e.date_naissance_precision, e.date_naissance_statut, ent_aujourdhui_etab($1)), false)
            AND NOT EXISTS (SELECT 1 FROM ent_sortie_invitation x
                             WHERE x.etablissement_id = sp.etablissement_id AND x.participant_id = sp.id
                               AND x.personne_id = pe.id AND x.revoque_le IS NULL)"
    ))
    .bind(etab)
    .bind(sortie)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// Fiche de personne d'un élève majeur (créée si absente, **sans compte** : l'élève agit avec son compte élève).
async fn fiche_de_l_eleve(conn: &mut PgConnection, etab: Uuid, eleve: Uuid) -> Result<Uuid, EntDbError> {
    sqlx::query_scalar(
        "INSERT INTO ent_personne (id, etablissement_id, nom, prenom, eleve_id, source)
         SELECT gen_random_uuid(), e.etablissement_id, e.nom, e.prenom, e.id, 'saisie'
           FROM ent_eleve e WHERE e.etablissement_id = $1 AND e.id = $2
         ON CONFLICT (etablissement_id, eleve_id) WHERE eleve_id IS NOT NULL DO UPDATE SET eleve_id = EXCLUDED.eleve_id
         RETURNING id",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_one(conn)
    .await
    .map_err(db)
}

/// Fiche avec laquelle le compte connecté signe : celle de l'élève pour un compte élève, sinon la sienne.
async fn signataire_de(conn: &mut PgConnection, a: &Acteur<'_>) -> Result<Option<Uuid>, EntDbError> {
    let eleve: Option<Uuid> = sqlx::query_scalar(
        "SELECT p.id FROM ent_eleve_compte ec
           JOIN ent_personne p ON p.etablissement_id = ec.etablissement_id AND p.eleve_id = ec.eleve_id AND p.fusionnee_dans IS NULL
          WHERE ec.etablissement_id = $1 AND ec.user_id = $2",
    )
    .bind(a.etablissement_id)
    .bind(a.user_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    match eleve {
        Some(id) => Ok(Some(id)),
        None => personne_de(conn, a).await,
    }
}

async fn apercu_de(conn: &mut PgConnection, etab: Uuid, sortie: Uuid) -> Result<ApercuEngagement, EntDbError> {
    let participants: i64 = sqlx::query_scalar(&format!(
        "SELECT COUNT(*) FROM ent_sortie_participant WHERE etablissement_id = $1 AND sortie_id = $2 AND etat NOT IN {ETATS_ABSENTS}"
    ))
    .bind(etab)
    .bind(sortie)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let a_emettre = cibles_a_inviter(&mut *conn, etab, sortie).await?.len() as i64;
    let deja_actives: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM ent_sortie_invitation WHERE etablissement_id = $1 AND sortie_id = $2 AND revoque_le IS NULL",
    )
    .bind(etab)
    .bind(sortie)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let sans_compte: i64 = sqlx::query_scalar(&format!(
        "SELECT (SELECT COUNT(DISTINCT (sp.id, k.personne_id))
                   FROM ent_sortie_participant sp
                   JOIN ent_eleve e ON e.etablissement_id = sp.etablissement_id AND e.id = sp.eleve_id
                   JOIN ent_eleve_lien_activites_sollicitable k ON k.etablissement_id = sp.etablissement_id AND k.eleve_id = sp.eleve_id
                  WHERE sp.etablissement_id = $1 AND sp.sortie_id = $2 AND sp.etat NOT IN {ETATS_ABSENTS}
                    AND NOT COALESCE(ent_eleve_est_majeur(e.date_naissance, e.date_naissance_precision, e.date_naissance_statut, ent_aujourdhui_etab($1)), false)
                    AND k.autorite_parentale AND NOT k.restreint AND k.user_id IS NULL)
              + (SELECT COUNT(*)
                   FROM ent_sortie_participant sp
                   JOIN ent_eleve e ON e.etablissement_id = sp.etablissement_id AND e.id = sp.eleve_id
                  WHERE sp.etablissement_id = $1 AND sp.sortie_id = $2 AND sp.etat NOT IN {ETATS_ABSENTS}
                    AND COALESCE(ent_eleve_est_majeur(e.date_naissance, e.date_naissance_precision, e.date_naissance_statut, ent_aujourdhui_etab($1)), false)
                    AND NOT EXISTS (SELECT 1 FROM ent_eleve_compte ec
                                     WHERE ec.etablissement_id = sp.etablissement_id AND ec.eleve_id = sp.eleve_id))"
    ))
    .bind(etab)
    .bind(sortie)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let sans_titulaire: i64 = sqlx::query_scalar(&format!(
        "SELECT COUNT(*) FROM ent_sortie_participant sp
           JOIN ent_eleve e ON e.etablissement_id = sp.etablissement_id AND e.id = sp.eleve_id
          WHERE sp.etablissement_id = $1 AND sp.sortie_id = $2 AND sp.etat NOT IN {ETATS_ABSENTS}
            AND NOT COALESCE(ent_eleve_est_majeur(e.date_naissance, e.date_naissance_precision, e.date_naissance_statut, ent_aujourdhui_etab($1)), false)
            AND NOT EXISTS (SELECT 1 FROM ent_eleve_lien_activites_sollicitable k
                             WHERE k.etablissement_id = sp.etablissement_id AND k.eleve_id = sp.eleve_id
                               AND k.autorite_parentale AND NOT k.restreint)"
    ))
    .bind(etab)
    .bind(sortie)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let inscriptions_closes = crate::voyages_cloture::etat_inscriptions(&mut *conn, etab, sortie).await?.closes;
    Ok(ApercuEngagement { participants, a_emettre, deja_actives, sans_compte, sans_titulaire, inscriptions_closes })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ics_texte_fixe_et_echappe() {
        let d = DateTime::parse_from_rfc3339("2027-04-19T07:30:00Z").unwrap().with_timezone(&Utc);
        let f = DateTime::parse_from_rfc3339("2027-04-23T18:00:00Z").unwrap().with_timezone(&Utc);
        let ics = construire_ics(Uuid::nil(), "Londres; classe, 3e", d, f, Some("Gare\nde l'Est"));
        assert!(ics.starts_with("BEGIN:VCALENDAR\r\n") && ics.ends_with("END:VCALENDAR\r\n"));
        assert!(ics.contains("DTSTART:20270419T073000Z"));
        assert!(ics.contains("SUMMARY:Londres\\; classe\\, 3e"));
        assert!(ics.contains("LOCATION:Gare de l'Est"));
        assert!(!construire_ics(Uuid::nil(), "x", d, f, None).contains("LOCATION"));
    }

    #[test]
    fn instantane_change_avec_ce_qui_est_montre() {
        let d = Utc::now();
        let f = d + chrono::Duration::days(2);
        let base = empreinte_vue("Londres", d, f, Some("Cour"), "Léa", None);
        assert_eq!(base.len(), 64);
        assert_eq!(base, empreinte_vue("Londres", d, f, Some("Cour"), "Léa", None));
        assert_ne!(base, empreinte_vue("Londres", d, f, Some("Gare"), "Léa", None));
        assert_ne!(base, empreinte_vue("Londres", d, f, Some("Cour"), "Zoé", None));
        assert_ne!(base, empreinte_vue("Londres", d, f, Some("Cour"), "Léa", Some(2200)));
    }
}
