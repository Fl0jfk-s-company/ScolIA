//! Écran des achats (CG-W2) : demandes, file du valideur, commandes, réceptions, reliquats.

use ent_types::comptabilite_achats::{
    CommandeDetailDto, CommandeDto, CreerCommandeBody, DemandeDetailDto, DemandeDto,
    LigneDemandeBody, LigneDemandeDto,
};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::enveloppes::Enveloppes;
use super::modele::*;
use super::public::{CommandePublique, ServiceFait};
use super::receptions::{Denrees, SuiviReceptions};
use super::ActionMotif;
use crate::modules::finances::modele::euros;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageAchats() -> impl IntoView {
    let moteur = use_droits_moteur();
    let demande_choisie = RwSignal::new(None::<Uuid>);
    let commande_choisie = RwSignal::new(None::<Uuid>);
    let mes =
        LocalResource::new(|| async { session::client().cg_demandes(Some("mes"), None).await });
    let a_valider = LocalResource::new(|| async {
        session::client().cg_demandes(Some("a_valider"), None).await
    });
    let validees = LocalResource::new(|| async {
        session::client()
            .cg_demandes(Some("toutes"), Some("validee"))
            .await
    });
    let detail_demande = LocalResource::new(move || {
        let id = demande_choisie.get();
        async move {
            match id {
                Some(id) => session::client().cg_demande(id).await.map(Some),
                None => Ok(None),
            }
        }
    });
    let commandes = LocalResource::new(|| async { session::client().cg_commandes(None).await });
    let detail_commande = LocalResource::new(move || {
        let id = commande_choisie.get();
        async move {
            match id {
                Some(id) => session::client().cg_commande(id).await.map(Some),
                None => Ok(None),
            }
        }
    });
    let reliquats = LocalResource::new(|| async { session::client().cg_reliquats().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        mes.refetch();
        a_valider.refetch();
        validees.refetch();
        detail_demande.refetch();
        commandes.refetch();
        detail_commande.refetch();
        reliquats.refetch();
    }));
    view! {
        <Title text="Achats"/>
        <EnTetePage
            surtitre="Comptabilité".to_string()
            titre="Achats".to_string()
            sous_titre="Demandes, validation, commandes et réceptions. Personne ne valide sa propre demande ; un dépassement du disponible se décide, avec un motif.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <section aria-labelledby="ac-mes">
            <h2 id="ac-mes" class="vs-section-titre">"Mes demandes"</h2>
            <ListeDemandes ressource=mes choisie=demande_choisie vide="Vous n'avez fait aucune demande."/>
        </section>
        {move || moteur.get().a("achats.demander").then(|| view! { <NouvelleDemande ecriture=ecriture/> })}
        {move || moteur.get().a("achats.valider").then(|| view! {
            <section aria-labelledby="ac-valider">
                <h2 id="ac-valider" class="vs-section-titre">"À valider"</h2>
                <ListeDemandes ressource=a_valider choisie=demande_choisie vide="Aucune demande n'attend votre validation."/>
            </section>
        })}
        {move || match detail_demande.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de la demande…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail_demande.refetch())/> }.into_any(),
            Some(Ok(None)) => ().into_any(),
            Some(Ok(Some(d))) => view! { <DetailDemande detail=d ecriture=ecriture/> }.into_any(),
        }}
        {move || (moteur.get().a("achats.demander") || moteur.get().a("budget.preparer") || moteur.get().a("budget.voter")).then(|| view! { <Enveloppes/> })}
        {move || (moteur.get().a("achats.commander") || moteur.get().a("achats.receptionner")).then(|| view! {
            <section aria-labelledby="ac-commandes">
                <h2 id="ac-commandes" class="vs-section-titre">"Commandes"</h2>
                {move || match commandes.get() {
                    None => view! { <Squelette lignes=3 libelle="Chargement des commandes…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| commandes.refetch())/> }.into_any(),
                    Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune commande" message="Une commande naît d'une ou plusieurs demandes validées d'un même fournisseur."/> }.into_any(),
                    Some(Ok(l)) => view! { <ListeCommandes liste=l choisie=commande_choisie/> }.into_any(),
                }}
            </section>
        })}
        {move || moteur.get().a("achats.commander").then(|| view! { <NouvelleCommande validees=validees ecriture=ecriture/> })}
        {move || match detail_commande.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de la commande…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail_commande.refetch())/> }.into_any(),
            Some(Ok(None)) => ().into_any(),
            Some(Ok(Some(c))) => view! { <DetailCommande detail=c ecriture=ecriture/> }.into_any(),
        }}
        {move || (moteur.get().a("achats.demander") || moteur.get().a("budget.preparer") || moteur.get().a("budget.voter")).then(|| view! { <Enveloppes/> })}
        {move || (moteur.get().a("achats.commander") || moteur.get().a("achats.receptionner")).then(|| view! {
            <SuiviReceptions/>
            <CommandePublique/>
            <Denrees/>
        })}
        <section aria-labelledby="ac-reliquats">
            <h2 id="ac-reliquats" class="vs-section-titre">"Reliquats à recevoir"</h2>
            {move || match reliquats.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des reliquats…"/> }.into_any(),
                // Sans droit de lecture des commandes, la section reste muette plutôt que d'alarmer.
                Some(Err(ent_web_api::ApiError::Interdit(_))) => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| reliquats.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Rien n'est en attente de livraison."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.iter().map(|r| view! { <li class="voy-ligne">{phrase_reliquat(r)}</li> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ListeDemandes(
    ressource: LocalResource<Result<Vec<DemandeDto>, ent_web_api::ApiError>>,
    choisie: RwSignal<Option<Uuid>>,
    #[prop(into)] vide: String,
) -> impl IntoView {
    view! {
        {move || match ressource.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des demandes…"/> }.into_any(),
            Some(Err(ent_web_api::ApiError::Interdit(_))) => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ressource.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">{vide.clone()}</p> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="voy-liste voy-liste--simple">
                    {l.into_iter().map(|d| {
                        let (id, texte, etat, ton) = (d.id, phrase_demande(&d), libelle_etat_demande(&d.etat), ton_demande(&d.etat));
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
    }
}

/// Une ligne en cours de saisie : un signal par champ, clé croissante.
#[derive(Clone, Copy)]
struct LigneSaisie {
    cle: u32,
    designation: RwSignal<String>,
    quantite: RwSignal<String>,
    pu: RwSignal<String>,
    tva: RwSignal<String>,
    compte: RwSignal<String>,
    categorie: RwSignal<String>,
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
            categorie: RwSignal::new(String::new()),
        }
    }
    fn composer(&self) -> Result<LigneDemandeBody, String> {
        let mut l = composer_ligne_demande(
            &self.designation.get_untracked(),
            &self.quantite.get_untracked(),
            &self.pu.get_untracked(),
            &self.tva.get_untracked(),
            &self.compte.get_untracked(),
        )?;
        let cat = self.categorie.get_untracked();
        if l.compte_numero.is_none() && cat.is_empty() {
            return Err("Choisissez une catégorie d'achat ou saisissez un compte.".into());
        }
        l.categorie_code = Some(cat).filter(|c| !c.is_empty());
        Ok(l)
    }
}

impl LigneSaisie {
    /// Reprend une ligne enregistrée pour la corriger.
    fn depuis(cle: u32, l: &LigneDemandeDto) -> Self {
        let decimal = |v: i64| format!("{},{:02}", v / 100, v % 100);
        let s = Self::nouvelle(cle);
        s.designation.set(l.designation.clone());
        s.quantite.set(l.quantite.to_string());
        s.pu.set(decimal(l.pu_ht_centimes));
        s.tva.set(decimal(i64::from(l.tva_bp)));
        s.compte.set(l.compte_numero.clone());
        s.categorie
            .set(l.categorie_code.clone().unwrap_or_default());
        s
    }
}

#[component]
fn ModifierDemande(
    demande: DemandeDto,
    lignes_actuelles: Vec<LigneDemandeDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = demande.id;
    let objet = RwSignal::new(demande.objet.clone());
    let fournisseur = RwSignal::new(
        demande
            .fournisseur_id
            .map(|f| f.to_string())
            .unwrap_or_default(),
    );
    let suggere = RwSignal::new(demande.fournisseur_suggere.clone().unwrap_or_default());
    let date = RwSignal::new(
        demande
            .date_souhaitee
            .map(|d| d.to_string())
            .unwrap_or_default(),
    );
    let lieu = RwSignal::new(demande.lieu_livraison.clone().unwrap_or_default());
    let justification = RwSignal::new(demande.justification.clone().unwrap_or_default());
    let remplacer = RwSignal::new(false);
    let saisies: Vec<LigneSaisie> = lignes_actuelles
        .iter()
        .zip(0u32..)
        .map(|(l, k)| LigneSaisie::depuis(k, l))
        .collect();
    let prochaine = RwSignal::new(saisies.len() as u32);
    // L'unité et l'article d'une ligne ne se saisissent pas ici : on les garde.
    let origine = StoredValue::new(lignes_actuelles);
    let lignes = RwSignal::new(saisies);
    let erreur = RwSignal::new(None::<String>);
    let categories = LocalResource::new(|| async { session::client().cg_categories_achat().await });
    let fournisseurs = LocalResource::new(|| async {
        session::client()
            .cg_fournisseurs(Some("actif"), Some(""))
            .await
    });
    view! {
        <details>
            <summary>"Modifier la demande"</summary>
            <ChampTexte id="ac-m-objet" libelle="Objet" valeur=objet requis=true/>
            {move || {
                let mut options = vec![(String::new(), "— inchangé —".to_string())];
                if let Some(Ok(f)) = fournisseurs.get() {
                    options.extend(f.into_iter().map(|f| (f.id.to_string(), f.raison_sociale)));
                }
                view! { <Selection id="ac-m-fournisseur" libelle="Fournisseur enregistré" valeur=fournisseur options=options/> }
            }}
            <ChampTexte id="ac-m-suggere" libelle="Fournisseur suggéré" valeur=suggere/>
            <ChampTexte id="ac-m-date" libelle="Date souhaitée" valeur=date genre="date"/>
            <ChampTexte id="ac-m-lieu" libelle="Lieu de livraison" valeur=lieu/>
            <ZoneTexte id="ac-m-justif" libelle="Justification" valeur=justification/>
            <Case id="ac-m-remplacer" libelle="Corriger aussi les lignes" coche=remplacer/>
            <div hidden=move || !remplacer.get()>
                <For each=move || lignes.get() key=|l| l.cle let:l>
                    <fieldset class="ui-champ">
                        <legend class="ui-champ__libelle">{format!("Ligne {}", l.cle + 1)}</legend>
                        <ChampTexte id=format!("ac-m-des-{}", l.cle) libelle="Désignation" valeur=l.designation/>
                        <ChampTexte id=format!("ac-m-q-{}", l.cle) libelle="Quantité" valeur=l.quantite inputmode="numeric"/>
                        <ChampTexte id=format!("ac-m-pu-{}", l.cle) libelle="Prix unitaire HT (€)" valeur=l.pu inputmode="decimal"/>
                        <ChampTexte id=format!("ac-m-tva-{}", l.cle) libelle="TVA (%)" valeur=l.tva inputmode="decimal"/>
                        {move || {
                            let mut options = vec![(String::new(), "— choisir —".to_string())];
                            if let Some(Ok(c)) = categories.get() {
                                options.extend(c.into_iter().filter(|c| c.actif).map(|c| (c.code, c.libelle)));
                            }
                            view! { <Selection id=format!("ac-m-cat-{}", l.cle) libelle="Catégorie d'achat" valeur=l.categorie options=options/> }
                        }}
                        <ChampTexte id=format!("ac-m-cpt-{}", l.cle) libelle="Compte (facultatif)" valeur=l.compte inputmode="numeric"/>
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                            lignes.update(|v| v.retain(|x| x.cle != l.cle));
                        })>"Retirer cette ligne"</Bouton>
                    </fieldset>
                </For>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                    let k = prochaine.get_untracked();
                    prochaine.set(k + 1);
                    lignes.update(|v| v.push(LigneSaisie::nouvelle(k)));
                })>"Ajouter une ligne"</Bouton>
            </div>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let nouvelles = if remplacer.get_untracked() {
                    let avant = origine.get_value();
                    let mut composees = Vec::new();
                    for l in lignes.get_untracked() {
                        match l.composer() {
                            Ok(mut c) => {
                                if let Some(a) = avant.get(l.cle as usize) {
                                    c.unite = Some(a.unite.clone());
                                    c.article_code = a.article_code.clone();
                                }
                                composees.push(c);
                            }
                            Err(m) => { erreur.set(Some(format!("Ligne {} : {m}", l.cle + 1))); return; }
                        }
                    }
                    if composees.is_empty() {
                        erreur.set(Some("Gardez au moins une ligne.".to_string()));
                        return;
                    }
                    Some(composees)
                } else {
                    None
                };
                match composer_modification_demande(
                    &objet.get_untracked(), Uuid::parse_str(&fournisseur.get_untracked()).ok(), &suggere.get_untracked(),
                    &date.get_untracked(), &lieu.get_untracked(), &justification.get_untracked(), nouvelles,
                ) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(b) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            let d = session::client().cg_modifier_demande(id, &b).await?;
                            Ok(format!("Demande {} mise à jour.", d.demande.numero))
                        })
                    }
                }
            })>"Enregistrer les corrections"</Bouton>
        </details>
    }
}

