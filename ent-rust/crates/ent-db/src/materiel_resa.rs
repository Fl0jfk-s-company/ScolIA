//! Socle 44, lot RM3 (migration 7486) : retrait et retour du matériel réservé, conflits de panne (posés par la base),
//! véhicules (conducteur autorisé, carnet de bord), mise en place des salles. La réservation reste dans `materiel_m3`.
//!
//! - **Droits** : retirer, rendre, remplacer = le réservant ou un gestionnaire (`agenda.lieux.gerer`) ; mise en place =
//!   tout le personnel ; véhicules et réglage = gestionnaire.
//! - Le retrait ouvre un prêt court au nom du réservant ; aucun message automatique, aucun montant.

use chrono::{DateTime, NaiveDate, Utc};
use ent_types::materiel_resa::*;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::ref_commun::{conflit, db, introuvable, invalide, Acteur};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::voyages_repo::{interdit, texte_opt, tx};

const CONSTATS: [&str; 3] = ["bon", "abime", "incomplet"];
const INCIDENTS: [&str; 4] = ["accrochage", "panne", "infraction", "autre"];

fn refus(m: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Conflit, m)
}

async fn reglage(c: &mut PgConnection, etab: Uuid) -> Result<ReglageResaDto, EntDbError> {
    let r: Option<(i32, i16)> = sqlx::query_as(
        "SELECT retrait_avance_minutes, mise_en_place_jours FROM ent_materiel_resa_reglage WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(c)
    .await
    .map_err(db)?;
    Ok(r.map_or_else(ReglageResaDto::default, |r| ReglageResaDto {
        retrait_avance_minutes: r.0,
        mise_en_place_jours: r.1,
    }))
}

/// Un véhicule ne se réserve ni ne se retire sans conducteur autorisé, assurance et contrôle technique valides à la date de
/// fin (CRM-17, CRM-18). Sans effet sur un bien qui n'est pas un véhicule. À appeler aussi à la création de la réservation.
pub(crate) async fn controle_vehicule(
    c: &mut PgConnection,
    etab: Uuid,
    conducteur: Uuid,
    bien: Uuid,
    fin: DateTime<Utc>,
) -> Result<(), EntDbError> {
    let v: Option<(String, bool, bool, NaiveDate)> = sqlx::query_as(
        "SELECT permis,
                COALESCE(assurance_jusqu_au >= ent_aujourdhui_etab($1, $3), true),
                COALESCE(controle_jusqu_au >= ent_aujourdhui_etab($1, $3), true),
                ent_aujourdhui_etab($1, $3)
           FROM ent_materiel_resa_vehicule WHERE etablissement_id = $1 AND bien_id = $2",
    )
    .bind(etab)
    .bind(bien)
    .bind(fin)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    let Some((permis, assurance, controle, jour)) = v else {
        return Ok(());
    };
    if !assurance {
        return Err(refus("L'assurance du véhicule ne couvre pas cette date."));
    }
    if !controle {
        return Err(refus(
            "Le contrôle technique du véhicule n'est pas valable à cette date.",
        ));
    }
    let autorise: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_agent ag
           JOIN ent_personne p ON p.etablissement_id = ag.etablissement_id AND p.id = ag.personne_id
           JOIN ent_agent_qualification q ON q.etablissement_id = ag.etablissement_id AND q.agent_id = ag.id
          WHERE ag.etablissement_id = $1 AND p.user_id = $2 AND p.fusionnee_dans IS NULL
            AND (q.code = $3 OR ($3 = 'permis_b' AND q.code = 'permis_transport'))
            AND q.annule_le IS NULL AND (q.valable_jusqu_au IS NULL OR q.valable_jusqu_au >= $4))",
    )
    .bind(etab)
    .bind(conducteur)
    .bind(permis)
    .bind(jour)
    .fetch_one(c)
    .await
    .map_err(db)?;
    if autorise {
        Ok(())
    } else {
        Err(refus(
            "Aucun permis valable enregistré au dossier du conducteur.",
        ))
    }
}

#[derive(FromRow)]
struct LigneResa {
    id: Uuid,
    bien_id: Uuid,
    etiquette: String,
    libelle: String,
    debut: DateTime<Utc>,
    fin: DateTime<Utc>,
    intitule: String,
    mienne: bool,
    vehicule: bool,
    retire: bool,
    rendu: bool,
    constat_retour: Option<String>,
    conflit: Option<String>,
}

