//! Écran des fournisseurs (CG-W1).

use ent_types::comptabilite_achats::{
    BanqueFournisseurDto, DoublonFournisseurDto, FournisseurDetailDto, FusionnerFournisseursBody,
    ModifierAchatParametreBody,
};
use ent_web_api::ApiError;
use ent_web_ui::{
    Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Recherche, Selection, Squelette,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::*;
use super::ActionMotif;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageFournisseurs() -> impl IntoView {
    let moteur = use_droits_moteur();
    let etat = RwSignal::new("actif".to_string());
    let q = RwSignal::new(String::new());
    let choisi = RwSignal::new(None::<Uuid>);
    let liste = LocalResource::new(move || {
        let (e, mot) = (etat.get(), q.get());
        async move {
            session::client()
                .cg_fournisseurs(Some(e.as_str()), Some(mot.trim()))
                .await
        }
    });
    let detail = LocalResource::new(move || {
        let id = choisi.get();
        async move {
            match id {
                Some(id) => session::client().cg_fournisseur(id).await.map(Some),
                None => Ok(None),
            }
        }
    });
    let vigilances =
        LocalResource::new(|| async { session::client().cg_vigilances_a_echoir().await });
    let fusions = LocalResource::new(|| async { session::client().cg_fusions().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        liste.refetch();
        detail.refetch();
        vigilances.refetch();
        fusions.refetch();
    }));
    let etats = vec![
        (String::new(), "Tous les états".to_string()),
        ("actif".to_string(), "Actifs".to_string()),
        ("bloque".to_string(), "Bloqués".to_string()),
        ("archive".to_string(), "Archivés".to_string()),
    ];
    view! {
        <Title text="Fournisseurs"/>
        <EnTetePage
            surtitre="Comptabilité".to_string()
            titre="Fournisseurs".to_string()
            sous_titre="Fiches, coordonnées bancaires et vigilance. Un nouvel IBAN n'est utilisable qu'après contre-appel, validation par une autre personne et période de carence.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <section aria-labelledby="fo-vigilance">
            <h2 id="fo-vigilance" class="vs-section-titre">"Attestations à renouveler"</h2>
            {move || match vigilances.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement de la vigilance…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| vigilances.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune attestation expirée ou proche de l'échéance."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|v| view! { <li class="voy-ligne">{phrase_vigilance(&v)}</li> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
        {move || match fusions.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <section aria-labelledby="fo-fusions">
                    <h2 id="fo-fusions" class="vs-section-titre">"Fusions à décider"</h2>
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|p| view! { <DecisionFusion proposition=p ecriture=ecriture/> }).collect_view()}
                    </ul>
                </section>
            }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| fusions.refetch())/> }.into_any(),
            _ => ().into_any(),
        }}
        <section aria-labelledby="fo-liste">
            <h2 id="fo-liste" class="vs-section-titre">"Fiches"</h2>
            <Selection id="fo-etat" libelle="État" valeur=etat options=etats/>
            <Recherche id="fo-q" libelle="Rechercher un fournisseur" valeur=q/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des fournisseurs…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun fournisseur" message="Créez la première fiche ci-dessous."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|f| {
                            let (id, texte, etat, ton) = (f.id, phrase_fournisseur(&f, crate::noyau::temps::aujourdhui()), libelle_etat_fournisseur(&f.etat), ton_fournisseur(&f.etat));
                            view! {
                                <li class="voy-ligne">
                                    <span>{texte}</span>
                                    <Badge libelle=etat ton=ton/>
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| choisi.set(Some(id)))>"Ouvrir la fiche"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
        {move || match detail.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de la fiche…"/> }.into_any(),
            Some(Err(ApiError::Introuvable(_))) => view! { <p class="texte-attenue">"Fiche introuvable."</p> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/> }.into_any(),
            Some(Ok(None)) => ().into_any(),
            Some(Ok(Some(d))) => view! { <Fiche detail=d ecriture=ecriture/> }.into_any(),
        }}
        {move || moteur.get().a("fournisseurs.gerer").then(|| view! { <Creer ecriture=ecriture/> })}
        {move || moteur.get().a("comptabilite.parametrer").then(|| view! { <ReglageFusion ecriture=ecriture/> })}
    }
}

