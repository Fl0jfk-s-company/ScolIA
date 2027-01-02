//! Socle 30 (assistant IA), lot CH4a : exécution d'une tâche **dans la requête**, porte de décision d'abord, orchestrateur pur ensuite, journal
//! de l'IA à chaque demande (refus compris). Les deux premières tâches sont déterministes (`assistant.etat`, `assistant.journal`) : elles
//! tournent même si le modèle est coupé, plafonné ou absent (R-CH25). Le fournisseur est nul tant que le lot CH8 n'a pas branché d'adaptateur.

use crate::ia_metiers::{euros, jj};
use crate::ia_journal::{
    ia_journal_ecrire, AlerteIa, CapaciteJournal, DecisionJournal, EntreeJournal,
};
use crate::internat_nuit::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use ent_ia::capacite::Capacite;
use ent_ia::fournisseur::FournisseurNul;
use ent_ia::orchestrateur::{
    executer_tache, ErreurCapacite, Executeur, Garde, Limites, Motif, Origine, VueCapacite,
    VueFuture,
};
use ent_ia::{Profil, Pseudonymiseur, Refus, Sensibilite};
use uuid::Uuid;

/// Réponse d'une tâche, sans aucun identifiant interne.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReponseTache {
    pub texte: String,
    pub avec_modele: bool,
    pub partielle: bool,
}

/// Lectures des tâches de l'assistant, pour la personne qui demande (la porte de décision a déjà été passée).
struct ExecTache<'a> {
    ent: &'a PgEnt,
    etab: Uuid,
    profil: Profil,
    acteur: Uuid,
    role: &'a str,
}

