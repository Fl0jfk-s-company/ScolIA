//! « Trombinoscope et fiches d'urgence » : `/web/documents/imprimes`. Une classe, un PDF. Le serveur vérifie les
//! droits élève par élève ; l'écran dit combien d'élèves ont été laissés de côté.

use ent_web_api::Imprime;
use ent_web_ui::{
    AccesRefuse, Alerte, Bouton, ChampTexte, EnTetePage, Niveau, Selection, Squelette,
};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageImprimes() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Trombinoscope et fiches d'urgence"/>
        <EnTetePage
            surtitre="Documents".to_string()
            titre="Trombinoscope et fiches d'urgence".to_string()
            sous_titre="Une classe, un PDF à imprimer.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => {
                view! { <AccesRefuse message="Cette page est réservée au personnel de l'établissement."/> }.into_any()
            }
            Some(Ok(_)) => view! { <Formulaire/> }.into_any(),
        }}
    }
}

#[component]
fn Formulaire() -> impl IntoView {
    let classe = RwSignal::new(String::new());
    let contexte = RwSignal::new("sortie".to_string());
    let lien = RwSignal::new(None::<Imprime>);
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| ()));
    let produire = move |fiches: bool| {
        lien.set(None);
        let c = classe.get_untracked().trim().to_string();
        if c.is_empty() {
            erreur.set(Some("Indiquez la classe.".to_string()));
            return;
        }
        erreur.set(None);
        let ctx = contexte.get_untracked();
        ecriture.lancer(async move {
            let api = session::client();
            let r = if fiches {
                api.fiches_urgence_pdf(&c, &ctx).await?
            } else {
                api.trombinoscope_pdf(&c).await?
            };
            let message = if r.ecartes > 0 {
                format!(
                    "Document prêt. {} élève(s) absent(s) : vous n'avez pas accès à leur fiche.",
                    r.ecartes
                )
            } else {
                "Document prêt.".to_string()
            };
            lien.set(Some(r));
            Ok(message)
        });
    };
    view! {
        <div class="pile">
        <ChampTexte id="im-classe" libelle="Classe (ex. 3C)" valeur=classe/>
        <Selection id="im-contexte" libelle="Fiches d'urgence pour" valeur=contexte
            options=vec![
                ("sortie".to_string(), "Une sortie".to_string()),
                ("classe".to_string(), "La classe".to_string()),
                ("nuit".to_string(), "Une nuit sur place".to_string()),
            ]/>
        <div class="ui-barre-action">
            <Bouton on_click=Callback::new(move |_| produire(false))>"Trombinoscope"</Bouton>
            <Bouton on_click=Callback::new(move |_| produire(true))>"Fiches d'urgence"</Bouton>
        </div>
        <p class="texte-attenue">
            "Les photos refusées par les familles ne sont pas imprimées. Les fiches d'urgence sont confidentielles : \
             chaque impression est journalisée, détruisez-les après usage."
        </p>
        {move || erreur.get().map(|e| view! { <Alerte niveau=Niveau::Erreur titre=e/> })}
        <RetourEcriture ecriture=ecriture/>
        {move || lien.get().map(|r| view! {
            <p>
                <a class="ui-bouton" href=format!("data:application/pdf;base64,{}", r.pdf_base64) download=r.nom.clone()>
                    "Enregistrer le PDF"
                </a>
            </p>
        })}
        </div>
    }
}
