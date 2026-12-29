//! Socle 39 (stages), lot ST3 : **incidents, interruptions, ruptures** (`39_STAGES.md` §13.4, STG-261 à STG-269).
//!
//! * L'appel suit les dates écrites ici (`assiduite_attendus.rs`) : un jour arrêté ou « au lycée » n'est plus un jour
//!   « en stage ».
//! * **Droits** : accident, jour au lycée : référent, `stages.preparer` ou direction ; suspendre : direction,
//!   `stages.periodes.gerer` (DDF) ou `stages.preparer` ; interrompre et reprendre : `stages.preparer` ou direction
//!   (reprise après suspension : direction ou DDF) ; rompre et interdire : direction (`stages.parametrer`).
//! * Aucune donnée de santé ; le motif ne sort ni dans le journal du dossier, ni dans les courriels, ni dans les
//!   événements.

use chrono::{Datelike, Duration, NaiveDate, Weekday};
use domain_eleve::dossier_stage::est_ferie;
use ent_auth::Action;
use ent_types::stages::ChangerEtatOrganismeBody;
use ent_types::stages_incidents::*;
use serde_json::json;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::documents::CONVENTION_STAGE;
use crate::documents_natures::{titulaires_destinataires, vue_titulaires};
use crate::documents_signature_repo::jour_etab;
use crate::ref_commun::Acteur;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::stage_repo::ecriture;
use crate::stages_abri::abri_actif;
use crate::stages_st1::{evenement, fin, introuvable, personne_de, tenant};
use crate::stages_st1b::journaliser;

type R<T> = Result<T, EntDbError>;

fn refus(nature: RefusMetier, message: &'static str) -> EntDbError {
    EntDbError::Refus(nature, message)
}

fn motif_connu(liste: &[(&str, &str)], code: &str) -> R<()> {
    if liste.iter().any(|(c, _)| *c == code) {
        Ok(())
    } else {
        Err(refus(RefusMetier::Invalide, "motif inconnu"))
    }
}

fn ouvrable_declaration(j: NaiveDate) -> bool {
    j.weekday() != Weekday::Sun && !est_ferie(j)
}

/// 48 h hors dimanches et jours fériés (R412-4), comptées à partir du jour où le fait est connu.
fn echeance_declaration(connu: NaiveDate) -> NaiveDate {
    let mut j = connu;
    let mut reste = 2;
    while reste > 0 {
        j += Duration::days(1);
        if ouvrable_declaration(j) {
            reste -= 1;
        }
    }
    j
}

struct Contexte {
    eleve_id: Uuid,
    etat: String,
    du: Option<NaiveDate>,
    au: Option<NaiveDate>,
    referent_personne: Option<Uuid>,
    tuteur: Option<Uuid>,
    organisme: Option<Uuid>,
    dispositif: String,
    referent: bool,
    preparer: bool,
    direction: bool,
    ddf: bool,
    lecteur: bool,
}

