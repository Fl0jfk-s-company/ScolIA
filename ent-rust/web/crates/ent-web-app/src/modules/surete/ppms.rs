//! **PPMS** (`/web/ppms`, socle 14, AS9) : les consignes et le référentiel de mise en sûreté. Tout personnel lit ;
//! les porteurs de `accueil.alerte` écrivent.

use ent_types::accueil::{
    PpmsElementDto, PpmsFichierDto, PpmsFichierSaisieDto, PpmsSaisieDto, RUBRIQUES_PPMS,
};
use ent_web_ui::{Bouton, ChampTexte, Confirmation, EnTetePage, Selection, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::{libelle, ALERTES};
use crate::modules::postbac_crous::DepotPiece;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PagePpms() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let moteur = use_droits_moteur();
    let gere = Memo::new(move |_| moteur.get().a("accueil.alerte"));
    let edition = RwSignal::new(None::<PpmsElementDto>);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().ppms().await }
    });
    let fichiers = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().ppms_fichiers().await.unwrap_or_default() }
    });
    view! {
        <Title text="Consignes PPMS"/>
        <EnTetePage
            surtitre="Sûreté".to_string()
            titre="Consignes PPMS".to_string()
            sous_titre="Ce que chacun doit faire et savoir en cas de danger.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <Version gere=gere recharge=version ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement du PPMS…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p>"Aucune consigne enregistrée."</p> }.into_any(),
            Some(Ok(l)) => RUBRIQUES_PPMS.iter().filter_map(|(code, nom)| {
                let els: Vec<_> = l.iter().filter(|e| e.rubrique == *code).cloned().collect();
                (!els.is_empty()).then(|| view! {
                    <section class="pile">
                        <h2 class="vs-section-titre">{*nom}</h2>
                        {els.into_iter().map(|e| {
                            let joints: Vec<_> = fichiers.get().unwrap_or_default().into_iter().filter(|f| f.element_id == e.id).collect();
                            view! { <Element e=e joints=joints gere=gere edition=edition ecriture=ecriture/> }
                        }).collect_view()}
                    </section>
                })
            }).collect_view().into_any(),
        }}
        <Show when=move || gere.get()>
            {move || view! { <Formulaire edition=edition element=edition.get() ecriture=ecriture/> }}
        </Show>
    }
}

/// La version datée en vigueur : chacun dit qu'il l'a lue ; les gestionnaires publient et suivent les lectures.
#[component]
fn Version(gere: Memo<bool>, recharge: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let note = RwSignal::new(String::new());
    let actuelle = LocalResource::new(move || {
        let _ = recharge.get();
        async move { session::client().version_ppms().await.ok().flatten() }
    });
    let publier = move |_| {
        let n = note.get_untracked();
        ecriture.lancer(async move {
            session::client().publier_ppms(&n).await?;
            note.try_set(String::new());
            Ok("Version publiée, personnels prévenus.".to_string())
        });
    };
    view! {
        {move || actuelle.get().flatten().map(|v| {
            let id = v.id;
            view! {
                <p role="status">
                    {format!("Version {} du {}", v.numero, v.publiee_le.with_timezone(&chrono::Local).format("%d/%m/%Y"))}
                    {(!v.note.is_empty()).then(|| format!(" : {}", v.note))}
                    {v.suivi.map(|(lu, total)| format!(" · lue par {lu} sur {total} personnels"))}
                </p>
                {if v.lue {
                    view! { <p class="texte-attenue">"Vous l'avez lue."</p> }.into_any()
                } else {
                    view! { <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                        session::client().accuser_ppms(id).await?;
                        Ok("Lecture notée.".to_string())
                    }))>"J'ai lu cette version"</Bouton> }.into_any()
                }}
            }
        })}
        <Show when=move || gere.get()>
            <details>
                <summary>"Publier une nouvelle version"</summary>
                <ChampTexte id="ppms-note" libelle="Ce qui change (facultatif)" valeur=note/>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(publier)>"Publier et prévenir le personnel"</Bouton>
            </details>
        </Show>
    }
}

