//! Lettres d'activation imprimées (MSE-286) et séance en classe (MSE-291, `/web/activation-classe`).

use ent_types::activation_lettre::*;
use ent_web_ui::{
    Alerte, Bouton, EnTetePage, EtatVide, Niveau, Selection, Squelette, Taille, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;
use crate::noyau::temps::a_paris;

/// Demande le PDF et l'enregistre.
pub(super) async fn telecharger(b: ImprimerLettres) -> Result<String, ent_web_api::ApiError> {
    let octets = session::client().lettres_imprimer(&b).await?;
    enregistrer_telechargement("lettres-activation.pdf", "application/pdf", &octets)
        .map_err(ent_web_api::ApiError::Invalide)?;
    Ok("Lettres prêtes : imprimez le fichier téléchargé.".to_string())
}

/// Les lettres à imprimer, classe par classe.
#[component]
pub fn Lettres(recharger: Callback<()>) -> impl IntoView {
    let donnees = LocalResource::new(|| async { session::client().lettres_vue().await });
    view! {
        <section class="mac-section" aria-labelledby="act-lettres">
            <h2 id="act-lettres">"Lettres d'activation"</h2>
            <p class="texte-attenue">
                "Une page par personne, à remettre en main propre : un code à photographier, et un second code envoyé à la personne. La lettre seule n'ouvre rien."
            </p>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=3 libelle="Comptage des lettres…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok(v)) => {
                    let choix = modele::choix_lettres(&v);
                    if choix.is_empty() {
                        view! { <EtatVide titre="Aucune lettre à imprimer" message="Tous les comptes ouverts sont activés."/> }.into_any()
                    } else {
                        view! { <Imprimer choix=choix recharger=recharger/> }.into_any()
                    }
                }
            }}
        </section>
    }
}

#[component]
fn Imprimer(choix: Vec<(String, String)>, recharger: Callback<()>) -> impl IntoView {
    let ecriture = Ecriture::nouveau(recharger);
    let choisi = RwSignal::new(choix.first().map(|c| c.0.clone()).unwrap_or_default());
    let imprimer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(b) = modele::lettres_choisies(&choisi.get_untracked()) else {
            return;
        };
        ecriture.lancer(telecharger(b));
    };
    view! {
        <form class="mac-formulaire" on:submit=imprimer novalidate>
            <Selection id="act-lettres-qui" libelle="Pour qui ?" valeur=choisi options=choix
                aide="Les lettres déjà imprimées pour ces personnes ne serviront plus."/>
            <RetourEcriture ecriture=ecriture/>
            <p><Bouton soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>"Préparer les lettres (PDF)"</Bouton></p>
        </form>
    }
}

/// `/web/activation-classe` : les élèves activent leur compte ensemble, avec leur lettre et le code du tableau.
#[component]
pub fn PageSeanceActivation() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let donnees = LocalResource::new(move || {
        version.track();
        async { session::client().seances_activation().await }
    });
    let recharger = Callback::new(move |_| version.update(|v| *v += 1));
    let ouverte = RwSignal::new(None::<(String, SeanceOuverte)>);
    view! {
        <Title text="Activer les comptes en classe"/>
        <EnTetePage
            surtitre="Comptes".to_string()
            titre="Activer les comptes en classe".to_string()
            sous_titre="Vingt minutes, chaque élève avec sa lettre. Le code du tableau remplace le SMS ou le courriel.".to_string()
        />
        {move || ouverte.get().map(|(classe, s)| {
            let fin = a_paris(s.expire_le).format("%H:%M").to_string();
            view! {
                <Alerte niveau=Niveau::Succes titre=format!("{classe} : séance ouverte jusqu'à {fin}")>
                    <p>"Écrivez ce code au tableau. Il ne sera plus montré."</p>
                    <p class="mes-tableau">{modele::code_au_tableau(&s.code)}</p>
                    <ol>
                        <li>"Chaque élève photographie le code de sa lettre."</li>
                        <li>"Il choisit « Je suis en classe » et recopie le code du tableau."</li>
                        <li>"Il choisit son mot de passe."</li>
                    </ol>
                </Alerte>
            }
        })}
        {move || match donnees.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des classes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune classe cette année"/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="ui-liste">
                    {l.into_iter().map(|c| view! { <Classe c=c ouverte=ouverte recharger=recharger/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
        <p class="texte-attenue">"Il manque une lettre ? Le secrétariat les imprime depuis « Comptes à activer »."</p>
    }
}

#[component]
fn Classe(
    c: ClasseSeance,
    ouverte: RwSignal<Option<(String, SeanceOuverte)>>,
    recharger: Callback<()>,
) -> impl IntoView {
    let ecriture = Ecriture::nouveau(recharger);
    let nom = StoredValue::new(c.libelle.clone());
    let id = c.classe_id;
    let etat = modele::phrase_seance(&c);
    let en_cours = c.seance.as_ref().map(|s| s.id);
    let rien = c.a_activer == 0;
    let ouvrir = Callback::new(move |_| {
        ecriture.lancer(async move {
            let s = session::client().seance_activation_ouvrir(id).await?;
            ouverte.set(Some((nom.get_value(), s)));
            Ok("Séance ouverte.".to_string())
        });
    });
    let fermer = move |seance: uuid::Uuid| {
        ecriture.lancer(async move {
            session::client().seance_activation_fermer(seance).await?;
            ouverte.set(None);
            Ok("Séance terminée.".to_string())
        });
    };
    let (titre_ouvrir, titre_fermer) = (
        format!("Ouvrir une séance pour {}", c.libelle),
        format!("Terminer la séance de {}", c.libelle),
    );
    view! {
        <li class="ui-ligne">
            <span class="mes-etape__corps">
                <span>{c.libelle}</span>
                <span class="texte-attenue">{etat}</span>
                <RetourEcriture ecriture=ecriture/>
            </span>
            {en_cours.map(|s| view! {
                <Bouton taille=Taille::Compacte variante=Variante::Discret on_click=Callback::new(move |_| recharger.run(()))>"Actualiser"</Bouton>
                <Bouton taille=Taille::Compacte variante=Variante::Secondaire libelle_accessible=titre_fermer
                    on_click=Callback::new(move |_| fermer(s))>"Terminer"</Bouton>
            })}
            {(en_cours.is_none() && !rien).then(|| view! {
                <Bouton taille=Taille::Compacte libelle_accessible=titre_ouvrir
                    en_cours=Signal::derive(move || ecriture.en_cours.get()) on_click=ouvrir>"Ouvrir une séance"</Bouton>
            })}
        </li>
    }
}
