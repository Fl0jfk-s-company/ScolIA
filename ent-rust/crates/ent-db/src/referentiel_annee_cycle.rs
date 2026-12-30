//! Socle 5, lot S8 : ouverture programmée (STR-16, 17), annulation d'ouverture (STR-95), réouverture temporaire
//! d'une année clôturée (STR-20) et informations de rentrée aux familles (STR-96).
//!
//! Droits : `referentiel.gerer` pour tout, sauf la réouverture (`annee.rouvrir`, jamais couverte par le
//! raccourci). L'établissement vient toujours de l'acteur (session).

use chrono::{DateTime, Duration, NaiveDate, NaiveTime, Utc};
use ent_auth::Action;
use ent_events::MetierEvent;
use serde_json::json;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use ent_types::referentiel_admin::{
    AnnulationOuvertureDto, OuvertureProgrammeeDto, RentreeFamilleDto, RentreeInformationDto,
    ReouvertureDto,
};

use crate::ref_commun::{conflit, db, introuvable, publier_ref, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Durée maximale d'une réouverture (jours).
pub const REOUVERTURE_MAX_JOURS: i64 = 30;

fn refus(message: &'static str) -> EntDbError {
    EntDbError::ConflitDossier(message)
}

async fn verrou(tx: &mut PgConnection, etab: Uuid) -> Result<(), EntDbError> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 0))")
        .bind(etab)
        .execute(tx)
        .await
        .map_err(db)?;
    Ok(())
}

async fn drapeau_reouverture(tx: &mut PgConnection, on: bool) -> Result<(), EntDbError> {
    sqlx::query("SELECT set_config('ent.reouverture', $1, true)")
        .bind(if on { "on" } else { "" })
        .execute(tx)
        .await
        .map_err(db)?;
    Ok(())
}

/// Note l'ouverture exécutée et l'état des fiches élèves qu'elle va modifier (avant modification).
pub(crate) async fn noter_ouverture_tx(
    tx: &mut PgConnection,
    a: &Acteur<'_>,
    annee_id: Uuid,
    precedente: Option<Uuid>,
    debut: NaiveDate,
) -> Result<(), EntDbError> {
    let e = a.etablissement_id;
    // Une programmation de cette année est honorée ; celle d'une autre année devient sans objet.
    sqlx::query(
        "UPDATE ent_annee_ouverture SET etat = 'annulee', annulee_le = now()
          WHERE etablissement_id = $1 AND etat = 'programmee' AND annee_id <> $2",
    )
    .bind(e)
    .bind(annee_id)
    .execute(&mut *tx)
    .await
    .map_err(db)?;
    let programmee: Option<Uuid> = sqlx::query_scalar(
        "UPDATE ent_annee_ouverture SET etat = 'executee', executee_le = now(), annee_precedente_id = $3
          WHERE etablissement_id = $1 AND etat = 'programmee' AND annee_id = $2 RETURNING id",
    )
    .bind(e)
    .bind(annee_id)
    .bind(precedente)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db)?;
    let id = match programmee {
        Some(id) => id,
        None => {
            let id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_annee_ouverture
                   (id, etablissement_id, annee_id, annee_precedente_id, etat, demandee_par, executee_le)
                 VALUES ($1,$2,$3,$4,'executee',$5, now())",
            )
            .bind(id)
            .bind(e)
            .bind(annee_id)
            .bind(precedente)
            .bind(a.user_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            id
        }
    };
    // Les fiches que l'ouverture peut changer : classe (affectations de l'année ouverte) et régime (bascule).
    sqlx::query(
        "INSERT INTO ent_annee_ouverture_eleve (ouverture_id, etablissement_id, eleve_id, classe, classe_id, regime)
         SELECT $1, $2, el.id, el.classe, el.classe_id, el.regime FROM ent_eleve el
          WHERE el.etablissement_id = $2
            AND (EXISTS (SELECT 1 FROM ent_affectation af WHERE af.etablissement_id = $2 AND af.eleve_id = el.id
                            AND af.annee_id = $3 AND af.classe_id IS NOT NULL AND af.date_fin IS NULL)
              OR EXISTS (SELECT 1 FROM ent_eleve_periode p WHERE p.etablissement_id = $2 AND p.eleve_id = el.id
                            AND p.kind = 'regime' AND p.source_dossier_id IS NOT NULL
                            AND p.date_debut <= $4 AND p.date_fin IS NULL))",
    )
    .bind(id)
    .bind(e)
    .bind(annee_id)
    .bind(debut)
    .execute(&mut *tx)
    .await
    .map_err(db)?;
    Ok(())
}

