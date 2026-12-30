//! **Panneau latéral de l'assistant** (socle 30, lot CH5c), présent sur toutes les pages de la coquille pour le personnel qui a
//! `ia.utiliser`. Un bouton l'ouvre ; il propose une reformulation rapide, rappelle les dernières conversations et renvoie vers les
//! écrans complets.
//!
//! Règles d'écran : la mention « assistant automatique » est toujours visible dans le panneau ; le texte du modèle est rendu **en
//! texte**, jamais en HTML ; **rien n'est gardé** dans le navigateur (ni `localStorage`, ni historique : « Effacer » vide la réponse
//! affichée) ; le panneau ne charge rien tant qu'il est fermé ; Échap le ferme et rend le focus au bouton ; l'ENT reste complet
//! quand l'assistant est coupé ou en panne.

use ent_web_api::ia_types::{
    ConversationIaDto, DemandeTacheIaBody, EtatIaDto, ReponseTacheIaDto, TEXTE_IA_MAX,
};
use ent_web_ui::{
    Alerte, Badge, Bouton, EtatVide, Niveau, Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;

use super::modele::{liens_panneau, reformulation_recevable, titre_affiche, TACHE_REFORMULER};
use crate::noyau::droits_moteur::DroitsMoteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

const MENTION: &str = "Vous échangez avec un assistant automatique. Vérifiez toujours ce qu'il vous répond avant de l'utiliser.";
const ID_BOUTON: &str = "ia-panneau-ouvrir";
const ID_PANNEAU: &str = "ia-panneau";
const ID_TITRE: &str = "ia-panneau-titre";

/// Bouton flottant et panneau. N'affiche rien sans le droit `ia.utiliser` (affichage seulement : le serveur décide).
#[component]
pub fn PanneauAssistant(moteur: Signal<DroitsMoteur>) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let a_ouvert_une_fois = RwSignal::new(false);
    let peut = move || moteur.with(|m| m.a("ia.utiliser"));
    let fermer = move || {
        ouvert.set(false);
        focaliser(ID_BOUTON);
    };
    let basculer = move |_| {
        if ouvert.get_untracked() {
            fermer();
        } else {
            a_ouvert_une_fois.set(true);
            ouvert.set(true);
            focaliser(ID_TITRE);
        }
    };
    view! {
        {move || peut().then(|| view! {
            <div class="ia-panneau-zone">
                <button type="button" id=ID_BOUTON class="ia-panneau-bouton ui-btn ui-btn--primaire"
                    aria-expanded=move || ouvert.get().to_string() aria-controls=ID_PANNEAU
                    on:click=basculer>
                    "Assistant"
                </button>
                <aside id=ID_PANNEAU class="ia-panneau" aria-labelledby=ID_TITRE hidden=move || !ouvert.get()
                    on:keydown=move |ev| { if ev.key() == "Escape" { fermer(); } }>
                    <div class="ia-panneau-tete">
                        <h2 id=ID_TITRE tabindex="-1">"Assistant"</h2>
                        <Bouton variante=Variante::Secondaire libelle_accessible="Fermer le panneau de l'assistant"
                            on_click=Callback::new(move |_| fermer())>"Fermer"</Bouton>
                    </div>
                    <p class="ia-mention">{MENTION}</p>
                    // Rien n'est chargé tant que le panneau n'a pas été ouvert.
                    {move || a_ouvert_une_fois.get().then(|| view! { <CorpsPanneau moteur=moteur/> })}
                </aside>
            </div>
        })}
    }
}

/// Donne le focus à un élément après le prochain rendu (navigateur seulement).
fn focaliser(id: &'static str) {
    #[cfg(target_arch = "wasm32")]
    {
        use leptos::wasm_bindgen::JsCast;
        set_timeout(
            move || {
                if let Some(el) = document()
                    .get_element_by_id(id)
                    .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
                {
                    let _ = el.focus();
                }
            },
            std::time::Duration::from_millis(60),
        );
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = id;
}

#[component]
fn CorpsPanneau(moteur: Signal<DroitsMoteur>) -> impl IntoView {
    let charge = LocalResource::new(|| async {
        let c = session::client();
        let etat = c.ia_etat().await?;
        // Les conversations ne bloquent pas le panneau : un échec donne une liste vide.
        let conv = c.ia_conversations().await.unwrap_or_default();
        Ok::<_, ent_web_api::ApiError>((etat, conv))
    });
    view! {
        {move || match charge.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de l'assistant…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| charge.refetch())/>
            }.into_any(),
            Some(Ok((etat, _))) if etat.formation_a_suivre => view! {
                <super::formation::CarteFormation on_suivie=Callback::new(move |_| charge.refetch())/>
            }.into_any(),
            Some(Ok((etat, conv))) => view! { <ContenuPanneau etat=etat conversations=conv moteur=moteur/> }.into_any(),
        }}
    }
}

