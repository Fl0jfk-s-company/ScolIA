//! Chercher dans les espaces, commenter un document, signaler un contenu et traiter les signalements. Le serveur décide de
//! ce que chacun voit : un commentaire masqué arrive sans texte, un document hors de portée n'est pas trouvé.

use ent_web_api::{Commentaire, FilCommentaires, ResultatRecherche, Signalement};
use ent_web_ui::{
    Badge, Bouton, ChampTexte, EtatVide, Selection, Squelette, Taille, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::components::A;
use uuid::Uuid;

use super::espace::BoutonTelecharger;
use super::ADRESSE;
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

fn motifs() -> Vec<(String, String)> {
    [
        ("blessant", "Propos blessants"),
        ("donnees_personnelles", "Image ou données d'une personne"),
        ("illicite", "Contenu illicite"),
        ("autre", "Autre"),
    ]
    .map(|(c, l)| (c.to_string(), l.to_string()))
    .to_vec()
}

fn libelle_motif(code: &str) -> String {
    motifs()
        .into_iter()
        .find(|(c, _)| c == code)
        .map(|(_, l)| l)
        .unwrap_or_else(|| code.to_string())
}

#[component]
pub(super) fn RechercheDocuments() -> impl IntoView {
    let saisie = RwSignal::new(String::new());
    let resultats = RwSignal::new(None::<Result<Vec<ResultatRecherche>, String>>);
    let chercher = move || {
        let q = saisie.get_untracked().trim().to_string();
        if q.chars().count() < 2 {
            resultats.set(Some(Err("Tapez au moins 2 caractères.".into())));
            return;
        }
        spawn_local(async move {
            let r = session::client().espaces_rechercher(&q).await;
            resultats.set(Some(r.map_err(message_echec)));
        });
    };
    view! {
        <form class="documents__outils" role="search" on:submit=move |ev| { ev.prevent_default(); chercher(); }>
            <ChampTexte id="doc-recherche" libelle="Chercher un document ou un dossier" valeur=saisie genre="search"/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| chercher())>"Chercher"</Bouton>
        </form>
        {move || resultats.get().map(|r| match r {
            Err(m) => view! { <p role="alert">{m}</p> }.into_any(),
            Ok(l) if l.is_empty() => view! { <p role="status">"Rien de ce nom dans ce que vous pouvez ouvrir."</p> }.into_any(),
            Ok(l) => view! {
                <ul class="documents__lignes">
                    {l.into_iter().map(ligne_resultat).collect_view()}
                </ul>
            }.into_any(),
        })}
    }
}

fn ligne_resultat(r: ResultatRecherche) -> impl IntoView {
    let dossier = if r.dossier {
        Some(r.id)
    } else {
        r.dossier_parent_id
    };
    let adresse = match dossier {
        Some(d) => format!("{ADRESSE}/{}?dossier={d}", r.espace_id),
        None => format!("{ADRESSE}/{}", r.espace_id),
    };
    view! {
        <li>
            {if r.dossier {
                view! { <A href=adresse.clone()><strong>{r.nom.clone()}"/"</strong></A> }.into_any()
            } else {
                view! { <BoutonTelecharger element=r.id nom=r.nom.clone()/> }.into_any()
            }}
            <span class="documents__note">{r.espace_libelle.clone()}" · "{date_heure_paris(r.modifie_le)}</span>
            <span class="documents__actions"><A href=adresse>"Ouvrir l'emplacement"</A></span>
        </li>
    }
}