#[component]
fn NouvelleDemande(ecriture: Ecriture) -> impl IntoView {
    let objet = RwSignal::new(String::new());
    let suggere = RwSignal::new(String::new());
    let date = RwSignal::new(String::new());
    let lieu = RwSignal::new(String::new());
    let justification = RwSignal::new(String::new());
    let lignes = RwSignal::new(vec![LigneSaisie::nouvelle(0)]);
    let prochaine = RwSignal::new(1u32);
    let erreur = RwSignal::new(None::<String>);
    let categories = LocalResource::new(|| async { session::client().cg_categories_achat().await });
    view! {
        <section aria-labelledby="ac-nouvelle">
            <h2 id="ac-nouvelle" class="vs-section-titre">"Nouvelle demande"</h2>
            <p class="texte-attenue">"La demande reste en brouillon jusqu'à sa soumission ; vous y verrez le disponible de votre enveloppe et ce que la validation exigera."</p>
            <ChampTexte id="ac-objet" libelle="Objet" valeur=objet requis=true/>
            <ChampTexte id="ac-suggere" libelle="Fournisseur suggéré" valeur=suggere/>
            <ChampTexte id="ac-date" libelle="Date souhaitée" valeur=date genre="date"/>
            <ChampTexte id="ac-lieu" libelle="Lieu de livraison" valeur=lieu/>
            <ZoneTexte id="ac-justif" libelle="Justification" valeur=justification/>
            <h3>"Lignes"</h3>
            <For each=move || lignes.get() key=|l| l.cle let:l>
                <fieldset class="ui-champ">
                    <legend class="ui-champ__libelle">{format!("Ligne {}", l.cle + 1)}</legend>
                    <ChampTexte id=format!("ac-l-des-{}", l.cle) libelle="Désignation" valeur=l.designation/>
                    <ChampTexte id=format!("ac-l-q-{}", l.cle) libelle="Quantité" valeur=l.quantite inputmode="numeric"/>
                    <ChampTexte id=format!("ac-l-pu-{}", l.cle) libelle="Prix unitaire HT (€)" valeur=l.pu inputmode="decimal"/>
                    <ChampTexte id=format!("ac-l-tva-{}", l.cle) libelle="TVA (%)" valeur=l.tva inputmode="decimal"/>
                    {move || {
                        let mut options = vec![(String::new(), "— choisir —".to_string())];
                        if let Some(Ok(c)) = categories.get() {
                            options.extend(c.into_iter().filter(|c| c.actif).map(|c| (c.code, c.libelle)));
                        }
                        view! { <Selection id=format!("ac-l-cat-{}", l.cle) libelle="Catégorie d'achat" valeur=l.categorie options=options/> }
                    }}
                    <ChampTexte id=format!("ac-l-cpt-{}", l.cle) libelle="Compte (facultatif)" valeur=l.compte inputmode="numeric"
                        aide="Prime sur la catégorie si vous le saisissez."/>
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
                match composer_demande(
                    &objet.get_untracked(), None, &suggere.get_untracked(), &date.get_untracked(),
                    &lieu.get_untracked(), &justification.get_untracked(), composees,
                ) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(b) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            let d = session::client().cg_creer_demande(&b).await?;
                            objet.set(String::new());
                            Ok(format!("Demande {} enregistrée en brouillon.", d.demande.numero))
                        })
                    }
                }
            })>"Enregistrer le brouillon"</Bouton>
        </section>
    }
}

