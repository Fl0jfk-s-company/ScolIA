//! Mandats de prélèvement SEPA (socle 25, lot P2) : espace famille `/web/mes-mandats` (le payeur crée, signe par passkey,
//! change de compte par avenant, révoque) et comptabilité `/web/mandats` (suivi, contrôle d'un mandat papier,
//! suspension, révocation motivée, invitation à re-signer). Atteints depuis les pages « Factures » et « Comptabilité »,
//! sans entrée de menu propre. Le serveur décide ; l'écran n'affiche jamais un IBAN complet.

pub(crate) mod fichiers;
mod modele;

use base64::Engine;
use ent_types::paiements_mandats::{MandatDto, ScanMandatBody};
use ent_web_api::ApiError;
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::webauthn;

use modele::{libelle_origine, libelle_statut, ton_statut};

pub const ADRESSE_MES_MANDATS: &str = "/web/mes-mandats";
pub const ADRESSE_MANDATS: &str = "/web/mandats";

fn echec_navigateur(m: String) -> ApiError {
    ApiError::Invalide(m)
}

#[component]
pub fn PageMandatsFamille() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        version.get();
        async { session::client().mandats().await }
    });
    let foyer = RwSignal::new(String::new());
    let iban = RwSignal::new(String::new());
    let titulaire = RwSignal::new(String::new());
    let invalide = RwSignal::new(None::<String>);
    let creer = move || {
        let (f, i, t) = (
            foyer.get_untracked(),
            iban.get_untracked(),
            titulaire.get_untracked(),
        );
        let Ok(foyer_id) = Uuid::parse_str(f.trim()) else {
            invalide.set(Some("Choisissez le foyer du mandat.".into()));
            return;
        };
        if let Err(e) = modele::saisie_recevable(&i, &t) {
            invalide.set(Some(e.to_string()));
            return;
        }
        invalide.set(None);
        ecriture.lancer(async move {
            session::client()
                .mandat_creer(foyer_id, &i, None, &t)
                .await?;
            Ok("Mandat créé : signez-le avec votre passkey.".to_string())
        });
    };
    view! {
        <Title text="Mes mandats de prélèvement"/>
        <EnTetePage titre="Mes mandats de prélèvement"
            sous_titre="Vous seul(e), en tant que payeur, pouvez autoriser un prélèvement sur votre compte".to_string()/>
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des mandats…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucun mandat" message="Aucun mandat de prélèvement n'est enregistré à votre nom. Créez-en un ci-dessous."/>
            }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|m| view! { <CarteMandat mandat=m ecriture=ecriture famille=true/> }).collect_view().into_any(),
        }}
        <section class="pile carte" aria-labelledby="mandat-nouveau">
            <h2 id="mandat-nouveau" class="vs-section-titre">"Nouveau mandat"</h2>
            <p>"Votre IBAN est chiffré et ne s'affiche plus jamais en entier. La signature se fait avec votre passkey."</p>
            <FoyerPayeur valeur=foyer/>
            <ChampTexte id="mandat-iban".to_string() libelle="IBAN".to_string() valeur=iban requis=true/>
            <ChampTexte id="mandat-titulaire".to_string() libelle="Titulaire du compte".to_string() valeur=titulaire requis=true/>
            {move || invalide.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton variante=Variante::Primaire
                desactive=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| creer())>
                "Créer le mandat"
            </Bouton>
        </section>
    }
}

/// Le payeur choisit parmi ses propres foyers, par leur nom ; s'il n'en a qu'un, il est déjà choisi.
#[component]
fn FoyerPayeur(valeur: RwSignal<String>) -> impl IntoView {
    let espace = LocalResource::new(|| async { session::client().finances_famille().await });
    view! {
        {move || match espace.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement de vos foyers…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| espace.refetch())/> }.into_any(),
            Some(Ok(e)) => {
                let mut options = modele::foyers_proposes(e.comptes.into_iter().map(|c| (c.foyer_id, c.foyer)));
                if options.is_empty() {
                    return view! {
                        <Alerte niveau=Niveau::Info titre="Aucun compte de facturation n'est à votre nom : adressez-vous à la comptabilité.".to_string()/>
                    }.into_any();
                }
                if options.len() == 1 && valeur.get_untracked().is_empty() {
                    valeur.set(options[0].0.clone());
                }
                options.insert(0, (String::new(), "Choisir le foyer…".to_string()));
                view! { <Selection id="mandat-foyer".to_string() libelle="Foyer".to_string() valeur=valeur options=options requis=true/> }.into_any()
            }
        }}
    }
}

#[component]
pub fn PageMandatsPersonnel() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        version.get();
        async { session::client().mandats().await }
    });
    view! {
        <Title text="Mandats de prélèvement"/>
        <EnTetePage titre="Mandats de prélèvement"
            sous_titre="Suivi, contrôle des mandats papier, suspension et révocation motivée".to_string()/>
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des mandats…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! { <ent_web_ui::AccesRefuse message="Cet espace est réservé à la comptabilité."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun mandat" message="Aucun mandat n'est enregistré."/> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|m| view! { <CarteMandat mandat=m ecriture=ecriture famille=false/> }).collect_view().into_any(),
        }}
        <SaisiePapier ecriture=ecriture/>
    }
}

