//! **Seul** endroit de l'API qui parle à un fournisseur de modèle. Les routes de l'assistant passent par [`envoyer_au_modele`] : garde des
//! besoins particuliers, masquage des identifiants et des noms, élèves « hors IA », encadrement, validation de la sortie (dans
//! `ent_ia::envoi`). Quota et trace réservés **avant** l'envoi, journal écrit et quota régularisé dès la réponse.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, OnceLock};

use axum::http::StatusCode;
use ent_db::ia_journal::{AlerteIa, CapaciteJournal, DecisionJournal, EntreeJournal};
use ent_db::ia_repo::MesureIa;
use ent_ia::fournisseur::{ErreurModele, Fournisseur, ReponseModele, RequeteModele, RoleModele};
use ent_ia::{Profil, RefusEnvoi, Sensibilite};
use ent_ia_fournisseurs::mistral::{ConfigMistral, Mistral};
use ent_ia_fournisseurs::{DemandeIa, FournisseurIa, MessageIa, Role};

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

/// Fournisseur construit une fois depuis l'environnement d'exploitation (`None` = non branché).
pub(crate) fn mistral() -> Option<Arc<Mistral>> {
    static M: OnceLock<Option<Arc<Mistral>>> = OnceLock::new();
    M.get_or_init(|| {
        let config = ConfigMistral::depuis_env().ok().flatten()?;
        Mistral::nouveau(config).ok().map(Arc::new)
    })
    .clone()
}

/// Fournisseur en service pour les autres modules (`None` = aucune clé : rien ne part).
pub(crate) fn fournisseur() -> Option<Box<dyn Fournisseur + Send + Sync>> {
    mistral().map(|m| Box::new(AdaptateurMistral(m)) as Box<dyn Fournisseur + Send + Sync>)
}

/// Faux modèle des essais : aucun réseau, réponses fixes qui commencent par « SIMULÉ ». N'existe que si `ENT_IA_SIMULE=1` **et**
/// `ENT_ENV` non productif **et** aucune clé Mistral : en production, il ne peut pas répondre à la place du vrai modèle.
struct ModeleSimule;

const MARQUE_SIMULE: &str = "[SIMULÉ : aucun modèle réel n'a été interrogé]";

impl Fournisseur for ModeleSimule {
    fn code(&self) -> &'static str {
        "simule"
    }

    fn completer<'a>(
        &'a self,
        requete: &'a RequeteModele,
    ) -> Pin<Box<dyn Future<Output = Result<ReponseModele, ErreurModele>> + Send + 'a>> {
        Box::pin(async move {
            let caracteres: usize = requete.messages.iter().map(|m| m.contenu.chars().count()).sum();
            let corps = match requete.tache_code {
                "message.preparer" => format!(
                    "Objet : Message d'essai\n\n{MARQUE_SIMULE}\nMadame, Monsieur,\n\nVoici à quoi ressemblera le message rédigé à partir de votre consigne.\n\nCordialement"
                ),
                // Aucun chiffre dans ces textes : la validation des sorties rejette un nombre absent de ce qui a été envoyé.
                "messagerie.fil_resumer" => format!("{MARQUE_SIMULE}\nRésumé d'essai : voici à quoi ressemblera le résumé du fil."),
                _ => format!("{MARQUE_SIMULE}\nVoici à quoi ressemblera la réponse du modèle."),
            };
            Ok(ReponseModele {
                // Estimation grossière (4 caractères par jeton) pour que le tableau des coûts ait des chiffres à montrer.
                jetons_entree: u32::try_from(caracteres / 4).unwrap_or(u32::MAX),
                jetons_sortie: u32::try_from(corps.chars().count() / 4).unwrap_or(u32::MAX),
                texte: corps,
                tronquee: false,
            })
        })
    }
}

fn simulation_autorisee(drapeau: Option<&str>, env: Option<&str>) -> bool {
    drapeau.map(str::trim) == Some("1") && crate::moteur_documents::non_prod(env)
}

/// Le modèle branché : Mistral si la clé est posée, sinon le faux modèle quand les essais l'autorisent, sinon rien.
pub(crate) fn modele_branche() -> Option<Arc<dyn Fournisseur>> {
    if let Some(m) = mistral() {
        return Some(Arc::new(AdaptateurMistral(m)));
    }
    simulation_autorisee(std::env::var("ENT_IA_SIMULE").ok().as_deref(), std::env::var("ENT_ENV").ok().as_deref())
        .then(|| Arc::new(ModeleSimule) as Arc<dyn Fournisseur>)
}

/// Mistral vu par le cœur : mêmes messages, aucun réessai, aucune erreur détaillée.
struct AdaptateurMistral(Arc<Mistral>);

