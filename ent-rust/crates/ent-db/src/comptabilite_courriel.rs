//! Socle 48 (comptabilité), lot **CG20** : réception des factures **par courriel** (CGA-372), expéditeurs acceptés (CGA-373) et
//! quarantaine (R-CG91) — migrations 7925 et 7927.
//!
//! **Aucune boîte de messagerie n'est reliée** : `cg_recevoir_courriel_a` prend le message brut (MIME). L'écran le simule
//! aujourd'hui ; le futur relevé appellera la même fonction. Un expéditeur inconnu reste en quarantaine : ses pièces jointes ne sont
//! **pas lues** tant qu'une personne ne l'a pas accepté. L'adresse de l'expéditeur se falsifie facilement : l'accepter n'accorde
//! aucune confiance au contenu, qui passe par la même chaîne qu'un dépôt (antivirus, désarmement, doublon) puis par la validation
//! humaine. Le corps du message n'est pas interprété.

use crate::comptabilite::{entite_id, geste};
use crate::comptabilite_demandes::introuvable;
use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::{lire_par_etablissement, ContexteSysteme, TenantTx};
use base64::Engine;
use chrono::{DateTime, Duration, Utc};
use ent_auth::Action;
use ent_mail::entrant::{lire_message, MessageRecu, PieceRecue};
use ent_object::upload::{ErreurFichier, UsageFichier};
use ent_object::ObjectStore;
use ent_types::comptabilite_pieces::*;
use sqlx::PgConnection;
use uuid::Uuid;

const DROITS_GESTION: &[Action] = &[
    Action::FacturesFournisseursGerer,
    Action::ComptabiliteParametrer,
];
const DROITS_LECTURE: &[Action] = &[
    Action::FacturesFournisseursDeposer,
    Action::FacturesFournisseursGerer,
    Action::ComptabiliteParametrer,
];
/// Sous cette taille, une image jointe est un logo de signature, pas une facture.
const IMAGE_MIN_OCTETS: usize = 15 * 1024;
const MAX_QUARANTAINE: i64 = 500;
/// Domaines de messagerie ouverts à tous : les accepter en entier reviendrait à accepter n'importe qui.
const DOMAINES_PUBLICS: &[&str] = &[
    "gmail.com",
    "googlemail.com",
    "hotmail.com",
    "hotmail.fr",
    "outlook.com",
    "outlook.fr",
    "live.com",
    "live.fr",
    "yahoo.com",
    "yahoo.fr",
    "orange.fr",
    "wanadoo.fr",
    "free.fr",
    "sfr.fr",
    "laposte.net",
    "bbox.fr",
    "icloud.com",
    "proton.me",
    "protonmail.com",
];

fn coupe(s: &str, max: usize) -> String {
    s.chars()
        .filter(|c| !c.is_control())
        .take(max)
        .collect::<String>()
        .trim()
        .to_string()
}

/// Adresse (`a@b.fr`) ou domaine (`@b.fr`) accepté, en minuscules.
fn motif_expediteur(saisi: &str) -> Result<String, EntDbError> {
    let m = saisi.trim().to_lowercase();
    let invalide =
        || refus("indiquer une adresse (compta@fournisseur.fr) ou un domaine (@fournisseur.fr)");
    let (local, domaine) = m.split_once('@').ok_or_else(invalide)?;
    if m.chars().count() > 160
        || m.chars().any(|c| c.is_whitespace() || c.is_control())
        || domaine.contains('@')
        || !domaine.contains('.')
        || domaine.starts_with('.')
        || domaine.ends_with('.')
    {
        return Err(invalide());
    }
    if local.is_empty() && DOMAINES_PUBLICS.contains(&domaine) {
        return Err(refus(
            "ce domaine est ouvert à tous : indiquer une adresse précise",
        ));
    }
    Ok(m)
}

/// Domaine des adresses attribuées tant qu'aucune boîte n'est reliée (réservé, jamais routé).
const DOMAINE_PROVISOIRE: &str = "reception.invalid";

fn domaine_reception() -> Option<String> {
    std::env::var("ENT_COURRIEL_RECEPTION_DOMAINE")
        .ok()
        .map(|d| d.trim().to_lowercase())
        .filter(|d| !d.is_empty())
}

