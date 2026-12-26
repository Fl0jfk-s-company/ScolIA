//! Socle 8, lot N8 — preuves, escalade, corrections et explications d'un avis (§8.2, §9.2, §9.5, R-N11, R-N52, R-N71).
//!
//! Ce module ne rend aucun texte et ne lit aucune coordonnée : il tient l'**état** de chaque destinataire (remis, ouvert, lu,
//! accusé), arrête les remises devenues inutiles quand un avis est lu quelque part (« lu quelque part = lu partout »), crée la
//! remise d'escalade vers le SMS, publie la correction d'un avis déjà remis et répond à « pourquoi ai-je reçu cela » et « ce que
//! j'ai reçu ». Toutes les fonctions s'exécutent dans la transaction de l'appelant (`TenantTx`, RLS posée).
//!
//! Limites assumées (lots suivants) : la remise SMS créée par l'escalade est transmise par le lot N5 (SMS OVH complet) ; les routes
//! et écrans (NTF-01, centre de notifications) relèvent du lot N14.

use super::catalogue::{nature, NATURES};
use super::contrat::{Sensibilite, Urgence};
use super::destinataires::{exclusions_vues, reclasser, ExclusionsVues};
use super::reglages::{lire_parametre, local_de};
use chrono::{DateTime, Duration, NaiveTime, Timelike, Utc};
use sqlx::PgConnection;
use uuid::Uuid;

/// Fenêtre d'envoi de l'escalade, en heure de l'établissement : jamais avant 7 h 00 ni à partir de 20 h 30 (§9.3).
pub fn dans_la_fenetre_d_escalade(local: NaiveTime) -> bool {
    let minute = local.hour() * 60 + local.minute();
    (7 * 60..20 * 60 + 30).contains(&minute)
}

/// Un accusé de réception explicite n'a de sens que pour un avis qui demande une preuve : U2 et U3.
pub fn accuse_permis(urgence: Urgence) -> bool {
    matches!(urgence, Urgence::U2 | Urgence::U3)
}

/// Une prise de connaissance par lien (e-mail, SMS) vaut notification effective pour C0 et C1 seulement, jamais pour C2 ou plus
/// sans code (R-N71).
pub fn prise_de_connaissance_effective(sensibilite: Sensibilite, code_requis: bool) -> bool {
    !code_requis && matches!(sensibilite, Sensibilite::C0 | Sensibilite::C1)
}

/// Libellé français d'un motif de correction (jamais un texte saisi).
pub fn libelle_motif_correction(code: &str) -> Option<&'static str> {
    match code {
        "presente" => Some("l'élève était présent(e)"),
        "erreur_de_saisie" => Some("erreur de saisie"),
        "retard_enregistre" => Some("un retard a été enregistré à la place"),
        "decision_modifiee" => Some("la décision a été modifiée"),
        _ => None,
    }
}

