//! L'IA des métiers (déclarés dans `ent_ia::metiers`) : les choix proposés et les **lectures** de chaque domaine. Chaque lecture appelle le
//! service de l'écran du domaine avec l'identité de la personne : l'assistant ne voit jamais plus qu'elle. Les vues sont des textes courts,
//! sans identifiant interne, sans motif d'absence ni donnée de santé.

use crate::documents_pieces::{EtatManque, SujetPiece};
use crate::internat_nuit::{db, refus};
use crate::msg_m3::Traitement;
use crate::ref_commun::Acteur;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use domain_eleve::horloge::date_paris;
use ent_auth::Action;
use ent_ia::lecture_texte::{lire_convocation, trier_message, Indice, LectureConvocation};
use ent_ia::{CibleMetier, Metier};
use std::collections::HashSet;
use uuid::Uuid;

/// Un choix proposé avant de lancer une tâche.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChoixMetier {
    pub id: Uuid,
    pub libelle: String,
}

/// Ce qu'une lecture a calculé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VueMetier {
    pub texte: String,
    pub lignes: u32,
    /// L'élève choisi est marqué « hors IA » : rien n'a été lu (le journal le dit).
    pub hors_ia: bool,
}

/// Lignes détaillées au plus dans une vue ; le reste est compté, jamais passé sous silence.
const MAX_LIGNES: usize = 40;

/// Fils lus au plus par état d'une boîte (plafond du service).
const MAX_FILS: i64 = 200;

/// Le droit du domaine (celui qui n'est pas `ia.utiliser`), qui borne la portée.
fn droit_du_metier(m: &Metier) -> Result<Action, EntDbError> {
    ent_ia::capacite(m.code)
        .and_then(|c| c.droits.iter().copied().find(|d| *d != Action::IaUtiliser))
        .ok_or(EntDbError::Forbidden)
}

fn vue(titre: String, lignes: Vec<String>, vide: &str) -> VueMetier {
    let total = lignes.len();
    let mut texte = titre;
    if total == 0 {
        texte.push('\n');
        texte.push_str(vide);
    }
    for l in lignes.iter().take(MAX_LIGNES) {
        texte.push_str("\n- ");
        texte.push_str(l);
    }
    if total > MAX_LIGNES {
        texte.push_str(&format!(
            "\n… et {} autre(s) : voir l'écran du module.",
            total - MAX_LIGNES
        ));
    }
    VueMetier {
        texte,
        lignes: u32::try_from(total).unwrap_or(u32::MAX),
        hors_ia: false,
    }
}

fn euros(centimes: i64) -> String {
    format!("{},{:02} €", centimes / 100, (centimes % 100).abs())
}

fn jj(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

/// Premier et dernier jour (Paris) d'une absence dont la fin est exclusive : une journée entière finit à minuit le lendemain.
fn jours_absence(debut: DateTime<Utc>, fin: DateTime<Utc>) -> (NaiveDate, NaiveDate) {
    let d = date_paris(debut);
    (d, date_paris(fin - Duration::seconds(1)).max(d))
}

fn etat_absence(etat: &str) -> &'static str {
    match etat {
        "signalee" => "signalée, à confirmer",
        "declaree" => "déclarée",
        "en_instruction" => "en instruction",
        "prise_en_compte" => "prise en compte",
        "decision_employeur" => "décision de l'employeur reçue",
        "validee" => "validée",
        "refusee" => "refusée",
        "traitee" => "traitée",
        "close" => "clôturée",
        "annulee" => "annulée",
        _ => "état à voir dans vos absences",
    }
}

fn debut_annee_scolaire(jour: NaiveDate) -> NaiveDate {
    let an = if jour.month() >= 8 {
        jour.year()
    } else {
        jour.year() - 1
    };
    NaiveDate::from_ymd_opt(an, 8, 1).unwrap_or(jour)
}

impl PgEnt {
    /// Les listes de stage nomment l'élève sans donner sa fiche : celle-ci se retrouve par le stage, pour en retirer les
    /// élèves protégés que la personne n'a pas à voir. Un stage dont l'élève ne se retrouve pas sort aussi de la liste.
    async fn retirer_stages_caches<T: Send>(
        &self,
        a: &Acteur<'_>,
        liste: &mut Vec<T>,
        stage: impl Fn(&T) -> Uuid + Send + Sync,
    ) -> Result<(), EntDbError> {
        let ids: Vec<Uuid> = liste.iter().map(&stage).collect();
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let eleves: std::collections::HashMap<Uuid, Uuid> = sqlx::query_as::<_, (Uuid, Uuid)>(
            "SELECT id, eleve_id FROM ent_stage WHERE etablissement_id = $1 AND id = ANY($2)",
        )
        .bind(a.etablissement_id)
        .bind(&ids)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .collect();
        tx.commit().await.map_err(db)?;
        let tous: Vec<Uuid> = eleves.values().copied().collect();
        let caches = self
            .eleves_caches_au_tiers(a.etablissement_id, a.user_id, a.role, &tous)
            .await?;
        liste.retain(|x| eleves.get(&stage(x)).is_some_and(|e| !caches.contains(e)));
        Ok(())
    }

    /// Les choix offerts avant de lancer `m` : les élèves de la portée de la personne (recherche par nom), ou ses boîtes.
    pub async fn ia_metier_choix(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        m: &Metier,
        recherche: &str,
    ) -> Result<Vec<ChoixMetier>, EntDbError> {
        match m.cible {
            CibleMetier::Aucune => Ok(Vec::new()),
            CibleMetier::Boite => {
                let mut choix = Vec::new();
                for b in self
                    .boites_du_personnel_for_actor(etab, acteur, role)
                    .await?
                {
                    // Qui gère les boîtes les voit toutes, mais ne lit que celles dont il est membre.
                    if b.actif && self.est_membre_boite(etab, b.id, acteur).await? {
                        choix.push(ChoixMetier {
                            id: b.id,
                            libelle: b.libelle,
                        });
                    }
                }
                Ok(choix)
            }
            CibleMetier::Eleve => {
                let droit = droit_du_metier(m)?;
                let portee: Option<Vec<Uuid>> = self
                    .eleves_autorises(etab, acteur, role, droit)
                    .await?
                    .map(|s| s.into_iter().collect());
                let recherche = recherche.trim();
                if recherche.chars().count() < 2 {
                    return Ok(Vec::new());
                }
                let motif = format!(
                    "%{}%",
                    recherche
                        .replace('\\', "\\\\")
                        .replace('%', "\\%")
                        .replace('_', "\\_")
                );
                let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
                let mut lignes: Vec<(Uuid, String)> = sqlx::query_as(
                    "SELECT id, btrim(nom || ' ' || prenom) || CASE WHEN btrim(classe) = '' THEN '' ELSE ' (' || classe || ')' END
                       FROM ent_eleve
                      WHERE etablissement_id = $1 AND fusionne_dans IS NULL AND COALESCE(statut, 'scolarise') NOT IN ('sorti', 'archive')
                        AND ($2::uuid[] IS NULL OR id = ANY($2))
                        AND (ent_unaccent(lower(nom || ' ' || prenom)) LIKE ent_unaccent(lower($3))
                             OR ent_unaccent(lower(prenom || ' ' || nom)) LIKE ent_unaccent(lower($3)))
                      ORDER BY nom, prenom, id LIMIT 60",
                )
                .bind(etab)
                .bind(portee)
                .bind(motif)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
                tx.commit().await.map_err(db)?;
                self.retirer_eleves_caches(etab, acteur, role, &mut lignes, |l| l.0)
                    .await?;
                Ok(lignes
                    .into_iter()
                    .take(20)
                    .map(|(id, libelle)| ChoixMetier { id, libelle })
                    .collect())
            }
        }
    }

