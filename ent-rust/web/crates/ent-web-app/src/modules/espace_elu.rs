//! Socle 46, lots DEM7 et DEM13 : `/web/mes-instances/annuaire` (élus, associations, mes accords),
//! `/web/instances/associations` et `/web/instances/conservation`. Le serveur juge les droits et toutes les règles.

use ent_web_ui::{
    Alerte, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::a_paris;

pub const ADRESSE_ANNUAIRE: &str = "/web/mes-instances/annuaire";
pub const ADRESSE_ASSOCIATIONS: &str = "/web/instances/associations";
pub const ADRESSE_CONSERVATION: &str = "/web/instances/conservation";

pub fn libelle_categorie(categorie: &str) -> &'static str {
    match categorie {
        "parents" => "Élections des parents",
        "personnels_enseignement" => "Personnels d'enseignement et d'éducation",
        "personnels_atss" => "Personnels administratifs, sociaux et techniques",
        "eleves_classes" => "Élections d'élèves",
        "membres_instance" => "Élections internes à une instance",
        "libre" => "Listes saisies à la main",
        _ => "Autre élection",
    }
}

/// Adresse « data: » d'un CSV, encodée en pourcentage (téléchargement par le navigateur, sans script).
fn adresse_csv(contenu: &str) -> String {
    let mut s = String::from("data:text/csv;charset=utf-8,%EF%BB%BF");
    for o in contenu.bytes() {
        if o.is_ascii_alphanumeric() || matches!(o, b'-' | b'_' | b'.' | b'~') {
            s.push(o as char);
        } else {
            s.push_str(&format!("%{o:02X}"));
        }
    }
    s
}

fn poster(ecr: Ecriture, chemin: String, corps: Value, message: &'static str) {
    ecr.lancer(async move {
        session::client().post_json(&chemin, corps).await?;
        Ok(message.to_string())
    });
}

// ───────────────────────────── Annuaire ─────────────────────────────

#[component]
pub fn PageAnnuaireElus() -> impl IntoView {
    let annuaire = LocalResource::new(|| async { session::client().annuaire_elus().await });
    view! {
        <Title text="Annuaire des élus"/>
        <EnTetePage
            surtitre="Vie démocratique".to_string()
            titre="Annuaire des élus".to_string()
            sous_titre="Les élus en cours de mandat et les associations de parents. Aucune coordonnée personnelle n'est affichée.".to_string()
        />
        {move || match annuaire.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| annuaire.refetch())/> }.into_any(),
            Some(Ok(a)) => view! {
                {if a.elus.is_empty() {
                    view! { <EtatVide titre="Aucun élu" message="Aucun mandat d'élu en cours."/> }.into_any()
                } else {
                    view! {
                        <table>
                            <caption>"Élus en cours de mandat"</caption>
                            <thead><tr>
                                <th scope="col">"Nom"</th><th scope="col">"Instance"</th><th scope="col">"Collège"</th>
                                <th scope="col">"Qualité"</th><th scope="col">"Classe"</th>
                            </tr></thead>
                            <tbody>{a.elus.into_iter().map(|e| view! {
                                <tr>
                                    <th scope="row">{e.nom}</th>
                                    <td>{e.instance_libelle}</td>
                                    <td>{e.college_libelle.unwrap_or_default()}</td>
                                    <td>{if e.qualite == "suppleant" { "Suppléant" } else { "Titulaire" }}</td>
                                    <td>{e.classe.unwrap_or_default()}</td>
                                </tr>
                            }).collect_view()}</tbody>
                        </table>
                    }.into_any()
                }}
                <section class="fgc-section" aria-label="Associations de parents">
                    <h2 class="vs-section-titre">"Associations de parents"</h2>
                    {if a.associations.is_empty() {
                        view! { <EtatVide titre="Aucune association" message="Aucune association n'est déclarée."/> }.into_any()
                    } else {
                        view! { <ul class="jvs-liste">{a.associations.into_iter().map(|s| view! {
                            <li class="pile carte">
                                <p><strong>{s.nom}</strong></p>
                                {s.presentation.map(|t| view! { <p style="white-space:pre-line">{t}</p> })}
                                {s.contact_public.map(|t| view! { <p>{format!("Contact de l'association : {t}")}</p> })}
                                <ul>{s.representants.into_iter().map(|r| view! { <li>{format!("{} : {}", r.qualite, r.nom)}</li> }).collect_view()}</ul>
                            </li>
                        }).collect_view()}</ul> }.into_any()
                    }}
                </section>
            }.into_any(),
        }}
        <MesAccordsAssociations/>
    }
}

