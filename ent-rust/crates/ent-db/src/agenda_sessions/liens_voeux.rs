//! Lien public, répartition par vœux et export des inscrits d'une séance à places (socle 19, lot AG6).
//!
//! Le lien public est éteint tant que l'organisateur ne l'active pas ; la base ne garde que l'empreinte du
//! secret ; la page ne reçoit ni identifiant ni nom (le lieu est tu aussi : il peut désigner une personne).

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use domain_eleve::csv_travail::cellule_csv;
use domain_eleve::repartition_voeux::{repartir, Demande};
use ent_types::agenda_sessions::*;
use sqlx::PgConnection;
use uuid::Uuid;

use super::{
    charger_session, conflit, eleves_du_public, est_famille, introuvable, invalide, mes_eleves,
    prevenir, public_admet, Session,
};
use crate::agenda::{journaliser, tz_sql};
use crate::edt_abonnements::{decouper_jeton, empreinte};
use crate::notifications::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Volet « vœux » du détail d'une séance. `noms` : élèves pour qui le lecteur peut agir.
pub(super) async fn voeux_du_detail(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
    s: &Session,
    je_gere: bool,
    noms: &[(Uuid, String)],
    dans_les_delais: bool,
) -> Result<VoeuxSession, EntDbError> {
    if !s.par_voeux {
        return Ok(VoeuxSession::default());
    }
    let repartie = s.repartie_le.is_some();
    let mut v = VoeuxSession {
        par_voeux: true,
        repartie,
        je_peux_deposer: !je_gere
            && !repartie
            && s.statut == "ouverte"
            && dans_les_delais
            && !noms.is_empty(),
        mes_voeux: vec![],
        nb_eleves: 0,
        desaccords: vec![],
    };
    if je_gere {
        let (nb,): (i64,) = sqlx::query_as(
            "SELECT count(DISTINCT eleve_id) FROM ent_agenda_session_voeu
              WHERE etablissement_id = $1 AND session_id = $2",
        )
        .bind(etab)
        .bind(s.id)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        v.nb_eleves = nb;
        v.desaccords = desaccords(conn, etab, s.id).await?;
        return Ok(v);
    }
    let eleves: Vec<Uuid> = noms.iter().map(|n| n.0).collect();
    let lignes: Vec<(Uuid, Uuid, i16)> = sqlx::query_as(
        "SELECT eleve_id, creneau_id, accompagnants FROM ent_agenda_session_voeu
          WHERE etablissement_id = $1 AND session_id = $2 AND depose_par_user_id = $3 AND eleve_id = ANY($4)
          ORDER BY eleve_id, rang",
    )
    .bind(etab)
    .bind(s.id)
    .bind(user)
    .bind(&eleves)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    for (eleve_id, creneau, accompagnants) in lignes {
        match v.mes_voeux.last_mut() {
            Some(m) if m.eleve_id == eleve_id => m.creneaux.push(creneau),
            _ => v.mes_voeux.push(VoeuxEleve {
                eleve_id,
                creneaux: vec![creneau],
                accompagnants,
            }),
        }
    }
    Ok(v)
}