    /// L'élève choisi est dans la portée de la personne et sa fiche ne lui est pas cachée. Même refus dans tous les cas : ni la
    /// protection, ni la marque « hors IA », ni l'existence de l'élève ne se devinent.
    async fn ia_exiger_eleve(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        m: &Metier,
        eleve: Uuid,
    ) -> Result<(), EntDbError> {
        let portee = self
            .eleves_autorises(etab, acteur, role, droit_du_metier(m)?)
            .await?;
        if portee.is_some_and(|p| !p.contains(&eleve))
            || self.eleve_cache_au_tiers(etab, acteur, role, eleve).await?
        {
            return Err(EntDbError::Forbidden);
        }
        Ok(())
    }

    async fn ia_eleve_hors_ia(&self, etab: Uuid, eleve: Uuid) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let exclu: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_ia_exclusion WHERE etablissement_id = $1 AND eleve_id = $2 AND levee_le IS NULL)",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(exclu)
    }

    /// Élèves nommés dans `texte`, parmi ceux dont la fiche n'est pas cachée à la personne : l'assistant ne confirme jamais la présence
    /// d'un élève protégé. Prénoms et noms de naissance compris.
    async fn ia_eleves_cites(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        texte: &str,
    ) -> Result<Vec<String>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let noms: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT DISTINCT e.id, btrim(pr || ' ' || n)
               FROM ent_eleve e
              CROSS JOIN LATERAL unnest(ARRAY[e.prenom] || COALESCE(e.prenoms, '{}')) AS pr
              CROSS JOIN LATERAL unnest(ARRAY[e.nom, e.nom_naissance]) AS n
              WHERE e.etablissement_id = $1 AND pr IS NOT NULL AND n IS NOT NULL",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut cites = cites(texte, noms);
        self.retirer_eleves_caches(etab, acteur, role, &mut cites, |c| c.0)
            .await?;
        Ok(cites.into_iter().map(|(_, n)| n).collect())
    }

    /// La lecture d'un métier. `cible` est l'élève ou la boîte choisie, `saisie` le texte tapé (relecture seulement).
    pub async fn ia_metier_vue(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        m: &Metier,
        cible: Option<Uuid>,
        saisie: &str,
    ) -> Result<VueMetier, EntDbError> {
        let jour = self.aujourdhui_etablissement(etab).await?;
        match (m.cible, cible) {
            (CibleMetier::Eleve, None) => return Err(refus("choisissez un élève")),
            (CibleMetier::Boite, None) => return Err(refus("choisissez une boîte")),
            (CibleMetier::Eleve, Some(eleve)) => {
                // Le droit sur l'élève d'abord : la marque n'est dite qu'à qui peut voir l'élève.
                self.ia_exiger_eleve(etab, acteur, role, m, eleve).await?;
                if self.ia_eleve_hors_ia(etab, eleve).await? {
                    let mut v = vue(
                        "Élève « hors IA »".into(),
                        Vec::new(),
                        "La famille ou l'établissement a demandé que les données de cet élève ne soient pas traitées par l'assistant. Ouvrez l'écran du module.",
                    );
                    v.hors_ia = true;
                    return Ok(v);
                }
            }
            _ => {}
        }
        let cible = || cible.ok_or(EntDbError::Forbidden);
        Ok(match m.code {
            "documents.pieces_manquantes" => {
                let a = Acteur {
                    etablissement_id: etab,
                    user_id: acteur,
                    role,
                };
                let l = self
                    .ce_qui_manque_for_actor(&a, SujetPiece::Eleve(cible()?))
                    .await?;
                let lignes = l
                    .into_iter()
                    .map(|p| {
                        let etat = match p.etat {
                            EtatManque::AFournir => "à fournir",
                            EtatManque::EnAnalyse => "en cours d'analyse",
                            EtatManque::RecueEnAttente => "reçue, à contrôler",
                            EtatManque::Refusee => "refusée, à redéposer",
                            EtatManque::Perimee => "périmée, à renouveler",
                        };
                        let echeance = p
                            .echeance
                            .map(|d| format!(", pour le {}", jj(d)))
                            .unwrap_or_default();
                        let facultative = if p.obligatoire { "" } else { " (facultative)" };
                        format!("{} : {etat}{echeance}{facultative}", p.libelle)
                    })
                    .collect();
                vue(
                    "Pièces attendues :".into(),
                    lignes,
                    "Aucune pièce ne manque.",
                )
            }
            "assiduite.expliquer_decompte" => {
                let du = jour - chrono::Duration::days(30);
                let l = self
                    .decompte_eleve_explique_for_actor(etab, acteur, role, cible()?, du, jour)
                    .await?;
                let lignes = l
                    .into_iter()
                    .filter(|(d, _)| d.compte)
                    .map(|(_, t)| t)
                    .collect();
                vue(
                    "Demi-journées comptées (30 jours) :".into(),
                    lignes,
                    "Aucune demi-journée comptée.",
                )
            }
            "assiduite.statistiques" => {
                let du = jour - chrono::Duration::days(30);
                let s = self
                    .statistiques_assiduite_for_actor(etab, acteur, role, du, jour)
                    .await?;
                let mut classes: Vec<_> = s
                    .classes
                    .iter()
                    .filter(|c| c.demi_journees_absence > 0)
                    .collect();
                classes.sort_by(|a, b| {
                    b.demi_journees_absence
                        .cmp(&a.demi_journees_absence)
                        .then(a.classe.cmp(&b.classe))
                });
                let mut lignes: Vec<String> = classes
                    .iter()
                    .take(10)
                    .map(|c| {
                        format!(
                            "{} : {} demi-journée(s) dont {} non justifiée(s)",
                            c.classe, c.demi_journees_absence, c.dont_non_justifiees
                        )
                    })
                    .collect();
                if let Some(j) = s
                    .jours
                    .iter()
                    .max_by_key(|j| j.matin + j.apres_midi)
                    .filter(|j| j.matin + j.apres_midi > 0)
                {
                    const NOMS: [&str; 7] = [
                        "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche",
                    ];
                    let nom = NOMS[(j.jour_semaine.clamp(1, 7) - 1) as usize];
                    let moment = if j.matin >= j.apres_midi {
                        "le matin"
                    } else {
                        "l'après-midi"
                    };
                    lignes.push(format!("Jour le plus touché : le {nom} ({moment})"));
                }
                vue(
                    "Absences des 30 derniers jours :".into(),
                    lignes,
                    "Aucune absence comptée.",
                )
            }
            "assiduite.ce_matin" => {
                let maintenant = self.maintenant_etablissement(etab).await?;
                let t = self
                    .tableau_du_jour_for_actor(etab, acteur, role, jour, maintenant)
                    .await?;
                let arrivees = self
                    .retards_du_jour_for_actor(etab, acteur, role, Some(jour))
                    .await?;
                let sans_appel = &t.verification.seances_sans_appel;
                let mut lignes: Vec<String> = sans_appel
                    .iter()
                    .map(|x| {
                        let etat = if x.etat == "non_clos" {
                            "non clos"
                        } else {
                            "non fait"
                        };
                        format!(
                            "Appel {etat} : {}, {} ({})",
                            x.classe,
                            x.matiere,
                            x.heure_debut.format("%H:%M")
                        )
                    })
                    .collect();
                let (sans_nouvelle, prevenues): (Vec<_>, Vec<_>) = t
                    .absents
                    .iter()
                    .partition(|x| !x.prevenue && x.statut == "a_traiter");
                let a_justifier = prevenues.iter().filter(|x| x.statut == "a_traiter").count();
                lignes.extend(sans_nouvelle.iter().map(|x| {
                    let heures = if x.seances.is_empty() {
                        String::new()
                    } else {
                        format!(" ({})", x.seances.join(", "))
                    };
                    format!("Absent sans nouvelle : {} {}{heures}", x.prenom, x.nom)
                }));
                // Retards enregistrés à l'arrivée, puis ceux notés à l'appel seulement.
                let mut retards: Vec<String> = arrivees
                    .iter()
                    .filter(|r| !r.annule)
                    .map(|r| {
                        format!(
                            "Retard : {}, arrivée à {} ({} min)",
                            r.eleve_nom,
                            r.arrivee.format("%H:%M"),
                            r.minutes
                        )
                    })
                    .collect();
                retards.extend(
                    t.retards
                        .iter()
                        .filter(|r| !arrivees.iter().any(|a| a.eleve_id == r.eleve_id))
                        .map(|r| {
                            let duree =
                                r.minutes.map(|n| format!(" ({n} min)")).unwrap_or_default();
                            format!("Retard noté à l'appel : {} {}{duree}", r.prenom, r.nom)
                        }),
                );
                let n = retards.len();
                lignes.extend(retards);
                vue(
                    format!(
                        "Aujourd'hui {} : {} élève(s) absent(s), dont {} sans nouvelle et {a_justifier} prévenu(s) à justifier ; {} appel(s) manquant(s) ; {n} retard(s).",
                        jj(jour),
                        t.absents.len(),
                        sans_nouvelle.len(),
                        sans_appel.len()
                    ),
                    lignes,
                    "Rien à traiter pour l'instant.",
                )
            }
            "discipline.file" => {
                let file = self.discipline_file_for_actor(etab, acteur, role).await?;
                let lignes = file
                    .into_iter()
                    .map(|l| {
                        format!(
                            "Incident {} du {} : gravité {}, état {}, {} élève(s) sans suite",
                            l.numero,
                            date_paris(l.survenu_le).format("%d/%m"),
                            l.gravite,
                            l.etat,
                            l.eleves_sans_suite
                        )
                    })
                    .collect();
                vue(
                    "Incidents à traiter :".into(),
                    lignes,
                    "Aucun incident en attente.",
                )
            }
            "discipline.eleve_synthese" => {
                let du = debut_annee_scolaire(jour);
                let s = self
                    .discipline_synthese_conseil_for_actor(etab, acteur, role, cible()?, du, jour)
                    .await?;
                let mut lignes = vec![
                    format!("Exclusions de cours : {}", s.exclusions_cours),
                    format!(
                        "Retenues faites : {}, non faites : {}",
                        s.retenues_faites, s.retenues_manquees
                    ),
                    format!(
                        "Observations positives : {}, négatives : {}",
                        s.observations_positives, s.observations_negatives
                    ),
                    format!("Mesures en cours : {}", s.mesures_en_cours),
                ];
                lignes.extend(
                    s.punitions
                        .iter()
                        .map(|p| format!("{} : {}", p.libelle, p.n)),
                );
                lignes.extend(s.sanctions.iter().map(|x| {
                    format!(
                        "Sanction : {} (décidée le {})",
                        x.libelle,
                        jj(x.decision_le)
                    )
                }));
                vue(
                    format!("Vie scolaire du {} au {} :", jj(du), jj(jour)),
                    lignes,
                    "Rien à signaler.",
                )
            }
            "absences.impact_du_jour" => {
                let t = self
                    .tableau_jour_for_actor(etab, acteur, role, jour)
                    .await?;
                let c = &t.compteurs;
                let lignes = vec![
                    format!("Absents : {}", t.absents.len()),
                    format!("Séances à traiter : {}", c.a_traiter),
                    format!(
                        "Remplacement proposé : {}, sollicité : {}, assuré : {}",
                        c.propose, c.sollicite, c.remplace
                    ),
                    format!(
                        "Autre cours : {}, déplacées : {}, annulées : {}",
                        c.autre_cours, c.deplace, c.annule
                    ),
                    format!("Non assurées : {}", c.non_assure),
                ];
                vue(format!("Organisation du {} :", jj(jour)), lignes, "")
            }
            "messagerie.boite_a_traiter" => {
                let boite = cible()?;
                // Une demande par état ouvert : les fils déjà traités ne prennent pas la place de ceux qui attendent.
                let mut file = Vec::new();
                let mut plein = false;
                for etat in [
                    Traitement::Nouveau,
                    Traitement::Pris,
                    Traitement::AttenteFamille,
                ] {
                    let l = self
                        .file_boite_for_actor(etab, acteur, role, boite, Some(etat), MAX_FILS)
                        .await?;
                    plein |= i64::try_from(l.len()).is_ok_and(|n| n >= MAX_FILS);
                    file.extend(l);
                }
                file.sort_by_key(|l| {
                    (
                        !l.urgence,
                        l.echeance.is_none(),
                        l.echeance,
                        l.dernier_message_le,
                    )
                });
                let ids: Vec<Uuid> = file.iter().map(|l| l.fil_id).collect();
                let sensibles = self.ia_fils_sensibles(etab, boite, &ids).await?;
                let lignes = file
                    .into_iter()
                    .map(|l| {
                        let urgent = if l.urgence { "URGENT, " } else { "" };
                        let echeance = l
                            .echeance
                            .map(|d| format!(", réponse attendue le {}", jj(d)))
                            .unwrap_or_default();
                        let sujet = if sensibles.contains(&l.fil_id) {
                            "message sensible, sujet à lire dans la boîte"
                        } else {
                            l.sujet.as_str()
                        };
                        format!("{urgent}{sujet} : {}{echeance}", l.statut.replace('_', " "))
                    })
                    .collect::<Vec<_>>();
                let n = lignes.len();
                let au_moins = if plein { "Au moins " } else { "" };
                vue(
                    format!("{au_moins}{n} fil(s) à traiter :"),
                    lignes,
                    "La boîte est à jour.",
                )
            }
            "accueil.qui_peut_chercher" => {
                let p = self
                    .personnes_autorisees_a(etab, acteur, role, cible()?, chrono::Utc::now())
                    .await?;
                let nom = |x: &ent_types::accueil::PersonneRemiseDto| {
                    format!("{} {}", x.nom, x.prenom).trim().to_string()
                };
                // Les interdictions en tête, sans motif : c'est ce que l'agent doit voir avant tout.
                let mut lignes: Vec<String> = p
                    .interdites
                    .iter()
                    .map(|x| format!("NE PAS REMETTRE à {}", nom(x)))
                    .collect();
                if p.interdiction_sans_cible {
                    lignes.push("ATTENTION : une interdiction est en vigueur sans personne identifiée. Demandez à la direction avant de remettre l'élève.".into());
                }
                lignes.extend(p.autorisees.iter().map(|x| match &x.relation {
                    Some(r) => format!("{} ({r})", nom(x)),
                    None => nom(x),
                }));
                vue(
                    "Aujourd'hui (pièce d'identité à vérifier à la remise) :".into(),
                    lignes,
                    "Aucune personne autorisée enregistrée.",
                )
            }
            "absences.mes_absences" => {
                let depuis = debut_annee_scolaire(jour);
                let mut l = self.mes_absences_for_actor(etab, acteur, role).await?;
                l.retain(|a| jours_absence(a.debut, a.fin).1 >= depuis);
                let lignes = l
                    .into_iter()
                    .map(|a| {
                        let (d, f) = jours_absence(a.debut, a.fin);
                        let dates = if d == f {
                            format!("le {}", jj(d))
                        } else {
                            format!("du {} au {}", jj(d), jj(f))
                        };
                        format!("{dates} : {}", etat_absence(&a.etat))
                    })
                    .collect();
                vue(
                    "Vos absences de l'année :".into(),
                    lignes,
                    "Aucune absence enregistrée cette année.",
                )
            }
            "absences.lire_convocation" => match lire_convocation(saisie, jour) {
                LectureConvocation::Sante => vue(
                    "Convocation non lue".into(),
                    Vec::new(),
                    "Ce texte parle de santé : saisissez l'absence à la main.",
                ),
                LectureConvocation::Instruction => vue(
                    "Convocation non lue".into(),
                    Vec::new(),
                    "Ce texte donne des ordres à un assistant : saisissez l'absence à la main.",
                ),
                LectureConvocation::Plages(plages) => {
                    let lignes = plages
                        .into_iter()
                        .map(|p| {
                            let heures = match p.heures {
                                None => "journée".to_string(),
                                Some((d, None)) => format!("à partir de {}", d.format("%H:%M")),
                                Some((d, Some(f))) => {
                                    format!("de {} à {}", d.format("%H:%M"), f.format("%H:%M"))
                                }
                            };
                            format!("{} : {heures}", p.jour.format("%d/%m/%Y"))
                        })
                        .collect();
                    vue(
                        "Dates repérées, à vérifier sur la convocation puis à saisir :".into(),
                        lignes,
                        "Aucune date à venir repérée.",
                    )
                }
            },
            "messagerie.tri_boite" => {
                let boite = cible()?;
                let file = self
                    .file_boite_for_actor(
                        etab,
                        acteur,
                        role,
                        boite,
                        Some(Traitement::Nouveau),
                        MAX_FILS,
                    )
                    .await?;
                let ids: Vec<Uuid> = file.iter().map(|l| l.fil_id).collect();
                let sensibles = self.ia_fils_sensibles(etab, boite, &ids).await?;
                let mut lignes = Vec::new();
                for l in file.iter().take(MAX_LIGNES) {
                    let urgent = if l.urgence { "URGENT, " } else { "" };
                    if sensibles.contains(&l.fil_id) {
                        lignes.push(format!("{urgent}message sensible : à lire dans la boîte"));
                        continue;
                    }
                    if self.ia_eleve_hors_ia(etab, l.eleve_id).await? {
                        lignes.push(format!("{urgent}{} : élève « hors IA », non lu", l.sujet));
                        continue;
                    }
                    // Un seul contrôle de lecture, celui de la messagerie : ce que la boîte n'ouvrirait pas n'est pas lu ici.
                    let lisible = match self.messages.get_fil(etab, l.fil_id).await? {
                        Some(f) => self.actor_can_access_fil(etab, acteur, role, &f).await?,
                        None => false,
                    };
                    if !lisible {
                        continue;
                    }
                    // Lecture sans accusé : trier ne doit pas faire croire à la famille que son message a été lu.
                    let dernier = self
                        .messages
                        .list_messages(etab, l.fil_id, acteur)
                        .await?
                        .pop()
                        .map(|m| m.corps)
                        .unwrap_or_default();
                    let reperes: Vec<&str> = trier_message(&format!("{}\n{dernier}", l.sujet))
                        .into_iter()
                        .map(Indice::libelle)
                        .collect();
                    let reperes = if reperes.is_empty() {
                        "à lire".to_string()
                    } else {
                        reperes.join(", ")
                    };
                    lignes.push(format!("{urgent}{} : {reperes}", l.sujet));
                }
                lignes.sort_by_key(|x| !x.starts_with("URGENT"));
                vue(
                    format!("{} nouveau(x) fil(s), repères à vérifier :", file.len()),
                    lignes,
                    "Aucun nouveau message.",
                )
            }
            "annonces.suivi" => {
                let pubs = self
                    .pub_mes_publications_for_actor(etab, acteur, role)
                    .await?;
                let lignes = pubs
                    .into_iter()
                    // Qui publie pour tout l'établissement reçoit aussi celles des autres : ici, les siennes seulement.
                    .filter(|p| p.statut == "publiee" && p.auteur_user_id == acteur)
                    .map(|p| {
                        let relances = if p.nb_relances > 0 {
                            format!(", {} relance(s)", p.nb_relances)
                        } else {
                            String::new()
                        };
                        format!(
                            "{} : {} lue(s) sur {}{relances}",
                            p.titre, p.nb_lues, p.nb_destinataires
                        )
                    })
                    .collect();
                vue(
                    "Vos publications en ligne :".into(),
                    lignes,
                    "Aucune publication en ligne.",
                )
            }
            "annonces.preparer_relance" => {
                let pubs = self
                    .pub_mes_publications_for_actor(etab, acteur, role)
                    .await?;
                let lignes = pubs
                    .into_iter()
                    .filter(|p| {
                        p.statut == "publiee"
                            && p.auteur_user_id == acteur
                            && p.nb_lues < p.nb_destinataires
                    })
                    .map(|p| {
                        let conseil = if p.nb_relances < 2 {
                            "relance possible depuis le suivi"
                        } else {
                            "deux relances faites : papier, courrier ou appel"
                        };
                        format!(
                            "{} : {} personne(s) n'ont pas lu, {conseil}",
                            p.titre,
                            p.nb_destinataires - p.nb_lues
                        )
                    })
                    .collect();
                vue(
                    "Publications à relancer :".into(),
                    lignes,
                    "Tout le monde a lu vos publications.",
                )
            }
            "annonces.relire" | "bulletins.appreciation_relire" => {
                let eleves = self.ia_eleves_cites(etab, acteur, role, saisie).await?;
                let lignes = relire(saisie, eleves);
                vue(
                    "Points à vérifier avant de publier :".into(),
                    lignes,
                    "Rien de repéré. Relisez tout de même : ce contrôle n'est pas exhaustif.",
                )
            }
            "autorisations.suivi_campagne" => {
                match self.accords_campagne_suivi(etab, acteur, role).await? {
                    None => vue(
                        "Renouvellement des autorisations :".into(),
                        Vec::new(),
                        "Aucune campagne ouverte.",
                    ),
                    Some(s) => {
                        let mut lignes: Vec<String> = s
                            .objets
                            .iter()
                            .map(|o| {
                                format!(
                                    "{} : {} à renouveler, {} renouvelé(s)",
                                    o.libelle, o.a_reprendre, o.renouveles
                                )
                            })
                            .collect();
                        lignes.push(format!("Comptes à relancer aujourd'hui : {}", s.a_relancer));
                        if let Some(d) = s.derniere_relance {
                            lignes.push(format!("Dernière relance : {}", jj(d)));
                        }
                        vue(
                            format!(
                                "Renouvellement : {} choix à reprendre, {} renouvelés.",
                                s.total_a_reprendre, s.total_renouveles
                            ),
                            lignes,
                            "",
                        )
                    }
                }
            }
            "cahier.reports_a_decider" => {
                let a = Acteur {
                    etablissement_id: etab,
                    user_id: acteur,
                    role,
                };
                let l = self.cdt_reports_lister(&a).await?;
                let lignes = l
                    .propositions
                    .into_iter()
                    .filter(|p| p.etat == "proposee")
                    .map(|p| {
                        let vers = p
                            .vers
                            .map(|v| format!(", proposé le {}", jj(v.jour)))
                            .unwrap_or_else(|| ", sans séance proposée".into());
                        format!("{} (prévu le {}){vers}", p.titre, jj(p.origine.jour))
                    })
                    .collect();
                vue(
                    "Reports à décider :".into(),
                    lignes,
                    "Aucun report à décider.",
                )
            }
            "evaluations.remarques" => {
                let l = self
                    .eva_v6_mes_remarques_for_actor(etab, acteur, role)
                    .await?;
                let lignes = l
                    .into_iter()
                    .filter(|r| !r.traitee)
                    .map(|r| {
                        let sens = if r.de_moi { "envoyée" } else { "reçue" };
                        format!("Remarque {sens} le {}", jj(date_paris(r.cree_le)))
                    })
                    .collect();
                vue(
                    "Remarques à traiter :".into(),
                    lignes,
                    "Aucune remarque en attente.",
                )
            }
            "competences.attestations_a_renouveler" => {
                let mut l = self
                    .competences_attestations_a_renouveler_for_actor(etab, acteur, role, None)
                    .await?;
                self.retirer_eleves_caches(etab, acteur, role, &mut l, |x| x.eleve_id)
                    .await?;
                let lignes = l
                    .into_iter()
                    .map(|x| {
                        let etat = if x.expiree {
                            "expirée le"
                        } else {
                            "expire le"
                        };
                        format!(
                            "{} {} : {}, {etat} {}",
                            x.prenom,
                            x.nom,
                            x.type_libelle,
                            jj(x.valable_au)
                        )
                    })
                    .collect();
                vue(
                    "Attestations à renouveler :".into(),
                    lignes,
                    "Aucune attestation à renouveler.",
                )
            }
            "automatisations.etat" => {
                let l = self.automatismes_for_actor(etab, acteur, role).await?;
                let lignes = l
                    .into_iter()
                    .filter(|x| x.actif)
                    .map(|x| {
                        let passage = x
                            .dernier_passage
                            .map(|d| format!("dernier passage le {}", jj(date_paris(d))))
                            .unwrap_or_else(|| "jamais passée".into());
                        format!(
                            "{} : {passage}, {} échec(s) sur 30 jours",
                            x.libelle, x.echecs_30j
                        )
                    })
                    .collect();
                vue(
                    "Automatisations actives :".into(),
                    lignes,
                    "Aucune automatisation active.",
                )
            }
            "automatisations.regles" => {
                let p = self.regles_page(etab, acteur, role).await?;
                let lignes = p
                    .regles
                    .into_iter()
                    .map(|r| {
                        format!(
                            "{} ({}) : {} Sur 30 jours, {} tâche(s) créée(s), dont {} faite(s).",
                            r.titre, r.etat, r.phrase, r.effets_30_jours, r.faites_30_jours
                        )
                    })
                    .collect();
                vue(
                    "Règles de l'établissement :".into(),
                    lignes,
                    "Aucune règle pour le moment.",
                )
            }
            "orientation.a_relancer" => {
                let mut l = self
                    .orientation_tableau_pp_for_actor(etab, acteur, role, true)
                    .await?;
                self.retirer_eleves_caches(etab, acteur, role, &mut l, |x| x.eleve_id)
                    .await?;
                let lignes = l
                    .into_iter()
                    .map(|x| {
                        let manque = if x.sans_solution {
                            "sans solution d'affectation"
                        } else if x.rencontre.is_none() {
                            "aucune rencontre enregistrée"
                        } else {
                            "à relancer"
                        };
                        format!("{} {} : {manque}", x.prenom, x.nom)
                    })
                    .collect();
                vue(
                    "Élèves à relancer :".into(),
                    lignes,
                    "Aucun élève à relancer.",
                )
            }
            "orientation.suivis_ouverts" => {
                let mut l = self
                    .orientation_suivis_for_actor(etab, acteur, role, Some("ouvert".into()))
                    .await?;
                self.retirer_eleves_caches(etab, acteur, role, &mut l, |x| x.eleve_id)
                    .await?;
                let lignes = l
                    .into_iter()
                    .map(|x| {
                        format!(
                            "{} {} : suivi ouvert le {}",
                            x.prenom,
                            x.nom,
                            jj(date_paris(x.ouvert_le))
                        )
                    })
                    .collect();
                vue("Suivis ouverts :".into(), lignes, "Aucun suivi ouvert.")
            }
            "cdi.mes_listes" => {
                let l = self.cdi_listes_for_actor(etab, acteur, role).await?;
                let lignes = l
                    .into_iter()
                    .map(|x| format!("{} : {} titre(s)", x.titre, x.documents.len()))
                    .collect();
                vue(
                    "Vos listes :".into(),
                    lignes,
                    "Aucune liste pour l'instant.",
                )
            }
            "instances.elections" => {
                let l = self
                    .elections_liste_for_actor(etab, acteur, role, None)
                    .await?;
                let lignes = l
                    .into_iter()
                    .filter(|x| x.date_scrutin >= jour)
                    .map(|x| {
                        format!(
                            "{} : listes pour le {}, scrutin le {}",
                            x.libelle,
                            jj(x.liste_le),
                            jj(x.date_scrutin)
                        )
                    })
                    .collect();
                vue(
                    "Élections à venir :".into(),
                    lignes,
                    "Aucune élection à venir.",
                )
            }
            "finances.impayes_tranches" => {
                let t = self.tableau_impayes_for_actor(etab, acteur, role).await?;
                let lignes = t
                    .tranches
                    .into_iter()
                    .map(|x| match (x.nb_foyers, x.total_centimes) {
                        (Some(n), Some(c)) => {
                            format!("{} : {n} foyer(s), {}", x.libelle, euros(c))
                        }
                        _ => format!("{} : masqué (trop peu de foyers)", x.libelle),
                    })
                    .collect();
                vue("Impayés par ancienneté :".into(), lignes, "Aucun impayé.")
            }
            "finances.questions_familles" => {
                let l = self.contestations_for_actor(etab, acteur, role).await?;
                let lignes = l
                    .into_iter()
                    .filter(|c| c.statut == "ouverte")
                    .map(|c| {
                        format!(
                            "Pièce {} {}, question du {}",
                            c.numero,
                            c.ligne,
                            jj(c.cree_le.date_naive())
                        )
                    })
                    .collect();
                vue(
                    "Questions en attente :".into(),
                    lignes,
                    "Aucune question en attente.",
                )
            }
            "finances.brouillons_a_emettre" => {
                let lignes = self
                    .resume_brouillons_for_actor(etab, acteur, role)
                    .await?
                    .into_iter()
                    .map(|(piece, n, total, nuls)| {
                        format!("{piece} : {n}, total {}, dont {nuls} à zéro", euros(total))
                    })
                    .collect();
                vue("Brouillons :".into(), lignes, "Aucun brouillon.")
            }
            "finances.depots_organismes" => {
                let lignes = self
                    .factures_organismes_for_actor(etab, acteur, role)
                    .await?
                    .into_iter()
                    .filter(|f| f.statut.as_deref().is_none_or(|s| s == "rejete"))
                    .map(|f| {
                        format!(
                            "Facture {} : {}, {}",
                            f.numero,
                            euros(f.total_centimes),
                            if f.statut.is_some() {
                                "rejetée"
                            } else {
                                "à déposer"
                            }
                        )
                    })
                    .collect();
                vue("À déposer :".into(), lignes, "Rien à déposer.")
            }
            "finances.prescription" => {
                let l = self
                    .alertes_prescription_for_actor(etab, acteur, role)
                    .await?;
                let lignes = l
                    .into_iter()
                    .map(|x| {
                        format!(
                            "Facture {} : {} restant dû, échéance du {} ({} mois)",
                            x.numero_facture,
                            euros(x.reste_centimes),
                            jj(x.echeance),
                            x.mois_ecoules
                        )
                    })
                    .collect();
                vue(
                    "Factures à traiter :".into(),
                    lignes,
                    "Aucune facture proche de la prescription.",
                )
            }
            "conformite.demandes_droits" => {
                let t = self.droits_tableau(etab, acteur, role, false).await?;
                let lignes = t
                    .lignes
                    .into_iter()
                    .map(|x| {
                        let delai = if x.en_retard {
                            "en retard".to_string()
                        } else {
                            format!("{} jour(s) restant(s)", x.jours_restants)
                        };
                        format!(
                            "Demande {} : échéance le {}, {delai}",
                            x.reference,
                            jj(x.echeance_effective)
                        )
                    })
                    .collect();
                vue(
                    "Demandes ouvertes :".into(),
                    lignes,
                    "Aucune demande ouverte.",
                )
            }
            "conformite.conservation" => {
                let t = self.conservation_tableau(etab, acteur, role, jour).await?;
                let lignes = vec![
                    format!("Gels en cours : {}", t.gels_ouverts),
                    format!("Gels à revoir : {}", t.gels_a_revoir),
                    format!("Catégories non validées : {}", t.categories_non_validees),
                    format!("Échéances dans les 12 mois : {}", t.echeances_12_mois.len()),
                ];
                vue("Conservation :".into(), lignes, "Rien à signaler.")
            }
            "restauration.passages_jour" => {
                let n = self
                    .list_passages_repas_jour_for_actor(etab, role, jour)
                    .await?
                    .len();
                vue(
                    format!("Aujourd'hui {} : {n} passage(s) au self.", jj(jour)),
                    Vec::new(),
                    "",
                )
            }
            "internat.effectif_soir" => {
                let e = self
                    .effectif_repas_a(etab, acteur, role, jour, chrono::Utc::now())
                    .await?;
                vue(
                    format!(
                        "Nuit du {} : {} dîner(s), {} petit(s)-déjeuner(s), {} sans couverture.",
                        jj(e.nuit),
                        e.diner,
                        e.petit_dejeuner,
                        e.non_couverts
                    ),
                    Vec::new(),
                    "",
                )
            }
            "voyages.a_venir" => {
                let a = Acteur {
                    etablissement_id: etab,
                    user_id: acteur,
                    role,
                };
                let f = crate::voyages_repo::FiltreVoyages {
                    q: None,
                    etat: None,
                    mes: false,
                    a_venir: true,
                };
                let l = self.voyages_liste(&a, f).await?;
                let lignes = l
                    .into_iter()
                    .map(|x| {
                        let inscrits = x
                            .nb_inscrits
                            .map(|n| format!(", {n} inscrit(s)"))
                            .unwrap_or_default();
                        format!(
                            "{} : le {}, {}{inscrits}",
                            x.titre,
                            jj(date_paris(x.debut)),
                            x.etat
                        )
                    })
                    .collect();
                vue("Sorties à venir :".into(), lignes, "Aucune sortie à venir.")
            }
            "periscolaire.services" => {
                let i = self
                    .indicateurs_services_for_actor(etab, acteur, role)
                    .await?;
                let lignes = vec![
                    format!("Activités ouvertes : {}", i.activites_ouvertes),
                    format!("Inscrits : {} (en attente : {})", i.inscrits, i.en_attente),
                    format!(
                        "Séances tenues : {}, annulées : {}",
                        i.seances_tenues, i.seances_annulees
                    ),
                    format!("Abonnés au transport : {}", i.abonnes_transport),
                ];
                vue("Périscolaire :".into(), lignes, "Rien à signaler.")
            }
            "materiel.a_traiter" => {
                let a = Acteur {
                    etablissement_id: etab,
                    user_id: acteur,
                    role,
                };
                let t = self.materiel_tableau(&a).await?;
                let lignes = vec![
                    format!("Prêts en retard : {}", t.prets_en_retard),
                    format!(
                        "Interventions ouvertes : {} dont {} urgente(s)",
                        t.interventions_ouvertes, t.interventions_urgentes
                    ),
                    format!("Restitutions à faire : {}", t.restitutions_a_faire),
                ];
                vue("Matériel :".into(), lignes, "Rien à signaler.")
            }
            "materiel.securite" => {
                let a = Acteur {
                    etablissement_id: etab,
                    user_id: acteur,
                    role,
                };
                let t = self.securite_tableau(&a).await?;
                let prochaine = t
                    .commission_prochaine
                    .map(|d| format!("Prochaine commission : {}", jj(d)))
                    .unwrap_or_else(|| "Prochaine commission : non fixée".into());
                let lignes = vec![
                    format!(
                        "Contrôles en retard : {}, proches : {}",
                        t.controles_depasses, t.controles_proches
                    ),
                    format!(
                        "Prescriptions ouvertes : {} dont {} en retard",
                        t.prescriptions_ouvertes, t.prescriptions_en_retard
                    ),
                    prochaine,
                ];
                vue("Sécurité :".into(), lignes, "Rien à signaler.")
            }
            "espaces.place_occupee" => {
                let l = self
                    .espaces_quota(etab, acteur, role, chrono::Utc::now())
                    .await?;
                let lignes = l
                    .into_iter()
                    .map(|q| {
                        let pct = (q.octets_utilises * 100)
                            .checked_div(q.quota_octets)
                            .unwrap_or(0);
                        format!("{} : {pct} % de la place utilisée", q.libelle)
                    })
                    .collect();
                vue("Vos espaces :".into(), lignes, "Aucun espace.")
            }
            "visio.continuite_mes_seances" => {
                let l = self
                    .continuite_mes_seances_a(etab, acteur, role, chrono::Utc::now())
                    .await?;
                let lignes = l
                    .into_iter()
                    .map(|x| {
                        format!(
                            "{} à {} : {} ({})",
                            jj(x.jour),
                            x.heure_debut.format("%H:%M"),
                            x.matiere_libelle,
                            x.classe
                        )
                    })
                    .collect();
                vue(
                    "Séances à proposer à distance :".into(),
                    lignes,
                    "Aucune séance à proposer.",
                )
            }
            "agenda.mon_agenda" => {
                let du = self.aujourdhui_etablissement(etab).await?;
                let sources: Vec<String> =
                    ["evenements", "rendez_vous", "edt", "calendrier", "sorties"]
                        .map(String::from)
                        .to_vec();
                let v = self
                    .agenda_vue(
                        etab,
                        acteur,
                        role,
                        du,
                        du + chrono::Duration::days(6),
                        &sources,
                        None,
                    )
                    .await?;
                let lignes = v
                    .elements
                    .into_iter()
                    .map(|x| match x.heure_debut {
                        Some(h) => format!("{} à {} : {}", jj(x.jour), h.format("%H:%M"), x.titre),
                        None => format!("{} : {}", jj(x.jour), x.titre),
                    })
                    .collect();
                vue("Votre agenda :".into(), lignes, "Rien de prévu.")
            }
            "agenda.ma_soiree" => {
                let a = Acteur {
                    etablissement_id: etab,
                    user_id: acteur,
                    role,
                };
                let lignes = self
                    .agenda_campagne_planning(&a, None)
                    .await?
                    .into_iter()
                    .map(|x| {
                        let local = x.debut
                            + chrono::Duration::hours(
                                domain_eleve::horloge::decalage_paris_heures(x.debut),
                            );
                        format!(
                            "{} : {}{}",
                            local.format("%d/%m %H:%M"),
                            x.eleve_nom.unwrap_or_default(),
                            x.salle.map(|s| format!(" ({s})")).unwrap_or_default()
                        )
                    })
                    .collect();
                vue(
                    "Vos rendez-vous à venir :".into(),
                    lignes,
                    "Aucun rendez-vous à venir.",
                )
            }
            "visio.continuite_suivi" => {
                let maintenant = chrono::Utc::now();
                let mut lignes = Vec::new();
                for a in self
                    .continuite_activations_a(etab, role, maintenant)
                    .await?
                {
                    for l in self
                        .continuite_tableau_a(etab, acteur, role, a.id, maintenant)
                        .await?
                    {
                        lignes.push(format!(
                            "{} : {} non joints sur {} (depuis le {})",
                            l.classe,
                            l.non_joints,
                            l.effectif,
                            jj(a.debut)
                        ));
                    }
                }
                vue(
                    "Continuité pédagogique, cette semaine :".into(),
                    lignes,
                    "Aucune continuité en cours.",
                )
            }
            "pilotage.enquetes" => {
                let l = self.pilotage_campagnes(etab, acteur, role).await?;
                let lignes = l
                    .into_iter()
                    .filter(|x| x.transmise_le.is_none())
                    .map(|x| {
                        format!(
                            "{} : à rendre le {}, {}",
                            x.libelle,
                            jj(x.echeance),
                            x.etat.replace('_', " ")
                        )
                    })
                    .collect();
                vue("Enquêtes :".into(), lignes, "Aucune enquête à rendre.")
            }
            "stages.visites_a_faire" => {
                let a = Acteur {
                    etablissement_id: etab,
                    user_id: acteur,
                    role,
                };
                let mut l = self.visites_a_faire_for_actor(&a).await?;
                self.retirer_stages_caches(&a, &mut l, |x| x.stage_id)
                    .await?;
                let lignes = l
                    .into_iter()
                    .map(|x| {
                        let quand = match (x.prevue_le, x.en_retard) {
                            (Some(d), true) => format!("prévue le {}, en retard", jj(d)),
                            (Some(d), false) => format!("prévue le {}", jj(d)),
                            (None, _) => "à prévoir".into(),
                        };
                        format!("{} chez {} : {quand}", x.eleve, x.organisme)
                    })
                    .collect();
                vue("Visites à faire :".into(), lignes, "Aucune visite à faire.")
            }
            "stages.eleves_introuvables" => {
                let a = Acteur {
                    etablissement_id: etab,
                    user_id: acteur,
                    role,
                };
                let mut l = self.alertes_introuvables_for_actor(&a).await?;
                self.retirer_stages_caches(&a, &mut l, |x| x.stage_id)
                    .await?;
                let lignes = l
                    .into_iter()
                    .map(|x| format!("{} chez {} : le {}", x.eleve, x.organisme, jj(x.jour)))
                    .collect();
                vue(
                    "Signalements :".into(),
                    lignes,
                    "Aucun signalement en cours.",
                )
            }
            _ => return Err(EntDbError::Forbidden),
        })
    }
}