/// `factures-<nom court>` : le nom court est unique. Trop long pour une adresse (64), ou absent : l'identifiant.
fn adresse_attribuee(etab: Uuid, slug: Option<&str>, domaine: &str) -> String {
    match slug.filter(|s| s.len() <= 55) {
        Some(s) => format!("factures-{s}@{domaine}"),
        None => format!("factures-{}@{domaine}", etab.simple()),
    }
}

async fn attribuer_adresse(
    conn: &mut PgConnection,
    etab: Uuid,
    r: &mut ReglageReception,
) -> Result<(), EntDbError> {
    let slug: Option<String> =
        sqlx::query_scalar("SELECT slug FROM ent_etablissement WHERE id = $1")
            .bind(etab)
            .fetch_optional(conn)
            .await
            .map_err(db)?;
    let domaine = domaine_reception();
    r.adresse_provisoire = domaine.is_none();
    r.adresse_attribuee = adresse_attribuee(
        etab,
        slug.as_deref(),
        domaine.as_deref().unwrap_or(DOMAINE_PROVISOIRE),
    );
    Ok(())
}

pub(crate) async fn reglage_reception(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<ReglageReception, EntDbError> {
    let r: Option<(Option<String>, bool, bool, i16, bool, i16)> =
        sqlx::query_as("SELECT adresse, actif, contacts_fournisseurs, jours_quarantaine, lecture_scans, jours_conservation_rejetes FROM ent_cg_reception_reglage WHERE etablissement_id = $1")
            .bind(etab)
            .fetch_optional(conn)
            .await
            .map_err(db)?;
    Ok(r.map(
        |(adresse, actif, contacts_fournisseurs, jours, lecture_scans, rejetes)| ReglageReception {
            adresse,
            actif,
            contacts_fournisseurs,
            jours_quarantaine: i32::from(jours),
            lecture_scans,
            jours_conservation_rejetes: i32::from(rejetes),
            ..ReglageReception::default()
        },
    )
    .unwrap_or_default())
}

async fn rejeter_quarantaine_echue(
    conn: &mut PgConnection,
    etab: Uuid,
    jours: i32,
    maintenant: DateTime<Utc>,
) -> Result<(), EntDbError> {
    sqlx::query("UPDATE ent_cg_courriel_recu SET etat = 'rejete', motif = 'délai de quarantaine dépassé', traite_le = $3 WHERE etablissement_id = $1 AND etat = 'quarantaine' AND recu_le < $2")
        .bind(etab)
        .bind(maintenant - Duration::days(i64::from(jours)))
        .bind(maintenant)
        .execute(conn)
        .await
        .map_err(db)?;
    Ok(())
}

/// `Some(fournisseur)` si l'expéditeur est accepté (adresse exacte, puis domaine, puis contact d'un fournisseur actif).
async fn expediteur_accepte(
    conn: &mut PgConnection,
    etab: Uuid,
    adresse: &str,
    contacts: bool,
) -> Result<Option<Option<Uuid>>, EntDbError> {
    let adresse = adresse.trim().to_lowercase();
    let domaine = adresse
        .split_once('@')
        .map(|(_, d)| format!("@{d}"))
        .unwrap_or_default();
    let r: Option<(Option<Uuid>,)> = sqlx::query_as(
        "SELECT e.fournisseur_id FROM ent_cg_reception_expediteur e \
          WHERE e.etablissement_id = $1 AND e.actif AND e.motif IN ($2, $3) ORDER BY (e.motif = $2) DESC LIMIT 1",
    )
    .bind(etab)
    .bind(&adresse)
    .bind(&domaine)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    if let Some((f,)) = r {
        return Ok(Some(f));
    }
    if !contacts {
        return Ok(None);
    }
    // Un même contact chez deux fournisseurs : accepté, sans présumer du fournisseur.
    let f: Vec<Uuid> = sqlx::query_scalar(
        "SELECT DISTINCT c.fournisseur_id FROM ent_cg_fournisseur_contact c \
           JOIN ent_cg_fournisseur f ON f.etablissement_id = c.etablissement_id AND f.id = c.fournisseur_id \
          WHERE c.etablissement_id = $1 AND c.actif AND f.etat = 'actif' AND lower(c.courriel) = $2 LIMIT 2",
    )
    .bind(etab)
    .bind(&adresse)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(match f.as_slice() {
        [] => None,
        [seul] => Some(Some(*seul)),
        _ => Some(None),
    })
}

/// Message MIME construit pour la simulation (une pièce jointe au plus).
pub fn message_simule(
    expediteur: &str,
    objet: &str,
    piece: Option<(&str, &[u8])>,
    identifiant: Uuid,
) -> Result<Vec<u8>, EntDbError> {
    let expediteur = expediteur.trim();
    if expediteur
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '<' | '>' | ',' | ';' | '"'))
        || !expediteur.contains('@')
        || expediteur.len() > 160
    {
        return Err(refus("adresse de l'expéditeur invalide"));
    }
    let b64 = |o: &[u8]| base64::engine::general_purpose::STANDARD.encode(o);
    let mut m = format!(
        "From: <{expediteur}>\r\nSubject: =?utf-8?B?{}?=\r\nMessage-ID: <simulation-{identifiant}@scolia.invalid>\r\nMIME-Version: 1.0\r\n\
         Content-Type: multipart/mixed; boundary=\"scolia-simulation\"\r\n\r\n--scolia-simulation\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n\
         Message simulé.\r\n",
        b64(coupe(objet, 200).as_bytes())
    );
    if let Some((nom, contenu)) = piece {
        let nom: String = coupe(nom, 120)
            .chars()
            .filter(|c| !matches!(c, '"' | '\\'))
            .collect();
        let nom = if nom.is_empty() {
            "piece".to_string()
        } else {
            nom
        };
        m.push_str(&format!(
            "--scolia-simulation\r\nContent-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=\"{nom}\"\r\nContent-Transfer-Encoding: base64\r\n\r\n"
        ));
        let encode = b64(contenu);
        for bloc in encode.as_bytes().chunks(76) {
            m.push_str(&String::from_utf8_lossy(bloc));
            m.push_str("\r\n");
        }
    }
    m.push_str("--scolia-simulation--\r\n");
    Ok(m.into_bytes())
}

