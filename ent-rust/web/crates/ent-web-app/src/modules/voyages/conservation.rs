//! Conservation et purge des données de voyage (lot V15a), geste de direction : durées par catégorie (raccourcir
//! seulement), ce qui est à purger, purge et historique. L'écran n'ajoute aucune règle (droit, durées minimales,
//! catégories purgeables : serveur). Rien n'est envoyé aux familles.

use ent_web_ui::{Bouton, ChampTexte, EnTetePage, LienBouton, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele_conservation::{
    a_purger, composer_duree, description_categorie, ligne_purge, ligne_regle,
};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::session;

#[component]
pub fn PageConservation() -> impl IntoView {
    let regles = LocalResource::new(|| async { session::client().voyage_conservation().await });
    let echeances =
        LocalResource::new(|| async { session::client().voyage_conservation_echeances().await });
    let purges =
        LocalResource::new(|| async { session::client().voyage_conservation_purges().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        regles.refetch();
        echeances.refetch();
        purges.refetch();
    }));
    view! {
        <Title text="Conservation des données de voyage"/>
        <EnTetePage
            surtitre="Sorties et voyages".to_string()
            titre="Conservation des données".to_string()
            sous_titre="Combien de temps chaque catégorie est gardée, et ce qui doit être purgé.".to_string()
        />
        <LienBouton href=navigation::VOYAGES.to_string() variante=Variante::Secondaire>"Retour aux sorties"</LienBouton>
        <RetourEcriture ecriture=ecriture/>
        {move || match regles.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des durées…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| regles.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let e = echeances.get().and_then(|x| x.ok()).unwrap_or_default();
                view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|r| {
                            let n = a_purger(&e, &r.categorie);
                            let texte = ligne_regle(&r);
                            view! { <Regle r=r texte=texte a_purger=n ecriture=ecriture/> }
                        }).collect_view()}
                    </ul>
                }.into_any()
            }
        }}
        <section aria-labelledby="voy-purges">
            <h2 id="voy-purges" class="vs-section-titre">"Purges réalisées"</h2>
            {move || match purges.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement de l'historique…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| purges.refetch())/> }.into_any(),
                Some(Ok(p)) if p.is_empty() => view! { <p class="texte-attenue">"Aucune purge pour le moment."</p> }.into_any(),
                Some(Ok(p)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {p.iter().map(|x| view! { <li class="voy-ligne">{ligne_purge(x)}</li> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Regle(
    r: ent_types::voyages::ConservationRegleDto,
    texte: String,
    a_purger: i64,
    ecriture: Ecriture,
) -> impl IntoView {
    let jours = RwSignal::new(r.duree_jours.to_string());
    let erreur = RwSignal::new(None::<String>);
    let categorie = r.categorie.clone();
    let c2 = categorie.clone();
    let (modifiable, purge_ici) = (r.modifiable, r.purge_ici);
    let description = description_categorie(&r.categorie);
    view! {
        <li class="voy-ligne">
            <span>{texte}</span>
            {description.map(|d| view! { <span class="texte-attenue">{d}</span> })}
            {purge_ici.then(|| view! { <span>{format!(" · {a_purger} à purger")}</span> })}
            {modifiable.then(|| view! {
                <ChampTexte id=format!("voy-cons-{categorie}") libelle="Durée en jours (raccourcir seulement)" valeur=jours genre="number"/>
                {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new({
                    let c = c2.clone();
                    move |_| match composer_duree(&jours.get_untracked()) {
                        Err(m) => erreur.set(Some(m)),
                        Ok(j) => {
                            erreur.set(None);
                            let c = c.clone();
                            ecriture.lancer(async move {
                                session::client().voyage_conservation_regler(&c, j).await?;
                                Ok("Durée de conservation enregistrée.".to_string())
                            })
                        }
                    }
                })>"Enregistrer la durée"</Bouton>
            })}
            {(purge_ici && a_purger > 0).then(|| {
                let c = c2.clone();
                view! {
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let c = c.clone();
                        ecriture.lancer(async move {
                            let p = session::client().voyage_conservation_purger(&c).await?;
                            Ok(format!("{} ligne(s) purgée(s), {} objet(s) à retirer du stockage.", p.nb_lignes, p.objets.len()))
                        })
                    })>"Purger maintenant"</Bouton>
                }
            })}
        </li>
    }
}
