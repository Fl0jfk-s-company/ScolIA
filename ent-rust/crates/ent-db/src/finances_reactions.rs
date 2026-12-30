//! Facturation par événements (socle 2, lot S2-9 ; toile §4.3).
//!
//! | Déclencheur | Effet (pièces **brouillon**, émission humaine) |
//! |---|---|
//! | `inscription.validee` | lignes annuelles de l'année cible (prorata au mois d'entrée), réparties entre les foyers payeurs |
//! | `eleve.regime_changed` | régularisation des mois facturés hors régime (avoirs), puis annuel limité aux catégories gagnées (régime mois par mois, `finances_regime`) |
//! | `eleve.sortie` | avoir des mois postérieurs à la sortie |
//! | désistement d'un dossier validé | lignes annuelles brouillon retirées ; avoir de l'année sur les factures émises |
//! | `eleve.absence_justified` | remise d'ordre (avoir au prorata des jours) si l'absence atteint le seuil paramétré |
//!
//! Consommateur `d10.facturation`, **rejouable** : chaque ligne porte une clé de
//! source unique en base (une source = au plus une ligne par foyer payeur) ; un
//! rejeu, une double livraison ou la génération annuelle faite après coup ne
//! doublent rien. Données relues dans l'établissement de l'événement ; la
//! transaction pose aussi `app.etablissement_id` (RLS des tables de facturation).

use chrono::NaiveDate;
use ent_events::types;
use sqlx::PgConnection;
use std::sync::Arc;
use uuid::Uuid;

use crate::finances;
use crate::finances_regime;
use crate::outbox::{Consommateur, EvenementDistribue, FutureTraitement};

pub const CONSOMMATEUR_FACTURATION: &str = "d10.facturation";

const TYPES: &[&str] = &[
    types::INSCRIPTION_VALIDEE,
    types::ELEVE_REGIME_CHANGED,
    types::ELEVE_SORTIE,
    types::INSCRIPTION_DESISTEMENT,
    types::ADMISSION_ETAPE_CHANGEE,
    types::ELEVE_ABSENCE_JUSTIFIED,
    types::ELEVE_ABSENCE_REFUSED,
    types::ELEVE_ABSENCE_ANNULEE_PRESENT,
    // F2 : le dossier (socle 4) redéfinit les payeurs → répartition datée de la facturation.
    types::FOYER_PAYEUR_DEFINI,
];

pub fn consommateurs_finances() -> Vec<Arc<dyn Consommateur>> {
    vec![Arc::new(Facturation)]
}

struct Facturation;

fn texte<'a>(evt: &'a EvenementDistribue, cle: &str) -> Option<&'a str> {
    evt.event().payload.get(cle).and_then(|v| v.as_str())
}

fn date(evt: &EvenementDistribue, cle: &str) -> Option<NaiveDate> {
    texte(evt, cle).and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
}

