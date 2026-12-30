//! Socle 10, lots T8b et T16 : génération et réparation automatiques d'une version d'emploi du temps
//! (`10_EMPLOI_DU_TEMPS.md` §11).
//!
//! Le résultat est **toujours une proposition dans un nouveau brouillon** : la version de départ n'est jamais modifiée et
//! rien n'est publié. Le moteur (`domain_eleve::edt_moteur`) est pur ; il tourne hors des fils asynchrones du serveur, un
//! seul calcul à la fois, avec un budget de travail borné. Le moteur ne lit que des identifiants (minimisation).

use std::collections::{BTreeSet, HashMap, HashSet};

use chrono::{DateTime, Timelike, Utc};
use domain_eleve::edt_moteur::{self as moteur, Limite, Mode, Position, Raison, Reglage, Seuil};
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

use ent_events::AggregateKind;

use crate::edt_diagnostic::{charger_entree, indices_touches, Chargement};
use crate::edt_materialisation::cours_du_perimetre;
use crate::ref_commun::{conflit, db, introuvable, invalide, publier_agg, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Un calcul « en cours » plus ancien que ceci a été interrompu (redémarrage du serveur).
const PEREMPTION_MINUTES: i32 = 10;

/// Un seul calcul à la fois sur le serveur : les autres attendent leur tour.
static FILE_DE_CALCUL: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, FromRow)]
pub struct ManqueGeneration {
    pub cours_libelle: String,
    pub classe: Option<String>,
    pub duree: i16,
    pub cases: i32,
    pub trop_long: bool,
    pub plage_fermee: i32,
    pub intervenant_indisponible: i32,
    pub intervenant_pris: i32,
    pub classe_prise: i32,
    pub salle_prise: i32,
    pub aucune_salle_du_type: bool,
    pub journee_hors_limite: i32,
}

/// Pause de midi et amplitude des journées, en minutes (0 : pas de limite).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, FromRow)]
pub struct ReglageCalcul {
    pub pause_eleves: i16,
    pub pause_profs: i16,
    pub amplitude_eleves: i16,
    pub amplitude_profs: i16,
    /// Vrai : le calcul ne dépasse jamais ces limites (quitte à laisser des séances sans place).
    pub obligatoire: bool,
}

impl Default for ReglageCalcul {
    fn default() -> Self {
        Self {
            pause_eleves: 60,
            pause_profs: 45,
            amplitude_eleves: 540,
            amplitude_profs: 600,
            obligatoire: false,
        }
    }
}

impl ReglageCalcul {
    fn valide(&self) -> bool {
        let pause = |m: i16| (0..=240).contains(&m);
        let amplitude = |m: i16| m == 0 || (60..=900).contains(&m);
        pause(self.pause_eleves)
            && pause(self.pause_profs)
            && amplitude(self.amplitude_eleves)
            && amplitude(self.amplitude_profs)
    }
}

const SELECT_REGLAGE: &str =
    "SELECT pause_eleves, pause_profs, amplitude_eleves, amplitude_profs, obligatoire
   FROM ent_edt_calcul_reglage WHERE etablissement_id = $1";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, FromRow)]
pub struct GenerationEdt {
    pub id: Uuid,
    pub version_source_id: Uuid,
    pub version_id: Option<Uuid>,
    pub mode: String,
    pub etat: String,
    pub motif_echec: Option<String>,
    pub placees: i32,
    pub non_placees: i32,
    pub deplacees: i32,
    pub cours_sans_heures: i32,
    pub trous_classes: i32,
    pub trous_professeurs: i32,
    pub repetitions: i32,
    pub voeux_non_suivis: i32,
    pub budget_epuise: bool,
    pub pauses_courtes: i32,
    pub journees_longues: i32,
    pub cree_le: DateTime<Utc>,
    #[sqlx(skip)]
    #[serde(default)]
    pub manques: Vec<ManqueGeneration>,
}

// Un calcul que le redémarrage du serveur a coupé se lit « interrompu » : l'écran ne l'attend pas sans fin.
const SELECT: &str = "SELECT id, version_source_id, version_id, mode,
        CASE WHEN etat = 'en_calcul' AND cree_le < now() - interval '10 minutes' THEN 'echec' ELSE etat END AS etat,
        CASE WHEN etat = 'en_calcul' AND cree_le < now() - interval '10 minutes' THEN 'interrompu' ELSE motif_echec END AS motif_echec, placees, non_placees, deplacees,
        cours_sans_heures, trous_classes, trous_professeurs, repetitions, voeux_non_suivis, budget_epuise, pauses_courtes,
        journees_longues, cree_le
   FROM ent_edt_generation WHERE etablissement_id = $1";

fn mode_de(code: &str) -> Option<Mode> {
    match code {
        "completer" => Some(Mode::Completer),
        "recalculer" => Some(Mode::Recalculer),
        "reparer" => Some(Mode::Reparer),
        _ => None,
    }
}

#[derive(Debug, Clone, FromRow)]
struct Besoin {
    cours_id: Uuid,
    heures_hebdo: f64,
    source: String,
}

#[derive(Debug, Clone, FromRow)]
struct PieceSource {
    id: Uuid,
    cours_id: Uuid,
    duree_creneaux: i16,
    semaine_type: String,
    consecutif: bool,
    type_lieu: Option<String>,
    equipements: Vec<String>,
    lieu_impose_id: Option<Uuid>,
    ordre: i16,
}

#[derive(Debug, Clone, FromRow)]
struct PlacementSource {
    id: Uuid,
    piece_id: Uuid,
    jour_semaine: i16,
    creneau_debut_code: Option<String>,
    duree_creneaux: Option<i16>,
    heure_debut_libre: Option<chrono::NaiveTime>,
    heure_fin_libre: Option<chrono::NaiveTime>,
    semaine_type: String,
    verrouille: bool,
    origine: String,
    creneau_id: Option<Uuid>,
}