/// Élèves pour qui des déposants encore en droit ont classé différemment, la version la plus récente d'abord.
async fn desaccords(
    conn: &mut PgConnection,
    etab: Uuid,
    session: Uuid,
) -> Result<Vec<DesaccordVoeux>, EntDbError> {
    type Ligne = (Uuid, String, Uuid, String, String, Uuid, DateTime<Utc>);
    let lignes: Vec<Ligne> = sqlx::query_as(
        "SELECT v.eleve_id, btrim(e.nom || ' ' || e.prenom), v.depose_par_user_id,
                COALESCE(u.display_name, 'Compte supprimé'), v.origine, v.creneau_id, v.cree_le
           FROM ent_agenda_session_voeu v
           JOIN ent_eleve e ON e.etablissement_id = v.etablissement_id AND e.id = v.eleve_id
           LEFT JOIN ent_user u ON u.id = v.depose_par_user_id
          WHERE v.etablissement_id = $1 AND v.session_id = $2
          ORDER BY e.nom, e.prenom, v.eleve_id, v.depose_par_user_id, v.rang",
    )
    .bind(etab)
    .bind(session)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut eleves: Vec<(DesaccordVoeux, Vec<(Uuid, String)>)> = Vec::new();
    for (eleve_id, eleve, par, auteur, origine, creneau, le) in lignes {
        if eleves.last().is_none_or(|e| e.0.eleve_id != eleve_id) {
            eleves.push((
                DesaccordVoeux {
                    eleve_id,
                    eleve,
                    versions: vec![],
                },
                vec![],
            ));
        }
        let Some((d, deposants)) = eleves.last_mut() else {
            continue;
        };
        if deposants.last().is_none_or(|x| x.0 != par) {
            deposants.push((par, origine));
            d.versions.push(VersionVoeux {
                auteur,
                depose_le: le,
                creneaux: vec![],
            });
        }
        if let Some(version) = d.versions.last_mut() {
            version.creneaux.push(creneau);
        }
    }
    let mut droits: BTreeMap<Uuid, BTreeSet<Uuid>> = BTreeMap::new();
    let mut sortie = Vec::new();
    for (mut d, deposants) in eleves {
        if d.versions
            .iter()
            .all(|x| x.creneaux == d.versions[0].creneaux)
        {
            continue;
        }
        let mut valables = Vec::new();
        for (version, (par, origine)) in d.versions.into_iter().zip(deposants) {
            if let std::collections::btree_map::Entry::Vacant(v) = droits.entry(par) {
                let role = if origine == "famille" {
                    "parent"
                } else {
                    "eleve"
                };
                v.insert(mes_eleves(conn, etab, par, role, true).await?);
            }
            if droits.get(&par).is_some_and(|e| e.contains(&d.eleve_id)) {
                valables.push(version);
            }
        }
        if valables.iter().any(|x| x.creneaux != valables[0].creneaux) {
            valables.sort_by_key(|x| std::cmp::Reverse(x.depose_le));
            d.versions = valables;
            sortie.push(d);
        }
    }
    Ok(sortie)
}

/// Vœux retenus d'un élève.
struct Retenu {
    par: Uuid,
    origine: String,
    le: DateTime<Utc>,
    accompagnants: i16,
    choix: Vec<Uuid>,
}

