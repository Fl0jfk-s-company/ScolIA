//! **Trousses et protocoles** (socle 34, lot S2c) : `/web/sante/trousses`. Péremptions, inventaire des trousses,
//! protocoles écrits par l'infirmerie et validés par le médecin. Qui lit et qui écrit est jugé par le serveur.

pub mod modele;

use ent_web_api::{ProtocoleSoins, TrousseSaisie, TrousseUrgence};
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, Case, ChampTexte, Confirmation, EnTetePage, EtatVide, Selection,
    Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_longue;
use modele::*;

#[component]
pub fn PageTrousses() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Trousses et protocoles"/>
        <EnTetePage
            surtitre="Santé".to_string()
            titre="Trousses et protocoles".to_string()
            sous_titre="Ce qu'il faut avoir sous la main et la conduite à tenir.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any(),
            Some(Ok(_)) => view! { <Contenu/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <Trousses ecriture=ecriture version=version/>
        <Protocoles ecriture=ecriture version=version/>
    }
}

#[component]
fn Trousses(ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().sante_trousses().await }
    });
    view! {
        <section aria-labelledby="trousses">
            <h3 id="trousses" class="vs-section-titre">"Trousses"</h3>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des trousses…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune trousse" message="Aucune trousse enregistrée."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|t| view! { <Trousse t=t ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <Nouvelle ecriture=ecriture/>
        </section>
    }
}

#[component]
fn Trousse(t: TrousseUrgence, ecriture: Ecriture) -> impl IntoView {
    let id = t.id;
    let ouvert = RwSignal::new(false);
    let peremption = RwSignal::new(t.peremption.map(|d| d.to_string()).unwrap_or_default());
    let etat = RwSignal::new(t.etat.clone());
    let manquants: Vec<(&'static str, &'static str, RwSignal<bool>)> = ELEMENTS
        .iter()
        .map(|(c, l)| (*c, *l, RwSignal::new(false)))
        .collect();
    let collective = t.nature != "eleve";
    let resume = format!(
        "{} · {}{} · {} · {}{}",
        t.libelle,
        t.lieu,
        if t.portee_par_eleve {
            " (portée par l'élève)"
        } else {
            ""
        },
        libelle(&CONSERVATIONS, &t.conservation),
        libelle(&ETATS_TROUSSE, &t.etat),
        t.peremption
            .map(|d| format!(" · périme le {}", date_longue(d)))
            .unwrap_or_default()
    );
    let alerte = libelle_echeance(&t.echeance);
    let inventaire = t.dernier_inventaire.map(|i| {
        if i.conforme {
            "Dernier inventaire : complet.".to_string()
        } else {
            format!(
                "Dernier inventaire : il manque {}.",
                i.manquants
                    .iter()
                    .map(|m| libelle(&ELEMENTS, m))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        }
    });
    view! {
        <li class="voy-ligne">
            <span>{resume}</span>
            {alerte.map(|a| view! { <Badge libelle=a ton=TonEtat::Mal/> })}
            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>"Gérer"</Bouton>
            {move || ouvert.get().then(|| {
                let pour_envoi = manquants.clone();
                view! {
                    <div class="dis-ligne">
                        <Selection id=format!("trousse-etat-{id}") libelle="État" valeur=etat options={options(&ETATS_TROUSSE)}/>
                        <ChampTexte id=format!("trousse-date-{id}") libelle="Péremption" valeur=peremption genre="date"/>
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                            let e = etat.get_untracked();
                            let p = peremption.get_untracked().parse().ok();
                            ecriture.lancer(async move { session::client().sante_trousse_modifier(id, Some(&e), p).await.map(|()| "Trousse mise à jour.".to_string()) });
                        })>"Enregistrer"</Bouton>
                    </div>
                    {collective.then(|| view! {
                        <fieldset>
                            <legend>"Inventaire : cochez ce qui manque"</legend>
                            {manquants.clone().into_iter().map(|(c, l, s)| view! { <Case id=format!("trousse-{id}-{c}") libelle=l coche=s/> }).collect_view()}
                        </fieldset>
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                            let m: Vec<String> = pour_envoi.iter().filter(|x| x.2.get_untracked()).map(|x| x.0.to_string()).collect();
                            ecriture.lancer(async move { session::client().sante_trousse_inventaire(id, &m).await.map(|()| "Inventaire enregistré.".to_string()) });
                        })>"Valider l'inventaire"</Bouton>
                    })}
                }
            })}
            {inventaire.map(|i| view! { <p>{i}</p> })}
        </li>
    }
}

