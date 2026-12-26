//! Détail d'une campagne : information des familles, personnes désignées, séances par classe, oppositions,
//! enveloppes papier et entretiens. Les gestes proposés suivent les drapeaux du serveur ; il revérifie tout.

use ent_types::prevention::{
    CampagneDetailDto, DesigneDto, DesignerBody, EntretienDto, EntretienFaitBody, EnveloppeDto,
    EtatSeanceBody, NouvelEntretienBody, NouvelleEnveloppeBody, NouvelleSeanceBody, OppositionBody,
    SeanceDto,
};
use ent_web_api::FiltreListeEleves;
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use super::modele::{
    annee_scolaire, date_fr, date_requise, libelle, libelle_etat, nombre, options, ETATS_SEANCE,
    NATURES, QUALITES, SUITES,
};
use crate::modules::internat::confirme::BoutonConfirme;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

#[component]
pub fn PageCampagne() -> impl IntoView {
    let params = use_params_map();
    let id = move || {
        params
            .read()
            .get("id")
            .and_then(|v| Uuid::parse_str(&v).ok())
    };
    view! {
        <Title text="Campagne de prévention"/>
        {move || match id() {
            None => view! { <Alerte niveau=Niveau::Erreur titre="Campagne introuvable".to_string()>"Cette adresse n'est pas celle d'une campagne."</Alerte> }.into_any(),
            Some(id) => view! { <Contenu id=id/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu(id: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let lue = LocalResource::new(move || {
        version.get();
        async move { session::client().prevention_campagne(id).await }
    });
    view! {
        {move || match lue.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lue.refetch())/> }.into_any(),
            Some(Ok(d)) => view! { <Detail d=d version=version/> }.into_any(),
        }}
    }
}

#[component]
fn Detail(d: CampagneDetailDto, version: RwSignal<u32>) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let c = d.campagne.clone();
    let id = c.id;
    let ouverte = !c.close;
    let informer = Callback::new(move |_| {
        ecriture.lancer(async move {
            let n = session::client().prevention_informer_familles(id).await?;
            Ok(format!("{n} responsable(s) prévenu(s) dans l'application. Remettez l'information sur papier à ceux qui n'ont pas de compte."))
        });
    });
    let clore = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client().prevention_clore(id).await?;
            Ok("Campagne close.".to_string())
        });
    });
    let titre = format!(
        "{} {}",
        libelle(&NATURES, &c.nature),
        annee_scolaire(c.annee)
    );
    let sous_titre = format!(
        "Passation du {} au {}{}",
        date_fr(c.passation_debut),
        date_fr(c.passation_fin),
        c.familles_informees_le
            .map(|j| format!(". Familles informées le {}", date_fr(j)))
            .unwrap_or_default()
    );
    view! {
        <EnTetePage surtitre="Prévention".to_string() titre=titre sous_titre=sous_titre/>
        {(d.peut_gerer && ouverte).then(|| view! {
            <section class="pile carte" aria-label="Actions de la campagne">
                <BoutonConfirme id="pv-informer" libelle="Informer les familles" titre="Informer les familles"
                    message="Chaque responsable recevra l'annonce du questionnaire et la façon de s'y opposer."
                    on_confirmer=informer/>
                <BoutonConfirme id="pv-clore" libelle="Clore la campagne" titre="Clore la campagne"
                    message="Plus aucune séance ni opposition ne pourra être saisie." danger=true on_confirmer=clore/>
                <RetourEcriture ecriture=ecriture/>
            </section>
        })}
        {d.peut_gerer.then(|| view! { <Designations id=id liste=d.designes.clone() ouverte=ouverte version=version/> })}
        <Seances id=id liste=d.seances.clone() designes=d.designes.clone() ouverte=ouverte version=version/>
        <Enveloppes liste=d.enveloppes.clone() seances=d.seances.clone() peut_detruire=d.peut_gerer version=version/>
        <Oppositions id=id liste=d.oppositions.clone() peut_retirer=d.peut_gerer voit_liste=d.voit_entretiens ouverte=ouverte version=version/>
        {d.voit_entretiens.then(|| view! { <Entretiens id=id liste=d.entretiens.clone() version=version/> })}
    }
}