impl ExecTache<'_> {
    async fn lire_vue(&self, id: &'static str) -> Result<(String, u32), EntDbError> {
        if matches!(id, "notifications.a_faire.lire" | "portail.aujourdhui.lire") {
            return self.lire_portail(id).await;
        }
        if id == "notifications.bilan_matin.lire" {
            return self.lire_bilan_avis().await;
        }
        // Socle 38, EX16 : les lectures des examens passent par le service de leur écran (et ouvrent leur propre transaction).
        if id == "examens.plan.controler" {
            return self.ent.examens_ia_controle(self.etab, self.acteur, self.role).await;
        }
        if id == "examens.mesure.expliquer" {
            return self.ent.examens_ia_mesures(self.etab, self.acteur).await;
        }
        if id.starts_with("paiements.") {
            return self.lire_paiements(id).await;
        }
        // CH6a : même périmètre que les écrans, jamais celui du modèle. Lu avant d'ouvrir la transaction (une connexion à la fois).
        let perimetre = if id == "structure.classe.lire" {
            self.ent
                .classes_dans_perimetre(self.etab, self.acteur, self.role)
                .await?
        } else {
            None
        };
        let mut tx = TenantTx::begin(self.ent.pool(), self.etab)
            .await
            .map_err(db)?;
        let vue = match id {
            "assistant.etat.lire" => lire_etat(&mut tx, self.etab, self.profil).await?,
            "assistant.journal.resumer" => resumer_journal(&mut tx, self.etab).await?,
            "structure.classe.lire" => lire_classes(&mut tx, self.etab, perimetre).await?,
            _ => return Err(EntDbError::Forbidden),
        };
        tx.commit().await.map_err(db)?;
        Ok(vue)
    }

    /// Socle 8 : le bilan du matin, lu par les mêmes services que l'écran de la vie scolaire. Des nombres seulement.
    async fn lire_bilan_avis(&self) -> Result<(String, u32), EntDbError> {
        let b = self
            .ent
            .ntf_bilan_matin_for_actor(self.etab, self.acteur, self.role)
            .await?;
        let a_appeler = self
            .ent
            .ntf_a_prevenir_for_actor(self.etab, self.acteur, self.role)
            .await?
            .len();
        Ok((
            format!(
                "Aujourd'hui : {} destinataire(s) prévenu(s), {} ont ouvert, {} à vérifier, {} non joint(s). {a_appeler} à prévenir autrement.",
                b.prevenues, b.lues, b.a_verifier, b.non_jointes
            ),
            1,
        ))
    }

    /// Socle 25, lot P12 : les trois lectures de paiement, par les mêmes services que les écrans (mêmes droits). Aucun
    /// IBAN, aucun libellé de relevé (texte venu de la banque), aucun motif interne.
    async fn lire_paiements(&self, id: &str) -> Result<(String, u32), EntDbError> {
        let (etab, acteur, role) = (self.etab, self.acteur, self.role);
        let (titre, lignes, vide): (&str, Vec<String>, &str) = match id {
            "paiements.expliquer_rejet" if self.profil == Profil::Responsable => (
                "Vos prélèvements refusés ou rendus :",
                self.ent
                    .incidents_famille_for_actor(etab, acteur, role)
                    .await?
                    .into_iter()
                    .take(10)
                    .map(|i| {
                        format!(
                            "{} du {} : {}. {}",
                            euros(i.montant_centimes),
                            jj(i.date_reglement),
                            i.libelle_motif,
                            i.explication
                        )
                    })
                    .collect(),
                "Aucun prélèvement refusé.",
            ),
            "paiements.expliquer_rejet" => (
                "Derniers rejets et retours :",
                self.ent
                    .rtransactions_for_actor(etab, acteur, role, None, None)
                    .await?
                    .into_iter()
                    .take(20)
                    .map(|r| {
                        format!(
                            "{}, {} du {} : {} ({})",
                            r.foyer,
                            euros(r.montant_centimes),
                            jj(r.date_reglement),
                            r.libelle_motif,
                            r.code_motif
                        )
                    })
                    .collect(),
                "Aucun rejet.",
            ),
            "paiements.suggerer_identification" => (
                "Opérations à identifier, avec les rapprochements possibles (rien n'est imputé) :",
                self.ent
                    .exceptions_for_actor(etab, acteur, role, None)
                    .await?
                    .into_iter()
                    .filter(|e| !e.suggestions.is_empty())
                    .take(20)
                    .map(|e| {
                        let pistes: Vec<String> = e
                            .suggestions
                            .iter()
                            .take(3)
                            .map(|s| format!("{} ({}, {})", s.libelle, euros(s.montant_centimes), s.raison))
                            .collect();
                        format!(
                            "{} du {} : {}",
                            euros(e.ligne.montant_centimes),
                            jj(e.ligne.date_operation),
                            pistes.join(" ; ")
                        )
                    })
                    .collect(),
                "Aucune opération n'a de rapprochement à proposer.",
            ),
            "paiements.resume_file" => {
                let (rejets, contestations) = self.ent.rtransactions_a_traiter_for_actor(etab, acteur, role).await?;
                let exceptions = self.ent.exceptions_for_actor(etab, acteur, role, None).await?;
                let impayes = self.ent.tableau_impayes_for_actor(etab, acteur, role).await?;
                let mut lignes = vec![
                    format!("Rejets et retours dont la facture reste à régler : {rejets}"),
                    format!("Contestations encore ouvertes : {contestations}"),
                ];
                lignes.extend(resume_exceptions(exceptions.iter().map(|e| e.raison.as_str())));
                lignes.extend(impayes.tranches.into_iter().map(|t| match (t.nb_foyers, t.total_centimes) {
                    (Some(n), Some(c)) => format!("Impayés {} : {n} foyer(s), {}", t.libelle, euros(c)),
                    _ => format!("Impayés {} : masqué (trop peu de foyers)", t.libelle),
                }));
                ("La file de la comptabilité :", lignes, "Rien à traiter.")
            }
            _ => return Err(EntDbError::Forbidden),
        };
        let n = u32::try_from(lignes.len()).unwrap_or(u32::MAX);
        let texte = if lignes.is_empty() {
            vide.to_string()
        } else {
            format!("{titre}\n{}", lignes.join("\n"))
        };
        Ok((texte, n.max(1)))
    }

    /// Socle 29, lot P13 : l'accueil de la personne, lu par le **même service** que son écran, sans modèle. Celui qui a
    /// retiré son accueil de l'assistant garde son écran ; l'assistant, lui, ne lit plus rien.
    async fn lire_portail(&self, id: &str) -> Result<(String, u32), EntDbError> {
        if self.ent.portail_ia_exclue(self.etab, self.acteur).await? {
            return Ok((
                "Vous avez retiré votre accueil de l'assistant. Vous pouvez changer cela dans « Mon accueil ».".into(),
                1,
            ));
        }
        let mut r = self
            .ent
            .portail_resume(self.etab, self.acteur, self.role, PgEnt::maintenant_local())
            .await?;
        if id == "notifications.a_faire.lire" {
            r.phrases.clear();
        } else {
            r.etapes.truncate(3);
        }
        let lignes = u32::try_from(r.phrases.len() + r.etapes.len()).unwrap_or(u32::MAX);
        Ok((ent_types::portail_perso::texte_resume(&r), lignes.max(1)))
    }
}