#[component]
fn MesAccordsAssociations() -> impl IntoView {
    let donnees =
        LocalResource::new(|| async { session::client().mes_accords_associations().await });
    let ecr = Ecriture::nouveau(Callback::new(move |_| donnees.refetch()));
    view! {
        <RetourEcriture ecriture=ecr/>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(m)) if !m.concerne || m.accords.is_empty() => ().into_any(),
            Some(Ok(m)) => view! {
                <section class="fgc-section" aria-label="Mes coordonnées et les associations">
                    <h2 class="vs-section-titre">"Mes coordonnées et les associations"</h2>
                    <p>"Avec votre accord, votre nom, votre adresse postale et votre courriel figurent sur la liste remise à l'association. Sans accord, vous n'y figurez pas. Vous pouvez retirer votre accord à tout moment ; une liste déjà remise n'est pas reprise."</p>
                    <ul class="jvs-liste">{m.accords.into_iter().map(|a| {
                        let id = a.association_id;
                        let accorde = a.accorde;
                        let depuis = a.depuis.map(|d| format!(" (le {})", a_paris(d).format("%d/%m/%Y")));
                        view! {
                            <li class="pile carte">
                                <p><strong>{a.nom}</strong>{if accorde { " : accord donné" } else { " : pas d'accord" }}{depuis}</p>
                                <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on:click=move |_| poster(
                                    ecr,
                                    format!("/elus/mes-accords/{id}"),
                                    json!({ "accorde": !accorde }),
                                    if accorde { "Accord retiré." } else { "Accord enregistré." },
                                )>
                                    {if accorde { "Retirer mon accord" } else { "Donner mon accord" }}
                                </Bouton>
                            </li>
                        }
                    }).collect_view()}</ul>
                </section>
            }.into_any(),
        }}
    }
}

// ───────────────────────────── Associations ─────────────────────────────

#[component]
pub fn PageAssociationsParents() -> impl IntoView {
    let donnees = LocalResource::new(|| async { session::client().associations_parents().await });
    let ecr = Ecriture::nouveau(Callback::new(move |_| donnees.refetch()));
    let fichier = RwSignal::new(None::<(String, u32, String)>);
    let nom = RwSignal::new(String::new());
    let presentation = RwSignal::new(String::new());
    let contact = RwSignal::new(String::new());
    let creer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        poster(
            ecr,
            "/elus/associations".into(),
            json!({ "nom": nom.get_untracked(), "presentation": presentation.get_untracked(), "contact_public": contact.get_untracked() }),
            "Association enregistrée.",
        );
    };
    view! {
        <Title text="Associations de parents"/>
        <EnTetePage
            surtitre="Vie démocratique".to_string()
            titre="Associations de parents".to_string()
            sous_titre="Représentants et liste communicable : seuls les parents qui ont donné leur accord exprès. Chaque export est journalisé.".to_string()
        />
        <p><a href=crate::modules::instances::ADRESSE_INSTANCES>"Retour aux instances"</a></p>
        <RetourEcriture ecriture=ecr/>
        {move || fichier.get().map(|(nom_fichier, nombre, adresse)| view! {
            <Alerte niveau=Niveau::Succes titre=format!("Liste prête : {nombre} parent(s) consentant(s).")>
                <a href=adresse download=nom_fichier>"Télécharger le fichier"</a>
            </Alerte>
        })}
        {move || match donnees.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune association" message="Déclarez la première association ci-dessous."/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="jvs-liste">{l.into_iter().map(|g| {
                    let id = g.association.id;
                    view! {
                        <li class="pile carte">
                            <h2 class="vs-section-titre">{g.association.nom.clone()}</h2>
                            <p>{format!("{} parent(s) consentant(s)", g.consentants)}{g.dernier_export.map(|d| format!(" · dernier export le {}", a_paris(d).format("%d/%m/%Y")))}</p>
                            <ul>{g.association.representants.into_iter().map(|r| {
                                let rid = r.id;
                                view! {
                                    <li>
                                        {format!("{} : {} ", r.qualite, r.nom)}
                                        <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours libelle_accessible=format!("Retirer {}", r.nom)
                                            on:click=move |_| poster(ecr, format!("/elus/representants/{rid}/retrait"), json!({}), "Représentant retiré.")>
                                            "Retirer"
                                        </Bouton>
                                    </li>
                                }
                            }).collect_view()}</ul>
                            <FormRepresentant ecr=ecr association=id/>
                            <Bouton en_cours=ecr.en_cours on:click=move |_| ecr.lancer(async move {
                                let x = session::client().association_exporter(id).await?;
                                fichier.set(Some((x.nom_fichier, x.nombre, adresse_csv(&x.csv))));
                                Ok("Export journalisé.".to_string())
                            })>"Exporter la liste des consentants"</Bouton>
                            <details>
                                <summary>"Retirer l'association"</summary>
                                <p>"Elle disparaît de l'annuaire et les accords des parents ne servent plus. Pour la remettre, il faut la déclarer à nouveau et chaque parent redonne son accord."</p>
                                <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours
                                    on:click=move |_| poster(ecr, format!("/elus/associations/{id}/retrait"), json!({}), "Association retirée.")>
                                    "Confirmer le retrait"
                                </Bouton>
                            </details>
                        </li>
                    }
                }).collect_view()}</ul>
            }.into_any(),
        }}
        <details>
            <summary>"Déclarer une association"</summary>
            <form class="fgc-formulaire" on:submit=creer novalidate=true>
                <ChampTexte id="asso-nom" libelle="Nom" valeur=nom requis=true/>
                <ChampTexte id="asso-presentation" libelle="Présentation" valeur=presentation/>
                <ChampTexte id="asso-contact" libelle="Contact de l'association" valeur=contact aide="Adresse de l'association, jamais celle d'une personne."/>
                <Bouton soumettre=true en_cours=ecr.en_cours>"Enregistrer"</Bouton>
            </form>
        </details>
    }
}

