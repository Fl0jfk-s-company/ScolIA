//! Socle 23, lot B1 « conseils de classe : modèle et planification » (`docs/socles/23_BULLETINS.md` §7.1, §7.2, §17.1).
//!
//! * **R-B4** les mentions sont des données de l'établissement ; « avertissement » et « blâme » sont refusés (service
//!   *et* contrainte SQL) ;
//! * **R-B2** la machine d'états est en base (déclencheur `cns_conseil_garde`) ; ici, on ne fait que lui demander
//!   les gestes permis (planifier, reporter, annuler) ; un conseil `tenu` est verrouillé ;
//! * **§7.2** un conseil par (classe, période) ; refus avant l'arrêt de la classe ; avertissements d'horaire (parents
//!   délégués) et de participant déjà convoqué ailleurs ; refus d'une salle déjà prise ;
//! * **CB-01** la présidence se délègue, même le jour du conseil ; la plus récente délégation en cours l'emporte ;
//! * les événements ne portent que des identifiants, des codes et des dates (R-V17).
//!
//! Chaque fonction `*_a` reçoit l'instant : aucun test ne dépend de l'heure réelle.
//! Hors de ce lot : dossier de préparation, séance, procès-verbal (B2 à B4) ; délégués sans compte (socle 46) ;
//! professeurs de groupes (B2, D-022).

use crate::finances::publier;
use crate::internat_nuit::{conflit, db, refus};
use crate::outbox::Causalite;
use crate::service::{EntDbError, PgEnt};
use crate::structure_etab::structure;
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use domain_eleve::conseil_planif::{
    self as regles, Avertissement, DelegationPresidence, EtatConseil, RefusPlanification,
};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_events::{types, AggregateKind};
use ent_types::conseils::*;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

pub const ROLES_PARTICIPANT: [&str; 9] = [
    "president",
    "pp",
    "professeur",
    "cpe",
    "psyen",
    "delegue_parents",
    "delegue_eleves",
    "invite_cas",
    "secretaire",
];

fn texte(v: &str, max: usize, msg: &'static str) -> Result<String, EntDbError> {
    let t = v.trim();
    if t.is_empty() || t.chars().count() > max || t.chars().any(char::is_control) {
        return Err(refus(msg));
    }
    Ok(t.to_string())
}

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

fn refus_dates(r: RefusPlanification) -> EntDbError {
    match r {
        RefusPlanification::AvantArretDeLaClasse => {
            refus("le conseil ne peut pas avoir lieu avant la date d'arrêt de la classe")
        }
        RefusPlanification::FinAvantDebut => refus("la fin du conseil précède son début"),
    }
}

fn avertissement(a: Avertissement) -> AvertissementDto {
    let (code, message) = match a {
        Avertissement::HoraireParentsDelegues => (
            "horaire_parents_delegues",
            "Le conseil commence avant 17 h : les parents délégués risquent de ne pas pouvoir venir.",
        ),
        Avertissement::PeuDeConseils => ("peu_de_conseils", "Moins de conseils que prévu dans l'année."),
        Avertissement::ParticipantEnConflit => (
            "participant_en_conflit",
            "Une personne convoquée l'est déjà à un autre conseil au même moment.",
        ),
    };
    AvertissementDto {
        code: code.into(),
        message: message.into(),
    }
}

#[derive(sqlx::FromRow)]
struct LigneConseil {
    id: Uuid,
    serie_id: Option<Uuid>,
    classe_id: Uuid,
    periode_id: Uuid,
    debut: DateTime<Utc>,
    fin: Option<DateTime<Utc>>,
    salle_id: Option<Uuid>,
    president_user_id: Uuid,
    secretaire_user_id: Option<Uuid>,
    etat: String,
    version: i32,
}

const COLONNES_CONSEIL: &str =
    "id, serie_id, classe_id, periode_id, debut, fin, salle_id, president_user_id, secretaire_user_id, etat, version";

impl From<LigneConseil> for ConseilDto {
    fn from(l: LigneConseil) -> Self {
        ConseilDto {
            id: l.id,
            serie_id: l.serie_id,
            classe_id: l.classe_id,
            periode_id: l.periode_id,
            debut: l.debut,
            fin: l.fin,
            salle_id: l.salle_id,
            president_user_id: l.president_user_id,
            secretaire_user_id: l.secretaire_user_id,
            etat: l.etat,
            version: l.version,
            avertissements: Vec::new(),
        }
    }
}

/// Instant → heure murale de l'établissement (fuseau du paramètre d'établissement).
async fn heure_locale(
    conn: &mut PgConnection,
    fuseau: &str,
    t: DateTime<Utc>,
) -> Result<NaiveDateTime, EntDbError> {
    sqlx::query_scalar("SELECT ($1::timestamptz AT TIME ZONE $2)")
        .bind(t)
        .bind(fuseau)
        .fetch_one(conn)
        .await
        .map_err(db)
}

/// Un membre du personnel (ni parent ni élève) de l'établissement.
async fn exiger_personnel(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
    msg: &'static str,
) -> Result<(), EntDbError> {
    let ok: Option<(Uuid,)> = sqlx::query_as(
        "SELECT user_id FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2 \
           AND role NOT IN ('parent', 'eleve') LIMIT 1",
    )
    .bind(etab)
    .bind(user)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    ok.map(|_| ()).ok_or_else(|| refus(msg))
}

/// Date d'arrêt de la classe pour la période : celle de la classe si elle est arrêtée, sinon celle de la période.
pub(crate) async fn date_arret(
    conn: &mut PgConnection,
    etab: Uuid,
    periode: Uuid,
    classe: Uuid,
) -> Result<Option<NaiveDate>, EntDbError> {
    let d: Option<Option<NaiveDate>> = sqlx::query_scalar(
        "SELECT COALESCE( \
            (SELECT e.date_arret_effective FROM eva_periode_etat e \
              WHERE e.etablissement_id = $1 AND e.periode_id = $2 AND e.classe_id = $3), \
            p.date_arret_notes) \
           FROM ent_periode p WHERE p.etablissement_id = $1 AND p.id = $2",
    )
    .bind(etab)
    .bind(periode)
    .bind(classe)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    d.ok_or_else(introuvable)
}

