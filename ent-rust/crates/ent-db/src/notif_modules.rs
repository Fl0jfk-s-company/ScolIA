//! Branchement des notifications des modules récents (compta, paiements, examens, post-bac, CDI) sur le **service de
//! notifications existant** (`notifications::notifier_personne` : message dans l'ENT, puis envois e-mail et **push mobile**
//! selon les préférences de la personne) et sur l'à-faire unifié (socle 29, `afaire`).
//!
//! * Une seule voie : aucun module n'écrit lui-même dans `ent_notification` ni dans `ent_notification_envoi`.
//! * Idempotent : la clé de dédoublonnage et l'identifiant d'événement d'une notification sont **déduits** d'une clé
//!   métier (`uuid_stable`), donc un rejeu, une double soumission ou un passage quotidien relancé n'envoient rien de plus.
//! * Les textes ne portent ni montant, ni motif, ni nom d'élève (écran verrouillé, boîte partagée).
//! * Les porteurs d'un droit sont **calculés** à l'envoi (droits effectifs, délégations comprises), jamais saisis.

use crate::notifications::{notifier_personne, EnvoiAPlanifier};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{NaiveDate, Utc};
use ent_auth::{Action, Role};
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use uuid::Uuid;

/// Canaux voulus par ces modules : e-mail et push (le SMS reste réservé aux avis qui l'ont choisi explicitement).
pub(crate) const CANAUX_EMAIL_PUSH: &[&str] = &["email", "push"];

/// Identifiant stable (v8, SHA-256) d'une clé métier : sert d'événement source de la notification.
pub(crate) fn uuid_stable(cle: &str) -> Uuid {
    let mut h = Sha256::new();
    h.update(b"notif_modules|");
    h.update(cle.as_bytes());
    let d = h.finalize();
    let mut o = [0u8; 16];
    o.copy_from_slice(&d[..16]);
    o[6] = (o[6] & 0x0f) | 0x80;
    o[8] = (o[8] & 0x3f) | 0x80;
    Uuid::from_bytes(o)
}

/// Un avis métier à remettre à des comptes.
pub(crate) struct Avis<'a> {
    pub etablissement_id: Uuid,
    /// Nature (`brique.evenement`), stable.
    pub kind: &'a str,
    pub titre: &'a str,
    pub corps: &'a str,
    pub eleve_id: Option<Uuid>,
    /// Objet métier concerné (facture, rejet, prêt, colle…).
    pub objet_id: Uuid,
    /// Clé métier du fait : une même clé n'est jamais remise deux fois à la même personne.
    pub cle: String,
}

/// Remet l'avis à chaque compte (ENT puis e-mail et push selon ses préférences). Rend le nombre d'envois externes planifiés.
/// Un compte en double dans `comptes` est traité une fois.
pub(crate) async fn notifier_comptes(
    conn: &mut PgConnection,
    avis: &Avis<'_>,
    comptes: &[Uuid],
) -> Result<usize, EntDbError> {
    let mut vus = std::collections::HashSet::new();
    let source = uuid_stable(&avis.cle);
    let maintenant = Utc::now();
    let mut envois = 0usize;
    for user in comptes {
        if !vus.insert(*user) {
            continue;
        }
        envois += notifier_personne(
            conn,
            EnvoiAPlanifier {
                etablissement_id: avis.etablissement_id,
                user_id: *user,
                kind: avis.kind,
                titre: avis.titre,
                corps: avis.corps,
                eleve_id: avis.eleve_id,
                notification_id: None,
                source_type: "systeme",
                source_id: avis.objet_id,
                cle_dedup: avis.cle.clone(),
                droit_requis: None,
                regroupable: false,
                canaux_voulus: CANAUX_EMAIL_PUSH,
            },
            source,
            maintenant,
        )
        .await?;
    }
    Ok(envois)
}

/// Compte (utilisateur) d'un agent de l'établissement, s'il en a un.
pub(crate) async fn compte_de_agent(
    conn: &mut PgConnection,
    etab: Uuid,
    agent: Uuid,
) -> Result<Option<Uuid>, EntDbError> {
    let r: Option<(Option<Uuid>,)> = sqlx::query_as(
        "SELECT p.user_id FROM ent_agent a
           JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
          WHERE a.etablissement_id = $1 AND a.id = $2",
    )
    .bind(etab)
    .bind(agent)
    .fetch_optional(&mut *conn)
    .await
    .map_err(crate::ref_commun::db)?;
    Ok(r.and_then(|x| x.0))
}

