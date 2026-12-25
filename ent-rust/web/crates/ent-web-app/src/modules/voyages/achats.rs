//! Bloc « Transport et prestataires » de la fiche d'une sortie : demandes de devis, relances, devis,
//! choix, signature par la direction, commande, confirmation, avenant et contacts du transporteur.
//!
//! L'écran n'ajoute aucune règle : le serveur vérifie droit, étape et version de chaque geste. Aucun
//! champ ne permet de saisir une adresse de destinataire : les envois visent l'annuaire.

use base64::Engine as _;
use ent_types::voyages::{ParamsCommandeDto, SortieDetailDto};
use ent_types::voyages_achats::{
    AchatsDto, AvenantSaisieDto, CommandeAchatDto, DevisDto, DevisSaisieDto,
};
use ent_web_api::ApiError;
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, Niveau, Selection, Squelette, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use super::budget::modele::euros;
use super::modele::periode;
use super::modele_achats::{
    a_relancer, bloc_utile, controler_demande, demandables, devis_a_signer, etape_achats,
    gestes_devis, libelle_categories, libelle_statut_commande, libelle_statut_devis,
    libelle_statut_envoi, libelle_type_envoi, lire_effectifs, peut_amender, peut_confirmer,
    peut_saisir_devis, signature_bloquee, ton_statut_devis,
};
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;
use crate::noyau::temps::date_heure_paris;

/// Télécharge un fichier rendu par l'API ; l'échec s'affiche.
pub(super) fn telecharger<F>(
    nom: String,
    mime: &'static str,
    erreur: RwSignal<Option<String>>,
    futur: F,
) where
    F: std::future::Future<Output = Result<Vec<u8>, ApiError>> + 'static,
{
    erreur.set(None);
    spawn_local(async move {
        match futur.await {
            Ok(o) => {
                if let Err(m) = enregistrer_telechargement(&nom, mime, &o) {
                    erreur.set(Some(m));
                }
            }
            Err(e) => erreur.set(Some(message_echec(e))),
        }
    });
}

#[cfg(target_arch = "wasm32")]
pub(super) async fn lire_fichier(
    champ: NodeRef<leptos::html::Input>,
) -> Result<Option<(String, Vec<u8>)>, String> {
    let Some(f) = champ
        .get_untracked()
        .and_then(|c| c.files())
        .and_then(|l| l.get(0))
    else {
        return Ok(None);
    };
    let tampon = wasm_bindgen_futures::JsFuture::from(f.array_buffer())
        .await
        .map_err(|_| "La lecture du fichier a échoué.".to_string())?;
    let octets = leptos::web_sys::js_sys::Uint8Array::new(&tampon).to_vec();
    Ok(Some((f.name(), octets)))
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) async fn lire_fichier(
    _champ: NodeRef<leptos::html::Input>,
) -> Result<Option<(String, Vec<u8>)>, String> {
    Ok(None)
}