/// Choix d'une personne du personnel ayant un compte (désignation).
#[component]
fn ChoixAgent(valeur: RwSignal<String>) -> impl IntoView {
    let agents =
        LocalResource::new(|| async { session::client().annuaire_personnel("", "actif").await });
    view! {
        {move || match agents.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement de l'annuaire…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| agents.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let mut o = vec![(String::new(), "Choisissez une personne".to_string())];
                o.extend(l.into_iter().filter_map(|a| a.user_id.map(|u| (u.to_string(), a.nom_affiche))));
                view! { <Selection id="pv-agent" libelle="Personne" valeur=valeur options=o/> }.into_any()
            }
        }}
    }
}

#[component]
fn Designations(
    id: Uuid,
    liste: Vec<DesigneDto>,
    ouverte: bool,
    version: RwSignal<u32>,
) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let agent = RwSignal::new(String::new());
    let qualite = RwSignal::new("enseignant".to_string());
    let designer = move || {
        let Ok(user_id) = Uuid::parse_str(&agent.get_untracked()) else {
            return ecriture.erreur.set(Some("Choisissez une personne.".into()));
        };
        let b = DesignerBody {
            user_id,
            qualite: qualite.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().prevention_designer(id, &b).await?;
            Ok("Personne désignée.".to_string())
        });
    };
    view! {
        <section class="pile carte" aria-labelledby="pv-designes">
            <h2 id="pv-designes" class="vs-section-titre">"Personnes désignées"</h2>
            <p class="texte-attenue">"Le questionnaire se passe en binôme : un enseignant et une personne formée au recueil de la parole."</p>
            <ul>
                {liste.into_iter().map(|p| {
                    let designation = p.id;
                    let retirer = Callback::new(move |_| ecriture.lancer(async move {
                        session::client().prevention_retirer_designe(designation).await?;
                        Ok("Désignation retirée.".to_string())
                    }));
                    view! {
                        <li>
                            {format!("{} : {} ", p.nom, libelle(&QUALITES, &p.qualite))}
                            <Bouton variante=Variante::Discret on_click=retirer
                                libelle_accessible=format!("Retirer {}", p.nom)>"Retirer"</Bouton>
                        </li>
                    }
                }).collect_view()}
            </ul>
            {ouverte.then(|| view! {
                <form class="pile" on:submit=move |ev| { ev.prevent_default(); designer(); }>
                    <ChoixAgent valeur=agent/>
                    <Selection id="pv-qualite" libelle="Rôle dans la campagne" valeur=qualite options=options(&QUALITES)/>
                    <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Désigner"</Bouton>
                </form>
            })}
            <RetourEcriture ecriture=ecriture/>
        </section>
    }
}

fn designes_en(designes: &[DesigneDto], qualite: &str) -> Vec<(String, String)> {
    let mut o = vec![(String::new(), "À préciser".to_string())];
    o.extend(
        designes
            .iter()
            .filter(|d| d.qualite == qualite)
            .map(|d| (d.user_id.to_string(), d.nom.clone())),
    );
    o
}

#[component]
fn Seances(
    id: Uuid,
    liste: Vec<SeanceDto>,
    designes: Vec<DesigneDto>,
    ouverte: bool,
    version: RwSignal<u32>,
) -> impl IntoView {
    view! {
        <section class="pile carte" aria-labelledby="pv-seances">
            <h2 id="pv-seances" class="vs-section-titre">"Séances par classe"</h2>
            {liste.is_empty().then(|| view! { <EtatVide titre="Aucune séance" message="Aucune séance n'est prévue."/> })}
            {liste.into_iter().map(|s| view! { <CarteSeance s=s ouverte=ouverte version=version/> }).collect_view()}
            {ouverte.then(|| view! { <NouvelleSeance id=id designes=designes version=version/> })}
        </section>
    }
}

