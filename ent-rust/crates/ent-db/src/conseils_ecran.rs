//! Socle 23 : lectures des écrans des conseils de classe (accueil, fiche d'un conseil) au-dessus des gestes B1 à B4.
//!
//! * l'accueil montre tous les conseils à qui planifie, et les siens seulement à un acteur (président, secrétaire,
//!   participant, délégué de la présidence) ;
//! * les élèves (moyenne, absences) ne sont lisibles que des acteurs du conseil : qui planifie sans y participer voit
//!   la date, la salle et les participants, jamais une note ;
//! * une école qui n'a rien réglé reçoit les mentions habituelles, qu'elle modifie ensuite.

use crate::evaluations::db;
use crate::service::{EntDbError, PgEnt};
use crate::structure_etab::structure;
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_types::conseils::*;
use uuid::Uuid;

/// Mentions posées à la première ouverture : (code, libellé, nature).
const MENTIONS_HABITUELLES: [(&str, &str, &str); 5] = [
    ("felicitations", "Félicitations", "distinction"),
    ("complement", "Compliments", "distinction"),
    ("encouragements", "Encouragements", "distinction"),
    ("mise_en_garde_travail", "Mise en garde (travail)", "mise_en_garde"),
    ("mise_en_garde_conduite", "Mise en garde (conduite)", "mise_en_garde"),
];

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

#[derive(sqlx::FromRow)]
struct LigneResume {
    id: Uuid,
    classe: String,
    periode: String,
    debut: DateTime<Utc>,
    debut_local: String,
    salle: Option<String>,
    president: Option<String>,
    etat: String,
}

impl From<LigneResume> for ConseilResumeDto {
    fn from(l: LigneResume) -> Self {
        ConseilResumeDto {
            id: l.id,
            classe: l.classe,
            periode: l.periode,
            debut: l.debut,
            debut_local: l.debut_local,
            salle: l.salle,
            president: l.president.unwrap_or_default(),
            etat: l.etat,
        }
    }
}

/// `$2` : fuseau.
const SELECT_RESUME: &str = "SELECT c.id, cl.code AS classe, p.libelle AS periode, c.debut, \
        to_char(c.debut AT TIME ZONE $2, 'DD/MM/YYYY HH24:MI') AS debut_local, s.libelle AS salle, \
        u.display_name AS president, c.etat \
   FROM cns_conseil c \
   JOIN ent_classe cl ON cl.id = c.classe_id AND cl.etablissement_id = c.etablissement_id \
   JOIN ent_periode p ON p.id = c.periode_id AND p.etablissement_id = c.etablissement_id \
   LEFT JOIN ent_salle s ON s.id = c.salle_id AND s.etablissement_id = c.etablissement_id \
   LEFT JOIN ent_user u ON u.id = c.president_user_id \
  WHERE c.etablissement_id = $1";

fn choix(v: Vec<(Uuid, String)>) -> Vec<ChoixDto> {
    v.into_iter().map(|(id, libelle)| ChoixDto { id, libelle }).collect()
}