async fn tracer(
    conn: &mut PgConnection,
    etablissement_id: Uuid,
    avis_id: Uuid,
    destinataire_id: Uuid,
    evenement: &str,
    canal: Option<&str>,
    effectif: bool,
    maintenant: DateTime<Utc>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO ent_ntf_trace (id, etablissement_id, avis_id, destinataire_id, evenement, canal, effectif, cree_le)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(Uuid::new_v4())
    .bind(etablissement_id)
    .bind(avis_id)
    .bind(destinataire_id)
    .bind(evenement)
    .bind(canal)
    .bind(effectif)
    .bind(maintenant)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Arrête ce qui n'a plus lieu d'être quand un destinataire a lu : remises externes encore seulement planifiées (dont
/// l'escalade). Une remise déjà réservée au fournisseur n'est pas touchée (le lot N5 la mène à son terme) ; un avis U3 ne
/// s'arrête jamais sur une simple lecture : la preuve passe par l'accusé.
async fn arreter_remises_inutiles(
    conn: &mut PgConnection,
    etablissement_id: Uuid,
    destinataire_id: Uuid,
) -> Result<u64, sqlx::Error> {
    let r = sqlx::query(
        "UPDATE ent_ntf_remise r SET statut = 'ignoree', motif = 'lu_ailleurs'
           FROM ent_ntf_destinataire d JOIN ent_ntf_avis a ON a.etablissement_id = d.etablissement_id AND a.id = d.avis_id
          WHERE r.etablissement_id = $1 AND r.destinataire_id = $2 AND r.canal <> 'inapp' AND r.statut = 'planifiee'
            AND d.etablissement_id = r.etablissement_id AND d.id = r.destinataire_id AND a.urgence <> 'u3'",
    )
    .bind(etablissement_id)
    .bind(destinataire_id)
    .execute(&mut *conn)
    .await?;
    Ok(r.rows_affected())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OuvertureAvis {
    /// Première ouverture : `ouvert` et `lu` sont horodatés, les remises inutiles arrêtées.
    Premiere { remises_arretees: u64 },
    /// Déjà ouvert : rien ne change (idempotent).
    Deja,
    /// L'avis n'est pas remis à ce compte (inconnu, annulé, exclu, pas encore remis) : même réponse pour tous les cas.
    Introuvable,
}

/// NTF-02 : le titulaire du compte ouvre un avis. Vaut `ouvert` et `lu`, arrête les remises externes non transmises et
/// l'escalade (R-N11), marque l'élément correspondant de l'ENT comme lu.
pub async fn ouvrir_avis(
    conn: &mut PgConnection,
    etablissement_id: Uuid,
    compte_id: Uuid,
    avis_id: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<OuvertureAvis, sqlx::Error> {
    let d: Option<(Uuid, String, Option<DateTime<Utc>>)> = sqlx::query_as(
        "SELECT id, statut, ouvert_le FROM ent_ntf_destinataire
          WHERE etablissement_id = $1 AND avis_id = $2 AND compte_id = $3 AND retenu
            AND statut IN ('remis', 'ouvert', 'lu', 'accuse', 'repondu') FOR UPDATE",
    )
    .bind(etablissement_id)
    .bind(avis_id)
    .bind(compte_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((dest, statut, ouvert_le)) = d else {
        return Ok(OuvertureAvis::Introuvable);
    };
    if matches!(statut.as_str(), "lu" | "accuse" | "repondu") {
        return Ok(OuvertureAvis::Deja);
    }
    let arretees = marquer_lu(
        conn,
        etablissement_id,
        compte_id,
        avis_id,
        dest,
        ouvert_le.is_none(),
        maintenant,
    )
    .await?;
    Ok(OuvertureAvis::Premiere {
        remises_arretees: arretees,
    })
}

/// Pose `ouvert`/`lu` sur le destinataire, marque lu l'élément correspondant de l'ENT, arrête les remises inutiles et trace.
/// Partagé par l'ouverture et l'accusé pour que « lu quelque part = lu partout » (R-N11) tienne dans les deux cas.
async fn marquer_lu(
    conn: &mut PgConnection,
    etablissement_id: Uuid,
    compte_id: Uuid,
    avis_id: Uuid,
    dest: Uuid,
    premiere_ouverture: bool,
    maintenant: DateTime<Utc>,
) -> Result<u64, sqlx::Error> {
    sqlx::query(
        "UPDATE ent_ntf_destinataire SET ouvert_le = COALESCE(ouvert_le, $3), lu_le = COALESCE(lu_le, $3),
                statut = CASE WHEN statut IN ('accuse', 'repondu') THEN statut ELSE 'lu' END
          WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etablissement_id)
    .bind(dest)
    .bind(maintenant)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "UPDATE ent_notification n SET lu_le = COALESCE(n.lu_le, $3)
           FROM ent_ntf_remise r
          WHERE r.etablissement_id = $1 AND r.destinataire_id = $2 AND r.notification_id = n.id
            AND n.destinataire_user_id = $4",
    )
    .bind(etablissement_id)
    .bind(dest)
    .bind(maintenant)
    .bind(compte_id)
    .execute(&mut *conn)
    .await?;
    let arretees = arreter_remises_inutiles(conn, etablissement_id, dest).await?;
    if premiere_ouverture {
        tracer(
            conn,
            etablissement_id,
            avis_id,
            dest,
            "ouvert",
            Some("inapp"),
            false,
            maintenant,
        )
        .await?;
    }
    tracer(
        conn,
        etablissement_id,
        avis_id,
        dest,
        "lu",
        Some("inapp"),
        false,
        maintenant,
    )
    .await?;
    Ok(arretees)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Accuse {
    Enregistre,
    Deja,
    /// Avis introuvable pour ce compte.
    Introuvable,
    /// La nature ne demande pas d'accusé (hors U2 et U3).
    NonDemande,
}

/// NTF-03 : geste explicite « j'ai pris connaissance », jamais déduit d'une ouverture.
pub async fn accuser(
    conn: &mut PgConnection,
    etablissement_id: Uuid,
    compte_id: Uuid,
    avis_id: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<Accuse, sqlx::Error> {
    let a: Option<(
        String,
        Option<Uuid>,
        Option<DateTime<Utc>>,
        Option<DateTime<Utc>>,
    )> = sqlx::query_as(
        "SELECT a.nature, d.id, d.accuse_le, d.ouvert_le FROM ent_ntf_destinataire d
           JOIN ent_ntf_avis a ON a.etablissement_id = d.etablissement_id AND a.id = d.avis_id
          WHERE d.etablissement_id = $1 AND d.avis_id = $2 AND d.compte_id = $3 AND d.retenu
            AND d.statut IN ('remis', 'ouvert', 'lu', 'accuse', 'repondu') FOR UPDATE OF d",
    )
    .bind(etablissement_id)
    .bind(avis_id)
    .bind(compte_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((code, Some(dest), accuse_le, ouvert_le)) = a else {
        return Ok(Accuse::Introuvable);
    };
    if !nature(&code).is_some_and(|n| accuse_permis(n.urgence)) {
        return Ok(Accuse::NonDemande);
    }
    if accuse_le.is_some() {
        return Ok(Accuse::Deja);
    }
    marquer_lu(
        conn,
        etablissement_id,
        compte_id,
        avis_id,
        dest,
        ouvert_le.is_none(),
        maintenant,
    )
    .await?;
    sqlx::query(
        "UPDATE ent_ntf_destinataire SET accuse_le = $3, statut = CASE WHEN statut = 'repondu' THEN statut ELSE 'accuse' END
          WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etablissement_id)
    .bind(dest)
    .bind(maintenant)
    .execute(&mut *conn)
    .await?;
    // Un accusé arrête aussi les remises U3 que la simple lecture laisse courir.
    sqlx::query(
        "UPDATE ent_ntf_remise SET statut = 'ignoree', motif = 'lu_ailleurs'
          WHERE etablissement_id = $1 AND destinataire_id = $2 AND canal <> 'inapp' AND statut = 'planifiee'",
    )
    .bind(etablissement_id)
    .bind(dest)
    .execute(&mut *conn)
    .await?;
    tracer(
        conn,
        etablissement_id,
        avis_id,
        dest,
        "accuse",
        Some("inapp"),
        true,
        maintenant,
    )
    .await?;
    Ok(Accuse::Enregistre)
}

/// NTF-06 : « tout marquer lu ». Ne vaut ni lecture ni accusé : n'arrête jamais une escalade et ne vaut pas notification
/// effective ; seul l'indicateur d'affichage de l'ENT change. `eleve_id` restreint à un enfant.
pub async fn marquer_tout_lu(
    conn: &mut PgConnection,
    etablissement_id: Uuid,
    compte_id: Uuid,
    eleve_id: Option<Uuid>,
    maintenant: DateTime<Utc>,
) -> Result<u64, sqlx::Error> {
    let r = sqlx::query(
        "UPDATE ent_notification SET lu_le = $3
          WHERE etablissement_id = $1 AND destinataire_user_id = $2 AND lu_le IS NULL
            AND ($4::uuid IS NULL OR eleve_id = $4)",
    )
    .bind(etablissement_id)
    .bind(compte_id)
    .bind(maintenant)
    .bind(eleve_id)
    .execute(&mut *conn)
    .await?;
    Ok(r.rows_affected())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Connaissance {
    pub avis_id: Uuid,
    pub destinataire_id: Uuid,
    /// Vaut notification effective (C0 et C1 sans code seulement).
    pub effective: bool,
}

/// R-N71 : « J'ai pris connaissance » depuis un lien d'e-mail ou de SMS, sans compte (le POST qui suit la page d'attente). Vaut
/// `ouvert`, arrête l'escalade ; ne vaut notification effective que pour C0 et C1 sans code. Lien inconnu, expiré, révoqué ou
/// épuisé : `None`, même réponse pour tous.
pub async fn prendre_connaissance_par_lien(
    conn: &mut PgConnection,
    etablissement_id: Uuid,
    jeton: &str,
    maintenant: DateTime<Utc>,
) -> Result<Option<Connaissance>, sqlx::Error> {
    let Some(l) = super::liens::ouvrir_lien(conn, etablissement_id, jeton, maintenant).await?
    else {
        return Ok(None);
    };
    // Un destinataire annulé ou exclu depuis l'envoi du lien ne peut plus rien prouver : même réponse que pour un lien inconnu.
    let sens: Option<String> = sqlx::query_scalar(
        "SELECT a.sensibilite FROM ent_ntf_avis a JOIN ent_ntf_destinataire d ON d.etablissement_id = a.etablissement_id AND d.avis_id = a.id
          WHERE a.etablissement_id = $1 AND a.id = $2 AND d.id = $3 AND d.retenu AND d.statut <> 'annule'",
    )
    .bind(etablissement_id)
    .bind(l.avis_id)
    .bind(l.destinataire_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some(sens) = sens else {
        return Ok(None);
    };
    let sensibilite = match sens.as_str() {
        "c0" => Sensibilite::C0,
        "c1" => Sensibilite::C1,
        "c2" => Sensibilite::C2,
        _ => Sensibilite::C3,
    };
    let effective = prise_de_connaissance_effective(sensibilite, l.code_requis);
    sqlx::query(
        "UPDATE ent_ntf_destinataire SET ouvert_le = COALESCE(ouvert_le, $3), statut = CASE WHEN statut = 'remis' THEN 'ouvert' ELSE statut END
          WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etablissement_id)
    .bind(l.destinataire_id)
    .bind(maintenant)
    .execute(&mut *conn)
    .await?;
    arreter_remises_inutiles(conn, etablissement_id, l.destinataire_id).await?;
    tracer(
        conn,
        etablissement_id,
        l.avis_id,
        l.destinataire_id,
        "prise_de_connaissance",
        Some("lien"),
        effective,
        maintenant,
    )
    .await?;
    Ok(Some(Connaissance {
        avis_id: l.avis_id,
        destinataire_id: l.destinataire_id,
        effective,
    }))
}

/// Bilan d'un passage de l'escalade.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct BilanEscalade {
    pub examines: usize,
    pub creees: usize,
    /// Hors fenêtre (avant 7 h 00 ou à partir de 20 h 30) : reprises au prochain passage.
    pub differees: usize,
    /// Le SMS n'est pas ouvert pour cet établissement (consentement requis par la nature).
    pub non_consenties: usize,
    /// La personne n'est plus destinataire à l'instant de l'escalade (gel de l'élève, lien suspendu, droit retiré) : rien n'est créé.
    pub ecartees: usize,
}

/// §9.5 : pour chaque destinataire qui n'a rien ouvert après le délai de sa nature, crée la remise d'escalade (SMS), liée à la
/// remise d'origine. Rejouable : une remise par (destinataire, canal). La transmission est faite par le lot N5.
pub async fn escalader_non_lus(
    conn: &mut PgConnection,
    etablissement_id: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<BilanEscalade, sqlx::Error> {
    let mut bilan = BilanEscalade::default();
    let sms_u2_actif: bool = sqlx::query_scalar(
        "SELECT sms_u2_actif FROM ent_ntf_parametre WHERE etablissement_id = $1",
    )
    .bind(etablissement_id)
    .fetch_optional(&mut *conn)
    .await?
    .unwrap_or(false);
    let parametre = lire_parametre(conn, etablissement_id).await?;
    let local = local_de(conn, &parametre.fuseau, maintenant).await?;
    let dans_la_fenetre = dans_la_fenetre_d_escalade(local.time());
    // Le filtre est fait en SQL : sans lui, les 500 plus anciens avis non lus d'une autre nature (sans escalade) occuperaient
    // la fenêtre et verrouilleraient des lignes pour rien, au détriment des absences à escalader.
    let natures: Vec<&str> = NATURES
        .iter()
        .filter(|n| n.escalade.is_some())
        .map(|n| n.code)
        .collect();
    let delai_min = NATURES
        .iter()
        .filter_map(|n| n.escalade.map(|e| i64::from(e.si_non_lu_apres_min)))
        .min()
        .unwrap_or(0);
    let candidats: Vec<(Uuid, Uuid, String, DateTime<Utc>, Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
        "SELECT d.id, d.avis_id, a.nature, d.premier_remis_le, a.eleve_id, d.personne_id FROM ent_ntf_destinataire d
           JOIN ent_ntf_avis a ON a.etablissement_id = d.etablissement_id AND a.id = d.avis_id
          WHERE d.etablissement_id = $1 AND d.retenu AND d.statut = 'remis' AND d.premier_remis_le IS NOT NULL
            AND a.statut IN ('en_cours', 'termine') AND a.nature = ANY($2)
            AND d.premier_remis_le <= $3::timestamptz - make_interval(mins => $4::int)
          ORDER BY d.premier_remis_le, d.id LIMIT 500 FOR UPDATE OF d SKIP LOCKED",
    )
    .bind(etablissement_id)
    .bind(&natures)
    .bind(maintenant)
    .bind(delai_min as i32)
    .fetch_all(&mut *conn)
    .await?;
    for (dest, avis, code, remis_le, eleve, personne) in candidats {
        let Some(n) = nature(&code) else {
            continue;
        };
        let Some(esc) = n.escalade else {
            continue;
        };
        if maintenant < remis_le + Duration::minutes(i64::from(esc.si_non_lu_apres_min)) {
            continue;
        }
        bilan.examines += 1;
        if esc.sms_consenti && !sms_u2_actif {
            bilan.non_consenties += 1;
            continue;
        }
        if !dans_la_fenetre {
            bilan.differees += 1;
            continue;
        }
        // Relecture à la remise (R-N1), comme l'expédition : gel de l'élève, lien suspendu, droit retiré.
        if let (Some(eleve), Some(personne)) = (eleve, personne) {
            if reclasser(
                conn,
                etablissement_id,
                eleve,
                personne,
                n.droit_requis,
                maintenant,
            )
            .await?
            .is_some()
            {
                bilan.ecartees += 1;
                continue;
            }
        }
        let r = sqlx::query(
            "INSERT INTO ent_ntf_remise (id, etablissement_id, destinataire_id, canal, planifiee_pour, motif_planification, escalade_de)
             VALUES ($1, $2, $3, $4, $5, 'escalade',
                     (SELECT id FROM ent_ntf_remise WHERE etablissement_id = $2 AND destinataire_id = $3 AND canal <> $4
                       ORDER BY created_at, id LIMIT 1))
             ON CONFLICT (destinataire_id, canal) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etablissement_id)
        .bind(dest)
        .bind(esc.vers.code())
        .bind(maintenant)
        .execute(&mut *conn)
        .await?;
        if r.rows_affected() > 0 {
            bilan.creees += 1;
            tracer(
                conn,
                etablissement_id,
                avis,
                dest,
                "escalade",
                Some(esc.vers.code()),
                false,
                maintenant,
            )
            .await?;
        }
    }
    Ok(bilan)
}

/// Un destinataire à vérifier (R-N52) : transmis sur un canal externe, jamais confirmé, et rien d'ouvert.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct AVerifier {
    pub avis_id: Uuid,
    pub destinataire_id: Uuid,
    pub compte_id: Option<Uuid>,
    pub transmis_le: DateTime<Utc>,
}

/// R-N52 : pour U2 et U3, « transmis » n'est pas « joint ». Liste les destinataires dont une remise externe est transmise depuis
/// plus de `delai_min` minutes sans accusé du fournisseur, sans autre remise confirmée et sans ouverture.
pub async fn a_verifier(
    conn: &mut PgConnection,
    etablissement_id: Uuid,
    delai_min: i64,
    maintenant: DateTime<Utc>,
) -> Result<Vec<AVerifier>, sqlx::Error> {
    sqlx::query_as::<_, AVerifier>(
        "SELECT d.avis_id, d.id AS destinataire_id, d.compte_id, min(r.transmise_le) AS transmis_le
           FROM ent_ntf_destinataire d
           JOIN ent_ntf_avis a ON a.etablissement_id = d.etablissement_id AND a.id = d.avis_id
           JOIN ent_ntf_remise r ON r.etablissement_id = d.etablissement_id AND r.destinataire_id = d.id
          WHERE d.etablissement_id = $1 AND d.retenu AND d.statut = 'remis' AND a.urgence IN ('u2', 'u3')
            AND a.statut IN ('en_cours', 'termine')
            AND r.canal <> 'inapp' AND r.statut = 'transmise' AND r.transmise_le <= $2::timestamptz - make_interval(mins => $3::int)
            AND NOT EXISTS (SELECT 1 FROM ent_ntf_remise r2
                             WHERE r2.etablissement_id = d.etablissement_id AND r2.destinataire_id = d.id
                               AND r2.canal <> 'inapp' AND r2.statut = 'remise')
          GROUP BY d.avis_id, d.id, d.compte_id
          ORDER BY min(r.transmise_le), d.id",
    )
    .bind(etablissement_id)
    .bind(maintenant)
    .bind(delai_min as i32)
    .fetch_all(&mut *conn)
    .await
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatutFamille {
    /// Au moins un destinataire a ouvert, accusé, ou un canal externe a confirmé la remise.
    Jointe,
    /// Transmis mais jamais confirmé ni ouvert : à vérifier (R-N52).
    TransmisNonConfirme,
    /// Remis dans l'ENT seulement, ou personne n'est retenu : non jointe.
    NonJointe,
}

/// NTF-147 : « famille prévenue ✓ / non jointe » pour l'accueil, le statut seul (ni contenu, ni destination, ni nature).
pub async fn statut_famille(
    conn: &mut PgConnection,
    etablissement_id: Uuid,
    avis_id: Uuid,
) -> Result<StatutFamille, sqlx::Error> {
    // Un avis annulé ou corrigé n'a plus de « famille prévenue » à afficher : un statut ni jointe ni à vérifier.
    let actif: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_ntf_avis WHERE etablissement_id = $1 AND id = $2 AND statut IN ('en_cours', 'termine'))",
    )
    .bind(etablissement_id)
    .bind(avis_id)
    .fetch_one(&mut *conn)
    .await?;
    if !actif {
        return Ok(StatutFamille::NonJointe);
    }
    let (jointe, transmis): (bool, bool) = sqlx::query_as(
        "SELECT
            EXISTS (SELECT 1 FROM ent_ntf_destinataire d WHERE d.etablissement_id = $1 AND d.avis_id = $2 AND d.retenu
                       AND d.statut IN ('ouvert', 'lu', 'accuse', 'repondu'))
            OR EXISTS (SELECT 1 FROM ent_ntf_remise r JOIN ent_ntf_destinataire d
                         ON d.etablissement_id = r.etablissement_id AND d.id = r.destinataire_id
                        WHERE d.etablissement_id = $1 AND d.avis_id = $2 AND d.retenu AND r.canal <> 'inapp' AND r.statut = 'remise'),
            EXISTS (SELECT 1 FROM ent_ntf_remise r JOIN ent_ntf_destinataire d
                      ON d.etablissement_id = r.etablissement_id AND d.id = r.destinataire_id
                     WHERE d.etablissement_id = $1 AND d.avis_id = $2 AND d.retenu AND r.canal <> 'inapp' AND r.statut = 'transmise')",
    )
    .bind(etablissement_id)
    .bind(avis_id)
    .fetch_one(&mut *conn)
    .await?;
    Ok(if jointe {
        StatutFamille::Jointe
    } else if transmis {
        StatutFamille::TransmisNonConfirme
    } else {
        StatutFamille::NonJointe
    })
}

#[derive(Debug)]
pub enum RefusCorrection {
    Introuvable,
    /// La nature ne prévoit pas de correction, ou l'avis n'a été remis à personne.
    NonPrevue,
    DejaCorrigee,
    MotifInconnu,
    /// Erreur de base de données : l'appelant annule sa transaction.
    Db(sqlx::Error),
}

impl From<sqlx::Error> for RefusCorrection {
    fn from(e: sqlx::Error) -> Self {
        RefusCorrection::Db(e)
    }
}

/// CN-02, NTF-08 : correction d'un avis déjà remis (« annulé : l'élève était présent »). L'élément initial reste dans l'ENT ; une
/// notification de correction s'y ajoute pour chaque destinataire titulaire d'un compte qui l'avait reçu et qui est encore
/// destinataire (gel, lien suspendu : écartés) ; les remises non transmises sont annulées. Retourne le nombre de destinataires
/// effectivement corrigés.
///
/// Limite assumée : la correction n'est publiée que dans l'ENT. Son envoi sur les canaux externes (e-mail, SMS, push) déjà
/// utilisés pour l'avis relève des lots N4, N5 et N6 qui portent ces canaux.
pub async fn corriger_avis(
    conn: &mut PgConnection,
    etablissement_id: Uuid,
    avis_id: Uuid,
    motif_code: &str,
    par_user_id: Option<Uuid>,
    maintenant: DateTime<Utc>,
) -> Result<usize, RefusCorrection> {
    let libelle = libelle_motif_correction(motif_code).ok_or(RefusCorrection::MotifInconnu)?;
    let a: Option<(String, String, Option<Uuid>)> = sqlx::query_as(
        "SELECT statut, nature, eleve_id FROM ent_ntf_avis WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(etablissement_id)
    .bind(avis_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((statut, code, eleve_id)) = a else {
        return Err(RefusCorrection::Introuvable);
    };
    let deja: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_ntf_correction WHERE etablissement_id = $1 AND avis_id = $2)",
    )
    .bind(etablissement_id)
    .bind(avis_id)
    .fetch_one(&mut *conn)
    .await?;
    if deja {
        return Err(RefusCorrection::DejaCorrigee);
    }
    let Some(n) = nature(&code).filter(|n| n.correction_si_remis) else {
        return Err(RefusCorrection::NonPrevue);
    };
    if !matches!(statut.as_str(), "en_cours" | "termine") {
        return Err(RefusCorrection::NonPrevue);
    }
    // Chaque destinataire qui avait reçu l'avis, avec le titre de l'élément d'origine.
    let recus: Vec<(Uuid, Option<Uuid>, Option<Uuid>, Option<String>)> = sqlx::query_as(
        "SELECT d.id, d.compte_id, d.personne_id,
                (SELECT n.titre FROM ent_ntf_remise r JOIN ent_notification n ON n.id = r.notification_id
                  WHERE r.etablissement_id = d.etablissement_id AND r.destinataire_id = d.id AND r.canal = 'inapp' LIMIT 1)
           FROM ent_ntf_destinataire d
          WHERE d.etablissement_id = $1 AND d.avis_id = $2 AND d.retenu AND d.statut IN ('remis', 'ouvert', 'lu', 'accuse', 'repondu')
          ORDER BY d.created_at, d.id",
    )
    .bind(etablissement_id)
    .bind(avis_id)
    .fetch_all(&mut *conn)
    .await?;
    if recus.is_empty() {
        return Err(RefusCorrection::NonPrevue);
    }
    let correction_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_ntf_correction (id, etablissement_id, avis_id, motif_code, cree_par, cree_le)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(correction_id)
    .bind(etablissement_id)
    .bind(avis_id)
    .bind(motif_code)
    .bind(par_user_id)
    .bind(maintenant)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "UPDATE ent_ntf_remise SET statut = 'annulee', motif = 'corrige'
          WHERE etablissement_id = $1 AND statut IN ('planifiee', 'reservee')
            AND destinataire_id IN (SELECT id FROM ent_ntf_destinataire WHERE etablissement_id = $1 AND avis_id = $2)",
    )
    .bind(etablissement_id)
    .bind(avis_id)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "UPDATE ent_ntf_avis SET statut = 'annule', annule_le = $3, annule_motif = 'corrige' WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etablissement_id)
    .bind(avis_id)
    .bind(maintenant)
    .execute(&mut *conn)
    .await?;
    let mut corriges = 0usize;
    for (dest, compte, personne, titre) in recus {
        let Some(compte) = compte else {
            continue;
        };
        if let (Some(eleve), Some(personne)) = (eleve_id, personne) {
            if reclasser(
                conn,
                etablissement_id,
                eleve,
                personne,
                n.droit_requis,
                maintenant,
            )
            .await?
            .is_some()
            {
                continue;
            }
        }
        let corps = match &titre {
            Some(t) => {
                format!("L'information « {t} » est annulée : {libelle}. Vous n'avez rien à faire.")
            }
            None => format!(
                "Une information précédente est annulée : {libelle}. Vous n'avez rien à faire."
            ),
        };
        let ins = sqlx::query(
            "INSERT INTO ent_notification (id, etablissement_id, destinataire_user_id, eleve_id, kind, titre, corps, source_event_id, created_at)
             VALUES ($1, $2, $3, $4, 'correction', 'Correction d''une information précédente', $5, $6, $7)
             ON CONFLICT (source_event_id, destinataire_user_id, kind) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etablissement_id)
        .bind(compte)
        .bind(eleve_id)
        .bind(corps)
        .bind(correction_id)
        .bind(maintenant)
        .execute(&mut *conn)
        .await?;
        if ins.rows_affected() > 0 {
            tracer(
                conn,
                etablissement_id,
                avis_id,
                dest,
                "corrige",
                Some("inapp"),
                false,
                maintenant,
            )
            .await?;
            corriges += 1;
        }
    }
    Ok(corriges)
}

/// « Pourquoi ai-je reçu cela ? » : la raison, la nature et les canaux utilisés, sans le contenu des autres destinataires.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pourquoi {
    pub nature: String,
    pub raison_code: String,
    pub canaux: Vec<(String, String)>,
}

pub async fn pourquoi_recu(
    conn: &mut PgConnection,
    etablissement_id: Uuid,
    compte_id: Uuid,
    avis_id: Uuid,
) -> Result<Option<Pourquoi>, sqlx::Error> {
    let d: Option<(Uuid, String, String)> = sqlx::query_as(
        "SELECT d.id, a.nature, d.raison_code FROM ent_ntf_destinataire d
           JOIN ent_ntf_avis a ON a.etablissement_id = d.etablissement_id AND a.id = d.avis_id
          WHERE d.etablissement_id = $1 AND d.avis_id = $2 AND d.compte_id = $3 AND d.retenu",
    )
    .bind(etablissement_id)
    .bind(avis_id)
    .bind(compte_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((dest, nature, raison_code)) = d else {
        return Ok(None);
    };
    let canaux: Vec<(String, String)> = sqlx::query_as(
        "SELECT canal, statut FROM ent_ntf_remise WHERE etablissement_id = $1 AND destinataire_id = $2 ORDER BY created_at, canal",
    )
    .bind(etablissement_id)
    .bind(dest)
    .fetch_all(&mut *conn)
    .await?;
    Ok(Some(Pourquoi {
        nature,
        raison_code,
        canaux,
    }))
}

/// « Pourquoi n'a-t-il rien reçu ? » : les exclusions d'un avis. Le détail (qui, pour quelle raison) seulement à qui est habilité
/// (R-N51) ; un nombre agrégé (« moins de 3 ») sinon. Le droit d'être habilité se décide dans l'appelant.
pub async fn pourquoi_pas_recu(
    conn: &mut PgConnection,
    etablissement_id: Uuid,
    avis_id: Uuid,
    habilite: bool,
) -> Result<ExclusionsVues, sqlx::Error> {
    let exclus: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT id, exclusion_code FROM ent_ntf_destinataire
          WHERE etablissement_id = $1 AND avis_id = $2 AND NOT retenu AND exclusion_code IS NOT NULL ORDER BY created_at, id",
    )
    .bind(etablissement_id)
    .bind(avis_id)
    .fetch_all(&mut *conn)
    .await?;
    let non_joignables: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_ntf_destinataire WHERE etablissement_id = $1 AND avis_id = $2 AND retenu AND statut = 'non_joint'",
    )
    .bind(etablissement_id)
    .bind(avis_id)
    .fetch_one(&mut *conn)
    .await?;
    Ok(exclusions_vues(&exclus, non_joignables as usize, habilite))
}

/// Une ligne de « ce que j'ai reçu » : l'avis, son état pour moi, les canaux utilisés ; jamais le contenu.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct Recu {
    pub avis_id: Uuid,
    pub nature: String,
    pub urgence: String,
    pub statut: String,
    pub avis_annule: bool,
    pub premier_remis_le: Option<DateTime<Utc>>,
    pub ouvert_le: Option<DateTime<Utc>>,
    pub canaux: Vec<String>,
}

pub async fn ce_que_j_ai_recu(
    conn: &mut PgConnection,
    etablissement_id: Uuid,
    compte_id: Uuid,
    limite: i64,
) -> Result<Vec<Recu>, sqlx::Error> {
    sqlx::query_as::<_, Recu>(
        "SELECT d.avis_id, a.nature, a.urgence,
                -- « Tout marquer lu » (ou la lecture dans la liste des notifications) ne touche que l'affichage : l'avis se montre lu,
                -- l'état du destinataire et une escalade en cours ne changent pas.
                CASE WHEN d.statut = 'remis' AND EXISTS (
                         SELECT 1 FROM ent_ntf_remise r JOIN ent_notification n ON n.id = r.notification_id
                          WHERE r.etablissement_id = d.etablissement_id AND r.destinataire_id = d.id
                            AND n.destinataire_user_id = d.compte_id AND n.lu_le IS NOT NULL)
                     THEN 'lu' ELSE d.statut END AS statut,
                (a.statut = 'annule') AS avis_annule, d.premier_remis_le, d.ouvert_le,
                COALESCE((SELECT array_agg(r.canal ORDER BY r.canal) FROM ent_ntf_remise r
                           WHERE r.etablissement_id = d.etablissement_id AND r.destinataire_id = d.id
                             AND r.statut IN ('transmise', 'remise')), ARRAY[]::text[]) AS canaux
           FROM ent_ntf_destinataire d
           JOIN ent_ntf_avis a ON a.etablissement_id = d.etablissement_id AND a.id = d.avis_id
          WHERE d.etablissement_id = $1 AND d.compte_id = $2 AND d.retenu AND d.premier_remis_le IS NOT NULL
          ORDER BY d.premier_remis_le DESC, d.id LIMIT $3",
    )
    .bind(etablissement_id)
    .bind(compte_id)
    .bind(limite.clamp(1, 200))
    .fetch_all(&mut *conn)
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(h: u32, m: u32) -> NaiveTime {
        NaiveTime::from_hms_opt(h, m, 0).unwrap()
    }

    #[test]
    fn l_escalade_ne_part_ni_la_nuit_ni_apres_20h30() {
        assert!(!dans_la_fenetre_d_escalade(h(6, 59)));
        assert!(dans_la_fenetre_d_escalade(h(7, 0)));
        assert!(dans_la_fenetre_d_escalade(h(20, 29)));
        assert!(!dans_la_fenetre_d_escalade(h(20, 30)));
        assert!(!dans_la_fenetre_d_escalade(h(0, 0)));
    }

    #[test]
    fn l_accuse_n_est_demande_que_pour_u2_et_u3() {
        assert!(!accuse_permis(Urgence::U0) && !accuse_permis(Urgence::U1));
        assert!(accuse_permis(Urgence::U2) && accuse_permis(Urgence::U3));
    }

    #[test]
    fn la_prise_de_connaissance_par_lien_n_est_effective_que_pour_c0_et_c1_sans_code() {
        assert!(prise_de_connaissance_effective(Sensibilite::C0, false));
        assert!(prise_de_connaissance_effective(Sensibilite::C1, false));
        assert!(!prise_de_connaissance_effective(Sensibilite::C1, true));
        assert!(!prise_de_connaissance_effective(Sensibilite::C2, false));
        assert!(!prise_de_connaissance_effective(Sensibilite::C3, false));
    }

    #[test]
    fn chaque_motif_de_correction_a_un_libelle_et_aucun_texte_libre_n_est_accepte() {
        for c in [
            "presente",
            "erreur_de_saisie",
            "retard_enregistre",
            "decision_modifiee",
        ] {
            assert!(libelle_motif_correction(c).is_some(), "{c}");
        }
        assert!(libelle_motif_correction("Léa était là").is_none());
        assert!(libelle_motif_correction("").is_none());
    }
}