/// Bloc de la fiche. `recharger` relit toute la fiche (la signature change l'étape du dossier).
#[component]
pub fn Achats(d: SortieDetailDto, recharger: Callback<()>) -> impl IntoView {
    let id = d.sortie.id;
    let contacts = d.acces.porteur || d.acces.encadrant;
    let achats =
        LocalResource::new(move || async move { session::client().voyage_achats(id).await });
    let local = Callback::new(move |_| achats.refetch());
    let ecriture = Ecriture::nouveau(local);
    let signature = Ecriture::nouveau(recharger);
    let sortie = StoredValue::new(d.sortie.clone());
    view! {
        {move || match achats.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des devis…"/> }.into_any(),
            // Pas de droit sur les achats : rien à afficher.
            Some(Err(ApiError::Interdit(_) | ApiError::Introuvable(_))) => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| achats.refetch())/> }.into_any(),
            Some(Ok(a)) => {
                let s = sortie.get_value();
                if !bloc_utile(s.besoin_car, &s.forme, &a) {
                    return ().into_any();
                }
                let etat = s.etat.clone();
                let version = s.version;
                let a_signer = devis_a_signer(&etat, &a).cloned();
                let bloquee = signature_bloquee(&etat, &a);
                let cartes = a.devis.iter().map(|x| {
                    let gestes = gestes_devis(&etat, &a, x);
                    view! { <CarteDevis id=id d=x.clone() confirmer=gestes.confirmer_montant choisir=gestes.choisir ecarter=gestes.ecarter ecriture=ecriture/> }
                }).collect_view();
                let demander = a.peut_gerer && etape_achats(&etat);
                let saisir = peut_saisir_devis(&etat, &a);
                view! {
                    <section aria-labelledby="voy-achats">
                        <h2 id="voy-achats" class="vs-section-titre">"Transport et prestataires"</h2>
                        <RetourEcriture ecriture=ecriture/>
                        <RetourEcriture ecriture=signature/>
                        {bloquee.map(|m| view! { <Alerte niveau=Niveau::Info titre=m.to_string()/> })}
                        {a_signer.map(|x| view! { <Signature id=id version=version devis=x ecriture=signature/> })}
                        <h3>"Devis"</h3>
                        {a.devis.is_empty().then(|| view! { <p class="texte-attenue">"Aucun devis pour l'instant."</p> })}
                        <ul class="voy-liste">{cartes}</ul>
                        {demander.then(|| view! { <Demandes id=id achats=a.clone() ecriture=ecriture/> })}
                        {saisir.then(|| view! { <SaisieDevis id=id ecriture=ecriture/> })}
                        <Commandes id=id etat=etat.clone() achats=a.clone() ecriture=ecriture/>
                        <Envois achats=a.clone() ecriture=ecriture/>
                        {a.peut_gerer.then(|| view! {
                            <super::message_transporteur::MessageTransporteur id=id
                                devis_de=a.devis.iter().map(|x| x.prestataire_id).collect() ecriture=ecriture/>
                        })}
                    </section>
                }.into_any()
            }
        }}
        {contacts.then(|| view! { <Contacts id=id/> })}
    }
}

/// Signature du devis retenu (direction) : elle porte sur l'empreinte lue et la version du dossier.
#[component]
fn Signature(id: Uuid, version: i32, devis: DevisDto, ecriture: Ecriture) -> impl IntoView {
    let lu = RwSignal::new(false);
    let perime_accepte = RwSignal::new(false);
    let perime = devis.perime;
    let echeance = devis
        .valide_jusqu_au
        .map(|j| j.format("%d/%m/%Y").to_string())
        .unwrap_or_default();
    let montant = devis.montant_centimes.map(euros).unwrap_or_default();
    let phrase = format!(
        "Devis retenu : {}, {montant} TTC{}.",
        devis.raison_sociale,
        devis
            .reference
            .as_ref()
            .map(|r| format!(", référence {r}"))
            .unwrap_or_default()
    );
    let devis = StoredValue::new(devis);
    let piece = devis.with_value(|d| d.document_id.is_some());
    let signer = Callback::new(move |_| {
        if !lu.get_untracked() {
            ecriture
                .erreur
                .set(Some("Confirmez que vous acceptez ce devis.".into()));
            return;
        }
        if perime && !perime_accepte.get_untracked() {
            ecriture
                .erreur
                .set(Some("Ce devis est périmé : confirmez que vous le signez tout de même, ou demandez un devis à jour.".into()));
            return;
        }
        let d = devis.get_value();
        ecriture.lancer(async move {
            let params = ParamsCommandeDto {
                version: Some(version),
                devis_id: Some(d.id),
                devis_rev: Some(d.rev),
                empreinte: d.empreinte.clone(),
                confirme: Some(true),
                accepte_perime: perime.then_some(true),
                ..Default::default()
            };
            session::client()
                .voyage_commande(id, "signer-devis", &params)
                .await?;
            Ok("Devis signé : le bon de commande est préparé et mis en envoi.".to_string())
        });
    });
    view! {
        <div class="voy-motif">
            <h3>"Signer le devis"</h3>
            <p>{phrase}</p>
            {piece.then(|| view! { <BoutonPiece id=id devis=devis.get_value()/> })}
            <p class="texte-attenue">"La signature enregistre votre accord (signature électronique simple), crée la commande et envoie le bon de commande au prestataire. Elle ne se retire pas : ensuite, on corrige par avenant."</p>
            <Case id="voy-signer-lu" libelle="J'ai lu ce devis et je l'accepte au nom de l'établissement" coche=lu/>
            {perime.then(|| view! {
                <Alerte niveau=Niveau::Avertissement titre=format!("Ce devis n'était valable que jusqu'au {echeance}. Le prestataire n'est plus tenu par son prix.")/>
                <Case id="voy-signer-perime" libelle="Je signe ce devis périmé en connaissance de cause" coche=perime_accepte/>
            })}
            <Bouton en_cours=ecriture.en_cours on_click=signer>"Signer et commander"</Bouton>
        </div>
    }
}

