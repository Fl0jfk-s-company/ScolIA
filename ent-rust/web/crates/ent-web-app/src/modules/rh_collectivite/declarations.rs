//! Formulaires de déclaration des agents de la collectivité (socle 49, RH26) : habilitation, équipement de protection remis,
//! accident de service. La personne se choisit **par son nom** dans l'annuaire interne ; aucun identifiant n'est saisi ni
//! affiché. Un accident n'est qu'un fait (date, lieu, catégorie) : aucune description, aucune lésion (R-RH6).

use ent_types::personnels::AgentResumeDto;
use ent_web_api::ApiError;
use ent_web_ui::{Bouton, ChampTexte, Selection, Squelette, Variante};
use leptos::prelude::*;

use super::modele::{
    composer_accident, composer_epi, composer_habilitation, libelle_categorie_accident,
    libelle_epi, libelle_habilitation, libelle_lieu, options_de, CATEGORIES_ACCIDENT, EPIS,
    HABILITATIONS, LIEUX,
};
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

#[component]
pub fn Declarations(ecriture: Ecriture) -> impl IntoView {
    let annuaire = LocalResource::new(|| async {
        let mut a = session::client().absp_annuaire().await?;
        a.retain(|x| x.etat == "actif");
        a.sort_by(|x, y| x.nom_affiche.cmp(&y.nom_affiche));
        Ok::<Vec<AgentResumeDto>, ApiError>(a)
    });
    view! {
        {move || match annuaire.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de l'annuaire…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| annuaire.refetch())/> }.into_any(),
            Some(Ok(a)) => {
                let mut options = vec![(String::new(), "Choisir…".to_string())];
                options.extend(a.into_iter().map(|x| (x.agent_id.to_string(), x.nom_affiche)));
                view! { <Formulaires ecriture=ecriture agents=options/> }.into_any()
            }
        }}
    }
}

#[component]
fn Formulaires(ecriture: Ecriture, agents: Vec<(String, String)>) -> impl IntoView {
    let (ha_agent, ha_type, ha_du, ha_au) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    let (ep_agent, ep_cat, ep_le, ep_renouv) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    let (ac_agent, ac_le, ac_lieu, ac_cat) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    let options_hab = options_de(&HABILITATIONS, libelle_habilitation);
    let options_epi = options_de(&EPIS, libelle_epi);
    let options_lieu = options_de(&LIEUX, libelle_lieu);
    let options_cat = options_de(&CATEGORIES_ACCIDENT, libelle_categorie_accident);
    let (agents_hab, agents_epi, agents_acc) = (agents.clone(), agents.clone(), agents);

    let envoyer_hab = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let saisie = composer_habilitation(
            &ha_agent.get_untracked(),
            &ha_type.get_untracked(),
            &ha_du.get_untracked(),
            &ha_au.get_untracked(),
        );
        ecriture.lancer(async move {
            let (a, t, o, j) = saisie.map_err(ApiError::Invalide)?;
            session::client()
                .rh_declarer_habilitation(a, &t, o, j)
                .await?;
            ha_type.set(String::new());
            ha_du.set(String::new());
            ha_au.set(String::new());
            Ok("Habilitation enregistrée.".to_string())
        });
    };
    let envoyer_epi = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let saisie = composer_epi(
            &ep_agent.get_untracked(),
            &ep_cat.get_untracked(),
            &ep_le.get_untracked(),
            &ep_renouv.get_untracked(),
        );
        ecriture.lancer(async move {
            let (a, c, r, n) = saisie.map_err(ApiError::Invalide)?;
            session::client().rh_remettre_epi_agent(a, &c, r, n).await?;
            ep_cat.set(String::new());
            ep_le.set(String::new());
            ep_renouv.set(String::new());
            Ok("Remise d'équipement enregistrée.".to_string())
        });
    };
    let envoyer_acc = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let saisie = composer_accident(
            &ac_agent.get_untracked(),
            &ac_le.get_untracked(),
            &ac_lieu.get_untracked(),
            &ac_cat.get_untracked(),
            aujourdhui(),
        );
        ecriture.lancer(async move {
            let (a, d, l, c) = saisie.map_err(ApiError::Invalide)?;
            session::client()
                .rh_declarer_accident_service(a, d, &l, &c)
                .await?;
            ac_le.set(String::new());
            ac_lieu.set(String::new());
            ac_cat.set(String::new());
            Ok(
                "Accident de service enregistré : il reste à le transmettre à la collectivité."
                    .to_string(),
            )
        });
    };
    view! {
        <section class="rhe-section" aria-labelledby="col-decl-hab">
            <h2 id="col-decl-hab" class="vs-section-titre">"Déclarer une habilitation"</h2>
            <form class="rhe-actions" on:submit=envoyer_hab novalidate=true>
                <Selection id="dh-agent" libelle="Personne" valeur=ha_agent options=agents_hab requis=true/>
                <Selection id="dh-type" libelle="Habilitation" valeur=ha_type options=options_hab requis=true/>
                <ChampTexte id="dh-du" libelle="Obtenue le" genre="date" valeur=ha_du requis=true/>
                <ChampTexte id="dh-au" libelle="Valable jusqu'au (facultatif)" genre="date" valeur=ha_au/>
                <Bouton soumettre=true variante=Variante::Primaire en_cours=ecriture.en_cours>"Enregistrer l'habilitation"</Bouton>
            </form>
        </section>
        <section class="rhe-section" aria-labelledby="col-decl-epi">
            <h2 id="col-decl-epi" class="vs-section-titre">"Consigner une remise d'équipement"</h2>
            <form class="rhe-actions" on:submit=envoyer_epi novalidate=true>
                <Selection id="de-agent" libelle="Personne" valeur=ep_agent options=agents_epi requis=true/>
                <Selection id="de-cat" libelle="Équipement" valeur=ep_cat options=options_epi requis=true/>
                <ChampTexte id="de-le" libelle="Remis le" genre="date" valeur=ep_le requis=true/>
                <ChampTexte id="de-renouv" libelle="À renouveler le (facultatif)" genre="date" valeur=ep_renouv/>
                <Bouton soumettre=true variante=Variante::Primaire en_cours=ecriture.en_cours>"Enregistrer la remise"</Bouton>
            </form>
        </section>
        <section class="rhe-section" aria-labelledby="col-decl-acc">
            <h2 id="col-decl-acc" class="vs-section-titre">"Déclarer un accident de service"</h2>
            <p class="texte-attenue">"Le fait seulement : date, lieu et catégorie. Ne décrivez ni la lésion ni l'état de santé."</p>
            <form class="rhe-actions" on:submit=envoyer_acc novalidate=true>
                <Selection id="da-agent" libelle="Personne" valeur=ac_agent options=agents_acc requis=true/>
                <ChampTexte id="da-le" libelle="Survenu le" genre="date" valeur=ac_le requis=true/>
                <Selection id="da-lieu" libelle="Lieu" valeur=ac_lieu options=options_lieu requis=true/>
                <Selection id="da-cat" libelle="Catégorie" valeur=ac_cat options=options_cat requis=true/>
                <Bouton soumettre=true variante=Variante::Primaire en_cours=ecriture.en_cours>"Enregistrer l'accident"</Bouton>
            </form>
        </section>
    }
}
