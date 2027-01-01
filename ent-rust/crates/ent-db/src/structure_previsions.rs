//! STR-99 (combinaisons de choix et barrettes) et STR-98 (scénarios de structure prévisionnelle).
//! Les deux sont des lectures et des simulations : rien n'est modifié dans la structure réelle.
//! Le besoin en heures d'un scénario se calcule comme celui de la maquette (STR-45).

use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::NaiveDate;
use ent_auth::Action;
use ent_pdf::{
    rendre_document, Align, Bloc, Colonne, Contenu, Gabarit, Habillage, Ligne, Meta, Tableau,
};
use ent_types::structure_previsions::{
    CombinaisonDto, CombinaisonsDemandeDto, CombinaisonsDto, ContenuScenarioDto, NiveauScenarioDto,
    OffreChoixDto, OffreScenarioDto, ScenarioDto, ScenarioSaisieDto, ScenariosDto,
};
use serde_json::json;
use uuid::Uuid;

use crate::maquette::LigneMaquette;
use crate::ref_commun::{db, introuvable, Acteur};
use crate::seances_instances::AjouterPoint;
use crate::service::{EntDbError, PgEnt};
use crate::structure_etab::{journaliser, publier, requis};
use crate::tenant_tx::TenantTx;

/// Barrette de la simulation : un identifiant qu'aucune vraie barrette ne porte.
const SIMULEE: Uuid = Uuid::nil();

/// Peut-on suivre un cours de chaque offre sans que deux tombent dans la même barrette ?
/// `choix[i]` : les places possibles de la i-ième offre (`None` : cours hors barrette). Une offre
/// sans cours n'impose rien.
fn compatible(choix: &[&Vec<Option<Uuid>>], prises: &mut HashSet<Uuid>) -> bool {
    let Some((premiere, reste)) = choix.split_first() else {
        return true;
    };
    if premiere.is_empty() {
        return compatible(reste, prises);
    }
    for place in premiere.iter() {
        match place {
            None => {
                if compatible(reste, prises) {
                    return true;
                }
            }
            Some(b) => {
                if prises.insert(*b) {
                    let ok = compatible(reste, prises);
                    prises.remove(b);
                    if ok {
                        return true;
                    }
                }
            }
        }
    }
    false
}

/// Besoin hebdomadaire d'un scénario à partir des lignes de la maquette actuelle.
fn besoin_scenario(
    maquette: &[LigneMaquette],
    en_classe: &HashSet<Uuid>,
    classes: &BTreeMap<Uuid, u16>,
    c: &ContenuScenarioDto,
) -> f64 {
    let nombre = |n: &Uuid| i64::from(*c.classes.get(n).or_else(|| classes.get(n)).unwrap_or(&0));
    maquette
        .iter()
        .map(|l| {
            let structures = match (c.structures.get(&l.offre_id), l.niveau_id) {
                // Un nombre imposé vaut pour l'offre : compté une seule fois quand elle a une ligne
                // par niveau.
                (Some(n), _) => {
                    let premiere = maquette.iter().find(|x| x.offre_id == l.offre_id);
                    if premiere.is_some_and(|x| x.id == l.id) {
                        i64::from(*n)
                    } else {
                        0
                    }
                }
                (None, Some(niveau)) if en_classe.contains(&l.offre_id) => nombre(&niveau),
                // Ligne « tous les niveaux » : les niveaux qui ont leur ligne n'y sont pas recomptés.
                (None, None) if en_classe.contains(&l.offre_id) => classes
                    .keys()
                    .chain(c.classes.keys().filter(|n| !classes.contains_key(n)))
                    .filter(|n| {
                        !maquette
                            .iter()
                            .any(|x| x.offre_id == l.offre_id && x.niveau_id == Some(**n))
                    })
                    .map(nombre)
                    .sum(),
                _ => l.structures,
            };
            let dedoublement = c
                .dedoublements
                .get(&l.offre_id)
                .copied()
                .unwrap_or(l.heures_dedoublement);
            (l.heures_eleve + dedoublement) * structures as f64
        })
        .sum()
}