#[component]
fn Element(
    e: PpmsElementDto,
    joints: Vec<PpmsFichierDto>,
    gere: Memo<bool>,
    edition: RwSignal<Option<PpmsElementDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = e.id;
    let ouvert = RwSignal::new(false);
    let supprimer = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client().supprimer_ppms(id).await?;
            Ok("Élément supprimé.".to_string())
        })
    });
    let titre = match &e.nature {
        Some(n) => format!("{} ({})", e.titre, libelle(&ALERTES, n)),
        None => e.titre.clone(),
    };
    let copie = e.clone();
    let communication = e.rubrique == "communication";
    let confirmer_envoi = RwSignal::new(false);
    let envoyer_familles = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client().avertir_familles_ppms(id).await?;
            Ok("Message envoyé aux familles.".to_string())
        })
    });
    let joindre = Callback::new(move |f: ent_types::cahier::FichierDepotBody| {
        let b = PpmsFichierSaisieDto {
            nom: f.nom,
            mime_type: f.mime_type,
            contenu_base64: f.contenu_base64,
        };
        ecriture.lancer(async move {
            session::client().joindre_fichier_ppms(id, &b).await?;
            Ok("Fichier ajouté.".to_string())
        })
    });
    view! {
        <article>
            <h3>{titre}</h3>
            <p class="dis-texte">{e.contenu.clone()}</p>
            <ul>{joints.into_iter().map(|f| {
                let fid = f.id;
                view! {
                    <li>
                        <a href=format!("/web/api/accueil/ppms/fichiers/{fid}") download=f.nom.clone()>{f.nom.clone()}</a>
                        <Show when=move || gere.get()>
                            " "<Bouton variante=Variante::Discret on_click=Callback::new(move |_| ecriture.lancer(async move {
                                session::client().retirer_fichier_ppms(fid).await?;
                                Ok("Fichier retiré.".to_string())
                            }))>"Retirer"</Bouton>
                        </Show>
                    </li>
                }
            }).collect_view()}</ul>
            <Show when=move || gere.get()>
                <div class="dis-actions">
                    <Bouton variante=Variante::Discret on_click=Callback::new({ let c = copie.clone(); move |_| edition.set(Some(c.clone())) })>"Modifier"</Bouton>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.set(true))>"Supprimer"</Bouton>
                </div>
            </Show>
            <Show when=move || gere.get()>
                <DepotPiece id=format!("ppms-fic-{id}") libelle="Ajouter un plan (PDF ou image)" envoyer=joindre/>
                {communication.then(|| view! {
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| confirmer_envoi.set(true))>"Envoyer aux familles"</Bouton>
                })}
            </Show>
            <Confirmation ouvert=confirmer_envoi id=format!("ppms-fam-{id}") titre="Envoyer ce message à toutes les familles ?"
                message="Chaque responsable le reçoit dans l'ENT. Un envoi ne se rattrape pas." libelle_confirmer="Envoyer" on_confirmer=envoyer_familles/>
            <Confirmation ouvert=ouvert id=format!("ppms-sup-{id}") titre="Supprimer cet élément ?"
                message="Il disparaît pour tout le personnel." libelle_confirmer="Supprimer" danger=true on_confirmer=supprimer/>
        </article>
    }
}

#[component]
fn Formulaire(
    edition: RwSignal<Option<PpmsElementDto>>,
    element: Option<PpmsElementDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id: Option<Uuid> = element.as_ref().map(|e| e.id);
    let rubrique = RwSignal::new(
        element
            .as_ref()
            .map_or_else(|| "fiche_reflexe".to_string(), |e| e.rubrique.clone()),
    );
    let nature = RwSignal::new(
        element
            .as_ref()
            .and_then(|e| e.nature.clone())
            .unwrap_or_default(),
    );
    let titre = RwSignal::new(
        element
            .as_ref()
            .map(|e| e.titre.clone())
            .unwrap_or_default(),
    );
    let contenu = RwSignal::new(
        element
            .as_ref()
            .map(|e| e.contenu.clone())
            .unwrap_or_default(),
    );
    let ordre = element.as_ref().map_or(0, |e| e.ordre);
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let b = PpmsSaisieDto {
            rubrique: rubrique.get_untracked(),
            nature: Some(nature.get_untracked()).filter(|n| !n.is_empty()),
            titre: titre.get_untracked(),
            contenu: contenu.get_untracked(),
            ordre,
        };
        ecriture.lancer(async move {
            match id {
                Some(id) => session::client().modifier_ppms(id, &b).await?,
                None => session::client().creer_ppms(&b).await?,
            }
            edition.try_set(None);
            Ok("Consigne enregistrée.".to_string())
        });
    };
    let natures: Vec<(String, String)> =
        std::iter::once((String::new(), "Toutes les alertes".to_string()))
            .chain(ALERTES.iter().map(|(c, l)| (c.to_string(), l.to_string())))
            .collect();
    view! {
        <section aria-labelledby="ppms-form">
            <h2 id="ppms-form" class="vs-section-titre">{if id.is_some() { "Modifier" } else { "Ajouter" }}</h2>
            <form on:submit=envoyer novalidate=true>
                <Selection id="ppms-rubrique" libelle="Rubrique" valeur=rubrique
                    options={RUBRIQUES_PPMS.iter().map(|(c, l)| (c.to_string(), l.to_string())).collect::<Vec<_>>()}/>
                <Selection id="ppms-nature" libelle="Alerte concernée" valeur=nature options=natures/>
                <ChampTexte id="ppms-titre" libelle="Titre" valeur=titre/>
                <label for="ppms-contenu">"Contenu"</label>
                <textarea id="ppms-contenu" rows="6" maxlength="4000" prop:value=move || contenu.get()
                    on:input=move |ev| contenu.set(event_target_value(&ev))></textarea>
                <div class="dis-actions">
                    <Bouton soumettre=true variante=Variante::Primaire>"Enregistrer"</Bouton>
                    {id.is_some().then(|| view! { <Bouton variante=Variante::Discret on_click=Callback::new(move |_| edition.set(None))>"Annuler"</Bouton> })}
                </div>
            </form>
        </section>
    }
}
