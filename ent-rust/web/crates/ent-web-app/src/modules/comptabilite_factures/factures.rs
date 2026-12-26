//! Écran des factures fournisseurs (CG-W3).

use ent_types::comptabilite_achats::{FactureDetailDto, LigneFactureBody};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::*;
use crate::modules::comptabilite_achats::ActionMotif;
use crate::modules::finances::modele::euros;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageFactures() -> impl IntoView {
    let moteur = use_droits_moteur();
    let etat = RwSignal::new(String::new());
    let choisie = RwSignal::new(None::<Uuid>);
    let liste = LocalResource::new(move || {
        let e = etat.get();
        async move { session::client().cg_factures(Some(e.as_str()), None).await }
    });
    let detail = LocalResource::new(move || {
        let id = choisie.get();
        async move {
            match id {
                Some(id) => session::client().cg_facture(id).await.map(Some),
                None => Ok(None),
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        liste.refetch();
        detail.refetch();
    }));
    let etats = [
        "",
        "a_rapprocher",
        "rapprochee",
        "bloquee",
        "litige",
        "bon_a_payer_1",
        "bon_a_payer",
        "payee",
        "annulee",
    ]
    .iter()
    .map(|e| {
        (
            e.to_string(),
            if e.is_empty() {
                "Tous les états".to_string()
            } else {
                libelle_etat_facture(e).to_string()
            },
        )
    })
    .collect::<Vec<_>>();
    view! {
        <Title text="Factures fournisseurs"/>
        <EnTetePage
            surtitre="Comptabilité".to_string()
            titre="Factures fournisseurs".to_string()
            sous_titre="Rapprochement avec la commande et la réception, blocages, litiges et bon à payer. L'IBAN imprimé sur une facture ne sert jamais à payer.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <section aria-labelledby="ff-liste">
            <h2 id="ff-liste" class="vs-section-titre">"Factures"</h2>
            <Selection id="ff-etat" libelle="État" valeur=etat options=etats/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des factures…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune facture" message="Déposez la première facture ci-dessous."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|f| {
                            let (id, texte, etat, ton) = (f.id, phrase_facture(&f), libelle_etat_facture(&f.etat), ton_facture(&f.etat));
                            view! {
                                <li class="voy-ligne">
                                    <span>{texte}</span>
                                    <Badge libelle=etat ton=ton/>
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| choisie.set(Some(id)))>"Ouvrir"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
        {move || match detail.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de la facture…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/> }.into_any(),
            Some(Ok(None)) => ().into_any(),
            Some(Ok(Some(d))) => view! { <Detail detail=d ecriture=ecriture/> }.into_any(),
        }}
        {move || moteur.get().a("factures_fournisseurs.deposer").then(|| view! { <Deposer ecriture=ecriture/> })}
    }
}

#[component]
fn Detail(detail: FactureDetailDto, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let f = detail.facture.clone();
    let id = f.id;
    let actions = actions_facture(&f);
    let etat_facture = f.etat.clone();
    let litige_ouvert = detail.litiges.iter().find(|l| l.clos_le.is_none()).cloned();
    view! {
        <section aria-labelledby="ff-detail">
            <h2 id="ff-detail" class="vs-section-titre">{format!("Facture {}", f.numero)}</h2>
            <p>{phrase_facture(&f)}</p>
            {f.blocage_detail.clone().map(|d| view! { <Alerte niveau=Niveau::Avertissement titre=d/> })}
            {f.iban_imprime_masque.clone().map(|m| view! { <p class="texte-attenue">{format!("IBAN imprimé sur le document : {m} (comparaison seulement, jamais utilisé pour payer).")}</p> })}
            <ul class="voy-liste voy-liste--simple">
                {detail.lignes.iter().map(|l| view! {
                    <li class="voy-ligne">{format!("{} × {} à {} HT (compte {}) : {} HT", l.quantite, l.designation,
                        euros(l.prix_unitaire_ht_centimes), l.compte_numero, euros(l.total_ht_centimes))}</li>
                }).collect_view()}
            </ul>
            <p>{format!("Total : {} HT, {} de TVA, {} TTC.", euros(f.total_ht_centimes), euros(f.total_tva_centimes), euros(f.total_ttc_centimes))}</p>
            {detail.rapprochement.as_ref().map(|r| view! { <p>{phrase_rapprochement(r)}</p> })}
            <h3>"Décisions"</h3>
            <ul class="voy-liste voy-liste--simple">
                {detail.decisions.iter().map(|d| view! {
                    <li class="voy-ligne">{format!("{} le {}{}", d.etape, d.le.format("%d/%m/%Y %H:%M"),
                        d.motif.as_deref().map(|m| format!(" — {m}")).unwrap_or_default())}</li>
                }).collect_view()}
            </ul>
            {(!detail.litiges.is_empty()).then(|| view! {
                <h3>"Litiges"</h3>
                <ul class="voy-liste voy-liste--simple">
                    {detail.litiges.iter().map(|l| view! {
                        <li class="voy-ligne">
                            <span>{phrase_litige(l)}</span>
                            <ul>{l.echanges.iter().map(|e| view! { <li>{format!("{} : {}", e.le.format("%d/%m/%Y"), e.message)}</li> }).collect_view()}</ul>
                        </li>
                    }).collect_view()}
                </ul>
            })}
            {move || litige_ouvert.clone().filter(|_| moteur.get().a("factures_fournisseurs.gerer")).map(|_| view! { <LitigeEnCours id=id ecriture=ecriture/> })}
            <div class="voy-ligne">
                {actions.into_iter().map(|a| view! { <ActionFacture id=id action=a etat=etat_facture.clone() ecriture=ecriture/> }).collect_view()}
            </div>
        </section>
    }
}

