#![allow(clippy::too_many_arguments, clippy::type_complexity)]
//! Socle 10 (emploi du temps), lot T7 — **diagnostic de faisabilité** (`docs/socles/10_EMPLOI_DU_TEMPS.md` §11.3, EDT-120).
//!
//! Avant toute génération, sans rien écrire ni placer, le diagnostic nomme les impossibilités évidentes d'une version
//! (brouillon ou publiée) : chaque problème est rattaché aux objets qui le causent (cours, intervenant, classe, lieu, pièce,
//! placement) et à l'écran qui le corrige (`structure`, `service`, `indisponibilite`, `lieu`, `verrou`, `grille`).
//!
//! | Code | Gravité | Contenu |
//! |---|---|---|
//! | `intervenant_surcharge` | bloquant | heures à placer d'un intervenant > créneaux qui lui restent (grille, plages interdites, indisponibilités dures) |
//! | `service_charge_elevee` | avertissement | plus de 22 h à placer pour un intervenant (maximum de service + deux HSA, R-01, R-04) |
//! | `public_surcharge` | bloquant | heures d'une classe > créneaux de sa grille (hors plages interdites) |
//! | `lieu_specialise_insuffisant` | bloquant | heures demandées d'un type de lieu > heures de salles de ce type |
//! | `piece_impossible` | bloquant | bloc consécutif plus long que la plus longue plage libre d'une demi-journée |
//! | `lieu_impose_indisponible` | bloquant | lieu imposé à une pièce, indisponible sur toute la semaine |
//! | `verrous_contradictoires` | bloquant | deux placements verrouillés simultanés partageant un intervenant, un lieu ou un élève |
//! | `cours_vacant`, `cours_sans_volume`, `cours_sans_public` | avertissement | signalés, jamais bloquants |
//! | `barrette_meme_professeur` | bloquant | deux cours alignés ont le même professeur |
//! | `barrette_volumes_differents` | avertissement | des séances ne seront pas alignées |
//!
//! Le diagnostic ne lit que des identifiants (jamais un nom, un motif ou un commentaire de vœu) : seules les indisponibilités
//! **dures** arbitrées (`accepte_dur`) comptent, sans leur motif, sur les seuls créneaux qu'elles nomment. Une contrainte datée ne
//! compte que si elle couvre au moins la moitié de la période de la version : deux semaines de travaux ne rendent pas la semaine
//! type impossible. Jours : lundi à vendredi, et le samedi (ses demi-journées) s'il est ouvré au profil de l'établissement. Limites : grille de l'établissement (ou du
//! premier site si elle est par site) ; quotité des temps partiels non encore modélisée.
//! Fonction pure ([`diagnostiquer`]) testée sans base ; chargement en lecture seule dans une transaction.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use chrono::{NaiveDate, NaiveTime};
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::ref_commun::{db, introuvable, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Seuil d'avertissement : maximum de service le plus haut (20 h, EPS) + deux HSA (R-01, R-04).
pub const SEUIL_SERVICE_HEURES: i64 = 22;
pub const JOURS_OUVRES: [i16; 5] = [1, 2, 3, 4, 5];
const SAMEDI: i16 = 6;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ObjetDiag {
    /// `cours`, `intervenant`, `classe`, `lieu`, `type_lieu`, `piece`, `placement`.
    pub genre: String,
    pub id: Option<Uuid>,
    /// Pour `type_lieu` : le code du type.
    pub code: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Probleme {
    pub code: String,
    /// `bloquant` ou `avertissement`.
    pub gravite: String,
    pub objets: Vec<ObjetDiag>,
    /// Créneaux demandés et disponibles quand le problème est un manque de capacité (demi-créneaux arrondis au créneau).
    pub demande: Option<i64>,
    pub capacite: Option<i64>,
    /// Écran qui corrige : `structure`, `service`, `indisponibilite`, `lieu`, `verrou`, `grille`.
    pub correction: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct RapportDiagnostic {
    pub version_id: Uuid,
    pub bloquants: Vec<Probleme>,
    pub avertissements: Vec<Probleme>,
    pub faisable: bool,
}

#[derive(Debug, Clone)]
pub struct CreneauDiag {
    pub demi_journee: String,
}

#[derive(Debug, Clone)]
pub struct PieceDiag {
    pub id: Uuid,
    pub cours_id: Uuid,
    pub duree: i16,
    pub semaine_type: String,
    pub consecutif: bool,
    pub type_lieu: Option<String>,
    pub lieu_impose: Option<Uuid>,
}

#[derive(Debug, Clone)]
pub struct CoursDiag {
    pub id: Uuid,
    pub classe_id: Option<Uuid>,
    pub groupe_id: Option<Uuid>,
    pub intervenants: Vec<Uuid>,
    /// `None` : non chargé (seuls les cours d'un placement verrouillé sont chargés).
    pub eleves: Option<BTreeSet<Uuid>>,
    /// Barrette (STR-58) : les cours alignés ont lieu au même moment.
    pub barrette: Option<Uuid>,
}

#[derive(Debug, Clone)]
pub struct VerrouDiag {
    pub placement_id: Uuid,
    pub cours_id: Uuid,
    pub jour: i16,
    pub debut: usize,
    pub fin: usize,
    pub lieux: Vec<Uuid>,
}

#[derive(Debug, Clone, Default)]
pub struct EntreeDiagnostic {
    /// Le samedi est ouvré (ses demi-journées fermées sont dans `interdits`).
    pub samedi: bool,
    /// Créneaux de la journée, dans l'ordre.
    pub grille: Vec<CreneauDiag>,
    pub pieces: Vec<PieceDiag>,
    pub cours: Vec<CoursDiag>,
    pub verrous: Vec<VerrouDiag>,
    /// `(id, type)` des salles utilisables.
    pub salles: Vec<(Uuid, String)>,
    /// Créneaux interdits à tout l'établissement `(jour, index)`.
    pub interdits: HashSet<(i16, usize)>,
    /// Indisponibilités dures par intervenant.
    pub indispos: HashMap<Uuid, HashSet<(i16, usize)>>,
    /// Indisponibilités par lieu.
    pub lieux_bloques: HashMap<Uuid, HashSet<(i16, usize)>>,
}

impl EntreeDiagnostic {
    fn jours(&self) -> Vec<i16> {
        JOURS_OUVRES
            .into_iter()
            .chain(self.samedi.then_some(SAMEDI))
            .collect()
    }
}

/// Créneaux visés par une indisponibilité : la plage de créneaux nommée, la demi-journée, ou toute la journée. Un code absent de
/// la grille ne bloque rien (le diagnostic ne nomme que des impossibilités certaines).
fn creneaux_du_voeu(
    codes: &[String],
    grille: &[CreneauDiag],
    demi: Option<&str>,
    debut: Option<&str>,
    fin: Option<&str>,
) -> Vec<usize> {
    let position = |code: &str| codes.iter().position(|c| c == code);
    let plage = match debut.or(fin) {
        None => 0..=grille.len(),
        Some(code) => {
            let Some(d) = position(code) else {
                return Vec::new();
            };
            let f = fin.and_then(position).unwrap_or(d);
            d.min(f)..=d.max(f)
        }
    };
    grille
        .iter()
        .enumerate()
        .filter(|(i, c)| plage.contains(i) && demi.is_none_or(|x| x == c.demi_journee))
        .map(|(i, _)| i)
        .collect()
}

fn poids(p: &PieceDiag) -> i64 {
    // Une pièce de semaine A ou B n'occupe son créneau qu'une semaine sur deux : demi-poids.
    let d = i64::from(p.duree);
    if p.semaine_type == "toutes" {
        2 * d
    } else {
        d
    }
}

fn en_creneaux(demi: i64) -> i64 {
    (demi + 1) / 2
}

fn objet(genre: &str, id: Uuid) -> ObjetDiag {
    ObjetDiag { genre: genre.into(), id: Some(id), code: None }
}

fn probleme(code: &str, bloquant: bool, objets: Vec<ObjetDiag>, demande: Option<i64>, capacite: Option<i64>, correction: &str) -> Probleme {
    Probleme {
        code: code.into(),
        gravite: if bloquant { "bloquant" } else { "avertissement" }.into(),
        objets,
        demande,
        capacite,
        correction: correction.into(),
    }
}

/// Plus longue suite de créneaux libres d'une demi-journée, un jour donné.
fn plus_longue_plage(e: &EntreeDiagnostic, jour: i16) -> usize {
    let (mut meilleur, mut courant) = (0usize, 0usize);
    let mut precedente: Option<&str> = None;
    for (i, c) in e.grille.iter().enumerate() {
        let libre = !e.interdits.contains(&(jour, i));
        if libre && precedente == Some(c.demi_journee.as_str()) {
            courant += 1;
        } else if libre {
            courant = 1;
        } else {
            courant = 0;
        }
        precedente = if libre { Some(c.demi_journee.as_str()) } else { None };
        meilleur = meilleur.max(courant);
    }
    meilleur
}

fn libres(e: &EntreeDiagnostic, bloques: Option<&HashSet<(i16, usize)>>) -> i64 {
    let mut n = 0;
    for j in e.jours() {
        for i in 0..e.grille.len() {
            if !e.interdits.contains(&(j, i)) && !bloques.is_some_and(|b| b.contains(&(j, i))) {
                n += 1;
            }
        }
    }
    n
}

/// Fonction pure : tous les problèmes d'une entrée, dans un ordre stable.
pub fn diagnostiquer(e: &EntreeDiagnostic) -> Vec<Probleme> {
    let mut out = Vec::new();
    let cours: HashMap<Uuid, &CoursDiag> = e.cours.iter().map(|c| (c.id, c)).collect();
    let mut pieces_du_cours: BTreeMap<Uuid, Vec<&PieceDiag>> = BTreeMap::new();
    for p in &e.pieces {
        pieces_du_cours.entry(p.cours_id).or_default().push(p);
    }

    // Cours sans volume, vacants, sans public (signalés, jamais bloquants).
    for c in &e.cours {
        let pieces = pieces_du_cours.get(&c.id);
        if pieces.is_none_or(|p| p.is_empty()) {
            out.push(probleme("cours_sans_volume", false, vec![objet("cours", c.id)], None, None, "structure"));
            continue;
        }
        if c.intervenants.is_empty() {
            out.push(probleme("cours_vacant", false, vec![objet("cours", c.id)], None, None, "service"));
        }
        let sans_public = (c.classe_id.is_none() && c.groupe_id.is_none())
            || (c.groupe_id.is_some() && c.eleves.as_ref().is_some_and(|x| x.is_empty()));
        if sans_public {
            out.push(probleme("cours_sans_public", false, vec![objet("cours", c.id)], None, None, "structure"));
        }
    }

    // Barrettes : même professeur sur deux cours alignés (impossible), ou séances qui ne se correspondent pas.
    let mut alignes: BTreeMap<Uuid, Vec<&CoursDiag>> = BTreeMap::new();
    for c in &e.cours {
        if let Some(b) = c.barrette {
            alignes.entry(b).or_default().push(c);
        }
    }
    for membres in alignes.values().filter(|m| m.len() > 1) {
        let objets: Vec<ObjetDiag> = membres.iter().map(|c| objet("cours", c.id)).collect();
        let mut profs = BTreeSet::new();
        if membres.iter().any(|c| c.intervenants.iter().any(|a| !profs.insert(*a))) {
            out.push(probleme("barrette_meme_professeur", true, objets.clone(), None, None, "service"));
        }
        let formes: BTreeSet<Vec<(i16, &str)>> = membres
            .iter()
            .map(|c| {
                let mut f: Vec<(i16, &str)> = pieces_du_cours
                    .get(&c.id)
                    .map(|l| l.iter().map(|p| (p.duree, p.semaine_type.as_str())).collect())
                    .unwrap_or_default();
                f.sort_unstable();
                f
            })
            .collect();
        if formes.len() > 1 {
            out.push(probleme("barrette_volumes_differents", false, objets, None, None, "structure"));
        }
    }

    // Intervenants : heures à placer contre créneaux restants.
    let mut par_agent: BTreeMap<Uuid, (i64, Vec<Uuid>)> = BTreeMap::new();
    for p in &e.pieces {
        if let Some(c) = cours.get(&p.cours_id) {
            for a in &c.intervenants {
                let l = par_agent.entry(*a).or_default();
                l.0 += poids(p);
                if !l.1.contains(&p.cours_id) {
                    l.1.push(p.cours_id);
                }
            }
        }
    }
    for (agent, (demi, cours_ids)) in &par_agent {
        let capacite = libres(e, e.indispos.get(agent));
        let demande = en_creneaux(*demi);
        let mut objets = vec![objet("intervenant", *agent)];
        objets.extend(cours_ids.iter().map(|c| objet("cours", *c)));
        if demande > capacite {
            out.push(probleme("intervenant_surcharge", true, objets.clone(), Some(demande), Some(capacite), "indisponibilite"));
        }
        if demande > SEUIL_SERVICE_HEURES {
            out.push(probleme("service_charge_elevee", false, objets, Some(demande), Some(SEUIL_SERVICE_HEURES), "service"));
        }
    }

    // Publics : heures d'une classe contre créneaux de sa grille.
    let mut par_classe: BTreeMap<Uuid, (i64, Vec<Uuid>)> = BTreeMap::new();
    for p in &e.pieces {
        if let Some(classe) = cours.get(&p.cours_id).and_then(|c| c.classe_id) {
            let l = par_classe.entry(classe).or_default();
            l.0 += poids(p);
            if !l.1.contains(&p.cours_id) {
                l.1.push(p.cours_id);
            }
        }
    }
    let capacite_classe = libres(e, None);
    for (classe, (demi, cours_ids)) in &par_classe {
        let demande = en_creneaux(*demi);
        if demande > capacite_classe {
            let mut objets = vec![objet("classe", *classe)];
            objets.extend(cours_ids.iter().map(|c| objet("cours", *c)));
            out.push(probleme("public_surcharge", true, objets, Some(demande), Some(capacite_classe), "structure"));
        }
    }

    // Lieux spécialisés : heures par type contre heures de salles de ce type.
    let mut par_type: BTreeMap<&str, (i64, Vec<Uuid>)> = BTreeMap::new();
    for p in &e.pieces {
        if let Some(t) = p.type_lieu.as_deref().filter(|t| !t.is_empty() && *t != "banalisee") {
            let l = par_type.entry(t).or_default();
            l.0 += poids(p);
            l.1.push(p.id);
        }
    }
    for (t, (demi, pieces)) in &par_type {
        let salles: Vec<&Uuid> = e.salles.iter().filter(|(_, ty)| ty == t).map(|(id, _)| id).collect();
        let capacite: i64 = salles.iter().map(|s| libres(e, e.lieux_bloques.get(*s))).sum();
        let demande = en_creneaux(*demi);
        if demande > capacite {
            let mut objets = vec![ObjetDiag { genre: "type_lieu".into(), id: None, code: Some((*t).to_string()) }];
            objets.extend(pieces.iter().map(|p| objet("piece", *p)));
            out.push(probleme("lieu_specialise_insuffisant", true, objets, Some(demande), Some(capacite), "lieu"));
        }
    }

    // Pièces impossibles à placer, lieu imposé indisponible.
    let plus_longue = e
        .jours()
        .into_iter()
        .map(|j| plus_longue_plage(e, j))
        .max()
        .unwrap_or(0);
    for p in &e.pieces {
        if p.consecutif && usize::try_from(p.duree).is_ok_and(|d| d > plus_longue) {
            out.push(probleme(
                "piece_impossible",
                true,
                vec![objet("piece", p.id), objet("cours", p.cours_id)],
                Some(i64::from(p.duree)),
                Some(plus_longue as i64),
                "grille",
            ));
        }
        if let Some(l) = p.lieu_impose {
            let bloques = e.lieux_bloques.get(&l);
            if !e.grille.is_empty() && bloques.is_some() && libres(e, bloques) == 0 {
                out.push(probleme(
                    "lieu_impose_indisponible",
                    true,
                    vec![objet("piece", p.id), objet("lieu", l), objet("cours", p.cours_id)],
                    None,
                    None,
                    "lieu",
                ));
            }
        }
    }

    // Verrous contradictoires : deux placements verrouillés simultanés qui partagent intervenant, lieu ou élève.
    for (i, a) in e.verrous.iter().enumerate() {
        for b in &e.verrous[i + 1..] {
            if a.jour != b.jour || a.debut > b.fin || b.debut > a.fin {
                continue;
            }
            let (ca, cb) = (cours.get(&a.cours_id), cours.get(&b.cours_id));
            let mut causes = Vec::new();
            if let (Some(ca), Some(cb)) = (ca, cb) {
                if ca.intervenants.iter().any(|x| cb.intervenants.contains(x)) {
                    causes.push("intervenant");
                }
                let meme_classe = ca.classe_id.is_some() && ca.classe_id == cb.classe_id;
                let eleves_communs = match (&ca.eleves, &cb.eleves) {
                    (Some(x), Some(y)) => x.intersection(y).next().is_some(),
                    _ => false,
                };
                if meme_classe || eleves_communs {
                    causes.push("public");
                }
            }
            if a.lieux.iter().any(|l| b.lieux.contains(l)) {
                causes.push("lieu");
            }
            if !causes.is_empty() {
                out.push(probleme(
                    "verrous_contradictoires",
                    true,
                    vec![
                        objet("placement", a.placement_id),
                        objet("placement", b.placement_id),
                        objet("cours", a.cours_id),
                        objet("cours", b.cours_id),
                    ],
                    None,
                    None,
                    "verrou",
                ));
            }
        }
    }
    out
}

pub fn rapport(version_id: Uuid, problemes: Vec<Probleme>) -> RapportDiagnostic {
    let (bloquants, avertissements): (Vec<_>, Vec<_>) = problemes.into_iter().partition(|p| p.gravite == "bloquant");
    RapportDiagnostic { version_id, faisable: bloquants.is_empty(), bloquants, avertissements }
}

/// Créneaux de la grille touchés par `[debut, fin)`.
pub(crate) fn indices_touches(grille: &[(NaiveTime, NaiveTime)], debut: NaiveTime, fin: NaiveTime) -> Vec<usize> {
    grille.iter().enumerate().filter(|(_, (d, f))| *d < fin && debut < *f).map(|(i, _)| i).collect()
}

impl PgEnt {
    /// EDT-120 : diagnostic de faisabilité d'une version, **sans écriture**. 404 si la version est inconnue.
    pub async fn edt_diagnostic(&self, a: &Acteur<'_>, version_id: Uuid) -> Result<RapportDiagnostic, EntDbError> {
        self.exiger_edt(a, Action::EdtPublicationLire).await?;
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await?;
        let c = charger_entree(&mut tx, e, version_id, false).await?;
        Ok(rapport(version_id, diagnostiquer(&c.entree)))
    }
}

/// Ce que le diagnostic et le moteur de génération lisent d'une version.
pub(crate) struct Chargement {
    pub annee: Uuid,
    /// Période de la version ; à défaut, l'année scolaire.
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    /// Codes et horaires des créneaux de la grille, dans l'ordre.
    pub codes: Vec<String>,
    pub horaires: Vec<(NaiveTime, NaiveTime)>,
    pub entree: EntreeDiagnostic,
}

/// `tous_les_eleves` : charge les élèves de chaque cours (moteur) au lieu des seuls cours verrouillés (diagnostic).
pub(crate) async fn charger_entree(
    tx: &mut sqlx::PgConnection,
    e: Uuid,
    version_id: Uuid,
    tous_les_eleves: bool,
) -> Result<Chargement, EntDbError> {
        // Période de la version ; à défaut, l'année scolaire.
        let (annee, debut, fin): (Uuid, NaiveDate, NaiveDate) = sqlx::query_as(
            "SELECT v.annee_id, coalesce(v.valable_du, a.date_debut), coalesce(v.valable_au, a.date_fin)
               FROM ent_edt_version v
               JOIN ent_annee_scolaire a ON a.id = v.annee_id AND a.etablissement_id = v.etablissement_id
              WHERE v.etablissement_id = $1 AND v.id = $2",
        )
        .bind(e)
        .bind(version_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;

        // Grille : celle de l'établissement, à défaut celle du premier site.
        let lignes: Vec<(String, String, NaiveTime, NaiveTime)> = sqlx::query_as(
            "SELECT code, demi_journee, heure_debut, heure_fin FROM ent_grille_horaire
              WHERE etablissement_id = $1
                AND (site_id IS NULL OR (NOT EXISTS (SELECT 1 FROM ent_grille_horaire g WHERE g.etablissement_id = $1 AND g.site_id IS NULL)
                     AND site_id = (SELECT g.site_id FROM ent_grille_horaire g WHERE g.etablissement_id = $1 AND g.site_id IS NOT NULL
                                ORDER BY g.site_id LIMIT 1)))
              ORDER BY heure_debut, ordre",
        )
        .bind(e)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let codes: Vec<String> = lignes.iter().map(|l| l.0.clone()).collect();
        let horaires: Vec<(NaiveTime, NaiveTime)> = lignes.iter().map(|l| (l.2, l.3)).collect();
        let mut entree = EntreeDiagnostic {
            grille: lignes.iter().map(|l| CreneauDiag { demi_journee: l.1.clone() }).collect(),
            ..Default::default()
        };
        // Samedi ouvré au profil de l'établissement : ses demi-journées fermées sont interdites.
        let samedi: Option<(bool, bool)> = sqlx::query_as(
            "SELECT matin, apres_midi FROM ent_etablissement_jour_ouvre WHERE etablissement_id = $1 AND jour = 'sam'",
        )
        .bind(e)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if let Some((matin, apres_midi)) = samedi {
            entree.samedi = true;
            for (i, c) in entree.grille.iter().enumerate() {
                if !(if c.demi_journee == "matin" {
                    matin
                } else {
                    apres_midi
                }) {
                    entree.interdits.insert((SAMEDI, i));
                }
            }
        }

        let pieces: Vec<(Uuid, Uuid, i16, String, bool, Option<String>, Option<Uuid>)> = sqlx::query_as(
            "SELECT p.id, b.cours_id, p.duree_creneaux, p.semaine_type, p.consecutif, p.type_lieu, p.lieu_impose_id
               FROM ent_edt_piece p JOIN ent_edt_besoin b ON b.id = p.besoin_id AND b.etablissement_id = p.etablissement_id
              WHERE p.etablissement_id = $1 AND b.version_id = $2 ORDER BY b.cours_id, p.ordre, p.id",
        )
        .bind(e)
        .bind(version_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        entree.pieces = pieces
            .into_iter()
            .map(|(id, cours_id, duree, semaine_type, consecutif, type_lieu, lieu_impose)| PieceDiag {
                id,
                cours_id,
                duree,
                semaine_type,
                consecutif,
                type_lieu,
                lieu_impose,
            })
            .collect();

        let cours: Vec<(Uuid, Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
            "SELECT id, classe_id, groupe_id FROM ent_cours WHERE etablissement_id = $1 AND annee_id = $2 AND ferme_le IS NULL",
        )
        .bind(e)
        .bind(annee)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let services: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT cours_id, prof_user_id FROM ent_service_enseignement
              WHERE etablissement_id = $1 AND annee_id = $2 AND cours_id IS NOT NULL AND etat = 'ouvert' AND prof_user_id IS NOT NULL",
        )
        .bind(e)
        .bind(annee)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut agents: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
        for (c, ag) in services {
            let l = agents.entry(c).or_default();
            if !l.contains(&ag) {
                l.push(ag);
            }
        }

        let barrettes: HashMap<Uuid, Uuid> = sqlx::query_as::<_, (Uuid, Uuid)>(
            "SELECT m.cours_id, m.alignement_id FROM ent_cours_alignement_membre m
               JOIN ent_cours c ON c.id = m.cours_id AND c.etablissement_id = m.etablissement_id
              WHERE m.etablissement_id = $1 AND c.annee_id = $2",
        )
        .bind(e)
        .bind(annee)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .collect();

        // Verrous : placements verrouillés de la version.
        let verrous: Vec<(Uuid, Uuid, i16, Option<String>, Option<i16>)> = sqlx::query_as(
            "SELECT id, cours_id, jour_semaine, creneau_debut_code, duree_creneaux FROM ent_edt_placement
              WHERE etablissement_id = $1 AND version_id = $2 AND verrouille",
        )
        .bind(e)
        .bind(version_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut cours_a_eleves: BTreeSet<Uuid> = BTreeSet::new();
        for (id, cours_id, jour, code, duree) in verrous {
            let (Some(code), Some(duree)) = (code, duree) else { continue };
            let Some(debut) = codes.iter().position(|c| *c == code) else { continue };
            let fin = debut + usize::try_from(duree).unwrap_or(1).saturating_sub(1);
            let lieux: Vec<Uuid> = sqlx::query_scalar(
                "SELECT lieu_id FROM ent_edt_placement_lieu WHERE etablissement_id = $1 AND placement_id = $2",
            )
            .bind(e)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            cours_a_eleves.insert(cours_id);
            entree.verrous.push(VerrouDiag { placement_id: id, cours_id, jour, debut, fin, lieux });
        }
        let mut eleves: HashMap<Uuid, BTreeSet<Uuid>> = HashMap::new();
        if tous_les_eleves {
            cours_a_eleves.extend(cours.iter().map(|c| c.0));
        }
        for c in &cours_a_eleves {
            let l: Vec<Uuid> = sqlx::query_scalar(
                "SELECT DISTINCT af.eleve_id FROM ent_cours c
                   JOIN ent_affectation af ON af.etablissement_id = c.etablissement_id
                        AND (af.classe_id = c.classe_id OR af.groupe_id = c.groupe_id)
                  WHERE c.etablissement_id = $1 AND c.id = $2
                    AND (af.date_fin IS NULL OR af.date_fin >= ent_aujourdhui_etab($1))",
            )
            .bind(e)
            .bind(c)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            eleves.insert(*c, l.into_iter().collect());
        }
        entree.cours = cours
            .into_iter()
            .map(|(id, classe_id, groupe_id)| CoursDiag {
                id,
                classe_id,
                groupe_id,
                intervenants: agents.get(&id).cloned().unwrap_or_default(),
                eleves: eleves.remove(&id),
                barrette: barrettes.get(&id).copied(),
            })
            .collect();

        entree.salles = sqlx::query_as(
            "SELECT id, type FROM ent_salle WHERE etablissement_id = $1 AND actif AND ferme_le IS NULL",
        )
        .bind(e)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;

        // Contraintes d'établissement : plages interdites de tout l'établissement, indisponibilités de lieux.
        let contraintes: Vec<(String, Option<Uuid>, Option<i16>, Option<NaiveTime>, Option<NaiveTime>, bool)> = sqlx::query_as(
            "SELECT nature, lieu_id, jour_semaine, heure_debut, heure_fin,
                    (site_id IS NULL AND niveau_id IS NULL AND classe_id IS NULL AND groupe_id IS NULL AND lieu_id IS NULL) AS globale
               FROM ent_edt_contrainte_etab
              WHERE etablissement_id = $1 AND annee_id = $2 AND retiree_le IS NULL AND force = 'dure'
                AND nature IN ('plage_interdite', 'lieu_indisponible')
                AND 2 * (least(coalesce(valable_au, $4), $4) - greatest(coalesce(valable_du, $3), $3) + 1) >= $4 - $3 + 1",
        )
        .bind(e)
        .bind(annee)
        .bind(debut)
        .bind(fin)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let jours_ouvres = entree.jours();
        let tous: Vec<usize> = (0..horaires.len()).collect();
        for (nature, lieu, jour, h_debut, h_fin, globale) in contraintes {
            let jours: Vec<i16> = jour.map_or_else(|| jours_ouvres.clone(), |j| vec![j]);
            let idx = match (h_debut, h_fin) {
                (Some(d), Some(f)) => indices_touches(&horaires, d, f),
                _ => tous.clone(),
            };
            if nature == "plage_interdite" && globale {
                for j in &jours {
                    entree.interdits.extend(idx.iter().map(|i| (*j, *i)));
                }
            } else if nature == "lieu_indisponible" {
                if let Some(l) = lieu {
                    let s = entree.lieux_bloques.entry(l).or_default();
                    for j in &jours {
                        s.extend(idx.iter().map(|i| (*j, *i)));
                    }
                }
            }
        }

        // Indisponibilités dures d'intervenants (vœux arbitrés `accepte_dur`) : jamais le motif.
        let voeux: Vec<(Uuid, Option<i16>, Option<String>, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT v.agent_user_id, v.jour_semaine, v.demi_journee, v.creneau_code, v.creneau_fin_code FROM ent_edt_voeu v
               JOIN ent_edt_voeu_campagne c ON c.id = v.campagne_id AND c.etablissement_id = v.etablissement_id
              WHERE v.etablissement_id = $1 AND c.annee_id = $2 AND c.etat <> 'brouillon' AND v.retire_le IS NULL
                AND v.nature = 'indisponibilite' AND v.arbitrage = 'accepte_dur'",
        )
        .bind(e)
        .bind(annee)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (agent, jour, demi, code, code_fin) in voeux {
            let jours: Vec<i16> = jour.map_or_else(|| jours_ouvres.clone(), |j| vec![j]);
            let s = entree.indispos.entry(agent).or_default();
            for i in creneaux_du_voeu(
                &codes,
                &entree.grille,
                demi.as_deref(),
                code.as_deref(),
                code_fin.as_deref(),
            ) {
                s.extend(jours.iter().map(|j| (*j, i)));
            }
        }
        Ok(Chargement { annee, debut, fin, codes, horaires, entree })
}


#[cfg(test)]
mod tests {
    use super::*;

    fn grille(n_matin: usize, n_am: usize) -> Vec<CreneauDiag> {
        let mut g = Vec::new();
        g.extend((0..n_matin).map(|_| CreneauDiag { demi_journee: "matin".into() }));
        g.extend((0..n_am).map(|_| CreneauDiag { demi_journee: "apres_midi".into() }));
        g
    }

    fn piece(cours: Uuid, duree: i16) -> PieceDiag {
        PieceDiag {
            id: Uuid::new_v4(),
            cours_id: cours,
            duree,
            semaine_type: "toutes".into(),
            consecutif: true,
            type_lieu: None,
            lieu_impose: None,
        }
    }

    fn cours(classe: Option<Uuid>, agents: Vec<Uuid>) -> CoursDiag {
        CoursDiag { id: Uuid::new_v4(), classe_id: classe, groupe_id: None, intervenants: agents, eleves: None, barrette: None }
    }

    fn codes(p: &[Probleme]) -> Vec<&str> {
        p.iter().map(|x| x.code.as_str()).collect()
    }

    #[test]
    fn un_professeur_a_30_heures_est_nomme() {
        // 5 jours × 6 créneaux = 30 créneaux libres ; 31 h demandées : surcharge et service élevé.
        let (agent, classe) = (Uuid::new_v4(), Uuid::new_v4());
        let c = cours(Some(classe), vec![agent]);
        let e = EntreeDiagnostic {
            grille: grille(3, 3),
            pieces: (0..31).map(|_| piece(c.id, 1)).collect(),
            cours: vec![c.clone()],
            ..Default::default()
        };
        let p = diagnostiquer(&e);
        assert!(codes(&p).contains(&"intervenant_surcharge"), "{p:?}");
        assert!(codes(&p).contains(&"service_charge_elevee"));
        assert!(codes(&p).contains(&"public_surcharge"), "la classe aussi dépasse sa grille");
        let s = p.iter().find(|x| x.code == "intervenant_surcharge").unwrap();
        assert_eq!((s.demande, s.capacite), (Some(31), Some(30)));
        assert!(s.objets.contains(&objet("intervenant", agent)) && s.objets.contains(&objet("cours", c.id)));
        assert_eq!(s.correction, "indisponibilite");
        assert!(!rapport(Uuid::nil(), p).faisable);
    }

    #[test]
    fn les_indisponibilites_dures_et_plages_interdites_reduisent_la_capacite() {
        let agent = Uuid::new_v4();
        let c = cours(Some(Uuid::new_v4()), vec![agent]);
        let mut e = EntreeDiagnostic {
            grille: grille(2, 2),
            pieces: (0..12).map(|_| piece(c.id, 1)).collect(),
            cours: vec![c],
            ..Default::default()
        };
        assert!(!codes(&diagnostiquer(&e)).contains(&"intervenant_surcharge"), "12 sur 20 : faisable");
        // Mercredi après-midi interdit (2 créneaux) et le jeudi entier indisponible pour l'agent : 20 - 2 - 4 = 14, encore faisable.
        e.interdits.extend([(3, 2), (3, 3)]);
        e.indispos.insert(agent, (0..4).map(|i| (4, i)).collect());
        assert!(!codes(&diagnostiquer(&e)).contains(&"intervenant_surcharge"));
        // Vendredi indisponible aussi : 20 - 2 - 8 = 10 < 12.
        e.indispos.get_mut(&agent).unwrap().extend((0..4).map(|i| (5, i)));
        let p = diagnostiquer(&e);
        let s = p.iter().find(|x| x.code == "intervenant_surcharge").unwrap();
        assert_eq!((s.demande, s.capacite), (Some(12), Some(10)), "{s:?}");
    }

    #[test]
    fn tp_sans_salle_de_tp_et_salles_insuffisantes() {
        let c = cours(Some(Uuid::new_v4()), vec![Uuid::new_v4()]);
        let mut p = piece(c.id, 2);
        p.type_lieu = Some("labo".into());
        let mut e = EntreeDiagnostic { grille: grille(2, 2), pieces: vec![p], cours: vec![c], ..Default::default() };
        let r = diagnostiquer(&e);
        let l = r.iter().find(|x| x.code == "lieu_specialise_insuffisant").expect("aucune salle de labo");
        assert_eq!((l.demande, l.capacite), (Some(2), Some(0)));
        assert_eq!(l.objets[0].code.as_deref(), Some("labo"));
        e.salles.push((Uuid::new_v4(), "labo".into()));
        assert!(!codes(&diagnostiquer(&e)).contains(&"lieu_specialise_insuffisant"));
    }

    #[test]
    fn bloc_de_trois_heures_dans_une_demi_journee_de_deux_creneaux() {
        let c = cours(Some(Uuid::new_v4()), vec![Uuid::new_v4()]);
        let mut e = EntreeDiagnostic { grille: grille(2, 2), pieces: vec![piece(c.id, 3)], cours: vec![c], ..Default::default() };
        assert!(codes(&diagnostiquer(&e)).contains(&"piece_impossible"));
        e.pieces[0].consecutif = false;
        assert!(!codes(&diagnostiquer(&e)).contains(&"piece_impossible"));
    }

    #[test]
    fn verrous_contradictoires_par_eleve_commun_et_lieu() {
        let (agent, lieu) = (Uuid::new_v4(), Uuid::new_v4());
        let eleve = Uuid::new_v4();
        let mut a = cours(None, vec![Uuid::new_v4()]);
        a.groupe_id = Some(Uuid::new_v4());
        a.eleves = Some([eleve].into_iter().collect());
        let mut b = cours(None, vec![agent]);
        b.groupe_id = Some(Uuid::new_v4());
        b.eleves = Some([eleve].into_iter().collect());
        let v = |cours: &CoursDiag, d, f, lieux: Vec<Uuid>| VerrouDiag {
            placement_id: Uuid::new_v4(),
            cours_id: cours.id,
            jour: 2,
            debut: d,
            fin: f,
            lieux,
        };
        let e = EntreeDiagnostic {
            grille: grille(3, 3),
            pieces: vec![piece(a.id, 1), piece(b.id, 1)],
            verrous: vec![v(&a, 0, 1, vec![]), v(&b, 1, 2, vec![])],
            cours: vec![a.clone(), b.clone()],
            ..Default::default()
        };
        assert!(codes(&diagnostiquer(&e)).contains(&"verrous_contradictoires"), "élève commun, créneau 1 en commun");
        // Pas de chevauchement : rien.
        let mut e2 = e.clone();
        e2.verrous = vec![v(&a, 0, 0, vec![lieu]), v(&b, 1, 1, vec![lieu])];
        assert!(!codes(&diagnostiquer(&e2)).contains(&"verrous_contradictoires"));
        // Même lieu au même créneau pour deux cours sans élève commun.
        a.eleves = Some(BTreeSet::new());
        let mut e3 = e.clone();
        e3.cours = vec![a.clone(), b.clone()];
        e3.verrous = vec![v(&a, 0, 0, vec![lieu]), v(&b, 0, 0, vec![lieu])];
        assert!(codes(&diagnostiquer(&e3)).contains(&"verrous_contradictoires"));
    }

    #[test]
    fn cours_vacant_sans_volume_sans_public_sont_des_avertissements() {
        let vacant = cours(Some(Uuid::new_v4()), vec![]);
        let sans_volume = cours(Some(Uuid::new_v4()), vec![Uuid::new_v4()]);
        let sans_public = cours(None, vec![Uuid::new_v4()]);
        let e = EntreeDiagnostic {
            grille: grille(2, 2),
            pieces: vec![piece(vacant.id, 1), piece(sans_public.id, 1)],
            cours: vec![vacant, sans_volume, sans_public],
            ..Default::default()
        };
        let r = rapport(Uuid::nil(), diagnostiquer(&e));
        assert!(r.faisable, "jamais bloquants");
        let c: Vec<&str> = r.avertissements.iter().map(|p| p.code.as_str()).collect();
        for attendu in ["cours_vacant", "cours_sans_volume", "cours_sans_public"] {
            assert!(c.contains(&attendu), "{attendu} : {c:?}");
        }
    }

    #[test]
    fn lieu_impose_indisponible_toute_la_semaine() {
        let lieu = Uuid::new_v4();
        let c = cours(Some(Uuid::new_v4()), vec![Uuid::new_v4()]);
        let mut p = piece(c.id, 1);
        p.lieu_impose = Some(lieu);
        let mut e = EntreeDiagnostic { grille: grille(1, 1), pieces: vec![p], cours: vec![c], ..Default::default() };
        assert!(!codes(&diagnostiquer(&e)).contains(&"lieu_impose_indisponible"));
        e.lieux_bloques.insert(lieu, JOURS_OUVRES.iter().flat_map(|j| (0..2).map(move |i| (*j, i))).collect());
        assert!(codes(&diagnostiquer(&e)).contains(&"lieu_impose_indisponible"));
    }

    #[test]
    fn indisponibilite_d_un_creneau_ne_bloque_que_ce_creneau() {
        let g = grille(2, 2);
        let codes: Vec<String> = ["M1", "M2", "S1", "S2"].map(String::from).to_vec();
        let c = |demi, debut, fin| creneaux_du_voeu(&codes, &g, demi, debut, fin);
        assert_eq!(c(None, None, None), vec![0, 1, 2, 3], "toute la journée");
        assert_eq!(c(Some("apres_midi"), None, None), vec![2, 3]);
        assert_eq!(
            c(None, Some("S1"), None),
            vec![2],
            "lundi S1 : un seul créneau"
        );
        assert_eq!(c(None, Some("M2"), Some("S1")), vec![1, 2]);
        assert_eq!(c(Some("matin"), Some("M2"), Some("S1")), vec![1]);
        assert!(
            c(None, Some("X9"), None).is_empty(),
            "code hors grille : rien de certain"
        );
    }

    #[test]
    fn samedi_ouvre_ajoute_sa_capacite() {
        let agent = Uuid::new_v4();
        let c = cours(Some(Uuid::new_v4()), vec![agent]);
        let mut e = EntreeDiagnostic {
            grille: grille(2, 2),
            pieces: (0..22).map(|_| piece(c.id, 1)).collect(),
            cours: vec![c],
            ..Default::default()
        };
        assert!(
            codes(&diagnostiquer(&e)).contains(&"intervenant_surcharge"),
            "22 sur 20"
        );
        // Samedi matin seulement : 22 sur 22.
        e.samedi = true;
        e.interdits.extend([(SAMEDI, 2), (SAMEDI, 3)]);
        assert!(!codes(&diagnostiquer(&e)).contains(&"intervenant_surcharge"));
        assert!(!codes(&diagnostiquer(&e)).contains(&"public_surcharge"));
    }

    #[test]
    fn pieces_en_semaine_alternee_comptent_pour_moitie() {
        let agent = Uuid::new_v4();
        let c = cours(Some(Uuid::new_v4()), vec![agent]);
        let mut pieces: Vec<PieceDiag> = (0..40).map(|_| piece(c.id, 1)).collect();
        for p in &mut pieces {
            p.semaine_type = "A".into();
        }
        let e = EntreeDiagnostic { grille: grille(2, 2), pieces, cours: vec![c], ..Default::default() };
        assert!(!codes(&diagnostiquer(&e)).contains(&"intervenant_surcharge"), "40 demi-heures = 20 créneaux sur 20");
    }
}
