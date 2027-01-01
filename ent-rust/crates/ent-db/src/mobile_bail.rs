//! Baux hors ligne, purge à distance et parc des téléphones (socle 11, lot MB7, `11_MOBILE.md` §12).
//!
//! Le téléphone demande un bail avant de garder une donnée : le serveur fixe la fin (plafond du profil, raccourci par
//! l'établissement), garde l'inventaire et peut ordonner l'effacement. L'horloge est un **paramètre** (`maintenant`) ;
//! `local` est l'heure de l'établissement au même instant (les profils « du jour » s'arrêtent à son minuit).

use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Duration, NaiveDateTime, NaiveTime, Utc};
use ent_auth::Action;
use ent_types::mobile_baux::*;
use uuid::Uuid;

use crate::internat_nuit::{db, refus};

/// Fin d'un bail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plafond {
    /// Durée depuis l'émission.
    Minutes(i64),
    /// Fin du jour local, `n` jours plus tard (0 = minuit ce soir).
    FinDeJour(i64),
}

#[derive(Debug, Clone, Copy)]
pub struct Profil {
    pub code: &'static str,
    pub libelle: &'static str,
    pub sensibilite: &'static str,
    pub plafond: Plafond,
}

const fn p(
    code: &'static str,
    libelle: &'static str,
    sensibilite: &'static str,
    plafond: Plafond,
) -> Profil {
    Profil {
        code,
        libelle,
        sensibilite,
        plafond,
    }
}

/// Profils déclarés par les socles (`11_MOBILE.md` §12.2). Un profil inconnu est refusé.
pub const PROFILS: &[Profil] = &[
    p(
        "aujourdhui.lecture",
        "Accueil et à faire",
        "C1",
        Plafond::Minutes(24 * 60),
    ),
    p(
        "edt.jour",
        "Emploi du temps du jour et du lendemain",
        "C1",
        Plafond::FinDeJour(1),
    ),
    p(
        "appel.jour",
        "Appel du jour (noms et photos des élèves)",
        "C2",
        Plafond::FinDeJour(0),
    ),
    p(
        "appel.activite",
        "Liste d'une activité (étude, internat, sortie)",
        "C2",
        Plafond::Minutes(36 * 60),
    ),
    p(
        "sortie.urgence",
        "Fiches d'urgence d'une sortie",
        "C3",
        Plafond::Minutes(14 * 24 * 60),
    ),
    p(
        "accueil.secours",
        "Interdictions et personnes autorisées du jour",
        "C3",
        Plafond::FinDeJour(0),
    ),
    p(
        "surete.comptage",
        "Liste de comptage d'une alerte",
        "C2",
        Plafond::Minutes(24 * 60),
    ),
    p(
        "notes.saisie",
        "Évaluation en cours de saisie",
        "C2",
        Plafond::Minutes(72 * 60),
    ),
    p(
        "messages.brouillon",
        "Brouillons de messages",
        "C1",
        Plafond::Minutes(7 * 24 * 60),
    ),
    p(
        "cahier.brouillon",
        "Brouillon de fin de séance",
        "C1",
        Plafond::Minutes(7 * 24 * 60),
    ),
    p(
        "lecture",
        "Autres lectures gardées sur le téléphone",
        "C2",
        Plafond::Minutes(24 * 60),
    ),
];

pub fn profil(code: &str) -> Option<&'static Profil> {
    PROFILS.iter().find(|p| p.code == code)
}

/// Plafond du profil exprimé en minutes (affichage et réglage).
pub fn plafond_min(p: &Profil) -> i64 {
    match p.plafond {
        Plafond::Minutes(m) => m,
        Plafond::FinDeJour(n) => (n + 1) * 24 * 60,
    }
}

/// Fin du bail : plafond du profil, raccourci par le réglage de l'établissement (jamais allongé).
pub fn expiration(
    p: &Profil,
    reglage_min: Option<i32>,
    maintenant: DateTime<Utc>,
    local: NaiveDateTime,
) -> DateTime<Utc> {
    let plafond = match p.plafond {
        Plafond::Minutes(m) => maintenant + Duration::minutes(m),
        Plafond::FinDeJour(n) => {
            let minuit = (local.date() + Duration::days(n + 1)).and_time(NaiveTime::MIN);
            maintenant + (minuit - local)
        }
    };
    match reglage_min {
        Some(m) => plafond.min(maintenant + Duration::minutes(i64::from(m))),
        None => plafond,
    }
}

