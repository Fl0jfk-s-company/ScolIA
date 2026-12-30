//! Enregistrement des cours (socle 33, §12), lot VI8. Le service de captation est derrière le port
//! `ent_visio::enregistrement::ServiceEnregistrement` (aucun service réel encore).
//!
//! * R-VI22 : désactivé par défaut (`ent_visio_reglage`), possible pour les **séances** seulement.
//! * R-VI23 : accord `enregistrement_visio` (socle 18) vérifié pour chaque élève présent ; la captation est une **liste
//!   d'admission** (l'hôte et les élèves avec accord) ; par défaut seuls l'écran et la voix de l'hôte.
//! * R-VI24 : lecture en ligne par le public du cours, effacement à la fin de la période.
//! * CVI-25 : un accord retiré masque l'enregistrement où l'élève a été capté (recalculé à chaque lecture).

use crate::accords::{DemandeVerification, Sujet, Verdict};
use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use domain_eleve::horloge::date_paris;
use domain_eleve::DomainError;
use ent_auth::{Action, Role};
use ent_visio::enregistrement::{DemandeEnregistrement, ServiceEnregistrement};
use ent_visio::regles::nom_media;
use serde::Serialize;
use sqlx::PgConnection;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Enregistrement {
    pub id: Uuid,
    pub session_id: Uuid,
    pub captation: String,
    pub debut: DateTime<Utc>,
    pub fin: Option<DateTime<Utc>>,
    pub publie_le: Option<DateTime<Utc>>,
    pub expire_le: NaiveDate,
}

/// Élève présent au regard de l'accord (VIS-171).
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct AccordPresent {
    pub eleve_id: Uuid,
    pub accord: bool,
}

struct SessionSeance {
    hote: Uuid,
    cle_media: Uuid,
    seance_id: Uuid,
    ouverte: bool,
}

async fn journal_enreg(
    c: &mut PgConnection,
    etab: Uuid,
    enreg: Option<Uuid>,
    acteur: Option<Uuid>,
    action: &str,
    le: DateTime<Utc>,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_visio_enregistrement_journal (etablissement_id, enregistrement_id, acteur_personne_id, action_code, le) \
         VALUES ($1,$2,$3,$4,$5)",
    )
    .bind(etab)
    .bind(enreg)
    .bind(acteur)
    .bind(action)
    .bind(le)
    .execute(c)
    .await
    .map_err(db)?;
    Ok(())
}

async fn session_seance(
    c: &mut PgConnection,
    etab: Uuid,
    session: Uuid,
) -> Result<SessionSeance, EntDbError> {
    let l: Option<(Uuid, Uuid, Uuid, String, bool)> = sqlx::query_as(
        "SELECT s.hote_personne_id, a.cle_media, a.contexte_id, a.contexte, (s.ouverte_le IS NOT NULL AND s.fermee_le IS NULL) \
           FROM ent_visio_session s JOIN ent_visio_salle a ON a.etablissement_id = s.etablissement_id AND a.id = s.salle_id \
          WHERE s.etablissement_id = $1 AND s.id = $2",
    )
    .bind(etab)
    .bind(session)
    .fetch_optional(c)
    .await
    .map_err(db)?;
    let (hote, cle_media, seance_id, contexte, ouverte) =
        l.ok_or(EntDbError::Domain(DomainError::NotFound))?;
    if contexte != "seance" {
        return Err(refus("l'enregistrement n'existe que pour les cours"));
    }
    Ok(SessionSeance {
        hote,
        cle_media,
        seance_id,
        ouverte,
    })
}

/// Élèves présents (entrés, pas sortis) dans la session.
async fn eleves_presents(
    c: &mut PgConnection,
    etab: Uuid,
    session: Uuid,
) -> Result<Vec<(Uuid, Uuid)>, EntDbError> {
    sqlx::query_as(
        "SELECT DISTINCT ec.eleve_id, p.personne_id FROM ent_visio_participation p \
           JOIN ent_eleve_compte ec ON ec.etablissement_id = p.etablissement_id AND ec.user_id = p.personne_id \
          WHERE p.etablissement_id = $1 AND p.session_id = $2 AND p.sortie_le IS NULL AND p.exclu_par IS NULL",
    )
    .bind(etab)
    .bind(session)
    .fetch_all(c)
    .await
    .map_err(db)
}

