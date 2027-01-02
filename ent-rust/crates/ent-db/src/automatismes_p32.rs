//! Automatismes du quotidien (relevé « équilibre » du 23/12 : EQ052, EQ099, EQ106, EQ108, EQ118, EQ129, EQ139).
//!
//! Un seul passage par établissement, idempotent : chaque automatisme a sa case sur la page des réglages, cochée par
//! défaut, et ne fait que préparer ou prévenir ; tout reste corrigeable à la main.

use chrono::{NaiveDate, Utc};
use ent_auth::Action;
use uuid::Uuid;

use crate::notif_modules::{notifier_comptes, Avis};
use crate::ref_commun::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::{etablissements_systeme, ContexteSysteme, TenantTx};

/// Ce qu'un passage a fait, pour le journal.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct BilanP32 {
    pub rappels_signature: usize,
    pub rappels_lecture: usize,
    pub epreuves_mises_a_jour: usize,
    pub majorites: usize,
    pub versements_bourse: usize,
    pub suivis_orientation: usize,
    pub periodes_paie: usize,
}

impl BilanP32 {
    pub fn total(&self) -> usize {
        self.rappels_signature
            + self.rappels_lecture
            + self.epreuves_mises_a_jour
            + self.majorites
            + self.versements_bourse
            + self.suivis_orientation
            + self.periodes_paie
    }
}