/// Séances d'une heure à ajouter pour atteindre le volume du cours. Un cours d'une seule semaine (`une_semaine`) a toutes
/// ses séances cette semaine-là, chacune comptant pour moitié ; sinon la demi-heure restante passe en semaine `demi`.
fn pieces_manquantes<'a>(
    heures: f64,
    deja: f64,
    minutes_creneau: f64,
    une_semaine: Option<&'a str>,
    demi: &'a str,
) -> Vec<(i16, &'a str)> {
    // En demi-créneaux, pour rester exact.
    let voulu = (heures * 60.0 / minutes_creneau * 2.0).round() as i64;
    let present = (deja * 2.0).round() as i64;
    let manque = (voulu - present).max(0);
    if let Some(s) = une_semaine {
        return vec![(1, s); usize::try_from(manque).unwrap_or(0)];
    }
    let mut l = vec![(1, "toutes"); usize::try_from(manque / 2).unwrap_or(0)];
    if manque % 2 == 1 {
        l.push((1, demi));
    }
    l
}

struct Preparation {
    charge: Chargement,
    entree: moteur::Entree,
    pieces: Vec<PieceSource>,
    placements: HashMap<Uuid, (PlacementSource, Vec<Uuid>)>,
    besoins: HashMap<Uuid, Besoin>,
    cours_sans_heures: i32,
    /// Version temporaire : séances de la version de base qui continuent, et que la proposition doit contourner.
    de_la_base: HashSet<Uuid>,
}

