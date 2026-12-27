//! Dispositifs collectifs (socle 35, IN8) : `/web/inclusion/dispositifs` : ULIS, UPE2A et SEGPA, leurs élèves,
//! les temps d'inclusion en classe, les bilans de période, le positionnement en français et les échéances d'UPE2A.
//! Le serveur juge qui voit et qui écrit (gestion, coordonnateur).

use ent_web_api::inclusion_dispositifs::{Dispositif, MembreDispositif};
use ent_web_ui::{
    Badge, Bouton, ChampTexte, EnTetePage, Selection, Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::choix_agent::ChoixAgent;
use super::dispositifs_modele::{
    libelle_competence, libelle_nature_dispositif, libelle_niveau, options_natures_dispositif,
    options_niveaux, COMPETENCES,
};
use super::reunions_modele::date_requise;
use crate::modules::orientation::choix::ChoixEleve;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_longue};

#[component]
pub fn PageDispositifs() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().inclusion_dispositifs().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <Title text="ULIS, UPE2A et SEGPA"/>
        <EnTetePage
            surtitre="Inclusion".to_string()
            titre="ULIS, UPE2A et SEGPA".to_string()
            sous_titre="Les dispositifs, leurs élèves et les temps passés en classe.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <Creer ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun dispositif."</p> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|d| view! { <UnDispositif d=d ecriture=ecriture/> }).collect_view().into_any(),
        }}
        <Echeances/>
    }
}

#[component]
fn Creer(ecriture: Ecriture) -> impl IntoView {
    let nature = RwSignal::new("ulis".to_string());
    let libelle = RwSignal::new(String::new());
    let agent = RwSignal::new(None::<(Uuid, String)>);
    let creer = move |(): ()| {
        let l = libelle.get_untracked().trim().to_string();
        if l.is_empty() {
            ecriture
                .erreur
                .set(Some("Nommez le dispositif.".to_string()));
            return;
        }
        let n = nature.get_untracked();
        let a = agent.get_untracked().map(|x| x.0);
        ecriture.lancer(async move {
            session::client()
                .inclusion_dispositif_creer(&n, &l, a)
                .await?;
            Ok("Dispositif créé.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Créer un dispositif"</summary>
            <Selection id="inc-disp-nature" libelle="Type" valeur=nature options=options_natures_dispositif()/>
            <ChampTexte id="inc-disp-libelle" libelle="Nom" valeur=libelle requis=true/>
            <p class="texte-attenue">"Coordonnateur (facultatif)"</p>
            <ChoixAgent id="inc-disp-coord".to_string() choisi=agent/>
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(creer)>"Créer"</Bouton>
        </details>
    }
}

#[component]
fn UnDispositif(d: Dispositif, ecriture: Ecriture) -> impl IntoView {
    let id = d.id;
    let ferme = d.ferme_le.is_some();
    let ouvert = RwSignal::new(false);
    let membres = LocalResource::new(move || {
        let o = ouvert.get();
        async move {
            if o {
                session::client().inclusion_membres(id).await.map(Some)
            } else {
                Ok(None)
            }
        }
    });
    let interne = Ecriture::nouveau(Callback::new(move |_| membres.refetch()));
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let agent = RwSignal::new(None::<(Uuid, String)>);
    let entrer = move |(): ()| match eleve.get_untracked() {
        Some((e, _)) => interne.lancer(async move {
            session::client().inclusion_membre_entrer(id, e).await?;
            Ok("Élève ajouté au dispositif.".to_string())
        }),
        None => interne.erreur.set(Some("Choisissez un élève.".to_string())),
    };
    let coordonner = move |(): ()| match agent.get_untracked() {
        Some((a, _)) => ecriture.lancer(async move {
            session::client()
                .inclusion_dispositif_coordonnateur(id, Some(a))
                .await?;
            Ok("Coordonnateur désigné.".to_string())
        }),
        None => ecriture
            .erreur
            .set(Some("Choisissez le coordonnateur.".to_string())),
    };
    let fermer = move |(): ()| {
        ecriture.lancer(async move {
            session::client().inclusion_dispositif_fermer(id).await?;
            Ok("Dispositif fermé.".to_string())
        });
    };
    view! {
        <details>
            <summary>
                <strong>{d.libelle.clone()}</strong>
                {format!(" : {}, {} élève(s) ", libelle_nature_dispositif(&d.nature), d.eleves_en_cours)}
                {ferme.then(|| view! { <Badge libelle="Fermé" ton=TonEtat::Neutre/> })}
            </summary>
            <RetourEcriture ecriture=interne/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(true))>"Voir les élèves"</Bouton>
            {
                let nature = d.nature.clone();
                move || match membres.get() {
                    Some(Ok(Some(l))) if l.is_empty() => view! { <p class="texte-attenue">"Aucun élève."</p> }.into_any(),
                    Some(Ok(Some(l))) => {
                        let upe2a = nature == "upe2a";
                        l.into_iter().map(|m| view! { <Membre m=m upe2a=upe2a ecriture=interne/> }).collect_view().into_any()
                    }
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| membres.refetch())/> }.into_any(),
                    _ => ().into_any(),
                }
            }
            {(!ferme).then(|| view! {
                <details>
                    <summary>"Faire entrer un élève"</summary>
                    <ChoixEleve id=format!("inc-disp-el-{id}") choisi=eleve/>
                    <Bouton variante=Variante::Primaire en_cours=interne.en_cours on_click=Callback::new(entrer)>"Ajouter au dispositif"</Bouton>
                </details>
                <details>
                    <summary>"Coordonnateur et fermeture"</summary>
                    <ChoixAgent id=format!("inc-disp-co-{id}") choisi=agent/>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(coordonner)>"Désigner ce coordonnateur"</Bouton>
                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(fermer)>"Fermer le dispositif"</Bouton>
                </details>
            })}
        </details>
    }
}