/// Saisie par la comptabilité d'un mandat signé sur papier : scan obligatoire, puis second contrôle. L'IBAN saisi
/// est effacé après l'envoi et n'est jamais réaffiché en clair.
#[component]
fn SaisiePapier(ecriture: Ecriture) -> impl IntoView {
    let comptes = LocalResource::new(|| async { session::client().finances_comptes().await });
    let foyer = RwSignal::new(String::new());
    let payeur = RwSignal::new(String::new());
    let iban = RwSignal::new(String::new());
    let bic = RwSignal::new(String::new());
    let titulaire = RwSignal::new(String::new());
    let scan = RwSignal::new(None::<fichiers::Scan>);
    // Scan déjà au coffre : (foyer, document). Un refus de la saisie ne le redépose pas.
    let depose = RwSignal::new(None::<(Uuid, Uuid)>);
    let invalide = RwSignal::new(None::<String>);
    let champ = NodeRef::<leptos::html::Input>::new();
    let payeurs = LocalResource::new(move || {
        let f = foyer.get().parse::<Uuid>().ok();
        async move {
            match f {
                Some(f) => Some(session::client().mandat_payeurs(f).await),
                None => None,
            }
        }
    });
    Effect::new(move |_| {
        foyer.track();
        payeur.set(String::new());
    });
    let choisir = move |_| {
        let Some(input) = champ.get() else { return };
        scan.set(None);
        depose.set(None);
        spawn_local(async move {
            match fichiers::lire_scan(&input).await {
                Ok(s) => {
                    invalide.set(None);
                    scan.set(s);
                }
                Err(m) => {
                    input.set_value("");
                    invalide.set(Some(m));
                }
            }
        });
    };
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(foyer_id) = foyer.get_untracked().parse::<Uuid>() else {
            return invalide.set(Some("Choisissez le foyer.".into()));
        };
        let Ok(payeur_id) = payeur.get_untracked().parse::<Uuid>() else {
            return invalide.set(Some("Choisissez le payeur.".into()));
        };
        let (i, b, t) = (
            iban.get_untracked(),
            bic.get_untracked().trim().to_string(),
            titulaire.get_untracked(),
        );
        if let Err(e) = modele::saisie_recevable(&i, &t) {
            return invalide.set(Some(e.to_string()));
        }
        let Some(piece) = scan.get_untracked() else {
            return invalide.set(Some("Joignez le scan du mandat signé.".into()));
        };
        invalide.set(None);
        ecriture.lancer(async move {
            let client = session::client();
            let document = match depose.get_untracked() {
                Some((f, d)) if f == foyer_id => d,
                _ => {
                    let d = client
                        .mandat_scan_deposer(&ScanMandatBody {
                            foyer_id,
                            nom: piece.nom.clone(),
                            mime_type: piece.mime.clone(),
                            contenu_base64: base64::engine::general_purpose::STANDARD
                                .encode(&piece.octets),
                        })
                        .await?
                        .document_id;
                    depose.set(Some((foyer_id, d)));
                    d
                }
            };
            let bic_saisi = (!b.is_empty()).then_some(b.as_str());
            let m = client
                .mandat_papier(foyer_id, payeur_id, &i, bic_saisi, &t, document)
                .await?;
            for s in [iban, bic, titulaire, foyer] {
                s.set(String::new());
            }
            scan.set(None);
            depose.set(None);
            if let Some(input) = champ.get_untracked() {
                input.set_value("");
            }
            Ok(if m.statut == "en_attente_controle" {
                format!(
                    "Mandat {} saisi : une autre personne doit le contrôler.",
                    m.rum
                )
            } else {
                format!("Mandat {} saisi.", m.rum)
            })
        });
    };
    view! {
        <section class="pile carte" aria-labelledby="mandat-papier">
            <h2 id="mandat-papier" class="vs-section-titre">"Saisir un mandat papier"</h2>
            {move || match comptes.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des foyers…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => view! { <p class="texte-attenue">"La saisie est réservée à la comptabilité."</p> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| comptes.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let mut options = modele::foyers_proposes(
                        l.into_iter().map(|c| (c.foyer_id, c.libelle_facturation)),
                    );
                    options.insert(0, (String::new(), "Choisir le foyer…".to_string()));
                    view! { <Selection id="mp-foyer" libelle="Foyer" valeur=foyer options=options requis=true/> }.into_any()
                }
            }}
            {move || payeurs.get().flatten().map(|r| match r {
                Err(e) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| payeurs.refetch())/> }.into_any(),
                Ok(l) if l.is_empty() => view! {
                    <Alerte niveau=Niveau::Info titre="Aucun payeur de ce foyer n'a de compte : le mandat ne peut pas être saisi.".to_string()/>
                }.into_any(),
                Ok(l) => {
                    let mut options = vec![(String::new(), "Choisir le payeur…".to_string())];
                    options.extend(l.into_iter().map(|p| (p.user_id.to_string(), p.nom)));
                    view! { <Selection id="mp-payeur" libelle="Payeur signataire" valeur=payeur options=options requis=true/> }.into_any()
                }
            })}
            <form class="pile" on:submit=envoyer novalidate>
                <ChampTexte id="mp-iban" libelle="IBAN" valeur=iban requis=true autocomplete="off"/>
                <ChampTexte id="mp-bic" libelle="BIC (facultatif)" valeur=bic autocomplete="off"/>
                <ChampTexte id="mp-titulaire" libelle="Titulaire du compte" valeur=titulaire requis=true autocomplete="off"/>
                <div class="ui-champ">
                    <label class="ui-champ__libelle" for="mp-scan">"Scan du mandat signé (PDF ou image, 10 Mo au maximum)"</label>
                    <input id="mp-scan" class="ui-champ__controle" type="file" accept="application/pdf,image/png,image/jpeg"
                        node_ref=champ on:change=choisir/>
                </div>
                {move || invalide.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <Bouton soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>"Enregistrer le mandat papier"</Bouton>
            </form>
        </section>
    }
}