#[derive(FromRow)]
struct Verrou {
    demandeur_user_id: Uuid,
    bien_id: Uuid,
    debut: DateTime<Utc>,
    fin: DateTime<Utc>,
    statut: String,
    intitule: String,
}

/// La réservation, verrouillée, pour son auteur ou un gestionnaire.
async fn verrouiller(
    c: &mut PgConnection,
    a: &Acteur<'_>,
    id: Uuid,
    gerer: bool,
) -> Result<Verrou, EntDbError> {
    let v = sqlx::query_as::<_, Verrou>(
        "SELECT demandeur_user_id, bien_id, debut, fin, statut, intitule FROM ent_materiel_reservation
          WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(a.etablissement_id)
    .bind(id)
    .fetch_optional(c)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    if v.demandeur_user_id != a.user_id && !gerer {
        return Err(interdit());
    }
    Ok(v)
}

async fn journal(
    c: &mut PgConnection,
    a: &Acteur<'_>,
    bien: Uuid,
    action: &str,
) -> Result<(), EntDbError> {
    sqlx::query("INSERT INTO ent_materiel_journal (id, etablissement_id, bien_id, action, par_user_id) VALUES ($1,$2,$3,$4,$5)")
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(bien)
        .bind(action)
        .bind(a.user_id)
        .execute(c)
        .await
        .map_err(db)?;
    Ok(())
}

const LIBRE: &str = "b.etablissement_id = $1 AND b.reservable AND b.etat = 'en_service'
    AND NOT EXISTS (SELECT 1 FROM ent_materiel_reservation x WHERE x.etablissement_id = b.etablissement_id AND x.bien_id = b.id
                     AND x.statut = 'confirmee' AND tstzrange(x.debut, x.fin) && tstzrange($3, $4))
    AND NOT EXISTS (SELECT 1 FROM ent_materiel_pret p WHERE p.etablissement_id = b.etablissement_id AND p.bien_id = b.id
                     AND p.retour_le IS NULL)";

impl PgEnt {
    /// Mes réservations (toutes pour un gestionnaire) : en cours, à venir, récentes ou encore dehors.
    pub async fn resa_tableau(&self, a: &Acteur<'_>) -> Result<ResaTableauDto, EntDbError> {
        let gerer = self.materiel_signaler(a).await?;
        let mut t = tx(self, a).await?;
        if gerer {
            crate::materiel_pilotage::materiel_pilotage_tracer(
                &mut t,
                a,
                "reservations",
                None,
                None,
            )
            .await?;
        }
        let reglage = reglage(&mut t, a.etablissement_id).await?;
        let l = sqlx::query_as::<_, LigneResa>(
            "SELECT r.id, r.bien_id, b.etiquette, b.libelle, r.debut, r.fin, r.intitule, (r.demandeur_user_id = $2) AS mienne,
                    (v.bien_id IS NOT NULL) AS vehicule, (w.pret_id IS NOT NULL) AS retire,
                    (p.retour_le IS NOT NULL) AS rendu, w.constat_retour, k.motif AS conflit
               FROM ent_materiel_reservation r
               JOIN ent_materiel_bien b ON b.etablissement_id = r.etablissement_id AND b.id = r.bien_id
               LEFT JOIN ent_materiel_resa_vehicule v ON v.etablissement_id = r.etablissement_id AND v.bien_id = r.bien_id
               LEFT JOIN ent_materiel_resa_retrait w ON w.reservation_id = r.id
               LEFT JOIN ent_materiel_pret p ON p.id = w.pret_id
               LEFT JOIN ent_materiel_resa_conflit k ON k.reservation_id = r.id AND k.regle_le IS NULL
              WHERE r.etablissement_id = $1 AND r.statut = 'confirmee' AND ($3 OR r.demandeur_user_id = $2)
                AND (r.fin > now() - interval '7 days' OR (w.pret_id IS NOT NULL AND p.retour_le IS NULL))
              ORDER BY r.debut LIMIT 500",
        )
        .bind(a.etablissement_id)
        .bind(a.user_id)
        .bind(gerer)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(ResaTableauDto {
            gerer,
            reglage,
            reservations: l
                .into_iter()
                .map(|r| ResaDto {
                    id: r.id,
                    bien_id: r.bien_id,
                    etiquette: r.etiquette,
                    libelle: r.libelle,
                    debut: r.debut,
                    fin: r.fin,
                    intitule: r.intitule,
                    mienne: r.mienne,
                    vehicule: r.vehicule,
                    retire: r.retire,
                    rendu: r.rendu,
                    constat_retour: r.constat_retour,
                    conflit: r.conflit,
                })
                .collect(),
        })
    }

    /// Retire le matériel réservé : prêt court au nom du réservant (RSM-122).
    pub async fn resa_retirer(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        s: RetraitSaisieDto,
    ) -> Result<(), EntDbError> {
        let gerer = self.materiel_signaler(a).await?;
        let etat_depart = texte_opt(s.etat_depart.as_deref(), 200)?;
        let mut t = tx(self, a).await?;
        let r = verrouiller(&mut t, a, id, gerer).await?;
        let avance = reglage(&mut t, a.etablissement_id)
            .await?
            .retrait_avance_minutes;
        let maintenant = Utc::now();
        if r.statut != "confirmee" || maintenant >= r.fin {
            return Err(refus("Cette réservation est annulée ou terminée."));
        }
        if maintenant < r.debut - chrono::Duration::minutes(i64::from(avance)) {
            return Err(refus("Il est trop tôt pour retirer ce matériel."));
        }
        let (etat,): (String,) = sqlx::query_as(
            "SELECT etat FROM ent_materiel_bien WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(a.etablissement_id)
        .bind(r.bien_id)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        if etat != "en_service" {
            return Err(refus("Ce matériel n'est plus en service."));
        }
        let pris: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_materiel_resa_retrait WHERE reservation_id = $2)
                 OR EXISTS (SELECT 1 FROM ent_materiel_pret WHERE etablissement_id = $1 AND bien_id = $3 AND retour_le IS NULL)",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(r.bien_id)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        if pris {
            return Err(refus("Ce matériel n'est pas encore rendu."));
        }
        controle_vehicule(
            &mut t,
            a.etablissement_id,
            r.demandeur_user_id,
            r.bien_id,
            r.fin,
        )
        .await?;
        let vehicule: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_materiel_resa_vehicule WHERE etablissement_id = $1 AND bien_id = $2)")
            .bind(a.etablissement_id)
            .bind(r.bien_id)
            .fetch_one(&mut *t)
            .await
            .map_err(db)?;
        if vehicule && s.km_depart.is_none_or(|k| k < 0) {
            return Err(invalide());
        }
        let pret = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_materiel_pret (id, etablissement_id, bien_id, user_id, debut, retour_prevu, etat_depart, cree_par_user_id)
             VALUES ($1,$2,$3,$4, ent_aujourdhui_etab($2), GREATEST(ent_aujourdhui_etab($2), ent_aujourdhui_etab($2, $5)), $6, $7)",
        )
        .bind(pret)
        .bind(a.etablissement_id)
        .bind(r.bien_id)
        .bind(r.demandeur_user_id)
        .bind(r.fin)
        .bind(&etat_depart)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        sqlx::query("INSERT INTO ent_materiel_resa_retrait (reservation_id, etablissement_id, pret_id, retire_par) VALUES ($1,$2,$3,$4)")
            .bind(id)
            .bind(a.etablissement_id)
            .bind(pret)
            .bind(a.user_id)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        if vehicule {
            sqlx::query("INSERT INTO ent_materiel_resa_carnet (reservation_id, etablissement_id, bien_id, conducteur_user_id, km_depart) VALUES ($1,$2,$3,$4,$5)")
                .bind(id)
                .bind(a.etablissement_id)
                .bind(r.bien_id)
                .bind(r.demandeur_user_id)
                .bind(s.km_depart)
                .execute(&mut *t)
                .await
                .map_err(db)?;
        }
        journal(&mut t, a, r.bien_id, "prete").await?;
        t.commit().await.map_err(db)
    }

    /// Rend le matériel avec son constat ; la fin de la réservation est ramenée à maintenant (RSM-123).
    pub async fn resa_rendre(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        s: RenduSaisieDto,
    ) -> Result<(), EntDbError> {
        let gerer = self.materiel_signaler(a).await?;
        if !CONSTATS.contains(&s.constat.as_str()) {
            return Err(invalide());
        }
        let observation = texte_opt(s.observation.as_deref(), 500)?;
        let incident = texte_opt(s.incident.as_deref(), 20)?;
        if (s.constat != "bon" && observation.is_none())
            || incident.as_deref().is_some_and(|i| !INCIDENTS.contains(&i))
        {
            return Err(invalide());
        }
        let mut t = tx(self, a).await?;
        let r = verrouiller(&mut t, a, id, gerer).await?;
        let pret: Uuid = sqlx::query_scalar(
            "SELECT p.id FROM ent_materiel_resa_retrait w JOIN ent_materiel_pret p ON p.id = w.pret_id
              WHERE w.etablissement_id = $1 AND w.reservation_id = $2 AND p.retour_le IS NULL FOR UPDATE OF p",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?
        .ok_or_else(conflit)?;
        let carnet: Option<i32> = sqlx::query_scalar(
            "SELECT km_depart FROM ent_materiel_resa_carnet WHERE etablissement_id = $1 AND reservation_id = $2 AND km_retour IS NULL",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?;
        if let Some(depart) = carnet {
            let Some(km) = s.km_retour.filter(|k| *k >= depart) else {
                return Err(invalide());
            };
            sqlx::query("UPDATE ent_materiel_resa_carnet SET km_retour = $3, incident = $4, observation = $5 WHERE etablissement_id = $1 AND reservation_id = $2")
                .bind(a.etablissement_id)
                .bind(id)
                .bind(km)
                .bind(&incident)
                .bind(&observation)
                .execute(&mut *t)
                .await
                .map_err(db)?;
        }
        let etat_retour: String = match &observation {
            Some(o) => format!("{} : {o}", s.constat).chars().take(200).collect(),
            None => s.constat.clone(),
        };
        sqlx::query("UPDATE ent_materiel_pret SET retour_le = GREATEST(debut, ent_aujourdhui_etab($1)), etat_retour = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(a.etablissement_id)
            .bind(pret)
            .bind(etat_retour)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        sqlx::query("UPDATE ent_materiel_resa_retrait SET rendu_par = $3, constat_retour = $4, observation = $5 WHERE etablissement_id = $1 AND reservation_id = $2")
            .bind(a.etablissement_id)
            .bind(id)
            .bind(a.user_id)
            .bind(&s.constat)
            .bind(&observation)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        sqlx::query("UPDATE ent_materiel_reservation SET fin = LEAST(fin, GREATEST(now(), debut + interval '1 minute')), version = version + 1 WHERE etablissement_id = $1 AND id = $2")
            .bind(a.etablissement_id)
            .bind(id)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        journal(&mut t, a, r.bien_id, "rendu").await?;
        t.commit().await.map_err(db)
    }

    /// Biens de même catégorie libres sur la plage d'une réservation en conflit.
    pub async fn resa_remplacements(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<Vec<RemplacementDto>, EntDbError> {
        let gerer = self.materiel_signaler(a).await?;
        let mut t = tx(self, a).await?;
        let r = verrouiller(&mut t, a, id, gerer).await?;
        let l: Vec<(Uuid, String, String)> = sqlx::query_as(&format!(
            "SELECT b.id, b.etiquette, b.libelle FROM ent_materiel_bien b WHERE {LIBRE}
               AND b.categorie = (SELECT categorie FROM ent_materiel_bien WHERE etablissement_id = $1 AND id = $2)
             ORDER BY b.etiquette LIMIT 50"
        ))
        .bind(a.etablissement_id)
        .bind(r.bien_id)
        .bind(r.debut)
        .bind(r.fin)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(bien_id, etiquette, libelle)| RemplacementDto {
                bien_id,
                etiquette,
                libelle,
            })
            .collect())
    }

    /// Reporte une réservation en conflit sur un autre bien libre (CRM-16).
    pub async fn resa_remplacer(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        s: RemplacerDto,
    ) -> Result<(), EntDbError> {
        let gerer = self.materiel_signaler(a).await?;
        let mut t = tx(self, a).await?;
        let r = verrouiller(&mut t, a, id, gerer).await?;
        let en_conflit: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_materiel_resa_conflit WHERE etablissement_id = $1 AND reservation_id = $2 AND regle_le IS NULL)")
            .bind(a.etablissement_id)
            .bind(id)
            .fetch_one(&mut *t)
            .await
            .map_err(db)?;
        if r.statut != "confirmee" || !en_conflit {
            return Err(conflit());
        }
        let libre: bool = sqlx::query_scalar(&format!(
            "SELECT EXISTS (SELECT 1 FROM ent_materiel_bien b WHERE {LIBRE} AND b.id = $2)"
        ))
        .bind(a.etablissement_id)
        .bind(s.bien_id)
        .bind(r.debut)
        .bind(r.fin)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        if !libre {
            return Err(refus("Ce matériel n'est pas libre sur la plage."));
        }
        controle_vehicule(
            &mut t,
            a.etablissement_id,
            r.demandeur_user_id,
            s.bien_id,
            r.fin,
        )
        .await?;
        let nouvelle = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_materiel_reservation (id, etablissement_id, bien_id, debut, fin, demandeur_user_id, intitule) VALUES ($1,$2,$3,$4,$5,$6,$7)")
            .bind(nouvelle)
            .bind(a.etablissement_id)
            .bind(s.bien_id)
            .bind(r.debut)
            .bind(r.fin)
            .bind(r.demandeur_user_id)
            .bind(&r.intitule)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        // Le conflit est réglé avant l'annulation : le déclencheur d'annulation ne le réécrit pas.
        sqlx::query("UPDATE ent_materiel_resa_conflit SET regle_le = now(), issue = 'remplace', remplacement_id = $3 WHERE etablissement_id = $1 AND reservation_id = $2")
            .bind(a.etablissement_id)
            .bind(id)
            .bind(nouvelle)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        sqlx::query("UPDATE ent_materiel_reservation SET statut = 'annulee', annule_par_user_id = $3, annule_le = now(), version = version + 1 WHERE etablissement_id = $1 AND id = $2")
            .bind(a.etablissement_id)
            .bind(id)
            .bind(a.user_id)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        t.commit().await.map_err(db)
    }

    pub async fn resa_reglage(
        &self,
        a: &Acteur<'_>,
        s: ReglageResaDto,
    ) -> Result<ReglageResaDto, EntDbError> {
        self.materiel_gerer(a).await?;
        if !(0..=1440).contains(&s.retrait_avance_minutes)
            || !(0..=14).contains(&s.mise_en_place_jours)
        {
            return Err(invalide());
        }
        let mut t = tx(self, a).await?;
        sqlx::query(
            "INSERT INTO ent_materiel_resa_reglage (etablissement_id, retrait_avance_minutes, mise_en_place_jours, modifie_par)
             VALUES ($1,$2,$3,$4) ON CONFLICT (etablissement_id) DO UPDATE SET retrait_avance_minutes = $2,
             mise_en_place_jours = $3, modifie_par = $4, modifie_le = now()",
        )
        .bind(a.etablissement_id)
        .bind(s.retrait_avance_minutes)
        .bind(s.mise_en_place_jours)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(s)
    }

    /// Déclare un bien comme véhicule (permis exigé, échéances).
    pub async fn resa_vehicule(
        &self,
        a: &Acteur<'_>,
        s: VehiculeSaisieDto,
    ) -> Result<(), EntDbError> {
        self.materiel_gerer(a).await?;
        if !["permis_b", "permis_transport"].contains(&s.permis.as_str()) {
            return Err(invalide());
        }
        let mut t = tx(self, a).await?;
        let existe: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_materiel_bien WHERE etablissement_id = $1 AND id = $2)")
            .bind(a.etablissement_id)
            .bind(s.bien_id)
            .fetch_one(&mut *t)
            .await
            .map_err(db)?;
        if !existe {
            return Err(introuvable());
        }
        sqlx::query(
            "INSERT INTO ent_materiel_resa_vehicule (etablissement_id, bien_id, permis, assurance_jusqu_au, controle_jusqu_au)
             VALUES ($1,$2,$3,$4,$5) ON CONFLICT (etablissement_id, bien_id) DO UPDATE SET permis = $3,
             assurance_jusqu_au = $4, controle_jusqu_au = $5",
        )
        .bind(a.etablissement_id)
        .bind(s.bien_id)
        .bind(&s.permis)
        .bind(s.assurance_jusqu_au)
        .bind(s.controle_jusqu_au)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)
    }

    /// Carnet de bord : tout pour un gestionnaire, mes trajets sinon (R-RM40).
    pub async fn resa_carnet(&self, a: &Acteur<'_>) -> Result<Vec<CarnetLigneDto>, EntDbError> {
        let gerer = self.materiel_signaler(a).await?;
        #[derive(FromRow)]
        struct Ligne {
            etiquette: String,
            le: DateTime<Utc>,
            conducteur: Option<String>,
            km_depart: i32,
            km_retour: Option<i32>,
            incident: Option<String>,
            observation: Option<String>,
        }
        let mut t = tx(self, a).await?;
        if gerer {
            crate::materiel_pilotage::materiel_pilotage_tracer(&mut t, a, "carnet", None, None)
                .await?;
        }
        let l = sqlx::query_as::<_, Ligne>(
            "SELECT b.etiquette, c.le, c.km_depart, c.km_retour, c.incident, c.observation,
                    (SELECT p.nom || ' ' || COALESCE(p.prenom, '') FROM ent_personne p WHERE p.etablissement_id = c.etablissement_id
                       AND p.user_id = c.conducteur_user_id AND p.fusionnee_dans IS NULL LIMIT 1) AS conducteur
               FROM ent_materiel_resa_carnet c
               JOIN ent_materiel_bien b ON b.etablissement_id = c.etablissement_id AND b.id = c.bien_id
              WHERE c.etablissement_id = $1 AND ($3 OR c.conducteur_user_id = $2)
              ORDER BY c.le DESC LIMIT 200",
        )
        .bind(a.etablissement_id)
        .bind(a.user_id)
        .bind(gerer)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|c| CarnetLigneDto {
                etiquette: c.etiquette,
                le: c.le,
                conducteur: c.conducteur,
                km_depart: c.km_depart,
                km_retour: c.km_retour,
                incident: c.incident,
                observation: c.observation,
            })
            .collect())
    }

    /// Salles à préparer dans les sept prochains jours, d'après les réservations confirmées (RSM-242).
    pub async fn resa_mises_en_place(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Vec<MiseEnPlaceDto>, EntDbError> {
        self.materiel_signaler(a).await?;
        #[derive(FromRow)]
        struct Ligne {
            id: Uuid,
            salle: String,
            debut: DateTime<Utc>,
            fin: DateTime<Utc>,
            consigne: String,
            effectif: Option<i32>,
            a_faire_le: NaiveDate,
            fait: bool,
            interventions: i64,
        }
        let mut t = tx(self, a).await?;
        let jours = reglage(&mut t, a.etablissement_id)
            .await?
            .mise_en_place_jours;
        let l = sqlx::query_as::<_, Ligne>(
            "SELECT r.id, s.libelle AS salle, r.debut, r.fin, r.mise_en_place AS consigne, r.effectif,
                    ent_aujourdhui_etab($1, r.debut) - $2::int AS a_faire_le,
                    COALESCE(m.version_faite = r.version, false) AS fait,
                    (SELECT count(*) FROM ent_materiel_intervention i WHERE i.etablissement_id = r.etablissement_id
                       AND i.etat IN ('ouverte', 'en_cours') AND lower(i.lieu_libelle) = lower(s.libelle)) AS interventions
               FROM ent_agenda_reservation r
               JOIN ent_salle s ON s.etablissement_id = r.etablissement_id AND s.id = r.salle_id
               LEFT JOIN ent_materiel_resa_mise_en_place m ON m.reservation_id = r.id
              WHERE r.etablissement_id = $1 AND r.statut = 'confirmee' AND r.mise_en_place IS NOT NULL AND r.fin > now()
                AND ent_aujourdhui_etab($1, r.debut) - $2::int <= ent_aujourdhui_etab($1) + 7
              ORDER BY r.debut, s.libelle LIMIT 300",
        )
        .bind(a.etablissement_id)
        .bind(i32::from(jours))
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|m| MiseEnPlaceDto {
                reservation_id: m.id,
                salle: m.salle,
                debut: m.debut,
                fin: m.fin,
                consigne: m.consigne,
                effectif: m.effectif,
                a_faire_le: m.a_faire_le,
                fait: m.fait,
                interventions_ouvertes: m.interventions,
            })
            .collect())
    }

    /// « Fait », en un geste.
    pub async fn resa_mise_en_place_faite(
        &self,
        a: &Acteur<'_>,
        reservation: Uuid,
    ) -> Result<(), EntDbError> {
        self.materiel_signaler(a).await?;
        let mut t = tx(self, a).await?;
        let n = sqlx::query(
            "INSERT INTO ent_materiel_resa_mise_en_place (reservation_id, etablissement_id, version_faite, fait_par)
             SELECT id, etablissement_id, version, $3 FROM ent_agenda_reservation
              WHERE etablissement_id = $1 AND id = $2 AND statut = 'confirmee' AND mise_en_place IS NOT NULL
             ON CONFLICT (reservation_id) DO UPDATE SET version_faite = EXCLUDED.version_faite, fait_par = $3, fait_le = now()",
        )
        .bind(a.etablissement_id)
        .bind(reservation)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        t.commit().await.map_err(db)
    }
}