impl PgEnt {
    /// Enregistre une demande de calcul. L'appelant lance ensuite [`Self::edt_generation_executer`].
    /// Conflit si un calcul est déjà en cours dans l'établissement.
    pub async fn edt_generation_demander(
        &self,
        a: &Acteur<'_>,
        version_id: Uuid,
        mode: &str,
        graine: Option<i64>,
    ) -> Result<GenerationEdt, EntDbError> {
        self.exiger_edt(a, Action::EdtGerer).await?;
        if mode_de(mode).is_none() {
            return Err(invalide());
        }
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await?;
        let annee: Uuid = sqlx::query_scalar(
            "SELECT v.annee_id FROM ent_edt_version v JOIN ent_annee_scolaire a
                    ON a.id = v.annee_id AND a.etablissement_id = v.etablissement_id
              WHERE v.etablissement_id = $1 AND v.id = $2 AND v.etat <> 'abandonnee' AND a.statut <> 'cloturee'",
        )
        .bind(e)
        .bind(version_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        sqlx::query(
            "UPDATE ent_edt_generation SET etat = 'echec', motif_echec = 'interrompu', termine_le = now()
              WHERE etablissement_id = $1 AND etat = 'en_calcul' AND cree_le < now() - make_interval(mins => $2)",
        )
        .bind(e)
        .bind(PEREMPTION_MINUTES)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let id = Uuid::new_v4();
        let graine = graine.unwrap_or(1);
        let n = sqlx::query(
            "INSERT INTO ent_edt_generation (id, etablissement_id, annee_id, version_source_id, mode, graine, cree_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7) ON CONFLICT (etablissement_id) WHERE etat = 'en_calcul' DO NOTHING",
        )
        .bind(id)
        .bind(e)
        .bind(annee)
        .bind(version_id)
        .bind(mode)
        .bind(graine)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit());
        }
        tx.commit().await.map_err(db)?;
        self.edt_generation(a, id).await
    }

    /// Les calculs d'une année, le plus récent d'abord (20 au plus).
    pub async fn edt_generations(
        &self,
        a: &Acteur<'_>,
        annee_id: Uuid,
    ) -> Result<Vec<GenerationEdt>, EntDbError> {
        self.exiger_edt(a, Action::EdtGerer).await?;
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await?;
        sqlx::query_as(&format!(
            "{SELECT} AND annee_id = $2 ORDER BY cree_le DESC, id LIMIT 20"
        ))
        .bind(e)
        .bind(annee_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)
    }

    /// Un calcul et, pour chaque séance non placée, ce qui l'empêche.
    pub async fn edt_generation(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<GenerationEdt, EntDbError> {
        self.exiger_edt(a, Action::EdtGerer).await?;
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await?;
        let mut g: GenerationEdt = sqlx::query_as(&format!("{SELECT} AND id = $2"))
            .bind(e)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        g.manques = sqlx::query_as(
            "SELECT co.libelle AS cours_libelle, cl.code AS classe, m.duree, m.cases, m.trop_long, m.plage_fermee,
                    m.intervenant_indisponible, m.intervenant_pris, m.classe_prise, m.salle_prise, m.aucune_salle_du_type,
                    m.journee_hors_limite
               FROM ent_edt_generation_manque m
               JOIN ent_cours co ON co.id = m.cours_id AND co.etablissement_id = m.etablissement_id
               LEFT JOIN ent_classe cl ON cl.id = co.classe_id AND cl.etablissement_id = co.etablissement_id
              WHERE m.etablissement_id = $1 AND m.generation_id = $2 ORDER BY m.ordre",
        )
        .bind(e)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(g)
    }

    pub async fn edt_calcul_reglage(&self, a: &Acteur<'_>) -> Result<ReglageCalcul, EntDbError> {
        self.exiger_edt(a, Action::EdtGerer).await?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id).await?;
        Ok(sqlx::query_as(SELECT_REGLAGE)
            .bind(a.etablissement_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .unwrap_or_default())
    }

    pub async fn edt_calcul_reglage_ecrire(
        &self,
        a: &Acteur<'_>,
        r: ReglageCalcul,
    ) -> Result<ReglageCalcul, EntDbError> {
        self.exiger_edt(a, Action::EdtGerer).await?;
        if !r.valide() {
            return Err(invalide());
        }
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await?;
        sqlx::query(
            "INSERT INTO ent_edt_calcul_reglage
                (etablissement_id, pause_eleves, pause_profs, amplitude_eleves, amplitude_profs, obligatoire, modifie_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7)
             ON CONFLICT (etablissement_id) DO UPDATE SET pause_eleves = $2, pause_profs = $3, amplitude_eleves = $4,
                amplitude_profs = $5, obligatoire = $6, modifie_par = $7, modifie_le = now()",
        )
        .bind(e)
        .bind(r.pause_eleves)
        .bind(r.pause_profs)
        .bind(r.amplitude_eleves)
        .bind(r.amplitude_profs)
        .bind(r.obligatoire)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// Calcule et écrit la proposition. Toute erreur laisse le calcul en `echec`, sans brouillon partiel.
    pub async fn edt_generation_executer(
        &self,
        etablissement_id: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        let _tour = FILE_DE_CALCUL.acquire().await.map_err(|_| invalide())?;
        let resultat = self
            .edt_generation_calculer(etablissement_id, role, id)
            .await;
        let motif = match &resultat {
            Ok(None) => return Ok(()),
            Ok(Some(motif)) => *motif,
            Err(_) => "erreur",
        };
        let mut tx = TenantTx::begin(self.pool(), etablissement_id).await?;
        sqlx::query(
            "UPDATE ent_edt_generation SET etat = 'echec', motif_echec = $3, termine_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND etat = 'en_calcul'",
        )
        .bind(etablissement_id)
        .bind(id)
        .bind(motif)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        resultat.map(|_| ())
    }

    /// `Ok(Some(motif))` : rien n'a été écrit, pour ce motif.
    async fn edt_generation_calculer(
        &self,
        e: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<Option<&'static str>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), e).await?;
        let (source, mode, graine, auteur): (Uuid, String, i64, Uuid) = sqlx::query_as(
            "SELECT version_source_id, mode, graine, cree_par FROM ent_edt_generation
              WHERE etablissement_id = $1 AND id = $2 AND etat = 'en_calcul'",
        )
        .bind(e)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let mode = mode_de(&mode).ok_or_else(invalide)?;
        let prep = preparer(&mut tx, e, source, mode).await?;
        drop(tx);
        if prep.charge.codes.is_empty() {
            return Ok(Some("grille_absente"));
        }
        if prep.entree.pieces.len() <= prep.de_la_base.len() {
            return Ok(Some("rien_a_placer"));
        }
        let entree = prep.entree.clone();
        let reglage = Reglage {
            mode,
            graine: graine as u64,
            ..Default::default()
        };
        let mut res = tokio::task::spawn_blocking(move || moteur::generer(&entree, reglage))
            .await
            .map_err(|_| invalide())?;
        res.placements
            .retain(|(piece, _)| !prep.de_la_base.contains(piece));

        let a = Acteur {
            etablissement_id: e,
            user_id: auteur,
            role,
        };
        let mut tx = TenantTx::begin(self.pool(), e).await?;
        let version = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_edt_version
               (id, etablissement_id, annee_id, libelle, nature, base_version_id, periode_libelle, origine, cree_par)
             SELECT $3, etablissement_id, annee_id, left(regexp_replace(libelle, ' \\(proposition [^)]*\\)$', ''), 130) || ' (proposition ' ||
                    to_char(now() AT TIME ZONE 'Europe/Paris', 'DD/MM HH24:MI') || ')', nature, base_version_id,
                    periode_libelle, 'generation', $4
               FROM ent_edt_version WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(e)
        .bind(source)
        .bind(version)
        .bind(auteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_edt_version_perimetre (version_id, etablissement_id, cours_id, agent_id, lieu_id)
             SELECT $3, etablissement_id, cours_id, agent_id, lieu_id FROM ent_edt_version_perimetre
              WHERE etablissement_id = $1 AND version_id = $2",
        )
        .bind(e)
        .bind(source)
        .bind(version)
        .execute(&mut *tx)
        .await
        .map_err(db)?;

        // Besoins et pièces : toutes, y compris celles qui restent à placer.
        let mut besoins: HashMap<Uuid, Uuid> = HashMap::new();
        let cours_utiles: BTreeSet<Uuid> = prep
            .pieces
            .iter()
            .map(|p| p.cours_id)
            .chain(prep.besoins.keys().copied())
            .collect();
        for cours in cours_utiles {
            let nouveau = Uuid::new_v4();
            let (heures, src) = prep
                .besoins
                .get(&cours)
                .map_or((0.0, "cours"), |b| (b.heures_hebdo, b.source.as_str()));
            sqlx::query(
                "INSERT INTO ent_edt_besoin (id, etablissement_id, version_id, annee_id, cours_id, heures_hebdo, source)
                 VALUES ($1,$2,$3,$4,$5,$6::float8::numeric,$7)",
            )
            .bind(nouveau)
            .bind(e)
            .bind(version)
            .bind(prep.charge.annee)
            .bind(cours)
            .bind(heures)
            .bind(src)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            besoins.insert(cours, nouveau);
        }
        let positions: HashMap<Uuid, &Position> =
            res.placements.iter().map(|(i, p)| (*i, p)).collect();
        for p in &prep.pieces {
            let piece = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_edt_piece (id, etablissement_id, besoin_id, duree_creneaux, semaine_type, consecutif,
                        type_lieu, equipements, lieu_impose_id, ordre)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
            )
            .bind(piece)
            .bind(e)
            .bind(besoins[&p.cours_id])
            .bind(p.duree_creneaux)
            .bind(&p.semaine_type)
            .bind(p.consecutif)
            .bind(&p.type_lieu)
            .bind(&p.equipements)
            .bind(p.lieu_impose_id)
            .bind(p.ordre)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            let ancien = prep.placements.get(&p.id);
            // Un placement « hors grille » est recopié tel quel s'il n'a pas été recalculé.
            let calcule = positions.get(&p.id);
            if calcule.is_none() && ancien.is_none_or(|(x, _)| x.creneau_debut_code.is_some()) {
                continue;
            }
            let intact = ancien.filter(|(x, _)| match calcule {
                None => true,
                Some(c) => {
                    x.jour_semaine == c.jour
                        && x.creneau_debut_code
                            .as_ref()
                            .is_none_or(|code| prep.charge.codes.get(c.debut) == Some(code))
                }
            });
            // Les salles du calcul, même quand l'heure n'a pas changé : réparer un conflit de salle, c'est changer de salle.
            let lieux = match (calcule, ancien) {
                (Some(c), _) => c.lieux.clone(),
                (None, Some((_, l))) => l.clone(),
                (None, None) => Vec::new(),
            };
            let placement = Uuid::new_v4();
            let (jour, code, duree, h_debut, h_fin, semaine) = match intact {
                Some((x, _)) => (
                    x.jour_semaine,
                    x.creneau_debut_code.clone(),
                    x.duree_creneaux,
                    x.heure_debut_libre,
                    x.heure_fin_libre,
                    x.semaine_type.clone(),
                ),
                None => {
                    let c = calcule.ok_or_else(invalide)?;
                    (
                        c.jour,
                        prep.charge.codes.get(c.debut).cloned(),
                        Some(p.duree_creneaux),
                        None,
                        None,
                        p.semaine_type.clone(),
                    )
                }
            };
            let verrouille = ancien.is_some_and(|(x, _)| x.verrouille);
            let origine = intact.map_or("generation", |(x, _)| x.origine.as_str());
            sqlx::query(
                "INSERT INTO ent_edt_placement
                   (id, etablissement_id, version_id, piece_id, cours_id, jour_semaine, creneau_debut_code,
                    duree_creneaux, heure_debut_libre, heure_fin_libre, semaine_type, verrouille, origine, creneau_id, cree_par)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15)",
            )
            .bind(placement)
            .bind(e)
            .bind(version)
            .bind(piece)
            .bind(p.cours_id)
            .bind(jour)
            .bind(code)
            .bind(duree)
            .bind(h_debut)
            .bind(h_fin)
            .bind(semaine)
            .bind(verrouille)
            .bind(origine)
            // Le créneau projeté porte la salle : il ne suit que si elle est la même.
            .bind(intact.filter(|(_, l)| *l == lieux).and_then(|(x, _)| x.creneau_id))
            .bind(auteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            Self::poser_lieux(&mut tx, e, placement, &lieux).await?;
        }
        for (ordre, m) in res.non_placees.iter().enumerate() {
            inserer_manque(&mut tx, e, id, ordre, m.cours_id, m.duree, &m.raison).await?;
        }
        let entier = |n: usize| i32::try_from(n).unwrap_or(i32::MAX);
        let ecrites = sqlx::query(
            "UPDATE ent_edt_generation SET etat = 'terminee', version_id = $3, placees = $4, non_placees = $5,
                    deplacees = $6, cours_sans_heures = $7, trous_classes = $8, trous_professeurs = $9, repetitions = $10,
                    voeux_non_suivis = $11, budget_epuise = $12, pauses_courtes = $13, journees_longues = $14,
                    termine_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND etat = 'en_calcul'",
        )
        .bind(e)
        .bind(id)
        .bind(version)
        .bind(entier(res.placements.len()))
        .bind(entier(res.non_placees.len()))
        .bind(res.deplacees as i32)
        .bind(prep.cours_sans_heures)
        .bind(res.qualite.trous_classes as i32)
        .bind(res.qualite.trous_professeurs as i32)
        .bind(res.qualite.repetitions as i32)
        .bind(res.qualite.voeux_non_suivis as i32)
        .bind(res.budget_epuise)
        .bind(res.qualite.pauses_courtes as i32)
        .bind(res.qualite.journees_longues as i32)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        // Déclaré interrompu entre-temps (un autre calcul a pris la suite) : sa proposition ne s'ajoute pas.
        if ecrites == 0 {
            return Ok(Some("interrompu"));
        }
        let ev = publier_agg(
            &mut tx,
            &a,
            AggregateKind::Edt,
            "edt.version_creee",
            version,
            serde_json::json!({ "version_id": version, "annee_id": prep.charge.annee, "origine": "generation" }),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.diffuser_apres_commit(&[ev]);
        Ok(None)
    }
}

async fn inserer_manque(
    tx: &mut sqlx::PgConnection,
    e: Uuid,
    generation: Uuid,
    ordre: usize,
    cours: Uuid,
    duree: usize,
    r: &Raison,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_edt_generation_manque (generation_id, etablissement_id, ordre, cours_id, duree, cases, trop_long,
                plage_fermee, intervenant_indisponible, intervenant_pris, classe_prise, salle_prise, aucune_salle_du_type,
                journee_hors_limite)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14)",
    )
    .bind(generation)
    .bind(e)
    .bind(i32::try_from(ordre).unwrap_or(i32::MAX))
    .bind(cours)
    .bind(i16::try_from(duree).unwrap_or(i16::MAX))
    .bind(r.cases as i32)
    .bind(r.trop_long)
    .bind(r.plage_fermee as i32)
    .bind(r.intervenant_indisponible as i32)
    .bind(r.intervenant_pris as i32)
    .bind(r.classe_prise as i32)
    .bind(r.salle_prise as i32)
    .bind(r.aucune_salle_du_type)
    .bind(r.journee_hors_limite as i32)
    .execute(&mut *tx)
    .await
    .map_err(db)?;
    Ok(())
}