#[component]
fn NouvelleSeance(id: Uuid, designes: Vec<DesigneDto>, version: RwSignal<u32>) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let classes = LocalResource::new(|| async { session::client().classes(aujourdhui()).await });
    let classe = RwSignal::new(String::new());
    let date = RwSignal::new(String::new());
    let enseignant = RwSignal::new(String::new());
    let formee = RwSignal::new(String::new());
    let prevoir = move || {
        let Ok(classe_id) = Uuid::parse_str(&classe.get_untracked()) else {
            return ecriture.erreur.set(Some("Choisissez une classe.".into()));
        };
        let prevue_le = match date_requise(&date.get_untracked(), "la date de la séance") {
            Ok(d) => d,
            Err(e) => return ecriture.erreur.set(Some(e)),
        };
        let b = NouvelleSeanceBody {
            classe_id,
            prevue_le,
            enseignant_user_id: Uuid::parse_str(&enseignant.get_untracked()).ok(),
            formee_user_id: Uuid::parse_str(&formee.get_untracked()).ok(),
        };
        ecriture.lancer(async move {
            session::client().prevention_prevoir_seance(id, &b).await?;
            Ok("Séance prévue.".to_string())
        });
    };
    let enseignants = designes_en(&designes, "enseignant");
    let formees = designes_en(&designes, "formee");
    view! {
        <form class="pile" on:submit=move |ev| { ev.prevent_default(); prevoir(); }>
            <h3>"Prévoir une séance"</h3>
            {move || match classes.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des classes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| classes.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let mut o = vec![(String::new(), "Choisissez une classe".to_string())];
                    o.extend(l.into_iter().map(|c| (c.id.to_string(), c.libelle)));
                    view! { <Selection id="pv-classe" libelle="Classe" valeur=classe options=o/> }.into_any()
                }
            }}
            <ChampTexte id="pv-date-seance" libelle="Date (JJ/MM/AAAA)" valeur=date/>
            <Selection id="pv-enseignant" libelle="Enseignant" valeur=enseignant options=enseignants/>
            <Selection id="pv-formee" libelle="Personne formée" valeur=formee options=formees/>
            <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Prévoir"</Bouton>
            <RetourEcriture ecriture=ecriture/>
        </form>
    }
}

#[component]
fn CarteSeance(s: SeanceDto, ouverte: bool, version: RwSignal<u32>) -> impl IntoView {
    let id = s.id;
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let etat = RwSignal::new("faite".to_string());
    let recueillis = RwSignal::new(String::new());
    let nominatifs = RwSignal::new(String::new());
    let preoccupants = RwSignal::new(String::new());
    let noter = move || {
        let e = etat.get_untracked();
        let mut b = EtatSeanceBody {
            etat: e.clone(),
            recueillis: None,
            nominatifs: None,
            preoccupants: None,
        };
        if e == "faite" {
            let lus = (
                nombre(
                    &recueillis.get_untracked(),
                    "le nombre de réponses recueillies",
                ),
                nombre(
                    &nominatifs.get_untracked(),
                    "le nombre de réponses nominatives",
                ),
                nombre(
                    &preoccupants.get_untracked(),
                    "le nombre de réponses préoccupantes",
                ),
            );
            match lus {
                (Ok(r), Ok(n), Ok(p)) => {
                    b.recueillis = Some(r);
                    b.nominatifs = Some(n);
                    b.preoccupants = Some(p);
                }
                (Err(m), _, _) | (_, Err(m), _) | (_, _, Err(m)) => {
                    return ecriture.erreur.set(Some(m))
                }
            }
        }
        ecriture.lancer(async move {
            session::client().prevention_etat_seance(id, &b).await?;
            Ok("Séance mise à jour.".to_string())
        });
    };
    let titre = format!("{} le {}", s.classe, date_fr(s.prevue_le));
    let binome = format!(
        "Enseignant : {}. Personne formée : {}.",
        s.enseignant.clone().unwrap_or_else(|| "à préciser".into()),
        s.formee.clone().unwrap_or_else(|| "à préciser".into())
    );
    let a_noter = ouverte && (s.etat == "prevue" || s.etat == "reportee");
    view! {
        <article class="pile" aria-label=titre.clone()>
            <h3>{titre.clone()}" "<Badge libelle=libelle_etat(&s.etat) ton=if s.etat == "faite" { TonEtat::Ok } else { TonEtat::Neutre }/></h3>
            <p>{binome}</p>
            {(a_noter && !s.familles_informees).then(|| view! {
                <Alerte niveau=Niveau::Avertissement titre="Familles de cette classe à informer".to_string()>"La séance ne pourra être notée faite qu'après l'information des familles."</Alerte>
            })}
            {(!s.opposes.is_empty()).then(|| view! {
                <Alerte niveau=Niveau::Avertissement titre="Ne pas proposer le questionnaire à".to_string()>{s.opposes.join(", ")}</Alerte>
            })}
            {s.recueillis.map(|r| view! {
                <p>{format!("Recueillis : {r}. Nominatifs : {}. Préoccupants : {}.", s.nominatifs.unwrap_or(0), s.preoccupants.unwrap_or(0))}</p>
            })}
            {a_noter.then(|| view! {
                <form class="pile" on:submit=move |ev| { ev.prevent_default(); noter(); }>
                    <Selection id=format!("pv-etat-{id}") libelle="Ce qui s'est passé" valeur=etat options=options(&ETATS_SEANCE)/>
                    {move || (etat.get() == "faite").then(|| view! {
                        <ChampTexte id=format!("pv-rec-{id}") libelle="Réponses recueillies" valeur=recueillis inputmode="numeric"/>
                        <ChampTexte id=format!("pv-nom-{id}") libelle="Dont nominatives" valeur=nominatifs inputmode="numeric"/>
                        <ChampTexte id=format!("pv-pre-{id}") libelle="Dont préoccupantes" valeur=preoccupants inputmode="numeric"/>
                    })}
                    <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Noter"</Bouton>
                </form>
            })}
            {(s.etat == "faite").then(|| view! { <Sceller seance=id version=version/> })}
            <RetourEcriture ecriture=ecriture/>
        </article>
    }
}

