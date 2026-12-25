//! « Qui appeler ? » : `/web/personnels/telephones`. Tout le personnel cherche et appelle ; qui gère les
//! personnels tient la liste (saisie, import collé depuis un tableur, export). Le serveur reste juge.

pub mod modele;

use ent_types::annuaire_tel::{EnregistrerNumeroBody, ImportNumerosBody, NumeroDto};
use ent_types::personnels::AgentResumeDto;
use ent_web_ui::{
    Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, Taille, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::{chercher, lien_tel, URGENCES};

/// Tableau à recopier dans un tableur.
fn exporter(l: &[NumeroDto]) -> String {
    let mut s = "Libellé\tCatégorie\tPoste\tLigne directe\tPortable\tMots".to_string();
    for n in l {
        let v = |o: &Option<String>| o.clone().unwrap_or_default();
        s.push_str(&format!(
            "\n{}\t{}\t{}\t{}\t{}\t{}",
            n.libelle,
            n.categorie,
            v(&n.poste),
            v(&n.ligne_directe),
            v(&n.portable),
            v(&n.synonymes)
        ));
    }
    s
}

#[component]
pub fn PageQuiAppeler() -> impl IntoView {
    let moteur = use_droits_moteur();
    let numeros = LocalResource::new(|| async { session::client().numeros_lister().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| numeros.refetch()));
    let saisie = RwSignal::new(String::new());
    let modifie = RwSignal::new(None::<NumeroDto>);
    let agents =
        LocalResource::new(|| async { session::client().annuaire_personnel("", "actif").await });
    let gere = move || moteur.get().peut_gerer_personnels();
    view! {
        <Title text="Qui appeler ?"/>
        <EnTetePage
            surtitre="Personnels".to_string()
            titre="Qui appeler ?".to_string()
            sous_titre="Numéros professionnels de l'établissement et numéros d'urgence.".to_string()
        />
        <section class="classe-section" aria-labelledby="qa-urgences">
            <h2 id="qa-urgences">"Urgences"</h2>
            <ul class="ui-liste">
                {URGENCES.iter().map(|(l, n)| view! {
                    <li class="ui-liste__element">
                        <div class="ui-liste__principal"><span class="ui-liste__titre">{*l}</span></div>
                        <a href=lien_tel(n)>{*n}</a>
                    </li>
                }).collect_view()}
            </ul>
        </section>
        <RetourEcriture ecriture=ecriture/>
        <ChampTexte id="qa-recherche" libelle="Qui cherchez-vous ?" genre="search" valeur=saisie/>
        {move || match numeros.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement des numéros…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| numeros.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Annuaire vide" message="Aucun numéro n'est encore saisi."/> }.into_any(),
            Some(Ok(l)) => {
                let trouves = chercher(&l, &saisie.get());
                let gestion = gere();
                view! {
                    <p class="texte-attenue" role="status">{format!("{} résultat(s)", trouves.len())}</p>
                    <ul class="ui-liste">
                        {trouves.into_iter().map(|n| view! { <Ligne n=n gestion=gestion modifie=modifie ecriture=ecriture/> }).collect_view()}
                    </ul>
                    {gestion.then(|| view! {
                        <details class="classe-section">
                            <summary>"Exporter (à copier dans un tableur)"</summary>
                            <textarea class="ui-champ__controle" rows="8" readonly=true aria-label="Annuaire exporté">{exporter(&l)}</textarea>
                        </details>
                    })}
                }.into_any()
            }
        }}
        {move || gere().then(|| view! {
            {move || view! { <Saisie existant=modifie.get() agents=agents.get().and_then(Result::ok).unwrap_or_default() modifie=modifie ecriture=ecriture/> }}
            <Import ecriture=ecriture/>
        })}
    }
}

#[component]
fn Ligne(
    n: NumeroDto,
    gestion: bool,
    modifie: RwSignal<Option<NumeroDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = n.id;
    let copie = n.clone();
    let nom = n.libelle.clone();
    let nom_suppr = n.libelle.clone();
    let supprimer = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client().numero_supprimer(id).await?;
            Ok("Entrée retirée.".to_string())
        });
    });
    let numeros = [
        ("Poste", n.poste.clone()),
        ("Ligne directe", n.ligne_directe.clone()),
        ("Portable", n.portable.clone()),
    ];
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__titre">{n.libelle.clone()}</span>
                {numeros.into_iter().filter_map(|(l, v)| v.map(|v| {
                    // Un poste interne ne s'appelle pas depuis un téléphone extérieur.
                    let lien = (l != "Poste").then(|| lien_tel(&v));
                    view! {
                        <span class="ui-liste__detail">
                            {format!("{l} : ")}
                            {match lien {
                                Some(h) => view! { <a href=h>{v}</a> }.into_any(),
                                None => view! { <span>{v}</span> }.into_any(),
                            }}
                        </span>
                    }
                })).collect_view()}
            </div>
            {gestion.then(move || view! {
                <div class="ui-dialogue__actions">
                    <Bouton taille=Taille::Compacte variante=Variante::Secondaire
                        libelle_accessible=format!("Modifier {nom}")
                        on_click=Callback::new(move |_| modifie.set(Some(copie.clone())))>"Modifier"</Bouton>
                    <Bouton taille=Taille::Compacte variante=Variante::Secondaire
                        libelle_accessible=format!("Retirer {nom_suppr}") on_click=supprimer>"Retirer"</Bouton>
                </div>
            })}
        </li>
    }
}

