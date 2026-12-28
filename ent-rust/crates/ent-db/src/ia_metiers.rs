//! L'IA des métiers (déclarés dans `ent_ia::metiers`) : les choix proposés et les **lectures** de chaque domaine. Chaque lecture appelle le
//! service de l'écran du domaine avec l'identité de la personne : l'assistant ne voit jamais plus qu'elle. Les vues sont des textes courts,
//! sans identifiant interne, sans motif d'absence ni donnée de santé.

use crate::documents_pieces::{EtatManque, SujetPiece};
use crate::internat_nuit::{db, refus};
use crate::msg_m3::Traitement;
use crate::ref_commun::Acteur;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{Datelike, NaiveDate};
use ent_auth::Action;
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

fn jj(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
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

    /// Parmi `fils`, ceux dont le sujet ne sort pas de la boîte : fil ou boîte classés C3 (infirmerie, assistante sociale…).
    async fn ia_fils_sensibles(
        &self,
        etab: Uuid,
        boite: Uuid,
        fils: &[Uuid],
    ) -> Result<HashSet<Uuid>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT f.id FROM ent_msg_fil f
              WHERE f.etablissement_id = $1 AND f.id = ANY($3)
                AND (f.sensibilite = 'C3' OR EXISTS (SELECT 1 FROM ent_msg_boite b
                                                      WHERE b.etablissement_id = $1 AND b.id = $2 AND b.sensibilite = 'C3'))",
        )
        .bind(etab)
        .bind(boite)
        .bind(fils)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(ids.into_iter().collect())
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
                            l.survenu_le.date_naive().format("%d/%m"),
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
            "annonces.relire" => {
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
}