/// Lit la version de départ et construit l'entrée du moteur.
async fn preparer(
    tx: &mut sqlx::PgConnection,
    e: Uuid,
    source: Uuid,
    mode: Mode,
) -> Result<Preparation, EntDbError> {
    let charge = charger_entree(tx, e, source, true).await?;
    let d = &charge.entree;

    let besoins: Vec<Besoin> = sqlx::query_as(
        "SELECT cours_id, heures_hebdo::float8 AS heures_hebdo, source FROM ent_edt_besoin
          WHERE etablissement_id = $1 AND version_id = $2",
    )
    .bind(e)
    .bind(source)
    .fetch_all(&mut *tx)
    .await
    .map_err(db)?;
    let mut besoins: HashMap<Uuid, Besoin> = besoins.into_iter().map(|b| (b.cours_id, b)).collect();
    let mut pieces: Vec<PieceSource> = sqlx::query_as(
        "SELECT p.id, b.cours_id, p.duree_creneaux, p.semaine_type, p.consecutif, p.type_lieu, p.equipements,
                p.lieu_impose_id, p.ordre
           FROM ent_edt_piece p JOIN ent_edt_besoin b ON b.id = p.besoin_id AND b.etablissement_id = p.etablissement_id
          WHERE p.etablissement_id = $1 AND b.version_id = $2 ORDER BY b.cours_id, p.ordre, p.id",
    )
    .bind(e)
    .bind(source)
    .fetch_all(&mut *tx)
    .await
    .map_err(db)?;
    let lignes: Vec<PlacementSource> = sqlx::query_as(
        "SELECT id, piece_id, jour_semaine, creneau_debut_code, duree_creneaux, heure_debut_libre, heure_fin_libre,
                semaine_type, verrouille, origine, creneau_id
           FROM ent_edt_placement WHERE etablissement_id = $1 AND version_id = $2 ORDER BY id",
    )
    .bind(e)
    .bind(source)
    .fetch_all(&mut *tx)
    .await
    .map_err(db)?;
    let lieux: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT l.placement_id, l.lieu_id FROM ent_edt_placement_lieu l
           JOIN ent_edt_placement p ON p.id = l.placement_id AND p.etablissement_id = l.etablissement_id
          WHERE l.etablissement_id = $1 AND p.version_id = $2 ORDER BY l.placement_id, l.principal DESC, l.lieu_id",
    )
    .bind(e)
    .bind(source)
    .fetch_all(&mut *tx)
    .await
    .map_err(db)?;
    let mut lieux_de: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
    for (p, l) in lieux {
        lieux_de.entry(p).or_default().push(l);
    }
    let placements: HashMap<Uuid, (PlacementSource, Vec<Uuid>)> = lignes
        .into_iter()
        .map(|p| {
            (
                p.piece_id,
                (p.clone(), lieux_de.remove(&p.id).unwrap_or_default()),
            )
        })
        .collect();

    // Compléter les volumes : un cours a autant de séances que d'heures (besoin de la version, sinon le cours).
    let minutes: Vec<i64> = charge
        .horaires
        .iter()
        .map(|(d, f)| (*f - *d).num_minutes())
        .collect();
    let mut tri = minutes.clone();
    tri.sort_unstable();
    let creneau = tri
        .get(tri.len() / 2)
        .copied()
        .filter(|m| *m > 0)
        .unwrap_or(60) as f64;
    // Une version temporaire ne concerne que son périmètre et ce qu'elle place déjà ; le reste suit la version de base.
    let base: Option<Uuid> = sqlx::query_scalar(
        "SELECT base_version_id FROM ent_edt_version WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(e)
    .bind(source)
    .fetch_one(&mut *tx)
    .await
    .map_err(db)?;
    let perimetre: Option<HashSet<Uuid>> = match base {
        Some(b) => {
            let mut p = cours_du_perimetre(tx, e, source, Some(b)).await?;
            p.extend(pieces.iter().map(|x| x.cours_id));
            p.extend(besoins.keys().copied());
            Some(p)
        }
        None => None,
    };
    let cours: Vec<(Uuid, Option<f64>, Option<String>, Option<Uuid>)> = sqlx::query_as(
        "SELECT id, heures_hebdo::float8, nullif(semaines, 'toutes'), coalesce(classe_id, groupe_id) FROM ent_cours
          WHERE etablissement_id = $1 AND annee_id = $2 AND ferme_le IS NULL ORDER BY id",
    )
    .bind(e)
    .bind(charge.annee)
    .fetch_all(&mut *tx)
    .await
    .map_err(db)?;
    let mut deja: HashMap<Uuid, (f64, i16)> = HashMap::new();
    for p in &pieces {
        let x = deja.entry(p.cours_id).or_default();
        let poids = if p.semaine_type == "toutes" { 1.0 } else { 0.5 };
        x.0 += f64::from(p.duree_creneaux) * poids;
        x.1 = x.1.max(p.ordre);
    }
    let mut cours_sans_heures = 0;
    // Les demi-heures d'une même classe alternent A et B, pour pouvoir partager un créneau.
    let mut demi_en_a: HashMap<Uuid, bool> = HashMap::new();
    for (id, heures, une_semaine, public) in &cours {
        if perimetre.as_ref().is_some_and(|p| !p.contains(id)) {
            continue;
        }
        let voulu = besoins
            .get(id)
            .map(|b| b.heures_hebdo)
            .or(*heures)
            .unwrap_or(0.0);
        let (poids, mut ordre) = deja.get(id).copied().unwrap_or_default();
        if voulu <= 0.0 {
            if poids == 0.0 {
                cours_sans_heures += 1;
            }
            continue;
        }
        let en_a = demi_en_a.entry(public.unwrap_or(*id)).or_insert(true);
        let manque = pieces_manquantes(
            voulu,
            poids,
            creneau,
            une_semaine.as_deref(),
            if *en_a { "A" } else { "B" },
        );
        if une_semaine.is_none() && manque.iter().any(|(_, s)| *s != "toutes") {
            *en_a = !*en_a;
        }
        if manque.is_empty() {
            continue;
        }
        besoins.entry(*id).or_insert_with(|| Besoin {
            cours_id: *id,
            heures_hebdo: voulu,
            source: "cours".into(),
        });
        for (duree, semaine) in manque {
            ordre += 1;
            let piece = Uuid::new_v4();
            pieces.push(PieceSource {
                id: piece,
                cours_id: *id,
                duree_creneaux: duree,
                semaine_type: semaine.into(),
                consecutif: true,
                type_lieu: None,
                equipements: Vec::new(),
                lieu_impose_id: None,
                ordre,
            });
        }
    }

    // L'entrée du moteur.
    let ouverts: HashSet<Uuid> = d.cours.iter().map(|c| c.id).collect();
    let mut entree = moteur::Entree {
        jours: (1..=5).chain(d.samedi.then_some(6)).collect(),
        demi_journees: d.grille.iter().map(|c| c.demi_journee.clone()).collect(),
        cours: d
            .cours
            .iter()
            .map(|c| moteur::Cours {
                id: c.id,
                classe_id: c.classe_id,
                groupe_id: c.groupe_id,
                intervenants: c.intervenants.clone(),
                eleves: c.eleves.clone().unwrap_or_default(),
            })
            .collect(),
        salles: d.salles.clone(),
        interdits: d.interdits.clone(),
        indispos: d.indispos.clone(),
        lieux_bloques: d.lieux_bloques.clone(),
        ..Default::default()
    };
    for p in &pieces {
        if !ouverts.contains(&p.cours_id) {
            continue;
        }
        let mut duree = usize::try_from(p.duree_creneaux).unwrap_or(1);
        let mut semaine = p.semaine_type.clone();
        let mut actuelle = None;
        let mut verrouillee = false;
        if let Some((x, l)) = placements.get(&p.id) {
            semaine = x.semaine_type.clone();
            verrouillee = x.verrouille;
            // Hors grille, la séance ne bouge pas.
            verrouillee |= x.creneau_debut_code.is_none();
            if let Some((debut, n)) = place_dans_la_grille(&charge, x, duree) {
                duree = n;
                actuelle = Some(Position {
                    jour: x.jour_semaine,
                    debut,
                    lieux: l.clone(),
                });
            }
            if actuelle.is_none() && x.creneau_debut_code.is_none() {
                continue;
            }
        }
        // Un cours hors de la grille ne peut pas être recalculé : on le laisse tel quel.
        if duree == 0 {
            continue;
        }
        // En « compléter », ce qui est déjà placé reste, même à une place devenue mauvaise.
        verrouillee |= mode == Mode::Completer && actuelle.is_some();
        entree.pieces.push(moteur::Piece {
            id: p.id,
            cours_id: p.cours_id,
            duree,
            semaine,
            type_lieu: p.type_lieu.clone(),
            lieu_impose: p.lieu_impose_id,
            actuelle,
            verrouillee,
        });
    }
    let mut de_la_base = HashSet::new();
    if let (Some(base), Some(perimetre)) = (base, &perimetre) {
        let suivis: Vec<PlacementSource> = sqlx::query_as(
            "SELECT id, piece_id, jour_semaine, creneau_debut_code, duree_creneaux, heure_debut_libre, heure_fin_libre,
                    semaine_type, verrouille, origine, creneau_id
               FROM ent_edt_placement WHERE etablissement_id = $1 AND version_id = $2 AND NOT (cours_id = ANY($3)) ORDER BY id",
        )
        .bind(e)
        .bind(base)
        .bind(perimetre.iter().copied().collect::<Vec<_>>())
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let cours_de: HashMap<Uuid, Uuid> = sqlx::query_as::<_, (Uuid, Uuid)>(
            "SELECT id, cours_id FROM ent_edt_placement WHERE etablissement_id = $1 AND version_id = $2",
        )
        .bind(e)
        .bind(base)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .collect();
        let mut salles: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
        for (p, l) in sqlx::query_as::<_, (Uuid, Uuid)>(
            "SELECT l.placement_id, l.lieu_id FROM ent_edt_placement_lieu l
               JOIN ent_edt_placement p ON p.id = l.placement_id AND p.etablissement_id = l.etablissement_id
              WHERE l.etablissement_id = $1 AND p.version_id = $2",
        )
        .bind(e)
        .bind(base)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        {
            salles.entry(p).or_default().push(l);
        }
        for x in suivis {
            let Some(cours_id) = cours_de.get(&x.id).copied().filter(|c| ouverts.contains(c))
            else {
                continue;
            };
            let Some((debut, duree)) = place_dans_la_grille(&charge, &x, 1) else {
                continue;
            };
            de_la_base.insert(x.id);
            entree.pieces.push(moteur::Piece {
                id: x.id,
                cours_id,
                duree,
                semaine: x.semaine_type,
                type_lieu: None,
                lieu_impose: None,
                actuelle: Some(Position {
                    jour: x.jour_semaine,
                    debut,
                    lieux: salles.remove(&x.id).unwrap_or_default(),
                }),
                verrouillee: true,
            });
        }
    }
    contraintes(tx, e, &charge, &mut entree).await?;
    voeux(tx, e, &charge, &mut entree).await?;
    limites(tx, e, &charge, &mut entree).await?;

    Ok(Preparation {
        charge,
        entree,
        pieces,
        placements,
        besoins,
        cours_sans_heures,
        de_la_base,
    })
}

