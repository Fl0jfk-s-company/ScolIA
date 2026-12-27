//! Demandes de changement des familles (socle 4, lot A7). La famille dépose (adresse, contact d'urgence, personne
//! autorisée, responsables, situation, assurance) ; le secrétariat lit la file et **décide** : rien ne s'applique
//! sans lui. Le serveur décide de tout (droits, cloisonnement entre responsables).

use ent_types::dossier_suivi::{
    ChampsDemandeDto, DecisionDemandeBody, DemandeFamilleBody, DemandeFamilleDto,
};
use ent_web_ui::{
    Alerte, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette, Taille,
    Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

fn libelle_cible(c: &str) -> &'static str {
    match c {
        "adresse" => "Mon adresse",
        "contact_urgence" => "Ajouter un contact d'urgence",
        "remise" => "Autoriser une personne à venir chercher l'enfant",
        "responsable" => "Signaler un changement de responsable",
        "situation" => "Signaler un changement de situation",
        "assurance" => "Déclarer l'assurance scolaire",
        _ => "Demande",
    }
}

fn libelle_statut(s: &str) -> &'static str {
    match s {
        "en_attente" => "En attente",
        "acceptee" => "Acceptée",
        "refusee" => "Refusée",
        "retiree" => "Retirée",
        _ => "",
    }
}

/// Contenu d'une demande en une ligne.
fn resume(c: &ChampsDemandeDto) -> String {
    let mut p: Vec<String> = [
        &c.adresse,
        &c.prenom,
        &c.nom,
        &c.telephone,
        &c.relation,
        &c.texte,
        &c.assureur,
        &c.numero_contrat,
    ]
    .into_iter()
    .flatten()
    .cloned()
    .collect();
    if let (Some(du), Some(au)) = (c.du, c.au) {
        p.push(format!(
            "du {} au {}",
            du.format("%d/%m/%Y"),
            au.format("%d/%m/%Y")
        ));
    }
    for g in &c.garanties {
        p.push(match g.as_str() {
            "responsabilite_civile" => "responsabilité civile".to_string(),
            _ => "individuelle accident".to_string(),
        });
    }
    p.join(" · ")
}

/// Saisie de la famille, gardée par la page.
#[derive(Clone, Copy)]
struct Saisie {
    enfant: RwSignal<String>,
    cible: RwSignal<String>,
    adresse: RwSignal<String>,
    prenom: RwSignal<String>,
    nom: RwSignal<String>,
    telephone: RwSignal<String>,
    relation: RwSignal<String>,
    texte: RwSignal<String>,
    assureur: RwSignal<String>,
    contrat: RwSignal<String>,
    du: RwSignal<String>,
    au: RwSignal<String>,
    civile: RwSignal<bool>,
    accident: RwSignal<bool>,
}

impl Saisie {
    fn nouvelle() -> Self {
        let v = || RwSignal::new(String::new());
        Self {
            enfant: v(),
            cible: RwSignal::new("adresse".to_string()),
            adresse: v(),
            prenom: v(),
            nom: v(),
            telephone: v(),
            relation: v(),
            texte: v(),
            assureur: v(),
            contrat: v(),
            du: v(),
            au: v(),
            civile: RwSignal::new(true),
            accident: RwSignal::new(false),
        }
    }

    fn corps(&self) -> Result<DemandeFamilleBody, &'static str> {
        let lire = |s: RwSignal<String>| {
            Some(s.get_untracked().trim().to_string()).filter(|v| !v.is_empty())
        };
        let eleve_id: uuid::Uuid = self
            .enfant
            .get_untracked()
            .parse()
            .map_err(|_| "Choisissez l'enfant.")?;
        let mut garanties = Vec::new();
        if self.civile.get_untracked() {
            garanties.push("responsabilite_civile".to_string());
        }
        if self.accident.get_untracked() {
            garanties.push("individuelle_accident".to_string());
        }
        let cible = self.cible.get_untracked();
        Ok(DemandeFamilleBody {
            eleve_id,
            champs: ChampsDemandeDto {
                adresse: lire(self.adresse),
                prenom: lire(self.prenom),
                nom: lire(self.nom),
                telephone: lire(self.telephone),
                relation: lire(self.relation),
                texte: lire(self.texte),
                assureur: lire(self.assureur),
                numero_contrat: lire(self.contrat),
                du: self.du.get_untracked().parse().ok(),
                au: self.au.get_untracked().parse().ok(),
                garanties: if cible == "assurance" {
                    garanties
                } else {
                    Vec::new()
                },
            },
            cible,
        })
    }
}

