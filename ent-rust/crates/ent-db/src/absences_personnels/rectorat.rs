//! Socle 15 — transmission au rectorat des absences des agents de l'État (ABP-216, 217, 279, 297).
//!
//! « À transmettre » : absences d'un agent de l'État prises en compte ou validées et pas encore traitées.
//! L'export ne porte que la nature **codée** et la catégorie nationale, les dates, les jours calendaires et la
//! date de réception de l'arrêt : ni texte libre, ni note, ni pièce. Marquer une absence transmise est la
//! commande `traiter` avec la voie `rectorat` ; le bordereau d'un jour se relit dans ces décisions (rien n'est
//! recopié ailleurs). Droits : lire la nature **et** instruire ; une absence à confidentialité renforcée reste
//! invisible à qui n'y a pas accès.

use std::fmt::Write as _;

use ent_types::absences_personnels::{
    DecisionBody, TransmissionRectoratDto, TransmissionsBilanDto,
};

use super::rcd::cellule_csv;
use super::*;

#[derive(sqlx::FromRow)]
struct Ligne {
    id: Uuid,
    nom: String,
    prenom: Option<String>,
    nature_code: Option<String>,
    nature_libelle: Option<String>,
    categorie: Option<String>,
    etat: String,
    du: NaiveDate,
    au: NaiveDate,
    recu_le: Option<NaiveDate>,
    renforcee: bool,
}

const COLONNES: &str = "a.id, p.nom, p.prenom, n.code AS nature_code, n.libelle_agent AS nature_libelle,
    n.categorie_nationale AS categorie, a.etat,
    ent_aujourdhui_etab($1, a.debut) AS du, ent_aujourdhui_etab($1, a.fin - interval '1 microsecond') AS au,
    (SELECT ent_aujourdhui_etab($1, min(r.recu_le)) FROM ent_absp_arret r
      WHERE r.etablissement_id = a.etablissement_id AND r.absence_id = a.id) AS recu_le,
    a.confidentialite_renforcee AS renforcee
   FROM ent_absp_absence a
   JOIN ent_agent ag ON ag.etablissement_id = a.etablissement_id AND ag.id = a.agent_id
   JOIN ent_personne p ON p.etablissement_id = ag.etablissement_id AND p.id = ag.personne_id
   LEFT JOIN ent_absp_nature n ON n.id = a.nature_id";

fn dto(l: Ligne) -> TransmissionRectoratDto {
    TransmissionRectoratDto {
        absence_id: l.id,
        nom: l.nom,
        prenom: l.prenom.unwrap_or_default(),
        nature_code: l.nature_code,
        nature_libelle: l.nature_libelle,
        categorie_nationale: l.categorie,
        etat: l.etat,
        du: l.du,
        au: l.au,
        jours_calendaires: (l.au - l.du).num_days() + 1,
        arret_recu_le: l.recu_le,
    }
}

fn csv(lignes: &[TransmissionRectoratDto]) -> String {
    let mut s = String::from(
        "nom;prenom;nature;categorie_nationale;du;au;jours_calendaires;arret_recu_le\n",
    );
    for l in lignes {
        let _ = writeln!(
            s,
            "{};{};{};{};{};{};{};{}",
            cellule_csv(&l.nom),
            cellule_csv(&l.prenom),
            l.nature_code.as_deref().unwrap_or(""),
            l.categorie_nationale.as_deref().unwrap_or(""),
            l.du,
            l.au,
            l.jours_calendaires,
            l.arret_recu_le.map_or(String::new(), |d| d.to_string()),
        );
    }
    s
}

impl PgEnt {
    async fn exiger_transmission(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        self.exiger_personnel_abs(role).await?;
        if !(self
            .a_droit_abs(etab, actor, role, Action::PersonnelsAbsencesLireNature)
            .await?
            && self
                .a_droit_abs(etab, actor, role, Action::PersonnelsAbsencesInstruire)
                .await?)
        {
            return Err(EntDbError::Forbidden);
        }
        Ok(())
    }