#[component]
fn ActionFacture(
    id: Uuid,
    action: &'static str,
    etat: String,
    ecriture: Ecriture,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let libelle = libelle_action_facture(action);
    let droits = droits_action_facture(action, &etat);
    view! {
        {move || { let mo = moteur.get(); droits.iter().any(|d| mo.a(d)) }.then(|| {
            if facture_motif_requis(action) {
                view! {
                    <ActionMotif id=format!("ff-{action}-{id}") libelle_bouton=libelle libelle_motif="Motif" ecriture=ecriture
                        action=Callback::new(move |m: String| {
                            ecriture.lancer(async move {
                                let d = session::client().cg_decider_facture(id, action, &m).await?;
                                Ok(message_apres_action(libelle, &d.facture.etat))
                            })
                        })/>
                }
                .into_any()
            } else if action == "litige" {
                view! { <OuvrirLitige id=id ecriture=ecriture/> }.into_any()
            } else {
                view! {
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            let d = if action == "rapprocher" {
                                session::client().cg_rapprocher_facture(id).await?
                            } else {
                                session::client().cg_bon_a_payer(id).await?
                            };
                            Ok(message_apres_action(libelle, &d.facture.etat))
                        })
                    })>{libelle}</Bouton>
                }
                .into_any()
            }
        })}
    }
}

#[component]
fn OuvrirLitige(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    let avoir = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <details>
            <summary>"Ouvrir un litige"</summary>
            <p class="texte-attenue">"La facture sort des échéances tant que le litige est ouvert."</p>
            <ChampTexte id=format!("ff-lit-motif-{id}") libelle="Motif du litige" valeur=motif/>
            <ChampTexte id=format!("ff-lit-avoir-{id}") libelle="Avoir attendu (€, facultatif)" valeur=avoir inputmode="decimal"/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                match composer_litige(&motif.get_untracked(), &avoir.get_untracked()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(b) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            session::client().cg_ouvrir_litige(id, &b).await?;
                            Ok("Litige ouvert : la facture sort des échéances.".to_string())
                        })
                    }
                }
            })>"Ouvrir le litige"</Bouton>
        </details>
    }
}

#[component]
fn LitigeEnCours(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let message = RwSignal::new(String::new());
    let resolution = RwSignal::new("avoir".to_string());
    let conclusion = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let options = ["avoir", "accord", "maintenue"]
        .iter()
        .map(|r| (r.to_string(), libelle_resolution(r).to_string()))
        .collect::<Vec<_>>();
    view! {
        <details>
            <summary>"Échanger sur le litige ou le clore"</summary>
            <ChampTexte id=format!("ff-ech-{id}") libelle="Message au fournisseur ou note interne" valeur=message/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let m = message.get_untracked();
                if m.trim().is_empty() {
                    erreur.set(Some("Le message est vide.".into()));
                    return;
                }
                erreur.set(None);
                message.set(String::new());
                ecriture.lancer(async move {
                    session::client().cg_echange_litige(id, m.trim()).await?;
                    Ok("Échange consigné.".to_string())
                })
            })>"Consigner l'échange"</Bouton>
            <Selection id=format!("ff-res-{id}") libelle="Résolution" valeur=resolution options=options/>
            <ChampTexte id=format!("ff-concl-{id}") libelle="Note de clôture (facultatif)" valeur=conclusion/>
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                match composer_cloture_litige(&resolution.get_untracked(), &conclusion.get_untracked()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(b) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            session::client().cg_clore_litige(id, &b).await?;
                            Ok("Litige clos.".to_string())
                        })
                    }
                }
            })>"Clore le litige"</Bouton>
        </details>
    }
}