#[component]
pub fn PageMesChangements() -> impl IntoView {
    let saisie = Saisie::nouvelle();
    let enfants = LocalResource::new(|| async { session::client().enfants_famille().await });
    let demandes = LocalResource::new(|| async { session::client().mes_demandes_famille().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| demandes.refetch()));
    view! {
        <Title text="Signaler un changement"/>
        <EnTetePage
            titre="Signaler un changement".to_string()
            sous_titre="Votre demande est vérifiée par le secrétariat avant d'être enregistrée.".to_string()
        />
        <p><a href="/web/famille/procurations">"Demander une procuration temporaire"</a></p>
        <RetourEcriture ecriture=ecriture/>
        {move || match enfants.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| enfants.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucun enfant rattaché à votre compte"/>
            }.into_any(),
            Some(Ok(l)) => {
                let options: Vec<(String, String)> =
                    l.iter().map(|e| (e.id.to_string(), format!("{} {}", e.prenom, e.nom))).collect();
                if saisie.enfant.get_untracked().is_empty() {
                    saisie.enfant.set(options[0].0.clone());
                }
                view! { <Formulaire saisie=saisie enfants=options ecriture=ecriture/> }.into_any()
            }
        }}
        <h2>"Mes demandes"</h2>
        {move || match demandes.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement de vos demandes…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| demandes.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune demande"/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="ui-liste">
                    {l.into_iter().map(|d| view! { <MaDemande demande=d ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn Formulaire(saisie: Saisie, enfants: Vec<(String, String)>, ecriture: Ecriture) -> impl IntoView {
    let erreur = RwSignal::new(None::<&'static str>);
    let cibles: Vec<(String, String)> = [
        "adresse",
        "contact_urgence",
        "remise",
        "responsable",
        "situation",
        "assurance",
    ]
    .iter()
    .map(|c| (c.to_string(), libelle_cible(c).to_string()))
    .collect();
    let envoyer = Callback::new(move |_| match saisie.corps() {
        Err(m) => erreur.set(Some(m)),
        Ok(corps) => {
            erreur.set(None);
            ecriture.lancer(async move {
                session::client()
                    .deposer_demande_famille(&corps)
                    .await
                    .map(|()| "Demande envoyée au secrétariat.".to_string())
            });
        }
    });
    let est = move |c: &str| saisie.cible.get() == c;
    view! {
        <section class="ui-carte" aria-label="Nouvelle demande">
            <Selection id="demande-enfant" libelle="Enfant" valeur=saisie.enfant options=enfants/>
            <Selection id="demande-cible" libelle="Que voulez-vous signaler ?" valeur=saisie.cible options=cibles/>
            <Show when=move || est("adresse")>
                <ZoneTexte id="demande-adresse".to_string() libelle="Ma nouvelle adresse".to_string() valeur=saisie.adresse
                    aide="Elle ne concerne que vous ; l'autre responsable ne la voit pas."/>
            </Show>
            <Show when=move || est("contact_urgence") || est("remise")>
                <ChampTexte id="demande-prenom" libelle="Prénom" valeur=saisie.prenom/>
                <ChampTexte id="demande-nom" libelle="Nom" valeur=saisie.nom requis=true/>
                <ChampTexte id="demande-tel" libelle="Téléphone" genre="tel" valeur=saisie.telephone requis=true/>
                <ChampTexte id="demande-relation" libelle="Lien avec l'enfant" valeur=saisie.relation requis=true
                    aide="Par exemple grand-mère, voisin, nourrice."/>
            </Show>
            <Show when=move || est("responsable") || est("situation")>
                <ZoneTexte id="demande-texte".to_string() libelle="Qu'est-ce qui change ?".to_string() valeur=saisie.texte
                    aide="Le secrétariat vous demandera les pièces utiles. N'écrivez aucune donnée de santé."/>
            </Show>
            <Show when=move || est("assurance")>
                <ChampTexte id="demande-assureur" libelle="Assureur" valeur=saisie.assureur requis=true/>
                <ChampTexte id="demande-contrat" libelle="Numéro de contrat" valeur=saisie.contrat/>
                <ChampTexte id="demande-du" libelle="Valable du" genre="date" valeur=saisie.du requis=true/>
                <ChampTexte id="demande-au" libelle="au" genre="date" valeur=saisie.au requis=true/>
                <Case id="demande-civile" libelle="Responsabilité civile" coche=saisie.civile/>
                <Case id="demande-accident" libelle="Individuelle accident" coche=saisie.accident/>
            </Show>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton variante=Variante::Primaire
                desactive=Signal::derive(move || ecriture.en_cours.get())
                on_click=envoyer>
                "Envoyer la demande"
            </Bouton>
        </section>
    }
}

#[component]
fn MaDemande(demande: DemandeFamilleDto, ecriture: Ecriture) -> impl IntoView {
    let id = demande.id;
    let titre = format!("{} — {}", libelle_cible(&demande.cible), demande.eleve_nom);
    let motif = demande
        .decision_motif
        .map(|m| format!(" · {m}"))
        .unwrap_or_default();
    let detail = format!(
        "{} · {}{} · {}",
        demande.cree_le.format("%d/%m/%Y"),
        libelle_statut(&demande.statut),
        motif,
        resume(&demande.champs)
    );
    let en_attente = demande.statut == "en_attente";
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__titre">{titre}</span>
                <span class="ui-liste__detail">{detail}</span>
            </div>
            {en_attente.then(|| view! {
                <Bouton variante=Variante::Secondaire taille=Taille::Compacte
                    desactive=Signal::derive(move || ecriture.en_cours.get())
                    on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().retirer_demande_famille(id).await.map(|()| "Demande retirée.".to_string())
                        });
                    })>
                    "Retirer"
                </Bouton>
            })}
        </li>
    }
}