#[component]
fn Fiche(detail: FournisseurDetailDto, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let f = detail.fournisseur.clone();
    let id = f.id;
    let bloque = f.etat == "bloque";
    let actif = f.etat == "actif";
    let archivable = matches!(f.etat.as_str(), "actif" | "bloque");
    let gerer = move || moteur.get().a("fournisseurs.gerer");
    let valider_iban = move || moteur.get().a("fournisseurs.iban.valider");
    view! {
        <section aria-labelledby="fo-fiche">
            <h2 id="fo-fiche" class="vs-section-titre">{format!("{} — {}", f.numero, f.raison_sociale)}</h2>
            <p>{phrase_fournisseur(&f, crate::noyau::temps::aujourdhui())}</p>
            <p class="texte-attenue">
                {format!("Règlement à {} jours{}.", f.delai_reglement_jours, if f.fin_de_mois { " fin de mois" } else { "" })}
            </p>
            {(!detail.doublons.is_empty()).then(|| view! {
                <p role="status">"Doublons probables :"</p>
                <ul class="voy-liste voy-liste--simple">
                    {detail.doublons.iter().map(|d| view! {
                        <li class="voy-ligne">{format!("{} — {} ({})", d.numero, d.raison_sociale, libelle_critere_doublon(&d.critere))}</li>
                    }).collect_view()}
                </ul>
            })}
            {
                let doublons = detail.doublons.clone();
                move || (gerer() && archivable && !doublons.is_empty())
                    .then(|| view! { <ProposerFusion id=id doublons=doublons.clone() ecriture=ecriture/> })
            }
            {
                let avant = SaisieFiche::depuis(&f);
                let modifiable = !matches!(f.etat.as_str(), "archive" | "fusionne");
                move || (gerer() && modifiable)
                    .then(|| view! { <ModifierFiche id=id avant=avant.clone() ecriture=ecriture/> })
            }
            <h3>"Contacts"</h3>
            {if detail.contacts.is_empty() {
                view! { <p class="texte-attenue">"Aucun contact enregistré. Le contre-appel d'un IBAN se fait sur le numéro d'un contact connu avant la proposition."</p> }.into_any()
            } else {
                view! {
                    <ul class="voy-liste voy-liste--simple">
                        {detail.contacts.iter().filter(|c| c.actif).map(|c| view! {
                            <li class="voy-ligne">{format!("{}{}{}{}", c.nom,
                                c.fonction.as_deref().map(|x| format!(", {x}")).unwrap_or_default(),
                                c.telephone.as_deref().map(|x| format!(", {x}")).unwrap_or_default(),
                                if c.principal { " (principal)" } else { "" })}</li>
                        }).collect_view()}
                    </ul>
                }.into_any()
            }}
            {move || gerer().then(|| view! { <AjouterContact id=id ecriture=ecriture/> })}
            <h3>"Coordonnées bancaires"</h3>
            {if detail.banques.is_empty() {
                view! { <p class="texte-attenue">"Aucun IBAN proposé."</p> }.into_any()
            } else {
                view! {
                    <ul class="voy-liste voy-liste--simple">
                        {detail.banques.into_iter().map(|b| {
                            let en_attente = b.etat == "en_attente";
                            let texte = phrase_banque(&b);
                            view! {
                                <li class="voy-ligne">
                                    <span>{texte}</span>
                                    {(en_attente).then(|| view! { <DecisionIban banque=b.clone() ecriture=ecriture peut_valider=Signal::derive(valider_iban)/> })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any()
            }}
            {move || gerer().then(|| view! { <ProposerIban id=id ecriture=ecriture/> })}
            <h3>"Vigilance"</h3>
            {if detail.vigilances.is_empty() {
                view! { <p class="texte-attenue">"Aucune attestation saisie."</p> }.into_any()
            } else {
                view! {
                    <ul class="voy-liste voy-liste--simple">
                        {detail.vigilances.iter().map(|v| view! { <li class="voy-ligne">{phrase_vigilance(v)}</li> }).collect_view()}
                    </ul>
                }.into_any()
            }}
            {move || gerer().then(|| view! { <SaisirVigilance id=id ecriture=ecriture/> })}
            {move || gerer().then(|| view! {
                <div class="voy-ligne">
                    {if bloque {
                        view! {
                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                ecriture.lancer(async move {
                                    session::client().cg_debloquer_fournisseur(id).await?;
                                    Ok("Fournisseur débloqué.".to_string())
                                })
                            })>"Débloquer"</Bouton>
                        }.into_any()
                    } else if actif {
                        view! {
                            <ActionMotif id="fo-bloquer" libelle_bouton="Bloquer le fournisseur" libelle_motif="Motif du blocage" ecriture=ecriture
                                action=Callback::new(move |m: String| {
                                    ecriture.lancer(async move {
                                        session::client().cg_bloquer_fournisseur(id, &m).await?;
                                        Ok("Fournisseur bloqué : plus de commande, paiements retenus.".to_string())
                                    })
                                })/>
                        }.into_any()
                    } else {
                        ().into_any()
                    }}
                    {archivable.then(|| view! {
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().cg_archiver_fournisseur(id).await?;
                            Ok("Fournisseur archivé.".to_string())
                        })
                    })>"Archiver"</Bouton>
                    })}
                </div>
            })}
        </section>
    }
}

