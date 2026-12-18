//! Socle 7 (documents), lot D10 : **le registre du courrier** — courriers arrivés et départs, numérotation sans trou,
//! affectation et suite, recommandés et avis de réception (`docs/socles/07_DOCUMENTS.md` §8.11, §14.10, DCT-115 à
//! DCT-120, cas D62 et D70).
//!
//! Règles du lot, toutes appliquées ici et gardées par la migration 3708 :
//! * **numéro d'ordre** par établissement, sens et année civile (« A-2026-0001 », « D-2026-0001 »), jamais réutilisé ;
//! * **un courrier ne se supprime ni ne se réécrit** : seules l'affectation (tant qu'il est « à traiter »), la suite
//!   (à traiter → traité → classé), la jonction du scan et celle de l'avis de réception évoluent ; chaque geste laisse
//!   une ligne au suivi (ajout seul) ;
//! * **sensibilité** C1 à C3 (D62) : un courrier C3 (plainte, signalement…) n'est affecté qu'à une personne qui lit les
//!   documents restreints (la direction) ; il n'apparaît dans le registre qu'à elle et à la personne affectée ; un
//!   courrier ne peut jamais être moins sensible que le document qu'il rattache (et un document C4 n'est pas rattaché) ;
//! * **le registre ne porte jamais le contenu** : correspondant et objet en quelques mots ; le scan est un document ;
//! * un départ est « classé » dès son enregistrement ; un recommandé porte son numéro et, plus tard, l'avis de
//!   réception numérisé (DCT-118) ;
//! * les événements ne portent ni correspondant ni objet : sens, sensibilité, codes.
//!
//! Chaque fonction `*_for_actor` reçoit l'instant : aucun test ne dépend de l'heure réelle.

use chrono::{DateTime, Datelike, NaiveDate, Utc};
use ent_auth::{Action, Role};
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::documents_coffre::jour_etab;
use crate::documents_repo::{publier, texte};
pub use crate::ref_commun::Acteur;
use crate::ref_commun::{conflit, db, introuvable, invalide};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
pub use ent_types::documents_courrier::{
    CourrierDto, FiltreCourrier, ModeEnvoi, SaisieArrivee, SaisieDepart, SuiteCourrier,
};

pub const EVT_COURRIER_ENREGISTRE: &str = "documents.courrier_enregistre";
pub const EVT_COURRIER_AFFECTE: &str = "documents.courrier_affecte";
pub const EVT_COURRIER_SUITE: &str = "documents.courrier_suite";

/// Nombre de lignes rendues au plus par une recherche du registre.
pub const COURRIER_LIGNES_MAX: i64 = 200;
/// Délai (jours) après lequel un courrier arrivé encore « à traiter » est signalé (DCT-116).
pub const COURRIER_RAPPEL_JOURS: i64 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SensCourrier {
    Arrivee,
    Depart,
}

impl SensCourrier {
    pub fn code(self) -> &'static str {
        match self {
            Self::Arrivee => "arrivee",
            Self::Depart => "depart",
        }
    }
}

