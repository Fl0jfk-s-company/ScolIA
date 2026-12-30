//! Socle 25, PAY-216 et PAY-217 : la famille demande un report d'échéance ou prévient d'une difficulté, **avant** le
//! prélèvement ; la comptabilité répond. Tant qu'une demande est en attente (ou une prévenance acceptée), l'échéance ne part
//! ni en pré-notification ni en lot, et la facture n'est pas relancée (R-P26, S-181).

use chrono::{Datelike, Duration, NaiveDate};
use ent_auth::Action;
use ent_types::paiements_demandes::*;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::finances::{
    aujourd_hui, conflit, db, echeances_couvertes, introuvable, invalide, verrou_foyer, FactureRow,
    SELECT_FACTURE,
};
use crate::notif_modules::{notifier_comptes, Avis};
use crate::paiements_creancier::{comptes_avec_action, evt, nom_foyer};
use crate::service::{EntDbError, PgEnt};

pub(crate) const REPORTS_PAR_AN: i16 = 1;
pub(crate) const REPORT_JOURS_MAX: i16 = 60;

/// Demande vivante sur une échéance : ce que les lots, pré-notifications et relances doivent respecter.
pub(crate) enum Suite {
    Libre,
    /// En attente de réponse, ou prévenance acceptée : rien ne part à la banque.
    Retenue,
    /// Report accepté : l'échéance n'est due qu'à cette date.
    ReporteeAu(NaiveDate),
}

pub(crate) async fn suite_demande(
    conn: &mut PgConnection,
    etab: Uuid,
    echeance: Uuid,
) -> Result<Suite, EntDbError> {
    let r: Option<(String, String, Option<NaiveDate>)> = sqlx::query_as(
        "SELECT nature, statut, COALESCE(date_retenue, CASE WHEN nature = 'report' THEN date_souhaitee END)
           FROM ent_pay_demande
          WHERE etablissement_id = $1 AND echeance_id = $2 AND statut NOT IN ('refusee', 'levee')",
    )
    .bind(etab)
    .bind(echeance)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    Ok(match r {
        None => Suite::Libre,
        Some((_, s, Some(d))) if s == "acceptee" => Suite::ReporteeAu(d),
        Some(_) => Suite::Retenue,
    })
}

async fn reglage(conn: &mut PgConnection, etab: Uuid) -> Result<ReglageDemandesDto, EntDbError> {
    let r: Option<(i16, i16)> = sqlx::query_as(
        "SELECT reports_par_an, report_jours_max FROM ent_pay_demande_reglage WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let (reports_par_an, report_jours_max) = r.unwrap_or((REPORTS_PAR_AN, REPORT_JOURS_MAX));
    Ok(ReglageDemandesDto {
        reports_par_an,
        report_jours_max,
    })
}

/// Reports non refusés depuis le 1er septembre.
async fn reports_consommes(
    conn: &mut PgConnection,
    etab: Uuid,
    foyer: Uuid,
    jour: NaiveDate,
) -> Result<i64, EntDbError> {
    let an = if jour.month() >= 9 {
        jour.year()
    } else {
        jour.year() - 1
    };
    sqlx::query_scalar(
        "SELECT count(*) FROM ent_pay_demande WHERE etablissement_id = $1 AND foyer_id = $2 AND nature = 'report'
            AND statut <> 'refusee' AND cree_le >= make_date($3, 9, 1)",
    )
    .bind(etab)
    .bind(foyer)
    .bind(an)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)
}