impl PgEnt {
    async fn tenue_en_transaction(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(TenantTx<'_>, Session), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = self
            .session_tenue(&mut tx, etab, user, role, id, true)
            .await?;
        Ok((tx, s))
    }

    pub async fn session_lien_etat(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<EtatLienSession, EntDbError> {
        let (mut tx, _) = self.tenue_en_transaction(etab, user, role, id).await?;
        let l: Option<(DateTime<Utc>,)> = sqlx::query_as(
            "SELECT expire_le FROM ent_agenda_session_lien
              WHERE etablissement_id = $1 AND session_id = $2 AND revoque_le IS NULL AND expire_le > now()",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        Ok(EtatLienSession {
            expire_le: l.map(|l| l.0),
        })
    }

    /// Active le lien public (ou le remplace : l'ancienne adresse cesse de répondre).
    pub async fn session_lien_activer(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        a: ActivationLien,
    ) -> Result<LienSessionCree, EntDbError> {
        if !(1..=180).contains(&a.jours) {
            return Err(invalide("durée du lien : 1 à 180 jours"));
        }
        let (mut tx, s) = self.tenue_en_transaction(etab, user, role, id).await?;
        if s.statut == "annulee" {
            return Err(conflit("la session est annulée"));
        }
        revoquer(&mut tx, etab, id).await?;
        let secret = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
        let (expire_le,): (DateTime<Utc>,) = sqlx::query_as(
            "INSERT INTO ent_agenda_session_lien
                (id, etablissement_id, session_id, jeton_hash, cree_par_user_id, expire_le)
             VALUES ($1,$2,$3,$4,$5, now() + make_interval(days => $6::int)) RETURNING expire_le",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(empreinte(&secret))
        .bind(user)
        .bind(a.jours)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let detail = format!("{} jours", a.jours);
        journaliser(
            &mut tx,
            etab,
            "session",
            id,
            "lien_public_active",
            Some(user),
            None,
            Some(detail),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        // Le jeton suit le « # » : il n'est envoyé à aucun serveur avec l'adresse de la page.
        Ok(LienSessionCree {
            chemin: format!("/web/seance-publique#{}-{secret}", etab.simple()),
            expire_le,
        })
    }

    pub async fn session_lien_revoquer(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<EtatLienSession, EntDbError> {
        let (mut tx, _) = self.tenue_en_transaction(etab, user, role, id).await?;
        if revoquer(&mut tx, etab, id).await? > 0 {
            journaliser(
                &mut tx,
                etab,
                "session",
                id,
                "lien_public_revoque",
                Some(user),
                None,
                None,
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(EtatLienSession::default())
    }

    /// Page publique. Tout refus (jeton inconnu, révoqué, expiré, séance non publiée, autre adresse) est
    /// le même « introuvable ».
    pub async fn session_publique(
        &self,
        hote: Option<Uuid>,
        jeton: &str,
    ) -> Result<SeancePublique, EntDbError> {
        let (etab, secret) = decouper_jeton(jeton).ok_or_else(introuvable)?;
        if hote.is_some_and(|h| h != etab) {
            return Err(introuvable());
        }
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let trouve: Option<(Uuid,)> = sqlx::query_as(
            "SELECT session_id FROM ent_agenda_session_lien
              WHERE etablissement_id = $1 AND jeton_hash = $2 AND revoque_le IS NULL AND expire_le > now()",
        )
        .bind(etab)
        .bind(empreinte(secret))
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((id,)) = trouve else {
            return Err(introuvable());
        };
        let s = charger_session(&mut tx, etab, id, false).await?;
        if s.statut != "ouverte" && s.statut != "close" {
            return Err(introuvable());
        }
        let creneaux: Vec<(NaiveDate, NaiveTime, NaiveTime, i64)> = sqlx::query_as(
            "SELECT c.jour, c.heure_debut, c.heure_fin,
                    GREATEST(c.capacite - COALESCE((SELECT sum(1 + i.accompagnants)
                        FROM ent_agenda_session_inscription i
                       WHERE i.etablissement_id = $1 AND i.creneau_id = c.id AND i.statut = 'inscrit'), 0), 0)::bigint
               FROM ent_agenda_session_creneau c
              WHERE c.etablissement_id = $1 AND c.session_id = $2 AND c.annule_le IS NULL AND c.jour >= $3
              ORDER BY c.jour, c.heure_debut, c.id",
        )
        .bind(etab)
        .bind(id)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(SeancePublique {
            titre: s.titre,
            description: s.description,
            creneaux: creneaux
                .into_iter()
                .map(
                    |(jour, heure_debut, heure_fin, places_restantes)| CreneauPublic {
                        jour,
                        heure_debut,
                        heure_fin,
                        places_restantes,
                    },
                )
                .collect(),
        })
    }

    /// Choisit, avant toute ouverture, entre inscription directe et répartition par vœux.
    pub async fn session_voeux_regler(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        r: ReglageVoeux,
    ) -> Result<SessionDetail, EntDbError> {
        let (mut tx, s) = self.tenue_en_transaction(etab, user, role, id).await?;
        if s.statut != "brouillon" {
            return Err(conflit(
                "le mode d'inscription se choisit avant l'ouverture",
            ));
        }
        sqlx::query(
            "UPDATE ent_agenda_session SET par_voeux = $3 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(r.par_voeux)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.session_lire(etab, user, role, id).await
    }

    /// Une famille ou un élève classe des créneaux ; la liste remplace la précédente.
    pub async fn session_voeux_deposer(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        v: SaisieVoeux,
    ) -> Result<SessionDetail, EntDbError> {
        if !est_famille(role) {
            return Err(EntDbError::Forbidden);
        }
        let distincts: BTreeSet<Uuid> = v.creneaux.iter().copied().collect();
        if v.creneaux.len() > 10 || distincts.len() != v.creneaux.len() {
            return Err(invalide("chaque créneau une seule fois, 10 au plus"));
        }
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = charger_session(&mut tx, etab, id, true).await?;
        if s.statut == "brouillon"
            || !public_admet(&s.qui, role)
            || !mes_eleves(&mut tx, etab, user, role, true)
                .await?
                .contains(&v.eleve_id)
            || !eleves_du_public(&mut tx, etab, id, jour)
                .await?
                .contains(&v.eleve_id)
        {
            return Err(introuvable());
        }
        if !s.par_voeux || s.repartie_le.is_some() {
            return Err(conflit("cette séance ne prend pas de vœux"));
        }
        if s.statut != "ouverte" || s.limite_le.is_some_and(|l| jour > l) {
            return Err(conflit("les inscriptions sont closes"));
        }
        if !(0..=s.accompagnants_max).contains(&v.accompagnants) {
            return Err(invalide("trop d'accompagnants pour cette session"));
        }
        let tz = tz_sql("$1");
        let (valides,): (i64,) = sqlx::query_as(&format!(
            "SELECT count(*) FROM ent_agenda_session_creneau
              WHERE etablissement_id = $1 AND session_id = $2 AND id = ANY($3) AND annule_le IS NULL
                AND ((jour + heure_debut) AT TIME ZONE {tz}) > now()"
        ))
        .bind(etab)
        .bind(id)
        .bind(&v.creneaux)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if valides != v.creneaux.len() as i64 {
            return Err(invalide("créneau indisponible"));
        }
        let avant: Vec<(Uuid, DateTime<Utc>)> = sqlx::query_as(
            "SELECT creneau_id, cree_le FROM ent_agenda_session_voeu
              WHERE etablissement_id = $1 AND session_id = $2 AND eleve_id = $3 AND depose_par_user_id = $4
              ORDER BY rang",
        )
        .bind(etab)
        .bind(id)
        .bind(v.eleve_id)
        .bind(user)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "DELETE FROM ent_agenda_session_voeu
              WHERE etablissement_id = $1 AND session_id = $2 AND eleve_id = $3 AND depose_par_user_id = $4",
        )
        .bind(etab)
        .bind(id)
        .bind(v.eleve_id)
        .bind(user)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for (rang, creneau) in (1_i16..).zip(&v.creneaux) {
            sqlx::query(
                "INSERT INTO ent_agenda_session_voeu (id, etablissement_id, session_id, creneau_id, eleve_id,
                        depose_par_user_id, origine, rang, accompagnants)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(creneau)
            .bind(v.eleve_id)
            .bind(user)
            .bind(if role == "parent" { "famille" } else { "eleve" })
            .bind(rang)
            .bind(v.accompagnants)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        if !v.creneaux.is_empty() {
            // Les vœux d'un autre responsable, différents, cessent de compter : il en est prévenu, s'il a toujours
            // l'autorité parentale. Un nouveau dépôt identique suffit à reprendre la main ; celui qui était déjà
            // écarté n'est pas prévenu à chaque modification.
            let autres: Vec<(Uuid, Uuid, DateTime<Utc>)> = sqlx::query_as(
                "SELECT depose_par_user_id, creneau_id, cree_le FROM ent_agenda_session_voeu
                  WHERE etablissement_id = $1 AND session_id = $2 AND eleve_id = $3
                    AND depose_par_user_id <> $4 AND origine = 'famille'
                  ORDER BY depose_par_user_id, rang",
            )
            .bind(etab)
            .bind(id)
            .bind(v.eleve_id)
            .bind(user)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let mut listes: BTreeMap<Uuid, (Vec<Uuid>, DateTime<Utc>)> = BTreeMap::new();
            for (par, creneau, le) in autres {
                listes
                    .entry(par)
                    .or_insert_with(|| (vec![], le))
                    .0
                    .push(creneau);
            }
            let mut destinataires = Vec::new();
            for (par, (liste, le)) in listes {
                let deja_ecarte = avant.first().is_some_and(|a| a.1 >= le)
                    && !avant.iter().map(|a| a.0).eq(liste.iter().copied());
                if liste != v.creneaux
                    && !deja_ecarte
                    && mes_eleves(&mut tx, etab, par, "parent", true)
                        .await?
                        .contains(&v.eleve_id)
                {
                    destinataires.push((par, Some(v.eleve_id)));
                }
            }
            let corps = format!(
                "Des vœux différents des vôtres ont été déposés pour « {} » : les plus récents seront pris en \
                 compte. Ouvrez « Inscriptions aux séances » pour modifier les vôtres.",
                s.titre
            );
            prevenir(
                &mut tx,
                etab,
                user,
                id,
                "session_inscription",
                "Vœux remplacés",
                &corps,
                &destinataires,
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        self.session_lire(etab, user, role, id).await
    }

    /// Répartition des places, inscriptions closes. Sans `confirmer`, rien n'est écrit.
    pub async fn session_repartir(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        d: DemandeRepartition,
    ) -> Result<ApercuRepartition, EntDbError> {
        let jour = self.aujourdhui_etablissement(etab).await?;
        let (mut tx, s) = self.tenue_en_transaction(etab, user, role, id).await?;
        if !s.par_voeux {
            return Err(conflit("cette séance ne prend pas de vœux"));
        }
        if s.repartie_le.is_some() {
            return Err(conflit("la répartition est déjà faite"));
        }
        if s.statut != "close" {
            return Err(conflit("fermez les inscriptions avant de répartir"));
        }
        // Créneaux verrouillés (après la séance, même ordre qu'à l'inscription).
        let tz = tz_sql("$1");
        let creneaux: Vec<(Uuid, i32)> = sqlx::query_as(&format!(
            "SELECT id, capacite FROM ent_agenda_session_creneau
              WHERE etablissement_id = $1 AND session_id = $2 AND annule_le IS NULL
                AND ((jour + heure_debut) AT TIME ZONE {tz}) > now()
              ORDER BY id FOR UPDATE"
        ))
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let inscrits: Vec<(Uuid, Uuid, String, i16)> = sqlx::query_as(
            "SELECT eleve_id, creneau_id, statut, accompagnants FROM ent_agenda_session_inscription
              WHERE etablissement_id = $1 AND session_id = $2 AND statut <> 'annule'",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut libres: BTreeMap<Uuid, i64> =
            creneaux.iter().map(|(c, n)| (*c, i64::from(*n))).collect();
        for (_, creneau, statut, accompagnants) in &inscrits {
            if statut == "inscrit" {
                if let Some(l) = libres.get_mut(creneau) {
                    *l -= 1 + i64::from(*accompagnants);
                }
            }
        }
        let lignes: Vec<(Uuid, Uuid, String, Uuid, i16, DateTime<Utc>)> = sqlx::query_as(
            "SELECT eleve_id, depose_par_user_id, origine, creneau_id, accompagnants, cree_le
               FROM ent_agenda_session_voeu WHERE etablissement_id = $1 AND session_id = $2
              ORDER BY eleve_id, depose_par_user_id, rang",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut listes: BTreeMap<(Uuid, Uuid), Retenu> = BTreeMap::new();
        for (eleve, par, origine, creneau, accompagnants, le) in lignes {
            listes
                .entry((eleve, par))
                .or_insert_with(|| Retenu {
                    par,
                    origine,
                    le,
                    accompagnants,
                    choix: vec![],
                })
                .choix
                .push(creneau);
        }
        let public = eleves_du_public(&mut tx, etab, id, jour).await?;
        let deja: BTreeSet<Uuid> = inscrits.iter().map(|i| i.0).collect();
        let mut droits: BTreeMap<Uuid, BTreeSet<Uuid>> = BTreeMap::new();
        let mut retenus: BTreeMap<Uuid, Retenu> = BTreeMap::new();
        let mut divergents = BTreeSet::new();
        // Tout déposant est prévenu, même quand les vœux d'un autre responsable ont compté à la place des siens.
        let mut destinataires: Vec<(Uuid, Option<Uuid>)> = Vec::new();
        for ((eleve, par), liste) in listes {
            if !public.contains(&eleve) {
                continue;
            }
            // Le déposant doit toujours pouvoir agir pour l'élève (lien restreint ou rompu depuis : écarté).
            if let std::collections::btree_map::Entry::Vacant(v) = droits.entry(par) {
                let role_depot = if liste.origine == "famille" {
                    "parent"
                } else {
                    "eleve"
                };
                v.insert(mes_eleves(&mut tx, etab, par, role_depot, true).await?);
            }
            if !droits.get(&par).is_some_and(|e| e.contains(&eleve)) {
                continue;
            }
            destinataires.push((par, (liste.origine == "famille").then_some(eleve)));
            if deja.contains(&eleve) {
                continue;
            }
            match retenus.get(&eleve) {
                Some(autre) => {
                    if autre.choix != liste.choix {
                        divergents.insert(eleve);
                    }
                    if liste.le > autre.le {
                        retenus.insert(eleve, liste);
                    }
                }
                None => {
                    retenus.insert(eleve, liste);
                }
            }
        }
        let demandes: Vec<Demande> = retenus
            .iter()
            .map(|(eleve, r)| Demande {
                eleve: *eleve,
                places: 1 + i64::from(r.accompagnants),
                choix: r.choix.clone(),
            })
            .collect();
        let resultat = repartir(id, &libres, &demandes);
        let nombre = destinataires
            .iter()
            .map(|d| d.0)
            .collect::<BTreeSet<_>>()
            .len();
        let mut apercu = ApercuRepartition {
            empreinte: resultat.empreinte(),
            nb_places: resultat.affectations.len(),
            nb_premier_choix: resultat.affectations.iter().filter(|a| a.rang == 1).count(),
            nb_sans_place: resultat.sans_place.len(),
            nb_divergents: divergents.len(),
            nb_destinataires: nombre,
            envoye: false,
        };
        if !d.confirmer {
            return Ok(apercu);
        }
        if d.empreinte.as_deref() != Some(apercu.empreinte.as_str()) {
            return Err(conflit(
                "les vœux ou les places ont changé : relisez l'aperçu",
            ));
        }
        for a in &resultat.affectations {
            let Some(r) = retenus.get(&a.eleve) else {
                continue;
            };
            sqlx::query(
                "INSERT INTO ent_agenda_session_inscription
                    (id, etablissement_id, session_id, creneau_id, eleve_id, inscrit_par_user_id, origine,
                     statut, accompagnants)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,'inscrit',$8)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(a.creneau)
            .bind(a.eleve)
            .bind(r.par)
            .bind(&r.origine)
            .bind(r.accompagnants)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        sqlx::query("UPDATE ent_agenda_session SET repartie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let bilan = format!(
            "{} placés, {} sans place",
            apercu.nb_places, apercu.nb_sans_place
        );
        journaliser(
            &mut tx,
            etab,
            "session",
            id,
            "repartition",
            Some(user),
            None,
            Some(bilan),
        )
        .await?;
        let corps = format!(
            "Les places de « {} » sont réparties. Ouvrez « Inscriptions aux séances » pour voir le résultat.",
            s.titre
        );
        prevenir(
            &mut tx,
            etab,
            user,
            id,
            "session_inscription",
            "Répartition des places",
            &corps,
            &destinataires,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        apercu.envoye = true;
        Ok(apercu)
    }

    /// Inscrits, liste d'attente et, une fois la répartition faite, élèves restés sans place malgré leurs vœux.
    /// Pour l'organisateur ; export de travail, journalisé sans contenu.
    pub async fn session_inscrits_csv(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<String, EntDbError> {
        let (mut tx, s) = self.tenue_en_transaction(etab, user, role, id).await?;
        let lignes: Vec<(
            NaiveDate,
            NaiveTime,
            NaiveTime,
            Option<String>,
            String,
            String,
            String,
            i16,
            Option<String>,
        )> = sqlx::query_as(
            "SELECT c.jour, c.heure_debut, c.heure_fin, c.lieu, e.nom, e.prenom, i.statut,
                        i.accompagnants, i.presence
                   FROM ent_agenda_session_inscription i
                   JOIN ent_agenda_session_creneau c
                     ON c.etablissement_id = i.etablissement_id AND c.id = i.creneau_id
                   JOIN ent_eleve e ON e.etablissement_id = i.etablissement_id AND e.id = i.eleve_id
                  WHERE i.etablissement_id = $1 AND i.session_id = $2 AND i.statut <> 'annule'
                  ORDER BY c.jour, c.heure_debut, c.id, i.statut DESC, e.nom, e.prenom",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut csv = String::from(
            "\u{feff}Jour;Début;Fin;Lieu;Nom;Prénom;Statut;Accompagnants;Présence\r\n",
        );
        for (jour, debut, fin, lieu, nom, prenom, statut, accompagnants, presence) in &lignes {
            let cellules = [
                jour.format("%d/%m/%Y").to_string(),
                debut.format("%H:%M").to_string(),
                fin.format("%H:%M").to_string(),
                lieu.clone().unwrap_or_default(),
                nom.clone(),
                prenom.clone(),
                if statut == "attente" {
                    "liste d'attente".into()
                } else {
                    "inscrit".into()
                },
                accompagnants.to_string(),
                match presence.as_deref() {
                    Some("present") => "présent".into(),
                    Some("absent") => "absent".into(),
                    _ => String::new(),
                },
            ];
            csv += &cellules
                .iter()
                .map(|c| cellule_csv(c))
                .collect::<Vec<_>>()
                .join(";");
            csv += "\r\n";
        }
        let mut sans_place: Vec<(String, String, i16)> = Vec::new();
        if s.repartie_le.is_some() {
            sans_place = sqlx::query_as(
                "SELECT e.nom, e.prenom, max(v.accompagnants)
                   FROM ent_agenda_session_voeu v
                   JOIN ent_eleve e ON e.etablissement_id = v.etablissement_id AND e.id = v.eleve_id
                  WHERE v.etablissement_id = $1 AND v.session_id = $2
                    AND NOT EXISTS (SELECT 1 FROM ent_agenda_session_inscription i
                         WHERE i.etablissement_id = $1 AND i.session_id = $2 AND i.eleve_id = v.eleve_id
                           AND i.statut <> 'annule')
                  GROUP BY e.id, e.nom, e.prenom ORDER BY e.nom, e.prenom, e.id",
            )
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        }
        for (nom, prenom, accompagnants) in &sans_place {
            csv += &format!(
                ";;;;{};{};sans place;{accompagnants};\r\n",
                cellule_csv(nom),
                cellule_csv(prenom)
            );
        }
        let detail = format!("{} lignes", lignes.len() + sans_place.len());
        journaliser(
            &mut tx,
            etab,
            "session",
            id,
            "export_inscrits",
            Some(user),
            None,
            Some(detail),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(csv)
    }
}

/// Révoque le lien actif (ou expiré non révoqué) de la séance.
async fn revoquer(conn: &mut PgConnection, etab: Uuid, session: Uuid) -> Result<u64, EntDbError> {
    Ok(sqlx::query(
        "UPDATE ent_agenda_session_lien SET revoque_le = now()
          WHERE etablissement_id = $1 AND session_id = $2 AND revoque_le IS NULL",
    )
    .bind(etab)
    .bind(session)
    .execute(&mut *conn)
    .await
    .map_err(db)?
    .rows_affected())
}