fn contenu_valide(c: &ContenuScenarioDto) -> Result<String, EntDbError> {
    if c.classes.len() > 100
        || c.structures.len() > 500
        || c.dedoublements.len() > 500
        || c.classes.values().any(|n| *n > 100)
        || c.structures.values().any(|n| *n > 200)
        || c.dedoublements
            .values()
            .any(|h| !h.is_finite() || *h < 0.0 || *h > 40.0)
    {
        return Err(EntDbError::SaisieInvalide("scénario hors des limites"));
    }
    serde_json::to_string(c).map_err(|_| EntDbError::SaisieInvalide("scénario illisible"))
}

impl PgEnt {
    pub async fn structure_combinaisons(
        &self,
        a: &Acteur<'_>,
        d: &CombinaisonsDemandeDto,
    ) -> Result<CombinaisonsDto, EntDbError> {
        self.exiger_referentiel(a, Action::ReferentielGerer).await?;
        if d.simulee.len() > 20 {
            return Err(EntDbError::SaisieInvalide(
                "barrette simulée : 20 enseignements au plus",
            ));
        }
        let e = a.etablissement_id;
        let mut t = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let offres: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT id, libelle, modalite FROM ent_offre_enseignement
              WHERE etablissement_id = $1 AND annee_id = $2 AND modalite <> 'commun' ORDER BY ordre, libelle",
        )
        .bind(e)
        .bind(d.annee_id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let choix: Vec<(Uuid, String, String, Uuid)> = sqlx::query_as(
            "SELECT DISTINCT v.eleve_id, el.nom, el.prenom, v.offre_id FROM ent_eleve_enseignement v
               JOIN ent_eleve el ON el.id = v.eleve_id AND el.etablissement_id = v.etablissement_id
              WHERE v.etablissement_id = $1 AND v.annee_id = $2 AND v.etat IN ('choisi', 'accepte')",
        )
        .bind(e)
        .bind(d.annee_id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let cours: Vec<(Uuid, Option<Uuid>)> = sqlx::query_as(
            "SELECT c.offre_id, m.alignement_id FROM ent_cours c
               LEFT JOIN ent_cours_alignement_membre m
                 ON m.cours_id = c.id AND m.etablissement_id = c.etablissement_id
              WHERE c.etablissement_id = $1 AND c.annee_id = $2 AND c.offre_id IS NOT NULL
                AND (c.ferme_le IS NULL OR c.ferme_le >= ent_aujourdhui_etab($1))",
        )
        .bind(e)
        .bind(d.annee_id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;

        let mut places: HashMap<Uuid, Vec<Option<Uuid>>> = HashMap::new();
        for (offre, barrette) in cours {
            places.entry(offre).or_default().push(barrette);
        }
        for offre in &d.simulee {
            places.insert(*offre, vec![Some(SIMULEE)]);
        }
        let libelles: HashMap<Uuid, (&str, usize)> = offres
            .iter()
            .enumerate()
            .filter(|(_, o)| d.modalite.as_deref().is_none_or(|m| m == o.2))
            .map(|(rang, o)| (o.0, (o.1.as_str(), rang)))
            .collect();
        let mut par_eleve: BTreeMap<(String, Uuid), Vec<Uuid>> = BTreeMap::new();
        for (eleve, nom, prenom, offre) in choix {
            if libelles.contains_key(&offre) {
                par_eleve
                    .entry((format!("{nom} {prenom}"), eleve))
                    .or_default()
                    .push(offre);
            }
        }
        let mut groupes: BTreeMap<Vec<usize>, (Vec<Uuid>, Vec<String>)> = BTreeMap::new();
        for ((nom, _), mut l) in par_eleve {
            l.sort_by_key(|o| libelles[o].1);
            let cle: Vec<usize> = l.iter().map(|o| libelles[o].1).collect();
            groupes
                .entry(cle)
                .or_insert_with(|| (l, Vec::new()))
                .1
                .push(nom);
        }
        let vide = Vec::new();
        let mut combinaisons: Vec<CombinaisonDto> = groupes
            .into_values()
            .map(|(l, eleves)| {
                let p: Vec<&Vec<Option<Uuid>>> =
                    l.iter().map(|o| places.get(o).unwrap_or(&vide)).collect();
                let bloquee = !compatible(&p, &mut HashSet::new());
                CombinaisonDto {
                    enseignements: l.iter().map(|o| libelles[o].0.to_string()).collect(),
                    effectif: eleves.len() as i64,
                    bloquee,
                    eleves: if bloquee { eleves } else { Vec::new() },
                }
            })
            .collect();
        combinaisons.sort_by(|a, b| b.bloquee.cmp(&a.bloquee).then(b.effectif.cmp(&a.effectif)));
        Ok(CombinaisonsDto {
            eleves_bloques: combinaisons
                .iter()
                .filter(|c| c.bloquee)
                .map(|c| c.effectif)
                .sum(),
            offres: offres
                .iter()
                .map(|o| OffreChoixDto {
                    id: o.0,
                    libelle: o.1.clone(),
                })
                .collect(),
            combinaisons,
        })
    }

    pub async fn structure_scenarios(
        &self,
        a: &Acteur<'_>,
        annee_id: Uuid,
    ) -> Result<ScenariosDto, EntDbError> {
        self.exiger_referentiel(a, Action::ScenariosStructureGerer)
            .await?;
        let heures = self.structure_heures(a, annee_id).await?;
        let e = a.etablissement_id;
        let mut t = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let niveaux: Vec<(Uuid, String, i64)> = sqlx::query_as(
            "SELECT n.id, n.libelle, count(c.id) FROM ent_niveau n
               LEFT JOIN ent_classe c ON c.niveau_id = n.id AND c.etablissement_id = n.etablissement_id
                    AND c.annee_id = $2 AND c.archivee_le IS NULL
              WHERE n.etablissement_id = $1 GROUP BY n.id, n.libelle ORDER BY n.libelle",
        )
        .bind(e)
        .bind(annee_id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let offres: Vec<(Uuid, String, bool)> = sqlx::query_as(
            "SELECT DISTINCT o.id, o.libelle, o.public_type = 'classe' FROM ent_offre_enseignement o
               JOIN ent_maquette_horaire m ON m.offre_id = o.id AND m.etablissement_id = o.etablissement_id
              WHERE o.etablissement_id = $1 AND o.annee_id = $2 ORDER BY 2",
        )
        .bind(e)
        .bind(annee_id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let lignes: Vec<(Uuid, String, String, bool, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT id, libelle, contenu, retenu, presente_le FROM ent_structure_scenario
              WHERE etablissement_id = $1 AND annee_id = $2 ORDER BY retenu DESC, libelle",
        )
        .bind(e)
        .bind(annee_id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        let classes: BTreeMap<Uuid, u16> = niveaux
            .iter()
            .map(|n| (n.0, u16::try_from(n.2).unwrap_or(u16::MAX)))
            .collect();
        let en_classe: HashSet<Uuid> = offres.iter().filter(|o| o.2).map(|o| o.0).collect();
        let scenarios = lignes
            .into_iter()
            .map(|(id, libelle, contenu, retenu, presente_le)| {
                let contenu: ContenuScenarioDto =
                    serde_json::from_str(&contenu).unwrap_or_default();
                let besoin = besoin_scenario(&heures.maquette, &en_classe, &classes, &contenu);
                ScenarioDto {
                    id,
                    libelle,
                    contenu,
                    besoin,
                    ecart: heures.dotation_totale - besoin,
                    retenu,
                    presente_le,
                }
            })
            .collect();
        Ok(ScenariosDto {
            niveaux: niveaux
                .into_iter()
                .map(|(id, libelle, _)| NiveauScenarioDto {
                    id,
                    libelle,
                    classes: classes[&id],
                })
                .collect(),
            offres: offres
                .into_iter()
                .map(|(id, libelle, en_classe)| OffreScenarioDto {
                    id,
                    libelle,
                    en_classe,
                })
                .collect(),
            besoin_actuel: heures.besoin_total,
            dotation: heures.dotation_totale,
            scenarios,
        })
    }

    /// Crée un scénario, ou remplace celui désigné.
    pub async fn structure_scenario_enregistrer(
        &self,
        a: &Acteur<'_>,
        id: Option<Uuid>,
        s: &ScenarioSaisieDto,
    ) -> Result<Uuid, EntDbError> {
        self.exiger_referentiel(a, Action::ScenariosStructureGerer)
            .await?;
        let libelle = requis(&s.libelle, 120)?;
        let contenu = contenu_valide(&s.contenu)?;
        let e = a.etablissement_id;
        let mut t = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let annee: Option<bool> = sqlx::query_scalar(
            "SELECT cloturee_le IS NOT NULL FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(e)
        .bind(s.annee_id)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?;
        if annee.ok_or_else(introuvable)? {
            return Err(EntDbError::SaisieInvalide("année clôturée"));
        }
        let id = match id {
            None => {
                let nombre: i64 = sqlx::query_scalar(
                    "SELECT count(*) FROM ent_structure_scenario WHERE etablissement_id = $1 AND annee_id = $2",
                )
                .bind(e)
                .bind(s.annee_id)
                .fetch_one(&mut *t)
                .await
                .map_err(db)?;
                if nombre >= 30 {
                    return Err(EntDbError::SaisieInvalide("30 scénarios au plus par année"));
                }
                let id = Uuid::new_v4();
                sqlx::query(
                    "INSERT INTO ent_structure_scenario (id, etablissement_id, annee_id, libelle, contenu, modifie_par)
                     VALUES ($1,$2,$3,$4,$5,$6)",
                )
                .bind(id)
                .bind(e)
                .bind(s.annee_id)
                .bind(&libelle)
                .bind(&contenu)
                .bind(a.user_id)
                .execute(&mut *t)
                .await
                .map_err(db)?;
                id
            }
            Some(id) => {
                let r = sqlx::query(
                    "UPDATE ent_structure_scenario SET libelle = $4, contenu = $5, modifie_par = $6, modifie_le = now()
                      WHERE etablissement_id = $1 AND id = $2 AND annee_id = $3",
                )
                .bind(e)
                .bind(id)
                .bind(s.annee_id)
                .bind(&libelle)
                .bind(&contenu)
                .bind(a.user_id)
                .execute(&mut *t)
                .await
                .map_err(db)?;
                if r.rows_affected() == 0 {
                    return Err(introuvable());
                }
                id
            }
        };
        t.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Retient un scénario (un seul par année) et date sa présentation aux instances.
    pub async fn structure_scenario_retenir(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        presente_le: Option<NaiveDate>,
    ) -> Result<(), EntDbError> {
        self.exiger_referentiel(a, Action::ScenariosStructureGerer)
            .await?;
        let e = a.etablissement_id;
        let mut t = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let annee: Uuid = sqlx::query_scalar(
            "SELECT annee_id FROM ent_structure_scenario WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(e)
        .bind(id)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        sqlx::query("UPDATE ent_structure_scenario SET retenu = false WHERE etablissement_id = $1 AND annee_id = $2 AND retenu")
            .bind(e)
            .bind(annee)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        sqlx::query("UPDATE ent_structure_scenario SET retenu = true, presente_le = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(e)
            .bind(id)
            .bind(presente_le)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        journaliser(
            &mut t,
            a,
            "scenario_structure",
            &id.to_string(),
            "retenu",
            None,
            Some(json!({ "annee_id": annee })),
        )
        .await?;
        let ev = publier(
            &mut t,
            a,
            "referentiel.scenario_structure_retenu",
            id,
            json!({ "annee_id": annee }),
        )
        .await?;
        t.commit().await.map_err(db)?;
        self.diffuser_apres_commit(&[ev]);
        Ok(())
    }

    pub async fn structure_scenario_supprimer(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.exiger_referentiel(a, Action::ScenariosStructureGerer)
            .await?;
        let mut t = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let r = sqlx::query("DELETE FROM ent_structure_scenario WHERE etablissement_id = $1 AND id = $2 AND NOT retenu")
            .bind(a.etablissement_id)
            .bind(id)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(EntDbError::ConflitDossier(
                "scénario inconnu, ou retenu (il se garde)",
            ));
        }
        t.commit().await.map_err(db)?;
        Ok(())
    }
}

/// La trame d'un scénario : ce qui est proposé, ce que cela coûte en heures, ce qui change.
struct Trame {
    titre: String,
    classes: Vec<(String, u16, u16)>,
    offres: Vec<(String, String)>,
    besoin_actuel: f64,
    besoin: f64,
    dotation: f64,
}

fn heures(h: f64) -> String {
    format!("{h:.2}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .replace('.', ",")
}

impl Trame {
    fn de(d: &ScenariosDto, s: &ScenarioDto) -> Self {
        let classes = d
            .niveaux
            .iter()
            .map(|n| {
                (
                    n.libelle.clone(),
                    n.classes,
                    *s.contenu.classes.get(&n.id).unwrap_or(&n.classes),
                )
            })
            .filter(|(_, avant, apres)| *avant > 0 || *apres > 0)
            .collect();
        let offres = d
            .offres
            .iter()
            .filter_map(|o| {
                let mut l = Vec::new();
                if let Some(n) = s.contenu.structures.get(&o.id) {
                    let quoi = if o.en_classe {
                        "classe(s)"
                    } else {
                        "groupe(s)"
                    };
                    l.push(if *n == 0 {
                        "non proposé".to_string()
                    } else {
                        format!("{n} {quoi}")
                    });
                }
                if let Some(h) = s.contenu.dedoublements.get(&o.id) {
                    l.push(format!("{} h dédoublées", heures(*h)));
                }
                (!l.is_empty()).then(|| (o.libelle.clone(), l.join(", ")))
            })
            .collect();
        Self {
            titre: s.libelle.clone(),
            classes,
            offres,
            besoin_actuel: d.besoin_actuel,
            besoin: s.besoin,
            dotation: d.dotation,
        }
    }

    fn resume_heures(&self) -> String {
        format!(
            "Besoins : {} h par semaine (aujourd'hui {} h). Dotation : {} h, soit un écart de {} h.",
            heures(self.besoin),
            heures(self.besoin_actuel),
            heures(self.dotation),
            heures(self.dotation - self.besoin)
        )
    }

    /// Texte proposé pour le point de l'ordre du jour.
    fn projet(&self) -> String {
        let mut t = format!(
            "Structure prévisionnelle « {} ».\n{}",
            self.titre,
            self.resume_heures()
        );
        for (n, avant, apres) in &self.classes {
            t.push_str(&format!("\n{n} : {apres} classe(s) (aujourd'hui {avant})."));
        }
        for (o, c) in &self.offres {
            t.push_str(&format!("\n{o} : {c}."));
        }
        t
    }

    fn pdf(&self, etablissement: &str) -> Vec<u8> {
        let mut niveaux = Tableau::new(vec![
            Colonne::new("Niveau", 3.0, Align::Gauche),
            Colonne::new("Classes aujourd'hui", 1.0, Align::Droite),
            Colonne::new("Classes proposées", 1.0, Align::Droite),
        ]);
        niveaux.lignes = self
            .classes
            .iter()
            .map(|(n, a, b)| Ligne::new(vec![n.clone(), a.to_string(), b.to_string()]))
            .collect();
        let mut blocs = vec![
            Bloc::SousTitre("Classes par niveau".into()),
            Bloc::Tableau(niveaux),
        ];
        if !self.offres.is_empty() {
            blocs.push(Bloc::SousTitre("Enseignements modifiés".into()));
            blocs.push(Bloc::Champs(self.offres.clone()));
        }
        blocs.push(Bloc::SousTitre("Heures".into()));
        blocs.push(Bloc::Paragraphe(self.resume_heures()));
        blocs.push(Bloc::SousTitre("Avis et observations de l'instance".into()));
        blocs.push(Bloc::LignesVides(8));
        let mut habillage = Habillage::simple(etablissement);
        habillage.etablissement = etablissement.to_string();
        rendre_document(
            Meta {
                titre: "Structure prévisionnelle".into(),
                auteur: etablissement.to_string(),
                creation: None,
            },
            &habillage,
            &Contenu {
                gabarit: Gabarit::Attestation,
                titre: "Structure prévisionnelle".into(),
                concerne: vec![("Scénario".into(), self.titre.clone())],
                blocs,
                ..Contenu::default()
            },
        )
    }
}

impl PgEnt {
    async fn trame(&self, a: &Acteur<'_>, id: Uuid) -> Result<Trame, EntDbError> {
        self.exiger_referentiel(a, Action::ScenariosStructureGerer)
            .await?;
        let mut t = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let annee: Uuid = sqlx::query_scalar(
            "SELECT annee_id FROM ent_structure_scenario WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        t.commit().await.map_err(db)?;
        let d = self.structure_scenarios(a, annee).await?;
        let s = d
            .scenarios
            .iter()
            .find(|s| s.id == id)
            .ok_or_else(introuvable)?;
        Ok(Trame::de(&d, s))
    }

    /// STR-98 : la trame à présenter aux instances, en PDF.
    pub async fn structure_scenario_presentation(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<Vec<u8>, EntDbError> {
        let trame = self.trame(a, id).await?;
        let etablissement = self.eva_nom_etablissement(a.etablissement_id).await?;
        Ok(trame.pdf(&etablissement))
    }

    /// Inscrit le scénario à l'ordre du jour d'une séance (droits du socle 46 en plus).
    pub async fn structure_scenario_inscrire(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        seance_id: Uuid,
    ) -> Result<(), EntDbError> {
        let trame = self.trame(a, id).await?;
        let intitule: String = format!("Structure prévisionnelle : {}", trame.titre)
            .chars()
            .take(300)
            .collect();
        let point = AjouterPoint {
            intitule,
            nature: "information".into(),
            objet_type: None,
            objet_id: None,
            projet_texte: Some(trame.projet()),
        };
        self.seance_point_ajouter_for_actor(a.etablissement_id, a.user_id, a.role, seance_id, point)
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deux_offres_dans_la_meme_barrette_sont_incompatibles() {
        let (b1, b2) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let a = vec![Some(b1)];
        let b = vec![Some(b1)];
        assert!(!compatible(&[&a, &b], &mut HashSet::new()));
        // Un second groupe dans une autre barrette, ou hors barrette, lève le blocage.
        let c = vec![Some(b1), Some(b2)];
        assert!(compatible(&[&a, &c], &mut HashSet::new()));
        let d = vec![None];
        assert!(compatible(&[&a, &d], &mut HashSet::new()));
        let sans_cours = Vec::new();
        assert!(compatible(&[&a, &sans_cours], &mut HashSet::new()));
    }

    #[test]
    fn la_trame_nomme_les_changements_et_l_ecart() {
        let t = Trame {
            titre: "Rentrée".into(),
            classes: vec![("Sixième".into(), 2, 3)],
            offres: vec![("Latin".into(), "non proposé".into())],
            besoin_actuel: 10.0,
            besoin: 12.5,
            dotation: 12.0,
        };
        let p = t.projet();
        assert!(p.contains("Sixième : 3 classe(s) (aujourd'hui 2)."));
        assert!(p.contains("écart de -0,5 h"));
        assert!(t.pdf("Collège").starts_with(b"%PDF"));
    }

    fn ligne(id: u128, offre: Uuid, niveau: Option<Uuid>, structures: i64) -> LigneMaquette {
        LigneMaquette {
            id: Uuid::from_u128(id),
            offre_id: offre,
            offre: String::new(),
            niveau_id: niveau,
            niveau: None,
            heures_eleve: 2.0,
            heures_dedoublement: 0.0,
            structures,
            besoin: 2.0 * structures as f64,
        }
    }

    #[test]
    fn le_besoin_d_un_scenario_suit_les_classes_les_groupes_et_les_dedoublements() {
        let (maths, latin) = (Uuid::from_u128(10), Uuid::from_u128(11));
        let (n6, n5) = (Uuid::from_u128(20), Uuid::from_u128(21));
        let maquette = [ligne(1, maths, None, 3), ligne(2, latin, None, 1)];
        let en_classe = HashSet::from([maths]);
        let classes = BTreeMap::from([(n6, 2u16), (n5, 1u16)]);
        let vide = ContenuScenarioDto::default();
        assert_eq!(besoin_scenario(&maquette, &en_classe, &classes, &vide), 8.0);
        let c = ContenuScenarioDto {
            classes: BTreeMap::from([(n5, 2)]),
            structures: BTreeMap::from([(latin, 0)]),
            dedoublements: BTreeMap::from([(maths, 1.0)]),
        };
        assert_eq!(besoin_scenario(&maquette, &en_classe, &classes, &c), 12.0);
    }
}
