//! `/web/direction/mentions-legales` : la direction saisit ce que les pages publiques affichent.

use ent_types::mentions::MentionsReglageDto;
use ent_web_ui::{
    Alerte, Bouton, ChampTexte, EnTetePage, LienBouton, Niveau, Squelette, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele::{saisie, siret_correct};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageReglageMentions() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let donnees = LocalResource::new(move || {
        version.track();
        async { session::client().mentions_reglage().await }
    });
    let recharger = Callback::new(move |_| version.update(|v| *v += 1));
    view! {
        <Title text="Mentions légales"/>
        <EnTetePage
            surtitre="Administration".to_string()
            titre="Mentions légales et confidentialité".to_string()
            sous_titre="Ces informations sont publiques : elles s'affichent sans connexion.".to_string()
        />
        <p class="legal__voir">
            <LienBouton href="/mentions-legales" variante=Variante::Secondaire>"Voir les mentions légales"</LienBouton>
            " "
            <LienBouton href="/confidentialite" variante=Variante::Secondaire>"Voir la page sur les données"</LienBouton>
        </p>
        {move || match donnees.get().map(|mut o| o.take()) {
            None => view! { <Squelette lignes=8 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(r)) => view! { <Formulaire reglage=r recharger=recharger/> }.into_any(),
        }}
    }
}

#[component]
fn Formulaire(reglage: MentionsReglageDto, recharger: Callback<()>) -> impl IntoView {
    let s = reglage.saisie;
    let champ = |v: Option<String>| RwSignal::new(v.unwrap_or_default());
    let champs = [
        champ(s.editeur_nom),
        champ(s.forme_juridique),
        champ(s.siret),
        champ(s.directeur_publication),
        champ(s.hebergeur_nom),
        champ(s.hebergeur_adresse),
        champ(s.hebergeur_telephone),
        champ(s.complement_mentions),
        champ(s.complement_confidentialite),
    ];
    let erreur_siret = RwSignal::new(None::<String>);
    let version = reglage.version;
    let ecriture = Ecriture::nouveau(recharger);
    let enregistrer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if !siret_correct(&champs[2].get_untracked()) {
            erreur_siret.set(Some("Le SIRET compte quatorze chiffres.".into()));
            return;
        }
        erreur_siret.set(None);
        let envoi = saisie(champs.map(|c| c.get_untracked()), version);
        ecriture.lancer(async move {
            session::client().mentions_definir(&envoi).await?;
            Ok("Mentions enregistrées.".to_string())
        });
    };
    let manquants = reglage.manquants;
    view! {
        {(!manquants.is_empty()).then(|| view! {
            <Alerte niveau=Niveau::Avertissement titre="Les mentions légales sont incomplètes.">
                <p>"Il manque : "</p>
                <ul>{manquants.into_iter().map(|m| view! { <li>{m}</li> }).collect_view()}</ul>
                <p>"Le nom, l'adresse et les contacts se renseignent dans le profil de l'établissement."</p>
            </Alerte>
        })}
        <form class="legal__formulaire" on:submit=enregistrer novalidate>
            <fieldset>
                <legend>"Éditeur"</legend>
                <ChampTexte id="ml-editeur" libelle="Nom de l'éditeur" valeur=champs[0]
                    aide="Vide : le nom officiel de l'établissement. À renseigner quand l'éditeur est une association gestionnaire ou une collectivité."/>
                <ChampTexte id="ml-forme" libelle="Forme juridique" valeur=champs[1] aide="Par exemple : association loi 1901, établissement public local."/>
                <ChampTexte id="ml-siret" libelle="SIRET" valeur=champs[2] inputmode="numeric" erreur=Signal::derive(move || erreur_siret.get())/>
                <ChampTexte id="ml-directeur" libelle="Directeur de la publication" valeur=champs[3]/>
            </fieldset>
            <fieldset>
                <legend>"Hébergeur"</legend>
                <ChampTexte id="ml-heb-nom" libelle="Nom" valeur=champs[4]/>
                <ChampTexte id="ml-heb-adresse" libelle="Adresse" valeur=champs[5]/>
                <ChampTexte id="ml-heb-tel" libelle="Téléphone" valeur=champs[6] genre="tel"/>
            </fieldset>
            <fieldset>
                <legend>"Textes complémentaires (facultatifs)"</legend>
                <ZoneTexte id="ml-compl" libelle="À ajouter aux mentions légales" valeur=champs[7] aide="Une ligne vide sépare deux paragraphes."/>
                <ZoneTexte id="ml-compl-conf" libelle="À ajouter à la page sur les données" valeur=champs[8]
                    aide="La notice détaillée vient du registre des traitements, publié dans la conformité."/>
            </fieldset>
            <RetourEcriture ecriture=ecriture/>
            <Bouton soumettre=true variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())>
                "Enregistrer"
            </Bouton>
        </form>
    }
}
