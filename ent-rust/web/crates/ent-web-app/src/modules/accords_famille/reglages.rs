//! Direction : choisir les autorisations demandées aux familles (`/web/autorisations/reglages`). Activer, lire le
//! texte, le publier. Sans publication, aucune famille n'a rien à signer.

use ent_web_api::{ApiError, AutorisationCatalogue, VersionTexteAccord};
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, Case, ChampTexte, Confirmation, EnTetePage, Squelette, TonEtat,
    Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// Ce que l'écran sait d'une autorisation : publiée un jour (la réactiver la redemande aussitôt) et, pour un élève,
/// si la signature électronique est exigée.
type Liste = Vec<(AutorisationCatalogue, bool, Option<bool>)>;

#[component]
pub fn PageReglagesAutorisations() -> impl IntoView {
    let liste: LocalResource<Result<Liste, ApiError>> = LocalResource::new(|| async {
        let catalogue = session::client().accords_catalogue_etablissement().await?;
        let objets = session::client().accords_objets_etablissement().await?;
        Ok(catalogue
            .into_iter()
            .map(|a| {
                let objet = objets.iter().find(|o| o.code == a.code);
                let publiee = objet.is_some_and(|o| o.version_publiee.is_some());
                let signature = objet
                    .filter(|o| o.sujet_type == "eleve")
                    .map(|o| o.preuve_min == "S2");
                (a, publiee, signature)
            })
            .collect())
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <Title text="Autorisations demandées aux familles"/>
        <EnTetePage titre="Autorisations demandées aux familles".to_string()
            sous_titre="Activez celles dont vous avez besoin, relisez le texte, puis publiez-le.".to_string()/>
        <RetourEcriture ecriture=ecriture/>
        <ExigerRelecture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! { <AccesRefuse message="Cet écran est réservé à la direction."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|(a, publiee, signature)| view! { <Carte autorisation=a deja_publiee=publiee signature=signature ecriture=ecriture/> }).collect_view().into_any(),
        }}
    }
}

/// R-FC72 : réglage « un texte non relu n'autorise aucun usage ».
#[component]
fn ExigerRelecture(ecriture: Ecriture) -> impl IntoView {
    let actuel =
        LocalResource::new(|| async { session::client().accords_exiger_relecture().await });
    view! {
        {move || actuel.get().and_then(Result::ok).map(|v| {
            let coche = RwSignal::new(v);
            let enregistrer = Callback::new(move |_| {
                let v = coche.get_untracked();
                ecriture.lancer(async move {
                    session::client().accords_regler_relecture(v).await?;
                    Ok("Réglage enregistré.".to_string())
                });
            });
            view! {
                <section class="pile">
                    <Case id="accords-relecture" libelle="Tant qu'un texte n'a pas été relu, il n'autorise aucun usage" coche=coche/>
                    <Bouton variante=Variante::Secondaire on_click=enregistrer>"Enregistrer"</Bouton>
                </section>
            }
        })}
    }
}

#[component]
fn Carte(
    autorisation: AutorisationCatalogue,
    deja_publiee: bool,
    signature: Option<bool>,
    ecriture: Ecriture,
) -> impl IntoView {
    let AutorisationCatalogue {
        code,
        libelle,
        active,
    } = autorisation;
    if !active {
        let c = code.clone();
        let activer = Callback::new(move |_: ()| {
            let c = c.clone();
            ecriture.lancer(async move {
                session::client().accords_activer(&c).await?;
                Ok(
                    "Activée. Si son texte n'est pas encore publié, relisez-le puis publiez-le."
                        .to_string(),
                )
            });
        });
        let confirmer = RwSignal::new(false);
        return view! {
            <article class="pile carte">
                <h2 class="vs-section-titre">{libelle.clone()}</h2>
                <p><Badge libelle="Non demandée"/></p>
                <div class="abs-carte__actions">
                    <Bouton variante=Variante::Secondaire libelle_accessible=format!("Activer : {libelle}")
                        on_click=Callback::new(move |_| {
                            if deja_publiee {
                                confirmer.set(true);
                            } else {
                                activer.run(());
                            }
                        })>"Activer"</Bouton>
                </div>
                <Confirmation ouvert=confirmer id=format!("reactiver-{code}") titre="La redemander aux familles ?"
                    message="Son texte est déjà publié : les familles concernées la verront et pourront y répondre tout de suite."
                    libelle_confirmer="Réactiver" libelle_annuler="Retour" on_confirmer=activer/>
            </article>
        }
        .into_any();
    }
    let versions = {
        let code = code.clone();
        LocalResource::new(move || {
            let code = code.clone();
            async move { session::client().accords_versions(&code).await }
        })
    };
    let code_traductions = code.clone();
    let arreter = RwSignal::new(false);
    let id_arreter = format!("arreter-{code}");
    let arret = {
        let c = code.clone();
        Callback::new(move |_| {
            let c = c.clone();
            ecriture.lancer(async move {
                session::client().accords_desactiver(&c).await?;
                Ok("Cette autorisation n'est plus demandée.".to_string())
            });
        })
    };
    let reglage_signature = signature
        .map(|exigee| view! { <Signature code=code.clone() exigee=exigee ecriture=ecriture/> });
    view! {
        <article class="pile carte">
            <h2 class="vs-section-titre">{libelle}</h2>
            {move || versions.get().map(|r| match r {
                Err(e) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| versions.refetch())/> }.into_any(),
                Ok(v) => view! { <Texte code=code.clone() versions=v ecriture=ecriture/> }.into_any(),
            })}
            <Traductions code=code_traductions/>
            {reglage_signature}
            <div class="abs-carte__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| arreter.set(true))>"Ne plus demander"</Bouton>
            </div>
            <Confirmation ouvert=arreter id=id_arreter titre="Ne plus demander ?"
                message="Les familles ne la verront plus et l'ENT n'en tiendra plus compte : ce qui demande cet accord sera refusé. Les réponses déjà données sont conservées."
                libelle_confirmer="Ne plus demander" libelle_annuler="Retour" danger=true on_confirmer=arret/>
        </article>
    }
    .into_any()
}