/// Rattacher cette fiche à l'un de ses doublons : elle disparaît, l'autre reste.
#[component]
fn ProposerFusion(
    id: Uuid,
    doublons: Vec<DoublonFournisseurDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let mut options: Vec<(String, String)> = Vec::new();
    for d in &doublons {
        let cle = d.fournisseur_id.to_string();
        if !options.iter().any(|(c, _)| *c == cle) {
            options.push((cle, format!("{} — {}", d.numero, d.raison_sociale)));
        }
    }
    let cible = RwSignal::new(options.first().map(|o| o.0.clone()).unwrap_or_default());
    view! {
        <details>
            <summary>"Fusionner cette fiche dans une autre"</summary>
            <p class="texte-attenue">
                "Cette fiche disparaît : ses demandes, commandes, contrats et factures rejoignent l'autre, et les factures non réglées seront \
                 payées sur l'IBAN de l'autre fiche. Une autre personne confirme la fusion."
            </p>
            <Selection id=format!("fo-fus-cible-{id}") libelle="Fiche qui reste" valeur=cible options=options/>
            <ActionMotif id=format!("fo-fus-{id}") libelle_bouton="Proposer la fusion" libelle_motif="Pourquoi ces deux fiches n'en font qu'une" ecriture=ecriture
                action=Callback::new(move |motif: String| {
                    let Ok(cible_id) = Uuid::parse_str(&cible.get_untracked()) else { return };
                    ecriture.lancer(async move {
                        let p = session::client()
                            .cg_proposer_fusion(id, &FusionnerFournisseursBody { cible_id, motif })
                            .await?;
                        Ok(message_fusion(&p))
                    })
                })/>
        </details>
    }
}

/// Une fusion proposée : les deux fiches et leurs IBAN, puis la décision d'une autre personne (ou le retrait par qui gère les fiches).
#[component]
fn DecisionFusion(
    proposition: ent_types::comptabilite_achats::PropositionFusionDto,
    ecriture: Ecriture,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let (id, par_moi) = (proposition.id, proposition.proposee_par_moi);
    let decider = move || moteur.get().a("fournisseurs.iban.valider");
    view! {
        <li class="voy-ligne">
            <div>
                {phrases_fusion(&proposition).into_iter().map(|p| view! { <p>{p}</p> }).collect_view()}
                {par_moi.then(|| view! { <p class="texte-attenue">"Vous l'avez proposée : une autre personne doit la confirmer."</p> })}
                {move || (decider() && !par_moi).then(|| view! {
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().cg_confirmer_fusion(id).await?;
                            Ok("Fiches fusionnées.".to_string())
                        })
                    })>"Confirmer la fusion"</Bouton>
                })}
                {move || (decider() && !par_moi).then(|| view! {
                    <ActionMotif id=format!("fo-fus-refus-{id}") libelle_bouton="Refuser la fusion" libelle_motif="Motif du refus" ecriture=ecriture
                        action=Callback::new(move |m: String| {
                            ecriture.lancer(async move {
                                session::client().cg_refuser_fusion(id, &m).await?;
                                Ok("Fusion refusée.".to_string())
                            })
                        })/>
                })}
                {move || moteur.get().a("fournisseurs.gerer").then(|| view! {
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().cg_annuler_fusion(id).await?;
                            Ok("Proposition de fusion retirée.".to_string())
                        })
                    })>"Retirer la proposition"</Bouton>
                })}
            </div>
        </li>
    }
}