/// Les noms complets que le texte cite, dans l'ordre prénom nom ou nom prénom, sans égard aux accents ni à la casse. Un élève une fois.
fn cites(texte: &str, noms: Vec<(Uuid, String)>) -> Vec<(Uuid, String)> {
    let texte = format!(" {} ", mots(texte).join(" "));
    let mut vus = HashSet::new();
    let mut cites: Vec<(Uuid, String)> = noms
        .into_iter()
        .filter(|(id, n)| {
            let mut m = mots(n);
            // Prénoms et noms composés : toutes les coupures entre prénom et nom sont essayées.
            let cite = m.len() >= 2
                && (0..m.len()).any(|_| {
                    m.rotate_left(1);
                    texte.contains(&format!(" {} ", m.join(" ")))
                });
            cite && vus.insert(*id)
        })
        .collect();
    cites.sort_by(|a, b| a.1.cmp(&b.1));
    cites
}

/// Contrôle sans modèle d'un texte avant publication : élèves cités, identifiants, coordonnées, montants, santé.
fn relire(texte: &str, eleves: Vec<String>) -> Vec<String> {
    let bas = format!(" {} ", mots(texte).join(" "));
    let mut lignes: Vec<String> = eleves
        .into_iter()
        .map(|n| format!("Nom d'élève cité : {n}"))
        .collect();
    let (_, identifiants) = ent_ia::identifiants::masquer(texte);
    if !identifiants.is_empty() {
        lignes.push(format!("{} identifiant(s) ou coordonnée(s) personnelle(s) (adresse électronique, téléphone, IBAN, INE…)", identifiants.len()));
    }
    if texte.contains('€') || bas.contains(" euros ") {
        lignes.push("Un montant figure dans le texte.".into());
    }
    if ent_ia::parle_de_sante(texte) {
        lignes.push("Le texte semble parler de santé.".into());
    }
    lignes
}

