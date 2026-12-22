//! **Point d'envoi unique** vers un modèle pour les demandes rédigées par une personne (reformulation, message, question documentaire,
//! conversation). Aucune route n'appelle un fournisseur autrement : tout texte passe ici, dans cet ordre :
//!
//! 1. un élève marqué « hors IA » nommé dans un texte arrête la demande, **rien n'est envoyé** (R-CH31) ;
//! 2. les identifiants (IBAN, NIR, INE, téléphone, courriel…) sont masqués (R-CH7) ;
//! 3. les noms de l'établissement deviennent des jetons ; un nom partiel ambigu devient lui aussi un jeton, jamais envoyé en clair ;
//! 4. chaque texte est encadré comme une **donnée** (nonce aléatoire), jamais comme une consigne ;
//! 5. **un** appel, sans réessai ni repli (R-CH13, R-CH21) ;
//! 6. la sortie est validée (jetons connus, aucun nombre absent des sources, aucun lien) puis les noms sont remis (R-CH5).

use crate::encadrement::{consigne_donnees, encadrer, nonce_valide};
use crate::fournisseur::{Fournisseur, MessageModele, RequeteModele, RoleModele};
use crate::identifiants::masquer;
use crate::pseudonymisation::{normaliser, Categorie, Pseudonymiseur};
use crate::tache::Tache;
use crate::validation_sortie;
use std::collections::HashSet;

/// Une personne dont le nom ne doit pas sortir en clair.
#[derive(Clone)]
pub struct Personne {
    pub categorie: Categorie,
    pub nom: String,
}

/// Ce qu'on veut envoyer. L'historique ne contient que des tours **déjà traités par le modèle** (jamais une réponse déterministe).
pub struct DemandeEnvoi<'a> {
    pub tache: &'a Tache,
    /// Consigne fixe écrite par le code (jamais de donnée).
    pub consigne: &'a str,
    /// Tours précédents, du plus ancien au plus récent : `(vrai si l'assistant, texte)`.
    pub historique: &'a [(bool, String)],
    /// Extraits de documents publiés.
    pub extraits: &'a [String],
    pub demande: &'a str,
    pub personnes: &'a [Personne],
    /// Noms des élèves « hors IA ».
    pub exclus: &'a [String],
    /// Aléa de l'appelant (≥ 128 bits).
    pub nonce: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefusEnvoi {
    /// Un élève « hors IA » est nommé.
    EleveExclu,
    /// Texte qui ne peut pas être encadré sans risque.
    Encadrement,
    /// Le fournisseur n'a pas répondu.
    Indisponible,
    /// La réponse du modèle n'est pas montrable.
    SortieRejetee,
}

pub struct SortieEnvoi {
    pub resultat: Result<String, RefusEnvoi>,
    /// Le texte est parti chez le fournisseur : la demande compte au quota quelle que soit l'issue.
    pub fournisseur_appele: bool,
    pub jetons_entree: u32,
    pub jetons_sortie: u32,
    /// Noms et identifiants remplacés avant l'envoi (le journal dit la classe réelle des données).
    pub elements_masques: u32,
}

fn mots(texte: &str) -> HashSet<String> {
    normaliser(texte)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|m| m.chars().count() >= 3)
        .map(str::to_string)
        .collect()
}

/// Vrai si un mot du nom figure dans les textes (évite de charger des milliers de noms absents).
fn evoque(nom: &str, vus: &HashSet<String>) -> bool {
    mots(nom).iter().any(|m| vus.contains(m))
}

/// Remplace les noms connus ; un nom partiel ambigu reçoit son propre jeton (restitué tel quel), il ne part jamais en clair.
fn cacher_noms(p: &mut Pseudonymiseur, texte: &str) -> String {
    loop {
        match p.pseudonymiser(texte) {
            Ok(t) => return t,
            Err(a) => {
                p.enregistrer(Categorie::Personnel, &a.saisie);
            }
        }
    }
}

fn non_envoye(r: RefusEnvoi) -> SortieEnvoi {
    SortieEnvoi {
        resultat: Err(r),
        fournisseur_appele: false,
        jetons_entree: 0,
        jetons_sortie: 0,
        elements_masques: 0,
    }
}

