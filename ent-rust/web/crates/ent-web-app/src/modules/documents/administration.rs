//! Direction et administration : volumes sans contenu, quotas, espaces dormants, gel pour contentieux et effacements
//! programmés (proposés par l'un, validés par l'autre). Rien ne s'affiche pour les autres rôles.

use ent_web_api::{EspaceAdministre, LotEffacement, TableauEspaces};
use ent_web_ui::{Badge, Bouton, Case, ChampTexte, Taille, TonEtat, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::taille_lisible;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;
use crate::noyau::temps::{date_complete, date_heure_paris};

fn libelle_type(t: &str) -> &'static str {
    match t {
        "personnel" => "Espaces personnels",
        "libre_personnels" => "Espaces partagés",
        "cours" => "Cours",
        "groupe" => "Groupes",
        "classe" => "Classes",
        "equipe" => "Équipes",
        "service" => "Services",
        "projet" => "Projets",
        "delegues" => "Délégués",
        "instance" => "Instances",
        _ => "Autres",
    }
}

fn libelle_profil(p: &str) -> &'static str {
    match p {
        "personnel" => "Espace personnel",
        "espace_cours" => "Cours, groupe, classe, projet",
        "espace_equipe" => "Équipe",
        "espace_service" => "Service",
        _ => "Espace partagé",
    }
}

#[component]
pub(super) fn AdministrationEspaces() -> impl IntoView {
    let tableau = LocalResource::new(|| async { session::client().espaces_tableau().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| tableau.refetch()));
    view! {
        {move || tableau.get().and_then(Result::ok).map(|t| view! {
            <details>
                <summary>"Administrer les espaces"</summary>
                <RetourEcriture ecriture=ecriture/>
                <Contenu t=t ecriture=ecriture/>
            </details>
        })}
    }
}

#[component]
fn Contenu(t: TableauEspaces, ecriture: Ecriture) -> impl IntoView {
    let TableauEspaces {
        volumes,
        gros,
        dormants,
        a_effacer,
        quotas,
        mois_conservation,
        lots,
    } = t;
    let mois = RwSignal::new(mois_conservation.to_string());
    view! {
        <h3>"Volumes"</h3>
        <ul class="documents__lignes">
            {volumes.into_iter().map(|v| view! {
                <li>{libelle_type(&v.type_espace)}" : "{v.espaces}" · "{taille_lisible(v.octets)}</li>
            }).collect_view()}
        </ul>
        <h3>"Quotas par défaut (en Go)"</h3>
        {quotas.into_iter().map(|q| {
            let valeur = RwSignal::new(q.gio.to_string());
            let profil = StoredValue::new(q.profil.clone());
            view! {
                <div class="documents__outils">
                    <ChampTexte id=format!("doc-quota-{}", q.profil) libelle=libelle_profil(&q.profil) valeur=valeur genre="number"/>
                    <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| {
                        let Ok(n) = valeur.get_untracked().parse::<i64>() else { return };
                        ecriture.lancer(async move {
                            session::client().espaces_quota_profil(&profil.get_value(), n).await?;
                            Ok("Quota enregistré.".to_string())
                        })
                    })>"Enregistrer"</Bouton>
                </div>
            }
        }).collect_view()}
        <h3>"Les plus volumineux"</h3>
        <ul class="documents__lignes">{gros.into_iter().map(|e| view! { <Ligne e=e ecriture=ecriture/> }).collect_view()}</ul>
        {(!dormants.is_empty()).then(|| view! {
            <h3>"Sans activité depuis un an"</h3>
            <ul class="documents__lignes">{dormants.into_iter().map(|e| view! { <Ligne e=e ecriture=ecriture/> }).collect_view()}</ul>
        })}
        <h3>"Conservation"</h3>
        <div class="documents__outils">
            <ChampTexte id="doc-conservation" libelle="Mois gardés après l'archivage d'un espace de cours" valeur=mois genre="number"/>
            <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| {
                let Ok(n) = mois.get_untracked().parse::<i32>() else { return };
                ecriture.lancer(async move {
                    session::client().espaces_conservation(n).await?;
                    Ok("Durée enregistrée.".to_string())
                })
            })>"Enregistrer"</Bouton>
        </div>
        <Effacement a_effacer=a_effacer ecriture=ecriture/>
        {(!lots.is_empty()).then(|| view! {
            <h3>"Lots d'effacement"</h3>
            <ul class="documents__lignes">{lots.into_iter().map(|l| view! { <Lot l=l ecriture=ecriture/> }).collect_view()}</ul>
        })}
    }
}

