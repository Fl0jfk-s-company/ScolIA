//! Régimes d'engagement (socle 49, lot RH23) : `/web/rh/regimes` (revue annuelle, effectifs par régime) et
//! `/web/rh/mes-engagements` (qui me paie, sans aucun montant). Le serveur déduit le régime d'un engagement, refuse les
//! combinaisons illégales et masque les effectifs trop faibles ; l'écran propose, confirme, et montre ce que le serveur répond.
//! Droits : `rh.regime.lire` ou `rh.regime.confirmer` (revue) ; chacun lit ses propres engagements.

pub mod modele;

use ent_web_ui::{AccesRefuse, Badge, Bouton, EnTetePage, EtatVide, Squelette, TonEtat, Variante};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::phrases_rh::phrase_effectif;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;
use modele::{
    libelle_nature_engagement, libelle_regime, libelle_traitement, phrase_a_revoir,
    phrase_mon_engagement, phrase_periode, regime_a_confirmer, ton_motif,
};

#[component]
pub fn PageRegimes() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    view! {
        <Title text="Régimes d'engagement"/>
        <EnTetePage
            surtitre="Ressources humaines".to_string()
            titre="Régimes d'engagement".to_string()
            sous_titre="Qui est engagé sous quel régime, qui le paie, et ce que ScolIA en fait.".to_string()
        />
        {move || if droits.get().personnel && moteur.get().peut_lire_regimes_rh() {
            view! { <Revue/> }.into_any()
        } else {
            view! { <AccesRefuse message="Cette page est réservée à qui suit les régimes d'engagement."/> }.into_any()
        }}
    }
}

#[component]
fn Revue() -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let a_revoir = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().rh_regimes_a_revoir(aujourdhui()).await }
    });
    let effectifs = LocalResource::new(move || {
        let _ = version.get();
        async move {
            session::client()
                .rh_effectifs_par_regime(aujourdhui())
                .await
        }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="rhe-section" aria-labelledby="reg-revoir">
            <h2 id="reg-revoir" class="vs-section-titre">"À examiner"</h2>
            {move || match a_revoir.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement de la revue…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| a_revoir.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Tout est en ordre" message="Chaque engagement a un régime confirmé."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|e| {
                            let engagement = e.engagement_id;
                            let propose = e.motif == "a_confirmer";
                            let phrase = phrase_a_revoir(&e);
                            let ton = ton_motif(&e.motif);
                            let libelle = if propose { "À confirmer" } else { "Sans régime" };
                            view! {
                                <li class="rhe-ligne">
                                    <strong>{phrase}</strong>
                                    <Badge libelle=libelle ton=ton/>
                                    {move || moteur.get().peut_confirmer_regimes_rh().then(|| {
                                        if propose {
                                            view! {
                                                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                                    ecriture.lancer(async move {
                                                        let c = session::client();
                                                        let regimes = c.rh_regimes_engagement(engagement).await?;
                                                        match regime_a_confirmer(&regimes) {
                                                            Some(r) => {
                                                                c.rh_confirmer_regime(r.id).await?;
                                                                Ok("Régime confirmé.".to_string())
                                                            }
                                                            None => Ok("Aucun régime proposé à confirmer.".to_string()),
                                                        }
                                                    });
                                                })>"Confirmer le régime proposé"</Bouton>
                                            }.into_any()
                                        } else {
                                            view! {
                                                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                                    ecriture.lancer(async move {
                                                        session::client().rh_proposer_regime(engagement, aujourdhui()).await?;
                                                        Ok("Régime proposé d'après la nature et l'employeur de l'engagement.".to_string())
                                                    });
                                                })>"Proposer le régime"</Bouton>
                                            }.into_any()
                                        }
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
        <section class="rhe-section" aria-labelledby="reg-eff">
            <h2 id="reg-eff" class="vs-section-titre">"Effectifs par régime"</h2>
            {move || match effectifs.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des effectifs…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| effectifs.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun engagement" message="Aucun régime n'est encore confirmé."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|e| view! {
                            <li class="rhe-ligne">
                                <strong>{libelle_regime(&e.regime_juridique)}</strong>
                                <span>{libelle_traitement(&e.traitement)}</span>
                                <span>{phrase_effectif(e.effectif, e.masque)}</span>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
pub fn PageMesEngagements() -> impl IntoView {
    let droits = use_droits();
    view! {
        <Title text="Mes engagements"/>
        <EnTetePage
            surtitre="Ressources humaines".to_string()
            titre="Mes engagements".to_string()
            sous_titre="Mon dossier, mes engagements et qui me paie. Aucun montant n'est affiché ici.".to_string()
        />
        {move || if droits.get().personnel {
            view! { <MesEngagements/> }.into_any()
        } else {
            view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any()
        }}
    }
}

#[component]
fn MesEngagements() -> impl IntoView {
    let liste = LocalResource::new(move || async move {
        session::client().rh_mes_engagements(aujourdhui()).await
    });
    view! {
        <section class="rhe-section" aria-labelledby="meng-titre">
            <h2 id="meng-titre" class="vs-section-titre">"Mes engagements"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement de mes engagements…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun engagement" message="Aucun engagement n'est enregistré à votre nom."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|e| {
                            let phrase = phrase_mon_engagement(&e);
                            let (libelle, ton) = if e.confirme {
                                ("Confirmé", TonEtat::Ok)
                            } else {
                                ("À confirmer", TonEtat::Avertissement)
                            };
                            view! {
                                <li class="rhe-ligne">
                                    <strong>{libelle_nature_engagement(&e.nature_engagement)}</strong>
                                    <span class="texte-attenue">{phrase_periode(e.du, e.au)}</span>
                                    <span>{phrase}</span>
                                    <Badge libelle=libelle ton=ton/>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}