async fn traiter(tx: &mut PgConnection, evt: &EvenementDistribue) -> Result<(), String> {
    let etab = evt.etablissement_id();
    sqlx::query("SELECT set_config('app.etablissement_id', $1, true)")
        .bind(etab.to_string())
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    let e = evt.event();
    let causalite = evt.causalite_suivante();
    let err = |e: crate::service::EntDbError| e.to_string();
    match e.type_name.as_str() {
        types::INSCRIPTION_VALIDEE => {
            let (Some(eleve), Some(annee)) = (e.eleve_id, texte(evt, "annee_cible")) else {
                return Ok(());
            };
            // Famille revenue après un désistement : l'avoir de l'année est annulé ou refacturé.
            finances::retablir_apres_desistement(tx, etab, annee, eleve, None, causalite)
                .await
                .map_err(err)?;
            // Entrée = jour de la validation : avant la rentrée, année entière.
            let depuis = Some(e.created_at.date_naive());
            // Élève non facturable (pas de payeur, pas de tarif) : rien ; la
            // génération annuelle le signalera en anomalie.
            let _ = finances::facturer_annee_eleve(tx, etab, annee, eleve, depuis, None, causalite)
                .await
                .map_err(err)?;
        }
        types::ELEVE_REGIME_CHANGED => {
            // Les deux chemins publient l'événement (finances : `ancien`/`nouveau` ; ELV-10 : `ancienne_valeur`/
            // `nouvelle_valeur`) : seules `eleve_id` et `date_effet` sont exigées, le régime de chaque mois se lit dans
            // l'historique daté ; la charge ne sert qu'en repli quand l'historique ne permet pas de conclure.
            let (Some(eleve), Some(effet)) = (e.eleve_id, date(evt, "date_effet")) else {
                return Ok(());
            };
            let ancien = texte(evt, "ancien").or_else(|| texte(evt, "ancienne_valeur"));
            let nouveau = texte(evt, "nouveau").or_else(|| texte(evt, "nouvelle_valeur"));
            finances_regime::reagir_changement_regime(
                tx,
                etab,
                eleve,
                effet,
                e.id,
                ancien.zip(nouveau),
                None,
                causalite,
            )
            .await
            .map_err(err)?;
        }
        types::ELEVE_SORTIE => {
            // Deux publieurs : le dossier élève envoie `date_sortie`, la saisie en finances `date`.
            let (Some(eleve), Some(d)) = (
                e.eleve_id,
                date(evt, "date_sortie").or_else(|| date(evt, "date")),
            ) else {
                return Ok(());
            };
            // Une date corrigée remplace l'avoir encore en brouillon : jamais deux avoirs pour un même départ.
            crate::finances_auto::retirer_avoirs_sortie_brouillon(tx, etab, eleve)
                .await
                .map_err(err)?;
            finances::facturer_sortie(tx, etab, eleve, d, e.id, None, causalite)
                .await
                .map_err(err)?;
            // Réglage de l'établissement : l'arrêt des prélèvements « prévus » se fait seul (sinon il est proposé à l'écran).
            let (auto,): (bool,) = sqlx::query_as(
                "SELECT COALESCE((SELECT arret_prelevements_depart_auto FROM ent_fin_parametres WHERE etablissement_id = $1), false)",
            )
            .bind(etab)
            .fetch_one(&mut *tx)
            .await
            .map_err(|x| err(finances::db(x)))?;
            if auto {
                finances::arreter_prelevements_depart_tx(tx, etab, eleve, d, None, "systeme")
                    .await
                    .map_err(err)?;
            }
        }
        // Désistement après validation : la facture de l'année suivante ne doit pas partir.
        types::INSCRIPTION_DESISTEMENT | types::ADMISSION_ETAPE_CHANGEE => {
            let parti = matches!(
                texte(evt, "vers"),
                Some(
                    "desiste"
                        | "non_reinscription_famille"
                        | "non_reinscription_etablissement"
                        | "non_presente"
                )
            );
            let (Some(eleve), Some("validee"), true) = (e.eleve_id, texte(evt, "de"), parti) else {
                return Ok(());
            };
            let Some(dossier) = texte(evt, "dossier_id").and_then(|d| Uuid::parse_str(d).ok())
            else {
                return Ok(());
            };
            let annee: Option<String> = sqlx::query_scalar(
                "SELECT c.annee_cible FROM ent_inscription_dossier d
                   JOIN ent_inscription_campagne c ON c.id = d.campagne_id AND c.etablissement_id = d.etablissement_id
                  WHERE d.etablissement_id = $1 AND d.id = $2",
            )
            .bind(etab)
            .bind(dossier)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
            if let Some(annee) = annee {
                finances::facturer_desistement(tx, etab, &annee, eleve, dossier, None, causalite)
                    .await
                    .map_err(err)?;
            }
        }
        types::FOYER_PAYEUR_DEFINI => {
            let Some(eleve) = e.eleve_id else {
                return Ok(());
            };
            let Some(acteur) = e
                .actor_user_id
                .as_deref()
                .and_then(|a| Uuid::parse_str(a).ok())
            else {
                return Ok(());
            };
            crate::facturation_payeurs::miroir_dossier_tx(
                tx,
                etab,
                eleve,
                crate::finances::date_paris(e.created_at),
                acteur,
            )
            .await
            .map_err(err)?;
        }
        types::ELEVE_ABSENCE_JUSTIFIED => {
            let absence: Uuid = e.aggregate_id;
            finances::facturer_absence_prolongee(tx, etab, absence, None, causalite)
                .await
                .map_err(err)?;
        }
        types::ELEVE_ABSENCE_REFUSED | types::ELEVE_ABSENCE_ANNULEE_PRESENT => {
            let emise =
                crate::finances_remises::corriger_remise_tx(tx, etab, e.aggregate_id, causalite)
                    .await
                    .map_err(err)?;
            if let Some((eleve, debut)) = emise {
                crate::finances_remises::prevenir_remise_emise(tx, etab, eleve, debut)
                    .await
                    .map_err(err)?;
            }
        }
        _ => {}
    }
    Ok(())
}

impl Consommateur for Facturation {
    fn nom(&self) -> &'static str {
        CONSOMMATEUR_FACTURATION
    }

    fn types(&self) -> &'static [&'static str] {
        TYPES
    }

    fn traiter<'a>(
        &'a self,
        tx: &'a mut PgConnection,
        evt: &'a EvenementDistribue,
    ) -> FutureTraitement<'a> {
        Box::pin(traiter(tx, evt))
    }
}