/// Signature électronique exigée ou non : sans elle, la famille répond d'un simple clic confirmé.
#[component]
fn Signature(code: String, exigee: bool, ecriture: Ecriture) -> impl IntoView {
    let confirmer = RwSignal::new(false);
    let id = format!("signature-{code}");
    let regler = Callback::new(move |_| {
        let c = code.clone();
        ecriture.lancer(async move {
            session::client()
                .accords_regler_signature(&c, !exigee)
                .await?;
            Ok("Réglage enregistré.".to_string())
        });
    });
    let (etat, bouton, titre, message) = if exigee {
        (
            "Signature électronique exigée : chaque responsable signe avec sa clé d'accès.",
            "Ne plus exiger la signature",
            "Ne plus exiger la signature ?",
            "Les familles répondront d'un simple clic confirmé. Les réponses déjà signées sont conservées.",
        )
    } else {
        (
            "Réponse par simple confirmation, sans signature électronique.",
            "Exiger la signature électronique",
            "Exiger la signature électronique ?",
            "Chaque responsable devra avoir une clé d'accès sur son compte pour répondre, et la saisie d'un formulaire papier au guichet ne sera plus possible.",
        )
    };
    view! {
        <p class="ui-champ__aide">{etat}</p>
        <div class="abs-carte__actions">
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| confirmer.set(true))>{bouton}</Bouton>
        </div>
        <Confirmation ouvert=confirmer id=id titre=titre message=message
            libelle_confirmer="Confirmer" libelle_annuler="Retour" on_confirmer=regler/>
    }
}