/// Réglage de l'établissement : fusion à deux personnes (coché par défaut).
#[component]
fn ReglageFusion(ecriture: Ecriture) -> impl IntoView {
    let coche = RwSignal::new(true);
    let lu = LocalResource::new(|| async { session::client().cg_achat_parametres().await });
    Effect::new(move |_| {
        if let Some(Ok(p)) = lu.get() {
            coche.set(p.fusion_deux_personnes);
        }
    });
    view! {
        <section aria-labelledby="fo-reglage">
            <h2 id="fo-reglage" class="vs-section-titre">"Réglage des fusions"</h2>
            <p class="texte-attenue">"À décocher seulement si une seule personne tient la comptabilité : la fusion se fait alors en une fois."</p>
            {move || match lu.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement du réglage…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lu.refetch())/> }.into_any(),
                Some(Ok(_)) => view! {
                    <Case id="fo-reglage-fusion" libelle="Une autre personne confirme chaque fusion de fournisseurs" coche=coche/>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let b = ModifierAchatParametreBody { fusion_deux_personnes: Some(coche.get_untracked()), ..Default::default() };
                        ecriture.lancer(async move {
                            session::client().cg_modifier_achat_parametres(&b).await?;
                            Ok("Réglage enregistré.".to_string())
                        })
                    })>"Enregistrer le réglage"</Bouton>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn DecisionIban(
    banque: BanqueFournisseurDto,
    ecriture: Ecriture,
    peut_valider: Signal<bool>,
) -> impl IntoView {
    let id = banque.id;
    let contre_fait = banque.contre_appel_le.is_some();
    let numero = RwSignal::new(String::new());
    let note = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <div>
            {(!contre_fait).then(|| view! {
                <details>
                    <summary>"Consigner le contre-appel"</summary>
                    <ChampTexte id=format!("fo-ca-num-{id}") libelle="Numéro appelé (celui d'un contact déjà enregistré)" valeur=numero genre="tel"/>
                    <ChampTexte id=format!("fo-ca-note-{id}") libelle="Ce qui a été confirmé, et par qui" valeur=note/>
                    {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        match composer_contre_appel(&numero.get_untracked(), &note.get_untracked()) {
                            Err(m) => erreur.set(Some(m)),
                            Ok(b) => {
                                erreur.set(None);
                                ecriture.lancer(async move {
                                    session::client().cg_contre_appel_iban(id, &b).await?;
                                    Ok("Contre-appel consigné.".to_string())
                                })
                            }
                        }
                    })>"Consigner"</Bouton>
                </details>
            })}
            {move || (contre_fait && peut_valider.get()).then(|| view! {
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        session::client().cg_valider_iban(id).await?;
                        Ok("IBAN validé : la carence commence.".to_string())
                    })
                })>"Valider l'IBAN"</Bouton>
            })}
            {move || peut_valider.get().then(|| view! {
                <ActionMotif id=format!("fo-refus-{id}") libelle_bouton="Refuser l'IBAN" libelle_motif="Motif du refus" ecriture=ecriture
                    action=Callback::new(move |m: String| {
                        ecriture.lancer(async move {
                            session::client().cg_refuser_iban(id, &m).await?;
                            Ok("IBAN refusé.".to_string())
                        })
                    })/>
            })}
        </div>
    }
}

#[component]
fn ProposerIban(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let iban = RwSignal::new(String::new());
    let titulaire = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let alertes = RwSignal::new(Vec::<String>::new());
    view! {
        <details>
            <summary>"Proposer un IBAN"</summary>
            <p class="texte-attenue">"L'IBAN saisi est chiffré par le serveur et ne s'affichera plus jamais en entier. La personne qui le propose ne peut pas le valider."</p>
            <ChampTexte id=format!("fo-iban-{id}") libelle="IBAN" valeur=iban autocomplete="off"/>
            <ChampTexte id=format!("fo-titulaire-{id}") libelle="Titulaire du compte" valeur=titulaire/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            {move || alertes.get().into_iter().map(|a| view! { <p role="status">{a}</p> }).collect_view()}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                match composer_iban(&iban.get_untracked(), &titulaire.get_untracked()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(b) => {
                        erreur.set(None);
                        iban.set(String::new());
                        ecriture.lancer(async move {
                            let r = session::client().cg_proposer_iban(id, &b).await?;
                            let n = r.alertes.len();
                            alertes.set(r.alertes);
                            Ok(if n == 0 { "IBAN proposé : contre-appel puis validation attendus.".to_string() }
                               else { format!("IBAN proposé, {n} alerte(s) à lire.") })
                        })
                    }
                }
            })>"Proposer"</Bouton>
        </details>
    }
}

