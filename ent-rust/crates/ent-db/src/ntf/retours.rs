//! Socle 8, lots N5 et N6 — ce qui **revient** d'un envoi et ce qui l'**arrête** : accusés et rebonds du fournisseur, SMS
//! entrants (STOP), désabonnement et plaintes, suspension d'un canal, garde-fous relus juste avant chaque envoi.
//!
//! Aucun compte fournisseur n'existe encore : les envois sont simulés (`dry_run`) et ces fonctions sont prêtes à brancher
//! (`POST /notifications/retours/{etablissement}`, corps signé). Aucune destination n'est gardée en clair ici : une empreinte
//! propre à l'établissement.

use chrono::{DateTime, Utc};
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use uuid::Uuid;

use super::contrat::Urgence;
use super::sms::analyser;
use super::sms_garde::{
    classer_reponse, decider_budget, disjoncteur_ouvert, nuit_interdite, opposition_arrete, Budget,
    DecisionBudget, FenetreAccuses, ReponseEntrante, SeuilsDisjoncteur,
};
use crate::documents_signature::masquer_telephone;
use crate::notifications::db;
use crate::service::EntDbError;

/// Destination normalisée : numéro au format international ou adresse en minuscules.
fn normaliser(canal: &str, destination: &str) -> String {
    match canal {
        "sms" => ent_sms::normalize_phone(destination),
        _ => destination.trim().to_ascii_lowercase(),
    }
}

/// Empreinte d'une destination, salée par l'établissement (deux écoles ne se comparent pas).
pub fn empreinte(etablissement_id: Uuid, canal: &str, destination: &str) -> String {
    let mut h = Sha256::new();
    h.update(etablissement_id.as_bytes());
    h.update(canal.as_bytes());
    h.update(b"\0");
    h.update(normaliser(canal, destination).as_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// Vérifie la signature HMAC-SHA256 (hexadécimal) du corps d'un retour fournisseur, en temps constant.
pub fn signature_valide(secret: &str, corps: &[u8], signature_hex: &str) -> bool {
    if secret.len() < 16 || signature_hex.len() != 64 {
        return false;
    }
    let mut octets = [0u8; 32];
    for (i, o) in octets.iter_mut().enumerate() {
        let Some(v) = signature_hex
            .get(2 * i..2 * i + 2)
            .and_then(|p| u8::from_str_radix(p, 16).ok())
        else {
            return false;
        };
        *o = v;
    }
    let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(secret.as_bytes()) else {
        return false;
    };
    mac.update(corps);
    mac.verify_slice(&octets).is_ok()
}

/// Retour d'un fournisseur sur un envoi déjà fait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeRetour {
    Remis,
    Echec,
    RebondDefinitif,
    RebondTemporaire,
    Plainte,
}

impl TypeRetour {
    pub fn code(self) -> &'static str {
        match self {
            Self::Remis => "remis",
            Self::Echec => "echec",
            Self::RebondDefinitif => "rebond_definitif",
            Self::RebondTemporaire => "rebond_temporaire",
            Self::Plainte => "plainte",
        }
    }

    pub fn depuis_code(c: &str) -> Option<Self> {
        [
            Self::Remis,
            Self::Echec,
            Self::RebondDefinitif,
            Self::RebondTemporaire,
            Self::Plainte,
        ]
        .into_iter()
        .find(|t| t.code() == c)
    }
}