async fn demandes_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    foyers: Option<&[Uuid]>,
) -> Result<Vec<DemandeDto>, EntDbError> {
    type Ligne = (
        Uuid,
        Uuid,
        Option<String>,
        String,
        String,
        NaiveDate,
        i64,
        String,
        Option<NaiveDate>,
        String,
        String,
        chrono::DateTime<chrono::Utc>,
        Option<String>,
        Option<NaiveDate>,
    );
    let lignes: Vec<Ligne> = sqlx::query_as(
        "SELECT d.id, d.foyer_id, fo.libelle, f.numero, e.libelle, e.date_echeance, e.montant_centimes,
                d.nature, d.date_souhaitee, d.message, d.statut, d.cree_le, d.reponse, d.date_retenue
           FROM ent_pay_demande d
           JOIN ent_fac_facture f ON f.id = d.facture_id
           JOIN ent_fac_echeance e ON e.id = d.echeance_id
           LEFT JOIN ent_foyer fo ON fo.etablissement_id = d.etablissement_id AND fo.id = d.foyer_id
          WHERE d.etablissement_id = $1 AND ($2::uuid[] IS NULL OR d.foyer_id = ANY($2))
          ORDER BY (d.statut = 'en_attente') DESC, d.cree_le DESC LIMIT 500",
    )
    .bind(etab)
    .bind(foyers)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(lignes
        .into_iter()
        .map(|l| DemandeDto {
            id: l.0,
            foyer: nom_foyer(&l.2, l.1),
            facture_numero: l.3,
            echeance_libelle: l.4,
            echeance_date: l.5,
            montant_centimes: l.6,
            nature: l.7,
            date_souhaitee: l.8,
            message: l.9,
            statut: l.10,
            cree_le: l.11,
            reponse: l.12,
            date_retenue: l.13,
        })
        .collect())
}

/// Échéances encore à venir, non payées, ni parties à la banque, ni déjà objet d'une demande vivante.
async fn a_venir(
    conn: &mut PgConnection,
    etab: Uuid,
    foyer: Uuid,
    jour: NaiveDate,
) -> Result<Vec<(Uuid, EcheanceAVenirDto)>, EntDbError> {
    let factures: Vec<FactureRow> = sqlx::query_as(&format!(
        "{SELECT_FACTURE} WHERE f.etablissement_id = $1 AND f.foyer_id = $2 AND f.statut = 'emise' AND f.type_piece = 'facture'
           ORDER BY f.emise_at"
    ))
    .bind(etab)
    .bind(foyer)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut r = Vec::new();
    for f in factures {
        for (e, couvert) in echeances_couvertes(conn, etab, &f).await? {
            let reste = e.montant_centimes - couvert;
            if reste <= 0 || e.prelevement.is_some() || e.date_echeance < jour {
                continue;
            }
            if !matches!(suite_demande(conn, etab, e.id).await?, Suite::Libre) {
                continue;
            }
            r.push((
                f.id,
                EcheanceAVenirDto {
                    echeance_id: e.id,
                    facture_numero: f.numero.clone(),
                    libelle: e.libelle.clone(),
                    date_echeance: e.date_echeance,
                    reste_centimes: reste,
                },
            ));
        }
    }
    r.sort_by_key(|x| x.1.date_echeance);
    Ok(r)
}

fn famille(role: &str) -> bool {
    matches!(
        ent_auth::Role::parse(role),
        Some(ent_auth::Role::Parent | ent_auth::Role::Eleve)
    )
}