#[component]
fn AjouterContact(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let nom = RwSignal::new(String::new());
    let tel = RwSignal::new(String::new());
    let courriel = RwSignal::new(String::new());
    let principal = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    view! {
        <details>
            <summary>"Ajouter un contact"</summary>
            <ChampTexte id=format!("fo-c-nom-{id}") libelle="Nom" valeur=nom/>
            <ChampTexte id=format!("fo-c-tel-{id}") libelle="Téléphone" valeur=tel genre="tel"/>
            <ChampTexte id=format!("fo-c-mail-{id}") libelle="Courriel" valeur=courriel genre="email"/>
            <Case id=format!("fo-c-princ-{id}") libelle="Contact principal" coche=principal/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let n = nom.get_untracked();
                if n.trim().is_empty() {
                    erreur.set(Some("Le nom du contact est obligatoire.".into()));
                    return;
                }
                erreur.set(None);
                let b = ent_types::comptabilite_achats::AjouterContactBody {
                    nom: n.trim().to_string(),
                    fonction: None,
                    courriel: Some(courriel.get_untracked()).filter(|c| !c.trim().is_empty()),
                    telephone: Some(tel.get_untracked()).filter(|c| !c.trim().is_empty()),
                    principal: principal.get_untracked(),
                };
                ecriture.lancer(async move {
                    session::client().cg_ajouter_contact_fournisseur(id, &b).await?;
                    Ok("Contact ajouté.".to_string())
                })
            })>"Ajouter"</Bouton>
        </details>
    }
}

#[component]
fn SaisirVigilance(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let genre = RwSignal::new("urssaf".to_string());
    let emise = RwSignal::new(String::new());
    let echeance = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let types = ["urssaf", "fiscale", "kbis", "assurance", "autre"]
        .iter()
        .map(|t| (t.to_string(), libelle_type_attestation(t).to_string()))
        .collect::<Vec<_>>();
    view! {
        <details>
            <summary>"Saisir une attestation"</summary>
            <Selection id=format!("fo-v-type-{id}") libelle="Type" valeur=genre options=types/>
            <ChampTexte id=format!("fo-v-emise-{id}") libelle="Émise le" valeur=emise genre="date"/>
            <ChampTexte id=format!("fo-v-ech-{id}") libelle="Échéance" valeur=echeance genre="date"/>
            <ChampTexte id=format!("fo-v-ref-{id}") libelle="Référence (facultatif)" valeur=reference/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                match composer_vigilance(&genre.get_untracked(), &emise.get_untracked(), &echeance.get_untracked(), &reference.get_untracked()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(b) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            session::client().cg_saisir_vigilance(id, &b).await?;
                            Ok("Attestation enregistrée.".to_string())
                        })
                    }
                }
            })>"Enregistrer"</Bouton>
        </details>
    }
}