/// Public du cours à la date : professeur ou remplaçant de la séance, élèves de sa classe.
async fn du_public(
    c: &mut PgConnection,
    etab: Uuid,
    seance: Uuid,
    personne: Uuid,
) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_edt_seance s WHERE s.etablissement_id = $1 AND s.id = $2 AND \
             (s.prof_user_id = $3 OR s.remplacant_user_id = $3 OR EXISTS (SELECT 1 FROM ent_eleve_compte ec \
                 JOIN ent_affectation f ON f.etablissement_id = ec.etablissement_id AND f.eleve_id = ec.eleve_id \
                 WHERE ec.etablissement_id = $1 AND ec.user_id = $3 AND f.classe_id = s.classe_id \
                   AND f.date_debut <= s.jour AND (f.date_fin IS NULL OR f.date_fin >= s.jour))))",
    )
    .bind(etab)
    .bind(seance)
    .bind(personne)
    .fetch_one(c)
    .await
    .map_err(db)
}

impl PgEnt {
    async fn visio_accords(
        &self,
        etab: Uuid,
        eleves: &[Uuid],
        jour: NaiveDate,
    ) -> Vec<(Uuid, Verdict)> {
        if eleves.is_empty() {
            return Vec::new();
        }
        self.accords_verifier(
            etab,
            &DemandeVerification {
                sujets: eleves.iter().map(|e| Sujet::Eleve(*e)).collect(),
                objet_code: "enregistrement_visio".into(),
                usage_code: "cours_enregistre_classe".into(),
                jour: Some(jour),
            },
        )
        .await
        .into_iter()
        .filter_map(|v| match v.sujet {
            Sujet::Eleve(e) => Some((e, v.verdict)),
            _ => None,
        })
        .collect()
    }