#[component]
fn Nouvelle(ecriture: Ecriture) -> impl IntoView {
    let nature = RwSignal::new("collective".to_string());
    let lieu = RwSignal::new(String::new());
    let conservation = RwSignal::new("ambiante".to_string());
    let peremption = RwSignal::new(String::new());
    let portee = RwSignal::new(false);
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let ajouter = move |_| {
        let n = nature.get_untracked();
        let individuelle = n == "eleve";
        let id = eleve.get_untracked().map(|(i, _)| i);
        if individuelle && id.is_none() {
            return ecriture.erreur.set(Some("Choisissez l'élève.".into()));
        }
        let t = TrousseSaisie {
            nature: n,
            eleve_id: individuelle.then_some(id).flatten(),
            lieu: lieu.get_untracked(),
            portee_par_eleve: individuelle && portee.get_untracked(),
            conservation: Some(conservation.get_untracked()),
            peremption: peremption.get_untracked().parse().ok(),
        };
        ecriture.lancer(async move {
            session::client()
                .sante_trousse_enregistrer(&t)
                .await
                .map(|()| "Trousse enregistrée.".to_string())
        });
    };
    view! {
        <h4>"Ajouter une trousse"</h4>
        <div class="dis-ligne">
            <Selection id="trousse-nature" libelle="Nature" valeur=nature options={options(&NATURES_TROUSSE)}/>
            <ChampTexte id="trousse-lieu" libelle="Lieu de rangement" valeur=lieu/>
            <Selection id="trousse-conservation" libelle="Conservation" valeur=conservation options={options(&CONSERVATIONS)}/>
            <ChampTexte id="trousse-peremption" libelle="Péremption (facultatif)" valeur=peremption genre="date"/>
        </div>
        {move || (nature.get() == "eleve").then(|| view! {
            <RechercheEleve id="trousse-eleve" libelle="Élève" on_choisir=Callback::new(move |x| eleve.set(Some(x)))/>
            {move || eleve.get().map(|(_, n)| view! { <p>{n}</p> })}
            <Case id="trousse-portee" libelle="Portée par l'élève" coche=portee/>
        })}
        <Bouton variante=Variante::Primaire on_click=Callback::new(ajouter)>"Enregistrer la trousse"</Bouton>
    }
}

#[component]
fn Protocoles(ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().sante_protocoles().await }
    });
    let theme = RwSignal::new("malaise".to_string());
    let titre = RwSignal::new(String::new());
    let contenu = RwSignal::new(String::new());
    let creer = move |_| {
        let (t, n, c) = (
            theme.get_untracked(),
            titre.get_untracked(),
            contenu.get_untracked(),
        );
        ecriture.lancer(async move {
            session::client()
                .sante_protocole_ecrire(None, Some(&t), Some(&n), &c)
                .await?;
            titre.try_set(String::new());
            contenu.try_set(String::new());
            Ok("Protocole écrit : il attend la validation du médecin.".to_string())
        });
    };
    view! {
        <section aria-labelledby="protocoles">
            <h3 id="protocoles" class="vs-section-titre">"Protocoles de soins"</h3>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des protocoles…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun protocole" message="Aucun protocole validé."/> }.into_any(),
                Some(Ok(l)) => view! { {l.into_iter().map(|p| view! { <Protocole p=p ecriture=ecriture/> }).collect_view()} }.into_any(),
            }}
            <h4>"Écrire un protocole"</h4>
            <div class="dis-ligne">
                <Selection id="protocole-theme" libelle="Situation" valeur=theme options={options(&THEMES)}/>
                <ChampTexte id="protocole-titre" libelle="Titre" valeur=titre/>
            </div>
            <ZoneTexte id="protocole-contenu" libelle="Conduite à tenir" valeur=contenu/>
            <Bouton variante=Variante::Primaire on_click=Callback::new(creer)>"Enregistrer le protocole"</Bouton>
        </section>
    }
}

#[component]
fn Protocole(p: ProtocoleSoins, ecriture: Ecriture) -> impl IntoView {
    let id = p.id;
    let ouvert = RwSignal::new(false);
    let texte = RwSignal::new(
        p.a_valider
            .as_ref()
            .or(p.en_vigueur.as_ref())
            .map(|v| v.contenu.clone())
            .unwrap_or_default(),
    );
    let confirmer = RwSignal::new(false);
    let attente = p.a_valider.as_ref().map(|v| v.version);
    view! {
        <article>
            <h4>{format!("{} · {}", libelle(&THEMES, &p.theme), p.titre)}</h4>
            {p.en_vigueur.map(|v| view! { <p>{v.contenu}</p> })}
            {p.a_valider.map(|v| view! {
                <Badge libelle="En attente de validation du médecin" ton=TonEtat::Avertissement/>
                <p>{v.contenu}</p>
            })}
            {attente.map(|n| view! {
                <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| {
                    ecriture.lancer(async move { session::client().sante_protocole_valider(id, n).await.map(|()| "Protocole validé.".to_string()) });
                })>"Valider (médecin)"</Bouton>
            })}
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>"Réviser"</Bouton>
            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| confirmer.set(true))>"Archiver"</Bouton>
            <Confirmation ouvert=confirmer id=format!("protocole-archiver-{id}") titre="Archiver ce protocole ?" message="Il ne sera plus consultable." libelle_confirmer="Archiver" danger=true
                on_confirmer=Callback::new(move |_| {
                    ecriture.lancer(async move { session::client().sante_protocole_archiver(id).await.map(|()| "Protocole archivé.".to_string()) });
                })/>
            {move || ouvert.get().then(|| view! {
                <ZoneTexte id=format!("protocole-rev-{id}") libelle="Nouvelle version" valeur=texte/>
                <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| {
                    let c = texte.get_untracked();
                    ecriture.lancer(async move { session::client().sante_protocole_ecrire(Some(id), None, None, &c).await.map(|()| "Nouvelle version écrite.".to_string()) });
                })>"Enregistrer la version"</Bouton>
            })}
        </article>
    }
}