#[component]
fn BoutonPiece(id: Uuid, devis: DevisDto) -> impl IntoView {
    let erreur = RwSignal::new(None::<String>);
    let (did, nom) = (devis.id, devis.raison_sociale.clone());
    view! {
        <Bouton variante=Variante::Discret
            libelle_accessible=format!("Télécharger le devis de {nom}")
            on_click=Callback::new(move |_| telecharger(
                "devis.pdf".into(), "application/pdf", erreur,
                async move { session::client().voyage_devis_piece(id, did).await },
            ))>"Voir la pièce"</Bouton>
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
    }
}

#[component]
fn CarteDevis(
    id: Uuid,
    d: DevisDto,
    confirmer: bool,
    choisir: bool,
    ecarter: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let (did, rev, nom) = (d.id, d.rev, d.raison_sociale.clone());
    let montant = match (d.montant_centimes, d.montant_propose_centimes) {
        (Some(m), _) => format!("{} TTC", euros(m)),
        (None, Some(p)) => format!("Montant lu sur la pièce, à vérifier : {}", euros(p)),
        (None, None) => "Montant non renseigné".to_string(),
    };
    let propose = d
        .montant_centimes
        .or(d.montant_propose_centimes)
        .map(|c| format!("{},{:02}", c / 100, c % 100))
        .unwrap_or_default();
    let saisie = RwSignal::new(propose);
    let nom_form = nom.clone();
    view! {
        <li class="voy-carte">
            <div class="voy-carte__tete">
                <strong class="voy-carte__titre">{nom.clone()}</strong>
                <Badge libelle=libelle_statut_devis(&d.statut) ton=ton_statut_devis(&d.statut)/>
            </div>
            <p class="voy-carte__detail">{montant}</p>
            {d.reference.clone().map(|r| view! { <p class="voy-carte__detail">{format!("Référence : {r}")}</p> })}
            {d.valide_jusqu_au.map(|j| view! { <p class="voy-carte__detail">{format!("Valable jusqu'au {}{}", j.format("%d/%m/%Y"), if d.perime { " (périmé)" } else { "" })}</p> })}
            {d.inclus.clone().map(|t| view! { <p class="voy-carte__detail">{format!("Compris : {t}")}</p> })}
            {d.conditions_annulation.clone().map(|t| view! { <p class="voy-carte__detail">{format!("Annulation : {t}")}</p> })}
            <div class="voy-actions">
                {d.document_id.is_some().then(|| view! { <BoutonPiece id=id devis=d.clone()/> })}
                {choisir.then(|| view! {
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                        libelle_accessible=format!("Retenir le devis de {nom}")
                        on_click=Callback::new(move |_| ecriture.lancer(async move {
                            session::client().voyage_devis_choisir(id, did, rev).await?;
                            Ok("Devis retenu.".to_string())
                        }))>"Retenir ce devis"</Bouton>
                })}
                {ecarter.then(|| view! {
                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours
                        libelle_accessible=format!("Écarter le devis de {nom}")
                        on_click=Callback::new(move |_| ecriture.lancer(async move {
                            session::client().voyage_devis_ecarter(id, did).await?;
                            Ok("Devis écarté (il reste au dossier).".to_string())
                        }))>"Écarter"</Bouton>
                })}
            </div>
            {confirmer.then(|| view! {
                <form class="voy-motif" on:submit=move |ev: leptos::ev::SubmitEvent| {
                    ev.prevent_default();
                    let m = saisie.get_untracked();
                    ecriture.lancer(async move {
                        session::client().voyage_devis_montant(id, did, rev, m.trim()).await?;
                        Ok("Montant confirmé.".to_string())
                    });
                }>
                    <ChampTexte id=format!("voy-montant-{did}") libelle=format!("Montant TTC du devis de {nom_form}") valeur=saisie inputmode="decimal" requis=true/>
                    <Bouton soumettre=true variante=Variante::Secondaire en_cours=ecriture.en_cours>"Confirmer le montant"</Bouton>
                </form>
            })}
        </li>
    }
}

