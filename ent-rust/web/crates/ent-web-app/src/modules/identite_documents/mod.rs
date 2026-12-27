//! « Style des documents » (socle 7) : `/web/documents/identite`. L'établissement choisit une fois un des trois styles,
//! sa couleur, son logo et ses mentions ; certificats, courriers, factures et bulletins suivent. L'aperçu est un vrai
//! PDF d'exemple. Le droit est relu par le serveur.

pub mod modele;

use ent_types::documents_identite::{IdentiteDocumentsBody, IdentiteDocumentsDto};
use ent_web_ui::{Alerte, Bouton, ChampTexte, EnTetePage, Niveau, Selection, Squelette, Variante};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;

use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;
use modele::{COULEURS, STYLES};

#[component]
pub fn PageIdentiteDocuments() -> impl IntoView {
    let donnees =
        LocalResource::new(|| async move { session::client().identite_documents().await });
    let recharger = Callback::new(move |_| donnees.refetch());
    view! {
        <Title text="Style des documents"/>
        <EnTetePage
            surtitre="Documents".to_string()
            titre="Style des documents".to_string()
            sous_titre="Choisissez une fois : certificats, courriers, factures et bulletins suivent. Un document déjà émis ne change pas.".to_string()
        />
        {move || match donnees.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(d)) => view! { <Reglage initial=d/> }.into_any(),
        }}
        <Elimination/>
    }
}

/// Lot D9. Absent pour qui n'a pas le droit de le lire (le serveur refuse).
#[component]
fn Elimination() -> impl IntoView {
    let etat =
        LocalResource::new(|| async move { session::client().elimination_documents().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| etat.refetch()));
    let regler = move |actif: bool| {
        ecriture.lancer(async move {
            let r = session::client().regler_elimination_documents(actif).await;
            // Refusé : la case doit redire l'état réel, pas celui qu'on a tenté.
            if r.is_err() {
                etat.refetch();
            }
            r?;
            Ok(if actif {
                "Effacement allumé."
            } else {
                "Effacement éteint."
            }
            .to_string())
        });
    };
    view! {
        {move || etat.get().and_then(Result::ok).map(|actif| view! {
            <fieldset>
                <legend>"Fin de conservation"</legend>
                <label>
                    <input type="checkbox" prop:checked=actif
                        on:change=move |ev| regler(event_target_checked(&ev))/>
                    " Effacer les fichiers des documents des lots validés"
                </label>
                <p>"Éteint : rien n'est effacé, les lots attendent. Allumez après l'avis de votre délégué à la protection des données. Un effacement est définitif ; les bulletins de paie ne sont pas concernés."</p>
                <RetourEcriture ecriture=ecriture/>
            </fieldset>
        })}
    }
}