#[component]
fn Sceller(seance: Uuid, version: RwSignal<u32>) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let violence = RwSignal::new(false);
    let combien = RwSignal::new(String::new());
    let lieu = RwSignal::new(String::new());
    let date = RwSignal::new(String::new());
    let sceller = move || {
        let n = match nombre(&combien.get_untracked(), "le nombre de feuilles") {
            Ok(n) => n,
            Err(e) => return ecriture.erreur.set(Some(e)),
        };
        let scellee_le = match date_requise(&date.get_untracked(), "la date de mise sous pli") {
            Ok(d) => d,
            Err(e) => return ecriture.erreur.set(Some(e)),
        };
        let b = NouvelleEnveloppeBody {
            seance_id: seance,
            nature: if violence.get_untracked() {
                "violence"
            } else {
                "courante"
            }
            .to_string(),
            nombre: n,
            lieu: lieu.get_untracked(),
            scellee_le,
        };
        ecriture.lancer(async move {
            session::client().prevention_sceller(&b).await?;
            Ok("Enveloppe enregistrée.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Enregistrer une enveloppe scellée"</summary>
            <form class="pile" on:submit=move |ev| { ev.prevent_default(); sceller(); }>
                <Case id=format!("pv-env-viol-{seance}") libelle="Feuilles nominatives révélant une situation" coche=violence/>
                <ChampTexte id=format!("pv-env-n-{seance}") libelle="Nombre de feuilles" valeur=combien inputmode="numeric"/>
                <ChampTexte id=format!("pv-env-lieu-{seance}") libelle="Meuble ou local fermé à clé" valeur=lieu/>
                <ChampTexte id=format!("pv-env-date-{seance}") libelle="Scellée le (JJ/MM/AAAA)" valeur=date/>
                <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton>
            </form>
            <RetourEcriture ecriture=ecriture/>
        </details>
    }
}

#[component]
fn Enveloppes(
    liste: Vec<EnveloppeDto>,
    seances: Vec<SeanceDto>,
    peut_detruire: bool,
    version: RwSignal<u32>,
) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let _ = seances;
    view! {
        <section class="pile carte" aria-labelledby="pv-enveloppes">
            <h2 id="pv-enveloppes" class="vs-section-titre">"Enveloppes papier"</h2>
            {liste.is_empty().then(|| view! { <EtatVide titre="Aucune enveloppe" message="Aucune enveloppe n'est enregistrée."/> })}
            <ul>
                {liste.into_iter().map(|e| {
                    let id = e.id;
                    let detruire = Callback::new(move |_| ecriture.lancer(async move {
                        session::client().prevention_detruire(id).await?;
                        Ok("Destruction notée.".to_string())
                    }));
                    let echue = e.detruite_le.is_none() && aujourdhui() > e.detruire_apres;
                    view! {
                        <li class="pile">
                            {format!("{} : {} feuille(s), {}. Scellée le {}, à détruire après le {}.",
                                e.classe, e.nombre, e.lieu, date_fr(e.scellee_le), date_fr(e.detruire_apres))}
                            {e.detruite_le.map(|d| view! { <Badge libelle=format!("Détruite le {}", date_fr(d)) ton=TonEtat::Ok/> })}
                            {echue.then(|| view! { <Badge libelle="À détruire".to_string() ton=TonEtat::Mal/> })}
                            {(echue && peut_detruire).then(|| view! {
                                <BoutonConfirme id=format!("pv-detruire-{id}") libelle="Noter la destruction" titre="Destruction de l'enveloppe"
                                    message="Confirmez que les feuilles ont bien été détruites." danger=true on_confirmer=detruire/>
                            })}
                        </li>
                    }
                }).collect_view()}
            </ul>
            <RetourEcriture ecriture=ecriture/>
        </section>
    }
}

/// Recherche d'un élève par son nom ; la sélection est posée dans `valeur`.
#[component]
fn ChoixEleve(#[prop(into)] prefixe: String, valeur: RwSignal<String>) -> impl IntoView {
    let prefixe = StoredValue::new(prefixe);
    let saisie = RwSignal::new(String::new());
    let cherche = RwSignal::new(String::new());
    let resultats = LocalResource::new(move || {
        let q = cherche.get();
        async move {
            if q.trim().is_empty() {
                return Ok(None);
            }
            let f = FiltreListeEleves {
                q,
                classe: String::new(),
                statut: "actif".into(),
                pastille: String::new(),
                limite: 30,
                decalage: 0,
            };
            session::client().eleves_liste(&f).await.map(Some)
        }
    });
    view! {
        <div class="pile">
            <ChampTexte id=format!("{}-q", prefixe.get_value()) libelle="Nom de l'élève" valeur=saisie/>
            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| cherche.set(saisie.get_untracked()))>"Chercher"</Bouton>
            {move || match resultats.get() {
                None => view! { <Squelette lignes=1 libelle="Recherche…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| resultats.refetch())/> }.into_any(),
                Some(Ok(None)) => ().into_any(),
                Some(Ok(Some(l))) if l.eleves.is_empty() => view! { <p class="texte-attenue">"Aucun élève trouvé."</p> }.into_any(),
                Some(Ok(Some(l))) => {
                    let mut o = vec![(String::new(), "Choisissez un élève".to_string())];
                    o.extend(l.eleves.into_iter().map(|e| (
                        e.id.to_string(),
                        format!("{} {} ({})", e.nom, e.prenom, e.classe.unwrap_or_else(|| "sans classe".into())),
                    )));
                    view! { <Selection id=format!("{}-eleve", prefixe.get_value()) libelle="Élève" valeur=valeur options=o/> }.into_any()
                }
            }}
        </div>
    }
}

#[component]
fn Oppositions(
    id: Uuid,
    liste: Vec<ent_types::prevention::OppositionDto>,
    peut_retirer: bool,
    voit_liste: bool,
    ouverte: bool,
    version: RwSignal<u32>,
) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let eleve = RwSignal::new(String::new());
    let noter = move || {
        let Ok(eleve_id) = Uuid::parse_str(&eleve.get_untracked()) else {
            return ecriture.erreur.set(Some("Choisissez un élève.".into()));
        };
        ecriture.lancer(async move {
            session::client()
                .prevention_opposition(id, &OppositionBody { eleve_id })
                .await?;
            Ok("Opposition enregistrée.".to_string())
        });
    };
    view! {
        <section class="pile carte" aria-labelledby="pv-oppositions">
            <h2 id="pv-oppositions" class="vs-section-titre">"Oppositions des responsables"</h2>
            {(!voit_liste).then(|| view! { <p class="texte-attenue">"Les élèves à ne pas solliciter sont indiqués sur chacune de vos séances."</p> })}
            {(voit_liste && liste.is_empty()).then(|| view! { <EtatVide titre="Aucune opposition" message="Aucune opposition n'est enregistrée."/> })}
            <ul>
                {liste.into_iter().map(|o| {
                    let oid = o.id;
                    let retirer = Callback::new(move |_| ecriture.lancer(async move {
                        session::client().prevention_retirer_opposition(oid).await?;
                        Ok("Opposition retirée.".to_string())
                    }));
                    let origine = if o.origine == "en_ligne" { "en ligne" } else { "sur papier" };
                    view! {
                        <li>
                            {format!("{} : reçue {origine} le {} ", o.eleve, date_fr(o.recue_le))}
                            {peut_retirer.then(|| view! {
                                <BoutonConfirme id=format!("pv-opp-{oid}") libelle="Retirer" titre="Retirer l'opposition"
                                    message="À faire seulement si le responsable l'a demandé par écrit." on_confirmer=retirer/>
                            })}
                        </li>
                    }
                }).collect_view()}
            </ul>
            {ouverte.then(|| view! {
                <form class="pile" on:submit=move |ev| { ev.prevent_default(); noter(); }>
                    <h3>"Saisir une opposition reçue sur papier"</h3>
                    <ChoixEleve prefixe="pv-opp" valeur=eleve/>
                    <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer l'opposition"</Bouton>
                </form>
            })}
            <RetourEcriture ecriture=ecriture/>
        </section>
    }
}

