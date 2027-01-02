//! Enseignements optionnels : sans offre à suivre, la demande de changement d'enseignement n'est pas jouable dans la
//! démo. Latin au collège (suivi par un élève de 3e sur deux), théâtre ouvert à tous, une spécialité réservée à la
//! première. Rejouable : les offres déjà créées sont gardées.

use ent_db::structure_enseignements::{Ajout, Modification};
use ent_db::structure_offre::OffreSaisie;
use ent_db::{Acteur, PgEnt};
use ent_types::personnels_missions::{NommerPpLotBody, PpClasseBody};
use uuid::Uuid;

use crate::{ErreurDemo, Jeu};

fn etape<E: std::fmt::Display>(nom: &'static str) -> impl FnOnce(E) -> ErreurDemo {
    move |e| ErreurDemo::Ecriture(format!("{nom} : {e}"))
}

/// Retourne `(offres créées, élèves inscrits en latin)`.
pub async fn charger_options(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    admin: Uuid,
) -> Result<(usize, usize), ErreurDemo> {
    let acteur = Acteur {
        etablissement_id: etab,
        user_id: admin,
        role: "admin",
    };
    let libelle_annee = jeu
        .colonne("02_annees_periodes", "annee")
        .first()
        .copied()
        .unwrap_or("2026-2027");
    let annee = ent
        .ref_annees(&acteur)
        .await
        .map_err(etape("années"))?
        .into_iter()
        .find(|a| a.libelle == libelle_annee)
        .ok_or(ErreurDemo::Manifeste)?;
    let niveaux = ent.ref_niveaux(&acteur).await.map_err(etape("niveaux"))?;
    let de = |libelles: &[&str]| -> Vec<Uuid> {
        niveaux
            .iter()
            .filter(|n| libelles.contains(&n.libelle_court.as_deref().unwrap_or(&n.code)))
            .map(|n| n.id)
            .collect()
    };
    let offres: [(&str, &str, &str, Vec<Uuid>); 3] = [
        ("DEMO_LCA", "Latin (LCA)", "option_facultative", de(&["5e", "4e", "3e"])),
        ("DEMO_THEATRE", "Atelier théâtre", "option_facultative", Vec::new()),
        ("DEMO_NSI", "Spécialité numérique et informatique (1re)", "specialite", de(&["1re"])),
    ];
    let existantes = ent
        .structure_offres(&acteur, Some(annee.id))
        .await
        .map_err(etape("offres"))?;
    let mut creees = 0;
    let mut latin = None;
    for (code, libelle, modalite, niveau_ids) in offres {
        let id = match existantes.iter().find(|o| o.code == code) {
            Some(o) => o.id,
            None => {
                creees += 1;
                ent.structure_offre_creer(
                    &acteur,
                    OffreSaisie {
                        annee_id: annee.id,
                        code: code.into(),
                        libelle: libelle.into(),
                        matiere_id: None,
                        modalite: modalite.into(),
                        code_modalite_election: None,
                        admission: None,
                        hors_contrat: false,
                        capacite: None,
                        ouvert_aux_voeux: false,
                        public_type: None,
                        date_limite_choix: None,
                        ordre: None,
                        niveau_ids,
                        mef_ids: Vec::new(),
                    },
                )
                .await
                .map_err(etape("offre"))?
                .id
            }
        };
        if code == "DEMO_LCA" {
            latin = Some(id);
        }
    }
    let latin = latin.ok_or(ErreurDemo::Manifeste)?;
    let reels = crate::charger_modules::eleves_reels(ent, jeu, etab).await?;
    let ids = jeu.colonne("11_eleves", "id");
    let niveaux_eleves = jeu.colonne("11_eleves", "niveau");
    let troisiemes = ids
        .iter()
        .zip(niveaux_eleves.iter())
        .filter(|(_, n)| **n == "3e")
        .step_by(2);
    let mut inscrits = 0;
    for (id, _) in troisiemes {
        let Some(eleve) = reels.get(*id) else { continue };
        let deja = ent
            .structure_enseignements_eleve(&acteur, *eleve, Some(annee.id), true)
            .await
            .map_err(etape("enseignements"))?;
        if deja.iter().any(|e| e.offre_id == latin) {
            continue;
        }
        ent.structure_enseignements_modifier(
            &acteur,
            *eleve,
            annee.id,
            Modification {
                ajouter: vec![Ajout {
                    offre_id: latin,
                    forcer_capacite: false,
                }],
                ..Default::default()
            },
        )
        .await
        .map_err(etape("inscription en latin"))?;
        inscrits += 1;
    }
    Ok((creees, inscrits))
}

/// Professeurs principaux : la mission ouvre les écrans du PP (orientation, stages, assiduité). Les services d'enseignement
/// les marquent déjà ; sans mission, la démo ne les voit nulle part. Rejouable : les classes déjà pourvues sont gardées.
pub async fn charger_professeurs_principaux(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    admin: Uuid,
) -> Result<usize, ErreurDemo> {
    let table = |nom: &str| jeu.tables.get(nom).ok_or_else(|| ErreurDemo::Lecture(nom.into()));
    let services = table("08_enseignements")?;
    let comptes = table("14_comptes")?;
    let (s_classe, s_prof, s_pp) = (
        services.colonne("classe"),
        services.colonne("enseignant_id"),
        services.colonne("professeur_principal"),
    );
    let (c_sujet, c_courriel, c_mdp) = (
        comptes.colonne("sujet_id"),
        comptes.colonne("courriel"),
        comptes.colonne("mot_de_passe_demo"),
    );
    let tableau = ent
        .tableau_pp_for_actor(etab, admin, "admin", None)
        .await
        .map_err(etape("professeurs principaux"))?;
    let jour = chrono::Utc::now().date_naive();
    let mut nominations = Vec::new();
    for classe in tableau.classes.iter().filter(|c| c.professeurs_principaux.is_empty()) {
        let Some(prof) = (0..s_classe.len())
            .find(|i| s_classe[*i] == classe.classe && s_pp[*i] == "1")
            .map(|i| s_prof[i])
        else {
            continue;
        };
        let Some(c) = (0..c_sujet.len()).find(|i| c_sujet[*i] == prof) else {
            continue;
        };
        let user = ent
            .login(c_courriel[c], c_mdp[c], etab)
            .await
            .map_err(etape("connexion d'un compte"))?
            .user_id;
        let Some(agent) = ent
            .agent_du_compte(etab, user, jour)
            .await
            .map_err(etape("fiche agent"))?
        else {
            continue;
        };
        nominations.push(PpClasseBody {
            classe_id: classe.classe_id,
            agent_id: agent.agent_id,
        });
    }
    let n = nominations.len();
    if n > 0 {
        ent.nommer_pp_lot_for_actor(
            etab,
            admin,
            "admin",
            &NommerPpLotBody {
                nominations,
                ..Default::default()
            },
        )
        .await
        .map_err(etape("nomination des professeurs principaux"))?;
    }
    Ok(n)
}