fn rang_sensibilite(s: &str) -> Option<u8> {
    match s {
        "C1" => Some(1),
        "C2" => Some(2),
        "C3" => Some(3),
        _ => None,
    }
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct CourrierLu {
    pub id: Uuid,
    pub sens: String,
    pub numero: String,
    pub date_courrier: NaiveDate,
    pub correspondant: String,
    pub objet: String,
    pub sensibilite: String,
    pub document_id: Option<Uuid>,
    pub affecte_a_user_id: Option<Uuid>,
    pub service: Option<String>,
    pub suite: String,
    pub traite_le: Option<DateTime<Utc>>,
    pub envoi_mode: Option<String>,
    pub recommande_numero: Option<String>,
    pub ar_document_id: Option<Uuid>,
    pub ar_recu_le: Option<NaiveDate>,
}

impl From<CourrierLu> for CourrierDto {
    fn from(l: CourrierLu) -> Self {
        CourrierDto {
            id: l.id,
            sens: l.sens,
            numero: l.numero,
            date_courrier: l.date_courrier,
            correspondant: l.correspondant,
            objet: l.objet,
            sensibilite: l.sensibilite,
            document_id: l.document_id,
            affecte_a_user_id: l.affecte_a_user_id,
            service: l.service,
            suite: l.suite,
            traite_le: l.traite_le,
            envoi_mode: l.envoi_mode,
            recommande_numero: l.recommande_numero,
            ar_document_id: l.ar_document_id,
            ar_recu_le: l.ar_recu_le,
        }
    }
}

const COLONNES: &str = "id, sens, numero, date_courrier, correspondant, objet, sensibilite, document_id, \
    affecte_a_user_id, service, suite, traite_le, envoi_mode, recommande_numero, ar_document_id, ar_recu_le";

fn service_opt(v: &Option<String>) -> Result<Option<String>, EntDbError> {
    match v.as_deref().map(str::trim) {
        None | Some("") => Ok(None),
        Some(t) => texte(t, 1, 80).map(Some),
    }
}

/// Le document rattaché existe dans l'établissement, n'est pas C4 et n'est pas plus sensible que le courrier.
async fn controler_document(
    conn: &mut PgConnection,
    etab: Uuid,
    doc: Uuid,
    sensibilite: &str,
) -> Result<(), EntDbError> {
    let d: Option<(String, String)> = sqlx::query_as(
        "SELECT sensibilite, etat FROM ent_doc_document WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(doc)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let (s, etat) = d.ok_or_else(introuvable)?;
    if etat == "annule" || s == "C4" {
        return Err(conflit());
    }
    match (rang_sensibilite(&s), rang_sensibilite(sensibilite)) {
        (Some(ds), Some(cs)) if ds <= cs => Ok(()),
        (None, Some(_)) if s == "C0" => Ok(()),
        _ => Err(conflit()),
    }
}

async fn numeroter(
    conn: &mut PgConnection,
    etab: Uuid,
    sens: SensCourrier,
    annee: i32,
) -> Result<(i32, String), EntDbError> {
    let (rang,): (i32,) = sqlx::query_as(
        "INSERT INTO ent_doc_courrier_compteur (etablissement_id, sens, annee, dernier) VALUES ($1,$2,$3,1)
         ON CONFLICT (etablissement_id, sens, annee) DO UPDATE SET dernier = ent_doc_courrier_compteur.dernier + 1
         RETURNING dernier",
    )
    .bind(etab)
    .bind(sens.code())
    .bind(annee)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let lettre = if sens == SensCourrier::Arrivee {
        'A'
    } else {
        'D'
    };
    Ok((rang, format!("{lettre}-{annee}-{rang:04}")))
}

async fn suivre(
    conn: &mut PgConnection,
    a: &Acteur<'_>,
    courrier: Uuid,
    action: &str,
    cible: Option<Uuid>,
    service: Option<&str>,
    le: DateTime<Utc>,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_doc_courrier_suivi (id, etablissement_id, courrier_id, action, acteur_user_id, cible_user_id, service, le)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
    )
    .bind(Uuid::new_v4())
    .bind(a.etablissement_id)
    .bind(courrier)
    .bind(action)
    .bind(a.user_id)
    .bind(cible)
    .bind(service)
    .bind(le)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

impl PgEnt {
    async fn voit_courriers_c3(&self, a: &Acteur<'_>) -> Result<bool, EntDbError> {
        self.a_action_etablissement(
            a.etablissement_id,
            a.user_id,
            a.role,
            Action::DocumentsRestreintsLire,
        )
        .await
    }

    /// La personne visée est du personnel de l'établissement ; pour un courrier C3, elle lit les documents restreints.
    async fn controler_affecte(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        user: Uuid,
        sensibilite: &str,
    ) -> Result<(), EntDbError> {
        let r: Option<(String,)> = sqlx::query_as(
            "SELECT role FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2
                AND role NOT IN ('parent', 'eleve') LIMIT 1",
        )
        .bind(etab)
        .bind(user)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        let Some((role,)) = r else {
            return Err(invalide());
        };
        if Role::parse(&role).is_none_or(|x| !x.is_staff()) {
            return Err(invalide());
        }
        if sensibilite == "C3"
            && !self
                .a_action_etablissement(etab, user, &role, Action::DocumentsRestreintsLire)
                .await?
        {
            return Err(conflit());
        }
        Ok(())
    }

    /// **Enregistrer un courrier arrivé** (DCT-115) : `documents.courrier.gerer`. Un courrier C3 exige une affectation
    /// à une personne qui lit les documents restreints (D62).
    pub async fn enregistrer_courrier_arrive_for_actor(
        &self,
        a: &Acteur<'_>,
        b: &SaisieArrivee,
        maintenant: DateTime<Utc>,
    ) -> Result<CourrierLu, EntDbError> {
        self.exiger_action_documents(a, Action::DocumentsCourrierGerer)
            .await?;
        let correspondant = texte(&b.correspondant, 1, 200)?;
        let objet = texte(&b.objet, 1, 300)?;
        let service = service_opt(&b.service)?;
        if rang_sensibilite(&b.sensibilite).is_none() {
            return Err(invalide());
        }
        if b.sensibilite == "C3" && b.affecte_a.is_none() {
            return Err(invalide());
        }
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let jour = jour_etab(&mut tx, a.etablissement_id).await?;
        let date = b.date.unwrap_or(jour);
        if date > jour {
            return Err(invalide());
        }
        if let Some(d) = b.document_id {
            controler_document(&mut tx, a.etablissement_id, d, &b.sensibilite).await?;
        }
        if let Some(u) = b.affecte_a {
            self.controler_affecte(&mut tx, a.etablissement_id, u, &b.sensibilite)
                .await?;
        }
        let (rang, numero) = numeroter(
            &mut tx,
            a.etablissement_id,
            SensCourrier::Arrivee,
            jour.year(),
        )
        .await?;
        let id = Uuid::new_v4();
        let l: CourrierLu = sqlx::query_as(&format!(
            "INSERT INTO ent_doc_courrier (id, etablissement_id, sens, annee, rang, numero, date_courrier, correspondant,
                objet, sensibilite, document_id, affecte_a_user_id, service, cree_par)
             VALUES ($1,$2,'arrivee',$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13) RETURNING {COLONNES}"
        ))
        .bind(id)
        .bind(a.etablissement_id)
        .bind(jour.year())
        .bind(rang)
        .bind(&numero)
        .bind(date)
        .bind(&correspondant)
        .bind(&objet)
        .bind(&b.sensibilite)
        .bind(b.document_id)
        .bind(b.affecte_a)
        .bind(&service)
        .bind(a.user_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        suivre(&mut tx, a, id, "enregistre", None, None, maintenant).await?;
        if b.affecte_a.is_some() || service.is_some() {
            suivre(
                &mut tx,
                a,
                id,
                "affecte",
                b.affecte_a,
                service.as_deref(),
                maintenant,
            )
            .await?;
        }
        let ev = publier(
            &mut tx,
            a,
            EVT_COURRIER_ENREGISTRE,
            id,
            None,
            json!({ "sens": "arrivee", "sensibilite": b.sensibilite, "affecte": b.affecte_a.is_some() || service.is_some() }),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.diffuser_apres_commit(&[ev]);
        Ok(l)
    }

    /// **Enregistrer un courrier parti** (DCT-117) et, pour un recommandé, son numéro (DCT-118).
    pub async fn enregistrer_courrier_parti_for_actor(
        &self,
        a: &Acteur<'_>,
        b: &SaisieDepart,
        maintenant: DateTime<Utc>,
    ) -> Result<CourrierLu, EntDbError> {
        self.exiger_action_documents(a, Action::DocumentsCourrierGerer)
            .await?;
        let correspondant = texte(&b.correspondant, 1, 200)?;
        let objet = texte(&b.objet, 1, 300)?;
        if rang_sensibilite(&b.sensibilite).is_none() {
            return Err(invalide());
        }
        let reco = match (b.mode, b.recommande_numero.as_deref().map(str::trim)) {
            (ModeEnvoi::RecommandeAr, Some(n))
                if (4..=40).contains(&n.chars().count())
                    && n.chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == ' ' || c == '-') =>
            {
                Some(n.to_string())
            }
            (ModeEnvoi::RecommandeAr, _) => return Err(invalide()),
            (_, None | Some("")) => None,
            _ => return Err(invalide()),
        };
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let jour = jour_etab(&mut tx, a.etablissement_id).await?;
        let date = b.date.unwrap_or(jour);
        if date > jour {
            return Err(invalide());
        }
        if let Some(d) = b.document_id {
            controler_document(&mut tx, a.etablissement_id, d, &b.sensibilite).await?;
        }
        let (rang, numero) = numeroter(
            &mut tx,
            a.etablissement_id,
            SensCourrier::Depart,
            jour.year(),
        )
        .await?;
        let id = Uuid::new_v4();
        let l: CourrierLu = sqlx::query_as(&format!(
            "INSERT INTO ent_doc_courrier (id, etablissement_id, sens, annee, rang, numero, date_courrier, correspondant,
                objet, sensibilite, document_id, suite, traite_le, envoi_mode, recommande_numero, cree_par)
             VALUES ($1,$2,'depart',$3,$4,$5,$6,$7,$8,$9,$10,'classe',$11,$12,$13,$14) RETURNING {COLONNES}"
        ))
        .bind(id)
        .bind(a.etablissement_id)
        .bind(jour.year())
        .bind(rang)
        .bind(&numero)
        .bind(date)
        .bind(&correspondant)
        .bind(&objet)
        .bind(&b.sensibilite)
        .bind(b.document_id)
        .bind(maintenant)
        .bind(b.mode.code())
        .bind(&reco)
        .bind(a.user_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        suivre(&mut tx, a, id, "enregistre", None, None, maintenant).await?;
        let ev = publier(
            &mut tx,
            a,
            EVT_COURRIER_ENREGISTRE,
            id,
            None,
            json!({ "sens": "depart", "sensibilite": b.sensibilite, "mode": b.mode.code() }),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.diffuser_apres_commit(&[ev]);
        Ok(l)
    }

    /// Charge un courrier en tenant compte de la visibilité : un C3 n'est vu que de la direction et de la personne
    /// affectée ; sinon « introuvable » (on ne révèle pas son existence).
    async fn courrier_visible(
        &self,
        conn: &mut PgConnection,
        a: &Acteur<'_>,
        id: Uuid,
        verrou: bool,
    ) -> Result<CourrierLu, EntDbError> {
        let l: CourrierLu = sqlx::query_as(&format!(
            "SELECT {COLONNES} FROM ent_doc_courrier WHERE etablissement_id = $1 AND id = $2{}",
            if verrou { " FOR UPDATE" } else { "" }
        ))
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if l.sensibilite == "C3"
            && l.affecte_a_user_id != Some(a.user_id)
            && !self.voit_courriers_c3(a).await?
        {
            return Err(introuvable());
        }
        Ok(l)
    }

    /// **Affecter** (ou réaffecter) un courrier arrivé à une personne et/ou un service (DCT-116) : tant qu'il est « à
    /// traiter ». Au moins l'un des deux.
    pub async fn affecter_courrier_for_actor(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        user: Option<Uuid>,
        service: Option<String>,
        maintenant: DateTime<Utc>,
    ) -> Result<CourrierLu, EntDbError> {
        self.exiger_action_documents(a, Action::DocumentsCourrierGerer)
            .await?;
        let service = service_opt(&service)?;
        if user.is_none() && service.is_none() {
            return Err(invalide());
        }
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let c = self.courrier_visible(&mut tx, a, id, true).await?;
        if c.sens != "arrivee" || c.suite != "a_traiter" {
            return Err(conflit());
        }
        if c.sensibilite == "C3" && user.is_none() {
            return Err(invalide());
        }
        if let Some(u) = user {
            self.controler_affecte(&mut tx, a.etablissement_id, u, &c.sensibilite)
                .await?;
        }
        let l: CourrierLu = sqlx::query_as(&format!(
            "UPDATE ent_doc_courrier SET affecte_a_user_id = $3, service = $4
              WHERE etablissement_id = $1 AND id = $2 RETURNING {COLONNES}"
        ))
        .bind(a.etablissement_id)
        .bind(id)
        .bind(user)
        .bind(&service)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        suivre(
            &mut tx,
            a,
            id,
            "affecte",
            user,
            service.as_deref(),
            maintenant,
        )
        .await?;
        let ev = publier(
            &mut tx,
            a,
            EVT_COURRIER_AFFECTE,
            id,
            None,
            json!({ "sensibilite": c.sensibilite, "personne": user.is_some(), "service": service.is_some() }),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.diffuser_apres_commit(&[ev]);
        Ok(l)
    }

    /// **Traiter ou classer** un courrier arrivé (DCT-116, DCT-120) : la personne affectée ou `documents.courrier.gerer`.
    /// À traiter → traité → classé, ou à traiter → classé ; jamais de retour.
    pub async fn changer_suite_courrier_for_actor(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        nouvelle: SuiteCourrier,
        maintenant: DateTime<Utc>,
    ) -> Result<CourrierLu, EntDbError> {
        let r = Role::parse(a.role).ok_or(EntDbError::Forbidden)?;
        if !r.is_staff() || nouvelle == SuiteCourrier::ATraiter {
            return Err(if r.is_staff() {
                invalide()
            } else {
                EntDbError::Forbidden
            });
        }
        let gere = self
            .a_action_etablissement(
                a.etablissement_id,
                a.user_id,
                a.role,
                Action::DocumentsCourrierGerer,
            )
            .await?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let c = self.courrier_visible(&mut tx, a, id, true).await?;
        if !gere && c.affecte_a_user_id != Some(a.user_id) {
            return Err(EntDbError::Forbidden);
        }
        let ok = c.sens == "arrivee"
            && matches!(
                (c.suite.as_str(), nouvelle),
                ("a_traiter", SuiteCourrier::Traite | SuiteCourrier::Classe)
                    | ("traite", SuiteCourrier::Classe)
            );
        if !ok {
            return Err(conflit());
        }
        let l: CourrierLu = sqlx::query_as(&format!(
            "UPDATE ent_doc_courrier SET suite = $3, traite_le = COALESCE(traite_le, $4)
              WHERE etablissement_id = $1 AND id = $2 RETURNING {COLONNES}"
        ))
        .bind(a.etablissement_id)
        .bind(id)
        .bind(nouvelle.code())
        .bind(maintenant)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        suivre(&mut tx, a, id, nouvelle.code(), None, None, maintenant).await?;
        let ev = publier(
            &mut tx,
            a,
            EVT_COURRIER_SUITE,
            id,
            None,
            json!({ "sensibilite": c.sensibilite, "suite": nouvelle.code() }),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.diffuser_apres_commit(&[ev]);
        Ok(l)
    }

    /// **Joindre le scan** d'un courrier enregistré sans pièce (une seule fois).
    pub async fn joindre_scan_courrier_for_actor(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        document_id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<CourrierLu, EntDbError> {
        self.exiger_action_documents(a, Action::DocumentsCourrierGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let c = self.courrier_visible(&mut tx, a, id, true).await?;
        if c.document_id.is_some() {
            return Err(conflit());
        }
        controler_document(&mut tx, a.etablissement_id, document_id, &c.sensibilite).await?;
        let l: CourrierLu = sqlx::query_as(&format!(
            "UPDATE ent_doc_courrier SET document_id = $3 WHERE etablissement_id = $1 AND id = $2 RETURNING {COLONNES}"
        ))
        .bind(a.etablissement_id)
        .bind(id)
        .bind(document_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        suivre(&mut tx, a, id, "scan_joint", None, None, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    /// **Joindre l'avis de réception** numérisé d'un recommandé (DCT-118), avec sa date de réception (jamais future).
    pub async fn joindre_ar_courrier_for_actor(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        document_id: Uuid,
        recu_le: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<CourrierLu, EntDbError> {
        self.exiger_action_documents(a, Action::DocumentsCourrierGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let jour = jour_etab(&mut tx, a.etablissement_id).await?;
        let c = self.courrier_visible(&mut tx, a, id, true).await?;
        if c.envoi_mode.as_deref() != Some("recommande_ar") || c.ar_document_id.is_some() {
            return Err(conflit());
        }
        if recu_le > jour || recu_le < c.date_courrier {
            return Err(invalide());
        }
        controler_document(&mut tx, a.etablissement_id, document_id, &c.sensibilite).await?;
        let l: CourrierLu = sqlx::query_as(&format!(
            "UPDATE ent_doc_courrier SET ar_document_id = $3, ar_recu_le = $4
              WHERE etablissement_id = $1 AND id = $2 RETURNING {COLONNES}"
        ))
        .bind(a.etablissement_id)
        .bind(id)
        .bind(document_id)
        .bind(recu_le)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        suivre(&mut tx, a, id, "ar_recu", None, None, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    /// **Rechercher dans le registre** (DCT-117, DCT-119) : `documents.courrier.gerer`, dans la sensibilité accordée
    /// (les C3 sont réservés à la direction et à la personne affectée). 200 lignes au plus, les plus récentes d'abord.
    pub async fn lister_courriers_for_actor(
        &self,
        a: &Acteur<'_>,
        f: &FiltreCourrier,
    ) -> Result<Vec<CourrierLu>, EntDbError> {
        self.exiger_action_documents(a, Action::DocumentsCourrierGerer)
            .await?;
        for v in [&f.sens, &f.suite].into_iter().flatten() {
            if !["arrivee", "depart", "a_traiter", "traite", "classe"].contains(&v.as_str()) {
                return Err(invalide());
            }
        }
        let recherche = match f.texte.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(t) if t.chars().count() <= 100 && !t.chars().any(char::is_control) => {
                Some(format!(
                    "%{}%",
                    t.replace('\\', "\\\\")
                        .replace('%', "\\%")
                        .replace('_', "\\_")
                ))
            }
            Some(_) => return Err(invalide()),
        };
        let c3 = self.voit_courriers_c3(a).await?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let l: Vec<CourrierLu> = sqlx::query_as(&format!(
            "SELECT {COLONNES} FROM ent_doc_courrier WHERE etablissement_id = $1
               AND ($2 OR sensibilite <> 'C3' OR affecte_a_user_id = $3)
               AND ($4::text IS NULL OR sens = $4) AND ($5::text IS NULL OR suite = $5)
               AND ($6::date IS NULL OR date_courrier >= $6) AND ($7::date IS NULL OR date_courrier <= $7)
               AND ($8::text IS NULL OR numero ILIKE $8 OR correspondant ILIKE $8 OR objet ILIKE $8)
             ORDER BY date_courrier DESC, annee DESC, rang DESC LIMIT {COURRIER_LIGNES_MAX}"
        ))
        .bind(a.etablissement_id)
        .bind(c3)
        .bind(a.user_id)
        .bind(&f.sens)
        .bind(&f.suite)
        .bind(f.du)
        .bind(f.au)
        .bind(&recherche)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    /// **Mon courrier** : les courriers arrivés affectés à la personne et encore « à traiter » ; tout le personnel.
    pub async fn mon_courrier_for_actor(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Vec<CourrierLu>, EntDbError> {
        if !Role::parse(a.role).is_some_and(Role::is_staff) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let l: Vec<CourrierLu> = sqlx::query_as(&format!(
            "SELECT {COLONNES} FROM ent_doc_courrier WHERE etablissement_id = $1 AND affecte_a_user_id = $2
               AND sens = 'arrivee' AND suite = 'a_traiter' ORDER BY date_courrier, rang LIMIT {COURRIER_LIGNES_MAX}"
        ))
        .bind(a.etablissement_id)
        .bind(a.user_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    /// **Rappel** (DCT-116) : courriers arrivés encore « à traiter » depuis plus de [`COURRIER_RAPPEL_JOURS`] jours.
    pub async fn courriers_en_retard_for_actor(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Vec<CourrierLu>, EntDbError> {
        self.exiger_action_documents(a, Action::DocumentsCourrierGerer)
            .await?;
        let c3 = self.voit_courriers_c3(a).await?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let jour = jour_etab(&mut tx, a.etablissement_id).await?;
        let limite = jour - chrono::Duration::days(COURRIER_RAPPEL_JOURS);
        let l: Vec<CourrierLu> = sqlx::query_as(&format!(
            "SELECT {COLONNES} FROM ent_doc_courrier WHERE etablissement_id = $1 AND sens = 'arrivee'
               AND suite = 'a_traiter' AND date_courrier < $2 AND ($3 OR sensibilite <> 'C3' OR affecte_a_user_id = $4)
             ORDER BY date_courrier, rang LIMIT {COURRIER_LIGNES_MAX}"
        ))
        .bind(a.etablissement_id)
        .bind(limite)
        .bind(c3)
        .bind(a.user_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }
}