#[component]
fn Entretiens(id: Uuid, liste: Vec<EntretienDto>, version: RwSignal<u32>) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let eleve = RwSignal::new(String::new());
    let demande = RwSignal::new(false);
    let ouvrir = move || {
        let Ok(eleve_id) = Uuid::parse_str(&eleve.get_untracked()) else {
            return ecriture.erreur.set(Some("Choisissez un élève.".into()));
        };
        let origine = if demande.get_untracked() {
            "demande_eleve"
        } else {
            "questionnaire"
        };
        let b = NouvelEntretienBody {
            eleve_id,
            origine: origine.to_string(),
        };
        ecriture.lancer(async move {
            session::client()
                .prevention_ouvrir_entretien(id, &b)
                .await?;
            Ok("Entretien à tenir noté.".to_string())
        });
    };
    view! {
        <section class="pile carte" aria-labelledby="pv-entretiens">
            <h2 id="pv-entretiens" class="vs-section-titre">"Entretiens"</h2>
            <p class="texte-attenue">"Notez qui, quand et la suite donnée. Ne recopiez jamais ce que l'élève a dit ou écrit."</p>
            {liste.is_empty().then(|| view! { <EtatVide titre="Aucun entretien" message="Aucun entretien n'est noté."/> })}
            {liste.into_iter().map(|e| view! { <CarteEntretien e=e version=version/> }).collect_view()}
            <form class="pile" on:submit=move |ev| { ev.prevent_default(); ouvrir(); }>
                <h3>"Noter un entretien à tenir"</h3>
                <ChoixEleve prefixe="pv-ent" valeur=eleve/>
                <Case id="pv-ent-demande" libelle="L'élève l'a demandé lui-même" coche=demande/>
                <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Noter"</Bouton>
            </form>
            <RetourEcriture ecriture=ecriture/>
        </section>
    }
}

