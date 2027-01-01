//! Réglages d'inclusion (socle 35, W1b) : `/web/inclusion/parametres`. Lecture : direction et référents ; le mode du
//! document est réservé à la direction (le référent le voit, ne le change pas : le serveur refuse). Charge **une
//! fois** (lecture tracée) ; 409 = réglages modifiés ailleurs : relecture proposée sans perdre la saisie d'office.

use ent_types::inclusion::ParametresInclusionDto;
use ent_web_ui::{
    AccesRefuse, Alerte, Bouton, ChampTexte, EnTetePage, GroupeChoix, Niveau, Selection, Squelette,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use super::confiance::ReglagePersonneDeConfiance;
use super::parametres_modele::{
    change_le_mode, est_par_defaut, modes, organisations, verifier, Saisie, DELAI_MAX, DELAI_MIN,
    LIBELLE_MAX, RAPPEL_MAX, RAPPEL_MIN,
};
use crate::composants_metier::confirmation_detaillee::ConfirmationDetaillee;
use crate::noyau::acces_inclusion::AccesInclusion;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageParametresInclusion() -> impl IntoView {
    let acces = LocalResource::new(|| async { session::client().inclusion_mes_acces().await });
    view! {
        <Title text="Réglages de l'inclusion"/>
        <EnTetePage
            surtitre="Inclusion".to_string()
            titre="Réglages de l'inclusion".to_string()
            sous_titre="Rappels, délais et organisation de l'établissement.".to_string()
        />
        {move || match acces.get() {
            None => view! { <Squelette lignes=3 libelle="Vérification de vos accès…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| acces.refetch())/> }.into_any(),
            Some(Ok(dto)) => {
                let a = AccesInclusion::new(dto);
                if a.gere() {
                    view! { <Chargement direction=a.direction()/> <ReglagePersonneDeConfiance/> }.into_any()
                } else {
                    view! { <AccesRefuse message="Les réglages de l'inclusion sont réservés à la direction et aux référents de l'inclusion."/> }.into_any()
                }
            }
        }}
    }
}

#[component]
fn Chargement(direction: bool) -> impl IntoView {
    let lu = LocalResource::new(|| async { session::client().inclusion_parametres().await });
    view! {
        {move || match lu.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des réglages…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lu.refetch())/> }.into_any(),
            Some(Ok(p)) => view! { <Formulaire lu=p direction=direction relire=Callback::new(move |_| lu.refetch())/> }.into_any(),
        }}
    }
}

#[component]
fn Formulaire(lu: ParametresInclusionDto, direction: bool, relire: Callback<()>) -> impl IntoView {
    let depart = Saisie::depuis(&lu);
    let mode = RwSignal::new(depart.mode);
    let rappel = RwSignal::new(depart.rappel);
    let delai = RwSignal::new(depart.delai);
    let organisation = RwSignal::new(depart.organisation);
    let libelle = RwSignal::new(depart.libelle);
    let err_rappel = RwSignal::new(None::<String>);
    let err_delai = RwSignal::new(None::<String>);
    let err_libelle = RwSignal::new(None::<String>);
    let err_mode = RwSignal::new(None::<String>);
    let confirmer = RwSignal::new(false);
    let lu = StoredValue::new(lu);
    let ecriture = Ecriture::nouveau(relire);
    let saisie = move || Saisie {
        mode: mode.get_untracked(),
        rappel: rappel.get_untracked(),
        delai: delai.get_untracked(),
        organisation: organisation.get_untracked(),
        libelle: libelle.get_untracked(),
    };
    let envoyer = Callback::new(move |_| {
        let s = saisie();
        match lu.with_value(|l| verifier(&s, l, direction)) {
            Ok(corps) => ecriture.lancer(async move {
                session::client()
                    .inclusion_modifier_parametres(&corps)
                    .await
                    .map(|_| "Réglages enregistrés.".to_string())
            }),
            Err(e) => {
                err_mode.set(e.mode);
                err_rappel.set(e.rappel);
                err_delai.set(e.delai);
                err_libelle.set(e.libelle);
            }
        }
    });
    let valider = move |_| {
        let s = saisie();
        let (ok, change) =
            lu.with_value(|l| (verifier(&s, l, direction).is_ok(), change_le_mode(&s, l)));
        if ok && change {
            confirmer.set(true);
        } else {
            envoyer.run(());
        }
    };
    let par_defaut = lu.with_value(est_par_defaut);
    view! {
        {par_defaut.then(|| view! {
            <Alerte niveau=Niveau::Info titre="Aucun réglage n'a encore été enregistré : les valeurs affichées sont celles par défaut."/>
        })}
        <RetourEcriture ecriture=ecriture/>
        <section aria-labelledby="inc-p-titre">
            <h2 id="inc-p-titre" class="vs-section-titre">"Réglages"</h2>
            <GroupeChoix nom="inc-p-mode" legende="Mode du document" valeur=mode options=modes() desactive=!direction/>
            {(!direction).then(|| view! { <p class="texte-attenue">"Seule la direction change le mode du document."</p> })}
            {move || err_mode.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <ChampTexte
                id="inc-p-rappel"
                libelle="Rappel avant échéance (jours)"
                valeur=rappel
                genre="number"
                inputmode="numeric"
                aide=format!("De {RAPPEL_MIN} à {RAPPEL_MAX} jours.")
                erreur=err_rappel
                requis=true
            />
            <ChampTexte
                id="inc-p-delai"
                libelle="Délai de convocation (jours)"
                valeur=delai
                genre="number"
                inputmode="numeric"
                aide=format!("De {DELAI_MIN} à {DELAI_MAX} jours avant la réunion.")
                erreur=err_delai
                requis=true
            />
            <Selection id="inc-p-orga" libelle="Organisation des AESH" valeur=organisation options=organisations()/>
            <ChampTexte
                id="inc-p-libelle"
                libelle="Nom de l'organisation (facultatif)"
                valeur=libelle
                aide=format!("{LIBELLE_MAX} caractères au plus, sur une ligne. Suppose le type ci-dessus.")
                erreur=err_libelle
            />
            <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get()) on_click=Callback::new(valider)>
                "Enregistrer les réglages"
            </Bouton>
            <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get()) on_click=relire>
                "Relire les réglages"
            </Bouton>
        </section>
        <ConfirmationDetaillee
            ouvert=confirmer
            id="inc-p-confirmer"
            titre="Changer le mode du document ?"
            message="Le mode du document engage tout l'établissement."
            libelle_confirmer="Changer le mode"
            on_confirmer=envoyer
        />
    }
}
