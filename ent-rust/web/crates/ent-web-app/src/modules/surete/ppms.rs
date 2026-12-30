//! **PPMS** (`/web/ppms`, socle 14, AS9) : les consignes et le référentiel de mise en sûreté. Tout personnel lit ;
//! les porteurs de `accueil.alerte` écrivent.

use ent_types::accueil::{PpmsElementDto, PpmsSaisieDto, RUBRIQUES_PPMS};
use ent_web_ui::{Bouton, ChampTexte, Confirmation, EnTetePage, Selection, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::{libelle, ALERTES};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PagePpms() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let moteur = use_droits_moteur();
    let gere = Memo::new(move |_| moteur.get().a("accueil.alerte"));
    let edition = RwSignal::new(None::<PpmsElementDto>);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().ppms().await }
    });
    view! {
        <Title text="Consignes PPMS"/>
        <EnTetePage
            surtitre="Sûreté".to_string()
            titre="Consignes PPMS".to_string()
            sous_titre="Ce que chacun doit faire et savoir en cas de danger.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement du PPMS…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p>"Aucune consigne enregistrée."</p> }.into_any(),
            Some(Ok(l)) => RUBRIQUES_PPMS.iter().filter_map(|(code, nom)| {
                let els: Vec<_> = l.iter().filter(|e| e.rubrique == *code).cloned().collect();
                (!els.is_empty()).then(|| view! {
                    <section class="pile">
                        <h2 class="vs-section-titre">{*nom}</h2>
                        {els.into_iter().map(|e| view! { <Element e=e gere=gere edition=edition ecriture=ecriture/> }).collect_view()}
                    </section>
                })
            }).collect_view().into_any(),
        }}
        <Show when=move || gere.get()>
            {move || view! { <Formulaire edition=edition element=edition.get() ecriture=ecriture/> }}
        </Show>
    }
}

#[component]
fn Element(
    e: PpmsElementDto,
    gere: Memo<bool>,
    edition: RwSignal<Option<PpmsElementDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = e.id;
    let ouvert = RwSignal::new(false);
    let supprimer = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client().supprimer_ppms(id).await?;
            Ok("Élément supprimé.".to_string())
        })
    });
    let titre = match &e.nature {
        Some(n) => format!("{} ({})", e.titre, libelle(&ALERTES, n)),
        None => e.titre.clone(),
    };
    let copie = e.clone();
    view! {
        <article>
            <h3>{titre}</h3>
            <p class="dis-texte">{e.contenu.clone()}</p>
            <Show when=move || gere.get()>
                <div class="dis-actions">
                    <Bouton variante=Variante::Discret on_click=Callback::new({ let c = copie.clone(); move |_| edition.set(Some(c.clone())) })>"Modifier"</Bouton>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.set(true))>"Supprimer"</Bouton>
                </div>
            </Show>
            <Confirmation ouvert=ouvert id=format!("ppms-sup-{id}") titre="Supprimer cet élément ?"
                message="Il disparaît pour tout le personnel." libelle_confirmer="Supprimer" danger=true on_confirmer=supprimer/>
        </article>
    }
}

#[component]
fn Formulaire(
    edition: RwSignal<Option<PpmsElementDto>>,
    element: Option<PpmsElementDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id: Option<Uuid> = element.as_ref().map(|e| e.id);
    let rubrique = RwSignal::new(
        element
            .as_ref()
            .map_or_else(|| "fiche_reflexe".to_string(), |e| e.rubrique.clone()),
    );
    let nature = RwSignal::new(
        element
            .as_ref()
            .and_then(|e| e.nature.clone())
            .unwrap_or_default(),
    );
    let titre = RwSignal::new(
        element
            .as_ref()
            .map(|e| e.titre.clone())
            .unwrap_or_default(),
    );
    let contenu = RwSignal::new(
        element
            .as_ref()
            .map(|e| e.contenu.clone())
            .unwrap_or_default(),
    );
    let ordre = element.as_ref().map_or(0, |e| e.ordre);
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let b = PpmsSaisieDto {
            rubrique: rubrique.get_untracked(),
            nature: Some(nature.get_untracked()).filter(|n| !n.is_empty()),
            titre: titre.get_untracked(),
            contenu: contenu.get_untracked(),
            ordre,
        };
        ecriture.lancer(async move {
            match id {
                Some(id) => session::client().modifier_ppms(id, &b).await?,
                None => session::client().creer_ppms(&b).await?,
            }
            edition.try_set(None);
            Ok("Consigne enregistrée.".to_string())
        });
    };
    let natures: Vec<(String, String)> =
        std::iter::once((String::new(), "Toutes les alertes".to_string()))
            .chain(ALERTES.iter().map(|(c, l)| (c.to_string(), l.to_string())))
            .collect();
    view! {
        <section aria-labelledby="ppms-form">
            <h2 id="ppms-form" class="vs-section-titre">{if id.is_some() { "Modifier" } else { "Ajouter" }}</h2>
            <form on:submit=envoyer novalidate=true>
                <Selection id="ppms-rubrique" libelle="Rubrique" valeur=rubrique
                    options={RUBRIQUES_PPMS.iter().map(|(c, l)| (c.to_string(), l.to_string())).collect::<Vec<_>>()}/>
                <Selection id="ppms-nature" libelle="Alerte concernée" valeur=nature options=natures/>
                <ChampTexte id="ppms-titre" libelle="Titre" valeur=titre/>
                <label for="ppms-contenu">"Contenu"</label>
                <textarea id="ppms-contenu" rows="6" maxlength="4000" prop:value=move || contenu.get()
                    on:input=move |ev| contenu.set(event_target_value(&ev))></textarea>
                <div class="dis-actions">
                    <Bouton soumettre=true variante=Variante::Primaire>"Enregistrer"</Bouton>
                    {id.is_some().then(|| view! { <Bouton variante=Variante::Discret on_click=Callback::new(move |_| edition.set(None))>"Annuler"</Bouton> })}
                </div>
            </form>
        </section>
    }
}