/// Demandes de devis (choix dans l'annuaire, aperçu puis confirmation) et relances.
#[component]
fn Demandes(id: Uuid, achats: AchatsDto, ecriture: Ecriture) -> impl IntoView {
    let choix =
        LocalResource::new(
            move || async move { session::client().voyage_prestataires_choix(id).await },
        );
    let coches = RwSignal::new(Vec::<(Uuid, String)>::new());
    let apercu = RwSignal::new(false);
    let relance = RwSignal::new(false);
    let relances = StoredValue::new(a_relancer(&achats.envois, &achats.devis));
    let preparer = move |_| {
        let ids: Vec<Uuid> = coches.with_untracked(|v| v.iter().map(|x| x.0).collect());
        match controler_demande(&ids) {
            Ok(()) => {
                ecriture.erreur.set(None);
                apercu.set(true);
            }
            Err(m) => ecriture.erreur.set(Some(m)),
        }
    };
    let envoyer = move |_| {
        let ids: Vec<Uuid> = coches.with_untracked(|v| v.iter().map(|x| x.0).collect());
        ecriture.lancer(async move {
            let v = session::client()
                .voyage_devis_demander(id, &ids, true)
                .await?;
            let partis = v.iter().filter(|e| e.statut == "envoye").count();
            Ok(if partis == v.len() {
                format!("{} demande(s) envoyée(s).", v.len())
            } else {
                format!(
                    "{} demande(s) enregistrée(s), {} en attente d'envoi.",
                    v.len(),
                    v.len() - partis
                )
            })
        });
    };
    view! {
        <h3>"Demander des devis"</h3>
        {move || match choix.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des prestataires…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| choix.refetch())/> }.into_any(),
            Some(Ok(v)) => {
                let libres = demandables(&v);
                let sans_adresse = v.iter().filter(|c| !c.joignable).count();
                view! {
                    {libres.is_empty().then(|| {
                        let texte = if v.iter().any(|c| c.demande_envoyee) {
                            "Tous les prestataires joignables ont déjà reçu la demande."
                        } else {
                            "Aucun prestataire à solliciter : l'annuaire est tenu par le secrétariat, la comptabilité et la direction."
                        };
                        view! { <p class="texte-attenue">{texte}</p> }
                    })}
                    {(sans_adresse > 0).then(|| view! { <p class="texte-attenue">{format!("{sans_adresse} prestataire(s) sans adresse vérifiée ne sont pas proposés.")}</p> })}
                    <ul class="voy-liste voy-liste--simple">
                        {libres.into_iter().map(|c| {
                            let coche = RwSignal::new(coches.with_untracked(|v| v.iter().any(|x| x.0 == c.id)));
                            let (pid, nom) = (c.id, c.raison_sociale.clone());
                            Effect::new(move |_| {
                                let oui = coche.get();
                                coches.update(|v| {
                                    v.retain(|x| x.0 != pid);
                                    if oui { v.push((pid, nom.clone())); }
                                });
                                apercu.set(false);
                            });
                            view! { <li><Case id=format!("voy-presta-{pid}") libelle=format!("{} ({})", c.raison_sociale, libelle_categories(&c.categories)) coche=coche/></li> }
                        }).collect_view()}
                    </ul>
                }.into_any()
            }
        }}
        <div class="voy-actions">
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(preparer)>"Préparer la demande de devis"</Bouton>
            {(!relances.with_value(Vec::is_empty)).then(|| view! {
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| relance.set(true))>"Relancer les prestataires sans réponse"</Bouton>
            })}
        </div>
        {move || apercu.get().then(|| view! {
            <div class="voy-motif">
                <p>"La demande, sans nom d'élève ni coordonnée de famille, partira à :"</p>
                <ul>{coches.get().into_iter().map(|x| view! { <li>{x.1}</li> }).collect_view()}</ul>
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(envoyer)>"Confirmer l'envoi"</Bouton>
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| apercu.set(false))>"Retour"</Bouton>
            </div>
        })}
        {move || relance.get().then(|| view! {
            <div class="voy-motif">
                <p>"Une relance partira à :"</p>
                <ul>{relances.get_value().into_iter().map(|n| view! { <li>{n}</li> }).collect_view()}</ul>
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                    let v = session::client().voyage_devis_relancer(id, true).await?;
                    Ok(format!("{} relance(s) préparée(s).", v.len()))
                }))>"Confirmer la relance"</Bouton>
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| relance.set(false))>"Retour"</Bouton>
            </div>
        })}
    }
}