/// Comptes à prévenir d'une convocation d'examen : le compte de l'élève (quel que soit son âge) et ses responsables sollicitables
/// avec autorité parentale, jamais un parent visé par une interdiction (il ne lit pas non plus la convocation) ; pour un
/// élève **majeur**, les responsables ne reçoivent la copie que si la règle de l'établissement
/// `copie_convocation_majeur` le veut (défaut : oui, comme la lecture des convocations).
pub(crate) async fn comptes_convoques(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
) -> Result<Vec<Uuid>, EntDbError> {
    let l: Vec<(Uuid,)> = sqlx::query_as(
        "SELECT DISTINCT user_id FROM (
            SELECT ec.user_id FROM ent_eleve_compte ec
             WHERE ec.etablissement_id = $1 AND ec.eleve_id = $2 AND ec.user_id IS NOT NULL
            UNION ALL
            SELECT l.user_id
              FROM ent_eleve_lien_famille_sollicitable l
              JOIN ent_eleve m ON m.etablissement_id = l.etablissement_id AND m.id = l.eleve_id
             WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND l.user_id IS NOT NULL AND l.autorite_parentale
               AND (NOT coalesce(ent_eleve_est_majeur(m.date_naissance, m.date_naissance_precision, m.date_naissance_statut,
                                                      ent_aujourdhui_etab($1)), false)
                    OR coalesce((SELECT r.copie_convocation_majeur FROM ent_exa_regle r WHERE r.etablissement_id = $1), true))) x
          ORDER BY user_id",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_all(&mut *conn)
    .await
    .map_err(crate::ref_commun::db)?;
    Ok(l.into_iter().map(|r| r.0).collect())
}

/// Convocations d'une épreuve prévue (socle 38) : chaque candidat inscrit et placé (ou le seul `candidat`) est prévenu, avec ses
/// responsables selon la règle ci-dessus. La clé porte la salle, la table, l'heure et la version de l'épreuve : un placement
/// rejoué à l'identique ne renvoie rien, un changement de place, d'heure ou de matériel renvoie « convocation mise à jour ».
/// Le texte ne dit ni la matière ni la salle (écran verrouillé) : la convocation se lit dans l'ENT. Rend le nombre de candidats prévenus.
pub(crate) async fn convocations_epreuve(
    conn: &mut PgConnection,
    etab: Uuid,
    epreuve: Uuid,
    candidat: Option<Uuid>,
) -> Result<usize, EntDbError> {
    // Rien ne part tant que l'organisateur n'a pas envoyé les convocations de l'épreuve.
    let lignes: Vec<(Uuid, Uuid, Uuid, i16, chrono::DateTime<Utc>, i32)> = sqlx::query_as(
        "SELECT c.id, c.eleve_id, p.salle_epreuve_id, p.numero_table, ep.debut, ep.version
           FROM ent_exa_candidat c
           JOIN ent_exa_epreuve ep ON ep.etablissement_id = c.etablissement_id AND ep.id = c.epreuve_id AND ep.etat = 'prevue'
           JOIN ent_exa_place p ON p.etablissement_id = c.etablissement_id AND p.candidat_id = c.id
          WHERE c.etablissement_id = $1 AND c.epreuve_id = $2 AND c.retire_le IS NULL AND c.statut = 'inscrit'
            AND ep.convocations_envoyees_le IS NOT NULL
            AND ($3::uuid IS NULL OR c.id = $3)
          ORDER BY c.id",
    )
    .bind(etab)
    .bind(epreuve)
    .bind(candidat)
    .fetch_all(&mut *conn)
    .await
    .map_err(crate::ref_commun::db)?;
    let mut n = 0;
    for (cand, eleve, salle, table, debut, version) in lignes {
        let comptes = comptes_convoques(conn, etab, eleve).await?;
        if comptes.is_empty() {
            continue;
        }
        let avis = Avis {
            etablissement_id: etab,
            kind: "examens.convocation",
            titre: "Convocation à une épreuve",
            corps: "Votre convocation à une épreuve est disponible ou a été mise à jour : date, heure, salle et table se lisent dans ScolIA.",
            eleve_id: Some(eleve),
            objet_id: cand,
            cle: format!("exa:convocation:{cand}:{salle}:{table}:{}:{version}", debut.timestamp()),
        };
        notifier_comptes(conn, &avis, &comptes).await?;
        n += 1;
    }
    Ok(n)
}