#[component]
fn DetailDemande(detail: DemandeDetailDto, ecriture: Ecriture) -> impl IntoView {
    let d = detail.demande.clone();
    let id = d.id;
    let alertes = alertes_controle(&detail.controles);
    let depassement = d.depassement || detail.controles.depassement;
    let actions = actions_demande(&d);
    let devis_libelle = RwSignal::new(String::new());
    let devis_montant = RwSignal::new(String::new());
    let devis_retenu = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    let peut_devis = matches!(d.etat.as_str(), "brouillon" | "a_completer");
    view! {
        <section aria-labelledby="ac-detail">
            <h2 id="ac-detail" class="vs-section-titre">{format!("Demande {}", d.numero)}</h2>
            <p>{phrase_demande(&d)}</p>
            {d.justification.clone().map(|j| view! { <p class="texte-attenue">{format!("Justification : {j}")}</p> })}
            <ul class="voy-liste voy-liste--simple">
                {detail.lignes.iter().map(|l| view! {
                    <li class="voy-ligne">{format!("{} × {} à {} HT (compte {}) : {} HT", l.quantite, l.designation,
                        euros(l.pu_ht_centimes), l.compte_numero, euros(l.total_ht_centimes))}</li>
                }).collect_view()}
            </ul>
            {peut_devis.then(|| view! {
                <ModifierDemande demande=d.clone() lignes_actuelles=detail.lignes.clone() ecriture=ecriture/>
            })}
            {alertes.into_iter().map(|a| view! { <Alerte niveau=Niveau::Avertissement titre=a/> }).collect_view()}
            <h3>"Disponible des enveloppes concernées"</h3>
            <ul class="voy-liste voy-liste--simple">
                {detail.controles.disponibles.iter().map(|x| view! { <li class="voy-ligne">{phrase_disponible(x)}</li> }).collect_view()}
            </ul>
            <h3>"Devis"</h3>
            {if detail.devis.is_empty() {
                view! { <p class="texte-attenue">"Aucun devis joint."</p> }.into_any()
            } else {
                view! {
                    <ul class="voy-liste voy-liste--simple">
                        {detail.devis.iter().map(|x| view! {
                            <li class="voy-ligne">{format!("{} : {} TTC{}", x.libelle, euros(x.montant_ttc_centimes), if x.retenu { " (retenu)" } else { "" })}</li>
                        }).collect_view()}
                    </ul>
                }.into_any()
            }}
            {peut_devis.then(|| view! {
                <details>
                    <summary>"Joindre un devis"</summary>
                    <ChampTexte id="ac-devis-lib" libelle="Fournisseur ou référence du devis" valeur=devis_libelle/>
                    <ChampTexte id="ac-devis-mnt" libelle="Montant TTC (€)" valeur=devis_montant inputmode="decimal"/>
                    <Case id="ac-devis-retenu" libelle="Devis retenu" coche=devis_retenu/>
                    {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        match composer_devis(&devis_libelle.get_untracked(), &devis_montant.get_untracked(), devis_retenu.get_untracked()) {
                            Err(m) => erreur.set(Some(m)),
                            Ok(b) => {
                                erreur.set(None);
                                ecriture.lancer(async move {
                                    session::client().cg_ajouter_devis(id, &b).await?;
                                    Ok("Devis joint.".to_string())
                                })
                            }
                        }
                    })>"Joindre"</Bouton>
                </details>
            })}
            <h3>"Historique"</h3>
            <ul class="voy-liste voy-liste--simple">
                {detail.validations.iter().map(|v| view! {
                    <li class="voy-ligne">{format!("{} le {} : {}{}", v.etape, v.le.format("%d/%m/%Y %H:%M"), v.decision,
                        v.motif.as_deref().map(|m| format!(" — {m}")).unwrap_or_default())}</li>
                }).collect_view()}
            </ul>
            <div class="voy-ligne">
                {actions.iter().map(|a| {
                    let a: &'static str = a;
                    view! { <ActionDemande id=id action=a depassement=depassement ecriture=ecriture/> }
                }).collect_view()}
            </div>
        </section>
    }
}

