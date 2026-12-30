//! Socle 10, lot X16 : import d'un fichier d'aSc Timetables ou de FET **en proposition**, et export
//! de la structure vers ces logiciels.
//!
//! La lecture des formats est dans `ent_echanges::edt_logiciels` (logique pure). Ici : on rapproche
//! les noms du fichier des objets ScolIA (rien n'est créé), on dit ce qui est écarté, et on confie
//! les lignes retenues à l'import existant (contrôles d'appartenance, de classe, de conflit, journal).
//! Aucun créneau en place n'est modifié ni supprimé.

use std::collections::{BTreeMap, HashMap};

use chrono::NaiveTime;
use domain_eleve::{
    grille_edt_defaut, lignes_nouvelles, EdtImportLigne, EdtImportParseError, EdtSemaineAb,
};
use ent_echanges::edt_logiciels::{
    ecrire_asc, ecrire_fet, lire_asc, lire_fet, lire_fet_csv, ProfExterne, ProjetEdt, SalleExterne,
    Semaine,
};
use ent_echanges::siecle::decoder_xml;
use ent_types::edt::{CorrespondancesEdtDto, ExportEdtDto, PropositionEdtDto};
use uuid::Uuid;

use crate::tenant_tx::TenantTx;
use crate::{EntDbError, PgEnt};

fn refus(message: impl Into<String>) -> EntDbError {
    EdtImportParseError::Fichier(message.into()).into()
}

/// Nom de personne comparable : minuscules, mots triés (« MARTIN Alice » = « Alice Martin »).
fn cle_nom(nom: &str) -> String {
    let mut mots: Vec<String> = nom.split_whitespace().map(str::to_lowercase).collect();
    mots.sort();
    mots.join(" ")
}

/// Un champ du tableau intermédiaire ne porte ni séparateur ni retour à la ligne.
fn champ(s: &str) -> String {
    s.replace([';', '\r', '\n'], " ").trim().to_string()
}

fn correspondre<'a>(table: &'a BTreeMap<String, String>, nom: &'a str) -> &'a str {
    table
        .get(nom)
        .map(|v| v.trim())
        .filter(|v| !v.is_empty())
        .unwrap_or(nom)
}

fn noter(liste: &mut Vec<String>, message: String) {
    if !liste.contains(&message) {
        liste.push(message);
    }
}

fn decrire(l: &EdtImportLigne) -> String {
    const JOURS: [&str; 7] = [
        "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche",
    ];
    let jour = usize::try_from(l.jour_semaine - 1)
        .ok()
        .and_then(|i| JOURS.get(i))
        .copied()
        .unwrap_or("jour inconnu");
    let salle = l
        .salle
        .as_deref()
        .map(|s| format!(", salle {s}"))
        .unwrap_or_default();
    let semaine = match l.semaine_ab {
        EdtSemaineAb::Toutes => "",
        EdtSemaineAb::A => ", semaine A",
        EdtSemaineAb::B => ", semaine B",
    };
    format!(
        "{} {}, {jour} {}-{}{salle}{semaine}",
        l.classe,
        l.matiere_libelle,
        l.heure_debut.format("%H:%M"),
        l.heure_fin.format("%H:%M")
    )
}