const NB_PERSONNES_MAX: i32 = 5000;

#[derive(sqlx::FromRow)]
struct LigneBail {
    id: Uuid,
    profil_code: String,
    sensibilite: String,
    nb_personnes: i32,
    emis_le: DateTime<Utc>,
    expire_le: DateTime<Utc>,
    etat: String,
}

const COLONNES_BAIL: &str = "id, profil_code, sensibilite, nb_personnes, emis_le, expire_le, etat";

impl From<LigneBail> for BailDto {
    fn from(l: LigneBail) -> Self {
        BailDto {
            libelle: profil(&l.profil_code)
                .map_or_else(|| l.profil_code.clone(), |p| p.libelle.to_string()),
            id: l.id,
            profil: l.profil_code,
            sensibilite: l.sensibilite,
            nb_personnes: l.nb_personnes,
            emis_le: l.emis_le,
            expire_le: l.expire_le,
            etat: l.etat,
        }
    }
}

/// Qui demande : la personne et sa session (l'appareil est retrouvé par la session).
#[derive(Debug, Clone, Copy)]
pub struct Demandeur {
    pub etablissement_id: Uuid,
    pub user_id: Uuid,
    pub session_id: Uuid,
}

async fn appareil_de_session(
    tx: &mut TenantTx<'_>,
    d: &Demandeur,
) -> Result<Option<Uuid>, EntDbError> {
    sqlx::query_scalar(
        "SELECT id FROM ent_mob_appareil WHERE etablissement_id = $1 AND session_id = $2 AND user_id = $3 AND revoque_le IS NULL",
    )
    .bind(d.etablissement_id)
    .bind(d.session_id)
    .bind(d.user_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db)
}