    /// VIS-170 : la direction autorise (ou interdit) l'enregistrement des cours (S-3305).
    pub async fn visio_enregistrement_autoriser_a(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        permis: bool,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, acteur, role, Action::VisioParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_visio_reglage (etablissement_id, enregistrement_cours_permis) VALUES ($1,$2) \
             ON CONFLICT (etablissement_id) DO UPDATE SET enregistrement_cours_permis = EXCLUDED.enregistrement_cours_permis, updated_at = now()",
        )
        .bind(etab)
        .bind(permis)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journal_enreg(
            &mut tx,
            etab,
            None,
            Some(acteur),
            "autorisation",
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)
    }

    /// Hôte de la session, avec le droit d'enregistrer et l'établissement qui l'a permis.
    async fn visio_exiger_hote_enregistreur(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        session: Uuid,
    ) -> Result<SessionSeance, EntDbError> {
        self.fin_exiger(etab, acteur, role, Action::VisioEnregistrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = session_seance(&mut tx, etab, session).await?;
        if s.hote != acteur {
            return Err(EntDbError::Domain(DomainError::NotFound));
        }
        let permis: Option<bool> = sqlx::query_scalar(
            "SELECT enregistrement_cours_permis FROM ent_visio_reglage WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        if permis != Some(true) {
            return Err(refus(
                "l'enregistrement des cours n'est pas autorisé par l'établissement",
            ));
        }
        Ok(s)
    }

    /// VIS-171 : élèves présents et état de leur accord.
    pub async fn visio_enregistrement_accords_a(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        session: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<AccordPresent>, EntDbError> {
        self.visio_exiger_hote_enregistreur(etab, acteur, role, session)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let presents = eleves_presents(&mut tx, etab, session).await?;
        tx.commit().await.map_err(db)?;
        let ids: Vec<Uuid> = presents.iter().map(|p| p.0).collect();
        Ok(self
            .visio_accords(etab, &ids, date_paris(maintenant))
            .await
            .into_iter()
            .map(|(eleve_id, v)| AccordPresent {
                eleve_id,
                accord: v == Verdict::Autorise,
            })
            .collect())
    }

    /// VIS-172, VIS-173 : démarrer. `salle_entiere` faux (défaut) : seuls l'écran et la voix de l'hôte. L'annonce et
    /// l'indicateur permanent relèvent de l'écran ; `annonce_faite` en est l'engagement de l'hôte.
    #[allow(clippy::too_many_arguments)]
    pub async fn visio_enregistrement_demarrer_a(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        session: Uuid,
        salle_entiere: bool,
        annonce_faite: bool,
        service: &(dyn ServiceEnregistrement + Sync),
        maintenant: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        let s = self
            .visio_exiger_hote_enregistreur(etab, acteur, role, session)
            .await?;
        if !annonce_faite {
            return Err(conflit(
                "annoncez l'enregistrement à la classe avant de le démarrer",
            ));
        }
        if !s.ouverte {
            return Err(conflit("la session n'est pas ouverte"));
        }
        let jour = date_paris(maintenant);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let presents = eleves_presents(&mut tx, etab, session).await?;
        // Fin de la période en cours (R-VI24) ; sans période déclarée, 90 jours.
        let fin_periode: Option<NaiveDate> = sqlx::query_scalar(
            "SELECT min(p.date_fin) FROM ent_periode p JOIN ent_edt_seance e ON e.etablissement_id = p.etablissement_id AND e.id = $2 \
              LEFT JOIN ent_classe c ON c.etablissement_id = e.etablissement_id AND c.id = e.classe_id \
              WHERE p.etablissement_id = $1 AND p.annee_id = e.annee_id AND p.date_debut <= $3 AND p.date_fin >= $3 \
                AND (p.niveau_id IS NULL OR p.niveau_id = c.niveau_id)",
        )
        .bind(etab)
        .bind(s.seance_id)
        .bind(jour)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let ids: Vec<Uuid> = presents.iter().map(|p| p.0).collect();
        let verdicts = self.visio_accords(etab, &ids, jour).await;
        let autorise = |e: Uuid| {
            verdicts
                .iter()
                .any(|(x, v)| *x == e && *v == Verdict::Autorise)
        };
        let statuts: Vec<(Uuid, &str)> = presents
            .iter()
            .map(|(e, _)| {
                let statut = match (autorise(*e), salle_entiere) {
                    (false, _)
                        if verdicts
                            .iter()
                            .any(|(x, v)| x == e && *v == Verdict::Refuse) =>
                    {
                        "refus"
                    }
                    (false, _) => "sans_accord",
                    (true, true) => "capte",
                    (true, false) => "hors_captation",
                };
                (*e, statut)
            })
            .collect();
        let mut identites = vec![s.hote];
        if salle_entiere {
            identites.extend(
                presents
                    .iter()
                    .filter(|(e, _)| autorise(*e))
                    .map(|(_, u)| *u),
            );
        }
        let id = Uuid::new_v4();
        let captation = if salle_entiere {
            "salle_accords"
        } else {
            "ecran_voix_hote"
        };
        let reference = service
            .demarrer(&DemandeEnregistrement {
                enregistrement_id: id,
                salle: nom_media(s.cle_media),
                ecran_et_voix_hote_seulement: !salle_entiere,
                identites_captees: identites,
            })
            .map_err(|_| conflit("le service d'enregistrement est indisponible"))?;
        let ecrit: Result<(), EntDbError> = async {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            sqlx::query(
                "INSERT INTO ent_visio_enregistrement (id, etablissement_id, session_id, captation, demarre_par, debut, reference_service, expire_le) \
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
            )
            .bind(id)
            .bind(etab)
            .bind(session)
            .bind(captation)
            .bind(acteur)
            .bind(maintenant)
            .bind(&reference)
            .bind(fin_periode.unwrap_or(jour + Duration::days(90)))
            .execute(&mut *tx)
            .await
            .map_err(|e| match &e {
                sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => conflit("un enregistrement est déjà en cours"),
                _ => db(e),
            })?;
            for (eleve, statut) in &statuts {
                sqlx::query(
                    "INSERT INTO ent_visio_enregistrement_eleve (etablissement_id, enregistrement_id, eleve_id, statut) VALUES ($1,$2,$3,$4)",
                )
                .bind(etab)
                .bind(id)
                .bind(eleve)
                .bind(statut)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
            journal_enreg(&mut tx, etab, Some(id), Some(acteur), "debut", maintenant).await?;
            tx.commit().await.map_err(db)
        }
        .await;
        if ecrit.is_err() {
            // Rien en base : la captation ne doit pas continuer, ni son fichier rester.
            if let Ok(objet) = service.arreter(&reference) {
                let _ = service.effacer(&objet.cle_objet);
            }
        }
        ecrit.map(|()| id)
    }

    /// Ligne non effacée (verrouillage non nécessaire : chaque écriture est conditionnelle).
    async fn visio_enreg(
        &self,
        etab: Uuid,
        id: Uuid,
    ) -> Result<
        (
            Enregistrement,
            Uuid,
            String,
            Option<String>,
            Option<DateTime<Utc>>,
        ),
        EntDbError,
    > {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e: Option<Enregistrement> = sqlx::query_as(
            "SELECT id, session_id, captation, debut, fin, publie_le, expire_le FROM ent_visio_enregistrement \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let e = e.ok_or(EntDbError::Domain(DomainError::NotFound))?;
        let (par, reference, cle, retire): (Uuid, String, Option<String>, Option<DateTime<Utc>>) = sqlx::query_as(
            "SELECT demarre_par, reference_service, cle_objet, retire_le FROM ent_visio_enregistrement WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok((e, par, reference, cle, retire))
    }

    /// Arrêter (l'hôte, même si l'autorisation a été retirée entre-temps).
    pub async fn visio_enregistrement_arreter_a(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        service: &(dyn ServiceEnregistrement + Sync),
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, acteur, role, Action::VisioEnregistrer)
            .await?;
        let (e, par, reference, _, _) = self.visio_enreg(etab, id).await?;
        if par != acteur {
            return Err(EntDbError::Domain(DomainError::NotFound));
        }
        if e.fin.is_some() {
            return Err(conflit("cet enregistrement est déjà arrêté"));
        }
        let objet = service
            .arreter(&reference)
            .map_err(|_| conflit("le service d'enregistrement est indisponible"))?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "UPDATE ent_visio_enregistrement SET fin = GREATEST($3, debut), cle_objet = $4, octets = $5, updated_at = $3 \
              WHERE etablissement_id = $1 AND id = $2 AND fin IS NULL",
        )
        .bind(etab)
        .bind(id)
        .bind(maintenant)
        .bind(&objet.cle_objet)
        .bind(objet.octets)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journal_enreg(&mut tx, etab, Some(id), Some(acteur), "fin", maintenant).await?;
        tx.commit().await.map_err(db)
    }

    /// VIS-174 : publier au public du cours (lecture en ligne seulement).
    pub async fn visio_enregistrement_publier_a(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, acteur, role, Action::VisioEnregistrer)
            .await?;
        let (e, par, _, _, retire) = self.visio_enreg(etab, id).await?;
        if par != acteur {
            return Err(EntDbError::Domain(DomainError::NotFound));
        }
        if e.fin.is_none() || retire.is_some() || e.expire_le < date_paris(maintenant) {
            return Err(conflit(
                "seul un enregistrement terminé, ni retiré ni expiré, se publie",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("UPDATE ent_visio_enregistrement SET publie_le = COALESCE(publie_le, $3), updated_at = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journal_enreg(
            &mut tx,
            etab,
            Some(id),
            Some(acteur),
            "publication",
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)
    }

    /// VIS-176 : consulter. L'hôte toujours ; le public du cours si publié, non expiré, et tous les élèves captés ont
    /// toujours leur accord (CVI-25). Sinon « introuvable ». Aucun lien de lecture n'est émis tant qu'il n'y a pas de
    /// service réel.
    pub async fn visio_enregistrement_voir_a(
        &self,
        etab: Uuid,
        acteur: Uuid,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<Enregistrement, EntDbError> {
        let introuvable = || EntDbError::Domain(DomainError::NotFound);
        let (e, par, _, _, retire) = self.visio_enreg(etab, id).await?;
        if retire.is_some() || e.expire_le < date_paris(maintenant) {
            return Err(introuvable());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if par != acteur {
            let s = session_seance(&mut tx, etab, e.session_id).await?;
            if e.publie_le.is_none() || !du_public(&mut tx, etab, s.seance_id, acteur).await? {
                return Err(introuvable());
            }
            let captes: Vec<Uuid> = sqlx::query_scalar(
                "SELECT eleve_id FROM ent_visio_enregistrement_eleve WHERE etablissement_id = $1 AND enregistrement_id = $2 AND statut = 'capte'",
            )
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            if self
                .visio_accords(etab, &captes, date_paris(maintenant))
                .await
                .iter()
                .any(|(_, v)| *v != Verdict::Autorise)
            {
                return Err(introuvable());
            }
        }
        journal_enreg(&mut tx, etab, Some(id), Some(acteur), "lecture", maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(e)
    }

    /// VIS-175 : retirer (hôte ou direction) : masqué aussitôt, objet effacé ; l'effacement échoué sera repris par la purge.
    pub async fn visio_enregistrement_retirer_a(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        motif: &str,
        service: &(dyn ServiceEnregistrement + Sync),
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        if !matches!(motif, "retrait_accord" | "erreur" | "autre") {
            return Err(EntDbError::SaisieInvalide("motif inconnu"));
        }
        let (e, par, _, cle, _) = self.visio_enreg(etab, id).await?;
        let direction = Role::parse(role) == Some(Role::Direction)
            && self
                .a_action_etablissement(etab, acteur, role, Action::VisioParametrer)
                .await?;
        if par != acteur && !direction {
            return Err(EntDbError::Domain(DomainError::NotFound));
        }
        if e.fin.is_none() {
            return Err(conflit("arrêtez l'enregistrement avant de le retirer"));
        }
        let efface = cle.as_deref().is_none_or(|c| service.effacer(c).is_ok());
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "UPDATE ent_visio_enregistrement SET retire_le = COALESCE(retire_le, $3), retire_motif_code = COALESCE(retire_motif_code, $4), \
               efface_le = CASE WHEN $5 THEN COALESCE(efface_le, $3) ELSE efface_le END, updated_at = $3 \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(maintenant)
        .bind(motif)
        .bind(efface)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journal_enreg(&mut tx, etab, Some(id), Some(acteur), "retrait", maintenant).await?;
        tx.commit().await.map_err(db)
    }

    /// La salle a fermé (horaire, départ de l'hôte) sans que l'enregistrement soit arrêté : la captation s'arrête, sinon
    /// ni la publication ni l'effacement ne deviendraient jamais possibles. Sans service, la ligne reste à traiter.
    async fn visio_enregistrements_arreter_orphelins(
        &self,
        etab: Uuid,
        service: Option<&(dyn ServiceEnregistrement + Sync)>,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let Some(service) = service else {
            return Ok(());
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let orphelins: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT e.id, e.reference_service FROM ent_visio_enregistrement e JOIN ent_visio_session s \
                 ON s.etablissement_id = e.etablissement_id AND s.id = e.session_id \
              WHERE e.etablissement_id = $1 AND e.fin IS NULL AND s.fermee_le IS NOT NULL ORDER BY e.debut LIMIT 500",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        for (id, reference) in orphelins {
            let Ok(objet) = service.arreter(&reference) else {
                tracing::warn!(%etab, enregistrement = %id, "visio : captation à arrêter");
                continue;
            };
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            sqlx::query(
                "UPDATE ent_visio_enregistrement SET fin = GREATEST($3, debut), cle_objet = $4, octets = $5, updated_at = $3 \
                  WHERE etablissement_id = $1 AND id = $2 AND fin IS NULL",
            )
            .bind(etab)
            .bind(id)
            .bind(maintenant)
            .bind(&objet.cle_objet)
            .bind(objet.octets)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            journal_enreg(&mut tx, etab, Some(id), None, "fin", maintenant).await?;
            tx.commit().await.map_err(db)?;
        }
        Ok(())
    }

    /// Effacement des enregistrements expirés ou retirés (R-VI24). Rend (effacés, restants).
    pub(crate) async fn visio_enregistrements_purger(
        &self,
        etab: Uuid,
        service: Option<&(dyn ServiceEnregistrement + Sync)>,
        maintenant: DateTime<Utc>,
    ) -> Result<(u64, u64), EntDbError> {
        self.visio_enregistrements_arreter_orphelins(etab, service, maintenant)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a_effacer: Vec<(Uuid, Option<String>)> = sqlx::query_as(
            "SELECT id, cle_objet FROM ent_visio_enregistrement WHERE etablissement_id = $1 AND efface_le IS NULL AND fin IS NOT NULL \
                AND (expire_le < $2 OR retire_le IS NOT NULL) ORDER BY expire_le LIMIT 500",
        )
        .bind(etab)
        .bind(date_paris(maintenant))
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let (mut effaces, mut restants) = (0, 0);
        for (id, cle) in a_effacer {
            let ok = match (cle.as_deref(), service) {
                (None, _) => true,
                (Some(c), Some(s)) => s.effacer(c).is_ok(),
                (Some(_), None) => false,
            };
            if !ok {
                restants += 1;
                continue;
            }
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            sqlx::query("UPDATE ent_visio_enregistrement SET efface_le = $3, updated_at = $3 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .bind(maintenant)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            journal_enreg(&mut tx, etab, Some(id), None, "effacement", maintenant).await?;
            tx.commit().await.map_err(db)?;
            effaces += 1;
        }
        Ok((effaces, restants))
    }
}