/// Ce qu'on est en train de signaler : `element` ou `commentaire`, et lequel.
type Cible = (&'static str, Uuid);

#[component]
pub(super) fn Commentaires(
    element: Uuid,
    espace: Uuid,
    nom: String,
    masque: bool,
    apres: Callback<()>,
) -> impl IntoView {
    let fil =
        LocalResource::new(
            move || async move { session::client().espaces_commentaires(element).await },
        );
    let ecriture = Ecriture::nouveau(Callback::new(move |_| fil.refetch()));
    let texte = RwSignal::new(String::new());
    let reponse_a = RwSignal::new(None::<(Uuid, String)>);
    let signaler = RwSignal::new(None::<Cible>);
    let publier = move |_| {
        let t = texte.get_untracked().trim().to_string();
        if t.is_empty() {
            return;
        }
        let parent = reponse_a.get_untracked().map(|(id, _)| id);
        ecriture.lancer(async move {
            session::client()
                .espaces_commenter(element, &t, parent)
                .await?;
            texte.set(String::new());
            reponse_a.set(None);
            Ok("Commentaire publié.".to_string())
        });
    };

    view! {
        <RetourEcriture ecriture=ecriture/>
        <p>"« "{nom}" »"</p>
        {move || match fil.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des commentaires…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| fil.refetch())/> }.into_any(),
            Some(Ok(f)) => {
                let FilCommentaires { ouverts, peut_commenter, peut_moderer, commentaires } = f;
                let vide = commentaires.is_empty();
                view! {
                    {vide.then(|| view! { <EtatVide titre="Aucun commentaire" message="Les remarques sur ce document s'écrivent ici, à la vue de l'espace."/> })}
                    <ul class="documents__lignes">
                        {ordonner(commentaires).into_iter().map(|c| view! {
                            <LigneCommentaire c=c peut_commenter=peut_commenter peut_moderer=peut_moderer ecriture=ecriture reponse_a=reponse_a signaler=signaler/>
                        }).collect_view()}
                    </ul>
                    {(!ouverts).then(|| view! { <p>"Les commentaires sont fermés dans cet espace."</p> })}
                    {peut_commenter.then(|| view! {
                        {move || reponse_a.get().map(|(_, de)| view! {
                            <p>"En réponse à "{de}" "
                                <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| reponse_a.set(None))>"Annuler"</Bouton>
                            </p>
                        })}
                        <ZoneTexte id="doc-commentaire" libelle="Votre commentaire (visible des membres, avec votre nom)" valeur=texte/>
                        <Bouton variante=Variante::Primaire on_click=Callback::new(publier)>"Publier"</Bouton>
                    })}
                    {peut_moderer.then(|| view! {
                        <p class="documents__actions">
                            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ecriture.lancer(async move {
                                session::client().espaces_commentaires_regler(espace, !ouverts).await?;
                                Ok(if ouverts { "Commentaires fermés.".to_string() } else { "Commentaires ouverts.".to_string() })
                            }))>{if ouverts { "Fermer les commentaires de l'espace" } else { "Rouvrir les commentaires de l'espace" }}</Bouton>
                            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ecriture.lancer(async move {
                                session::client().espaces_element_masquer(element, (!masque).then_some("autre")).await?;
                                apres.run(());
                                Ok(if masque { "Document rétabli.".to_string() } else { "Document masqué : seuls son auteur et les animateurs le voient.".to_string() })
                            }))>{if masque { "Rétablir le document" } else { "Masquer le document" }}</Bouton>
                        </p>
                    })}
                }.into_any()
            }
        }}
        <Bouton variante=Variante::Discret on_click=Callback::new(move |_| signaler.set(Some(("element", element))))>"Signaler ce document"</Bouton>
        {move || signaler.get().map(|cible| view! { <FormulaireSignalement cible=cible signaler=signaler ecriture=ecriture/> })}
    }
}

/// Chaque commentaire suivi de ses réponses.
fn ordonner(liste: Vec<Commentaire>) -> Vec<Commentaire> {
    let (racines, reponses): (Vec<_>, Vec<_>) =
        liste.into_iter().partition(|c| c.parent_id.is_none());
    let mut ordre = Vec::new();
    for r in racines {
        let id = r.id;
        ordre.push(r);
        ordre.extend(reponses.iter().filter(|c| c.parent_id == Some(id)).cloned());
    }
    ordre
}

