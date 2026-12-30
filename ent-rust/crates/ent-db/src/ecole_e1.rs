//! Socle 50 (premier degré), lot E50-1 — appel par demi-journée.
//! Conception : `docs/socles/50_PREMIER_DEGRE.md` §5. Droits de ce lot : faire l'appel de toute classe de l'école
//! = `appel.faire_tout` ; rouvrir un appel clôturé = `appel.corriger` ; lire = l'un des deux ou `assiduite.suivre`.
//! (Le droit « sa propre classe » arrive avec le service d'enseignement partagé, lot E50-5.)

use chrono::{NaiveDate, NaiveTime};
use domain_eleve::{
    compter_non_justifiees, periode_comptage, valider_ligne, AbsenceDemiJournee, DemiJournee,
    RefusLigne, StatutAppel,
};
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use uuid::Uuid;

use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::TenantTx;

fn invalide(msg: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Invalide, msg)
}
fn conflit(msg: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Conflit, msg)
}
fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Domain(crate::pg_err::map_sqlx("ecole_e1", e))
}

#[derive(Debug, Clone, Serialize)]
pub struct AppelEcole {
    pub id: Uuid,
    pub classe_id: Uuid,
    pub jour: NaiveDate,
    pub demi_journee: String,
    pub cloture: bool,
    pub lignes: Vec<LigneAppelEcole>,
    /// Élèves de la classe ce jour-là, avec leur ligne si elle est saisie.
    pub attendus: Vec<Uuid>,
    /// Élèves en sortie scolaire sur la demi-journée (socle 42).
    pub en_sortie: Vec<Uuid>,
    /// Élèves remis à une personne pendant la demi-journée (socle 14).
    pub departs: Vec<crate::ecole_e1b::DepartEcole>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LigneAppelEcole {
    pub eleve_id: Uuid,
    pub statut: String,
    pub heure_arrivee: Option<NaiveTime>,
    pub motif: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LigneAppelSaisie {
    pub eleve_id: Uuid,
    pub statut: String,
    pub heure_arrivee: Option<NaiveTime>,
    pub motif: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CompteAbsences {
    pub eleve_id: Uuid,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    pub non_justifiees: usize,
    pub seuil: i16,
    pub seuil_atteint: bool,
}

impl PgEnt {
    fn exiger_appel_ecole_faire(role: &str) -> Result<(), EntDbError> {
        if Self::porte_classe_ouverte(role, Action::AppelFaireTout) {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }
    fn exiger_appel_ecole_lire(role: &str) -> Result<(), EntDbError> {
        if [
            Action::AppelFaireTout,
            Action::AppelCorriger,
            Action::AssiduiteSuivre,
        ]
        .into_iter()
        .any(|a| Self::peut_etablissement(role, a))
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Élèves attendus à l'appel d'une classe un jour donné : affectations en cours, hors élèves sortis (la sortie ne
    /// ferme pas l'affectation ; même règle que la liste de la classe, pour que chaque attendu soit visible).
    async fn eleves_attendus(
        tx: &mut TenantTx<'_>,
        etab: Uuid,
        classe: Uuid,
        jour: NaiveDate,
    ) -> Result<Vec<Uuid>, EntDbError> {
        sqlx::query_scalar(
            "SELECT DISTINCT a.eleve_id FROM public.ent_affectation a
              WHERE a.etablissement_id = $1 AND a.classe_id = $2 AND a.date_debut <= $3
                AND (a.date_fin IS NULL OR a.date_fin >= $3)
                AND NOT EXISTS (SELECT 1 FROM public.ent_eleve e
                                 WHERE e.id = a.eleve_id AND e.etablissement_id = a.etablissement_id
                                   AND e.date_sortie IS NOT NULL AND e.date_sortie <= $3)
              ORDER BY a.eleve_id",
        )
        .bind(etab)
        .bind(classe)
        .bind(jour)
        .fetch_all(&mut **tx)
        .await
        .map_err(db)
    }

    async fn appel_lire_tx(
        tx: &mut TenantTx<'_>,
        etab: Uuid,
        appel: Uuid,
    ) -> Result<AppelEcole, EntDbError> {
        let a = sqlx::query(
            "SELECT id, classe_id, jour, demi_journee, cloture_le FROM public.ent_ecole_appel
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(appel)
        .fetch_optional(&mut **tx)
        .await
        .map_err(db)?
        .ok_or(EntDbError::Refus(RefusMetier::Invalide, "appel inconnu"))?;
        let (classe, jour): (Uuid, NaiveDate) = (a.get("classe_id"), a.get("jour"));
        let lignes = sqlx::query(
            "SELECT eleve_id, statut, heure_arrivee, motif FROM public.ent_ecole_appel_ligne
              WHERE etablissement_id = $1 AND appel_id = $2 ORDER BY eleve_id",
        )
        .bind(etab)
        .bind(appel)
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?
        .iter()
        .map(|r| LigneAppelEcole {
            eleve_id: r.get("eleve_id"),
            statut: r.get("statut"),
            heure_arrivee: r.get("heure_arrivee"),
            motif: r.get("motif"),
        })
        .collect();
        let attendus = Self::eleves_attendus(tx, etab, classe, jour).await?;
        let demi: String = a.get("demi_journee");
        let en_sortie =
            crate::ecole_e1b::eleves_en_sortie(tx, etab, &attendus, jour, &demi).await?;
        let departs =
            crate::ecole_e1b::departs_de_la_demi_journee(tx, etab, &attendus, jour, &demi).await?;
        Ok(AppelEcole {
            id: a.get("id"),
            classe_id: classe,
            jour,
            demi_journee: demi,
            cloture: a
                .get::<Option<chrono::DateTime<chrono::Utc>>, _>("cloture_le")
                .is_some(),
            lignes,
            attendus,
            en_sortie,
            departs,
        })
    }

    /// Ouvre l'appel d'une classe pour une demi-journée (idempotent : rend la séance existante).
    pub async fn ecole_appel_ouvrir_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        user_id: Uuid,
        classe_id: Uuid,
        jour: NaiveDate,
        demi_journee: &str,
    ) -> Result<AppelEcole, EntDbError> {
        Self::exiger_appel_ecole_faire(role)?;
        let dj = DemiJournee::parse(demi_journee)
            .ok_or(invalide("demi-journée : matin ou après-midi"))?;
        if jour > domain_eleve::horloge::jour_paris() {
            return Err(invalide("pas d'appel pour un jour à venir"));
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        Self::acces_classe(
            &mut tx,
            etablissement_id,
            role,
            user_id,
            classe_id,
            jour,
            Action::AppelFaireTout,
        )
        .await?;
        let profil = sqlx::query(
            "SELECT p.ouvert_lun, p.ouvert_mar, p.ouvert_mer, p.ouvert_jeu, p.ouvert_ven, p.ouvert_sam, p.ouvert_dim
               FROM public.ent_classe c
               JOIN public.ent_ecole_profil p ON p.etablissement_id = c.etablissement_id AND p.site_id = c.site_id
              WHERE c.etablissement_id = $1 AND c.id = $2",
        )
        .bind(etablissement_id)
        .bind(classe_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(invalide("classe inconnue ou site sans profil d'école"))?;
        let jours = domain_eleve::JoursMasque {
            lun: profil.get("ouvert_lun"),
            mar: profil.get("ouvert_mar"),
            mer: profil.get("ouvert_mer"),
            jeu: profil.get("ouvert_jeu"),
            ven: profil.get("ouvert_ven"),
            sam: profil.get("ouvert_sam"),
            dim: profil.get("ouvert_dim"),
        };
        let site: Uuid = sqlx::query_scalar(
            "SELECT site_id FROM public.ent_classe WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etablissement_id)
        .bind(classe_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !crate::ecole_e1b::jours_ecole_le(&mut tx, etablissement_id, site, jour, jours)
            .await?
            .actif_le(jour)
        {
            return Err(invalide("l'école n'a pas classe ce jour-là"));
        }
        if crate::ecole_tableau::jour_sans_classe(&mut tx, etablissement_id, site, jour)
            .await?
            .is_some()
        {
            return Err(invalide(
                "pas de classe ce jour-là (férié, vacances ou fermeture)",
            ));
        }
        let existant: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM public.ent_ecole_appel
              WHERE etablissement_id = $1 AND classe_id = $2 AND jour = $3 AND demi_journee = $4",
        )
        .bind(etablissement_id)
        .bind(classe_id)
        .bind(jour)
        .bind(dj.as_str())
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let id = match existant {
            Some(id) => id,
            None => {
                let id = Uuid::new_v4();
                sqlx::query(
                    "INSERT INTO public.ent_ecole_appel (id, etablissement_id, classe_id, jour, demi_journee, ouvert_par)
                     VALUES ($1, $2, $3, $4, $5, $6)",
                )
                .bind(id)
                .bind(etablissement_id)
                .bind(classe_id)
                .bind(jour)
                .bind(dj.as_str())
                .bind(user_id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                sqlx::query(
                    "INSERT INTO public.ent_ecole_appel_journal (id, etablissement_id, appel_id, action, par_user_id)
                     VALUES ($1, $2, $3, 'ouverture', $4)",
                )
                .bind(Uuid::new_v4())
                .bind(etablissement_id)
                .bind(id)
                .bind(user_id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                id
            }
        };
        let mut r = Self::appel_lire_tx(&mut tx, etablissement_id, id).await?;
        if !r.cloture {
            crate::ecole_e1b::preremplir_tx(
                &mut tx,
                etablissement_id,
                id,
                &r.attendus,
                jour,
                dj.as_str(),
                user_id,
            )
            .await?;
            r = Self::appel_lire_tx(&mut tx, etablissement_id, id).await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// Saisit (ou corrige, tant que l'appel n'est pas clôturé) des lignes d'appel.
    pub async fn ecole_appel_saisir_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        user_id: Uuid,
        appel_id: Uuid,
        lignes: &[LigneAppelSaisie],
    ) -> Result<AppelEcole, EntDbError> {
        Self::exiger_appel_ecole_faire(role)?;
        if lignes.is_empty() {
            return Err(invalide("aucune ligne à saisir"));
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let a = Self::appel_lire_tx(&mut tx, etablissement_id, appel_id).await?;
        Self::acces_classe(
            &mut tx,
            etablissement_id,
            role,
            user_id,
            a.classe_id,
            a.jour,
            Action::AppelFaireTout,
        )
        .await?;
        if a.cloture {
            return Err(conflit("appel clôturé : le rouvrir d'abord"));
        }
        for l in lignes {
            let statut = StatutAppel::parse(&l.statut)
                .ok_or(invalide("statut : présent, absent ou retard"))?;
            let motif = l.motif.as_deref().unwrap_or("inconnu");
            valider_ligne(statut, l.heure_arrivee.is_some(), motif).map_err(|e| {
                invalide(match e {
                    RefusLigne::HeureManquante => "un retard porte son heure d'arrivée",
                    RefusLigne::HeureInattendue => "l'heure d'arrivée ne va qu'avec un retard",
                    RefusLigne::MotifInconnu => "motif d'absence inconnu (liste codée)",
                    RefusLigne::MotifSurPresent => "un élève présent n'a pas de motif",
                })
            })?;
            if !a.attendus.contains(&l.eleve_id) {
                return Err(invalide("élève non attendu dans cette classe ce jour-là"));
            }
            sqlx::query(
                "INSERT INTO public.ent_ecole_appel_ligne
                     (etablissement_id, appel_id, eleve_id, statut, heure_arrivee, motif, saisi_par)
                 VALUES ($1, $2, $3, $4, $5, $6, $7)
                 ON CONFLICT (etablissement_id, appel_id, eleve_id) DO UPDATE SET
                     statut = EXCLUDED.statut, heure_arrivee = EXCLUDED.heure_arrivee, motif = EXCLUDED.motif,
                     saisi_par = EXCLUDED.saisi_par, modifie_le = now()",
            )
            .bind(etablissement_id)
            .bind(appel_id)
            .bind(l.eleve_id)
            .bind(statut.as_str())
            .bind(l.heure_arrivee)
            .bind(motif)
            .bind(user_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        let r = Self::appel_lire_tx(&mut tx, etablissement_id, appel_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// Clôture l'appel : tous les élèves attendus ont une ligne.
    pub async fn ecole_appel_cloturer_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        user_id: Uuid,
        appel_id: Uuid,
    ) -> Result<AppelEcole, EntDbError> {
        Self::exiger_appel_ecole_faire(role)?;
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let a = Self::appel_lire_tx(&mut tx, etablissement_id, appel_id).await?;
        Self::acces_classe(
            &mut tx,
            etablissement_id,
            role,
            user_id,
            a.classe_id,
            a.jour,
            Action::AppelFaireTout,
        )
        .await?;
        if a.cloture {
            return Err(conflit("appel déjà clôturé"));
        }
        if a.attendus
            .iter()
            .any(|e| !a.lignes.iter().any(|l| l.eleve_id == *e))
        {
            return Err(conflit("des élèves attendus n'ont pas de ligne d'appel"));
        }
        // Double envoi : la seconde clôture attend la première, puis ne trouve plus d'appel ouvert.
        let closes = sqlx::query(
            "UPDATE public.ent_ecole_appel SET cloture_le = now(), cloture_par = $3
              WHERE etablissement_id = $1 AND id = $2 AND cloture_le IS NULL",
        )
        .bind(etablissement_id)
        .bind(appel_id)
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if closes == 0 {
            return Err(conflit("appel déjà clôturé"));
        }
        sqlx::query(
            "INSERT INTO public.ent_ecole_appel_journal (id, etablissement_id, appel_id, action, par_user_id)
             VALUES ($1, $2, $3, 'cloture', $4)",
        )
        .bind(Uuid::new_v4())
        .bind(etablissement_id)
        .bind(appel_id)
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let r = Self::appel_lire_tx(&mut tx, etablissement_id, appel_id).await?;
        // Les absences et retards constatés entrent dans la vie scolaire commune : la famille les voit, est
        // prévenue et les justifie comme au second degré. Même transaction que la clôture.
        self.ecole_appel_repercuter_tx(&mut tx, etablissement_id, &r, user_id)
            .await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// Rouvre un appel clôturé (droit `appel.corriger`), avec un motif codé, tracé au journal.
    pub async fn ecole_appel_rouvrir_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        user_id: Uuid,
        appel_id: Uuid,
        motif: &str,
    ) -> Result<AppelEcole, EntDbError> {
        if !Self::peut_etablissement(role, Action::AppelCorriger) {
            return Err(EntDbError::Forbidden);
        }
        if ![
            "erreur_saisie",
            "information_tardive",
            "demande_famille",
            "autre",
        ]
        .contains(&motif)
        {
            return Err(invalide("motif de réouverture : liste codée"));
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let a = Self::appel_lire_tx(&mut tx, etablissement_id, appel_id).await?;
        if !a.cloture {
            return Err(conflit("appel déjà ouvert"));
        }
        sqlx::query(
            "UPDATE public.ent_ecole_appel SET cloture_le = NULL, cloture_par = NULL
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etablissement_id)
        .bind(appel_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "INSERT INTO public.ent_ecole_appel_journal (id, etablissement_id, appel_id, action, motif, par_user_id)
             VALUES ($1, $2, $3, 'reouverture', $4, $5)",
        )
        .bind(Uuid::new_v4())
        .bind(etablissement_id)
        .bind(appel_id)
        .bind(motif)
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let r = Self::appel_lire_tx(&mut tx, etablissement_id, appel_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    pub async fn ecole_appel_lire(
        &self,
        etablissement_id: Uuid,
        role: &str,
        appel_id: Uuid,
    ) -> Result<AppelEcole, EntDbError> {
        Self::exiger_appel_ecole_lire(role)?;
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        Self::appel_lire_tx(&mut tx, etablissement_id, appel_id).await
    }

    /// Demi-journées d'absence sans motif légitime d'un élève, dans la période de comptage de son école
    /// (mois civil ou trente jours glissants) qui contient `jour`, comparées au seuil de l'école.
    /// Seuls les appels **clôturés** comptent.
    pub async fn ecole_absences_compter(
        &self,
        etablissement_id: Uuid,
        role: &str,
        eleve_id: Uuid,
        jour: NaiveDate,
    ) -> Result<CompteAbsences, EntDbError> {
        Self::exiger_appel_ecole_lire(role)?;
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        // Réglage de l'école où l'élève est affecté ce jour-là.
        let reglage = sqlx::query(
            "SELECT p.seuil_signalement, p.mois_signalement
               FROM public.ent_affectation a
               JOIN public.ent_classe c ON c.etablissement_id = a.etablissement_id AND c.id = a.classe_id
               JOIN public.ent_ecole_profil p ON p.etablissement_id = c.etablissement_id AND p.site_id = c.site_id
              WHERE a.etablissement_id = $1 AND a.eleve_id = $2 AND a.date_debut <= $3
                AND (a.date_fin IS NULL OR a.date_fin >= $3)
              LIMIT 1",
        )
        .bind(etablissement_id)
        .bind(eleve_id)
        .bind(jour)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(invalide("élève sans classe d'école ce jour-là"))?;
        let seuil: i16 = reglage.get("seuil_signalement");
        let mode: String = reglage.get("mois_signalement");
        let (debut, fin) = periode_comptage(&mode, jour);
        let rows = sqlx::query(
            "SELECT a.jour, a.demi_journee,
                    CASE WHEN x.qualification = 'non_valable' THEN 'inconnu' ELSE l.motif END AS motif
               FROM public.ent_ecole_appel_ligne l
               JOIN public.ent_ecole_appel a ON a.etablissement_id = l.etablissement_id AND a.id = l.appel_id
               LEFT JOIN LATERAL (
                    SELECT e.qualification FROM public.ent_asd_absence_seance s
                      JOIN public.ent_asd_absence e ON e.etablissement_id = s.etablissement_id AND e.id = s.absence_id
                     WHERE s.etablissement_id = l.etablissement_id AND s.appel_id = l.appel_id
                       AND s.eleve_id = l.eleve_id AND s.retiree_le IS NULL AND e.etat <> 'retire'
                     LIMIT 1) x ON true
              WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND l.statut = 'absent'
                AND a.cloture_le IS NOT NULL AND a.jour BETWEEN $3 AND $4
                AND COALESCE(x.qualification, '') NOT IN ('reputee_legitime', 'excuse_valable')",
        )
        .bind(etablissement_id)
        .bind(eleve_id)
        .bind(debut)
        .bind(fin)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let absences: Vec<AbsenceDemiJournee> = rows
            .iter()
            .filter_map(|r| {
                Some(AbsenceDemiJournee {
                    jour: r.get("jour"),
                    demi_journee: DemiJournee::parse(&r.get::<String, _>("demi_journee"))?,
                    motif: r.get("motif"),
                })
            })
            .collect();
        let n = compter_non_justifiees(&absences, debut, fin);
        Ok(CompteAbsences {
            eleve_id,
            debut,
            fin,
            non_justifiees: n,
            seuil,
            seuil_atteint: n as i64 >= i64::from(seuil),
        })
    }
}