#[component]
fn ModifierFiche(id: Uuid, avant: SaisieFiche, ecriture: Ecriture) -> impl IntoView {
    let raison = RwSignal::new(avant.raison_sociale.clone());
    let siren = RwSignal::new(avant.siren.clone());
    let siret = RwSignal::new(avant.siret.clone());
    let tva = RwSignal::new(avant.tva_intracom.clone());
    let adresse = RwSignal::new(avant.adresse.clone());
    let cp = RwSignal::new(avant.code_postal.clone());
    let ville = RwSignal::new(avant.ville.clone());
    let courriel = RwSignal::new(avant.courriel.clone());
    let telephone = RwSignal::new(avant.telephone.clone());
    let delai = RwSignal::new(avant.delai.clone());
    let fin_de_mois = RwSignal::new(avant.fin_de_mois);
    let categorie = RwSignal::new(avant.categorie_code.clone());
    let erreur = RwSignal::new(None::<String>);
    let categories = LocalResource::new(|| async { session::client().cg_categories_achat().await });
    let avant = StoredValue::new(avant);
    view! {
        <details>
            <summary>"Modifier la fiche"</summary>
            <p class="texte-attenue">"L'IBAN ne se change pas ici : il se propose plus bas, puis une autre personne le valide après un contre-appel."</p>
            <ChampTexte id="fo-m-raison" libelle="Raison sociale" valeur=raison requis=true/>
            <ChampTexte id="fo-m-siren" libelle="SIREN" valeur=siren/>
            <ChampTexte id="fo-m-siret" libelle="SIRET" valeur=siret/>
            <ChampTexte id="fo-m-tva" libelle="N° de TVA intracommunautaire" valeur=tva/>
            <ChampTexte id="fo-m-adresse" libelle="Adresse" valeur=adresse/>
            <ChampTexte id="fo-m-cp" libelle="Code postal" valeur=cp/>
            <ChampTexte id="fo-m-ville" libelle="Ville" valeur=ville/>
            <ChampTexte id="fo-m-courriel" libelle="Courriel" valeur=courriel/>
            <ChampTexte id="fo-m-tel" libelle="Téléphone" valeur=telephone/>
            <ChampTexte id="fo-m-delai" libelle="Délai de règlement (jours)" valeur=delai inputmode="numeric"/>
            <Case id="fo-m-fdm" libelle="Fin de mois" coche=fin_de_mois/>
            {move || {
                let mut options = vec![(String::new(), "— inchangée —".to_string())];
                if let Some(Ok(c)) = categories.get() {
                    options.extend(c.into_iter().filter(|c| c.actif).map(|c| (c.code, c.libelle)));
                }
                view! { <Selection id="fo-m-cat" libelle="Catégorie habituelle" valeur=categorie options=options/> }
            }}
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let apres = SaisieFiche {
                    raison_sociale: raison.get_untracked(),
                    siren: siren.get_untracked(),
                    siret: siret.get_untracked(),
                    tva_intracom: tva.get_untracked(),
                    adresse: adresse.get_untracked(),
                    code_postal: cp.get_untracked(),
                    ville: ville.get_untracked(),
                    courriel: courriel.get_untracked(),
                    telephone: telephone.get_untracked(),
                    delai: delai.get_untracked(),
                    fin_de_mois: fin_de_mois.get_untracked(),
                    categorie_code: categorie.get_untracked(),
                };
                match composer_modification_fournisseur(&avant.get_value(), &apres) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(b) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            session::client().cg_modifier_fournisseur(id, &b).await?;
                            Ok("Fiche fournisseur mise à jour.".to_string())
                        })
                    }
                }
            })>"Enregistrer la fiche"</Bouton>
        </details>
    }
}

#[component]
fn Creer(ecriture: Ecriture) -> impl IntoView {
    let raison = RwSignal::new(String::new());
    let siren = RwSignal::new(String::new());
    let courriel = RwSignal::new(String::new());
    let tel = RwSignal::new(String::new());
    let delai = RwSignal::new(String::new());
    let fin_de_mois = RwSignal::new(false);
    let doublon = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    view! {
        <section aria-labelledby="fo-creer">
            <h2 id="fo-creer" class="vs-section-titre">"Nouveau fournisseur"</h2>
            <p class="texte-attenue">"Un fournisseur se crée ici, jamais automatiquement à la lecture d'une facture. Si un fournisseur du même SIREN ou du même nom existe, le serveur refuse tant que vous n'avez pas coché la case de vérification."</p>
            <ChampTexte id="fo-raison" libelle="Raison sociale" valeur=raison requis=true/>
            <ChampTexte id="fo-siren" libelle="SIREN (9 chiffres)" valeur=siren inputmode="numeric"/>
            <ChampTexte id="fo-courriel" libelle="Courriel" valeur=courriel genre="email"/>
            <ChampTexte id="fo-tel" libelle="Téléphone" valeur=tel genre="tel"/>
            <ChampTexte id="fo-delai" libelle="Délai de règlement (jours)" valeur=delai inputmode="numeric" aide="Laissez vide pour le délai par défaut de l'établissement."/>
            <Case id="fo-fdm" libelle="Fin de mois" coche=fin_de_mois/>
            <Case id="fo-doublon" libelle="J'ai vérifié : ce n'est pas un doublon" coche=doublon/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                match composer_fournisseur(
                    &raison.get_untracked(), &siren.get_untracked(), &courriel.get_untracked(), &tel.get_untracked(),
                    &delai.get_untracked(), fin_de_mois.get_untracked(), doublon.get_untracked(),
                ) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(b) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            let d = session::client().cg_creer_fournisseur(&b).await?;
                            raison.set(String::new());
                            Ok(format!("Fournisseur {} créé.", d.fournisseur.numero))
                        })
                    }
                }
            })>"Créer le fournisseur"</Bouton>
        </section>
    }
}