#[component]
pub fn PageFileDemandes() -> impl IntoView {
    let file = LocalResource::new(|| async { session::client().file_demandes_famille().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| file.refetch()));
    view! {
        <Title text="Demandes des familles"/>
        <EnTetePage
            titre="Demandes des familles".to_string()
            sous_titre="Rien n'est enregistré sans votre décision.".to_string()
        />
        <p><a href="/web/procurations">"Procurations temporaires"</a>" · "<a href="/web/cartes-retrait">"Cartes de retrait"</a></p>
        <RetourEcriture ecriture=ecriture/>
        {move || match file.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des demandes…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| file.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune demande en attente"/> }.into_any(),
            Some(Ok(l)) => view! {
                <div>{l.into_iter().map(|d| view! { <ADecider demande=d ecriture=ecriture/> }).collect_view()}</div>
            }.into_any(),
        }}
    }
}

#[component]
fn ADecider(demande: DemandeFamilleDto, ecriture: Ecriture) -> impl IntoView {
    let id = demande.id;
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<&'static str>);
    let titre = format!("{} — {}", libelle_cible(&demande.cible), demande.eleve_nom);
    let qui = format!(
        "Demandé par {} le {}",
        demande.demandeur.clone().unwrap_or_default(),
        demande.cree_le.format("%d/%m/%Y")
    );
    let manuel = matches!(demande.cible.as_str(), "responsable" | "situation");
    let decider = move |accepter: bool| {
        let texte = motif.get_untracked().trim().to_string();
        if !accepter && texte.is_empty() {
            erreur.set(Some("Expliquez le refus à la famille."));
            return;
        }
        erreur.set(None);
        ecriture.lancer(async move {
            let corps = DecisionDemandeBody {
                accepter,
                motif: Some(texte).filter(|t| !t.is_empty()),
            };
            session::client()
                .decider_demande_famille(id, &corps)
                .await
                .map(|()| {
                    if accepter {
                        "Demande acceptée."
                    } else {
                        "Demande refusée."
                    }
                    .to_string()
                })
        });
    };
    view! {
        <section class="ui-carte" aria-label=titre.clone()>
            <h2>{titre.clone()}</h2>
            <p>{qui}</p>
            <p>{resume(&demande.champs)}</p>
            {demande.alertes.into_iter().map(|a| view! { <Alerte niveau=Niveau::Avertissement titre=a/> }).collect_view()}
            {manuel.then(|| view! {
                <p class="ui-aide">"Accepter ne modifie pas le dossier : faites d'abord le changement sur la fiche de l'élève."</p>
            })}
            <ChampTexte id=format!("motif-{id}") libelle="Motif (obligatoire pour un refus)" valeur=motif/>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton variante=Variante::Primaire taille=Taille::Compacte
                desactive=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| decider(true))>
                "Accepter"
            </Bouton>
            <Bouton variante=Variante::Secondaire taille=Taille::Compacte
                desactive=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| decider(false))>
                "Refuser"
            </Bouton>
        </section>
    }
}
