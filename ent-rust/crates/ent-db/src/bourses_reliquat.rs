//! Socle 26, lot B4 : **reliquat** d'une bourse en déduction supérieure à la restauration et à l'internat facturés (R-F14 :
//! l'excédent n'est jamais imputé sur la scolarité, il revient à la famille). La comptabilité le porte en crédit
//! « excédent de bourse », une fois l'année facturée ; le socle 25 sait ensuite l'imputer ou le rembourser.

use chrono::NaiveDate;
use ent_types::paiements_recouvrement::CreerCreditBody;
use serde::Serialize;
use uuid::Uuid;

use crate::finances::{
    aujourd_hui, bourses_remplacees_deduites, conflit, db, depuis_pour_facturer, invalide,
    params_tx,
};
use crate::service::{EntDbError, PgEnt};

#[derive(Debug, Clone, Serialize)]
pub struct ReliquatVue {
    pub dossier_id: Uuid,
    pub eleve: String,
    pub accorde_centimes: i64,
    pub deduit_centimes: i64,
    pub deja_credite_centimes: i64,
    pub reliquat_centimes: i64,
    /// Foyer qui a reçu la déduction ; absent si le crédit se saisit à la main.
    pub foyer_id: Option<Uuid>,
    /// Pourquoi le crédit ne se porte pas tout seul : la comptabilité fixe alors elle-même le montant et le bénéficiaire.
    pub a_la_main: Option<&'static str>,
}

/// Le reliquat n'est sûr que pour une année entière, un seul foyer et un seul dossier : ailleurs, la facture a déduit au
/// prorata ou au titre d'un dossier remplacé, et la différence avec l'accord annuel n'est pas due telle quelle.
fn cas_a_la_main(
    foyers: usize,
    annee_entiere: bool,
    dossier_remplace: bool,
) -> Option<&'static str> {
    if !annee_entiere {
        Some("Élève arrivé ou parti en cours d'année : la bourse ne couvre pas toute l'année.")
    } else if dossier_remplace {
        Some("Un autre dossier de bourse a déjà été déduit cette année.")
    } else if foyers != 1 {
        Some("Plusieurs foyers ou aucune déduction : choisissez le bénéficiaire.")
    } else {
        None
    }
}

/// L'année « 2030-2031 » est entièrement facturée à partir du 1er juillet 2031.
fn annee_close(annee: &str, jour: NaiveDate) -> bool {
    annee
        .split('-')
        .nth(1)
        .and_then(|a| a.parse::<i32>().ok())
        .and_then(|a| NaiveDate::from_ymd_opt(a, 7, 1))
        .is_some_and(|j| jour >= j)
}

fn marque(dossier: Uuid) -> String {
    format!("Reliquat de bourse, dossier {dossier}")
}