#[component]
fn CarteEntretien(e: EntretienDto, version: RwSignal<u32>) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let date = RwSignal::new(String::new());
    let suite = RwSignal::new("aucune".to_string());
    let parents = RwSignal::new(false);
    let id = e.id;
    let tenir = move || {
        let fait_le = match date_requise(&date.get_untracked(), "la date de l'entretien") {
            Ok(d) => d,
            Err(m) => return ecriture.erreur.set(Some(m)),
        };
        let b = EntretienFaitBody {
            fait_le,
            suite: suite.get_untracked(),
            parents_informes: parents.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().prevention_entretien_fait(id, &b).await?;
            Ok("Entretien noté.".to_string())
        });
    };
    let origine = if e.origine == "demande_eleve" {
        "à sa demande"
    } else {
        "après le questionnaire"
    };
    view! {
        <article class="pile" aria-label=format!("Entretien avec {}", e.eleve)>
            <h3>{e.eleve.clone()}</h3>
            <p>{format!("Ouvert le {} {origine}.", date_fr(e.ouvert_le))}</p>
            {match e.fait_le {
                Some(d) => {
                    let s = e.suite.clone().map(|s| libelle(&SUITES, &s)).unwrap_or_default();
                    let p = if e.parents_informes == Some(true) { "parents informés" } else { "parents non informés" };
                    view! { <p>{format!("Tenu le {}. Suite : {s} ; {p}.", date_fr(d))}</p> }.into_any()
                }
                None => view! {
                    <form class="pile" on:submit=move |ev| { ev.prevent_default(); tenir(); }>
                        <ChampTexte id=format!("pv-fait-{id}") libelle="Tenu le (JJ/MM/AAAA)" valeur=date/>
                        <Selection id=format!("pv-suite-{id}") libelle="Suite donnée" valeur=suite options=options(&SUITES)/>
                        <Case id=format!("pv-parents-{id}") libelle="Les parents ont été informés" coche=parents/>
                        <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Noter l'entretien"</Bouton>
                    </form>
                    <RetourEcriture ecriture=ecriture/>
                }.into_any(),
            }}
        </article>
    }
}