#[component]
fn ContenuPanneau(
    etat: EtatIaDto,
    conversations: Vec<ConversationIaDto>,
    moteur: Signal<DroitsMoteur>,
) -> impl IntoView {
    let liens = liens_panneau(
        moteur.with(|m| m.a("ia.journal.lire")),
        moteur.with(|m| m.a("ia.parametrer")),
    );
    let reformuler_ouvert = etat.actif
        && etat.modele_branche
        && etat
            .taches
            .iter()
            .any(|t| t.code == TACHE_REFORMULER && t.ouverte);
    let intro = if !etat.actif {
        view! {
            <EtatVide titre="L'assistant n'est pas activé"
                message=super::MESSAGE_NON_ACTIVE/>
        }
        .into_any()
    } else if !reformuler_ouvert {
        view! {
            <Alerte niveau=Niveau::Avertissement titre="La reformulation rapide n'est pas disponible.">
                <p>"Elle n'est pas ouverte au personnel, ou le modèle de langage n'est pas encore branché. Les autres écrans restent accessibles."</p>
            </Alerte>
        }
        .into_any()
    } else {
        view! { <ReformulationRapide/> }.into_any()
    };
    view! {
        {intro}
        <section class="ia-panneau-section" aria-labelledby="ia-panneau-conv">
            <h3 id="ia-panneau-conv">"Mes dernières conversations"</h3>
            {if conversations.is_empty() {
                view! { <p class="ia-mention">"Aucune conversation."</p> }.into_any()
            } else {
                view! {
                    <ul class="ia-panneau-liste">
                        {conversations.into_iter().take(5).map(|c| view! {
                            <li>
                                <a href="/web/assistant/conversations">{titre_affiche(&c.titre)}</a>
                                <span class="ia-mention">{format!(" (effacée le {})", c.effacer_apres.format("%d/%m/%Y"))}</span>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any()
            }}
        </section>
        <nav class="ia-panneau-section" aria-label="Écrans de l'assistant">
            <ul class="ia-panneau-liste">
                {liens.into_iter().map(|(libelle, adresse)| view! {
                    <li><a href=adresse>{libelle}</a></li>
                }).collect_view()}
            </ul>
        </nav>
    }
}

#[component]
fn ReformulationRapide() -> impl IntoView {
    let texte = RwSignal::new(String::new());
    let reponse = RwSignal::new(None::<ReponseTacheIaDto>);
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let envoyer = move |_| {
        if let Err(m) = reformulation_recevable(&texte.get()) {
            ecriture.erreur.set(Some(m.into()));
            return;
        }
        let b = DemandeTacheIaBody {
            texte: texte.get().trim().to_string(),
            intention: None,
        };
        reponse.set(None);
        ecriture.lancer(async move {
            session::client()
                .ia_lancer_tache(TACHE_REFORMULER, &b)
                .await
                .map_err(super::modele::erreur_assistant)
                .map(|r| {
                    reponse.set(Some(r));
                    "Texte reformulé.".to_string()
                })
        });
    };
    let effacer = move |_| {
        reponse.set(None);
        texte.set(String::new());
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="ia-panneau-section" aria-labelledby="ia-panneau-reformuler">
            <h3 id="ia-panneau-reformuler">"Reformuler un texte"</h3>
            <ZoneTexte id="ia-panneau-texte".to_string() libelle="Collez ou tapez votre texte".to_string() valeur=texte requis=true
                aide=format!("{TEXTE_IA_MAX} caractères au plus. Aucun nom d'élève, aucune donnée de santé : l'assistant ne voit que ce texte. Le texte n'est pas gardé ; la trace de la demande (qui, quand, quelle fonction) reste au journal de l'établissement.")/>
            <Bouton variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(envoyer)>"Reformuler"</Bouton>
        </section>
        {move || reponse.get().map(|r| view! {
            <section class="ia-panneau-section" aria-labelledby="ia-panneau-reponse" aria-live="polite">
                <h3 id="ia-panneau-reponse">"Proposition " <Badge libelle="Généré automatiquement" ton=TonEtat::Info/></h3>
                // Rendu en texte seulement : jamais de HTML venu du modèle.
                <p class="ia-reponse">{r.texte.clone()}</p>
                <p class="ia-mention">{r.mention.clone()}</p>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(effacer)>"Effacer la réponse"</Bouton>
            </section>
        })}
    }
}
