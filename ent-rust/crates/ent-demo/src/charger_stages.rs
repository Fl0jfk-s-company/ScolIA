//! Démonstration du socle 39 : trois stages signés autour d'aujourd'hui, avec un tuteur, un référent professeur, une
//! absence signalée et une évaluation à remplir. Rejouable : si des dossiers existent déjà, rien n'est refait.

use base64::Engine;
use chrono::{Duration, Utc};
use ent_db::documents::{CachetEtablissement, ErreurCachet, RenduDocument, Scelle};
use ent_db::documents_pdf::RenduPdfDocuments;
use ent_db::documents_repo::Moteur;
use ent_db::documents_signature::HorodatageAucun;
use ent_db::documents_signature_signer::ContexteSignature;
use ent_db::{Acteur, PgEnt};
use ent_types::stages::*;
use uuid::Uuid;

use crate::{ErreurDemo, Jeu};

struct CachetDemo;

impl CachetEtablissement for CachetDemo {
    fn sceller(&self, _etablissement: Uuid, pdf: &[u8]) -> Result<Scelle, ErreurCachet> {
        Ok(Scelle {
            octets: pdf.to_vec(),
            cle_ref: "dev-non-scelle".into(),
        })
    }
}

fn ecriture(quoi: &str, e: impl std::fmt::Display) -> ErreurDemo {
    ErreurDemo::Ecriture(format!("stages, {quoi} : {e}"))
}

/// Trois élèves de 16 ans ou plus dont un responsable a un compte : plus jeunes, la loi refuse le stage.
async fn eleves_en_age_de_stage(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
) -> Result<Vec<Uuid>, ErreurDemo> {
    let connectes = ent
        .eleves_avec_famille_connectee(etab, 10_000)
        .await
        .map_err(|e| ecriture("élèves", e))?;
    let t = jeu
        .tables
        .get("11_eleves")
        .ok_or(ErreurDemo::Lecture("11_eleves".into()))?;
    let aujourdhui = Utc::now().date_naive();
    let mut eleves = Vec::new();
    for (naissance, badge) in t
        .colonne("date_naissance")
        .into_iter()
        .zip(t.colonne("numero_interne"))
    {
        let age_suffisant = naissance
            .parse::<chrono::NaiveDate>()
            .is_ok_and(|n| domain_eleve::stage_dossier::age_au(n, aujourdhui) >= 16);
        if !age_suffisant {
            continue;
        }
        let trouve = ent
            .search_eleves(etab, badge, 5, domain_eleve::NiveauIdentite::Complet)
            .await
            .map_err(|e| ecriture("élèves", e))?
            .into_iter()
            .find(|e| e.numero_badge.as_deref() == Some(badge));
        if let Some(e) = trouve {
            if connectes.contains(&e.id) {
                eleves.push(e.id);
            }
        }
        if eleves.len() == 3 {
            break;
        }
    }
    Ok(eleves)
}