fn lire(octets: &[u8]) -> Result<MessageRecu, EntDbError> {
    lire_message(octets).map_err(|e| EntDbError::ConflitDossierDetail(e.to_string()))
}

fn image_de_signature(p: &PieceRecue) -> bool {
    p.contenu.len() < IMAGE_MIN_OCTETS
        && ent_object::upload::detecter(&p.contenu).is_ok_and(|t| t.mime().starts_with("image/"))
}

impl PgEnt {
    pub async fn cg_reglage_reception_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<ReglageReception, EntDbError> {
        self.cg_exiger_un(etab, actor, role, DROITS_LECTURE).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut r = reglage_reception(&mut tx, etab).await?;
        r.lecteur_disponible = self.lecteur_scans().is_some();
        attribuer_adresse(&mut tx, etab, &mut r).await?;
        Ok(r)
    }

    pub async fn cg_regler_reception_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ReglageReception,
        maintenant: DateTime<Utc>,
    ) -> Result<ReglageReception, EntDbError> {
        self.cg_exiger_un(etab, actor, role, &[Action::ComptabiliteParametrer])
            .await?;
        let mut adresse = b
            .adresse
            .as_deref()
            .map(|a| {
                a.chars()
                    .filter(|c| !c.is_whitespace())
                    .collect::<String>()
                    .to_lowercase()
            })
            .filter(|s| !s.is_empty());
        if let Some(a) = &adresse {
            if motif_expediteur(a)
                .map(|m| m.starts_with('@'))
                .unwrap_or(true)
            {
                return Err(refus("adresse de réception invalide"));
            }
        }
        if !(1..=180).contains(&b.jours_quarantaine) {
            return Err(refus("délai de quarantaine : de 1 à 180 jours"));
        }
        if !(0..=180).contains(&b.jours_conservation_rejetes) {
            return Err(refus(
                "conservation des messages rejetés : de 0 à 180 jours",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut courant = ReglageReception::default();
        attribuer_adresse(&mut tx, etab, &mut courant).await?;
        if let Some(a) = &adresse {
            let domaine = courant
                .adresse_attribuee
                .rsplit('@')
                .next()
                .unwrap_or_default();
            if *a == courant.adresse_attribuee {
                adresse = None;
            } else if a.ends_with(&format!("@{domaine}")) {
                // Le domaine de réception porte les adresses attribuées : nul ne prend celle d'un autre.
                return Err(refus("cette adresse n'est pas disponible"));
            }
        }
        let ecrit = sqlx::query(
            "INSERT INTO ent_cg_reception_reglage (etablissement_id, adresse, actif, contacts_fournisseurs, jours_quarantaine, lecture_scans, maj_par_user_id, maj_le, jours_conservation_rejetes) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9) ON CONFLICT (etablissement_id) DO UPDATE SET adresse = $2, actif = $3, contacts_fournisseurs = $4, \
                jours_quarantaine = $5, lecture_scans = $6, maj_par_user_id = $7, maj_le = $8, jours_conservation_rejetes = $9",
        )
        .bind(etab)
        .bind(&adresse)
        .bind(b.actif)
        .bind(b.contacts_fournisseurs)
        .bind(b.jours_quarantaine as i16)
        .bind(b.lecture_scans)
        .bind(actor)
        .bind(maintenant)
        .bind(b.jours_conservation_rejetes as i16)
        .execute(&mut *tx)
        .await;
        if let Err(sqlx::Error::Database(e)) = &ecrit {
            if e.constraint() == Some("ent_cg_reception_reglage_adresse_uq") {
                return Err(conflit("cette adresse n'est pas disponible"));
            }
        }
        ecrit.map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "reception_reglee",
            None,
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.cg_reglage_reception_a(etab, actor, role).await
    }

    pub async fn cg_expediteurs_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<ExpediteurDto>, EntDbError> {
        self.cg_exiger_un(etab, actor, role, DROITS_GESTION).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Vec<(Uuid, String, Option<Uuid>, Option<String>)> = sqlx::query_as(
            "SELECT e.id, e.motif, e.fournisseur_id, f.raison_sociale FROM ent_cg_reception_expediteur e \
               LEFT JOIN ent_cg_fournisseur f ON f.etablissement_id = e.etablissement_id AND f.id = e.fournisseur_id \
              WHERE e.etablissement_id = $1 AND e.actif ORDER BY e.motif LIMIT 1000",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(r.into_iter()
            .map(
                |(id, motif, fournisseur_id, fournisseur_nom)| ExpediteurDto {
                    id,
                    motif,
                    fournisseur_id,
                    fournisseur_nom,
                },
            )
            .collect())
    }

    async fn inscrire_expediteur(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        actor: Uuid,
        motif: &str,
        fournisseur: Option<Uuid>,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        if let Some(f) = fournisseur {
            crate::comptabilite_demandes::fournisseur_actif(conn, etab, f).await?;
        }
        let id: Uuid = sqlx::query_scalar(
            "INSERT INTO ent_cg_reception_expediteur (id, etablissement_id, motif, fournisseur_id, cree_par_user_id, cree_le) VALUES ($1,$2,$3,$4,$5,$6) \
             ON CONFLICT (etablissement_id, motif) DO UPDATE SET actif = TRUE, fournisseur_id = COALESCE($4, ent_cg_reception_expediteur.fournisseur_id) RETURNING id",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(motif)
        .bind(fournisseur)
        .bind(actor)
        .bind(maintenant)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        geste(
            conn,
            etab,
            actor,
            "expediteur_accepte",
            Some(id),
            None,
            maintenant,
        )
        .await
    }

    pub async fn cg_ajouter_expediteur_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &AjouterExpediteurBody,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<ExpediteurDto>, EntDbError> {
        self.cg_exiger_un(etab, actor, role, &[Action::ComptabiliteParametrer])
            .await?;
        let motif = motif_expediteur(&b.motif)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.inscrire_expediteur(&mut tx, etab, actor, &motif, b.fournisseur_id, maintenant)
            .await?;
        tx.commit().await.map_err(db)?;
        self.cg_expediteurs_a(etab, actor, role).await
    }

    pub async fn cg_retirer_expediteur_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<ExpediteurDto>, EntDbError> {
        self.cg_exiger_un(etab, actor, role, &[Action::ComptabiliteParametrer])
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_cg_reception_expediteur SET actif = FALSE WHERE etablissement_id = $1 AND id = $2 AND actif")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        geste(
            &mut tx,
            etab,
            actor,
            "expediteur_retire",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.cg_expediteurs_a(etab, actor, role).await
    }

    /// Un message arrive (simulation aujourd'hui, relevé de boîte demain). Accepté : ses pièces jointes deviennent des pièces
    /// entrantes ; sinon il attend en quarantaine sans que rien n'en soit lu.
    pub async fn cg_recevoir_courriel_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        octets: &[u8],
        maintenant: DateTime<Utc>,
    ) -> Result<CourrielRecuDto, EntDbError> {
        self.cg_exiger_un(etab, actor, role, DROITS_GESTION).await?;
        let message = lire(octets)?;
        // Antivirus sur le message entier avant de le conserver (échec fermé).
        match self.politique_fichiers().analyser_texte(
            UsageFichier::Document,
            "message.eml",
            octets,
        ) {
            Ok(()) => {}
            Err(ErreurFichier::Infecte(_)) => {
                return Err(refus(
                    "message refusé par l'antivirus : rien n'est conservé",
                ))
            }
            Err(e) => return Err(EntDbError::Fichier(e)),
        }
        let empreinte = ent_object::sha256_hex(octets);
        let expediteur = coupe(&message.expediteur, 200);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let reglage = reglage_reception(&mut tx, etab).await?;
        if !reglage.actif {
            return Err(conflit(
                "la réception par courriel est désactivée pour cet établissement",
            ));
        }
        sqlx::query(
            "SELECT pg_advisory_xact_lock(hashtextextended('cg_courriel:' || $1::TEXT, 0))",
        )
        .bind(etab)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let deja: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_cg_courriel_recu WHERE etablissement_id = $1 AND entite_id = $2 AND sha256 = $3)")
            .bind(etab)
            .bind(entite)
            .bind(&empreinte)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if deja {
            return Err(conflit("ce message a déjà été reçu"));
        }
        let accepte = expediteur_accepte(&mut tx, etab, &expediteur, reglage.contacts_fournisseurs)
            .await?
            .is_some();
        if !accepte {
            let (attente,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_cg_courriel_recu WHERE etablissement_id = $1 AND entite_id = $2 AND etat = 'quarantaine'")
                .bind(etab)
                .bind(entite)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
            if attente >= MAX_QUARANTAINE {
                return Err(conflit(
                    "trop de messages en quarantaine : videz-la d'abord",
                ));
            }
        }
        let id = Uuid::new_v4();
        let cle = ObjectStore::key_for(etab, "cg_courriel", id, "eml");
        sqlx::query(
            "INSERT INTO ent_cg_courriel_recu (id, etablissement_id, entite_id, sha256, cle_objet, message_id, expediteur, objet, nb_pieces, etat, recu_par_user_id, recu_le) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12)",
        )
        .bind(id)
        .bind(etab)
        .bind(entite)
        .bind(&empreinte)
        .bind(&cle)
        .bind(message.message_id.as_deref().map(|m| coupe(m, 300)))
        .bind(&expediteur)
        .bind(coupe(&message.objet, 300))
        .bind((message.pieces.len() + message.pieces_omises) as i32)
        .bind(if accepte { "a_traiter" } else { "quarantaine" })
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let info = self.objet_put(&cle, octets).await?;
        crate::objets::enregistrer_objet(&mut *tx, etab, &info, Some("message/rfc822")).await?;
        geste(
            &mut tx,
            etab,
            actor,
            "courriel_recu",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        if accepte {
            self.traiter_courriel(etab, actor, id, maintenant).await?;
        }
        self.courriel_recu(etab, id).await
    }

    /// Transforme les pièces jointes en pièces entrantes. Rejouable : une pièce déjà traitée ne l'est pas deux fois.
    async fn traiter_courriel(
        &self,
        etab: Uuid,
        actor: Uuid,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (cle, expediteur): (String, String) = sqlx::query_as("SELECT cle_objet, expediteur FROM ent_cg_courriel_recu WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let contacts = reglage_reception(&mut tx, etab)
            .await?
            .contacts_fournisseurs;
        let fournisseur = expediteur_accepte(&mut tx, etab, &expediteur, contacts)
            .await?
            .flatten();
        let fournisseur = match fournisseur {
            Some(f)
                if crate::comptabilite_demandes::fournisseur_actif(&mut tx, etab, f)
                    .await
                    .is_ok() =>
            {
                Some(f)
            }
            _ => None,
        };
        let faites: Vec<i32> = sqlx::query_scalar("SELECT rang FROM ent_cg_courriel_piece WHERE etablissement_id = $1 AND courriel_id = $2")
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let message = lire(&self.objet_get(&cle).await?)?;
        let total = message.pieces.len() + message.pieces_omises;
        for (k, p) in message.pieces.into_iter().enumerate() {
            let rang = k as i32 + 1;
            if faites.contains(&rang) {
                continue;
            }
            let nom = {
                let n = coupe(&p.nom, 120);
                if n.is_empty() {
                    format!("piece-{rang}")
                } else {
                    n
                }
            };
            let issue: Result<Uuid, String> = if image_de_signature(&p) {
                Err("petite image (logo de signature) ignorée".to_string())
            } else {
                match self
                    .cg_enregistrer_piece(
                        etab,
                        actor,
                        &nom,
                        p.contenu,
                        "courriel",
                        None,
                        fournisseur,
                        maintenant,
                    )
                    .await
                {
                    Ok(piece) => Ok(piece.id),
                    // Refus propre à cette pièce (doublon, format) : noté, les suivantes continuent. Une panne remonte.
                    Err(EntDbError::ConflitDossierDetail(m)) => Err(m),
                    Err(EntDbError::Refus(_, m)) => Err(m.to_string()),
                    // Antivirus injoignable : ce n'est pas un refus de la pièce, le message se reprend plus tard.
                    Err(EntDbError::Fichier(e)) if e != ErreurFichier::AnalyseIndisponible => {
                        Err(e.to_string())
                    }
                    Err(e) => return Err(e),
                }
            };
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            sqlx::query(
                "INSERT INTO ent_cg_courriel_piece (id, etablissement_id, courriel_id, rang, nom, piece_id, refus, cree_le) VALUES ($1,$2,$3,$4,$5,$6,$7,$8) \
                 ON CONFLICT (etablissement_id, courriel_id, rang) DO NOTHING",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(rang)
            .bind(&nom)
            .bind(issue.as_ref().ok())
            .bind(issue.as_ref().err().map(|m| coupe(m, 300)))
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            tx.commit().await.map_err(db)?;
        }
        let motif = match total {
            0 => Some("aucune pièce jointe".to_string()),
            n if n > ent_mail::entrant::PIECES_LUES_MAX => Some(format!(
                "{n} pièces jointes : seules les {} premières sont lues",
                ent_mail::entrant::PIECES_LUES_MAX
            )),
            _ => None,
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("UPDATE ent_cg_courriel_recu SET etat = 'traite', motif = $3, traite_par_user_id = $4, traite_le = $5 WHERE etablissement_id = $1 AND id = $2 AND etat = 'a_traiter'")
            .bind(etab)
            .bind(id)
            .bind(motif)
            .bind(actor)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    async fn courriels_de(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        seul: Option<Uuid>,
    ) -> Result<Vec<CourrielRecuDto>, EntDbError> {
        type Ligne = (
            Uuid,
            String,
            String,
            DateTime<Utc>,
            String,
            Option<String>,
            i32,
        );
        let lignes: Vec<Ligne> = sqlx::query_as(
            "SELECT id, expediteur, objet, recu_le, etat, motif, nb_pieces FROM ent_cg_courriel_recu \
              WHERE etablissement_id = $1 AND ($2::UUID IS NULL OR id = $2) ORDER BY (etat IN ('quarantaine', 'a_traiter')) DESC, recu_le DESC, id LIMIT 200",
        )
        .bind(etab)
        .bind(seul)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let ids: Vec<Uuid> = lignes.iter().map(|l| l.0).collect();
        let pieces: Vec<(Uuid, String, Option<Uuid>, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT c.courriel_id, c.nom, c.piece_id, p.numero, c.refus FROM ent_cg_courriel_piece c \
               LEFT JOIN ent_cg_piece_entrante p ON p.etablissement_id = c.etablissement_id AND p.id = c.piece_id \
              WHERE c.etablissement_id = $1 AND c.courriel_id = ANY($2) ORDER BY c.courriel_id, c.rang",
        )
        .bind(etab)
        .bind(&ids)
        .fetch_all(conn)
        .await
        .map_err(db)?;
        Ok(lignes
            .into_iter()
            .map(
                |(id, expediteur, objet, recu_le, etat, motif, nb_pieces)| CourrielRecuDto {
                    id,
                    expediteur,
                    objet,
                    recu_le,
                    etat,
                    motif,
                    nb_pieces,
                    pieces: pieces
                        .iter()
                        .filter(|p| p.0 == id)
                        .map(|(_, nom, piece_id, piece_numero, refus)| CourrielPieceDto {
                            nom: nom.clone(),
                            piece_id: *piece_id,
                            piece_numero: piece_numero.clone(),
                            refus: refus.clone(),
                        })
                        .collect(),
                },
            )
            .collect())
    }

    async fn courriel_recu(&self, etab: Uuid, id: Uuid) -> Result<CourrielRecuDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.courriels_de(&mut tx, etab, Some(id))
            .await?
            .pop()
            .ok_or_else(introuvable)
    }

    /// Messages reçus ; ceux restés trop longtemps en quarantaine sont rejetés au passage.
    pub async fn cg_courriels_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<CourrielRecuDto>, EntDbError> {
        self.cg_exiger_un(etab, actor, role, DROITS_GESTION).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jours = reglage_reception(&mut tx, etab).await?.jours_quarantaine;
        rejeter_quarantaine_echue(&mut tx, etab, jours, maintenant).await?;
        let r = self.courriels_de(&mut tx, etab, None).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// Sort un message de quarantaine (ou reprend un traitement interrompu).
    pub async fn cg_accepter_courriel_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &AccepterCourrielBody,
        maintenant: DateTime<Utc>,
    ) -> Result<CourrielRecuDto, EntDbError> {
        self.cg_exiger_un(etab, actor, role, DROITS_GESTION).await?;
        if b.retenir_expediteur {
            self.cg_exiger_un(etab, actor, role, &[Action::ComptabiliteParametrer])
                .await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (etat, expediteur): (String, String) = sqlx::query_as("SELECT etat, expediteur FROM ent_cg_courriel_recu WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if etat != "quarantaine" && etat != "a_traiter" {
            return Err(conflit("ce message est déjà traité"));
        }
        if b.retenir_expediteur {
            self.inscrire_expediteur(
                &mut tx,
                etab,
                actor,
                &motif_expediteur(&expediteur)?,
                None,
                maintenant,
            )
            .await?;
        }
        sqlx::query("UPDATE ent_cg_courriel_recu SET etat = 'a_traiter' WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "courriel_accepte",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.traiter_courriel(etab, actor, id, maintenant).await?;
        self.courriel_recu(etab, id).await
    }

    pub async fn cg_rejeter_courriel_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &RejeterCourrielBody,
        maintenant: DateTime<Utc>,
    ) -> Result<CourrielRecuDto, EntDbError> {
        self.cg_exiger_un(etab, actor, role, DROITS_GESTION).await?;
        let motif = coupe(&b.motif, 300);
        if motif.is_empty() {
            return Err(refus("indiquer le motif du rejet"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_cg_courriel_recu SET etat = 'rejete', motif = $3, traite_par_user_id = $4, traite_le = $5 \
              WHERE etablissement_id = $1 AND id = $2 AND etat IN ('quarantaine', 'a_traiter')",
        )
        .bind(etab)
        .bind(id)
        .bind(&motif)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit("ce message est introuvable ou déjà traité"));
        }
        geste(
            &mut tx,
            etab,
            actor,
            "courriel_rejete",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        // Conservation réglée à zéro : détruit tout de suite. Un échec du magasin se rattrape à la tâche horaire.
        if let Err(e) = self.cg_purger_courriels_rejetes(etab, maintenant).await {
            tracing::warn!(etablissement = %etab, error = %e, "purge des courriels rejetés en échec");
        }
        self.courriel_recu(etab, id).await
    }

    /// Rejette les messages restés trop longtemps en quarantaine puis détruit le fichier (pièces jointes comprises) des messages
    /// rejetés depuis plus que le délai réglé. Les pièces entrantes déjà créées et les factures ne sont jamais touchées ; la
    /// ligne de réception reste. Le fichier part **avant** la marque (une panne entre les deux se rattrape, suppression idempotente).
    pub async fn cg_purger_courriels_rejetes(
        &self,
        etab: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let reglage = reglage_reception(&mut tx, etab).await?;
        rejeter_quarantaine_echue(&mut tx, etab, reglage.jours_quarantaine, maintenant).await?;
        let echus: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT id, cle_objet FROM ent_cg_courriel_recu WHERE etablissement_id = $1 AND etat = 'rejete' AND purge_le IS NULL \
              AND ent_aujourdhui_etab($1, COALESCE(traite_le, recu_le)) + $2::INT <= ent_aujourdhui_etab($1, $3) ORDER BY recu_le LIMIT 500",
        )
        .bind(etab)
        .bind(reglage.jours_conservation_rejetes)
        .bind(maintenant)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let n = echus.len();
        for (id, cle) in echus {
            self.objet_supprimer(&cle).await?;
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            crate::objets::marquer_objet_supprime(&mut *tx, etab, &cle).await?;
            sqlx::query("UPDATE ent_cg_courriel_recu SET purge_le = $3 WHERE etablissement_id = $1 AND id = $2 AND etat = 'rejete'")
                .bind(etab)
                .bind(id)
                .bind(maintenant)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            tx.commit().await.map_err(db)?;
        }
        Ok(n)
    }

    /// Une passe de la purge pour tous les établissements qui ont reçu des messages. Une erreur chez l'un n'arrête pas les autres.
    pub async fn cg_courriels_purger_tache(&self) -> Result<usize, EntDbError> {
        let etabs: Vec<(Uuid,)> = lire_par_etablissement(
            self.pool(),
            ContexteSysteme::JobPlanifie("cg_courriels_purge"),
            "SELECT DISTINCT etablissement_id FROM ent_cg_courriel_recu WHERE purge_le IS NULL AND etat IN ('quarantaine', 'rejete')",
        )
        .await?;
        let mut n = 0;
        for (etab,) in etabs {
            match self.cg_purger_courriels_rejetes(etab, Utc::now()).await {
                Ok(k) => n += k,
                Err(e) => {
                    tracing::warn!(etablissement = %etab, error = %e, "purge des courriels rejetés en échec")
                }
            }
        }
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expediteurs_acceptes_adresse_ou_domaine_jamais_un_domaine_ouvert() {
        assert_eq!(
            motif_expediteur(" Compta@Papeterie.FR ").unwrap(),
            "compta@papeterie.fr"
        );
        assert_eq!(motif_expediteur("@papeterie.fr").unwrap(), "@papeterie.fr");
        assert_eq!(
            motif_expediteur("jean@gmail.com").unwrap(),
            "jean@gmail.com"
        );
        for m in [
            "@gmail.com",
            "papeterie.fr",
            "a@b",
            "a @b.fr",
            "a@b@c.fr",
            "@.fr",
        ] {
            assert!(motif_expediteur(m).is_err(), "{m}");
        }
    }

    #[test]
    fn le_message_simule_se_relit_et_refuse_une_injection_d_en_tete() {
        let m = message_simule(
            "compta@papeterie.fr",
            "Facture\r\nBcc: x@y.fr",
            Some(("fa\"c.pdf", b"%PDF-1.4\n")),
            Uuid::nil(),
        )
        .unwrap();
        let lu = lire_message(&m).unwrap();
        assert_eq!(lu.expediteur, "compta@papeterie.fr");
        assert_eq!(lu.objet, "FactureBcc: x@y.fr");
        assert_eq!(lu.pieces.len(), 1);
        assert_eq!(lu.pieces[0].nom, "fac.pdf");
        assert_eq!(lu.pieces[0].contenu, b"%PDF-1.4\n");
        assert!(message_simule("a@b.fr\r\nBcc: x@y.fr", "o", None, Uuid::nil()).is_err());
    }
}