impl Executeur for ExecTache<'_> {
    fn lire<'a>(&'a self, capacite: &'static Capacite) -> VueFuture<'a> {
        Box::pin(async move {
            match self.lire_vue(capacite.id).await {
                Ok((texte, lignes)) => Ok(VueCapacite {
                    capacite: capacite.id,
                    texte,
                    lignes,
                    tronquee: false,
                }),
                Err(_) => Err(ErreurCapacite::Indisponible),
            }
        })
    }
}

fn refus_journal(r: Refus) -> DecisionJournal {
    match r {
        Refus::IaDesactivee => DecisionJournal::Coupe,
        Refus::DroitAbsent(_)
        | Refus::ProfilNonPrevu
        | Refus::TacheFermee
        | Refus::FormationRequise => DecisionJournal::RefuseDroit,
        Refus::ModeleIndisponible => DecisionJournal::Indisponible,
    }
}

impl PgEnt {
    /// Exécute une tâche pour la personne. Tout refus rend le **même** `Forbidden` neutre (on ne dit pas pourquoi), après avoir écrit une ligne
    /// de journal. Le texte de la demande n'existe pas : une tâche typée n'a pas de question libre.
    pub async fn ia_tache_executer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        tache_code: &str,
    ) -> Result<ReponseTache, EntDbError> {
        let tache = ent_ia::tache(tache_code).ok_or(EntDbError::Forbidden)?;
        let profil = if matches!(role, "parent" | "eleve") {
            Profil::Responsable
        } else {
            Profil::Personnel
        };
        let decision = self
            .ia_decider(etab, acteur, role, profil, tache.code)
            .await?;
        let decision = match decision {
            Ok(d) => d,
            Err(r) => {
                let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
                ia_journal_ecrire(
                    &mut tx,
                    etab,
                    &EntreeJournal::simple(acteur, profil, tache.code, refus_journal(r)),
                )
                .await?;
                tx.commit().await.map_err(db)?;
                return Err(EntDbError::Forbidden);
            }
        };
        let debut = std::time::Instant::now();
        let exec = ExecTache {
            ent: self,
            etab,
            profil,
            acteur,
            role,
        };
        let pseudo = Pseudonymiseur::new();
        let nonce = Uuid::new_v4().simple().to_string();
        let sortie = executer_tache(
            &Limites::default(),
            tache,
            &decision,
            "",
            &Garde {
                pseudo: &pseudo,
                nonce: &nonce,
            },
            &exec,
            &FournisseurNul,
        )
        .await;
        let Some(texte) = sortie.reponse.clone() else {
            return Err(EntDbError::Domain(
                domain_eleve::DomainError::Infrastructure,
            ));
        };
        let mut e = EntreeJournal::simple(
            acteur,
            profil,
            tache.code,
            if sortie.partielle {
                DecisionJournal::Partielle
            } else {
                DecisionJournal::Autorise
            },
        );
        e.avec_modele = sortie.origine == Origine::Modele;
        e.jetons_entree = sortie.jetons_entree;
        e.jetons_sortie = sortie.jetons_sortie;
        e.duree_ms = u32::try_from(debut.elapsed().as_millis()).unwrap_or(u32::MAX);
        e.capacites = sortie
            .capacites_appelees
            .iter()
            .map(|id| CapaciteJournal {
                capacite_id: id,
                decision: DecisionJournal::Autorise,
                nb_resultats: 1,
                cible: None,
            })
            .collect();
        e.donnees = vec![(Sensibilite::C0, sortie.capacites_appelees.len() as u32)];
        e.alertes = sortie
            .motifs
            .iter()
            .filter_map(|m| match m {
                Motif::InstructionDetectee => Some(AlerteIa::InjectionSuspectee),
                Motif::SortieRejetee => Some(AlerteIa::SortieRejetee),
                Motif::BudgetCapacites | Motif::Duree => Some(AlerteIa::BudgetDepasse),
                Motif::ModeleIndisponible => Some(AlerteIa::FournisseurIndisponible),
                _ => None,
            })
            .collect();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        ia_journal_ecrire(&mut tx, etab, &e).await?;
        tx.commit().await.map_err(db)?;
        Ok(ReponseTache {
            texte,
            avec_modele: e.avec_modele,
            partielle: sortie.partielle,
        })
    }
}