/// Devis reçu hors courrier (téléphone, papier numérisé), avec sa pièce PDF.
#[component]
fn SaisieDevis(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let choix =
        LocalResource::new(
            move || async move { session::client().voyage_prestataires_choix(id).await },
        );
    let presta = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
    let montant = RwSignal::new(String::new());
    let validite = RwSignal::new(String::new());
    let inclus = RwSignal::new(String::new());
    let conditions = RwSignal::new(String::new());
    let champ = NodeRef::<leptos::html::Input>::new();
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(prestataire_id) = Uuid::parse_str(&presta.get_untracked()) else {
            ecriture
                .erreur
                .set(Some("Choisissez le prestataire du devis.".into()));
            return;
        };
        let option = |s: RwSignal<String>| {
            let v = s.get_untracked();
            (!v.trim().is_empty()).then(|| v.trim().to_string())
        };
        let mut saisie = DevisSaisieDto {
            prestataire_id,
            reference: option(reference),
            montant: option(montant),
            valide_jusqu_au: validite.get_untracked().parse().ok(),
            inclus: option(inclus),
            conditions_annulation: option(conditions),
            piece_nom: None,
            piece_base64: None,
        };
        ecriture.lancer(async move {
            if let Some((nom, octets)) = lire_fichier(champ).await.map_err(ApiError::Decodage)? {
                saisie.piece_nom = Some(nom);
                saisie.piece_base64 =
                    Some(base64::engine::general_purpose::STANDARD.encode(octets));
            }
            session::client().voyage_devis_ajouter(id, &saisie).await?;
            Ok("Devis ajouté au dossier.".to_string())
        });
    };
    view! {
        <div class="voy-actions">
            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>"Saisir un devis reçu"</Bouton>
        </div>
        // Le formulaire reste dans la page (le fichier choisi n'est pas perdu), seulement masqué.
        <div hidden=move || !ouvert.get()>
        <form class="voy-motif" on:submit=envoyer>
            {move || match choix.get() {
                Some(Ok(v)) => {
                    let mut options = vec![(String::new(), "Choisir…".to_string())];
                    options.extend(v.into_iter().map(|c| (c.id.to_string(), c.raison_sociale)));
                    view! { <Selection id="voy-devis-presta" libelle="Prestataire" valeur=presta options=options requis=true/> }.into_any()
                }
                _ => view! { <p class="texte-attenue">"Chargement des prestataires…"</p> }.into_any(),
            }}
            <ChampTexte id="voy-devis-ref" libelle="Référence du devis" valeur=reference/>
            <ChampTexte id="voy-devis-montant" libelle="Montant TTC" valeur=montant inputmode="decimal" aide="Laissé vide, le devis reste à confirmer."/>
            <ChampTexte id="voy-devis-validite" libelle="Valable jusqu'au" valeur=validite genre="date"/>
            <ZoneTexte id="voy-devis-inclus" libelle="Ce qui est compris" valeur=inclus/>
            <ZoneTexte id="voy-devis-annulation" libelle="Conditions d'annulation" valeur=conditions/>
            <label class="ui-champ__libelle" for="voy-devis-piece">"Devis en PDF"</label>
            <input id="voy-devis-piece" node_ref=champ type="file" accept="application/pdf"/>
            <Bouton soumettre=true en_cours=ecriture.en_cours>"Ajouter le devis"</Bouton>
        </form>
        </div>
    }
}