impl PgEnt {
    pub async fn mes_demandes_paiement(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<MesDemandesDto, EntDbError> {
        if !famille(role) {
            return Err(EntDbError::Forbidden);
        }
        let foyers = self.foyer_ids_payeur(etab, actor).await?;
        let mut tx = self.fin_tx(etab).await?;
        let jour = aujourd_hui();
        let reg = reglage(&mut tx, etab).await?;
        let mut echeances = Vec::new();
        let mut consommes = 0;
        for f in &foyers {
            echeances.extend(
                a_venir(&mut tx, etab, *f, jour)
                    .await?
                    .into_iter()
                    .map(|x| x.1),
            );
            consommes = consommes.max(reports_consommes(&mut tx, etab, *f, jour).await?);
        }
        echeances.sort_by_key(|e| e.date_echeance);
        let demandes = demandes_tx(&mut tx, etab, Some(&foyers)).await?;
        tx.commit().await.map_err(db)?;
        Ok(MesDemandesDto {
            echeances,
            demandes,
            reports_restants: (i64::from(reg.reports_par_an) - consommes).max(0),
            report_jours_max: i64::from(reg.report_jours_max),
        })
    }

    pub async fn demander_paiement_famille(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &DemanderBody,
    ) -> Result<MesDemandesDto, EntDbError> {
        if !famille(role) {
            return Err(EntDbError::Forbidden);
        }
        let message = b.message.trim();
        if message.chars().count() > 500 {
            return Err(invalide("message trop long (500 caractères)"));
        }
        if !matches!(b.nature.as_str(), "report" | "prevenance") {
            return Err(invalide("demande inconnue"));
        }
        let foyers = self.foyer_ids_payeur(etab, actor).await?;
        let mut tx = self.fin_tx(etab).await?;
        let jour = aujourd_hui();
        let mut cible = None;
        for f in &foyers {
            verrou_foyer(&mut tx, etab, *f).await?;
            if let Some((fac, e)) = a_venir(&mut tx, etab, *f, jour)
                .await?
                .into_iter()
                .find(|x| x.1.echeance_id == b.echeance_id)
            {
                cible = Some((*f, fac, e));
                break;
            }
        }
        let Some((foyer, facture, e)) = cible else {
            return Err(conflit(
                "cette échéance n'est plus modifiable : déjà réglée, déjà envoyée à la banque ou déjà signalée. Contactez la comptabilité.",
            ));
        };
        let reg = reglage(&mut tx, etab).await?;
        let date = if b.nature == "report" {
            let Some(d) = b.date_souhaitee else {
                return Err(invalide("indiquez la nouvelle date souhaitée"));
            };
            let limite = e.date_echeance + Duration::days(i64::from(reg.report_jours_max));
            if d <= e.date_echeance || d <= jour || d > limite {
                return Err(invalide(
                    "la nouvelle date doit suivre l'échéance, dans la limite fixée par l'établissement",
                ));
            }
            if reports_consommes(&mut tx, etab, foyer, jour).await? >= i64::from(reg.reports_par_an)
            {
                return Err(conflit(
                    "le nombre de reports de l'année est atteint : prévenez plutôt d'une difficulté",
                ));
            }
            Some(d)
        } else {
            None
        };
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_pay_demande (id, etablissement_id, foyer_id, facture_id, echeance_id, nature, date_souhaitee, message, cree_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(id)
        .bind(etab)
        .bind(foyer)
        .bind(facture)
        .bind(e.echeance_id)
        .bind(&b.nature)
        .bind(date)
        .bind(message)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        evt(
            &mut tx,
            etab,
            "paiements.demande",
            id,
            Some(actor),
            &[("nature", b.nature.clone())],
        )
        .await?;
        let compta = comptes_avec_action(self, &mut tx, etab, Action::FacturationGerer).await?;
        notifier_comptes(
            &mut tx,
            &Avis {
                etablissement_id: etab,
                kind: "paiements.demande",
                titre: "Une famille attend une réponse sur une échéance",
                corps: "Un report ou une difficulté a été signalé avant le prélèvement. Répondez depuis les prélèvements.",
                eleve_id: None,
                objet_id: id,
                cle: format!("demande:{id}"),
            },
            &compta,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.mes_demandes_paiement(etab, actor, role).await
    }

    pub async fn demandes_paiement_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<DemandeDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let r = demandes_tx(&mut tx, etab, None).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    pub async fn decider_demande_paiement_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &DeciderBody,
    ) -> Result<Vec<DemandeDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let reponse = b.reponse.trim();
        if reponse.chars().count() > 500 || (!b.accepter && reponse.is_empty()) {
            return Err(invalide("un refus s'explique (500 caractères au plus)"));
        }
        let siens = self.foyer_ids_payeur(etab, actor).await?;
        let mut tx = self.fin_tx(etab).await?;
        let (foyer, statut, echeance): (Uuid, String, NaiveDate) = sqlx::query_as(
            "SELECT d.foyer_id, d.statut, e.date_echeance FROM ent_pay_demande d
               JOIN ent_fac_echeance e ON e.id = d.echeance_id
              WHERE d.etablissement_id = $1 AND d.id = $2 FOR UPDATE OF d",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if siens.contains(&foyer) {
            return Err(conflit(
                "vous ne pouvez pas décider pour votre propre foyer",
            ));
        }
        if statut != "en_attente" {
            return Err(conflit("cette demande a déjà reçu une réponse"));
        }
        let date = b.date_retenue.filter(|_| b.accepter);
        if date.is_some_and(|d| {
            d <= echeance || d <= aujourd_hui() || d > echeance + Duration::days(365)
        }) {
            return Err(invalide(
                "la date retenue doit suivre l'échéance, dans l'année",
            ));
        }
        sqlx::query(
            "UPDATE ent_pay_demande SET statut = $3, traite_par = $4, traite_le = now(), reponse = NULLIF($5, ''),
                    date_retenue = $6
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(if b.accepter { "acceptee" } else { "refusee" })
        .bind(actor)
        .bind(reponse)
        .bind(date)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        evt(
            &mut tx,
            etab,
            "paiements.demande_reponse",
            id,
            Some(actor),
            &[],
        )
        .await?;
        let payeurs = crate::finances::comptes_payeurs(&mut tx, etab, foyer).await?;
        notifier_comptes(
            &mut tx,
            &Avis {
                etablissement_id: etab,
                kind: "paiements.demande_reponse",
                titre: "Réponse de la comptabilité",
                corps: if b.accepter {
                    "Votre demande sur une échéance est acceptée."
                } else {
                    "Votre demande sur une échéance n'a pas été retenue. Le détail est dans vos prélèvements."
                },
                eleve_id: None,
                objet_id: id,
                cle: format!("demande-reponse:{id}"),
            },
            &payeurs,
        )
        .await?;
        let r = demandes_tx(&mut tx, etab, None).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// La comptabilité lève une retenue : l'échéance repart, la famille est prévenue et peut redemander.
    pub async fn lever_demande_paiement_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &LeverBody,
    ) -> Result<Vec<DemandeDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let motif = b.motif.trim();
        if motif.is_empty() || motif.chars().count() > 500 {
            return Err(invalide("expliquez la levée (500 caractères au plus)"));
        }
        let siens = self.foyer_ids_payeur(etab, actor).await?;
        let mut tx = self.fin_tx(etab).await?;
        let (foyer, statut): (Uuid, String) = sqlx::query_as(
            "SELECT foyer_id, statut FROM ent_pay_demande WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if siens.contains(&foyer) {
            return Err(conflit(
                "vous ne pouvez pas décider pour votre propre foyer",
            ));
        }
        if statut != "acceptee" {
            return Err(conflit("seule une demande acceptée se lève"));
        }
        sqlx::query(
            "UPDATE ent_pay_demande SET statut = 'levee', traite_par = $3, traite_le = now(), reponse = $4
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(actor)
        .bind(motif)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        evt(
            &mut tx,
            etab,
            "paiements.demande_levee",
            id,
            Some(actor),
            &[],
        )
        .await?;
        let payeurs = crate::finances::comptes_payeurs(&mut tx, etab, foyer).await?;
        notifier_comptes(
            &mut tx,
            &Avis {
                etablissement_id: etab,
                kind: "paiements.demande_reponse",
                titre: "Votre échéance repart",
                corps: "La comptabilité a levé la retenue sur une échéance. Le détail est dans vos prélèvements.",
                eleve_id: None,
                objet_id: id,
                cle: format!("demande-levee:{id}"),
            },
            &payeurs,
        )
        .await?;
        let r = demandes_tx(&mut tx, etab, None).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    pub async fn reglage_demandes_paiement_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        nouveau: Option<&ReglageDemandesDto>,
    ) -> Result<ReglageDemandesDto, EntDbError> {
        let action = if nouveau.is_some() {
            Action::FacturationGerer
        } else {
            Action::FacturationLire
        };
        self.fin_exiger(etab, actor, role, action).await?;
        let mut tx = self.fin_tx(etab).await?;
        if let Some(n) = nouveau {
            if !(0..=12).contains(&n.reports_par_an) || !(1..=180).contains(&n.report_jours_max) {
                return Err(invalide("0 à 12 reports par an, 1 à 180 jours"));
            }
            sqlx::query(
                "INSERT INTO ent_pay_demande_reglage (etablissement_id, reports_par_an, report_jours_max) VALUES ($1,$2,$3)
                 ON CONFLICT (etablissement_id) DO UPDATE SET reports_par_an = $2, report_jours_max = $3",
            )
            .bind(etab)
            .bind(n.reports_par_an)
            .bind(n.report_jours_max)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        let r = reglage(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }
}