/// Rend le nombre de stages signés.
pub async fn charger_stages(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    direction: Uuid,
) -> Result<usize, ErreurDemo> {
    let a = Acteur {
        etablissement_id: etab,
        user_id: direction,
        role: "direction",
    };
    let deja = ent
        .dossiers_stage_for_actor(
            etab,
            direction,
            "direction",
            &FiltreStagesDossiers::default(),
        )
        .await
        .map_err(|e| ecriture("lecture", e))?;
    if !deja.is_empty() {
        return Ok(0);
    }
    let eleves = eleves_en_age_de_stage(ent, jeu, etab).await?;
    if eleves.is_empty() {
        return Ok(0);
    }
    let annee = crate::charger_services::annee_courante(ent, etab, direction).await?;
    ent.activer_dispositif_stage_for_actor(etab, direction, "direction", "stage_individuel", true)
        .await
        .map_err(|e| ecriture("dispositif", e))?;
    ent.modifier_parametres_stage_for_actor(
        etab,
        direction,
        "direction",
        ModifierParametresStageBody {
            assurance: Some(Some(AssuranceBody {
                assureur_nom: "MAIF".into(),
                contrat: "ETAB-2041".into(),
            })),
            ..Default::default()
        },
    )
    .await
    .map_err(|e| ecriture("assurance", e))?;
    let aujourdhui = Utc::now().date_naive();
    let (du, au) = (
        aujourdhui - Duration::days(7),
        aujourdhui + Duration::days(14),
    );
    let periode = ent
        .creer_periode_stage_for_actor(
            etab,
            direction,
            "direction",
            CreerPeriodeStageBody {
                annee_id: annee,
                dispositif_code: "stage_individuel".into(),
                libelle: "Stage en entreprise".into(),
                du,
                au,
                individuelle: true,
                motif: Some("Démonstration".into()),
                publics: eleves
                    .iter()
                    .map(|e| PublicPeriodeDto {
                        eleve_id: Some(*e),
                        ..Default::default()
                    })
                    .collect(),
            },
        )
        .await
        .map_err(|e| ecriture("période", e))?;
    ent.publier_periode_stage_for_actor(etab, direction, "direction", periode.id, periode.version)
        .await
        .map_err(|e| ecriture("publication", e))?;
    let organisme = ent
        .creer_entreprise_for_actor(
            "direction",
            domain_eleve::CreerEntreprise {
                etablissement_id: etab,
                raison_sociale: "Atelier Moreau".into(),
                siret: None,
                adresse: "12 rue des Tanneurs, 76000 Rouen".into(),
                actor_user_id: direction,
            },
        )
        .await
        .map_err(|e| ecriture("organisme", e))?
        .id;
    let site = ent
        .creer_site_stage_for_actor(
            etab,
            direction,
            "direction",
            organisme,
            SiteStageBody {
                version: None,
                libelle: "Atelier".into(),
                adresse_ligne1: "12 rue des Tanneurs".into(),
                adresse_ligne2: None,
                code_postal: "76000".into(),
                commune: "Rouen".into(),
                pays: None,
            },
        )
        .await
        .map_err(|e| ecriture("site", e))?;
    let tuteur = ent
        .creer_contact_stage_for_actor(
            etab,
            direction,
            "direction",
            organisme,
            ContactStageBody {
                version: None,
                nom: "Moreau".into(),
                prenom: "Claire".into(),
                fonction: Some("Cheffe d'atelier".into()),
                email: Some("claire.moreau@atelier.example".into()),
                telephone: None,
                est_tuteur: true,
                est_signataire: false,
                est_rh: false,
            },
        )
        .await
        .map_err(|e| ecriture("tuteur", e))?;
    let referents = ent
        .referents_stage_for_actor(etab, direction, "direction")
        .await
        .map_err(|e| ecriture("référents", e))?;
    let referent = referents
        .iter()
        .find(|r| r.role.starts_with("prof"))
        .or(referents.first())
        .map(|r| r.id);
    let rendu = RenduPdfDocuments;
    let cachet = CachetDemo;
    let ctx = ContexteSignature {
        moteur: Moteur {
            rendu: &rendu as &dyn RenduDocument,
            cachet: &cachet,
            url_verification: "https://scolia.fr/verifier",
        },
        horodatage: &HorodatageAucun,
    };
    let base = "http://localhost";
    let scan = base64::engine::general_purpose::STANDARD
        .encode(ent_pdf::Document::new(ent_pdf::Meta::default()).octets());
    let mut signes = 0;
    for eleve in eleves {
        let s = ent
            .creer_dossier_stage_for_actor(
                etab,
                direction,
                "direction",
                CreerStageBody {
                    eleve_id: eleve,
                    periode_id: Some(periode.id),
                    dispositif_code: None,
                    entreprise_id: Some(organisme),
                    site_id: Some(site.id),
                    tuteur_contact_id: Some(tuteur.id),
                    signataire_contact_id: None,
                    referent_personne_id: referent,
                    du: Some(du),
                    au: Some(au),
                    suivi_mode: Some("sur_site".into()),
                    travaux_reglementes: false,
                },
            )
            .await
            .map_err(|e| ecriture("dossier", e))?;
        let jours = (1..=5)
            .map(|j| JourTypeDto {
                jour_semaine: j,
                plages: vec![
                    PlageStageDto {
                        debut_min: 9 * 60,
                        fin_min: 12 * 60,
                    },
                    PlageStageDto {
                        debut_min: 13 * 60,
                        fin_min: 16 * 60,
                    },
                ],
            })
            .collect();
        let mut s = ent
            .definir_horaires_stage_for_actor(
                etab,
                direction,
                "direction",
                s.id,
                DefinirHorairesBody {
                    version: s.version,
                    semaine_type: jours,
                    // Jours fériés : interdits aux mineurs en stage, donc sans horaires.
                    exceptions: du
                        .iter_days()
                        .take_while(|j| *j <= au)
                        .filter(|j| domain_eleve::stage_dossier::est_ferie(*j))
                        .map(|jour| ExceptionHoraireDto {
                            jour,
                            plages: vec![],
                        })
                        .collect(),
                },
            )
            .await
            .map_err(|e| ecriture("horaires", e))?;
        for vers in ["en_preparation", "a_valider"] {
            if s.etat == vers {
                continue;
            }
            s = ent
                .transition_stage_for_actor(
                    etab,
                    direction,
                    "direction",
                    s.id,
                    TransitionStageBody {
                        version: s.version,
                        vers: vers.into(),
                        motif: None,
                    },
                )
                .await
                .map_err(|e| ecriture("passage", e))?;
        }
        ent.valider_stage_for_actor(
            &a,
            s.id,
            ValiderStageBody {
                version: s.version,
                signataire_agent_id: None,
            },
            &ctx,
            base,
        )
        .await
        .map_err(|e| ecriture("validation", e))?;
        // L'établissement peut signer en dernier : son tour s'ouvre après les autres, d'où deux passages.
        for _ in 0..2 {
            let convention = ent
                .convention_stage_for_actor(&a, s.id)
                .await
                .map_err(|e| ecriture("convention", e))?;
            if convention.etat == "signee" {
                break;
            }
            ent.papier_convention_stage_for_actor(
                &a,
                s.id,
                PapierConventionBody {
                    signataires: convention
                        .signataires
                        .iter()
                        .filter(|x| x.etat == "invite")
                        .map(|x| x.id)
                        .collect(),
                    fichier_base64: scan.clone(),
                },
                &ctx,
                base,
            )
            .await
            .map_err(|e| ecriture("signatures", e))?;
        }
        signes += 1;
    }
    Ok(signes)
}