/// Le texte d'une autorisation active : le lire, le modifier (brouillon), le publier.
#[component]
fn Texte(code: String, versions: Vec<VersionTexteAccord>, ecriture: Ecriture) -> impl IntoView {
    let mut v = versions;
    v.sort_by_key(|x| x.numero);
    let Some(derniere) = v.pop() else {
        return ().into_any();
    };
    let publiee = derniere.publiee_le.is_some();
    // Une version antérieure est publiée : c'est elle que les familles lisent tant que le brouillon ne l'est pas.
    let en_vigueur = publiee || v.iter().any(|x| x.publiee_le.is_some());
    let relue = derniere.texte_relu_le.is_some();
    let numero = derniere.numero;
    let texte = derniere.texte;
    let usages = derniere.usages;
    let modifie = RwSignal::new(false);
    let saisie = RwSignal::new(texte.clone());
    let correction = RwSignal::new(false);
    let publier = RwSignal::new(false);
    let publication = {
        let c = code.clone();
        Callback::new(move |_| {
            let c = c.clone();
            let forme = en_vigueur && correction.get_untracked();
            ecriture.lancer(async move {
                session::client().accords_publier(&c, forme).await?;
                Ok("Texte publié : les familles le voient.".to_string())
            });
        })
    };
    let enregistrer = {
        let c = code.clone();
        Callback::new(move |_| {
            let c = c.clone();
            let usages = usages.clone();
            let t = saisie.get_untracked();
            ecriture.lancer(async move {
                session::client().accords_rediger(&c, &t, &usages).await?;
                Ok("Brouillon enregistré. Publiez-le pour que les familles le voient.".to_string())
            });
        })
    };
    let relire = {
        let c = code.clone();
        Callback::new(move |_| {
            let c = c.clone();
            ecriture.lancer(async move {
                session::client().accords_relire(&c, numero).await?;
                Ok("Texte marqué comme relu.".to_string())
            });
        })
    };
    let etat = match (publiee, en_vigueur) {
        (true, _) => ("Demandée aux familles", TonEtat::Ok),
        (false, true) => ("Modification à publier", TonEtat::Avertissement),
        (false, false) => ("Texte à publier", TonEtat::Avertissement),
    };
    let (id_champ, id_case, id_publier) = (
        format!("texte-{code}"),
        format!("correction-{code}"),
        format!("publier-{code}"),
    );
    view! {
        <p><Badge libelle=etat.0 ton=etat.1/></p>
        {move || if modifie.get() {
            view! {
                <ZoneTexte id=id_champ.clone() libelle="Texte lu par les familles" valeur=saisie/>
                <div class="abs-carte__actions">
                    <Bouton on_click=enregistrer>"Enregistrer le brouillon"</Bouton>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| modifie.set(false))>"Annuler"</Bouton>
                </div>
            }.into_any()
        } else {
            view! { <p class="texte-attenue">{texte.clone()}</p> }.into_any()
        }}
        {(!publiee && en_vigueur).then(|| view! {
            <Case id=id_case libelle="Simple correction : les familles qui ont répondu ne sont pas resollicitées" coche=correction/>
        })}
        <div class="abs-carte__actions">
            {(!publiee).then(|| view! { <Bouton on_click=Callback::new(move |_| publier.set(true))>"Publier ce texte"</Bouton> })}
            {(publiee && !relue).then(|| view! {
                <Bouton variante=Variante::Secondaire on_click=relire>"J'ai relu ce texte"</Bouton>
            })}
            {move || (!modifie.get()).then(|| view! {
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| modifie.set(true))>"Modifier le texte"</Bouton>
            })}
        </div>
        <Confirmation ouvert=publier id=id_publier titre="Publier ce texte ?"
            message="Les familles concernées le liront. Sauf simple correction, celles qui avaient répondu devront répondre de nouveau."
            libelle_confirmer="Publier" libelle_annuler="Retour" on_confirmer=publication/>
    }
    .into_any()
}

/// Traductions du texte publié, saisies par l'établissement. Le français reste le texte qui fait foi ; un nouveau texte
/// publié repart sans traduction.
#[component]
fn Traductions(code: String) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let c = code.clone();
    let lu = LocalResource::new(move || {
        let c = c.clone();
        let voir = ouvert.get();
        async move {
            if voir {
                session::client().accords_traductions(&c).await.map(Some)
            } else {
                Ok(None)
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| lu.refetch()));
    let langue = RwSignal::new(String::new());
    let texte = RwSignal::new(String::new());
    view! {
        <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>"Traductions"</Bouton>
        <RetourEcriture ecriture=ecriture/>
        {move || ouvert.get().then(|| {
            let code = code.clone();
            move || match lu.get() {
                None | Some(Ok(None)) => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lu.refetch())/> }.into_any(),
                Some(Ok(Some(t))) => {
                    let version = t.version;
                    let enregistrer = {
                        let code = code.clone();
                        move |ev: leptos::ev::SubmitEvent| {
                            ev.prevent_default();
                            let code = code.clone();
                            let l = langue.get_untracked().trim().to_lowercase();
                            let saisi = texte.get_untracked();
                            ecriture.lancer(async move {
                                session::client().accords_traduire(&code, &l, version, &saisi).await?;
                                Ok("Traduction enregistrée.".to_string())
                            });
                        }
                    };
                    let liste = t
                        .traductions
                        .iter()
                        .map(|x| {
                            let (l, contenu) = (x.langue.clone(), x.texte.clone());
                            let libelle = format!("Modifier la traduction : {l}");
                            let nom = super::modele::nom_langue(&x.langue).to_string();
                            view! {
                                <li>
                                    <Bouton variante=Variante::Discret libelle_accessible=libelle
                                        on_click=Callback::new(move |_| {
                                            langue.set(l.clone());
                                            texte.set(contenu.clone());
                                        })>{nom}</Bouton>
                                </li>
                            }
                        })
                        .collect_view();
                    let id = format!("trad-{code}-{version}");
                    view! {
                        <p class="texte-attenue">"Texte français (il fait foi) : "{t.texte_francais.clone()}</p>
                        <ul>{liste}</ul>
                        <form class="ra-formulaire" on:submit=enregistrer novalidate>
                            <ChampTexte id=format!("{id}-langue") libelle="Code de la langue (en, ar, pt…)" valeur=langue requis=true/>
                            <ZoneTexte id=format!("{id}-texte") libelle="Traduction (laisser vide pour la retirer)" valeur=texte/>
                            <Bouton soumettre=true en_cours=ecriture.en_cours>"Enregistrer la traduction"</Bouton>
                        </form>
                    }
                    .into_any()
                }
            }
        })}
    }
}