impl Contexte {
    fn suivre(&self) -> bool {
        self.referent || self.preparer || self.direction
    }
    fn lire(&self) -> bool {
        self.suivre() || self.ddf || self.lecteur
    }
    fn exiger(&self, permis: bool) -> R<()> {
        if permis {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }
    fn exiger_etat(&self, admis: &[&str]) -> R<()> {
        if admis.contains(&self.etat.as_str()) {
            Ok(())
        } else {
            Err(refus(
                RefusMetier::Conflit,
                "l'état du dossier ne permet pas ce geste",
            ))
        }
    }
    fn dates(&self) -> R<(NaiveDate, NaiveDate)> {
        self.du
            .zip(self.au)
            .ok_or_else(|| refus(RefusMetier::Conflit, "le dossier n'a pas de dates"))
    }
}

/// Le dossier, verrouillé pour la transaction.
async fn verrou(conn: &mut PgConnection, etab: Uuid, stage: Uuid) -> R<String> {
    let l: Option<(String,)> = sqlx::query_as(
        "SELECT etat FROM ent_stage WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(etab)
    .bind(stage)
    .fetch_optional(conn)
    .await
    .map_err(ecriture)?;
    l.map(|l| l.0).ok_or_else(introuvable)
}

async fn changer_etat(conn: &mut PgConnection, etab: Uuid, stage: Uuid, etat: &str) -> R<()> {
    sqlx::query(
        "UPDATE ent_stage SET etat = $3, version = version + 1, modifie_le = now()
          WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(stage)
    .bind(etat)
    .execute(conn)
    .await
    .map_err(ecriture)?;
    Ok(())
}

impl PgEnt {
    async fn contexte_incidents(&self, a: &Acteur<'_>, stage: Uuid) -> R<Contexte> {
        let etab = a.etablissement_id;
        let preparer = self
            .a_action_etablissement(etab, a.user_id, a.role, Action::StagesPreparer)
            .await?;
        let direction = self
            .a_action_etablissement(etab, a.user_id, a.role, Action::StagesParametrer)
            .await?;
        let ddf = self
            .a_action_etablissement(etab, a.user_id, a.role, Action::StagesPeriodesGerer)
            .await?;
        let lecteur = self
            .peut_lire_stages_etablissement(etab, a.user_id, a.role)
            .await?;
        let mut tx = tenant(self.pool(), etab).await?;
        let l = sqlx::query(
            "SELECT eleve_id, etat, du, au, referent_personne_id, tuteur_contact_id, entreprise_id, dispositif_code
               FROM ent_stage WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(stage)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?
        .ok_or_else(introuvable)?;
        let moi = personne_de(&mut tx, etab, a.user_id).await?;
        fin(tx).await?;
        let referent_personne: Option<Uuid> = l.get("referent_personne_id");
        Ok(Contexte {
            eleve_id: l.get("eleve_id"),
            etat: l.get("etat"),
            du: l.get("du"),
            au: l.get("au"),
            referent_personne,
            tuteur: l.get("tuteur_contact_id"),
            organisme: l.get("entreprise_id"),
            dispositif: l.get("dispositif_code"),
            referent: moi.is_some() && moi == referent_personne,
            preparer,
            direction,
            ddf,
            lecteur,
        })
    }

    pub async fn incidents_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage: Uuid,
    ) -> R<IncidentsStageDto> {
        let c = self.contexte_incidents(a, stage).await?;
        c.exiger(c.lire())?;
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let aujourdhui = jour_etab(&mut tx, etab).await?;
        let l: Vec<(String, NaiveDate, Option<NaiveDate>, String)> = sqlx::query_as(
            "SELECT type, du, au, motif_code FROM ent_stage_arret
              WHERE etablissement_id = $1 AND stage_id = $2 ORDER BY du, cree_le",
        )
        .bind(etab)
        .bind(stage)
        .fetch_all(&mut *tx)
        .await
        .map_err(ecriture)?;
        let arrets: Vec<ArretStageDto> = l
            .into_iter()
            .map(|(type_arret, du, au, motif)| {
                // Le motif d'une violence ne se lit que du référent et de la direction.
                let voir =
                    c.referent || c.direction || (c.preparer && motif != "violence_harcelement");
                ArretStageDto {
                    type_arret,
                    du,
                    au,
                    motif_code: voir.then_some(motif),
                }
            })
            .collect();
        let jours: Vec<(NaiveDate,)> = sqlx::query_as(
            "SELECT jour FROM ent_stage_jour_lycee WHERE etablissement_id = $1 AND stage_id = $2 ORDER BY jour",
        )
        .bind(etab)
        .bind(stage)
        .fetch_all(&mut *tx)
        .await
        .map_err(ecriture)?;
        let acc = sqlx::query(
            "SELECT id, survenu_le, connu_le, lieu, circuit, echeance, piece_recue_le FROM ent_stage_accident
              WHERE etablissement_id = $1 AND stage_id = $2 ORDER BY survenu_le, cree_le",
        )
        .bind(etab)
        .bind(stage)
        .fetch_all(&mut *tx)
        .await
        .map_err(ecriture)?;
        let accidents = acc
            .iter()
            .map(|r| {
                let echeance: NaiveDate = r.get("echeance");
                let piece: Option<NaiveDate> = r.get("piece_recue_le");
                AccidentStageDto {
                    id: r.get("id"),
                    survenu_le: r.get("survenu_le"),
                    connu_le: r.get("connu_le"),
                    lieu: r.get("lieu"),
                    circuit: r.get("circuit"),
                    echeance,
                    piece_recue_le: piece,
                    en_retard: piece.is_none() && aujourdhui > echeance,
                }
            })
            .collect();
        let mut jours_a_rattraper = 0;
        if let (Some(du), Some(au)) = (c.du, c.au) {
            for j in du.iter_days().take_while(|j| *j <= au) {
                if !matches!(j.weekday(), Weekday::Sat | Weekday::Sun)
                    && !est_ferie(j)
                    && arrets
                        .iter()
                        .any(|x| x.du <= j && x.au.is_none_or(|f| j <= f))
                {
                    jours_a_rattraper += 1;
                }
            }
        }
        let interdit: Option<(bool,)> = sqlx::query_as(
            "SELECT etat = 'interdit' FROM ent_entreprise WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(c.organisme)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        let organisme_interdit = interdit.is_some_and(|x| x.0);
        let autres: Vec<(String,)> = if organisme_interdit {
            sqlx::query_as(
                "SELECT e.prenom || ' ' || e.nom FROM ent_stage s
                   JOIN ent_eleve e ON e.etablissement_id = s.etablissement_id AND e.id = s.eleve_id
                  WHERE s.etablissement_id = $1 AND s.entreprise_id = $2 AND s.id <> $3
                    AND s.etat NOT IN ('rompu', 'termine', 'evalue', 'clos', 'annule')
                    AND (s.au IS NULL OR s.au >= $4)
                  ORDER BY e.nom, e.prenom LIMIT 200",
            )
            .bind(etab)
            .bind(c.organisme)
            .bind(stage)
            .bind(aujourdhui)
            .fetch_all(&mut *tx)
            .await
            .map_err(ecriture)?
        } else {
            Vec::new()
        };
        fin(tx).await?;
        let actif = matches!(c.etat.as_str(), "signe" | "en_cours");
        let suspendu = arrets
            .iter()
            .any(|x| x.type_arret == "suspension" && x.au.is_none());
        Ok(IncidentsStageDto {
            etat: c.etat.clone(),
            arrets,
            jours_au_lycee: jours.into_iter().map(|j| j.0).collect(),
            accidents,
            jours_a_rattraper,
            organisme_interdit,
            autres_stages: autres.into_iter().map(|x| x.0).collect(),
            peut_jour_lycee: actif && c.suivre(),
            peut_suspendre: actif && (c.direction || c.ddf || c.preparer),
            peut_interrompre: actif && (c.direction || c.preparer),
            peut_reprendre: c.etat == "interrompu"
                && (c.direction || c.ddf || (c.preparer && !suspendu)),
            peut_rompre: (actif || c.etat == "interrompu") && c.direction,
            peut_accident: c.suivre() && !matches!(c.etat.as_str(), "annule" | "recherche"),
            peut_interdire: c.direction && c.organisme.is_some() && !organisme_interdit,
        })
    }

    /// Référent, famille, direction (et tuteur après une rupture) : un courriel sans motif.
    async fn prevenir_incident(
        &self,
        etab: Uuid,
        c: &Contexte,
        stage: Uuid,
        quoi: &str,
        tuteur: bool,
    ) {
        let r: R<()> = async {
            let mut tx = tenant(self.pool(), etab).await?;
            let jour = jour_etab(&mut tx, etab).await?;
            let mut personnes: Vec<Uuid> = c.referent_personne.into_iter().collect();
            let t = titulaires_destinataires(&mut tx, etab, c.eleve_id, jour, vue_titulaires(CONVENTION_STAGE.code, None)).await?;
            personnes.extend(t.iter().filter_map(|x| x.personne_id));
            let direction = self.porteurs_du_droit_conn(&mut tx, etab, Action::StagesParametrer).await?;
            let mut l: Vec<(Option<String>,)> = sqlx::query_as(
                "SELECT COALESCE(NULLIF(p.email, ''), u.email) FROM ent_personne p
                   LEFT JOIN ent_user u ON u.id = p.user_id
                  WHERE p.etablissement_id = $1 AND p.id = ANY($2)
                 UNION ALL SELECT email FROM ent_user WHERE id = ANY($3)",
            )
            .bind(etab)
            .bind(&personnes)
            .bind(&direction)
            .fetch_all(&mut *tx)
            .await
            .map_err(ecriture)?;
            // R-SG28 : l'organisme d'un stage mis à l'abri n'est prévenu que par un humain.
            if tuteur && !abri_actif(&mut tx, etab, stage).await? {
                let x: Vec<(Option<String>,)> = sqlx::query_as(
                    "SELECT email FROM ent_entreprise_contact WHERE etablissement_id = $1 AND id = $2 AND actif",
                )
                .bind(etab)
                .bind(c.tuteur)
                .fetch_all(&mut *tx)
                .await
                .map_err(ecriture)?;
                l.extend(x);
            }
            let eleve: (String,) = sqlx::query_as("SELECT prenom || ' ' || nom FROM ent_eleve WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(c.eleve_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(ecriture)?;
            fin(tx).await?;
            let ecole = self.nom_etablissement_document(etab).await?;
            let mut adresses: Vec<String> = l.into_iter().filter_map(|x| x.0).filter(|e| e.contains('@')).collect();
            adresses.sort();
            adresses.dedup();
            let objet = format!("Stage de {} : {quoi}", eleve.0);
            for adresse in adresses {
                let corps = format!("Bonjour,\n\n{objet}.\nPour toute question, contactez l'établissement.\n\n{ecole}\n");
                self.courriel(&adresse, &objet, corps, Vec::new()).await;
            }
            Ok(())
        }
        .await;
        if let Err(e) = r {
            tracing::warn!("stages : {stage} : décision enregistrée, courriel non parti : {e}");
        }
    }

    /// Suspension (immédiate), interruption ou rupture (`type_arret`).
    pub async fn arreter_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage: Uuid,
        type_arret: &str,
        b: ArretStageBody,
    ) -> R<()> {
        let c = self.contexte_incidents(a, stage).await?;
        let (liste, etat, fait, ev, quoi): (&[(&str, &str)], &str, &str, &str, &str) =
            match type_arret {
                "suspension" => {
                    c.exiger(c.direction || c.ddf || c.preparer)?;
                    (
                        &MOTIFS_SUSPENSION,
                        "interrompu",
                        "suspendu",
                        "stages.suspendu",
                        "stage suspendu",
                    )
                }
                "interruption" => {
                    c.exiger(c.direction || c.preparer)?;
                    (
                        &MOTIFS_INTERRUPTION,
                        "interrompu",
                        "interrompu",
                        "stages.interrompu",
                        "stage interrompu",
                    )
                }
                "rupture" => {
                    c.exiger(c.direction)?;
                    (
                        &MOTIFS_RUPTURE,
                        "rompu",
                        "rompu",
                        "stages.rompu",
                        "stage rompu",
                    )
                }
                _ => return Err(refus(RefusMetier::Invalide, "geste inconnu")),
            };
        motif_connu(liste, &b.motif_code)?;
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let etat_avant = verrou(&mut tx, etab, stage).await?;
        let admis: &[&str] = if type_arret == "rupture" {
            &["signe", "en_cours", "interrompu"]
        } else {
            &["signe", "en_cours"]
        };
        if !admis.contains(&etat_avant.as_str()) {
            return Err(refus(
                RefusMetier::Conflit,
                "l'état du dossier ne permet pas ce geste",
            ));
        }
        let (du, au) = c.dates()?;
        let aujourdhui = jour_etab(&mut tx, etab).await?;
        let effet = match type_arret {
            "suspension" => aujourdhui,
            _ => b.date.unwrap_or(aujourdhui),
        };
        // Avant le début, l'arrêt vaut dès le premier jour.
        let effet = effet.max(du);
        if effet > au {
            return Err(refus(
                RefusMetier::Invalide,
                "cette date est après la fin du stage",
            ));
        }
        sqlx::query(
            "INSERT INTO ent_stage_arret (id, etablissement_id, stage_id, type, du, motif_code, etat_avant, decide_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(stage)
        .bind(type_arret)
        .bind(effet)
        .bind(&b.motif_code)
        .bind(&etat_avant)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        changer_etat(&mut tx, etab, stage, etat).await?;
        if type_arret == "rupture" {
            crate::stages_avenants::clore_avenants_tx(&mut tx, etab, stage).await?;
        }
        let moi = personne_de(&mut tx, etab, a.user_id).await?;
        journaliser(
            &mut tx,
            etab,
            stage,
            fait,
            Some(&etat_avant),
            Some(etat),
            None,
            moi,
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            ev,
            stage,
            a.user_id,
            json!({ "stage_id": stage, "date": effet }),
        )
        .await?;
        // L'appel du jour peut déjà être pré-rempli : il suit tout de suite.
        crate::assiduite_attendus::synchroniser(&mut tx, etab, aujourdhui, &[c.eleve_id]).await?;
        fin(tx).await?;
        self.prevenir_incident(etab, &c, stage, quoi, type_arret == "rupture")
            .await;
        Ok(())
    }

    /// `jour` : premier jour de retour en entreprise.
    pub async fn reprendre_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage: Uuid,
        b: JourStageBody,
    ) -> R<()> {
        let c = self.contexte_incidents(a, stage).await?;
        c.exiger(c.direction || c.ddf || c.preparer)?;
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let etat = verrou(&mut tx, etab, stage).await?;
        if etat != "interrompu" {
            return Err(refus(RefusMetier::Conflit, "ce stage n'est pas interrompu"));
        }
        let l: Option<(Uuid, String, NaiveDate, String)> = sqlx::query_as(
            "SELECT id, type, du, etat_avant FROM ent_stage_arret
              WHERE etablissement_id = $1 AND stage_id = $2 AND au IS NULL AND type <> 'rupture'",
        )
        .bind(etab)
        .bind(stage)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        let (id, type_arret, du, etat_avant) =
            l.ok_or_else(|| refus(RefusMetier::Conflit, "aucun arrêt en cours"))?;
        if type_arret == "suspension" {
            c.exiger(c.direction || c.ddf)?;
        }
        if b.jour < du || c.au.is_some_and(|au| b.jour > au) {
            return Err(refus(
                RefusMetier::Invalide,
                "la reprise doit se faire entre l'arrêt et la fin du stage",
            ));
        }
        sqlx::query(
            "UPDATE ent_stage_arret SET au = $3, repris_par = $4, repris_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(b.jour - Duration::days(1))
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        changer_etat(&mut tx, etab, stage, &etat_avant).await?;
        let moi = personne_de(&mut tx, etab, a.user_id).await?;
        journaliser(
            &mut tx,
            etab,
            stage,
            "repris",
            Some(&etat),
            Some(&etat_avant),
            None,
            moi,
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            "stages.repris",
            stage,
            a.user_id,
            json!({ "stage_id": stage, "date": b.jour }),
        )
        .await?;
        let aujourdhui = jour_etab(&mut tx, etab).await?;
        crate::assiduite_attendus::synchroniser(&mut tx, etab, aujourdhui, &[c.eleve_id]).await?;
        fin(tx).await?;
        self.prevenir_incident(etab, &c, stage, "reprise du stage", false)
            .await;
        Ok(())
    }

    /// STG-266 : ce jour-là l'élève est au lycée, donc attendu à l'appel. Rejouable.
    pub async fn jour_au_lycee_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage: Uuid,
        b: JourStageBody,
    ) -> R<()> {
        let c = self.contexte_incidents(a, stage).await?;
        c.exiger(c.suivre())?;
        c.exiger_etat(&["signe", "en_cours"])?;
        let (du, au) = c.dates()?;
        if b.jour < du || b.jour > au {
            return Err(refus(
                RefusMetier::Invalide,
                "ce jour n'est pas dans les dates du stage",
            ));
        }
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let r = sqlx::query(
            "INSERT INTO ent_stage_jour_lycee (id, etablissement_id, stage_id, jour, declare_par)
             VALUES ($1, $2, $3, $4, $5) ON CONFLICT (etablissement_id, stage_id, jour) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(stage)
        .bind(b.jour)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        if r.rows_affected() == 1 {
            let moi = personne_de(&mut tx, etab, a.user_id).await?;
            journaliser(&mut tx, etab, stage, "jour_au_lycee", None, None, None, moi).await?;
            evenement(
                &mut tx,
                etab,
                "stages.jour_au_lycee",
                stage,
                a.user_id,
                json!({ "stage_id": stage, "date": b.jour }),
            )
            .await?;
            crate::assiduite_attendus::synchroniser(&mut tx, etab, b.jour, &[c.eleve_id]).await?;
        }
        fin(tx).await?;
        Ok(())
    }

    /// STG-261 : ouvre le dossier d'accident, calcule l'échéance, prévient la direction.
    pub async fn ouvrir_accident_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage: Uuid,
        b: AccidentStageBody,
    ) -> R<()> {
        let c = self.contexte_incidents(a, stage).await?;
        c.exiger(c.suivre())?;
        if matches!(c.etat.as_str(), "annule" | "recherche") {
            return Err(refus(
                RefusMetier::Conflit,
                "ce dossier n'a pas de stage en cours",
            ));
        }
        if !["organisme", "trajet", "autre"].contains(&b.lieu.as_str()) {
            return Err(refus(RefusMetier::Invalide, "lieu inconnu"));
        }
        let (du, au) = c.dates()?;
        if b.survenu_le < du || b.survenu_le > au {
            return Err(refus(
                RefusMetier::Invalide,
                "ce jour n'est pas dans les dates du stage",
            ));
        }
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let aujourdhui = jour_etab(&mut tx, etab).await?;
        let connu = b.connu_le.unwrap_or(aujourdhui);
        if connu < b.survenu_le || connu > aujourdhui {
            return Err(refus(
                RefusMetier::Invalide,
                "vérifiez les dates de l'accident",
            ));
        }
        let (regime_at,): (bool,) =
            sqlx::query_as("SELECT regime_at FROM ref_stage_dispositif WHERE code = $1")
                .bind(&c.dispositif)
                .fetch_one(&mut *tx)
                .await
                .map_err(ecriture)?;
        let circuit = if regime_at {
            "organisme"
        } else {
            "etablissement"
        };
        let echeance = echeance_declaration(connu);
        let r = sqlx::query(
            "INSERT INTO ent_stage_accident (id, etablissement_id, stage_id, survenu_le, connu_le, lieu, circuit, echeance, ouvert_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
             ON CONFLICT (etablissement_id, stage_id, survenu_le, lieu) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(stage)
        .bind(b.survenu_le)
        .bind(connu)
        .bind(&b.lieu)
        .bind(circuit)
        .bind(echeance)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        if r.rows_affected() == 0 {
            return Err(refus(
                RefusMetier::Conflit,
                "un dossier existe déjà pour cet accident",
            ));
        }
        let moi = personne_de(&mut tx, etab, a.user_id).await?;
        journaliser(
            &mut tx,
            etab,
            stage,
            "accident_signale",
            None,
            None,
            None,
            moi,
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            "stages.accident_signale",
            stage,
            a.user_id,
            json!({ "stage_id": stage, "echeance": echeance }),
        )
        .await?;
        let direction = self
            .porteurs_du_droit_conn(&mut tx, etab, Action::StagesParametrer)
            .await?;
        let adresses: Vec<(String,)> =
            sqlx::query_as("SELECT email FROM ent_user WHERE id = ANY($1) AND email LIKE '%@%'")
                .bind(&direction)
                .fetch_all(&mut *tx)
                .await
                .map_err(ecriture)?;
        let tuteur: Option<(Option<String>,)> = sqlx::query_as(
            "SELECT email FROM ent_entreprise_contact WHERE etablissement_id = $1 AND id = $2 AND actif",
        )
        .bind(etab)
        .bind(c.tuteur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        let (eleve,): (String,) = sqlx::query_as(
            "SELECT prenom || ' ' || nom FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(c.eleve_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(ecriture)?;
        let abri = abri_actif(&mut tx, etab, stage).await?;
        fin(tx).await?;
        let ecole = self.nom_etablissement_document(etab).await?;
        let limite = echeance.format("%d/%m/%Y").to_string();
        let objet = format!("Stage de {eleve} : accident signalé, déclaration avant le {limite}");
        for (adresse,) in adresses {
            let a_faire = if abri && circuit == "organisme" {
                "\nLes envois à l'organisme sont suspendus : il n'a pas été prévenu, appelez-le."
            } else {
                ""
            };
            let corps = format!(
                "Bonjour,\n\n{objet}.\nLe dossier est dans l'ENT, rubrique Stages.{a_faire}\n\n{ecole}\n"
            );
            self.courriel(&adresse, &objet, corps, Vec::new()).await;
        }
        if circuit == "organisme" && !abri {
            if let Some(adresse) = tuteur.and_then(|t| t.0) {
                let corps = format!(
                    "Bonjour,\n\nUn accident concernant {eleve} pendant son stage nous a été signalé. La déclaration à la caisse d'assurance maladie revient à votre organisme, sous 48 heures (hors dimanches et jours fériés), soit au plus tard le {limite}. Merci de nous en adresser sans délai une copie.\n\n{ecole}\n"
                );
                self.courriel(
                    &adresse,
                    &format!("Accident pendant le stage de {eleve} : déclaration"),
                    corps,
                    Vec::new(),
                )
                .await;
            }
        }
        Ok(())
    }

    /// Copie de la déclaration reçue (ou déclaration d'accident scolaire établie).
    pub async fn piece_accident_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage: Uuid,
        accident: Uuid,
        b: JourStageBody,
    ) -> R<()> {
        let c = self.contexte_incidents(a, stage).await?;
        c.exiger(c.direction || c.preparer)?;
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let aujourdhui = jour_etab(&mut tx, etab).await?;
        if b.jour > aujourdhui {
            return Err(refus(
                RefusMetier::Invalide,
                "ce jour n'est pas encore passé",
            ));
        }
        let r = sqlx::query(
            "UPDATE ent_stage_accident SET piece_recue_le = $4
              WHERE etablissement_id = $1 AND stage_id = $2 AND id = $3 AND piece_recue_le IS NULL AND connu_le <= $4",
        )
        .bind(etab)
        .bind(stage)
        .bind(accident)
        .bind(b.jour)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        if r.rows_affected() != 1 {
            return Err(introuvable());
        }
        fin(tx).await?;
        Ok(())
    }

    /// STG-269 : interdit l'organisme du dossier après un incident grave (direction).
    pub async fn interdire_organisme_du_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage: Uuid,
        b: InterdireOrganismeStageBody,
    ) -> R<()> {
        let c = self.contexte_incidents(a, stage).await?;
        c.exiger(c.direction)?;
        let organisme = c
            .organisme
            .ok_or_else(|| refus(RefusMetier::Conflit, "le dossier n'a pas d'organisme"))?;
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let (version,): (i32,) = sqlx::query_as(
            "SELECT version FROM ent_entreprise WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(organisme)
        .fetch_one(&mut *tx)
        .await
        .map_err(ecriture)?;
        fin(tx).await?;
        self.changer_etat_organisme_stage_for_actor(
            etab,
            a.user_id,
            a.role,
            organisme,
            ChangerEtatOrganismeBody {
                version,
                etat: "interdit".to_string(),
                motif_code: Some("securite".to_string()),
                motif_texte: Some(b.motif_texte),
            },
        )
        .await?;
        Ok(())
    }

    /// STG-268 : « ni en entreprise ni au lycée » sur les trois derniers jours, tant que l'absence n'est pas traitée.
    pub async fn alertes_introuvables_for_actor(
        &self,
        a: &Acteur<'_>,
    ) -> R<Vec<AlerteIntrouvableDto>> {
        let etab = a.etablissement_id;
        let tout = self
            .peut_lire_stages_etablissement(etab, a.user_id, a.role)
            .await?
            || self
                .a_action_etablissement(etab, a.user_id, a.role, Action::StagesPreparer)
                .await?
            || self
                .a_action_etablissement(etab, a.user_id, a.role, Action::AssiduiteSuivre)
                .await?;
        let mut tx = tenant(self.pool(), etab).await?;
        let moi = personne_de(&mut tx, etab, a.user_id).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        let l = sqlx::query(
            "SELECT DISTINCT s.id, e.prenom || ' ' || e.nom AS eleve, COALESCE(o.raison_sociale, '') AS organisme, g.jour
               FROM ent_stage_signalement g
               JOIN ent_stage s ON s.etablissement_id = g.etablissement_id AND s.id = g.stage_id
               JOIN ent_eleve e ON e.etablissement_id = s.etablissement_id AND e.id = s.eleve_id
               LEFT JOIN ent_entreprise o ON o.etablissement_id = s.etablissement_id AND o.id = s.entreprise_id
              WHERE g.etablissement_id = $1 AND g.type = 'absence' AND g.auteur = 'tuteur' AND g.etat = 'a_traiter'
                AND g.jour BETWEEN $2 - 3 AND $2
                AND ($3 OR ($4::uuid IS NOT NULL AND s.referent_personne_id = $4))
                AND NOT EXISTS (SELECT 1 FROM ent_appel_ligne l
                                  JOIN ent_appel p ON p.etablissement_id = l.etablissement_id AND p.id = l.appel_id
                                 WHERE l.etablissement_id = $1 AND l.eleve_id = s.eleve_id AND p.jour = g.jour
                                   AND p.etat <> 'neutralise' AND l.etat IN ('present', 'retard', 'present_dispense'))
              ORDER BY g.jour DESC, eleve LIMIT 200",
        )
        .bind(etab)
        .bind(jour)
        .bind(tout)
        .bind(moi)
        .fetch_all(&mut *tx)
        .await
        .map_err(ecriture)?;
        fin(tx).await?;
        Ok(l.iter()
            .map(|r| AlerteIntrouvableDto {
                stage_id: r.get("id"),
                eleve: r.get("eleve"),
                organisme: r.get("organisme"),
                jour: r.get("jour"),
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn echeance_saute_dimanche_et_ferie() {
        let j = |m, d| NaiveDate::from_ymd_opt(2026, m, d).unwrap();
        // Lundi 2 mars : mercredi 4.
        assert_eq!(echeance_declaration(j(3, 2)), j(3, 4));
        // Vendredi 8 mai (férié) : le samedi compte, pas le dimanche : lundi 11.
        assert_eq!(echeance_declaration(j(5, 8)), j(5, 11));
    }
}