impl PgEnt {
    async fn p32_actif(&self, etab: Uuid, cle: &str) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        crate::structure_etab::structure::booleen(&mut tx, etab, cle).await
    }

    /// Comptes qui ont le droit demandé.
    async fn p32_porteurs(&self, etab: Uuid, action: Action) -> Result<Vec<Uuid>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let comptes = self.porteurs_du_droit_conn(&mut tx, etab, action).await?;
        tx.commit().await.map_err(db)?;
        Ok(comptes)
    }

    /// Une personne (compte et rôle) au nom de qui faire un geste automatique : elle en a le droit.
    pub(crate) async fn acteur_du_droit(&self, etab: Uuid, action: Action) -> Result<Option<(Uuid, String)>, EntDbError> {
        let mut comptes = self.p32_porteurs(etab, action).await?;
        comptes.sort();
        for compte in comptes {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let roles: Vec<String> = sqlx::query_scalar(
                "SELECT role FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2 AND role NOT IN ('parent', 'eleve') ORDER BY role",
            )
            .bind(etab)
            .bind(compte)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            tx.commit().await.map_err(db)?;
            for role in roles {
                if self.a_action_etablissement(etab, compte, &role, action).await? {
                    return Ok(Some((compte, role)));
                }
            }
        }
        Ok(None)
    }

    /// EQ106 : un rappel à chaque signataire encore attendu, sept jours avant l'échéance.
    pub async fn p32_rappels_signature(&self, etab: Uuid, jour: NaiveDate) -> Result<usize, EntDbError> {
        if !self.p32_actif(etab, "documents.rappel_signature").await? {
            return Ok(0);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let attendus: Vec<(Uuid, Uuid, NaiveDate, Uuid)> = sqlx::query_as(
            "SELECT s.id, c.document_id, c.echeance, x.user_id
               FROM ent_doc_circuit c
               JOIN ent_doc_signataire s ON s.etablissement_id = c.etablissement_id AND s.circuit_id = c.id AND s.etat = 'invite'
               JOIN LATERAL (
                     SELECT p.user_id FROM ent_personne p WHERE p.etablissement_id = s.etablissement_id AND p.id = s.personne_id
                     UNION ALL
                     SELECT p.user_id FROM ent_agent a JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
                      WHERE a.etablissement_id = s.etablissement_id AND a.id = s.agent_id
                     UNION ALL
                     SELECT ec.user_id FROM ent_eleve_compte ec WHERE ec.etablissement_id = s.etablissement_id AND ec.eleve_id = s.eleve_id
               ) x ON x.user_id IS NOT NULL
              WHERE c.etablissement_id = $1 AND c.etat = 'ouvert' AND c.echeance BETWEEN $2 AND $2 + 7",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut n = 0;
        for (signataire, document, echeance, compte) in attendus {
            let corps = format!("Un document attend votre signature avant le {}.", echeance.format("%d/%m/%Y"));
            n += notifier_comptes(
                &mut tx,
                &Avis {
                    etablissement_id: etab,
                    kind: "documents.signature_rappel",
                    titre: "Signature à faire",
                    corps: &corps,
                    eleve_id: None,
                    objet_id: document,
                    cle: format!("signature_rappel:{signataire}:{echeance}"),
                },
                &[compte],
            )
            .await?
            .min(1);
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    /// EQ108 : deux jours avant l'échéance de prise de connaissance, puis le lendemain, l'auteur est averti des
    /// non-lecteurs ; il décide de relancer.
    pub async fn p32_rappels_lecture(&self, etab: Uuid, jour: NaiveDate) -> Result<usize, EntDbError> {
        if !self.p32_actif(etab, "publications.rappel_auteur_lecture").await? {
            return Ok(0);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let dues: Vec<(Uuid, Uuid, NaiveDate)> = sqlx::query_as(
            "SELECT id, auteur_user_id, prise_connaissance_echeance FROM ent_pub_publication
              WHERE etablissement_id = $1 AND statut = 'publiee' AND prise_connaissance_requise
                AND prise_connaissance_echeance IN ($2 + 2, $2 - 1)",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut n = 0;
        for (publication, auteur, echeance) in dues {
            let manquants = crate::publications_an3::cibles_relance(&mut tx, etab, publication, true).await?.len();
            if manquants == 0 {
                continue;
            }
            let corps = format!(
                "Prise de connaissance attendue le {} : {manquants} personne(s) ne l'ont pas encore faite. La relance se fait depuis le suivi de la publication.",
                echeance.format("%d/%m/%Y")
            );
            notifier_comptes(
                &mut tx,
                &Avis {
                    etablissement_id: etab,
                    kind: "publications.non_lecteurs",
                    titre: "Des familles n'ont pas lu",
                    corps: &corps,
                    eleve_id: None,
                    objet_id: publication,
                    cle: format!("non_lecteurs:{publication}:{jour}"),
                },
                &[auteur],
            )
            .await?;
            n += 1;
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    /// EQ129 : les listes de candidats des épreuves à venir suivent les arrivées, départs et changements de classe ;
    /// l'organisateur est averti de ce qui a changé.
    pub async fn p32_candidats(&self, etab: Uuid, jour: NaiveDate) -> Result<usize, EntDbError> {
        if !self.p32_actif(etab, "examens.recalcul_candidats_auto").await? {
            return Ok(0);
        }
        let organisateurs = self.p32_porteurs(etab, Action::ExamensSessionGerer).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let epreuves: Vec<Uuid> = sqlx::query_scalar(
            // Seules les épreuves dont les candidats viennent d'un public : ailleurs (CCF de BTS, liste posée par un
            // autre module), un recalcul les retirerait tous.
            "SELECT x.id FROM ent_exa_epreuve x
              WHERE x.etablissement_id = $1 AND x.etat = 'prevue' AND x.debut > now()
                AND EXISTS (SELECT 1 FROM ent_exa_epreuve_public p WHERE p.etablissement_id = x.etablissement_id AND p.epreuve_id = x.id)
                AND NOT EXISTS (SELECT 1 FROM ent_bts_exa_epreuve b WHERE b.etablissement_id = x.etablissement_id AND b.exa_epreuve_id = x.id)
              ORDER BY x.debut",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut n = 0;
        for epreuve in epreuves {
            let (ajoutes, retires) = crate::examens_ex2::recalculer_candidats(&mut tx, etab, epreuve).await?;
            if ajoutes + retires == 0 {
                continue;
            }
            n += 1;
            let corps = format!("Liste des candidats mise à jour : {ajoutes} ajouté(s), {retires} retiré(s).");
            notifier_comptes(
                &mut tx,
                &Avis {
                    etablissement_id: etab,
                    kind: "examens.candidats_mis_a_jour",
                    titre: "Candidats d'une épreuve",
                    corps: &corps,
                    eleve_id: None,
                    objet_id: epreuve,
                    cle: format!("candidats:{epreuve}:{jour}"),
                },
                &organisateurs,
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    /// EQ118 : à l'approche des 18 ans, le secrétariat reçoit la liste des points à revoir (sans date de naissance).
    pub async fn p32_majorites(&self, etab: Uuid, jour: NaiveDate) -> Result<usize, EntDbError> {
        if !self.p32_actif(etab, "eleves.tache_majorite").await? {
            return Ok(0);
        }
        let secretariat = self.p32_porteurs(etab, Action::ElevesScolariteGerer).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let proches: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT e.id, e.prenom, e.nom FROM ent_eleve_majorite_evenement m
               JOIN ent_eleve e ON e.etablissement_id = m.etablissement_id AND e.id = m.eleve_id
              WHERE m.etablissement_id = $1 AND m.sorte = 'proche' AND m.publie AND m.majorite_le >= $2 AND e.status = 'actif'",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut n = 0;
        for (eleve, prenom, nom) in proches {
            let corps = format!(
                "{prenom} {nom} sera bientôt majeur(e) : revoir le payeur, les contacts d'urgence, l'accès des parents et les documents à signer par l'élève."
            );
            let envois = notifier_comptes(
                &mut tx,
                &Avis {
                    etablissement_id: etab,
                    kind: "eleves.majorite_a_preparer",
                    titre: "Majorité à préparer",
                    corps: &corps,
                    eleve_id: Some(eleve),
                    objet_id: eleve,
                    cle: format!("majorite_a_preparer:{eleve}"),
                },
                &secretariat,
            )
            .await?;
            n += envois.min(1);
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    /// EQ099 : les trois versements d'une bourse versée à la famille sont prévus dès l'accord.
    pub async fn p32_versements_bourse(&self, etab: Uuid) -> Result<usize, EntDbError> {
        if !self.p32_actif(etab, "bourses.versements_auto").await? {
            return Ok(0);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let dossiers: Vec<Uuid> = sqlx::query_scalar(
            "SELECT d.id FROM brs_dossier d
              WHERE d.etablissement_id = $1 AND d.statut = 'accordee' AND d.mode_versement = 'famille' AND d.montant_annuel_centimes > 0
                AND NOT EXISTS (SELECT 1 FROM brs_echeance e WHERE e.etablissement_id = d.etablissement_id AND e.dossier_id = d.id)",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        if dossiers.is_empty() {
            return Ok(0);
        }
        let Some((acteur, role)) = self.acteur_du_droit(etab, Action::BoursesGerer).await? else {
            return Ok(0);
        };
        let mut n = 0;
        for dossier in dossiers {
            match self.bourses_echeances_generer_for_actor(etab, acteur, &role, dossier).await {
                Ok(_) => n += 1,
                Err(e) => tracing::warn!(%etab, %dossier, "versements de bourse : {e}"),
            }
        }
        Ok(n)
    }

    /// EQ139 : une fois la date de contrôle atteinte, la liste des élèves sans solution se tient à jour seule.
    pub async fn p32_sans_solution(&self, etab: Uuid) -> Result<usize, EntDbError> {
        if !self.p32_actif(etab, "orientation.sans_solution_auto").await? {
            return Ok(0);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let atteinte: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_ori_parametre_annee p
                              JOIN ent_annee_scolaire a ON a.etablissement_id = p.etablissement_id AND a.id = p.annee_id
                             WHERE p.etablissement_id = $1 AND p.date_controle_sans_solution <= ent_aujourdhui_etab($1)
                               AND ent_aujourdhui_etab($1) BETWEEN a.date_debut AND a.date_fin)",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        if !atteinte {
            return Ok(0);
        }
        let Some((acteur, role)) = self.acteur_du_droit(etab, Action::OrientationGerer).await? else {
            return Ok(0);
        };
        let c = self.orientation_sans_solution_calculer_for_actor(etab, acteur, &role).await?;
        Ok((c.ouverts_affelnet + c.ouverts_parcoursup) as usize)
    }

    /// EQ052 : tant que le mois n'est pas arrêté, il est ouvert et les faits validés sont repris.
    pub async fn p32_paie(&self, etab: Uuid, jour: NaiveDate) -> Result<usize, EntDbError> {
        if !self.p32_actif(etab, "paie.preparation_auto").await? {
            return Ok(0);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let employeurs: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM ent_rh_employeur WHERE etablissement_id = $1")
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        if employeurs.is_empty() {
            return Ok(0);
        }
        let Some((acteur, role)) = self.acteur_du_droit(etab, Action::PaieVariablesGerer).await? else {
            return Ok(0);
        };
        let mois = crate::paie_rh4::premier_du_mois(jour);
        let mut n = 0;
        for employeur in employeurs {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let periode: Option<(Uuid, String)> = sqlx::query_as(
                "SELECT id, etat FROM ent_rh_periode WHERE etablissement_id = $1 AND employeur_id = $2 AND mois = $3",
            )
            .bind(etab)
            .bind(employeur)
            .bind(mois)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            tx.commit().await.map_err(db)?;
            let periode = match periode {
                Some((_, etat)) if etat != "ouverte" => continue,
                Some((id, _)) => id,
                None => {
                    self.rh_ouvrir_periode_a(etab, acteur, &role, &ent_types::paie_rh::OuvrirPeriodeBody { employeur_id: employeur, mois }, Utc::now())
                        .await?
                        .id
                }
            };
            if let Err(e) = self.rh_importer_variables_a(etab, acteur, &role, periode, Utc::now()).await {
                tracing::warn!(%etab, "préparation de la paie : {e}");
                continue;
            }
            n += 1;
        }
        Ok(n)
    }

    /// Passage complet d'un établissement ; un automatisme en échec n'arrête pas les autres.
    pub async fn automatismes_p32_etab(&self, etab: Uuid) -> Result<BilanP32, EntDbError> {
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut b = BilanP32::default();
        macro_rules! passe {
            ($champ:ident, $appel:expr) => {
                match $appel.await {
                    Ok(n) => b.$champ = n,
                    Err(e) => tracing::warn!(%etab, "automatismes ({}) : {e}", stringify!($champ)),
                }
            };
        }
        passe!(rappels_signature, self.p32_rappels_signature(etab, jour));
        passe!(rappels_lecture, self.p32_rappels_lecture(etab, jour));
        passe!(epreuves_mises_a_jour, self.p32_candidats(etab, jour));
        passe!(majorites, self.p32_majorites(etab, jour));
        passe!(versements_bourse, self.p32_versements_bourse(etab));
        passe!(suivis_orientation, self.p32_sans_solution(etab));
        passe!(periodes_paie, self.p32_paie(etab, jour));
        Ok(b)
    }

    pub async fn automatismes_p32_tache(&self) -> Result<usize, EntDbError> {
        let borne = crate::service::etablissements_du_test();
        let mut total = 0;
        for etab in etablissements_systeme(self.pool(), ContexteSysteme::JobPlanifie("automatismes_p32"))
            .await
            .map_err(db)?
        {
            if borne.as_ref().is_some_and(|b| !b.contains(&etab)) {
                continue;
            }
            match self.automatismes_p32_etab(etab).await {
                Ok(b) => total += b.total(),
                Err(e) => tracing::warn!(%etab, "automatismes du quotidien : {e}"),
            }
        }
        Ok(total)
    }
}