#[component]
fn FormRepresentant(ecr: Ecriture, association: Uuid) -> impl IntoView {
    let texte = RwSignal::new(String::new());
    let recherche = RwSignal::new(String::new());
    let choisi = RwSignal::new(String::new());
    let qualite = RwSignal::new("Représentant".to_string());
    let trouves = LocalResource::new(move || {
        let q = recherche.get();
        async move {
            if q.trim().chars().count() < 2 {
                return Ok(Vec::new());
            }
            session::client().personnes_rechercher(q.trim()).await
        }
    });
    let ajouter = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(personne) = choisi.get_untracked().parse::<Uuid>() else {
            return recherche.set(texte.get_untracked());
        };
        poster(
            ecr,
            format!("/elus/associations/{association}/representants"),
            json!({ "personne_id": personne, "qualite": qualite.get_untracked() }),
            "Représentant enregistré.",
        );
    };
    view! {
        <details>
            <summary>"Ajouter un représentant"</summary>
            <form class="fgc-formulaire" on:submit=ajouter novalidate=true>
                <ChampTexte id=format!("rep-q-{association}") libelle="Nom de la personne" valeur=texte/>
                <Bouton variante=Variante::Secondaire on:click=move |_| { choisi.set(String::new()); recherche.set(texte.get_untracked()); }>"Rechercher"</Bouton>
                {move || match trouves.get() {
                    None => view! { <Squelette lignes=1 libelle="Recherche…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| trouves.refetch())/> }.into_any(),
                    Some(Ok(l)) if l.is_empty() => ().into_any(),
                    Some(Ok(l)) => {
                        let mut o = vec![(String::new(), "Choisir…".to_string())];
                        o.extend(l.into_iter().map(|t| (t.personne.id.to_string(), format!("{} {}", t.personne.nom, t.personne.prenom.unwrap_or_default()))));
                        view! { <Selection id=format!("rep-p-{association}") libelle="Personne" valeur=choisi options=o/> }.into_any()
                    }
                }}
                <ChampTexte id=format!("rep-r-{association}") libelle="Qualité" valeur=qualite requis=true/>
                <Bouton soumettre=true en_cours=ecr.en_cours>"Ajouter"</Bouton>
            </form>
        </details>
    }
}

// ───────────────────────────── Conservation ─────────────────────────────