#[derive(FromRow)]
struct OuvertureLue {
    id: Uuid,
    annee_precedente_id: Option<Uuid>,
}

/// Motif qui interdit l'annulation (R-S3), `None` si elle est possible.
async fn motif_refus_annulation(
    tx: &mut PgConnection,
    etab: Uuid,
    annee_id: Uuid,
) -> Result<(Option<OuvertureLue>, Option<&'static str>), EntDbError> {
    let annee: Option<(NaiveDate, bool)> = sqlx::query_as(
        "SELECT date_debut, courante FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(annee_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db)?;
    let Some((debut, courante)) = annee else {
        return Err(introuvable());
    };
    if !courante {
        return Ok((None, Some("cette année n'est pas l'année en cours")));
    }
    let ouverture: Option<OuvertureLue> = sqlx::query_as(
        "SELECT id, annee_precedente_id FROM ent_annee_ouverture
          WHERE etablissement_id = $1 AND annee_id = $2 AND etat = 'executee'
          ORDER BY executee_le DESC LIMIT 1",
    )
    .bind(etab)
    .bind(annee_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db)?;
    let Some(o) = ouverture else {
        return Ok((None, Some("aucune ouverture enregistrée pour cette année")));
    };
    let Some(precedente) = o.annee_precedente_id else {
        return Ok((None, Some("il n'y avait pas d'année précédente à rétablir")));
    };
    let reouverte: bool = sqlx::query_scalar(
        "SELECT reouverte_jusqu_au IS NOT NULL FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(precedente)
    .fetch_one(&mut *tx)
    .await
    .map_err(db)?;
    if reouverte {
        return Ok((
            Some(o),
            Some("l'année précédente est rouverte : refermez-la d'abord"),
        ));
    }
    // Jusqu'au premier jour de cours inclus : aucun jour de cours ne doit être passé.
    let aujourd_hui = crate::structure_etab::structure::aujourdhui(tx, etab).await?;
    let mut jour = debut;
    let mut examines = 0;
    while jour < aujourd_hui && examines < 120 {
        if crate::assiduite_as6::jour_de_cours(tx, etab, jour).await? {
            return Ok((
                Some(o),
                Some("les cours ont commencé : corrigez au cas par cas"),
            ));
        }
        jour += Duration::days(1);
        examines += 1;
    }
    if jour < aujourd_hui {
        return Ok((
            Some(o),
            Some("la rentrée est passée : corrigez au cas par cas"),
        ));
    }
    let saisies: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_appel WHERE etablissement_id = $1 AND jour >= $2)
             OR EXISTS (SELECT 1 FROM eva_evaluation WHERE etablissement_id = $1 AND annee_id = $3)",
    )
    .bind(etab)
    .bind(debut)
    .bind(annee_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(db)?;
    if saisies {
        return Ok((
            Some(o),
            Some("un appel ou une évaluation a déjà été saisi dans la nouvelle année"),
        ));
    }
    Ok((Some(o), None))
}

impl PgEnt {
    // ───── STR-16 / 17 : ouverture programmée ─────

    pub async fn ref_programmer_ouverture(
        &self,
        a: &Acteur<'_>,
        annee_id: Uuid,
        prevue_le: DateTime<Utc>,
    ) -> Result<OuvertureProgrammeeDto, EntDbError> {
        self.exiger_referentiel(a, Action::ReferentielGerer).await?;
        let e = a.etablissement_id;
        if prevue_le <= Utc::now() || prevue_le > Utc::now() + Duration::days(366) {
            return Err(EntDbError::SaisieInvalide(
                "la date d'ouverture doit être dans l'année à venir",
            ));
        }
        // Les contrôles bloquants doivent passer dès maintenant ; ils sont refaits à l'exécution.
        let controle = self.ref_controle_ouverture(a, annee_id).await?;
        if controle.points.iter().any(|p| p.bloquant && p.nombre > 0) {
            return Err(refus(
                "des contrôles bloquants empêchent l'ouverture : voir le contrôle avant ouverture",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        verrou(&mut tx, e).await?;
        let statut: Option<String> = sqlx::query_scalar(
            "SELECT statut FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(e)
        .bind(annee_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        match statut.as_deref() {
            None => return Err(introuvable()),
            Some("preparation") => {}
            Some(_) => return Err(conflit()),
        }
        let id = Uuid::new_v4();
        let inseree = sqlx::query(
            "INSERT INTO ent_annee_ouverture (id, etablissement_id, annee_id, etat, prevue_le, demandee_par)
             VALUES ($1,$2,$3,'programmee',$4,$5) ON CONFLICT DO NOTHING",
        )
        .bind(id)
        .bind(e)
        .bind(annee_id)
        .bind(prevue_le)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if inseree.rows_affected() == 0 {
            return Err(refus(
                "une ouverture est déjà programmée : annulez-la d'abord",
            ));
        }
        let ev = publier_ref(
            &mut tx,
            a,
            "referentiel.ouverture_programmee",
            annee_id,
            json!({ "prevue_le": prevue_le }),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.diffuser_apres_commit(&[ev]);
        Ok(OuvertureProgrammeeDto {
            id,
            annee_id,
            etat: "programmee".into(),
            prevue_le: Some(prevue_le),
            motif_echec: None,
        })
    }

    pub async fn ref_annuler_ouverture_programmee(
        &self,
        a: &Acteur<'_>,
        annee_id: Uuid,
    ) -> Result<(), EntDbError> {
        self.exiger_referentiel(a, Action::ReferentielGerer).await?;
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_annee_ouverture SET etat = 'annulee', annulee_le = now()
              WHERE etablissement_id = $1 AND annee_id = $2 AND etat = 'programmee'",
        )
        .bind(e)
        .bind(annee_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if n.rows_affected() == 0 {
            return Err(introuvable());
        }
        let ev = publier_ref(
            &mut tx,
            a,
            "referentiel.ouverture_annulee",
            annee_id,
            json!({ "programmee": true }),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.diffuser_apres_commit(&[ev]);
        Ok(())
    }

    /// Dernière programmation de chaque année qui est encore à connaître (programmée ou en échec).
    pub async fn ref_ouvertures_programmees(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Vec<OuvertureProgrammeeDto>, EntDbError> {
        self.exiger_referentiel(a, Action::ReferentielLire).await?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let l: Vec<(Uuid, Uuid, String, Option<DateTime<Utc>>, Option<String>)> = sqlx::query_as(
            "SELECT DISTINCT ON (o.annee_id) o.id, o.annee_id, o.etat, o.prevue_le, o.motif_echec
               FROM ent_annee_ouverture o
               JOIN ent_annee_scolaire y ON y.id = o.annee_id AND y.etablissement_id = o.etablissement_id
              WHERE o.etablissement_id = $1 AND o.etat IN ('programmee','echec') AND y.statut = 'preparation'
              ORDER BY o.annee_id, o.demandee_le DESC",
        )
        .bind(a.etablissement_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, annee_id, etat, prevue_le, motif_echec)| OuvertureProgrammeeDto {
                    id,
                    annee_id,
                    etat,
                    prevue_le,
                    motif_echec,
                },
            )
            .collect())
    }

    /// Exécute les ouvertures échues d'un établissement. Les contrôles sont refaits ; un refus marque la
    /// programmation « échec » (avec le motif) sans rien changer à l'année en cours.
    pub async fn ref_ouvertures_executer(
        &self,
        etab: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<usize, EntDbError> {
        let mut n = 0;
        loop {
            let due: Option<(Uuid, Uuid, Uuid)> = {
                let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
                sqlx::query_as(
                    "SELECT id, annee_id, demandee_par FROM ent_annee_ouverture
                      WHERE etablissement_id = $1 AND etat = 'programmee' AND prevue_le <= $2
                      ORDER BY prevue_le LIMIT 1",
                )
                .bind(etab)
                .bind(maintenant)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?
            };
            let Some((id, annee_id, par)) = due else {
                return Ok(n);
            };
            let a = Acteur {
                etablissement_id: etab,
                user_id: par,
                role: "systeme",
            };
            match self.ref_ouvrir_annee_sans_droit(&a, annee_id, false).await {
                Ok(_) => n += 1,
                Err(err) => {
                    let motif = match &err {
                        EntDbError::SaisieInvalide(m) | EntDbError::ConflitDossier(m) => {
                            (*m).to_string()
                        }
                        // Panne technique : la programmation reste et sera retentée.
                        EntDbError::Domain(domain_eleve::DomainError::Conflit) => {
                            "l'année n'est plus en préparation".into()
                        }
                        _ => return Err(err),
                    };
                    let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
                    sqlx::query(
                        "UPDATE ent_annee_ouverture SET etat = 'echec', motif_echec = $3
                          WHERE etablissement_id = $1 AND id = $2 AND etat = 'programmee'",
                    )
                    .bind(etab)
                    .bind(id)
                    .bind(&motif)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                    let ev = publier_ref(
                        &mut tx,
                        &a,
                        "referentiel.ouverture_echouee",
                        annee_id,
                        json!({ "motif": motif }),
                    )
                    .await?;
                    tx.commit().await.map_err(db)?;
                    self.diffuser_apres_commit(&[ev]);
                }
            }
        }
    }

    // ───── STR-95 : annuler une ouverture ─────

    pub async fn ref_apercu_annulation_ouverture(
        &self,
        a: &Acteur<'_>,
        annee_id: Uuid,
    ) -> Result<AnnulationOuvertureDto, EntDbError> {
        self.exiger_referentiel(a, Action::ReferentielGerer).await?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let (o, motif) = motif_refus_annulation(&mut tx, a.etablissement_id, annee_id).await?;
        let eleves: i64 = match &o {
            Some(o) => sqlx::query_scalar(
                "SELECT count(*) FROM ent_annee_ouverture_eleve WHERE etablissement_id = $1 AND ouverture_id = $2",
            )
            .bind(a.etablissement_id)
            .bind(o.id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?,
            None => 0,
        };
        Ok(AnnulationOuvertureDto {
            annee_id,
            possible: motif.is_none(),
            motif_refus: motif.map(str::to_string),
            annee_retablie_id: o.and_then(|o| o.annee_precedente_id),
            eleves_retablis: eleves,
        })
    }

    pub async fn ref_annuler_ouverture(
        &self,
        a: &Acteur<'_>,
        annee_id: Uuid,
    ) -> Result<AnnulationOuvertureDto, EntDbError> {
        self.exiger_referentiel(a, Action::ReferentielGerer).await?;
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        crate::ref_commun::contexte_etab(&mut tx, e).await?;
        verrou(&mut tx, e).await?;
        let (o, motif) = motif_refus_annulation(&mut tx, e, annee_id).await?;
        if let Some(m) = motif {
            return Err(refus(m));
        }
        let Some(o) = o else { return Err(conflit()) };
        let Some(precedente) = o.annee_precedente_id else {
            return Err(conflit());
        };
        drapeau_reouverture(&mut tx, true).await?;
        // La nouvelle année repasse en préparation d'abord (index « une seule courante »).
        sqlx::query("UPDATE ent_annee_scolaire SET courante = false WHERE etablissement_id = $1 AND id = $2")
            .bind(e)
            .bind(annee_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query(
            "UPDATE ent_annee_scolaire SET cloturee_le = NULL, courante = true WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(e)
        .bind(precedente)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        drapeau_reouverture(&mut tx, false).await?;
        let retablis = sqlx::query(
            "UPDATE ent_eleve el SET classe = s.classe, classe_id = s.classe_id, regime = s.regime, updated_at = now()
               FROM ent_annee_ouverture_eleve s
              WHERE s.ouverture_id = $2 AND s.etablissement_id = $1 AND el.etablissement_id = $1 AND el.id = s.eleve_id",
        )
        .bind(e)
        .bind(o.id)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected() as i64;
        sqlx::query("DELETE FROM ent_annee_ouverture_eleve WHERE etablissement_id = $1 AND ouverture_id = $2")
            .bind(e)
            .bind(o.id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query("UPDATE ent_annee_ouverture SET etat = 'annulee', annulee_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(e)
            .bind(o.id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let ev = publier_ref(
            &mut tx,
            a,
            "referentiel.ouverture_annulee",
            annee_id,
            json!({ "annee_retablie_id": precedente, "eleves_retablis": retablis }),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.diffuser_apres_commit(&[ev]);
        Ok(AnnulationOuvertureDto {
            annee_id,
            possible: false,
            motif_refus: None,
            annee_retablie_id: Some(precedente),
            eleves_retablis: retablis,
        })
    }

    // ───── STR-20 : réouverture temporaire ─────

    pub async fn ref_rouvrir_annee(
        &self,
        a: &Acteur<'_>,
        annee_id: Uuid,
        jours: i64,
        motif: &str,
    ) -> Result<ReouvertureDto, EntDbError> {
        self.exiger_referentiel(a, Action::AnneeRouvrir).await?;
        let e = a.etablissement_id;
        let motif = motif.trim();
        if !(1..=REOUVERTURE_MAX_JOURS).contains(&jours)
            || motif.chars().count() < 3
            || motif.chars().count() > 500
        {
            return Err(EntDbError::SaisieInvalide(
                "indiquez un motif et une durée de 1 à 30 jours",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        verrou(&mut tx, e).await?;
        let annee: Option<(Option<DateTime<Utc>>,)> = sqlx::query_as(
            "SELECT cloturee_le FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(e)
        .bind(annee_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((cloturee_le,)) = annee else {
            return Err(introuvable());
        };
        let Some(initiale) = cloturee_le else {
            return Err(refus("cette année n'est pas clôturée"));
        };
        let jusqu_au = Utc::now() + Duration::days(jours);
        sqlx::query(
            "INSERT INTO ent_annee_reouverture
               (id, etablissement_id, annee_id, motif, cloturee_le_initiale, ouverte_par, jusqu_au)
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(Uuid::new_v4())
        .bind(e)
        .bind(annee_id)
        .bind(motif)
        .bind(initiale)
        .bind(a.user_id)
        .bind(jusqu_au)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        drapeau_reouverture(&mut tx, true).await?;
        sqlx::query(
            "UPDATE ent_annee_scolaire SET cloturee_le = NULL, reouverte_jusqu_au = $3
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(e)
        .bind(annee_id)
        .bind(jusqu_au)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        drapeau_reouverture(&mut tx, false).await?;
        let ev = publier_ref(
            &mut tx,
            a,
            "referentiel.annee_rouverte",
            annee_id,
            json!({ "jusqu_au": jusqu_au }),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.diffuser_apres_commit(&[ev]);
        Ok(ReouvertureDto { annee_id, jusqu_au })
    }

    pub async fn ref_refermer_annee(
        &self,
        a: &Acteur<'_>,
        annee_id: Uuid,
    ) -> Result<(), EntDbError> {
        self.exiger_referentiel(a, Action::AnneeRouvrir).await?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        verrou(&mut tx, a.etablissement_id).await?;
        let ev = refermer_tx(&mut tx, a, annee_id, Some(a.user_id))
            .await?
            .ok_or_else(introuvable)?;
        tx.commit().await.map_err(db)?;
        self.diffuser_apres_commit(&[ev]);
        Ok(())
    }

    /// Referme les réouvertures échues d'un établissement.
    pub async fn ref_reouvertures_refermer(
        &self,
        etab: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        verrou(&mut tx, etab).await?;
        let echues: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT annee_id, ouverte_par FROM ent_annee_reouverture
              WHERE etablissement_id = $1 AND refermee_le IS NULL AND jusqu_au <= $2",
        )
        .bind(etab)
        .bind(maintenant)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut events = Vec::new();
        for (annee_id, par) in echues {
            let a = Acteur {
                etablissement_id: etab,
                user_id: par,
                role: "systeme",
            };
            events.extend(refermer_tx(&mut tx, &a, annee_id, None).await?);
        }
        tx.commit().await.map_err(db)?;
        self.diffuser_apres_commit(&events);
        Ok(events.len())
    }

    /// Tâche de fond : ouvertures programmées et fins de réouverture de tous les établissements.
    pub async fn ref_annees_tache(&self) -> Result<usize, EntDbError> {
        let etabs: Vec<(Uuid,)> = crate::tenant_tx::lire_par_etablissement(
            self.pool(),
            crate::tenant_tx::ContexteSysteme::JobPlanifie("annees_scolaires"),
            "SELECT etablissement_id FROM ent_annee_ouverture WHERE etat = 'programmee' AND prevue_le <= now()
             UNION SELECT etablissement_id FROM ent_annee_reouverture WHERE refermee_le IS NULL AND jusqu_au <= now()",
        )
        .await?;
        let mut n = 0;
        for (etab,) in etabs {
            for r in [
                self.ref_ouvertures_executer(etab, Utc::now()).await,
                self.ref_reouvertures_refermer(etab, Utc::now()).await,
            ] {
                match r {
                    Ok(k) => n += k,
                    Err(e) => tracing::warn!(error = %e, "tâche des années scolaires non exécutée"),
                }
            }
        }
        Ok(n)
    }

    // ───── STR-96 : informations de rentrée ─────

    pub async fn ref_rentree_informations(
        &self,
        a: &Acteur<'_>,
        annee_id: Uuid,
    ) -> Result<Vec<RentreeInformationDto>, EntDbError> {
        self.exiger_referentiel(a, Action::ReferentielLire).await?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let l: Vec<(Uuid, Uuid, Option<Uuid>, Option<String>, NaiveDate, Option<NaiveTime>, Option<String>, DateTime<Utc>)> =
            sqlx::query_as(
                "SELECT r.id, r.annee_id, r.niveau_id, n.libelle, r.date_rentree, r.heure, r.message, r.publiee_le
                   FROM ent_rentree_information r
                   LEFT JOIN ent_niveau n ON n.id = r.niveau_id AND n.etablissement_id = r.etablissement_id
                  WHERE r.etablissement_id = $1 AND r.annee_id = $2
                  ORDER BY r.date_rentree, r.heure NULLS LAST",
            )
            .bind(a.etablissement_id)
            .bind(annee_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(
                    id,
                    annee_id,
                    niveau_id,
                    niveau_libelle,
                    date_rentree,
                    heure,
                    message,
                    publiee_le,
                )| RentreeInformationDto {
                    id,
                    annee_id,
                    niveau_id,
                    niveau_libelle,
                    date_rentree,
                    heure,
                    message,
                    publiee_le,
                },
            )
            .collect())
    }

    /// Publie (ou remplace) l'information d'un niveau, `None` valant pour tous les niveaux.
    #[allow(clippy::too_many_arguments)]
    pub async fn ref_publier_rentree(
        &self,
        a: &Acteur<'_>,
        annee_id: Uuid,
        niveau_id: Option<Uuid>,
        date_rentree: NaiveDate,
        heure: Option<NaiveTime>,
        message: Option<&str>,
    ) -> Result<(), EntDbError> {
        self.exiger_referentiel(a, Action::ReferentielGerer).await?;
        let e = a.etablissement_id;
        let message = message.map(str::trim).filter(|m| !m.is_empty());
        if message.is_some_and(|m| m.chars().count() > 1000) {
            return Err(EntDbError::SaisieInvalide(
                "le message est trop long (1 000 caractères au plus)",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let annee: Option<(NaiveDate, NaiveDate, String)> = sqlx::query_as(
            "SELECT date_debut, date_fin, statut FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(e)
        .bind(annee_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((debut, fin, statut)) = annee else {
            return Err(introuvable());
        };
        if statut != "preparation" {
            return Err(refus(
                "les informations de rentrée se publient pour une année en préparation",
            ));
        }
        // La prérentrée peut précéder de peu le début officiel.
        if date_rentree < debut - Duration::days(31) || date_rentree > fin {
            return Err(EntDbError::SaisieInvalide(
                "la date de rentrée est hors de l'année",
            ));
        }
        if let Some(n) = niveau_id {
            let connu: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_niveau WHERE etablissement_id = $1 AND id = $2)",
            )
            .bind(e)
            .bind(n)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !connu {
                return Err(introuvable());
            }
        }
        sqlx::query("DELETE FROM ent_rentree_information WHERE etablissement_id = $1 AND annee_id = $2 AND niveau_id IS NOT DISTINCT FROM $3")
            .bind(e)
            .bind(annee_id)
            .bind(niveau_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_rentree_information
               (id, etablissement_id, annee_id, niveau_id, date_rentree, heure, message, publiee_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(Uuid::new_v4())
        .bind(e)
        .bind(annee_id)
        .bind(niveau_id)
        .bind(date_rentree)
        .bind(heure)
        .bind(message)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let ev = publier_ref(
            &mut tx,
            a,
            "referentiel.rentree_publiee",
            annee_id,
            json!({ "niveau_id": niveau_id }),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.diffuser_apres_commit(&[ev]);
        Ok(())
    }

    pub async fn ref_retirer_rentree(&self, a: &Acteur<'_>, id: Uuid) -> Result<(), EntDbError> {
        self.exiger_referentiel(a, Action::ReferentielGerer).await?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let n = sqlx::query(
            "DELETE FROM ent_rentree_information WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if n.rows_affected() == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Portail famille et élève : pour chacun des siens, la rentrée des années en préparation. Le niveau
    /// vient de la classe N+1 de l'élève s'il en a une (jamais la classe elle-même), sinon seules les
    /// informations « tous niveaux » s'appliquent. Rien d'autre de N+1 n'est exposé.
    pub async fn ref_rentree_des_miens(
        &self,
        etab: Uuid,
        user_id: Uuid,
        role: &str,
    ) -> Result<Vec<RentreeFamilleDto>, EntDbError> {
        let enfants = self.mes_enfants_for_parent(etab, user_id, role).await?;
        let mut out = Vec::new();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        for enfant in enfants {
            let l: Vec<(String, NaiveDate, Option<NaiveTime>, Option<String>)> = sqlx::query_as(
                "SELECT DISTINCT ON (y.id) y.libelle, r.date_rentree, r.heure, r.message
                   FROM ent_rentree_information r
                   JOIN ent_annee_scolaire y ON y.id = r.annee_id AND y.etablissement_id = r.etablissement_id
                  WHERE r.etablissement_id = $1 AND y.statut = 'preparation'
                    AND (r.niveau_id IS NULL OR r.niveau_id IN (
                         SELECT c.niveau_id FROM ent_affectation af
                           JOIN ent_classe c ON c.id = af.classe_id AND c.etablissement_id = af.etablissement_id
                          WHERE af.etablissement_id = $1 AND af.eleve_id = $2 AND af.annee_id = y.id
                            AND af.date_fin IS NULL))
                  ORDER BY y.id, (r.niveau_id IS NULL), r.date_rentree",
            )
            .bind(etab)
            .bind(enfant.eleve.id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            out.extend(
                l.into_iter()
                    .map(
                        |(annee_libelle, date_rentree, heure, message)| RentreeFamilleDto {
                            eleve_id: enfant.eleve.id,
                            eleve_prenom: enfant.eleve.prenom.clone(),
                            annee_libelle,
                            date_rentree,
                            heure,
                            message,
                        },
                    ),
            );
        }
        Ok(out)
    }
}

/// Rend à l'année sa clôture d'origine. `None` si aucune réouverture n'est en cours.
async fn refermer_tx(
    tx: &mut PgConnection,
    a: &Acteur<'_>,
    annee_id: Uuid,
    par: Option<Uuid>,
) -> Result<Option<MetierEvent>, EntDbError> {
    let e = a.etablissement_id;
    let initiale: Option<DateTime<Utc>> = sqlx::query_scalar(
        "UPDATE ent_annee_reouverture SET refermee_le = now(), refermee_par = $3
          WHERE etablissement_id = $1 AND annee_id = $2 AND refermee_le IS NULL
          RETURNING cloturee_le_initiale",
    )
    .bind(e)
    .bind(annee_id)
    .bind(par)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db)?;
    let Some(initiale) = initiale else {
        return Ok(None);
    };
    sqlx::query(
        "UPDATE ent_annee_scolaire SET cloturee_le = $3, reouverte_jusqu_au = NULL
          WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(e)
    .bind(annee_id)
    .bind(initiale)
    .execute(&mut *tx)
    .await
    .map_err(db)?;
    let ev = publier_ref(
        tx,
        a,
        "referentiel.annee_refermee",
        annee_id,
        json!({ "automatique": par.is_none() }),
    )
    .await?;
    Ok(Some(ev))
}