impl PgEnt {
    /// Jour et heure saisis à l'heure de l'établissement, en instant.
    pub async fn cns_instant(
        &self,
        etab: Uuid,
        jour: NaiveDate,
        heure: NaiveTime,
    ) -> Result<DateTime<Utc>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let fuseau = structure::fuseau(&mut tx, etab).await?;
        sqlx::query_scalar("SELECT ($1::timestamp AT TIME ZONE $2)")
            .bind(jour.and_time(heure))
            .bind(fuseau)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)
    }

    async fn cns_peut(&self, etab: Uuid, actor: Uuid, role: &str, action: Action) -> Result<bool, EntDbError> {
        match self.fin_exiger(etab, actor, role, action).await {
            Ok(()) => Ok(true),
            Err(EntDbError::Forbidden) => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// Une école sans aucune mention (même archivée) reçoit les mentions habituelles.
    async fn cns_assurer_mentions(&self, etab: Uuid, maintenant: DateTime<Utc>) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        // Deux premières ouvertures simultanées : une seule pose les mentions.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('cns_mentions:' || $1::text, 0))")
            .bind(etab)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let (existe,): (bool,) =
            sqlx::query_as("SELECT EXISTS (SELECT 1 FROM cns_mention_type WHERE etablissement_id = $1)")
                .bind(etab)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
        if !existe {
            for (ordre, (code, libelle, nature)) in MENTIONS_HABITUELLES.iter().enumerate() {
                sqlx::query(
                    "INSERT INTO cns_mention_type (id, etablissement_id, code, libelle, nature, imprimee, ordre, cree_le, modifie_le) \
                     VALUES ($1,$2,$3,$4,$5,TRUE,$6,$7,$7)",
                )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(code)
                .bind(libelle)
                .bind(nature)
                .bind(ordre as i16 + 1)
                .bind(maintenant)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
        }
        tx.commit().await.map_err(db)
    }

    async fn cns_mentions(&self, etab: Uuid) -> Result<Vec<MentionTypeDto>, EntDbError> {
        #[derive(sqlx::FromRow)]
        struct L {
            id: Uuid,
            code: String,
            libelle: String,
            nature: String,
            imprimee: bool,
            ordre: i16,
            regle_moyenne_min: Option<f64>,
            regle_aucune_sous: Option<f64>,
            regle_absences_nj_max: Option<i16>,
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let l: Vec<L> = sqlx::query_as(
            "SELECT id, code, libelle, nature, imprimee, ordre, regle_moyenne_min::float8 AS regle_moyenne_min, \
                    regle_aucune_sous::float8 AS regle_aucune_sous, regle_absences_nj_max \
               FROM cns_mention_type WHERE etablissement_id = $1 AND archive_le IS NULL ORDER BY ordre, libelle",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.into_iter()
            .map(|x| MentionTypeDto {
                id: x.id,
                code: x.code,
                libelle: x.libelle,
                nature: x.nature,
                imprimee: x.imprimee,
                ordre: x.ordre,
                regle_moyenne_min: x.regle_moyenne_min,
                regle_aucune_sous: x.regle_aucune_sous,
                regle_absences_nj_max: x.regle_absences_nj_max,
                archivee: false,
            })
            .collect())
    }

    async fn cns_personnel(&self, etab: Uuid) -> Result<Vec<ChoixDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let l: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT DISTINCT u.id, u.display_name FROM ent_membership m JOIN ent_user u ON u.id = m.user_id \
              WHERE m.etablissement_id = $1 AND m.role NOT IN ('parent', 'eleve') ORDER BY u.display_name, u.id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(choix(l))
    }

    /// Accueil des conseils de classe.
    pub async fn conseils_accueil_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<AccueilConseilsDto, EntDbError> {
        let peut_planifier = self.cns_peut(etab, actor, role, Action::ConseilsPlanifier).await?;
        let peut_parametrer = self.cns_peut(etab, actor, role, Action::ConseilsParametrer).await?;
        let prepare = self.cns_peut(etab, actor, role, Action::ConseilsPreparer).await?;
        let tient = self.cns_peut(etab, actor, role, Action::ConseilsTenir).await?;
        if !(peut_planifier || prepare || tient) {
            return Err(EntDbError::Forbidden);
        }
        self.cns_assurer_mentions(etab, maintenant).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let fuseau = structure::fuseau(&mut tx, etab).await?;
        let filtre = if peut_planifier {
            ""
        } else {
            " AND (c.president_user_id = $3 OR c.secretaire_user_id = $3 \
               OR EXISTS (SELECT 1 FROM cns_participant x WHERE x.etablissement_id = c.etablissement_id \
                           AND x.conseil_id = c.id AND x.user_id = $3) \
               OR EXISTS (SELECT 1 FROM cns_delegation d WHERE d.etablissement_id = c.etablissement_id \
                           AND (d.conseil_id = c.id OR d.serie_id = c.serie_id) AND d.delegue_user_id = $3))"
        };
        let sql = format!("{SELECT_RESUME}{filtre} ORDER BY c.debut DESC, cl.code LIMIT 500");
        let mut q = sqlx::query_as::<_, LigneResume>(&sql).bind(etab).bind(&fuseau);
        if !peut_planifier {
            q = q.bind(actor);
        }
        let conseils = q.fetch_all(&mut *tx).await.map_err(db)?;
        let (mut classes, mut periodes, mut salles) = (Vec::new(), Vec::new(), Vec::new());
        if peut_planifier {
            classes = sqlx::query_as(
                "SELECT c.id, c.code FROM ent_classe c JOIN ent_annee_scolaire a ON a.id = c.annee_id \
                    AND a.etablissement_id = c.etablissement_id \
                  WHERE c.etablissement_id = $1 AND a.courante AND c.archivee_le IS NULL ORDER BY c.code",
            )
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            periodes = sqlx::query_as(
                "SELECT p.id, p.libelle FROM ent_periode p JOIN ent_annee_scolaire a ON a.id = p.annee_id \
                    AND a.etablissement_id = p.etablissement_id \
                  WHERE p.etablissement_id = $1 AND a.courante ORDER BY p.date_debut, p.libelle",
            )
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            salles = sqlx::query_as(
                "SELECT id, libelle FROM ent_salle WHERE etablissement_id = $1 AND actif ORDER BY libelle",
            )
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        }
        drop(tx);
        let series_passees = if peut_planifier { self.cns_series_passees(etab).await? } else { Vec::new() };
        let personnel = if peut_planifier { self.cns_personnel(etab).await? } else { Vec::new() };
        let mentions = if peut_parametrer { self.cns_mentions(etab).await? } else { Vec::new() };
        Ok(AccueilConseilsDto {
            conseils: conseils.into_iter().map(Into::into).collect(),
            peut_planifier,
            peut_parametrer,
            classes: choix(classes),
            periodes: choix(periodes),
            salles: choix(salles),
            personnel,
            mentions,
            series_passees: choix(series_passees),
        })
    }

    /// Fiche d'un conseil : participants, et élèves pour les seuls acteurs.
    pub async fn conseil_fiche_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<FicheConseilDto, EntDbError> {
        let peut_planifier = self.cns_peut(etab, actor, role, Action::ConseilsPlanifier).await?;
        let peut_deleguer = self.cns_peut(etab, actor, role, Action::ConseilsDeleguer).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        // `lit_les_eleves` : les acteurs, et le secrétaire de séance (il émarge et rédige) même s'il n'enseigne pas à la
        // classe ; lui ne lit ni ne dépose d'avis.
        let (acteur, preside, lit_les_eleves) = match self
            .exiger_acteur_du_conseil(&mut tx, etab, actor, role, id, maintenant)
            .await
        {
            Ok((_, preside)) => (true, preside, true),
            Err(EntDbError::Forbidden) => {
                match self.exiger_seance(&mut tx, etab, actor, role, id, false, maintenant).await {
                    Ok(_) => (false, false, true),
                    Err(EntDbError::Forbidden) if peut_planifier => (false, false, false),
                    Err(e) => return Err(e),
                }
            }
            Err(e) => return Err(e),
        };
        let fuseau = structure::fuseau(&mut tx, etab).await?;
        let resume: LigneResume = sqlx::query_as(&format!("{SELECT_RESUME} AND c.id = $3"))
            .bind(etab)
            .bind(&fuseau)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        let (classe_id, periode_id, designe, serie, secretaire_id, secretaire): (
            Uuid,
            Uuid,
            Uuid,
            Option<Uuid>,
            Option<Uuid>,
            Option<String>,
        ) = sqlx::query_as(
            "SELECT c.classe_id, c.periode_id, c.president_user_id, c.serie_id, c.secretaire_user_id, u.display_name \
               FROM cns_conseil c LEFT JOIN ent_user u ON u.id = c.secretaire_user_id \
              WHERE c.etablissement_id = $1 AND c.id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let (rouvert_jusqu_au, rouvert_eleves): (Option<String>, Vec<Uuid>) = sqlx::query_as(
            "SELECT to_char(rouvert_jusqu_au AT TIME ZONE 'Europe/Paris', 'DD/MM/YYYY à HH24:MI'), rouvert_eleves \
               FROM cns_conseil WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let president =
            crate::conseils_b2::president_a(&mut tx, etab, id, designe, serie, maintenant).await?;
        let (president_nom,): (String,) = sqlx::query_as("SELECT display_name FROM ent_user WHERE id = $1")
            .bind(president)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let participants: Vec<(Uuid, String, String, String, bool)> = sqlx::query_as(
            "SELECT p.user_id, u.display_name, p.role, p.presence, p.confidentialite_le IS NOT NULL FROM cns_participant p \
               JOIN ent_user u ON u.id = p.user_id \
              WHERE p.etablissement_id = $1 AND p.conseil_id = $2 ORDER BY u.display_name, p.role",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut eleves: Vec<(Uuid, String)> = Vec::new();
        if lit_les_eleves {
            let jour = crate::conseils_b1::date_arret(&mut tx, etab, periode_id, classe_id)
                .await?
                .unwrap_or_else(|| resume.debut.date_naive());
            eleves = sqlx::query_as(
                "SELECT e.id, e.nom || ' ' || e.prenom FROM ent_eleve e WHERE e.etablissement_id = $1 AND EXISTS ( \
                    SELECT 1 FROM ent_affectation a WHERE a.etablissement_id = $1 AND a.eleve_id = e.id AND a.classe_id = $2 \
                       AND a.date_debut <= $3 AND (a.date_fin IS NULL OR a.date_fin >= $3)) \
                  ORDER BY e.nom, e.prenom, e.id",
            )
            .bind(etab)
            .bind(classe_id)
            .bind(jour)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        }
        // Le conseil porte sur une période de l'année, la moyenne se calcule sur la période de notes qui la sert.
        let periode_de_notes: Option<Uuid> = sqlx::query_scalar(
            "SELECT n.id FROM ent_note_periode n WHERE n.etablissement_id = $1 \
                AND ent_periode_de_note_pour_classe($1, n.id, $2) = $3 \
              ORDER BY (n.periode_id = $3) DESC, n.date_debut LIMIT 1",
        )
        .bind(etab)
        .bind(classe_id)
        .bind(periode_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        // BUL-463 : élèves délégués, ou dont un parent est délégué à ce conseil.
        let concernes: Vec<Uuid> = sqlx::query_scalar(
            "SELECT c.eleve_id FROM cns_participant p \
               JOIN ent_eleve_compte c ON c.etablissement_id = p.etablissement_id AND c.user_id = p.user_id \
              WHERE p.etablissement_id = $1 AND p.conseil_id = $2 AND p.role = 'delegue_eleves' \
             UNION SELECT l.eleve_id FROM cns_participant p \
               JOIN ent_eleve_lien_famille l ON l.etablissement_id = p.etablissement_id \
               LEFT JOIN ent_personne pe ON pe.etablissement_id = l.etablissement_id AND pe.id = l.personne_id \
              WHERE p.etablissement_id = $1 AND p.conseil_id = $2 AND p.role = 'delegue_parents' \
                AND (l.user_id = p.user_id OR pe.user_id = p.user_id)",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        drop(tx);
        let mut lignes = Vec::new();
        let mut plus_basses: std::collections::HashMap<Uuid, f64> = Default::default();
        if let Some(periode_de_notes) = periode_de_notes.filter(|_| !eleves.is_empty()) {
            let calc = self.eva_calculer_classe(etab, classe_id, periode_de_notes, true).await?;
            let ids: Vec<Uuid> = eleves.iter().map(|e| e.0).collect();
            let compteurs = self
                .eva_compteurs_vs(etab, &ids, calc.periode.date_debut, calc.periode.date_fin)
                .await?;
            for (eleve_id, nom) in eleves.drain(..) {
                let (absences, absences_non_justifiees, retards) =
                    compteurs.get(&eleve_id).copied().unwrap_or_default();
                if let Some(m) = calc
                    .matieres
                    .iter()
                    .filter_map(|m| calc.moyennes.get(&(eleve_id, m.0)).map(|x| x.valeur()))
                    .reduce(f64::min)
                {
                    plus_basses.insert(eleve_id, m);
                }
                lignes.push(EleveConseilDto {
                    mentions_proposees: Vec::new(),
                    delegue_concerne: false,
                    eleve_id,
                    nom,
                    moyenne_generale: calc.generales.get(&eleve_id).map(|x| x.valeur()),
                    absences,
                    absences_non_justifiees,
                    retards,
                });
            }
        }
        lignes.extend(eleves.into_iter().map(|(eleve_id, nom)| EleveConseilDto {
            mentions_proposees: Vec::new(),
            delegue_concerne: false,
            eleve_id,
            nom,
            moyenne_generale: None,
            absences: 0,
            absences_non_justifiees: 0,
            retards: 0,
        }));
        self.cns_assurer_mentions(etab, maintenant).await?;
        let mentions = self.cns_mentions(etab).await?;
        for l in &mut lignes {
            l.delegue_concerne = concernes.contains(&l.eleve_id);
            l.mentions_proposees = mentions_proposees(
                &mentions,
                l.moyenne_generale,
                plus_basses.get(&l.eleve_id).copied(),
                l.absences_non_justifiees,
            );
        }
        let personnel = if peut_planifier || peut_deleguer {
            self.cns_personnel(etab).await?
        } else {
            Vec::new()
        };
        let mut conseil: ConseilResumeDto = resume.into();
        conseil.president = president_nom;
        Ok(FicheConseilDto {
            conseil,
            classe_id,
            periode_id,
            periode_de_notes_id: periode_de_notes,
            president_user_id: president,
            secretaire,
            participants: participants
                .into_iter()
                .map(|(user_id, nom, role, presence, confidentialite_acceptee)| ParticipantNommeDto {
                    user_id,
                    nom,
                    role,
                    presence,
                    confidentialite_acceptee,
                })
                .collect(),
            eleves: lignes,
            mentions,
            personnel,
            peut_planifier,
            peut_deleguer,
            peut_preparer: acteur,
            rouvert_jusqu_au,
            rouvert_eleves,
            preside,
            secretaire_de_seance: secretaire_id == Some(actor),
            moi: actor,
        })
    }
}

/// EVA-208 : les distinctions dont **toutes** les conditions réglées sont remplies. Sans règle ou sans donnée, rien.
pub(crate) fn mentions_proposees(
    mentions: &[MentionTypeDto],
    generale: Option<f64>,
    plus_basse: Option<f64>,
    absences_non_justifiees: i64,
) -> Vec<Uuid> {
    let Some(generale) = generale else {
        return Vec::new();
    };
    mentions
        .iter()
        .filter(|m| {
            !m.archivee
                && m.nature == "distinction"
                && (m.regle_moyenne_min.is_some() || m.regle_aucune_sous.is_some() || m.regle_absences_nj_max.is_some())
                && m.regle_moyenne_min.is_none_or(|x| generale >= x)
                && m.regle_aucune_sous.is_none_or(|x| plus_basse.is_some_and(|p| p >= x))
                && m.regle_absences_nj_max.is_none_or(|x| absences_non_justifiees <= i64::from(x))
        })
        .map(|m| m.id)
        .collect()
}

/// EVA-209 : les signaux d'un élève « à regarder ». Des faits chiffrés, pas un jugement.
pub(crate) fn alertes_du_dossier(
    r: &ReglageAlertesDto,
    generale: Option<f64>,
    precedente: Option<f64>,
    moyennes_matieres: &[f64],
    absences_non_justifiees: i64,
) -> Vec<String> {
    let mut a = Vec::new();
    if generale.is_some_and(|m| m < r.moyenne_sous) {
        a.push(format!("Moyenne générale sous {}", r.moyenne_sous));
    }
    if let (Some(m), Some(p)) = (generale, precedente) {
        if r.baisse > 0.0 && p - m >= r.baisse {
            a.push(format!("Moyenne générale en baisse de {} points ou plus", r.baisse));
        }
    }
    let faibles = moyennes_matieres.iter().filter(|m| **m < r.matiere_sous).count();
    if r.nb_matieres > 0 && faibles >= r.nb_matieres as usize {
        a.push(format!("{faibles} matières sous {}", r.matiere_sous));
    }
    if r.absences_nj > 0 && absences_non_justifiees >= i64::from(r.absences_nj) {
        a.push(format!("{absences_non_justifiees} demi-journées d'absence non justifiées"));
    }
    a
}

async fn reglage_alertes_tx(conn: &mut sqlx::PgConnection, etab: Uuid) -> Result<ReglageAlertesDto, EntDbError> {
    let l: Option<(f64, f64, f64, i16, i16)> = sqlx::query_as(
        "SELECT moyenne_sous::float8, baisse::float8, matiere_sous::float8, nb_matieres, absences_nj \
           FROM cns_reglage_alertes WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    Ok(l.map_or_else(ReglageAlertesDto::default, |(moyenne_sous, baisse, matiere_sous, nb_matieres, absences_nj)| {
        ReglageAlertesDto { moyenne_sous, baisse, matiere_sous, nb_matieres, absences_nj }
    }))
}

impl PgEnt {
    pub async fn cns_reglage_alertes_a(&self, etab: Uuid, actor: Uuid, role: &str) -> Result<ReglageAlertesDto, EntDbError> {
        if !self.cns_peut(etab, actor, role, Action::ConseilsParametrer).await? {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        reglage_alertes_tx(&mut tx, etab).await
    }

    pub async fn cns_regler_alertes_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        r: &ReglageAlertesDto,
    ) -> Result<ReglageAlertesDto, EntDbError> {
        if !self.cns_peut(etab, actor, role, Action::ConseilsParametrer).await? {
            return Err(EntDbError::Forbidden);
        }
        let notes = [r.moyenne_sous, r.baisse, r.matiere_sous];
        if notes.iter().any(|x| !(0.0..=20.0).contains(x)) || !(0..=30).contains(&r.nb_matieres) || !(0..=200).contains(&r.absences_nj) {
            return Err(crate::internat_nuit::refus("seuils hors limites (notes de 0 à 20, 30 matières, 200 demi-journées au plus)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        sqlx::query(
            "INSERT INTO cns_reglage_alertes (etablissement_id, moyenne_sous, baisse, matiere_sous, nb_matieres, absences_nj, modifie_par) \
             VALUES ($1, $2::numeric, $3::numeric, $4::numeric, $5, $6, $7) \
             ON CONFLICT (etablissement_id) DO UPDATE SET moyenne_sous = EXCLUDED.moyenne_sous, baisse = EXCLUDED.baisse, \
                 matiere_sous = EXCLUDED.matiere_sous, nb_matieres = EXCLUDED.nb_matieres, absences_nj = EXCLUDED.absences_nj, \
                 modifie_par = EXCLUDED.modifie_par, modifie_le = now()",
        )
        .bind(etab)
        .bind(r.moyenne_sous)
        .bind(r.baisse)
        .bind(r.matiere_sous)
        .bind(r.nb_matieres)
        .bind(r.absences_nj)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(*r)
    }

    /// BUL-120 : le dossier d'un élève de la classe, pour les acteurs du conseil seulement.
    pub async fn conseil_dossier_eleve_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        conseil: Uuid,
        eleve: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<DossierEleveDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let (c, _) = self
            .exiger_acteur_du_conseil(&mut tx, etab, actor, role, conseil, maintenant)
            .await?;
        Self::exiger_eleve_de_la_classe(&mut tx, etab, &c, eleve).await?;
        let periodes: Vec<(Uuid, bool)> = sqlx::query_as(
            "SELECT n.id, ent_periode_de_note_pour_classe($1, n.id, $2) = $3 FROM ent_note_periode n \
              WHERE n.etablissement_id = $1 AND n.date_debut <= (SELECT date_fin FROM ent_periode WHERE id = $3) \
                AND n.date_debut >= (SELECT a.date_debut FROM ent_periode p JOIN ent_annee_scolaire a ON a.id = p.annee_id WHERE p.id = $3) \
              ORDER BY n.date_debut DESC, (n.periode_id = $3) DESC",
        )
        .bind(etab)
        .bind(c.classe_id)
        .bind(c.periode_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        // Les mentions des conseils précédents (tenus ou clos), examens arrêtés seulement.
        let passees: Vec<(String, Option<String>, Vec<String>)> = sqlx::query_as(
            "SELECT p.libelle, x.appreciation_conseil, \
                    ARRAY(SELECT t.libelle FROM cns_examen_mention m \
                            JOIN cns_mention_type t ON t.id = m.mention_type_id AND t.etablissement_id = m.etablissement_id \
                           WHERE m.etablissement_id = x.etablissement_id AND m.examen_id = x.id ORDER BY t.ordre, t.libelle) \
               FROM cns_examen x \
               JOIN cns_conseil k ON k.id = x.conseil_id AND k.etablissement_id = x.etablissement_id \
               JOIN ent_periode p ON p.id = k.periode_id \
              WHERE x.etablissement_id = $1 AND x.eleve_id = $2 AND x.conseil_id <> $3 AND x.etat = 'arrete' \
                AND k.etat IN ('tenu', 'clos') AND k.debut < $4 ORDER BY k.debut DESC LIMIT 6",
        )
        .bind(etab)
        .bind(eleve)
        .bind(conseil)
        .bind(c.debut)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let courante = periodes.iter().position(|p| p.1).map(|i| periodes[i].0);
        let precedente = periodes
            .iter()
            .skip_while(|p| !p.1)
            .find(|p| !p.1)
            .map(|p| p.0);
        let (syntheses, apprs): (Vec<(Uuid, String)>, Vec<(Uuid, Option<Uuid>, String)>) = match courante {
            Some(n) => (
                sqlx::query_as(
                    "SELECT s.matiere_id, n.libelle FROM cmp_synthese s \
                       JOIN ref_cmp_echelle_niveau n ON n.id = s.niveau_id \
                      WHERE s.etablissement_id = $1 AND s.periode_id = $2 AND s.eleve_id = $3 AND s.statut = 'valide'",
                )
                .bind(etab)
                .bind(n)
                .bind(eleve)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?,
                sqlx::query_as(crate::evaluations_bulletin::APPRECIATIONS_DU_BULLETIN)
                    .bind(etab)
                    .bind(n)
                    .bind(vec![eleve])
                    .bind(c.classe_id)
                    .fetch_all(&mut *tx)
                    .await
                    .map_err(db)?,
            ),
            None => Default::default(),
        };
        let voeux: Vec<String> = sqlx::query_scalar(
            "SELECT fi.libelle FROM ent_voeu_inscription v \
               JOIN ent_filiere fi ON fi.etablissement_id = v.etablissement_id AND fi.id = v.filiere_id \
              WHERE v.etablissement_id = $1 AND v.eleve_id = $2 \
                AND v.annee_scolaire = (SELECT max(annee_scolaire) FROM ent_voeu_inscription \
                                         WHERE etablissement_id = $1 AND eleve_id = $2) \
              ORDER BY v.rang",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let reglage = reglage_alertes_tx(&mut tx, etab).await?;
        drop(tx);
        let mut dossier = DossierEleveDto {
            voeux,
            eleve_id: eleve,
            moyenne_generale: None,
            moyenne_precedente: None,
            matieres: Vec::new(),
            sans_appreciation: 0,
            mentions_passees: passees
                .into_iter()
                .map(|(periode, appreciation, mentions)| MentionPasseeDto { periode, mentions, appreciation })
                .collect(),
            alertes: Vec::new(),
        };
        let mut absences_nj = 0;
        if let Some(n) = courante {
            let calc = self.eva_calculer_classe(etab, c.classe_id, n, true).await?;
            let avant = match precedente {
                Some(p) => Some(self.eva_calculer_classe(etab, c.classe_id, p, true).await?),
                None => None,
            };
            dossier.moyenne_generale = calc.generales.get(&eleve).map(|x| x.valeur());
            dossier.moyenne_precedente = avant.as_ref().and_then(|a| a.generales.get(&eleve)).map(|x| x.valeur());
            for (m, libelle, _, _) in &calc.matieres {
                let moyenne = calc.moyennes.get(&(eleve, *m)).map(|x| x.valeur());
                let appreciation = apprs.iter().find(|a| a.1 == Some(*m)).map(|a| a.2.clone());
                let synthese = syntheses.iter().find(|s| s.0 == *m).map(|s| s.1.clone());
                if moyenne.is_none() && appreciation.is_none() && synthese.is_none() {
                    continue;
                }
                if moyenne.is_some() && appreciation.is_none() {
                    dossier.sans_appreciation += 1;
                }
                let st = calc.stats_matiere.get(m);
                dossier.matieres.push(DossierMatiereDto {
                    matiere: libelle.clone(),
                    moyenne,
                    precedente: avant.as_ref().and_then(|a| a.moyennes.get(&(eleve, *m))).map(|x| x.valeur()),
                    classe: st.map(|s| s.moyenne.valeur()),
                    min: st.map(|s| s.min.valeur()),
                    max: st.map(|s| s.max.valeur()),
                    appreciation,
                    synthese,
                });
            }
            let compteurs = self
                .eva_compteurs_vs(etab, &[eleve], calc.periode.date_debut, calc.periode.date_fin)
                .await?;
            absences_nj = compteurs.get(&eleve).map_or(0, |x| x.1);
        }
        let moyennes: Vec<f64> = dossier.matieres.iter().filter_map(|m| m.moyenne).collect();
        dossier.alertes = alertes_du_dossier(
            &reglage,
            dossier.moyenne_generale,
            dossier.moyenne_precedente,
            &moyennes,
            absences_nj,
        );
        Ok(dossier)
    }
}

#[cfg(test)]
mod tests_regles {
    use super::*;

    #[test]
    fn les_seuils_reglables_commandent_les_signaux() {
        let defaut = ReglageAlertesDto::default();
        assert_eq!(alertes_du_dossier(&defaut, Some(9.0), Some(12.0), &[7.0, 6.0], 4).len(), 4);
        let large = ReglageAlertesDto { moyenne_sous: 0.0, baisse: 0.0, nb_matieres: 0, absences_nj: 0, ..defaut };
        assert!(alertes_du_dossier(&large, Some(9.0), Some(12.0), &[7.0, 6.0], 40).is_empty());
    }

    #[test]
    fn mentions_proposees_seulement_si_toutes_les_regles_passent() {
        let m = |nature: &str, moy, sous, abs| MentionTypeDto {
            id: Uuid::new_v4(),
            code: "c".into(),
            libelle: "l".into(),
            nature: nature.into(),
            imprimee: true,
            ordre: 0,
            regle_moyenne_min: moy,
            regle_aucune_sous: sous,
            regle_absences_nj_max: abs,
            archivee: false,
        };
        let tous = [
            m("distinction", Some(16.0), Some(10.0), Some(2)),
            m("distinction", None, None, None),
            m("mise_en_garde", Some(0.0), None, None),
        ];
        assert_eq!(mentions_proposees(&tous, Some(17.0), Some(11.0), 0), vec![tous[0].id]);
        assert!(mentions_proposees(&tous, Some(17.0), Some(9.0), 0).is_empty());
        assert!(mentions_proposees(&tous, Some(17.0), Some(11.0), 3).is_empty());
        assert!(mentions_proposees(&tous, None, None, 0).is_empty());
    }
}