#[component]
fn Ligne(e: EspaceAdministre, ecriture: Ecriture) -> impl IntoView {
    let id = e.id;
    let gio = RwSignal::new((e.quota_octets / (1024 * 1024 * 1024)).to_string());
    let motif = RwSignal::new(String::new());
    let gel = e.contentieux;
    view! {
        <li>
            <strong>{e.libelle.clone()}</strong>
            <span class="documents__note">
                {taille_lisible(e.octets)}" sur "{taille_lisible(e.quota_octets)}" · activité "{date_heure_paris(e.derniere_activite_le)}
            </span>
            {gel.map(|_| view! { <Badge libelle="Gelé (contentieux)".to_string() ton=TonEtat::Avertissement/> })}
            <details>
                <summary>"Gérer"</summary>
                <ChampTexte id=format!("doc-quota-espace-{id}") libelle="Quota de cet espace (Go)" valeur=gio genre="number"/>
                <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| {
                    let Ok(n) = gio.get_untracked().parse::<i64>() else { return };
                    ecriture.lancer(async move {
                        session::client().espaces_quota_ajuster(id, n).await?;
                        Ok("Quota de l'espace ajusté.".to_string())
                    })
                })>"Ajuster"</Bouton>
                {match gel {
                    Some(g) => view! {
                        <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| ecriture.lancer(async move {
                            session::client().espaces_contentieux_lever(g).await?;
                            Ok("Gel levé.".to_string())
                        }))>"Lever le gel"</Bouton>
                    }.into_any(),
                    None => view! {
                        <ChampTexte id=format!("doc-gel-{id}") libelle="Motif d'un gel pour contentieux (direction)" valeur=motif/>
                        <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| {
                            let m = motif.get_untracked();
                            ecriture.lancer(async move {
                                session::client().espaces_contentieux_poser(id, &m).await?;
                                Ok("Espace gelé : rien n'y sera effacé.".to_string())
                            })
                        })>"Geler"</Bouton>
                    }.into_any(),
                }}
            </details>
        </li>
    }
}

#[component]
fn Effacement(a_effacer: Vec<EspaceAdministre>, ecriture: Ecriture) -> impl IntoView {
    if a_effacer.is_empty() {
        return view! { <p>"Aucun espace archivé n'a dépassé la durée de conservation."</p> }
            .into_any();
    }
    let choix: Vec<(Uuid, String, RwSignal<bool>)> = a_effacer
        .into_iter()
        .map(|e| {
            let libelle = format!(
                "{} · {} · activité {}",
                e.libelle,
                taille_lisible(e.octets),
                date_complete(e.derniere_activite_le.date_naive())
            );
            (e.id, libelle, RwSignal::new(false))
        })
        .collect();
    let choix = StoredValue::new(choix);
    view! {
        <p>"Proposables à l'effacement. Une seconde personne devra valider."</p>
        {choix.get_value().into_iter().map(|(id, libelle, c)| view! {
            <Case id=format!("doc-effacer-{id}") libelle=libelle coche=c/>
        }).collect_view()}
        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
            let ids: Vec<Uuid> = choix.with_value(|l| l.iter().filter(|(_, _, c)| c.get_untracked()).map(|(i, _, _)| *i).collect());
            ecriture.lancer(async move {
                session::client().espaces_lot_proposer(ids).await?;
                Ok("Lot proposé. Une autre personne de la direction ou de l'administration doit le valider.".to_string())
            })
        })>"Proposer ce lot"</Bouton>
    }
    .into_any()
}

#[component]
fn Lot(l: LotEffacement, ecriture: Ecriture) -> impl IntoView {
    let id = l.id;
    let attente = l.etat == "propose";
    view! {
        <li>
            <strong>{date_heure_paris(l.propose_le)}</strong>
            <span class="documents__note">{l.espaces.join(", ")}</span>
            <Badge libelle=match l.etat.as_str() { "execute" => "Effectué", "annule" => "Abandonné", _ => "En attente" }.to_string() ton=TonEtat::Neutre/>
            {attente.then(|| view! {
                <span class="documents__actions">
                    {(!l.propose_par_moi).then(|| view! {
                        <Bouton variante=Variante::Danger taille=Taille::Compacte on_click=Callback::new(move |_| ecriture.lancer(async move {
                            let n = session::client().espaces_lot_traiter(id, true).await?;
                            Ok(format!("{n} document(s) à la corbeille, restaurables pendant 30 jours."))
                        }))>"Valider l'effacement"</Bouton>
                    })}
                    <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| ecriture.lancer(async move {
                        session::client().espaces_lot_traiter(id, false).await?;
                        Ok("Lot abandonné.".to_string())
                    }))>"Abandonner"</Bouton>
                </span>
            })}
        </li>
    }
}
