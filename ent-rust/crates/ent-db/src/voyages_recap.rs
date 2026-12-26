//! Récapitulatif annuel des élèves partis en sortie, par commune du foyer (repris de main : utilisé pour les
//! demandes de subvention aux communes). Données nominatives : direction, comptabilité et secrétariat seuls.

use std::collections::BTreeMap;

use ent_auth::Action;
use serde::Serialize;
use sqlx::FromRow;
use uuid::Uuid;

use crate::ref_commun::{db, introuvable, Acteur};
use crate::voyages::champ_csv;
use crate::voyages_repo::{interdit, tx};
use crate::{EntDbError, PgEnt};

const COMMUNE_INCONNUE: &str = "Commune non renseignée";

#[derive(Debug, Clone, FromRow)]
struct Ligne {
    eleve_id: Uuid,
    nom: String,
    prenom: String,
    classe: Option<String>,
    commune: Option<String>,
    titre: String,
    jour: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ElevePartiVue {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: String,
    /// Sorties de l'année, « Titre (JJ/MM/AAAA) ».
    pub sorties: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CommuneVue {
    pub commune: String,
    pub participations: usize,
    pub eleves: Vec<ElevePartiVue>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RecapCommunes {
    pub annee_libelle: String,
    pub communes: Vec<CommuneVue>,
}

/// Une ligne par élève et par sortie, triées par nom puis date ; la commune inconnue passe en dernier.
fn grouper(lignes: Vec<Ligne>) -> Vec<CommuneVue> {
    let mut groupes: BTreeMap<(bool, String), (String, Vec<ElevePartiVue>, usize)> =
        BTreeMap::new();
    for l in lignes {
        let nom_commune = l
            .commune
            .as_deref()
            .map(str::trim)
            .filter(|c| !c.is_empty());
        let cle = (
            nom_commune.is_none(),
            nom_commune
                .unwrap_or_default()
                .to_lowercase()
                .replace('-', " "),
        );
        let g = groupes.entry(cle).or_insert_with(|| {
            (
                nom_commune.unwrap_or(COMMUNE_INCONNUE).to_string(),
                Vec::new(),
                0,
            )
        });
        g.2 += 1;
        let sortie = format!("{} ({})", l.titre, l.jour);
        match g.1.iter_mut().find(|e| e.eleve_id == l.eleve_id) {
            Some(e) => e.sorties.push(sortie),
            None => g.1.push(ElevePartiVue {
                eleve_id: l.eleve_id,
                nom: l.nom,
                prenom: l.prenom,
                classe: l.classe.unwrap_or_default(),
                sorties: vec![sortie],
            }),
        }
    }
    groupes
        .into_values()
        .map(|(commune, eleves, participations)| CommuneVue {
            commune,
            participations,
            eleves,
        })
        .collect()
}

impl PgEnt {
    /// Élèves partis dans l'année (l'année en cours si `annee_id` est absent). La commune est celle du lieu de
    /// vie du foyer de l'élève, à défaut d'un foyer responsable ; une adresse protégée n'apparaît jamais.
    pub async fn voyages_recap_communes(
        &self,
        a: &Acteur<'_>,
        annee_id: Option<Uuid>,
    ) -> Result<RecapCommunes, EntDbError> {
        let droits = self.voyages_droits(a).await?;
        if ![
            Action::VoyagesAutoriser,
            Action::VoyagesBudgetValider,
            Action::VoyagesRemise,
        ]
        .iter()
        .any(|x| droits.contains(x))
        {
            return Err(interdit());
        }
        let mut t = tx(self, a).await?;
        let (annee, annee_libelle): (Uuid, String) = sqlx::query_as(
            "SELECT id, libelle FROM ent_annee_scolaire
              WHERE etablissement_id = $1
                AND CASE WHEN $2::uuid IS NULL
                         THEN ent_aujourdhui_etab(etablissement_id) BETWEEN date_debut AND date_fin
                         ELSE id = $2 END
              ORDER BY date_debut DESC LIMIT 1",
        )
        .bind(a.etablissement_id)
        .bind(annee_id)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let mut lignes = sqlx::query_as::<_, Ligne>(
            "SELECT e.id AS eleve_id, e.nom, e.prenom, e.classe, c.commune, s.titre,
                    to_char(s.debut AT TIME ZONE 'Europe/Paris', 'DD/MM/YYYY') AS jour
               FROM ent_sortie s
               JOIN ent_sortie_participant sp ON sp.etablissement_id = s.etablissement_id AND sp.sortie_id = s.id
                AND sp.etat NOT IN ('propose', 'liste_attente', 'desiste', 'retire', 'exclu_disciplinaire', 'absent_depart')
               JOIN ent_eleve e ON e.etablissement_id = sp.etablissement_id AND e.id = sp.eleve_id
               LEFT JOIN LATERAL (
                    SELECT ad.commune_libelle AS commune
                      FROM (SELECT m.foyer_id, 0 AS rang
                              FROM ent_personne p
                              JOIN ent_foyer_membre m ON m.etablissement_id = p.etablissement_id AND m.personne_id = p.id AND m.au IS NULL
                             WHERE p.etablissement_id = e.etablissement_id AND p.eleve_id = e.id AND p.fusionnee_dans IS NULL
                            UNION ALL
                            SELECT l.foyer_id, 1 FROM ent_eleve_lien l
                             WHERE l.etablissement_id = e.etablissement_id AND l.eleve_id = e.id AND l.foyer_id IS NOT NULL) f
                      JOIN ent_foyer_adresse fa ON fa.etablissement_id = e.etablissement_id AND fa.foyer_id = f.foyer_id
                       AND fa.usage = 'lieu_de_vie' AND fa.au IS NULL
                      JOIN ent_adresse ad ON ad.etablissement_id = fa.etablissement_id AND ad.id = fa.adresse_id
                     WHERE NOT EXISTS (
                            SELECT 1 FROM ent_adresse_protegee ap
                              JOIN ent_personne pp ON pp.etablissement_id = ap.etablissement_id AND pp.id = ap.personne_id
                             WHERE ap.etablissement_id = e.etablissement_id AND (pp.eleve_id = e.id OR EXISTS (
                                    SELECT 1 FROM ent_foyer_membre fm WHERE fm.etablissement_id = ap.etablissement_id
                                       AND fm.foyer_id = f.foyer_id AND fm.personne_id = ap.personne_id AND fm.au IS NULL)))
                     ORDER BY f.rang, fa.du DESC, f.foyer_id LIMIT 1) c ON TRUE
              WHERE s.etablissement_id = $1 AND s.annee_id = $2 AND s.etat IN ('prete', 'en_cours', 'rentree', 'close')
              ORDER BY e.nom, e.prenom, e.id, s.debut",
        )
        .bind(a.etablissement_id)
        .bind(annee)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        // Fiche sous confidentialité renforcée : l'élève (et sa commune) n'apparaît que pour la direction.
        let ids: Vec<Uuid> = lignes.iter().map(|l| l.eleve_id).collect();
        let role = a.role;
        let profil = self
            .profil_champs_conn(&mut t, a.etablissement_id, a.user_id, role)
            .await?;
        let caches = self
            .proteges_caches_conn(&mut t, a.etablissement_id, role, &profil, &ids)
            .await?;
        lignes.retain(|l| !caches.contains(&l.eleve_id));
        t.commit().await.map_err(db)?;
        let communes = grouper(lignes);
        self.audit_plateforme(
            a.etablissement_id,
            "voyages.recap_communes",
            "Récapitulatif des sorties par commune consulté",
            serde_json::json!({ "par": a.user_id, "annee_id": annee, "communes": communes.len() }),
        )
        .await;
        Ok(RecapCommunes {
            annee_libelle,
            communes,
        })
    }

    /// Même récapitulatif en CSV : une ligne par élève et par sortie.
    pub async fn voyages_recap_communes_csv(
        &self,
        a: &Acteur<'_>,
        annee_id: Option<Uuid>,
    ) -> Result<String, EntDbError> {
        let r = self.voyages_recap_communes(a, annee_id).await?;
        let mut o = String::from("\u{feff}Commune;Nom;Prénom;Classe;Sortie\n");
        for c in &r.communes {
            for e in &c.eleves {
                for s in &e.sorties {
                    let cases = [&c.commune, &e.nom, &e.prenom, &e.classe, s].map(|v| champ_csv(v));
                    o.push_str(&cases.join(";"));
                    o.push('\n');
                }
            }
        }
        Ok(o)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(eleve: u128, commune: Option<&str>, titre: &str) -> Ligne {
        Ligne {
            eleve_id: Uuid::from_u128(eleve),
            nom: "Nom".into(),
            prenom: "Prénom".into(),
            classe: None,
            commune: commune.map(Into::into),
            titre: titre.into(),
            jour: "01/10/2026".into(),
        }
    }

    #[test]
    fn regroupe_les_graphies_d_une_commune_et_met_l_inconnue_a_la_fin() {
        let v = grouper(vec![
            l(1, None, "A"),
            l(2, Some("Saint-Lô"), "A"),
            l(2, Some("SAINT LÔ"), "B"),
            l(3, Some("Agen"), "A"),
        ]);
        let noms: Vec<_> = v.iter().map(|c| c.commune.as_str()).collect();
        assert_eq!(noms, ["Agen", "Saint-Lô", COMMUNE_INCONNUE]);
        assert_eq!((v[1].eleves.len(), v[1].participations), (1, 2));
    }
}