impl PgEnt {
    async fn classes_courantes_edt(
        &self,
        etablissement_id: Uuid,
    ) -> Result<Vec<String>, EntDbError> {
        Ok(sqlx::query_scalar(
            "SELECT c.code FROM ent_classe c
               JOIN ent_annee_scolaire a ON a.id = c.annee_id AND a.etablissement_id = c.etablissement_id
              WHERE c.etablissement_id = $1 AND a.courante AND c.archivee_le IS NULL
              ORDER BY c.code",
        )
        .bind(etablissement_id)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etablissement_id).await?)
        .await?)
    }

    /// Proposition (`dry_run`) ou application des créneaux d'un fichier aSc (`asc`), FET (`fet`)
    /// ou FET CSV (`fet_csv`). Mêmes droits que l'import de tableau.
    pub async fn importer_edt_logiciel_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        actor_user_id: Uuid,
        format: &str,
        octets: &[u8],
        correspondances: &CorrespondancesEdtDto,
        dry_run: bool,
    ) -> Result<PropositionEdtDto, EntDbError> {
        if !Self::role_can_manage_edt(role) {
            return Err(EntDbError::Forbidden);
        }
        let texte = if format == "fet_csv" {
            String::from_utf8(octets.to_vec())
                .map_err(|_| refus("le fichier CSV n'est pas en UTF-8"))?
        } else {
            decoder_xml(octets).map_err(|e| refus(e.to_string()))?
        };
        let projet = match format {
            "asc" => lire_asc(&texte),
            "fet" => lire_fet(&texte),
            "fet_csv" => lire_fet_csv(&texte),
            _ => return Err(refus("format inconnu (asc, fet ou fet_csv)")),
        }
        .map_err(|e| refus(e.to_string()))?;

        let classes = self.classes_courantes_edt(etablissement_id).await?;
        let membres: Vec<(Uuid, String, Option<String>)> = sqlx::query_as(
            "SELECT u.id, u.email, u.display_name FROM ent_membership m
               JOIN ent_user u ON u.id = m.user_id
              WHERE m.etablissement_id = $1 AND m.role NOT IN ('eleve', 'parent')",
        )
        .bind(etablissement_id)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etablissement_id).await?)
        .await?;
        let par_courriel: HashMap<String, Uuid> = membres
            .iter()
            .map(|(id, courriel, _)| (courriel.to_lowercase(), *id))
            .collect();
        let mut par_nom: HashMap<String, Vec<&str>> = HashMap::new();
        for (_, courriel, nom) in &membres {
            if let Some(nom) = nom.as_deref().filter(|n| !n.trim().is_empty()) {
                par_nom.entry(cle_nom(nom)).or_default().push(courriel);
            }
        }
        let courriels_fichier: HashMap<&str, &str> = projet
            .profs
            .iter()
            .map(|p| (p.nom.as_str(), p.courriel.as_str()))
            .collect();

        let mut ecartees = projet.ignores.clone();
        // (ligne, courriel du professeur)
        let mut retenues: Vec<(EdtImportLigne, String)> = Vec::new();
        for s in &projet.seances {
            let matiere = champ(correspondre(&correspondances.matieres, &s.matiere));
            let publics = s.classes.join(", ");
            let quoi = format!("{} ({publics})", s.matiere);
            let [classe] = s.classes.as_slice() else {
                noter(
                    &mut ecartees,
                    format!("{quoi} : il faut exactement une classe"),
                );
                continue;
            };
            if let Some(g) = &s.sous_groupe {
                noter(
                    &mut ecartees,
                    format!("{quoi} : cours en groupe « {g} », à saisir à la main"),
                );
                continue;
            }
            let [prof] = s.profs.as_slice() else {
                noter(
                    &mut ecartees,
                    format!("{quoi} : il faut exactement un professeur"),
                );
                continue;
            };
            if matiere.is_empty() {
                noter(&mut ecartees, format!("cours sans matière ({publics})"));
                continue;
            }
            let voulue = champ(correspondre(&correspondances.classes, classe));
            let classe = if classes.is_empty() {
                voulue
            } else {
                match classes.iter().find(|c| c.eq_ignore_ascii_case(&voulue)) {
                    Some(c) => c.clone(),
                    None => {
                        noter(
                            &mut ecartees,
                            format!("classe « {voulue} » inconnue cette année"),
                        );
                        continue;
                    }
                }
            };
            let choisi = correspondances
                .professeurs
                .get(prof)
                .map(|v| v.trim().to_lowercase())
                .filter(|v| !v.is_empty());
            let trouve: Option<String> = match choisi {
                Some(c) => par_courriel.contains_key(&c).then_some(c),
                None => courriels_fichier
                    .get(prof.as_str())
                    .map(|c| c.to_lowercase())
                    .filter(|c| par_courriel.contains_key(c))
                    .or_else(|| match par_nom.get(&cle_nom(prof)).map(Vec::as_slice) {
                        Some([seul]) => Some(seul.to_lowercase()),
                        _ => None,
                    }),
            };
            let Some(courriel) = trouve else {
                noter(
                    &mut ecartees,
                    format!("professeur « {prof} » sans compte reconnu"),
                );
                continue;
            };
            let Some(prof_user_id) = par_courriel.get(&courriel).copied() else {
                continue;
            };
            let salle = s
                .salle
                .as_deref()
                .map(|r| champ(correspondre(&correspondances.salles, r)))
                .filter(|r| !r.is_empty());
            retenues.push((
                EdtImportLigne {
                    index: retenues.len(),
                    classe,
                    matiere_libelle: matiere,
                    prof_user_id,
                    jour_semaine: i16::from(s.jour),
                    heure_debut: s.debut,
                    heure_fin: s.fin,
                    salle,
                    semaine_ab: match s.semaine {
                        Semaine::Toutes => EdtSemaineAb::Toutes,
                        Semaine::A => EdtSemaineAb::A,
                        Semaine::B => EdtSemaineAb::B,
                    },
                },
                courriel,
            ));
        }

        let en_place: Vec<EdtImportLigne> = self
            .edt
            .list_all(etablissement_id)
            .await?
            .into_iter()
            .enumerate()
            .map(|(index, c)| EdtImportLigne {
                index,
                classe: c.classe,
                matiere_libelle: c.matiere_libelle,
                prof_user_id: c.prof_user_id,
                jour_semaine: c.jour_semaine,
                heure_debut: c.heure_debut,
                heure_fin: c.heure_fin,
                salle: c.salle,
                semaine_ab: c.semaine_ab,
            })
            .collect();
        let lignes: Vec<EdtImportLigne> = retenues.iter().map(|(l, _)| l.clone()).collect();
        let (nouvelles, _) = lignes_nouvelles(lignes.clone(), &en_place);
        let concernes: Vec<EdtImportLigne> = en_place
            .into_iter()
            .filter(|c| lignes.iter().any(|l| l.classe == c.classe))
            .collect();
        let (absents, _) = lignes_nouvelles(concernes, &lignes);

        let mut proposition = PropositionEdtDto {
            dry_run,
            lues: projet.seances.len(),
            nouveaux: nouvelles.iter().map(decrire).collect(),
            ecartees,
            absents_du_fichier: absents.iter().map(decrire).collect(),
            ..Default::default()
        };
        if retenues.is_empty() {
            return Ok(proposition);
        }
        let mut csv = String::from("classe;matiere;enseignant;jour;debut;fin;salle;semaine\n");
        for (l, courriel) in &retenues {
            let semaine = match l.semaine_ab {
                EdtSemaineAb::Toutes => "",
                EdtSemaineAb::A => "A",
                EdtSemaineAb::B => "B",
            };
            csv.push_str(&format!(
                "{};{};{};{};{};{};{};{semaine}\n",
                l.classe,
                l.matiere_libelle,
                courriel,
                l.jour_semaine,
                l.heure_debut.format("%H:%M"),
                l.heure_fin.format("%H:%M"),
                l.salle.as_deref().unwrap_or(""),
            ));
        }
        let rapport = self
            .importer_edt_csv_format_for_actor(
                etablissement_id,
                role,
                actor_user_id,
                &csv,
                dry_run,
                "pronote",
            )
            .await?;
        proposition.deja_presents = rapport.deja_presents;
        proposition.conflits = rapport.messages;
        if !dry_run {
            proposition.ajoutes = rapport.ok_count;
        }
        Ok(proposition)
    }

    /// Structure (classes, professeurs, matières, salles, horaires) au format `asc` ou `fet`.
    /// Données du personnel : réservé à la gestion de l'emploi du temps ; aucun élève.
    pub async fn exporter_edt_structure_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        format: &str,
    ) -> Result<ExportEdtDto, EntDbError> {
        if !Self::role_can_manage_edt(role) {
            return Err(EntDbError::Forbidden);
        }
        let classes = self.classes_courantes_edt(etablissement_id).await?;
        let mut tx = TenantTx::begin(self.pool(), etablissement_id).await?;
        let matieres: Vec<String> = sqlx::query_scalar(
            "SELECT libelle FROM ent_matiere WHERE etablissement_id = $1 AND archivee_le IS NULL ORDER BY libelle",
        )
        .bind(etablissement_id)
        .fetch_all(&mut *tx)
        .await?;
        let salles: Vec<(String, Option<i32>)> = sqlx::query_as(
            "SELECT code, capacite FROM ent_salle
              WHERE etablissement_id = $1 AND actif ORDER BY code",
        )
        .bind(etablissement_id)
        .fetch_all(&mut *tx)
        .await?;
        let profs: Vec<(String, String)> = sqlx::query_as(
            "SELECT COALESCE(NULLIF(btrim(u.display_name), ''), u.email), u.email
               FROM ent_membership m JOIN ent_user u ON u.id = m.user_id
              WHERE m.etablissement_id = $1 AND m.role = 'prof'
              ORDER BY 1, 2",
        )
        .bind(etablissement_id)
        .fetch_all(&mut *tx)
        .await?;
        drop(tx);

        // Horaires : les plages déjà utilisées qui ne se chevauchent pas, sinon la grille par défaut.
        let mut plages: Vec<(NaiveTime, NaiveTime)> = self
            .edt
            .list_all(etablissement_id)
            .await?
            .iter()
            .map(|c| (c.heure_debut, c.heure_fin))
            .collect();
        if plages.is_empty() {
            plages = grille_edt_defaut()
                .iter()
                .map(|s| (s.heure_debut, s.heure_fin))
                .collect();
        }
        // La plus courte d'abord à début égal : un bloc de deux heures n'est pas une période.
        plages.sort();
        plages.dedup();
        let mut horaires: Vec<(NaiveTime, NaiveTime)> = Vec::new();
        for p in plages {
            if horaires.last().is_none_or(|h| p.0 >= h.1) {
                horaires.push(p);
            }
        }

        let mut noms_vus: HashMap<String, usize> = HashMap::new();
        let projet = ProjetEdt {
            classes,
            matieres,
            salles: salles
                .into_iter()
                .map(|(nom, capacite)| SalleExterne {
                    nom,
                    capacite: capacite.and_then(|c| u32::try_from(c).ok()),
                })
                .collect(),
            // FET désigne un professeur par son nom : les homonymes sont numérotés.
            profs: profs
                .into_iter()
                .map(|(nom, courriel)| {
                    let n = noms_vus.entry(nom.clone()).or_insert(0);
                    *n += 1;
                    let nom = if *n > 1 { format!("{nom} ({n})") } else { nom };
                    ProfExterne { nom, courriel }
                })
                .collect(),
            ..Default::default()
        };
        let (nom_fichier, contenu) = match format {
            "asc" => ("scolia-structure-asc.xml", ecrire_asc(&projet, &horaires)),
            "fet" => ("scolia-structure.fet", ecrire_fet(&projet, &horaires)),
            _ => return Err(refus("format d'export inconnu (asc ou fet)")),
        };
        Ok(ExportEdtDto {
            nom_fichier: nom_fichier.to_string(),
            contenu,
        })
    }
}