#[component]
fn LigneCommentaire(
    c: Commentaire,
    peut_commenter: bool,
    peut_moderer: bool,
    ecriture: Ecriture,
    reponse_a: RwSignal<Option<(Uuid, String)>>,
    signaler: RwSignal<Option<Cible>>,
) -> impl IntoView {
    let id = c.id;
    let visible = c.etat == "visible";
    let masque = c.etat == "masque";
    let auteur = StoredValue::new(c.auteur_nom.clone());
    view! {
        <li style=c.parent_id.map(|_| "margin-inline-start:2rem")>
            <strong>{c.auteur_nom.clone()}</strong>
            <span class="documents__note">{date_heure_paris(c.cree_le)}</span>
            {c.alerte.then(|| view! { <Badge libelle="Mot d'alerte".to_string() ton=TonEtat::Avertissement/> })}
            {masque.then(|| view! { <Badge libelle="Masqué par l'animateur".to_string() ton=TonEtat::Neutre/> })}
            {(c.etat == "retire_auteur").then(|| view! { <Badge libelle="Retiré par son auteur".to_string() ton=TonEtat::Neutre/> })}
            <p>{c.texte.clone()}</p>
            <span class="documents__actions">
                {peut_commenter.then(|| view! {
                    <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| reponse_a.set(Some((id, auteur.get_value()))))>"Répondre"</Bouton>
                })}
                {(c.a_moi && visible).then(|| view! {
                    <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| ecriture.lancer(async move {
                        session::client().espaces_commentaire_retirer(id).await?;
                        Ok("Commentaire retiré. Les animateurs de l'espace peuvent encore le lire.".to_string())
                    }))>"Retirer"</Bouton>
                })}
                {(peut_moderer && (visible || masque)).then(|| view! {
                    <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| ecriture.lancer(async move {
                        session::client().espaces_commentaire_masquer(id, (!masque).then_some("autre")).await?;
                        Ok(if masque { "Commentaire rétabli.".to_string() } else { "Commentaire masqué.".to_string() })
                    }))>{if masque { "Rétablir" } else { "Masquer" }}</Bouton>
                })}
                {(!c.a_moi && visible).then(|| view! {
                    <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| signaler.set(Some(("commentaire", id))))>"Signaler"</Bouton>
                })}
            </span>
        </li>
    }
}

#[component]
fn FormulaireSignalement(
    cible: Cible,
    signaler: RwSignal<Option<Cible>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let motif = RwSignal::new("blessant".to_string());
    let detail = RwSignal::new(String::new());
    let envoyer = move |_| {
        let (m, d) = (motif.get_untracked(), detail.get_untracked());
        ecriture.lancer(async move {
            session::client()
                .espaces_signaler(cible.0, cible.1, &m, &d)
                .await?;
            signaler.set(None);
            Ok("Signalement envoyé aux animateurs et, pour un espace avec des élèves, à la vie scolaire.".to_string())
        });
    };
    view! {
        <fieldset>
            <legend>{if cible.0 == "element" { "Signaler ce document" } else { "Signaler ce commentaire" }}</legend>
            <Selection id="doc-signal-motif" libelle="Motif" valeur=motif options=motifs()/>
            <ChampTexte id="doc-signal-detail" libelle="Précision (facultatif)" valeur=detail/>
            <p class="documents__note">"Besoin d'aide ? Le 3018 (cyberharcèlement) et le 119 (enfance en danger) sont gratuits."</p>
            <Bouton variante=Variante::Primaire on_click=Callback::new(envoyer)>"Envoyer le signalement"</Bouton>
            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| signaler.set(None))>"Annuler"</Bouton>
        </fieldset>
    }
}