fn mots(t: &str) -> Vec<String> {
    ent_ia::pseudonymisation::normaliser(&ent_ia::envoi::nfc(t))
        .split(|c: char| !c.is_alphanumeric())
        .filter(|m| !m.is_empty())
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    #[test]
    fn la_relecture_repere_noms_montants_et_coordonnees() {
        let texte = "Merci à DURAND Lea et à parent@exemple.fr : 12 € à régler.";
        let (lea, hugo) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let c = super::cites(
            texte,
            vec![(lea, "Léa Durand".into()), (hugo, "Hugo Martin".into())],
        );
        assert_eq!(c, [(lea, "Léa Durand".to_string())]);
        let l = super::relire(texte, c.into_iter().map(|x| x.1).collect());
        assert!(l.iter().any(|x| x.contains("Léa Durand")), "{l:?}");
        assert!(l.iter().any(|x| x.contains("coordonnée")), "{l:?}");
        assert!(l.iter().any(|x| x.contains("montant")), "{l:?}");
    }

    #[test]
    fn les_noms_composes_se_reperent_dans_les_deux_sens() {
        let id = Uuid::from_u128(1);
        let nom = || {
            vec![
                (id, "Jean-Paul Martin".to_string()),
                (id, "Paul Martin".to_string()),
            ]
        };
        for t in [
            "Bravo à Jean-Paul Martin.",
            "Bravo à MARTIN Jean Paul.",
            "Bravo à Martin Jean-Paul",
        ] {
            assert_eq!(super::cites(t, nom()).len(), 1, "{t}");
        }
        assert!(super::cites("Bravo à Jean Dupont.", nom()).is_empty());
        // Accent décomposé, comme dans un texte collé depuis un PDF.
        assert_eq!(
            super::cites("Le\u{301}a Durand", vec![(id, "Léa Durand".into())]).len(),
            1
        );
    }

    #[test]
    fn un_texte_neutre_ne_leve_rien() {
        assert!(super::relire("La réunion aura lieu jeudi au réfectoire.", Vec::new()).is_empty());
    }

    #[test]
    fn une_vue_longue_annonce_le_reste() {
        let v = super::vue("T".into(), (0..45).map(|i| i.to_string()).collect(), "");
        assert_eq!(v.lignes, 45);
        assert!(v.texte.contains("et 5 autre(s)"), "{}", v.texte);
    }

    #[test]
    fn chaque_lecture_declaree_a_son_code() {
        // Une lecture déclarée sans branche dans `ia_metier_vue` répondrait « interdit » : ce test garde la liste.
        let source = include_str!("ia_metiers.rs");
        for m in ent_ia::METIERS.iter().filter(|m| m.consigne.is_none()) {
            assert!(source.contains(&format!("\"{}\"", m.code)), "{}", m.code);
        }
    }

    #[test]
    fn une_journee_d_absence_ne_deborde_pas_sur_la_veille() {
        use super::{jours_absence, DateTime, NaiveDate, Utc};
        let u = |t: &str| t.parse::<DateTime<Utc>>().unwrap();
        let j = |m, d| NaiveDate::from_ymd_opt(2027, m, d).unwrap();
        // Journées entières à Paris, en hiver puis en été ; puis une matinée.
        for (debut, fin, attendu) in [
            (
                "2027-01-04T23:00:00Z",
                "2027-01-05T23:00:00Z",
                (j(1, 5), j(1, 5)),
            ),
            (
                "2027-06-06T22:00:00Z",
                "2027-06-08T22:00:00Z",
                (j(6, 7), j(6, 8)),
            ),
            (
                "2027-01-05T07:00:00Z",
                "2027-01-05T11:00:00Z",
                (j(1, 5), j(1, 5)),
            ),
        ] {
            assert_eq!(jours_absence(u(debut), u(fin)), attendu, "{debut}");
        }
    }
}