#[component]
fn ActionDemande(
    id: Uuid,
    action: &'static str,
    depassement: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let libelle = libelle_action_demande(action);
    let message = confirmation_action_demande(action).to_string();
    if motif_requis(action, depassement) {
        view! {
            <ActionMotif id=format!("ac-{action}-{id}") libelle_bouton=libelle libelle_motif="Motif" ecriture=ecriture
                action=Callback::new(move |m: String| {
                    let message = message.clone();
                    ecriture.lancer(async move {
                        session::client().cg_decider_demande(id, action, Some(m)).await?;
                        Ok(message)
                    })
                })/>
        }.into_any()
    } else if action == "soumettre" {
        let derogation = RwSignal::new(String::new());
        view! {
            <details>
                <summary>{libelle}</summary>
                <ChampTexte id=format!("ac-derog-{id}") libelle="Dérogation à la règle des deux devis (facultatif)" valeur=derogation/>
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let m = Some(derogation.get_untracked().trim().chars().take(300).collect::<String>()).filter(|m| !m.is_empty());
                    ecriture.lancer(async move {
                        session::client().cg_soumettre_demande(id, m).await?;
                        Ok("Demande soumise à validation.".to_string())
                    })
                })>"Soumettre à validation"</Bouton>
            </details>
        }.into_any()
    } else {
        view! {
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let message = message.clone();
                ecriture.lancer(async move {
                    session::client().cg_decider_demande(id, action, None).await?;
                    Ok(message)
                })
            })>{libelle}</Bouton>
        }
        .into_any()
    }
}