async fn marquer_expires(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<(), EntDbError> {
    sqlx::query("UPDATE ent_mob_bail SET etat = 'expire', etat_le = $2 WHERE etablissement_id = $1 AND etat = 'actif' AND expire_le <= $2")
        .bind(etab)
        .bind(maintenant)
        .execute(&mut **tx)
        .await
        .map_err(db)?;
    Ok(())
}

/// Ordre d'effacement pour chaque couple (session, appareil) actif de la personne, et baux marqués « purge demandée ».
async fn ordonner(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    user: Uuid,
    appareil: Option<Uuid>,
    motif: &str,
    par: Option<Uuid>,
    maintenant: DateTime<Utc>,
) -> Result<u64, EntDbError> {
    let cibles: Vec<(Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
        "SELECT session_id, id FROM ent_mob_appareil
          WHERE etablissement_id = $1 AND user_id = $2 AND ($3::uuid IS NULL AND revoque_le IS NULL OR id = $3)
          UNION
         SELECT session_id, appareil_id FROM ent_mob_bail
          WHERE etablissement_id = $1 AND user_id = $2 AND etat = 'actif' AND ($3::uuid IS NULL OR appareil_id = $3)",
    )
    .bind(etab)
    .bind(user)
    .bind(appareil)
    .fetch_all(&mut **tx)
    .await
    .map_err(db)?;
    for (session, app) in &cibles {
        sqlx::query(
            "INSERT INTO ent_mob_ordre_purge (id, etablissement_id, user_id, session_id, appareil_id, motif, ordonne_par, ordonne_le)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(user)
        .bind(session)
        .bind(app)
        .bind(motif)
        .bind(par)
        .bind(maintenant)
        .execute(&mut **tx)
        .await
        .map_err(db)?;
    }
    sqlx::query(
        "UPDATE ent_mob_bail SET etat = 'purge_demandee', etat_le = $4
          WHERE etablissement_id = $1 AND user_id = $2 AND etat = 'actif' AND ($3::uuid IS NULL OR appareil_id = $3)",
    )
    .bind(etab)
    .bind(user)
    .bind(appareil)
    .bind(maintenant)
    .execute(&mut **tx)
    .await
    .map_err(db)?;
    Ok(cibles.len() as u64)
}

async fn inventaire(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    appareil: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<InventairePerteDto, EntDbError> {
    // Tout ce qui n'a pas expiré ni été rendu : un effacement demandé n'est pas un effacement fait.
    let lignes: Vec<LigneBail> = sqlx::query_as(&format!(
        "SELECT {COLONNES_BAIL} FROM ent_mob_bail
          WHERE etablissement_id = $1 AND appareil_id = $2 AND etat IN ('actif', 'purge_demandee') AND expire_le > $3
          ORDER BY sensibilite DESC, expire_le"
    ))
    .bind(etab)
    .bind(appareil)
    .bind(maintenant)
    .fetch_all(&mut **tx)
    .await
    .map_err(db)?;
    let baux: Vec<BailDto> = lignes.into_iter().map(BailDto::from).collect();
    Ok(InventairePerteDto {
        appareil_id: appareil,
        nb_personnes: baux.iter().map(|b| b.nb_personnes).sum(),
        sensibilite_max: baux
            .iter()
            .map(|b| b.sensibilite.clone())
            .max()
            .unwrap_or_default(),
        baux,
    })
}

/// Révoque l'appareil (s'il est actif) et la session qu'il a ouverte, ordonne la purge, rend l'inventaire.
async fn perdre(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    appareil: Uuid,
    proprietaire: Uuid,
    motif_revocation: &str,
    par: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<InventairePerteDto, EntDbError> {
    // L'ordre et l'inventaire précèdent la révocation : `ordonner` lit la session de l'appareil.
    ordonner(
        tx,
        etab,
        proprietaire,
        Some(appareil),
        "perte",
        Some(par),
        maintenant,
    )
    .await?;
    let inv = inventaire(tx, etab, appareil, maintenant).await?;
    let session: Option<(Option<Uuid>,)> = sqlx::query_as(
        "UPDATE ent_mob_appareil SET revoque_le = $3, revoque_motif = $4
          WHERE etablissement_id = $1 AND id = $2 AND revoque_le IS NULL RETURNING session_id",
    )
    .bind(etab)
    .bind(appareil)
    .bind(maintenant)
    .bind(motif_revocation)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db)?;
    let sessions: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM ent_session WHERE etablissement_id = $1 AND user_id = $2 AND revoked_at IS NULL
            AND (appareil_id = $3 OR id = $4)",
    )
    .bind(etab)
    .bind(proprietaire)
    .bind(appareil)
    .bind(session.and_then(|s| s.0))
    .fetch_all(&mut **tx)
    .await
    .map_err(db)?;
    sqlx::query(
        "UPDATE ent_session SET revoked_at = $3
          WHERE etablissement_id = $1 AND id = ANY($2) AND revoked_at IS NULL",
    )
    .bind(etab)
    .bind(&sessions)
    .bind(maintenant)
    .execute(&mut **tx)
    .await
    .map_err(db)?;
    Ok(inv)
}

impl PgEnt {
    /// Accorde (ou renouvelle) un bail. L'établissement peut avoir coupé le profil : refus.
    pub async fn mob_bail_accorder(
        &self,
        d: Demandeur,
        s: &BailSaisieDto,
        maintenant: DateTime<Utc>,
        local: NaiveDateTime,
    ) -> Result<BailDto, EntDbError> {
        let prof = profil(&s.profil).ok_or_else(|| refus("profil hors ligne inconnu"))?;
        if !(0..=NB_PERSONNES_MAX).contains(&s.nb_personnes) {
            return Err(refus("nombre de personnes invalide"));
        }
        let objet_cle = match (s.objet_type.as_deref(), s.objet_id) {
            (None, None) => String::new(),
            (Some(t), Some(id))
                if !t.is_empty()
                    && t.len() <= 30
                    && t.bytes().all(|b| b.is_ascii_lowercase() || b == b'_') =>
            {
                format!("{t}:{id}")
            }
            _ => return Err(refus("objet du bail invalide")),
        };
        let mut tx = TenantTx::begin(self.pool(), d.etablissement_id)
            .await
            .map_err(db)?;
        let reglage: Option<(Option<i32>, bool)> = sqlx::query_as(
            "SELECT duree_max_min, desactive FROM ent_mob_profil_reglage WHERE etablissement_id = $1 AND profil_code = $2",
        )
        .bind(d.etablissement_id)
        .bind(prof.code)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if reglage.is_some_and(|r| r.1) {
            return Err(refus(
                "l'établissement n'autorise pas cette donnée hors ligne",
            ));
        }
        let expire = expiration(prof, reglage.and_then(|r| r.0), maintenant, local);
        marquer_expires(&mut tx, d.etablissement_id, maintenant).await?;
        let appareil = appareil_de_session(&mut tx, &d).await?;
        let ligne: LigneBail = sqlx::query_as(&format!(
            "INSERT INTO ent_mob_bail (id, etablissement_id, user_id, session_id, appareil_id, profil_code, objet_cle,
                    sensibilite, nb_personnes, emis_le, expire_le, etat, etat_le)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,'actif',$10)
             ON CONFLICT (etablissement_id, session_id, profil_code, objet_cle) WHERE etat = 'actif'
             DO UPDATE SET appareil_id = EXCLUDED.appareil_id, nb_personnes = EXCLUDED.nb_personnes,
                           emis_le = EXCLUDED.emis_le, expire_le = EXCLUDED.expire_le, etat_le = EXCLUDED.etat_le
             RETURNING {COLONNES_BAIL}"
        ))
        .bind(Uuid::new_v4())
        .bind(d.etablissement_id)
        .bind(d.user_id)
        .bind(d.session_id)
        .bind(appareil)
        .bind(prof.code)
        .bind(objet_cle)
        .bind(prof.sensibilite)
        .bind(s.nb_personnes)
        .bind(maintenant)
        .bind(expire)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(ligne.into())
    }

    /// Baux encore actifs de la session (écran « Ce qui est sur le téléphone »).
    pub async fn mob_baux_de_session(
        &self,
        d: Demandeur,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<BailDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), d.etablissement_id)
            .await
            .map_err(db)?;
        marquer_expires(&mut tx, d.etablissement_id, maintenant).await?;
        let lignes: Vec<LigneBail> = sqlx::query_as(&format!(
            "SELECT {COLONNES_BAIL} FROM ent_mob_bail
              WHERE etablissement_id = $1 AND user_id = $2 AND session_id = $3 AND etat = 'actif'
              ORDER BY sensibilite DESC, expire_le"
        ))
        .bind(d.etablissement_id)
        .bind(d.user_id)
        .bind(d.session_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(lignes.into_iter().map(BailDto::from).collect())
    }

    /// Le téléphone rend un bail (donnée effacée). `false` : bail inconnu, d'un autre ou déjà clos.
    pub async fn mob_bail_rendre(
        &self,
        d: Demandeur,
        bail: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), d.etablissement_id)
            .await
            .map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_mob_bail SET etat = 'rendu', etat_le = $5
              WHERE etablissement_id = $1 AND id = $2 AND user_id = $3 AND session_id = $4 AND etat = 'actif'",
        )
        .bind(d.etablissement_id)
        .bind(bail)
        .bind(d.user_id)
        .bind(d.session_id)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        tx.commit().await.map_err(db)?;
        Ok(n > 0)
    }

    /// Ordres d'effacement à exécuter par ce téléphone (cette session ou cet appareil).
    pub async fn mob_purges_en_attente(
        &self,
        d: Demandeur,
    ) -> Result<Vec<OrdrePurgeDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), d.etablissement_id)
            .await
            .map_err(db)?;
        let appareil = appareil_de_session(&mut tx, &d).await?;
        let lignes: Vec<(Uuid, String, DateTime<Utc>)> = sqlx::query_as(
            "SELECT id, motif, ordonne_le FROM ent_mob_ordre_purge
              WHERE etablissement_id = $1 AND user_id = $2 AND confirme_le IS NULL AND (session_id = $3 OR appareil_id = $4)
              ORDER BY ordonne_le",
        )
        .bind(d.etablissement_id)
        .bind(d.user_id)
        .bind(d.session_id)
        .bind(appareil)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(lignes
            .into_iter()
            .map(|(id, motif, ordonne_le)| OrdrePurgeDto {
                id,
                motif,
                ordonne_le,
            })
            .collect())
    }

    /// Le téléphone confirme avoir tout effacé. `false` : ordre inconnu ou destiné à un autre.
    pub async fn mob_purge_confirmer(
        &self,
        d: Demandeur,
        ordre: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), d.etablissement_id)
            .await
            .map_err(db)?;
        let appareil = appareil_de_session(&mut tx, &d).await?;
        let n = sqlx::query(
            "UPDATE ent_mob_ordre_purge SET confirme_le = $6
              WHERE etablissement_id = $1 AND id = $2 AND user_id = $3 AND confirme_le IS NULL AND (session_id = $4 OR appareil_id = $5)",
        )
        .bind(d.etablissement_id)
        .bind(ordre)
        .bind(d.user_id)
        .bind(d.session_id)
        .bind(appareil)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n > 0 {
            sqlx::query(
                "UPDATE ent_mob_bail SET etat = 'purge_confirmee', etat_le = $4
                  WHERE etablissement_id = $1 AND user_id = $2 AND (session_id = $3 OR appareil_id = $5)
                    AND etat IN ('actif', 'purge_demandee')",
            )
            .bind(d.etablissement_id)
            .bind(d.user_id)
            .bind(d.session_id)
            .bind(maintenant)
            .bind(appareil)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(n > 0)
    }

    /// « J'ai perdu ce téléphone » (la personne, depuis un autre appareil ou le web). `None` : pas un de ses appareils actifs.
    pub async fn mob_appareil_perdu(
        &self,
        etab: Uuid,
        user: Uuid,
        appareil: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<Option<InventairePerteDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let actif: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_mob_appareil WHERE etablissement_id = $1 AND id = $2 AND user_id = $3 AND revoque_le IS NULL FOR UPDATE",
        )
        .bind(etab)
        .bind(appareil)
        .bind(user)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if actif.is_none() {
            return Ok(None);
        }
        let inv = perdre(&mut tx, etab, appareil, user, "perdu", user, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(Some(inv))
    }

    /// Parc des téléphones de l'établissement (direction).
    pub async fn mob_parc(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<AppareilParcDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::MobileParcGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        type L = (
            Uuid,
            Uuid,
            String,
            String,
            String,
            DateTime<Utc>,
            DateTime<Utc>,
            Option<DateTime<Utc>>,
            Option<String>,
            i64,
            bool,
        );
        let lignes: Vec<L> = sqlx::query_as(
            "SELECT a.id, a.user_id, coalesce(nullif(u.display_name, ''), u.email), a.nom, a.plateforme, a.cree_le,
                    a.derniere_vue_le, a.revoque_le, a.revoque_motif,
                    (SELECT count(*) FROM ent_mob_bail b WHERE b.etablissement_id = a.etablissement_id AND b.appareil_id = a.id
                        AND b.etat IN ('actif', 'purge_demandee') AND b.expire_le > $2),
                    EXISTS (SELECT 1 FROM ent_mob_ordre_purge o WHERE o.etablissement_id = a.etablissement_id
                        AND o.appareil_id = a.id AND o.confirme_le IS NULL)
               FROM ent_mob_appareil a JOIN ent_user u ON u.id = a.user_id
              WHERE a.etablissement_id = $1
              ORDER BY (a.revoque_le IS NOT NULL), a.derniere_vue_le DESC
              LIMIT 500",
        )
        .bind(etab)
        .bind(maintenant)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(lignes
            .into_iter()
            .map(|l| AppareilParcDto {
                id: l.0,
                user_id: l.1,
                personne: l.2,
                nom: l.3,
                plateforme: l.4,
                cree_le: l.5,
                derniere_vue_le: l.6,
                revoque_le: l.7,
                revoque_motif: l.8,
                baux_actifs: l.9,
                purge_en_attente: l.10,
            })
            .collect())
    }

    /// La direction déclare un appareil perdu ou volé (ou le retire) : révocation, ordre de purge, inventaire.
    pub async fn mob_parc_perte(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        appareil: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<Option<InventairePerteDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::MobileParcGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let proprietaire: Option<(Uuid,)> = sqlx::query_as(
            "SELECT user_id FROM ent_mob_appareil WHERE etablissement_id = $1 AND id = $2 AND revoque_le IS NULL FOR UPDATE",
        )
        .bind(etab)
        .bind(appareil)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((user,)) = proprietaire else {
            return Ok(None);
        };
        let inv = perdre(
            &mut tx,
            etab,
            appareil,
            user,
            "direction",
            actor,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(Some(inv))
    }

    /// Ordonne l'effacement de tous les téléphones d'une personne (sans la déconnecter). Rend le nombre d'ordres.
    pub async fn mob_parc_purger_personne(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        user: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<u64, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::MobileParcGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Une personne ni rattachée ni équipée dans cet établissement est « introuvable ».
        let connue: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2)
                 OR EXISTS (SELECT 1 FROM ent_mob_appareil WHERE etablissement_id = $1 AND user_id = $2)",
        )
        .bind(etab)
        .bind(user)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !connue {
            return Err(domain_eleve::DomainError::NotFound.into());
        }
        let n = ordonner(
            &mut tx,
            etab,
            user,
            None,
            "securite",
            Some(actor),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    pub async fn mob_profils(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<ProfilHorsLigneDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::MobileParcGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let reglages: Vec<(String, Option<i32>, bool)> = sqlx::query_as(
            "SELECT profil_code, duree_max_min, desactive FROM ent_mob_profil_reglage WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(PROFILS
            .iter()
            .map(|p| {
                let r = reglages.iter().find(|r| r.0 == p.code);
                ProfilHorsLigneDto {
                    profil: p.code.into(),
                    libelle: p.libelle.into(),
                    sensibilite: p.sensibilite.into(),
                    plafond_min: plafond_min(p) as i32,
                    duree_max_min: r.and_then(|r| r.1),
                    desactive: r.is_some_and(|r| r.2),
                }
            })
            .collect())
    }

    /// Raccourcit la durée d'un profil ou le coupe. Jamais au-delà du plafond.
    pub async fn mob_profil_regler(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &ProfilReglageSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::MobileParcGerer)
            .await?;
        let p = profil(&s.profil).ok_or_else(|| refus("profil hors ligne inconnu"))?;
        if s.duree_max_min
            .is_some_and(|d| d <= 0 || i64::from(d) > plafond_min(p))
        {
            return Err(refus("la durée doit rester sous le plafond du profil"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_mob_profil_reglage (etablissement_id, profil_code, duree_max_min, desactive, modifie_par, modifie_le)
             VALUES ($1,$2,$3,$4,$5,$6)
             ON CONFLICT (etablissement_id, profil_code)
             DO UPDATE SET duree_max_min = EXCLUDED.duree_max_min, desactive = EXCLUDED.desactive,
                           modifie_par = EXCLUDED.modifie_par, modifie_le = EXCLUDED.modifie_le",
        )
        .bind(etab)
        .bind(p.code)
        .bind(s.duree_max_min)
        .bind(s.desactive)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{NaiveDate, TimeZone};

    fn instants() -> (DateTime<Utc>, NaiveDateTime) {
        let maintenant = Utc.with_ymd_and_hms(2027, 3, 3, 14, 0, 0).unwrap();
        let local = NaiveDate::from_ymd_opt(2027, 3, 3)
            .unwrap()
            .and_hms_opt(15, 0, 0)
            .unwrap();
        (maintenant, local)
    }

    #[test]
    fn appel_jour_finit_a_minuit_local() {
        let (m, l) = instants();
        assert_eq!(
            expiration(profil("appel.jour").unwrap(), None, m, l),
            m + Duration::hours(9)
        );
        assert_eq!(
            expiration(profil("edt.jour").unwrap(), None, m, l),
            m + Duration::hours(33)
        );
    }

    #[test]
    fn le_reglage_raccourcit_sans_jamais_allonger() {
        let (m, l) = instants();
        let p = profil("lecture").unwrap();
        assert_eq!(expiration(p, Some(60), m, l), m + Duration::hours(1));
        assert_eq!(expiration(p, Some(100_000), m, l), m + Duration::hours(24));
    }
}