/// Enregistre un retour (idempotent) et met à jour la remise, la délivrabilité de la coordonnée et les oppositions. Une
/// référence inconnue est ignorée (`false`) : un retour n'a jamais d'autre effet que sur un envoi existant.
pub async fn enregistrer_retour(
    conn: &mut PgConnection,
    etab: Uuid,
    canal: &str,
    reference: &str,
    type_retour: TypeRetour,
    maintenant: DateTime<Utc>,
) -> Result<bool, EntDbError> {
    let (table, colonne) = match canal {
        "sms" => ("ent_sms_outbox", "to_phone"),
        "email" => ("ent_mail_outbox", "to_email"),
        _ => return Err(EntDbError::SaisieInvalide("canal de retour inconnu")),
    };
    let envoi: Option<(String, Option<String>, Option<Uuid>)> = sqlx::query_as(&format!(
        "SELECT {colonne}, source_aggregate, source_id FROM {table}
          WHERE etablissement_id = $1 AND message_id = $2 ORDER BY created_at DESC LIMIT 1"
    ))
    .bind(etab)
    .bind(reference)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let Some((destination, source, source_id)) = envoi else {
        return Ok(false);
    };
    let nouveau = sqlx::query(
        "INSERT INTO ent_ntf_retour (id, etablissement_id, canal, reference, type_retour, recu_le)
         VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT (etablissement_id, canal, reference, type_retour) DO NOTHING",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(canal)
    .bind(reference)
    .bind(type_retour.code())
    .bind(maintenant)
    .execute(&mut *conn)
    .await
    .map_err(db)?
    .rows_affected()
        > 0;
    if !nouveau {
        return Ok(true);
    }
    // La remise de la brique liée à cet envoi (personne sans compte : la remise elle-même ; compte : avis + destinataire).
    let (statut, echec): (&str, Option<&str>) = match type_retour {
        TypeRetour::Remis => ("remise", None),
        TypeRetour::Echec => ("echec_definitif", Some("fournisseur")),
        TypeRetour::RebondDefinitif => ("echec_definitif", Some("rebond_definitif")),
        TypeRetour::RebondTemporaire => ("echec_temporaire", Some("rebond_temporaire")),
        TypeRetour::Plainte => ("remise", None),
    };
    match (source.as_deref(), source_id) {
        (Some("ntf_remise"), Some(remise)) => {
            maj_remise(conn, etab, remise, statut, echec, maintenant).await?;
        }
        (Some("notification_envoi"), Some(envoi)) => {
            let remise: Option<Uuid> = sqlx::query_scalar(
                "SELECT r.id FROM ent_notification_envoi e
                   JOIN ent_ntf_destinataire d ON d.etablissement_id = e.etablissement_id AND d.avis_id = e.source_id
                        AND d.compte_id = e.destinataire_user_id
                   JOIN ent_ntf_remise r ON r.etablissement_id = d.etablissement_id AND r.destinataire_id = d.id
                        AND r.canal = e.canal
                  WHERE e.etablissement_id = $1 AND e.id = $2",
            )
            .bind(etab)
            .bind(envoi)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?;
            if let Some(r) = remise {
                maj_remise(conn, etab, r, statut, echec, maintenant).await?;
            }
        }
        _ => {}
    }
    match type_retour {
        TypeRetour::RebondDefinitif => {
            poser_opposition(conn, etab, canal, &destination, "rebond", maintenant).await?;
            marquer_delivrabilite(
                conn,
                etab,
                canal,
                &destination,
                "rebond_definitif",
                maintenant,
            )
            .await?;
        }
        TypeRetour::RebondTemporaire => {
            marquer_delivrabilite(
                conn,
                etab,
                canal,
                &destination,
                "rebond_temporaire",
                maintenant,
            )
            .await?;
        }
        TypeRetour::Plainte => {
            poser_opposition(conn, etab, canal, &destination, "plainte", maintenant).await?;
        }
        TypeRetour::Remis => {
            marquer_delivrabilite(conn, etab, canal, &destination, "ok", maintenant).await?;
        }
        TypeRetour::Echec => {}
    }
    Ok(true)
}

/// Motifs de refus d'un garde-fou : l'avis n'est pas parti alors que la personne avait bien un moyen de contact.
pub const MOTIFS_DE_GARDE: [&str; 5] = [
    "opposition",
    "adresse_en_echec",
    "canal_suspendu",
    "accuses_absents",
    "budget_mensuel",
];

/// Avis important (U2, U3) qu'aucun autre canal ne porte : la famille rejoint « à prévenir autrement » (R-N69, §9.2). Rien si
/// un autre envoi est parti ou en file, ou si l'avis est déjà lu dans l'ENT.
pub async fn signaler_a_prevenir(
    conn: &mut PgConnection,
    etab: Uuid,
    avis: Uuid,
    compte: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_ntf_a_prevenir (id, etablissement_id, destinataire_id, echeance)
         SELECT gen_random_uuid(), d.etablissement_id, d.id, $4::timestamptz + interval '4 hours'
           FROM ent_ntf_destinataire d
           JOIN ent_ntf_avis a ON a.etablissement_id = d.etablissement_id AND a.id = d.avis_id
          WHERE d.etablissement_id = $1 AND d.avis_id = $2 AND d.compte_id = $3 AND d.retenu
            AND a.urgence IN ('u2', 'u3') AND a.statut <> 'annule'
            AND d.statut NOT IN ('ouvert', 'lu', 'accuse', 'repondu')
            AND NOT EXISTS (SELECT 1 FROM ent_notification_envoi e
                             WHERE e.etablissement_id = $1 AND e.source_id = $2 AND e.destinataire_user_id = $3
                               AND e.statut IN ('en_attente', 'envoi', 'envoye', 'simule', 'regroupe'))
         ON CONFLICT (destinataire_id) DO NOTHING",
    )
    .bind(etab)
    .bind(avis)
    .bind(compte)
    .bind(maintenant)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

async fn maj_remise(
    conn: &mut PgConnection,
    etab: Uuid,
    remise: Uuid,
    statut: &str,
    echec: Option<&str>,
    maintenant: DateTime<Utc>,
) -> Result<(), EntDbError> {
    sqlx::query(
        "UPDATE ent_ntf_remise SET statut = $3, echec_code = $4, remise_le = CASE WHEN $3 = 'remise' THEN $5 END
          WHERE etablissement_id = $1 AND id = $2 AND statut IN ('transmise', 'remise', 'echec_temporaire')",
    )
    .bind(etab)
    .bind(remise)
    .bind(statut)
    .bind(echec)
    .bind(maintenant)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// Signale au dossier (socle 4) qu'une coordonnée fonctionne ou non.
async fn marquer_delivrabilite(
    conn: &mut PgConnection,
    etab: Uuid,
    canal: &str,
    destination: &str,
    etat: &str,
    maintenant: DateTime<Utc>,
) -> Result<(), EntDbError> {
    let types: &[&str] = if canal == "sms" {
        &["mobile", "fixe", "professionnel"]
    } else {
        &["email"]
    };
    sqlx::query(
        "UPDATE ent_personne_coordonnee SET delivrabilite = $3, delivrabilite_le = $4
          WHERE etablissement_id = $1 AND au IS NULL AND type = ANY($2) AND lower(valeur) = lower($5)",
    )
    .bind(etab)
    .bind(types)
    .bind(etat)
    .bind(maintenant)
    .bind(normaliser(canal, destination))
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

pub async fn poser_opposition(
    conn: &mut PgConnection,
    etab: Uuid,
    canal: &str,
    destination: &str,
    source: &str,
    maintenant: DateTime<Utc>,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_ntf_opposition (id, etablissement_id, canal, destination_empreinte, source, posee_le)
         VALUES ($1, $2, $3, $4, $5, $6)
         ON CONFLICT (etablissement_id, canal, destination_empreinte, source) WHERE levee_le IS NULL
         DO UPDATE SET posee_le = EXCLUDED.posee_le",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(canal)
    .bind(empreinte(etab, canal, destination))
    .bind(source)
    .bind(maintenant)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// Lève les oppositions d'une destination pour une source (la personne a écrit START, ou corrigé son adresse).
pub async fn lever_opposition(
    conn: &mut PgConnection,
    etab: Uuid,
    canal: &str,
    destination: &str,
    source: &str,
    par: Option<Uuid>,
    maintenant: DateTime<Utc>,
) -> Result<u64, EntDbError> {
    Ok(sqlx::query(
        "UPDATE ent_ntf_opposition SET levee_le = $5, levee_par = $6
          WHERE etablissement_id = $1 AND canal = $2 AND destination_empreinte = $3 AND source = $4 AND levee_le IS NULL",
    )
    .bind(etab)
    .bind(canal)
    .bind(empreinte(etab, canal, destination))
    .bind(source)
    .bind(maintenant)
    .bind(par)
    .execute(conn)
    .await
    .map_err(db)?
    .rows_affected())
}

/// SMS reçu sur le numéro d'envoi (donnée non fiable : jamais d'effet autre que STOP / START exacts, CN-22, CN-23).
pub async fn recevoir_sms(
    conn: &mut PgConnection,
    etab: Uuid,
    reference: &str,
    expediteur: &str,
    texte: &str,
    maintenant: DateTime<Utc>,
) -> Result<(), EntDbError> {
    let numero = ent_sms::normalize_phone(expediteur);
    if numero.is_empty() || reference.is_empty() {
        return Err(EntDbError::SaisieInvalide("SMS entrant incomplet"));
    }
    let classement = match classer_reponse(texte) {
        ReponseEntrante::Stop => "stop",
        ReponseEntrante::Reprise => "reprise",
        ReponseEntrante::Autre => "autre",
    };
    // Rattachement seulement quand le numéro désigne une seule personne.
    let personnes: Vec<Uuid> = sqlx::query_scalar(
        "SELECT DISTINCT personne_id FROM ent_personne_coordonnee
          WHERE etablissement_id = $1 AND au IS NULL AND type IN ('mobile', 'fixe', 'professionnel') AND valeur = $2 LIMIT 2",
    )
    .bind(etab)
    .bind(&numero)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let personne = if personnes.len() == 1 {
        personnes.first().copied()
    } else {
        None
    };
    let nouveau = sqlx::query(
        "INSERT INTO ent_ntf_sms_entrant
            (id, etablissement_id, reference, recu_le, expediteur_empreinte, expediteur_masque, personne_id, texte, classement)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9) ON CONFLICT (etablissement_id, reference) DO NOTHING",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(reference.chars().take(200).collect::<String>())
    .bind(maintenant)
    .bind(empreinte(etab, "sms", &numero))
    .bind(masquer_telephone(&numero))
    .bind(personne)
    .bind(texte.chars().take(1000).collect::<String>())
    .bind(classement)
    .execute(&mut *conn)
    .await
    .map_err(db)?
    .rows_affected()
        > 0;
    if nouveau {
        match classement {
            "stop" => poser_opposition(conn, etab, "sms", &numero, "stop", maintenant).await?,
            "reprise" => {
                lever_opposition(conn, etab, "sms", &numero, "stop", None, maintenant).await?;
            }
            _ => {}
        }
    }
    Ok(())
}

/// Consommation de SMS du mois civil (en segments, envois réels ou simulés).
pub async fn segments_du_mois(
    conn: &mut PgConnection,
    etab: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<i64, EntDbError> {
    sqlx::query_scalar(
        "WITH f AS (SELECT COALESCE((SELECT p.fuseau FROM ent_etablissement_parametre p WHERE p.etablissement_id = $1),
                                    'Europe/Paris') AS z)
         SELECT COALESCE(sum(o.segments), 0)::bigint FROM ent_sms_outbox o, f
          WHERE o.etablissement_id = $1 AND o.status IN ('sent', 'dry_run')
            AND o.created_at >= (date_trunc('month', $2::timestamptz AT TIME ZONE f.z) AT TIME ZONE f.z)",
    )
    .bind(etab)
    .bind(maintenant)
    .fetch_one(conn)
    .await
    .map_err(db)
}

/// Verdict des garde-fous relus **juste avant** un envoi externe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Garde {
    Passe,
    /// Ne part pas (opposition, canal suspendu).
    Ecarte(&'static str),
    /// Ne part pas : budget.
    Plafonne(&'static str),
    /// Nuit : à retenter à cet instant (R-N54).
    Reporte(DateTime<Utc>),
}

/// Ce que l'envoi porte, pour les garde-fous.
pub struct EnvoiAGarder<'a> {
    pub canal: &'a str,
    pub destination: &'a str,
    /// Texte du SMS (segments) ; vide pour l'e-mail.
    pub texte: &'a str,
    /// Avis de la brique à l'origine de l'envoi, s'il y en a un.
    pub avis_id: Option<Uuid>,
    pub kind: &'a str,
}

pub async fn garder_envoi(
    conn: &mut PgConnection,
    etab: Uuid,
    e: EnvoiAGarder<'_>,
    maintenant: DateTime<Utc>,
) -> Result<Garde, EntDbError> {
    let urgence_avis: Option<String> = match e.avis_id {
        Some(a) => sqlx::query_scalar(
            "SELECT urgence FROM ent_ntf_avis WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(a)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?,
        None => None,
    };
    let urgence = match urgence_avis.as_deref() {
        Some("u3") => Urgence::U3,
        Some("u2") => Urgence::U2,
        Some("u0") => Urgence::U0,
        _ => Urgence::U1,
    };
    // Les messages de sécurité du compte (codes, alertes de connexion) passent toujours.
    let securite = e.kind.starts_with("compte.") || e.kind.starts_with("securite");
    let suspendu: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_ntf_canal_suspendu WHERE etablissement_id = $1 AND canal = $2)",
    )
    .bind(etab)
    .bind(e.canal)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if suspendu && urgence != Urgence::U3 && !securite {
        return Ok(Garde::Ecarte("canal_suspendu"));
    }
    // Notification mobile : ni numéro ni adresse, donc ni opposition ni budget.
    if e.canal == "push" {
        return Ok(Garde::Passe);
    }
    // Un rebond se retente après trente jours (boîte rétablie) : un nouvel échec le repose. Les autres oppositions tiennent.
    let sources: Vec<String> = sqlx::query_scalar(
        "SELECT source FROM ent_ntf_opposition
          WHERE etablissement_id = $1 AND canal = $2 AND destination_empreinte = $3 AND levee_le IS NULL
            AND (source <> 'rebond' OR posee_le > $4::timestamptz - interval '30 days')",
    )
    .bind(etab)
    .bind(e.canal)
    .bind(empreinte(etab, e.canal, e.destination))
    .bind(maintenant)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    if sources.iter().any(|s| s == "rebond") {
        return Ok(Garde::Ecarte("adresse_en_echec"));
    }
    if !sources.is_empty() && opposition_arrete(urgence, securite) {
        return Ok(Garde::Ecarte("opposition"));
    }
    if e.canal != "sms" {
        return Ok(Garde::Passe);
    }
    // Disjoncteur d'accusés (CN-63) : le fournisseur accepte mais ne confirme rien. Il ne juge que si des accusés arrivent
    // d'ordinaire : tant que les retours ne sont pas branchés, leur absence ne dit rien et ne coupe pas les SMS.
    let (attendus, accuses, branche): (i64, i64, bool) = sqlx::query_as(
        "SELECT count(*), count(r.id),
                EXISTS (SELECT 1 FROM ent_ntf_retour b WHERE b.etablissement_id = $1 AND b.canal = 'sms'
                           AND b.type_retour = 'remis' AND b.recu_le > $2::timestamptz - interval '30 days')
           FROM ent_sms_outbox o
           LEFT JOIN ent_ntf_retour r ON r.etablissement_id = o.etablissement_id AND r.canal = 'sms'
                AND r.reference = o.message_id AND r.type_retour = 'remis'
          WHERE o.etablissement_id = $1 AND o.status = 'sent'
            AND o.created_at BETWEEN $2::timestamptz - interval '6 hours' AND $2::timestamptz - interval '30 minutes'",
    )
    .bind(etab)
    .bind(maintenant)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let fenetre = FenetreAccuses {
        attendus: attendus.max(0) as u32,
        accuses: accuses.max(0) as u32,
    };
    if branche
        && disjoncteur_ouvert(fenetre, SeuilsDisjoncteur::default())
        && urgence != Urgence::U3
        && !securite
    {
        return Ok(Garde::Ecarte("accuses_absents"));
    }
    // Garde-fou nocturne de l'expéditeur, pour les avis de la brique (les autres envois ont leurs heures calmes).
    if e.avis_id.is_some() && urgence_avis.is_some() {
        let (locale, matin): (chrono::NaiveTime, DateTime<Utc>) = sqlx::query_as(
            "WITH f AS (SELECT COALESCE((SELECT p.fuseau FROM ent_etablissement_parametre p WHERE p.etablissement_id = $1),
                                        'Europe/Paris') AS z),
                  l AS (SELECT $2::timestamptz AT TIME ZONE f.z AS t, f.z FROM f)
             SELECT l.t::time,
                    ((date_trunc('day', l.t) + CASE WHEN l.t::time >= time '21:00' THEN interval '1 day'
                                                    ELSE interval '0' END + interval '6 hours') AT TIME ZONE l.z)
               FROM l",
        )
        .bind(etab)
        .bind(maintenant)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        if nuit_interdite(locale, urgence, securite) {
            return Ok(Garde::Reporte(matin));
        }
    }
    let budget: Option<(Option<i32>, i16)> = sqlx::query_as(
        "SELECT sms_mensuel, reserve_pct FROM ent_ntf_budget WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    if let Some((Some(mensuel), reserve_pct)) = budget {
        let mensuel = mensuel.max(0) as u32;
        let b = Budget {
            mensuel,
            reserve: (u64::from(mensuel) * u64::from(reserve_pct.max(0) as u16) / 100) as u32,
            consomme: segments_du_mois(conn, etab, maintenant).await?.max(0) as u32,
        };
        if decider_budget(b, analyser(e.texte).segments as u32, urgence, securite)
            != DecisionBudget::Autorise
        {
            return Ok(Garde::Plafonne("budget_mensuel"));
        }
    }
    Ok(Garde::Passe)
}

