//! Socle 31, lot AU2 : **registre des automatismes intégrés** et page de transparence « Ce que ScolIA fait
//! automatiquement ici ». Le catalogue est dans le code (compilé, revu) : code stable, socle propriétaire, libellé,
//! caractère obligatoire ou réglable, paramètres bornés. La base ne garde que les choix de l'établissement
//! (`ent_auto_reglage*`). Un automatisme **obligatoire** (réglementaire ou sécurité) ne se désactive pas.

use crate::personnels::{conflit, db, ecriture, introuvable, invalide};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use ent_auth::Action;
use ent_types::automatismes::*;
use sqlx::PgConnection;
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Obligatoire,
    Reglable,
    Desactivable,
}

impl Mode {
    fn code(self) -> &'static str {
        match self {
            Mode::Obligatoire => "obligatoire",
            Mode::Reglable => "reglable",
            Mode::Desactivable => "desactivable",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParamDeclare {
    pub code: &'static str,
    pub libelle: &'static str,
    /// `entier`, `duree_minutes`, `booleen`.
    pub type_valeur: &'static str,
    pub min: i32,
    pub max: i32,
    pub defaut: i32,
}

#[derive(Debug, Clone, Copy)]
pub struct AutomatismeDeclare {
    pub code: &'static str,
    pub socle: i16,
    pub libelle: &'static str,
    pub description: &'static str,
    pub externe: bool,
    pub mode: Mode,
    /// Tâche de fond liée (registre d'AU1), pour afficher le dernier passage.
    pub tache: Option<&'static str>,
    pub params: &'static [ParamDeclare],
}

const SANS: &[ParamDeclare] = &[];

const fn a(
    code: &'static str,
    socle: i16,
    libelle: &'static str,
    description: &'static str,
    externe: bool,
    mode: Mode,
    tache: Option<&'static str>,
) -> AutomatismeDeclare {
    AutomatismeDeclare {
        code,
        socle,
        libelle,
        description,
        externe,
        mode,
        tache,
        params: SANS,
    }
}

const P_DELAI_APPEL: &[ParamDeclare] = &[ParamDeclare {
    code: "delai_minutes",
    libelle: "Délai après le début du cours (minutes)",
    type_valeur: "duree_minutes",
    min: 5,
    max: 60,
    defaut: 15,
}];

/// Catalogue des automatismes intégrés connus (§8.3 de la conception). Trié par code.
pub const AUTOMATISMES: &[AutomatismeDeclare] = &[
    a(
        "afaire.reconstruction",
        29,
        "Rapprochement des à-faire",
        "Remet à jour la liste des à-faire des personnels.",
        false,
        Mode::Obligatoire,
        Some("afaire.rapprochement"),
    ),
    a(
        "assiduite.arret_mois",
        12,
        "Arrêt du décompte d'assiduité",
        "Arrête le décompte d'assiduité du mois terminé.",
        false,
        Mode::Obligatoire,
        Some("assiduite.arret_mois"),
    ),
    AutomatismeDeclare {
        params: P_DELAI_APPEL,
        ..a(
            "assiduite.relance_appel",
            12,
            "Relance d'un appel non fait",
            "Rappelle au professeur un appel non validé après le début du cours.",
            false,
            Mode::Reglable,
            Some("assiduite.verification"),
        )
    },
    a(
        "assiduite.verification",
        12,
        "Vérification de l'assiduité",
        "Vérifie les absences non traitées et ouvre les alertes réglementaires.",
        false,
        Mode::Obligatoire,
        Some("assiduite.verification"),
    ),
    a(
        "delegation.balayage",
        1,
        "Expiration des délégations",
        "Constate l'expiration des délégations échues.",
        false,
        Mode::Obligatoire,
        Some("delegation.balayage"),
    ),
    a(
        "discipline.effacement_sanctions",
        13,
        "Effacement des sanctions échues",
        "Efface les sanctions arrivées à échéance de conservation.",
        false,
        Mode::Obligatoire,
        Some("discipline.effacement_sanctions"),
    ),
    a(
        "discipline.rappels_retenue",
        13,
        "Rappels de retenue",
        "Rappelle aux familles et aux élèves une retenue à venir.",
        true,
        Mode::Reglable,
        Some("discipline.rappels_retenue"),
    ),
    a(
        "discipline.vigilance",
        13,
        "Vigilance disciplinaire",
        "Prépare les alertes de suivi disciplinaire pour la vie scolaire.",
        false,
        Mode::Reglable,
        Some("discipline.vigilance"),
    ),
    a(
        "eleve.doublons",
        2,
        "Détection des doublons d'élèves",
        "Propose la fusion de fiches élèves qui semblent identiques.",
        false,
        Mode::Reglable,
        Some("eleve.doublons"),
    ),
    a(
        "eleve.tache_quotidienne",
        2,
        "Statuts et majorité des élèves",
        "Recalcule les statuts, la majorité et les identités effectives.",
        false,
        Mode::Obligatoire,
        Some("eleve.tache_quotidienne"),
    ),
    a(
        "formulaires.relances",
        18,
        "Relances de formulaires",
        "Relance les destinataires d'un formulaire sans réponse.",
        true,
        Mode::Reglable,
        None,
    ),
    a(
        "inscriptions.envois",
        3,
        "Envois d'inscription",
        "Expédie les messages liés aux décisions d'inscription.",
        true,
        Mode::Obligatoire,
        Some("inscriptions.envois"),
    ),
    a(
        "internat.rappel_appel",
        41,
        "Rappel d'appel de l'internat",
        "Rappelle aux surveillants l'appel du soir.",
        false,
        Mode::Reglable,
        Some("internat.rappels"),
    ),
    a(
        "internat.resume_familles",
        41,
        "Résumé hebdomadaire de l'internat",
        "Envoie un résumé hebdomadaire aux familles des internes.",
        true,
        Mode::Desactivable,
        None,
    ),
    a(
        "notifications.expedition",
        8,
        "Expédition des notifications",
        "Envoie les notifications et rappels en file.",
        true,
        Mode::Obligatoire,
        Some("notifications.expedition"),
    ),
    a(
        "rgpd.purges",
        27,
        "Purges de conservation",
        "Supprime les données arrivées au terme de leur durée de conservation.",
        false,
        Mode::Obligatoire,
        None,
    ),
    a(
        "structure.fermetures_levees",
        5,
        "Levée des fermetures programmées",
        "Lève une fermeture exceptionnelle à l'heure programmée.",
        false,
        Mode::Obligatoire,
        Some("structure.fermetures_levees"),
    ),
];

pub fn automatisme_declare(code: &str) -> Option<&'static AutomatismeDeclare> {
    AUTOMATISMES.iter().find(|x| x.code == code)
}

async fn reglages_tx(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<(HashMap<String, bool>, HashMap<(String, String), i32>), EntDbError> {
    let l: Vec<(String, bool)> = sqlx::query_as(
        "SELECT automatisme_code, actif FROM ent_auto_reglage WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let p: Vec<(String, String, Option<i32>, Option<bool>)> = sqlx::query_as(
        "SELECT r.automatisme_code, p.param_code, p.valeur_entier, p.valeur_booleen
           FROM ent_auto_reglage_param p JOIN ent_auto_reglage r ON r.etablissement_id = p.etablissement_id AND r.id = p.reglage_id
          WHERE p.etablissement_id = $1",
    )
    .bind(etab).fetch_all(&mut *conn).await.map_err(db)?;
    Ok((
        l.into_iter().collect(),
        p.into_iter()
            .map(|(a, c, e, b)| ((a, c), e.unwrap_or_else(|| i32::from(b.unwrap_or(false)))))
            .collect(),
    ))
}

impl PgEnt {
    /// La page « Ce que ScolIA fait automatiquement ici ».
    pub async fn automatismes_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<AutomatismeDto>, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::AutomatismesLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (actifs, valeurs) = reglages_tx(&mut tx, etab).await?;
        drop(tx);
        let mut out = Vec::with_capacity(AUTOMATISMES.len());
        for x in AUTOMATISMES {
            let (dernier_passage, dernier_resultat, echecs_30j) = match x.tache {
                Some(t) => {
                    let d: Option<(chrono::DateTime<chrono::Utc>, String)> = sqlx::query_as(
                        "SELECT fin, resultat FROM ent_plateforme_tache_passage WHERE tache_code = $1 ORDER BY debut DESC LIMIT 1",
                    )
                    .bind(t).fetch_optional(self.pool()).await.map_err(db)?;
                    let n: i64 = sqlx::query_scalar(
                        "SELECT count(*) FROM ent_plateforme_tache_passage WHERE tache_code = $1 AND resultat = 'echec' AND debut > now() - interval '30 days'",
                    )
                    .bind(t).fetch_one(self.pool()).await.map_err(db)?;
                    (d.as_ref().map(|d| d.0), d.map(|d| d.1), n)
                }
                None => (None, None, 0),
            };
            out.push(AutomatismeDto {
                code: x.code.to_string(),
                socle: x.socle,
                libelle: x.libelle.to_string(),
                description: x.description.to_string(),
                externe: x.externe,
                mode: x.mode.code().to_string(),
                actif: x.mode == Mode::Obligatoire || actifs.get(x.code).copied().unwrap_or(true),
                params: x
                    .params
                    .iter()
                    .map(|p| ParamAutomatismeDto {
                        code: p.code.to_string(),
                        libelle: p.libelle.to_string(),
                        type_valeur: p.type_valeur.to_string(),
                        min: p.min,
                        max: p.max,
                        defaut: p.defaut,
                        valeur: valeurs
                            .get(&(x.code.to_string(), p.code.to_string()))
                            .copied()
                            .unwrap_or(p.defaut),
                    })
                    .collect(),
                dernier_passage,
                dernier_resultat,
                echecs_30j,
            });
        }
        Ok(out)
    }

    /// Active ou désactive un automatisme réglable et règle ses paramètres dans leurs bornes.
    pub async fn regler_automatisme_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        code: &str,
        b: &ReglerAutomatismeBody,
    ) -> Result<(), EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::AutomatismesRegler)
            .await?;
        let x = automatisme_declare(code).ok_or_else(introuvable)?;
        if b.actif == Some(false) && x.mode == Mode::Obligatoire {
            return Err(conflit(
                "Cet automatisme est obligatoire : il ne se désactive pas.",
            ));
        }
        for v in &b.params {
            let p = x
                .params
                .iter()
                .find(|p| p.code == v.code)
                .ok_or_else(|| invalide("Paramètre inconnu."))?;
            if v.valeur < p.min || v.valeur > p.max {
                return Err(invalide("Valeur hors des bornes du paramètre."));
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let actif = match b.actif {
            Some(a) => a,
            None => sqlx::query_scalar("SELECT actif FROM ent_auto_reglage WHERE etablissement_id = $1 AND automatisme_code = $2")
                .bind(etab).bind(code).fetch_optional(&mut *tx).await.map_err(db)?.unwrap_or(true),
        };
        let reglage: Uuid = sqlx::query_scalar(
            "INSERT INTO ent_auto_reglage (id, etablissement_id, automatisme_code, actif, modifie_par) VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (etablissement_id, automatisme_code) DO UPDATE SET actif = EXCLUDED.actif, modifie_par = EXCLUDED.modifie_par, modifie_le = now()
             RETURNING id",
        )
        .bind(Uuid::new_v4()).bind(etab).bind(code).bind(actif).bind(actor)
        .fetch_one(&mut *tx).await.map_err(ecriture)?;
        for v in &b.params {
            let p = x
                .params
                .iter()
                .find(|p| p.code == v.code)
                .expect("vérifié plus haut");
            let (ent, boo) = if p.type_valeur == "booleen" {
                (None, Some(v.valeur != 0))
            } else {
                (Some(v.valeur), None)
            };
            sqlx::query(
                "INSERT INTO ent_auto_reglage_param (id, etablissement_id, reglage_id, param_code, type, valeur_entier, valeur_booleen)
                 VALUES ($1, $2, $3, $4, $5, $6, $7)
                 ON CONFLICT (etablissement_id, reglage_id, param_code) DO UPDATE SET valeur_entier = EXCLUDED.valeur_entier, valeur_booleen = EXCLUDED.valeur_booleen, modifie_le = now()",
            )
            .bind(Uuid::new_v4()).bind(etab).bind(reglage).bind(p.code).bind(p.type_valeur).bind(ent).bind(boo)
            .execute(&mut *tx).await.map_err(ecriture)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Pour les consommateurs : l'automatisme est-il actif dans cet établissement ? (obligatoire = toujours oui.)
    pub async fn automatisme_actif(&self, etab: Uuid, code: &str) -> Result<bool, EntDbError> {
        let x = automatisme_declare(code).ok_or_else(introuvable)?;
        if x.mode == Mode::Obligatoire {
            return Ok(true);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a: Option<bool> = sqlx::query_scalar("SELECT actif FROM ent_auto_reglage WHERE etablissement_id = $1 AND automatisme_code = $2")
            .bind(etab).bind(code).fetch_optional(&mut *tx).await.map_err(db)?;
        Ok(a.unwrap_or(true))
    }

    /// Valeur d'un paramètre (réglée ou défaut déclaré).
    pub async fn automatisme_param(
        &self,
        etab: Uuid,
        code: &str,
        param: &str,
    ) -> Result<i32, EntDbError> {
        let x = automatisme_declare(code).ok_or_else(introuvable)?;
        let p = x
            .params
            .iter()
            .find(|p| p.code == param)
            .ok_or_else(introuvable)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (_, valeurs) = reglages_tx(&mut tx, etab).await?;
        Ok(valeurs
            .get(&(code.to_string(), param.to_string()))
            .copied()
            .unwrap_or(p.defaut))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogue_trie_borne_et_taches_declarees() {
        let codes: Vec<&str> = AUTOMATISMES.iter().map(|x| x.code).collect();
        let mut tries = codes.clone();
        tries.sort_unstable();
        tries.dedup();
        assert_eq!(codes, tries);
        for x in AUTOMATISMES {
            if let Some(t) = x.tache {
                assert!(
                    crate::auto_taches::tache_declaree(t).is_some(),
                    "{} : tâche {t} non déclarée",
                    x.code
                );
            }
            for p in x.params {
                assert!(
                    p.min <= p.defaut && p.defaut <= p.max,
                    "{}.{}",
                    x.code,
                    p.code
                );
            }
            // Un automatisme obligatoire n'a aucun paramètre réglable : il ne se règle pas.
            assert!(
                x.mode != Mode::Obligatoire || x.params.is_empty(),
                "{}",
                x.code
            );
        }
    }
}