/// Premier créneau et nombre de créneaux qu'une séance occupe ; hors grille, ceux qu'elle touche.
fn place_dans_la_grille(
    charge: &Chargement,
    x: &PlacementSource,
    defaut: usize,
) -> Option<(usize, usize)> {
    if let Some(code) = &x.creneau_debut_code {
        let debut = charge.codes.iter().position(|c| c == code)?;
        return Some((
            debut,
            x.duree_creneaux
                .and_then(|n| usize::try_from(n).ok())
                .unwrap_or(defaut),
        ));
    }
    let touches = indices_touches(&charge.horaires, x.heure_debut_libre?, x.heure_fin_libre?);
    touches.first().map(|d| (*d, touches.len()))
}

/// Plages d'un niveau, d'une classe ou d'un groupe (dures), réunions, et préférences d'établissement (souples).
async fn contraintes(
    tx: &mut sqlx::PgConnection,
    e: Uuid,
    charge: &Chargement,
    entree: &mut moteur::Entree,
) -> Result<(), EntDbError> {
    type Ligne = (
        String,
        String,
        Option<Uuid>,
        Option<Uuid>,
        Option<Uuid>,
        Option<i16>,
        chrono::NaiveTime,
        chrono::NaiveTime,
    );
    let lignes: Vec<Ligne> = sqlx::query_as(
        "SELECT nature, force, niveau_id, classe_id, groupe_id, jour_semaine, heure_debut, heure_fin
           FROM ent_edt_contrainte_etab
          WHERE etablissement_id = $1 AND annee_id = $2 AND retiree_le IS NULL
            AND nature IN ('plage_interdite', 'reunion_reguliere') AND heure_debut IS NOT NULL AND heure_fin IS NOT NULL
            AND site_id IS NULL AND lieu_id IS NULL
            AND 2 * (least(coalesce(valable_au, $4), $4) - greatest(coalesce(valable_du, $3), $3) + 1) >= $4 - $3 + 1",
    )
    .bind(e)
    .bind(charge.annee)
    .bind(charge.debut)
    .bind(charge.fin)
    .fetch_all(&mut *tx)
    .await
    .map_err(db)?;
    let niveaux = niveaux_des_classes(tx, e, charge.annee).await?;
    let profs: BTreeSet<Uuid> = entree
        .cours
        .iter()
        .flat_map(|c| c.intervenants.iter().copied())
        .collect();
    for (nature, force, niveau, classe, groupe, jour, h_debut, h_fin) in lignes {
        let jours: Vec<i16> = jour.map_or_else(|| entree.jours.clone(), |j| vec![j]);
        let cases: Vec<(i16, usize)> = indices_touches(&charge.horaires, h_debut, h_fin)
            .into_iter()
            .flat_map(|i| jours.iter().map(move |j| (*j, i)))
            .collect();
        let ciblee = niveau.is_some() || classe.is_some() || groupe.is_some();
        if force == "souple" {
            if !ciblee {
                for p in &profs {
                    entree
                        .evites
                        .entry(*p)
                        .or_default()
                        .extend(cases.iter().copied());
                }
            }
        } else if ciblee {
            let vises: Vec<Uuid> = entree
                .cours
                .iter()
                .filter(|c| {
                    classe.is_some_and(|x| c.classe_id == Some(x))
                        || groupe.is_some_and(|x| c.groupe_id == Some(x))
                        || niveau
                            .is_some_and(|x| c.classe_id.and_then(|k| niveaux.get(&k)) == Some(&x))
                })
                .map(|c| c.id)
                .collect();
            for c in vises {
                entree
                    .interdits_cours
                    .entry(c)
                    .or_default()
                    .extend(cases.iter().copied());
            }
        } else if nature == "reunion_reguliere" {
            entree.interdits.extend(cases);
        }
        // Les plages interdites à tout l'établissement sont déjà dans `interdits` (chargement commun).
    }
    Ok(())
}

