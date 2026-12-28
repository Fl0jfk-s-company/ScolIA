//! L'IA des métiers (déclarés dans `ent_ia::metiers`) : les choix proposés et les **lectures** de chaque domaine. Chaque lecture appelle le
//! service de l'écran du domaine avec l'identité de la personne : l'assistant ne voit jamais plus qu'elle. Les vues sont des textes courts,
//! sans identifiant interne, sans motif d'absence ni donnée de santé.

use crate::documents_pieces::{EtatManque, SujetPiece};
use crate::internat_nuit::db;
use crate::ref_commun::Acteur;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{Datelike, NaiveDate};
use ent_auth::Action;
use ent_ia::{CibleMetier, Metier};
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
}

/// Lignes détaillées au plus dans une vue ; le reste est compté, jamais passé sous silence.
const MAX_LIGNES: usize = 40;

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
            CibleMetier::Boite => Ok(self
                .boites_du_personnel_for_actor(etab, acteur, role)
                .await?
                .into_iter()
                .filter(|b| b.actif)
                .map(|b| ChoixMetier {
                    id: b.id,
                    libelle: b.libelle,
                })
                .collect()),
            CibleMetier::Eleve => {
                let droit = ent_ia::capacite(m.code)
                    .and_then(|c| c.droits.iter().copied().find(|d| *d != Action::IaUtiliser))
                    .ok_or(EntDbError::Forbidden)?;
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
                let lignes: Vec<(Uuid, String)> = sqlx::query_as(
                    "SELECT id, btrim(nom || ' ' || prenom) || CASE WHEN btrim(classe) = '' THEN '' ELSE ' (' || classe || ')' END
                       FROM ent_eleve
                      WHERE etablissement_id = $1 AND fusionne_dans IS NULL AND COALESCE(statut, 'scolarise') NOT IN ('sorti', 'archive')
                        AND ($2::uuid[] IS NULL OR id = ANY($2))
                        AND (ent_unaccent(lower(nom || ' ' || prenom)) LIKE ent_unaccent(lower($3))
                             OR ent_unaccent(lower(prenom || ' ' || nom)) LIKE ent_unaccent(lower($3)))
                      ORDER BY nom, prenom LIMIT 20",
                )
                .bind(etab)
                .bind(portee)
                .bind(motif)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
                tx.commit().await.map_err(db)?;
                Ok(lignes
                    .into_iter()
                    .map(|(id, libelle)| ChoixMetier { id, libelle })
                    .collect())
            }
        }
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
        if let (CibleMetier::Eleve, Some(eleve)) = (m.cible, cible) {
            if self.ia_eleve_hors_ia(etab, eleve).await? {
                return Ok(vue(
                    "Assistant :".into(),
                    Vec::new(),
                    "Cet élève est marqué « hors IA » : ouvrez l'écran du module.",
                ));
            }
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
                let situations = self
                    .situations_du_jour_for_actor(etab, acteur, role, jour)
                    .await?;
                let retards = self
                    .retards_du_jour_for_actor(etab, acteur, role, Some(jour))
                    .await?;
                let actives = situations.iter().filter(|s| s.etat != "annulee").count();
                let lignes = retards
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
                    .collect::<Vec<_>>();
                let n = lignes.len();
                vue(
                    format!("Aujourd'hui {} : {actives} absence(s) déclarée(s) ou signalée(s), {n} retard(s).", jj(jour)),
                    lignes,
                    "Aucun retard enregistré.",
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
                let file = self
                    .file_boite_for_actor(etab, acteur, role, cible()?, None, 200)
                    .await?;
                let lignes = file
                    .into_iter()
                    .filter(|l| l.statut != "traite" && l.statut != "transfere")
                    .map(|l| {
                        let urgent = if l.urgence { "URGENT, " } else { "" };
                        let echeance = l
                            .echeance
                            .map(|d| format!(", réponse attendue le {}", jj(d)))
                            .unwrap_or_default();
                        format!(
                            "{urgent}{} : {}{echeance}",
                            l.sujet,
                            l.statut.replace('_', " ")
                        )
                    })
                    .collect::<Vec<_>>();
                let n = lignes.len();
                vue(
                    format!("{n} fil(s) à traiter :"),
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
                    .filter(|p| p.statut == "publiee")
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
                let (personnes, _) = self.ia_noms_a_masquer(etab).await?;
                let lignes = relire(saisie, personnes.iter().map(|p| p.nom.as_str()));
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

/// Contrôle sans modèle d'un texte avant publication : noms d'élèves, identifiants, numéros de téléphone, montants.
pub(crate) fn relire<'a>(texte: &str, noms: impl Iterator<Item = &'a str>) -> Vec<String> {
    let bas = format!(" {} ", mots(texte).join(" "));
    let mut lignes = Vec::new();
    let mut cites: Vec<&str> = noms
        .filter(|n| {
            let m = mots(n);
            m.len() >= 2 && {
                let endroit = format!(" {} ", m.join(" "));
                let mut envers = m.clone();
                envers.rotate_left(1);
                bas.contains(&endroit) || bas.contains(&format!(" {} ", envers.join(" ")))
            }
        })
        .collect();
    cites.sort_unstable();
    cites.dedup();
    lignes.extend(cites.into_iter().map(|n| format!("Nom d'élève cité : {n}")));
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
    t.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|m| !m.is_empty())
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn la_relecture_repere_noms_montants_et_coordonnees() {
        let l = super::relire(
            "Merci à Durand Léa et à parent@exemple.fr : 12 € à régler.",
            ["Léa Durand", "Hugo Martin"].into_iter(),
        );
        assert!(l.iter().any(|x| x.contains("Léa Durand")), "{l:?}");
        assert!(!l.iter().any(|x| x.contains("Hugo")), "{l:?}");
        assert!(l.iter().any(|x| x.contains("coordonnée")), "{l:?}");
        assert!(l.iter().any(|x| x.contains("montant")), "{l:?}");
    }

    #[test]
    fn un_texte_neutre_ne_leve_rien() {
        assert!(super::relire(
            "La réunion aura lieu jeudi au réfectoire.",
            ["Léa Durand"].into_iter()
        )
        .is_empty());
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