#[component]
fn Membre(m: MembreDispositif, upe2a: bool, ecriture: Ecriture) -> impl IntoView {
    let id = m.id;
    let present = m.au.is_none();
    let classes = LocalResource::new(|| async { session::client().classes(aujourdhui()).await });
    let matiere = RwSignal::new(String::new());
    let classe = RwSignal::new(String::new());
    let sortie = RwSignal::new(String::new());
    let planifier = move |(): ()| {
        let mat = matiere.get_untracked().trim().to_string();
        if mat.is_empty() {
            ecriture
                .erreur
                .set(Some("Indiquez la matière.".to_string()));
            return;
        }
        let c = Uuid::parse_str(&classe.get_untracked()).ok();
        ecriture.lancer(async move {
            let r = session::client()
                .inclusion_matiere_planifier(id, &mat, c)
                .await?;
            Ok(format!(
                "Inclusion prévue ; {} professeur(s) prévenu(s).",
                r.professeurs_prevenus
            ))
        });
    };
    let sortir = move |(): ()| {
        let b = Some(sortie.get_untracked().trim().to_string()).filter(|b| !b.is_empty());
        ecriture.lancer(async move {
            session::client()
                .inclusion_membre_sortir(id, b.as_deref())
                .await?;
            Ok("Sortie enregistrée.".to_string())
        });
    };
    view! {
        <details>
            <summary>
                <strong>{format!("{} {}", m.prenom, m.nom)}</strong>
                {format!(" depuis le {}{}", date_longue(m.du), m.au.map(|a| format!(", sorti le {}", date_longue(a))).unwrap_or_default())}
            </summary>
            <ul class="ui-liste">
                {m.inclusions.iter().map(|i| {
                    let inc = i.id;
                    view! {
                        <li class="ui-liste__element">
                            <span class="ui-liste__principal">
                                {format!("{}{}", i.matiere, i.au.map(|a| format!(" (terminée le {})", date_longue(a))).unwrap_or_default())}
                            </span>
                            {i.au.is_none().then(|| view! {
                                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                                    ecriture.lancer(async move {
                                        session::client().inclusion_matiere_arreter(inc).await?;
                                        Ok("Inclusion arrêtée.".to_string())
                                    });
                                })>"Arrêter"</Bouton>
                            })}
                        </li>
                    }
                }).collect_view()}
            </ul>
            {present.then(|| view! {
                <ChampTexte id=format!("inc-mat-{id}") libelle="Matière suivie en classe" valeur=matiere/>
                {move || classes.get().and_then(Result::ok).map(|l| {
                    let mut o = vec![(String::new(), "Sans classe précise".to_string())];
                    o.extend(l.into_iter().map(|c| (c.id.to_string(), c.libelle)));
                    view! { <Selection id=format!("inc-cl-{id}") libelle="Classe d'accueil" valeur=classe options=o/> }
                })}
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(planifier)>"Prévoir l'inclusion"</Bouton>
            })}
            <BilansPeriode membre=id present=present/>
            {upe2a.then(|| view! { <Positionnements membre=id present=present/> })}
            {present.then(|| view! {
                <details>
                    <summary>"Sortie du dispositif"</summary>
                    <ZoneTexte id=format!("inc-sortie-{id}") libelle="Bilan de sortie (facultatif)" valeur=sortie/>
                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(sortir)>"Enregistrer la sortie"</Bouton>
                </details>
            })}
        </details>
    }
}