#[component]
pub fn PageConservationElections() -> impl IntoView {
    let donnees = LocalResource::new(|| async { session::client().conservation_elections().await });
    let ecr = Ecriture::nouveau(Callback::new(move |_| donnees.refetch()));
    view! {
        <Title text="Conservation des données d'élection"/>
        <EnTetePage
            surtitre="Vie démocratique".to_string()
            titre="Conservation des données d'élection".to_string()
            sous_titre="Listes électorales, émargements et réclamations s'effacent après la durée que vous réglez. Résultats et procès-verbaux sont conservés. Une élimination d'archives publiques demande le visa du service d'archives.".to_string()
        />
        <p><a href=crate::modules::instances::ADRESSE_INSTANCES>"Retour aux instances"</a></p>
        <RetourEcriture ecriture=ecr/>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(c)) => view! {
                <table>
                    <caption>"Durées de conservation, en mois après le scrutin"</caption>
                    <thead><tr><th scope="col">"Élections"</th><th scope="col">"Durée actuelle"</th><th scope="col">"Nouvelle durée"</th></tr></thead>
                    <tbody>{c.durees.into_iter().map(|d| view! {
                        <LigneDuree ecr=ecr categorie=d.categorie actuelle=d.duree_mois/>
                    }).collect_view()}</tbody>
                </table>
                <section class="fgc-section" aria-label="Aperçu de la purge">
                    <h2 class="vs-section-titre">"À purger aujourd'hui"</h2>
                    {if c.apercu.is_empty() {
                        view! { <EtatVide titre="Rien à purger" message="Aucune élection n'a atteint sa durée réglée."/> }.into_any()
                    } else {
                        view! { <ul class="jvs-liste">{c.apercu.into_iter().map(|e| view! {
                            <li class="pile carte">
                                <p><strong>{e.libelle.clone()}</strong>{format!(" · {} · scrutin du {}", libelle_categorie(&e.categorie), e.date_scrutin.format("%d/%m/%Y"))}</p>
                                <p>{format!("Seront effacés : {} inscription(s), {} émargement(s), {} réclamation(s).", e.electeurs, e.emargements, e.reclamations)}</p>
                                <FormPurge ecr=ecr election=e.election_id/>
                            </li>
                        }).collect_view()}</ul> }.into_any()
                    }}
                </section>
                <table>
                    <caption>"Purges effectuées"</caption>
                    <thead><tr>
                        <th scope="col">"Élection"</th><th scope="col">"Date"</th><th scope="col">"Inscriptions"</th>
                        <th scope="col">"Émargements"</th><th scope="col">"Réclamations"</th><th scope="col">"Visa"</th>
                    </tr></thead>
                    <tbody>{c.purges.into_iter().map(|p| view! {
                        <tr>
                            <th scope="row">{p.libelle}</th>
                            <td>{a_paris(p.le).format("%d/%m/%Y").to_string()}</td>
                            <td>{p.electeurs}</td>
                            <td>{p.emargements}</td>
                            <td>{p.reclamations}</td>
                            <td>{p.visa_ref.unwrap_or_default()}</td>
                        </tr>
                    }).collect_view()}</tbody>
                </table>
            }.into_any(),
        }}
    }
}

#[component]
fn LigneDuree(ecr: Ecriture, categorie: String, actuelle: Option<i16>) -> impl IntoView {
    let valeur = RwSignal::new(actuelle.unwrap_or(24).to_string());
    let erreur = RwSignal::new(None::<String>);
    let libelle = libelle_categorie(&categorie);
    let champ = format!("duree-{categorie}");
    view! {
        <tr>
            <th scope="row">{libelle}</th>
            <td>{actuelle.map_or_else(|| "Non réglée".to_string(), |d| format!("{d} mois"))}</td>
            <td>
                <ChampTexte id=champ libelle=format!("Mois ({libelle})") valeur=valeur erreur=erreur inputmode="numeric"/>
                <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on:click=move |_| {
                    match valeur.get_untracked().trim().parse::<i16>() {
                        Ok(n) if (3..=120).contains(&n) => {
                            erreur.set(None);
                            poster(ecr, "/elus/conservation/durees".into(), json!({ "categorie": categorie.clone(), "duree_mois": n }), "Durée enregistrée.");
                        }
                        _ => erreur.set(Some("De 3 à 120 mois.".into())),
                    }
                }>"Enregistrer"</Bouton>
            </td>
        </tr>
    }
}

#[component]
fn FormPurge(ecr: Ecriture, election: Uuid) -> impl IntoView {
    let confirme = RwSignal::new(false);
    let visa = RwSignal::new(String::new());
    let purger = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        poster(
            ecr,
            format!("/elus/conservation/purge/{election}"),
            json!({ "confirmation": confirme.get_untracked(), "visa_ref": visa.get_untracked() }),
            "Purge effectuée et tracée.",
        );
    };
    view! {
        <form class="fgc-formulaire" on:submit=purger novalidate=true>
            <ChampTexte id=format!("visa-{election}") libelle="Référence du visa d'élimination (le cas échéant)" valeur=visa/>
            <Case id=format!("conf-{election}") libelle="Je confirme l'effacement définitif" coche=confirme/>
            <Bouton soumettre=true en_cours=ecr.en_cours desactive=Signal::derive(move || !confirme.get())>"Purger"</Bouton>
        </form>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn libelles_et_csv() {
        assert_eq!(libelle_categorie("parents"), "Élections des parents");
        assert!(adresse_csv("a;b").ends_with("a%3Bb"));
    }
}