#[component]
fn Commandes(id: Uuid, etat: String, achats: AchatsDto, ecriture: Ecriture) -> impl IntoView {
    if achats.commandes.is_empty() {
        return ().into_any();
    }
    let cartes = achats
        .commandes
        .iter()
        .map(|c| {
            let confirmer = peut_confirmer(&etat, &achats, c);
            let amender = peut_amender(&etat, &achats, c);
            view! { <CarteCommande id=id c=c.clone() confirmer=confirmer amender=amender ecriture=ecriture/> }
        })
        .collect_view();
    view! {
        <h3>"Commande"</h3>
        <ul class="voy-liste">{cartes}</ul>
    }
    .into_any()
}

#[component]
fn BoutonAccord(id: Uuid, doc: Uuid, numero: i32) -> impl IntoView {
    let erreur = RwSignal::new(None::<String>);
    view! {
        <Bouton variante=Variante::Discret
            libelle_accessible=format!("Télécharger le bon pour accord de la commande n° {numero}")
            on_click=Callback::new(move |_| telecharger(
                format!("bon-pour-accord-{numero}.pdf"), "application/pdf", erreur,
                async move { session::client().voyage_document(id, doc).await },
            ))>"Bon pour accord"</Bouton>
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
    }
}

#[component]
fn CarteCommande(
    id: Uuid,
    c: CommandeAchatDto,
    confirmer: bool,
    amender: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let cid = c.id;
    let chauffeur = RwSignal::new(String::new());
    let tel = RwSignal::new(String::new());
    let avenant = RwSignal::new(false);
    let motif = RwSignal::new(String::new());
    let eleves = RwSignal::new(c.effectif_eleves_commande.to_string());
    let adultes = RwSignal::new(c.effectif_adultes_commande.to_string());
    let emettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let m = motif.get_untracked();
        if m.trim().is_empty() {
            ecriture.erreur.set(Some("Un avenant est motivé.".into()));
            return;
        }
        let (e, a) = match lire_effectifs(&eleves.get_untracked(), &adultes.get_untracked()) {
            Ok(x) => x,
            Err(msg) => {
                ecriture.erreur.set(Some(msg));
                return;
            }
        };
        ecriture.lancer(async move {
            let saisie = AvenantSaisieDto {
                motif: m.trim().to_string(),
                effectif_eleves: e,
                effectif_adultes: a,
                debut: None,
                fin: None,
                confirme: true,
            };
            session::client().voyage_avenant(id, cid, &saisie).await?;
            Ok("Avenant préparé et mis en envoi : la commande est à reconfirmer.".to_string())
        });
    };
    let noter = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (n, t) = (chauffeur.get_untracked(), tel.get_untracked());
        ecriture.lancer(async move {
            let option = |v: &str| (!v.trim().is_empty()).then(|| v.trim().to_string());
            session::client()
                .voyage_commande_achat_confirmer(
                    id,
                    cid,
                    option(&n).as_deref(),
                    option(&t).as_deref(),
                )
                .await?;
            Ok("Confirmation du prestataire notée.".to_string())
        });
    };
    let raison = c.raison_sociale.clone();
    view! {
        <li class="voy-carte">
            <div class="voy-carte__tete">
                <strong class="voy-carte__titre">{format!("Commande n° {} · {raison}", c.numero)}</strong>
                <Badge libelle=libelle_statut_commande(&c.statut)/>
            </div>
            <p class="voy-carte__detail">{format!("{} TTC, {} élève(s) et {} adulte(s)", euros(c.montant_centimes), c.effectif_eleves_commande, c.effectif_adultes_commande)}</p>
            <p class="voy-carte__detail">{periode(c.debut_commande, c.fin_commande)}</p>
            <p class="voy-carte__detail">{format!("Devis signé le {} ; {} avenant(s)", date_heure_paris(c.signe_le), c.nb_avenants)}</p>
            {c.bon_pour_accord_id.map(|doc| view! { <BoutonAccord id=id doc=doc numero=c.numero/> })}
            {confirmer.then(|| view! {
                <form class="voy-motif" on:submit=noter>
                    <ChampTexte id=format!("voy-chauffeur-{cid}") libelle="Conducteur (facultatif)" valeur=chauffeur/>
                    <ChampTexte id=format!("voy-tel-{cid}") libelle="Téléphone du conducteur (facultatif)" valeur=tel genre="tel" aide="Visible des seuls encadrants, effacé à la clôture."/>
                    <Bouton soumettre=true variante=Variante::Secondaire en_cours=ecriture.en_cours>"Noter la confirmation"</Bouton>
                </form>
            })}
            {amender.then(|| view! {
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| avenant.update(|o| *o = !*o))>"Préparer un avenant"</Bouton>
                {move || avenant.get().then(|| view! {
                    <form class="voy-motif" on:submit=emettre>
                        <ZoneTexte id=format!("voy-av-motif-{cid}") libelle="Motif de l'avenant" valeur=motif requis=true/>
                        <ChampTexte id=format!("voy-av-eleves-{cid}") libelle="Élèves" valeur=eleves genre="number" requis=true/>
                        <ChampTexte id=format!("voy-av-adultes-{cid}") libelle="Adultes" valeur=adultes genre="number" requis=true/>
                        <p class="texte-attenue">"L'avenant « annule et remplace » la commande et part au prestataire dès la confirmation."</p>
                        <Bouton soumettre=true en_cours=ecriture.en_cours>"Confirmer et envoyer l'avenant"</Bouton>
                    </form>
                })}
            })}
        </li>
    }
}