/// Pause de midi et amplitude : le réglage de l'établissement (ou les valeurs par défaut), puis les contraintes
/// d'établissement, de la plus générale à la plus précise (tous, niveau, classe, groupe).
async fn limites(
    tx: &mut sqlx::PgConnection,
    e: Uuid,
    charge: &Chargement,
    entree: &mut moteur::Entree,
) -> Result<(), EntDbError> {
    let r: ReglageCalcul = sqlx::query_as(SELECT_REGLAGE)
        .bind(e)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .unwrap_or_default();
    let minutes = |t: &chrono::NaiveTime| u16::try_from(t.hour() * 60 + t.minute()).unwrap_or(0);
    entree.horaires = charge
        .horaires
        .iter()
        .map(|(d, f)| (minutes(d), minutes(f)))
        .collect();
    let seuil = |m: i16| {
        u16::try_from(m)
            .ok()
            .filter(|m| *m > 0)
            .map(|minutes| Seuil {
                minutes,
                obligatoire: r.obligatoire,
                poids: 30,
            })
    };
    let mut eleves = Limite {
        pause: seuil(r.pause_eleves),
        amplitude: seuil(r.amplitude_eleves),
    };
    let mut profs = Limite {
        pause: seuil(r.pause_profs),
        amplitude: seuil(r.amplitude_profs),
    };

    type Ligne = (
        String,
        String,
        Option<String>,
        Option<Uuid>,
        Option<Uuid>,
        Option<Uuid>,
        i16,
    );
    let lignes: Vec<Ligne> = sqlx::query_as(
        "SELECT nature, force, niveau, niveau_id, classe_id, groupe_id, valeur FROM ent_edt_contrainte_etab
          WHERE etablissement_id = $1 AND annee_id = $2 AND retiree_le IS NULL
            AND nature IN ('pause_minimale', 'amplitude_max') AND valeur IS NOT NULL AND site_id IS NULL
            AND 2 * (least(coalesce(valable_au, $4), $4) - greatest(coalesce(valable_du, $3), $3) + 1) >= $4 - $3 + 1
          ORDER BY (niveau_id IS NOT NULL)::int + 2 * (classe_id IS NOT NULL)::int + 3 * (groupe_id IS NOT NULL)::int,
                   cree_le, id",
    )
    .bind(e)
    .bind(charge.annee)
    .bind(charge.debut)
    .bind(charge.fin)
    .fetch_all(&mut *tx)
    .await
    .map_err(db)?;
    let niveaux = niveaux_des_classes(tx, e, charge.annee).await?;
    let de_contrainte = |force: &str, niveau: &Option<String>, valeur: i16| Seuil {
        minutes: u16::try_from(valeur).unwrap_or(0),
        obligatoire: force == "dure",
        poids: match niveau.as_deref() {
            Some("faible") => 10,
            Some("fort") => 60,
            _ => 30,
        },
    };
    let poser = |l: &mut Limite, nature: &str, s: Seuil| {
        if nature == "pause_minimale" {
            l.pause = Some(s);
        } else {
            l.amplitude = Some(s);
        }
    };
    let generales = |x: &&Ligne| x.3.is_none() && x.4.is_none() && x.5.is_none();
    for (nature, force, poids, _, _, _, valeur) in lignes.iter().filter(generales) {
        let s = de_contrainte(force, poids, *valeur);
        poser(&mut eleves, nature, s);
        poser(&mut profs, nature, s);
    }
    entree.limite_profs = profs;
    entree.limites_cours = entree.cours.iter().map(|c| (c.id, eleves)).collect();
    for (nature, force, poids, niveau, classe, groupe, valeur) in
        lignes.iter().filter(|x| !generales(x))
    {
        let s = de_contrainte(force, poids, *valeur);
        for c in &entree.cours {
            let vise = classe.is_some_and(|x| c.classe_id == Some(x))
                || groupe.is_some_and(|x| c.groupe_id == Some(x))
                || niveau.is_some_and(|x| c.classe_id.and_then(|k| niveaux.get(&k)) == Some(&x));
            if vise {
                if let Some(l) = entree.limites_cours.get_mut(&c.id) {
                    poser(l, nature, s);
                }
            }
        }
    }
    Ok(())
}