#[component]
fn CarteMandat(mandat: MandatDto, ecriture: Ecriture, famille: bool) -> impl IntoView {
    let id = mandat.id;
    let motif = RwSignal::new(String::new());
    let signer = move || {
        ecriture.lancer(async move {
            let client = session::client();
            let defi = client.mandat_defi(id).await?;
            let assertion = webauthn::signer_defi(&defi.options)
                .await
                .map_err(echec_navigateur)?;
            client.mandat_signer(id, defi.defi_id, assertion).await?;
            Ok("Mandat signé.".to_string())
        });
    };
    let geste = move |nom: &'static str, avec_motif: bool, message: &'static str| {
        let m = motif.get_untracked();
        ecriture.lancer(async move {
            let texte = m.trim().to_string();
            let motif = if avec_motif && !texte.is_empty() {
                Some(texte.as_str())
            } else {
                None
            };
            session::client().mandat_geste(id, nom, motif).await?;
            Ok(message.to_string())
        });
    };
    let a_signer = mandat.statut == "en_attente_signature" || mandat.avenant_en_attente;
    let actif = mandat.statut == "actif";
    let suspendu = mandat.statut == "suspendu";
    let papier_a_controler = mandat.statut == "en_attente_controle";
    let en_cours =
        mandat.statut != "revoke" && mandat.statut != "caduc" && mandat.statut != "remplace";
    view! {
        <section class="pile carte" aria-label=format!("Mandat {}", mandat.rum)>
            <h2 class="vs-section-titre">{format!("Mandat {}", mandat.rum)}</h2>
            <p>
                <Badge libelle=libelle_statut(&mandat.statut).to_string() ton=ton_statut(&mandat.statut)/>
                " "{libelle_origine(&mandat.origine)}" — version "{mandat.version}
            </p>
            <p>"Compte : "<strong>{mandat.iban_masque.clone()}</strong>" ("{mandat.titulaire.clone()}")"</p>
            {mandat.a_resigner.then(|| view! {
                <Alerte niveau=Niveau::Info titre="Ce mandat reste valable ; signez-le en ligne pour en conserver la preuve.".to_string()/>
            })}
            {mandat.ne_sert_plus.then(|| view! { <p class="texte-attenue">"Ce mandat ne sert plus pour les prélèvements."</p> })}
            {mandat.motif.clone().map(|m| view! { <p class="texte-attenue">"Motif : "{m}</p> })}
            {mandat.caduc_avis_le.map(|d| view! {
                <Alerte niveau=Niveau::Avertissement titre=format!("Sans prélèvement depuis 36 mois : caduc 30 jours après l'avis du {}.", d.format("%d/%m/%Y"))/>
            })}
            <div class="rangee">
                {a_signer.then(|| view! {
                    <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| signer())>"Lire et signer (passkey)"</Bouton>
                })}
                {(famille && mandat.a_resigner && !a_signer).then(|| view! {
                    <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| signer())>"Signer en ligne"</Bouton>
                })}
                {(papier_a_controler && !famille).then(|| view! {
                    <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| geste("controle", false, "Mandat papier contrôlé."))>"Contrôler le mandat papier"</Bouton>
                })}
                {(actif && !famille).then(|| view! {
                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| geste("invitation", false, "Invitation envoyée."))>"Inviter à re-signer"</Bouton>
                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| geste("suspension", true, "Mandat suspendu."))>"Suspendre"</Bouton>
                })}
                {(suspendu && !famille).then(|| view! {
                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| geste("reactivation", true, "Mandat réactivé."))>"Réactiver"</Bouton>
                })}
                {en_cours.then(|| view! {
                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| geste("revocation", true, "Mandat révoqué."))>"Révoquer"</Bouton>
                })}
            </div>
            {(!famille && en_cours).then(|| view! {
                <ChampTexte id=format!("mandat-motif-{id}") libelle="Motif (obligatoire pour suspendre, réactiver ou révoquer)".to_string() valeur=motif requis=false/>
            })}
        </section>
    }
}