    /// `jour` : bordereau des absences transmises au rectorat ce jour-là ; sinon, celles qui restent à transmettre.
    async fn lignes_rectorat(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        jour: Option<NaiveDate>,
        tracer: bool,
    ) -> Result<Vec<TransmissionRectoratDto>, EntDbError> {
        self.exiger_transmission(etab, actor, role).await?;
        let renforcees = self.voit_renforcees(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let condition = match jour {
            None => "a.employeur = 'etat' AND a.cause = 'rh'
                     AND a.etat IN ('validee', 'prise_en_compte', 'decision_employeur') AND $2::date IS NULL",
            Some(_) => "EXISTS (SELECT 1 FROM ent_absp_decision d WHERE d.etablissement_id = a.etablissement_id
                          AND d.absence_id = a.id AND d.voie_transmission = 'rectorat'
                          AND ent_aujourdhui_etab($1, d.le) = $2)",
        };
        let lignes: Vec<Ligne> = sqlx::query_as(&format!(
            "SELECT {COLONNES} WHERE a.etablissement_id = $1 AND {condition} ORDER BY p.nom, p.prenom, a.debut, a.id"
        ))
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let lignes: Vec<Ligne> = lignes
            .into_iter()
            .filter(|l| renforcees || !l.renforcee)
            .collect();
        if tracer {
            for l in &lignes {
                journal(
                    &mut tx,
                    etab,
                    l.id,
                    "export_rectorat",
                    None,
                    None,
                    None,
                    actor,
                )
                .await?;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(lignes.into_iter().map(dto).collect())
    }

    /// ABP-216 : ce qui reste à transmettre.
    pub async fn absences_a_transmettre_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<TransmissionRectoratDto>, EntDbError> {
        self.lignes_rectorat(etab, actor, role, None, false).await
    }

    /// ABP-216 / 279 : CSV des absences à transmettre, ou bordereau d'un jour de transmission. Tracé par absence.
    pub async fn export_rectorat_csv_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        bordereau_du: Option<NaiveDate>,
    ) -> Result<String, EntDbError> {
        Ok(csv(&self
            .lignes_rectorat(etab, actor, role, bordereau_du, true)
            .await?))
    }

    /// ABP-217 : marquer des absences transmises au rectorat. Chacune suit la commande `traiter` (ses droits, ses
    /// états) ; celles qui ne la permettent pas sont comptées, jamais forcées.
    pub async fn marquer_transmises_rectorat_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        absences: &[Uuid],
    ) -> Result<TransmissionsBilanDto, EntDbError> {
        self.exiger_transmission(etab, actor, role).await?;
        if absences.is_empty() || absences.len() > 200 {
            return Err(invalide("Choisissez entre 1 et 200 absences."));
        }
        let a_transmettre = self.lignes_rectorat(etab, actor, role, None, false).await?;
        let body = DecisionBody {
            traitement: None,
            raison_code: None,
            note: None,
            voie_transmission: Some("rectorat".into()),
        };
        let mut bilan = TransmissionsBilanDto {
            transmises: 0,
            ecartees: 0,
        };
        for id in absences {
            if !a_transmettre.iter().any(|l| l.absence_id == *id) {
                bilan.ecartees += 1;
                continue;
            }
            match self
                .traiter_absence_for_actor(etab, actor, role, *id, &body)
                .await
            {
                Ok(_) => bilan.transmises += 1,
                // Sa propre absence, ou un état changé entre-temps : écartée, le reste passe.
                Err(EntDbError::Forbidden | EntDbError::Refus(..)) => bilan.ecartees += 1,
                Err(e) => return Err(e),
            }
        }
        Ok(bilan)
    }
}

#[cfg(test)]
mod tests_purs {
    use super::*;

    #[test]
    fn jours_calendaires_et_csv_sans_injection() {
        let j = |d| NaiveDate::from_ymd_opt(2027, 3, d).unwrap();
        let l = dto(Ligne {
            id: Uuid::nil(),
            nom: "=Martin".into(),
            prenom: None,
            nature_code: Some("maladie".into()),
            nature_libelle: None,
            categorie: Some("raison_sante".into()),
            etat: "validee".into(),
            du: j(5),
            au: j(8),
            recu_le: Some(j(6)),
            renforcee: false,
        });
        assert_eq!(l.jours_calendaires, 4, "le week-end compte");
        let s = csv(&[l]);
        assert!(
            s.contains("'=Martin;;maladie;raison_sante;2027-03-05;2027-03-08;4;2027-03-06"),
            "{s}"
        );
    }
}
