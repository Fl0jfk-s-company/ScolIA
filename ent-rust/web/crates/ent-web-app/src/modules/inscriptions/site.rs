//! `/web/inscription` (public, sans compte) : ce que l'établissement montre aux familles qui se renseignent. Aucune
//! donnée d'élève, aucun traceur ; la demande d'information devient un contact de l'entonnoir (I10).

use ent_web_api::{ApiError, ClientAccueilPublic, DemandeInformationBody};
use ent_web_ui::{Alerte, Bouton, ChampTexte, Niveau, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use leptos_router::hooks::use_query_map;
use uuid::Uuid;

use crate::noyau::temps::date_complete;

#[component]
pub fn PageSiteInscription() -> impl IntoView {
    let requete = use_query_map();
    let client = RwSignal::new(None::<ClientAccueilPublic>);
    Effect::new(move |_| {
        let etab = requete
            .with(|q| q.get("etab"))
            .and_then(|e| e.trim().parse::<Uuid>().ok());
        client.set(Some(ClientAccueilPublic {
            base: String::new(),
            etab,
        }));
    });
    view! {
        <Title text="Inscription"/>
        <main id="contenu" class="page page--etroite">
            <h1>"Inscription"</h1>
            {move || match client.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(c) => view! { <Offre client=c/> }.into_any(),
            }}
        </main>
    }
}

#[component]
fn Offre(client: ClientAccueilPublic) -> impl IntoView {
    let client = StoredValue::new(client);
    let campagnes = LocalResource::new(move || {
        let c = client.get_value();
        async move { c.inscriptions_publiques().await }
    });
    view! {
        {move || match campagnes.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <Alerte niveau=Niveau::Erreur titre=e.message_utilisateur()/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p>"Aucune inscription n'est ouverte pour le moment. Vous pouvez demander des informations ci-dessous."</p> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|c| view! {
                <section class="carte pile">
                    <h2>{format!("{} ({})", c.libelle, c.annee_cible)}</h2>
                    {c.message.map(|m| view! { <p>{m}</p> })}
                    {(!c.niveaux.is_empty()).then(|| view! { <p>{format!("Niveaux : {}", c.niveaux.join(", "))}</p> })}
                    {c.date_limite.map(|d| view! { <p>{format!("Candidatures jusqu'au {}", date_complete(d))}</p> })}
                </section>
            }).collect_view().into_any(),
        }}
        <p><a href="/web/preinscription">"Déposer une candidature"</a></p>
        <Informations client=client.get_value()/>
    }
}

#[component]
fn Informations(client: ClientAccueilPublic) -> impl IntoView {
    let client = StoredValue::new(client);
    let s = || RwSignal::new(String::new());
    let (nom, email, telephone, enfant, niveau, message, piege) =
        (s(), s(), s(), s(), s(), s(), s());
    let envoyee = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    let en_cours = RwSignal::new(false);
    let envoyer = Callback::new(move |_| {
        let facultatif = |v: String| (!v.trim().is_empty()).then_some(v);
        let b = DemandeInformationBody {
            nom: nom.get_untracked(),
            email: email.get_untracked(),
            telephone: facultatif(telephone.get_untracked()),
            enfant_prenom: facultatif(enfant.get_untracked()),
            niveau_vise: facultatif(niveau.get_untracked()),
            message: facultatif(message.get_untracked()),
            site_web: piege.get_untracked(),
        };
        erreur.set(None);
        en_cours.set(true);
        spawn_local(async move {
            let r: Result<(), ApiError> = client.get_value().demander_information(&b).await;
            en_cours.set(false);
            match r {
                Ok(()) => envoyee.set(true),
                Err(e) => erreur.set(Some(e.message_utilisateur())),
            }
        });
    });
    view! {
        <section aria-labelledby="ins-infos" class="pile">
            <h2 id="ins-infos">"Demander des informations"</h2>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            {move || if envoyee.get() {
                view! { <Alerte niveau=Niveau::Succes titre="Votre demande est transmise à l'établissement, qui vous recontactera."/> }.into_any()
            } else {
                view! {
                    <form class="pile" on:submit=move |ev| { ev.prevent_default(); envoyer.run(()); }>
                        <ChampTexte id="si-nom" libelle="Votre nom" valeur=nom autocomplete="name" requis=true/>
                        <ChampTexte id="si-email" libelle="Adresse e-mail" valeur=email genre="email" autocomplete="email" requis=true/>
                        <ChampTexte id="si-tel" libelle="Téléphone (facultatif)" valeur=telephone genre="tel" autocomplete="tel"/>
                        <ChampTexte id="si-enfant" libelle="Prénom de l'enfant (facultatif)" valeur=enfant/>
                        <ChampTexte id="si-niveau" libelle="Classe envisagée (facultatif)" valeur=niveau/>
                        <ZoneTexte id="si-message" libelle="Votre question (facultatif)" valeur=message/>
                        // Champ piège : invisible pour une personne.
                        <div class="ui-sr" aria-hidden="true">
                            <input type="text" aria-label="Ne pas remplir" tabindex="-1" autocomplete="off" name="site_web" on:input=move |e| piege.set(event_target_value(&e))/>
                        </div>
                        <p>"Vos coordonnées ne servent qu'à vous répondre et sont effacées après trois ans sans suite."</p>
                        <Bouton variante=Variante::Primaire soumettre=true en_cours=en_cours>"Envoyer ma demande"</Bouton>
                    </form>
                }.into_any()
            }}
        </section>
    }
}