#[component]
fn BilansPeriode(membre: Uuid, present: bool) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let liste = LocalResource::new(move || {
        let o = ouvert.get();
        async move {
            if o {
                session::client()
                    .inclusion_bilans_periode(membre)
                    .await
                    .map(Some)
            } else {
                Ok(None)
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let periode = RwSignal::new(String::new());
    let texte = RwSignal::new(String::new());
    let ajouter = move |(): ()| {
        let (p, t) = (
            periode.get_untracked().trim().to_string(),
            texte.get_untracked().trim().to_string(),
        );
        if p.is_empty() || t.is_empty() {
            ecriture
                .erreur
                .set(Some("Indiquez la période et le bilan.".to_string()));
            return;
        }
        ecriture.lancer(async move {
            session::client()
                .inclusion_bilan_periode_ajouter(membre, &p, &t)
                .await?;
            texte.set(String::new());
            Ok("Bilan enregistré.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Bilans de période"</summary>
            <RetourEcriture ecriture=ecriture/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(true))>"Lire les bilans"</Bouton>
            {move || match liste.get() {
                Some(Ok(Some(l))) if l.is_empty() => view! { <p class="texte-attenue">"Aucun bilan."</p> }.into_any(),
                Some(Ok(Some(l))) => l.into_iter().map(|b| view! {
                    <p><strong>{b.periode}</strong></p>
                    <p style="white-space: pre-wrap">{b.texte}</p>
                }).collect_view().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                _ => ().into_any(),
            }}
            {present.then(|| view! {
                <ChampTexte id=format!("inc-per-{membre}") libelle="Période (trimestre 1, par exemple)" valeur=periode/>
                <ZoneTexte id=format!("inc-bp-{membre}") libelle="Bilan" valeur=texte/>
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(ajouter)>"Ajouter le bilan"</Bouton>
            })}
        </details>
    }
}

#[component]
fn Positionnements(membre: Uuid, present: bool) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let liste = LocalResource::new(move || {
        let o = ouvert.get();
        async move {
            if o {
                session::client()
                    .inclusion_positionnements(membre)
                    .await
                    .map(Some)
            } else {
                Ok(None)
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let le = RwSignal::new(String::new());
    let langue = RwSignal::new(String::new());
    let niveaux: Vec<(&'static str, RwSignal<String>)> = COMPETENCES
        .iter()
        .map(|c| (*c, RwSignal::new(String::new())))
        .collect();
    let lus = niveaux.clone();
    let noter = move |(): ()| {
        let jour = match date_requise(&le.get_untracked()) {
            Ok(j) => j,
            Err(m) => {
                ecriture.erreur.set(Some(m.to_string()));
                return;
            }
        };
        let l: Vec<(String, String)> = lus
            .iter()
            .filter(|(_, n)| !n.get_untracked().is_empty())
            .map(|(c, n)| (c.to_string(), n.get_untracked()))
            .collect();
        let lg = langue.get_untracked().trim().to_string();
        if l.is_empty() || lg.is_empty() {
            ecriture.erreur.set(Some(
                "Indiquez la langue de scolarisation et au moins un niveau.".to_string(),
            ));
            return;
        }
        ecriture.lancer(async move {
            session::client()
                .inclusion_positionner(membre, jour, &lg, &l)
                .await?;
            Ok("Positionnement enregistré.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Positionnement en français"</summary>
            <RetourEcriture ecriture=ecriture/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(true))>"Voir les positionnements"</Bouton>
            {move || match liste.get() {
                Some(Ok(Some(l))) if l.is_empty() => view! { <p class="texte-attenue">"Aucun positionnement."</p> }.into_any(),
                Some(Ok(Some(l))) => view! {
                    <ul>{l.into_iter().map(|p| view! {
                        <li>{format!("{} : {} {} (langue antérieure : {})", date_longue(p.le),
                            libelle_competence(&p.competence), libelle_niveau(&p.niveau), p.langue_scolarisation)}</li>
                    }).collect_view()}</ul>
                }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                _ => ().into_any(),
            }}
            {present.then(|| view! {
                <ChampTexte id=format!("inc-pos-le-{membre}") libelle="Jour" genre="date" valeur=le/>
                <ChampTexte id=format!("inc-pos-lg-{membre}") libelle="Langue de scolarisation antérieure" valeur=langue/>
                {niveaux.into_iter().map(|(c, n)| view! {
                    <Selection id=format!("inc-pos-{c}-{membre}") libelle=libelle_competence(c) valeur=n options=options_niveaux()/>
                }).collect_view()}
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(noter)>"Enregistrer le positionnement"</Bouton>
            })}
        </details>
    }
}

#[component]
fn Echeances() -> impl IntoView {
    let liste =
        LocalResource::new(|| async { session::client().inclusion_echeances_upe2a().await });
    view! {
        <h2 class="vs-section-titre">"Fins d'accueil en UPE2A à venir"</h2>
        {move || match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune échéance dans les 60 jours."</p> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="jvs-liste">{l.into_iter().map(|e| view! {
                    <li class="jvs-ligne">
                        {format!("{} {} : {} ({} jour(s))", e.prenom, e.nom, date_longue(e.echeance), e.jours_restants)}
                    </li>
                }).collect_view()}</ul>
            }.into_any(),
        }}
    }
}