/// La file de ce que je dois traiter. Rien à montrer : rien ne s'affiche.
#[component]
pub(super) fn Signalements() -> impl IntoView {
    let file = LocalResource::new(|| async { session::client().espaces_signalements().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| file.refetch()));
    view! {
        {move || file.get().and_then(Result::ok).filter(|l| !l.is_empty()).map(|l| view! {
            <h2>"Signalements"</h2>
            <RetourEcriture ecriture=ecriture/>
            <ul class="documents__lignes">
                {l.into_iter().map(|s| view! { <LigneSignalement s=s ecriture=ecriture/> }).collect_view()}
            </ul>
        })}
    }
}

#[component]
fn LigneSignalement(s: Signalement, ecriture: Ecriture) -> impl IntoView {
    let id = s.id;
    let (ouvert, me_concerne) = (s.a_traiter, s.me_concerne);
    let decider = move |decision: &'static str, annonce: &'static str| {
        ecriture.lancer(async move {
            session::client()
                .espaces_signalement_traiter(id, decision)
                .await?;
            Ok(annonce.to_string())
        });
    };
    view! {
        <li>
            <strong>{libelle_motif(&s.motif)}</strong>
            <span class="documents__note">
                {s.espace_libelle.clone()}" · "{s.element_nom.clone()}" · signalé par "{s.signale_par_nom.clone()}" · "{date_heure_paris(s.cree_le)}
            </span>
            <p>
                {if s.cible_type == "commentaire" { "Commentaire de " } else { "Document de " }}{s.contenu_auteur_nom.clone()}
                {s.extrait.clone().map(|e| format!(" : « {e} »"))}
            </p>
            {s.detail.clone().map(|d| view! { <p class="documents__note">"Précision : "{d}</p> })}
            {match s.etat.as_str() {
                "classe" => Some("Classé sans suite"),
                "masque" => Some("Contenu masqué"),
                "transmis" => Some("Transmis à la vie scolaire"),
                _ => None,
            }.map(|l| view! { <Badge libelle=l.to_string() ton=TonEtat::Neutre/> })}
            {ouvert.then(|| view! {
                <span class="documents__actions">
                    <Bouton variante=Variante::Secondaire taille=Taille::Compacte on_click=Callback::new(move |_| decider("masquer", "Contenu masqué."))>"Masquer le contenu"</Bouton>
                    {(!me_concerne).then(|| view! {
                        <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| decider("classer", "Signalement classé."))>"Classer"</Bouton>
                    })}
                    <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| decider("transmettre", "Transmis à la vie scolaire."))>"Transmettre à la vie scolaire"</Bouton>
                </span>
            })}
        </li>
    }
}

/// Liste de mots qui prévient les animateurs, pour la direction et la vie scolaire.
#[component]
pub(super) fn MotsAlerte() -> impl IntoView {
    let reglage =
        LocalResource::new(|| async { session::client().espaces_moderation_reglage().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| reglage.refetch()));
    let mots = RwSignal::new(String::new());
    view! {
        {move || reglage.get().and_then(Result::ok).filter(|r| r.peut_regler).map(|r| {
            mots.set(r.mots_alerte.clone());
            view! {
                <details>
                    <summary>"Mots qui alertent les animateurs"</summary>
                    <RetourEcriture ecriture=ecriture/>
                    <ZoneTexte id="doc-mots-alerte" libelle="Un mot ou une expression par ligne" valeur=mots/>
                    <p class="documents__note">
                        {if r.par_defaut { "Liste fournie par ENT. Elle prévient seulement : rien n'est masqué automatiquement." } else { "Liste de votre établissement. Elle prévient seulement : rien n'est masqué automatiquement." }}
                    </p>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                        let m = mots.get_untracked();
                        ecriture.lancer(async move {
                            session::client().espaces_moderation_regler(&m).await?;
                            Ok("Liste enregistrée.".to_string())
                        })
                    })>"Enregistrer la liste"</Bouton>
                </details>
            }
        })}
    }
}