/// Épreuve annulée : les candidats inscrits (et leurs responsables, mêmes règles) en sont prévenus. À appeler **avant** le retrait
/// des candidats. Rend le nombre de candidats prévenus.
pub(crate) async fn annulation_epreuve(
    conn: &mut PgConnection,
    etab: Uuid,
    epreuve: Uuid,
) -> Result<usize, EntDbError> {
    let lignes: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT c.id, c.eleve_id FROM ent_exa_candidat c
          WHERE c.etablissement_id = $1 AND c.epreuve_id = $2 AND c.retire_le IS NULL AND c.statut = 'inscrit'
          ORDER BY c.id",
    )
    .bind(etab)
    .bind(epreuve)
    .fetch_all(&mut *conn)
    .await
    .map_err(crate::ref_commun::db)?;
    let mut n = 0;
    for (cand, eleve) in lignes {
        let comptes = comptes_convoques(conn, etab, eleve).await?;
        if comptes.is_empty() {
            continue;
        }
        let avis = Avis {
            etablissement_id: etab,
            kind: "examens.epreuve_annulee",
            titre: "Épreuve annulée",
            corps: "Une épreuve pour laquelle vous étiez convoqué(e) est annulée. Consultez ScolIA pour les suites.",
            eleve_id: Some(eleve),
            objet_id: cand,
            cle: format!("exa:annulee:{cand}"),
        };
        notifier_comptes(conn, &avis, &comptes).await?;
        n += 1;
    }
    Ok(n)
}

/// Comptes des étudiants du trinôme à la date de la colle (compte de l'étudiant seulement : les étudiants post-bac sont des adultes
/// qui gèrent leur planning ; aucune copie aux responsables).
pub(crate) async fn comptes_trinome(
    conn: &mut PgConnection,
    etab: Uuid,
    trinome: Uuid,
    creneau: chrono::DateTime<Utc>,
) -> Result<Vec<Uuid>, EntDbError> {
    let l: Vec<(Uuid,)> = sqlx::query_as(
        "SELECT DISTINCT ec.user_id FROM ent_cpge_trinome_membre m
           JOIN ent_eleve_compte ec ON ec.etablissement_id = m.etablissement_id AND ec.eleve_id = m.eleve_id
          WHERE m.etablissement_id = $1 AND m.trinome_id = $2
            AND m.du <= ($3 AT TIME ZONE 'Europe/Paris')::date
            AND (m.au IS NULL OR m.au > ($3 AT TIME ZONE 'Europe/Paris')::date)
            AND ec.user_id IS NOT NULL
          ORDER BY ec.user_id",
    )
    .bind(etab)
    .bind(trinome)
    .bind(creneau)
    .fetch_all(&mut *conn)
    .await
    .map_err(crate::ref_commun::db)?;
    Ok(l.into_iter().map(|r| r.0).collect())
}