#[derive(Clone, Copy)]
struct LigneSaisie {
    cle: u32,
    designation: RwSignal<String>,
    quantite: RwSignal<String>,
    pu: RwSignal<String>,
    tva: RwSignal<String>,
    compte: RwSignal<String>,
    /// Ligne de la commande rapprochée (vide : ligne hors commande, compte à saisir).
    ligne_commande: RwSignal<String>,
}

impl LigneSaisie {
    fn nouvelle(cle: u32) -> Self {
        Self {
            cle,
            designation: RwSignal::new(String::new()),
            quantite: RwSignal::new("1".to_string()),
            pu: RwSignal::new(String::new()),
            tva: RwSignal::new("20".to_string()),
            compte: RwSignal::new(String::new()),
            ligne_commande: RwSignal::new(String::new()),
        }
    }
    fn composer(&self) -> Result<LigneFactureBody, String> {
        let mut l = composer_ligne_facture(
            &self.designation.get_untracked(),
            &self.quantite.get_untracked(),
            &self.pu.get_untracked(),
            &self.tva.get_untracked(),
            &self.compte.get_untracked(),
        )?;
        l.commande_ligne_id = Uuid::parse_str(self.ligne_commande.get_untracked().trim()).ok();
        Ok(l)
    }
}

#[component]
fn Deposer(ecriture: Ecriture) -> impl IntoView {
    let fournisseur = RwSignal::new(String::new());
    let commande = RwSignal::new(String::new());
    let avoir = RwSignal::new(false);
    let reference = RwSignal::new(String::new());
    let date = RwSignal::new(String::new());
    let echeance = RwSignal::new(String::new());
    let iban = RwSignal::new(String::new());
    let lignes = RwSignal::new(vec![LigneSaisie::nouvelle(0)]);
    let prochaine = RwSignal::new(1u32);
    let erreur = RwSignal::new(None::<String>);
    let fournisseurs = LocalResource::new(|| async {
        session::client().cg_fournisseurs(Some("actif"), None).await
    });
    let commandes = LocalResource::new(|| async { session::client().cg_commandes(None).await });
    // Lignes de la commande choisie : chaque ligne de facture se rattache à l'une d'elles (rapprochement à trois voies).
    let detail_commande = LocalResource::new(move || {
        let c = commande.get();
        async move {
            match Uuid::parse_str(c.trim()) {
                Ok(id) => session::client().cg_commande(id).await.map(|d| d.lignes),
                Err(_) => Ok(Vec::new()),
            }
        }
    });
    // Autre commande : les lignes ne restent pas rattachées à la précédente (le serveur les refuserait).
    Effect::new(move |_| {
        commande.track();
        lignes.with_untracked(|v| v.iter().for_each(|l| l.ligne_commande.set(String::new())));
    });
    view! {
        <section aria-labelledby="ff-deposer">
            <h2 id="ff-deposer" class="vs-section-titre">"Déposer une facture"</h2>
            <p class="texte-attenue">"Saisie manuelle. Sans commande (énergie, eau, téléphone), indiquez le compte de chaque ligne. Un doublon ou un IBAN imprimé différent bloque la facture avec une explication."</p>
            {move || {
                let mut options = vec![(String::new(), "— choisir —".to_string())];
                if let Some(Ok(l)) = fournisseurs.get() {
                    options.extend(l.into_iter().map(|f| (f.id.to_string(), format!("{} — {}", f.numero, f.raison_sociale))));
                }
                view! { <Selection id="ff-fournisseur" libelle="Fournisseur" valeur=fournisseur options=options requis=true/> }
            }}
            {move || {
                let mut options = vec![(String::new(), "Sans commande".to_string())];
                if let Some(Ok(l)) = commandes.get() {
                    options.extend(l.into_iter().filter(|c| matches!(c.etat.as_str(), "emise" | "partielle" | "recue"))
                        .map(|c| (c.id.to_string(), format!("{} — {}", c.numero, c.fournisseur_nom))));
                }
                view! { <Selection id="ff-commande" libelle="Commande rapprochée" valeur=commande options=options/> }
            }}
            <Case id="ff-avoir" libelle="C'est un avoir" coche=avoir/>
            <ChampTexte id="ff-ref" libelle="Numéro imprimé sur la facture" valeur=reference requis=true/>
            <ChampTexte id="ff-date" libelle="Date de la facture" valeur=date genre="date" requis=true/>
            <ChampTexte id="ff-ech" libelle="Échéance (sinon, conditions du fournisseur)" valeur=echeance genre="date"/>
            <ChampTexte id="ff-iban" libelle="IBAN imprimé sur la facture (facultatif)" valeur=iban autocomplete="off"
                aide="Comparé à l'IBAN validé du fournisseur, jamais utilisé pour payer."/>
            <h3>"Lignes"</h3>
            <For each=move || lignes.get() key=|l| l.cle let:l>
                <fieldset class="ui-champ">
                    <legend class="ui-champ__libelle">{format!("Ligne {}", l.cle + 1)}</legend>
                    {move || {
                        let lignes_cmd = detail_commande.get().and_then(Result::ok).unwrap_or_default();
                        (!lignes_cmd.is_empty()).then(|| {
                            let mut options = vec![(String::new(), "Hors commande".to_string())];
                            options.extend(lignes_cmd.iter().map(|c| (
                                c.id.to_string(),
                                format!("{} — {} × {}", c.designation, c.quantite, euros_ligne(c.prix_unitaire_ht_centimes)),
                            )));
                            let source = lignes_cmd.clone();
                            Effect::new(move |_| {
                                let choix = l.ligne_commande.get();
                                if let Some(c) = source.iter().find(|c| c.id.to_string() == choix) {
                                    l.designation.set(c.designation.clone());
                                    l.quantite.set(c.quantite.to_string());
                                    l.pu.set(format!("{}.{:02}", c.prix_unitaire_ht_centimes / 100, c.prix_unitaire_ht_centimes % 100));
                                    l.tva.set(format!("{}", f64::from(c.tva_bp) / 100.0));
                                }
                            });
                            view! { <Selection id=format!("ff-l-cmd-{}", l.cle) libelle="Ligne de la commande" valeur=l.ligne_commande options=options
                                aide="Préremplit la ligne ; modifiez la quantité ou le prix si la facture diffère : l'écart sera signalé."/> }
                        })
                    }}
                    <ChampTexte id=format!("ff-l-des-{}", l.cle) libelle="Désignation" valeur=l.designation/>
                    <ChampTexte id=format!("ff-l-q-{}", l.cle) libelle="Quantité" valeur=l.quantite inputmode="numeric"/>
                    <ChampTexte id=format!("ff-l-pu-{}", l.cle) libelle="Prix unitaire HT (€)" valeur=l.pu inputmode="decimal"/>
                    <ChampTexte id=format!("ff-l-tva-{}", l.cle) libelle="TVA (%)" valeur=l.tva inputmode="decimal"/>
                    <ChampTexte id=format!("ff-l-cpt-{}", l.cle) libelle="Compte (obligatoire hors commande)" valeur=l.compte inputmode="numeric"/>
                </fieldset>
            </For>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                let k = prochaine.get_untracked();
                prochaine.set(k + 1);
                lignes.update(|v| v.push(LigneSaisie::nouvelle(k)));
            })>"Ajouter une ligne"</Bouton>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let mut composees = Vec::new();
                for l in lignes.get_untracked() {
                    match l.composer() {
                        Ok(c) => composees.push(c),
                        Err(m) => { erreur.set(Some(format!("Ligne {} : {m}", l.cle + 1))); return; }
                    }
                }
                match composer_facture(
                    &fournisseur.get_untracked(), avoir.get_untracked(), &commande.get_untracked(), &reference.get_untracked(),
                    &date.get_untracked(), &echeance.get_untracked(), &iban.get_untracked(), composees,
                ) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(b) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            let d = session::client().cg_deposer_facture(&b).await?;
                            iban.set(String::new());
                            Ok(format!("Facture {} déposée : {}.", d.facture.numero, libelle_etat_facture(&d.facture.etat)))
                        })
                    }
                }
            })>"Déposer la facture"</Bouton>
        </section>
    }
}

/// Prix unitaire en euros pour un libellé de choix (« 4,20 € »).
fn euros_ligne(centimes: i64) -> String {
    format!("{},{:02} €", centimes / 100, centimes % 100)
}