#[component]
fn Envois(achats: AchatsDto, ecriture: Ecriture) -> impl IntoView {
    if achats.envois.is_empty() {
        return ().into_any();
    }
    view! {
        <h3>"Messages aux prestataires"</h3>
        <ul class="voy-liste voy-liste--simple">
            {achats.envois.into_iter().map(|e| view! {
                <li class="voy-ligne">
                    <span>{format!("{} à {} · {} · {}", libelle_type_envoi(&e.type_), e.raison_sociale, libelle_statut_envoi(&e.statut), date_heure_paris(e.envoye_le.unwrap_or(e.cree_le)))}</span>
                </li>
            }).collect_view()}
        </ul>
        <p class="texte-attenue">"Les réponses par courrier électronique ne sont pas relevées automatiquement : saisissez le devis reçu, ou déposez le message (fichier .eml) dans « Courriers à trier »."</p>
        <RelanceFile ecriture=ecriture/>
    }
    .into_any()
}

/// Retente les messages restés en file (droit d'établissement sur les prestataires).
#[component]
fn RelanceFile(ecriture: Ecriture) -> impl IntoView {
    let moteur = crate::noyau::coquille::use_droits_moteur();
    view! {
        {move || moteur.get().a("voyages.prestataires").then(|| view! {
            <Bouton variante=Variante::Discret en_cours=ecriture.en_cours
                on_click=Callback::new(move |_| ecriture.lancer(async move {
                    let n = session::client().voyage_envois_retenter().await?;
                    Ok(format!("{n} message(s) parti(s)."))
                }))>"Réessayer les envois en attente"</Bouton>
        })}
    }
}

/// Conducteur et téléphone : encadrants et porteur seulement (le serveur refuse les autres).
#[component]
fn Contacts(id: Uuid) -> impl IntoView {
    let contacts =
        LocalResource::new(
            move || async move { session::client().voyage_contacts_transport(id).await },
        );
    view! {
        {move || match contacts.get() {
            Some(Ok(v)) if !v.is_empty() => view! {
                <section aria-labelledby="voy-contacts">
                    <h2 id="voy-contacts" class="vs-section-titre">"Contacts du transport"</h2>
                    <ul class="voy-liste voy-liste--simple">
                        {v.into_iter().map(|c| view! {
                            <li class="voy-ligne"><span>{format!(
                                "{} · {} · {}",
                                c.raison_sociale,
                                c.chauffeur_nom.unwrap_or_else(|| "conducteur non communiqué".into()),
                                c.chauffeur_tel.unwrap_or_else(|| "téléphone non communiqué".into()),
                            )}</span></li>
                        }).collect_view()}
                    </ul>
                </section>
            }.into_any(),
            Some(Err(ApiError::Interdit(_) | ApiError::Introuvable(_))) | Some(Ok(_)) | None => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| contacts.refetch())/> }.into_any(),
        }}
    }
}
