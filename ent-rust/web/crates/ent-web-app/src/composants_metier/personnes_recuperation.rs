//! Sélecteur de personnes autorisées à récupérer un élève (socle 4), partagé entre modules : correspondants et tiers de
//! l'internat, accord hors ligne, remise à l'accueil… La liste vient de `GET /dossier/eleves/{id}/contacts` : seules les
//! personnes marquées « peut récupérer » **et** validées sont proposées. Le serveur revérifie : le sélecteur ne donne
//! aucun droit, il évite seulement de proposer ce qu'il refuserait.

use ent_types::dossier::{ContactUrgenceDto, ResponsableDto};
use ent_web_ui::{Selection, Squelette};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// Contact validé et autorisé à récupérer.
pub fn est_recuperateur(c: &ContactUrgenceDto) -> bool {
    c.peut_recuperer && c.statut == "valide"
}

pub const JOURS_SEMAINE: [&str; 7] = [
    "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche",
];

/// « le lundi, le jeudi » ; vide quand la personne peut venir tous les jours.
pub fn jours_en_clair(jours: &[i16]) -> String {
    jours
        .iter()
        .filter_map(|j| JOURS_SEMAINE.get(usize::try_from(*j - 1).ok()?))
        .map(|j| format!("le {j}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Options `(identifiant de la personne, « Prénom Nom (relation) »)`, triées, sans doublon de personne.
pub fn options_personnes(contacts: &[ContactUrgenceDto]) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = Vec::new();
    for c in contacts.iter().filter(|c| est_recuperateur(c)) {
        let id = c.personne.id.to_string();
        if v.iter().any(|(i, _)| *i == id) {
            continue;
        }
        let nom = format!(
            "{} {}",
            c.personne.prenom.clone().unwrap_or_default(),
            c.personne.nom
        )
        .trim()
        .to_string();
        let relation = c.relation.trim();
        let mut libelle = if relation.is_empty() {
            nom
        } else {
            format!("{nom} ({relation})")
        };
        if !c.jours_recuperation.is_empty() {
            libelle = format!(
                "{libelle} : seulement {}",
                jours_en_clair(&c.jours_recuperation)
            );
        }
        v.push((id, libelle));
    }
    v.sort_by(|a, b| a.1.cmp(&b.1));
    v
}

/// Titulaire de l'autorité parentale dont le lien est actif.
pub fn est_titulaire(r: &ResponsableDto) -> bool {
    r.autorite_parentale && r.actif
}

/// Options `(identifiant de la personne, « Prénom Nom (lien) »)` des titulaires actifs.
pub fn options_titulaires(responsables: &[ResponsableDto]) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = Vec::new();
    for r in responsables.iter().filter(|r| est_titulaire(r)) {
        let id = r.personne.id.to_string();
        if v.iter().any(|(i, _)| *i == id) {
            continue;
        }
        let nom = format!(
            "{} {}",
            r.personne.prenom.clone().unwrap_or_default(),
            r.personne.nom
        )
        .trim()
        .to_string();
        v.push((id, format!("{nom} ({})", r.lien)));
    }
    v.sort_by(|a, b| a.1.cmp(&b.1));
    v
}

/// Liste déroulante des titulaires de l'autorité parentale de `eleve` (demandeur d'un tiers, accord reçu hors ligne).
#[component]
pub fn SelecteurTitulaire(
    eleve: Uuid,
    #[prop(into)] id: String,
    #[prop(into)] libelle: String,
    valeur: RwSignal<String>,
) -> impl IntoView {
    let r = LocalResource::new(
        move || async move { session::client().responsables_eleve(eleve).await },
    );
    view! {
        {move || match r.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement des titulaires…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| r.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let mut options = vec![(String::new(), "Choisir…".to_string())];
                options.extend(options_titulaires(&l));
                view! { <Selection id=id.clone() libelle=libelle.clone() valeur=valeur options=options/> }.into_any()
            }
        }}
    }
}

/// Liste déroulante des personnes autorisées à récupérer `eleve`. `valeur` reçoit l'identifiant (texte) de la personne,
/// vide tant que rien n'est choisi.
#[component]
pub fn SelecteurPersonneRecuperation(
    eleve: Uuid,
    #[prop(into)] id: String,
    #[prop(into)] libelle: String,
    valeur: RwSignal<String>,
) -> impl IntoView {
    let contacts =
        LocalResource::new(
            move || async move { session::client().contacts_recuperation(eleve).await },
        );
    view! {
        {move || match contacts.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement des personnes autorisées…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| contacts.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let mut options = vec![(String::new(), "Choisir…".to_string())];
                options.extend(options_personnes(&l));
                let aucune = options.len() == 1;
                view! {
                    <Selection id=id.clone() libelle=libelle.clone() valeur=valeur options=options
                        aide=if aucune {
                            "Aucune personne validée n'est autorisée à récupérer cet élève : à valider dans son dossier.".to_string()
                        } else {
                            "Personnes validées dans le dossier de l'élève.".to_string()
                        }/>
                }.into_any()
            }
        }}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ent_types::dossier::PersonneDto;

    fn contact(n: u128, nom: &str, recup: bool, statut: &str, relation: &str) -> ContactUrgenceDto {
        ContactUrgenceDto {
            id: Uuid::from_u128(100 + n),
            personne: PersonneDto {
                id: Uuid::from_u128(n),
                nom: nom.into(),
                prenom: Some("Jo".into()),
                civilite: None,
                email: None,
                telephone: None,
                telephone_2: None,
                adresse: None,
                a_compte: false,
                represente_eleve: false,
                fusionnee_dans: None,
            },
            relation: relation.into(),
            ordre: 1,
            peut_recuperer: recup,
            jours_recuperation: Vec::new(),
            statut: statut.into(),
            commentaire: None,
        }
    }

    #[test]
    fn seules_les_personnes_validees_et_autorisees() {
        let l = vec![
            contact(1, "Martin", true, "valide", "oncle"),
            contact(2, "Durand", true, "propose", "voisine"),
            contact(3, "Petit", false, "valide", "ami"),
            contact(4, "Adam", true, "valide", ""),
            contact(1, "Martin", true, "valide", "oncle"),
        ];
        let o = options_personnes(&l);
        assert_eq!(
            o.len(),
            2,
            "un doublon, une non validée et une non autorisée sont écartés"
        );
        assert_eq!(o[0].1, "Jo Adam");
        assert_eq!(o[1].1, "Jo Martin (oncle)");
        assert!(est_recuperateur(&l[0]) && !est_recuperateur(&l[1]) && !est_recuperateur(&l[2]));
    }
}