/// Colloscope publié (socle 51) : les étudiants des trinômes concernés et les colleurs ayant des colles prévues sont prévenus (ENT,
/// e-mail, push). Une version publiée qui en remplace une autre prévient de la même façon (les colles à venir ont pu changer).
/// À appeler **après** le passage des colles à « prévue ». Rend le nombre de personnes prévenues.
pub(crate) async fn colloscope_publie(
    conn: &mut PgConnection,
    etab: Uuid,
    colloscope: Uuid,
) -> Result<usize, EntDbError> {
    let etudiants: Vec<(Uuid,)> = sqlx::query_as(
        "SELECT DISTINCT ec.user_id
           FROM ent_cpge_colle c
           JOIN ent_cpge_trinome_membre m ON m.etablissement_id = c.etablissement_id AND m.trinome_id = c.trinome_id
            AND m.du <= (c.creneau_debut AT TIME ZONE 'Europe/Paris')::date
            AND (m.au IS NULL OR m.au > (c.creneau_debut AT TIME ZONE 'Europe/Paris')::date)
           JOIN ent_eleve_compte ec ON ec.etablissement_id = m.etablissement_id AND ec.eleve_id = m.eleve_id
          WHERE c.etablissement_id = $1 AND c.colloscope_id = $2 AND c.etat = 'prevue' AND ec.user_id IS NOT NULL
          ORDER BY ec.user_id",
    )
    .bind(etab)
    .bind(colloscope)
    .fetch_all(&mut *conn)
    .await
    .map_err(crate::ref_commun::db)?;
    let colleurs: Vec<(Uuid,)> = sqlx::query_as(
        "SELECT DISTINCT p.user_id
           FROM ent_cpge_colle c
           JOIN ent_agent a ON a.etablissement_id = c.etablissement_id AND a.id = c.colleur_agent_id
           JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
          WHERE c.etablissement_id = $1 AND c.colloscope_id = $2 AND c.etat = 'prevue' AND p.user_id IS NOT NULL
          ORDER BY p.user_id",
    )
    .bind(etab)
    .bind(colloscope)
    .fetch_all(&mut *conn)
    .await
    .map_err(crate::ref_commun::db)?;
    let etudiants: Vec<Uuid> = etudiants.into_iter().map(|r| r.0).collect();
    let colleurs: Vec<Uuid> = colleurs.into_iter().map(|r| r.0).collect();
    let avis = Avis {
        etablissement_id: etab,
        kind: "postbac.colloscope_publie",
        titre: "Colloscope publié",
        corps: "Un colloscope est publié : retrouvez vos colles dans ScolIA.",
        eleve_id: None,
        objet_id: colloscope,
        cle: format!("cpge:colloscope:{colloscope}:publie:etudiants"),
    };
    notifier_comptes(conn, &avis, &etudiants).await?;
    let avis = Avis {
        kind: "postbac.colles_programmees",
        titre: "Colles programmées",
        corps:
            "Des colles vous sont attribuées dans le colloscope publié : consultez-les dans ScolIA.",
        cle: format!("cpge:colloscope:{colloscope}:publie:colleurs"),
        ..avis
    };
    notifier_comptes(conn, &avis, &colleurs).await?;
    Ok(etudiants.len() + colleurs.len())
}

/// Colle reportée (socle 51, CPB-25) : le trinôme est prévenu ; avec une colle de remplacement, l'avis le dit et le colleur
/// remplaçant est prévenu à son tour. Rend le nombre de personnes prévenues.
pub(crate) async fn colle_reportee(
    conn: &mut PgConnection,
    etab: Uuid,
    colle: Uuid,
    trinome: Uuid,
    creneau: chrono::DateTime<Utc>,
    remplacement: Option<(Uuid, Uuid)>,
) -> Result<usize, EntDbError> {
    let etudiants = comptes_trinome(conn, etab, trinome, creneau).await?;
    let (titre, corps) = if remplacement.is_some() {
        (
            "Colle replanifiée",
            "Une de vos colles est replanifiée : consultez le nouveau créneau dans ScolIA.",
        )
    } else {
        (
            "Colle reportée",
            "Une de vos colles est reportée : la nouvelle date vous sera communiquée dans ScolIA.",
        )
    };
    let avis = Avis {
        etablissement_id: etab,
        kind: "postbac.colle_reportee",
        titre,
        corps,
        eleve_id: None,
        objet_id: colle,
        cle: format!("cpge:colle:{colle}:reportee"),
    };
    notifier_comptes(conn, &avis, &etudiants).await?;
    let mut n = etudiants.len();
    if let Some((nouvelle, colleur)) = remplacement {
        if let Some(user) = compte_de_agent(conn, etab, colleur).await? {
            let avis = Avis {
                kind: "postbac.colles_programmees",
                titre: "Colle attribuée",
                corps: "Une colle vous est attribuée : consultez-la dans ScolIA.",
                objet_id: nouvelle,
                cle: format!("cpge:colle:{nouvelle}:attribuee"),
                ..avis
            };
            notifier_comptes(conn, &avis, &[user]).await?;
            n += 1;
        }
    }
    Ok(n)
}