/// Ce que le fournisseur rapporte, une fois la signature vérifiée.
pub enum Rappel<'a> {
    Accuse {
        canal: &'a str,
        reference: &'a str,
        type_retour: TypeRetour,
    },
    SmsRecu {
        reference: &'a str,
        expediteur: &'a str,
        texte: &'a str,
    },
}

impl crate::service::PgEnt {
    /// Applique un rappel du fournisseur (idempotent). Établissement inconnu : rien.
    pub async fn ntf_appliquer_rappel(
        &self,
        etab: Uuid,
        rappel: Rappel<'_>,
    ) -> Result<(), EntDbError> {
        let mut tx = crate::tenant_tx::TenantTx::begin(self.pool(), etab).await?;
        match rappel {
            Rappel::Accuse {
                canal,
                reference,
                type_retour,
            } => {
                enregistrer_retour(&mut tx, etab, canal, reference, type_retour, Utc::now())
                    .await?;
            }
            Rappel::SmsRecu {
                reference,
                expediteur,
                texte,
            } => {
                recevoir_sms(&mut tx, etab, reference, expediteur, texte, Utc::now()).await?;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empreinte_par_etablissement_et_normalisee() {
        let (a, b) = (Uuid::from_u128(1), Uuid::from_u128(2));
        assert_eq!(
            empreinte(a, "email", " Parent@Exemple.fr "),
            empreinte(a, "email", "parent@exemple.fr")
        );
        assert_eq!(
            empreinte(a, "sms", "06 12 34 56 78"),
            empreinte(a, "sms", "+33612345678")
        );
        assert_ne!(
            empreinte(a, "email", "x@y.fr"),
            empreinte(b, "email", "x@y.fr")
        );
    }

    #[test]
    fn signature_exacte_seulement() {
        let secret = "secret-de-recette-long";
        let corps = br#"{"type":"remis"}"#;
        let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).unwrap();
        mac.update(corps);
        let sig: String = mac
            .finalize()
            .into_bytes()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert!(signature_valide(secret, corps, &sig));
        assert!(!signature_valide(secret, b"{}", &sig));
        assert!(!signature_valide("autre-secret-tres-long", corps, &sig));
        assert!(!signature_valide("court", corps, &sig));
        assert!(!signature_valide(secret, corps, "zz"));
    }
}