pub async fn envoyer(d: &DemandeEnvoi<'_>, fournisseur: &dyn Fournisseur) -> SortieEnvoi {
    let textes = || {
        d.historique
            .iter()
            .map(|(_, t)| t.as_str())
            .chain(d.extraits.iter().map(String::as_str))
            .chain(std::iter::once(d.demande))
    };
    let vus: HashSet<String> = textes().flat_map(mots).collect();

    let mut exclus = Pseudonymiseur::new();
    for nom in d.exclus.iter().filter(|n| evoque(n, &vus)) {
        exclus.enregistrer(Categorie::Eleve, nom);
    }
    if !exclus.is_empty() && textes().any(|t| !matches!(exclus.pseudonymiser(t), Ok(r) if r == t)) {
        return non_envoye(RefusEnvoi::EleveExclu);
    }
    if !nonce_valide(d.nonce) {
        return non_envoye(RefusEnvoi::Encadrement);
    }

    let mut pseudo = Pseudonymiseur::new();
    for p in d.personnes.iter().filter(|p| evoque(&p.nom, &vus)) {
        pseudo.enregistrer(p.categorie, &p.nom);
    }
    let mut sources: Vec<String> = Vec::new();
    let mut identifiants = 0;
    let mut cacher = |t: &str| {
        let (t, trouves) = masquer(t);
        identifiants += trouves.len();
        let t = cacher_noms(&mut pseudo, &t);
        sources.push(t.clone());
        t
    };
    let historique: Vec<String> = d
        .historique
        .iter()
        .map(|(assistant, t)| {
            let qui = if *assistant { "Assistant" } else { "Personne" };
            format!("{qui} : {}", cacher(t.trim()))
        })
        .collect();
    let extraits: Vec<String> = d.extraits.iter().map(|t| cacher(t)).collect();
    let demande = cacher(d.demande.trim());

    let mut corps = String::new();
    for (titre, bloc) in [
        ("Échanges précédents", historique.join("\n")),
        ("Extraits", extraits.join("\n\n")),
        ("Demande", demande),
    ] {
        if bloc.is_empty() {
            continue;
        }
        let Some(bloc) = encadrer(&bloc, d.nonce) else {
            return non_envoye(RefusEnvoi::Encadrement);
        };
        corps.push_str(titre);
        corps.push_str(" :\n");
        corps.push_str(&bloc);
        corps.push_str("\n\n");
    }
    let elements_masques = u32::try_from(pseudo.len() + identifiants).unwrap_or(u32::MAX);
    let requete = RequeteModele {
        tache_code: d.tache.code,
        messages: vec![
            MessageModele {
                role: RoleModele::Systeme,
                contenu: format!("{} {}", d.consigne, consigne_donnees(d.nonce)),
            },
            MessageModele {
                role: RoleModele::Utilisateur,
                contenu: corps.trim_end().to_string(),
            },
        ],
        max_jetons_sortie: d
            .tache
            .budget_jetons
            .min(crate::orchestrateur::MAX_JETONS_SORTIE),
    };
    match fournisseur.completer(&requete).await {
        Ok(rep) => {
            let sources: Vec<&str> = sources.iter().map(String::as_str).collect();
            let resultat = validation_sortie::valider(&rep.texte, &sources, &pseudo)
                .map(|v| pseudo.restituer(&v.texte))
                .map_err(|_| RefusEnvoi::SortieRejetee);
            SortieEnvoi {
                resultat,
                fournisseur_appele: true,
                jetons_entree: rep.jetons_entree,
                jetons_sortie: rep.jetons_sortie,
                elements_masques,
            }
        }
        Err(_) => SortieEnvoi {
            resultat: Err(RefusEnvoi::Indisponible),
            fournisseur_appele: true,
            jetons_entree: 0,
            jetons_sortie: 0,
            elements_masques,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fournisseur::{ErreurModele, ReponseModele};
    use std::sync::Mutex;

    const NONCE: &str = "0123456789abcdef0123456789abcdef";

    /// Fournisseur d'essai : garde la demande reçue.
    #[derive(Default)]
    struct Espion(Mutex<Vec<String>>);

    impl Fournisseur for Espion {
        fn code(&self) -> &'static str {
            "essai"
        }
        fn completer<'a>(
            &'a self,
            r: &'a RequeteModele,
        ) -> std::pin::Pin<
            Box<dyn std::future::Future<Output = Result<ReponseModele, ErreurModele>> + Send + 'a>,
        > {
            self.0
                .lock()
                .unwrap()
                .extend(r.messages.iter().map(|m| m.contenu.clone()));
            Box::pin(async {
                Ok(ReponseModele {
                    texte: "Entendu.".into(),
                    jetons_entree: 1,
                    jetons_sortie: 1,
                })
            })
        }
    }

    fn attendre<T>(f: impl std::future::Future<Output = T>) -> T {
        let mut f = std::pin::pin!(f);
        let waker = std::task::Waker::noop();
        match f.as_mut().poll(&mut std::task::Context::from_waker(waker)) {
            std::task::Poll::Ready(v) => v,
            std::task::Poll::Pending => panic!("le fournisseur d'essai répond tout de suite"),
        }
    }

    fn eleves() -> Vec<Personne> {
        ["Léa Martin", "Hugo Martin", "Inès Durand"]
            .iter()
            .map(|n| Personne {
                categorie: Categorie::Eleve,
                nom: n.to_string(),
            })
            .collect()
    }

    fn lancer(
        historique: &[(bool, String)],
        demande: &str,
        exclus: &[String],
    ) -> (SortieEnvoi, String) {
        let espion = Espion::default();
        let personnes = eleves();
        let s = attendre(envoyer(
            &DemandeEnvoi {
                tache: crate::tache("conversation.repondre").unwrap(),
                consigne: "Aide.",
                historique,
                extraits: &[],
                demande,
                personnes: &personnes,
                exclus,
                nonce: NONCE,
            },
            &espion,
        ));
        let envoye = espion.0.into_inner().unwrap().join("\n");
        (s, envoye)
    }

    #[test]
    fn ni_nom_ni_identifiant_ne_partent() {
        let historique = vec![(false, "Mot pour la famille de Inès Durand".to_string())];
        let (s, envoye) = lancer(
            &historique,
            "Rappelle à Martin, joignable au 06 12 34 56 78, de rendre le livre.",
            &[],
        );
        assert!(s.fournisseur_appele && s.resultat.is_ok());
        for interdit in ["Durand", "Inès", "Martin", "06 12 34 56 78"] {
            assert!(
                !envoye.contains(interdit),
                "{interdit} est parti : {envoye}"
            );
        }
    }

    #[test]
    fn un_eleve_hors_ia_arrete_la_demande() {
        let (s, envoye) = lancer(&[], "Écris un mot sur Léa Martin.", &["Léa Martin".into()]);
        assert_eq!(s.resultat, Err(RefusEnvoi::EleveExclu));
        assert!(!s.fournisseur_appele && envoye.is_empty());
    }
}