impl PgEnt {
    /// Relance des prêts du CDI en retard (socle 45, R-CDI4) : l'**emprunteur lui-même** (compte de la personne ou de l'élève) est
    /// prévenu, jamais le personnel et jamais en liste nominative. Un premier avis le lendemain de l'échéance, un rappel à sept jours
    /// de retard ; la clé porte le prêt, l'échéance et le palier (une prolongation rouvre le compte, un passage rejoué ne renvoie
    /// rien). Le texte ne donne ni titre ni auteur. Idempotent, pour le passage quotidien. Rend le nombre d'envois externes (e-mail, push) planifiés.
    pub async fn cdi_relances_retard_au(
        &self,
        etab: Uuid,
        jour: NaiveDate,
    ) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab)
            .await
            .map_err(crate::ref_commun::db)?;
        // R-CDI8 : aucune relance le week-end ni pendant les vacances ; le passage suivant la reprend.
        if crate::cdi_avis_envois::jour_sans_envoi_tx(&mut tx, etab, jour).await? {
            return Ok(0);
        }
        let prets: Vec<(Uuid, NaiveDate, Uuid)> = sqlx::query_as(
            "SELECT p.id, p.echeance, coalesce(pe.user_id, ec.user_id)
               FROM ent_pret p
               JOIN ent_personne pe ON pe.etablissement_id = p.etablissement_id AND pe.id = p.emprunteur_personne_id
               LEFT JOIN ent_eleve_compte ec ON ec.etablissement_id = pe.etablissement_id AND ec.eleve_id = pe.eleve_id
              WHERE p.etablissement_id = $1 AND p.etat = 'ouvert' AND p.echeance < $2
                AND coalesce(pe.user_id, ec.user_id) IS NOT NULL
              ORDER BY p.echeance, p.id LIMIT 2000",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(crate::ref_commun::db)?;
        let mut n = 0;
        for (pret, echeance, user) in prets {
            let retard = (jour - echeance).num_days();
            let (palier, corps) = if retard >= 7 {
                (2, "Rappel : un ouvrage emprunté au CDI est toujours à rendre. Merci de le rapporter.")
            } else {
                (1, "Un ouvrage emprunté au CDI aurait dû être rendu. Merci de le rapporter au CDI.")
            };
            let avis = Avis {
                etablissement_id: etab,
                kind: "cdi.pret_en_retard",
                titre: "Ouvrage du CDI à rendre",
                corps,
                eleve_id: None,
                objet_id: pret,
                cle: format!("cdi:retard:{pret}:{echeance}:{palier}"),
            };
            n += notifier_comptes(&mut tx, &avis, &[user]).await?;
        }
        tx.commit().await.map_err(crate::ref_commun::db)?;
        Ok(n)
    }

    /// Comptes du personnel qui portent `action` sur tout l'établissement (droits effectifs : rôle, rôles paramétrés,
    /// délégations en cours). Calculé à la demande, sur la connexion de l'appelant (aucune connexion de plus).
    pub(crate) async fn porteurs_du_droit_conn(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        action: Action,
    ) -> Result<Vec<Uuid>, EntDbError> {
        let membres: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT user_id, role FROM ent_membership WHERE etablissement_id = $1 ORDER BY user_id",
        )
        .bind(etab)
        .fetch_all(&mut *conn)
        .await
        .map_err(crate::ref_commun::db)?;
        let mut out = Vec::new();
        for (user, role) in membres {
            if !Role::parse(&role).is_some_and(|r| r.is_staff()) {
                continue;
            }
            if self
                .a_action_etablissement_conn(conn, etab, user, &role, action)
                .await?
            {
                out.push(user);
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uuid_stable_est_deterministe_et_distinct() {
        assert_eq!(uuid_stable("a"), uuid_stable("a"));
        assert_ne!(uuid_stable("a"), uuid_stable("b"));
        assert_eq!(uuid_stable("a").get_version_num(), 8);
    }
}