async fn lire_etat(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    profil: Profil,
) -> Result<(String, u32), EntDbError> {
    let actif: Option<bool> =
        sqlx::query_scalar("SELECT actif FROM ent_ia_reglage WHERE etablissement_id = $1")
            .bind(etab)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?;
    let ouvertes: Vec<String> = sqlx::query_scalar(
        "SELECT tache_code FROM ent_ia_tache_ouverte WHERE etablissement_id = $1 AND profil = $2 AND ouverte ORDER BY tache_code",
    )
    .bind(etab)
    .bind(profil.code())
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let ouvertes: Vec<String> = ouvertes
        .into_iter()
        .filter(|c| ent_ia::tache(c).is_some())
        .collect();
    let etat = if actif == Some(true) {
        "L'assistant est actif dans votre établissement."
    } else {
        "L'assistant est coupé dans votre établissement."
    };
    let texte = if ouvertes.is_empty() {
        format!("{etat} Aucune tâche supplémentaire n'est ouverte pour votre profil : seules les tâches sans modèle sont disponibles.")
    } else {
        format!(
            "{etat} Tâches ouvertes pour votre profil : {}.",
            ouvertes.join(", ")
        )
    };
    Ok((texte, 1))
}

async fn resumer_journal(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
) -> Result<(String, u32), EntDbError> {
    let lignes: Vec<(String, bool, i64)> = sqlx::query_as(
        "SELECT tache_code, avec_modele, count(*) FROM ent_ia_journal
          WHERE etablissement_id = $1 AND created_at >= now() - interval '7 days'
          GROUP BY tache_code, avec_modele ORDER BY tache_code, avec_modele",
    )
    .bind(etab)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let refus: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_ia_journal WHERE etablissement_id = $1 AND created_at >= now() - interval '7 days' AND decision <> 'autorise'",
    )
    .bind(etab)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if lignes.is_empty() {
        return Ok((
            "Aucune demande à l'assistant sur les 7 derniers jours.".to_owned(),
            0,
        ));
    }
    let total: i64 = lignes.iter().map(|(_, _, n)| n).sum();
    let detail: Vec<String> = lignes
        .iter()
        .map(|(t, m, n)| {
            format!(
                "{t} : {n} ({})",
                if *m { "avec modèle" } else { "sans modèle" }
            )
        })
        .collect();
    Ok((format!("Sur les 7 derniers jours : {total} demande(s), dont {refus} refusée(s) ou coupée(s). {}.", detail.join(" ; ")), lignes.len() as u32))
}

/// Classes et effectifs (socle 5), **dans le périmètre de la personne** : `None` = aucune restriction, sinon seulement ces classes.
/// Un élève sorti, archivé ou absorbé par une fusion ne compte pas. Aucune liste nominative. Volume borné par le registre (100).
async fn lire_classes(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    perimetre: Option<std::collections::HashSet<String>>,
) -> Result<(String, u32), EntDbError> {
    let mut lignes: Vec<(String, i64)> = sqlx::query_as(
        "SELECT classe, count(*)::bigint FROM ent_eleve
          WHERE etablissement_id = $1 AND btrim(classe) <> '' AND fusionne_dans IS NULL
            AND COALESCE(statut, 'scolarise') NOT IN ('sorti', 'archive')
          GROUP BY classe ORDER BY classe LIMIT 500",
    )
    .bind(etab)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    if let Some(p) = &perimetre {
        lignes.retain(|(c, _)| p.contains(c));
    }
    lignes.truncate(100);
    if lignes.is_empty() {
        return Ok(("Aucune classe dans votre périmètre.".to_owned(), 0));
    }
    let detail: Vec<String> = lignes.iter().map(|(c, n)| format!("{c} : {n} élève(s)")).collect();
    Ok((format!("Classes de votre périmètre : {}.", detail.join(" ; ")), lignes.len() as u32))
}

/// La liste du rapprochement s'arrête à 500 : au-delà, les nombres ne sont que des minimums.
fn resume_exceptions<'a>(raisons: impl Iterator<Item = &'a str>) -> Vec<String> {
    let (pretes, autres): (Vec<&str>, Vec<&str>) = raisons.partition(|r| *r == "a_rapprocher");
    let coupee = if pretes.len() + autres.len() >= 500 { "au moins " } else { "" };
    vec![
        format!("Opérations bancaires à identifier : {coupee}{}", autres.len()),
        format!("Opérations prêtes à rapprocher : {coupee}{}", pretes.len()),
    ]
}

#[cfg(test)]
mod tests_resume_file {
    use super::resume_exceptions;

    #[test]
    fn les_certaines_sont_comptees_a_part_et_la_coupure_est_dite() {
        let r = resume_exceptions(["ambigu", "a_rapprocher", "credit_inconnu"].into_iter());
        assert_eq!(r, ["Opérations bancaires à identifier : 2", "Opérations prêtes à rapprocher : 1"]);
        let r = resume_exceptions(std::iter::repeat_n("ambigu", 500));
        assert_eq!(r[0], "Opérations bancaires à identifier : au moins 500");
    }
}