impl PgEnt {
    pub async fn bourses_reliquats_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        annee: &str,
    ) -> Result<Vec<ReliquatVue>, EntDbError> {
        self.fin_exiger(etab, actor, role, ent_auth::Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let cal = params_tx(&mut tx, etab)
            .await?
            .calendrier(annee)
            .ok_or_else(|| invalide("année scolaire attendue, par exemple 2030-2031"))?;
        type Ligne = (
            Uuid,
            Uuid,
            Option<NaiveDate>,
            Option<String>,
            Option<String>,
            i64,
            i64,
            i64,
            Vec<Uuid>,
        );
        let lignes: Vec<Ligne> = sqlx::query_as(
            "WITH l AS (
                SELECT f.foyer_id, l.eleve_id, (l.quantite::bigint * l.montant_unitaire_centimes) AS montant,
                       CASE WHEN l.source_cle LIKE 'bourse:replafonnage:%' THEN o.source_cle ELSE l.source_cle END AS cle
                  FROM ent_fac_ligne l
                  JOIN ent_fac_facture f ON f.etablissement_id = l.etablissement_id AND f.id = l.facture_id
                  LEFT JOIN ent_fac_ligne o ON o.etablissement_id = l.etablissement_id AND o.id = l.ligne_origine_id
                 WHERE l.etablissement_id = $1 AND f.statut <> 'brouillon')
             SELECT d.id, d.eleve_id, e.date_sortie, e.prenom, e.nom, d.montant_annuel_centimes,
                    GREATEST(-COALESCE(sum(l.montant), 0), 0)::bigint,
                    COALESCE((SELECT sum(c.montant_centimes) FROM ent_pay_credit c
                               WHERE c.etablissement_id = d.etablissement_id AND c.origine = 'excedent_bourse'
                                 AND c.motif LIKE '%' || d.id::text), 0)::bigint,
                    COALESCE(array_agg(DISTINCT l.foyer_id) FILTER (WHERE l.foyer_id IS NOT NULL), '{}')
               FROM brs_dossier d
               JOIN brs_campagne c ON c.etablissement_id = d.etablissement_id AND c.id = d.campagne_id
               LEFT JOIN ent_eleve e ON e.etablissement_id = d.etablissement_id AND e.id = d.eleve_id
               LEFT JOIN l ON l.eleve_id = d.eleve_id AND l.cle LIKE '%:bourse:' || d.id::text || ':%'
              WHERE d.etablissement_id = $1 AND c.annee_scolaire = $2 AND d.statut = 'accordee' AND d.mode_versement = 'deduction'
              GROUP BY d.id, d.etablissement_id, d.eleve_id, e.date_sortie, e.prenom, e.nom, d.montant_annuel_centimes
              ORDER BY e.nom, e.prenom",
        )
        .bind(etab)
        .bind(annee)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut vues = Vec::new();
        for (dossier_id, eleve_id, sortie, prenom, nom, accorde, deduit, credite, foyers) in lignes
        {
            let reliquat = (accorde - deduit - credite).max(0);
            if reliquat == 0 && credite == 0 {
                continue;
            }
            let entree = depuis_pour_facturer(&mut tx, etab, annee, eleve_id).await?;
            let annee_entiere = entree.is_none_or(|d| cal.mois_dus_depuis(d) == cal.nb_mois)
                && sortie.is_none_or(|d| cal.mois_dus_jusqu_a(d) == cal.nb_mois);
            let remplace = !bourses_remplacees_deduites(
                &mut tx,
                etab,
                &format!("annuel:{annee}"),
                eleve_id,
                &[dossier_id],
            )
            .await?
            .values()
            .all(|m| *m == 0);
            let a_la_main = cas_a_la_main(foyers.len(), annee_entiere, remplace);
            vues.push(ReliquatVue {
                dossier_id,
                eleve: format!("{} {}", prenom.unwrap_or_default(), nom.unwrap_or_default())
                    .trim()
                    .to_string(),
                accorde_centimes: accorde,
                deduit_centimes: deduit,
                deja_credite_centimes: credite,
                reliquat_centimes: reliquat,
                foyer_id: a_la_main.is_none().then(|| foyers[0]),
                a_la_main,
            });
        }
        tx.commit().await.map_err(db)?;
        Ok(vues)
    }

    pub async fn bourses_reliquat_crediter_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        annee: &str,
        dossier: Uuid,
    ) -> Result<Vec<ReliquatVue>, EntDbError> {
        self.bourses_reliquat_crediter_au(etab, actor, role, annee, dossier, aujourd_hui())
            .await
    }

    pub(crate) async fn bourses_reliquat_crediter_au(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        annee: &str,
        dossier: Uuid,
        jour: NaiveDate,
    ) -> Result<Vec<ReliquatVue>, EntDbError> {
        self.fin_exiger(etab, actor, role, ent_auth::Action::FacturationGerer)
            .await?;
        if !annee_close(annee, jour) {
            return Err(conflit(
                "le reliquat se porte en crédit une fois l'année facturée (à partir de juillet)",
            ));
        }
        let r = self
            .bourses_reliquats_for_actor(etab, actor, role, annee)
            .await?
            .into_iter()
            .find(|r| r.dossier_id == dossier && r.reliquat_centimes > 0)
            .ok_or_else(|| conflit("aucun reliquat à porter pour ce dossier"))?;
        let Some(foyer) = r.foyer_id else {
            return Err(conflit(
                "ce reliquat se calcule à la main : saisissez le crédit dans le recouvrement avec le montant et le bénéficiaire",
            ));
        };
        self.creer_credit_for_actor(
            etab,
            actor,
            role,
            &CreerCreditBody {
                foyer_id: foyer,
                origine: "excedent_bourse".into(),
                montant_centimes: r.reliquat_centimes,
                motif: marque(dossier),
            },
        )
        .await?;
        self.bourses_reliquats_for_actor(etab, actor, role, annee)
            .await
    }
}
