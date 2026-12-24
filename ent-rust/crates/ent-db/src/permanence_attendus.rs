//! Qui doit être en permanence à une heure donnée (audit EQ084) : les élèves qui n'ont pas cours à cette
//! heure (cours annulés compris) et que l'établissement attend, selon leur journée et leur autorisation
//! de sortie. La liste est une proposition : le surveillant la corrige en faisant l'appel.

use crate::service::{EntDbError, PgEnt};
use crate::structure_etab::structure::parametre;
use crate::tenant_tx::TenantTx;
use crate::vie_scolaire::db;
use chrono::{NaiveDate, NaiveTime};
use domain_eleve::{AutorisationSortie, RegimeCode, SortieCreneau};
use ent_auth::Role;
use ent_types::sorties::PermanenceAttenduDto;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

/// Ce que dit l'emploi du temps d'un élève ce jour-là, hors cours annulés.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Journee {
    pub en_cours: bool,
    pub avant: bool,
    pub apres: bool,
}

/// `None` : pas attendu. `sorties` : ce que son accord du jour l'autorise à manquer (matin, midi, soir).
pub fn attendu(j: Journee, sorties: [bool; 3], externe_au_dejeuner: bool, midi: bool) -> Option<&'static str> {
    if j.en_cours || (midi && (externe_au_dejeuner || sorties[1])) {
        return None;
    }
    match (j.avant, j.apres) {
        (true, true) => Some("trou"),
        (false, true) if !sorties[0] => Some("debut"),
        (true, false) if !sorties[2] => Some("fin"),
        _ => None,
    }
}

#[derive(sqlx::FromRow)]
struct LigneEleve {
    cible: Uuid,
    id: Uuid,
    nom: String,
    prenom: String,
    classe: Option<String>,
    regime: Option<String>,
}

impl PgEnt {
    /// Élèves attendus en permanence entre `debut` et `fin` (`appel.faire`).
    pub async fn permanence_attendus_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jour: NaiveDate,
        debut: NaiveTime,
        fin: NaiveTime,
    ) -> Result<Vec<PermanenceAttenduDto>, EntDbError> {
        // La liste couvre tout l'établissement : un professeur ne l'ouvre que s'il supervise l'appel.
        let droits = self.droits_appel(etab, acteur, role).await?;
        if !droits.faire || (!droits.tout && Role::parse(role) == Some(Role::Prof)) {
            return Err(EntDbError::Forbidden);
        }
        if fin <= debut {
            return Err(EntDbError::SaisieInvalide("l'heure de fin suit l'heure de début"));
        }
        let plans = self.edt_plans(etab, jour, jour).await?;
        let mut cibles: HashMap<Uuid, Journee> = HashMap::new();
        for p in plans.iter().filter(|p| p.plan.statut != "annulee") {
            let j = cibles.entry(p.groupe_id.unwrap_or(p.plan.classe_id)).or_default();
            let (d, f) = (p.plan.heure_debut, p.plan.heure_fin);
            j.en_cours |= d < fin && f > debut;
            j.avant |= f <= debut;
            j.apres |= d >= fin;
        }
        let ids: Vec<Uuid> = cibles.keys().copied().collect();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes: Vec<LigneEleve> = sqlx::query_as(
            "SELECT coalesce(a.groupe_id, a.classe_id) AS cible, e.id, e.nom, e.prenom, e.classe, e.regime
               FROM ent_affectation a
               JOIN ent_eleve e ON e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id
              WHERE a.etablissement_id = $1 AND coalesce(a.groupe_id, a.classe_id) = ANY($2)
                AND a.date_debut <= $3 AND (a.date_fin IS NULL OR a.date_fin >= $3)",
        )
        .bind(etab)
        .bind(&ids)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let apres_midi = parametre(&mut tx, etab, "sorties.apres_midi_debut").await?;
        let midi_debut = parametre(&mut tx, etab, "sorties.midi_debut").await?;
        drop(tx);
        let heure = |v: &serde_json::Value, defaut: (u32, u32)| {
            v.as_str()
                .and_then(|s| NaiveTime::parse_from_str(s, "%H:%M").ok())
                .or_else(|| NaiveTime::from_hms_opt(defaut.0, defaut.1, 0))
                .unwrap_or_default()
        };
        let midi = debut >= heure(&midi_debut, (12, 0)) && debut < heure(&apres_midi, (14, 0));
        // La journée d'un élève réunit sa classe et ses groupes.
        let mut eleves: HashMap<Uuid, (LigneEleve, Journee)> = HashMap::new();
        for l in lignes {
            let j = cibles.get(&l.cible).copied().unwrap_or_default();
            let entree = eleves.entry(l.id).or_insert_with(|| (l, Journee::default()));
            entree.1.en_cours |= j.en_cours;
            entree.1.avant |= j.avant;
            entree.1.apres |= j.apres;
        }
        let mut deja: HashSet<Uuid> = HashSet::new();
        let mut out = Vec::new();
        for (id, (l, j)) in eleves {
            if j.en_cours || !(j.avant || j.apres) || !deja.insert(id) {
                continue;
            }
            let externe = l.regime.as_deref().and_then(RegimeCode::depuis_texte) == Some(RegimeCode::Externe);
            // Sans trou, il faut l'accord de sortie ; on ne le lit que pour ces élèves.
            let mut sorties = [false; 3];
            if !(j.avant && j.apres) || midi {
                let accord: Option<AutorisationSortie> = self.sorties.get_autorisation(etab, id).await?;
                if let Some(eleve) = self.eleves.get(etab, id).await? {
                    if let Some(a) = self.autorisation_du_jour(etab, &eleve, accord, jour).await? {
                        sorties = [
                            a.autorise_creneau(SortieCreneau::Matin),
                            a.autorise_creneau(SortieCreneau::Midi),
                            a.autorise_creneau(SortieCreneau::Soir),
                        ];
                    }
                }
            }
            if let Some(raison) = attendu(j, sorties, externe, midi) {
                out.push(PermanenceAttenduDto {
                    eleve_id: id,
                    eleve_nom: format!("{} {}", l.nom, l.prenom).trim().to_string(),
                    classe: l.classe,
                    raison: raison.to_string(),
                });
            }
        }
        out.sort_by(|a, b| a.classe.cmp(&b.classe).then_with(|| a.eleve_nom.cmp(&b.eleve_nom)));
        out.truncate(300);
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attendu_selon_la_journee_et_l_accord() {
        let j = |en_cours, avant, apres| Journee { en_cours, avant, apres };
        let rien = [false; 3];
        let tout = [true; 3];
        assert_eq!(attendu(j(true, true, true), rien, false, false), None);
        assert_eq!(attendu(j(false, true, true), tout, false, false), Some("trou"));
        assert_eq!(attendu(j(false, true, false), rien, false, false), Some("fin"));
        assert_eq!(attendu(j(false, true, false), tout, false, false), None);
        assert_eq!(attendu(j(false, false, true), rien, false, false), Some("debut"));
        assert_eq!(attendu(j(false, false, true), tout, false, false), None);
        // Au déjeuner, l'externe et l'élève autorisé à sortir ne sont pas attendus.
        assert_eq!(attendu(j(false, true, true), rien, true, true), None);
        assert_eq!(attendu(j(false, true, true), rien, false, true), Some("trou"));
        assert_eq!(attendu(j(false, false, false), rien, false, false), None);
    }
}