impl Fournisseur for AdaptateurMistral {
    fn code(&self) -> &'static str {
        "mistral"
    }

    fn completer<'a>(
        &'a self,
        requete: &'a RequeteModele,
    ) -> Pin<Box<dyn Future<Output = Result<ReponseModele, ErreurModele>> + Send + 'a>> {
        Box::pin(async move {
            let demande = DemandeIa {
                messages: requete
                    .messages
                    .iter()
                    .map(|m| MessageIa {
                        role: match m.role {
                            RoleModele::Systeme => Role::Systeme,
                            RoleModele::Utilisateur => Role::Utilisateur,
                        },
                        contenu: m.contenu.clone(),
                    })
                    .collect(),
                temperature: Some(0.3),
                max_jetons_sortie: requete.max_jetons_sortie,
            };
            self.0
                .completer(&demande)
                .await
                .map(|r| ReponseModele {
                    texte: r.texte,
                    jetons_entree: r.jetons_entree,
                    jetons_sortie: r.jetons_sortie,
                    tronquee: r.motif_arret == "length",
                })
                .map_err(|_| ErreurModele::Indisponible)
        })
    }
}

pub(crate) struct Demande<'a> {
    pub tache: &'static str,
    pub consigne: &'a str,
    pub historique: &'a [(bool, String)],
    pub extraits: &'a [String],
    pub demande: &'a str,
}

