//! Qui accède à l'inclusion (socle 35, IN1) : `/web/inclusion/acces` (référents, intervenants invités, journal) et
//! `/web/inclusion/eleves-confies` (l'invité : les seuls élèves désignés). Le serveur juge et trace tout.

use ent_web_ui::{Badge, Bouton, ChampTexte, EnTetePage, Selection, Squelette, TonEtat, Variante};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use uuid::Uuid;

use super::choix_agent::ChoixAgent;
use super::reunions_modele::date_requise;
use crate::modules::orientation::choix::ChoixEleve;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{date_heure_paris, date_longue};

#[component]
pub fn PageAccesInclusion() -> impl IntoView {
    view! {
        <Title text="Référents, invités et journal"/>
        <EnTetePage
            surtitre="Inclusion".to_string()
            titre="Référents, invités et journal".to_string()
            sous_titre="Qui peut voir les dossiers, et ce qui a été consulté ou modifié.".to_string()
        />
        <Referents/>
        <Invites/>
        <Journal/>
    }
}

#[component]
fn Referents() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().inclusion_referents().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let agent = RwSignal::new(None::<(Uuid, String)>);
    let designer = move |(): ()| match agent.get_untracked() {
        Some((a, _)) => ecriture.lancer(async move {
            session::client().inclusion_referent_designer(a).await?;
            Ok("Référent désigné.".to_string())
        }),
        None => ecriture
            .erreur
            .set(Some("Choisissez un membre du personnel.".to_string())),
    };
    view! {
        <h2 class="vs-section-titre">"Référents de l'inclusion"</h2>
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun référent désigné."</p> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="ui-liste">
                    {l.into_iter().map(|r| {
                        let id = r.id;
                        let nom = format!("{} {}", r.prenom.clone().unwrap_or_default(), r.nom);
                        view! {
                            <li class="ui-liste__element">
                                <span class="ui-liste__principal">
                                    {format!("{nom}, depuis le {} ", date_longue(r.du))}
                                    {(!r.actif).then(|| view! { <Badge libelle="Retiré" ton=TonEtat::Neutre/> })}
                                </span>
                                {r.actif.then(|| view! {
                                    <Bouton variante=Variante::Discret libelle_accessible=format!("Retirer {nom}")
                                        on_click=Callback::new(move |_| ecriture.lancer(async move {
                                            session::client().inclusion_referent_retirer(id).await?;
                                            Ok("Référent retiré.".to_string())
                                        }))>"Retirer"</Bouton>
                                })}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
        <details>
            <summary>"Désigner un référent (direction)"</summary>
            <ChoixAgent id="inc-ref".to_string() choisi=agent/>
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(designer)>"Désigner"</Bouton>
        </details>
    }
}

#[component]
fn Invites() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().inclusion_invitations().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let q = RwSignal::new(String::new());
    let trouvees = RwSignal::new(Vec::<(Uuid, String)>::new());
    let personne = RwSignal::new(None::<(Uuid, String)>);
    let qualite = RwSignal::new("enseignant_referent".to_string());
    let au = RwSignal::new(String::new());
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let eleves = RwSignal::new(Vec::<(Uuid, String)>::new());
    let chercher = move |(): ()| {
        let t = q.get_untracked();
        if t.trim().chars().count() < 2 {
            ecriture
                .erreur
                .set(Some("Saisissez au moins 2 caractères.".to_string()));
            return;
        }
        spawn_local(async move {
            match session::client().personnes_rechercher(&t).await {
                Ok(l) => trouvees.set(
                    l.into_iter()
                        .take(20)
                        .map(|p| {
                            let nom = format!(
                                "{} {}",
                                p.personne.prenom.clone().unwrap_or_default(),
                                p.personne.nom
                            );
                            (p.personne.id, nom)
                        })
                        .collect(),
                ),
                Err(e) => ecriture.erreur.set(Some(e.to_string())),
            }
        });
    };
    let ajouter_eleve = move |(): ()| {
        if let Some(e) = eleve.get_untracked() {
            eleves.update(|l| {
                if !l.iter().any(|x| x.0 == e.0) {
                    l.push(e);
                }
            });
        }
    };
    let inviter = move |(): ()| {
        let Some((p, _)) = personne.get_untracked() else {
            ecriture
                .erreur
                .set(Some("Choisissez la personne invitée.".to_string()));
            return;
        };
        let fin = match date_requise(&au.get_untracked()) {
            Ok(d) => d,
            Err(m) => {
                ecriture.erreur.set(Some(m.to_string()));
                return;
            }
        };
        let ids: Vec<Uuid> = eleves.get_untracked().iter().map(|x| x.0).collect();
        if ids.is_empty() {
            ecriture
                .erreur
                .set(Some("Ajoutez au moins un élève.".to_string()));
            return;
        }
        let k = qualite.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .inclusion_inviter(p, &k, fin, &ids)
                .await?;
            // Sans remise à zéro, l'invitation suivante reprendrait les élèves de celle-ci.
            personne.set(None);
            eleves.set(Vec::new());
            au.set(String::new());
            Ok("Invitation enregistrée.".to_string())
        });
    };
    view! {
        <h2 class="vs-section-titre">"Intervenants invités"</h2>
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune invitation."</p> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="ui-liste">
                    {l.into_iter().map(|i| {
                        let id = i.id;
                        let nom = format!("{} {}", i.prenom.clone().unwrap_or_default(), i.nom);
                        let en_cours = i.etat != "revoquee" && i.etat != "expiree";
                        view! {
                            <li class="ui-liste__element">
                                <span class="ui-liste__principal">
                                    {format!("{nom} ({}), {} élève(s), jusqu'au {} : {}",
                                        if i.qualite == "enseignant_referent" { "enseignant référent" } else { "autre" },
                                        i.nb_eleves, date_longue(i.au), i.etat)}
                                </span>
                                {en_cours.then(|| view! {
                                    <Bouton variante=Variante::Discret libelle_accessible=format!("Révoquer {nom}")
                                        on_click=Callback::new(move |_| ecriture.lancer(async move {
                                            session::client().inclusion_invitation_revoquer(id).await?;
                                            Ok("Invitation révoquée.".to_string())
                                        }))>"Révoquer"</Bouton>
                                })}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
        <details>
            <summary>"Inviter un intervenant"</summary>
            <ChampTexte id="inc-inv-q" libelle="Rechercher la personne (nom)" valeur=q genre="search"/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(chercher)>"Chercher la personne"</Bouton>
            {move || personne.get().map(|(_, l)| view! { <p>"Retenue : " <strong>{l}</strong></p> })}
            {move || trouvees.get().into_iter().map(|(id, l)| {
                let l2 = l.clone();
                view! {
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                        personne.set(Some((id, l2.clone())));
                        trouvees.set(Vec::new());
                    })>{l}</Bouton> " "
                }
            }).collect_view()}
            <Selection id="inc-inv-qualite" libelle="Qualité" valeur=qualite
                options=[("enseignant_referent", "Enseignant référent"), ("autre", "Autre intervenant")]
                    .map(|(c, l)| (c.to_string(), l.to_string())).to_vec()/>
            <ChampTexte id="inc-inv-au" libelle="Accès jusqu'au" genre="date" valeur=au requis=true/>
            <ChoixEleve id="inc-inv-eleve".to_string() choisi=eleve/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(ajouter_eleve)>"Ajouter cet élève"</Bouton>
            <ul>{move || eleves.get().into_iter().map(|x| {
                let (id, nom) = x;
                let retirer = format!("Retirer {nom}");
                view! {
                    <li>{nom}" "<Bouton variante=Variante::Discret libelle_accessible=retirer
                        on_click=Callback::new(move |_| eleves.update(|l| l.retain(|e| e.0 != id)))>"Retirer"</Bouton></li>
                }
            }).collect_view()}</ul>
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(inviter)>"Inviter"</Bouton>
        </details>
    }
}

#[component]
fn Journal() -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let liste = LocalResource::new(move || {
        let o = ouvert.get();
        async move {
            if o {
                session::client().inclusion_journal().await.map(Some)
            } else {
                Ok(None)
            }
        }
    });
    view! {
        <h2 class="vs-section-titre">"Journal des accès"</h2>
        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(true))>"Afficher les 200 dernières lignes"</Bouton>
        {move || match liste.get() {
            Some(Ok(Some(l))) if l.is_empty() => view! { <p class="texte-attenue">"Aucune ligne."</p> }.into_any(),
            Some(Ok(Some(l))) => view! {
                <table class="ui-tableau">
                    <caption class="visuellement-cache">"Journal des accès à l'inclusion"</caption>
                    <thead><tr><th scope="col">"Quand"</th><th scope="col">"Qui"</th><th scope="col">"Profil"</th><th scope="col">"Élève"</th><th scope="col">"Sur quoi"</th><th scope="col">"Geste"</th></tr></thead>
                    <tbody>
                        {l.into_iter().map(|j| view! {
                            <tr><td>{date_heure_paris(j.le)}</td><td>{j.acteur_nom.unwrap_or_else(|| "Compte inconnu".to_string())}</td><td>{j.acteur_role}</td><td>{j.eleve_nom.unwrap_or_else(|| "—".to_string())}</td><td>{j.objet}</td><td>{j.action}</td></tr>
                        }).collect_view()}
                    </tbody>
                </table>
            }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            _ => ().into_any(),
        }}
    }
}

#[component]
pub fn PageElevesConfies() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().inclusion_eleves_confies().await });
    view! {
        <Title text="Élèves qui me sont confiés"/>
        <EnTetePage
            surtitre="Inclusion".to_string()
            titre="Élèves qui me sont confiés".to_string()
            sous_titre="Les seuls élèves désignés par votre invitation. Chaque consultation est enregistrée.".to_string()
        />
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun élève."</p> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="jvs-liste">
                    {l.into_iter().map(|e| view! {
                        <li class="jvs-ligne">
                            {format!("{} {}{}", e.prenom, e.nom, e.classe.map(|c| format!(" ({c})")).unwrap_or_default())}
                        </li>
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}
