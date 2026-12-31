//! Aide à la saisie des adresses et des communes (socle 9, lot X4 bis) : des propositions tirées des référentiels
//! chargés chez nous, jamais imposées. Sans référentiel chargé, ou hors connexion à l'ENT, le formulaire se saisit
//! comme avant.

use ent_web_api::{AdresseRef, CommuneRef};
use leptos::prelude::*;

use crate::noyau::session;

/// La ligne « numéro et voie » d'une proposition.
pub fn ligne_voie(a: &AdresseRef) -> String {
    format!("{} {}", a.numero, a.voie).trim().to_string()
}

pub fn libelle_adresse(a: &AdresseRef) -> String {
    format!("{}, {} {}", ligne_voie(a), a.code_postal, a.commune)
}

/// Propositions sous un champ « voie ». Avec `code` et `commune`, ils sont remplis à part ; sans eux, le champ
/// reçoit l'adresse entière. `cog` retient (code INSEE, nom de commune) de la proposition choisie.
#[component]
pub fn SuggestionAdresse(
    voie: RwSignal<String>,
    #[prop(optional)] code: Option<RwSignal<String>>,
    #[prop(optional)] commune: Option<RwSignal<String>>,
    #[prop(optional)] cog: Option<RwSignal<(String, String)>>,
    /// Famille en préinscription : les propositions passent par son lien, pas par une session.
    #[prop(optional)]
    preinscription: Option<RwSignal<ent_web_api::ClientPreinscription>>,
) -> impl IntoView {
    // Dernière valeur posée par un clic, ou déjà enregistrée : elle n'est pas recherchée.
    let choisie = RwSignal::new(voie.get_untracked());
    let trouvees = LocalResource::new(move || {
        let q = voie.get();
        let cp = code.map(|c| c.get()).unwrap_or_default();
        let ignorer = q.trim().chars().count() < 3 || q == choisie.get();
        async move {
            if ignorer {
                return Vec::new();
            }
            match preinscription {
                Some(c) => c.get_untracked().adresses(q.trim(), cp.trim()).await,
                None => {
                    session::client()
                        .referentiel_adresses(q.trim(), cp.trim())
                        .await
                }
            }
            .unwrap_or_default()
        }
    });
    view! {
        {move || {
            let l = trouvees.get().unwrap_or_default();
            (!l.is_empty() && voie.get() != choisie.get()).then(|| view! {
                <ul class="pile" aria-label="Adresses proposées">
                    {l.into_iter().take(6).map(|a| {
                        let texte = libelle_adresse(&a);
                        let poser = move |_| {
                            let entiere = code.is_none() || commune.is_none();
                            let v = if entiere { libelle_adresse(&a) } else { ligne_voie(&a) };
                            choisie.set(v.clone());
                            voie.set(v);
                            if let Some(c) = code { c.set(a.code_postal.clone()); }
                            if let Some(c) = commune { c.set(a.commune.clone()); }
                            if let Some(c) = cog { c.set((a.code_insee.clone(), a.commune.clone())); }
                        };
                        view! { <li><button type="button" class="ui-btn ui-btn--discret" on:click=poser>{texte}</button></li> }
                    }).collect_view()}
                </ul>
            })
        }}
    }
}

/// Propositions sous un champ « commune ». `actuelles` écarte les communes disparues (adresse d'aujourd'hui).
#[component]
pub fn SuggestionCommune(
    commune: RwSignal<String>,
    #[prop(optional)] actuelles: bool,
) -> impl IntoView {
    let choisie = RwSignal::new(commune.get_untracked());
    let trouvees = LocalResource::new(move || {
        let q = commune.get();
        let ignorer = q.trim().chars().count() < 2 || q == choisie.get();
        async move {
            if ignorer {
                return Vec::<CommuneRef>::new();
            }
            session::client()
                .referentiel_communes(q.trim())
                .await
                .unwrap_or_default()
        }
    });
    view! {
        {move || {
            let l: Vec<CommuneRef> = trouvees.get().unwrap_or_default().into_iter()
                .filter(|c| !actuelles || c.disparue_le.is_none()).take(6).collect();
            (!l.is_empty() && commune.get() != choisie.get() && !l.iter().any(|c| c.libelle == commune.get())).then(|| view! {
                <ul class="pile" aria-label="Communes proposées">
                    {l.into_iter().map(|c| {
                        let texte = format!("{} ({}){}", c.libelle, c.departement, if c.disparue_le.is_some() { ", ancienne commune" } else { "" });
                        let nom = c.libelle;
                        let poser = move |_| { choisie.set(nom.clone()); commune.set(nom.clone()); };
                        view! { <li><button type="button" class="ui-btn ui-btn--discret" on:click=poser>{texte}</button></li> }
                    }).collect_view()}
                </ul>
            })
        }}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn libelles() {
        let a = AdresseRef {
            numero: "12bis".into(),
            voie: "rue des Lilas".into(),
            code_postal: "69001".into(),
            commune: "Lyon".into(),
            code_insee: "69381".into(),
        };
        assert_eq!(libelle_adresse(&a), "12bis rue des Lilas, 69001 Lyon");
        assert_eq!(
            ligne_voie(&AdresseRef {
                numero: String::new(),
                ..a
            }),
            "rue des Lilas"
        );
    }
}