#[component]
fn Reglage(initial: IdentiteDocumentsDto) -> impl IntoView {
    // Rien n'est relu après une écriture : relire reconstruirait le formulaire et perdrait les choix non enregistrés.
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let style = RwSignal::new(initial.style_code.clone());
    let couleur = RwSignal::new(initial.couleur.clone().unwrap_or_default());
    let mentions = RwSignal::new(initial.mentions_pied.clone().unwrap_or_default());
    let fenetre = RwSignal::new(initial.fenetre_enveloppe.clone());
    let erreur_locale = RwSignal::new(None::<String>);
    let logo_depose = RwSignal::new(initial.logo_depose);
    let en_tete = std::iter::once(initial.etablissement.clone())
        .chain(initial.coordonnees.iter().cloned())
        .collect::<Vec<_>>()
        .join(" · ");

    let enregistrer = move |_| {
        let corps = IdentiteDocumentsBody {
            style_code: style.get_untracked(),
            couleur: Some(couleur.get_untracked()).filter(|c| !c.is_empty()),
            mentions_pied: Some(mentions.get_untracked()).filter(|m| !m.trim().is_empty()),
            fenetre_enveloppe: fenetre.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client()
                .enregistrer_identite_documents(&corps)
                .await?;
            Ok("Style enregistré.".to_string())
        });
    };
    let apercu = move |code: String| {
        let c = couleur.get_untracked();
        erreur_locale.set(None);
        spawn_local(async move {
            match session::client().apercu_identite_documents(&code, &c).await {
                Ok(octets) => {
                    if let Err(e) = enregistrer_telechargement(
                        &format!("apercu-{code}.pdf"),
                        "application/pdf",
                        &octets,
                    ) {
                        erreur_locale.set(Some(e));
                    }
                }
                Err(e) => erreur_locale.set(Some(message_echec(e))),
            }
        });
    };
    let choisir_logo = move |ev: leptos::ev::Event| {
        erreur_locale.set(None);
        envoyer_logo(ev, ecriture, erreur_locale, logo_depose);
    };
    let retirer_logo = move |_| {
        ecriture.lancer(async move {
            session::client().retirer_logo_documents().await?;
            logo_depose.set(false);
            Ok("Logo retiré.".to_string())
        });
    };

    view! {
        <RetourEcriture ecriture/>
        {move || erreur_locale.get().map(|e| view! { <Alerte niveau=Niveau::Erreur titre="Action impossible">{e}</Alerte> })}
        <p>"En-tête imprimé : "<strong>{en_tete}</strong>". Il vient du profil de l'établissement."</p>
        <fieldset>
            <legend>"Style"</legend>
            {STYLES.iter().map(|(code, nom, description)| {
                let code = code.to_string();
                let (a_cocher, a_choisir, a_voir) = (code.clone(), code.clone(), code.clone());
                let id = format!("style-{code}");
                view! {
                    <p>
                        <input type="radio" name="style" id=id.clone()
                            prop:checked=move || style.get() == a_cocher
                            on:change=move |_| style.set(a_choisir.clone())/>
                        " "<label for=id><strong>{*nom}</strong>" — "{*description}</label>" "
                        <Bouton variante=Variante::Secondaire
                            libelle_accessible=format!("Aperçu du style {nom}")
                            on_click=Callback::new(move |_| apercu(a_voir.clone()))>
                            "Aperçu"
                        </Bouton>
                    </p>
                }
            }).collect_view()}
        </fieldset>
        <fieldset>
            <legend>"Couleur"</legend>
            {std::iter::once(("", "Par défaut")).chain(COULEURS.iter().copied()).map(|(hex, nom)| {
                let id = format!("couleur-{nom}");
                view! {
                    <span>
                        <input type="radio" name="couleur" id=id.clone()
                            prop:checked=move || couleur.get().eq_ignore_ascii_case(hex)
                            on:change=move |_| couleur.set(hex.to_string())/>
                        " "<label for=id>
                            // Pastille en SVG : la politique de sécurité du site refuse les attributs `style`.
                            <svg aria-hidden="true" width="14" height="14" viewBox="0 0 1 1">
                                <rect width="1" height="1" fill=if hex.is_empty() { "#1F3A93" } else { hex }/>
                            </svg>
                            " "{nom}
                        </label>" "
                    </span>
                }
            }).collect_view()}
            <ChampTexte id="couleur-libre" libelle="Autre couleur (#RRGGBB)" valeur=couleur
                aide="Une couleur trop claire pour être lue sur blanc est refusée."/>
        </fieldset>
        <fieldset>
            <legend>"Logo"</legend>
            <p>{move || if logo_depose.get() { "Un logo est enregistré : il figure en tête des documents." } else { "Aucun logo : le nom de l'établissement est imprimé seul." }}</p>
            <label for="logo">"Choisir une image PNG ou JPEG (1 Mo au plus)"</label>" "
            <input type="file" id="logo" accept="image/png,image/jpeg" on:change=choisir_logo/>
            {move || logo_depose.get().then(|| view! {
                <Bouton variante=Variante::Secondaire on_click=Callback::new(retirer_logo)>"Retirer le logo"</Bouton>
            })}
        </fieldset>
        <ChampTexte id="mentions" libelle="Mentions en pied de page" valeur=mentions
            aide="Organisme de gestion, SIRET, mention légale. L'UAI du profil est ajouté tout seul."/>
        <Selection id="fenetre" libelle="Fenêtre de vos enveloppes" valeur=fenetre
            options=vec![("droite".to_string(), "À droite".to_string()), ("gauche".to_string(), "À gauche".to_string())]/>
        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(enregistrer)>"Enregistrer"</Bouton>
    }
}

#[cfg(target_arch = "wasm32")]
fn envoyer_logo(
    ev: leptos::ev::Event,
    ecriture: Ecriture,
    erreur: RwSignal<Option<String>>,
    depose: RwSignal<bool>,
) {
    let input = event_target::<web_sys::HtmlInputElement>(&ev);
    let Some(fichier) = input.files().and_then(|l| l.get(0)) else {
        return;
    };
    if let Err(e) = modele::valider_logo(&fichier.name(), fichier.size() as usize) {
        erreur.set(Some(e));
        return;
    }
    ecriture.lancer(async move {
        let tampon = wasm_bindgen_futures::JsFuture::from(fichier.array_buffer())
            .await
            .map_err(|_| ent_web_api::ApiError::Decodage("image illisible".into()))?;
        let octets = web_sys::js_sys::Uint8Array::new(&tampon).to_vec();
        session::client().deposer_logo_documents(&octets).await?;
        depose.set(true);
        Ok("Logo enregistré.".to_string())
    });
}

#[cfg(not(target_arch = "wasm32"))]
fn envoyer_logo(
    _ev: leptos::ev::Event,
    _ecriture: Ecriture,
    _erreur: RwSignal<Option<String>>,
    _depose: RwSignal<bool>,
) {
}