pub(crate) enum Issue {
    /// Réponse validée, noms remis.
    Texte(String, uuid::Uuid),
    /// Pas de modèle, panne ou réponse non montrable.
    Indisponible,
    /// Rien n'a été envoyé : la demande touche une donnée qui ne part jamais.
    Refus(&'static str),
}

impl Issue {
    /// Rattache à la réponse la ligne du journal qui la trace : le retour « utile / pas utile » la désigne.
    fn avec_journal(self, id: uuid::Uuid) -> Self {
        match self {
            Issue::Texte(t, _) => Issue::Texte(t, id),
            autre => autre,
        }
    }
}

/// L'appelant a déjà passé la porte de décision (`ia_decider`) pour `d.tache`.
pub(crate) async fn envoyer_au_modele(
    s: &AppState,
    se: &EntSession,
    d: &Demande<'_>,
) -> Result<Issue, (StatusCode, String)> {
    let t = ent_ia::tache(d.tache).ok_or((
        StatusCode::INTERNAL_SERVER_ERROR,
        "tâche absente".to_string(),
    ))?;
    let mut entree = EntreeJournal::simple(
        se.user_id,
        Profil::Personnel,
        t.code,
        DecisionJournal::Indisponible,
    );
    let tracer = |e: EntreeJournal| async move {
        s.ent
            .ia_tracer_entree(se.etablissement_id, &e)
            .await
            .map_err(map_db)
    };
    if ent_db::question_besoins_particuliers(d.demande) {
        entree.decision = DecisionJournal::RefuseSensibilite;
        tracer(entree).await?;
        return Ok(Issue::Refus(
            "Les besoins particuliers des élèves ne sont jamais transmis à l'assistant : rien n'a été envoyé.",
        ));
    }
    entree.avec_modele = true;
    let Some(m) = modele_branche() else {
        tracer(entree).await?;
        return Ok(Issue::Indisponible);
    };
    if !s.ent.ia_envoi_declare(se.etablissement_id).await.map_err(map_db)? {
        entree.avec_modele = false;
        entree.decision = DecisionJournal::Coupe;
        tracer(entree).await?;
        return Ok(Issue::Refus(
            "Rien n'a été envoyé : l'établissement doit d'abord déclarer l'analyse d'impact et le contrat du fournisseur.",
        ));
    }
    let (personnes, exclus) = s
        .ent
        .ia_noms_a_masquer(se.etablissement_id)
        .await
        .map_err(map_db)?;
    let nonce = uuid::Uuid::new_v4().simple().to_string();
    // Quota et trace réservés avant l'envoi, régularisés après.
    let Some(jour) = s
        .ent
        .ia_envoi_reserver(se.etablissement_id, se.user_id, Profil::Personnel, t.code)
        .await
        .map_err(map_db)?
    else {
        entree.avec_modele = false;
        entree.decision = DecisionJournal::Coupe;
        entree.alertes = vec![AlerteIa::BudgetDepasse];
        tracer(entree).await?;
        return Ok(Issue::Refus(
            "Votre nombre de demandes du jour est atteint : rien n'a été envoyé.",
        ));
    };
    let debut = std::time::Instant::now();
    let sortie = ent_ia::envoyer(
        &ent_ia::DemandeEnvoi {
            tache: t,
            consigne: d.consigne,
            historique: d.historique,
            extraits: d.extraits,
            demande: d.demande,
            personnes: &personnes,
            exclus: &exclus,
            nonce: &nonce,
        },
        m.as_ref(),
    )
    .await;
    entree.avec_modele = sortie.fournisseur_appele;
    entree.fournisseur_code = sortie.fournisseur_appele.then(|| m.code());
    entree.appliquer_mesure(&MesureIa {
        jetons_entree: i32::try_from(sortie.jetons_entree).ok(),
        jetons_sortie: i32::try_from(sortie.jetons_sortie).ok(),
        duree_ms: i32::try_from(debut.elapsed().as_millis()).ok(),
    });
    entree.capacites = t
        .capacites
        .iter()
        .map(|c| CapaciteJournal {
            capacite_id: c,
            decision: DecisionJournal::Autorise,
            nb_resultats: u32::try_from(d.extraits.len()).unwrap_or(0),
            cible: None,
        })
        .collect();
    // Classe réelle : dès qu'un nom ou un identifiant figurait dans la demande, ce n'est plus du C0 (même remplacé par un jeton).
    entree.donnees = if sortie.elements_masques > 0 {
        vec![(Sensibilite::C2, sortie.elements_masques)]
    } else {
        vec![(Sensibilite::C0, 0)]
    };
    let issue = match sortie.resultat {
        Ok(texte) => {
            entree.decision = DecisionJournal::Autorise;
            Issue::Texte(texte, uuid::Uuid::nil())
        }
        Err(RefusEnvoi::EleveExclu) => {
            entree.decision = DecisionJournal::RefuseSensibilite;
            Issue::Refus("Un élève nommé est marqué « hors IA » : rien n'a été envoyé.")
        }
        Err(RefusEnvoi::DonneeDeSante) => {
            entree.decision = DecisionJournal::RefuseSensibilite;
            Issue::Refus(
                "Les informations de santé ne sont jamais transmises à l'assistant : rien n'a été envoyé.",
            )
        }
        Err(RefusEnvoi::Encadrement) => {
            entree.decision = DecisionJournal::Erreur;
            Issue::Indisponible
        }
        Err(RefusEnvoi::Indisponible) => {
            entree.alertes = vec![AlerteIa::FournisseurIndisponible];
            Issue::Indisponible
        }
        Err(RefusEnvoi::SortieRejetee) => {
            entree.alertes = vec![AlerteIa::SortieRejetee];
            Issue::Indisponible
        }
    };
    let journal = s
        .ent
        .ia_tracer_envoi_reserve(se.etablissement_id, &entree, jour)
        .await
        .map_err(map_db)?;
    Ok(issue.avec_journal(journal))
}

#[cfg(test)]
mod tests {
    /// Les réponses du faux modèle passent la même validation que celles d'un vrai modèle.
    #[tokio::test]
    async fn les_reponses_simulees_sont_montrables() {
        for code in ["messagerie.fil_resumer", "message.preparer", "texte.reformuler", "conversation.repondre"] {
            let d = ent_ia::DemandeEnvoi {
                tache: ent_ia::tache(code).unwrap(),
                consigne: "Aide.",
                historique: &[],
                extraits: &[],
                demande: "Merci de venir lundi.",
                personnes: &[],
                exclus: &[],
                nonce: "0123456789abcdef0123456789abcdef",
            };
            let s = ent_ia::envoyer(&d, &super::ModeleSimule).await;
            assert!(s.resultat.is_ok(), "{code} : {:?}", s.resultat);
        }
    }

    #[test]
    fn le_faux_modele_jamais_en_production() {
        use super::simulation_autorisee as s;
        assert!(s(Some("1"), Some("lab")));
        assert!(!s(Some("1"), Some("production")));
        assert!(!s(Some("1"), None));
        assert!(!s(None, Some("lab")));
    }

    /// Aucune route de l'assistant n'appelle le fournisseur hors de ce module.
    #[test]
    fn un_seul_point_d_envoi() {
        let src = concat!(env!("CARGO_MANIFEST_DIR"), "/src");
        let mut a_voir = vec![std::path::PathBuf::from(src)];
        while let Some(dossier) = a_voir.pop() {
            for f in std::fs::read_dir(dossier).unwrap() {
                let chemin = f.unwrap().path();
                if chemin.is_dir() {
                    a_voir.push(chemin);
                } else if !chemin.ends_with("ia_envoi.rs") {
                    let code = std::fs::read_to_string(&chemin).unwrap_or_default();
                    assert!(!code.contains(".completer("), "{}", chemin.display());
                }
            }
        }
    }
}
