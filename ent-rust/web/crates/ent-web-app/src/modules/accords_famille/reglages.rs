//! Direction : choisir les autorisations demandées aux familles (`/web/autorisations/reglages`). Activer, lire le
//! texte, le publier. Sans publication, aucune famille n'a rien à signer.

use ent_web_api::{ApiError, AutorisationCatalogue};
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, Confirmation, EnTetePage, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageReglagesAutorisations() -> impl IntoView {
    let liste: LocalResource<Result<Vec<AutorisationCatalogue>, ApiError>> =
        LocalResource::new(|| async { session::client().accords_catalogue_etablissement().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <Title text="Autorisations demandées aux familles"/>
        <EnTetePage titre="Autorisations demandées aux familles".to_string()
            sous_titre="Activez celles dont vous avez besoin, relisez le texte, puis publiez-le.".to_string()/>
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! { <AccesRefuse message="Cet écran est réservé à la direction."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|a| view! { <Carte autorisation=a ecriture=ecriture/> }).collect_view().into_any(),
        }}
    }
}

#[component]
fn Carte(autorisation: AutorisationCatalogue, ecriture: Ecriture) -> impl IntoView {
    let AutorisationCatalogue {
        code,
        libelle,
        active,
    } = autorisation;
    if !active {
        let c = code.clone();
        return view! {
            <article class="pile carte">
                <h2 class="vs-section-titre">{libelle.clone()}</h2>
                <p><Badge libelle="Non demandée"/></p>
                <div class="abs-carte__actions">
                    <Bouton variante=Variante::Secondaire libelle_accessible=format!("Activer : {libelle}")
                        on_click=Callback::new(move |_| {
                            let c = c.clone();
                            ecriture.lancer(async move {
                                session::client().accords_activer(&c).await?;
                                Ok("Activée. Si son texte n'est pas encore publié, relisez-le puis publiez-le.".to_string())
                            });
                        })>"Activer"</Bouton>
                </div>
            </article>
        }
        .into_any();
    }
    let versions = {
        let code = code.clone();
        LocalResource::new(move || {
            let code = code.clone();
            async move { session::client().accords_versions(&code).await }
        })
    };
    let (id_publier, id_arreter) = (format!("publier-{code}"), format!("arreter-{code}"));
    let publier = RwSignal::new(false);
    let arreter = RwSignal::new(false);
    let publication = {
        let c = code.clone();
        Callback::new(move |_| {
            let c = c.clone();
            ecriture.lancer(async move {
                session::client().accords_publier(&c).await?;
                Ok("Texte publié : les familles peuvent répondre.".to_string())
            });
        })
    };
    let arret = {
        let c = code.clone();
        Callback::new(move |_| {
            let c = c.clone();
            ecriture.lancer(async move {
                session::client().accords_desactiver(&c).await?;
                Ok("Cette autorisation n'est plus demandée.".to_string())
            });
        })
    };
    view! {
        <article class="pile carte">
            <h2 class="vs-section-titre">{libelle}</h2>
            {move || versions.get().map(|r| match r {
                Err(e) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| versions.refetch())/> }.into_any(),
                Ok(mut v) => {
                    v.sort_by_key(|x| x.numero);
                    let Some(derniere) = v.pop() else { return ().into_any() };
                    let publiee = derniere.publiee_le.is_some();
                    let relue = derniere.texte_relu_le.is_some();
                    let numero = derniere.numero;
                    let c = code.clone();
                    view! {
                        <p>{if publiee {
                            view! { <Badge libelle="Demandée aux familles" ton=TonEtat::Ok/> }.into_any()
                        } else {
                            view! { <Badge libelle="Texte à publier" ton=TonEtat::Avertissement/> }.into_any()
                        }}</p>
                        <p class="texte-attenue">{derniere.texte}</p>
                        <div class="abs-carte__actions">
                            {(!publiee).then(|| view! { <Bouton on_click=Callback::new(move |_| publier.set(true))>"Publier ce texte"</Bouton> })}
                            {(publiee && !relue).then(|| view! {
                                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                    let c = c.clone();
                                    ecriture.lancer(async move {
                                        session::client().accords_relire(&c, numero).await?;
                                        Ok("Texte marqué comme relu.".to_string())
                                    });
                                })>"J'ai relu ce texte"</Bouton>
                            })}
                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| arreter.set(true))>"Ne plus demander"</Bouton>
                        </div>
                    }.into_any()
                }
            })}
            <Confirmation ouvert=publier id=id_publier titre="Publier ce texte ?"
                message="Les familles concernées pourront le signer. Une modification créera une nouvelle version."
                libelle_confirmer="Publier" libelle_annuler="Retour" on_confirmer=publication/>
            <Confirmation ouvert=arreter id=id_arreter titre="Ne plus demander ?"
                message="Les familles ne la verront plus et l'ENT n'en tiendra plus compte : ce qui demande cet accord sera refusé. Les réponses déjà données sont conservées."
                libelle_confirmer="Ne plus demander" libelle_annuler="Retour" danger=true on_confirmer=arret/>
        </article>
    }
    .into_any()
}