async fn niveaux_des_classes(
    tx: &mut sqlx::PgConnection,
    e: Uuid,
    annee: Uuid,
) -> Result<HashMap<Uuid, Uuid>, EntDbError> {
    Ok(sqlx::query_as::<_, (Uuid, Uuid)>(
        "SELECT id, niveau_id FROM ent_classe WHERE etablissement_id = $1 AND annee_id = $2 AND niveau_id IS NOT NULL",
    )
    .bind(e)
    .bind(annee)
    .fetch_all(&mut *tx)
    .await
    .map_err(db)?
    .into_iter()
    .collect())
}

/// Vœux arbitrés : « dur » bloque, « souple » se paie.
async fn voeux(
    tx: &mut sqlx::PgConnection,
    e: Uuid,
    charge: &Chargement,
    entree: &mut moteur::Entree,
) -> Result<(), EntDbError> {
    type Ligne = (
        Uuid,
        String,
        String,
        Option<i16>,
        Option<String>,
        Option<String>,
        Option<String>,
    );
    let lignes: Vec<Ligne> = sqlx::query_as(
        "SELECT v.agent_user_id, v.nature, v.arbitrage, v.jour_semaine, v.demi_journee, v.creneau_code, v.creneau_fin_code
           FROM ent_edt_voeu v
           JOIN ent_edt_voeu_campagne c ON c.id = v.campagne_id AND c.etablissement_id = v.etablissement_id
          WHERE v.etablissement_id = $1 AND c.annee_id = $2 AND c.etat <> 'brouillon' AND v.retire_le IS NULL
            AND v.arbitrage IN ('accepte_dur', 'souple')
            AND v.nature IN ('indisponibilite', 'demi_journee_libre', 'pas_premiere_heure', 'pas_derniere_heure')",
    )
    .bind(e)
    .bind(charge.annee)
    .fetch_all(&mut *tx)
    .await
    .map_err(db)?;
    let n = charge.codes.len();
    let position = |code: &Option<String>| {
        code.as_ref()
            .and_then(|c| charge.codes.iter().position(|x| x == c))
    };
    for (agent, nature, arbitrage, jour, demi, code, code_fin) in lignes {
        let jours: Vec<i16> = jour.map_or_else(|| entree.jours.clone(), |j| vec![j]);
        let creneaux: Vec<usize> = match nature.as_str() {
            "pas_premiere_heure" => vec![0],
            "pas_derniere_heure" => vec![n.saturating_sub(1)],
            _ => {
                let debut = position(&code).or_else(|| position(&code_fin));
                let fin = position(&code_fin).or(debut);
                // Un code absent de la grille ne bloque rien.
                if (code.is_some() || code_fin.is_some()) && debut.is_none() {
                    continue;
                }
                (0..n)
                    .filter(|i| {
                        debut
                            .zip(fin)
                            .is_none_or(|(d, f)| (d.min(f)..=d.max(f)).contains(i))
                    })
                    .filter(|i| {
                        demi.as_deref()
                            .is_none_or(|x| entree.demi_journees.get(*i).is_some_and(|y| y == x))
                    })
                    .collect()
            }
        };
        let cible = if arbitrage == "accepte_dur" {
            &mut entree.indispos
        } else {
            &mut entree.evites
        };
        let s = cible.entry(agent).or_default();
        for i in creneaux {
            s.extend(jours.iter().map(|j| (*j, i)));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::pieces_manquantes;

    #[test]
    fn les_seances_completent_le_volume() {
        assert_eq!(
            pieces_manquantes(3.0, 1.0, 60.0, None, "A"),
            vec![(1, "toutes"); 2]
        );
        assert_eq!(
            pieces_manquantes(1.5, 0.0, 60.0, None, "B"),
            vec![(1, "toutes"), (1, "B")]
        );
        assert!(pieces_manquantes(2.0, 2.0, 60.0, None, "A").is_empty());
        // Un cours d'une semaine sur deux : une heure en moyenne, deux séances cette semaine-là.
        assert_eq!(
            pieces_manquantes(1.0, 0.0, 60.0, Some("B"), "A"),
            vec![(1, "B"); 2]
        );
        // Créneaux de 55 minutes : 4 h 35 font 5 séances.
        assert_eq!(pieces_manquantes(4.58, 0.0, 55.0, None, "A").len(), 5);
    }
}