#[component]
fn ListeCommandes(liste: Vec<CommandeDto>, choisie: RwSignal<Option<Uuid>>) -> impl IntoView {
    view! {
        <ul class="voy-liste voy-liste--simple">
            {liste.into_iter().map(|c| {
                let (id, texte, etat, ton) = (c.id, phrase_commande(&c), libelle_etat_commande(&c.etat), ton_commande(&c.etat));
                view! {
                    <li class="voy-ligne">
                        <span>{texte}</span>
                        <Badge libelle=etat ton=ton/>
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| choisie.set(Some(id)))>"Ouvrir"</Bouton>
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

#[component]
fn NouvelleCommande(
    validees: LocalResource<Result<Vec<DemandeDto>, ent_web_api::ApiError>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let cochees = RwSignal::new(Vec::<Uuid>::new());
    let erreur = RwSignal::new(None::<String>);
    let fournisseur = RwSignal::new(String::new());
    let fournisseurs = LocalResource::new(|| async {
        session::client().cg_fournisseurs(Some("actif"), None).await
    });
    view! {
        <section aria-labelledby="ac-cmd-nouvelle">
            <h2 id="ac-cmd-nouvelle" class="vs-section-titre">"Passer commande"</h2>
            <p class="texte-attenue">"Cochez une ou plusieurs demandes validées du même fournisseur. L'engagement budgétaire naît avec la commande."</p>
            {move || match validees.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des demandes validées…"/> }.into_any(),
                Some(Err(ent_web_api::ApiError::Interdit(_))) => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| validees.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune demande validée à commander."</p> }.into_any(),
                Some(Ok(l)) => {
                    cochees.set(Vec::new());
                    view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|d| {
                            let (id, texte) = (d.id, phrase_demande(&d));
                            let coche = RwSignal::new(false);
                            Effect::new(move |_| {
                                let c = coche.get();
                                cochees.update(|v| {
                                    v.retain(|x| *x != id);
                                    if c { v.push(id); }
                                });
                            });
                            view! { <li class="voy-ligne"><Case id=format!("ac-cmd-{id}") libelle=texte coche=coche/></li> }
                        }).collect_view()}
                    </ul>
                }.into_any() }
            }}
            {move || {
                let mut options = vec![(String::new(), "— celui de la demande —".to_string())];
                if let Some(Ok(f)) = fournisseurs.get() {
                    options.extend(f.into_iter().map(|f| (f.id.to_string(), f.raison_sociale)));
                }
                view! { <Selection id="ac-cmd-fournisseur" libelle="Fournisseur" valeur=fournisseur options=options
                    aide="À choisir quand aucune demande ne désigne de fournisseur."/> }
            }}
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let ids = cochees.get_untracked();
                if ids.is_empty() {
                    erreur.set(Some("Cochez au moins une demande validée.".into()));
                    return;
                }
                erreur.set(None);
                let fournisseur_id = Uuid::parse_str(fournisseur.get_untracked().trim()).ok();
                ecriture.lancer(async move {
                    let c = session::client()
                        .cg_creer_commande(&CreerCommandeBody { demande_ids: ids, fournisseur_id, ..Default::default() })
                        .await?;
                    Ok(format!("Commande {} créée.", c.commande.numero))
                })
            })>"Créer la commande"</Bouton>
        </section>
    }
}