/// Conseils vivants (ni annulés) qui chevauchent le créneau, parmi ceux où `user` préside ou est secrétaire
/// ou participant, hors `ignore`.
async fn conseils_de_la_personne(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
    ignore: Option<Uuid>,
) -> Result<Vec<(Uuid, DateTime<Utc>, Option<DateTime<Utc>>)>, EntDbError> {
    sqlx::query_as(
        "SELECT c.id, c.debut, c.fin FROM cns_conseil c \
          WHERE c.etablissement_id = $1 AND c.etat <> 'annule' AND ($3::uuid IS NULL OR c.id <> $3) \
            AND (c.president_user_id = $2 OR c.secretaire_user_id = $2 OR EXISTS ( \
                  SELECT 1 FROM cns_participant p WHERE p.etablissement_id = c.etablissement_id \
                     AND p.conseil_id = c.id AND p.user_id = $2))",
    )
    .bind(etab)
    .bind(user)
    .bind(ignore)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// Refuse une salle déjà prise par un autre conseil vivant au même moment.
async fn exiger_salle_libre(
    conn: &mut PgConnection,
    etab: Uuid,
    salle: Uuid,
    debut: DateTime<Utc>,
    fin: Option<DateTime<Utc>>,
    ignore: Option<Uuid>,
) -> Result<(), EntDbError> {
    let existe: Option<(Uuid,)> =
        sqlx::query_as("SELECT id FROM ent_salle WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(salle)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?;
    if existe.is_none() {
        return Err(refus("salle inconnue"));
    }
    let autres: Vec<(Uuid, DateTime<Utc>, Option<DateTime<Utc>>)> = sqlx::query_as(
        "SELECT id, debut, fin FROM cns_conseil WHERE etablissement_id = $1 AND salle_id = $2 AND etat <> 'annule'",
    )
    .bind(etab)
    .bind(salle)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    if !regles::conflits((debut, fin), &autres, ignore).is_empty() {
        return Err(conflit(
            "cette salle est déjà prise par un autre conseil à cette heure",
        ));
    }
    Ok(())
}

/// Avertissements d'un créneau : horaire (parents délégués) et personnes déjà convoquées ailleurs.
async fn avertissements_du_creneau(
    conn: &mut PgConnection,
    etab: Uuid,
    debut: DateTime<Utc>,
    fin: Option<DateTime<Utc>>,
    personnes: &[Uuid],
    ignore: Option<Uuid>,
) -> Result<Vec<AvertissementDto>, EntDbError> {
    let fuseau = structure::fuseau(&mut *conn, etab).await?;
    let local = heure_locale(&mut *conn, &fuseau, debut).await?;
    let mut v = Vec::new();
    if let Some(a) = regles::avertissement_horaire(local.time(), true) {
        v.push(avertissement(a));
    }
    for u in personnes {
        let autres = conseils_de_la_personne(&mut *conn, etab, *u, ignore).await?;
        if !regles::conflits((debut, fin), &autres, ignore).is_empty() {
            v.push(avertissement(Avertissement::ParticipantEnConflit));
            break;
        }
    }
    Ok(v)
}

impl PgEnt {
    async fn exiger_conseils(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        action: Action,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, action).await
    }

    // ───────────────────────── Mentions (BUL-100) ─────────────────────────

    /// Crée une mention de l'établissement. « Avertissement » et « blâme » sont refusés (R-B4).
    pub async fn creer_mention_type_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &MentionTypeSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<MentionTypeDto, EntDbError> {
        self.exiger_conseils(etab, actor, role, Action::ConseilsParametrer)
            .await?;
        let code = texte(
            &b.code,
            40,
            "code invalide (2 à 40 caractères : minuscules, chiffres, tiret bas)",
        )?;
        let libelle = texte(&b.libelle, 80, "libellé invalide (1 à 80 caractères)")?;
        let code_ok = code.len() >= 2
            && code.chars().next().is_some_and(|c| c.is_ascii_lowercase())
            && code
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
        if !code_ok {
            return Err(refus(
                "code invalide (2 à 40 caractères : minuscules, chiffres, tiret bas)",
            ));
        }
        if regles::libelle_mention_interdit(&libelle) || regles::libelle_mention_interdit(&code) {
            return Err(refus(
                "« avertissement » et « blâme » sont des sanctions, pas des mentions : choisir un autre libellé",
            ));
        }
        if !matches!(b.nature.as_str(), "distinction" | "mise_en_garde") {
            return Err(refus("nature inconnue (distinction ou mise_en_garde)"));
        }
        for x in [b.regle_moyenne_min, b.regle_aucune_sous]
            .into_iter()
            .flatten()
        {
            if !x.is_finite() || !(0.0..=20.0).contains(&x) {
                return Err(refus("seuil de moyenne invalide (0 à 20)"));
            }
        }
        if b.regle_absences_nj_max.is_some_and(|n| n < 0) {
            return Err(refus("nombre d'absences invalide"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        let res = sqlx::query(
            "INSERT INTO cns_mention_type (id, etablissement_id, code, libelle, nature, imprimee, ordre, \
               regle_moyenne_min, regle_aucune_sous, regle_absences_nj_max, cree_le, modifie_le) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8::numeric,$9::numeric,$10,$11,$11)",
        )
        .bind(id)
        .bind(etab)
        .bind(&code)
        .bind(&libelle)
        .bind(&b.nature)
        .bind(b.imprimee)
        .bind(b.ordre)
        .bind(b.regle_moyenne_min)
        .bind(b.regle_aucune_sous)
        .bind(b.regle_absences_nj_max)
        .bind(maintenant)
        .execute(&mut *tx)
        .await;
        if let Err(e) = res {
            if matches!(&e, sqlx::Error::Database(d) if d.code().as_deref() == Some("23505")) {
                return Err(conflit("ce code de mention existe déjà"));
            }
            return Err(db(e));
        }
        publier(
            &mut tx,
            etab,
            types::CONSEILS_MENTIONS_MAJ,
            AggregateKind::Conseil,
            id,
            None,
            json!({ "mention_type_id": id, "geste": "creee" }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(MentionTypeDto {
            id,
            code,
            libelle,
            nature: b.nature.clone(),
            imprimee: b.imprimee,
            ordre: b.ordre,
            regle_moyenne_min: b.regle_moyenne_min,
            regle_aucune_sous: b.regle_aucune_sous,
            regle_absences_nj_max: b.regle_absences_nj_max,
            archivee: false,
        })
    }

    /// Mentions de l'établissement (les archivées en dernier). Lecture réservée à qui planifie ou paramètre.
    pub async fn lister_mentions_types_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<MentionTypeDto>, EntDbError> {
        if self
            .fin_exiger(etab, actor, role, Action::ConseilsParametrer)
            .await
            .is_err()
        {
            self.fin_exiger(etab, actor, role, Action::ConseilsPlanifier)
                .await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        #[allow(clippy::type_complexity)]
        let l: Vec<(
            Uuid,
            String,
            String,
            String,
            bool,
            i16,
            Option<f64>,
            Option<f64>,
            Option<i16>,
            bool,
        )> = sqlx::query_as(
            "SELECT id, code, libelle, nature, imprimee, ordre, regle_moyenne_min::float8, \
                        regle_aucune_sous::float8, regle_absences_nj_max, archive_le IS NOT NULL \
                   FROM cns_mention_type WHERE etablissement_id = $1 \
                  ORDER BY (archive_le IS NOT NULL), ordre, libelle",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, code, libelle, nature, imprimee, ordre, mm, as_, an, arch)| MentionTypeDto {
                    id,
                    code,
                    libelle,
                    nature,
                    imprimee,
                    ordre,
                    regle_moyenne_min: mm,
                    regle_aucune_sous: as_,
                    regle_absences_nj_max: an,
                    archivee: arch,
                },
            )
            .collect())
    }

    /// Archive une mention (jamais supprimée : des conseils passés peuvent la citer).
    pub async fn archiver_mention_type_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.exiger_conseils(etab, actor, role, Action::ConseilsParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE cns_mention_type SET archive_le = $3, modifie_le = $3 \
              WHERE etablissement_id = $1 AND id = $2 AND archive_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        publier(
            &mut tx,
            etab,
            types::CONSEILS_MENTIONS_MAJ,
            AggregateKind::Conseil,
            id,
            None,
            json!({ "mention_type_id": id, "geste": "archivee" }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        tx.commit().await.map_err(db)
    }

    // ───────────────────────── Planifier (BUL-105, BUL-106) ─────────────────────────

    /// Planifie le conseil d'une classe pour une période. Refus : avant l'arrêt de la classe, président hors
    /// personnel, salle prise, conseil déjà planifié. Avertissements : horaire, personne déjà convoquée ailleurs.
    pub async fn planifier_conseil_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ConseilSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<ConseilDto, EntDbError> {
        self.exiger_conseils(etab, actor, role, Action::ConseilsPlanifier)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let c = planifier_dans(&mut tx, etab, actor, b, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(c)
    }

    /// Crée une série (période, niveau) et les conseils de ses classes, en une transaction : tout ou rien.
    pub async fn creer_serie_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &SerieSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<SerieDto, EntDbError> {
        self.exiger_conseils(etab, actor, role, Action::ConseilsPlanifier)
            .await?;
        let libelle = texte(
            &b.libelle,
            120,
            "libellé de série invalide (1 à 120 caractères)",
        )?;
        if b.classes.is_empty() || b.classes.len() > 200 {
            return Err(refus("une série compte de 1 à 200 classes"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee: Option<(Uuid,)> = sqlx::query_as(
            "SELECT annee_id FROM ent_periode WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(b.periode_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (annee_id,) = annee.ok_or_else(|| refus("période inconnue"))?;
        let serie_id = Uuid::new_v4();
        let res = sqlx::query(
            "INSERT INTO cns_serie (id, etablissement_id, annee_id, periode_ref_id, niveau_id, libelle, cree_par, cree_le, modifie_le) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$8)",
        )
        .bind(serie_id)
        .bind(etab)
        .bind(annee_id)
        .bind(b.periode_id)
        .bind(b.niveau_id)
        .bind(&libelle)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await;
        if let Err(e) = res {
            if matches!(&e, sqlx::Error::Database(d) if d.code().as_deref() == Some("23505")) {
                return Err(conflit(
                    "une série existe déjà pour cette période et ce niveau",
                ));
            }
            return Err(db(e));
        }
        let mut conseils = Vec::with_capacity(b.classes.len());
        for cl in &b.classes {
            let saisie = ConseilSaisieDto {
                classe_id: cl.classe_id,
                periode_id: b.periode_id,
                serie_id: Some(serie_id),
                debut: cl.debut,
                fin: cl.fin,
                salle_id: cl.salle_id,
                president_user_id: b.president_user_id,
                secretaire_user_id: None,
            };
            conseils.push(planifier_dans(&mut tx, etab, actor, &saisie, maintenant).await?);
        }
        publier(
            &mut tx,
            etab,
            types::CONSEILS_SERIE_CREEE,
            AggregateKind::Conseil,
            serie_id,
            None,
            json!({ "serie_id": serie_id, "periode_id": b.periode_id, "niveau_id": b.niveau_id, "conseils": conseils.len() }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(SerieDto {
            id: serie_id,
            libelle,
            periode_id: b.periode_id,
            niveau_id: b.niveau_id,
            conseils,
        })
    }

    /// Séries des années qui ne sont plus courantes (BUL-114).
    pub(crate) async fn cns_series_passees(&self, etab: Uuid) -> Result<Vec<(Uuid, String)>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as(
            "SELECT s.id, s.libelle || ' (' || a.libelle || ')' FROM cns_serie s \
               JOIN ent_annee_scolaire a ON a.etablissement_id = s.etablissement_id AND a.id = s.annee_id \
              WHERE s.etablissement_id = $1 AND NOT a.courante ORDER BY a.date_debut DESC, s.libelle LIMIT 100",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)
    }

    /// BUL-114 : reprend les conseils d'une série passée sur les classes de même code, au même jour de la semaine et à
    /// la même heure locale (52 semaines par année d'écart). Tout ou rien, avec les refus ordinaires de la planification.
    pub async fn copier_serie_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &CopieSerieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<(SerieDto, Vec<String>), EntDbError> {
        self.exiger_conseils(etab, actor, role, Action::ConseilsPlanifier)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let fuseau = structure::fuseau(&mut tx, etab).await?;
        type Ligne = (String, Option<Uuid>, DateTime<Utc>, Option<DateTime<Utc>>, Option<Uuid>, Option<Uuid>);
        let lignes: Vec<Ligne> = sqlx::query_as(
            "WITH ecart AS ( \
                 SELECT 364 * GREATEST(1, round((cur.date_debut - src.date_debut) / 365.25)::int) AS jours, cur.id AS annee \
                   FROM cns_serie s \
                   JOIN ent_annee_scolaire src ON src.etablissement_id = s.etablissement_id AND src.id = s.annee_id \
                   JOIN ent_periode p ON p.etablissement_id = s.etablissement_id AND p.id = $3 \
                   JOIN ent_annee_scolaire cur ON cur.etablissement_id = p.etablissement_id AND cur.id = p.annee_id \
                  WHERE s.etablissement_id = $1 AND s.id = $2) \
             SELECT anc.code, neuve.id, \
                    ((c.debut AT TIME ZONE $4) + make_interval(days => ecart.jours)) AT TIME ZONE $4, \
                    ((c.fin AT TIME ZONE $4) + make_interval(days => ecart.jours)) AT TIME ZONE $4, \
                    salle.id, s2.niveau_id \
               FROM cns_conseil c CROSS JOIN ecart \
               JOIN cns_serie s2 ON s2.etablissement_id = c.etablissement_id AND s2.id = c.serie_id \
               JOIN ent_classe anc ON anc.etablissement_id = c.etablissement_id AND anc.id = c.classe_id \
               LEFT JOIN ent_classe neuve ON neuve.etablissement_id = c.etablissement_id AND neuve.annee_id = ecart.annee \
                    AND neuve.code = anc.code AND neuve.archivee_le IS NULL \
               LEFT JOIN ent_salle salle ON salle.etablissement_id = c.etablissement_id AND salle.id = c.salle_id AND salle.actif \
              WHERE c.etablissement_id = $1 AND c.serie_id = $2 AND c.etat <> 'annule' \
              ORDER BY c.debut, anc.code",
        )
        .bind(etab)
        .bind(b.source_serie_id)
        .bind(b.periode_id)
        .bind(&fuseau)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        drop(tx);
        if lignes.is_empty() {
            return Err(refus("la série à reprendre n'a aucun conseil"));
        }
        let niveau_id = lignes[0].5;
        let mut absentes = Vec::new();
        let mut classes = Vec::new();
        for (code, classe, debut, fin, salle_id, _) in lignes {
            match classe {
                Some(classe_id) => classes.push(ClasseDeSerieDto { classe_id, debut, fin, salle_id }),
                None => absentes.push(code),
            }
        }
        if classes.is_empty() {
            return Err(refus("aucune classe de cette série n'existe cette année"));
        }
        let saisie = SerieSaisieDto {
            periode_id: b.periode_id,
            niveau_id,
            libelle: b.libelle.clone(),
            president_user_id: b.president_user_id,
            classes,
        };
        Ok((self.creer_serie_a(etab, actor, role, &saisie, maintenant).await?, absentes))
    }

    /// `conseils.rappel_preparation` (J-3) : professeurs principaux et professeurs. Un passage manqué se rattrape
    /// jusqu'à la veille ; la clé porte la date, un report relance le rappel.
    pub async fn conseils_rappels_preparation(
        &self,
        etab: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let fuseau = structure::fuseau(&mut tx, etab).await?;
        let conseils: Vec<(Uuid, String, DateTime<Utc>, NaiveDateTime)> = sqlx::query_as(
            "SELECT c.id, cl.code, c.debut, c.debut AT TIME ZONE $2 FROM cns_conseil c \
               JOIN ent_classe cl ON cl.etablissement_id = c.etablissement_id AND cl.id = c.classe_id \
              WHERE c.etablissement_id = $1 AND c.etat IN ('planifie', 'prepare') \
                AND (c.debut AT TIME ZONE $2)::date - ($3 AT TIME ZONE $2)::date BETWEEN 1 AND 3",
        )
        .bind(etab)
        .bind(&fuseau)
        .bind(maintenant)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut n = 0;
        for (id, classe, debut, local) in conseils {
            let comptes: Vec<Uuid> = sqlx::query_scalar(
                "SELECT DISTINCT user_id FROM cns_participant WHERE etablissement_id = $1 AND conseil_id = $2 \
                    AND user_id IS NOT NULL AND role IN ('pp', 'professeur')",
            )
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            if comptes.is_empty() {
                continue;
            }
            let titre = format!("Préparer le conseil de classe {classe}");
            let corps = format!("Le conseil se tient le {} : avis et notes au président à saisir.", local.format("%d/%m/%Y à %Hh%M"));
            let avis = crate::notif_modules::Avis {
                etablissement_id: etab,
                kind: "conseils.rappel_preparation",
                titre: &titre,
                corps: &corps,
                eleve_id: None,
                objet_id: id,
                cle: format!("conseils.rappel_preparation:{id}:{}", debut.timestamp()),
            };
            crate::notif_modules::notifier_comptes(&mut tx, &avis, &comptes).await?;
            n += 1;
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    /// Reporte un conseil (CB-06) : nouvelle date, motif obligatoire. Un conseil `prepare` retombe à `planifie`
    /// (le dossier prêt n'est plus valable). Un conseil tenu, clos ou annulé ne se reporte pas.
    pub async fn reporter_conseil_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &ConseilReportDto,
        maintenant: DateTime<Utc>,
    ) -> Result<ConseilDto, EntDbError> {
        self.exiger_conseils(etab, actor, role, Action::ConseilsPlanifier)
            .await?;
        let motif = texte(&b.motif, 500, "motif obligatoire (500 caractères au plus)")?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let actuel: LigneConseil = sqlx::query_as(&format!(
            "SELECT {COLONNES_CONSEIL} FROM cns_conseil WHERE etablissement_id = $1 AND id = $2 FOR UPDATE"
        ))
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let etat = EtatConseil::depuis_code(&actuel.etat).ok_or_else(|| refus("état inconnu"))?;
        if !etat.est_modifiable() {
            return Err(conflit("un conseil tenu, clos ou annulé ne se reporte pas (réouverture motivée pour un conseil tenu)"));
        }
        let arret = date_arret(&mut tx, etab, actuel.periode_id, actuel.classe_id).await?;
        let fuseau = structure::fuseau(&mut tx, etab).await?;
        let debut_local = heure_locale(&mut tx, &fuseau, b.debut).await?;
        let fin_locale = match b.fin {
            Some(f) => Some(heure_locale(&mut tx, &fuseau, f).await?),
            None => None,
        };
        regles::controler_dates(debut_local, fin_locale, arret).map_err(refus_dates)?;
        // Sans salle choisie, celle du conseil est gardée si elle est libre au nouvel horaire, sinon rendue.
        let salle_id = match (b.salle_id, actuel.salle_id) {
            (Some(s), _) => {
                exiger_salle_libre(&mut tx, etab, s, b.debut, b.fin, Some(id)).await?;
                Some(s)
            }
            (None, Some(s)) => match exiger_salle_libre(&mut tx, etab, s, b.debut, b.fin, Some(id)).await {
                Ok(()) => Some(s),
                Err(EntDbError::Sqlx(e)) => return Err(EntDbError::Sqlx(e)),
                Err(_) => None,
            },
            (None, None) => None,
        };
        let vers = if etat == EtatConseil::Prepare {
            EtatConseil::Planifie
        } else {
            etat
        };
        let ligne: LigneConseil = sqlx::query_as(&format!(
            "UPDATE cns_conseil SET debut = $3, fin = $4, salle_id = $5, etat = $6, motif_etat_texte = $7, \
                    version = version + 1, modifie_par = $8, modifie_le = $9 \
              WHERE etablissement_id = $1 AND id = $2 RETURNING {COLONNES_CONSEIL}"
        ))
        .bind(etab)
        .bind(id)
        .bind(b.debut)
        .bind(b.fin)
        .bind(salle_id)
        .bind(vers.code())
        .bind(&motif)
        .bind(actor)
        .bind(maintenant)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let mut dto: ConseilDto = ligne.into();
        dto.avertissements = avertissements_du_creneau(
            &mut tx,
            etab,
            b.debut,
            b.fin,
            &[dto.president_user_id],
            Some(id),
        )
        .await?;
        publier(
            &mut tx,
            etab,
            types::CONSEILS_REPORTE,
            AggregateKind::Conseil,
            id,
            None,
            json!({ "conseil_id": id, "classe_id": dto.classe_id, "periode_id": dto.periode_id, "debut": b.debut }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Annule un conseil (motif obligatoire) ; permis depuis `planifie` et `prepare` seulement.
    pub async fn annuler_conseil_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &MotifDto,
        maintenant: DateTime<Utc>,
    ) -> Result<ConseilDto, EntDbError> {
        self.exiger_conseils(etab, actor, role, Action::ConseilsPlanifier)
            .await?;
        let motif = texte(&b.motif, 500, "motif obligatoire (500 caractères au plus)")?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (etat,): (String,) = sqlx::query_as(
            "SELECT etat FROM cns_conseil WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let etat = EtatConseil::depuis_code(&etat).ok_or_else(|| refus("état inconnu"))?;
        if !etat.peut_passer_a(EtatConseil::Annule) {
            return Err(conflit(
                "ce conseil ne peut plus être annulé (en séance, tenu, clos ou déjà annulé)",
            ));
        }
        let ligne: LigneConseil = sqlx::query_as(&format!(
            "UPDATE cns_conseil SET etat = 'annule', motif_etat_texte = $3, version = version + 1, \
                    modifie_par = $4, modifie_le = $5 \
              WHERE etablissement_id = $1 AND id = $2 RETURNING {COLONNES_CONSEIL}"
        ))
        .bind(etab)
        .bind(id)
        .bind(&motif)
        .bind(actor)
        .bind(maintenant)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        publier(
            &mut tx,
            etab,
            types::CONSEILS_ANNULE,
            AggregateKind::Conseil,
            id,
            None,
            json!({ "conseil_id": id, "classe_id": ligne.classe_id, "periode_id": ligne.periode_id }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(ligne.into())
    }

    /// Désigne le secrétaire de séance (BUL-108), tant que le conseil est modifiable.
    pub async fn definir_secretaire_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        secretaire: Option<Uuid>,
        maintenant: DateTime<Utc>,
    ) -> Result<ConseilDto, EntDbError> {
        self.exiger_conseils(etab, actor, role, Action::ConseilsPlanifier)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if let Some(s) = secretaire {
            exiger_personnel(
                &mut tx,
                etab,
                s,
                "le secrétaire de séance doit être du personnel de l'établissement",
            )
            .await?;
        }
        let (etat,): (String,) = sqlx::query_as(
            "SELECT etat FROM cns_conseil WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if !EtatConseil::depuis_code(&etat).is_some_and(EtatConseil::est_modifiable) {
            return Err(conflit(
                "le secrétaire ne se change plus : le conseil est en séance, tenu, clos ou annulé",
            ));
        }
        let ligne: LigneConseil = sqlx::query_as(&format!(
            "UPDATE cns_conseil SET secretaire_user_id = $3, version = version + 1, modifie_par = $4, modifie_le = $5 \
              WHERE etablissement_id = $1 AND id = $2 RETURNING {COLONNES_CONSEIL}"
        ))
        .bind(etab)
        .bind(id)
        .bind(secretaire)
        .bind(actor)
        .bind(maintenant)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(ligne.into())
    }

    // ───────────────────────── Présidence (BUL-107) ─────────────────────────

    /// Délègue la présidence d'un conseil ou d'une série (CB-01). Ajout seul : retirer une délégation, c'est en
    /// poser une nouvelle (la plus récente en cours l'emporte). Le délégué est un membre du personnel.
    pub async fn deleguer_presidence_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &DelegationSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        self.exiger_conseils(etab, actor, role, Action::ConseilsDeleguer)
            .await?;
        let motif = texte(&b.motif, 300, "motif obligatoire (300 caractères au plus)")?;
        if b.conseil_id.is_some() == b.serie_id.is_some() {
            return Err(refus("indiquer un conseil ou une série, pas les deux"));
        }
        if b.au <= b.du {
            return Err(refus("la fin de la délégation précède son début"));
        }
        if b.delegue_user_id == actor {
            return Err(refus("on ne se délègue pas la présidence à soi-même"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_personnel(
            &mut tx,
            etab,
            b.delegue_user_id,
            "le délégué doit être du personnel de l'établissement",
        )
        .await?;
        let cible: Option<(Uuid,)> = if let Some(c) = b.conseil_id {
            let r: Option<(String,)> = sqlx::query_as(
                "SELECT etat FROM cns_conseil WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
            )
            .bind(etab)
            .bind(c)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            let (etat,) = r.ok_or_else(introuvable)?;
            if matches!(etat.as_str(), "clos" | "annule") {
                return Err(conflit(
                    "ce conseil est clos ou annulé : la présidence ne se délègue plus",
                ));
            }
            Some((c,))
        } else {
            let s = b.serie_id.expect("série ou conseil vérifié plus haut");
            sqlx::query_as("SELECT id FROM cns_serie WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(s)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?
        };
        let (cible_id,) = cible.ok_or_else(introuvable)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO cns_delegation (id, etablissement_id, delegant_user_id, delegue_user_id, serie_id, conseil_id, \
               du, au, motif, cree_le) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
        )
        .bind(id)
        .bind(etab)
        .bind(actor)
        .bind(b.delegue_user_id)
        .bind(b.serie_id)
        .bind(b.conseil_id)
        .bind(b.du)
        .bind(b.au)
        .bind(&motif)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        publier(
            &mut tx,
            etab,
            types::CONSEILS_PRESIDENCE_DELEGUEE,
            AggregateKind::Conseil,
            cible_id,
            None,
            json!({ "delegation_id": id, "conseil_id": b.conseil_id, "serie_id": b.serie_id, "du": b.du, "au": b.au }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Président effectif d'un conseil à l'instant `a` : la délégation en cours la plus récente (sur le conseil ou
    /// sur sa série), sinon le président désigné.
    pub async fn president_effectif_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        a: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        if self
            .fin_exiger(etab, actor, role, Action::ConseilsPlanifier)
            .await
            .is_err()
        {
            self.fin_exiger(etab, actor, role, Action::ConseilsDeleguer)
                .await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (designe, serie): (Uuid, Option<Uuid>) = sqlx::query_as(
            "SELECT president_user_id, serie_id FROM cns_conseil WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let l: Vec<(Uuid, DateTime<Utc>, DateTime<Utc>, DateTime<Utc>)> = sqlx::query_as(
            "SELECT delegue_user_id, du, au, cree_le FROM cns_delegation \
              WHERE etablissement_id = $1 AND (conseil_id = $2 OR ($3::uuid IS NOT NULL AND serie_id = $3))",
        )
        .bind(etab)
        .bind(id)
        .bind(serie)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let dels: Vec<DelegationPresidence> = l
            .into_iter()
            .map(|(delegue, du, au, creee_le)| DelegationPresidence {
                delegue,
                du,
                au,
                creee_le,
            })
            .collect();
        Ok(regles::president_effectif(designe, &dels, a))
    }

    // ───────────────────────── Participants (BUL-109) ─────────────────────────

    /// Calcule les participants depuis la structure : président, secrétaire, professeur principal et professeurs
    /// de la classe et des groupes (spécialités, options, langues) où ses élèves sont affectés sur la période
    /// (`ent_service_enseignement`). Rejouable : ajoute ce qui manque, ne retire rien. Le CPE et les délégués
    /// viendront avec le socle 46. Un service vacant (sans professeur) ou annulé ne convoque personne.
    pub async fn calculer_participants_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<ParticipantDto>, EntDbError> {
        self.exiger_conseils(etab, actor, role, Action::ConseilsPlanifier)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (classe, periode, president, secretaire, etat): (Uuid, Uuid, Uuid, Option<Uuid>, String) = sqlx::query_as(
            "SELECT classe_id, periode_id, president_user_id, secretaire_user_id, etat FROM cns_conseil \
              WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if !EtatConseil::depuis_code(&etat).is_some_and(EtatConseil::est_modifiable) {
            return Err(conflit("les participants ne se recalculent plus : le conseil est en séance, tenu, clos ou annulé"));
        }
        let profs: Vec<(Uuid, bool)> = sqlx::query_as(
            "SELECT s.prof_user_id, bool_or(s.professeur_principal) \
               FROM ent_service_enseignement s \
               JOIN ent_periode p ON p.id = $3 AND p.etablissement_id = s.etablissement_id AND p.annee_id = s.annee_id \
              WHERE s.etablissement_id = $1 AND s.prof_user_id IS NOT NULL AND s.etat <> 'annule' AND (s.classe_id = $2 \
                 OR EXISTS (SELECT 1 FROM ent_affectation g \
                      JOIN ent_affectation c ON c.etablissement_id = g.etablissement_id AND c.eleve_id = g.eleve_id \
                     WHERE g.etablissement_id = $1 AND g.groupe_id = s.groupe_id AND c.classe_id = $2 \
                       AND g.date_debut <= p.date_fin AND (g.date_fin IS NULL OR g.date_fin >= p.date_debut) \
                       AND c.date_debut <= p.date_fin AND (c.date_fin IS NULL OR c.date_fin >= p.date_debut))) \
              GROUP BY s.prof_user_id ORDER BY s.prof_user_id",
        )
        .bind(etab)
        .bind(classe)
        .bind(periode)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut voulus: Vec<(Uuid, &'static str)> = vec![(president, "president")];
        if let Some(s) = secretaire {
            voulus.push((s, "secretaire"));
        }
        for (u, pp) in profs {
            voulus.push((u, if pp { "pp" } else { "professeur" }));
        }
        for (u, r) in voulus {
            sqlx::query(
                "INSERT INTO cns_participant (id, etablissement_id, conseil_id, user_id, role, cree_le, modifie_le) \
                 VALUES ($1,$2,$3,$4,$5,$6,$6) ON CONFLICT DO NOTHING",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(u)
            .bind(r)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        let l = participants_de(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    /// BUL-110 : convoque (ou prévient de l'annulation) les participants qui ont un compte : message dans l'ENT, puis
    /// e-mail et notification selon leurs préférences. Geste explicite ; le refaire sans changement de date n'envoie rien.
    /// Rend le nombre de personnes visées.
    pub async fn convoquer_conseil_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<u32, EntDbError> {
        self.exiger_conseils(etab, actor, role, Action::ConseilsPlanifier)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let fuseau = structure::fuseau(&mut tx, etab).await?;
        let (classe, debut, local, etat): (String, DateTime<Utc>, NaiveDateTime, String) = sqlx::query_as(
            "SELECT cl.code, c.debut, c.debut AT TIME ZONE $3, c.etat FROM cns_conseil c \
               JOIN ent_classe cl ON cl.etablissement_id = c.etablissement_id AND cl.id = c.classe_id \
              WHERE c.etablissement_id = $1 AND c.id = $2 FOR UPDATE OF c",
        )
        .bind(etab)
        .bind(id)
        .bind(&fuseau)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let annule = etat == "annule";
        if !annule && !EtatConseil::depuis_code(&etat).is_some_and(EtatConseil::est_modifiable) {
            return Err(conflit("le conseil a commencé ou s'est tenu : il n'y a plus à convoquer"));
        }
        let comptes: Vec<Uuid> = sqlx::query_scalar(
            "SELECT DISTINCT user_id FROM cns_participant WHERE etablissement_id = $1 AND conseil_id = $2 AND user_id IS NOT NULL",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let quand = local.format("%d/%m/%Y à %Hh%M");
        let (kind, titre, corps) = if annule {
            ("conseils.annulation", format!("Conseil de classe {classe} annulé"), format!("Le conseil prévu le {quand} est annulé."))
        } else {
            ("conseils.convocation", format!("Convocation au conseil de classe {classe}"), format!("Le conseil se tient le {quand}."))
        };
        let avis = crate::notif_modules::Avis {
            etablissement_id: etab,
            kind,
            titre: &titre,
            corps: &corps,
            eleve_id: None,
            objet_id: id,
            cle: format!("{kind}:{id}:{}", debut.timestamp()),
        };
        crate::notif_modules::notifier_comptes(&mut tx, &avis, &comptes).await?;
        tx.commit().await.map_err(db)?;
        Ok(comptes.len() as u32)
    }

    /// Ajoute un participant (invité pour un cas, PsyEN, CPE…). L'invité « pour un cas » porte un élève (R-B6).
    pub async fn ajouter_participant_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &ParticipantSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<ParticipantDto>, EntDbError> {
        self.exiger_conseils(etab, actor, role, Action::ConseilsPlanifier)
            .await?;
        if !ROLES_PARTICIPANT.contains(&b.role.as_str()) {
            return Err(refus("rôle de participant inconnu"));
        }
        if matches!(b.role.as_str(), "delegue_parents" | "delegue_eleves") {
            return Err(refus(
                "les délégués seront convoqués avec le socle 46 (instances et délégués)",
            ));
        }
        if (b.role == "invite_cas") != b.eleve_cas_id.is_some() {
            return Err(refus("un invité pour un cas porte l'élève concerné ; les autres participants n'en portent pas"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (etat,): (String,) = sqlx::query_as(
            "SELECT etat FROM cns_conseil WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if !EtatConseil::depuis_code(&etat).is_some_and(EtatConseil::est_modifiable) {
            return Err(conflit("les participants ne se changent plus : le conseil est en séance, tenu, clos ou annulé"));
        }
        exiger_personnel(
            &mut tx,
            etab,
            b.user_id,
            "le participant doit être du personnel de l'établissement",
        )
        .await?;
        let res = sqlx::query(
            "INSERT INTO cns_participant (id, etablissement_id, conseil_id, user_id, role, eleve_cas_id, cree_le, modifie_le) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$7)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(b.user_id)
        .bind(&b.role)
        .bind(b.eleve_cas_id)
        .bind(maintenant)
        .execute(&mut *tx)
        .await;
        if let Err(e) = res {
            return Err(match &e {
                sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => {
                    conflit("cette personne est déjà convoquée avec ce rôle")
                }
                sqlx::Error::Database(d) if d.code().as_deref() == Some("23503") => {
                    refus("élève inconnu")
                }
                _ => db(e),
            });
        }
        let l = participants_de(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    // ───────────────────────── Lectures (BUL-112) ─────────────────────────

    /// Conseils de l'établissement, du plus proche au plus lointain ; filtres facultatifs (période, classe).
    pub async fn lister_conseils_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        periode: Option<Uuid>,
        classe: Option<Uuid>,
    ) -> Result<Vec<ConseilDto>, EntDbError> {
        self.exiger_conseils(etab, actor, role, Action::ConseilsPlanifier)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<LigneConseil> = sqlx::query_as(&format!(
            "SELECT {COLONNES_CONSEIL} FROM cns_conseil WHERE etablissement_id = $1 \
                AND ($2::uuid IS NULL OR periode_id = $2) AND ($3::uuid IS NULL OR classe_id = $3) \
              ORDER BY debut, id LIMIT 500"
        ))
        .bind(etab)
        .bind(periode)
        .bind(classe)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.into_iter().map(Into::into).collect())
    }

    /// Journal des transitions d'un conseil (ajout seul), du plus ancien au plus récent.
    pub async fn transitions_conseil_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<Vec<TransitionDto>, EntDbError> {
        self.exiger_conseils(etab, actor, role, Action::ConseilsPlanifier)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(
            Option<String>,
            String,
            Option<Uuid>,
            DateTime<Utc>,
            Option<String>,
        )> = sqlx::query_as(
            "SELECT de, vers, par_user_id, le, motif FROM cns_conseil_transition \
              WHERE etablissement_id = $1 AND conseil_id = $2 ORDER BY le, id",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.into_iter()
            .map(|(de, vers, par_user_id, le, motif)| TransitionDto {
                de,
                vers,
                par_user_id,
                le,
                motif,
            })
            .collect())
    }
}

async fn participants_de(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<Vec<ParticipantDto>, EntDbError> {
    let l: Vec<(Uuid, Uuid, String, Option<Uuid>, String)> = sqlx::query_as(
        "SELECT id, user_id, role, eleve_cas_id, presence FROM cns_participant \
          WHERE etablissement_id = $1 AND conseil_id = $2 ORDER BY role, user_id",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(
            |(id, user_id, role, eleve_cas_id, presence)| ParticipantDto {
                id,
                user_id,
                role,
                eleve_cas_id,
                presence,
            },
        )
        .collect())
}

/// Planification d'un conseil dans la transaction de l'appelant (réutilisée par la série).
async fn planifier_dans(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    actor: Uuid,
    b: &ConseilSaisieDto,
    maintenant: DateTime<Utc>,
) -> Result<ConseilDto, EntDbError> {
    exiger_personnel(
        tx,
        etab,
        b.president_user_id,
        "le président doit être du personnel de l'établissement",
    )
    .await?;
    if let Some(s) = b.secretaire_user_id {
        exiger_personnel(
            tx,
            etab,
            s,
            "le secrétaire de séance doit être du personnel de l'établissement",
        )
        .await?;
    }
    let classe: Option<(Uuid,)> =
        sqlx::query_as("SELECT id FROM ent_classe WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(b.classe_id)
            .fetch_optional(&mut **tx)
            .await
            .map_err(db)?;
    if classe.is_none() {
        return Err(refus("classe inconnue"));
    }
    if let Some(serie) = b.serie_id {
        let ok: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM cns_serie WHERE etablissement_id = $1 AND id = $2 AND periode_ref_id = $3",
        )
        .bind(etab)
        .bind(serie)
        .bind(b.periode_id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(db)?;
        if ok.is_none() {
            return Err(refus("la série n'existe pas pour cette période"));
        }
    }
    let arret = date_arret(tx, etab, b.periode_id, b.classe_id)
        .await
        .map_err(|e| {
            if matches!(e, EntDbError::Domain(DomainError::NotFound)) {
                refus("période inconnue")
            } else {
                e
            }
        })?;
    let fuseau = structure::fuseau(tx, etab).await?;
    let debut_local = heure_locale(tx, &fuseau, b.debut).await?;
    let fin_locale = match b.fin {
        Some(f) => Some(heure_locale(tx, &fuseau, f).await?),
        None => None,
    };
    regles::controler_dates(debut_local, fin_locale, arret).map_err(refus_dates)?;
    if let Some(s) = b.salle_id {
        exiger_salle_libre(tx, etab, s, b.debut, b.fin, None).await?;
    }
    let id = Uuid::new_v4();
    let res = sqlx::query_as::<_, LigneConseil>(&format!(
        "INSERT INTO cns_conseil (id, etablissement_id, serie_id, classe_id, periode_id, debut, fin, salle_id, \
           president_user_id, secretaire_user_id, modifie_par, cree_le, modifie_le) \
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$12) RETURNING {COLONNES_CONSEIL}"
    ))
    .bind(id)
    .bind(etab)
    .bind(b.serie_id)
    .bind(b.classe_id)
    .bind(b.periode_id)
    .bind(b.debut)
    .bind(b.fin)
    .bind(b.salle_id)
    .bind(b.president_user_id)
    .bind(b.secretaire_user_id)
    .bind(actor)
    .bind(maintenant)
    .fetch_one(&mut **tx)
    .await;
    let ligne = match res {
        Ok(l) => l,
        Err(e) => {
            return Err(match &e {
                sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => {
                    conflit("cette classe a déjà un conseil pour cette période")
                }
                sqlx::Error::Database(d) if d.code().as_deref() == Some("23503") => {
                    refus("série, salle ou période inconnue")
                }
                _ => db(e),
            })
        }
    };
    let mut dto: ConseilDto = ligne.into();
    let mut personnes = vec![b.president_user_id];
    personnes.extend(b.secretaire_user_id);
    dto.avertissements =
        avertissements_du_creneau(tx, etab, b.debut, b.fin, &personnes, Some(id)).await?;
    publier(
        tx,
        etab,
        types::CONSEILS_PLANIFIE,
        AggregateKind::Conseil,
        id,
        None,
        json!({ "conseil_id": id, "classe_id": b.classe_id, "periode_id": b.periode_id, "serie_id": b.serie_id, "debut": b.debut }),
        Some(actor),
        Causalite::default(),
    )
    .await?;
    Ok(dto)
}