#[component]
fn Saisie(
    existant: Option<NumeroDto>,
    agents: Vec<AgentResumeDto>,
    modifie: RwSignal<Option<NumeroDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id: Option<Uuid> = existant.as_ref().map(|n| n.id);
    let rattache = existant.as_ref().and_then(|n| n.agent_id);
    let agent = RwSignal::new(rattache.map(|a| a.to_string()).unwrap_or_default());
    let mut options_agents = vec![(String::new(), "Personne en particulier".to_string())];
    // Une personne partie n'est plus dans l'annuaire : sans cette ligne, l'enregistrement la détacherait en silence.
    if let Some(a) = rattache.filter(|a| !agents.iter().any(|x| x.agent_id == *a)) {
        options_agents.push((
            a.to_string(),
            "Personne rattachée (plus en activité)".into(),
        ));
    }
    options_agents.extend(
        agents
            .into_iter()
            .map(|a| (a.agent_id.to_string(), a.nom_affiche)),
    );
    let texte = |f: fn(&NumeroDto) -> Option<String>| {
        RwSignal::new(existant.as_ref().and_then(f).unwrap_or_default())
    };
    let libelle = texte(|n| Some(n.libelle.clone()));
    let categorie = RwSignal::new(
        existant
            .as_ref()
            .map_or_else(|| "service".to_string(), |n| n.categorie.clone()),
    );
    let poste = texte(|n| n.poste.clone());
    let ligne = texte(|n| n.ligne_directe.clone());
    let portable = texte(|n| n.portable.clone());
    let mots = texte(|n| n.synonymes.clone());
    let enregistrer = Callback::new(move |_| {
        let plein = |s: RwSignal<String>| Some(s.get_untracked()).filter(|v| !v.trim().is_empty());
        let corps = EnregistrerNumeroBody {
            libelle: libelle.get_untracked(),
            categorie: categorie.get_untracked(),
            poste: plein(poste),
            ligne_directe: plein(ligne),
            portable: plein(portable),
            synonymes: plein(mots),
            agent_id: Uuid::parse_str(&agent.get_untracked()).ok(),
        };
        ecriture.lancer(async move {
            session::client().numero_enregistrer(id, &corps).await?;
            modifie.set(None);
            Ok("Numéro enregistré.".to_string())
        });
    });
    let options = vec![
        ("service".to_string(), "Service".to_string()),
        ("personne".to_string(), "Personne".to_string()),
        (
            "urgence".to_string(),
            "Urgence (en tête de liste)".to_string(),
        ),
    ];
    view! {
        <section class="classe-section" aria-labelledby="qa-saisie">
            <h2 id="qa-saisie">{if id.is_some() { "Modifier une entrée" } else { "Ajouter un numéro" }}</h2>
            <p class="texte-attenue">"Uniquement des numéros professionnels."</p>
            <ChampTexte id="qa-libelle" libelle="Qui l'on joint" valeur=libelle requis=true/>
            <Selection id="qa-categorie" libelle="Catégorie" valeur=categorie options=options/>
            <Selection id="qa-agent" libelle="Numéro de (repris dans l'organigramme)" valeur=agent options=options_agents/>
            <ChampTexte id="qa-poste" libelle="Poste interne" valeur=poste/>
            <ChampTexte id="qa-ligne" libelle="Ligne directe" valeur=ligne/>
            <ChampTexte id="qa-portable" libelle="Portable professionnel" valeur=portable/>
            <ChampTexte id="qa-mots" libelle="Autres mots pour le trouver" valeur=mots/>
            <div class="ui-dialogue__actions">
                <Bouton en_cours=ecriture.en_cours on_click=enregistrer>"Enregistrer"</Bouton>
                {id.map(|_| view! {
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| modifie.set(None))>"Annuler"</Bouton>
                })}
            </div>
        </section>
    }
}

#[component]
fn Import(ecriture: Ecriture) -> impl IntoView {
    let contenu = RwSignal::new(String::new());
    let refusees = RwSignal::new(Vec::<String>::new());
    let importer = Callback::new(move |_| {
        let corps = ImportNumerosBody {
            contenu: contenu.get_untracked(),
        };
        ecriture.lancer(async move {
            let r = session::client().numeros_importer(&corps).await?;
            refusees.set(r.refusees.clone());
            Ok(format!(
                "{} ajouté(s), {} mis à jour.",
                r.ajoutes, r.mis_a_jour
            ))
        });
    });
    view! {
        <details class="classe-section">
            <summary>"Importer depuis un tableur"</summary>
            <ZoneTexte id="qa-import" libelle="Tableau collé" valeur=contenu
                aide="Colonnes : Libellé, Catégorie, Poste, Ligne directe, Portable, Mots. Un libellé déjà présent est mis à jour ; une colonne absente du tableau ne change rien."/>
            <Bouton en_cours=ecriture.en_cours on_click=importer>"Importer"</Bouton>
            {move || refusees.get().into_iter().map(|r| view! { <p class="ui-champ__erreur">{r}</p> }).collect_view()}
        </details>
    }
}