/// Une ligne de réception en cours de saisie.
#[derive(Clone)]
struct SaisieChamps {
    ligne: Uuid,
    designation: String,
    conforme: RwSignal<String>,
    ecart: RwSignal<String>,
    nature: RwSignal<String>,
}

#[component]
fn DetailCommande(detail: CommandeDetailDto, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let c = detail.commande.clone();
    let id = c.id;
    let ouverte = matches!(c.etat.as_str(), "emise" | "partielle");
    let envoyee = c.envoyee_le.is_some();
    let emise = c.etat == "emise";
    let soldable = !matches!(c.etat.as_str(), "close" | "annulee");
    let receptionnable = ouverte;
    let saisies: Vec<SaisieChamps> = detail
        .lignes
        .iter()
        .map(|l| SaisieChamps {
            ligne: l.id,
            designation: l.designation.clone(),
            conforme: RwSignal::new(String::new()),
            ecart: RwSignal::new(String::new()),
            nature: RwSignal::new(String::new()),
        })
        .collect();
    let date = RwSignal::new(
        crate::noyau::temps::aujourdhui()
            .format("%Y-%m-%d")
            .to_string(),
    );
    let bl = RwSignal::new(String::new());
    let commentaire = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let saisies_envoi = saisies.clone();
    let nature_options = vec![
        (String::new(), "—".to_string()),
        (
            "manquant".to_string(),
            libelle_ecart("manquant").to_string(),
        ),
        ("abime".to_string(), libelle_ecart("abime").to_string()),
        (
            "non_conforme".to_string(),
            libelle_ecart("non_conforme").to_string(),
        ),
    ];
    view! {
        <section aria-labelledby="ac-cmd-detail">
            <h2 id="ac-cmd-detail" class="vs-section-titre">{format!("Commande {}", c.numero)}</h2>
            <p>{phrase_commande(&c)}</p>
            {(!detail.demandes.is_empty()).then(|| view! { <p class="texte-attenue">{format!("Demandes réunies : {}.", detail.demandes.join(", "))}</p> })}
            <ul class="voy-liste voy-liste--simple">
                {detail.lignes.iter().map(|l| view! { <li class="voy-ligne">{phrase_ligne_commande(l)}</li> }).collect_view()}
            </ul>
            <h3>"Engagements"</h3>
            <ul class="voy-liste voy-liste--simple">
                {detail.engagements.iter().map(|e| view! {
                    <li class="voy-ligne">{format!("Compte {} : engagé {} (initial {}){}", e.compte_numero, euros(e.montant_courant_centimes),
                        euros(e.montant_initial_centimes), if e.libere_le.is_some() { ", libéré" } else { "" })}</li>
                }).collect_view()}
            </ul>
            <h3>"Réceptions"</h3>
            {(!detail.receptions.is_empty()).then(|| view! { <ServiceFait commande=id ecriture=ecriture/> })}
            {if detail.receptions.is_empty() {
                view! { <p class="texte-attenue">"Rien n'a encore été reçu."</p> }.into_any()
            } else {
                view! {
                    <ul class="voy-liste voy-liste--simple">
                        {detail.receptions.iter().map(|r| view! {
                            <li class="voy-ligne">{format!("{} du {}{}", r.numero, r.date_reception.format("%d/%m/%Y"),
                                r.bon_livraison_reference.as_deref().map(|b| format!(", bon de livraison {b}")).unwrap_or_default())}</li>
                        }).collect_view()}
                    </ul>
                }.into_any()
            }}
            {move || (moteur.get().a("achats.commander") && soldable).then(|| view! {
                <div class="voy-ligne">
                    {(!envoyee && emise).then(|| view! {
                        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().cg_envoyer_commande(id).await?;
                                Ok("Commande envoyée au fournisseur.".to_string())
                            })
                        })>"Envoyer au fournisseur"</Bouton>
                    })}
                    {emise.then(|| view! {
                    <ActionMotif id="ac-cmd-annuler" libelle_bouton="Annuler la commande" libelle_motif="Motif de l'annulation (l'engagement est libéré)" ecriture=ecriture
                        action=Callback::new(move |m: String| {
                            ecriture.lancer(async move {
                                session::client().cg_cloturer_commande(id, "annuler", &m).await?;
                                Ok("Commande annulée, engagement libéré.".to_string())
                            })
                        })/>
                    })}
                    <ActionMotif id="ac-cmd-solder" libelle_bouton="Solder le reliquat" libelle_motif="Motif (le reste ne sera pas livré)" ecriture=ecriture
                        action=Callback::new(move |m: String| {
                            ecriture.lancer(async move {
                                session::client().cg_cloturer_commande(id, "solder", &m).await?;
                                Ok("Commande soldée.".to_string())
                            })
                        })/>
                </div>
            })}
            {move || (moteur.get().a("achats.receptionner") && receptionnable).then(|| {
                let saisies = saisies.clone();
                let saisies_envoi = saisies_envoi.clone();
                let nature_options = nature_options.clone();
                view! {
                    <details>
                        <summary>"Enregistrer une réception"</summary>
                        <ChampTexte id="ac-rec-date" libelle="Date de réception" valeur=date genre="date"/>
                        <ChampTexte id="ac-rec-bl" libelle="Référence du bon de livraison" valeur=bl/>
                        {saisies.into_iter().map(|SaisieChamps { ligne: lid, designation: nom, conforme, ecart, nature }| view! {
                            <fieldset class="ui-champ">
                                <legend class="ui-champ__libelle">{nom}</legend>
                                <ChampTexte id=format!("ac-rec-c-{lid}") libelle="Quantité conforme reçue" valeur=conforme inputmode="numeric"/>
                                <ChampTexte id=format!("ac-rec-e-{lid}") libelle="Quantité en écart" valeur=ecart inputmode="numeric"/>
                                <Selection id=format!("ac-rec-n-{lid}") libelle="Nature de l'écart" valeur=nature options=nature_options.clone()/>
                            </fieldset>
                        }).collect_view()}
                        <ChampTexte id="ac-rec-com" libelle="Commentaire" valeur=commentaire/>
                        {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
                        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            let s: Vec<SaisieReception> = saisies_envoi.iter().map(|x| SaisieReception {
                                ligne: x.ligne, conforme: x.conforme.get_untracked(), ecart: x.ecart.get_untracked(), nature: x.nature.get_untracked(),
                            }).collect();
                            match composer_reception(&date.get_untracked(), &bl.get_untracked(), &commentaire.get_untracked(), &s) {
                                Err(m) => erreur.set(Some(m)),
                                Ok(b) => {
                                    erreur.set(None);
                                    ecriture.lancer(async move {
                                        let r = session::client().cg_enregistrer_reception(id, &b).await?;
                                        Ok(phrase_resultat_reception(&r))
                                    })
                                }
                            }
                        })>"Enregistrer la réception"</Bouton>
                    </details>
                }
            })}
        </section>
    }
}
